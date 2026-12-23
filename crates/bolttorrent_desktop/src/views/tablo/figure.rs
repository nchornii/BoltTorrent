//! The numbers of Tablo: Inter Display with tabular figures and the unit small beside them on
//! the same baseline. A number that changes simply shows its new value: the live figures change
//! twice a second, and digits rolling after every change were noise (the owner, 2026-12-11).

use gpui_kit::{
    App, Div, ElementId, FontWeight, Hsla, ParentElement as _, SharedString, Styled as _, Window,
    div, prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::theme;

/// Where the baseline sits above the bottom of a line box as tall as the type: Inter's
/// ascender and descender (0.969 and 0.241 of the size) centred in the box.
const BASE: f32 = 0.136;

/// A number in Inter Display SemiBold, `size` px, its line box as tall as the type, each
/// character in a box of its own as the figures have always been laid out. `id`, `window` and
/// `cx` are kept for the callers; nothing is remembered between frames.
pub fn figure(
    _id: impl Into<ElementId>,
    text: &str,
    size: f32,
    color: Hsla,
    _window: &mut Window,
    _cx: &mut App,
) -> Div {
    let mut row = div()
        .flex()
        .flex_shrink_0()
        .font_family(theme::font_display())
        .font_weight(FontWeight::SEMIBOLD)
        .text(size, size)
        .text_color(color)
        .whitespace_nowrap();
    for c in text.chars() {
        row = row.child(div().child(SharedString::from(c.to_string())));
    }
    row
}

/// A figure `size` px high with its unit beside it: `unit_size` px, medium, in `color`, on the
/// figure's baseline. A sign (× or %) is half the figure's size and closer, so it reads as part
/// of the number. An empty unit leaves the figure alone.
pub fn with_unit(
    figure: Div,
    size: f32,
    unit: impl Into<SharedString>,
    unit_size: f32,
    color: Hsla,
) -> Div {
    let unit: SharedString = unit.into();
    let sign = matches!(unit.as_ref(), "×" | "%");
    let (us, gap) = if sign {
        (
            (size * 0.5).round().max(unit_size),
            (size * 0.05).round().max(2.),
        )
    } else {
        (unit_size, (size * 0.13).round().max(3.))
    };
    div()
        .flex()
        .items_end()
        .flex_shrink_0()
        .child(figure)
        .when(!unit.is_empty(), |d| {
            d.child(
                div()
                    .ml(px(gap))
                    .mb(px((BASE * (size - us)).round()))
                    .text(us, us)
                    .font_weight(if sign {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(color)
                    .whitespace_nowrap()
                    .child(unit),
            )
        })
}

/// "3.6×" as ("3.6", "×") and "64 %" as ("64", "%"): the sign goes beside the figure as its
/// unit.
pub fn split_sign(s: &str) -> (String, String) {
    for sign in ['×', '%'] {
        if let Some(n) = s.strip_suffix(sign) {
            return (n.trim_end().to_owned(), sign.to_string());
        }
    }
    (s.to_owned(), String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_split_off_as_units() {
        assert_eq!(split_sign("3,6×"), ("3,6".into(), "×".into()));
        assert_eq!(split_sign("64 %"), ("64".into(), "%".into()));
        assert_eq!(split_sign("64%"), ("64".into(), "%".into()));
        assert_eq!(split_sign("—"), ("—".into(), String::new()));
    }
}
