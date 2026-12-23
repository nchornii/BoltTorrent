//! What a review found where downloads could be lost or come unasked (22 December 2026).

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui_kit::TestAppContext;

use super::{Win, add_names::Temp, open, open_on, open_with};
use crate::{
    api::{
        Kind, ShareAction, Source, ThemePref,
        demo::{DemoBackend, DemoOptions, Scenario},
    },
    model::{DetailsTab, StartOptions},
    prefs::{Look, Prefs},
};

/// Lets the demo answer (some of it takes real time) until `done`, for at most six seconds.
fn until(w: &mut Win, what: &str, mut done: impl FnMut(&mut Win) -> bool) {
    for _ in 0..120 {
        w.cx.executor().advance_clock(Duration::from_millis(400));
        w.frames(1);
        if done(w) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{what}: never");
}

fn rules(w: &mut Win) -> Vec<crate::api::RssRule> {
    let b = w.read(|m| m.backend());
    futures::executor::block_on(b.rss_rules()).unwrap()
}

/// «Качать такие же» with the box of the name emptied: any series would fit, so nothing does, and
/// the page's button asks for the name.
#[gpui_kit::test]
fn a_rule_without_a_name_is_not_kept(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_rss(true, cx));
    until(&mut w, "the articles", |w| w.drawn("rss-it-2"));
    let before = rules(&mut w).len();
    w.keys("ctrl-f");
    w.type_text("paper s02e06");
    w.frames(2);
    let at = w.cx.debug_bounds("rss-it-0").unwrap().center();
    w.cx.simulate_mouse_down(at, gpui_kit::MouseButton::Right, gpui_kit::Modifiers::none());
    w.cx.simulate_mouse_up(at, gpui_kit::MouseButton::Right, gpui_kit::Modifiers::none());
    w.frames(3);
    w.click_at("rss-m-like");
    until(&mut w, "what fits", |w| w.drawn("rr-fit-0"));
    w.click_at("rl-name");
    w.keys("ctrl-a backspace");
    until(&mut w, "nothing fits", |w| !w.drawn("rr-fit-0"));
    w.click_at("rr-save");
    w.frames(3);
    assert_eq!(rules(&mut w).len(), before);
    assert!(w.drawn("rr-save") && w.drawn("rl-chip-0"), "the page stays as it is");
    w.type_text("Paper Boats");
    until(&mut w, "it fits again", |w| w.drawn("rr-fit-0"));
    w.click_at("rr-save");
    until(&mut w, "the rule is kept", |w| rules(w).len() == before + 1);
    assert_eq!(rules(&mut w)[before].must_contain, "\"Paper Boats\" 1080p");
}

/// The page of a search result: the words of its articles that fit, newest first.
fn fitting(w: &mut Win) -> usize {
    ["rr-fit-0", "rr-fit-1", "rr-fit-2", "rr-fit-3", "rr-fit-4", "rr-fit-5"].into_iter().filter(|id| w.drawn(id)).count()
}

/// «Качать новые серии» of a search result: what fits is counted over what the new feed has, not
/// over what the search for one episode found, and exactly that is there once the rule is kept.
#[gpui_kit::test]
fn the_page_of_a_search_result_counts_what_its_feed_has(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.rss_start = Some("found".into());
        m.open_rss(true, cx);
    });
    until(&mut w, "the page", |w| w.drawn("rr-looking"));
    assert_eq!(fitting(&mut w), 0);
    // Before the source has answered nobody can say what the button does.
    let before = rules(&mut w).len();
    w.click_at("rr-save");
    w.keys("ctrl-enter");
    w.frames(3);
    assert_eq!(rules(&mut w).len(), before);
    until(&mut w, "what the feed has", |w| w.drawn("rr-fit-0"));
    assert!(!w.drawn("rr-looking"));
    assert_eq!(fitting(&mut w), 1, "from this episode on, in this size");
    // «С начала сезона».
    w.click_at("rl-from-sel");
    w.frames(2);
    w.click_at("rl-from-opt-2");
    until(&mut w, "the whole season", |w| fitting(w) == 4);
    w.click_at("rr-save");
    until(&mut w, "the rule is kept", |w| rules(w).len() == before + 1);
    let rule = rules(&mut w).pop().unwrap();
    let b = w.read(|m| m.backend());
    assert_eq!(futures::executor::block_on(b.rss_test_rule(rule)).unwrap().len(), 4);
    // «Отменить» takes the feed along: nothing goes on asking the source.
    let feeds = || futures::executor::block_on(b.rss_feeds()).unwrap().iter().filter(|f| f.url.contains("found")).count();
    assert_eq!(feeds(), 1);
    let undo = w.read(|m| m.toasts.iter().rev().find_map(|t| t.action.clone())).expect("«Отменить»");
    w.update_model(|m, cx| (undo.run)(m, cx));
    until(&mut w, "the rule is gone", |w| rules(w).len() == before);
    until(&mut w, "its feed too", |_| feeds() == 0);
}

