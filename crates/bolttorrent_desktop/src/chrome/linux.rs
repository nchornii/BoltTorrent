//! The frame on Linux. The window asks to draw it itself; the desktop answers. GNOME, KDE and
//! most others agree: then our bar carries the buttons their settings name (`button-layout`), on
//! the side they name, and only those the desktop can do; the kit draws a shadow around the window
//! and makes its edges resize it, and its corners are round. A desktop that tiles its windows (Hyprland, sway) and X11 without a
//! compositor keep the frame: then nothing here is drawn, and the bar only moves the window.

use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc};

use gpui_kit::{
    App, Corners, Decorations, Div, Edges, Global, InteractiveElement as _, MouseButton,
    ParentElement as _, Pixels, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    WindowButton, WindowButtonLayout, WindowControls, WindowDecorations, WindowId, div,
    prelude::FluentBuilder as _, px, svg,
};

use crate::theme::Palette;

/// The signs of the buttons: 16 px, a line of 1.5.
pub const FILES: &[(&str, &[u8])] = &[
    ("window/close.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round"><path d="m4.75 4.75 6.5 6.5m0-6.5-6.5 6.5"/></svg>"#),
    ("window/maximize.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.5" stroke-linejoin="round"><path d="M4.75 4.75h6.5v6.5h-6.5z"/></svg>"#),
    ("window/minimize.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round"><path d="M4.75 10.75h6.5"/></svg>"#),
    ("window/restore.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round"><path d="M4.75 6.75h4.5v4.5h-4.5zM7 4.75h4.25V9"/></svg>"#),
];

/// A button's place in the bar, the round face in it, and the air at the bar's end.
const PLACE: f32 = 34.;
const FACE: f32 = 24.;
const END: f32 = 5.;
/// The corners of a window that lies free; the line around it, which the kit draws with the shadow
/// and the edges that resize it (its `window_border`), and how wide that shadow is.
pub const RADIUS: f32 = 12.;
const LINE: f32 = 1.;
const SHADOW: f32 = 20.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// The buttons our bar carries, from the left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Captions {
    left: Vec<WindowButton>,
    right: Vec<WindowButton>,
}

impl Captions {
    /// None at all when the desktop draws the frame.
    fn of(layout: WindowButtonLayout, frame: Decorations, can: WindowControls) -> Self {
        if frame == Decorations::Server {
            return Self::default();
        }
        let keep = |side: &[Option<WindowButton>]| {
            side.iter()
                .flatten()
                .copied()
                .filter(|b| match b {
                    WindowButton::Minimize => can.minimize,
                    WindowButton::Maximize => can.maximize,
                    WindowButton::Close => true,
                })
                .collect()
        };
        Self { left: keep(&layout.left), right: keep(&layout.right) }
    }

    fn side(&self, side: Side) -> &[WindowButton] {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }
}

thread_local! {
    /// The same for every window: the desktop's settings, and whether it leaves the frame to us.
    static NOW: RefCell<Captions> = RefCell::new(Captions {
        left: Vec::new(),
        right: vec![WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close],
    });
    /// The corners of the main window.
    static ROUND: Cell<Corners<Pixels>> = Cell::new(Corners::default());
}

pub fn main_corners() -> Corners<Pixels> {
    ROUND.get()
}

/// Asked of the desktop: our bar is the title bar.
pub fn decorations() -> Option<WindowDecorations> {
    Some(WindowDecorations::Client)
}

/// Follows what the desktop says of the frame; every window is laid out again when it changes.
/// `main`: it is the main window.
pub fn sync(main: bool, window: &mut Window, cx: &mut App) {
    if main {
        ROUND.set(corners(window));
    }
    // The windows of the tests have no desktop: theirs is the usual one, or the test's own.
    if cfg!(test) {
        return;
    }
    let layout = cx.button_layout().unwrap_or_else(WindowButtonLayout::linux_default);
    let now = Captions::of(layout, window.window_decorations(), window.window_controls());
    if NOW.with_borrow(|was| *was != now) {
        NOW.set(now);
        cx.defer(|cx| cx.refresh_windows());
    }
}

/// The room the buttons of one end take.
pub fn taken(side: Side) -> f32 {
    match NOW.with_borrow(|c| c.side(side).len()) {
        0 => 0.,
        n => n as f32 * PLACE + 2. * END,
    }
}

/// What a press on the frame does. The tests' windows can do none of it: there it is only noted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Move,
    Zoom,
    Minimize,
    Close,
    Menu(gpui_kit::Point<Pixels>),
}

#[cfg(test)]
thread_local! {
    static DONE: RefCell<Vec<Act>> = const { RefCell::new(Vec::new()) };
}

/// What was asked of the desktop since the last time.
#[cfg(test)]
pub fn done() -> Vec<Act> {
    DONE.take()
}

#[cfg(test)]
pub fn set_captions(left: &[WindowButton], right: &[WindowButton]) {
    NOW.set(Captions { left: left.to_vec(), right: right.to_vec() });
}

pub fn act(act: Act, window: &mut Window, cx: &mut App) {
    #[cfg(test)]
    if act != Act::Close {
        DONE.with_borrow_mut(|d| d.push(act));
        return;
    }
    match act {
        Act::Move => window.start_window_move(),
        Act::Zoom if window.window_controls().maximize => window.zoom_window(),
        Act::Zoom => {}
        Act::Minimize => window.minimize_window(),
        Act::Menu(at) => window.show_window_menu(at),
        Act::Close => close(window, cx),
    }
}

type Ask = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

/// What each window asks before it closes.
#[derive(Default)]
struct Asks(HashMap<WindowId, Ask>);

impl Global for Asks {}

pub fn on_close(
    window: &mut Window,
    cx: &mut App,
    ask: impl Fn(&mut Window, &mut App) -> bool + 'static,
) {
    let ask: Ask = Rc::new(ask);
    let open: Vec<WindowId> = cx.windows().iter().map(|w| w.window_id()).collect();
    let id = window.window_handle().window_id();
    let asks = &mut cx.default_global::<Asks>().0;
    asks.retain(|w, _| open.contains(w));
    asks.insert(id, ask.clone());
    window.on_window_should_close(cx, move |window, cx| ask(window, cx));
}

/// The button of our bar: the same as the desktop's «Close».
fn close(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let ask = cx.try_global::<Asks>().and_then(|a| a.0.get(&id).cloned());
    if ask.is_none_or(|ask| ask(window, cx)) {
        window.remove_window();
    }
}

/// The buttons of one end of a title bar: a round face each, as GNOME has them.
pub fn buttons(side: Side, p: &Palette, maximized: bool) -> Div {
    let shown: Vec<WindowButton> = NOW.with_borrow(|c| c.side(side).to_vec());
    let (face, over, down, ink, lit) = (p.raise_2, p.raise_3, p.line_2, p.text_2, p.text);
    let one = move |button: WindowButton| {
        let (id, sign, what) = match button {
            WindowButton::Minimize => ("cap-min", "window/minimize.svg", Act::Minimize),
            WindowButton::Maximize if maximized => ("cap-max", "window/restore.svg", Act::Zoom),
            WindowButton::Maximize => ("cap-max", "window/maximize.svg", Act::Zoom),
            WindowButton::Close => ("cap-close", "window/close.svg", Act::Close),
        };
        div()
            .id(id)
            .debug_selector(|| id.to_owned())
            .group(id)
            .w(px(PLACE))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            // The bar under it does not take the press for a drag.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                act(what, window, cx);
            })
            .child(
                div()
                    .id("face")
                    .size(px(FACE))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(face)
                    .group_hover(id, move |s| s.bg(over))
                    .group_active(id, move |s| s.bg(down))
                    .child(
                        svg()
                            .path(sign)
                            .size(px(16.))
                            .text_color(ink)
                            .group_hover(id, move |s| s.text_color(lit)),
                    ),
            )
    };
    div()
        .flex()
        .flex_shrink_0()
        .h_full()
        .when(!shown.is_empty(), |d| d.px(px(END)))
        .children(shown.into_iter().map(one))
}

