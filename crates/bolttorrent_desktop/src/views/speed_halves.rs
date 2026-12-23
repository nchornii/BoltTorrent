//! Download and upload as the two halves of one graph (issue #57): the download rises from the
//! middle line, the upload falls from it, each against a scale of its own whose top is written at
//! its edge. On one scale, one drawn over the other, a fast upload flattened the download and hid
//! it. The line is an average over five seconds, the seconds themselves stand pale behind it.
//! Classic's sidebar and its Speed tab draw all torrents together with it.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    Bounds, Context, Div, FontWeight, Hsla, InteractiveElement as _, MouseMoveEvent,
    ParentElement as _, PathBuilder, Pixels, StatefulInteractiveElement as _, Styled as _, Window, canvas,
    div, fill, point, prelude::FluentBuilder as _, px, size,
};

use crate::theme::Words as _;
use crate::{
    api::{ChartSpan, History},
    format::speed,
    i18n::{L, Lf},
    theme::{self, Palette},
    views::{hero::moment, tablo::figures_width},
};

/// The line is an average over about this many seconds: the single ones of a client with many
/// peers jump so much that nobody sees whether the speed rises or falls.
const SMOOTH: f32 = 5.;
/// The least a half is high for: a trickle does not fill it.
const LEAST: f32 = 64. * 1024.;
/// A limit this much over the highest speed is still in sight, for the speed is held by it.
const LIMIT_NEAR: f32 = 1.25;

/// One direction, a value a point; none where BoltTorrent was not running.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Half {
    line: Vec<Option<f32>>,
    /// The seconds as they were, the fastest of each point; empty where only longer steps are known.
    raw: Vec<Option<f32>>,
    top: f32,
    limit: Option<f32>,
}

/// Both directions over the same time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Halves {
    pub down: Half,
    pub up: Half,
    end_unix: u64,
    /// Seconds in a step of the history, and how many of its steps are shown.
    step: u64,
    steps: usize,
}

/// The averages of `vals` over the time BoltTorrent ran and the fastest step, in at most `most`
/// points; none where it did not run.
fn averages(vals: &[u64], secs: &[u32], most: usize) -> (Vec<Option<f32>>, Vec<Option<f32>>) {
    let n = vals.len();
    let points = n.min(most);
    (0..points)
        .map(|i| {
            let part = i * n / points..(i + 1) * n / points;
            let ran: u64 = secs.get(part.clone()).map_or(0, |s| s.iter().map(|s| u64::from(*s)).sum());
            if ran == 0 {
                return (None, None);
            }
            let sum: u64 = vals[part.clone()].iter().sum();
            let fastest = vals[part].iter().copied().max().unwrap_or(0);
            (Some((sum as f64 / ran as f64) as f32), Some(fastest as f32))
        })
        .unzip()
}

/// Each value the average of those up to `reach` points away on either side; a hole stays one.
fn smooth(v: &[Option<f32>], reach: usize) -> Vec<Option<f32>> {
    let average = |i: usize| {
        let near = v[i.saturating_sub(reach)..(i + reach + 1).min(v.len())].iter().flatten();
        let (sum, n) = near.fold((0., 0), |(sum, n), x| (sum + x, n + 1));
        sum / n.max(1) as f32
    };
    (0..v.len()).map(|i| v[i].map(|_| average(i))).collect()
}

/// The top of a half's scale, and the limit where it belongs in sight: the highest the line gets,
/// or a limit right over it. One far over the speed holds nothing back, and would flatten the line.
fn scale(line: &[Option<f32>], limit: Option<f32>) -> (f32, Option<f32>) {
    let top = line.iter().flatten().fold(LEAST, |a, b| a.max(*b));
    let limit = limit.filter(|l| *l > 0. && *l <= top * LIMIT_NEAR);
    (limit.map_or(top, |l| top.max(l)), limit)
}

/// The stretches of a line without a hole, each with where it begins.
fn runs(v: &[Option<f32>]) -> Vec<(usize, Vec<f32>)> {
    let mut out: Vec<(usize, Vec<f32>)> = Vec::new();
    let mut open = false;
    for (i, x) in v.iter().enumerate() {
        match x {
            Some(x) if open => out.last_mut().expect("open").1.push(*x),
            Some(x) => out.push((i, vec![*x])),
            None => {}
        }
        open = x.is_some();
    }
    out
}

