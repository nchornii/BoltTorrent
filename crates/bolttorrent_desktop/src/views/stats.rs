//! The Statistics screen (Ctrl+3), in Tablo and in Classic: what went out and what came in, or
//! one of the two alone, over a period picked beside it. Four figures with their change against
//! the period before in words; the chart by the hour, the day or the month; the awards; what the
//! last month came to (one direction: how its total grew) beside the torrents that give the most;
//! the calendar beside the hours of the week; the records and the line of the ratio. The
//! daily history exports as CSV. The direction and the period are the model's (`Prefs::stats`):
//! the command palette and the window of its own share them.
//!
//! The numbers come from `stats/data.rs`; the chart from `stats/chart.rs`; the panels under it
//! from `stats/tiles.rs`, the calendar from `stats/calendar.rs`, the list of the best from
//! `stats/best.rs`, the month from `stats/month.rs`, and its picture from `stats/picture.rs`. The
//! awards are in `stats/badge.rs` (the card), `stats/shelf.rs` (which ones) and `stats/stage.rs`
//! (where their trophies play: a view of its own over the page).

mod badge;
mod best;
mod calendar;
mod chart;
mod data;
pub mod month;
pub mod month_dialog;
mod picture;
mod shelf;
mod stage;
mod tiles;
mod ui;

use crate::theme::{KeyStop as _, Words as _};
use std::{cell::Cell, rc::Rc};

use chrono::{Days, NaiveDate, Timelike as _};
use gpui_kit::{
    AppContext as _, AsyncApp, Bounds, Context, Div, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px, relative,
};
use bolttorrent_core::DailyArchive;

use crate::{
    api::DayTotal,
    format::{self, parse_ymd},
    i18n::{L, Lf},
    model::{AppModel, Gate, ToastTone},
    motion,
    prefs::Flow,
    theme,
    views::dialogs::{downloads_dir, rich, scroll_thumb},
};

use self::{
    chart::ChartMotion,
    data::{History, Period, Span},
    tiles::hour_text,
    ui::{Skin, segmented},
};
use super::{
    hero::{readout, split_unit},
    tablo::figure::{figure, split_sign},
};

/// The switch of the direction; the palette has the same three.
pub fn flow_label(flow: Flow) -> &'static str {
    match flow {
        Flow::All => L("All", "Всё"),
        Flow::Up => L("Sent", "Отдано"),
        Flow::Down => L("Received", "Скачано"),
    }
}

/// The archive with every kept day added, and the current streak of days with an upload.
fn summarize(days: &[DayTotal], archive: &DailyArchive, today: NaiveDate) -> (DailyArchive, u32) {
    let mut totals = archive.clone();
    let mut streak = 0;
    for day in days {
        let Some(date) = parse_ymd(&day.date) else {
            continue;
        };
        totals.add_day(&day.date, day.up, day.down);
        if day.up > 0 && (date == today || date.succ_opt() == Some(today)) {
            streak = totals.upload_streak;
        }
    }
    (totals, streak)
}

/// "10 Nov – 9 Dec 2026", "3–9 Dec 2026": the days a period covers.
fn span_text(span: Span) -> String {
    format::days_year(span.start, span.end)
}

/// What a figure tile says under its number.
enum Foot {
    /// A change against the period before in words ("на 12 % больше", ", чем за прошлые
    /// 30 дней"), and whether it is good news.
    Change(String, String, bool),
    Text(String),
}

struct Figure {
    id: &'static str,
    title: &'static str,
    value: (String, String),
    foot: Foot,
}

/// `pairs`: the row has no room for four of them, and three and one would look like a mistake.
fn figure_tile(
    f: Figure,
    pairs: bool,
    skin: &Skin,
    window: &mut Window,
    cx: &mut Context<StatsView>,
) -> Div {
    let p = &skin.p;
    let blank = f.value.0 == "—";
    let digits = figure(
        f.id,
        &f.value.0,
        skin.fig,
        if blank { p.faint } else { p.text },
        window,
        cx,
    );
    // In a narrow tile the words take a second line, and with big text a third; what does not
    // fit in them is in a tooltip.
    let (whole, words) = match &f.foot {
        Foot::Change(what, than, good) => {
            let color = if *good { skin.accent } else { p.text };
            (
                format!("{what}{than}"),
                rich(
                    &[(what, Some((color, FontWeight::MEDIUM))), (than, None)],
                    p.text_2,
                ),
            )
        }
        Foot::Text(text) => (text.clone(), rich(&[(text, None)], p.text_2)),
    };
    skin.panel()
        .debug_selector(|| f.id.to_owned())
        .flex_1()
        .map(|d| if pairs { d.flex_basis(relative(0.4)) } else { d.flex_basis(px(150.)) })
        .min_w(px(150.))
        .min_h(px(if skin.classic { 108. } else { 132. }))
        .child(skin.head(f.title, None, None))
        .child(readout(digits, f.value.1, skin.fig, p).mt(px(if skin.classic { 4. } else { 8. })))
        .when(!whole.is_empty(), |d| {
            d.child(
                div()
                    .id(SharedString::from(format!("{}-foot", f.id)))
                    .mt_auto()
                    .pt(px(2.))
                    .min_w_0()
                    .overflow_hidden()
                    .line_clamp(3)
                    .text_ellipsis()
                    .text(11., 14.5)
                    .tooltip(crate::views::dialogs::tip(whole))
                    .child(words),
            )
        })
}

