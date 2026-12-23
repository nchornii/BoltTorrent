//! Toasts: short notes that slide in at the bottom, over the status bar, with an optional button
//! and a close button. Tablo has them at the right (left of its details column), Classic at the
//! left over the filter sidebar (`classic::toast_room`); while a dialog is open they keep to the
//! left, away from its buttons. They live in the model (`model_toasts.rs`), which also removes
//! them when their time is up; the pointer over one of them stops that clock.
//!
//! What kind of news it is shows before a word is read: a check, an «i», a red triangle on a
//! faint red ground, a question with its button filled. A thin bar runs out only where the time
//! left matters, under a button that will be gone («Вернуть») and a countdown.
//!
//! Drawn aside, toward the edge it stands at, a toast goes; the other way it gives a little and
//! comes back.
//!
//! How they move: a toast rises in from the bottom edge by its own height (`TOAST_IN`), in step
//! with the ones above it making room, so it never slides under them; one that goes fades out
//! sinking a little toward the edge (`TOAST_OUT`), and the ones above it slide down into its
//! place (`MOVE`, in and out). The stack is laid out by hand from each toast's measured height,
//! so the moves are offsets and nothing jumps.

use crate::theme::{KeyStop as _, Words as _};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use gpui_kit::{
    AsyncApp, Context, DispatchPhase, Entity, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window, canvas, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::AfterDone,
    model::{AppModel, Toast, ToastTone},
    prefs::Look,
    motion::{self, Presence},
    theme::{self, Palette, glyph, size},
    views::{dialogs::icon_button, tablo::meters},
};

/// The room between two toasts.
const GAP: f32 = 8.;
/// A toast's width (Classic's may be narrower, as its sidebar).
pub(crate) const TOAST_W: f32 = 380.;
/// A toast narrower than this puts its button (and an unlock's badges) on a line of its own.
const NARROW: f32 = 300.;

/// Where the stack stands: the side of the window it keeps to, its offset from that side and
/// from the bottom, and the toasts' width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub left: bool,
    pub x: f32,
    pub bottom: f32,
    pub w: f32,
}

impl Spot {
    pub(crate) fn left(x: f32, bottom: f32, w: f32) -> Self {
        Spot {
            left: true,
            x,
            bottom,
            w,
        }
    }

    fn right(x: f32, bottom: f32) -> Self {
        Spot {
            left: false,
            x,
            bottom,
            w: TOAST_W,
        }
    }
}
/// How far a toast on its way out sinks toward the edge.
const NUDGE: f32 = motion::RISE;

/// A toast on screen: in the model still, or on its way out.
struct Entry {
    toast: Toast,
    presence: Presence,
    live: bool,
    /// Where its bottom edge goes in the stack (above the stack's foot), and where it was
    /// last drawn.
    target: f32,
    bottom: f32,
    /// How far it was drawn aside when it was last drawn.
    x: f32,
}

/// Farther than this from where it was pressed a toast is drawn, not pressed.
const DRAWN: f32 = 6.;
/// Let go this far out, or a little out with some speed (px a ms), it goes.
const OUT: f32 = 45.;
const FLICK: (f32, f32) = (18., 0.3);
/// The other way it gives this much at most.
const GIVE: f32 = 20.;

/// A toast under the pressed pointer.
struct Swipe {
    id: u64,
    from: Point<Pixels>,
    at: std::time::Instant,
    /// How far it is out, once it is drawn and not pressed.
    x: Option<f32>,
}

/// How far a toast follows a pointer `dx` away from where it took it: all the way toward its
/// edge (`left`), less and less the other way.
fn follow(dx: f32, left: bool) -> f32 {
    let out = if left { -dx } else { dx };
    let out = if out >= 0. { out } else { out / (1.5 + out.abs() / GIVE) };
    if left { -out } else { out }
}

/// Whether a toast let go `x` px out after `ms` goes.
fn thrown(x: f32, ms: f32, left: bool) -> bool {
    let out = if left { -x } else { x };
    out >= OUT || (out >= FLICK.0 && out / ms.max(1.) >= FLICK.1)
}

