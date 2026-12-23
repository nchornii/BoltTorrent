//! BoltTorrent (issues #21 and #29): pieces taken on trust are hashed before anything of them
//! leaves us.
//!
//! A saved bitfield can be taken as it is, without reading the files at the start (the option
//! "Trust saved check data, verify pieces when they are first uploaded", or a torrent marked
//! complete by hand). Its pieces are then *claimed*, not checked: the gate remembers them for
//! this run of the torrent. The first time a peer (or a local stream) wants a block of such a
//! piece, the whole piece is read and hashed with the checker every other check uses, and the
//! block handed out is the one read for that hash. A piece that matches is served as usual from
//! then on. One that does not, or cannot be read, is never sent: it loses its `have` bit, and the
//! torrent reports it ([`UploadCheckFailure`]) so that the program checks all of it again.
//!
//! Several first requests of one piece wait for the one hash, those of peers without a place in the
//! disk's queue ([`UploadGate::turn`]); no lock of the torrent is held while the piece is read. The
//! gate belongs to the torrent's shared part; every check arms it anew ([`UploadGate::arm`]).
//!
//! A hash holds for the bytes it read, so trust is withdrawn ([`UploadGate::withdraw`]) whenever
//! the files may hold other bytes: a pause (the user may copy files in meanwhile), an error, and
//! every change the storage counts ([`TorrentStorage::files_changed`]: a rename, a move or copy
//! to another folder, a change of size, a removal). Every piece taken on trust in this run is then
//! hashed again before its next upload. A piece downloaded and hashed since is an ordinary one.
//! What no event tells of (another program writing into a file) is found by the next check.

use std::{
    collections::HashSet,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use anyhow::{Context, ensure};
use librqbit_core::lengths::{ChunkInfo, ValidPieceIndex};
use parking_lot::{Condvar, Mutex};
use tokio::sync::Notify;

use crate::{
    file_ops::FileOps,
    storage::TorrentStorage,
    torrent_state::{ManagedTorrentShared, TorrentMetadata},
    type_aliases::BF,
};

/// A piece taken on trust that failed its hash or could not be read before it was uploaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadCheckFailure {
    pub piece: u32,
    /// The files the piece lies in, by their names in the torrent. A hash mismatch of a piece
    /// that several files share does not say which of them is damaged.
    pub files: Vec<String>,
    /// The read that failed (the file and where), or None for a hash mismatch.
    pub unreadable: Option<String>,
}

impl std::fmt::Display for UploadCheckFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.unreadable {
            Some(error) => write!(f, "piece {} could not be read before upload: {error}", self.piece),
            None => write!(
                f,
                "piece {} does not match its hash ({})",
                self.piece,
                self.files.join(", ")
            ),
        }
    }
}

/// The piece was read whole and its hash does not match.
#[derive(Debug)]
pub(crate) struct HashMismatch(pub u32);

impl std::fmt::Display for HashMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "piece {} hash mismatch", self.0)
    }
}

impl std::error::Error for HashMismatch {}

#[derive(Default)]
struct GateState {
    /// The pieces taken on trust in this run, less those downloaded and hashed since: what a
    /// withdrawal makes unverified again. None: nothing was taken on trust.
    trusted: Option<BF>,
    /// The pieces taken on trust in this run and not hashed yet. None: nothing to verify.
    unverified: Option<BF>,
    /// The storage's `files_changed` when the gate last looked.
    files_seen: u64,
    /// Pieces being hashed now; the others who want them wait.
    busy: HashSet<u32>,
    /// Pieces whose [`Turn`] somebody has: it hashes the piece or waits for a place to do it.
    turns: HashSet<u32>,
    /// Pieces that failed: refused until the next check arms the gate again.
    refused: HashSet<u32>,
    /// Changes with every `arm`: a hash begun before it counts for nothing after it.
    generation: u64,
}

/// See the module's documentation.
#[derive(Default)]
pub(crate) struct UploadGate {
    state: Mutex<GateState>,
    settled: Condvar,
    /// The same news for those who wait for a turn, and that a turn is over.
    turn_over: Notify,
    /// How many pieces are still unverified: read without the lock on every upload.
    remaining: AtomicU32,
    /// Something was taken on trust in this run: changes of the files matter.
    watching: AtomicBool,
    failures: Mutex<Vec<UploadCheckFailure>>,
}

