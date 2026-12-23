//! Sizes: how high the parts of a look are, and how they grow with the text and tighten with the density.

use super::*;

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
    /// A window lower than this has few rows left under the tiles: they fold.
    pub fn low_window() -> f32 {
        fit().window_min.1 + 64.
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

pub(super) fn scaled(size: f32, scale: f32) -> f32 {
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

pub(super) fn rounded(radius: f32, factor: f32) -> f32 {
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