pub struct ToastsView {
    model: Entity<AppModel>,
    /// The toasts on screen in the model's order, the leaving ones where they were.
    shown: Vec<Entry>,
    /// Each toast's height as last laid out.
    heights: Rc<RefCell<HashMap<u64, f32>>>,
    /// Low-rate timer for the TTL bar and remaining power countdown seconds.
    bar_tick: Option<Task<()>>,
    tick_interval: Duration,
    swipe: Option<Swipe>,
    /// The toast just drawn aside: letting it go over its button presses nothing.
    drawn: Option<u64>,
    /// The toast the pointer is over.
    over: Option<u64>,
}

impl ToastsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            shown: Vec::new(),
            heights: Rc::new(RefCell::new(HashMap::new())),
            bar_tick: None,
            tick_interval: Duration::ZERO,
            swipe: None,
            drawn: None,
            over: None,
        }
    }

    fn hover(&mut self, id: u64, over: bool, cx: &mut Context<Self>) {
        if over {
            self.over = Some(id);
        } else if self.over == Some(id) {
            self.over = None;
        }
        self.hold(cx);
    }

    /// The clock stands still under the pointer and while a toast is held.
    fn hold(&mut self, cx: &mut Context<Self>) {
        let over = self.over.is_some() || self.swipe.is_some();
        self.model.update(cx, |m, cx| m.toasts_under_pointer(over, cx));
    }

    fn draw_aside(&mut self, at: Point<Pixels>, left: bool, cx: &mut Context<Self>) {
        let Some(s) = &mut self.swipe else { return };
        let dx = (at.x - s.from.x).as_f32();
        if s.x.is_some() || dx.abs() > DRAWN {
            s.x = Some(follow(dx, left));
            cx.notify();
        }
    }

    fn let_go(&mut self, left: bool, cx: &mut Context<Self>) {
        let Some(s) = self.swipe.take() else { return };
        self.drawn = s.x.map(|_| s.id);
        let ms = s.at.elapsed().as_secs_f32() * 1000.;
        if s.x.is_some_and(|x| thrown(x, ms, left)) {
            self.model.update(cx, |m, cx| {
                // A countdown is cancelled by its button, not brushed off.
                if m.toasts.iter().any(|t| t.id == s.id && t.power.is_none()) {
                    m.dismiss(s.id, cx);
                }
            });
        }
        self.hold(cx);
        cx.notify();
    }

    fn sync_bar_tick(&mut self, interval: Duration, cx: &mut Context<Self>) {
        if self.tick_interval == interval {
            return;
        }
        self.tick_interval = interval;
        if interval.is_zero() {
            self.bar_tick = None;
            return;
        }
        self.bar_tick = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(interval)
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }));
    }

    /// Takes in the model's list: new toasts join at the end, gone ones start leaving.
    fn merge(&mut self, toasts: &[Toast]) {
        for e in &mut self.shown {
            e.live = false;
        }
        for t in toasts {
            match self.shown.iter_mut().find(|e| e.toast.id == t.id) {
                Some(e) => {
                    e.toast = t.clone();
                    e.live = true;
                }
                None => self.shown.push(Entry {
                    toast: t.clone(),
                    presence: Presence::default(),
                    live: true,
                    target: 0.,
                    bottom: 0.,
                    x: 0.,
                }),
            }
        }
    }
}

/// What the news is about, at a glance: the sign before the words, and its colour.
fn sign(t: &Toast, p: &Palette) -> (&'static str, gpui_kit::Hsla) {
    let icon = match (t.icon, t.power, t.tone) {
        (Some(icon), ..) => icon,
        (_, Some(AfterDone::Sleep), _) => "moon",
        (_, Some(_), _) => "power",
        (.., ToastTone::Error) => "triangle-alert",
        (.., ToastTone::Ok) => "circle-check",
        (.., ToastTone::Info) => "info",
    };
    let color = match t.tone {
        ToastTone::Error => p.red,
        ToastTone::Ok => p.k,
        ToastTone::Info => p.text_2,
    };
    (icon, color)
}

