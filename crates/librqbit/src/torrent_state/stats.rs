use std::time::Duration;

use serde::Serialize;

use super::{TorrentStateLive, live::stats::snapshot::StatsSnapshot};
use size_format::SizeFormatterBinary as SF;

#[derive(Serialize, Default, Debug)]
pub struct LiveStats {
    pub snapshot: StatsSnapshot,
    pub average_piece_download_time: Option<Duration>,
    pub download_speed: Speed,
    pub upload_speed: Speed,
    pub time_remaining: Option<DurationWithHumanReadable>,
}

impl std::fmt::Display for LiveStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "down speed: {}", self.download_speed)?;
        if let Some(time_remaining) = &self.time_remaining {
            write!(f, ", eta: {time_remaining}")?;
        }
        write!(f, ", up speed: {}", self.upload_speed)?;
        Ok(())
    }
}

impl From<&TorrentStateLive> for LiveStats {
    fn from(live: &TorrentStateLive) -> Self {
        let snapshot = live.stats_snapshot();
        let down_estimator = live.down_speed_estimator();
        let up_estimator = live.up_speed_estimator();

        Self {
            average_piece_download_time: snapshot.average_piece_download_time(),
            snapshot,
            download_speed: down_estimator.mbps().into(),
            upload_speed: up_estimator.mbps().into(),
            time_remaining: down_estimator
                .time_remaining()
                .map(DurationWithHumanReadable),
        }
    }
}

#[derive(Clone, Copy, Serialize, Debug)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum TorrentStatsState {
    Initializing {
        // Serialized as a top-level `initializing_paused` (not just `paused`) to
        // avoid confusion with the `paused` state once flattened into the JSON.
        #[serde(rename = "initializing_paused")]
        paused: bool,
    },
    Live,
    Paused,
    Error,
}

impl std::fmt::Display for TorrentStatsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TorrentStatsState::Initializing { .. } => f.write_str("initializing"),
            TorrentStatsState::Live => f.write_str("live"),
            TorrentStatsState::Paused => f.write_str("paused"),
            TorrentStatsState::Error => f.write_str("error"),
        }
    }
}

/// BoltTorrent (issue #9): what the check of the files is doing.
#[derive(Clone, Copy, Serialize, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CheckPhase {
    /// Nothing is read: the check waits for its turn, or it was paused (or ended) where
    /// `CheckStats::position` says.
    #[default]
    Waiting,
    /// The saved progress is taken after a few of its pieces in each file are read and found
    /// whole (`CheckStats::sample_done` of `sample_total`).
    Sample,
    /// Every piece is read, in order.
    Full,
}

/// BoltTorrent (issue #9): how far the check of the files has come, while the torrent is
/// initializing. The check reads the pieces in their order, so its place tells the file it reads.
#[derive(Clone, Copy, Serialize, Debug, Default, PartialEq, Eq)]
pub struct CheckStats {
    pub phase: CheckPhase,
    /// Bytes of the torrent the check went past, in order (a sample: the start of the piece it
    /// reads now).
    pub position: u64,
    pub sample_done: u32,
    pub sample_total: u32,
    /// The file being read now; None while nothing is read.
    pub file: Option<CheckedFile>,
}

/// The file a check reads now: its index among the torrent's files (padding files counted),
/// what of it the check went past, and its length.
#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
pub struct CheckedFile {
    pub index: usize,
    pub checked: u64,
    pub length: u64,
}

/// BoltTorrent (issue #9): what the check found of each file so far, in the torrent's order.
#[derive(Clone, Serialize, Debug, Default, PartialEq, Eq)]
pub struct CheckFiles {
    pub stats: CheckStats,
    /// Bytes of each file the check went past.
    pub checked: Vec<u64>,
    /// Bytes of each file in pieces found whole (a sample: the saved progress it checks).
    pub good: Vec<u64>,
    /// The file could not be read: its pieces are downloaded again.
    pub unreadable: Vec<bool>,
}

#[derive(Serialize, Debug)]
pub struct TorrentStats {
    // Flattens into `{ "state": "initializing", "paused": <bool> }` etc., so
    // `state` stays a plain string on the wire and `paused` only appears for
    // the `initializing` variant.
    #[serde(flatten)]
    pub state: TorrentStatsState,
    pub file_progress: Vec<u64>,
    pub error: Option<String>,
    pub progress_bytes: u64,
    pub uploaded_bytes: u64,
    pub total_bytes: u64,
    pub finished: bool,
    pub live: Option<LiveStats>,
    /// BoltTorrent: while initializing, how far the check of the files is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<CheckStats>,
    /// BoltTorrent (issue #32): what of the files waits for its check while the torrent already
    /// downloads (or is paused).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest: Option<RestOfCheck>,
}

