//! What the Statistics screen is built of, in either look: Tablo's tiles with big figures and
//! the one lime accent, or Classic's calm panels with Air green and Intake blue.

use crate::theme::KeyStop as _;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use web_time::Instant;

use gpui_kit::{
    Bounds, BoxShadow, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    canvas, div, point, prelude::FluentBuilder as _, px,
};

use crate::{
    api::Kind,
    i18n::L,
    motion,
    prefs::{Flow, Look},
    theme::{self, Palette, mix},
    views::hero,
};

use super::StatsView;

/// Where a switch's segments stood in the last frame, and where its highlight set off from
/// when the choice changed: the highlight slides from the old choice to the new one.
struct Pill {
    /// The box the highlight is placed in, and each segment's box (window coordinates).
    frame: Rc<Cell<Bounds<Pixels>>>,
    boxes: Rc<RefCell<Vec<Option<Bounds<Pixels>>>>>,
    on: usize,
    from: Option<[f32; 4]>,
    at: Instant,
    /// Where it was drawn last: x, y, width, height in `frame`.
    last: Option<[f32; 4]>,
}

impl Pill {
    fn new(on: usize) -> Self {
        Pill {
            frame: Rc::default(),
            boxes: Rc::default(),
            on,
            from: None,
            at: Instant::now(),
            last: None,
        }
    }

    /// Where the highlight is this frame (None until the segments have been measured), and
    /// whether it still moves.
    fn place(&mut self, on: usize, n: usize, still: bool) -> (Option<[f32; 4]>, bool) {
        self.boxes.borrow_mut().resize(n, None);
        if on != self.on {
            self.on = on;
            self.from = if still { None } else { self.last };
            self.at = Instant::now();
        }
        let f = self.frame.get();
        let Some(b) = self.boxes.borrow().get(on).copied().flatten() else {
            self.last = None;
            return (None, false);
        };
        let to = [
            (b.origin.x - f.origin.x).as_f32(),
            (b.origin.y - f.origin.y).as_f32(),
            b.size.width.as_f32(),
            b.size.height.as_f32(),
        ];
        let (rect, moving) = match self.from {
            Some(from) => {
                let t = self.at.elapsed().as_secs_f32() / motion::d(motion::MOVE).as_secs_f32();
                if t >= 1. {
                    self.from = None;
                    (to, false)
                } else {
                    let e = motion::ease_in_out(t);
                    (
                        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * e),
                        true,
                    )
                }
            }
            None => (to, false),
        };
        self.last = Some(rect);
        (Some(rect), moving)
    }
}

