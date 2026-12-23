//! Rounds 25 and 26: the size of Settings, the line its controls end on, that nothing is folded
//! away, the table of contents beside a page and Appearance's preview.

use super::*;
use crate::model::SettingsSection;

impl Win {
    pub(super) fn section(&mut self, s: SettingsSection) {
        self.update_model(|m, cx| m.open_settings(true, Some(s), cx));
        self.frames(2);
    }

    pub(super) fn spot_of(&mut self, selector: &'static str) -> gpui_kit::Bounds<Pixels> {
        self.settle();
        self.cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing drawn as {selector}"))
    }
}

/// The card takes nearly the whole window, with one margin round it, and stops growing on a big
/// screen; the window resized under it keeps it inside.
#[gpui_kit::test]
fn settings_take_the_window_up_to_a_size(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::Downloads);
    for (vw, vh) in [(1300., 820.), (960., 640.), (1920., 1080.), (1300., 820.)] {
        w.cx.simulate_resize(gpui_kit::size(px(vw), px(vh)));
        w.frames(2);
        let b = w.spot_of("set-card");
        let (left, right) = (b.left().as_f32(), vw - b.right().as_f32());
        assert!((left - right).abs() < 1., "in the middle at {vw}: {left} and {right}");
        assert!(
            b.top().as_f32() >= crate::theme::size::title_bar() && b.bottom().as_f32() < vh,
            "inside the window at {vw}×{vh}: {b:?}"
        );
        if vw < 1800. {
            assert!(left < 12., "a narrow margin at {vw}: {left}");
            assert!(vh - b.bottom().as_f32() < 12., "and under it: {b:?}");
        } else {
            assert!(b.size.width.as_f32() <= 1300., "{b:?}");
            assert!(b.size.height.as_f32() <= 900., "{b:?}");
        }
    }
}

/// Point 14: no room is kept for a button that is not there. «Обзор…» ends where every control
/// ends, with a folder that can be cleared and without one; the × is inside the field.
#[gpui_kit::test]
fn the_folder_controls_end_on_the_line_of_the_others(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::Downloads);
    // In a narrower window of a Mac, whose text is larger, they go under their title.
    for vw in [1300., if crate::theme::on_mac() { 1100. } else { 960. }] {
        w.cx.simulate_resize(gpui_kit::size(px(vw), px(820.)));
        w.frames(2);
        let room = |w: &mut Win, row, control| {
            (w.spot_of(row).right() - w.spot_of(control).right()).as_f32()
        };
        let there = room(&mut w, "set-dl-dir", "set-dl-dir-pick");
        assert!((there - 20.).abs() < 1., "«Выбрать папку…» of the download folder at {vw}: {there}");
        let mut at = Vec::new();
        for dir in [None, Some("D:\\Ready".to_owned())] {
            let some = dir.is_some();
            w.update_model(|m, cx| {
                let _ = m.save_engine_options("dir", |o| o.move_completed_to = dir, cx);
            });
            w.tick_until("the folder is saved", |w| w.drawn("set-move-clear") == some);
            at.push(room(&mut w, "set-move", "set-move-pick"));
        }
        assert!(at.iter().all(|r| (r - 20.).abs() < 1.), "without a folder and with one: {at:?}");
        let (x, pick) = (w.spot_of("set-move-clear"), w.spot_of("set-move-pick"));
        assert!(x.right() < pick.left(), "the × is inside the field: {x:?} and {pick:?}");
    }
}

#[gpui_kit::test]
fn remembering_download_folders_can_be_disabled_undone_and_reset(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let enabled = |m: &AppModel| m.prefs.remembers_download_folder();
    let default = w.read(|m| m.add_folder(true));
    w.update_model(|m, cx| m.remember_add_folder("chosen", cx));
    w.section(SettingsSection::Downloads);
    assert!(w.read(enabled));
    w.click_at("set-dl-remember-folder");
    assert!(!w.read(enabled));
    w.update_model(|m, cx| m.remember_add_folder("another", cx));
    assert!(w.read(|m| m.prefs.last_download.is_none()));
    assert_eq!(w.read(|m| m.add_folder(false)), default);

    w.undo_until("restore the setting", |w| w.read(enabled));
    assert_eq!(
        w.read(|m| m.prefs.last_download.as_ref().unwrap().folder.clone()),
        "chosen"
    );
    w.click_at("set-dl-remember-folder");
    w.click_at("set-nav-changed");
    w.scroll_to("set-dl-remember-folder-reset");
    w.click_at("set-dl-remember-folder-reset");
    assert!(w.read(enabled));
    assert!(w.read(|m| m.prefs.last_download.is_none()));
    w.update_model(|m, cx| m.remember_add_folder("next", cx));
    assert_eq!(w.read(|m| m.add_folder(false)), "next");
}

