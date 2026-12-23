//! Round 25, the owner's review: the tabs of the title bar change places by dragging, a trouble
//! can be hidden and brought back, nothing is boxed for being picked with the pointer, and
//! «Подробнее» never does nothing.

use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px};

use super::{Win, air_on, click_first_row, open, open_with, split};
use crate::{
    api::{Kind, demo::Scenario},
    model::{AppModel, StartOptions},
    prefs::{Look, Prefs},
    tabs::TabId,
    theme,
    views::fixes,
};

fn drag(w: &mut Win, from: &'static str, to: &'static str, share: f32) {
    let a = w.cx.debug_bounds(from).expect("drawn").center();
    let b = w.cx.debug_bounds(to).expect("drawn");
    let b = point(b.left() + b.size.width * share, b.center().y);
    let none = Modifiers::none();
    w.cx.simulate_mouse_down(a, MouseButton::Left, none);
    for k in 1..=4 {
        let f = k as f32 / 4.;
        let p = point(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f);
        w.cx.simulate_mouse_move(p, Some(MouseButton::Left), none);
        w.frames(1);
    }
    w.cx.simulate_mouse_up(b, MouseButton::Left, none);
    w.frames(2);
}

#[gpui_kit::test]
fn a_tab_dragged_over_another_takes_its_place(cx: &mut TestAppContext) {
    let mut w = open_with(
        cx,
        Look::Tablo,
        Scenario::Normal,
        split(air_on()),
        StartOptions::default(),
    );
    let order = |w: &mut Win| w.read(|m| m.prefs.layout.tabs.shown());
    assert_eq!(order(&mut w), [TabId::Air, TabId::Intake, TabId::Stats]);
    drag(&mut w, "tab-Stats", "tab-Intake", 0.2);
    assert_eq!(order(&mut w), [TabId::Air, TabId::Stats, TabId::Intake]);
    drag(&mut w, "tab-Air", "tab-Intake", 0.8);
    assert_eq!(order(&mut w), [TabId::Stats, TabId::Intake, TabId::Air]);
}

#[gpui_kit::test]
fn only_a_walk_with_tab_shows_the_keyboards_place(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        click_first_row(&mut w, look);
        assert!(!theme::walking(), "{look:?}: a click");
        w.keys("down ctrl-a escape");
        assert!(!theme::walking(), "{look:?}: the other keys");
        w.press("tab");
        assert!(theme::walking(), "{look:?}: Tab");
        // Whatever is pressed with the pointer ends it.
        w.cx
            .simulate_click(point(px(600.), px(400.)), Modifiers::none());
        assert!(!theme::walking(), "{look:?}: a click after Tab");
    }
}

fn mutes(m: &AppModel) -> Vec<String> {
    fixes::of(m).into_iter().map(|x| x.mute).collect()
}

#[gpui_kit::test]
fn a_trouble_is_hidden_and_brought_back(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open_with(
            cx,
            look,
            Scenario::Troubles,
            Prefs::default(),
            StartOptions::default(),
        );
        w.wait(|m| !m.events.is_empty());
        w.frames(2);
        let all = w.read(mutes);
        w.click_at("fix-badge");
        w.click_at("fix-hide-0");
        let left = w.read(mutes);
        assert_eq!(left, all[1..], "{look:?}: only the first is put away");
        assert_eq!(w.read(fixes::tally).0, all.len() - 1);
        assert!(w.drawn("fixes"), "{look:?}: the list stays open");
        // It waits under «Скрытые».
        assert!(!w.drawn("fix-show-0"));
        if look == Look::Tablo {
            w.click_at("fixes-hidden");
            w.click_at("fix-show-0");
        } else {
            // There the foot of so long a list is under its fold.
            assert!(w.drawn("fixes-hidden"));
            let mute = all[0].clone();
            w.update_model(move |m, cx| m.show_fix(&mute, cx));
            w.frames(2);
        }
        assert_eq!(w.read(mutes), all, "{look:?}: back as it was");
        assert!(!w.drawn("fixes-hidden"));
        // With all of them hidden the badge goes, and the palette's command still shows them.
        w.keys("escape");
        w.click_at("fix-badge");
        w.update_model(|m, cx| {
            for x in mutes(m) {
                m.hide_fix(x, cx);
            }
        });
        w.frames(2);
        assert!(!w.drawn("fix-badge") && !w.drawn("fixes"), "{look:?}");
        w.update_model(|m, cx| m.open_hidden_fixes(cx));
        w.frames(2);
        assert!(w.drawn("fix-show-0"), "{look:?}");
    }
}

#[gpui_kit::test]
fn details_asked_for_twice_answer(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    let hash = w.download("Kdenlive");
    let h = hash.clone();
    w.update_model(|m, cx| m.open_details(Some(h), None, cx));
    assert_eq!(w.read(|m| m.details_called), 0, "they came: that is the answer");
    let h = hash.clone();
    assert!(w.read(move |m| m.details_shown(&h)));
    let h = hash.clone();
    w.update_model(|m, cx| m.open_details(Some(h), None, cx));
    assert_eq!(w.read(|m| m.details_called), 1, "the panel lights up");
    // A double click on its row asks for what the first click brought: no flash.
    w.frames(1);
    let at = w.cx.debug_bounds(format!("torrent-row-{hash}").leak()).unwrap().center();
    for n in 1..=2 {
        w.cx.simulate_event(gpui_kit::MouseDownEvent {
            position: at,
            button: gpui_kit::MouseButton::Left,
            click_count: n,
            ..Default::default()
        });
        w.cx.simulate_event(gpui_kit::MouseUpEvent {
            position: at,
            button: gpui_kit::MouseButton::Left,
            click_count: n,
            ..Default::default()
        });
    }
    w.settle();
    assert!(w.read(|m| m.details_shown(&hash)));
    assert_eq!(w.read(|m| m.details_called), 1);
}
