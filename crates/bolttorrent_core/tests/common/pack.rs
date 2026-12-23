//! A torrent of several files made from a folder, a client that has all of it, and a peer written
//! by hand that says what the engine tells and gives it.

use bolttorrent_core::{EncryptionMode, SeedState};

use super::*;

pub const PIECE: usize = 16384;

pub struct Pack {
    pub parent: PathBuf,
    pub torrent: PathBuf,
    pub hash: String,
    /// The torrent's bytes, one file after the other.
    pub data: Vec<u8>,
}

impl Pack {
    pub async fn make(root: &Path, files: &[(&str, usize)], tracker: &FakeTracker) -> Self {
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

    pub fn original(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.parent.join("Pack").join(rel)).unwrap()
    }

    pub fn piece(&self, index: usize) -> &[u8] {
        &self.data[index * PIECE..self.data.len().min((index + 1) * PIECE)]
    }

    /// Another client that has all of it, known to the tracker.
    pub async fn served(&self, tracker: &FakeTracker) -> Arc<Session> {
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

pub async fn started(cfg: &Config) -> Engine {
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

pub async fn seeding(engine: &Engine, hash: &str) {
    wait_until("seeding", 60, || {
        let r = row(engine, hash);
        r.state == SeedState::Seeding && r.finished
    })
    .await;
}

/// A peer written by hand: it asks for what it wants, also for what it was told is not there.
pub struct Peer {
    stream: TcpStream,
    /// The map of pieces it was given.
    pub have: Vec<u8>,
}

impl Peer {
    pub async fn connect(engine: &Engine, hash: &str) -> Self {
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

    pub fn has(&self, piece: usize) -> bool {
        self.have[piece / 8] & (0x80 >> (piece % 8)) != 0
    }

    /// The next message, None once the other side hung up.
    pub async fn next(&mut self) -> Option<(u8, Vec<u8>)> {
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
    pub async fn ask(&mut self, piece: usize, begin: usize, len: usize) -> Option<Vec<u8>> {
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
