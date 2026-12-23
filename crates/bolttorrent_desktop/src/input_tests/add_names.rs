//! Issue #40: files and folders renamed in the add dialog's tree before the download starts, by
//! the pencil, the menu of a right click and F2, in both looks.

use std::path::{Path, PathBuf};

use futures::executor::block_on;
use gpui_kit::{Modifiers, MouseButton, TestAppContext, px};

use super::{Win, air_on, details::bounds, open, open_with};
use crate::{
    api::{Kind, Source, demo::Scenario},
    i18n::Lang,
    model::{Gate, StartOptions},
    prefs::Look,
};

/// A folder of the test's own, gone with it.
pub(super) struct Temp(pub(super) PathBuf);

impl Temp {
    pub(super) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("bolt-names-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// A .torrent called `name` with `files` ("Sample/a.mkv" and its size); one without a path is
    /// a torrent of a single file.
    pub(super) fn torrent(&self, name: &str, files: &[(&str, u64)]) -> Source {
        let text = |s: &str| [format!("{}:", s.len()).as_bytes(), s.as_bytes()].concat();
        let mut bytes = b"d4:infod".to_vec();
        match files {
            [("", size)] => bytes.extend(format!("6:lengthi{size}e").into_bytes()),
            _ => {
                bytes.extend(b"5:filesl");
                for (path, size) in files {
                    bytes.extend(format!("d6:lengthi{size}e4:pathl").into_bytes());
                    path.split('/').for_each(|part| bytes.extend(text(part)));
                    bytes.extend(b"ee");
                }
                bytes.extend(b"e");
            }
        }
        bytes.extend(b"4:name");
        bytes.extend(text(name));
        let all: u64 = files.iter().map(|f| f.1).sum();
        let piece = if all > 1 << 30 { 1u64 << 26 } else { 1 << 14 };
        let pieces = all.div_ceil(piece).max(1) as usize * 20;
        bytes.extend(format!("12:piece lengthi{piece}e6:pieces{pieces}:").into_bytes());
        bytes.extend(vec![5u8; pieces]);
        bytes.extend(b"ee");
        let path = self.0.join(format!("{name}.torrent"));
        std::fs::write(&path, bytes).unwrap();
        Source::File(path.display().to_string())
    }

    pub(super) fn film(&self) -> Source {
        self.torrent("Film.2026", &FILM)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const FILM: [(&str, u64); 3] = [("Sample/film-sample.mkv", 7), ("film.mkv", 900), ("film.nfo", 5)];

impl Win {
    /// The add dialog with the files of `source` in it.
    pub(super) fn add_dialog(&mut self, kind: Kind, source: Source, line: &'static str) {
        // Room for the whole list over the buttons; a box tells of a click elsewhere only in the
        // window in front.
        self.cx.simulate_resize(gpui_kit::size(px(1200.), px(1100.)));
        self.cx.update(|window, _| window.activate_window());
        self.update_model(|m, cx| {
            m.open_gate(Some(Gate { kind, source: Some(source) }), cx);
        });
        self.tick_until("the files are listed", |w| w.drawn(line));
    }

    pub(super) fn here(&mut self, selector: &str) -> bool {
        bounds(self, selector.to_owned()).is_some()
    }

    pub(super) fn click_on(&mut self, selector: &str) {
        let at = bounds(self, selector.to_owned())
            .unwrap_or_else(|| panic!("nothing drawn as {selector}"))
            .center();
        self.cx.simulate_click(at, Modifiers::none());
        self.frames(2);
    }

    pub(super) fn right_click_on(&mut self, selector: &str) {
        let at = bounds(self, selector.to_owned()).expect("the line is drawn").center();
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        self.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        self.frames(2);
    }

    /// The name in the box of the line being renamed: the caret must be in it.
    pub(super) fn typed_name(&mut self) -> String {
        assert!(self.drawn("g-name-box"), "a name is being changed");
        let b = self.box_in_focus().expect("the caret is in the name's box");
        b.value(&mut self.cx)
    }

    /// Adds what the dialog shows and gives the paths of its files in the list.
    pub(super) fn added(&mut self, name: &str) -> Vec<String> {
        self.click_at("g-start");
        self.wait(|m| m.gate.is_none());
        self.files_of(name)
    }

    pub(super) fn files_of(&mut self, name: &str) -> Vec<String> {
        let hash = self.read(|m| {
            let all = &m.snap.as_ref().unwrap().torrents;
            all.iter().find(|t| t.original_name == name).map(|t| t.info_hash.clone())
        });
        let files = block_on(self.read(|m| m.backend()).files(&hash.expect("it was added")));
        files.unwrap().iter().map(|f| f.path.join("/")).collect()
    }
}

/// By the pencil, F2 and the menu, with Enter; the ending of a file is not selected at first, so
/// typing leaves it. The download has these names.
#[gpui_kit::test]
fn files_and_folders_are_renamed_before_the_start(cx: &mut TestAppContext) {
    let dir = Temp::new("rename");
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
        w.click_on("g-ren-1");
        assert_eq!(w.typed_name(), "film.mkv", "{look:?}");
        w.type_text("Фильм");
        assert_eq!(w.typed_name(), "Фильм.mkv", "{look:?}: the ending stays");
        w.keys("enter");
        w.frames(2);
        assert!(!w.drawn("g-name-box") && w.here("g-back-1"), "{look:?}");
        assert!(w.read(|m| m.gate.is_some()), "{look:?}: Enter takes the name, not the torrent");

        // The keys go on from the line: F2 again, and Esc leaves the name as it was.
        w.keys("f2");
        w.frames(2);
        assert_eq!(w.typed_name(), "Фильм.mkv", "{look:?}");
        w.type_text("nothing");
        w.keys("escape");
        w.frames(2);
        assert!(!w.drawn("g-name-box") && w.read(|m| m.gate.is_some()), "{look:?}");
        assert!(w.read(|m| m.rename_wanted.is_none()), "{look:?}: not the torrent in the list");

        // A folder's whole name is selected.
        w.right_click_on("g-dir-Sample");
        assert!(w.drawn("g-menu-rename") && !w.drawn("g-menu-back"), "{look:?}");
        w.click_at("g-menu-rename");
        w.frames(2);
        assert_eq!(w.typed_name(), "Sample", "{look:?}");
        w.type_text("Extra.bits");
        w.keys("enter");
        w.frames(2);
        assert!(w.here("g-dir-Extra.bits") && !w.here("g-dir-Sample"), "{look:?}");
        assert!(w.here("g-back-Extra.bits") && !w.here("g-back-0"), "{look:?}");
        assert_eq!(
            w.added("Film.2026"),
            ["Extra.bits/film-sample.mkv", "Фильм.mkv", "film.nfo"],
            "{look:?}"
        );
    }
}

/// Changed names go back to the torrent's own, by the arrow after the name and by the menu; one
/// that another file has taken meanwhile says so.
#[gpui_kit::test]
fn a_changed_name_is_put_back(cx: &mut TestAppContext) {
    let dir = Temp::new("back");
    let mut w = open(cx, Look::Tablo);
    w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
    let rename = |w: &mut Win, pencil: &str, name: &str| {
        w.click_on(pencil);
        w.keys("ctrl-a");
        w.type_text(name);
        w.keys("enter");
        w.frames(2);
        assert!(!w.drawn("g-name-box"), "{name} is taken");
    };
    rename(&mut w, "g-ren-1", "a.mkv");
    rename(&mut w, "g-ren-Sample", "Extras");
    w.right_click_on("g-dir-Extras");
    assert!(w.drawn("g-menu-back"));
    // Esc closes the menu, not the dialog.
    w.keys("escape");
    w.frames(2);
    assert!(!w.drawn("g-menu-back") && w.read(|m| m.gate.is_some()));
    w.right_click_on("g-dir-Extras");
    w.click_at("g-menu-back");
    w.frames(2);
    assert!(w.here("g-dir-Sample") && !w.here("g-back-Sample"));
    // Its own name has gone to another file: said, and the box waits for a better one.
    rename(&mut w, "g-ren-2", "film.mkv");
    w.click_on("g-back-1");
    assert!(w.drawn("g-name-err"));
    assert_eq!(w.typed_name(), "film.mkv");
    w.keys("escape");
    w.frames(2);
    w.click_on("g-back-2");
    w.click_on("g-back-1");
    assert!(!w.here("g-back-1") && !w.here("g-back-2") && !w.drawn("g-name-box"));
    assert_eq!(w.added("Film.2026"), FILM.map(|f| f.0));
}

/// Two files of one name, a name no drive takes: said under the box in the window's language, and
/// «Скачать» waits. A name typed and not yet taken goes with the start.
#[gpui_kit::test]
fn a_name_that_cannot_be_holds_the_start_back(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    let dir = Temp::new("clash");
    for lang in [Lang::En, Lang::Ru] {
        crate::i18n::set_lang(lang);
        let mut w = open(cx, Look::Tablo);
        w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
        w.click_on("g-ren-1");
        // Reserved by Windows; a name like any other on a Mac.
        let reserved = if cfg!(windows) { "CON.mkv" } else { "a:b" };
        for bad in ["FILM.nfo", "sample", "a/b", reserved, "film.", ""] {
            w.keys("ctrl-a backspace");
            w.type_text(bad);
            w.keys("enter");
            w.frames(1);
            assert!(w.drawn("g-name-err"), "{bad:?}");
            w.click_at("g-start");
            w.frames(1);
            assert!(w.drawn("g-name-err") && w.read(|m| m.gate.is_some()), "{bad:?}");
            // The caret has left the box: a click brings it back to put the name right.
            w.click_on("g-name-box");
        }
        w.keys("ctrl-a");
        w.type_text("good.mkv");
        w.frames(1);
        assert!(!w.drawn("g-name-err"));
        assert_eq!(w.added("Film.2026"), ["Sample/film-sample.mkv", "good.mkv", "film.nfo"]);
    }
    crate::i18n::set_lang(Lang::En);
}

/// A click elsewhere takes the name typed, or says why it cannot be; Esc then drops that name
/// first and closes the dialog after.
#[gpui_kit::test]
fn a_click_elsewhere_takes_the_name_or_says_why_not(cx: &mut TestAppContext) {
    let dir = Temp::new("esc");
    let mut w = open(cx, Look::Classic);
    w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
    w.click_on("g-ren-1");
    w.type_text("b");
    // Another line's pencil: its box opens at once.
    w.click_on("g-ren-0");
    assert_eq!(w.typed_name(), "film-sample.mkv");
    assert!(w.here("g-back-1"));
    // F2 in the box is no wish for another one: what was typed stays in it.
    w.type_text("typed");
    w.keys("f2");
    assert_eq!(w.typed_name(), "typed.mkv");
    w.keys("escape");
    // A folder's name taken by a click on a line in it.
    w.click_on("g-ren-Sample");
    w.type_text("Extras");
    w.click_on("g-ren-0");
    assert_eq!(w.typed_name(), "film-sample.mkv");
    assert!(w.here("g-dir-Extras"));
    w.keys("escape");
    w.frames(2);
    w.click_on("g-back-Extras");
    w.click_on("g-back-1");
    w.click_on("g-ren-1");
    w.keys("ctrl-a");
    w.type_text("film.nfo");
    w.click_on("g-file-0");
    assert!(w.drawn("g-name-err"), "a click elsewhere takes the name, or says why not");
    w.keys("escape");
    w.frames(2);
    assert!(!w.drawn("g-name-box") && w.read(|m| m.gate.is_some()));
    assert!(!w.here("g-back-1"));
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.gate.is_none()));
}

