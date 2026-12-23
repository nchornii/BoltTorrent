//! What the panel is built from: its sections and rows, its buttons, and what the wide one at the foot does.

use super::*;
use crate::theme::Words as _;

/// The width of a fact's label.
const LABEL_W: f32 = 96.;

/// A section: its heading (and what goes at its right), then its body.
pub(in crate::views::details) fn sec(title: &str, right: Option<AnyElement>, top: f32, p: &Palette) -> Div {
    sec_with(title, None, right, top, p)
}

/// [`sec`] with a «?» after its title.
pub(super) fn sec_with(
    title: &str,
    help: Option<Explain>,
    right: Option<AnyElement>,
    top: f32,
    p: &Palette,
) -> Div {
    div().mt(px(top)).col().gap(px(8.)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .row(4.)
                    .child(
                        div()
                            .text_size(theme::fs(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(title.to_owned()),
                    )
                    .children(help),
            )
            .children(right),
    )
}

/// The rows of a section of facts: label and value, hairlines between them.
pub(in crate::views::details) fn rows(items: Vec<AnyElement>, p: &Palette) -> Div {
    div()
        .col()
        .border_t_1()
        .border_color(p.line)
        .children(items)
}

pub(in crate::views::details) fn row(label: &str, value: impl IntoElement, p: &Palette) -> Div {
    row_with(label, None, value, p)
}

/// [`row`] with a «?» after its label.
/// The width of the labels' column, in the user's text size: «Доступность» with its «?» at 125 %
/// lay over its value.
pub(in crate::views::details) fn label_w() -> f32 {
    (LABEL_W * text_scale() * longer(&[("Availability", "Доступность")])).round()
}

pub(super) fn row_with(
    label: &str,
    help: Option<Explain>,
    value: impl IntoElement,
    p: &Palette,
) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(12.))
        .min_h(px(31.))
        .py(px(6.))
        .border_b_1()
        .border_color(p.line)
        .text(12.5, 17.)
        .child(
            div()
                .w(px(label_w()))
                .flex_shrink_0()
                .flex()
                .items_start()
                .gap(px(2.))
                .text_color(p.text_2)
                .child(label.to_owned())
                .children(help.map(|h| div().my(px(1.)).child(h))),
        )
        .child(
            div()
                .rest()
                .text_color(p.text)
                .font_features(theme::tnum())
                .child(value),
        )
}

/// A line of a section with buttons at its end. In a column this narrow (`tight`) the label
/// stands over it: beside it two letters of the folder were left.
pub(in crate::views::details) fn line(
    label: &str,
    value: AnyElement,
    buttons: Vec<AnyElement>,
    tight: bool,
    p: &Palette,
) -> AnyElement {
    let label = div().flex_shrink_0().text_color(p.text_2).child(label.to_owned());
    let value = div().rest().child(value);
    let line = div()
        .min_h(px(36.))
        .py(px(4.))
        .border_b_1()
        .border_color(p.line)
        .text_size(theme::fs(12.5));
    if tight {
        line.col().child(label).child(
            div().row(10.).child(value).children(buttons),
        )
    } else {
        // The gap of `row`: the values of all the sections stand on one edge.
        line.row(12.)
            .child(label.w(px(label_w())))
            .child(value)
            .children(buttons)
    }
    .into_any_element()
}

/// A path or a hash, the whole of it in the tooltip.
pub(in crate::views::details) fn mono(id: &'static str, s: String, p: &Palette) -> AnyElement {
    div()
        .id(id)
        .truncate()
        .font_family(theme::font_mono())
        .text_size(theme::fs(11.5))
        .text_color(p.text)
        .child(s.clone())
        .tooltip(ui::tip(s))
        .into_any_element()
}

/// A 28 px icon button with an icon of the set.
pub(in crate::views::details) fn ib(id: String, icon: &str, tip: &str, p: &Palette) -> Stateful<Div> {
    let (hover_bg, hover_fg) = (p.raise_2, p.text);
    let press = p.raise_3;
    div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .flex_shrink_0()
        .size(px(28.))
        .rounded(theme::r(8.))
        .middle()
        .text_color(p.text_2)
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .active(move |s| s.bg(press).text_color(hover_fg))
        .child(theme::svg_icon_inherit(icon, 16.))
        .tooltip(ui::tip(tip.to_owned()))
}

/// A round 40 px button; a play triangle sits a pixel toward its point.
pub(in crate::views::details) fn round(id: String, g: char, p: &Palette) -> Stateful<Div> {
    let (hover_bg, hover_fg) = (p.raise_3, p.text);
    let press = anim::pressed(hover_bg, hover_fg);
    div()
        .id(SharedString::from(id))
        .flex_shrink_0()
        .size(px(40.))
        .rounded_full()
        .bg(p.raise_2)
        .middle()
        .when(g == glyph::PLAY, |d| d.pl(px(1.)))
        .text_color(p.text_2)
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .active(move |s| s.bg(press).text_color(hover_fg))
        .child(theme::icon_inherit(g, 16.))
}

