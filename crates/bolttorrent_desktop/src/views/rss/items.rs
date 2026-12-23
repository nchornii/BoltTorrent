//! The articles of the chosen feed: a row each, walked with the arrow keys as Search's results are,
//! with one quiet button. A new one has a dot and a bold name.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{
    Menu, Order, RssView, cell, empty_state, feeds::trouble, folder_name, full_date, ibtn,
    in_folder, is_web, more_like::next_words, text_box, text_scale, th, thead, unix_now,
};
use crate::theme::Words as _;
use crate::{
    api::{RssItem, Torrent},
    format::{ago, bytes},
    i18n::{L, longer, Lf, Lang, count, lang},
    theme::{self, Palette, glyph},
    views::{
        dialogs::{Btn, Size, btn, glyph_el, leaf, scroll_thumb, tip, wait},
        have::{self, Offer},
        list::viewport::line_key,
        offers::{self, Act, Go, Take},
        popup::{self, Item},
    },
};

/// A row of two lines, until one was drawn.
const ROW: f32 = 50.;

pub(super) fn offer(x: &RssItem) -> Offer<'_> {
    Offer { link: &x.link, hash: x.info_hash.as_deref(), title: &x.title, size: x.size }
}

/// Links written in the article besides the one it is downloaded by (5.3).
fn other_links(x: &RssItem) -> impl Iterator<Item = &String> {
    x.content_links.iter().filter(|l| **l != x.link).take(4)
}

