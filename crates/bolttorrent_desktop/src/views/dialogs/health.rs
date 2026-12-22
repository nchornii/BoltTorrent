//! «Здоровье Эфира» (round 14, idea 2): one window that answers why Air seeds or does not. The
//! verdict on top, the checks with what can be done about them on the left, the last 24 hours and
//! what happened in them on the right. What it says is worked out in `crate::health`; here it is
//! drawn. The numbers change where they stand: nothing moves on live data.

use std::{rc::Rc, time::Duration};

use gpui_kit::{
    AnyElement, AnyView, App, AsyncApp, Context, Div, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, component::tooltip::Tooltip,
    div, prelude::FluentBuilder as _, px, relative,
};

use crate::{
    api::{Kind, SessionStats},
    format::{bytes, clock},
    health::{
        Act, Check, Day, Health, Hour, Input, Level, Line, Row, Run, Sign, State, Verdict,
        hour_tip, line_time,
    },
    i18n::{L, Lang, lang, plural},
    model::{AppModel, SettingsSection},
    theme::{self, Palette},
    trouble,
    views::{
        dialogs::{Btn, DialogFocus, Frame, Shown, Size, btn, dialog_acting, svg_btn, tip},
        hero::since,
    },
};

const WIDTH: f32 = 980.;
/// The column of the checks and the room between it and the day.
const CHECKS_W: f32 = 430.;
const COLUMNS_GAP: f32 = 28.;
/// The day's columns at their tallest.
const BARS_H: f32 = 36.;

pub struct HealthView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<()>,
    stats: Option<SessionStats>,
    /// The session's numbers are asked for while the window is open.
    polling: bool,
}

impl HealthView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |this, m, cx| {
            // Closed, it has nothing to draw: the model changes every second.
            if m.read(cx).health_open || this.polling {
                cx.notify();
            }
        })
        .detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            stats: None,
            polling: false,
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_health(false, cx));
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        let backend = self.model.read(cx).backend();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(s) = backend.session_stats().await {
                let _ = this.update(cx, |v, cx| v.take(s, cx));
            }
        })
        .detach();
    }

    fn take(&mut self, s: SessionStats, cx: &mut Context<Self>) {
        if self.stats.as_ref() != Some(&s) {
            self.stats = Some(s);
            cx.notify();
        }
    }

    /// Asks for the session's numbers every two seconds while the window is open.
    fn poll(&mut self, cx: &mut Context<Self>) {
        if self.polling {
            return;
        }
        self.polling = true;
        let backend = self.model.read(cx).backend();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let got = backend.session_stats().await.ok();
                let open = this.update(cx, |v, cx| {
                    let open = v.model.read(cx).health_open;
                    if let Some(s) = got {
                        v.take(s, cx);
                    }
                    if !open {
                        v.polling = false;
                    }
                    open
                });
                if !matches!(open, Ok(true)) {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
        })
        .detach();
    }

    fn run(&mut self, act: Act, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| match act {
            Act::PickAdapter => m.pick_adapter(cx),
            Act::RestorePort(_) => trouble::restore_port(m, Kind::Air, cx),
            Act::RemoveTracker { host, hashes, .. } => trouble::remove_tracker(m, host, hashes, cx),
            Act::AskAgain(hashes) => trouble::ask_again(m, hashes, cx),
        });
    }

    fn act_button(&self, id: String, act: Act, p: &Palette, cx: &Context<Self>) -> AnyElement {
        let (v, icon, label) = match &act {
            Act::PickAdapter => (
                Btn::Primary,
                "settings",
                L("Choose the adapter", "Выбрать адаптер").to_owned(),
            ),
            Act::RestorePort(port) => (
                Btn::Primary,
                "rotate-ccw",
                format!("{} {port}", L("Go back to port", "Вернуть порт")),
            ),
            Act::RemoveTracker { hashes, all, .. } => (
                Btn::Ghost,
                "trash",
                match (hashes.len(), *all, lang()) {
                    (1, true, _) => L("Remove it", "Убрать").to_owned(),
                    (n, true, Lang::En) => format!("Remove from all {n}"),
                    (n, true, Lang::Ru) => format!("Убрать у всех {n}"),
                    (n, false, Lang::En) => format!("Remove from {n}"),
                    (n, false, Lang::Ru) => format!("Убрать у {n}"),
                },
            ),
            Act::AskAgain(_) => (
                Btn::Ghost,
                "refresh-cw",
                L("Ask again", "Обновить").to_owned(),
            ),
        };
        let some = matches!(act, Act::RemoveTracker { all: false, .. });
        svg_btn(id, v, Size::Sm, icon, label, false, p)
            .when(some, |b| {
                b.tooltip(tip(L(
                    "Where it is the only tracker, it stays",
                    "Где других трекеров нет, он останется",
                )))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.run(act.clone(), cx)))
            .into_any_element()
    }

    fn check(&self, c: Check, last: bool, p: &Palette, cx: &Context<Self>) -> Div {
        let (icon, fg, bg) = match c.state {
            State::Ok if c.key == "protection" => ("shield-check", p.text, p.raise_3),
            State::Ok => ("check", p.text, p.raise_3),
            State::Warn => ("circle-alert", p.amber, p.amber.opacity(0.14)),
            State::Bad => ("x", p.red, p.red.opacity(0.14)),
            State::Idle => ("clock", p.text_3, p.raise_3),
        };
        let key = c.key;
        div()
            .flex()
            .items_start()
            .gap(px(11.))
            .py(px(10.))
            .when(!last, |d| d.border_b_1().border_color(p.line))
            .child(
                div()
                    .mt(px(1.))
                    .size(px(22.))
                    .flex_shrink_0()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(bg)
                    .child(theme::svg_icon(icon, 12., fg)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(theme::fs(13.))
                                    .child(c.title),
                            )
                            .child(
                                div()
                                    .text_size(theme::fs(12.5))
                                    .font_features(theme::tnum())
                                    .whitespace_nowrap()
                                    .text_color(match c.state {
                                        State::Bad => p.red,
                                        State::Idle => p.text_3,
                                        _ => p.text,
                                    })
                                    .child(c.value),
                            ),
                    )
                    .children(c.parts.into_iter().enumerate().map(|(i, part)| {
                        div()
                            .flex()
                            .flex_col()
                            .mt(px(if i == 0 { 2. } else { 8. }))
                            .child(
                                div()
                                    .text_size(theme::fs(12.))
                                    .line_height(theme::fs(17.))
                                    .text_color(p.text_2)
                                    .child(part.text),
                            )
                            .when(!part.acts.is_empty(), |d| {
                                d.child(div().mt(px(6.)).flex().flex_wrap().gap(px(6.)).children(
                                    part.acts.into_iter().enumerate().map(|(n, act)| {
                                        let id = format!("health-{key}-{i}-{n}");
                                        self.act_button(id, act, p, cx)
                                    }),
                                ))
                            })
                    })),
            )
    }
}

