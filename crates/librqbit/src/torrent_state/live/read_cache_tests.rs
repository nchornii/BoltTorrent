//! Issue #37.1: blocks for peers through the read cache, on files of our own, counting what
//! reaches the storage. The requests take the same two calls as the peer writer
//! (`read_chunk_cached`, then `read_chunk` on a miss), without a socket.
#![allow(clippy::cast_possible_truncation)]

use std::{
    net::SocketAddr,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use librqbit_core::{
    constants::CHUNK_SIZE,
    hash_id::Id20,
    lengths::{ChunkInfo, ValidPieceIndex},
};
use parking_lot::Mutex;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::{PeerConnectionHandler, PeerFlowControl, PeerHandler, PieceTracker, TorrentStateLive};
use crate::peer_connection::WriterRequest;
use crate::{
    AddTorrentOptions, ManagedTorrentShared, Session, SessionOptions, TorrentFormat,
    TorrentMetadata,
    file_ops::FileOps,
    read_cache::{ReadCache, ReadCacheConfig, ReadCacheStats, ReadMode},
    storage::{
        BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage,
        filesystem::FilesystemStorageFactory, readonly::ReadOnlyStorage,
    },
    stream_connect::ConnectionKind,
};

const PIECE: u32 = 256 * 1024;
const B: u32 = CHUNK_SIZE;

/// What reached the storage, and what to do there.
#[derive(Default)]
struct Probe {
    reads: AtomicUsize,
    bytes: AtomicU64,
    /// Reads longer than one block fail (a bad sector in the part read ahead).
    fail_long: AtomicBool,
    /// Called once at the next read, before it is done.
    hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// The storage's own count of renames, moves and the like (`files_changed`).
    changed: AtomicU64,
}

impl Probe {
    fn reset(&self) {
        self.reads.store(0, Ordering::SeqCst);
        self.bytes.store(0, Ordering::SeqCst);
    }
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
    fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::SeqCst)
    }
}

struct Counting<S> {
    inner: S,
    probe: Arc<Probe>,
}

impl<S: TorrentStorage> TorrentStorage for Counting<S> {
    fn init(&mut self, shared: &ManagedTorrentShared, meta: &TorrentMetadata) -> anyhow::Result<()> {
        self.inner.init(shared, meta)
    }
    fn pread_exact(&self, file_id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        assert!(!buf.is_empty(), "an empty read reached the storage");
        if let Some(hook) = self.probe.hook.lock().take() {
            hook();
        }
        if self.probe.fail_long.load(Ordering::SeqCst) && buf.len() > B as usize {
            anyhow::bail!("unreadable");
        }
        self.probe.reads.fetch_add(1, Ordering::SeqCst);
        self.probe
            .bytes
            .fetch_add(buf.len() as u64, Ordering::SeqCst);
        self.inner.pread_exact(file_id, offset, buf)
    }
    fn pwrite_all(&self, file_id: usize, offset: u64, buf: &[u8]) -> anyhow::Result<()> {
        self.inner.pwrite_all(file_id, offset, buf)
    }
    fn remove_file(&self, file_id: usize, filename: &Path) -> anyhow::Result<()> {
        self.inner.remove_file(file_id, filename)
    }
    fn remove_directory_if_empty(&self, path: &Path) -> anyhow::Result<()> {
        self.inner.remove_directory_if_empty(path)
    }
    fn ensure_file_length(&self, file_id: usize, length: u64) -> anyhow::Result<()> {
        self.inner.ensure_file_length(file_id, length)
    }
    fn files_changed(&self) -> u64 {
        self.probe.changed.load(Ordering::SeqCst)
    }
    fn file_stamp(&self, file_id: usize) -> Option<crate::storage::FileStamp> {
        self.inner.file_stamp(file_id)
    }
    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        Ok(Box::new(Counting {
            inner: self.inner.take()?,
            probe: self.probe.clone(),
        }))
    }
}

#[derive(Clone)]
struct CountingFactory(Arc<Probe>);

impl StorageFactory for CountingFactory {
    type Storage = Counting<<FilesystemStorageFactory as StorageFactory>::Storage>;

    fn create(
        &self,
        shared: &ManagedTorrentShared,
        meta: &TorrentMetadata,
    ) -> anyhow::Result<Self::Storage> {
        Ok(Counting {
            inner: FilesystemStorageFactory::default().create(shared, meta)?,
            probe: self.0.clone(),
        })
    }
    fn clone_box(&self) -> BoxStorageFactory {
        self.clone().boxed()
    }
}

