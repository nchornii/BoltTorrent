//! The window's look, its themes and its accent.

use super::*;
use crate::theme::Words as _;

/// The title of a font slot's row.
pub(super) fn slot_title(slot: FontSlot) -> &'static str {
    match slot {
        FontSlot::Text => L("Interface", "Интерфейс"),
        FontSlot::Display => L("Big figures and headings", "Крупные цифры и заголовки"),
        FontSlot::Mono => L("Monospaced", "Моноширинный"),
    }
}

/// «на экране»: the mode on screen.
fn now_pill(p: &Palette) -> Div {
    div()
        .px(px(7.))
        .h(px(PILL_H))
        .rounded_full()
        .bg(theme::mix(p.k, p.bg, if p.dark { 0.16 } else { 0.12 }))
        .flex()
        .items_center()
        .text_size(theme::fs(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .child(L("on screen", "на экране"))
}

pub(super) fn look_name(l: Look) -> &'static str {
    match l {
        Look::Tablo => L("Tablo", "Табло"),
        Look::Classic => L("Classic", "Классика"),
    }
}

/// A theme's name on its tile, where a long one has no room beside the check.
fn tile_name(pr: &Preset) -> &'static str {
    match pr.key {
        "contrast" | "classic-contrast" => L("Contrast", "Контраст"),
        _ => pr.name(),
    }
}

/// The check on a picked tile.
fn check_badge(p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .size(px(18.))
        .rounded_full()
        .bg(p.k)
        .middle()
        .child(theme::icon(glyph::CHECK, 12., p.k_ink))
}

/// A look drawn in a few blocks of the theme on screen: Tablo's tiles over the list, Classic's
/// menu, tool bar, side bar and rows.
fn look_pic(l: Look, p: &Palette) -> Div {
    let at =
        |x: f32, y: f32, w: f32, h: f32| div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h));
    let pic = div()
        .relative()
        .flex_shrink_0()
        .w(px(112.))
        .h(px(70.))
        .overflow_hidden()
        .rounded(theme::r(7.))
        .bg(p.bg)
        .border_1()
        .border_color(p.line_2);
    match l {
        Look::Tablo => {
            let tile = |x: f32, w: f32| {
                at(x, 7., w, 22.)
                    .rounded(px(3.))
                    .bg(p.raise_2)
                    .border_1()
                    .border_color(p.line)
            };
            let bar = |y: f32| at(7., y, 96., 7.).rounded(px(3.)).bg(p.raise_3);
            pic.child(tile(7., 46.).child(at(4., 10., 18., 6.).rounded(px(2.)).bg(p.text)))
                .child(tile(57., 21.))
                .child(tile(82., 21.))
                .child(bar(35.).child(at(78., 2., 14., 3.).rounded(px(2.)).bg(p.k)))
                .child(bar(46.))
                .child(bar(57.))
        }
        Look::Classic => {
            let soft = theme::mix(p.k, p.bg, if p.dark { 0.16 } else { 0.12 });
            let rowb = |y: f32| at(30., y, 74., 6.).rounded(px(3.)).bg(p.raise_3);
            pic.child(at(0., 0., 110., 9.).bg(p.raise_2))
                .child(at(4., 12., 40., 6.).rounded(px(3.)).bg(p.text))
                .child(at(0., 21., 26., 47.).bg(p.raise_2))
                .child(
                    at(30., 25., 74., 6.)
                        .rounded(px(3.))
                        .overflow_hidden()
                        .bg(soft)
                        .child(at(0., 0., 2., 6.).bg(p.k)),
                )
                .child(rowb(35.))
                .child(rowb(45.))
                .child(rowb(55.))
        }
    }
}

impl SettingsView {
    /// «Вид окна»: the two tiles under the heading; in a search pass, a row that holds them.
    pub(super) fn look_group(
        &mut self,
        a: &Appearance,
        look: Look,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = L("Window look", "Вид окна");
        if ui::searching() {
            let tiles = self.look_tiles(a, look, false, p, cx);
            return ui::Group::new(title)
                .icon(LOOK_ICON)
                .row(
                    ui::Row::new("set-look-row", title)
                        .hint(L("Tablo or Classic", "Табло или Классика"))
                        .keywords("look tablo classic табло классика")
                        .wide()
                        .control(tiles),
                )
                .build(p);
        }
        let tiles = div()
            .debug_selector(|| "set-look-row".to_owned())
            .relative()
            // A jump to «Вид окна» lands here (the row of a search pass has this id).
            .children(ui::jump_anchor("set-look-row", p))
            .child(self.look_tiles(a, look, true, p, cx));
        let frame = ui::group_frame(Some(LOOK_ICON), title, None, None, tiles, p);
        ui::part(title, false, frame, p).into_any_element()
    }

