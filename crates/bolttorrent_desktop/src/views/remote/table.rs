//! The table of a remote server's torrents: the same columns in both looks, as many as fit, and
//! each look's cells as its own table has them: in Tablo the state's icon stands before the name,
//! what is not there is an empty cell, and the units step back; in Classic the icon is in the
//! status and a dash holds the place. Only the rows in sight are built, so a server with
//! thousands of them stays smooth.

use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
    px,
};

use crate::{
    api::{RemoteStatus, RemoteTorrent},
    format::{bytes, eta, percent, ratio, speed, when},
    i18n::L,
    prefs::Look,
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::{
        classic::ui as cl,
        dialogs::{Btn, Size, btn, scroll_thumb, svg_btn},
        list as keys,
        list::viewport::Rows,
        tablo::meters,
    },
};

use super::{
    RemoteScreen, Step,
    list::Col,
    panel, words,
};

/// The key context of every list of torrents: the arrows, Space, Delete and the rest.
const LIST: &str = "TorrentList";

pub(super) fn row_h() -> f32 {
    theme::row_h(theme::grow(theme::fit().row))
}

fn head_h() -> f32 {
    theme::grow(theme::fit().head)
}

pub(super) fn unix_now() -> u64 {
    u64::try_from(crate::clock::local().timestamp()).unwrap_or_default()
}

/// The state's icon before a name in Tablo, and the gap after it.
const ICON: f32 = 16.;
const ICON_GAP: f32 = 9.;

/// "4,2" and "ГБ", or "МБ/с".
fn split(text: &str) -> (&str, &str) {
    text.split_once('\u{a0}').unwrap_or((text, ""))
}

/// «12 (340)»: connected, and in the whole swarm.
fn pair(here: u64, all: u64) -> String {
    if all > 0 { format!("{here} ({all})") } else { here.to_string() }
}

