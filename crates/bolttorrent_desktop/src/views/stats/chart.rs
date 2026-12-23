//! The main chart: a column an hour of today, a day, or a month for long periods. Everything:
//! what was sent stands on the line and what was received hangs under it. One direction alone
//! stands on the bottom and has the whole height. Each in Air's and the regular network's
//! colour. The column under the pointer lights up and shows its numbers in a card beside a
//! crosshair.
//!
//! «Спокойно» (round 13): thin rules (the top, the line or the middle, the bottom) and the
//! columns alone, with no full-height backing behind them, in both looks.
//!
//! The first time there is anything to show, the columns grow out of the line one after
//! another, and never again. Another period or direction is simply there (the owner's rule for
//! switches), and so is new data.

use std::{cell::Cell, rc::Rc, time::Instant};

use chrono::Datelike as _;
use gpui_kit::{
    Bounds, Context, DispatchPhase, Div, FontWeight, Hsla, InteractiveElement as _,
    MouseMoveEvent, ParentElement as _, Pixels, StatefulInteractiveElement as _, Styled as _,
    Window, canvas, div, prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{format, i18n::{L, Lf}, motion, prefs::Flow, theme, views::tablo::meters::Snap};

use super::{
    StatsView,
    data::{Bucket, Sum, Unit, month_name},
    ui::{Skin, bubble, bubble_line, em},
};

pub const CHART_H: f32 = 196.;
/// The width of a column's card, in heights of its letters.
const BUBBLE_W: f32 = 21.2;
/// The first growth: how far behind the first column the last one starts, as a share of one
/// column's growth.
const STAGGER: f32 = 0.35;

/// The column of the scale's labels on the left.
fn gutter_w() -> f32 {
    em(10.5, 5.2).as_f32() + 8.
}

/// Air, Intake and the unsplit rest, in the order they stack from the line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Column {
    up: [f64; 3],
    down: [f64; 3],
}

impl Column {
    /// `split`: the networks are told apart. Without it what was sent stands in Air's place and
    /// colour, what was received in Intake's. What was received stands on the line like what
    /// was sent when it is all the chart tells of.
    fn of(b: &Bucket, split: bool, flow: Flow) -> Self {
        let (up, down) = if split {
            let intake = b.sum.intake();
            (
                [b.sum.air.up, intake.up, b.sum.unsplit.up].map(|v| v as f64),
                [b.sum.air.down, intake.down, b.sum.unsplit.down].map(|v| v as f64),
            )
        } else {
            ([b.sum.up as f64, 0., 0.], [0., b.sum.down as f64, 0.])
        };
        match flow {
            Flow::All => Column { up, down },
            Flow::Up => Column { up, down: [0.; 3] },
            Flow::Down => Column {
                up: down,
                down: [0.; 3],
            },
        }
    }
}

/// The columns of a chart and the busiest one's two halves, which set the scale.
#[derive(Clone, Debug, Default)]
struct Plot {
    cols: Vec<Column>,
    up: f64,
    down: f64,
}

impl Plot {
    fn new(cols: Vec<Column>) -> Plot {
        let most = |f: fn(&Column) -> f64| cols.iter().map(f).fold(0., f64::max);
        Plot {
            up: most(|c| c.up.iter().sum()),
            down: most(|c| c.down.iter().sum()),
            cols,
        }
    }

    fn any(&self) -> bool {
        self.up + self.down > 0.
    }

    fn n(&self) -> f32 {
        self.cols.len().max(1) as f32
    }
}

/// What the chart keeps between frames: the one growth, and the column under the pointer while
/// its highlight and card fade.
#[derive(Default)]
pub struct ChartMotion {
    /// The first growth: when it started; `grown` once it has (it plays once).
    grow: Option<Instant>,
    grown: bool,
    /// The last column under the pointer, and its card.
    hover: Option<usize>,
    tip: Option<Bucket>,
}

impl ChartMotion {
    /// Another chart stands in its place: what was pointed at is gone with the old one.
    pub fn forget_pointer(&mut self) {
        self.hover = None;
        self.tip = None;
    }