impl RssView {
    /// What stands in place of both columns: the feeds are not read yet, or there are none.
    pub(super) fn instead(&mut self, window: &Window, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(feeds) = &self.feeds else {
            if !self.failed {
                return Some(wait("rss-wait", L("Reading the feeds\u{2026}", "Читаем ленты\u{2026}"), p).into_any_element());
            }
            let retry = btn("rss-retry", Btn::Primary, Size::Md, Some(glyph::REFRESH), L("Try again", "Повторить"), false, p)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.failed = false;
                    this.load(cx);
                    this.load_rules(cx);
                    cx.notify();
                }));
            let said = empty_state(
                glyph::WARNING,
                L("Couldn't read the feeds", "Не удалось прочитать ленты"),
                L(
                    "BoltTorrent's engine didn't answer. Try again in a moment.",
                    "Движок BoltTorrent не ответил. Повторите через минуту.",
                ),
                Some(retry.into_any_element()),
                p,
            );
            return Some(said.into_any_element());
        };
        if !feeds.is_empty() || self.adding_folder {
            return None;
        }
        let form = div().w(px(360.)).max_w_full().child(self.add_form(window, p, cx));
        let said = empty_state(
            glyph::RSS,
            L("No feeds yet", "Лент пока нет"),
            L(
                "A feed brings you what is new on a site: episodes, releases, films. Paste its address here. Sites usually call it RSS.",
                "Лента сама приносит новинки сайта: серии, выпуски, фильмы. Вставьте сюда её адрес. На сайтах он обычно подписан «RSS».",
            ),
            Some(form.into_any_element()),
            p,
        );
        Some(said.debug_selector(|| "rss-first".into()).into_any_element())
    }

    /// The articles shown: of the chosen feed, of the feeds of the chosen folder, or all, whose
    /// title has every word of the filter; in the engine's order.
    pub(super) fn order(&mut self, cx: &Context<Self>) -> (Rc<Vec<usize>>, Rc<Vec<u64>>) {
        let words = self
            .inputs
            .as_ref()
            .map(|i| i.filter.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let of = (self.items_rev, self.feed.clone(), self.folder.clone(), words);
        if self.order.of.as_ref() != Some(&of) {
            let inside: Option<Vec<&str>> = self.folder.as_ref().filter(|_| self.feed.is_none()).map(|folder| {
                let feeds = self.feeds.iter().flatten().filter(|f| in_folder(&f.folder, folder));
                feeds.map(|f| f.id.as_str()).collect()
            });
            let words: Vec<&str> = of.3.split_whitespace().collect();
            let passes = |x: &RssItem| {
                self.feed.as_ref().is_none_or(|f| x.feed_id == *f)
                    && inside.as_ref().is_none_or(|ids| ids.contains(&x.feed_id.as_str()))
                    && (words.is_empty() || {
                        let t = x.title.to_lowercase();
                        words.iter().all(|w| t.contains(w))
                    })
            };
            let rows: Vec<usize> = (0..self.items.len()).filter(|i| passes(&self.items[*i])).collect();
            self.order = Order {
                keys: Rc::new(rows.iter().map(|i| line_key(&self.items[*i].id)).collect()),
                unread: rows.iter().filter(|i| !self.items[**i].read).count(),
                rows: Rc::new(rows),
                of: Some(of),
            };
        }
        (self.order.rows.clone(), self.order.keys.clone())
    }

    pub(super) fn items_pane(&mut self, main_w: f32, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let (rows, keys) = self.order(cx);
        let head = self.items_head(rows.len(), main_w, window, p, cx);
        let chosen = self.feed.as_ref().and_then(|id| self.feeds.iter().flatten().find(|f| &f.id == id)).cloned();
        let broken = chosen.as_ref().and_then(|f| trouble(f).map(|t| (f.id.clone(), t)));
        let note = broken.map(|(id, text)| {
            let (a, b) = (id.clone(), id);
            div()
                .debug_selector(|| "rss-trouble".into())
                .flex_shrink_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .py(px(8.))
                .mb(px(6.))
                .rounded(theme::r(8.))
                .bg(p.amber.opacity(0.12))
                .text(12., 17.)
                .text_color(p.amber)
                .child(glyph_el(glyph::WARNING, 16.))
                .child(div().flex_1().min_w(px(200.)).text_color(p.text).child(text))
                .child(
                    btn("rss-t-now", Btn::Ghost, Size::Sm, None, L("Check now", "Проверить сейчас"), self.refreshing.is_some(), p)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.refreshing.is_none() {
                                this.refresh(Some(a.clone()), cx)
                            }
                        })),
                )
                .child(
                    btn("rss-t-url", Btn::Quiet, Size::Sm, None, L("Change the address\u{2026}", "Изменить адрес\u{2026}"), false, p)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start_rename(super::Renaming::Address(b.clone()), cx)
                        })),
                )
        });
        let table = if rows.is_empty() {
            self.no_items(window, p, cx)
        } else {
            self.items_table(&rows, &keys, main_w, window, p, cx)
        };
        div()
            .rest()
            .min_h_0()
            .col()
            .pt(px(8.))
            .child(head)
            .children(note)
            .child(table)
    }

    /// What is shown and how fresh it is; a part of a title to look for; everything read.
    fn items_head(&mut self, n: usize, main_w: f32, window: &Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let feed = self.feed.as_ref().and_then(|id| self.feeds.iter().flatten().find(|f| &f.id == id));
        let name = match (feed, &self.folder) {
            (Some(f), _) => f.name.clone(),
            (None, Some(f)) => folder_name(f).to_owned(),
            _ => L("All feeds", "Все ленты").to_owned(),
        };
        let mut facts = vec![count(n as u64, ["item", "items"], ["запись", "записи", "записей"])];
        if let Some(f) = feed {
            facts.push(match f.last_unix {
                _ if !f.enabled => L("not checked", "не проверяется").to_owned(),
                Some(t) => Lf!("checked {when}", "проверена {when}", when = ago(t, unix_now())),
                None => L("not checked yet", "ещё не проверялась").to_owned(),
            });
        }
        // In a narrow window the last of them is enough, and the button is its icon.
        let short = main_w < 640. * text_scale();
        if short {
            facts.drain(..facts.len() - 1);
        }
        let unread = self.order.unread;
        let boxed = self.inputs.as_ref().map(|i| i.filter.clone());
        let focused = boxed.as_ref().is_some_and(|b| b.focus_handle(cx).contains_focused(window, cx));
        let read = (unread > 0).then(|| {
            let label = L("Mark all as read", "Отметить всё прочитанным");
            match short {
                true => ibtn("rss-read-all", glyph::READ_ALL, 30., label, false, p)
                    .on_click(cx.listener(|this, _, _, cx| this.mark_shown_read(cx))),
                false => btn("rss-read-all", Btn::Quiet, Size::Sm, Some(glyph::READ_ALL), label, false, p)
                    .on_click(cx.listener(|this, _, _, cx| this.mark_shown_read(cx))),
            }
        });
        div()
            .flex_shrink_0()
            .h(px(32.))
            .mb(px(6.))
            .row(10.)
            .child(
                div()
                    .rest()
                    .pl(px(14.))
                    .flex()
                    .items_baseline()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::fs(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(name),
                    )
                    .child(
                        // The name gives way: the list of feeds has it whole.
                        div()
                            .flex_shrink_0()
                            .text_size(theme::fs(12.))
                            .font_features(theme::tnum())
                            .text_color(p.text_3)
                            .child(facts.join(" \u{b7} ")),
                    ),
            )
            .children(read)
            .when_some(boxed, |d, b| {
                d.child(
                    div()
                        .w(px((180. * text_scale()).round()))
                        .flex_shrink_0()
                        // ↓ goes to the articles.
                        .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                            if e.keystroke.key == "down" && !e.keystroke.modifiers.modified() {
                                cx.stop_propagation();
                                this.enter_items(window, cx);
                            }
                        }))
                        .child(text_box(&b, focused, false, false, p).h(px(30.))),
                )
            })
    }

    /// Nothing to show: the feed is empty so far, or nothing has the words of the filter.
    fn no_items(&self, _window: &Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.order.of.as_ref().is_some_and(|o| !o.3.is_empty()) {
            return empty_state(
                glyph::FILTER,
                L("No item has these words", "Записей с такими словами нет"),
                L("Shorten the filter above.", "Сократите фильтр выше."),
                None,
                p,
            )
            .into_any_element();
        }
        let busy = self.refreshing.is_some();
        let mins = u64::from(self.mins(cx)) * 60;
        let now = btn(
            "rss-empty-refresh",
            Btn::Primary,
            Size::Md,
            Some(glyph::REFRESH),
            L("Check now", "Проверить сейчас"),
            busy,
            p,
        )
        .when(!busy, |b| {
            b.on_click(cx.listener(|this, _, _, cx| {
                let f = this.feed.clone();
                this.refresh(f, cx)
            }))
        });
        let every = crate::format::duration(mins);
        empty_state(
            glyph::RSS,
            L("Nothing here yet", "Здесь пока пусто"),
            Lf!(
                "What is new comes by itself: feeds are checked every {every}.",
                "Новинки придут сами: ленты проверяются раз в {every}.",
            ),
            Some(now.into_any_element()),
            p,
        )
        .into_any_element()
    }

    fn items_table(
        &mut self,
        rows: &Rc<Vec<usize>>,
        keys: &Rc<Vec<u64>>,
        main_w: f32,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = unix_now();
        // The fixed columns grow with the text size. «вчера в 23:13» needs less than "yesterday at
        // 23:13".
        let s = text_scale();
        let date_w = match lang() {
            Lang::Ru => 124. * s,
            _ => 146. * s * longer(&[("yesterday at {at}", "вчера в {at}")]),
        };
        let size_w = 80. * s;
        let take_w = offers::take_width() + 8.;
        // Too little left for the titles (960 px, larger text): the date goes under the title, and
        // the page is opened from the menu.
        let narrow = main_w - size_w - date_w - take_w - 60. < 260.;
        let act_w = if narrow { take_w } else { take_w + 60. };
        let head = thead(p)
            .child(th(L("Name", "Название"), None, false).pl(px(14.)))
            .child(th(L("Size", "Размер"), Some(size_w), true))
            .when(!narrow, |h| h.child(th(L("Published", "Вышло"), Some(date_w), false)))
            .child(div().w(px(act_w)).flex_shrink_0());
        let key = |i: usize| keys[i];
        if std::mem::take(&mut self.walk.reveal)
            && let Some(i) = self.walk.on.and_then(|k| keys.iter().position(|x| *x == k))
        {
            self.item_lines.reveal(&self.items_scroll, i, ROW, key);
        }
        let part = self.item_lines.part(&self.items_scroll, rows.len(), ROW, key, None, window);
        let model = self.model.read(cx);
        let shown: Vec<(usize, RssItem, Option<Torrent>)> = part
            .range
            .clone()
            .map(|i| {
                let x = self.items[rows[i]].clone();
                let here = self.have.find(offer(&x), model).cloned();
                (i, x, here)
            })
            .collect();
        let one_feed = self.feed.is_some();
        let mut drawn: Vec<(u64, AnyElement)> = Vec::with_capacity(shown.len());
        for (i, x, here) in shown {
            let k = keys[i];
            let (on, lit) = (self.walk.on == Some(k), self.walk.lit(k));
            // The feed's name when several are shown; and the date, in a narrow table.
            let mut under = Vec::new();
            if !one_feed {
                let feed = self.feeds.iter().flatten().find(|f| f.id == x.feed_id);
                under.extend(feed.map(|f| f.name.clone()));
            }
            if narrow && let Some(t) = x.pub_unix {
                under.push(ago(t, now));
            }
            let name = div()
                .id(("rss-tt", i))
                .line_clamp(2)
                .text_ellipsis()
                .line_height(theme::fs(18.))
                .font_weight(if x.read { FontWeight::NORMAL } else { FontWeight::SEMIBOLD })
                .text_color(if x.read || here.is_some() || x.downloaded { p.text_2 } else { p.text })
                .child(x.title.clone())
                .when(x.title.chars().count() > 50, |d| d.tooltip(tip(x.title.clone())));
            let title = cell(None, false)
                .pl(px(14.))
                .relative()
                // New: a dot in the margin, so the names stay in one line whether they have it or not.
                .when(!x.read, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(2.))
                            .top(px(7. + theme::fs(18.).as_f32() / 2. - 3.))
                            .size(px(6.))
                            .rounded_full()
                            .bg(p.k),
                    )
                })
                .child(name)
                .when(!under.is_empty(), |c| {
                    c.child(
                        div()
                            .mt(px(1.))
                            .truncate()
                            .text(12., 16.)
                            .text_color(p.text_3)
                            .child(under.join(" \u{b7} ")),
                    )
                });
            let what = match &here {
                Some(t) => Take::Here(t),
                None if x.downloaded => Take::Again,
                None if x.page_link => Take::Page,
                None => Take::Get,
            };
            let take = offers::take(format!("rss-dl-{i}"), what, &x.title, lit, p)
                .on_click(cx.listener(move |this, _, _, cx| this.act_on(k, false, cx)));
            // The article's own page beside the button, when that is not what the button opens.
            let page = x.info_url.clone().filter(|u| lit && !narrow && is_web(u) && !matches!(what, Take::Page));
            let page = page.map(|url| {
                let id = x.id.clone();
                ibtn(("rss-open", i), glyph::OPEN, 28., L("Open its page", "Открыть страницу раздачи"), false, p)
                    .on_click(cx.listener(move |this, _, _, cx| this.open_page(id.clone(), url.clone(), cx)))
            });
            let like = (lit && !narrow).then(|| {
                let id = x.id.clone();
                let said = L("Download new episodes or releases", "Качать новые серии или выпуски");
                ibtn(("rss-like", i), glyph::RSS, 28., said, false, p)
                    .debug_selector(move || format!("rss-like-{i}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.more_like(&id, cx)))
            });
            let row = offers::row(("rss-it", i), on, p)
                .debug_selector(move || format!("rss-it-{i}"))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if this.walk.hovered(k, *over) {
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                        this.walk.on = Some(k);
                        window.focus(&this.walk.focus, cx);
                        cx.notify();
                    }),
                )
                .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                    if e.click_count() == 2 {
                        this.act_on(k, false, cx);
                    }
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        this.walk.on = Some(k);
                        window.focus(&this.walk.focus, cx);
                        this.open_menu(Menu::Item(k), e.position, false, window, cx);
                    }),
                )
                .child(title)
                .child(
                    cell(Some(size_w), true)
                        .whitespace_nowrap()
                        .text_color(p.text_2)
                        .child(x.size.map(bytes).unwrap_or_else(|| "\u{2014}".to_owned())),
                )
                .when(!narrow, |d| {
                    d.child(cell(Some(date_w), false).text_color(p.text_2).child(match x.pub_unix {
                        Some(t) => div()
                            .id(("rss-date", i))
                            .whitespace_nowrap()
                            .child(ago(t, now))
                            .tooltip(tip(full_date(t)))
                            .into_any_element(),
                        None => div().child("\u{2014}").into_any_element(),
                    }))
                })
                .child(
                    div()
                        .w(px(act_w))
                        .flex_shrink_0()
                        .pr(px(6.))
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(2.))
                        .children(page)
                        .children(like)
                        .child(take),
                );
            drawn.push((k, row.into_any_element()));
        }
        let list = div()
            .id("rss-rows")
            .track_focus(&self.walk.focus)
            .tab_index(0)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.item_key(e, window, cx)))
            .track_scroll(&self.items_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .col()
            .child(self.item_lines.list(part, drawn, &self.items_scroll, cx.entity_id()));
        div()
            .flex_1()
            .min_h_0()
            .col()
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .col()
                    .child(list)
                    .children(scroll_thumb(&self.items_scroll, p.line_2)),
            )
            .into_any_element()
    }

    pub(super) fn item(&self, key: u64) -> Option<RssItem> {
        let i = self.order.keys.iter().position(|k| *k == key)?;
        self.items.get(self.order.rows[i]).cloned()
    }

    pub(super) fn here(&self, x: &RssItem, cx: &Context<Self>) -> Option<Torrent> {
        self.have.find(offer(x), self.model.read(cx)).cloned()
    }

    /// Enter, a double click, the button: it downloads (`now`: without the add dialog), opens the
    /// page when the feed gives no more, or shows what is in the list.
    pub(super) fn act_on(&mut self, key: u64, now: bool, cx: &mut Context<Self>) {
        let Some(x) = self.item(key) else { return };
        self.walk.on = Some(key);
        self.mark_item_read(&x.id, cx);
        if let Some(t) = self.here(&x, cx) {
            self.model.update(cx, |m, cx| have::show(m, t.info_hash.clone(), cx));
        } else if x.page_link && !x.downloaded && !now {
            self.open_page(x.id, x.link, cx);
        } else {
            self.download(x.link, now, cx);
        }
        cx.notify();
    }

    /// ↓ in the filter: the articles take the keys, on the row chosen last or the first.
    fn enter_items(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (_, keys) = self.order(cx);
        let Some(first) = keys.first().copied() else { return };
        let on = self.walk.on.filter(|k| keys.contains(k)).unwrap_or(first);
        self.walk.choose(on);
        window.focus(&self.walk.focus, cx);
        cx.notify();
    }

    fn item_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.walk.focus.is_focused(window) {
            return;
        }
        let k = &e.keystroke;
        let (_, keys) = self.order(cx);
        let at = self.walk.on.and_then(|x| keys.iter().position(|k| *k == x));
        let act = offers::act_of(k, cx);
        if let Some(Act::Take { now }) = act {
            if let Some(x) = self.walk.on {
                self.act_on(x, now, cx);
            }
        } else if act == Some(Act::Menu) {
            let Some(i) = at else { return };
            let spot = self.item_lines.under(&self.items_scroll, i, ROW, |i| keys[i]);
            self.open_menu(Menu::Item(keys[i]), spot, true, window, cx);
        } else if k.modifiers.modified() && act.is_none() {
            return;
        } else {
            let page = (self.items_scroll.bounds().size.height.as_f32() / ROW) as usize;
            let key = if let Some(Act::Step(key)) = act { key } else { &k.key };
            match offers::step(key, at, keys.len(), page.saturating_sub(1)) {
                Some(Go::To(i)) => {
                    self.walk.choose(keys[i]);
                    cx.notify();
                }
                Some(Go::Out) => {
                    if let Some(i) = &self.inputs {
                        i.filter.update(cx, |s, cx| s.focus(window, cx));
                    }
                }
                None => return,
            }
        }
        cx.stop_propagation();
    }

    /// The lines of the open menu.
    pub(super) fn menu_lines(&mut self, cx: &mut Context<Self>) -> Vec<Option<Item<Self>>> {
        if self.popup.is_none() {
            return Vec::new();
        }
        match self.menu.clone() {
            Menu::Item(k) => self.item_menu(k, cx),
            Menu::Feed(id) => self.feed_menu(&id),
            Menu::Folder(path) => self.folder_menu(&path),
            Menu::MoveFeed(id) => self.move_menu(&id),
            Menu::Rule(id) => self.rule_menu(&id),
            Menu::Rules => self.rules_menu(),
        }
    }

    fn item_menu(&mut self, k: u64, cx: &mut Context<Self>) -> Vec<Option<Item<Self>>> {
        let Some(x) = self.item(k) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let (id, link) = (x.id.clone(), x.link.clone());
        if self.here(&x, cx).is_some() {
            out.push(Some(
                popup::item("rss-m-show", glyph::LIST, L("Show in the list", "Показать в списке"), move |t: &mut Self, _, cx| {
                    t.act_on(k, false, cx)
                })
                .keys("Enter"),
            ));
        } else {
            let get = if x.downloaded {
                L("Download again\u{2026}", "Скачать снова\u{2026}")
            } else {
                L("Download\u{2026}", "Скачать\u{2026}")
            };
            // A link that may be only a page is tried all the same: some feeds' links give the
            // .torrent without saying so in their address.
            let (i, l) = (id.clone(), link.clone());
            let line = popup::item("rss-m-get", glyph::DOWNLOAD, get, move |t: &mut Self, _, cx| {
                t.mark_item_read(&i, cx);
                t.download(l.clone(), false, cx)
            });
            out.push(Some(if x.page_link { line } else { line.keys("Enter") }));
            out.push(Some(
                popup::item("rss-m-get-now", glyph::FORCE, L("Download at once", "Скачать сразу"), move |t: &mut Self, _, cx| {
                    t.act_on(k, true, cx)
                })
                .keys("Ctrl+Enter"),
            ));
        }
        let i = id.clone();
        let next = next_words(super::rules::release(&x.title).is_series());
        out.push(Some(popup::item("rss-m-like", glyph::RSS, format!("{next}\u{2026}"), move |t: &mut Self, _, cx| {
            t.more_like(&i, cx)
        })));
        for (n, l) in other_links(&x).enumerate() {
            let name = match l.to_ascii_lowercase().starts_with("magnet:") {
                true => L("the magnet link in its text", "magnet-ссылку из текста").to_owned(),
                false => leaf(l.split(['?', '#']).next().unwrap_or(l)).to_owned(),
            };
            let (i, l) = (id.clone(), l.clone());
            let label = Lf!("Download {name}", "Скачать {name}");
            out.push(Some(popup::item(format!("rss-m-link-{n}"), glyph::DOWNLOAD, label, move |t: &mut Self, _, cx| {
                t.mark_item_read(&i, cx);
                t.download(l.clone(), false, cx)
            })));
        }
        out.push(None);
        let page = x.info_url.clone().filter(|u| is_web(u)).or_else(|| Some(link.clone()).filter(|l| x.page_link && is_web(l)));
        if let Some(url) = page {
            let i = id.clone();
            let line = popup::item("rss-m-page", glyph::OPEN, L("Open its page", "Открыть страницу раздачи"), move |t: &mut Self, _, cx| {
                t.open_page(i.clone(), url.clone(), cx)
            });
            out.push(Some(if x.page_link { line.keys("Enter") } else { line }));
        }
        let title = x.title.clone();
        out.push(Some(popup::item("rss-m-clink", glyph::LINK, L("Copy link", "Скопировать ссылку"), move |t: &mut Self, _, cx| {
            t.copy_text(link.clone(), L("Link copied", "Ссылка скопирована").to_owned(), cx)
        })));
        out.push(Some(popup::item("rss-m-cname", glyph::COPY, L("Copy name", "Скопировать название"), move |t: &mut Self, _, cx| {
            t.copy_text(title.clone(), L("Name copied", "Название скопировано").to_owned(), cx)
        })));
        if !x.read {
            out.push(Some(popup::item("rss-m-seen", glyph::READ_ALL, L("Mark as read", "Отметить прочитанной"), move |t: &mut Self, _, cx| {
                t.mark_item_read(&id, cx)
            })));
        }
        out
    }
}
