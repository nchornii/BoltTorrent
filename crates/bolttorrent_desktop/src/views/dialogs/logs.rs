//! The app log (components/Logs.tsx): the engine's log lines as they come, with a level filter,
//! a search, a pause of the stream and a copy of what is shown. The lines are in
//! `AppModel::log_lines`; the list sticks to the bottom unless the reader scrolled up.
//!
//! Its first page is the engine's event journal (`AppModel::events`: adapter drops, finished
//! downloads, tracker errors, copies sent), what «Журнал» of the status bar opens: what happened,
//! for anybody, by the day (`logs_events`). Then the log itself, for who looks for a cause
//! (Ctrl+L), with a copy of it for an issue (`logs_report`), and the refused addresses, once there
//! are any (`logs_peers`).
//!
//! In `logs/`: `draw` (the lines, the bar, the journal's entries). Beside it: `logs_events`, `logs_peers`,
//! `logs_report`.

#[cfg(test)]
mod tests;
mod draw;

use crate::theme::{KeyStop as _, Words as _};
use std::{collections::HashSet, rc::Rc};

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    Div, Stateful, AnyElement, AppContext as _, ClipboardItem, Context, Entity, Focusable as _,
    FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{EngineEvent, Kind, LogLevel, LogLine},
    format::{clock, day},
    i18n::{L, Lf},
    model::{AppModel, SettingsSection, ToastAction, ToastTone},
    present::{EventTone, event_icon, event_text, event_tone},
    theme::{self, Palette, glyph},
    views::dialogs::{
        Btn, DialogFocus, Frame, Shown, Size, btn, dialog, glyph_el, scroll_thumb, svg_btn, tip,
    },
};

use super::logs_events::{self, Day, Entry, Sort};

/// What the window's journal shows: all of it but the rows the user cleared
/// (`EngineEvent::hidden`), and without Air's part while Air is off.
fn journal(m: &AppModel) -> Vec<&EngineEvent> {
    let air = m.air_on();
    m.events
        .iter()
        .filter(|e| !e.hidden && (air || (e.scope != Some(Kind::Air) && !e.kind.is_adapter())))
        .collect()
}

/// "12 Dec 15:49" for an event: the day is part of it, the journal spans weeks.
fn event_time(unix: u64) -> String {
    let d = crate::format::local(unix);
    format!("{} {}", day(d.date_naive()), clock(unix, false))
}

/// One line of the copied journal.
fn event_line(e: &EngineEvent) -> String {
    match &e.name {
        Some(n) => format!("{} {n}: {}", event_time(e.at_unix), event_text(e)),
        None => format!("{} {}", event_time(e.at_unix), event_text(e)),
    }
}

const LEVELS: [LogLevel; 5] = [
    LogLevel::Error,
    LogLevel::Warn,
    LogLevel::Info,
    LogLevel::Debug,
    LogLevel::Trace,
];

fn rank(l: LogLevel) -> usize {
    LEVELS.iter().position(|x| *x == l).unwrap_or(0)
}

fn level_name(l: LogLevel) -> &'static str {
    match l {
        LogLevel::Error => L("error", "ошибка"),
        LogLevel::Warn => L("warning", "внимание"),
        LogLevel::Info => L("info", "инфо"),
        LogLevel::Debug => L("debug", "отладка"),
        LogLevel::Trace => L("trace", "трасса"),
    }
}

/// `n` ems of text `size` px tall at the text size in use: the width of a column that has to
/// hold the same text at 100 % and at 125 % (a time, a level, a tab's name).
fn em(size: f32, n: f32) -> gpui_kit::Pixels {
    theme::fs(size) * n
}

/// "15:49:12": the local time of a line.
fn time(ms: u64) -> String {
    clock(ms / 1000, true)
}

/// The lines that pass the level (`min`: index in `LEVELS`) and the search.
pub fn filter<'a>(lines: &'a [LogLine], min: usize, q: &str) -> Vec<&'a LogLine> {
    let needle = q.trim().to_lowercase();
    lines
        .iter()
        .filter(|l| {
            rank(l.level) <= min
                && (needle.is_empty()
                    || l.text.to_lowercase().contains(&needle)
                    || l.target.to_lowercase().contains(&needle))
        })
        .collect()
}

