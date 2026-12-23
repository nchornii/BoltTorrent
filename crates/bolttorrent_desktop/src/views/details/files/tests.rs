use super::*;
use super::lines::file_line_hot;
use super::tree::matching;

#[test]
fn the_filter_wants_every_word_somewhere_in_the_path() {
    let row = |i: u32, path: &[&str]| FileRow {
        index: i,
        path: path.iter().map(|s| s.to_string()).collect(),
        length: 1,
        have_bytes: 0,
        included: true,
        priority: Priority::Normal,
        folder: None,
        check: None,
        deleted: false,
        found: None,
    };
    let rows = [
        row(0, &["Season 1", "E01.mkv"]),
        row(1, &["Season 1", "E01.srt"]),
        row(2, &["Season 2", "E01.MKV"]),
    ];
    assert_eq!(matching(&rows, ""), vec![0, 1, 2]);
    assert_eq!(matching(&rows, "mkv"), vec![0, 2]);
    assert_eq!(matching(&rows, "mkv season 2"), vec![2]);
    assert_eq!(matching(&rows, "SRT"), vec![1]);
    assert!(matching(&rows, "flac").is_empty());
}

#[test]
fn folders_add_up_what_is_ticked_in_them() {
    let row = |i: u32, path: &[&str]| FileRow {
        index: i,
        path: path.iter().map(|s| s.to_string()).collect(),
        length: 10,
        have_bytes: u64::from(i),
        included: true,
        priority: Priority::Normal,
        folder: None,
        check: None,
        deleted: false,
        found: None,
    };
    let rows = [
        row(1, &["Show", "a.mkv"]),
        row(2, &["Show", "Extras", "b.txt"]),
        row(3, &["Show", "Extras", "Deep", "c.txt"]),
    ];
    let t = FileTree::new(&rows);
    assert!(t.media);
    // The third file has high priority.
    let one = |i: u32| {
        let f = rows.iter().find(|f| f.index == i)?;
        Some((f.length, f.have_bytes, i == 3, None))
    };
    let mut sums = HashMap::new();
    FileTree::add_up(&t.top, &one, &BTreeSet::from([1, 3]), &mut sums);
    let sum = |files, on, size, have, high, left| Ticked {
        files,
        on,
        size,
        have,
        high,
        left,
        ..Ticked::default()
    };
    assert_eq!(sums[&t.top.id], sum(3, 2, 20, 4, 1, 16));
    let extras = &t.top.dirs[0];
    assert_eq!(sums[&extras.id], sum(2, 1, 10, 3, 1, 7));
    // What orders a folder among its neighbours: what its line shows.
    let f = sums[&extras.id].facts();
    assert_eq!((f.size, f.done, f.priority, f.left), (10, Some(0.3), 2, 7));
    let none = Ticked {
        files: 2,
        ..Ticked::default()
    };
    assert_eq!((none.facts().priority, none.facts().done), (0, None));
    assert_eq!(extras.path(), Some(vec!["Show".into(), "Extras".into()]));
    assert_eq!(extras.dirs[0].path().unwrap().last().unwrap(), "Deep");
}

/// Issue #9: till the check has told of every ticked file of a folder, its line says where
/// the check is with them, not a share that would be a guess, and nothing of what is left.
#[test]
fn a_folder_in_a_check_says_where_the_check_is() {
    let row = |i: u32, path: &[&str]| FileRow {
        index: i,
        path: path.iter().map(|s| s.to_string()).collect(),
        length: 10,
        have_bytes: 10,
        included: true,
        priority: Priority::Normal,
        folder: None,
        check: None,
        deleted: false,
        found: None,
    };
    let rows = [
        row(1, &["Show", "a.mkv"]),
        row(2, &["Show", "Extras", "b.txt"]),
        row(3, &["Show", "Extras", "c.txt"]),
    ];
    let t = FileTree::new(&rows);
    let extras = t.top.dirs[0].id.clone();
    let sums_with = |checks: [Option<FileCheck>; 3], sel: &[u32]| {
        let of = |i: u32| Some((10, 10, false, checks[i as usize - 1]));
        let mut sums = HashMap::new();
        FileTree::add_up(&t.top, &of, &sel.iter().copied().collect(), &mut sums);
        sums
    };
    let read = Some(FileCheck::Checked { unreadable: false });
    let reading = Some(FileCheck::Reading { checked: Some(4) });
    let waiting = Some(FileCheck::Waiting);
    // The check reads a file of Extras: the top says so too; Extras' other file waits.
    let s = sums_with([read, reading, waiting], &[1, 2, 3]);
    assert_eq!(s[&t.top.id].progress(true), Progress::Checking(None));
    assert_eq!(s[&extras].progress(true), Progress::Checking(None));
    assert!(s[&extras].unknown_yet());
    // Past Show's own file, not yet in Extras: it waits.
    let s = sums_with([read, waiting, waiting], &[1, 2, 3]);
    assert_eq!(s[&extras].progress(true), Progress::Waiting);
    // Done with Extras: what it found, as any time; an unticked file is not waited for.
    let s = sums_with([read, read, waiting], &[1, 2]);
    assert_eq!(s[&extras].progress(true), Progress::Done);
    assert!(!s[&extras].unknown_yet());
    assert_eq!(s[&extras].progress(false), Progress::Skipped);
    // No check: the share.
    let s = sums_with([None, None, None], &[1, 2, 3]);
    assert_eq!(s[&t.top.id].progress(true), Progress::Done);
}

