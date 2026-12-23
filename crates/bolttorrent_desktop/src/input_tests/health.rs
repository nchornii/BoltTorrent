//! Round 14, ideas 2 and 4 in the real window: «Здоровье Эфира» opens from where Air's network
//! is shown, its buttons do what they say, and the mark in a row leads to the reason.

use gpui_kit::{Bounds, Modifiers, Pixels, TestAppContext, px};

use super::{Win, air_on, open, open_with};
use crate::{
    api::{Kind, demo::{DemoBackend, DemoOptions, Scenario}},
    model::{DetailsTab, PaneTab, SettingsSection, StartOptions, ViewMode},
    prefs::{Look, Prefs},
    trouble,
};

fn unwell(cx: &mut TestAppContext, look: Look, mode: Kind) -> Win {
    let mut w = open_with(
        cx,
        look,
        Scenario::Unwell,
        Prefs::default(),
        StartOptions::default(),
    );
    w.update_model(|m, cx| m.set_mode(mode, cx));
    w.frames(2);
    w
}

impl Win {
    fn place(&mut self, selector: &str) -> Bounds<Pixels> {
        self.settle();
        let name: &'static str = Box::leak(selector.to_owned().into_boxed_str());
        self.cx
            .debug_bounds(name)
            .unwrap_or_else(|| panic!("nothing drawn as {selector}"))
    }

    fn press_on(&mut self, selector: &str) {
        let at = self.place(selector).center();
        self.cx.simulate_click(at, Modifiers::none());
        self.frames(2);
    }

    fn hash_of(&mut self, part: &str) -> String {
        self.read(|m| {
            m.snap
                .as_ref()
                .and_then(|s| s.torrents.iter().find(|t| t.name.contains(part)))
                .map(|t| t.info_hash.clone())
                .expect("the demo has it")
        })
    }
}

#[gpui_kit::test]
fn it_opens_from_airs_network_and_esc_closes_it(cx: &mut TestAppContext) {
    let mut w = unwell(cx, Look::Tablo, Kind::Air);
    for from in ["hero-adapter", "tb-pill"] {
        w.press_on(from);
        assert!(w.read(|m| m.health_open && m.modal_open()), "{from}");
        assert!(!w.read(|m| m.settings_open), "{from}");
        assert!(w.drawn("health-port-0-0"), "{from}: the way back to the port");
        w.keys("escape");
        assert!(!w.read(|m| m.health_open), "{from}");
        w.frames(2);
    }
    // Intake's network still leads to its settings.
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    w.press_on("tb-pill");
    assert!(w.read(|m| m.settings_open && !m.health_open));
}

#[gpui_kit::test]
fn classic_opens_it_from_the_status_bar_and_the_menu(cx: &mut TestAppContext) {
    let mut w = unwell(cx, Look::Classic, Kind::Intake);
    w.press_on("cl-sb-vpn");
    assert!(w.read(|m| m.health_open));
    w.keys("escape");
    assert!(!w.read(|m| m.health_open));
    w.frames(2);
    w.cx
        .dispatch_action(crate::views::list::actions::ShowHealth);
    w.settle();
    assert!(w.read(|m| m.health_open));
}

/// No adapter was ever chosen: there is nothing to examine, the setting is where it starts.
#[gpui_kit::test]
fn without_an_adapter_it_leads_to_the_setting(cx: &mut TestAppContext) {
    for (look, from) in [(Look::Tablo, "tb-pill"), (Look::Classic, "cl-sb-vpn")] {
        let mut w = open_with(
            cx,
            look,
            Scenario::NoAdapter,
            air_on(),
            StartOptions::default(),
        );
        w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
        assert!(w.read(|m| m.needs_adapter()));
        w.press_on(from);
        assert!(w.read(|m| m.settings_open && !m.health_open), "{from}");
        assert_eq!(w.read(|m| m.settings_section), SettingsSection::Network);
    }
}