/// What is found goes by the names in the tree; what is ticked stays ticked through a rename.
#[gpui_kit::test]
fn the_finder_and_the_ticks_go_with_the_new_names(cx: &mut TestAppContext) {
    let dir = Temp::new("mask");
    let mut w = open(cx, Look::Tablo);
    let stills: Vec<String> = (0..7).map(|i| format!("Stills/{i}.jpg")).collect();
    let files: Vec<(&str, u64)> =
        FILM.into_iter().chain(stills.iter().map(|s| (s.as_str(), 1))).collect();
    w.add_dialog(Kind::Intake, dir.torrent("Film.2026", &files), "g-file-1");
    w.click_on("g-ren-2");
    w.keys("ctrl-a");
    w.type_text("notes.txt");
    w.keys("enter");
    w.keys("ctrl-f");
    w.frames(2);
    w.type_text("*.txt, film-");
    assert!(w.here("g-file-0") && w.here("g-file-2") && !w.here("g-file-1") && !w.here("g-file-3"));
    w.keys("enter");
    // Esc closes the box: every file is in sight again, and the dialog stays.
    w.keys("escape");
    w.frames(2);
    assert!(w.here("g-file-1") && w.read(|m| m.gate.is_some()));
    w.click_on("g-ren-Sample");
    w.type_text("S");
    w.keys("enter");
    w.click_on("g-ren-0");
    w.type_text("s");
    w.keys("enter");
    let added = w.added("Film.2026");
    assert_eq!(added[..3], ["S/s.mkv", "film.mkv", "notes.txt"]);
    let hash = w.read(|m| m.selected.get(Kind::Intake).clone()).expect("the added one");
    let files = block_on(w.read(|m| m.backend()).files(&hash)).unwrap();
    let taken: Vec<u32> = files.iter().filter(|f| f.included).map(|f| f.index).collect();
    assert_eq!(taken, [0, 2]);
}