/// A bar that moves the window has its menu under the right button, and the buttons some desktops
/// keep at the left end.
pub fn bar(bar: Stateful<Div>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let left = (taken(Side::Left) > 0.).then(|| {
        let p = crate::theme::colors(cx);
        buttons(Side::Left, &p, window.is_maximized()).absolute().top_0().left_0()
    });
    bar.relative()
        .on_mouse_down(MouseButton::Right, |e, window, cx| {
            if !window.default_prevented() && window.window_controls().window_menu {
                act(Act::Menu(e.position), window, cx);
            }
        })
        .children(left)
}

/// The room the frame takes around our views: its shadow and its line, on the sides that lie free.
pub fn insets(window: &Window) -> Edges<Pixels> {
    insets_of(window.window_decorations(), window.client_inset().unwrap_or(px(SHADOW)))
}

fn insets_of(frame: Decorations, shadow: Pixels) -> Edges<Pixels> {
    let Decorations::Client { tiling: t } = frame else {
        return Edges::default();
    };
    let side = |tiled: bool| if tiled { px(0.) } else { shadow + px(LINE) };
    Edges { top: side(t.top), right: side(t.right), bottom: side(t.bottom), left: side(t.left) }
}

/// The size to open a window at for this much of it to be seen: the frame lies within it.
pub fn with_frame((w, h): (f32, f32)) -> (f32, f32) {
    let both = 2. * (SHADOW + LINE);
    (w + both, h + both)
}

