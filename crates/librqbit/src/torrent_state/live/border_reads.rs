//! BoltTorrent: a running torrent reads its border pieces (`chunk_tracker/borders.rs`), one after the
//! other and quietly (`quiet_reads.rs`), for one of two reasons.
//!
//! It lacks the piece although all of its bytes seem to be on the disk (issue #62): the saved map did
//! not know of it, as after "Mark as complete" in 2.7. It is read before anybody is asked for it, and
//! when it is right it is here. When it is not that is remembered (`SavedBorders::read`), so it is read
//! once and not at every start. Where one of the files was never written to at that place there is
//! nothing to read.
//!
//! Or it has the piece, and the sums of its parts are not known yet (issue #54,
//! `torrent_state/part_sums.rs`): once for each. From then on a check can tell whether a chosen file is
//! sound without the file it shares the piece with.

use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

use librqbit_core::lengths::ValidPieceIndex;
use tracing::{debug, info, warn};

use super::TorrentStateLive;
use crate::{
    Error,
    chunk_tracker::Found,
    quiet_reads::{QuietReads, ReadFor},
    torrent_state::{check_progress::files_in, part_sums},
};

/// So many are read before what was found is saved, when there are more to come.
const SAVE_EVERY: usize = 16;
/// A read waits so long at the most for a moment without another disk job of the session: a peer that
/// is served, a piece that is written, a check. On a disk that never has one it is read then.
const GIVES_WAY: Duration = Duration::from_secs(10);

/// What came of the pieces the torrent lacked.
#[derive(Default)]
struct Outcome {
    here: usize,
    /// To be asked for now.
    missing: usize,
}

