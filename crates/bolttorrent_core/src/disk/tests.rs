use super::*;
use crate::engine::PreviewFile;

fn meta(paths: &[&str]) -> Metainfo {
    let mut meta = Metainfo::parse(&single_torrent()).unwrap();
    meta.files = paths
        .iter()
        .enumerate()
        .map(|(index, p)| PreviewFile {
            index,
            path: p.split('/').map(str::to_owned).collect(),
            length: 10,
        })
        .collect();
    meta
}

fn single_torrent() -> Vec<u8> {
    // d4:infod6:lengthi10e4:name1:a12:piece lengthi16384e6:pieces20:<20 bytes>ee
    let mut t = b"d4:infod6:lengthi10e4:name1:a12:piece lengthi16384e6:pieces20:".to_vec();
    t.extend_from_slice(&[0u8; 20]);
    t.extend_from_slice(b"ee");
    t
}

fn s(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_owned()).collect()
}

#[test]
fn names_are_checked_like_qbittorrent() {
    for ok in ["Movie (2026).mkv", "файл.txt", ".hidden", "a b"] {
        validate_file_name(ok).unwrap_or_else(|e| panic!("{ok}: {e:#}"));
    }
    for bad in [
        "", "  ", ".", "..", "a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b",
        "a\u{1}b", "name.", "name ", "x.!qB",
    ] {
        assert!(validate_file_name(bad).is_err(), "{bad:?} must be refused");
    }
    // Names of devices on Windows, ordinary ones elsewhere.
    for device in ["CON", "con.txt", "LPT1", "COM9.log", "NUL"] {
        assert_eq!(validate_file_name(device).is_err(), cfg!(windows), "{device:?}");
    }
    // As the drive counts, and ".!qB" must still fit.
    let letters = 251 / name_units("ю");
    validate_file_name(&"ю".repeat(letters)).unwrap();
    for long in ["ю".repeat(letters + 1), "a".repeat(252), "😀".repeat(126)] {
        assert!(validate_file_name(&long).is_err());
    }
}

/// Issue #37: the ending of unfinished files can be chosen, within safe bounds.
#[test]
fn endings_of_unfinished_files_are_checked() {
    for ok in [".!qB", ".!bt", ".part", ".incomplete", ".!ut", ".crdownload", ".недокачан"] {
        validate_incomplete_suffix(ok).unwrap_or_else(|e| panic!("{ok}: {e:#}"));
    }
    for bad in [
        "", ".", "part", ".mkv", ".x.MP4", ".zip", ".txt", " .part", ".part ", ".pa rt", ".a/b", ".a\\b", "..\\x", ".a:b",
        ".a*", ".a?", ".a\"", ".a<", ".a>", ".a|", ".a\u{1}", ".part.", ".exe", ".EXE",
        ".x.bat", ".lnk", ".url", ".torrent", ".Torrent", ".ps1", ".scr", ".js",
        ".this-ending-is-far-too-long",
    ] {
        assert!(validate_incomplete_suffix(bad).is_err(), "{bad:?} must be refused");
    }
    // A record changed by hand never leads a name astray.
    assert_eq!(checked_suffix(None), INCOMPLETE_EXT);
    assert_eq!(checked_suffix(Some("\\..\\x")), INCOMPLETE_EXT);
    assert_eq!(checked_suffix(Some(".exe")), INCOMPLETE_EXT);
    assert_eq!(checked_suffix(Some(".part")), ".part");
}

/// A name may not end in the download's own ending, and must leave room for it.
#[test]
fn names_leave_room_for_the_downloads_ending() {
    validate_file_name_with("film.mkv", ".part").unwrap();
    assert!(validate_file_name_with("film.part", ".part").is_err());
    assert!(validate_file_name_with("film.PART", ".part").is_err());
    assert!(validate_file_name_with("film.!qB", ".part").is_err());
    let suffix = ".incomplete-file";
    let fits = "ю".repeat((255 - suffix.len()) / name_units("ю"));
    validate_file_name_with(&fits, suffix).unwrap();
    assert!(validate_file_name_with(&format!("{fits}ю"), suffix).is_err());
    let mut m = meta(&["a.bin"]);
    m.endings = Endings::only(".part");
    assert!(plan_rename(&m, &s(&["a.bin"]), "a.part").is_err());
    assert!(plan_rename(&m, &s(&["a.bin"]), "a.mkv").is_ok());
}

