//! Tablo's details panel: the selected torrent in the right column, where the inspector stood
//! (round 8, «Панель»). The list stays in view
//! and ↑ ↓ there change the torrent; the panel follows the selection. A click in the panel gives
//! it the focus: Esc then closes its own select or menu first, and ↑ ↓ go on to the list.
//!
//! Top: the kind and what it is, the name, the state in a line, the big copies figure (the
//! share while it downloads) with sent, size and peers beside it. Underline tabs: Overview
//! (the upload chart from the half hour to the month, the copy milestones, the facts, where it
//! lies, the .torrent file), Journal, Peers, Trackers, Files (only with more than one file),
//! Options. Bottom: round buttons and the wide button, whose label follows the state
//! ([`MainAct`]); only a finished download's «Открыть папку» and an error's way out are lit
//! with the accent (round 13, «Ярко только по делу»).
//!
//! In `panel/`: `frame` (the pages, the head, the tabs, the foot), `status` (the state's words and
//! figures), `parts` (sections, rows, buttons), `overview` and `about` («Обзор»), `peers`.

mod status;
mod parts;
mod frame;
mod peers;
mod overview;
mod about;

use std::rc::Rc;

use crate::theme::KeyStop as _;
use gpui_kit::{
    AnimationExt as _, AnyElement, ClickEvent, ClipboardItem, Context, Div, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div, point, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{ContentHint, CopyMark, Kind, StateName, Torrent},
    format::{ago, bytes, duration, local, percent, ratio, speed},
    i18n::{L, Lf, count, longer},
    miles::{self, Place, Rank, left_to, mile},
    model::{DetailsTab, UiEvent},
    present::copies,
    stops::Stop,
    theme::{self, Palette, glyph},
    views::explain::{Explain, Term},
    views::tablo::{
        anim,
        figure::{figure, split_sign, with_unit},
        figures_width, meters,
    },
};

use super::{DetailsView, OnPick, Popup, trackers::tracker_sub, ui, ui::text_width, unix_now};

#[cfg(test)]
pub(crate) use status::status_words;
use status::{content_word, status, STATUS_DOT, STATUS_GAP};
pub(in crate::views::details) use status::head_figures;
pub(in crate::views::details) use parts::{
    ib, label_w, line, main_button, mono, round, row, rows, sec, tabs_of, PLAYER_FACE,
};
use parts::{row_with, sec_with};
pub use parts::{MainAct, text_scale};
use frame::shown_tabs;
pub(in crate::views::details) use about::added_words;

const UNIT: f32 = 14.;

#[cfg(test)]
mod tests {
    use super::*;
    use super::peers::shown_address;
    use super::frame::{strip_width, tabs_beside_more};

