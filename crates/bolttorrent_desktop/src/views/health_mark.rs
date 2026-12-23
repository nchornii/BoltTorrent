//! The health mark as every list draws it (`crate::mark` says when): an amber sign, its tooltip
//! with the reason, and a press that opens the details where the reason is seen.

use gpui_kit::{
    AnyView, App, Div, FontWeight, InteractiveElement as _, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, px,
};

use crate::{
    mark::Mark,
    theme::{self, KeyStop as _, Words as _, Palette},
};

/// The sign to the eye.
pub const SIDE: f32 = 16.;
/// How far the press reaches around it.
const REACH: f32 = 6.;

/// The sign, a little bigger to the pointer than to the eye; `stop`: Tab stops at it (the
/// selected row's alone). The press is the caller's.
pub fn sign(
    id: impl Into<SharedString>,
    m: Mark,
    tips: bool,
    stop: bool,
    p: &Palette,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let name = id.to_string();
    let hover = p.amber.opacity(0.16);
    div()
        .id(id)
        .debug_selector(move || name)
        .flex_shrink_0()
        .size(px(SIDE + 2. * REACH))
        .m(px(-REACH))
        .rounded(theme::r(6.))
        .middle()
        .cursor_pointer()
        .key_stop()
        .tab_stop(stop)
        .hover(move |s| s.bg(hover))
        .child(theme::svg_icon_as(m.icon(), SIDE, p.amber, true))
        .when(tips, |d| d.tooltip(words(m)))
}

/// A bold line, the sentence that explains it, what a press does.
fn words(m: Mark) -> impl Fn(&mut Window, &mut App) -> AnyView {
    crate::views::tip::tip_of(move |_, cx| {
        let p = theme::colors(cx);
        div()
            .max_w(px(300.))
            .py(px(3.))
            .col()
            .gap(px(3.))
            .text(11.5, 16.5)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(m.title()))
            .child(m.text())
            .child(div().text_color(p.text_2).child(m.hint()))
    })
}
