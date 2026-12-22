//! "Use existing folder…" (issue #14): the folder chosen is only read, the list names it only
//! once its files are checked, and a folder pointed at by hand stays where the owner has it.

use super::*;
use crate::adding::AddOptions;
use librqbit::{CreateTorrentOptions, create_torrent, spawn_utils::BlockingSpawner};
use std::{fs, sync::LazyLock};
use tokio::sync::Semaphore;

/// Checks held before they read, by info hash, until a test lets them go on. Tests run side by side, so
/// a test that holds one makes a torrent of a name no other test uses: with the same files and name
/// two tests share the info hash, and one would take or lift the other's gate.
static GATES: LazyLock<Mutex<HashMap<String, Arc<Semaphore>>>> = LazyLock::new(Default::default);

pub(super) async fn wait_at_gate(hash: &str, shutdown: &CancellationToken) {
    let gate = GATES.lock().get(hash).cloned();
    if let Some(gate) = gate {
        tokio::select! {
            _ = gate.acquire() => {}
            _ = shutdown.cancelled() => {}
        }
    }
}

fn hold(hash: &str) -> Arc<Semaphore> {
    let gate = Arc::new(Semaphore::new(0));
    GATES.lock().insert(hash.to_owned(), gate.clone());
    gate
}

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

/// The files of the torrent "Set": a.bin in pieces 0-1, b/b.bin in 2-4, c.bin in 5-6.
fn set_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("a.bin", noise(1, 2 * PIECE)),
        ("b/b.bin", noise(2, 3 * PIECE)),
        ("c.bin", noise(3, PIECE + 100)),
    ]
}

fn put(folder: &Path, files: &[(&str, Vec<u8>)]) {
    for (name, data) in files {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
}

/// A torrent named `name` of `files`, made from a copy in `root/made`; its .torrent file and
/// info hash.
async fn make(root: &Path, name: &str, files: &[(&str, Vec<u8>)]) -> (PathBuf, String) {
    let source = root.join("made").join(name);
    put(&source, files);
    let created = create_torrent(
        &source,
        CreateTorrentOptions {
            piece_length: Some(PIECE as u32),
            ..Default::default()
        },
        &BlockingSpawner::new(2),
    )
    .await
    .unwrap();
    let file = root.join(format!("{name}.torrent"));
    fs::write(&file, created.as_bytes().unwrap()).unwrap();
    fs::remove_dir_all(root.join("made")).unwrap();
    (file, created.as_info().info_hash.as_string())
}

fn offline(root: &Path) -> Engine {
    let config = Config {
        data_dir: Some(root.join("state")),
        ..Config::default()
    };
    let probe = Arc::new(crate::SystemProbe::new(config.interface.clone()));
    Engine::start_offline(config, probe, tokio::runtime::Handle::current()).unwrap()
}

async fn add(engine: &Engine, torrent: &Path, kind: Kind, folder: PathBuf) -> String {
    engine
        .add_request(AddRequest {
            source: Source::File(torrent.to_owned()),
            kind,
            folder,
            only_files: None,
            start_paused: true,
            ratio_limit: None,
            opts: AddOptions::default(),
        })
        .await
        .unwrap()
}

/// What is in `folder`, all the way down: every path with its size and time of change.
fn picture(folder: &Path) -> Vec<(PathBuf, bool, u64, SystemTime)> {
    let mut all = Vec::new();
    let mut todo = vec![folder.to_owned()];
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let meta = fs::symlink_metadata(entry.path()).unwrap();
            if meta.is_dir() {
                todo.push(entry.path());
            }
            all.push((entry.path(), meta.is_dir(), meta.len(), meta.modified().unwrap()));
        }
    }
    all.sort();
    all
}

/// The saved piece data of a torrent, as the session keeps it: here it says every piece is there.
fn plant_pieces(root: &Path, kind: Kind, hash: &str) -> PathBuf {
    let id = Id20::from_str(hash).unwrap();
    let folder = match kind {
        Kind::Intake => "session-intake",
        Kind::Air => "session",
    };
    let path = root.join("state").join(folder).join(format!("{id:?}.bitv"));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, [0xFF; 1]).unwrap();
    path
}

