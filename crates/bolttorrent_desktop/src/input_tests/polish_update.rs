//! The updates made anew (22 December 2026): the pill of a newer version in both looks, the window of its
//! news with the pictures, the answers of «Проверить обновления», and the copy that needs the person.

use std::sync::Arc;

use gpui_kit::TestAppContext;

use super::{Win, open, open_on};
use crate::{
    api::{
        BackendEvent, Package, UpdateFault, UpdateMode, UpdatePhase, UpdatePlace, UpdateView,
        demo::{DemoBackend, DemoOptions},
    },
    model::StartOptions,
    prefs::{Look, Prefs},
    views::update::{
        news::NewsOf,
        say::{Say, Trouble},
    },
};

/// A window whose demo stands so with a new version (`--update`).
fn open_at(cx: &mut TestAppContext, look: Look, state: &'static str, open: &str) -> Win {
    let demo = DemoBackend::without_clock(DemoOptions { update: Some(state), ..Default::default() });
    let start = StartOptions {
        open: (!open.is_empty()).then(|| open.to_owned()),
        ..StartOptions::default()
    };
    let mut w = open_on(cx, look, Arc::new(demo), Prefs::default(), start);
    w.frames(3);
    w
}

impl Win {
    fn on_screen(&mut self, what: &'static str) -> bool {
        self.frames(2);
        self.cx.debug_bounds(what).is_some()
    }

