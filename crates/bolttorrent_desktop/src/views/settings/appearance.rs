//! Appearance («Оформление»): the window's look, theme presets of each look, accent, fonts,
//! text size, density. The values live in `crate::appearance::Appearance` (the look and light
//! or dark in `Prefs`); changes go through `AppModel::set_appearance` and show at once. The
//! theme is chosen here only: General links to this page.
//!
//! With width enough a live preview of the window (`preview`) stands in a column beside the page
//! and stays in sight while the groups scroll, with export, import and reset under it
//! (`look_aside`); in a narrow card there is none, and those three are the page's last line.
//! Resting the pointer on a look, a theme or an accent shows it in the preview, and in the small
//! drawings of the two looks, without applying it; a click applies it to the whole window, and
//! the Settings toast «Сохранено · Отменить» takes it back. The groups of «Группы»: the two
//! looks; light/dark and the dark and the light presets of the window's look; the accent (the
//! preset's own, a swatch or any colour); text size, density and corners; the three fonts with a
//! searchable list of the installed ones; motion, smooth scrolling and Mica.
//!
//! The looks, the presets and the accent are drawn as the concept draws them (a heading over the
//! tiles, cells without a title in a card); in a search pass the page hands the search the same
//! choices as titled rows, so «тема» or «акцент» finds them.

use crate::theme::KeyStop as _;
use std::ops::Range;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, AsyncApp, Context, Div, Entity, Focusable as _, FontWeight, Hsla,
    InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, PathPromptOptions,
    ScrollEvent, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Subscription, UniformListScrollHandle, WeakEntity, Window, div, prelude::FluentBuilder as _,
    px, relative, uniform_list,
};

use super::{SettingsView, help::Term, preview, ui};
use crate::{
    api::{AppSettings, Kind, ThemePref},
    appearance::{self as ap, Appearance, Corners, Density, FontSlot, MotionPref, TEXT_SIZES},
    i18n::{L, Lang, lang},
    model::{AppModel, ToastTone},
    prefs::Look,
    theme::{self, Palette, Preset, glyph},
    views::dialogs::tip,
};

/// The page's own state, kept in `SettingsView`.
#[derive(Default)]
pub(super) struct Page {
    /// The font slot whose list is open.
    picking: Option<FontSlot>,
    search: Option<Entity<InputState>>,
    /// The language of the search box's placeholder.
    search_lang: Option<Lang>,
    query: String,
    hex: Option<Entity<InputState>>,
    /// The colour box holds something that is not a colour.
    hex_bad: bool,
    /// The saved accent the colour box was last filled with.
    hex_synced: Option<Option<String>>,
    fonts: UniformListScrollHandle,
    subs: Vec<Subscription>,
    /// What the pointer rests on, shown by the preview instead of what is chosen.
    hover: Option<Hover>,
}

impl Page {
    /// Settings closed or another section opened: the pointer rests on nothing here any more
    /// (a tile that goes away never hears the pointer leave).
    pub(super) fn forget(&mut self) {
        self.hover = None;
    }
}

/// A choice the preview can show before it is made.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hover {
    Look(Look),
    Preset(&'static str),
    /// An accent swatch, or the theme's own (None).
    Accent(Option<u32>),
}

/// What a change on this page may touch, as it was before: «Отменить» puts it back.
#[derive(Clone, PartialEq)]
struct Before {
    a: Appearance,
    theme: ThemePref,
    look: Look,
}

impl Before {
    fn of(m: &AppModel) -> Self {
        Before {
            a: m.prefs.appearance.clone(),
            theme: m.prefs.theme,
            look: m.look(),
        }
    }

    fn restore(&self, m: &mut AppModel, cx: &mut Context<AppModel>) {
        m.set_appearance(self.a.clone(), cx);
        if m.prefs.theme != self.theme {
            save_theme(m, self.theme, cx);
        }
        if m.look() != self.look {
            m.set_look(self.look, cx);
        }
    }
}

