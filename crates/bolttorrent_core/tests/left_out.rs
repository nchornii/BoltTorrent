//! The pieces that chosen files share with files left out (issue #54), as qBittorrent leaves them:
//! in its folder `.unwanted`, or not at all. On the loopback, in temporary folders.

mod common;

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use bolttorrent_core::{
    AddRequest, Engine, EventKind, Source,
    qb_import::{self, GlobalLimits},
};
use common::{
    pack::{PIECE, Pack, Peer, seeding, started},
    *,
};

/// a in the pieces 0-2, b in 2-5, c in 5-9; a and c are chosen.
const FILES: [(&str, usize); 3] = [("a.bin", 40_000), ("b.bin", 50_000), ("c.bin", 60_000)];
/// The parts of b in the pieces 2 and 5.
const HEAD: usize = 3 * PIECE - 40_000;
const TAIL: usize = 90_000 - 5 * PIECE;

struct Qb {
    pack: Pack,
    /// Where qBittorrent has the torrent's own folder.
    folder: PathBuf,
    backup: PathBuf,
}

impl Qb {
    /// a and c whole in `Pack`, and qBittorrent's record: every piece but the two that are b's own.
    async fn new(root: &Path, tracker: &FakeTracker) -> Self {
        let pack = Pack::make(root, &FILES, tracker).await;
        let folder = root.join("qb");
        std::fs::create_dir_all(folder.join("Pack")).unwrap();
        for name in ["a.bin", "c.bin"] {
            std::fs::write(folder.join("Pack").join(name), pack.original(name)).unwrap();
        }
        let backup = root.join("BT_backup");
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::copy(&pack.torrent, backup.join(format!("{}.torrent", pack.hash))).unwrap();
        let text = |s: &str| format!("{}:{s}", s.len()).into_bytes();
        let mut resume = b"d10:added_timei1700000000e12:auto_managedi1e14:completed_timei1700000100e\
            13:file_priorityli1ei0ei1ee12:file-versioni2e12:mapped_filesl"
            .to_vec();
        for name in ["Pack/a.bin", "Pack/.unwanted/b.bin.!qB", "Pack/c.bin"] {
            resume.extend(text(name));
        }
        resume.extend(b"e6:pausedi0e6:pieces2:\xe7\xc09:save_path");
        resume.extend(text(&folder.display().to_string()));
        resume.push(b'e');
        std::fs::write(backup.join(format!("{}.fastresume", pack.hash)), resume).unwrap();
        Self { pack, folder: folder.join("Pack"), backup }
    }

    /// What qBittorrent has of b: its ends, in a file of its whole length.
    fn ends_of_b(&self) -> Vec<u8> {
        let mut bytes = self.pack.original("b.bin");
        let len = bytes.len();
        bytes[HEAD..len - TAIL].fill(0);
        bytes
    }

    fn keep_apart(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let dir = self.folder.join(".unwanted");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), bytes).unwrap();
        dir.join(name)
    }

    fn request(&self) -> AddRequest {
        let found =
            qb_import::read(&self.backup, &self.pack.hash, GlobalLimits::default()).unwrap();
        assert!(!found.files_lost());
        AddRequest { source: Source::File(self.pack.torrent.clone()), ..found.request }
    }

    /// The files of the torrent's folder, but for those of `.unwanted`.
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n != ".unwanted")
            .collect();
        names.sort();
        names
    }

    fn written(&self) -> Vec<SystemTime> {
        let at = |name| std::fs::metadata(self.folder.join(name)).unwrap().modified().unwrap();
        ["a.bin", "c.bin"].into_iter().map(at).collect()
    }
}

async fn map(engine: &Engine, hash: &str) -> Vec<usize> {
    let peer = Peer::connect(engine, hash).await;
    (0..10).filter(|p| peer.has(*p)).collect()
}