    /// The two looks as tiles, each with a small drawing of itself in its own theme (the one under
    /// the pointer, while it rests on one). `live`: the pointer on a tile shows it in the preview
    /// (not in search results, where there is no preview).
    fn look_tiles(
        &mut self,
        a: &Appearance,
        look: Look,
        live: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let shown = self.shown(a, look, p.dark);
        let mut row = div().flex().gap(px(10.));
        for (l, line) in [
            (
                Look::Tablo,
                L(
                    "Big figures and tiles",
                    "Крупные цифры и\u{a0}плитки",
                ),
            ),
            (
                Look::Classic,
                L(
                    "A table, as in qBittorrent",
                    "Таблица, как в\u{a0}qBittorrent",
                ),
            ),
        ] {
            let on = l == look;
            let (pr, accent) = if shown.0 == l {
                (shown.1, shown.2)
            } else {
                (theme::chosen(a, l, p.dark), a.accent(l))
            };
            let q = Palette::of(&pr.tokens, pr.dark, Kind::Intake, false, l, accent);
            let (hover, press) = (p.raise_2, p.raise_3);
            row = row.child(
                div()
                    .id(SharedString::from(format!("set-look-tile-{}", l.as_str())))
                    .relative()
                    .rest()
                    .p(px(10.))
                    .row(14.)
                    .rounded(theme::r(12.))
                    .bg(if on { theme::picked_bg(p) } else { p.raise })
                    .border_1()
                    .border_color(if on { theme::picked_bg(p) } else { p.line })
                    .cursor_pointer()
                    .key_stop()
                    .when(!on, |d| {
                        d.hover(move |s| s.bg(hover)).active(move |s| s.bg(press))
                    })
                    .child(look_pic(l, &q))
                    .child(
                        div()
                            .rest()
                            .col()
                            .child(
                                // Beside the check.
                                div()
                                    .pr(px(22.))
                                    .text(13.5, 19.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(look_name(l)),
                            )
                            .child(
                                div()
                                    .mt(px(3.))
                                    .text(12., 16.)
                                    .text_color(if on { p.text_2 } else { p.text_3 })
                                    .child(line),
                            ),
                    )
                    .when(on, |d| {
                        d.child(check_badge(p).absolute().top(px(9.)).right(px(9.)))
                    })
                    .when(live, |d| {
                        d.on_hover(cx.listener(move |this, on: &bool, _, cx| {
                            this.hover_preview(Hover::Look(l), *on, cx)
                        }))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.pick_look(l, cx))),
            );
        }
        row
    }

    /// «Тема»: light or dark, then the presets of the window's look in a cell of their own.
    pub(super) fn theme_group(
        &mut self,
        a: &Appearance,
        look: Look,
        now: ThemePref,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = L("Theme", "Тема");
        let items = [
            (ThemePref::System, L("Match Windows", "Как в Windows")),
            (ThemePref::Dark, L("Dark", "Тёмная")),
            (ThemePref::Light, L("Light", "Светлая")),
        ];
        let mode = ui::Row::new(
            "set-look-mode-row",
            L("Light or dark", "Светлая или тёмная"),
        )
        .keywords("theme dark light system тема тёмная светлая системная")
        .control(ui::choice("set-look-mode", &items, now, p, |t| {
            Box::new(cx.listener(move |this, _, _, cx| this.pick_mode(t, cx)))
        }))
        .changed(
            now != ThemePref::default(),
            cx.listener(|this, _, _, cx| this.pick_mode(ThemePref::default(), cx)),
        );
        let live = !ui::searching();
        let grid = self.preset_grid(a, look, live, p, cx);
        if !live {
            return ui::Group::new(title)
                .icon(THEME_ICON)
                .row(mode)
                .row(
                    ui::Row::new("set-presets-row", L("Themes", "Темы"))
                        .hint(L(
                            "The dark and the light themes of the window's look.",
                            "Тёмные и светлые темы вида окна",
                        ))
                        .keywords(THEME_WORDS)
                        .wide()
                        .control(grid),
                )
                .build(p);
        }
        concept_group(
            title,
            THEME_ICON,
            vec![mode.ends(true, false).draw(p), wide_cell(grid)],
            p,
        )
    }

    /// The dark and the light presets of `look`, each under its heading (the one on screen
    /// says so), four tiles to a row.
    fn preset_grid(
        &mut self,
        a: &Appearance,
        look: Look,
        live: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut out = div().col();
        for dark in [true, false] {
            let title = if dark {
                L("Dark", "Тёмные")
            } else {
                L("Light", "Светлые")
            };
            // Both heads are as tall as the «on screen» pill, which only one of them shows: the
            // tiles under them stay put when the theme flips.
            let head = div()
                .mt(px(if dark { 0. } else { 14. }))
                .mb(px(8.))
                .min_h(px(PILL_H))
                .row(8.)
                .text(12., 16.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_2)
                .child(title)
                .when(dark == p.dark, |d| d.child(now_pill(p)));
            // Four to a row; a short row keeps the tiles as wide as a full one.
            let mut grid = div().flex().gap(px(10.));
            let mut n = 0;
            for pr in theme::presets(look, dark) {
                let on = theme::chosen(a, look, dark).key == pr.key;
                grid = grid.child(self.preset_tile(pr, on, a, live, p, cx));
                n += 1;
            }
            for _ in n..4 {
                grid = grid.child(div().rest());
            }
            out = out.child(head).child(grid);
        }
        out
    }

    /// A preset as a tile: a sample of the window in its colours with the accent on it, its
    /// name, and a check when it is the one chosen for its mode.
    fn preset_tile(
        &mut self,
        pr: &'static Preset,
        on: bool,
        a: &Appearance,
        live: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // Classic's own accent is Intake's blue, as the window behind Settings mostly shows.
        let q = Palette::of(
            &pr.tokens,
            pr.dark,
            Kind::Intake,
            false,
            pr.look,
            a.accent(pr.look),
        );
        let line = |w: f32, c: Hsla| div().w(relative(w)).h(px(4.)).rounded(px(2.)).bg(c);
        let card = div()
            .absolute()
            .left(px(10.))
            .right(px(46.))
            .top(px(12.))
            .h(px(36.))
            .py(px(6.))
            .px(px(8.))
            .col()
            .gap(px(4.))
            .rounded(theme::r(6.))
            .bg(q.bg_2)
            .border_1()
            .border_color(q.line_2)
            .child(line(0.7, q.text))
            .child(line(0.45, q.text_3))
            .child(
                div()
                    .mt_auto()
                    .h(px(3.))
                    .overflow_hidden()
                    .rounded(px(2.))
                    .bg(theme::over(gpui_kit::hsla(0., 0., 0.5, 0.28), q.bg_2))
                    .child(div().w(relative(0.62)).h_full().bg(q.k)),
            );
        let pill = div()
            .absolute()
            .right(px(8.))
            .top(px(12.))
            .h(px(20.))
            .px(px(7.))
            .flex()
            .items_center()
            .rounded_full()
            .bg(q.k)
            .text_size(px(11.))
            .font_weight(FontWeight::BOLD)
            .text_color(q.k_ink)
            .child("Aa");
        let mut dots = div()
            .absolute()
            .right(px(9.))
            .bottom(px(9.))
            .flex()
            .gap(px(3.));
        for c in [q.green, q.blue, q.amber, q.red] {
            dots = dots.child(div().size(px(6.)).rounded_full().bg(c));
        }
        let sample = div()
            .relative()
            .h(px(64.))
            .mx(px(1.))
            .mt(px(1.))
            .overflow_hidden()
            .rounded_t(theme::r(8.))
            .bg(q.bg)
            .child(card)
            .child(pill)
            .child(dots);
        let key = pr.key;
        let shown_dark = p.dark;
        let (hover, press) = (p.raise_3, p.raise_2);
        // The name's strip is the tile's ground: filled when the theme is picked.
        let ground = if on { theme::picked_bg(p) } else { p.raise_2 };
        div()
            .id(SharedString::from(format!("set-preset-{key}")))
            .relative()
            .rest()
            .col()
            .overflow_hidden()
            .rounded(theme::r(10.))
            .bg(ground)
            .border_1()
            .border_color(p.line)
            .cursor_pointer()
            .key_stop()
            .when(!on, |d| d.hover(move |s| s.bg(hover)).active(move |s| s.bg(press)))
            .child(sample)
            .child(
                div()
                    .px(px(7.))
                    .h(px((f32::from(theme::fs(16.)) + 15.).max(31.)))
                    .row(4.)
                    .child(
                        div()
                            .rest()
                            .truncate()
                            .text(12., 16.)
                            // One weight: the picked tile is told by its ground and check.
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if on { p.text } else { p.text_2 })
                            .child(tile_name(pr)),
                    )
                    .when(on, |d| d.child(check_badge(p))),
            )
            .when(live, |d| {
                d.on_hover(cx.listener(move |this, on: &bool, _, cx| {
                    this.hover_preview(Hover::Preset(key), *on, cx)
                }))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.pick_preset(pr, shown_dark, cx)))
    }

