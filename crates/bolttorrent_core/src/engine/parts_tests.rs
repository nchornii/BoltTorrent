//! See `parts.rs`. On files of a temporary folder, in a session without network; what others in
//! the swarm see of it is in `tests/parts.rs`.

use std::fs;

use super::{
    super::drop_files::tests::{PACK, World, tree},
    *,
};

/// Where a test looks in on a change of place, or cuts it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum At {
    /// It is known what is to be done; the download runs, and so does every command.
    Looked,
    /// The small files are written; the list knows nothing of them.
    Written,
    /// The list names them; what they were made of is still there.
    Listed,
}

type Look = Arc<dyn Fn(At) -> bool + Send + Sync>;
static LOOKS: Mutex<Vec<(String, Look)>> = Mutex::new(Vec::new());

/// True: it is cut off here.
pub(super) fn reached(hash: &str, at: At) -> bool {
    let looks: Vec<Look> =
        LOOKS.lock().iter().filter(|(h, _)| h == hash).map(|(_, look)| look.clone()).collect();
    looks.iter().any(|look| look(at))
}

/// a | b b b | c of `PACK`: b is left out, and has its two ends in the pieces 0 and 2.
const HEAD: usize = 16384 - 5000;
const TAIL: usize = 45000 - 2 * 16384;
const HAVE: [bool; 4] = [true, false, true, true];

struct Case {
    w: World,
    folder: PathBuf,
}

impl Case {
    /// All of it was downloaded but the piece that is b's alone, and b is not chosen. `b`: what
    /// lies at its place.
    async fn new(b: impl FnOnce(&World)) -> Self {
        let w = World::new(PACK).await;
        let folder = w.root().join("dl").join("Parts");
        let mut case = Self { w, folder };
        fs::remove_file(case.b()).unwrap();
        b(&case.w);
        case.sh().edit_seed(&case.w.hash, |s| {
            s.only_files = Some(vec![0, 2]);
            Ok(())
        })
        .unwrap();
        case.w.engine().recheck(&case.w.hash).await.unwrap();
        case.w.reopen().await;
        case
    }

    fn sh(&self) -> &Arc<Shared> {
        self.w.sh()
    }

    fn b(&self) -> PathBuf {
        self.w.home().join("b.bin")
    }

    fn part(&self) -> PathBuf {
        self.folder.join(&self.w.hash).join("1.part")
    }

    /// The two ends of b.
    fn ends(&self) -> Vec<u8> {
        let b = self.w.data("b.bin");
        [&b[..HEAD], &b[b.len() - TAIL..]].concat()
    }

    /// The option is turned on (or another folder named), and what follows is done.
    async fn turn_on(&self, folder: &Path) {
        self.w.engine().set_parts_folder(Some(folder.to_owned())).await.unwrap();
        self.round().await;
    }

    async fn round(&self) {
        self.w.settle().await;
        self.sh().parts_round().await;
        self.w.settle().await;
    }
}

/// A leftover's name. A Mac's drive makes no hole in a file under 16 MB, so one as small as these
/// is known only by the name of an unfinished file.
const LEFT: &str = if cfg!(target_os = "macos") { "b.bin.!qB" } else { "b.bin" };

/// As a download leaves it: as long as the file, with nothing between its ends.
fn leftover(w: &World, name: &str) {
    let data = w.data("b.bin");
    let path = w.home().join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = fs::File::create(path).unwrap();
    #[cfg(windows)]
    librqbit::storage::filesystem::mark_file_sparse(&file);
    use librqbit::storage::filesystem::OurFileExt as _;
    file.set_len(data.len() as u64).unwrap();
    file.pwrite_all(0, &data[..HEAD]).unwrap();
    file.pwrite_all((data.len() - TAIL) as u64, &data[data.len() - TAIL..]).unwrap();
}