fn downloads_done(engine: &Engine) -> usize {
    engine.events().iter().filter(|e| e.kind == EventKind::DownloadDone).count()
}

/// The parts lie in `.unwanted`: they are read there. Nothing is downloaded, made or moved, the
/// pieces are given to others, and a restart changes nothing. Chosen later, the file takes its own
/// place, and only what it lacks is downloaded.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_qbittorrent_keeps_apart_is_used_where_it_is() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let qb = Qb::new(tmp.path(), &tracker).await;
    let ends = qb.ends_of_b();
    let apart = qb.keep_apart("b.bin.!qB", &ends);
    let written = std::fs::metadata(&apart).unwrap().modified().unwrap();
    let cfg = test_config(tmp.path());
    let mut engine = started(&cfg).await;
    let hash = engine.add_request(qb.request()).await.unwrap();
    for round in 0..2 {
        if round == 1 {
            engine = started_again(&engine, &cfg).await;
        }
        seeding(&engine, &hash).await;
        assert_eq!(row(&engine, &hash).downloaded_bytes, 0);
        let mut peer = Peer::connect(&engine, &hash).await;
        assert!((0..10).all(|p| peer.has(p) != [3, 4].contains(&p)));
        for piece in [2, 5] {
            assert_eq!(peer.ask(piece, 0, PIECE).await.unwrap(), qb.pack.piece(piece));
        }
        assert_eq!(qb.files(), ["a.bin", "c.bin"]);
        assert_eq!(std::fs::read(&apart).unwrap(), ends);
        assert_eq!(std::fs::metadata(&apart).unwrap().modified().unwrap(), written);
        assert_eq!(downloads_done(&engine), 0);
    }

    let source = qb.pack.served(&tracker).await;
    let engine = started_again(&engine, &cfg).await;
    seeding(&engine, &hash).await;
    engine.set_only_files(&hash, vec![0, 1, 2]).await.unwrap();
    wait_until("all of b under its own name", 60, || {
        engine.files(&hash).unwrap()[1].have_bytes == 50_000 && qb.folder.join("b.bin").exists()
    })
    .await;
    seeding(&engine, &hash).await;
    assert_eq!(std::fs::read(qb.folder.join("b.bin")).unwrap(), qb.pack.original("b.bin"));
    assert_eq!(qb.files(), ["a.bin", "b.bin", "c.bin"]);
    assert!(!qb.folder.join(".unwanted").exists(), "nothing is left in it");
    // Its own two pieces and no other. The counters are looked at every second.
    wait_until("the two pieces are counted", 10, || row(&engine, &hash).downloaded_bytes > 0).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(row(&engine, &hash).downloaded_bytes, 2 * PIECE as u64);
    engine.shutdown().await;
    source.stop().await;
}

/// `engine` is stopped, and another one of the same data runs.
async fn started_again(engine: &Engine, cfg: &bolttorrent_core::Config) -> Engine {
    engine.shutdown().await;
    started(cfg).await
}

