//! How a torrent reads in the list: its colour and its one-line story (ui/src/app/present.ts).
//!
//! In `present/`: `state` (what a torrent does, in a line), `errors` (what the engine says, in the reader's
//! words), `events` (the journal's).

mod state;
mod errors;
mod events;
#[cfg(test)]
mod tests;

use crate::{
    api::{
        Asked, CheckPhase, ContentHint, DirectRetry, DirectRow, EngineEvent, EventKind, Kind, StateName, Startup, StartupStep, Torrent,
    },
    format::{bytes, count, duration, percent},
    i18n::{L, Lf, Lang, lang},
    stops::{self, Stop},
    theme::glyph,
};

pub use bolttorrent_core::status::{TrackerState, tracker_summary};

#[cfg(test)]
pub use state::tracker_fact;
pub use state::{
    Tone, all_done_in, asked_word, check_aside, check_now, check_paused, copies, how_much, line,
    no_time_left, place_in_line, rest_aside, rest_words, share_unknown, state_word, tone,
    tracker_state_word, tracker_status, tracker_status_tip, what_is_here, with_tracker_fact,
};
pub use errors::{
    after_colon, asked_again, copies_given, engine_text, error_brief, event_text, files_gone,
    files_missing, human_error, soon, startup_details, startup_part, startup_short, startup_text,
};
use errors::{adapter_lost, spell_text};
pub use events::{EventTone, content_glyph, event_for, event_icon, event_tone, event_words};