/// The files made for the ends go into the folder when the option is turned on: by the name of an
/// unfinished file, by its own, or out of qBittorrent's `.unwanted`. Every piece stays, also over a
/// restart and a check of every file. Turned off, they stay there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_left_of_files_moves_into_the_folder() {
    for name in [LEFT, "b.bin.!qB", ".unwanted/b.bin.!qB"] {
        let mut case = Case::new(|w| leftover(w, name)).await;
        assert_eq!(case.w.have().await, HAVE, "{name}");
        case.turn_on(&case.folder).await;
        assert_eq!(tree(&case.w.home()), ["a.bin", "c.bin"], "{name}");
        assert_eq!(fs::read(case.part()).unwrap(), case.ends(), "{name}");
        assert!(case.w.seed().renames.is_empty());
        case.w.sound(&HAVE, &["a.bin", "c.bin"]).await;
        assert!(case.w.settle().await.stats().finished);
        case.w.engine().set_parts_folder(None).await.unwrap();
        case.w.reopen().await;
        case.round().await;
        case.w.sound(&HAVE, &["a.bin", "c.bin"]).await;
        assert!(case.part().exists());
        assert!(!case.sh().data_dir.join("parts").join(format!("{}.json", case.w.hash)).exists());
        case.w.close().await;
    }
}

/// What may be somebody's, or is worth more than its ends, stays where it is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_other_file_is_taken_for_one_left_over() {
    // Another version of the file, whole.
    let mut case = Case::new(|w| fs::write(w.home().join("b.bin"), vec![7; 40_000]).unwrap()).await;
    case.turn_on(&case.folder).await;
    assert_eq!(fs::read(case.b()).unwrap(), vec![7; 40_000]);
    assert!(!case.part().exists());
    case.w.close().await;
    // A shorter one, with nothing of the torrent's in it.
    let mut case = Case::new(|w| fs::write(w.home().join("b.bin"), vec![7; 900]).unwrap()).await;
    case.turn_on(&case.folder).await;
    assert_eq!(fs::read(case.b()).unwrap(), vec![7; 900]);
    case.w.close().await;
    // The file itself: it was wanted once.
    let mut case = Case::new(|w| fs::write(w.home().join("b.bin"), w.data("b.bin")).unwrap()).await;
    case.turn_on(&case.folder).await;
    assert!(fs::read(case.b()).unwrap() == case.w.data("b.bin"));
    case.w.sound(&[true; 4], &["a.bin", "b.bin", "c.bin"]).await;
    case.w.close().await;
    // Unfinished, with a piece of its own.
    let mut case = Case::new(|w| {
        let mut data = w.data("b.bin").to_vec();
        data[40_000 - TAIL..].fill(0);
        fs::write(w.home().join("b.bin.!qB"), data).unwrap();
    })
    .await;
    case.turn_on(&case.folder).await;
    assert!(case.w.home().join("b.bin.!qB").exists() && !case.part().exists());
    assert_eq!(case.w.have().await, [true, true, false, true]);
    case.w.close().await;
    // The same out of `.unwanted`, and the download never read that piece: another client's.
    let mut case = Case::new(|w| leftover(w, ".unwanted/b.bin.!qB")).await;
    let apart = case.w.home().join(".unwanted").join("b.bin.!qB");
    fs::write(&apart, case.w.data("b.bin")).unwrap();
    case.turn_on(&case.folder).await;
    assert!(fs::read(&apart).unwrap() == case.w.data("b.bin") && !case.part().exists());
    assert_eq!(case.w.have().await, HAVE);
    case.w.close().await;
}

/// The power goes after the small files are written, and after the list names them: the next start
/// undoes the one and finishes the other, and no piece is lost either way.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_power_cut_is_undone_or_finished_by_the_next_start() {
    // By that name it is ours also in a copy, which has no holes.
    const OLD: &str = "b.bin.!qB";
    let mut case = Case::new(|w| leftover(w, OLD)).await;
    let (hash, old) = (case.w.hash.clone(), case.w.home().join(OLD));
    let root = case.w.root().to_owned();
    LOOKS.lock().push((
        hash.clone(),
        Arc::new(move |at| {
            if at == At::Written {
                for part in ["state", "dl"] {
                    copy_all(&root.join(part), &root.join("cut").join(part));
                }
            }
            false
        }),
    ));
    case.turn_on(&case.folder).await;
    LOOKS.lock().retain(|(h, _)| *h != hash);
    case.w.power_cut().await;
    assert!(case.part().exists() && old.exists(), "both are there");
    case.w.engine_again();
    assert!(!case.part().exists() && old.exists(), "only the old one is known");
    case.w.open().await;
    assert_eq!(case.w.have().await, HAVE);

    LOOKS.lock().push((hash.clone(), Arc::new(|at| at == At::Listed)));
    case.turn_on(&case.folder).await;
    LOOKS.lock().retain(|(h, _)| *h != hash);
    assert!(case.part().exists() && old.exists(), "the old one is still there");
    case.w.close().await;
    case.w.engine_again();
    assert!(case.part().exists() && !old.exists());
    case.w.open().await;
    case.w.sound(&HAVE, &["a.bin", "c.bin"]).await;
    case.w.close().await;
}

