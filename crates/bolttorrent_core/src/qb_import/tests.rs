use super::*;

const HASH_LEN: usize = 20;
const FOLDER: &str = if cfg!(windows) { "D:/Torrents" } else { "/Volumes/Data/Torrents" };

fn text(s: &str) -> Vec<u8> {
    string(s.as_bytes())
}

fn dict(items: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let sorted: BTreeMap<&str, &Vec<u8>> = items.iter().map(|(k, v)| (*k, v)).collect();
    let mut out = vec![b'd'];
    for (k, v) in sorted {
        out.extend(text(k));
        out.extend(v);
    }
    out.push(b'e');
    out
}

fn num(n: i64) -> Vec<u8> {
    format!("i{n}e").into_bytes()
}

/// A folder "Show" with `a.mkv`, `subs\a.srt` and `readme.txt`, two pieces.
fn folder_torrent() -> Vec<u8> {
    let file = |path: &[&str], len: i64| {
        dict(&[
            ("length", num(len)),
            ("path", listed(path.iter().map(|p| text(p)))),
        ])
    };
    let info = dict(&[
        (
            "files",
            listed(
                [
                    file(&["a.mkv"], 30_000),
                    file(&["subs", "a.srt"], 1_000),
                    file(&["readme.txt"], 500),
                ]
                .into_iter(),
            ),
        ),
        ("name", text("Show")),
        ("piece length", num(16_384)),
        ("pieces", string(&[7; 2 * HASH_LEN])),
    ]);
    dict(&[("comment", text("hi")), ("info", info)])
}

fn resume(extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut all = vec![
        ("save_path", text(FOLDER)),
        ("qBt-savePath", text(FOLDER)),
        ("paused", num(0)),
        ("auto_managed", num(1)),
        ("pieces", string(&[1, 1])),
        ("added_time", num(1_700_000_000)),
        ("completed_time", num(1_700_100_000)),
        ("total_uploaded", num(5_000)),
    ];
    for (k, v) in extra {
        all.retain(|(have, _)| have != k);
        all.push((k, v.clone()));
    }
    dict(&all)
}

fn found(extra: &[(&str, Vec<u8>)]) -> Found {
    take(&resume(extra), &folder_torrent(), GlobalLimits::default()).unwrap()
}

fn carried(f: &Found) -> &Carried {
    f.request.opts.carried.as_deref().unwrap()
}

fn one_file(count: usize) -> Vec<u8> {
    let info = dict(&[
        ("length", num((count * 16_384 - 7) as i64)),
        ("name", text("film.mkv")),
        ("piece length", num(16_384)),
        ("pieces", string(&vec![7; count * HASH_LEN])),
    ]);
    dict(&[("info", info)])
}

#[test]
fn both_piece_maps_use_the_piece_count_of_the_torrent() {
    let check = |count, pieces: &[u8], complete| {
        let r = resume(&[("pieces", string(pieces)), ("qBt-seedStatus", num(1))]);
        let f = take(&r, &one_file(count), GlobalLimits::default()).unwrap();
        assert_eq!(f.request.opts.skip_check, complete, "{count} pieces: {pieces:x?}");
        assert_eq!(carried(&f).finished_unix.is_some(), complete);
        assert_eq!(f.files.len(), usize::from(complete));
    };
    check(1, &[1], true);
    check(1, &[0x80], true);
    check(1, &[2], false); // verified flag alone is not "have"
    check(1, &[0], false);
    check(3, &[1, 3, 1], true);
    check(3, &[1, 2, 1], false);
    check(8, &[0xff], true);
    check(8, &[0x7f], false);
    check(13, &[0xff, 0xf8], true);
    check(13, &[0xff, 0xfb], true); // ignore unused low bits
    check(13, &[0xfd, 0xff], false);
    check(13, &[0xff, 0xf7], false);
    check(13, &[0xff], false);
    check(13, &[0xff; 3], false);
    check(13, &[1; 14], false);
}

