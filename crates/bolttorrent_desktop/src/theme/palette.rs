//! The colours of the window as they are now (`colors`), made from a theme, an accent and the look, and the
//! arithmetic behind them.

use super::*;

/// With the Mica backdrop the window's background lets this much of the token through: the same
/// colour, with a touch of the wallpaper's tint (none when Mica is not there).
pub const MICA_BG_ALPHA: f32 = 0.94;

pub(super) fn hsla(v: u32) -> Hsla {
    rgba(v).into()
}

/// `color-mix(in srgb, a p, b)`.
pub fn mix(a: Hsla, b: Hsla, p: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let q = 1.0 - p;
    Hsla::from(Rgba {
        r: a.r * p + b.r * q,
        g: a.g * p + b.g * q,
        b: a.b * p + b.b * q,
        a: a.a * p + b.a * q,
    })
}

/// The tokens of the current theme as colours, and the open tab's colour. A GPUI global:
/// `theme::colors(cx)`.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    /// The window's look: Tablo and Classic have their own tokens and tab colours.
    pub look: Look,
    /// The window is on the Mica backdrop: its background is painted translucent.
    pub mica: bool,
    pub bg: Hsla,
    pub bg_2: Hsla,
    pub raise: Hsla,
    pub raise_2: Hsla,
    pub raise_3: Hsla,
    pub line: Hsla,
    pub line_2: Hsla,
    pub text: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    /// `Tokens::faint`: zeros and what is off, never words to read.
    pub faint: Hsla,
    pub green: Hsla,
    pub green_ink: Hsla,
    /// Blue as a fill (Classic's Intake buttons, a download's bar) with white words on it
    /// (`blue_ink`, 4.5:1 and more); words written in blue take `blue_text`.
    pub blue: Hsla,
    pub blue_ink: Hsla,
    /// Blue for words on the window's grounds: `blue`, lightened (dark) or deepened (light)
    /// until it reads at 4.5:1 on every ground. Dark Classic's fill blue (#2563eb, round 13)
    /// stands only 3.6:1 on its near-black.
    pub blue_text: Hsla,
    pub red: Hsla,
    pub amber: Hsla,
    pub gray: Hsla,
    pub surface: Hsla,
    pub menu: Hsla,
    pub piece_miss: Hsla,
    pub smoke: Hsla,
    /// Classic's `--card`, `--card2`, `--sel`, `--hov` (`views::classic::ui::tok`).
    pub card: Hsla,
    pub card2: Hsla,
    pub sel: Hsla,
    pub hov: Hsla,
    /// The mark of a selected row: Classic's blue, Tablo's lime, or the user's accent.
    pub select: Hsla,
    /// `--k`: the open tab's colour (green Air, blue Intake) and the ink on it.
    pub k: Hsla,
    pub k_ink: Hsla,
    /// The user's accent and its ink, for every tab; none: the preset's own.
    custom: Option<(Hsla, Hsla)>,
    pub(super) shadow: (u32, f32, f32),
    pub(super) shadow_sm: (u32, f32, f32),
}

impl Global for Palette {}

impl Palette {
    /// The default theme of a look: what a user who never opened «Оформление» sees.
    pub fn new(dark: bool, kind: Kind, mica: bool, look: Look) -> Self {
        Palette::themed(dark, kind, mica, look, &Appearance::default())
    }

    /// The theme the appearance picks for a look in dark or light, with its accent.
    pub fn themed(dark: bool, kind: Kind, mica: bool, look: Look, a: &Appearance) -> Self {
        let t = chosen(a, look, dark).tokens;
        Palette::of(&t, dark, kind, mica, look, a.accent(look))
    }

