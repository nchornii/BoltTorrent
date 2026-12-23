//! Round 21: big lists (the files of one torrent, peers, articles, search results) draw only the
//! rows in sight. `cargo test big::numbers -- --ignored --nocapture` prints what a frame costs.

use std::{sync::Arc, time::Instant};

use gpui_kit::{Modifiers, TestAppContext, point, px};

use super::{Win, open_on};
use crate::{
    api::{
        Backend as _, Kind, SavedTab, SearchResult, SearchSession, Source,
        demo::{DemoBackend, DemoOptions},
    },
    model::{DetailsTab, Gate, PaneTab, StartOptions},
    prefs::{Look, Prefs},
};

fn demo() -> Arc<DemoBackend> {
    Arc::new(DemoBackend::without_clock(DemoOptions::default()))
}

/// Milliseconds one frame takes, over ten drawn anew.
fn frame_ms(w: &mut Win) -> f64 {
    w.frames(3);
    let t = Instant::now();
    w.frames(10);
    t.elapsed().as_secs_f64() * 100.
}

/// The first download with its details open on `tab`.
fn details(w: &mut Win, hash: &str, tab: DetailsTab) {
    let h = hash.to_owned();
    w.update_model(|m, cx| {
        m.set_mode(Kind::Intake, cx);
        m.open_details(Some(h), Some(tab), cx);
    });
    w.frames(2);
}

/// The add dialog with all the files of `source` on screen: found by a word each of them has, for
/// the folders of so many start closed.
fn add_dialog(w: &mut Win, source: Source) {
    w.update_model(|m, cx| {
        let gate = Gate {
            kind: Kind::Intake,
            source: Some(source),
        };
        m.open_gate(Some(gate), cx);
    });
    w.tick_until("the files are listed", |w| {
        w.frames(1);
        w.drawn("g-dir-Archive")
    });
    w.keys("ctrl-f");
    w.type_text("Chapter");
    w.frames(3);
    assert!(w.drawn("g-file-0"));
}

#[gpui_kit::test]
#[ignore = "a measurement, not a check"]
fn numbers(cx: &mut TestAppContext) {
    for n in [100, 20_000] {
        let b = demo();
        let hash = b.big_torrent(n, 0);
        let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
        details(&mut w, &hash, DetailsTab::Overview);
        let base = frame_ms(&mut w);
        details(&mut w, &hash, DetailsTab::Files);
        let ms = frame_ms(&mut w);
        println!("files {n}: {ms:.1} ms a frame (Overview: {base:.1} ms)");
    }
    for n in [100, 20_000] {
        let b = demo();
        let source = b.big_preview(n);
        let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
        add_dialog(&mut w, source);
        println!("add dialog {n}: {:.1} ms a frame", frame_ms(&mut w));
        // Issue #40: a name taken puts the tree together anew.
        w.click_at("g-ren-Archive");
        let t = Instant::now();
        w.type_text("renamed");
        w.keys("enter");
        println!("a rename among {n}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.);
    }
    for n in [30, 3_000] {
        let b = demo();
        let hash = b.big_torrent(3, n);
        let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
        details(&mut w, &hash, DetailsTab::Peers);
        println!("peers {n}: {:.1} ms a frame", frame_ms(&mut w));
    }
    for n in [50, 5_000] {
        let b = demo();
        b.big_feed(n);
        let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
        w.update_model(|m, cx| m.open_rss(true, cx));
        w.frames(3);
        println!("articles {n}: {:.1} ms a frame", frame_ms(&mut w));
    }
    for n in [50, 5_000] {
        let mut w = with_results(cx, n);
        println!("results {n}: {:.1} ms a frame", frame_ms(&mut w));
    }
}

/// Turns the wheel by `dy` px over the middle of `over`.
fn wheel(w: &mut Win, over: (f32, f32), dy: f32) {
    w.cx.simulate_event(gpui_kit::ScrollEvent {
        position: point(px(over.0), px(over.1)),
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(dy))),
        modifiers: Modifiers::none(),
        touch_phase: gpui_kit::TouchPhase::Moved,
        source: gpui_kit::ScrollSource::Pointer,
    });
    w.frames(3);
}

/// Where the rows `{prefix}{i}` are drawn, by `i`, looking at every one of `n`.
fn drawn(w: &mut Win, prefix: &str, n: usize) -> Vec<(usize, f32, f32)> {
    (0..n)
        .filter_map(|i| {
            let b = w.cx.debug_bounds(format!("{prefix}{i}").leak())?;
            Some((i, b.top().as_f32(), b.bottom().as_f32()))
        })
        .collect()
}