/// The bytes of our two files, one after the other: a.bin ends 5 bytes into the second piece,
/// b.bin makes the torrent 4 pieces and 77 bytes.
fn content() -> (Vec<u8>, Vec<u8>) {
    let byte = |i: usize| (i * 7 + i / 251) as u8;
    let a: Vec<u8> = (0..PIECE as usize + 5).map(byte).collect();
    let b: Vec<u8> = (a.len()..4 * PIECE as usize + 77).map(byte).collect();
    (a, b)
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
    session: Arc<Session>,
    handle: crate::torrent_state::ManagedTorrentHandle,
    state: Arc<TorrentStateLive>,
    cache: Arc<ReadCache>,
    probe: Arc<Probe>,
    data: Vec<u8>,
    // Kept alive: the peers' writer channels.
    _rx: Vec<UnboundedReceiver<WriterRequest>>,
}

impl Fixture {
    async fn new(budget: u64, window: u32) -> Self {
        let (a, b) = content();
        Self::with(ReadMode::Ahead, budget, window, &a, &b).await
    }

    async fn with(mode: ReadMode, capacity: u64, window: u32, a: &[u8], b: &[u8]) -> Self {
        Self::with_pieces(PIECE, mode, capacity, window, a, b).await
    }

    async fn with_pieces(
        piece_length: u32,
        mode: ReadMode,
        capacity: u64,
        window: u32,
        a: &[u8],
        b: &[u8],
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("t");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("a.bin"), a).unwrap();
        std::fs::write(root.join("b.bin"), b).unwrap();
        let created = crate::create_torrent(
            &root,
            crate::CreateTorrentOptions {
                piece_length: Some(piece_length),
                format: TorrentFormat::V1,
                ..Default::default()
            },
            &crate::spawn_utils::BlockingSpawner::new(1),
        )
        .await
        .unwrap();
        let probe = Arc::new(Probe::default());
        let cache = Arc::new(ReadCache::new(ReadCacheConfig {
            mode,
            capacity,
            window,
        }));
        let session = Session::new_with_opts(
            dir.path().to_owned(),
            SessionOptions {
                dht: None,
                disable_trackers: true,
                disable_local_service_discovery: true,
                default_storage_factory: Some(CountingFactory(probe.clone()).boxed()),
                read_cache: Some(cache.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let handle = session
            .add_torrent(
                crate::AddTorrent::from_bytes(created.as_bytes().unwrap()),
                Some(AddTorrentOptions {
                    overwrite: true,
                    // The files themselves are there (no folder of the torrent's name).
                    output_folder: Some(root.to_str().unwrap().to_owned()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .into_handle()
            .unwrap();
        let state = handle
            .live_wait_initializing(Duration::from_secs(5))
            .await
            .unwrap();
        assert!(state.is_finished(), "the files are complete: {:?}", handle.stats());
        probe.reset();
        let mut data = a.to_vec();
        data.extend_from_slice(b);
        Self {
            root,
            _dir: dir,
            session,
            handle,
            state,
            cache,
            probe,
            data,
            _rx: Vec::new(),
        }
    }

    fn peer(&mut self, port: u16) -> PeerHandler {
        self.peer_at(([127, 0, 0, 1], port).into())
    }

    fn peer_at(&mut self, addr: SocketAddr) -> PeerHandler {
        let state = &self.state;
        let (tx, rx) = unbounded_channel();
        self._rx.push(rx);
        state.peers.add_if_not_seen(addr).unwrap();
        let counters = state
            .peers
            .with_peer_mut(addr, "test", |peer| {
                assert!(
                    peer.incoming_connection(Id20::default(), tx.clone(), &state.peers, ConnectionKind::Tcp)
                        .is_ok()
                );
                peer.stats.counters.clone()
            })
            .unwrap();
        PeerHandler {
            addr,
            incoming: true,
            on_bitfield_notify: Default::default(),
            flow_control: Mutex::new(PeerFlowControl::new(state.max_request_window())),
            state: state.clone(),
            tx,
            counters,
            first_message_received: AtomicBool::new(false),
            cancel_token: state.cancellation_token.child_token(),
            client_name_and_version: String::new(),
            utp: AtomicBool::new(false),
            queued_uploads: AtomicUsize::new(0),
            pex_started: AtomicBool::new(false),
            i2p_pex_started: AtomicBool::new(false),
            bep52_queued: AtomicUsize::new(0),
            pex_taken_at: Mutex::new(None),
            read_ahead: state.cached.read_ahead(),
        }
    }

    fn block(&self, piece: u32, index: usize) -> ChunkInfo {
        let lengths = &self.state.lengths;
        lengths
            .iter_chunk_infos(lengths.validate_piece_index(piece).unwrap())
            .nth(index)
            .unwrap()
    }

    fn expected(&self, chunk: &ChunkInfo) -> &[u8] {
        let start = self.state.lengths.chunk_absolute_offset(chunk) as usize;
        &self.data[start..start + chunk.size as usize]
    }

    fn stats(&self) -> ReadCacheStats {
        self.cache.stats()
    }

    fn revoke(&self, piece: ValidPieceIndex, have: bool) {
        let mut locked = self.state.lock_write("test_revoke_piece");
        let mut chunks = locked.pieces.take().unwrap().into_chunks();
        chunks
            .get_have_pieces_mut()
            .as_slice_mut()
            .set(piece.get_usize(), have);
        locked.pieces = Some(PieceTracker::new(chunks));
    }
}

/// What the peer writer does with a request whose turn came.
fn serve(peer: &PeerHandler, chunk: &ChunkInfo) -> anyhow::Result<Vec<u8>> {
    let peer = &peer;
    let mut buf = vec![0xEE; chunk.size as usize];
    if !peer.read_chunk_cached(chunk, &mut buf)? {
        peer.read_chunk(chunk, &mut buf)?;
    }
    Ok(buf)
}

fn blocks_of(f: &Fixture, piece: u32) -> Vec<ChunkInfo> {
    let lengths = &f.state.lengths;
    lengths
        .iter_chunk_infos(lengths.validate_piece_index(piece).unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn whole_pieces_in_order_take_five_reads_each_and_every_byte_matches() {
    let mut f = Fixture::new(4 << 20, 128 * 1024).await;
    let peers: Vec<PeerHandler> = (0..4).map(|i| f.peer(4000 + i)).collect();
    // Four peers take turns, each walking its own piece block by block (piece 1 crosses from
    // a.bin into b.bin, piece 4 is the short last one).
    let pieces = [0u32, 1, 2, 4];
    let lists: Vec<Vec<ChunkInfo>> = pieces.iter().map(|&p| blocks_of(&f, p)).collect();
    let longest = lists.iter().map(Vec::len).max().unwrap();
    let mut asked = 0u64;
    for i in 0..longest {
        for (peer, list) in peers.iter().zip(&lists) {
            if let Some(chunk) = list.get(i) {
                let got = serve(peer, chunk).unwrap();
                assert_eq!(got, f.expected(chunk), "{chunk:?}");
                asked += u64::from(chunk.size);
            }
        }
    }
    let s = f.stats();
    // 16, 16, 32, 64 and 128 KiB for each full piece; the last piece is a single short block.
    assert_eq!(s.misses, 3 * 5 + 1, "{s:?}");
    assert_eq!(s.hits + s.misses, 3 * 16 + 1);
    assert_eq!(s.bypassed, 0);
    assert_eq!(s.requested_bytes, asked);
    assert_eq!(s.read_bytes, asked, "nothing read twice, nothing read in vain");
    assert_eq!(f.probe.bytes(), asked);
    // One read per miss, and one more where piece 1's first read crosses into b.bin.
    assert_eq!(f.probe.reads(), 3 * 5 + 1 + 1);
    assert!(s.resident_bytes <= 4 << 20);
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn several_peers_asking_for_one_block_cost_one_read() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peers: Vec<PeerHandler> = (0..4).map(|i| f.peer(4100 + i)).collect();
    let chunk = f.block(2, 5);
    for peer in &peers {
        assert_eq!(serve(peer, &chunk).unwrap(), f.expected(&chunk));
    }
    assert_eq!(f.probe.reads(), 1);
    let s = f.stats();
    assert_eq!((s.hits, s.misses), (3, 1));
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_budget_every_request_reads_the_disk_as_before() {
    let mut f = Fixture::new(0, 128 * 1024).await;
    let peer = f.peer(4200);
    for chunk in blocks_of(&f, 0) {
        assert_eq!(serve(&peer, &chunk).unwrap(), f.expected(&chunk));
    }
    assert_eq!(f.probe.reads(), 16);
    assert_eq!(f.stats(), ReadCacheStats {
        mode: ReadMode::Ahead,
        ..Default::default()
    });
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tiny_budget_reads_block_by_block_and_one_below_a_block_keeps_nothing() {
    let mut f = Fixture::new(u64::from(B) + 100, 128 * 1024).await;
    let peer = f.peer(4300);
    let blocks = blocks_of(&f, 0);
    for chunk in &blocks[..4] {
        assert_eq!(serve(&peer, chunk).unwrap(), f.expected(chunk));
    }
    let s = f.stats();
    assert_eq!((s.misses, s.bypassed, s.wasted_bytes), (4, 0, 0), "{s:?}");
    assert_eq!(s.resident_bytes, u64::from(B));
    f.session.stop().await;

    let mut f = Fixture::new(u64::from(B) - 1, 128 * 1024).await;
    let peer = f.peer(4301);
    for chunk in &blocks[..4] {
        assert_eq!(serve(&peer, chunk).unwrap(), f.expected(chunk));
    }
    let s = f.stats();
    assert_eq!((s.misses, s.bypassed, s.resident_bytes), (0, 4, 0), "{s:?}");
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_piece_taken_back_is_not_served_from_memory() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4400);
    let blocks = blocks_of(&f, 0);
    for chunk in &blocks[..3] {
        serve(&peer, chunk).unwrap();
    }
    // The fourth block is in memory now (the third read took 32 KiB).
    let fourth = blocks[3];
    let piece = fourth.piece_index;
    f.revoke(piece, false);
    let mut buf = vec![0x55; B as usize];
    assert!((&peer).read_chunk_cached(&fourth, &mut buf).is_err());
    assert!((&peer).read_chunk(&fourth, &mut buf).is_err());
    assert!(buf.iter().all(|&b| b == 0x55), "no bytes copied on refusal");
    // Whoever takes `have` back drops the piece's entry: with `have` back (a new check found
    // it good), the block is read from the disk again.
    f.state.forget_cached_piece(piece);
    f.revoke(piece, true);
    let reads = f.probe.reads();
    assert_eq!(serve(&peer, &fourth).unwrap(), f.expected(&fourth));
    assert_eq!(f.probe.reads(), reads + 1);
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_piece_that_changes_while_it_is_read_is_sent_fresh_and_not_kept() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4500);
    let chunk = f.block(3, 0);
    let weak = Arc::downgrade(&f.state);
    let piece = chunk.piece_index;
    // A block written into the piece while our read runs.
    *f.probe.hook.lock() = Some(Box::new(move || weak.upgrade().unwrap().on_piece_write(piece)));
    assert_eq!(serve(&peer, &chunk).unwrap(), f.expected(&chunk));
    let s = f.stats();
    assert_eq!((s.resident_bytes, s.reserved_bytes, s.misses), (0, 0, 0), "{s:?}");
    assert_eq!(s.bypassed, 1);
    // Read again, and kept this time.
    assert_eq!(serve(&peer, &chunk).unwrap(), f.expected(&chunk));
    assert_eq!(f.stats().misses, 1);
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unreadable_read_ahead_falls_back_to_the_block() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4600);
    f.probe.fail_long.store(true, Ordering::SeqCst);
    for chunk in blocks_of(&f, 2) {
        assert_eq!(serve(&peer, &chunk).unwrap(), f.expected(&chunk), "{chunk:?}");
    }
    let s = f.stats();
    assert_eq!(s.reserved_bytes, 0);
    assert!(s.bypassed > 0, "{s:?}");
    // Only single blocks were ever kept, and the bad spot was not tried again for a while.
    assert_eq!(s.resident_bytes, s.misses * u64::from(B), "{s:?}");
    assert_eq!(s.read_bytes, 16 * u64::from(B));
    assert_eq!(s.bypassed, 1, "{s:?}");
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pausing_drops_what_the_torrent_kept() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4700);
    for chunk in &blocks_of(&f, 0)[..5] {
        serve(&peer, chunk).unwrap();
    }
    assert!(f.stats().resident_bytes > 0);
    drop(peer);
    f.session.pause(&f.handle).await.unwrap();
    assert_eq!(f.stats().resident_bytes, 0);
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_file_selection_drops_what_the_torrent_kept() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4800);
    let first = f.block(0, 0);
    serve(&peer, &first).unwrap();
    assert!(f.stats().resident_bytes > 0);
    f.state
        .update_only_files(&[0, 1].into(), &[])
        .unwrap();
    assert_eq!(f.stats().resident_bytes, 0);
    let reads = f.probe.reads();
    serve(&peer, &first).unwrap();
    assert_eq!(f.probe.reads(), reads + 1);
    f.session.stop().await;
}

/// `FileOps::read_range` on our own two files: one read per file a range touches, none at the
/// exact end of a file, padding without a read, and nothing past a piece.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_range_reads_each_file_it_touches_once() {
    for format in [TorrentFormat::V1, TorrentFormat::Hybrid] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("t");
        std::fs::create_dir(&root).unwrap();
        let (a, b) = content();
        std::fs::write(root.join("a.bin"), &a).unwrap();
        std::fs::write(root.join("b.bin"), &b).unwrap();
        let created = crate::create_torrent(
            &root,
            crate::CreateTorrentOptions {
                piece_length: Some(PIECE),
                format,
                ..Default::default()
            },
            &crate::spawn_utils::BlockingSpawner::new(1),
        )
        .await
        .unwrap();
        let torrent = created.as_info();
        let mut info = torrent.info.data.clone().validate().unwrap();
        info.attach_piece_layers(torrent.piece_layers.as_ref())
            .unwrap();
        let meta =
            TorrentMetadata::new(info, created.as_bytes().unwrap(), Default::default()).unwrap();
        let probe = Arc::new(Probe::default());
        let files = Counting {
            inner: ReadOnlyStorage::at(
                meta.file_infos
                    .iter()
                    .map(|f| (!f.attrs.padding).then(|| root.join(&f.relative_filename)))
                    .collect(),
            ),
            probe: probe.clone(),
        };
        let ops = FileOps::new(&meta.info, &files, &meta.file_infos);
        let lengths = meta.lengths();
        let piece = |i| lengths.validate_piece_index(i).unwrap();
        let mut buf = vec![0; PIECE as usize];

        // Piece 1 from its start: a.bin's last 5 bytes, then b.bin (v1), or a.bin's last 5
        // bytes and padding (BEP 52 starts each file at a piece).
        ops.read_range(piece(1), 0, &mut buf).unwrap();
        assert_eq!(&buf[..5], &a[PIECE as usize..]);
        match format {
            TorrentFormat::V1 => {
                assert_eq!(&buf[5..], &b[..PIECE as usize - 5]);
                assert_eq!(probe.reads(), 2);
            }
            _ => {
                assert!(buf[5..].iter().all(|&x| x == 0));
                assert_eq!(probe.reads(), 1, "padding is not read");
            }
        }
        // Exactly where a.bin ends (v1): b.bin alone, no empty read of a.bin.
        if format == TorrentFormat::V1 {
            probe.reset();
            ops.read_range(piece(1), 5, &mut buf[..100]).unwrap();
            assert_eq!(&buf[..100], &b[..100]);
            assert_eq!(probe.reads(), 1);
        }
        // Past the end of a piece, an overflowing offset: refused before any read.
        probe.reset();
        assert!(ops.read_range(piece(0), PIECE - 10, &mut buf[..11]).is_err());
        assert!(ops.read_range(piece(0), u32::MAX, &mut buf[..2]).is_err());
        let last = lengths.total_pieces() - 1;
        let last_len = lengths.piece_length(piece(last)) as usize;
        assert!(ops.read_range(piece(last), 0, &mut buf[..last_len + 1]).is_err());
        assert_eq!(probe.reads(), 0);
        ops.read_range(piece(last), 0, &mut buf[..last_len]).unwrap();
        assert_eq!(&buf[..last_len], &b[b.len() - last_len..]);
    }
}

fn arm_all(f: &Fixture) {
    let mut all = crate::type_aliases::BF::from_boxed_slice(
        vec![0u8; f.state.lengths.piece_bitfield_bytes()].into_boxed_slice(),
    );
    for piece in 0..f.state.lengths.total_pieces() as usize {
        all.set(piece, true);
    }
    f.state
        .shared
        .upload_gate
        .arm(Some(all), f.state.files.files_changed());
}

/// Issue #21 with #37: the read that hashes a piece before its first upload is the only one the
/// whole piece takes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_hash_before_the_first_upload_fills_the_cache() {
    let mut f = Fixture::with(ReadMode::Asked, 4 << 20, PIECE, &content().0, &content().1).await;
    arm_all(&f);
    let peers = [f.peer(4900), f.peer(4901)];
    let blocks = blocks_of(&f, 2);
    // From the middle: the hash reads the piece from its start all the same.
    for i in [5, 0, 1, 2, 3, 4, 15, 6, 7, 8, 9, 10, 11, 12, 13, 14] {
        for peer in &peers {
            assert_eq!(serve(peer, &blocks[i]).unwrap(), f.expected(&blocks[i]));
        }
    }
    let s = f.stats();
    assert_eq!(f.probe.bytes(), u64::from(PIECE), "the piece is read once: {s:?}");
    assert_eq!((s.misses, s.hits, s.bypassed), (1, 31, 0));
    assert_eq!((s.read_bytes, s.requested_bytes), (u64::from(PIECE), 2 * u64::from(PIECE)));
    assert_eq!(s.wasted_bytes, 0);

    // Trust withdrawn (an error, a pause): the bytes in memory do not stand in for a new hash.
    f.state.shared.upload_gate.withdraw();
    let mut buf = vec![0; B as usize];
    assert!(!(&peers[0]).read_chunk_cached(&blocks[1], &mut buf).unwrap());
    f.probe.reset();
    assert_eq!(serve(&peers[0], &blocks[1]).unwrap(), f.expected(&blocks[1]));
    assert_eq!(f.probe.bytes(), u64::from(PIECE), "hashed again");
    f.session.stop().await;
}

/// A piece too long for the budget: hashed whole, and what follows the block is kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_small_budget_keeps_part_of_the_hashed_piece() {
    let (a, b) = content();
    let mut f = Fixture::with(ReadMode::Whole, 8 * 64 * 1024, 64 * 1024, &a, &b).await;
    arm_all(&f);
    let peer = f.peer(4910);
    let blocks = blocks_of(&f, 1);
    for block in &blocks[2..6] {
        assert_eq!(serve(&peer, block).unwrap(), f.expected(block));
    }
    let s = f.stats();
    assert_eq!((s.misses, s.hits), (1, 3), "{s:?}");
    assert_eq!(s.resident_bytes, 64 * 1024);
    assert_eq!(f.probe.bytes(), u64::from(PIECE));
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_damaged_piece_is_neither_sent_nor_kept() {
    let mut f = Fixture::new(4 << 20, 128 * 1024).await;
    let path = f.root.join("a.bin");
    let mut a = std::fs::read(&path).unwrap();
    a[PIECE as usize - 1] ^= 1;
    std::fs::write(&path, a).unwrap();
    arm_all(&f);
    let peer = f.peer(4920);
    // The first block itself is good; its piece is not.
    for chunk in &blocks_of(&f, 0)[..3] {
        assert!(serve(&peer, chunk).is_err());
    }
    let s = f.stats();
    assert_eq!((s.resident_bytes, s.reserved_bytes, s.hits), (0, 0, 0), "{s:?}");
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_changed_by_another_program_is_read_again() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4930);
    let chunk = f.block(3, 4);
    serve(&peer, &chunk).unwrap();
    let path = f.root.join("b.bin");
    let mut b = std::fs::read(&path).unwrap();
    b.iter_mut().for_each(|x| *x = !*x);
    std::fs::write(&path, b).unwrap();
    // The files are looked at once a second while their bytes are served.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let reads = f.probe.reads();
    let want: Vec<u8> = f.expected(&chunk).iter().map(|x| !*x).collect();
    let mut buf = vec![0; B as usize];
    assert!(!(&peer).read_chunk_cached(&chunk, &mut buf).unwrap(), "asks the files first");
    assert_eq!(serve(&peer, &chunk).unwrap(), want);
    assert_eq!(f.probe.reads(), reads + 1);
    let s = f.stats();
    assert_eq!((s.hits, s.misses, s.invalidations), (0, 2, 1), "{s:?}");

    // Not changed: asked, and served from memory.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(serve(&peer, &chunk).unwrap(), want);
    assert_eq!(f.probe.reads(), reads + 1);
    assert_eq!(f.stats().hits, 1);
    // Gone: the request fails as it would without a cache.
    std::fs::rename(&path, f.root.join("elsewhere")).unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let _ = serve(&peer, &chunk);
    f.session.stop().await;
}

/// Renamed, moved, resized or removed through the storage.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_of_the_files_makes_the_cache_read_again() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4940);
    let chunk = f.block(0, 0);
    serve(&peer, &chunk).unwrap();
    serve(&peer, &chunk).unwrap();
    assert_eq!(f.probe.reads(), 1);
    f.probe.changed.fetch_add(1, Ordering::SeqCst);
    serve(&peer, &chunk).unwrap();
    assert_eq!(f.probe.reads(), 2);
    assert_eq!(f.stats().invalidations, 1);
    f.session.stop().await;
}

