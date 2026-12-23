//! What the RSS window is drawn with: its buttons, tables, boxes and lines of trouble.

use super::*;
use crate::theme::Words as _;

/// `.ibtn`: a square button with a glyph and a tooltip (`size` 30, or 28 in a feed's row).
pub(crate) fn ibtn(
    id: impl Into<gpui_kit::ElementId>,
    g: char,
    size: f32,
    label: impl Into<SharedString>,
    disabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (hover_bg, hover_fg, press_bg) = (p.raise_2, p.text, p.raise_3);
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex_shrink_0()
        .size(px(size))
        .rounded(theme::r(6.))
        .middle()
        .text_color(p.text_2)
        .child(glyph_el(g, if size < 30. { 12. } else { 16. }))
        .tooltip(tip(label))
        .map(|this| {
            if disabled {
                this.opacity(0.35)
            } else {
                this.cursor_pointer().key_stop()
                    .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                    .active(move |s| s.bg(press_bg).text_color(hover_fg))
            }
        })
}

/// A cell of `.tbl.fx-tbl` (`w`: a fixed column, else the one that takes the rest).
pub(crate) fn cell(w: Option<f32>, right: bool) -> Div {
    div()
        .px(px(8.))
        .py(px(7.))
        .col()
        .justify_center()
        .map(|d| match w {
            Some(w) => d.w(px(w)).flex_shrink_0(),
            None => d.rest(),
        })
        .when(right, |d| d.items_end())
}

/// The header row of `.tbl.fx-tbl`: 12 px, quiet, a line under it; it stays while the rows
/// scroll.
pub(crate) fn thead(p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(p.line)
        .text(12., 16.)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text_3)
        .whitespace_nowrap()
}

/// A plain header cell (`th > .th`).
pub(crate) fn th(label: impl Into<SharedString>, w: Option<f32>, right: bool) -> Div {
    div()
        .px(px(8.))
        .py(px(7.))
        .flex()
        .map(|d| match w {
            Some(w) => d.w(px(w)).flex_shrink_0(),
            None => d.rest(),
        })
        .when(right, |d| d.justify_end())
        .child(label.into())
}

/// A row of `.tbl.fx-tbl`: a line under it, `--raise` under the pointer.
pub(crate) fn trow(id: impl Into<gpui_kit::ElementId>, p: &Palette) -> Stateful<Div> {
    let hover = p.raise;
    div()
        .id(id)
        .flex()
        .items_center()
        .border_b_1()
        .border_color(p.line)
        .text(13., 18.)
        .font_features(theme::tnum())
        .hover(move |s| s.bg(hover))
}

/// `.fx-tabs`: a tab with its count; the open one is underlined in the tab colour.
pub(super) fn fx_tab(id: &'static str, label: &str, n: usize, on: bool, p: &Palette) -> Stateful<Div> {
    let hover = p.text_2;
    div()
        .id(id)
        .debug_selector(move || id.into())
        .row(6.)
        .pt(px(8.))
        .px(px(10.))
        .pb(px(10.))
        .mb(px(-1.))
        .border_b_2()
        .border_color(if on {
            p.k
        } else {
            gpui_kit::transparent_black()
        })
        .text(13., 18.)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if on { p.text } else { p.text_3 })
        .cursor_pointer()
        .key_stop()
        .when(!on, |d| d.hover(move |s| s.text_color(hover)))
        .child(label.to_owned())
        .child(
            div()
                .text_size(theme::fs(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_3)
                .child(n.to_string()),
        )
}

/// How much the user's text size (90–125 %) grows the body text: columns sized for 13 px
/// text grow by as much.
pub(crate) fn text_scale() -> f32 {
    theme::fs(13.).as_f32() / 13.
}

/// A text box in the frame of `.input` (`mono`: `.input-m`).
pub(crate) fn text_box(
    state: &Entity<InputState>,
    focused: bool,
    bad: bool,
    mono: bool,
    p: &Palette,
) -> Div {
    input_frame(focused, bad, p)
        .w_full()
        .h(px(32.))
        .px(px(10.))
        .flex()
        .items_center()
        .when(mono, |d| d.font_family(theme::font_mono()))
        .child(
            Input::new(state)
                .appearance(false)
                .bordered(false)
                .h(px(30.))
                .px_0()
                .text_size(theme::fs(if mono { 12. } else { 13. })),
        )
}