    /// Draws until `what` is there: pictures come from the disk.
    fn comes(&mut self, what: &'static str) {
        for _ in 0..600 {
            if self.on_screen(what) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("{what} never came");
    }

    fn update_says(&mut self, edit: impl FnOnce(&mut UpdateView)) {
        let mut v = self.read(|m| m.update.clone());
        edit(&mut v);
        self.update_model(|m, cx| m.on_event(BackendEvent::Update(Box::new(v)), cx));
    }
}

/// No newer version, nothing wrong.
fn fresh(v: &mut UpdateView) {
    (v.phase, v.found, v.fault) = (UpdatePhase::Fresh, None, None);
}

/// Nothing there when there is nothing; else it is in the bar of both looks, and a press shows
/// the news and restarts nothing.
#[gpui_kit::test]
fn the_pill_lights_up_and_opens_the_news(cx: &mut TestAppContext) {
    let part = UpdatePhase::Downloading { done: 1, total: 3 };
    let there = [
        (UpdatePlace::Installed, UpdatePhase::Found, None),
        (UpdatePlace::Installed, part, None),
        (UpdatePlace::Installed, UpdatePhase::Ready, None),
        (UpdatePlace::Installed, UpdatePhase::Ready, Some(UpdateFault::NotAllowed)),
        (UpdatePlace::Installed, UpdatePhase::Installing, None),
        (UpdatePlace::Portable, UpdatePhase::Found, None),
        (UpdatePlace::Package(Package::Deb), UpdatePhase::Found, None),
        (UpdatePlace::NoRight, UpdatePhase::Found, None),
    ];
    for look in [Look::Tablo, Look::Classic] {
        // Its pictures do not come: here they are not what is looked at.
        let mut w = open_at(cx, look, "plain", "");
        let found = w.read(|m| m.update.found.clone());
        w.update_says(fresh);
        for phase in [UpdatePhase::Idle, UpdatePhase::Checking, UpdatePhase::Fresh] {
            w.update_says(|v| v.phase = phase.clone());
            assert!(!w.on_screen("update-pill"), "{look:?}, {phase:?}");
        }
        w.update_says(|v| v.fault = Some(UpdateFault::Offline("no route".into())));
        assert!(!w.on_screen("update-pill"), "{look:?}: a failed look is the row's matter");
        for (place, phase, fault) in there.clone() {
            w.update_says(|v| {
                v.found = found.clone();
                (v.place, v.phase, v.fault) = (place, phase.clone(), fault);
            });
            assert!(w.on_screen("update-pill"), "{look:?}, {place:?}, {phase:?}");
            w.click_at("update-pill");
            assert_eq!(w.read(|m| m.news), Some(NewsOf::Update), "{look:?}, {phase:?}");
            assert!(w.on_screen("news-line"));
            assert_eq!(w.read(|m| m.update.phase.clone()), phase, "a press only opens it");
            w.update_model(|m, cx| m.close_news(cx));
        }
    }
}

/// Twice a day BoltTorrent looks again: what was said stays while it does.
#[gpui_kit::test]
fn a_new_look_does_not_put_the_pill_out(cx: &mut TestAppContext) {
    let mut w = open_at(cx, Look::Tablo, "plain", "");
    let said = w.read(|m| m.update_say());
    assert!(matches!(said, Say::Ready(_)));
    w.update_says(|v| v.phase = UpdatePhase::Checking);
    assert_eq!(w.read(|m| m.update_say()), said);
    assert!(w.on_screen("update-pill"));
    w.update_says(fresh);
    assert!(!w.on_screen("update-pill"), "it was taken back");
}

/// «Скачать», then «Обновить и перезапустить», with one button in one place; and afterwards the news
/// of the version that runs, from the note.
#[gpui_kit::test]
fn one_button_of_the_news_leads_to_the_new_version(cx: &mut TestAppContext) {
    let mut w = open_at(cx, Look::Tablo, "plain", "");
    w.update_says(|v| v.phase = UpdatePhase::Found);
    w.update_model(|m, cx| {
        m.save_app_settings("", |a| a.behaviour.updates = UpdateMode::Ask, cx);
    });
    w.update_model(|m, cx| m.open_news(cx));
    let place = |w: &mut Win| {
        w.frames(2);
        w.cx.debug_bounds("news-go").expect("the button")
    };
    let before = place(&mut w);
    w.click_at("news-go");
    w.wait(|m| matches!(m.update.phase, UpdatePhase::Downloading { .. }));
    assert!(w.on_screen("news-filling"), "it shows how far it is");
    w.wait(|m| m.update.phase == UpdatePhase::Ready);
    let after = place(&mut w);
    assert_eq!(before.right(), after.right());
    let new = w.read(|m| m.update.found.as_ref().unwrap().version.clone());
    w.click_at("news-go");
    w.wait(|m| m.update.updated_from.is_some());
    assert_eq!(w.read(|m| (m.news, m.update.current.clone())), (None, new.clone()));
    let said = w.toasts_said();
    assert!(said.len() == 1 && said[0].contains(&new), "{said:?}");
    let id = w.read(|m| m.toasts[0].id);
    w.update_model(|m, cx| m.run_toast_action(id, cx));
    assert_eq!(w.read(|m| m.news), Some(NewsOf::Current), "«Что нового» of the note");
    assert!(w.on_screen("news-page-scroll") && !w.on_screen("news-line"), "nothing is left to do there");
}

/// The pictures come, open larger, and Esc closes the picture first and the news after it.
#[gpui_kit::test]
fn a_picture_opens_and_escape_closes_one_thing_at_a_time(cx: &mut TestAppContext) {
    let mut w = open_at(cx, Look::Tablo, "ready", "news");
    w.comes("news-cover");
    w.comes("news-shot-0");
    // It takes a press once it is here.
    for _ in 0..600 {
        w.click_at("news-shot-0");
        if w.on_screen("news-large") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let small = w.cx.debug_bounds("news-shot-0").unwrap();
    let large = w.cx.debug_bounds("news-large").expect("it opened");
    assert!(large.size.width > small.size.width);
    w.keys("right");
    assert!(w.on_screen("news-large"));
    w.keys("escape");
    assert!(!w.on_screen("news-large"));
    assert_eq!(w.read(|m| m.news), Some(NewsOf::Update), "the news are still there");
    w.keys("escape");
    assert_eq!(w.read(|m| m.news), None);
    assert!(!w.on_screen("news-page-scroll"));
}

/// The keys go down the page at once, and Enter on the window does not restart BoltTorrent.
#[gpui_kit::test]
fn the_news_are_walked_with_the_keys(cx: &mut TestAppContext) {
    let mut w = open_at(cx, Look::Classic, "plain", "news");
    w.comes("news-drawn-cover");
    let top = |w: &mut Win| {
        w.frames(2);
        w.cx.debug_bounds("news-drawn-cover").unwrap().top()
    };
    let at = top(&mut w);
    w.keys("down");
    let down = top(&mut w);
    assert!(down < at);
    w.keys("pagedown");
    assert!(top(&mut w) < down);
    w.keys("home");
    assert_eq!(top(&mut w), at);
    w.keys("end space");
    w.keys("enter");
    assert_eq!(w.read(|m| m.update.phase.clone()), UpdatePhase::Ready);
    assert_eq!(w.read(|m| m.news), Some(NewsOf::Update));
}

/// Started from the disk image there is something to do before any update, with a newer version or
/// without one.
#[gpui_kit::test]
fn from_the_disk_image_it_offers_to_move_itself(cx: &mut TestAppContext) {
    let mut w = open_at(cx, Look::Tablo, "image", "");
    assert_eq!(
        w.read(|m| match m.update_say() {
            Say::Trouble(t, _) => Some(t),
            _ => None,
        }),
        Some(Trouble::Image { can_move: true })
    );
    w.click_at("update-pill");
    assert!(w.read(|m| m.win.confirm.is_some() && m.news.is_none()));
    w.click_at("confirm-ok");
    w.wait(|m| m.update.place == UpdatePlace::Installed);
    w.update_says(|v| {
        v.place = UpdatePlace::Image { can_move: false };
        v.found = None;
        v.phase = UpdatePhase::Fresh;
    });
    assert!(w.on_screen("update-pill"), "a copy that cannot update itself says so");
}

/// «Проверить обновления» answers where one is: Settings do not open.
#[gpui_kit::test]
fn a_check_answers_where_one_is(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        // The demo finds a newer version: its news open, they were asked for.
        let mut w = open_at(cx, look, "plain", "");
        w.update_says(fresh);
        w.update_model(|m, cx| m.look_for_updates(cx));
        assert_eq!(w.toasts_said().len(), 1, "it is looking");
        w.wait(|m| m.news.is_some());
        assert!(w.toasts_said().is_empty() && !w.read(|m| m.settings_open));

        // Nothing newer.
        let mut w = open_at(cx, look, "fresh", "");
        let (said, news) = w.check_answered(None);
        assert!(said.len() == 1 && said[0].0.contains("latest"), "{said:?}");
        assert!(!news);

        // No connection: why, and another try.
        let mut w = open_at(cx, look, "fresh", "");
        let (said, _) = w.check_answered(Some(UpdateFault::Offline("no route".into())));
        assert!(said.len() == 1 && said[0].1, "{said:?}");
    }
}

/// A check nobody asked for opens nothing and says nothing.
#[gpui_kit::test]
fn a_version_found_by_itself_only_lights_the_pill(cx: &mut TestAppContext) {
    let mut w = open_at(cx, Look::Tablo, "fresh", "");
    w.update_model(|m, cx| m.check_update(cx));
    w.wait(|m| m.update.phase == UpdatePhase::Ready);
    assert!(w.read(|m| m.news.is_none()) && w.toasts_said().is_empty());
    assert!(w.on_screen("update-pill"));
}

/// «Что нового» is there at any time: for this version, also in a build that has none to tell.
#[gpui_kit::test]
fn what_is_new_opens_at_any_time(cx: &mut TestAppContext) {
    for state in ["fresh", "unknown", "ready"] {
        let mut w = open_at(cx, Look::Classic, state, "");
        w.update_model(|m, cx| m.open_whats_new(cx));
        assert!(w.on_screen("news-page-scroll") && w.on_screen("news-github"), "{state}");
        assert!(!w.on_screen("news-line"), "{state}: nothing is asked of the person");
        w.update_model(|m, cx| m.close_news(cx));
        assert!(!w.on_screen("news-page-scroll"));
    }
}

/// The first start after an update opens Statistics again if they were open, and only that once.
#[gpui_kit::test]
fn an_update_comes_back_to_the_open_tab(cx: &mut TestAppContext) {
    let demo = DemoBackend::without_clock(DemoOptions::default());
    let prefs = Prefs { reopen_stats: true, ..Prefs::default() };
    let mut w = open_on(cx, Look::Tablo, Arc::new(demo), prefs, StartOptions::default());
    assert!(w.read(|m| m.stats_open && !m.prefs.reopen_stats));
    let mut w = open(cx, Look::Tablo);
    assert!(!w.read(|m| m.stats_open));
}

/// Over something half done the tray's «Обновить» shows the news instead of restarting.
#[gpui_kit::test]
fn the_tray_does_not_restart_over_a_form(cx: &mut TestAppContext) {
    let mut w = open_at(cx, Look::Tablo, "ready", "");
    w.update_model(|m, cx| m.open_create(true, cx));
    let at_once = w.update_model_ret(|m, cx| m.update_from_the_tray(cx));
    assert!(!at_once);
    assert_eq!(w.read(|m| (m.create_open, m.news)), (true, Some(NewsOf::Update)));
    let mut w = open(cx, Look::Tablo);
    w.update_says(|v| v.phase = UpdatePhase::Ready);
    assert!(w.update_model_ret(|m, cx| m.update_from_the_tray(cx)));
}

impl Win {
    fn toasts_said(&mut self) -> Vec<String> {
        self.read(|m| m.toasts.iter().map(|t| t.text.clone()).collect())
    }

    /// Asks for a check and answers it in the same breath: the notes, each with whether it has a button, and
    /// whether the news stand open. The demo's own answer comes after 0.9 s by the real clock, and on a
    /// busy machine it was there before the test had looked.
    fn check_answered(&mut self, fault: Option<UpdateFault>) -> (Vec<(String, bool)>, bool) {
        self.update_model_ret(|m, cx| {
            m.look_for_updates(cx);
            let mut v = m.update.clone();
            (v.phase, v.fault) = (UpdatePhase::Fresh, fault);
            m.on_event(BackendEvent::Update(Box::new(v)), cx);
            (m.toasts.iter().map(|t| (t.text.clone(), t.action.is_some())).collect(), m.news.is_some())
        })
    }
}