/// The one call for whoever deletes a file of a running torrent (#34): the pieces it lies in go,
/// the others stay.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_file_or_the_whole_torrent_can_be_forgotten() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4950);
    let ask = [f.block(0, 0), f.block(1, 0), f.block(3, 0)];
    let again = |f: &Fixture| {
        f.probe.reset();
        for chunk in &ask {
            assert_eq!(serve(&peer, chunk).unwrap(), f.expected(chunk));
        }
        f.probe.bytes() / u64::from(B)
    };
    assert_eq!(again(&f), 3);
    assert_eq!(again(&f), 0);
    // a.bin: piece 0 and the start of piece 1.
    f.handle.forget_cached_reads(Some(0));
    assert_eq!(again(&f), 2);
    f.handle.forget_cached_reads(Some(1));
    assert_eq!(again(&f), 2);
    f.handle.forget_cached_reads(None);
    assert_eq!(f.stats().resident_bytes, 0);
    assert_eq!(again(&f), 3);
    // A file it does not have.
    f.handle.forget_cached_reads(Some(9));
    assert_eq!(again(&f), 0);
    f.session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_error_and_a_removal_leave_nothing_behind() {
    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4960);
    let chunk = f.block(0, 0);
    serve(&peer, &chunk).unwrap();
    assert!(f.stats().resident_bytes > 0);
    let _ = f.state.on_fatal_error(anyhow::anyhow!("the disk is gone"));
    assert_eq!(f.stats().resident_bytes, 0);
    f.session.stop().await;

    let mut f = Fixture::new(1 << 20, 128 * 1024).await;
    let peer = f.peer(4961);
    serve(&peer, &f.block(0, 0)).unwrap();
    assert!(f.stats().resident_bytes > 0);
    drop(peer);
    f.session.delete(f.handle.id().into(), false).await.unwrap();
    let s = f.stats();
    assert_eq!((s.resident_bytes, s.reserved_bytes), (0, 0));
    f.session.stop().await;
}

