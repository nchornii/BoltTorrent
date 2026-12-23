//! Motion: how long things take and on which curve, the tweens that ease a value toward its
//! target between frames, the presence of things that come and go (dialogs, menus, toasts)
//! with their exit, and the one-shot entrances.
//!
//! The rules (the `emil-animations` skill, adapted to GPUI, which has no transforms on boxes:
//! movement is a margin offset, never a change of size):
//! - Things that enter or leave ease **out** (`ease_out`): the fast start reads as an answer to
//!   the click. Things already on screen that move or resize ease **in and out**.
//! - Exits run about a third faster than enters, and travel less.
//! - A dialog and its smoke share one duration and one curve: they move as one.
//! - Keyboard moves and things done a hundred times a day do not animate.
//! - Reduced motion (Windows' «Show animations» off, or Settings → «Оформление» → «Анимация»):
//!   tweens and presences jump, one-shots render their end state (`AnimationExt` does it).
//!
//! `--slow <x>` stretches every duration here by `x`, for frame-by-frame pictures
//! (`tools/gpui-film.ps1`).

use crate::theme::Words as _;
use std::{
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::{Duration, Instant},
};

use gpui_kit::{
    Animation, AnimationExt as _, App, ElementId, Hsla, IntoElement, ParentElement as _, Styled,
    TimedTransformation, Transformation, Window, div, prelude::FluentBuilder as _, px,
};

// ---- tokens -------------------------------------------------------------------------------------

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Hover and colour changes.
pub const HOVER: Duration = ms(120);
/// Toggle switches and segmented controls.
pub const TOGGLE: Duration = ms(160);
/// Menus, popovers and tooltips coming in, and going.
pub const POP_IN: Duration = ms(140);
pub const POP_OUT: Duration = ms(100);
/// A dialog and its smoke.
pub const DIALOG_IN: Duration = ms(190);
pub const DIALOG_OUT: Duration = ms(130);
/// A drawer from the window's edge (Tablo's details).
pub const DRAWER_IN: Duration = ms(220);
pub const DRAWER_OUT: Duration = ms(160);
/// A toast from the bottom edge.
pub const TOAST_IN: Duration = ms(210);
pub const TOAST_OUT: Duration = ms(140);
/// Things on screen that move or resize (a highlight sliding to another tab, a panel opening).
pub const MOVE: Duration = ms(190);
/// A section or a page coming in.
pub const PAGE: Duration = ms(200);
/// The Statistics chart growing when it opens or changes its period. Live data never glides:
/// it changes twice a second, and gliding after it kept the window moving all the time (the
/// owner, 2026-12-11: «анимации частые, некрасивые и иногда лишние»).
pub const GLIDE: Duration = ms(300);
pub const SPIN: Duration = ms(900);

/// How far things travel: a dialog rises, a menu drops from its trigger, an exit nudges.
pub const RISE: f32 = 8.;
pub const DROP: f32 = 4.;

// ---- slow motion (pictures) ---------------------------------------------------------------------

static SLOW_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0

/// `--slow <x>`: every duration here is `x` times longer.
pub fn set_slow(x: f32) {
    let x = if x.is_finite() { x.clamp(0.1, 50.) } else { 1. };
    SLOW_BITS.store(x.to_bits(), Ordering::Relaxed);
}

pub fn slow() -> f32 {
    f32::from_bits(SLOW_BITS.load(Ordering::Relaxed))
}

/// A duration as it plays: stretched by `--slow`.
pub fn d(dur: Duration) -> Duration {
    let s = slow();
    if s == 1. { dur } else { dur.mul_f32(s) }
}

// ---- reduced motion -------------------------------------------------------------------------------

#[cfg(not(test))]
static REDUCE_MOTION: AtomicBool = AtomicBool::new(false);
// The tests each have a window of their own, and run side by side.
#[cfg(test)]
thread_local! {
    static REDUCE_MOTION: AtomicBool = const { AtomicBool::new(false) };
}

pub fn reduced() -> bool {
    #[cfg(test)]
    return REDUCE_MOTION.with(|r| r.load(Ordering::Relaxed));
    #[cfg(not(test))]
    REDUCE_MOTION.load(Ordering::Relaxed)
}

