use super::storage_tests::setup;
use super::*;
use std::fs::{self, File};

#[tokio::test]
async fn restart_uses_the_durable_folder_and_keeps_partial_extensions() {
    for committed in [false, true] {
        let (dir, engine, hash) = setup().await;
        let from = dir.path().join("in");
        let to = dir.path().join("out");
        fs::write(from.join("file.!qB"), b"data").unwrap();
        let journal = Journal::begin(
            engine.data_dir(),
            &hash,
            &from,
            &to,
            &[("file.!qB".into(), 4)],
        )
        .unwrap();
        journal.transfer("file").unwrap();
        if committed {
            engine
                .shared
                .edit_seed(&hash, |s| {
                    s.folder = to.clone();
                    Ok(())
                })
                .unwrap();
        }
        drop(engine);
        let reopened = offline(dir.path());
        let expected = if committed { &to } else { &from };
        assert_eq!(reopened.shared.seed(&hash).unwrap().folder, *expected);
        assert_eq!(fs::read(expected.join("file.!qB")).unwrap(), b"data");
        assert!(
            !reopened
                .data_dir()
                .join(format!("moves/{hash}.json"))
                .exists()
        );
        assert_eq!(from.join("file.!qB").exists(), !committed);
        assert_eq!(to.join("file.!qB").exists(), committed);
    }
}

/// A move of a download whose files are in two folders (`Seed::split`), stopped after the files
/// went: each goes back to the folder it came from unless the list was saved.
#[tokio::test]
async fn a_move_from_two_folders_is_undone_into_both() {
    for committed in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (engine, hash) = super::storage_tests::kept_apart(root).await;
        let (home, apart, to) = (root.join("in/m"), root.join("inc/m"), root.join("out/m"));
        let planned: Vec<journal::Planned> = ["a", "b", "c"]
            .iter()
            .enumerate()
            .map(|(i, name)| journal::Planned {
                rel: name.into(),
                from: (i == 1).then(|| apart.clone()),
                file: Some(i),
            })
            .collect();
        let journal =
            Journal::begin_with(engine.data_dir(), &hash, &home, &to, &planned, None).unwrap();
        journal.transfer("m").unwrap();
        assert!(!apart.join("b").exists() && to.join("b").exists());
        if committed {
            engine
                .shared
                .edit_seed(&hash, |s| {
                    s.folder = to.clone();
                    s.split = None;
                    Ok(())
                })
                .unwrap();
        }
        drop(engine);
        let reopened = offline(root);
        assert!(reopened.shared.held_moves.lock().is_empty());
        for (name, was) in [("a", &home), ("b", &apart), ("c", &home)] {
            let expected = if committed { &to } else { was };
            assert_eq!(fs::read(expected.join(name)).unwrap(), name.as_bytes(), "{name}");
        }
        assert_eq!(apart.join("b").exists(), !committed);
        assert!(!journal::path_of(reopened.data_dir(), &hash).exists());
    }
}

