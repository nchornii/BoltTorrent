//! The panels under the chart: the records, the line of the ratio over time or of how one
//! direction's total grew, and the hours of the week. Those that are pictures take the height
//! their neighbours' rows need, so none has a hole.

use std::{cell::Cell, rc::Rc};

use chrono::{Datelike as _, Days, NaiveDate};
use gpui_kit::{
    Bounds, Context, DispatchPhase, Div, FontWeight, Hsla, MouseMoveEvent, ParentElement as _,
    PathBuilder, Pixels, Styled as _, Window, canvas, div, point, prelude::FluentBuilder as _, px,
    relative,
};

use crate::theme::Words as _;
use crate::{
    format,
    i18n::{L, Lf},
    motion,
    prefs::Flow,
    theme,
    views::tablo::meters::{self, Snap},
};

use super::{
    StatsView,
    calendar::{SHADES, shades},
    chart::hour_name,
    data::{self, Pace, Period, RatioLine, Records, Span, WeekHours},
    ui::{Skin, bubble, em, stat_row},
};

/// "Mon, 7 Dec, 21:00–22:00".
pub fn hour_text(h: &data::BestHour) -> String {
    format!("{}{comma}{}", format::day(h.date), hour_name(h.hour), comma = crate::i18n::comma())
}

// ---- records ---------------------------------------------------------------------------------

/// The records' rows: label, value, when. What the figures above already tell (`told`) is left
/// to them.
fn record_rows(
    r: &Records,
    told: Told,
    flow: Flow,
    skin: &Skin,
) -> Vec<(&'static str, String, String)> {
    let days = |n: u32| format::count(n.into(), ["day", "days"], ["день", "дня", "дней"]);
    let alone = flow != Flow::All;
    let mut rows = Vec::new();
    if let Some(b) = r.day.filter(|_| !told.day) {
        rows.push((
            L("Best day", "Лучший день"),
            format::bytes(b.value),
            format::day(b.date),
        ));
    }
    if let Some(b) = r.week {
        // This week's: up to today, not to its Sunday to come.
        let end = r.week_end.unwrap_or(b.date + Days::new(6));
        rows.push((
            L("Best week", "Лучшая неделя"),
            format::bytes(b.value),
            format::days(b.date, end),
        ));
    }
    if let Some(b) = r.month {
        rows.push((
            L("Best month", "Лучший месяц"),
            format::bytes(b.value),
            format::month_year(data::month_name(b.date), b.date),
        ));
    }
    if let Some(h) = r.hour.filter(|_| alone && !told.hour) {
        rows.push((
            L("Best hour", "Лучший час"),
            format::bytes(h.value),
            hour_text(&h),
        ));
    }
    if let Some(peak) = r.peak.filter(|_| !alone && !told.peak) {
        let at = format::local(peak.at_unix);
        rows.push((
            L("Peak speed", "Пиковая скорость"),
            format::speed(peak.bytes_per_sec),
            skin.of_net(
                peak.kind,
                format!(
                    "{} {}",
                    format::day_month(at.date_naive()),
                    format::clock(peak.at_unix, false)
                ),
            ),
        ));
    }
    // A streak that is the longest one is told once.
    if r.streak > 0 && r.streak < r.longest_streak {
        rows.push((
            match flow {
                Flow::Down => L("Download streak now", "Серия загрузок сейчас"),
                _ => L("Seeding streak now", "Серия раздач сейчас"),
            },
            days(r.streak),
            L("in a row", "подряд").to_owned(),
        ));
    }
    if r.longest_streak > 0 {
        // Its days, as the other rows have theirs; one rolled out of the daily history keeps
        // only its length.
        let note = match r.longest_from {
            _ if r.streak == r.longest_streak => {
                L("going on now", "идёт сейчас").to_owned()
            }
            Some(from) => format::days(
                from,
                from + Days::new(u64::from(r.longest_streak.saturating_sub(1))),
            ),
            None => L("earlier", "раньше").to_owned(),
        };
        rows.push((
            match flow {
                _ if r.streak < r.longest_streak && r.streak > 0 => {
                    L("Best streak", "Лучшая серия")
                }
                Flow::Down => L("Download streak", "Серия загрузок"),
                _ => L("Seeding streak", "Серия раздач"),
            },
            days(r.longest_streak),
            note,
        ));
    }
    if let Some(b) = r.peers.filter(|_| !alone) {
        rows.push((
            L("Peers at once", "Пиров сразу"),
            b.value.to_string(),
            format::day(b.date),
        ));
    }
    rows
}

