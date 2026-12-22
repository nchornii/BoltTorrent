//! A starting Intake session and its list (issues #11, #12). The session is published as soon as
//! it listens, and the list goes into it a batch at a time in the background: each batch is looked
//! at on the disk without `op_lock`, then attached under it, so the window, the Web API, Air's
//! kill switch and every command get the lock in between. Until a download is in, its row says
//! "Waiting to load", not "Waiting for network": the network is up, and nothing of it is lost.
//!
//! What keeps this safe:
//! * each start and stop of the session has a generation of its own: a load begun for another
//!   session stops at its next batch and attaches nothing to this one;
//! * a download is attached only while it still waits (`pending`), as the list has it then: a
//!   command that put it into the session already (a recheck, a start by the user), a removal or
//!   a move takes it off the wait, and one changed since its look at the disk is looked at again;
//! * the queue leaves the downloads not loaded yet alone (`reconcile`);
//! * each batch is held against Air's files and against the other downloads as they are then:
//!   Air may have taken a torrent since the batch before.

use super::*;

/// How many downloads go into the session at a time.
const BATCH: usize = 32;

/// The downloads of the Intake session that are not in it yet.
#[derive(Default)]
pub(super) struct IntakeLoad {
    /// Changes with each start and stop of the session: what was begun for another session
    /// stops.
    pub(super) generation: u64,
    /// Not in the session yet, by info hash.
    pub(super) pending: HashSet<String>,
    /// How many the session had to take when it started, and when that was.
    pub(super) total: usize,
    pub(super) began: Option<Instant>,
    /// The session is being opened, before it takes its list.
    opening: bool,
    /// The name of the download the load is at.
    current: Option<String>,
    /// The downloads seen waiting for their check or being checked since the start, and when
    /// the first was: the step after the load counts them (issue #12).
    checked: HashSet<String>,
    checks_began: Option<Instant>,
    /// The start is over: the list is in and its checks are done.
    over: bool,
    /// Air's files, and the downloads that write the same file, as last looked up: each with the
    /// print of the list it came from (`list_print`), and looked up again when that changes.
    air: Option<(u64, Arc<paths::Owned>)>,
    conflicts: Option<(u64, Arc<HashMap<String, PathBuf>>)>,
}

impl Shared {
    /// The downloads that are not loaded into the Intake session yet.
    pub(super) fn unloaded(&self) -> HashSet<String> {
        let load = self.intake_load.lock();
        if load.pending.is_empty() {
            return HashSet::new();
        }
        load.pending.clone()
    }

    pub(super) fn waits_to_load(&self, hash: &str) -> bool {
        self.intake_load.lock().pending.contains(hash)
    }

    /// It went into the session (or tried to, and has its error), or left the list: it waits
    /// no more.
    pub(super) fn loaded(&self, hash: &str) {
        self.intake_load.lock().pending.remove(hash);
    }

    /// These downloads wait for a new session from now on; what was begun for a session before
    /// it is over. Returns the new generation.
    pub(super) fn wait_for_load(&self, hashes: HashSet<String>) -> u64 {
        let mut load = self.intake_load.lock();
        *load = IntakeLoad {
            generation: load.generation + 1,
            total: hashes.len(),
            pending: hashes,
            began: Some(Instant::now()),
            ..Default::default()
        };
        load.generation
    }

