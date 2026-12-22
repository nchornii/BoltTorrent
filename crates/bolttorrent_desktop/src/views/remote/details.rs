//! The details of one torrent of a remote server: general, files, trackers, peers. Only the open
//! tab is asked for, when it opens and then with every answer of the list, and only while the
//! pane is on screen.

use std::time::Duration;

use gpui_kit::{
    AnyElement, AsyncApp, ClickEvent, ClipboardItem, Context, Div, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{
        RemoteDetails, RemoteFault, RemoteFile, RemotePeer, RemotePriority, RemoteProps, RemoteTab,
        RemoteTorrent, RemoteTracker,
    },
    format::{bytes, duration, eta, percent, ratio, speed, when},
    i18n::{L, Lang, lang},
    motion,
    prefs::Look,
    theme::{self, KeyStop as _, Palette},
    views::{
        classic::ui as cl,
        dialogs::{close_button, scroll_thumb, tip},
        list::viewport::Rows,
        tablo::meters,
    },
};

use super::{
    RemoteScreen,
    table::unix_now,
    words::{self, said},
};

/// The arrows run over rows faster than anybody reads: the details wait this long.
const REST: Duration = Duration::from_millis(140);

pub struct Details {
    /// The person wants the pane; it shows once a torrent is chosen.
    pub open: bool,
    pub tab: RemoteTab,
    /// What came last, and for which torrent.
    got: Option<(String, RemoteDetails)>,
    fault: Option<RemoteFault>,
    ask: Option<Task<()>>,
    scroll: ScrollHandle,
}

impl Default for Details {
    fn default() -> Self {
        Self {
            open: true,
            tab: RemoteTab::General,
            got: None,
            fault: None,
            ask: None,
            scroll: ScrollHandle::new(),
        }
    }
}

impl Details {
    /// Another torrent, or none: what is on its way is not waited for.
    pub fn stop(&mut self) {
        self.ask = None;
        self.got = None;
        self.fault = None;
        self.scroll.set_offset(Default::default());
    }

    /// An action changed something: the next answer of the list asks again, even while an
    /// older question is out.
    pub fn stale(&mut self) {
        self.ask = None;
    }
}

const TABS: [RemoteTab; 4] = [RemoteTab::General, RemoteTab::Files, RemoteTab::Trackers, RemoteTab::Peers];

fn tab_name(t: RemoteTab) -> &'static str {
    match t {
        RemoteTab::General => L("General", "Общее"),
        RemoteTab::Files => L("Files", "Файлы"),
        RemoteTab::Trackers => L("Trackers", "Трекеры"),
        RemoteTab::Peers => L("Peers", "Пиры"),
    }
}

impl RemoteScreen {
    pub(super) fn ask_details_soon(&mut self, cx: &mut Context<Self>) {
        self.fetch_details(REST, cx);
    }

    /// Asks for the open tab unless a question is out already.
    pub(super) fn ask_details(&mut self, cx: &mut Context<Self>) {
        if self.details.ask.is_none() {
            self.fetch_details(Duration::ZERO, cx);
        }
    }

