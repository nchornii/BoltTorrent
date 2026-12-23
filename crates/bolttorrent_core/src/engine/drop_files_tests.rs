//! See `drop_files.rs`.
use super::*;

#[path = "drop_files_tests/carried.rs"]
mod carried;
#[path = "drop_files_tests/endings.rs"]
mod endings;
#[path = "drop_files_tests/undo.rs"]
mod undo;

/// The steps of a deletion a test can look at, or cut it off at as a power cut would.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) enum At {
    /// The record and the small files are there, nothing is deleted.
    SidesWritten,
    BeforeDelete,
    AfterDelete,
    PiecesSaved,
    ListSaved,
    /// A deleted file has its own name again, the list still has it as deleted.
    BackOnDisk,
}

type Hook = Arc<dyn Fn(At) + Send + Sync>;

/// What a test does when a deletion of its torrent comes to a step.
static HOOKS: Mutex<Vec<(String, Hook)>> = Mutex::new(Vec::new());

pub(super) fn reached(hash: &str, at: At) {
    let hooks: Vec<Hook> =
        HOOKS.lock().iter().filter(|(h, _)| h == hash).map(|(_, hook)| hook.clone()).collect();
    for hook in hooks {
        hook(at);
    }
}

use crate::{adding::AddOptions, disk};
use librqbit::{
    CreateTorrentOptions, NameRules, SessionOptions, SessionPersistenceConfig, TorrentFormat,
    create_torrent,
};
use std::{fs, time::Duration};
use tokio::io::AsyncReadExt as _;

const PIECE: usize = 16384;

fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let at = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &at);
        } else {
            fs::copy(entry.path(), at).unwrap();
        }
    }
}

/// Every file under `folder`, by its path there with `/`, hidden ones too.
pub(in crate::engine) fn tree(folder: &Path) -> Vec<String> {
    fn walk(folder: &Path, at: &str, out: &mut Vec<String>) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = format!("{at}{}", entry.file_name().to_str().unwrap());
            if entry.file_type().unwrap().is_dir() {
                out.push(format!("{name}/"));
                walk(&entry.path(), &format!("{name}/"), out);
            } else {
                out.push(name);
            }
        }
    }
    let mut out = Vec::new();
    walk(folder, "", &mut out);
    out.sort();
    out
}

/// One download, whole on the disk, in a session without network. The engine can be closed and
/// opened again on the same data, or on a copy of it made in the middle of a deletion.
pub(in crate::engine) struct World {
    dir: tempfile::TempDir,
    engine: Option<Engine>,
    session: Option<Arc<Session>>,
    pub(in crate::engine) hash: String,
    layout: TorrentLayout,
    files: Vec<(String, Vec<u8>)>,
}

/// How a torrent is made.
#[derive(Default)]
pub(in crate::engine) struct Make {
    format: TorrentFormat,
    align_files_from: Option<u64>,
}

/// a | b b b | c: both ends of b lie in pieces a and c have a part in; piece 1 is b's alone and
/// piece 3 is c's.
pub(in crate::engine) const PACK: &[(&str, usize)] = &[("a.bin", 5000), ("b.bin", 40000), ("c.bin", 9000)];

impl World {
    pub(in crate::engine) async fn new(files: &[(&str, usize)]) -> Self {
        Self::made(files, Make::default()).await
    }

    pub(in crate::engine) async fn made(files: &[(&str, usize)], make: Make) -> Self {
        let mut world = Self::listed(files, make).await;
        world.put_all();
        world.open().await;
        world.settle().await;
        world
    }

