//! Issue #37.2: the engine's part of the seed rotation (`crate::rotation`): who may take a
//! seeding place and what is known of each one's swarm, for `reconcile`, and the questions to
//! the trackers about the ones that wait.
//!
//! Only finished Intake downloads that count in the queue take part. Air is not looked at here:
//! its torrents have no queue. A forced one ignores the queue, one slower than the thresholds
//! runs without a place (`ShareSettings::skip_slow`), and one that somebody or something stopped
//! stays stopped, all as without the rotation.

use super::*;
use crate::rotation::{
    Candidate, Rotation, STALE, Swarm,
    scrape::{Request, ScrapePlan, Waiting},
    swarm_of,
};

/// A seed that has run this long has met the peers there are: who is connected says something.
const PEERS_MET: u64 = 10 * 60;

/// Between two ticks. Locked after `telemetry`, or alone.
#[derive(Default)]
pub(super) struct SeedRotation {
    /// The rotation hands out the places now.
    active: bool,
    pub(super) ranks: Rotation,
    pub(super) plan: ScrapePlan,
    /// The swarms of downloads no tracker tells of, as the peers met while they ran, and when.
    met: HashMap<String, (Swarm, Instant)>,
}

/// It is on, and there is a cap on the seeds to share out.
pub(super) fn is_on(settings: &EngineSettings) -> bool {
    let share = &settings.share;
    share.rotation.enabled
        && (settings.max_active_seeds.is_some() || share.max_active_torrents.is_some())
}

/// The places of seeds that ran before and are not in the session yet (the program starts, or
/// the session does): they are kept for them, or the first ones loaded would take them.
pub(super) fn kept_places(seeds: &[Seed], unloaded: &HashSet<String>) -> u32 {
    let kept = seeds.iter().filter(|s| {
        s.finished_unix.is_some()
            && !s.forced
            && s.pause_reason.is_none()
            && unloaded.contains(&s.info_hash)
    });
    u32::try_from(kept.count()).unwrap_or(u32::MAX)
}

/// What `reconcile` holds while it hands out the places.
pub(super) struct Tick<'a> {
    pub settings: &'a EngineSettings,
    pub session: Option<&'a Arc<Session>>,
    pub errors: &'a HashMap<String, String>,
    pub telemetry: &'a Telemetry,
    /// Every download is in the session.
    pub loaded: bool,
    pub now: Instant,
}

