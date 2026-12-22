//! Issue #37 in the real window: the Log tab in both looks (its newest line in sight, the place
//! kept while the reader is up in it, copying, the filter), the log of one peer and the way back,
//! and «Search DHT now» with what it found.

use std::sync::Arc;

use futures::executor::block_on;
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px};

use super::{Win, open_on};
use crate::{
    api::{
        Backend as _, EngineEvent, EventKind, JournalEvent, JournalLevel, JournalLine, Kind,
        StateName,
        demo::{DemoBackend, DemoOptions},
    },
    model::{AppModel, DetailsTab, PaneTab, StartOptions},
    prefs::{Look, Prefs},
    views::list::dht_search::can_search_dht,
};

/// The window on a download with `peers` peers, its details on `tab`.
fn on_tab(
    cx: &mut TestAppContext,
    look: Look,
    peers: usize,
    tab: DetailsTab,
) -> (Win, Arc<DemoBackend>, String) {
    let b = Arc::new(DemoBackend::without_clock(DemoOptions::default()));
    let hash = b.big_torrent(3, peers);
    let mut w = open_on(cx, look, b.clone(), Prefs::default(), StartOptions::default());
    let h = hash.clone();
    w.update_model(|m, cx| {
        m.set_mode(Kind::Intake, cx);
        m.open_details(Some(h), Some(tab), cx);
    });
    w.frames(2);
    (w, b, hash)
}

fn full_log(w: &mut Win) {
    w.click_at("log-full");
    w.tick_until("the log is there", |w| w.drawn("log-list"));
    w.frames(4);
}

fn lines(b: &DemoBackend, hash: &str) -> Vec<JournalLine> {
    block_on(b.torrent_log(hash, None, None)).unwrap()
}

fn line(id: u64) -> &'static str {
    format!("log-line-{id}").leak()
}

/// Where line `id` stands, while it is in sight of the window.
fn seen(w: &mut Win, id: u64) -> Option<f32> {
    w.settle();
    let vh = w.cx.update(|window, _| window.viewport_size().height);
    let b = w.cx.debug_bounds(line(id))?;
    (b.top() > px(0.) && b.bottom() <= vh).then(|| b.top().as_f32())
}

/// The lines in sight, by id, from the top down.
fn in_sight(w: &mut Win, b: &DemoBackend, hash: &str) -> Vec<u64> {
    lines(b, hash)
        .iter()
        .map(|l| l.id)
        .filter(|id| seen(w, *id).is_some())
        .collect()
}

fn wheel(w: &mut Win, over: u64, dy: f32) {
    let b = w.cx.debug_bounds(line(over)).expect("it is drawn");
    w.cx.simulate_event(gpui_kit::ScrollEvent {
        position: b.center(),
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(dy))),
        modifiers: Modifiers::none(),
        touch_phase: gpui_kit::TouchPhase::Moved,
        source: gpui_kit::ScrollSource::Pointer,
    });
    w.frames(3);
}

/// The engine is asked for the new lines a few times more.
fn ask_on(w: &mut Win) {
    for _ in 0..30 {
        w.cx.executor().advance_clock(std::time::Duration::from_millis(100));
        w.settle();
    }
    w.frames(3);
}

fn right_click(w: &mut Win, on: &'static str) {
    let at = w.cx.debug_bounds(on).unwrap_or_else(|| panic!("{on} is not drawn")).center();
    w.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    w.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    w.frames(2);
}

/// The newest line stands at the end and new ones push it up; a reader who went up keeps the
/// place, sees how many have come, and one press leads to them.
fn follows_and_keeps_the_place(cx: &mut TestAppContext, look: Look) {
    let (mut w, b, hash) = on_tab(cx, look, 40, DetailsTab::Journal);
    assert!(!w.drawn("log-list"), "the tab opens on the highlights");
    full_log(&mut w);
    let last = lines(&b, &hash).into_iter().rfind(|l| l.level != JournalLevel::Debug).unwrap();
    assert!(seen(&mut w, last.id).is_some(), "the newest line is in sight");
    assert!(!w.drawn("log-newest"));

    let next = b.tell(&hash, None, JournalEvent::DhtAsked { found: 5 });
    w.tick_until("the new line came", |w| w.drawn(line(next)));
    w.frames(3);
    assert!(seen(&mut w, next).is_some());
    assert!(!w.drawn("log-newest"), "the list went along");

    // Up in the list: nothing moves when more happens.
    for _ in 0..4 {
        let over = *in_sight(&mut w, &b, &hash).last().unwrap();
        wheel(&mut w, over, 120.);
    }
    let sight = in_sight(&mut w, &b, &hash);
    let mark = sight[sight.len() / 2];
    let stood = seen(&mut w, mark);
    assert!(w.drawn("log-newest"));
    let more = b.tell(&hash, None, JournalEvent::DhtAsked { found: 6 });
    ask_on(&mut w);
    assert_eq!(seen(&mut w, mark), stood, "the place is kept");
    assert!(seen(&mut w, more).is_none());
    w.click_at("log-newest");
    w.frames(4);
    assert!(seen(&mut w, more).is_some(), "the button leads to the newest");
    assert!(!w.drawn("log-newest"));
}

