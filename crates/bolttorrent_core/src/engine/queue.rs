//! Which torrents run and which wait: the queue, the pauses and the limits, applied to a session
//! (`reconcile`). The line of checks is in `check_queue.rs`, the seeding places in `rotation.rs`.

use super::*;

impl Engine {
    pub fn set_paused(&self, hash: &str, paused: bool) -> Answer<()> {
        let one = self.pause_one(hash, paused);
        self.on_rt(async move { one.await.map(drop) })
    }

    /// Applies a disk guard decision only while the torrent still matches the checked folder
    /// and pause ownership. The operation lock serializes it against user actions.
    pub fn set_disk_guard_paused(&self, hash: &str, folder: &Path, paused: bool) -> Answer<bool> {
        let hash = hash.to_owned();
        let folder = folder.to_owned();
        self.run(|sh| async move { sh.set_disk_guard_paused(&hash, &folder, paused).await })
    }

    pub fn move_in_queue(&self, hash: &str, new_pos: usize) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.move_in_queue(&hash, new_pos).await })
    }

    /// A forced download starts now and ignores the download and seed queues until paused.
    pub fn set_forced(&self, hash: &str, forced: bool) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_forced(&hash, forced).await })
    }
}

impl Shared {
    pub(super) async fn reconcile(&self, kind: Kind, session: Option<&Arc<Session>>) -> bool {
        let mut changed = false;
        // Not in the session yet: they take no place in the queue and are not started, and their
        // saved state stands until they are in (issue #11).
        let unloaded = match kind {
            Kind::Intake => self.unloaded(),
            Kind::Air => HashSet::new(),
        };
        let decided = {
            // Taken before the store: downloads whose files are being moved right now.
            let moving: HashSet<String> = self.moving.lock().keys().cloned().collect();
            let mut store = self.store.lock();
            let max_active = store.settings.max_active_downloads;
            let max_seeds = store.settings.max_active_seeds;
            let session_paused = store.paused_sessions.contains(&kind);
            // Share limits, the overall queue cap and slow torrents (`share`).
            let settings = store.settings.clone();
            let share = &settings.share;
            let total_ok = |total: u32| share.max_active_torrents.is_none_or(|max| total < max);
            let mut watch = self.share_watch.lock();
            let now = Instant::now();
            let metadata = self.metadata.lock();
            let errors = self.seed_errors.lock();
            let mut telemetry = self.telemetry.lock();
            // Issue #37: the seeding places by what the swarm needs, when that is on.
            let rotates = kind == Kind::Intake && rotation::is_on(&settings);
            let kept = if rotates {
                rotation::kept_places(&store.seeds, &unloaded)
            } else {
                0
            };
            let mut seeds: Vec<_> = store
                .seeds
                .iter_mut()
                .filter(|seed| seed.kind == kind && !unloaded.contains(&seed.info_hash))
                .collect();
            // Downloads first: with a cap on all active torrents they get the places first.
            seeds.sort_by_key(|s| (s.finished_unix.is_some(), s.queue_pos));
            if kind == Kind::Intake {
                let tick = rotation::Tick {
                    settings: &settings,
                    session,
                    errors: &errors,
                    telemetry: &telemetry,
                    loaded: unloaded.is_empty(),
                    now,
                };
                seeds = self.rotate(seeds, &tick);
            }
            let mut holders = Vec::new();
            let mut occupied = 0;
            let mut seeding = 0;
            let mut total = 0u32;
            let mut pause = Vec::new();
            let mut resume = Vec::new();
            let mut superseed = Vec::new();
            for seed in seeds {
                let obs = telemetry.observed.get(&seed.info_hash);
                let errored =
                    errors.contains_key(&seed.info_hash) || obs.is_some_and(|o| o.errored);
                let seen_finished = obs.and_then(|o| o.finished);
                let before = seed.pause_reason;
                // A manual resume, force start or release by the disk guard only lifts
                // that hold. The session itself still has to be resumed.
                if session_paused && session_ctl::session_may_stop(seed) {
                    seed.set_pause_reason(Some(PauseReason::Session));
                }
                let held = matches!(
                    seed.pause_reason,
                    Some(
                        PauseReason::Manual
                            | PauseReason::Ratio
                            | PauseReason::DiskGuard
                            | PauseReason::Session
                    )
                );
                let selected_bytes = selected_seed_bytes(seed, &metadata);
                let mut stopped = false;
                if before == Some(PauseReason::Ratio)
                    && seed.kind == Kind::Intake
                    && seed.finished_unix.is_some()
                    && !moving.contains(&seed.info_hash)
                {
                    // Stopped at its limits by a removing action that did not happen (it
                    // failed, the files were being moved, the program stopped first): again.
                    crate::share::retry_removal(&mut watch, seed, selected_bytes, &settings, now);
                }
                if !held
                    && seed.finished_unix.is_some()
                    && let Some((text, stops)) =
                        reach_limit(seed, selected_bytes, &settings, &mut watch, now)
                {
                    if stops {
                        stopped = true;
                    } else {
                        superseed.push(seed.info_hash.clone());
                        changed = true;
                    }
                    telemetry.record_event(EventKind::RatioReached, Some(seed), &text);
                }
                if seed.kind == Kind::Intake && !held && !stopped {
                    // Until this session has looked at the pieces (new session, recheck), the
                    // stored state stands: a finished download must not take a queue slot or
                    // wait in the queue just because it has not been checked again yet.
                    let finished = seen_finished.unwrap_or(seed.finished_unix.is_some());
                    // Running slower than the thresholds for a while: takes no place.
                    let rates = (before.is_none() && share.skip_slow)
                        .then(|| live_rates(session, &seed.info_hash))
                        .flatten();
                    let slow = watch.slow(
                        &seed.info_hash,
                        rates.is_some(),
                        rates.unwrap_or_default(),
                        share,
                        now,
                    );
                    // Issue #62: it asks nobody for anything until it has looked on the disk, so it
                    // takes no place from one that downloads.
                    let looks = !finished
                        && torrent_handle(session, &seed.info_hash)
                            .is_some_and(|h| h.waits_for_its_own_reads());
                    if errored || seed.forced || slow || looks {
                        // A forced one ignores the queues and takes no place in them.
                        seed.set_pause_reason(None);
                    } else if !finished {
                        if occupied < max_active && total_ok(total) {
                            occupied += 1;
                            total += 1;
                            seed.set_pause_reason(None);
                        } else {
                            seed.set_pause_reason(Some(PauseReason::Queue));
                        }
                    } else if max_seeds.is_none_or(|max| seeding + kept < max)
                        && total_ok(total + kept)
                    {
                        // Finished and under its limits: seeds while there is a place.
                        seeding += 1;
                        total += 1;
                        if rotates {
                            holders.push(seed.info_hash.clone());
                        }
                        seed.set_pause_reason(None);
                    } else {
                        seed.set_pause_reason(Some(PauseReason::Queue));
                    }
                } else {
                    watch.forget(&seed.info_hash);
                }
                changed |= before != seed.pause_reason;
                if let Some(handle) = torrent_handle(session, &seed.info_hash) {
                    if seed.paused && !handle.is_paused() && !errored {
                        pause.push((seed.clone(), handle));
                    } else if !seed.paused && handle.is_paused() && !errored {
                        resume.push((seed.clone(), handle));
                    }
                }
            }
            if rotates {
                let holders = holders.iter().map(String::as_str);
                self.rotation.lock().ranks.settle(holders, now);
            }
            Decided { pause, resume, superseed }
        };
        if let Some(session) = session {
            self.carry_out(kind, session, decided).await;
        }
        changed
    }

