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
//!
//! In `appearance/`: `looks` (look, themes, accent), `fonts`, `rest` (sizes, motion, a theme as a file).

mod looks;
mod fonts;
mod rest;

use crate::theme::{KeyStop as _, Words as _};
use std::ops::Range;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, AsyncApp, Context, Div, Entity, Focusable as _, FontWeight, Hsla,
    InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, PathPromptOptions,
    ScrollEvent, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription,
    UniformListScrollHandle, WeakEntity, Window, div, prelude::FluentBuilder as _, px, relative,
    uniform_list,
};

use super::{SettingsView, help::Term, preview, ui};
use crate::{
    api::{AppSettings, Kind, ThemePref},
    appearance::{self as ap, Appearance, Corners, Density, FontSlot, MotionPref, TEXT_SIZES},
    i18n::{L, Lf, Lang, lang},
    model::{AppModel, ToastTone},
    prefs::Look,
    theme::{self, Palette, Preset, glyph},
    views::dialogs::tip,
};

use looks::{look_name, slot_title};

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
            .col()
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
            .col()
            .child(preview::window(l, &q, w, room))
            .child(
                div()
                    .mt(px(14.))
                    .text(13.5, 19.)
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
                    .text(12., 16.)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if trying { p.text } else { p.text_2 })
                    .child(name),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text(12.5, 18.)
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
        let name = Lf!("window look “{look}”", "вид окна «{look}»", look = look_name(l));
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
        let name = Lf!("theme “{name}”", "тема «{name}»", name = pr.name());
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
        let name = match rgb {
            Some(_) => Lf!("accent “{name}”", "акцент «{name}»"),
            None => L("the theme's own accent", "акцент из темы").to_owned(),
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

/// The height of the «on screen» pill.
const PILL_H: f32 = 18.;