/// Light, dark or as Windows: the window's own pref and the app's settings, as General's
/// switch saved it before it moved here.
fn save_theme(m: &mut AppModel, t: ThemePref, cx: &mut Context<AppModel>) {
    m.set_theme(t, cx);
    m.save_app_settings(
        L(
            "Couldn't save the settings",
            "Не удалось сохранить настройки",
        ),
        |s| s.theme = t,
        cx,
    );
}

/// The width of the preview's column beside a page `page_w` px wide (the two together), when the
/// groups keep room enough for four themes in a row and a row's choices.
pub(super) fn aside_width(page_w: f32) -> Option<f32> {
    let ts = ui::text_scale();
    let both = page_w - ASIDE_GAP;
    let w = (both - 560. * ts).min(page_w * 0.36).clamp(288., 380.).floor();
    (both - w >= 476. * ts).then_some(w)
}

/// The room between the groups and the preview.
pub(super) const ASIDE_GAP: f32 = 36.;

/// The names of every theme, for the search.
const THEME_WORDS: &str = "themes presets night graphite midnight contrast paper sand chalk dark fjord oled frost parchment темы ночь графит полночь контраст бумага песок мел тёмная фьорд иней пергамент";

/// Whether the list moved for this wheel event (it has already taken it): it could still go
/// that way before. A list without overflow, or at its end, leaves the event to the page.
fn list_takes_wheel(h: &UniformListScrollHandle, e: &ScrollEvent, window: &Window) -> bool {
    let st = h.0.borrow();
    let Some(size) = st.last_item_size else {
        return false;
    };
    let max = (size.contents.height - size.item.height).max(px(0.));
    let dy = e.delta.pixel_delta(window.line_height()).y;
    let before = st.base_handle.offset().y - dy;
    if max <= px(0.5) {
        false
    } else if dy < px(0.) {
        before > -max + px(0.5)
    } else if dy > px(0.) {
        before < px(-0.5)
    } else {
        false
    }
}

/// The height of a line of the font list.
const FONT_ROW_H: f32 = 34.;

impl SettingsView {
    pub(super) fn appearance(
        &mut self,
        _app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let (a, look, theme_now) = {
            let m = self.model.read(cx);
            (m.prefs.appearance.clone(), m.look(), m.prefs.theme)
        };
        let page = div()
            .flex()
            .flex_col()
            .child(self.look_group(&a, look, p, cx))
            .child(self.theme_group(&a, look, theme_now, p, cx))
            .child(self.accent_group(&a, look, p, window, cx))
            .child(self.sizes_group(&a, p, cx))
            .child(self.fonts_group(&a, p, window, cx))
            .child(self.motion_group(&a, p, window, cx));
        // Beside the preview when it has a column.
        if ui::searching() || self.aside.is_some() {
            return page;
        }
        page.child(self.look_foot(&a, false, p, cx))
    }

    // ---- the preview ---------------------------------------------------------------------------

    /// The look, theme and accent the preview shows: what the pointer rests on, else what is
    /// chosen. A theme of the other look (left under the pointer by a change of look) is not
    /// shown.
    fn shown(
        &self,
        a: &Appearance,
        look: Look,
        dark: bool,
    ) -> (Look, &'static Preset, Option<u32>) {
        let chosen = (look, theme::chosen(a, look, dark), a.accent(look));
        match self.look_page.hover {
            Some(Hover::Look(l)) => (l, theme::chosen(a, l, dark), a.accent(l)),
            Some(Hover::Preset(key)) => match theme::preset(key) {
                Some(pr) if pr.look == look => (look, pr, a.accent(look)),
                _ => chosen,
            },
            Some(Hover::Accent(c)) => (look, chosen.1, c),
            None => chosen,
        }
    }

