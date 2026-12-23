//! Issue #60: the ready-made speeds of the menus are the user's: added, changed, taken off, put back
//! as they were; one that no list keeps is typed once.

use super::*;
use crate::{
    api::SpeedLists,
    model::{SpeedAsk, SpeedList},
};

fn speeds(w: &mut Win) -> SpeedLists {
    w.read(crate::views::speed_menu::lists)
}

/// The box of a speed that `s`, the name of its frame, stands around.
fn click_box(w: &mut Win, s: &'static str) {
    let at = w.cx.debug_bounds(s).unwrap_or_else(|| panic!("{s} is not drawn")).center();
    w.cx.simulate_click(at, Modifiers::none());
    w.settle();
}

#[gpui_kit::test]
fn the_speeds_of_tablos_menu_are_edited(cx: &mut TestAppContext) {
    the_speeds_are_edited(cx, Look::Tablo, "tb-speed");
}

#[gpui_kit::test]
fn the_speeds_of_classics_menu_are_edited(cx: &mut TestAppContext) {
    the_speeds_are_edited(cx, Look::Classic, "cl-limits");
}

/// One window for a test: a second one in the same program hears each Enter twice.
fn the_speeds_are_edited(cx: &mut TestAppContext, look: Look, button: &'static str) {
    let mut w = open(cx, look);
    assert_eq!(speeds(&mut w), SpeedLists::default());
    // The line before the last one.
    w.click_at(button);
    w.frames(3);
    w.keys("up up enter");
    w.frames(3);
    assert_eq!(w.read(|m| m.speeds.clone()), Some(SpeedAsk::Lists(SpeedList::Down)), "{look:?}");
    // The caret waits at the end of the download's list; the list sorts itself.
    w.type_text("40 МБ/с");
    w.keys("enter");
    w.type_text("7.5mb");
    w.keys("enter");
    w.frames(1);
    assert!(w.drawn("sp-down-7680") && w.drawn("sp-down-40960"));
    w.click_at("sp-down-off-1024");
    w.click_at("sp-down-off-2048");
    w.frames(1);
    assert!(!w.drawn("sp-down-1024"));
    // A press on a speed makes a box of it.
    w.click_at("sp-up-512");
    w.frames(1);
    w.type_text("750 KB/s");
    w.keys("enter");
    w.frames(1);
    assert!(w.drawn("sp-up-750") && !w.drawn("sp-up-512"));
    assert_eq!(speeds(&mut w), SpeedLists::default(), "nothing is saved yet");
    // What is still in a box counts as typed.
    click_box(&mut w, "sp-torrent-add");
    w.type_text("64 k");
    w.click_at("sp-save");
    w.wait(|m| m.speeds.is_none());
    let now = speeds(&mut w);
    assert_eq!(now.down, [5120, 7680, 10240, 20480, 40960], "{look:?}");
    assert_eq!(now.up, [256, 750, 1024, 2048, 5120]);
    assert_eq!(now.torrent[0], 64);

    // The usual ones come back with a press, and are saved with one.
    w.update_model(|m, cx| m.edit_speeds(SpeedList::Up, cx));
    w.frames(3);
    w.click_at("sp-usual");
    w.click_at("sp-save");
    w.wait(|m| m.speeds.is_none());
    assert_eq!(speeds(&mut w), SpeedLists::default(), "{look:?}");
}

