//! Issue #62: a list as 2.7 leaves it, of torrents that "Mark as complete" made complete. The pieces
//! chosen files share with files left out were taken out of the map by that, and all of them are on the
//! disk: the chosen part in the chosen file, the other one in BoltTorrent's own `name.!qB`. On the
//! loopback, in temporary folders.

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
};

use bolttorrent_core::{AddRequest, Engine, EventKind, SeedState, Source};
use common::{
    pack::{PIECE, Pack, Peer, seeding, started},
    *,
};

/// What the reporter found on his disk: the bytes there, the length of the file, the piece size.
const REPORTED: [(usize, usize, usize); 8] = [
    (15_820_908, 769_525_730, 16 << 20),
    (9_347_387, 300_317_863, 16 << 20),
    (458_217, 3_936_491_712, 8 << 20),
    (5_746_966, 1_933_309_649, 8 << 20),
    (3_907_226, 737_442_723, 16 << 20),
    (2_703_448, 2_069_133_144, 4 << 20),
    (714_425, 33_415_027, 4 << 20),
    (183_432, 290_303, 1 << 20),
];

fn id(hash: &str) -> librqbit::Id20 {
    hash.parse().unwrap()
}

fn state(data: &Path, hash: &str, end: &str) -> PathBuf {
    data.join("session-intake").join(format!("{:?}.{end}", id(hash)))
}

fn bits(pieces: usize, has: &[usize]) -> Vec<u8> {
    let mut map = vec![0; pieces.div_ceil(8)];
    has.iter().for_each(|p| map[p / 8] |= 0x80 >> (p % 8));
    map
}

/// The download as 2.7 saved it: this map and nothing else of its pieces, marked by hand or not any
/// more, and not complete, for want of the pieces the mark took away.
fn as_2_7_left_it(data: &Path, hash: &str, map: &[u8], marked: bool) {
    fs::write(state(data, hash, "bitv"), map).unwrap();
    let _ = fs::remove_file(state(data, hash, "border"));
    let list = data.join("seeds.json");
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&list).unwrap()).unwrap();
    let seeds = saved["seeds"].as_array_mut().unwrap();
    let seed = seeds.iter_mut().find(|s| s["info_hash"] == hash).unwrap().as_object_mut().unwrap();
    for new in ["looked_aside", "parts"] {
        seed.remove(new);
    }
    seed.insert("marked_complete".into(), marked.into());
    seed.insert("finished_unix".into(), serde_json::Value::Null);
    seed.insert("downloaded_total".into(), 1_000_000.into());
    fs::write(&list, serde_json::to_vec(&saved).unwrap()).unwrap();
}

async fn added(engine: &Engine, pack: &Pack, folder: &Path, chosen: &[usize]) {
    let request = AddRequest {
        only_files: Some(chosen.to_vec()),
        ..intake(Source::File(pack.torrent.clone()), folder.into())
    };
    engine.add_request(request).await.unwrap();
    wait_until("checked", 60, || row(engine, &pack.hash).progress_bytes > 0).await;
}

fn told(engine: &Engine, kind: EventKind) -> usize {
    engine.events().iter().filter(|e| e.kind == kind).count()
}