fn verdict(v: Verdict, p: &Palette) -> Div {
    let (icon, fg, bg, line) = match v.level {
        Level::Red => ("circle-x", p.red, p.red.opacity(0.12), p.red.opacity(0.34)),
        Level::Amber => (
            "triangle-alert",
            p.amber,
            p.amber.opacity(0.11),
            p.amber.opacity(0.32),
        ),
        Level::Calm => ("circle-check", p.green, p.raise, p.line),
    };
    div()
        .flex()
        .items_start()
        .gap(px(12.))
        .px(px(14.))
        .py(px(12.))
        .rounded(theme::r(12.))
        .bg(bg)
        .border_1()
        .border_color(line)
        .child(
            div()
                .flex_shrink_0()
                .mt(px(1.))
                .child(theme::svg_icon(icon, 20., fg)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme::fs(14.))
                        .line_height(theme::fs(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(v.title),
                )
                .child(
                    div()
                        .mt(px(3.))
                        .text_size(theme::fs(12.5))
                        .line_height(theme::fs(17.5))
                        .text_color(p.text_2)
                        .child(v.text),
                ),
        )
}

// ---- the day -------------------------------------------------------------------------------

/// A row of the day: its name, what it draws, its figure on the right.
fn day_row(name: &str, chart: impl IntoElement, figure: Option<(String, Hsla)>, p: &Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(16.))
        .child(
            div()
                .w(px(with_text(NAME_W)))
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_color(p.text_2)
                .child(name.to_owned()),
        )
        .child(div().flex_1().min_w_0().child(chart))
        .child(
            div()
                .w(px(with_text(FIGURE_W)))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(theme::tnum())
                .children(figure.map(|(text, c)| div().text_color(c).child(text))),
        )
}

