//! End-to-end tests of a download whose files are in two folders for a while: files chosen
//! later download in the folder for incomplete downloads (issue #2), and finished files go to
//! the download's own folder one by one (issue #1). Everything runs on loopback, like
//! `pieces.rs`.

mod common;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use bolttorrent_core::{AddRequest, Config, Engine, EngineOptions, SeedState, Source};
use common::*;
use librqbit::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, Session, create_torrent,
    spawn_utils::BlockingSpawner,
};
use tokio::runtime::Handle;

async fn start(cfg: &Config) -> Engine {
    let engine = Engine::start(
        cfg.clone(),
        FakeProbe::new(&cfg.interface, true),
        Handle::current(),
    )
    .unwrap();
    wait_link(&engine).await;
    wait_until("Intake is up", 15, || engine.snapshot().intake_link.is_up()).await;
    engine
}

const PIECE: usize = 256 * 1024;

/// `Shows` with `a.bin` (two whole pieces: it shares none), `b.bin` and `c.bin`, which share
/// a piece.
async fn make_shows(root: &Path, tracker_url: &str) -> Release {
    let parent = root.join("shows-src");
    let dir = parent.join("Shows");
    std::fs::create_dir_all(&dir).unwrap();
    let mut files = Vec::new();
    for (i, (name, len)) in [("a.bin", 2 * PIECE), ("b.bin", 400_000), ("c.bin", 1_500_000)]
        .into_iter()
        .enumerate()
    {
        let data = noise(i as u64 + 21, len);
        std::fs::write(dir.join(name), &data).unwrap();
        files.push((PathBuf::from(name), data));
    }
    let created = create_torrent(
        &dir,
        CreateTorrentOptions {
            name: None,
            trackers: vec![tracker_url.to_owned()],
            piece_length: Some(PIECE as u32),
            ..Default::default()
        },
        &BlockingSpawner::new(2),
    )
    .await
    .unwrap();
    Release {
        parent,
        info_hash: created.as_info().info_hash.as_string(),
        torrent: created.as_bytes().unwrap().to_vec(),
        files,
    }
}

/// Seeds `release` from its own folder on 127.0.0.1 and tells the tracker about it.
async fn serve_shows(release: &Release, tracker: &FakeTracker) -> Arc<Session> {
    let session = Session::new_with_opts(release.parent.clone(), local_peer_options())
        .await
        .unwrap();
    let handle = session
        .add_torrent(
            AddTorrent::from_bytes(release.torrent.clone()),
            Some(AddTorrentOptions {
                overwrite: true,
                ..Default::default()
            }),
        )
        .await
        .unwrap()
        .into_handle()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(10), handle.wait_until_completed())
        .await
        .unwrap()
        .unwrap();
    tracker.set_peer(&release.info_hash, session.listen_addr().unwrap().port());
    session
}

fn data(release: &Release, name: &str) -> Vec<u8> {
    release
        .files
        .iter()
        .find(|(p, _)| p == Path::new(name))
        .unwrap()
        .1
        .clone()
}

/// Neither name of `name` in `dir`.
fn absent(dir: &Path, name: &str) -> bool {
    !dir.join(name).exists() && !dir.join(format!("{name}.!qB")).exists()
}

fn index(engine: &Engine, hash: &str, name: &str) -> usize {
    engine
        .files(hash)
        .unwrap()
        .iter()
        .find(|f| f.path.last().map(String::as_str) == Some(name))
        .unwrap()
        .index
}

