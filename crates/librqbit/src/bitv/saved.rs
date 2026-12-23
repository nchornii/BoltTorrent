//! BoltTorrent (issue #32): how the pieces of a torrent are saved. `<hash>.bitv` has a bit for
//! each piece that is here, and a piece without one is missing. While pieces wait for their check
//! that would be a lie about them, so until then the torrent has `<hash>.part` instead: the
//! pieces that are here and, apart, the ones known to be missing. What is in neither was not read
//! yet, so a file cut short or filled with zeros by a power cut only means more to read.
//!
//! There is one of the two at a time. On the way to `.part` the `.bitv` goes first, on the way
//! back it is written first; with both there the `.bitv` is right (`BitVFactory::load`).

use std::{
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::Context;
use bitvec::{order::Msb0, slice::BitSlice};

use crate::{chunk_tracker::Unread, storage::filesystem::OurFileExt, type_aliases::BF};

const PART_HEADER: &[u8; 8] = b"BTPART1\n";

/// `<hash>.part`, next to `<hash>.bitv`.
pub(crate) fn part_filename(bitv: &Path) -> PathBuf {
    bitv.with_extension("part")
}

/// The pieces as they are saved.
pub(super) struct Saved {
    part: bool,
    bytes: Vec<u8>,
}

impl Saved {
    /// `have` are the checked pieces. Those the saved progress claims stay saved as here: the
    /// next start asks a sample of them again.
    pub(super) fn new(have: &BitSlice<u8, Msb0>, unread: Option<&Unread>) -> Self {
        let mut here: BF = have.to_bitvec().into_boxed_bitslice();
        let Some(unread) = unread else {
            return Self { part: false, bytes: here.as_raw_slice().to_vec() };
        };
        here |= unread.claimed.as_bitslice();
        if !unread.unknown.any() {
            return Self { part: false, bytes: here.as_raw_slice().to_vec() };
        }
        let mut missing: BF = unread.unknown.clone();
        missing |= here.as_bitslice();
        let missing = !missing;
        let mut bytes = PART_HEADER.to_vec();
        bytes.extend_from_slice(here.as_raw_slice());
        bytes.extend_from_slice(missing.as_raw_slice());
        Self { part: true, bytes }
    }
}

/// What a `.part` file says: the pieces that are here and the ones that are missing. None when
/// it is not one of a torrent with this many bytes in its bitfield.
pub(crate) fn read_part(bytes: &[u8], bitfield_len: usize) -> Option<(BF, BF)> {
    let bits = bytes.strip_prefix(PART_HEADER)?;
    if bitfield_len == 0 || bits.len() != bitfield_len * 2 {
        return None;
    }
    let (here, missing) = bits.split_at(bitfield_len);
    let here = BF::from_boxed_slice(here.into());
    let mut missing = BF::from_boxed_slice(missing.into());
    // Written while a piece came: it is here.
    for piece in here.iter_ones() {
        missing.set(piece, false);
    }
    Some((here, missing))
}

/// Writes a whole file that is on the disk before it takes its name.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let mut file =
        std::fs::File::create(&tmp).with_context(|| format!("error creating {tmp:?}"))?;
    file.write_all(bytes).with_context(|| format!("error writing {tmp:?}"))?;
    file.sync_all().with_context(|| format!("error flushing {tmp:?}"))?;
    drop(file);
    std::fs::rename(&tmp, path).with_context(|| format!("error renaming {tmp:?} to {path:?}"))
}

pub(crate) fn remove_if_there(path: &Path) -> anyhow::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("error removing {path:?}"))
        }
        _ => Ok(()),
    }
}

/// The file the pieces of one torrent are saved in, under one of its two names. All of it waits
/// for the disk.
pub(super) struct SavedFile {
    bitv: PathBuf,
    part: bool,
    file: std::fs::File,
}

impl SavedFile {
    /// The `.bitv` that is there.
    pub(super) fn open(bitv: PathBuf) -> std::io::Result<Self> {
        let file = std::fs::OpenOptions::new().write(true).open(&bitv)?;
        Ok(Self { bitv, part: false, file })
    }