pub struct StatsView {
    model: Entity<AppModel>,
    /// What the page showed last: what was pointed at goes with it.
    seen: Option<(Period, Flow)>,
    /// The chart's one growth, and the column pointed at while its highlight fades.
    chart_motion: ChartMotion,
    chart_bounds: Rc<Cell<Bounds<Pixels>>>,
    hover: Option<usize>,
    hours_bounds: Rc<Cell<Bounds<Pixels>>>,
    hours_hover: Option<(usize, usize)>,
    /// The last hour under the pointer, while its highlight fades out.
    hours_last: Option<(usize, usize)>,
    /// The square of the year grid under the pointer.
    day_hover: Option<usize>,
    year_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The list of the best: what it is by, and its rows.
    best: best::Best,
    month: month::MonthPick,
    /// `--stats-hover` was applied: the pointer owns the hovers from then on.
    start_hover_taken: bool,
    /// The page's focus: its switches take the keyboard with Tab. When the page goes while
    /// one of them has it, the focus goes back to the window (`focus_back`), or the window's
    /// keys would find nobody to answer them.
    focus: FocusHandle,
    held_focus: bool,
    focus_back: Option<Subscription>,
    /// The page's scroll: a soft edge at its foot while more of it is below.
    scroll: ScrollHandle,
    /// Shown in the main window: the toolbar offers a window of its own. False in that
    /// window (`views::popout`).
    pub docked: bool,
    /// Where the trophies of the awards play. The window lays it over the page (`trophies`).
    stage: Entity<stage::Stage>,
}

/// `--stats-hover <column>[,<weekday 1-7>,<hour>]`.
fn start_hover(s: &str) -> (Option<usize>, Option<(usize, usize)>) {
    let n: Vec<usize> = s.split(',').filter_map(|n| n.parse().ok()).collect();
    match n[..] {
        [col, wd, h] => (Some(col), Some((wd.saturating_sub(1).min(6), h.min(23)))),
        [col] => (Some(col), None),
        _ => (None, None),
    }
}

