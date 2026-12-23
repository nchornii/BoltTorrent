//! BoltTorrent (issue #54): what a saved piece map is worth when a file left out is not where it
//! was. The files left out lie on the disk only in part, for the pieces they share with chosen
//! ones, under a name that asks to be deleted; another client keeps them in a folder of its own. One
//! that is gone or cut short takes with it the pieces it lies in and nothing else: every piece that
//! lies wholly in chosen files is as good as it was, and is not read again.
//!
//! What still makes the whole map worthless is a chosen file that is gone, cut short or grown: then
//! these are other files than the map was made for (`on_disk::claims_missing`,
//! `upload_gate::trustworthy_bitfield`), and all of them are read.
//!
//! A piece lost that way was whole when the map was made, so the parts of it in the files that stay
//! are whole, as far as the map can be believed. That is remembered (`chunk_tracker::Vouched`,
//! `<hash>.border` next to the map): the torrent is finished without the piece. It is a claim like the
//! map's own, and goes with it: once every file is read, only what the sums of the parts confirm
//! (`part_sums.rs`) is known. A part without a sum is neither right nor wrong then. It is said so, and
//! the piece is needed.

use std::collections::BTreeSet;

use bitvec::{order::Msb0, slice::BitSlice};
use librqbit_core::lengths::Lengths;
use serde_derive::{Deserialize, Serialize};

use super::{
    check_progress::files_in,
    part_sums::{PartSums, as_text},
};
use crate::{
    chunk_tracker::{Vouched, no_pieces},
    file_info::FileInfo,
    type_aliases::BF,
};

/// What is saved of the border pieces of a torrent.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedBorders {
    /// The pieces that lack bytes of files left out, with the files whose part is whole.
    #[serde(default)]
    pub(crate) lacking: Vouched,
    /// The same of parts nobody vouches for any more, and nobody knows to be wrong: the piece is
    /// needed, and until its hash confirms what comes nothing is written over them.
    #[serde(default)]
    pub(crate) unproven: Vouched,
    /// `lacking` was just said by hand (issue #29, `made_by_hand`): the sums have not been asked yet.
    #[serde(default)]
    pub(crate) by_hand: bool,
    /// The pieces that chosen files share with files left out and that were read here, all of their
    /// bytes being on the disk, and are not whole: they are not read again at each start (issue #62).
    #[serde(default)]
    pub(crate) read: BTreeSet<u32>,
    /// The sums of the parts of pieces that were whole. They outlive the map.
    #[serde(default, serialize_with = "as_text")]
    pub(crate) sums: PartSums,
}

impl SavedBorders {
    pub(crate) fn is_empty(&self) -> bool {
        self.lacking.is_empty()
            && self.unproven.is_empty()
            && self.read.is_empty()
            && self.sums.is_empty()
    }

    /// The map these claims were made by goes: what was vouched for is only not known to be wrong. And
    /// every file is read then.
    pub(crate) fn doubt(&mut self) {
        self.unproven.append(&mut self.lacking);
        self.by_hand = false;
        self.read.clear();
    }
}

/// What a person says by marking a torrent complete (issue #29), with what is known besides.
#[derive(Debug)]
pub struct HandMade {
    /// The saved bitfield as it becomes.
    pub have: Box<[u8]>,
    /// The pieces it leaves out and the chosen files are whole without.
    pub(crate) lacking: Vouched,
}

impl HandMade {
    /// No piece of a chosen file is claimed by it, alone or with files left out.
    pub fn says_nothing(&self) -> bool {
        self.lacking.is_empty() && self.have.iter().all(|b| *b == 0)
    }
}

/// The files of a torrent as a check sees them: which are chosen, and how long each is on the disk.
pub(crate) struct LeftOut<'a> {
    pub(crate) lengths: &'a Lengths,
    pub(crate) files: &'a [FileInfo],
    pub(crate) chosen: Option<&'a [usize]>,
    /// By file; None for one that is on no disk (`on_disk::lengths_now`).
    pub(crate) on_disk: &'a [Option<u64>],
}

/// Pieces of a saved map that are not here after all, because of files left out.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Lost {
    pub(crate) pieces: Vec<u32>,
    /// Of them, those that chosen files lie in, and whose parts are whole.
    pub(crate) vouched: Vouched,
}