    /// In the list, nothing on the disk, and not in a session yet.
    pub(in crate::engine) async fn listed(files: &[(&str, usize)], make: Make) -> Self {
        /// Each test has a torrent of its own: `HOOKS` goes by the hash.
        static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let other = MADE.fetch_add(100, std::sync::atomic::Ordering::Relaxed);
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let source = root.join("made").join("Pack");
        let files: Vec<(String, Vec<u8>)> = files
            .iter()
            .enumerate()
            .map(|(i, (rel, len))| ((*rel).to_owned(), noise(i as u64 + other, *len)))
            .collect();
        for (rel, data) in &files {
            let path = source.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        let created = create_torrent(
            &source,
            CreateTorrentOptions {
                piece_length: Some(PIECE as u32),
                format: make.format,
                align_files_from: make.align_files_from,
                ..Default::default()
            },
            &BlockingSpawner::new(2),
        )
        .await
        .unwrap();
        let torrent = created.as_bytes().unwrap();
        fs::write(root.join("Pack.torrent"), &torrent).unwrap();
        fs::remove_dir_all(root.join("made")).unwrap();
        let engine = offline(&root);
        let folder = root.join("dl");
        fs::create_dir_all(&folder).unwrap();
        let hash = engine
            .add_request(AddRequest {
                source: Source::File(root.join("Pack.torrent")),
                kind: Kind::Intake,
                folder,
                only_files: None,
                start_paused: false,
                ratio_limit: None,
                opts: AddOptions::default(),
            })
            .await
            .unwrap();
        Self {
            dir,
            layout: TorrentLayout::of(torrent, NameRules::Utf8).unwrap(),
            engine: Some(engine),
            session: None,
            hash,
            files,
        }
    }

    pub(in crate::engine) fn root(&self) -> &Path {
        self.dir.path()
    }

    pub(in crate::engine) fn engine(&self) -> &Engine {
        self.engine.as_ref().unwrap()
    }

    pub(in crate::engine) fn sh(&self) -> &Arc<Shared> {
        &self.engine().shared
    }

    pub(in crate::engine) fn seed(&self) -> Seed {
        self.sh().seed(&self.hash).unwrap()
    }

    pub(in crate::engine) fn folder(&self) -> PathBuf {
        self.seed().folder
    }

    /// The download's folder of before any move.
    pub(in crate::engine) fn home(&self) -> PathBuf {
        self.root().join("dl").join("Pack")
    }

    pub(in crate::engine) fn put_all(&self) {
        for (rel, data) in &self.files {
            let path = self.folder().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
    }

    pub(in crate::engine) fn data(&self, rel: &str) -> &[u8] {
        &self.files.iter().find(|(r, _)| r == rel).unwrap().1
    }

    /// The index in the torrent of the file at `rel` (padding files count).
    pub(in crate::engine) fn index(&self, rel: &str) -> usize {
        self.layout
            .files
            .iter()
            .position(|f| f.relative_filename == Path::new(rel))
            .unwrap()
    }

    pub(in crate::engine) fn side(&self, rel: &str) -> PathBuf {
        record::side_of(&self.folder(), &self.hash, self.index(rel))
    }

    /// The engine starts, and finishes or undoes what was cut off; no session yet.
    pub(in crate::engine) fn engine_again(&mut self) {
        self.engine = Some(offline(self.dir.path()));
    }

    /// Puts the download into a new session.
    pub(in crate::engine) async fn open(&mut self) {
        let root = self.root().to_owned();
        if self.engine.is_none() {
            self.engine = Some(offline(&root));
        }
        let session = Session::new_with_opts(
            root.join("unused"),
            SessionOptions {
                fastresume: true,
                disable_persistence_restore: true,
                persistence: Some(SessionPersistenceConfig::Json {
                    folder: Some(root.join("state").join("session-intake")),
                }),
                listen: None,
                dht: None,
                disable_trackers: true,
                disable_local_service_discovery: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let sh = self.sh().clone();
        sh.view.lock().sessions = Sessions {
            air: None,
            intake: Some(session.clone()),
        };
        self.session = Some(session.clone());
        let _guard = sh.op_lock.lock().await;
        let seed = sh.seed(&self.hash).unwrap();
        sh.attach(&session, &seed, Vec::new(), false).await;
    }

    pub(in crate::engine) async fn close(&mut self) {
        if let Some(engine) = self.engine.take() {
            engine.shutdown().await;
        }
        if let Some(session) = self.session.take() {
            session.stop().await;
        }
    }

    pub(in crate::engine) async fn reopen(&mut self) {
        self.close().await;
        self.open().await;
        self.settle().await;
    }

    pub(in crate::engine) async fn tick(&self) {
        let (sh, session) = (self.sh(), self.session.as_ref().unwrap());
        let _guard = sh.op_lock.lock().await;
        sh.collect(Kind::Intake, session);
        sh.run_upload_rechecks().await;
        sh.reconcile(Kind::Intake, Some(session)).await;
    }

    /// Ticks until the download is opened and checked, and returns it.
    pub(in crate::engine) async fn settle(&self) -> Arc<ManagedTorrent> {
        // Hundreds of tests run at once: on a busy computer the few reads of a check take their time.
        let end = std::time::Instant::now() + Duration::from_secs(90);
        while std::time::Instant::now() < end {
            self.tick().await;
            if let Some(handle) = torrent_handle(self.session.as_ref(), &self.hash)
                && matches!(
                    handle.stats().state,
                    TorrentStatsState::Live | TorrentStatsState::Paused
                )
                // Issue #32: it runs before all of its files are checked.
                && handle.rest_of_check().is_none()
            {
                // The check may have ended after this tick: what the engine makes of it comes with the next.
                self.tick().await;
                return handle;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let handle = torrent_handle(self.session.as_ref(), &self.hash);
        panic!(
            "the download did not open: {:?} {:?}",
            handle.map(|h| h.stats()),
            self.engine().events()
        );
    }

    /// The pieces its session has.
    pub(in crate::engine) async fn have(&self) -> Vec<bool> {
        let bits = self.settle().await.have_pieces().unwrap().0;
        (0..self.layout.pieces).map(|p| has(&bits, p)).collect()
    }

    /// The same once what may be on the disk is read, a second apart (issue #62).
    pub(in crate::engine) async fn have_in_time(&self, have: &[bool]) {
        for _ in 0..400 {
            if self.have().await == have {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(self.have().await, have);
    }

    /// The pieces that really are on the disk, hashed where the list has the files.
    pub(in crate::engine) fn true_pieces(&self) -> Vec<bool> {
        let seed = self.seed();
        let (torrent, meta) = read_seed_metainfo(&seed).unwrap();
        let check = ReadOnlyCheck::new(torrent, seed.name_rules(), |index, _| {
            if let Some((part, _)) = seed.part_of(index) {
                return part.is_file().then_some(part);
            }
            let file = meta.files.iter().find(|f| f.index == index)?;
            let path = seed.file_folder(index).join(file.path.iter().collect::<PathBuf>());
            disk::names_of(&path, &meta.endings).into_iter().find(|p| p.is_file())
        })
        .unwrap()
        .kept(seed.deleted_files.clone())
        .kept(parts::kept_apart(&seed));
        check.check_pieces(&(0..self.layout.pieces).collect::<Vec<_>>()).unwrap()
    }

    /// What everyone can count on: the session has just the pieces that are there, and gives
    /// every file of `stay` byte for byte; the same after every piece was read again.
    pub(in crate::engine) async fn sound(&self, have: &[bool], stay: &[&str]) {
        for again in [false, true] {
            if again {
                self.engine().recheck(&self.hash).await.unwrap();
            }
            self.have_in_time(have).await;
            assert_eq!(self.true_pieces(), have, "again: {again}");
            for rel in stay {
                let mut stream =
                    self.settle().await.stream(self.index(rel)).await.unwrap();
                let mut read = Vec::new();
                tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut read))
                    .await
                    .unwrap_or_else(|_| panic!("{rel} is not all there"))
                    .unwrap();
                assert!(read == self.data(rel), "{rel}");
            }
        }
    }

    pub(in crate::engine) async fn delete(&self, rels: &[&str]) -> anyhow::Result<DeletedFiles> {
        let files = rels.iter().map(|rel| self.index(rel)).collect();
        self.engine().delete_files(&self.hash, files, false).await
    }

    pub(in crate::engine) async fn refused(&self, rels: &[&str]) -> String {
        let list = |w: &Self| serde_json::to_string(&w.seed()).unwrap();
        let before = (tree(&self.root().join("dl")), list(self));
        let files: Vec<usize> = rels.iter().map(|rel| self.index(rel)).collect();
        let asked = self.engine().file_deletion(&self.hash, files.clone()).await;
        let error = self.engine().delete_files(&self.hash, files, false).await.unwrap_err();
        let error = format!("{error:#}");
        if let Err(asked) = asked {
            assert!(error.contains(&format!("{asked:#}")), "{error} / {asked:#}");
        }
        assert_eq!(tree(&self.root().join("dl")), before.0, "{error}");
        assert_eq!(list(self), before.1, "{error}");
        self.no_record();
        error
    }

    /// What `at` has on the disk comes back, as after a power cut there.
    pub(in crate::engine) fn copy_at(&self, step: At, then: impl Fn(&Path) + Send + Sync + 'static) {
        let root = self.root().to_owned();
        let hook: Hook = Arc::new(move |at| {
            if at == step {
                let cut = root.join("cut");
                for part in ["state", "dl"] {
                    copy_tree(&root.join(part), &cut.join(part));
                }
                then(&cut.join("dl"));
            }
        });
        HOOKS.lock().push((self.hash.clone(), hook));
    }

    pub(in crate::engine) async fn power_cut(&mut self) {
        HOOKS.lock().retain(|(hash, _)| *hash != self.hash);
        self.close().await;
        let cut = self.root().join("cut");
        for part in ["state", "dl"] {
            fs::remove_dir_all(self.root().join(part)).unwrap();
            fs::rename(cut.join(part), self.root().join(part)).unwrap();
        }
    }

    pub(in crate::engine) fn no_record(&self) {
        assert!(!record::path_of(self.sh().data_dir.as_path(), &self.hash).exists());
        assert!(self.sh().drops.lock().is_empty());
        assert!(self.sh().moving.lock().is_empty());
    }
}

/// The preview, the deletion, and what is left: b goes by its name, a hidden file keeps its two
/// ends, a and c give every byte, and only the piece that was b's alone is missing. The same
/// after a restart and after every piece was read again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_goes_and_its_neighbours_stay_whole() {
    let mut w = World::new(PACK).await;
    assert_eq!(w.have().await, [true; 4]);
    let b = w.index("b.bin");
    let asked = w.engine().file_deletion(&w.hash, vec![b, b]).await.unwrap();
    let kept = (PIECE - 5000 + 45000 - 2 * PIECE) as u64;
    assert_eq!(asked.files, [b]);
    assert_eq!((asked.bytes, asked.on_disk, asked.to_bin), (40000, 1, false));
    assert_eq!(asked.kept_bytes, kept);
    assert!(asked.freed_bytes > 0, "{asked:?}");
    assert!(w.home().join("b.bin").exists(), "asking changes nothing");

    let done = w.delete(&["b.bin"]).await.unwrap();
    assert_eq!(done, DeletedFiles { deleted: 1, kept: Vec::new() });
    let side = format!(".bolttorrent/{}-{b}.kept", &w.hash[..16]);
    let left = [".bolttorrent/".to_owned(), side, "a.bin".into(), "c.bin".into()];
    assert_eq!(tree(&w.home()), left);
    assert_eq!(fs::metadata(w.side("b.bin")).unwrap().len(), kept);
    let seed = w.seed();
    assert_eq!(seed.only_files, Some(vec![w.index("a.bin"), w.index("c.bin")]));
    assert_eq!(seed.deleted_files.keys().copied().collect::<Vec<_>>(), [b]);
    w.no_record();

    let row = &w.engine().files(&w.hash).unwrap()[b];
    assert_eq!(row.path, ["b.bin"]);
    assert!(row.deleted && !row.included);
    assert_eq!(row.have_bytes, 0);

    let have = [true, false, true, true];
    w.sound(&have, &["a.bin", "c.bin"]).await;
    assert!(w.settle().await.stats().finished, "nothing is left to download");
    w.reopen().await;
    w.sound(&have, &["a.bin", "c.bin"]).await;
    assert_eq!(tree(&w.home()), left);
    assert!(w.seed().deleted_files.contains_key(&b));

    // A second time there is nothing to delete, and all of them cannot go.
    let error = w.refused(&["b.bin"]).await;
    assert!(error.contains("deleted already"), "{error}");
    let error = w.refused(&["a.bin", "b.bin", "c.bin"]).await;
    assert!(error.contains("At least one file must stay"), "{error}");
    w.close().await;
}

/// The two that stay are deleted later, one by one: what was kept for them goes as soon as
/// nothing needs it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_kept_goes_when_nothing_needs_it() {
    let mut w = World::new(&[("a", 5000), ("b", 40000), ("c", 9000), ("d", 20000)]).await;
    // Pieces: 0 a b | 1 b | 2 b c | 3 c d | 4 d.
    w.delete(&["b"]).await.unwrap();
    assert!(w.side("b").exists());
    w.delete(&["a"]).await.unwrap();
    // Piece 0 is nobody's now, piece 2 still c's.
    assert!(w.side("b").exists() && !w.side("a").exists());
    w.sound(&[false, false, true, true, true], &["c", "d"]).await;
    w.delete(&["c"]).await.unwrap();
    assert!(!w.side("b").exists(), "nothing of b is of use");
    assert!(w.side("c").exists());
    w.sound(&[false, false, false, true, true], &["d"]).await;
    assert_eq!(w.seed().only_files, Some(vec![w.index("d")]));
    w.reopen().await;
    w.sound(&[false, false, false, true, true], &["d"]).await;
    w.close().await;
}

/// Three small files in one piece, two of them deleted at once; a folder left empty goes, one
/// with somebody else's file in it stays, and so does the download's own folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn small_files_of_one_piece_and_the_folders_behind_them() {
    let mut w = World::new(&[
        ("docs/a.txt", 10),
        ("docs/deep/b.txt", 20),
        ("more/c.txt", 30),
        ("z.bin", 50000),
    ])
    .await;
    fs::write(w.home().join("more/mine.txt"), b"not the torrent's").unwrap();
    let done = w.delete(&["docs/a.txt", "docs/deep/b.txt", "more/c.txt"]).await.unwrap();
    assert_eq!(done.deleted, 3);
    assert!(!w.home().join("docs").exists());
    assert_eq!(fs::read(w.home().join("more/mine.txt")).unwrap(), b"not the torrent's");
    for (rel, len) in [("docs/a.txt", 10), ("docs/deep/b.txt", 20), ("more/c.txt", 30)] {
        assert_eq!(fs::read(w.side(rel)).unwrap(), w.data(rel), "{len}");
    }
    w.sound(&[true; 4], &["z.bin"]).await;
    w.close().await;
}

/// A file that begins and ends where pieces do shares nothing, an empty one has nothing, and
/// padding is nobody's: no hidden file is made.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_that_share_nothing_leave_nothing() {
    let mut w = World::new(&[
        ("a.bin", 2 * PIECE),
        ("b/b.bin", 2 * PIECE),
        ("c.bin", PIECE + 5),
        ("e.txt", 0),
    ])
    .await;
    let done = w.delete(&["b/b.bin", "e.txt"]).await.unwrap();
    assert_eq!(done.deleted, 2);
    assert_eq!(tree(&w.home()), ["a.bin", "c.bin"]);
    w.sound(&[true, true, false, false, true, true], &["a.bin", "c.bin"]).await;
    w.close().await;

    let make = Make { align_files_from: Some(1), ..Default::default() };
    let mut w = World::made(&[("a.bin", 20000), ("b.bin", 20000)], make).await;
    assert!(w.layout.files.iter().any(|f| f.attrs.padding), "the torrent has pad files");
    w.delete(&["a.bin"]).await.unwrap();
    assert_eq!(tree(&w.home()), ["b.bin"]);
    w.sound(&[false, false, true, true], &["b.bin"]).await;
    w.close().await;
}

/// v2 and hybrid torrents start every file at a piece boundary: nothing is shared.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn v2_and_hybrid_torrents() {
    for format in [TorrentFormat::V2, TorrentFormat::Hybrid] {
        let make = Make { format, ..Default::default() };
        let mut w = World::made(PACK, make).await;
        w.delete(&["b.bin"]).await.unwrap();
        assert_eq!(tree(&w.home()), ["a.bin", "c.bin"], "{format:?}");
        w.sound(&[true, false, false, false, true], &["a.bin", "c.bin"]).await;
        w.close().await;
    }
}

/// A download that is not whole: its shared pieces it does not have are neither kept nor asked
/// for, and it stays unfinished.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unfinished_download() {
    let mut w = World::listed(PACK, Make::default()).await;
    w.put_all();
    // a is not there, c only its first bytes, those of piece 2.
    fs::remove_file(w.home().join("a.bin")).unwrap();
    let there = 3 * PIECE - 45000;
    fs::write(w.home().join("c.bin"), &w.data("c.bin")[..there]).unwrap();
    w.open().await;
    assert_eq!(w.have().await, [false, true, true, false]);
    w.delete(&["b.bin"]).await.unwrap();
    assert!(!w.home().join("b.bin").exists() && !w.home().join("b.bin.!qB").exists());
    assert_eq!(w.have().await, [false, false, true, false]);
    assert_eq!(w.true_pieces(), [false, false, true, false]);
    assert!(!w.settle().await.stats().finished);
    w.reopen().await;
    assert_eq!(w.have().await, [false, false, true, false]);
    // b is not downloaded: no file of it comes.
    assert!(!w.home().join("b.bin").exists() && !w.home().join("b.bin.!qB").exists());
    w.close().await;
}