fn copy_all(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let at = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_all(&entry.path(), &at);
        } else {
            fs::copy(entry.path(), at).unwrap();
        }
    }
}

/// Chosen again, the file is made in its place with both ends, and the folder keeps nothing of it.
/// One that lies there already is not written over: every piece is read again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_that_is_chosen_takes_its_parts_along() {
    let mut case = Case::new(|w| leftover(w, LEFT)).await;
    case.turn_on(&case.folder).await;
    case.w.engine().set_only_files(&case.w.hash, vec![0, 1, 2]).await.unwrap();
    assert_eq!(case.w.have().await, HAVE, "nothing was lost on the way");
    let made = fs::read(case.b()).unwrap();
    assert_eq!([&made[..HEAD], &made[40_000 - TAIL..]].concat(), case.ends());
    assert!(!case.folder.join(&case.w.hash).exists());
    assert_eq!(tree(&case.w.home()), ["a.bin", "b.bin", "c.bin"]);
    // Left out once more, it goes back. On a Mac it lies there under its own name without a hole, and
    // stays: it could be anybody's.
    case.w.engine().set_only_files(&case.w.hash, vec![0, 2]).await.unwrap();
    case.round().await;
    if cfg!(target_os = "macos") {
        assert!(!case.part().exists());
        assert_eq!(tree(&case.w.home()), ["a.bin", "b.bin", "c.bin"]);
        case.w.close().await;
        return;
    }
    assert_eq!(fs::read(case.part()).unwrap(), case.ends());
    assert_eq!(tree(&case.w.home()), ["a.bin", "c.bin"]);

    fs::write(case.b(), case.w.data("b.bin")).unwrap();
    case.w.engine().set_only_files(&case.w.hash, vec![0, 1, 2]).await.unwrap();
    case.w.sound(&[true; 4], &["a.bin", "b.bin", "c.bin"]).await;
    case.w.close().await;
}

/// The folder is gone: said once with its numbers, the download is complete all the same. The folder
/// it was moved to is named, and every piece is there again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_folder_that_is_gone_and_found_elsewhere() {
    let mut case = Case::new(|w| leftover(w, LEFT)).await;
    case.turn_on(&case.folder).await;
    case.w.close().await;
    let moved = case.w.root().join("dl").join("Elsewhere");
    fs::rename(&case.folder, &moved).unwrap();
    case.w.open().await;
    let gone = [false, false, false, true];
    assert_eq!(case.w.have().await, gone);
    assert!(case.w.settle().await.stats().finished);
    case.round().await;
    let said = case.sh().parts_gone().unwrap();
    assert_eq!((&said.folder, said.torrents, said.pieces), (&case.folder, 1, 2));
    assert!(!case.folder.exists(), "it is not made anew behind the user's back");
    // Another start, and it is still so.
    case.w.reopen().await;
    assert_eq!(case.w.have().await, gone);

    case.folder = moved.clone();
    case.turn_on(&moved).await;
    case.round().await;
    assert_eq!(case.sh().parts_gone(), None);
    case.w.sound(&HAVE, &["a.bin", "c.bin"]).await;
    // Yet another folder, with this one there: the parts go along.
    let third = case.w.root().join("dl").join("Third");
    case.turn_on(&third).await;
    assert!(!moved.join(&case.w.hash).exists());
    case.folder = third;
    assert_eq!(fs::read(case.part()).unwrap(), case.ends());
    case.w.sound(&HAVE, &["a.bin", "c.bin"]).await;
    case.w.close().await;
}

