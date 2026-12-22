//! The window. GPUI + gpui-kit drawn to the WinUI 3 / Fluent 2 measures: Mica backdrop, cards on
//! the layer brushes, Segoe Fluent Icons, 4/8 px corners, the Windows motion curve.
//!
//! The layout puts the state first: on top the protection card (which adapter carries the
//! traffic, upload now, a 10-minute upload graph), below it the releases grouped by what they
//! need (attention, checking, seeding, waiting, stopped), and the details of one release in a
//! side pane. Colours come from `theme.json` and the `Fluent` palette; light or dark follows
//! Windows, the accent colour follows the user's Windows accent.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use gpui_kit::component::{
    ActiveTheme, Disableable as _, Theme, ThemeMode, ThemeRegistry, TitleBar,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{ContextMenuExt as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use bolttorrent_core::{
    Analysis, Engine, IntakeLink, Kind, Link, PeerRow, SeedState, Snapshot, TorrentRow, analyze,
};

use crate::fmt;

const THEMES: &str = include_str!("theme.json");

/// Samples of the upload graphs: one a second, ten minutes.
const HISTORY: usize = 600;
/// What the small graph in a row shows: the last two minutes.
const ROW_HISTORY: usize = 120;
/// Width of the details pane.
const PANE: f32 = 384.;

// ---- Fluent palette ------------------------------------------------------------------------

/// Segoe Fluent Icons code points (the icon font of Windows 11; Segoe MDL2 Assets on Windows 10
/// has the same ones).
mod glyph {
    pub const ADD: char = '\u{E710}';
    pub const CLOSE: char = '\u{E711}';
    pub const REFRESH: char = '\u{E72C}';
    pub const CHECK: char = '\u{E73E}';
    pub const DELETE: char = '\u{E74D}';
    pub const PLAY: char = '\u{E768}';
    pub const PAUSE: char = '\u{E769}';
    pub const WARNING: char = '\u{E7BA}';
    pub const CLOCK: char = '\u{E823}';
    pub const FOLDER: char = '\u{E838}';
    pub const UPLOAD: char = '\u{E898}';
    pub const DOCUMENT: char = '\u{E8A5}';
    pub const ERROR: char = '\u{EA39}';
    pub const SHIELD: char = '\u{EA18}';
}

fn icon_font() -> &'static str {
    static FONT: OnceLock<&'static str> = OnceLock::new();
    FONT.get_or_init(|| {
        let fonts = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
            .join("Fonts");
        if fonts.join("SegoeIcons.ttf").exists() {
            "Segoe Fluent Icons"
        } else {
            "Segoe MDL2 Assets"
        }
    })
}

/// A Segoe Fluent Icons glyph.
fn icon(c: char, size: f32, color: Hsla) -> Div {
    div()
        .flex_shrink_0()
        .font_family(icon_font())
        .text_size(px(size))
        .line_height(px(size))
        .text_color(color)
        .child(c.to_string())
}

/// `#AARRGGBB`, the notation of the WinUI theme resources.
fn argb(v: u32) -> Hsla {
    let a = (v >> 24) & 0xff;
    rgba(((v & 0x00ff_ffff) << 8) | a).into()
}

/// The accent colours WinUI uses: AccentFillColorDefault and AccentTextFillColorPrimary.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Accent {
    light_fill: u32,
    light_text: u32,
    dark_fill: u32,
    dark_text: u32,
}

impl Accent {
    /// Windows' default blue, also used by `--demo` so the pictures stay the same everywhere.
    const DEFAULT: Accent = Accent {
        light_fill: 0x005fb8,
        light_text: 0x003e92,
        dark_fill: 0x60cdff,
        dark_text: 0x99ebff,
    };

    /// From the palette Windows derives from the user's accent: Light3, Light2, Light1, Accent,
    /// Dark1, Dark2, Dark3. Light theme paints with Dark1/Dark2, dark theme with Light2/Light3.
    fn from_palette(p: [u32; 7]) -> Self {
        Accent {
            light_fill: p[4],
            light_text: p[5],
            dark_fill: p[1],
            dark_text: p[0],
        }
    }

    /// `theme.json` is written with the default blue; swap it for this accent.
    fn apply(&self, themes: &str) -> String {
        let d = Accent::DEFAULT;
        let pairs = [
            (d.light_fill, self.light_fill),
            (d.light_text, self.light_text),
            (d.dark_fill, self.dark_fill),
            (d.dark_text, self.dark_text),
        ];
        // Through placeholders: a new colour that equals another default must not be swapped
        // a second time.
        let mut out = themes.to_owned();
        for (i, (from, _)) in pairs.iter().enumerate() {
            out = out.replace(&format!("#{from:06x}"), &format!("#@accent{i}@"));
        }
        for (i, (_, to)) in pairs.iter().enumerate() {
            out = out.replace(&format!("#@accent{i}@"), &format!("#{to:06x}"));
        }
        out
    }
}

static ACCENT: OnceLock<Accent> = OnceLock::new();

fn accent() -> Accent {
    *ACCENT.get().unwrap_or(&Accent::DEFAULT)
}

/// The WinUI 3 theme resources the window paints with, by purpose.
#[derive(Clone, Copy)]
struct Fluent {
    dark: bool,
    text: Hsla,
    text2: Hsla,
    text3: Hsla,
    /// SolidBackgroundFillColorBase: what Mica falls back to.
    base: Hsla,
    card: Hsla,
    card_stroke: Hsla,
    layer: Hsla,
    subtle_hover: Hsla,
    subtle_press: Hsla,
    divider: Hsla,
    control: Hsla,
    control_stroke: Hsla,
    strong_stroke: Hsla,
    track: Hsla,
    accent: Hsla,
    on_accent: Hsla,
    success: Hsla,
    caution: Hsla,
    critical: Hsla,
    attention: Hsla,
    neutral: Hsla,
    success_bg: Hsla,
    caution_bg: Hsla,
    critical_bg: Hsla,
    attention_bg: Hsla,
    smoke: Hsla,
    dialog: Hsla,
    dialog_foot: Hsla,
    flyout: Hsla,
    flyout_stroke: Hsla,
}

impl Fluent {
    fn new(dark: bool) -> Self {
        let a = accent();
        if dark {
            Fluent {
                dark,
                text: argb(0xFFFFFFFF),
                text2: argb(0xC5FFFFFF),
                text3: argb(0x87FFFFFF),
                base: argb(0xFF202020),
                card: argb(0x0DFFFFFF),
                card_stroke: argb(0x19000000),
                layer: argb(0x4C3A3A3A),
                subtle_hover: argb(0x0FFFFFFF),
                subtle_press: argb(0x0AFFFFFF),
                divider: argb(0x15FFFFFF),
                control: argb(0x0FFFFFFF),
                control_stroke: argb(0x12FFFFFF),
                strong_stroke: argb(0x8BFFFFFF),
                track: argb(0x29FFFFFF),
                accent: argb(0xFF00_0000 | a.dark_fill),
                on_accent: argb(0xFF000000),
                success: argb(0xFF6CCB5F),
                caution: argb(0xFFFCE100),
                critical: argb(0xFFFF99A4),
                attention: argb(0xFF00_0000 | a.dark_fill),
                neutral: argb(0x8BFFFFFF),
                success_bg: argb(0xFF393D1B),
                caution_bg: argb(0xFF433519),
                critical_bg: argb(0xFF442726),
                attention_bg: argb(0x08FFFFFF),
                smoke: argb(0x4D000000),
                dialog: argb(0xFF2B2B2B),
                dialog_foot: argb(0xFF202020),
                flyout: argb(0xFF2C2C2C),
                flyout_stroke: argb(0x33000000),
            }
        } else {
            Fluent {
                dark,
                text: argb(0xE4000000),
                text2: argb(0x9E000000),
                text3: argb(0x72000000),
                base: argb(0xFFF3F3F3),
                card: argb(0xB3FFFFFF),
                card_stroke: argb(0x0F000000),
                layer: argb(0x80FFFFFF),
                subtle_hover: argb(0x09000000),
                subtle_press: argb(0x06000000),
                divider: argb(0x14000000),
                control: argb(0xB3FFFFFF),
                control_stroke: argb(0x0F000000),
                strong_stroke: argb(0x72000000),
                track: argb(0x24000000),
                accent: argb(0xFF00_0000 | a.light_fill),
                on_accent: argb(0xFFFFFFFF),
                success: argb(0xFF0F7B0F),
                caution: argb(0xFF9D5D00),
                critical: argb(0xFFC42B1C),
                attention: argb(0xFF00_0000 | a.light_fill),
                neutral: argb(0x72000000),
                success_bg: argb(0xFFDFF6DD),
                caution_bg: argb(0xFFFFF4CE),
                critical_bg: argb(0xFFFDE7E9),
                attention_bg: argb(0x80F6F6F6),
                smoke: argb(0x4D000000),
                dialog: argb(0xFFFFFFFF),
                dialog_foot: argb(0xFFF3F3F3),
                flyout: argb(0xFFF9F9F9),
                flyout_stroke: argb(0x0F000000),
            }
        }
    }

    /// The palette of the current theme: colours `theme.json` already defines (accent, states,
    /// flyouts, smoke) are taken from it, so there is one source for each.
    fn of(cx: &App) -> Self {
        let t = cx.theme();
        Fluent {
            accent: t.primary,
            on_accent: t.primary_foreground,
            success: t.success,
            caution: t.warning,
            critical: t.danger,
            attention: t.info,
            flyout: t.popover,
            smoke: t.overlay,
            ..Fluent::new(t.is_dark())
        }
    }
}

