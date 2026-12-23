//! BoltTorrent (issue #54): what tells a sound file from a damaged one when a piece cannot be put
//! together. A piece that a chosen file shares with one left out has one hash for both; with the other
//! file gone nobody can say any more whether the chosen one's bytes in it are right. So while the piece
//! is whole each file's own part of it is hashed too, in the very read that its hash confirms. Those sums
//! are of the torrent, not of a disk or a day: they hold wherever the files are and whatever is chosen.
//! Nothing else makes one, least of all a map somebody vouched for.

use std::{collections::BTreeMap, path::Path};

use anyhow::{Context, ensure};
use librqbit_core::{hash_id::Id20, lengths::ValidPieceIndex};
use parking_lot::Mutex;
use serde::Serializer;
use sha1w::{ISha1, Sha1};

use super::{ManagedTorrentShared, TorrentMetadata, check_progress::files_in};
use crate::{file_ops::{FileOps, HashBuffer}, storage::TorrentStorage};

/// By piece and file: the SHA-1 of the bytes the file has in the piece.
pub(crate) type PartSums = BTreeMap<u32, BTreeMap<usize, Id20>>;

/// Saves each sum in hex, which is what an `Id20` is read from in JSON (it writes itself as bytes).
pub(crate) fn as_text<S: Serializer>(sums: &PartSums, to: S) -> Result<S::Ok, S::Error> {
    to.collect_map(sums.iter().map(|(piece, parts)| {
        let parts: BTreeMap<usize, String> =
            parts.iter().map(|(index, sum)| (*index, sum.as_string())).collect();
        (piece, parts)
    }))
}

/// Reads the piece. Whole: the sums of its parts, by file. None: it does not match its hash. An
/// error: it could not be read.
pub(crate) fn of_piece(
    meta: &TorrentMetadata,
    files: &dyn TorrentStorage,
    piece: ValidPieceIndex,
) -> anyhow::Result<Option<BTreeMap<usize, Id20>>> {
    let reads = Reads { files, parts: Mutex::default() };
    if !FileOps::new(&meta.info, &reads, &meta.file_infos).check_piece(piece)? {
        return Ok(None);
    }
    let mut out = BTreeMap::new();
    for (index, part) in reads.parts.into_inner() {
        let (from, to) = bounds(meta, piece, index).context("bug: a file that is not in the piece")?;
        ensure!(part.from == from && part.next == to, "bug: a part was not read in one go");
        out.insert(index, Id20::new(part.sum.finish()));
    }
    Ok(Some(out))
}

/// Whether the file's part of the piece is the one `sum` was made of. An error: it cannot be read.
pub(crate) fn matches(
    meta: &TorrentMetadata,
    files: &dyn TorrentStorage,
    piece: ValidPieceIndex,
    index: usize,
    sum: &Id20,
) -> anyhow::Result<bool> {
    let (mut at, to) = bounds(meta, piece, index).context("the file is not in the piece")?;
    let mut hash = Sha1::new();
    let mut buf = HashBuffer::take();
    while at < to {
        let n = usize::try_from((to - at).min(buf.len() as u64))?;
        files.pread_exact_aside(index, at, &mut buf[..n])?;
        hash.update(&buf[..n]);
        at += n as u64;
    }
    Ok(hash.finish() == sum.0)
}

/// Where the file's part of the piece is in the file.
fn bounds(meta: &TorrentMetadata, piece: ValidPieceIndex, index: usize) -> Option<(u64, u64)> {
    let start = meta.lengths().piece_offset(piece);
    let end = start + u64::from(meta.lengths().piece_length(piece));
    let (_, f) = files_in(&meta.file_infos, start, end).find(|(i, _)| *i == index)?;
    let from = start.max(f.offset_in_torrent) - f.offset_in_torrent;
    Some((from, end.min(f.offset_in_torrent + f.len) - f.offset_in_torrent))
}

struct Part {
    sum: Sha1,
    from: u64,
    next: u64,
}

/// The storage as the check of a piece reads it, each file's bytes hashed on the way.
struct Reads<'a> {
    files: &'a dyn TorrentStorage,
    parts: Mutex<BTreeMap<usize, Part>>,
}

impl TorrentStorage for Reads<'_> {
    fn pread_exact(&self, id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        self.files.pread_exact_aside(id, offset, buf)?;
        let mut parts = self.parts.lock();
        let part = parts
            .entry(id)
            .or_insert_with(|| Part { sum: Sha1::new(), from: offset, next: offset });
        ensure!(part.next == offset, "bug: a piece was not read in its order");
        part.sum.update(buf);
        part.next += buf.len() as u64;
        Ok(())
    }

    fn init(&mut self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<()> {
        anyhow::bail!("not a storage of its own")
    }
    fn pwrite_all(&self, _: usize, _: u64, _: &[u8]) -> anyhow::Result<()> {
        anyhow::bail!("a check never writes")
    }
    fn remove_file(&self, _: usize, _: &Path) -> anyhow::Result<()> {
        anyhow::bail!("a check never removes")
    }
    fn remove_directory_if_empty(&self, _: &Path) -> anyhow::Result<()> {
        anyhow::bail!("a check never removes")
    }
    fn ensure_file_length(&self, _: usize, _: u64) -> anyhow::Result<()> {
        anyhow::bail!("a check never resizes")
    }
    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        anyhow::bail!("not a storage of its own")
    }
}
