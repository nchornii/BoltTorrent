//! The one row over the list. On the left the view, rows or a table, which is always there, and what
//! is shown: the filters by state, the category. On the right the order and the search in the list.
//! Then, apart, what brings new torrents: Search, RSS, Add. While several rows are picked the commands for them stand in
//! its place, all but the search box, which narrows what is picked.
//!
//! It stays one row at every width (`fit`): words go before chips, chips go behind «More».

use std::collections::HashSet;

use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, Torrent},
    format::bytes,
    i18n::{L, Lf},
    model::{Filter, Gate, SortKey, ViewMode},
    motion,
    theme::{self, Palette, glyph},
    views::details::{many::panel_speaks_of_many, ui::seg},
};

use super::{
    Frame, ListView, PopupKind, SEARCH, SearchEscape, actions,
    menu::{Cat, RowAct},
    sort::{filter_label_in, pauses, sort_label_in, starts},
    tracker_lines,
    ui::{self, Variant, button, icon, icon_button, quiet_icon, text_width, tip},
};

/// How high the row is; the bar of the picked is as tall, so nothing under it moves.
fn height() -> f32 {
    theme::ctl(34.).as_f32().max(34.)
}

/// The search box: wide with its shortcut, narrow without it, and the least.
const SEARCH_W: f32 = 196.;
const SEARCH_TIGHT: f32 = 148.;
const SEARCH_MIN: f32 = 104.;
/// Between two parts, two chips, and before the ways to something new.
const GAP: f32 = 6.;
const CHIP_GAP: f32 = 2.;
const APART: f32 = 14.;
/// A round button without a word.
const ROUND: f32 = 28.;
/// No name of a category or a tracker takes more.
const CAT_MOST: f32 = 150.;

/// A view as the switch has it: its button, the glyph, the name.
type View = (&'static str, char, ViewMode, fn() -> &'static str);
const VIEWS: [View; 2] = [
    ("list-rows", glyph::LIST, ViewMode::Rows, || L("Rows", "Строки")),
    ("list-table", glyph::TABLE, ViewMode::Table, || L("Table", "Таблица")),
];

/// A part that has a word and can do without it.
type Word = (f32, f32);

/// How wide the header's parts are, in the user's font and text size.
#[derive(Clone, Debug, Default)]
struct Widths {
    list: f32,
    /// The switch of the view, with its words or its two glyphs alone.
    view: Word,
    /// Each chip in its order; the chosen one, and the errors' chip if it has any.
    chips: Vec<f32>,
    on: usize,
    errors: Option<usize>,
    /// «More» alone, with the errors' dot, and showing the chosen filter instead.
    more: f32,
    more_errors: f32,
    more_on: f32,
    /// The chosen category with its name, or its button alone.
    cat: Option<Word>,
    /// The order, which says its name when it is not the usual one.
    sort: Word,
    find: Option<Word>,
    rss: Option<Word>,
    create: Option<Word>,
    /// Seeding, beside Add; Add itself.
    seed: f32,
    add: f32,
}

/// What the header keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    chips: usize,
    search: f32,
    view: bool,
    rss: bool,
    create: bool,
    find: bool,
    sort: bool,
    cat: bool,
}

impl Widths {
    fn chips(&self, k: usize) -> f32 {
        let n = self.chips.len();
        if n == 0 {
            return 0.;
        }
        let shown: f32 = self.chips[..k].iter().map(|w| w + CHIP_GAP).sum();
        let hidden_error = self.errors.is_some_and(|i| i >= k && i != self.on);
        let more = if k == n {
            -CHIP_GAP
        } else if self.on >= k {
            // The chosen filter on «More», and the errors' dot beside it.
            self.more_on + if hidden_error { 12. } else { 0. }
        } else if hidden_error {
            self.more_errors
        } else {
            self.more
        };
        shown + more + GAP
    }

