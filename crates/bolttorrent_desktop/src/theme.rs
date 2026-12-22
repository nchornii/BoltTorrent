//! The look of ui/src/app/app.css: its dark (`:root`) and light (`:root.light`) tokens, the tab
//! colour (`--k`: green for Air, blue for Intake), fonts and the icon helpers (line and
//! solid, `crate::icons`; Segoe Fluent only for the window caption buttons).
//!
//! The tokens go two ways: into gpui-component's `Theme` (so its buttons, inputs, menus,
//! dialogs and scrollbars match), and into `Palette`, a GPUI global the views read for their
//! own drawing: `theme::colors(cx)`.

use std::{
    borrow::Cow,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{
    App, BoxShadow, FontFeatures, Global, Hsla, Pixels, Rgba, SharedString, point, px, rgba,
};

#[cfg(test)]
use crate::appearance::Corners;
use crate::{
    api::Kind,
    appearance::{Appearance, FontSlot},
    prefs::Look,
};

// ---- tokens, as in app.css (0xRRGGBBAA) ---------------------------------------------------

/// One theme's tokens, named after the CSS variables.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub bg: u32,
    pub bg_2: u32,
    pub raise: u32,
    pub raise_2: u32,
    pub raise_3: u32,
    pub line: u32,
    pub line_2: u32,
    pub text: u32,
    pub text_2: u32,
    /// The third grey: captions, second lines, hints. Kept at 4.5:1 or more on every ground
    /// (`text_reads_on_every_ground`), as text must be.
    pub text_3: u32,
    /// Dimmer than `text_3`, for what is off or zero (an idle "0", a disabled control), which
    /// WCAG does not hold to the text contrast. Never for words a person has to read.
    pub faint: u32,
    pub green: u32,
    pub green_ink: u32,
    pub blue: u32,
    pub blue_ink: u32,
    pub red: u32,
    pub amber: u32,
    pub gray: u32,
    pub surface: u32,
    pub menu: u32,
    pub piece_miss: u32,
    /// The dim layer under dialogs (`.smoke`).
    pub smoke: u32,
    /// `--shadow`: colour, y offset, blur.
    pub shadow: (u32, f32, f32),
    /// `--shadow-sm`.
    pub shadow_sm: (u32, f32, f32),
    /// Classic's own: `--card` (inputs, outlined buttons), `--card2` (the framed highlight of
    /// the sidebar and the pane tabs), `--sel` (a selected row), `--hov` (a row under the mouse).
    pub card: u32,
    pub card2: u32,
    pub sel: u32,
    pub hov: u32,
}

/// «Табло», dark: near-black panels, white
/// dots and one lime accent for both tabs. `green` is the lime, `blue` a cool white: the tabs
/// differ by the switch in the title bar, not by colour.
pub const DARK: Tokens = Tokens {
    bg: 0x0a0a0bff,
    bg_2: 0x131315ff,
    raise: 0xffffff08,
    raise_2: 0xffffff10,
    raise_3: 0xffffff1c,
    line: 0xffffff12,
    line_2: 0xffffff1f,
    text: 0xf2f2f3ff,
    text_2: 0x9a9aa1ff,
    text_3: 0x828289ff,
    faint: 0x6c6c74ff,
    green: 0xe4f21aff,
    green_ink: 0x151600ff,
    blue: 0xdcdde2ff,
    blue_ink: 0x0a0a0bff,
    red: 0xff6159ff,
    amber: 0xffb224ff,
    gray: 0x8b8b93ff,
    surface: 0x131315ff,
    menu: 0x18181bff,
    piece_miss: 0x26262bff,
    smoke: 0x0000008c,
    shadow: (0x000000a6, 30.0, 80.0),
    shadow_sm: (0x00000073, 8.0, 20.0),
    card: 0x18181bff,
    card2: 0x1f1f23ff,
    sel: 0x22241aff,
    hov: 0x141416ff,
};

/// «Бумага»: the light Tablo. Black dots, a black pill with lime text.
pub const LIGHT: Tokens = Tokens {
    bg: 0xeeede8ff,
    bg_2: 0xf7f6f2ff,
    raise: 0xfbfaf7ff,
    raise_2: 0x1a170f0d,
    raise_3: 0x1a170f17,
    line: 0x1a170f17,
    line_2: 0x1a170f2b,
    text: 0x141414ff,
    text_2: 0x5a5955ff,
    text_3: 0x6c6a64ff,
    faint: 0x86847cff,
    green: 0x141414ff,
    green_ink: 0xe8f53aff,
    blue: 0x3a3a3dff,
    blue_ink: 0xffffffff,
    red: 0xc3362cff,
    amber: 0x9a5300ff,
    gray: 0x75736cff,
    surface: 0xf7f6f2ff,
    menu: 0xffffffff,
    piece_miss: 0xdcdad2ff,
    smoke: 0x1a170f38,
    shadow: (0x1a170f2e, 24.0, 64.0),
    shadow_sm: (0x1a170f1a, 6.0, 16.0),
    card: 0xf4f3eeff,
    card2: 0xfbfaf7ff,
    sel: 0xe6e8d2ff,
    hov: 0xf2f1ecff,
};

/// «Классика», dark: neutral
/// near-black, blue for downloading (Intake), green for seeding (Air).
pub const CLASSIC_DARK: Tokens = Tokens {
    bg: 0x111113ff,
    bg_2: 0x161618ff,
    raise: 0xffffff07,
    raise_2: 0xffffff0e,
    raise_3: 0xffffff1a,
    line: 0xffffff10,
    line_2: 0xffffff1c,
    text: 0xf2f2f3ff,
    text_2: 0xa1a1aaff,
    text_3: 0x85858cff,
    faint: 0x6b6b74ff,
    green: 0x3ecf8eff,
    green_ink: 0x04140cff,
    // The blue of light Classic (round 13): white words on it read 5.2:1 (#4d8dff gave 3.2:1).
    blue: 0x2563ebff,
    blue_ink: 0xffffffff,
    red: 0xf87171ff,
    amber: 0xfbbf24ff,
    gray: 0x8b8b94ff,
    surface: 0x1b1b1eff,
    menu: 0x1c1c1fff,
    piece_miss: 0x26262bff,
    smoke: 0x0000008c,
    shadow: (0x000000a6, 30.0, 80.0),
    shadow_sm: (0x00000073, 8.0, 20.0),
    card: 0x1b1b1eff,
    card2: 0x222226ff,
    sel: 0x1f2633ff,
    hov: 0x1a1a1dff,
};

/// «Классика», light: white, light grey side panels.
pub const CLASSIC_LIGHT: Tokens = Tokens {
    bg: 0xffffffff,
    bg_2: 0xf6f6f7ff,
    raise: 0xf7f7f8ff,
    raise_2: 0x18181b0d,
    raise_3: 0x18181b17,
    line: 0x18181b14,
    line_2: 0x18181b24,
    text: 0x18181bff,
    text_2: 0x52525bff,
    text_3: 0x6e6e75ff,
    faint: 0x8e8e97ff,
    green: 0x117f3aff,
    green_ink: 0xffffffff,
    blue: 0x2563ebff,
    blue_ink: 0xffffffff,
    red: 0xd62323ff,
    amber: 0xa65b05ff,
    gray: 0xa1a1aaff,
    surface: 0xffffffff,
    menu: 0xffffffff,
    piece_miss: 0xe7e7eaff,
    smoke: 0x18181b38,
    shadow: (0x18181b24, 24.0, 64.0),
    shadow_sm: (0x18181b14, 6.0, 16.0),
    card: 0xf4f4f5ff,
    card2: 0xffffffff,
    sel: 0xe8f0ffff,
    hov: 0xf6f6f7ff,
};

// ---- presets ---------------------------------------------------------------------------------

/// «Графит»: a softer charcoal Tablo with a mint accent.
const GRAPHITE: Tokens = Tokens {
    bg: 0x1b1c1fff,
    bg_2: 0x222327ff,
    raise: 0xffffff09,
    raise_2: 0xffffff12,
    raise_3: 0xffffff1f,
    line: 0xffffff14,
    line_2: 0xffffff24,
    text: 0xececeeff,
    text_2: 0xa6a7aeff,
    text_3: 0x909198ff,
    faint: 0x7a7b83ff,
    green: 0x6ee7b7ff,
    green_ink: 0x05201aff,
    blue: 0xd9dbe2ff,
    blue_ink: 0x1b1c1fff,
    red: 0xff7a70ff,
    amber: 0xffbd59ff,
    gray: 0x8e9098ff,
    surface: 0x222327ff,
    menu: 0x28292eff,
    piece_miss: 0x313238ff,
    smoke: 0x0000008c,
    shadow: (0x000000a6, 30.0, 80.0),
    shadow_sm: (0x00000073, 8.0, 20.0),
    card: 0x26272bff,
    card2: 0x2c2d32ff,
    sel: 0x24342fff,
    hov: 0x212226ff,
};

/// «Полночь»: a deep blue-black Tablo with an ice-blue accent.
const MIDNIGHT: Tokens = Tokens {
    bg: 0x090d17ff,
    bg_2: 0x0f1522ff,
    raise: 0xc8d7ff0a,
    raise_2: 0xc8d7ff12,
    raise_3: 0xc8d7ff1f,
    line: 0xc8d7ff14,
    line_2: 0xc8d7ff24,
    text: 0xe8edf7ff,
    text_2: 0x97a2baff,
    text_3: 0x7b859bff,
    faint: 0x69748cff,
    green: 0x7dd3fcff,
    green_ink: 0x041420ff,
    blue: 0xd6def0ff,
    blue_ink: 0x090d17ff,
    red: 0xff6b7aff,
    amber: 0xfbbf5aff,
    gray: 0x8390a8ff,
    surface: 0x0f1522ff,
    menu: 0x141b2bff,
    piece_miss: 0x1c2436ff,
    smoke: 0x02040a99,
    shadow: (0x000000b3, 30.0, 80.0),
    shadow_sm: (0x00000080, 8.0, 20.0),
    card: 0x131a29ff,
    card2: 0x182033ff,
    sel: 0x13283aff,
    hov: 0x0f1522ff,
};

/// Tablo «Высокий контраст»: black, white text, firm hairlines and a yellow accent.
const TABLO_CONTRAST: Tokens = Tokens {
    bg: 0x000000ff,
    bg_2: 0x0a0a0aff,
    raise: 0xffffff0f,
    raise_2: 0xffffff1c,
    raise_3: 0xffffff33,
    line: 0xffffff4d,
    line_2: 0xffffff80,
    text: 0xffffffff,
    text_2: 0xd9d9deff,
    text_3: 0xb0b0b8ff,
    faint: 0x8c8c94ff,
    green: 0xfff200ff,
    green_ink: 0x000000ff,
    blue: 0xffffffff,
    blue_ink: 0x000000ff,
    red: 0xff6b6bff,
    amber: 0xffb020ff,
    gray: 0xb8b8c0ff,
    surface: 0x0a0a0aff,
    menu: 0x121212ff,
    piece_miss: 0x3a3a3fff,
    smoke: 0x000000b3,
    shadow: (0x000000cc, 30.0, 80.0),
    shadow_sm: (0x00000099, 8.0, 20.0),
    card: 0x0d0d0dff,
    card2: 0x1a1a1aff,
    sel: 0x2e2c00ff,
    hov: 0x141414ff,
};