const NAME_W: f32 = 72.;
const FIGURE_W: f32 = 72.;

/// A width that holds words, grown as the text is (`theme::fs` grows big sizes less).
fn with_text(w: f32) -> f32 {
    w * theme::fs(12.).as_f32() / 12.
}

/// A tooltip of several lines.
fn lines_tip(lines: Vec<String>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| {
        let lines = lines.clone();
        Tooltip::element(move |_, _| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(lines.iter().map(|l| div().child(l.clone())))
        })
        .build(window, cx)
    }
}

fn sign(s: Sign, p: &Palette) -> Div {
    let c = match s.level {
        Level::Red => p.red,
        Level::Amber => p.amber,
        Level::Calm => p.text_2,
    };
    theme::svg_icon_as(s.icon, 12., c, s.filled)
}

fn marks(d: &Day, p: &Palette) -> Div {
    div()
        .relative()
        .h(px(16.))
        .children(d.signs.iter().enumerate().map(|(i, (x, s, lines))| {
            div()
                .id(SharedString::from(format!("health-sign-{i}")))
                .absolute()
                .top_0()
                .left(relative(*x))
                .ml(px(-8.))
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .child(sign(*s, p))
                .tooltip(lines_tip(lines.clone()))
        }))
}

/// A cell of each hour over the whole row, for its tooltip.
fn hour_cells(row: Row, hours: &[Hour]) -> impl Iterator<Item = AnyElement> {
    hours.iter().enumerate().map(move |(i, h)| {
        div()
            .id(SharedString::from(format!("health-{row:?}-{i}")))
            .absolute()
            .top_0()
            .bottom_0()
            .left(relative(i as f32 / 24.))
            .w(relative(1. / 24.))
            .tooltip(tip(hour_tip(h, row)))
            .into_any_element()
    })
}

/// The adapter: a strip where it worked, red where it went, empty where Air did not run or
/// nothing is known of it.
fn strip(d: &Day, p: &Palette) -> Div {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, _) in d.hours.iter().enumerate().filter(|(_, h)| h.run == Run::Up) {
        match runs.last_mut().filter(|(_, to)| *to == i) {
            Some((_, to)) => *to = i + 1,
            None => runs.push((i, i + 1)),
        }
    }
    let radius = theme::r(3.);
    div()
        .relative()
        .h(px(12.))
        .rounded(radius)
        .bg(p.piece_miss)
        .children(runs.into_iter().map(|(from, to)| {
            // The hour that has only begun is there as far as now.
            let (a, b) = (from as f32 / 24., (to as f32 / 24.).min(d.now_x));
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(a))
                .w(relative(b - a))
                .when(from == 0, |d| d.rounded_l(radius))
                .bg(p.k)
        }))
        .children(hour_cells(Row::Adapter, &d.hours))
        .children(d.gaps.iter().enumerate().map(|(i, (a, b, text))| {
            div()
                .id(SharedString::from(format!("health-gap-{i}")))
                .absolute()
                .top_0()
                .bottom_0()
                // At the very edge it stays inside the strip.
                .left(relative(a.min(0.988)))
                .w(relative((b - a).max(0.)))
                .min_w(px(3.))
                .bg(p.red)
                .tooltip(tip(text.clone()))
        }))
}

/// Columns of 24 hours against the tallest. `value`: None draws nothing (Air did not run, or
/// nobody counted); `alarm`: a zero that is the trouble, told by a red line.
fn bars(
    row: Row,
    d: &Day,
    value: impl Fn(&Hour) -> Option<u64>,
    alarm: impl Fn(&Hour) -> bool,
    c: Hsla,
    p: &Palette,
) -> Div {
    let top = d.hours.iter().filter_map(&value).max().unwrap_or(0).max(1) as f32;
    div()
        .relative()
        .h(px(BARS_H))
        .flex()
        .items_end()
        .gap(px(2.))
        .children(d.hours.iter().map(|h| {
            let col = div().flex_1().rounded_t(px(1.));
            match value(h) {
                None => col,
                Some(0) if alarm(h) => col.h(px(2.)).bg(p.red.opacity(0.6)),
                Some(0) => col.h(px(1.)).bg(p.faint.opacity(0.6)),
                Some(v) => col.h(px((v as f32 / top * BARS_H).max(2.))).bg(c),
            }
        }))
        .children(hour_cells(row, &d.hours))
}