    fn total(&self, f: &Fit) -> f32 {
        let pick = |w: Word, word: bool| if word { w.0 } else { w.1 };
        let part = |w: Option<Word>, word: bool| w.map_or(0., |w| pick(w, word) + GAP);
        pick(self.view, f.view)
            + GAP
            + self.chips(f.chips)
            + part(self.cat, f.cat)
            + pick(self.sort, f.sort)
            + GAP
            + f.search
            + APART
            + part(self.find, f.find)
            + part(self.rss, f.rss)
            + part(self.create, f.create)
            + self.seed
            + self.add
    }
}

/// Short of room, in this order: the view keeps its glyphs alone; the search box narrows; RSS, "Create
/// .torrent", Search and the order lose their words; the search box narrows to its least; the last
/// chips go behind «More» (which shows the chosen filter when it is one of them); the category keeps
/// its mark alone.
fn fit(w: &Widths) -> Fit {
    let mut f = Fit {
        chips: w.chips.len(),
        search: SEARCH_W,
        view: true,
        rss: true,
        create: true,
        find: true,
        sort: true,
        cat: true,
    };
    let steps: [fn(&mut Fit); 6] = [
        |f| f.view = false,
        |f| f.search = SEARCH_TIGHT,
        |f| f.rss = false,
        |f| f.create = false,
        |f| f.find = false,
        |f| f.sort = false,
    ];
    for drop in steps {
        if w.total(&f) <= w.list {
            return f;
        }
        drop(&mut f);
    }
    let least = |f: &Fit| Fit { search: SEARCH_MIN, ..*f };
    while w.total(&least(&f)) > w.list && f.chips > 0 {
        f.chips -= 1;
    }
    if w.total(&least(&f)) > w.list {
        f.cat = false;
    }
    f.search = (f.search - (w.total(&f) - w.list).max(0.)).max(SEARCH_MIN);
    f
}