impl Shared {
    /// The Intake downloads (unfinished first, then by the queue) with the finished ones that
    /// may take a place in the order the rotation gives them.
    pub(super) fn rotate<'a>(&self, seeds: Vec<&'a mut Seed>, tick: &Tick) -> Vec<&'a mut Seed> {
        let mut state = self.rotation.lock();
        if !is_on(tick.settings) {
            if state.active {
                *state = Default::default();
            }
            return seeds;
        }
        state.active = true;
        let SeedRotation { ranks, plan, met, .. } = &mut *state;
        let (now, now_unix, clock) = (tick.now, unix_now(), SystemTime::now());
        let share = &tick.settings.share;
        let counts = |s: &Seed| !s.forced && session_ctl::session_may_stop(s);
        let downloads = seeds
            .iter()
            .filter(|s| s.finished_unix.is_none() && counts(s))
            .count()
            .min(tick.settings.max_active_downloads as usize);
        let left = share
            .max_active_torrents
            .map(|max| max.saturating_sub(u32::try_from(downloads).unwrap_or(u32::MAX)));
        let places = [tick.settings.max_active_seeds, left].into_iter().flatten().min();

        let mut rest = Vec::with_capacity(seeds.len());
        let mut taking = Vec::new();
        for seed in seeds {
            let observed = tick.telemetry.observed.get(&seed.info_hash);
            let errored = tick.errors.contains_key(&seed.info_hash)
                || observed.is_some_and(|o| o.errored);
            match seed.finished_unix {
                Some(finished) if counts(seed) && !errored => {
                    let ran = observed.map_or(0, |o| o.running_secs(now));
                    taking.push((seed, ran.min(now_unix.saturating_sub(finished))));
                }
                _ => rest.push(seed),
            }
        }
        let candidates: Vec<Candidate> = taking
            .iter()
            .map(|(seed, seeding_secs)| Candidate {
                hash: &seed.info_hash,
                running: seed.pause_reason.is_none(),
                seeding_secs: *seeding_secs,
                idle_secs: seed.share.idle_secs,
            })
            .collect();
        let in_session = tick.loaded && tick.session.is_some();
        if !in_session {
            // The numbers went with the session: the new one begins with a look at the trackers.
            *plan = ScrapePlan::default();
        }
        let order = if in_session && plan.ready(now) {
            if ranks.due(&share.rotation, now) {
                met.retain(|_, (_, at)| now.saturating_duration_since(*at) < STALE);
            }
            ranks.order(&candidates, &share.rotation, places.unwrap_or(0), now, |i| {
                let handle = torrent_handle(tick.session, candidates[i].hash)?;
                let reports = handle.swarm_reports().into_iter().map(|(_, report)| report);
                swarm_of(reports, taking[i].0.finished_unix, clock)
                    .or_else(|| swarm_met(met, &candidates[i], &handle, now))
            })
        } else {
            ranks.as_they_are(&candidates, now)
        };
        let mut taking: Vec<Option<&mut Seed>> = taking.into_iter().map(|(s, _)| Some(s)).collect();
        rest.extend(order.into_iter().filter_map(|i| taking[i].take()));
        rest
    }

    /// The new settings of the rotation are followed at once, not at its next reckoning.
    pub(super) fn rotation_changed(&self) {
        self.rotation.lock().ranks.reset();
    }

    /// Asks the trackers about the finished downloads that wait for a place, a few requests at a
    /// time and in the background (`rotation::scrape`). Nothing is asked with the rotation off.
    pub(super) fn start_scrapes(self: &Arc<Self>) {
        let now = Instant::now();
        let wants_list = {
            let state = self.rotation.lock();
            if !state.active {
                return;
            }
            state.plan.wants_list(now)
        };
        let Some(session) = self.session(Kind::Intake) else {
            return;
        };
        if !self.unloaded().is_empty() {
            return;
        }
        if wants_list {
            let waiting = self.waiting_seeds(&session);
            self.rotation.lock().plan.list(&waiting, now);
        }
        loop {
            let next = self.rotation.lock().plan.next(now);
            let Some(request) = next else { break };
            let (sh, session) = (self.clone(), session.clone());
            tokio::spawn(async move { sh.scrape(&session, &request).await });
        }
    }

    fn waiting_seeds(&self, session: &Arc<Session>) -> Vec<Waiting> {
        let hashes: Vec<String> = {
            let store = self.store.lock();
            let waits = |s: &&Seed| {
                s.kind == Kind::Intake
                    && s.finished_unix.is_some()
                    && s.pause_reason == Some(PauseReason::Queue)
            };
            store.seeds.iter().filter(waits).map(|s| s.info_hash.clone()).collect()
        };
        let clock = SystemTime::now();
        hashes
            .into_iter()
            .filter_map(|hash| {
                let handle = torrent_handle(Some(session), &hash)?;
                let told: HashMap<_, _> = handle.swarm_reports().into_iter().collect();
                let trackers = session.trackers_to_scrape(&handle).into_iter().map(|tracker| {
                    let age = told
                        .get(&tracker)
                        .map(|r| clock.duration_since(r.at).unwrap_or_default());
                    (tracker, age)
                });
                Some(Waiting {
                    trackers: trackers.collect(),
                    hash,
                })
            })
            .collect()
    }

    async fn scrape(&self, session: &Arc<Session>, request: &Request) {
        let handles: Vec<_> = request
            .hashes
            .iter()
            .filter_map(|hash| torrent_handle(Some(session), hash))
            .collect();
        let stopped = session.cancellation_token().clone();
        let answer = tokio::select! {
            answer = session.scrape(&request.tracker, &handles, request.reads_all) => answer,
            () = stopped.cancelled() => Err(anyhow!("the session stopped")),
        };
        let answer = answer.inspect_err(|e| {
            let host = host_of(request.tracker.as_str());
            tracing::debug!("{host} did not tell its seeds: {}", sanitize(&format!("{e:#}")));
        });
        self.rotation.lock().plan.done(request, answer.ok(), Instant::now());
    }
}

