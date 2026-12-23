//! BoltTorrent (issue #37): the blocks of one live torrent going to peers through the read cache
//! ([`crate::read_cache`]), and everything that makes the cache forget them.
//!
//! The order the reads keep (each step protects the one before it):
//!
//! 1. the piece's [`Generation`] is taken;
//! 2. the piece is ours (`have`), and it needs no hash before its first upload, or gets it now
//!    (`upload_gate`);
//! 3. the bytes come from an entry of that very generation, or from the disk;
//! 4. what was read is kept only if the generation is still the same, so whoever changes the
//!    bytes, takes `have` back or withdraws the trust in them does that first and moves the
//!    generation on after it;
//! 5. `have` is asked again before the bytes go out.

use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU32, Ordering},
    },
    time::Instant,
};

use anyhow::Context;
use librqbit_core::lengths::{ChunkInfo, ValidPieceIndex};
use tracing::debug;

use super::{PeerHandler, TorrentStateLive};
use crate::read_cache::{Found, Generation, Place, ReadAhead, ReadCache, Reservation, Stamps};

/// This run's place in the session's cache. Everything it kept goes when it is dropped.
pub(super) struct CachedReads {
    pub(super) cache: Arc<ReadCache>,
    owner: u64,
    /// Moves on when all of the torrent's bytes may be others.
    torrent: AtomicU32,
    /// The same for each piece. Made at the first change: a torrent that only seeds has none.
    pieces: OnceLock<Box<[AtomicU32]>>,
    total_pieces: u32,
}

impl CachedReads {
    pub(super) fn new(cache: Arc<ReadCache>, total_pieces: u32) -> Self {
        Self {
            owner: cache.new_id(),
            cache,
            torrent: Default::default(),
            pieces: Default::default(),
            total_pieces,
        }
    }

    pub(super) fn read_ahead(&self) -> parking_lot::Mutex<ReadAhead> {
        parking_lot::Mutex::new(ReadAhead::new(self.cache.new_id()))
    }

    fn move_on(&self, piece: ValidPieceIndex) {
        let pieces = self
            .pieces
            .get_or_init(|| (0..self.total_pieces).map(|_| AtomicU32::new(0)).collect());
        if let Some(generation) = pieces.get(piece.get_usize()) {
            generation.fetch_add(1, Ordering::AcqRel);
        }
    }

    fn place(&self, piece: ValidPieceIndex, offset: u32) -> Place {
        Place {
            owner: self.owner,
            piece: piece.get(),
            offset,
        }
    }
}

impl Drop for CachedReads {
    fn drop(&mut self) {
        self.cache.forget_owner(self.owner);
    }
}

impl TorrentStateLive {
    pub(crate) fn read_generation(&self, piece: ValidPieceIndex) -> Generation {
        let c = &self.cached;
        Generation {
            torrent: c.torrent.load(Ordering::Acquire),
            piece: c
                .pieces
                .get()
                .and_then(|p| p.get(piece.get_usize()))
                .map_or(0, |g| g.load(Ordering::Acquire)),
            files: self.files.files_changed(),
        }
    }

    /// The read cache forgets everything of this torrent, and no read running now is kept or
    /// sent from it. Called whenever its files may hold other bytes than before, or the trust in
    /// them is withdrawn: after that, not before.
    pub(crate) fn forget_cached_reads(&self) {
        self.cached.torrent.fetch_add(1, Ordering::AcqRel);
        self.cached.cache.forget_owner(self.cached.owner);
    }

    /// The same for one piece: its `have` was taken back.
    pub(crate) fn forget_cached_piece(&self, piece: ValidPieceIndex) {
        self.cached.move_on(piece);
        self.cached.cache.forget_piece(self.cached.owner, piece.get());
    }

    /// The same for every piece a file of the torrent (by its index) lies in.
    pub(crate) fn forget_cached_file(&self, file: usize) {
        let Some(info) = self.metadata.file_infos.get(file) else {
            return;
        };
        for piece in info.piece_range.clone() {
            if let Some(piece) = self.lengths.validate_piece_index(piece) {
                self.forget_cached_piece(piece);
            }
        }
    }

