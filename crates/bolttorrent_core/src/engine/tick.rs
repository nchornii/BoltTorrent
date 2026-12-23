//! The look at the sessions once a second and after each command: what they did goes into the
//! list (`collect`), and the list, the events and the chart go to the disk. Which torrents run is
//! decided next, in `queue.rs`.

use librqbit::TorrentStats;

use super::*;
use crate::telemetry::Fetching;

/// How long the once-a-second look waits for a command or a starting session to let go of
/// `op_lock` before it gives up this second and only publishes.
const TICK_LOCK_WAIT: Duration = Duration::from_millis(400);

impl Shared {
    pub(super) async fn tick(self: &Arc<Self>) {
        if let Some(intake) = self.session(Kind::Intake) {
            // Issue #62: what nobody waits for is read once the whole list is in.
            intake.hold_quiet_reads(!self.intake_load.lock().pending.is_empty());
        }
        // A long command, or a session that starts, may hold the lock for a while. Waiting for
        // it here stopped the loop that publishes, and the window and the Web API showed an old
        // second all that time. A short one is waited for; a long one costs this second's look,
        // and the window still gets the snapshot.
        let Ok(guard) = tokio::time::timeout(TICK_LOCK_WAIT, self.op_lock.lock()).await else {
            self.publish();
            return;
        };
        let sessions = self.view.lock().sessions.clone();
        let mut changed = false;
        for kind in [Kind::Air, Kind::Intake] {
            let session = sessions.get(kind);
            changed |= session.is_some_and(|s| self.collect(kind, s));
            changed |= self.reconcile(kind, session).await;
        }
        changed |= self.sync_disk_names(sessions.get(Kind::Intake));
        changed |= self.run_upload_rechecks().await;
        changed |= self.run_placing().await;
        self.run_motw();
        self.run_directs();
        self.flush_sample();
        self.look_for_more_peers(sessions.get(Kind::Intake));
        if changed {
            self.save_logged().await;
        } else {
            self.save_events();
        }
        self.start_recoveries();
        self.start_pending_moves();
        self.look_after_parts();
        self.let_go_of_old();
        self.start_share_removals();
        self.start_scrapes();
        // Issue #63: a command that waits goes on while the rows of a long list are made. They show what
        // is so now, as the ones of the half second do.
        drop(guard);
        self.publish();
    }

    /// The session of `kind`, if it runs; what it did up to now is in the list.
    pub(super) fn collected(&self, kind: Kind) -> Option<Arc<Session>> {
        let session = self.session(kind)?;
        self.collect(kind, &session);
        Some(session)
    }