/// A move of some files only is saved when the list has them in the new folder; stopped before,
/// they go back. One copied to another drive that kept its original until the list was saved
/// loses that original then.
#[tokio::test]
async fn a_move_of_some_files_follows_the_list() {
    for committed in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (engine, hash) = super::storage_tests::kept_apart(root).await;
        let (home, apart) = (root.join("in/m"), root.join("inc/m"));
        let planned = [journal::Planned {
            rel: "b".into(),
            from: None,
            file: Some(1),
        }];
        let journal = Journal::begin_with(
            engine.data_dir(),
            &hash,
            &apart,
            &home,
            &planned,
            Some([1].into()),
        )
        .unwrap();
        journal.transfer("m").unwrap();
        if committed {
            engine
                .shared
                .edit_seed(&hash, |s| s.put_files(&[1].into(), &home))
                .unwrap();
        }
        drop(engine);
        let reopened = offline(root);
        assert!(reopened.shared.held_moves.lock().is_empty());
        let seed = reopened.shared.seed(&hash).unwrap();
        assert_eq!(seed.split.is_none(), committed);
        assert_eq!(fs::read(seed.file_folder(1).join("b")).unwrap(), b"b");
        assert_eq!(home.join("b").exists(), committed);
        assert_eq!(apart.join("b").exists(), !committed);
    }

    // Copied, the list saved, and the program stopped before the original went.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash) = super::storage_tests::kept_apart(root).await;
    let (home, apart) = (root.join("in/m"), root.join("inc/m"));
    let planned = [journal::Planned {
        rel: "b".into(),
        from: None,
        file: Some(1),
    }];
    let journal =
        Journal::begin_with(engine.data_dir(), &hash, &apart, &home, &planned, Some([1].into()))
            .unwrap();
    fs::copy(apart.join("b"), home.join("b")).unwrap();
    let copy = Stamp::at(&home.join("b")).unwrap().unwrap();
    crate::store::save_json(&journal.receipt(0, true), &copy).unwrap();
    engine
        .shared
        .edit_seed(&hash, |s| s.put_files(&[1].into(), &home))
        .unwrap();
    drop(engine);
    let reopened = offline(root);
    assert!(reopened.shared.held_moves.lock().is_empty());
    assert_eq!(fs::read(home.join("b")).unwrap(), b"b");
    assert!(!apart.join("b").exists(), "the original went");
    // Not saved: the copy goes, the original stays.
    let (engine, hash) = (reopened, hash);
    fs::create_dir_all(&apart).unwrap();
    fs::rename(home.join("b"), apart.join("b")).unwrap();
    engine
        .shared
        .edit_seed(&hash, |s| s.put_files(&[1].into(), &apart))
        .unwrap();
    let journal =
        Journal::begin_with(engine.data_dir(), &hash, &apart, &home, &planned, Some([1].into()))
            .unwrap();
    fs::copy(apart.join("b"), home.join("b")).unwrap();
    let copy = Stamp::at(&home.join("b")).unwrap().unwrap();
    crate::store::save_json(&journal.receipt(0, true), &copy).unwrap();
    drop(engine);
    let reopened = offline(root);
    assert!(reopened.shared.held_moves.lock().is_empty());
    assert_eq!(fs::read(apart.join("b")).unwrap(), b"b");
    assert!(!home.join("b").exists(), "the copy went");
    assert_eq!(reopened.shared.seed(&hash).unwrap().file_folder(1), apart);
}

/// The manifest of a saved move of single files, left by an older build whose file was renamed in
/// the torrent since (that build let a rename go while the original waited to go). The download
/// starts as it is, without an interrupted move: nothing goes back, the copy is the file, and the
/// original stays, named in the events with its path. Before, the download held an "Unknown file
/// in move manifest".
#[tokio::test]
async fn a_manifest_of_a_file_renamed_since_holds_nothing_up() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash) = super::storage_tests::kept_apart(root).await;
    let (home, apart) = (root.join("in/m"), root.join("inc/m"));
    let planned = [journal::Planned {
        rel: "b".into(),
        from: None,
        file: Some(1),
    }];
    let journal =
        Journal::begin_with(engine.data_dir(), &hash, &apart, &home, &planned, Some([1].into()))
            .unwrap();
    // Copied to another drive and saved; the original stayed (another program held it).
    fs::copy(apart.join("b"), home.join("b")).unwrap();
    let copy = Stamp::at(&home.join("b")).unwrap().unwrap();
    crate::store::save_json(&journal.receipt(0, true), &copy).unwrap();
    engine
        .shared
        .edit_seed(&hash, |s| s.put_files(&[1].into(), &home))
        .unwrap();
    // Renamed since, copy and all.
    fs::rename(home.join("b"), home.join("z")).unwrap();
    engine
        .shared
        .edit_seed(&hash, |s| {
            s.renames.insert(1, vec!["z".into()]);
            Ok(())
        })
        .unwrap();
    drop(engine);

    let engine = offline(root);
    let sh = &engine.shared;
    assert!(sh.held_moves.lock().is_empty(), "{:?}", sh.held_moves.lock());
    assert!(sh.seed_errors.lock().is_empty() && sh.moving.lock().is_empty());
    assert_eq!(fs::read(home.join("z")).unwrap(), b"b");
    assert!(!home.join("b").exists(), "nothing goes back by the old name");
    assert_eq!(fs::read(apart.join("b")).unwrap(), b"b");
    sh.settle_leftover(&hash, true).await.unwrap();
    let named = apart.join("b").display().to_string();
    let told = engine.events().iter().any(|e| {
        e.kind == EventKind::TorrentError && e.text.contains(&named) && e.text.contains("another name")
    });
    assert!(told, "named in the events");
    assert!(apart.join("b").exists(), "not known for the moved file any more: it stays");
    assert_eq!(fs::read_dir(engine.data_dir().join("moves")).unwrap().count(), 0);
    assert_eq!(sh.seed(&hash).unwrap().file_folder(1), home);
}