#[gpui_kit::test]
fn the_newest_line_stays_in_sight_in_tablo(cx: &mut TestAppContext) {
    follows_and_keeps_the_place(cx, Look::Tablo);
}

#[gpui_kit::test]
fn the_newest_line_stays_in_sight_in_classic(cx: &mut TestAppContext) {
    follows_and_keeps_the_place(cx, Look::Classic);
}

/// A click picks a line, Shift reaches from it, Ctrl+C copies what is picked and the button all
/// that the filter shows; Esc lets go of the picked lines and leaves the details open.
#[gpui_kit::test]
fn lines_are_copied_as_they_read(cx: &mut TestAppContext) {
    let (mut w, b, hash) = on_tab(cx, Look::Tablo, 12, DetailsTab::Journal);
    full_log(&mut w);
    let all = lines(&b, &hash);
    let plain: Vec<_> = all.iter().filter(|l| l.level != JournalLevel::Debug).collect();
    let text = |w: &mut Win| w.clipboard().unwrap_or_default();

    w.click_at("log-copy");
    assert_eq!(text(&mut w).lines().count(), plain.len(), "what the filter shows");

    let n = plain.len();
    w.click_at(line(plain[n - 3].id));
    w.keys("ctrl-c");
    assert_eq!(text(&mut w).lines().count(), 1);
    let at = w.cx.debug_bounds(line(plain[n - 1].id)).unwrap().center();
    w.cx.simulate_click(at, Modifiers::shift());
    w.settle();
    w.keys("ctrl-c");
    let copied = text(&mut w);
    assert_eq!(copied.lines().count(), 3);
    for (copied, l) in copied.lines().zip(&plain[n - 3..]) {
        if let Some(peer) = &l.peer {
            assert!(copied.contains(peer.as_str()), "{copied}");
        }
        assert!(copied.starts_with("20"), "it begins with its day and time: {copied}");
    }
    // The menu of a line that is not picked is about that line.
    right_click(&mut w, line(plain[n - 4].id));
    w.click_at("log-menu-copy");
    assert_eq!(text(&mut w).lines().count(), 1);
    assert!(!w.drawn("log-menu-copy"), "the menu went");
    right_click(&mut w, line(plain[n - 4].id));
    w.keys("escape");
    assert!(!w.drawn("log-menu-copy"), "Esc closes the menu");
    w.keys("escape");
    w.clip("");
    w.keys("ctrl-c");
    assert_eq!(text(&mut w).lines().count(), n, "nothing is picked any more");
    assert!(w.drawn("log-list"), "the details are still there");
    w.keys("ctrl-a ctrl-c");
    assert_eq!(text(&mut w).lines().count(), n);
}

/// From the Peers tab to the log of one peer, over other ports of its address, and back.
fn a_peers_log(cx: &mut TestAppContext, look: Look, row: &'static str) {
    let (mut w, b, hash) = on_tab(cx, look, 12, DetailsTab::Peers);
    let tab = |m: &AppModel| match m.look() {
        Look::Classic => m.pane_tab == PaneTab::Journal,
        Look::Tablo => m.panel_tab == DetailsTab::Journal,
    };
    let peers = block_on(b.peers(&hash)).unwrap();
    // The first one drawn.
    let addr = peers
        .iter()
        .map(|p| p.addr.clone())
        .find(|a| look == Look::Tablo || w.cx.debug_bounds(format!("{row}{a}").leak()).is_some())
        .unwrap();
    let on: &'static str = match look {
        Look::Classic => format!("{row}{addr}").leak(),
        Look::Tablo => row,
    };
    right_click(&mut w, on);
    w.click_at("peer-menu-log");
    w.tick_until("the peer's log is there", |w| w.drawn("log-peer") && w.drawn("log-list"));
    assert!(w.read(tab), "the same tab shows it");
    w.frames(3);
    let sight = in_sight(&mut w, &b, &hash);
    assert!(!sight.is_empty());
    let whose: Vec<_> = lines(&b, &hash)
        .into_iter()
        .filter(|l| sight.contains(&l.id))
        .map(|l| l.peer)
        .collect();
    let one = whose[0].clone().expect("a peer's line");
    assert!(whose.iter().all(|p| p.as_ref() == Some(&one)), "{whose:?}");

    // The same address came from another port: only «any port» shows it.
    let ip = one.rsplit_once(':').unwrap().0.to_owned();
    let other = b.tell(
        &hash,
        Some(&format!("{ip}:9")),
        JournalEvent::PeerLeft { why: crate::api::PeerEnd::Closed },
    );
    ask_on(&mut w);
    assert!(!w.drawn(line(other)));
    w.click_at("log-any-port");
    w.tick_until("its other port shows", |w| w.drawn(line(other)));

    w.click_at("log-back");
    w.tick_until("the whole log is there", |w| !w.drawn("log-peer") && w.drawn("log-list"));
    w.frames(3);
    let sight = in_sight(&mut w, &b, &hash);
    let all = lines(&b, &hash);
    let whose = |id: &u64| all.iter().find(|l| l.id == *id).unwrap().peer.clone();
    assert!(sight.iter().any(|id| whose(id).as_ref() != Some(&one)));

    // A click on a peer's address in the list opens its log too; the tab asked for again is the
    // torrent's.
    let of = sight.iter().rev().find(|id| whose(id).is_some()).unwrap();
    w.click_at(format!("log-of-{of}").leak());
    w.tick_until("another peer's log", |w| w.drawn("log-peer"));
    w.update_model(|m, cx| m.open_details(Some(hash.clone()), Some(DetailsTab::Overview), cx));
    w.frames(2);
    w.update_model(|m, cx| m.open_details(Some(hash.clone()), Some(DetailsTab::Journal), cx));
    w.frames(2);
    assert!(!w.drawn("log-peer"));
}

