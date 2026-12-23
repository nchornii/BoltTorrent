//! Round 25: how much time the speed charts show, in the real window: the button on the speed
//! tile, its right-click menu, the commands, Classic's speed tab and the details panel's chart.

use gpui_kit::{AppContext as _, Modifiers, MouseButton, TestAppContext, point, px};

use super::{Win, open, open_with};
use crate::{
    api::{ChartSpan, Kind, StateName, demo::Scenario},
    model::{PaneTab, StartOptions},
    prefs::{Look, Prefs},
    views::palette::PaletteView,
};

impl Win {
    fn span(&mut self) -> ChartSpan {
        self.read(|m| m.chart_span())
    }

    /// Drags over the chart from `a` to `b`, shares of its width.
    fn drag_chart(&mut self, a: f32, b: f32) {
        self.settle();
        let r = self.cx.debug_bounds("hero-chart").expect("the chart is drawn");
        let at = |x: f32| point(r.left() + r.size.width * x, r.bottom() - px(8.));
        let none = Modifiers::none();
        self.cx.simulate_mouse_move(at(a), None, none);
        self.cx.simulate_mouse_down(at(a), MouseButton::Left, none);
        self.cx.simulate_mouse_move(at(b), MouseButton::Left, none);
        self.cx.simulate_mouse_up(at(b), MouseButton::Left, none);
        self.frames(2);
    }
}

