//! Issues #33 and #19: a category's options under its row in Settings → Downloads, from Tablo and
//! from Classic's sidebar.

use super::*;
use crate::{
    api::{DownloadPath, LimitChoice, ShareAction},
    model::SettingsSection,
};

/// The demo's second category ("Video", which takes *.mkv and *.mp4).
fn video(w: &mut Win) -> crate::api::Category {
    w.read(|m| m.engine_now().unwrap().categories[1].clone())
}

#[gpui_kit::test]
fn a_categorys_options_open_under_its_row_and_are_saved(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, Some(SettingsSection::Downloads), cx));
    w.frames(2);
    assert!(!w.drawn("set-catrule-part-row"), "closed until asked");
    w.scroll_to("set-cat-opts-1");
    w.click_at("set-cat-opts-1");
    w.frames(2);
    w.scroll_to("set-catrule-ratio-row");
    assert!(w.drawn("set-catrule-part-row"));

    // Its own ratio, from the general one; then no limit at all.
    w.click_at("set-catrule-ratio-2");
    w.tick_until("an own ratio", |w| matches!(video(w).rules.share.ratio, LimitChoice::Own(_)));
    w.click_at("set-catrule-ratio-1");
    w.tick_until("no ratio limit", |w| video(w).rules.share.ratio == LimitChoice::Unlimited);
    w.scroll_to("set-catrule-action-row");
    w.click_at("set-catrule-action-4");
    w.tick_until("super seeding", |w| video(w).rules.share.action == Some(ShareAction::SuperSeed));
    w.click_at("set-catrule-part-1");
    w.tick_until("no folder for unfinished files", |w| video(w).rules.download_path == DownloadPath::Off);

    // The files it takes, typed.
    w.scroll_to("set-catrule-files-row");
    let files = w.find(&["*.mkv; *.mp4"]);
    w.click(&files);
    w.keys("ctrl-a");
    w.type_text("*.avi; webm");
    w.keys("enter");
    w.tick_until("the masks are saved", |w| video(w).rules.auto.files == ["*.avi", "webm"]);
    // «Отменить» puts the masks back.
    w.undo_until("the masks are back", |w| video(w).rules.auto.files == ["*.mkv", "*.mp4"]);

    // Moved up, it comes first and wins.
    w.scroll_to("set-cat-up-1");
    w.click_at("set-cat-up-1");
    w.tick_until("moved up", |w| {
        w.read(|m| m.engine_now().unwrap().categories[0].name.clone()) != "Linux"
    });
}

#[gpui_kit::test]
fn classics_sidebar_opens_a_categorys_options(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| {
        m.settings_start = Some("cat:Linux".into());
        m.open_settings(true, Some(SettingsSection::Downloads), cx)
    });
    w.frames(3);
    w.tick_until("the options of Linux", |w| w.drawn("set-catrule-part-row"));
}
