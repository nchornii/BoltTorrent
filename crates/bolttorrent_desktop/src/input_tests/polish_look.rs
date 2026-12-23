//! What a design review of the whole window found (December 2026): the same thing said and done
//! the same way everywhere.

use gpui_kit::Bounds;

use super::*;
use crate::{api::Source, i18n::Lang};

fn plain(cx: &mut TestAppContext, look: Look) -> Win {
    open_with(cx, look, Scenario::Plain, Prefs::default(), StartOptions::default())
}

fn at(w: &mut Win, selector: &'static str) -> Bounds<Pixels> {
    w.settle();
    w.cx.debug_bounds(selector).unwrap_or_else(|| panic!("nothing drawn as {selector}"))
}

/// «Скачать» is pressed while a link's files are looked for: when they are found it is where it was,
/// however many they are and whatever the window's height.
#[gpui_kit::test]
fn the_buttons_stay_when_a_links_files_come(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        for (w_px, h_px) in [(1300., 820.), (960., 640.)] {
            let mut w = plain(cx, look);
            w.cx.simulate_resize(gpui_kit::size(px(w_px), px(h_px)));
            let link = Source::Magnet(format!("magnet:?xt=urn:btih:{}&dn=Lectures", "7".repeat(40)));
            w.update_model(|m, cx| {
                m.open_gate(Some(Gate { kind: Kind::Intake, source: Some(link) }), cx)
            });
            w.frames(3);
            assert!(!w.drawn("g-file-0"), "the demo takes a while to find them");
            let before = at(&mut w, "g-start");
            w.tick_until("the files are found", |w| w.drawn("g-file-0"));
            w.frames(2);
            let what = format!("{look:?} {w_px}x{h_px}");
            assert_eq!(at(&mut w, "g-start"), before, "{what}");
            let title = px(crate::theme::size::title_bar());
            assert!(at(&mut w, "gate-close").top() > title, "{what}: the window's own buttons are free");
        }
    }
}

/// 0 is no limit in both places a torrent's limits are set; that an empty box is «as in Settings»
/// is said of the time alone, for it is true of nothing else there.
#[gpui_kit::test]
fn nought_and_nothing_are_no_limit(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    w.cx.update(|window, _| window.activate_window());
    let hash = w.read(|m| {
        let s = m.snap.as_ref().unwrap();
        s.torrents.iter().find(|t| t.name.starts_with("Arch")).unwrap().info_hash.clone()
    });
    let b = w.read(|m| m.backend());
    futures::executor::block_on(b.set_torrent_limits(&hash, Some(500), None, None)).unwrap();
    let h = hash.clone();
    w.tick_until("the window knows", |w| w.read(|m| m.torrent(&h).unwrap().up_limit_kib == Some(500)));
    let h = hash.clone();
    w.update_model(|m, cx| m.open_options(h, cx));
    w.frames(2);
    let (up, _) = w
        .boxes_on_screen()
        .into_iter()
        .find(|(b, _)| b.value(&mut w.cx) == "500")
        .expect("its limit in a box");
    w.click(&up);
    w.keys("ctrl-a");
    w.type_text("0");
    w.keys("enter");
    w.frames(1);
    assert!(!w.drawn("to-bad"), "0 is an answer");
    let h = hash.clone();
    w.tick_until("the limit is gone", |w| w.read(|m| m.torrent(&h).unwrap().up_limit_kib.is_none()));

    w.update_model(|m, cx| m.ask_limits(vec![hash], cx));
    w.frames(2);
    let hint = at(&mut w, "ed-time-hint");
    let time = w.find(&["as in Settings", "как в настройках"]).center(&mut w.cx);
    assert!(hint.top() > time.y && hint.left() < time.x && time.x < hint.right(), "under the time");
}