/// «Песок»: a warm sand Tablo with a sea-teal accent.
const SAND: Tokens = Tokens {
    bg: 0xece3d4ff,
    bg_2: 0xf5efe5ff,
    raise: 0xfaf6efff,
    raise_2: 0x3a28140f,
    raise_3: 0x3a28141a,
    line: 0x3a281419,
    line_2: 0x3a28142e,
    text: 0x2a2118ff,
    text_2: 0x5f5244ff,
    text_3: 0x6f6256ff,
    faint: 0x85776aff,
    green: 0x0e7065ff,
    green_ink: 0xf2fffcff,
    blue: 0x4a3f33ff,
    blue_ink: 0xfffaf3ff,
    red: 0xb42318ff,
    amber: 0x8f5300ff,
    gray: 0x857865ff,
    surface: 0xf5efe5ff,
    menu: 0xfffbf5ff,
    piece_miss: 0xddd2bfff,
    smoke: 0x2a211838,
    shadow: (0x3a281430, 24.0, 64.0),
    shadow_sm: (0x3a28141a, 6.0, 16.0),
    card: 0xf0e8dbff,
    card2: 0xfaf6efff,
    sel: 0xd8e2d8ff,
    hov: 0xf2ebdfff,
};

/// «Мел»: a cool chalk-white Tablo with an indigo accent.
const CHALK: Tokens = Tokens {
    bg: 0xeef0f3ff,
    bg_2: 0xf7f8faff,
    raise: 0xfdfdfeff,
    raise_2: 0x1a22330d,
    raise_3: 0x1a223317,
    line: 0x1a223317,
    line_2: 0x1a22332b,
    text: 0x161a22ff,
    text_2: 0x535b6aff,
    text_3: 0x656c7aff,
    faint: 0x7b8392ff,
    green: 0x3f47d4ff,
    green_ink: 0xffffffff,
    blue: 0x343a46ff,
    blue_ink: 0xffffffff,
    red: 0xc8302bff,
    amber: 0x945500ff,
    gray: 0x737b88ff,
    surface: 0xf7f8faff,
    menu: 0xffffffff,
    piece_miss: 0xd9dde4ff,
    smoke: 0x161a2238,
    shadow: (0x1a22332e, 24.0, 64.0),
    shadow_sm: (0x1a22331a, 6.0, 16.0),
    card: 0xf1f3f6ff,
    card2: 0xffffffff,
    sel: 0xe3e5f7ff,
    hov: 0xf3f4f7ff,
};

/// «Фьорд»: a cool slate Classic, northern blues, a soft green for seeding.
const FJORD: Tokens = Tokens {
    bg: 0x2e3440ff,
    bg_2: 0x2a303bff,
    raise: 0xeceff40a,
    raise_2: 0xeceff414,
    raise_3: 0xeceff421,
    line: 0xeceff414,
    line_2: 0xeceff424,
    text: 0xeceff4ff,
    text_2: 0xc0c8d6ff,
    text_3: 0xa7b0bfff,
    faint: 0x929cafff,
    green: 0xa3be8cff,
    green_ink: 0x1b2613ff,
    blue: 0x88c0d0ff,
    blue_ink: 0x12232aff,
    red: 0xe79ba1ff,
    amber: 0xebcb8bff,
    gray: 0x939db0ff,
    surface: 0x353c4aff,
    menu: 0x3b4252ff,
    piece_miss: 0x434c5eff,
    smoke: 0x0b0e1499,
    shadow: (0x0000008c, 30.0, 80.0),
    shadow_sm: (0x00000059, 8.0, 20.0),
    card: 0x353c4aff,
    card2: 0x3b4252ff,
    sel: 0x3b4b5fff,
    hov: 0x323845ff,
};

/// «Иней»: the light twin of «Фьорд», frosty greys and steel blue.
const FROST: Tokens = Tokens {
    bg: 0xf3f5f8ff,
    bg_2: 0xe9edf2ff,
    raise: 0xeef1f5ff,
    raise_2: 0x2e34400d,
    raise_3: 0x2e344017,
    line: 0x2e344017,
    line_2: 0x2e344026,
    text: 0x2e3440ff,
    text_2: 0x4c566aff,
    text_3: 0x616a7cff,
    faint: 0x737d90ff,
    green: 0x4a7437ff,
    green_ink: 0xffffffff,
    blue: 0x3b6ea5ff,
    blue_ink: 0xffffffff,
    red: 0xb0434dff,
    amber: 0x8c6100ff,
    gray: 0x8f98a8ff,
    surface: 0xf8f9fbff,
    menu: 0xffffffff,
    piece_miss: 0xdde2e9ff,
    smoke: 0x2e344038,
    shadow: (0x2e344024, 24.0, 64.0),
    shadow_sm: (0x2e344014, 6.0, 16.0),
    card: 0xe9edf2ff,
    card2: 0xffffffff,
    sel: 0xdce6f2ff,
    hov: 0xedf0f4ff,
};

/// «Пергамент»: a warm cream Classic with muted, ink-like colours.
const PARCHMENT: Tokens = Tokens {
    bg: 0xfdf6e3ff,
    bg_2: 0xf5eedbff,
    raise: 0xf7f0ddff,
    raise_2: 0x586e7512,
    raise_3: 0x586e751c,
    line: 0x586e751a,
    line_2: 0x586e752e,
    text: 0x2f3d43ff,
    text_2: 0x4a5c63ff,
    text_3: 0x5e6c70ff,
    faint: 0x7d8c8eff,
    green: 0x597200ff,
    green_ink: 0xffffffff,
    blue: 0x1f6fb0ff,
    blue_ink: 0xffffffff,
    red: 0xc0302cff,
    amber: 0x896300ff,
    gray: 0x93a1a1ff,
    surface: 0xfffaedff,
    menu: 0xfffcf3ff,
    piece_miss: 0xe8e0c8ff,
    smoke: 0x2f3d4338,
    shadow: (0x5b4a2a24, 24.0, 64.0),
    shadow_sm: (0x5b4a2a14, 6.0, 16.0),
    card: 0xf3ecd8ff,
    card2: 0xfffaedff,
    sel: 0xe9e1c8ff,
    hov: 0xf7f0dcff,
};

/// «OLED-чёрная»: Classic on true black, for screens that switch black pixels off.
const OLED: Tokens = Tokens {
    bg: 0x000000ff,
    bg_2: 0x050506ff,
    raise: 0xffffff08,
    raise_2: 0xffffff10,
    raise_3: 0xffffff1c,
    line: 0xffffff14,
    line_2: 0xffffff22,
    text: 0xf2f2f3ff,
    text_2: 0xa1a1aaff,
    text_3: 0x7e7e87ff,
    faint: 0x6e6e78ff,
    green: 0x3ecf8eff,
    green_ink: 0x04140cff,
    // As dark Classic: white words on the blue read 5.2:1.
    blue: 0x2563ebff,
    blue_ink: 0xffffffff,
    red: 0xf87171ff,
    amber: 0xfbbf24ff,
    gray: 0x8b8b94ff,
    surface: 0x0c0c0dff,
    menu: 0x121214ff,
    piece_miss: 0x1f1f23ff,
    smoke: 0x000000a6,
    shadow: (0x000000b3, 30.0, 80.0),
    shadow_sm: (0x00000080, 8.0, 20.0),
    card: 0x0e0e10ff,
    card2: 0x161618ff,
    sel: 0x0f1a2eff,
    hov: 0x0a0a0bff,
};

/// Classic «Высокий контраст»: black, white text, firm hairlines, bright green and cyan.
const CLASSIC_CONTRAST: Tokens = Tokens {
    bg: 0x000000ff,
    bg_2: 0x000000ff,
    raise: 0xffffff0f,
    raise_2: 0xffffff1c,
    raise_3: 0xffffff33,
    line: 0xffffff4d,
    line_2: 0xffffff80,
    text: 0xffffffff,
    text_2: 0xe0e0e0ff,
    text_3: 0xb3b3b3ff,
    faint: 0x8f8f8fff,
    green: 0x3ff58aff,
    green_ink: 0x000000ff,
    blue: 0x4fc3ffff,
    blue_ink: 0x000000ff,
    red: 0xff6b6bff,
    amber: 0xffd21fff,
    gray: 0xbdbdbdff,
    surface: 0x0a0a0aff,
    menu: 0x111111ff,
    piece_miss: 0x3a3a3aff,
    smoke: 0x000000b3,
    shadow: (0x000000cc, 30.0, 80.0),
    shadow_sm: (0x00000099, 8.0, 20.0),
    card: 0x0d0d0dff,
    card2: 0x1a1a1aff,
    sel: 0x003550ff,
    hov: 0x141414ff,
};

/// A finished theme of one look, dark or light: what Settings → «Оформление» offers.
pub struct Preset {
    /// Saved in window.json and taken by `--preset`.
    pub key: &'static str,
    pub look: Look,
    pub dark: bool,
    /// English and Russian.
    pub name: (&'static str, &'static str),
    pub tokens: Tokens,
}

impl Preset {
    pub fn name(&self) -> &'static str {
        crate::i18n::L(self.name.0, self.name.1)
    }
}

/// Every preset, the defaults first in each look and mode.
pub const PRESETS: [Preset; 14] = [
    Preset {
        key: "night",
        look: Look::Tablo,
        dark: true,
        name: ("Night", "Ночь"),
        tokens: DARK,
    },
    Preset {
        key: "graphite",
        look: Look::Tablo,
        dark: true,
        name: ("Graphite", "Графит"),
        tokens: GRAPHITE,
    },
    Preset {
        key: "midnight",
        look: Look::Tablo,
        dark: true,
        name: ("Midnight", "Полночь"),
        tokens: MIDNIGHT,
    },
    Preset {
        key: "contrast",
        look: Look::Tablo,
        dark: true,
        name: ("High contrast", "Высокий контраст"),
        tokens: TABLO_CONTRAST,
    },
    Preset {
        key: "paper",
        look: Look::Tablo,
        dark: false,
        name: ("Paper", "Бумага"),
        tokens: LIGHT,
    },
    Preset {
        key: "sand",
        look: Look::Tablo,
        dark: false,
        name: ("Sand", "Песок"),
        tokens: SAND,
    },
    Preset {
        key: "chalk",
        look: Look::Tablo,
        dark: false,
        name: ("Chalk", "Мел"),
        tokens: CHALK,
    },
    Preset {
        key: "classic-dark",
        look: Look::Classic,
        dark: true,
        name: ("Dark", "Тёмная"),
        tokens: CLASSIC_DARK,
    },
    Preset {
        key: "fjord",
        look: Look::Classic,
        dark: true,
        name: ("Fjord", "Фьорд"),
        tokens: FJORD,
    },
    Preset {
        key: "oled",
        look: Look::Classic,
        dark: true,
        name: ("OLED black", "OLED-чёрная"),
        tokens: OLED,
    },
    Preset {
        key: "classic-contrast",
        look: Look::Classic,
        dark: true,
        name: ("High contrast", "Высокий контраст"),
        tokens: CLASSIC_CONTRAST,
    },
    Preset {
        key: "classic-light",
        look: Look::Classic,
        dark: false,
        name: ("Light", "Светлая"),
        tokens: CLASSIC_LIGHT,
    },
    Preset {
        key: "frost",
        look: Look::Classic,
        dark: false,
        name: ("Frost", "Иней"),
        tokens: FROST,
    },
    Preset {
        key: "parchment",
        look: Look::Classic,
        dark: false,
        name: ("Parchment", "Пергамент"),
        tokens: PARCHMENT,
    },
];

