//! BoltTorrent (issue #66): the places of the disk's queue. A disk that is slow to read for uploads
//! holds up neither the blocks that are downloaded nor the uploads that need no hash.
#![allow(clippy::cast_possible_truncation)]

use std::{
    ops::Range,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::Duration,
};

use librqbit_core::hash_id::Id20;
use peer_binary_protocol::{Message, Request};

use super::robust::{FakePeer, add_peer, leech, seeder, session_with, wait_for};
use crate::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, PeerConnectionOptions, Session,
    storage::{
        BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage,
        filesystem::FilesystemStorageFactory,
    },
    tests::test_util::create_new_file_with_random_content,
    torrent_state::{ManagedTorrentHandle, ManagedTorrentShared, TorrentMetadata},
    type_aliases::BF,
};

/// The size of every piece here: four blocks.
const PIECE: usize = 4 * BLOCK;
const BLOCK: usize = 16384;
/// Places for writes, and as many again for everything else.
const PLACES: u32 = 8;
/// So many of the others are taken by whole pieces that are hashed before an upload.
const HASHES: u32 = 6;

/// Files on a disk that answers nothing for as long as the test wants.
#[derive(Default)]
struct Stuck {
    /// Reads of these bytes of the file wait.
    reads: parking_lot::Mutex<Range<u64>>,
    writes: AtomicBool,
    /// Reads and writes that wait now, and the most writes at once.
    waiting: AtomicU32,
    most_writes: AtomicU32,
}

impl Stuck {
    fn hold_reads(&self, pieces: Range<usize>) {
        *self.reads.lock() = (pieces.start * PIECE) as u64..(pieces.end * PIECE) as u64;
    }

    fn waiting(&self) -> u32 {
        self.waiting.load(Ordering::SeqCst)
    }

    fn let_go(&self) {
        self.hold_reads(0..0);
        self.writes.store(false, Ordering::SeqCst);
    }

    fn wait(&self, held: impl Fn() -> bool) -> u32 {
        let now = self.waiting.fetch_add(1, Ordering::SeqCst) + 1;
        // Not for ever: a test that failed meanwhile never lets go, and its end waits for this.
        let mut looks = 0;
        while held() && looks < 6000 {
            std::thread::sleep(Duration::from_millis(5));
            looks += 1;
        }
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        now
    }
}

#[derive(Clone)]
struct StuckFactory(Arc<Stuck>);

impl StorageFactory for StuckFactory {
    type Storage = StuckFiles;

    fn create(&self, shared: &ManagedTorrentShared, meta: &TorrentMetadata) -> anyhow::Result<StuckFiles> {
        Ok(StuckFiles {
            stuck: self.0.clone(),
            inner: Box::new(FilesystemStorageFactory::default().create(shared, meta)?),
        })
    }

    fn clone_box(&self) -> BoxStorageFactory {
        self.clone().boxed()
    }
}

struct StuckFiles {
    stuck: Arc<Stuck>,
    inner: Box<dyn TorrentStorage>,
}

impl TorrentStorage for StuckFiles {
    fn init(&mut self, shared: &ManagedTorrentShared, meta: &TorrentMetadata) -> anyhow::Result<()> {
        self.inner.init(shared, meta)
    }
    fn pread_exact(&self, file_id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        let held = || self.stuck.reads.lock().contains(&offset);
        if held() {
            self.stuck.wait(held);
        }
        self.inner.pread_exact(file_id, offset, buf)
    }
    fn pwrite_all(&self, file_id: usize, offset: u64, buf: &[u8]) -> anyhow::Result<()> {
        let held = || self.stuck.writes.load(Ordering::SeqCst);
        if held() {
            let now = self.stuck.wait(held);
            self.stuck.most_writes.fetch_max(now, Ordering::SeqCst);
        }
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
    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        Ok(Box::new(StuckFiles {
            stuck: self.stuck.clone(),
            inner: self.inner.take()?,
        }))
    }
}

/// A torrent of `pieces` pieces in `dir`, of which the first `there` are on the disk.
async fn torrent(dir: &Path, pieces: usize, there: usize) -> (bytes::Bytes, Vec<u8>) {
    std::fs::create_dir_all(dir).unwrap();
    let file = dir.join("data.bin");
    create_new_file_with_random_content(&file, pieces * PIECE);
    let options = CreateTorrentOptions {
        piece_length: Some(PIECE as u32),
        ..Default::default()
    };
    let spawner = crate::spawn_utils::BlockingSpawner::new(1);
    let made = crate::create_torrent(&file, options, &spawner).await.unwrap();
    let data = std::fs::read(&file).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_len((there * PIECE) as u64)
        .unwrap();
    (made.as_bytes().unwrap(), data)
}