/// Which records the period shown holds, so the figures show them as its best.
#[derive(Clone, Copy, Debug, Default)]
pub struct Told {
    pub day: bool,
    pub hour: bool,
    pub peak: bool,
}

/// `kept_from`: the first day one direction's records know of, when the history is older.
/// `columns`: how many the rows stand in, so that a wide panel keeps a label by its number.
pub fn records(
    r: &Records,
    told: Told,
    flow: Flow,
    kept_from: Option<NaiveDate>,
    columns: usize,
    skin: &Skin,
) -> Div {
    let p = &skin.p;
    let rows = record_rows(r, told, flow, skin);
    let each = rows.len().div_ceil(columns.max(1)).max(1);
    let mut rows = rows.into_iter();
    let lists: Vec<Div> = std::iter::from_fn(|| {
        let part: Vec<_> = rows.by_ref().take(each).collect();
        (!part.is_empty()).then(|| {
            div().rest().col().children(part.into_iter().enumerate().map(
                |(i, (label, value, note))| {
                    stat_row(label, value, note, skin)
                        .when(i > 0, |d| d.border_t_1().border_color(p.line))
                },
            ))
        })
    })
    .collect();
    let caption = match (flow, kept_from) {
        (Flow::All, _) => L("all time · sent + received", "за всё время · отдано + скачано").into(),
        (_, Some(date)) => Lf!("since {day}", "с {day}", day = format::day_month_year(date)),
        (_, None) => L("all time", "за всё время").into(),
    };
    // What a young history has no rivals for yet.
    let to_come = match (r.day, r.week, r.month) {
        (None, ..) => Some(L(
            "The best day, week and month come once there is something to compare.",
            "Лучшие день, неделя и месяц появятся, когда будет с чем сравнивать.",
        )),
        (_, None, _) => Some(L(
            "The best week and month come once there is something to compare.",
            "Лучшие неделя и месяц появятся, когда будет с чем сравнивать.",
        )),
        (.., None) => Some(L(
            "The best month comes once there is a second one to compare.",
            "Лучший месяц появится, когда будет с чем сравнивать.",
        )),
        _ => None,
    };
    skin.panel()
        .gap(px(2.))
        .child(skin.head(L("Records", "Рекорды"), Some(caption), None))
        .child(div().h(px(4.)))
        .child(div().flex().items_start().gap(px(28.)).children(lists))
        .children(to_come.map(|text| {
            div()
                .pt(px(8.))
                .text(11.5, 16.)
                .text_color(p.text_3)
                .child(text)
        }))
}

// ---- the line beside the records ---------------------------------------------------------------

/// A line of a small chart: points of (how far along, 0..1; the value).
struct Curve {
    points: Vec<(f64, f64)>,
    color: Hsla,
    /// The flat fill under the line.
    fill: Option<Hsla>,
    width: f32,
    /// What the label at its right end says, and its colour.
    end: String,
    end_color: Hsla,
}

struct Lines {
    /// Drawn in this order.
    curves: Vec<Curve>,
    lo: f64,
    hi: f64,
    /// A dashed rule at this value: as much sent as received.
    level: Option<f64>,
    /// What the ends of the scale say; none where a curve's label says it better.
    top: Option<String>,
    bottom: Option<String>,
    from: String,
    to: String,
}

const GRAPH_H: f32 = 104.;

impl Lines {
    /// A value's place, 0 at the top.
    fn at(&self, v: f64) -> f32 {
        if self.hi > self.lo {
            (1. - (v - self.lo) / (self.hi - self.lo)) as f32
        } else {
            1.
        }
    }
}