/// A canvas over its parent that notes the parent's box each frame.
fn measure(note: impl Fn(Bounds<Pixels>) + 'static) -> impl IntoElement {
    canvas(move |b, _, _| note(b), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// The colours and measures of one look.
#[derive(Clone, Copy)]
pub struct Skin {
    pub p: Palette,
    pub classic: bool,
    /// Air's colour and Intake's, in charts and legends.
    pub air: Hsla,
    pub intake: Hsla,
    /// Traffic of days that kept no split.
    pub unsplit: Hsla,
    /// Air is on (`AppModel::air_on`): the two networks are told apart. Without it there is
    /// only what was sent and what was received.
    pub split: bool,
    /// What grew, what is best.
    pub accent: Hsla,
    /// The size of the big figures.
    pub fig: f32,
}

impl Skin {
    pub fn new(p: &Palette, split: bool) -> Self {
        let classic = p.look == Look::Classic;
        // Paper's lime is black: the year grid's olive keeps it a colour on light Tablo.
        let lime = if p.dark {
            p.green
        } else {
            mix(gpui_kit::rgba(theme::DARK.green).into(), p.green, 0.52)
        };
        let (air, intake) = if classic {
            (p.green, p.blue)
        } else if p.dark {
            (lime, p.blue.opacity(0.62))
        } else {
            (lime, p.text.opacity(0.55))
        };
        Self {
            p: *p,
            classic,
            air,
            intake,
            unsplit: p.text_3.opacity(0.7),
            split,
            accent: if classic { p.green } else { lime },
            fig: if classic { 28. } else { 38. },
        }
    }

    /// A tile (Tablo) or a panel (Classic).
    pub fn panel(&self) -> Div {
        if self.classic {
            let p = &self.p;
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(6.))
                .px(px(14.))
                .py(px(12.))
                .rounded(theme::r(8.))
                .bg(if p.dark { p.bg_2 } else { p.surface })
                .border_1()
                .border_color(if p.dark { p.line } else { p.line_2 })
        } else {
            hero::tile(&self.p)
        }
    }

    /// A panel's title, a caption beside it and controls on the right. A caption that has no room
    /// for all its words is not there at all; controls without the room beside the title go
    /// under it.
    pub fn head(&self, title: &str, caption: Option<String>, right: Option<Div>) -> Div {
        let p = &self.p;
        let line = theme::fs(20.);
        // Its line begins with nothing, so words wider than the room wrap to the next one, out of
        // sight.
        let caption = div()
            .flex_1()
            .min_w_0()
            .h(line)
            .line_height(line)
            .overflow_hidden()
            .flex()
            .flex_wrap()
            .child(div().h(line))
            .children(caption.map(|c| {
                div()
                    .whitespace_nowrap()
                    .text_size(theme::fs(11.5))
                    .text_color(p.text_3)
                    .child(c)
            }));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(8.))
            .gap_y(px(4.))
            .min_h(px(22.))
            .child(
                // Two words of big text may take two lines in a small tile.
                div()
                    .max_w_full()
                    .text_size(theme::fs(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(title.to_owned()),
            )
            .child(caption)
            // A switch is a little taller than the title: the line keeps its height, so the
            // titles of two panels side by side stand level.
            .children(right.map(|d| d.my(px(-2.))))
    }

    /// A line of quiet text where there is nothing to show yet.
    pub fn empty(&self, text: &str) -> Div {
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_center()
            .px(px(16.))
            .py(px(10.))
            .text_size(theme::fs(12.))
            .line_height(theme::fs(17.))
            .text_color(self.p.text_2)
            .child(text.to_owned())
    }

    /// The colour of the pictures that tell of `flow` in one ink: the page's accent, and for
    /// what was received alone Intake's. Tablo's, a grey beside Air's colour, is nearer to full
    /// ink where it has the page to itself.
    pub fn ink(&self, flow: Flow) -> Hsla {
        match flow {
            Flow::All | Flow::Up => self.accent,
            Flow::Down if self.classic => self.intake,
            Flow::Down => self.p.text.opacity(if self.p.dark { 0.8 } else { 0.66 }),
        }
    }

    /// A square of a map where nothing moved: below the faintest ink, in light themes too.
    pub fn off(&self) -> Hsla {
        let c = self.p.piece_miss;
        c.opacity(c.a * if self.p.dark { 1. } else { 0.55 })
    }

    /// The line of the period before, behind the one of now.
    pub fn past(&self) -> Hsla {
        self.p.text_3.opacity(self.p.text_3.a * 0.6)
    }

    /// A legend's key with its number beside it (none when `value` is empty).
    pub fn key_with(&self, color: Hsla, label: &str, value: String) -> Div {
        self.key(color, label).when(!value.is_empty(), |d| {
            d.child(
                self.tnum()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.p.text)
                    .child(value),
            )
        })
    }

    /// A square of colour and a word: a legend.
    pub fn key(&self, color: Hsla, label: &str) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(5.))
            .text_size(theme::fs(11.5))
            .text_color(self.p.text_2)
            .whitespace_nowrap()
            .child(
                div()
                    .size(px(8.))
                    .rounded(theme::r(if self.classic { 2. } else { 2.5 }))
                    .bg(color),
            )
            .child(label.to_owned())
    }

    /// The network before the rest of a line ("Air, 7 Dec"); nothing while there is one.
    pub fn of_net(&self, kind: Kind, rest: String) -> String {
        match (self.split, kind) {
            (false, _) => rest,
            (true, Kind::Air) => format!("{}, {rest}", L("Air", "Эфир")),
            (true, Kind::Intake) => format!("{}, {rest}", L("regular", "обычная сеть")),
        }
    }

    /// Text in tabular figures.
    pub fn tnum(&self) -> Div {
        div().font_features(theme::tnum())
    }

    /// A tab's colour for what it received: the same hue, lighter, so the part under the line
    /// reads as the other direction.
    pub fn down(&self, c: Hsla) -> Hsla {
        c.opacity(c.a * if self.classic { 0.62 } else { 0.78 })
    }
}

/// `n` times the size of a text of the design: the room for a few words or figures of it, which
/// grows with the user's text size (`theme::fs` keeps big sizes as they are).
pub fn em(size: f32, n: f32) -> Pixels {
    px((theme::fs(size).as_f32() * n).round())
}

