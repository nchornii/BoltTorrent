//! The window's frame: «Освободить место» and its doors, the tiles, the column beside an idle
//! list, the title and status bars, the mini window.

use std::sync::Arc;

use gpui_kit::{Modifiers, TestAppContext};

use super::{Win, open_on, open_with};
use crate::{
    api::{
        RemoveMode, StateName,
        demo::{DemoBackend, DemoOptions, Scenario},
    },
    model::StartOptions,
    prefs::{Look, Prefs},
    views::fixes::{self, Act},
};

fn on(cx: &mut TestAppContext, look: Look, scenario: Scenario) -> Win {
    open_with(cx, look, scenario, Prefs::default(), StartOptions::default())
}

// ---- «Освободить место» -------------------------------------------------------------------------

/// The window over a full disk D:, its disks answered.
fn space(cx: &mut TestAppContext, look: Look) -> Win {
    let mut w = on(cx, look, Scenario::Full);
    w.update_model(|m, cx| m.open_space(None, cx));
    listed(&mut w);
    w
}

fn listed(w: &mut Win) {
    w.tick_until("the finished downloads are listed", |w| w.drawn("space-row-0"));
    w.frames(2);
}

fn names(w: &mut Win) -> Vec<String> {
    w.read(|m| m.snap.as_ref().unwrap().torrents.iter().map(|t| t.name.clone()).collect())
}

fn question(w: &mut Win) -> Option<(String, String)> {
    w.read(|m| m.win.confirm.as_ref().map(|c| (c.title.clone(), c.text.replace('\u{a0}', " "))))
}

#[gpui_kit::test]
fn nothing_goes_without_a_tick_and_an_answer(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = space(cx, look);
        let before = names(&mut w);
        w.click_at("space-go");
        assert!(question(&mut w).is_none(), "{look:?}: nothing is ticked at first");
        // The three biggest: one alone, then a stretch to the third.
        w.click_at("space-row-0");
        let third = w.cx.debug_bounds("space-row-2").unwrap().center();
        w.cx.simulate_click(third, Modifiers::shift());
        w.click_at("space-row-1");
        w.click_at("space-go");
        let (title, text) = question(&mut w).expect("one question first");
        assert_eq!(title, "Delete 2 torrents with files?", "{look:?}");
        assert!(text.contains("93.1 GB") && text.contains("can't be restored"), "{text}");
        assert!(text.contains("1 of them is from a private tracker"), "{text}");
        assert!(w.read(|m| m.win.confirm.as_ref().unwrap().danger));
        w.keys("escape");
        assert!(w.read(|m| m.space_open), "{look:?}: Esc takes the question first");
        assert_eq!(names(&mut w), before, "{look:?}");
        w.click_at("space-go");
        w.click_at("confirm-ok");
        w.tick_until("they are gone", |w| names(w).len() == before.len() - 2);
        let left = names(&mut w);
        assert!(!left.contains(&before[0]) && left.contains(&before[1]), "{look:?}: {left:?}");
        // The download that had no room goes on by itself.
        w.tick_until("the stopped download goes on", |w| {
            w.read(|m| {
                let list = &m.snap.as_ref().unwrap().torrents;
                let t = list.iter().find(|t| t.name.starts_with("Kdenlive")).unwrap();
                t.error.is_none() && t.state != StateName::Error
            })
        });
        assert!(w.read(|m| m.space_open), "{look:?}: it stays for more");
        assert!(w.read(|m| m.toasts.is_empty()), "{look:?}: the window tells what it gave");
        w.keys("escape");
        assert!(!w.read(|m| m.space_open), "{look:?}");
        // Opened again it begins anew.
        w.update_model(|m, cx| m.open_space(None, cx));
        listed(&mut w);
        w.click_at("space-go");
        assert!(question(&mut w).is_none(), "{look:?}");
    }
}