/// The parts are gone, as in most of the reporter's torrents. It was complete in qBittorrent and is
/// complete here: nobody is told of the two pieces, the tracker hears that nothing is left, and a
/// restart changes nothing. When somebody has them they come, and not a byte of the chosen files is
/// written.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_the_parts_it_is_complete_and_takes_them_from_whoever_has_them() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let qb = Qb::new(tmp.path(), &tracker).await;
    let written = qb.written();
    let cfg = test_config(tmp.path());
    let mut engine = started(&cfg).await;
    let hash = engine.add_request(qb.request()).await.unwrap();
    for round in 0..2 {
        if round == 1 {
            engine = started_again(&engine, &cfg).await;
        }
        seeding(&engine, &hash).await;
        let r = row(&engine, &hash);
        assert_eq!((r.downloaded_bytes, r.finished_unix), (0, Some(1_700_000_100)));
        assert_eq!(r.progress_bytes, r.selected_bytes);
        assert_eq!(map(&engine, &hash).await, [0, 1, 6, 7, 8, 9], "round {round}");
        assert_eq!(qb.files(), ["a.bin", "c.bin"]);
    }
    let told = tracker.announces_for(&hash);
    assert!(!told.is_empty() && told.iter().all(|a| a.left == 0), "{told:?}");

    let source = qb.pack.served(&tracker).await;
    wait_until("the two pieces", 60, || {
        engine.files(&hash).unwrap()[1].have_bytes == (HEAD + TAIL) as u64
    })
    .await;
    assert_eq!(map(&engine, &hash).await, [0, 1, 2, 5, 6, 7, 8, 9]);
    assert_eq!(std::fs::read(qb.folder.join("b.bin")).unwrap(), qb.ends_of_b());
    assert_eq!(qb.written(), written, "the chosen files were not written to");
    assert_eq!(downloads_done(&engine), 0, "it was complete all the time");
    let r = row(&engine, &hash);
    assert!(r.finished && r.finished_unix == Some(1_700_000_100));
    engine.shutdown().await;
    source.stop().await;
}

/// What the newest check is told as.
fn last_check(engine: &Engine) -> Option<String> {
    let events = engine.events();
    let check = events.iter().find(|e| e.kind == EventKind::CheckDone)?;
    Some(check.text.clone())
}

/// Every file is read because the user asks for it, and nobody can tell whether the two parts of the
/// chosen files are right: the torrent is not called complete then, and the event says why. They were
/// right, so the pieces come and nothing is written over them. Once a piece was whole here its parts are
/// known for good: with the other file gone again, a check of every file finds the torrent complete.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_check_says_what_it_cannot_know() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let qb = Qb::new(tmp.path(), &tracker).await;
    let cfg = test_config(tmp.path());
    let engine = started(&cfg).await;
    let hash = engine.add_request(qb.request()).await.unwrap();
    seeding(&engine, &hash).await;
    engine.recheck(&hash).await.unwrap();
    wait_until("the check is told of", 60, || {
        last_check(&engine).is_some_and(|text| text.contains("could not be checked 2, because"))
    })
    .await;
    // The rows are published after the event.
    wait_until("the list says so", 10, || !row(&engine, &hash).finished).await;
    let r = row(&engine, &hash);
    assert_eq!(r.selected_bytes - r.progress_bytes, (40_000 - 2 * PIECE + 6 * PIECE - 90_000) as u64);
    assert_eq!(map(&engine, &hash).await, [0, 1, 6, 7, 8, 9]);

    let source = qb.pack.served(&tracker).await;
    seeding(&engine, &hash).await;
    assert_eq!(map(&engine, &hash).await, [0, 1, 2, 5, 6, 7, 8, 9]);
    // Their times say nothing here: finished a second time, they get the mark of the web.
    for name in ["a.bin", "c.bin"] {
        assert!(std::fs::read(qb.folder.join(name)).unwrap() == qb.pack.original(name), "{name}");
    }
    assert_eq!(std::fs::read(qb.folder.join("b.bin")).unwrap(), qb.ends_of_b());
    source.stop().await;
    let id: librqbit::Id20 = hash.parse().unwrap();
    let sums = cfg.data_dir.clone().unwrap().join("session-intake").join(format!("{id:?}.border"));
    wait_until("the sums of both pieces are saved", 60, || {
        let saved = std::fs::read_to_string(&sums).unwrap_or_default();
        saved.contains("\"2\":{") && saved.contains("\"5\":{")
    })
    .await;

    engine.shutdown().await;
    std::fs::remove_file(qb.folder.join("b.bin")).unwrap();
    let engine = started(&cfg).await;
    seeding(&engine, &hash).await;
    let before = engine.events().len();
    engine.recheck(&hash).await.unwrap();
    wait_until("checked again", 60, || engine.events().len() > before).await;
    assert_eq!(last_check(&engine).unwrap(), "File check complete");
    seeding(&engine, &hash).await;
    assert_eq!(map(&engine, &hash).await, [0, 1, 6, 7, 8, 9]);
    engine.shutdown().await;
}