/// Settings → «Оформление» → «Анимация»: follow Windows, all of it, or the reduced set.
pub fn sync_reduce(cx: &mut App, pref: crate::appearance::MotionPref) {
    use crate::appearance::MotionPref;
    let reduce = match pref {
        MotionPref::Full => false,
        MotionPref::Reduced => true,
        MotionPref::System => !crate::sys::animations_enabled(),
    };
    #[cfg(test)]
    REDUCE_MOTION.with(|r| r.store(reduce, Ordering::Relaxed));
    #[cfg(not(test))]
    REDUCE_MOTION.store(reduce, Ordering::Relaxed);
    if cx.reduce_motion() != reduce {
        cx.set_reduce_motion(reduce);
    }
}

// ---- curves ---------------------------------------------------------------------------------------

/// CSS `cubic-bezier(x1, y1, x2, y2)` at `t` in 0..1.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0. {
        return 0.;
    }
    if t >= 1. {
        return 1.;
    }
    let at = |s: f32, a: f32, b: f32| {
        let u = 1. - s;
        3. * u * u * s * a + 3. * u * s * s * b + s * s * s
    };
    let slope = |s: f32| {
        let u = 1. - s;
        3. * u * u * x1 + 6. * u * s * (x2 - x1) + 3. * s * s * (1. - x2)
    };
    // Newton first; bisection where the slope is flat.
    let mut s = t;
    let mut found = false;
    for _ in 0..8 {
        let err = at(s, x1, x2) - t;
        if err.abs() < 1e-5 {
            found = true;
            break;
        }
        let k = slope(s);
        if k.abs() < 1e-6 {
            break;
        }
        s = (s - err / k).clamp(0., 1.);
    }
    if !found {
        let (mut lo, mut hi) = (0f32, 1f32);
        for _ in 0..32 {
            let mid = (lo + hi) / 2.;
            if at(mid, x1, x2) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        s = (lo + hi) / 2.;
    }
    at(s, y1, y2)
}

/// Things entering or leaving: `cubic-bezier(0.32, 0.72, 0, 1)`, a quick start that settles.
pub fn ease_out(t: f32) -> f32 {
    cubic_bezier(0.32, 0.72, 0., 1., t)
}

/// Things on screen moving or resizing: `cubic-bezier(0.645, 0.045, 0.355, 1)` (in-out cubic).
pub fn ease_in_out(t: f32) -> f32 {
    cubic_bezier(0.645, 0.045, 0.355, 1., t)
}

/// Things leaving: `cubic-bezier(0.4, 0, 0.6, 1)`, an even fade that neither cuts nor lingers.
pub fn ease_exit(t: f32) -> f32 {
    cubic_bezier(0.4, 0., 0.6, 1., t)
}

// ---- tweens ---------------------------------------------------------------------------------------

/// A value on its way from `from` to `to`, set off at `at`.
#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    at: Instant,
    dur: Duration,
    curve: fn(f32) -> f32,
}

impl Tween {
    fn rest(v: f32) -> Self {
        Tween {
            from: v,
            to: v,
            at: Instant::now(),
            dur: Duration::ZERO,
            curve: ease_out,
        }
    }

    /// The value now, and whether it still moves.
    fn now(&self) -> (f32, bool) {
        if self.dur.is_zero() {
            return (self.to, false);
        }
        let t = (self.at.elapsed().as_secs_f32() / self.dur.as_secs_f32()).min(1.);
        (self.from + (self.to - self.from) * (self.curve)(t), t < 1.)
    }

    /// Heads for `target` from where it is now, so a change in the middle of a move does not
    /// jump; `still` jumps.
    fn retarget(&mut self, target: f32, dur: Duration, curve: fn(f32) -> f32, still: bool) {
        let (v, _) = self.now();
        self.from = if still { target } else { v };
        self.to = target;
        self.at = Instant::now();
        self.dur = if still { Duration::ZERO } else { d(dur) };
        self.curve = curve;
    }
}

