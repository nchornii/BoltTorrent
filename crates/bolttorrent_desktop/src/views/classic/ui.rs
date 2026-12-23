//! The small parts of Classic: its extra tokens, the toolbar buttons, the state of a torrent as colour, icon
//! and word, the progress bar with its figure beside it.

use crate::theme::{KeyStop as _, Words as _};
use gpui_kit::{
    Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{StateName, Torrent},
    i18n::{L, Lf},
    stops::Stop,
    theme::{self, Palette, mix},
};

use super::Probes;

/// The user's text size against the design's: 1 at 100 %, 1.25 at 125 %. Widths made for text
/// (columns, the sidebar, labels) grow with it.
pub fn text_scale() -> f32 {
    theme::fs(16.).as_f32() / 16.
}

/// Records where the element it is put in was drawn, under `key`: a menu hangs from it. Put
/// it in an element that is `relative`.
pub fn probe(probes: Probes, key: &'static str) -> impl IntoElement {
    canvas(
        move |bounds, _, _| {
            probes.borrow_mut().insert(key, bounds);
        },
        |_, _, _, _| {},
    )
    .cover()
}

/// How wide `text` is in the body font at `size` px, its figures as they come. For a text drawn
/// with figures of one width (`theme::tnum`: a row of the table) it is [`figures_w`].
pub fn text_w(window: &mut Window, text: &str, size: f32) -> f32 {
    text_w_in(window, text, size, FontWeight::NORMAL)
}

/// How wide `text` is where its figures are all of one width, as the rows of the table draw them:
/// «11 ч 11 мин» is a good deal wider there than in the font's own figures.
pub fn figures_w(window: &Window, text: &str, size: f32) -> f32 {
    crate::views::tablo::figures_width(window, text, px(size), FontWeight::NORMAL)
}

/// [`text_w`] in another weight.
pub fn text_w_in(window: &mut Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let run = TextRun {
        len: text.len(),
        font: gpui_kit::Font {
            weight,
            ..theme::font_of(theme::font_text())
        },
        color: gpui_kit::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.to_owned().into(), px(size), &[run], None)
        .width
        .as_f32()
}

/// The concept's tokens that the palette has no name for.
#[derive(Clone, Copy)]
pub struct Tok {
    /// `--card`: inputs and outlined buttons.
    pub card: Hsla,
    /// `--card2`: the framed highlight of the sidebar and the pane tabs.
    pub card2: Hsla,
    /// `--sel`: a selected row.
    pub sel: Hsla,
    /// `--hov`: a row under the mouse.
    pub hov: Hsla,
    /// `--btn` / `--btntx`: the primary button.
    pub btn: Hsla,
    pub btn_tx: Hsla,
    /// `--track`: the empty part of a bar.
    pub track: Hsla,
}

pub fn tok(p: &Palette) -> Tok {
    // The theme preset holds them (`theme::Tokens::card` …), so every Classic preset has its own.
    Tok {
        card: p.card,
        card2: p.card2,
        sel: p.sel,
        hov: p.hov,
        btn: p.text,
        btn_tx: p.bg,
        track: p.piece_miss,
    }
}

pub use crate::views::tip::tip;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    /// `.t-pri`: filled with the text colour.
    Primary,
    /// `.t-out`: a card with a hairline.
    Outline,
    /// `.t-b`: text and icon only.
    Plain,
    /// `.t-ic`: a square with an icon.
    Icon,
}

/// The group a button's hit area and its face share.
const BUTTON: &str = "cl-button";

/// A button's resting, hovered and pressed fills, and its ink. The press is the hover one step
/// further, so the two read as one control.
pub fn button_fills(kind: Btn, p: &Palette) -> (Hsla, Hsla, Hsla, Hsla) {
    let t = tok(p);
    let clear = gpui_kit::transparent_black();
    match kind {
        Btn::Primary => (
            t.btn,
            mix(t.btn, p.bg, 0.86),
            mix(t.btn, p.bg, 0.74),
            t.btn_tx,
        ),
        Btn::Outline => (
            t.card,
            mix(p.text, t.card, 0.07),
            mix(p.text, t.card, 0.13),
            p.text,
        ),
        Btn::Plain => (clear, p.raise_2, p.raise_3, p.text),
        Btn::Icon => (clear, p.raise_2, p.raise_3, p.text_2),
    }
}