    /// A new Intake session is to take the whole list: call with `op_lock` held, before the
    /// session is published, so that no snapshot shows it up with its list in. Returns the
    /// generation for `load_in_background`.
    pub(super) fn begin_load(&self) -> u64 {
        let hashes = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| s.kind == Kind::Intake)
            .map(|s| s.info_hash.clone())
            .collect();
        self.wait_for_load(hashes)
    }

    /// The published session takes its list, in the background, a batch at a time (issue #11).
    pub(super) fn load_in_background(self: &Arc<Self>, generation: u64, session: &Arc<Session>) {
        let sh = self.clone();
        let session = session.clone();
        tokio::spawn(async move { sh.load_list(generation, session).await });
    }

    /// The Intake session is being opened: the window says so, with the size of its list.
    pub(super) fn open_load(&self) {
        let total = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| s.kind == Kind::Intake)
            .count();
        let mut load = self.intake_load.lock();
        *load = IntakeLoad {
            generation: load.generation + 1,
            total,
            began: Some(Instant::now()),
            opening: true,
            ..Default::default()
        };
    }

    /// The Intake session stops: nothing waits for it, and a load of it still under way stops.
    pub(super) fn end_load(&self) {
        let mut load = self.intake_load.lock();
        *load = IntakeLoad {
            generation: load.generation + 1,
            ..Default::default()
        };
    }

    /// The start of the Intake session with its list, as the rows of this look have it (issue
    /// #12): its step, how far it got, where the downloads are. None when it is over, or when
    /// there is no list to take.
    pub(super) fn startup(&self, link: &IntakeLink, rows: &[TorrentRow]) -> Option<Startup> {
        let mut load = self.intake_load.lock();
        let load = &mut *load;
        if load.over || load.total == 0 || matches!(link, IntakeLink::Error { .. }) {
            return None;
        }
        let mut startup = Startup::default();
        let mut checking_now = None;
        for row in rows.iter().filter(|r| r.kind == Kind::Intake) {
            match row.state {
                SeedState::LoadWaiting | SeedState::WaitingNetwork | SeedState::WaitingAdapter => {
                    startup.load_waiting += 1
                }
                SeedState::CheckWaiting => startup.check_waiting += 1,
                SeedState::Checking { .. } => {
                    startup.checking += 1;
                    checking_now.get_or_insert(&row.name);
                }
                SeedState::Seeding => startup.seeding += 1,
                _ => startup.ready += 1,
            }
            if matches!(row.state, SeedState::CheckWaiting | SeedState::Checking { .. }) {
                load.checks_began.get_or_insert_with(Instant::now);
                if !load.checked.contains(&row.info_hash) {
                    load.checked.insert(row.info_hash.clone());
                }
            }
        }
        let checks_left = startup.check_waiting + startup.checking;
        if load.opening {
            startup.total = load.total;
        } else if !load.pending.is_empty() {
            startup.step = StartupStep::Loading;
            startup.total = load.total;
            startup.done = load.total.saturating_sub(load.pending.len());
            startup.eta_secs = eta(load.began, startup.done, startup.total);
            startup.current = load.current.clone();
        } else if checks_left > 0 {
            startup.step = StartupStep::Checking;
            startup.total = load.checked.len();
            startup.done = startup.total.saturating_sub(checks_left);
            startup.eta_secs = eta(load.checks_began, startup.done, startup.total);
            startup.current = checking_now.cloned();
        } else {
            load.over = true;
            return None;
        }
        Some(startup)
    }

    async fn load_list(self: Arc<Self>, generation: u64, session: Arc<Session>) {
        let order = self.load_order().await;
        for chunk in order.chunks(BATCH) {
            if self.shutdown.is_cancelled() {
                return;
            }
            let waiting: Vec<&String> = {
                let load = self.intake_load.lock();
                if load.generation != generation {
                    return;
                }
                chunk.iter().filter(|h| load.pending.contains(*h)).collect()
            };
            let looked: Vec<Seed> = {
                let store = self.store.lock();
                waiting.iter().filter_map(|h| store.find(h).cloned()).collect()
            };
            let Some(first) = looked.first() else {
                continue;
            };
            {
                let mut load = self.intake_load.lock();
                if load.generation != generation {
                    return;
                }
                load.current = Some(first.name.clone());
            }
            // The disk is asked without the lock; closing the program does not wait for it.
            let prepared = tokio::select! {
                prepared = self.prepare_many(&looked) => prepared,
                () = self.shutdown.cancelled() => return,
            };
            let _guard = self.op_lock.lock().await;
            if self.shutdown.is_cancelled() || self.intake_load.lock().generation != generation {
                return;
            }
            let batch = looked.into_iter().zip(prepared.into_iter().map(Some)).collect();
            self.attach_waiting(&session, batch).await;
            // The ones in now take their places in the queue, the ones with checks to make
            // start them: the first seed comes within seconds, not after the whole list.
            self.collect(Kind::Intake, &session);
            self.reconcile(Kind::Intake, Some(&session)).await;
        }
        let _guard = self.op_lock.lock().await;
        let (total, began) = {
            let mut load = self.intake_load.lock();
            if load.generation != generation {
                return;
            }
            // Only ones gone from the list can be left: a removal takes them off the wait.
            load.pending.clear();
            (load.total, load.began)
        };
        if self.shutdown.is_cancelled() {
            return;
        }
        self.collect(Kind::Intake, &session);
        self.reconcile(Kind::Intake, Some(&session)).await;
        self.save_logged().await;
        self.publish();
        tracing::info!(
            "The download session took its list of {total} in {:.1} s",
            began.map_or(0.0, |b| b.elapsed().as_secs_f32())
        );
    }

    /// The list in the order it goes into the session (issue #11): what seeds soonest first. One
    /// with saved check data reads a sample of its pieces, any other all of them; a finished one
    /// seeds at once, an unfinished one waits for a place in the queue; what the user stopped, or
    /// what is at its limits, comes last. Within each, the order of the queue.
    async fn load_order(&self) -> Vec<String> {
        let dir = self.data_dir.join("session-intake");
        // One look at the folder, not one at each download.
        let saved: HashSet<String> = tokio::task::spawn_blocking(move || {
            std::fs::read_dir(&dir)
                .map(|entries| {
                    entries
                        .filter_map(|e| e.ok())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default()
        })
        .await
        .unwrap_or_default();
        let pending = self.unloaded();
        let mut order: Vec<(u8, u32, String)> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| pending.contains(&s.info_hash))
            .map(|s| {
                // `.part`: it downloads at once what it lacks (issue #32).
                let sample = Id20::from_str(&s.info_hash).is_ok_and(|id| {
                    ["bitv", "part"].iter().any(|end| saved.contains(&format!("{id:?}.{end}")))
                });
                (load_class(s, sample), s.queue_pos, s.info_hash.clone())
            })
            .collect();
        order.sort();
        order.into_iter().map(|(_, _, hash)| hash).collect()
    }

    /// Puts downloads of the list into the Intake session, with `op_lock` held: each one only
    /// while it still waits to be loaded, as the list has it now, against Air's files and the
    /// other downloads as they are now. One changed in any way since its look at the disk is
    /// looked at again.
    async fn attach_waiting(
        &self,
        session: &Arc<Session>,
        batch: Vec<(Seed, Option<anyhow::Result<attach::Prepared>>)>,
    ) {
        let _air = self.remember_these_air_files(self.air_files_now());
        let conflicts = self.conflicts_now();
        for (looked, prepared) in batch {
            if self.shutdown.is_cancelled() {
                return;
            }
            let hash = looked.info_hash.as_str();
            if !self.waits_to_load(hash) {
                // In already, or gone.
                continue;
            }
            let Ok(seed) = self.seed(hash) else {
                self.loaded(hash);
                continue;
            };
            let prepared = prepared.filter(|_| same_record(&looked, &seed));
            match conflicts.get(hash) {
                Some(path) => {
                    self.record_fault(
                        &seed,
                        anyhow!(
                            "Two downloads use {}. Remove one from the list and keep its files",
                            path.display()
                        ),
                    );
                    self.loaded(hash);
                }
                None => {
                    self.attach_ready(session, &seed, prepared, Vec::new(), false)
                        .await
                }
            }
        }
    }

    /// The user acts on these downloads now (a start, a force start, "Check first"): those still
    /// waiting to be loaded go into the session at once, ahead of the list. Call with `op_lock`
    /// held.
    pub(super) async fn load_now(&self, hashes: &[String]) {
        let Some(session) = self.session(Kind::Intake) else {
            return;
        };
        let pending = self.unloaded();
        if pending.is_empty() {
            return;
        }
        let waiting: Vec<Seed> = {
            let store = self.store.lock();
            hashes
                .iter()
                .filter(|h| pending.contains(*h))
                .filter_map(|h| store.find(h).cloned())
                .collect()
        };
        if waiting.is_empty() {
            return;
        }
        let prepared = self.prepare_many(&waiting).await;
        let batch = waiting.into_iter().zip(prepared.into_iter().map(Some)).collect();
        self.attach_waiting(&session, batch).await;
    }

    /// Why a download has no torrent in its session: at a start it may only wait for its turn.
    pub(super) fn not_open(&self, hash: &str) -> &'static str {
        if self.waits_to_load(hash) {
            "The download waits for its turn to load. Try again in a moment"
        } else {
            "Torrent is not open in the session"
        }
    }

    /// Air's files for the list as it is now: looked up again only when Air's list changed.
    pub(super) fn air_files_now(&self) -> Arc<paths::Owned> {
        let print = self.list_print(Kind::Air);
        let known = self.intake_load.lock().air.clone();
        if let Some((was, files)) = known
            && was == print
        {
            return files;
        }
        let files = Arc::new(self.files_for_kind(Kind::Air));
        self.intake_load.lock().air = Some((print, files.clone()));
        files
    }

    /// The downloads that write the same file as another (`saved_download_conflicts`), for the
    /// list as it is now: both are kept out of the session.
    fn conflicts_now(&self) -> Arc<HashMap<String, PathBuf>> {
        let print = self.list_print(Kind::Intake);
        let known = self.intake_load.lock().conflicts.clone();
        if let Some((was, conflicts)) = known
            && was == print
        {
            return conflicts;
        }
        let seeds: Vec<Seed> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| s.kind == Kind::Intake)
            .cloned()
            .collect();
        let conflicts = Arc::new(self.saved_download_conflicts(&seeds));
        self.intake_load.lock().conflicts = Some((print, conflicts.clone()));
        conflicts
    }

    /// A print of what says whose files are where in one network's list: each torrent, its
    /// folders, its renamed files and the endings of its unfinished ones.
    fn list_print(&self, kind: Kind) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut print = std::collections::hash_map::DefaultHasher::new();
        for seed in self.store.lock().seeds.iter().filter(|s| s.kind == kind) {
            seed.info_hash.hash(&mut print);
            seed.folder.hash(&mut print);
            if let Some(split) = &seed.split {
                split.folder.hash(&mut print);
                split.files.hash(&mut print);
            }
            seed.renames.hash(&mut print);
            seed.deleted_files.keys().for_each(|index| index.hash(&mut print));
            seed.incomplete_suffix.hash(&mut print);
            seed.suffixes_before.hash(&mut print);
        }
        print.finish()
    }
}