    /// How far the first growth is this frame, 0..1; None when it does not play.
    fn growth(&mut self, any: bool, still: bool) -> Option<f32> {
        if any && !self.grown {
            self.grown = true;
            self.grow = (!still).then(Instant::now);
        }
        let t = self
            .grow?
            .elapsed()
            .div_duration_f32(motion::d(motion::GLIDE));
        if t >= 1. {
            self.grow = None;
        }
        (t < 1.).then_some(t)
    }
}

/// How far along the growth of column `i` of `n` is, 0..1, when the whole is at `t`.
pub fn grown(t: f32, i: usize, n: usize) -> f32 {
    let lead = STAGGER * i as f32 / n.max(1) as f32;
    motion::ease_out(((t * (1. + STAGGER)) - lead).clamp(0., 1.))
}

/// Where the line between sent and received stands, as a share of the height from the top:
/// both halves on one scale, so a small download looks small. One direction alone has its line
/// at the bottom, and so has a chart with nothing in it.
fn split_at(max_up: f64, max_down: f64) -> f32 {
    if max_up + max_down <= 0. {
        1.
    } else {
        (max_up / (max_up + max_down)) as f32
    }
}

/// A column's width in its slot: narrower gaps for long spans.
fn bar_width(slot: f32, n: f32) -> f32 {
    let share = 0.62 + 0.1 * ((n - 40.) / 10.).clamp(0., 1.);
    (slot * share).clamp(1.5, 42.)
}

/// The colours of the marks.
#[derive(Clone, Copy)]
struct Look {
    colors: [Hsla; 3],
    down_colors: [Hsla; 3],
    /// The band behind the column under the pointer.
    band: Hsla,
    line: Hsla,
    cross: Hsla,
    stub: Hsla,
    radius: f32,
}

struct Scene {
    plot: Plot,
    /// The columns that are over and moved nothing: a stub says "nothing", where a gap would
    /// look like a day that was not drawn.
    quiet: Vec<bool>,
    /// Where the line stands, as a share of the height from the top.
    at: f32,
    /// One direction alone: a rule in the middle of its height.
    alone: bool,
    grow: Option<f32>,
    /// The column under the pointer and how lit it is, 0..1.
    hover: Option<(usize, f32)>,
    look: Look,
}

fn paint(s: &Scene, bounds: Bounds<Pixels>, window: &mut Window) {
    let snap = Snap::new(window);
    let look = &s.look;
    let (left, w) = (bounds.origin.x.as_f32(), bounds.size.width.as_f32());
    let (top, h) = (bounds.origin.y.as_f32(), bounds.size.height.as_f32());
    let bottom = top + h;
    let mut rule = |y: f32| {
        snap.rect(window, [left, y, left + w, y + snap.one()], [0.; 4], look.line);
    };
    rule(top);
    rule(bottom - snap.one());
    if s.alone && s.plot.any() {
        rule(snap.edge(top + h / 2.));
    }
    let g = &s.plot;
    // One direction's line is the bottom rule itself.
    let mid = snap.edge(top + h * s.at).min(bottom - snap.one());
    let total = g.up + g.down;
    let scale = if total > 0. {
        f64::from(h - 2.) / total
    } else {
        0.
    };
    let slot = w / g.n();
    let bar = bar_width(slot, g.n());
    let x_of = |i: usize| left + (i as f32 + 0.5) * slot;
    let lit = s.hover.map_or(0., |(_, v)| v);
    if let Some((i, v)) = s.hover {
        let x = snap.edge(x_of(i));
        snap.rect(
            window,
            [x - slot / 2. + 1., top, x + slot / 2. - 1., bottom],
            [3.; 4],
            look.band.opacity(0.6 * v),
        );
        snap.rect(window, [x, top, x + snap.one(), bottom], [0.; 4], look.cross.opacity(v));
    }
    let count = g.cols.len();
    for (i, col) in g.cols.iter().enumerate() {
        let cx = x_of(i);
        let (x0, x1) = (snap.edge(cx - bar / 2.), snap.edge(cx + bar / 2.));
        let e = f64::from(s.grow.map_or(1., |t| grown(t, i, count)));
        let dim = s.hover.is_some_and(|(at, _)| at != i);
        let fade = if dim { 1. - 0.55 * lit } else { 1. };
        let tone = |c: Hsla| c.opacity(fade);
        if s.quiet.get(i) == Some(&true) {
            snap.rect(window, [x0, mid - 2., x1, mid], [1., 1., 0., 0.], tone(look.stub));
        }
        // Sent: from the line upwards, the last part rounded at the top.
        let top_part = col.up.iter().rposition(|v| *v > 0.);
        let mut y = mid - snap.one();
        for (k, v) in col.up.iter().enumerate() {
            if *v <= 0. {
                continue;
            }
            let tall = ((*v * scale * e) as f32).min(y - top).max(0.);
            let r = if Some(k) == top_part { look.radius } else { 0. };
            snap.rect(window, [x0, y - tall, x1, y], [r, r, 0., 0.], tone(look.colors[k]));
            y -= tall;
        }
        // Received: from the line downwards, Intake's first.
        let order = [1, 0, 2];
        let last_part = order.iter().rposition(|&k| col.down[k] > 0.);
        let mut y = mid + snap.one();
        for (j, &k) in order.iter().enumerate() {
            let v = col.down[k];
            if v <= 0. {
                continue;
            }
            let tall = ((v * scale * e) as f32).min(bottom - y).max(0.);
            let r = if Some(j) == last_part { look.radius } else { 0. };
            snap.rect(window, [x0, y, x1, y + tall], [0., 0., r, r], tone(look.down_colors[k]));
            y += tall;
        }
    }
    snap.rect(window, [left, mid, left + w, mid + snap.one()], [0.; 4], look.line);
}