/// The list at its top, in its middle and at its end: few rows are drawn, they stand one under
/// another without a hole, and they fill the place around `at`.
fn only_what_is_seen(w: &mut Win, prefix: &str, n: usize, at: (f32, f32)) {
    let check = |w: &mut Win, what: &str| {
        let rows = drawn(w, prefix, n);
        assert!(!rows.is_empty() && rows.len() < 80, "{what}: {} rows drawn", rows.len());
        for p in rows.windows(2) {
            assert!((p[1].1 - p[0].2).abs() < 1.5, "{what}: a hole after {:?}", p[0]);
        }
        assert!(
            rows.iter().any(|r| r.1 <= at.1 && r.2 >= at.1),
            "{what}: nothing at {at:?}, rows {:?} to {:?}",
            rows.first(),
            rows.last()
        );
        rows
    };
    let top = check(w, "top");
    assert_eq!(top[0].0, 0);
    // Far down at once, as by a drag of the thumb, then a little back.
    wheel(w, at, -(n as f32) * 12.);
    let middle = check(w, "middle");
    assert!(middle[0].0 > n / 8, "{:?}", middle[0]);
    wheel(w, at, 700.);
    check(w, "back a little");
    wheel(w, at, -(n as f32) * 200.);
    let end = check(w, "end");
    assert_eq!(end.last().unwrap().0, n - 1, "the last row is reached");
    wheel(w, at, n as f32 * 200.);
    assert_eq!(check(w, "top again")[0].0, 0);
}

#[gpui_kit::test]
fn files_of_a_big_torrent_are_drawn_where_they_are_seen(cx: &mut TestAppContext) {
    const N: usize = 3_000;
    let b = demo();
    let hash = b.big_torrent(N, 0);
    let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
    details(&mut w, &hash, DetailsTab::Files);
    w.frames(3);
    let first = w.cx.debug_bounds("ft-line-0").expect("the first file");
    let at = (first.center().x.as_f32(), 600.);
    // A hundred files in each folder, whose own lines stand between them.
    let rows = drawn(&mut w, "ft-line-", N);
    assert!(rows[0].0 == 0 && rows.len() < 60, "{} rows", rows.len());
    // Six hundred lines down (a line of one or, in a narrow panel, of two).
    wheel(&mut w, at, -600. * first.size.height.as_f32());
    let rows = drawn(&mut w, "ft-line-", N);
    assert!(rows[0].0 > 500 && rows.len() < 60, "{:?}", rows[0]);
    assert!(rows.iter().any(|r| r.1 < 600.) && rows.iter().any(|r| r.2 > 600.));
    wheel(&mut w, at, -1_000_000.);
    assert_eq!(drawn(&mut w, "ft-line-", N).last().unwrap().0, N - 1);
}

/// The add dialog's list: a file far down can be reached.
#[gpui_kit::test]
fn files_of_the_add_dialog_are_drawn_where_they_are_seen(cx: &mut TestAppContext) {
    const N: usize = 3_000;
    let b = demo();
    let source = b.big_preview(N);
    let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
    add_dialog(&mut w, source);
    let first = w.cx.debug_bounds("g-dir-Archive").expect("the first line, a folder");
    // Over the first line: in this low window the list starts just above the buttons.
    let at = (first.center().x.as_f32(), first.center().y.as_f32());
    let rows = drawn(&mut w, "g-file-", N);
    assert!(rows[0].0 == 0 && rows.len() < 60, "{} rows", rows.len());
    // One turn of the wheel moves the list alone, not the dialog with it.
    let below = |w: &mut Win| w.cx.debug_bounds("g-more").expect("the options").top();
    let stood = below(&mut w);
    wheel(&mut w, at, -60.);
    assert_eq!(drawn(&mut w, "g-file-", N)[0].1, rows[0].1 - 60.);
    assert_eq!(below(&mut w), stood);
    wheel(&mut w, at, -20_000.);
    let rows = drawn(&mut w, "g-file-", N);
    assert!(rows[0].0 > 500 && rows.len() < 60, "{:?}", rows[0]);
    wheel(&mut w, at, -1_000_000.);
    assert_eq!(drawn(&mut w, "g-file-", N).last().unwrap().0, N - 1);
    assert_eq!(below(&mut w), stood);
    // At its end the wheel goes on to the dialog.
    wheel(&mut w, at, -60.);
    assert!(below(&mut w) < stood - px(40.));
}

