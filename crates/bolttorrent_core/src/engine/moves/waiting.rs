//! The finished downloads that wait to be moved to their own folder (`move_completed_to`, the
//! folder after "incomplete"), and the one worker that moves them one after another. Started by the tick.

use super::*;

/// A finished download waiting to be moved to `move_completed_to`.
pub(in crate::engine) struct PendingMove {
    pub(in crate::engine) hash: String,
    /// A later manual move takes priority over this queued completion.
    pub(in crate::engine) from: PathBuf,
    pub(in crate::engine) finished_unix: u64,
    /// Its "Download complete" event waits for the move, so the program run on completion
    /// gets the folder the files are in.
    pub(in crate::engine) done_event: bool,
}

/// Lowers the "a worker runs the pending moves" flag when the worker ends, however it ends.
pub(super) struct WorkerFlag<'a>(pub(super) &'a AtomicBool);

impl Drop for WorkerFlag<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// A download's place in `moving_soon`, given up when its turn is over, however it ends.
pub(super) struct Turn<'a>(pub(super) &'a Mutex<HashSet<String>>, pub(super) String);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.lock().remove(&self.1);
    }
}

/// A move refused only because another move is putting files where this one would: tried
/// again once that move is over.
#[derive(Debug)]
pub(in crate::engine) struct MoveBusy(pub(in crate::engine) String);

impl std::fmt::Display for MoveBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MoveBusy {}

impl Shared {
    /// Moves downloads that just finished to `move_completed_to`: one worker, one download
    /// after another. Called every tick, which also retries the moves put back.
    pub(in crate::engine) fn start_pending_moves(self: &Arc<Self>) {
        // The finished files of downloads still downloading, one by one (`files.rs`).
        self.start_file_moves();
        if self.moves_held.load(Ordering::SeqCst)
            || self.pending_moves.lock().is_empty()
            || self.move_worker.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let sh = self.clone();
        tokio::spawn(async move {
            let _flag = WorkerFlag(&sh.move_worker);
            sh.run_pending_moves().await;
        });
    }

    pub(in crate::engine) async fn run_pending_moves(self: &Arc<Self>) {
        let batch: Vec<PendingMove> = {
            let mut queue = self.pending_moves.lock();
            *self.moving_soon.lock() = queue.iter().map(|p| p.hash.clone()).collect();
            queue.drain(..).collect()
        };
        let mut again = Vec::new();
        for pending in batch {
            if self.shutdown.is_cancelled() || self.moves_held.load(Ordering::SeqCst) {
                // `Seed::move_due` keeps it for the next start.
                return;
            }
            let hash = &pending.hash;
            let turn = Turn(&self.moving_soon, hash.clone());
            let Ok(seed) = self.seed(hash) else { continue };
            if seed.kind != Kind::Intake || seed.finished_unix != Some(pending.finished_unix) {
                self.move_shares.lock().remove(hash);
                continue;
            }
            if self.moving.lock().contains_key(hash) {
                again.push((pending, turn));
                continue;
            }
            // Look up the current setting for each item. A copy ahead of it may have
            // taken minutes, during which the user chose a different destination.
            let global = self.store.lock().settings.move_completed_to.clone();
            let target = seed.done_folder(global.as_ref()).cloned();
            if target.is_none() && seed.split.is_none() {
                // The user does not want it moved any more.
                self.forget_move_due(hash);
                self.report_done(&pending);
                continue;
            }
            // Without a folder to go to, the files kept apart come into its own.
            let folder = target.clone().unwrap_or_else(|| seed.folder.clone());
            let (name, old) = (seed.shown_name(), &seed.folder);
            match self.move_if_current(hash, target, Some(&pending)).await {
                Ok(()) => {
                    self.move_failures.lock().remove(hash);
                    // There already, when no file had to move.
                    self.forget_move_due(hash);
                    self.report_done(&pending);
                }
                Err(e) if e.downcast_ref::<MoveBusy>().is_some() => {
                    tracing::debug!("Moving \"{name}\" waits for another move: {e:#}");
                    again.push((pending, turn));
                }
                Err(e) => {
                    let failures = {
                        let mut all = self.move_failures.lock();
                        let entry = all.entry(hash.clone()).or_insert((Instant::now(), 0));
                        entry.1 += 1;
                        entry.0 = Instant::now() + move_retry_delay(entry.1);
                        entry.1
                    };
                    let text = format!(
                        "Could not move the finished download \"{name}\" to {}: {e:#}. It stays in {}",
                        folder.display(),
                        old.display()
                    );
                    if failures == 1 {
                        // Said once; later tries (further and further apart) only in the log.
                        tracing::warn!("{text}");
                        if let Ok(seed) = self.seed(hash) {
                            self.event(
                                EventKind::TorrentError,
                                Some(&seed),
                                &format!("Could not move to {}: {e:#}", folder.display()),
                            );
                        }
                    } else {
                        tracing::debug!("{text} (try {failures})");
                    }
                    self.report_done(&pending);
                }
            }
        }
        // Refused only because another move was in flight: tried again on a later tick,
        // still ahead of the downloads that finished since.
        let mut queue = self.pending_moves.lock();
        for (pending, _turn) in again.into_iter().rev() {
            if pending.done_event {
                self.waits_to_move(&pending.hash);
            }
            queue.push_front(pending);
        }
    }

