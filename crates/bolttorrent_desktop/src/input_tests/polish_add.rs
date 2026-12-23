//! The polish of 22 December, theme «add»: every way a torrent gets into the app.

use gpui_kit::TestAppContext;

use super::{Win, add_names::Temp, open, open_with};
use crate::{
    api::{Kind, Source, demo::Scenario},
    model::{AppModel, StartOptions, ToastTone},
    prefs::{Look, Prefs},
};

impl Win {
    /// The names of the torrents in the list, as their files have them.
    fn in_list(&mut self) -> Vec<String> {
        self.read(|m| {
            let all = &m.snap.as_ref().expect("a snapshot").torrents;
            all.iter().map(|t| t.original_name.clone()).collect()
        })
    }

    fn kind_of(&mut self, name: &str) -> Option<Kind> {
        self.read(|m| {
            let all = &m.snap.as_ref().expect("a snapshot").torrents;
            all.iter().find(|t| t.original_name == name).map(|t| t.kind)
        })
    }

    fn has(&mut self, name: &str) -> bool {
        self.in_list().iter().any(|n| n == name)
    }
}

/// Opened and Enter: that is the whole way, also after a tick was changed with the mouse. A box
/// keeps its Enter, and who walks with Tab presses what the walk stands on.
#[gpui_kit::test]
fn enter_downloads(cx: &mut TestAppContext) {
    let dir = Temp::new("enter");
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
        w.keys("enter");
        w.wait(|m| m.gate.is_none());
        assert!(w.has("Film.2026"), "{look:?}");

        let mut w = open(cx, look);
        w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
        // The name's box: its Enter is not the dialog's.
        w.click_on("g-ren-1");
        w.keys("enter");
        assert!(w.read(|m| m.gate.is_some()), "{look:?}");
        // The tick has the focus after the click, and Enter does not press it again.
        w.click_on("g-file-2");
        w.keys("enter");
        w.wait(|m| m.gate.is_none());
        let hash = w.read(|m| m.selected.get(Kind::Intake).clone()).expect("the added one");
        let files = futures::executor::block_on(w.read(|m| m.backend()).files(&hash)).unwrap();
        let taken: Vec<u32> = files.iter().filter(|f| f.included).map(|f| f.index).collect();
        assert_eq!(taken, [0, 1], "{look:?}");

        // With Tab: Enter is for the control the walk stands on.
        let mut w = open(cx, look);
        w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
        w.keys("tab enter");
        w.frames(2);
        assert!(w.read(|m| m.gate.is_some()) && !w.has("Film.2026"), "{look:?}");
    }
}

/// A key still held since it opened the dialog starts nothing.
#[gpui_kit::test]
fn a_held_enter_starts_nothing(cx: &mut TestAppContext) {
    let dir = Temp::new("held");
    let mut w = open(cx, Look::Tablo);
    w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
    let keystroke = gpui_kit::Keystroke::parse("enter").unwrap();
    w.cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke,
        is_held: true,
        prefer_character_input: false,
    });
    w.frames(3);
    assert!(w.read(|m| m.gate.is_some()));
}

/// A link nobody answers.
fn dead_link() -> Source {
    Source::Magnet(format!("magnet:?xt=urn:btih:{}&dn=nobody", "1".repeat(40)))
}

/// After a link nobody answers there is a way on: it goes back into its box to be put right. A
/// file that is no torrent is changed for another.
#[gpui_kit::test]
fn a_dead_link_is_corrected(cx: &mut TestAppContext) {
    let dir = Temp::new("dead");
    let mut w = open(cx, Look::Tablo);
    w.add_dialog(Kind::Intake, dead_link(), "g-error");
    // The folder and the options stay where they are.
    assert!(w.drawn("g-folder") && w.drawn("g-more"));
    w.click_at("g-edit-link");
    w.frames(2);
    let link = w.box_in_focus().expect("the caret is in the link's box");
    assert_eq!(link.value(&mut w.cx), dead_link().key());
    w.keys("ctrl-a");
    w.type_text(&dead_link().key().replace("nobody", "Good"));
    w.keys("enter");
    w.tick_until("the files are found", |w| w.drawn("g-file-0"));
    w.keys("enter");
    w.wait(|m| m.gate.is_none());

    let broken = dir.0.join("page.torrent");
    std::fs::write(&broken, "<html>404</html>").unwrap();
    w.add_dialog(Kind::Intake, Source::File(broken.display().to_string()), "g-error");
    assert!(w.drawn("g-other-file") && !w.drawn("g-edit-link"));
}

