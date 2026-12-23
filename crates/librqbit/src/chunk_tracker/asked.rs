//! BoltTorrent (issue #42): the pieces of a check of chosen files (`torrent_state/file_check.rs`).
//! It reads pieces of a torrent that goes on meanwhile, whatever is known of them: here, missing
//! or not read yet (issue #32). A piece we lack is held while it may be read: nobody is asked for
//! it, so nothing is written over bytes that may be right. A held piece still counts as needed.
//!
//! The border pieces that may be here (issue #62, `borders.rs`) are held the same way from the start of
//! the torrent, until they are read.

use librqbit_core::lengths::ValidPieceIndex;

use crate::{torrent_state::check_progress::files_in, type_aliases::FileInfos};

use super::{ChunkTracker, no_pieces};

/// What a check of chosen files found of a piece, next to what was known of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Found {
    /// It was here, and is.
    Confirmed,
    /// It counted as missing or was not read yet, and is here.
    Gained,
    /// It was here and is damaged: no longer offered, and queued when it is wanted.
    Lost,
    /// It is not here, and did not count as here.
    Missing,
}

impl ChunkTracker {
    pub(crate) fn is_held(&self, piece: ValidPieceIndex) -> bool {
        let id = piece.get_usize();
        self.held.as_ref().is_some_and(|h| h.get(id).is_some_and(|b| *b)) || self.waits_to_be_read(id)
    }

    /// The check may read this piece: one we have or that waits to be read, as it is; one we lack
    /// is held. False for a piece that is wanted and in no list: its hash is being checked now.
    pub(crate) fn hold_for_check(&mut self, piece: ValidPieceIndex) -> bool {
        let id = piece.get_usize();
        if self.is_piece_have(piece) || self.is_unread(piece) || self.is_held(piece) {
            return true;
        }
        if self.selected[id] && !self.queue_pieces[id] && !self.is_barred(id) {
            return false;
        }
        self.queue_pieces.set(id, false);
        let lengths = self.lengths;
        self.held.get_or_insert_with(|| no_pieces(&lengths)).set(id, true);
        true
    }

    fn unhold(&mut self, piece: ValidPieceIndex) {
        self.border_is_read(piece, None);
        if let Some(held) = &mut self.held {
            held.set(piece.get_usize(), false);
            if !held.any() {
                self.held = None;
            }
        }
    }

    /// A held piece was not read, or is not whole: queued again when it is wanted.
    pub(crate) fn let_go_of(&mut self, piece: ValidPieceIndex) {
        if self.is_held(piece) {
            self.unhold(piece);
            if self.selected[piece.get_usize()] {
                self.mark_piece_broken_if_not_have(piece);
            }
        }
    }

    pub(crate) fn let_go_of_held(&mut self) {
        let Some(held) = self.held.take() else { return };
        for id in held.iter_ones() {
            let piece = id.try_into().ok().and_then(|id| self.lengths.validate_piece_index(id));
            if let Some(piece) = piece
                && self.selected[id]
            {
                self.mark_piece_broken_if_not_have(piece);
            }
        }
    }