impl StatsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let stage = cx.new(|cx| stage::Stage::new(model.clone(), cx));
        Self {
            model,
            seen: None,
            chart_motion: ChartMotion::default(),
            chart_bounds: Rc::default(),
            hover: None,
            hours_bounds: Rc::default(),
            hours_hover: None,
            hours_last: None,
            day_hover: None,
            year_bounds: Rc::default(),
            best: Default::default(),
            month: Default::default(),
            start_hover_taken: false,
            focus: cx.focus_handle(),
            held_focus: false,
            focus_back: None,
            scroll: ScrollHandle::new(),
            docked: true,
            stage,
        }
    }

    /// The page as its window hangs it up: laid out once for each change of its own, and taken
    /// as it was while something else in the window moves, the trophies first of all.
    pub fn page(this: &Entity<Self>) -> impl IntoElement + use<> {
        let style = gpui_kit::StyleRefinement::default().w_full().flex_1().min_h_0();
        this.clone().cached(style)
    }

    /// The trophies, to be laid over the page in the same window: right after what holds it, and
    /// under everything that may cover it.
    pub fn trophies(&self) -> impl IntoElement + use<> {
        self.stage.clone()
    }

    /// Who plays now, and at which frame.
    #[cfg(test)]
    pub fn on_stage(&self, cx: &gpui_kit::App) -> Vec<(super::achievements::art::Place, u32)> {
        self.stage.read(cx).playing()
    }

    /// A window of the automatic checks, never in front.
    pub fn off_screen(&self, cx: &mut Context<Self>) {
        self.stage.update(cx, |s, _| s.offscreen = true);
    }

    /// Once the page is drawn: if it goes away while it holds the focus, the focus returns to
    /// the nearest part of the window that can take it.
    fn guard_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.held_focus = self.focus.contains_focused(window, cx);
        if self.focus_back.is_none() {
            self.focus_back = Some(cx.on_focus_lost(window, |this, window, cx| {
                if std::mem::take(&mut this.held_focus)
                    && let Some(back) = window.focus_lost_restore_target(cx)
                {
                    window.focus(&back, cx);
                }
            }));
        }
    }

    pub(super) fn set_hover(&mut self, hover: Option<usize>, cx: &mut Context<Self>) {
        if self.hover != hover {
            self.hover = hover;
            cx.notify();
        }
    }

    pub(super) fn set_hours_hover(
        &mut self,
        hover: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) {
        if self.hours_hover != hover {
            self.hours_hover = hover;
            cx.notify();
        }
    }

    pub(super) fn set_day_hover(&mut self, hover: Option<usize>, cx: &mut Context<Self>) {
        if self.day_hover != hover {
            self.day_hover = hover;
            cx.notify();
        }
    }

    /// Asks where to save the daily history as CSV (the direction shown) and writes it there.
    fn export(&mut self, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let flow = m.prefs.stats.flow;
        let csv = data::csv(&m.daily, flow);
        let what = match flow {
            Flow::All => "daily",
            Flow::Up => "daily-sent",
            Flow::Down => "daily-received",
        };
        let name = format!("bolttorrent-{what}-{}.csv", crate::clock::local().format("%Y-%m-%d"));
        let rx = cx.prompt_for_new_path(&downloads_dir(), Some(&name));
        let model = self.model.clone();
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            let what = L(
                "Couldn't save the statistics",
                "Не удалось сохранить статистику",
            );
            let path = match rx.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let shown = path.to_string_lossy().into_owned();
            let written = cx
                .background_executor()
                .spawn(async move { std::fs::write(&path, csv) })
                .await;
            model.update(cx, |m, cx| match written {
                Ok(()) => {
                    let text = Lf!("Saved: {shown}", "Сохранено: {shown}");
                    m.say(text, ToastTone::Ok, cx);
                }
                Err(e) => m.failed(what, &e.into(), cx),
            });
        })
        .detach();
    }

    fn toolbar(
        &self,
        (period, flow): (Period, Flow),
        dates: String,
        moved: bool,
        skin: &Skin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = &skin.p;
        let on = Period::ALL.iter().position(|x| *x == period).unwrap_or(0);
        let periods = segmented(
            "stats-period",
            Period::ALL.iter().map(|x| x.label()).collect(),
            on,
            false,
            skin,
            window,
            cx,
            |this, i, cx| {
                let key = Period::ALL[i].key().to_owned();
                this.model
                    .update(cx, |m, cx| m.edit_stats(|s| s.period = Some(key), cx));
            },
        );
        let on = Flow::ALL.iter().position(|x| *x == flow).unwrap_or(0);
        let flows = segmented(
            "stats-flow",
            Flow::ALL.iter().map(|x| flow_label(*x)).collect(),
            on,
            false,
            skin,
            window,
            cx,
            |this, i, cx| {
                this.model
                    .update(cx, |m, cx| m.edit_stats(|s| s.flow = Flow::ALL[i], cx));
            },
        );
        // The export's words go when only its icon fits beside the switches; on a line of their
        // own, under them, there is room again.
        let k = theme::fs(10.).as_f32() / 10.;
        let room = self.scroll.bounds().size.width.as_f32() / k;
        let (switches, words_need, icon_need) = (660., 330., 200.);
        let words =
            room <= 0. || room >= switches + words_need || room < switches + icon_need;
        let radius = if skin.classic { 6. } else { 9. };
        let (hover, press) = (p.raise_2, p.raise_3);
        let what = match (flow, skin.split) {
            (Flow::All, true) => L(
                "Every day of the history as a table: sent, received, the parts of Air (VPN seeding) and of the regular network, the peak and the peers",
                "Каждый день истории таблицей: отдано, скачано, доли Эфира (раздачи через VPN) и обычной сети, пик и пиры",
            ),
            (Flow::All, false) => L(
                "Every day of the history as a table: sent, received, the peak and the peers",
                "Каждый день истории таблицей: отдано, скачано, пик и пиры",
            ),
            (Flow::Up, _) => L(
                "Every day of the history as a table: what was sent",
                "Каждый день истории таблицей: сколько отдано",
            ),
            (Flow::Down, _) => L(
                "Every day of the history as a table: what was received",
                "Каждый день истории таблицей: сколько скачано",
            ),
        };
        let export = div()
            .id("stats-export")
            .flex_shrink_0()
            .h(px(32.))
            .when(words, |d| d.px(px(12.)))
            .when(!words, |d| d.w(px(32.)).justify_center())
            .row(7.)
            .rounded(theme::r(radius + 2.))
            .border_1()
            .border_color(p.line_2)
            .text_size(theme::fs(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if moved { p.text } else { p.text_3 })
            .whitespace_nowrap()
            .child(theme::svg_icon_inherit("file-up", 16.))
            .when(words, |d| d.child(L("Export CSV", "Экспорт в CSV")))
            .when(moved, |d| {
                d.cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
                    .on_click(cx.listener(|this, _, _, cx| this.export(cx)))
            })
            .tooltip(crate::views::dialogs::tip(if words {
                what.to_owned()
            } else {
                Lf!("Export CSV. {what}", "Экспорт в CSV. {what}")
            }));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .flex_shrink_0()
            .child(periods)
            .child(flows)
            .child(
                div()
                    .flex_1()
                    .flex_basis(px(if words { words_need } else { icon_need } * k - 20.))
                    .row(12.)
                    .child(
                        div()
                            .rest()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(theme::fs(12.))
                            .text_color(p.text_3)
                            .whitespace_nowrap()
                            .child(dates),
                    )
                    .child(export)
                    .when(self.docked, |d| {
                        d.child(crate::views::popout::button(
                            "stats-out",
                            crate::layout::Panel::Stats,
                            p,
                        ))
                    }),
            )
    }

    /// The four figures: everything has both directions, their ratio and the peak speed; one
    /// direction its total, its average, and its best.
    fn figures(&self, f: &Facts, skin: &Skin) -> [Figure; 4] {
        let Facts {
            history: h,
            totals,
            records,
            told,
            period,
            flow,
            moved,
        } = *f;
        let (all_time, today) = (period == Period::All, period == Period::Day);
        let span = h.span(period);
        let sum = h.sum(span);
        let prev = h.previous(period);
        let first_day = h.first() == Some(h.today);
        let kept = h.kept_days(span);
        let blank = || ("—".to_owned(), String::new());
        let bytes = |n: u64| {
            if moved {
                split_unit(format::bytes(n))
            } else {
                blank()
            }
        };
        let nothing = || Foot::Text(L("nothing yet", "пока ничего").into());
        // The best of all the history, when the period is only a part of it.
        let record = |on: bool| {
            if on && h.since().is_some_and(|since| since < span.start) {
                L(", the record", ", рекорд")
            } else {
                ""
            }
        };
        let days = |n: u64| format::count(n, ["day", "days"], ["день", "дня", "дней"]);
        let (up, down) = if all_time {
            (totals.up, totals.down)
        } else {
            (sum.up, sum.down)
        };
        let since = |date: Option<NaiveDate>| {
            date.map_or_else(String::new, |date| {
                Lf!("since {day}", "с {day}", day = format::day_month_year(date))
            })
        };
        // A total: how it changed, else what there is to say about a history too young for it.
        let total_foot = |now: u64, was: Option<u64>, good: bool| match was {
            _ if !moved => nothing(),
            Some(was) => match data::change(now as f64, was as f64).filter(|_| now > 0) {
                Some(share) => {
                    let (what, than) = data::change_words(share, period);
                    Foot::Change(what, than, good && share >= 0.005)
                }
                None => Foot::Text(data::before_words(was, period)),
            },
            None if all_time => Foot::Text(since(h.since())),
            None if first_day => {
                Foot::Text(L("the first day of the history", "первый день истории").into())
            }
            None if today => Foot::Text(String::new()),
            // Alone it has its average beside it.
            None if flow != Flow::All => {
                Foot::Text(since(h.first().map(|first| first.max(span.start))))
            }
            None => {
                // Over the days that have history; said in words when they are fewer than the
                // period's.
                let a_day = Lf!("≈ {size} a day", "≈ {size} в день", size = format::bytes(now / kept));
                Foot::Text(if kept == span.days() {
                    a_day
                } else {
                    Lf!("{a_day}, over {days}", "{a_day}, за {days}", days = days(kept))
                })
            }
        };
        if flow != Flow::All {
            let good = flow == Flow::Up;
            let total = flow.of(up, down);
            let was = prev.map(|s| flow.of(s.up, s.down));
            let kept_total = flow.of(sum.up, sum.down);
            let average = if today {
                let begun = (h.clock.floor() as u64 + 1).min(24);
                let hours = format::count(
                    h.active_hours(flow) as u64,
                    ["hour", "hours"],
                    ["час", "часа", "часов"],
                );
                Figure {
                    id: "stats-average",
                    title: L("An average hour", "В среднем за час"),
                    value: bytes((kept_total as f64 / h.clock.max(1.)) as u64),
                    foot: Foot::Text(if flow == Flow::Up {
                        Lf!("seeding in {hours} of\u{a0}{begun}", "раздача шла {hours} из\u{a0}{begun}")
                    } else {
                        Lf!("downloading in {hours} of\u{a0}{begun}", "загрузки шли {hours} из\u{a0}{begun}")
                    }),
                }
            } else {
                Figure {
                    id: "stats-average",
                    title: L("An average day", "В среднем за день"),
                    value: bytes(kept_total / kept),
                    foot: Foot::Text(calendar::ran_on(flow, days(h.ran(span, flow).0), kept)),
                }
            };
            let hour = h.best_hour(span, flow);
            let best_hour = Figure {
                id: "stats-best-hour",
                title: L("Best hour", "Лучший час"),
                value: hour.map_or_else(blank, |b| bytes(b.value)),
                foot: match hour {
                    Some(b) if today => {
                        Foot::Text(format!("{}{}", chart::hour_name(b.hour), record(told.hour)))
                    }
                    Some(b) => Foot::Text(format!("{}{}", hour_text(&b), record(told.hour))),
                    None => Foot::Text(tiles::quiet(period, flow).trim_end_matches(crate::i18n::STOPS).into()),
                },
            };
            let other = if today {
                let usual = h.usual_day(flow);
                Figure {
                    id: "stats-usual",
                    title: L("A usual day", "Обычный день"),
                    value: usual.map_or_else(blank, |(v, _)| bytes(v)),
                    foot: Foot::Text(match usual {
                        Some((_, n)) => Lf!(
                            "the average over {days}",
                            "в среднем за {days}",
                            days = format::count(n, ["day", "days"], ["день", "дня", "дней"]),
                        ),
                        None => L("known from tomorrow", "будет известен завтра").into(),
                    }),
                }
            } else {
                let best = h.best_day(span, flow);
                Figure {
                    id: "stats-best-day",
                    title: L("Best day", "Лучший день"),
                    value: best.map_or_else(blank, |b| bytes(b.value)),
                    foot: match best {
                        Some(b) => Foot::Text(format!(
                            "{}{}",
                            format::day(b.date),
                            record(told.day)
                        )),
                        None => {
                            Foot::Text(tiles::quiet(period, flow).trim_end_matches(crate::i18n::STOPS).into())
                        }
                    },
                }
            };
            let total = Figure {
                id: "stats-total",
                title: if flow == Flow::Up {
                    L("Sent", "Отдано")
                } else {
                    L("Received", "Скачано")
                },
                value: bytes(total),
                foot: total_foot(total, was, good),
            };
            let mut four = if today {
                [total, average, best_hour, other]
            } else {
                [total, average, other, best_hour]
            };
            if !moved {
                for f in &mut four {
                    (f.value, f.foot) = (blank(), nothing());
                }
            }
            return four;
        }
        let ratio_now = data::ratio(up, down);
        let ratio_value = match ratio_now {
            Some(r) => split_sign(&format::ratio(r)),
            None if up > 0 => ("∞".into(), String::new()),
            None => blank(),
        };
        let ratio_foot = Foot::Text(match (ratio_now, prev.and_then(|s| s.ratio())) {
            (Some(now), Some(was)) => data::ratio_words(now, was, period),
            _ => L("sent ÷ received", "отдано ÷ скачано").into(),
        });
        let peak = if all_time { records.peak } else { sum.peak };
        let (peak_value, peak_foot) = peak.map_or_else(
            || {
                // No peak: the foot says why, as the other three do.
                let why = if moved {
                    L("nothing in this period", "за этот период ничего")
                } else {
                    L("nothing yet", "пока ничего")
                };
                (blank(), why.to_owned())
            },
            |peak| {
                let date = format::day_month(format::local(peak.at_unix).date_naive());
                let at = format!("{date} {}", format::clock(peak.at_unix, false));
                (
                    format::speed_parts(peak.bytes_per_sec),
                    skin.of_net(peak.kind, format!("{at}{}", record(told.peak))),
                )
            },
        );
        [
            // One title in every period, like its neighbours': the period is picked right above.
            Figure {
                id: "stats-upload",
                title: L("Sent", "Отдано"),
                value: bytes(up),
                foot: total_foot(up, prev.map(|s| s.up), true),
            },
            Figure {
                id: "stats-download",
                title: L("Received", "Скачано"),
                value: bytes(down),
                foot: total_foot(down, prev.map(|s| s.down), false),
            },
            Figure {
                id: "stats-ratio",
                title: L("Ratio", "Рейтинг"),
                value: ratio_value,
                foot: ratio_foot,
            },
            Figure {
                id: "stats-peak",
                title: L("Peak speed", "Пиковая скорость"),
                value: peak_value,
                foot: Foot::Text(peak_foot),
            },
        ]
    }
}

