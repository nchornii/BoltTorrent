//! The Log tab (issue #37): the torrent's story as before («Highlights», `journal.rs`), and next
//! to it everything its session wrote down: announces and answers, DHT searches, peers coming and
//! going and why, bans, bad pieces, checks, moves. The same list shows one peer alone, opened from
//! the Peers tab or by its address in the list.
//!
//! The engine keeps the lines (`bolttorrent_core::JournalLine`, bounded there); this view asks for
//! the new ones once a second, and only while it is on screen. The newest line is at the bottom
//! and stays in sight, unless the reader scrolled up: then nothing moves, and a button tells how
//! many lines have come.

mod words;

use std::{
    collections::BTreeSet,
    sync::Arc,
    time::Duration,
};

use chrono::NaiveDate;
use gpui_kit::{
    AnyElement, AsyncApp, ClickEvent, ClipboardItem, Context, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _,
    Task, WeakEntity, Window, anchored, deferred, div, point, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Backend, EventKind, JournalEvent, JournalLevel, JournalLine, JournalTopic, LogEvent, Torrent},
    format::{clock, local},
    i18n::{L, count},
    model::{DetailsTab, ToastTone},
    theme::{self, KeyStop as _, Palette, glyph},
    views::{
        list::viewport::{Lines, line_key},
        tablo::text_width,
    },
};

use super::{
    DetailsView, Popup, l2,
    ui::{self, Variant},
    unix_now, wait_shown,
};

/// How often the open list asks for new lines.
const ASK_EVERY: Duration = Duration::from_millis(1000);
/// The most lines the window holds; the engine keeps fewer of one torrent, so only a list left
/// open for long comes to it.
const MOST: usize = 2000;
/// This near the bottom (px) the list counts as standing at its newest line.
const NEAR_END: f32 = 40.;

/// Which lines are shown, by how much they matter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Everything,
    /// Without what happens all the time (`JournalLevel::Debug`).
    NoDetails,
    Problems,
    Errors,
}

impl Show {
    const ALL: [Show; 4] = [Show::Everything, Show::NoDetails, Show::Problems, Show::Errors];

    fn label(self) -> &'static str {
        match self {
            Show::Everything => L("Everything", "Всё"),
            Show::NoDetails => L("No minor events", "Без мелочей"),
            Show::Problems => L("Problems", "Неполадки"),
            Show::Errors => L("Errors", "Ошибки"),
        }
    }

    fn passes(self, l: JournalLevel) -> bool {
        match self {
            Show::Everything => true,
            Show::NoDetails => l != JournalLevel::Debug,
            Show::Problems => matches!(l, JournalLevel::Error | JournalLevel::Warning),
            Show::Errors => l == JournalLevel::Error,
        }
    }
}

/// The peer whose lines alone are shown.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OfPeer {
    /// As the Peers tab has it: `ip:port`, or an I2P address.
    addr: String,
    /// Every connection of its address: one that comes in has a new port each time.
    any_port: bool,
    show: Show,
}

impl OfPeer {
    /// The address without the port; None for I2P, which has none.
    fn ip(&self) -> Option<&str> {
        let (ip, _) = self.addr.rsplit_once(':')?;
        Some(ip.trim_start_matches('[').trim_end_matches(']'))
    }

    fn query(&self) -> String {
        match self.ip().filter(|_| self.any_port) {
            Some(ip) => ip.to_owned(),
            None => self.addr.clone(),
        }
    }
}

struct Menu {
    at: Point<Pixels>,
    /// The peer of the line it opened on.
    peer: Option<String>,
    focus: FocusHandle,
    focused: std::cell::Cell<bool>,
}

pub(super) struct Log {
    /// The whole log is on screen and not the highlights. It stays from torrent to torrent, as
    /// `show` does.
    full: bool,
    show: Show,
    peer: Option<OfPeer>,
    /// What the engine has told, oldest first; None before its first answer.
    lines: Option<Vec<JournalLine>>,
    rows: Lines,
    focus: FocusHandle,
    /// The lines picked, by id, and the one a Shift+click reaches from.
    picked: BTreeSet<u64>,
    anchor: Option<u64>,
    menu: Option<Menu>,
    /// The newest line stays in sight.
    follow: bool,
    /// Where the list stood when it was last drawn, and the newest line then in sight.
    offset: f32,
    seen: u64,
}

