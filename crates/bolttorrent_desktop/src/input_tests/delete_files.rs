//! Issue #34: single files of a download leave the disk from the menu of their line, of their
//! folder's, or from the bar that comes when they are unticked; the window asks first.

use futures::executor::block_on;
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px};

use super::{
    Win,
    details::{bounds, column, pane},
    open,
};
use crate::{
    api::{FileRow, Kind, Torrent},
    i18n::Lang,
    model::{DetailsTab, PaneTab, ToastTone},
    prefs::Look,
};

fn sintel(t: &Torrent) -> bool {
    t.name.starts_with("Sintel")
}

/// The Files tab of a torrent in `look`: Classic's pane or Tablo's column.
fn files_of(w: &mut Win, look: Look, like: impl Fn(&Torrent) -> bool) -> String {
    // Room for the first lines over the bar with Apply.
    w.cx.simulate_resize(gpui_kit::size(px(1200.), px(1000.)));
    w.update_model(|m, _| m.prefs.layout.classic.pane_h = 420.);
    let t = match look {
        Look::Classic => pane(w, PaneTab::Files, like),
        Look::Tablo => column(w, DetailsTab::Files, like),
    };
    w.tick_until("the files are drawn", |w| w.drawn("ft-line-0") || w.drawn("ft-dname-root.0.0"));
    t.info_hash.clone()
}

fn rows(w: &mut Win, hash: &str) -> Vec<FileRow> {
    block_on(w.read(|m| m.backend()).files(hash)).unwrap()
}

/// The files that are not chosen, and those of them that were deleted.
fn skipped(w: &mut Win, hash: &str) -> (Vec<u32>, Vec<u32>) {
    let rows = rows(w, hash);
    let of = |keep: fn(&FileRow) -> bool| rows.iter().filter(|r| keep(r)).map(|r| r.index).collect();
    (of(|r| !r.included), of(|r| r.deleted))
}

fn right_click(w: &mut Win, selector: &str) {
    let at = bounds(w, selector.to_owned()).expect("the line is drawn").center();
    w.cx.simulate_mouse_move(at, None, Modifiers::none());
    w.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    w.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    w.frames(2);
}

/// Clicks a file's name: its tick turns.
fn tick(w: &mut Win, file: u32) {
    let line = bounds(w, format!("ft-line-{file}")).expect("the line is drawn");
    w.cx.simulate_click(point(line.left() + px(90.), line.top() + px(15.)), Modifiers::none());
    w.frames(2);
}

fn asked(w: &mut Win) -> String {
    w.tick_until("the window asks", |w| w.read(|m| m.win.confirm.is_some()) && w.drawn("confirm-ok"));
    w.read(|m| m.win.confirm.as_ref().unwrap().title.replace('\u{a0}', " "))
}

fn said(w: &mut Win, tone: ToastTone) -> String {
    w.tick_until("the window says what was done", |w| {
        w.read(|m| m.toasts.last().is_some_and(|t| t.tone == tone))
    });
    w.read(|m| m.toasts.last().unwrap().text.replace('\u{a0}', " "))
}

#[gpui_kit::test]
fn a_file_is_deleted_from_its_menu_and_comes_back_when_ticked(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    for look in [Look::Classic, Look::Tablo] {
        let mut w = open(cx, look);
        let hash = files_of(&mut w, look, sintel);
        right_click(&mut w, "ft-line-1");
        assert!(w.drawn("file-menu-rename") && w.drawn("file-menu-copy"), "{look:?}");
        assert!(w.drawn("file-menu-delete") && !w.drawn("file-menu-unticked"), "{look:?}");
        w.keys("escape");
        assert!(!w.drawn("file-menu-delete"), "{look:?}: Esc closes the menu");
        assert!(w.drawn("ft-line-1"), "{look:?}: and nothing else");

        right_click(&mut w, "ft-line-1");
        w.click_at("file-menu-delete");
        assert_eq!(asked(&mut w), "Delete “02 — part 2.mkv” from the disk?", "{look:?}");
        w.click_at("confirm-cancel");
        w.frames(2);
        assert_eq!(skipped(&mut w, &hash), (vec![], vec![]), "{look:?}: nothing without a yes");

        right_click(&mut w, "ft-line-1");
        w.click_at("file-menu-delete");
        asked(&mut w);
        w.click_at("confirm-ok");
        assert_eq!(said(&mut w, ToastTone::Ok), "Deleted from the disk: 1 file", "{look:?}");
        assert_eq!(skipped(&mut w, &hash), (vec![1], vec![1]), "{look:?}");
        if look == Look::Classic {
            w.tick_until("the line says so", |w| w.drawn("ft-gone-1"));
        }
        // Nothing left to delete there; the rest of the menu stays.
        right_click(&mut w, "ft-line-1");
        assert!(w.drawn("file-menu-rename") && !w.drawn("file-menu-delete"), "{look:?}");
        w.keys("escape");

        tick(&mut w, 1);
        w.click_at("dt-apply");
        w.tick_until("it downloads again", |w| skipped(w, &hash) == (vec![], vec![]));
    }
}

