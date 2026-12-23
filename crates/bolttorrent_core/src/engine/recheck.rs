//! A check of every piece again, asked for or needed, and who is checked first
//! (the line itself: `check_queue.rs`).

use super::*;

impl Engine {
    /// "Check first": torrents waiting for their check, downloads or Air's, get the next free
    /// ones, before the checks that run in the background (issues #10, #17). Those not waiting
    /// are only marked.
    pub fn check_first(&self, hashes: Vec<String>) -> Answer<()> {
        self.run(|sh| async move {
            let _guard = sh.op_lock.lock().await;
            let mut kinds = Vec::new();
            for hash in &hashes {
                let kind = sh.seed(hash)?.kind;
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
            for hash in &hashes {
                sh.check_soon(hash);
            }
            // One the start has not loaded yet goes in now, to wait for its check first.
            sh.load_now(&hashes).await;
            for kind in kinds {
                sh.finish_action(kind).await?;
            }
            Ok(())
        })
    }

    pub fn recheck(&self, hash: &str) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move {
            // An original a move of its files left goes now if it can.
            sh.settle_left_now(&hash).await;
            sh.recheck(&hash).await
        })
    }
}

impl Shared {
    pub(super) async fn recheck(&self, hash: &str) -> anyhow::Result<()> {
        let ticket = self.asked.ask(Asked::Check, self.in_list([hash]));
        let _guard = self.my_turn().await;
        if ticket.overtaken(hash) {
            return Ok(());
        }
        ticket.done(hash);
        self.recheck_locked(hash).await
    }

    /// `recheck` with `op_lock` already held.
    pub(super) async fn recheck_locked(&self, hash: &str) -> anyhow::Result<()> {
        let kind = self.seed(hash)?.kind;
        self.collected(kind);
        self.check_again(hash).await?;
        self.finish_action(kind).await
    }

    /// Puts the torrent into its session anew, every piece to be checked. The caller collects
    /// the counters first and lets the queue decide afterwards.
    pub(super) async fn check_again(&self, hash: &str) -> anyhow::Result<()> {
        let seed = self.seed(hash)?;
        let session = self.require_session(seed.kind)?;
        self.settle_held_move(hash, true)?;
        self.ensure_not_moving(hash)?;
        let seed = self.ensure_there_to_check(&session, seed).await?;
        // Issue #42: every file is read now, the chosen ones too.
        self.end_file_check(hash, FilesCheckEnd::AllChecked).await;
        self.file_checks.forget(hash);
        // A recheck reads every piece: nothing is taken on trust. Asked for, so it goes first.
        self.verified.lock().remove(hash);
        self.absent_files.lock().remove(hash);
        self.check_soon(hash);
        let id = Id20::from_str(hash).map_err(|e| anyhow!("{e}"))?;
        // The saved pieces go, and every claim with them, whoever made it (issue #54): only the sums
        // of parts stay, and they are what the check goes by.
        if session.get(TorrentIdOrHash::Hash(id)).is_some() {
            session.delete(TorrentIdOrHash::Hash(id), false).await?;
        } else if let Err(e) = session.clear_fastresume(id).await
            && !e
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err(e.context("Could not clear the saved piece verification data"));
        }
        self.seed_errors.lock().remove(hash);
        self.telemetry.lock().observed.remove(hash);
        if let Some(seed) = self.store.lock().find_mut(hash) {
            seed.stalled_secs = 0;
            // A full check replaces a bitfield marked by hand (issue #29).
            seed.marked_complete = false;
        }
        // Keep a ratio stop until the recheck can verify the selected files again.
        self.attach(&session, &seed, Vec::new(), true).await;
        Ok(())
    }

    /// Issue #21: the downloads whose pieces taken on trust failed before upload (`collect`) are
    /// checked again in full, each once, first in the line of checks: their session lets them
    /// go, so no peer keeps an old bitfield of them. Call with `op_lock` held.
    pub(super) async fn run_upload_rechecks(&self) -> bool {
        let due: Vec<String> = self.rechecks_due.lock().drain().collect();
        let mut changed = false;
        for hash in due {
            let Ok(seed) = self.seed(&hash) else { continue };
            match self.check_again(&hash).await {
                Ok(()) => changed = true,
                Err(e) => {
                    let text = format!("Could not check the files again: {e:#}");
                    self.event(EventKind::TorrentError, Some(&seed), &text);
                }
            }
        }
        changed
    }

    /// The user asked for these torrents: their check (when they wait for one) comes next.
    pub(super) fn check_soon(&self, hash: &str) {
        self.check_first.lock().insert(hash.to_owned());
    }
}

#[cfg(test)]
#[path = "recheck_tests.rs"]
mod tests;