    /// Saves the pieces in a new file and takes away the one under the other name.
    pub(super) fn create(bitv: PathBuf, saved: &Saved) -> anyhow::Result<Self> {
        let part_name = part_filename(&bitv);
        let path = if saved.part { &part_name } else { &bitv };
        if saved.part {
            remove_if_there(&bitv)?;
        }
        write_whole(path, &saved.bytes)?;
        if !saved.part {
            remove_if_there(&part_name)?;
        }
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .with_context(|| format!("error opening {path:?}"))?;
        Ok(Self { bitv, part: saved.part, file })
    }

    fn path(&self) -> PathBuf {
        if self.part {
            part_filename(&self.bitv)
        } else {
            self.bitv.clone()
        }
    }

    /// Saves the pieces, under the other name when they are no longer (or now) all known. Not
    /// when the file was removed meanwhile: the torrent is gone, or is checked anew.
    pub(super) fn write(&mut self, saved: &Saved) -> anyhow::Result<()> {
        if saved.part != self.part {
            if !self.path().try_exists()? {
                return Ok(());
            }
            *self = Self::create(self.bitv.clone(), saved)?;
            return Ok(());
        }
        self.file.pwrite_all(0, &saved.bytes)?;
        if let Err(e) = self.file.sync_all() {
            tracing::error!(filename=?self.path(), "error fsyncing bitv: {e:#}");
        }
        Ok(())
    }

    /// After an error: nothing saved is better than something wrong.
    pub(super) fn remove(&self) -> anyhow::Result<()> {
        remove_if_there(&self.bitv).and(remove_if_there(&part_filename(&self.bitv)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(bytes: &[u8]) -> BF {
        BF::from_boxed_slice(bytes.into())
    }

    fn unread(claimed: u8, unknown: u8) -> Unread {
        Unread {
            claimed: bits(&[claimed]),
            unknown: bits(&[unknown]),
            absent: bits(&[0]),
        }
    }

    #[test]
    fn a_piece_that_was_not_read_is_never_saved_as_missing() {
        let have = bits(&[0b1000_0000]);
        let saved = Saved::new(&have, Some(&unread(0b0100_0000, 0b0011_0000)));
        assert!(saved.part);
        let (here, missing) = read_part(&saved.bytes, 1).unwrap();
        assert_eq!(here.as_raw_slice(), [0b1100_0000]);
        assert_eq!(missing.as_raw_slice(), [0b0000_1111]);

        // Every piece is known, or claimed by the progress saved before: a plain bitfield.
        for unread in [None, Some(unread(0b0100_0000, 0))] {
            let saved = Saved::new(&have, unread.as_ref());
            assert!(!saved.part);
            let claimed = if unread.is_some() { 0b0100_0000 } else { 0 };
            assert_eq!(saved.bytes, [0b1000_0000 | claimed]);
        }
    }

    #[test]
    fn a_damaged_part_file_says_nothing() {
        let good = Saved::new(&bits(&[0x80]), Some(&unread(0, 0x40))).bytes;
        assert!(read_part(&good, 1).is_some());
        assert!(read_part(&good, 2).is_none(), "another torrent's");
        assert!(read_part(&good[..good.len() - 1], 1).is_none(), "cut short");
        assert!(read_part(&vec![0; good.len()], 1).is_none(), "zeros");
        assert!(read_part(&[], 0).is_none());
        // Its header there and the rest zeros: nothing is known, nothing is called missing.
        let mut torn = good;
        torn[PART_HEADER.len()..].fill(0);
        let (here, missing) = read_part(&torn, 1).unwrap();
        assert!(here.not_any() && missing.not_any());
    }

    #[test]
    fn one_file_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let bitv = dir.path().join("x.bitv");
        let part = part_filename(&bitv);
        std::fs::write(&bitv, [0xff]).unwrap();
        let have = bits(&[0x80]);
        let some = Saved::new(&have, Some(&unread(0, 0x40)));
        let all = Saved::new(&have, None);

        let mut file = SavedFile::create(bitv.clone(), &some).unwrap();
        assert!(!bitv.exists() && part.exists());
        file.write(&some).unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), some.bytes);
        file.write(&all).unwrap();
        assert_eq!(std::fs::read(&bitv).unwrap(), [0x80]);
        assert!(!part.exists());
        file.write(&some).unwrap();
        assert!(!bitv.exists() && part.exists());

        // Cleared from outside: the last word of a torrent that is gone brings nothing back.
        std::fs::remove_file(&part).unwrap();
        file.write(&all).unwrap();
        file.write(&some).unwrap();
        assert!(!bitv.exists() && !part.exists());
    }
}