/// What the figures are made from.
#[derive(Clone, Copy)]
struct Facts<'a> {
    history: &'a History<'a>,
    totals: &'a DailyArchive,
    records: &'a data::Records,
    told: tiles::Told,
    period: Period,
    flow: Flow,
    /// Whether anything of `flow` ever moved.
    moved: bool,
}

/// A row of panels that wraps when the window is narrow.
fn row() -> Div {
    div().flex().flex_wrap().gap(px(10.)).flex_shrink_0()
}

/// `px` of the design in the user's text size: bigger text wraps a row of panels sooner.
fn wrap_at(px: f32) -> Pixels {
    ui::em(12.5, px / 12.5)
}

/// A panel's share of a row: it grows from `basis` and wraps below it.
fn cell(basis: f32, grow: f32, child: Div) -> Div {
    div()
        .col()
        .flex_grow(grow)
        .flex_shrink(1.)
        .flex_basis(wrap_at(basis))
        .min_w(wrap_at(basis.min(320.)))
        .child(child.flex_1())
}

impl Render for StatsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("stats");
        let p = theme::colors(cx);
        let skin = Skin::new(&p, self.model.read(cx).air_on());
        let now = crate::clock::local();
        let today = now.date_naive();
        let clock = f64::from(now.num_seconds_from_midnight()) / 3600.;
        self.guard_focus(window, cx);

        if !self.start_hover_taken
            && let Some(hover) = self.model.read(cx).stats_hover.as_deref()
        {
            (self.hover, self.hours_hover) = start_hover(hover);
            self.start_hover_taken = true;
        }

        // Everything is read out of the model first: the panels need `cx` for their listeners.
        let (daily, archive, given, snap, achievements, modal, prefs) = {
            let m = self.model.read(cx);
            (
                m.daily.clone(),
                m.daily_archive.clone(),
                m.given.clone(),
                m.snap.clone(),
                m.awards(),
                m.modal_open(),
                m.prefs.stats.clone(),
            )
        };
        let (totals, streak) = summarize(&daily, &archive, today);
        let history = History::new(&daily, &archive, today).at(clock);
        let flow = prefs.flow;
        let kept = history
            .first()
            .map_or(0, |first| (today - first).num_days().max(0) as u64 + 1);
        let period = prefs
            .period
            .as_deref()
            .and_then(Period::parse)
            .unwrap_or_else(|| Period::fitting(kept));
        if self.seen.is_some_and(|seen| seen != (period, flow)) {
            self.hover = None;
            self.hours_hover = None;
            self.hours_last = None;
            self.day_hover = None;
            self.chart_motion.forget_pointer();
            self.drop_months();
        }
        self.seen = Some((period, flow));
        let moved = history.moved(flow);
        let span = history.span(period);
        let shown = history.shown(period);
        let first_day = history.first() == Some(today);

        // ---- the figures ----
        // A switch changes them at once: they never count up, which would hold back the number
        // asked for.
        let records = history.records(&totals, streak, flow);
        let told = tiles::Told {
            day: flow != Flow::All
                && period != Period::Day
                && history.best_day(span, flow) == records.day,
            hour: history.best_hour(span, flow) == records.hour,
            peak: period == Period::All || history.sum(span).peak == records.peak,
        };
        let facts = Facts {
            history: &history,
            totals: &totals,
            records: &records,
            told,
            period,
            flow,
            moved,
        };
        // The page's width: Classic's sidebar takes its part of the window.
        let side = if skin.classic && self.docked {
            super::classic::ClassicView::side_w(&self.model.read(cx).prefs.layout.classic)
        } else {
            0.
        };
        let room = crate::chrome::room(window).width - px(side);
        let pairs = room - px(24.) < wrap_at(150.) * 4. + px(30.);
        let figures = row().children(
            self.figures(&facts, &skin)
                .into_iter()
                .map(|f| figure_tile(f, pairs, &skin, window, cx)),
        );

        // ---- the chart ----
        let unit = period.unit(shown);
        let buckets = history.buckets(unit, shown);
        // What the plot says when its period has nothing: before anything has ever moved, what
        // the screen will show and how to start; later, that these days were quiet.
        let quiet = if moved {
            skin.empty(tiles::quiet(period, flow))
        } else if history.moved(Flow::All) {
            skin.empty(match flow {
                Flow::Down => L(
                    "Nothing has been downloaded yet. The first download starts this page.",
                    "Пока ничего не скачано. С первой загрузкой здесь появятся цифры.",
                ),
                _ => L(
                    "Nothing has been sent yet. The first upload starts this page.",
                    "Пока ничего не отдано. С первой раздачей здесь появятся цифры.",
                ),
            })
        } else {
            intro(&skin, &self.model, self.docked)
        };
        let unsplit_until = history
            .days
            .iter()
            .rev()
            .find(|(_, d)| d.air.is_none() && (d.up > 0 || d.down > 0))
            .map(|(date, _)| {
                Lf!(
                    "The days before {day} kept no split by network",
                    "Дни до {day} хранятся без разбивки по сетям",
                    day = format::day_month(*date + Days::new(1)),
                )
            });
        let chart = chart::chart(
            chart::ChartArgs {
                buckets: &buckets,
                unit,
                flow,
                sum: &history.sum(span),
                clock,
                hover: self.hover,
                bounds: self.chart_bounds.clone(),
                modal,
                first_day,
                quiet,
                unsplit_until,
                since: history.since().unwrap_or(today),
            },
            &mut self.chart_motion,
            &skin,
            window,
            cx,
        );

        // The days with history; the totals of all time reach back past the days kept one by
        // one.
        let first = history.first().unwrap_or(today);
        let mut dates = span_text(Span {
            start: shown.start.max(first),
            end: today,
        });
        if period == Period::All {
            if let Some(since) = history.since().filter(|since| *since < first) {
                dates = Lf!("{dates}, totals since {day}", "{dates}, итоги с {day}", day = format::day_month_year(since));
            }
        } else if moved && first > span.start {
            dates = Lf!("{dates}, no history before", "{dates}, раньше данных нет");
        }
        let toolbar = self.toolbar((period, flow), dates, moved, &skin, window, cx);
        self.stage.read(cx).slots.clear();
        let air = snap.as_deref().and_then(|s| s.air_reach.up_since_unix);
        let awards = badge::card(
            &badge::Page {
                list: &achievements,
                now: shelf::Now {
                    streak,
                    air: air.map_or(0, |since| (now.timestamp().max(0) as u64).saturating_sub(since)),
                },
                model: &self.model,
                stage: &self.stage,
                docked: self.docked,
                width: (room - px(24.)).as_f32(),
            },
            &skin,
            cx,
        );

        let page = div()
            .id("stats")
            .track_focus(&self.focus)
            // Esc in the menu of months closes the menu, not what is around the page.
            .on_action(cx.listener(|this, _: &crate::app::CloseTop, _, cx| {
                if !this.close_months(cx) {
                    cx.propagate();
                }
            }))
            .track_scroll(&self.scroll)
            .key_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .col()
            .gap(px(10.))
            .p(px(12.))
            .child(toolbar);
        let thumb = scroll_thumb(&self.scroll, p.line_2);
        // The edge is read from the last layout: the page's first one is drawn once more.
        if self.scroll.bounds().size.height <= px(0.) {
            window.request_animation_frame();
        }
        let framed = |page: gpui_kit::Stateful<Div>| {
            // The page is laid out by itself in the room it has (`StatsView::page`).
            div()
                .relative()
                .size_full()
                .min_h_0()
                .col()
                .child(page)
                .children(thumb)
        };

        if !moved {
            // Nothing has ever moved: the figures and the chart stand as the frame they will
            // fill, the chart saying what comes and how to start, so the first byte changes
            // what is below them and moves nothing; the awards are something to aim at.
            return framed(page.child(figures).child(chart).child(awards));
        }

        let kept_from = (history.since() < history.first()).then_some(first);
        // One direction has no line of a ratio beside them: they stand in two columns.
        let columns = if flow != Flow::All && room >= wrap_at(760.) { 2 } else { 1 };
        let records = tiles::records(&records, told, flow, kept_from, columns, &skin);
        let line_id = if flow == Flow::All {
            "stats-ratio-line"
        } else {
            "stats-pace"
        };
        let line = if flow == Flow::All {
            let line = if period == Period::Day {
                history.ratio_today()
            } else {
                history.ratio_line(shown)
            };
            tiles::ratio(&line, shown, &skin)
        } else {
            tiles::pace(&history.pace(period, flow), flow, period, shown, &skin)
        };
        // The hour under the pointer: lit and carded at once when the pointer moves between
        // hours, faded in and out when it comes and goes.
        let hours_on = self.hours_hover.is_some() && !modal;
        if self.hours_hover.is_some() {
            self.hours_last = self.hours_hover;
        }
        let hours_lit = motion::fade(window, cx, "stats-hours-lit", hours_on, motion::HOVER);
        let hours_tip = motion::presence(
            window,
            cx,
            "stats-hours-tip",
            hours_on,
            motion::POP_IN,
            motion::POP_OUT,
        );
        if hours_tip.is_none() && hours_lit <= 0. {
            self.hours_last = None;
        }
        // A map of one day would be the chart again: today stands in the weeks around it.
        let week = match period {
            Period::Day => history.span(Period::Month),
            _ => span,
        };
        let hours = tiles::hours(
            tiles::HoursArgs {
                week: history.week_hours(week, flow),
                flow,
                hover: self.hours_hover,
                last: self.hours_last,
                lit: hours_lit,
                tip: hours_tip,
                bounds: self.hours_bounds.clone(),
                modal,
            },
            &skin,
            cx,
        );
        let calendar = calendar::calendar(
            calendar::CalendarArgs {
                history: &history,
                flow,
                hover: self.day_hover,
                bounds: self.year_bounds.clone(),
                modal,
            },
            &skin,
            cx,
        );
        let best = best::card(
            self,
            (snap.clone(), given.clone()),
            &history,
            period,
            flow,
            &skin,
            window,
            cx,
        );
        let line = line.debug_selector(|| line_id.to_owned());
        let records = records.debug_selector(|| "stats-records".to_owned());
        // Everything: the month's summary has the first place under the chart, and the line of the
        // ratio stands with the records. One direction: how its total grew has that place.
        let (first, last) = if flow == Flow::All {
            let torrents = snap.as_deref().map_or(&[][..], |s| s.torrents.as_slice());
            let month =
                month::tile(self, &history, &given.months, torrents, &skin, window, cx);
            (month.unwrap_or_else(|| skin.panel()), Some(line))
        } else {
            (line, None)
        };

        framed(
            page.child(figures)
                .child(chart)
                .child(awards)
                .child(row().child(cell(400., 1., first)).child(cell(400., 1., best)))
                .child(row().child(calendar).child(cell(430., 1., hours)))
                .child(
                    row()
                        .child(cell(LAST, 1., records))
                        .children(last.map(|line| cell(LAST, 1., line))),
                ),
        )
    }
}