pub fn preset(key: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.key == key)
}

/// The presets of a look, dark or light, in the order the page shows them.
pub fn presets(look: Look, dark: bool) -> impl Iterator<Item = &'static Preset> {
    PRESETS
        .iter()
        .filter(move |p| p.look == look && p.dark == dark)
}

/// The preset the appearance picks for a look and mode; its default when the key is unknown or
/// belongs elsewhere.
pub fn chosen(a: &Appearance, look: Look, dark: bool) -> &'static Preset {
    preset(a.preset_key(look, dark))
        .filter(|p| p.look == look && p.dark == dark)
        .or_else(|| presets(look, dark).next())
        .unwrap_or(&PRESETS[0])
}

/// The curated accents of the page: English and Russian names, 0xRRGGBB.
pub const SWATCHES: [(&str, &str, u32); 10] = [
    ("Lime", "Лайм", 0xe4f21a),
    ("Mint", "Мята", 0x34d399),
    ("Teal", "Бирюза", 0x14b8a6),
    ("Sky", "Небо", 0x38bdf8),
    ("Blue", "Синий", 0x3b82f6),
    ("Violet", "Фиалка", 0x8b5cf6),
    ("Pink", "Розовый", 0xec4899),
    ("Orange", "Апельсин", 0xf97316),
    ("Gold", "Золото", 0xeab308),
    ("Silver", "Серебро", 0xc0c4cc),
];

/// Layout measures of the Tablo window, in px.
pub mod size {
    use super::fit;

    /// Tablo's title bar.
    pub fn title_bar() -> f32 {
        fit().title
    }
    /// The row of tiles that replaced the hero.
    pub fn hero() -> f32 {
        fit().hero
    }
    pub fn status_bar() -> f32 {
        fit().status
    }
    pub const DRAWER: f32 = 520.;
    /// Window buttons of the title bar.
    pub const CAPTION_BUTTON: f32 = 46.;
    /// The smallest window at the user's text size (`Appearance::text_scale`). The design's has
    /// room for the biggest text; a Mac's is cut close and grows with it, as a Mac's rows do.
    pub fn window_min(text_scale: f32) -> (f32, f32) {
        let (w, h) = fit().window_min;
        let by = if super::on_mac() { text_scale.max(1.) } else { 1. };
        ((w * by).round(), (h * by).round())
    }
    pub fn window_default() -> (f32, f32) {
        fit().window
    }
}

/// The sizes of the window that a Mac has its own of (round 24): its frame, its rows, its
/// controls and its text, measured against Apple's guidelines and the Mac's own programs. Windows
/// keeps the design's sizes (`Fit::DESIGN`); every view asks `fit()` instead of a number of its
/// own wherever the two differ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Tablo's title bar.
    pub title: f32,
    /// Tablo's row of tiles.
    pub hero: f32,
    /// Both status bars.
    pub status: f32,
    /// A row of Tablo's list («Строки»), before the density.
    pub tablo_row: f32,
    /// Classic's toolbar; on a Mac also its title bar.
    pub tool: f32,
    /// Classic's own title bar: none on a Mac, whose menu bar is the system's.
    pub classic_title: f32,
    /// The header and the rows of Classic's table, before the density.
    pub head: f32,
    pub row: f32,
    /// A row of Classic's sidebar and its step.
    pub side_item: f32,
    pub side_pitch: f32,
    /// Factor on the height of buttons, fields, chips and tabs (`ctl`).
    pub control: f32,
    /// Factor on the padding of panels, tiles and lists (`pad`).
    pub space: f32,
    /// Factor on every text size, under the user's own text size.
    pub text: f32,
    /// The system's font (SF Pro) where the user chose none, instead of Inter.
    pub system_font: bool,
    /// The line height of text that sets none, as a share of its size: GPUI's own (1.618) where
    /// None; a Mac sets its text tighter (13 pt on 16).
    pub leading: Option<f32>,
    pub window: (f32, f32),
    pub window_min: (f32, f32),
}

impl Fit {
    /// The design's sizes: Windows, and the Mac before round 24.
    pub const DESIGN: Fit = Fit {
        title: 44.,
        hero: 158.,
        status: 28.,
        tablo_row: 52.,
        tool: 48.,
        classic_title: 40.,
        head: 32.,
        row: 34.,
        side_item: 29.,
        side_pitch: 30.,
        control: 1.,
        space: 1.,
        text: 1.,
        system_font: false,
        leading: None,
        window: (1200., 820.),
        window_min: (960., 640.),
    };

    /// A Mac's own (round 24, «Родной»; docs/internal/round24/mac-fit.html): the system's font
    /// at 13 pt on a tighter line, Apple's heights (table rows 24, sidebar rows 28, one bar of
    /// 52 on top as in Finder, status bar 24), controls and padding a size smaller, and a
    /// smaller window. Rejected: «Плотный» (Inter 11.5, rows 22: below Apple's 13 pt; the
    /// «Компактная» density gives it on top of this) and «Свой, легче» (Inter, rows 28: the
    /// least gain, still not a Mac's).
    pub const MAC: Fit = Fit {
        title: 38.,
        hero: 132.,
        status: 24.,
        tablo_row: 44.,
        tool: 52.,
        classic_title: 0.,
        head: 24.,
        row: 24.,
        side_item: 27.,
        side_pitch: 28.,
        control: 0.86,
        space: 0.8,
        text: 1.04,
        system_font: true,
        leading: Some(1.3),
        window: (1120., 720.),
        window_min: (780., 500.),
    };
}

// Tests lay out a Mac's sizes and words on any system (`input_tests/fit.rs`).
#[cfg(test)]
thread_local! {
    pub static AS_MAC: std::cell::Cell<bool> =
        const { std::cell::Cell::new(cfg!(target_os = "macos")) };
}

/// Whether the window has a Mac's sizes, frame and words.
pub fn on_mac() -> bool {
    #[cfg(test)]
    return AS_MAC.get();
    #[cfg(not(test))]
    cfg!(target_os = "macos")
}

/// The sizes of this system.
pub fn fit() -> Fit {
    if on_mac() { Fit::MAC } else { Fit::DESIGN }
}

/// A row's height `h` at the user's text size: a Mac's rows are set close around their text, so
/// they grow with it; the design's rows have room enough for any size and stay as they are.
pub fn grow(h: f32) -> f32 {
    let scale = live().scale;
    if fit() == Fit::DESIGN || scale <= 1. {
        return h;
    }
    (h * (1. + (scale - 1.) * 0.8)).round()
}

/// The height of a button, field, chip or tab of the design (`h` px) on this system.
pub fn ctl(h: f32) -> Pixels {
    px((h * fit().control).round())
}

/// A padding or gap of a panel of the design on this system.
pub fn pad(v: f32) -> Pixels {
    px((v * fit().space).round())
}

/// With the Mica backdrop the window's background lets this much of the token through: the same
/// colour, with a touch of the wallpaper's tint (none when Mica is not there).
pub const MICA_BG_ALPHA: f32 = 0.94;

// ---- colours for drawing ------------------------------------------------------------------