/// The Recycle Bin has the file as it was; a drive without one is refused before anything is
/// changed, as removing a torrent is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn to_the_recycle_bin() {
    let mut w = World::new(PACK).await;
    w.sh().store.lock().settings.adding.remove_mode = RemoveMode::RecycleBin;
    let bin = w.root().join("bin");
    adding::TEST_BINS.lock().push((w.home(), Some(bin.clone())));
    let asked = w.engine().file_deletion(&w.hash, vec![w.index("b.bin")]).await.unwrap();
    assert!(asked.to_bin);
    w.delete(&["b.bin"]).await.unwrap();
    assert_eq!(fs::read(bin.join("b.bin")).unwrap(), w.data("b.bin"));
    assert_eq!(tree(&bin), ["b.bin"], "what is kept is not in the bin");
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;

    // Taken out of the bin and chosen again: it is taken as it is.
    fs::rename(bin.join("b.bin"), w.home().join("b.bin")).unwrap();
    w.engine().set_only_files(&w.hash, vec![0, 1, 2]).await.unwrap();
    w.sound(&[true; 4], &["a.bin", "b.bin", "c.bin"]).await;
    assert!(w.seed().deleted_files.is_empty());
    assert_eq!(tree(&w.home()), ["a.bin", "b.bin", "c.bin"]);
    adding::TEST_BINS.lock().retain(|(root, _)| *root != w.home());
    w.close().await;
}