/// Issue #1: each finished file goes from the folder for incomplete downloads to the download's
/// own folder while the rest downloads. A piece shared by a file moved already and one still
/// downloading is read from both folders for another peer. At the end only the rest moves, and
/// the download seeds from its folder after a restart.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn finished_files_go_to_their_folder_one_by_one() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let release = make_shows(tmp.path(), &tracker.url()).await;
    let torrent = tmp.path().join("Shows.torrent");
    std::fs::write(&torrent, &release.torrent).unwrap();
    let source = serve_shows(&release, &tracker).await;
    let cfg = test_config(tmp.path());
    let engine = start(&cfg).await;
    let incomplete = tmp.path().join("incomplete");
    engine
        .set_disk_options(false, Some(incomplete.clone()), true, true)
        .await
        .unwrap();
    assert!(engine.snapshot().settings.move_completed_files);
    let done = tmp.path().join("done");
    let hash = engine
        .add_request(AddRequest {
            start_paused: true,
            ..intake(Source::File(torrent.clone()), done.clone())
        })
        .await
        .unwrap();
    engine.set_sequential(&hash, true).await.unwrap();
    engine
        .set_torrent_limits(&hash, None, Some(128), None)
        .await
        .unwrap();
    engine.set_paused(&hash, false).await.unwrap();
    let (home, apart) = (done.join("Shows"), incomplete.join("Shows"));
    // The files are there before the list is saved and shown: both are waited for.
    wait_until("a.bin and b.bin moved while c.bin downloads", 40, || {
        let r = row(&engine, &hash);
        !r.finished
            && home.join("a.bin").exists()
            && home.join("b.bin").exists()
            && r.apart_folder.as_deref() == Some(home.as_path())
    })
    .await;
    // Nearly stopped: another peer reads what it has.
    engine
        .set_torrent_limits(&hash, None, Some(1), None)
        .await
        .unwrap();
    let r = row(&engine, &hash);
    assert!(!r.finished);
    assert_eq!(r.folder, apart);
    assert_eq!(r.apart_folder.as_deref(), Some(home.as_path()));
    assert!(absent(&apart, "a.bin") && absent(&apart, "b.bin"));
    assert!(apart.join("c.bin.!qB").exists());
    assert!(absent(&home, "c.bin"));
    for name in ["a.bin", "b.bin"] {
        assert_eq!(std::fs::read(home.join(name)).unwrap(), data(&release, name), "{name}");
    }

    // b.bin's last piece is c.bin's first: sent from both folders, checked by the other peer.
    let b = index(&engine, &hash, "b.bin");
    let shows = SingleTorrent {
        source_file: PathBuf::new(),
        torrent_file: torrent.clone(),
        hash: hash.clone(),
        len: 0,
    };
    let (fetcher, handle) = start_fetch(&engine, &shows, tmp.path().join("fetch")).await;
    wait_until("the other peer has b.bin", 30, || {
        handle.stats().file_progress.get(b) == Some(&400_000)
    })
    .await;
    fetcher.stop().await;

    engine
        .set_torrent_limits(&hash, None, None, None)
        .await
        .unwrap();
    // The folder the rest left goes after the list is saved and shown: waited for too.
    wait_until("finished, and the rest moved", 40, || {
        let r = row(&engine, &hash);
        r.finished && r.folder == home && r.apart_folder.is_none() && r.final_folder.is_none() && !apart.exists()
    })
    .await;
    for name in ["a.bin", "b.bin", "c.bin"] {
        assert_eq!(std::fs::read(home.join(name)).unwrap(), data(&release, name), "{name}");
    }
    assert!(incomplete.exists());

    engine.shutdown().await;
    let engine = start(&cfg).await;
    wait_until("seeding from its folder after a restart", 20, || {
        row(&engine, &hash).state == SeedState::Seeding
    })
    .await;
    engine.shutdown().await;
    source.stop().await;
}

