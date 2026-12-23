//! The pages opened now and then: the month's summary and its picture, the journal, the report of
//! the program's log, «Что починить», the page of another computer.

use gpui_kit::{ClipboardEntry, ImageFormat, TestAppContext};

use super::{Win, open_with};
use crate::{
    api::{EventKind, demo::Scenario},
    model::StartOptions,
    prefs::{Flow, Look, Prefs},
};

fn on(cx: &mut TestAppContext, look: Look, scenario: Scenario) -> Win {
    open_with(cx, look, scenario, Prefs::default(), StartOptions::default())
}

// ---- «Итоги месяца» -----------------------------------------------------------------------------

/// The picture that was copied: its format and its size.
fn copied_picture(w: &mut Win) -> Option<(ImageFormat, u32, u32)> {
    let item = w.cx.read_from_clipboard()?;
    item.entries().iter().find_map(|e| match e {
        ClipboardEntry::Image(i) => {
            // IHDR stands first in every PNG: the width and the height, big end first.
            let n = |at: usize| u32::from_be_bytes(i.bytes[at..at + 4].try_into().unwrap());
            Some((i.format, n(16), n(20)))
        }
        _ => None,
    })
}

#[gpui_kit::test]
fn a_month_is_told_and_its_picture_copied(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = on(cx, look, Scenario::Normal);
        w.update_model(|m, cx| m.open_stats(cx));
        w.frames(3);
        for id in ["stats-month-card", "stats-month-picture", "stats-best", "stats-best-0"] {
            assert!(w.drawn(id), "{look:?}: {id}");
        }
        w.scroll_to("stats-month-picture");
        w.click_at("stats-month-picture");
        w.tick_until("the picture is there", |w| w.drawn("month-picture"));
        let month = w.read(|m| m.month_picture).expect("the last month that is over");
        assert!(month < first_of_month());
        // The name is a tick away, and off.
        assert!(w.drawn("month-named"));
        w.click_at("month-copy");
        w.frames(2);
        assert_eq!(copied_picture(&mut w), Some((ImageFormat::Png, 1200, 630)), "{look:?}");
        w.keys("escape");
        w.frames(2);
        assert!(w.read(|m| m.month_picture.is_none() && m.stats_open), "Esc closes the dialog alone");
        // One direction tells of itself only.
        w.update_model(|m, cx| m.edit_stats(|s| s.flow = Flow::Up, cx));
        w.frames(2);
        assert!(!w.drawn("stats-month-card") && w.drawn("stats-pace"));
        w.update_model(|m, cx| m.edit_stats(|s| s.flow = Flow::All, cx));
    }
}

fn first_of_month() -> chrono::NaiveDate {
    chrono::Datelike::with_day(&crate::clock::local().date_naive(), 1).unwrap()
}

/// The months stand in a menu; Esc closes the menu and leaves the page as it was.
#[gpui_kit::test]
fn another_month_is_picked_from_the_menu(cx: &mut TestAppContext) {
    let mut w = on(cx, Look::Tablo, Scenario::Normal);
    w.update_model(|m, cx| m.open_stats(cx));
    w.frames(3);
    w.scroll_to("stats-month");
    w.click_at("stats-month");
    w.frames(2);
    assert!(w.drawn("stats-months"));
    w.keys("escape");
    w.frames(2);
    assert!(!w.drawn("stats-months") && w.read(|m| m.stats_open));
    w.click_at("stats-month");
    w.frames(2);
    // The newest first: the month that goes on, then the one shown, then the one before.
    w.keys("up");
    w.keys("enter");
    w.frames(2);
    assert!(!w.drawn("stats-months"));
    w.click_at("stats-month-picture");
    w.frames(2);
    assert!(w.read(|m| m.month_picture).is_some());
}

/// A torrent of the list of the best opens in the list; the categories have their own rows.
#[gpui_kit::test]
fn the_best_torrent_opens_from_statistics(cx: &mut TestAppContext) {
    let mut w = on(cx, Look::Tablo, Scenario::Normal);
    w.update_model(|m, cx| m.open_stats(cx));
    w.frames(3);
    w.scroll_to("stats-best-0");
    w.click_at("stats-by-1");
    w.frames(2);
    w.click_at("stats-best-0");
    assert!(w.read(|m| m.stats_open), "a category leads nowhere");
    w.click_at("stats-by-0");
    w.frames(2);
    w.click_at("stats-best-0");
    w.frames(2);
    assert!(w.read(|m| !m.stats_open && m.selected.get(m.mode).is_some()));
}

// ---- the journal --------------------------------------------------------------------------------