/// A toolbar button (`.t-b`), 32 px high. A disabled one keeps its place in `--tx3`.
///
/// What it returns is the button's hit area: 40 px high and 3 px wider on each side than the
/// face, reaching into the toolbar's gaps (the negative margin gives the room back, so nothing
/// moves). The face lights up while the pointer is anywhere in it.
pub fn tool_button(
    id: impl Into<SharedString>,
    kind: Btn,
    icon: &str,
    label: Option<&str>,
    enabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (bg, hover_bg, press_bg, fg) = button_fills(kind, p);
    let fg = if enabled { fg } else { p.faint };
    let id: SharedString = id.into();
    let face = div()
        .id(SharedString::from(format!("{id}-face")))
        .flex_shrink_0()
        .h(theme::ctl(32.))
        .rounded(theme::r(8.))
        .middle()
        .gap(px(7.))
        .map(|d| match label {
            Some(_) => d.px(px(11.)),
            None => d.w(theme::ctl(32.)),
        })
        .whitespace_nowrap()
        .text_size(theme::fs(12.5))
        .font_weight(if kind == Btn::Primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .bg(bg)
        .text_color(fg)
        .border_1()
        .border_color(if kind == Btn::Outline {
            p.line_2
        } else {
            gpui_kit::transparent_black()
        })
        .when(enabled, |d| {
            d.group_hover(BUTTON, move |s| s.bg(hover_bg))
                .group_active(BUTTON, move |s| s.bg(press_bg))
        })
        .child(theme::svg_icon_inherit(icon, 16.))
        .when_some(label, |d, l| d.child(l.to_owned()));
    div()
        .id(id)
        .group(BUTTON)
        .flex_shrink_0()
        .flex()
        .items_center()
        .py(px(4.))
        .my(px(-4.))
        .px(px(3.))
        .mx(px(-3.))
        .when(enabled, |d| d.cursor_pointer().key_stop())
        .child(face)
}

/// `.t-vsep`: the rule between groups of the toolbar.
pub fn vsep(p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .w(px(1.))
        .h(px(22.))
        .mx(px(6.))
        .bg(p.line_2)
}

/// `.t-kbd`: a key in a hairline box.
pub fn kbd(text: &str, p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .px(px(5.))
        .rounded(theme::r(5.))
        .border_1()
        .border_color(p.line_2)
        .text(10.5, 15.)
        .text_color(p.text_3)
        .child(text.to_owned())
}

/// How a torrent's state reads in Classic: its colour, icon and word.
pub struct Look {
    pub color: Hsla,
    pub icon: &'static str,
    pub word: &'static str,
    /// The bar of a finished, stopped torrent is the quietest.
    pub dim: bool,
}

pub fn look_of(t: &Torrent, p: &Palette) -> Look {
    let l = |color, icon, word| Look {
        color,
        icon,
        word,
        dim: false,
    };
    if let Some(asked) = t.asked {
        return l(p.gray, crate::views::tablo::ASKED_SVG, crate::present::asked_word(asked));
    }
    match t.state {
        StateName::Downloading => l(p.blue, "circle-arrow-down", L("Downloading", "Качается")),
        StateName::Seeding => l(p.green, "circle-arrow-up", L("Seeding", "Раздаётся")),
        StateName::Done => Look {
            dim: true,
            ..l(p.green, "circle-check", Stop::of(t).map_or("", Stop::word))
        },
        // Issue #9: its check stands where it was paused, and starts over when resumed. The
        // short Russian word fits the Status column as «Пауза» does.
        StateName::Paused if crate::present::check_paused(t) => {
            l(p.gray, "circle-pause", L("Check paused", "Пауза проверки"))
        }
        // The cause, not only the fact (issue #39).
        StateName::Paused => Look {
            dim: t.finished,
            ..l(p.gray, "circle-pause", Stop::of(t).map_or("", Stop::word))
        },
        StateName::Queued => l(p.gray, "clock", L("Queued", "В очереди")),
        StateName::Checking if t.check_waits() => l(
            p.gray,
            crate::views::tablo::CHECK_WAITS_SVG,
            L("Waiting for check", "Ждёт проверки"),
        ),
        StateName::Checking => l(p.amber, "scan-search", L("Checking", "Проверка")),
        StateName::Moving => l(p.amber, "folder-input", L("Moving", "Перенос")),
        StateName::WaitingAdapter => l(p.gray, "unplug", L("No adapter", "Ждёт адаптер")),
        StateName::WaitingNetwork => l(p.gray, "wifi-off", L("No network", "Ждёт сеть")),
        StateName::Loading => l(p.gray, "hourglass", L("Waiting to load", "Ещё не открыта")),
        StateName::Error => {
            let missing = t
                .error
                .as_deref()
                .is_some_and(crate::present::files_missing);
            l(
                p.red,
                "triangle-alert",
                if missing {
                    L("Files missing", "Нет файлов")
                } else {
                    L("Error", "Ошибка")
                },
            )
        }
    }
}

/// The words of the Status column: the state's, and after them what a download says of its files
/// on the disk that are not checked yet (issue #32).
pub fn state_text(t: &Torrent, look: &Look) -> String {
    match crate::present::rest_words(t) {
        Some(unread) if t.state == StateName::Downloading => format!("{} · {unread}", look.word),
        _ => look.word.to_owned(),
    }
}

/// Whether a torrent's icon is the solid one ([`crate::views::tablo::state_solid`]): one waiting
/// its turn for a check stands, as a queued one does.
pub fn solid(t: &Torrent) -> bool {
    crate::views::tablo::state_solid(t.state) && !t.check_waits() && t.asked.is_none()
}

/// The track of a progress bar as a part of the text colour: seen on every ground a row has, also
/// where the ground of a picked one is as dark as the bare parts of other bars.
const TRACK: f32 = 0.13;
/// A bar with nothing left to do is quieter than one that grows: all there and seeding, all there
/// and stopped. A page of finished torrents is not a page of bright bars.
const WHOLE: f32 = 0.58;
const RESTING: f32 = 0.4;
/// The gap between the bar and its figure, and the shortest bar worth drawing.
const BAR_GAP: f32 = 8.;
const BAR_MIN: f32 = 24.;
/// After the figure, before the icon of the next column.
const BAR_END: f32 = 6.;

/// The colour of a bar at `frac` in the state `look`.
pub fn bar_ink(color: Hsla, dim: bool, frac: f32) -> Hsla {
    match (frac >= 1., dim) {
        (false, _) => color,
        (true, false) => color.opacity(WHOLE),
        (true, true) => color.opacity(RESTING),
    }
}

/// How wide the figure of a progress cell is: the same in every row, so the figures stand in one
/// line and the bars end in one.
pub fn figure_w(window: &Window) -> f32 {
    let widest = L("99.9%", "99,9 %");
    crate::views::tablo::figures_width(window, widest, theme::fs(12.5), FontWeight::NORMAL).ceil()
}

/// How long the bar is in a cell `width` px wide beside a figure of `figure` px; none where there is
/// no room for one: the figure says more.
fn bar_w(width: f32, figure: f32) -> Option<f32> {
    Some(width - figure - BAR_GAP - BAR_END).filter(|w| *w >= BAR_MIN)
}

/// `.t-prog`: a bar and its figure beside it, at the cell's right edge. The figure is never on the
/// bar, so it reads the same at every share, in every state and theme.
pub fn progress(frac: f32, text: String, fill: Hsla, width: f32, window: &Window, p: &Palette) -> Div {
    let frac = frac.clamp(0., 1.);
    let figure = figure_w(window);
    let h = bar_h();
    let nothing = text == "—";
    let bar = bar_w(width, figure).map(|w| {
        div()
            .relative()
            .flex_shrink_0()
            .w(px(w))
            .h(px(h))
            .rounded_full()
            .bg(p.text.opacity(TRACK))
            .when(frac > 0., |d| {
                // The least that is there is a dot, never nothing.
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .w(px((w * frac).max(h)))
                        .rounded_full()
                        .bg(fill),
                )
            })
    });
    let barred = bar.is_some();
    div()
        .w(px(width))
        .flex()
        .items_center()
        .justify_between()
        .children(bar)
        .child(
            div()
                .rest()
                .when(barred, |d| d.pr(px(BAR_END)))
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .text_color(if nothing { p.text_3 } else { p.text })
                .child(text),
        )
}

