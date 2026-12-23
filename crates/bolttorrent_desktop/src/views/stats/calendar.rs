//! The calendar of the Statistics screen: how much moved on each day. A history of a few months
//! is drawn as those months, a box a day with its number (and, while there is one month, its
//! amount); a longer one as the year grid, a square a day, a week a column.

use std::{cell::Cell, rc::Rc};

use chrono::{Datelike as _, Days, Months, NaiveDate};
use gpui_kit::{
    Bounds, Context, DispatchPhase, Div, FontWeight, Hsla, InteractiveElement as _,
    MouseMoveEvent, ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _,
    Styled as _, canvas, div, prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    format,
    i18n::{L, Lf},
    prefs::Flow,
    theme,
    views::{
        dialogs::tip,
        tablo::meters::{self, Snap},
    },
};

use super::{
    StatsView,
    data::{History, Span, month_name, month_start, months_between, week_start},
    ui::{Skin, bubble},
};

const WEEKS: usize = 53;
const WEEK: usize = 7;
/// The most months drawn as months: more of them are a year in the making.
const MONTHS: i64 = 4;

/// The last 365 days on a grid of whole weeks, Monday on top.
struct Year {
    today: NaiveDate,
    first: NaiveDate,
    monday: NaiveDate,
}

impl Year {
    fn new(today: NaiveDate) -> Self {
        Self {
            today,
            first: today - Days::new(364),
            monday: week_start(today) - Days::new((WEEKS as u64 - 1) * WEEK as u64),
        }
    }

    /// The day of a square; None off the year's ends.
    fn date(&self, i: usize) -> Option<NaiveDate> {
        let date = self.monday + Days::new(i as u64);
        (self.first..=self.today).contains(&date).then_some(date)
    }
}

/// How dark a day is: four steps by its place among the days that moved anything (the 25th,
/// 50th and 80th percentile), so one record day does not bleach the rest.
fn steps(mut values: Vec<u64>) -> [u64; 3] {
    values.retain(|v| *v > 0);
    values.sort_unstable();
    let q = |p: f64| match values.len() {
        0 => 0,
        n => values[((n - 1) as f64 * p).round() as usize],
    };
    [q(0.25), q(0.5), q(0.8)]
}

pub const SHADES: [f32; 4] = [0.22, 0.38, 0.58, 0.86];

fn strength(v: u64, steps: [u64; 3]) -> f32 {
    SHADES[steps.iter().filter(|s| v >= **s).count()]
}

/// "Mon, 7 Dec" and what moved on it, as `flow` tells.
fn told(h: &History, date: NaiveDate, flow: Flow) -> (String, String) {
    let day = h.day(date);
    let (up, down) = day.map_or((0, 0), |d| (d.up, d.down));
    let text = if day.is_none() {
        L("No history yet", "Истории ещё нет").to_owned()
    } else if flow.of(up, down) == 0 {
        L("A quiet day", "Тихий день").to_owned()
    } else {
        match flow {
            Flow::All => format!("↑ {}   ↓ {}", format::bytes(up), format::bytes(down)),
            Flow::Up => Lf!("{size} sent", "{size} отдано", size = format::bytes(up)),
            Flow::Down => Lf!("{size} received", "{size} скачано", size = format::bytes(down)),
        }
    };
    (format::day(date), text)
}

pub struct CalendarArgs<'a> {
    pub history: &'a History<'a>,
    pub flow: Flow,
    /// The square of the year grid under the pointer.
    pub hover: Option<usize>,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    pub modal: bool,
}

pub fn calendar(a: CalendarArgs, skin: &Skin, cx: &mut Context<StatsView>) -> Div {
    let today = a.history.today;
    let first = a.history.first().unwrap_or(today);
    let months = months_between(first, today) + 1;
    let (title, body) = if months <= MONTHS {
        (
            L("Every day", "Каждый день"),
            months_body(&a, month_start(first), months as usize, skin),
        )
    } else {
        (
            L("Every day of the year", "Каждый день за год"),
            year_body(&a, skin, cx),
        )
    };
    let caption = match a.flow {
        Flow::All => L("sent + received", "отдано + скачано"),
        Flow::Up => L("sent", "отдано"),
        Flow::Down => L("received", "скачано"),
    };
    skin.panel()
        // As wide as its neighbour leaves it: the wider the year, the bigger its squares.
        .flex_grow(4.)
        .flex_shrink(1.)
        .flex_basis(px(560.))
        .min_w(px(440.))
        .min_h(px(210.))
        .child(skin.head(title, Some(caption.into()), None))
        .child(body)
}

