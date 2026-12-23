//! Issue #46: a link to a file that is no torrent goes through the add dialog into the list, and
//! there it has the commands that mean something for it and no others.

use gpui_kit::TestAppContext;

use super::{Win, open_with};
use crate::{
    api::{PauseReason, StateName, Torrent, demo::Scenario},
    model::StartOptions,
    prefs::{Look, Prefs},
    views::list::menu::{Pick, RowAct, row_menu},
};

const FILE: &str = "https://download.example.com/releases/studio%20setup.zip?key=1";

fn demo(cx: &mut TestAppContext, look: Look) -> Win {
    open_with(cx, look, Scenario::Links, Prefs::default(), StartOptions::default())
}

fn named(w: &mut Win, name: &'static str) -> Torrent {
    w.read(move |m| {
        let all = &m.snap.as_ref().unwrap().torrents;
        all.iter().find(|t| t.name.starts_with(name)).cloned()
    })
    .unwrap_or_else(|| panic!("no {name} in the list"))
}

fn select(w: &mut Win, t: &Torrent) {
    let h = t.info_hash.clone();
    w.update_model(|m, cx| m.select(Some(h), cx));
    w.frames(2);
}

fn acts(t: &Torrent) -> Vec<RowAct> {
    let picks = row_menu(t, t.kind).into_iter().filter_map(|e| match e.item()?.pick {
        Pick::Row(act) => Some(act),
        _ => None,
    });
    picks.collect()
}

/// Pasted, looked at, downloaded; the same link again leads to the row that is there.
#[gpui_kit::test]
fn a_pasted_link_to_a_file_is_downloaded(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = demo(cx, look);
        w.clip(FILE);
        w.keys("ctrl-v");
        w.frames(2);
        w.keys("enter");
        assert!(w.read(|m| m.gate.is_some()), "nothing goes before the address has answered");
        w.tick_until("the folder can be chosen", |w| w.drawn("g-more"));
        w.tick_until("it is known", |w| {
            w.keys("enter");
            w.read(|m| m.gate.is_none())
        });
        w.tick_until("it is in the list", |w| {
            w.read(|m| m.snap.as_ref().unwrap().torrents.iter().any(|t| t.name.contains("setup.zip")))
        });
        let t = named(&mut w, "studio");
        assert_eq!(t.direct.as_ref().map(|d| d.host.as_str()), Some("download.example.com"));
        w.clip(FILE);
        w.keys("ctrl-v");
        w.tick_until("the dialog leads to it", |w| {
            w.keys("enter");
            w.read(|m| m.gate.is_none())
        });
        let same = w.read(|m| m.snap.as_ref().unwrap().torrents.iter().filter(|t| t.name.contains("setup.zip")).count());
        assert_eq!(same, 1);
    }
}

/// What it has no use for is not in its menu, and by its key it is told so.
#[gpui_kit::test]
fn a_file_has_only_the_commands_that_fit_it(cx: &mut TestAppContext) {
    let mut w = demo(cx, Look::Tablo);
    let running = named(&mut w, "ubuntu-26");
    let has = acts(&running);
    for act in [RowAct::Pause, RowAct::OpenFolder, RowAct::CopyMagnet, RowAct::Edit, RowAct::Remove] {
        assert!(has.contains(&act), "{act:?}");
    }
    for act in [RowAct::Check, RowAct::MoveFiles, RowAct::MoreMenu, RowAct::QueueMenu] {
        assert!(!has.contains(&act), "{act:?}");
    }
    let done = named(&mut w, "field-guide");
    assert!(!acts(&done).iter().any(|a| matches!(a, RowAct::Pause | RowAct::Resume)), "it is here");

    select(&mut w, &running);
    let toasts = w.read(|m| m.toasts.len());
    w.keys("ctrl-shift-r");
    assert_eq!(w.read(|m| m.toasts.len()), toasts + 1, "a check is for torrents, and says so");
    assert_eq!(named(&mut w, "ubuntu-26").state, StateName::Downloading);
}

/// Pause and going on, and another try after an error, from the wide button of the panel.
#[gpui_kit::test]
fn a_file_is_paused_resumed_and_tried_again(cx: &mut TestAppContext) {
    let mut w = demo(cx, Look::Tablo);
    w.cx.simulate_resize(gpui_kit::size(gpui_kit::px(1300.), gpui_kit::px(900.)));
    let t = named(&mut w, "ubuntu-26");
    select(&mut w, &t);
    w.click_at("panel-pause");
    w.tick_until("it stands", |w| {
        let t = named(w, "ubuntu-26");
        t.state == StateName::Paused && t.pause_reason == Some(PauseReason::Manual)
    });
    w.click_at("panel-pause");
    w.tick_until("it goes on", |w| named(w, "ubuntu-26").state == StateName::Downloading);

    let t = named(&mut w, "old-drivers");
    select(&mut w, &t);
    assert!(w.drawn("file-trouble"));
    w.click_at("panel-mend");
    w.tick_until("it is asked again", |w| named(w, "old-drivers").state != StateName::Error);
}
