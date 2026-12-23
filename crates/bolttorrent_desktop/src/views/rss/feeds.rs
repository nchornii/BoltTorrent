//! The feeds beside the articles: a line each with the number of its new ones. What is done with
//! a feed or a folder is in its menu; the box for a new one's address comes in place of its button.

use std::rc::Rc;

use gpui_kit::component::input::Escape;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ElementId, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{
    Entry, Field, Menu, Renaming, RssView, folder_name, ibtn, in_folder, intervals, is_feed_url,
    source_error, text_box, tree, without_folder,
};
use crate::{
    api::{FeedOp, RssFeed},
    app::CloseTop,
    format::duration,
    i18n::{L, Lf},
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::{
        dialogs::{Btn, Size, btn, field_err, glyph_el, press_shade, scroll_thumb, select, spinner, tip},
        offers,
        popup::{self, Item, Popup},
    },
};

/// What a line of the feeds is and shows.
struct Line {
    id: SharedString,
    name: SharedString,
    tip: Option<String>,
    icon: Option<char>,
    /// The icon warns, or the feed is not checked.
    warns: bool,
    dim: bool,
    depth: usize,
    unread: u32,
    on: bool,
    /// What it is of; None: all feeds, which has no menu.
    of: Option<Menu>,
}

impl RssView {
    pub(super) fn rail(&mut self, w: f32, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let feeds = self.feeds.clone().unwrap_or_default();
        // A folder being removed is drawn as gone while «Вернуть» is offered.
        let (folders, feeds) = match &self.folder_going {
            Some((path, _)) => without_folder(&self.folders, &feeds, path),
            None => (self.folders.clone(), feeds),
        };
        let mut list = div()
            .id("rss-feeds")
            .track_scroll(&self.feeds_scroll)
            .key_scroll(&self.feeds_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .col()
            .gap(px(1.));
        if self.adding_folder
            && let Some(i) = &self.inputs
        {
            let focused = i.new_folder.focus_handle(cx).contains_focused(window, cx);
            list = list.child(
                div()
                    .flex_shrink_0()
                    .py(px(2.))
                    // Esc gives up the new folder, not the whole window (whichever of the box's
                    // Esc and the window's comes first).
                    .on_action(cx.listener(|this, _: &Escape, _, cx| this.cancel_new_folder(cx)))
                    .on_action(cx.listener(|this, _: &CloseTop, _, cx| this.cancel_new_folder(cx)))
                    .child(text_box(&i.new_folder, focused, false, false, p)),
            );
        }
        for entry in tree(&folders, &feeds) {
            let (what, line) = match entry {
                Entry::Folder { path, depth } => {
                    let inside = feeds.iter().filter(|f| in_folder(&f.folder, &path));
                    let line = Line {
                        id: format!("rss-fo-{path}").into(),
                        name: folder_name(&path).to_owned().into(),
                        tip: None,
                        icon: Some(glyph::FOLDER),
                        warns: false,
                        dim: false,
                        depth,
                        unread: inside.map(|f| f.unread).sum(),
                        on: self.feed.is_none() && self.folder.as_deref() == Some(path.as_str()),
                        of: Some(Menu::Folder(path.clone())),
                    };
                    (vec![Renaming::Folder(path)], line)
                }
                Entry::Feed { index, depth } => {
                    let f = &feeds[index];
                    let mut tip = f.name.clone();
                    if let Some(e) = &f.error {
                        tip = format!("{tip}\n{}", source_error(e));
                    } else if !f.enabled {
                        tip = format!("{tip}\n{}", L("Not checked", "Не проверяется"));
                    }
                    let line = Line {
                        id: format!("rss-f-{index}").into(),
                        name: f.name.clone().into(),
                        tip: Some(tip),
                        icon: Some(if f.error.is_some() { glyph::WARNING } else { glyph::RSS }),
                        warns: f.error.is_some(),
                        dim: !f.enabled,
                        depth,
                        unread: f.unread,
                        on: self.feed.as_deref() == Some(f.id.as_str()),
                        of: Some(Menu::Feed(f.id.clone())),
                    };
                    (vec![Renaming::Feed(f.id.clone()), Renaming::Address(f.id.clone())], line)
                }
            };
            if self.renaming.as_ref().is_some_and(|r| what.contains(r))
                && let Some(b) = self.rename_box(line.depth, window, p, cx)
            {
                list = list.child(b);
                continue;
            }
            let asked = match &line.of {
                Some(Menu::Feed(id)) if self.confirm.as_ref() == Some(id) => {
                    feeds.iter().find(|f| &f.id == id).cloned()
                }
                _ => None,
            };
            list = list.child(self.line(line, p, cx));
            if let Some(f) = asked {
                list = list.child(self.ask_remove(&f, p, cx));
            }
        }
        list = list.child(self.add_place(window, p, cx));

        let all = Line {
            id: "rss-f-all".into(),
            name: L("All feeds", "Все ленты").into(),
            tip: None,
            icon: None,
            warns: false,
            dim: false,
            depth: 0,
            unread: feeds.iter().map(|f| f.unread).sum(),
            on: self.feed.is_none() && self.folder.is_none(),
            of: None,
        };
        div()
            .w(px(w))
            .flex_shrink_0()
            .min_h_0()
            .col()
            .pt(px(8.))
            .pr(px(12.))
            .border_r_1()
            .border_color(p.line)
            .child(div().flex_shrink_0().mb(px(1.)).child(self.line(all, p, cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .col()
                    .child(list)
                    .children(scroll_thumb(&self.feeds_scroll, p.line_2)),
            )
            .child(self.rail_foot(feeds.is_empty(), window, p, cx))
    }

    pub(super) fn mins(&self, cx: &Context<Self>) -> u32 {
        self.model.read(cx).app.as_ref().map_or(30, |a| a.rss_refresh_mins)
    }

    /// How often the feeds are checked, checking them now, and a new folder.
    fn rail_foot(&mut self, empty: bool, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mins = self.mins(cx);
        let every = intervals(mins);
        let labels: Vec<String> = every.iter().map(|m| duration(u64::from(*m) * 60)).collect();
        let chosen = every.iter().position(|m| *m == mins).unwrap_or(0);
        let sel = select(
            "rss-every",
            &labels,
            chosen,
            28.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(move |this: &mut Self, n, _, cx| this.set_interval(every[n], cx)),
            self.menus.open == Some("rss-every"),
        );
        let off = empty || self.refreshing.is_some();
        let refresh = if self.refreshing.is_some() {
            div().size(px(28.)).middle().child(spinner("rss-spin-all", 16., p)).into_any_element()
        } else {
            ibtn("rss-refresh-all", glyph::REFRESH, 28., L("Check all feeds now", "Проверить все ленты сейчас"), off, p)
                .when(!off, |b| b.on_click(cx.listener(|this, _, _, cx| this.refresh(None, cx))))
                .into_any_element()
        };
        div()
            .flex_shrink_0()
            .pt(px(8.))
            .pb(px(2.))
            .border_t_1()
            .border_color(p.line)
            .row(2.)
            .child(
                div()
                    .flex_shrink_0()
                    .pr(px(6.))
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(L("Every", "Раз в")),
            )
            .child(
                div()
                    .id("rss-every-t")
                    .tooltip(tip(L("How often the feeds are checked", "Как часто проверять ленты")))
                    .child(sel),
            )
            .child(refresh)
            .child(div().flex_1())
            .child(
                ibtn("rss-new-folder", glyph::NEW_FOLDER, 28., L("New folder", "Новая папка"), false, p)
                    .on_click(cx.listener(|this, _, _, cx| this.start_folder(None, cx))),
            )
    }

    fn line(&self, l: Line, p: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let key = l.id.clone();
        let lit = self.hovered_feed.as_deref() == Some(key.as_ref());
        let (hover, press) = (p.raise, p.raise_3);
        let (pick, menu, by_key) = (l.of.clone(), l.of.clone(), l.of.clone());
        let name = l.id.clone();
        div()
            .id(ElementId::from(l.id.clone()))
            .debug_selector(move || name.to_string())
            .relative()
            .flex_shrink_0()
            .h(px((30. * theme::fs(13.).as_f32() / 13.).round()))
            .pl(px(8. + l.depth as f32 * 14.))
            .pr(px(4.))
            .rounded(theme::r(6.))
            .row(8.)
            .cursor_pointer()
            .key_stop()
            .text(13., 18.)
            .map(|d| match l.on {
                true => d
                    .bg(theme::picked_bg(p))
                    .child(div().absolute().left_0().top(px(6.)).bottom(px(6.)).w(px(2.)).rounded_full().bg(p.k)),
                false => d.hover(move |s| s.bg(hover)).active(move |s| s.bg(press)),
            })
            .when_some(l.tip, |d, t| d.tooltip(tip(t)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                let now = over.then(|| key.to_string());
                if *over || this.hovered_feed.as_deref() == Some(key.as_ref()) {
                    this.hovered_feed = now;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                (this.feed, this.folder) = match &pick {
                    Some(Menu::Feed(id)) => (Some(id.clone()), None),
                    Some(Menu::Folder(path)) => (None, Some(path.clone())),
                    _ => (None, None),
                };
                this.confirm = None;
                this.walk.on = None;
                this.items_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
                cx.notify();
            }))
            .when_some(menu, |d, m| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        this.open_menu(m.clone(), e.position, false, window, cx)
                    }),
                )
            })
            .when_some(by_key, |d, m| {
                d.on_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                    if offers::act_of(&e.keystroke, cx) == Some(offers::Act::Menu) {
                        cx.stop_propagation();
                        let at = this.feeds_scroll.bounds().origin + gpui_kit::point(px(40.), px(40.));
                        this.open_menu(m.clone(), at, true, window, cx);
                    }
                }))
            })
            .when_some(l.icon, |d, g| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_color(if l.warns { p.amber } else { p.text_3 })
                        .child(glyph_el(g, 16.)),
                )
            })
            .child(
                div()
                    .rest()
                    .truncate()
                    .font_weight(if l.unread > 0 { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .text_color(if l.dim { p.text_3 } else { p.text })
                    .child(l.name),
            )
            // The number of the new ones; under the pointer the button of the menu, in its place.
            .child(match l.of {
                Some(m) if lit => ibtn(
                    SharedString::from(format!("{}-more", l.id)),
                    glyph::MORE,
                    26.,
                    L("More", "Ещё"),
                    false,
                    p,
                )
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_menu(m.clone(), e.position(), false, window, cx)
                }))
                .into_any_element(),
                _ => div()
                    .flex_shrink_0()
                    .pr(px(6.))
                    .text_size(theme::fs(12.))
                    .font_features(theme::tnum())
                    .text_color(p.text_2)
                    .when(l.unread > 0, |d| d.child(l.unread.to_string()))
                    .into_any_element(),
            })
    }

    /// The box a feed or folder is renamed in, in its place; or a feed's address changed.
    fn rename_box(&self, depth: usize, window: &Window, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let i = self.inputs.as_ref()?;
        let focused = i.rename.focus_handle(cx).contains_focused(window, cx);
        let mono = matches!(self.renaming, Some(Renaming::Address(_)));
        Some(
            div()
                .flex_shrink_0()
                .pl(px(depth as f32 * 14.))
                .py(px(2.))
                // Esc keeps the old name and leaves the window open (whichever of the box's Esc
                // and the window's comes first).
                .on_action(cx.listener(|this, _: &Escape, _, cx| this.cancel_rename(cx)))
                .on_action(cx.listener(|this, _: &CloseTop, _, cx| this.cancel_rename(cx)))
                .child(text_box(&i.rename, focused, false, mono, p)),
        )
    }

    /// «Удалить»: its items go too, so it is asked once, under the feed.
    fn ask_remove(&self, f: &RssFeed, p: &Palette, cx: &mut Context<Self>) -> Div {
        let (id, name) = (f.id.clone(), f.name.clone());
        div()
            .debug_selector(|| "rss-ask-remove".into())
            .flex_shrink_0()
            .col()
            .gap(px(8.))
            .my(px(4.))
            .p(px(10.))
            .rounded(theme::r(8.))
            .bg(p.red.opacity(0.10))
            .text(12., 17.)
            .text_color(p.text)
            .child(L(
                "Remove this feed and its items? Downloads stay.",
                "Удалить ленту и её записи? Загрузки останутся.",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        btn("rss-rm-yes", Btn::Danger, Size::Sm, None, L("Remove", "Удалить"), false, p)
                            .on_click(cx.listener(move |this, _, _, cx| this.remove(id.clone(), name.clone(), cx))),
                    )
                    .child(btn("rss-rm-no", Btn::Ghost, Size::Sm, None, L("Cancel", "Отмена"), false, p).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.confirm = None;
                            cx.notify();
                        }),
                    )),
            )
    }

    /// «+ Добавить ленту», or the box for its address.
    fn add_place(&self, window: &Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.add_open {
            return self.add_form(window, p, cx).mt(px(4.)).into_any_element();
        }
        let (hover, press) = (p.raise, press_shade(p.surface, p.raise, p));
        div()
            .named("rss-add-open")
            .flex_shrink_0()
            .h(px((30. * theme::fs(13.).as_f32() / 13.).round()))
            .pl(px(8.))
            .rounded(theme::r(6.))
            .row(8.)
            .cursor_pointer()
            .key_stop()
            .text_size(theme::fs(13.))
            .text_color(p.text_2)
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(press))
            .child(glyph_el(glyph::ADD, 16.))
            .child(L("Add a feed", "Добавить ленту"))
            .on_click(cx.listener(|this, _, _, cx| this.start_add(cx)))
            .into_any_element()
    }

    /// The box for a feed's address, with «Добавить». Its name comes from the feed.
    pub(super) fn add_form(&self, window: &Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let Some(i) = &self.inputs else {
            return div();
        };
        let focused = i.add_url.focus_handle(cx).contains_focused(window, cx);
        div()
            .debug_selector(|| "rss-add-form".into())
            .flex_shrink_0()
            .col()
            .gap(px(8.))
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.cancel_add(cx)))
            .on_action(cx.listener(|this, _: &CloseTop, _, cx| this.cancel_add(cx)))
            .child(text_box(&i.add_url, focused, self.add_err.is_some(), true, p))
            .when_some(self.add_err.clone(), |d, e| d.child(field_err(e, p)))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        btn(
                            "rss-add",
                            Btn::Primary,
                            Size::Sm,
                            None,
                            if self.adding { L("Adding\u{2026}", "Добавляем\u{2026}") } else { L("Add", "Добавить") },
                            self.adding,
                            p,
                        )
                        .when(!self.adding, |b| b.on_click(cx.listener(|this, _, _, cx| this.submit_feed(cx)))),
                    )
                    .when(self.add_open, |d| {
                        d.child(
                            btn("rss-add-no", Btn::Ghost, Size::Sm, None, L("Cancel", "Отмена"), false, p)
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_add(cx))),
                        )
                    }),
            )
    }

    /// Opens the box for a new feed, with the address copied last if that is a feed's.
    pub(super) fn start_add(&mut self, cx: &mut Context<Self>) {
        self.add_open = true;
        self.add_err = None;
        self.renaming = None;
        self.adding_folder = false;
        let copied = cx.read_from_clipboard().and_then(|c| c.text()).map(|t| t.trim().to_owned());
        let known = |u: &str| self.feeds.iter().flatten().any(|f| f.url == u);
        self.pending_url = Some(copied.filter(|u| looks_like_a_feed(u) && !known(u)).unwrap_or_default());
        self.focus_next = Some(Field::AddUrl);
        cx.notify();
    }

    fn cancel_add(&mut self, cx: &mut Context<Self>) {
        self.add_open = false;
        self.add_err = None;
        self.clear_add = true;
        self.focus_dialog = true;
        cx.notify();
    }

    /// The box for a new folder, inside `parent`.
    fn start_folder(&mut self, parent: Option<String>, cx: &mut Context<Self>) {
        self.feed = None;
        self.folder = parent;
        self.adding_folder = true;
        self.renaming = None;
        self.focus_next = Some(Field::NewFolder);
        // The box opens at the top of the list: in sight even when it was scrolled.
        self.feeds_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        cx.notify();
    }

    pub(super) fn open_menu(
        &mut self,
        of: Menu,
        at: Point<Pixels>,
        by_key: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = of;
        self.menu_at = at;
        self.popup = Some(Popup::new(at, by_key, window, cx));
        cx.notify();
    }

    pub(super) fn feed_menu(&self, id: &str) -> Vec<Option<Item<Self>>> {
        let Some(f) = self.feeds.iter().flatten().find(|f| f.id == id).cloned() else {
            return Vec::new();
        };
        let (up, down) = self.feed_moves(id);
        let of = |f: &RssFeed| f.id.clone();
        let (a, b, c, d, e, g, h, i, j) =
            (of(&f), of(&f), of(&f), of(&f), of(&f), of(&f), of(&f), of(&f), of(&f));
        let (url, on) = (f.url.clone(), f.enabled);
        let mut out = vec![
            Some(popup::item("rss-m-now", glyph::REFRESH, L("Check now", "Проверить сейчас"), move |t: &mut Self, _, cx| {
                t.refresh(Some(a.clone()), cx)
            })
            .off(self.refreshing.is_some())),
            Some(popup::item("rss-m-read", glyph::READ_ALL, L("Mark all as read", "Отметить всё прочитанным"), move |t: &mut Self, _, cx| {
                let op = FeedOp::MarkRead { item: None, feed: Some(b.clone()), folder: None };
                t.feed_op(op, cx)
            })
            .off(f.unread == 0)),
            None,
            Some(popup::item("rss-m-ren", glyph::RENAME, L("Rename", "Переименовать"), move |t: &mut Self, _, cx| {
                t.start_rename(Renaming::Feed(c.clone()), cx)
            })),
            Some(popup::item("rss-m-url", glyph::LINK, L("Change the address\u{2026}", "Изменить адрес\u{2026}"), move |t: &mut Self, _, cx| {
                t.start_rename(Renaming::Address(d.clone()), cx)
            })),
            Some(popup::item("rss-m-copy", glyph::COPY, L("Copy the address", "Скопировать адрес"), move |t: &mut Self, _, cx| {
                t.copy_text(url.clone(), L("Feed address copied", "Адрес ленты скопирован").to_owned(), cx)
            })),
            None,
        ];
        if !self.folders.is_empty() {
            out.push(Some(popup::item("rss-m-move", glyph::MOVE, L("Move to a folder\u{2026}", "Переместить в папку\u{2026}"), move |t: &mut Self, window, cx| {
                // Its list comes where this menu was.
                t.open_menu(Menu::MoveFeed(e.clone()), t.menu_at, true, window, cx)
            })));
        }
        if up || down {
            out.push(Some(popup::item("rss-m-up", glyph::QUEUE_UP, L("Move up", "Выше"), move |t: &mut Self, _, cx| t.move_feed(g.clone(), true, cx)).off(!up)));
            out.push(Some(popup::item("rss-m-down", glyph::QUEUE_DOWN, L("Move down", "Ниже"), move |t: &mut Self, _, cx| t.move_feed(h.clone(), false, cx)).off(!down)));
        }
        let (g, words) = if on {
            (glyph::PAUSE, L("Stop checking", "Не проверять"))
        } else {
            (glyph::PLAY, L("Check again", "Снова проверять"))
        };
        out.push(Some(popup::item("rss-m-on", g, words, move |t: &mut Self, _, cx| t.set_enabled(i.clone(), !on, cx))));
        out.push(None);
        out.push(Some(popup::item("rss-m-del", glyph::DELETE, L("Remove the feed", "Удалить ленту"), move |t: &mut Self, _, cx| {
            t.confirm = Some(j.clone());
            cx.notify();
        })
        .danger()));
        out
    }

    pub(super) fn folder_menu(&self, path: &str) -> Vec<Option<Item<Self>>> {
        let (up, down) = self.folder_moves(path);
        let unread = self.feeds.iter().flatten().any(|f| in_folder(&f.folder, path) && f.unread > 0);
        let of = || path.to_owned();
        let (a, b, c, d, e, g) = (of(), of(), of(), of(), of(), of());
        let mut out = vec![
            Some(popup::item("rss-m-read", glyph::READ_ALL, L("Mark all as read", "Отметить всё прочитанным"), move |t: &mut Self, _, cx| {
                let op = FeedOp::MarkRead { item: None, feed: None, folder: Some(a.clone()) };
                t.feed_op(op, cx)
            })
            .off(!unread)),
            None,
            Some(popup::item("rss-m-ren", glyph::RENAME, L("Rename", "Переименовать"), move |t: &mut Self, _, cx| {
                t.start_rename(Renaming::Folder(b.clone()), cx)
            })),
            Some(popup::item("rss-m-in", glyph::NEW_FOLDER, L("New folder inside", "Новая папка внутри"), move |t: &mut Self, _, cx| {
                t.start_folder(Some(c.clone()), cx)
            })),
        ];
        if up || down {
            out.push(Some(popup::item("rss-m-up", glyph::QUEUE_UP, L("Move up", "Выше"), move |t: &mut Self, _, cx| t.move_folder(d.clone(), true, cx)).off(!up)));
            out.push(Some(popup::item("rss-m-down", glyph::QUEUE_DOWN, L("Move down", "Ниже"), move |t: &mut Self, _, cx| t.move_folder(e.clone(), false, cx)).off(!down)));
        }
        out.push(None);
        // Its feeds stay, one level up; the toast says so and offers it back.
        out.push(Some(popup::item("rss-m-del", glyph::DELETE, L("Remove the folder, keep its feeds", "Убрать папку, ленты оставить"), move |t: &mut Self, _, cx| {
            t.folder = None;
            t.remove_folder(g.clone(), cx)
        })));
        out
    }

    /// The folders a feed can go to; its own is not among them.
    pub(super) fn move_menu(&self, id: &str) -> Vec<Option<Item<Self>>> {
        let now = self.feeds.iter().flatten().find(|f| f.id == id).map(|f| f.folder.clone());
        let to = |n: usize, folder: String, label: String| {
            let id = id.to_owned();
            Some(popup::item(format!("rss-m-to-{n}"), glyph::FOLDER, label, move |t: &mut Self, _, cx| {
                let op = FeedOp::MoveFeed { id: id.clone(), folder: folder.clone(), before: None };
                t.feed_op(op, cx)
            }))
        };
        let mut out = Vec::new();
        if now.as_deref() != Some("") {
            out.push(to(0, String::new(), L("Out of folders", "Без папки").to_owned()));
        }
        for (n, f) in self.folders.iter().enumerate().filter(|(_, f)| now.as_ref() != Some(f)) {
            out.push(to(n + 1, f.clone(), f.replace('\\', " \u{203a} ")));
        }
        out
    }
}

/// An address that names a feed, so it may go into the box by itself.
fn looks_like_a_feed(u: &str) -> bool {
    let low = u.to_ascii_lowercase();
    is_feed_url(u) && ["rss", "feed", "atom", ".xml", "torznab"].iter().any(|w| low.contains(w))
}

/// What a feed that does not open says over its articles.
pub(super) fn trouble(f: &RssFeed) -> Option<String> {
    let why = source_error(f.error.as_ref()?);
    let why = why.trim_end_matches(crate::i18n::STOPS);
    Some(match f.fails {
        0 | 1 => Lf!("This feed didn't open: {why}.", "Лента не открылась: {why}."),
        _ => Lf!(
            "This feed doesn't open: {why}. It is checked less often until it does.",
            "Лента не открывается: {why}. Пока так, проверяем её реже.",
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_feeds_address_goes_into_the_box() {
        assert!(looks_like_a_feed("https://distrowatch.com/news/torrents.xml"));
        assert!(looks_like_a_feed("https://showrss.info/user/1.RSS?magnets=true"));
        for no in ["https://example.org/film", "rss", "magnet:?xt=rss", "https://a b/rss"] {
            assert!(!looks_like_a_feed(no), "{no}");
        }
    }
}
