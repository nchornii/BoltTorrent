//! See `recheck.rs`: what a check the user asks for makes of the pieces chosen files share with a
//! file left out that is gone (issue #54). a | b b b | c of `PACK`, b left out.

use std::fs;

use super::{
    super::drop_files::tests::{PACK, World},
    *,
};

/// c's bytes in the piece it shares with b.
const SHARED: usize = 3 * 16384 - 45_000;

/// Everything was downloaded, then b was left out and went, and the download is complete.
async fn without_b() -> World {
    let mut w = World::new(PACK).await;
    w.engine().set_only_files(&w.hash, vec![0, 2]).await.unwrap();
    w.close().await;
    fs::remove_file(w.home().join("b.bin")).unwrap();
    w.open().await;
    assert_eq!(w.have().await, [false, false, false, true]);
    assert!(w.settle().await.stats().finished);
    w
}

async fn is_finished_after_a_check(w: &World) -> bool {
    w.engine().recheck(&w.hash).await.unwrap();
    w.settle().await.stats().finished
}

/// A small file of zeros (the power went) lies wholly in a piece that cannot be put together, and the
/// part of a larger one does: neither is called whole by a check of every file. Nor is it at the next
/// start, where nothing is read.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_calls_no_damaged_file_whole() {
    for (name, damaged) in [("a.bin", 0..5000), ("c.bin", 0..SHARED)] {
        let mut w = without_b().await;
        let mut data = w.data(name).to_vec();
        data[damaged].fill(0);
        fs::write(w.home().join(name), &data).unwrap();
        assert!(!is_finished_after_a_check(&w).await, "{name}");
        w.reopen().await;
        assert!(!w.settle().await.stats().finished, "{name}");
        assert!(fs::read(w.home().join(name)).unwrap() == data);
        w.close().await;
    }
}

/// The pieces c and a share with b were never here. Marked complete by hand the download is so, until
/// the user has every file read: nothing said by hand is left after that.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_replaces_what_was_marked_by_hand() {
    let mut w = World::new(PACK).await;
    fs::remove_file(w.home().join("b.bin")).unwrap();
    let mut c = w.data("c.bin").to_vec();
    c[..SHARED].fill(0);
    fs::write(w.home().join("c.bin"), &c).unwrap();
    w.sh().edit_seed(&w.hash, |s| {
        s.only_files = Some(vec![0, 2]);
        s.finished_unix = None;
        Ok(())
    })
    .unwrap();
    w.sh().forget_pieces(Kind::Intake, &w.hash).await.unwrap();
    w.reopen().await;
    assert!(!w.settle().await.stats().finished);
    let marked = w.engine().mark_complete(vec![w.hash.clone()], true).await.unwrap();
    assert!(marked.failed.is_empty(), "{:?}", marked.failed);
    assert!(w.settle().await.stats().finished);
    w.reopen().await;
    assert!(w.settle().await.stats().finished, "the user's word holds over a restart");

    assert!(!is_finished_after_a_check(&w).await);
    assert!(!w.seed().marked_complete);
    w.reopen().await;
    assert!(!w.settle().await.stats().finished);
    w.close().await;
}

/// Issue #62: all that is missing may be on the disk, and nobody is asked for it before that is known. Such
/// a download takes no place from one that downloads, and nobody is told that it stands still.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_download_that_looks_on_the_disk_first_takes_no_place() {
    let mut w = World::new(PACK).await;
    w.sh().edit_seed(&w.hash, |s| {
        s.only_files = Some(vec![0, 2]);
        s.finished_unix = None;
        Ok(())
    })
    .unwrap();
    w.sh().store.lock().settings.max_active_downloads = 0;
    w.close().await;
    // As 2.7 leaves it when it was marked complete: c's own piece, none that is shared with b.
    let id = Id20::from_str(&w.hash).unwrap();
    let map = w.root().join("state/session-intake").join(format!("{id:?}.bitv"));
    fs::write(&map, [0b0001_0000]).unwrap();
    let _ = fs::remove_file(map.with_extension("border"));
    w.open().await;
    let session = w.sh().session(Kind::Intake).unwrap();
    session.hold_quiet_reads(true);
    let handle = w.settle().await;
    w.tick().await;
    assert!(handle.waits_for_its_own_reads());
    assert_eq!((w.seed().paused, handle.is_paused(), handle.stats().finished), (false, false, false));
    session.hold_quiet_reads(false);
    w.have_in_time(&[true, false, true, true]).await;
    assert!(handle.stats().finished && !handle.waits_for_its_own_reads());
    drop((handle, session));
    w.close().await;
}

/// A small file that lies in one piece with a file left out has no piece of its own. Marked complete it is
/// whole all the same, whether the other one is there or not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_without_a_piece_of_its_own_is_marked_complete() {
    for has_b in [false, true] {
        let mut w = World::new(PACK).await;
        w.sh().edit_seed(&w.hash, |s| {
            s.only_files = Some(vec![0]);
            s.finished_unix = None;
            Ok(())
        })
        .unwrap();
        w.close().await;
        let id = Id20::from_str(&w.hash).unwrap();
        let map = w.root().join("state/session-intake").join(format!("{id:?}.bitv"));
        fs::write(&map, [0]).unwrap();
        let _ = fs::remove_file(map.with_extension("border"));
        if !has_b {
            fs::remove_file(w.home().join("b.bin")).unwrap();
        }
        w.open().await;
        w.sh().session(Kind::Intake).unwrap().hold_quiet_reads(true);
        assert!(!w.settle().await.stats().finished);
        let marked = w.engine().mark_complete(vec![w.hash.clone()], true).await.unwrap();
        assert!(marked.failed.is_empty(), "{:?}", marked.failed);
        assert!(w.settle().await.stats().finished);
        assert_eq!(w.have().await, [false; 4]);
        w.sh().session(Kind::Intake).unwrap().hold_quiet_reads(false);
        w.have_in_time(&[has_b, false, false, false]).await;
        w.reopen().await;
        assert!(w.settle().await.stats().finished);
        w.close().await;
    }
}