/// The table of the issue, a torrent of each row, and nobody else in the world has them. The shared piece
/// of each is read, one after the other, and with it the torrent is complete; and that stays so.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn marked_complete_by_2_7_nothing_is_missing_and_nothing_is_downloaded() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let cfg = test_config(tmp.path());
    let data = cfg.data_dir.clone().unwrap();
    let engine = started(&cfg).await;
    let mut packs = Vec::new();
    for (row, (there, length, piece)) in REPORTED.into_iter().enumerate() {
        // Smaller by as much as our pieces are.
        let scale = piece / PIECE;
        let head = there / scale;
        // What is after the part that is there is only a number.
        let length = (length / scale).min(300_000);
        let root = tmp.path().join(format!("{row}"));
        let pack = Pack::make(&root, &[("a.mkv", 3 * PIECE - head), ("b.zip", length)], &tracker).await;
        let folder = root.join("dl").join("Pack");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.mkv"), pack.original("a.mkv")).unwrap();
        fs::write(folder.join("b.zip.!qB"), &pack.original("b.zip")[..head]).unwrap();
        added(&engine, &pack, &root.join("dl"), &[0]).await;
        packs.push((pack, folder));
    }
    engine.shutdown().await;
    for (pack, _) in &packs {
        let pieces = pack.data.len().div_ceil(PIECE);
        as_2_7_left_it(&data, &pack.hash, &bits(pieces, &[0, 1]), true);
    }

    let engine = started(&cfg).await;
    for (pack, folder) in &packs {
        seeding(&engine, &pack.hash).await;
        assert!(engine.files(&pack.hash).unwrap()[1].have_bytes > 0);
        let r = row(&engine, &pack.hash);
        assert_eq!(r.progress_bytes, r.selected_bytes);
        assert_eq!(r.downloaded_bytes, 1_000_000, "nothing was downloaded");
        let mut peer = Peer::connect(&engine, &pack.hash).await;
        assert!((0..3).all(|p| peer.has(p)));
        assert_eq!(peer.ask(2, 0, PIECE).await.unwrap(), pack.piece(2));
        assert!(fs::read(folder.join("a.mkv")).unwrap() == pack.original("a.mkv"));
    }
    assert_eq!(told(&engine, EventKind::DownloadDone), 0, "it was not downloaded now");
    assert_eq!(told(&engine, EventKind::TorrentError), 0);
    engine.shutdown().await;
    let engine = started(&cfg).await;
    for (pack, _) in &packs {
        seeding(&engine, &pack.hash).await;
        // In the map now: here from the first moment, not read again.
        assert!(Peer::connect(&engine, &pack.hash).await.has(2));
    }
    engine.shutdown().await;
}

/// a, c, e and g are chosen. b has both parts it shares, with nothing between them; d ends after the
/// first; f has a damaged first one and was never written to at the other.
const MIXED: [(&str, usize); 7] = [
    ("a", 40_000),
    ("b", 50_000),
    ("c", 60_000),
    ("d", 50_000),
    ("e", 60_000),
    ("f", 200_000),
    ("g", 30_000),
];
/// The pieces chosen files have alone, and those they share: b's, d's, f's.
const OWN: [usize; 8] = [0, 1, 6, 7, 8, 13, 14, 29];
const SHARED: [usize; 6] = [2, 5, 9, 12, 15, 28];

fn mixed(pack: &Pack, folder: &Path) {
    use librqbit::storage::filesystem::OurFileExt as _;
    fs::create_dir_all(folder).unwrap();
    for name in ["a", "c", "e", "g"] {
        fs::write(folder.join(name), pack.original(name)).unwrap();
    }
    let sparse = |name: &str, parts: &[(usize, &[u8])]| {
        let file = fs::File::create(folder.join(format!("{name}.!qB"))).unwrap();
        #[cfg(windows)]
        librqbit::storage::filesystem::mark_file_sparse(&file);
        file.set_len(pack.original(name).len() as u64).unwrap();
        for (at, bytes) in parts {
            file.pwrite_all(*at as u64, bytes).unwrap();
        }
    };
    let b = pack.original("b");
    let (head, tail) = (3 * PIECE - 40_000, 5 * PIECE - 40_000);
    sparse("b", &[(0, &b[..head]), (tail, &b[tail..])]);
    fs::write(folder.join("d.!qB"), &pack.original("d")[..10 * PIECE - 150_000]).unwrap();
    let mut f = pack.original("f")[..16 * PIECE - 260_000].to_vec();
    f[9] ^= 0xff;
    sparse("f", &[(0, &f)]);
}