/// The requests as they come over the wire: those waiting make the read of the first one
/// longer, those cancelled do not, and neither leaves anything behind.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn waiting_requests_are_read_together_and_cancelled_ones_are_not() {
    use peer_binary_protocol::Request;
    let (a, b) = content();
    let mut f = Fixture::with(ReadMode::Asked, 4 << 20, 1 << 20, &a, &b).await;
    let peer = f.peer(4970);
    let request = |i: u32| Request {
        index: 0,
        begin: i * B,
        length: B,
    };
    for i in 0..8 {
        peer.on_download_request(request(i)).unwrap();
    }
    for i in 5..8 {
        peer.on_cancel(&request(i));
    }
    let blocks = blocks_of(&f, 0);
    for chunk in &blocks[..5] {
        assert_eq!(serve(&peer, chunk).unwrap(), f.expected(chunk));
    }
    let s = f.stats();
    assert_eq!((s.misses, s.hits), (1, 4), "{s:?}");
    assert_eq!(s.read_bytes, 5 * u64::from(B), "nothing read on a guess");
    // One that was cancelled and asked for again, and one dropped with the queue.
    peer.on_download_request(request(6)).unwrap();
    peer.on_download_request(request(7)).unwrap();
    (&peer).on_upload_dropped(&blocks[7]);
    serve(&peer, &blocks[6]).unwrap();
    let s = f.stats();
    assert_eq!(s.read_bytes, 6 * u64::from(B));
    assert_eq!((s.wasted_bytes, s.reserved_bytes), (0, 0));
    f.session.stop().await;
}