/// Adds it from `dir`, on the disk `stuck`; the pieces that are there are to be hashed before their
/// first upload.
async fn serve(session: &Arc<Session>, dir: &Path, torrent: bytes::Bytes, stuck: &Arc<Stuck>) -> ManagedTorrentHandle {
    let options = AddTorrentOptions {
        output_folder: Some(dir.to_str().unwrap().to_owned()),
        overwrite: true,
        storage_factory: Some(StuckFactory(stuck.clone()).boxed()),
        // So that one peer is not asked for everything.
        peer_opts: Some(PeerConnectionOptions {
            max_request_window: Some(8),
            ..Default::default()
        }),
        ..Default::default()
    };
    let added = session.add_torrent(AddTorrent::from_bytes(torrent), Some(options)).await.unwrap();
    let handle = added.into_handle().unwrap();
    handle.wait_until_initialized().await.unwrap();
    let have = handle.with_chunk_tracker(|c| c.get_have_pieces().as_bytes().to_vec()).unwrap();
    let have = BF::from_boxed_slice(have.into_boxed_slice());
    handle.shared().upload_gate.arm(Some(have), 0);
    handle
}

fn block(piece: usize, index: usize) -> Request {
    Request {
        index: piece as u32,
        begin: (index * BLOCK) as u32,
        length: BLOCK as u32,
    }
}

/// `n` peers of a torrent, each with one request sent.
async fn asking(session: &Arc<Session>, hash: Id20, n: usize, ask: impl Fn(usize) -> Request) -> Vec<FakePeer> {
    let mut peers = Vec::new();
    for i in 0..n {
        let id = u8::try_from(100 + i).unwrap();
        let mut p = FakePeer::connect_as(id, session.listen_addr().unwrap(), hash).await;
        p.send(Message::Request(ask(i))).await;
        peers.push(p);
    }
    peers
}

/// The block `r` as `p` gets it, within ten seconds.
async fn gets(p: &mut FakePeer, r: &Request, data: &[u8], why: &str) {
    let whole = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Message::Piece(piece) = p.next(Duration::from_secs(10)).await.unwrap() {
                assert_eq!((piece.index, piece.begin), (r.index, r.begin));
                let (a, b) = piece.data();
                return [a, b].concat();
            }
        }
    });
    let whole = whole.await.unwrap_or_else(|_| panic!("{why}"));
    let from = r.index as usize * PIECE + r.begin as usize;
    assert!(whole == data[from..from + BLOCK], "other bytes than the file's");
}

/// What the issue is about: twenty pieces wait to be read and hashed for uploads on a disk that does
/// not answer. A download gets all of its blocks written, a block that needs no hash goes out, and
/// another torrent can be added.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn uploads_that_wait_for_a_hash_hold_up_nobody_else() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (seed, seeded, wanted) = seeder(&root.join("seed"), 200).await;
    let session = session_with(root, |_| {}).await;
    // One that seeds without any hash, on a disk that is well.
    let (plain, data) = torrent(&root.join("plain"), 4, 4).await;
    let well = Arc::new(Stuck::default());
    let plain = serve(&session, &root.join("plain"), plain, &well).await;
    plain.shared().upload_gate.arm(None, 0);
    let out = root.join("out");
    let download = leech(&session, &wanted, &out, None).await;
    // And one whose pieces are hashed first.
    let (busy, _) = torrent(&root.join("busy"), 20, 20).await;
    let stuck = Arc::new(Stuck::default());
    let busy = serve(&session, &root.join("busy"), busy, &stuck).await;
    stuck.hold_reads(0..20);
    let peers = asking(&session, busy.info_hash(), 20, |i| block(i, 0)).await;
    wait_for("the hashes", Duration::from_secs(20), || stuck.waiting() >= HASHES).await;
    wait_for("the others in line", Duration::from_secs(20), || {
        session.io_stats().queued_jobs >= 20
    })
    .await;

    add_peer(&download, seed.listen_addr().unwrap());
    let done = tokio::time::timeout(Duration::from_secs(20), download.wait_until_completed()).await;
    done.expect("the download waits behind the uploads").unwrap();
    assert!(std::fs::read(out.join("data.bin")).unwrap() == std::fs::read(root.join("seed/data.bin")).unwrap());

    let mut p = asking(&session, plain.info_hash(), 1, |_| block(2, 1)).await.remove(0);
    gets(&mut p, &block(2, 1), &data, "a plain upload waits behind the hashes").await;

    let (more, _) = torrent(&root.join("more"), 4, 4).await;
    let more_at = root.join("more");
    let more = tokio::time::timeout(Duration::from_secs(10), serve(&session, &more_at, more, &well));
    more.await.expect("a new torrent waits behind the hashes");

    assert_eq!(stuck.waiting(), HASHES, "no more than that are read at once");
    stuck.let_go();
    drop((peers, seeded));
    session.stop().await;
    seed.stop().await;
}

