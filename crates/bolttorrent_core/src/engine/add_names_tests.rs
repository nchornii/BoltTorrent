//! Issue #40: names given to a torrent's files before it is added (`AddOptions::renames`), on an
//! engine without a network. That they hold from the first byte on is in `tests/pieces.rs`.

use super::{
    root_tests::{add, offline},
    *,
};
use crate::adding::{AddOptions, ContentLayout};
use std::fs;

const M: (&str, bool, u8) = ("m", true, 7);

fn path(p: &str) -> Vec<String> {
    p.split('/').map(str::to_owned).collect()
}

fn renamed<const N: usize>(names: [(usize, &str); N]) -> AddOptions {
    AddOptions {
        renames: names.map(|(index, p)| (index, path(p))).into(),
        ..AddOptions::default()
    }
}

fn names(engine: &Engine, hash: &str) -> Vec<String> {
    engine.files(hash).unwrap().iter().map(|f| f.path.join("/")).collect()
}

/// Kept as a rename of a torrent in the list is; a name that is the torrent's own is none.
#[tokio::test]
async fn the_names_are_in_the_list_from_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let hash = add(&engine, root, M, renamed([(0, "first.mkv"), (1, "b")])).await.unwrap();
    assert_eq!(names(&engine, &hash), ["first.mkv", "b", "c"]);
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.renames, [(0, path("first.mkv"))].into());
    assert_eq!(seed.name, "m");
    let (_, read_again) = read_seed_metainfo(&seed).unwrap();
    assert_eq!(read_again.files[0].path, path("first.mkv"));

    // Renamed on the pause it was added with, before a byte of it is there.
    engine.rename_path(&hash, path("first.mkv"), "second.mkv".into()).await.unwrap();
    engine.rename_path(&hash, path("second.mkv"), "a".into()).await.unwrap();
    assert!(engine.shared.seed(&hash).unwrap().renames.is_empty(), "its own name again");
}

/// Refused before anything is made: a name no drive takes, a path that leads elsewhere, two files
/// that would meet, a file the torrent does not have.
#[tokio::test]
async fn names_that_cannot_be_are_refused_and_nothing_is_added() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    for bad in [
        // Reserved by Windows; a name like any other on a Mac.
        #[cfg(windows)]
        renamed([(0, "CON")]),
        renamed([(0, "end.")]),
        renamed([(0, "x.!qB")]),
        renamed([(0, "..")]),
        renamed([(0, "../a")]),
        renamed([(0, "sub/a")]),
        renamed([(0, "B")]),
        renamed([(0, "x"), (2, "X")]),
        renamed([(9, "x")]),
        AddOptions {
            renames: [(0, vec!["..\\a".to_owned()])].into(),
            ..AddOptions::default()
        },
        AddOptions {
            renames: [(0, Vec::new())].into(),
            ..AddOptions::default()
        },
    ] {
        let what = format!("{:?}", bad.renames);
        let refused = add(&engine, root, M, bad).await;
        assert!(refused.is_err(), "{what}");
    }
    assert!(engine.shared.store.lock().seeds.is_empty());
    assert!(!root.join("state/torrents").exists() || fs::read_dir(root.join("state/torrents")).unwrap().next().is_none());
    // Two files change their names for one another's: nothing clashes.
    let swapped = add(&engine, root, M, renamed([(0, "b"), (1, "a")])).await.unwrap();
    assert_eq!(names(&engine, &swapped), ["b", "a", "c"]);
}

/// With every layout, for one file and for several; the name of the folder is a matter of its own.
#[tokio::test]
async fn the_names_go_with_every_layout() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let with = |layout, folder: Option<&str>| AddOptions {
        layout: Some(layout),
        folder_name: folder.map(str::to_owned),
        ..renamed([(0, "new.mkv")])
    };
    let base = root.join("in");
    let cases = [
        (true, ContentLayout::Original, None, base.join("t1")),
        (true, ContentLayout::Subfolder, Some("Mine"), base.join("Mine")),
        (true, ContentLayout::NoSubfolder, None, base.clone()),
        (false, ContentLayout::Original, None, base.clone()),
        // The folder is named after the torrent, not after its file.
        (false, ContentLayout::Subfolder, None, base.join("t5")),
        (false, ContentLayout::NoSubfolder, None, base.clone()),
    ];
    for (n, (multi, layout, folder, at)) in cases.into_iter().enumerate() {
        let id = n as u8 + 1;
        // No two of them in one folder with the same names.
        let opts = with(layout, folder);
        let name = format!("t{id}{}", if multi { "" } else { ".mkv" });
        let hash = add(&engine, root, (&name, multi, id), opts).await.unwrap();
        assert_eq!(engine.shared.seed(&hash).unwrap().folder, at, "{layout:?}, several: {multi}");
        let mine = names(&engine, &hash);
        assert_eq!(mine[0], "new.mkv");
        assert_eq!(mine.len(), if multi { 3 } else { 1 });
        engine.remove(&hash, false).await.unwrap();
    }
}

/// Two downloads in one folder: a new name that is another's file is refused as any other.
#[tokio::test]
async fn a_name_of_another_downloads_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    add(&engine, root, ("x.bin", false, 1), AddOptions::default()).await.unwrap();
    let taken = add(&engine, root, ("y.bin", false, 2), renamed([(0, "x.bin")])).await.unwrap_err();
    assert!(format!("{taken:#}").contains("belongs to the download"), "{taken:#}");
    // And the other way: with another name it can go where it could not.
    let refused = add(&engine, root, ("x.bin", false, 3), AddOptions::default()).await;
    assert!(refused.is_err());
    add(&engine, root, ("x.bin", false, 3), renamed([(0, "x (2).bin")])).await.unwrap();
}

/// Files the person has under other names are taken for the torrent's when it is told so, and it
/// stays where they are, though unfinished downloads have a folder of their own.
#[tokio::test]
async fn files_there_under_the_new_names_are_not_sent_to_the_folder_for_unfinished() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    engine.set_disk_options(false, Some(root.join("inc")), true, false).await.unwrap();
    fs::create_dir_all(root.join("in/m")).unwrap();
    fs::write(root.join("in/m/mine.mkv"), b"aaaa").unwrap();
    let hash = add(&engine, root, M, renamed([(0, "mine.mkv")])).await.unwrap();
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!((seed.folder, seed.final_folder), (root.join("in/m"), None));
    engine.remove(&hash, false).await.unwrap();
    let hash = add(&engine, root, M, AddOptions::default()).await.unwrap();
    assert_eq!(engine.shared.seed(&hash).unwrap().folder, root.join("inc/m"));
}

/// Air seeds the person's own files under the names they have.
#[tokio::test]
async fn names_are_refused_for_air() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    fs::create_dir_all(root.join("in")).unwrap();
    fs::write(root.join("in/x.bin"), b"aaaa").unwrap();
    let file = root.join("x.torrent");
    fs::write(&file, root_tests::torrent("x.bin", false, 1)).unwrap();
    let request = |opts| AddRequest {
        source: Source::File(file.clone()),
        kind: Kind::Air,
        folder: root.join("in"),
        only_files: None,
        start_paused: true,
        ratio_limit: None,
        opts,
    };
    let refused = engine.add_request(request(renamed([(0, "y.bin")]))).await.unwrap_err();
    assert!(format!("{refused:#}").contains("never renamed"), "{refused:#}");
    assert!(engine.shared.store.lock().seeds.is_empty());
    let hash = engine.add_request(request(AddOptions::default())).await.unwrap();
    assert_eq!(names(&engine, &hash), ["x.bin"]);
    assert!(root.join("in/x.bin").is_file());
}
