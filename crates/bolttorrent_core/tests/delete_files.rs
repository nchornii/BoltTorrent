//! "Delete from disk" of chosen files of a download (issue #34) as the others in the swarm see
//! it: whoever was connected gets the smaller map of pieces, a piece that is gone is given to
//! nobody, the others are given whole, and a file chosen again downloads. On the loopback, in a
//! temporary folder.

mod common;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use bolttorrent_core::{Config, EncryptionMode, Engine, SeedState, Source, store::Store};
use common::*;
use librqbit::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, Session, create_torrent,
    spawn_utils::BlockingSpawner,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

const PIECE: usize = 16384;

struct Pack {
    parent: PathBuf,
    torrent: PathBuf,
    hash: String,
    /// The torrent's bytes, one file after the other.
    data: Vec<u8>,
}

impl Pack {
    async fn make(root: &Path, files: &[(&str, usize)], tracker: &FakeTracker) -> Self {
        let parent = root.join("originals");
        let dir = parent.join("Pack");
        std::fs::create_dir_all(&dir).unwrap();
        let mut data = Vec::new();
        for (i, (rel, len)) in files.iter().enumerate() {
            let bytes = noise(i as u64 + 300, *len);
            std::fs::write(dir.join(rel), &bytes).unwrap();
            data.extend(bytes);
        }
        let created = create_torrent(
            &dir,
            CreateTorrentOptions {
                trackers: vec![tracker.url()],
                piece_length: Some(PIECE as u32),
                ..Default::default()
            },
            &BlockingSpawner::new(2),
        )
        .await
        .unwrap();
        let torrent = root.join("Pack.torrent");
        std::fs::write(&torrent, created.as_bytes().unwrap()).unwrap();
        Self {
            parent,
            torrent,
            hash: created.as_info().info_hash.as_string(),
            data,
        }
    }

    fn original(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.parent.join("Pack").join(rel)).unwrap()
    }

    fn piece(&self, index: usize) -> &[u8] {
        &self.data[index * PIECE..self.data.len().min((index + 1) * PIECE)]
    }

    /// Another client that has all of it, known to the tracker.
    async fn served(&self, tracker: &FakeTracker) -> Arc<Session> {
        let session = Session::new_with_opts(self.parent.clone(), local_peer_options())
            .await
            .unwrap();
        let handle = session
            .add_torrent(
                AddTorrent::from_bytes(std::fs::read(&self.torrent).unwrap()),
                Some(AddTorrentOptions {
                    overwrite: true,
                    output_folder: Some(self.parent.join("Pack").to_str().unwrap().to_owned()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .into_handle()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(30), handle.wait_until_completed())
            .await
            .unwrap()
            .unwrap();
        tracker.set_peer(&self.hash, session.listen_addr().unwrap().port());
        session
    }
}

async fn started(cfg: &Config) -> Engine {
    let mut store = Store::load(cfg.data_dir().join("seeds.json")).unwrap();
    // `Peer` speaks the plain protocol.
    store.settings.intake_encryption = EncryptionMode::Off;
    store.save().unwrap();
    drop(store);
    let engine = Engine::start(
        cfg.clone(),
        FakeProbe::new(&cfg.interface, false),
        tokio::runtime::Handle::current(),
    )
    .unwrap();
    wait_until("Intake is up", 20, || {
        matches!(
            engine.snapshot().intake_link,
            bolttorrent_core::IntakeLink::Up { .. }
        )
    })
    .await;
    engine
}

async fn seeding(engine: &Engine, hash: &str) {
    wait_until("seeding", 60, || {
        let r = row(engine, hash);
        r.state == SeedState::Seeding && r.finished
    })
    .await;
}

/// A peer written by hand: it asks for what it wants, also for what it was told is not there.
struct Peer {
    stream: TcpStream,
    /// The map of pieces it was given.
    have: Vec<u8>,
}

impl Peer {
    async fn connect(engine: &Engine, hash: &str) -> Self {
        let mut stream =
            TcpStream::connect(("127.0.0.1", intake_port(engine))).await.unwrap();
        let mut hello = b"\x13BitTorrent protocol\0\0\0\0\0\0\0\0".to_vec();
        hello.extend((0..20).map(|i| u8::from_str_radix(&hash[2 * i..2 * i + 2], 16).unwrap()));
        hello.extend(b"-XX0001-123456789012");
        stream.write_all(&hello).await.unwrap();
        let mut answer = [0u8; 68];
        stream.read_exact(&mut answer).await.unwrap();
        assert_eq!(&answer[28..48], &hello[28..48]);
        let mut peer = Self { stream, have: Vec::new() };
        while peer.have.is_empty() {
            let (id, body) = peer.next().await.expect("the map of pieces");
            if id == 5 {
                peer.have = body;
            }
        }
        // Interested; then it waits for its turn.
        peer.stream.write_all(&[0, 0, 0, 1, 2]).await.unwrap();
        while peer.next().await.expect("unchoke").0 != 1 {}
        peer
    }

    fn has(&self, piece: usize) -> bool {
        self.have[piece / 8] & (0x80 >> (piece % 8)) != 0
    }

    /// The next message, None once the other side hung up.
    async fn next(&mut self) -> Option<(u8, Vec<u8>)> {
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let len = self.stream.read_u32().await.ok()? as usize;
                if len == 0 {
                    continue;
                }
                let mut body = vec![0; len];
                self.stream.read_exact(&mut body).await.ok()?;
                let id = body.remove(0);
                return Some((id, body));
            }
        })
        .await
        .expect("neither a message nor a goodbye")
    }

    /// Asks for `len` bytes at `begin` of a piece; None when it is hung up on instead.
    async fn ask(&mut self, piece: usize, begin: usize, len: usize) -> Option<Vec<u8>> {
        let mut request = vec![0, 0, 0, 13, 6];
        for n in [piece, begin, len] {
            request.extend((n as u32).to_be_bytes());
        }
        self.stream.write_all(&request).await.ok()?;
        loop {
            let (id, body) = self.next().await?;
            if id == 7 {
                assert_eq!(body[..4], (piece as u32).to_be_bytes());
                assert_eq!(body[4..8], (begin as u32).to_be_bytes());
                return Some(body[8..].to_vec());
            }
        }
    }
}

