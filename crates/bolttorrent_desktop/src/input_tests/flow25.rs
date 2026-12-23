//! Round 25, simpler ways in: the row menu with its lists, the palette's settings, the speed
//! menu, adding and making a torrent, the journal's button.

use gpui_kit::{Modifiers, MouseButton, TestAppContext};

use super::{Win, click_first_row, open};
use crate::{
    api::{Kind, Source, SpeedMode},
    i18n::L,
    layout::PaneDock,
    model::{AppModel, DetailsTab, Gate, PaneTab, SettingsSection, ToastTone},
    prefs::Look,
};

/// A right click in the middle of the row of `hash`.
fn right_click(w: &mut Win, hash: &str) {
    let row = format!("torrent-row-{hash}");
    let at = w.cx.debug_bounds(row.leak()).expect("the row is drawn").center();
    w.cx.simulate_mouse_move(at, None, Modifiers::none());
    w.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    w.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    w.frames(2);
}

#[gpui_kit::test]
fn the_row_menus_lists_open_in_its_place_and_lead_back(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    let hash = w.download("Kdenlive");
    right_click(&mut w, &hash);
    for shown in ["menu-Pause", "menu-OpenFolder", "menu-QueueMenu", "menu-MoreMenu"] {
        assert!(w.drawn(shown), "{shown}");
    }
    for gone in ["menu-QueueUp", "menu-Announce", "menu-SaveTorrent"] {
        assert!(!w.drawn(gone), "{gone} waits in its list");
    }
    // The way back lies where the line that was pressed lay, under the pointer; a list with no
    // room under it (a Mac's sizes) is lifted just enough to stay in the window.
    let menu = w.cx.debug_bounds("row-menu").unwrap();
    let line = w.cx.debug_bounds("menu-CopyMenu").unwrap();
    w.click_at("menu-CopyMenu");
    w.frames(1);
    let back = w.cx.debug_bounds("menu-back").unwrap();
    let list = w.cx.debug_bounds("row-menu").unwrap();
    let window = w.cx.update(|window, _| window.viewport_size().height);
    let in_place = (back.top() - line.top()).as_f32().abs() < 1.;
    let lifted = back.top() < line.top() && (window - list.bottom()).as_f32() < 5.;
    assert!(in_place || lifted, "{back:?}, {line:?}, {list:?} in {window:?}");
    assert_eq!(list.size.width, menu.size.width);
    assert!(w.drawn("menu-CopyMagnet") && !w.drawn("menu-Pause"));
    w.click_at("menu-back");
    w.frames(1);
    assert!(w.drawn("menu-Pause") && !w.drawn("menu-back"));
    // The keys: → into a list, ← and Esc out of it, Esc once more out of the menu.
    w.keys("right");
    w.frames(1);
    assert!(w.drawn("menu-CopyMagnet"), "the line it came back to is lit");
    w.keys("left");
    w.frames(1);
    assert!(w.drawn("menu-Pause"));
    w.keys("down right");
    w.frames(1);
    assert!(w.drawn("menu-Announce"));
    w.keys("escape");
    w.frames(1);
    assert!(w.drawn("menu-Pause"));
    // A command from a list does its work and the menu goes.
    w.keys("up enter enter");
    w.frames(2);
    let name = w.read(|m| m.torrent(&hash).unwrap().name.clone());
    assert_eq!(w.clipboard(), Some(name));
    assert!(!w.drawn("row-menu"));
}