/// How much is missing follows the ticks, and holds nothing back: room can be made later. A drive
/// that is away or a folder nothing can be written to does hold the start.
#[gpui_kit::test]
fn the_folder_says_whether_the_ticked_files_fit(cx: &mut TestAppContext) {
    const GB: u64 = 1 << 30;
    let dir = Temp::new("room");
    let source = dir.torrent("Big", &[("one.mkv", 30 * GB), ("two.mkv", 20 * GB)]);
    let mut w = open(cx, Look::Tablo);
    let start_in = |w: &mut Win, folder: &str| {
        let folder = folder.to_owned();
        w.update_model(|m, cx| {
            m.open_gate(None, cx);
            m.gate_folder = Some(folder);
        });
        w.frames(2);
        w.add_dialog(Kind::Intake, source.clone(), "g-file-0");
    };
    // The demo's C: has 38 GB free.
    start_in(&mut w, "C:\\Users\\you\\Films");
    assert!(w.drawn("g-short"), "50 GB do not fit");
    w.click_at("g-space");
    assert!(w.read(|m| m.space_open && m.space_disk.as_deref() == Some("C:") && m.gate.is_some()));
    w.update_model(|m, cx| m.close_space(cx));
    w.frames(2);
    w.click_on("g-file-1");
    assert!(!w.drawn("g-short"), "30 GB do");
    w.click_on("g-file-1");
    assert!(w.drawn("g-short"));

    for refuses in ["X:\\Films", "C:\\Program Files\\Films"] {
        start_in(&mut w, refuses);
        w.click_at("g-start");
        w.keys("enter");
        w.frames(3);
        assert!(w.read(|m| m.gate.is_some()), "{refuses}: nothing starts there");
    }
    start_in(&mut w, "C:\\Users\\you\\Films");
    w.click_at("g-start");
    w.wait(|m| m.gate.is_none());
    assert!(w.has("Big"));
}

/// «Недавние папки»: a folder chosen by hand comes first in the menu of the card, once; the
/// category's own files the torrent there too; the list can be cleared and brought back, and goes
/// with «Запоминать папку».
#[gpui_kit::test]
fn the_last_folders_are_offered(cx: &mut TestAppContext) {
    let dir = Temp::new("recent");
    let mut w = open(cx, Look::Tablo);
    let recent = |w: &mut Win| w.read(|m| m.prefs.recent_folders.clone());
    let place = |w: &mut Win, name: &str| {
        w.read(|m| {
            let all = &m.snap.as_ref().unwrap().torrents;
            let t = all.iter().find(|t| t.original_name == name).expect("it was added");
            (t.folder.clone(), t.category.clone())
        })
    };
    // The demo's own: two on E:, one on D:, and one on a stick that is not plugged in.
    let before = recent(&mut w);
    assert_eq!(before.len(), 4);
    w.add_dialog(Kind::Intake, dir.torrent("One", &[("a.bin", 5)]), "g-ren-0");
    w.click_at("g-folder");
    for folder in &before {
        assert!(w.here(&format!("fm-{folder}")), "{folder}");
    }
    // The stick's line takes no press.
    w.click_on(&format!("fm-{}", before[3]));
    assert!(w.drawn("g-folders"));
    // Esc closes the menu and leaves the dialog.
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.gate.is_some()));
    w.click_at("g-folder");
    w.click_on(&format!("fm-{}", before[1]));
    w.click_at("g-start");
    w.wait(|m| m.gate.is_none());
    assert!(place(&mut w, "One").0.starts_with(&before[1]));
    let now = recent(&mut w);
    assert_eq!(now.len(), 4, "once each: {now:?}");
    assert_eq!((&now[0], &now[1]), (&before[1], &before[0]));

    // With the keys, and a category's folder: it is filed there.
    w.add_dialog(Kind::Intake, dir.torrent("Two", &[("b.bin", 5)]), "g-ren-0");
    w.click_at("g-folder");
    w.click_on("fm-D:\\Downloads\\Linux");
    w.click_at("g-start");
    w.wait(|m| m.gate.is_none());
    let (folder, category) = place(&mut w, "Two");
    assert!(folder.starts_with("D:\\Downloads\\Linux"), "{folder}");
    assert_eq!(category.as_deref(), Some("Linux"));
    assert_eq!(recent(&mut w), now, "a category's is no folder chosen by hand");

    w.add_dialog(Kind::Intake, dir.torrent("Three", &[("c.bin", 5)]), "g-ren-0");
    w.click_at("g-folder");
    w.click_at("fm-clear");
    assert!(recent(&mut w).is_empty());
    let undo = w.read(|m| m.toasts.iter().rev().find_map(|t| t.action.clone())).expect("a way back");
    w.update_model(|m, cx| (undo.run)(m, cx));
    assert_eq!(recent(&mut w), now);
    w.click_at("g-folder");
    w.click_at("fm-remember");
    assert!(recent(&mut w).is_empty() && w.read(|m| !m.prefs.remembers_download_folder()));
}

