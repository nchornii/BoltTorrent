//! Issue #32: a download with some of its files on the disk and others not (or cut short) does
//! not wait for its check with the pieces that are known to be missing. It starts with those at
//! once, within the limits of the queue and without a place in the line of checks; the rest, the
//! pieces that may be there, waits for its check in the line (`check_queue.rs`) and is read while
//! the download goes on. Until then nobody is told of those pieces, nothing is written over them,
//! and the download is not finished: no limit, move or new name of a file comes too early.
//! librqbit does the work (`ManagedTorrent::download_before_check`, `check_rest`).

use librqbit::{RestOfCheck, TorrentStats};

use super::*;
use crate::status::{CheckRow, FileCheck, RestRow};

/// Whether the download may start before its files are checked. One that is finished, or was
/// marked complete by hand (issue #29), has nothing to download; one that is to stop once its
/// files are checked must not download at all.
pub(super) fn may_start_first(seed: &Seed) -> bool {
    seed.kind == Kind::Intake
        && !seed.paused
        && seed.finished_unix.is_none()
        && !seed.marked_complete
        && !seed.stop_when_checked
}

/// How far the check of the rest is, 0.0..=1.0; None while it waits for its turn.
fn fraction(rest: &RestOfCheck) -> Option<f32> {
    rest.checking.then(|| match rest.total_bytes {
        0 => 0.0,
        total => (rest.read_bytes as f32 / total as f32).min(1.0),
    })
}

/// What the row of a live or paused download says of the rest, and its state when it is live:
/// it downloads while there is something to, otherwise only its check is left.
pub(super) fn row(stats: &TorrentStats) -> Option<(RestRow, SeedState)> {
    let rest = stats.rest.as_ref()?;
    let row = RestRow {
        bytes: rest.unread_bytes,
        fraction: fraction(rest),
    };
    let state = match row.fraction {
        _ if rest.missing_bytes > 0 => SeedState::Downloading,
        Some(fraction) => SeedState::Checking { fraction },
        None => SeedState::CheckWaiting,
    };
    Some((row, state))
}

/// The file the check of the rest reads now, for the row.
pub(super) fn check_row(stats: &TorrentStats, files: &[PreviewFile]) -> Option<CheckRow> {
    let rest = stats.rest.as_ref().filter(|r| r.checking)?;
    Some(checking::check_row(&rest.check, files))
}

/// Where the check is with a file that has `unread` bytes in pieces not read yet.
pub(super) fn file(rest: &RestOfCheck, unread: u64, index: usize) -> Option<FileCheck> {
    if unread == 0 {
        return None;
    }
    let read = rest.check.file.filter(|f| rest.checking && f.index == index);
    Some(match read {
        Some(f) => FileCheck::Reading {
            checked: (rest.check.phase == librqbit::CheckPhase::Full).then_some(f.checked),
        },
        None => FileCheck::Waiting,
    })
}