/// "21:00–22:00".
pub fn hour_name(hour: usize) -> String {
    format!("{hour:02}:00–{:02}:00", (hour + 1) % 24)
}

/// The name of a column: "21:00–22:00", "Mon, 7 Dec" or "Nov 2026".
pub fn bucket_name(b: &Bucket, unit: Unit) -> String {
    match (unit, b.hour) {
        (Unit::Hour, Some(h)) => hour_name(h as usize),
        (Unit::Month, _) => format::month_year(month_name(b.start), b.start),
        _ => format::day(b.start),
    }
}

/// The label under column `i`: hours, days by date, months by name (with the year in January
/// and on the first column).
fn tick(b: &Bucket, i: usize, unit: Unit, n: usize) -> String {
    match unit {
        Unit::Hour => format!("{i:02}:00"),
        // translators: A month with the last two digits of its year, under a chart: "Nov ’26".
        Unit::Month if i == 0 || b.start.month() == 1 => Lf!(
            "{month} ’{year:02}",
            "{month} ’{year:02}",
            month = month_name(b.start),
            year = b.start.year() % 100,
        ),
        Unit::Month => month_name(b.start).to_owned(),
        Unit::Day if n <= 7 => format::day(b.start),
        Unit::Day => format::day_month(b.start),
    }
}

pub struct ChartArgs<'a> {
    pub buckets: &'a [Bucket],
    pub unit: Unit,
    pub flow: Flow,
    /// The whole period, for the legend and the share of a column in it.
    pub sum: &'a Sum,
    /// How many hours of today have passed: the ones after it are to come.
    pub clock: f64,
    pub hover: Option<usize>,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    pub modal: bool,
    /// Today is the history's first day: the plot says that its columns come one a day.
    pub first_day: bool,
    /// What the plot says when its period has nothing to show.
    pub quiet: Div,
    /// The days before this one kept no split, as the legend says.
    pub unsplit_until: Option<String>,
    /// The first day of the history.
    pub since: chrono::NaiveDate,
}

