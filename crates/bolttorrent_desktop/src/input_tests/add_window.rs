//! Issue #58: a link opened while BoltTorrent is in the tray brings up the add dialog alone, in a
//! small window of its own.

use gpui_kit::{AnyWindowHandle, TestAppContext};

use super::*;
use crate::{
    api::Source,
    i18n::L,
    model_gate::TOLD,
    shell::Task,
    views::{add_window, mini, popout, session_ctl},
};

const FILE: &str = "C:\\Users\\you\\Downloads\\Fedora-Workstation-Live-43.torrent";

fn link(n: u8) -> String {
    format!("magnet:?xt=urn:btih:{n:040x}&dn=Torrent+{n}")
}

/// BoltTorrent with its main window in the tray.
fn in_the_tray(cx: &mut TestAppContext, look: Look) -> Win {
    let w = with_windows(cx, look);
    mini::IN_TRAY.set(true);
    w
}

/// BoltTorrent with all that `app::run` sets up around its main window.
fn with_windows(cx: &mut TestAppContext, look: Look) -> Win {
    let demo = DemoBackend::without_clock(DemoOptions { theme: ThemePref::Dark, ..Default::default() });
    with_demo(cx, look, Arc::new(demo))
}

fn with_demo(cx: &mut TestAppContext, look: Look, demo: Arc<DemoBackend>) -> Win {
    mini::IN_TRAY.set(false);
    TOLD.take();
    let mut w = open_on(cx, look, demo, Prefs::default(), StartOptions::default());
    let model = w.model.clone();
    w.cx.update(|window, cx| {
        let main = window.window_handle();
        #[cfg(target_os = "linux")]
        crate::app::remember_main(cx);
        mini::init(cx, Some(main), model.clone(), false);
        popout::init(cx, model.clone(), false);
        add_window::init(cx, model, false);
    });
    w
}

impl Win {
    fn main(&mut self) -> AnyWindowHandle {
        self.cx.update(|window, _| window.window_handle())
    }

    /// What `route_launch` brings from a second start.
    fn launched(&mut self, items: &[&str]) {
        let items: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
        self.update_model(|m, cx| m.opened_with(&items, cx));
        self.tick_a_little();
    }

    /// The window waits a moment for a file to be read before it comes up.
    fn tick_a_little(&mut self) {
        for _ in 0..20 {
            self.cx.executor().advance_clock(Duration::from_millis(50));
            self.cx.run_until_parked();
        }
    }

    fn others(&mut self) -> Vec<AnyWindowHandle> {
        let main = self.main();
        self.cx.windows().into_iter().filter(|w| *w != main).collect()
    }

    /// The small window, to be looked at and used like any other.
    fn small(&mut self) -> Win {
        let others = self.others();
        assert_eq!(others.len(), 1, "one small window");
        let cx = VisualTestContext::from_window(others[0], &self.cx);
        Win { cx, model: self.model.clone(), boxes: self.boxes.clone() }
    }

    fn in_front(&mut self) -> Option<AnyWindowHandle> {
        self.cx.update(|_, cx| cx.active_window())
    }

    fn height(&mut self) -> f32 {
        self.cx.update(|window, _| window.bounds().size.height.as_f32())
    }
}

/// Only the dialog comes up, with the keys; Escape, and there is no window again.
#[gpui_kit::test]
fn a_link_brings_the_dialog_alone(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        for item in [link(1).as_str(), FILE] {
            let mut w = in_the_tray(cx, look);
            w.launched(&[item]);
            let mut small = w.small();
            assert_eq!(w.in_front(), Some(small.main()), "{look:?}: it is in front");
            assert!(small.drawn("g-start") && !w.drawn("g-start"), "{look:?}");
            assert!(w.read(|m| !m.modal_open()), "the main window has no dialog");
            small.keys("escape");
            w.tick_a_little();
            assert!(w.others().is_empty() && w.read(|m| m.gate.is_none()), "{look:?}");
            assert_ne!(w.in_front(), Some(w.main()), "it stays in the tray");
            w.cx.update(|window, _| window.remove_window());
        }
    }
}

