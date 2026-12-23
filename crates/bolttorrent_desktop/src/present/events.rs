//! The journal's events: their words, icons and colours, and share limits.

use super::*;

/// [`event_text`] of an event known by its kind and its text alone.
pub fn event_words(kind: EventKind, text: &str) -> String {
    /// How such a one begins.
    const CHECK_SAYS: [&str; 4] = [
        // Marked complete without a check (issue #29): no check was done.
        "Marked complete by hand",
        // Found under other names (issues #43 and #44): which, and what was left alone.
        "Its files were found",
        // Parts of files left out: taken from `.unwanted`, or missed by a check (issue #54).
        "Parts of ",
        "File check complete. ",
    ];
    match kind {
        EventKind::Copies => {
            return copies_given(text.trim().parse().unwrap_or(2));
        }
        EventKind::FirstCopy => return copies_given(1),
        EventKind::Upload => {
            if let Some(s) = crate::api::UploadSpell::parse(text) {
                return spell_text(&s);
            }
        }
        _ => {}
    }
    if lang() != Lang::En {
        if kind == EventKind::RatioReached {
            return share_limit(text);
        }
        // More than that a check is over.
        if kind == EventKind::CheckDone && CHECK_SAYS.iter().any(|begins| text.starts_with(begins)) {
            return engine_text(text);
        }
        // Files deleted from the disk, the torrent stays (issue #34).
        if kind == EventKind::Removed && text.starts_with("Files deleted from the disk") {
            return engine_text(text);
        }
        let plain = match kind {
            EventKind::AdapterBack => Some(L("The adapter is back", "Адаптер снова на месте")),
            EventKind::CheckDone => Some(L("Files checked", "Файлы проверены")),
            EventKind::DownloadDone => Some(L("Downloaded", "Скачано")),
            EventKind::Added => Some(L("Added", "Добавлено")),
            EventKind::Removed => Some(L("Removed", "Убрано")),
            _ => None,
        };
        if let Some(p) = plain {
            return p.to_owned();
        }
    }
    match kind {
        EventKind::AdapterLost => adapter_lost(text.trim()),
        // A torrent's error is its own (files, storage), not a tracker's: see `line`.
        EventKind::PortFallback | EventKind::SessionError | EventKind::TorrentError => {
            engine_text(text)
        }
        _ => human_error(text),
    }
}

/// A share limit event: which limit, and what was done ("Ratio limit reached · removing" and the
/// like, see `bolttorrent_core::share`).
fn share_limit(text: &str) -> String {
    // In the words of the state it leaves the torrent in (issue #39).
    let limit = if text.starts_with("Seeding time") {
        L("Limit reached: seeding time", "Предел достигнут: время раздачи")
    } else if text.starts_with("Inactive") {
        L("Limit reached: time without upload", "Предел достигнут: время без отдачи")
    } else {
        L("Limit reached: ratio", "Предел достигнут: рейтинг")
    };
    let done = if text.ends_with("removing with files") {
        L(" · removed with its files", " · убрано вместе с файлами")
    } else if text.ends_with("removing") {
        L(" · removed from the list", " · убрано из списка")
    } else if text.ends_with("super seeding on") {
        L(" · super seeding is on", " · включён суперсид")
    } else {
        ""
    };
    format!("{limit}{done}")
}

/// Which events belong on the graph and the journal of a tab.
pub fn event_for(e: &EngineEvent, kind: Kind, kind_of: impl Fn(&str) -> Option<Kind>) -> bool {
    // The adapter is Air's alone, so its comings and goings stay off Intake's graph and journal.
    let Some(hash) = &e.info_hash else {
        return match e.scope {
            Some(scope) => scope == kind,
            None => !e.kind.is_adapter() || kind == Kind::Air,
        };
    };
    match kind_of(hash) {
        Some(k) => k == kind,
        None => matches!(e.kind, EventKind::Removed | EventKind::Added),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventTone {
    Red,
    Gray,
    Green,
    Blue,
    Amber,
}

/// The sign of an event, one for each kind: in the log, in the journal beside the list and in the
/// torrent's own.
pub fn event_icon(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Added => "circle-plus",
        EventKind::DownloadDone => "package-check",
        EventKind::CheckDone => "badge-check",
        EventKind::Removed => "trash",
        EventKind::FirstCopy | EventKind::Copies => "flag",
        EventKind::Upload => "upload",
        EventKind::RatioReached => "medal",
        EventKind::AdapterLost => "unplug",
        EventKind::AdapterBack => "plug",
        EventKind::TrackerError => "server-off",
        EventKind::PortFallback | EventKind::TorrentError | EventKind::SessionError => "circle-alert",
    }
}

pub fn event_tone(e: &EngineEvent) -> EventTone {
    match e.kind {
        EventKind::AdapterLost | EventKind::TorrentError | EventKind::SessionError => {
            EventTone::Red
        }
        EventKind::TrackerError => EventTone::Amber,
        EventKind::FirstCopy
        | EventKind::Copies
        | EventKind::AdapterBack
        | EventKind::CheckDone => EventTone::Green,
        EventKind::DownloadDone | EventKind::Added => EventTone::Blue,
        _ => EventTone::Gray,
    }
}

/// The file type icon of a library tile.
pub fn content_glyph(c: ContentHint) -> char {
    match c {
        ContentHint::Video => glyph::VIDEO,
        ContentHint::Audio => glyph::MUSIC,
        ContentHint::Image => glyph::PHOTO,
        ContentHint::Archive => glyph::ZIP,
        ContentHint::Disk => glyph::DISC,
        ContentHint::Book => glyph::BOOK,
        ContentHint::App => glyph::CODE,
        ContentHint::Other => glyph::DOCUMENT,
    }
}
