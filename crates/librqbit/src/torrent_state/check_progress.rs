//! BoltTorrent (issue #9): how far the check of a torrent's files has come, file by file. A check
//! reads the pieces in their order, so its place in the torrent tells what it read of each file
//! and which one it reads now; a piece found whole counts for every file it lies in.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

use bitvec::{order::Msb0, slice::BitSlice};
use librqbit_core::lengths::{Lengths, ValidPieceIndex};

use crate::file_info::FileInfo;

use super::stats::{CheckFiles, CheckPhase, CheckStats, CheckedFile};

pub(crate) struct CheckProgress {
    phase: AtomicU8,
    /// How far the check is, in bytes of the torrent (`TorrentStats::progress_bytes`): read so far
    /// in a full check; a sample's share of the pieces it reads, as bytes.
    bytes: AtomicU64,
    /// Where the check is in the torrent: every byte before it was gone past.
    position: AtomicU64,
    sample_done: AtomicU32,
    sample_total: AtomicU32,
    /// Of each file, the bytes in pieces found whole.
    good: Box<[AtomicU64]>,
    /// The file could not be read.
    unreadable: Box<[AtomicBool]>,
}

impl CheckProgress {
    pub fn new(files: usize) -> Self {
        Self {
            phase: AtomicU8::new(0),
            bytes: AtomicU64::new(0),
            position: AtomicU64::new(0),
            sample_done: AtomicU32::new(0),
            sample_total: AtomicU32::new(0),
            good: (0..files).map(|_| AtomicU64::new(0)).collect(),
            unreadable: (0..files).map(|_| AtomicBool::new(false)).collect(),
        }
    }

    /// A check starts from nothing: a check paused and started again reads every piece again,
    /// and its count must not go on from where the paused one stopped.
    pub fn restart(&self) {
        self.set_phase(CheckPhase::Waiting);
        self.bytes.store(0, Ordering::Relaxed);
        self.position.store(0, Ordering::Relaxed);
        self.sample_done.store(0, Ordering::Relaxed);
        self.sample_total.store(0, Ordering::Relaxed);
        for g in self.good.iter() {
            g.store(0, Ordering::Relaxed);
        }
        for u in self.unreadable.iter() {
            u.store(false, Ordering::Relaxed);
        }
    }

    pub fn set_phase(&self, phase: CheckPhase) {
        let v = match phase {
            CheckPhase::Waiting => 0,
            CheckPhase::Sample => 1,
            CheckPhase::Full => 2,
        };
        self.phase.store(v, Ordering::Relaxed);
    }