/// A file that will not go: the bin does not take it. Nothing changes, and nothing is left.
/// Of two, the one that stays loses only the piece it shared with the one that went.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_stays_is_told_and_stays_in_the_torrent() {
    let mut w = World::new(PACK).await;
    // Pieces: 0 a b | 1 b | 2 b c | 3 c.
    w.sh().store.lock().settings.adding.remove_mode = RemoveMode::RecycleBin;
    let bin = w.root().join("bin");
    // Something has b's place in the bin.
    fs::create_dir_all(bin.join("b.bin/in the way")).unwrap();
    adding::TEST_BINS.lock().push((w.home(), Some(bin.clone())));
    let before = tree(&w.home());
    let done = w.delete(&["b.bin"]).await.unwrap();
    assert_eq!((done.deleted, done.kept.len()), (0, 1), "{done:?}");
    assert!(done.kept[0].contains("b.bin: "), "{done:?}");
    assert_eq!(tree(&w.home()), before);
    assert!(w.seed().deleted_files.is_empty() && w.seed().only_files.is_none());
    w.no_record();
    w.sound(&[true; 4], &["a.bin", "b.bin", "c.bin"]).await;

    let done = w.delete(&["b.bin", "c.bin"]).await.unwrap();
    assert_eq!((done.deleted, done.kept.len()), (1, 1), "{done:?}");
    assert_eq!(fs::read(w.home().join("b.bin")).unwrap(), w.data("b.bin"));
    assert_eq!(tree(&w.home()), ["a.bin", "b.bin"]);
    // Piece 2 was theirs alone: both were to go, so nothing of it was kept.
    w.sound(&[true, true, false, false], &["a.bin"]).await;
    let seed = w.seed();
    assert_eq!(seed.deleted_files.keys().copied().collect::<Vec<_>>(), [2]);
    assert_eq!(seed.only_files, Some(vec![0]), "b is not downloaded again for one piece");
    assert!(w.settle().await.stats().finished);
    adding::TEST_BINS.lock().retain(|(root, _)| *root != w.home());
    w.close().await;
}

/// What the torrent says does not match what is on the disk: refused, nothing changes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_that_do_not_match_are_refused() {
    let mut w = World::new(PACK).await;
    let b = w.home().join("b.bin");
    // Larger than the torrent says: it is another file.
    let longer = [w.data("b.bin"), b"more"].concat();
    fs::write(&b, &longer).unwrap();
    let error = w.refused(&["b.bin"]).await;
    assert!(error.contains("larger than the torrent says"), "{error}");
    // Under both names.
    fs::write(&b, w.data("b.bin")).unwrap();
    fs::write(w.home().join("b.bin.!qB"), b"x").unwrap();
    let error = w.refused(&["b.bin"]).await;
    assert!(error.contains("Both "), "{error}");
    fs::remove_file(w.home().join("b.bin.!qB")).unwrap();
    // A folder has its name.
    fs::remove_file(&b).unwrap();
    fs::create_dir_all(b.join("inside")).unwrap();
    let error = w.refused(&["b.bin"]).await;
    assert!(error.contains("Unsafe download path"), "{error}");
    fs::remove_dir_all(&b).unwrap();
    // Not there at all.
    let error = w.refused(&["b.bin"]).await;
    assert!(error.contains("None of these files is on the disk"), "{error}");
    // Damaged where a or c needs it: what was kept would be damaged for good.
    let mut damaged = w.data("b.bin").to_vec();
    damaged[10] ^= 1;
    fs::write(&b, &damaged).unwrap();
    let error = w.refused(&["b.bin"]).await;
    assert!(error.contains("is damaged on the disk"), "{error}");
    assert_eq!(fs::read(&b).unwrap(), damaged);
    // Damaged only where nobody needs it: it was to go anyway.
    let mut damaged = w.data("b.bin").to_vec();
    damaged[PIECE] ^= 1;
    fs::write(&b, &damaged).unwrap();
    w.delete(&["b.bin"]).await.unwrap();
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
    let nothing = w.engine().file_deletion(&w.hash, vec![7]).await.unwrap_err();
    assert!(nothing.to_string().contains("no file 7"), "{nothing:#}");
    assert!(w.engine().file_deletion(&w.hash, Vec::new()).await.is_err());
    w.close().await;
}