/// A chosen file that really is damaged: the torrent is not complete, whatever is known of its
/// borders, and what it lacks is downloaded.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_damaged_chosen_file_is_found_and_mended() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let qb = Qb::new(tmp.path(), &tracker).await;
    let mut c = qb.pack.original("c.bin");
    // Its own first piece, which every sample reads, and its part of the one it shares.
    c[6 * PIECE - 90_000 + 700] ^= 0xff;
    c[10] ^= 0xff;
    std::fs::write(qb.folder.join("c.bin"), c).unwrap();
    let cfg = test_config(tmp.path());
    let engine = started(&cfg).await;
    let hash = engine.add_request(qb.request()).await.unwrap();
    wait_until("checked", 60, || {
        let r = row(&engine, &hash);
        engine.files(&hash).unwrap()[0].have_bytes == 2 * PIECE as u64 && !r.finished
    })
    .await;
    assert_eq!(map(&engine, &hash).await, [0, 1, 7, 8, 9]);
    let r = row(&engine, &hash);
    // Every file was read, and nobody knows either of the two parts to be right.
    assert_eq!(r.selected_bytes - r.progress_bytes, (40_000 - 2 * PIECE + 7 * PIECE - 90_000) as u64);
    let source = qb.pack.served(&tracker).await;
    seeding(&engine, &hash).await;
    for name in ["a.bin", "c.bin"] {
        assert_eq!(std::fs::read(qb.folder.join(name)).unwrap(), qb.pack.original(name));
    }
    engine.shutdown().await;
    source.stop().await;
}

/// A download 2.7 brought over: it lacks the two pieces, and has made a file at the place of the
/// one left out. With `.unwanted` there it is complete at the next start, and the second copy goes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_download_brought_over_before_finds_what_is_kept_apart() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let qb = Qb::new(tmp.path(), &tracker).await;
    let cfg = test_config(tmp.path());
    let engine = started(&cfg).await;
    let hash = engine
        .add_request(AddRequest {
            only_files: Some(vec![0, 2]),
            ..intake(Source::File(qb.pack.torrent.clone()), qb.folder.parent().unwrap().into())
        })
        .await
        .unwrap();
    wait_until("checked", 30, || engine.files(&hash).unwrap()[2].have_bytes > 40_000).await;
    assert!(!row(&engine, &hash).finished, "nobody knows whether the two parts were ever here");
    engine.shutdown().await;
    let copy = qb.folder.join("b.bin.!qB");
    std::fs::write(&copy, vec![0; 50_000]).unwrap();
    let apart = qb.keep_apart("b.bin.!qB", &qb.ends_of_b());

    for _ in 0..2 {
        let engine = started(&cfg).await;
        seeding(&engine, &hash).await;
        assert_eq!(row(&engine, &hash).downloaded_bytes, 0);
        assert_eq!(map(&engine, &hash).await, [0, 1, 2, 5, 6, 7, 8, 9]);
        assert!(!copy.exists() && apart.exists());
        assert_eq!(std::fs::read(&apart).unwrap(), qb.ends_of_b());
        engine.shutdown().await;
    }
}