    /// The palette of some tokens, with `accent` (0xRRGGBB) instead of the tokens' own.
    pub fn of(
        t: &Tokens,
        dark: bool,
        kind: Kind,
        mica: bool,
        look: Look,
        accent: Option<u32>,
    ) -> Self {
        let mut p = Palette {
            dark,
            look,
            mica,
            bg: hsla(t.bg),
            bg_2: hsla(t.bg_2),
            raise: hsla(t.raise),
            raise_2: hsla(t.raise_2),
            raise_3: hsla(t.raise_3),
            line: hsla(t.line),
            line_2: hsla(t.line_2),
            text: hsla(t.text),
            text_2: hsla(t.text_2),
            text_3: hsla(t.text_3),
            faint: hsla(t.faint),
            green: hsla(t.green),
            green_ink: hsla(t.green_ink),
            blue: hsla(t.blue),
            blue_ink: hsla(t.blue_ink),
            blue_text: text_tone(t.blue, t),
            red: hsla(t.red),
            amber: hsla(t.amber),
            gray: hsla(t.gray),
            surface: hsla(t.surface),
            menu: hsla(t.menu),
            piece_miss: hsla(t.piece_miss),
            smoke: hsla(t.smoke),
            card: hsla(t.card),
            card2: hsla(t.card2),
            sel: hsla(t.sel),
            hov: hsla(t.hov),
            select: hsla(match look {
                Look::Classic => t.blue,
                Look::Tablo => t.green,
            }),
            k: Hsla::default(),
            k_ink: Hsla::default(),
            custom: None,
            shadow: t.shadow,
            shadow_sm: t.shadow_sm,
        };
        if let Some(rgb) = accent {
            let pair = accent_pair(rgb_hsla(rgb), t, dark, look);
            p.custom = Some(pair);
            p.select = pair.0;
            match look {
                // Tablo's lime is its one accent, also where the views say `green`.
                Look::Tablo => (p.green, p.green_ink) = pair,
                // Classic's green and blue stay the colours of a torrent's state; a selected
                // row takes a tint of the accent, as it took one of the blue.
                Look::Classic => p.sel = mix(pair.0, p.bg, if dark { 0.16 } else { 0.11 }),
            }
        }
        (p.k, p.k_ink) = p.accent(kind);
        p
    }

    /// A tab's colour and its ink. Tablo gives both tabs the one lime (black on paper);
    /// Classic paints Air green and Intake blue, like the state of a torrent. The user's own
    /// accent is the colour of both tabs.
    pub fn accent(&self, kind: Kind) -> (Hsla, Hsla) {
        if let Some(pair) = self.custom {
            return pair;
        }
        match (self.look, kind) {
            (Look::Classic, Kind::Intake) => (self.blue, self.blue_ink),
            _ => (self.green, self.green_ink),
        }
    }

    /// The tab's colour for words («Скачать» in a row, a link, «скачается»): `k` itself where it
    /// reads at 4.5:1 on every ground, else moved toward the text until it does. The grounds are
    /// those of a picked row too and, in the dark, of a button tinted with `k` under the pointer
    /// (none stands in a menu). `k` alone is a fill: dark Classic's blue was made for white words
    /// on it.
    pub fn k_text(&self) -> Hsla {
        let tinted = [self.bg, self.bg_2, self.surface, self.card].map(|g| {
            let g = picked_over(self, g);
            luminance(if self.dark { over(self.k.opacity(TINT_HOVER), g) } else { g })
        });
        let grounds = tinted.into_iter().chain([luminance(picked_over(self, self.menu))]);
        // The one nearest to the words decides.
        let near = grounds.reduce(if self.dark { f32::max } else { f32::min });
        let near = near.unwrap_or_default();
        std::iter::once(self.k)
            .chain((1..=20).map(|i| mix(self.text, self.k, i as f32 / 20.)))
            .find(|m| {
                let l = luminance(*m);
                (l.max(near) + 0.05) / (l.min(near) + 0.05) >= 4.5
            })
            .unwrap_or(self.text)
    }

    /// The window background: `--bg`, see-through on Mica.
    pub fn window_bg(&self) -> Hsla {
        if self.mica {
            self.bg.opacity(MICA_BG_ALPHA)
        } else {
            self.bg
        }
    }

    pub fn shadow(&self) -> Vec<BoxShadow> {
        let tight = if self.dark { 0x00000055 } else { 0x0f17201a };
        vec![shadow_of((tight, 2., 8.)), shadow_of(self.shadow)]
    }