/// Complete there for the files chosen in it: it was finished, and its files are not taken for
/// ones still to come when they are not where they should be (issue #44). One without a date
/// was finished all the same.
#[test]
fn complete_for_the_chosen_files_is_finished() {
    let chosen = |priorities: [i64; 3], pieces: &[u8]| {
        let list = listed(priorities.into_iter().map(num));
        found(&[("pieces", string(pieces)), ("file_priority", list)])
    };
    // a.mkv ends in the second piece with the other two.
    let f = chosen([1, 0, 0], &[1, 1]);
    assert!(carried(&f).finished_unix.is_some() && f.files.len() == 1);
    assert!(f.files_lost(), "nothing is at that place here");
    let f = chosen([0, 1, 1], &[0, 1]);
    assert!(carried(&f).finished_unix.is_some() && !f.request.opts.skip_check);
    assert_eq!(f.files.len(), 2);
    let f = chosen([1, 0, 0], &[0, 1]);
    assert!(carried(&f).finished_unix.is_none() && f.files.is_empty());
    let nothing = [("completed_time", num(0)), ("added_time", num(0))];
    assert!(carried(&found(&nothing)).finished_unix.is_some());
}

/// Issue #44: names of Windows-1252 without UTF-8 beside them, which qBittorrent saved with "_"
/// and does not name in its record. They are found on the disk, also beside the files 2.6.0
/// began under the names it read, and in a folder with such a name; one that is not there is
/// still looked for by the name read here.
#[test]
fn files_saved_with_underscores_are_found() {
    let tmp = tempfile::tempdir().unwrap();
    let (backup, base) = (tmp.path().join("BT_backup"), tmp.path().join("Torrents"));
    let names: [&[u8]; 3] = [b"The week\x92s end.zip", b"\x91a\x92.zip", b"plain.zip"];
    let read = ["The week’s end.zip", "‘a’.zip", "plain.zip"];
    let there = ["The week_s end.zip", "_a_.zip", "plain.zip"];
    let write = |folder: &str, name: &str, bytes: &[u8]| {
        std::fs::create_dir_all(base.join(folder)).unwrap();
        std::fs::write(base.join(folder).join(name), bytes).unwrap();
    };
    let find = |top: &[u8]| {
        let files = names.iter().map(|n| {
            dict(&[("length", num(5)), ("path", listed([string(n)].into_iter()))])
        });
        let info = dict(&[
            ("files", listed(files)),
            ("name", string(top)),
            ("piece length", num(16_384)),
            ("pieces", string(&[7; HASH_LEN])),
        ]);
        let torrent = dict(&[("info", info)]);
        let hash = info_hash(&torrent).unwrap();
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(backup.join(format!("{hash}.torrent")), torrent).unwrap();
        let folder = base.display().to_string().replace('\\', "/");
        let resume = resume(&[("save_path", text(&folder)), ("pieces", string(&[1]))]);
        std::fs::write(backup.join(format!("{hash}.fastresume")), resume).unwrap();
        super::read(&backup, &hash, GlobalLimits::default()).unwrap()
    };
    let renames = |f: &Found| -> Vec<String> {
        carried(f).renames.values().map(|p| p.join("/")).collect()
    };
    // Nowhere: as it was read, and lost.
    let f = find(b"Show");
    assert!(f.files_lost() && carried(&f).renames.is_empty());
    for name in there {
        write("Show", name, b"12345");
    }
    let f = find(b"Show");
    assert!(!f.files_lost());
    assert_eq!(renames(&f), there[..2]);
    assert_eq!(f.content(), base.join("Show"));
    assert!(carried(&f).have.is_some() && f.request.opts.skip_check);
    assert!(f.request.opts.folder_name.is_none());
    // Begun anew by 2.6.0: the whole size, and nothing in it.
    for name in &read[..2] {
        let file = std::fs::File::create(base.join("Show").join(name)).unwrap();
        #[cfg(windows)]
        librqbit::storage::filesystem::mark_file_sparse(&file);
        file.set_len(5).unwrap();
    }
    assert_eq!(renames(&find(b"Show")), there[..2]);
    // One of them is gone from the disk.
    std::fs::remove_file(base.join("Show").join(there[1])).unwrap();
    std::fs::remove_file(base.join("Show").join(read[1])).unwrap();
    let f = find(b"Show");
    assert!(f.files_lost() && renames(&f) == there[..1]);
    // The torrent's own folder.
    for name in there {
        write("It_s a show", name, b"12345");
    }
    let f = find(b"It\x92s a show");
    assert!(!f.files_lost());
    assert_eq!(f.request.opts.folder_name.as_deref(), Some("It_s a show"));
    assert_eq!(renames(&f), there[..2]);
}