/// What comes while it is open joins it, and brings it to the front; its cross puts all away.
#[gpui_kit::test]
fn another_link_joins_the_window(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.launched(&[&link(1)]);
    let main = w.main();
    w.cx.update_window(main, |_, window, _| window.activate_window()).unwrap();
    w.launched(&[&link(2), FILE]);
    let mut small = w.small();
    assert!(small.here("g-one-0") && small.here("g-one-2"));
    assert_eq!(w.in_front(), Some(small.main()));
    // The same link once more: it is there already, and in sight.
    w.launched(&[&link(2)]);
    assert!(!small.here("g-one-3"));
    // What its cross does.
    w.cx.update(|_, cx| add_window::cancel(cx));
    w.tick_a_little();
    assert!(w.others().is_empty());
    assert!(w.read(|m| m.gate.is_none() && m.inbox.is_empty()));
}

/// With the main window on screen nothing is different: the dialog lies over it.
#[gpui_kit::test]
fn an_open_window_keeps_its_dialog(cx: &mut TestAppContext) {
    let mut w = with_windows(cx, Look::Tablo);
    w.launched(&[&link(1)]);
    assert!(w.others().is_empty());
    assert_eq!(w.in_front(), Some(w.main()), "and it comes to the front");
    assert!(w.drawn("g-start") && w.read(|m| m.modal_open()));
    // Into the tray with the dialog in it: the next link gets it out of there.
    mini::IN_TRAY.set(true);
    w.launched(&[&link(2)]);
    let mut small = w.small();
    assert!(small.here("g-one-0") && small.here("g-one-1") && !w.here("g-one-0"));
}

/// Downloaded from there, it is in the list, and BoltTorrent is still in the tray. Nothing about
/// it waits in the main window for the day that is opened.
#[gpui_kit::test]
fn a_download_starts_from_the_small_window(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_shown(false, cx));
    let had = w.read(|m| m.snap.as_ref().unwrap().torrents.len());
    w.launched(&[FILE]);
    let mut small = w.small();
    small.tick_until("the file is read", |s| s.drawn("g-more") && s.here("g-file-0"));
    small.keys("enter");
    w.tick_until("it is in the list", |w| {
        w.read(|m| m.snap.as_ref().unwrap().torrents.len()) == had + 1
    });
    w.tick_a_little();
    assert!(w.others().is_empty());
    assert_ne!(w.in_front(), Some(w.main()));
    assert!(w.read(|m| m.toasts.is_empty()), "nobody was there to read it");
    assert_eq!(TOLD.take(), Vec::<String>::new(), "Settings say whether to tell of a new torrent");
}

/// One that is refused keeps the window, which says why.
#[gpui_kit::test]
fn a_refusal_is_said_in_the_small_window(cx: &mut TestAppContext) {
    let demo = DemoBackend::without_clock(DemoOptions { theme: ThemePref::Dark, ..Default::default() });
    let demo = Arc::new(demo);
    let mut w = with_demo(cx, Look::Tablo, demo.clone());
    mini::IN_TRAY.set(true);
    w.update_model(|m, cx| m.set_shown(false, cx));
    w.launched(&[FILE]);
    let mut small = w.small();
    small.tick_until("the file is read", |s| s.here("g-file-0"));
    demo.refuse_next("The disk is full");
    small.keys("enter");
    small.tick_until("it says why", |s| s.here("g-trouble"));
    assert!(w.read(|m| m.gate.is_some() && m.toasts.is_empty()));
    small.cx.simulate_keystrokes("enter");
    w.tick_until("the second time it goes", |w| w.read(|m| m.gate.is_none()));
}

/// Pressed before the files were found, the search goes on in the tray. That it failed is told in
/// a notification: there is no window to say it in.
#[gpui_kit::test]
fn a_search_that_fails_in_the_tray_is_told(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_shown(false, cx));
    w.launched(&["magnet:?xt=urn:btih:5a8062c076fa85e8056451c0d9aa04349ae27909&dn=nobody"]);
    w.small().keys("enter");
    w.tick_a_little();
    assert!(w.others().is_empty(), "nobody waits for the files");
    // The demo looks for a link's files for a second and a half.
    std::thread::sleep(Duration::from_millis(1500));
    w.tick_until("a notification", |_| TOLD.with_borrow(|t| !t.is_empty()));
    let told = TOLD.take();
    assert_eq!(told.len(), 1);
    assert!(told[0].contains("nobody"), "{told:?}");
}