/// What a reader of a piece has to do.
pub(crate) enum Claim {
    /// The piece was hashed in this run, or never needed it.
    Ready,
    /// This reader hashes it, and then calls [`UploadGate::settle`].
    Verify(Ticket),
    /// It failed: nothing of it is sent.
    Refused,
}

#[must_use]
pub(crate) struct Ticket {
    piece: u32,
    generation: u64,
}

/// See [`UploadGate::turn`]. Over when it is dropped.
pub(crate) struct Turn {
    gate: Arc<UploadGate>,
    piece: u32,
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.gate.state.lock().turns.remove(&self.piece);
        self.gate.turn_over.notify_waiters();
    }
}

impl UploadGate {
    /// A check ended: `unverified` are the pieces it took on trust, or None when it read them
    /// all; `files_changed` is the storage's count of changes now. Whatever was being hashed for
    /// the run before counts for nothing.
    pub(crate) fn arm(&self, unverified: Option<BF>, files_changed: u64) {
        let unverified = unverified.filter(|bits| bits.any());
        let mut state = self.state.lock();
        state.trusted = unverified.clone();
        state.files_seen = files_changed;
        state.refused.clear();
        self.watching
            .store(state.trusted.is_some(), Ordering::Release);
        self.restart(&mut state, unverified);
        drop(state);
        self.tell_all();
    }

    /// A new run of hashes: one still running for the old run settles as stale and leaves
    /// these alone.
    fn restart(&self, state: &mut GateState, unverified: Option<BF>) {
        let count = unverified.as_ref().map_or(0, |bits| bits.count_ones());
        state.generation += 1;
        state.unverified = unverified;
        state.busy.clear();
        self.remaining
            .store(u32::try_from(count).unwrap_or(u32::MAX), Ordering::Release);
    }

    /// The files may hold other bytes than the ones hashed (see the module's documentation):
    /// every piece taken on trust in this run is hashed again before its next upload, and a hash
    /// under way counts for nothing. A piece that failed stays refused.
    pub(crate) fn withdraw(&self) {
        if !self.watching.load(Ordering::Acquire) {
            return;
        }
        let mut state = self.state.lock();
        let trusted = state.trusted.clone();
        self.restart(&mut state, trusted);
        drop(state);
        self.tell_all();
    }

    /// Before and after an upload reads a piece: `files_changed` is the storage's count of
    /// changes of its files now. When it moved since the gate last looked, trust is withdrawn
    /// and false returned: a block read meanwhile may not be sent.
    pub(crate) fn files_unchanged(&self, files_changed: u64) -> bool {
        if !self.watching.load(Ordering::Acquire) {
            return true;
        }
        let mut state = self.state.lock();
        if state.files_seen == files_changed {
            return true;
        }
        state.files_seen = files_changed;
        let trusted = state.trusted.clone();
        self.restart(&mut state, trusted);
        drop(state);
        self.tell_all();
        false
    }

    /// Something was taken on trust in this run.
    pub(crate) fn watching(&self) -> bool {
        self.watching.load(Ordering::Acquire)
    }

    /// How many pieces taken on trust are still waiting for their first upload.
    pub(crate) fn remaining(&self) -> u32 {
        self.remaining.load(Ordering::Acquire)
    }

    /// Whether `piece` is one taken on trust and not hashed yet. Cheap when none is.
    #[cfg(test)]
    pub(crate) fn is_unverified(&self, piece: u32) -> bool {
        if self.remaining() == 0 {
            return false;
        }
        let state = self.state.lock();
        Self::unverified_in(&state, piece)
    }

    /// Whether nothing of `piece` may go out before [`Self::claim`] lets it: it was taken on trust
    /// and not hashed yet, or it failed (issue #37 asks before it serves from memory). Cheap when
    /// none waits; never blocks.
    pub(crate) fn needs_check(&self, piece: u32) -> bool {
        if self.remaining() == 0 {
            return false;
        }
        let state = self.state.lock();
        state.refused.contains(&piece) || Self::unverified_in(&state, piece)
    }

    fn unverified_in(state: &GateState, piece: u32) -> bool {
        state
            .unverified
            .as_ref()
            .and_then(|bits| bits.get(piece as usize).map(|b| *b))
            .unwrap_or(false)
    }

