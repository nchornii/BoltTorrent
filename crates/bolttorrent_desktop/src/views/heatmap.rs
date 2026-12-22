//! The heatmap of daily totals (components/Heatmap.tsx), inside the side column: one cell a day
//! for the last 16 weeks, a column per week, Monday on top. Air shows what it sent, Intake what
//! it received. Hover or the arrow keys show a day's value; the line under it has the total and
//! the best day.

use std::collections::HashMap;

use chrono::{Datelike as _, Days, NaiveDate};
use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{DayTotal, Kind},
    format::{bytes, day, parse_ymd, weekday_short},
    i18n::L,
    model::AppModel,
    theme::{self, Palette},
};

const WEEKS: usize = 16;
const CELL: f32 = 11.;
const GAP: f32 = 3.;

/// A day of the grid: its date and value; None for the days after today.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    date: NaiveDate,
    v: Option<u64>,
}

/// The 16 × 7 days ending with this week's Sunday, oldest first.
fn cells(days: &[DayTotal], up: bool, today: NaiveDate) -> Vec<Cell> {
    let by_date: HashMap<NaiveDate, u64> = days
        .iter()
        .filter_map(|d| Some((parse_ymd(&d.date)?, if up { d.air_up() } else { d.down })))
        .collect();
    let dow = today.weekday().num_days_from_monday() as u64;
    let first = today - Days::new(dow + (WEEKS as u64 - 1) * 7);
    (0..WEEKS as u64 * 7)
        .map(|i| {
            let date = first + Days::new(i);
            let v = (date <= today).then(|| by_date.get(&date).copied().unwrap_or(0));
            Cell { date, v }
        })
        .collect()
}

/// The values at the 25th, 50th and 80th percentile of the days that moved anything.
fn steps(cells: &[Cell]) -> [u64; 3] {
    let mut vals: Vec<u64> = cells
        .iter()
        .filter_map(|c| c.v)
        .filter(|&v| v > 0)
        .collect();
    vals.sort_unstable();
    let q = |p: f64| {
        if vals.is_empty() {
            0
        } else {
            vals[((p * vals.len() as f64).floor() as usize).min(vals.len() - 1)]
        }
    };
    [q(0.25), q(0.5), q(0.8)]
}

fn level(v: u64, s: [u64; 3]) -> u8 {
    match v {
        0 => 0,
        v if v <= s[0] => 1,
        v if v <= s[1] => 2,
        v if v <= s[2] => 3,
        _ => 4,
    }
}

fn level_color(level: u8, p: &Palette) -> Hsla {
    match level {
        0 => p.raise_2,
        1 => p.green.opacity(0.25),
        2 => p.green.opacity(0.45),
        3 => p.green.opacity(0.70),
        _ => p.green,
    }
}

/// The index of the last day that has happened (today).
fn last_day(cells: &[Cell]) -> usize {
    cells.iter().rposition(|c| c.v.is_some()).unwrap_or(0)
}

/// Where the arrow keys move the active day: up/down a day, left/right a week.
fn step_key(key: &str) -> Option<i64> {
    match key {
        "up" => Some(-1),
        "down" => Some(1),
        "left" => Some(-7),
        "right" => Some(7),
        _ => None,
    }
}

pub struct HeatmapView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    /// The day under the pointer.
    hover: Option<usize>,
    /// Keyboard: the active day.
    active: Option<usize>,
}

impl HeatmapView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: cx.focus_handle().tab_stop(true).tab_index(0),
            hover: None,
            active: None,
        }
    }

    fn key(&mut self, e: &KeyDownEvent, last: usize, cx: &mut Context<Self>) {
        let Some(step) = step_key(e.keystroke.key.as_str()) else {
            return;
        };
        cx.stop_propagation();
        let cur = self.active.unwrap_or(last) as i64;
        self.active = Some((cur + step).clamp(0, last as i64) as usize);
        cx.notify();
    }
}

