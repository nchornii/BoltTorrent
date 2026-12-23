//! Round 14: the badge of what is wrong and the list «Что починить», and the two halves files
//! are dropped on.

use std::path::PathBuf;

use gpui_kit::{ExternalPaths, FileDropEvent, Modifiers, Pixels, Point, TestAppContext, point, px};

use super::{Win, open, open_with};
use crate::{
    api::{Kind, Source, StateName, demo::Scenario},
    model::{AppModel, Gate, StartOptions},
    prefs::{Look, Prefs},
    views::fixes::{self, Act},
};

fn troubled(cx: &mut TestAppContext, look: Look) -> Win {
    let mut w = open_with(
        cx,
        look,
        Scenario::Troubles,
        Prefs::default(),
        StartOptions::default(),
    );
    // The journal comes a moment after the first snapshot.
    w.wait(|m| !m.events.is_empty());
    w.frames(2);
    w
}

/// The button of the list that does `what`, as it is drawn ("fix-2-0").
fn button(w: &mut Win, what: impl Fn(&Act) -> bool) -> &'static str {
    let at = w.read(|m| {
        fixes::of(m).iter().enumerate().find_map(|(i, x)| {
            let j = x.acts.iter().position(|b| what(&b.act))?;
            Some(format!("fix-{i}-{j}"))
        })
    });
    Box::leak(at.expect("the list has such a button").into_boxed_str())
}

fn keys(m: &AppModel) -> Vec<String> {
    fixes::of(m).into_iter().map(|x| x.key).collect()
}

/// The window takes a snapshot a second at most, and the demo without its clock sends one only
/// when something is asked of it: waits out the second and asks.
fn next_snapshot(w: &mut Win) {
    std::thread::sleep(std::time::Duration::from_millis(1100));
    w.update_model(|m, cx| {
        let any = m.snap.as_ref().unwrap().torrents[0].info_hash.clone();
        crate::trouble::ask_again(m, vec![any], cx);
    });
}

#[gpui_kit::test]
fn the_badge_opens_the_list_in_both_looks(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = troubled(cx, look);
        assert_eq!(
            w.read(fixes::tally),
            (5, true),
            "{look:?}: {:?}",
            w.read(keys)
        );
        assert!(!w.drawn("fixes"));
        w.click_at("fix-badge");
        assert!(w.drawn("fixes"), "{look:?}");
        let vp = w.cx.update(|window, _| window.viewport_size());
        let card = w.cx.debug_bounds("fixes").unwrap();
        let badge = w.cx.debug_bounds("fix-badge").unwrap();
        assert!(
            card.left() >= px(8.)
                && card.right() <= vp.width - px(8.)
                && card.top() >= px(0.)
                && card.bottom() <= vp.height,
            "{look:?}: {card:?}"
        );
        match look {
            Look::Tablo => assert!(card.top() >= badge.bottom()),
            Look::Classic => assert!(card.bottom() <= badge.top()),
        }
        // The same press closes it, and does not open it again.
        w.click_at("fix-badge");
        assert!(!w.drawn("fixes"), "{look:?}: the badge closes it");
        w.click_at("fix-badge");
        assert!(w.drawn("fixes"));
        w.keys("escape");
        assert!(!w.drawn("fixes"), "{look:?}: Esc closes it");
        // Beside it.
        w.click_at("fix-badge");
        let beside = match look {
            Look::Tablo => point(px(200.), px(300.)),
            Look::Classic => point(px(700.), px(300.)),
        };
        w.cx.simulate_click(beside, Modifiers::none());
        w.settle();
        assert!(!w.drawn("fixes"), "{look:?}: a press beside it closes it");
        // Over Statistics too.
        w.update_model(|m, cx| m.open_stats(cx));
        w.click_at("fix-badge");
        assert!(w.drawn("fixes"), "{look:?}: over Statistics");
    }
}

#[gpui_kit::test]
fn the_list_is_gone_through_by_keys(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = troubled(cx, look);
        w.tab_to("fix-badge");
        w.press("enter");
        assert!(w.drawn("fixes"), "{look:?}: Enter opens it");
        let first = button(&mut w, |a| *a == Act::RestorePort(Kind::Air));
        w.tab_to(first);
        w.press("enter");
        w.wait(|m| !keys(m).contains(&"air-port".to_owned()));
        assert!(w.drawn("fixes"), "{look:?}: the rest is still there");
        w.press("escape");
        assert!(!w.drawn("fixes"), "{look:?}");
    }
}

