//! «Что починить» (round 14, idea 1): everything that is wrong now, in both networks, each with
//! the button that mends it. A badge with their number stands in Tablo's title bar and at the
//! head of Classic's status bar; a press opens the list over whatever tab is open.
//!
//! [`collect`] reads the troubles from the snapshot and the journal and knows nothing of the
//! window; [`FixesView`] draws the list and runs the buttons. Once mended a trouble is not in the
//! next snapshot, and its line goes. One the user can live with is put away by «Скрыть» (round
//! 25): it leaves the badge's count and waits at the foot of the list, under «Скрытые», until it
//! is brought back. A tracker stays hidden for good; anything else until it is mended, so that
//! the next time it happens is told again.
//!
//! In `fixes/`: `found` (what is wrong; no window), `view` (the list and the badge), `hidden` (what the
//! user put away).

mod found;
mod hidden;
mod view;
#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use gpui_kit::{
    AnyElement, AsyncApp, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    canvas, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{
        EngineEvent, EventKind, IntakeLink, Kind, Link, PauseReason, Snapshot, StateName, Torrent,
    },
    app::CloseTop,
    format::{bytes, clock, duration, when},
    i18n::{L, Lf, plural},
    model::{AppModel, SettingsSection, ToastAction, ToastTone},
    motion,
    prefs::Look,
    present::{after_colon, engine_text, files_gone, files_missing, human_error},
    theme::{self, KeyStop as _, Palette, size as sz},
    trouble,
    views::{
        classic::status_h,
        details,
        dialogs::{again, inert_cover, press_shade, scroll_thumb, tip},
    },
};

pub use found::{Act, Tone, hidden, hidden_text, of};
use found::{Fix, FixAct, for_good, of_with, split, SETTLE_SECS};
pub(crate) use found::{disk_full, disk_of};
pub use view::{FixesView, badge_colors, badge_probe, badge_tip, count_text, press_badge, tally};
