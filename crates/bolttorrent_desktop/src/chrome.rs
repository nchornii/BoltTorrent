//! The window's frame around our own title bars. On Windows the bars draw the caption buttons on
//! the right and say which part of them moves the window (`WindowControlArea`). On a Mac the
//! system draws its three buttons on the left, over our bar, and the bar moves the window
//! itself: a press that travels drags it, a double click does what System Settings says. On Linux
//! the desktop decides who draws the frame, which buttons there are and on which side; the bar
//! moves the window as on a Mac (`chrome/linux.rs`).

use gpui_kit::{App, Div, Pixels, Stateful, Window, px};

use crate::theme::Palette;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "linux")]
pub use linux::{FILES, RADIUS, corners, decorations, on_close, sync, with_frame};

/// The room the caption buttons take at the right end of a title bar: none on a Mac.
pub fn captions() -> f32 {
    #[cfg(target_os = "linux")]
    if !crate::theme::on_mac() {
        return linux::taken(linux::Side::Right);
    }
    if crate::theme::on_mac() { 0. } else { 3. * crate::theme::size::CAPTION_BUTTON }
}

/// The same at the left end, where a Linux desktop may want them.
pub fn captions_left() -> f32 {
    #[cfg(target_os = "linux")]
    if !crate::theme::on_mac() {
        return linux::taken(linux::Side::Left);
    }
    0.
}

/// The free room at the right end of a bar that has no caption buttons there.
pub fn tail() -> f32 {
    if captions() == 0. { 10. } else { 0. }
}

/// The left padding of a title bar: `own`, or the room of the buttons that stand there: a Mac's,
/// which a window that fills the screen does not have, or those of a Linux desktop.
pub fn lead(own: f32, window: &Window) -> f32 {
    if crate::theme::on_mac() && !window.is_fullscreen() {
        own.max(LIGHTS)
    } else {
        match captions_left() {
            0. => own,
            room => room + 8.,
        }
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

/// The buttons at the right end of a title bar: minimise, maximise and close. On Windows they
/// work through GPUI's window control areas (snap layouts included); a Mac draws its own.
#[cfg(not(target_os = "linux"))]
pub fn buttons(p: &Palette, maximized: bool) -> Div {
    use crate::theme::{self, glyph};
    use gpui_kit::{
        Hsla, InteractiveElement as _, ParentElement as _,
        Styled as _, WindowControlArea, div,
    };
    if captions() == 0. {
        return div();
    }
    let cap = |id: &'static str, g: char, area: WindowControlArea, close: bool| {
        let (hover_bg, hover_fg): (Hsla, Hsla) = if close {
            // Windows' own red of the close button (`.cap-x:hover`).
            (gpui_kit::rgb(0xc42b1c).into(), gpui_kit::white())
        } else {
            (p.raise_2, p.text)
        };
        div()
            .id(id)
            .w(px(theme::size::CAPTION_BUTTON))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(p.text_2)
            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            .window_control_area(area)
            .child(theme::caption_icon(g, 10.))
    };
    let max = if maximized { glyph::RESTORE } else { glyph::MAXIMIZE };
    div()
        .flex()
        .flex_shrink_0()
        .h_full()
        .child(cap("cap-min", glyph::MINIMIZE, WindowControlArea::Min, false))
        .child(cap("cap-max", max, WindowControlArea::Max, false))
        .child(cap("cap-close", glyph::CLOSE, WindowControlArea::Close, true))
}

#[cfg(target_os = "linux")]
pub fn buttons(p: &Palette, maximized: bool) -> Div {
    if crate::theme::on_mac() {
        return gpui_kit::div();
    }
    linux::buttons(linux::Side::Right, p, maximized)
}

/// The part of a title bar that moves the window: its empty places, for what stands on it and
/// takes the pointer covers it.
#[cfg(windows)]
pub fn drag(bar: Stateful<Div>, _: &mut Window, _: &mut App) -> Stateful<Div> {
    use gpui_kit::InteractiveElement as _;
    bar.window_control_area(gpui_kit::WindowControlArea::Drag)
}

#[cfg(not(windows))]
pub fn drag(bar: Stateful<Div>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    use gpui_kit::{
        ClickEvent, InteractiveElement as _, MouseButton, MouseMoveEvent,
        StatefulInteractiveElement as _,
    };
    // A press on the bar, until it travels or ends.
    let pressed = window.use_keyed_state("chrome-drag", cx, |_, _| false);
    let (down, up, out, moved) = (pressed.clone(), pressed.clone(), pressed.clone(), pressed);
    let bar = bar
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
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
                #[cfg(target_os = "macos")]
                window.start_window_move();
                #[cfg(target_os = "linux")]
                linux::act(linux::Act::Move, window, cx);
            }
        })
        .on_click(|e: &ClickEvent, window, _cx| {
            if e.click_count() == 2 {
                #[cfg(target_os = "macos")]
                window.titlebar_double_click();
                #[cfg(target_os = "linux")]
                linux::act(linux::Act::Zoom, window, _cx);
            }
        });
    #[cfg(target_os = "linux")]
    let bar = linux::bar(bar, window, cx);
    bar
}