    pub(super) fn collect(&self, kind: Kind, session: &Arc<Session>) -> bool {
        let mut store = self.store.lock();
        let move_done_to = store.settings.move_completed_to.is_some();
        let adding = store.settings.adding.clone();
        let motw = store.settings.behaviour.mark_of_the_web;
        let metadata = self.metadata.lock();
        let mut telemetry = self.telemetry.lock();
        let mut changed = false;
        let now = Instant::now();
        let at_unix = unix_now();
        for seed in store.seeds.iter_mut().filter(|seed| seed.kind == kind) {
            let Some(handle) = torrent_handle(Some(session), &seed.info_hash) else {
                continue;
            };
            let stats = handle.stats();
            let peers = stats
                .live
                .as_ref()
                .map_or(0, |live| live.snapshot.peer_stats.live);
            let (up_before, seeding_before) = (seed.uploaded_total, seed.seeding_secs);
            let down_before = seed.downloaded_total;
            telemetry.add_traffic(seed, handle.traffic_totals(), peers, at_unix);

            let obs = telemetry
                .observed
                .get_mut(&seed.info_hash)
                .expect("traffic registers the observation");
            let checking = matches!(stats.state, TorrentStatsState::Initializing { .. });
            let has_pieces = matches!(
                stats.state,
                TorrentStatsState::Live | TorrentStatsState::Paused
            );
            // Issue #32: it downloads, and some of its files still wait for their check.
            let unread = stats.rest.is_some();
            let checked = has_pieces && !unread;
            let check_done = obs.checking && checked;
            obs.checking = (obs.checking && (checking || unread))
                || matches!(
                    stats.state,
                    TorrentStatsState::Initializing { paused: false }
                );
            let previous_finished = obs.finished;
            if has_pieces {
                obs.finished = Some(stats.finished);
            }
            let errored = matches!(stats.state, TorrentStatsState::Error);
            let new_error = errored && !obs.errored;
            obs.errored = errored;
            // Issue #21: pieces taken on trust and not hashed yet are no confirmation: a session
            // restarted for a setting would take them plainly.
            let unverified = handle.unverified_pieces();
            // Confirmed in this run before it went into this session (a restart for a setting, a
            // torrent brought back): nothing was read again, so there is no check to tell of.
            let read = !self.verified.lock().contains_key(&seed.info_hash);
            if checked && unverified == 0 {
                self.verified
                    .lock()
                    .insert(seed.info_hash.clone(), seed.folder.clone());
                if seed.marked_complete {
                    // Every piece it has was hashed in this run: its bitfield is a checked one now.
                    seed.marked_complete = false;
                    changed = true;
                }
            } else if errored || unverified > 0 || unread {
                self.verified.lock().remove(&seed.info_hash);
            }
            if checked || errored {
                // Its check is over: no longer first in line for one.
                self.check_first.lock().remove(&seed.info_hash);
            }
            if has_pieces || errored {
                // What was found of its files is used up: a later check (after an error) reads
                // as ever.
                self.paused_checks.lock().remove(&seed.info_hash);
                self.absent_files.lock().remove(&seed.info_hash);
            }
            let seeding = matches!(stats.state, TorrentStatsState::Live)
                && stats.finished
                && !handle.is_paused();
            obs.count_seeding(seed, seeding, now);
            crate::share::count_idle(
                seed,
                seed.seeding_secs.saturating_sub(seeding_before),
                seed.uploaded_total > up_before,
            );
            let live = matches!(stats.state, TorrentStatsState::Live) && !handle.is_paused();
            obs.note_running(live, now);
            let nothing_to_fetch = stats.rest.is_some_and(|rest| rest.missing_bytes == 0)
                || handle.waits_for_its_own_reads();
            let fetching = if seed.paused || errored || (has_pieces && stats.finished) {
                Fetching::Over
            } else if live && !nothing_to_fetch {
                Fetching::Going
            } else {
                Fetching::Held
            };
            obs.count_stall(seed, fetching, seed.downloaded_total > down_before, now);
            if check_done {
                // What was found of chosen files before (issue #42) is not newer than this.
                self.file_checks.forget(&seed.info_hash);
            }
            if check_done && read {
                let text = check_text(handle.unproven_pieces());
                telemetry.record_event(EventKind::CheckDone, Some(seed), &text);
                self.journal_checked(&seed.info_hash, &stats);
            }
            if new_error {
                telemetry.record_event(
                    EventKind::TorrentError,
                    Some(seed),
                    stats.error.as_deref().unwrap_or("Torrent error"),
                );
            }
            for (tracker, error) in handle.take_tracker_failures() {
                let text = format!("{} · {}", host_of(&tracker), sanitize(&error));
                telemetry.record_event(EventKind::TrackerError, Some(seed), &text);
            }
            // Issue #21: a piece taken on trust failed before upload. Nothing of it was sent; the
            // download is checked again in full, once, at the end of this tick.
            let failures = handle.take_upload_check_failures();
            if !failures.is_empty() {
                for failure in failures.iter().take(3) {
                    let text = upload_failure_text(failure);
                    telemetry.record_event(EventKind::TorrentError, Some(seed), &text);
                }
                if seed.kind == Kind::Intake {
                    self.rechecks_due.lock().insert(seed.info_hash.clone());
                }
            }
            // Completed now: the first time this download has every chosen piece (a fast
            // download can finish between two looks, so not only after a look that saw it
            // unfinished).
            let completed = has_pieces
                && stats.finished
                && seed.kind == Kind::Intake
                && seed.finished_unix.is_none();
            changed |= self.placing_collected(
                seed,
                matches!(stats.state, TorrentStatsState::Live) && !unread,
                completed,
                &adding,
            );
            if completed && motw {
                self.motw_due(seed);
            }
            if has_pieces && stats.finished {
                let first_look = previous_finished.is_none();
                changed |= self.whole_now(seed, &mut telemetry, first_look, move_done_to, motw, at_unix);
            } else if has_pieces {
                changed |= not_whole_now(seed, &mut telemetry, &metadata, &stats);
            }
            let selected_bytes = selected_seed_bytes(seed, &metadata);
            changed |= telemetry.update_copy_marks(seed, selected_bytes, at_unix);
        }
        if kind == Kind::Air {
            let incoming = session.stats_snapshot().counters.incoming;
            telemetry.count_air(&mut store.air_hours, incoming, at_unix);
        }
        changed
    }

