//! Issue #36: the tracker column in Classic and in Tablo's table, sorted with the broken first.
//! Issue #28: «Заменить адрес трекера» for many torrents at once.

use super::*;
use crate::{layout::Column, model::ViewMode};

/// Both tables show the tracker column, Classic's sorted by it.
fn with_the_column() -> Prefs {
    let mut prefs = Prefs::default();
    prefs.layout.classic.hidden.retain(|c| *c != Column::TrackerStatus);
    // Beside the state, in sight without scrolling the table sideways.
    let cols = &mut prefs.layout.classic.columns;
    cols.retain(|c| *c != Column::TrackerStatus);
    let at = cols.iter().position(|c| *c == Column::Status).unwrap() + 1;
    cols.insert(at, Column::TrackerStatus);
    prefs.layout.classic.sort = (Column::TrackerStatus, false);
    prefs.layout.tablo.table.hidden.retain(|c| *c != Column::TrackerStatus);
    prefs.layout.tablo.view = ViewMode::Table;
    prefs
}

fn cell(hash: &str) -> &'static str {
    Box::leak(format!("tracker-status-{hash}").into_boxed_str())
}

/// The torrent none of whose trackers answers (`--scenario trackers`).
fn broken(w: &mut Win) -> String {
    w.read(|m| {
        let s = m.snap.as_ref().unwrap();
        s.torrents
            .iter()
            .find(|t| t.trackers.iter().any(|x| x.host == "plab.example"))
            .map(|t| t.info_hash.clone())
            .unwrap()
    })
}

#[gpui_kit::test]
fn the_tracker_column_shows_in_both_looks(cx: &mut TestAppContext) {
    for look in [Look::Classic, Look::Tablo] {
        let mut w = open_with(cx, look, Scenario::Trackers, with_the_column(), StartOptions::default());
        let bad = broken(&mut w);
        let summary = w.read(|m| {
            let t = m.torrent(&bad).unwrap();
            crate::present::tracker_status(t).1
        });
        assert!(summary.starts_with("Not working") || summary.starts_with("Не работает"), "{summary}");
        w.frames(2);
        // Classic is sorted by it: the broken one is in sight at the top.
        if look == Look::Classic {
            let sel = cell(&bad);
            w.tick_until("the broken torrent's tracker cell", |w| w.drawn(sel));
        }
        let hashes: Vec<String> =
            w.read(|m| m.snap.as_ref().unwrap().torrents.iter().map(|t| t.info_hash.clone()).collect());
        let shown = hashes.iter().filter(|h| w.drawn(cell(h))).count();
        assert!(shown > 3, "{look:?}: {shown} tracker cells");
    }
}

#[gpui_kit::test]
fn replacing_the_start_of_tracker_addresses_counts_what_changed(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    let private: Vec<String> = w.read(|m| {
        let s = m.snap.as_ref().unwrap();
        s.torrents
            .iter()
            .filter(|t| t.trackers.iter().any(|x| x.host == "bt.example.org"))
            .map(|t| t.info_hash.clone())
            .collect()
    });
    assert!(private.len() > 1);
    w.update_model(|m, cx| m.ask_replace_trackers(Some(private.clone()), cx));
    assert!(w.drawn("rt-go"));
    let from = w.find(&["http://tracker.example"]);
    let to = w.find(&["https://tracker.example"]);
    assert!(from.focused(&mut w.cx), "the old start takes the keys at once");
    w.type_text("http://bt.example.org");
    w.click(&to);
    // Without a scheme it is no address: the dialog says so and keeps what was typed.
    w.type_text("bt.example.org");
    w.click_at("rt-go");
    assert!(w.read(|m| m.replacing_trackers.is_some()));
    assert_eq!(to.value(&mut w.cx), "bt.example.org");
    w.click(&to);
    w.keys("ctrl-a");
    w.type_text("https://bt.example.org");
    w.keys("enter");
    w.wait(|m| m.replacing_trackers.is_none());
    let said: Vec<String> = w.read(|m| m.toasts.iter().map(|t| t.text.clone()).collect());
    let n = private.len();
    assert!(
        said.iter().any(|t| t.contains(&format!("{n} torrents")) || t.contains(&format!("раздач: {n}"))),
        "{said:?}"
    );
    // Nothing starts with it any more: the dialog stays open and says why.
    w.update_model(|m, cx| m.ask_replace_trackers(Some(private.clone()), cx));
    let from = w.find(&["http://tracker.example"]);
    w.click(&from);
    w.type_text("udp://nothing.example");
    let to = w.find(&["https://tracker.example"]);
    w.click(&to);
    w.type_text("udp://other.example");
    w.click_at("rt-go");
    w.settle();
    assert!(w.read(|m| m.replacing_trackers.is_some()));
    w.keys("escape");
    assert!(w.read(|m| m.replacing_trackers.is_none()));
}