    /// Stops and starts in the session what `reconcile` decided.
    async fn carry_out(&self, kind: Kind, session: &Arc<Session>, decided: Decided) {
        let Decided { pause, resume, superseed } = decided;
        for hash in superseed {
            if let Some(handle) = torrent_handle(Some(session), &hash) {
                handle.set_super_seeding(true);
            }
        }
        for (seed, handle) in pause {
            if let Err(e) = asked::pause_handle(session, &handle).await {
                self.record_fault(&seed, e.context("Could not pause torrent"));
            }
        }
        let resume = self.queue_checks(kind, session, resume);
        self.start_these(kind, session, resume).await;
    }

    /// Starts them, those the user has just started first.
    pub(super) async fn start_these(
        &self,
        kind: Kind,
        session: &Arc<Session>,
        mut resume: Vec<(Seed, Arc<ManagedTorrent>)>,
    ) {
        // Issue #50: what the user has just started goes first. While another command waits,
        // one more is started and the others are left to the next look, a second later: on a
        // busy disk each takes long.
        let wanted = |seed: &Seed| self.asked.is(&seed.info_hash, Asked::Start);
        resume.sort_by_key(|(seed, _)| !wanted(seed));
        let mut one_more = true;
        for (seed, handle) in resume {
            if self.asked.is(&seed.info_hash, Asked::Pause) {
                continue;
            }
            if self.asked.somebody_waits()
                && !wanted(&seed)
                && matches!(handle.stats().state, TorrentStatsState::Paused)
                && !std::mem::take(&mut one_more)
            {
                continue;
            }
            // One waiting for its check was looked at as it came into the session; it may have
            // waited for long when the user starts it.
            if kind == Kind::Intake
                && seed.finished_unix.is_some()
                && (matches!(handle.stats().state, TorrentStatsState::Paused)
                    || self.check_first.lock().contains(&seed.info_hash))
                && let Ok(meta) = self.metainfo(&seed.info_hash)
                && let Err(e) = paths::ensure_files_in_place(&seed, &meta)
            {
                self.record_fault(&seed, e);
                continue;
            }
            if matches!(handle.stats().state, TorrentStatsState::Initializing { .. }) {
                self.telemetry
                    .lock()
                    .observed
                    .entry(seed.info_hash.clone())
                    .or_default()
                    .checking = true;
            }
            if let Err(e) = session.unpause(&handle).await {
                self.record_fault(&seed, e.context("Could not start torrent"));
            }
        }
    }