/// A file another program has open so that it cannot be deleted is found before anything is
/// changed; the download goes on seeding it.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_in_use_is_refused() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let mut w = World::new(PACK).await;
    let held =
        fs::OpenOptions::new().read(true).share_mode(1).open(w.home().join("b.bin")).unwrap();
    let error = w.refused(&["a.bin", "b.bin"]).await;
    assert!(error.contains("b.bin cannot be deleted now"), "{error}");
    drop(held);
    w.sound(&[true; 4], &["a.bin", "b.bin", "c.bin"]).await;
    // Read-only, as a file copied from a disc: deleted all the same.
    let mut mode = fs::metadata(w.home().join("b.bin")).unwrap().permissions();
    mode.set_readonly(true);
    fs::set_permissions(w.home().join("b.bin"), mode).unwrap();
    let done = w.delete(&["b.bin"]).await.unwrap();
    assert_eq!(done.deleted, 1, "{done:?}");
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
    w.close().await;
}

/// A folder of the download that leads elsewhere: what is there is not the download's.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn never_through_a_junction() {
    let mut w = World::new(&[("a.bin", 5000), ("sub/b.bin", 40000), ("z.bin", 9000)]).await;
    let junction = |at: &Path, to: &Path| {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(at)
            .arg(to)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(made.success());
    };
    let (elsewhere, home) = (w.root().join("elsewhere"), w.home());
    w.close().await;
    fs::rename(home.join("sub"), &elsewhere).unwrap();
    junction(&home.join("sub"), &elsewhere);
    w.engine = Some(offline(w.root()));
    let error =
        w.engine().delete_files(&w.hash, vec![w.index("sub/b.bin")], false).await.unwrap_err();
    assert!(format!("{error:#}").contains("Unsafe download path"), "{error:#}");
    assert_eq!(fs::read(elsewhere.join("b.bin")).unwrap(), w.data("sub/b.bin"));

    // Nor is what is kept written through one.
    fs::remove_dir(w.home().join("sub")).unwrap();
    fs::rename(&elsewhere, w.home().join("sub")).unwrap();
    fs::create_dir(&elsewhere).unwrap();
    junction(&w.home().join(librqbit::KEPT_FOLDER), &elsewhere);
    let error =
        w.engine().delete_files(&w.hash, vec![w.index("sub/b.bin")], false).await.unwrap_err();
    assert!(format!("{error:#}").contains("Unsafe download path"), "{error:#}");
    assert!(w.home().join("sub/b.bin").exists());
    assert!(tree(&elsewhere).is_empty());
    w.close().await;
}

/// A file of another torrent in the list is not deleted from under it: the whole choice is
/// refused, with the name of that torrent. Air's own files are never touched.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_others_use_is_refused() {
    let mut w = World::new(PACK).await;
    let sh = w.sh().clone();
    // Another torrent with a file of that name in the same folder.
    let source = w.root().join("made").join("Pack");
    fs::create_dir_all(&source).unwrap();
    let shared = if cfg!(any(windows, target_os = "macos")) {
        "B.BIN"
    } else {
        "b.bin"
    };
    for rel in [shared, "other.bin"] {
        fs::write(source.join(rel), b"other").unwrap();
    }
    let created =
        create_torrent(&source, CreateTorrentOptions::default(), &BlockingSpawner::new(2))
            .await
            .unwrap();
    let torrent_file = w.root().join("other.torrent");
    fs::write(&torrent_file, created.as_bytes().unwrap()).unwrap();
    let air = Seed {
        info_hash: created.info_hash().as_string(),
        name: "Original".into(),
        folder: w.home(),
        torrent_file,
        kind: Kind::Air,
        ..Seed::default()
    };
    sh.store.lock().seeds.push(air.clone());
    let error = w.refused(&["b.bin"]).await;
    assert!(error.contains("b.bin is a file of \"Original\" too"), "{error}");
    let error = w
        .engine()
        .delete_files(&air.info_hash, vec![w.index("b.bin")], false)
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("Air seeds your own files"), "{error:#}");
    let store_back = |sh: &Arc<Shared>, other: &Seed| {
        sh.store.lock().seeds.push(Seed { kind: Kind::Intake, ..other.clone() });
    };
    sh.store.lock().seeds.pop();
    store_back(&sh, &air);
    let error = w.refused(&["b.bin"]).await;
    assert!(error.contains("b.bin is a file of \"Original\" too"), "{error}");
    sh.store.lock().seeds.pop();
    w.delete(&["b.bin"]).await.unwrap();
    // It is nobody's now: another download may have that name, and then it cannot come back.
    store_back(&sh, &air);
    let error = w.engine().set_only_files(&w.hash, vec![0, 1, 2]).await.unwrap_err();
    assert!(format!("{error:#}").contains("b.bin is a file of \"Original\" now"), "{error:#}");
    assert_eq!(w.seed().only_files, Some(vec![0, 2]));
    sh.store.lock().seeds.pop();
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
    w.close().await;
}

/// Chosen again, a deleted file comes back under its own name with what was kept of it, and
/// its neighbours stay whole all the while. The rest is to be downloaded.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deleted_file_chosen_again_is_an_ordinary_one() {
    let mut w = World::new(&[("a.bin", 5000), ("sub/b.bin", 40000), ("z.bin", 9000)]).await;
    w.sh().store.lock().settings.incomplete_ext = true;
    w.delete(&["sub/b.bin"]).await.unwrap();
    assert!(!w.home().join("sub").exists());
    w.engine().set_only_files(&w.hash, vec![0, 1, 2]).await.unwrap();
    let have = [true, false, true, true];
    w.sound(&have, &["a.bin", "z.bin"]).await;
    assert_eq!(tree(&w.home()), ["a.bin", "sub/", "sub/b.bin.!qB", "z.bin"]);
    let back = fs::read(w.home().join("sub/b.bin.!qB")).unwrap();
    assert_eq!(back.len(), 40000);
    assert_eq!(back[..PIECE - 5000], w.data("sub/b.bin")[..PIECE - 5000]);
    assert!(w.seed().deleted_files.is_empty());
    assert!(!w.settle().await.stats().finished);
    let row = &w.engine().files(&w.hash).unwrap()[1];
    assert!(row.included && !row.deleted);
    w.no_record();
    w.reopen().await;
    w.sound(&have, &["a.bin", "z.bin"]).await;

    // Deleted while it downloads: the same again.
    w.delete(&["sub/b.bin"]).await.unwrap();
    assert!(!w.home().join("sub").exists());
    w.sound(&have, &["a.bin", "z.bin"]).await;
    assert!(w.settle().await.stats().finished);
    w.close().await;
}

