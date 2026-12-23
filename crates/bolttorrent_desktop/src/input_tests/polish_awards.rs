//! The awards in Statistics: the card under the chart, what it says in each state, its way into
//! the gallery, and who plays on it when.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{Modifiers, TestAppContext};

use super::{Win, open_on};
use crate::{
    api::{
        Award, ThemePref,
        demo::{DemoAwards, DemoBackend, DemoOptions, Scenario},
    },
    app::AppView,
    appearance::MotionPref,
    model::StartOptions,
    prefs::{Look, Prefs},
    views::achievements::art::{self, Place},
};

/// The frames of one act: the calm loop begins there.
const ACT: u32 = 180;

fn on(cx: &mut TestAppContext, look: Look, scenario: Scenario, awards: Option<DemoAwards>) -> Win {
    let backend = DemoBackend::without_clock(DemoOptions {
        scenario,
        reach_none: false,
        awards,
        theme: ThemePref::Dark,
        update: None,
    });
    let mut w = open_on(cx, look, Arc::new(backend), Prefs::default(), StartOptions::default());
    w.wait(|m| !m.awards().is_empty());
    w
}

fn stage(w: &mut Win) -> Vec<(Place, u32)> {
    w.cx.update(|window, cx| {
        let root = window.root::<gpui_kit::base::Root>().flatten().unwrap();
        let app = root.read(cx).view().clone().downcast::<AppView>().unwrap();
        let page = app.read(cx).stats_page();
        page.read(cx).on_stage(cx)
    })
}

/// The newest is large, and a press on any of them opens the gallery at it.
#[gpui_kit::test]
fn the_card_leads_into_the_gallery(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = on(cx, look, Scenario::Plain, None);
        w.update_model(|m, cx| m.open_stats(cx));
        w.frames(2);
        for (id, picked) in [
            ("stats-ach-latest", "ach-picked-full_moon"),
            ("stats-ach-friday_13", "ach-picked-friday_13"),
            ("stats-ach-veteran", "ach-picked-veteran"),
            ("stats-ach-all", "ach-picked-full_moon"),
        ] {
            assert!(w.drawn(id), "{look:?}: {id}");
            w.scroll_to(id);
            w.click_at(id);
            assert!(w.read(|m| m.achievements_open), "{look:?}: {id}");
            assert!(w.drawn(picked), "{look:?}: {id} leads to {picked}");
            w.keys("escape");
            w.tick_until("closed", |w| !w.drawn(picked));
        }
    }
}

/// Nothing yet, one, only secrets left, everything: the card says something in each.
#[gpui_kit::test]
fn every_number_of_awards_has_its_card(cx: &mut TestAppContext) {
    for (scenario, awards, there, gone) in [
        // The nearest is the large one, and the next stand beside it.
        (Scenario::Empty, None, "stats-ach-latest", "stats-ach-secrets"),
        (Scenario::Plain, Some(DemoAwards::None), "stats-ach-latest", "stats-ach-secrets"),
        (Scenario::Plain, Some(DemoAwards::One), "stats-ach-veteran", "stats-ach-secrets"),
        (Scenario::Plain, Some(DemoAwards::Secrets), "stats-ach-secrets", "stats-ach-whale"),
        (Scenario::Plain, Some(DemoAwards::All), "stats-ach-latest", "stats-ach-secrets"),
    ] {
        let mut w = on(cx, Look::Tablo, scenario, awards);
        w.update_model(|m, cx| m.open_stats(cx));
        w.frames(2);
        assert!(w.drawn("stats-awards"), "{awards:?}");
        assert!(w.drawn(there), "{awards:?}: {there}");
        assert!(!w.drawn(gone), "{awards:?}: {gone}");
    }
}

/// It comes with its scene once, when it is seen, and is simply there after that. With a dialog
/// over the page nobody plays, and what was not seen is still to come.
#[gpui_kit::test]
fn an_award_arrives_once_when_it_is_seen(cx: &mut TestAppContext) {
    let mut w = on(cx, Look::Tablo, Scenario::Plain, None);
    let met = |w: &mut Win| w.read(|m| m.prefs.stats.award.clone());
    w.update_model(|m, cx| {
        let mut a = m.prefs.appearance.clone();
        a.motion = MotionPref::Full;
        m.set_appearance(a, cx);
    });
    w.update_model(|m, cx| {
        m.open_settings(true, None, cx);
        m.open_stats(cx);
    });
    w.frames(2);
    assert_eq!((stage(&mut w), met(&mut w)), (Vec::new(), None), "under a dialog");
    let began = Instant::now();
    w.update_model(|m, cx| m.open_settings(false, None, cx));
    w.frames(1);
    // It has begun, from its first frame: it is no further than the time that went by. It plays by the
    // real clock, and a slow computer takes seconds for these pictures.
    let now = stage(&mut w);
    let (stood, took) = (met(&mut w), began.elapsed());
    let most = (took.as_secs_f32() * 60.) as u32 + 1;
    assert!(matches!(now[..], [(Place::Latest(_), t)] if t <= most), "{now:?} after {took:?}");
    if took < Duration::from_millis(1500) {
        assert_eq!(stood, None, "it has not stood up yet");
    }
    std::thread::sleep(Duration::from_millis(2300));
    w.frames(1);
    assert_eq!(met(&mut w).as_deref(), Some("full_moon"));
    // Away and back: it lives, it does not come again.
    w.update_model(|m, cx| m.close_stats(cx));
    w.update_model(|m, cx| m.open_stats(cx));
    w.frames(1);
    std::thread::sleep(Duration::from_millis(1000));
    w.frames(1);
    let now = stage(&mut w);
    assert!(matches!(now[..], [(Place::Latest(_), t)] if t >= ACT), "{now:?}");

    // The pointer rests on another one: that one lives.
    let b = w.cx.debug_bounds("stats-ach-veteran").unwrap();
    w.cx.simulate_mouse_move(b.center(), None, Modifiers::none());
    w.frames(1);
    assert_eq!(stage(&mut w).len(), 1, "only passed over so far");
    w.cx.executor().advance_clock(Duration::from_millis(150));
    w.frames(1);
    assert!(stage(&mut w).iter().any(|(p, _)| *p == Place::Shelf(Award::Veteran)));

    // Out of the page for a while: no picture is left.
    w.update_model(|m, cx| m.close_stats(cx));
    assert!(w.cx.update(|_, cx| art::held(art::Room::Stats, cx)) > 0);
    for _ in 0..2 {
        w.cx.executor().advance_clock(Duration::from_secs(61));
        w.settle();
    }
    assert_eq!(w.cx.update(|_, cx| art::held(art::Room::Stats, cx)), 0);
}

/// With reduced motion nothing plays, and the award counts as seen all the same.
#[gpui_kit::test]
fn reduced_motion_stands_still(cx: &mut TestAppContext) {
    let mut w = on(cx, Look::Tablo, Scenario::Plain, None);
    w.update_model(|m, cx| m.open_stats(cx));
    w.frames(3);
    assert_eq!(stage(&mut w), Vec::new());
    assert_eq!(w.read(|m| m.prefs.stats.award.clone()).as_deref(), Some("full_moon"));
}
