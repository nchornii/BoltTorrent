//! BoltTorrent (issue #66): a peer wants a block of a piece that is to be read and hashed before anything
//! of it goes out (`torrent_state::upload_gate`). That takes long, a second and more on a hard disk, and
//! it is done so that others notice little of it: one peer at a time reads the piece, in one of the
//! places left to such reads (`spawn_utils`), on a thread of its own. The connection's task goes on
//! meanwhile, and what the peer sends is taken and written.

use anyhow::Context;
use librqbit_core::lengths::ChunkInfo;

use super::PeerHandler;
use crate::spawn_utils::DiskJob;

impl PeerHandler {
    /// `PeerConnectionHandler::read_chunk_hashed`.
    pub(super) async fn hash_before_read(
        &self,
        chunk: &ChunkInfo,
        buf: &mut [u8],
        job: DiskJob,
    ) -> anyhow::Result<Option<DiskJob>> {
        let gate = &self.state.shared.upload_gate;
        let piece = chunk.piece_index;
        // A file renamed, moved, resized or removed since the last look: hashed again.
        gate.files_unchanged(self.state.files.files_changed());
        if !gate.needs_check(piece.get()) {
            return Ok(Some(job));
        }
        let Some(turn) = gate.turn(piece.get()).await else {
            // Another peer's request had it hashed meanwhile, and the read cache may have kept it.
            let cached = self.read_from_cache(chunk, buf)?;
            return Ok((!cached).then_some(job));
        };
        let place = job.hash_place().await;
        self.ensure_upload_ready(chunk)?;
        let (state, wanted) = (self.state.clone(), *chunk);
        let hash = move || {
            // Held to the end of the read, also when the peer leaves before it.
            let _held = (place, turn);
            let mut block = vec![0; wanted.size as usize];
            let verified = state.verify_before_upload(piece, Some((&wanted, &mut block)))?;
            Ok::<_, anyhow::Error>(verified.then_some(block))
        };
        let block = tokio::task::spawn_blocking(hash)
            .await
            .context("the hash before an upload was cut off")??;
        let Some(block) = block else {
            // A stream had it hashed first.
            return Ok(Some(self.state.shared.spawner.job(u64::from(chunk.size))));
        };
        buf.get_mut(..block.len())
            .context("not enough capacity in the provided buffer")?
            .copy_from_slice(&block);
        self.block_read(chunk);
        Ok(None)
    }
}