/// Twelve peers want blocks of one piece that is being hashed: it is hashed once, in one place, and a
/// piece somebody else wants does not wait for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn peers_that_wait_for_one_piece_take_one_place() {
    let dir = tempfile::tempdir().unwrap();
    let session = session_with(dir.path(), |_| {}).await;
    let at = dir.path().join("t");
    let (bytes, data) = torrent(&at, 4, 4).await;
    let stuck = Arc::new(Stuck::default());
    let handle = serve(&session, &at, bytes, &stuck).await;
    stuck.hold_reads(0..1);
    let mut peers = asking(&session, handle.info_hash(), 12, |i| block(0, i % 4)).await;
    wait_for("all of them", Duration::from_secs(20), || session.io_stats().queued_jobs >= 12).await;

    let mut other = asking(&session, handle.info_hash(), 13, |_| block(2, 3)).await.pop().unwrap();
    gets(&mut other, &block(2, 3), &data, "another piece waits behind them").await;
    assert_eq!(stuck.waiting(), 1);

    // One leaves without waiting for it: the others get theirs.
    drop(peers.remove(0));
    stuck.let_go();
    for (i, p) in peers.iter_mut().enumerate() {
        gets(p, &block(0, (i + 1) % 4), &data, "the piece was hashed, and nobody was told").await;
    }
    wait_for("an empty queue", Duration::from_secs(20), || session.io_stats().queued_jobs == 0).await;
    session.stop().await;
}

/// A peer sends us a block while a piece it wants from us is hashed: the block is written at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_peer_is_heard_while_its_piece_is_hashed() {
    let dir = tempfile::tempdir().unwrap();
    let session = session_with(dir.path(), |_| {}).await;
    let at = dir.path().join("t");
    let (bytes, data) = torrent(&at, 4, 3).await;
    let stuck = Arc::new(Stuck::default());
    let handle = serve(&session, &at, bytes, &stuck).await;
    stuck.hold_reads(0..3);
    let mut p = FakePeer::connect_as(100, session.listen_addr().unwrap(), handle.info_hash()).await;
    p.offer_all(4).await;
    let mut asked = Vec::new();
    while asked.len() < 4 {
        asked.push(p.next_request(Duration::from_secs(10)).await);
    }
    p.send(Message::Request(block(1, 0))).await;
    wait_for("the hash", Duration::from_secs(20), || stuck.waiting() == 1).await;
    for r in asked {
        let from = r.index as usize * PIECE + r.begin as usize;
        let block = &data[from..from + r.length as usize];
        p.send(Message::Piece(peer_binary_protocol::Piece::from_data(r.index, r.begin, block))).await;
    }
    let done = tokio::time::timeout(Duration::from_secs(10), handle.wait_until_completed()).await;
    done.expect("its blocks are not written while its piece is hashed").unwrap();
    assert_eq!(stuck.waiting(), 1);
    stuck.let_go();
    gets(&mut p, &block(1, 0), &data, "the hashed block does not come").await;
    session.stop().await;
}

/// A disk that writes nothing: no more than one block of a peer waits in memory, no more than the
/// places are written at once, and all of it gets there in the end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_disk_that_writes_slowly_holds_the_peers_back() {
    const PEERS: usize = 12;
    let dir = tempfile::tempdir().unwrap();
    let session = session_with(dir.path(), |_| {}).await;
    let at = dir.path().join("t");
    let (bytes, data) = torrent(&at, 3 * PEERS, 0).await;
    let stuck = Arc::new(Stuck::default());
    let handle = serve(&session, &at, bytes, &stuck).await;
    stuck.writes.store(true, Ordering::SeqCst);
    let mut sending = tokio::task::JoinSet::new();
    let data = Arc::new(data);
    for i in 0..PEERS {
        let id = u8::try_from(100 + i).unwrap();
        let mut p = FakePeer::connect_as(id, session.listen_addr().unwrap(), handle.info_hash()).await;
        let data = data.clone();
        sending.spawn(async move {
            p.offer_all(3 * PEERS).await;
            while let Ok(m) = p.next(Duration::from_secs(30)).await {
                let Message::Request(r) = m else { continue };
                let from = r.index as usize * PIECE + r.begin as usize;
                let block = &data[from..from + r.length as usize];
                p.send(Message::Piece(peer_binary_protocol::Piece::from_data(r.index, r.begin, block))).await;
            }
        });
    }
    let io = || session.io_stats();
    wait_for("every peer's block", Duration::from_secs(20), || io().queued_jobs >= PEERS as u64).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(io().queued_jobs, PEERS as u64, "one block of each peer");
    assert_eq!(io().queued_bytes, (PEERS * BLOCK) as u64);
    assert_eq!(stuck.waiting(), PLACES);
    stuck.let_go();
    let done = tokio::time::timeout(Duration::from_secs(20), handle.wait_until_completed()).await;
    done.expect("the blocks that waited are lost").unwrap();
    assert!(stuck.most_writes.load(Ordering::SeqCst) <= PLACES);
    assert!(std::fs::read(at.join("data.bin")).unwrap() == *data);
    sending.abort_all();
    session.stop().await;
}