/// Many requests at once from many threads, with pieces and the whole torrent forgotten all the
/// time: every byte sent is right, the budget holds at every moment and nothing leaks.
#[test]
fn threads_and_changes_together_keep_the_budget_and_the_bytes() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    const BUDGET: u64 = 24 * B as u64;
    let mut f = rt.block_on(Fixture::new(BUDGET, 128 * 1024));
    let peers: Vec<PeerHandler> = (0..8).map(|i| f.peer(5000 + i)).collect();
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        let readers: Vec<_> = peers
            .iter()
            .enumerate()
            .map(|(n, peer)| {
                let f = &f;
                s.spawn(move || {
                    let mut x = n as u32 * 7919 + 1;
                    for _ in 0..60 {
                        x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                        let piece = x >> 16 & 3;
                        let from = (x >> 20 & 15) as usize;
                        for chunk in blocks_of(f, piece).iter().skip(from).take(5) {
                            assert_eq!(serve(peer, chunk).unwrap(), f.expected(chunk));
                        }
                    }
                })
            })
            .collect();
        let (f, stop) = (&f, &stop);
        s.spawn(move || {
            let mut i = 0u32;
            while !stop.load(Ordering::Relaxed) {
                let s = f.stats();
                assert!(s.resident_bytes + s.reserved_bytes <= BUDGET, "{s:?}");
                let piece = f.state.lengths.validate_piece_index(i & 3).unwrap();
                match i % 5 {
                    0 => f.state.on_piece_write(piece),
                    1 => f.state.forget_cached_piece(piece),
                    2 => f.state.forget_cached_reads(),
                    _ => {}
                }
                i += 1;
                std::thread::sleep(Duration::from_micros(300));
            }
        });
        for reader in readers {
            reader.join().unwrap();
        }
        stop.store(true, Ordering::Relaxed);
    });
    let s = f.stats();
    assert_eq!(s.reserved_bytes, 0, "{s:?}");
    assert!(s.hits > 0 && s.misses > 0, "{s:?}");
    f.state.forget_cached_reads();
    assert_eq!(f.stats().resident_bytes, 0);
    rt.block_on(f.session.stop());
}