#[gpui_kit::test]
fn peers_are_drawn_where_they_are_seen(cx: &mut TestAppContext) {
    const N: usize = 2_000;
    let b = demo();
    let hash = b.big_torrent(3, N);
    let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
    details(&mut w, &hash, DetailsTab::Peers);
    w.frames(3);
    let first = w.cx.debug_bounds("panel-peer-0").expect("the first peer");
    only_what_is_seen(&mut w, "panel-peer-", N, (first.center().x.as_f32(), 600.));
}

#[gpui_kit::test]
fn articles_are_drawn_where_they_are_seen(cx: &mut TestAppContext) {
    const N: usize = 2_000;
    let b = demo();
    b.big_feed(N);
    let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| m.open_rss(true, cx));
    w.frames(4);
    let first = w.cx.debug_bounds("rss-it-0").expect("the first article");
    only_what_is_seen(&mut w, "rss-it-", N, (first.center().x.as_f32(), 500.));
}

/// The peer table's second click on a heading turns the order round, and the next torrent's
/// table keeps it.
#[gpui_kit::test]
fn the_peer_tables_order_turns_round_and_stays(cx: &mut TestAppContext) {
    let b = demo();
    let hash = b.big_torrent(3, 40);
    let mut w = open_on(cx, Look::Classic, b.clone(), Prefs::default(), StartOptions::default());
    let show = |w: &mut Win, h: &str| {
        let h = h.to_owned();
        w.update_model(|m, cx| {
            m.set_mode(Kind::Intake, cx);
            m.select(Some(h), cx);
            m.pane_tab = PaneTab::Peers;
            cx.notify();
        });
        w.frames(3);
    };
    show(&mut w, &hash);
    // The addresses drawn, from the top down.
    let order = |w: &mut Win, h: &str| -> Vec<String> {
        let peers = futures::executor::block_on(b.peers(h)).unwrap();
        let mut v: Vec<(i32, String)> = peers
            .into_iter()
            .filter_map(|p| {
                let at = w.cx.debug_bounds(format!("pane-peer-{}", p.addr).leak())?;
                Some((at.top().as_f32() as i32, p.addr.to_lowercase()))
            })
            .collect();
        v.sort();
        v.into_iter().map(|x| x.1).collect()
    };
    let before = order(&mut w, &hash);
    w.click_at("pane-th-Addr");
    w.frames(1);
    let up = order(&mut w, &hash);
    assert_ne!(up, before);
    assert!(up.is_sorted());
    w.click_at("pane-th-Addr");
    w.frames(1);
    let down = order(&mut w, &hash);
    assert!(down.iter().rev().is_sorted(), "{down:?}");
    let other = w.read(|m| {
        let all = &m.snap.as_ref().unwrap().torrents;
        let t = all
            .iter()
            .find(|t| t.kind == Kind::Intake && t.info_hash != hash && t.peers_connected > 2);
        t.map(|t| t.info_hash.clone()).expect("another download with peers")
    });
    show(&mut w, &other);
    let theirs = order(&mut w, &other);
    assert!(theirs.len() > 2 && theirs.iter().rev().is_sorted(), "{theirs:?}");
}

/// The search window with one tab of `n` results; every third has a name of several lines.
fn with_results(cx: &mut TestAppContext, n: usize) -> Win {
    let b = demo();
    let results = (0..n)
        .map(|i| SearchResult {
            title: match i % 3 {
                0 => format!("Result {i:05}, a long name. {}", "It goes on and on. ".repeat(12)),
                _ => format!("Result {i:05}"),
            },
            size: Some(1_000_000 + i as u64),
            seeders: Some((n - i) as u32),
            leechers: None,
            link: format!("https://example.org/{i}.torrent"),
            indexer: "Jackett".into(),
            pub_unix: None,
            info_url: None,
            plugin: None,
            info_hash: None,
        })
        .collect();
    let tab = SavedTab {
        query: "result".into(),
        category: "all".into(),
        results,
        ..Default::default()
    };
    let session = SearchSession {
        tabs: vec![tab],
        ..Default::default()
    };
    futures::executor::block_on(b.set_search_session(session)).unwrap();
    let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| m.open_search(true, cx));
    w.frames(4);
    w
}

/// Results have names of one or several lines: rows of different heights.
#[gpui_kit::test]
fn results_are_drawn_where_they_are_seen(cx: &mut TestAppContext) {
    const N: usize = 2_000;
    let mut w = with_results(cx, N);
    let first = w.cx.debug_bounds("sx-r-0").expect("the first result");
    let second = w.cx.debug_bounds("sx-r-1").expect("the second result");
    assert!(first.size.height > second.size.height, "the long name takes more lines");
    only_what_is_seen(&mut w, "sx-r-", N, (first.center().x.as_f32(), 500.));
}