/// Issue #65: the category is the first line, in sight without the options, and the folder under it
/// follows, also for several torrents at once. Without categories there is no such line.
#[gpui_kit::test]
fn the_category_comes_first_and_gives_the_folder(cx: &mut TestAppContext) {
    let dir = Temp::new("category-first");
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.add_dialog(Kind::Intake, dir.torrent("One", &[("a.bin", 5)]), "g-ren-0");
        let top = |w: &mut Win, id: &'static str| w.cx.debug_bounds(id).expect(id).top();
        assert!(top(&mut w, "g-cat-sel") < top(&mut w, "g-folder"), "{look:?}");
        assert!(top(&mut w, "g-folder") < top(&mut w, "g-more"), "{look:?}");
        // The demo's first category with a folder of its own.
        let (n, name, folder) = w.read(|m| {
            let all = &m.snap.as_ref().unwrap().settings.categories;
            let at = all.iter().position(|c| c.folder.as_ref().is_some_and(|f| !f.is_empty())).unwrap();
            (at + 1, all[at].name.clone(), all[at].folder.clone().unwrap())
        });
        // The list opens, the arrows choose in it, Enter puts it away.
        w.click_on("g-cat-sel");
        for _ in 0..n {
            w.keys("down");
        }
        w.keys("enter");
        w.frames(2);
        w.click_at("g-start");
        w.wait(|m| m.gate.is_none());
        let got = w.read(|m| {
            let all = &m.snap.as_ref().unwrap().torrents;
            let t = all.iter().find(|t| t.original_name == "One").expect("it was added");
            (t.category.clone(), t.folder.clone())
        });
        assert_eq!(got.0.as_deref(), Some(name.as_str()), "{look:?}");
        assert!(got.1.starts_with(&folder), "{look:?}: {}", got.1);
    }
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.receive(vec![dir.torrent("Two", &[("b.bin", 5)]), dir.torrent("Three", &[("c.bin", 5)])], cx);
    });
    w.tick_until("both are read", |w| w.drawn("g-cat-sel") && w.drawn("g-folder"));
}

/// A series: the seasons are closed and ticked one by one; what is found shows wherever it lies,
/// and «Все» and «Ничего» are then for what is found.
#[gpui_kit::test]
fn seasons_are_ticked_and_episodes_found(cx: &mut TestAppContext) {
    let dir = Temp::new("series");
    let names: Vec<String> =
        (1..4).flat_map(|s| (1..9).map(move |e| format!("Season {s}/Show.S0{s}E0{e}.mkv"))).collect();
    let files: Vec<(&str, u64)> = names.iter().map(|n| (n.as_str(), 5)).collect();
    let mut w = open(cx, Look::Classic);
    w.add_dialog(Kind::Intake, dir.torrent("Show", &files), "g-dir-Season 1");
    assert!(!w.here("g-file-0"), "closed");
    w.click_on("g-dir-Season 1");
    w.click_at("g-find");
    w.type_text("e03");
    assert!(w.here("g-file-2") && w.here("g-file-10") && !w.here("g-file-3"));
    w.click_at("g-none");
    let mask = w.find(&["part of a name, *.mkv or /regex/", "часть имени, *.mkv или /regex/"]);
    w.click(&mask);
    w.type_text("+");
    w.frames(2);
    assert!(w.drawn("g-found-none"));
    w.click_at("g-find");
    w.frames(2);
    assert!(w.here("g-dir-Season 3") && !w.here("g-file-2"), "closed again");
    w.click_at("g-start");
    w.wait(|m| m.gate.is_none());
    let hash = w.read(|m| m.selected.get(Kind::Intake).clone()).expect("the added one");
    let files = futures::executor::block_on(w.read(|m| m.backend()).files(&hash)).unwrap();
    let taken = files.iter().filter(|f| f.included).count();
    assert_eq!(taken, 14, "two seasons without their third episodes");
}