/// One file, and one folder that holds everything: each has its line, whatever the layout. A
/// folder closed by hand stays closed when it, or one before it, gets another name.
#[gpui_kit::test]
fn one_file_and_one_folder_can_be_renamed_with_every_layout(cx: &mut TestAppContext) {
    let dir = Temp::new("one");
    let mut w = open(cx, Look::Tablo);
    let one = dir.torrent("disk.tar.gz", &[("", 40)]);
    // One file has no list: the pencil beside the title gives its name a line.
    w.add_dialog(Kind::Intake, one, "g-ren-0");
    assert!(!w.here("g-file-0"));
    w.click_on("g-ren-0");
    w.type_text("backup");
    assert_eq!(w.typed_name(), "backup.tar.gz");
    w.keys("enter");
    assert_eq!(w.added("disk.tar.gz"), ["backup.tar.gz"]);

    let files = [("All/A/1.bin", 1), ("All/B/2.bin", 2), ("All/B/3.bin", 3)];
    w.add_dialog(Kind::Intake, dir.torrent("Lone", &files), "g-dir-All");
    assert!(w.here("g-file-1"));
    let twisty = bounds(&mut w, "g-dir-All/B".into()).unwrap();
    let at = gpui_kit::point(twisty.left() + px(44.), twisty.center().y);
    w.cx.simulate_click(at, Modifiers::none());
    w.frames(2);
    assert!(w.here("g-file-0") && !w.here("g-file-1"), "B is closed");
    for (pencil, name) in [("g-ren-All/A", "Z"), ("g-ren-All", "Whole"), ("g-ren-Whole/B", "C")] {
        w.click_on(pencil);
        w.type_text(name);
        w.keys("enter");
        w.frames(2);
        assert!(w.here("g-file-0") && !w.here("g-file-1"), "after {name}");
    }
    // A refused name goes with the folder that is closed over it: nothing unseen holds the start.
    w.click_on("g-ren-0");
    w.keys("ctrl-a");
    w.type_text("a:b");
    w.keys("enter");
    assert!(w.drawn("g-name-err"));
    let twisty = bounds(&mut w, "g-dir-Whole/Z".into()).unwrap();
    let at = gpui_kit::point(twisty.left() + px(44.), twisty.center().y);
    w.cx.simulate_click(at, Modifiers::none());
    w.frames(2);
    assert!(!w.here("g-file-0") && !w.drawn("g-name-err"));
    assert_eq!(w.added("Lone"), ["Whole/Z/1.bin", "Whole/C/2.bin", "Whole/C/3.bin"]);
}