    async fn set_disk_guard_paused(
        self: &Arc<Self>,
        hash: &str,
        folder: &Path,
        paused: bool,
    ) -> anyhow::Result<bool> {
        if self.directs.has(hash) {
            return Ok(self.guard_direct(hash, folder, paused));
        }
        let _guard = self.op_lock.lock().await;
        let session = self.collected(Kind::Intake);
        let guard = Some(PauseReason::DiskGuard);
        {
            let mut store = self.store.lock();
            let Some(seed) = store.find_mut(hash) else {
                return Ok(false);
            };
            if seed.kind != Kind::Intake
                || seed.folder != folder
                || seed.pause_reason != if paused { None } else { guard }
                || paused
                    && (seed.finished_unix.is_some()
                        || !torrent_handle(session.as_ref(), hash).is_some_and(|handle| {
                            matches!(handle.stats().state, TorrentStatsState::Live)
                        }))
            {
                return Ok(false);
            }
            seed.set_pause_reason(if paused { guard } else { None });
        }
        // The data folder may be on the full drive too, so pausing cannot depend on saving it.
        if let Err(e) = self.finish_action(Kind::Intake).await {
            tracing::warn!("Could not save disk guard state for {hash}: {e:#}");
        }
        Ok(true)
    }

    async fn move_in_queue(&self, hash: &str, new_pos: usize) -> anyhow::Result<()> {
        let _guard = self.op_lock.lock().await;
        self.collected(Kind::Intake);
        {
            let mut store = self.store.lock();
            let mut indices: Vec<_> = store
                .seeds
                .iter()
                .enumerate()
                .filter(|(_, s)| s.kind == Kind::Intake && s.finished_unix.is_none())
                .map(|(i, _)| i)
                .collect();
            indices.sort_by_key(|&i| store.seeds[i].queue_pos);
            let current = indices
                .iter()
                .position(|&i| store.seeds[i].info_hash == hash)
                .context("Only incomplete downloads can be moved in the queue")?;
            let positions: Vec<_> = indices
                .iter()
                .map(|&i| (i, store.seeds[i].queue_pos))
                .collect();
            let i = indices.remove(current);
            indices.insert(new_pos.min(indices.len()), i);
            for (i, &(_, rank)) in indices.into_iter().zip(&positions) {
                store.seeds[i].queue_pos = rank;
            }
            if let Err(e) = store.save() {
                for (i, rank) in positions {
                    store.seeds[i].queue_pos = rank;
                }
                return Err(e);
            }
        }
        self.finish_action(Kind::Intake).await
    }

    pub(super) async fn set_forced(self: &Arc<Self>, hash: &str, forced: bool) -> anyhow::Result<()> {
        if self.directs.has(hash) {
            self.force_direct(hash, forced);
            return Ok(());
        }
        let ticket = forced.then(|| self.asked.ask(Asked::Start, self.in_list([hash])));
        let _guard = self.my_turn().await;
        if forced {
            self.check_soon(hash);
        }
        self.collected(Kind::Intake);
        let settings = self.store.lock().settings.clone();
        let metadata = self.metadata.lock().clone();
        self.edit_seed(hash, |seed| {
            ensure!(
                seed.kind == Kind::Intake,
                "Force start is available only for downloads. Air torrents never wait in a queue"
            );
            ensure!(
                !forced || seed.found_part.is_none(),
                relocate::REST_FIRST
            );
            seed.forced = forced;
            if forced && seed.paused {
                // Force start starts it, like resuming, whatever had stopped it: past its limits
                // it would stop again at once.
                let bytes = selected_seed_bytes(seed, &metadata);
                if !batch::resume_past_limits(seed, &metadata, &settings)
                    && crate::share::stops_at_once(seed, bytes, &settings)
                {
                    seed.clear_share_limits();
                }
                seed.set_pause_reason(None);
            }
            Ok(())
        })?;
        if forced {
            // Started now, also when the start has not loaded it yet.
            self.load_now(&[hash.to_owned()]).await;
        }
        let done = self.finish_action(Kind::Intake).await;
        if ticket.is_some() {
            // What the window hears next is what came of it.
            drop(ticket);
            self.publish();
        }
        done
    }
}

