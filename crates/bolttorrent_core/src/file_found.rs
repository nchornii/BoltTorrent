//! What a check of chosen files of a torrent says (issue #42): of each file, of a check under way,
//! and at its end. `engine/file_check.rs` reads; this is what it tells the window and the Web API.

use serde::Serialize;

use crate::status::CheckingFile;

/// What a check of chosen files found of one of them. It stands until something of the file
/// changes: a piece comes from a peer, another check, a cut.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FileFound {
    /// Its length in the torrent.
    pub length: u64,
    /// Its length on the disk; None when it is not there.
    pub on_disk: Option<u64>,
    /// Bytes of it in pieces found whole.
    pub good: u64,
    /// Bytes of it nobody can say anything about: they are in pieces it shares with a file that is
    /// missing, too short, deleted or unreadable, or that may be the damaged one of the two.
    pub unsure: u64,
    /// The files those pieces hang on, by their paths in the torrent (`/` between the parts): the
    /// first three.
    pub hangs_on: Vec<String>,
    /// How many more there are.
    pub hangs_on_more: u32,
    /// Bytes of it that counted as here before, and are damaged.
    pub lost: u64,
    /// It is there and could not be read, or not all of it, for this reason. What was not read
    /// keeps the state it had.
    pub unreadable: Option<String>,
}

/// [`FileFound`] in one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileVerdict {
    /// All of it is here, and it has its length.
    Whole,
    /// All the torrent wants of it is here, and `extra` bytes follow that are not the torrent's.
    Longer { extra: u64 },
    /// All that could be confirmed is whole; the rest hangs on other files.
    Unsure,
    /// Something that was here is damaged.
    Damaged,
    /// A part of it is here (or nothing of a file that is there): the rest was never downloaded, or
    /// is not what the torrent says.
    Part,
    /// It is not on the disk.
    Missing,
    /// It could not be read.
    Unreadable,
}

impl FileFound {
    pub fn verdict(&self) -> FileVerdict {
        let extra = self.on_disk.map_or(0, |there| there.saturating_sub(self.length));
        if self.unreadable.is_some() {
            FileVerdict::Unreadable
        } else if self.on_disk.is_none() && self.length > 0 {
            FileVerdict::Missing
        } else if self.lost > 0 {
            FileVerdict::Damaged
        } else if self.good >= self.length {
            if extra > 0 { FileVerdict::Longer { extra } } else { FileVerdict::Whole }
        } else if self.unsure > 0 && self.good + self.unsure >= self.length {
            FileVerdict::Unsure
        } else {
            FileVerdict::Part
        }
    }

    /// All that the torrent wants of it is here.
    pub fn is_good(&self) -> bool {
        matches!(self.verdict(), FileVerdict::Whole | FileVerdict::Longer { .. })
    }
}

/// A check of chosen files under way, for the torrent's row.
#[derive(Debug, Clone, PartialEq)]
pub struct FilesCheckRow {
    /// How many files it was asked for.
    pub files: u32,
    /// Bytes to read in all: the pieces that touch them.
    pub bytes: u64,
    /// How far it is, 0.0..=1.0; None while it waits for its turn in the line of checks.
    pub fraction: Option<f32>,
    /// The file it reads now.
    pub file: Option<CheckingFile>,
}

/// How a check of chosen files ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FilesCheckEnd {
    /// Everything asked for was read.
    #[default]
    Done,
    /// Somebody stopped it, or paused the torrent. The files read by then have their results.
    Stopped,
    /// All files of the torrent are checked instead: a full check was under way, or asked for.
    AllChecked,
    /// Its files are moved, renamed, deleted or taken off the list.
    Interrupted,
}

/// What a check of chosen files told at its end.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FilesChecked {
    pub end: FilesCheckEnd,
    /// Each file that was read, by its index, in the torrent's order.
    pub files: Vec<(usize, FileFound)>,
    /// Bytes that counted as here, are damaged, and are downloaded again (at once, or when the
    /// torrent runs).
    pub again: u64,
    /// Extra bytes cut off ends of files, when that was asked for with the check.
    pub cut: u64,
}

impl FilesChecked {
    /// How many files are whole (with or without something after their end).
    pub fn good(&self) -> usize {
        self.files.iter().filter(|(_, f)| f.is_good()).count()
    }
}

/// What a cut of the extra bytes did (`Engine::cut_extra`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CutFiles {
    /// The files that have their length now, by index, and the bytes that went.
    pub cut: Vec<(usize, u64)>,
    /// The files left as they were, and why.
    pub kept: Vec<(usize, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_for_what_was_found() {
        let of = |good, unsure, lost, on_disk| {
            FileFound { length: 100, on_disk, good, unsure, lost, ..Default::default() }.verdict()
        };
        assert_eq!(of(100, 0, 0, Some(100)), FileVerdict::Whole);
        assert_eq!(of(100, 0, 0, Some(104)), FileVerdict::Longer { extra: 4 });
        // The end hangs on a neighbour: no word of damage, and nothing to cut.
        assert_eq!(of(90, 10, 0, Some(100)), FileVerdict::Unsure);
        assert_eq!(of(90, 10, 0, Some(104)), FileVerdict::Unsure);
        assert_eq!(of(80, 10, 10, Some(100)), FileVerdict::Damaged);
        assert_eq!(of(80, 10, 0, Some(100)), FileVerdict::Part);
        assert_eq!(of(0, 0, 0, Some(100)), FileVerdict::Part);
        assert_eq!(of(60, 0, 0, Some(60)), FileVerdict::Part, "cut short");
        assert_eq!(of(0, 10, 0, None), FileVerdict::Missing);
        let empty = FileFound::default();
        assert_eq!(empty.verdict(), FileVerdict::Whole, "an empty file need not be there");
        let locked = FileFound { unreadable: Some("in use".into()), ..empty };
        assert_eq!(locked.verdict(), FileVerdict::Unreadable);
    }
}