/// Nothing is folded away (the owner, round 26): the rare rows of a group, and the rows of a
/// switch that is off, stand on their page at once.
#[gpui_kit::test]
fn every_row_is_there_without_a_press(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::Downloads);
    for row in ["set-dl-merge", "set-dl-recheck", "set-dl-copydone"] {
        assert!(w.drawn(row), "{row}");
    }
    w.section(SettingsSection::Network);
    assert!(w.drawn("set-num-PeersGlobal"));
    // Classic's panels are set from Tablo too.
    w.section(SettingsSection::Layout);
    assert!(w.drawn("lay-columns-row"));
}

/// A row is never lost: the search shows it and leads to it, a link brings it into sight, and
/// «Изменено вами» lists it.
#[gpui_kit::test]
fn a_row_is_found_linked_to_and_listed(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::General);
    let find = w.find(&["Find a setting", "Найти настройку"]);
    w.click(&find);
    w.type_text("repack");
    assert!(w.drawn("set-rss-repack"), "the search shows it");
    w.keys("enter");
    w.frames(3);
    assert_eq!(w.read(|m| m.settings_section), SettingsSection::Rss);
    assert!(w.drawn("set-rss-repack"), "the search leads to its page");

    // A link (a fix elsewhere in the window, «Часто нужно»).
    w.update_model(|m, _| m.settings_start = Some("jump:set-dl-merge".into()));
    w.section(SettingsSection::Downloads);
    w.frames(4);
    let vp = w.cx.update(|window, _| window.viewport_size());
    let b = w.spot_of("set-dl-merge");
    assert!(b.top() > px(60.) && b.bottom() < vp.height, "in sight: {b:?}");

    w.click_at("set-dl-merge");
    w.click_at("set-nav-changed");
    assert!(w.drawn("set-dl-merge-reset"), "«Изменено вами» lists it");
}

/// «На этой странице»: beside every page with room for it, the parts in the order they stand;
/// the one being read is marked, a press brings one into sight and marks it. In a narrow
/// window «Часто нужно» stands at the top of the page instead.
#[gpui_kit::test]
fn the_contents_beside_a_page_lead_to_its_parts(cx: &mut TestAppContext) {
    const PARTS: [&str; 12] = [
        "set-part-0", "set-part-1", "set-part-2", "set-part-3", "set-part-4", "set-part-5",
        "set-part-6", "set-part-7", "set-part-8", "set-part-9", "set-part-10", "set-part-11",
    ];
    let mut w = open(cx, Look::Tablo);
    let marked = |w: &mut Win, part: &'static str| {
        let (mark, part) = (w.spot_of("set-part-now"), w.spot_of(part));
        mark.top() >= part.top() && mark.bottom() <= part.bottom()
    };
    let top_of = |w: &mut Win, i: usize| {
        w.settle();
        let sel: &'static str = Box::leak(format!("set-part-at-{i}").into_boxed_str());
        w.cx.debug_bounds(sel).map(|b| b.top())
    };
    for s in SettingsSection::ALL {
        w.section(s);
        if s == SettingsSection::Appearance {
            assert!(!w.drawn("set-parts"), "the preview stands there");
            continue;
        }
        let tops: Vec<_> = (0..PARTS.len()).map_while(|i| top_of(&mut w, i)).collect();
        assert!(!tops.is_empty(), "{s:?} has parts");
        assert!(tops.is_sorted(), "{s:?}: listed as they stand on the page: {tops:?}");
        let listed = PARTS.iter().filter(|id| w.drawn(id)).count();
        assert_eq!(listed, if tops.len() > 1 { tops.len() } else { 0 }, "{s:?}");
    }

    w.section(SettingsSection::Downloads);
    assert!(marked(&mut w, "set-part-0"), "the first part at the top of the page");
    let n = PARTS.iter().filter(|id| w.drawn(id)).count();
    let vp = w.cx.update(|window, _| window.viewport_size());
    // One in the middle comes to the top, the last one as far as the page goes.
    for (i, high) in [(3, true), (n - 1, false)] {
        w.click_at(PARTS[i]);
        w.frames(2);
        let top = top_of(&mut w, i).expect("the part is on the page");
        assert!(top > px(0.) && top < vp.height, "part {i} in sight at {top:?}");
        assert!(!high || top < px(140.), "part {i} under the header: {top:?}");
        assert!(marked(&mut w, PARTS[i]), "part {i} is marked");
    }
    // Another page starts at its first part.
    w.section(SettingsSection::Speed);
    assert!(marked(&mut w, "set-part-0"));
    assert!(!w.drawn("set-often-set-num-Down"));

    w.cx.simulate_resize(gpui_kit::size(px(960.), px(640.)));
    w.section(SettingsSection::Downloads);
    assert!(!w.drawn("set-parts"), "no room for it");
    assert!(w.drawn("set-often-set-watch-on"), "«Часто нужно» instead");
}

