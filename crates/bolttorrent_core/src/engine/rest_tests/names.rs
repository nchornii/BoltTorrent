//! Issues #43 and #44: files that lie on the disk under other names than the list reads are found
//! there, and nothing of them is downloaded, renamed or moved.

use std::collections::BTreeMap;

use super::*;
use crate::{
    engine::{
        again::FilesLost,
        found_names::{Names, look_for},
    },
    store::NAMES_NOW,
};

/// A name as a torrent has it: its bytes, and the UTF-8 beside them when there is one.
type Name = (Vec<u8>, Option<&'static str>);

/// CP1251 with UTF-8 beside it, as Tixati 3.44 writes it.
fn tixati(name: &'static str) -> Name {
    let bytes = name.chars().map(|c| match c {
        'А'..='я' => (c as u32 - 'А' as u32 + 0xC0) as u8,
        c => u8::try_from(c).unwrap(),
    });
    (bytes.collect(), Some(name))
}

/// The same without the UTF-8.
fn only_bytes(name: &[u8]) -> Name {
    (name.to_vec(), None)
}

fn text(b: &[u8]) -> Vec<u8> {
    [format!("{}:", b.len()).as_bytes(), b].concat()
}

/// A torrent of these files with their real pieces. Without a name it is of the first file alone.
async fn torrent(root: &Path, name: Option<&Name>, files: &[(Name, Vec<u8>)]) -> Vec<u8> {
    let all = root.join("made.bin");
    std::fs::write(&all, files.iter().flat_map(|(_, data)| data.clone()).collect::<Vec<u8>>())
        .unwrap();
    let options = librqbit::CreateTorrentOptions {
        piece_length: Some(PIECE as u32),
        ..Default::default()
    };
    let spawner = librqbit::spawn_utils::BlockingSpawner::new(2);
    let made = librqbit::create_torrent(&all, options, &spawner).await.unwrap();
    std::fs::remove_file(&all).unwrap();
    let pieces = made.as_info().info.data.pieces.as_ref().to_vec();
    let named = |key: &str, name: &Name| {
        let mut out = [text(key.as_bytes()), text(&name.0)].concat();
        if let Some(utf8) = name.1 {
            out.extend(text(format!("{key}.utf-8").as_bytes()));
            out.extend(text(utf8.as_bytes()));
        }
        out
    };
    let mut out = b"d4:infod".to_vec();
    match name {
        None => {
            out.extend(format!("6:lengthi{}e", files[0].1.len()).bytes());
            out.extend(named("name", &files[0].0));
        }
        Some(name) => {
            out.extend(b"5:filesl");
            for ((plain, utf8), data) in files {
                out.extend(format!("d6:lengthi{}e4:pathl", data.len()).bytes());
                plain.split(|b| *b == b'/').for_each(|p| out.extend(text(p)));
                out.push(b'e');
                if let Some(utf8) = utf8 {
                    out.extend(b"10:path.utf-8l");
                    utf8.split('/').for_each(|p| out.extend(text(p.as_bytes())));
                    out.push(b'e');
                }
                out.push(b'e');
            }
            out.push(b'e');
            out.extend(named("name", name));
        }
    }
    out.extend(format!("12:piece lengthi{PIECE}e6:pieces").bytes());
    out.extend(text(&pieces));
    out.extend(b"ee");
    out
}

/// Its record as a build up to 2.4 wrote it: no word of how its names are read, nor of its root.
fn record_of_2_4(root: &Path, bytes: &[u8]) -> Seed {
    let meta = Metainfo::parse_with(bytes, librqbit::NameRules::Legacy).unwrap();
    if String::from_utf8_lossy(bytes).contains(".utf-8") {
        // The encoding is guessed, and for many names rightly.
        let now = Metainfo::parse(bytes).unwrap();
        let same = meta.files.iter().zip(&now.files).all(|(a, b)| a.path == b.path);
        assert!(!same || meta.name != now.name, "{} is not read wrongly", now.name);
    }
    let file = root.join(format!("{}.torrent", meta.info_hash));
    std::fs::write(&file, bytes).unwrap();
    let mut folder = root.join("in");
    if meta.multi_file {
        folder.push(&meta.name);
    }
    serde_json::from_value(serde_json::json!({
        "info_hash": meta.info_hash, "name": meta.name, "total_bytes": meta.total_bytes,
        "folder": folder, "torrent_file": file, "added_unix": 1, "uploaded_total": 9,
        "paused": false, "kind": "intake", "finished_unix": 5, "seeding_secs": 60,
    }))
    .unwrap()
}

/// The same as 2.5 and 2.6 write it for a torrent that came to them.
fn record_of_2_6(root: &Path, bytes: &[u8]) -> Seed {
    let meta = Metainfo::parse(bytes).unwrap();
    let mut seed = record_of_2_4(root, bytes);
    seed.names = NAMES_NOW;
    seed.root = Some(crate::adding::Root::Own);
    seed.folder.set_file_name(&meta.name);
    seed.name = meta.name;
    seed
}

/// Lost by a check of 2.6.0, which began every file anew and was paused.
fn broken_by_2_6(seed: &mut Seed) {
    seed.finished_unix = None;
    seed.set_pause_reason(Some(PauseReason::Manual));
}

fn put(folder: &Path, rel: &str, data: &[u8]) {
    let path = folder.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

/// What 2.6.0 makes for a file it is going to download: the whole size, and nothing in it.
fn begin(folder: &Path, path: &[String], length: usize) {
    let path = folder.join(path.iter().collect::<PathBuf>());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    #[cfg(windows)]
    librqbit::storage::filesystem::mark_file_sparse(&file);
    file.set_len(length as u64).unwrap();
}

/// Every file under `folder`, with its size and the time of its last change.
fn picture(folder: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut all = Vec::new();
    let mut todo = vec![folder.to_owned()];
    while let Some(dir) = todo.pop() {
        for f in std::fs::read_dir(&dir).unwrap() {
            let path = f.unwrap().path();
            let m = std::fs::metadata(&path).unwrap();
            if m.is_dir() {
                todo.push(path);
            } else {
                all.push((path, m.len(), m.modified().unwrap()));
            }
        }
    }
    all.sort();
    all
}

fn list(b: &Bench, seed: &Seed) {
    let (_, meta) = read_seed_metainfo(seed).unwrap();
    b.sh().metadata.lock().insert(seed.info_hash.clone(), Arc::new(meta));
    b.sh().store.lock().seeds.push(seed.clone());
}

fn data(salt: u64) -> [Vec<u8>; 3] {
    [noise(salt + 1, 3 * PIECE + 11), noise(salt + 2, 2 * PIECE), noise(salt + 3, PIECE + 9)]
}

fn legacy(bytes: &[u8]) -> Vec<Vec<String>> {
    let meta = Metainfo::parse_with(bytes, librqbit::NameRules::Legacy).unwrap();
    meta.files.into_iter().map(|f| f.path).collect()
}

fn mended(seed: &Seed, bytes: &[u8]) -> Option<Seed> {
    match look_for(seed, bytes)? {
        Names::Mended(m) => Some(m.seed),
        Names::Partly { folder, found } => panic!("only {found} in {}", folder.display()),
    }
}

/// The torrents of issue #43: the names inside were read wrongly (all, or some), the files lie
/// under their UTF-8 names, and 2.6.0 has begun them all anew beside them. The record takes
/// today's names, its files are checked while it stands paused, and it is complete; what 2.6.0
/// began stays where it is, and the journal names it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_old_record_read_wrongly_finds_its_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let [one, two, three] = data(200);
    let files = [
        (tixati("Скриншоты/Вид 1.png"), one.clone()),
        (tixati("Скриншоты/Вид 2.png"), two.clone()),
        (only_bytes(b"readme.txt"), three.clone()),
    ];
    let bytes = torrent(root, Some(&only_bytes(b"Pack")), &files).await;
    let mut seed = record_of_2_4(root, &bytes);
    let old = legacy(&bytes);
    assert!(old[0][0] != "Скриншоты" && old[2] == ["readme.txt"]);
    broken_by_2_6(&mut seed);
    let folder = seed.folder.clone();
    put(&folder, "Скриншоты/Вид 1.png", &one);
    put(&folder, "Скриншоты/Вид 2.png", &two);
    put(&folder, "readme.txt", &three);
    begin(&folder, &old[0], one.len());
    begin(&folder, &old[1], two.len());
    let before = picture(&folder);

    let b = Bench::new(root, 1).await;
    b.sh().store.lock().settings.incomplete_ext = false;
    list(&b, &seed);
    b.attach(&seed, Vec::new()).await;
    let record = b.sh().seed(&seed.info_hash).unwrap();
    assert_eq!((record.names, record.renames.len()), (NAMES_NOW, 0));
    assert_eq!((&record.folder, record.name.as_str()), (&folder, "Pack"));
    assert_eq!(record.pause_reason, Some(PauseReason::Manual), "paused by hand, it stays so");
    let said = b.engine.events();
    let said = said.iter().find(|e| e.kind == EventKind::CheckDone).unwrap();
    assert!(said.text.starts_with("Its files were found under the names"), "{}", said.text);
    assert!(said.text.contains("3 of 3") && said.text.contains("2 files, such as"), "{}", said.text);
    assert!(said.text.contains(&old[0][0]), "{}", said.text);

    b.engine.set_paused(&seed.info_hash, false).await.unwrap();
    b.until("it seeds", || b.row(&seed).state == SeedState::Seeding).await;
    assert_eq!(b.downloaded(&seed).await, 0);
    assert_eq!(picture(&folder), before, "read, never written, renamed or moved");
    assert_eq!(b.told(EventKind::DownloadDone), 0);
    b.stop().await;
}

/// The names from the .torrent are wrong for the folder too: the record goes to the folder beside
/// it that has the right name, whatever it was doing. The wrong one is not made.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_read_wrongly_is_found_beside() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let [one, two, three] = data(210);
    let files = [
        (tixati("Х ТВ 3"), one.clone()),
        (only_bytes(b"b.bin"), two.clone()),
        (tixati("Скриншоты/1.txt"), three.clone()),
    ];
    let bytes = torrent(root, Some(&tixati("Сайтрипы")), &files).await;
    let seed = record_of_2_4(root, &bytes);
    let right = root.join("in/Сайтрипы");
    assert_ne!(seed.folder, right);
    put(&right, "Х ТВ 3", &one);
    put(&right, "b.bin", &two);
    put(&right, "Скриншоты/1.txt", &three);
    let before = picture(&root.join("in"));

    let b = Bench::new(root, 1).await;
    list(&b, &seed);
    b.attach(&seed, Vec::new()).await;
    b.until("it seeds", || b.row(&seed).state == SeedState::Seeding).await;
    let record = b.sh().seed(&seed.info_hash).unwrap();
    assert_eq!((record.names, record.name.as_str()), (NAMES_NOW, "Сайтрипы"));
    assert_eq!(record.folder, right);
    assert!(record.renames.is_empty());
    assert_eq!(record.finished_unix, Some(5));
    assert_eq!(picture(&root.join("in")), before);
    assert!(!seed.folder.exists());

    // A restart reads the same from the saved list.
    let saved = Store::load(root.join("state/seeds.json")).unwrap();
    let saved = saved.find(&seed.info_hash).unwrap().clone();
    assert!(look_for(&saved, &bytes).is_none());
    assert!(attach::prepare(&saved, &b.sh().data_dir, &mut look::Look::default()).is_ok());
    b.stop().await;
}

