//! Issue #32 beside issue #34: files deleted from the disk, and files that wait for their check,
//! in one download.

use super::*;
use crate::{adding::RemoveMode, engine::drop_files::kept_file};

/// a.bin has the pieces 0 to 3 and a part of 4, b/b.bin the rest of 4, all of 5 and 6 and a part
/// of 7, c.bin the rest of 7, and 8 and 9.
pub(super) fn mixed(salt: u64) -> Files {
    vec![
        ("a.bin", noise(salt + 1, 4 * PIECE + 5000)),
        ("b/b.bin", noise(salt + 2, 3 * PIECE)),
        ("c.bin", noise(salt + 3, 3 * PIECE - 5000)),
    ]
}

struct Pack {
    b: Bench,
    seed: Seed,
    made: Files,
    peer: SocketAddr,
}

impl Pack {
    /// In the list, with a peer that has all of it; what is on the disk is up to the test.
    async fn new(root: &Path, salt: u64) -> Self {
        let mut b = Bench::new(root, 1).await;
        b.sh().store.lock().settings.adding.remove_mode = RemoveMode::Delete;
        let made = mixed(salt);
        let seed = listed_real(&b.engine, &b.root, "Pack", &made, 1).await;
        let peer = b.seeder(&seed, &made).await;
        Self { b, seed, made, peer }
    }

    fn index(&self, rel: &str) -> usize {
        let meta = self.b.sh().metadata.lock().get(&self.seed.info_hash).cloned().unwrap();
        meta.files.iter().find(|f| meta.own_path(f).join("/") == rel).unwrap().index
    }

    fn folder(&self) -> PathBuf {
        self.b.sh().seed(&self.seed.info_hash).unwrap().folder
    }

    fn side(&self) -> PathBuf {
        kept_file(&self.folder(), &self.seed.info_hash, self.index("b/b.bin"))
    }

    async fn delete_b(&self) -> anyhow::Result<DeletedFiles> {
        let files = vec![self.index("b/b.bin")];
        self.b.engine.delete_files(&self.seed.info_hash, files, false).await
    }

    fn have(&self) -> Vec<usize> {
        let bits = self.b.handle(&self.seed).have_pieces().unwrap().0;
        (0..PIECES as usize).filter(|i| bits[i / 8] & (0x80 >> (i % 8)) != 0).collect()
    }

    async fn downloaded(&self) -> u64 {
        self.b.downloaded(&self.seed).await
    }

    async fn runs_without_b(&self) {
        let (b, seed) = (&self.b, &self.seed);
        let live = || b.handle(seed).live().is_some() && b.row(seed).rest.is_none();
        b.until("it runs without b", || live() && b.row(seed).finished).await;
        assert_eq!(self.have(), [0, 1, 2, 3, 4, 7, 8, 9]);
    }

    /// Whole and checked, b deleted. Then the program is closed, its saved pieces are lost, the
    /// end of c with them (a damage in a, too), and it is opened with the only place in the line
    /// of checks taken: it runs with what it lacks, and the rest waits.
    async fn b_deleted_and_the_rest_waits(&self) {
        let (b, seed) = (&self.b, &self.seed);
        for (rel, data) in &self.made {
            put_file(&b.engine, seed, rel, data);
        }
        b.attach(seed, Vec::new()).await;
        b.until("it is whole", || b.row(seed).finished).await;
        assert_eq!(self.delete_b().await.unwrap().deleted, 1);
        self.runs_without_b().await;

        let id = b.handle(seed).info_hash();
        let session = b.sessions.get(Kind::Intake).unwrap();
        session.forget_keep_fastresume(TorrentIdOrHash::Hash(id)).await.unwrap();
        session.clear_fastresume(id).await.unwrap();
        b.sh().verified.lock().clear();
        b.sh().store.lock().find_mut(&seed.info_hash).unwrap().finished_unix = None;
        let mut damaged = self.made[0].1.clone();
        damaged[2 * PIECE + 7] ^= 0xFF;
        put_file(&b.engine, seed, "a.bin", &damaged);
        put_file(&b.engine, seed, "c.bin", &self.made[2].1[..PIECE]);
        b.take_place();
        b.attach(seed, vec![self.peer]).await;
        b.until("the end of c is here", || b.missing(seed) == Some(0)).await;
        b.tick().await;
    }

    /// The files are as they were made, b too when it is back.
    fn assert_files(&self, rels: &[&str]) {
        for (rel, data) in self.made.iter().filter(|(rel, _)| rels.contains(rel)) {
            assert!(read(&self.folder(), rel) == *data, "{rel}");
        }
    }
}