    /// Every chosen file of it is there: said when it was not before, and queued for its move to
    /// its own folder when it has one to go to. Whether its record changed.
    fn whole_now(
        &self,
        seed: &mut Seed,
        telemetry: &mut Telemetry,
        first_look: bool,
        move_done_to: bool,
        motw: bool,
        at_unix: u64,
    ) -> bool {
        // Every file is there, whatever was missing before.
        let mut changed = std::mem::take(&mut seed.fetch_again);
        changed |= seed.found_part.take().is_some();
        // Finished now, and by downloading: files that were there already (a torrent
        // added over them, a check of all of them, one marked complete by hand) are no
        // "Download complete".
        let just_done = seed.kind == Kind::Intake
            && seed.finished_unix.is_none()
            && !seed.marked_complete
            && seed.downloaded_total > 0;
        let mut queued = false;
        if seed.finished_unix.is_none() {
            seed.finished_unix = Some(at_unix);
            changed = true;
            // Files kept apart (`Seed::split`) come into its folder then too. A folder
            // pointed at by hand stays where it is.
            let moves = (move_done_to && !seed.folder_by_hand)
                || seed.final_folder.is_some()
                || seed.split.is_some();
            if seed.kind == Kind::Intake && moves {
                seed.move_due = true;
                seed.done_due = just_done;
                // Reported done after the move (`report_done`), so what runs on
                // completion finds the files where they stay.
                self.waits_to_move(&seed.info_hash);
                self.pending_moves.lock().push_back(PendingMove {
                    hash: seed.info_hash.clone(),
                    from: seed.folder.clone(),
                    finished_unix: at_unix,
                    done_event: just_done,
                });
                queued = true;
            }
        } else if let Some(finished_unix) = seed.finished_unix
            && (seed.final_folder.is_some() || seed.move_due || seed.split.is_some())
            && self.final_move_due(&seed.info_hash, first_look)
        {
            // Finished before the program stopped, and not moved yet; or its move
            // failed and is tried again.
            if seed.done_due {
                self.waits_to_move(&seed.info_hash);
            }
            if motw && seed.move_due && first_look {
                // It waited for the move too.
                self.motw_due(seed);
            }
            self.pending_moves.lock().push_back(PendingMove {
                hash: seed.info_hash.clone(),
                from: seed.folder.clone(),
                finished_unix,
                done_event: seed.done_due,
            });
        }
        if just_done && !queued {
            telemetry.record_event(
                EventKind::DownloadDone,
                Some(seed),
                "Download complete",
            );
        }
        changed
    }

    pub(super) fn flush_sample(&self) {
        let local = chrono::Local::now();
        let (sample, detail) = self.telemetry.lock().tick(local.timestamp().max(0) as u64);
        let mut store = self.store.lock();
        let day = store
            .daily
            .entry(local.format("%Y-%m-%d").to_string())
            .or_default();
        day.add_traffic(
            sample.up,
            sample.down,
            detail.air,
            chrono::Timelike::hour(&local),
            detail.peers,
        );
        store.trim_daily();
    }

    pub(super) async fn save(&self) -> anyhow::Result<()> {
        let receipt = self.store.lock().enqueue()?;
        receipt.await.context("Torrent list writer stopped")?.context("Could not save seeds.json")?;
        self.save_events();
        Ok(())
    }