fn saved(root: &Path, hash: &str) -> Seed {
    let store = Store::load(root.join("state/seeds.json")).unwrap();
    store.seeds.into_iter().find(|s| s.info_hash == hash).unwrap()
}

fn row(engine: &Engine, hash: &str) -> TorrentRow {
    let snap = engine.snapshot();
    snap.torrents.iter().find(|t| t.info_hash == hash).unwrap().clone()
}

async fn wait_checking(engine: &Engine, hash: &str) {
    for _ in 0..500 {
        if engine.shared.verifying.lock().contains_key(hash) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the check did not begin");
}

/// All its files are there under another folder name: it goes on from there, done, and the
/// folder, only read, is as it was; the old saved pieces are gone with the old folder.
#[tokio::test]
async fn all_found_goes_on_from_there() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = set_files();
    let (torrent, hash) = make(root, "Set", &files).await;
    let engine = offline(root);
    let hash = {
        let added = add(&engine, &torrent, Kind::Intake, root.join("in")).await;
        assert_eq!(added, hash);
        added
    };
    let old_pieces = plant_pieces(root, Kind::Intake, &hash);
    let there = root.join("elsewhere").join("My copy");
    put(&there, &files);
    let before = picture(&root.join("elsewhere"));

    let look = engine.look_at_folder(&hash, there.clone()).await.unwrap();
    let seen = (look.folder.clone(), look.total, look.sized, look.missing());
    assert_eq!(seen, (there.clone(), 3, 3, 0));
    let found = engine.use_folder(&hash, there.clone()).await.unwrap();
    assert_eq!((found.total, found.found, found.verified), (3, 3, 3));
    assert!(found.is_complete(), "{found:?}");
    assert_eq!(found.summary(), "Found 3 of 3 files: 3 checked by their hashes");

    assert_eq!(picture(&root.join("elsewhere")), before, "not a byte, size or time changed");
    assert!(!root.join("in").join("Set").exists(), "the old folder is not made");
    assert!(!old_pieces.exists(), "the old folder's pieces are not vouched for");
    let seed = saved(root, &hash);
    assert_eq!(seed.folder, there);
    assert_eq!(seed.root, Some(Root::Found));
    assert!(seed.folder_by_hand && !seed.auto_tmm);
    assert_eq!((seed.found_part, seed.pause_reason), (None, None));
    assert!(seed.finished_unix.is_some());
    let r = row(&engine, &hash);
    assert!(r.folder_by_hand && r.found_part.is_none());
    assert!(engine.shared.moving.lock().is_empty());
    assert!(engine.shared.verifying.lock().is_empty());
}

/// A part of the files: the list names the folder, the download stays paused with what was found
/// until "Download the rest here"; a saved record that says every piece is there counts for
/// nothing, every piece is read.
#[tokio::test]
async fn a_part_found_waits_for_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = set_files();
    let (torrent, hash) = make(root, "Set", &files).await;
    let engine = offline(root);
    add(&engine, &torrent, Kind::Intake, root.join("in")).await;
    plant_pieces(root, Kind::Intake, &hash);
    let there = root.join("Set");
    let mut part = files.clone();
    part.pop(); // c.bin is missing
    part[1].1[PIECE + 5] ^= 0xFF; // b/b.bin has a broken piece in the middle
    put(&there, &part);
    let before = picture(&there);

    let found = engine.use_folder(&hash, root.to_owned()).await.unwrap();
    assert_eq!(found.folder, there, "the torrent's folder in the one chosen");
    assert_eq!((found.total, found.found, found.verified, found.partly), (3, 2, 1, 1));
    assert_eq!(found.verified_bytes, 4 * PIECE as u64);
    assert_eq!(
        found.summary(),
        "Found 2 of 3 files: 1 checked by their hashes, 1 only in part; 1 missing"
    );
    assert_eq!(picture(&there), before);
    assert!(!there.join("c.bin").exists(), "nothing is made there");

    let seed = saved(root, &hash);
    assert_eq!(seed.folder, there);
    assert_eq!(seed.found_part.as_ref(), Some(&found));
    assert_eq!(seed.pause_reason, Some(PauseReason::Manual));
    assert!(seed.finished_unix.is_none() && seed.folder_by_hand);
    assert_eq!(row(&engine, &hash).found_part, Some(found));

    // It does not start by itself, by a resume or by force.
    let err = engine.pause_one(&hash, false).await.unwrap_err();
    assert!(format!("{err:#}").contains("Download the rest here"), "{err:#}");
    let err = engine.set_forced(&hash, true).await.unwrap_err();
    assert!(format!("{err:#}").contains("Download the rest here"), "{err:#}");
    engine.pause_all(None, false).await.unwrap();
    assert!(engine.shared.seed(&hash).unwrap().paused);

    engine.download_rest(&hash).await.unwrap();
    let seed = saved(root, &hash);
    assert_eq!((seed.found_part, seed.pause_reason), (None, None));
    assert_eq!(seed.folder, there);
}