/// `kept_apart` after a saved move of `b` from `inc/m` to `in/m` by a copy to another drive,
/// whose original stayed (another program held it then): the list has the copy, the manifest the
/// original, which waits to go.
async fn a_left_original(root: &Path) -> (Engine, String) {
    let (engine, hash) = super::storage_tests::kept_apart(root).await;
    let (home, apart) = (root.join("in/m"), root.join("inc/m"));
    let planned = [journal::Planned {
        rel: "b".into(),
        from: None,
        file: Some(1),
    }];
    let journal =
        Journal::begin_with(engine.data_dir(), &hash, &apart, &home, &planned, Some([1].into()))
            .unwrap();
    fs::copy(apart.join("b"), home.join("b")).unwrap();
    let copy = Stamp::at(&home.join("b")).unwrap().unwrap();
    crate::store::save_json(&journal.receipt(0, true), &copy).unwrap();
    engine
        .shared
        .edit_seed(&hash, |s| s.put_files(&[1].into(), &home))
        .unwrap();
    engine.shared.note_leftover(&hash);
    (engine, hash)
}

/// A `three_files` of another torrent into `root/inc`: its `m/b` is where the original of
/// `a_left_original` is.
async fn another_download_over_the_original(engine: &Engine, root: &Path) {
    let mut bytes = b"d4:infod5:filesl".to_vec();
    for name in ["a", "b", "c"] {
        bytes.extend(format!("d6:lengthi4e4:pathl1:{name}ee").into_bytes());
    }
    bytes.extend(b"e4:name1:m12:piece lengthi16384e6:pieces20:");
    bytes.extend([8; 20]);
    bytes.extend(b"ee");
    let torrent = root.join("other.torrent");
    fs::write(&torrent, bytes).unwrap();
    engine
        .add_request(AddRequest {
            source: Source::File(torrent),
            kind: Kind::Intake,
            folder: root.join("inc"),
            only_files: None,
            start_paused: true,
            ratio_limit: None,
            opts: Default::default(),
        })
        .await
        .unwrap();
}

