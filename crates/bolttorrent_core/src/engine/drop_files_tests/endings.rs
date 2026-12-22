//! Issue #34 beside issue #37: files are deleted, come back and are cut off half-way under an
//! ending of unfinished files the user chose, and under one that changes meanwhile.

use super::*;

/// Which pieces of `PACK` there are when b lacks the one that is its alone.
const HAVE: [bool; 4] = [true, false, true, true];

impl World {
    /// a and c whole, b without its middle and named `b.bin.part`: the ending was chosen after
    /// the download was added.
    async fn b_unfinished() -> Self {
        let mut w = Self::listed(PACK, Make::default()).await;
        w.put_all();
        let mut b = w.data("b.bin").to_vec();
        b[PIECE] ^= 1;
        fs::write(w.home().join("b.bin"), b).unwrap();
        w.choose(".part");
        w.open().await;
        assert_eq!(w.have().await, HAVE);
        w.names().await;
        assert_eq!(tree(&w.home()), ["a.bin", "b.bin.part", "c.bin"]);
        w
    }

    fn choose(&self, ending: &str) {
        let mut store = self.sh().store.lock();
        store.settings.incomplete_ext = true;
        store.settings.incomplete_suffix = ending.to_owned();
        store.save().unwrap();
    }

    /// The look at the names a tick takes.
    async fn names(&self) {
        let sh = self.sh();
        let _guard = sh.op_lock.lock().await;
        sh.sync_disk_names(self.session.as_ref());
    }

    fn endings(&self) -> (Option<String>, Vec<String>) {
        let seed = self.seed();
        (seed.incomplete_suffix, seed.suffixes_before)
    }

    fn side_name(&self) -> String {
        format!(".bolttorrent/{}-1.kept", &self.hash[..16])
    }
}

fn ending(now: &str, before: &[&str]) -> (Option<String>, Vec<String>) {
    let now = (now != ".!qB").then(|| now.to_owned());
    (now, before.iter().map(|&e| e.to_owned()).collect())
}

/// Deleted under the chosen ending, and chosen again under it. The small file has one name: an
/// ending chosen meanwhile renames the unfinished files beside it, never it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_with_a_chosen_ending_goes_and_comes_back() {
    let mut w = World::b_unfinished().await;
    assert_eq!(w.endings(), ending(".part", &[]));
    w.delete(&["b.bin"]).await.unwrap();
    let left = [".bolttorrent/".to_owned(), w.side_name(), "a.bin".into(), "c.bin".into()];
    assert_eq!(tree(&w.home()), left);
    w.sound(&HAVE, &["a.bin", "c.bin"]).await;

    // Every file still chosen is whole: there is no unfinished one to take another ending for.
    w.choose(".!bt");
    w.names().await;
    assert_eq!(w.endings(), ending(".part", &[]));
    assert_eq!(tree(&w.home()), left);

    w.engine().set_only_files(&w.hash, vec![0, 1, 2]).await.unwrap();
    assert_eq!(tree(&w.home()), ["a.bin", "b.bin.part", "c.bin"]);
    w.settle().await;
    w.names().await;
    assert_eq!(tree(&w.home()), ["a.bin", "b.bin.!bt", "c.bin"], "it is unfinished again");
    w.sound(&HAVE, &["a.bin", "c.bin"]).await;
    w.no_record();

    // Again, and somebody removes the download with its files: nothing of it stays.
    w.delete(&["b.bin"]).await.unwrap();
    assert_eq!(tree(&w.home()), left);
    w.reopen().await;
    w.sound(&HAVE, &["a.bin", "c.bin"]).await;
    w.engine().remove(&w.hash, true).await.unwrap();
    for _ in 0..200 {
        if tree(&w.home()).is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(tree(&w.home()), [""; 0]);
    w.close().await;
}