/// The Windows "direct entrance" curve, cubic-bezier(0, 0, 0, 1): x = s³, y = 3s² − 2s³.
fn fluent_ease(t: f32) -> f32 {
    let s = t.clamp(0.0, 1.0).cbrt();
    3.0 * s * s - 2.0 * s * s * s
}

fn shadow(y: f32, blur: f32, alpha: u32) -> BoxShadow {
    BoxShadow {
        color: argb(alpha << 24),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

// ---- type ramp -----------------------------------------------------------------------------

const DISPLAY: &str = "Segoe UI Variable Display";

fn caption(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(color)
        .child(text.into())
}

fn body(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(color)
        .child(text.into())
}

fn body_strong(text: impl Into<SharedString>, color: Hsla) -> Div {
    body(text, color).font_weight(FontWeight::SEMIBOLD)
}

fn subtitle(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .font_family(DISPLAY)
        .text_size(px(20.))
        .line_height(px(28.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .child(text.into())
}

// ---- state of one release --------------------------------------------------------------------

/// The groups of the list, in the order they are shown: what needs the user comes first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    Attention,
    Checking,
    Seeding,
    Waiting,
    Paused,
}

impl Group {
    const LIST: [Group; 5] = [
        Group::Attention,
        Group::Checking,
        Group::Seeding,
        Group::Waiting,
        Group::Paused,
    ];

    fn of(t: &TorrentRow) -> Group {
        match t.state {
            SeedState::Error => Group::Attention,
            SeedState::Seeding if trackers_broken(t) => Group::Attention,
            SeedState::Checking { .. } | SeedState::CheckWaiting | SeedState::Moving { .. } => {
                Group::Checking
            }
            SeedState::Seeding | SeedState::Downloading => Group::Seeding,
            SeedState::WaitingAdapter
            | SeedState::WaitingNetwork
            | SeedState::LoadWaiting
            | SeedState::Queued => Group::Waiting,
            SeedState::Paused | SeedState::Done => Group::Paused,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Group::Attention => "Needs attention",
            Group::Checking => "Checking files",
            Group::Seeding => "Seeding",
            Group::Waiting => "Waiting",
            Group::Paused => "Stopped",
        }
    }
}

/// Every tracker answered with an error: the tracker does not know us, nobody will come.
fn trackers_broken(t: &TorrentRow) -> bool {
    tracker_error(t).is_some()
}

/// When every tracker answered with an error: the first error.
fn tracker_error(t: &TorrentRow) -> Option<&str> {
    if t.trackers.is_empty() {
        return None;
    }
    t.trackers
        .iter()
        .map(|k| k.error.as_deref())
        .collect::<Option<Vec<_>>>()
        .and_then(|e| e.first().copied())
}

/// F5: only a tracker that says it does not know the torrent or the user points at the personal
/// key; a timeout or a DNS error does not.
fn tracker_refuses(error: &str) -> bool {
    let e = error.to_lowercase();
    [
        "not registered",
        "unregistered",
        "passkey",
        "not authorized",
        "unauthorized",
        "forbidden",
        // Some trackers return error messages in Russian.
        "не зарегистрирован",
        "ключ",
    ]
    .iter()
    .any(|w| e.contains(w))
}

/// Why a torrent stands, in the words of the main window's list (issue #39).
fn stop_word(t: &TorrentRow) -> &'static str {
    use bolttorrent_core::PauseReason as P;
    match t.pause_reason {
        Some(P::Ratio) => "Limit reached",
        Some(P::DiskGuard) => "Low disk space",
        Some(P::Session) => "Session paused",
        _ if t.found_part.is_some() => "Not all files",
        _ if t.paused_with_all => "All paused",
        _ => "Paused",
    }
}

struct Status {
    glyph: char,
    color: Hsla,
    label: String,
}

fn status_of(f: &Fluent, t: &TorrentRow) -> Status {
    let (glyph, color, label) = match &t.state {
        SeedState::Seeding if trackers_broken(t) => (
            glyph::WARNING,
            f.caution,
            "Tracker is not responding".to_owned(),
        ),
        SeedState::Seeding => (glyph::UPLOAD, f.success, "Seeding".to_owned()),
        SeedState::Downloading => (glyph::CLOCK, f.attention, "Downloading".to_owned()),
        SeedState::Queued => (glyph::CLOCK, f.caution, "Queued".to_owned()),
        SeedState::Checking { fraction } => (
            glyph::REFRESH,
            f.attention,
            format!("Checking files · {}", fmt::percent(*fraction)),
        ),
        SeedState::CheckWaiting => (glyph::CLOCK, f.neutral, "Waiting for check".to_owned()),
        SeedState::Moving { fraction } => (
            glyph::REFRESH,
            f.attention,
            format!("Moving files · {}", fmt::percent(*fraction)),
        ),
        SeedState::Error => (glyph::ERROR, f.critical, "Seeding error".to_owned()),
        SeedState::Paused | SeedState::Done => {
            (glyph::PAUSE, f.neutral, stop_word(t).to_owned())
        }
        SeedState::WaitingAdapter => (glyph::CLOCK, f.caution, "Waiting for adapter".to_owned()),
        SeedState::WaitingNetwork => (glyph::CLOCK, f.caution, "Waiting for Intake".to_owned()),
        SeedState::LoadWaiting => (glyph::CLOCK, f.neutral, "Waiting to load".to_owned()),
    };
    Status {
        glyph,
        color,
        label,
    }
}

fn peers_text(n: u32) -> String {
    match n {
        0 => "Waiting for peers".to_owned(),
        n => format!("{n} {}", fmt::plural(n as u64, "peer", "peers")),
    }
}

fn uploaded_text(t: &TorrentRow) -> String {
    if t.uploaded_bytes == 0 {
        return "Nothing uploaded yet".to_owned();
    }
    match fmt::copies(t.uploaded_bytes, t.total_bytes) {
        Some(c) => format!("Uploaded {} · {c}", fmt::bytes(t.uploaded_bytes)),
        None => format!("Uploaded {}", fmt::bytes(t.uploaded_bytes)),
    }
}

/// The second line of a row: what is going on with this release, in one line.
fn row_line(t: &TorrentRow) -> String {
    match &t.state {
        SeedState::Seeding if trackers_broken(t) => {
            format!(
                "Tracker is not responding: {}",
                tracker_error(t).unwrap_or_default()
            )
        }
        SeedState::Seeding => format!("{} · {}", peers_text(t.peers_connected), uploaded_text(t)),
        SeedState::Checking { .. } if t.kind == bolttorrent_core::Kind::Intake => {
            format!("Checking existing files · {}", fmt::bytes(t.selected_bytes))
        }
        SeedState::Checking { .. } => format!(
            "Verifying file hashes · {} · read-only",
            fmt::bytes(t.total_bytes)
        ),
        SeedState::CheckWaiting => "Waiting for its check · a few at a time".to_owned(),
        SeedState::Moving { .. } => {
            format!("Moving to another folder · {}", fmt::bytes(t.selected_bytes))
        }
        SeedState::Error => t.error.clone().unwrap_or_else(|| "Error".to_owned()),
        SeedState::Paused | SeedState::Done => {
            format!("{} · {}", stop_word(t), uploaded_text(t))
        }
        SeedState::WaitingAdapter => format!("Waiting for adapter · {}", uploaded_text(t)),
        SeedState::WaitingNetwork => "Waiting for the Intake session".to_owned(),
        SeedState::LoadWaiting => "Waiting to load · the list loads in steps".to_owned(),
        SeedState::Downloading => {
            let here = format!(
                "{} of {}",
                fmt::bytes(t.progress_bytes),
                fmt::bytes(t.selected_bytes)
            );
            // Issue #32: its files on the disk are not checked yet.
            match t.rest {
                Some(rest) => match rest.fraction {
                    Some(f) => format!("{here} · checking files, {}", fmt::percent(f)),
                    None => format!("{here} · {} waiting for check", fmt::bytes(rest.bytes)),
                },
                None => here,
            }
        }
        SeedState::Queued => "Queued".to_owned(),
    }
}

/// Release names and paths have no spaces; let lines break after dots, dashes and backslashes
/// (a zero-width space is a break opportunity) instead of in the middle of a word.
fn breakable(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        out.push(c);
        if matches!(c, '.' | '\\' | '-' | '_') {
            out.push('\u{200B}');
        }
    }
    out
}

/// How long a history of one-second samples covers: "40 s", "10 min".
fn graph_span(samples: usize) -> String {
    match samples {
        0..=59 => format!("{samples} s"),
        n => format!("{} min", n / 60),
    }
}

fn short_hash(h: &str) -> String {
    if h.len() > 20 {
        format!("{}…{}", &h[..10], &h[h.len() - 6..])
    } else {
        h.to_owned()
    }
}

/// Averages `values` down to at most `n` points, so a 600-sample history draws as a calm line.
fn bucket(values: &[u64], n: usize) -> Vec<f32> {
    if values.len() <= n || n == 0 {
        return values.iter().map(|&v| v as f32).collect();
    }
    let size = values.len() as f32 / n as f32;
    (0..n)
        .map(|i| {
            let a = (i as f32 * size) as usize;
            let b = (((i + 1) as f32 * size) as usize).clamp(a + 1, values.len());
            values[a..b].iter().sum::<u64>() as f32 / (b - a) as f32
        })
        .collect()
}

// ---- drawing helpers -------------------------------------------------------------------------

/// Area graph with a gradient under the line, WinUI style: accent stroke, fading fill.
fn area_graph(values: Vec<f32>, color: Hsla, height: f32) -> impl IntoElement {
    let max = values
        .iter()
        .cloned()
        .fold(0.0f32, f32::max)
        .max(64.0 * 1024.0)
        * 1.15;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if values.len() < 2 {
                return;
            }
            let n = values.len() - 1;
            let (x0, y0) = (bounds.origin.x, bounds.origin.y);
            let (w, h) = (bounds.size.width, bounds.size.height);
            let at = |i: usize, v: f32| {
                point(
                    x0 + w * (i as f32 / n as f32),
                    y0 + h - px(1.) - (h - px(2.)) * (v / max).clamp(0.0, 1.0),
                )
            };
            let mut fill = PathBuilder::fill();
            fill.move_to(point(x0, y0 + h));
            for (i, &v) in values.iter().enumerate() {
                fill.line_to(at(i, v));
            }
            fill.line_to(point(x0 + w, y0 + h));
            fill.close();
            if let Ok(p) = fill.build() {
                window.paint_path(
                    p,
                    linear_gradient(
                        180.,
                        linear_color_stop(color.opacity(0.30), 0.),
                        linear_color_stop(color.opacity(0.0), 1.),
                    ),
                );
            }
            let mut line = PathBuilder::stroke(px(1.5));
            line.move_to(at(0, values[0]));
            for (i, &v) in values.iter().enumerate().skip(1) {
                line.line_to(at(i, v));
            }
            if let Ok(p) = line.build() {
                window.paint_path(p, color);
            }
        },
    )
    .w_full()
    .h(px(height))
}