#[gpui_kit::test]
fn the_palette_finds_the_rows_of_settings(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let mut go = |typed: &str| {
            w.keys("ctrl-p");
            w.type_text(typed);
            w.frames(2);
            w.keys("enter");
            w.frames(8);
            let at = w.read(|m| m.settings_open.then_some(m.settings_section));
            let lit: Vec<bool> = ["set-in-port-row", "set-num-ShutdownSecs"]
                .into_iter()
                .map(|id| {
                    let vh = w.cx.update(|window, _| window.viewport_size().height);
                    w.cx.debug_bounds(id)
                        .is_some_and(|b| b.top() > gpui_kit::px(0.) && b.bottom() < vh)
                })
                .collect();
            let rss = w.read(|m| m.rss_open);
            w.update_model(|m, cx| {
                m.open_settings(false, None, cx);
                m.open_rss(false, cx);
            });
            (at, lit, rss)
        };
        // «порт» inside «экспорт» is not it: the setting called so comes first.
        let (at, lit, _) = go(L("port", "порт"));
        assert_eq!(at, Some(SettingsSection::Network), "{look:?}");
        assert!(lit[0], "{look:?}: its row is in sight");
        // Each word may start its own; the row lies far down its page.
        let (at, lit, _) = go(L("wait quit", "ждать выход"));
        assert_eq!(at, Some(SettingsSection::Advanced), "{look:?}");
        assert!(lit[1], "{look:?}: the page is brought to it");
        // A command is still a command.
        let (at, _, rss) = go("rss");
        assert!(at.is_none() && rss, "{look:?}");
    }
}

#[gpui_kit::test]
fn the_gauge_opens_the_speed_menu(cx: &mut TestAppContext) {
    let limits = |w: &mut Win| {
        w.read(|m| {
            let s = m.engine_now().unwrap();
            (s.speed_mode, s.upload_limit_kib, s.download_limit_kib)
        })
    };
    let mut w = open(cx, Look::Tablo);
    assert_eq!(limits(&mut w), (SpeedMode::Full, None, None));
    w.click_at("tb-speed");
    assert!(w.drawn("speed-menu"), "a press opens it");
    assert_eq!(limits(&mut w).0, SpeedMode::Full, "and changes nothing");
    w.click_at("tb-speed");
    w.frames(2);
    assert!(!w.drawn("speed-menu"), "a second one puts it away");
    w.click_at("tb-speed");
    w.keys("escape");
    w.frames(2);
    assert!(!w.drawn("speed-menu"), "so does Esc");
    // Its first line is Quiet mode.
    w.click_at("tb-speed");
    w.keys("down enter");
    w.wait(|m| m.snap.as_ref().unwrap().settings.speed_mode == SpeedMode::Quiet);
    w.frames(2);
    assert!(!w.drawn("speed-menu"));
    // A limit picked while Quiet mode holds the upload is meant to work now.
    w.update_model(|m, cx| m.set_speed_limit(true, Some(2048), cx));
    assert_eq!(limits(&mut w), (SpeedMode::Full, Some(2048), None));
    w.wait(|m| {
        let s = &m.snap.as_ref().unwrap().settings;
        (s.speed_mode, s.upload_limit_kib) == (SpeedMode::Full, Some(2048))
    });
    // One of the download does not end it.
    w.keys("ctrl-shift-q");
    w.wait(|m| m.snap.as_ref().unwrap().settings.speed_mode == SpeedMode::Quiet);
    w.update_model(|m, cx| m.set_speed_limit(false, Some(5120), cx));
    assert_eq!(limits(&mut w), (SpeedMode::Quiet, Some(2048), Some(5120)));
}

#[gpui_kit::test]
fn the_add_dialog_leads_to_ones_own_files(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.update_model(|m, cx| m.open_gate(Some(Gate { kind: m.mode, source: None }), cx));
        w.click_at("g-own");
        assert!(w.read(|m| m.gate.is_none() && m.create_open), "{look:?}");
        // With a torrent in it the dialog is about that torrent.
        w.update_model(|m, cx| m.open_create(false, cx));
        w.update_model(|m, cx| m.receive(vec![Source::File("D:\\a.torrent".into())], cx));
        assert!(!w.drawn("g-own"), "{look:?}");
    }
}