    pub fn shadow_sm(&self) -> Vec<BoxShadow> {
        let tight = if self.dark { 0x00000044 } else { 0x0f172012 };
        vec![shadow_of((tight, 1., 3.)), shadow_of(self.shadow_sm)]
    }
}

/// How much of the tab's colour a tinted button has in a dark theme: at rest, under the pointer.
pub const TINT: f32 = 0.15;

pub const TINT_HOVER: f32 = 0.24;

fn shadow_of((color, y, blur): (u32, f32, f32)) -> BoxShadow {
    BoxShadow {
        color: hsla(color),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

/// The current palette.
pub fn colors(cx: &App) -> Palette {
    *cx.global::<Palette>()
}

pub(super) fn rgb_hsla(rgb: u32) -> Hsla {
    gpui_kit::rgb(rgb).into()
}

/// WCAG relative luminance of an opaque colour.
pub fn luminance(c: Hsla) -> f32 {
    let lin = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let c = c.to_rgb();
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// WCAG contrast ratio of two opaque colours, 1 to 21.
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// A see-through colour as it shows over `under`.
pub fn over(c: Hsla, under: Hsla) -> Hsla {
    mix(Hsla { a: 1., ..c }, under, c.a)
}

/// `c`, moved toward `to` until it stands `min` apart from `bg` (`to` itself at worst).
fn readable(c: Hsla, bg: Hsla, min: f32, to: Hsla) -> Hsla {
    (0..=20)
        .map(|i| mix(to, c, i as f32 / 20.))
        .find(|m| contrast(*m, bg) >= min)
        .unwrap_or(to)
}

/// The grounds words are written on (window, tile or panel, dialog, menu, Classic card).
pub(super) fn grounds(t: &Tokens) -> [Hsla; 5] {
    [t.bg, t.bg_2, t.surface, t.menu, t.card].map(hsla)
}

/// A colour of the tokens used for words: itself where it reads at 4.5:1 on every ground,
/// else moved toward the text colour until it does.
fn text_tone(c: u32, t: &Tokens) -> Hsla {
    let (c, to) = (hsla(c), hsla(t.text));
    (0..=20)
        .map(|i| mix(to, c, i as f32 / 20.))
        .find(|m| grounds(t).iter().all(|g| contrast(*m, *g) >= 4.5))
        .unwrap_or(to)
}

/// The ink for text on a fill of `c`: a deep or a pale tint of it, else black or white.
pub fn ink_for(c: Hsla) -> Hsla {
    let (black, white) = (gpui_kit::black(), gpui_kit::white());
    let deep = mix(c, black, 0.1);
    let pale = mix(c, white, 0.06);
    let best = if contrast(deep, c) >= contrast(pale, c) {
        deep
    } else {
        pale
    };
    if contrast(best, c) >= 4.5 {
        best
    } else if contrast(black, c) >= contrast(white, c) {
        black
    } else {
        white
    }
}

/// The user's accent on a theme: the tab colour and its ink. It is kept apart from the
/// background so a selected row, a focus ring or a link still shows. Light Tablo does what
/// «Бумага» does with its lime: an accent too pale for the paper becomes the ink of a pill in
/// the text colour.
fn accent_pair(c: Hsla, t: &Tokens, dark: bool, look: Look) -> (Hsla, Hsla) {
    let bg = hsla(t.bg);
    if dark {
        let k = readable(c, bg, 3.0, gpui_kit::white());
        return (k, ink_for(k));
    }
    if look == Look::Tablo && contrast(c, bg) < 3.0 {
        let pill = hsla(t.text);
        let ink = readable(c, pill, 7.0, gpui_kit::white());
        return (pill, ink);
    }
    let k = readable(c, bg, 3.0, gpui_kit::black());
    (k, ink_for(k))
}

/// Dark text on the amber of the dark theme.
pub(super) const DARK_INK: Hsla = Hsla {
    h: 0.,
    s: 0.,
    l: 0.07,
    a: 1.,
};