/// Issue #2: files chosen later in a finished download in its own folder download in the folder
/// for incomplete downloads, survive a restart there and come into the download's folder when
/// it is finished. The file it had never leaves its place. A piece the new file shares with one
/// nobody chose is written into both folders.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_chosen_later_download_apart_and_come_home() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let release = make_shows(tmp.path(), &tracker.url()).await;
    let torrent = tmp.path().join("Shows.torrent");
    std::fs::write(&torrent, &release.torrent).unwrap();
    let source = serve_shows(&release, &tracker).await;
    let cfg = test_config(tmp.path());
    let engine = start(&cfg).await;
    let preview = engine
        .preview(Source::File(torrent.clone()), None)
        .await
        .unwrap();
    let at = |name: &str| {
        let file = preview.files.iter().find(|f| f.path.last().map(String::as_str) == Some(name));
        file.unwrap().index
    };
    let (a, b) = (at("a.bin"), at("b.bin"));
    let hash = engine
        .add_request(AddRequest {
            only_files: Some(vec![a]),
            ..intake(Source::File(torrent), tmp.path().join("dl"))
        })
        .await
        .unwrap();
    wait_until("a.bin downloaded", 30, || row(&engine, &hash).finished).await;
    let home = tmp.path().join("dl").join("Shows");
    assert_eq!(std::fs::read(home.join("a.bin")).unwrap(), data(&release, "a.bin"));
    assert!(absent(&home, "b.bin"), "a.bin shares no piece with it");

    let incomplete = tmp.path().join("incomplete");
    engine
        .set_disk_options(false, Some(incomplete.clone()), true, false)
        .await
        .unwrap();
    engine
        .set_torrent_limits(&hash, None, Some(64), None)
        .await
        .unwrap();
    engine.set_only_files(&hash, vec![a, b]).await.unwrap();
    let apart = incomplete.join("Shows");
    wait_until("b.bin downloads apart", 20, || {
        row(&engine, &hash).progress_bytes > 2 * PIECE as u64 && apart.join("b.bin.!qB").exists()
    })
    .await;
    assert_eq!(row(&engine, &hash).apart_folder.as_deref(), Some(apart.as_path()));
    assert!(absent(&home, "b.bin") && absent(&apart, "a.bin"));

    // Stopped while it downloads there: found there again.
    engine.shutdown().await;
    assert!(apart.join("b.bin.!qB").exists());
    let engine = start(&cfg).await;
    engine
        .set_torrent_limits(&hash, None, None, None)
        .await
        .unwrap();
    // The list is saved and shown before the folder it emptied goes: both are waited for.
    wait_until("finished, every file in its folder, nothing left in the folder for incomplete downloads", 40, || {
        let r = row(&engine, &hash);
        r.finished && r.apart_folder.is_none() && home.join("b.bin").exists() && !apart.exists()
    })
    .await;
    assert_eq!(std::fs::read(home.join("b.bin")).unwrap(), data(&release, "b.bin"));
    assert_eq!(std::fs::read(home.join("a.bin")).unwrap(), data(&release, "a.bin"));
    assert!(incomplete.exists());
    assert!(!absent(&home, "c.bin"), "the file nobody chose got the shared piece at home");

    engine.shutdown().await;
    let engine = start(&cfg).await;
    wait_until("seeding from its folder", 20, || {
        row(&engine, &hash).state == SeedState::Seeding
    })
    .await;
    engine.shutdown().await;
    source.stop().await;
}

/// Review of #1: with a folder for completed downloads set for every download, each finished
/// file goes straight there, never through the download's own folder first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn finished_files_go_straight_to_the_folder_for_completed_downloads() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let release = make_shows(tmp.path(), &tracker.url()).await;
    let torrent = tmp.path().join("Shows.torrent");
    std::fs::write(&torrent, &release.torrent).unwrap();
    let source = serve_shows(&release, &tracker).await;
    let cfg = test_config(tmp.path());
    let engine = start(&cfg).await;
    let finished = tmp.path().join("finished");
    engine
        .set_engine_options(EngineOptions {
            move_completed_to: Some(finished.clone()),
            ..Default::default()
        })
        .await
        .unwrap();
    let incomplete = tmp.path().join("incomplete");
    engine
        .set_disk_options(false, Some(incomplete.clone()), true, true)
        .await
        .unwrap();
    let done = tmp.path().join("done");
    let hash = engine
        .add_request(AddRequest {
            start_paused: true,
            ..intake(Source::File(torrent.clone()), done.clone())
        })
        .await
        .unwrap();
    engine.set_sequential(&hash, true).await.unwrap();
    engine
        .set_torrent_limits(&hash, None, Some(128), None)
        .await
        .unwrap();
    engine.set_paused(&hash, false).await.unwrap();
    let (home, apart, last) = (done.join("Shows"), incomplete.join("Shows"), finished.join("Shows"));
    // The file is there before the list is saved and shown: both are waited for.
    wait_until("a.bin moved straight to the folder for completed downloads", 40, || {
        let r = row(&engine, &hash);
        !r.finished && last.join("a.bin").exists() && r.apart_folder.as_deref() == Some(last.as_path())
    })
    .await;
    assert!(!home.exists(), "never through its own folder");
    engine
        .set_torrent_limits(&hash, None, None, None)
        .await
        .unwrap();
    // The folder the rest left goes after the list is saved and shown: waited for too.
    wait_until("finished, every file in the folder for completed downloads", 40, || {
        let r = row(&engine, &hash);
        r.finished && r.folder == last && r.apart_folder.is_none() && r.final_folder.is_none() && !apart.exists()
    })
    .await;
    for name in ["a.bin", "b.bin", "c.bin"] {
        assert_eq!(std::fs::read(last.join(name)).unwrap(), data(&release, name), "{name}");
    }
    assert!(!home.exists());
    engine.shutdown().await;
    source.stop().await;
}