/// WinUI ProgressBar: 4 px track (the visible bar is 3 px in WinUI; 4 reads better at 100 %).
fn progress(f: &Fluent, fraction: f32, color: Hsla) -> Div {
    div().h(px(4.)).w_full().rounded_full().bg(f.track).child(
        div()
            .h_full()
            .w(relative(fraction.clamp(0.0, 1.0)))
            .rounded_full()
            .bg(color),
    )
}

/// A card: the in-page container of WinUI (CardBackgroundFillColorDefault + CardStroke).
fn card(f: &Fluent) -> Div {
    div()
        .rounded(px(8.))
        .border_1()
        .border_color(f.card_stroke)
        .bg(f.card)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Severity {
    Info,
    Success,
    Caution,
    Critical,
}

/// WinUI InfoBar: tinted strip, a filled round icon, bold title, message.
fn info_bar(
    f: &Fluent,
    sev: Severity,
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
) -> Div {
    let (color, bg, mark) = match sev {
        Severity::Info => (f.attention, f.attention_bg, None),
        Severity::Success => (f.success, f.success_bg, Some(glyph::CHECK)),
        Severity::Caution => (f.caution, f.caution_bg, None),
        Severity::Critical => (f.critical, f.critical_bg, Some(glyph::CLOSE)),
    };
    let inner = match (sev, mark) {
        (_, Some(g)) => icon(g, 9., f.on_accent),
        (Severity::Info, None) => div()
            .text_size(px(11.))
            .line_height(px(11.))
            .font_weight(FontWeight::BOLD)
            .text_color(f.on_accent)
            .child("i"),
        _ => div()
            .text_size(px(11.))
            .line_height(px(11.))
            .font_weight(FontWeight::BOLD)
            .text_color(f.on_accent)
            .child("!"),
    };
    h_flex()
        .gap_3()
        .items_start()
        .px_4()
        .py_3()
        .rounded(px(4.))
        .border_1()
        .border_color(f.card_stroke)
        .bg(bg)
        .child(
            div()
                .mt(px(2.))
                .size(px(16.))
                .flex_shrink_0()
                .rounded_full()
                .bg(color)
                .flex()
                .items_center()
                .justify_center()
                .child(inner),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(body_strong(title, f.text))
                .child(body(message, f.text)),
        )
}

/// A button with a Fluent glyph before its label.
fn button(id: impl Into<ElementId>, g: char, label: &str) -> Button {
    Button::new(id)
        .accessibility_label(label.to_owned())
        .child(
            div()
                .font_family(icon_font())
                .text_size(px(14.))
                .line_height(px(14.))
                .child(g.to_string()),
        )
        .child(label.to_owned())
}

/// The app's mark: an upload arrow on the accent, the tile of the title bar and the empty state.
fn app_mark(f: &Fluent, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px((size * 0.25).max(3.)))
        .bg(f.accent)
        .child(icon(glyph::UPLOAD, size * 0.6, f.on_accent))
}