#[test]
fn both_layouts_give_the_map_of_a_bitv() {
    let map = |version: Option<i64>, count, pieces: &[u8]| {
        let mut keys = vec![("pieces", string(pieces))];
        keys.extend(version.map(|v| ("file-version", num(v))));
        let r = resume(&keys);
        pieces_had(&parse(&r).unwrap(), count).0.map(Vec::from)
    };
    // One byte a piece: bit 0 is "have", bit 1 "verified" alone is not.
    assert_eq!(map(Some(1), 3, &[1, 2, 3]), Some(vec![0xa0]));
    assert_eq!(map(None, 10, &[1; 10]), Some(vec![0xff, 0xc0]));
    // Packed: as it is, without the bits past the last piece.
    assert_eq!(map(Some(2), 13, &[0xf7, 0xb7]), Some(vec![0xf7, 0xb0]));
    assert_eq!(map(None, 16, &[0x0f, 0x01]), Some(vec![0x0f, 0x01]));
    assert_eq!(map(None, 1, &[0x80]), Some(vec![0x80]));
    assert_eq!(map(None, 1, &[0x40]), Some(vec![0]));
    // Of another length or version: none, and the files are checked.
    assert_eq!(map(Some(2), 13, &[0xff; 13]), None);
    assert_eq!(map(Some(1), 13, &[0xff; 2]), None);
    assert_eq!(map(Some(3), 13, &[0xff; 2]), None);
    assert_eq!(map(None, 13, &[0xff; 3]), None);
    assert_eq!(map(None, 0, &[]), None);
}

const SHOW: &[u8] = include_bytes!("../../tests/data/qb_import/show.torrent");
const COMPLETE: &[u8] = include_bytes!("../../tests/data/qb_import/complete.fastresume");
const PARTIAL: &[u8] = include_bytes!("../../tests/data/qb_import/partial.fastresume");

/// Resume data libtorrent wrote, with `keys` put in place of its own.
fn changed(raw: &[u8], keys: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let Some(Node::Dict(entries)) = parse(raw) else {
        panic!("not a dictionary");
    };
    let mut all: BTreeMap<Vec<u8>, Vec<u8>> = entries
        .iter()
        .map(|(k, _, r)| (k.to_vec(), raw[r.clone()].to_vec()))
        .collect();
    for (k, v) in keys {
        all.insert(k.as_bytes().to_vec(), v.clone());
    }
    let mut out = vec![b'd'];
    for (k, v) in all {
        out.extend(string(&k));
        out.extend(v);
    }
    out.push(b'e');
    out
}

/// Real resume data of libtorrent 2 (`tests/data/qb_import`): 13 pieces, the map packed.
#[test]
fn resume_data_of_libtorrent_2_brings_its_map() {
    let take_real = |raw: &[u8]| {
        let r = changed(raw, &[("save_path", text(FOLDER))]);
        take(&r, SHOW, GlobalLimits::default()).unwrap()
    };
    let complete = take_real(COMPLETE);
    assert!(complete.request.opts.skip_check);
    assert_eq!(carried(&complete).have.as_deref(), Some(&[0xff, 0xf8][..]));
    assert!(carried(&complete).finished_unix.is_some());
    assert_eq!(complete.files.len(), 2);
    let partial = take_real(PARTIAL);
    assert!(!partial.request.opts.skip_check);
    assert_eq!(carried(&partial).have.as_deref(), Some(&[0xf7, 0xb0][..]));
    assert_eq!(carried(&partial).finished_unix, None);
    assert!(partial.files.is_empty());
    assert!(partial.request.start_paused, "stopped there, stopped here");
    // The places of the files among the pieces.
    let spans: Vec<(u64, u64)> = partial.spans.iter().map(|s| (s.offset, s.length)).collect();
    assert_eq!(spans, [(0, 200_000), (200_000, 10_000)]);
}