/// A file deleted from the disk while the shared pieces lack their other part: the download was
/// finished before, and does not finish a second time.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_deletion_does_not_unfinish_a_download_without_its_parts() {
    let mut case = Case::new(|w| leftover(w, LEFT)).await;
    case.turn_on(&case.folder).await;
    case.w.close().await;
    fs::remove_dir_all(&case.folder).unwrap();
    case.w.open().await;
    case.w.settle().await;
    case.w.tick().await;
    let finished = case.w.seed().finished_unix;
    assert!(finished.is_some());
    case.w.engine().delete_files(&case.w.hash, vec![2], false).await.unwrap();
    assert_eq!(case.w.seed().finished_unix, finished);
    assert!(case.w.settle().await.stats().finished);
    case.w.close().await;
}

/// The folder comes and goes while the program runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_folder_that_comes_back_is_noticed() {
    let mut case = Case::new(|w| leftover(w, LEFT)).await;
    case.turn_on(&case.folder).await;
    let away = case.w.root().join("dl").join("Away");
    // Nothing reads it now: Windows renames no folder with an open file in it.
    case.w.reopen().await;
    case.round().await;
    fs::rename(&case.folder, &away).unwrap();
    case.round().await;
    assert_eq!(case.w.have().await, [false, false, false, true]);
    assert_eq!(case.sh().parts_gone().map(|g| g.pieces), Some(2));
    fs::rename(&away, &case.folder).unwrap();
    case.round().await;
    case.w.have_in_time(&HAVE).await;
    assert_eq!(case.sh().parts_gone(), None);
    case.w.close().await;
}

/// Another torrent of the same name in the same folder, with a b.bin of its own that it has not begun.
async fn another_with_b(case: &Case) -> String {
    let source = case.w.root().join("other").join("Pack");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("b.bin"), vec![5; 40_000]).unwrap();
    fs::write(source.join("d.bin"), vec![6; 40_000]).unwrap();
    let options = librqbit::CreateTorrentOptions { piece_length: Some(16384), ..Default::default() };
    let made = librqbit::create_torrent(&source, options, &BlockingSpawner::new(2)).await.unwrap();
    let torrent = case.w.root().join("Other.torrent");
    fs::write(&torrent, made.as_bytes().unwrap()).unwrap();
    let request = AddRequest {
        source: Source::File(torrent),
        kind: Kind::Intake,
        folder: case.w.root().join("dl"),
        only_files: None,
        start_paused: true,
        ratio_limit: None,
        opts: crate::adding::AddOptions::default(),
    };
    let other = case.w.engine().add_request(request).await.unwrap();
    assert_eq!(case.sh().seed(&other).unwrap().folder, case.w.home());
    other
}

/// What b has lies in `.unwanted`, so its own place was free, and another torrent took it. Neither when
/// b is chosen nor when its parts go into the folder does it become the place of two downloads: at the
/// next start both would be refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_place_another_torrent_has_taken_stays_its_own() {
    for chosen in [true, false] {
        let mut case = Case::new(|w| leftover(w, ".unwanted/b.bin.!qB")).await;
        another_with_b(&case).await;
        if chosen {
            case.w.engine().set_only_files(&case.w.hash, vec![0, 1, 2]).await.unwrap();
            assert!(!case.b().exists() && case.w.home().join(".unwanted").exists());
        } else {
            case.turn_on(&case.folder).await;
            assert_eq!(fs::read(case.part()).unwrap(), case.ends());
        }
        assert_eq!(case.w.have().await, HAVE);
        let seeds = case.sh().store.lock().seeds.clone();
        assert_eq!(case.sh().saved_download_conflicts(&seeds), HashMap::new(), "{chosen}");
        // Out of the folder again, and still not in the other's way.
        case.w.engine().set_only_files(&case.w.hash, vec![0, 1, 2]).await.unwrap();
        assert_eq!(case.w.have().await, HAVE);
        let seeds = case.sh().store.lock().seeds.clone();
        assert_eq!(case.sh().saved_download_conflicts(&seeds), HashMap::new(), "{chosen}");
        case.w.close().await;
    }
}