/// The disc at the head of the wide button, and the room round it.
const DISC: f32 = 30.;

const DISC_PAD: f32 = 5.;

/// What stands round the words of Pause and Resume: the disc, its gap and the button's padding.
pub(in crate::views::details) const PLAYER_FACE: f32 = DISC_PAD + DISC + 10. + 16.;

/// The wide 40 px button of the foot. Loud ([`MainAct::loud`]): the accent with its ink. Pause
/// and Resume are a key of a player: a filled pill with the sign on a disc of its own, light for
/// Pause, the accent for Resume, and at its end what the press would stop or start (`tail`).
/// No outline: the fill says it is a button.
pub(in crate::views::details) fn main_button(
    id: String,
    act: MainAct,
    label: &str,
    tail: Option<String>,
    p: &Palette,
) -> Stateful<Div> {
    let loud = act.loud();
    let (bg, fg, hover, disc) = match act {
        MainAct::OpenFolder | MainAct::Mend | MainAct::Again | MainAct::Rest => (
            p.k,
            p.k_ink,
            theme::mix(p.k, gpui_kit::white(), 0.88),
            None,
        ),
        MainAct::Pause => (p.raise_3, p.text, p.text.opacity(0.17), Some((p.text, p.bg_2))),
        MainAct::Resume => (p.k.opacity(0.16), p.text, p.k.opacity(0.24), Some((p.k, p.k_ink))),
    };
    let press = anim::pressed(hover, fg);
    let sign = theme::icon_inherit(act.glyph(), 16.);
    div()
        .id(SharedString::from(id))
        .rest()
        .h(px(40.))
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .flex()
        .items_center()
        .map(|d| match disc {
            Some(_) => d.pl(px(DISC_PAD)).pr(px(16.)).gap(px(10.)),
            None => d.justify_center().px(px(12.)).gap(px(7.)),
        })
        .text_size(theme::fs(13.))
        .font_weight(if loud {
            FontWeight::BOLD
        } else {
            FontWeight::SEMIBOLD
        })
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(theme::key_wash)
        .key_spot()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(press))
        .child(match disc {
            Some((ground, ink)) => div()
                .flex_shrink_0()
                .size(px(DISC))
                .rounded_full()
                .bg(ground)
                .text_color(ink)
                .middle()
                .when(act == MainAct::Resume, |d| d.pl(px(1.)))
                .child(sign),
            None => sign,
        })
        .child(div().min_w_0().truncate().child(label.to_owned()))
        .when_some(tail, |d, tail| {
            d.child(
                div()
                    .ml_auto()
                    .flex_shrink_0()
                    .text_size(theme::fs(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .font_features(theme::tnum())
                    .text_color(p.text_2)
                    .child(tail),
            )
        })
}

/// What the wide button at the foot of the panel does: it follows the torrent's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainAct {
    Pause,
    Resume,
    /// A finished download that stands: its files are what is left to look at. «Продолжить
    /// раздачу» moves into «⋯» (the row menu's first line).
    OpenFolder,
    /// A torrent in error: the way out its error names (`DetailsView::mend`).
    Mend,
    /// A file from a link (issue #46) that failed: its server is asked again.
    Again,
    /// A download pointed at a folder that holds a part of its files: "Download the rest here"
    /// (it does not resume without being told so, issue #14).
    Rest,
}

/// `shown_tabs` of this torrent; a file from a link (issue #46) has its own few.
pub(in crate::views::details) fn tabs_of(t: &Torrent, files: Option<usize>, sources: bool) -> Vec<DetailsTab> {
    match t.direct {
        Some(_) => super::super::direct::TABS.to_vec(),
        None => shown_tabs(files, sources),
    }
}

impl MainAct {
    pub fn of(t: &Torrent) -> Self {
        let paused = matches!(t.state, StateName::Paused | StateName::Done);
        if t.state == StateName::Error && t.direct.is_some() {
            MainAct::Again
        } else if t.state == StateName::Error {
            MainAct::Mend
        } else if t.found_part.is_some() {
            MainAct::Rest
        } else if paused && t.kind == Kind::Intake && t.finished {
            MainAct::OpenFolder
        } else if paused {
            MainAct::Resume
        } else {
            MainAct::Pause
        }
    }

    /// All of it in the accent only when there is something to do; Pause and Resume are never
    /// the loudest thing on screen.
    pub fn loud(self) -> bool {
        matches!(self, MainAct::OpenFolder | MainAct::Mend | MainAct::Again | MainAct::Rest)
    }

    pub fn glyph(self) -> char {
        match self {
            MainAct::Pause => glyph::PAUSE,
            MainAct::Resume => glyph::PLAY,
            MainAct::OpenFolder | MainAct::Mend => glyph::FOLDER_OPEN,
            MainAct::Rest | MainAct::Again => glyph::DOWNLOAD,
        }
    }
}

/// The user's text size against the design's (1.0 at 100 %, 1.25 at 125 %).
pub fn text_scale() -> f32 {
    theme::fs(16.).as_f32() / 16.
}