impl ListView {
    /// The row over the list; `None` over an empty one, whose middle has the same ways in.
    pub(super) fn render_header(
        &mut self,
        f: &Frame,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if f.all.is_empty() && f.search.is_empty() {
            return None;
        }
        // The panel has the commands for what is picked, for one of them as for many.
        let m = self.model.read(cx);
        let panel = panel_speaks_of_many(m)
            || f.picked.len() == 1 && m.tablo_panel() && m.selected_torrent().is_some();
        let picked = !f.picked.is_empty() && !panel;
        // The bar rises in where the header was; picked from the keyboard, it is simply there.
        let shown = motion::tween_unless(
            window,
            cx,
            "bulk-bar",
            if picked { 1. } else { 0. },
            motion::POP_IN,
            self.kbd,
        );
        let row = div()
            .debug_selector(|| "list-header".into())
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(GAP))
            .h(px(height()));
        let (what, how, more) = if picked {
            let bar = self.render_bulk(f, SEARCH_TIGHT, p, window, cx);
            let bar = motion::rise_by(bar, shown, 6.).into_any_element();
            (bar, None, None)
        } else {
            let (w, chips) = self.measure(f, window, cx);
            let fit = fit(&w);
            let view = self.view_switch(f, fit.view, p, cx);
            let what = self.what_is_shown(f, &chips, &w, &fit, p, window, cx);
            let what = div().flex().flex_shrink_0().items_center().gap(px(GAP)).child(view).child(what).into_any_element();
            let how = self.order_button(f, fit.sort, p, cx);
            let search = self.search_box(fit.search, p, window, cx);
            let how = div().flex().flex_shrink_0().items_center().gap(px(GAP)).child(how).child(search);
            (what, Some(how), Some(self.ways_to_new(f, &fit, p, cx)))
        };
        let search = picked.then(|| self.search_box(SEARCH_TIGHT, p, window, cx));
        Some(
            row.child(what)
                .when(!picked, |d| d.child(div().flex_1()))
                .children(how)
                .children(search)
                .children(more)
                .into_any_element(),
        )
    }

    fn chips_of(f: &Frame) -> Vec<(Filter, usize)> {
        // «Все 4» beside «Отдают 4» divides nothing: the chips come when there are two groups.
        if f.chips.len() < 3 && f.filter == Filter::All { Vec::new() } else { f.chips.to_vec() }
    }

    /// The order's words when it is not the usual one, with its arrow when it is turned round.
    fn order_words(f: &Frame) -> Option<String> {
        let usual = f.order.by == SortKey::State && !f.order.turned;
        (!usual).then(|| {
            let name = sort_label_in(f.scope, f.order.by);
            if f.order.turned { format!("{name} ↑") } else { name.to_owned() }
        })
    }

    fn measure(
        &self,
        f: &Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Widths, Vec<(Filter, usize)>) {
        let chips = Self::chips_of(f);
        let list = self.list_width(window, cx);
        let tw = |s: &str, size: f32, w: FontWeight| text_width(window, s, theme::fs(size), w);
        let on = chips.iter().position(|(fk, _)| *fk == f.filter).unwrap_or(0);
        // The errors stay in sight: hidden behind «More», they light a red dot on it.
        let errors = chips.iter().position(|(fk, n)| *fk == Filter::Attention && *n > 0);
        let chip_w = |label: &str, n: Option<usize>| {
            22. + tw(label, 12., FontWeight::MEDIUM)
                + n.map_or(0., |n| 6. + tw(&"0".repeat(n.to_string().len()), 12., FontWeight::MEDIUM))
        };
        let widths = chips.iter().map(|&(fk, n)| chip_w(filter_label_in(f.scope, fk), Some(n))).collect();
        let (on_fk, on_n) = chips.get(on).copied().unwrap_or((f.filter, 0));
        let more = chip_w(more_label(), None) + 6. + 12.;
        let more_on = chip_w(filter_label_in(f.scope, on_fk), Some(on_n)) + 6. + 12.;
        let cat = self.has_cats(f, cx).then(|| match &self.cat {
            Cat::All => (ROUND, ROUND),
            c => (
                (22. + 16. + 6. + 6. + 12. + tw(&c.label(), 12., FontWeight::MEDIUM)).min(CAT_MOST),
                22. + 16. + 6. + 12.,
            ),
        });
        let quiet = |s: &str| (24. + 16. + 7. + tw(s, 12., FontWeight::SEMIBOLD), ROUND);
        let view: f32 = VIEWS.iter().map(|&(.., name)| 6. + tw(name(), 12., FontWeight::MEDIUM)).sum();
        let (words, glyphs) = (2. * 3. + 2. + 2. * (20. + 16.), 2. * 3. + 2. + 2. * (12. + 16.));
        let finds = f.scope != Some(Kind::Air);
        let w = Widths {
            // A few pixels of slack for the rounding of the layout.
            list: list - 4.,
            view: (words + view, glyphs),
            chips: widths,
            on,
            errors,
            more,
            more_errors: more + 12.,
            more_on,
            cat,
            sort: Self::order_words(f).map_or((ROUND, ROUND), |s| quiet(&s)),
            find: finds.then(|| quiet(find_label())),
            rss: finds.then(|| quiet("RSS")),
            create: (f.scope == Some(Kind::Air)).then(|| quiet(create_label())),
            seed: if f.scope.is_none() && f.air { 30. + GAP } else { 0. },
            add: 32. + 16. + 7. + tw(add_label(f), 13., FontWeight::BOLD),
        };
        (w, chips)
    }

    fn has_cats(&self, f: &Frame, cx: &Context<Self>) -> bool {
        !f.cats.is_empty() || !tracker_lines(self.model.read(cx), &self.cat).is_empty()
    }

    // ---- rows or a table -------------------------------------------------------------------------

    /// Both views side by side, the one that is on lit: a click away at any time.
    fn view_switch(&self, f: &Frame, words: bool, p: &Palette, cx: &mut Context<Self>) -> Div {
        seg(p)
            .debug_selector(|| "list-view".into())
            .flex_shrink_0()
            .children(VIEWS.map(|(id, g, view, name)| {
                ui::view_button(id, g, words.then(name), f.view == view, p)
                    .when(!words, |d| d.tooltip(tip(name())))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        this.model.update(cx, |m, cx| m.set_view(view, cx));
                        // As with the filters: a click leaves the keys with the rows.
                        if !ev.is_keyboard() {
                            window.focus(&this.focus, cx);
                        }
                    }))
            }))
    }

    // ---- what is shown ---------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn what_is_shown(
        &mut self,
        f: &Frame,
        chips: &[(Filter, usize)],
        w: &Widths,
        fit: &Fit,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut row = div().flex().flex_shrink_0().items_center().gap(px(CHIP_GAP));
        let k = fit.chips.min(chips.len());
        self.chips_shown = k;
        let filter_open = self.popup_is(PopupKind::Filter);
        // The window grew and every chip fits again: «More» and its menu go.
        if k == chips.len() && filter_open {
            self.close_popup(false, window, cx);
        }
        for &(fk, n) in &chips[..k] {
            row = row.child(
                ui::chip(
                    SharedString::from(format!("chip-{fk:?}")),
                    filter_label_in(f.scope, fk),
                    n,
                    fk == f.filter,
                    fk == Filter::Attention,
                    p,
                )
                .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                    this.model.update(cx, |m, cx| m.set_filter(fk, cx));
                    // A chip is a Tab stop; a click on it leaves the keys with the rows it
                    // filters, as a toolbar's buttons do.
                    if !ev.is_keyboard() {
                        window.focus(&this.focus, cx);
                    }
                })),
            );
        }
        if k < chips.len() {
            let hidden_on = w.on >= k;
            // The errors behind «More» light its dot unless they are the filter it shows.
            let hidden_errors = w.errors.is_some_and(|i| i >= k && i != w.on);
            let (label, n) = if hidden_on {
                (filter_label_in(f.scope, chips[w.on].0), Some(chips[w.on].1))
            } else {
                (more_label(), None)
            };
            let chip = ui::more_chip("chip-more", label, n, hidden_on, hidden_errors, p)
                .when(!hidden_on, |d| d.border_color(gpui_kit::transparent_black()))
                .when(!filter_open, |d| {
                    d.tooltip(tip(if hidden_errors {
                        L(
                            "More filters; some torrents have errors",
                            "Другие фильтры; есть раздачи с ошибками",
                        )
                    } else {
                        L("More filters", "Другие фильтры")
                    }))
                });
            row = row.child(self.opens(chip, PopupKind::Filter, false, p, cx));
        }
        let gap = if chips.is_empty() { 0. } else { GAP - CHIP_GAP };
        if w.cat.is_some() {
            row = row.child(div().ml(px(gap)).child(self.category_button(fit.cat, p, cx)));
        }
        row.into_any_element()
    }

    /// The category and the trackers: a mark alone, or the chosen one by its name.
    fn category_button(&mut self, word: bool, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let title = L("Category and tracker", "Категория и трекер");
        let face = if self.cat == Cat::All {
            ui::quiet_face("list-cat", p).child(theme::svg_icon_inherit("tag", 16.))
        } else {
            let name = self.cat.label();
            ui::chosen_chip("list-cat", p)
                .max_w(px(CAT_MOST))
                .child(theme::svg_icon_inherit_as("tag", 16., true))
                .when(word, |d| d.child(div().min_w_0().truncate().child(name)))
                .child(icon(glyph::CHEVRON_DOWN, 12.))
        };
        let open = self.popup_is(PopupKind::Category);
        let name = if self.cat == Cat::All { None } else { Some(self.cat.label()) };
        let face = face.when(!open, |d| {
            d.tooltip(tip(match name {
                Some(name) => format!("{title}{colon}{name}", colon = crate::i18n::colon()),
                None => title.to_owned(),
            }))
        });
        self.opens(face, PopupKind::Category, false, p, cx)
    }

    // ---- how -------------------------------------------------------------------------------------

    fn order_button(&mut self, f: &Frame, word: bool, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let words = Self::order_words(f);
        let open = self.popup_is(PopupKind::Sort);
        let face = match words.clone().filter(|_| word) {
            Some(words) => button("list-sort", Variant::Quiet, true, Some(glyph::SORT), words, p)
                .text_color(p.text)
                .debug_selector(|| "list-sort".into()),
            // Its name went for want of room: it is lit all the same.
            None => quiet_icon("list-sort", glyph::SORT, p)
                .debug_selector(|| "list-sort".into())
                .when(words.is_some(), |d| d.text_color(p.text).bg(p.raise_2)),
        };
        let now = words.unwrap_or_else(|| sort_label_in(f.scope, f.order.by).to_owned());
        let face = face.when(!open, |d| {
            let (title, colon) = (L("Order", "Порядок"), crate::i18n::colon());
            d.tooltip(tip(format!("{title}{colon}{}", now.to_lowercase())))
        });
        self.opens(face, PopupKind::Sort, true, p, cx)
    }

    fn search_box(
        &mut self,
        width: f32,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // The shortcut's hint leaves a narrowed box: what the box is for comes first.
        let hint = width >= SEARCH_W - 2.;
        let keys = crate::keys::shown("Ctrl+F");
        let hint_w = 6. + 10. + text_width(window, &keys, theme::fs(10.5), FontWeight::MEDIUM);
        let room = width - 2. - 10. - 6. - 16. - 6. - if hint { hint_w } else { 0. };
        let words = L("Find in the list", "Найти в списке");
        let whole = text_width(window, words, theme::fs(13.), FontWeight::NORMAL) <= room;
        let words = if whole { words } else { L("Find", "Найти") };
        let state = self.ensure_search(words, window, cx);
        let field = state.clone();
        let focused = state.focus_handle(cx).is_focused(window);
        let empty = state.read(cx).value().trim().is_empty();
        div()
            .id("list-search")
            .debug_selector(|| "list-search".into())
            .key_context(SEARCH)
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !field.focus_handle(cx).is_focused(window) {
                    field.update(cx, |s, cx| s.focus(window, cx));
                }
                window.prevent_default();
            })
            .on_action(cx.listener(|this, _: &SearchEscape, window, cx| {
                this.model.update(cx, |m, cx| m.set_search(String::new(), cx));
                window.focus(&this.focus, cx);
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "down" && !e.keystroke.modifiers.modified() {
                    cx.stop_propagation();
                    this.enter_rows(window, cx);
                }
            }))
            .flex_shrink_0()
            .w(px(width))
            .h(theme::ctl(30.))
            .rounded(theme::r(6.))
            .bg(p.raise_2)
            .border_1()
            .border_color(if focused { p.line_2 } else { gpui_kit::transparent_black() })
            .pl(px(10.))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_color(p.text_3)
            .child(icon(glyph::SEARCH, 16.))
            .child(
                div().flex_1().min_w_0().text_size(theme::fs(13.)).text_color(p.text).child(
                    Input::new(&state)
                        .appearance(false)
                        .bordered(false)
                        .h(theme::ctl(26.))
                        .px_0()
                        .text_size(theme::fs(13.)),
                ),
            )
            .when(!focused && empty && hint, |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(theme::r(4.))
                        .bg(p.raise_3)
                        .text_size(theme::fs(10.5))
                        .line_height(theme::fs(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_3)
                        .child(keys),
                )
            })
            .when(!empty, |this| {
                this.child(
                    ui::quiet_face("list-search-clear", p)
                        .debug_selector(|| "list-search-clear".into())
                        .size(theme::ctl(20.))
                        .child(icon(glyph::CANCEL, 12.))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.model.update(cx, |m, cx| m.set_search(String::new(), cx));
                            window.focus(&this.focus, cx);
                        })),
                )
            })
            .tooltip(tip(L("Find by name (Ctrl+F)", "Найти по названию (Ctrl+F)")))
    }

    // ---- something new ---------------------------------------------------------------------------

    fn ways_to_new(&self, f: &Frame, fit: &Fit, p: &Palette, cx: &mut Context<Self>) -> Div {
        let quiet = |id: &'static str, g: char, label: &'static str, word: bool| {
            let b = if word {
                button(id, Variant::Quiet, true, Some(g), label, p)
            } else {
                quiet_icon(id, g, p)
            };
            b.debug_selector(move || id.to_owned())
        };
        let mut row = div().flex().flex_shrink_0().items_center().gap(px(GAP)).ml(px(APART - GAP));
        if f.scope == Some(Kind::Air) {
            row = row.child(
                quiet("list-create", glyph::CREATE, create_label(), fit.create)
                    .tooltip(tip(L(
                        "Create a .torrent from your own folder",
                        "Создать .torrent из своей папки",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_create(true, cx))
                    })),
            );
        } else {
            row = row
                .child(
                    quiet("list-tsearch", glyph::FIND, find_label(), fit.find)
                        .tooltip(tip(L(
                            "Find torrents on the web",
                            "Найти торрент в интернете",
                        )))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| m.open_search(true, cx))
                        })),
                )
                .child(
                    quiet("list-rss", glyph::RSS, "RSS", fit.rss)
                        .tooltip(tip(L(
                            "RSS feeds and auto-download rules",
                            "RSS-ленты и правила автозагрузки",
                        )))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| m.open_rss(true, cx))
                        })),
                );
        }
        // One list with Air on has both ways in, the seeding one as a round button beside Add.
        if f.scope.is_none() && f.air {
            row = row.child(
                icon_button("list-seed", glyph::AIR, p)
                    .tooltip(tip(L(
                        "Seed your own files through the VPN",
                        "Раздать свои файлы через VPN",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| this.open_gate(Kind::Air, cx))),
            );
        }
        let mode = add_kind(f);
        let look = if mode == Kind::Air { Variant::Tint } else { Variant::Primary };
        row.child(
            button("list-add", look, false, Some(glyph::ADD), add_label(f), p)
                .debug_selector(|| "list-add".into())
                .tooltip(tip(crate::keys::shown("Ctrl+O")))
                .on_click(cx.listener(move |this, _, _, cx| this.open_gate(mode, cx))),
        )
    }

    pub(super) fn open_gate(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_gate(Some(Gate { kind, source: None }), cx));
    }

    // ---- the picked ------------------------------------------------------------------------------

    /// The commands for the picked rows; `search`: the box beside the bar.
    fn render_bulk(
        &mut self,
        f: &Frame,
        search: f32,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let picked: HashSet<_> = f.picked.iter().collect();
        let list: Vec<&Torrent> =
            f.all.iter().copied().filter(|t| picked.contains(&t.info_hash)).collect();
        let n = list.len();
        let count_text = Lf!("{n} selected", "Выбрано {n}");
        let size_text = bytes(list.iter().map(|t| t.selected_bytes).sum());
        // Only what does something to some of them.
        let (pauses, resumes) = (list.iter().any(|t| pauses(t)), list.iter().any(|t| starts(t)));
        let (pause_l, resume_l, edit_l, remove_l) = (
            L("Pause", "Пауза"),
            L("Resume", "Продолжить"),
            L("Category, tags…", "Категория, метки…"),
            L("Remove…", "Убрать…"),
        );
        // Short of room the words go, the rare ones first, then the size.
        let level = {
            let tw = |s: &str, size: f32, w: FontWeight| text_width(window, s, theme::fs(size), w);
            let btn = |s: &str| 24. + 16. + 7. + 2. + tw(s, 12., FontWeight::SEMIBOLD);
            let (edit, remove) = (btn(edit_l), btn(remove_l));
            let run = if pauses { btn(pause_l) + 6. } else { 0. }
                + if resumes { btn(resume_l) + 6. } else { 0. };
            let small = (usize::from(pauses) + usize::from(resumes)) as f32 * 36.;
            let head = tw(&count_text, 13., FontWeight::SEMIBOLD);
            let size_w = 8. + tw(&size_text, 12., FontWeight::NORMAL);
            // The padding, the menu and the way out, the gap before the buttons.
            let fixed = 12. + 4. + 2. * 36. + 12. + head;
            let room = self.list_width(window, cx) - 4. - search - GAP;
            let wants = [
                fixed + size_w + run + edit + remove + 12.,
                fixed + size_w + run + 36. + remove + 6.,
                fixed + size_w + small + 36. + remove + 6.,
                fixed + size_w + small + 72.,
            ];
            wants.iter().position(|w| *w <= room).unwrap_or(wants.len())
        };
        let cmd = |id: &'static str, g: char, label: &'static str, word: bool| -> Stateful<Div> {
            let b = if word {
                button(id, Variant::Ghost, true, Some(g), label, p)
            } else {
                icon_button(id, g, p).tooltip(tip(label))
            };
            b.debug_selector(move || id.to_owned())
        };
        let run = |act: RowAct| {
            cx.listener(move |this: &mut Self, ev: &ClickEvent, window, cx| {
                // As a toolbar's button: a click leaves the keys with the rows.
                if !ev.is_keyboard() {
                    window.focus(&this.focus, cx);
                }
                actions::run(&this.model, act, None, cx)
            })
        };
        let first = f.selected.clone().filter(|h| picked.contains(h)).or_else(|| f.picked.first().cloned());
        div()
            .debug_selector(|| "bulk-bar".into())
            .flex_1()
            .min_w_0()
            .h(px(height()))
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(12.))
            .pr(px(4.))
            .rounded(theme::r(8.))
            .bg(ui::mix_over(p.k, p.raise, 0.16))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(theme::fs(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(count_text),
            )
            .when(level < 4, |d| {
                d.child(
                    div()
                        .ml(px(2.))
                        .flex_shrink_0()
                        .text_size(theme::fs(12.))
                        .text_color(p.text_2)
                        .child(size_text),
                )
            })
            .child(div().flex_1())
            .children(pauses.then(|| {
                cmd("bulk-pause", glyph::PAUSE, pause_l, level < 2).on_click(run(RowAct::Pause))
            }))
            .children(resumes.then(|| {
                cmd("bulk-resume", glyph::PLAY, resume_l, level < 2).on_click(run(RowAct::Resume))
            }))
            .child(
                cmd("bulk-edit", glyph::EDIT, edit_l, level < 1)
                    .when(level < 1, |d| {
                        d.tooltip(tip(L(
                            "Category, tags, limits (Alt+Enter)",
                            "Категория, метки, пределы (Alt+Enter)",
                        )))
                    })
                    .on_click(run(RowAct::Edit)),
            )
            .child(
                // In the red its line of the menu has.
                cmd("bulk-remove", glyph::DELETE, remove_l, level < 3)
                    .text_color(p.red)
                    .on_click(run(RowAct::Remove)),
            )
            .child(
                // The rest is the row's own menu, which acts on all of the picked.
                icon_button("bulk-more", glyph::MORE, p)
                    .debug_selector(|| "bulk-more".into())
                    .tooltip(tip(L("More", "Ещё")))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        if this.just_closed(0, ev) {
                            return;
                        }
                        if let Some(h) = first.clone() {
                            let at = ev.position();
                            let at = gpui_kit::point(at.x, at.y + px(8.));
                            this.open_row_menu(h, at, window, cx);
                        }
                    })),
            )
            .child(
                icon_button("bulk-clear", glyph::CANCEL, p)
                    .tooltip(tip(L("Clear selection (Esc)", "Снять выделение (Esc)")))
                    .on_click(cx.listener(|this, _, _, cx| this.set_picked(Vec::new(), cx))),
            )
    }

    // ---- the popups under the buttons --------------------------------------------------------------

    pub(super) fn popup_is(&self, kind: PopupKind) -> bool {
        self.popup.as_ref().is_some_and(|x| x.kind == kind)
    }

    /// A button with the popup it opens, under its left or (`right`) its right edge.
    fn opens(
        &self,
        face: Stateful<Div>,
        kind: PopupKind,
        right: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let card = self.popup_at(kind.slot(), p, cx).map(|(card, ..)| card);
        let face = face.on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
            if this.just_closed(kind.slot(), ev) {
                return;
            }
            if this.popup_is(kind.clone()) {
                this.close_popup(true, window, cx);
            } else {
                this.open_popup(kind.clone(), window, cx);
            }
        }));
        div()
            .relative()
            .flex_shrink_0()
            .child(face)
            .when_some(card, |this, card| {
                let hung = anchored()
                    .when(right, |a| a.anchor(gpui_kit::Anchor::TopRight))
                    .snap_to_window_with_margin(px(4.))
                    .child(card);
                this.child(
                    div()
                        .absolute()
                        .top(px(32.))
                        .map(|d| if right { d.right_0() } else { d.left_0() })
                        .child(deferred(hung).with_priority(2)),
                )
            })
            .into_any_element()
    }
}