impl LeftOut<'_> {
    pub(crate) fn is_chosen(&self, index: usize) -> bool {
        self.chosen.is_none_or(|c| c.contains(&index))
    }

    fn is_left_out(&self, index: usize) -> bool {
        self.files
            .get(index)
            .is_some_and(|f| !f.attrs.padding && f.len > 0 && !self.is_chosen(index))
    }

    /// The files (padding left out) with a byte in the piece, and where their part of it ends.
    fn files_of(&self, piece: u32) -> impl Iterator<Item = (usize, u64)> + '_ {
        let start = u64::from(piece) * u64::from(self.lengths.default_piece_length());
        let end = start + u64::from(self.lengths.default_piece_length());
        files_in(self.files, start, end)
            .filter(|(_, f)| !f.attrs.padding)
            .map(move |(i, f)| (i, end.min(f.offset_in_torrent + f.len) - f.offset_in_torrent))
    }

    /// The bytes of `index` up to `end` are on the disk, in a file that can be the torrent's.
    fn has_part(&self, index: usize, end: u64) -> bool {
        self.files.get(index).is_some_and(|f| {
            self.on_disk.get(index).copied().flatten().is_some_and(|len| len >= end && len <= f.len)
        })
    }

    /// A file left out is longer than the torrent says: it is another one.
    pub(crate) fn has_longer(&self) -> bool {
        self.files.iter().zip(self.on_disk).enumerate().any(|(index, (f, there))| {
            there.is_some_and(|len| len > f.len) && self.is_left_out(index)
        })
    }

    /// No chosen file lies in the piece but those in `files`.
    pub(crate) fn covers_chosen(&self, piece: u32, files: &[usize]) -> bool {
        self.files_of(piece).all(|(i, _)| !self.is_chosen(i) || files.contains(&i))
    }

    /// The pieces that lie in a file left out, and in a chosen one too when `shared`.
    fn border_pieces(&self, shared: bool) -> BF {
        let mut out = no_pieces(self.lengths);
        for index in (0..self.files.len()).filter(|i| self.is_left_out(*i)) {
            let range = self.files[index].piece_range_usize();
            if !shared {
                out[range].fill(true);
                continue;
            }
            // The others are the file's own.
            for piece in [range.start, range.end - 1] {
                let mut files = self.files_of(u32::try_from(piece).unwrap_or(u32::MAX));
                if files.any(|(i, _)| self.is_chosen(i)) {
                    out.set(piece, true);
                }
            }
        }
        out
    }

    /// The pieces of `have` with a byte in a file left out.
    pub(crate) fn claimed_borders(&self, have: &BitSlice<u8, Msb0>) -> BF {
        let mut borders = self.border_pieces(false);
        borders &= have;
        borders
    }

    /// Of the pieces of a map, those that chosen files share with files left out, with the files
    /// that have their part of it on the disk now.
    pub(crate) fn claims(&self, have: &BitSlice<u8, Msb0>) -> Vouched {
        self.border_pieces(true)
            .iter_ones()
            .filter(|p| have.get(*p).is_some_and(|b| *b))
            .filter_map(|p| {
                let piece = u32::try_from(p).ok()?;
                let files: Vec<usize> = self
                    .files_of(piece)
                    .filter(|(i, end)| self.has_part(*i, *end))
                    .map(|(i, _)| i)
                    .collect();
                files.iter().any(|i| self.is_chosen(*i)).then_some((piece, files))
            })
            .collect()
    }

    /// The pieces of the map `have` that lie in a file left out which is gone, too short for them
    /// or longer than the torrent says. None: a chosen file lacks bytes of a piece of the map.
    pub(crate) fn lost(&self, have: &BitSlice<u8, Msb0>) -> Option<Lost> {
        let mut out = Lost::default();
        for piece in have.iter_ones().filter_map(|p| u32::try_from(p).ok()) {
            if self.files_of(piece).all(|(i, end)| self.has_part(i, end)) {
                continue;
            }
            let short = |i: usize, end: u64| self.on_disk.get(i).copied().flatten().unwrap_or(0) < end;
            if self.files_of(piece).any(|(i, end)| self.is_chosen(i) && short(i, end)) {
                return None;
            }
            if self.files_of(piece).any(|(i, end)| !self.is_chosen(i) && !self.has_part(i, end)) {
                out.pieces.push(piece);
            }
        }
        let mut lost = no_pieces(self.lengths);
        for piece in &out.pieces {
            lost.set(*piece as usize, true);
        }
        out.vouched = self.claims(&lost);
        Some(out)
    }

    /// The pieces that chosen files share with files left out and that are not in `have`, although every
    /// file is long enough for its part of them: they may be here (issue #62).
    pub(crate) fn maybe_here(&self, have: &BitSlice<u8, Msb0>) -> BTreeSet<u32> {
        self.border_pieces(true)
            .iter_ones()
            .filter(|p| have.get(*p).is_some_and(|b| !*b))
            .filter_map(|p| u32::try_from(p).ok())
            .filter(|p| self.files_of(*p).all(|(i, end)| self.has_part(i, end)))
            .collect()
    }

    /// The file has all of its length.
    fn is_as_long(&self, index: usize) -> bool {
        self.on_disk.get(index).copied().flatten() == self.files.get(index).map(|f| f.len)
    }

    /// Of a map made by hand (issue #29), the pieces shared with files left out that it does not have,
    /// with the chosen files in them: it was said that the chosen files are whole, which says nothing
    /// of the others. Only while it is being said: a file chosen later is none of those.
    pub(crate) fn said_by_hand(&self, have: &BitSlice<u8, Msb0>) -> Vouched {
        self.lacking(have)
            .into_keys()
            .filter_map(|p| {
                let chosen: Vec<usize> =
                    self.files_of(p).map(|(i, _)| i).filter(|i| self.is_chosen(*i)).collect();
                chosen.iter().all(|i| self.is_as_long(*i)).then_some((p, chosen))
            })
            .collect()
    }

    /// The bitfield made by hand (issue #29) when all that is known of the files is how long they are
    /// on the disk: the pieces that lie in chosen files alone, and of the pieces `had` before those
    /// whose every byte is still there. What chosen files share with files left out is not in it unless
    /// it was had: equal sizes prove nothing of those.
    pub(crate) fn made_by_hand(&self, had: Option<&BitSlice<u8, Msb0>>) -> BF {
        let mut out = no_pieces(self.lengths);
        for piece in 0..self.lengths.total_pieces() {
            let id = piece as usize;
            let is_there = self.files_of(piece).all(|(i, end)| self.has_part(i, end));
            let is_own = self.files_of(piece).next().is_some()
                && self.files_of(piece).all(|(i, _)| self.is_chosen(i) && self.is_as_long(i));
            let was_had = had.is_some_and(|h| h.get(id).is_some_and(|b| *b));
            out.set(id, is_own || is_there && was_had);
        }
        out
    }

    /// Of what is known of pieces that lack bytes of files left out (`lacking`), what still holds with
    /// the pieces of `have` and the files as they are on the disk.
    pub(crate) fn still_vouched(&self, lacking: &Vouched, have: &BitSlice<u8, Msb0>) -> Vouched {
        let mut out = Vouched::new();
        for (piece, files) in lacking {
            if *piece >= self.lengths.total_pieces() || have[*piece as usize] {
                continue;
            }
            let parts: Vec<(usize, u64)> = self.files_of(*piece).collect();
            let whole: Vec<usize> = parts
                .iter()
                .filter(|(i, end)| files.contains(i) && self.has_part(*i, *end))
                .map(|(i, _)| *i)
                .collect();
            if !whole.is_empty() && whole.len() < parts.len() {
                out.insert(*piece, whole);
            }
        }
        out
    }

    /// The pieces that chosen files share with files left out and that are not in `have`, with the
    /// files that have their part of it on the disk.
    pub(crate) fn lacking(&self, have: &BitSlice<u8, Msb0>) -> Vouched {
        let mut shared = self.border_pieces(true);
        for piece in have.iter_ones().filter(|p| *p < shared.len()).collect::<Vec<_>>() {
            shared.set(piece, false);
        }
        self.claims(&shared)
    }

    /// Of the pieces not in `have`, those nobody can say anything of, with the files that have their
    /// part of it: the chosen ones have all of theirs, `sure` does not know them all to be right,
    /// and without the file left out the piece cannot be hashed. `wrong`: the parts known not to be
    /// right.
    pub(crate) fn unproven(
        &self,
        have: &BitSlice<u8, Msb0>,
        sure: &Vouched,
        wrong: &Vouched,
    ) -> Vouched {
        let has_all = |p: u32, chosen: bool| {
            self.files_of(p)
                .filter(|(i, _)| self.is_chosen(*i) == chosen)
                .all(|(i, end)| self.has_part(i, end))
        };
        let mut out = self.lacking(have);
        out.retain(|p, _| {
            has_all(*p, true)
                && !has_all(*p, false)
                && !wrong.contains_key(p)
                && !sure.get(p).is_some_and(|files| self.covers_chosen(*p, files))
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// Files of these lengths one after another, in pieces of 10.
    fn files(lens: &[u64]) -> (Lengths, Vec<FileInfo>) {
        let lengths = Lengths::new(lens.iter().sum(), 10).unwrap();
        let mut offset = 0;
        let infos = lens
            .iter()
            .enumerate()
            .map(|(i, &len)| {
                offset += len;
                FileInfo {
                    relative_filename: PathBuf::from(format!("{i}")),
                    offset_in_torrent: offset - len,
                    piece_range: lengths.iter_pieces_within_offset(offset - len, len),
                    attrs: Default::default(),
                    len,
                }
            })
            .collect();
        (lengths, infos)
    }

    fn map(lengths: &Lengths, pieces: impl IntoIterator<Item = usize>) -> BF {
        let mut b = no_pieces(lengths);
        for p in pieces {
            b.set(p, true);
        }
        b
    }

    fn pieces(bits: &BF) -> Vec<usize> {
        bits.iter_ones().collect()
    }

    /// a = 0..25 (pieces 0-2), b = 25..58 (2-5), c = 58..80 (5-7), b left out.
    const LENS: [u64; 3] = [25, 33, 22];
    const CHOSEN: [usize; 2] = [0, 2];

    #[test]
    fn a_file_left_out_takes_only_its_own_pieces_out_of_the_map() {
        let (lengths, infos) = files(&LENS);
        let look = |on_disk: [Option<u64>; 3], have: &[usize]| {
            let l = LeftOut {
                lengths: &lengths,
                files: &infos,
                chosen: Some(&CHOSEN),
                on_disk: &on_disk,
            };
            l.lost(&map(&lengths, have.iter().copied()))
        };
        let have = [0, 1, 2, 5, 6, 7];
        // All there; the file left out as long as the last piece of it that is here needs.
        assert_eq!(look([Some(25), Some(33), Some(22)], &have), Some(Lost::default()));
        assert_eq!(look([Some(25), Some(5), Some(22)], &have[..3]), Some(Lost::default()));
        // Gone: both pieces it shares, whole in the files that stay.
        let lost = look([Some(25), None, Some(22)], &have).unwrap();
        assert_eq!(lost.pieces, [2, 5]);
        assert_eq!(lost.vouched, Vouched::from([(2, vec![0]), (5, vec![2])]));
        // Cut short: only what is past its end. One longer than it can be is not the torrent's.
        let lost = look([Some(25), Some(5), Some(22)], &have).unwrap();
        assert_eq!(lost.pieces, [5]);
        assert_eq!(look([Some(25), Some(34), Some(22)], &have).unwrap().pieces, [2, 5]);
        // A piece of its own is of no use to anybody else.
        let lost = look([Some(25), None, Some(22)], &[0, 1, 2, 3, 6, 7]).unwrap();
        assert_eq!((lost.pieces, lost.vouched.len()), (vec![2, 3], 1));
        // A chosen file gone, or too short for what the map has of it: no map.
        assert_eq!(look([None, Some(33), Some(22)], &have), None);
        assert_eq!(look([Some(24), None, Some(22)], &have), None);
        assert!(look([Some(24), Some(33), Some(22)], &[0, 1, 5]).is_some(), "not needed yet");
    }

    #[test]
    fn what_is_known_of_the_borders_holds_while_the_files_do() {
        let (lengths, infos) = files(&LENS);
        let gone = [Some(25), None, Some(22)];
        let l = |on_disk| LeftOut {
            lengths: &lengths,
            files: &infos,
            chosen: Some(&CHOSEN),
            on_disk,
        };
        let have = map(&lengths, [0, 1, 6, 7]);
        let lacking = l(&gone).claims(&map(&lengths, 0..8));
        assert_eq!(lacking, Vouched::from([(2, vec![0]), (5, vec![2])]));
        assert_eq!(l(&gone).still_vouched(&lacking, &have), lacking);
        // A file that is short now has no part.
        let short = [Some(20), None, Some(22)];
        assert_eq!(l(&short).still_vouched(&lacking, &have), Vouched::from([(5, vec![2])]));
        // The bytes are back, and may be read; until then nothing changes.
        let there = [Some(25), Some(33), Some(22)];
        assert_eq!(l(&there).still_vouched(&lacking, &have), lacking);
        assert_eq!(l(&there).maybe_here(&have), [2, 5].into());
        assert!(l(&gone).maybe_here(&have).is_empty());
        // Of a short one only what it is long enough for; nothing that is here, or b's own.
        assert_eq!(l(&[Some(25), Some(5), Some(22)]).maybe_here(&have), [2].into());
        assert!(l(&there).maybe_here(&map(&lengths, [2, 5])).is_empty());
        // Here again: nothing to know of them. Nor of another torrent's.
        assert!(l(&there).still_vouched(&lacking, &map(&lengths, 0..8)).is_empty());
        let odd = Vouched::from([(90, vec![0]), (0, vec![7])]);
        assert!(l(&gone).still_vouched(&odd, &map(&lengths, [])).is_empty());
    }

    #[test]
    fn a_map_made_by_hand_takes_nothing_away_that_is_there() {
        let (lengths, infos) = files(&LENS);
        let l = |on_disk| LeftOut {
            lengths: &lengths,
            files: &infos,
            chosen: Some(&CHOSEN),
            on_disk,
        };
        let short = [Some(25), Some(5), Some(22)];
        assert_eq!(pieces(&l(&short).made_by_hand(None)), [0, 1, 6, 7]);
        // The piece 2 was here and still is, 5 is not there any more; 3 is b's own.
        let had = map(&lengths, [2, 3, 5]);
        assert_eq!(pieces(&l(&short).made_by_hand(Some(&had))), [0, 1, 2, 6, 7]);
        let there = [Some(25), Some(33), Some(22)];
        assert_eq!(pieces(&l(&there).made_by_hand(Some(&had))), [0, 1, 2, 3, 5, 6, 7]);
        // Sizes prove nothing of what is shared, whatever they are.
        assert_eq!(pieces(&l(&there).made_by_hand(None)), [0, 1, 6, 7]);
        // The chosen files are whole without the shared pieces: that is what was said.
        let have = map(&lengths, [0, 1, 6, 7]);
        let said = Vouched::from([(2, vec![0]), (5, vec![2])]);
        for on_disk in [&short, &there, &[Some(25), None, Some(22)]] {
            assert_eq!(l(on_disk).said_by_hand(&have), said);
        }
        assert_eq!(l(&[Some(24), None, Some(22)]).said_by_hand(&have).len(), 1);
    }

    #[test]
    fn what_nobody_can_say_is_counted_apart_from_what_is_wrong() {
        let (lengths, infos) = files(&LENS);
        let l = |on_disk| LeftOut {
            lengths: &lengths,
            files: &infos,
            chosen: Some(&CHOSEN),
            on_disk,
        };
        let have = map(&lengths, [0, 1, 6, 7]);
        let none = Vouched::new();
        let gone = [Some(25), None, Some(22)];
        assert_eq!(l(&gone).unproven(&have, &none, &none).len(), 2);
        let first = Vouched::from([(2, vec![0])]);
        assert_eq!(l(&gone).unproven(&have, &first, &none).len(), 1, "its part is known to be right");
        assert_eq!(l(&gone).unproven(&have, &none, &first).len(), 1, "its part is known to be wrong");
        // All of the piece is there and it does not match: it was hashed, and is wrong.
        assert_eq!(l(&[Some(25), Some(33), Some(22)]).unproven(&have, &none, &none).len(), 0);
        // A chosen file is short: that is known, too.
        assert_eq!(l(&[Some(20), None, Some(22)]).unproven(&have, &none, &none).len(), 1);
    }

    #[test]
    fn small_files_share_a_piece() {
        // a = 0..4 and b = 4..7 in piece 0 with the start of c = 7..30; b left out.
        let (lengths, infos) = files(&[4, 3, 23]);
        let l = LeftOut {
            lengths: &lengths,
            files: &infos,
            chosen: Some(&[0, 2]),
            on_disk: &[Some(4), None, Some(23)],
        };
        assert_eq!(l.claims(&map(&lengths, 0..3)), Vouched::from([(0, vec![0, 2])]));
        assert_eq!(pieces(&l.claimed_borders(&map(&lengths, 0..3))), [0]);
        assert_eq!(l.lacking(&map(&lengths, [1, 2])), Vouched::from([(0, vec![0, 2])]));
    }

    #[test]
    fn nothing_is_left_out_of_a_whole_torrent() {
        let (lengths, infos) = files(&LENS);
        let l = LeftOut {
            lengths: &lengths,
            files: &infos,
            chosen: None,
            on_disk: &[Some(25), Some(33), Some(22)],
        };
        let all = map(&lengths, 0..8);
        assert!(l.claims(&all).is_empty() && l.claimed_borders(&all).not_any());
        assert_eq!(l.lost(&all), Some(Lost::default()));
    }
}
