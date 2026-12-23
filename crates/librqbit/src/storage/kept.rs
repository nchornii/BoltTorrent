//! BoltTorrent (issue #34): what stays of a file deleted from the disk. A piece of a torrent may
//! begin in one file and end in the next, so the first and the last bytes of a deleted file can
//! belong to pieces its neighbours still seed. Only those bytes are kept, in a small file of their
//! own; every other byte of the file is on no disk.

use std::ops::Range;

use serde_derive::{Deserialize, Serialize};

/// The folder inside a torrent's folder the small files are in. Never a part of a torrent made
/// of that folder.
pub const KEPT_FOLDER: &str = ".bolttorrent";

/// The bytes kept of a deleted file: its first `head` and its last `tail` ones, stored one after
/// the other. Both 0: nothing of it is kept, and there is no small file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptEnds {
    #[serde(default)]
    pub head: u64,
    #[serde(default)]
    pub tail: u64,
}

impl KeptEnds {
    /// The length of the small file they are in.
    pub fn stored(&self) -> u64 {
        self.head.saturating_add(self.tail)
    }

    /// The bytes that are on no disk, of a file of `length`.
    pub fn gone(&self, length: u64) -> Range<u64> {
        let from = self.head.min(length);
        from..length.saturating_sub(self.tail).max(from)
    }

    /// Where `len` bytes at `offset` of a file of `length` are in the small file. None when one
    /// of them is gone: they are never answered with other bytes.
    pub fn place(&self, length: u64, offset: u64, len: u64) -> Option<u64> {
        let end = offset.checked_add(len).filter(|&end| end <= length)?;
        let gone = self.gone(length);
        if gone.is_empty() || end <= gone.start {
            Some(offset)
        } else if offset >= gone.end {
            Some(gone.start + (offset - gone.end))
        } else {
            None
        }
    }

    /// What `TorrentStorage::length_on_disk` says of a file of `length` whose small file is
    /// `there` bytes long: the whole length when both ends are there, else as much of the head
    /// as there is.
    pub fn whole_length(&self, length: u64, there: u64) -> u64 {
        if there >= self.stored() {
            length
        } else {
            there.min(self.head).min(length)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::KeptEnds;

    #[test]
    fn the_ends_are_found_and_the_middle_is_gone() {
        let kept = KeptEnds { head: 3, tail: 4 };
        assert_eq!(kept.stored(), 7);
        assert_eq!(kept.gone(20), 3..16);
        // The head as it lies, the tail right after it.
        assert_eq!(kept.place(20, 0, 3), Some(0));
        assert_eq!(kept.place(20, 1, 2), Some(1));
        assert_eq!(kept.place(20, 16, 4), Some(3));
        assert_eq!(kept.place(20, 19, 1), Some(6));
        // One byte of the middle, or past the end: nothing, never other bytes.
        for (offset, len) in [(0, 4), (3, 1), (10, 2), (15, 2), (2, 18), (18, 3), (u64::MAX, 2)] {
            assert_eq!(kept.place(20, offset, len), None, "{len} bytes at {offset}");
        }
    }

    #[test]
    fn a_file_kept_whole_or_not_at_all() {
        // A small file inside one shared piece: all of it stays.
        let whole = KeptEnds { head: 5, tail: 0 };
        assert!(whole.gone(5).is_empty());
        assert_eq!(whole.place(5, 0, 5), Some(0));
        // Both of its pieces are shared: nothing between them is gone, a read may cross.
        let both = KeptEnds { head: 3, tail: 2 };
        assert!(both.gone(5).is_empty());
        assert_eq!(both.place(5, 1, 4), Some(1));
        let none = KeptEnds::default();
        assert_eq!(none.gone(5), 0..5);
        assert_eq!(none.place(5, 0, 1), None);
        // Ends longer than the file (a record written by hand): nothing past the file.
        let odd = KeptEnds { head: 9, tail: 9 };
        assert!(odd.gone(5).is_empty());
        assert_eq!(odd.place(5, 4, 2), None);
    }

    #[test]
    fn a_small_file_cut_short_has_no_tail() {
        let kept = KeptEnds { head: 3, tail: 4 };
        assert_eq!(kept.whole_length(20, 7), 20);
        assert_eq!(kept.whole_length(20, 9), 20);
        assert_eq!(kept.whole_length(20, 6), 3, "its tail is not all there");
        assert_eq!(kept.whole_length(20, 2), 2);
        assert_eq!(kept.whole_length(20, 0), 0);
    }
}