impl Log {
    pub fn new(focus: FocusHandle) -> Self {
        Self {
            full: false,
            show: Show::NoDetails,
            peer: None,
            lines: None,
            rows: Lines::default(),
            focus,
            picked: BTreeSet::new(),
            anchor: None,
            menu: None,
            follow: true,
            offset: 0.,
            seen: 0,
        }
    }

    /// Another torrent, or the tab was left: its lines and its peer go.
    pub fn forget(&mut self) {
        self.peer = None;
        self.clear();
    }

    /// The lines are of another question now.
    fn clear(&mut self) {
        self.lines = None;
        self.rows = Lines::default();
        self.picked.clear();
        self.anchor = None;
        self.menu = None;
        self.show_newest();
    }

    /// The highlights are not what the tab shows.
    pub fn open(&self) -> bool {
        self.full || self.peer.is_some()
    }

    fn show(&self) -> Show {
        self.peer.as_ref().map_or(self.show, |p| p.show)
    }

    fn set_show(&mut self, show: Show) {
        match &mut self.peer {
            Some(p) => p.show = show,
            None => self.show = show,
        }
        self.picked.clear();
        self.anchor = None;
        self.show_newest();
    }

    fn show_newest(&mut self) {
        self.follow = true;
        self.offset = 0.;
    }

    /// The lines the filter passes, oldest first.
    fn shown(&self) -> impl DoubleEndedIterator<Item = &JournalLine> {
        let show = self.show();
        self.lines
            .iter()
            .flatten()
            .filter(move |l| show.passes(l.level))
    }

    /// New lines at the end; whether there were any.
    fn got(&mut self, new: Vec<JournalLine>) -> bool {
        let first = self.lines.is_none();
        let lines = self.lines.get_or_insert_default();
        let any = !new.is_empty();
        lines.extend(new);
        if lines.len() > MOST {
            lines.drain(..lines.len() - MOST);
            let oldest = lines[0].id;
            self.picked.retain(|id| *id >= oldest);
        }
        first || any
    }

    /// A click on line `id`: that one alone, with Ctrl one more or one less, with Shift all from
    /// the last one clicked.
    fn pick(&mut self, id: u64, more: bool, reach: bool) {
        if let Some(from) = self.anchor.filter(|_| reach) {
            let (a, b) = (from.min(id), from.max(id));
            let span: Vec<u64> = self.shown().map(|l| l.id).filter(|i| (a..=b).contains(i)).collect();
            if !more {
                self.picked.clear();
            }
            self.picked.extend(span);
            return;
        }
        if more {
            if !self.picked.remove(&id) {
                self.picked.insert(id);
            }
        } else if self.picked.len() == 1 && self.picked.contains(&id) {
            self.picked.clear();
        } else {
            self.picked = [id].into();
        }
        self.anchor = Some(id);
    }

    /// The picked lines as text, or all that are shown when none is.
    fn text(&self) -> (usize, String) {
        let lines: Vec<String> = self
            .shown()
            .filter(|l| self.picked.is_empty() || self.picked.contains(&l.id))
            .map(line_text)
            .collect();
        (lines.len(), lines.join("\n"))
    }
}

/// "2026-12-21 15:49:12  94.23.1.5:51413  Connected: incoming, uTP".
fn line_text(l: &JournalLine) -> String {
    let at = local(l.at_ms / 1000).format("%Y-%m-%d %H:%M:%S");
    match &l.peer {
        Some(peer) => format!("{at}  {peer}  {}", words::text(&l.event)),
        None => format!("{at}  {}", words::text(&l.event)),
    }
}

/// A row of the list: a line, by its place among the shown ones, or the day the next ones are of.
enum Row {
    Day(NaiveDate),
    Line(usize),
}

fn rows(shown: &[&JournalLine]) -> Vec<Row> {
    let mut out = Vec::with_capacity(shown.len() + 2);
    let mut day = None;
    for (i, l) in shown.iter().enumerate() {
        let d = local(l.at_ms / 1000).date_naive();
        if day != Some(d) {
            day = Some(d);
            out.push(Row::Day(d));
        }
        out.push(Row::Line(i));
    }
    out
}