fn hsla(v: u32) -> Hsla {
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
    shadow: (u32, f32, f32),
    shadow_sm: (u32, f32, f32),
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

fn shadow_of((color, y, blur): (u32, f32, f32)) -> BoxShadow {
    BoxShadow {
        color: hsla(color),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

thread_local! {
    /// The palette's third grey, for `key_wash` (`KeyStop`'s builders have no palette at hand);
    /// set with the palette.
    static KEY_INK: std::cell::Cell<Hsla> =
        const { std::cell::Cell::new(gpui_kit::hsla(0., 0., 0.6, 1.)) };
    /// Somebody walks the window with Tab: its last press has not been followed by one of the
    /// pointer's buttons.
    static WALKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Watches for Tab (before the key does its work, so that the stop it reaches is drawn at once).
pub fn watch_tab(cx: &mut gpui_kit::App) {
    cx.intercept_keystrokes(|e, _, _| {
        let m = &e.keystroke.modifiers;
        if e.keystroke.key == "tab" && !m.alt && !m.control && !m.platform {
            WALKING.with(|w| w.set(true));
        }
    })
    .detach();
}

/// Whether the keyboard's place is shown: only to somebody who walks the window with Tab. A
/// control pressed with the pointer, or a shortcut pressed after that, shows nothing: no box
/// stands around what is picked (the owner's word, round 25).
pub fn walking() -> bool {
    WALKING.with(std::cell::Cell::get)
}

/// The keyboard's place for who walks with Tab: a wash of grey over the control's own face, no
/// ring. The middle grey shows on every ground and on the accent alike.
pub fn key_wash(s: gpui_kit::StyleRefinement) -> gpui_kit::StyleRefinement {
    use gpui_kit::Styled as _;
    if !walking() {
        return s;
    }
    // An inner shadow whose hole lies far away covers all of the face, its corners too.
    s.shadow(vec![BoxShadow {
        color: KEY_INK.with(std::cell::Cell::get).opacity(0.38),
        offset: point(px(20_000.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(0.),
        inset: true,
    }])
}

/// The ground of a picked card, as of a picked row: a stronger grey. The check on it has the
/// accent (round 25: no frames round what is chosen, and no coloured fields).
pub fn picked_bg(p: &Palette) -> Hsla {
    p.raise_3
}

/// The edge of a text box or a list of choices: a shade stronger while it is open or typed
/// into. The cursor tells the rest.
pub fn field_edge(on: bool, p: &Palette) -> Hsla {
    if on { p.text_3 } else { p.line_2 }
}

thread_local! {
    /// Where the control Tab has just reached stands, told by `KeyStop::key_spot` as its key
    /// comes up, for the scroll area around it (`key_scroll`).
    static KEY_SPOT: std::cell::Cell<Option<gpui_kit::Bounds<Pixels>>> =
        const { std::cell::Cell::new(None) };
}

/// Where Tab has just arrived, once (tests ask which control that is).
#[cfg(test)]
pub fn key_spot_take() -> Option<gpui_kit::Bounds<Pixels>> {
    LAST_SPOT.with(std::cell::Cell::take)
}

#[cfg(test)]
thread_local! {
    static LAST_SPOT: std::cell::Cell<Option<gpui_kit::Bounds<Pixels>>> =
        const { std::cell::Cell::new(None) };
}

/// Round 13, idea 10, «the whole window by keyboard».
pub trait KeyStop:
    gpui_kit::InteractiveElement + gpui_kit::ParentElement + Sized + 'static
{
    /// What takes a click is a Tab stop: Enter and Space press it (GPUI turns them into a
    /// click), and who walks with Tab sees where they are by a wash over its face (`key_wash`).
    fn key_stop(self) -> Self {
        self.tab_index(0).focus_visible(key_wash).key_spot()
    }

    /// Says where it stands when Tab brings the focus to it or into it, so the scroll area
    /// around it can bring it into sight. The innermost one speaks.
    fn key_spot(self) -> Self {
        use gpui_kit::Styled as _;
        let at = std::rc::Rc::new(std::cell::Cell::new(None));
        let seen = at.clone();
        self.child(
            gpui_kit::canvas(move |b, _, _| seen.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
        .on_key_up(move |e, _, _| {
            if e.keystroke.key == "tab" && KEY_SPOT.with(|k| k.get().is_none()) {
                KEY_SPOT.with(|k| k.set(at.get()));
                #[cfg(test)]
                LAST_SPOT.with(|k| k.set(at.get()));
            }
        })
    }

    /// A scroll area (`handle` is its own): what Tab reaches in it comes into sight.
    fn key_scroll(self, handle: &gpui_kit::ScrollHandle) -> Self {
        let handle = handle.clone();
        self.on_key_up(move |e, window, _| {
            if e.keystroke.key != "tab" {
                return;
            }
            let Some(at) = KEY_SPOT.with(std::cell::Cell::get) else {
                return;
            };
            let view = handle.bounds();
            let y = scroll_to_show(
                (view.top().as_f32(), view.bottom().as_f32()),
                (at.top().as_f32(), at.bottom().as_f32()),
                handle.offset().y.as_f32(),
                handle.max_offset().y.as_f32(),
            );
            if let Some(y) = y {
                handle.set_offset(point(handle.offset().x, px(y)));
                window.refresh();
            }
        })
    }

    /// The window's root: the next Tab starts afresh, and a press of the pointer ends the walk.
    fn key_root(self) -> Self {
        self.on_key_up(|_, _, _| KEY_SPOT.with(|k| k.set(None)))
            .capture_any_mouse_down(|_, window, _| {
                if WALKING.with(|w| w.replace(false)) {
                    window.refresh();
                }
            })
    }
}

/// Tab stands on a whole list (or a chart) that has no row to show it on: a light wash over it.
pub fn list_wash(on: bool) -> Option<gpui_kit::Div> {
    use gpui_kit::Styled as _;
    (on && walking()).then(|| {
        gpui_kit::div()
            .absolute()
            .inset_0()
            .bg(KEY_INK.with(std::cell::Cell::get).opacity(0.1))
    })
}

/// Tab stands on a strip of text tabs: a wash behind the open one, a little outside its words.
pub fn tab_wash(on: bool) -> Option<gpui_kit::Div> {
    use gpui_kit::Styled as _;
    (on && walking()).then(|| {
        gpui_kit::div()
            .absolute()
            .left(px(-4.))
            .right(px(-4.))
            .top(px(-4.))
            .bottom(px(2.))
            .rounded(r(5.))
            .bg(KEY_INK.with(std::cell::Cell::get).opacity(0.38))
    })
}

impl KeyStop for gpui_kit::Stateful<gpui_kit::Div> {}
impl KeyStop for gpui_kit::Div {}

/// The offset that shows `at` in `view` (top and bottom, in the window) with a little air, from
/// the offset `now` (0 at the top, down to `-max`); None when it is in sight already.
pub(crate) fn scroll_to_show(view: (f32, f32), at: (f32, f32), now: f32, max: f32) -> Option<f32> {
    const AIR: f32 = 12.;
    if view.1 <= view.0 {
        return None;
    }
    let by = if at.0 < view.0 + AIR {
        view.0 + AIR - at.0
    } else if at.1 > view.1 - AIR {
        // Of one taller than the view, its top.
        (view.1 - AIR - at.1).max(view.0 + AIR - at.0)
    } else {
        return None;
    };
    let y = (now + by).clamp(-max.max(0.), 0.);
    ((y - now).abs() > 0.5).then_some(y)
}

/// The current palette.
pub fn colors(cx: &App) -> Palette {
    *cx.global::<Palette>()
}

// ---- contrast ---------------------------------------------------------------------------------

fn rgb_hsla(rgb: u32) -> Hsla {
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
fn grounds(t: &Tokens) -> [Hsla; 5] {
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

// ---- fonts and icons -------------------------------------------------------------------------

fn fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
        .join("Fonts")
}

/// The first family whose font file Windows has, else the last one.
fn first_installed(choices: &[(&'static str, &str)]) -> &'static str {
    let dir = fonts_dir();
    choices
        .iter()
        .find(|(_, file)| dir.join(file).exists())
        .or(choices.last())
        .map(|(family, _)| *family)
        .unwrap_or("Segoe UI")
}

/// Inter (SIL OFL 1.1, assets/fonts/OFL.txt), cut into static weights from Inter 4.001's
/// variable font: the text cut (opsz 14) and the display cut (opsz 32) for big numbers.
/// Bundled, so the window looks the same on every PC.
pub const FONTS: [&[u8]; 7] = [
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../assets/fonts/InterDisplay-Medium.ttf"),
    include_bytes!("../assets/fonts/InterDisplay-SemiBold.ttf"),
    include_bytes!("../assets/fonts/InterDisplay-Bold.ttf"),
];

/// Registers the bundled fonts; call once before the first window.
pub fn load_fonts(cx: &App) {
    #[allow(unused_mut)]
    let mut fonts: Vec<Cow<'static, [u8]>> = FONTS.iter().map(|f| Cow::Borrowed(*f)).collect();
    #[cfg(target_family = "wasm")]
    fonts.push(Cow::Borrowed(include_bytes!("../assets/fonts/FiraMono-Medium.ttf")));
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("Could not load the bundled fonts: {e:#}");
    }
}

/// The bundled text cut.
pub const INTER: &str = "Inter";
/// The bundled display cut.
pub const INTER_DISPLAY: &str = "Inter Display";

/// What the appearance asks of every view, read by the free functions below so the views need
/// no palette or context for it: the fonts (none: the default) and the factors of text size,
/// row height and corner radius. `apply` sets it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Live {
    text: Option<&'static str>,
    display: Option<&'static str>,
    mono: Option<&'static str>,
    scale: f32,
    density: f32,
    corners: f32,
}

const PLAIN: Live = Live {
    text: None,
    display: None,
    mono: None,
    scale: 1.,
    density: 1.,
    corners: 1.,
};

#[cfg(not(test))]
static LIVE: std::sync::RwLock<Live> = std::sync::RwLock::new(PLAIN);

#[cfg(not(test))]
fn live() -> Live {
    *LIVE.read().unwrap_or_else(|e| e.into_inner())
}

#[cfg(not(test))]
fn go_live(next: Live) {
    *LIVE.write().unwrap_or_else(|e| e.into_inner()) = next;
}

// Each test runs on a thread of its own: one with bigger text leaves the windows of the others
// alone (as `i18n::CURRENT`).
#[cfg(test)]
thread_local! {
    static LIVE: std::cell::Cell<Live> = const { std::cell::Cell::new(PLAIN) };
}

#[cfg(test)]
fn live() -> Live {
    LIVE.get()
}

#[cfg(test)]
fn go_live(next: Live) {
    LIVE.set(next);
}

/// A family name that lives as long as the program; each name is kept once.
fn intern(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = names.iter().find(|n| **n == name) {
        return n;
    }
    let n: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.push(n);
    n
}

/// The font families Windows has, and the bundled ones, sorted. Read once.
pub fn installed_fonts(cx: &App) -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| cx.text_system().all_font_names())
}

/// `want` as Windows spells it, if it is there.
pub fn find_font<'a>(names: &'a [String], want: &str) -> Option<&'a str> {
    let want = want.trim();
    names
        .iter()
        .find(|n| n.eq_ignore_ascii_case(want))
        .map(String::as_str)
}

/// The first of `choices` that is installed.
pub fn first_font<'a>(names: &'a [String], choices: &[&str]) -> Option<&'a str> {
    choices.iter().find_map(|c| find_font(names, c))
}

/// Takes the appearance's fonts and sizes for every view. A saved font that is no longer
/// installed falls back to the default.
fn set_live(cx: &App, a: &Appearance) {
    let names = installed_fonts(cx);
    let pick = |slot| a.font(slot).and_then(|f| find_font(names, f)).map(intern);
    let next = Live {
        text: pick(FontSlot::Text),
        display: pick(FontSlot::Display),
        mono: pick(FontSlot::Mono),
        scale: a.text_scale(),
        density: a.density.factor(),
        corners: a.corners.factor(),
    };
    go_live(next);
}

/// `--font`: Inter, the text cut (the system's font on a Mac), or the user's interface font.
pub fn font_text() -> &'static str {
    live().text.unwrap_or_else(default_text)
}

/// The text font without a choice: the system's on a Mac, Inter elsewhere.
pub fn default_text() -> &'static str {
    if fit().system_font { SYSTEM } else { INTER }
}

/// The font of big figures and headings without a choice.
pub fn default_display() -> &'static str {
    if fit().system_font {
        SYSTEM
    } else {
        INTER_DISPLAY
    }
}

/// The name a family is shown by: the system's font by its own name.
pub fn font_name(family: &str) -> &str {
    if family == SYSTEM { "SF Pro" } else { family }
}

/// The system's interface font (SF Pro on a Mac), by GPUI's name for it.
pub const SYSTEM: &str = ".SystemUIFont";

/// `--font-d`: big numbers and headings, Inter's display cut (Medium, SemiBold, Bold), or the
/// user's font for them.
pub fn font_display() -> &'static str {
    live().display.unwrap_or_else(default_display)
}

/// Tabular figures: live numbers keep their width while they change. Set it on the element that
/// holds numbers (a figure, a table, a status bar), never on the whole window: Inter's tabular set
/// also widens the hyphen, so "Moby-Dick" and "bt.some-site.org" would read "Moby - Dick".
pub fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// Proportional figures again: a name, a host or a sentence inside an element set to `tnum()`.
#[allow(dead_code)] // FIXME(round 7): the area branches use it; drop the allow after they merge.
pub fn plain() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 0)]))
}

/// A small heading in capitals (a settings group, a dialog step, a palette section): the text
/// font in SemiBold. Never mono: mono is for hashes, addresses, paths and the log.
pub fn caps(text: &str, p: &Palette) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};
    gpui_kit::div()
        .text_size(fs(10.5))
        .line_height(fs(14.))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(p.text_3)
        .child(text.to_uppercase())
}

/// The tick box's side and corner radius (`check_box`).
pub const CHECK_BOX: f32 = 16.;
pub const CHECK_RADIUS: f32 = 4.;