/// How peers ask, for the measurements below.
#[derive(Debug, Clone, Copy)]
enum Trace {
    /// Each peer takes pieces in an order of its own, each piece block after block, with this
    /// many requests waiting.
    Pieces { waiting: usize },
    /// Every request is for some block of some piece.
    Random,
}

/// Plays `rounds` requests of each of `peers` peers, one of each in turn, and tells the reads.
/// Every byte is compared. `run`: another one each time, for the addresses.
fn play(f: &mut Fixture, run: u8, peers: u16, rounds: usize, trace: Trace) -> (usize, u64) {
    let handlers: Vec<PeerHandler> = (0..peers)
        .map(|i| f.peer_at(([127, 0, run, 1], 6000 + i).into()))
        .collect();
    let f = &*f;
    let total = f.state.lengths.total_pieces();
    let per_piece = blocks_of(f, 0).len();
    let mut x = 88_172_645_463_325_252u64;
    let mut random = |n: u32| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as u32 % n
    };
    let lists: Vec<Vec<ChunkInfo>> = handlers
        .iter()
        .map(|_| {
            let mut list = Vec::with_capacity(rounds + per_piece);
            while list.len() < rounds {
                let blocks = blocks_of(f, random(total));
                match trace {
                    Trace::Pieces { .. } => list.extend(blocks),
                    Trace::Random => list.push(blocks[random(blocks.len() as u32) as usize]),
                }
            }
            list.truncate(rounds);
            list
        })
        .collect();
    let waiting = match trace {
        Trace::Pieces { waiting } => waiting,
        Trace::Random => 1,
    };
    f.probe.reset();
    // They all ask before the first one gets anything: the disk is slower than they are.
    for (peer, list) in handlers.iter().zip(&lists) {
        for chunk in &list[..waiting.min(rounds)] {
            peer.block_asked(chunk);
        }
    }
    for i in 0..rounds {
        for (peer, list) in handlers.iter().zip(&lists) {
            if let Some(chunk) = list.get(i + waiting - 1).filter(|_| i > 0) {
                peer.block_asked(chunk);
            }
            assert_eq!(serve(peer, &list[i]).unwrap(), f.expected(&list[i]));
        }
    }
    (f.probe.reads(), f.probe.bytes())
}