    /// The check has read this piece.
    pub(crate) fn settle_checked(
        &mut self,
        piece: ValidPieceIndex,
        whole: bool,
        file_infos: &FileInfos,
    ) -> Found {
        if self.is_unread(piece) {
            self.settle_unread(piece, whole, file_infos);
            return if whole { Found::Gained } else { Found::Missing };
        }
        match (self.is_piece_have(piece), whole) {
            (true, true) => Found::Confirmed,
            (true, false) => {
                self.revoke_piece(piece, file_infos);
                Found::Lost
            }
            (false, true) => {
                self.border_is_read(piece, Some(true));
                self.unhold(piece);
                if let Some(chunks) = self.chunk_status.get_mut(self.lengths.chunk_range(piece)) {
                    chunks.fill(true);
                }
                self.mark_piece_downloaded(piece);
                let start = self.lengths.piece_offset(piece);
                let end = start + u64::from(self.lengths.piece_length(piece));
                for (i, fi) in files_in(file_infos, start, end) {
                    self.count_part(piece, i, fi);
                }
                Found::Gained
            }
            (false, false) => {
                self.let_go_of(piece);
                self.border_is_read(piece, Some(false));
                Found::Missing
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use librqbit_core::{constants::CHUNK_SIZE, lengths::Lengths};

    use crate::{bitv::BitV, chunk_tracker::Unread, file_info::FileInfo};

    use super::*;

    const PIECE: u64 = CHUNK_SIZE as u64 * 2;

    /// Six pieces in two files of three, the first chosen; the pieces 0 and 3 are here, 5 waits to
    /// be read.
    fn tracker() -> (ChunkTracker, Vec<FileInfo>) {
        let lengths = Lengths::new(PIECE * 6, CHUNK_SIZE * 2).unwrap();
        let files: Vec<FileInfo> = (0..2u32)
            .map(|i| FileInfo {
                relative_filename: format!("{i}").into(),
                offset_in_torrent: u64::from(i) * 3 * PIECE,
                piece_range: i * 3..(i + 1) * 3,
                len: 3 * PIECE,
                attrs: Default::default(),
            })
            .collect();
        let bits = |set: &[usize]| {
            let mut b = no_pieces(&lengths);
            for i in set {
                b.set(*i, true);
            }
            b
        };
        let mut ct =
            ChunkTracker::new(bits(&[0, 3]).into_dyn(), bits(&[0, 1, 2]), lengths, &files).unwrap();
        ct.hold_unread(Unread { claimed: bits(&[]), unknown: bits(&[5]), absent: bits(&[]) });
        (ct, files)
    }

    fn piece(ct: &ChunkTracker, id: u32) -> ValidPieceIndex {
        ct.lengths.validate_piece_index(id).unwrap()
    }

    fn queued(ct: &ChunkTracker) -> Vec<usize> {
        ct.queue_pieces.iter_ones().collect()
    }

    #[test]
    fn a_piece_about_to_be_read_is_asked_of_nobody() {
        let (mut ct, files) = tracker();
        assert_eq!(queued(&ct), [1, 2]);
        for id in 0..6 {
            assert!(ct.hold_for_check(piece(&ct, id)), "{id}");
        }
        assert_eq!(queued(&ct), Vec::<usize>::new());
        assert!(ct.is_held(piece(&ct, 1)) && ct.is_held(piece(&ct, 4)));
        assert!(!ct.is_held(piece(&ct, 0)), "one we have stays as it is");
        assert!(!ct.is_held(piece(&ct, 5)), "and so does one that waits to be read");
        // It counts as needed, and nothing that queues what is missing takes it.
        assert_eq!(ct.get_hns().needed_bytes, 2 * PIECE);
        ct.queue_missing_pieces();
        ct.update_only_files(&files, &HashSet::from([0, 1])).unwrap();
        assert_eq!(queued(&ct), Vec::<usize>::new());
        assert_eq!(ct.get_hns().needed_bytes, 4 * PIECE);
        // Over before it read them: they are wanted as before, the ones chosen meanwhile too.
        ct.let_go_of_held();
        assert_eq!(queued(&ct), [1, 2, 4]);
        assert!(!ct.is_held(piece(&ct, 1)));
    }

    #[test]
    fn a_piece_whose_hash_is_checked_now_is_left_alone() {
        let (mut ct, _) = tracker();
        // Its last block came: it is in no list.
        ct.reserve_needed_piece(piece(&ct, 1));
        assert!(!ct.hold_for_check(piece(&ct, 1)));
        assert!(!ct.is_held(piece(&ct, 1)));
    }

    #[test]
    fn what_was_read_says_what_is_here_and_nothing_of_the_others() {
        let (mut ct, files) = tracker();
        for id in 0..6 {
            ct.hold_for_check(piece(&ct, id));
        }
        let found: Vec<Found> = [(0, false), (1, true), (2, false), (3, true), (4, true), (5, true)]
            .into_iter()
            .map(|(id, whole)| ct.settle_checked(piece(&ct, id), whole, &files))
            .collect();
        use Found::*;
        assert_eq!(found, [Lost, Gained, Missing, Confirmed, Gained, Gained]);
        assert_eq!(queued(&ct), [0, 2], "the chosen ones that are not here");
        assert_eq!(ct.per_file_have_bytes(), [PIECE, 3 * PIECE]);
        assert_eq!(ct.get_have_pieces().as_slice().iter_ones().collect::<Vec<_>>(), [1, 3, 4, 5]);
        let hns = ct.get_hns();
        assert_eq!((hns.have_bytes, hns.needed_bytes, hns.unread_bytes), (4 * PIECE, 2 * PIECE, 0));
        // As a tracker made of the same pieces counts them.
        assert_eq!(*hns, ct.calc_hns());
        assert!(ct.held.is_none());
        // A damaged piece of a file that is not chosen is gone, and not downloaded.
        assert_eq!(ct.settle_checked(piece(&ct, 4), false, &files), Lost);
        assert_eq!(queued(&ct), [0, 2]);
    }
}