/// The tick box of every list, form and dialog: a 16 px square with 4 px corners in both looks
/// (round 13: a round box in Tablo read as a radio button); ticked, it fills with the accent
/// and shows a check, or a dash when only some of what it stands for is ticked.
pub fn check_box(on: bool, mixed: bool, p: &Palette) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _, prelude::FluentBuilder as _};
    let filled = on || mixed;
    gpui_kit::div()
        .flex_shrink_0()
        .size(px(CHECK_BOX))
        .rounded(r(CHECK_RADIUS))
        .border(px(1.5))
        .border_color(if filled { p.k } else { p.text_3 })
        .when(filled, |d| d.bg(p.k))
        .flex()
        .items_center()
        .justify_center()
        .when(filled, |d| {
            d.child(svg_icon(if on { "check" } else { "minus" }, 12., p.k_ink))
        })
}

/// `--mono`: hashes, addresses, the log; or the user's mono font.
pub fn font_mono() -> &'static str {
    live().mono.unwrap_or_else(default_mono)
}

/// The mono font without a choice: Cascadia Mono, else Consolas; Menlo on a Mac.
pub fn default_mono() -> &'static str {
    if cfg!(target_os = "macos") {
        return "Menlo";
    }
    // A browser gives the window no fonts of the system: only the bundled ones are there.
    if cfg!(target_family = "wasm") {
        return "Fira Mono";
    }
    static F: OnceLock<&str> = OnceLock::new();
    F.get_or_init(|| {
        first_installed(&[
            ("Cascadia Mono", "CascadiaMono.ttf"),
            ("Consolas", "consola.ttf"),
        ])
    })
}

/// A text size of the design, in the user's text size. Body text follows it fully; big
/// figures less and less (not at all from 40 px), so tiles and headings keep their room.
pub fn fs(size: f32) -> Pixels {
    let t = fit().text;
    let size = if t == 1. {
        size
    } else {
        (size * t * 2.).round() / 2.
    };
    px(scaled(size, live().scale))
}

fn scaled(size: f32, scale: f32) -> f32 {
    if scale == 1. {
        return size;
    }
    let weight = ((40. - size) / 24.).clamp(0., 1.);
    let s = size * (1. + (scale - 1.) * weight);
    (s * 2.).round() / 2.
}

/// A corner radius of the design, in the user's corners (rounded, soft, square). Radii up to
/// 3 px belong to dots, bars and marks and stay as they are.
pub fn r(radius: f32) -> Pixels {
    px(rounded(radius, live().corners))
}

/// The radius of a part that fills a corner of a box rounded by `r(outer)` inside its `border`
/// px border (a menu, a header, a footer with a background of its own). GPUI clips children only
/// to a rectangle, so such a part must be rounded itself, or its square corner shows over the
/// box's round one.
pub fn r_in(outer: f32, border: f32) -> Pixels {
    (r(outer) - px(border)).max(px(0.))
}

fn rounded(radius: f32, factor: f32) -> f32 {
    if factor == 1. || radius <= 3. {
        return radius;
    }
    (((radius * factor) * 2.).round() / 2.).max(2.)
}

/// The row height factor of the user's density: 0.85 compact, 1 normal, 1.15 comfortable.
pub fn density() -> f32 {
    live().density
}

/// A row height of the design at the user's density, in whole pixels.
pub fn row_h(height: f32) -> f32 {
    (height * density()).round()
}

/// Segoe Fluent Icons (Windows 11); Segoe MDL2 Assets on Windows 10 has the same code points.
pub fn icon_font() -> &'static str {
    if cfg!(target_family = "wasm") {
        return INTER;
    }
    static F: OnceLock<&str> = OnceLock::new();
    F.get_or_init(|| {
        first_installed(&[
            ("Segoe Fluent Icons", "SegoeIcons.ttf"),
            ("Segoe MDL2 Assets", "segmdl2.ttf"),
        ])
    })
}

/// Segoe Fluent Icons code points: the `G` map of ui/src/app/components/ui.tsx.
pub mod glyph {
    pub const ADD: char = '\u{E710}';
    pub const CANCEL: char = '\u{E711}';
    pub const MORE: char = '\u{E712}';
    pub const SETTINGS: char = '\u{E713}';
    pub const VIDEO: char = '\u{E714}';
    pub const PEOPLE: char = '\u{E716}';
    pub const LINK: char = '\u{E71B}';
    pub const SEARCH: char = '\u{E721}';
    pub const REFRESH: char = '\u{E72C}';
    pub const CHECK: char = '\u{E73E}';
    pub const UP: char = '\u{E74A}';
    pub const DOWN: char = '\u{E74B}';
    pub const DELETE: char = '\u{E74D}';
    pub const PLAY: char = '\u{E768}';
    pub const PAUSE: char = '\u{E769}';
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const CHEVRON_UP: char = '\u{E70E}';
    pub const CHEVRON_RIGHT: char = '\u{E76C}';
    pub const GLOBE: char = '\u{E774}';
    pub const WARNING: char = '\u{E7BA}';
    pub const POWER: char = '\u{E7E8}';
    pub const FOLDER: char = '\u{E838}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DOCUMENT: char = '\u{E8A5}';
    pub const COPY: char = '\u{E8C8}';
    pub const CLOSE: char = '\u{E8BB}';
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const RESTORE: char = '\u{E923}';
    pub const CODE: char = '\u{E943}';
    pub const INFO: char = '\u{E946}';
    pub const ERROR: char = '\u{EA39}';
    pub const PHOTO: char = '\u{EB9F}';
    pub const MUSIC: char = '\u{EC4F}';
    pub const ZIP: char = '\u{F012}';
    pub const SPEED_HIGH: char = '\u{EC4A}';
    pub const SPEED_LOW: char = '\u{EC48}';
    pub const LIST: char = '\u{EA37}';
    pub const TABLE: char = '\u{E8A9}';
    pub const FILTER: char = '\u{E71C}';
    pub const SORT: char = '\u{E8CB}';
    pub const SAVE: char = '\u{E74E}';
    pub const LOGS: char = '\u{E9F9}';
    pub const OPEN: char = '\u{E8A7}';
    pub const CREATE: char = '\u{E8F4}';
    /// Segoe Fluent's pencil ("Edit"): renames a file or folder.
    pub const RENAME: char = '\u{E70F}';

    // Our own numbers: places that Segoe Fluent has no sign of its own for. Each names what is done
    // there, so that two commands never share a drawing.
    pub const AIR: char = '\u{F801}';
    pub const INTAKE: char = '\u{F802}';
    pub const HASH: char = '\u{F803}';
    pub const MAGNET: char = '\u{F804}';
    pub const COMMENT: char = '\u{F805}';
    pub const PATH: char = '\u{F806}';
    pub const FORCE: char = '\u{F807}';
    pub const RECHECK: char = '\u{F808}';
    pub const ANNOUNCE: char = '\u{F809}';
    pub const EDIT: char = '\u{F80A}';
    pub const FOLDER_OPEN: char = '\u{F80B}';
    pub const NEW_FOLDER: char = '\u{F80C}';
    pub const PLAYER: char = '\u{F80D}';
    pub const MOVE: char = '\u{F80E}';
    pub const PLACE: char = '\u{F80F}';
    pub const ADD_PEER: char = '\u{F810}';
    pub const BAN_PEER: char = '\u{F811}';
    pub const ENCRYPTED: char = '\u{F812}';
    pub const SUPER_SEED: char = '\u{F813}';
    pub const ORDER: char = '\u{F814}';
    pub const QUEUE_UP: char = '\u{F815}';
    pub const QUEUE_DOWN: char = '\u{F816}';
    pub const QUEUE_TOP: char = '\u{F817}';
    pub const FIND: char = '\u{F818}';
    pub const PUZZLE: char = '\u{F819}';
    pub const RSS: char = '\u{F81A}';
    pub const HISTORY: char = '\u{F81B}';
    pub const UNPLUG: char = '\u{F81C}';
    pub const SHIELD: char = '\u{F81D}';
    pub const BED: char = '\u{F81E}';
    pub const DHT: char = '\u{F81F}';
    pub const UPTIME: char = '\u{F820}';
    pub const READ_ALL: char = '\u{F821}';
    pub const IMPORT: char = '\u{F822}';
    pub const EXPORT: char = '\u{F823}';
    pub const DISC: char = '\u{F824}';
    pub const BOOK: char = '\u{F825}';
    pub const SIDE: char = '\u{F826}';
    pub const QUEUE: char = '\u{F827}';
    pub const QUEUE_BOTTOM: char = '\u{F828}';
    /// Back from a list that stands in a menu's place.
    pub const BACK: char = '\u{F829}';
    /// One start of tracker addresses put in place of another (issue #28).
    pub const REPLACE: char = '\u{F82A}';
}

/// The icon key (`crate::icons`) a glyph constant draws. `None` only for the window caption
/// glyphs (`MINIMIZE`, `MAXIMIZE`, `RESTORE`), which stay Segoe Fluent ([`caption_icon`]).
pub fn glyph_key(g: char) -> Option<&'static str> {
    Some(match g {
        glyph::ADD => "plus",
        glyph::CANCEL | glyph::CLOSE => "x",
        glyph::MORE => "ellipsis",
        glyph::SETTINGS => "settings",
        glyph::VIDEO => "film",
        glyph::PEOPLE => "users",
        glyph::LINK => "link",
        glyph::SEARCH => "search",
        glyph::REFRESH => "refresh-cw",
        glyph::CHECK => "check",
        glyph::UP => "arrow-up",
        glyph::DOWN => "arrow-down",
        glyph::DELETE => "trash",
        glyph::PLAY => "play",
        glyph::PAUSE => "pause",
        glyph::CHEVRON_DOWN => "chevron-down",
        glyph::CHEVRON_UP => "chevron-up",
        glyph::CHEVRON_RIGHT => "chevron-right",
        glyph::GLOBE => "globe",
        glyph::WARNING => "triangle-alert",
        glyph::POWER => "power",
        glyph::FOLDER => "folder",
        glyph::DOWNLOAD => "download",
        glyph::DOCUMENT => "file",
        glyph::COPY => "copy",
        glyph::CODE => "code",
        glyph::INFO => "info",
        glyph::ERROR => "circle-x",
        glyph::PHOTO => "image",
        glyph::MUSIC => "music",
        glyph::ZIP => "archive",
        glyph::SPEED_HIGH => "rocket",
        glyph::SPEED_LOW => "feather",
        glyph::LIST => "rows",
        glyph::TABLE => "table-2",
        glyph::FILTER => "funnel",
        glyph::SORT => "list-filter",
        glyph::SAVE => "save",
        glyph::LOGS => "scroll-text",
        glyph::OPEN => "external-link",
        glyph::CREATE => "file-plus",
        glyph::RENAME => "pencil",
        glyph::AIR => "radio-tower",
        glyph::INTAKE => "inbox",
        glyph::HASH => "hash",
        glyph::MAGNET => "magnet",
        glyph::COMMENT => "message-square",
        glyph::PATH => "signpost",
        glyph::FORCE => "fast-forward",
        glyph::RECHECK => "file-check",
        glyph::ANNOUNCE => "megaphone",
        glyph::EDIT => "square-pen",
        glyph::FOLDER_OPEN => "folder-open",
        glyph::NEW_FOLDER => "folder-plus",
        glyph::PLAYER => "clapperboard",
        glyph::MOVE => "folder-input",
        glyph::PLACE => "map-pin",
        glyph::ADD_PEER => "user-plus",
        glyph::BAN_PEER => "user-x",
        glyph::ENCRYPTED => "lock-keyhole",
        glyph::SUPER_SEED => "sprout",
        glyph::ORDER => "list-ordered",
        glyph::QUEUE_UP => "circle-chevron-up",
        glyph::QUEUE_DOWN => "circle-chevron-down",
        glyph::QUEUE_TOP => "arrow-up-to-line",
        glyph::FIND => "telescope",
        glyph::PUZZLE => "puzzle",
        glyph::RSS => "rss",
        glyph::HISTORY => "history",
        glyph::UNPLUG => "unplug",
        glyph::SHIELD => "shield-check",
        glyph::BED => "bed",
        glyph::DHT => "atom",
        glyph::UPTIME => "clock-check",
        glyph::READ_ALL => "check-check",
        glyph::IMPORT => "file-down",
        glyph::EXPORT => "file-up",
        glyph::DISC => "disc",
        glyph::BOOK => "book-open",
        glyph::SIDE => "panel-right",
        glyph::QUEUE => "chevrons-up-down",
        glyph::QUEUE_BOTTOM => "arrow-down-to-line",
        glyph::BACK => "chevron-left",
        glyph::REPLACE => "replace",
        _ => return None,
    })
}