/// "label  value" line of the details pane.
fn property(f: &Fluent, key: &str, value: impl IntoElement) -> Div {
    h_flex()
        .gap_3()
        .items_start()
        .py_1()
        .child(
            div()
                .w(px(108.))
                .flex_shrink_0()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(f.text2)
                .child(key.to_owned()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(f.text)
                .child(value),
        )
}

// ---- the view ------------------------------------------------------------------------------

pub struct AppView {
    engine: Engine,
    /// `--demo`: the shown data is made up and never replaced by the engine's.
    demo: bool,
    /// The window has the Mica backdrop: the root stays transparent so it shows through.
    mica: bool,
    snap: Arc<Snapshot>,
    /// The release whose details are open (info hash).
    selected: Option<String>,
    add: Option<AddPanel>,
    toast: Option<Toast>,
    confirm_remove: Option<String>,
    history: History,
    /// When the adapter was found missing (for "Adapter offline for 3 min").
    down_since: Option<Instant>,
    /// The notice the user closed: it stays closed until the engine says something new.
    notice_closed: Option<String>,
    focus: FocusHandle,
    /// Bumped when the selection changes / a dialog opens / a toast appears, so that entrance
    /// animation (and only that one) runs again.
    pane_anim: usize,
    dialog_anim: usize,
    toast_anim: usize,
}

#[derive(Default)]
pub struct AddPanel {
    pub torrent: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub result: Option<Result<Analysis, String>>,
    pub busy: bool,
}

struct Toast {
    text: String,
    error: bool,
    shown: Instant,
}

/// Upload speed sampled once a second, for the graphs.
#[derive(Default)]
pub struct History {
    pub total: VecDeque<u64>,
    pub per: HashMap<String, VecDeque<u64>>,
    last: Option<Instant>,
}

impl History {
    fn sample(&mut self, snap: &Snapshot) {
        if self
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_millis(950))
        {
            return;
        }
        self.last = Some(Instant::now());
        push_capped(&mut self.total, snap.total_up_speed_bps, HISTORY);
        self.per
            .retain(|h, _| snap.torrents.iter().any(|t| &t.info_hash == h));
        for t in &snap.torrents {
            push_capped(
                self.per.entry(t.info_hash.clone()).or_default(),
                t.up_speed_bps,
                HISTORY,
            );
        }
    }

    fn of(&self, hash: &str, last: usize) -> Vec<u64> {
        self.per
            .get(hash)
            .map(|q| {
                q.iter()
                    .skip(q.len().saturating_sub(last))
                    .copied()
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn push_capped(q: &mut VecDeque<u64>, v: u64, cap: usize) {
    q.push_back(v);
    while q.len() > cap {
        q.pop_front();
    }
}

impl AppView {
    pub fn new(engine: Engine, demo: Option<&str>, mica: bool, cx: &mut Context<Self>) -> Self {
        let snap = match demo {
            Some(kind) => Arc::new(crate::demo::snapshot(kind)),
            None => engine.snapshot(),
        };
        // Poll the engine twice a second; the engine publishes at the same pace.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let selected = match demo {
            Some("error") => snap
                .torrents
                .iter()
                .find(|t| t.state == SeedState::Error)
                .map(|t| t.info_hash.clone()),
            Some("details") => snap
                .torrents
                .iter()
                .find(|t| t.state == SeedState::Seeding)
                .map(|t| t.info_hash.clone()),
            _ => None,
        };
        let confirm_remove = match demo {
            Some("remove") => snap.torrents.first().map(|t| t.info_hash.clone()),
            _ => None,
        };
        let mut history = History::default();
        let mut down_since = None;
        if let Some(kind) = demo {
            let (total, per) = crate::demo::history(kind, &snap);
            history.total = total.into();
            history.per = per.into_iter().map(|(k, v)| (k, v.into())).collect();
            if kind == "down" {
                down_since = Instant::now().checked_sub(Duration::from_secs(125));
            }
        } else if !snap.link.is_up() && !snap.link.is_starting() {
            down_since = Some(Instant::now());
        }
        Self {
            engine,
            demo: demo.is_some(),
            mica,
            snap,
            selected,
            add: if demo == Some("add") {
                Some(crate::demo::add_panel())
            } else {
                None
            },
            toast: None,
            confirm_remove,
            history,
            down_since,
            notice_closed: None,
            focus: cx.focus_handle(),
            pane_anim: 0,
            dialog_anim: 0,
            toast_anim: 0,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            // Nothing changes in a demo, but the screenshot script resizes the hidden window
            // after its first frame: draw again so the picture has the final size.
            cx.notify();
            return;
        }
        let snap = self.engine.snapshot();
        let mut changed = !Arc::ptr_eq(&snap, &self.snap);
        self.snap = snap;
        if self.snap.notice.is_none() {
            self.notice_closed = None;
        }
        self.history.sample(&self.snap);
        let down = !self.snap.link.is_up() && !self.snap.link.is_starting();
        match (!down, self.down_since) {
            (false, None) => {
                self.down_since = Some(Instant::now());
                changed = true;
            }
            (true, Some(_)) => {
                self.down_since = None;
                changed = true;
            }
            // The adapter downtime counter moves on its own.
            (false, Some(_)) => changed = true,
            _ => {}
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|t| t.shown.elapsed() > Duration::from_secs(7))
        {
            self.toast = None;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn show_toast(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.toast_anim += 1;
        self.toast = Some(Toast {
            text: text.into(),
            error,
            shown: Instant::now(),
        });
        cx.notify();
    }

    fn select(&mut self, hash: Option<String>, cx: &mut Context<Self>) {
        if self.selected != hash {
            self.pane_anim += 1;
            self.selected = hash;
            cx.notify();
        }
    }

    fn current(&self) -> Option<&TorrentRow> {
        let h = self.selected.as_ref()?;
        self.snap.torrents.iter().find(|t| &t.info_hash == h)
    }

    // ---- add dialog --------------------------------------------------------------------

    fn open_add(&mut self, cx: &mut Context<Self>) {
        self.dialog_anim += 1;
        self.add = Some(AddPanel::default());
        cx.notify();
    }

    fn pick(&mut self, directories: bool, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: Some(if directories {
                "Choose the folder to seed".into()
            } else {
                "Choose a .torrent file".into()
            }),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(add) = this.add.as_mut() {
                    if directories {
                        add.folder = Some(path);
                    } else {
                        add.torrent = Some(path);
                    }
                }
                this.recheck_add(cx);
            });
        })
        .detach();
    }

    /// Looks at the chosen files (sizes only, no hashing) and shows the verdict.
    fn recheck_add(&mut self, cx: &mut Context<Self>) {
        if let Some(add) = self.add.as_mut() {
            add.result = match (&add.torrent, &add.folder) {
                (Some(t), Some(f)) => Some(
                    std::fs::read(t)
                        .map_err(|e| format!("Could not read {}: {e}", t.display()))
                        .and_then(|bytes| analyze(&bytes, f).map_err(|e| format!("{e:#}")))
                        .and_then(|a| match a.problem() {
                            None => Ok(a),
                            Some(p) => Err(p),
                        }),
                ),
                _ => None,
            };
        }
        cx.notify();
    }

    fn confirm_add(&mut self, cx: &mut Context<Self>) {
        let Some(add) = self.add.as_mut() else { return };
        let (Some(t), Some(f)) = (add.torrent.clone(), add.folder.clone()) else {
            return;
        };
        if add.busy {
            return;
        }
        add.busy = true;
        cx.notify();
        let fut = self.engine.add(t, f);
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(a) => {
                    this.add = None;
                    this.select(Some(a.info_hash.clone()), cx);
                    this.show_toast(format!("Added \"{}\". Checking files", a.name), false, cx);
                }
                Err(e) => {
                    if let Some(add) = this.add.as_mut() {
                        add.busy = false;
                        add.result = Some(Err(format!("{e:#}")));
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ---- release actions ---------------------------------------------------------------

    fn run_action<F>(&mut self, ok_text: String, fut: F, cx: &mut Context<Self>)
    where
        F: std::future::Future<Output = anyhow::Result<()>> + Send + 'static,
    {
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(()) => {
                    if !ok_text.is_empty() {
                        this.show_toast(ok_text, false, cx)
                    }
                }
                Err(e) => this.show_toast(format!("{e:#}"), true, cx),
            });
        })
        .detach();
    }

    fn recheck(&mut self, hash: String, cx: &mut Context<Self>) {
        let fut = self.engine.recheck(&hash);
        self.run_action(String::new(), fut, cx);
    }

    fn set_paused(&mut self, hash: String, paused: bool, cx: &mut Context<Self>) {
        let fut = self.engine.set_paused(&hash, paused);
        self.run_action(String::new(), fut, cx);
    }

    fn ask_remove(&mut self, hash: String, cx: &mut Context<Self>) {
        self.dialog_anim += 1;
        self.confirm_remove = Some(hash);
        cx.notify();
    }

    fn close_top(&mut self, cx: &mut Context<Self>) {
        if self.confirm_remove.take().is_some() {
        } else if self.add.as_ref().is_some_and(|a| !a.busy) {
            self.add = None;
        } else if self.selected.is_some() {
            self.selected = None;
        } else {
            return;
        }
        cx.notify();
    }

    // ---- title bar -----------------------------------------------------------------------

    fn title_bar(&self, f: &Fluent) -> impl IntoElement {
        TitleBar::new().bg(transparent_black()).child(
            h_flex()
                .gap_3()
                .items_center()
                .child(app_mark(f, 16.))
                .child(caption("BoltTorrent", f.text))
                .child(caption("Seed your own files", f.text3)),
        )
    }

    // ---- protection card ---------------------------------------------------------------------

    fn metric(f: &Fluent, label: &str, value: String) -> Div {
        let (n, unit) = fmt::split_unit(&value);
        v_flex()
            .gap_0p5()
            .child(caption(label.to_owned(), f.text2))
            .child(
                h_flex()
                    .items_baseline()
                    .gap_1()
                    .child(
                        div()
                            .font_family(DISPLAY)
                            .text_size(px(28.))
                            .line_height(px(36.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(f.text)
                            .child(n),
                    )
                    .child(body(unit, f.text2)),
            )
    }

    fn status_card(&self, f: &Fluent) -> impl IntoElement {
        let snap = &self.snap;
        let air = snap.torrents.iter().filter(|t| t.kind == Kind::Air);
        let uploaded: u64 = air.clone().map(|t| t.uploaded_bytes).sum();
        let peers: u32 = air.clone().map(|t| t.peers_connected).sum();
        let up_bps = air.map(|t| t.up_speed_bps).sum();
        // `calm`: nothing is wrong (seeding, or still starting); the card is not red.
        let (calm, color, bg, mark, title, text, metrics) = match &snap.link {
            Link::Up { adapter, listen } => {
                let port = listen
                    .map(|l| format!(" · port {}", l.port()))
                    .unwrap_or_default();
                (
                    true,
                    f.success,
                    f.card,
                    glyph::SHIELD,
                    format!("Air uses {}", adapter.name),
                    format!(
                        "{}{port}. The kill switch closes Air connections if the adapter goes offline.",
                        adapter.addresses()
                    ),
                    vec![
                        Self::metric(f, "Current speed", fmt::speed(up_bps)),
                        Self::metric(f, "Total uploaded", fmt::bytes(uploaded)),
                        Self::metric(f, "Peers", peers.to_string()),
                    ],
                )
            }
            Link::Starting { .. } => (
                true,
                f.attention,
                f.card,
                glyph::SHIELD,
                "Starting…".to_owned(),
                "Checking the adapter and starting the session through it.".to_owned(),
                Vec::new(),
            ),
            Link::Waiting { reason } => (
                false,
                f.critical,
                f.critical_bg,
                glyph::WARNING,
                "Air offline".to_owned(),
                format!(
                    "{}. Air seeding resumes when the adapter is available.",
                    capitalize(reason)
                ),
                vec![
                    Self::metric(
                        f,
                        "Offline for",
                        fmt::span(self.down_since.map(|t| t.elapsed().as_secs()).unwrap_or(0)),
                    ),
                    Self::metric(f, "Current speed", fmt::speed(0)),
                ],
            ),
        };
        let intake = match &snap.intake_link {
            IntakeLink::Up {
                listen_port: Some(port),
            } => format!("Intake online · port {port}"),
            IntakeLink::Up { listen_port: None } => "Intake online".to_owned(),
            IntakeLink::Starting { reason } | IntakeLink::Error { reason } => reason.clone(),
        };

        let total: Vec<u64> = self.history.total.iter().copied().collect();
        let graph = v_flex()
            .gap_1()
            .child(area_graph(
                bucket(&total, 150),
                if calm { f.accent } else { f.critical },
                72.,
            ))
            .child(
                h_flex()
                    .justify_between()
                    .child(caption(format!("{} ago", graph_span(total.len())), f.text3))
                    .child(caption("now", f.text3)),
            );

        div()
            .rounded(px(8.))
            .border_1()
            .border_color(if calm {
                f.card_stroke
            } else {
                f.critical.opacity(0.45)
            })
            .bg(bg)
            .p_5()
            .child(
                v_flex()
                    .gap_4()
                    .child(
                        h_flex()
                            .gap_4()
                            .items_start()
                            .child(
                                div()
                                    .relative()
                                    .size(px(44.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(color.opacity(if f.dark { 0.18 } else { 0.12 }))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon(mark, 22., color))
                                    .when(snap.link.is_up(), |this| {
                                        this.child(
                                            div()
                                                .absolute()
                                                .right(px(-2.))
                                                .bottom(px(-2.))
                                                .size(px(18.))
                                                .rounded_full()
                                                .border_2()
                                                .border_color(f.base)
                                                .bg(color)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(icon(glyph::CHECK, 9., f.on_accent)),
                                        )
                                    }),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(subtitle(title, if calm { f.text } else { f.critical }))
                                    .child(body(text, f.text2))
                                    .child(body(intake, f.text2)),
                            )
                            .when(
                                !metrics.is_empty() && (!snap.torrents.is_empty() || !calm),
                                |this| {
                                    this.child(h_flex().gap_8().flex_shrink_0().children(metrics))
                                },
                            ),
                    )
                    .when(
                        !snap.torrents.is_empty() && !snap.link.is_starting(),
                        |this| this.child(graph),
                    ),
            )
    }

    // ---- list ----------------------------------------------------------------------------------

    fn list_header(&self, f: &Fluent, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = &self.snap;
        let n = snap.torrents.len();
        let count = |g: Group| snap.torrents.iter().filter(|t| Group::of(t) == g).count();
        let mut parts = vec![format!(
            "{n} {}",
            fmt::plural(n as u64, "torrent", "torrents")
        )];
        if count(Group::Seeding) > 0 {
            parts.push(format!("{} seeding", count(Group::Seeding)));
        }
        if count(Group::Attention) > 0 {
            parts.push(format!("{} to review", count(Group::Attention)));
        }
        h_flex()
            .gap_4()
            .items_end()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(subtitle("Torrents", f.text))
                    .when(n > 0, |this| {
                        this.child(caption(parts.join(" · "), f.text2))
                    }),
            )
            .child(
                button("add", glyph::ADD, "Add torrent")
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.open_add(cx))),
            )
    }

    fn row(&self, f: &Fluent, t: &TorrentRow, first: bool, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected.as_deref() == Some(t.info_hash.as_str());
        let st = status_of(f, t);
        let hash = t.info_hash.clone();
        let line_color = match Group::of(t) {
            Group::Attention if t.state == SeedState::Error => f.critical,
            Group::Attention => f.caution,
            _ => f.text2,
        };

        let mut middle = v_flex().flex_1().min_w_0().gap_0p5().child(
            div()
                .truncate()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(f.text)
                .child(t.name.clone()),
        );
        if let SeedState::Checking { fraction } = t.state {
            middle = middle.child(
                div()
                    .py_1()
                    .max_w(px(360.))
                    .child(progress(f, fraction, f.accent)),
            );
        }
        middle = middle.child(caption(row_line(t), line_color).truncate());

        let right: AnyElement = match &t.state {
            SeedState::Seeding if trackers_broken(t) && t.up_speed_bps == 0 => {
                div().into_any_element()
            }
            SeedState::Seeding => {
                let hist = self.history.of(&t.info_hash, ROW_HISTORY);
                let busy = hist.iter().any(|&v| v > 0);
                h_flex()
                    .gap_4()
                    .items_center()
                    .flex_shrink_0()
                    .when(busy, |this| {
                        this.child(div().w(px(96.)).child(area_graph(
                            bucket(&hist, 40),
                            f.accent,
                            28.,
                        )))
                    })
                    .child(
                        div()
                            .w(px(84.))
                            .text_right()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if t.up_speed_bps > 0 { f.text } else { f.text3 })
                            .child(if t.up_speed_bps > 0 {
                                fmt::speed(t.up_speed_bps)
                            } else {
                                "—".to_owned()
                            }),
                    )
                    .into_any_element()
            }
            SeedState::Error => {
                let h = hash.clone();
                button(
                    SharedString::from(format!("re-{hash}")),
                    glyph::REFRESH,
                    "Recheck files",
                )
                .on_click(cx.listener(move |this, _, _, cx| this.recheck(h.clone(), cx)))
                .into_any_element()
            }
            SeedState::Paused | SeedState::Done => {
                let h = hash.clone();
                button(
                    SharedString::from(format!("go-{hash}")),
                    glyph::PLAY,
                    "Resume",
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_paused(h.clone(), false, cx)))
                .into_any_element()
            }
            SeedState::Checking { fraction } | SeedState::Moving { fraction } => body(fmt::percent(*fraction), f.text2)
                .flex_shrink_0()
                .into_any_element(),
            SeedState::WaitingAdapter
            | SeedState::WaitingNetwork
            | SeedState::Downloading
            | SeedState::CheckWaiting
            | SeedState::LoadWaiting
            | SeedState::Queued => div().into_any_element(),
        };

        let (hover, press, accent) = (f.subtle_hover, f.subtle_press, f.accent);
        let serial = self.pane_anim;
        let weak = cx.entity().downgrade();
        let menu_hash = hash.clone();
        let paused = matches!(t.state, SeedState::Paused | SeedState::Done);
        let folder = t.folder.clone();
        h_flex()
            .id(SharedString::from(format!("row-{hash}")))
            .relative()
            .min_h(px(64.))
            .px_4()
            .py_2p5()
            .gap_3()
            .items_center()
            .when(!first, |this| this.border_t_1().border_color(f.divider))
            .when(selected, |this| this.bg(hover))
            .when(!selected, |this| this.hover(move |s| s.bg(hover)))
            .active(move |s| s.bg(press))
            .when(selected, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(1.))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .w(px(3.))
                                .h(px(16.))
                                .rounded_full()
                                .bg(accent)
                                .with_animation(
                                    SharedString::from(format!("pill-{hash}-{serial}")),
                                    Animation::new(Duration::from_millis(167))
                                        .with_easing(fluent_ease),
                                    |this, t| this.h(px(4. + 12. * t)),
                                ),
                        ),
                )
            })
            .child(icon(st.glyph, 16., st.color))
            .child(middle)
            .child(right)
            .on_click(cx.listener(move |this, _, _, cx| this.select(Some(hash.clone()), cx)))
            .context_menu(move |menu, _, _| {
                let (w1, w2, w3, w4) = (weak.clone(), weak.clone(), weak.clone(), weak.clone());
                let (h1, h2, h3) = (menu_hash.clone(), menu_hash.clone(), menu_hash.clone());
                let dir = folder.clone();
                menu.item(
                    PopupMenuItem::new(if paused { "Resume" } else { "Pause" }).on_click(
                        move |_, _, cx| {
                            let h = h1.clone();
                            let _ = w1.update(cx, |this, cx| this.set_paused(h, !paused, cx));
                        },
                    ),
                )
                .item(
                    PopupMenuItem::new("Recheck files").on_click(move |_, _, cx| {
                        let h = h2.clone();
                        let _ = w2.update(cx, |this, cx| this.recheck(h, cx));
                    }),
                )
                .item(PopupMenuItem::new("Open folder").on_click(move |_, _, cx| {
                    let _ = w3.update(cx, |_, cx| cx.reveal_path(&dir));
                }))
                .separator()
                .item(
                    PopupMenuItem::new("Remove from list…")
                        .danger()
                        .on_click(move |_, _, cx| {
                            let h = h3.clone();
                            let _ = w4.update(cx, |this, cx| this.ask_remove(h, cx));
                        }),
                )
            })
            .into_any_element()
    }

    fn groups(&self, f: &Fluent, cx: &mut Context<Self>) -> Div {
        let mut out = v_flex().gap_5();
        for g in Group::LIST {
            let rows: Vec<&TorrentRow> = self
                .snap
                .torrents
                .iter()
                .filter(|t| Group::of(t) == g)
                .collect();
            if rows.is_empty() {
                continue;
            }
            let mut list = card(f).overflow_hidden();
            for (i, t) in rows.iter().enumerate() {
                list = list.child(self.row(f, t, i == 0, cx));
            }
            out = out.child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_baseline()
                            .child(body_strong(g.label(), f.text))
                            .child(caption(rows.len().to_string(), f.text3)),
                    )
                    .child(list),
            );
        }
        out
    }

    fn empty_state(&self, f: &Fluent, cx: &mut Context<Self>) -> impl IntoElement {
        card(f).py_12().px_8().child(
            v_flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .size(px(64.))
                        .rounded_full()
                        .bg(f.subtle_hover)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(glyph::UPLOAD, 28., f.text2)),
                )
                .child(subtitle("No torrents yet", f.text))
                .child(
                    body(
                        "Add the .torrent file from your forum topic and select the folder with the original files. \
                         You can also drop the .torrent file here. BoltTorrent verifies the file hashes and starts seeding. \
                         This window only seeds torrents.",
                        f.text2,
                    )
                    .max_w(px(520.))
                    .text_center(),
                )
                .child(
                    div().pt_2().child(
                        button("add-empty", glyph::ADD, "Add torrent")
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| this.open_add(cx))),
                    ),
                ),
        )
    }

    fn page(&self, f: &Fluent, cx: &mut Context<Self>) -> impl IntoElement {
        let notice = self
            .snap
            .notice
            .clone()
            .filter(|n| self.notice_closed.as_ref() != Some(n));
        let body: AnyElement = if self.snap.torrents.is_empty() {
            self.empty_state(f, cx).into_any_element()
        } else {
            self.groups(f, cx).into_any_element()
        };
        div()
            .id("page")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .gap_5()
                    .px_6()
                    .pt_2()
                    .pb_8()
                    .child(self.status_card(f))
                    .when_some(notice, |this, text| {
                        let closed = text.clone();
                        this.child(
                            info_bar(f, Severity::Info, "Incoming port changed", text).child(
                                Button::new("notice-close")
                                    .ghost()
                                    .compact()
                                    .accessibility_label("Close")
                                    .child(icon(glyph::CLOSE, 12., f.text2))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.notice_closed = Some(closed.clone());
                                        cx.notify();
                                    })),
                            ),
                        )
                    })
                    .child(self.list_header(f, cx))
                    .child(body),
            )
    }

    // ---- details pane ------------------------------------------------------------------------

    fn section(f: &Fluent, title: &str) -> Div {
        div().pt_2().child(body_strong(title.to_owned(), f.text))
    }

    fn peers_view(f: &Fluent, t: &TorrentRow) -> Div {
        let mut list = v_flex().gap_2();
        if t.peers.is_empty() {
            return list.child(body("No peers connected.", f.text2));
        }
        for p in t.peers.iter().take(8) {
            list = list.child(Self::peer_row(f, p));
        }
        let shown = t.peers.len().min(8);
        let rest = (t.peers_connected as usize).max(t.peers.len()) - shown;
        if rest > 0 {
            list = list.child(caption(format!("and {rest} more"), f.text3));
        }
        list
    }

    fn peer_row(f: &Fluent, p: &PeerRow) -> Div {
        h_flex()
            .gap_3()
            .items_center()
            .child(div().flex_1().child(match p.progress {
                Some(v) => progress(f, v, if v >= 1.0 { f.success } else { f.accent }),
                None => progress(f, 0.0, f.accent),
            }))
            .child(
                caption(
                    match p.progress {
                        Some(v) if v >= 1.0 => "Complete".to_owned(),
                        Some(v) => fmt::percent(v),
                        None => "—".to_owned(),
                    },
                    f.text2,
                )
                .w(px(56.))
                .text_right(),
            )
            .child(
                caption(
                    if p.up_bps > 0 {
                        fmt::speed(p.up_bps)
                    } else {
                        "—".to_owned()
                    },
                    f.text,
                )
                .w(px(72.))
                .text_right(),
            )
    }

    fn trackers_view(f: &Fluent, t: &TorrentRow) -> Div {
        let mut list = v_flex().gap_3();
        if t.trackers.is_empty() {
            return list.child(body(
                if t.state == SeedState::Seeding {
                    "The .torrent file has no trackers."
                } else {
                    "BoltTorrent contacts trackers only while the torrent is running."
                },
                f.text2,
            ));
        }
        for k in &t.trackers {
            let (dot, text, color) = match (&k.error, k.last_ok_secs, k.contacted) {
                (Some(e), _, _) => (f.critical, format!("Error: {e}"), f.critical),
                (None, Some(s), _) => (
                    f.success,
                    match k.next_announce_secs {
                        Some(n) => {
                            format!("Replied {} · next announce {}", fmt::ago(s), fmt::until(n))
                        }
                        None => format!("Replied {}", fmt::ago(s)),
                    },
                    f.text2,
                ),
                (None, None, true) => (f.neutral, "Waiting for reply…".to_owned(), f.text2),
                (None, None, false) => (f.neutral, "Not contacted yet".to_owned(), f.text2),
            };
            let swarm = match (k.seeders, k.leechers) {
                (Some(s), Some(l)) => Some(format!(
                    "{s} {} · {l} {}",
                    fmt::plural(s as u64, "seeder", "seeders"),
                    fmt::plural(l as u64, "leecher", "leechers")
                )),
                _ => None,
            };
            list = list.child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .mt(px(6.))
                            .size(px(8.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(dot),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(body(k.host.clone(), f.text).font_weight(FontWeight::MEDIUM))
                            .child(caption(text, color))
                            .children(swarm.map(|s| caption(s, f.text3))),
                    ),
            );
        }
        list
    }

    fn details(&self, f: &Fluent, t: &TorrentRow, cx: &mut Context<Self>) -> AnyElement {
        let st = status_of(f, t);
        let hash = t.info_hash.clone();
        let paused = matches!(t.state, SeedState::Paused | SeedState::Done);
        let checking = matches!(t.state, SeedState::Checking { .. });
        let (h_pause, h_check, h_remove) = (hash.clone(), hash.clone(), hash.clone());
        let folder = t.folder.clone();

        let mut content = v_flex()
            .gap_4()
            .p_5()
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(subtitle(breakable(&t.name), f.text).flex_1().min_w_0())
                    .child(
                        Button::new("pane-close")
                            .ghost()
                            .compact()
                            .accessibility_label("Close details")
                            .tooltip("Close (Esc)")
                            .child(icon(glyph::CLOSE, 12., f.text2))
                            .on_click(cx.listener(|this, _, _, cx| this.select(None, cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(icon(st.glyph, 14., st.color))
                    .child(body(st.label, st.color))
                    .when(t.up_speed_bps > 0, |this| {
                        this.child(body(format!("· {}", fmt::speed(t.up_speed_bps)), f.text2))
                    }),
            );

        if let Some(e) = t.error.clone() {
            content = content.child(info_bar(f, Severity::Critical, "Seeding failed", e));
        } else if let Some(e) = tracker_error(t) {
            let (title, text) = if tracker_refuses(e) {
                (
                    "Tracker rejected the torrent",
                    format!(
                        "{e}. Download the .torrent file from the forum topic after publishing it \
                         to get the file with your personal tracker key."
                    ),
                )
            } else {
                (
                    "Tracker is not responding",
                    format!("{e}. BoltTorrent will retry. Connected peers can still download."),
                )
            };
            content = content.child(info_bar(f, Severity::Caution, title, text));
        }
        if let SeedState::Checking { fraction } = t.state {
            content = content.child(
                v_flex()
                    .gap_2()
                    .child(progress(f, fraction, f.accent))
                    .child(caption(
                        format!(
                            "Verified {} of {}. BoltTorrent reads the files without changing them.",
                            fmt::percent(fraction),
                            fmt::bytes(t.total_bytes)
                        ),
                        f.text2,
                    )),
            );
        }
        if !checking && t.error.is_none() {
            let hist = self.history.of(&t.info_hash, HISTORY);
            content = content.child(
                card(f).p_4().child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .justify_between()
                                .child(body_strong("Upload speed", f.text))
                                .child(caption(
                                    format!("over {}", graph_span(hist.len())),
                                    f.text3,
                                )),
                        )
                        .child(area_graph(bucket(&hist, 90), f.accent, 64.)),
                ),
            );
        }

        let swarm = t
            .seeders
            .zip(t.leechers)
            .map(|(s, l)| {
                format!(
                    "{s} {} · {l} {}",
                    fmt::plural(s as u64, "seeder", "seeders"),
                    fmt::plural(l as u64, "leecher", "leechers")
                )
            })
            .unwrap_or_else(|| "No data".to_owned());
        content = content
            .child(
                v_flex()
                    .child(property(
                        f,
                        "Uploaded",
                        div().child(match fmt::copies(t.uploaded_bytes, t.total_bytes) {
                            _ if t.uploaded_bytes == 0 => "Nothing yet".to_owned(),
                            Some(c) => format!("{} · {c}", fmt::bytes(t.uploaded_bytes)),
                            None => fmt::bytes(t.uploaded_bytes),
                        }),
                    ))
                    .child(property(f, "Size", div().child(fmt::bytes(t.total_bytes))))
                    .child(property(
                        f,
                        "Connected",
                        div().child(if t.state == SeedState::Seeding {
                            peers_text(t.peers_connected)
                        } else {
                            "—".to_owned()
                        }),
                    ))
                    .child(property(f, "Tracker swarm", div().child(swarm)))
                    .child(property(
                        f,
                        "Folder",
                        div().child(breakable(&t.folder.display().to_string())),
                    ))
                    .child(property(
                        f,
                        "Info hash",
                        div().text_color(f.text2).child(short_hash(&t.info_hash)),
                    )),
            )
            .when(t.state == SeedState::Seeding, |this| {
                this.child(Self::section(f, "Downloading peers"))
                    .child(Self::peers_view(f, t))
            })
            .child(Self::section(f, "Trackers"))
            .child(Self::trackers_view(f, t))
            .child(
                h_flex()
                    .pt_2()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        button(
                            "pane-pause",
                            if paused { glyph::PLAY } else { glyph::PAUSE },
                            if paused { "Resume" } else { "Pause" },
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_paused(h_pause.clone(), !paused, cx)
                        })),
                    )
                    .child(
                        button("pane-recheck", glyph::REFRESH, "Recheck files").on_click(
                            cx.listener(move |this, _, _, cx| this.recheck(h_check.clone(), cx)),
                        ),
                    )
                    .child(
                        button("pane-folder", glyph::FOLDER, "Open folder")
                            .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&folder))),
                    )
                    .child(
                        button("pane-remove", glyph::DELETE, "Remove from list")
                            .ghost()
                            .text_color(f.critical)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.ask_remove(h_remove.clone(), cx)
                            })),
                    ),
            );

        let serial = self.pane_anim;
        div()
            .id("pane")
            .w(px(PANE))
            .flex_shrink_0()
            .h_full()
            .border_l_1()
            .border_color(f.card_stroke)
            .bg(f.layer)
            .overflow_y_scroll()
            .child(content)
            .with_animation(
                SharedString::from(format!("pane-{serial}")),
                Animation::new(Duration::from_millis(250)).with_easing(fluent_ease),
                |this, t| this.opacity(0.4 + 0.6 * t).ml(px(24. * (1. - t))),
            )
            .into_any_element()
    }

    // ---- dialogs and toast --------------------------------------------------------------------

    /// WinUI ContentDialog: smoke layer, centred dialog, command area with equal buttons.
    fn dialog(
        &self,
        id: &'static str,
        f: &Fluent,
        width: f32,
        title: &str,
        content: impl IntoElement,
        buttons: Vec<Button>,
    ) -> AnyElement {
        let serial = self.dialog_anim;
        let mut bar = h_flex().gap_2();
        for b in buttons {
            bar = bar.child(b.flex_1());
        }
        div()
            .id(id)
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(f.smoke)
            .child(
                v_flex()
                    .w(px(width))
                    .max_w_full()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(f.flyout_stroke)
                    .bg(f.dialog)
                    .overflow_hidden()
                    .shadow(vec![shadow(32., 64., 0x3d), shadow(2., 21., 0x21)])
                    .child(
                        v_flex()
                            .gap_4()
                            .p_6()
                            .child(subtitle(title.to_owned(), f.text))
                            .child(content),
                    )
                    .child(
                        div()
                            .p_6()
                            .border_t_1()
                            .border_color(f.divider)
                            .bg(f.dialog_foot)
                            .child(bar),
                    )
                    .with_animation(
                        SharedString::from(format!("{id}-{serial}")),
                        Animation::new(Duration::from_millis(250)).with_easing(fluent_ease),
                        |this, t| this.opacity(t).mt(px(16. * (1. - t))),
                    ),
            )
            .into_any_element()
    }

    /// WinUI TextBox look for a chosen path (read-only), with its button.
    fn path_field(
        f: &Fluent,
        label: &str,
        hint: Option<&str>,
        value: Option<&PathBuf>,
        empty: &str,
        button: Button,
    ) -> impl IntoElement {
        v_flex()
            .gap_2()
            .child(body(label.to_owned(), f.text))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h(px(32.))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(f.control_stroke)
                            .bg(f.control)
                            .overflow_hidden()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .text_color(if value.is_some() { f.text } else { f.text3 })
                                    .child(
                                        value
                                            .map(|p| p.display().to_string())
                                            .unwrap_or_else(|| empty.to_owned()),
                                    ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .bottom_0()
                                    .h(px(1.))
                                    .bg(f.strong_stroke),
                            ),
                    )
                    .child(button),
            )
            .children(hint.map(|h| caption(h.to_owned(), f.text2)))
    }

    fn add_dialog(&self, f: &Fluent, cx: &mut Context<Self>) -> Option<AnyElement> {
        let add = self.add.as_ref()?;

        let verdict: Option<Div> = add.result.as_ref().map(|r| match r {
            Ok(a) => {
                let trackers = if a.tracker_hosts.is_empty() {
                    "none listed in the .torrent file".to_owned()
                } else {
                    a.tracker_hosts.join(", ")
                };
                info_bar(
                    f,
                    Severity::Success,
                    format!(
                        "Found {} of {} files, all sizes match ({})",
                        a.files_found,
                        a.files_total,
                        fmt::bytes(a.total_bytes)
                    ),
                    format!(
                        "\"{}\". Tracker: {}{}. BoltTorrent verifies the file hashes and starts seeding. \
                         Your files stay as they are.",
                        a.name,
                        trackers,
                        if a.private {
                            " (private torrent)"
                        } else {
                            ""
                        }
                    ),
                )
            }
            Err(e) => info_bar(f, Severity::Critical, "Could not add torrent", e.clone()),
        });

        let can_add = matches!(add.result, Some(Ok(_)));
        let busy = add.busy;

        let content = v_flex()
            .gap_4()
            .child(Self::path_field(
                f,
                ".torrent file",
                Some("Download it from the forum topic after publishing it, then drop it into this window or choose the file."),
                add.torrent.as_ref(),
                "None selected",
                button("pick-torrent", glyph::DOCUMENT, "Choose…")
                    .on_click(cx.listener(|this, _, _, cx| this.pick(false, cx))),
            ))
            .child(Self::path_field(
                f,
                "Folder with original files",
                Some("Choose the release folder or its parent."),
                add.folder.as_ref(),
                "None selected",
                button("pick-folder", glyph::FOLDER, "Choose…")
                    .on_click(cx.listener(|this, _, _, cx| this.pick(true, cx))),
            ))
            .children(verdict)
            .when(add.result.is_none(), |this| {
                this.child(caption(
                    "This torrent will only seed. Your files stay as they are.",
                    f.text2,
                ))
            });

        let buttons = vec![
            Button::new("add-confirm")
                .primary()
                .label("Add and seed")
                .disabled(!can_add)
                .loading(busy)
                .on_click(cx.listener(|this, _, _, cx| this.confirm_add(cx))),
            Button::new("add-cancel")
                .label("Cancel")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.add = None;
                    cx.notify();
                })),
        ];
        Some(self.dialog("add-dialog", f, 560., "Add torrent", content, buttons))
    }

    fn remove_dialog(&self, f: &Fluent, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hash = self.confirm_remove.clone()?;
        let name = self
            .snap
            .torrents
            .iter()
            .find(|t| t.info_hash == hash)
            .map(|t| t.name.clone())
            .unwrap_or_default();
        let content = v_flex()
            .gap_2()
            .child(body_strong(format!("«{name}»"), f.text))
            .child(body(
                "BoltTorrent will remove the torrent from the list and stop seeding it. Your files stay as they are.",
                f.text2,
            ));
        let buttons = vec![
            Button::new("rm-confirm")
                .danger()
                .label("Remove from list")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_remove = None;
                    if this.selected.as_ref() == Some(&hash) {
                        this.selected = None;
                    }
                    let fut = this.engine.remove(&hash, false);
                    this.run_action("Torrent removed from the list".into(), fut, cx);
                })),
            Button::new("rm-cancel")
                .label("Cancel")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.confirm_remove = None;
                    cx.notify();
                })),
        ];
        Some(self.dialog(
            "remove-dialog",
            f,
            448.,
            "Remove torrent from the list?",
            content,
            buttons,
        ))
    }

    fn toast_view(&self, f: &Fluent) -> Option<impl IntoElement> {
        let t = self.toast.as_ref()?;
        let serial = self.toast_anim;
        let (color, g) = if t.error {
            (f.critical, glyph::CLOSE)
        } else {
            (f.success, glyph::CHECK)
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(24.))
                .flex()
                .justify_center()
                .child(
                    h_flex()
                        .max_w(px(560.))
                        .gap_3()
                        .items_center()
                        .px_4()
                        .py_3()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(f.flyout_stroke)
                        .bg(f.flyout)
                        .shadow(vec![shadow(8., 16., 0x24)])
                        .child(
                            div()
                                .size(px(16.))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(color)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(g, 9., f.on_accent)),
                        )
                        .child(body(t.text.clone(), f.text))
                        .with_animation(
                            SharedString::from(format!("toast-{serial}")),
                            Animation::new(Duration::from_millis(250)).with_easing(fluent_ease),
                            |this, t| this.opacity(t).mb(px(-12. * (1. - t))),
                        ),
                ),
        )
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let f = Fluent::of(cx);
        let current = self.current().cloned();

        div()
            .id("root")
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .when(!self.mica, |this| this.bg(f.base))
            .text_color(f.text)
            .text_size(px(14.))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    this.close_top(cx);
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(p) = paths.paths().iter().find(|p| {
                    p.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("torrent"))
                }) {
                    if this.add.is_none() {
                        this.dialog_anim += 1;
                    }
                    let add = this.add.get_or_insert_with(AddPanel::default);
                    add.torrent = Some(p.clone());
                    this.recheck_add(cx);
                }
            }))
            .child(
                v_flex().size_full().child(self.title_bar(&f)).child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .child(self.page(&f, cx))
                        .children(current.map(|t| self.details(&f, &t, cx))),
                ),
            )
            .children(self.add_dialog(&f, cx))
            .children(self.remove_dialog(&f, cx))
            .children(self.toast_view(&f))
    }
}