    /// Whose turn it is to hash `piece`, among the peers that want something of it (issue #66): the
    /// others wait here, before they ask for a place in the disk's queue, until it is hashed or the one
    /// whose turn it was is gone. None: there is nothing to hash, it was done or it failed.
    pub(crate) async fn turn(self: &Arc<Self>, piece: u32) -> Option<Turn> {
        loop {
            let over = self.turn_over.notified();
            tokio::pin!(over);
            // From here on no news are missed.
            over.as_mut().enable();
            {
                let mut state = self.state.lock();
                if state.refused.contains(&piece) || !Self::unverified_in(&state, piece) {
                    return None;
                }
                if !state.busy.contains(&piece) && state.turns.insert(piece) {
                    return Some(Turn { gate: self.clone(), piece });
                }
            }
            over.await;
        }
    }

    fn tell_all(&self) {
        self.settled.notify_all();
        self.turn_over.notify_waiters();
    }

    /// Asks to read `piece`. Blocks while another reader hashes it.
    pub(crate) fn claim(&self, piece: u32) -> Claim {
        if self.remaining() == 0 {
            return Claim::Ready;
        }
        let mut state = self.state.lock();
        loop {
            if state.refused.contains(&piece) {
                return Claim::Refused;
            }
            if !Self::unverified_in(&state, piece) {
                return Claim::Ready;
            }
            if state.busy.insert(piece) {
                return Claim::Verify(Ticket {
                    piece,
                    generation: state.generation,
                });
            }
            self.settled.wait(&mut state);
        }
    }

    /// The hash of a claimed piece is done. Returns false when the gate was armed again in the
    /// meantime (a new check): the result belongs to a run that is over.
    pub(crate) fn settle(&self, ticket: Ticket, matched: bool) -> bool {
        let mut state = self.state.lock();
        let current = state.generation == ticket.generation;
        if current {
            state.busy.remove(&ticket.piece);
            if matched {
                self.clear(&mut state, ticket.piece);
            } else {
                // It stays counted, so that `claim` never takes the quick way past it.
                state.refused.insert(ticket.piece);
            }
        }
        drop(state);
        self.tell_all();
        current
    }

    /// The piece is no longer one taken on trust: it was downloaded and checked again.
    pub(crate) fn forget(&self, piece: u32) {
        if !self.watching.load(Ordering::Acquire) {
            return;
        }
        let mut state = self.state.lock();
        self.clear(&mut state, piece);
        state.refused.remove(&piece);
        if let Some(bits) = state.trusted.as_mut()
            && let Some(mut bit) = bits.get_mut(piece as usize)
        {
            *bit = false;
        }
    }

    fn clear(&self, state: &mut GateState, piece: u32) {
        if let Some(bits) = state.unverified.as_mut()
            && bits.get(piece as usize).is_some_and(|b| *b)
        {
            bits.set(piece as usize, false);
            self.remaining.fetch_sub(1, Ordering::AcqRel);
        }
    }

    pub(crate) fn report(&self, failure: UploadCheckFailure) {
        let mut failures = self.failures.lock();
        // A torrent with one bad file can fail many pieces before it is checked again: the
        // first ones say enough.
        if failures.len() < 64 {
            failures.push(failure);
        }
    }

    pub(crate) fn take_failures(&self) -> Vec<UploadCheckFailure> {
        std::mem::take(&mut *self.failures.lock())
    }
}

/// Hashes `piece` with the checker of every other check and, when `block` is given, returns the
/// bytes of that block exactly as the hash read them: a second read after a good hash could
/// bring different bytes. Padding is the zeros the checker itself supplies. Nothing is returned
/// on a mismatch or a failed read.
pub(crate) fn verified_block(
    meta: &TorrentMetadata,
    files: &dyn TorrentStorage,
    piece: ValidPieceIndex,
    block: Option<&ChunkInfo>,
) -> anyhow::Result<Option<Vec<u8>>> {
    let lengths = meta.lengths();
    ensure!(
        lengths.validate_piece_index(piece.get()).is_some(),
        "invalid piece {piece}"
    );
    if let Some(chunk) = block {
        ensure!(
            chunk.piece_index == piece
                && lengths.chunk_info_from_received_data(piece, chunk.offset, chunk.size)
                    == Some(*chunk),
            "invalid upload request"
        );
    }
    verified_range(meta, files, piece, block.map(|c| (c.offset, c.size)))
        .map(|bytes| block.map(|_| bytes))
}