/// Another way to write the folder: another case where the drive ignores it, a junction or a link.
fn other_names(case: &Case) -> Vec<PathBuf> {
    let at = case.w.root().join("Another");
    crate::disk::link_folder(&at, &case.folder);
    let mut names = vec![at];
    if cfg!(any(windows, target_os = "macos")) {
        names.push(case.w.root().join("DL").join("PARTS"));
    }
    names
}

/// The folder is named once more in another way: it is the same one, so nothing in it is copied over
/// itself or deleted. It was once: every part went, and with it the pieces.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_folder_by_another_name_keeps_its_parts() {
    let mut case = Case::new(|w| leftover(w, LEFT)).await;
    case.turn_on(&case.folder).await;
    for name in other_names(&case) {
        case.turn_on(&name).await;
        assert_eq!(fs::read(case.part()).unwrap(), case.ends(), "{}", name.display());
        assert_eq!(case.w.seed().parts.unwrap().folder, name);
        case.w.sound(&HAVE, &["a.bin", "c.bin"]).await;
        // Kept in a copy of the settings under the first name, say, while the program ran.
        let mut other = case.w.seed();
        other.parts.as_mut().unwrap().folder = case.folder.clone();
        let (_, meta) = read_seed_metainfo(&other).unwrap();
        let layout = TorrentLayout::of(fs::read(&other.torrent_file).unwrap().into(), other.name_rules());
        assert!(plan(&other, &meta, &layout.unwrap(), &[0xff], &name, &|| false).is_err());
    }
    case.w.close().await;
}

/// Nothing of a change that was noted is undone or finished over the only copy there is, whatever
/// brought its two paths to one file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_of_one_file_by_two_names_deletes_nothing() {
    let mut case = Case::new(|w| leftover(w, LEFT)).await;
    case.turn_on(&case.folder).await;
    let data = case.sh().data_dir.clone();
    for name in other_names(&case) {
        let part = name.join(&case.w.hash).join("1.part");
        let entry = Entry {
            index: 1,
            from: Some(case.part()),
            stamp: Stamp::at(&case.part()).unwrap(),
            root: case.folder.clone(),
            rel: PathBuf::from(&case.w.hash).join("1.part"),
        };
        let record = Record { hash: case.w.hash.clone(), target: name, files: vec![entry] };
        assert!(record::copy(&case.part(), &part).is_err());
        record.save(&data).unwrap();
        assert_eq!(record.finish(&data), 0);
        record.save(&data).unwrap();
        record.undo(&data, &Seed { parts: None, ..case.w.seed() });
        assert_eq!(fs::read(case.part()).unwrap(), case.ends());
        assert!(!data.join("parts").join(format!("{}.json", case.w.hash)).exists());
    }
    case.w.close().await;
}

/// Does `then` the first time the files of the download were looked at.
fn once_looked(hash: &str, then: impl Fn() + Send + Sync + 'static) {
    let is_over = AtomicBool::new(false);
    LOOKS.lock().push((
        hash.to_owned(),
        Arc::new(move |at| {
            if at == At::Looked && !is_over.swap(true, Ordering::AcqRel) {
                then();
            }
            false
        }),
    ));
}

/// Reading what a download left may take minutes. No command waits for it, and what comes into the
/// files meanwhile is not lost: the look is taken again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_waits_while_files_are_read_and_nothing_new_is_missed() {
    const OLD: &str = "b.bin.!qB";
    // All of b comes.
    let mut case = Case::new(|w| leftover(w, OLD)).await;
    let old = case.w.home().join(OLD);
    let (is_free, whole) = (Arc::new(AtomicBool::new(false)), case.w.data("b.bin").to_vec());
    let (sh, seen, at, bytes) = (case.sh().clone(), is_free.clone(), old.clone(), whole.clone());
    once_looked(&case.w.hash, move || {
        seen.store(sh.op_lock.try_lock().is_ok(), Ordering::Release);
        fs::write(&at, &bytes).unwrap();
    });
    case.turn_on(&case.folder).await;
    assert!(is_free.load(Ordering::Acquire), "a command would have waited");
    for _ in 0..2 {
        assert!(fs::read(&old).unwrap() == whole && !case.part().exists());
        case.round().await;
    }
    case.w.close().await;

    // Nothing of b was there, and a piece it shares comes: its parts go along with the next look.
    let mut case = Case::new(|_| ()).await;
    let (file, ends) = (case.w.home().join(OLD), case.ends());
    once_looked(&case.w.hash, move || {
        let bytes = [&ends[..HEAD], &vec![0; 40_000 - HEAD - TAIL], &ends[HEAD..]].concat();
        fs::write(&file, bytes).unwrap();
    });
    case.turn_on(&case.folder).await;
    assert!(!case.part().exists() && case.w.home().join(OLD).exists());
    assert_eq!(case.w.seed().part_of(1), None);
    case.round().await;
    assert_eq!(fs::read(case.part()).unwrap(), case.ends());
    assert_eq!(tree(&case.w.home()), ["a.bin", "c.bin"]);
    case.w.close().await;
}