/// The months of a young history side by side, in the weeks of the calendar.
fn months_body(a: &CalendarArgs, first: NaiveDate, n: usize, skin: &Skin) -> Div {
    let p = &skin.p;
    let h = a.history;
    let value = |date: NaiveDate| h.day(date).map(|d| a.flow.of(d.up, d.down));
    let steps = steps(
        h.days
            .iter()
            .map(|(_, d)| a.flow.of(d.up, d.down))
            .collect(),
    );
    let ink = skin.ink(a.flow);
    let starts: Vec<NaiveDate> = (0..n).map(|i| first + Months::new(i as u32)).collect();
    // As many weeks as the longest month takes, so the months' rows stand in line.
    let lead = |m: NaiveDate| m.weekday().num_days_from_monday() as u64;
    let last = |m: NaiveDate| m + Months::new(1) - Days::new(1);
    let rows = starts
        .iter()
        .map(|m| (lead(*m) + u64::from(last(*m).day())).div_ceil(WEEK as u64))
        .max()
        .unwrap_or(5);
    let pad = if n == 1 { 6. } else { 0. };
    let cell = |m: NaiveDate, i: u64| {
        let base = div()
            .rest()
            .h_full()
            .rounded(theme::r(if skin.classic { 3. } else { 5. }));
        let date = (m + Days::new(i)) - Days::new(lead(m));
        if date.month() != m.month() {
            return base.id(SharedString::from(format!("stats-day-{m}-{i}"))).px(px(pad));
        }
        let v = value(date);
        let fill = match v {
            Some(v) if v > 0 => ink.opacity(ink.a * strength(v, steps)),
            Some(_) => skin.off(),
            // Before the history, and the days to come.
            None => gpui_kit::transparent_black(),
        };
        // The number turns to the ground's colour where the box is more ink than ground.
        let strong = v.is_some_and(|v| v > 0 && ink.a * strength(v, steps) > 0.6);
        let on = |c: Hsla| if strong { p.bg_2 } else { c };
        let (name, text) = told(h, date, a.flow);
        base.id(SharedString::from(format!("stats-day-{date}")))
            .flex()
            .items_center()
            .px(px(pad))
            .gap(px(4.))
            .when(n > 1, |d| d.justify_center())
            .bg(fill)
            .text(10.5, 13.)
            .whitespace_nowrap()
            .overflow_hidden()
            .text_color(match v {
                Some(v) if v > 0 => on(p.text.opacity(0.75)),
                Some(_) => p.text_3,
                None => p.faint,
            })
            .when(date == h.today, |d| {
                d.font_weight(FontWeight::BOLD).text_color(on(p.text))
            })
            .child(date.day().to_string())
            .when_some(v.filter(|v| n == 1 && *v > 0), |d, v| {
                d.child(div().flex_1()).child(
                    skin.tnum()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(on(p.text))
                        .child(format::bytes(v)),
                )
            })
            .when(v.is_some(), |d| d.tooltip(tip(format!("{name}{colon}{text}", colon = crate::i18n::colon()))))
    };
    div()
        .flex_1()
        .flex()
        .gap(px(24.))
        .children(starts.iter().map(|&m| {
            div()
                .rest()
                .col()
                .gap(px(3.))
                .child(
                    div()
                        .flex()
                        .text(10.5, 15.)
                        .text_color(p.text_3)
                        .when(n > 1, |d| d.child(month_name(m)))
                        // One month has the room to name its weekdays.
                        .when(n == 1, |d| {
                            d.gap(px(3.)).children((0..WEEK).map(|wd| {
                                div()
                                    .flex_1()
                                    .px(px(pad))
                                    .child(format::weekday_short((wd + 1) % WEEK))
                            }))
                        }),
                )
                .children((0..rows).map(|row| {
                    div()
                        .flex_1()
                        .min_h(px(18.))
                        .flex()
                        .gap(px(3.))
                        .children((0..WEEK as u64).map(|wd| cell(m, row * WEEK as u64 + wd)))
                }))
        }))
}

