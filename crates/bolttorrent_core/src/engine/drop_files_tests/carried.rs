//! Issue #34 beside issue #37: a download with files deleted from the disk goes into a copy of
//! the settings and comes out of it, on another computer or at home.

use super::*;

impl World {
    /// The record and the .torrent as a copy has them, brought into a list that has neither; the
    /// files are what `folder` has.
    async fn brought(&self, root: tempfile::TempDir, folder: &Path) -> Self {
        let copied = serde_json::to_string(&self.seed()).unwrap();
        let torrent = fs::read(self.root().join("Pack.torrent")).unwrap();
        let mut world = Self {
            layout: TorrentLayout::of(torrent.clone().into(), NameRules::Utf8).unwrap(),
            engine: Some(Self::engine_at(root.path())),
            dir: root,
            session: None,
            hash: self.hash.clone(),
            files: self.files.clone(),
        };
        // Of a torrent this list had once: nothing it says of the pieces is of use any more.
        let id: Id20 = self.hash.parse().unwrap();
        let saved = record::pieces_path(&world.sh().data_dir, id);
        fs::create_dir_all(saved.parent().unwrap()).unwrap();
        for stale in [saved.clone(), saved.with_extension("part")] {
            fs::write(stale, [0xF0]).unwrap();
        }
        let mut seed: Seed = serde_json::from_str(&copied).unwrap();
        seed.folder = folder.to_owned();
        let one = Returning::new(seed, torrent).unwrap();
        let done = world.engine().restore(vec![one]).await.unwrap();
        assert_eq!((done.added.len(), done.failed), (1, Vec::new()));
        assert!(!saved.exists() && !saved.with_extension("part").exists());
        let seed = world.seed();
        assert_eq!(seed.pause_reason, Some(PauseReason::Manual));
        assert_eq!(seed.only_files, Some(vec![0, 2]), "what was deleted stays not chosen");
        world.engine().set_paused(&world.hash, false).await.unwrap();
        world.open().await;
        world.settle().await;
        world
    }
}

/// On another computer, where the files went without the hidden folder: b is an ordinary file
/// that is not chosen, and the pieces its neighbours share with it are missing, not claimed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_another_computer_a_deleted_file_is_one_not_chosen() {
    let mut w = World::new(PACK).await;
    w.delete(&["b.bin"]).await.unwrap();
    let there = tempfile::tempdir().unwrap();
    let folder = there.path().join("Brought").join("Pack");
    fs::create_dir_all(&folder).unwrap();
    for rel in ["a.bin", "c.bin"] {
        fs::write(folder.join(rel), w.data(rel)).unwrap();
    }
    let mut there = w.brought(there, &folder).await;
    assert!(there.seed().deleted_files.is_empty());
    let row = &there.engine().files(&there.hash).unwrap()[1];
    assert!(!row.deleted && !row.included);
    let have = [false, false, false, true];
    there.sound(&have, &[]).await;
    assert!(!there.settle().await.stats().finished);
    assert!(there.seed().finished_unix.is_none(), "it lacks what was kept there");
    assert!(!there.side("b.bin").exists());
    there.no_record();
    there.close().await;
    w.close().await;
}

/// At home, the list lost and the folder as it was: what was kept of b is there, so it is still
/// deleted and its neighbours are whole. Under its own name again, it is an ordinary file.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_home_a_deleted_file_stays_deleted() {
    for back in [false, true] {
        let mut w = World::new(PACK).await;
        w.delete(&["b.bin"]).await.unwrap();
        if back {
            fs::write(w.home().join("b.bin"), w.data("b.bin")).unwrap();
        }
        let mut home = w.brought(tempfile::tempdir().unwrap(), &w.home()).await;
        assert_eq!(home.seed().deleted_files.contains_key(&1), !back);
        assert_eq!(home.engine().files(&home.hash).unwrap()[1].deleted, !back);
        let have = if back { [true; 4] } else { [true, false, true, true] };
        home.sound(&have, &["a.bin", "c.bin"]).await;
        assert!(home.settle().await.stats().finished);
        assert!(!home.engine().files(&home.hash).unwrap()[1].included);
        home.close().await;
        w.close().await;
    }
}

/// The ends a file made by hand names are not those of the torrent: they are not believed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn made_up_ends_are_not_believed() {
    let mut w = World::new(PACK).await;
    w.delete(&["b.bin"]).await.unwrap();
    let torrent = fs::read(w.root().join("Pack.torrent")).unwrap();
    let mut seed = w.seed();
    seed.deleted_files.insert(1, KeptEnds { head: 1, tail: 0 });
    seed.deleted_files.insert(77, KeptEnds { head: u64::MAX, tail: 9 });
    let root = tempfile::tempdir().unwrap();
    let engine = World::engine_at(root.path());
    let done = engine.restore(vec![Returning::new(seed, torrent).unwrap()]).await.unwrap();
    assert_eq!(done.added.len(), 1);
    assert!(engine.shared.seed(&w.hash).unwrap().deleted_files.is_empty());
    engine.shutdown().await;
    w.close().await;
}