/// The level buttons: what each shows, as an index in `LEVELS` («All» takes trace too).
const SEG_MIN: [usize; 4] = [0, 1, 2, LEVELS.len() - 1];

/// The list of a page in its frame: as tall as about half the window, shorter when the window
/// leaves less room (the dialog's body gives way, the list first).
fn list_frame(
    rows: gpui_kit::Stateful<gpui_kit::Div>,
    scroll: &ScrollHandle,
    window: &Window,
    p: &Palette,
) -> AnyElement {
    div()
        .relative()
        .h(crate::chrome::room(window).height * 0.52)
        .flex_shrink(1.)
        .min_h(px(120.))
        .col()
        .rounded(theme::r(8.))
        .border_1()
        .border_color(p.line)
        .bg(p.bg)
        .overflow_hidden()
        .child(rows.flex_1().min_h_0())
        .children(scroll_thumb(scroll, p.line_2))
        .child(super::round_corners(
            theme::r(8.),
            1.,
            Some(p.line),
            p.surface,
        ))
        .into_any_element()
}

pub struct LogsView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    presence: Shown<()>,
    /// Index in `LEVELS` of the least important level shown: ERROR, WARN, INFO or TRACE (all,
    /// `SEG_MIN`).
    min: usize,
    query: Option<Entity<InputState>>,
    q: String,
    _sub: Option<Subscription>,
    /// The lines when the stream was paused; None while it runs.
    frozen: Option<Vec<LogLine>>,
    scroll: ScrollHandle,
    /// How many lines the last frame showed, and whether it sat at the bottom.
    shown: usize,
    at_bottom: bool,
    /// The event journal is on screen instead of the log.
    events: bool,
    events_scroll: ScrollHandle,
    /// The event picked over the chart (`AppModel::events_focus`): its row is lit, and scrolled
    /// to once (`events_to`).
    events_mark: Option<EngineEvent>,
    events_to: bool,
    /// Which events are shown.
    sort: Sort,
    /// The lines of several events that are unfolded, by `Entry::key`.
    unfolded: HashSet<u64>,
    /// How many of the newest lines of the journal are drawn.
    events_limit: usize,
    /// The refused banned addresses are on screen (`logs_peers`).
    peers: bool,
    /// How many of the newest matching lines are drawn: the log keeps 2000, and drawing all
    /// of them on every snapshot cost more than the rest of the window.
    limit: usize,
}

/// The newest lines drawn at first, and how many more each «Show earlier» adds.
const LOG_PAGE: usize = 300;

/// The colour and the sign of an event, here and in the journal beside the list.
pub(crate) fn event_sign(e: &EngineEvent, p: &Palette) -> (Hsla, &'static str) {
    let c = match event_tone(e) {
        EventTone::Red => p.red,
        EventTone::Amber => p.amber,
        EventTone::Green => p.green,
        EventTone::Blue => p.blue,
        EventTone::Gray => p.text_3,
    };
    (c, event_icon(e.kind))
}