/// The map comes over only as far as the files on the disk can hold it: a file it downloads
/// that is not there, or too short or too long for the pieces the map has of it, leaves the
/// whole map behind; one it does not download is no reason to (issue #54).
#[test]
fn the_map_comes_over_only_where_the_files_are() {
    let case = |raw: &[u8], keys: &[(&str, Vec<u8>)], files: &[(&str, u64)]| {
        let tmp = tempfile::tempdir().unwrap();
        let backup = tmp.path().join("BT_backup");
        let show = tmp.path().join("Show");
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::create_dir_all(&show).unwrap();
        for (name, len) in files {
            let path = show.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let file = std::fs::File::create(path).unwrap();
            file.set_len(*len).unwrap();
        }
        let folder = tmp.path().to_string_lossy().replace('\\', "/");
        let mut keys = keys.to_vec();
        keys.push(("save_path", text(&folder)));
        let hash = info_hash(SHOW).unwrap();
        std::fs::write(backup.join(format!("{hash}.torrent")), SHOW).unwrap();
        std::fs::write(backup.join(format!("{hash}.fastresume")), changed(raw, &keys)).unwrap();
        let found = read(&backup, &hash, GlobalLimits::default()).unwrap();
        let have = carried(&found).have.as_deref().map(<[u8]>::to_vec);
        // Looked at while the files are there.
        let lost = found.files_lost();
        (have, Seen { found, lost })
    };
    struct Seen {
        found: Found,
        lost: bool,
    }
    let partial = Some(vec![0xf7, 0xb0]);
    // Partial: b.txt holds none of its pieces, so it need not be there.
    assert_eq!(case(PARTIAL, &[], &[("a.bin", 200_000)]).0, partial);
    assert_eq!(case(PARTIAL, &[], &[("a.bin.!qB", 200_000)]).0, partial, "unfinished");
    assert_eq!(case(PARTIAL, &[], &[]).0, None, "a.bin is not there");
    assert_eq!(case(PARTIAL, &[], &[("a.bin", 11 * 16_384)]).0, None, "too short");
    assert_eq!(case(PARTIAL, &[], &[("a.bin", 200_001)]).0, None, "too long");
    // Complete.
    let both = [("a.bin", 200_000), ("b.txt", 10_000)];
    let (have, seen) = case(COMPLETE, &[], &both);
    assert_eq!(have, Some(vec![0xff, 0xf8]));
    assert!(seen.found.request.opts.skip_check && !seen.lost);
    let (have, seen) = case(COMPLETE, &[], &both[..1]);
    assert_eq!(have, None, "b.txt is chosen and not there");
    assert!(seen.lost);
    // b.txt not chosen there and not here: the piece it shares with a.bin was whole in a.bin,
    // and the check settles the rest (issue #54).
    let left_out = ("file_priority", listed([num(4), num(0)].into_iter()));
    let (have, seen) = case(COMPLETE, std::slice::from_ref(&left_out), &both[..1]);
    assert_eq!(have, Some(vec![0xff, 0xf8]));
    assert_eq!(seen.found.request.only_files.as_deref(), Some(&[0][..]));
    assert!(!seen.lost && carried(&seen.found).renames.is_empty());
    // In `.unwanted`, as its record says or not, whole or not: read there.
    let at = |name: &str| ("mapped_files", listed([text("Show/a.bin"), text(name)].into_iter()));
    let there = |files: &[(&str, u64)], name: &str| {
        let files = [&both[..1], files].concat();
        let (have, seen) = case(COMPLETE, &[left_out.clone(), at(name)], &files);
        assert_eq!(have, Some(vec![0xff, 0xf8]));
        carried(&seen.found).renames.get(&1).map(|p| p.join("/"))
    };
    let inside = Some(".unwanted/b.txt".to_owned());
    assert_eq!(there(&[(".unwanted/b.txt.!qB", 9_000)], "Show/.unwanted/b.txt.!qB"), inside);
    assert_eq!(there(&[(".unwanted/b.txt", 10_000)], "Show/.unwanted/b.txt"), inside);
    assert_eq!(there(&[(".unwanted/b.txt", 9_000)], "Show/b.txt"), inside);
    // At its own place too: qBittorrent's is the one its record names.
    let two = [(".unwanted/b.txt.!qB", 9_000), ("b.txt.!qB", 10_000)];
    assert_eq!(there(&two, "Show/.unwanted/b.txt.!qB"), inside);
    assert_eq!(there(&two, "Show/b.txt.!qB"), None);
    assert_eq!(there(&two[1..], "Show/.unwanted/b.txt.!qB"), None);
    // Nothing there that could be it.
    let odd = [(".unwanted/b.txt", 9_000), (".unwanted/b.txt.!qB", 9_000)];
    assert_eq!(there(&odd, "Show/.unwanted/b.txt"), None);
    assert_eq!(there(&[(".unwanted/b.txt", 10_001)], "Show/.unwanted/b.txt"), None);
    // A damaged map is no map.
    let short = ("pieces", string(&[0xff]));
    let (have, seen) = case(COMPLETE, &[short], &both);
    assert_eq!(have, None);
    assert!(!seen.found.request.opts.skip_check);
    // One without a piece saves no reading.
    let none = ("pieces", string(&[0, 0]));
    assert_eq!(case(PARTIAL, &[none], &both).0, None);
}

