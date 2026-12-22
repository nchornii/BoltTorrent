//! The small parts of Classic: its extra tokens, the toolbar buttons, the state of a torrent as colour, icon
//! and word, the progress bar with its figure on it.

use crate::theme::KeyStop as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyView, App, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas,
    div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{StateName, Torrent},
    i18n::{L, Lang, lang},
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
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// How wide `text` is in the body font at `size` px: whether a name fits its cell.
pub fn text_w(window: &mut Window, text: &str, size: f32) -> f32 {
    text_w_in(window, text, size, FontWeight::NORMAL)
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
            ..gpui_kit::font(theme::font_text())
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

/// A tooltip with one line of text.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text: SharedString = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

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
        .flex()
        .items_center()
        .justify_center()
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
        .text_size(theme::fs(10.5))
        .line_height(theme::fs(15.))
        .text_color(p.text_3)
        .child(text.to_owned())
}

/// How a torrent's state reads in Classic: its colour, icon and word.
pub struct Look {
    pub color: Hsla,
    pub icon: &'static str,
    pub word: &'static str,
    /// The bar of a finished, stopped torrent is paler.
    pub dim: bool,
}

pub fn look_of(t: &Torrent, p: &Palette) -> Look {
    let l = |color, icon, word| Look {
        color,
        icon,
        word,
        dim: false,
    };
    match t.state {
        StateName::Downloading => l(p.blue, "circle-arrow-down", L("Downloading", "Качается")),
        StateName::Seeding => l(p.green, "circle-arrow-up", L("Seeding", "Раздаётся")),
        StateName::Done => Look {
            dim: true,
            ..l(p.green, "circle-check", Stop::Limit.word())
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
        StateName::Loading => l(p.gray, "hourglass", L("Waiting to load", "Ещё не открыт")),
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
    crate::views::tablo::state_solid(t.state) && !t.check_waits()
}

/// The near-black ink of a light fill.
const DARK_INK: u32 = 0x111113;

/// The relative luminance of `c` (WCAG): what a contrast is measured with.
fn luminance(c: Hsla) -> f32 {
    let rgb = c.to_rgb();
    let lin = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b)
}

/// The contrast ratio of two colours, 1 to 21.
fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever contrasts more with `c`.
pub fn ink_on(c: Hsla) -> Hsla {
    let (white, dark) = (gpui_kit::white(), Hsla::from(gpui_kit::rgb(DARK_INK)));
    if contrast(dark, c) > contrast(white, c) {
        dark
    } else {
        white
    }
}

/// The figure of a bar in two parts, cut where the fill ends: from the bar's start to `edge` it
/// lies on the fill and takes the fill's ink, from there on it lies on the bare track and takes
/// the text colour. Each part is the colour that reads best on what is under it, wherever the
/// edge runs through the figure, whatever the fill's colour.
fn figure_parts(edge: f32, width: f32, fill: Hsla, text: Hsla) -> [(f32, f32, Hsla); 2] {
    let edge = edge.clamp(0., width);
    [(0., edge, ink_on(fill)), (edge, width, text)]
}

/// `.t-prog`: a 16 px bar with its figure in the middle. `fill` is the colour as it shows
/// (opaque). The figure is drawn twice, each copy cut to its part of the bar
/// ([`figure_parts`]): dark or white on the fill, the text colour on the bare track, so the
/// figure reads at every share, also where the fill's edge runs under its digits.
pub fn progress(frac: f32, text: String, fill: Hsla, width: f32, p: &Palette) -> Div {
    let t = tok(p);
    let frac = frac.clamp(0., 1.);
    let [on_fill, on_track] = figure_parts(width * frac, width, fill, p.text);
    // The whole figure, centred in the whole bar, `shift` px left of its part's start; its
    // part cuts it.
    let label = |c: Hsla, shift: f32| {
        div()
            .absolute()
            .top_0()
            .left(px(-shift))
            .w(px(width))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .text_size(theme::fs(10.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c)
            .child(text.clone())
    };
    let part = |(from, to, ink): (f32, f32, Hsla)| {
        div()
            .absolute()
            .top_0()
            .left(px(from))
            .w(px(to - from))
            .h_full()
            .overflow_hidden()
            .child(label(ink, from))
    };
    div()
        .relative()
        .w(px(width))
        .h(px(16.))
        .rounded(theme::r(5.))
        .bg(t.track)
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w(px(on_fill.1))
                .rounded(theme::r(5.))
                .bg(fill),
        )
        .child(part(on_track))
        .child(part(on_fill))
}

/// `s` in the reader's quotation marks: «…» in Russian, “…” in English.
pub fn quoted(s: &str) -> String {
    match lang() {
        Lang::Ru => format!("«{s}»"),
        Lang::En => format!("“{s}”"),
    }
}

/// A number with its thousands apart: "1 063" / "1,063".
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let sep = match lang() {
        Lang::Ru => '\u{a0}',
        Lang::En => ',',
    };
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

/// Two decimals with the reader's decimal mark: "0,00" / "12.04".
pub fn two(v: f64) -> String {
    if !v.is_finite() {
        return "∞".to_owned();
    }
    // Hundredths of a thousand say nothing, and the column has no room for them.
    let s = format!("{v:.*}", if v < 1000. { 2 } else { 0 });
    match lang() {
        Lang::Ru => s.replace('.', ","),
        Lang::En => s,
    }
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
    use crate::i18n::{TEST_LOCK, set_lang};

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

    #[test]
    fn ink_follows_the_fill() {
        let dark = Hsla::from(gpui_kit::rgb(DARK_INK));
        assert_eq!(ink_on(gpui_kit::white()), dark);
        assert_eq!(
            ink_on(Hsla::from(gpui_kit::rgb(0x2563eb))),
            gpui_kit::white()
        );
        // The paused grey of the dark theme: white on it was faint.
        assert_eq!(ink_on(Hsla::from(gpui_kit::rgb(0x8b8b94))), dark);
    }

    /// «Ждёт проверки» in the Status column is told from «В очереди», «Ещё не открыт» and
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

    /// Every part of the figure reads on what is under it, in every preset of both themes, at
    /// every share: the part on the fill against the fill (each state's colour, and paler for a
    /// finished, stopped torrent), the part on the track against the track, also while the
    /// fill's edge runs through the digits.
    #[test]
    fn progress_figure_reads_at_every_fill() {
        let (width, label_w) = (128., 34.);
        let (from, to) = ((width - label_w) / 2., (width + label_w) / 2.);
        for preset in theme::PRESETS
            .iter()
            .filter(|p| p.look == crate::prefs::Look::Classic)
        {
            let p = Palette::of(
                &preset.tokens,
                preset.dark,
                crate::api::Kind::Air,
                false,
                preset.look,
                None,
            );
            let track = tok(&p).track;
            let fills = [p.blue, p.green, p.gray, p.amber, p.red];
            let dimmed = fills.map(|c| mix(c, track, 0.55));
            for fill in fills.into_iter().chain(dimmed) {
                for edge in [0., from - 1., from + 3., width / 2., to - 3., to + 1., width] {
                    let [on_fill, on_track] = figure_parts(edge, width, fill, p.text);
                    // The two parts meet at the edge and cover the bar.
                    assert_eq!((on_fill.0, on_fill.1, on_track.0, on_track.1), (0., edge, edge, width));
                    assert!(
                        contrast(on_fill.2, fill) >= 4.,
                        "{} {fill:?} at {edge}: on the fill",
                        preset.key
                    );
                    assert!(
                        contrast(on_track.2, track) >= 4.5,
                        "{} at {edge}: on the track",
                        preset.key
                    );
                }
            }
        }
    }
}