fn icon(l: &JournalLine) -> &'static str {
    match &l.event {
        LogEvent::Session(e) => match e {
            JournalEvent::TrackerFailed { .. } => "server-off",
            JournalEvent::PeerConnected { .. } => "log-in",
            JournalEvent::PeerLeft { .. } => "log-out",
            JournalEvent::PeerNotReached { .. } => "user-x",
            JournalEvent::Started => "circle-play",
            JournalEvent::Stopped { .. } => "circle-stop",
            JournalEvent::FilesChecked { .. } => "file-check",
            JournalEvent::FilesMoved { .. } => "folder-input",
            e => match e.topic() {
                JournalTopic::Tracker => "server",
                JournalTopic::Dht => "atom",
                JournalTopic::Peer => "user",
                JournalTopic::Ban => "ban",
                JournalTopic::Piece => "puzzle",
                JournalTopic::Torrent => "info",
            },
        },
        LogEvent::Engine(kind, _) => match EventKind::from(*kind) {
            EventKind::AdapterLost => "unplug",
            EventKind::AdapterBack => "plug",
            EventKind::TrackerError => "server-off",
            EventKind::CheckDone => "file-check",
            EventKind::DownloadDone => "package-check",
            EventKind::Upload => "upload",
            EventKind::Copies | EventKind::FirstCopy => "flag",
            EventKind::RatioReached => "medal",
            EventKind::Added => "circle-plus",
            EventKind::Removed => "circle-x",
            EventKind::TorrentError | EventKind::SessionError => "circle-alert",
            EventKind::PortFallback => "info",
        },
    }
}

impl DetailsView {
    // ---- what is shown -----------------------------------------------------------------------

    /// The log of one peer, wherever the details are.
    pub(super) fn open_peer_log(&mut self, addr: String, cx: &mut Context<Self>) {
        self.log.clear();
        self.log.peer = Some(OfPeer {
            addr,
            any_port: false,
            show: Show::Everything,
        });
        if self.tab == DetailsTab::Journal {
            self.log_again(cx);
        } else {
            self.turn_to(DetailsTab::Journal, cx);
        }
    }

    /// The tab shows something else than before: the loads start over, at the newest line.
    fn log_again(&mut self, cx: &mut Context<Self>) {
        self.popup = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.restart(cx);
        cx.notify();
    }

    fn set_log_full(&mut self, full: bool, cx: &mut Context<Self>) {
        self.log.forget();
        self.log.full = full;
        self.log_again(cx);
    }