/// Nothing of it there, or nothing of it right: refused with the reason, and the list, the
/// folder and the saved pieces are as they were.
#[tokio::test]
async fn nothing_found_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = set_files();
    let (torrent, hash) = make(root, "Set", &files).await;
    let engine = offline(root);
    add(&engine, &torrent, Kind::Intake, root.join("in")).await;
    let pieces = plant_pieces(root, Kind::Intake, &hash);
    let list = fs::read(root.join("state/seeds.json")).unwrap();

    let empty = root.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let err = engine.use_folder(&hash, empty.clone()).await.unwrap_err();
    assert!(format!("{err:#}").contains("None of the files"), "{err:#}");
    assert!(picture(&empty).is_empty());

    // The same names and sizes, other bytes.
    let other = root.join("other");
    let wrong: Vec<_> = files
        .iter()
        .enumerate()
        .map(|(i, (name, data))| (*name, noise(10 + i as u64, data.len())))
        .collect();
    put(&other, &wrong);
    let before = picture(&other);
    let err = engine.use_folder(&hash, other.clone()).await.unwrap_err();
    let text = format!("{err:#}");
    assert!(text.contains("Not a piece of its files in"), "{text}");
    assert!(text.contains("Nothing was changed"), "{text}");
    assert_eq!(picture(&other), before);

    let err = engine.use_folder(&hash, root.join("in/Set")).await.unwrap_err();
    assert!(format!("{err:#}").contains("None of the files"), "{err:#}");

    assert_eq!(fs::read(root.join("state/seeds.json")).unwrap(), list);
    assert!(pieces.exists(), "its saved pieces stay");
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.folder, root.join("in/Set"));
    assert!(!seed.folder_by_hand && seed.found_part.is_none());
    assert!(engine.shared.moving.lock().is_empty());
    assert!(engine.shared.verifying.lock().is_empty());
}

/// While its files are read the list still names the old folder: a crash then (here: a copy of
/// the program's data taken then, started again) finds the torrent where it was. Meanwhile it
/// shows as checking and takes no other command on its files.
#[tokio::test]
async fn a_crash_during_the_check_leaves_the_list_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = set_files();
    let (torrent, hash) = make(root, "Crash", &files).await;
    let engine = offline(root);
    add(&engine, &torrent, Kind::Intake, root.join("in")).await;
    let pieces = plant_pieces(root, Kind::Intake, &hash);
    let there = root.join("copy");
    put(&there, &files);

    let gate = hold(&hash);
    let task = tokio::spawn(engine.use_folder(&hash, there.clone()));
    wait_checking(&engine, &hash).await;
    assert!(matches!(row(&engine, &hash).state, SeedState::Checking { .. }));
    let err = engine.move_storage(&hash, root.join("out")).await.unwrap_err();
    assert!(format!("{err:#}").contains("are being checked"), "{err:#}");
    let err = engine.use_folder(&hash, there.clone()).await.unwrap_err();
    assert!(format!("{err:#}").contains("are being checked"), "{err:#}");
    assert_eq!(saved(root, &hash).folder, root.join("in/Crash"));
    assert!(pieces.exists());

    // The program's data as a crash now would leave it.
    let crashed = root.join("crashed");
    fs::create_dir_all(crashed.join("state")).unwrap();
    fs::copy(root.join("state/seeds.json"), crashed.join("state/seeds.json")).unwrap();
    fs::copy(&torrent, crashed.join("Crash.torrent")).unwrap();
    let again = offline(&crashed);
    let seed = again.shared.seed(&hash).unwrap();
    assert_eq!(seed.folder, root.join("in/Crash"));
    assert!(!seed.folder_by_hand && seed.found_part.is_none());
    again.shutdown().await;

    gate.add_permits(1);
    let found = task.await.unwrap().unwrap();
    assert!(found.is_complete());
    assert_eq!(saved(root, &hash).folder, there);
    GATES.lock().remove(&hash);
}