/// What is wrong with a "/regex/" pattern, or None for plain words and a valid pattern.
#[cfg(test)]
pub fn pattern_error(p: &str) -> Option<String> {
    expr_error(p, false)
}

/// What is wrong with a box of a rule as the rule reads it (`use_regex`: one expression).
pub fn expr_error(p: &str, use_regex: bool) -> Option<String> {
    let err = bolttorrent_services::validate_expr(p, use_regex, "pattern").err()?;
    let why = match err.chain().find_map(|c| c.downcast_ref::<regex::Error>()) {
        Some(regex::Error::Syntax(s)) => s
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("error: "))
            .unwrap_or("invalid pattern")
            .to_owned(),
        Some(other) => other.to_string(),
        None => err.root_cause().to_string(),
    };
    Some(if use_regex {
        Lf!("This regular expression has an error: {why}.", "В регулярном выражении ошибка: {why}.")
    } else {
        Lf!(
            "This /regex/ has an error: {why}. Fix it or use plain words.",
            "В этом /выражении/ ошибка: {why}. Исправьте его или напишите просто слова.",
        )
    })
}

/// What is wrong with an episode filter, or None.
pub fn episode_error(f: &str) -> Option<String> {
    (!bolttorrent_services::valid_episode_filter(f)).then(|| {
        L(
            "Write the season, x, then episodes each ending with ; like 1x2;8-15;5;30-;",
            "Напишите сезон, x и эпизоды, каждый с ; на конце, например 1x2;8-15;5;30-;",
        )
        .to_owned()
    })
}

/// `.rr-ed .field`: a 12 px label over a control, 10 px below the one before.
pub(super) fn ed_field(label: &str, control: impl IntoElement, p: &Palette) -> Div {
    div()
        .mt(px(10.))
        .col()
        .gap(px(6.))
        .text(13., 18.)
        .text_color(p.text_2)
        .child(div().text_size(theme::fs(12.)).child(label.to_owned()))
        .child(control)
}

/// A button of `.seg.seg-sm`.
pub(super) fn seg_btn(id: &'static str, label: &str, on: bool, p: &Palette) -> Stateful<Div> {
    let hover = p.text;
    div()
        .id(id)
        .px(px(10.))
        .py(px(3.))
        .rounded(theme::r(6.))
        .text(12., 18.)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .key_stop()
        .map(|d| {
            if on {
                let d = d.text_color(p.text);
                if p.dark {
                    d.bg(p.raise_3)
                } else {
                    d.bg(gpui_kit::white())
                }
            } else {
                d.text_color(p.text_2).hover(move |s| s.text_color(hover))
            }
        })
        .child(label.to_owned())
}

/// `.empty`: a dashed box with an icon, a heading, a line and maybe a button.
pub(crate) fn empty_state(
    g: char,
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    button: Option<AnyElement>,
    p: &Palette,
) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .p(px(24.))
        .border_1()
        .border_dashed()
        .border_color(p.line_2)
        .rounded(theme::r(12.))
        // Still: it shows up with its dialog or a tab, which are motion enough.
        .child(
            div()
                .size(px(60.))
                .rounded(theme::r(16.))
                .bg(p.k.opacity(0.08))
                .border_1()
                .border_color(p.k.opacity(0.18))
                .middle()
                .child(
                    div()
                        .size(px(44.))
                        .rounded(theme::r(11.))
                        .middle()
                        .bg(p.k.opacity(0.15))
                        .text_color(p.k)
                        .child(glyph_el(g, 20.)),
                ),
        )
        .child(
            div()
                .font_family(theme::font_text())
                .text(18., 24.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .text_center()
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(440.))
                .mb(px(6.))
                .text(13., 19.)
                .text_color(p.text_2)
                .text_center()
                .child(text.into()),
        )
        .children(button)
}