    /// Asks for the new lines while the list is on screen.
    pub(super) fn poll_log(
        &mut self,
        hash: String,
        b: Arc<dyn Backend>,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        if !self.log.open() {
            return None;
        }
        let peer = self.log.peer.as_ref().map(OfPeer::query);
        Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                if !wait_shown(&this, cx).await {
                    break;
                }
                let last = |this: &mut Self, _: &mut Context<Self>| {
                    this.log.lines.as_ref().and_then(|l| l.last()).map(|l| l.id)
                };
                let Ok(after) = this.update(cx, last) else {
                    break;
                };
                let new = b.torrent_log(&hash, peer.clone(), after).await;
                let ok = this.update(cx, |this, cx| {
                    if this.log.got(new.unwrap_or_default()) {
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
                cx.background_executor().timer(ASK_EVERY).await;
            }
        }))
    }

    // ---- copying -----------------------------------------------------------------------------

    fn copy_log(&mut self, cx: &mut Context<Self>) {
        let (n, text) = self.log.text();
        self.log.menu = None;
        if n == 0 {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let said = l2(
            format!("Copied {}", count(n as u64, ["line", "lines"], ["", "", ""])),
            format!("Скопировано: {}", count(n as u64, ["", ""], ["строка", "строки", "строк"])),
        );
        self.model.update(cx, |m, cx| m.toast(said, ToastTone::Ok, None, None, cx));
        cx.notify();
    }

    fn copy_whole_log(&mut self, cx: &mut Context<Self>) {
        self.log.picked.clear();
        self.copy_log(cx);
    }

    fn log_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        match k.key.as_str() {
            "c" if k.modifiers.secondary(cx) => self.copy_log(cx),
            "a" if k.modifiers.secondary(cx) => {
                self.log.picked = self.log.shown().map(|l| l.id).collect();
                cx.notify();
            }
            "end" => {
                self.log.show_newest();
                cx.notify();
            }
            "home" => {
                self.log.follow = false;
                self.scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            }
            "f10" if k.modifiers.shift && !self.log.picked.is_empty() => {
                let b = self.scroll.bounds();
                self.open_log_menu(point(b.left() + px(40.), b.top() + px(40.)), None, cx);
            }
            "escape" if self.esc_log(window, cx) => {}
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Esc: the menu closes, then the picked lines are let go. False when there was neither.
    fn esc_log(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.log.menu.take().is_some() {
            window.focus(&self.log.focus, cx);
        } else if self.tab == DetailsTab::Journal
            && self.log.focus.is_focused(window)
            && !self.log.picked.is_empty()
        {
            self.log.picked.clear();
            self.log.anchor = None;
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn open_log_menu(&mut self, at: Point<Pixels>, peer: Option<String>, cx: &mut Context<Self>) {
        self.log.menu = Some(Menu {
            at,
            peer,
            focus: cx.focus_handle(),
            focused: std::cell::Cell::new(false),
        });
        cx.notify();
    }

    // ---- drawing -----------------------------------------------------------------------------

    /// The bar over the tab, above what scrolls: the two views, what is shown, copying; over one
    /// peer's log its address and the way back.
    pub(super) fn log_head(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.tab != DetailsTab::Journal {
            return None;
        }
        let bar = div()
            .id("log-head")
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .px(px(16.))
            .pt(px(10.))
            .pb(px(8.));
        let bar = match self.log.peer.clone() {
            Some(of) => bar
                .child(
                    ui::button(
                        "log-back",
                        Variant::Ghost,
                        true,
                        Some(glyph::BACK),
                        L("Full log", "Весь журнал"),
                        false,
                        p,
                    )
                    .debug_selector(|| "log-back".into())
                    .on_click(cx.listener(|this, _, _, cx| this.set_log_full(true, cx))),
                )
                .child(peer_name(&of, p)),
            None => {
                let full = self.log.full;
                let mut seg = ui::seg(p).flex_shrink_0();
                for (id, label, on, help) in [
                    (
                        "log-highlights",
                        L("Highlights", "Главное"),
                        !full,
                        L(
                            "Milestones, uploads and problems by day",
                            "Вехи, отдача и неполадки по дням",
                        ),
                    ),
                    (
                        "log-full",
                        L("Full log", "Весь журнал"),
                        full,
                        L(
                            "Every tracker, DHT and peer event since BoltTorrent started. It is not kept after BoltTorrent quits.",
                            "Все события трекеров, DHT и пиров с запуска BoltTorrent. После выхода из программы он не сохраняется.",
                        ),
                    ),
                ] {
                    let to = id == "log-full";
                    seg = seg.child(
                        ui::seg_button(id, label, on, p)
                            .debug_selector(move || id.to_owned())
                            .tooltip(ui::tip(help))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.log.full != to {
                                    this.set_log_full(to, cx)
                                }
                            })),
                    );
                }
                bar.child(seg)
            }
        };
        if !self.log.open() {
            return Some(bar.into_any_element());
        }
        let show = self.log.show();
        let choices = Show::ALL
            .iter()
            .map(|s| (s.label().to_owned(), *s == show))
            .collect();
        // As narrow as the longest choice: the bar then keeps to one line in Tablo's panel. Around
        // the words: the select's sides and border, the gap and the arrow (`ui::select_box`).
        let words = Show::ALL.iter().map(|s| {
            text_width(window, s.label(), theme::fs(13.), FontWeight::SEMIBOLD)
        });
        let width = words.fold(0., f32::max).ceil() + 39.;
        let select = self.select_with_popup(
            "log-show",
            show.label(),
            false,
            false,
            width,
            Popup::LogShow,
            choices,
            std::rc::Rc::new(|this: &mut Self, i, cx: &mut Context<Self>| {
                this.log.set_show(Show::ALL[i]);
                cx.notify();
            }),
            window,
            p,
            cx,
        );
        let copy = match self.log.picked.len() {
            0 => L("Copy all these lines", "Скопировать все эти строки").to_owned(),
            n => l2(
                format!("Copy {}", count(n as u64, ["line", "lines"], ["", "", ""])),
                format!("Скопировать {}", count(n as u64, ["", ""], ["строку", "строки", "строк"])),
            ),
        };
        Some(
            bar.border_b_1()
                .border_color(p.line)
                // They go to the next line together: a peer's address then has the first to itself.
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(select)
                        .children(self.any_port(p, cx)),
                )
                .child(
                    ui::icon_button("log-copy", glyph::COPY, false, &copy, p)
                        .ml_auto()
                        .debug_selector(|| "log-copy".into())
                        .on_click(cx.listener(|this, _, _, cx| this.copy_log(cx))),
                )
                .into_any_element(),
        )
    }

    /// Whether the peer's connections from other ports count too.
    fn any_port(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let of = self.log.peer.as_ref()?;
        of.ip()?;
        Some(
            div()
                .id("log-any-port")
                .debug_selector(|| "log-any-port".into())
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(6.))
                .pl(px(4.))
                .text_size(theme::fs(12.))
                .text_color(p.text_2)
                .cursor_pointer()
                .key_stop()
                .child(ui::check_box(of.any_port, false, p))
                .child(L("any port", "любой порт"))
                .tooltip(ui::tip(L(
                    "Every connection of this address. A peer that connects to us comes from a new port each time.",
                    "Все соединения этого адреса. Пир, который подключается к нам сам, каждый раз приходит с нового порта.",
                )))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(of) = &mut this.log.peer {
                        of.any_port = !of.any_port;
                    }
                    this.log.clear();
                    this.log_again(cx);
                }))
                .into_any_element(),
        )
    }

    /// What the tab shows under its bar: the highlights, or the lines.
    pub(super) fn render_log(
        &mut self,
        t: &Torrent,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // An event picked over the chart is one of the highlights.
        let picked = |(h, _): &(String, _)| *h == t.info_hash;
        if self.log.open() && self.model.read(cx).journal_focus.as_ref().is_some_and(picked) {
            self.log.forget();
            self.log.full = false;
            self.poll = None;
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        if !self.log.open() {
            return div()
                .max_w(px(640.))
                .child(self.render_journal(t, p, cx))
                .into_any_element();
        }
        // The reader went up: the list stays there. Back at the end, it follows again.
        let (at, end) = (
            -self.scroll.offset().y.as_f32(),
            self.scroll.max_offset().y.as_f32(),
        );
        if at + 1. < self.log.offset || end - at < NEAR_END {
            self.log.follow = end - at < NEAR_END;
        }
        self.log.offset = at;

        let log = &self.log;
        let Some(all) = &log.lines else {
            return div().into_any_element();
        };
        let shown: Vec<&JournalLine> = log.shown().collect();
        if shown.is_empty() {
            return self.log_empty(all.is_empty(), p, cx);
        }
        let list = rows(&shown);
        let key = |i: usize| match list[i] {
            Row::Day(d) => line_key(("day", d)),
            Row::Line(n) => line_key(shown[n].id),
        };
        let part = log.rows.part(&self.scroll, list.len(), 24., key, None, window);
        let today = local(unix_now()).date_naive();
        let drawn = part
            .range
            .clone()
            .map(|i| {
                let row = match &list[i] {
                    Row::Day(d) => day_row(super::journal::day_title(*d, today), i > 0, p),
                    Row::Line(n) => self.log_row(shown[*n], p, cx),
                };
                (key(i), row)
            })
            .collect();
        let view = cx.entity_id();
        let body = log.rows.list(part, drawn, &self.scroll, view);
        let last = shown.last().map_or(0, |l| l.id);
        let focus = log.focus.clone();
        if self.log.follow {
            self.log.seen = last;
            self.scroll.scroll_to_bottom();
        }
        div()
            .id("log-list")
            .debug_selector(|| "log-list".into())
            .track_focus(&focus)
            .on_key_down(cx.listener(Self::log_key))
            .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                if !this.esc_log(window, cx) {
                    cx.propagate();
                }
            }))
            .min_h_full()
            .pt(px(6.))
            .child(body)
            .children(self.log_menu_layer(window, p, cx))
            .into_any_element()
    }

    fn log_empty(&self, nothing: bool, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let text = if !nothing {
            L("Nothing of this kind has happened.", "Такого пока не было.")
        } else if self.log.peer.is_some() {
            L(
                "Nothing is known about this peer yet.",
                "Об этом пире пока ничего не известно.",
            )
        } else {
            L(
                "Nothing has happened to this torrent since BoltTorrent started.",
                "С запуска BoltTorrent с этой раздачей ничего не происходило.",
            )
        };
        div()
            .px(px(16.))
            .pt(px(8.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(10.))
            .child(ui::note(text, p))
            .when(!nothing, |d| {
                d.child(
                    ui::button(
                        "log-everything",
                        Variant::Ghost,
                        true,
                        None,
                        L("Show everything", "Показать всё"),
                        false,
                        p,
                    )
                    .debug_selector(|| "log-everything".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.log.set_show(Show::Everything);
                        cx.notify();
                    })),
                )
            })
            .into_any_element()
    }

    fn log_row(&self, l: &JournalLine, p: &Palette, cx: &Context<Self>) -> AnyElement {
        let (id, on) = (l.id, self.log.picked.contains(&l.id));
        let (ink, words): (Hsla, Hsla) = match l.level {
            JournalLevel::Error => (p.red, p.red),
            JournalLevel::Warning => (p.amber, p.text),
            JournalLevel::Info => (p.text_2, p.text),
            JournalLevel::Debug => (p.text_3, p.text_2),
        };
        // Over one peer's log every line is that peer's; with any port, the port tells them apart.
        let whose = match &self.log.peer {
            Some(of) if !of.any_port => None,
            _ => l.peer.clone(),
        };
        let mono = |d: gpui_kit::Div| {
            d.flex_shrink_0()
                .whitespace_nowrap()
                .font_family(theme::font_mono())
                .text_size(theme::fs(11.5))
        };
        let menu_peer = l.peer.clone();
        let (hover, sel) = (p.raise, p.sel);
        div()
            .id(("log-line", id))
            .debug_selector(move || format!("log-line-{id}"))
            .flex()
            .items_start()
            .gap(px(8.))
            .px(px(16.))
            .py(px(3.))
            .text_size(theme::fs(12.5))
            .line_height(theme::fs(18.))
            .map(|d| if on { d.bg(sel) } else { d.hover(move |s| s.bg(hover)) })
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                let m = e.modifiers();
                window.focus(&this.log.focus, cx);
                this.log.pick(id, m.secondary(cx), m.shift);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    if !this.log.picked.contains(&id) {
                        this.log.picked = [id].into();
                        this.log.anchor = Some(id);
                    }
                    this.open_log_menu(e.position, menu_peer.clone(), cx);
                }),
            )
            .child(mono(div()).text_color(p.text_3).child(clock(l.at_ms / 1000, true)))
            .child(div().pt(px(1.)).child(theme::svg_icon(icon(l), 16., ink)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(8.))
                    .when_some(whose, |d, addr| {
                        let to = addr.clone();
                        let line = p.text;
                        d.child(
                            mono(div())
                                .id(("log-of", id))
                                .debug_selector(move || format!("log-of-{id}"))
                                .max_w_full()
                                .truncate()
                                .text_color(p.text_2)
                                .cursor_pointer()
                                .hover(move |s| s.text_color(line))
                                .child(addr)
                                .tooltip(ui::tip(L("Log of this peer", "Журнал этого пира")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_peer_log(to.clone(), cx)
                                })),
                        )
                    })
                    .child(div().min_w_0().text_color(words).child(words::text(&l.event))),
            )
            .into_any_element()
    }

    /// Over the end of the list while the reader is up in it: how many lines have come, and the
    /// way to them.
    pub(super) fn log_newest(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let log = &self.log;
        if self.tab != DetailsTab::Journal || !log.open() || log.follow {
            return None;
        }
        let new = log.shown().rev().take_while(|l| l.id > log.seen).count();
        let label = match new {
            0 => L("To the newest", "К последним").to_owned(),
            n => count(n as u64, ["new line", "new lines"], ["новая строка", "новые строки", "новых строк"]),
        };
        Some(
            div()
                .absolute()
                .bottom(px(12.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    // The button's own ground lets the lines through.
                    div().rounded(theme::r(6.)).bg(p.menu).shadow(p.shadow_sm()).child(
                        ui::button("log-newest", Variant::Ghost, true, Some(glyph::QUEUE_BOTTOM), label, false, p)
                            .debug_selector(|| "log-newest".into())
                            // The line under it does not take the press too.
                            .occlude()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.log.show_newest();
                                cx.notify();
                            })),
                    ),
                )
                .into_any_element(),
        )
    }

    /// The menu of a line over everything, with a clear layer that closes it on a click.
    fn log_menu_layer(
        &self,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.log.menu.as_ref()?;
        let vp = window.viewport_size();
        let item = |id: &'static str, label: String| {
            ui::popup_item(id, &label, false, true, p).debug_selector(move || id.to_owned())
        };
        let n = self.log.picked.len();
        let mut card = ui::popup_card("log-menu", 200., true, p);
        if n > 0 {
            let label = l2(
                format!("Copy {}", count(n as u64, ["line", "lines"], ["", "", ""])),
                format!("Скопировать {}", count(n as u64, ["", ""], ["строку", "строки", "строк"])),
            );
            card = card.child(
                item("log-menu-copy", label)
                    .on_click(cx.listener(|this, _, _, cx| this.copy_log(cx))),
            );
        }
        card = card.child(
            item("log-menu-all", L("Copy all these lines", "Скопировать все эти строки").to_owned())
                .on_click(cx.listener(|this, _, _, cx| this.copy_whole_log(cx))),
        );
        if let Some(peer) = menu.peer.clone().filter(|_| self.log.peer.is_none()) {
            card = card.child(
                item("log-menu-peer", L("Log of this peer", "Журнал этого пира").to_owned())
                    .on_click(cx.listener(move |this, _, _, cx| this.open_peer_log(peer.clone(), cx))),
            );
        }
        // Esc: the window's CloseTop where it binds one, else the key itself.
        if !menu.focused.replace(true) {
            let f = menu.focus.clone();
            cx.defer_in(window, move |_, window, cx| window.focus(&f, cx));
        }
        let card = card
            .track_focus(&menu.focus)
            .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                this.esc_log(window, cx);
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.esc_log(window, cx);
                }
            }));
        let close = |this: &mut Self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
            this.log.menu = None;
            cx.notify();
        };
        Some(
            div()
                .child(
                    deferred(
                        anchored().position(point(px(0.), px(0.))).child(
                            div()
                                .id("log-menu-smoke")
                                .occlude()
                                .w(vp.width)
                                .h(vp.height)
                                .on_mouse_down(MouseButton::Left, cx.listener(close))
                                .on_mouse_down(MouseButton::Right, cx.listener(close)),
                        ),
                    )
                    .with_priority(2),
                )
                .child(
                    deferred(
                        anchored()
                            .position(menu.at)
                            .snap_to_window_with_margin(px(4.))
                            .child(card),
                    )
                    .with_priority(3),
                )
                .into_any_element(),
        )
    }
}

/// Whose log it is, beside the way back. Cut where Tablo's panel is narrow; the tooltip has it
/// whole.
fn peer_name(of: &OfPeer, p: &Palette) -> AnyElement {
    let shown = match of.ip().filter(|_| of.any_port) {
        Some(ip) => ip.to_owned(),
        None => of.addr.clone(),
    };
    let size = theme::fs(12.5);
    div()
        .id("log-peer")
        .debug_selector(|| "log-peer".into())
        .flex_grow(1.)
        .flex_basis(px(104.))
        .min_w_0()
        // As wide as its letters, no wider: the rest of the bar follows it.
        .max_w(px(shown.chars().count() as f32 * size.as_f32() * 0.62 + 4.))
        .truncate()
        .font_family(theme::font_mono())
        .text_size(size)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .tooltip(ui::tip(of.addr.clone()))
        .child(shown)
        .into_any_element()
}

fn day_row(title: String, below: bool, p: &Palette) -> AnyElement {
    div()
        .px(px(16.))
        .pt(px(if below { 12. } else { 2. }))
        .pb(px(4.))
        .text_size(theme::fs(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text_3)
        .child(SharedString::from(title))
        .into_any_element()
}