#[gpui_kit::test]
fn the_bin_promises_no_room(cx: &mut TestAppContext) {
    let demo = Arc::new(DemoBackend::without_clock(DemoOptions {
        scenario: Scenario::Full,
        ..Default::default()
    }));
    let mut w = open_on(cx, Look::Tablo, demo.clone(), Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| m.open_space(None, cx));
    listed(&mut w);
    w.update_model(|m, cx| {
        let mut adding = m.snap.as_ref().unwrap().settings.adding.clone();
        adding.remove_mode = RemoveMode::RecycleBin;
        let call = m.backend().set_adding(adding);
        m.act("", call, cx).detach();
    });
    w.wait(|m| m.snap.as_ref().unwrap().settings.adding.remove_mode == RemoveMode::RecycleBin);
    w.click_at("space-row-0");
    w.click_at("space-go");
    let (_, text) = question(&mut w).unwrap();
    assert!(text.contains(if cfg!(windows) { "Recycle Bin" } else { "Trash" }), "{text}");
    assert!(text.contains("once you empty it"), "{text}");
    assert!(!w.read(|m| m.win.confirm.as_ref().unwrap().danger), "it can be put back");
    let n = names(&mut w).len();
    w.click_at("confirm-ok");
    w.tick_until("it is gone", |w| names(w).len() == n - 1);
    w.tick_until("the toast leads to the bin", |w| {
        w.read(|m| m.toasts.iter().any(|t| t.action.is_some() && t.text.contains(": 1")))
    });
    w.frames(3);
    let state = |w: &mut Win| {
        w.read(|m| {
            let list = &m.snap.as_ref().unwrap().torrents;
            list.iter().find(|t| t.name.starts_with("Kdenlive")).unwrap().state
        })
    };
    assert_eq!(state(&mut w), StateName::Error, "the disk is as full as before");
    // Emptied, it has the room: the stopped download goes on.
    demo.empty_bin();
    w.tick_until("it goes on", |w| state(w) != StateName::Error);
}

/// Files another torrent has too cannot be ticked: by the pointer, the keys or a stretch. Air's
/// torrents are not there at all.
#[gpui_kit::test]
fn shared_files_stay(cx: &mut TestAppContext) {
    let mut w = space(cx, Look::Tablo);
    // The keys go on from the row that was pressed, to the end, taking all of them.
    w.click_at("space-row-0");
    w.keys("shift-end");
    w.click_at("space-go");
    let Some((title, _)) = question(&mut w) else {
        panic!("the keys are in the list after a press in it");
    };
    // Eleven finished on D:, one of them Air's as well.
    assert_eq!(title, "Delete 10 torrents with files?");
}

#[gpui_kit::test]
fn every_door_leads_to_it(cx: &mut TestAppContext) {
    // The free space of both status bars.
    for (look, part) in [(Look::Tablo, "sb-free"), (Look::Classic, "cl-sb-free")] {
        let mut w = on(cx, look, Scenario::Full);
        w.tick_until("the free space is said", |w| w.drawn(part));
        w.click_at(part);
        assert!(w.read(|m| m.space_open && m.space_disk.is_none()), "{look:?}");
    }
    // The palette, by the words of the trouble.
    let mut w = on(cx, Look::Tablo, Scenario::Full);
    w.keys("ctrl-p");
    w.type_text("disk full");
    w.keys("enter");
    assert!(w.read(|m| m.space_open && !m.palette_open));
    w.keys("escape");
    // «Что починить»: the download without room asks for its own disk.
    w.update_model(|m, cx| m.open_fixes(true, cx));
    w.frames(2);
    let at = w.read(|m| {
        fixes::of(m).iter().enumerate().find_map(|(i, x)| {
            let j = x.acts.iter().position(|b| b.act == Act::FreeSpace("D:".into()))?;
            Some(format!("fix-{i}-{j}"))
        })
    });
    w.click_at(at.expect("a way out of a full disk").leak());
    assert!(w.read(|m| m.space_open && !m.fixes_open && m.space_disk.as_deref() == Some("D:")));
    // The other disk is a press away, and has its own list.
    listed(&mut w);
    w.click_at("space-disk-1");
    w.click_at("space-row-0");
    w.click_at("space-go");
    assert!(question(&mut w).unwrap().0.contains("MIT 18.01"));
}

/// A torrent opened while the window is up (a second launch, Explorer) asks its questions over it,
/// not behind it; asked from the add dialog, the window lies over that one.
#[gpui_kit::test]
fn the_add_dialog_is_never_behind_it(cx: &mut TestAppContext) {
    use crate::{api::Source, model::Gate};
    let mut w = space(cx, Look::Tablo);
    let gate = |m: &crate::model::AppModel| Gate {
        kind: m.mode,
        source: Some(Source::File("D:\\a.torrent".into())),
    };
    w.update_model(|m, cx| m.open_gate(Some(gate(m)), cx));
    assert!(w.read(|m| m.gate.is_some() && !m.space_open));
    w.update_model(|m, cx| m.open_space(Some("F:".into()), cx));
    w.tick_until("the disk asked about is there, empty", |w| w.drawn("space-disk-2"));
    assert!(!w.drawn("space-row-0"));
    w.keys("escape");
    assert!(w.read(|m| m.gate.is_some() && !m.space_open), "Esc comes back to the add dialog");
}