/// One toast: its line, its button and close, and the bar of its time left (`left`, 0 to 1). A
/// leaving one takes no pointer at all.
fn card(
    t: &Toast,
    left: Option<f32>,
    live: bool,
    w: f32,
    p: &Palette,
    cx: &mut Context<ToastsView>,
) -> Stateful<gpui_kit::Div> {
    let (icon, color) = sign(t, p);
    let id = t.id;
    let error = t.tone == ToastTone::Error;
    let ground = if error { theme::over(p.red.opacity(0.09), p.menu) } else { p.menu };
    let edge = if error { theme::over(p.red.opacity(0.32), p.menu) } else { p.line_2 };
    // The button is what the toast asks: filled, a step over the card.
    let (face, over) = (theme::mix(ground, p.text, 0.9), theme::mix(ground, p.text, 0.84));
    let press = theme::mix(ground, p.text, 0.77);
    let action = t.action.as_ref().map(|a| {
        div()
            .id(SharedString::from(format!("toast-{id}-action")))
            .flex_shrink_0()
            .h(px(28.))
            .px(px(12.))
            .rounded_full()
            .flex()
            .items_center()
            .bg(face)
            .text_size(theme::fs(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(a.label.clone())
            .when(live, |d| {
                d.cursor_pointer().key_stop()
                    .hover(move |s| s.bg(over))
                    .active(move |s| s.bg(press))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.drawn != Some(id) {
                            this.model.update(cx, |m, cx| m.run_toast_action(id, cx));
                        }
                    }))
            })
    });
    let narrow = w < NARROW;
    let mut line = div().flex().gap(px(10.));
    line = if narrow {
        line.items_start()
    } else {
        line.items_center()
    };
    // Beside several lines of a narrow toast the sign stands at the first.
    let sign = theme::svg_icon_as(icon, 16., color, true)
        .flex_shrink_0()
        .when(narrow, |d| d.mt(theme::fs(2.)));
    // The words start past the sign: so do the button and the bar under them.
    let words = 26.;
    let mut under = None;
    line = if t.awards.is_empty() {
        let action = if narrow {
            under = action.map(|a| div().pl(px(words)).flex().child(a));
            None
        } else {
            action
        };
        // An error told again counts itself; a note told again only stays longer.
        let again = if error && t.times > 1 { format!(" ×{}", t.times) } else { String::new() };
        line.child(sign)
            .child(
                div()
                    .rest()
                    .child(super::dialogs::rich(
                        &[(&t.message(), None), (&again, Some((p.text_3, FontWeight::MEDIUM)))],
                        p.text,
                    )),
            )
            .children(action)
    } else {
        // An unlock: its badges, what it is, and its button under the words.
        let action = action.map(IntoElement::into_any_element);
        line.child(crate::views::achievements::toast_line(t, narrow, p, action))
    };
    // 26 px to the eye; the target takes the toast's right padding and the room above and
    // below it (32 px).
    let close = icon_button(
        SharedString::from(format!("toast-{id}-close")),
        theme::icon_inherit(glyph::CANCEL, 12.),
        26.,
        32.,
        13.,
        p.text_3,
        p.text,
        p,
    );
    // Hiding the only Cancel control would leave a pending shutdown invisible.
    if t.power.is_none() {
        line = line.child(if live {
            close.on_click(cx.listener(move |this, _, _, cx| {
                if this.drawn != Some(id) {
                    this.model.update(cx, |m, cx| m.dismiss(id, cx));
                }
            }))
        } else {
            close
        });
    }
    div()
        .id(SharedString::from(format!("toast-{id}")))
        .debug_selector(|| "toast".to_owned())
        .when(live, |d| {
            d.on_hover(cx.listener(move |this, over: &bool, _, cx| this.hover(id, *over, cx)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                        this.drawn = None;
                        this.swipe = Some(Swipe {
                            id,
                            from: e.position,
                            at: std::time::Instant::now(),
                            x: None,
                        });
                        this.hold(cx);
                        cx.notify();
                    }),
                )
        })
        .w(px(w))
        .col()
        .gap(px(8.))
        .pl(px(14.))
        .pr(px(8.))
        .py(px(10.))
        .rounded(theme::r(14.))
        .border_1()
        .border_color(edge)
        .bg(ground)
        .shadow(p.shadow())
        .text_size(theme::fs(12.5))
        .child(line)
        .children(under)
        .when_some(left, |d, l| {
            d.child(
                // Along the foot, in line with the words; it adds no height.
                div()
                    .absolute()
                    .left(px(14. + words))
                    .right(px(14.))
                    .bottom(px(4.))
                    .child(meters::meter(l, 2., p.text_3, p.piece_miss).w_full()),
            )
        })
}

