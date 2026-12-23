//! The frame of the window on Linux, where GPUI leaves its title bar to us: every press on it
//! asks the desktop for one thing, in both looks.

use std::cell::Cell;

use gpui_kit::{MouseButton, WindowButton::*};

use super::*;
use crate::chrome::linux::{Act, done, set_captions};

fn at(w: &mut Win, name: &'static str) -> Point<Pixels> {
    w.settle();
    w.cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center()
}

/// A place of the bar with nothing on it: left of its buttons, past the menus or the tabs.
fn empty(w: &mut Win) -> Point<Pixels> {
    gpui_kit::point(px(700.), at(w, "cap-min").y)
}

#[gpui_kit::test]
fn the_title_bar_does_what_it_shows(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        set_captions(&[], &[Minimize, Maximize, Close]);
        let mut w = open(cx, look);
        let bar = empty(&mut w);
        done();

        for (name, act) in [("cap-min", Act::Minimize), ("cap-max", Act::Zoom)] {
            let p = at(&mut w, name);
            w.cx.simulate_click(p, Modifiers::default());
            assert_eq!(done(), [act], "{look:?} {name}");
        }
        // A press that travels drags the window; one that stays does nothing.
        w.cx.simulate_mouse_down(bar, MouseButton::Left, Modifiers::default());
        assert_eq!(done(), []);
        let to = gpui_kit::point(bar.x + px(3.), bar.y);
        w.cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
        w.cx.simulate_mouse_move(bar, Some(MouseButton::Left), Modifiers::default());
        w.cx.simulate_mouse_up(bar, MouseButton::Left, Modifiers::default());
        assert_eq!(done(), [Act::Move], "{look:?}");

        let down = gpui_kit::MouseDownEvent {
            position: bar,
            click_count: 2,
            ..Default::default()
        };
        let up = gpui_kit::MouseUpEvent { position: bar, click_count: 2, ..Default::default() };
        w.cx.simulate_event(down);
        w.cx.simulate_event(up);
        assert_eq!(done(), [Act::Zoom], "{look:?}: a double click");

        w.cx.simulate_mouse_down(bar, MouseButton::Right, Modifiers::default());
        w.cx.simulate_mouse_up(bar, MouseButton::Right, Modifiers::default());
        assert_eq!(done(), [Act::Menu(bar)], "{look:?}: the window's menu");
    }
}

/// The cross asks what the desktop's own «Close» asks: "keep it in the tray", "are you sure".
#[gpui_kit::test]
fn the_cross_asks_before_it_closes(cx: &mut TestAppContext) {
    set_captions(&[Close], &[]);
    let mut w = open(cx, Look::Tablo);
    let asked = Rc::new(Cell::new(0));
    let n = asked.clone();
    w.cx.update(|window, cx| {
        crate::chrome::on_close(window, cx, move |_, _| {
            n.set(n.get() + 1);
            n.get() > 1
        });
    });
    // On the left, as some desktops have it: the sign moves aside for it.
    let p = at(&mut w, "cap-close");
    assert!(p.x < px(40.), "{p:?}");
    w.cx.simulate_click(p, Modifiers::default());
    assert_eq!(asked.get(), 1);
    assert_eq!(w.cx.cx.windows().len(), 1, "it said no");
    w.cx.simulate_click(p, Modifiers::default());
    assert_eq!(asked.get(), 2);
    assert_eq!(w.cx.cx.windows().len(), 0);
}

/// Where the desktop draws the frame, there is no button of ours, and its room is the bar's.
#[gpui_kit::test]
fn a_desktop_with_its_own_frame_gets_no_second_one(cx: &mut TestAppContext) {
    set_captions(&[], &[]);
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        w.settle();
        for name in ["cap-min", "cap-max", "cap-close"] {
            assert!(w.cx.debug_bounds(name).is_none(), "{look:?} {name}");
        }
    }
}

/// No program can hide its window on Wayland: into the tray it goes for good, the panels with it,
/// and what comes back is a new window on the same list, where the user was.
#[gpui_kit::test]
fn out_of_the_tray_comes_a_new_window_on_the_same_list(cx: &mut TestAppContext) {
    use crate::views::mini;
    let mut w = open(cx, Look::Tablo);
    let model = w.model.clone();
    w.cx.update(|window, cx| {
        crate::app::remember_main(cx);
        mini::init(cx, Some(window.window_handle()), model.clone(), false);
        crate::views::popout::init(cx, model.clone(), false);
        model.update(cx, |m, cx| m.set_mode(Kind::Air, cx));
        assert!(!mini::out_of_sight(cx));
        mini::put_away(cx);
        window.remove_window();
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    assert!(cx.update(|cx| mini::out_of_sight(cx)));
    assert!(!cx.read(|cx| model.read(cx).shown), "nothing is drawn for nobody");

    // Two calls at once (the icon and a link) make one window.
    cx.update(|cx| {
        mini::show_main(cx);
        mini::show_main(cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    cx.update(|cx| {
        assert!(!mini::out_of_sight(cx));
        assert_eq!(mini::main_window(cx), cx.windows().first().copied());
        assert!(model.read(cx).shown);
        assert_eq!(model.read(cx).mode, Kind::Air);
    });
}