/// `gpui_kit::init` without the Kit's search for its mono font, which nothing here is drawn in
/// and which costs seconds on a PC with many fonts (the main app's `theme::init_kit` says why).
fn init_kit(cx: &mut App) {
    let mut theme = Theme::default();
    theme.mono_font_family = ".SystemUIFont".into();
    cx.set_global(theme);
    init(cx);
    let kit = ThemeRegistry::global(cx);
    let light = kit.default_light_theme().clone();
    let dark = kit.default_dark_theme().clone();
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
}

/// Registers the two themes of `theme.json` and picks one.
fn install_theme(pref: ThemePref, themes: &str, cx: &mut App) {
    if let Err(e) = ThemeRegistry::global_mut(cx).load_themes_from_str(themes) {
        eprintln!("Could not load the theme. Using the default theme: {e:#}");
        return;
    }
    let (light, dark) = {
        let reg = ThemeRegistry::global(cx);
        (
            reg.themes().get("BoltTorrent Light").cloned(),
            reg.themes().get("BoltTorrent Dark").cloned(),
        )
    };
    if let (Some(light), Some(dark)) = (light, dark) {
        let theme = Theme::global_mut(cx);
        theme.light_theme = light;
        theme.dark_theme = dark;
    }
    match pref {
        ThemePref::Light => Theme::change(ThemeMode::Light, None, cx),
        ThemePref::Dark => Theme::change(ThemeMode::Dark, None, cx),
        ThemePref::Auto => Theme::sync_system_appearance(None, cx),
    }
}