/// BoltTorrent (issue #32): the pieces of a live or paused torrent that may be on the disk and
/// were not read yet. While there are some the torrent is not finished.
#[derive(Clone, Copy, Serialize, Debug, Default, PartialEq, Eq)]
pub struct RestOfCheck {
    /// Bytes in those pieces, of the files left out too.
    pub unread_bytes: u64,
    /// Bytes of the chosen files known to be missing: there is something to download.
    pub missing_bytes: u64,
    /// The saved progress says that all of them are here: a sample is read, not all of it.
    pub sample: bool,
    /// Their check was started: it reads, or waits for one of the session's check slots.
    pub checking: bool,
    /// Bytes this check has read, of so many it has to (0 before it knows).
    pub read_bytes: u64,
    pub total_bytes: u64,
    /// Where it is.
    pub check: CheckStats,
}

impl std::fmt::Display for TorrentStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: ", self.state)?;
        if let Some(error) = &self.error {
            return write!(f, "{error}");
        }
        write!(
            f,
            "{} ({})",
            self.progress_percent_human_readable(),
            self.progress_bytes_human_readable()
        )?;
        if let Some(live) = &self.live {
            write!(f, " [{live}]")?;
        }
        Ok(())
    }
}

impl TorrentStats {
    pub fn progress_percent_human_readable(&self) -> impl std::fmt::Display {
        struct Percents {
            progress: u64,
            total: u64,
        }
        impl std::fmt::Display for Percents {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                if self.total == 0 {
                    return write!(f, "N/A");
                }
                let pct = self.progress as f64 / self.total as f64 * 100f64;
                write!(f, "{pct:.2}%")
            }
        }
        Percents {
            progress: self.progress_bytes,
            total: self.total_bytes,
        }
    }

    pub fn progress_bytes_human_readable(&self) -> impl std::fmt::Display {
        struct Progress {
            progress: u64,
            total: u64,
        }
        impl std::fmt::Display for Progress {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{} / {}", SF::new(self.progress), SF::new(self.total))
            }
        }
        Progress {
            progress: self.progress_bytes,
            total: self.total_bytes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(state: TorrentStatsState) -> TorrentStats {
        TorrentStats {
            state,
            file_progress: vec![],
            error: None,
            progress_bytes: 10,
            uploaded_bytes: 0,
            total_bytes: 100,
            finished: false,
            live: None,
            check: None,
            rest: None,
        }
    }

    #[test]
    fn state_flattens_to_string_with_optional_paused() {
        let init =
            serde_json::to_value(sample(TorrentStatsState::Initializing { paused: true })).unwrap();
        assert_eq!(init["state"], "initializing");
        assert_eq!(init["initializing_paused"], true);

        let live = serde_json::to_value(sample(TorrentStatsState::Live)).unwrap();
        assert_eq!(live["state"], "live");
        assert!(
            live.get("initializing_paused").is_none(),
            "initializing_paused must be absent for live"
        );
    }
}

fn format_seconds_to_time(seconds: u64, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let seconds = seconds % 60;

    if hours > 0 {
        write!(f, "{hours}h {minutes}m")
    } else if minutes > 0 {
        write!(f, "{minutes}m {seconds}s")
    } else {
        write!(f, "{seconds}s")
    }
}

pub struct DurationWithHumanReadable(Duration);

impl DurationWithHumanReadable {
    pub fn as_secs(&self) -> u64 {
        self.0.as_secs()
    }
}

impl core::fmt::Display for DurationWithHumanReadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> core::fmt::Result {
        format_seconds_to_time(self.0.as_secs(), f)
    }
}

impl core::fmt::Debug for DurationWithHumanReadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

impl Serialize for DurationWithHumanReadable {
    fn serialize<S>(&self, serializer: S) -> core::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        #[derive(Serialize)]
        struct Tmp {
            duration: Duration,
            human_readable: String,
        }
        Tmp {
            duration: self.0,
            human_readable: self.to_string(),
        }
        .serialize(serializer)
    }
}

#[derive(Default)]
pub struct Speed {
    pub mbps: f64,
}

impl Speed {
    fn new(mbps: f64) -> Self {
        Self { mbps }
    }

    #[allow(clippy::cast_possible_truncation)]
    pub const fn as_bytes(&self) -> u64 {
        (self.mbps * 1024f64 * 1024f64) as u64
    }
}

impl From<f64> for Speed {
    fn from(mbps: f64) -> Self {
        Self::new(mbps)
    }
}

impl core::fmt::Display for Speed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2} MiB/s", self.mbps)
    }
}

impl core::fmt::Debug for Speed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

impl Serialize for Speed {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        #[derive(Serialize)]
        struct Tmp {
            mbps: f64,
            human_readable: String,
        }
        Tmp {
            mbps: self.mbps,
            human_readable: self.to_string(),
        }
        .serialize(serializer)
    }
}