#[gpui_kit::test]
fn a_peers_log_opens_from_tablos_peers(cx: &mut TestAppContext) {
    a_peers_log(cx, Look::Tablo, "panel-peer-0");
}

#[gpui_kit::test]
fn a_peers_log_opens_from_classics_peers(cx: &mut TestAppContext) {
    a_peers_log(cx, Look::Classic, "pane-peer-");
}

/// The filter: with small details, and problems alone. A mark over the chart leads to the
/// highlights, also when the whole log was open.
#[gpui_kit::test]
fn the_filter_and_the_way_back_to_the_highlights(cx: &mut TestAppContext) {
    let (mut w, b, hash) = on_tab(cx, Look::Classic, 12, DetailsTab::Journal);
    full_log(&mut w);
    let count = |w: &mut Win| {
        w.click_at("log-copy");
        w.clipboard().unwrap_or_default().lines().count()
    };
    let all = lines(&b, &hash);
    let at = |levels: &[JournalLevel]| all.iter().filter(|l| levels.contains(&l.level)).count();
    use JournalLevel::*;
    for (i, want) in [
        (0, all.len()),
        (2, at(&[Error, Warning])),
        (1, at(&[Error, Warning, Info])),
    ] {
        w.click_at("log-show");
        w.click_at(format!("log-show-pop-{i}").leak());
        assert_eq!(count(&mut w), want, "choice {i}");
    }
    w.click_at("log-show");
    w.click_at("log-show-pop-3");
    if at(&[Error]) == 0 {
        assert!(!w.drawn("log-list"), "none of them is an error");
        w.click_at("log-everything");
        w.frames(2);
        assert!(w.drawn("log-list"));
    }

    let event: EngineEvent = EngineEvent {
        id: 0,
        at_unix: 0,
        kind: EventKind::Added,
        info_hash: Some(hash),
        name: None,
        text: String::new(),
        scope: None,
        hidden: false,
    };
    w.update_model(|m, cx| m.show_event(&event, cx));
    w.frames(3);
    assert!(!w.drawn("log-list") && w.drawn("log-highlights"));
}

/// «Search DHT now» says that it searches and then what it found; at once again it says to wait.
/// The torrent's log tells both.
#[gpui_kit::test]
fn a_dht_search_tells_what_it_found(cx: &mut TestAppContext) {
    let (mut w, b, _) = on_tab(cx, Look::Tablo, 12, DetailsTab::Journal);
    let public = w.read(|m| {
        m.torrents_of(Kind::Intake)
            .into_iter()
            .find(|t| can_search_dht(t) && t.state == StateName::Downloading)
            .map(|t| t.info_hash.clone())
            .expect("a public download runs")
    });
    // From the torrent's menu, as a person does it.
    let row: &'static str = format!("torrent-row-{public}").leak();
    let search = |w: &mut Win| {
        right_click(w, row);
        w.click_at("menu-MoreMenu");
        w.frames(1);
        w.click_at("menu-SearchDht");
    };
    let says = |w: &mut Win, text: &str| w.read(|m| m.toasts.iter().any(|t| t.text.contains(text)));
    search(&mut w);
    assert!(says(&mut w, "Searching the DHT for peers"));
    w.tick_until("the search ends", |w| says(w, "DHT search finished: "));
    search(&mut w);
    assert!(says(&mut w, "Try again in"));
    let ended = lines(&b, &public)
        .iter()
        .filter(|l| matches!(l.event, crate::api::LogEvent::Session(JournalEvent::DhtSearchEnded { .. })))
        .count();
    assert_eq!(ended, 1, "the second click started nothing");
}