#[test]
fn a_bad_map_cannot_fall_back_to_seed_status() {
    for pieces in [string(&[]), num(1), listed([num(1)].into_iter())] {
        let f = found(&[("pieces", pieces), ("qBt-seedStatus", num(1))]);
        assert!(!f.request.opts.skip_check);
    }
    for status in [0, 1] {
        let r = dict(&[("save_path", text(FOLDER)), ("qBt-seedStatus", num(status))]);
        let f = take(&r, &folder_torrent(), GlobalLimits::default()).unwrap();
        assert_eq!(f.request.opts.skip_check, status == 1);
    }
}

#[test]
fn an_explicit_resume_version_disambiguates_a_single_piece() {
    for (version, byte, complete) in [
        (1, 1, true),
        (2, 0x80, true),
        (1, 0x80, false),
        (2, 1, false),
        (3, 0xff, false),
    ] {
        let r = resume(&[("file-version", num(version)), ("pieces", string(&[byte]))]);
        let f = take(&r, &one_file(1), GlobalLimits::default()).unwrap();
        assert_eq!(f.request.opts.skip_check, complete);
    }
    let short = found(&[("file-version", num(1)), ("pieces", string(&[0xff]))]);
    assert!(!short.request.opts.skip_check, "a truncated v1 map is not a packed map");
    let long = found(&[("file-version", num(2)), ("pieces", string(&[1, 1]))]);
    assert!(!long.request.opts.skip_check, "an oversized v2 map is not a v1 map");
}

#[test]
fn a_packed_resume_checks_the_files_before_skipping_the_full_check() {
    let tmp = tempfile::tempdir().unwrap();
    let backup = tmp.path().join("BT_backup");
    std::fs::create_dir(&backup).unwrap();
    let folder = tmp.path().to_string_lossy().replace('\\', "/");
    let torrent = one_file(13);
    let hash = info_hash(&torrent).unwrap();
    let resume = resume(&[
        ("file-format", text("libtorrent resume file")),
        ("file-version", num(2)),
        ("pieces", string(&[0xff, 0xf8])),
        ("save_path", text(&folder)),
        ("qBt-savePath", text(&folder)),
    ]);
    std::fs::write(backup.join(format!("{hash}.torrent")), torrent).unwrap();
    std::fs::write(backup.join(format!("{hash}.fastresume")), resume).unwrap();
    let f = read(&backup, &hash, GlobalLimits::default()).unwrap();
    assert!(f.request.opts.skip_check && f.files_lost());
    let file = std::fs::File::create(tmp.path().join("film.mkv")).unwrap();
    file.set_len(13 * 16_384).unwrap();
    assert!(f.files_lost());
    file.set_len(13 * 16_384 - 7).unwrap();
    assert!(!f.files_lost());
    assert_eq!(carried(&f).finished_unix, Some(1_700_100_000));
    assert!(carried(&f).final_folder.is_none());
}

#[cfg(not(windows))]
#[test]
fn a_folder_of_a_mac_is_taken_as_it_is() {
    let f = found(&[
        ("save_path", text("/Volumes/Data/Torrents")),
        ("qBt-savePath", text("/Volumes/Data/Torrents")),
        ("mapped_files", listed([text("Show/a.mkv"), text("Show/subs/b.srt")].into_iter())),
    ]);
    assert_eq!(f.request.folder, PathBuf::from("/Volumes/Data/Torrents"));
    assert_eq!(carried(&f).renames.len(), 1);
    let portable = take(
        &resume(&[("save_path", text("Torrents"))]),
        &folder_torrent(),
        GlobalLimits::default(),
    );
    assert!(portable.is_err(), "a folder relative to qBittorrent");
}

#[test]
fn trackers_go_back_into_the_torrent_and_the_hash_stays() {
    let before = Metainfo::parse(&folder_torrent()).unwrap();
    let f = found(&[
        (
            "trackers",
            listed(
                [
                    listed([text("https://one/ann"), text("https://two/ann")].into_iter()),
                    listed([text("udp://three:80")].into_iter()),
                ]
                .into_iter(),
            ),
        ),
        ("url-list", listed([text("https://seed/files/")].into_iter())),
    ]);
    let after = Metainfo::parse(&f.torrent).unwrap();
    assert_eq!(after.info_hash, before.info_hash);
    assert_eq!(
        after.trackers,
        [
            ("https://one/ann".to_owned(), 0),
            ("https://two/ann".to_owned(), 0),
            ("udp://three:80".to_owned(), 1)
        ]
    );
    assert_eq!(after.web_seed_urls, ["https://seed/files/"]);
    assert_eq!(after.comment.as_deref(), Some("hi"));
}

