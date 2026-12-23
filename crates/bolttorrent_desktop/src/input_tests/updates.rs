//! Updates of BoltTorrent in the real window: the group in Settings from «Проверить» to the new
//! version, the toasts that tell of one, and when the window may restart by itself.

use std::time::Duration;

use gpui_kit::TestAppContext;

use super::{Win, open, open_with};
use crate::{
    api::{
        BackendEvent, FoundUpdate, UpdateFault, UpdateMode, UpdatePhase, UpdatePlace, UpdateView,
        demo::Scenario,
    },
    model::StartOptions,
    prefs::{Look, Prefs},
};

const LONG: Duration = Duration::from_secs(3600);

fn out(phase: UpdatePhase) -> UpdateView {
    UpdateView {
        place: UpdatePlace::Installed,
        phase,
        found: Some(FoundUpdate {
            version: "9.1.0".into(),
            size: 60_000_000,
            news: Default::default(),
        }),
        ..UpdateView::default()
    }
}

impl Win {
    fn news(&mut self, v: UpdateView) {
        self.update_model(|m, cx| m.on_event(BackendEvent::Update(Box::new(v)), cx));
    }

    fn mode(&mut self, mode: UpdateMode) {
        self.update_model(|m, cx| {
            m.save_app_settings("", |a| a.behaviour.updates = mode, cx);
        });
    }

    fn toasts(&mut self) -> Vec<(String, bool)> {
        self.read(|m| m.toasts.iter().map(|t| (t.text.clone(), t.action.is_some())).collect())
    }
}

/// Check, download and restart with the one button of the row, in both looks; the new version
/// says it is there.
#[gpui_kit::test]
fn one_button_leads_to_the_new_version(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.mode(UpdateMode::Ask);
        w.update_model(|m, cx| m.show_updates(crate::views::settings::updates::UPDATE_ROW, cx));
        w.frames(3);
        w.click_at("set-update-go");
        w.wait(|m| m.update.phase == UpdatePhase::Found);
        w.frames(3);
        w.click_at("set-update-go");
        w.wait(|m| m.update.phase == UpdatePhase::Ready);
        w.frames(3);
        assert!(w.toasts().is_empty(), "{look:?}: the row says it, and the pill");
        let before = w.read(|m| m.update.current.clone());
        w.click_at("set-update-go");
        w.wait(|m| m.update.updated_from.is_some());
        assert_eq!(w.read(|m| m.update.updated_from.clone()), Some(before));
        assert_eq!(w.toasts().len(), 1, "{look:?}: it says that it was updated");
    }
}

/// With «Устанавливать» one press on «Проверить» is enough.
#[gpui_kit::test]
fn a_check_goes_on_to_the_download_by_itself(cx: &mut TestAppContext) {
    let start = StartOptions {
        open: Some("updates".into()),
        ..StartOptions::default()
    };
    let mut w = open_with(cx, Look::Tablo, Scenario::Normal, Prefs::default(), start);
    w.frames(3);
    w.click_at("set-update-go");
    w.wait(|m| m.update.phase == UpdatePhase::Ready);
}

/// The pill tells of a version and stays; notes come only for what the person has to hear.
#[gpui_kit::test]
fn a_note_comes_only_for_what_went_wrong(cx: &mut TestAppContext) {
    for mode in [UpdateMode::Auto, UpdateMode::Ask] {
        let mut w = open(cx, Look::Tablo);
        w.mode(mode);
        w.news(out(UpdatePhase::Found));
        w.news(out(UpdatePhase::Downloading { done: 1, total: 2 }));
        w.news(out(UpdatePhase::Ready));
        assert!(w.toasts().is_empty(), "{mode:?}");
    }

    // A failed check is the row's matter, a failed installation is everybody's.
    let mut w = open(cx, Look::Tablo);
    let offline = Some(UpdateFault::Offline("no route".into()));
    w.news(UpdateView { fault: offline, ..UpdateView::default() });
    assert!(w.toasts().is_empty());
    let failed = UpdateView { fault: Some(UpdateFault::Install(Some(8))), ..out(UpdatePhase::Ready) };
    w.news(failed.clone());
    w.news(failed);
    let said = w.toasts();
    assert!(said.len() == 1 && said[0].1, "once, with a way on: {said:?}");
    // The news say it at their foot: the note over them would say it twice.
    w.update_model(|m, cx| m.open_news(cx));
    assert!(w.toasts().is_empty());
}

#[gpui_kit::test]
fn the_window_restarts_alone_only_when_nobody_is_looking(cx: &mut TestAppContext) {
    let mut w = open_with(
        cx,
        Look::Tablo,
        Scenario::Empty,
        Prefs::default(),
        StartOptions::default(),
    );
    let may = |w: &mut Win, unseen: Duration| w.read(|m| m.may_update_alone(unseen));
    assert!(!may(&mut w, LONG), "nothing is downloaded");
    w.news(out(UpdatePhase::Ready));
    assert!(may(&mut w, LONG));
    assert!(!may(&mut w, Duration::from_secs(60)), "a minute in the tray is not long");

    w.mode(UpdateMode::Ask);
    assert!(!may(&mut w, LONG), "the user wanted to be asked");
    w.mode(UpdateMode::Auto);
    w.news(UpdateView { alone: false, ..out(UpdatePhase::Ready) });
    assert!(!may(&mut w, LONG), "it has failed twice already");
    w.news(UpdateView { place: UpdatePlace::Portable, ..out(UpdatePhase::Ready) });
    assert!(!may(&mut w, LONG), "a portable copy");
    w.news(out(UpdatePhase::Ready));

    w.update_model(|m, cx| m.open_create(true, cx));
    assert!(!may(&mut w, LONG), "a form is open");
    w.update_model(|m, cx| m.open_create(false, cx));
    assert!(may(&mut w, LONG));
    // Whatever is open over the list waits for the person: Settings, what a search found, the news.
    w.update_model(|m, cx| m.open_settings(true, None, cx));
    assert!(!may(&mut w, LONG), "a page of Settings");
    w.update_model(|m, cx| m.open_settings(false, None, cx));
    w.update_model(|m, cx| m.open_search(true, cx));
    assert!(!may(&mut w, LONG), "a search");
    w.update_model(|m, cx| m.open_search(false, cx));
    w.update_model(|m, cx| m.set_search("sintel".into(), cx));
    assert!(!may(&mut w, LONG), "words in the filter");
    w.update_model(|m, cx| m.set_search(String::new(), cx));
    assert!(may(&mut w, LONG));
    w.update_model(|m, _| {
        let mut s = m.snap.as_deref().expect("a snapshot").clone();
        s.down_bps = 3_000_000;
        m.snap = Some(std::sync::Arc::new(s));
    });
    assert!(!may(&mut w, LONG), "something is coming in");

    // In sight, the clock of «out of sight» does not run.
    w.update_model(|m, cx| m.update_alone(cx));
    assert_eq!(w.read(|m| m.update.phase.clone()), UpdatePhase::Ready);
}