    /// The pointer came onto (`on`) or left a choice the preview can show.
    fn hover_preview(&mut self, what: Hover, on: bool, cx: &mut Context<Self>) {
        let pg = &mut self.look_page;
        if on && pg.hover != Some(what) {
            pg.hover = Some(what);
            cx.notify();
        } else if !on && pg.hover == Some(what) {
            pg.hover = None;
            cx.notify();
        }
    }

    /// The column beside the page, `w` px wide in a card `h` px high: the preview (as many rows
    /// as there is room for), what it shows, and what is done with the whole appearance at once.
    pub(super) fn look_aside(
        &mut self,
        w: f32,
        h: f32,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        // The header, the words and the buttons under the drawing.
        let room = h - 64. - ui::GROUP_GAP - 200. * ui::text_scale();
        let (a, look, kind) = {
            let m = self.model.read(cx);
            (m.prefs.appearance.clone(), m.look(), m.mode)
        };
        let (l, pr, accent) = self.shown(&a, look, p.dark);
        let q = Palette::of(&pr.tokens, pr.dark, kind, false, l, accent);
        let trying =
            (l, pr.key, accent) != (look, theme::chosen(&a, look, p.dark).key, a.accent(look));
        let name = format!("{} · {}", look_name(l), pr.name());
        div()
            .debug_selector(|| "set-look-aside".to_owned())
            .size_full()
            .pt(px(ui::GROUP_GAP))
            .flex()
            .flex_col()
            .child(preview::window(l, &q, w, room))
            .child(
                div()
                    .mt(px(14.))
                    .text_size(theme::fs(13.5))
                    .line_height(theme::fs(19.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(if trying {
                        L("How the window would look", "Так будет выглядеть окно")
                    } else {
                        L("How the window looks", "Так выглядит окно")
                    }),
            )
            .child(
                div()
                    .mt(px(2.))
                    .truncate()
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if trying { p.text } else { p.text_2 })
                    .child(name),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(18.))
                    .text_color(p.text_2)
                    .child(L(
                        "Rest the pointer on a theme or a colour to try it here. A click applies it.",
                        "Наведите на тему или цвет, чтобы примерить их здесь. Щелчок применит",
                    )),
            )
            .child(self.look_foot(&a, true, p, cx))
    }

    // ---- changing ------------------------------------------------------------------------------

