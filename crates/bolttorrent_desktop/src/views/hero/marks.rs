//! The signs of the engine's events over the chart (round 13, «Знаки»).

use super::*;
use crate::theme::Words as _;

fn tone_color(t: EventTone, p: &Palette) -> Hsla {
    match t {
        EventTone::Red => p.red,
        EventTone::Gray => p.text_2,
        EventTone::Green => p.k,
        EventTone::Blue => p.text,
        EventTone::Amber => p.amber,
    }
}

/// The sign of an event over the chart (round 13, «Знаки»), so its shape speaks without its
/// colour: ▲ the adapter went away, ✓ a copy, a check or a download done, ! a tracker or the
/// port, ✕ an error. The icon's key and whether its solid twin is drawn.
pub(super) fn mark_sign(k: EventKind) -> (&'static str, bool) {
    use EventKind::*;
    match k {
        AdapterLost => ("triangle", true),
        FirstCopy | Copies | CheckDone | DownloadDone | RatioReached | AdapterBack => {
            ("check", false)
        }
        TorrentError | SessionError => ("x", false),
        TrackerError | PortFallback | Added | Removed | Upload => ("circle-alert", false),
    }
}

/// The side of a mark's target and of the disc its sign sits on.
const MARK_HIT: f32 = 24.;

pub(super) const MARK_DISC: f32 = 16.;

/// How near two signs of a long chart may stand: its events are many, and a row of signs side by
/// side says nothing.
pub(super) const MARK_FAR: f32 = 36.;

/// The side of a mark's sign at this display scale: 13 px, in whole device pixels so it stays
/// as crisp as the icon set's own sizes (`icons::SIZES` has no 13).
pub(super) fn mark_side(scale: f32) -> f32 {
    (13. * scale).round() / scale
}

/// Which events share a sign: two nearer than `gap` would cover each other. Each group is its
/// sign's events, the gravest first (the newest of equals); the sign stands at that one's time.
/// `marks`: where each event is and its tone, newest first.
pub(super) fn signs(marks: &[(f32, EventTone)], gap: f32) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..marks.len()).collect();
    order.sort_by_key(|&i| match marks[i].1 {
        EventTone::Red => 0,
        EventTone::Amber => 1,
        EventTone::Green => 2,
        EventTone::Blue | EventTone::Gray => 3,
    });
    let mut out: Vec<Vec<usize>> = Vec::new();
    for i in order {
        let far = |g: &Vec<usize>| (marks[g[0]].0 - marks[i].0).abs();
        match out
            .iter_mut()
            .filter(|g| far(g) < gap)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
        {
            Some(g) => g.push(i),
            None => out.push(vec![i]),
        }
    }
    out
}

/// How many events a sign's label tells; the rest are a number.
const MARK_LINES: usize = 3;

/// The sign of an event over the chart, riding over the tops of the columns on a small disc of
/// the tile's colour (so it reads over a column too). Under the pointer its 24 px target lights
/// and the label says when, what, and that a click opens the journal at it. `told`: the event
/// and those that share its sign (`signs`).
#[allow(clippy::too_many_arguments)]
pub(super) fn event_mark(
    told: &[&EngineEvent],
    span: ChartSpan,
    i: usize,
    x: f32,
    show: bool,
    to_torrent: bool,
    sign: f32,
    p: &Palette,
    cx: &Context<HeroView>,
) -> AnyElement {
    let e = told[0];
    let tone = event_tone(e);
    let line = |e: &EngineEvent| {
        let text = format!(
            "{} · {}{}",
            moment(e.at_unix, span, false),
            e.name
                .as_ref()
                .map(|n| format!("{n}{colon}", colon = crate::i18n::colon()))
                .unwrap_or_default(),
            event_text(e)
        );
        div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if event_tone(e) == EventTone::Red {
                p.red
            } else {
                p.text
            })
            .child(text)
    };
    let more = told.len().saturating_sub(MARK_LINES);
    let key = (e.at_unix, i);
    let label_el = div()
        .debug_selector(|| "hero-ev-label".to_owned())
        .max_w(theme::fs(540.))
        .px(px(9.))
        .py(px(6.))
        .rounded(theme::r(8.))
        .bg(p.menu)
        .border_1()
        .border_color(p.line_2)
        .shadow(p.shadow())
        .col()
        .gap(px(2.))
        .text_size(theme::fs(11.5))
        .children(told.iter().take(MARK_LINES).map(|e| line(e)))
        .when(more > 0, |d| {
            d.child(div().text_color(p.text_2).child(Lf!("and {more} more", "и\u{a0}ещё {more}")))
        })
        .child(div().text_color(p.text_2).child(if to_torrent {
            L(
                "Click to open the log at this event",
                "Щёлкните\u{a0}— откроется журнал на\u{a0}этом событии",
            )
        } else {
            L(
                "Click to open the event log at this event",
                "Щёлкните\u{a0}— откроется общий журнал на\u{a0}этом событии",
            )
        }));
    // Under the sign, over the columns (the figure above stays in sight), and never past the
    // window's edge.
    let label_el = div()
        .absolute()
        .top(px(MARK_HIT + 2.))
        .left_0()
        .child(
            deferred(
                anchored()
                    .snap_to_window_with_margin(px(8.))
                    .child(label_el),
            )
            .with_priority(1),
        );
    let (icon, solid) = mark_sign(e.kind);
    let color = tone_color(tone, p);
    let ev = e.clone();
    let (hot, ring) = (p.raise_2, p.line_2);
    div()
        .id(SharedString::from(format!("hero-ev-{i}")))
        .debug_selector(move || format!("hero-ev-{i}"))
        .absolute()
        // The sign's middle a little above the columns' tops: it rides over them.
        .top(px(MARKS_H * 0.6 - MARK_HIT / 2.))
        .left(px(x - MARK_HIT / 2.))
        .size(px(MARK_HIT))
        .middle()
        .cursor_pointer()
        .key_stop()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.hover_mark = None;
            this.model.update(cx, |m, cx| m.show_event(&ev, cx));
        }))
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered {
                this.hover_mark = Some(key);
            } else if this.hover_mark == Some(key) {
                this.hover_mark = None;
            }
            cx.notify();
        }))
        .child(
            div()
                .size(px(if show { MARK_HIT } else { MARK_DISC }))
                .rounded_full()
                .middle()
                .map(|d| {
                    if show {
                        d.bg(hot).border_1().border_color(ring)
                    } else {
                        d.bg(p.bg_2)
                    }
                })
                .child(
                    gpui_kit::svg()
                        .path(theme::icon_path(icon, solid))
                        .size(px(sign))
                        .flex_shrink_0()
                        .text_color(color),
                ),
        )
        .when(show, |el| el.child(label_el))
        .into_any_element()
}