pub fn chart(
    a: ChartArgs,
    state: &mut ChartMotion,
    skin: &Skin,
    window: &mut Window,
    cx: &mut Context<StatsView>,
) -> Div {
    let p = &skin.p;
    let n = a.buckets.len();
    // The hours are kept for the two networks together.
    let split = skin.split && a.unit != Unit::Hour;
    let plot = Plot::new(
        a.buckets
            .iter()
            .map(|b| Column::of(b, split, a.flow))
            .collect(),
    );
    let hover = a.hover.filter(|&i| i < n && !a.modal);
    let any = plot.any();
    let grow = state.growth(any, cx.reduce_motion());
    if grow.is_some() {
        window.request_animation_frame();
    }

    // The highlight fades in and out; between columns it follows the pointer at once.
    let lit = motion::fade(
        window,
        cx,
        "stats-chart-lit",
        hover.is_some(),
        motion::HOVER,
    );
    if let Some(i) = hover {
        state.hover = Some(i);
        state.tip = Some(a.buckets[i]);
    }
    let tip = motion::presence(
        window,
        cx,
        "stats-chart-tip",
        hover.is_some(),
        motion::POP_IN,
        motion::POP_OUT,
    );
    let gutter_w = gutter_w();
    let canvas_w = a.bounds.get().size.width.as_f32().max(1.);
    let slot = canvas_w / plot.n();
    let (up, down) = (plot.up, plot.down);
    let alone = a.flow != Flow::All;
    // The line between the two; one direction has it at the bottom, empty or not.
    let at = if alone { 1. } else { split_at(up, down) };

    let down_colors = [skin.air, skin.intake, skin.unsplit].map(|c| skin.down(c));
    let colors = if a.flow == Flow::Down {
        [skin.down(skin.air), skin.ink(Flow::Down), skin.unsplit]
    } else {
        [skin.air, skin.intake, skin.unsplit]
    };
    let quiet = a.buckets.iter().map(|b| {
        let ahead = b.hour.is_some_and(|h| f64::from(h) >= a.clock);
        a.flow.of(b.sum.up, b.sum.down) == 0 && !ahead && b.end >= a.since
    });
    let scene = Scene {
        quiet: quiet.collect(),
        hover: state.hover.filter(|i| lit > 0. && *i < n).map(|i| (i, lit)),
        at,
        alone,
        grow,
        plot,
        look: Look {
            colors,
            down_colors,
            band: if skin.classic { p.line } else { p.raise },
            line: p.line,
            cross: p.text_3,
            stub: p.text_3.opacity(p.text_3.a * 0.45),
            radius: if skin.classic { 2. } else { 3. },
        },
    };
    let cell = a.bounds.clone();
    let weak = cx.entity().downgrade();
    let modal = a.modal;
    let graph = canvas(
        move |bounds, _, _| cell.set(bounds),
        move |bounds, (), window, _| {
            paint(&scene, bounds, window);
            // Only the part the scrolled page shows: not what slid under the title bar.
            let visible = bounds.intersect(&window.content_mask().bounds);
            let weak = weak.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let inside = visible.contains(&e.position) && !modal && n > 0;
                let i = inside.then(|| {
                    let x = (e.position.x - bounds.origin.x).as_f32();
                    ((x / bounds.size.width.as_f32() * n as f32).floor() as usize).min(n - 1)
                });
                let _ = weak.update(cx, |this, cx| this.set_hover(i, cx));
            });
        },
    )
    .flex_1()
    .h_full();

    // The scale: the busiest column's sent at the top, its received at the bottom, with their
    // arrows; one direction alone has its middle instead.
    let label = |text: String| {
        div()
            .absolute()
            .left_0()
            .w(px(gutter_w - 8.))
            .text_right()
            .text(10.5, 13.)
            .text_color(p.text_3)
            .whitespace_nowrap()
            .child(text)
    };
    let half = theme::fs(13.).as_f32() / 2.;
    let gutter = div()
        .relative()
        .w(px(gutter_w))
        .h_full()
        .flex_shrink_0()
        .when(any, |d| {
            let size = |v: f64| format::bytes(v as u64);
            let d = d.child(label("0".into()).top(px(CHART_H * at - half)));
            if alone {
                return d
                    .child(label(size(up)).top(px(-half)))
                    .child(label(size(up / 2.)).top(px(CHART_H / 2. - half)));
            }
            d.when(up > 0. && at * CHART_H > 26., |d| {
                d.child(label(format!("↑ {}", size(up))).top(px(-half)))
            })
            .when(down > 0. && (1. - at) * CHART_H > 26., |d| {
                d.child(label(format!("↓ {}", size(down))).bottom(px(-half)))
            })
        });

    // The dates under the columns, as many as fit.
    let width = if canvas_w > 1. { canvas_w } else { 900. };
    let room = theme::fs(match a.unit {
        Unit::Hour => 46.,
        Unit::Month => 52.,
        Unit::Day if n <= 7 => 96. * format::day_wide(),
        Unit::Day => 64. * format::day_wide(),
    })
    .as_f32();
    let mut every = ((n as f32 * room / width).ceil() as usize).max(1);
    if a.unit == Unit::Hour {
        // Even steps of the clock.
        every = [1, 2, 3, 4, 6, 12]
            .into_iter()
            .find(|e| *e >= every)
            .unwrap_or(12);
    }
    let ticks = div()
        .flex()
        .h(px(16.))
        .ml(px(gutter_w))
        .children(a.buckets.iter().enumerate().map(|(i, b)| {
            // Days and months count from the last column, so today always has its label.
            let shown = if a.unit == Unit::Hour {
                i.is_multiple_of(every)
            } else {
                (n - 1 - i).is_multiple_of(every)
            };
            // The last one ends with the chart where its column is narrower than its words.
            let last = i + 1 == n && slot < em(10.5, 4.5).as_f32();
            div().relative().flex_1().h_full().when(shown, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(-40.))
                        .right(px(if last { 0. } else { -40. }))
                        .map(|d| if last { d.text_right() } else { d.text_center() })
                        .text_size(theme::fs(10.5))
                        .whitespace_nowrap()
                        .text_color(if hover == Some(i) { p.text } else { p.text_3 })
                        .child(tick(b, i, a.unit, n)),
                )
            })
        }));

    // The card comes in quickly beside the crosshair and leaves where it was; from column to
    // column it moves with the pointer, without a fade. It stands clear of the column it
    // describes: past half the column and a gap.
    let clear = bar_width(slot, n as f32) / 2. + 10.;
    let bubble = tip.zip(state.tip.zip(state.hover)).map(|(v, (b, i))| {
        let x = gutter_w + (i as f32 + 0.5) * slot;
        let card_w = em(11.5, BUBBLE_W).as_f32();
        let right = x + clear + card_w < gutter_w + canvas_w;
        let left = if right {
            x + clear
        } else {
            x - clear - card_w
        };
        let nudge = motion::DROP * (1. - v) * if right { -1. } else { 1. };
        let ahead = b.hour.is_some_and(|h| f64::from(h) > a.clock);
        tooltip(&b, &a, split, ahead, skin)
            .left(px(left + nudge))
            .top(px(4.))
            .opacity(v)
    });
    if tip.is_none() {
        state.tip = None;
    }
    if lit <= 0. {
        state.hover = None;
    }

    let what = match a.flow {
        Flow::All => L("Traffic", "Трафик"),
        Flow::Up => L("Sent", "Отдано"),
        Flow::Down => L("Received", "Скачано"),
    };
    let caption = match a.unit {
        Unit::Hour => L("by hour", "по часам"),
        Unit::Day => L("by day", "по дням"),
        Unit::Month => L("by month", "по месяцам"),
    };

    // The first day: the plot is the empty frame of the days to come, so it says so where the
    // columns will stand.
    let first_note = (a.first_day && any && a.unit == Unit::Day && n > 1).then(|| {
        div()
            .absolute()
            .top_0()
            .left(px(gutter_w))
            .right(px(slot.max(36.) + 8.))
            .h(px(CHART_H * at))
            .flex()
            .child(skin.empty(L(
                "The history starts today: every day from now on adds a column here, and the figures above compare it with the days before.",
                "История начинается сегодня: каждый следующий день встанет здесь столбиком, а цифры наверху начнут сравнивать его с прошлыми.",
            )))
    });

    skin.panel()
        .flex_shrink_0()
        .gap(px(10.))
        .child(skin.head(
            &format!("{what} {caption}"),
            None,
            Some(legend(&a, split, skin)),
        ))
        .child(
            div()
                .relative()
                .mt(px(4.))
                .col()
                .gap(px(10.))
                .child(
                    div()
                        .relative()
                        .h(px(CHART_H))
                        .flex()
                        .child(gutter)
                        .child(graph)
                        .children(first_note)
                        .when(!any, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left(px(gutter_w))
                                    .right_0()
                                    .h(px(CHART_H * at))
                                    .flex()
                                    .child(a.quiet),
                            )
                        }),
                )
                .child(ticks)
                // Over the days' names too: with big text the card reaches them.
                .children(bubble),
        )
}

