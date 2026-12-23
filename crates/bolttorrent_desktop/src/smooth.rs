//! Smooth scrolling for the mouse wheel, and what every window hears of its pointer. GPUI moves a scrolled box by the whole notch at once
//! (three lines, about 68 px at 14 px text); here every notch becomes a short run of small
//! precise steps that glide to the same place, quick at first and slowing at the end, like the
//! wheel in Edge or Explorer.
//!
//! One layer per window does it for every scrolled box, list and table: `layer()` is an empty
//! element at the root that listens to wheel events in the capture phase, takes the notches
//! (`ScrollDelta::Lines`) and plays them again frame by frame as `ScrollDelta::Pixels`, which
//! every scroll container already understands. Precise deltas (a precision touchpad, a pen,
//! the steps this layer itself sends), touch pans, sub-line nudges and Ctrl/Alt + wheel go
//! through untouched. Settings → «Оформление» → «Плавная прокрутка» turns it off.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use gpui_kit::{
    App, DispatchPhase, IntoElement, Modifiers, MouseDownEvent, MouseMoveEvent, Pixels,
    PlatformInput, Point, ScrollDelta, ScrollEvent, ScrollSource, Styled as _, TouchPhase, Window,
    canvas, point, px,
};

static ENABLED: AtomicBool = AtomicBool::new(true);

/// Settings → «Оформление» → «Плавная прокрутка».
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// The time constant of the glide: the rest of a notch shrinks by e every `TAU`, so 95 % of
/// it is travelled in about 3·TAU (≈ 140 ms) and all of it in about 220 ms.
const TAU: f32 = 0.046;
/// A frame that comes later than this (a hidden window draws nothing) starts the run again.
const STALL: Duration = Duration::from_millis(120);

/// What is still to travel, and since when the run has been playing.
#[derive(Default)]
struct Glide {
    left: Point<f32>,
    modifiers: Modifiers,
    last: Option<Instant>,
}

/// One step of the glide: how far to move this frame out of `left`, after `dt` seconds.
/// The last half pixel goes at once, so a run always ends exactly where the notches said.
pub fn step(left: f32, dt: f32) -> f32 {
    if left.abs() < 0.5 {
        return left;
    }
    let k = 1. - (-dt.max(0.) / (TAU * crate::motion::slow())).exp();
    let s = left * k;
    if (left - s).abs() < 0.5 { left } else { s }
}

/// Adds a notch to what is still to travel: the same way adds up (spinning the wheel fast goes
/// further and faster), the other way drops the rest and turns at once.
pub fn add(left: f32, d: f32) -> f32 {
    if d == 0. {
        left
    } else if left == 0. || left.signum() == d.signum() {
        left + d
    } else {
        d
    }
}

/// Whether the layer takes this event: a wheel notch of a pointer, without Ctrl or Alt.
fn takes(e: &ScrollEvent) -> bool {
    let ScrollDelta::Lines(l) = e.delta else {
        return false;
    };
    e.source == ScrollSource::Pointer
        && !e.modifiers.control
        && !e.modifiers.alt
        && !e.modifiers.platform
        // A precision touchpad on Windows speaks in fractions of a line; it is smooth already.
        && l.x.abs().max(l.y.abs()) >= 1.
}