    pub fn phase(&self) -> CheckPhase {
        match self.phase.load(Ordering::Relaxed) {
            1 => CheckPhase::Sample,
            2 => CheckPhase::Full,
            _ => CheckPhase::Waiting,
        }
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    pub fn set_bytes(&self, bytes: u64) {
        self.bytes.store(bytes, Ordering::Relaxed);
    }

    /// A full check read a piece of `len` bytes: it is past it.
    pub fn advance(&self, len: u64) {
        let now = self.bytes.fetch_add(len, Ordering::Relaxed) + len;
        self.position.store(now, Ordering::Relaxed);
    }

    /// The check of single pieces (issue #32) reads the one that starts at `position`.
    pub fn read_at(&self, position: u64) {
        self.position.store(position, Ordering::Relaxed);
    }

    /// It has read so much more.
    pub fn advance_bytes(&self, len: u64) {
        self.bytes.fetch_add(len, Ordering::Relaxed);
    }

    /// A sample reads its piece number `done` (from 0) of `total`, which starts at `position`.
    pub fn sample_at(&self, done: u32, total: u32, position: u64) {
        self.sample_total.store(total, Ordering::Relaxed);
        self.sample_done.store(done, Ordering::Relaxed);
        self.position.store(position, Ordering::Relaxed);
    }

    /// The piece was found whole: it counts for each file it lies in.
    pub fn piece_good(&self, lengths: &Lengths, files: &[FileInfo], piece: ValidPieceIndex) {
        let start = lengths.piece_offset(piece);
        let end = start + u64::from(lengths.piece_length(piece));
        for (i, f) in files_in(files, start, end) {
            let size = lengths.size_of_piece_in_file(piece.get(), f.offset_in_torrent, f.len);
            self.good[i].fetch_add(size, Ordering::Relaxed);
        }
    }

    /// A sample checks the saved progress: until it finds a piece broken, what the saved bitfield
    /// has of each file is what the files are found to have.
    pub fn claim(&self, lengths: &Lengths, files: &[FileInfo], have: &BitSlice<u8, Msb0>) {
        for (slot, f) in self.good.iter().zip(files) {
            let bytes = f
                .piece_range
                .clone()
                .filter(|p| have.get(*p as usize).is_some_and(|b| *b))
                .map(|p| lengths.size_of_piece_in_file(p, f.offset_in_torrent, f.len))
                .sum();
            slot.store(bytes, Ordering::Relaxed);
        }
    }

    pub fn mark_unreadable(&self, file: usize) {
        if let Some(u) = self.unreadable.get(file) {
            u.store(true, Ordering::Relaxed);
        }
    }

    /// The files of the bytes `start..end` could not be read.
    pub fn unreadable_range(&self, files: &[FileInfo], start: u64, end: u64) {
        for (i, _) in files_in(files, start, end) {
            self.mark_unreadable(i);
        }
    }

    pub fn stats(&self, files: &[FileInfo]) -> CheckStats {
        let phase = self.phase();
        let position = self.position.load(Ordering::Relaxed);
        CheckStats {
            phase,
            position,
            sample_done: self.sample_done.load(Ordering::Relaxed),
            sample_total: self.sample_total.load(Ordering::Relaxed),
            file: (phase != CheckPhase::Waiting)
                .then(|| reading_at(files, position))
                .flatten()
                .map(|index| CheckedFile {
                    index,
                    checked: checked_of(&files[index], position),
                    length: files[index].len,
                }),
        }
    }

    pub fn files(&self, files: &[FileInfo]) -> CheckFiles {
        let stats = self.stats(files);
        CheckFiles {
            checked: files.iter().map(|f| checked_of(f, stats.position)).collect(),
            good: self.good.iter().map(|g| g.load(Ordering::Relaxed)).collect(),
            unreadable: self
                .unreadable
                .iter()
                .map(|u| u.load(Ordering::Relaxed))
                .collect(),
            stats,
        }
    }
}

/// What a check at `position` (bytes of the torrent gone past, in order) went past of `f`.
pub(crate) fn checked_of(f: &FileInfo, position: u64) -> u64 {
    position.saturating_sub(f.offset_in_torrent).min(f.len)
}

/// The file a check at `position` reads: the first one, neither empty nor padding, that ends
/// after it. None past the end. The files lie in the torrent's order.
pub(crate) fn reading_at(files: &[FileInfo], position: u64) -> Option<usize> {
    let first = files.partition_point(|f| f.offset_in_torrent + f.len <= position);
    (first..files.len()).find(|&i| files[i].len > 0 && !files[i].attrs.padding)
}

/// The files (and their indices) with a byte in `start..end`.
pub(crate) fn files_in(
    files: &[FileInfo],
    start: u64,
    end: u64,
) -> impl Iterator<Item = (usize, &FileInfo)> {
    let first = files.partition_point(|f| f.offset_in_torrent + f.len <= start);
    files
        .iter()
        .enumerate()
        .skip(first)
        .take_while(move |(_, f)| f.offset_in_torrent < end)
        .filter(|(_, f)| f.len > 0)
}

#[cfg(test)]
mod tests {
    use librqbit_core::torrent_metainfo::FileDetailsAttrs;

    use super::*;