impl TorrentStateLive {
    pub(super) async fn task_border_reads(self: Arc<Self>) -> crate::Result<()> {
        let session = self.shared.session.upgrade().ok_or(Error::SessionDestroyed)?;
        let turns = session.quiet_reads.clone();
        drop(session);
        let was_finished = self.is_finished();
        let mut unreadable = HashSet::new();
        let mut unsaved = 0;
        let mut outcome = Outcome::default();
        // While it lacks one, those that only learn sums wait.
        let mut lacking = None;
        loop {
            // Before the look: news that come during it are not missed.
            let news = self.border_news.notified();
            let next = self.lock_read("next_border_read").get_chunks().ok().and_then(|c| {
                let lacked = c.border_to_read().map(|p| (p, ReadFor::Lacked));
                lacked.or_else(|| {
                    let known = |p| unreadable.contains(&p);
                    c.border_without_sums(known).map(|p| (p, ReadFor::Sums))
                })
            });
            let is_lacked = next.is_some_and(|(_, what)| what == ReadFor::Lacked);
            if is_lacked && lacking.is_none() {
                lacking = Some(turns.lacking());
            } else if !is_lacked && lacking.take().is_some() {
                self.after_the_lacked(&std::mem::take(&mut outcome), was_finished);
            }
            if unsaved > 0 && (next.is_none() || unsaved >= SAVE_EVERY) {
                self.save_borders().await;
                unsaved = 0;
            }
            let Some((piece, what)) = next else {
                news.await;
                continue;
            };
            if is_lacked && !self.is_written(piece) {
                self.let_go_of(piece);
                outcome.missing += 1;
                tokio::task::yield_now().await;
                continue;
            }
            let _turn = turns.turn(what).await?;
            let since = Instant::now();
            while self.shared.spawner.io_stats().queued_jobs > 0 && since.elapsed() < GIVES_WAY {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let began = Instant::now();
            match what {
                ReadFor::Lacked => match self.read_lacked(piece).await {
                    Some(true) => {
                        outcome.here += 1;
                        unsaved += 1;
                    }
                    Some(false) => {
                        outcome.missing += 1;
                        unsaved += 1;
                    }
                    None => {}
                },
                ReadFor::Sums => match self.read_for_sums(piece).await {
                    Some(true) => unsaved += 1,
                    Some(false) => {}
                    None => drop(unreadable.insert(piece.get())),
                },
            }
            tokio::time::sleep(QuietReads::rest_after(began.elapsed())).await;
        }
    }

    /// Something was written to every part of the piece, as far as the storage knows.
    fn is_written(&self, piece: ValidPieceIndex) -> bool {
        let start = self.lengths.piece_offset(piece);
        let end = start + u64::from(self.lengths.piece_length(piece));
        self.shared.spawner.block_in_place(|| {
            files_in(&self.metadata.file_infos, start, end)
                .filter(|(_, f)| !f.attrs.padding)
                .all(|(index, f)| {
                    let from = start.max(f.offset_in_torrent) - f.offset_in_torrent;
                    let to = end.min(f.offset_in_torrent + f.len) - f.offset_in_torrent;
                    self.files.is_written(index, from..to)
                })
        })
    }

    /// Whether the piece is here after all. None: that is not decided, by this read at least.
    async fn read_lacked(&self, piece: ValidPieceIndex) -> Option<bool> {
        let generation = match self.may_check(piece) {
            Ok(Some(generation)) => generation,
            // It comes from a peer: asked for before this torrent knew of the read.
            Ok(None) => {
                self.let_go_of(piece);
                return None;
            }
            Err(_) => return None,
        };
        let read = || part_sums::of_piece(&self.metadata, &*self.files, piece);
        let sums = match self.shared.spawner.block_in_place_with_semaphore(read).await {
            Ok(sums) => sums,
            Err(e) => {
                debug!(%piece, "is on the disk and could not be read: {e:#}");
                self.let_go_of(piece);
                return Some(false);
            }
        };
        if self.read_generation(piece) != generation {
            // Something was written meanwhile: once more.
            return None;
        }
        let found = self.settle_checked(piece, sums.is_some())?;
        if let Some(sums) = sums
            && let Ok(pieces) = self.lock_write("note_border_sums").get_pieces_mut()
        {
            pieces.note_part_sums(piece, sums);
        }
        Some(matches!(found, Found::Gained | Found::Confirmed))
    }

    /// Whether the sums were learnt. None: it cannot be read.
    async fn read_for_sums(&self, piece: ValidPieceIndex) -> Option<bool> {
        let read = || part_sums::of_piece(&self.metadata, &*self.files, piece);
        match self.shared.spawner.block_in_place_with_semaphore(read).await {
            Ok(Some(sums)) => {
                let mut g = self.lock_write("note_border_sums");
                g.get_pieces_mut().ok()?.note_part_sums(piece, sums);
                Some(true)
            }
            Ok(None) => {
                // Found by the way, and true all the same: it is not offered any more.
                warn!(
                    id = self.shared.id,
                    info_hash = ?self.shared.info_hash,
                    "piece {piece} is damaged on the disk: it is downloaded again"
                );
                self.revoke_damaged_piece(piece);
                Some(false)
            }
            Err(e) => {
                debug!(%piece, "could not be read for its sums: {e:#}");
                None
            }
        }
    }

    /// Every piece that was lacked and may have been on the disk is known now.
    fn after_the_lacked(&self, outcome: &Outcome, was_finished: bool) {
        if outcome.here > 0 {
            info!(
                id = self.shared.id,
                info_hash = ?self.shared.info_hash,
                here = outcome.here,
                missing = outcome.missing,
                "pieces shared with files left out were on the disk: they need no download"
            );
            self.lock_write("border_reads").try_flush_bitv(&self.shared, false);
        }
        let is_all = self.is_finished_and_no_active_streams();
        if !was_finished && self.is_finished() {
            info!(id = self.shared.id, info_hash = ?self.shared.info_hash, "torrent finished");
            self.shared.reannounce.notify_waiters();
            self.finished_notify.notify_waiters();
        }
        if is_all {
            self.disconnect_all_peers_that_have_full_torrent();
        } else if outcome.missing > 0 {
            // Seeds it had no use for are of use now.
            self.reconnect_all_not_needed_peers();
        }
    }

    /// What is known of the border pieces now goes to the disk. A failure costs a download later.
    pub(super) async fn save_borders(&self) {
        let saved = match self.lock_read("save_borders").get_chunks() {
            Ok(chunks) => chunks.saved_borders(),
            Err(_) => return,
        };
        let Some(session) = self.shared.session.upgrade() else { return };
        let factory = session.bitv_factory.clone();
        drop(session);
        if let Err(e) = factory.store_borders(self.shared.info_hash.into(), &saved).await {
            warn!(id = self.shared.id, info_hash = ?self.shared.info_hash, "error saving border pieces: {e:#}");
        }
    }
}
