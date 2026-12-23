//! The tooltips of every window, in one place: when they come, where they stand, when they stay
//! away. A call says only the words: `.tooltip(tip(L("Close", "Закрыть")))`.
//!
//! * The first one waits `WAIT`; once one was out, the next control answers at once, until
//!   `WARM` after the last one went. Walking along a bar with the pointer is one question, not
//!   one a button. GPUI asks each element for its delay as it is painted, so `KeyStop::key_stop`
//!   and `key_spot` (every control of ours goes through one of them) hand it `delay()`.
//! * A press answers better than words: the control pressed shows no tooltip until the pointer
//!   has left the place. What it said before the press is often untrue after it.
//! * It stands under the pointer's arrow and clear of the control it explains.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use crate::theme::TextFont as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyView, App, AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render,
    SharedString, Styled as _, Window, div, px,
};

/// Before the first tooltip.
pub const WAIT: Duration = Duration::from_millis(500);
/// How long after a tooltip went the next one still comes at once.
pub const WARM: Duration = Duration::from_millis(300);
/// How far the pointer goes from where it pressed before a tooltip may come there again.
const LEFT: f32 = 28.;

thread_local! {
    /// The tooltips on screen (one, but the next is made before the last one goes).
    static OUT: Cell<usize> = const { Cell::new(0) };
    static GONE: Cell<Option<Instant>> = const { Cell::new(None) };
    static PRESSED: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
}

/// Whether somebody is reading tooltips now: one is out, or was a moment ago.
fn warm() -> bool {
    OUT.get() > 0 || GONE.get().is_some_and(|at| at.elapsed() < WARM)
}

/// How long a tooltip waits, for an element painted now.
pub fn delay() -> Duration {
    if warm() { Duration::ZERO } else { WAIT }
}

/// The pointer pressed there (`smooth::layer`, at the root of every window).
pub fn pressed(at: Point<Pixels>) {
    PRESSED.set(Some(at));
}

/// The pointer is there now: away from its press, the tooltips are back.
pub fn moved(at: Point<Pixels>) {
    if PRESSED.get().is_some_and(|was| far(was, at)) {
        PRESSED.set(None);
    }
}

fn far(a: Point<Pixels>, b: Point<Pixels>) -> bool {
    (a.x - b.x).as_f32().hypot((a.y - b.y).as_f32()) > LEFT
}

/// A tooltip with its words, one line or several.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text: SharedString = text.into();
    move |window, cx| show(Tooltip::new(text.clone()), window, cx)
}

/// A tooltip made of `inside`: several lines, or words that are not all of one weight.
pub fn tip_of<E: IntoElement>(
    inside: impl Fn(&mut Window, &mut App) -> E + Clone + 'static,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| show(Tooltip::element(inside.clone()), window, cx)
}

/// `tip_of` for a big thing with words of its own at its foot: it comes under the whole of `at`,
/// not over those words.
pub fn tip_under<E: IntoElement>(
    at: Rc<Cell<Bounds<Pixels>>>,
    inside: impl Fn(&mut Window, &mut App) -> E + Clone + 'static,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| {
        let foot = (at.get().bottom() - window.mouse_position().y).as_f32() + 4.;
        show_at(Tooltip::element(inside.clone()), foot.max(ARROW), window, cx)
    }
}

/// The height of the pointer's arrow.
const ARROW: f32 = 20.;

fn show(t: Tooltip, window: &mut Window, cx: &mut App) -> AnyView {
    show_at(t, ARROW, window, cx)
}

/// `down`: how far under the tip of the arrow it stands.
fn show_at(t: Tooltip, down: f32, window: &mut Window, cx: &mut App) -> AnyView {
    if PRESSED.get().is_some_and(|was| !far(was, window.mouse_position())) {
        return cx.new(|_| gpui_kit::EmptyView).into();
    }
    // Over the arrow when it stands under the pointer; when the window ends there
    // GPUI turns it over, and it keeps the same air from the other side.
    let inner = t.mt(px(down)).mb(px(10.)).ml(px(2.)).build(window, cx);
    OUT.set(OUT.get() + 1);
    // Every view was just painted with no delay; once nobody reads any more they are painted
    // again with theirs, or a view that stands still would answer at once a minute later.
    window
        .spawn(cx, async move |cx| {
            loop {
                cx.background_executor().timer(WARM).await;
                if !warm() {
                    let _ = cx.update(|window, _| window.refresh());
                    break;
                }
            }
        })
        .detach();
    cx.new(|_| Tip { inner }).into()
}

/// A tooltip on screen: it counts itself, so that the others know (`warm`).
struct Tip {
    inner: AnyView,
}

impl Drop for Tip {
    fn drop(&mut self) {
        OUT.set(OUT.get().saturating_sub(1));
        GONE.set(Some(Instant::now()));
    }
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_rest()
            .debug_selector(|| "tip".to_owned())
            .child(self.inner.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::point;

    #[test]
    fn the_first_waits_and_the_next_come_at_once_for_a_moment() {
        OUT.set(0);
        GONE.set(None);
        assert_eq!(delay(), WAIT);
        OUT.set(1);
        assert_eq!(delay(), Duration::ZERO, "one is out");
        OUT.set(0);
        GONE.set(Some(Instant::now()));
        assert_eq!(delay(), Duration::ZERO, "one was out a moment ago");
        GONE.set(Instant::now().checked_sub(WARM * 2));
        assert_eq!(delay(), WAIT, "nobody reads them any more");
    }

    #[test]
    fn a_press_keeps_them_away_until_the_pointer_leaves() {
        let at = |x: f32, y: f32| point(px(x), px(y));
        pressed(at(100., 20.));
        moved(at(110., 25.));
        assert!(PRESSED.get().is_some(), "still on the button");
        moved(at(150., 20.));
        assert!(PRESSED.get().is_none());
    }
}