/// «30 мин ⌄» opens a menu of the spans; the pick changes the chart and is there at the next
/// start, for both tiles. The wheel over the chart changes nothing.
#[gpui_kit::test]
fn the_tiles_button_picks_how_much_time_the_chart_shows(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("sb-chart-span-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("window.json");
    let mut w = open(cx, Look::Tablo);
    let path = file.clone();
    w.update_model(|m, _| m.keep_prefs_in(path));
    assert_eq!(w.span(), ChartSpan::HalfHour);
    w.click_at("hero-span");
    assert_eq!(w.span(), ChartSpan::HalfHour, "a click opens the menu, it does not pick");
    assert!(w.drawn("hero-menu"));
    // Five down: the week.
    w.keys("down down down down down enter");
    assert_eq!(w.span(), ChartSpan::Week);
    assert!(!w.read(|m| m.history_of(ChartSpan::Week).unwrap().up.is_empty()));
    w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
    assert_eq!(w.span(), ChartSpan::Week);
    let saved = Prefs::from_json(&std::fs::read_to_string(&file).unwrap());
    assert_eq!(saved.charts.tile, ChartSpan::Week);

    // Esc leaves it as it was.
    w.click_at("hero-span");
    w.keys("down escape");
    assert_eq!(w.span(), ChartSpan::Week);
    let at = w.cx.debug_bounds("hero-chart").unwrap().center();
    w.cx.simulate_event(gpui_kit::ScrollEvent {
        position: at,
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-120.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui_kit::TouchPhase::Moved,
        source: gpui_kit::ScrollSource::Pointer,
    });
    w.settle();
    assert_eq!(w.span(), ChartSpan::Week);

    // The right click on the chart has the same choices first, then the tile's own.
    w.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    w.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    w.frames(2);
    assert!(w.drawn("hero-menu"));
    w.keys("down enter");
    assert_eq!(w.span(), ChartSpan::HalfHour);
    assert!(w.read(|m| m.trends.is_empty()), "nothing is kept for a chart nobody sees");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A window.json of before has no span, and one from a newer build may have another word.
#[test]
fn an_old_or_odd_window_json_shows_the_half_hour() {
    for text in ["{}", r#"{"chart_span":"1y","speed_tab_span":7}"#, r#"{"chart_span":null}"#] {
        let p = Prefs::from_json(text);
        assert_eq!((p.charts.tile, p.charts.pane), (ChartSpan::HalfHour, None), "{text}");
    }
    let p = Prefs::from_json(r#"{"chart_span":"30d","speed_tab_span":"3h"}"#);
    assert_eq!((p.charts.tile, p.charts.pane), (ChartSpan::Month, Some(ChartSpan::Hours3)));
    assert!(!p.charts.pane_all && Prefs::from_json(r#"{"speed_tab_all":true}"#).charts.pane_all);
}

/// The brush answers «who» on every span, in whole steps; another span lets the stretch go.
#[gpui_kit::test]
fn the_brush_tells_who_moved_the_most_on_every_span(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
    for span in ChartSpan::ALL {
        w.update_model(|m, cx| m.set_chart(crate::model_chart::ChartAt::Tile, Some(span), cx));
        w.frames(2);
        assert_eq!(w.span(), span);
        assert!(w.read(|m| m.brush.is_none()), "{span:?}: the last stretch went");
        w.drag_chart(0.6, 0.9);
        let b = w.read(|m| m.brush).unwrap_or_else(|| panic!("{span:?}: nothing picked"));
        assert_eq!((b.from % span.step(), (b.to + 1) % span.step()), (0, 0), "{span:?}");
        let third = span.secs() * 3 / 10;
        assert!((b.to - b.from).abs_diff(third) < third / 5, "{span:?}: {b:?}");
        let air = w.read(|m| m.shares.as_ref().unwrap().iter().filter(|s| s.air).count());
        assert!(air > 1, "{span:?}: {air}");
        assert!(w.drawn("hero-bubble"));
        w.keys("escape");
        assert!(w.read(|m| m.brush.is_none()));
        // A click picks nothing.
        w.drag_chart(0.5, 0.5);
        assert!(w.read(|m| m.brush.is_none()));
        // By the keys too: from now a sixth of the span back.
        w.keys("shift-pageup");
        let b = w.read(|m| m.brush).expect("picked from the keyboard");
        assert!((b.to - b.from).abs_diff(span.secs() / 6) <= 2 * span.step(), "{span:?}: {b:?}");
        w.keys("escape");
    }
}

/// Every second that comes moves the long charts along too.
#[gpui_kit::test]
fn the_long_chart_goes_on_with_the_seconds(cx: &mut TestAppContext) {
    let demo = std::sync::Arc::new(crate::api::demo::DemoBackend::without_clock(Default::default()));
    let start = StartOptions { chart: Some(ChartSpan::Hours3), ..StartOptions::default() };
    let mut w = super::open_on(cx, Look::Tablo, demo.clone(), Prefs::default(), start);
    w.wait(|m| m.history_of(ChartSpan::Hours3).is_some());
    let of = |m: &crate::model::AppModel| {
        let h = m.history_of(ChartSpan::Hours3).unwrap();
        (h.end_unix, h.down.iter().sum::<u64>(), h.down.len())
    };
    let (end, sum, n) = w.read(of);
    for _ in 0..15 {
        demo.tick();
    }
    w.wait(|m| m.history_of(ChartSpan::Hours3).unwrap().end_unix >= end + 15);
    let (_, now, len) = w.read(of);
    assert_eq!(len, n);
    assert!(now != sum);
}

/// The commands offer the spans to who looks for them, where the tile is drawn.
#[gpui_kit::test]
fn the_commands_pick_a_span(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let words = |w: &mut Win, q: &str| -> Vec<String> {
        let (model, q) = (w.model.clone(), q.to_owned());
        w.cx.update(|_, cx| {
            let v = cx.new(|cx| PaletteView::new(model, cx));
            v.update(cx, |v, cx| {
                v.look_for(&q);
                v.words(cx)
            })
        })
    };
    let chart = |v: &[String]| v.iter().filter(|s| s.starts_with("Speed chart:") || s.starts_with("График скорости:")).count();
    assert_eq!(chart(&words(&mut w, "")), 0);
    assert_eq!(chart(&words(&mut w, "график")), 6);
    let week = words(&mut w, "speed chart: week");
    assert_eq!(chart(&week), 1, "{week:?}");
    w.update_model(|m, cx| m.toggle_hero_compact(cx));
    assert_eq!(chart(&words(&mut w, "график")), 0, "no chart to show it");
}

/// Classic's speed tab about all torrents has the same spans and its own five minutes.
#[gpui_kit::test]
fn the_speed_tab_of_classic_keeps_a_span_of_its_own(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| {
        m.pane_tab = PaneTab::Speed;
        cx.notify();
    });
    w.click_at("speed-all");
    w.frames(1);
    assert_eq!(w.read(|m| m.prefs.charts.pane), None);
    w.click_at("speed-span-24h");
    assert_eq!(w.read(|m| m.prefs.charts.pane), Some(ChartSpan::Day));
    assert!(w.read(|m| m.history_of(ChartSpan::Day).is_some()));
    assert_eq!(w.span(), ChartSpan::HalfHour, "Tablo's tile is not touched");
    w.click_at("speed-span-5m");
    assert_eq!(w.read(|m| m.prefs.charts.pane), None);
}

/// The details panel's chart: a week by the quarter of a day, a month by the day.
#[gpui_kit::test]
fn the_panels_chart_shows_a_week_and_a_month(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let hash = w.read(|m| {
        let of = |t: &&&crate::api::Torrent| t.kind == Kind::Air && t.state == StateName::Seeding;
        let list = m.torrents_of(Kind::Air);
        list.iter().find(of).expect("a seed").info_hash.clone()
    });
    w.update_model(|m, cx| m.open_details(Some(hash), None, cx));
    for (id, bars) in [
        ("panel-span-week", "panel-bar-27"),
        ("panel-span-month", "panel-bar-29"),
        ("panel-span-day", "panel-bar-23"),
    ] {
        w.click_at(id);
        w.frames(2);
        assert!(w.drawn(bars), "{id}");
    }
    assert!(!w.drawn("panel-bar-24"));
}

/// A first start: no history anywhere, and the chart and its button are there all the same.
#[gpui_kit::test]
fn an_empty_history_draws_on_every_span(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        for span in [ChartSpan::HalfHour, ChartSpan::Month] {
            let start = StartOptions { chart: Some(span), ..StartOptions::default() };
            let mut w = open_with(cx, look, Scenario::Empty, Prefs::default(), start);
            w.update_model(|m, _| m.pane_tab = PaneTab::Speed);
            w.frames(2);
            if look == Look::Tablo {
                assert!(w.drawn("hero-span") && w.drawn("hero-chart"));
                w.drag_chart(0.2, 0.8);
            }
        }
    }
}
