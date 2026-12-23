//! What the tiles are made of: the panel, its title and foot, a figure with its unit, and which words fit.

use super::*;
use crate::theme::Words as _;

/// A tile: the panel all of them share.
pub(in crate::views) fn tile(p: &Palette) -> Div {
    div()
        .relative()
        .col()
        .gap(theme::pad(6.))
        .px(theme::pad(14.))
        .py(theme::pad(12.))
        .rounded(theme::r(16.))
        .bg(p.bg_2)
        .border_1()
        .border_color(p.line)
}

/// The title of a tile, and its caption on the right or under it; a `mono` caption is an
/// address.
pub(in crate::views) fn tile_head(
    title: &str,
    caption: Option<(String, bool)>,
    right: bool,
    p: &Palette,
) -> Div {
    let cap = caption.map(|(text, mono)| {
        div()
            .when(mono, |d| d.font_family(theme::font_mono()))
            .text_size(theme::fs(if mono { 10.5 } else { 11.5 }))
            .text_color(p.text_3)
            .truncate()
            .child(text)
    });
    let title = div()
        .text_size(theme::fs(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .whitespace_nowrap()
        .child(title.to_owned());
    if right {
        div()
            .row(8.)
            .child(title)
            .child(div().flex_1())
            .children(cap)
    } else {
        div()
            .col()
            .gap(px(1.))
            .child(title)
            .children(cap)
    }
}

/// A figure `size` px high and its unit, side by side on the figure's baseline.
pub(in crate::views) fn readout(digits: Div, unit: impl Into<SharedString>, size: f32, p: &Palette) -> Div {
    with_unit(digits, size, unit, UNIT, p.text_2)
}

/// The room inside a small tile `w` wide: its width less its padding and hairline.
pub(super) fn small_room(w: f32) -> f32 {
    w - 2. * theme::pad(14.).as_f32() - 2.
}

/// The first of `words` that is no wider than `room` at this size, longest first; the last one
/// where none is.
pub(super) fn first_that_fits<'a>(
    window: &Window,
    words: &[&'a str],
    size: f32,
    weight: FontWeight,
    room: f32,
) -> &'a str {
    let fits = |w: &&&str| figures_width(window, w, theme::fs(size), weight) <= room;
    words.iter().find(fits).or(words.last()).copied().unwrap_or_default()
}

/// How wide a small tile's figure and its unit are drawn (`readout` at `small_size()`).
pub(super) fn readout_width(window: &mut Window, num: &str, unit: &str) -> f32 {
    let figure = text_width(window, num, theme::fs(small_size()), FontWeight::SEMIBOLD);
    if unit.is_empty() {
        return figure;
    }
    let gap = (small_size() * 0.13).round().max(3.);
    figure + gap + text_width(window, unit, theme::fs(UNIT), FontWeight::MEDIUM)
}

/// The line at the bottom of a small tile: a label and a bold value; a `mono` value is an
/// address.
pub(in crate::views) fn tile_foot(label: &str, value: String, mono: bool, p: &Palette) -> Div {
    div()
        .mt_auto()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.))
        .text_size(theme::fs(11.))
        .text_color(p.text_2)
        .child(div().whitespace_nowrap().child(label.to_owned()))
        .child(
            div()
                .when(mono, |d| d.font_family(theme::font_mono()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .truncate()
                .child(value),
        )
}

pub(super) const UNIT: f32 = 13.;
