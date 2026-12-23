//! What stands over the results: the box, the category and «Найти», the tabs, the filters.

use std::rc::Rc;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    AnyElement, Context, Div, Entity, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{FBox, Menu, SearchView};
use crate::{
    api::SavedFilter,
    i18n::{L, Lf},
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::{
        dialogs::{Btn, Size, btn, check, glyph_el, input_frame, select, spinner, tip},
        popup::Popup,
        rss::{ibtn, text_scale},
        search_filter as sf,
    },
};

impl SearchView {
    /// The box, the category and Search (Stop while its words are being searched for).
    pub(super) fn query_bar(
        &mut self,
        query: &Entity<InputState>,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let focused = query.focus_handle(cx).contains_focused(window, cx);
        let text = self.text(cx);
        let typed = !text.trim().is_empty();
        let can = self.can_search();
        // Its button is Stop only while the box still says what is searched for.
        let busy = self
            .tabs
            .get(self.current)
            .is_some_and(|t| t.busy() && t.query == text.trim());
        // As wide either way: the box beside it keeps its width.
        let wide = px((132. * text_scale()).round());
        let go = if busy {
            btn("sx-stop", Btn::Ghost, Size::Md, None, L("Stop", "Остановить"), false, p)
                .gap(px(8.))
                .child(spinner("sx-busy", 16., p))
                .on_click(cx.listener(|this, _, _, cx| this.stop(cx)))
        } else {
            btn("sx-go", Btn::Primary, Size::Md, Some(glyph::SEARCH), L("Search", "Найти"), !(typed && can), p)
                .when(typed && can, |b| b.on_click(cx.listener(|this, _, _, cx| this.run(None, cx))))
                // Off with words typed: it says why instead of opening a tab that finds nothing.
                .when(typed && !can, |b| {
                    b.tooltip(tip(L(
                        "Nothing to search with: switch a source on in Where to search",
                        "Искать негде: включите что-нибудь в окне «Где искать»",
                    )))
                })
        }
        .h(px(36.))
        .min_w(wide)
        .justify_center();
        let category = select(
            "sx-cat",
            &sf::category_labels(),
            self.category,
            36.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(|this: &mut Self, i, _, cx| {
                this.category = i;
                cx.notify();
            }),
            self.menus.open == Some("sx-cat"),
        );
        let history = (!self.history.is_empty()).then(|| {
            ibtn("sx-hist", glyph::HISTORY, 28., L("Recent searches", "Недавние запросы"), false, p)
                .on_click(cx.listener(|this, e: &gpui_kit::ClickEvent, window, cx| {
                    this.menu = Menu::History;
                    this.popup = Some(Popup::new(e.position(), false, window, cx));
                    cx.notify();
                }))
        });
        div()
            .flex_shrink_0()
            .row(8.)
            .mb(px(8.))
            .child(
                div()
                    .rest()
                    .h(px(36.))
                    .rounded(theme::r(6.))
                    .bg(p.raise_2)
                    .border_1()
                    .border_color(if focused { p.text_3 } else { gpui_kit::transparent_black() })
                    .pl(px(10.))
                    .pr(px(4.))
                    .row(8.)
                    .text_color(p.text_3)
                    .child(glyph_el(glyph::SEARCH, 16.))
                    .child(
                        div()
                            .rest()
                            .text_color(p.text)
                            // ↓ goes to the results.
                            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                                if e.keystroke.key == "down" && !e.keystroke.modifiers.modified() {
                                    cx.stop_propagation();
                                    this.enter_rows(window, cx);
                                }
                            }))
                            .child(
                                Input::new(query)
                                    .appearance(false)
                                    .bordered(false)
                                    .h(px(32.))
                                    .px_0()
                                    .text_size(theme::fs(14.)),
                            ),
                    )
                    .children(history),
            )
            .child(category)
            .child(go)
    }

    /// `.fx-tabs`: a tab per search with its count; × or a middle click closes it. One search
    /// needs none: the box says what it is.
    pub(super) fn tab_strip(&self, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        if self.tabs.len() < 2 {
            return None;
        }
        let middle = self
            .plugins
            .as_ref()
            .is_none_or(|v| v.settings.middle_click_closes);
        let mut strip = div()
            .id("sx-tabs")
            .flex_shrink_0()
            .row(2.)
            .mb(px(8.))
            .border_b_1()
            .border_color(p.line)
            .track_scroll(&self.tabs_scroll)
            .key_scroll(&self.tabs_scroll)
            .overflow_x_scroll();
        for (i, t) in self.tabs.iter().enumerate() {
            let on = i == self.current;
            let hover = p.text_2;
            let close_hover = p.raise_3;
            let mut tab = div()
                .id(("sx-tab", i))
                .debug_selector(move || format!("sx-tab-{i}"))
                .flex_shrink_0()
                .row(6.)
                .pt(px(6.))
                .pl(px(10.))
                .pr(px(4.))
                .pb(px(8.))
                .mb(px(-1.))
                .border_b_2()
                .border_color(if on { p.k } else { gpui_kit::transparent_black() })
                .text(13., 18.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if on { p.text } else { p.text_3 })
                .cursor_pointer()
                .key_stop()
                .when(!on, |d| d.hover(move |s| s.text_color(hover)))
                .tooltip(tip(t.query.clone()))
                .child(sf::tab_label(&t.query, 28))
                .child(if t.busy() {
                    div()
                        .child(crate::motion::spinner_in(
                            SharedString::from(format!("sx-tab-spin-{}", t.id)),
                            12.,
                            p.k,
                            cx.reduce_motion(),
                        ))
                        .into_any_element()
                } else {
                    div()
                        .text_size(theme::fs(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .font_features(theme::tnum())
                        .text_color(p.text_3)
                        .child(t.results.len().to_string())
                        .into_any_element()
                })
                .child(
                    div()
                        .id(("sx-tab-x", i))
                        .size(px(18.))
                        .rounded(theme::r(4.))
                        .middle()
                        .text_color(p.text_3)
                        .hover(move |s| s.bg(close_hover))
                        .child(glyph_el(glyph::CLOSE, 12.))
                        .tooltip(tip(L("Close this search", "Закрыть этот поиск")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.close_tab(i, cx);
                        })),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.pick_tab(i, cx)));
            if middle {
                tab = tab.on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, _, cx| this.close_tab(i, cx)),
                );
            }
            strip = strip.child(tab);
        }
        Some(div().flex_shrink_0().child(strip))
    }

    /// A small box of the filters.
    fn small_box(&self, b: FBox, w: f32, window: &Window, p: &Palette, cx: &Context<Self>) -> Div {
        let Some(s) = self.boxes.get(&b) else {
            return div();
        };
        let focused = s.read(cx).focus_handle(cx).is_focused(window);
        input_frame(focused, self.bad.contains(&b), p)
            .w(px((w * text_scale()).round()))
            .h(px(30.))
            .px(px(8.))
            .flex()
            .items_center()
            .child(
                Input::new(s)
                    .appearance(false)
                    .bordered(false)
                    .h(px(26.))
                    .px_0()
                    .text_size(theme::fs(12.)),
            )
    }

    /// The line over the results: a part of the name, and «Фильтры» for the exact ones, whose row
    /// stays while one of them is set.
    pub(super) fn filters(&mut self, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let Some(tab) = self.tabs.get(self.current) else {
            return div();
        };
        let set = sf::exact(&tab.filter);
        let open = tab.filters_open || set > 0;
        let any = sf::active(&tab.filter);
        let (names_only, unit) = (tab.filter.names_only, tab.unit);
        let more = btn(
            "sx-filters",
            if open { Btn::Ghost } else { Btn::Quiet },
            Size::Sm,
            Some(glyph::FILTER),
            match set {
                0 => L("Filters", "Фильтры").to_owned(),
                n => Lf!("Filters {n}", "Фильтры {n}"),
            },
            false,
            p,
        )
        .on_click(cx.listener(|this, _, window, cx| this.toggle_filters(window, cx)));
        let reset = any.then(|| {
            btn("sx-reset", Btn::Quiet, Size::Sm, None, L("Reset", "Сбросить"), false, p).on_click(
                cx.listener(|this, _, _, cx| {
                    if let Some(t) = this.tabs.get_mut(this.current) {
                        t.filter = SavedFilter::default();
                        t.filters_open = false;
                    }
                    this.synced_tab = None;
                    cx.notify();
                }),
            )
        });
        let first = div()
            .row(8.)
            .child(self.small_box(FBox::Text, 220., window, p, cx))
            .child(more)
            .children(reset);
        let out = div().flex_shrink_0().col().gap(px(8.)).mb(px(6.)).child(first);
        if !open {
            return out;
        }
        let label = |t: &str| {
            div()
                .flex_shrink_0()
                .text_size(theme::fs(12.))
                .text_color(p.text_2)
                .child(t.to_owned())
        };
        let units = sf::unit_labels();
        let unit = select(
            "sx-unit",
            &units,
            unit,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(|this: &mut Self, i, _, cx| {
                if let Some(t) = this.tabs.get_mut(this.current) {
                    t.unit = i;
                }
                this.filter_changed(FBox::SizeMin, cx);
                this.filter_changed(FBox::SizeMax, cx);
            }),
            self.menus.open == Some("sx-unit"),
        );
        // Each range wraps as a whole: never «from» on one line and «to» on the next.
        let range = |name: &str, lo: Div, hi: Div, unit: Option<AnyElement>| {
            div()
                .row(6.)
                .child(label(name))
                .child(lo)
                .child(label("\u{2013}"))
                .child(hi)
                .children(unit)
        };
        let seeds = range(
            L("Seeds", "Сиды"),
            self.small_box(FBox::SeedsMin, 58., window, p, cx),
            self.small_box(FBox::SeedsMax, 58., window, p, cx),
            None,
        );
        let size = range(
            L("Size", "Размер"),
            self.small_box(FBox::SizeMin, 58., window, p, cx),
            self.small_box(FBox::SizeMax, 58., window, p, cx),
            Some(unit),
        );
        let whole = check(
            "sx-in",
            names_only,
            false,
            L("Every word of the search in the name", "Все слова запроса есть в названии"),
            p,
        )
        .text_size(theme::fs(12.))
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(t) = this.tabs.get_mut(this.current) {
                t.filter.names_only = !t.filter.names_only;
            }
            cx.notify();
        }));
        out.child(
            div()
                .debug_selector(|| "sx-exact".into())
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(18.))
                .gap_y(px(8.))
                .child(size)
                .child(seeds)
                .child(whole),
        )
    }

    /// «Фильтры»: the row of the exact ones comes with the caret in it, or goes and lets go of
    /// what was set in it.
    fn toggle_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.tabs.get_mut(self.current) else {
            return;
        };
        if t.filters_open || sf::exact(&t.filter) > 0 {
            t.filters_open = false;
            t.filter = SavedFilter { text: std::mem::take(&mut t.filter.text), ..Default::default() };
            self.synced_tab = None;
        } else {
            t.filters_open = true;
            if let Some(s) = self.boxes.get(&FBox::SizeMin).cloned() {
                window.defer(cx, move |window, cx| s.update(cx, |s, cx| s.focus(window, cx)));
            }
        }
        cx.notify();
    }

    /// The tab after the open one (or before it), round.
    pub(super) fn turn_tab(&mut self, back: bool, cx: &mut Context<Self>) {
        let n = self.tabs.len();
        if n > 1 {
            self.pick_tab((self.current + if back { n - 1 } else { 1 }) % n, cx);
        }
    }
}