/// What is no speed stays in its box with the reason, and nothing is saved over it; a full list
/// takes no more; Esc leaves a speed as it was, then the dialog.
#[gpui_kit::test]
fn what_is_no_speed_is_not_taken(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| m.edit_speeds(SpeedList::Down, cx));
    w.frames(3);
    for bad in ["15", "8 KB/s", "9 GB/s", "fast"] {
        w.type_text(bad);
        w.keys("enter");
        w.frames(1);
        assert!(w.drawn("sp-error"), "{bad}");
        w.click_at("sp-save");
        w.frames(1);
        assert!(w.read(|m| m.speeds.is_some()), "{bad}");
        w.keys("ctrl-a backspace");
        w.frames(1);
        assert!(!w.drawn("sp-error"), "{bad}: gone with what it was about");
    }
    w.click_at("sp-down-5120");
    w.frames(1);
    w.type_text("6 MB/s");
    w.keys("escape");
    w.frames(1);
    assert!(w.drawn("sp-down-5120") && w.read(|m| m.speeds.is_some()));
    // Emptied, a speed goes.
    w.click_at("sp-down-5120");
    w.frames(1);
    w.keys("backspace enter");
    w.frames(1);
    assert!(!w.drawn("sp-down-5120"));
    click_box(&mut w, "sp-down-add");
    for mb in 30..34 {
        w.type_text(&format!("{mb} MB/s"));
        w.keys("enter");
        w.frames(1);
    }
    assert!(w.drawn("sp-down-off-33792") && !w.drawn("sp-down-add"), "{} of them", SpeedLists::MOST);
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.speeds.is_none()));
    assert_eq!(speeds(&mut w), SpeedLists::default());
}

/// «Other…» is a limit typed once: it holds, and no list has it.
#[gpui_kit::test]
fn a_speed_is_typed_once(cx: &mut TestAppContext) {
    for (look, button) in [(Look::Tablo, "tb-speed"), (Look::Classic, "cl-limits")] {
        let mut w = open(cx, look);
        let limits = |w: &mut Win| {
            w.read(|m| {
                let s = m.engine_now().unwrap();
                (s.download_limit_kib, s.upload_limit_kib)
            })
        };
        // The title of the download's list, after Quiet mode.
        w.click_at(button);
        w.frames(3);
        w.keys("down down enter");
        w.frames(3);
        let once = SpeedAsk::Once { up: false, torrents: Vec::new() };
        assert_eq!(w.read(|m| m.speeds.clone()), Some(once.clone()), "{look:?}");
        w.type_text("15");
        w.keys("enter");
        w.frames(1);
        assert!(w.drawn("sp-error"), "of what?");
        w.type_text(" mb");
        w.keys("enter");
        w.wait(|m| m.speeds.is_none());
        assert_eq!(limits(&mut w), (Some(15 * 1024), None), "{look:?}");
        assert_eq!(speeds(&mut w), SpeedLists::default());
        // Opened again it has the limit there is, selected: emptied, there is none.
        w.update_model(|m, cx| m.ask_speed(false, Vec::new(), cx));
        w.frames(3);
        w.keys("backspace enter");
        w.wait(|m| m.speeds.is_none());
        assert_eq!(limits(&mut w), (None, None));
    }
}