/// One that is in the list already: said with how far along it is, and the button leads to it.
/// Its trackers can be given to the one that is there, and are asked for only when they are new.
#[gpui_kit::test]
fn a_torrent_of_the_list_is_shown_there(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let hash = w.download("Arch");
        let name = w.read(|m| m.torrent(&hash).unwrap().original_name.clone());
        w.update_model(|m, cx| m.select(None, cx));
        let magnet = |tr: &str| {
            let name = name.replace(' ', "+");
            Source::Magnet(format!("magnet:?xt=urn:btih:{}&dn={name}{tr}", "3".repeat(40)))
        };
        let count = w.in_list().len();
        w.add_dialog(Kind::Intake, magnet(""), "g-twin");
        assert!(!w.drawn("g-folder") && !w.drawn("g-dir-root"), "{look:?}: nothing to choose");
        w.click_at("g-trackers");
        w.wait(|m| m.gate.is_none());
        assert_eq!(w.in_list().len(), count, "{look:?}");
        assert!(w.read(|m| m.toasts.iter().any(|t| t.action.is_some())), "{look:?}");
        // The demo's one is known now: only the way to it is left, and Enter takes it.
        w.add_dialog(Kind::Intake, magnet("&dn=x"), "g-twin");
        assert!(!w.drawn("g-trackers"), "{look:?}");
        w.keys("enter");
        w.wait(|m| m.gate.is_none());
        assert_eq!(w.read(|m| m.selected.get(Kind::Intake).clone()), Some(hash), "{look:?}");
    }
}

/// Whatever comes together is one window: files, links, one that is there already, one nobody has,
/// the same one twice. One press adds what can be added; the link nobody answered stays.
#[gpui_kit::test]
fn several_torrents_are_one_list(cx: &mut TestAppContext) {
    let dir = Temp::new("several");
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let arch = w.download("Arch");
        let arch = w.read(|m| m.torrent(&arch).unwrap().original_name.clone());
        let link = |dn: &str, n: u8| Source::Magnet(format!("magnet:?xt=urn:btih:{n:040x}&dn={dn}"));
        let all = vec![
            dir.film(),
            link("Film.2026", 1),
            link(&arch.replace(' ', "+"), 2),
            dead_link(),
        ];
        let had = w.in_list().len();
        w.update_model(|m, cx| m.receive_as(Kind::Intake, all, cx));
        // One that comes meanwhile joins them, and the same one does not come twice.
        let more = vec![link("Cosmos", 3), dead_link()];
        w.update_model(|m, cx| m.receive_as(Kind::Intake, more, cx));
        w.tick_until("all are looked for", |w| {
            w.here("g-one-open-0") && w.here("g-one-again-3") && w.here("g-one-open-4")
        });
        assert!(!w.here("g-one-5"), "{look:?}");
        // Files of one of them: opened, unticked, and back with Esc.
        w.click_on("g-one-open-0");
        assert!(w.drawn("g-dir-root") && !w.drawn("g-folder"), "{look:?}");
        w.click_on("g-file-2");
        w.keys("escape");
        w.frames(2);
        assert!(w.read(|m| m.gate.is_some()) && w.here("g-one-0"), "{look:?}");
        w.keys("enter");
        w.tick_until("what can go has gone", |w| w.in_list().len() == had + 2);
        w.frames(3);
        assert!(w.has("Cosmos"), "{look:?}");
        let film = w.read(|m| {
            let all = &m.snap.as_ref().unwrap().torrents;
            all.iter().find(|t| t.original_name == "Film.2026").unwrap().info_hash.clone()
        });
        let files = futures::executor::block_on(w.read(|m| m.backend()).files(&film)).unwrap();
        assert_eq!(files.iter().filter(|f| f.included).count(), 2, "{look:?}: as picked in it");
        // The one nobody has is still here, to be tried again; the double and the one that is in the
        // list went with the press.
        assert_eq!(w.read(|m| m.gate_sources().cloned().collect::<Vec<_>>()), [dead_link()], "{look:?}");
        assert!(w.drawn("g-error"), "{look:?}");
        w.keys("escape");
        w.frames(2);
        assert!(w.read(|m| m.gate.is_none() && m.inbox.is_empty()), "{look:?}");
    }
}

