//! A torrent's names are read by the rules it was added with (`Seed::names`, issue #15): one
//! added before `name.utf-8` was read finds its files under the names it gave them then.

use super::*;
use std::fs;

fn bstr(b: &[u8]) -> Vec<u8> {
    [format!("{}:", b.len()).as_bytes(), b].concat()
}

/// The torrent of issue #15 as Tixati 3.44 makes it: `name` and `path` in CP1251 beside their
/// `name.utf-8` and `path.utf-8`. Its files have three bytes each.
pub(super) fn tixati(name: &str, files: &[&str]) -> Vec<u8> {
    // CP1251: А…я are 0xC0…0xFF.
    let cp = |s: &str| -> Vec<u8> {
        s.chars()
            .map(|c| match c {
                'А'..='я' => (c as u32 - 'А' as u32 + 0xC0) as u8,
                c => u8::try_from(c).unwrap(),
            })
            .collect()
    };
    let mut list = b"l".to_vec();
    for file in files {
        list.extend(b"d6:lengthi3e4:pathl");
        list.extend(bstr(&cp(file)));
        list.extend(b"e10:path.utf-8l");
        list.extend(bstr(file.as_bytes()));
        list.extend(b"ee");
    }
    list.push(b'e');
    let pieces = files.len().div_ceil(16384 / 3).max(1);
    [
        b"d8:announce10:http://t/a10:created by11:Tixati 3.444:infod5:files".as_slice(),
        &list,
        b"4:name",
        &bstr(&cp(name)),
        b"10:name.utf-8",
        &bstr(name.as_bytes()),
        b"12:piece lengthi16384e6:pieces",
        &bstr(&vec![9u8; 20 * pieces]),
        b"ee",
    ]
    .concat()
}

const SHOW: &str = "Dollhouse.S01.2009.720p.BluRay.DTS.x264-DON - ТВ3";
const FILES: [&str; 2] = ["ТВ 01.mkv", "ТВ 02.mkv"];

/// Adds the torrent of issue #15 to Intake into `root/in`, paused.
async fn add(engine: &Engine, root: &Path) -> String {
    let torrent = root.join("dollhouse.torrent");
    fs::write(&torrent, tixati(SHOW, &FILES)).unwrap();
    fs::create_dir_all(root.join("in")).unwrap();
    engine
        .add_request(AddRequest {
            source: Source::File(torrent),
            kind: Kind::Intake,
            folder: root.join("in"),
            only_files: None,
            start_paused: true,
            ratio_limit: None,
            opts: Default::default(),
        })
        .await
        .unwrap()
}

/// Its names as each of the rules reads them.
fn names(rules: librqbit::NameRules) -> (String, Vec<PathBuf>) {
    let meta = Metainfo::parse_with(&tixati(SHOW, &FILES), rules).unwrap();
    let files = meta.paths().map(|(rel, _)| rel).collect();
    (meta.name, files)
}

#[tokio::test]
async fn a_new_download_is_named_by_name_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let hash = add(&engine, root).await;
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.name, SHOW);
    assert_eq!(seed.folder, root.join("in").join(SHOW));
    assert_eq!(seed.names, crate::store::NAMES_NOW);
    let (_, meta) = read_seed_metainfo(&seed).unwrap();
    assert_eq!(meta.files[1].path, [FILES[1]]);
    assert_eq!(meta.created_by.as_deref(), Some("Tixati 3.44"));
    let saved = fs::read_to_string(root.join("state").join("seeds.json")).unwrap();
    assert!(saved.contains("\"names\": 1"), "{saved}");
}

/// A record of a build that read the plain names only (no `names` in seeds.json): after a
/// restart it reads them so still, and its finished files are found where it put them. Read by
/// the new rules they would not be.
#[tokio::test]
async fn a_record_from_before_keeps_its_names_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (old_name, old_files) = names(librqbit::NameRules::Legacy);
    assert_ne!(old_name, SHOW, "the old guess got the name wrong");
    let (_, new_files) = names(librqbit::NameRules::Utf8);
    assert_ne!(old_files, new_files);
    let old_folder = root.join("in").join(&old_name);
    {
        let engine = offline(root);
        let hash = add(&engine, root).await;
        // What the old build wrote: the name it read, its folder, no rules.
        engine
            .shared
            .edit_seed(&hash, |s| {
                s.names = 0;
                s.name = old_name.clone();
                s.folder = old_folder.clone();
                s.finished_unix = Some(2);
                Ok(())
            })
            .unwrap();
        let saved = fs::read_to_string(root.join("state").join("seeds.json")).unwrap();
        assert!(!saved.contains("\"names\""), "an old record has none");
    }
    for rel in &old_files {
        fs::create_dir_all(old_folder.join(rel).parent().unwrap()).unwrap();
        fs::write(old_folder.join(rel), b"abc").unwrap();
    }

    let engine = offline(root);
    let seed = engine.shared.store.lock().seeds[0].clone();
    assert_eq!(seed.name_rules(), librqbit::NameRules::Legacy);
    let mut look = look::Look::default();
    let prepared = attach::prepare(&seed, engine.data_dir(), &mut look).unwrap();
    let found: Vec<_> = prepared.meta.paths().map(|(rel, _)| rel).collect();
    assert_eq!(found, old_files);
    assert!(
        prepared.found.iter().all(|(_, on_disk)| on_disk.is_some()),
        "{:?}",
        prepared.found
    );

    // Read by the new rules, the same record would miss its files.
    let renewed = Seed {
        names: crate::store::NAMES_NOW,
        ..seed.clone()
    };
    let missed = attach::prepare(&renewed, engine.data_dir(), &mut look::Look::default());
    assert!(missed.is_err());
}

/// A file of an old record renamed to its name by the new rules: kept as a rename, since the
/// record reads its own name the old way (the rename used to be dropped as "its own name", and
/// the file was looked for under the old one after a restart).
#[tokio::test]
async fn a_rename_in_an_old_record_is_kept_against_its_own_names() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (old_name, old_files) = names(librqbit::NameRules::Legacy);
    let old_folder = root.join("in").join(&old_name);
    let engine = offline(root);
    let hash = add(&engine, root).await;
    engine
        .shared
        .edit_seed(&hash, |s| {
            s.names = 0;
            s.name = old_name.clone();
            s.folder = old_folder.clone();
            Ok(())
        })
        .unwrap();
    // Read again as a start reads it.
    engine.shared.metadata.lock().remove(&hash);
    for rel in &old_files {
        fs::create_dir_all(&old_folder).unwrap();
        fs::write(old_folder.join(rel), b"abc").unwrap();
    }
    let from: Vec<String> = old_files[0].iter().map(|p| p.to_string_lossy().into_owned()).collect();
    engine
        .rename_path(&hash, from.clone(), FILES[0].to_owned())
        .await
        .unwrap();
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.renames.get(&0), Some(&vec![FILES[0].to_owned()]));
    assert!(old_folder.join(FILES[0]).is_file());
    // Back to its own name: nothing to keep.
    engine
        .rename_path(&hash, vec![FILES[0].to_owned()], from[0].clone())
        .await
        .unwrap();
    assert!(engine.shared.seed(&hash).unwrap().renames.is_empty());
}