/// A pause while its files are read stops the check: it stays where it was, as it was.
#[tokio::test]
async fn a_pause_stops_the_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = set_files();
    let (torrent, hash) = make(root, "Pause", &files).await;
    let engine = offline(root);
    add(&engine, &torrent, Kind::Intake, root.join("in")).await;
    engine.pause_one(&hash, false).await.unwrap();
    let there = root.join("copy");
    put(&there, &files);

    let gate = hold(&hash);
    let task = tokio::spawn(engine.use_folder(&hash, there.clone()));
    wait_checking(&engine, &hash).await;
    engine.pause_one(&hash, true).await.unwrap();
    gate.add_permits(1);
    let err = task.await.unwrap().unwrap_err();
    assert!(format!("{err:#}").contains("The check was stopped"), "{err:#}");
    let seed = saved(root, &hash);
    assert_eq!(seed.folder, root.join("in/Pause"));
    assert_eq!(seed.pause_reason, Some(PauseReason::Manual));
    assert!(!seed.folder_by_hand);
    assert!(engine.shared.moving.lock().is_empty());
    assert!(engine.shared.verifying.lock().is_empty());
    GATES.lock().remove(&hash);
}

/// Air goes the same way: the list names the new folder only after the check (before, it was
/// written first), and only complete originals: a broken piece is refused.
#[tokio::test]
async fn air_is_pointed_at_a_folder_only_after_its_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = set_files();
    let (torrent, hash) = make(root, "Held", &files).await;
    let engine = offline(root);
    put(&root.join("air/Held"), &files);
    add(&engine, &torrent, Kind::Air, root.join("air")).await;
    let first = engine.shared.seed(&hash).unwrap().folder;
    assert_eq!(first, root.join("air/Held"));

    // Moved by hand, one piece broken on the way: refused, it stays.
    let mut broken = files.clone();
    broken[0].1[3] ^= 1;
    put(&root.join("moved/Held"), &broken);
    let err = engine.use_folder(&hash, root.join("moved")).await.unwrap_err();
    assert!(format!("{err:#}").contains("Air seeds only complete originals"), "{err:#}");
    assert_eq!(saved(root, &hash).folder, first);

    // A file missing: refused before anything is read.
    fs::remove_file(root.join("moved/Held/c.bin")).unwrap();
    let err = engine.use_folder(&hash, root.join("moved")).await.unwrap_err();
    assert!(format!("{err:#}").contains("found 2 of 3 files"), "{err:#}");

    put(&root.join("moved/Held"), &files);
    let gate = hold(&hash);
    let task = tokio::spawn(engine.use_folder(&hash, root.join("moved")));
    wait_checking(&engine, &hash).await;
    assert_eq!(saved(root, &hash).folder, first, "not written before the check");
    gate.add_permits(1);
    task.await.unwrap().unwrap();
    let seed = saved(root, &hash);
    assert_eq!(seed.folder, root.join("moved/Held"));
    assert_eq!(seed.root, Some(Root::Found));
    assert!(!seed.folder_by_hand, "Air's folders are never moved anyway");
    GATES.lock().remove(&hash);
}

async fn pointed(root: &Path) -> (Engine, String, PathBuf) {
    let files = set_files();
    let (torrent, hash) = make(root, "Set", &files).await;
    let engine = offline(root);
    add(&engine, &torrent, Kind::Intake, root.join("in")).await;
    let there = root.join("mine").join("Films");
    put(&there, &files);
    engine.use_folder(&hash, there.clone()).await.unwrap();
    (engine, hash, there)
}