/// The point nearest to the pointer, `part` of the way from the graph's left edge to its right.
fn nearest(part: f32, points: usize) -> Option<usize> {
    (points > 0).then(|| (part.clamp(0., 1.) * (points - 1) as f32).round() as usize)
}

impl Half {
    /// `limit` in KiB/s, as the settings have it.
    fn new(vals: &[u64], secs: &[u32], step: u64, most: usize, limit: Option<u32>) -> Self {
        let (line, fastest) = averages(vals, secs, most);
        let point = step as f32 * vals.len() as f32 / line.len().max(1) as f32;
        let reach = ((SMOOTH / point.max(1.) - 1.) / 2.).round().max(0.) as usize;
        // Twice: after one pass a single burst is a block with square shoulders.
        let line = smooth(&smooth(&line, reach), reach);
        let (top, limit) = scale(&line, limit.map(|k| k as f32 * 1024.));
        // The steps of a longer history are averages already.
        let raw = if step == 1 { fastest } else { Vec::new() };
        Self { line, raw, top, limit }
    }

    /// What its edge says: the limit that ends its scale, else the highest speed. None where
    /// nothing moved.
    fn edge(&self) -> Option<(bool, u64)> {
        if let Some(limit) = self.limit.filter(|l| *l >= self.top) {
            return Some((true, limit as u64));
        }
        let peak = self.line.iter().flatten().fold(0., |a: f32, b| a.max(*b));
        (peak >= 1.).then_some((false, peak as u64))
    }
}

impl Halves {
    /// The last `steps` steps of `h` (all of them: `usize::MAX`) in at most `most` points; `limits`
    /// are those of upload and download, as `EngineSettings::limits_now` gives them.
    pub fn new(h: &History, steps: usize, most: usize, limits: (Option<u32>, Option<u32>)) -> Self {
        let from = h.down.len().saturating_sub(steps);
        let secs = h.secs.get(from..).unwrap_or_default();
        let half = |v: &[u64], limit| Half::new(v.get(from..).unwrap_or_default(), secs, h.step, most, limit);
        Self {
            down: half(&h.down, limits.1),
            up: half(&h.up, limits.0),
            end_unix: h.end_unix,
            step: h.step,
            steps: h.down.len() - from,
        }
    }

    /// When the last second of a point was.
    fn when(&self, i: usize) -> u64 {
        let last = (i + 1) * self.steps / self.down.line.len().max(1);
        let ago = self.steps.saturating_sub(last) as u64 * self.step;
        self.end_unix.saturating_sub(ago)
    }
}

/// How one place draws the graph.
pub struct Dress {
    pub id: &'static str,
    /// The words «Download» and «Upload» stand beside their arrows.
    pub names: bool,
    /// The sizes of the speeds and of what stands at the edges.
    pub text: (f32, f32),
    pub stroke: f32,
    /// What it is wide for, less its own margins.
    pub room: f32,
    /// The time it shows, for how a moment of it is written.
    pub span: ChartSpan,
}

#[derive(Clone, Copy)]
struct Inks {
    down: Hsla,
    up: Hsla,
    middle: Hsla,
    edge: Hsla,
    quiet: Hsla,
    /// What the graph lies on.
    under: Hsla,
}

