//! BoltTorrent (issue #32): a third state of a piece, next to "here" and "missing": maybe there,
//! not read yet. A download that found some of its files on the disk and others not starts with
//! the pieces it knows to be missing, and the pieces in the files that are there wait for their
//! check. Such a piece is neither had (nobody is told of it, nothing of it is sent) nor queued
//! (nobody is asked for it, nothing is written over it), and a torrent that has one is not
//! finished, until the check has read it (`live/rest_check.rs`).

use librqbit_core::lengths::{Lengths, ValidPieceIndex};

use crate::{
    torrent_state::{check_progress::files_in, stats::RestOfCheck},
    type_aliases::{BF, FileInfos},
};

use super::ChunkTracker;

/// The pieces of a torrent that were not read yet.
#[derive(Clone, Debug)]
pub struct Unread {
    /// The saved progress says they are here: a sample of them decides, as it always does.
    pub(crate) claimed: BF,
    /// Nothing is known of them: each is read.
    pub(crate) unknown: BF,
    /// Known to be on no disk when the torrent started. They stay missing when the saved
    /// progress turns out wrong and nothing else it said counts any more.
    pub(crate) absent: BF,
}

/// A bitfield for the pieces of this torrent, with none set.
pub(crate) fn no_pieces(lengths: &Lengths) -> BF {
    BF::from_boxed_slice(vec![0u8; lengths.piece_bitfield_bytes()].into_boxed_slice())
}

impl Unread {
    pub(crate) fn has(&self, piece: usize) -> bool {
        self.claimed.get(piece).is_some_and(|b| *b) || self.unknown.get(piece).is_some_and(|b| *b)
    }

    pub(crate) fn any(&self) -> bool {
        self.claimed.any() || self.unknown.any()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        // A piece is in one of the two.
        self.claimed.iter_ones().chain(self.unknown.iter_ones())
    }

    pub(crate) fn settled(&mut self, piece: usize) {
        for bits in [&mut self.claimed, &mut self.unknown] {
            if let Some(mut bit) = bits.get_mut(piece) {
                *bit = false;
            }
        }
    }
}

impl ChunkTracker {
    /// The pieces of `unread` wait for their check: none of them is had or queued.
    pub(crate) fn hold_unread(&mut self, unread: Unread) {
        self.have.set_unread(unread.any().then_some(&unread));
        for piece in unread.iter() {
            self.queue_pieces.set(piece, false);
        }
        self.unread = unread.any().then_some(unread);
        self.hns = self.calc_hns();
    }

    pub(crate) fn unread(&self) -> Option<&Unread> {
        self.unread.as_ref()
    }

    pub(crate) fn is_unread(&self, piece: ValidPieceIndex) -> bool {
        self.unread.as_ref().is_some_and(|u| u.has(piece.get_usize()))
    }

    /// The pieces the saved progress claims and that were not read yet.
    pub(crate) fn claimed_pieces(&self) -> Vec<ValidPieceIndex> {
        self.unread
            .iter()
            .flat_map(|u| u.claimed.iter_ones())
            .filter_map(|id| self.lengths.validate_piece_index(id.try_into().ok()?))
            .collect()
    }

    /// The next piece to read, in the torrent's order.
    pub(crate) fn next_unknown_piece(&self) -> Option<ValidPieceIndex> {
        self.unread
            .iter()
            .flat_map(|u| u.unknown.iter_ones())
            .find_map(|id| self.lengths.validate_piece_index(id.try_into().ok()?))
    }

    /// Of each file, the bytes in pieces that were not read yet; empty when there are none.
    pub(crate) fn unread_per_file(&self, file_infos: &FileInfos) -> Vec<u64> {
        let Some(unread) = &self.unread else {
            return Vec::new();
        };
        file_infos
            .iter()
            .map(|fi| {
                fi.piece_range
                    .clone()
                    .filter(|p| unread.has(*p as usize))
                    .map(|p| self.lengths.size_of_piece_in_file(p, fi.offset_in_torrent, fi.len))
                    .sum()
            })
            .collect()
    }

