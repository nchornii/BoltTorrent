//! BoltTorrent (issue #54): a border piece comes again (`chunk_tracker/borders.rs`). Its part in
//! the chosen files is known to be whole, or may be for all anybody knows, and a peer can send anything: until the hash of the piece
//! has said that what came is right, not a byte of theirs is written over. Only the part of the
//! files left out goes to the disk, and the piece is hashed as it lies there then.
//!
//! When it does not match although a peer sent other bytes for a chosen file, one of the two is
//! wrong, and the hash of the piece with the peer's bytes says which: they mend the file, or are
//! thrown away.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

use anyhow::Context;
use buffers::ByteBuf;
use librqbit_core::lengths::{ChunkInfo, ValidPieceIndex};
use parking_lot::Mutex;
use peer_binary_protocol::Piece;
use tracing::{info, warn};

use super::TorrentStateLive;
use crate::{
    file_ops::FileOps,
    storage::TorrentStorage,
    torrent_state::{ManagedTorrentShared, TorrentMetadata, check_progress::files_in},
    type_aliases::PeerHandle,
};

/// Bytes a peer sent for a file that has others there: by file and offset in it.
type Sent = BTreeMap<(usize, u64), Vec<u8>>;

/// By piece, what of it peers sent that differs from the files it was not written to.
#[derive(Default)]
pub(super) struct HeldBack(Mutex<HashMap<u32, Sent>>);

impl TorrentStateLive {
    /// Writes a block that came, but for its part in files that have it, or may.
    pub(super) fn write_block(
        &self,
        who_sent: PeerHandle,
        data: &Piece<ByteBuf<'_>>,
        block: &ChunkInfo,
    ) -> anyhow::Result<()> {
        let whole: Vec<usize> = match self.lock_read("kept_parts").get_chunks() {
            Ok(chunks) => chunks.kept_parts(block.piece_index),
            Err(_) => Vec::new(),
        };
        if whole.is_empty() {
            return self.file_ops().write_chunk(who_sent, data, block);
        }
        let (a, b) = data.data();
        let bytes = [a, b].concat();
        let start = self.lengths.chunk_absolute_offset(block);
        for (index, file) in files_in(&self.metadata.file_infos, start, start + bytes.len() as u64) {
            if file.attrs.padding {
                continue;
            }
            let from = start.max(file.offset_in_torrent);
            let to = (start + bytes.len() as u64).min(file.offset_in_torrent + file.len);
            let part = &bytes[usize::try_from(from - start)?..usize::try_from(to - start)?];
            let offset = from - file.offset_in_torrent;
            if !whole.contains(&index) {
                self.files
                    .pwrite_all(index, offset, part)
                    .with_context(|| format!("error writing to {:?}", file.relative_filename))?;
                continue;
            }
            let mut there = vec![0; part.len()];
            let same = self.files.pread_exact(index, offset, &mut there).is_ok() && there == part;
            let mut held = self.held_back.0.lock();
            if same {
                if let Some(sent) = held.get_mut(&block.piece_index.get()) {
                    sent.remove(&(index, offset));
                }
            } else {
                held.entry(block.piece_index.get())
                    .or_default()
                    .insert((index, offset), part.to_vec());
            }
        }
        Ok(())
    }

    /// The piece was hashed as it lies on the disk (`matches`). When it is not whole, it may be so
    /// with what was held back of it: that goes to the disk then. Whether the piece is whole.
    pub(super) fn with_held_back(
        &self,
        piece: ValidPieceIndex,
        matches: bool,
    ) -> anyhow::Result<bool> {
        let sent = self.held_back.0.lock().remove(&piece.get());
        let Some(sent) = sent.filter(|s| !matches && !s.is_empty()) else {
            return Ok(matches);
        };
        let over = Over { files: &*self.files, sent: &sent };
        let ops = FileOps::new(&self.metadata.info, &over, &self.metadata.file_infos);
        if !matches!(ops.check_piece(piece), Ok(true)) {
            warn!(
                id = self.shared.id,
                info_hash = ?self.shared.info_hash,
                "piece {piece} came damaged: nothing of it was written to the chosen files"
            );
            return Ok(false);
        }
        info!(
            id = self.shared.id,
            info_hash = ?self.shared.info_hash,
            "the files had damaged bytes in piece {piece}: mended with what came"
        );
        self.on_piece_write(piece);
        for ((index, offset), bytes) in &sent {
            self.files.pwrite_all(*index, *offset, bytes)?;
        }
        self.file_ops().check_piece(piece)
    }
}

/// The storage with what peers sent in the place of what is there.
struct Over<'a> {
    files: &'a dyn TorrentStorage,
    sent: &'a Sent,
}

impl TorrentStorage for Over<'_> {
    fn pread_exact(&self, id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        self.files.pread_exact(id, offset, buf)?;
        let end = offset + buf.len() as u64;
        for ((_, at), bytes) in self.sent.range((id, 0)..(id, end)) {
            let (from, to) = ((*at).max(offset), (at + bytes.len() as u64).min(end));
            if from < to {
                let part = usize::try_from(from - at)?..usize::try_from(to - at)?;
                let place = usize::try_from(from - offset)?..usize::try_from(to - offset)?;
                buf[place].copy_from_slice(&bytes[part]);
            }
        }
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
