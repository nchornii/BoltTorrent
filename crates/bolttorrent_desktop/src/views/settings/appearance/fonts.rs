//! Fonts: a row for each place letters stand in, and the list that opens under it.

use super::*;
use crate::theme::Words as _;

/// The height of a line of the font list.
const FONT_ROW_H: f32 = 34.;

/// The family a slot shows now: the user's, or the default when it is not installed.
fn slot_font(slot: FontSlot) -> &'static str {
    match slot {
        FontSlot::Text => theme::font_text(),
        FontSlot::Display => theme::font_display(),
        FontSlot::Mono => theme::font_mono(),
    }
}

/// The quick choices of a slot, the installed ones: the family shown, and what is saved (none
/// for the default).
fn quick_fonts(slot: FontSlot, names: &'static [String]) -> Vec<(&'static str, Option<String>)> {
    let (default, choices): (&'static str, &[&[&str]]) = match slot {
        FontSlot::Text => (
            theme::default_text(),
            &[
                // On a Mac, where the system's font is the default, the bundled one.
                &[theme::INTER],
                &["Segoe UI Variable Text", "Segoe UI Variable"],
                &["Segoe UI"],
                &["SF Pro Text", "SF Pro"],
                &["Helvetica Neue"],
                &[theme::INTER_DISPLAY],
            ],
        ),
        FontSlot::Display => (
            theme::default_display(),
            &[
                &[theme::INTER_DISPLAY],
                &[theme::INTER],
                &["Segoe UI Variable Display", "Segoe UI Variable"],
                &["Segoe UI"],
                &["SF Pro Display", "SF Pro"],
                &["Helvetica Neue"],
            ],
        ),
        FontSlot::Mono => (
            theme::default_mono(),
            &[
                &["Cascadia Mono"],
                &["Cascadia Code"],
                &["Consolas"],
                &["SF Mono"],
                &["Monaco"],
                &["Courier New"],
            ],
        ),
    };
    let mut out = vec![(default, None)];
    for c in choices {
        if let Some(f) = theme::first_font(names, c)
            && !f.eq_ignore_ascii_case(default)
        {
            out.push((f, Some(f.to_owned())));
        }
    }
    out
}

impl SettingsView {
    /// «Шрифты»: a row a slot, its sample under the title and its family on a button; the open
    /// one's list is a cell under it.
    pub(super) fn fonts_group(
        &mut self,
        a: &Appearance,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = L("Fonts", "Шрифты");
        if ui::searching() {
            let rows: Vec<ui::Row> = FontSlot::ALL
                .into_iter()
                .map(|slot| self.font_row(slot, a, p, cx))
                .collect();
            return ui::Group::new(title).icon(FONTS_ICON).rows(rows).build(p);
        }
        let mut cells = Vec::new();
        for (i, slot) in FontSlot::ALL.into_iter().enumerate() {
            cells.push(self.font_row(slot, a, p, cx).ends(i == 0, false).draw(p));
            if self.look_page.picking == Some(slot) {
                let now = slot_font(slot);
                cells.push(
                    self.font_picker(slot, now, a, p, window, cx)
                        .into_any_element(),
                );
            }
        }
        concept_group(title, FONTS_ICON, cells, p)
    }

    fn font_row(
        &mut self,
        slot: FontSlot,
        a: &Appearance,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let now = slot_font(slot);
        let (sample, size) = match slot {
            FontSlot::Text => (
                L("Seeding 4 files to 12 peers", "Раздаётся 4 файла, 12 пиров"),
                13.,
            ),
            FontSlot::Display => (L("1.24 GB/s · Settings", "1,24 ГБ/с · Настройки"), 17.),
            FontSlot::Mono => (
                crate::i18n::L("D:\\Downloads · 25e6438e…3a09", "D:\\Downloads · 25e6438e…3a09"),
                12.,
            ),
        };
        let missing = a.font(slot).filter(|f| !f.eq_ignore_ascii_case(now));
        let open = self.look_page.picking == Some(slot);
        let hover = p.text_3;
        let picker = div()
            .id(SharedString::from(format!("set-font-{}", slot.key())))
            .flex_shrink_0()
            .min_w(px(190.))
            .max_w(px(230.))
            .h(px(30.))
            .px(px(10.))
            .rounded(theme::r(7.))
            .bg(ui::field_bg(p))
            .border_1()
            .border_color(if open { p.text_3 } else { p.line_2 })
            .row(8.)
            .cursor_pointer()
            .key_stop()
            .when(!open, |d| d.hover(move |s| s.border_color(hover)))
            .child(
                div()
                    .rest()
                    .truncate()
                    .font_family(now)
                    .text_size(theme::fs(12.5))
                    .text_color(p.text)
                    .child(theme::font_name(now)),
            )
            .child(theme::svg_icon("chevrons-up-down", 16., p.text_3))
            .on_click(cx.listener(move |this, _, _, cx| {
                let pg = &mut this.look_page;
                pg.picking = if pg.picking == Some(slot) {
                    None
                } else {
                    Some(slot)
                };
                cx.notify();
            }));
        let below = div()
            .col()
            .gap(px(4.))
            .child(
                div()
                    .truncate()
                    .font_family(now)
                    .text(size, size + 6.)
                    .when(slot == FontSlot::Display, |d| {
                        d.font_weight(FontWeight::SEMIBOLD).text_color(p.text)
                    })
                    .when(slot != FontSlot::Display, |d| d.text_color(p.text_2))
                    .child(sample),
            )
            .when_some(missing, |d, f| {
                d.child(
                    div()
                        .text(12., 16.)
                        .text_color(p.amber)
                        .child(Lf!(
                            "“{f}” is not installed; {font} stands in.",
                            "Шрифта «{f}» нет в системе, вместо него {font}",
                            font = theme::font_name(now),
                        )),
                )
            });
        ui::Row::new(
            SharedString::from(format!("set-font-row-{}", slot.key())),
            slot_title(slot),
        )
        .keywords("font family typeface шрифт гарнитура")
        .below(below)
        .control(picker)
        .changed(
            a.font(slot).is_some(),
            cx.listener(move |this, _, _, cx| this.pick_font(slot, None, cx)),
        )
    }