fn big_content(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 + i / 509 + (i >> 16)) as u8).collect()
}

/// What each mode saves, for the ways peers ask. The numbers of the report come from
/// `measure_the_reads` with a longer torrent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_mode_saves_reads_and_never_reads_more_than_a_little_in_vain() {
    let data = big_content(48 * PIECE as usize);
    let reads = |mode, peers, trace| {
        let data = &data;
        async move {
            let capacity = if mode == ReadMode::Off { 0 } else { 16 << 20 };
            let mut f = Fixture::with(mode, capacity, 1 << 20, &data[..100], &data[100..]).await;
            let rounds = 64;
            let (reads, bytes) = play(&mut f, 1, peers, rounds, trace);
            let s = f.stats();
            assert_eq!(s.reserved_bytes, 0);
            f.session.stop().await;
            let asked = rounds as u64 * u64::from(peers);
            (asked as f64 / reads as f64, bytes as f64 / (asked * u64::from(B)) as f64)
        }
    };
    let in_order = Trace::Pieces { waiting: 1 };
    for peers in [1, 32] {
        // One read more where a read crosses into the second file.
        assert!(reads(ReadMode::Off, peers, in_order).await.0 > 0.9);
        assert!(reads(ReadMode::Asked, peers, Trace::Pieces { waiting: 16 }).await.0 > 3.9);
        assert!(reads(ReadMode::Ahead, peers, in_order).await.0 > 2.5);
        assert!(reads(ReadMode::Whole, peers, in_order).await.0 > 10.0);
    }
    for mode in [ReadMode::Asked, ReadMode::Ahead, ReadMode::Whole] {
        let (_, read) = reads(mode, 32, in_order).await;
        assert!(read <= 1.05, "{mode:?} {read}");
        let (_, read) = reads(mode, 32, Trace::Random).await;
        // Whole reads on when a block happens to be the first of its piece.
        assert!(read <= if mode == ReadMode::Whole { 2.0 } else { 1.0 }, "{mode:?} {read}");
    }
}