#[cfg(windows)]
#[test]
fn a_finished_torrent_goes_on_where_it_is() {
    let f = found(&[
        ("qBt-name", text("Мой сериал")),
        ("qBt-category", text("Films")),
        ("qBt-tags", listed([text("hd"), text("дом")].into_iter())),
        ("seeding_time", num(3_600)),
        ("upload_rate_limit", num(10_240)),
        ("download_rate_limit", num(-1)),
    ]);
    assert_eq!(f.name, "Мой сериал");
    assert_eq!(f.category.as_deref(), Some("Films"));
    let r = &f.request;
    assert_eq!(r.folder, Path::new("D:\\Torrents"));
    assert_eq!(f.content(), Path::new("D:\\Torrents\\Show"));
    assert_eq!(
        f.files[0],
        (PathBuf::from("D:\\Torrents\\Show\\a.mkv"), 30_000),
        "its files are looked for in its own folder"
    );
    assert_eq!(r.opts.layout, Some(ContentLayout::Original));
    assert!(r.opts.skip_check && !r.start_paused && r.only_files.is_none());
    let c = carried(&f);
    assert!(c.renames.is_empty());
    assert_eq!(c.tags, ["hd", "дом"]);
    assert_eq!((c.uploaded_total, c.seeding_secs), (5_000, 3_600));
    assert_eq!(c.added_unix, Some(1_700_000_000));
    assert_eq!(c.finished_unix, Some(1_700_100_000));
    assert_eq!((c.up_limit_kib, c.down_limit_kib), (Some(10), None));
    assert!(!c.forced);
}

#[cfg(windows)]
#[test]
fn an_unfinished_one_is_checked_and_moves_on_when_done() {
    let f = found(&[
        ("pieces", string(&[1, 0])),
        ("save_path", text("E:\\Incomplete")),
        ("file_priority", listed([num(7), num(0), num(1)].into_iter())),
        ("paused", num(1)),
        ("auto_managed", num(0)),
        (
            "mapped_files",
            listed(
                [
                    text("Show\\a.mkv.!qB"),
                    text("Show\\.unwanted\\subs\\a.srt"),
                    text(""),
                ]
                .into_iter(),
            ),
        ),
    ]);
    let r = &f.request;
    assert!(!r.opts.skip_check && r.start_paused);
    assert_eq!(r.folder, Path::new("E:\\Incomplete"));
    assert_eq!(r.only_files.as_deref(), Some(&[0, 2][..]));
    let c = carried(&f);
    assert!(c.renames.is_empty(), "qBittorrent's own marks are no renames: {:?}", c.renames);
    assert_eq!(c.high_files, [0]);
    assert_eq!(c.final_folder.as_deref(), Some(Path::new("D:\\Torrents")));
    assert_eq!(c.finished_unix, None);
}

#[cfg(windows)]
#[test]
fn layouts_and_renamed_files_are_found_again() {
    let mapped = |names: &[&str]| ("mapped_files", listed(names.iter().map(|n| text(n))));
    // "Don't create subfolder".
    let f = found(&[mapped(&["a.mkv", "subs\\a.srt", "readme.txt"])]);
    assert_eq!(f.request.folder, Path::new("D:\\Torrents"));
    assert_eq!(f.request.opts.layout, Some(ContentLayout::NoSubfolder));
    assert!(carried(&f).renames.is_empty());
    // The folder renamed, and one file in it.
    let f = found(&[mapped(&["Serial/S01E01.mkv", "Serial/subs/a.srt", "Serial/readme.txt"])]);
    assert_eq!(f.request.folder, Path::new("D:\\Torrents"));
    assert_eq!(f.request.opts.layout, Some(ContentLayout::Original));
    assert_eq!(f.request.opts.folder_name.as_deref(), Some("Serial"));
    assert_eq!(f.files[0].0, Path::new("D:\\Torrents\\Serial\\S01E01.mkv"));
    assert_eq!(
        carried(&f).renames,
        BTreeMap::from([(0, vec!["S01E01.mkv".to_owned()])])
    );
    // A path that climbs out, and a name Windows refuses.
    for bad in ["..\\a.mkv", "Show\\a?.mkv"] {
        let r = resume(&[mapped(&[bad])]);
        assert!(take(&r, &folder_torrent(), GlobalLimits::default()).is_err(), "{bad}");
    }
}