/// The graph with a line of words over it and one under it: each half's speed now and the top of
/// its scale. With the pointer on it (`hover`, a point) they are the speeds there and when that
/// was. `tip` is what the words' own hint says.
#[allow(clippy::too_many_arguments)]
pub fn draw<V: 'static>(
    halves: Halves,
    now: (u64, u64),
    hover: Option<usize>,
    dress: Dress,
    tip: Option<String>,
    under: Hsla,
    p: &Palette,
    window: &Window,
    set_hover: fn(&mut V, Option<usize>, &mut Context<V>),
    cx: &mut Context<V>,
) -> Div {
    let points = halves.down.line.len();
    let hover = hover.filter(|i| *i < points);
    let Dress { id, names, text: (big, small), stroke, room, span } = dress;
    let said = |v: Option<f32>| match v {
        Some(v) if v >= 1. => speed(v as u64),
        Some(_) => L("0 B/s", "0 Б/с").to_owned(),
        None => "—".to_owned(),
    };
    let row = |down: bool| {
        let (half, icon, name, fill, ink, now) = if down {
            (&halves.down, "arrow-down", L("Download", "Приём"), p.blue, p.blue_text, now.0)
        } else {
            (&halves.up, "arrow-up", L("Upload", "Отдача"), p.green, p.green, now.1)
        };
        let value = said(hover.map_or(Some(now as f32), |i| half.line[i]));
        let aside = match hover.filter(|_| down) {
            Some(i) => moment(halves.when(i), span, span == ChartSpan::HalfHour),
            None => half.edge().map_or_else(String::new, |(held, top)| {
                let top = speed(top);
                let words = if held {
                    Lf!("limit {speed}", "предел {speed}", speed = top)
                } else {
                    Lf!("peak {speed}", "пик {speed}", speed = top)
                };
                // In a narrow sidebar the number alone.
                let w = |t: &str, size, weight| figures_width(window, t, theme::fs(size), weight);
                let taken = 16. + w(&value, big, FontWeight::MEDIUM) + 8.;
                if names || taken + w(&words, small, FontWeight::NORMAL) <= room { words } else { top }
            }),
        };
        let sel = format!("{id}-{}", if down { "down" } else { "up" });
        let edge = match hover {
            Some(_) if down => format!("{id}-when"),
            _ => format!("{id}-{}", if down { "down-top" } else { "up-top" }),
        };
        div()
            .id(gpui_kit::SharedString::from(sel.clone()))
            .debug_selector(move || sel.clone())
            .flex_shrink_0()
            .h(theme::fs(16.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .whitespace_nowrap()
            .child(
                div()
                    .row(4.)
                    .text_size(theme::fs(big))
                    .child(theme::svg_icon(icon, 12., fill))
                    .when(names, |d| d.child(div().pr(px(3.)).text_color(p.text_2).child(name)))
                    .child(div().font_weight(FontWeight::MEDIUM).text_color(ink).child(value)),
            )
            .child(
                div()
                    .debug_selector(move || edge.clone())
                    .text_size(theme::fs(small))
                    .text_color(if hover.is_some() && down { p.text_2 } else { p.text_3 })
                    .child(aside),
            )
            .when_some(tip.clone(), |d, tip| d.tooltip(super::tip::tip(tip)))
    };
    let (over, below) = (row(true), row(false));
    let inks = Inks {
        down: p.blue,
        up: p.green,
        middle: p.line_2,
        edge: p.line,
        quiet: p.text_3,
        under,
    };
    let at: Rc<Cell<Bounds<Pixels>>> = Rc::default();
    let drawn = at.clone();
    let graph = canvas(
        move |b, _, _| drawn.set(b),
        move |b: Bounds<Pixels>, (), window, _| paint(&halves, hover, stroke, inks, b, window),
    )
    .size_full();
    let plot = format!("{id}-plot");
    div()
        .col()
        .font_features(theme::tnum())
        .child(over)
        .child(
            div()
                .id(gpui_kit::SharedString::from(plot.clone()))
                .debug_selector(move || plot.clone())
                .flex_1()
                .min_h_0()
                .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                    let b = at.get();
                    let part = (ev.position.x - b.origin.x).as_f32() / b.size.width.as_f32().max(1.);
                    set_hover(this, nearest(part, points), cx);
                }))
                .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                    if !*on {
                        set_hover(this, None, cx);
                    }
                }))
                .child(graph),
        )
        .child(below)
}