    /// The open list of a font slot: quick choices, a search box and every installed family,
    /// each name in itself. A cell of the fonts' card, under its row.
    fn font_picker(
        &mut self,
        slot: FontSlot,
        now: &'static str,
        a: &Appearance,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let all = theme::installed_fonts(cx);
        let mut chips = div().flex().flex_wrap().items_center().gap(px(6.));
        for (family, save) in quick_fonts(slot, all) {
            let on = match &save {
                None => a.font(slot).is_none(),
                Some(f) => a.font(slot).is_some_and(|g| g.eq_ignore_ascii_case(f)),
            };
            let label = if save.is_none() {
                Lf!("{font} · default", "{font} · по умолчанию", font = theme::font_name(family))
            } else {
                family.to_owned()
            };
            chips = chips.child(
                ui::chip(
                    SharedString::from(format!("set-font-q-{}-{family}", slot.key())),
                    label,
                    on,
                    p,
                )
                .font_family(family)
                .on_click(
                    cx.listener(move |this, _, _, cx| this.pick_font(slot, save.clone(), cx)),
                ),
            );
        }

        let search = self.font_search(window, cx);
        let q = self.look_page.query.trim().to_lowercase();
        let names: Vec<&'static str> = all
            .iter()
            .map(String::as_str)
            .filter(|n| !n.starts_with('@'))
            .filter(|n| q.is_empty() || n.to_lowercase().contains(&q))
            .collect();
        let count = names.len();
        let pal = *p;
        let list = uniform_list(
            "set-font-list",
            count,
            cx.processor(move |_, range: Range<usize>, _, cx| {
                range
                    .filter_map(|i| names.get(i).copied())
                    .map(|name| {
                        let on = name == now;
                        div()
                            .id(SharedString::from(format!("set-font-item-{name}")))
                            .h(px(FONT_ROW_H))
                            .px(px(10.))
                            .row(8.)
                            .rounded(theme::r(6.))
                            .cursor_pointer()
                            .key_stop()
                            .when(on, |d| d.bg(pal.raise_2))
                            .hover(move |s| s.bg(pal.raise_2))
                            .child(
                                div()
                                    .rest()
                                    .truncate()
                                    .font_family(name)
                                    .text_size(theme::fs(15.))
                                    .text_color(if on { pal.text } else { pal.text_2 })
                                    .child(name),
                            )
                            .when(on, |d| d.child(theme::icon(glyph::CHECK, 16., pal.k)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.pick_font(slot, Some(name.to_owned()), cx)
                            }))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.look_page.fonts)
        .h(px(FONT_ROW_H * 6.5));

        let found = Lf!("{count} fonts", "Шрифтов: {count}");
        div()
            .px(px(ui::ROW_X))
            .pt(px(12.))
            .pb(px(8.))
            .col()
            .gap(px(10.))
            .bg(p.bg_2.opacity(if p.dark { 0.35 } else { 0.5 }))
            .child(chips)
            .child(
                div()
                    .row(10.)
                    .child(
                        div()
                            .flex_1()
                            .h(px(32.))
                            .px(px(9.))
                            .rounded(theme::r(8.))
                            .bg(ui::field_bg(p))
                            .border_1()
                            .border_color(p.line_2)
                            .row(6.)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(theme::svg_icon("search", 16., p.text_3))
                            .child(
                                div().rest().child(
                                    Input::new(&search)
                                        .appearance(false)
                                        .bordered(false)
                                        .h(px(28.))
                                        .px_0()
                                        .text_size(theme::fs(13.)),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(theme::fs(12.))
                            .text_color(p.text_3)
                            .child(found),
                    ),
            )
            .child(if count == 0 {
                ui::none(
                    L(
                        "No installed font has that name.",
                        "Такого шрифта нет в системе.",
                    ),
                    p,
                )
                .into_any_element()
            } else {
                // The wheel over the list moves the list alone; at its end the page goes on.
                // Every scrolled box under the pointer takes a wheel event, inner ones first
                // (they paint later), so without this the page slid away under the pointer.
                let fonts = self.look_page.fonts.clone();
                div()
                    .on_scroll(move |e: &ScrollEvent, window, cx| {
                        if list_takes_wheel(&fonts, e, window) {
                            cx.stop_propagation();
                        }
                    })
                    .child(list)
                    .into_any_element()
            })
    }

    fn font_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let placeholder = L("Find a font…", "Найти шрифт…");
        if let Some(s) = self.look_page.search.clone() {
            // Only when the language changed: setting it redraws the box every time.
            if self.look_page.search_lang != Some(lang()) {
                s.update(cx, |st, cx| st.set_placeholder(placeholder, window, cx));
                self.look_page.search_lang = Some(lang());
            }
            return s;
        }
        self.look_page.search_lang = Some(lang());
        let st = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        self.look_page.subs.push(cx.subscribe_in(
            &st,
            window,
            |this, st, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.look_page.query = st.read(cx).value().to_string();
                    this.look_page
                        .fonts
                        .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
                    cx.notify();
                }
            },
        ));
        self.look_page.search = Some(st.clone());
        st
    }
}