/// Issue #62: the first start of 2.8 with a list of 2.7. A download whole in its chosen file, and of
/// the one left out there is `b.bin.!qB`, with no more in it than the piece the two share. 2.7 read all
/// of such a torrent at every start with "hash each piece before its first upload" on, and what waited
/// to be loaded waited for that. Its map is taken as it is, at this start and the next.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_of_2_7_is_not_read_again_for_a_short_file_left_out() {
    init_logs();
    for verify_on_upload in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let tracker = FakeTracker::start().await;
        let pack = Pack::make(tmp.path(), &FILES[..2], &tracker).await;
        let cfg = test_config(tmp.path());
        let data = cfg.data_dir();
        let folder = tmp.path().join("in").join("Pack");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.bin"), pack.original("a.bin")).unwrap();
        std::fs::write(folder.join("b.bin.!qB"), &pack.original("b.bin")[..HEAD]).unwrap();
        let torrent = data.join("torrents").join(format!("{}.torrent", pack.hash));
        std::fs::create_dir_all(torrent.parent().unwrap()).unwrap();
        std::fs::copy(&pack.torrent, &torrent).unwrap();
        let id: librqbit::Id20 = pack.hash.parse().unwrap();
        let map = data.join("session-intake").join(format!("{id:?}.bitv"));
        std::fs::create_dir_all(map.parent().unwrap()).unwrap();
        std::fs::write(&map, [0b1110_0000]).unwrap();
        // The record as 2.7 wrote it: none of the fields that came since.
        let list = serde_json::json!({
            "seeds": [{
                "info_hash": pack.hash, "name": "Pack", "total_bytes": 90_000, "folder": folder,
                "torrent_file": torrent, "added_unix": 1_700_000_000, "uploaded_total": 5,
                "paused": false, "kind": "intake", "only_files": [0], "queue_pos": 0,
                "downloaded_total": 49_152, "finished_unix": 1_700_000_100, "names": 1, "root": "own",
            }],
            "settings": {
                "intake_dht": false, "intake_lsd": false, "intake_upnp": false,
                "incomplete_ext": true, "upload_limit_kib": null,
                "behaviour": { "verify_on_upload": verify_on_upload },
            },
        });
        std::fs::write(data.join("seeds.json"), list.to_string()).unwrap();
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(&map).unwrap().set_modified(long_ago).unwrap();
        for start in 1..=2 {
            let engine = started(&cfg).await;
            seeding(&engine, &pack.hash).await;
            let made = std::fs::metadata(&map).unwrap().modified().unwrap();
            assert_eq!(made, long_ago, "start {start}: every piece was read, and the map made anew");
            let r = row(&engine, &pack.hash);
            assert_eq!((r.downloaded_bytes, r.finished_unix), (49_152, Some(1_700_000_100)));
            // Given to others, the piece they share too.
            let mut peer = Peer::connect(&engine, &pack.hash).await;
            assert_eq!(peer.ask(2, 0, PIECE).await.unwrap(), pack.piece(2));
            engine.shutdown().await;
        }
        assert_eq!(std::fs::metadata(folder.join("b.bin.!qB")).unwrap().len(), HEAD as u64);
    }
}

/// Nothing is known of the two parts and nobody has them: "Mark as complete" says that the chosen
/// files are whole, and takes the user's word for no more than that.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn marked_complete_without_the_file_left_out() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let qb = Qb::new(tmp.path(), &tracker).await;
    let engine = started(&test_config(tmp.path())).await;
    let hash = engine
        .add_request(AddRequest {
            only_files: Some(vec![0, 2]),
            ..intake(Source::File(qb.pack.torrent.clone()), qb.folder.parent().unwrap().into())
        })
        .await
        .unwrap();
    wait_until("checked", 30, || engine.files(&hash).unwrap()[2].have_bytes > 40_000).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!row(&engine, &hash).finished);
    let batch = engine.mark_complete(vec![hash.clone()], true).await.unwrap();
    assert!(batch.failed.is_empty(), "{:?}", batch.failed);
    seeding(&engine, &hash).await;
    let mut peer = Peer::connect(&engine, &hash).await;
    assert_eq!((0..10).filter(|p| peer.has(*p)).collect::<Vec<_>>(), [0, 1, 6, 7, 8, 9]);
    assert_eq!(peer.ask(6, 0, PIECE).await.unwrap(), qb.pack.piece(6));
    engine.shutdown().await;
}
