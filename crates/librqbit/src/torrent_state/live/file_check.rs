//! BoltTorrent (issue #42): a running torrent's side of a check of chosen files
//! (`torrent_state/file_check.rs`).

use std::sync::atomic::Ordering;

use librqbit_core::lengths::ValidPieceIndex;
use tracing::info;

use super::{FLUSH_BITV_EVERY_BYTES, TorrentStateLive};
use crate::{chunk_tracker::Found, read_cache::Generation};

impl TorrentStateLive {
    /// Whether the piece may be read now, and the generation of its bytes.
    pub(crate) fn may_check(&self, piece: ValidPieceIndex) -> anyhow::Result<Option<Generation>> {
        // Before the piece is held: what changes after this is seen when it is settled.
        let generation = self.read_generation(piece);
        let mut g = self.lock_write("may_check");
        let pieces = g.get_pieces_mut()?;
        // A block of it may still be on its way into the file, from a peer that is gone.
        let written = !pieces.chunks().is_piece_have(piece) && self.piece_lock(piece).try_write().is_none();
        Ok((!written && pieces.may_check(piece)).then_some(generation))
    }

    pub(crate) fn hold_for_check(&self, pieces: impl IntoIterator<Item = u32>) {
        let mut g = self.lock_write("hold_for_check");
        let Ok(tracker) = g.get_pieces_mut() else { return };
        for piece in pieces {
            if let Some(piece) = self.lengths.validate_piece_index(piece) {
                tracker.may_check(piece);
            }
        }
    }

    pub(crate) fn let_go_of(&self, piece: ValidPieceIndex) {
        if let Ok(tracker) = self.lock_write("let_go_of").get_pieces_mut() {
            tracker.let_go_of(piece);
        }
        self.new_pieces_notify.notify_waiters();
    }

    pub(crate) fn piece_length(&self, piece: ValidPieceIndex) -> u32 {
        self.lengths.piece_length(piece)
    }

    /// None: the torrent was paused meanwhile.
    pub(crate) fn settle_checked(&self, piece: ValidPieceIndex, whole: bool) -> Option<Found> {
        let len = u64::from(self.lengths.piece_length(piece));
        let found = {
            let mut g = self.lock_write("settle_checked");
            let locked = &mut **g;
            let tracker = locked.get_pieces_mut().ok()?;
            let found = tracker.settle_checked(piece, whole, &self.metadata.file_infos);
            if matches!(found, Found::Gained | Found::Lost) {
                locked.unflushed_bitv_bytes += len;
            }
            if found == Found::Lost {
                locked.try_flush_bitv(&self.shared, false);
            } else if locked.unflushed_bitv_bytes >= FLUSH_BITV_EVERY_BYTES {
                locked.try_flush_bitv(&self.shared, true);
            }
            if found == Found::Gained {
                self.streams
                    .wake_streams_on_piece_completed(piece, self.metadata.lengths());
            }
            found
        };
        match found {
            Found::Confirmed => self.shared.upload_gate.forget(piece.get()),
            Found::Gained => {
                self.shared.upload_gate.forget(piece.get());
                self.stats.have_bytes.fetch_add(len, Ordering::Relaxed);
                self.tell_peers(&[piece]);
            }
            Found::Lost => {
                // A peer that knew of it and asks for it is refused, and gets the right map when it
                // connects again.
                self.shared.upload_gate.forget(piece.get());
                self.forget_cached_piece(piece);
                let have = self.stats.have_bytes.load(Ordering::Relaxed);
                self.stats.have_bytes.fetch_sub(len.min(have), Ordering::Relaxed);
                self.new_pieces_notify.notify_waiters();
            }
            Found::Missing => self.new_pieces_notify.notify_waiters(),
        }
        Some(found)
    }

    pub(crate) fn files_checked(&self, lost: bool, gained: bool) {
        {
            let mut g = self.lock_write("files_checked");
            if let Ok(tracker) = g.get_pieces_mut() {
                tracker.let_go_of_held();
            }
            g.try_flush_bitv(&self.shared, false);
        }
        self.new_pieces_notify.notify_waiters();
        if lost && !self.is_finished() {
            // It downloads again: the seeds it had let go of are of use, and the trackers know more.
            self.shared.reannounce.notify_waiters();
            self.reconnect_all_not_needed_peers();
        } else if gained && self.is_finished() {
            info!(id = self.shared.id, info_hash = ?self.shared.info_hash, "torrent finished");
            self.shared.reannounce.notify_waiters();
            self.finished_notify.notify_waiters();
            if self.is_finished_and_no_active_streams() {
                self.disconnect_all_peers_that_have_full_torrent();
            }
        }
    }
}