/// An icon size snapped to 12 / 16 / 20 / 24 px (`crate::icons::snap`): whole pixels at every
/// display scale. Every helper below snaps; use this for a box sized around an icon.
pub fn icon_size(size: f32) -> f32 {
    crate::icons::snap(size)
}

/// The asset path of icon `name`: its solid twin when `filled`, else its line drawing.
/// For gpui-kit's `Icon::path` (menu items, buttons) and raw `svg()` elements.
pub fn icon_path(name: &str, filled: bool) -> SharedString {
    crate::icons::path(name, filled)
}

/// A gpui-kit menu line's icon at 16 px: `name` as a line, else the check when `checked`, else a
/// blank 16 px slot. Give one to every line of a menu that has icons: gpui-kit's own check and
/// blank are 12 px, and the labels would not line up. The menu puts only 4 px between an icon
/// and its text, too tight beside a label: 4 more here, so the two read as one item but do not
/// touch.
pub fn menu_icon(name: Option<&str>, checked: bool) -> gpui_kit::component::Icon {
    use gpui_kit::{Styled as _, component::Sizable as _};
    let icon = gpui_kit::component::Icon::empty();
    match (name, checked) {
        (Some(n), _) => icon.path(icon_path(n, false)),
        (None, true) => icon.path(icon_path("check", false)),
        (None, false) => icon,
    }
    .with_size(px(16.))
    .mr(px(4.))
}

/// A gpui-kit menu's section title in a menu with icons: its words after a blank 16 px slot,
/// where the items' labels start (gpui-kit's own title keeps a 12 px slot).
pub fn menu_title(text: &'static str) -> gpui_kit::component::menu::PopupMenuItem {
    use gpui_kit::ParentElement as _;
    gpui_kit::component::menu::PopupMenuItem::element(move |_, _| gpui_kit::div().child(text))
        .icon(menu_icon(None, false))
        .disabled(true)
}

/// A gpui-kit menu's line with its shortcut faint on the right, as Tablo's own menu shows it.
pub fn menu_hinted(
    label: impl Into<SharedString>,
    keys: &'static str,
    disabled: bool,
) -> gpui_kit::component::menu::PopupMenuItem {
    use gpui_kit::{ParentElement as _, Styled as _, div};
    let label = label.into();
    let name = label.clone();
    gpui_kit::component::menu::PopupMenuItem::element(move |_, cx| {
        let p = colors(cx);
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(div().min_w_0().truncate().child(label.clone()))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(fs(11.5))
                    .text_color(if disabled { p.faint } else { p.text_3 })
                    .child(crate::keys::shown(keys)),
            )
    })
    .accessibility_label(name)
    .disabled(disabled)
}

/// An icon of the set (`crate::icons`) by its key (e.g. `"folder"`), as a line, in a fixed colour,
/// at `size` snapped to 12 / 16 / 20 / 24.
pub fn svg_icon(name: &str, size: f32, color: Hsla) -> gpui_kit::Div {
    svg_icon_as(name, size, color, false)
}

/// [`svg_icon`], solid when `filled` (what is selected, on or at work: the open tab, a filter or
/// a toggle that is on, a torrent that moves data), else a line.
pub fn svg_icon_as(name: &str, size: f32, color: Hsla, filled: bool) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};
    let s = px(icon_size(size));
    gpui_kit::div()
        .flex_shrink_0()
        .size(s)
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui_kit::svg()
                .path(icon_path(name, filled))
                .size(s)
                .flex_shrink_0()
                .text_color(color),
        )
}

/// An icon of the set by its key as a line, in the parent's `text_color` (hover and active
/// colours included).
pub fn svg_icon_inherit(name: &str, size: f32) -> gpui_kit::Div {
    svg_icon_inherit_as(name, size, false)
}

/// [`svg_icon_inherit`], solid when `filled` (selected, on or at work), else a line.
pub fn svg_icon_inherit_as(name: &str, size: f32, filled: bool) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};
    let s = px(icon_size(size));
    gpui_kit::div()
        .flex_shrink_0()
        .size(s)
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui_kit::component::Icon::empty()
                .path(icon_path(name, filled))
                .size(s),
        )
}

/// The icon of a glyph constant (`glyph::*`, [`glyph_key`]) as a line in a fixed colour; the
/// caption glyphs draw as Segoe Fluent.
pub fn icon(g: char, size: f32, color: Hsla) -> gpui_kit::Div {
    icon_as(g, size, color, false)
}

/// [`icon`], solid when `filled`, else a line.
pub fn icon_as(g: char, size: f32, color: Hsla, filled: bool) -> gpui_kit::Div {
    use gpui_kit::Styled as _;
    match glyph_key(g) {
        Some(key) => svg_icon_as(key, size, color, filled),
        None => caption_icon(g, size).text_color(color),
    }
}

/// The icon of a glyph constant in the parent's `text_color` (hover and active included).
pub fn icon_inherit(g: char, size: f32) -> gpui_kit::Div {
    icon_inherit_as(g, size, false)
}

/// [`icon_inherit`], solid when `filled`, else a line.
pub fn icon_inherit_as(g: char, size: f32, filled: bool) -> gpui_kit::Div {
    match glyph_key(g) {
        Some(key) => svg_icon_inherit_as(key, size, filled),
        None => caption_icon(g, size),
    }
}

/// Native Windows 11 Segoe Fluent caption glyph (`MINIMIZE`, `MAXIMIZE`, `RESTORE`, `CLOSE`).
pub fn caption_icon(g: char, size: f32) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};
    gpui_kit::div()
        .flex_shrink_0()
        .font_family(icon_font())
        .text_size(px(size))
        .line_height(px(size))
        .child(g.to_string())
}

// ---- gpui-component's theme -----------------------------------------------------------------

/// `gpui_kit::init` that leaves the Kit no mono font to look for. To learn whether Consolas is
/// installed, the Kit (1.0) also asks for a font nobody has, and on Windows GPUI reads all the
/// system's fonts again for every font it does not find: 12 s at each start on a PC with 2800
/// families. Nothing here is drawn in the Kit's mono font (`font_mono` is ours), so it gets one
/// that is always there.
pub fn init_kit(cx: &mut App) {
    let mut theme = Theme::default();
    theme.mono_font_family = SYSTEM.into();
    cx.set_global(theme);
    gpui_kit::init(cx);
    let kit = ThemeRegistry::global(cx);
    let light = kit.default_light_theme().clone();
    let dark = kit.default_dark_theme().clone();
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
}

/// Puts the tokens of `dark`/`kind` into gpui-component's theme and the `Palette` global, and
/// refreshes the windows. Called at start, when the tab changes, when light/dark changes and
/// when the appearance changes: its preset of the look, accent, fonts, sizes and corners
/// (`crate::appearance`). `mica`: the window is on the Mica backdrop now.
pub fn apply(
    cx: &mut App,
    dark: bool,
    kind: Kind,
    mica: bool,
    look: Look,
    appearance: &Appearance,
) {
    set_live(cx, appearance);
    let p = Palette::themed(dark, kind, mica, look, appearance);
    KEY_INK.with(|k| k.set(p.text_3));
    cx.set_global(p);
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    let white = gpui_kit::white();
    let clear = gpui_kit::transparent_black();
    Theme::update(cx, |t| {
        t.font_family = font_text().into();
        t.font_size = fs(14.);
        t.radius = r(8.);
        t.radius_lg = r(16.);
        t.shadow = true;

        let c = &mut t.colors;
        c.background = p.window_bg();
        c.foreground = p.text;
        c.border = p.line;
        c.input = p.line_2;
        c.ring = p.k;
        c.caret = p.text;
        c.selection = p.k.opacity(0.35);
        c.overlay = p.smoke;
        c.window_border = clear;

        c.accent = p.raise_2;
        c.accent_foreground = p.text;
        c.muted = p.raise_2;
        c.muted_foreground = p.text_3;
        c.popover = p.menu;
        c.popover_foreground = p.text;
        c.skeleton = p.raise_2;

        c.primary = p.k;
        c.primary_hover = mix(p.k, white, 0.88);
        c.primary_active = mix(p.k, gpui_kit::black(), 0.9);
        c.primary_foreground = p.k_ink;
        c.button_primary = c.primary;
        c.button_primary_hover = c.primary_hover;
        c.button_primary_active = c.primary_active;
        c.button_primary_foreground = c.primary_foreground;

        c.secondary = p.raise_2;
        c.secondary_hover = p.raise_3;
        c.secondary_active = p.raise_2;
        c.secondary_foreground = p.text;
        c.button = p.raise_2;
        c.button_hover = p.raise_3;
        c.button_active = p.raise_2;
        c.button_foreground = p.text;
        c.button_secondary = c.secondary;
        c.button_secondary_hover = c.secondary_hover;
        c.button_secondary_active = c.secondary_active;
        c.button_secondary_foreground = c.secondary_foreground;

        c.danger = p.red;
        c.danger_hover = mix(p.red, gpui_kit::black(), 0.85);
        c.danger_active = mix(p.red, gpui_kit::black(), 0.8);
        c.danger_foreground = white;
        c.button_danger = c.danger;
        c.button_danger_hover = c.danger_hover;
        c.button_danger_active = c.danger_active;
        c.button_danger_foreground = c.danger_foreground;

        c.success = p.green;
        c.success_hover = mix(p.green, white, 0.88);
        c.success_active = mix(p.green, gpui_kit::black(), 0.9);
        c.success_foreground = p.green_ink;
        c.button_success = c.success;
        c.button_success_hover = c.success_hover;
        c.button_success_active = c.success_active;
        c.button_success_foreground = c.success_foreground;

        c.info = p.blue;
        c.info_hover = mix(p.blue, white, 0.88);
        c.info_active = mix(p.blue, gpui_kit::black(), 0.9);
        c.info_foreground = p.blue_ink;
        c.button_info = c.info;
        c.button_info_hover = c.info_hover;
        c.button_info_active = c.info_active;
        c.button_info_foreground = c.info_foreground;

        c.warning = p.amber;
        c.warning_hover = mix(p.amber, white, 0.88);
        c.warning_active = mix(p.amber, gpui_kit::black(), 0.9);
        c.warning_foreground = if dark { DARK_INK } else { white };
        c.button_warning = c.warning;
        c.button_warning_hover = c.warning_hover;
        c.button_warning_active = c.warning_active;
        c.button_warning_foreground = c.warning_foreground;

        c.link = p.k;
        c.link_hover = p.k.opacity(0.8);
        c.link_active = p.k.opacity(0.64);

        c.list = clear;
        c.list_hover = p.raise_2;
        c.list_active = p.k.opacity(0.12);
        c.list_active_border = p.k;
        c.list_even = clear;
        c.list_head = clear;
        c.list_highlight_foreground = p.k;
        c.table = clear;
        c.table_hover = p.raise_2;
        c.table_active = p.k.opacity(0.12);
        c.table_active_border = p.k;
        c.table_even = clear;
        c.table_head = clear;
        c.table_head_foreground = p.text_3;
        c.table_foot = clear;
        c.table_foot_foreground = p.text_2;
        c.table_row_border = p.line;

        c.tab = clear;
        c.tab_active = p.raise_3;
        c.tab_active_foreground = p.text;
        c.tab_bar = clear;
        c.tab_bar_segmented = p.raise_2;
        c.tab_foreground = p.text_2;

        c.title_bar = p.window_bg();
        c.title_bar_border = clear;
        c.status_bar = p.bg_2;
        c.status_bar_border = p.line;
        c.sidebar = clear;
        c.sidebar_foreground = p.text;
        c.sidebar_border = p.line;
        c.sidebar_accent = p.raise_2;
        c.sidebar_accent_foreground = p.text;
        c.sidebar_primary = p.k;
        c.sidebar_primary_foreground = p.k_ink;

        c.scrollbar = clear;
        c.scrollbar_thumb = p.raise_3;
        c.scrollbar_thumb_hover = p.line_2;

        c.progress_bar = p.k;
        c.slider_bar = p.k;
        c.slider_thumb = white;
        c.switch = p.raise_3;
        c.switch_thumb = white;
        c.drag_border = p.k;
        c.drop_target = p.k.opacity(0.1);
        c.accordion = p.raise;
        c.group_box = p.raise;
        c.group_box_foreground = p.text;
        c.description_list_label = p.raise;
        c.description_list_label_foreground = p.text_2;

        c.red = p.red;
        c.red_light = p.red.opacity(0.15);
        c.green = p.green;
        c.green_light = p.green.opacity(0.15);
        c.blue = p.blue;
        c.blue_light = p.blue.opacity(0.15);
        c.yellow = p.amber;
        c.yellow_light = p.amber.opacity(0.15);
        c.chart_1 = p.k;
        c.chart_2 = p.blue;
        c.chart_3 = p.amber;
        c.chart_4 = p.red;
        c.chart_5 = p.gray;
        c.chart_grid = p.line;
        c.chart_bullish = p.green;
        c.chart_bearish = p.red;
    });
}