/// A folder pointed at by hand is not moved when finished, nor into its category's folder.
#[tokio::test]
async fn a_folder_pointed_at_by_hand_stays_put() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, there) = pointed(root).await;
    let sh = &engine.shared;
    let out = root.join("done");
    sh.store.lock().settings.move_completed_to = Some(out.clone());
    let seed = sh.seed(&hash).unwrap();
    assert_eq!(seed.done_folder(Some(&out)), None);
    sh.pending_moves.lock().push_back(PendingMove {
        hash: hash.clone(),
        from: there.clone(),
        finished_unix: seed.finished_unix.unwrap(),
        done_event: false,
    });
    sh.run_pending_moves().await;
    assert_eq!(sh.seed(&hash).unwrap().folder, there);
    assert!(!out.exists());

    sh.store.lock().settings.adding.save_path = Some(root.join("auto"));
    let err = engine.set_auto_tmm(&hash, true).await.unwrap_err();
    assert!(format!("{err:#}").contains("pointed at by hand"), "{err:#}");
    engine
        .set_categories(vec![Category::new("films", Some(root.join("films")))])
        .await
        .unwrap();
    engine
        .set_torrent_meta(&hash, None, Some("films".into()), Vec::new())
        .await
        .unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!((seed.folder, seed.auto_tmm), (there.clone(), false));
    assert!(fs::read_dir(&there).unwrap().count() == 3);
}

/// Removed with its files, the folder it was pointed at stays, even empty.
#[tokio::test]
async fn its_folder_stays_when_its_files_are_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, there) = pointed(root).await;
    engine.remove(&hash, true).await.unwrap();
    assert!(!there.join("a.bin").exists() && !there.join("b/b.bin").exists());
    assert!(there.is_dir(), "the owner's folder stays");
}

/// "Move files" makes a folder for it at the new place: that one is its own (it goes once
/// empty), and it is still not moved when finished.
#[tokio::test]
async fn a_move_makes_the_new_folder_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, there) = pointed(root).await;
    engine.move_storage(&hash, root.join("out")).await.unwrap();
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.folder, root.join("out/Films"));
    assert_eq!(seed.root, Some(Root::Own));
    assert!(seed.folder_by_hand, "the place is still the owner's choice");
    assert_eq!(fs::read(root.join("out/Films/c.bin")).unwrap(), set_files()[2].1);
    assert!(!there.join("c.bin").exists());
    engine.remove(&hash, true).await.unwrap();
    assert!(!root.join("out/Films").exists(), "its own folder goes with the files");
    assert!(root.join("out").is_dir());
}

/// Both a file and its unfinished name there: deleting the files is refused, nothing is lost.
#[tokio::test]
async fn both_names_of_a_file_refuse_its_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, there) = pointed(root).await;
    fs::write(there.join("a.bin.!qB"), b"other").unwrap();
    let err = engine.remove(&hash, true).await.unwrap_err();
    assert!(format!("{err:#}").contains("Both"), "{err:#}");
    assert!(there.join("a.bin").exists() && there.join("a.bin.!qB").exists());
    assert!(engine.shared.seed(&hash).is_ok());
}

/// A whole file whose only piece it shares with a missing one cannot be checked: it is said so,
/// not called broken.
#[tokio::test]
async fn a_file_sharing_its_piece_with_a_missing_one_is_unchecked() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = vec![
        ("x.bin", noise(5, PIECE + 10)),
        ("y.bin", noise(6, 100)),
        ("z.bin", noise(7, 2 * PIECE)),
    ];
    let (torrent, hash) = make(root, "Mixed", &files).await;
    let engine = offline(root);
    add(&engine, &torrent, Kind::Intake, root.join("in")).await;
    let there = root.join("Mixed");
    put(&there, &files[1..]);
    // y.bin lies in piece 1 with the end of x.bin, which is missing; z.bin begins in it too.
    let found = engine.use_folder(&hash, there.clone()).await.unwrap();
    assert_eq!((found.found, found.unchecked, found.partly), (2, 1, 1), "{found:?}");
    assert!(found.summary().contains("1 could not be checked"), "{}", found.summary());
}