    /// A block is about to be written into `piece` (from a peer or a web seed). Only the
    /// generation moves: the piece is not ours, so nothing of it is served, and the write path
    /// takes no lock of the cache.
    pub(super) fn on_piece_write(&self, piece: ValidPieceIndex) {
        self.cached.move_on(piece);
    }

    /// The files under these bytes as the storage sees them now. Nothing while the torrent
    /// still writes into them itself.
    fn stamps(&self, piece: ValidPieceIndex, offset: u32, len: u32) -> Stamps {
        if !self.is_finished() {
            return [].into();
        }
        self.file_ops().stamps(piece, offset, len).into()
    }

    /// Room in the cache for a piece that is about to be read whole and hashed before its first
    /// upload, for the request `chunk`: all of it when the budget is not too small for that,
    /// else what follows the block. `generation` was taken before the gate was asked. None: only
    /// the block is kept, for the peer itself.
    pub(super) fn room_for_verified(
        &self,
        chunk: &ChunkInfo,
        generation: Generation,
    ) -> Option<(Reservation<'_>, Stamps)> {
        let cached = &self.cached;
        if !cached.cache.enabled() {
            return None;
        }
        let piece = chunk.piece_index;
        let piece_len = self.lengths.piece_length(piece);
        let rest = (piece_len - chunk.offset).min(cached.cache.max_window());
        let room = cached
            .cache
            .room_for(cached.place(piece, 0), generation, piece_len)
            .or_else(|| {
                cached
                    .cache
                    .room_for(cached.place(piece, chunk.offset), generation, rest)
            })?;
        let stamps = self.stamps(piece, room.offset(), room.len());
        Some((room, stamps))
    }

    /// Keeps what was read into the room of [`Self::room_for_verified`], unless the bytes may
    /// have changed since. The piece was hashed by the reader, and matched.
    pub(super) fn keep_verified(
        &self,
        (room, stamps): (Reservation<'_>, Stamps),
        chunk: &ChunkInfo,
        data: Vec<u8>,
    ) {
        if self.read_generation(chunk.piece_index) == room.generation() {
            let read = self.lengths.piece_length(chunk.piece_index);
            room.keep(data, stamps, chunk.offset, chunk.size, Some(read));
        }
    }
}

impl PeerHandler {
    /// A block from memory, if the cache holds it: asks neither the disk nor for a place among
    /// those that read it.
    pub(super) fn read_from_cache(&self, chunk: &ChunkInfo, buf: &mut [u8]) -> anyhow::Result<bool> {
        let state = &self.state;
        let cached = &state.cached;
        if !cached.cache.enabled() {
            return Ok(false);
        }
        let piece = chunk.piece_index;
        let buf = buf
            .get_mut(..chunk.size as usize)
            .context("read_chunk_cached(): not enough capacity in the provided buffer")?;
        let generation = state.read_generation(piece);
        self.ensure_upload_ready(chunk)?;
        if state.shared.upload_gate.needs_check(piece.get())
            || !cached
                .cache
                .lookup(cached.place(piece, chunk.offset), generation, buf)
        {
            return Ok(false);
        }
        self.block_read(chunk);
        self.ensure_upload_ready(chunk)?;
        Ok(true)
    }