/// What could not be written once, on a full disk say, is not given up for good.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failure_is_tried_again_after_the_next_start() {
    let mut case = Case::new(|w| leftover(w, LEFT)).await;
    fs::create_dir_all(&case.folder).unwrap();
    let in_the_way = case.folder.join(&case.w.hash);
    fs::write(&in_the_way, b"").unwrap();
    case.turn_on(&case.folder).await;
    assert_eq!((case.w.seed().parts, case.w.have().await.as_slice()), (None, &HAVE[..]));
    assert_eq!(tree(&case.w.home()), ["a.bin", LEFT, "c.bin"]);
    fs::remove_file(&in_the_way).unwrap();
    case.w.reopen().await;
    case.round().await;
    assert_eq!(fs::read(case.part()).unwrap(), case.ends());
    case.w.sound(&HAVE, &["a.bin", "c.bin"]).await;
    case.w.close().await;
}

/// The drive is not asked for what was never written: gigabytes of a file made for its ends.
#[test]
fn a_hole_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.mkv.!qB");
    let file = fs::File::create(&path).unwrap();
    #[cfg(windows)]
    librqbit::storage::filesystem::mark_file_sparse(&file);
    use librqbit::storage::filesystem::OurFileExt as _;
    let length = 8 << 30;
    file.set_len(length).unwrap();
    file.pwrite_all(0, &[1; 1000]).unwrap();
    file.pwrite_all(length - 1000, &[1; 1000]).unwrap();
    let ends: KeptEnds = serde_json::from_str(r#"{"head":1000,"tail":1000}"#).unwrap();
    let asked = std::sync::atomic::AtomicUsize::new(0);
    let look = || {
        asked.store(0, Ordering::Relaxed);
        has_only_ends(&path, &ends, length, &|| {
            asked.fetch_add(1, Ordering::Relaxed);
            false
        })
    };
    assert!(look());
    // Once for each stretch that is read. A Mac may have given the file its room after all.
    let reads = asked.load(Ordering::Relaxed);
    assert!(cfg!(target_os = "macos") || reads <= 4, "{reads}");
    file.pwrite_all(length / 2, b"x").unwrap();
    assert!(!look());
    assert!(!has_only_ends(&path, &ends, length, &|| true), "stopped, nothing is known");
}

/// A torrent is removed and added again at once: its small files, on their way out, are the new one's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_torrent_that_is_back_at_once_keeps_its_parts() {
    let mut case = Case::new(|w| leftover(w, LEFT)).await;
    case.turn_on(&case.folder).await;
    let (sh, hash) = (case.sh().clone(), case.w.hash.clone());
    let leaves = || drop(sh.parts.leaving.lock().insert(hash.clone(), case.folder.clone()));
    leaves();
    sh.parts_come(&hash, &case.folder.join("..").join("Parts"));
    sweep_leaving(&sh.parts.leaving, &hash);
    assert_eq!(fs::read(case.part()).unwrap(), case.ends());
    // With another folder it has no use for them.
    leaves();
    sh.parts_come(&hash, &case.w.home());
    sweep_leaving(&sh.parts.leaving, &hash);
    assert!(!case.folder.join(&hash).exists() && sh.parts.leaving.lock().is_empty());
    drop(sh);
    case.w.close().await;
}