/// Several torrents in one list: each keeps the names given to it.
#[gpui_kit::test]
fn each_torrent_of_a_list_keeps_its_own_names(cx: &mut TestAppContext) {
    let dir = Temp::new("queue");
    let mut w = open(cx, Look::Tablo);
    w.cx.simulate_resize(gpui_kit::size(px(1200.), px(1100.)));
    w.cx.update(|window, _| window.activate_window());
    let two = ["First", "Second"].map(|n| dir.torrent(n, &[("a.bin", 1), ("b.bin", 2)]));
    w.update_model(|m, cx| m.receive_as(Kind::Intake, two.to_vec(), cx));
    w.tick_until("both are read", |w| w.here("g-one-open-0") && w.here("g-one-open-1"));
    for (i, name) in ["one", "two"].into_iter().enumerate() {
        w.click_on(&format!("g-one-open-{i}"));
        assert!(!w.here("g-back-0"), "it begins with its own names");
        w.click_on("g-ren-0");
        w.type_text(name);
        // The way back takes the name with it.
        w.click_on("g-back");
        assert!(!w.here("g-file-0") && w.here("g-one-0"));
    }
    w.click_at("g-start");
    w.wait(|m| m.gate.is_none());
    assert_eq!(w.files_of("First"), ["one.bin", "b.bin"]);
    assert_eq!(w.files_of("Second"), ["two.bin", "b.bin"]);
}