/// A file of somebody else has the deleted one's name: choosing it again would write over that,
/// so it is refused, and the choice stays as it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_strange_file_in_its_place_is_not_written_over() {
    let mut w = World::new(PACK).await;
    w.delete(&["b.bin"]).await.unwrap();
    let mut strange = w.data("b.bin").to_vec();
    strange[3] ^= 1;
    for strange in [b"mine".to_vec(), strange] {
        fs::write(w.home().join("b.bin"), &strange).unwrap();
        let error = w.engine().set_only_files(&w.hash, vec![0, 1, 2]).await.unwrap_err();
        assert!(format!("{error:#}").contains("is not the file that was deleted"), "{error:#}");
        assert_eq!(fs::read(w.home().join("b.bin")).unwrap(), strange);
        assert_eq!(w.seed().only_files, Some(vec![0, 2]));
        assert!(w.side("b.bin").exists());
        w.no_record();
        w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
        assert_eq!(fs::read(w.home().join("b.bin")).unwrap(), strange, "a check leaves it");
    }
    w.close().await;
}

/// The power goes at each step of a deletion. Before the files go nothing has happened, after
/// they go the next start finishes it, and either way the pieces it says it has are there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_power_cut_at_any_step_is_finished_by_the_next_start() {
    let steps =
        [At::SidesWritten, At::BeforeDelete, At::AfterDelete, At::PiecesSaved, At::ListSaved];
    for step in steps {
        let mut w = World::new(PACK).await;
        w.copy_at(step, |_| ());
        w.delete(&["b.bin"]).await.unwrap();
        w.power_cut().await;
        w.open().await;
        w.settle().await;
        w.no_record();
        let gone = !matches!(step, At::SidesWritten | At::BeforeDelete);
        assert_eq!(w.home().join("b.bin").exists(), !gone, "{step:?}");
        assert_eq!(w.side("b.bin").exists(), gone, "{step:?}");
        assert_eq!(w.seed().deleted_files.contains_key(&1), gone, "{step:?}");
        assert_eq!(w.seed().only_files, gone.then(|| vec![0, 2]), "{step:?}");
        assert!(w.settle().await.stats().finished, "{step:?}");
        if gone {
            w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
        } else {
            assert_eq!(tree(&w.home()), ["a.bin", "b.bin", "c.bin"], "{step:?}");
            w.sound(&[true; 4], &["a.bin", "b.bin", "c.bin"]).await;
            // And it can be done now.
            w.delete(&["b.bin"]).await.unwrap();
            w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
        }
        w.close().await;
    }
}

/// The power goes between two files: the one that is gone is gone, the other stays in the
/// torrent. It is not deleted by a start: the user may have changed his mind.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_power_cut_between_two_files() {
    let mut w = World::new(&[("a", 5000), ("b", 40000), ("c", 40000), ("d", 9000)]).await;
    w.copy_at(At::BeforeDelete, |dl| fs::remove_file(dl.join("Pack/b")).unwrap());
    w.delete(&["b", "c"]).await.unwrap();
    w.power_cut().await;
    w.open().await;
    w.no_record();
    assert_eq!(fs::read(w.home().join("c")).unwrap(), w.data("c"));
    assert_eq!(w.seed().deleted_files.keys().copied().collect::<Vec<_>>(), [1]);
    // Both ends of b were kept, so c is as whole as before: it stays chosen.
    assert_eq!(w.seed().only_files, Some(vec![0, 2, 3]));
    // Pieces: 0 a b | 1 b | 2 b c | 3 c | 4 c | 5 c d.
    w.sound(&[true, false, true, true, true, true], &["a", "c", "d"]).await;
    assert!(w.settle().await.stats().finished);
    w.close().await;
}

/// The same for a deleted file on its way back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_power_cut_while_a_deleted_file_comes_back() {
    let mut w = World::new(PACK).await;
    w.delete(&["b.bin"]).await.unwrap();
    w.copy_at(At::BackOnDisk, |_| ());
    w.engine().set_only_files(&w.hash, vec![0, 1, 2]).await.unwrap();
    w.power_cut().await;
    w.open().await;
    w.no_record();
    // The file is there; it is not chosen yet, because that was not saved.
    assert!(w.home().join("b.bin").exists() && !w.side("b.bin").exists());
    assert!(w.seed().deleted_files.is_empty());
    assert_eq!(w.seed().only_files, Some(vec![0, 2]));
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
    w.close().await;
}

/// The drive is away when the next start looks: the download waits, and nothing else may touch
/// it. When the drive is back it is finished.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deletion_cut_off_waits_for_its_drive() {
    let mut w = World::new(PACK).await;
    w.copy_at(At::AfterDelete, |_| ());
    w.delete(&["b.bin"]).await.unwrap();
    w.power_cut().await;
    // Another drive has its letter: the record knows the drive the files were on.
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
    assert!(torrent_handle(w.session.as_ref(), &w.hash).is_none());
    assert_eq!(w.sh().drops.lock().get(&w.hash), Some(&DropState::Left));
    assert!(w.seed().deleted_files.is_empty());
    for error in [
        w.engine().move_storage(&w.hash, w.root().join("out")).await.unwrap_err(),
        w.engine().set_only_files(&w.hash, vec![0]).await.unwrap_err(),
        w.delete(&["c.bin"]).await.unwrap_err(),
    ] {
        assert!(format!("{error:#}").contains("is not finished"), "{error:#}");
    }
    on(&drive);
    w.engine().recheck(&w.hash).await.unwrap();
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
    w.no_record();
    w.close().await;
}