impl RemoteScreen {
    pub(super) fn render_table(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (queue, categories) = self
            .view
            .as_ref()
            .map_or((false, false), |v| (v.transfer.queueing, !v.categories.is_empty()));
        let mut cols = Col::fit(self.table_w, cl::text_scale(), queue, categories);
        if self.look == Look::Tablo {
            // The state's icon stands before the name there: so does its room.
            for (c, w) in &mut cols {
                match c {
                    Col::Name => *w += ICON + 6.,
                    Col::Status => *w -= ICON + 6.,
                    _ => {}
                }
            }
        }
        let head = self.render_head(&cols, p, cx);
        let n = self.derived.rows.len();
        let body = if n == 0 {
            self.render_empty(p, cx)
        } else {
            let h = row_h();
            let shown = Rows::new(&self.scroll, n, h, window);
            let mut rows = div()
                .id("rq-rows")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .col()
                .children(shown.before());
            let now = unix_now();
            for i in shown.range.clone() {
                rows = rows.child(self.render_row(i, &cols, h, now, p, window, cx));
            }
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(rows.children(shown.after()))
                .children(scroll_thumb(&self.scroll, p.line_2))
                .into_any_element()
        };
        panel(self.look, p)
            .named("rq-table")
            .flex_1()
            .key_context(LIST)
            .track_focus(&self.table_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.table_focus.clone(), cx)),
            )
            .map(|d| self.with_keys(d, cx))
            .child(head)
            .child(body)
            .into_any_element()
    }

    fn with_keys(&self, d: gpui_kit::Stateful<Div>, cx: &mut Context<Self>) -> gpui_kit::Stateful<Div> {
        d.on_action(cx.listener(|this, _: &keys::SelectPrev, _, cx| this.step(Step::Up, false, cx)))
            .on_action(cx.listener(|this, _: &keys::SelectNext, _, cx| this.step(Step::Down, false, cx)))
            .on_action(cx.listener(|this, _: &keys::ExtendPrev, _, cx| this.step(Step::Up, true, cx)))
            .on_action(cx.listener(|this, _: &keys::ExtendNext, _, cx| this.step(Step::Down, true, cx)))
            .on_action(cx.listener(|this, _: &keys::SelectFirst, _, cx| this.step(Step::First, false, cx)))
            .on_action(cx.listener(|this, _: &keys::SelectLast, _, cx| this.step(Step::Last, false, cx)))
            .on_action(cx.listener(|this, _: &keys::ExtendFirst, _, cx| this.step(Step::First, true, cx)))
            .on_action(cx.listener(|this, _: &keys::ExtendLast, _, cx| this.step(Step::Last, true, cx)))
            .on_action(cx.listener(|this, _: &keys::OpenRow, window, cx| {
                // A button in the table has the focus: the key presses that.
                if this.table_focus.is_focused(window) {
                    this.toggle_details(cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &keys::ToggleRow, window, cx| {
                if this.table_focus.is_focused(window) {
                    this.toggle(cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &keys::RemoveRows, _, cx| this.ask_remove(cx)))
            .on_action(cx.listener(|this, _: &keys::RowMenu, window, cx| {
                if let Some(i) = this.cursor.as_deref().and_then(|h| this.index_of(h)) {
                    let at = Rows::under(&this.scroll, i, row_h());
                    this.row_menu(at, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &keys::PickAll, _, cx| {
                this.picked = this.derived.rows.iter().map(|t| t.hash.clone()).collect();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &keys::InvertPicked, _, cx| {
                let was = std::mem::take(&mut this.picked);
                this.picked = this
                    .derived
                    .rows
                    .iter()
                    .filter(|t| !was.contains(&t.hash))
                    .map(|t| t.hash.clone())
                    .collect();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &keys::ClearPicked, window, cx| this.escape(window, cx)))
            .on_action(cx.listener(|this, _: &keys::QueueUp, _, cx| {
                this.queue(crate::api::RemoteQueue::Up, cx)
            }))
            .on_action(cx.listener(|this, _: &keys::QueueDown, _, cx| {
                this.queue(crate::api::RemoteQueue::Down, cx)
            }))
            .on_action(cx.listener(|this, _: &keys::actions::CopyName, _, cx| {
                let names: Vec<String> = this.targets().iter().map(|t| t.name.clone()).collect();
                this.copy(names.join("\n"), L("Name copied", "Название скопировано"), cx);
            }))
    }

    fn render_head(&self, cols: &[(Col, f32)], p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut row = div()
            .flex_shrink_0()
            .h(px(head_h()))
            .flex()
            .items_center()
            .gap(px(Col::GAP))
            .px(px(Col::PAD))
            .border_b_1()
            .border_color(p.line_2)
            .when(self.look == Look::Tablo, |d| d.bg(p.bg_2))
            .text_size(theme::fs(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text_3);
        for &(c, w) in cols {
            let on = self.sort.by == c;
            let arrow = on.then(|| {
                let g = if self.sort.desc { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_UP };
                theme::icon(g, 12., p.text).flex_shrink_0()
            });
            // The arrow stands on the free side: heading and figures keep one edge.
            let (before, after) = if c.right() { (arrow, None) } else { (None, arrow) };
            let hover = p.text;
            row = row.child(
                div()
                    .id(SharedString::from(format!("rq-col-{c:?}")))
                    .debug_selector(move || format!("rq-col-{c:?}"))
                    .w(px(w))
                    .h_full()
                    .flex_shrink_0()
                    .row(4.)
                    .when(c.right(), |d| d.justify_end())
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .key_stop()
                    .map(|d| if on { d.text_color(p.text) } else { d.hover(move |s| s.text_color(hover)) })
                    .children(before)
                    .child(div().min_w_0().truncate().child(c.label()))
                    .children(after)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sort = this.sort.click(c);
                        this.scroll.set_offset(Default::default());
                        this.rederive(cx);
                    })),
            );
        }
        row
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &self,
        i: usize,
        cols: &[(Col, f32)],
        h: f32,
        now: u64,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = &self.derived.rows[i];
        let picked = self.picked.contains(&t.hash);
        let cursor = self.cursor.as_ref() == Some(&t.hash);
        let tk = cl::tok(p);
        let ground = match (picked, self.look) {
            (true, Look::Classic) => Some(tk.sel),
            (true, Look::Tablo) => Some(theme::picked_bg(p)),
            _ => None,
        };
        let hover = if self.look == Look::Classic { tk.hov } else { p.raise_2 };
        let bar = picked && cursor && self.table_focus.is_focused(window);
        let mut row = div()
            .id(SharedString::from(format!("rq-row-{}", t.hash)))
            .debug_selector(move || format!("rq-row-{i}"))
            .relative()
            .flex_shrink_0()
            .h(px(h))
            .flex()
            .items_center()
            .gap(px(Col::GAP))
            .px(px(Col::PAD))
            .border_b_1()
            .border_color(p.line)
            .font_features(theme::tnum())
            .text_size(theme::fs(12.5))
            .text_color(p.text)
            .map(|d| match ground {
                Some(c) => d.bg(c),
                None => d.hover(move |s| s.bg(hover)),
            })
            .when(bar, |d| {
                d.child(div().absolute().top_0().bottom_0().left_0().w(px(2.)).bg(p.select))
            });
        for &(c, w) in cols {
            row = row.child(
                div()
                    .w(px(w))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .when(c.right(), |d| d.justify_end())
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(self.cell(c, w, t, now, p, window)),
            );
        }
        let (hash, menu_hash) = (t.hash.clone(), t.hash.clone());
        row.on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
            let m = ev.modifiers();
            if ev.click_count() == 2 {
                this.toggle_details_of(&hash, cx);
            } else {
                this.click_row(&hash, m.secondary(cx), m.shift, cx);
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                if this.picked.contains(&menu_hash) {
                    this.set_cursor(Some(menu_hash.clone()), cx);
                } else {
                    this.pick_only(Some(menu_hash.clone()), cx);
                }
                this.row_menu(ev.position, window, cx);
                // The menu keeps the focus.
                window.prevent_default();
            }),
        )
        .into_any_element()
    }

    fn cell(&self, c: Col, w: f32, t: &RemoteTorrent, now: u64, p: &Palette, window: &mut Window) -> AnyElement {
        let tablo = self.look == Look::Tablo;
        let none = || match self.look {
            Look::Tablo => div().into_any_element(),
            Look::Classic => div().text_color(p.faint).child("—").into_any_element(),
        };
        let text = |s: String| div().child(s).into_any_element();
        let soft = |s: String| div().text_color(p.text_2).child(s).into_any_element();
        // A figure with its unit, paler in Tablo: the units stand in a box of one width, so the
        // figures end on one line.
        let amount = |s: String, room: f32| {
            if !tablo {
                return div().child(s).into_any_element();
            }
            let (number, unit) = split(&s);
            div()
                .flex()
                .items_baseline()
                .child(number.to_owned())
                .child(
                    div()
                        .ml(px(4.))
                        .w(px(room * cl::text_scale()))
                        // On the line of the figure: by its own box a smaller letter hangs
                        // a pixel under it.
                        .relative()
                        .top((theme::fs(11.) - theme::fs(12.5)) * 0.65)
                        .text_size(theme::fs(11.))
                        .text_color(p.text_3)
                        .child(unit.to_owned()),
                )
                .into_any_element()
        };
        const BYTES: f32 = 17.;
        const SPEED: f32 = 28.;
        let lk = words::look(t, p);
        match c {
            Col::Queue => if t.queue > 0 { soft(t.queue.to_string()) } else { none() },
            Col::Name => {
                let room = if tablo { w - ICON - ICON_GAP } else { w };
                let cut = cl::figures_w(window, &t.name, theme::fs(12.5).as_f32()) > room;
                let name = t.name.clone();
                let name = div()
                    .id(SharedString::from(format!("rq-name-{}", t.hash)))
                    .min_w_0()
                    .truncate()
                    .font_weight(if self.look == Look::Tablo { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                    .text_color(if t.status.failed() { p.red } else { p.text })
                    .child(name.clone())
                    .when(cut, |d| d.tooltip(cl::tip(name)));
                if !tablo {
                    return name.into_any_element();
                }
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(ICON_GAP))
                    .child(theme::svg_icon_as(lk.icon, ICON, lk.color, lk.solid).flex_shrink_0())
                    .child(name)
                    .into_any_element()
            }
            Col::Size => if t.size > 0 { amount(bytes(t.size), BYTES) } else { none() },
            Col::Progress => {
                let share = t.progress.clamp(0., 1.);
                if self.look == Look::Classic {
                    let ink = cl::bar_ink(lk.color, lk.dim, share as f32);
                    return cl::progress(share as f32, percent(share), ink, w, window, p).into_any_element();
                }
                let still = t.status.stopped() || t.status == RemoteStatus::Queued;
                let num_w = 40. * cl::text_scale();
                div()
                    .w_full()
                    .row(8.)
                    .child(
                        div()
                            .flex_1()
                            .when(still, |d| d.opacity(0.55))
                            .child(meters::meter(share as f32, 6., p.text, p.piece_miss).w_full()),
                    )
                    .child(
                        div()
                            .w(px(num_w))
                            .flex_shrink_0()
                            .flex()
                            .justify_end()
                            .text_color(if still { p.text_2 } else { p.text })
                            .child(percent(share)),
                    )
                    .into_any_element()
            }
            Col::Status => {
                let forced = t.forced && !t.status.stopped();
                let hint = if !t.error.is_empty() {
                    Some(t.error.clone())
                } else if forced {
                    Some(L("Started past the queue", "Запущен вне очереди").to_owned())
                } else {
                    words::stop_hint(t)
                };
                div()
                    .id(SharedString::from(format!("rq-status-{}", t.hash)))
                    .min_w_0()
                    .row(6.)
                    .when(!tablo, |d| {
                        d.child(theme::svg_icon_as(lk.icon, 16., lk.color, lk.solid))
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(match (t.status.failed(), tablo) {
                                (true, _) => p.red,
                                (false, true) => p.text_2,
                                (false, false) => p.text,
                            })
                            .child(lk.word),
                    )
                    .when(forced, |d| d.child(theme::svg_icon("fast-forward", 12., p.text_3)))
                    .when_some(hint, |d, h| d.tooltip(cl::tip(h)))
                    .into_any_element()
            }
            Col::Seeds if t.seeds + t.seeds_all == 0 => none(),
            Col::Seeds => soft(pair(t.seeds, t.seeds_all)),
            Col::Peers if t.peers + t.peers_all == 0 => none(),
            Col::Peers => soft(pair(t.peers, t.peers_all)),
            Col::Down | Col::Up => {
                let (v, color) = if c == Col::Down { (t.down_speed, p.blue_text) } else { (t.up_speed, p.green) };
                match (v, tablo) {
                    (0, _) => none(),
                    (_, true) => div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(amount(speed(v), SPEED))
                        .into_any_element(),
                    (_, false) => div().text_color(color).child(speed(v)).into_any_element(),
                }
            }
            Col::Eta => match t.eta {
                Some(s) if t.progress < 1. && !t.status.stopped() => text(eta(s)),
                _ => none(),
            },
            Col::Ratio if tablo && t.ratio <= 0. => none(),
            Col::Ratio => text(ratio(t.ratio)),
            Col::Category if t.category.is_empty() => none(),
            Col::Category => div()
                .min_w_0()
                .row(6.)
                .child(div().flex_shrink_0().size(px(7.)).rounded_full().bg(cl::cat_color(&t.category, p)))
                .child(div().min_w_0().truncate().child(t.category.clone()))
                .into_any_element(),
            Col::Added => match u64::try_from(t.added_on) {
                Ok(at) if at > 0 => soft(when(at, now)),
                _ => none(),
            },
        }
    }

    /// The server has nothing, or nothing passes the filters.
    fn render_empty(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let bare = self.view.as_ref().is_some_and(|v| v.torrents.is_empty());
        let (icon, head, text) = if bare {
            (
                "satellite-dish",
                L("No torrents on this server yet", "На сервере пока нет торрентов"),
                L(
                    "Add a magnet link or a .torrent file: the server will download it.",
                    "Добавьте magnet-ссылку или .torrent-файл: качать будет сервер.",
                ),
            )
        } else {
            (
                "search",
                L("Nothing matches", "Ничего не подходит"),
                L(
                    "No torrent on this server matches the search and the filters.",
                    "Ни один торрент сервера не подходит под поиск и фильтры.",
                ),
            )
        };
        div()
            .debug_selector(|| "rq-empty".into())
            .flex_1()
            .min_h_0()
            .col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .px(px(24.))
            .child(theme::svg_icon(icon, 24., p.text_3))
            .child(
                div()
                    .mt(px(6.))
                    .text_size(theme::fs(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(head),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text(13., 19.)
                    .text_color(p.text_2)
                    .child(text),
            )
            .child(div().mt(px(10.)).child(if bare {
                svg_btn("rq-add-first", Btn::Primary, Size::Md, "plus", L("Add torrent", "Добавить торрент"), false, p)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_add(Vec::new(), Vec::new(), window, cx)
                    }))
            } else {
                btn("rq-show-all", Btn::Ghost, Size::Md, None, L("Show all", "Показать все"), false, p).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.filter = Default::default();
                        this.clear_search(window, cx);
                    }),
                )
            }))
            .into_any_element()
    }
}