/// Appearance: with room enough the preview stands beside the groups and stays in sight while
/// they scroll; in a narrow window there is none, and what was under it ends the page.
#[gpui_kit::test]
fn the_preview_stands_beside_the_page_when_there_is_room(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::Appearance);
    let was = w.spot_of("set-look-aside");
    assert!(w.spot_of("set-look-row").right() < was.left(), "beside the groups");
    assert!(w.drawn("set-look-export"));
    w.scroll_to("set-motion-row");
    assert_eq!(w.spot_of("set-look-aside"), was, "it does not scroll with them");
    w.cx.simulate_resize(gpui_kit::size(px(960.), px(640.)));
    w.frames(2);
    assert!(!w.drawn("set-look-aside"));
    let (foot, motion) = (w.spot_of("set-look-export"), w.spot_of("set-motion-row"));
    assert!(foot.top() > motion.bottom(), "the buttons end the page");
}

/// Issue #23: on every page, in both languages and in the narrowest window, a number box keeps
/// room for seven digits and for what empty means, whatever its unit; the unit stands whole after
/// the number, inside the box. «торрентов сразу» left less than one digit.
#[gpui_kit::test]
fn number_boxes_keep_room_for_the_number_beside_any_unit(cx: &mut TestAppContext) {
    use crate::i18n::Lang;
    let _lang = crate::i18n::TEST_LOCK.lock();
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut bad = Vec::new();
    for lang in [Lang::Ru, Lang::En] {
        crate::i18n::set_lang(lang);
        let mut w = open(cx, Look::Tablo);
        w.cx.simulate_resize(gpui_kit::size(px(960.), px(640.)));
        let mut units = 0;
        for s in SettingsSection::ALL {
            w.section(s);
            for (b, empty) in w.boxes_on_screen() {
                let TextBox::Line(state) = b else { continue };
                let id = state.entity_id();
                let Some(unit) = w.cx.debug_bounds(leak(format!("set-num-unit-{id}"))) else {
                    continue;
                };
                units += 1;
                let boxed = w.cx.debug_bounds(leak(format!("set-num-box-{id}"))).unwrap();
                let number = w.cx.update(|_, cx| state.read(cx).input_bounds());
                let need = w.cx.update(|window, _| {
                    let width = |t: &str| {
                        let size = crate::theme::fs(13.);
                        crate::views::tablo::text_width(window, t, size, gpui_kit::FontWeight::NORMAL)
                    };
                    width("0000000").max(width(&empty))
                });
                let at = format!("{lang:?} {s:?} «{empty}»");
                if number.size.width < px(need) {
                    bad.push(format!("{at}: {:?} for the number, {need} needed", number.size.width));
                }
                if number.right() > unit.left() + px(0.5) || unit.right() > boxed.right() {
                    bad.push(format!("{at}: the unit {unit:?} over the number {number:?} or out of {boxed:?}"));
                }
            }
        }
        assert!(units >= 10, "{lang:?}: only {units} boxes with a unit");
    }
    crate::i18n::set_lang(Lang::En);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Issue #37: a press on a mode of the read cache sets it, «Отменить» takes it back, and the
/// memory and the longest read are lit only while there is a cache.
#[gpui_kit::test]
fn the_read_cache_is_chosen_and_taken_back(cx: &mut TestAppContext) {
    use bolttorrent_core::ReadMode;
    let mode = |m: &AppModel| m.engine_now().map(|s| s.behaviour.read_mode);
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::Advanced);
    assert_eq!(w.read(mode), Some(ReadMode::Off), "off until someone turns it on");
    w.scroll_to("set-read-mode-2");
    w.click_at("set-read-mode-2");
    w.tick_until("the mode is saved", |w| w.read(mode) == Some(ReadMode::Ahead));
    assert!(w.drawn("set-num-ReadCacheMib") && w.drawn("set-num-LongestReadKib"));
    w.undo_until("off again", |w| w.read(mode) == Some(ReadMode::Off));
}

