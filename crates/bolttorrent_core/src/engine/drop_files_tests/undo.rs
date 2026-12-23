//! A download brought back after its removal (`undo.rs`), in a real session: the pieces it had
//! are the pieces it has, and nothing is read again that was confirmed in this run.

use super::*;

impl World {
    async fn remove(&self) {
        let gone = self.engine().remove_many(vec![self.hash.clone()], false, true).await.unwrap();
        assert_eq!((gone.done.len(), gone.failed.len()), (1, 0));
        assert!(torrent_handle(self.session.as_ref(), &self.hash).is_none());
    }

    async fn bring_back(&self) {
        let back = self.engine().bring_back(vec![self.hash.clone()]).await.unwrap();
        assert_eq!((back.done.len(), back.failed), (1, vec![]));
    }

    /// Whether its session would take its pieces as they are.
    fn trusted(&self) -> bool {
        self.sh().verified.lock().contains_key(&self.hash)
    }
}

/// Whole and checked: it is whole at once. A file written to meanwhile is not taken on trust.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_checked_download_comes_back_checked() {
    let w = World::new(PACK).await;
    assert!(w.trusted());
    let before = serde_json::to_value(w.seed()).unwrap();
    let checks = |w: &World| {
        w.engine().events().iter().filter(|e| e.kind == EventKind::CheckDone).count()
    };
    let told = checks(&w);
    w.remove().await;
    assert!(!w.trusted());
    // The files are the user's own.
    assert!(w.root().join("dl/Pack/a.bin").is_file());
    w.bring_back().await;
    assert!(w.trusted(), "no file was touched");
    let now = |w: &World| serde_json::to_value(w.seed()).unwrap();
    assert_eq!(w.have().await, vec![true; w.layout.pieces as usize]);
    assert_eq!(now(&w)["info_hash"], before["info_hash"]);
    assert_eq!(now(&w)["finished_unix"], before["finished_unix"]);
    assert_eq!(checks(&w), told, "nothing was read, nothing is told");

    // Damaged in between, with a time of its own: a check finds it.
    w.remove().await;
    let path = w.root().join("dl/Pack/b.bin");
    let mut bytes = fs::read(&path).unwrap();
    bytes[20_000] ^= 0xFF;
    fs::write(&path, bytes).unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(60);
    fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
    w.bring_back().await;
    assert!(!w.trusted());
    w.settle().await;
    assert_eq!(checks(&w), told + 1);
}

/// An unfinished one keeps the pieces it has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unfinished_download_keeps_its_pieces() {
    let mut w = World::listed(PACK, Make::default()).await;
    let folder = w.folder();
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("a.bin"), w.data("a.bin")).unwrap();
    let mut b = w.data("b.bin").to_vec();
    b[30_000..].fill(0);
    fs::write(folder.join("b.bin"), b).unwrap();
    w.open().await;
    let have = w.have().await;
    assert!(have.contains(&true) && have.contains(&false), "{have:?}");
    w.remove().await;
    w.bring_back().await;
    assert_eq!(w.have().await, have);
    assert_eq!(w.true_pieces(), have);
}

/// With a file deleted from the disk (issue #34), what was kept of its ends stays until the
/// torrent is gone for good, by its time or by the program's end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_ends_of_deleted_files_wait_with_it() {
    let mut w = World::new(PACK).await;
    w.delete(&["b.bin"]).await.unwrap();
    let have = w.have().await;
    let side = w.side("b.bin");
    assert!(side.is_file());
    w.remove().await;
    assert!(side.is_file());
    w.bring_back().await;
    assert_eq!(w.have().await, have);
    assert_eq!(w.true_pieces(), have);
    // Removed, and the program ends.
    w.remove().await;
    w.close().await;
    let engine = offline(w.root());
    assert!(!side.exists(), "swept at the start");
    assert!(engine.shared.seed(&w.hash).is_err());
    assert!(w.root().join("dl/Pack/a.bin").is_file());
}

/// Removed, and put back from a copy of the settings instead: what was kept of the removal is let go
/// of then, but for the ends of the files that are deleted in the copy too. They stay with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restored_download_keeps_the_ends_of_its_deleted_files() {
    let five = [("a.bin", 5000), ("b.bin", 40000), ("c.bin", 9000), ("d.bin", 40000), ("e.bin", 9000)];
    let w = World::new(&five).await;
    w.delete(&["b.bin"]).await.unwrap();
    let torrent = fs::read(w.root().join("Pack.torrent")).unwrap();
    let copy = w.seed();
    let side = w.side("b.bin");
    // Deleted after the copy was made. The first deletion may still be checking the ends it kept.
    w.settle().await;
    w.delete(&["d.bin"]).await.unwrap();
    let later = w.side("d.bin");
    assert!(side.is_file() && later.is_file());
    w.remove().await;
    let one = crate::engine::carry::Returning::new(copy, torrent).unwrap();
    let done = w.engine().restore(vec![one]).await.unwrap();
    assert_eq!((done.added.len(), done.failed), (1, vec![]));
    assert!(w.sh().kept.lock().is_empty(), "nothing is left to end ten minutes later");
    for _ in 0..100 {
        if !later.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(side.is_file() && !later.exists());
    assert_eq!(w.seed().deleted_files.len(), 1);
}