/// a | b b b | c: piece 1 is b's alone, pieces 0 and 2 are shared.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn peers_are_told_and_get_only_what_is_there() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let files = [("a.bin", 5000), ("b.bin", 40000), ("c.bin", 9000)];
    let t = Pack::make(tmp.path(), &files, &tracker).await;
    let source = t.served(&tracker).await;
    let cfg = test_config(tmp.path());
    let engine = started(&cfg).await;
    let dl = tmp.path().join("dl");
    let hash = engine
        .add_request(intake(Source::File(t.torrent.clone()), dl.clone()))
        .await
        .unwrap();
    seeding(&engine, &hash).await;

    let mut before = Peer::connect(&engine, &hash).await;
    assert!((0..4).all(|p| before.has(p)));
    assert_eq!(before.ask(1, 0, PIECE).await.unwrap(), t.piece(1));

    let done = engine.delete_files(&hash, vec![1], false).await.unwrap();
    assert_eq!((done.deleted, done.kept.len()), (1, 0));
    assert!(before.ask(1, 0, PIECE).await.is_none(), "it is hung up on, and comes again");
    seeding(&engine, &hash).await;

    let mut after = Peer::connect(&engine, &hash).await;
    assert_eq!((0..4).map(|p| after.has(p)).collect::<Vec<_>>(), [true, false, true, true]);
    for piece in [0, 2, 3] {
        assert_eq!(after.ask(piece, 0, t.piece(piece).len()).await.unwrap(), t.piece(piece));
    }
    // Asked for all the same, a gone piece is not answered: not with zeros, not with anything.
    assert!(after.ask(1, 0, PIECE).await.is_none());

    // A client that wants the other two files gets them whole from here.
    let other = tmp.path().join("other");
    let session = Session::new_with_opts(other.clone(), local_peer_options()).await.unwrap();
    let handle = session
        .add_torrent(
            AddTorrent::from_bytes(std::fs::read(&t.torrent).unwrap()),
            Some(AddTorrentOptions {
                only_files: Some(vec![0, 2]),
                output_folder: Some(other.to_str().unwrap().to_owned()),
                initial_peers: Some(vec![([127, 0, 0, 1], intake_port(&engine)).into()]),
                ..Default::default()
            }),
        )
        .await
        .unwrap()
        .into_handle()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(30), handle.wait_until_completed())
        .await
        .unwrap()
        .unwrap();
    session.stop().await;
    for rel in ["a.bin", "c.bin"] {
        assert_eq!(std::fs::read(other.join(rel)).unwrap(), t.original(rel));
    }

    // Chosen again, it downloads from who has it, and is given on as before.
    let mine = dl.join("Pack");
    assert!(!mine.join("b.bin").exists());
    engine.set_only_files(&hash, vec![0, 1, 2]).await.unwrap();
    seeding(&engine, &hash).await;
    for (rel, _) in files {
        assert_eq!(std::fs::read(mine.join(rel)).unwrap(), t.original(rel));
    }
    let mut again = Peer::connect(&engine, &hash).await;
    assert_eq!(again.ask(1, 0, PIECE).await.unwrap(), t.piece(1));
    engine.shutdown().await;
    source.stop().await;
}

/// Deleted in the middle of the download: the other files come to their end, and nothing of the
/// deleted one is written again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deleted_while_it_downloads() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let files = [("a.bin", 1_000_003), ("b.bin", 1_000_003), ("c.bin", 1_000_003)];
    let t = Pack::make(tmp.path(), &files, &tracker).await;
    let source = t.served(&tracker).await;
    source.ratelimits.set_upload_bps(std::num::NonZeroU32::new(1_000_000));
    let cfg = test_config(tmp.path());
    let engine = started(&cfg).await;
    let dl = tmp.path().join("dl");
    let hash = engine
        .add_request(intake(Source::File(t.torrent.clone()), dl.clone()))
        .await
        .unwrap();
    let mine = dl.join("Pack");
    let of_b = || engine.files(&hash).unwrap()[1].have_bytes;
    wait_until("a part of b", 60, || of_b() > 200_000).await;
    assert!(!row(&engine, &hash).finished);
    engine.delete_files(&hash, vec![1], false).await.unwrap();
    assert!(!mine.join("b.bin").exists());
    seeding(&engine, &hash).await;
    for rel in ["a.bin", "c.bin"] {
        assert_eq!(std::fs::read(mine.join(rel)).unwrap(), t.original(rel));
    }
    assert!(!mine.join("b.bin").exists());
    // Its two ends came with its neighbours, and nothing else did.
    let kept: u64 = std::fs::read_dir(mine.join(".bolttorrent"))
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum();
    assert!(kept < 2 * PIECE as u64, "{kept}");
    engine.shutdown().await;
    source.stop().await;
}
