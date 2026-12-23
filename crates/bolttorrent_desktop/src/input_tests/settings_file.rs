//! Issue #37: the settings into a file and out of one, from Settings → General.

use std::path::PathBuf;

use super::*;
use crate::model::{SettingsFile, SettingsSection};

fn demo() -> Arc<DemoBackend> {
    Arc::new(DemoBackend::without_clock(DemoOptions {
        scenario: Scenario::Normal,
        reach_none: false,
        awards: None,
        theme: ThemePref::Dark,
        ..Default::default()
    }))
}

fn on(cx: &mut TestAppContext, look: Look, backend: &Arc<DemoBackend>) -> Win {
    open_on(cx, look, backend.clone(), Prefs::default(), StartOptions::default())
}

fn import_of(w: &mut Win, file: &str) {
    let file = PathBuf::from(file);
    w.update_model(|m, cx| m.open_settings_file(Some(SettingsFile::Import(file)), cx));
}

#[gpui_kit::test]
fn an_export_writes_the_parts_ticked_and_no_passwords_unasked(cx: &mut TestAppContext) {
    for look in [Look::Classic, Look::Tablo] {
        let backend = demo();
        let mut w = on(cx, look, &backend);
        w.update_model(|m, cx| m.open_settings(true, Some(SettingsSection::General), cx));
        w.scroll_to("set-export");
        w.click_at("set-export");
        assert_eq!(w.read(|m| m.settings_file.clone()), Some(SettingsFile::Export));
        w.click_at("sf-rss");
        w.click_at("sf-save");
        w.cx.simulate_new_path_selection(|dir| Some(dir.join("mine.json")));
        w.tick_until("the dialog closes once the file is there", |w| {
            w.read(|m| m.settings_file.is_none())
        });
        assert!(w.settings_open(), "the settings under it stay open");
        assert_eq!(
            backend.settings_file(),
            ["export {Settings, Categories, Tags, Schedule, WebUi, Remotes} secrets=false to mine.json"]
        );
        // The next one starts from the usual choice; the passwords and the torrents on request.
        w.click_at("set-export");
        w.click_at("sf-torrents");
        w.click_at("sf-secrets");
        w.click_at("sf-save");
        w.cx.simulate_new_path_selection(|dir| Some(dir.join("all.json")));
        w.tick_until("the second file", |w| w.read(|m| m.settings_file.is_none()));
        assert_eq!(
            backend.settings_file()[1],
            "export {Settings, Categories, Tags, Rss, Schedule, WebUi, Remotes, Torrents} secrets=true to all.json"
        );
        // Nothing ticked: there is nothing to save.
        w.click_at("set-export");
        for part in [
            "sf-settings",
            "sf-categories",
            "sf-tags",
            "sf-rss",
            "sf-schedule",
            "sf-webui",
            "sf-remotes",
        ] {
            w.click_at(part);
        }
        w.click_at("sf-save");
        assert!(!w.cx.did_prompt_for_new_path());
        w.keys("escape");
        assert!(w.read(|m| m.settings_file.is_none()) && w.settings_open());
    }
}

#[gpui_kit::test]
fn an_import_shows_first_and_takes_what_is_ticked(cx: &mut TestAppContext) {
    let backend = demo();
    let mut w = on(cx, Look::Tablo, &backend);
    w.update_model(|m, cx| m.open_settings(true, Some(SettingsSection::General), cx));
    w.scroll_to("set-import");
    w.click_at("set-import");
    w.cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("settings.json")]));
    w.tick_until("what the file would change", |w| w.drawn("sf-import"));
    assert_eq!(backend.settings_file(), ["look []"], "nothing but a look so far");
    w.click_at("sf-torrents");
    w.click_at("sf-webui");
    w.click_at("sf-import");
    w.tick_until("how it went", |w| w.drawn("sf-done"));
    assert_eq!(
        backend.settings_file()[1],
        "import {Settings, Categories, Tags, Rss, Schedule, Remotes} secrets=true folders=0"
    );
    w.click_at("sf-done");
    assert!(w.read(|m| m.settings_file.is_none()) && w.settings_open());
}