/// «Add an HTTP source…» under the trackers opens the HTTP sources in both looks.
#[gpui_kit::test]
fn the_first_http_source_is_a_click_from_the_trackers(cx: &mut TestAppContext) {
    use crate::model::{DetailsTab, PaneTab};
    for look in [Look::Classic, Look::Tablo] {
        let mut w = open_with(cx, look, Scenario::Normal, Prefs::default(), StartOptions::default());
        let bare = w.read(|m| {
            let s = m.snap.as_ref().unwrap();
            let t = s.torrents.iter().find(|t| t.kind == Kind::Intake && t.web_seeds == 0);
            t.map(|t| t.info_hash.clone()).unwrap()
        });
        w.update_model(|m, cx| {
            m.set_mode(Kind::Intake, cx);
            m.open_details(Some(bare), Some(DetailsTab::Trackers), cx);
        });
        w.tick_until("the way to the sources", |w| w.drawn("dt-first-source"));
        // It stands under the list: the details are rolled to their end.
        let vh = w.cx.update(|window, _| window.viewport_size().height);
        let x = w.cx.debug_bounds("dt-first-source").unwrap().center().x;
        for _ in 0..3 {
            w.cx.simulate_event(gpui_kit::ScrollEvent {
                position: gpui_kit::point(x, vh - px(140.)),
                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-2000.))),
                modifiers: Modifiers::none(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                source: gpui_kit::ScrollSource::Pointer,
            });
            w.frames(2);
        }
        w.click_at("dt-first-source");
        assert!(
            w.read(|m| match look {
                Look::Classic => m.pane_tab == PaneTab::Sources,
                Look::Tablo => m.panel_tab == DetailsTab::Sources,
            }),
            "{look:?}"
        );
    }
}

/// Issue #56: Classic's wide pane has the trackers as a table with the seeds and the peers in
/// columns of their own; a press on a column's name orders them, and that is kept. A narrow pane and
/// Tablo have the line under the name.
#[gpui_kit::test]
fn classics_trackers_are_a_table_that_sorts(cx: &mut TestAppContext) {
    use crate::{
        layout::{PaneDock, TrackerKey, TrackerOrder},
        model::DetailsTab,
    };
    let start = StartOptions::default;
    let mut w = open_with(cx, Look::Classic, Scenario::Trackers, Prefs::default(), start());
    let many = |w: &mut Win| {
        let hash = w.read(|m| {
            let s = m.snap.as_ref().unwrap();
            s.torrents.iter().find(|t| t.trackers.len() == 5).map(|t| t.info_hash.clone()).unwrap()
        });
        w.update_model(|m, cx| m.open_details(Some(hash), Some(DetailsTab::Trackers), cx));
        w.frames(3);
    };
    many(&mut w);
    assert!(w.drawn("dt-verdict") && w.drawn("dt-announce") && w.drawn("dt-new-trackers"));
    let top = |w: &mut Win, i: usize| {
        let sel: &'static str = format!("dt-tr-row-{i}").leak();
        w.cx.debug_bounds(sel).expect("a row").top()
    };
    // By name at first: bt4, open, moeking, opentrackr, torrent.eu.
    let rows = |w: &mut Win| {
        let mut all: Vec<usize> = (0..5).collect();
        all.sort_by_key(|i| top(w, *i));
        all
    };
    assert_eq!(rows(&mut w), [0, 1, 2, 3, 4]);
    w.click_at("dt-tr-th-Seeds");
    w.frames(1);
    // The most first; the one that reports none and the one that fails after those.
    assert_eq!(rows(&mut w), [3, 1, 4, 0, 2]);
    w.click_at("dt-tr-th-Seeds");
    w.frames(1);
    assert_eq!(rows(&mut w), [4, 1, 3, 0, 2]);
    let kept = TrackerOrder { by: TrackerKey::Seeds, turned: true };
    assert_eq!(w.read(|m| m.prefs.layout.trackers), kept);
    // The numbers end where their column's name does.
    let right = |w: &mut Win, sel: &'static str| w.cx.debug_bounds(sel).unwrap().right();
    assert_eq!(right(&mut w, "dt-tr-seeds-3"), right(&mut w, "dt-tr-th-Seeds"));
    assert_eq!(right(&mut w, "dt-tr-peers-3"), right(&mut w, "dt-tr-th-Peers"));
    w.click_at("dt-tr-th-Status");
    w.frames(1);
    assert_eq!(rows(&mut w)[..2], [2, 4], "the broken first, then the one asked now");

    // Beside the table of torrents there is no room for it.
    w.update_model(|m, cx| m.edit_layout(|l| l.classic.pane = PaneDock::Right, cx));
    w.frames(3);
    assert!(w.drawn("dt-verdict") && !w.drawn("dt-tr-th-Seeds") && w.drawn("dt-tr-line-0"));

    let mut w = open_with(cx, Look::Tablo, Scenario::Trackers, Prefs::default(), start());
    many(&mut w);
    assert!(w.drawn("dt-verdict") && !w.drawn("dt-tr-th-Seeds") && w.drawn("dt-tr-line-0"));
}