fn paint_lines(l: &Lines, grid: Hsla, rule: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    let snap = Snap::new(window);
    let (left, w) = (bounds.origin.x.as_f32(), bounds.size.width.as_f32());
    let (top, h) = (bounds.origin.y.as_f32(), bounds.size.height.as_f32());
    let y_of = |v: f64| top + l.at(v) * h;
    snap.rect(
        window,
        [left, top + h - snap.one(), left + w, top + h],
        [0.; 4],
        grid,
    );
    let dashes = |window: &mut Window, from: f32, y: f32, step: f32, c: Hsla| {
        let y = snap.edge(y);
        let mut x = from;
        while x < left + w {
            let end = (x + step / 2.).min(left + w);
            snap.rect(window, [x, y, end, y + snap.one()], [0.; 4], c);
            x += step;
        }
    };
    if let Some(v) = l.level.filter(|v| (l.lo..=l.hi).contains(v)) {
        dashes(window, left, y_of(v), 8., rule);
    }
    for c in &l.curves {
        let pts: Vec<(f32, f32)> = c
            .points
            .iter()
            .map(|(x, v)| (left + *x as f32 * w, y_of(*v)))
            .collect();
        let Some(&(x, y)) = pts.last() else {
            continue;
        };
        if pts.len() > 1 {
            if let Some(fill) = c.fill {
                let mut area = PathBuilder::fill();
                area.move_to(point(px(pts[0].0), px(top + h)));
                for &(x, y) in &pts {
                    area.line_to(point(px(x), px(y)));
                }
                area.line_to(point(px(x), px(top + h)));
                area.close();
                // «Спокойно»: one flat pale fill under the line, no gradient.
                if let Ok(path) = area.build() {
                    window.paint_path(path, fill);
                }
            }
            let mut stroke = PathBuilder::stroke(px(c.width));
            stroke.move_to(point(px(pts[0].0), px(pts[0].1)));
            for &(x, y) in &pts[1..] {
                stroke.line_to(point(px(x), px(y)));
            }
            if let Ok(path) = stroke.build() {
                window.paint_path(path, c.color);
            }
        }
        // A line that ends before the edge (today) is led to its label.
        if x < left + w - 8. {
            dashes(window, x + 8., y, 6., rule);
        }
        let r = c.width * 1.75;
        snap.rect(window, [x - r, y - r, x + r, y + r], [r; 4], c.color);
    }
}

/// The places of the labels at the right, 0 at the top: each by its value, moved apart when
/// they would touch. `room`: a label's height as a share of the graph's.
fn spread(mut at: Vec<f32>, room: f32) -> Vec<f32> {
    if let [a, b] = at[..]
        && (a - b).abs() < room
    {
        let mid = ((a + b) / 2.).clamp(room / 2., 1. - room / 2.);
        let up = if a <= b { -room / 2. } else { room / 2. };
        at = vec![mid + up, mid - up];
    }
    at
}

fn lines(l: Lines, skin: &Skin) -> Div {
    let p = &skin.p;
    let (grid, rule) = (p.line, p.text_3.opacity(0.5));
    let tall = theme::fs(13.).as_f32();
    let label = |text: String, at: f32, color: Hsla| {
        div()
            .absolute()
            .left(px(10.))
            .top(relative(at))
            .mt(px(-tall / 2.))
            .text_size(theme::fs(10.5))
            .line_height(px(tall))
            .text_color(color)
            .whitespace_nowrap()
            .child(text)
    };
    let room = tall / GRAPH_H;
    let ends = spread(
        l.curves
            .iter()
            .filter_map(|c| c.points.last())
            .map(|(_, v)| l.at(*v))
            .collect(),
        room,
    );
    let clear = |at: f32| ends.iter().all(|e| (e - at).abs() >= room);
    let mut gutter = skin
        .tnum()
        .relative()
        .w(em(10.5, 4.9))
        .h_full()
        .flex_shrink_0();
    let level = l.level.filter(|v| (l.lo..=l.hi).contains(v)).map(|v| format!("{v}×"));
    let level_at = l.level.map_or(0., |v| l.at(v));
    for (text, at) in [(&l.top, 0.), (&level, level_at), (&l.bottom, 1.)] {
        // The rule's own number gives way to the axis's end too.
        let free = clear(at) && (at == 1. || (1. - at) >= room);
        if let Some(text) = text.clone().filter(|_| free) {
            gutter = gutter.child(label(text, at, p.text_3));
        }
    }
    let drawn = l.curves.iter().filter(|c| !c.points.is_empty());
    for (c, at) in drawn.zip(&ends) {
        gutter = gutter.child(
            label(c.end.clone(), *at, c.end_color).font_weight(FontWeight::SEMIBOLD),
        );
    }
    let axis = div()
        .mr(em(10.5, 4.9))
        .flex()
        .justify_between()
        .text_size(theme::fs(10.5))
        .text_color(p.text_3)
        .child(l.from.clone())
        .child(l.to.clone());
    div()
        .mt(px(6.))
        .flex_1()
        .col()
        .gap(px(6.))
        .child(
            div()
                .flex_1()
                .min_h(px(GRAPH_H))
                .flex()
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, (), window, _| paint_lines(&l, grid, rule, bounds, window),
                    )
                    .flex_1()
                    .h_full(),
                )
                .child(gutter),
        )
        .child(axis)
}