/// How thick a progress bar is.
fn bar_h() -> f32 {
    super::size::part(6., 5.)
}

/// `s` in the reader's quotation marks: «…» in Russian, “…” in English.
pub fn quoted(s: &str) -> String {
    Lf!("“{s}”", "«{s}»")
}

pub use crate::format::grouped;

/// Two decimals with the reader's decimal mark: "0,00" / "12.04".
pub fn two(v: f64) -> String {
    if !v.is_finite() {
        return "∞".to_owned();
    }
    // Hundredths of a thousand say nothing, and the column has no room for them.
    let s = format!("{v:.*}", if v < 1000. { 2 } else { 0 });
    crate::format::decimal(s)
}

/// The colour of a category's tag, steady for its name.
pub fn cat_color(name: &str, p: &Palette) -> Hsla {
    const DARK: [u32; 6] = [0xa78bfa, 0x60a5fa, 0xf59e0b, 0xf472b6, 0x34d399, 0xfb7185];
    const LIGHT: [u32; 6] = [0x8b5cf6, 0x3b82f6, 0xf59e0b, 0xec4899, 0x10b981, 0xf43f5e];
    let h = name
        .bytes()
        .fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let i = (h % 6) as usize;
    gpui_kit::rgb(if p.dark { DARK[i] } else { LIGHT[i] }).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{i18n::{Lang, TEST_LOCK, set_lang}, theme::contrast};

    #[test]
    fn numbers_read_the_local_way() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        assert_eq!(grouped(1063), "1\u{a0}063");
        assert_eq!(two(0.0), "0,00");
        set_lang(Lang::En);
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(grouped(999), "999");
        assert_eq!(two(12.044), "12.04");
    }

    /// «Ждёт проверки» in the Status column is told from «В очереди», «Ещё не открыта» and
    /// «Проверка» by its icon alone, and the icon is in the set.
    #[test]
    fn waiting_for_a_check_has_an_icon_of_its_own() {
        use crate::{api::Kind, views::list::sort::tests::torrent};
        let preset = theme::PRESETS
            .iter()
            .find(|p| p.look == crate::prefs::Look::Classic)
            .unwrap();
        let p = Palette::of(&preset.tokens, preset.dark, Kind::Intake, false, preset.look, None);
        let icon = |state, fraction| {
            let mut t = torrent("Nature", Kind::Intake, state);
            t.check_fraction = fraction;
            look_of(&t, &p).icon
        };
        let waits = icon(StateName::Checking, None);
        assert_ne!(waits, icon(StateName::Queued, None));
        assert_ne!(waits, icon(StateName::Loading, None));
        assert_ne!(waits, icon(StateName::Checking, Some(0.37)));
        let path = format!("icons/{waits}.svg");
        assert!(crate::icons::find(&path).is_some(), "the icon set has no {path}");
    }

    /// The figure of a progress cell reads on every ground a row has, and its bar is told from the
    /// bare track on it: while it grows, when it is all there, and when it rests; in every preset.
    #[test]
    fn a_progress_cell_reads_on_every_row() {
        let over = |top: Hsla, under: Hsla| mix(gpui_kit::Hsla { a: 1., ..top }, under, top.a);
        for preset in theme::PRESETS
            .iter()
            .filter(|p| p.look == crate::prefs::Look::Classic)
        {
            let p = Palette::of(&preset.tokens, preset.dark, crate::api::Kind::Air, false, preset.look, None);
            let stripe = over(p.text.opacity(if p.dark { 0.022 } else { 0.026 }), p.bg);
            for (row, ground) in [("plain", p.bg), ("striped", stripe), ("hovered", p.hov), ("picked", p.sel)] {
                let at = format!("{} {row}", preset.key);
                assert!(contrast(p.text, ground) >= 7., "{at}: the figure");
                let track = over(p.text.opacity(TRACK), ground);
                assert!(contrast(track, ground) >= 1.2, "{at}: the track");
                for color in [p.blue, p.green, p.gray, p.amber, p.red] {
                    for (dim, frac, least) in [(false, 0.5, 1.6), (false, 1., 1.3), (true, 1., 1.2)] {
                        let bar = over(bar_ink(color, dim, frac), track);
                        let c = contrast(bar, track);
                        assert!(c >= least, "{at}: {color:?} at {frac}, dim {dim}: {c:.2}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_cell_too_narrow_for_both_keeps_the_figure() {
        assert_eq!(bar_w(128., 44.), Some(70.));
        assert_eq!(bar_w(82., 44.), Some(BAR_MIN));
        assert_eq!(bar_w(81., 44.), None);
        assert_eq!(bar_w(36., 44.), None);
    }
}