/// What a window asks before it closes: `ask` says whether it may. The button of our own bar asks
/// the same on Linux, where GPUI only closes.
#[cfg(not(target_os = "linux"))]
pub fn on_close(
    window: &mut Window,
    cx: &mut App,
    ask: impl Fn(&mut Window, &mut App) -> bool + 'static,
) {
    window.on_window_should_close(cx, ask);
}

/// The size to open a window at for this much of it to be seen.
#[cfg(not(target_os = "linux"))]
pub fn with_frame(size: (f32, f32)) -> (f32, f32) {
    size
}

#[cfg(not(target_os = "linux"))]
pub fn sync(_: bool, _: &mut Window, _: &mut App) {}

/// Who draws the frame, as the window asks for it: our bars are the title bar everywhere.
#[cfg(not(target_os = "linux"))]
pub fn decorations() -> Option<gpui_kit::WindowDecorations> {
    None
}

/// The part of the window our views fill: all of it, but for the shadow of a frame of our own on
/// Linux. Views ask for it instead of `viewport_size`.
pub fn room(window: &Window) -> gpui_kit::Size<Pixels> {
    let all = window.viewport_size();
    #[cfg(target_os = "linux")]
    let all = {
        let e = linux::insets(window);
        gpui_kit::size(all.width - e.left - e.right, all.height - e.top - e.bottom)
    };
    all
}

/// What the frame takes of the window around that part: nothing where the system draws it.
pub fn around(window: &Window) -> gpui_kit::Size<Pixels> {
    let (all, ours) = (window.viewport_size(), room(window));
    gpui_kit::size(all.width - ours.width, all.height - ours.height)
}

/// A place of the window (the pointer's, an element's) in the numbers of our views.
pub fn inside(at: gpui_kit::Point<Pixels>, window: &Window) -> gpui_kit::Point<Pixels> {
    #[cfg(target_os = "linux")]
    let at = {
        let e = linux::insets(window);
        gpui_kit::point(at.x - e.left, at.y - e.top)
    };
    let _ = window;
    at
}

/// A part that fills the top or the bottom of the window takes the round corners of its frame:
/// GPUI cuts what is inside only to a rectangle. The frame is ours on Linux alone.
pub trait Corners: gpui_kit::Styled {
    fn window_top(self, window: &Window) -> Self {
        let _ = window;
        #[cfg(target_os = "linux")]
        let this = {
            let c = corners(window);
            self.rounded_tl(c.top_left).rounded_tr(c.top_right)
        };
        #[cfg(not(target_os = "linux"))]
        let this = self;
        this
    }

    fn window_bottom(self, window: &Window) -> Self {
        let _ = window;
        #[cfg(target_os = "linux")]
        let this = {
            let c = corners(window);
            self.rounded_bl(c.bottom_left).rounded_br(c.bottom_right)
        };
        #[cfg(not(target_os = "linux"))]
        let this = self;
        this
    }

    /// Both: a page or a layer over the whole window.
    fn window_corners(self, window: &Window) -> Self {
        self.window_top(window).window_bottom(window)
    }

    /// The same for a layer over the main window, made where no window is at hand.
    fn main_corners(self) -> Self {
        #[cfg(target_os = "linux")]
        let this = {
            let c = linux::main_corners();
            self.rounded_tl(c.top_left)
                .rounded_tr(c.top_right)
                .rounded_bl(c.bottom_left)
                .rounded_br(c.bottom_right)
        };
        #[cfg(not(target_os = "linux"))]
        let this = self;
        this
    }
}

impl<T: gpui_kit::Styled> Corners for T {}

#[cfg(test)]
mod tests {
    /// On Linux the window is bigger than what our views fill (`room`). Only what is compared
    /// with the pointer, or lies over the whole window from its corner, may ask for all of it.
    #[test]
    fn views_ask_for_their_own_room() {
        const WHOLE: &[&str] = &[
            "chrome.rs", "details/ui.rs", "details/inputs.rs",
            "names.rs", "list/mod.rs", "classic/pops.rs", "dialogs/mod.rs",
        ];
        fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.to_string_lossy().replace('\\', "/");
                if path.is_dir() {
                    walk(&path, found);
                } else if !name.contains("input_tests") && !WHOLE.iter().any(|w| name.ends_with(w)) {
                    let text = std::fs::read_to_string(&path).unwrap();
                    if text.contains("window.viewport_size()") {
                        found.push(name);
                    }
                }
            }
        }
        let mut found = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(found.is_empty(), "use `crate::chrome::room(window)` in {found:?}");
    }
}