/// The torrents of issue #44: Windows-1252 without UTF-8 beside it, which qBittorrent wrote with
/// "_". Brought over by 2.6.0, which began those files under the names it read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_qbittorrent_named_are_found() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let [one, two, three] = data(220);
    let files = [
        (only_bytes(b"The week\x92s end.zip"), one.clone()),
        (only_bytes(b"plain.zip"), two.clone()),
        (only_bytes(b"\x91Quoted\x92 name.zip"), three.clone()),
    ];
    let bytes = torrent(root, Some(&only_bytes(b"Pack")), &files).await;
    let mut seed = record_of_2_6(root, &bytes);
    let read = Metainfo::parse(&bytes).unwrap();
    assert_eq!(read.files[0].path, ["The week’s end.zip"]);
    broken_by_2_6(&mut seed);
    seed.set_pause_reason(None);
    let folder = seed.folder.clone();
    put(&folder, "The week_s end.zip", &one);
    put(&folder, "plain.zip", &two);
    put(&folder, "_Quoted_ name.zip", &three);
    begin(&folder, &read.files[0].path, one.len());
    begin(&folder, &read.files[2].path, three.len());
    let before = picture(&folder);

    let b = Bench::new(root, 1).await;
    b.sh().store.lock().settings.incomplete_ext = false;
    list(&b, &seed);
    b.attach(&seed, Vec::new()).await;
    b.until("it seeds", || b.row(&seed).state == SeedState::Seeding).await;
    let record = b.sh().seed(&seed.info_hash).unwrap();
    let renames: Vec<_> = record.renames.iter().map(|(i, p)| (*i, p.join("/"))).collect();
    let named = |i: usize, name: &str| (i, name.to_owned());
    assert_eq!(renames, [named(0, "The week_s end.zip"), named(2, "_Quoted_ name.zip")]);
    assert_eq!(record.downloaded_total, 0);
    assert_eq!(picture(&folder), before);
    b.stop().await;
}