/// Removed from the list while its deletion waits for the drive: what that had made goes too,
/// with the files or without them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deletion_cut_off_goes_with_its_download() {
    for with_files in [false, true] {
        let mut w = World::new(PACK).await;
        w.copy_at(At::AfterDelete, |_| ());
        w.delete(&["b.bin"]).await.unwrap();
        w.power_cut().await;
        let path = record::path_of(&w.root().join("state"), &w.hash);
        let mut record: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        record["files"][0]["volume"] = 1.into();
        fs::write(&path, record.to_string()).unwrap();
        w.open().await;
        w.tick().await;
        assert_eq!(w.sh().drops.lock().get(&w.hash), Some(&DropState::Left));
        let side = w.side("b.bin");
        assert!(side.exists());
        w.engine().remove(&w.hash, with_files).await.unwrap();
        for _ in 0..200 {
            if !side.exists() && w.home().join("a.bin").exists() != with_files {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let left = tree(&w.home());
        assert_eq!(left.is_empty(), with_files, "{left:?}");
        assert!(left.iter().all(|f| ["a.bin", "c.bin"].contains(&f.as_str())), "{left:?}");
        w.no_record();
        w.close().await;
    }
}

/// Paused, it stays paused, and the files go all the same. Since a start nobody has looked at
/// its files: the saved pieces are taken, and what is shared is hashed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paused_download_stays_paused() {
    let mut w = World::new(PACK).await;
    w.engine().set_paused(&w.hash, true).await.unwrap();
    w.delete(&["b.bin"]).await.unwrap();
    assert!(!w.home().join("b.bin").exists());
    assert!(w.seed().paused);
    w.tick().await;
    let handle = torrent_handle(w.session.as_ref(), &w.hash).unwrap();
    assert!(!matches!(handle.stats().state, TorrentStatsState::Live), "{:?}", handle.stats());
    drop(handle);
    w.close().await;
    w.open().await;
    w.tick().await;
    assert!(w.seed().paused);
    w.delete(&["c.bin"]).await.unwrap();
    assert!(!w.home().join("c.bin").exists());
    assert!(w.side("b.bin").exists(), "a needs piece 0");
    w.engine().set_paused(&w.hash, false).await.unwrap();
    w.sound(&[true, false, false, false], &["a.bin"]).await;
    w.close().await;
}

/// Everything a download can go through after files were deleted from it: what is kept goes
/// with it, and the neighbours stay whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn moves_and_names_after_a_deletion() {
    for other_drive in [false, true] {
        let mut w = World::new(&[("a.bin", 5000), ("sub/b.bin", 40000), ("sub/c.bin", 9000)]).await;
        w.delete(&["sub/b.bin"]).await.unwrap();
        let have = [true, false, true, true];
        let stay = ["a.bin", "sub/c.bin"];
        let out = w.root().join("out");
        if other_drive {
            disk::OTHER_DRIVE.lock().push(out.clone());
        }
        w.engine().move_storage(&w.hash, out.clone()).await.unwrap();
        disk::OTHER_DRIVE.lock().retain(|d| *d != out);
        assert!(w.folder().starts_with(&out), "{:?}", w.folder());
        assert!(!w.home().exists(), "{:?}", tree(&w.root().join("dl")));
        assert!(w.side("sub/b.bin").exists());
        w.sound(&have, &stay).await;

        // A folder of it renamed, the deleted file with it; then the file that is not there.
        w.engine().rename_path(&w.hash, vec!["sub".into()], "new".into()).await.unwrap();
        let own = |w: &World| w.engine().files(&w.hash).unwrap()[1].path.clone();
        assert_eq!(own(&w), ["new", "b.bin"]);
        assert!(w.folder().join("new/c.bin").exists());
        w.engine()
            .rename_path(&w.hash, vec!["new".into(), "b.bin".into()], "bb.bin".into())
            .await
            .unwrap();
        assert_eq!(own(&w), ["new", "bb.bin"]);
        assert!(w.side("sub/b.bin").exists());
        w.sound(&have, &stay).await;

        // `.!qB` on and off: nothing of a deleted file is named so.
        for on in [true, false] {
            w.engine().set_disk_options(false, None, on, false).await.unwrap();
            assert!(w.side("sub/b.bin").exists());
        }
        w.reopen().await;
        w.sound(&have, &stay).await;
        assert_eq!(own(&w), ["new", "bb.bin"]);

        // Marked complete by hand: only what is there is taken for good.
        let report = &w.engine().completion_report(vec![w.hash.clone()]).await.unwrap()[0];
        assert!(report.can_mark(), "{report:?}");
        assert!(report.files.iter().all(|f| f.path != "new/bb.bin" || !f.chosen), "{report:?}");
        let batch = w.engine().mark_complete(vec![w.hash.clone()], true).await.unwrap();
        assert!(batch.failed.is_empty(), "{batch:?}");
        w.sound(&have, &stay).await;

        // Chosen again: under the name it has now.
        w.engine().set_only_files(&w.hash, vec![0, 1, 2]).await.unwrap();
        w.sound(&have, &stay).await;
        assert!(w.folder().join("new/bb.bin").exists());
        assert!(!w.folder().join(librqbit::KEPT_FOLDER).exists());
        w.close().await;
    }
}

/// Removed with its files, nothing of it is left; without them, the files stay and what was
/// kept of deleted ones goes. The Recycle Bin does not get hidden files.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removing_the_download_takes_what_was_kept() {
    for (with_files, to_bin) in [(false, false), (true, false), (true, true)] {
        let mut w = World::new(PACK).await;
        w.delete(&["b.bin"]).await.unwrap();
        let bin = w.root().join("bin");
        if to_bin {
            w.sh().store.lock().settings.adding.remove_mode = RemoveMode::RecycleBin;
            adding::TEST_BINS.lock().push((w.root().join("dl"), Some(bin.clone())));
        }
        w.engine().remove(&w.hash, with_files).await.unwrap();
        // Without its files the hidden one goes on its own.
        for _ in 0..200 {
            if !w.home().join(librqbit::KEPT_FOLDER).exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let left = tree(&w.root().join("dl"));
        if with_files {
            assert!(left.is_empty(), "{left:?}");
        } else {
            assert_eq!(left, ["Pack/", "Pack/a.bin", "Pack/c.bin"]);
        }
        if to_bin {
            adding::TEST_BINS.lock().retain(|(root, _)| *root != w.root().join("dl"));
            assert_eq!(tree(&bin), ["Pack/", "Pack/a.bin", "Pack/c.bin"]);
        }
        w.close().await;
    }
}