/// The ending changes while a file is deleted and another one is unfinished. The one deleted is
/// still known by the ending it went with: out of the Recycle Bin it comes back under that.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_ending_changes_while_a_file_is_deleted() {
    let mut w = World::listed(PACK, Make::default()).await;
    w.put_all();
    // c has only its first bytes, those of piece 2.
    fs::write(w.home().join("c.bin"), &w.data("c.bin")[..3 * PIECE - 45000]).unwrap();
    w.choose(".!qB");
    w.open().await;
    let have = [true, true, true, false];
    assert_eq!(w.have().await, have);
    w.names().await;
    assert_eq!(tree(&w.home()), ["a.bin", "b.bin", "c.bin.!qB"]);
    w.delete(&["b.bin"]).await.unwrap();
    let have = [true, false, true, false];
    let with = |c: &str| {
        [".bolttorrent/".to_owned(), w.side_name(), "a.bin".into(), c.to_owned()]
    };
    let (qb, part) = (with("c.bin.!qB"), with("c.bin.part"));
    assert_eq!(tree(&w.home()), qb);
    let kept = fs::read(w.side("b.bin")).unwrap();

    w.choose(".part");
    w.names().await;
    assert_eq!(tree(&w.home()), part, "the small file has no ending and gets none");
    assert_eq!(fs::read(w.side("b.bin")).unwrap(), kept);
    assert_eq!(w.endings(), ending(".part", &[".!qB"]));
    w.sound(&have, &["a.bin"]).await;
    w.reopen().await;
    w.names().await;
    assert_eq!((tree(&w.home()), w.endings()), (part.to_vec(), ending(".part", &[".!qB"])));
    assert_eq!(w.have().await, have);

    // Whole, as the program that filled the bin might have left it.
    fs::write(w.home().join("b.bin.!qB"), w.data("b.bin")).unwrap();
    w.engine().set_only_files(&w.hash, vec![0, 1, 2]).await.unwrap();
    assert_eq!(tree(&w.home()), ["a.bin", "b.bin.!qB", "c.bin.part"], "it is not made anew");
    assert_eq!(w.have().await, [true, true, true, false]);
    w.names().await;
    assert_eq!(tree(&w.home()), ["a.bin", "b.bin", "c.bin.part"]);
    assert_eq!(w.endings(), ending(".part", &[]), "nothing can have the old one any more");
    w.close().await;
}

/// The power goes at each step of a deletion under a chosen ending, and before the next start
/// another one is chosen: the start finishes it by the names the files had.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_ending_changes_while_a_deletion_is_cut_off() {
    for step in [At::SidesWritten, At::BeforeDelete, At::AfterDelete, At::ListSaved] {
        let mut w = World::b_unfinished().await;
        w.copy_at(step, |_| ());
        w.delete(&["b.bin"]).await.unwrap();
        w.power_cut().await;
        w.engine = Some(World::engine_at(w.root()));
        w.choose(".!bt");
        w.open().await;
        w.settle().await;
        w.names().await;
        w.no_record();
        let gone = !matches!(step, At::SidesWritten | At::BeforeDelete);
        assert_eq!(w.seed().deleted_files.contains_key(&1), gone, "{step:?}");
        if gone {
            let left = [".bolttorrent/".to_owned(), w.side_name(), "a.bin".into(), "c.bin".into()];
            assert_eq!(tree(&w.home()), left, "{step:?}");
        } else {
            assert_eq!(tree(&w.home()), ["a.bin", "b.bin.!bt", "c.bin"], "{step:?}");
        }
        w.sound(&HAVE, &["a.bin", "c.bin"]).await;
        w.close().await;
    }
}

/// The same while its drive is away: a download out of its session takes no other ending, and
/// what is left to do is done when the drive is back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_ending_changes_while_a_deletion_waits_for_its_drive() {
    let mut w = World::b_unfinished().await;
    w.copy_at(At::BeforeDelete, |_| ());
    w.delete(&["b.bin"]).await.unwrap();
    w.power_cut().await;
    let path = record::path_of(&w.root().join("state"), &w.hash);
    let on = |drive: &str| {
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let was = record["files"][0]["volume"].to_string();
        record["files"][0]["volume"] = serde_json::from_str(drive).unwrap();
        fs::write(&path, record.to_string()).unwrap();
        was
    };
    let drive = on("1");
    w.open().await;
    w.tick().await;
    assert_eq!(w.sh().drops.lock().get(&w.hash), Some(&DropState::Left));
    w.choose(".!bt");
    w.names().await;
    assert_eq!(w.endings().0, Some(".part".to_owned()));
    assert!(w.home().join("b.bin.part").exists() && w.side("b.bin").exists());
    on(&drive);
    w.engine().recheck(&w.hash).await.unwrap();
    // Nothing was gone yet: the file stays, and takes the ending like any other.
    w.settle().await;
    w.names().await;
    w.no_record();
    assert_eq!(tree(&w.home()), ["a.bin", "b.bin.!bt", "c.bin"]);
    w.sound(&HAVE, &["a.bin", "c.bin"]).await;
    w.close().await;
}