#[gpui_kit::test]
fn files_just_unticked_can_leave_the_disk(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    for look in [Look::Classic, Look::Tablo] {
        let mut w = open(cx, look);
        let hash = files_of(&mut w, look, sintel);
        assert!(!w.drawn("dt-delete-files"), "{look:?}");
        tick(&mut w, 0);
        tick(&mut w, 2);
        assert!(w.drawn("dt-delete-files"), "{look:?}: the bar offers it");
        // Another file goes by its menu: the ticks not applied yet wait on.
        right_click(&mut w, "ft-line-1");
        w.click_at("file-menu-delete");
        asked(&mut w);
        w.click_at("confirm-ok");
        said(&mut w, ToastTone::Ok);
        w.frames(2);
        assert_eq!(skipped(&mut w, &hash), (vec![1], vec![1]), "{look:?}");
        assert!(w.drawn("dt-delete-files") && w.drawn("dt-apply"), "{look:?}: still asked");

        w.update_model(|m, _| m.toasts.clear());
        w.click_at("dt-delete-files");
        assert_eq!(asked(&mut w), "Delete 2 files from the disk?", "{look:?}");
        w.click_at("confirm-ok");
        assert_eq!(said(&mut w, ToastTone::Ok), "Deleted from the disk: 2 files", "{look:?}");
        assert_eq!(skipped(&mut w, &hash), (vec![0, 1, 2], vec![0, 1, 2]), "{look:?}");
        w.tick_until("nothing waits for Apply", |w| !w.drawn("dt-apply"));

        // Unticked and applied: they stay on the disk, and any line's menu deletes them all.
        tick(&mut w, 3);
        tick(&mut w, 4);
        w.click_at("dt-apply");
        w.tick_until("the ticks are applied", |w| skipped(w, &hash).0.len() == 5 && !w.drawn("dt-apply"));
        right_click(&mut w, "ft-line-1");
        w.click_at("file-menu-unticked");
        assert_eq!(asked(&mut w), "Delete 2 files from the disk?", "{look:?}");
        w.click_at("confirm-ok");
        w.tick_until("they are gone", |w| skipped(w, &hash).1 == [0, 1, 2, 3, 4]);
    }
}

#[gpui_kit::test]
fn a_folder_goes_whole_but_never_the_last_file(cx: &mut TestAppContext) {
    let _lang = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::Ru);
    for look in [Look::Classic, Look::Tablo] {
        let mut w = open(cx, look);
        let hash = files_of(&mut w, look, |t| {
            t.kind == Kind::Intake && t.name.starts_with("Freesound")
        });
        let cd1: Vec<u32> = rows(&mut w, &hash)
            .iter()
            .filter(|r| r.path.iter().any(|p| p == "CD1"))
            .map(|r| r.index)
            .collect();
        assert_eq!(cd1.len(), 7);
        right_click(&mut w, "ft-dname-root.0.0");
        w.click_at("file-menu-delete");
        assert_eq!(asked(&mut w), "Удалить 7 файлов с диска?", "{look:?}");
        w.click_at("confirm-ok");
        assert_eq!(said(&mut w, ToastTone::Ok), "Удалено с диска: 7 файлов", "{look:?}");
        assert_eq!(skipped(&mut w, &hash), (cd1.clone(), cd1), "{look:?}");
    }
    let mut w = open(cx, Look::Classic);
    let hash = files_of(&mut w, Look::Classic, sintel);
    let all: Vec<u32> = rows(&mut w, &hash).iter().map(|r| r.index).collect();
    let why = block_on(w.read(|m| m.backend()).delete_files(&hash, all)).unwrap_err();
    assert_eq!(
        crate::present::engine_text(&why.to_string()),
        "Хотя бы один файл должен остаться. Чтобы удалить все, уберите раздачу вместе с файлами"
    );
    crate::i18n::set_lang(Lang::En);
}

#[gpui_kit::test]
fn a_seeds_files_are_never_offered_for_deletion(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    files_of(&mut w, Look::Classic, |t| t.kind == Kind::Air && t.name.starts_with("Blender"));
    right_click(&mut w, "ft-line-0");
    assert!(w.drawn("file-menu-copy"));
    assert!(!w.drawn("file-menu-delete") && !w.drawn("file-menu-rename"));
}