/// A download taken off the list while the original of a moved file waits to go: the original
/// goes when its copy is where the move put it, or was deleted with the download's files, also
/// when that is settled after a restart. One whose copy is not there stays, named in the events
/// with its path; one another download has now stays without a word. Nothing of the move is left.
/// Before, the original stayed for good, and its manifest was put aside unread.
#[tokio::test]
async fn a_download_taken_off_the_list_leaves_no_original_behind() {
    #[derive(Debug, PartialEq)]
    enum Then {
        Settled,
        Restarted,
        CopyReplaced,
        AnotherDownloadHasIt,
    }
    for (files, then) in [
        (false, Then::Settled),
        (true, Then::Settled),
        (false, Then::Restarted),
        (true, Then::Restarted),
        (false, Then::CopyReplaced),
        (false, Then::AnotherDownloadHasIt),
    ] {
        let case = format!("with files {files}, {then:?}");
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (mut engine, hash) = a_left_original(root).await;
        let (copy, original) = (root.join("in/m").join("b"), root.join("inc/m").join("b"));
        if then == Then::CopyReplaced {
            fs::remove_file(&copy).unwrap();
            fs::write(&copy, b"new").unwrap();
        }
        engine.remove(&hash, files).await.unwrap();
        match then {
            Then::Restarted => {
                drop(engine);
                engine = offline(root);
            }
            Then::AnotherDownloadHasIt => another_download_over_the_original(&engine, root).await,
            _ => {}
        }
        engine.shared.settle_left_now(&hash).await;
        let stays = matches!(then, Then::CopyReplaced | Then::AnotherDownloadHasIt);
        assert_eq!(original.exists(), stays, "{case}");
        assert_eq!(copy.exists(), !files, "{case}");
        let named = original.display().to_string();
        let told: Vec<String> = engine
            .events()
            .into_iter()
            .filter(|e| e.kind == EventKind::TorrentError && e.text.contains(&named))
            .map(|e| format!("{:?}: {}", e.name, e.text))
            .collect();
        if then == Then::CopyReplaced {
            assert_eq!(told.len(), 1, "{case}: {told:?}");
            assert!(told[0].starts_with("Some(\"m\")") && told[0].contains("renamed or moved"), "{case}: {told:?}");
        } else {
            assert!(told.is_empty(), "{case}: {told:?}");
        }
        let left: Vec<_> = fs::read_dir(engine.data_dir().join("moves"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(left.is_empty(), "{case}: nothing of the move is left: {left:?}");
    }
}

/// A download taken off the list with its files into the Recycle Bin (a test's), the copy of a
/// moved file deleted by hand before: its original is its data, and goes into the Recycle Bin as
/// its files go, also when that is settled after a restart. One whose copy was there went with
/// its files: it is a second copy, and goes for good. With the original on a drive without a
/// Recycle Bin nothing is deleted and the download stays in the list, as with its own files.
/// Before, such an original was deleted for good.
#[tokio::test]
async fn an_original_that_is_the_data_goes_into_the_recycle_bin() {
    for (bin_for_it, copy_deleted, restart) in [
        (true, true, false),
        (true, true, true),
        (true, false, false),
        (false, true, false),
        (false, false, false),
    ] {
        let case = format!("bin {bin_for_it}, copy deleted {copy_deleted}, restart {restart}");
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let bin = root.join("bin");
        {
            let mut bins = crate::adding::TEST_BINS.lock();
            bins.push((root.to_owned(), Some(bin.clone())));
            if !bin_for_it {
                bins.push((root.join("inc"), None));
            }
        }
        let (mut engine, hash) = a_left_original(root).await;
        let mode = crate::adding::RemoveMode::RecycleBin;
        engine.shared.store.lock().settings.adding.remove_mode = mode;
        let (copy, original) = (root.join("in/m").join("b"), root.join("inc/m").join("b"));
        if copy_deleted {
            fs::remove_file(&copy).unwrap();
        }
        let removed = engine.remove(&hash, true).await;
        if !bin_for_it && copy_deleted {
            let error = format!("{:#}", removed.unwrap_err());
            assert!(error.contains("without a Recycle Bin"), "{case}: {error}");
            assert!(engine.shared.seed(&hash).is_ok(), "{case}: still in the list");
            assert!(original.exists() && root.join("in/m").join("a").exists(), "{case}");
            assert!(!bin.exists(), "{case}: nothing was deleted");
            crate::adding::TEST_BINS.lock().retain(|(r, _)| !r.starts_with(root));
            continue;
        }
        removed.unwrap();
        if restart {
            drop(engine);
            engine = offline(root);
        }
        engine.shared.settle_left_now(&hash).await;
        assert!(!original.exists(), "{case}");
        let in_bin = |path: &str| bin.join(path).exists();
        assert_eq!(in_bin("inc/m/b"), copy_deleted, "{case}: the data goes into the bin");
        assert_eq!(in_bin("in/m/b"), !copy_deleted, "{case}: the copy went with its files");
        assert!(in_bin("in/m/a") && in_bin("in/m/c"), "{case}");
        let left: Vec<_> = fs::read_dir(engine.data_dir().join("moves"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(left.is_empty(), "{case}: nothing of the move is left: {left:?}");
        crate::adding::TEST_BINS.lock().retain(|(r, _)| !r.starts_with(root));
    }
}

/// The real Recycle Bin, with nobody there to answer: an original that is the download's data
/// and does not fit into the bin is not deleted for good. It stays, named in the events. A
/// sparse file of 8 TB takes no room and fits into no bin; nothing else of the download is on
/// the disk, so nothing goes into the bin of who runs the test.
#[cfg(windows)]
#[tokio::test]
async fn an_original_the_recycle_bin_cannot_take_stays() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash) = super::storage_tests::kept_apart(root).await;
    let (home, apart) = (root.join("in/m"), root.join("inc/m"));
    let original = apart.join("b");
    fs::remove_file(&original).unwrap();
    let file = File::create_new(&original).unwrap();
    librqbit::storage::filesystem::mark_file_sparse(&file);
    file.set_len(8 << 40).unwrap();
    drop(file);
    let planned = [journal::Planned {
        rel: "b".into(),
        from: None,
        file: Some(1),
    }];
    Journal::begin_with(engine.data_dir(), &hash, &apart, &home, &planned, Some([1].into()))
        .unwrap();
    // Copied to another drive and saved, the original held then; the copy and the download's
    // other files were deleted by hand since.
    engine
        .shared
        .edit_seed(&hash, |s| s.put_files(&[1].into(), &home))
        .unwrap();
    engine.shared.note_leftover(&hash);
    for name in ["a", "c"] {
        fs::remove_file(home.join(name)).unwrap();
    }
    let mode = crate::adding::RemoveMode::RecycleBin;
    engine.shared.store.lock().settings.adding.remove_mode = mode;
    engine.remove(&hash, true).await.unwrap();
    engine.shared.settle_left_now(&hash).await;
    assert!(original.exists(), "not deleted for good");
    let named = original.display().to_string();
    let told = engine.events().iter().any(|e| {
        e.kind == EventKind::TorrentError
            && e.text.contains(&named)
            && e.text.contains(crate::adding::UNFIT)
    });
    assert!(told, "named in the events");
    assert_eq!(fs::read_dir(engine.data_dir().join("moves")).unwrap().count(), 0);
}

#[tokio::test]
async fn recovery_rejects_replaced_destination_and_unrelated_manifest_entries() {
    let (dir, engine, hash) = setup().await;
    let from = dir.path().join("in");
    let to = dir.path().join("out");
    fs::write(from.join("file"), b"data").unwrap();
    let journal =
        Journal::begin(engine.data_dir(), &hash, &from, &to, &[("file".into(), 4)]).unwrap();
    journal.transfer("file").unwrap();
    fs::rename(to.join("file"), to.join("other")).unwrap();
    fs::write(to.join("file"), b"keep").unwrap();
    let held = |engine: &Engine| engine.shared.held_moves.lock().get(&hash).cloned();
    assert!(journal::recover_all(&engine.shared).is_empty());
    assert!(held(&engine).unwrap().contains("File changed"));
    assert_eq!(fs::read(to.join("file")).unwrap(), b"keep");
    assert!(!from.join("file").exists());
    journal.clear().unwrap();
    engine.shared.held_moves.lock().clear();
    Journal::begin(engine.data_dir(), &hash, &to, &from, &[("other".into(), 4)]).unwrap();
    assert!(journal::recover_all(&engine.shared).is_empty());
    assert!(held(&engine).unwrap().contains("Unknown file"));
    assert_eq!(fs::read(to.join("other")).unwrap(), b"data");
}

/// A move that cannot be undone must not keep the program from starting: the download waits
/// with the reason and both folders, the others go on, and what the user does settles it.
#[tokio::test]
async fn an_undecidable_move_holds_only_its_download_until_the_user_decides() {
    let (dir, engine, hash) = setup().await;
    let from = dir.path().join("in");
    let to = dir.path().join("out");
    let journal_file = engine.data_dir().join(format!("moves/{hash}.json"));
    fs::write(from.join("file"), b"data").unwrap();
    let journal =
        Journal::begin(engine.data_dir(), &hash, &from, &to, &[("file".into(), 4)]).unwrap();
    journal.transfer("file").unwrap();
    // Both folders lost the file.
    fs::rename(to.join("file"), dir.path().join("elsewhere")).unwrap();
    drop(engine);

    let engine = offline(dir.path());
    let reason = engine.shared.seed_errors.lock().get(&hash).cloned().unwrap();
    for part in [from.to_str().unwrap(), to.to_str().unwrap(), "missing from both"] {
        assert!(reason.contains(part), "{reason}");
    }
    assert!(journal_file.exists(), "kept until the user decides");
    assert!(
        engine.shared.moving.lock().contains_key(&hash),
        "both folders stay reserved"
    );
    drop(engine);
    let engine = offline(dir.path());
    assert!(journal_file.exists(), "kept over another start");
    engine.remove(&hash, false).await.unwrap();
    assert!(!journal_file.exists());
    assert!(engine.shared.moving.lock().is_empty() && engine.shared.held_moves.lock().is_empty());
    assert_eq!(fs::read_dir(engine.data_dir().join("moves")).unwrap().count(), 0);
}

/// Windows changes the time of a file when its Mark-of-the-Web is written. The file is still
/// the one that was to be moved.
#[tokio::test]
async fn a_changed_time_neither_stops_a_move_nor_its_recovery() {
    let (dir, engine, hash) = setup().await;
    let from = dir.path().join("in");
    let to = dir.path().join("out");
    fs::write(from.join("file"), b"data").unwrap();
    let touch = |path: &Path| {
        let time = SystemTime::now() + Duration::from_secs(3600);
        File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    };
    let begin = || {
        Journal::begin(engine.data_dir(), &hash, &from, &to, &[("file".into(), 4)]).unwrap()
    };
    // Changed before anything moved, and the program stopped there.
    let journal = begin();
    touch(&from.join("file"));
    assert!(journal::recover_all(&engine.shared).is_empty());
    assert!(engine.shared.held_moves.lock().is_empty());
    assert!(from.join("file").exists());
    drop(journal);
    // Changed between the plan and the move, and again in the new folder.
    let journal = begin();
    touch(&from.join("file"));
    journal.transfer("file").unwrap();
    touch(&to.join("file"));
    assert!(journal::recover_all(&engine.shared).is_empty());
    assert!(engine.shared.held_moves.lock().is_empty());
    assert_eq!(fs::read(from.join("file")).unwrap(), b"data");
    assert!(!to.join("file").exists());
}

/// A crash between copying a file to another drive and deleting the original leaves both.
#[tokio::test]
async fn the_copies_of_an_undone_move_are_deleted() {
    let (dir, engine, hash) = setup().await;
    let from = dir.path().join("in");
    let to = dir.path().join("out");
    fs::write(from.join("file"), b"data").unwrap();
    fs::create_dir(&to).unwrap();
    let journal =
        Journal::begin(engine.data_dir(), &hash, &from, &to, &[("file".into(), 4)]).unwrap();
    fs::copy(from.join("file"), to.join("file")).unwrap();
    let copy = Stamp::at(&to.join("file")).unwrap().unwrap();
    crate::store::save_json(&journal.receipt(0, true), &copy).unwrap();
    // What a power cut in the middle of the next copy leaves.
    fs::write(to.join(".bolttorrent-a1B2c3"), b"da").unwrap();
    fs::write(to.join(".bolttorrent-notes.txt"), b"keep").unwrap();
    assert!(journal::recover_all(&engine.shared).is_empty());
    assert!(engine.shared.held_moves.lock().is_empty());
    assert_eq!(fs::read(from.join("file")).unwrap(), b"data");
    assert!(!to.join("file").exists());
    assert!(!to.join(".bolttorrent-a1B2c3").exists());
    assert!(to.join(".bolttorrent-notes.txt").exists());
}

/// An older list (restored from its backup) may not have the download of a manifest.
#[tokio::test]
async fn a_manifest_of_an_unknown_download_does_not_stop_the_start() {
    let (dir, engine, _hash) = setup().await;
    let from = dir.path().join("in");
    let to = dir.path().join("out");
    let other = "ab".repeat(20);
    fs::write(from.join("file"), b"data").unwrap();
    Journal::begin(engine.data_dir(), &other, &from, &to, &[("file".into(), 4)]).unwrap();
    fs::write(engine.data_dir().join("moves/broken.json"), b"\0\0").unwrap();
    drop(engine);
    let engine = offline(dir.path());
    assert_eq!(fs::read(from.join("file")).unwrap(), b"data");
    assert!(!journal::path_of(engine.data_dir(), &other).exists());
    assert!(engine.data_dir().join(format!("moves/{other}.json.old")).exists());
}

#[test]
fn a_different_volume_at_the_same_path_never_receives_the_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("in");
    let to = dir.path().join("out");
    fs::create_dir(&from).unwrap();
    fs::write(from.join("one"), b"1234").unwrap();
    let plan = Journal::begin(dir.path(), "move", &from, &to, &[("one".into(), 4)]).unwrap();
    plan.transfer("file").unwrap();
    let mut json = serde_json::to_value(&plan).unwrap();
    let id = json["volumes"][0].as_u64().unwrap();
    json["volumes"][0] = serde_json::json!(id ^ 1);
    let different: Journal = serde_json::from_value(json).unwrap();
    assert!(different.undo("file").is_err());
    assert_eq!(fs::read(to.join("one")).unwrap(), b"1234");
    assert!(!from.join("one").exists());
}

#[test]
fn interrupted_batch_can_retry_when_the_destination_returns() {
    interrupted_batch(None);
}

#[test]
#[ignore = "requires BOLTTORRENT_TEST_VOLUME on a different drive"]
fn real_two_volume_recovery() {
    let base = PathBuf::from(std::env::var_os("BOLTTORRENT_TEST_VOLUME").unwrap());
    interrupted_batch(Some(&base));
}

fn interrupted_batch(volume: Option<&Path>) {
    let root = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir_in(volume.unwrap_or(root.path())).unwrap();
    let from = root.path().join("in");
    let to = second.path().join("out");
    let away = second.path().join("detached");
    fs::create_dir(&from).unwrap();
    fs::create_dir(&to).unwrap();
    let files = vec![(PathBuf::from("one"), 4), (PathBuf::from("two"), 4)];
    fs::write(from.join("one"), b"1234").unwrap();
    fs::write(from.join("two"), b"5678").unwrap();
    let plan = Journal::begin(root.path(), "move", &from, &to, &files).unwrap();
    let mut progress = MoveProgress {
        name: "batch",
        total: 8,
        done: 0,
        logged: Instant::now(),
        share: &plan.share,
    };
    move_file(
        &from.join("one"),
        &to.join("one"),
        &mut progress,
        Some(&plan.receipt(0, true)),
    )
    .unwrap();
    assert_eq!(plan.receipt(0, true).exists(), volume.is_some());
    fs::rename(&to, &away).unwrap();
    assert!(plan.undo("batch").is_err());
    assert_eq!(fs::read(from.join("two")).unwrap(), b"5678");
    fs::rename(&away, &to).unwrap();
    plan.undo("batch").unwrap();
    plan.undo("batch").unwrap();
    plan.clear().unwrap();
    assert_eq!(fs::read(from.join("one")).unwrap(), b"1234");
    assert_eq!(fs::read(from.join("two")).unwrap(), b"5678");
    assert_eq!(fs::read_dir(root.path().join("moves")).unwrap().count(), 0);
}