/// The limits of torrents: from their own list in Classic's row menu and in the boxes of the dialog
/// both looks have, or typed once. The other limits stay as they are.
#[gpui_kit::test]
fn a_torrents_limit_comes_from_its_own_list(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let hash = w.download("Kdenlive");
    let own = |w: &mut Win| {
        let h = hash.clone();
        w.read(move |m| {
            let t = m.torrent(&h).unwrap();
            (t.up_limit_kib, t.down_limit_kib, t.peer_limit)
        })
    };
    let set = w.read(|m| m.backend().set_torrent_limits(&hash, None, Some(900), Some(40)));
    w.update_model(|m, cx| m.act("limits", set, cx).detach());
    w.tick_until("limited", |w| own(w) == (None, Some(900), Some(40)));
    let one = vec![hash.clone()];
    w.update_model(|m, cx| m.ask_speed(true, one, cx));
    w.frames(3);
    w.type_text("1,5 МБ/с");
    w.keys("enter");
    w.tick_until("typed", |w| own(w) == (Some(1536), Some(900), Some(40)));

    // Under the box of the upload: no limit, 128 KB/s, 512 KB/s…
    let one = vec![hash.clone()];
    w.update_model(|m, cx| m.ask_limits(one, cx));
    w.frames(3);
    w.click_at("ed-up-speeds");
    w.frames(3);
    assert!(w.drawn("speed-menu"));
    w.keys("down down down enter");
    w.frames(3);
    w.click_at("ed-go");
    w.tick_until("picked", |w| own(w) == (Some(512), Some(900), Some(40)));

    // From there the lists are edited, over the dialog; Esc comes back to it.
    let one = vec![hash.clone()];
    w.update_model(|m, cx| m.ask_limits(one, cx));
    w.frames(3);
    w.click_at("ed-down-speeds");
    w.frames(3);
    w.keys("up enter");
    w.frames(3);
    assert_eq!(w.read(|m| m.speeds.clone()), Some(SpeedAsk::Lists(SpeedList::Torrent)));
    w.type_text("300 KB/s");
    w.keys("enter");
    w.click_at("sp-save");
    w.wait(|m| m.speeds.is_none());
    assert!(w.read(|m| m.editing.is_some()));
    assert_eq!(speeds(&mut w).torrent, [128, 300, 512, 1024, 2048, 5120, 10240]);
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.editing.is_none()));
}

/// «Пределы скорости ›» of Classic's row menu: its first line types a speed for that torrent, and its
/// last one edits the list of the torrents' own.
#[gpui_kit::test]
fn classics_row_menu_types_and_edits_too(cx: &mut TestAppContext) {
    let mut w = open_with(cx, Look::Classic, Scenario::Plain, Prefs::default(), StartOptions::default());
    let hash = w.download("Arch");
    let row: &'static str = format!("torrent-row-{hash}").leak();
    let list = |w: &mut Win, then: &str| {
        let at = w.cx.debug_bounds(row).expect("its row").center();
        w.cx.simulate_mouse_move(at, None, Modifiers::none());
        w.cx.simulate_mouse_down(at, gpui_kit::MouseButton::Right, Modifiers::none());
        w.cx.simulate_mouse_up(at, gpui_kit::MouseButton::Right, Modifiers::none());
        w.frames(3);
        assert!(w.drawn("row-menu"));
        // Pause, the folder, the details, the category, the tags, and it.
        w.keys("down down down down down down right");
        w.frames(3);
        w.keys(then);
        w.frames(4);
        w.read(|m| m.speeds.clone())
    };
    let once = SpeedAsk::Once { up: false, torrents: vec![hash.clone()] };
    assert_eq!(list(&mut w, "enter"), Some(once));
    w.type_text("300 кб");
    w.keys("enter");
    let h = hash.clone();
    w.wait(move |m| m.torrent(&h).unwrap().down_limit_kib == Some(300));
    assert_eq!(list(&mut w, "up enter"), Some(SpeedAsk::Lists(SpeedList::Torrent)));
}

/// The longest lists there can be, in the smallest window: the menu stays inside it.
#[gpui_kit::test]
fn a_menu_of_many_speeds_stays_in_the_window(cx: &mut TestAppContext) {
    for (look, button, menu) in [(Look::Tablo, "tb-speed", "speed-menu"), (Look::Classic, "cl-limits", "row-menu")] {
        let mut w = open(cx, look);
        let many: Vec<u32> = (1..=SpeedLists::MOST as u32).map(|n| n * 1024).collect();
        let lists = SpeedLists { down: many.clone(), up: many.clone(), torrent: many };
        w.update_model(|m, cx| m.save_speeds(lists, cx));
        let (width, height) = (px(960.), px(640.));
        w.cx.simulate_resize(gpui_kit::size(width, height));
        w.frames(3);
        w.click_at(button);
        w.frames(3);
        let at = w.cx.debug_bounds(menu).expect("the menu");
        assert!(at.top() >= px(0.) && at.bottom() <= height && at.right() <= width, "{look:?}: {at:?}");
    }
}
