//! The card of Settings: the menu of sections on the left, the header, the page that scrolls, what stands
//! beside it, and the toast of the last change.

use super::*;
use crate::theme::Words as _;

/// The height of an item of the menu: 30 px, taller with larger text.
fn nav_item_h() -> f32 {
    (f32::from(theme::fs(18.)) + 12.).max(30.)
}

/// The room between the search and «Изменено вами» under it.
const CHANGED_GAP: f32 = 6.;

/// The room the card leaves at the window's sides and bottom (as under the title bar,
/// `dialog_top`), and its size in a window that has more: past that a page's rows only drift
/// apart.
const EDGE: f32 = 8.;

const MAX_W: f32 = 1284.;

const MAX_H: f32 = 900.;

/// The card's size in a window `vw` × `vh`: nearly all of it, up to `MAX_W` × `MAX_H` (the menu
/// of sections always fits a tall window). `tall`: as high as the window (for pictures).
pub(super) fn card_size(vw: f32, vh: f32, tall: bool) -> (f32, f32) {
    let h = (vh - dialog_top() - EDGE).max(360.);
    (
        (vw - 2. * EDGE).clamp(640., MAX_W),
        if tall { h } else { h.min(nav_height().max(MAX_H)) },
    )
}

/// How much nearer to the header a page's first group stands than one group to another.
pub(super) const TOP_LIFT: f32 = 10.;

/// The width of the table of contents beside a page `page_w` px wide (the two together), when the
/// cards keep room enough for a title, its hint and a folder on one line.
pub(super) fn toc_width(page_w: f32) -> Option<f32> {
    let ts = ui::text_scale();
    let w = (186. * ts).round();
    (page_w - w - appearance::ASIDE_GAP >= (580. * ts).max(590.)).then_some(w)
}

/// Which part of a page is being read: `tops` are where the parts begin, `y` how far the page is
/// turned (at most `max`), `view` how much of it is seen. The line one reads at goes from the top
/// of the view on the first lines to its bottom at the end, so every part has its turn.
pub(super) fn reading(tops: &[f32], y: f32, max: f32, view: f32) -> usize {
    let t = if max > 0. { (y / max).clamp(0., 1.) } else { 0. };
    let line = y + 48. + t * (view - 48.).max(0.);
    tops.iter().rposition(|top| *top <= line).unwrap_or(0)
}

/// The height the menu of sections + pinned «Клавиши» needs: at the default text size it fits
/// without scrolling (`<= 716`).
pub(super) fn nav_height() -> f32 {
    let fs = |v: f32| f32::from(theme::fs(v));
    // «Настройки», the search and «Изменено вами»: 16 above, 10 and 6 between, 10 under.
    let head = 16. + fs(24.) + 10. + 32. + CHANGED_GAP + nav_item_h() + 10.;
    let groups = nav_groups();
    let rows: usize = groups.iter().map(|(_, s)| s.len()).sum();
    let captions = groups.len();
    // A caption: 2 px above the first, 12 above the others, 4 under each.
    let caption_room = 2. + 12. * (captions - 1) as f32 + (fs(14.) + 4.) * captions as f32;
    let gaps = (rows + captions - 1) as f32;
    let footer = 1. + 16. + nav_item_h();
    head + caption_room + nav_item_h() * rows as f32 + gaps + 10. + footer + 2.
}

