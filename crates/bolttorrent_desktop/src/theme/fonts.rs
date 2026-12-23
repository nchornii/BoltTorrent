//! Fonts: the ones that come with the program, the user's choice, and what stands in for letters they lack.

use super::*;

fn fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
        .join("Fonts")
}

/// The first family whose font file Windows has, else the last one.
pub(super) fn first_installed(choices: &[(&'static str, &str)]) -> &'static str {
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
    include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../../assets/fonts/InterDisplay-Medium.ttf"),
    include_bytes!("../../assets/fonts/InterDisplay-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/InterDisplay-Bold.ttf"),
];

/// Registers the bundled fonts; call once before the first window.
pub fn load_fonts(cx: &App) {
    let fonts = FONTS.iter().map(|f| Cow::Borrowed(*f)).collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("Could not load the bundled fonts: {e:#}");
    }
    #[cfg(target_os = "linux")]
    stand_in_for_a_font(cx);
}

/// GPUI asks for a font of the system before it has any of ours to go by, and panics when none of
/// those it knows is there: a bare Linux has none at all. Then Inter goes by the name of one of them.
#[cfg(target_os = "linux")]
fn stand_in_for_a_font(cx: &App) {
    // GPUI's own list (`TextSystem::new`), without those no Linux has.
    const KNOWN: [&str; 8] =
        ["IBM Plex Sans", "Helvetica", "Ubuntu", "Adwaita Sans", "Cantarell", "Noto Sans", "DejaVu Sans", "Arial"];
    // Read before the stand-in is there: nobody is offered an Arial that is none.
    if first_font(installed_fonts(cx), &KNOWN).is_some() {
        return;
    }
    let inter = inter_as_arial();
    if let Err(e) = cx.text_system().add_fonts(vec![Cow::Owned(inter)]) {
        eprintln!("Could not load a font for the system's: {e:#}");
    }
}

/// Inter with the family «Arial» in its table of names: as many letters, so nothing moves.
#[cfg(target_os = "linux")]
pub(super) fn inter_as_arial() -> Vec<u8> {
    let mut font = FONTS[0].to_vec();
    let face = ttf_parser::RawFace::parse(FONTS[0], 0).expect("the bundled font is one");
    let names = face.table(ttf_parser::Tag::from_bytes(b"name")).expect("it has names");
    let start = names.as_ptr().addr() - FONTS[0].as_ptr().addr();
    let wide = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let (from, to) = (wide(INTER), wide("Arial"));
    let table = &mut font[start..start + names.len()];
    for at in 0..=table.len().saturating_sub(from.len()) {
        if table[at..].starts_with(&from) {
            table[at..at + to.len()].copy_from_slice(&to);
        }
    }
    font
}

/// The bundled text cut.
pub const INTER: &str = "Inter";

/// The bundled display cut.
pub const INTER_DISPLAY: &str = "Inter Display";

/// What the appearance asks of every view, read by the free functions below so the views need
/// no palette or context for it: the fonts (none: the default) and the factors of text size,
/// row height and corner radius. `apply` sets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Live {
    pub(super) text: Option<&'static str>,
    pub(super) display: Option<&'static str>,
    pub(super) mono: Option<&'static str>,
    pub(super) scale: f32,
    pub(super) density: f32,
    pub(super) corners: f32,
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
pub(super) fn live() -> Live {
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
pub(super) fn live() -> Live {
    LIVE.get()
}

#[cfg(test)]
fn go_live(next: Live) {
    LIVE.set(next);
}

/// A family name that lives as long as the program; each name is kept once.
pub(super) fn intern(name: &str) -> &'static str {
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
pub(super) fn set_live(cx: &App, a: &Appearance) {
    let names = installed_fonts(cx);
    #[cfg(target_os = "linux")]
    LINUX_MONO.get_or_init(|| linux_mono(names));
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

/// Who draws the letters the chosen font has not. One Han character has a shape of its own in
/// Chinese, in Japanese and in Korean, and the system goes by its own language, not by the
/// window's: a Chinese window on a Russian Windows would be written partly in Japanese shapes.
/// The names are each system's own; one that is not installed is passed over.
pub fn font_rest() -> Option<FontFallbacks> {
    let code = crate::i18n::lang().as_str();
    let [windows, mac, linux, other] = match code.split('-').next()? {
        "zh" if ["Hant", "TW", "HK", "MO"].iter().any(|t| code.contains(t)) => {
            ["Microsoft JhengHei UI", "PingFang TC", "Noto Sans CJK TC", "Source Han Sans TC"]
        }
        "zh" => ["Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC", "Source Han Sans SC"],
        "ja" => ["Yu Gothic UI", "Hiragino Sans", "Noto Sans CJK JP", "Source Han Sans"],
        "ko" => ["Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR", "Source Han Sans K"],
        _ => return None,
    };
    let names: &[&str] = if cfg!(target_os = "macos") {
        &[mac]
    } else if cfg!(target_os = "linux") {
        &[linux, other]
    } else {
        &[windows]
    };
    Some(FontFallbacks::from_fonts(names.iter().map(|n| (*n).to_owned()).collect()))
}

/// A font for text that is measured or drawn by hand, with the same letters as in the window.
pub fn font_of(family: &'static str) -> gpui_kit::Font {
    gpui_kit::Font { fallbacks: font_rest(), ..gpui_kit::font(family) }
}

/// The text font on what stands by itself: a window, a tooltip, a row being dragged. What is
/// inside takes it from there.
pub trait TextFont: gpui_kit::Styled {
    fn text_font(self) -> Self {
        self.font_family(font_text()).font_rest()
    }

    fn font_rest(mut self) -> Self {
        self.text_style().font_fallbacks = font_rest();
        self
    }
}

impl<T: gpui_kit::Styled> TextFont for T {}

/// Tabular figures: live numbers keep their width while they change. Set it on the element that
/// holds numbers (a figure, a table, a status bar), never on the whole window: Inter's tabular set
/// also widens the hyphen, so "Moby-Dick" and "bt.some-site.org" would read "Moby - Dick".
pub fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// `--mono`: hashes, addresses, the log; or the user's mono font.
pub fn font_mono() -> &'static str {
    live().mono.unwrap_or_else(default_mono)
}

/// The mono font without a choice: Cascadia Mono, else Consolas; Menlo on a Mac; on Linux the
/// desktop's own (`linux_mono`).
pub fn default_mono() -> &'static str {
    if cfg!(target_os = "macos") {
        return "Menlo";
    }
    #[cfg(target_os = "linux")]
    return LINUX_MONO.get().copied().unwrap_or(INTER);
    #[cfg(not(target_os = "linux"))]
    windows_mono()
}

#[cfg(target_os = "linux")]
static LINUX_MONO: OnceLock<&str> = OnceLock::new();

/// What fontconfig gives for «monospace», the choice of the desktop or of its user; else the
/// first there is of those most systems come with. GPUI knows families by name alone.
#[cfg(target_os = "linux")]
fn linux_mono(names: &[String]) -> &'static str {
    let said = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "monospace"])
        .stderr(std::process::Stdio::null())
        .output();
    let said = said.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let usual = [
        said.as_str(), "Adwaita Mono", "Noto Sans Mono", "Ubuntu Sans Mono", "Ubuntu Mono",
        "DejaVu Sans Mono", "Liberation Mono", "Hack", "Nimbus Mono PS",
    ];
    first_font(names, &usual).map_or(INTER, intern)
}

#[cfg(not(target_os = "linux"))]
fn windows_mono() -> &'static str {
    static F: OnceLock<&str> = OnceLock::new();
    F.get_or_init(|| {
        first_installed(&[
            ("Cascadia Mono", "CascadiaMono.ttf"),
            ("Consolas", "consola.ttf"),
        ])
    })
}