/// Nothing is deleted while some pieces are not read yet, whether the download runs, is paused,
/// or was not opened since the start: they would come back as missing ones, and be downloaded
/// over what is there. Once its check is over it goes as ever.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_file_is_deleted_while_the_rest_waits() {
    let dir = tempfile::tempdir().unwrap();
    let pack = Pack::new(dir.path(), 100).await;
    let (b, seed) = (&pack.b, &pack.seed);
    put_file(&b.engine, seed, "a.bin", &pack.made[0].1);
    put_file(&b.engine, seed, "b/b.bin", &pack.made[1].1);
    b.take_place();
    b.attach(seed, vec![pack.peer]).await;
    b.until("c is here", || b.missing(seed) == Some(0)).await;
    assert_eq!(pack.have(), [7, 8, 9]);

    let refused = async |when: &str| {
        let before = b.names(seed);
        let files = vec![pack.index("b/b.bin")];
        let asked = b.engine.file_deletion(&seed.info_hash, files).await.unwrap_err();
        let error = pack.delete_b().await.unwrap_err();
        for error in [asked, error] {
            let error = format!("{error:#}");
            assert!(error.contains("Some of its files are not checked yet"), "{when}: {error}");
        }
        assert_eq!(b.names(seed), before, "{when}");
        assert!(b.sh().seed(&seed.info_hash).unwrap().deleted_files.is_empty(), "{when}");
        assert!(b.saved(seed, "part") && !b.saved(seed, "bitv"), "{when}");
        pack.assert_files(&["a.bin", "b/b.bin"]);
    };
    refused("it runs").await;
    assert_eq!(b.row(seed).rest.unwrap().bytes, 7 * P);
    b.engine.set_paused(&seed.info_hash, true).await.unwrap();
    b.tick().await;
    assert_eq!(b.row(seed).state, SeedState::Paused);
    refused("paused").await;
    b.meet(seed, pack.peer).await;
    b.tick().await;
    assert!(matches!(
        b.handle(seed).stats().state,
        TorrentStatsState::Initializing { paused: true }
    ));
    refused("paused since the start").await;

    b.engine.set_paused(&seed.info_hash, false).await.unwrap();
    b.until("it runs again", || b.handle(seed).live().is_some()).await;
    // The three it got are to be sampled after a start, as any saved piece; none is missing.
    let rest = (b.row(seed).rest.unwrap().bytes, b.missing(seed));
    assert_eq!(rest, (PIECES * P, Some(0)));
    b.free_place();
    b.until("it is finished", || b.row(seed).finished).await;
    assert_eq!(pack.downloaded().await, 3 * P, "nothing that was there came again");
    assert_eq!(pack.delete_b().await.unwrap().deleted, 1);
    pack.runs_without_b().await;
    pack.assert_files(&["a.bin", "c.bin"]);
    pack.b.stop().await;
}

/// A download with a deleted file is checked in two steps: the deleted one is not missing, it is
/// not wanted, and its small file is not one cut short. Only what a file that stays needs of it
/// is ever downloaded.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deleted_file_is_not_missing() {
    let dir = tempfile::tempdir().unwrap();
    let pack = Pack::new(dir.path(), 200).await;
    let (b, seed) = (&pack.b, &pack.seed);
    pack.b_deleted_and_the_rest_waits().await;
    let small = std::fs::read(pack.side()).unwrap();
    // The ends of b in the pieces 4 and 7.
    assert_eq!(small.len(), PIECE);

    let row = b.row(seed);
    assert_eq!((row.state, row.finished), (SeedState::CheckWaiting, false));
    assert_eq!(row.rest.unwrap().bytes, 6 * P, "0 to 4 and 7");
    assert_eq!((pack.have(), pack.downloaded().await), (vec![8, 9], 2 * P));
    let files = b.engine.files(&seed.info_hash).unwrap();
    let gone = &files[pack.index("b/b.bin")];
    assert!(gone.deleted && !gone.included);
    assert_eq!((gone.check, gone.have_bytes), (None, 0));
    assert_eq!(files[pack.index("a.bin")].check, Some(FileCheck::Waiting));
    b.free_place();
    b.until("it is finished", || b.row(seed).finished).await;
    assert_eq!(pack.have(), [0, 1, 2, 3, 4, 7, 8, 9]);
    assert_eq!(pack.downloaded().await, 3 * P, "the end of c, and the damaged piece");
    pack.assert_files(&["a.bin", "c.bin"]);
    assert!(!pack.folder().join("b").exists());
    assert!(std::fs::read(pack.side()).unwrap() == small);

    // The small file cut short: c needs its end in piece 7, and nothing else of b.
    let id = b.handle(seed).info_hash();
    let session = b.sessions.get(Kind::Intake).unwrap();
    session.forget_keep_fastresume(TorrentIdOrHash::Hash(id)).await.unwrap();
    session.clear_fastresume(id).await.unwrap();
    b.sh().store.lock().find_mut(&seed.info_hash).unwrap().finished_unix = None;
    std::fs::write(pack.side(), &small[..PIECE - 10]).unwrap();
    b.take_place();
    b.attach(seed, vec![pack.peer]).await;
    b.until("piece 7 is here", || b.missing(seed) == Some(0)).await;
    b.tick().await;
    assert_eq!((pack.have(), pack.downloaded().await), (vec![7], 4 * P));
    assert_eq!(b.row(seed).rest.unwrap().bytes, 7 * P);
    b.free_place();
    b.until("it is finished", || b.row(seed).finished).await;
    assert_eq!((pack.have().len(), pack.downloaded().await), (8, 4 * P));
    assert!(std::fs::read(pack.side()).unwrap() == small);
    assert!(!pack.folder().join("b").exists());
    pack.b.stop().await;
}