/// The value under `id` this frame, easing out toward `target` over `dur`. Interruptible: a new
/// target starts from where the value is. Frames are asked for only while it moves. With
/// reduced motion the value jumps.
pub fn tween(
    window: &mut Window,
    cx: &mut App,
    id: impl Into<ElementId>,
    target: f32,
    dur: Duration,
) -> f32 {
    tween_with(window, cx, id, target, dur, ease_out)
}

/// `tween` on another curve (`ease_in_out` for things that move on screen).
pub fn tween_with(
    window: &mut Window,
    cx: &mut App,
    id: impl Into<ElementId>,
    target: f32,
    dur: Duration,
    curve: fn(f32) -> f32,
) -> f32 {
    let still = cx.reduce_motion();
    let state = window.use_keyed_state(id.into(), cx, |_, _| Tween::rest(target));
    let (v, moving, to) = {
        let s = state.read(cx);
        let (v, moving) = s.now();
        (v, moving, s.to)
    };
    if (to - target).abs() > f32::EPSILON {
        state.update(cx, |s, _| s.retarget(target, dur, curve, still));
        if still {
            return target;
        }
        window.request_animation_frame();
        return v;
    }
    if moving && !still {
        window.request_animation_frame();
        return v;
    }
    target
}

/// `tween`, except that while `holding` (a drag owns the value) it follows `target` at once;
/// the next move eases from where it was left.
pub fn tween_unless(
    window: &mut Window,
    cx: &mut App,
    id: impl Into<ElementId>,
    target: f32,
    dur: Duration,
    holding: bool,
) -> f32 {
    if !holding {
        return tween(window, cx, id, target, dur);
    }
    let state = window.use_keyed_state(id, cx, |_, _| Tween::rest(target));
    state.update(cx, |s, _| *s = Tween::rest(target));
    target
}

/// 0..1 toward `on`: hover and selection fades.
pub fn fade(
    window: &mut Window,
    cx: &mut App,
    id: impl Into<ElementId>,
    on: bool,
    dur: Duration,
) -> f32 {
    tween(window, cx, id, if on { 1. } else { 0. }, dur)
}

// ---- presence: things that come and go -----------------------------------------------------------

/// Something that comes and goes, held by its view: 0 → 1 over `enter` when it opens, back
/// over `exit` when it closes, `None` once it is gone. Reopening in the middle of the exit
/// turns back from where it is.
///
/// ```ignore
/// let Some(v) = self.shown.tick(open, motion::DIALOG_IN, motion::DIALOG_OUT, window, cx) else {
///     return div().into_any_element();
/// };
/// // draw from the state last seen open while it leaves, with `motion::rise_by(card, v, motion::RISE)`
/// ```
#[derive(Clone, Copy)]
pub struct Presence {
    tween: Tween,
}

impl Default for Presence {
    fn default() -> Self {
        Presence {
            tween: Tween::rest(0.),
        }
    }
}

impl Presence {
    /// Already open, without an entrance (a panel that was there when the window opened).
    pub fn shown() -> Self {
        Presence {
            tween: Tween::rest(1.),
        }
    }

    /// Where it is this frame: `None` once it is gone.
    pub fn tick(
        &mut self,
        open: bool,
        enter: Duration,
        exit: Duration,
        window: &mut Window,
        cx: &App,
    ) -> Option<f32> {
        let target = if open { 1. } else { 0. };
        let still = cx.reduce_motion();
        if (self.tween.to - target).abs() > f32::EPSILON {
            // In: a quick start that settles. Out: a gentler curve, so a short exit reads as a
            // fade rather than a cut (`ease_out` lost three quarters in its first 40 ms of 150).
            let (dur, curve) = if open {
                (enter, ease_out as fn(f32) -> f32)
            } else {
                (exit, ease_exit as fn(f32) -> f32)
            };
            self.tween.retarget(target, dur, curve, still);
        }
        let (v, moving) = self.tween.now();
        if moving && !still {
            window.request_animation_frame();
        }
        let v = if still { target } else { v };
        (open || v > 0.001).then_some(v)
    }