/// Issue #41: what happens once everything is downloaded is on the Downloads page too, is found
/// by the words people ask for it with, and «Отменить» takes it back.
#[gpui_kit::test]
fn quitting_when_downloads_finish_is_found_in_settings(cx: &mut TestAppContext) {
    use crate::api::AfterDone;
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::Downloads);
    assert!(w.drawn("set-dl-after-row"), "on the page without a press");
    assert_eq!(w.read(after_done), AfterDone::Nothing);
    let find = w.find(&["Find a setting", "Найти настройку"]);
    let ru = crate::i18n::lang() == crate::i18n::Lang::Ru;
    w.click(&find);
    w.type_text(if ru { "выйти после загрузки" } else { "exit when done" });
    assert!(w.drawn("set-dl-after-row"), "found by a wish");
    w.click_at("set-dl-after-3");
    assert_eq!(w.read(after_done), AfterDone::Quit);
    w.undo_until("undo leaves the app open", |w| w.read(after_done) == AfterDone::Nothing);
}

/// Issue #37: «Сначала самые редкие» under «Раздавать одновременно» is off until pressed, says
/// what it waits for while no limit is set, and «Отменить» takes it back.
#[gpui_kit::test]
fn the_rarest_first_is_turned_on_and_taken_back(cx: &mut TestAppContext) {
    let on = |m: &AppModel| m.engine_now().map(|s| s.share.rotation.enabled);
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::Connections);
    assert_eq!(w.read(on), Some(false));
    w.scroll_to("set-rotation");
    w.click_at("set-rotation");
    w.tick_until("it is saved", |w| w.read(on) == Some(true));
    assert!(w.drawn("set-num-RotationInterval") && w.drawn("set-num-RotationMinActive"));
    w.undo_until("off again", |w| w.read(on) == Some(false));
}

/// #52: the switch of the tracker list comes on while there is no address yet, and then the address
/// can be typed. It was refused before, and the box took no text until the switch was on.
#[gpui_kit::test]
fn the_tracker_list_comes_on_before_its_address(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.section(SettingsSection::Network);
    w.tick_until("the tracker settings are read", |w| w.drawn("set-net-urltr"));
    let extras = |w: &mut Win| futures::executor::block_on(w.read(|m| m.backend()).net_extras()).unwrap().settings;
    assert!(!extras(&mut w).add_trackers_url_enabled && extras(&mut w).add_trackers_url.is_empty());
    w.scroll_to("set-net-urltr");
    w.click_at("set-net-urltr");
    w.tick_until("the switch is on", |w| extras(w).add_trackers_url_enabled);
    w.scroll_to("set-net-Url");
    // A press on the title of a box puts the caret into it.
    let at = w.spot_of("set-net-Url");
    w.cx.simulate_click(gpui_kit::point(at.left() + px(60.), at.top() + px(24.)), Modifiers::none());
    w.frames(2);
    w.type_text("https://lists.example/best.txt");
    w.press("enter");
    w.tick_until("the address is saved", |w| extras(w).add_trackers_url == "https://lists.example/best.txt");
    assert!(extras(&mut w).add_trackers_url_enabled);
    assert!(!w.drawn("set-net-Url-error"));
}