/// [`verified_block`] for any part of the piece (from an offset in it, how many bytes): the read
/// cache keeps more of the piece than the block asked for (issue #37). None: an empty answer.
pub(crate) fn verified_range(
    meta: &TorrentMetadata,
    files: &dyn TorrentStorage,
    piece: ValidPieceIndex,
    range: Option<(u32, u32)>,
) -> anyhow::Result<Vec<u8>> {
    let lengths = meta.lengths();
    let (offset, len) = range.unwrap_or_default();
    ensure!(
        lengths.validate_piece_index(piece.get()).is_some()
            && u64::from(offset) + u64::from(len) <= u64::from(lengths.piece_length(piece)),
        "invalid part of piece {piece}"
    );
    ensure!(
        !cfg!(feature = "_disable_disk_write_net_benchmark"),
        "hash check disabled"
    );
    let capture = Capture {
        files,
        meta,
        start: lengths.piece_offset(piece) + u64::from(offset),
        block: Mutex::new(vec![0; len as usize]),
    };
    let ops = FileOps::new(&meta.info, &capture, &meta.file_infos);
    if !ops.check_piece(piece)? {
        return Err(HashMismatch(piece.get()).into());
    }
    Ok(capture.block.into_inner())
}

/// The storage as `verified_block` reads it: every read also lands in the block when it covers
/// some of it, and a failed read names its file and offset.
struct Capture<'a> {
    files: &'a dyn TorrentStorage,
    meta: &'a TorrentMetadata,
    start: u64,
    block: Mutex<Vec<u8>>,
}

impl TorrentStorage for Capture<'_> {
    fn pread_exact(&self, id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        let file = self.meta.file_infos.get(id).context("invalid file index")?;
        self.files.pread_exact(id, offset, buf).with_context(|| {
            format!(
                "reading {} bytes of {:?} at {offset}",
                buf.len(),
                file.relative_filename
            )
        })?;
        let mut block = self.block.lock();
        if block.is_empty() {
            return Ok(());
        }
        let pos = file.offset_in_torrent + offset;
        let first = pos.max(self.start);
        let end = (pos + buf.len() as u64).min(self.start + block.len() as u64);
        if first < end {
            let src = usize::try_from(first - pos)?;
            let dst = usize::try_from(first - self.start)?;
            let n = usize::try_from(end - first)?;
            block[dst..dst + n].copy_from_slice(&buf[src..src + n]);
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

/// The names of the files `piece` lies in (padding left out).
pub(crate) fn files_of_piece(meta: &TorrentMetadata, piece: ValidPieceIndex) -> Vec<String> {
    meta.file_infos
        .iter()
        .filter(|f| !f.attrs.padding && f.len > 0 && f.piece_range.contains(&piece.get()))
        .map(|f| f.relative_filename.to_string_lossy().into_owned())
        .collect()
}

/// Whether a saved bitfield can be taken on trust for this run: the right length, no bits past
/// the last piece, and every file that holds a claimed piece on disk with exactly its length. One
/// that is not among the `chosen` ones is there only for the pieces it shares with them, and may
/// be as short as those let it (issue #54). Asks the storage for lengths only; nothing is created,
/// opened for writing or resized. The error says what does not fit.
pub(crate) fn trustworthy_bitfield(
    meta: &TorrentMetadata,
    files: &dyn TorrentStorage,
    have: &[u8],
    chosen: Option<&[usize]>,
) -> anyhow::Result<()> {
    let lengths = meta.lengths();
    ensure!(
        have.len() == lengths.piece_bitfield_bytes(),
        "the saved bitfield has {} bytes, not {}",
        have.len(),
        lengths.piece_bitfield_bytes()
    );
    let bits = BF::from_boxed_slice(have.to_vec().into_boxed_slice());
    let total = lengths.total_pieces() as usize;
    ensure!(
        bits[total..].not_any(),
        "the saved bitfield claims pieces past the last one"
    );
    for (index, file) in meta.file_infos.iter().enumerate() {
        if file.attrs.padding || file.len == 0 {
            continue;
        }
        let mut range = file.piece_range_usize().rev();
        let Some(last) = range.find(|p| bits.get(*p).is_some_and(|b| *b)) else {
            continue;
        };
        let needed = if chosen.is_none_or(|c| c.contains(&index)) {
            file.len
        } else {
            let end = (last + 1) as u64
                * u64::from(lengths.default_piece_length());
            end.min(file.offset_in_torrent + file.len) - file.offset_in_torrent
        };
        let name = &file.relative_filename;
        match files.length_on_disk(index)? {
            Some(len) if (needed..=file.len).contains(&len) => {}
            Some(len) => anyhow::bail!("{name:?} has {len} bytes, not {}", file.len),
            None => anyhow::bail!("{name:?} is missing"),
        }
    }
    Ok(())
}