/// Its source is silent: that is said, nothing can be kept, and it can be asked again.
#[gpui_kit::test]
fn a_silent_source_makes_no_rule(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| {
        m.rss_start = Some("unanswered".into());
        m.open_rss(true, cx);
    });
    until(&mut w, "it is silent", |w| w.drawn("rr-silent"));
    let before = rules(&mut w).len();
    w.click_at("rr-save");
    w.frames(3);
    assert_eq!(rules(&mut w).len(), before);
    w.click_at("rr-look");
    w.frames(2);
    assert!(w.drawn("rr-looking") && !w.drawn("rr-silent"));
    until(&mut w, "it is silent again", |w| w.drawn("rr-silent"));
}

// ---- the add dialog -----------------------------------------------------------------------------

fn demo() -> Arc<DemoBackend> {
    Arc::new(DemoBackend::without_clock(DemoOptions {
        scenario: Scenario::Normal,
        reach_none: false,
        theme: ThemePref::Dark,
        update: None,
        awards: None,
    }))
}

/// A second .torrent opened while the first is being added is asked about next.
#[gpui_kit::test]
fn a_torrent_opened_while_another_is_added_is_not_lost(cx: &mut TestAppContext) {
    let dir = Temp::new("late");
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.add_dialog(Kind::Intake, dir.film(), "g-file-1");
        w.keys("enter");
        let late = Source::File("C:\\nowhere\\The second one.torrent".into());
        let same = late.clone();
        w.update_model(|m, cx| m.receive(vec![late], cx));
        w.frames(2);
        until(&mut w, "the first one is in", |w| {
            w.read(|m| m.snap.as_ref().unwrap().torrents.iter().any(|t| t.original_name == "Film.2026"))
        });
        w.frames(5);
        let asked = w.read(|m| (m.gate.as_ref().and_then(|g| g.source.clone()), m.inbox.len()));
        assert_eq!(asked, (Some(same), 0), "{look:?}");
        until(&mut w, "its files", |w| w.drawn("g-go") || w.drawn("g-file-0"));
        w.keys("escape");
        w.frames(2);
        assert!(w.read(|m| m.gate.is_none()));
    }
}