    /// A request the cache did not hold when its turn came, with a place among those that read
    /// the disk. Reads as much of the piece as the mode and the peer's requests call for
    /// ([`crate::read_cache::ReadAhead`]), and keeps it for the requests that follow.
    /// `generation` was taken before the piece passed the gate.
    pub(super) fn read_through_cache(
        &self,
        chunk: &ChunkInfo,
        generation: Generation,
        buf: &mut [u8],
    ) -> anyhow::Result<()> {
        let state = &self.state;
        let cached = &state.cached;
        let cache = &*cached.cache;
        let piece = chunk.piece_index;
        let place = cached.place(piece, chunk.offset);
        let buf = buf
            .get_mut(..chunk.size as usize)
            .context("read_chunk(): not enough capacity in the provided buffer")?;
        let (reader, want) = {
            let ra = self.read_ahead.lock();
            let want = ra.plan(
                cache.mode(),
                (piece.get(), chunk.offset, chunk.size),
                state.lengths.piece_length(piece),
                cache.max_window(),
                Instant::now(),
            );
            (ra.reader, want)
        };
        loop {
            match cache.find(reader, place, generation, want, buf) {
                Found::Bytes(None) => {
                    self.block_read(chunk);
                    break;
                }
                // Read a while ago: another program may have written into the files since.
                Found::Bytes(Some(stamps)) => {
                    let same = state.file_ops().stamps_stand(&stamps);
                    cache.confirm(place, chunk.size, same);
                    if same {
                        self.block_read(chunk);
                        break;
                    }
                    debug!(?chunk, "a file was changed by another program: read again");
                }
                Found::Alone => {
                    self.read_alone(chunk, buf)?;
                    break;
                }
                Found::Read(room) => {
                    let stamps = state.stamps(piece, chunk.offset, room.len());
                    let mut data = vec![0u8; room.len() as usize];
                    let read = state.file_ops().read_range(piece, chunk.offset, &mut data);
                    if let Err(e) = read {
                        drop(room);
                        if data.len() == buf.len() {
                            return Err(e);
                        }
                        // The part after the block may be what failed: the block alone is
                        // tried, as without a cache, and nothing is kept.
                        debug!(?chunk, "the longer read failed, reading the block alone: {e:#}");
                        self.read_ahead.lock().read_failed();
                        self.read_alone(chunk, buf)?;
                    } else if state.read_generation(piece) != generation {
                        // Something changed the bytes meanwhile (or took them back): these may
                        // be a mix of old and new.
                        drop(room);
                        self.read_alone(chunk, buf)?;
                    } else {
                        buf.copy_from_slice(&data[..buf.len()]);
                        self.block_read(chunk);
                        self.range_read(chunk, room.len());
                        room.keep(data, stamps, chunk.offset, chunk.size, None);
                    }
                    break;
                }
            }
        }
        self.ensure_upload_ready(chunk)
    }

    /// The request alone, from the disk, as without a cache.
    fn read_alone(&self, chunk: &ChunkInfo, buf: &mut [u8]) -> anyhow::Result<()> {
        self.state.file_ops().read_chunk(self.addr, chunk, buf)?;
        self.state.cached.cache.note_alone(chunk.size, chunk.size);
        self.block_read(chunk);
        self.range_read(chunk, chunk.size);
        Ok(())
    }

    /// `chunk` is being answered.
    pub(super) fn block_read(&self, chunk: &ChunkInfo) {
        let piece_len = self.state.lengths.piece_length(chunk.piece_index);
        self.read_ahead.lock().observe(
            chunk.piece_index.get(),
            chunk.offset,
            chunk.size,
            piece_len,
        );
    }

    fn range_read(&self, chunk: &ChunkInfo, read: u32) {
        let piece_len = self.state.lengths.piece_length(chunk.piece_index);
        self.read_ahead.lock().read_done(
            (chunk.piece_index.get(), chunk.offset, chunk.size),
            read,
            piece_len,
            Instant::now(),
        );
    }

    /// The peer asked for `chunk`, and it waits for its turn: known to the reads before it.
    pub(super) fn block_asked(&self, chunk: &ChunkInfo) {
        let cache = &self.state.cached.cache;
        let mut ra = self.read_ahead.lock();
        if !cache.enabled() {
            ra.forget_asked();
        } else if ra.asked(chunk.piece_index.get(), chunk.offset, Instant::now()) {
            let reader = ra.reader;
            drop(ra);
            cache.reader_asks(reader);
        }
    }

    /// It was cancelled or dropped.
    pub(super) fn block_not_wanted(&self, chunk: &ChunkInfo) {
        self.read_ahead
            .lock()
            .gone(chunk.piece_index.get(), chunk.offset);
    }
}