/// How many hours from the left nobody counted: wide enough, the stretch says so.
fn uncounted(d: &Day) -> usize {
    d.hours.iter().take_while(|h| h.air.is_none()).count()
}

fn incoming(d: &Day, p: &Palette) -> Div {
    let none = uncounted(d);
    bars(
        Row::In,
        d,
        |h| h.air.filter(|_| h.run == Run::Up).map(|a| a.incoming),
        |h| h.shut,
        p.text_3,
        p,
    )
    .when(none >= 8, |b| {
        b.child(
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .w(relative(none as f32 / 24.))
                .h_full()
                .flex()
                .items_end()
                .justify_center()
                .border_b_1()
                .border_color(p.line)
                .pb(px(4.))
                .text_size(theme::fs(11.))
                .line_height(theme::fs(14.))
                .text_color(p.text_3)
                .truncate()
                .child(L("not counted yet", "ещё не считали")),
        )
    })
}

/// The hours under the day: every fourth, or every eighth when there is little room.
fn axis(d: &Day, room: f32, p: &Palette) -> Div {
    let step = if room >= with_text(250.) { 4 } else { 8 };
    // The last ones would run into «сейчас».
    let free = room - with_text(80.);
    div()
        .relative()
        .h(theme::fs(14.))
        .text_size(theme::fs(11.))
        .line_height(theme::fs(14.))
        .text_color(p.text_3)
        .font_features(theme::tnum())
        .children(
            (0..24)
                .step_by(step)
                .filter(|i| *i as f32 / 24. * room <= free)
                .filter_map(|i| d.hours.get(i).map(|h| (i, h)))
                .map(|(i, h)| {
                    div()
                        .absolute()
                        .left(relative(i as f32 / 24.))
                        .child(clock(h.at, false))
                }),
        )
        .child(div().absolute().right_0().child(L("now", "сейчас")))
}

fn day(h: &Health, up_since: Option<u64>, now: u64, room: f32, p: &Palette) -> Div {
    let d = &h.day;
    let drops = d.losses as u64;
    let adapter = if drops == 0 {
        (L("steady", "без сбоев").to_owned(), p.text)
    } else {
        (
            format!(
                "{drops} {}",
                plural(drops, ["loss", "losses"], ["сбой", "сбоя", "сбоев"])
            ),
            p.text,
        )
    };
    let up: u64 = d.hours.iter().map(|h| h.up).sum();
    let counted: Vec<u64> = d.hours.iter().filter_map(|h| h.air).map(|a| a.incoming).collect();
    let came = match up_since.filter(|_| h.unreached) {
        Some(t) => Some((format!("0 {} {}", L("since", "с"), since(t, now)), p.red)),
        None => (!counted.is_empty())
            .then(|| (counted.iter().sum::<u64>().to_string(), p.text)),
    };
    let charts = room - with_text(NAME_W + FIGURE_W) - 20.;
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .when(!d.signs.is_empty(), |t| {
            t.child(day_row(L("Events", "События"), marks(d, p), None, p))
        })
        .child(day_row(
            L("Adapter", "Адаптер"),
            strip(d, p),
            Some(adapter),
            p,
        ))
        .child(day_row(
            L("Upload", "Отдача"),
            bars(
                Row::Up,
                d,
                |h| (h.run == Run::Up).then_some(h.up),
                |_| false,
                p.text.opacity(0.86),
                p,
            ),
            Some((bytes(up), p.text)),
            p,
        ))
        .child(day_row(
            L("Incoming", "Входящие"),
            incoming(d, p),
            came,
            p,
        ))
        .child(day_row("", axis(d, charts, p), None, p))
}