/// The swarm of a download no tracker tells of (it has none, or none answers): the peers it met
/// while it ran. It stands until it is stale, also after the download left its place.
fn swarm_met(
    met: &mut HashMap<String, (Swarm, Instant)>,
    candidate: &Candidate,
    handle: &ManagedTorrent,
    now: Instant,
) -> Option<Swarm> {
    if candidate.running && candidate.seeding_secs >= PEERS_MET {
        let peers = handle.stats().live?.snapshot.peer_stats;
        // Connections to other seeds are closed at once: those are the peers "not needed".
        let swarm = Swarm {
            seeders: peers.not_needed,
            leechers: peers.live,
        };
        met.insert(candidate.hash.to_owned(), (swarm, now));
    }
    met.get(candidate.hash)
        .filter(|(_, at)| now.saturating_duration_since(*at) < STALE)
        .map(|(swarm, _)| *swarm)
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    type Asked = Arc<Mutex<Vec<(String, Vec<String>)>>>;

    /// An HTTP tracker that says of every torrent what the test wants; the paths and the
    /// torrents it was asked about.
    async fn tracker(numbers: Arc<Mutex<HashMap<String, (u32, u32)>>>) -> (String, Asked) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/key/announce", listener.local_addr().unwrap());
        let asked = Asked::default();
        let log = asked.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    if s.read_buf(&mut head).await.unwrap_or(0) == 0 {
                        break;
                    }
                }
                let line = String::from_utf8_lossy(&head);
                let target = line.split(' ').nth(1).unwrap_or_default();
                let (path, query) = target.split_once('?').unwrap_or_default();
                let hashes: Vec<Vec<u8>> = crate::tracker_server::query_pairs(query.as_bytes())
                    .into_iter()
                    .filter_map(|(key, hash)| (key == "info_hash").then_some(hash))
                    .collect();
                let hex = |h: &[u8]| h.iter().map(|b| format!("{b:02x}")).collect::<String>();
                let of = |h: &[u8]| numbers.lock().get(&hex(h)).copied().unwrap_or_default();
                let body = if path.ends_with("/scrape") {
                    let mut body = b"d5:filesd".to_vec();
                    for h in &hashes {
                        let (seeds, peers) = of(h);
                        body.extend_from_slice(b"20:");
                        body.extend_from_slice(h);
                        let told = format!("d8:completei{seeds}e10:incompletei{peers}ee");
                        body.extend_from_slice(told.as_bytes());
                    }
                    [body, b"ee".to_vec()].concat()
                } else {
                    let (seeds, peers) = of(&hashes[0]);
                    let told = format!("d8:completei{}e10:incompletei{peers}e", seeds + 1);
                    format!("{told}8:intervali1800e5:peers0:e").into_bytes()
                };
                log.lock()
                    .push((path.to_owned(), hashes.iter().map(|h| hex(h)).collect()));
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                let _ = s.write_all(&[head.into_bytes(), body].concat()).await;
            }
        });
        (url, asked)
    }

    async fn session(root: &Path, name: &str) -> Arc<Session> {
        Session::new_with_opts(
            root.join(name),
            SessionOptions {
                disable_persistence_restore: true,
                persistence: Some(SessionPersistenceConfig::Json {
                    folder: Some(root.join("state").join(name)),
                }),
                listen: None,
                dht: None,
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    /// A finished download of one small file, in the list.
    async fn finished(engine: &Engine, root: &Path, kind: Kind, name: &str, tracker: Option<&str>) -> Seed {
        let folder = root.join(if kind == Kind::Air { "air" } else { "in" });
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), name.repeat(1000)).unwrap();
        let options = CreateTorrentOptions {
            trackers: tracker.map(str::to_owned).into_iter().collect(),
            ..Default::default()
        };
        let made = create_torrent(&folder.join(name), options, &BlockingSpawner::new(1))
            .await
            .unwrap();
        let bytes = made.as_bytes().unwrap();
        let torrent = root.join(format!("{name}.torrent"));
        std::fs::write(&torrent, &bytes).unwrap();
        let meta = Metainfo::parse(&bytes).unwrap();
        let sh = &engine.shared;
        let mut store = sh.store.lock();
        let seed = Seed {
            info_hash: meta.info_hash.clone(),
            name: name.to_owned(),
            folder,
            torrent_file: torrent,
            kind,
            queue_pos: store.seeds.len() as u32,
            finished_unix: Some(5),
            ..Default::default()
        };
        sh.metadata.lock().insert(seed.info_hash.clone(), Arc::new(meta));
        store.seeds.push(seed.clone());
        seed
    }

    /// Issue #37: one seeding place. By the queue it is the first one's; with the rotation on it
    /// goes to the download the swarm needs most, as the tracker tells without an announce of
    /// it. A forced one runs beside it, and Air's are neither stopped nor asked about.
    #[tokio::test]
    async fn the_place_goes_to_the_download_the_swarm_needs_most() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let config = Config {
            data_dir: Some(root.join("data")),
            ..Config::default()
        };
        let probe = Arc::new(crate::SystemProbe::new(config.interface.clone()));
        let engine =
            Engine::start_offline(config, probe, tokio::runtime::Handle::current()).unwrap();
        let sh = engine.shared.clone();
        let sessions = Sessions {
            air: Some(session(root, "session").await),
            intake: Some(session(root, "session-intake").await),
        };
        sh.view.lock().sessions = sessions.clone();
        sh.store.lock().settings.max_active_seeds = Some(1);

        let numbers = Arc::new(Mutex::new(HashMap::new()));
        let (url, asked) = tracker(numbers.clone()).await;
        let url = Some(url.as_str());
        let first = finished(&engine, root, Kind::Intake, "first", url).await;
        let needed = finished(&engine, root, Kind::Intake, "needed", url).await;
        let forced = finished(&engine, root, Kind::Intake, "forced", url).await;
        let lonely = finished(&engine, root, Kind::Intake, "lonely", None).await;
        let air = finished(&engine, root, Kind::Air, "air", url).await;
        sh.store.lock().find_mut(&forced.info_hash).unwrap().forced = true;
        numbers.lock().extend([
            (first.info_hash.clone(), (9, 3)),
            (needed.info_hash.clone(), (0, 4)),
            (forced.info_hash.clone(), (9, 0)),
            (air.info_hash.clone(), (9, 0)),
        ]);
        for seed in [&first, &needed, &forced, &lonely, &air] {
            let session = sessions.get(seed.kind).unwrap();
            sh.attach(session, seed, Vec::new(), false).await;
        }

        let look = async || {
            for kind in [Kind::Air, Kind::Intake] {
                let session = sessions.get(kind);
                sh.collect(kind, session.unwrap());
                sh.reconcile(kind, session).await;
            }
            sh.start_scrapes();
        };
        // The names of those that run, when that stays so for a while.
        let running = async || {
            let mut same = (Vec::new(), 0);
            while same.1 < 10 {
                look().await;
                tokio::time::sleep(Duration::from_millis(50)).await;
                let store = sh.store.lock();
                let live = |s: &&Seed| {
                    torrent_handle(sessions.get(s.kind), &s.info_hash)
                        .is_some_and(|h| h.live().is_some())
                };
                let now: Vec<String> =
                    store.seeds.iter().filter(live).map(|s| s.name.clone()).collect();
                same = if same.0 == now { (now, same.1 + 1) } else { (now, 0) };
            }
            same.0
        };
        let scraped = || -> Vec<String> {
            let asked = asked.lock();
            let scrapes = asked.iter().filter(|(path, _)| path == "/key/scrape");
            scrapes.flat_map(|(_, hashes)| hashes.clone()).collect()
        };

        assert_eq!(running().await, ["first", "forced", "air"]);
        assert!(scraped().is_empty(), "nothing is asked with the rotation off");

        // On: the trackers are asked about the one that waits; the first keeps its place for
        // its minimum time, then the needed one has it.
        let turn = |on| sh.store.lock().settings.share.rotation.enabled = on;
        turn(true);
        assert_eq!(running().await, ["first", "forced", "air"]);
        assert_eq!(scraped(), std::slice::from_ref(&needed.info_hash));
        let handle = torrent_handle(sessions.get(Kind::Intake), &needed.info_hash).unwrap();
        let told = &handle.tracker_statuses()[0];
        assert_eq!((told.seeders, told.leechers), (Some(0), Some(4)));
        assert!(told.last_attempt.is_none(), "it was not announced");
        let later = |mins: u64| {
            let by = Duration::from_secs(mins * 60);
            sh.rotation.lock().ranks.let_time_pass(by);
        };
        later(31);
        assert_eq!(running().await, ["needed", "forced", "air"]);

        // One nothing is known of (no tracker) gets its turn, then the wanted one again.
        later(95);
        assert_eq!(running().await, ["forced", "lonely", "air"]);
        later(31);
        assert_eq!(running().await, ["needed", "forced", "air"]);

        // A new session loads its list: nothing moves, and its trackers are asked from the start.
        assert!(!sh.rotation.lock().plan.wants_list(Instant::now()));
        sh.wait_for_load(HashSet::from([lonely.info_hash.clone()]));
        look().await;
        assert!(sh.rotation.lock().plan.wants_list(Instant::now()));
        sh.loaded(&lonely.info_hash);
        assert_eq!(running().await, ["needed", "forced", "air"]);

        // Off: the queue's order again, at once.
        turn(false);
        assert_eq!(running().await, ["first", "forced", "air"]);
        assert!(!scraped().contains(&air.info_hash));
        assert!(!scraped().contains(&forced.info_hash));
        for s in [&sessions.air, &sessions.intake].into_iter().flatten() {
            s.stop().await;
        }
    }

    /// While the list is loading, the places of the seeds that had them wait for them.
    #[test]
    fn seeds_not_loaded_yet_keep_their_places() {
        let seed = |n: u8, reason, finished, forced| {
            let mut s = Seed {
                info_hash: n.to_string(),
                finished_unix: finished,
                forced,
                ..Default::default()
            };
            s.set_pause_reason(reason);
            s
        };
        let queue = Some(PauseReason::Queue);
        let seeds = [
            seed(0, None, Some(5), false),
            seed(1, None, Some(5), false),
            seed(2, queue, Some(5), false),
            seed(3, None, None, false),
            seed(4, None, Some(5), true),
        ];
        let unloaded = |hashes: &[&str]| hashes.iter().map(|h| (*h).to_owned()).collect();
        assert_eq!(kept_places(&seeds, &unloaded(&["0", "1", "2", "3", "4"])), 2);
        assert_eq!(kept_places(&seeds, &unloaded(&["1", "2"])), 1);
        assert_eq!(kept_places(&seeds, &unloaded(&[])), 0);
    }
}