/// The foot of a map: what it says on the whole, and what its shades mean.
pub fn shades(said: String, ink: Hsla, skin: &Skin) -> Div {
    let p = &skin.p;
    let shade = |c: Hsla| div().size(px(10.)).rounded(px(3.)).bg(c);
    div()
        .row(4.)
        .text_size(theme::fs(11.))
        .text_color(p.text_3)
        .whitespace_nowrap()
        .child(
            div()
                .rest()
                .overflow_hidden()
                .text_ellipsis()
                .text_color(p.text_2)
                .child(said),
        )
        .child(div().mr(px(3.)).child(L("less", "меньше")))
        .child(shade(skin.off()))
        .children(SHADES.map(|s| shade(ink.opacity(ink.a * s))))
        .child(div().ml(px(3.)).child(L("more", "больше")))
}

/// On how many of the days known it ran: "seeding on 12 days of 30".
pub fn ran_on(flow: Flow, days: String, known: u64) -> String {
    match flow {
        Flow::Down => Lf!("downloading on {days} of {known}", "загрузки шли {days} из {known}"),
        Flow::Up => Lf!("seeding on {days} of {known}", "раздача шла {days} из {known}"),
        Flow::All => Lf!("busy on {days} of {known}", "обмен шёл {days} из {known}"),
    }
}