#[gpui_kit::test]
fn a_magnet_is_downloaded_before_its_files_are_found(cx: &mut TestAppContext) {
    let count = |m: &AppModel| m.snap.as_ref().unwrap().torrents.len();
    let mut w = open(cx, Look::Tablo);
    let had = w.read(count);
    let link = |dn: &str| vec![Source::Magnet(format!("magnet:?xt=urn:btih:ab12&dn={dn}"))];
    w.update_model(|m, cx| m.receive(link("Wiki+dump"), cx));
    assert!(w.drawn("g-more") && w.drawn("g-folder"), "where it goes is asked already");
    assert!(!w.drawn("g-all"), "the files are not known yet");
    w.click_at("g-start");
    // The dialog does not keep one waiting for the files.
    w.wait(|m| m.gate.is_none());
    w.wait(move |m| count(m) == had + 1);
    // A link whose files nobody has comes back.
    w.update_model(|m, cx| m.receive(link("nobody"), cx));
    w.click_at("g-start");
    let failed = |m: &AppModel| m.toasts.iter().find(|t| t.tone == ToastTone::Error).cloned();
    w.wait(|m| failed(m).is_some());
    let notes = |m: &AppModel| m.toasts.iter().filter(|t| t.tone == ToastTone::Info).count();
    assert_eq!(w.read(notes), 0, "the note about the search has gone");
    w.update_model(|m, cx| {
        let back = failed(m).and_then(|t| t.action).unwrap();
        (back.run)(m, cx)
    });
    let source = w.read(|m| m.gate.clone().and_then(|g| g.source));
    assert_eq!(source, link("nobody").pop());
}

#[gpui_kit::test]
fn the_journals_button_opens_what_happened(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.click_at("sb-log");
    assert!(w.read(|m| m.logs_open));
    // The levels and the pause belong to the technical page.
    assert!(w.drawn("pg-events") && !w.drawn("logs-pause"));
    w.click_at("pg-log");
    assert!(w.drawn("logs-pause"));
    w.update_model(|m, cx| m.open_logs(false, cx));
    w.frames(2);
    w.keys("ctrl-l");
    assert!(w.drawn("logs-pause"), "Ctrl+L is the technical page at once");
}

/// Presses «Создать .torrent» on this folder, with `trackers` typed and `before` done; whether
/// it got as far as asking where to save the file.
fn creates(w: &mut Win, trackers: &str, before: &[&'static str]) -> bool {
    w.update_model(|m, cx| m.open_create(false, cx));
    w.frames(2);
    let dir = std::env::temp_dir().to_string_lossy().into_owned();
    w.update_model(|m, cx| m.open_create_from(dir, cx));
    if !trackers.is_empty() {
        w.click_at("cr-trackers");
        w.type_text(trackers);
    }
    for at in before {
        w.click_at(at);
    }
    w.click_at("cr-go");
    let asked = w.cx.did_prompt_for_new_path();
    if asked {
        w.cx.simulate_new_path_selection(|_| None);
        w.settle();
    }
    asked
}

#[gpui_kit::test]
fn the_private_tick_follows_the_trackers(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    // No tracker: an open torrent, with nothing to complain of.
    assert!(creates(&mut w, "", &[]));
    // Ticked by hand it needs one.
    assert!(!creates(&mut w, "", &["cr-private"]));
    assert!(creates(&mut w, "https://t.example/announce", &[]));
    // The rare fields wait behind their line, and stay as they were left.
    assert!(!w.drawn("cr-format-sel") && w.drawn("cr-more"));
    w.click_at("cr-more");
    assert!(w.drawn("cr-web-seeds"));
    w.update_model(|m, cx| m.open_create(false, cx));
    w.frames(2);
    w.update_model(|m, cx| m.open_create(true, cx));
    assert!(w.drawn("cr-web-seeds"));
}

#[gpui_kit::test]
fn category_and_limits_of_one_are_its_options(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.update_model(|m, cx| m.edit_layout(|l| l.classic.pane = PaneDock::Hidden, cx));
        click_first_row(&mut w, look);
        w.keys("alt-enter");
        assert!(w.read(|m| m.editing.is_none()), "{look:?}: no dialog for one");
        if look == Look::Tablo {
            assert_eq!(w.read(|m| m.panel_tab), DetailsTab::Options);
            // Asked for again they are there already: the panel answers.
            assert_eq!(w.read(|m| m.details_called), 0);
            w.keys("alt-enter");
            assert_eq!(w.read(|m| m.details_called), 1);
        } else {
            assert_eq!(w.read(|m| m.pane_tab), PaneTab::of(DetailsTab::Options));
            assert_eq!(w.read(|m| m.prefs.layout.classic.pane), PaneDock::Bottom);
        }
        // Several at once have the dialog.
        w.keys("ctrl-a alt-enter");
        let n = w.read(|m| m.editing.as_ref().map_or(0, Vec::len));
        assert!(n > 1, "{look:?}: {n}");
    }
}