fn paint(
    h: &Halves,
    hover: Option<usize>,
    stroke: f32,
    inks: Inks,
    b: Bounds<Pixels>,
    window: &mut Window,
) {
    let (x0, y0) = (b.origin.x.as_f32(), b.origin.y.as_f32());
    let (w, high) = (b.size.width.as_f32(), b.size.height.as_f32());
    let middle = y0 + (high / 2.).floor();
    let bar = |y: f32, c: Hsla| fill(Bounds::new(point(px(x0), px(y)), size(px(w), px(1.))), c);
    window.paint_quad(bar(y0, inks.edge));
    window.paint_quad(bar(y0 + high - 1., inks.edge));
    let points = h.down.line.len();
    let x = |i: usize| x0 + if points > 1 { i as f32 / (points - 1) as f32 * w } else { w };
    // Where each half begins, which way it goes and how far.
    let down = (middle, -1., middle - y0 - 1.);
    let up = (middle + 1., 1., y0 + high - middle - 2.);
    let y = |(base, way, room): (f32, f32, f32), half: &Half, v: f32| {
        base + way * (v / half.top).min(1.) * (room - stroke / 2.)
    };
    for (half, place, c) in [(&h.down, down, inks.down), (&h.up, up, inks.up)] {
        let at = |i: usize, v: f32| point(px(x(i)), px(y(place, half, v)));
        let pale = if half.raw.is_empty() { &half.line } else { &half.raw };
        for (first, run) in runs(pale).into_iter().filter(|(_, r)| r.len() > 1) {
            let mut area = PathBuilder::fill();
            area.move_to(point(px(x(first)), px(place.0)));
            run.iter().enumerate().for_each(|(i, v)| area.line_to(at(first + i, *v)));
            area.line_to(point(px(x(first + run.len() - 1)), px(place.0)));
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(path, c.opacity(0.18));
            }
        }
        for (first, run) in runs(&half.line).into_iter().filter(|(_, r)| r.len() > 1) {
            let mut line = PathBuilder::stroke(px(stroke));
            line.move_to(at(first, run[0]));
            run.iter().enumerate().skip(1).for_each(|(i, v)| line.line_to(at(first + i, *v)));
            if let Ok(path) = line.build() {
                window.paint_path(path, c);
            }
        }
        if let Some(l) = half.limit {
            let y = y(place, half, l);
            let mut dashes = PathBuilder::stroke(px(1.)).dash_array(&[px(4.), px(3.)]);
            dashes.move_to(point(px(x0), px(y)));
            dashes.line_to(point(px(x0 + w), px(y)));
            if let Ok(path) = dashes.build() {
                window.paint_path(path, inks.quiet);
            }
        }
    }
    window.paint_quad(bar(middle, inks.middle));
    let Some(i) = hover else { return };
    let mark = Bounds::new(point(px(x(i) - 0.5), px(y0)), size(px(1.), px(high)));
    window.paint_quad(fill(mark, inks.quiet.opacity(0.6)));
    for (half, place, c) in [(&h.down, down, inks.down), (&h.up, up, inks.up)] {
        let Some(v) = half.line[i] else { continue };
        let at = y(place, half, v);
        for (r, c) in [(4., inks.under), (2.5, c)] {
            let dot = Bounds::new(point(px(x(i) - r), px(at - r)), size(px(2. * r), px(2. * r)));
            window.paint_quad(fill(dot, c).corner_radii(px(r)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(v: &[f32]) -> Vec<Option<f32>> {
        v.iter().map(|v| Some(*v)).collect()
    }

    fn history(step: u64, down: Vec<u64>, up: Vec<u64>) -> History {
        History {
            end_unix: 10_000,
            step,
            secs: vec![step as u32; down.len()],
            down,
            up,
            ..History::default()
        }
    }

    #[test]
    fn single_seconds_do_not_shake_the_line() {
        // A fence: nothing, then a burst every fifth second. The average is a level line.
        let fence: Vec<u64> = (0..60).map(|i| if i % 5 == 0 { 5_000_000 } else { 0 }).collect();
        let h = Half::new(&fence, &[1; 60], 1, 480, None);
        assert!(h.line[4..56].iter().all(|v| *v == Some(1_000_000.)), "{:?}", h.line);
        assert_eq!((h.raw[5], h.raw[6]), (Some(5_000_000.), Some(0.)), "the seconds stay behind it");
        // One burst alone is a hill, a fifth as high, and not a block.
        let mut one = vec![0; 60];
        one[30] = 5_000_000;
        let hill = Half::new(&one, &[1; 60], 1, 480, None).line;
        assert_eq!((hill[30], hill[28], hill[26], hill[25]), (Some(1e6), Some(6e5), Some(2e5), Some(0.)));
        assert_eq!(smooth(&some(&[1., 2., 9.]), 0), some(&[1., 2., 9.]));
        // At the ends the average is of what there is; a hole stays a hole and adds nothing.
        assert_eq!(smooth(&some(&[2., 4., 6.]), 1), some(&[3., 4., 5.]));
        assert_eq!(smooth(&[Some(2.), None, Some(6.)], 1), [Some(2.), None, Some(6.)]);
        assert!(smooth(&[], 2).is_empty());
    }

    #[test]
    fn points_of_many_seconds_are_averages_already() {
        // Half an hour in 200 points: nine seconds each, no more smoothing over that.
        let vals: Vec<u64> = (0..1800).map(|i| if i < 900 { 100_000 } else { 300_000 }).collect();
        let h = Half::new(&vals, &[1; 1800], 1, 200, None);
        assert_eq!(h.line.len(), 200);
        assert_eq!((h.line[99], h.line[100]), (Some(100_000.), Some(300_000.)));
        // A day has no seconds to show behind it.
        assert!(Half::new(&[60; 1440], &[60; 1440], 60, 200, None).raw.is_empty());
    }

    #[test]
    fn a_line_breaks_where_bolttorrent_was_closed() {
        // Two hours of ten-second steps: a point for a few of them.
        let (mut vals, mut secs) = (vec![10u64 * 4096; 720], vec![10u32; 720]);
        secs[300..360].fill(0);
        vals[300..360].fill(0);
        let l = averages(&vals, &secs, 480).0;
        assert_eq!(l.len(), 480);
        assert_eq!((l[0], l[220]), (Some(4096.), None));
        let parts = runs(&l);
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].0, parts[0].1.len()), (0, 200));
        assert_eq!(parts[1].0, 240);
        assert!(parts.iter().flat_map(|r| &r.1).all(|v| *v == 4096.));
        assert!(runs(&averages(&[], &[], 480).0).is_empty());
    }

    #[test]
    fn each_direction_has_a_scale_of_its_own() {
        let mb = 1024 * 1024;
        let h = Halves::new(&history(1, vec![2 * mb; 300], vec![40 * mb; 300]), 180, 480, (None, None));
        assert_eq!((h.down.top, h.up.top), (2. * mb as f32, 40. * mb as f32));
        assert_eq!(h.down.line.len(), 180);
        // A trickle does not fill its half.
        let h = Halves::new(&history(1, vec![10; 300], vec![0; 300]), 180, 480, (None, None));
        assert_eq!((h.down.top, h.up.top), (LEAST, LEAST));
        assert_eq!((h.down.edge(), h.up.edge()), (Some((false, 10)), None), "the peak it had, not the scale's");
        let none = Halves::new(&History::default(), 180, 480, (None, None));
        assert!(none.down.line.is_empty() && none.up.line.is_empty());
    }

    #[test]
    fn a_limit_shows_where_it_holds_the_speed() {
        let mb = 1024. * 1024.;
        let line = some(&[4. * mb, 5. * mb]);
        assert_eq!(scale(&line, None), (5. * mb, None));
        // Crossed a moment ago, or just out of reach: the scale ends with it.
        assert_eq!(scale(&line, Some(4.5 * mb)), (5. * mb, Some(4.5 * mb)));
        assert_eq!(scale(&line, Some(6. * mb)), (6. * mb, Some(6. * mb)));
        assert_eq!(scale(&line, Some(50. * mb)), (5. * mb, None), "it would flatten the line");
        let edge = |limit| Half::new(&[5 << 20; 60], &[1; 60], 1, 480, Some(limit)).edge().unwrap();
        assert_eq!((edge(5 * 1024), edge(6 * 1024)), ((true, 5 << 20), (true, 6 << 20)));
        assert_eq!((edge(4 * 1024), edge(50 * 1024)), ((false, 5 << 20), (false, 5 << 20)));
    }

    #[test]
    fn the_pointer_finds_a_point_and_its_time() {
        assert_eq!(nearest(0.5, 0), None);
        assert_eq!((nearest(-1., 180), nearest(2., 180)), (Some(0), Some(179)));
        assert_eq!(nearest(0.5, 181), Some(90));
        let h = Halves::new(&history(1, vec![1; 1800], vec![1; 1800]), 180, 480, (None, None));
        assert_eq!((h.when(179), h.when(178), h.when(0)), (10_000, 9_999, 10_000 - 179));
        // A point of nine seconds ends with its last one.
        let h = Halves::new(&history(1, vec![1; 1800], vec![1; 1800]), usize::MAX, 200, (None, None));
        assert_eq!((h.when(199), h.when(198)), (10_000, 10_000 - 9));
        let h = Halves::new(&history(60, vec![1; 1440], vec![1; 1440]), usize::MAX, 480, (None, None));
        assert_eq!(h.when(0), 10_000u64.saturating_sub(1437 * 60));
    }
}