#[gpui_kit::test]
fn what_is_mended_leaves_the_list(cx: &mut TestAppContext) {
    let mut w = troubled(cx, Look::Tablo);
    w.click_at("fix-badge");
    // The dead tracker leaves every torrent that has it.
    let b = button(
        &mut w,
        |a| matches!(a, Act::RemoveTracker(h, _) if h == "bt3.example.org"),
    );
    w.click_at(b);
    w.wait(|m| m.toasts.iter().any(|t| t.text.contains("bt3.example.org")));
    next_snapshot(&mut w);
    w.wait(|m| !keys(m).iter().any(|k| k.contains("bt3.example.org")));
    // The files that do not match are checked again.
    let b = button(&mut w, |a| matches!(a, Act::Check(_)));
    w.click_at(b);
    next_snapshot(&mut w);
    w.wait(|m| {
        let snap = m.snap.as_ref().unwrap();
        !snap
            .torrents
            .iter()
            .any(|t| t.kind == Kind::Air && t.state == StateName::Error)
    });
    assert!(w.drawn("fixes"));
    assert_eq!(w.read(fixes::tally).0, 3, "{:?}", w.read(keys));
}

#[gpui_kit::test]
fn a_line_leads_to_its_torrent(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = troubled(cx, look);
        w.update_model(|m, cx| {
            m.edit_tabs(|t| t.merged = false, cx);
            m.set_mode(Kind::Air, cx);
        });
        w.click_at("fix-badge");
        let (i, hash) = w.read(|m| {
            let all = fixes::of(m);
            let i = all.iter().position(|x| x.net == Kind::Intake).unwrap();
            (i, all[i].hash.clone().unwrap())
        });
        w.click_at(Box::leak(format!("fix-line-{i}").into_boxed_str()));
        assert!(!w.drawn("fixes"));
        assert_eq!(w.read(|m| m.mode), Kind::Intake, "{look:?}");
        assert_eq!(
            w.read(|m| m.selected.get(Kind::Intake).clone()),
            Some(hash),
            "{look:?}"
        );
    }
}

/// The fewest troubles Normal has: the badge goes with the last one.
#[gpui_kit::test]
fn the_badge_goes_with_the_last_trouble(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.frames(2);
        assert_eq!(w.read(fixes::tally), (1, true), "{:?}", w.read(keys));
        w.click_at("fix-badge");
        let b = button(&mut w, |a| matches!(a, Act::Check(_)));
        w.click_at(b);
        w.wait(|m| fixes::of(m).is_empty());
        w.frames(1);
        assert!(!w.drawn("fixes"), "{look:?}");
        assert!(!w.drawn("fix-badge"), "{look:?}");
        assert!(!w.read(|m| m.fixes_open));
    }
}

impl Win {
    fn drag_in(&mut self, path: &str, at: Point<Pixels>) {
        self.cx.simulate_event(FileDropEvent::Entered {
            position: at,
            paths: ExternalPaths([PathBuf::from(path)].into_iter().collect()),
        });
        self.settle();
    }

    fn drag_to(&mut self, at: Point<Pixels>) {
        self.cx
            .simulate_event(FileDropEvent::Pending { position: at });
        self.settle();
    }

    fn let_go(&mut self, at: Point<Pixels>) {
        self.drag_to(at);
        self.cx
            .simulate_event(FileDropEvent::Submit { position: at });
        self.settle();
    }
}

const TORRENT: &str = "D:\\new\\ubuntu.torrent";

fn left() -> Point<Pixels> {
    point(px(300.), px(400.))
}

fn right() -> Point<Pixels> {
    point(px(900.), px(400.))
}