/// The first day under a small chart, with its year when that is not this one.
fn axis_day(span: Span) -> String {
    if span.start.year() == span.end.year() {
        format::day_month(span.start)
    } else {
        format::day_month_year(span.start)
    }
}

/// The quiet words at the right of a small chart's title.
fn note(text: String, color: Hsla) -> Div {
    div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(theme::fs(11.5))
        .text_color(color)
        .child(text)
}

/// The ratio after each day of `span` (each hour of today), since the first day of all.
pub fn ratio(line: &RatioLine, span: Span, skin: &Skin) -> Div {
    let p = &skin.p;
    let title = L("Ratio over time", "Рейтинг во времени");
    let caption = Some(
        L("since the first day", "за всё время").to_owned(),
    );
    let Some(now) = line.points.iter().rev().flatten().next().copied() else {
        return skin
            .panel()
            .child(skin.head(title, caption, None))
            .child(skin.empty(L(
                "Nothing received yet, so there is nothing to divide by. The line starts with the first download.",
                "Скачанного пока нет, делить не на что. Линия начнётся с первой загрузки.",
            )));
    };
    let n = line.points.len();
    let lead = line.points.iter().take_while(|v| v.is_none()).count();
    // Each point stands where its day (hour) ends; the line sets off from what was before, or
    // level from the start of the day the ratio begins with.
    let start = match line.before {
        Some(v) => Some((0., v)),
        None => line
            .points
            .get(lead)
            .and_then(|v| Some((lead as f64 / n as f64, (*v)?))),
    };
    let points: Vec<(f64, f64)> = start
        .into_iter()
        .chain(
            line.points
                .iter()
                .enumerate()
                .filter_map(|(i, v)| Some(((i + 1) as f64 / n as f64, (*v)?))),
        )
        .collect();
    let first = points.first().map_or(now, |(_, v)| *v);
    let change = now - first;
    let today = span.start == span.end;
    // The line starts where the ratio does: the span's first day, or the first download.
    let from = if line.before.is_some() || today {
        span.start
    } else {
        span.start + Days::new(lead as u64)
    };
    let since = if today {
        L("since midnight", "с\u{a0}полуночи").to_owned()
    } else {
        Lf!("since {day}", "с {day}", day = format::day_month(from)).replace(' ', "\u{a0}")
    };
    let said = if !today && from == span.end {
        // The first day of all: there is no day to have changed since.
        String::new()
    } else if points.len() < 2 {
        since
    } else if change.abs() >= 0.05 {
        format!(
            "{}{} {since}",
            if change > 0. { "+" } else { "−" },
            format::ratio(change.abs())
        )
    } else {
        Lf!("steady {since}", "без изменений {since}")
    };
    let color = if change >= 0.05 { skin.accent } else { p.text_2 };
    // From nothing: a fall of a tenth has to look like a tenth.
    let hi = points.iter().map(|p| p.1).fold(0., f64::max).max(0.1) * 1.12;
    skin.panel()
        .child(skin.head(title, caption, Some(note(said, color))))
        .child(lines(
            Lines {
                curves: vec![Curve {
                    points,
                    color: skin.accent,
                    fill: None,
                    width: 2.,
                    end: format::ratio(now),
                    end_color: p.text,
                }],
                level: Some(1.),
                top: None,
                bottom: Some("0".into()),
                lo: 0.,
                hi,
                from: if today {
                    "00:00".into()
                } else {
                    axis_day(span)
                },
                to: if today {
                    "24:00".into()
                } else {
                    L("today", "сегодня").into()
                },
            },
            skin,
        ))
}