/// Another VPN has the name of Air's adapter: the question stands in the health and in the
/// settings, and one press of the answer in either starts Air.
#[gpui_kit::test]
fn another_vpn_is_allowed_with_one_press(cx: &mut TestAppContext) {
    let vpn = |ip: [u8; 4], connection: &str| crate::api::KnownVpn {
        name: "tun0".into(),
        ipv4: Some(ip.into()),
        ipv6: None,
        wireguard: false,
        connection: Some(connection.into()),
    };
    let question = crate::api::VpnQuestion {
        was: vpn([10, 8, 0, 6], "Mullvad"),
        now: vpn([172, 16, 4, 9], "Work"),
    };
    for button in ["health-adapter-0-0", "set-air-vpn-yes"] {
        let demo = std::sync::Arc::new(DemoBackend::without_clock(DemoOptions::default()));
        let mut w = super::open_on(cx, Look::Tablo, demo.clone(), air_on(), StartOptions::default());
        demo.ask_about_vpn(question.clone());
        let asked = |w: &mut Win| w.read(|m| m.snap.as_deref().is_some_and(|s| s.air_question.is_some()));
        w.tick_until("the question", asked);
        w.update_model(|m, cx| match button {
            "health-adapter-0-0" => m.open_health(true, cx),
            _ => m.pick_adapter(cx),
        });
        w.frames(4);
        if button.starts_with("set-") {
            w.scroll_to(button);
        }
        w.press_on(button);
        w.tick_until("Air runs", |w| !asked(w) && w.read(|m| m.snap.as_deref().is_some_and(|s| s.link.is_up())));
        w.frames(2);
        assert!(!w.drawn(button), "{button}: answered");
    }
}

/// «Вернуть порт 51413» and «Убрать у 3» reach the engine, and what they name goes; the private
/// torrent keeps the dead tracker: it has no other.
#[gpui_kit::test]
fn its_buttons_mend_what_they_name(cx: &mut TestAppContext) {
    let mut w = unwell(cx, Look::Tablo, Kind::Air);
    w.update_model(|m, cx| m.open_health(true, cx));
    w.frames(2);
    w.press_on("health-port-0-0");
    w.wait(|m| {
        m.snap
            .as_deref()
            .is_some_and(|s| trouble::port_moved(s, Kind::Air).is_none())
    });
    assert_eq!(
        w.read(|m| m.snap.as_ref().and_then(|s| s.settings.air_port)),
        Some(51413)
    );
    w.frames(2);
    assert!(!w.drawn("health-port-0-0"));

    assert!(w.drawn("health-trackers-0-0"));
    w.press_on("health-trackers-0-0");
    // The window takes the engine's figures once a second by the clock, which stands here: ask
    // the engine itself.
    w.wait(|m| {
        futures::FutureExt::now_or_never(m.backend().snapshot())
            .and_then(Result::ok)
            .is_some_and(|s| trouble::bad_trackers(&s, Kind::Air)[0].hashes.len() == 1)
    });
    assert!(w.read(|m| m.health_open), "it stays to show what changed");
}

/// The journal and the settings open over it, and closing them comes back to it.
#[gpui_kit::test]
fn what_it_opens_lies_over_it(cx: &mut TestAppContext) {
    let mut w = unwell(cx, Look::Tablo, Kind::Air);
    w.update_model(|m, cx| m.open_health(true, cx));
    w.frames(2);
    w.press_on("health-journal");
    assert!(w.read(|m| m.logs_open));
    w.keys("escape");
    assert!(w.read(|m| !m.logs_open && m.health_open));
    w.frames(2);
    w.press_on("health-network");
    assert!(w.read(|m| m.settings_open));
    w.keys("escape");
    assert!(w.read(|m| !m.settings_open && m.health_open));
    w.frames(2);
    w.keys("escape");
    assert!(w.read(|m| !m.health_open));
}