    fn forget_move_due(&self, hash: &str) {
        if let Some(seed) = self.store.lock().find_mut(hash) {
            seed.move_due = false;
        }
    }

    /// A download that just finished is not done yet: its files wait for their turn to move.
    pub(in crate::engine) fn waits_to_move(&self, hash: &str) {
        self.move_shares.lock().entry(hash.to_owned()).or_default();
    }

    /// The "Download complete" event that waited for the move, recorded now that the files are
    /// where they stay (the new folder, or the old one when the move failed).
    fn report_done(&self, pending: &PendingMove) {
        self.move_shares.lock().remove(&pending.hash);
        if !pending.done_event {
            return;
        }
        let Ok(seed) = self.seed(&pending.hash) else {
            return;
        };
        if seed.kind != Kind::Intake || seed.finished_unix != Some(pending.finished_unix) {
            return;
        }
        if let Some(seed) = self.store.lock().find_mut(&pending.hash) {
            seed.done_due = false;
        }
        self.event(EventKind::DownloadDone, Some(&seed), "Download complete");
        self.publish();
    }

    /// Whether a finished download still in the folder for incomplete downloads is queued to
    /// move to its own folder now: at its first look this run, or, after a failed move, once
    /// that move's delay is over (not every tick: a move takes it out of the session).
    pub(in crate::engine) fn final_move_due(&self, hash: &str, first_look: bool) -> bool {
        let mut failures = self.move_failures.lock();
        match failures.get_mut(hash) {
            None => first_look,
            Some((next, _)) if Instant::now() >= *next => {
                // Queued now; the try sets the next delay.
                *next = Instant::now() + Duration::from_secs(24 * 3600);
                true
            }
            Some(_) => false,
        }
    }
}

/// How long a finished download waits before its failed move to its own folder is tried
/// again: 5 minutes after the first failure, twice as long after each next one, at most 6
/// hours. A restart or a move by hand tries at once.
pub(in crate::engine) fn move_retry_delay(failures: u32) -> Duration {
    let minutes = 5u64.saturating_mul(1 << failures.saturating_sub(1).min(16));
    Duration::from_secs(minutes.min(6 * 60) * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_moves_wait_longer_each_time() {
        let mins = |n| move_retry_delay(n).as_secs() / 60;
        assert_eq!([mins(1), mins(2), mins(3), mins(4)], [5, 10, 20, 40]);
        assert_eq!(mins(8), 360);
        assert_eq!(mins(u32::MAX), 360);
    }
}