/// The torrent is one of the many that only lack such pieces, and a seed waits for it. What is on the
/// disk is asked of nobody; what is not is downloaded, and the chosen files stay as they are. The
/// piece that was read in vain is not read at the next start.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_on_the_disk_is_asked_of_nobody() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let pack = Pack::make(tmp.path(), &MIXED, &tracker).await;
    let folder = tmp.path().join("dl").join("Pack");
    mixed(&pack, &folder);
    let cfg = test_config(tmp.path());
    let data = cfg.data_dir.clone().unwrap();
    let engine = started(&cfg).await;
    added(&engine, &pack, &tmp.path().join("dl"), &[0, 2, 4, 6]).await;
    engine.shutdown().await;
    as_2_7_left_it(&data, &pack.hash, &bits(30, &OWN), false);

    // Nobody has it yet: what is found first is what is here.
    let engine = started(&cfg).await;
    wait_until("three are found", 60, || {
        let peers = engine.files(&pack.hash).unwrap();
        peers[1].have_bytes == (3 * PIECE - 40_000 + 90_000 - 5 * PIECE) as u64 && peers[3].have_bytes > 0
    })
    .await;
    wait_until("what was read is noted", 60, || {
        fs::read_to_string(state(&data, &pack.hash, "border")).is_ok_and(|s| {
            // A Mac makes no hole in a file as small as this: the place never written to is read.
            s.contains("\"read\":[15]") || cfg!(target_os = "macos") && s.contains("\"read\":[15,28]")
        })
    })
    .await;
    let r = row(&engine, &pack.hash);
    assert_eq!((r.finished, r.state, r.downloaded_bytes), (false, SeedState::Downloading, 1_000_000));
    engine.shutdown().await;

    let source = pack.served(&tracker).await;
    let engine = started(&cfg).await;
    seeding(&engine, &pack.hash).await;
    wait_until("they are counted", 10, || row(&engine, &pack.hash).downloaded_bytes > 1_000_000).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let downloaded = row(&engine, &pack.hash).downloaded_bytes - 1_000_000;
    assert_eq!(downloaded, 3 * PIECE as u64, "the pieces 12, 15 and 28");
    let peer = Peer::connect(&engine, &pack.hash).await;
    assert!(OWN.iter().chain(&SHARED).all(|p| peer.has(*p)));
    for name in ["a", "c", "e", "g"] {
        assert!(fs::read(folder.join(name)).unwrap() == pack.original(name), "{name}");
    }
    engine.shutdown().await;
    source.stop().await;
}

/// "Mark as complete" itself. A torrent that has the shared pieces keeps them. One whose map lacks them
/// is complete at once, and those that are there are found, not taken for granted: nobody is told of a
/// piece that is not here, now or after the next start.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_mark_takes_away_nothing_that_is_there() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let pack = Pack::make(tmp.path(), &MIXED, &tracker).await;
    let folder = tmp.path().join("dl").join("Pack");
    mixed(&pack, &folder);
    let cfg = test_config(tmp.path());
    let data = cfg.data_dir.clone().unwrap();
    let mut engine = started(&cfg).await;
    added(&engine, &pack, &tmp.path().join("dl"), &[0, 2, 4, 6]).await;
    let mut here: Vec<usize> = OWN.into_iter().chain([2, 5, 9]).collect();
    here.sort_unstable();
    for has_shared in [true, false] {
        if !has_shared {
            engine.shutdown().await;
            as_2_7_left_it(&data, &pack.hash, &bits(30, &OWN), false);
            engine = started(&cfg).await;
            wait_until("it is in", 30, || row(&engine, &pack.hash).state == SeedState::Downloading).await;
        }
        assert!(!row(&engine, &pack.hash).finished);
        let marked = engine.mark_complete(vec![pack.hash.clone()], true).await.unwrap();
        assert!(marked.failed.is_empty(), "{:?}", marked.failed);
        seeding(&engine, &pack.hash).await;
        if has_shared {
            assert_eq!(map(&engine, &pack.hash).await, here, "they were here");
        }
        in_time(&engine, &pack.hash, &here).await;
        assert!(row(&engine, &pack.hash).finished);
        assert_eq!(told(&engine, EventKind::TorrentError), 0);
    }
    engine.shutdown().await;
    let engine = started(&cfg).await;
    seeding(&engine, &pack.hash).await;
    in_time(&engine, &pack.hash, &here).await;
    engine.shutdown().await;
}

async fn map(engine: &Engine, hash: &str) -> Vec<usize> {
    let peer = Peer::connect(engine, hash).await;
    (0..30).filter(|p| peer.has(*p)).collect()
}

/// They are read a second apart.
async fn in_time(engine: &Engine, hash: &str, pieces: &[usize]) {
    for _ in 0..100 {
        if map(engine, hash).await == pieces {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    assert_eq!(map(engine, hash).await, pieces);
}