/// Round 13, «Файлы» in one line: a bar only where something is left to download.
#[test]
fn a_line_ends_with_a_bar_only_while_something_is_left() {
    assert_eq!(progress_of(Some(0.07), true), Progress::Part(0.07));
    assert_eq!(progress_of(Some(0.), true), Progress::Part(0.));
    assert_eq!(progress_of(Some(1.), true), Progress::Done);
    assert_eq!(progress_of(Some(0.5), false), Progress::Skipped);
    assert_eq!(progress_of(None, true), Progress::Unknown);
    // The line's controls stay while its priority's choices are open or leaving.
    assert!(file_line_hot(true, None, None, 3));
    assert!(!file_line_hot(false, None, None, 3));
    assert!(file_line_hot(false, Some(Popup::Priority(3)), None, 3));
    assert!(file_line_hot(false, None, Some(Popup::Priority(3)), 3));
    assert!(!file_line_hot(false, Some(Popup::Priority(4)), None, 3));
}

/// Issue #9: while the files are checked, a line says where the check is with its file.
#[test]
fn a_line_in_a_check_says_where_the_check_is_with_its_file() {
    let row = |have, check| FileRow {
        index: 0,
        path: vec!["a.flac".to_owned()],
        length: 200,
        have_bytes: have,
        included: true,
        priority: Priority::Normal,
        folder: None,
        check,
        deleted: false,
        found: None,
    };
    let of = |have, check, on| file_progress(Some(&row(have, check)), on);
    assert_eq!(of(50, None, true), Progress::Part(0.25), "no check: as always");
    assert_eq!(of(0, Some(FileCheck::Waiting), true), Progress::Waiting);
    let gone = FileRow { included: false, deleted: true, ..row(0, None) };
    assert_eq!(file_progress(Some(&gone), false), Progress::Deleted);
    assert_eq!(file_progress(Some(&gone), true), Progress::Part(0.), "ticked again");
    let reading = FileCheck::Reading { checked: Some(150) };
    assert_eq!(of(100, Some(reading), true), Progress::Checking(Some(0.75)));
    let quick = FileCheck::Reading { checked: None };
    assert_eq!(of(200, Some(quick), true), Progress::Checking(None));
    let read = FileCheck::Checked { unreadable: false };
    assert_eq!(of(200, Some(read), true), Progress::Done);
    assert_eq!(of(186, Some(read), true), Progress::Part(0.93));
    let bad = FileCheck::Checked { unreadable: true };
    assert_eq!(of(0, Some(bad), true), Progress::Unreadable);
    assert_eq!(of(0, Some(FileCheck::Waiting), false), Progress::Skipped);
    // What is left is not said before the check has read the file.
    assert!(unknown_yet(Some(FileCheck::Waiting)) && unknown_yet(Some(reading)));
    assert!(!unknown_yet(Some(read)) && !unknown_yet(None));
}

/// Issue #8: another order is taken at once; new progress moves the lines at most every five
/// seconds, and not while they are pointed at, chosen from or renamed.
#[test]
fn the_lines_move_only_when_nobody_is_reading_them() {
    let t0 = Instant::now();
    let size = FileOrder::default().pick(FileKey::Size);
    let left = FileOrder::default().pick(FileKey::Left);
    assert!(resort_due(None, FileOrder::default(), false, true, t0), "a new tree");
    let was = Some((size, t0));
    assert!(resort_due(was, left, false, true, t0), "another order: at once, held or not");
    assert!(!resort_due(was, size, false, false, t0 + RESORT * 3), "nothing changed");
    assert!(!resort_due(was, size, true, false, t0 + RESORT / 2), "too soon");
    assert!(resort_due(was, size, true, false, t0 + RESORT), "five seconds on");
    assert!(!resort_due(was, size, true, true, t0 + RESORT * 3), "pointed at");
}

#[test]
fn media_is_known_by_its_extension() {
    assert!(bolttorrent_services::is_media("01 — part 1.MKV"));
    assert!(bolttorrent_services::is_media("song.flac"));
    assert!(!bolttorrent_services::is_media("readme.txt"));
    assert!(!bolttorrent_services::is_media("mkv"));
}
