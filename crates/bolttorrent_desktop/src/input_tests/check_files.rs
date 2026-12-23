//! Issue #42: chosen files of a torrent are checked from the menu of a line, of several picked
//! lines, of a folder, and from the palette; what was found stands in the file's line, one
//! sentence says it for all, and the bytes after a file's end go only after a question.

use futures::executor::block_on;
use gpui_kit::{Modifiers, MouseButton, TestAppContext, px};

use super::{
    Win,
    details::{bounds, column, pane},
    open_with,
};
use crate::{
    api::{FileRow, FileVerdict, StateName, Torrent, demo::Scenario},
    i18n::Lang,
    model::{DetailsTab, PaneTab, StartOptions},
    prefs::{Look, Prefs},
    views::list::{actions, menu::RowAct},
};

fn files_of(w: &mut Win, look: Look, like: &'static str) -> String {
    w.cx.simulate_resize(gpui_kit::size(px(1300.), px(1000.)));
    w.update_model(|m, _| m.prefs.layout.classic.pane_h = 420.);
    let like = move |t: &Torrent| t.name.contains(like);
    let t = match look {
        Look::Classic => pane(w, PaneTab::Files, like),
        Look::Tablo => column(w, DetailsTab::Files, like),
    };
    w.tick_until("the files are drawn", |w| w.drawn("ft-line-0"));
    t.info_hash.clone()
}

fn rows(w: &mut Win, hash: &str) -> Vec<FileRow> {
    block_on(w.read(|m| m.backend()).files(hash)).unwrap()
}

fn verdict(w: &mut Win, hash: &str, file: usize) -> Option<FileVerdict> {
    rows(w, hash)[file].found.as_ref().map(|f| f.verdict())
}

fn click(w: &mut Win, file: u32, button: MouseButton, keys: Modifiers) {
    // At the end of the line, beside its name.
    let line = bounds(w, format!("ft-name-{file}"))
        .or_else(|| bounds(w, format!("ft-line-{file}")))
        .expect("the line is drawn");
    let at = line.center();
    w.cx.simulate_mouse_move(at, None, keys);
    w.cx.simulate_mouse_down(at, button, keys);
    w.cx.simulate_mouse_up(at, button, keys);
    w.frames(2);
}

fn said(w: &mut Win, part: &str) -> String {
    w.tick_until("the window says it", |w| {
        w.read(|m| m.toasts.last().is_some_and(|t| t.text.replace('\u{a0}', " ").contains(part)))
    });
    w.read(|m| m.toasts.last().unwrap().text.replace('\u{a0}', " "))
}

fn start(cx: &mut TestAppContext, look: Look) -> Win {
    open_with(cx, look, Scenario::Chosen, Prefs::default(), StartOptions::default())
}

/// One file from its menu: only it is checked, its line has the result, and it can be asked again.
/// Of one that is too long the extra bytes go after a question with their number, never before.
#[gpui_kit::test]
fn a_file_is_checked_from_its_menu_and_cut_after_a_question(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    for look in [Look::Classic, Look::Tablo] {
        let mut w = start(cx, look);
        let hash = files_of(&mut w, look, "18.06");
        let none = Modifiers::none();
        click(&mut w, 1, MouseButton::Right, none);
        assert!(!w.drawn("file-menu-cut"), "{look:?}: nothing is known of it");
        w.click_at("file-menu-check");
        w.tick_until("it is checked", |w| {
            w.read(|m| m.torrent(&hash).unwrap().file_check.is_some())
        });
        assert_eq!(w.read(|m| m.torrent(&hash).unwrap().state), StateName::Paused, "{look:?}");
        click(&mut w, 1, MouseButton::Right, none);
        w.tick_until("the menu can stop it", |w| w.drawn("file-menu-stop"));
        w.keys("escape");
        let text = said(&mut w, "after its end is extra");
        assert!(text.contains("4.6 MB"), "{look:?}: {text}");
        let extra = FileVerdict::Longer { extra: 4_823_449 };
        assert_eq!(verdict(&mut w, &hash, 1), Some(extra), "{look:?}");
        assert_eq!(verdict(&mut w, &hash, 0), None, "{look:?}: nobody asked");

        w.settle();
        w.tick_until("the line has it", |w| {
            click(w, 1, MouseButton::Right, none);
            let there = w.drawn("file-menu-cut");
            if !there {
                w.keys("escape");
            }
            there
        });
        w.click_at("file-menu-cut");
        w.tick_until("the window asks", |w| w.drawn("confirm-ok"));
        let text = w.read(|m| m.win.confirm.as_ref().unwrap().text.replace('\u{a0}', " "));
        assert!(text.contains("The 4,823,449 bytes after that are deleted for good"), "{text}");
        w.click_at("confirm-cancel");
        w.frames(2);
        assert_eq!(verdict(&mut w, &hash, 1), Some(extra), "{look:?}: not without a yes");
        // The sentence itself has the way there too.
        w.update_model(|m, cx| {
            let run = m.toasts.iter().find_map(|t| t.action.as_ref()).unwrap().run.clone();
            run(m, cx)
        });
        w.tick_until("the window asks again", |w| w.drawn("confirm-ok"));
        w.click_at("confirm-ok");
        said(&mut w, "Cut off: 4,823,449 bytes");
        assert_eq!(verdict(&mut w, &hash, 1), Some(FileVerdict::Whole), "{look:?}");
    }
}

