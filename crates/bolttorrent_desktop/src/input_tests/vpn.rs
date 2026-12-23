//! Seeding through a VPN is an extra: off, the window is an ordinary torrent client and nothing
//! in it speaks of Air, its adapter or a second network; on, everything of it is there.

use gpui_kit::{
    AppContext as _, AvailableSpace, Context, Entity, IntoElement, ParentElement as _, Point, Render,
    TestAppContext, Window, div,
};

use super::{Win, air_on, open, open_with};
use crate::{
    api::{Kind, demo::Scenario},
    model::{AIR_ROW, AppModel, SettingsSection, StartOptions},
    prefs::{Look, Prefs},
    tabs::TabId,
    views::{fixes, palette::PaletteView, settings, title_bar},
};

fn plain(cx: &mut TestAppContext, look: Look, prefs: Prefs) -> Win {
    let mut w = open_with(cx, look, Scenario::Plain, prefs, StartOptions::default());
    w.settle();
    w
}

/// Whether `text` speaks of Air or of the two networks, in either language.
fn of_air(text: &str) -> bool {
    let text = text.to_lowercase();
    ["эфир", "приёмн", "vpn", "kill switch", "обычная сеть", "regular network"]
        .iter()
        .any(|w| text.contains(w))
        || text
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "air" || w == "intake")
}

/// Asks Settings for its rows while it is drawn: pages are built only then.
struct Ask {
    of: Entity<settings::SettingsView>,
    word: String,
    rows: Vec<String>,
}

impl Render for Ask {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let word = self.word.clone();
        self.rows = self
            .of
            .update(cx, |v, cx| settings::rows_saying(v, &word, window, cx));
        div()
    }
}

/// The rows of Settings that say a word starting with `q`.
fn settings_rows(w: &mut Win, q: &str) -> Vec<String> {
    let model = w.model.clone();
    let ask = w.cx.update(|_, cx| {
        let of = cx.new(|cx| settings::SettingsView::new(model, cx));
        cx.new(|_| Ask {
            of,
            word: q.to_owned(),
            rows: Vec::new(),
        })
    });
    let draw = |w: &mut Win| {
        w.cx.draw(Point::default(), AvailableSpace::min_size(), |_, _| div().child(ask.clone()));
        w.settle();
    };
    // The first time it asks the engine for what some pages load.
    draw(w);
    std::thread::sleep(std::time::Duration::from_millis(200));
    draw(w);
    w.cx.update(|_, cx| ask.read(cx).rows.clone())
}

#[gpui_kit::test]
fn an_ordinary_client_says_nothing_of_air(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = plain(cx, look, Prefs::default());
        assert!(w.read(|m| !m.air_on() && m.merged() && m.mode == Kind::Intake));
        assert!(w.read(|m| !m.needs_adapter()));
        assert_eq!(w.read(|m| m.tabs().shown()), [TabId::All, TabId::Stats]);

        for said in w.read(title_bar::pill_words) {
            assert!(!of_air(&said), "the title bar: {said}");
        }
        for f in w.read(fixes::of) {
            assert!(f.net == Kind::Intake && !of_air(&f.title) && !of_air(&f.text), "{}", f.title);
        }
        for e in w.read(|m| m.snap.as_ref().unwrap().torrents.clone()) {
            assert_eq!(e.kind, Kind::Intake, "{}", e.name);
        }
        // The palette: one command, the one that turns it on.
        let model = w.model.clone();
        let words = w.cx.update(|_, cx| {
            let v = cx.new(|cx| PaletteView::new(model, cx));
            v.read(cx).every(cx)
        });
        let said: Vec<_> = words.iter().filter(|x| of_air(x)).collect();
        assert_eq!(said.len(), 1, "{said:?}");
        // Classic's own places for the networks.
        if look == Look::Classic {
            w.frames(2);
            assert!(w.drawn("cl-sec-status"));
            assert!(!w.drawn("cl-sec-net") && !w.drawn("cl-sb-vpn"));
            w.update_model(|m, cx| m.set_air(true, cx));
            w.frames(2);
            assert!(w.drawn("cl-sec-net") && w.drawn("cl-sb-vpn"));
        }
    }
}