fn story(lines: Vec<Line>, now: u64, p: &Palette) -> Div {
    if lines.is_empty() {
        return div()
            .text_size(theme::fs(12.))
            .text_color(p.text_3)
            .child(L(
                "The journal has no losses of the adapter, moved ports or silent trackers.",
                "В журнале нет пропаж адаптера, смен порта и молчащих трекеров.",
            ));
    }
    div().flex().flex_col().children(lines.into_iter().map(|l| {
        div()
            .flex()
            .items_start()
            .gap(px(9.))
            .py(px(6.))
            .border_b_1()
            .border_color(p.line)
            .text_size(theme::fs(12.))
            .line_height(theme::fs(16.))
            .child(
                div()
                    .w(px(16.))
                    .h(theme::fs(16.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(sign(l.sign, p)),
            )
            .child(div().flex_1().min_w_0().child(l.text))
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_features(theme::tnum())
                    .text_color(p.text_3)
                    .child(line_time(l.at, now)),
            )
    }))
}

impl Render for HealthView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let open = self.model.read(cx).health_open;
        self.focus.sync(open, window, cx);
        if open {
            self.poll(cx);
        }
        let Some(at) = self.shown.tick_open(open, window, cx) else {
            return div().into_any_element();
        };
        let now = crate::clock::local().timestamp().max(0) as u64;
        let m = self.model.read(cx);
        let up_since = m.snap.as_deref().and_then(|s| s.air_reach.up_since_unix);
        let health = m.snap.as_deref().map(|s| {
            Health::of(&Input {
                s,
                events: &m.events,
                stats: self.stats.as_ref(),
                needs_adapter: m.needs_adapter(),
                paused: m.backend().session_paused(Some(Kind::Air)),
                now,
            })
        });

        let card = WIDTH.min(window.viewport_size().width.as_f32() - 2. * super::DIALOG_EDGE);
        let right = card - 2. - 2. * 24. - CHECKS_W - COLUMNS_GAP;
        let mut running = Vec::new();
        let body = match health {
            None => div()
                .text_color(p.text_3)
                .child(L("Loading…", "Загружаем…")),
            Some(mut h) => {
                running = std::mem::take(&mut h.running);
                let checks = std::mem::take(&mut h.checks);
                let last = checks.len().saturating_sub(1);
                let lines = std::mem::take(&mut h.story);
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .pb(px(6.))
                    .child(verdict(h.verdict.clone(), &p))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(COLUMNS_GAP))
                            .child(
                                div()
                                    .w(px(CHECKS_W))
                                    .flex_shrink_0()
                                    .flex()
                                    .flex_col()
                                    .children(
                                        checks
                                            .into_iter()
                                            .enumerate()
                                            .map(|(i, c)| self.check(c, i == last, &p, cx)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .pt(px(12.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.))
                                    .child(theme::caps(L("24 hours", "Сутки"), &p))
                                    .child(day(&h, up_since, now, right, &p))
                                    .child(
                                        theme::caps(L("What happened", "Что было"), &p).mt(px(6.)),
                                    )
                                    .child(story(lines, now, &p)),
                            ),
                    )
            }
        };

        let idle = running.is_empty();
        let again = svg_btn(
            "health-again",
            Btn::Ghost,
            Size::Sm,
            "refresh-cw",
            L("Check everything again", "Проверить всё снова"),
            idle,
            &p,
        )
        .tooltip(tip(if idle {
            L(
                "Nothing is being seeded: no tracker to ask",
                "Ничего не раздаётся: спрашивать некого",
            )
        } else {
            L(
                "Asks every tracker of Air again and refreshes the numbers",
                "Заново спрашивает все трекеры Эфира и обновляет числа",
            )
        }))
        .when(!idle, |b| {
            b.on_click(cx.listener(move |this, _, _, cx| {
                let hashes = running.clone();
                this.model
                    .update(cx, |m, cx| trouble::ask_again(m, hashes, cx));
                this.ask(cx);
            }))
        });
        let footer = vec![
            svg_btn(
                "health-journal",
                Btn::Ghost,
                Size::Md,
                "history",
                L("Journal", "Журнал"),
                false,
                &p,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| m.open_events(cx));
            }))
            .into_any_element(),
            svg_btn(
                "health-network",
                Btn::Ghost,
                Size::Md,
                "settings",
                L("Network settings", "Настройки сети"),
                false,
                &p,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| {
                    m.open_settings(true, Some(SettingsSection::Network), cx)
                });
            }))
            .into_any_element(),
            div().flex_1().into_any_element(),
            btn(
                "health-done",
                Btn::Ghost,
                Size::Md,
                None,
                L("Close", "Закрыть"),
                false,
                &p,
            )
            .debug_selector(|| "health-done".into())
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element(),
        ];
        dialog_acting(
            Frame {
                id: "health",
                width: WIDTH,
                title: L(
                    "Health of Air · VPN seeding",
                    "Здоровье Эфира · раздача через VPN",
                )
                .into(),
                sub: None,
                body: body.into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            again.into_any_element(),
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}