/// It was complete, its names are found and a file of it is gone all the same: it stands and says
/// so, with its right names in the list. Told to download again, only that file comes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn found_but_for_one_file_it_stands() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let [one, two, three] = data(230);
    let files = [
        (tixati("Первый.zip"), one.clone()),
        (tixati("Второй.zip"), two.clone()),
        (tixati("Третий.zip"), three),
    ];
    let bytes = torrent(root, Some(&only_bytes(b"Pack")), &files).await;
    let mut seed = record_of_2_4(root, &bytes);
    broken_by_2_6(&mut seed);
    seed.set_pause_reason(None);
    let folder = seed.folder.clone();
    put(&folder, "Первый.zip", &one);
    put(&folder, "Второй.zip", &two);
    let before = picture(&folder);
    let b = Bench::new(root, 1).await;
    list(&b, &seed);
    b.attach(&seed, Vec::new()).await;
    b.tick().await;
    let row = b.row(&seed);
    assert_eq!(row.state, SeedState::Error);
    assert!(row.error.unwrap().starts_with("1 of 3 files are not in "));
    let record = b.sh().seed(&seed.info_hash).unwrap();
    assert!(record.names == NAMES_NOW && record.finished_unix.is_some());
    // The check says the same, and it makes nothing.
    let error = b.engine.recheck(&seed.info_hash).await.unwrap_err();
    assert!(error.is::<FilesLost>(), "{error:#}");
    assert_eq!(picture(&folder), before);
    b.engine.download_again(&seed.info_hash).await.unwrap();
    b.until("what is there is checked", || {
        b.row(&seed).progress_bytes >= (one.len() + two.len()) as u64 - 2 * P
    })
    .await;
    b.stop().await;
}