#[test]
fn limits_keep_their_meaning() {
    let ini = "[BitTorrent]\r\nSession\\GlobalMaxRatio=1.5\r\nSession\\GlobalMaxSeedingMinutes=-1\r\n";
    let global = GlobalLimits::from_ini(ini);
    assert_eq!((global.ratio, global.seed_mins), (Some(1.5), None));
    let of = |extra: &[(&str, Vec<u8>)]| {
        let f = take(&resume(extra), &folder_torrent(), global).unwrap();
        carried(&f).limits
    };
    // Follows qBittorrent's global ones, not ours.
    let l = of(&[("qBt-ratioLimit", num(-2000)), ("qBt-seedingTimeLimit", num(-2))]);
    assert_eq!((l.ratio, l.seed_time_mins), (LimitChoice::Own(1.5), LimitChoice::Unlimited));
    let l = of(&[("qBt-ratioLimit", num(-1000)), ("qBt-seedingTimeLimit", num(90))]);
    assert_eq!((l.ratio, l.seed_time_mins), (LimitChoice::Unlimited, LimitChoice::Own(90)));
    let l = of(&[
        ("qBt-ratioLimit", num(750)),
        ("qBt-shareLimitAction", text("RemoveWithContent")),
    ]);
    assert_eq!((l.ratio, l.action), (LimitChoice::Own(0.75), Some(ShareAction::Stop)));
}

/// Issue #27: "Default" limits follow the category where it has values of its own; the
/// rest keep qBittorrent's global values, and the torrent's own stay its own.
#[test]
fn default_limits_follow_the_category_that_has_them() {
    use crate::share::CategoryShare;
    let ini = "[BitTorrent]\r\nSession\\GlobalMaxRatio=1.5\r\nSession\\GlobalMaxSeedingMinutes=600\r\n";
    let global = GlobalLimits::from_ini(ini);
    let serials = CategoryShare {
        ratio: LimitChoice::Own(3.0),
        action: Some(ShareAction::SuperSeed),
        ..CategoryShare::default()
    };
    let mut f = take(&resume(&[]), &folder_torrent(), global).unwrap();
    f.follow_category(&serials);
    let l = carried(&f).limits;
    assert_eq!(
        (l.ratio, l.seed_time_mins, l.action),
        (LimitChoice::Global, LimitChoice::Own(600), None)
    );
    let own = [
        ("qBt-ratioLimit", num(500)),
        ("qBt-shareLimitAction", text("Stop")),
    ];
    let mut f = take(&resume(&own), &folder_torrent(), global).unwrap();
    f.follow_category(&serials);
    let l = carried(&f).limits;
    assert_eq!((l.ratio, l.action), (LimitChoice::Own(0.5), Some(ShareAction::Stop)));
    // A category that follows the global settings changes nothing.
    let mut f = take(&resume(&[]), &folder_torrent(), global).unwrap();
    f.follow_category(&CategoryShare::default());
    let l = carried(&f).limits;
    assert_eq!((l.ratio, l.action), (LimitChoice::Own(1.5), Some(ShareAction::Stop)));
}

#[test]
fn automatic_management_is_an_empty_save_path() {
    assert!(!found(&[]).auto_tmm);
    assert!(found(&[("qBt-savePath", text(""))]).auto_tmm);
    assert_eq!(found(&[("qBt-savePath", text(""))]).request.opts.auto_tmm, Some(false));
    assert_eq!(found(&[]).request.opts.category.as_deref(), Some(""));
}