/// Ctrl and Shift pick lines: the menu of one of them speaks of all, so does the palette's
/// command, and a tick is not touched. Esc and a plain click let go of them.
#[gpui_kit::test]
fn several_picked_files_are_checked_together(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    for look in [Look::Classic, Look::Tablo] {
        let mut w = start(cx, look);
        let hash = files_of(&mut w, look, "1080p");
        let all = |w: &mut Win| rows(w, &hash).iter().all(|r| r.included);
        let picked = |w: &mut Win| -> Vec<u32> {
            w.read(|m| {
                let of = m.files_picked.as_ref().map(|(_, f)| f.iter().map(|(i, _)| *i).collect());
                of.unwrap_or_default()
            })
        };
        let ctrl = w.cx.update(|_, cx| Modifiers::secondary_key(cx));
        click(&mut w, 0, MouseButton::Left, ctrl);
        click(&mut w, 3, MouseButton::Left, Modifiers::shift());
        assert_eq!(picked(&mut w), [0, 1, 2, 3], "{look:?}");
        click(&mut w, 2, MouseButton::Left, ctrl);
        assert_eq!(picked(&mut w), [0, 1, 3], "{look:?}");
        assert!(all(&mut w) && !w.drawn("dt-apply"), "{look:?}: no tick changed");
        // Another line's menu is about that line.
        click(&mut w, 5, MouseButton::Right, Modifiers::none());
        assert!(w.drawn("file-menu-rename"), "{look:?}");
        w.keys("escape");
        click(&mut w, 1, MouseButton::Right, Modifiers::none());
        assert!(!w.drawn("file-menu-rename") && w.drawn("file-menu-check"), "{look:?}");
        w.click_at("file-menu-check");
        w.tick_until("all of them are checked", |w| {
            w.read(|m| {
                m.torrent(&hash).unwrap().file_check.as_ref().is_some_and(|c| c.files == 3)
            })
        });
        let text = said(&mut w, "Files checked: 3");
        assert!(text.contains("with extra bytes at the end: 1, damaged: 1"), "{look:?}: {text}");
        click(&mut w, 4, MouseButton::Left, Modifiers::none());
        assert!(picked(&mut w).is_empty(), "{look:?}: a plain click lets go of them");
    }
}

/// "Mark as complete" of a download whose one file is too long: one question with the number of
/// bytes, and the yes to it goes the whole way by itself.
#[gpui_kit::test]
fn a_longer_file_is_checked_cut_and_the_torrent_marked_in_one_go(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    let mut w = start(cx, Look::Tablo);
    let hash = files_of(&mut w, Look::Tablo, "18.06");
    let model = w.model.clone();
    w.cx.update(|_, cx| {
        let view = gpui_kit::AppContext::new(cx, |_| ());
        view.update(cx, |_: &mut (), cx| {
            actions::run(&model, RowAct::MarkComplete, Some(&hash), cx)
        });
    });
    w.tick_until("the window asks", |w| w.drawn("confirm-ok") && w.drawn("confirm-other"));
    let text = w.read(|m| m.win.confirm.as_ref().unwrap().text.clone());
    assert!(text.contains("4,823,449\u{a0}bytes extra at the end") && text.contains("deleted for good"), "{text}");
    w.click_at("confirm-ok");
    said(&mut w, "Marked as complete");
    assert_eq!(verdict(&mut w, &hash, 1), Some(FileVerdict::Whole));
    w.wait(|m| m.torrent(&hash).unwrap().state == StateName::Seeding);
}