    #[test]
    fn the_day_it_was_added_is_said_once() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(crate::i18n::Lang::Ru);
        let now = 1_800_000_000;
        let days = |s: &str| ["сегодня", "вчера", "янв"].iter().filter(|d| s.contains(**d)).count();
        for back in [10, 600, 3 * 3600, 20 * 3600, 5 * 86_400] {
            let said = added_words(now - back, now);
            assert!(days(&said) <= 1 && !said.contains('·'), "{said}");
        }
        assert!(added_words(now - 3 * 3600, now).contains(" в "), "the hour, while it says something");
        crate::i18n::set_lang(crate::i18n::Lang::En);
    }

    #[test]
    fn a_peer_goes_by_its_address_without_the_port() {
        let of = |addr: &str, host: Option<&str>| {
            shown_address(&crate::api::PeerDetail {
                addr: addr.into(),
                host: host.map(Into::into),
                ..Default::default()
            })
        };
        assert_eq!(of("213.31.170.240:51413", Some("213-31-170-240.pool.example")), "213.31.170.240");
        assert_eq!(of("[2001:db8::7]:6881", None), "2001:db8::7");
        assert_eq!(of("cpfrxck5abcqrkq.b32.i2p", Some("cpfrxck5…qrkq.b32.i2p")), "cpfrxck5…qrkq.b32.i2p");
        assert_eq!(of("odd", None), "odd");
    }

    #[test]
    fn files_have_a_tab_only_when_there_are_several() {
        assert!(!shown_tabs(None, false).contains(&DetailsTab::Files));
        assert!(!shown_tabs(Some(1), false).contains(&DetailsTab::Files));
        // A torrent without HTTP sources has no tab of them.
        assert!(!shown_tabs(Some(1), false).contains(&DetailsTab::Sources));
        assert!(shown_tabs(Some(1), true).contains(&DetailsTab::Sources));
        assert!(shown_tabs(Some(3), false).contains(&DetailsTab::Files));
        assert_eq!(
            shown_tabs(Some(1), false)[..2],
            [DetailsTab::Overview, DetailsTab::Journal]
        );
        assert_eq!(shown_tabs(Some(3), false)[1], DetailsTab::Files, "wanted most after it");
    }

    /// In a narrow column the words stay words: the open tab always, the others by how often
    /// they are wanted, in the strip's own order.
    #[test]
    fn what_does_not_fit_goes_under_more() {
        use DetailsTab::*;
        let tabs = DetailsTab::SHOWN.map(|k| (k, 50.));
        // 40 for «Ещё», then 60 for each with its gap.
        let of = |open, room| tabs_beside_more(&tabs, open, 10., 40., room);
        assert_eq!(of(Overview, 220.), [Overview, Files, Options]);
        assert_eq!(of(Overview, 219.), [Overview, Files]);
        assert_eq!(of(Journal, 220.), [Overview, Files, Journal]);
        assert_eq!(of(Sources, 100.), [Sources]);
        assert_eq!(of(Sources, 10.), [Sources], "whatever the room");
        assert_eq!(of(Overview, 460.).len(), 7);
        assert_eq!(strip_width(&tabs, 10.), 410.);
        // A torrent of one file has no such tab, and none stands in for it.
        let one: Vec<_> = tabs.into_iter().filter(|t| t.0 != Files).collect();
        assert_eq!(tabs_beside_more(&one, Overview, 10., 40., 220.), [Overview, Peers, Options]);
    }

    /// «Ярко только по делу»: the wide button names what it does now, and only a finished
    /// download's folder and an error's way out wear the accent.
    #[test]
    fn the_wide_button_follows_the_state_and_is_loud_only_when_needed() {
        use crate::views::list::sort::tests::torrent;
        let at = |kind, state, finished| {
            let mut t = torrent("x", kind, state);
            t.finished = finished;
            MainAct::of(&t)
        };
        assert_eq!(at(Kind::Intake, StateName::Downloading, false), MainAct::Pause);
        assert_eq!(at(Kind::Intake, StateName::Queued, false), MainAct::Pause);
        assert_eq!(at(Kind::Intake, StateName::Paused, false), MainAct::Resume);
        assert_eq!(at(Kind::Intake, StateName::Seeding, true), MainAct::Pause);
        assert_eq!(at(Kind::Intake, StateName::Paused, true), MainAct::OpenFolder);
        assert_eq!(at(Kind::Intake, StateName::Done, true), MainAct::OpenFolder);
        assert_eq!(at(Kind::Air, StateName::Seeding, true), MainAct::Pause);
        // Air's files are its own: a stopped seed starts again.
        assert_eq!(at(Kind::Air, StateName::Paused, true), MainAct::Resume);
        assert_eq!(at(Kind::Air, StateName::Error, true), MainAct::Mend);
        assert_eq!(at(Kind::Intake, StateName::Error, false), MainAct::Mend);
        // A part of its files found in a folder: it goes on only by downloading the rest there.
        let mut part = torrent("p", Kind::Intake, StateName::Paused);
        part.found_part = Some(Default::default());
        assert_eq!(MainAct::of(&part), MainAct::Rest);
        for (act, loud) in [
            (MainAct::Pause, false),
            (MainAct::Resume, false),
            (MainAct::OpenFolder, true),
            (MainAct::Mend, true),
            (MainAct::Rest, true),
        ] {
            assert_eq!(act.loud(), loud, "{act:?}");
        }
    }
}