    /// «Акцент»: the swatches and a colour of one's own in one cell; in a search pass, a row.
    pub(super) fn accent_group(
        &mut self,
        a: &Appearance,
        look: Look,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = L("Accent", "Акцент");
        let live = !ui::searching();
        let block = self.accent_block(a, look, live, p, window, cx);
        if !live {
            return ui::Group::new(title)
                .icon(ACCENT_ICON)
                .row(
                    ui::Row::new("set-accent-row", title)
                        .hint(L(
                            "The colour of buttons, selection and bars, or your own #RRGGBB.",
                            "Цвет кнопок, выделения и полос или свой #RRGGBB",
                        ))
                        .keywords("accent colour color hex swatch цвет свой")
                        .wide()
                        .control(block),
                )
                .build(p);
        }
        concept_group(title, ACCENT_ICON, vec![wide_cell(block)], p)
    }

    fn accent_block(
        &mut self,
        a: &Appearance,
        look: Look,
        live: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let saved = a.accent(look);
        let own = theme::chosen(a, look, p.dark).tokens;
        let own_color: Hsla = gpui_kit::rgba(match look {
            Look::Classic => own.blue,
            Look::Tablo => own.green,
        })
        .into();

        let mut row = div().flex().flex_wrap().items_center().gap(px(8.));
        let own_on = saved.is_none();
        let air = self.model.read(cx).air_on();
        let (hover, press) = (p.raise_2, p.raise_3);
        row = row.child(
            div()
                .id("set-accent-own")
                .relative()
                .flex_shrink_0()
                .h(px(30.))
                .pl(px(6.))
                .pr(px(12.))
                .mr(px(4.))
                .rounded_full()
                .border_1()
                .border_color(if own_on { theme::picked_bg(p) } else { p.line_2 })
                .when(own_on, |d| d.bg(theme::picked_bg(p)))
                .row(7.)
                .cursor_pointer()
                .key_stop()
                .when(!own_on, |d| d.hover(move |s| s.bg(hover)).active(move |s| s.bg(press)))
                .child(
                    // Classic's own accent is two colours: blue Intake, green Air.
                    div()
                        .flex()
                        .child(div().size(px(16.)).rounded_full().bg(own_color))
                        .when(look == Look::Classic && air, |d| {
                            d.child(
                                div()
                                    .ml(px(-6.))
                                    .size(px(16.))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(p.raise)
                                    .bg(Hsla::from(gpui_kit::rgba(own.green))),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(theme::fs(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if own_on { p.text } else { p.text_2 })
                        .child(L("Theme's own", "Из темы")),
                )
                .when(live, |d| {
                    d.on_hover(cx.listener(|this, on: &bool, _, cx| {
                        this.hover_preview(Hover::Accent(None), *on, cx)
                    }))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.pick_accent(look, None, "", cx))),
        );
        for (en, ru, rgb) in theme::SWATCHES {
            let on = saved == Some(rgb);
            let c = Hsla::from(gpui_kit::rgb(rgb));
            let hover = p.raise_3;
            row = row.child(
                // The picked colour carries a check; the pointer's ground shows round the others.
                div()
                    .id(SharedString::from(format!("set-accent-{rgb:06x}")))
                    .flex_shrink_0()
                    .size(px(32.))
                    .p(px(3.))
                    .rounded_full()
                    .cursor_pointer()
                    .key_stop()
                    .when(!on, |d| d.hover(move |s| s.bg(hover)))
                    .child(
                        div()
                            .size_full()
                            .rounded_full()
                            .bg(c)
                            .border_1()
                            .border_color(gpui_kit::black().opacity(0.14))
                            .middle()
                            .when(on, |d| d.child(theme::svg_icon("check", 16., theme::ink_for(c)))),
                    )
                    .tooltip(tip(L(en, ru)))
                    .when(live, |d| {
                        d.on_hover(cx.listener(move |this, on: &bool, _, cx| {
                            this.hover_preview(Hover::Accent(Some(rgb)), *on, cx)
                        }))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pick_accent(look, Some(rgb), L(en, ru), cx)
                    })),
            );
        }
        let hex = self.hex_box(window, cx);
        let focused = hex.read(cx).focus_handle(cx).is_focused(window);
        let saved_text = a.accent_text(look).map(str::to_owned);
        if !focused && self.look_page.hex_synced.as_ref() != Some(&saved_text) {
            let v = saved_text.clone().unwrap_or_default();
            hex.update(cx, |s, cx| s.set_value(v, window, cx));
            self.look_page.hex_synced = Some(saved_text);
            self.look_page.hex_bad = false;
        }
        let preview = ap::parse_hex(hex.read(cx).value().trim()).or(saved);
        let bad = self.look_page.hex_bad;
        let focus = hex.read(cx).focus_handle(cx);
        let field_h = (f32::from(theme::fs(13.)) + 17.).max(30.);
        let field = div()
            .flex_shrink_0()
            .w(px(150. * ui::text_scale()))
            .h(px(field_h))
            .px(px(10.))
            .row(8.)
            .rounded(theme::r(7.))
            .bg(ui::field_bg(p))
            .border_1()
            .border_color(if bad {
                p.red
            } else if focused {
                p.text_3
            } else {
                p.line_2
            })
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.focus(&focus, cx);
            })
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(14.))
                    .rounded_full()
                    .border_1()
                    .map(|d| match preview {
                        Some(c) => d
                            .bg(Hsla::from(gpui_kit::rgb(c)))
                            .border_color(gpui_kit::black().opacity(0.18)),
                        None => d.border_color(p.line_2),
                    }),
            )
            .child(
                div().rest().child(
                    Input::new(&hex)
                        .appearance(false)
                        .bordered(false)
                        .h(px(field_h - 2.))
                        .px_0()
                        .font_family(theme::font_mono())
                        .text_size(theme::fs(12.)),
                ),
            );
        let line = if bad {
            div().text_color(p.red).child(L(
                "A colour is written #RRGGBB, for example #FF5D8F.",
                "Цвет записывается как #RRGGBB, например #FF5D8F.",
            ))
        } else {
            div().text_color(p.text_3).child(match look {
                Look::Tablo => L(
                    "For switches, buttons, bars and what is selected",
                    "Им красятся переключатели, кнопки, полосы и выделенное",
                ),
                Look::Classic if air => L(
                    "For buttons, bars and what is selected, downloads and VPN seeding alike. The colours of states stay",
                    "Им красятся кнопки, полосы и выделенное, и у\u{a0}загрузок, и у\u{a0}раздачи через VPN. Цвета состояний остаются",
                ),
                Look::Classic => L(
                    "For buttons, bars and what is selected. The colours of states stay",
                    "Им красятся кнопки, полосы и выделенное. Цвета состояний остаются",
                ),
            })
        };
        div().col().child(row).child(
            div()
                .mt(px(12.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .row(10.)
                        .child(
                            div()
                                .text_size(theme::fs(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_2)
                                .child(L("Your own colour", "Свой цвет")),
                        )
                        .child(field),
                )
                .child(
                    line.flex_1()
                        .min_w(px(200.))
                        .text(12., 16.8),
                ),
        )
    }

    /// The box for a colour of one's own, made once.
    fn hex_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(h) = &self.look_page.hex {
            return h.clone();
        }
        let st = cx.new(|cx| InputState::new(window, cx).placeholder("#RRGGBB"));
        self.look_page.subs.push(cx.subscribe_in(
            &st,
            window,
            |this, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::Change => this.hex_typed(false, cx),
                InputEvent::Blur | InputEvent::PressEnter { .. } => this.hex_typed(true, cx),
                InputEvent::Focus => {}
            },
        ));
        self.look_page.hex = Some(st.clone());
        st
    }

    /// Six digits show at once; a short "#abc" counts once the box is left. What is not a
    /// colour is told under the swatches when the box is left or can no longer become one.
    fn hex_typed(&mut self, done: bool, cx: &mut Context<Self>) {
        let Some(hex) = &self.look_page.hex else {
            return;
        };
        let text = hex.read(cx).value().to_string();
        let t = text.trim();
        let digits = t.trim_start_matches('#');
        let look = self.model.read(cx).look();
        // An emptied box, once left, shows the colour in effect again.
        if done && t.is_empty() {
            self.look_page.hex_synced = None;
            cx.notify();
        }
        let bad = match ap::parse_hex(t) {
            _ if t.is_empty() => false,
            Some(rgb) if digits.len() == 6 || done => {
                if self.model.read(cx).prefs.appearance.accent(look) != Some(rgb) {
                    ui::touch(L("Your own colour", "Свой цвет").into());
                    self.edit_appearance(cx, |a| a.set_accent(look, Some(rgb)));
                }
                false
            }
            Some(_) => false,
            None => done || digits.len() > 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()),
        };
        if bad != self.look_page.hex_bad {
            self.look_page.hex_bad = bad;
            cx.notify();
        }
    }
}