    /// Runs a change of the look, the theme or the appearance. The toast «Сохранено · Отменить»
    /// names `name` (else the row pressed), and «Отменить» puts all three back as they were.
    fn undoable(
        &mut self,
        name: Option<String>,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Self, &mut Context<Self>),
    ) {
        let before = Before::of(self.model.read(cx));
        if let Some(n) = name {
            ui::touch(n.into());
        }
        change(self, cx);
        if Before::of(self.model.read(cx)) == before {
            ui::untouch();
            return;
        }
        self.saved(
            move |this, cx| this.model.update(cx, |m, cx| before.restore(m, cx)),
            cx,
        );
    }

    /// Changes the appearance (named after the row pressed).
    fn edit_appearance(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Appearance)) {
        self.undoable(None, cx, |this, cx| {
            this.model.update(cx, |m, cx| {
                let mut a = m.prefs.appearance.clone();
                edit(&mut a);
                m.set_appearance(a, cx);
            })
        });
    }

    /// Light, dark or as Windows.
    fn pick_mode(&mut self, t: ThemePref, cx: &mut Context<Self>) {
        self.undoable(None, cx, |this, cx| {
            this.model.update(cx, |m, cx| {
                if m.prefs.theme != t {
                    save_theme(m, t, cx);
                }
            })
        });
    }

    fn pick_look(&mut self, l: Look, cx: &mut Context<Self>) {
        let name = match lang() {
            Lang::En => format!("window look “{}”", look_name(l)),
            Lang::Ru => format!("вид окна «{}»", look_name(l)),
        };
        self.undoable(Some(name), cx, |this, cx| {
            this.model.update(cx, |m, cx| {
                if m.look() != l {
                    m.set_look(l, cx);
                }
            })
        });
    }

    /// A preset picks it for its mode and, when the other mode is on screen, switches to it.
    fn pick_preset(&mut self, pr: &'static Preset, shown_dark: bool, cx: &mut Context<Self>) {
        let name = match lang() {
            Lang::En => format!("theme “{}”", pr.name()),
            Lang::Ru => format!("тема «{}»", pr.name()),
        };
        let (look, dark, key) = (pr.look, pr.dark, pr.key);
        self.undoable(Some(name), cx, |this, cx| {
            this.model.update(cx, |m, cx| {
                let mut a = m.prefs.appearance.clone();
                a.set_preset(look, dark, key);
                m.set_appearance(a, cx);
                if dark != shown_dark {
                    save_theme(
                        m,
                        if dark {
                            ThemePref::Dark
                        } else {
                            ThemePref::Light
                        },
                        cx,
                    );
                }
            })
        });
    }

    /// A swatch, or the theme's own accent (None).
    fn pick_accent(&mut self, look: Look, rgb: Option<u32>, name: &str, cx: &mut Context<Self>) {
        // The box shows the chosen colour again, without an error about its text (also when
        // the choice was already this one).
        self.look_page.hex_bad = false;
        self.look_page.hex_synced = None;
        let name = match (lang(), rgb) {
            (Lang::En, Some(_)) => format!("accent “{name}”"),
            (Lang::Ru, Some(_)) => format!("акцент «{name}»"),
            (_, None) => L("the theme's own accent", "акцент из темы").to_owned(),
        };
        self.undoable(Some(name), cx, |this, cx| {
            this.model.update(cx, |m, cx| {
                let mut a = m.prefs.appearance.clone();
                a.set_accent(look, rgb);
                m.set_appearance(a, cx);
            })
        });
        cx.notify();
    }

    fn reset_appearance(&mut self, cx: &mut Context<Self>) {
        self.look_page.picking = None;
        self.look_page.hex_bad = false;
        let name = L("the appearance by default", "оформление по умолчанию").to_owned();
        self.undoable(Some(name), cx, |this, cx| {
            this.model
                .update(cx, |m, cx| m.set_appearance(Appearance::default(), cx))
        });
    }

    fn pick_font(&mut self, slot: FontSlot, family: Option<String>, cx: &mut Context<Self>) {
        ui::touch(slot_title(slot).into());
        self.edit_appearance(cx, |a| a.set_font(slot, family));
    }

    // ---- the window's look ---------------------------------------------------------------------

    /// «Вид окна»: the two tiles under the heading; in a search pass, a row that holds them.
    fn look_group(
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
                    .flex_1()
                    .min_w_0()
                    .p(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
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
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                // Beside the check.
                                div()
                                    .pr(px(22.))
                                    .text_size(theme::fs(13.5))
                                    .line_height(theme::fs(19.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(look_name(l)),
                            )
                            .child(
                                div()
                                    .mt(px(3.))
                                    .text_size(theme::fs(12.))
                                    .line_height(theme::fs(16.))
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

    // ---- light and dark, presets ---------------------------------------------------------------

    /// «Тема»: light or dark, then the presets of the window's look in a cell of their own.
    fn theme_group(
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
        let mut out = div().flex().flex_col();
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
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(theme::fs(12.))
                .line_height(theme::fs(16.))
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
                grid = grid.child(div().flex_1().min_w_0());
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
            .flex()
            .flex_col()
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
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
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
                    .px(px(10.))
                    .h(px((f32::from(theme::fs(16.)) + 15.).max(31.)))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::fs(12.5))
                            .line_height(theme::fs(16.))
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

    // ---- accent --------------------------------------------------------------------------------

    /// «Акцент»: the swatches and a colour of one's own in one cell; in a search pass, a row.
    fn accent_group(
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
                .flex()
                .items_center()
                .gap(px(7.))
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
                            .flex()
                            .items_center()
                            .justify_center()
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
            .flex()
            .items_center()
            .gap(px(8.))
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
                div().flex_1().min_w_0().child(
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
        div().flex().flex_col().child(row).child(
            div()
                .mt(px(12.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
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
                        .text_size(theme::fs(12.))
                        .line_height(theme::fs(16.8)),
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

    // ---- fonts ---------------------------------------------------------------------------------

    /// «Шрифты»: a row a slot, its sample under the title and its family on a button; the open
    /// one's list is a cell under it.
    fn fonts_group(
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
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .key_stop()
            .when(!open, |d| d.hover(move |s| s.border_color(hover)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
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
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .truncate()
                    .font_family(now)
                    .text_size(theme::fs(size))
                    .line_height(theme::fs(size + 6.))
                    .when(slot == FontSlot::Display, |d| {
                        d.font_weight(FontWeight::SEMIBOLD).text_color(p.text)
                    })
                    .when(slot != FontSlot::Display, |d| d.text_color(p.text_2))
                    .child(sample),
            )
            .when_some(missing, |d, f| {
                d.child(
                    div()
                        .text_size(theme::fs(12.))
                        .line_height(theme::fs(16.))
                        .text_color(p.amber)
                        .child(match lang() {
                            Lang::En => format!("“{f}” is not installed; {} stands in.", theme::font_name(now)),
                            Lang::Ru => format!("Шрифта «{f}» нет в\u{a0}системе\u{a0}— вместо него {}", theme::font_name(now)),
                        }),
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
                match lang() {
                    Lang::En => format!("{} · default", theme::font_name(family)),
                    Lang::Ru => format!("{} · по умолчанию", theme::font_name(family)),
                }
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
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded(theme::r(6.))
                            .cursor_pointer()
                            .key_stop()
                            .when(on, |d| d.bg(pal.raise_2))
                            .hover(move |s| s.bg(pal.raise_2))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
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

        let found = match lang() {
            Lang::En => format!("{count} fonts"),
            Lang::Ru => format!("Шрифтов: {count}"),
        };
        div()
            .px(px(ui::ROW_X))
            .pt(px(12.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .bg(p.bg_2.opacity(if p.dark { 0.35 } else { 0.5 }))
            .child(chips)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .h(px(32.))
                            .px(px(9.))
                            .rounded(theme::r(8.))
                            .bg(ui::field_bg(p))
                            .border_1()
                            .border_color(p.line_2)
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(theme::svg_icon("search", 16., p.text_3))
                            .child(
                                div().flex_1().min_w_0().child(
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

    // ---- sizes, motion -------------------------------------------------------------------------

    /// «Размер и плотность»: text size, density and corners.
    fn sizes_group(&mut self, a: &Appearance, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let d = Appearance::default();
        // A size between the choices (from an imported file) lights the nearest one.
        let near = TEXT_SIZES
            .iter()
            .copied()
            .min_by_key(|n| (i64::from(*n) - i64::from(a.text_size)).abs())
            .unwrap_or(a.text_size);
        let labels: Vec<String> = TEXT_SIZES.iter().map(|n| format!("{n}\u{a0}%")).collect();
        let sizes: Vec<(u32, &str)> = TEXT_SIZES
            .iter()
            .copied()
            .zip(labels.iter().map(String::as_str))
            .collect();
        let text =
            ui::Row::new("set-text-row", L("Text size", "Размер текста"))
                .keywords("scale zoom масштаб")
                .control(ui::choice("set-text", &sizes, near, p, |n| {
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.edit_appearance(cx, |a| a.text_size = n)
                    }))
                }))
                .changed(
                    a.text_size != d.text_size,
                    cx.listener(move |this, _, _, cx| {
                        this.edit_appearance(cx, |a| a.text_size = d.text_size)
                    }),
                );
        let densities = Density::ALL.map(|v| {
            (
                v,
                match v {
                    Density::Compact => L("Compact", "Плотно"),
                    Density::Normal => L("Normal", "Обычно"),
                    Density::Comfortable => L("Roomy", "Просторно"),
                },
            )
        });
        let density = ui::Row::new("set-density-row", L("Density", "Плотность"))
            .hint(L(
                "The height of the rows in the list and the table.",
                "Высота строк в\u{a0}списке и таблице",
            ))
            .control(ui::choice("set-density", &densities, a.density, p, |v| {
                Box::new(
                    cx.listener(move |this, _, _, cx| this.edit_appearance(cx, |a| a.density = v)),
                )
            }))
            .changed(
                a.density != d.density,
                cx.listener(move |this, _, _, cx| {
                    this.edit_appearance(cx, |a| a.density = d.density)
                }),
            );
        let corner_items = Corners::ALL.map(|v| {
            (
                v,
                match v {
                    Corners::Rounded => L("Rounded", "Круглые"),
                    Corners::Soft => L("Soft", "Мягкие"),
                    Corners::Square => L("Square", "Прямые"),
                },
            )
        });
        let corners = ui::Row::new("set-corners-row", L("Corners", "Углы"))
            .keywords("radius rounded скругление")
            .control(ui::choice(
                "set-corners",
                &corner_items,
                a.corners,
                p,
                |v| {
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.edit_appearance(cx, |a| a.corners = v)
                    }))
                },
            ))
            .changed(
                a.corners != d.corners,
                cx.listener(move |this, _, _, cx| {
                    this.edit_appearance(cx, |a| a.corners = d.corners)
                }),
            );
        ui::Group::new(L("Size and density", "Размер и плотность"))
            .icon("ruler")
            .row(text)
            .row(density)
            .row(corners)
            .build(p)
    }

    /// «Движение и окно»: motion, smooth scrolling and Mica.
    fn motion_group(
        &mut self,
        a: &Appearance,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let d = Appearance::default();
        let motions = MotionPref::ALL.map(|v| {
            (
                v,
                match v {
                    MotionPref::System => L("As Windows", "Как в Windows"),
                    MotionPref::Full => L("All", "Вся"),
                    MotionPref::Reduced => L("Less", "Меньше"),
                },
            )
        });
        let motion = ui::Row::new("set-motion-row", L("Motion", "Анимация"))
            .hint(L(
                "«As Windows» follows «Show animations». «Less» keeps the fades and drops the movement.",
                "«Как в\u{a0}Windows»\u{a0}— по настройке «Показывать анимацию». «Меньше»\u{a0}— без движения, только плавная смена",
            ))
            .keywords("animation animations анимации движение")
            .control(ui::choice("set-motion", &motions, a.motion, p, |v| {
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.edit_appearance(cx, |a| a.motion = v)
                }))
            }))
            .changed(
                a.motion != d.motion,
                cx.listener(move |this, _, _, cx| this.edit_appearance(cx, |a| a.motion = d.motion)),
            );
        // With less motion (the choice above, or Windows') the wheel steps at once whatever
        // this says (app.rs, `sync_theme`).
        let smooth = ui::switch_row(
            "set-smooth-scroll",
            a.smooth_scroll,
            L("Smooth scrolling", "Плавная прокрутка"),
            p,
            window,
            cx,
        )
        .hint(if cx.reduce_motion() {
            L(
                "Not now: with less motion (above, or Windows' «Show animations» off) the wheel moves a step at once.",
                "Сейчас не действует: при сокращённой анимации (выше или «Показывать анимацию» в\u{a0}Windows) колесо прокручивает сразу на шаг",
            )
        } else {
            L(
                "The mouse wheel glides to its place instead of jumping a notch at a time.",
                "Колесо мыши плавно доводит список до места, а не прыгает на щелчок",
            )
        })
        .keywords("wheel scroll колесо")
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_appearance(cx, |a| a.smooth_scroll = !a.smooth_scroll)
        }))
        .changed(
            a.smooth_scroll != d.smooth_scroll,
            cx.listener(move |this, _, _, cx| {
                this.edit_appearance(cx, |a| a.smooth_scroll = d.smooth_scroll)
            }),
        );
        let has_mica = crate::sys::windows_build() >= crate::app::MICA_BUILD;
        let mica = if has_mica {
            ui::switch_row(
                "set-mica",
                a.mica,
                L("Mica backdrop", "Фон Mica"),
                p,
                window,
                cx,
            )
            .hint(L(
                "Windows 11's backdrop shows a hint of the wallpaper's colour through the window.",
                "Фон Windows 11: сквозь окно чуть проступает цвет обоев",
            ))
            .on_click(cx.listener(|this, _, _, cx| this.edit_appearance(cx, |a| a.mica = !a.mica)))
            .changed(
                a.mica != d.mica,
                cx.listener(move |this, _, _, cx| this.edit_appearance(cx, |a| a.mica = d.mica)),
            )
        } else {
            // Nothing to switch here: the switch stands off and dimmed, the row takes no press.
            ui::Row::new("set-mica", L("Mica backdrop", "Фон Mica"))
                .hint(L(
                    "This version of Windows has no Mica; the window stays opaque.",
                    "В\u{a0}этой версии Windows нет Mica\u{a0}— окно остаётся непрозрачным",
                ))
                .control(
                    div()
                        .opacity(0.5)
                        .child(ui::switch_at("set-mica", false, p, window, cx)),
                )
        };
        ui::Group::new(L("Motion and window", "Движение и окно"))
            .icon("sparkles")
            .row(motion)
            .row(smooth)
            // Windows' own backdrop: a Mac has no such row.
            .rows(
                (!cfg!(target_os = "macos")).then(|| {
                    mica.keywords("transparent backdrop прозрачность фон").help(Term::Mica)
                }),
            )
            .build(p)
    }

    // ---- export, import, reset -----------------------------------------------------------------

    /// «Экспорт…», «Импорт…» and «Сбросить оформление»: under the preview (`column`: the last one
    /// on a line of its own) or under the groups, with the reset at the right.
    fn look_foot(
        &mut self,
        a: &Appearance,
        column: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let changed = *a != Appearance::default();
        let (text, quiet) = (p.text, p.text_3);
        div()
            .mt(px(if column { 16. } else { 20. }))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(8.))
            .gap_y(px(12.))
            .child(
                ui::button(
                    "set-look-export",
                    Some("file-up"),
                    L("Export…", "Экспорт…"),
                    p,
                )
                .tooltip(tip(L(
                    "Save the appearance as a .json file",
                    "Сохранить оформление в файл .json",
                )))
                .on_click(cx.listener(|this, _, _, cx| this.export_appearance(cx))),
            )
            .child(
                ui::button(
                    "set-look-import",
                    Some("file-down"),
                    L("Import…", "Импорт…"),
                    p,
                )
                .tooltip(tip(L(
                    "Load an appearance saved with Export",
                    "Загрузить оформление, сохранённое кнопкой «Экспорт»",
                )))
                .on_click(cx.listener(|this, _, _, cx| this.import_appearance(cx))),
            )
            .child(if column { div().w_full() } else { div().flex_1() })
            .child(
                div()
                    .id("set-look-reset")
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(17.))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .map(|d| {
                        if changed {
                            d.text_color(p.text_2)
                                .underline()
                                .cursor_pointer()
                                .key_stop()
                                .hover(move |s| s.text_color(text))
                                .on_click(cx.listener(|this, _, _, cx| this.reset_appearance(cx)))
                        } else {
                            // Already the default: nothing to reset.
                            d.text_color(quiet)
                        }
                    })
                    .child(L("Reset appearance", "Сбросить оформление")),
            )
    }

    fn export_appearance(&mut self, cx: &mut Context<Self>) {
        let a = self.model.read(cx).prefs.appearance.clone();
        let dir = std::env::home_dir()
            .map(|h| h.join("Documents"))
            .filter(|d| d.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let rx = crate::pick::own_place(&dir, "bolttorrent-theme.json", cx);
        let model = self.model.clone();
        cx.spawn(async move |_: WeakEntity<Self>, cx: &mut AsyncApp| {
            let path = match rx.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => {
                    let what = L(
                        "Couldn't open the save dialog",
                        "Не удалось открыть сохранение",
                    );
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let written = serde_json::to_string_pretty(&a)
                .map_err(anyhow::Error::from)
                .and_then(|text| crate::pick::write(&path, text).map_err(anyhow::Error::from));
            model.update(cx, |m, cx| match written {
                Ok(()) => {
                    let text = match lang() {
                        Lang::En => format!("Appearance saved to {}", path.display()),
                        Lang::Ru => format!("Оформление сохранено в {}", path.display()),
                    };
                    m.toast(text, ToastTone::Info, None, None, cx);
                }
                Err(e) => m.failed(
                    L(
                        "Couldn't save the appearance",
                        "Не удалось сохранить оформление",
                    ),
                    &e,
                    cx,
                ),
            });
        })
        .detach();
    }

    fn import_appearance(&mut self, cx: &mut Context<Self>) {
        let rx = crate::pick::own_files(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        }, cx);
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let path = match rx.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(p) => p,
                    None => return,
                },
                Ok(Err(e)) => {
                    let what = L(
                        "Couldn't open the file picker",
                        "Не удалось открыть выбор файла",
                    );
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let read = crate::pick::read(&path)
                .map_err(anyhow::Error::from)
                .and_then(|t| Appearance::from_json(&t).map_err(anyhow::Error::msg));
            match read {
                // Loaded: the Settings toast says so, and «Отменить» brings the old one back.
                Ok(a) => {
                    let _ = this.update(cx, |this, cx| {
                        this.look_page.picking = None;
                        this.look_page.hex_bad = false;
                        let name = L("the appearance from the file", "оформление из файла");
                        this.undoable(Some(name.to_owned()), cx, |this, cx| {
                            this.model.update(cx, |m, cx| m.set_appearance(a, cx))
                        });
                    });
                }
                Err(e) => model.update(cx, |m, cx| {
                    m.failed(
                        L(
                            "Couldn't load the appearance",
                            "Не удалось загрузить оформление",
                        ),
                        &e,
                        cx,
                    )
                }),
            }
        })
        .detach();
    }
}

/// The icons of the groups drawn here as tiles.
const LOOK_ICON: &str = "layout-list";
const THEME_ICON: &str = "sun-moon";
const ACCENT_ICON: &str = "droplet";
const FONTS_ICON: &str = "type";

/// A group as the concept draws it on the page: its heading over one card of `cells` (rows,
/// and blocks without a title such as a grid of tiles).
fn concept_group(
    title: &str,
    icon: &'static str,
    cells: Vec<AnyElement>,
    p: &Palette,
) -> AnyElement {
    let title = SharedString::from(title.to_owned());
    let frame = ui::group_frame(Some(icon), title.clone(), None, None, ui::card(cells, p), p);
    ui::part(title, false, frame, p).into_any_element()
}

/// A cell of a card without a title (`.g-row.wide`): the row's padding around `content`.
fn wide_cell(content: impl gpui_kit::IntoElement) -> AnyElement {
    div()
        .pt(px(14.))
        .pb(px(ui::ROW_X))
        .px(px(ui::ROW_X))
        .child(content)
        .into_any_element()
}

/// The title of a font slot's row.
fn slot_title(slot: FontSlot) -> &'static str {
    match slot {
        FontSlot::Text => L("Interface", "Интерфейс"),
        FontSlot::Display => L("Big figures and headings", "Крупные цифры и заголовки"),
        FontSlot::Mono => L("Monospaced", "Моноширинный"),
    }
}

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

/// The height of the «on screen» pill.
const PILL_H: f32 = 18.;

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

fn look_name(l: Look) -> &'static str {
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
        .flex()
        .items_center()
        .justify_center()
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