impl Render for HeatmapView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("heatmap");
        let p = theme::colors(cx);
        if !self.focus.is_focused(window) {
            self.active = None;
        }
        let m = self.model.read(cx);
        let up = m.mode == Kind::Air;
        let cells = cells(&m.daily, up, crate::clock::local().date_naive());
        let steps = steps(&cells);
        let last = last_day(&cells);
        let total: u64 = cells.iter().filter_map(|c| c.v).sum();
        let best = cells.iter().fold(cells[0], |a, c| {
            if c.v.unwrap_or(0) > a.v.unwrap_or(0) {
                *c
            } else {
                a
            }
        });

        // The tip: the active day wins over the hovered one while the keys are in use.
        let tip_at = self
            .active
            .or(self.hover)
            .filter(|&i| cells.get(i).is_some_and(|c| c.v.is_some()));
        let tip = tip_at.map(|i| {
            let c = cells[i];
            let (col, row) = ((i / 7) as f32, (i % 7) as f32);
            (
                col * (CELL + GAP) + 5.,
                row * (CELL + GAP),
                format!("{} — {}", day(c.date), bytes(c.v.unwrap_or(0))),
            )
        });

        let labels = [
            weekday_short(1),
            "",
            weekday_short(3),
            "",
            weekday_short(5),
            "",
            "",
        ];
        let columns: Vec<AnyElement> = (0..WEEKS)
            .map(|w| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .children((0..7).map(|d| {
                        let i = w * 7 + d;
                        let c = cells[i];
                        let bg = match c.v {
                            None => p.raise_2.opacity(0.),
                            Some(v) => level_color(level(v, steps), &p),
                        };
                        let border_c = if self.active == Some(i) {
                            p.text
                        } else if self.hover == Some(i) {
                            p.text_2
                        } else {
                            gpui_kit::transparent_black()
                        };
                        div()
                            .id(SharedString::from(format!("heat-{i}")))
                            .size(px(CELL))
                            .rounded(theme::r(2.))
                            .bg(bg)
                            .border_1()
                            .border_color(border_c)
                            .when(c.v.is_some(), |el| el.cursor_pointer())
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.hover = Some(i);
                                } else if this.hover == Some(i) {
                                    this.hover = None;
                                }
                                cx.notify();
                            }))
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(GAP))
                            .text_size(theme::fs(9.))
                            .line_height(theme::fs(CELL))
                            .text_color(p.text_3)
                            .children(labels.iter().map(|l| div().h(px(CELL)).child(*l))),
                    )
                    .child(
                        div()
                            .id("heat")
                            .track_focus(&self.focus)
                            .relative()
                            .flex()
                            .gap(px(GAP))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    window.focus(&this.focus, cx);
                                }),
                            )
                            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                                this.key(e, last, cx)
                            }))
                            .children(columns)
                            .children(theme::list_wash(
                                self.active.is_none()
                                    && self.focus.is_focused(window)
                                    && window.last_input_was_keyboard(),
                            ))
                            .when_some(tip, |el, (x, y, text)| {
                                // `.heat-tip`: centred over the cell, just above it.
                                el.child(
                                    div()
                                        .absolute()
                                        .left(px(x - 150.))
                                        .top(px(y - 26.))
                                        .w(px(300.))
                                        .flex()
                                        .justify_center()
                                        .child(
                                            div()
                                                .px(px(8.))
                                                .py(px(3.))
                                                .rounded(theme::r(6.))
                                                .border_1()
                                                .border_color(p.line_2)
                                                .bg(p.menu)
                                                .shadow(p.shadow_sm())
                                                .text_size(theme::fs(11.))
                                                .text_color(p.text)
                                                .whitespace_nowrap()
                                                .child(text),
                                        ),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .mt(px(8.))
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_x(px(8.))
                    .text_size(theme::fs(11.))
                    .text_color(p.text_3)
                    .whitespace_nowrap()
                    .child(
                        div().flex().gap(px(4.)).child(L("total", "всего")).child(
                            div()
                                .text_color(p.text_2)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(bytes(total)),
                        ),
                    )
                    .when_some(best.v.filter(|&v| v > 0), |el, v| {
                        el.child(format!(
                            "{} — {}, {}",
                            L("best day", "лучший день"),
                            day(best.date),
                            bytes(v)
                        ))
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        parse_ymd(s).unwrap()
    }

    fn total(date: &str, up: u64) -> DayTotal {
        DayTotal {
            date: date.to_owned(),
            up,
            down: up / 2,
            ..DayTotal::default()
        }
    }

    #[test]
    fn sixteen_weeks_from_monday_to_this_sunday() {
        // 2026-12-07 is a Monday.
        let today = d("2026-12-07");
        let c = cells(&[], true, today);
        assert_eq!(c.len(), 16 * 7);
        assert_eq!(c[0].date.weekday().num_days_from_monday(), 0);
        assert_eq!(c[c.len() - 1].date.weekday().num_days_from_monday(), 6);
        // Today is the first day of the last column; the rest of its week is still to come.
        assert_eq!(last_day(&c), 15 * 7);
        assert_eq!(c[15 * 7].date, today);
        assert!(c[15 * 7 + 1..].iter().all(|c| c.v.is_none()));
        assert!(c[..=15 * 7].iter().all(|c| c.v == Some(0)));
    }

    #[test]
    fn values_come_from_their_field() {
        let today = d("2026-12-09");
        let days = [total("2026-12-08", 1000), total("2020-01-01", 5)];
        let up = cells(&days, true, today);
        let down = cells(&days, false, today);
        let i = up.iter().position(|c| c.date == d("2026-12-08")).unwrap();
        assert_eq!(up[i].v, Some(1000));
        assert_eq!(down[i].v, Some(500));
        assert_eq!(up.iter().filter_map(|c| c.v).sum::<u64>(), 1000);
    }

    #[test]
    fn levels_split_the_days_that_moved() {
        let today = d("2026-12-07");
        let days: Vec<DayTotal> = (1..=8)
            .map(|i| total(&format!("2026-12-0{i}"), i * 100))
            .collect();
        let c = cells(&days, true, today);
        let s = steps(&c);
        // Days 1..7 moved: 100..700.
        assert_eq!(s, [200, 400, 600]);
        assert_eq!(level(0, s), 0);
        assert_eq!(level(100, s), 1);
        assert_eq!(level(300, s), 2);
        assert_eq!(level(600, s), 3);
        assert_eq!(level(700, s), 4);
    }

    #[test]
    fn keys_move_by_day_and_week() {
        assert_eq!(step_key("up"), Some(-1));
        assert_eq!(step_key("right"), Some(7));
        assert_eq!(step_key("enter"), None);
    }
}