fn more_label() -> &'static str {
    L("More", "Ещё")
}

fn find_label() -> &'static str {
    L("Find torrents", "Найти торрент")
}

fn create_label() -> &'static str {
    L("Create .torrent", "Создать .torrent")
}

fn add_kind(f: &Frame) -> Kind {
    if f.scope.is_none() { Kind::Intake } else { f.mode }
}

fn add_label(f: &Frame) -> &'static str {
    match add_kind(f) {
        Kind::Air => L("Seed files", "Раздать файлы"),
        Kind::Intake => L("Add", "Добавить"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts as they are in Russian at the design's size: five filters, categories, all.
    fn parts(list: f32) -> Widths {
        Widths {
            list,
            view: (194., 64.),
            chips: vec![57., 93., 67., 105., 87.],
            on: 0,
            errors: Some(4),
            more: 65.,
            more_errors: 77.,
            more_on: 75.,
            cat: Some((ROUND, ROUND)),
            sort: (ROUND, ROUND),
            find: Some((133., ROUND)),
            rss: Some((74., ROUND)),
            create: None,
            seed: 0.,
            add: 121.,
        }
    }

    #[test]
    fn the_header_is_one_row_at_every_width() {
        for list in (420..1700).step_by(7) {
            for on in 0..5 {
                let w = Widths { on, ..parts(list as f32) };
                let f = fit(&w);
                assert!(w.total(&f) <= w.list.max(w.total(&fit(&parts(0.)))), "{list} {f:?}");
                // A chip never goes while a word that is said elsewhere stays.
                assert!(f.chips == 5 || !(f.view || f.rss || f.find || f.sort), "{list} {f:?}");
            }
        }
    }

    #[test]
    fn words_go_first_and_the_filters_last() {
        let all = fit(&parts(1200.));
        assert_eq!((all.chips, all.search, all.find, all.rss), (5, SEARCH_W, true, true));
        assert!(!all.view && fit(&parts(1300.)).view, "the glyphs of the view say it all");
        // The window as it opens, with the panel beside the list.
        let f = fit(&parts(860.));
        assert_eq!((f.chips, f.rss), (4, false), "{f:?}");
        assert!(f.search < SEARCH_TIGHT, "the box narrows before a filter goes: {f:?}");
        assert_eq!(fit(&parts(870.)).chips, 5);
        let f = fit(&parts(650.));
        assert!(!f.find && f.chips >= 1 && f.chips < 5, "{f:?}");
        // The errors behind «More» have their dot counted.
        let w = parts(650.);
        assert!(w.chips(2) > Widths { errors: None, ..w.clone() }.chips(2));
        // The least: everything is still there.
        let f = fit(&parts(300.));
        assert_eq!((f.chips, f.search), (0, SEARCH_MIN));
    }
}