/// Two files whose names could be one file on disk keep qBittorrent's ending, and so does a
/// torrent with a name that would get too long.
#[test]
fn an_ending_that_would_join_two_files_is_not_used() {
    let m = meta(&["a.mkv", "A.MKV.part", "b.bin"]);
    assert!(!suffix_fits(&m, ".part"));
    assert!(suffix_fits(&m, ".!qB"));
    assert_eq!(suffix_for_new(&m, ".part"), ".!qB");
    assert_eq!(suffix_for_new(&m, ".!bt"), ".!bt");
    assert_eq!(suffix_for_new(&meta(&["a.mkv"]), ".part"), ".part");
    // A file that only ends so is no other file's name.
    assert_eq!(suffix_for_new(&meta(&["a.part", "b.mkv"]), ".part"), ".part");
    // A setting that is not valid falls back to qBittorrent's.
    assert_eq!(suffix_for_new(&meta(&["a.mkv"]), "../x"), ".!qB");
    let long = format!("{}{}", "ю".repeat(100), "a".repeat(250 - 100 * name_units("ю")));
    assert_eq!(suffix_for_new(&meta(&[long.as_str()]), ".incomplete"), ".!qB");
    assert_eq!(suffix_for_new(&meta(&[long.as_str()]), ".part"), ".part");
}

/// Another ending: the files of the one before are found and renamed, a stranger's file in
/// the way stops it, and a finished file only loses it.
#[test]
fn an_unfinished_file_takes_another_ending() {
    let dir = tempfile::tempdir().unwrap();
    let m = meta(&["a.bin", "sub/b.bin", "c.bin"]);
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("a.bin.!qB"), b"0123456789").unwrap();
    std::fs::write(dir.path().join("sub/b.bin.!qB"), b"01234").unwrap();
    let layout = DiskLayout::new(dir.path(), &m, false, true);
    for i in 0..3 {
        let _ = layout.length_on_disk(i).unwrap();
    }
    assert!(layout.wants_ending(".part") && !layout.wants_ending(".!qB"));
    // Somebody's file: the ending is not taken.
    std::fs::write(dir.path().join("sub/b.bin.part"), b"theirs").unwrap();
    assert_eq!(
        layout.in_the_way_of(".part").unwrap(),
        Some(dir.path().join("sub").join("b.bin.part"))
    );
    std::fs::remove_file(dir.path().join("sub/b.bin.part")).unwrap();
    assert_eq!(layout.in_the_way_of(".part").unwrap(), None);
    layout.set_endings(layout.endings().then(".part"));
    // Not renamed yet, and found all the same, by a layout made after a crash too.
    assert!(!layout.past_endings_gone());
    let mut after_crash = m.clone();
    after_crash.endings = layout.endings();
    let again = DiskLayout::new(dir.path(), &after_crash, false, true);
    assert_eq!(again.length_on_disk(1).unwrap(), Some(5));
    assert_eq!(again.on_disk(1), Some(dir.path().join("sub/b.bin.!qB")));
    // a.bin is complete, sub/b.bin is not, c.bin is not there at all.
    assert!(layout.sync_names(&[10, 5, 0]).is_empty());
    assert!(dir.path().join("a.bin").exists());
    assert_eq!(std::fs::read(dir.path().join("sub/b.bin.part")).unwrap(), b"01234");
    assert!(!dir.path().join("sub/b.bin.!qB").exists());
    assert!(layout.past_endings_gone());
    // A chain of changes keeps every ending a file may have, once each.
    let e = Endings::only(".!qB").then(".part").then(".!bt").then(".part");
    assert_eq!(e.now, ".part");
    assert_eq!(e.before, [".!bt", ".!qB"]);
}

/// A download with its own ending names, finds and renames its files by it, and never
/// touches a file with qBittorrent's ending next to them.
#[test]
fn a_download_keeps_its_own_ending() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = meta(&["a.bin", "sub/b.bin"]);
    m.endings = Endings::only(".part");
    let layout = DiskLayout::new(dir.path(), &m, false, true);
    // Somebody else's file with qBittorrent's ending stays as it is.
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("a.bin.!qB"), b"theirs").unwrap();
    let file = layout.open_for_writing(0, false).unwrap();
    drop(file);
    assert_eq!(layout.on_disk(0).unwrap(), dir.path().join("a.bin.part"));
    std::fs::write(dir.path().join("sub/b.bin.part"), b"0123456789").unwrap();
    assert_eq!(
        layout.find(layout.places.lock()[1].as_ref().unwrap()).unwrap(),
        Some(dir.path().join("sub/b.bin.part"))
    );
    let moved = layout.rename(0, Path::new("c.bin")).unwrap().unwrap();
    assert_eq!(moved.1, dir.path().join("c.bin.part"));
    assert!(layout.sync_names(&[10, 0]).is_empty());
    assert!(dir.path().join("c.bin").exists());
    assert_eq!(std::fs::read(dir.path().join("a.bin.!qB")).unwrap(), b"theirs");
}