/// Choices side by side, one of them on: the period switch and the tabs of the panels.
/// `small` is the size inside a panel's title. The highlight moves to a new choice at once;
/// the others answer the pointer with a shade and Tab with a ring, Enter or Space picks.
#[allow(clippy::too_many_arguments)]
pub fn segmented(
    id: &'static str,
    labels: Vec<&'static str>,
    on: usize,
    small: bool,
    skin: &Skin,
    window: &mut Window,
    cx: &mut Context<StatsView>,
    pick: impl Fn(&mut StatsView, usize, &mut Context<StatsView>) + Clone + 'static,
) -> Div {
    let p = skin.p;
    let (h, size, pad) = if small {
        (22., 11.5, 8.)
    } else {
        (28., 12.5, 12.)
    };
    let radius = if skin.classic { 6. } else { 9. };
    let n = labels.len();
    // A switch answers at once (the owner's rule for tab and filter switches: no sliding
    // highlight, as in the title bar and Classic's side panel).
    let still = true;
    let pill = window.use_keyed_state(SharedString::from(format!("{id}-pill")), cx, |_, _| {
        Pill::new(on)
    });
    let (rect, moving) = pill.update(cx, |s, _| s.place(on, n, still));
    if moving {
        window.request_animation_frame();
    }
    let (frame, boxes) = {
        let s = pill.read(cx);
        (s.frame.clone(), s.boxes.clone())
    };
    // The look of the choice: on the sliding highlight once the segments are measured, on the
    // segment itself before that.
    fn chosen<E: gpui_kit::Styled>(d: E, classic: bool, p: &Palette) -> E {
        if classic {
            d.bg(p.raise_3)
        } else {
            d.bg(p.menu).shadow(vec![BoxShadow {
                color: gpui_kit::black().opacity(if p.dark { 0.3 } else { 0.08 }),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            }])
        }
    }
    let highlight = rect.map(|[x, y, w, hh]| {
        chosen(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(hh))
                .rounded(theme::r(radius)),
            skin.classic,
            &p,
        )
    });
    let (hover_bg, press_bg) = (p.raise_2, p.raise_3);
    div()
        .relative()
        .flex()
        .flex_shrink_0()
        .gap(px(2.))
        .p(px(2.))
        .rounded(theme::r(radius + 2.))
        .map(|d| {
            if skin.classic {
                d.border_1().border_color(p.line_2)
            } else {
                d.bg(if small { p.raise_2 } else { p.bg_2 })
                    .when(!small, |d| d.border_1().border_color(p.line))
            }
        })
        .child(measure(move |b| frame.set(b)))
        .children(highlight)
        .children(labels.into_iter().enumerate().map(|(i, label)| {
            let selected = i == on;
            let pick = pick.clone();
            let boxes = boxes.clone();
            let k = if selected { 1. } else { 0. };
            div()
                .id(SharedString::from(format!("{id}-{i}")))
                .debug_selector(|| format!("{id}-{i}"))
                .relative()
                .h(px(h))
                .px(px(pad))
                .flex()
                .items_center()
                .rounded(theme::r(radius))
                .text_size(theme::fs(size))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(mix(p.text, p.text_2, k))
                .key_stop()
                .child(measure(move |b| {
                    if let Some(slot) = boxes.borrow_mut().get_mut(i) {
                        *slot = Some(b);
                    }
                }))
                .when(selected && rect.is_none(), |d| chosen(d, skin.classic, &p))
                .when(!selected, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(hover_bg).text_color(p.text))
                        .active(move |s| s.bg(press_bg))
                        .on_click(cx.listener(move |this, _, _, cx| pick(this, i, cx)))
                })
                .child(label)
                .into_any_element()
        }))
}

/// A row of a list inside a panel: a label, a value and a note under or beside it.
pub fn stat_row(label: &str, value: String, note: String, skin: &Skin) -> Div {
    let p = &skin.p;
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .min_h(px(26.))
        .text_size(theme::fs(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .line_clamp(2)
                .text_ellipsis()
                .text_color(p.text_2)
                .child(label.to_owned()),
        )
        .child(
            skin.tnum()
                .flex_shrink_0()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .whitespace_nowrap()
                .child(value),
        )
        .child(
            skin.tnum()
                .flex_shrink_0()
                .w(px(172.))
                .text_right()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(theme::fs(11.5))
                .text_color(p.text_3)
                .child(note),
        )
}

/// A small floating card over a chart: the hover's tooltip.
pub fn bubble(skin: &Skin) -> Div {
    let p = &skin.p;
    div()
        .absolute()
        .flex()
        .flex_col()
        .gap(px(3.))
        .px(px(10.))
        .py(px(8.))
        .rounded(theme::r(if skin.classic { 6. } else { 10. }))
        .bg(p.menu)
        .border_1()
        .border_color(p.line_2)
        .shadow(p.shadow_sm())
        .text_size(theme::fs(11.5))
        .text_color(p.text_2)
        .whitespace_nowrap()
}

/// A line of a tooltip: a swatch (or none), a word and a value.
pub fn bubble_line(color: Option<Hsla>, label: &str, value: String, skin: &Skin) -> Div {
    let p = &skin.p;
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .size(px(7.))
                .rounded(theme::r(2.))
                .when_some(color, |d, c| d.bg(c)),
        )
        .child(div().flex_1().child(label.to_owned()))
        .child(
            skin.tnum()
                .ml(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(value),
        )
}