    /// The journal is written again with the next change or second: that it could not be written
    /// now (an antivirus holds the file) fails no command that worked.
    pub(super) fn save_events(&self) {
        if let Err(e) = self.telemetry.lock().save_events() {
            tracing::warn!("Could not save events.json: {e:#}");
        }
    }

    /// Writes the chart's long history; blocks, so never on the tick.
    pub(super) fn save_trend(&self) {
        let _file = self.trend_file.lock();
        let trend = self.telemetry.lock().trend();
        if let Err(e) = trend.save(&self.data_dir) {
            tracing::warn!("Could not save speeds.json: {e:#}");
        }
    }

    pub(super) async fn save_logged(&self) {
        if let Err(e) = self.save().await {
            tracing::warn!("{e:#}");
        }
    }
}

/// What a check that is over is told as. `unproven`: how many pieces are all that is missing and
/// could not be hashed, for want of the bytes of files left out (issue #54).
fn check_text(unproven: u32) -> String {
    let done = "File check complete";
    if unproven == 0 {
        return done.to_owned();
    }
    // No ": " in it: the window translates it link by link.
    format!(
        "{done}. Everything that could be checked is fine. Pieces that could not be checked {unproven}, \
         because they also hold bytes of files that are not downloaded and not on the disk. They will \
         be downloaded again. If you know that your files are whole, choose \"Mark as complete\""
    )
}

/// Something of its chosen files is missing: a finished one is so no more, and one whose files are
/// not there at all waits for the user (`again.rs`). Whether its record changed.
fn not_whole_now(
    seed: &mut Seed,
    telemetry: &mut Telemetry,
    metadata: &HashMap<String, Arc<Metainfo>>,
    stats: &TorrentStats,
) -> bool {
    if seed.finished_unix.is_some()
        && seed.kind == Kind::Intake
        && let Some(meta) = metadata.get(&seed.info_hash)
        && let Some(found) = again::not_its_files(seed, meta, &stats.file_progress)
    {
        let text = format!("Files in {}: {}", found.folder.display(), found.summary());
        telemetry.record_event(EventKind::CheckDone, Some(seed), &text);
        seed.found_part = Some(found);
        seed.forced = false;
        seed.set_pause_reason(Some(PauseReason::Manual));
    }
    let mut changed = seed.finished_unix.take().is_some();
    (seed.move_due, seed.done_due) = (false, false);
    if seed.pause_reason == Some(PauseReason::Ratio) {
        seed.set_pause_reason(None);
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A starting session holds `op_lock` while it attaches its list, minutes on thousands of
    /// torrents. The once-a-second look must not wait for it: it stood in the loop that
    /// publishes, and the window and the Web API saw nothing new all that time (issue #11).
    #[tokio::test]
    async fn the_look_does_not_wait_for_a_long_start() {
        let dir = tempfile::tempdir().unwrap();
        let engine = offline_in(dir.path());
        let sh = engine.shared.clone();
        let _start = sh.op_lock.lock().await;
        sh.wait_for_load((0..3163).map(|i| i.to_string()).collect());
        for i in 0..7 {
            sh.loaded(&i.to_string());
        }
        tokio::time::timeout(Duration::from_secs(5), sh.tick())
            .await
            .expect("the look waited for the start");
        let startup = engine.snapshot().startup.clone().unwrap();
        assert_eq!((startup.step, startup.done, startup.total), (StartupStep::Loading, 7, 3163));
    }

    /// Issue #63: with thousands of torrents their rows take a while, and a command does not wait for them.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_command_does_not_wait_for_the_rows_of_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let engine = offline_in(dir.path());
        let sh = engine.shared.clone();
        // Whoever makes the rows needs these, and gets them when this test lets go.
        let held = sh.peer_upload_samples.lock();
        let tick = tokio::spawn({
            let sh = sh.clone();
            async move { sh.tick().await }
        });
        // Its look is over once the chart has its second.
        let looked = || sh.telemetry.lock().sample().is_some();
        for _ in 0..500 {
            if looked() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let free = (0..500).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            sh.op_lock.try_lock().is_ok()
        });
        assert!(free && !tick.is_finished(), "the lock of the commands is held for the rows");
        drop(held);
        tick.await.unwrap();
    }
}