/// Thousands of finished downloads: the rows in sight are drawn, and one of the list's end comes
/// with the End key.
#[gpui_kit::test]
fn a_list_of_thousands_draws_what_is_in_sight(cx: &mut TestAppContext) {
    let demo = Arc::new(DemoBackend::without_clock(DemoOptions {
        scenario: Scenario::Plain,
        ..Default::default()
    }));
    demo.many_finished(5000);
    let mut w = open_on(cx, Look::Tablo, demo, Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| m.open_space(None, cx));
    listed(&mut w);
    assert!(!w.drawn("space-row-30"));
    w.click_at("space-row-0");
    w.keys("end");
    w.frames(2);
    assert!(w.drawn("space-row-5002") && !w.drawn("space-row-0"));
    w.keys("space");
    w.click_at("space-go");
    assert_eq!(question(&mut w).unwrap().0, "Delete 2 torrents with files?");
}

// ---- the column beside a list with nothing selected ----------------------------------------------

/// The choice of what comes after the queue stands once: in its tile, or in the column when the row
/// of tiles is too narrow for that tile or it is hidden.
#[gpui_kit::test]
fn the_column_does_not_repeat_the_tile_beside_it(cx: &mut TestAppContext) {
    use crate::layout::Tile;
    let mut w = on(cx, Look::Tablo, Scenario::Plain);
    w.update_model(|m, cx| m.select(None, cx));
    let both = |w: &mut Win| (w.drawn("hero-after"), w.drawn("side-after"));
    for (width, height) in [(1200., 820.), (960., 820.), (960., 640.)] {
        w.cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height)));
        w.frames(3);
        assert_eq!(both(&mut w), (true, false), "{width}x{height}");
    }
    w.update_model(|m, cx| m.edit_layout(|l| l.tablo.toggle_tile(Tile::Queue), cx));
    w.frames(3);
    assert_eq!(both(&mut w), (false, true), "its tile is hidden");
    // The rules of the queue are a press away.
    w.cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(820.)));
    w.frames(3);
    w.click_at("side-rules");
    assert!(w.read(|m| m.settings_open));
    w.tick_until("the row is in sight", |w| w.drawn("set-num-Downloads"));
}

#[gpui_kit::test]
fn the_first_screen_has_no_empty_column(cx: &mut TestAppContext) {
    let mut w = on(cx, Look::Tablo, Scenario::Empty);
    assert!(!w.drawn("side-rules"), "nothing to tell of yet");
    let mut w = on(cx, Look::Tablo, Scenario::Plain);
    w.update_model(|m, cx| m.select(None, cx));
    assert!(w.drawn("side-rules") && w.drawn("side-done-0"));
}

// ---- the two bars ----------------------------------------------------------------------------------

/// The status bar says the speeds only where no tile does.
#[gpui_kit::test]
fn the_speeds_are_said_once(cx: &mut TestAppContext) {
    let mut w = on(cx, Look::Tablo, Scenario::Plain);
    w.tick_until("the bar has its numbers", |w| w.drawn("sb-free"));
    assert!(!w.drawn("sb-down"), "the tiles say them");
    w.update_model(|m, cx| m.open_stats(cx));
    w.frames(2);
    assert!(w.drawn("sb-down"), "Statistics has no tiles");
    w.update_model(|m, cx| m.close_stats(cx));
    w.update_model(|m, cx| m.edit_layout(|l| l.tablo.hero = false, cx));
    w.frames(2);
    assert!(w.drawn("sb-down"), "the row of tiles is hidden");
}

/// A press beside Settings used to change the whole look. The theme has its key and its page.
#[gpui_kit::test]
fn no_careless_press_changes_the_look(cx: &mut TestAppContext) {
    let mut w = on(cx, Look::Tablo, Scenario::Plain);
    assert!(!w.drawn("tb-theme"));
    let theme = w.read(|m| m.prefs.theme);
    w.keys("ctrl-shift-t");
    assert_ne!(w.read(|m| m.prefs.theme), theme);
}