/// `--theme`: which of the two themes to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemePref {
    Auto,
    Light,
    Dark,
}

impl ThemePref {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "auto" => Some(Self::Auto),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Mica needs Windows 11 22H2 (build 22621): GPUI asks DWM for it only from that build on.
const MICA_BUILD: u32 = 22621;

pub fn run(
    engine: Engine,
    demo: Option<String>,
    offscreen: bool,
    theme: ThemePref,
    on_quit: impl FnOnce() + 'static,
) {
    if !offscreen {
        crate::sys::round_own_window_corners();
    }
    // The pictures of `--demo` use Windows' default blue; the real window the user's accent.
    if let Some(p) = demo.is_none().then(crate::sys::accent_palette).flatten() {
        let _ = ACCENT.set(Accent::from_palette(p));
    }
    let themes = accent().apply(THEMES);
    // An invisible `--offscreen` window is layered, and DWM puts no backdrop behind those: draw
    // the colour Mica falls back to instead, so the pictures show what a user sees.
    let mica = !offscreen && crate::sys::windows_build() >= MICA_BUILD;

    application().with_assets(assets::Assets).run(move |cx| {
        init_kit(cx);
        install_theme(theme, &themes, cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let mut on_quit = Some(on_quit);
        cx.on_app_quit(move |_| {
            if let Some(f) = on_quit.take() {
                f();
            }
            async {}
        })
        .detach();

        // Size and display are chosen together: with several monitors of different scale
        // GPUI throws a size away that does not belong to the display the window opens on.
        let display_id = cx.primary_display().map(|d| d.id());
        let bounds = Bounds::centered(display_id, size(px(1180.), px(780.)), cx);
        let options = WindowOptions {
            display_id,
            // `--offscreen`: the window is created hidden and never shown or activated, so
            // automatic checks cannot flash anything on the user's screen.
            show: !offscreen,
            focus: !offscreen,
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_background: if mica {
                WindowBackgroundAppearance::MicaBackdrop
            } else {
                WindowBackgroundAppearance::Opaque
            },
            titlebar: Some(TitlebarOptions {
                title: Some("BoltTorrent".into()),
                ..TitleBar::title_bar_options()
            }),
            window_min_size: Some(size(px(980.), px(560.))),
            ..TitleBar::window_options()
        };
        // The window's root is opened here rather than by `gpui_kit::open_window`, to make
        // its surface transparent: with Mica the backdrop shows through everything not
        // covered by a card or a pane.
        let opening = cx.open_window(options, move |window, cx| {
            if theme == ThemePref::Auto {
                // Follow Windows when the user switches between light and dark.
                window
                    .observe_window_appearance(|window, cx| {
                        Theme::sync_system_appearance(Some(window), cx)
                    })
                    .detach();
            }
            let view = cx.new(|cx| AppView::new(engine, demo.as_deref(), mica, cx));
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
            cx.new(|cx| {
                let root = gpui_kit::base::Root::new(view, window, cx);
                if mica {
                    root.bg(transparent_black())
                } else {
                    root
                }
            })
        });
        cx.spawn(async move |cx| match opening.await {
            // Sized and shown from a thread of its own: only a finished window hears of its new
            // size, one still being made would stay laid out for the old.
            Ok(_) if offscreen => crate::sys::show_own_window_invisibly(),
            Ok(_) => {}
            Err(e) => {
                eprintln!("Could not open the window: {e:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    // No `use super::*`: it would bring gpui's own `test` macro in place of the standard one.
    use super::{Accent, Group, THEMES, ThemePref, bucket, fluent_ease, short_hash};
    use bolttorrent_core::TorrentRow;

    #[test]
    fn theme_file_has_both_themes_with_the_same_keys() {
        let v: serde_json::Value = serde_json::from_str(THEMES).expect("theme.json is valid JSON");
        let themes = v["themes"].as_array().expect("themes list");
        assert_eq!(themes.len(), 2);
        assert_eq!(themes[0]["name"], "BoltTorrent Light");
        assert_eq!(themes[0]["mode"], "light");
        assert_eq!(themes[1]["name"], "BoltTorrent Dark");
        assert_eq!(themes[1]["mode"], "dark");
        let keys = |t: &serde_json::Value| -> Vec<String> {
            let mut k: Vec<String> = t["colors"].as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        assert_eq!(
            keys(&themes[0]),
            keys(&themes[1]),
            "light and dark must define the same colours"
        );
        // Every colour is a #rrggbb or #rrggbbaa literal: the parser would silently skip a typo.
        for t in themes {
            for (name, value) in t["colors"].as_object().unwrap() {
                let s = value.as_str().unwrap();
                let ok = s.starts_with('#')
                    && (s.len() == 7 || s.len() == 9)
                    && s[1..].chars().all(|c| c.is_ascii_hexdigit());
                assert!(ok, "{name}: {s}");
            }
        }
    }

    #[test]
    fn theme_file_loads_into_the_theme_registry_type() {
        let set: gpui_kit::component::ThemeSet = serde_json::from_str(THEMES).unwrap();
        assert_eq!(set.themes.len(), 2);
    }

    #[test]
    fn accent_replaces_only_the_default_blue() {
        let purple = Accent {
            light_fill: 0x8a3cbd,
            light_text: 0x6b2c94,
            dark_fill: 0xd6a4ff,
            dark_text: 0xead1ff,
        };
        let t = purple.apply(THEMES);
        assert!(!t.contains("#005fb8") && !t.contains("#60cdff"));
        assert!(t.contains("#8a3cbde6"), "hover keeps its alpha");
        // The attention colour of the light theme is a different blue and stays.
        assert!(t.contains("#005fb7"));
        let set: gpui_kit::component::ThemeSet = serde_json::from_str(&t).unwrap();
        assert_eq!(set.themes.len(), 2);
        assert_eq!(
            Accent::from_palette([0x99ebff, 0x60cdff, 0, 0x0078d4, 0x005fb8, 0x003e92, 0]),
            Accent::DEFAULT
        );
        // A new colour equal to another default is not swapped twice.
        let swapped = Accent {
            light_fill: 0x003e92,
            light_text: 0x005fb8,
            ..Accent::DEFAULT
        }
        .apply("#005fb8 #003e92");
        assert_eq!(swapped, "#003e92 #005fb8");
    }

    #[test]
    fn groups_put_what_needs_the_user_first() {
        let mut t = crate::demo::snapshot("up").torrents;
        let count = |g: Group, t: &[TorrentRow]| t.iter().filter(|r| Group::of(r) == g).count();
        assert_eq!(t.len(), 5);
        // The error and the release whose tracker refuses it.
        assert_eq!(count(Group::Attention, &t), 2);
        assert_eq!(count(Group::Checking, &t), 1);
        assert_eq!(count(Group::Seeding, &t), 1);
        assert_eq!(count(Group::Paused, &t), 1);
        assert_eq!(count(Group::Waiting, &t), 0);
        t.clear();
        assert_eq!(count(Group::Attention, &t), 0);
        let down = crate::demo::snapshot("down").torrents;
        assert_eq!(count(Group::Waiting, &down), 4);
    }

    #[test]
    fn tracker_errors_are_told_apart() {
        assert!(super::tracker_refuses(
            "tracker returned failure. Failure reason: Torrent not registered"
        ));
        assert!(!super::tracker_refuses(
            "error sending request: operation timed out"
        ));
        // The fourth demo torrent has one tracker, which rejects it.
        let mut t = crate::demo::snapshot("up").torrents.remove(3);
        assert!(super::tracker_error(&t).is_some_and(|e| e.contains("not registered")));
        t.trackers[0].error = None;
        assert_eq!(super::tracker_error(&t), None);
        t.trackers.clear();
        assert_eq!(super::tracker_error(&t), None);
    }

    #[test]
    fn graph_spans_say_what_they_cover() {
        assert_eq!(super::graph_span(5), "5 s");
        assert_eq!(super::graph_span(600), "10 min");
    }

    #[test]
    fn graphs_average_long_histories() {
        let v: Vec<u64> = (0..600).collect();
        let b = bucket(&v, 150);
        assert_eq!(b.len(), 150);
        assert_eq!(b[0], 1.5);
        assert_eq!(bucket(&[1, 2, 3], 10), vec![1., 2., 3.]);
    }

    #[test]
    fn motion_curve_is_the_windows_one() {
        assert_eq!(fluent_ease(0.0), 0.0);
        assert!((fluent_ease(1.0) - 1.0).abs() < 1e-6);
        // Fast in: two thirds of the way after a quarter of the time, and never backwards.
        assert!((fluent_ease(0.25) - 0.69).abs() < 0.01);
        let mut last = 0.0;
        for i in 0..=100 {
            let v = fluent_ease(i as f32 / 100.0);
            assert!(v >= last);
            last = v;
        }
    }

    #[test]
    fn hashes_are_shortened_for_display() {
        assert_eq!(short_hash("abc"), "abc");
        assert_eq!(
            short_hash("0123456789abcdef0123456789abcdef01234567"),
            "0123456789…234567"
        );
    }

    #[test]
    fn theme_preference_parses() {
        assert_eq!(ThemePref::parse("dark"), Some(ThemePref::Dark));
        assert_eq!(ThemePref::parse("auto"), Some(ThemePref::Auto));
        assert_eq!(ThemePref::parse("pink"), None);
    }
}