/// What a look at the queue decided, for the session to carry out.
struct Decided {
    pause: Vec<(Seed, Arc<ManagedTorrent>)>,
    resume: Vec<(Seed, Arc<ManagedTorrent>)>,
    /// These seed on past their limit, super seeding.
    superseed: Vec<String>,
}

/// What is done to a finished torrent that has reached a share limit: a word on it for its event,
/// and whether it stops (else it seeds on, super seeding).
fn reach_limit(
    seed: &mut Seed,
    selected_bytes: u64,
    settings: &EngineSettings,
    watch: &mut crate::share::Watch,
    now: Instant,
) -> Option<(String, bool)> {
    use crate::share::ShareAction;
    let limits = crate::share::resolve(seed, settings);
    let hit = crate::share::reached(seed, selected_bytes, &limits)?;
    if limits.action == ShareAction::SuperSeed {
        if seed.super_seeding {
            return None;
        }
        seed.super_seeding = true;
        return Some((format!("{} · super seeding on", hit.text()), false));
    }
    seed.set_pause_reason(Some(PauseReason::Ratio));
    let with_files = limits.action == ShareAction::RemoveWithFiles;
    if limits.action != ShareAction::Stop {
        watch.queue_removal(&seed.info_hash, with_files, now);
    }
    let text = match limits.action {
        ShareAction::Remove => format!("{} · removing", hit.text()),
        ShareAction::RemoveWithFiles => format!("{} · removing with files", hit.text()),
        _ => hit.text().to_owned(),
    };
    Some((text, true))
}

/// (upload, download) bytes per second of a live torrent; None when it is not live.
fn live_rates(session: Option<&Arc<Session>>, hash: &str) -> Option<(u64, u64)> {
    let stats = torrent_handle(session, hash)?.stats();
    let live = stats.live.as_ref()?;
    Some((live.upload_speed.as_bytes(), live.download_speed.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A download its session has not taken yet says so ("Waiting to load"), unless the user
    /// stopped it or it reached its limits; it takes no place in the queue, and the queue does
    /// not touch its saved state (issues #11, #12).
    #[tokio::test]
    async fn a_download_not_loaded_yet_waits_apart_from_the_queue() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            data_dir: Some(dir.path().into()),
            ..Config::default()
        };
        {
            let mut store = Store::load(config.data_dir().join("seeds.json")).unwrap();
            for (i, reason) in [
                None,
                Some(PauseReason::Queue),
                Some(PauseReason::Manual),
                Some(PauseReason::Ratio),
                None,
            ]
            .into_iter()
            .enumerate()
            {
                let mut seed = Seed {
                    info_hash: format!("{i:040}"),
                    name: format!("Pack {i}"),
                    folder: dir.path().join("downloads"),
                    torrent_file: dir.path().join("missing.torrent"),
                    kind: Kind::Intake,
                    queue_pos: i as u32,
                    finished_unix: (reason == Some(PauseReason::Ratio)).then_some(5),
                    ..Default::default()
                };
                seed.set_pause_reason(reason);
                store.seeds.push(seed);
            }
            store.settings.max_active_downloads = 1;
            store.save().unwrap();
        }
        let probe = Arc::new(crate::SystemProbe::new(config.interface.clone()));
        let engine =
            Engine::start_offline(config, probe, tokio::runtime::Handle::current()).unwrap();
        let sh = engine.shared.clone();
        let hash = |i: usize| format!("{i:040}");
        sh.wait_for_load((0..4).map(hash).collect());
        sh.publish();
        let states = |engine: &Engine| -> Vec<SeedState> {
            engine.snapshot().torrents.iter().map(|r| r.state.clone()).collect()
        };
        use SeedState as S;
        assert_eq!(
            states(&engine),
            [S::LoadWaiting, S::LoadWaiting, S::Paused, S::Done, S::WaitingNetwork]
        );
        // The one place of the queue goes to the only download loaded, the last one.
        sh.reconcile(Kind::Intake, None).await;
        let reasons = |sh: &Shared| -> Vec<Option<PauseReason>> {
            sh.store.lock().seeds.iter().map(|s| s.pause_reason).collect()
        };
        assert_eq!(
            reasons(&sh),
            [
                None,
                Some(PauseReason::Queue),
                Some(PauseReason::Manual),
                Some(PauseReason::Ratio),
                None
            ]
        );
        sh.publish();
        assert_eq!(states(&engine)[..2], [S::LoadWaiting, S::LoadWaiting]);
        // Loaded (or gone), it waits no more; a stop of the session ends the wait of the rest.
        sh.loaded(&hash(0));
        sh.reconcile(Kind::Intake, None).await;
        assert_eq!(reasons(&sh)[0], None, "first in the queue, it takes the place");
        assert_eq!(reasons(&sh)[4], Some(PauseReason::Queue));
        sh.end_load();
        sh.publish();
        assert_eq!(states(&engine)[1], S::Queued);
    }
}