/// Thirty torrents pasted by mistake and the dialog closed at once: what was not asked yet is not
/// asked any more.
#[gpui_kit::test]
fn a_closed_dialog_looks_for_nothing_more(cx: &mut TestAppContext) {
    let demo = demo();
    let mut w = open_on(cx, Look::Tablo, demo.clone(), Prefs::default(), StartOptions::default());
    let all: Vec<Source> = (0..30).map(|n| Source::File(format!("C:\\nowhere\\Thing {n}.torrent"))).collect();
    let before = demo.looked_for();
    w.update_model(|m, cx| m.ask_about(Kind::Intake, all.clone(), cx));
    w.frames(2);
    let begun = demo.looked_for() - before;
    assert!((1..30).contains(&begun), "{begun}");
    w.update_model(|m, cx| m.open_gate(None, cx));
    w.frames(2);
    for _ in 0..100 {
        w.cx.executor().advance_clock(Duration::from_millis(100));
        w.frames(1);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(demo.looked_for() - before, begun);
    // Opened again it starts from nothing, and goes through all of them.
    w.update_model(|m, cx| m.ask_about(Kind::Intake, all[..8].to_vec(), cx));
    until(&mut w, "all eight", |_| demo.looked_for() - before == begun + 8);
}

// ---- what deletes -------------------------------------------------------------------------------

fn asked(w: &mut Win) -> Option<(String, String, bool)> {
    w.read(|m| m.win.confirm.as_ref().map(|c| (c.title.replace('\u{a0}', " "), c.text.replace('\u{a0}', " "), c.danger)))
}

/// Finished downloads that gave more than they took, seeded on without a limit, while "delete with
/// files" is what happens at one; and one that is not finished.
fn past_a_limit(cx: &mut TestAppContext, look: Look) -> (Win, Vec<String>, String) {
    let demo = demo();
    let mut win = open_on(cx, look, demo.clone(), Prefs::default(), StartOptions::default());
    demo.gave_twice();
    win.frames(2);
    let w = &mut win;
    let done = |w: &mut Win, call| {
        w.update_model(|m, cx| m.act("set", call, cx).detach());
        w.frames(2);
    };
    let share = w.read(|m| {
        let mut share = m.engine_now().unwrap().share;
        share.action = ShareAction::RemoveWithFiles;
        share
    });
    let call = w.read(|m| m.backend().set_share_settings(share));
    done(w, call);
    let of = |w: &mut Win, f: &dyn Fn(&crate::api::Torrent) -> bool| -> Vec<String> {
        w.read(|m| {
            let list = m.snap.as_ref().unwrap().torrents.iter();
            list.filter(|t| t.kind == Kind::Intake && f(t)).map(|t| t.info_hash.clone()).collect()
        })
    };
    let past = of(w, &|t| t.finished && t.uploaded_bytes as f64 >= t.selected_bytes as f64 * 1.01);
    let rest = of(w, &|t| !t.finished).remove(0);
    assert!(past.len() >= 2);
    for hash in past.iter().chain([&rest]) {
        let call = w.read(|m| m.backend().set_ratio(hash, None));
        done(w, call);
    }
    assert!(asked(w).is_none());
    (win, past, rest)
}

fn limit_of(w: &mut Win, hash: &str) -> Option<f32> {
    w.read(|m| m.torrent(hash).and_then(|t| t.ratio_limit))
}

/// 1× pressed in the details of a download that gave more than that already: it would be deleted
/// that second, so it is asked first; and only then.
#[gpui_kit::test]
fn a_limit_that_deletes_at_once_is_asked_about(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let (mut w, past, rest) = past_a_limit(cx, look);
        w.cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(1200.)));
        let one = past[0].clone();
        let press = if look == Look::Tablo { ["panel-ratio-0", "panel-ratio-3"] } else { ["dt-ratio-0", "dt-ratio-3"] };
        let show = |w: &mut Win, hash: &str| {
            let hash = hash.to_owned();
            w.update_model(|m, cx| {
                m.set_mode(Kind::Intake, cx);
                m.edit_layout(|l| l.classic.pane_h = 700., cx);
                m.select(Some(hash.clone()), cx);
                m.open_details(Some(hash), Some(DetailsTab::Overview), cx);
            });
            w.frames(3);
            if look == Look::Tablo {
                w.scroll_to("panel-ratio-0");
            }
        };
        show(&mut w, &one);
        w.click_at(press[0]);
        w.frames(2);
        let (title, text, danger) = asked(&mut w).unwrap_or_else(|| panic!("{look:?}: a question"));
        let (name, size) = w.read(|m| m.torrent(&one).map(|t| (t.name.clone(), crate::format::bytes(t.selected_bytes))).unwrap());
        assert_eq!(title, "Delete the download with its files?");
        assert_eq!(w.read(|m| m.win.confirm.as_ref().unwrap().about.clone()), Some(name));
        assert!(text.contains(&size.replace('\u{a0}', " ")) && danger, "{text}");
        // Enter does not answer it, Esc leaves everything as it is.
        w.keys("enter");
        w.frames(2);
        assert!(asked(&mut w).is_some());
        w.keys("escape");
        w.frames(2);
        assert!(asked(&mut w).is_none());
        assert_eq!(limit_of(&mut w, &one), None);
        w.click_at(press[0]);
        w.frames(2);
        w.click_at("confirm-ok");
        w.frames(2);
        assert_eq!(limit_of(&mut w, &one), Some(1.));
        // No limit takes nothing, and neither does one of a download under way.
        w.click_at(press[1]);
        w.frames(2);
        assert!(asked(&mut w).is_none());
        assert_eq!(limit_of(&mut w, &one), None);
        show(&mut w, &rest);
        w.click_at(press[0]);
        w.frames(2);
        assert!(asked(&mut w).is_none(), "{look:?}");
        assert_eq!(limit_of(&mut w, &rest), Some(1.));
    }
}

/// «Категория, метки, пределы» of several: how many of them go, and how much that is.
#[gpui_kit::test]
fn the_limits_of_many_that_delete_are_asked_about(cx: &mut TestAppContext) {
    let (mut w, past, rest) = past_a_limit(cx, Look::Tablo);
    let mut all = past.clone();
    all.push(rest.clone());
    let pick = |w: &mut Win, all: &[String], line: &'static str| {
        let all = all.to_vec();
        w.update_model(|m, cx| m.ask_edit(Some(all), cx));
        w.frames(3);
        w.click_at("ed-more");
        w.frames(2);
        w.scroll_to("ed-ratio-sel");
        w.click_at("ed-ratio-sel");
        w.frames(2);
        w.click_at(line);
        w.frames(2);
        w.click_at("ed-go");
        w.frames(3);
    };
    // «1,0×»: the second line, behind «как в настройках».
    pick(&mut w, &all, "ed-ratio-opt-1");
    let (title, text, _) = asked(&mut w).expect("a question");
    let sum = w.read(|m| past.iter().filter_map(|h| m.torrent(h)).map(|t| t.selected_bytes).sum::<u64>());
    assert_eq!(title, format!("Delete {} downloads with their files?", past.len()));
    assert!(text.contains(&crate::format::bytes(sum).replace('\u{a0}', " ")), "{text}");
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.editing.is_some()), "the dialog stays with what was chosen");
    assert!(all.iter().all(|h| limit_of(&mut w, h).is_none_or(|r| (r - 1.).abs() > 1e-3)));
    w.click_at("ed-go");
    w.frames(3);
    w.click_at("confirm-ok");
    until(&mut w, "it is saved", |w| w.read(|m| m.editing.is_none()));
    assert!(all.iter().all(|h| limit_of(&mut w, h) == Some(1.)));
    // The one that is still downloading goes without a word.
    pick(&mut w, std::slice::from_ref(&rest), "ed-ratio-opt-0");
    assert!(asked(&mut w).is_none());
}