    fn fetch_details(&mut self, after: Duration, cx: &mut Context<Self>) {
        let (Some(id), Some(hash)) = (self.server().map(|s| s.id.clone()), self.cursor.clone()) else {
            self.details.ask = None;
            return;
        };
        if !self.details.open {
            self.details.ask = None;
            return;
        }
        let (run, tab, api) = (self.run, self.details.tab, self.api.clone());
        self.details.ask = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if !after.is_zero() {
                cx.background_executor().timer(after).await;
            }
            let got = api.details(id, hash.clone(), tab).await;
            let _ = this.update(cx, |this, cx| {
                if this.run != run || this.cursor.as_ref() != Some(&hash) || this.details.tab != tab {
                    return;
                }
                this.details.ask = None;
                match got {
                    Ok(d) => {
                        this.details.got = Some((hash, d));
                        this.details.fault = None;
                    }
                    Err(f) if f.ends_session() => this.thrown_out(f, cx),
                    Err(f) => this.details.fault = Some(f),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn set_tab(&mut self, t: RemoteTab, cx: &mut Context<Self>) {
        if self.details.tab != t {
            self.details.tab = t;
            self.details.stop();
            self.fetch_details(Duration::ZERO, cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.details.open = !self.details.open;
        self.details.stop();
        self.fetch_details(Duration::ZERO, cx);
        cx.notify();
    }

    /// A double click: the pane of that torrent opens, or closes when it was open for it.
    pub(super) fn toggle_details_of(&mut self, hash: &str, cx: &mut Context<Self>) {
        if self.cursor.as_deref() != Some(hash) {
            self.pick_only(Some(hash.to_owned()), cx);
            self.details.open = false;
        }
        self.toggle_details(cx);
    }

    pub(super) fn copy(&self, text: String, done: &'static str, cx: &mut Context<Self>) {
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.toast(done.to_owned(), crate::model::ToastTone::Ok, cx);
        }
    }

    pub(super) fn render_details(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(t) = self.cursor.as_deref().and_then(|h| self.torrent(h)).cloned() else {
            return div();
        };
        let mut tabs = div()
            .flex_shrink_0()
            .h(px(theme::grow(38.)))
            .flex()
            .items_center()
            .gap(px(2.))
            .pl(px(8.))
            .pr(px(4.))
            .border_b_1()
            .border_color(p.line);
        for (i, tab) in TABS.into_iter().enumerate() {
            let on = self.details.tab == tab;
            let hover = p.text;
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("rq-tab-{i}")))
                    .debug_selector(move || format!("rq-tab-{i}"))
                    .relative()
                    .h_full()
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .text_size(theme::fs(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .key_stop()
                    .map(|d| if on { d.text_color(p.text) } else { d.text_color(p.text_2).hover(move |s| s.text_color(hover)) })
                    .child(tab_name(tab))
                    .when(on, |d| {
                        d.child(div().absolute().bottom_0().left(px(8.)).right(px(8.)).h(px(2.)).rounded_full().bg(p.k))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx))),
            );
        }
        let name = t.name.clone();
        tabs = tabs
            .child(
                div()
                    .id("rq-details-name")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .px(px(8.))
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    // The pane beside the list has no room for it: General says it there.
                    .when(self.details_wide(window), |d| d.child(name.clone()).tooltip(tip(name))),
            )
            .child(
                close_button("rq-details-close".into(), p)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_details(cx))),
            );
        let body = match &self.details.got {
            Some((_, RemoteDetails::Files(f))) if !f.is_empty() => self.render_files(f, p, window, cx),
            Some((_, RemoteDetails::Trackers(l))) if !l.is_empty() => self.scrolled(self.render_trackers(l, p), p),
            Some((_, RemoteDetails::Peers(l))) if !l.is_empty() => self.render_peers(l, p, window),
            Some((_, RemoteDetails::Files(_))) => self.hollow(
                if t.size == 0 {
                    L("The files are not known yet: the server is still reading the link.", "Файлы пока неизвестны: сервер ещё читает ссылку.")
                } else {
                    L("No files.", "Файлов нет.")
                },
                p,
            ),
            Some((_, RemoteDetails::Trackers(_))) => self.hollow(L("No trackers.", "Трекеров нет."), p),
            Some((_, RemoteDetails::Peers(_))) => {
                self.hollow(L("Nobody is connected now.", "Сейчас никто не подключён."), p)
            }
            // The list says a good part of «General» already.
            got if self.details.tab == RemoteTab::General => {
                let more = match got {
                    Some((_, RemoteDetails::General(g))) => Some(&**g),
                    _ => None,
                };
                self.scrolled(self.render_general(&t, more, p, window, cx), p)
            }
            _ => match &self.details.fault {
                Some(f) => {
                    let s = said(f, Default::default());
                    div()
                        .p(px(16.))
                        .text_size(theme::fs(13.))
                        .line_height(theme::fs(19.))
                        .text_color(p.text_2)
                        .child(s.line())
                        .into_any_element()
                }
                None => div()
                    .p(px(16.))
                    .child(motion::spinner_in("rq-details-spin", 16., p.k, cx.reduce_motion()))
                    .into_any_element(),
            },
        };
        div()
            .debug_selector(|| "rq-details".into())
            .size_full()
            .flex()
            .flex_col()
            .child(tabs)
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
    }

    /// The pane lies under the list, as wide as it.
    fn details_wide(&self, window: &Window) -> bool {
        self.look == Look::Classic || window.viewport_size().width.as_f32() / cl::text_scale() < super::bars::BESIDE
    }

    fn hollow(&self, text: &'static str, p: &Palette) -> AnyElement {
        div()
            .p(px(16.))
            .text_size(theme::fs(13.))
            .line_height(theme::fs(19.))
            .text_color(p.text_3)
            .child(text)
            .into_any_element()
    }

    fn scrolled(&self, body: Div, p: &Palette) -> AnyElement {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("rq-details-body")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.details.scroll)
                    .px(px(14.))
                    .py(px(10.))
                    .child(body),
            )
            .children(scroll_thumb(&self.details.scroll, p.line_2))
            .into_any_element()
    }

    fn render_general(&self, t: &RemoteTorrent, g: Option<&RemoteProps>, p: &Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let now = unix_now();
        let lk = words::look(t, p);
        let moment = |at: Option<i64>| at.and_then(|t| u64::try_from(t).ok()).filter(|t| *t > 0).map(|t| when(t, now));
        let limit = |v: u64| if v > 0 { speed(v) } else { L("no limit", "без предела").to_owned() };
        let of = |a: u64, b: u64| match lang() {
            Lang::En => format!("{a} of {b}"),
            Lang::Ru => format!("{a} из {b}"),
        };
        let mut left: Vec<(&'static str, String)> = vec![
            (L("Status", "Статус"), lk.word.to_owned()),
            (L("Done", "Готово"), {
                let share = percent(t.progress);
                if t.left > 0 {
                    match lang() {
                        Lang::En => format!("{share}, {} left", bytes(t.left)),
                        Lang::Ru => format!("{share}, осталось {}", bytes(t.left)),
                    }
                } else {
                    share
                }
            }),
            (L("Size", "Размер"), if t.size > 0 { bytes(t.size) } else { "—".into() }),
            (L("Time left", "Осталось времени"), t.eta.filter(|_| t.left > 0 && !t.status.stopped()).map_or("—".into(), eta)),
            (L("Received", "Принято"), bytes(t.downloaded)),
            (L("Sent", "Отдано"), format!("{} · {}", bytes(t.uploaded), ratio(t.ratio))),
            (L("Down limit", "Предел приёма"), limit(t.down_limit)),
            (L("Up limit", "Предел отдачи"), limit(t.up_limit)),
            (L("Seeds", "Сиды"), of(t.seeds, t.seeds_all)),
            (L("Peers", "Пиры"), of(t.peers, t.peers_all)),
        ];
        if !t.error.is_empty() {
            left.insert(1, (L("Error", "Ошибка"), t.error.clone()));
        }
        let mut right: Vec<(&'static str, String)> = vec![
            (L("Server folder", "Папка на сервере"), t.save_path.clone()),
            (L("Category", "Категория"), if t.category.is_empty() { "—".into() } else { t.category.clone() }),
            (L("Tags", "Метки"), if t.tags.is_empty() { "—".into() } else { t.tags.join(", ") }),
            (L("Added", "Добавлен"), moment(Some(t.added_on)).unwrap_or("—".into())),
        ];
        if let Some(at) = moment(t.finished_on) {
            right.push((L("Finished", "Скачан"), at));
        }
        if let Some(g) = g {
            if g.pieces > 0 && t.size > 0 {
                right.push((
                    L("Pieces", "Части"),
                    format!("{} × {}", of(g.pieces_have, g.pieces), bytes(g.piece_size)),
                ));
            }
            if g.active > 0 {
                right.push((L("Active", "Работает"), duration(g.active)));
            }
            if g.seeding > 0 {
                right.push((L("Seeding", "Раздаётся"), duration(g.seeding)));
            }
            if let Some(s) = g.reannounce {
                right.push((L("Next announce", "Следующий запрос"), duration(s)));
            }
            if let Some(at) = moment(g.last_seen) {
                right.push((L("Last seen complete", "Целиком видели"), at));
            }
            if g.wasted > 0 {
                right.push((L("Wasted", "Лишнее"), bytes(g.wasted)));
            }
            if g.private == Some(true) {
                right.push((L("Private", "Закрытый"), L("yes", "да").to_owned()));
            }
            if let Some(at) = moment(g.created_on) {
                right.push((L("Created", "Создан"), at));
            }
            if !g.created_by.is_empty() {
                right.push((L("Created with", "Чем создан"), g.created_by.clone()));
            }
            if !g.comment.is_empty() {
                right.push((L("Comment", "Комментарий"), g.comment.clone()));
            }
        }
        let column = |rows: Vec<(&'static str, String)>| {
            let mut col = div().flex_1().min_w_0().flex().flex_col();
            for (k, v) in rows {
                let bad = k == L("Error", "Ошибка");
                col = col.child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .py(px(4.))
                        .text_size(theme::fs(12.5))
                        .line_height(theme::fs(17.))
                        .font_features(theme::tnum())
                        .child(div().w(theme::fs(128.)).flex_shrink_0().text_color(p.text_3).child(k))
                        .child(div().flex_1().min_w_0().text_color(if bad { p.red } else { p.text }).child(v)),
                );
            }
            col
        };
        let hash = t.hash.clone();
        let hash_row = div()
            .id("rq-hash")
            .mt(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .key_stop()
            .text_size(theme::fs(12.))
            .text_color(p.text_3)
            .font_family(theme::font_mono())
            .child(div().min_w_0().truncate().child(t.hash.clone()))
            .child(theme::svg_icon("copy", 12., p.text_3))
            .tooltip(tip(L("Copy the info hash", "Скопировать инфо-хеш")))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.copy(hash.clone(), L("Info hash copied", "Инфо-хеш скопирован"), cx)
            }));
        let wide = self.details_wide(window);
        div()
            .flex()
            .flex_col()
            .when(!wide, |d| {
                d.child(
                    div()
                        .mb(px(8.))
                        .text_size(theme::fs(15.))
                        .line_height(theme::fs(21.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(t.name.clone()),
                )
            })
            .child(
                div()
                    .flex()
                    .map(|d| if wide { d.gap(px(28.)) } else { d.flex_col() })
                    .child(column(left))
                    .child(column(right)),
            )
            .child(hash_row)
    }

    /// The files, only those in sight built: a torrent may hold thousands.
    fn render_files(&self, files: &[RemoteFile], p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let h = theme::grow(30.);
        let scale = cl::text_scale();
        // The torrent's own folder stands over every path: said once by the name above.
        let root = common_root(files);
        let shown = Rows::new(&self.details.scroll, files.len(), h, window);
        let mut rows = div()
            .id("rq-files")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.details.scroll)
            .flex()
            .flex_col()
            .children(shown.before());
        for f in &files[shown.range.clone()] {
            let path = f.path.get(root..).unwrap_or(&f.path);
            let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (d, n));
            let skip = f.priority == RemotePriority::Skip;
            let (index, now) = (f.index, f.priority);
            let hover = p.raise_2;
            let color: Hsla = match f.priority {
                RemotePriority::Skip => p.text_3,
                RemotePriority::Normal => p.text_2,
                RemotePriority::High | RemotePriority::Max => p.k,
            };
            rows = rows.child(
                div()
                    .id(SharedString::from(format!("rq-file-{index}")))
                    .flex_shrink_0()
                    .h(px(h))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(p.line)
                    .font_features(theme::tnum())
                    .text_size(theme::fs(12.5))
                    .child(
                        div()
                            .id(SharedString::from(format!("rq-file-name-{index}")))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(if skip { p.text_3 } else { p.text })
                                    .child(name.to_owned()),
                            )
                            .when(!dir.is_empty(), |d| {
                                d.child(div().min_w_0().truncate().text_size(theme::fs(11.5)).text_color(p.text_3).child(dir.to_owned()))
                            })
                            .tooltip(tip(f.path.clone())),
                    )
                    .child(
                        div()
                            .w(px(70. * scale))
                            .flex_shrink_0()
                            .flex()
                            .justify_end()
                            .text_color(p.text_2)
                            .child(bytes(f.size)),
                    )
                    .child(
                        div()
                            .w(px(46. * scale))
                            .flex_shrink_0()
                            .flex()
                            .justify_end()
                            .text_color(if f.progress >= 1. { p.green } else { p.text_2 })
                            .child(percent(f.progress)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("rq-prio-{index}")))
                            .debug_selector(move || format!("rq-prio-{index}"))
                            .w(px(130. * scale))
                            .flex_shrink_0()
                            .h(px(22.))
                            .px(px(8.))
                            .rounded(theme::r(6.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(4.))
                            .cursor_pointer()
                            .key_stop()
                            .hover(move |s| s.bg(hover))
                            .text_size(theme::fs(12.))
                            .text_color(color)
                            .child(div().min_w_0().truncate().child(words::priority(now)))
                            .child(theme::icon(theme::glyph::CHEVRON_DOWN, 12., p.text_3))
                            .child(self.spot(format!("rq-prio-{index}")))
                            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                                let at = this.under(&format!("rq-prio-{index}"), false, ev.position());
                                this.priority_menu(index, now, at, window, cx)
                            })),
                    ),
            );
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(rows.children(shown.after()))
            .children(scroll_thumb(&self.details.scroll, p.line_2))
            .into_any_element()
    }

    fn render_trackers(&self, list: &[RemoteTracker], p: &Palette) -> Div {
        let mut col = div().flex().flex_col();
        for t in list {
            let (state, color) = words::tracker(t.state, p);
            let count = |v: Option<u64>, en: &'static str, ru: &'static str| v.map(|v| format!("{} {v}", L(en, ru)));
            let counts: Vec<String> = [
                count(t.seeds, "Seeds:", "Сиды:"),
                count(t.leeches, "Leeches:", "Качают:"),
                count(t.peers, "Peers:", "Пиры:"),
            ]
            .into_iter()
            .flatten()
            .collect();
            col = col.child(
                div()
                    .py(px(7.))
                    .border_b_1()
                    .border_color(p.line)
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(17.))
                    .font_features(theme::tnum())
                    .child(div().mt(px(5.)).flex_shrink_0().size(px(7.)).rounded_full().bg(color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_color(p.text).child(t.url.clone()))
                            .when(!t.message.is_empty(), |d| {
                                d.child(div().text_size(theme::fs(12.)).text_color(p.text_3).child(t.message.clone()))
                            }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(div().text_color(p.text_2).child(state))
                            .when(!counts.is_empty(), |d| {
                                d.child(div().text_size(theme::fs(12.)).text_color(p.text_3).child(counts.join(" · ")))
                            }),
                    ),
            );
        }
        col
    }

    fn render_peers(&self, list: &[RemotePeer], p: &Palette, window: &mut Window) -> AnyElement {
        let h = theme::grow(30.);
        let scale = cl::text_scale();
        let wide = self.details_wide(window);
        let shown = Rows::new(&self.details.scroll, list.len(), h, window);
        let mut rows = div()
            .id("rq-peers")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.details.scroll)
            .flex()
            .flex_col()
            .children(shown.before());
        let rate = |icon: &'static str, v: u64, c: Hsla| {
            div()
                .w(px(86. * scale))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(3.))
                .text_color(if v > 0 { c } else { p.faint })
                .map(|d| {
                    if v > 0 {
                        d.child(theme::svg_icon(icon, 12., c)).child(speed(v))
                    } else {
                        d.child("—")
                    }
                })
        };
        for (i, x) in list[shown.range.clone()].iter().enumerate() {
            let hint = match lang() {
                Lang::En => format!("Received from it {}, sent {} · {}", bytes(x.downloaded), bytes(x.uploaded), x.flags),
                Lang::Ru => format!("Принято от него {}, отдано {} · {}", bytes(x.downloaded), bytes(x.uploaded), x.flags),
            };
            rows = rows.child(
                div()
                    .id(SharedString::from(format!("rq-peer-{}", shown.range.start + i)))
                    .flex_shrink_0()
                    .h(px(h))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .border_b_1()
                    .border_color(p.line)
                    .font_features(theme::tnum())
                    .text_size(theme::fs(12.5))
                    .tooltip(tip(hint))
                    .child(div().w(px(22. * scale)).flex_shrink_0().text_size(theme::fs(11.)).text_color(p.text_3).child(x.country.clone()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .gap(px(10.))
                            .child(div().min_w_0().truncate().text_color(p.text).child(x.address.clone()))
                            .when(wide, |d| d.child(div().min_w_0().truncate().text_color(p.text_3).child(x.client.clone()))),
                    )
                    .when(wide, |d| {
                        d.child(
                            div()
                                .w(px(60.))
                                .flex_shrink_0()
                                .child(meters::meter(x.progress as f32, 5., p.text_2, p.piece_miss).w_full()),
                        )
                    })
                    .child(rate("arrow-down", x.down_speed, p.blue_text))
                    .child(rate("arrow-up", x.up_speed, p.green)),
            );
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(rows.children(shown.after()))
            .children(scroll_thumb(&self.details.scroll, p.line_2))
            .into_any_element()
    }
}

/// How much of every path is the one folder all the files lie in, with its slash.
fn common_root(files: &[RemoteFile]) -> usize {
    let Some(n) = files.first().and_then(|f| f.path.find('/')).map(|i| i + 1) else {
        return 0;
    };
    let root = &files[0].path[..n];
    if files.iter().all(|f| f.path.starts_with(root)) { n } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_files_lose_only_the_folder_they_share() {
        let f = |p: &str| RemoteFile { path: p.into(), ..Default::default() };
        assert_eq!(common_root(&[f("Show/a/1.mkv"), f("Show/2.mkv")]), 5);
        assert_eq!(common_root(&[f("Show/1.mkv"), f("Other/2.mkv")]), 0);
        assert_eq!(common_root(&[f("film.mkv")]), 0);
        assert_eq!(common_root(&[]), 0);
    }
}