/// While its files go, nothing else may touch the download.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_else_touches_it_meanwhile() {
    let mut w = World::new(PACK).await;
    let (tell, told) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    HOOKS.lock().push((
        w.hash.clone(),
        Arc::new(move |at| {
            if at == At::BeforeDelete {
                tell.send(()).unwrap();
                wait.lock().recv().unwrap();
            }
        }),
    ));
    let deletion = tokio::spawn(w.engine().delete_files(&w.hash, vec![1], false));
    tokio::task::spawn_blocking(move || told.recv().unwrap()).await.unwrap();
    for error in [
        w.engine().move_storage(&w.hash, w.root().join("out")).await.err(),
        w.engine().set_only_files(&w.hash, vec![0]).await.err(),
        w.engine().recheck(&w.hash).await.err(),
        w.engine().rename_path(&w.hash, vec!["a.bin".into()], "z".into()).await.err(),
        w.engine().remove(&w.hash, true).await.err(),
        w.delete(&["c.bin"]).await.err(),
    ] {
        let error = format!("{:#}", error.expect("refused"));
        assert!(error.contains("being deleted") || error.contains("being moved"), "{error}");
    }
    w.tick().await;
    assert!(torrent_handle(w.session.as_ref(), &w.hash).is_none(), "not in its session");
    go.send(()).unwrap();
    assert_eq!(deletion.await.unwrap().unwrap().deleted, 1);
    HOOKS.lock().retain(|(hash, _)| *hash != w.hash);
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
    w.close().await;
}

/// "Use existing folder…" with a folder the files were copied to by hand. With what was kept
/// everything is there; without it the pieces the neighbours share are missing, never taken for
/// good; a whole b in the copy is an ordinary file of the torrent again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_folder_after_a_deletion() {
    for (kept, b) in [(true, false), (false, false), (false, true)] {
        let mut w = World::new(PACK).await;
        w.delete(&["b.bin"]).await.unwrap();
        let copy = w.root().join("copy").join("Pack");
        copy_tree(&w.home(), &copy);
        if !kept {
            fs::remove_dir_all(copy.join(librqbit::KEPT_FOLDER)).unwrap();
        }
        if b {
            fs::write(copy.join("b.bin"), w.data("b.bin")).unwrap();
        }
        let before = tree(&w.home());
        w.engine().use_folder(&w.hash, copy.clone()).await.unwrap();
        assert_eq!(w.folder(), copy);
        assert_eq!(tree(&w.home()), before, "the old folder is not touched");
        assert_eq!(w.seed().deleted_files.contains_key(&1), !b, "kept {kept}, b {b}");
        assert_eq!(w.seed().only_files, Some(vec![0, 2]));
        let have = match (kept, b) {
            (true, _) => [true, false, true, true],
            (false, false) => [false, false, false, true],
            (false, true) => [true; 4],
        };
        assert_eq!(w.true_pieces(), have);
        if kept || b {
            w.sound(&have, &["a.bin", "c.bin"]).await;
        } else {
            assert!(w.seed().paused, "a part is found: it waits for the user");
            w.engine().download_rest(&w.hash).await.unwrap();
            assert_eq!(w.have().await, have);
            assert!(!w.settle().await.stats().finished);
            assert!(!copy.join("b.bin").exists(), "b does not come back for it");
        }
        w.close().await;
    }
}

/// A file in the folder for incomplete downloads (`Seed::split`) is deleted there, and what is
/// kept of it goes into the torrent's own folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_kept_apart_from_the_others() {
    let mut w = World::new(PACK).await;
    w.close().await;
    w.engine = Some(offline(w.root()));
    let apart = w.root().join("inc").join("Pack");
    fs::create_dir_all(&apart).unwrap();
    fs::rename(w.home().join("b.bin"), apart.join("b.bin")).unwrap();
    w.sh()
        .edit_seed(&w.hash, |s| {
            s.split = Some(crate::store::Split { folder: apart.clone(), files: [1].into() });
            Ok(())
        })
        .unwrap();
    w.open().await;
    w.sound(&[true; 4], &["a.bin", "b.bin", "c.bin"]).await;
    w.delete(&["b.bin"]).await.unwrap();
    assert!(!apart.join("b.bin").exists());
    assert!(w.side("b.bin").starts_with(w.home()) && w.side("b.bin").exists());
    assert!(w.seed().split.is_none(), "nothing is apart any more");
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
    w.close().await;
}

/// What a deletion that was cut off, or an older one, left goes; the small files of another
/// torrent in the folder do not, and neither does anything else there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_small_files_of_its_own_are_swept() {
    let mut w = World::new(PACK).await;
    let kept = w.home().join(librqbit::KEPT_FOLDER);
    fs::create_dir(&kept).unwrap();
    let mine = &w.hash[..16];
    let stays = ["0123456789abcdef-1.kept".to_owned(), format!("{mine}-x.kept"), "note".into()];
    let goes = [format!("{mine}-2.kept"), format!("{mine}-1.kept.new"), format!("{mine}-1.kept")];
    for name in stays.iter().chain(&goes) {
        fs::write(kept.join(name), b"old").unwrap();
    }
    w.delete(&["b.bin"]).await.unwrap();
    w.sound(&[true, false, true, true], &["a.bin", "c.bin"]).await;
    let mut left: Vec<String> = stays.to_vec();
    left.push(format!("{mine}-1.kept"));
    left.sort();
    assert_eq!(tree(&kept), left);
    assert_ne!(fs::read(w.side("b.bin")).unwrap(), b"old");
    w.engine().remove(&w.hash, true).await.unwrap();
    let mut stays = stays.to_vec();
    stays.sort();
    assert_eq!(tree(&kept), stays);
    w.close().await;
}

/// 300 files of 400 at once: every file that stays is whole, and the folders left empty go.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_files_at_once() {
    let names: Vec<String> = (0..400).map(|i| format!("{:02}/{i:03}.bin", i / 20)).collect();
    let files: Vec<(&str, usize)> =
        names.iter().enumerate().map(|(i, n)| (n.as_str(), 700 + 113 * (i % 97))).collect();
    let mut w = World::new(&files).await;
    let gone: Vec<&str> = names[50..350].iter().map(String::as_str).collect();
    let done = w.delete(&gone).await.unwrap();
    assert_eq!(done, DeletedFiles { deleted: 300, kept: Vec::new() });
    let have = w.true_pieces();
    assert!(have.iter().any(|p| !p));
    let stay: Vec<&str> =
        names[..50].iter().chain(&names[350..]).map(String::as_str).collect();
    w.sound(&have, &stay).await;
    // Only the ones in a piece with a file that stays leave something.
    let sides = tree(&w.home().join(librqbit::KEPT_FOLDER)).len();
    assert!(sides > 0 && sides < 60, "{sides}");
    // The folders 00 to 02 and 17 to 19 have files that stay, and the hidden one is there.
    assert_eq!(fs::read_dir(w.home()).unwrap().count(), 7, "{:?}", tree(&w.home()));
    w.close().await;
}