/// How one direction's total grew over the period, with the period before it behind.
pub fn pace(pace: &Pace, flow: Flow, period: Period, span: Span, skin: &Skin) -> Div {
    let p = &skin.p;
    let sent = flow != Flow::Down;
    let over = match period {
        Period::Day => L("today", "сегодня").to_owned(),
        Period::All => L("over all time", "за всё время").to_owned(),
        _ => Lf!("over {label}", "за {label}", label = period.label()),
    };
    let caption = format!(
        "{} {over}",
        if sent {
            L("sent", "отдано")
        } else {
            L("received", "скачано")
        }
    );
    let color = skin.ink(flow);
    let past = skin.past();
    let total = |line: &[(f64, f64)]| line.last().map_or(0., |(_, v)| *v);
    let (now, was) = (total(&pace.now), total(&pace.before));
    // Nothing to compare with, or nothing then: the period has the graph to itself.
    let compared = was > 0.;
    let legend = compared.then(|| {
        let (this, that) = if period == Period::Day {
            (L("today", "сегодня"), L("yesterday", "вчера"))
        } else {
            (L("now", "сейчас"), L("the period before", "прошлый период"))
        };
        div()
            .flex()
            .flex_shrink_0()
            .gap(px(12.))
            .child(skin.key(color, this))
            .child(skin.key(past, that))
    });
    let head = skin.head(
        L("Running total", "Нарастающим итогом"),
        Some(caption),
        legend,
    );
    let lo = pace.now.first().map_or(0., |(_, v)| *v);
    let hi = now.max(was);
    if hi <= lo {
        return skin.panel().child(head).child(skin.empty(quiet(period, flow)));
    }
    let size = |v: f64| format::bytes(v as u64);
    let mut curves = Vec::new();
    if compared {
        curves.push(Curve {
            points: pace.before.clone(),
            color: past,
            fill: None,
            width: 1.5,
            end: size(was),
            end_color: p.text_3,
        });
    }
    curves.push(Curve {
        points: pace.now.clone(),
        color,
        fill: Some(color.opacity(color.a * if p.dark { 0.12 } else { 0.08 })),
        width: 2.,
        end: size(now),
        end_color: p.text,
    });
    let today = period == Period::Day;
    skin.panel().child(head).child(lines(
        Lines {
            curves,
            lo,
            hi: hi + (hi - lo) * 0.06,
            level: None,
            top: None,
            bottom: Some(if lo > 0. { size(lo) } else { "0".into() }),
            from: if today {
                "00:00".into()
            } else {
                axis_day(span)
            },
            to: if today {
                "24:00".into()
            } else {
                L("today", "сегодня").into()
            },
        },
        skin,
    ))
}

/// What a panel says when its period has nothing of `flow`.
pub fn quiet(period: Period, flow: Flow) -> &'static str {
    match (period == Period::Day, flow) {
        (true, Flow::All) => L("Nothing has moved today yet.", "Сегодня пока ничего не передано."),
        (true, Flow::Up) => L("Nothing sent today yet.", "Сегодня пока ничего не отдано."),
        (true, Flow::Down) => L("Nothing received today yet.", "Сегодня пока ничего не скачано."),
        (false, Flow::All) => L(
            "Nothing moved in this period.",
            "За этот период ничего не передано.",
        ),
        (false, Flow::Up) => L(
            "Nothing sent in this period.",
            "За этот период ничего не отдано.",
        ),
        (false, Flow::Down) => L(
            "Nothing received in this period.",
            "За этот период ничего не скачано.",
        ),
    }
}

// ---- the hours of the week ---------------------------------------------------------------------

