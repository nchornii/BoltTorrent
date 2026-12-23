//! The folder for parts of files left out (issue #55) as the others in the swarm see it. On the
//! loopback, in temporary folders.

mod common;

use std::{path::PathBuf, time::Duration};

use bolttorrent_core::{AddRequest, Engine, Source};
use common::{
    pack::{PIECE, Pack, Peer, seeding, started},
    *,
};

/// a in the pieces 0-2, b in 2-5, c in 5-9; a and c are chosen.
const FILES: [(&str, usize); 3] = [("a.bin", 40_000), ("b.bin", 50_000), ("c.bin", 60_000)];
/// The parts of b in the pieces 2 and 5.
const HEAD: usize = 3 * PIECE - 40_000;
const TAIL: usize = 90_000 - 5 * PIECE;

async fn map(engine: &Engine, hash: &str) -> Vec<usize> {
    let peer = Peer::connect(engine, hash).await;
    (0..10).filter(|p| peer.has(*p)).collect()
}

fn names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A download with the option on: its folder has the chosen files and no other, the shared pieces
/// are checked and given like any, over a restart and a move. Chosen later, the file takes its
/// parts along and only its own pieces are downloaded. Removed, nothing is left of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_chosen_files_are_in_the_folder() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let pack = Pack::make(tmp.path(), &FILES, &tracker).await;
    let source = pack.served(&tracker).await;
    let cfg = test_config(tmp.path());
    let mut engine = started(&cfg).await;
    let parts = tmp.path().join("Parts");
    engine.set_parts_folder(Some(parts.clone())).await.unwrap();
    assert!(parts.is_dir(), "it is made at once");
    let request = || AddRequest {
        only_files: Some(vec![0, 2]),
        ..intake(Source::File(pack.torrent.clone()), tmp.path().join("dl"))
    };
    let hash = engine.add_request(request()).await.unwrap();
    let part = parts.join(&hash).join("1.part");
    let mut home: PathBuf = tmp.path().join("dl").join("Pack");
    for round in 0..3 {
        match round {
            1 => {
                engine.shutdown().await;
                engine = started(&cfg).await;
            }
            2 => {
                let to = tmp.path().join("moved");
                engine.move_storage(&hash, to.clone()).await.unwrap();
                home = to.join("Pack");
            }
            _ => {}
        }
        seeding(&engine, &hash).await;
        assert_eq!(names(&home), ["a.bin", "c.bin"], "round {round}");
        assert_eq!(std::fs::metadata(&part).unwrap().len(), (HEAD + TAIL) as u64);
        let mut peer = Peer::connect(&engine, &hash).await;
        assert!((0..10).all(|p| peer.has(p) != [3, 4].contains(&p)), "round {round}");
        for piece in [2, 5] {
            assert_eq!(peer.ask(piece, 0, PIECE).await.unwrap(), pack.piece(piece));
        }
    }
    let before = row(&engine, &hash).downloaded_bytes;
    engine.set_only_files(&hash, vec![0, 1, 2]).await.unwrap();
    wait_until("all of b", 60, || engine.files(&hash).unwrap()[1].have_bytes == 50_000).await;
    seeding(&engine, &hash).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(row(&engine, &hash).downloaded_bytes - before, 2 * PIECE as u64);
    assert_eq!(std::fs::read(home.join("b.bin")).unwrap(), pack.original("b.bin"));
    assert!(names(&parts).is_empty());
    engine.remove(&hash, true).await.unwrap();

    let hash = engine.add_request(request()).await.unwrap();
    seeding(&engine, &hash).await;
    assert!(part.exists());
    engine.remove(&hash, false).await.unwrap();
    wait_until("its parts are gone", 20, || names(&parts).is_empty()).await;
    engine.shutdown().await;
    source.stop().await;
}

/// The folder is gone while there is somebody with the pieces: they are asked of nobody until the
/// user has said where it is. An empty folder is an answer too: they are downloaded into it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_the_folder_nothing_is_downloaded_until_one_is_named() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let tracker = FakeTracker::start().await;
    let pack = Pack::make(tmp.path(), &FILES, &tracker).await;
    let source = pack.served(&tracker).await;
    let cfg = test_config(tmp.path());
    let engine = started(&cfg).await;
    let parts = tmp.path().join("Parts");
    engine.set_parts_folder(Some(parts.clone())).await.unwrap();
    let hash = engine
        .add_request(AddRequest {
            only_files: Some(vec![0, 2]),
            ..intake(Source::File(pack.torrent.clone()), tmp.path().join("dl"))
        })
        .await
        .unwrap();
    seeding(&engine, &hash).await;
    engine.shutdown().await;
    std::fs::remove_dir_all(&parts).unwrap();

    let engine = started(&cfg).await;
    seeding(&engine, &hash).await;
    wait_until("the window is told", 20, || engine.snapshot().parts_gone.is_some()).await;
    let said = engine.snapshot().parts_gone.clone().unwrap();
    assert_eq!((said.folder, said.torrents, said.pieces), (parts.clone(), 1, 2));
    assert_eq!(map(&engine, &hash).await, [0, 1, 6, 7, 8, 9]);
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(map(&engine, &hash).await, [0, 1, 6, 7, 8, 9], "nobody was asked for them");
    assert!(!parts.exists() && names(&tmp.path().join("dl/Pack")) == ["a.bin", "c.bin"]);

    let empty = tmp.path().join("New parts");
    engine.set_parts_folder(Some(empty.clone())).await.unwrap();
    wait_until("they are in the new folder", 60, || {
        std::fs::metadata(empty.join(&hash).join("1.part"))
            .is_ok_and(|m| m.len() == (HEAD + TAIL) as u64)
            && engine.files(&hash).unwrap()[1].have_bytes == (HEAD + TAIL) as u64
    })
    .await;
    seeding(&engine, &hash).await;
    assert_eq!(map(&engine, &hash).await, [0, 1, 2, 5, 6, 7, 8, 9]);
    wait_until("the message goes", 20, || engine.snapshot().parts_gone.is_none()).await;
    engine.shutdown().await;
    source.stop().await;
}