#[test]
fn a_file_and_a_folder_are_renamed() {
    let m = meta(&["a.bin", "sub/b.bin", "sub/deep/c.bin", "notes.txt"]);
    assert_eq!(
        plan_rename(&m, &s(&["a.bin"]), "A movie.bin").unwrap(),
        vec![(0, s(&["A movie.bin"]))]
    );
    assert_eq!(
        plan_rename(&m, &s(&["sub"]), "Extras").unwrap(),
        vec![
            (1, s(&["Extras", "b.bin"])),
            (2, s(&["Extras", "deep", "c.bin"]))
        ]
    );
    assert_eq!(
        plan_rename(&m, &s(&["sub", "deep"]), "more").unwrap(),
        vec![(2, s(&["sub", "more", "c.bin"]))]
    );
    assert!(plan_rename(&m, &s(&["a.bin"]), "a.bin").unwrap().is_empty());
    // Only the case changes: allowed, it is the same name to nobody else.
    assert_eq!(
        plan_rename(&m, &s(&["a.bin"]), "A.BIN").unwrap(),
        vec![(0, s(&["A.BIN"]))]
    );
}

#[test]
fn renames_that_clash_are_refused() {
    let m = meta(&["a.bin", "sub/b.bin", "notes.txt"]);
    let err = |from: &[&str], to: &str| {
        format!("{:#}", plan_rename(&m, &s(from), to).unwrap_err())
    };
    assert!(err(&["a.bin"], "NOTES.txt").contains("already has"));
    assert!(err(&["a.bin"], "sub").contains("both a file and a folder"));
    assert!(err(&["sub"], "a.bin").contains("both a file and a folder"));
    assert!(err(&["missing"], "x").contains("No such"));
    assert!(err(&["a.bin"], "bad|name").contains("cannot contain"));
}

#[test]
fn renames_are_applied_to_the_metainfo() {
    let mut m = meta(&["a.bin", "sub/b.bin"]);
    let mut renames = BTreeMap::new();
    renames.insert(1, s(&["Extras", "b.bin"]));
    renames.insert(7, s(&["ghost"]));
    renames.insert(0, s(&["..", "escape"]));
    apply_renames(&mut m, &renames);
    assert_eq!(m.files[0].path, s(&["a.bin"]), "an unsafe path is ignored");
    assert_eq!(m.files[1].path, s(&["Extras", "b.bin"]));
}

#[test]
fn names_follow_progress_and_the_option() {
    let dir = tempfile::tempdir().unwrap();
    let m = meta(&["a.bin", "sub/b.bin"]);
    let layout = DiskLayout::new(dir.path(), &m, false, true);
    {
        let mut places = layout.places.lock();
        for (i, rel) in ["a.bin.!qB", "sub/b.bin.!qB"].iter().enumerate() {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"0123456789").unwrap();
            places[i].as_mut().unwrap().on_disk = Some(path);
        }
    }
    assert!(layout.sync_names(&[10, 3]).is_empty());
    assert_eq!(layout.on_disk(0).unwrap(), dir.path().join("a.bin"));
    assert!(dir.path().join("a.bin").exists());
    assert_eq!(
        layout.on_disk(1).unwrap(),
        dir.path().join("sub/b.bin.!qB")
    );
    layout.set_incomplete_ext(false);
    assert!(layout.sync_names(&[10, 3]).is_empty());
    assert!(dir.path().join("sub/b.bin").exists());
    layout.set_incomplete_ext(true);
    assert!(layout.sync_names(&[10, 3]).is_empty());
    assert!(dir.path().join("sub/b.bin.!qB").exists());

    // A rename keeps the ending of an unfinished file.
    layout
        .rename(1, Path::new("Extras/b2.bin"))
        .unwrap()
        .unwrap();
    assert!(dir.path().join("Extras/b2.bin.!qB").exists());
    assert!(!dir.path().join("sub/b.bin.!qB").exists());
    layout.rename(0, Path::new("A.bin")).unwrap();
    assert_eq!(layout.on_disk(0).unwrap(), dir.path().join("A.bin"));
}