/// Where a download goes in the order of `load_order`: 0 first.
fn load_class(seed: &Seed, sample: bool) -> u8 {
    let held = matches!(
        seed.pause_reason,
        Some(
            PauseReason::Manual
                | PauseReason::Ratio
                | PauseReason::DiskGuard
                | PauseReason::Session
        )
    );
    match (held, sample, seed.finished_unix.is_some()) {
        (true, ..) => 4,
        (false, true, true) => 0,
        (false, true, false) => 1,
        (false, false, true) => 2,
        (false, false, false) => 3,
    }
}

/// Seconds left of a step at its pace so far: told once it has gone a few seconds.
fn eta(began: Option<Instant>, done: usize, total: usize) -> Option<u64> {
    let secs = began?.elapsed().as_secs_f64();
    (done > 0 && done < total && secs >= 3.0)
        .then(|| (secs / done as f64 * (total - done) as f64).round() as u64)
}

/// Whether the list still has a download as it was when it was looked at.
fn same_record(looked: &Seed, now: &Seed) -> bool {
    match (serde_json::to_vec(looked), serde_json::to_vec(now)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// How a download that is not loaded yet shows in the list: held by the user or at its limits as
/// it was, otherwise waiting for its turn (a place in the queue is given after it is loaded).
pub(super) fn unloaded_state(seed: &Seed) -> SeedState {
    match seed.pause_reason {
        Some(PauseReason::Manual | PauseReason::DiskGuard | PauseReason::Session) => {
            SeedState::Paused
        }
        Some(PauseReason::Ratio) => SeedState::Done,
        Some(PauseReason::Queue) | None => SeedState::LoadWaiting,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offline(root: &Path) -> Engine {
        let config = Config {
            data_dir: Some(root.join("state")),
            ..Config::default()
        };
        let probe = Arc::new(crate::SystemProbe::new(config.interface.clone()));
        Engine::start_offline(config, probe, tokio::runtime::Handle::current()).unwrap()
    }

    /// A download of one 4-byte file `<name>` into `root/in`, put into the list as a start finds
    /// it: not in any session.
    fn listed(engine: &Engine, root: &Path, name: &str, id: u8) -> Seed {
        let mut bytes = format!(
            "d4:infod6:lengthi4e4:name{}:{name}12:piece lengthi16384e6:pieces20:",
            name.len()
        )
        .into_bytes();
        bytes.extend([id; 20]);
        bytes.extend(b"ee");
        let torrent = root.join(format!("{id}.torrent"));
        std::fs::write(&torrent, &bytes).unwrap();
        let meta = Metainfo::parse(&bytes).unwrap();
        let folder = root.join("in");
        std::fs::create_dir_all(&folder).unwrap();
        let seed = Seed {
            info_hash: meta.info_hash.clone(),
            name: name.to_owned(),
            folder,
            torrent_file: torrent,
            kind: Kind::Intake,
            ..Default::default()
        };
        let sh = &engine.shared;
        sh.metadata.lock().insert(seed.info_hash.clone(), Arc::new(meta));
        sh.store.lock().seeds.push(seed.clone());
        seed
    }

    /// A session of its own, for nothing but taking torrents: no ports, no DHT; its saved piece
    /// data where Intake's is.
    async fn quiet_session(root: &Path) -> Arc<Session> {
        Session::new_with_opts(
            root.join("unused"),
            SessionOptions {
                fastresume: true,
                disable_persistence_restore: true,
                persistence: Some(SessionPersistenceConfig::Json {
                    folder: Some(root.join("state").join("session-intake")),
                }),
                listen: None,
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    /// What each command does to a download the start has not loaded yet (#11): a start, a
    /// force start, "Check first" and a recheck put it into the session at once; a pause and a
    /// removal change the list, which the load follows; what needs the torrent itself says it
    /// waits for its turn. The queue gives no place to one still waiting.
    #[tokio::test]
    async fn commands_on_downloads_not_loaded_yet() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let names = ["paused", "resumed", "forced", "first", "rechecked", "removed", "asked"];
        let seeds: Vec<Seed> = (1..)
            .zip(names)
            .map(|(id, name)| listed(&engine, root, name, id))
            .collect();
        let [paused, resumed, forced, first, rechecked, removed, asked] = &seeds[..] else {
            unreachable!()
        };
        sh.store
            .lock()
            .find_mut(&resumed.info_hash)
            .unwrap()
            .set_pause_reason(Some(PauseReason::Manual));
        sh.store.lock().settings.max_active_downloads = 1;
        let session = quiet_session(root).await;
        sh.wait_for_load(seeds.iter().map(|s| s.info_hash.clone()).collect());
        sh.view.lock().sessions.intake = Some(session.clone());
        let open = |s: &Seed| torrent_handle(Some(&session), &s.info_hash).is_some();
        let reason = |s: &Seed| sh.seed(&s.info_hash).unwrap().pause_reason;

        engine.set_paused(&paused.info_hash, true).await.unwrap();
        assert!(!open(paused) && sh.waits_to_load(&paused.info_hash));
        assert_eq!(reason(paused), Some(PauseReason::Manual));
        engine.set_paused(&resumed.info_hash, false).await.unwrap();
        assert!(open(resumed) && !sh.waits_to_load(&resumed.info_hash));
        engine.set_forced(&forced.info_hash, true).await.unwrap();
        assert!(open(forced));
        engine.check_first(vec![first.info_hash.clone()]).await.unwrap();
        assert!(open(first));
        engine.recheck(&rechecked.info_hash).await.unwrap();
        assert!(open(rechecked));
        engine.remove(&removed.info_hash, false).await.unwrap();
        assert!(!sh.waits_to_load(&removed.info_hash) && sh.seed(&removed.info_hash).is_err());
        let peer = "192.0.2.1:6881".parse().unwrap();
        let error = engine.add_peers(&asked.info_hash, vec![peer]).await.unwrap_err();
        assert!(format!("{error:#}").contains("waits for its turn to load"), "{error:#}");
        let error = engine.reannounce(&asked.info_hash).unwrap_err();
        assert!(format!("{error:#}").contains("waits for its turn to load"), "{error:#}");
        assert!(engine.haves(&asked.info_hash).is_err());

        // The one place of the queue went to one in the session, not to `asked`.
        assert_eq!(reason(asked), None, "its saved state stands");
        sh.publish();
        let state = |s: &Seed| {
            let snap = engine.snapshot();
            snap.torrents.iter().find(|r| r.info_hash == s.info_hash).unwrap().state.clone()
        };
        assert_eq!(state(asked), SeedState::LoadWaiting);
        assert_eq!(state(paused), SeedState::Paused);
        assert_eq!(session.with_torrents(|all| all.count()), 4);
        let places = [resumed, forced, first, rechecked]
            .iter()
            .filter(|s| reason(s).is_none() && !sh.seed(&s.info_hash).unwrap().forced)
            .count();
        assert_eq!(places, 1, "one place, for the downloads in the session only");
    }

    /// Air may take a torrent between two batches of a starting list. The next batch is held
    /// against Air's files as they are then, not as they were at the start or at the batch
    /// before: a download never goes into the regular network over a file Air seeds (#11).
    #[tokio::test]
    async fn a_batch_is_held_against_air_as_it_is_then() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let first = listed(&engine, root, "first", 1);
        let second = listed(&engine, root, "second", 2);
        sh.wait_for_load(HashSet::from([first.info_hash.clone(), second.info_hash.clone()]));
        let session = quiet_session(root).await;
        // The first batch, with Air empty: it goes in, and Air's files are remembered.
        sh.attach_waiting(&session, vec![(first.clone(), None)]).await;
        assert!(torrent_handle(Some(&session), &first.info_hash).is_some());
        assert!(sh.air_files_now().is_empty());
        // Air takes the downloads' folder (a torrent of its own whose files it cannot list
        // takes all of it).
        std::fs::write(root.join("air.torrent"), [0; 64]).unwrap();
        sh.store.lock().seeds.push(Seed {
            info_hash: "cd".repeat(20),
            name: "Original".into(),
            folder: root.join("in"),
            torrent_file: root.join("air.torrent"),
            kind: Kind::Air,
            ..Default::default()
        });
        sh.attach_waiting(&session, vec![(second.clone(), None)]).await;
        assert!(
            torrent_handle(Some(&session), &second.info_hash).is_none(),
            "the second batch saw Air as it was at the first"
        );
        let error = sh.seed_errors.lock().get(&second.info_hash).cloned().unwrap();
        assert!(error.contains("being seeded in Air (Original)"), "{error}");
        assert!(sh.unloaded().is_empty(), "kept out with its reason, it waits no more");
        // The same list: Air's files are not looked up again.
        assert!(Arc::ptr_eq(&sh.air_files_now(), &sh.air_files_now()));
    }

    /// A download a command put into the session already, or one gone from the list, is not
    /// attached again by the batch that looked at it before (#11).
    #[tokio::test]
    async fn a_batch_attaches_only_what_still_waits() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let taken = listed(&engine, root, "taken", 1);
        let gone = listed(&engine, root, "gone", 2);
        let changed = listed(&engine, root, "changed", 3);
        sh.wait_for_load(
            [&taken, &gone, &changed]
                .iter()
                .map(|s| s.info_hash.clone())
                .collect(),
        );
        let session = quiet_session(root).await;
        // Looked at by the batch, then taken by a command meanwhile (a recheck, a move).
        let looked = sh.prepare_many(&[taken.clone(), gone.clone(), changed.clone()]).await;
        sh.attach(&session, &taken, Vec::new(), false).await;
        assert!(!sh.waits_to_load(&taken.info_hash));
        // Gone from the list, and marked finished, after the look: a finished one must have its
        // files, which the look of an unfinished one does not ask for.
        sh.store.lock().seeds.retain(|s| s.info_hash != gone.info_hash);
        sh.store.lock().find_mut(&changed.info_hash).unwrap().finished_unix = Some(1);
        let batch = [taken.clone(), gone.clone(), changed.clone()]
            .into_iter()
            .zip(looked.into_iter().map(Some))
            .collect();
        sh.attach_waiting(&session, batch).await;
        assert!(sh.unloaded().is_empty());
        assert!(torrent_handle(Some(&session), &gone.info_hash).is_none());
        assert!(torrent_handle(Some(&session), &changed.info_hash).is_none());
        let error = sh.seed_errors.lock().get(&changed.info_hash).cloned().unwrap();
        assert!(error.contains("The files are not in"), "looked at again: {error}");
        assert_eq!(
            session.with_torrents(|all| all.count()),
            1,
            "the one taken before, once"
        );
    }

    /// A load begun for a session that has since stopped, or been started again, attaches
    /// nothing: the new session's own load takes the list, each download once. Nor does one
    /// still going when the program closes (#11).
    #[tokio::test]
    async fn a_load_for_another_session_attaches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let seeds = [listed(&engine, root, "one", 1), listed(&engine, root, "two", 2)];
        let hashes: HashSet<String> = seeds.iter().map(|s| s.info_hash.clone()).collect();
        let old = quiet_session(root).await;
        let before = sh.wait_for_load(hashes.clone());
        let session = quiet_session(root).await;
        let now = sh.wait_for_load(hashes.clone());
        sh.clone().load_list(before, old.clone()).await;
        assert_eq!(old.with_torrents(|all| all.count()), 0);
        assert_eq!(sh.unloaded(), hashes, "the new session's list waits for its own load");
        sh.clone().load_list(now, session.clone()).await;
        assert_eq!(session.with_torrents(|all| all.count()), 2);
        assert!(sh.unloaded().is_empty());

        // Stopped: what waited for it waits no more, and a load of it does nothing.
        let other = quiet_session(root).await;
        let generation = sh.wait_for_load(hashes.clone());
        sh.end_load();
        assert!(sh.unloaded().is_empty());
        sh.clone().load_list(generation, other.clone()).await;
        assert_eq!(other.with_torrents(|all| all.count()), 0);
        // Closing: the load stops before its next batch.
        let generation = sh.wait_for_load(hashes);
        sh.shutdown.cancel();
        sh.clone().load_list(generation, other.clone()).await;
        assert_eq!(other.with_torrents(|all| all.count()), 0);
    }

    /// A start tells its step, how far it got and where the downloads are, until its list is in
    /// and the checks it found are done (issue #12). A session without a list, or one that
    /// failed, tells nothing.
    #[tokio::test]
    async fn a_start_tells_its_step_and_where_the_downloads_are() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let seeds: Vec<Seed> = (1..=4)
            .map(|i| listed(&engine, root, &format!("n{i}"), i))
            .collect();
        let up = IntakeLink::Up { listen_port: None };
        let row = |i: usize, state: SeedState| TorrentRow {
            info_hash: seeds[i].info_hash.clone(),
            name: seeds[i].name.clone(),
            kind: Kind::Intake,
            state,
            ..Default::default()
        };
        let counts =
            |s: &Startup| (s.load_waiting, s.check_waiting, s.checking, s.ready, s.seeding);

        sh.open_load();
        let starting = IntakeLink::Starting { reason: String::new() };
        let rows: Vec<_> = (0..4).map(|i| row(i, SeedState::WaitingNetwork)).collect();
        let s = sh.startup(&starting, &rows).unwrap();
        assert_eq!(
            (s.step, s.done, s.total, counts(&s)),
            (StartupStep::Opening, 0, 4, (4, 0, 0, 0, 0))
        );
        let failed = IntakeLink::Error { reason: String::new() };
        assert_eq!(sh.startup(&failed, &rows), None);

        sh.begin_load();
        sh.loaded(&seeds[0].info_hash);
        sh.intake_load.lock().current = Some("n2".into());
        let rows = vec![
            row(0, SeedState::Seeding),
            row(1, SeedState::LoadWaiting),
            row(2, SeedState::LoadWaiting),
            row(3, SeedState::LoadWaiting),
        ];
        let s = sh.startup(&up, &rows).unwrap();
        assert_eq!(
            (s.step, s.done, s.total, counts(&s)),
            (StartupStep::Loading, 1, 4, (3, 0, 0, 0, 1))
        );
        assert_eq!(s.current.as_deref(), Some("n2"));
        assert_eq!(s.eta_secs, None, "too soon to tell");

        for seed in &seeds[1..] {
            sh.loaded(&seed.info_hash);
        }
        let rows = vec![
            row(0, SeedState::Seeding),
            row(1, SeedState::Checking { fraction: 0.5 }),
            row(2, SeedState::CheckWaiting),
            row(3, SeedState::Paused),
        ];
        let s = sh.startup(&up, &rows).unwrap();
        assert_eq!(
            (s.step, s.done, s.total, counts(&s)),
            (StartupStep::Checking, 0, 2, (0, 1, 1, 1, 1))
        );
        assert_eq!(s.current.as_deref(), Some("n2"));
        let rows = vec![
            row(0, SeedState::Seeding),
            row(1, SeedState::Downloading),
            row(2, SeedState::Checking { fraction: 0.1 }),
            row(3, SeedState::Paused),
        ];
        let s = sh.startup(&up, &rows).unwrap();
        assert_eq!((s.step, s.done, s.total), (StartupStep::Checking, 1, 2));
        let rows = vec![
            row(0, SeedState::Seeding),
            row(1, SeedState::Downloading),
            row(2, SeedState::Seeding),
            row(3, SeedState::Paused),
        ];
        assert_eq!(sh.startup(&up, &rows), None);
        // Over: a recheck the user asks for later is no start.
        let rows = vec![row(0, SeedState::Checking { fraction: 0.0 })];
        assert_eq!(sh.startup(&up, &rows), None);

        sh.store.lock().seeds.clear();
        sh.begin_load();
        assert_eq!(sh.startup(&up, &[]), None, "no list, nothing to tell");
    }

    #[test]
    fn a_step_tells_its_time_left_once_it_has_a_pace() {
        let began = Instant::now() - Duration::from_secs(10);
        assert_eq!(eta(Some(began), 100, 400), Some(30));
        assert_eq!(eta(Some(began), 0, 400), None);
        assert_eq!(eta(Some(began), 400, 400), None);
        assert_eq!(eta(Some(Instant::now()), 100, 400), None);
        assert_eq!(eta(None, 100, 400), None);
    }

    /// Saved check data and a finished download go first: they seed within seconds. What the
    /// user stopped goes last (issue #11).
    #[test]
    fn what_seeds_soonest_loads_first() {
        let seed = |finished: bool, reason| {
            let mut s = Seed {
                finished_unix: finished.then_some(1),
                ..Default::default()
            };
            s.set_pause_reason(reason);
            s
        };
        let classes = [
            load_class(&seed(true, None), true),
            load_class(&seed(false, Some(PauseReason::Queue)), true),
            load_class(&seed(true, Some(PauseReason::Queue)), false),
            load_class(&seed(false, None), false),
            load_class(&seed(true, Some(PauseReason::Manual)), true),
            load_class(&seed(false, Some(PauseReason::Ratio)), true),
        ];
        assert_eq!(classes, [0, 1, 2, 3, 4, 4]);
    }
}