/// The round corners of a window that lies free and has no other frame: inside its line.
pub fn corners(window: &Window) -> Corners<Pixels> {
    corners_of(window.window_decorations())
}

fn corners_of(frame: Decorations) -> Corners<Pixels> {
    let Decorations::Client { tiling: t } = frame else {
        return Corners::default();
    };
    let round = |square: bool| if square { px(0.) } else { px(RADIUS - LINE) };
    Corners {
        top_left: round(t.top || t.left),
        top_right: round(t.top || t.right),
        bottom_left: round(t.bottom || t.left),
        bottom_right: round(t.bottom || t.right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Tiling;

    const ALL: WindowControls =
        WindowControls { fullscreen: true, maximize: true, minimize: true, window_menu: true };

    fn free() -> Decorations {
        Decorations::Client { tiling: Tiling::default() }
    }

    #[test]
    fn the_buttons_are_the_desktops() {
        use WindowButton::*;
        let of = |layout: &str, frame, can| {
            let c = Captions::of(WindowButtonLayout::parse(layout).unwrap(), frame, can);
            (c.left, c.right)
        };
        // GNOME out of the box, Ubuntu's old left side, and a layout without a frame of ours.
        assert_eq!(of("appmenu:close", free(), ALL), (vec![], vec![Close]));
        assert_eq!(
            of("close,minimize,maximize:", free(), ALL),
            (vec![Close, Minimize, Maximize], vec![])
        );
        assert_eq!(of(":minimize,maximize,close", Decorations::Server, ALL), (vec![], vec![]));
        // A desktop that cannot put a window away has no button for it.
        let can = WindowControls { minimize: false, maximize: false, ..ALL };
        assert_eq!(of(":minimize,maximize,close", free(), can), (vec![], vec![Close]));
    }

    #[test]
    fn the_frame_takes_room_only_where_the_window_lies_free() {
        assert_eq!(insets_of(free(), px(20.)), Edges::all(px(21.)));
        assert_eq!(insets_of(Decorations::Server, px(20.)), Edges::default());
        let tiling = Tiling { left: true, top: true, bottom: true, right: false };
        let half = Decorations::Client { tiling };
        assert_eq!(insets_of(half, px(20.)), Edges { right: px(21.), ..Edges::default() });
        assert_eq!(corners_of(half), Corners::default());
        assert_eq!(corners_of(free()), Corners::all(px(RADIUS - LINE)));
        assert_eq!(corners_of(Decorations::Client { tiling: Tiling::tiled() }), Corners::default());
    }
}