/// The layer: put it once at the root of each window, after the content.
pub fn layer() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, cx| {
            // One per painted frame of the window: the profiler's frame count.
            drop(crate::prof::probe("frame"));
            // The line height of the root's text: what GPUI would have scrolled by.
            let line = window.line_height();
            let glide = window.use_keyed_state("smooth-scroll", cx, |_, _| {
                Rc::new(RefCell::new(Glide::default()))
            });
            let glide = glide.read(cx).clone();
            // Wherever the pointer presses and moves, over boxes that take the mouse for
            // themselves too (an element hears nothing from under those).
            window.on_mouse_event(|e: &MouseDownEvent, phase, window, _| {
                if phase == DispatchPhase::Capture {
                    crate::views::tip::pressed(e.position);
                    crate::theme::end_walk(window);
                }
            });
            window.on_mouse_event(|e: &MouseMoveEvent, phase, _, _| {
                if phase == DispatchPhase::Capture {
                    crate::views::tip::moved(e.position);
                }
            });
            window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !enabled() || !takes(e) {
                    return;
                }
                let d = e.delta.pixel_delta(line);
                let start = {
                    let mut g = glide.borrow_mut();
                    g.left = point(add(g.left.x, f32::from(d.x)), add(g.left.y, f32::from(d.y)));
                    g.modifiers = e.modifiers;
                    // Nothing playing, or a run that stalled (the window stopped drawing):
                    // start one.
                    let idle = g.last.is_none_or(|t| t.elapsed() > STALL);
                    if idle {
                        g.last = Some(Instant::now());
                    }
                    idle
                };
                cx.stop_propagation();
                if start {
                    schedule(glide.clone(), window);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

fn schedule(glide: Rc<RefCell<Glide>>, window: &mut Window) {
    window.on_next_frame(move |window, cx| tick(glide, window, cx));
}

fn tick(glide: Rc<RefCell<Glide>>, window: &mut Window, cx: &mut App) {
    let (delta, modifiers, more) = {
        let mut g = glide.borrow_mut();
        let now = Instant::now();
        // A late frame (the window busy drawing something else) moves no further than a frame
        // at 30 Hz would: the glide stretches a little instead of jumping.
        let dt = g
            .last
            .map_or(1. / 60., |t| (now - t).as_secs_f32())
            .clamp(1. / 240., 1. / 30.);
        let (sx, sy) = (step(g.left.x, dt), step(g.left.y, dt));
        g.left = point(g.left.x - sx, g.left.y - sy);
        let more = g.left.x != 0. || g.left.y != 0.;
        g.last = more.then_some(now);
        (point(px(sx), px(sy)), g.modifiers, more)
    };
    if delta.x != Pixels::ZERO || delta.y != Pixels::ZERO {
        window.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                // Where the pointer is now: hovers stay where they are.
                position: window.mouse_position(),
                delta: ScrollDelta::Pixels(delta),
                modifiers,
                touch_phase: TouchPhase::Moved,
                source: ScrollSource::Pointer,
            }),
            cx,
        );
    }
    if more {
        schedule(glide, window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays a run at 60 frames a second; returns the frames and the distance travelled.
    fn play(mut left: f32) -> (usize, f32) {
        let (mut frames, mut went) = (0, 0.);
        while left != 0. {
            let s = step(left, 1. / 60.);
            went += s;
            left -= s;
            frames += 1;
            assert!(frames < 1000, "the glide never ends");
        }
        (frames, went)
    }

    #[test]
    fn a_notch_ends_exactly_where_it_said_in_about_a_fifth_of_a_second() {
        for d in [68., -68., 204., 1.5, -0.3] {
            // The run stops at exactly nothing left; the sum of its steps is d up to rounding.
            let (frames, went) = play(d);
            assert!((went - d).abs() < 1e-3, "{d}: went {went}");
            // Three notches at once go further and take a little longer: a third of a second.
            assert!(frames <= 20, "{d}: {frames} frames");
        }
        let (frames, _) = play(68.);
        assert!((9..=16).contains(&frames), "{frames}");
    }

    #[test]
    fn the_first_frame_already_moves_a_good_part() {
        let s = step(68., 1. / 60.);
        assert!(s > 68. * 0.2 && s < 68. * 0.45, "{s}");
    }

    #[test]
    fn notches_add_up_one_way_and_turn_at_once_the_other() {
        assert_eq!(add(30., 68.), 98.);
        assert_eq!(add(-30., -68.), -98.);
        assert_eq!(add(30., -68.), -68.);
        assert_eq!(add(0., 68.), 68.);
        assert_eq!(add(30., 0.), 30.);
    }

    #[test]
    fn only_wheel_notches_without_modifiers_are_taken() {
        let wheel = |x: f32, y: f32| ScrollEvent {
            delta: ScrollDelta::Lines(point(x, y)),
            ..Default::default()
        };
        assert!(takes(&wheel(0., -3.)));
        assert!(takes(&wheel(3., 0.)));
        assert!(!takes(&wheel(0., -0.4)), "a touchpad's fraction");
        let mut ctrl = wheel(0., 3.);
        ctrl.modifiers.control = true;
        assert!(!takes(&ctrl));
        let precise = ScrollEvent {
            delta: ScrollDelta::Pixels(point(px(0.), px(20.))),
            ..Default::default()
        };
        assert!(!takes(&precise));
        let mut touch = wheel(0., 3.);
        touch.source = ScrollSource::Touch;
        assert!(!takes(&touch));
    }
}