/// The smallest window: the dialog stays inside, and Tab goes round it. (The text size is one for
/// the whole process: the tests beside this one would lay out at 125 % too.)
#[gpui_kit::test]
fn it_fits_a_small_window_and_keeps_tab(cx: &mut TestAppContext) {
    let mut w = unwell(cx, Look::Classic, Kind::Air);
    w.cx.simulate_resize(gpui_kit::size(px(960.), px(640.)));
    w.update_model(|m, cx| m.open_health(true, cx));
    w.frames(3);
    for id in ["health-journal", "health-network", "health-close", "health-again"] {
        let b = w.place(id);
        assert!(
            b.left() >= px(0.) && b.right() <= px(960.) && b.bottom() <= px(640.),
            "{id}: {b:?}"
        );
    }
    let mut seen = 0;
    let mut scrolled = false;
    for _ in 0..12 {
        let below = w.place("health-trackers-0-0");
        crate::theme::key_spot_take();
        w.press("tab");
        let Some(b) = crate::theme::key_spot_take() else {
            continue;
        };
        assert!(
            b.left() >= px(20.) && b.right() <= px(940.),
            "Tab left the window: {b:?}"
        );
        seen += 1;
        if b.center() == below.center() {
            w.frames(2);
            let now = w.place("health-trackers-0-0");
            assert!(now.top() > px(80.) && now.bottom() < px(570.), "{now:?}");
            scrolled = true;
        }
    }
    assert!(w.read(|m| m.health_open));
    assert!(seen >= 8 && scrolled, "{seen} stops, scrolled: {scrolled}");
}

#[gpui_kit::test]
fn a_press_on_the_mark_opens_its_reason(cx: &mut TestAppContext) {
    let mut w = unwell(cx, Look::Tablo, Kind::Intake);
    for part in ["OpenStreetMap", "Kdenlive", "Internet Archive"] {
        let h = w.hash_of(part);
        w.press_on(&format!("row-health-{h}"));
        assert_eq!(
            w.read(|m| m.selected_torrent().map(|t| t.info_hash.clone())),
            Some(h)
        );
        assert_eq!(w.read(|m| m.panel_tab), DetailsTab::Peers, "{part}");
        w.update_model(|m, _| m.panel_tab = DetailsTab::Overview);
    }
    // A healthy download has none.
    let arch = w.hash_of("Arch");
    let name: &'static str = Box::leak(format!("row-health-{arch}").into_boxed_str());
    assert!(!w.drawn(name));

    // The table's state cell has it too.
    w.update_model(|m, cx| m.set_view(ViewMode::Table, cx));
    w.frames(3);
    let h = w.hash_of("Kdenlive");
    w.press_on(&format!("tt-health-{h}"));
    assert_eq!(w.read(|m| m.panel_tab), DetailsTab::Peers);

    // Seeded through the VPN: the silent trackers. In a tab of its own the row is in sight.
    w.update_model(|m, cx| {
        m.set_view(ViewMode::Rows, cx);
        m.edit_tabs(|t| t.merged = false, cx);
        m.set_mode(Kind::Air, cx);
    });
    w.frames(3);
    let h = w.hash_of("Photo archive");
    w.press_on(&format!("row-health-{h}"));
    assert_eq!(w.read(|m| m.panel_tab), DetailsTab::Trackers);
}

#[gpui_kit::test]
fn in_classic_the_mark_turns_the_pane_to_the_peers(cx: &mut TestAppContext) {
    let mut w = unwell(cx, Look::Classic, Kind::Intake);
    let h = w.hash_of("Kdenlive");
    w.press_on(&format!("cl-health-{h}"));
    assert_eq!(w.read(|m| m.pane_tab), PaneTab::Peers);
    assert_eq!(
        w.read(|m| m.selected_torrent().map(|t| t.info_hash.clone())),
        Some(h)
    );
}

/// A download that does well draws as before: nothing in the Normal scenario is marked.
#[gpui_kit::test]
fn a_healthy_list_has_no_marks(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    w.frames(2);
    assert!(w.read(|m| {
        m.snap
            .as_ref()
            .is_some_and(|s| s.torrents.iter().all(|t| crate::mark::mark(t).is_none()))
    }));
}