    /// What waits for its check, for the statistics; None when nothing does.
    pub(crate) fn rest_of_check(&self) -> Option<RestOfCheck> {
        let unread = self.unread.as_ref()?;
        Some(RestOfCheck {
            unread_bytes: self.hns.unread_bytes,
            missing_bytes: self.get_remaining_bytes(),
            sample: !unread.unknown.any(),
            ..Default::default()
        })
    }

    /// The bytes that wait for their check in the pieces of the chosen files.
    pub(crate) fn unread_wanted(&self) -> u64 {
        self.unread
            .iter()
            .flat_map(|u| u.iter())
            .filter(|id| self.selected[*id])
            .filter_map(|id| self.lengths.validate_piece_index(id.try_into().ok()?))
            .map(|piece| u64::from(self.lengths.piece_length(piece)))
            .sum()
    }

    /// The check has read this piece: it is here (`there`), or missing after all and queued when
    /// it is wanted. False when it was not waiting for its check.
    pub(crate) fn settle_unread(
        &mut self,
        piece: ValidPieceIndex,
        there: bool,
        file_infos: &FileInfos,
    ) -> bool {
        let id = piece.get_usize();
        let Some(unread) = self.unread.as_mut().filter(|u| u.has(id)) else {
            return false;
        };
        unread.settled(id);
        if !unread.any() {
            self.unread = None;
        }
        self.have.settled(id);
        let len = u64::from(self.lengths.piece_length(piece));
        self.hns.unread_bytes = self.hns.unread_bytes.saturating_sub(len);
        if there {
            if let Some(chunks) = self.chunk_status.get_mut(self.lengths.chunk_range(piece)) {
                chunks.fill(true);
            }
            self.mark_piece_downloaded(piece);
            let start = self.lengths.piece_offset(piece);
            for (i, fi) in files_in(file_infos, start, start + len) {
                self.per_file_bytes[i] +=
                    self.lengths.size_of_piece_in_file(piece.get(), fi.offset_in_torrent, fi.len);
            }
        } else if self.selected[id] {
            self.mark_piece_broken_if_not_have(piece);
        }
        true
    }