/// A torrent that is there already leads to its row, which is in the main window.
#[gpui_kit::test]
fn show_in_the_list_opens_the_main_window(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.launched(&["C:\\Users\\you\\Downloads\\Arch Linux 2026.12.01.torrent"]);
    let mut small = w.small();
    small.tick_until("it is known", |s| s.drawn("g-twin"));
    // Its window is gone with the press.
    let at = small.cx.debug_bounds("g-start").unwrap().center();
    small.cx.simulate_click(at, Modifiers::none());
    w.tick_a_little();
    assert!(w.others().is_empty());
    assert_eq!(w.in_front(), Some(w.main()));
    let name = w.read(|m| m.selected_torrent().map(|t| t.name.clone()));
    assert_eq!(name.as_deref(), Some("Arch Linux 2026.12.01"));
}

/// The lock is not passed by: the main window comes up and asks for the password first.
#[gpui_kit::test]
fn a_locked_window_asks_for_its_password_first(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    super::lock(&mut w);
    w.launched(&[&link(1)]);
    assert!(w.others().is_empty() && w.read(|m| m.gate.is_none()));
    assert_eq!(w.in_front(), Some(w.main()));
    // It comes over a small window that is open, too.
    w.update_model(|m, cx| session_ctl::set_locked(m, false, cx));
    w.update_model(|m, cx| m.cancel_all_gates(cx));
    w.launched(&[&link(2)]);
    w.small();
    super::lock(&mut w);
    w.tick_a_little();
    assert!(w.others().is_empty());
    mini::IN_TRAY.set(false);
    w.update_model(|m, cx| session_ctl::set_locked(m, false, cx));
    w.tick_a_little();
    assert!(w.others().is_empty() && w.drawn("g-start"), "the main window has it then");
}

/// The first start asks how BoltTorrent is to look: before the first torrent, not after it.
#[gpui_kit::test]
fn the_choice_of_the_look_comes_first(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.update_model(|m, _| m.picking_look = true);
    w.launched(&[&link(1)]);
    assert!(w.others().is_empty());
    assert_eq!(w.in_front(), Some(w.main()));
}

/// "Show the add dialog" off: no window at all, and a notification says that the click worked.
#[gpui_kit::test]
fn what_is_added_without_asking_opens_nothing(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_shown(false, cx));
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    let mut adding = w.read(|m| m.snap.as_ref().unwrap().settings.adding.clone());
    adding.show_dialog = false;
    let call = w.read(|m| m.backend().set_adding(adding));
    w.update_model(|m, cx| m.act("", call, cx).detach());
    w.wait(|m| !m.snap.as_ref().unwrap().settings.adding.show_dialog);
    // The demo's Settings ask for a notification of every torrent: that one comes from the engine.
    let had = w.read(|m| m.snap.as_ref().unwrap().torrents.len());
    w.launched(&["C:\\Users\\you\\Downloads\\Debian 13.torrent"]);
    w.tick_until("it is added", |w| w.read(|m| m.snap.as_ref().unwrap().torrents.len()) == had + 1);
    assert_eq!(TOLD.take(), Vec::<String>::new());
    let mut alerts = futures::executor::block_on(w.read(|m| m.backend().alerts())).unwrap();
    alerts.added = false;
    futures::executor::block_on(w.read(|m| m.backend().set_alerts(alerts, None))).unwrap();
    w.launched(&[FILE]);
    w.tick_until("a notification", |_| TOLD.with_borrow(|t| !t.is_empty()));
    let words = L("Added: Fedora-Workstation-Live-43", "Добавлено: Fedora-Workstation-Live-43");
    assert_eq!(TOLD.take(), [words]);
    assert!(w.others().is_empty());
    assert_ne!(w.in_front(), Some(w.main()));
}

/// «Add torrent…» of the tray's menu: the same window, on its first page, the caret in the box.
#[gpui_kit::test]
fn the_trays_menu_opens_the_same_window(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Classic);
    w.update_model(|m, cx| crate::app::apply_shell_task(Task::Add, m, cx));
    w.tick_a_little();
    let mut small = w.small();
    let names = ["magnet:?… or any https:// link", "magnet:?… или ссылка https://"];
    assert!(small.find(&names).focused(&mut small.cx));
    // Pressed again, it is the one that is open.
    w.update_model(|m, cx| crate::app::apply_shell_task(Task::Add, m, cx));
    w.tick_a_little();
    small.clip(&link(7));
    small.keys("ctrl-v");
    w.tick_a_little();
    let source = w.read(|m| m.gate.clone().and_then(|g| g.source));
    assert_eq!(source, Some(Source::Magnet(link(7))));
    w.small();
}