/// The width the last row's panels begin from: the records and the ratio.
const LAST: f32 = 340.;

/// What the screen will show, before anything has moved, and the way to start: said inside
/// the chart, so the page has the shape it will have. In the Statistics window of its own
/// (`docked` false) the add dialog opens in the main window, which comes forward.
fn intro(skin: &Skin, model: &Entity<AppModel>, docked: bool) -> Div {
    let p = &skin.p;
    let model = model.clone();
    let (hover, press) = (p.raise_2, p.raise_3);
    let add = div()
        .id("stats-add")
        .mt(px(6.))
        .h(px(30.))
        .px(px(12.))
        .row(7.)
        .rounded(theme::r(if skin.classic { 8. } else { 11. }))
        .border_1()
        .border_color(p.line_2)
        .bg(p.menu)
        .text_size(theme::fs(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .whitespace_nowrap()
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(press))
        .child(theme::svg_icon_inherit("plus", 16.))
        .child(L("Add a torrent", "Добавить торрент"))
        .child(div().ml(px(2.)).text_color(p.text_3).child(crate::keys::shown("Ctrl+O")))
        .on_click(move |_, _, cx| {
            model.update(cx, |m, cx| {
                let gate = Gate {
                    kind: m.mode,
                    source: None,
                };
                m.open_gate(Some(gate), cx);
            });
            if !docked {
                crate::views::mini::show_main(cx);
            }
        });
    div()
        .rest()
        .col()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .px(px(24.))
        .text_center()
        .child(
            div()
                .text_size(theme::fs(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(L(
                    "Statistics start with the first byte",
                    "Статистика начнётся с первого байта",
                )),
        )
        .child(
            div()
                .w_full()
                .max_w(px(620.))
                .text(12., 18.)
                .text_color(p.text_2)
                .child(L(
                    "BoltTorrent counts what is sent and received every day and every hour. Add a torrent: the first numbers come within a minute, the records and the hours of the week fill in over the days.",
                    "BoltTorrent считает отданное и скачанное по дням и часам. Добавьте торрент: первые цифры появятся через минуту, рекорды и часы недели заполнятся за несколько дней.",
                )),
        )
        .child(add)
}

#[cfg(test)]
mod tests {
    use crate::i18n::Lang;
    use super::*;

    fn date(s: &str) -> NaiveDate {
        parse_ymd(s).unwrap()
    }

    fn day(date: &str, up: u64, down: u64) -> DayTotal {
        DayTotal {
            date: date.into(),
            up,
            down,
            ..DayTotal::default()
        }
    }

    #[test]
    fn totals_include_archived_days() {
        let mut archive = DailyArchive::default();
        archive.add_day("2024-01-02", 500, 300);
        let days = [
            day("2025-10-28", 22, 33),
            day("2026-12-08", 12, 14),
            day("2026-12-09", 20, 2),
        ];
        let (totals, streak) = summarize(&days, &archive, date("2026-12-09"));
        assert_eq!((totals.up, totals.down), (554, 349));
        assert_eq!(totals.first_day.as_deref(), Some("2024-01-02"));
        assert_eq!(totals.best_day, Some(("2024-01-02".into(), 800)));
        assert_eq!(streak, 2);
    }

    #[test]
    fn upload_streak_keeps_yesterday_until_today_uploads_and_resets_after_a_gap() {
        let mut archive = DailyArchive::default();
        let today = date("2026-12-09");
        for n in (2..=30).rev() {
            archive.add_day(&(today - Days::new(n)).to_string(), 1, 0);
        }
        let mut days = [day("2026-12-08", 1, 0), day("2026-12-09", 0, 5)];
        let (totals, streak) = summarize(&days, &archive, today);
        assert_eq!(streak, 30);
        assert_eq!(totals.longest_upload_streak, 30);
        let (totals, streak) = summarize(&days, &archive, today + Days::new(1));
        assert_eq!(streak, 0);
        assert!(badge::marathon_earned(totals.longest_upload_streak));
        days[1].up = 1;
        assert_eq!(summarize(&days, &archive, today).1, 31);
        assert_eq!(summarize(&days[1..], &archive, today).1, 1);
    }

    #[test]
    fn spans_read_as_dates() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let span = data::Span {
            start: date("2025-12-20"),
            end: date("2026-01-02"),
        };
        assert_eq!(span_text(span), "20 Dec 2025 – 2 Jan 2026");
        let span = data::Span {
            start: date("2026-11-10"),
            end: date("2026-12-09"),
        };
        assert_eq!(span_text(span), "10 Nov – 9 Dec 2026");
        let one = data::Span {
            start: date("2026-12-09"),
            end: date("2026-12-09"),
        };
        assert_eq!(span_text(one), "9 Dec 2026");
        let week = data::Span {
            start: date("2026-12-03"),
            end: date("2026-12-09"),
        };
        assert_eq!(span_text(week), "3–9 Dec 2026");
    }
}