/// A deleted file is chosen again while the rest still waits: it downloads at once, and what
/// waits goes on waiting, the ends that were kept of it too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deleted_file_comes_back_while_the_rest_waits() {
    let dir = tempfile::tempdir().unwrap();
    let pack = Pack::new(dir.path(), 300).await;
    let (b, seed) = (&pack.b, &pack.seed);
    pack.b_deleted_and_the_rest_waits().await;
    let damaged = read(&pack.folder(), "a.bin");
    b.engine.set_only_files(&seed.info_hash, vec![0, 1, 2]).await.unwrap();
    assert!(b.sh().seed(&seed.info_hash).unwrap().deleted_files.is_empty());
    b.until("it runs", || b.missing(seed) == Some(2 * P)).await;
    // Still 0 to 4 and 7; and 8 and 9, to be sampled as any saved piece of a torrent opened again.
    assert_eq!(b.row(seed).rest.unwrap().bytes, 8 * P);
    assert!(pack.have().is_empty());
    b.meet(seed, pack.peer).await;
    b.until("the middle of b is here", || b.missing(seed) == Some(0)).await;
    b.tick().await;
    let row = b.row(seed);
    assert_eq!((row.state, row.rest.unwrap().bytes), (SeedState::CheckWaiting, 8 * P));
    assert_eq!((pack.have(), pack.downloaded().await), (vec![5, 6], 4 * P));
    assert!(read(&pack.folder(), "a.bin") == damaged, "nothing is written over what was not read");
    b.free_place();
    b.until("it is finished", || b.row(seed).finished).await;
    assert_eq!(pack.downloaded().await, 5 * P, "and the damaged piece");
    pack.assert_files(&["a.bin", "b/b.bin", "c.bin"]);
    b.named(seed, &["a.bin", "b/b.bin", "c.bin"]).await;
    pack.b.stop().await;
}

/// The same with the file put back by hand, from the Recycle Bin say: what was saved called it
/// missing. All of it is read before anything is downloaded over it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deleted_file_put_back_by_hand_is_read_first() {
    let dir = tempfile::tempdir().unwrap();
    let pack = Pack::new(dir.path(), 400).await;
    let (b, seed) = (&pack.b, &pack.seed);
    pack.b_deleted_and_the_rest_waits().await;
    assert!(b.saved(seed, "part"));
    let own = pack.folder().join("b/b.bin");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, &pack.made[1].1).unwrap();
    b.engine.set_only_files(&seed.info_hash, vec![0, 1, 2]).await.unwrap();
    assert!(!b.saved(seed, "part") && !b.saved(seed, "bitv"));
    b.meet(seed, pack.peer).await;
    for _ in 0..10 {
        b.tick().await;
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(state(&b.engine, seed), SeedState::CheckWaiting);
    assert_eq!(pack.downloaded().await, 2 * P, "the end of c, before");
    b.free_place();
    b.until("it is finished", || b.row(seed).finished).await;
    assert_eq!(pack.downloaded().await, 3 * P, "and the damaged piece of a, nothing of b");
    pack.assert_files(&["a.bin", "b/b.bin", "c.bin"]);
    pack.b.stop().await;
}