/// The table of the report: `cargo test -p librqbit --lib -- --ignored measure_the_reads
/// --nocapture`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "prints a table"]
async fn measure_the_reads() {
    const MIB: u32 = 1 << 20;
    let data = big_content(256 * MIB as usize);
    let mut f = Fixture::with_pieces(
        MIB,
        ReadMode::Off,
        0,
        MIB,
        &data[..100],
        &data[100..],
    )
    .await;
    println!("peers  asks              mode    reads  KiB/read  read/asked");
    let mut run = 0;
    for (peers, rounds) in [(1u16, 4096), (32, 512), (256, 256)] {
        for trace in [
            Trace::Pieces { waiting: 1 },
            Trace::Pieces { waiting: 16 },
            Trace::Random,
        ] {
            for mode in ReadMode::ALL {
                f.state.forget_cached_reads();
                f.cache.forget_readers();
                f.cache.configure(ReadCacheConfig {
                    mode,
                    capacity: u64::from(64 * MIB),
                    window: MIB,
                });
                let (reads, bytes) = play(&mut f, run, peers, rounds, trace);
                run += 1;
                println!(
                    "{peers:>5}  {:<16}  {:<6} {reads:>6}  {:>8.0}  {:>10.2}",
                    match trace {
                        Trace::Pieces { waiting } => format!("in order, {waiting} wait"),
                        Trace::Random => "random blocks".into(),
                    },
                    format!("{mode:?}"),
                    bytes as f64 / 1024.0 / reads as f64,
                    bytes as f64 / (rounds as u64 * u64::from(peers) * u64::from(B)) as f64,
                );
            }
        }
    }
    f.session.stop().await;
}