impl SettingsView {
    fn ensure_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let placeholder = L("Find a setting", "Найти настройку");
        if let Some(s) = &self.search {
            s.update(cx, |st, cx| st.set_placeholder(placeholder, window, cx));
            return s.clone();
        }
        let s = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        self._search_sub = Some(cx.subscribe_in(
            &s,
            window,
            |this, st, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let value = st.read(cx).value().to_string();
                    if value == this.search_query {
                        return;
                    }
                    let was_empty = this.search_query.trim().is_empty();
                    this.search_query = value;
                    // The results start at the top; the page the search led to is forgotten.
                    this.find_ask = Rc::default();
                    this.help_open = None;
                    this.jump = None;
                    if !this.search_query.trim().is_empty() {
                        this.leave_changed_view();
                    }
                    this.scroll.set_offset(point(px(0.), px(0.)));
                    if was_empty && !this.search_query.trim().is_empty() {
                        this.load_for_search(cx);
                    }
                    cx.notify();
                }
                // Enter opens the page of the best result, at its row.
                InputEvent::PressEnter { .. } => {
                    if let Some(s) = this.found.pages.first().map(|(s, _)| *s) {
                        this.open_found(s, window, cx);
                    }
                }
                _ => {}
            },
        ));
        self.search = Some(s.clone());
        s
    }

    /// `.g-nav`: «Настройки», the search, the groups of sections and «Клавиши» at the bottom.
    /// While searching (`hits`: rows found per section), the open section is not lit, every
    /// section with hits shows how many and the others are dimmed.
    pub(super) fn nav(
        &mut self,
        section: SettingsSection,
        hits: Option<&[(SettingsSection, usize)]>,
        changed: usize,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let search_state = self.ensure_search(window, cx);
        let searching = hits.is_some();
        let changed_view = self.changed_view && !searching;
        // The list's edge and bar are read from its last layout: its first one is drawn twice.
        if self.nav_scroll.bounds().size.height <= px(0.) {
            window.request_animation_frame();
        }
        let item_h = nav_item_h();
        let k_soft = theme::mix(p.k, p.bg, if p.dark { 0.16 } else { 0.12 });

        let nav_row = |s: SettingsSection, cx: &mut Context<Self>| {
            let on = s == section && !searching && !changed_view;
            // Found by name only: not dimmed, but no number.
            let found = hits.and_then(|h| h.iter().find(|(x, _)| *x == s).map(|(_, n)| *n));
            let count = found.filter(|n| *n > 0);
            let dim = searching && found.is_none();
            let (hover_bg, hover_fg) = (p.raise_2, p.text);
            let press_bg = press_shade(gpui_kit::transparent_black(), hover_bg, p);
            div()
                .id(SharedString::from(format!("set-nav-{}", s.key())))
                .relative()
                .flex_shrink_0()
                .h(px(item_h))
                .pl(px(12.))
                .pr(px(10.))
                .rounded(theme::r(8.))
                .row(10.)
                .text(13., 18.)
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .key_stop()
                .map(|this| {
                    if on {
                        this.bg(p.raise_2).text_color(p.text)
                    } else {
                        this.text_color(if dim { p.text_3 } else { p.text_2 })
                            .hover(move |st| st.bg(hover_bg).text_color(hover_fg))
                            .active(move |st| st.bg(press_bg).text_color(hover_fg))
                    }
                })
                .when(on, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(3.))
                            .top(px(8.))
                            .bottom(px(8.))
                            .w(px(3.))
                            .rounded(px(2.))
                            .bg(p.k),
                    )
                })
                .child(
                    div()
                        .text_color(if on { p.text } else { p.text_3 })
                        // The open section's icon is its Fill twin.
                        .child(theme::svg_icon_inherit_as(section_svg(s), 16., on)),
                )
                .child(div().rest().truncate().child(s.label()))
                .when_some(count, |d, n| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .min_w(px(20.))
                            .h(px(18.))
                            .px(px(6.))
                            .rounded(px(9.))
                            .bg(k_soft)
                            .middle()
                            .text(11., 12.)
                            .text_color(p.text)
                            .child(n.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.help_open = None;
                    if this.search_query.trim().is_empty() {
                        this.nav_kbd = false;
                        this.find_ask = Rc::default();
                        this.go(s, window, cx);
                    } else {
                        // From a search: the section opens with its hits marked.
                        this.open_found(s, window, cx);
                    }
                }))
        };

        let mut list = div()
            .id("set-nav-scroll")
            .track_scroll(&self.nav_scroll)
            .key_scroll(&self.nav_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(10.))
            .pb(px(10.))
            .col()
            .gap(px(1.));
        for (gi, (g_title, secs)) in nav_groups().into_iter().enumerate() {
            list = list.child(
                theme::caps(g_title, p)
                    .mt(px(if gi == 0 { 2. } else { 12. }))
                    .mb(px(4.))
                    .mx(px(10.)),
            );
            for s in secs {
                list = list.child(nav_row(*s, cx));
            }
        }

        let q_empty = self.search_query.is_empty();
        let search_focused = search_state.read(cx).focus_handle(cx).is_focused(window);
        let search_box = div()
            .h(px(32.))
            .pl(px(10.))
            .pr(px(6.))
            .rounded(theme::r(8.))
            .bg(p.raise_2)
            .border_1()
            .border_color(if search_focused { p.text_3 } else { p.line })
            .row(7.)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(theme::svg_icon("search", 16., p.text_3))
            .child(
                div().rest().child(
                    Input::new(&search_state)
                        .appearance(false)
                        .bordered(false)
                        .h(px(26.))
                        .px_0()
                        .text_size(theme::fs(12.5)),
                ),
            )
            .map(|this| {
                if q_empty && ui::text_scale() > 1.05 {
                    // At a larger text size the placeholder needs the room.
                    this
                } else if q_empty {
                    // The key that brings the caret here.
                    this.child(
                        div()
                            .flex_shrink_0()
                            .px(px(5.))
                            .py(px(3.))
                            .rounded(theme::r(5.))
                            .border_1()
                            .border_color(p.line_2)
                            .text(10.5, 11.)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_3)
                            .child(crate::keys::shown("Ctrl+F")),
                    )
                } else {
                    this.child(
                        // 22 px to the eye, the box's whole height to the pointer.
                        icon_button(
                            "set-search-clear",
                            theme::svg_icon_inherit("x", 12.),
                            22.,
                            28.,
                            6.,
                            p.text_3,
                            p.text,
                            p,
                        )
                        .tooltip(tip(L("Clear the search", "Очистить поиск")))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.clear_search(window, cx)),
                        ),
                    )
                }
            });

        // «Изменено вами»: every row not at its default, from every section.
        let changed_item = {
            let on = changed_view;
            let (hover_bg, hover_fg) = (p.raise_2, p.text);
            let press_bg = press_shade(gpui_kit::transparent_black(), hover_bg, p);
            div()
                .named("set-nav-changed")
                .relative()
                .flex_shrink_0()
                .mt(px(CHANGED_GAP - 10.))
                .mx(px(-2.))
                .h(px(item_h))
                .pl(px(12.))
                .pr(px(10.))
                .rounded(theme::r(8.))
                .row(10.)
                .text(13., 18.)
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .map(|this| {
                    if on {
                        this.bg(p.raise_2).text_color(p.text)
                    } else {
                        this.text_color(p.text_2)
                            .hover(move |st| st.bg(hover_bg).text_color(hover_fg))
                            .active(move |st| st.bg(press_bg).text_color(hover_fg))
                    }
                })
                .when(on, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(3.))
                            .top(px(8.))
                            .bottom(px(8.))
                            .w(px(3.))
                            .rounded(px(2.))
                            .bg(p.k),
                    )
                })
                .child(
                    div()
                        .text_color(if on { p.text } else { p.text_3 })
                        .child(theme::svg_icon_inherit_as("user-pen", 16., on)),
                )
                .child(
                    div()
                        .rest()
                        .truncate()
                        .child(L("Changed by you", "Изменено вами")),
                )
                // The count as a quiet figure, not a pill: «Изменено вами» keeps its whole
                // width at 125 % text.
                .when(changed > 0, |d| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .ml(px(-4.))
                            .text(12., 16.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if on { p.text } else { p.text_3 })
                            .child(changed.to_string()),
                    )
                })
                .on_click(cx.listener(|this, _, window, cx| this.open_changed_view(window, cx)))
        };
        let keys_item = nav_row(SettingsSection::Keys, cx);
        div()
            .flex_shrink_0()
            .w(px(NAV_W))
            .h_full()
            .bg(p.bg_2)
            .border_r_1()
            .border_color(p.line)
            .col()
            .child(
                div()
                    .px(px(12.))
                    .pt(px(16.))
                    .pb(px(10.))
                    .col()
                    .gap(px(10.))
                    .child(
                        div()
                            .pl(px(6.))
                            .font_family(theme::font_display())
                            .text(19., 24.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(L("Settings", "Настройки")),
                    )
                    .child(search_box)
                    .child(changed_item),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .col()
                    .child(list)
                    .children(scroll_thumb(&self.nav_scroll, p.line_2)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(10.))
                    .py(px(8.))
                    .border_t_1()
                    .border_color(p.line)
                    .child(keys_item),
            )
    }

    /// The «Группы» card (`card_size`): the menu on the left; on the right a 64 px header
    /// (`title`, `desc`, the close button) over the body that scrolls (beside it `aside` with its
    /// width, which stays), and the toast of the last change at the bottom.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn frame(
        &mut self,
        icon: Option<&'static str>,
        title: SharedString,
        desc: SharedString,
        nav: Div,
        body: Div,
        aside: Option<(f32, AnyElement)>,
        at: At,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let caps = crate::chrome::captions();
        let vp = crate::chrome::room(window);
        let (card_w, card_h) = card_size(vp.width.as_f32(), vp.height.as_f32(), self.tall);
        let leaving = at.leaving;
        let focus: FocusHandle = self.focus.handle.clone();
        // `.g-hic`: the section's icon on a quiet tile before its name.
        let tile = icon.map(|i| {
            div()
                .flex_shrink_0()
                .size(px(36.))
                .rounded(theme::r(10.))
                .bg(p.raise_2)
                .border_1()
                .border_color(p.line)
                .middle()
                .text_color(p.text)
                .child(theme::svg_icon_inherit(i, 20.))
        });
        let header = div()
            .debug_selector(|| "set-frame-head".to_owned())
            .flex_shrink_0()
            .h(px((f32::from(theme::fs(22.)) + f32::from(theme::fs(16.)) + 26.).max(64.)))
            .pl(px(BODY_X))
            .pr(px(14.))
            .border_b_1()
            .border_color(p.line)
            .row(12.)
            .children(tile)
            .child(
                div()
                    .rest()
                    .col()
                    .child(
                        div()
                            .font_family(theme::font_display())
                            .text(18., 22.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(title),
                    )
                    .child(
                        div()
                            .line_clamp(2)
                            .text_ellipsis()
                            .mt(px(1.))
                            .text(12.5, 17.)
                            .text_color(p.text_2)
                            .child(desc),
                    ),
            )
            .child(
                close_button("settings-close".into(), p).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.menus.close();
                        this.close(window, cx)
                    },
                )),
            );
        let toast = self.toast(p, cx);
        let page_top = self.page_top.clone();
        let right_pane = div()
            .rest()
            .h_full()
            .bg(p.surface)
            .col()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .col()
                    .child(
                        div()
                            .id("set-body")
                            .track_scroll(&self.scroll)
                            .key_scroll(&self.scroll)
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .pl(px(BODY_X))
                            .pr(px(match &aside {
                                Some((w, _)) => BODY_X + w + appearance::ASIDE_GAP,
                                None => BODY_X,
                            }))
                            .pt(px(4.))
                            .child(
                                div()
                                    .relative()
                                    .col()
                                    .pb(px(72.))
                                    .child(
                                        canvas(
                                            move |b, _, _| page_top.set(Some(b)),
                                            |_, _, _, _| {},
                                        )
                                        .cover(),
                                    )
                                    .child(body),
                            ),
                    )
                    // Over the page, so the wheel turns the page wherever the pointer is.
                    .children(aside.map(|(w, el)| {
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right(px(BODY_X))
                            .w(px(w))
                            .child(el)
                    }))
                    .children(scroll_thumb(&self.scroll, p.line_2))
                    .children(toast),
            );

        // On its way out the card keeps its look but takes no keys (no focus, no actions) and,
        // under its cover, no clicks.
        let card = div().id("settings-dlg");
        let card = if leaving {
            card
        } else {
            card.track_focus(&focus)
                .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                    // An open «?» card closes first; the focus stays on its «?».
                    if this.help_open.take().is_some() {
                        cx.notify();
                        return;
                    }
                    if this.menus.close() {
                        cx.notify();
                        return;
                    }
                    // Esc in a text box leaves it (and saves it, as a click beside it does);
                    // the next Esc closes Settings.
                    let in_search = this
                        .search
                        .as_ref()
                        .is_some_and(|s| s.read(cx).focus_handle(cx).is_focused(window));
                    if !in_search
                        && !this.focus.handle.is_focused(window)
                        && this.focus.handle.contains_focused(window, cx)
                    {
                        window.focus(&this.focus.handle, cx);
                        cx.notify();
                        return;
                    }
                    if !this.search_query.is_empty() {
                        this.clear_search(window, cx);
                    } else {
                        this.close(window, cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &crate::app::FindTorrent, window, cx| {
                    let s = this.ensure_search(window, cx);
                    let f = s.read(cx).focus_handle(cx);
                    window.focus(&f, cx);
                }))
        };
        let card = card
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let k = &e.keystroke;
                if k.modifiers.modified() || !this.focus.handle.is_focused(window) {
                    return;
                }
                let step: i32 = match k.key.as_str() {
                    "up" => -1,
                    "down" => 1,
                    _ => return,
                };
                let all = SettingsSection::ALL;
                let cur = this.model.read(cx).settings_section;
                let i = all.iter().position(|s| *s == cur).unwrap_or(0) as i32;
                let next = (i + step).clamp(0, all.len() as i32 - 1) as usize;
                if all[next] != cur {
                    this.nav_kbd = true;
                    this.find_ask = Rc::default();
                    this.go(all[next], window, cx);
                }
                cx.stop_propagation();
            }))
            // A press beside the rows: a change saved after it is not named after an old row.
            .capture_any_mouse_down(|_, _, _| ui::untouch())
            .capture_key_down(|e, _, _| {
                if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                    ui::untouch()
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    // A press in a text box (it marks the press as handled) keeps its focus:
                    // only a press beside the boxes takes it back to the card.
                    if !window.default_prevented() && !this.focus.handle.is_focused(window) {
                        window.focus(&this.focus.handle, cx);
                    }
                }),
            )
            .occlude()
            .debug_selector(|| "set-card".to_owned())
            .flex_shrink_0()
            .w(px(card_w))
            .h(px(card_h))
            .flex()
            .flex_row()
            .bg(p.surface)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(14.))
            .overflow_hidden()
            .shadow(p.shadow())
            .text(14., 20.)
            .text_color(p.text)
            .child(nav.rounded_l(theme::r_in(14., 1.)))
            .child(right_pane.rounded_r(theme::r_in(14., 1.)))
            .when(leaving, |this| this.child(inert_cover("settings")));
        let smoke = if leaving {
            smoke_still(p)
        } else {
            smoke("settings", p)
                .child(
                    div()
                        .id("settings-out-bar")
                        .absolute()
                        .top_0()
                        .left(px(crate::chrome::captions_left()))
                        .right(px(caps))
                        .h(px(sz::title_bar()))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.menus.close();
                            this.close(window, cx)
                        })),
                )
                .child(
                    div()
                        .id("settings-out")
                        .absolute()
                        .top(px(sz::title_bar()))
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.menus.close();
                            this.close(window, cx)
                        })),
                )
        };
        // The card and its smoke come and go as one (`dialogs::dialog` does the same).
        div()
            .cover()
            .child(smoke.opacity(at.v))
            .child(
                div()
                    .cover()
                    .middle()
                    .pt(px(dialog_top()))
                    .px(px(EDGE))
                    .pb(px(EDGE))
                    // Tab and Shift+Tab go round the card's boxes, never to the window under it.
                    .child(if leaving {
                        card_at(card, at).into_any_element()
                    } else {
                        let trap = gpui_kit::base::FocusTrapElement::focus_trap(
                            card,
                            "settings-dlg",
                            &focus,
                        );
                        card_at(trap, at).into_any_element()
                    }),
            )
            .into_any_element()
    }

    /// `.g-toast`: «Сохранено: <row> · Отменить» at the bottom of the body for 6 s after a
    /// change. It rises in over 180 ms (the only motion of the page) and stays still.
    pub(super) fn toast(&mut self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.saved.as_ref()?;
        let text = match &s.name {
            Some(n) if s.whole => n.to_string(),
            Some(n) => Lf!("Saved: {n}", "Сохранено: {n}"),
            None => L("Saved", "Сохранено").to_owned(),
        };
        let gen_ = s.gen_;
        let (undo_bg, undo_hover) = (p.raise_2, p.raise_3);
        let mut shadow = p.shadow_sm();
        shadow.push(gpui_kit::BoxShadow {
            color: p.line_2,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(1.),
            inset: false,
        });
        // It takes presses, not the wheel: the page scrolls on under it.
        let pill = div()
            .id("set-saved")
            .relative()
            .block_mouse_except_scroll()
            .min_h(px(40.))
            .py(px(4.))
            .pl(px(14.))
            .pr(px(5.))
            .row(10.)
            .rounded(px(20.))
            .bg(p.menu)
            .shadow(shadow)
            .whitespace_nowrap()
            .text(12.5, 16.)
            .text_color(p.text)
            .child(theme::svg_icon("circle-check", 16., p.text_2))
            // The name of a long row takes a second line.
            .child(
                div().min_w_0().max_w(px(420.)).whitespace_normal().line_clamp(2).text_ellipsis().child(text),
            )
            .child(
                div()
                    .named("set-saved-undo")
                    .flex_shrink_0()
                    .h(px(30.))
                    .px(px(13.))
                    .rounded(px(15.))
                    .bg(undo_bg)
                    .flex()
                    .items_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(undo_hover))
                    .child(L("Undo", "Отменить"))
                    .on_click(cx.listener(|this, _, _, cx| this.undo_saved(cx))),
            );
        let pill = if motion::reduced() {
            pill.into_any_element()
        } else {
            pill.with_animation(
                ("set-saved-in", gen_ as usize),
                Animation::new(motion::d(Duration::from_millis(180))).with_easing(motion::ease_out),
                |el, v| el.opacity(v).top(px(6. * (1. - v))),
            )
            .into_any_element()
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(18.))
                .flex()
                .justify_center()
                .child(pill)
                .into_any_element(),
        )
    }

    /// The part of the page being read: its place in `parts`, as they were laid out last.
    pub(super) fn part_now(&self, parts: &[ui::Part]) -> usize {
        let same = parts.len() == self.parts.len()
            && parts.iter().zip(&self.parts).all(|(a, b)| a.name == b.name);
        let Some(top) = self.page_top.get().filter(|_| same) else {
            return 0;
        };
        let y = -self.scroll.offset().y;
        if let Some((i, _)) = self.part_held.filter(|(_, at)| (*at - y).abs() < px(1.)) {
            return i.min(parts.len().saturating_sub(1));
        }
        let tops: Vec<f32> = self
            .parts
            .iter()
            .map(|s| s.at.get().map_or(0., |b| (b.top() - top.top()).as_f32() + ui::GROUP_GAP))
            .collect();
        let max = self.scroll.max_offset().y.as_f32();
        reading(&tops, y.as_f32(), max, self.scroll.bounds().size.height.as_f32())
    }

    /// Brings part `i` of the page to the top (as far as the page goes) and lights it.
    fn go_part(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(b) = self.parts.get(i).and_then(|s| s.at.get()) else {
            return;
        };
        self.flash = Some((ui::part_id(i), Instant::now()));
        self.help_open = None;
        let (view, off) = (self.scroll.bounds(), self.scroll.offset());
        let max = self.scroll.max_offset().y.max(px(0.));
        let y = (b.top() + px(ui::GROUP_GAP - 20.) - view.top() - off.y).max(px(0.)).min(max);
        self.scroll.set_offset(point(px(0.), -y));
        self.part_held = Some((i, y));
        cx.notify();
    }

    /// «На этой странице»: the parts of the page just built, beside it in a column `w` wide; the
    /// one being read is lit, a press goes to one. None when there is no room for it.
    pub(super) fn toc(
        &mut self,
        w: Option<f32>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<(f32, AnyElement)> {
        let parts = ui::parts_end();
        let now = self.part_now(&parts);
        let twice = |s: &ui::Part| parts.iter().filter(|x| x.name == s.name).count() > 1;
        let (text, press) = (p.text, p.text_2);
        // A pixel in: the mark of the part being read is wider than the line it lies on.
        let mut list = div().ml(px(1.)).col().border_l_1().border_color(p.line_2);
        for (i, s) in parts.iter().enumerate() {
            let on = i == now;
            let id = SharedString::from(format!("set-part-{i}"));
            let name = if s.air && twice(s) {
                SharedString::from(Lf!("{name} · Air", "{name} · Эфир", name = s.name))
            } else {
                s.name.clone()
            };
            list = list.child(
                div()
                    .named(id.clone())
                    .relative()
                    .pl(px(14.))
                    .py(px(5.))
                    .text(12.5, 17.)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if on { p.text } else { p.text_3 })
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |d| d.text_color(text))
                    .active(move |d| d.text_color(press))
                    .when(on, |d| {
                        d.child(
                            div()
                                .debug_selector(|| "set-part-now".to_owned())
                                .absolute()
                                .left(px(-2.))
                                .top(px(5.))
                                .bottom(px(5.))
                                .w(px(2.))
                                .rounded(px(1.))
                                .bg(p.k),
                        )
                    })
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| this.go_part(i, cx))),
            );
        }
        let many = parts.len() > 1;
        self.parts = parts;
        let w = w?;
        let column = div().debug_selector(|| "set-parts".to_owned()).size_full().overflow_hidden();
        let column = column.when(many, |d| {
            d.pt(px(4. + ui::GROUP_GAP - TOP_LIFT)).col().gap(px(10.)).child(
                div()
                    .text(12., 22.)
                    .text_color(p.text_3)
                    .child(L("On this page", "На этой странице")),
            )
            .child(list)
        });
        Some((w, column.into_any_element()))
    }

    /// `.q-often`: «Часто нужно:» and links to the rows of the section people come for most;
    /// a link scrolls its row into view and lights it for a moment.
    pub(super) fn often_line(
        &mut self,
        s: SettingsSection,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let links = section_often(s, self.air_on(cx), self.model.read(cx).look());
        if links.is_empty() {
            return None;
        }
        let mut line = div().flex().flex_wrap().items_center().gap_x(px(16.)).gap_y(px(6.));
        let (text_2, text, line_2) = (p.text_2, p.text, p.line_2);
        for (id, label) in links {
            let link_id = SharedString::from(format!("set-often-{id}"));
            line = line.child(
                div()
                    .named(link_id.clone())
                    .whitespace_nowrap()
                    .text_size(theme::fs(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(text_2)
                    .border_b_1()
                    .border_color(line_2)
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |st| st.text_color(text).border_color(text))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.help_open = None;
                        this.jump = Some((SharedString::from(id), 0));
                        this.jump_at.set(None);
                        this.flash = None;
                        cx.notify();
                    })),
            );
        }
        Some(ui::line_frame(L("Often needed:", "Часто нужно:"), line, p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table of contents: every part has its turn while the page is turned from its top to
    /// its end, also the short ones that never reach the top.
    #[test]
    fn every_part_of_a_page_has_its_turn() {
        let (tops, view, height) = ([36., 400., 900., 1500., 1620., 1700.], 800., 1900.);
        let max = height - view;
        let mut seen = Vec::new();
        for y in 0..=max as usize {
            let now = reading(&tops, y as f32, max, view);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        assert_eq!(seen, [0, 1, 2, 3, 4, 5]);
        // A page that fits stays at its first part.
        assert_eq!(reading(&tops[..2], 0., 0., view), 0);
    }
}