/// Air seeds the person's own files as they are called: nothing there offers another name, and
/// coming back to a download finds the names given before.
#[gpui_kit::test]
fn air_offers_no_rename(cx: &mut TestAppContext) {
    let dir = Temp::new("air");
    let mut w = open_with(cx, Look::Tablo, Scenario::Normal, air_on(), StartOptions::default());
    w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
    w.click_on("g-ren-1");
    w.type_text("mine");
    w.keys("enter");
    w.click_on("gc-air");
    w.tick_until("the files for Air", |w| w.drawn("g-file-1") && !w.drawn("g-folder"));
    assert!(!w.here("g-ren-1") && !w.here("g-back-1") && !w.here("g-there-1"));
    w.right_click_on("g-file-1");
    assert!(!w.drawn("g-menu-rename"));
    w.click_on("gc-intake");
    w.tick_until("the download again", |w| w.drawn("g-folder") && w.drawn("g-file-1"));
    assert!(w.here("g-back-1"));
    assert_eq!(w.added("Film.2026"), ["Sample/film-sample.mkv", "mine.mkv", "film.nfo"]);
}

/// A file of the same name in the folder is told before the start, in its line and under the
/// folder, and no more once the name is another one.
#[gpui_kit::test]
fn files_that_are_there_already_are_told(cx: &mut TestAppContext) {
    let dir = Temp::new("there");
    let picked = dir.0.join("dl");
    let put = |path: &str, size: usize| {
        let path = picked.join("Film.2026").join(path);
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(""))).unwrap();
        std::fs::write(path, vec![0u8; size]).unwrap();
    };
    put("film.mkv", 900);
    put("film.nfo", 6);
    let mut w = open(cx, Look::Tablo);
    w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
    assert!(!w.drawn("g-there"));
    w.click_at("g-folder");
    w.click_at("fm-pick");
    let to = picked.clone();
    w.cx.simulate_path_prompt_response(move |_| Some(vec![to]));
    w.tick_until("two are there", |w| w.here("g-there-1") && w.here("g-there-2"));
    assert!(w.drawn("g-there") && !w.here("g-there-0"));
    // Not ticked, it is not downloaded: nothing to tell.
    w.click_on("g-file-2");
    assert!(!w.here("g-there-2"));
    w.click_on("g-ren-1");
    w.type_text("other");
    w.keys("enter");
    w.tick_until("the other name is free", |w| !w.here("g-there-1"));
    assert!(!w.drawn("g-there"));
    // A name of a file the person has: it is the one to be checked.
    put("Mine/my-sample.mkv", 7);
    w.click_on("g-ren-Sample");
    w.type_text("Mine");
    w.keys("enter");
    w.click_on("g-ren-0");
    w.type_text("my-sample");
    w.keys("enter");
    w.tick_until("the sample is found", |w| w.here("g-there-0"));
}

/// Thousands of files: only the lines in sight are drawn while one of them is renamed, and its box
/// keeps what was typed when the list is scrolled away from it.
#[gpui_kit::test]
fn a_long_list_is_renamed_in_place(cx: &mut TestAppContext) {
    let dir = Temp::new("long");
    let names: Vec<String> = (0..6_000).map(|i| format!("Disc {}/{i:05}.flac", i / 1_000)).collect();
    let files: Vec<(&str, u64)> = names.iter().map(|n| (n.as_str(), 1)).collect();
    let mut w = open(cx, Look::Tablo);
    w.add_dialog(Kind::Intake, dir.torrent("Box set", &files), "g-dir-root");
    // Six folders, closed: thousands of lines are nobody's first look.
    assert!(w.here("g-dir-Disc 5") && !w.here("g-file-0"));
    let twisty = bounds(&mut w, "g-dir-Disc 0".into()).unwrap();
    let at = gpui_kit::point(twisty.left() + px(26.), twisty.center().y);
    w.cx.simulate_click(at, Modifiers::none());
    w.frames(3);
    w.click_on("g-ren-2");
    w.type_text("intro");
    let list = bounds(&mut w, "g-file-2".into()).unwrap().center();
    w.cx.simulate_event(gpui_kit::ScrollEvent {
        position: list,
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-9_000.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui_kit::TouchPhase::Moved,
        source: gpui_kit::ScrollSource::Pointer,
    });
    w.frames(3);
    assert_eq!(w.typed_name(), "intro.flac");
    w.keys("enter");
    w.frames(3);
    // Sorted by its new name it lies at the end of its folder; the folder is renamed whole.
    let drawn = (0..6_000).filter(|i| w.cx.debug_bounds(format!("g-file-{i}").leak()).is_some()).count();
    assert!(drawn < 1_100, "{drawn} lines drawn");
    let paths = w.added("Box set");
    assert_eq!((paths[2].as_str(), paths[3].as_str()), ("Disc 0/intro.flac", "Disc 0/00003.flac"));
}
