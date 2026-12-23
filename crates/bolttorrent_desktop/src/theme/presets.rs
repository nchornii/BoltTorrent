//! The themes: the colours of each, as they were designed, and the accents one can choose.

use super::*;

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