/// The room is taken at once, and what is written already stays.
#[test]
fn a_file_gets_its_room_or_the_drive_is_full() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("film.mkv");
    std::fs::write(&path, b"begun").unwrap();
    let file = OpenOptions::new().read(true).write(true).open(&path).unwrap();
    file.set_len(5_000_000).unwrap();
    set_len_with_room(&file, 5_000_000).unwrap();
    assert!(!is_sparse(&file.metadata().unwrap()));
    assert_eq!(lies(&path, 5_000_000), Lies::Whole);
    let data = std::fs::read(&path).unwrap();
    assert!(data.starts_with(b"begun") && data[5..].iter().all(|&b| b == 0));
    // Shorter again, as a file of another size.
    set_len_with_room(&file, 1000).unwrap();
    assert_eq!(file.metadata().unwrap().len(), 1000);
    #[cfg(target_os = "linux")]
    {
        let e = set_len_with_room(&file, 1 << 50).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::StorageFull);
        assert_eq!(file.metadata().unwrap().len(), 1000, "as it was");
    }
}

#[test]
fn a_rename_never_takes_the_place_of_another_file() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    std::fs::write(at("a"), b"a").unwrap();
    std::fs::write(at("b"), b"b").unwrap();
    let e = rename_noreplace(&at("a"), &at("b")).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!((std::fs::read(at("a")).unwrap(), std::fs::read(at("b")).unwrap()), (b"a".to_vec(), b"b".to_vec()));
    rename_noreplace(&at("a"), &at("c")).unwrap();
    assert!(!at("a").exists() && at("c").exists());
    // Only the case changes.
    rename_noreplace(&at("c"), &at("C")).unwrap();
    assert_eq!(std::fs::read(at("C")).unwrap(), b"a");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    #[cfg(target_os = "linux")]
    {
        // Two names of one file are two files here.
        std::fs::hard_link(at("b"), at("b2")).unwrap();
        assert!(rename_noreplace(&at("b"), &at("b2")).is_err());
        assert!(at("b").exists() && at("b2").exists());
    }
}