/// The journal's page over the window with troubles of every kind.
fn journal(cx: &mut TestAppContext) -> Win {
    let mut w = on(cx, Look::Tablo, Scenario::Troubles);
    w.wait(|m| m.events.len() > 1);
    w.update_model(|m, cx| m.open_events(cx));
    w.frames(3);
    w
}

/// The row that stands for several torrents (a tracker that failed for all of them).
const ROWS: [(&str, &str); 14] = [
    ("ev-times-0", "ev-0-0"),
    ("ev-times-1", "ev-1-0"),
    ("ev-times-2", "ev-2-0"),
    ("ev-times-3", "ev-3-0"),
    ("ev-times-4", "ev-4-0"),
    ("ev-times-5", "ev-5-0"),
    ("ev-times-6", "ev-6-0"),
    ("ev-times-7", "ev-7-0"),
    ("ev-times-8", "ev-8-0"),
    ("ev-times-9", "ev-9-0"),
    ("ev-times-10", "ev-10-0"),
    ("ev-times-11", "ev-11-0"),
    ("ev-times-12", "ev-12-0"),
    ("ev-times-13", "ev-13-0"),
];

#[gpui_kit::test]
fn an_entry_of_the_journal_leads_to_its_torrent(cx: &mut TestAppContext) {
    let mut w = journal(cx);
    // The newest entry is about one torrent.
    let hash = w.read(|m| m.events[0].info_hash.clone()).unwrap();
    w.click_at("ev-0");
    w.frames(2);
    assert!(w.read(|m| !m.logs_open), "the journal makes way");
    assert_eq!(w.read(|m| m.selected.get(m.mode).clone()), Some(hash));
}

/// One tracker that failed for four torrents is one line; its number unfolds them, and each leads
/// to its torrent.
#[gpui_kit::test]
fn a_tracker_that_failed_for_many_is_one_line(cx: &mut TestAppContext) {
    let mut w = journal(cx);
    let failed = w.read(|m| m.events.iter().filter(|e| e.kind == EventKind::TrackerError).count());
    assert!(failed > 5, "{failed}");
    w.click_at("es-bad");
    w.frames(2);
    let joined: Vec<_> = ROWS.into_iter().filter(|(times, _)| w.drawn(times)).collect();
    assert_eq!(joined.len(), 2, "the two trackers");
    let (times, first) = joined[0];
    assert!(!w.drawn(first));
    w.click_at(times);
    w.frames(2);
    w.click_at(first);
    w.frames(2);
    assert!(w.read(|m| !m.logs_open && m.selected.get(m.mode).is_some()));
}

/// Clearing under a filter takes what the filter shows and nothing else.
#[gpui_kit::test]
fn clearing_the_errors_leaves_the_rest(cx: &mut TestAppContext) {
    let mut w = journal(cx);
    w.click_at("es-bad");
    w.click_at("events-clear-all");
    w.click_at("confirm-ok");
    let bad = |k: EventKind| {
        matches!(k, EventKind::TrackerError | EventKind::TorrentError | EventKind::AdapterLost)
    };
    w.wait(|m| m.events.iter().filter(|e| bad(e.kind)).all(|e| e.hidden));
    assert!(w.read(|m| m.events.iter().any(|e| e.kind == EventKind::DownloadDone && !e.hidden)));
}

/// The report has the version and the lines, and nobody's names, addresses or folders.
#[gpui_kit::test]
fn the_report_names_nobody(cx: &mut TestAppContext) {
    let mut w = on(cx, Look::Classic, Scenario::Normal);
    w.wait(|m| !m.log_lines.is_empty());
    w.update_model(|m, cx| m.open_logs(true, cx));
    w.frames(2);
    w.click_at("logs-report");
    let text = w.clipboard().expect("it is copied");
    assert!(text.starts_with(&format!("**BoltTorrent {}** on ", env!("CARGO_PKG_VERSION"))), "{text}");
    assert!(text.contains("16 torrents: ") && text.contains("```text\n") && text.contains("Classic look"));
    assert!(text.contains("The files do not match the torrent"), "what went wrong is there");
    let (names, hosts) = w.read(|m| {
        let t = &m.snap.as_ref().unwrap().torrents;
        let hosts: Vec<String> = t.iter().flat_map(|t| &t.trackers).map(|t| t.host.clone()).collect();
        (t.iter().map(|t| t.name.clone()).collect::<Vec<_>>(), hosts)
    });
    for own in names.iter().chain(&hosts).map(String::as_str).chain(["192.0.2.4", "10.8.0.6", "Users"]) {
        assert!(!text.contains(own), "{own} is in it:\n{text}");
    }
    assert!(w.read(|m| m.toasts.iter().any(|t| t.action.is_some())), "the toast leads to GitHub");
}