/// What the colours mean. The two networks come with what each sent (or received) over the
/// period, and Air with its share: the stacked columns say the same by the day.
fn legend(a: &ChartArgs, split: bool, skin: &Skin) -> Div {
    let row = div().flex().flex_wrap().items_center().gap_x(px(14.));
    let received = || skin.key(skin.down(skin.intake), L("Received", "Скачано"));
    if !split {
        // One direction alone is the one colour there is: the title names it.
        return row.when(a.flow == Flow::All, |d| {
            d.child(skin.key(skin.air, L("Sent", "Отдано")))
                .child(received())
        });
    }
    let intake = a.sum.intake();
    let of = |up: u64, down: u64| if a.flow == Flow::Down { down } else { up };
    let (air, regular, unsplit) = (
        of(a.sum.air.up, a.sum.air.down),
        of(intake.up, intake.down),
        of(a.sum.unsplit.up, a.sum.unsplit.down),
    );
    // Everything came through the regular network, as downloads do: nothing to tell apart.
    if a.flow == Flow::Down && air == 0 {
        return row;
    }
    let total = air + regular + unsplit;
    let share = if total > 0 {
        format!(
            "{}, {}",
            format::bytes(air),
            format::percent(air as f64 / total as f64)
        )
    } else {
        String::new()
    };
    let size = |v: u64| if v > 0 { format::bytes(v) } else { String::new() };
    row.child(skin.key_with(
        if a.flow == Flow::Down { skin.down(skin.air) } else { skin.air },
        L("Air · VPN seeding", "Эфир · раздача через VPN"),
        share,
    ))
    .child(skin.key_with(
        if a.flow == Flow::Down { skin.ink(Flow::Down) } else { skin.intake },
        L("Regular network", "Обычная сеть"),
        size(regular),
    ))
    .when(unsplit > 0, |d| {
        let key = skin.key_with(skin.unsplit, L("No split", "Без разбивки"), size(unsplit));
        d.child(match &a.unsplit_until {
            Some(text) => div()
                .child(
                    key.id("stats-unsplit")
                        .tooltip(crate::views::dialogs::tip(text.clone())),
                ),
            None => key,
        })
    })
    .when(a.flow == Flow::All, |d| d.child(received()))
}