/// Issue #32: what the check asks of the disk before it reads: the length of each file under
/// either of its names, None only when it is under neither, in its own folder. A drive that
/// is not there is an error, never a missing file.
#[test]
fn the_length_on_the_disk_is_asked_under_both_names() {
    let home = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let m = meta(&["a.bin", "sub/b.bin", "c.bin", "d.bin"]);
    let layout = DiskLayout::new(home.path(), &m, false, true);
    layout.places.lock()[3].as_mut().unwrap().folder = other.path().to_owned();
    std::fs::write(home.path().join("a.bin"), b"0123456789").unwrap();
    std::fs::create_dir_all(home.path().join("sub")).unwrap();
    std::fs::write(home.path().join("sub/b.bin.!qB"), b"012").unwrap();
    std::fs::write(other.path().join("d.bin.!qB"), b"0").unwrap();
    // The engine's look a moment ago said a.bin is not there: the check looks again.
    layout.found_already(&[(0, None)]);
    let disk = storage(&layout, 4);
    assert_eq!(disk.length_on_disk(0).unwrap(), Some(10));
    assert_eq!(layout.on_disk(0).unwrap(), home.path().join("a.bin"), "noted for the read");
    assert_eq!(disk.length_on_disk(1).unwrap(), Some(3));
    assert_eq!(disk.length_on_disk(2).unwrap(), None);
    assert_eq!(disk.length_on_disk(3).unwrap(), Some(1), "in its own folder");
    // Gone since it was found: not there any more, not an error.
    std::fs::remove_file(home.path().join("a.bin")).unwrap();
    assert_eq!(disk.length_on_disk(0).unwrap(), None);
    assert_eq!(layout.on_disk(0), None);
    // Both names at once: the files cannot be told apart.
    std::fs::write(home.path().join("sub/b.bin"), b"x").unwrap();
    assert!(disk.length_on_disk(1).is_err());

    assert_eq!(volume_root(home.path()).parent(), None, "a drive's root");
    assert!(volume_root(home.path()).is_dir());
    if cfg!(windows) {
        assert_eq!(volume_root(Path::new(r"D:\a\b")), Path::new(r"D:\"));
        assert_eq!(volume_root(Path::new(r"\\srv\share\a")), Path::new(r"\\srv\share\"));
        // A drive letter that is not there: its files are not said to be missing.
        let free = ('E'..='Z')
            .map(|l| format!("{l}:\\"))
            .find(|root| !Path::new(root).exists());
        if let Some(free) = free {
            let gone = DiskLayout::new(&Path::new(&free).join("Downloads"), &m, false, true);
            let err = storage(&gone, 4).length_on_disk(0).unwrap_err();
            assert!(format!("{err:#}").contains("Is its drive connected"), "{err:#}");
        }
    } else {
        let drives = if cfg!(target_os = "macos") { "/Volumes" } else { "/media" };
        let drives = Path::new(drives);
        assert_eq!(volume_root(&drives.join("Ext/a")), drives.join("Ext"));
        assert_eq!(volume_root(Path::new("/Users/me/a")), Path::new("/"));
        let gone = DiskLayout::new(&drives.join("no-such-drive-32/in"), &m, false, true);
        let err = storage(&gone, 4).length_on_disk(0).unwrap_err();
        assert!(format!("{err:#}").contains("Is its drive connected"), "{err:#}");
    }
}

/// Issue #32: a folder that is not there at all (a download moved away, or not begun) holds
/// no file; a link to a folder that is gone (a junction, a drive mounted on a folder, then
/// unplugged) or a folder that cannot be asked is an error, never an empty folder.
#[test]
fn a_folder_that_cannot_be_asked_is_not_an_empty_one() {
    let root = tempfile::tempdir().unwrap();
    let m = meta(&["a.bin", "sub/b.bin"]);
    let length = |folder: &Path, index| {
        let layout = DiskLayout::new(folder, &m, false, true);
        storage(&layout, 2).length_on_disk(index)
    };
    // Not there, nor any folder of it: nothing to read.
    let moved = root.path().join("moved/away");
    assert_eq!(length(&moved, 0).unwrap(), None);
    assert_eq!(length(&moved, 1).unwrap(), None);
    // A link whose folder is gone.
    let target = root.path().join("target");
    std::fs::create_dir(&target).unwrap();
    let link = root.path().join("link");
    #[cfg(windows)]
    {
        // A junction needs no rights of an administrator, unlike a symbolic link.
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert_eq!(length(&link, 1).unwrap(), None, "the link leads to a folder");
    std::fs::remove_dir(&target).unwrap();
    let err = length(&link, 0).unwrap_err();
    assert!(format!("{err:#}").contains("Is its drive connected"), "{err:#}");
    let err = length(&link.join("deeper"), 1).unwrap_err();
    assert!(format!("{err:#}").contains("Is its drive connected"), "{err:#}");
    // A folder that cannot be looked into: what is in it is not known.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = root.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads every folder: nothing to try then.
        if std::fs::read_dir(&locked).is_err() {
            assert!(length(&locked, 0).is_err());
            assert!(length(&locked.join("in"), 0).is_err());
        }
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A storage over `layout`, as the session has it after the check.
fn storage(layout: &Arc<DiskLayout>, files: usize) -> DiskStorage {
    DiskStorage {
        layout: layout.clone(),
        slots: layout.new_slots(files),
        checked: true,
    }
}

#[test]
fn complete_files_are_closed_for_writing_once_their_data_is_on_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let m = meta(&["a.bin", "sub/b.bin"]);
    let layout = DiskLayout::new(dir.path(), &m, false, true);
    let disk = storage(&layout, 2);
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none(), "nothing yet");
    disk.pwrite_all(0, 0, b"0123456789").unwrap();
    disk.pwrite_all(1, 0, b"012").unwrap();
    assert!(dir.path().join("a.bin.!qB").exists() && dir.path().join("sub/b.bin.!qB").exists());
    let unflushed = || {
        layout
            .unflushed
            .iter()
            .map(|f| f.load(Ordering::SeqCst))
            .collect::<Vec<_>>()
    };
    assert_eq!(unflushed(), [true, true]);

    let progress = [10, 3];
    assert_eq!(layout.to_settle(&progress), [0], "only the complete one");
    layout.settle(&[0]);
    assert!(layout.to_settle(&progress).is_empty());
    assert_eq!(unflushed(), [false, true]);
    assert!(*layout.in_drive_cache.lock(), "the drive has not been told to write it yet");
    let mut buf = [0u8; 10];
    disk.pread_exact(0, 0, &mut buf).unwrap();
    assert_eq!(&buf, b"0123456789");
    assert!(layout.to_settle(&progress).is_empty(), "reading opens it for reading");

    layout.flush_data().unwrap();
    assert_eq!(unflushed(), [false, false]);
    assert!(!*layout.in_drive_cache.lock());

    // A pause closes everything; what was not flushed yet still is.
    disk.pwrite_all(1, 3, b"345").unwrap();
    let next = disk.take().unwrap();
    assert!(disk.pwrite_all(1, 6, b"6").is_err(), "the old storage is closed");
    layout.flush_data().unwrap();
    assert_eq!(unflushed(), [false, false]);

    // A file deleted by hand does not come back empty, with its pieces counted as there.
    std::fs::remove_file(dir.path().join("sub/b.bin.!qB")).unwrap();
    let err = next.pwrite_all(1, 6, b"6789").unwrap_err();
    assert!(format!("{err:#}").contains("gone from the disk"), "{err:#}");
    assert!(!dir.path().join("sub/b.bin.!qB").exists());
}

/// Issue #54: a read nobody asked for opens a file for itself alone; one that is open serves it.
#[test]
fn a_read_aside_leaves_no_file_open() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.bin"), b"0123456789").unwrap();
    let layout = DiskLayout::new(dir.path(), &meta(&["a.bin"]), false, true);
    let disk = storage(&layout, 1);
    let is_open = || matches!(*disk.slots[0].read(), Slot::Open { .. });
    let mut buf = [0u8; 4];
    disk.pread_exact_aside(0, 3, &mut buf).unwrap();
    assert_eq!((&buf, is_open()), (b"3456", false));
    disk.pread_exact(0, 0, &mut buf).unwrap();
    disk.pread_exact_aside(0, 6, &mut buf).unwrap();
    assert_eq!((&buf, is_open()), (b"6789", true));
    let next = disk.take().unwrap();
    assert!(disk.pread_exact_aside(0, 0, &mut buf).is_err(), "another storage has the files now");
    next.pread_exact_aside(0, 0, &mut buf).unwrap();
}

/// Issue #62: a place in a file made with its whole length that nobody wrote to is known without a read.
#[test]
fn what_was_never_written_is_known() {
    // A Mac makes no hole in a file under 16 MB.
    const HALF: u64 = 32 << 20;
    let dir = tempfile::tempdir().unwrap();
    let mut m = meta(&["a.bin", "b.bin"]);
    m.files[0].length = 2 * HALF;
    let layout = DiskLayout::new(dir.path(), &m, false, true);
    let disk = storage(&layout, 2);
    let file = std::fs::File::create(dir.path().join("a.bin.!qB")).unwrap();
    #[cfg(windows)]
    librqbit::storage::filesystem::mark_file_sparse(&file);
    file.set_len(2 * HALF).unwrap();
    file.pwrite_all(0, b"0123456789").unwrap();
    file.pwrite_all(HALF, b"0123456789").unwrap();
    for _ in 0..2 {
        assert!(disk.is_written(0, 0..10) && disk.is_written(0, 5..HALF + 1));
        assert!(!disk.is_written(0, HALF / 2..HALF / 2 + 1000));
        assert!(!disk.is_written(1, 0..10), "it is not there");
        assert!(matches!(*disk.slots[0].read(), Slot::Shut | Slot::Open { .. }));
        // The same by the open handle, which goes on reading where it is told to.
        let mut buf = [0u8; 4];
        disk.pread_exact(0, HALF, &mut buf).unwrap();
        assert_eq!(&buf, b"0123");
    }
}

/// Issue #21: every rename, move, copy, change of size and removal moves the count that
/// makes pieces taken on trust wait for a new hash; reads and writes of pieces do not, nor a
/// size that is right already. A storage `take` makes shares it.
#[test]
fn changes_of_the_files_are_counted_for_the_upload_check() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let m = meta(&["a.bin", "b.bin"]);
    let layout = DiskLayout::new(dir.path(), &m, false, true);
    let disk = storage(&layout, 2);
    let seen = std::cell::Cell::new(disk.files_changed());
    let moved = |what: &str| {
        let now = disk.files_changed();
        assert!(now > seen.get(), "{what} was not counted");
        seen.set(now);
    };
    disk.pwrite_all(0, 0, b"0123456789").unwrap();
    disk.pwrite_all(1, 0, b"0123456789").unwrap();
    let mut buf = [0u8; 10];
    disk.pread_exact(0, 0, &mut buf).unwrap();
    disk.ensure_file_length(0, 10).unwrap();
    assert_eq!(disk.files_changed(), seen.get(), "writes, reads and a right size");

    layout.sync_names(&[10, 10]);
    moved("the .!qB ending dropped");
    layout.rename(0, Path::new("A.bin")).unwrap();
    moved("a rename");
    disk.ensure_file_length(1, 12).unwrap();
    moved("a change of size");
    std::fs::copy(dir.path().join("b.bin"), other.path().join("b.bin")).unwrap();
    layout.moved_to(1, &other.path().join("b.bin"), other.path());
    moved("a copy to another folder");
    disk.remove_file(0, Path::new("A.bin")).unwrap();
    moved("a removal");
    let next = disk.take().unwrap();
    assert_eq!(next.files_changed(), seen.get(), "shared by the storage after a pause");
}

/// Files kept in another folder for a while (`Seed::split`): found, made, named and renamed
/// there; never pulled into the torrent's folder, not even over a file of that name there.
#[test]
fn a_file_in_another_folder_stays_in_it() {
    let home = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let m = meta(&["a.bin", "sub/b.bin", "c.bin"]);
    let layout = DiskLayout::new(home.path(), &m, false, true);
    for i in [1, 2] {
        layout.places.lock()[i].as_mut().unwrap().folder = other.path().to_owned();
    }
    assert_eq!(layout.folders(), [home.path(), other.path()]);
    std::fs::write(other.path().join("c.bin"), b"0123456789").unwrap();
    std::fs::write(home.path().join("c.bin"), b"not ours").unwrap();
    let disk = storage(&layout, 3);

    let mut buf = [0u8; 10];
    disk.pread_exact(2, 0, &mut buf).unwrap();
    assert_eq!(&buf, b"0123456789", "found in its own folder");
    assert_eq!(layout.on_disk(2).unwrap(), other.path().join("c.bin"));

    disk.pwrite_all(1, 0, b"012").unwrap();
    let marked = other.path().join("sub/b.bin.!qB");
    assert!(marked.exists(), "made there, with the ending");
    assert!(!home.path().join("sub").exists());
    assert!(layout.sync_names(&[0, 3, 10]).is_empty());
    assert_eq!(layout.on_disk(1).unwrap(), marked);
    disk.pwrite_all(1, 3, b"3456789").unwrap();
    assert!(layout.sync_names(&[0, 10, 10]).is_empty());
    assert_eq!(layout.on_disk(1).unwrap(), other.path().join("sub/b.bin"));
    assert!(other.path().join("sub/b.bin").exists() && !marked.exists());
    assert_eq!(layout.on_disk(2).unwrap(), other.path().join("c.bin"));
    assert_eq!(std::fs::read(home.path().join("c.bin")).unwrap(), b"not ours");

    layout.rename(1, Path::new("Extras/b2.bin")).unwrap().unwrap();
    assert!(other.path().join("Extras/b2.bin").exists());
    assert!(!home.path().join("Extras").exists());

    // Not opened yet (a paused download after a restart): renamed where it is.
    let fresh = DiskLayout::new(home.path(), &m, false, true);
    fresh.places.lock()[2].as_mut().unwrap().folder = other.path().to_owned();
    fresh.rename(2, Path::new("d.bin")).unwrap().unwrap();
    assert!(other.path().join("d.bin").exists() && !other.path().join("c.bin").exists());
    assert_eq!(std::fs::read(home.path().join("c.bin")).unwrap(), b"not ours");
    assert!(!home.path().join("d.bin").exists());
}

#[test]
fn a_layout_puts_the_files_kept_apart_in_their_folder() {
    let m = meta(&["a.bin", "b.bin"]);
    let seed = crate::store::Seed {
        folder: "/h".into(),
        split: Some(crate::store::Split {
            folder: "/i".into(),
            files: [1].into(),
        }),
        ..Default::default()
    };
    let layout = DiskLayout::of_seed(&seed, &m, false, true);
    assert_eq!(layout.folders(), [Path::new("/h"), Path::new("/i")]);
    let places = layout.places.lock();
    assert_eq!(places[0].as_ref().unwrap().full(), Path::new("/h/a.bin"));
    assert_eq!(places[1].as_ref().unwrap().full(), Path::new("/i/b.bin"));
}

#[test]
fn files_not_opened_yet_are_renamed_on_disk() {
    // A paused download after a restart: its storage never opened the files.
    let dir = tempfile::tempdir().unwrap();
    let m = meta(&["a.bin", "sub/b.bin", "c.bin"]);
    let layout = DiskLayout::new(dir.path(), &m, false, true);
    std::fs::write(dir.path().join("a.bin"), b"done").unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/b.bin.!qB"), b"part").unwrap();

    let moved = layout.rename(0, Path::new("A movie.bin")).unwrap();
    assert_eq!(
        moved,
        Some((dir.path().join("a.bin"), dir.path().join("A movie.bin")))
    );
    assert!(dir.path().join("A movie.bin").exists());
    assert!(!dir.path().join("a.bin").exists());
    assert_eq!(layout.on_disk(0), None, "still not opened");

    layout.rename(1, Path::new("Extras/b.bin")).unwrap();
    assert!(dir.path().join("Extras/b.bin.!qB").exists());
    assert!(!dir.path().join("sub/b.bin.!qB").exists());

    // Nothing on disk yet: only the name in the list changes.
    assert_eq!(layout.rename(2, Path::new("d.bin")).unwrap(), None);
    assert_eq!(layout.places.lock()[2].as_ref().unwrap().rel, Path::new("d.bin"));
    assert_eq!(
        layout.places.lock()[0].as_ref().unwrap().rel,
        Path::new("A movie.bin")
    );
}

/// Issue #63: files where nothing is left to do are not looked at again each second, until one of them
/// is opened, named, moved or gets more bytes, or the endings change.
#[test]
fn files_in_order_are_looked_at_again_when_something_changes() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let layout = DiskLayout::new(dir.path(), &meta(&["a.bin", "b.bin"]), false, true);
    let disk = storage(&layout, 2);
    let look = |progress: [u64; 2]| {
        assert!(layout.sync_names(&progress).is_empty());
        layout.to_settle(&progress)
    };
    assert!(!layout.in_order(20), "nobody has looked");
    disk.pwrite_all(0, 0, b"0123456789").unwrap();
    disk.pwrite_all(1, 0, b"01234").unwrap();
    assert_eq!(look([10, 5]), [0]);
    assert!(!layout.in_order(15), "a complete file is open for writing");
    layout.settle(&[0]);
    assert!(look([10, 5]).is_empty());
    assert!(layout.in_order(15) && !layout.in_order(20), "only while it has these bytes");

    let changed = |what: &str| {
        assert!(!layout.in_order(20), "{what}");
        let left = look([10, 10]);
        layout.settle(&left);
        look([10, 10]);
        assert!(layout.in_order(20), "{what}");
    };
    disk.pwrite_all(1, 5, b"56789").unwrap();
    changed("the other half came");
    assert!(dir.path().join("b.bin").exists());
    disk.pwrite_all(0, 0, b"9").unwrap();
    changed("opened for writing");
    layout.rename(0, Path::new("c.bin")).unwrap();
    changed("another name");
    layout.set_incomplete_ext(false);
    changed("no ending any more");
    layout.set_endings(Endings::only(".part"));
    changed("another ending");
    std::fs::copy(dir.path().join("b.bin"), other.path().join("b.bin")).unwrap();
    layout.moved_to(1, &other.path().join("b.bin"), other.path());
    changed("another folder");
    let mut buf = [0u8; 10];
    disk.pread_exact(1, 0, &mut buf).unwrap();
    changed("opened for reading");
    layout.look_again();
    changed("somebody asked for a look");

    // A name that is taken is tried again, and a file nobody has read yet keeps its own.
    disk.pwrite_all(0, 0, b"0").unwrap();
    layout.set_incomplete_ext(true);
    std::fs::write(dir.path().join("c.bin.part"), b"another's").unwrap();
    assert_eq!(layout.sync_names(&[5, 10]).len(), 1);
    assert!(!layout.in_order(15));
    assert!(layout.sync_names_but(&[10, 10], |index| index == 0).is_empty());
    assert!(!layout.in_order(20));
}