impl LogsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            presence: Shown::default(),
            min: 2,
            query: None,
            q: String::new(),
            _sub: None,
            frozen: None,
            scroll: ScrollHandle::new(),
            shown: 0,
            at_bottom: true,
            events: false,
            events_scroll: ScrollHandle::new(),
            events_mark: None,
            events_to: false,
            sort: Sort::All,
            unfolded: HashSet::new(),
            events_limit: LOG_PAGE,
            peers: false,
            limit: LOG_PAGE,
        }
    }

    fn ensure_query(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(q) = &self.query {
            return q.clone();
        }
        let q = cx.new(|cx| InputState::new(window, cx).placeholder(L("Search", "Найти")));
        self._sub = Some(cx.subscribe(&q, |this, q, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.q = q.read(cx).value().to_string();
                cx.notify();
            }
        }));
        self.query = Some(q.clone());
        q
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_logs(false, cx));
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let text = {
            let m = self.model.read(cx);
            if self.peers {
                let lines = self.frozen.as_deref().unwrap_or(&m.log_lines);
                super::logs_peers::banned(lines, &self.q)
                    .iter()
                    .map(|b| format!("{} {} {}", time(b.at_ms), b.ip, b.why))
                    .collect::<Vec<_>>()
                    .join("\n")
            } else if self.events {
                logs_events::filter(&journal(m), self.sort, &self.q)
                    .iter()
                    .map(|e| event_line(e))
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                let lines = self.frozen.as_deref().unwrap_or(&m.log_lines);
                filter(lines, self.min, &self.q)
                    .iter()
                    .map(|l| {
                        format!(
                            "{} {} {}: {}",
                            time(l.at_ms),
                            l.level.as_str(),
                            l.target,
                            l.text
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.model.update(cx, |m, cx| {
            m.say(L("Log copied", "Журнал скопирован"), ToastTone::Ok, cx);
        });
    }

    /// The log for an issue on GitHub, without what is somebody's own (`logs_report`).
    fn copy_report(&mut self, cx: &mut Context<Self>) {
        let text = {
            let m = self.model.read(cx);
            super::logs_report::report(m, self.frozen.as_deref().unwrap_or(&m.log_lines))
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.model.update(cx, |m, cx| {
            let open = ToastAction::new(L("Open GitHub", "Открыть GitHub"), |_, cx| {
                cx.open_url(&format!("{}/issues/new", bolttorrent_services::update::REPOSITORY));
            });
            m.toast(
                L(
                    "Copied: paste it into your report on GitHub",
                    "Скопировано: вставьте в сообщение об ошибке на GitHub",
                ),
                ToastTone::Ok,
                Some(10),
                Some(open),
                cx,
            );
        });
    }

    /// Puts words into the search box.
    fn search(&mut self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.q = words.to_owned();
        if let Some(q) = &self.query {
            q.update(cx, |s, cx| s.set_value(words.to_owned(), window, cx));
        }
        self.events_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        cx.notify();
    }

    /// Shows every level and clears the search: the action of an empty filter.
    fn show_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sort = Sort::All;
        // «All»: the last of the four level buttons.
        self.min = SEG_MIN[3];
        self.q.clear();
        if let Some(q) = &self.query {
            q.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }
}

/// The lines on screen: the frozen ones while the stream is paused.
fn lines_now<'a>(this: &'a LogsView, cx: &'a gpui_kit::App) -> &'a [LogLine] {
    this.frozen
        .as_deref()
        .unwrap_or(&this.model.read(cx).log_lines)
}

impl LogsView {
    /// «Очистить»: a quiet word beside the number of entries. It asks first (`session_ctl::ask`).
    fn clear_button(&self, ids: Vec<u64>, whole: bool, p: &Palette) -> AnyElement {
        use crate::views::session_ctl::{Confirm, ask};
        let (label, question) = if whole {
            (
                L("Clear all…", "Очистить всё…"),
                L("Clear the event log?", "Очистить журнал событий?"),
            )
        } else {
            (
                L("Clear matches…", "Убрать найденные…"),
                L("Clear all matching events?", "Убрать все найденные события?"),
            )
        };
        let model = self.model.clone();
        btn("events-clear-all", Btn::Quiet, Size::Sm, None, label, false, p)
            .on_click(move |_, _, cx| {
                let ids = ids.clone();
                model.update(cx, |m, cx| {
                    let question = Confirm {
                        title: question.into(),
                        about: None,
                        text: L(
                            "The entries leave the logs but are not deleted: the charts, Health and Awards go on counting them.",
                            "Записи уйдут из журналов, но не удалятся: графики, «Здоровье» и «Награды» по-прежнему их учитывают.",
                        )
                        .into(),
                        ok: L("Clear", "Очистить").into(),
                        danger: true,
                        other: None,
                        run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                            m.hide_events(ids.clone(), cx)
                        }),
                    };
                    ask(m, question, cx);
                });
            })
            .into_any_element()
    }
}

/// What an empty list says, in its middle: what belongs there, one line on it, and what to do.
fn empty_note(
    title: &'static str,
    line: &'static str,
    action: Option<AnyElement>,
    p: &Palette,
) -> gpui_kit::Div {
    div()
        .h_full()
        .col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(24.))
        .font_family(theme::font_text())
        .text_center()
        .child(
            div()
                .text(14., 20.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(title),
        )
        .child(
            div()
                .max_w(px(460.))
                .text(12.5, 18.)
                .text_color(p.text_2)
                .child(line),
        )
        .children(action.map(|a| div().mt(px(6.)).child(a)))
}

/// One button of `.seg.seg-sm`.
fn seg(
    id: &'static str,
    label: &'static str,
    on: bool,
    p: &Palette,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let hover = p.text;
    div()
        .id(id)
        .middle()
        .px(px(10.))
        .py(px(3.))
        .rounded(theme::r(6.))
        .text(12., 18.)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .key_stop()
        .map(|this| {
            if on {
                let this = this.text_color(p.text);
                if p.dark {
                    this.bg(p.raise_3)
                } else {
                    this.bg(gpui_kit::white())
                }
            } else {
                let press = p.raise_3.opacity(0.6);
                this.text_color(p.text_2)
                    .hover(move |s| s.text_color(hover))
                    .active(move |s| s.text_color(hover).bg(press))
            }
        })
        .child(label)
}

fn level_color(l: LogLevel, p: &Palette) -> Hsla {
    match l {
        LogLevel::Error => p.red,
        LogLevel::Warn => p.amber,
        LogLevel::Info => p.blue_text,
        LogLevel::Debug | LogLevel::Trace => p.text_3,
    }
}

impl Render for LogsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("logs");
        let p = theme::colors(cx);
        let open = self.model.read(cx).logs_open;
        let opened = self.focus.sync(open, window, cx);
        let query = self.ensure_query(window, cx);
        // A paused stream stays paused until the dialog has gone.
        let Some(at) = self.presence.tick_open(open, window, cx) else {
            self.frozen = None;
            return div().into_any_element();
        };
        if opened {
            self.at_bottom = true;
            self.shown = 0;
            self.events = false;
            self.peers = false;
            self.limit = LOG_PAGE;
            self.events_limit = LOG_PAGE;
            self.sort = Sort::All;
            self.unfolded.clear();
            self.events_mark = None;
        }
        // "Events" from a menu, the palette or Ctrl+Shift+E: the journal page, once.
        if self.model.read(cx).logs_events {
            self.model.update(cx, |m, _| m.logs_events = false);
            self.events = true;
            self.peers = false;
        }
        // A mark over the chart: the journal at its event, lit, with nothing filtered out.
        if self.model.read(cx).events_focus.is_some() {
            self.events_mark = self.model.update(cx, |m, _| m.events_focus.take());
            self.events = true;
            self.peers = false;
            self.events_to = true;
            self.sort = Sort::All;
            if !self.q.is_empty() {
                self.q.clear();
                query.update(cx, |s, cx| s.set_value("", window, cx));
            }
        }
        if self.model.read(cx).win.logs_peers {
            self.model.update(cx, |m, _| m.win.logs_peers = false);
            self.events = false;
            self.peers = true;
        }
        let m = self.model.read(cx);
        let air_on = m.air_on();
        let journal = journal(m);
        let (days, events_ids) = if self.events {
            let found = logs_events::filter(&journal, self.sort, &self.q);
            (logs_events::days(&found), found.iter().map(|e| e.id).collect())
        } else {
            (Vec::new(), Vec::new())
        };
        let events_total = journal.len();
        let lines = self.frozen.as_deref().unwrap_or(&m.log_lines);
        let total = lines.len();
        let shown = filter(lines, self.min, &self.q);
        let n = shown.len();

        // Stick to the bottom unless the reader scrolled up (more than 80 px from the end).
        let off = self.scroll.offset().y.as_f32();
        let max = self.scroll.max_offset().y.as_f32();
        if n != self.shown {
            if self.at_bottom || opened {
                self.scroll.scroll_to_bottom();
            }
            self.shown = n;
        } else {
            self.at_bottom = max + off < 80.;
        }

        let rows = self.log_rows(&shown, total, &p, cx);

        let events = self.events;
        let peers = self.peers;
        // The level buttons and the pause belong to the log itself.
        let log_page = !events && !peers;
        let banned = super::logs_peers::banned(lines_now(self, cx), &self.q);
        let refused = peers || !banned.is_empty() || super::logs_peers::any(lines_now(self, cx));
        let bar = self.bar(&query, refused, &p, window, cx);

        let (n, total) = if peers {
            (
                banned.len(),
                super::logs_peers::banned(lines_now(self, cx), "").len(),
            )
        } else if events {
            (events_ids.len(), events_total)
        } else {
            (n, total)
        };
        let all = crate::i18n::count(
            total as u64,
            ["entry", "entries"],
            ["запись", "записи", "записей"],
        );
        let sum: SharedString = if n == total {
            all
        } else {
            Lf!("{n} of {entries}", "{n} из {total}", entries = all)
        }
        .into();
        let mut footer = vec![
            div()
                .text_size(theme::fs(13.))
                .text_color(p.text_2)
                .whitespace_nowrap()
                .child(sum)
                .into_any_element(),
            div().flex_1().into_any_element(),
            btn(
                "logs-copy",
                Btn::Ghost,
                Size::Md,
                Some(glyph::COPY),
                L("Copy", "Скопировать"),
                false,
                &p,
            )
            .on_click(cx.listener(|this, _, _, cx| this.copy(cx)))
            .into_any_element(),
        ];

        if log_page && total > 0 {
            let report = svg_btn(
                "logs-report",
                Btn::Ghost,
                Size::Md,
                "file-text",
                L("Copy for a report", "Скопировать для отчёта"),
                false,
                &p,
            )
            .tooltip(tip(L(
                "The version, your system and the last 200 lines, ready for GitHub, without names of torrents, addresses or folders",
                "Версия, система и последние 200 строк для GitHub, без названий раздач, адресов и папок",
            )))
            .on_click(cx.listener(|this, _, _, cx| this.copy_report(cx)));
            footer.insert(3, report.into_any_element());
        }
        if events && !events_ids.is_empty() {
            let whole = self.q.trim().is_empty() && self.sort == Sort::All;
            // The rows shown now: one that comes while the question is open stays.
            footer.insert(1, self.clear_button(events_ids, whole, &p));
        }

        let list = if peers {
            self.render_peers(&banned, total == 0, window, &p)
        } else if events {
            let empty = days.is_empty().then(|| {
                if events_total == 0 {
                    empty_note(
                        L("No events yet", "Событий пока нет"),
                        if air_on {
                            L(
                                "Adapter drops, finished downloads, tracker errors and copies sent show up here.",
                                "Здесь появятся пропажи адаптера, готовые загрузки, ошибки трекеров и отданные копии.",
                            )
                        } else {
                            L(
                                "Finished downloads, tracker errors and copies sent show up here.",
                                "Здесь появятся готовые загрузки, ошибки трекеров и отданные копии.",
                            )
                        },
                        None,
                        &p,
                    )
                } else {
                    empty_note(
                        L("No events match", "Ничего не подходит"),
                        L(
                            "Try another word or another kind.",
                            "Попробуйте другое слово или другой вид записей.",
                        ),
                        Some(
                            btn(
                                "events-all",
                                Btn::Ghost,
                                Size::Sm,
                                None,
                                L("Show everything", "Показать всё"),
                                false,
                                &p,
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.show_all(window, cx)),
                            )
                            .into_any_element(),
                        ),
                        &p,
                    )
                }
                .into_any_element()
            });
            self.render_events(&days, air_on, empty, window, &p, cx)
        } else {
            list_frame(rows, &self.scroll, window, &p)
        };
        // The body gives way to a short window or bigger text by itself (the list first), so
        // the dialog never scrolls a second time around the list.
        let body = div()
            .flex_shrink(1.)
            .min_h_0()
            .col()
            .px(px(24.))
            .py(px(8.))
            .child(bar)
            .child(list);
        dialog(
            Frame {
                id: "logs",
                width: super::TABLE_W,
                title: L("Log", "Журнал").into(),
                sub: Some(
                    if peers {
                        L(
                            "Banned addresses the engine refused, each at most once an hour.",
                            "Запрещённые адреса, которым движок отказал; каждый не чаще раза в час.",
                        )
                    } else if events {
                        if air_on {
                            L(
                                "What happened to the VPN adapter and the torrents. Click an entry to see its torrent.",
                                "Что происходило с адаптером VPN и раздачами. Щёлкните запись, чтобы открыть раздачу.",
                            )
                        } else {
                            L(
                                "What happened to the torrents. Click an entry to see its torrent.",
                                "Что происходило с раздачами. Щёлкните запись, чтобы открыть раздачу.",
                            )
                        }
                    } else {
                        L(
                            "Engine messages, live. Set the detail level in Settings → Advanced.",
                            "Сообщения движка вживую. Подробность меняется в настройках, раздел «Дополнительно».",
                        )
                    }
                    .into(),
                ),
                body: body.into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: true,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}