/// Several picked in a narrow window: every button of theirs is in one line, over the status bar.
#[gpui_kit::test]
fn what_is_done_to_several_is_in_sight(cx: &mut TestAppContext) {
    const ALL: [&str; 6] = [
        "cl-many-start", "cl-many-pause", "cl-many-edit", "cl-many-check", "cl-many-magnets", "cl-many-remove",
    ];
    let _lang = crate::i18n::TEST_LOCK.lock();
    for lang in crate::i18n::checked() {
        crate::i18n::set_lang(lang);
        let mut w = plain(cx, Look::Classic);
        let some: Vec<String> =
            w.read(|m| m.list_torrents().iter().take(3).map(|t| t.info_hash.clone()).collect());
        w.update_model(|m, cx| {
            m.select(Some(some[0].clone()), cx);
            m.set_picked(some, cx);
        });
        let mut wide = Vec::new();
        for width in [1700., 1300., 1100., 960.] {
            w.cx.simulate_resize(gpui_kit::size(px(width), px(640.)));
            w.frames(3);
            let at: Vec<_> = ALL.map(|b| self::at(&mut w, b)).into();
            assert!(at.iter().all(|b| b.top() == at[0].top()), "{lang:?} {width}: {at:?}");
            let bar = self::at(&mut w, "cl-sb");
            assert!(at[5].bottom() <= bar.top(), "{lang:?} {width}: {:?} under {bar:?}", at[5]);
            wide.push(at[2].size.width);
        }
        assert!(wide[0] > wide[3], "{lang:?}: words where there is room");
    }
    crate::i18n::set_lang(Lang::En);
}

/// Every list calls what stands «Стоят»: the group holds the paused with those that wait, while
/// the queue's tile beside it counts those that wait alone («ждёт 1»).
#[test]
fn what_stands_has_one_name() {
    use crate::{
        model::Filter,
        views::list::sort::{filter_label, filter_label_in},
    };
    let _lang = crate::i18n::TEST_LOCK.lock();
    for lang in crate::i18n::checked() {
        crate::i18n::set_lang(lang);
        let air = filter_label(Kind::Air, Filter::Waiting);
        assert_eq!(filter_label(Kind::Intake, Filter::Waiting), air);
        assert_eq!(filter_label_in(None, Filter::Waiting), air);
    }
    crate::i18n::set_lang(Lang::En);
}

/// F1 offers a number for each tab there is.
#[gpui_kit::test]
fn the_card_of_keys_counts_the_tabs(cx: &mut TestAppContext) {
    use crate::views::keys_card::groups;
    let offered = |w: &mut Win, keys: &str| {
        let model = w.model.clone();
        let all = w.cx.update(|_, cx| groups(model.read(cx), cx));
        all.iter().any(|(_, l)| l.iter().any(|x| x.keys == keys))
    };
    let mut w = plain(cx, Look::Tablo);
    assert!(offered(&mut w, "Ctrl+1 / 2") && !offered(&mut w, "Ctrl+1 / 2 / 3"));
    let mut w = open_with(cx, Look::Tablo, Scenario::Normal, split(air_on()), StartOptions::default());
    assert!(offered(&mut w, "Ctrl+1 / 2 / 3"));
}

/// The menus of a look have lines of one height: the list's order and a row's menu, the tiles',
/// the speed, a menu in Search. Tablo's are roomy, Classic's are as high as gpui-kit's.
#[gpui_kit::test]
fn menus_have_lines_of_one_height(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let line = w.cx.update(|_, cx| crate::theme::menu_line(&crate::theme::colors(cx)));
    assert_eq!(line, px(if crate::theme::on_mac() { 33. } else { 32. }));
    // «Потом: ничего»: a title and four choices.
    w.click_at("hero-after");
    w.frames(2);
    let menu = at(&mut w, "hero-menu").size.height;
    assert!(menu > 4. * line && menu < 6. * line, "{menu:?}");
    let mut w = plain(cx, Look::Classic);
    let line = w.cx.update(|_, cx| crate::theme::menu_line(&crate::theme::colors(cx)));
    assert!(line < px(25.) && line > px(22.), "{line:?}");
}