    /// The saved progress is wrong: a piece it claimed does not match. All it claimed is read
    /// piece by piece, and so is what it called missing, unless that was on no disk, was got
    /// since, or is on its way (`busy`): the files may hold more than it knew, and a download
    /// writes over them.
    pub(crate) fn claims_failed(&mut self, busy: impl Fn(ValidPieceIndex) -> bool) {
        let Some(mut unread) = self.unread.take() else {
            return;
        };
        for piece in self.lengths.iter_piece_infos().map(|p| p.piece_index) {
            let id = piece.get_usize();
            let unsure = unread.claimed[id]
                || !(self.have.as_slice()[id]
                    || unread.absent[id]
                    || busy(piece)
                    || self.has_written_chunks(piece));
            if unsure {
                unread.unknown.set(id, true);
            }
        }
        unread.claimed.fill(false);
        self.hold_unread(unread);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use librqbit_core::{constants::CHUNK_SIZE, lengths::Lengths};

    use crate::{
        bitv::BitV,
        chunk_tracker::{ChunkTracker, HaveNeededSelected},
        file_info::FileInfo,
    };

    use super::*;

    const PIECE: u64 = CHUNK_SIZE as u64 * 2;

    /// Six pieces in two files of three; `claimed` and `unknown` wait for their check.
    fn tracker(claimed: &[usize], unknown: &[usize]) -> (ChunkTracker, Vec<FileInfo>) {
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
        let mut ct = ChunkTracker::new(
            no_pieces(&lengths).into_dyn(),
            bits(&[0, 1, 2, 3, 4, 5]),
            lengths,
            &files,
        )
        .unwrap();
        ct.hold_unread(Unread {
            claimed: bits(claimed),
            unknown: bits(unknown),
            absent: bits(&[5]),
        });
        (ct, files)
    }

    fn queued(ct: &ChunkTracker) -> Vec<usize> {
        ct.queue_pieces.iter_ones().collect()
    }

    fn valid(ct: &ChunkTracker, id: u32) -> ValidPieceIndex {
        ct.lengths.validate_piece_index(id).unwrap()
    }

    #[test]
    fn an_unread_piece_is_neither_had_nor_queued() {
        let (mut ct, files) = tracker(&[0], &[1, 2]);
        assert_eq!(queued(&ct), [3, 4, 5]);
        assert_eq!(
            *ct.get_hns(),
            HaveNeededSelected {
                have_bytes: 0,
                needed_bytes: 6 * PIECE,
                selected_bytes: 6 * PIECE,
                unread_bytes: 3 * PIECE,
            }
        );
        assert_eq!(ct.unread_per_file(&files), [3 * PIECE, 0]);

        // Nothing that queues what is missing takes one of them.
        ct.queue_missing_pieces();
        ct.mark_piece_broken_if_not_have(valid(&ct, 1));
        assert_eq!(queued(&ct), [3, 4, 5]);
        ct.update_only_files(&files, &HashSet::from([1])).unwrap();
        ct.update_only_files(&files, &HashSet::from([0, 1])).unwrap();
        assert_eq!(queued(&ct), [3, 4, 5]);
        assert_eq!(ct.get_hns().unread_bytes, 3 * PIECE);
    }

    #[test]
    fn a_torrent_with_an_unread_piece_is_not_finished() {
        let (mut ct, files) = tracker(&[], &[0, 1, 2]);
        // Not even when the file they lie in is not wanted: nothing is known of it.
        ct.update_only_files(&files, &HashSet::from([1])).unwrap();
        for id in 3..6 {
            ct.mark_piece_downloaded(valid(&ct, id));
        }
        assert_eq!(ct.get_hns().needed_bytes, 0);
        assert!(!ct.is_finished());
        assert!(ct.settle_unread(valid(&ct, 0), true, &files));
        assert!(ct.settle_unread(valid(&ct, 1), false, &files));
        assert!(!ct.is_finished());
        assert!(ct.settle_unread(valid(&ct, 2), true, &files));
        assert!(ct.is_finished());
        assert!(ct.unread().is_none());
        assert!(!ct.settle_unread(valid(&ct, 2), false, &files), "read once");
        assert_eq!(ct.per_file_have_bytes(), [2 * PIECE, 0]);
        // Missing, and nobody wants it.
        assert_eq!(queued(&ct), Vec::<usize>::new());
        ct.update_only_files(&files, &HashSet::from([0, 1])).unwrap();
        assert_eq!(queued(&ct), [1]);
    }

    #[test]
    fn a_missing_piece_found_by_the_check_is_queued() {
        let (mut ct, files) = tracker(&[], &[0, 1]);
        assert_eq!(ct.next_unknown_piece().map(|p| p.get()), Some(0));
        ct.settle_unread(valid(&ct, 0), false, &files);
        assert_eq!(ct.next_unknown_piece().map(|p| p.get()), Some(1));
        ct.settle_unread(valid(&ct, 1), true, &files);
        assert_eq!(ct.next_unknown_piece(), None);
        assert_eq!(queued(&ct), [0, 2, 3, 4, 5]);
        assert_eq!(ct.get_hns().needed_bytes, 5 * PIECE);
        assert_eq!(ct.get_hns().have_bytes, PIECE);
    }

    #[test]
    fn wrong_saved_progress_leaves_nothing_but_the_files_to_ask() {
        let (mut ct, _) = tracker(&[0, 1], &[]);
        assert_eq!(queued(&ct), [2, 3, 4, 5]);
        // 3 is had by now, 4 on its way, 5 was on no disk.
        ct.mark_piece_downloaded(valid(&ct, 3));
        ct.reserve_needed_piece(valid(&ct, 4));
        ct.claims_failed(|p| p.get() == 4);
        assert!(ct.claimed_pieces().is_empty());
        let unread: Vec<usize> = ct.unread().unwrap().iter().collect();
        assert_eq!(unread, [0, 1, 2]);
        assert_eq!(queued(&ct), [5]);
        assert_eq!(ct.get_hns().have_bytes, PIECE);
        assert_eq!(ct.get_hns().unread_bytes, 3 * PIECE);
    }
}