/// Where the stack stands. Tablo: bottom right, left of the details column when it is docked
/// on the right (its foot holds Pause, the folder and «⋯»), as wide as the layout makes it; the
/// statistics show no details: the corner then. Classic: bottom left over the filter sidebar
/// (`classic::toast_room`). An open dialog has its buttons at the right of its foot: over it they
/// stand at the left in both.
fn corner(m: &AppModel, window: &Window, cx: &gpui_kit::App) -> Spot {
    use crate::layout::{InspectorDock, LIST_MIN};
    let vp = crate::chrome::room(window);
    let (vw, vh) = (vp.width.as_f32(), vp.height.as_f32());
    let plain = Spot::right(16., size::status_bar() + 12.);
    match m.look() {
        Look::Classic => crate::views::classic::toast_room(
            &m.prefs.layout.classic,
            m.pane_folded,
            crate::views::popout::is_open(cx, crate::layout::Panel::Details),
            m.stats_open,
            vh,
        ),
        Look::Tablo if m.modal_open() => Spot::left(plain.x, plain.bottom, plain.w),
        Look::Tablo if m.stats_open => plain,
        Look::Tablo => {
            let tl = &m.prefs.layout.tablo;
            // As `AppView::tablo_main` shows it.
            let side = match m.view {
                crate::model::ViewMode::Rows => tl.inspector == InspectorDock::Right,
                crate::model::ViewMode::Table => {
                    m.side_open && tl.inspector != InspectorDock::Left
                }
            };
            if side {
                // The main area's padding, the column, the gap to the list, and a little air.
                Spot::right(12. + tl.inspector_width(vw, LIST_MIN) + 12. + 4., plain.bottom)
            } else {
                plain
            }
        }
    }
}