#[gpui_kit::test]
fn settings_without_it_have_the_switch_alone(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo, Prefs::default());
    for word in ["эфир", "air", "приёмн", "intake", "kill"] {
        let rows = settings_rows(&mut w, word);
        assert!(rows.iter().all(|r| r == AIR_ROW), "{word}: {rows:?}");
    }
    assert_eq!(settings_rows(&mut w, "эфир"), [AIR_ROW]);
    // The regular network may be bound to a VPN's adapter too, as in any client.
    let rows = settings_rows(&mut w, "vpn");
    assert!(
        rows.iter().all(|r| r == AIR_ROW || r == "set-in-adapter"),
        "{rows:?}"
    );
    w.update_model(|m, cx| m.open_settings(true, Some(SettingsSection::Layout), cx));
    assert!(w.drawn("lay-tabs-row") && !w.drawn("lay-tabs-split"));
}

/// The checks at once count Air's torrents too (issue #17): once it is on, the setting says so.
#[gpui_kit::test]
fn the_checks_at_once_count_air_once_it_is_on(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo, Prefs::default());
    let says = |w: &mut Win| settings_rows(w, "vpn").iter().any(|r| r == "set-num-MaxChecking");
    assert!(!says(&mut w));
    w.update_model(|m, cx| m.set_air(true, cx));
    assert!(says(&mut w));
}

/// Turned on in Settings, its rows come under the switch; «Отменить» turns it off again.
#[gpui_kit::test]
fn the_switch_brings_its_rows(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo, Prefs::default());
    w.update_model(|m, cx| m.open_air_setting(cx));
    w.frames(6);
    assert!(w.drawn(AIR_ROW) && !w.drawn("set-air-adapter"));
    w.click_at(AIR_ROW);
    w.frames(3);
    assert!(w.read(|m| m.air_on()));
    assert!(w.drawn("set-air-adapter") && w.drawn("set-air-port-row"));
    assert!(w.read(AppModel::needs_adapter), "none was chosen yet");
    w.undo_until("«Отменить» turns it off again", |w| w.read(|m| !m.air_on()));
    assert!(!w.drawn("set-air-adapter"));
}

/// Off until it was used or turned on; with torrents seeded there it can't be turned off.
#[gpui_kit::test]
fn when_it_is_on(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo, Prefs::default());
    assert!(w.read(|m| !m.air_on()), "never used");
    w.update_model(|m, cx| m.set_air(true, cx));
    assert!(w.read(|m| m.air_on()));
    w.update_model(|m, cx| m.set_air(false, cx));
    assert!(w.read(|m| !m.air_on()), "nothing is seeded there: it goes");

    let worked = Prefs {
        air_worked: true,
        ..Prefs::default()
    };
    let mut w = plain(cx, Look::Tablo, worked.clone());
    assert!(w.read(|m| m.air_on()), "its adapter was up once");
    let off = Prefs {
        air: Some(false),
        ..worked
    };
    let mut w = plain(cx, Look::Tablo, off);
    assert!(w.read(|m| !m.air_on()), "turned off since");
    let mut w = plain(cx, Look::Tablo, air_on());
    assert!(w.read(|m| m.air_on()));

    let mut w = open(cx, Look::Tablo);
    assert!(w.read(|m| m.air_torrents() > 0 && m.air_on()));
    w.update_model(|m, cx| m.set_air(false, cx));
    assert!(w.read(|m| m.air_on()), "its torrents have nowhere else to go");
    // And the switch of Settings says so instead of working.
    w.update_model(|m, cx| m.open_air_setting(cx));
    w.frames(6);
    w.click_at(AIR_ROW);
    assert!(w.read(|m| m.air_on()));
    assert!(!w.drawn("set-saved-undo"));
}

/// Split tabs are for two networks: without the second there is one list, and the choice is
/// back with it. Moving the tabs meanwhile does not undo the choice.
#[gpui_kit::test]
fn the_split_waits_while_it_is_off(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo, super::split(air_on()));
    assert_eq!(w.read(|m| m.tabs().shown()).len(), 3);
    w.update_model(|m, cx| m.set_air(false, cx));
    assert_eq!(w.read(|m| m.tabs().shown()), [TabId::All, TabId::Stats]);
    w.update_model(|m, cx| m.edit_tabs(|t| t.step(TabId::Stats, true), cx));
    assert_eq!(w.read(|m| m.tabs().shown()), [TabId::Stats, TabId::All]);
    w.update_model(|m, cx| m.set_air(true, cx));
    assert_eq!(w.read(|m| m.tabs().shown()).len(), 3);
}
