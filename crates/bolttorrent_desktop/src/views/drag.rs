//! What a drag of the layout looks like: the ghost under the pointer (a column's name, a
//! sidebar section, a tile), the line where it would land, and the grip of an edge that resizes.
//! The values dragged are the views' own (`ColumnMove`, `TileMove`, …); this module only draws.

use gpui_kit::{
    App, AppContext as _, BoxShadow, Context, Div, Entity, FontWeight, Hsla, IntoElement,
    ParentElement as _, Pixels, Point, Render, SharedString, Styled as _, Window, div, point, px,
};

use crate::theme::Words as _;
use crate::theme::{self, TextFont as _};

/// The chip that follows the pointer while something of the layout is dragged.
pub struct Ghost {
    label: SharedString,
    icon: Option<&'static str>,
    /// Where the pointer grabbed the dragged element: GPUI draws the drag there, so the chip is
    /// moved to sit just right of the pointer instead.
    grab: Point<Pixels>,
}

impl Ghost {
    pub fn new(
        label: impl Into<SharedString>,
        icon: Option<&'static str>,
        grab: Point<Pixels>,
        cx: &mut App,
    ) -> Entity<Ghost> {
        let label = label.into();
        cx.new(|_| Ghost { label, icon, grab })
    }
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let chip = div()
            .row(6.)
            .h(px(26.))
            .px(px(10.))
            .rounded(theme::r(7.))
            .bg(p.menu)
            .border_1()
            .border_color(p.line_2)
            .shadow(vec![BoxShadow {
                color: gpui_kit::black().opacity(if p.dark { 0.45 } else { 0.16 }),
                offset: point(px(0.), px(4.)),
                blur_radius: px(14.),
                spread_radius: px(0.),
                inset: false,
            }])
            .text_size(theme::fs(12.))
            .text_font()
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text)
            .whitespace_nowrap()
            .opacity(0.96)
            .children(self.icon.map(|i| theme::svg_icon(i, 16., p.text_2)))
            .child(self.label.clone());
        div()
            .pl(px((self.grab.x.as_f32() + 10.).max(0.)))
            .pt(px((self.grab.y.as_f32() - 13.).max(0.)))
            .child(chip)
    }
}

/// A 2 px line where a dragged item would land, `vertical` between columns or tiles,
/// horizontal between sections. Place it absolutely.
pub fn marker(vertical: bool, color: Hsla) -> Div {
    let line = div().absolute().rounded(theme::r(1.)).bg(color);
    if vertical {
        line.w(px(2.)).top(px(3.)).bottom(px(3.))
    } else {
        line.h(px(2.)).left(px(4.)).right(px(4.))
    }
}

/// The thin strip over an edge that resizes what it borders; shown as a hairline on hover.
/// Place it absolutely and attach the drag.
pub fn grip(id: impl Into<SharedString>, vertical: bool, color: Hsla) -> gpui_kit::Stateful<Div> {
    use gpui_kit::InteractiveElement as _;
    let d = div().id(id.into()).absolute().occlude();
    let line = div().absolute().bg(color);
    if vertical {
        d.top_0()
            .bottom_0()
            .w(px(7.))
            .cursor_col_resize()
            .group("grip")
            .child(
                line.top_0()
                    .bottom_0()
                    .left(px(2.5))
                    .w(px(2.))
                    .opacity(0.)
                    .group_hover("grip", |s| s.opacity(1.)),
            )
    } else {
        d.left_0()
            .right_0()
            .h(px(7.))
            .cursor_row_resize()
            .group("grip")
            .child(
                line.left_0()
                    .right_0()
                    .top(px(2.5))
                    .h(px(2.))
                    .opacity(0.)
                    .group_hover("grip", |s| s.opacity(1.)),
            )
    }
}

#[cfg(test)]
mod tests {
    /// Every icon the arrangement's controls draw (drags, docks, windows, menus) is in the set
    /// (`crate::icons`): a missing one would fall back to another style.
    #[test]
    fn the_layout_icons_are_bundled() {
        for name in [
            "grip-vertical",
            "panel-left",
            "panel-right",
            "panel-bottom",
            "panel-right-close",
            "external-link",
            "log-in",
            "eye",
            "eye-off",
            "columns-3",
            "rotate-ccw",
            "layout-dashboard",
            "chevron-right",
            "chevron-down",
            "circle-chevron-up",
            "circle-chevron-down",
        ] {
            let path = format!("icons/{name}.svg");
            assert!(crate::icons::find(&path).is_some(), "the icon set has no {path}");
        }
    }
}