/// "Use existing folder…" takes the folder the torrent has already when the files in it have other
/// names than the list reads: today's of the torrent, or qBittorrent's, in its own folder or in
/// the one above. With nothing new in it that folder is refused as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_folder_it_has_is_taken_for_other_names() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let [one, two, three] = data(250);
    let files = [
        (tixati("ТВ 01.mkv"), one.clone()),
        (tixati("ТВ 02.mkv"), two.clone()),
        (only_bytes(b"end\x92s.zip"), three.clone()),
    ];
    let bytes = torrent(root, Some(&only_bytes(b"Pack\x92s")), &files).await;
    let seed = record_of_2_4(root, &bytes);
    let b = Bench::new(root, 1).await;
    list(&b, &seed);
    let hash = seed.info_hash.as_str();
    // Its own folder, named rightly by the old reading, its files not.
    put(&seed.folder, "ТВ 01.mkv", &one);
    put(&seed.folder, "ТВ 02.mkv", &two);
    begin(&seed.folder, &legacy(&bytes)[2], three.len());
    put(&seed.folder, "end_s.zip", &three);
    let before = picture(&seed.folder);
    let look = b.engine.look_at_folder(hash, seed.folder.clone()).await.unwrap();
    assert_eq!((look.sized, look.total), (3, 3));
    let found = b.engine.use_folder(hash, seed.folder.clone()).await.unwrap();
    assert!(found.is_complete(), "{found:?}");
    let record = b.sh().seed(hash).unwrap();
    assert_eq!((&record.folder, record.names), (&seed.folder, NAMES_NOW));
    assert_eq!(record.renames, BTreeMap::from([(2, vec!["end_s.zip".to_owned()])]));
    assert!(!record.folder_by_hand, "the folder is the one it had");
    let error = b.engine.use_folder(hash, seed.folder.clone()).await.unwrap_err();
    assert!(error.to_string().contains("already"), "{error:#}");
    b.until("it seeds", || b.row(&seed).state == SeedState::Seeding).await;
    assert_eq!(picture(&seed.folder), before);

    // qBittorrent's folder for it, by the folder above.
    let away = root.join("other");
    std::fs::create_dir_all(&away).unwrap();
    let id = TorrentIdOrHash::Hash(b.handle(&seed).info_hash());
    b.sessions.get(Kind::Intake).unwrap().delete(id, false).await.unwrap();
    std::fs::rename(&seed.folder, away.join("Pack_s")).unwrap();
    let found = b.engine.use_folder(hash, away.clone()).await.unwrap();
    assert!(found.is_complete(), "{found:?}");
    let record = b.sh().seed(hash).unwrap();
    assert!(record.folder == away.join("Pack_s") && record.folder_by_hand);
    b.stop().await;
}