/// Links still looked for go on without the window, all at the same time, and one note tells of
/// them until the last is settled. Called off, none of them is added.
#[gpui_kit::test]
fn links_go_on_after_the_window(cx: &mut TestAppContext) {
    let link = |n: u8| Source::Magnet(format!("magnet:?xt=urn:btih:{n:040x}&dn=Torrent+{n}"));
    let notes = |m: &AppModel| m.toasts.iter().filter(|t| t.tone == ToastTone::Info).count();
    for called_off in [false, true] {
        let mut w = open(cx, Look::Tablo);
        let had = w.in_list().len();
        crate::api::demo::ON_HOLD.set(true);
        // More than are looked for at once.
        w.update_model(|m, cx| m.receive_as(Kind::Intake, (1..10).map(link).collect(), cx));
        w.frames(1);
        w.click_at("g-start");
        assert!(w.read(|m| m.gate.is_none()), "nobody is kept waiting");
        assert_eq!(w.read(notes), 1);
        if called_off {
            w.update_model(|m, cx| {
                let stop = m.toasts.iter().find_map(|t| t.action.clone()).expect("«Отменить»");
                (stop.run)(m, cx);
            });
        }
        crate::api::demo::ON_HOLD.set(false);
        w.tick_until("the search is over", |w| w.read(notes) == 0);
        if called_off {
            w.cx.executor().advance_clock(std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(600));
            w.frames(3);
            assert_eq!(w.in_list().len(), had);
        } else {
            w.tick_until("all are added", |w| w.in_list().len() == had + 9);
        }
    }
}

/// A link pasted into the box is opened at once, several are a list; one typed waits for Enter.
/// Ctrl+V outside a box brings more.
#[gpui_kit::test]
fn a_pasted_link_opens_by_itself(cx: &mut TestAppContext) {
    let link = |n: u8| format!("magnet:?xt=urn:btih:{n:040x}&dn=Torrent+{n}");
    let mut w = open(cx, Look::Tablo);
    let sources = |w: &mut Win| w.read(|m| m.gate_sources().count());
    w.update_model(|m, cx| m.open_links(Some(String::new()), cx));
    w.frames(2);
    for c in ["magnet:?x", "t=urn", ":btih:"] {
        w.type_text(c);
    }
    assert_eq!(sources(&mut w), 0, "still being typed");
    w.keys("ctrl-a");
    w.clip(&link(1));
    w.keys("ctrl-v");
    w.frames(2);
    assert_eq!(sources(&mut w), 1);
    assert!(w.drawn("g-folder"));
    w.clip(&format!("{} some words {}", link(2), link(3)));
    w.keys("ctrl-v");
    w.frames(2);
    assert_eq!(sources(&mut w), 3);
    assert!(w.here("g-one-2"));
}

/// The lock comes over a list: it is all there again afterwards.
#[gpui_kit::test]
fn a_list_outlives_the_lock(cx: &mut TestAppContext) {
    let link = |n: u8| Source::Magnet(format!("magnet:?xt=urn:btih:{n:040x}&dn=Torrent+{n}"));
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| m.receive_as(Kind::Intake, (1..4).map(link).collect(), cx));
    w.frames(2);
    w.update_model(|m, cx| crate::views::session_ctl::set_locked(m, true, cx));
    assert!(w.read(|m| m.gate.is_none()));
    w.update_model(|m, cx| crate::views::session_ctl::set_locked(m, false, cx));
    w.frames(2);
    assert!(w.here("g-one-0") && w.here("g-one-2"));
}