/// The owner's `categories.json` of issue #27, and what qBittorrent 5.x can write besides.
#[test]
fn categories_of_qbittorrent_come_over_with_their_options() {
    use crate::category::DownloadPath;
    use serde_json::json;
    let tmp = Path::new(if cfg!(windows) { "C:\\tmp" } else { "/tmp" });
    let c = category(
        "serials",
        &json!({"save_path": "F:/serials", "ratio_limit": 3, "share_limit_action": "EnableSuperSeeding",
                "seeding_time_limit": -2, "download_path": null}),
        None,
    );
    assert_eq!(c.rules.share.ratio, LimitChoice::Own(3.0));
    assert_eq!(c.rules.share.seed_time_mins, LimitChoice::Global);
    assert_eq!(c.rules.share.action, Some(ShareAction::SuperSeed));
    assert_eq!(c.rules.download_path, DownloadPath::Global);
    assert!(!c.removal_stopped && !c.download_path_lost);
    if cfg!(windows) {
        assert_eq!(c.folder.as_deref(), Some(Path::new("F:\\serials")));
    }
    let c = category(
        "films",
        &json!({"ratio_limit": -2, "share_limit_action": "RemoveWithContent",
                "share_limits_mode": "MatchAll", "inactive_seeding_time_limit": 30,
                "seeding_time_limit": -1, "download_path": false}),
        None,
    );
    assert_eq!(c.rules.share.ratio, LimitChoice::Global);
    assert_eq!(c.rules.share.action, Some(ShareAction::Stop), "never removes");
    assert!(c.removal_stopped);
    assert_eq!(c.rules.share.match_all, Some(true));
    assert_eq!(c.rules.share.inactive_mins, LimitChoice::Own(30));
    assert_eq!(c.rules.share.seed_time_mins, LimitChoice::Unlimited);
    assert_eq!(c.rules.download_path, DownloadPath::Off);
    // A download path relative to qBittorrent's: in ours, or lost without one.
    let c = category("x", &json!({"download_path": "temp"}), Some(tmp));
    assert_eq!(c.rules.download_path, DownloadPath::Folder(tmp.join("temp")));
    let c = category("x", &json!({"download_path": true}), Some(tmp));
    assert_eq!(c.rules.download_path, DownloadPath::Folder(tmp.join("x")));
    let c = category("x", &json!({"download_path": "temp"}), None);
    assert!(c.download_path_lost);
    assert_eq!(c.rules.download_path, DownloadPath::Global);
    let old = category("Old", &json!({"save_path": "Films"}), None);
    assert_eq!(old, QbCategory::default(), "relative folder: none");
}

#[test]
fn damage_is_said_and_never_panics() {
    let (r, t) = (resume(&[]), folder_torrent());
    for cut in 0..r.len() {
        let _ = take(&r[..cut], &t, GlobalLimits::default());
    }
    for cut in 0..t.len() {
        assert!(take(&r, &t[..cut], GlobalLimits::default()).is_err());
    }
    let r = resume(&[("save_path", text("Downloads"))]);
    let why = format!("{:#}", take(&r, &t, GlobalLimits::default()).unwrap_err());
    assert!(why.contains("portable"), "{why}");
}

#[test]
fn the_list_follows_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let hash = |c: char| c.to_string().repeat(40);
    for c in ['a', 'b', 'c'] {
        std::fs::write(dir.path().join(format!("{}.fastresume", hash(c))), b"").unwrap();
    }
    std::fs::write(dir.path().join("x.fastresume"), b"").unwrap();
    std::fs::write(dir.path().join("queue"), format!("{}\n{}\n", hash('c'), hash('b'))).unwrap();
    assert_eq!(list(dir.path()).unwrap(), [hash('c'), hash('b'), hash('a')]);
    let why = read(dir.path(), &hash('a'), GlobalLimits::default()).unwrap_err();
    assert!(format!("{why:#}").contains("magnet"), "{why:#}");
}

/// A torrent's folder renamed by hand (issue #14): the one folder beside it that holds all
/// its files with their sizes is offered; none when a size differs, a file is not there or
/// two folders would do.
#[test]
fn the_one_folder_beside_with_all_its_files_is_offered() {
    let tmp = tempfile::tempdir().unwrap();
    let content = tmp.path().join("Show");
    let files = vec![(content.join("a.mkv"), 3), (content.join("subs").join("a.srt"), 2)];
    let put = |dir: &str, a: &[u8], srt: Option<&[u8]>| {
        let d = tmp.path().join(dir);
        std::fs::create_dir_all(d.join("subs")).unwrap();
        std::fs::write(d.join("a.mkv"), a).unwrap();
        if let Some(srt) = srt {
            std::fs::write(d.join("subs").join("a.srt"), srt).unwrap();
        }
    };
    assert_eq!(beside(&content, &files), None, "nothing there");
    put("Show (other size)", b"abcd", Some(b"xy"));
    put("Show (a file short)", b"abc", None);
    std::fs::write(tmp.path().join("a.mkv"), b"abc").unwrap();
    assert_eq!(beside(&content, &files), None);
    put("Show - renamed", b"abc", Some(b"xy"));
    assert_eq!(beside(&content, &files), Some(tmp.path().join("Show - renamed")));
    put("Show copy", b"abc", Some(b"xy"));
    assert_eq!(beside(&content, &files), None, "two would do: no guess");
    assert_eq!(beside(&content, &[]), None, "nothing to look for");
}
