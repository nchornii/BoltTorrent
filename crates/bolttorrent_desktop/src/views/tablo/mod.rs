//! Tablo's own parts, shared by its views: the numbers ([`figure`]), the solid bars and columns
//! ([`meters`]), the motion its views share ([`anim`]) and the state icons.

pub mod anim;
pub mod figure;
pub mod glance;
pub mod meters;

use gpui_kit::{FontWeight, Hsla, Pixels, SharedString, TextRun, Window};

use crate::{
    api::{StateName, Torrent},
    theme,
};

/// How wide `text` is drawn in the text font at `size` and `weight`: to tell whether a name is
/// cut short, and which parts of a row of controls still fit before it is laid out.
pub fn text_width(window: &Window, text: &str, size: Pixels, weight: FontWeight) -> f32 {
    let mut f = theme::font_of(theme::font_text());
    f.weight = weight;
    let run = TextRun {
        len: text.len(),
        font: f,
        color: gpui_kit::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line =
        window
            .text_system()
            .shape_line(SharedString::from(text.to_owned()), size, &[run], None);
    f32::from(line.width)
}

/// [`text_width`] of a text with tabular figures: each of them is as wide as a nought.
pub fn figures_width(window: &Window, text: &str, size: Pixels, weight: FontWeight) -> f32 {
    let text = text.replace(|c: char| c.is_ascii_digit(), "0");
    text_width(window, &text, size, weight)
}

/// The icon of a torrent's state (the rows, the drawer's header).
pub fn state_svg(state: StateName) -> &'static str {
    match state {
        StateName::Error => "triangle-alert",
        StateName::Checking => "scan-search",
        StateName::Moving => "folder-input",
        StateName::Paused => "circle-pause",
        StateName::Queued => "clock",
        StateName::WaitingAdapter => "unplug",
        StateName::WaitingNetwork => "wifi-off",
        StateName::Loading => "hourglass",
        StateName::Downloading => "circle-arrow-down",
        StateName::Seeding => "circle-arrow-up",
        StateName::Done => "circle-check",
    }
}

/// Whether the state's icon is the solid one: the torrent is at work, or has an error to look at.
/// One that stands (paused, queued, waiting, done) keeps the line.
pub fn state_solid(state: StateName) -> bool {
    matches!(
        state,
        StateName::Downloading
            | StateName::Seeding
            | StateName::Checking
            | StateName::Moving
            | StateName::Error
    )
}

/// The icon of a download waiting its turn for a check, in both looks: the check's magnifier
/// over the lines of a list, «в очереди проверок». It stands (the outline), where the check's own
/// (`scan-search`) works, and it is not the clock of one queued to download.
pub const CHECK_WAITS_SVG: &str = "text-search";

/// What was asked of it waits for its turn (issue #50), in both looks.
pub const ASKED_SVG: &str = "hourglass";

/// The icon of a torrent in the list and whether it is the solid one: its state's, but
/// [`CHECK_WAITS_SVG`] while it waits its turn for a check (it stands, as Classic draws it).
pub fn torrent_svg(t: &Torrent) -> (&'static str, bool) {
    if t.asked.is_some() {
        return (ASKED_SVG, false);
    }
    if t.check_waits() {
        return (CHECK_WAITS_SVG, false);
    }
    (state_svg(t.state), state_solid(t.state))
}

/// The icon of a torrent in the list ([`torrent_svg`]).
pub fn torrent_icon(t: &Torrent, size: f32, color: Hsla) -> gpui_kit::Div {
    let (svg, solid) = torrent_svg(t);
    theme::svg_icon_as(svg, size, color, solid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_icon_is_bundled() {
        use StateName::*;
        for s in [
            Error,
            Checking,
            Moving,
            Paused,
            Queued,
            WaitingAdapter,
            WaitingNetwork,
            Downloading,
            Seeding,
            Done,
        ] {
            let path = format!("icons/{}.svg", state_svg(s));
            assert!(crate::icons::find(&path).is_some(), "the icon set has no {path}");
        }
    }

    /// A download waiting its turn for a check is told from one queued to download, from one
    /// waiting to be loaded and from one being checked by its icon alone.
    #[test]
    fn waiting_for_a_check_has_an_icon_of_its_own() {
        use crate::{api::Kind, views::list::sort::tests::torrent};
        let waits = torrent("Nature", Kind::Intake, StateName::Checking);
        assert!(waits.check_waits());
        let (svg, solid) = torrent_svg(&waits);
        assert!(!solid, "it stands");
        for other in [StateName::Queued, StateName::Loading, StateName::Checking] {
            assert_ne!(svg, state_svg(other), "{other:?}");
        }
        let path = format!("icons/{svg}.svg");
        assert!(crate::icons::find(&path).is_some(), "the icon set has no {path}");
        let mut checked = waits.clone();
        checked.check_fraction = Some(0.37);
        assert_eq!(torrent_svg(&checked), ("scan-search", true));
    }
}