/// The main window comes up beside it: each does its own. What is asked for there joins what the
/// small one has, and brings it to the front.
#[gpui_kit::test]
fn the_main_window_beside_it_works(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.launched(&[&link(1)]);
    mini::IN_TRAY.set(false);
    w.cx.update(|_, cx| mini::show_main(cx));
    w.tick_a_little();
    assert_eq!(w.in_front(), Some(w.main()));
    w.keys("ctrl-,");
    assert!(w.read(|m| m.settings_open), "its shortcuts work");
    w.keys("escape");
    assert!(w.read(|m| !m.settings_open && m.gate.is_some()), "Escape closes its own dialog");
    w.keys("ctrl-o");
    w.tick_a_little();
    let mut small = w.small();
    assert_eq!(w.in_front(), Some(small.main()));
    assert!(w.read(|m| m.gate.as_ref().is_some_and(|g| g.source.is_some())), "it keeps its link");
    w.clip(&link(2));
    w.keys("ctrl-v");
    w.tick_a_little();
    assert!(small.here("g-one-0") && small.here("g-one-1"));
}

/// Its height is that of what it shows, until the user gives it another.
#[gpui_kit::test]
fn the_window_is_as_high_as_it_needs_to_be(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.launched(&[&link(1)]);
    let mut small = w.small();
    // The tests' window does not take the size it is given by itself.
    let grown = |s: &mut Win| {
        for _ in 0..4 {
            let size = s.cx.update(|window, _| window.bounds().size);
            s.cx.simulate_resize(size);
            s.frames(2);
        }
        let lacks = s.cx.update(|_, cx| add_window::dialog(cx).unwrap().read(cx).lacks());
        (s.height(), lacks.unwrap().as_f32())
    };
    let (waiting, lacks) = grown(&mut small);
    assert!(lacks.abs() <= 1., "{lacks} at {waiting}");
    std::thread::sleep(Duration::from_millis(1500));
    small.tick_until("the files are found", |s| s.here("g-file-0"));
    let (found, lacks) = grown(&mut small);
    assert!(found > waiting + 100., "{waiting} → {found}");
    assert!(lacks.abs() <= 1. || lacks > 0. && found >= 700., "{lacks} at {found}");
    small.click_on("g-more");
    let (most, lacks) = grown(&mut small);
    assert!((found..=780.).contains(&most) && lacks > 0., "no higher than {most}, the rest scrolls");
    // The user's own size stays, whatever is shown in it.
    small.cx.simulate_resize(gpui_kit::size(px(900.), px(700.)));
    small.frames(2);
    small.click_on("g-more");
    small.frames(2);
    assert_eq!(small.height(), 700.);
}

/// A restart for an update would lose what the small window asks about.
#[gpui_kit::test]
fn an_update_waits_for_the_small_window(cx: &mut TestAppContext) {
    let mut w = in_the_tray(cx, Look::Tablo);
    w.launched(&[&link(1)]);
    assert!(!w.update_model_ret(|m, cx| m.update_from_the_tray(cx)));
}

/// On Linux the main window is not there at all. Asked for from the small one, which closes, it is
/// made anew; in between BoltTorrent has no window and must not take that for the end.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn the_small_window_is_not_the_last_one(cx: &mut TestAppContext) {
    let mut w = with_windows(cx, Look::Tablo);
    let model = w.model.clone();
    let boxes = w.boxes.clone();
    let ended = Rc::new(std::cell::Cell::new(false));
    let end = ended.clone();
    w.cx.update(|window, cx| {
        // As `app::run` has it.
        cx.on_window_closed(move |cx, _| {
            end.set(end.get() || cx.windows().is_empty() && !mini::out_of_sight(cx));
        })
        .detach();
        mini::put_away(cx);
        window.remove_window();
    });
    cx.run_until_parked();
    model.update(cx, |m, cx| {
        let twin = "C:\\Users\\you\\Downloads\\Arch Linux 2026.12.01.torrent";
        m.opened_with(&[twin.to_owned()], cx)
    });
    let step = |cx: &mut TestAppContext| {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    };
    (0..80).for_each(|_| step(cx));
    assert_eq!(cx.windows().len(), 1, "the dialog alone");
    let small = VisualTestContext::from_window(cx.windows()[0], cx);
    let mut small = Win { cx: small, model: model.clone(), boxes };
    let at = small.cx.debug_bounds("g-start").unwrap().center();
    small.cx.simulate_click(at, Modifiers::none());
    (0..20).for_each(|_| step(cx));
    assert!(!ended.get(), "BoltTorrent would have quit");
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(cx.update(|cx| mini::main_window(cx)), cx.windows().first().copied());
}