/// The torrents of a list are filed each by its own category; when one category wants all of them
/// it is the dialog's, its folder on the card.
#[gpui_kit::test]
fn a_list_goes_by_the_categories(cx: &mut TestAppContext) {
    let dir = Temp::new("filed");
    let mut w = open(cx, Look::Tablo);
    let film = |n: &str| dir.torrent(n, &[("a.mkv", 5), ("b.mkv", 5)]);
    let place = |w: &mut Win, name: &str| {
        w.read(|m| {
            let all = &m.snap.as_ref().unwrap().torrents;
            let t = all.iter().find(|t| t.original_name == name).expect("it was added");
            (t.folder.clone(), t.category.clone().unwrap_or_default())
        })
    };
    let video = w.read(|m| {
        let cats = m.snap.as_ref().unwrap().settings.categories.clone();
        cats.into_iter().find(|c| c.folder.as_deref() == Some("E:\\Video")).expect("the demo's").name
    });
    let mixed = vec![film("One"), dir.torrent("Notes", &[("a.txt", 5), ("b.txt", 5)])];
    for (all, name) in [(mixed, "One"), (vec![film("Two"), film("Three")], "Three")] {
        w.update_model(|m, cx| m.receive_as(Kind::Intake, all, cx));
        w.tick_until("both are read", |w| w.here("g-one-open-0") && w.here("g-one-open-1"));
        w.click_at("g-start");
        w.wait(|m| m.gate.is_none());
        assert_eq!(place(&mut w, name), (format!("E:\\Video\\{name}"), video.clone()));
    }
    let (folder, category) = place(&mut w, "Notes");
    assert!(folder.starts_with("D:\\Downloads") && category.is_empty(), "{folder} {category}");
}

/// «Поделиться ссылкой»: a folder, Enter, and Enter again copies the link; nothing is asked. For a
/// tracker is a press away, and the dialog opens the way it was left.
#[gpui_kit::test]
fn a_folder_is_shared_by_link(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open_with(cx, look, Scenario::Plain, Prefs::default(), StartOptions::default());
        w.update_model(|m, cx| m.open_create(true, cx));
        assert!(w.drawn("cr-link") && !w.drawn("cr-trackers"), "{look:?}");
        // Nothing chosen: said under the box, and nothing is made.
        w.keys("enter");
        w.frames(2);
        assert!(!w.drawn("cr-made-link"));
        // A folder dropped on the open dialog is taken.
        w.update_model(|m, cx| m.open_create_from("D:\\Photos\\Summer".into(), cx));
        w.frames(2);
        w.keys("enter");
        // The demo takes its time over the hashes.
        w.wait(|m| m.snap.as_ref().unwrap().torrents.iter().any(|t| t.name == "Summer"));
        w.tick_until("the link is ready", |w| w.drawn("cr-made-link"));
        assert!(!w.cx.did_prompt_for_new_path(), "{look:?}");
        w.frames(3);
        w.keys("enter");
        let link = w.clipboard().unwrap_or_default();
        assert!(link.starts_with("magnet:?xt=urn:btih:") && link.contains("Summer"), "{look:?}: {link}");
        assert!(!link.contains("&tr="), "{look:?}: a friend gets no tracker's address: {link}");
        assert!(w.has("Summer"), "{look:?}: it is seeded");
        assert_eq!(w.kind_of("Summer"), Some(Kind::Intake), "{look:?}");
        w.click_at("cr-show-made");
        assert!(w.read(|m| !m.create_open && m.selected.get(Kind::Intake).is_some()), "{look:?}");

        w.update_model(|m, cx| m.open_create(true, cx));
        w.click_at("cr-tracker");
        assert!(w.drawn("cr-trackers"), "{look:?}");
        w.update_model(|m, cx| m.open_create(false, cx));
        w.frames(2);
        w.update_model(|m, cx| m.open_create(true, cx));
        assert!(w.drawn("cr-trackers"), "{look:?}: as it was left");
    }
}