#[gpui_kit::test]
fn a_folder_that_is_not_here_can_be_chosen(cx: &mut TestAppContext) {
    let backend = demo();
    let mut w = on(cx, Look::Classic, &backend);
    import_of(&mut w, "settings.json");
    w.tick_until("the folders that are missing", |w| w.drawn("sf-folder-2"));
    w.scroll_to("sf-folder-0");
    w.click_at("sf-folder-0");
    w.cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("G:\\Films")]));
    w.tick_until("the file read with it", |w| w.drawn("sf-unmap-0") && !w.drawn("sf-folder-2"));
    assert_eq!(backend.settings_file()[1], r#"look [("F:\\Films", "G:\\Films")]"#);
    w.click_at("sf-import");
    w.tick_until("how it went", |w| w.drawn("sf-done"));
    assert!(backend.settings_file()[2].ends_with("folders=1"));
}

#[gpui_kit::test]
fn a_damaged_file_says_so_and_offers_another(cx: &mut TestAppContext) {
    let backend = demo();
    let mut w = on(cx, Look::Tablo, &backend);
    import_of(&mut w, "damaged.json");
    w.tick_until("why it cannot be read", |w| w.drawn("sf-other"));
    assert!(!w.drawn("sf-import"));
    // The same file, put right meanwhile, is read again.
    w.click_at("sf-other");
    w.cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("damaged.json")]));
    w.tick_until("a second look", |w| w.drawn("sf-other"));
    assert_eq!(backend.settings_file(), ["look []", "look []"]);
    w.click_at("sf-other");
    w.cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("settings.json")]));
    w.tick_until("the other file", |w| w.drawn("sf-import"));
    // The one before an import has its passwords for this computer only: no tick for them.
    import_of(&mut w, "before import 2026-12-22 14-02-11.json");
    w.tick_until("the own copy", |w| w.drawn("sf-import") && !w.drawn("sf-torrents"));
    assert!(!w.drawn("sf-secrets"));
}

/// Closed while it is at work, an import goes on and a toast tells how it went.
#[gpui_kit::test]
fn an_import_goes_on_without_its_dialog(cx: &mut TestAppContext) {
    let backend = demo();
    let mut w = on(cx, Look::Tablo, &backend);
    import_of(&mut w, "settings.json");
    w.tick_until("the look", |w| w.drawn("sf-import"));
    w.click_at("sf-import");
    w.keys("escape");
    assert!(w.read(|m| m.settings_file.is_none()));
    w.tick_until("the toast", |w| {
        w.read(|m| m.toasts.iter().any(|t| t.text.contains("45")))
    });
    let said = w.read(|m| m.toasts.last().unwrap().text.clone());
    assert!(!said.contains("..") && said.matches(". ").count() >= 3, "{said}");
}

/// What came in window.json shows at once; what is of this window alone stays.
#[gpui_kit::test]
fn the_window_takes_the_look_of_the_file(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, _| {
        m.prefs.hidden_fixes = vec!["port".into()];
        m.prefs.layout.windows.details.open = false;
    });
    let mut came = Prefs {
        look: Some(Look::Classic),
        theme: ThemePref::Light,
        locked: true,
        ..Prefs::default()
    };
    came.appearance.motion = crate::appearance::MotionPref::Reduced;
    came.layout.tabs.merged = false;
    came.layout.windows.details.open = true;
    came.last.torrent = Some("theirs".into());
    w.update_model(|m, cx| {
        m.take_prefs(came, cx);
        m.settings_imported(cx);
    });
    w.frames(2);
    w.read(|m| {
        assert_eq!((m.look(), m.prefs.theme), (Look::Classic, ThemePref::Light));
        assert!(!m.prefs.layout.tabs.merged);
        assert!(!m.prefs.layout.windows.details.open && !m.prefs.locked);
        assert_ne!(m.prefs.last.torrent.as_deref(), Some("theirs"));
        assert_eq!(m.prefs.hidden_fixes, ["port"]);
    });
}

/// A box of an open page shows what was imported, not what it had.
#[gpui_kit::test]
fn an_open_page_reads_the_settings_again(cx: &mut TestAppContext) {
    let backend = demo();
    let mut w = on(cx, Look::Tablo, &backend);
    w.update_model(|m, cx| m.open_settings(true, Some(SettingsSection::Rss), cx));
    w.tick_until("the page", |w| w.drawn("set-rss-max"));
    w.scroll_to("set-rss-max");
    let before = backend.rss_options();
    let mut options = futures::executor::block_on(before).unwrap();
    options.max_articles = 777;
    futures::executor::block_on(backend.set_rss_options(options)).unwrap();
    let shows = |w: &mut Win| {
        let boxes = w.boxes_on_screen();
        boxes.iter().any(|(b, _)| b.value(&mut w.cx) == "777")
    };
    w.frames(2);
    assert!(!shows(&mut w));
    w.update_model(|m, cx| m.settings_imported(cx));
    w.tick_until("the new number", shows);
}