    /// On its way out: still drawn, but it should take no clicks or keys.
    pub fn leaving(&self) -> bool {
        self.tween.to == 0.
    }
}

/// A `Presence` kept in element state under `id`, for things drawn inside a view that stays
/// (a menu of a list, a toast in a stack). Call it every frame, open or not.
pub fn presence(
    window: &mut Window,
    cx: &mut App,
    id: impl Into<ElementId>,
    open: bool,
    enter: Duration,
    exit: Duration,
) -> Option<f32> {
    let state = window.use_keyed_state(id, cx, |_, _| Presence::default());
    let mut p = *state.read(cx);
    let v = p.tick(open, enter, exit, window, cx);
    state.update(cx, |s, _| *s = p);
    v
}

// ---- styles at a progress `v` (0 hidden … 1 in place) --------------------------------------------

/// How opaque a card is at its progress `v`: the ground leads, the movement trails. GPUI fades
/// a card part by part, so while its ground was half there the bars and words under it struck
/// through its own; now it covers them within the first frames and uncovers them in the last.
pub fn lead(v: f32) -> f32 {
    1. - (1. - v.clamp(0., 1.)).powf(2.5)
}

/// Fades in while rising `by` px into place (`RISE` for a dialog card or a section).
pub fn rise_by<E: Styled>(el: E, v: f32, by: f32) -> E {
    let shift = by * (1. - v);
    el.opacity(lead(v)).mt(px(shift)).mb(px(-shift))
}

/// Fades in while dropping `DROP` px from its trigger above: a menu or popover that opens
/// downward. `up` for one that opens upward.
pub fn drop<E: Styled>(el: E, v: f32, up: bool) -> E {
    let shift = DROP * (1. - v) * if up { 1. } else { -1. };
    el.opacity(lead(v)).mt(px(shift)).mb(px(-shift))
}

/// Fades in while sliding `by` px in from the right edge: a drawer.
pub fn slide_in_right<E: Styled>(el: E, v: f32, by: f32) -> E {
    el.opacity(lead(v)).mr(px(-by * (1. - v)))
}

// ---- one-shot entrances -------------------------------------------------------------------------

/// Fades in without shifting margins: safe for full-window looks, tabs, and headers.
pub fn enter_fade<E: Styled + IntoElement + 'static>(
    el: E,
    id: impl Into<ElementId>,
    duration: Duration,
) -> impl IntoElement {
    el.with_animation(
        id,
        Animation::new(d(duration)).with_easing(ease_out),
        move |this, delta| this.opacity(delta),
    )
}

/// Fades in while gliding upward by `offset_px` over `duration`.
pub fn enter_fade_slide_y<E: Styled + IntoElement + 'static>(
    el: E,
    id: impl Into<ElementId>,
    offset_px: f32,
    duration: Duration,
) -> impl IntoElement {
    el.with_animation(
        id,
        Animation::new(d(duration)).with_easing(ease_out),
        move |this, delta| {
            let shift = offset_px * (1. - delta);
            this.opacity(delta).mt(px(shift)).mb(px(-shift))
        },
    )
}

/// Fades in while rising `offset_px`, `delay` later than its neighbours (a stagger): the
/// animation runs over `duration + delay` and stays still for the first `delay`.
pub fn enter_staggered<E: Styled + IntoElement + 'static>(
    el: E,
    id: impl Into<ElementId>,
    offset_px: f32,
    duration: Duration,
    delay: Duration,
) -> impl IntoElement {
    let total = d(duration + delay);
    let lead = delay.as_secs_f32() / (duration + delay).as_secs_f32().max(0.001);
    el.with_animation(id, Animation::new(total), move |this, delta| {
        let t = ((delta - lead) / (1. - lead).max(0.001)).clamp(0., 1.);
        let e = ease_out(t);
        let shift = offset_px * (1. - e);
        this.opacity(e).mt(px(shift)).mb(px(-shift))
    })
}

// ---- status and loops ----------------------------------------------------------------------------
//
// The only loop is the spinner, while something is being waited for. It is a GPU sprite animation
// (`Svg::with_timed_transformation`): the window paints it once and then only turns it in the
// scene it already has, at a capped rate, instead of drawing the whole window on every frame.

