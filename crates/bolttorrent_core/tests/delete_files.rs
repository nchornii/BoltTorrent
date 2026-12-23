//! "Delete from disk" of chosen files of a download (issue #34) as the others in the swarm see
//! it: whoever was connected gets the smaller map of pieces, a piece that is gone is given to
//! nobody, the others are given whole, and a file chosen again downloads. On the loopback, in a
//! temporary folder.

mod common;

use bolttorrent_core::Source;
use common::{
    pack::{PIECE, Pack, Peer, seeding, started},
    *,
};
use librqbit::{AddTorrent, AddTorrentOptions, Session};
use std::time::Duration;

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