impl Render for ToastsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("toasts");
        let p = theme::colors(cx);
        let toasts = self.model.read(cx).toasts.clone();
        let still = cx.reduce_motion();
        self.merge(&toasts);
        // One that went from under the pointer says so itself: nothing is under it now.
        let here = |id: u64| toasts.iter().any(|t| t.id == id);
        if self.over.is_some_and(|id| !here(id)) || self.swipe.as_ref().is_some_and(|s| !here(s.id)) {
            self.over = self.over.filter(|id| here(*id));
            self.swipe = None;
            let me = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = me.update(cx, |this, cx| this.hold(cx));
            });
        }
        // The time left of those that show it.
        let left: HashMap<u64, f32> = {
            let m = self.model.read(cx);
            toasts
                .iter()
                .filter(|t| t.ttl > 0 && (t.power.is_some() || t.action.is_some()))
                .map(|t| {
                    let spent = t.spent(&m.toast_clock, cx).as_secs_f32() / t.ttl as f32;
                    (t.id, (1. - spent).clamp(0., 1.))
                })
                .collect()
        };

        // Where each live toast goes: stacked up from the foot in the model's order, the
        // newest lowest. One not measured yet takes no room (it is drawn unseen for a frame).
        let heights = self.heights.borrow().clone();
        let mut acc = 0.;
        let mut targets: HashMap<u64, f32> = HashMap::new();
        for t in toasts.iter().rev() {
            targets.insert(t.id, acc);
            if let Some(h) = heights.get(&t.id) {
                acc += h + GAP;
            }
        }

        let mut ticking = false;
        let mut leaving = Vec::new();
        let mut live = Vec::new();
        let mut keep = Vec::with_capacity(self.shown.len());
        for mut e in std::mem::take(&mut self.shown) {
            let id = e.toast.id;
            let measured = heights.contains_key(&id);
            if e.live && !measured {
                // First frame: laid out unseen, so the next one knows its height.
                live.push((e.toast.clone(), 0., 0., 0., false));
                keep.push(e);
                continue;
            }
            let Some(v) = e
                .presence
                .tick(e.live, motion::TOAST_IN, motion::TOAST_OUT, window, cx)
            else {
                self.heights.borrow_mut().remove(&id);
                continue;
            };
            if e.live {
                let target = targets.get(&id).copied().unwrap_or(0.);
                // Making room for a newcomer goes with its entrance; closing a gap is a move
                // on screen.
                let (dur, curve): (_, fn(f32) -> f32) = if target > e.target {
                    (motion::TOAST_IN, motion::ease_out)
                } else {
                    (motion::MOVE, motion::ease_in_out)
                };
                e.target = target;
                e.bottom = motion::tween_with(
                    window,
                    cx,
                    SharedString::from(format!("toast-y-{id}")),
                    target,
                    dur,
                    curve,
                );
                ticking |= left.get(&id).is_some_and(|l| *l > 0.);
                // Under the hand it goes with it; let go, it comes back.
                let hand = self.swipe.as_ref().filter(|s| s.id == id).and_then(|s| s.x);
                e.x = motion::tween_unless(
                    window,
                    cx,
                    SharedString::from(format!("toast-x-{id}")),
                    hand.unwrap_or(0.),
                    motion::MOVE,
                    hand.is_some(),
                );
                // In from the edge by its own height: the room the others are making for it.
                let travel = heights.get(&id).copied().unwrap_or(0.) + GAP;
                live.push((e.toast.clone(), e.bottom - travel * (1. - v), e.x, v, true));
            } else if e.x == 0. {
                leaving.push((e.toast.clone(), e.bottom - NUDGE * (1. - v), 0., v, false));
            } else {
                // Drawn aside, it goes on that way.
                let x = e.x + e.x.signum() * NUDGE * 6. * (1. - v);
                leaving.push((e.toast.clone(), e.bottom, x, v, false));
            }
            keep.push(e);
        }
        self.shown = keep;
        let tick = if ticking && !still {
            Duration::from_millis(60)
        } else if ticking && toasts.iter().any(|t| t.power.is_some()) {
            Duration::from_secs(1)
        } else {
            Duration::ZERO
        };
        self.sync_bar_tick(tick, cx);

        // Just over the status bar, above everything but clear of the details (their buttons
        // sit at the bottom). The leaving ones are drawn first, so the others slide over them.
        let spot = corner(self.model.read(cx), window, cx);
        let side = move |d: gpui_kit::Div| if spot.left { d.left_0() } else { d.right_0() };
        let mut stack = div().absolute().bottom(px(spot.bottom));
        stack = if spot.left {
            stack.left(px(spot.x))
        } else {
            stack.right(px(spot.x))
        };
        // Under two or more toasts, a plate of the window's colour from the lowest to the top
        // of the highest: the gaps between them show it, not the panel's text cut in strips.
        // It comes in with the newest toast, as that one fades in.
        let (mut low, mut high, mut alpha) = (f32::MAX, f32::MIN, 1f32);
        for (t, bottom, _, v, on) in &live {
            if let (true, Some(h)) = (*on, heights.get(&t.id)) {
                low = low.min(bottom.max(0.));
                high = high.max(bottom + h);
                alpha = alpha.min(motion::lead(*v));
            }
        }
        if live.iter().filter(|(.., on)| *on).count() > 1 && high > low {
            stack = stack.child(
                side(div().absolute())
                    .bottom(px(low))
                    .w(px(spot.w))
                    .h(px(high - low))
                    .rounded(theme::r(14.))
                    .bg(p.bg)
                    .opacity(alpha),
            );
        }
        if self.swipe.is_some() {
            // The pointer is followed wherever it goes, over the edge of the toast too.
            let (me, aside) = (cx.weak_entity(), spot.left);
            stack = stack.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let of = me.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let at = e.position;
                                let _ = of.update(cx, |this, cx| this.draw_aside(at, aside, cx));
                            }
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = me.update(cx, |this, cx| this.let_go(aside, cx));
                            }
                        });
                    },
                )
                .size_0(),
            );
        }
        for (t, bottom, x, v, on) in leaving.into_iter().chain(live) {
            let id = t.id;
            let heights = self.heights.clone();
            let measure = canvas(
                move |b, window, _| {
                    let h = b.size.height.as_f32();
                    let mut m = heights.borrow_mut();
                    if m.get(&id).is_none_or(|old| (old - h).abs() > 0.5) {
                        m.insert(id, h);
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .cover();
            let c = card(&t, left.get(&t.id).copied(), on && v > 0., spot.w, &p, cx)
                .when(on && v > 0., |d| d.occlude())
                .absolute();
            let c = if spot.left { c.left(px(x)) } else { c.right(px(-x)) };
            stack = stack.child(
                c.bottom(px(bottom))
                    .opacity(motion::lead(v))
                    .child(measure),
            );
        }
        stack
    }
}