/// A status dot: full colour with a soft still ring when `active`, paler when not. It does not
/// breathe: a loop that never ends drew the eye to a thing that had not changed.
pub fn status_dot(size_px: f32, color: Hsla, active: bool) -> impl IntoElement {
    let core =
        div()
            .size(px(size_px))
            .rounded_full()
            .bg(if active { color } else { color.opacity(0.45) });
    div()
        .relative()
        .flex_shrink_0()
        .size(px(size_px))
        .middle()
        .when(active, |d| {
            d.child(
                div()
                    .absolute()
                    .size(px(size_px + 6.))
                    .rounded_full()
                    .bg(color.opacity(0.22)),
            )
        })
        .child(core)
}

/// The set's spinner (`loader-circle`) turning, or still when `reduced`
/// motion is on; `size_px` snaps to 12 / 16 / 20 / 24 like every icon.
pub fn spinner_in(
    id: impl Into<ElementId>,
    size_px: f32,
    color: Hsla,
    reduced: bool,
) -> gpui_kit::AnyElement {
    let _ = id.into();
    let icon = gpui_kit::svg()
        .path(crate::theme::icon_path("loader-circle", false))
        .size(px(crate::theme::icon_size(size_px)))
        .flex_shrink_0()
        .text_color(color);
    if reduced {
        icon.into_any_element()
    } else {
        icon.with_timed_transformation(
            TimedTransformation::rotation(d(SPIN), Transformation::default()).with_max_fps(40.),
        )
        .into_any_element()
    }
}

/// The set's spinner turning (respects reduced motion).
pub fn spinner(id: impl Into<ElementId>, size_px: f32, color: Hsla) -> impl IntoElement {
    spinner_in(id, size_px, color, reduced())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_at_zero_end_at_one_and_never_turn_back() {
        for f in [ease_out, ease_in_out, ease_exit] {
            assert_eq!(f(0.), 0.);
            assert_eq!(f(1.), 1.);
            let mut last = 0.;
            for i in 1..=100 {
                let v = f(i as f32 / 100.);
                assert!(v + 1e-4 >= last, "{v} after {last}");
                last = v;
            }
        }
    }

    #[test]
    fn ease_out_is_quick_at_first_and_ease_in_out_is_symmetric() {
        assert!(ease_out(0.2) > 0.4, "{}", ease_out(0.2));
        assert!((ease_in_out(0.5) - 0.5).abs() < 0.02);
        assert!(ease_in_out(0.1) < 0.05);
    }

    #[test]
    fn the_bezier_matches_css_ease() {
        // CSS `ease` at half time is about 0.8024.
        let v = cubic_bezier(0.25, 0.1, 0.25, 1., 0.5);
        assert!((v - 0.8024).abs() < 0.005, "{v}");
    }

    #[test]
    fn a_card_covers_what_is_under_it_before_it_stands_still() {
        assert_eq!((lead(0.), lead(1.)), (0., 1.));
        assert!(lead(0.5) > 0.8, "{}", lead(0.5));
        // On its way out the last thing seen of it is short.
        assert!(lead(0.1) < 0.25, "{}", lead(0.1));
        // Tweens end a hair past their ends: never a NaN.
        assert_eq!((lead(-0.01), lead(1.01)), (0., 1.));
    }

    #[test]
    fn a_retarget_starts_from_where_the_value_is() {
        let mut t = Tween::rest(0.);
        t.retarget(1., Duration::from_secs(3600), ease_out, false);
        let (v, moving) = t.now();
        assert!(moving && v < 0.01);
        t.retarget(0., Duration::from_secs(1), ease_out, false);
        assert!(t.from < 0.01 && t.to == 0.);
        t.retarget(1., Duration::from_secs(1), ease_out, true);
        assert_eq!(t.now(), (1., false));
    }

    #[test]
    fn slow_motion_stretches_durations() {
        set_slow(4.);
        assert_eq!(d(ms(100)), ms(400));
        set_slow(1.);
        assert_eq!(d(ms(100)), ms(100));
    }
}