pub struct HoursArgs {
    pub week: WeekHours,
    pub flow: Flow,
    pub hover: Option<(usize, usize)>,
    /// The last hour under the pointer, kept while its highlight and card fade out.
    pub last: Option<(usize, usize)>,
    /// How lit the hour under the pointer is, 0..1, and its card's presence.
    pub lit: f32,
    pub tip: Option<f32>,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    pub modal: bool,
}

/// The column of the weekdays' names, and the least height of the week's grid.
const DAY_COL: f32 = 30.;
const GRID_H: f32 = 104.;

/// Monday first: 0 is Monday.
fn weekday_name(wd: usize) -> &'static str {
    format::weekday_short((wd + 1) % 7)
}

pub fn hours(a: HoursArgs, skin: &Skin, cx: &mut Context<StatsView>) -> Div {
    let p = &skin.p;
    let week = a.week;
    let ink = skin.ink(a.flow);
    let (off, lit_ink) = (skin.off(), p.text);
    let steps = data::hour_steps(&week);
    let hover = a.hover.filter(|_| !a.modal);
    let lit = if a.modal { 0. } else { a.lit };
    let last = a.last.filter(|_| lit > 0.);
    let title = match a.flow {
        Flow::All => L("When it moves", "Когда идёт обмен"),
        Flow::Up => L("When it sends", "Когда идёт отдача"),
        Flow::Down => L("When it receives", "Когда идёт загрузка"),
    };
    let known = week.known.iter().sum::<u32>();
    let caption = (known > 0).then(|| {
        Lf!(
            "an average day · {days}",
            "в среднем за день · {days}",
            days = format::count(known.into(), ["day", "days"], ["день", "дня", "дней"]),
        )
    });
    // The busiest hour is worth a word once every weekday has had its turn.
    let busiest = if known > 0 && week.known.contains(&0) {
        L("fills in over a week", "заполнится за неделю").to_owned()
    } else {
        week.busiest().map_or_else(String::new, |(wd, hr)| {
            Lf!(
                "busiest {weekday}, {hour}",
                "чаще всего {weekday}, {hour}",
                weekday = weekday_name(wd),
                hour = hour_name(hr),
            )
        })
    };
    let head = skin.head(title, caption, None);
    if known == 0 {
        return skin.panel().child(head).child(skin.empty(L(
            "The hours are kept from this version on: the map fills in as the days go by.",
            "Часы копятся с этой версии: карта заполнится за несколько дней.",
        )));
    }
    let cell = a.bounds.clone();
    let weak = cx.entity().downgrade();
    let modal = a.modal;
    let grid = canvas(
        move |bounds, _, _| cell.set(bounds),
        move |bounds, (), window, _| {
            let snap = Snap::new(window);
            let (left, w) = (bounds.origin.x.as_f32(), bounds.size.width.as_f32());
            let (top, h) = (bounds.origin.y.as_f32(), bounds.size.height.as_f32());
            for (wd, row) in week.cells.iter().enumerate() {
                let (y0, y1) = meters::span(snap, top, h, wd, 7, 3.);
                // A weekday the history has not come to is a shade of the quiet ones.
                let off = if week.known[wd] == 0 {
                    off.opacity(off.a * 0.5)
                } else {
                    off
                };
                for (hr, &v) in row.iter().enumerate() {
                    let (x0, x1) = meters::span(snap, left, w, hr, 24, 3.);
                    // The calendar's shades, by an hour's place among the busy ones: one night
                    // of a big download does not bleach the rest of the week.
                    let step = steps.iter().filter(|s| v >= **s).count();
                    let mut c = if step == 0 { off } else { ink.opacity(ink.a * SHADES[step - 1]) };
                    // The hour's row and column stay; the rest dims as the highlight fades in.
                    if last.is_some_and(|(hw, hh)| hw != wd && hh != hr) {
                        c = c.opacity(1. - 0.45 * lit);
                    }
                    snap.rect(window, [x0, y0, x1, y1], [2.5; 4], c);
                    // The hour itself is full ink, whatever its neighbours are.
                    if last == Some((wd, hr)) {
                        let full = lit_ink.opacity(lit);
                        snap.rect(window, [x0, y0, x1, y1], [2.5; 4], full);
                    }
                }
            }
            let visible = bounds.intersect(&window.content_mask().bounds);
            let weak = weak.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let inside = visible.contains(&e.position) && !modal;
                let at = inside.then(|| {
                    let x = (e.position.x - bounds.origin.x).as_f32() / bounds.size.width.as_f32();
                    let y = (e.position.y - bounds.origin.y).as_f32() / bounds.size.height.as_f32();
                    (
                        ((y * 7.).floor() as usize).min(6),
                        ((x * 24.).floor() as usize).min(23),
                    )
                });
                let _ = weak.update(cx, |this, cx| this.set_hours_hover(at, cx));
            });
        },
    )
    .flex_1()
    .h_full();

    let days = div()
        .col()
        .w(px(DAY_COL))
        .h_full()
        .flex_shrink_0()
        .children((0..7).map(|wd| {
            div()
                .flex_1()
                .flex()
                .items_center()
                .text_size(theme::fs(10.5))
                .text_color(if hover.is_some_and(|(hw, _)| hw == wd) {
                    p.text
                } else {
                    p.text_3
                })
                .child(weekday_name(wd))
        }));
    let hours_row = div()
        .flex()
        .ml(px(DAY_COL))
        .h(px(14.))
        .children((0..24).map(|hr| {
            div().relative().flex_1().when(hr % 3 == 0, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .text_size(theme::fs(10.5))
                        .whitespace_nowrap()
                        .text_color(if hover.is_some_and(|(_, hh)| hh == hr) {
                            p.text
                        } else {
                            p.text_3
                        })
                        .child(format!("{hr:02}")),
                )
            })
        }));
    // The card comes in quickly by the hour and leaves where it was; from hour to hour it moves
    // with the pointer.
    let shown = a.tip.filter(|_| !a.modal).zip(hover.or(a.last));
    let bubble = shown.map(|(v, (wd, hr))| {
        let size = a.bounds.get().size;
        let (w, h) = (
            size.width.as_f32().max(1.),
            size.height.as_f32().max(GRID_H),
        );
        let x = DAY_COL + (hr as f32 + 0.5) * w / 24.;
        // Under the cell in the top rows, over it in the bottom ones: the card stays inside.
        let row_h = h / 7.;
        let below = wd < 4;
        let y = if below {
            (wd as f32 + 1.) * row_h + 6.
        } else {
            wd as f32 * row_h - 50.
        };
        let nudge = motion::DROP * (1. - v) * if below { -1. } else { 1. };
        let left = if x + 150. < DAY_COL + w {
            x - 20.
        } else {
            x - 150.
        };
        let what = match a.flow {
            Flow::All => L("on average", "в среднем"),
            Flow::Up => L("sent on average", "отдано в среднем"),
            Flow::Down => L("received on average", "скачано в среднем"),
        };
        bubble(skin)
            .left(px(left))
            .top(px(y + nudge))
            .opacity(v)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(format!("{}{comma}{}", weekday_name(wd), hour_name(hr), comma = crate::i18n::comma())),
            )
            .child(if week.known[wd] == 0 {
                L("This weekday is still to come", "Этот день недели ещё впереди").to_owned()
            } else {
                format!("{} {what}", format::bytes(week.cells[wd][hr] as u64))
            })
    });
    skin.panel()
        .child(head)
        .child(
            div()
                .relative()
                .mt(px(4.))
                .flex_1()
                .col()
                .child(
                    div()
                        .flex_1()
                        .min_h(px(GRID_H))
                        .flex()
                        .child(days)
                        .child(grid),
                )
                .child(hours_row)
                .children(bubble),
        )
        .child(shades(busiest, ink, skin).mt(px(4.)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_that_would_touch_stand_apart() {
        assert_eq!(spread(vec![0.2, 0.8], 0.1), [0.2, 0.8]);
        let close = spread(vec![0.50, 0.52], 0.1);
        assert!((close[1] - close[0] - 0.1).abs() < 1e-5 && close[0] < 0.51);
        let edge = spread(vec![0.01, 0.], 0.1);
        assert!(edge[1] >= -1e-5 && edge[0] > edge[1], "{edge:?}");
        assert_eq!(spread(vec![0.3], 0.1), [0.3]);
    }
}