/// Dark text on the amber of the dark theme.
const DARK_INK: Hsla = Hsla {
    h: 0.,
    s: 0.,
    l: 0.07,
    a: 1.,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_has_apples_sizes_and_windows_keeps_the_design() {
        assert_eq!(fit() == Fit::MAC, cfg!(target_os = "macos"));
        let m = Fit::MAC;
        // Table rows 24, sidebar rows 28, one bar of 52 on top, no title bar of Classic's own.
        assert_eq!(
            (m.row, m.head, m.side_pitch, m.tool, m.classic_title),
            (24., 24., 28., 52., 0.)
        );
        // The design's 12.5 px body is 13 pt, Apple's body size.
        assert_eq!((12.5 * m.text * 2.).round() / 2., 13.);
        // Windows: the sizes before round 24.
        let d = Fit::DESIGN;
        assert_eq!(
            (d.title, d.hero, d.row, d.tool, d.classic_title),
            (44., 158., 34., 48., 40.)
        );
        assert_eq!((d.control, d.space, d.text, d.leading), (1., 1., 1., None));
    }

    #[test]
    fn the_system_font_is_shown_by_its_name() {
        assert_eq!(font_name(SYSTEM), "SF Pro");
        assert_eq!(font_name(INTER), INTER);
    }

    #[test]
    fn the_tab_colour_follows_the_tab() {
        let air = Palette::new(true, Kind::Air, false, Look::Tablo);
        let intake = Palette::new(true, Kind::Intake, false, Look::Tablo);
        assert_eq!(air.k, air.green);
        assert_eq!(intake.k, air.k, "Tablo: one lime for both tabs");
        assert_eq!(air.accent(Kind::Intake), (intake.green, intake.green_ink));
        let light = Palette::new(false, Kind::Air, false, Look::Tablo);
        assert_ne!(light.bg, air.bg);
        assert_eq!(air.window_bg(), air.bg);
        assert!(
            Palette::new(true, Kind::Air, true, Look::Tablo)
                .window_bg()
                .a
                < 1.0
        );
    }

    #[test]
    fn classic_paints_each_tab_like_its_torrents() {
        let air = Palette::new(true, Kind::Air, false, Look::Classic);
        let intake = Palette::new(true, Kind::Intake, false, Look::Classic);
        assert_eq!(air.k, air.green);
        assert_eq!(intake.k, intake.blue);
        assert_ne!(air.bg, Palette::new(true, Kind::Air, false, Look::Tablo).bg);
    }

    #[test]
    fn the_default_appearance_is_the_old_look() {
        let a = Appearance::default();
        for (look, dark, t) in [
            (Look::Tablo, true, DARK),
            (Look::Tablo, false, LIGHT),
            (Look::Classic, true, CLASSIC_DARK),
            (Look::Classic, false, CLASSIC_LIGHT),
        ] {
            let p = Palette::themed(dark, Kind::Intake, false, look, &a);
            assert_eq!(p.bg, hsla(t.bg));
            assert_eq!(p.k, Palette::new(dark, Kind::Intake, false, look).k);
            assert_eq!(chosen(&a, look, dark).tokens.bg, t.bg);
        }
        // Classic's own tokens were these before they moved into the palette.
        let p = Palette::new(true, Kind::Air, false, Look::Classic);
        assert_eq!(p.card, Hsla::from(gpui_kit::rgb(0x1b1b1e)));
        assert_eq!(p.sel, Hsla::from(gpui_kit::rgb(0x1f2633)));
        let p = Palette::new(false, Kind::Air, false, Look::Classic);
        assert_eq!(p.card2, Hsla::from(gpui_kit::rgb(0xffffff)));
        assert_eq!(p.hov, Hsla::from(gpui_kit::rgb(0xf6f6f7)));
        assert_eq!(
            p.select, p.blue,
            "Classic marks a selected row in blue on both tabs"
        );
    }

    #[test]
    fn every_look_has_dark_and_light_presets_with_unique_keys() {
        for look in [Look::Tablo, Look::Classic] {
            for dark in [true, false] {
                assert!(presets(look, dark).count() >= 3, "{look:?} dark={dark}");
            }
        }
        for (i, p) in PRESETS.iter().enumerate() {
            assert!(PRESETS[i + 1..].iter().all(|q| q.key != p.key), "{}", p.key);
            assert!(!p.name.0.is_empty() && !p.name.1.is_empty());
        }
        let mut a = Appearance::default();
        a.set_preset(Look::Tablo, true, "paper");
        assert_eq!(
            chosen(&a, Look::Tablo, true).key,
            "night",
            "a light preset is not dark"
        );
        a.set_preset(Look::Classic, true, "nope");
        assert_eq!(chosen(&a, Look::Classic, true).key, "classic-dark");
    }

    /// Each preset is tuned by hand; these are the floors it keeps.
    #[test]
    fn presets_read_well() {
        for p in &PRESETS {
            let t = &p.tokens;
            let bg = hsla(t.bg);
            let on = |c: u32| contrast(hsla(c), bg);
            let k = p.key;
            assert_eq!(luminance(bg) < 0.2, p.dark, "{k}: dark or light");
            assert!(on(t.text) >= 7.0, "{k}: text {}", on(t.text));
            assert!(on(t.text_2) >= 4.5, "{k}: text_2 {}", on(t.text_2));
            assert!(on(t.text_3) >= 2.9, "{k}: text_3 {}", on(t.text_3));
            assert!(
                contrast(hsla(t.text), hsla(t.surface)) >= 7.0,
                "{k}: surface"
            );
            for (name, c) in [("red", t.red), ("amber", t.amber), ("green", t.green)] {
                assert!(on(c) >= 2.9, "{k}: {name} {}", on(c));
            }
            for (fill, ink) in [(t.green, t.green_ink), (t.blue, t.blue_ink)] {
                let c = contrast(hsla(fill), hsla(ink));
                assert!(c >= 3.0, "{k}: ink on {fill:08x}: {c}");
            }
            let hair = contrast(over(hsla(t.line_2), bg), bg);
            assert!(hair >= 1.15, "{k}: line_2 {hair}");
        }
    }

    /// Words read at 4.5:1 (WCAG 1.4.3) in every preset, on every ground they are written on:
    /// the window, a tile or panel, a dialog, a menu or tooltip, a Classic card. The three greys
    /// and the colours used as text (errors, warnings, states) are held to it; the faint grey
    /// is for zeros and what is off, and stays below the third grey. Ink on a filled green (a
    /// pill, a chip, Classic's Air button) is text too.
    #[test]
    fn text_reads_on_every_ground() {
        for p in &PRESETS {
            let t = &p.tokens;
            let k = p.key;
            let grounds = [
                ("bg", t.bg),
                ("bg_2", t.bg_2),
                ("surface", t.surface),
                ("menu", t.menu),
                ("card", t.card),
            ];
            for (name, c) in [
                ("text", t.text),
                ("text_2", t.text_2),
                ("text_3", t.text_3),
                ("red", t.red),
                ("amber", t.amber),
                ("green", t.green),
            ] {
                for (g, under) in grounds {
                    let r = contrast(hsla(c), hsla(under));
                    assert!(r >= 4.5, "{k}: {name} on {g}: {r:.2}");
                }
            }
            let bg = hsla(t.bg);
            let (t2, t3, faint) = (hsla(t.text_2), hsla(t.text_3), hsla(t.faint));
            assert!(
                contrast(t2, t3) >= 1.25,
                "{k}: text_2 and text_3 look the same"
            );
            assert!(
                contrast(faint, bg) < contrast(t3, bg),
                "{k}: faint is dimmer than text_3"
            );
            assert!(contrast(faint, bg) >= 2.5, "{k}: a faint zero still shows");
            let ink = contrast(hsla(t.green), hsla(t.green_ink));
            assert!(ink >= 4.5, "{k}: ink on green {ink:.2}");
            // Words in blue (a state, the log's «info») take the palette's blue for text.
            let pal = Palette::of(t, p.dark, Kind::Intake, false, p.look, None);
            for (g, under) in grounds {
                let r = contrast(pal.blue_text, hsla(under));
                assert!(r >= 4.5, "{k}: blue text on {g}: {r:.2}");
            }
        }
    }

    /// Words on a filled blue read at 4.5:1 in every preset (round 13): a blue button (Classic's
    /// Intake tab colour with its ink), and the figure of a download's bar where the fill runs
    /// under it, in the better of white and Classic's near-black, as the bar picks it. Dark
    /// Classic's and OLED's #4d8dff held white at 3.2:1; their blue is light Classic's now.
    #[test]
    fn words_read_on_a_blue_fill() {
        let near_black = rgb_hsla(0x111113);
        for p in &PRESETS {
            let t = &p.tokens;
            let k = p.key;
            let (blue, ink) = (hsla(t.blue), hsla(t.blue_ink));
            let r = contrast(blue, ink);
            assert!(r >= 4.5, "{k}: ink on blue {r:.2}");
            let pal = Palette::of(t, p.dark, Kind::Intake, false, p.look, None);
            if p.look == Look::Classic {
                assert_eq!(pal.k, pal.blue, "{k}: Intake's buttons are blue");
                assert!(contrast(pal.k, pal.k_ink) >= 4.5, "{k}: a blue button");
                let figure = contrast(gpui_kit::white(), blue).max(contrast(near_black, blue));
                assert!(figure >= 4.5, "{k}: a bar's figure on blue {figure:.2}");
            }
        }
        for key in ["classic-dark", "oled"] {
            let p = PRESETS.iter().find(|p| p.key == key).expect("a preset");
            let white = contrast(gpui_kit::white(), hsla(p.tokens.blue));
            assert!(white >= 5.1, "{key}: white on blue {white:.2}");
        }
    }

    #[test]
    fn what_tab_reaches_is_scrolled_into_sight() {
        let view = (100., 500.);
        assert_eq!(
            scroll_to_show(view, (200., 232.), -50., 900.),
            None,
            "in sight"
        );
        assert_eq!(
            scroll_to_show(view, (600., 632.), 0., 900.),
            Some(-144.),
            "below"
        );
        assert_eq!(
            scroll_to_show(view, (60., 92.), -300., 900.),
            Some(-248.),
            "above"
        );
        assert_eq!(
            scroll_to_show(view, (600., 632.), -890., 900.),
            Some(-900.),
            "the end"
        );
        assert_eq!(
            scroll_to_show(view, (90., 120.), 0., 900.),
            None,
            "the very top"
        );
        assert_eq!(
            scroll_to_show(view, (520., 1200.), 0., 900.),
            Some(-408.),
            "a tall one"
        );
    }

    /// One tick box in both looks (round 13): a 16 px square with 4 px corners.
    #[test]
    fn the_tick_box_is_square_in_both_looks() {
        use gpui_kit::Styled as _;
        for look in [Look::Tablo, Look::Classic] {
            for on in [false, true] {
                let p = Palette::new(true, Kind::Intake, false, look);
                let mut b = check_box(on, false, &p);
                let s = b.style();
                let r = s.corner_radii.top_left.expect("rounded");
                assert_eq!(
                    r,
                    gpui_kit::AbsoluteLength::Pixels(px(CHECK_RADIUS)),
                    "{look:?}: not a circle"
                );
                assert_eq!(
                    s.size.width,
                    Some(gpui_kit::Length::Definite(px(CHECK_BOX).into())),
                    "{look:?}"
                );
            }
        }
    }

    #[test]
    fn a_custom_accent_stays_readable() {
        for p in &PRESETS {
            for (_, _, rgb) in SWATCHES
                .iter()
                .chain(&[("", "", 0x000080), ("", "", 0xffffff)])
            {
                let mut a = Appearance::default();
                a.set_preset(p.look, p.dark, p.key);
                a.set_accent(p.look, Some(*rgb));
                let pal = Palette::themed(p.dark, Kind::Intake, false, p.look, &a);
                let (k, ink) = (pal.k, pal.k_ink);
                assert!(contrast(k, ink) >= 4.5, "{} {rgb:06x}: ink", p.key);
                assert!(contrast(k, pal.bg) >= 2.9, "{} {rgb:06x}: on bg", p.key);
                assert_eq!(pal.accent(Kind::Air), pal.accent(Kind::Intake));
            }
        }
        // Classic keeps its state colours; Tablo's lime is its accent.
        let mut a = Appearance::default();
        a.set_accent(Look::Classic, Some(0xec4899));
        a.set_accent(Look::Tablo, Some(0xec4899));
        let c = Palette::themed(true, Kind::Air, false, Look::Classic, &a);
        assert_eq!(c.green, hsla(CLASSIC_DARK.green));
        let t = Palette::themed(true, Kind::Air, false, Look::Tablo, &a);
        assert_eq!(t.green, t.k);
        // On paper a pale accent is the ink of a dark pill, as the lime is.
        a.set_accent(Look::Tablo, Some(0xe4f21a));
        let paper = Palette::themed(false, Kind::Air, false, Look::Tablo, &a);
        assert_eq!(paper.k, hsla(LIGHT.text));
    }

    #[test]
    fn inks_are_tints_when_they_can_be() {
        let lime = rgb_hsla(0xe4f21a);
        assert!(luminance(ink_for(lime)) < 0.05);
        let blue = rgb_hsla(0x1d4ed8);
        assert!(luminance(ink_for(blue)) > 0.8);
    }

    #[test]
    fn text_grows_and_big_figures_keep_their_room() {
        assert_eq!(scaled(13., 1.), 13.);
        assert_eq!(
            scaled(12.25, 1.),
            12.25,
            "the default size is the design's, exactly"
        );
        assert_eq!(rounded(10.25, 1.), 10.25);
        assert_eq!(rounded(10., Corners::Soft.factor()), 5.5);
        assert_eq!(rounded(10., Corners::Square.factor()), 2.);
        assert_eq!(rounded(16., Corners::Square.factor()), 3.);
        assert_eq!(rounded(3., Corners::Square.factor()), 3., "dots stay round");
        assert_eq!(scaled(12., 1.25), 15.);
        assert_eq!(scaled(14., 0.9), 12.5);
        assert_eq!(scaled(48., 1.25), 48.);
        assert!(scaled(24., 1.25) > 24. && scaled(24., 1.25) < 30.);
    }

    #[test]
    fn fonts_are_found_however_they_are_spelt() {
        let names: Vec<String> = ["Consolas", "Inter", "Segoe UI Variable Text"]
            .map(String::from)
            .to_vec();
        assert_eq!(find_font(&names, " consolas "), Some("Consolas"));
        assert_eq!(find_font(&names, "Comic Sans MS"), None);
        assert_eq!(
            first_font(&names, &["Segoe UI Variable", "Segoe UI Variable Text"]),
            Some("Segoe UI Variable Text")
        );
        assert!(std::ptr::eq(intern("Inter X"), intern("Inter X")));
    }

    #[test]
    fn the_bundled_fonts_are_whole() {
        for f in FONTS {
            assert!(f.len() > 100_000 && f[..4] == [0, 1, 0, 0]);
        }
    }

    #[test]
    fn mixing_is_linear_in_srgb() {
        let m = mix(gpui_kit::white(), gpui_kit::black(), 0.5).to_rgb();
        assert!((m.r - 0.5).abs() < 0.01 && (m.a - 1.0).abs() < 0.01);
    }

    #[test]
    fn every_non_caption_glyph_draws_from_the_set() {
        for g in [
            glyph::ADD,
            glyph::CANCEL,
            glyph::MORE,
            glyph::SETTINGS,
            glyph::VIDEO,
            glyph::PEOPLE,
            glyph::LINK,
            glyph::SEARCH,
            glyph::REFRESH,
            glyph::CHECK,
            glyph::UP,
            glyph::DOWN,
            glyph::DELETE,
            glyph::PLAY,
            glyph::PAUSE,
            glyph::CHEVRON_DOWN,
            glyph::CHEVRON_UP,
            glyph::CHEVRON_RIGHT,
            glyph::GLOBE,
            glyph::WARNING,
            glyph::POWER,
            glyph::FOLDER,
            glyph::DOWNLOAD,
            glyph::DOCUMENT,
            glyph::COPY,
            glyph::CLOSE,
            glyph::CODE,
            glyph::INFO,
            glyph::ERROR,
            glyph::PHOTO,
            glyph::MUSIC,
            glyph::ZIP,
            glyph::SPEED_HIGH,
            glyph::SPEED_LOW,
            glyph::LIST,
            glyph::TABLE,
            glyph::FILTER,
            glyph::SORT,
            glyph::SAVE,
            glyph::LOGS,
            glyph::OPEN,
            glyph::CREATE,
            glyph::RENAME,
            glyph::AIR,
            glyph::INTAKE,
            glyph::HASH,
            glyph::MAGNET,
            glyph::COMMENT,
            glyph::PATH,
            glyph::FORCE,
            glyph::RECHECK,
            glyph::ANNOUNCE,
            glyph::EDIT,
            glyph::FOLDER_OPEN,
            glyph::NEW_FOLDER,
            glyph::PLAYER,
            glyph::MOVE,
            glyph::PLACE,
            glyph::ADD_PEER,
            glyph::BAN_PEER,
            glyph::ENCRYPTED,
            glyph::SUPER_SEED,
            glyph::ORDER,
            glyph::QUEUE_UP,
            glyph::QUEUE_DOWN,
            glyph::QUEUE_TOP,
            glyph::FIND,
            glyph::PUZZLE,
            glyph::RSS,
            glyph::HISTORY,
            glyph::UNPLUG,
            glyph::SHIELD,
            glyph::BED,
            glyph::DHT,
            glyph::UPTIME,
            glyph::READ_ALL,
            glyph::IMPORT,
            glyph::EXPORT,
            glyph::DISC,
            glyph::BOOK,
            glyph::SIDE,
            glyph::QUEUE,
            glyph::QUEUE_BOTTOM,
            glyph::BACK,
            glyph::REPLACE,
        ] {
            let key = glyph_key(g).unwrap_or_else(|| panic!("no icon for glyph {g:?}"));
            let path = icon_path(key, false);
            assert!(
                crate::icons::find(&path).is_some(),
                "glyph {g:?} draws {key}, which the set does not have"
            );
        }
        // the lock is a padlock (it was a shield with a tick)
        assert_eq!(glyph_key(glyph::SHIELD), Some("shield-check"));
        // only the window caption buttons stay Segoe Fluent
        for g in [glyph::MINIMIZE, glyph::MAXIMIZE, glyph::RESTORE] {
            assert_eq!(glyph_key(g), None, "{g:?}");
        }
    }

    #[test]
    fn icon_paths_pick_the_solid_for_what_is_on() {
        assert_eq!(icon_path("folder", false).as_ref(), "icons/folder.svg");
        assert_eq!(icon_path("folder", true).as_ref(), "icons/fill/folder.svg");
        assert_eq!(icon_path("check", true).as_ref(), "icons/fill/check.svg");
        assert_eq!(icon_size(13.), 16.);
        assert_eq!(icon_size(10.), 12.);
    }
}