    /// Files of these lengths one after another; `pad` marks padding files.
    fn layout(lens: &[(u64, bool)], piece: u32) -> (Vec<FileInfo>, Lengths) {
        let mut offset = 0;
        let total: u64 = lens.iter().map(|(l, _)| l).sum();
        let lengths = Lengths::new(total, piece).unwrap();
        let files = lens
            .iter()
            .enumerate()
            .map(|(i, &(len, pad))| {
                let first = u32::try_from(offset / u64::from(piece)).unwrap();
                let end = u32::try_from((offset + len).div_ceil(u64::from(piece))).unwrap();
                let f = FileInfo {
                    relative_filename: format!("f{i}").into(),
                    offset_in_torrent: offset,
                    piece_range: first..end.max(first),
                    attrs: FileDetailsAttrs {
                        padding: pad,
                        ..Default::default()
                    },
                    len,
                };
                offset += len;
                f
            })
            .collect();
        (files, lengths)
    }

    #[test]
    fn the_place_of_a_check_says_what_it_read_of_each_file() {
        // 10 bytes, an empty file, 6 bytes of padding, 20 bytes; pieces of 8.
        let (files, _) = layout(&[(10, false), (0, false), (6, true), (20, false)], 8);
        let at = |pos| {
            (
                files.iter().map(|f| checked_of(f, pos)).collect::<Vec<_>>(),
                reading_at(&files, pos),
            )
        };
        assert_eq!(at(0), (vec![0, 0, 0, 0], Some(0)));
        assert_eq!(at(8), (vec![8, 0, 0, 0], Some(0)));
        // The first file is read: the next one with bytes to read is the last (the empty one and
        // the padding are passed over).
        assert_eq!(at(10), (vec![10, 0, 0, 0], Some(3)));
        assert_eq!(at(13), (vec![10, 0, 3, 0], Some(3)));
        assert_eq!(at(24), (vec![10, 0, 6, 8], Some(3)));
        assert_eq!(at(36), (vec![10, 0, 6, 20], None));
    }

    #[test]
    fn a_whole_piece_counts_for_every_file_it_lies_in() {
        let (files, lengths) = layout(&[(10, false), (0, false), (6, true), (20, false)], 8);
        let p = CheckProgress::new(files.len());
        let piece = |i| lengths.validate_piece_index(i).unwrap();
        // Piece 1 (bytes 8..16): 2 bytes of the first file, the padding, nothing of the last.
        p.piece_good(&lengths, &files, piece(1));
        // The last piece (32..36) is short: 4 bytes of the last file.
        p.piece_good(&lengths, &files, piece(4));
        let got = p.files(&files);
        assert_eq!(got.good, vec![2, 0, 6, 4]);
        p.unreadable_range(&files, 16, 24);
        assert_eq!(p.files(&files).unreadable, vec![false, false, false, true]);

        // The saved bitfield claims pieces 0 and 2: the sample starts from what it says.
        let mut have = bitvec::bitvec![u8, Msb0; 0; 5];
        have.set(0, true);
        have.set(2, true);
        p.claim(&lengths, &files, &have);
        assert_eq!(p.files(&files).good, vec![8, 0, 0, 8]);

        p.restart();
        let zero = p.files(&files);
        assert_eq!((zero.good, zero.unreadable), (vec![0; 4], vec![false; 4]));
    }

    #[test]
    fn only_a_running_check_names_the_file_it_reads() {
        let (files, _) = layout(&[(10, false), (20, false)], 8);
        let p = CheckProgress::new(files.len());
        assert_eq!(p.stats(&files).file, None);
        p.set_phase(CheckPhase::Full);
        p.advance(8);
        p.advance(8);
        let s = p.stats(&files);
        assert_eq!((s.position, p.bytes()), (16, 16));
        assert_eq!(
            s.file,
            Some(CheckedFile {
                index: 1,
                checked: 6,
                length: 20
            })
        );
        // Paused: it says where it stopped, and names no file.
        p.set_phase(CheckPhase::Waiting);
        assert_eq!((p.stats(&files).position, p.stats(&files).file), (16, None));
        assert_eq!(p.files(&files).checked, vec![10, 6]);
    }
}