/// Each way the names can be wrong, without a session: what the record becomes, or that it stays.
#[tokio::test]
async fn what_an_old_record_becomes() {
    /// The torrent of issue #15.
    const TOP: &str = "Dollhouse.S01.2009.720p.BluRay.DTS.x264-DON - ТВ3";
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let right = root.join("in").join(TOP);
    let [one, two, _] = data(240);
    let files = [(tixati("ТВ 01.zip"), one.clone()), (only_bytes(b"b.bin"), two.clone())];
    let ascii = [(only_bytes(b"a.bin"), one.clone()), (only_bytes(b"b.bin"), two.clone())];
    let clear = || {
        let _ = std::fs::remove_dir_all(root.join("in"));
    };

    // Only the top folder.
    let bytes = torrent(root, Some(&tixati(TOP)), &ascii).await;
    let seed = record_of_2_4(root, &bytes);
    assert!(look_for(&seed, &bytes).is_none(), "nothing there, or the drive is away: it stays");
    put(&right, "a.bin", &one);
    put(&right, "b.bin", &two);
    let to = mended(&seed, &bytes).unwrap();
    assert_eq!((to.folder, to.names), (right.clone(), NAMES_NOW));
    // Given another name by hand, its folder is the only one looked in.
    let given = Seed { folder: root.join("in/Мои"), ..seed.clone() };
    assert!(look_for(&given, &bytes).is_none());
    // Whole in both: it stays with its own.
    put(&seed.folder, "a.bin", &one);
    put(&seed.folder, "b.bin", &two);
    assert!(look_for(&seed, &bytes).is_none());
    // A file only here, the other only there: whose folder is right is not guessed, but told.
    std::fs::remove_file(seed.folder.join("a.bin")).unwrap();
    std::fs::remove_file(right.join("b.bin")).unwrap();
    assert!(matches!(
        look_for(&seed, &bytes),
        Some(Names::Partly { folder, found: 1 }) if folder == right
    ));
    let error = attach::prepare(&seed, root, &mut look::Look::default()).err().unwrap();
    assert!(error.to_string().contains(", but 1 found in "), "{error:#}");
    clear();

    // A single file.
    let bytes = torrent(root, None, &files[..1]).await;
    let seed = record_of_2_4(root, &bytes);
    assert_eq!(seed.folder, root.join("in"));
    put(&seed.folder, "ТВ 01.zip", &one);
    let to = mended(&seed, &bytes).unwrap();
    assert_eq!((to.folder, to.names, to.name.as_str()), (root.join("in"), NAMES_NOW, "ТВ 01.zip"));
    clear();

    // Straight in the chosen folder: only the names inside.
    let bytes = torrent(root, Some(&tixati(TOP)), &files).await;
    let mut seed = record_of_2_4(root, &bytes);
    seed.layout = Some(crate::adding::ContentLayout::NoSubfolder);
    seed.folder = root.join("in");
    put(&seed.folder, "ТВ 01.zip", &one);
    put(&seed.folder, "b.bin", &two);
    assert_eq!(mended(&seed, &bytes).unwrap().folder, root.join("in"));
    clear();

    // Some here and some there in one folder: each is taken where it lies.
    let both = [(tixati("ТВ 01.zip"), one.clone()), (tixati("ТВ 02.zip"), two.clone())];
    let bytes = torrent(root, Some(&only_bytes(b"Pack")), &both).await;
    let seed = record_of_2_4(root, &bytes);
    let old = legacy(&bytes);
    put(&seed.folder, &old[0][0], &one);
    put(&seed.folder, "ТВ 02.zip", &two);
    let to = mended(&seed, &bytes).unwrap();
    assert_eq!(to.names, NAMES_NOW);
    assert_eq!(to.renames, BTreeMap::from([(0, old[0].clone())]));
    clear();

    // Read rightly from the start (a finished one, and one half done under its old names).
    for (length, finished) in [(two.len(), Some(5)), (100, None)] {
        put(&seed.folder, &old[0][0], &one);
        put(&seed.folder, &old[1][0], &two[..length]);
        let seed = Seed { finished_unix: finished, seeding_secs: 0, ..seed.clone() };
        assert!(look_for(&seed, &bytes).is_none());
        clear();
    }
    // The ending of unfinished files on what 2.6.0 began: it is no file of the torrent's.
    let mut seed = Seed { incomplete_suffix: Some(".part".into()), ..seed };
    broken_by_2_6(&mut seed);
    put(&seed.folder, "ТВ 01.zip", &one);
    put(&seed.folder, "ТВ 02.zip", &two);
    begin(&seed.folder, &[format!("{}.part", old[0][0])], one.len());
    let to = mended(&seed, &bytes).unwrap();
    assert!(to.names == NAMES_NOW && to.renames.is_empty() && to.finished_unix.is_some());
    // With the room set aside at once, what it began looks whole.
    clear();
    seed.incomplete_suffix = None;
    for (rel, data) in [("ТВ 01.zip", &one), ("ТВ 02.zip", &two)] {
        put(&seed.folder, rel, data);
    }
    put(&seed.folder, &old[0][0], &vec![0; one.len()]);
    put(&seed.folder, &old[1][0], &vec![0; two.len()]);
    let to = mended(&seed, &bytes).unwrap();
    assert!(to.names == NAMES_NOW && to.renames.is_empty());
    // On its way under both names: the list keeps its own, however little it has.
    clear();
    for name in [&old[0], &old[1], &vec!["ТВ 01.zip".to_owned()], &vec!["ТВ 02.zip".to_owned()]] {
        begin(&seed.folder, name, if name[0].contains("01") { one.len() } else { two.len() });
    }
    assert!(look_for(&seed, &bytes).is_none());
    // The folder of the torrent has such a byte in its name too.
    let odd = [(only_bytes(b"it\x92s.zip"), one.clone()), (only_bytes(b"b.bin"), two.clone())];
    let bytes_1252 = torrent(root, Some(&only_bytes(b"Pack\x92s")), &odd).await;
    let saved = record_of_2_6(root, &bytes_1252);
    assert_eq!(saved.folder, root.join("in").join("Pack’s"));
    put(&root.join("in/Pack_s"), "it_s.zip", &one);
    put(&root.join("in/Pack_s"), "b.bin", &two);
    let to = mended(&saved, &bytes_1252).unwrap();
    assert_eq!((to.folder, to.name.as_str()), (root.join("in").join("Pack_s"), "Pack’s"));
    assert_eq!(to.renames, BTreeMap::from([(0, vec!["it_s.zip".to_owned()])]));
    // Of another size: nothing is taken for it.
    clear();
    put(&seed.folder, "ТВ 01.zip", &one[1..]);
    assert!(look_for(&seed, &bytes).is_none());
}
