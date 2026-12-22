//! The window's frame around our own title bars. On Windows the bars draw the caption buttons on
//! the right and say which part of them moves the window (`WindowControlArea`). On a Mac the
//! system draws its three buttons on the left, over our bar, and the bar moves the window
//! itself: a press that travels drags it, a double click does what System Settings says.

use gpui_kit::{App, Div, Pixels, Stateful, Window, px};

/// The room the caption buttons take at the right end of a title bar: none on a Mac, nor in a
/// browser, whose own window has them.
pub fn captions() -> f32 {
    if crate::theme::on_mac() || cfg!(target_family = "wasm") {
        0.
    } else {
        3. * crate::theme::size::CAPTION_BUTTON
    }
}

/// The free room at the right end of a bar that has no caption buttons there.
pub fn tail() -> f32 {
    if captions() == 0. { 10. } else { 0. }
}

/// The left padding of a title bar: `own`, or the room of a Mac's buttons, which a window that
/// fills the screen does not have.
pub fn lead(own: f32, window: &Window) -> f32 {
    if crate::theme::on_mac() && !window.is_fullscreen() {
        own.max(LIGHTS)
    } else {
        own
    }
}

/// Where the content of a bar starts beside a Mac's buttons: the last one ends at 72.
const LIGHTS: f32 = 86.;

/// Where a Mac puts its buttons in a title bar `height` tall: in the middle of it.
pub fn lights(height: f32) -> gpui_kit::Point<Pixels> {
    /// How tall the system's buttons are.
    const BUTTON: f32 = 14.;
    gpui_kit::point(px(18.), px(((height - BUTTON) / 2.).round()))
}

/// Puts a Mac's buttons into the middle of the title bar on screen.
#[cfg(target_os = "macos")]
pub fn place_lights(height: f32, window: &Window) {
    window.set_traffic_light_position(lights(height));
}

#[cfg(not(target_os = "macos"))]
pub fn place_lights(_: f32, _: &Window) {}

/// The part of a title bar that moves the window: its empty places, for what stands on it and
/// takes the pointer covers it.
#[cfg(not(target_os = "macos"))]
pub fn drag(bar: Stateful<Div>, _: &mut Window, _: &mut App) -> Stateful<Div> {
    use gpui_kit::InteractiveElement as _;
    bar.window_control_area(gpui_kit::WindowControlArea::Drag)
}

#[cfg(target_os = "macos")]
pub fn drag(bar: Stateful<Div>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    use gpui_kit::{
        ClickEvent, InteractiveElement as _, MouseButton, MouseMoveEvent,
        StatefulInteractiveElement as _,
    };
    // A press on the bar, until it travels or ends.
    let pressed = window.use_keyed_state("chrome-drag", cx, |_, _| false);
    let (down, up, out, moved) = (pressed.clone(), pressed.clone(), pressed.clone(), pressed);
    bar.on_mouse_down(MouseButton::Left, move |_, window, cx| {
        let on = !window.default_prevented();
        down.update(cx, |p, _| *p = on);
    })
    .on_mouse_up(MouseButton::Left, move |_, _, cx| {
        up.update(cx, |p, _| *p = false);
    })
    .on_mouse_down_out(move |_, _, cx| out.update(cx, |p, _| *p = false))
    .on_mouse_move(move |e: &MouseMoveEvent, window, cx| {
        let on = *moved.read(cx);
        if !on {
            return;
        }
        moved.update(cx, |p, _| *p = false);
        if e.pressed_button == Some(MouseButton::Left) {
            window.start_window_move();
        }
    })
    .on_click(|e: &ClickEvent, window, _| {
        if e.click_count() == 2 {
            window.titlebar_double_click();
        }
    })
}