#[gpui_kit::test]
fn a_torrent_goes_to_the_half_it_is_dropped_on(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        // Whatever tab is open.
        for (at, kind, tab) in [
            (left(), Kind::Intake, Kind::Air),
            (right(), Kind::Air, Kind::Intake),
            // The title bar belongs to the half under it.
            (point(px(300.), px(10.)), Kind::Intake, Kind::Air),
        ] {
            let mut w = open(cx, look);
            w.update_model(|m, cx| m.set_mode(tab, cx));
            w.drag_in(TORRENT, point(px(600.), px(300.)));
            assert!(w.drawn("drop-left") && w.drawn("drop-right"), "{look:?}");
            w.let_go(at);
            assert!(!w.drawn("drop-left"), "{look:?}: gone once let go");
            let gate = w.read(|m| m.gate.as_ref().map(|g| (g.kind, g.source.clone())));
            assert_eq!(
                gate,
                Some((kind, Some(Source::File(TORRENT.into())))),
                "{look:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn a_folder_is_only_seeded(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir();
    let dir = dir.to_string_lossy();
    let dir = dir.trim_end_matches(['\\', '/']);
    let name = dir.rsplit(['\\', '/']).next().unwrap().to_owned();
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.drag_in(dir, left());
        w.let_go(left());
        assert!(
            w.read(|m| m.gate.is_none() && !m.create_open),
            "{look:?}: nothing opens"
        );
        assert_eq!(w.read(|m| m.toasts.len()), 1, "{look:?}: it says why");

        // A window without that toast, which lies over the dialog's corner.
        let mut w = open(cx, look);
        w.drag_in(dir, left());
        w.let_go(right());
        assert!(w.read(|m| m.create_open && m.gate.is_none()), "{look:?}");
        // The folder is chosen and it is to be seeded: nothing more to fill in.
        w.click_at("cr-go");
        assert!(w.cx.did_prompt_for_new_path(), "{look:?}");
        w.cx.simulate_new_path_selection(|_| Some(PathBuf::from("D:\\x.torrent")));
        let want = name.clone();
        w.wait(move |m| {
            m.snap
                .as_ref()
                .is_some_and(|s| s.torrents.iter().any(|t| t.name == want))
        });
    }
}

#[gpui_kit::test]
fn the_halves_go_when_the_files_leave(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.drag_in(TORRENT, left());
    assert!(w.drawn("drop-left"));
    w.cx.simulate_event(FileDropEvent::Exited);
    w.settle();
    assert!(!w.drawn("drop-left"));
    assert!(w.read(|m| m.gate.is_none()));
}

/// The add dialog that waits for a .torrent takes the one dropped on it, and the next one joins it.
/// The halves do not come over it, only the area that says so.
#[gpui_kit::test]
fn an_open_dialog_keeps_its_own_drop(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.open_gate(
            Some(Gate {
                kind: Kind::Intake,
                source: None,
            }),
            cx,
        )
    });
    w.drag_in(TORRENT, right());
    assert!(!w.drawn("drop-left") && w.drawn("drop-whole"));
    w.let_go(right());
    assert!(!w.drawn("drop-whole"));
    assert_eq!(
        w.read(|m| m.gate.as_ref().map(|g| g.kind)),
        Some(Kind::Intake)
    );
    assert!(w.read(|m| m.inbox.is_empty()), "the dialog took it");
    w.drag_in("D:\\second.torrent", right());
    w.let_go(right());
    assert_eq!(w.read(|m| m.inbox.len()), 1, "the second joins it");
}

/// «Создать .torrent» takes a folder dropped on it, the add dialog says it cannot, and a dialog
/// about something else shows nothing.
#[gpui_kit::test]
fn a_folder_dropped_on_a_dialog(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir();
    let dir = dir.to_string_lossy();
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_create(true, cx));
    w.drag_in(&dir, left());
    assert!(w.drawn("drop-whole"));
    w.let_go(left());
    assert!(w.read(|m| m.create_open && m.toasts.is_empty()));
    w.keys("enter");
    // Air is on in this window: it opens for a tracker, and Enter went on to the place to save.
    assert!(w.cx.did_prompt_for_new_path(), "the folder was taken");

    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_gate(Some(Gate { kind: Kind::Intake, source: None }), cx));
    w.drag_in(&dir, left());
    assert!(w.drawn("drop-whole"));
    w.let_go(left());
    assert!(w.read(|m| !m.create_open && m.gate.is_some() && m.toasts.len() == 1));

    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, None, cx));
    w.drag_in(&dir, left());
    assert!(!w.drawn("drop-whole") && !w.drawn("drop-left"));
}