/// The card of a column: its name and what moved in it, by network where they are told apart.
/// Everything adds the ratio, the peak and the peers; one direction its share of the period.
fn tooltip(b: &Bucket, a: &ChartArgs, split: bool, ahead: bool, skin: &Skin) -> Div {
    let p = &skin.p;
    let s = &b.sum;
    let intake = s.intake();
    let card = bubble(skin).w(em(11.5, BUBBLE_W)).child(
        div()
            .mb(px(2.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text)
            .child(bucket_name(b, a.unit)),
    );
    if ahead {
        return card.child(L("Still to come", "Ещё впереди"));
    }
    let moved = a.flow.of(s.up, s.down);
    if moved == 0 {
        return card.child(match a.flow {
            Flow::All => L("Nothing moved", "Ничего не передано"),
            Flow::Up => L("Nothing sent", "Ничего не отдано"),
            Flow::Down => L("Nothing received", "Ничего не скачано"),
        });
    }
    let line = |color: Hsla, label: &str, v: u64| {
        bubble_line(Some(color), label, format::bytes(v), skin)
    };
    let rule = || div().my(px(2.)).h(px(1.)).bg(p.line);
    let sent = |d: Div| {
        if !split {
            return d.child(line(skin.air, L("Sent", "Отдано"), s.up));
        }
        d.child(line(skin.air, L("Air sent", "Эфир отдал"), s.air.up))
            .child(line(
                skin.intake,
                L("Regular network sent", "Обычная сеть отдала"),
                intake.up,
            ))
            .when(s.unsplit.up > 0, |d| {
                d.child(line(
                    skin.unsplit,
                    L("Sent, no split", "Отдано без разбивки"),
                    s.unsplit.up,
                ))
            })
    };
    if a.flow != Flow::All {
        let total = a.flow.of(a.sum.up, a.sum.down).max(moved);
        let card = if a.flow == Flow::Up {
            sent(card)
        } else {
            card.child(line(skin.ink(Flow::Down), L("Received", "Скачано"), s.down))
        };
        return card.child(rule()).child(bubble_line(
            None,
            match a.unit {
                Unit::Hour => L("Of the whole day", "От всего дня"),
                _ => L("Of the whole period", "От всего периода"),
            },
            format::percent(moved as f64 / total as f64),
            skin,
        ));
    }
    let mut card = sent(card)
        .child(line(
            skin.down(skin.intake),
            L("Received", "Скачано"),
            s.down,
        ))
        .child(rule())
        .child(bubble_line(
            None,
            L("Ratio", "Рейтинг"),
            s.ratio().map_or_else(|| "∞".into(), format::ratio),
            skin,
        ));
    let monthly = a.unit == Unit::Month;
    if let Some(peak) = s.peak {
        let when = if monthly {
            format::day_month(format::local(peak.at_unix).date_naive())
        } else {
            format::clock(peak.at_unix, false)
        };
        card = card.child(bubble_line(
            None,
            &Lf!("Peak · {when}", "Пик · {when}", when = skin.of_net(peak.kind, when)),
            format::speed(peak.bytes_per_sec),
            skin,
        ));
    }
    if s.peers > 0 {
        card = card.child(bubble_line(
            None,
            L("Peers at once", "Пиров сразу"),
            s.peers.to_string(),
            skin,
        ));
    }
    if monthly && b.start != b.end {
        card = card.child(
            div()
                .mt(px(2.))
                .text_size(theme::fs(10.5))
                .text_color(p.text_3)
                .child(Lf!(
                    "{n} days with uploads of {of}",
                    "{n} дн. с раздачей из {of}",
                    n = s.active,
                    of = (b.end - b.start).num_days() + 1,
                )),
        );
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    use bolttorrent_core::UpDown;

    #[test]
    fn columns_grow_one_after_another_and_all_finish() {
        assert_eq!(grown(0., 0, 10), 0.);
        assert!(grown(0.3, 0, 10) > grown(0.3, 9, 10));
        for i in 0..10 {
            assert_eq!(grown(1., i, 10), 1.);
        }
    }

    #[test]
    fn the_line_splits_the_height_on_one_scale() {
        assert_eq!(split_at(300., 100.), 0.75);
        assert_eq!(split_at(0., 0.), 1.);
        assert_eq!(split_at(5., 0.), 1.);
    }

    /// One direction alone stands on the bottom with the whole height to itself, and nothing
    /// of the other is in the plot.
    #[test]
    fn one_direction_stands_on_the_bottom() {
        let day = crate::format::parse_ymd("2026-12-18").unwrap();
        let b = Bucket {
            start: day,
            end: day,
            hour: None,
            sum: Sum {
                up: 100,
                down: 40,
                air: UpDown { up: 60, down: 0 },
                ..Sum::default()
            },
        };
        let plot = |split, flow| Plot::new(vec![Column::of(&b, split, flow)]);
        let all = plot(true, Flow::All);
        assert_eq!((all.up, all.down), (100., 40.));
        for split in [true, false] {
            let up = plot(split, Flow::Up);
            assert_eq!((up.up, up.down), (100., 0.));
            let down = plot(split, Flow::Down);
            assert_eq!((down.up, down.down), (40., 0.));
            assert_eq!(split_at(down.up, down.down), 1.);
        }
        assert_eq!(Column::of(&b, true, Flow::Up).up, [60., 40., 0.]);
    }

    /// The columns grow once, when there is first something to show; another period, another
    /// direction and new data are simply there.
    #[test]
    fn the_columns_grow_once() {
        let mut m = ChartMotion::default();
        assert_eq!(m.growth(false, false), None, "nothing to grow yet");
        assert!(m.growth(true, false).is_some());
        m.grow = Instant::now().checked_sub(std::time::Duration::from_secs(60));
        assert_eq!(m.growth(true, false), None);
        assert_eq!(m.growth(false, false), None);
        assert_eq!(m.growth(true, false), None, "never again");
        assert_eq!(ChartMotion::default().growth(true, true), None, "reduced motion");
    }

    #[test]
    fn bars_narrow_smoothly_with_long_spans() {
        assert_eq!(bar_width(20., 30.), 20. * 0.62);
        assert!((bar_width(20., 60.) - 20. * 0.72).abs() < 1e-4);
        assert!(bar_width(20., 45.) > bar_width(20., 30.));
        assert_eq!(bar_width(200., 3.), 42.);
    }
}