/// The year grid with its months under it and the day under the pointer in a card.
fn year_body(a: &CalendarArgs, skin: &Skin, cx: &mut Context<StatsView>) -> Div {
    let p = &skin.p;
    let year = Year::new(a.history.today);
    // None: no history that day (or no day: off the year's ends).
    let days: Vec<Option<u64>> = (0..WEEKS * WEEK)
        .map(|i| {
            let day = a.history.day(year.date(i)?)?;
            Some(a.flow.of(day.up, day.down))
        })
        .collect();
    let steps = steps(days.iter().flatten().copied().collect());
    let within: Vec<bool> = (0..WEEKS * WEEK).map(|i| year.date(i).is_some()).collect();
    let hover = a
        .hover
        .filter(|i| !a.modal && within.get(*i) == Some(&true));
    let (ink, lit, off) = (skin.ink(a.flow), p.text, skin.off());
    let cell = a.bounds.clone();
    let weak = cx.entity().downgrade();
    let modal = a.modal;
    let inside_year = within.clone();
    let grid = canvas(
        move |bounds, _, _| cell.set(bounds),
        move |bounds: Bounds<Pixels>, (), window, _| {
            // A rounded square a day, on whole device pixels.
            let snap = Snap::new(window);
            let (left, w) = (bounds.origin.x.as_f32(), bounds.size.width.as_f32());
            let (top, h) = (bounds.origin.y.as_f32(), bounds.size.height.as_f32());
            let q = h / WEEK as f32;
            for (i, v) in days.iter().enumerate() {
                if !within[i] {
                    continue;
                }
                let color = match v {
                    Some(v) if *v > 0 => ink.opacity(ink.a * strength(*v, steps)),
                    Some(_) => off,
                    None => off.opacity(off.a * 0.5),
                };
                let gap = 4.;
                let (x0, x1) = meters::span(snap, left, w, i / WEEK, WEEKS, gap);
                let (y0, y1) = meters::span(snap, top, h, i % WEEK, WEEK, gap);
                // The day pointed at is full ink.
                let color = if hover == Some(i) { lit } else { color };
                snap.rect(window, [x0, y0, x1, y1], [3.; 4], color);
            }
            let visible = bounds.intersect(&window.content_mask().bounds);
            let (weak, inside_year) = (weak.clone(), inside_year.clone());
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let at = (visible.contains(&e.position) && !modal)
                    .then(|| {
                        let x = (e.position.x - bounds.origin.x).as_f32() / w * WEEKS as f32;
                        let y = (e.position.y.as_f32() - top) / q;
                        let i = x.floor() as usize * WEEK + y.floor() as usize;
                        ((0. ..WEEK as f32).contains(&y) && inside_year.get(i) == Some(&true))
                            .then_some(i)
                    })
                    .flatten();
                let _ = weak.update(cx, |this, cx| this.set_day_hover(at, cx));
            });
        },
    )
    .size_full();
    let card = hover.and_then(|i| {
        let (name, text) = told(a.history, year.date(i)?, a.flow);
        let b = a.bounds.get();
        let (w, h) = (b.size.width.as_f32(), b.size.height.as_f32());
        let x = (i / WEEK) as f32 * w / WEEKS as f32;
        let y = (i % WEEK) as f32 * h / WEEK as f32;
        Some(
            bubble(skin)
                .map(|d| {
                    if x < w / 2. {
                        d.left(px(x))
                    } else {
                        d.right(px(w - x - w / WEEKS as f32))
                    }
                })
                // Over the square: the rows under it stay in sight.
                .bottom(px(h - y + 6.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(name),
                )
                .child(text),
        )
    });
    // The months under the weeks they begin in, every other one.
    let months = (1..=12u32)
        .map(|i| month_start(year.first) + Months::new(i))
        .filter(|m| *m <= year.today)
        .enumerate()
        .filter(|(i, _)| i % 2 == 0)
        .map(|(_, m)| {
            let col = (week_start(m) - year.monday).num_days() as f32 / WEEK as f32;
            let label = if m.month() <= 2 {
                format::month_year(month_name(m), m)
            } else {
                month_name(m).to_owned()
            };
            div()
                .absolute()
                .top_0()
                .left(gpui_kit::relative(col / WEEKS as f32))
                .whitespace_nowrap()
                .child(label)
        });
    // Square by the width of the last frame; a wide page stops at what the panel has room for.
    let w = a.bounds.get().size.width.as_f32();
    let tall = if w > 1. {
        (w / WEEKS as f32 * WEEK as f32).min(126.)
    } else {
        96.
    };
    // How many of the year's days it ran, and what the shades mean.
    let (ran, known) = a.history.ran(
        Span {
            start: year.first,
            end: year.today,
        },
        a.flow,
    );
    let said = ran_on(a.flow, format::count(ran, ["day", "days"], ["день", "дня", "дней"]), known);
    let foot = shades(said, ink, skin).mt_auto();
    div()
        .flex_1()
        .col()
        .gap(px(5.))
        .child(
            div()
                .relative()
                .mt(px(6.))
                .h(px(tall))
                .child(grid)
                .children(card),
        )
        .child(
            div()
                .relative()
                .h(theme::fs(14.))
                .text(10.5, 14.)
                .text_color(p.text_3)
                .children(months),
        )
        .child(foot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::parse_ymd;

    fn date(s: &str) -> NaiveDate {
        parse_ymd(s).unwrap()
    }

    #[test]
    fn year_is_a_monday_aligned_53_week_grid() {
        let year = Year::new(date("2026-12-09"));
        assert_eq!(year.date(0), None, "before the year began");
        assert_eq!(year.date(1), None);
        assert_eq!(year.date(2), Some(date("2025-12-10")));
        assert_eq!(year.date(51 * 7 + 6), Some(date("2026-12-06")));
        assert_eq!(year.date(52 * 7), Some(date("2026-12-07")));
        assert_eq!(year.date(52 * 7 + 2), Some(date("2026-12-09")));
        assert_eq!(year.date(52 * 7 + 3), None, "tomorrow");
    }

    #[test]
    fn one_record_day_leaves_the_others_their_shades() {
        let mut days: Vec<u64> = (1..=20).collect();
        days.extend([0, 0, 10_000]);
        let s = steps(days);
        let shades: Vec<f32> = [1, 8, 15, 20, 10_000].map(|v| strength(v, s)).into();
        assert_eq!(shades, [0, 1, 2, 3, 3].map(|i| SHADES[i]));
        assert_eq!(steps(vec![0, 0]), [0; 3]);
        assert_eq!(strength(5, steps(vec![5])), SHADES[3], "a lone day is the best so far");
    }
}