/// «Освободить место» deletes for good: Enter does not press that button, held or not.
#[gpui_kit::test]
fn enter_does_not_delete_for_good(cx: &mut TestAppContext) {
    let mut w = open_with(cx, Look::Tablo, Scenario::Full, Prefs::default(), StartOptions::default());
    let call = w.read(|m| {
        let mut adding = m.engine_now().unwrap().adding;
        adding.remove_mode = crate::api::RemoveMode::Delete;
        m.backend().set_adding(adding)
    });
    w.update_model(|m, cx| m.act("set", call, cx).detach());
    w.frames(2);
    w.update_model(|m, cx| m.open_space(None, cx));
    until(&mut w, "the finished downloads", |w| w.drawn("space-row-0"));
    let count = |w: &mut Win| w.read(|m| m.snap.as_ref().unwrap().torrents.len());
    let before = count(&mut w);
    w.click_at("space-row-0");
    w.click_at("space-go");
    w.frames(2);
    assert!(asked(&mut w).expect("the question").2);
    w.keys("enter");
    for is_held in [true, false] {
        w.cx.simulate_event(gpui_kit::KeyDownEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
            is_held,
            prefer_character_input: false,
        });
    }
    w.frames(5);
    assert!(asked(&mut w).is_some() && count(&mut w) == before);
    w.click_at("confirm-ok");
    until(&mut w, "it is deleted", |w| count(w) == before - 1);
}

/// A question that can be taken back still takes Enter, but not the one that is held since before.
#[gpui_kit::test]
fn a_held_enter_answers_no_question(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let said = Rc::new(std::cell::Cell::new(0));
    let n = said.clone();
    w.update_model(|m, cx| {
        let run: crate::model::ToastRun = Rc::new(move |_, _| n.set(n.get() + 1));
        let q = crate::views::session_ctl::recheck_question(3, run);
        crate::views::session_ctl::ask(m, q, cx);
    });
    w.frames(2);
    for (is_held, answered) in [(true, 0), (false, 1)] {
        w.cx.simulate_event(gpui_kit::KeyDownEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
            is_held,
            prefer_character_input: false,
        });
        w.frames(2);
        assert_eq!(said.get(), answered);
    }
}

// ---- «Вернуть» ----------------------------------------------------------------------------------

/// Removed, the window away in the tray for a quarter of an hour: the engine keeps it no more, so
/// nothing offers it back.
#[gpui_kit::test]
fn bring_back_is_not_offered_past_its_time(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let hash = w.read(|m| m.snap.as_ref().unwrap().torrents[0].info_hash.clone());
    let offers = |w: &mut Win| w.read(|m| m.toasts.iter().filter(|t| t.action.is_some()).count());
    let remove = |w: &mut Win, hash: &str| {
        let h = hash.to_owned();
        w.update_model(|m, cx| crate::views::list::actions::remove_now(m, vec![h], cx));
        w.tick_until("it is gone", |w| w.read(|m| m.torrent(hash).is_none()));
        w.frames(2);
    };
    remove(&mut w, &hash);
    assert_eq!(offers(&mut w), 1);
    w.update_model(|m, cx| m.set_shown(false, cx));
    // Another one five minutes later: the offer is the two of them, and its time begins anew.
    w.cx.executor().advance_clock(Duration::from_secs(5 * 60));
    let second = w.read(|m| m.snap.as_ref().unwrap().torrents[0].info_hash.clone());
    remove(&mut w, &second);
    w.cx.executor().advance_clock(Duration::from_secs(8 * 60));
    w.frames(2);
    assert_eq!(offers(&mut w), 1, "not over yet");
    w.cx.executor().advance_clock(Duration::from_secs(3 * 60));
    w.update_model(|m, cx| m.set_shown(true, cx));
    w.frames(2);
    assert_eq!(offers(&mut w), 0);
}
