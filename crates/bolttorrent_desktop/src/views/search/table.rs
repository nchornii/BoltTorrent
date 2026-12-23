//! The results: name, size, seeds, where from and when, with one quiet button. Walked with the
//! arrow keys, Enter downloads, the right button has the rest.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, ClickEvent, ClipboardItem, Context, FontWeight, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{Menu, SearchView, SortKey, source_name};
use crate::{
    api::{SearchResult, Torrent},
    format::{bytes, when},
    i18n::{L, Lf},
    model::ToastTone,
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::{
        dialogs::{glyph_el, scroll_thumb, tip},
        have::{self, Offer},
        offers::{self, Act, Go, Take},
        popup::{self, Item, Popup},
        rss::{cell, full_date, ibtn, is_web, open_web, text_scale, th, thead, unix_now},
        search_filter as sf,
    },
};

/// A row of one line, until one was drawn.
const ROW: f32 = 42.;

fn offer(r: &SearchResult) -> Offer<'_> {
    Offer { link: &r.link, hash: r.info_hash.as_deref(), title: &r.title, size: r.size }
}

impl SearchView {
    pub(super) fn table(
        &mut self,
        rows: &Rc<Vec<usize>>,
        keys: &Rc<Vec<u64>>,
        body_w: f32,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The fixed columns as wide as their longest header or value; they grow with the text
        // size. The names take the rest.
        let s = text_scale();
        let (w_size, w_seed, w_date) = (84. * s, 72. * s, 92. * s);
        let w_take = offers::take_width() + 8.;
        let w_from = 144. * s;
        // Too little left for the names (960 px, larger text): from where and when go under the
        // name instead of having columns of their own.
        let narrow = body_w - (w_size + w_seed + w_date + w_take + 60. + w_from) < 280.;
        let w_act = if narrow { w_take } else { w_take + 60. };
        let now = unix_now();
        let head = self.head(w_size, w_seed, w_from, w_date, w_act, narrow, p, cx);

        let key = |i: usize| keys[i];
        if std::mem::take(&mut self.walk.reveal)
            && let Some(i) = self.walk.on.and_then(|k| keys.iter().position(|x| *x == k))
        {
            self.lines.reveal(&self.scroll, i, ROW, key);
        }
        let part = self.lines.part(&self.scroll, rows.len(), ROW, key, None, window);
        let mut drawn: Vec<(u64, AnyElement)> = Vec::with_capacity(part.range.len());
        let results = self.tabs.get(self.current).map_or(&[][..], |t| t.results.as_slice());
        let model = self.model.read(cx);
        // What each row in sight needs of the list, before the listeners borrow the window.
        let shown: Vec<(usize, SearchResult, Option<Torrent>)> = part
            .range
            .clone()
            .filter_map(|i| {
                let r = results.get(rows[i])?;
                Some((i, r.clone(), self.have.find(offer(r), model).cloned()))
            })
            .collect();
        for (i, r, here) in shown {
            let k = keys[i];
            let (on, lit) = (self.walk.on == Some(k), self.walk.lit(k));
            let from = source_name(&r.indexer).to_owned();
            let date = r.pub_unix.map(|t| when(t, now));
            let name = div()
                .id(("sx-name", i))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(theme::fs(18.))
                .text_color(if here.is_some() { p.text_2 } else { p.text })
                // Two lines tell releases apart; the whole of a longer name on hover.
                .line_clamp(2)
                .text_ellipsis()
                .child(r.title.clone())
                .when(r.title.chars().count() > 60, |d| d.tooltip(tip(r.title.clone())));
            let title = cell(None, false).pl(px(12.)).child(name).when(narrow, |c| {
                let line = match &date {
                    Some(d) => format!("{from} \u{b7} {d}"),
                    None => from.clone(),
                };
                c.child(
                    div()
                        .mt(px(1.))
                        .truncate()
                        .text(12., 16.)
                        .text_color(p.text_3)
                        .child(line),
                )
            });
            let dash = || div().text_color(p.text_3).child("\u{2014}");
            let seeds = match r.seeders {
                Some(n) => {
                    let said = match r.leechers {
                        Some(l) => Lf!("Seeds {n}, downloading {l}", "Сиды {n}, качают {l}"),
                        None => Lf!("Seeds {n}", "Сиды {n}"),
                    };
                    div()
                        .id(("sx-seeds", i))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if n == 0 { p.amber } else { p.text })
                        .child(n.to_string())
                        .tooltip(tip(if n == 0 {
                            L("Nobody has all of it now, so it may never finish", "Целиком сейчас нет ни у кого: может не докачаться").to_owned()
                        } else {
                            said
                        }))
                        .into_any_element()
                }
                None if r.plugin.is_none() && r.indexer == bolttorrent_services::ARCHIVE => dash()
                    .id(("sx-seeds", i))
                    .tooltip(tip(L(
                        "The site itself sends the files, no seeds are needed",
                        "Файлы отдаёт сам сайт, сиды не нужны",
                    )))
                    .into_any_element(),
                None => dash().into_any_element(),
            };
            let fetching = self.fetching.as_deref() == Some(r.link.as_str());
            let what = match &here {
                Some(t) => Take::Here(t),
                None if fetching => Take::Getting,
                None => Take::Get,
            };
            let take = offers::take(format!("sx-dl-{i}"), what, &r.title, lit, p)
                .when(!fetching, |b| b.on_click(cx.listener(move |this, _, _, cx| this.act_on(k, false, cx))));
            // A source's own words: only a web page is opened.
            let page = r.info_url.clone().filter(|u| lit && !narrow && is_web(u)).map(|url| {
                ibtn(("sx-page", i), glyph::OPEN, 28., L("Open its page", "Открыть страницу раздачи"), false, p)
                    .on_click(move |_, _, cx| open_web(&url, cx))
            });
            let follow = (lit && !narrow && self.follows(&r).is_some()).then(|| {
                let said = L("Download new episodes by themselves", "Качать новые серии самим");
                ibtn(("sx-follow", i), glyph::RSS, 28., said, false, p)
                    .debug_selector(move || format!("sx-follow-{i}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.follow(k, cx)))
            });
            let row = offers::row(("sx-r", i), on, p)
                .debug_selector(move || format!("sx-r-{i}"))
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
                        this.menu = Menu::Result(k);
                        this.popup = Some(Popup::new(e.position, false, window, cx));
                        cx.notify();
                    }),
                )
                .child(title)
                .child(
                    cell(Some(w_size), true)
                        .whitespace_nowrap()
                        .child(r.size.map_or_else(|| dash().into_any_element(), |b| div().child(bytes(b)).into_any_element())),
                )
                .child(cell(Some(w_seed), true).child(seeds))
                .when(!narrow, |d| {
                    d.child(
                        cell(Some(w_from), false).child(
                            div()
                                .id(("sx-ix", i))
                                .truncate()
                                .text_color(p.text_2)
                                .child(from.clone())
                                .tooltip(tip(from.clone())),
                        ),
                    )
                    .child(cell(Some(w_date), false).child(match (&date, r.pub_unix) {
                        (Some(d), Some(t)) => div()
                            .id(("sx-date", i))
                            .whitespace_nowrap()
                            .text_color(p.text_2)
                            .child(d.clone())
                            .tooltip(tip(full_date(t)))
                            .into_any_element(),
                        _ => dash().into_any_element(),
                    }))
                })
                .child(
                    div()
                        .w(px(w_act))
                        .flex_shrink_0()
                        .pr(px(6.))
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(2.))
                        .children(page)
                        .children(follow)
                        .child(take),
                );
            drawn.push((k, row.into_any_element()));
        }
        let body = div()
            .named("sx-rows")
            .track_focus(&self.walk.focus)
            .tab_index(0)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.row_key(e, window, cx)))
            .track_scroll(&self.scroll)
            .key_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .col()
            .child(self.lines.list(part, drawn, &self.scroll, cx.entity_id()));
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
                    .child(body)
                    .children(scroll_thumb(&self.scroll, p.line_2)),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn head(
        &self,
        w_size: f32,
        w_seed: f32,
        w_from: f32,
        w_date: f32,
        w_act: f32,
        narrow: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let desc = self.sort_desc;
        let sorted = |label: &str, key: SortKey, w: f32, right: bool| {
            let on = self.sort == key;
            let hover = p.text;
            div()
                .id(SharedString::from(format!("sx-th-{key:?}")))
                .w(px(w))
                .flex_shrink_0()
                .px(px(8.))
                .py(px(7.))
                .row(4.)
                .when(right, |d| d.justify_end())
                .cursor_pointer()
                .key_stop()
                .text_color(if on { p.text } else { p.text_3 })
                .hover(move |s| s.text_color(hover))
                // Before the label where that stands at the right: the figures under it stay in line.
                .when(on && right, |d| d.child(glyph_el(if desc { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_UP }, 12.)))
                .child(label.to_owned())
                .when(on && !right, |d| d.child(glyph_el(if desc { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_UP }, 12.)))
                // A click sorts by the column, biggest first; another turns the order round.
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.sort == key {
                        this.sort_desc = !this.sort_desc;
                    } else {
                        this.sort = key;
                        this.sort_desc = true;
                    }
                    cx.notify();
                }))
        };
        let size = sorted(L("Size", "Размер"), SortKey::Size, w_size, true);
        let seeds = sorted(L("Seeds", "Сиды"), SortKey::Seeders, w_seed, true);
        let date = (!narrow).then(|| sorted(L("Date", "Дата"), SortKey::Date, w_date, false));
        thead(p)
            .child(th(L("Name", "Название"), None, false).pl(px(12.)))
            .child(size)
            .child(seeds)
            .when(!narrow, |h| h.child(th(L("From", "Откуда"), Some(w_from), false)))
            .children(date)
            .child(div().w(px(w_act)).flex_shrink_0())
    }

    /// The torrent of the list that is this result.
    pub(super) fn here(&self, r: &SearchResult, cx: &Context<Self>) -> Option<Torrent> {
        self.have.find(offer(r), self.model.read(cx)).cloned()
    }

    /// Enter, a double click, the button: it downloads (`now`: without the add dialog), or shows
    /// what is in the list already.
    pub(super) fn act_on(&mut self, key: u64, now: bool, cx: &mut Context<Self>) {
        let Some(r) = self.result(key) else { return };
        self.walk.on = Some(key);
        match self.here(&r, cx) {
            Some(t) => {
                self.save_session(cx);
                self.model.update(cx, |m, cx| have::show(m, t.info_hash.clone(), cx));
            }
            None => self.download(r, now, cx),
        }
        cx.notify();
    }

    /// ↓ in the box: the results take the keys, on the row chosen last or the first.
    pub(super) fn enter_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (_, keys) = self.order();
        let Some(first) = keys.first().copied() else {
            // Nothing to walk: what was looked for before.
            if !self.history.is_empty() && self.tabs.is_empty() {
                // Under the box.
                let b = self.query.as_ref().map(|q| q.read(cx).input_bounds()).unwrap_or_default();
                let at = b.bottom_left() + gpui_kit::point(px(0.), px(6.));
                self.menu = Menu::History;
                self.popup = Some(Popup::new(at, true, window, cx));
                cx.notify();
            }
            return;
        };
        let on = self.walk.on.filter(|k| keys.contains(k)).unwrap_or(first);
        self.walk.choose(on);
        window.focus(&self.walk.focus, cx);
        cx.notify();
    }

    fn row_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.walk.focus.is_focused(window) {
            return;
        }
        let k = &e.keystroke;
        let (_, keys) = self.order();
        let now = self.walk.on.and_then(|x| keys.iter().position(|k| *k == x));
        let act = offers::act_of(k, cx);
        let plain = !k.modifiers.modified() || k.modifiers.shift && k.key.chars().count() == 1;
        if let Some(Act::Take { now }) = act {
            if let Some(x) = self.walk.on {
                self.act_on(x, now, cx);
            }
        } else if act == Some(Act::Menu) {
            let Some(i) = now else { return };
            let at = self.lines.under(&self.scroll, i, ROW, |i| keys[i]);
            self.menu = Menu::Result(keys[i]);
            self.popup = Some(Popup::new(at, true, window, cx));
            cx.notify();
        } else if !plain && act.is_none() {
            return;
        } else {
            let page = (self.scroll.bounds().size.height.as_f32() / ROW) as usize;
            let key = if let Some(Act::Step(key)) = act { key } else { &k.key };
            match offers::step(key, now, keys.len(), page.saturating_sub(1)) {
                Some(Go::To(i)) => {
                    self.walk.choose(keys[i]);
                    cx.notify();
                }
                Some(Go::Out) => self.focus_query(window, cx),
                None => {
                    // A letter starts the next query.
                    let typed = k.key_char.clone().filter(|c| c.chars().all(char::is_alphanumeric) && !c.is_empty());
                    let (Some(c), Some(q)) = (typed, self.query.clone()) else { return };
                    q.update(cx, |s, cx| {
                        s.set_value(c, window, cx);
                        s.focus(window, cx);
                    });
                }
            }
        }
        cx.stop_propagation();
    }

    fn copy(&mut self, text: String, said: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.model
            .update(cx, |m, cx| m.say(said.to_owned(), ToastTone::Ok, cx));
    }

    /// The lines of the open menu.
    pub(super) fn menu_lines(&mut self, cx: &mut Context<Self>) -> Vec<Option<Item<Self>>> {
        if self.popup.is_none() {
            return Vec::new();
        }
        match self.menu {
            Menu::Result(k) => self.result_menu(k, cx),
            Menu::History => {
                let line = |(i, q): (usize, &String)| {
                    let words = q.clone();
                    Some(popup::item(format!("sx-h-{i}"), glyph::HISTORY, sf::tab_label(q, 40), move |this: &mut Self, _, cx| {
                        this.pending_text = Some(words.clone());
                        this.focus_query = true;
                        this.run(Some(words.clone()), cx);
                    }))
                };
                self.history.iter().take(12).enumerate().map(line).collect()
            }
        }
    }

    fn result_menu(&mut self, k: u64, cx: &mut Context<Self>) -> Vec<Option<Item<Self>>> {
        let Some(r) = self.result(k) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if self.here(&r, cx).is_some() {
            out.push(Some(
                popup::item("sx-m-show", glyph::LIST, L("Show in the list", "Показать в списке"), move |this: &mut Self, _, cx| {
                    this.act_on(k, false, cx)
                })
                .keys("Enter"),
            ));
        } else {
            out.push(Some(
                popup::item("sx-m-get", glyph::DOWNLOAD, L("Download\u{2026}", "Скачать\u{2026}"), move |this: &mut Self, _, cx| {
                    this.act_on(k, false, cx)
                })
                .keys("Enter"),
            ));
            out.push(Some(
                popup::item("sx-m-now", glyph::FORCE, L("Download at once", "Скачать сразу"), move |this: &mut Self, _, cx| {
                    this.act_on(k, true, cx)
                })
                .keys("Ctrl+Enter"),
            ));
        }
        if self.follows(&r).is_some() {
            out.push(Some(popup::item("sx-m-follow", glyph::RSS, L("Download new episodes\u{2026}", "Качать новые серии\u{2026}"), move |this: &mut Self, _, cx| {
                this.follow(k, cx)
            })));
        }
        out.push(None);
        if let Some(url) = r.info_url.clone().filter(|u| is_web(u)) {
            out.push(Some(popup::item("sx-m-page", glyph::OPEN, L("Open its page", "Открыть страницу раздачи"), move |_: &mut Self, _, cx| {
                open_web(&url, cx)
            })));
        }
        let (link, title) = (r.link.clone(), r.title.clone());
        out.push(Some(popup::item("sx-m-link", glyph::LINK, L("Copy link", "Скопировать ссылку"), move |this: &mut Self, _, cx| {
            this.copy(link.clone(), L("Link copied", "Ссылка скопирована"), cx)
        })));
        out.push(Some(popup::item("sx-m-name", glyph::COPY, L("Copy name", "Скопировать название"), move |this: &mut Self, _, cx| {
            this.copy(title.clone(), L("Name copied", "Название скопировано"), cx)
        })));
        out
    }
}
