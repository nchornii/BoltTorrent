//! What the UI shows. Plain data, cheap to clone, no references into the engine.

use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::SystemTime};

use serde::{Deserialize, Serialize};

use crate::{
    adapter::AdapterInfo,
    store::{AirHour, CopyMark, EngineSettings, FilePriority, Kind, PauseReason},
};

#[derive(Debug, Clone)]
pub enum Link {
    /// The engine is checking the adapter or starting the session.
    Starting { reason: String },
    /// The adapter is missing or the session could not start: nothing is being sent.
    Waiting { reason: String },
    /// Air goes through this adapter.
    Up {
        adapter: AdapterInfo,
        listen: Option<SocketAddr>,
    },
}

impl Link {
    pub fn is_up(&self) -> bool {
        matches!(self, Link::Up { .. })
    }

    pub fn is_starting(&self) -> bool {
        matches!(self, Link::Starting { .. })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum IntakeLink {
    Starting { reason: String },
    Error { reason: String },
    Up { listen_port: Option<u16> },
}

impl IntakeLink {
    pub fn is_up(&self) -> bool {
        matches!(self, Self::Up { .. })
    }
}

/// A command of the user on a torrent that the engine has taken and not begun yet (issue #50).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Pause,
    Start,
    /// Its files are to be checked again.
    Check,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub enum SeedState {
    /// The adapter is not available, so the torrent is not running.
    #[default]
    WaitingAdapter,
    /// The Intake session is starting or could not start.
    WaitingNetwork,
    /// Intake: the session is up and takes its list in steps; this one is not in it yet
    /// (issues #11, #12). Nothing of it is lost: it only waits for its turn.
    LoadWaiting,
    /// Checking the files against the torrent (recheck). `fraction` is 0.0..=1.0.
    Checking {
        fraction: f32,
    },
    /// Its files wait for their check: only a few are checked at once, downloads and Air
    /// together (`Behaviour::max_checking`), the ones the user asked for first, then Air's.
    CheckWaiting,
    /// The files are on their way to another folder: neither seeding nor downloading
    /// meanwhile. `fraction` is 0.0..=1.0.
    Moving {
        fraction: f32,
    },
    /// Announced to the tracker with everything on disk: this is "seeding".
    Seeding,
    Downloading,
    Queued,
    Paused,
    Done,
    /// The check failed or files do not match; see `TorrentRow::error`.
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrackerRow {
    /// Host only: tracker URLs carry a personal key which must not be shown.
    pub host: String,
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    /// Seconds since the last successful announce.
    pub last_ok_secs: Option<u64>,
    /// Seconds until the next announce, estimated from the last successful response.
    pub next_announce_secs: Option<u64>,
    pub error: Option<String>,
    /// False until the first announce was tried.
    pub contacted: bool,
    /// An announce is in flight, including a retry of an earlier failure.
    pub updating: bool,
    /// The tracker's warning message on its last successful answer.
    pub warning: Option<String>,
    /// How many addresses of peers its last successful answer held (issue #56).
    pub sent_peers: Option<u32>,
}

/// One number of a swarm (its seeds or its peers) as a tracker told it (issue #56).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Number(u32),
    /// The tracker answers, but does not say it.
    Silent,
    /// It was not asked, has not answered yet, or fails now.
    Unknown,
}

/// Shared by the two desktop lists and the Web API. Sort errors first, so a click
/// on the column finds the torrents for which no tracker works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TrackerState {
    NotWorking,
    Updating,
    NotContacted,
    Working,
    Disabled,
}

impl TrackerRow {
    pub fn state(&self) -> TrackerState {
        if self.updating {
            TrackerState::Updating
        } else if self.error.is_some() {
            TrackerState::NotWorking
        } else if self.contacted {
            TrackerState::Working
        } else {
            TrackerState::NotContacted
        }
    }

    fn told(&self, number: Option<u32>) -> Told {
        match number {
            // What a failing tracker said before is not how it is now.
            _ if self.error.is_some() => Told::Unknown,
            Some(n) => Told::Number(n),
            None if self.last_ok_secs.is_some() => Told::Silent,
            None => Told::Unknown,
        }
    }

    pub fn seeds_told(&self) -> Told {
        self.told(self.seeders)
    }

    pub fn peers_told(&self) -> Told {
        self.told(self.leechers)
    }

    /// The tracker answers and says neither how many seeds nor how many peers there are.
    pub fn silent(&self) -> bool {
        self.seeds_told() == Told::Silent && self.peers_told() == Told::Silent
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TrackerSummary<'a> {
    pub state: TrackerState,
    pub working: usize,
    pub total: usize,
    pub message: Option<&'a str>,
}

/// One pass over in-memory rows. No address lookup, disk access or formatting.
pub fn tracker_summary(rows: &[TrackerRow]) -> TrackerSummary<'_> {
    use TrackerState::*;
    let mut working = 0;
    let mut warning = None;
    let mut error = None;
    let mut updating = false;
    let mut waiting = false;
    for row in rows {
        match row.state() {
            Working => {
                working += 1;
                warning = warning.or(row.warning.as_deref());
            }
            Updating => updating = true,
            NotContacted => waiting = true,
            NotWorking => error = error.or(row.error.as_deref()),
            Disabled => {}
        }
    }
    let (state, message) = if working > 0 {
        (Working, warning)
    } else if updating {
        (Updating, None)
    } else if waiting {
        (NotContacted, None)
    } else if rows.is_empty() {
        (Disabled, None)
    } else {
        (NotWorking, error)
    };
    TrackerSummary { state, working, total: rows.len(), message }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PeerRow {
    /// Share of the torrent's pieces this peer has, 0.0..=1.0. None while unknown.
    pub progress: Option<f32>,
    /// Bytes per second we upload to this peer, from the change of its upload counter.
    pub up_bps: u64,
}

/// One peer of a torrent, for the detailed peer list (`Engine::peers`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PeerDetail {
    /// "1.2.3.4:51413".
    pub addr: String,
    /// The client's name from its extended handshake (or decoded from its peer id).
    pub client: Option<String>,
    /// "tcp" or "utp" while connected.
    pub conn_kind: Option<String>,
    /// The connection is RC4-encrypted (MSE) while connected.
    pub encrypted: bool,
    /// "live", "connecting", "queued", "dead" or "not_needed".
    pub state: String,
    /// Share of the torrent's pieces this peer has, 0.0..=1.0, as in `PeerRow`.
    pub progress: Option<f32>,
    /// Received from this peer since it was first seen in this session.
    pub downloaded_bytes: u64,
    /// Sent to this peer since it was first seen in this session.
    pub uploaded_bytes: u64,
    /// From the change of the counters since the previous `peers()` call for this torrent.
    pub down_bps: u64,
    pub up_bps: u64,
    /// qBittorrent's flags ("D U I E H P"; `peer_facts::flags`); empty while not connected.
    pub flags: String,
    /// Of the pieces we lack, the share this peer has; None while unknown.
    pub relevance: Option<f32>,
    /// The files of the pieces moving with this peer now (their names).
    pub files: Vec<String>,
    /// How much of what the peer holds we sent it (qBittorrent 5.3).
    pub contribution: f32,
    /// Two letters (ISO 3166) of the peer's country, when "resolve peer countries" is on.
    pub country: Option<String>,
    /// The peer's host name, when "resolve peer host names" is on (Intake only).
    pub host: Option<String>,
    /// Issue #51: it dropped off and the torrent calls it back in this many seconds.
    pub reconnect_in: Option<u32>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ConnStat {
    pub attempts: u64,
    pub successes: u64,
    pub errors: u64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DhtStats {
    /// Nodes in the routing tables (IPv4 and IPv6).
    pub nodes: u32,
    /// Queries waiting for an answer.
    pub outstanding_requests: u32,
    /// UDP port of Intake's DHT, or Air's if only Air has DHT.
    pub port: u16,
    /// Issue #37: Intake's and Air's DHT apart; None for a session without DHT.
    pub intake: Option<DhtPart>,
    pub air: Option<DhtPart>,
}

/// One session's DHT (issue #37). A lookup is one info hash in one address family: a torrent on
/// a dual-stack session is two, a hybrid torrent four.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DhtPart {
    pub nodes_v4: u32,
    pub nodes_v6: u32,
    pub buckets_v4: u32,
    pub buckets_v6: u32,
    /// Info hashes whose peers are searched for.
    pub searched: u32,
    /// Lookups asking nodes now.
    pub lookups_running: u32,
    /// Rounds of lookups since the session started, and of them those started by hand.
    pub rounds: u64,
    pub manual_rounds: u64,
    /// UDP datagrams of the DHT and their bytes.
    pub sent_bytes: u64,
    pub sent_packets: u64,
    pub received_bytes: u64,
    pub received_packets: u64,
}

/// Totals across the running sessions (`Engine::session_stats`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SessionStats {
    /// Sum of the running sessions' lifetimes.
    pub uptime_secs: u64,
    /// Received and sent in the current session.
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub peers_live: u32,
    pub peers_connecting: u32,
    pub peers_queued: u32,
    pub peers_seen: u32,
    pub peers_dead: u32,
    pub peers_not_needed: u32,
    /// Outgoing connection attempts.
    pub tcp: ConnStat,
    pub utp: ConnStat,
    pub incoming: u64,
    pub blocked_incoming: u64,
    pub blocked_outgoing: u64,
    /// None when DHT is off.
    pub dht: Option<DhtStats>,
    /// Downloaded and thrown away this session: pieces that failed their check, chunks that
    /// came after another peer finished the piece.
    pub wasted_bytes: u64,
    /// Our requests to peers that got their answer, and how long they waited in all.
    pub requests_answered: u64,
    pub request_latency_ms_total: u64,
    /// Disk jobs (chunk reads and writes) waiting or running, and their size.
    pub io_queued_jobs: u64,
    pub io_queued_bytes: u64,
    /// Disk jobs that started, and how long they waited for a place in all.
    pub io_started_jobs: u64,
    pub io_wait_us_total: u64,
    /// Those of them that wrote what was downloaded, and how long that took in all from the moment it
    /// was here (issue #66). A download knows nothing of how long the reads for uploads wait.
    pub io_written_jobs: u64,
    pub io_write_us_total: u64,
    /// Tracker announces sent and not answered yet.
    pub announces_in_flight: u32,
    /// Issue #37: the read cache of both sessions together.
    pub read_cache: librqbit::ReadCacheStats,
    /// Everything sent and received since BoltTorrent kept its days (the daily totals).
    pub all_time_up: u64,
    pub all_time_down: u64,
}

/// What a row says in words: it changes when somebody changes the torrent, not from one second to
/// the next. Every snapshot shares it with the one before while it is the same, and whoever makes
/// something of it can keep that as long (`Arc::ptr_eq`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TorrentRecord {
    pub info_hash: String,
    /// `display_name` if set, else the torrent's own name.
    pub name: String,
    /// The torrent's own name.
    pub original_name: String,
    pub display_name: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
    /// The folder the files are read from.
    pub folder: PathBuf,
    /// The name of its root folder, the last part of `folder` (`Seed::root_name`): the
    /// download's own folder or the one its files were found in. None when its files lie
    /// straight in `folder`.
    pub root: Option<String>,
    pub copy_marks: Vec<CopyMark>,
    pub up_hours: Vec<u64>,
    /// Intake: downloading in the folder for incomplete downloads; moves here when finished.
    pub final_folder: Option<PathBuf>,
    /// Intake: the folder some of its files are in for a while, not `folder` (`Seed::split`).
    pub apart_folder: Option<PathBuf>,
    /// BEP 52: the v2 info hash (64 hex digits) of a v2 or hybrid torrent.
    pub info_hash_v2: Option<String>,
    /// Intake: only a part of its files was found in the folder pointed at by hand; it waits
    /// for "Download the rest here" (`Seed::found_part`).
    pub found_part: Option<FoundFiles>,
}

/// A torrent as it is now. Its record reads as fields of its own (`row.name`); writing to one
/// gives this row a record of its own.
#[derive(Debug, Default, Clone)]
pub struct TorrentRow {
    pub record: Arc<TorrentRecord>,
    pub up_limit_kib: Option<u32>,
    pub down_limit_kib: Option<u32>,
    pub peer_limit: Option<u32>,
    pub seed_time_limit_mins: Option<u32>,
    /// Time spent seeding so far.
    pub seeding_secs: u64,
    /// Ignores the queues until paused.
    pub forced: bool,
    pub state: SeedState,
    /// What the user asked of it while the engine is still at something else (issue #50).
    pub asked: Option<Asked>,
    pub total_bytes: u64,
    /// Everything uploaded since the torrent was added (kept across restarts).
    pub uploaded_bytes: u64,
    pub up_speed_bps: u64,
    /// Swarm size according to the trackers.
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    /// Peers connected right now.
    pub peers_connected: u32,
    pub peers: Vec<PeerRow>,
    pub error: Option<String>,
    pub trackers: Vec<TrackerRow>,
    pub kind: Kind,
    pub added_unix: u64,
    pub queue_pos: Option<u32>,
    pub selected_bytes: u64,
    pub progress_bytes: u64,
    pub downloaded_bytes: u64,
    pub down_speed_bps: u64,
    pub eta_secs: Option<u64>,
    pub finished: bool,
    /// Just finished, and its files wait for their turn to move to the folder they stay in.
    pub move_waits: bool,
    pub finished_unix: Option<u64>,
    pub ratio_limit: Option<f32>,
    pub pause_reason: Option<PauseReason>,
    /// Paused by hand with "Pause all", not alone (`pause_reason` is `Manual`).
    pub paused_with_all: bool,
    pub first_copy_unix: Option<u64>,
    /// BEP 16 super seeding is switched on (it acts while every piece is here).
    pub super_seeding: bool,
    /// Web seeds (BEP 19) listed in the .torrent file; Intake downloads from them.
    pub web_seeds: u32,
    /// Distributed copies among the connected peers (qBittorrent's Availability); None while
    /// the torrent is not running.
    pub availability: Option<f32>,
    /// Intake: pieces in order (qBittorrent's "Download in sequential order").
    pub sequential: bool,
    /// Intake: the first and last pieces of each file first.
    pub first_last_pieces: bool,
    /// Something the user has to see to that does not stop the download: an original of a
    /// moved file that could not be deleted, where it is and why. In the events as well.
    pub note: Option<String>,
    /// The torrent's own choice for each share limit (global, none or its own value).
    /// `ratio_limit` and `seed_time_limit_mins` are the limits in effect.
    pub share: crate::share::SeedLimits,
    /// The inactive seeding time limit in effect, minutes.
    pub inactive_limit_mins: Option<u32>,
    /// Seconds seeding without uploading.
    pub idle_secs: u64,
    /// Seconds an unfinished, running download has received nothing (it has no peers, or none
    /// of them sends). Kept across restarts; 0 once a byte comes, or it is paused, queued,
    /// checked again or finished.
    pub stalled_secs: u64,
    /// Seconds since the torrent last started running in this session; 0 while it does not.
    /// What the swarm says is worth little in the first minutes.
    pub running_secs: u64,
    /// Chosen pieces that neither we nor any connected peer have; None while it is not running.
    pub lone_pieces: Option<u32>,
    /// What happens at the limits (in effect).
    pub share_action: crate::share::ShareAction,
    /// Where each limit in effect comes from: the torrent, its category, the global settings.
    pub share_from: crate::share::Origins,
    /// The share limits a finished torrent has reached; none while it is not due for its action.
    pub limits_hit: crate::share::Hits,
    /// Automatic torrent management: the folder follows the category.
    pub auto_tmm: bool,
    /// BEP 27: the .torrent says private; its peers come from its trackers alone.
    pub private: bool,
    /// While its files are checked (or wait for it): how far the check is and the file it reads
    /// (issue #9). Paused midway it keeps the row (`CheckPhase::Waiting`, no file); paused before
    /// the check read anything it has none.
    pub check: Option<CheckRow>,
    /// Intake: it downloads what it knows to be missing, the rest is not checked yet.
    pub rest: Option<RestRow>,
    /// Chosen files of it are checked, or wait for their turn (issue #42), whatever it does itself.
    pub file_check: Option<crate::file_found::FilesCheckRow>,
    /// Intake: its folder was pointed at by hand (`Seed::folder_by_hand`): it stays there.
    pub folder_by_hand: bool,
    /// Issue #46: not a torrent but a file downloaded from an http(s) link. It is Intake's, has
    /// one file (`name`, in `folder`), no peers, trackers or pieces, and never seeds: `Done` and
    /// `finished` once it is here.
    pub direct: Option<crate::direct::DirectRow>,
}

impl std::ops::Deref for TorrentRow {
    type Target = TorrentRecord;

    fn deref(&self) -> &TorrentRecord {
        &self.record
    }
}

impl std::ops::DerefMut for TorrentRow {
    fn deref_mut(&mut self) -> &mut TorrentRecord {
        Arc::make_mut(&mut self.record)
    }
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub link: Link,
    pub intake_link: IntakeLink,
    pub air_reach: AirReach,
    pub intake_reach: IntakeReach,
    pub torrents: Vec<TorrentRow>,
    pub total_up_speed_bps: u64,
    pub total_down_speed_bps: u64,
    pub settings: EngineSettings,
    pub sample: Option<Sample>,
    pub events_rev: u64,
    pub updated: SystemTime,
    /// One-line message about the last problem that is not tied to one torrent.
    pub notice: Option<String>,
    /// IP ranges of the loaded blocklist (`settings.blocklist`); 0 when none is loaded.
    pub blocklist_count: usize,
    /// The download session's start with its list: its step and how far it got. None once the
    /// list is in and the checks the start found are over.
    pub startup: Option<Startup>,
    /// Another VPN has the name of Air's adapter, and Air waits for the answer whether it is its own
    /// (`Engine::allow_air_vpn`).
    pub air_question: Option<crate::known_vpn::VpnQuestion>,
    /// The folder for parts of files left out (issue #55) is not there: said once for every
    /// download that has some in it.
    pub parts_gone: Option<PartsGone>,
}

/// `Snapshot::parts_gone`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartsGone {
    pub folder: PathBuf,
    /// Downloads with parts in it.
    pub torrents: u32,
    /// Pieces their chosen files share with those parts. Nobody is given them now, and they are
    /// downloaded again if the folder does not come back.
    pub pieces: u32,
}

impl Snapshot {
    /// Itself, or a copy without the direct downloads when there are any.
    pub fn torrents_only(&self) -> std::borrow::Cow<'_, Snapshot> {
        if self.torrents.iter().all(|t| t.direct.is_none()) {
            return std::borrow::Cow::Borrowed(self);
        }
        let torrents = self.torrents.iter().filter(|t| t.direct.is_none()).cloned().collect();
        std::borrow::Cow::Owned(Snapshot { torrents, ..self.clone() })
    }
}

/// A start of the download session with its list (issue #12). On thousands of torrents on hard
/// disks it takes minutes, and without it the window only says "starting".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Startup {
    pub step: StartupStep,
    /// Of the step: downloads in the session (loading) or checked (checking), of how many.
    pub done: usize,
    pub total: usize,
    /// Seconds the step has left at its pace so far, once that can be told.
    pub eta_secs: Option<u64>,
    /// The download it is at now.
    pub current: Option<String>,
    /// Where the downloads are: not in the session yet, waiting for their check, being
    /// checked, ready (in and checked), seeding.
    pub load_waiting: usize,
    pub check_waiting: usize,
    pub checking: usize,
    pub ready: usize,
    pub seeding: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StartupStep {
    /// The session opens its port and its network.
    #[default]
    Opening,
    /// The list goes into the session.
    Loading,
    /// The list is in; the downloads it found unchecked are checked.
    Checking,
}

impl Snapshot {
    pub fn empty(reason: &str) -> Self {
        Self {
            link: Link::Waiting {
                reason: reason.to_owned(),
            },
            intake_link: IntakeLink::Starting {
                reason: "Starting the download session".to_owned(),
            },
            air_reach: AirReach::default(),
            intake_reach: IntakeReach::default(),
            torrents: Vec::new(),
            total_up_speed_bps: 0,
            total_down_speed_bps: 0,
            settings: EngineSettings::default(),
            sample: None,
            events_rev: 0,
            updated: SystemTime::now(),
            notice: None,
            blocklist_count: 0,
            startup: None,
            air_question: None,
            parts_gone: None,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct AirReach {
    pub incoming: u64,
    pub private_address: bool,
    pub up_since_unix: Option<u64>,
    /// The last 24 clock hours, oldest first; the last is the current one so far. None: before
    /// BoltTorrent counted them.
    pub hours: [Option<AirHour>; 24],
    /// What the system answers by itself from the adapter's address, to a peer that knocks at a
    /// closed port, leaves past the adapter: its routes say so. Linux only.
    pub answers_past: bool,
}

/// Whether peers can reach the download session: the incoming connections since it came up.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct IntakeReach {
    pub incoming: u64,
    /// None while the session does not run.
    pub up_since_unix: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub at_unix: u64,
    /// Both networks together.
    pub up: u64,
    /// Air's part of `up`.
    pub air_up: u64,
    pub down: u64,
    pub disk: u64,
}

/// Bytes moved, a value a step, oldest first; the last step is the one `end_unix` is in.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct History {
    pub end_unix: u64,
    /// Seconds in a step (`ChartSpan::step`): 1 in the half hour.
    pub step: u64,
    /// For how many seconds of each step BoltTorrent ran; 0: closed, asleep, or not counted yet.
    pub secs: Vec<u32>,
    pub up: Vec<u64>,
    /// Air's part of `up`.
    pub air_up: Vec<u64>,
    pub down: Vec<u64>,
    pub disk: Vec<u64>,
    /// The fastest ten seconds of each step, bytes a second; empty in the half hour, where every
    /// second is there.
    pub peak_up: Vec<u64>,
    pub peak_air_up: Vec<u64>,
    pub peak_down: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowShare {
    pub info_hash: String,
    pub name: String,
    /// Air's torrent, though it may have left the list since.
    pub air: bool,
    pub up: u64,
    pub down: u64,
    pub peers_max: u32,
}

/// Who moved the most comes first.
pub(crate) fn largest_first(shares: &mut [WindowShare]) {
    shares.sort_unstable_by(|a, b| {
        b.up.saturating_add(b.down)
            .cmp(&a.up.saturating_add(a.down))
            .then_with(|| a.info_hash.cmp(&b.info_hash))
    });
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub at_unix: u64,
    pub kind: EventKind,
    #[serde(default)]
    pub scope: Option<Kind>,
    pub info_hash: Option<String>,
    pub name: Option<String>,
    pub text: String,
    /// Cleared by the user from the journal's lists (`Telemetry::hide_events`). It stays in the
    /// journal: the charts, Health, «Что починить», the awards and the programs read it as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    AdapterLost,
    AdapterBack,
    PortFallback,
    SessionError,
    TrackerError,
    CheckDone,
    DownloadDone,
    FirstCopy,
    Copies,
    Upload,
    RatioReached,
    Added,
    Removed,
    TorrentError,
}

#[derive(Debug, Clone)]
pub struct FileRow {
    pub index: usize,
    pub path: Vec<String>,
    pub length: u64,
    /// While the files are checked (`check` is Some): what the check found whole so far.
    pub have_bytes: u64,
    pub included: bool,
    /// Skip when not included.
    pub priority: FilePriority,
    /// The folder `path` starts from when it is not the torrent's: a file kept apart for a while
    /// (`Seed::split`).
    pub folder: Option<PathBuf>,
    /// Where the check of the files is with this one; None when no check is on (issue #9).
    pub check: Option<FileCheck>,
    /// Deleted from the disk while the rest is seeded (issue #34). Chosen again it downloads anew.
    pub deleted: bool,
    /// What a check of chosen files found of this one (issue #42), as long as it is so.
    pub found: Option<crate::file_found::FileFound>,
}

/// A file in a check of the torrent's files (issue #9). The check reads the files in their
/// order, one after another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCheck {
    /// The check has not come to it yet (or waits for its turn and will read it again).
    Waiting,
    /// Being read now: `checked` bytes of it so far. A quick check reads a few of its pieces
    /// only: None.
    Reading { checked: Option<u64> },
    /// The check went past it: `have_bytes` is what is whole of it. `unreadable`: it could not
    /// be read, and what is missing comes again from the peers.
    Checked { unreadable: bool },
}

/// Issue #32: a download that started with the pieces known to be missing, while the files that
/// were on the disk wait for their check or are read. Until that is over none of them counts as
/// here, and the download is not finished.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestRow {
    /// Bytes not read yet.
    pub bytes: u64,
    /// How far their check is, 0.0..=1.0; None while it waits for its turn.
    pub fraction: Option<f32>,
}

/// What the check of a torrent's files is doing (issue #9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckPhase {
    /// Nothing is read: the check waits for its turn, or it was paused.
    Waiting,
    /// The progress saved last time is taken after a few pieces of each file are read and found
    /// whole: `done` of `total` pieces so far.
    Quick { done: u32, total: u32 },
    /// Every piece is read, in order.
    Full,
}

/// A first look at a folder a torrent is to be pointed at ("Use existing folder…", issue #14):
/// which of its files are there by their path and size, before anything is read
/// (`Engine::look_at_folder`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderLook {
    /// Where its files would be read from: the folder chosen, or the torrent's folder in it.
    pub folder: PathBuf,
    /// Its files that count: chosen and not empty.
    pub total: u32,
    /// There with the size the torrent gives (under either name: `.!qB` too).
    pub sized: u32,
    /// There with another size.
    pub other_size: u32,
}

impl FolderLook {
    pub fn missing(&self) -> u32 {
        self.total.saturating_sub(self.sized + self.other_size)
    }
}

/// What a check that only read the files of a folder pointed at by hand found
/// (`Engine::use_folder`, issue #14). Counts of the files that count: chosen and not empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundFiles {
    /// The folder the files were read from.
    pub folder: PathBuf,
    pub total: u32,
    /// There on the disk (under either name).
    pub found: u32,
    /// Found, and every piece of it whole: checked against the torrent's hashes.
    pub verified: u32,
    /// Found, and some of its pieces whole: it is not all there, or broken in places. A piece
    /// shared with a file that is missing cannot be checked, so a whole file next to a missing
    /// one is counted here too.
    pub partly: u32,
    /// Found, but every piece of it is shared with a file that is missing or cannot be read: not
    /// one could be checked.
    pub unchecked: u32,
    /// Found, but not a piece of it is what the torrent says (its size may differ too).
    pub mismatched: u32,
    /// Found, but it could not be read.
    pub unreadable: u32,
    /// Bytes in pieces found whole, of `selected_bytes`.
    pub verified_bytes: u64,
    pub selected_bytes: u64,
}

impl FoundFiles {
    pub fn missing(&self) -> u32 {
        self.total.saturating_sub(self.found)
    }

    /// Every chosen piece was found whole.
    pub fn is_complete(&self) -> bool {
        self.verified_bytes >= self.selected_bytes
    }

    /// In plain words, for the journal and the Web API: "Found 9 of 13 files: 8 checked by
    /// their hashes, 1 only in part; 4 missing".
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.verified > 0 {
            parts.push(format!("{} checked by their hashes", self.verified));
        }
        if self.partly > 0 {
            parts.push(format!("{} only in part", self.partly));
        }
        if self.unchecked > 0 {
            parts.push(format!("{} could not be checked", self.unchecked));
        }
        if self.mismatched > 0 {
            let verb = if self.mismatched == 1 { "does" } else { "do" };
            parts.push(format!("{} {verb} not match", self.mismatched));
        }
        if self.unreadable > 0 {
            parts.push(format!("{} cannot be read", self.unreadable));
        }
        let mut text = format!("Found {} of {} files", self.found, self.total);
        if !parts.is_empty() {
            text.push_str(": ");
            text.push_str(&parts.join(", "));
        }
        if self.missing() > 0 {
            text.push_str(&format!("; {} missing", self.missing()));
        }
        text
    }
}

/// The check of a torrent's files, while it is on (issue #9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRow {
    pub phase: CheckPhase,
    /// The file it reads now; None while nothing is read.
    pub file: Option<CheckingFile>,
}

/// The file a check reads now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckingFile {
    pub index: usize,
    /// Its path in the torrent.
    pub path: Vec<String>,
    /// What of it the check went past (a quick check: where in it the piece it reads lies).
    pub checked: u64,
    pub length: u64,
}

/// One tracker of a torrent, for the tracker list (`Engine::trackers`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackerListRow {
    /// Position in the list.
    pub index: usize,
    /// The address itself in a number; `Engine::remove_tracker` takes it.
    pub id: u64,
    /// The URL with its personal key masked.
    pub url: String,
    pub tier: u32,
}

/// A tracker taken off a torrent, with its place in the list (`Engine::restore_tracker`). The
/// address is whole, personal key and all: it is never shown or logged.
#[derive(Clone)]
pub struct RemovedTracker {
    pub entry: crate::store::TrackerEntry,
    pub at: usize,
}

/// What a bulk change of tracker addresses did (`Engine::replace_tracker_prefix`). Nothing in it
/// holds a personal key: the addresses in its errors are masked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TrackerReplace {
    /// Torrents whose list changed.
    pub torrents: usize,
    /// Addresses replaced in them.
    pub trackers: usize,
    /// Torrents with a matching address that kept their list, and why.
    pub failed: Vec<TrackerReplaceFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrackerReplaceFailure {
    pub hash: String,
    pub name: String,
    pub error: String,
}

/// What the .torrent file says about itself (`Engine::torrent_info`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentInfo {
    pub comment: Option<String>,
    pub created_by: Option<String>,
    pub creation_unix: Option<u64>,
    pub piece_length: u32,
    pub pieces: u32,
    pub private: bool,
    /// BEP 52: the v2 info hash (64 hex digits) of a v2 or hybrid torrent.
    pub info_hash_v2: Option<String>,
}

/// Removes the personal keys of the links inside `text` (trackers put them after `?` or make them
/// a part of the path) and shortens the text to its first line.
pub fn sanitize(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    let mut out = String::with_capacity(first.len());
    let mut rest = first;
    while let Some((start, scheme_end)) = next_link(rest) {
        let end = rest[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | '>'))
            .map_or(rest.len(), |n| start + n);
        out.push_str(&rest[..scheme_end]);
        out.push_str(&without_keys(&rest[scheme_end..end]));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The next link of a kind that can carry a key: where it starts and where its scheme ends.
fn next_link(text: &str) -> Option<(usize, usize)> {
    ["http://", "https://", "udp://", "ws://", "wss://", "magnet:"]
        .iter()
        .filter_map(|scheme| {
            let start = text
                .as_bytes()
                .windows(scheme.len())
                .position(|w| w.eq_ignore_ascii_case(scheme.as_bytes()))?;
            Some((start, start + scheme.len()))
        })
        // `https://` and not the `s://` another scheme may find later in the same link.
        .min_by_key(|&(start, end)| (start, std::cmp::Reverse(end)))
}

/// A link without its scheme: the query and the sign-in go, and so do the parts of the path
/// that look like keys. A magnet keeps its first field, the hash.
fn without_keys(link: &str) -> String {
    if let Some(magnet) = link.strip_prefix('?') {
        return match magnet.split_once('&') {
            Some((first, _)) => format!("?{first}&…"),
            None => link.to_owned(),
        };
    }
    let (base, query) = match link.split_once('?') {
        Some((base, _)) => (base, "?…"),
        None => (link, ""),
    };
    let mut parts = base.split('/');
    let host = parts.next().unwrap_or_default();
    let mut out = match host.rsplit_once('@') {
        Some((_, host)) => format!("…@{host}"),
        None => host.to_owned(),
    };
    for part in parts {
        out.push('/');
        out.push_str(if looks_like_key(part) { "…" } else { part });
    }
    out.push_str(query);
    out
}

/// 16 or more letters and digits mixed, or a long hex number (a UUID's dashes do not count).
fn looks_like_key(part: &str) -> bool {
    let all = |test: fn(&u8) -> bool| part.bytes().all(|b| test(&b));
    let hex = part.bytes().filter(u8::is_ascii_hexdigit).count();
    part.len() >= 16
        && (hex >= 16 && all(|b| b.is_ascii_hexdigit() || *b == b'-')
            || all(u8::is_ascii_alphanumeric)
                && part.bytes().any(|b| b.is_ascii_digit())
                && part.bytes().any(|b| b.is_ascii_alphabetic()))
}

pub fn host_of(url: &str) -> String {
    if let Some(host) = plain_host(url) {
        return host.to_owned();
    }
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_else(|| sanitize(url))
}

/// The host of a URL that has it in the form a browser would show: small Latin letters, digits, dots
/// and hyphens, no number for an address, a port that is one. Nearly every tracker's is like that,
/// and each is read in every snapshot. None: the URL has to be parsed.
fn plain_host(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https" | "udp" | "ws" | "wss") {
        return None;
    }
    let authority = &rest[..rest.find('/')?];
    let (host, port) = authority.split_once(':').unwrap_or((authority, "0"));
    let plain = |label: &str| {
        let ends = |b: Option<&u8>| b.is_some_and(u8::is_ascii_alphanumeric);
        let bytes = label.as_bytes();
        ends(bytes.first())
            && ends(bytes.last())
            && !label.contains("--")
            && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
    };
    let last = host.rsplit('.').next()?;
    (host.split('.').all(plain)
        && last.as_bytes()[0].is_ascii_lowercase()
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok())
    .then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The short way says what the parser says, or nothing.
    #[test]
    fn a_plain_host_is_the_parsers() {
        for plain in [
            "http://t.example/announce",
            "https://bt.t-example.org:2710/ann?uk=KEY",
            "udp://tracker.opentrackr.org:1337/announce",
            "udp://open.stealth.si:80/announce",
            "http://localhost:6969/announce",
            "wss://a1.b2-c3.co.uk/x@y:z/",
        ] {
            let parsed = url::Url::parse(plain).unwrap();
            assert_eq!(plain_host(plain), parsed.host_str(), "{plain}");
        }
        for other in [
            "http://127.0.0.1:80/announce",
            "http://127.1/announce",
            "http://0x7f.0x1/announce",
            "http://[::1]:80/announce",
            "http://T.Example/announce",
            "http://münchen.example/announce",
            "http://xn--mnchen-3ya.example/announce",
            "http://user:pass@t.example/announce",
            "http://t.example:99999/announce",
            "http://t.example:/announce",
            "http://t.example",
            "http://a..b/announce",
            "http://-a.example/announce",
            "http://a_b.example/announce",
            "http://t.example\\x/announce",
            "ftp://t.example/announce",
            "nothing at all",
            "://",
        ] {
            assert_eq!(plain_host(other), None, "{other}");
            let host = url::Url::parse(other).ok().and_then(|u| u.host_str().map(str::to_owned));
            assert_eq!(host_of(other), host.unwrap_or_else(|| sanitize(other)), "{other}");
        }
    }

    #[test]
    fn personal_key_is_removed_from_errors() {
        let e = "error sending request for url (http://bt.example.org/ann?uk=SECRETKEY123&info_hash=x): timed out\nCaused by: ...";
        let s = sanitize(e);
        assert!(!s.contains("SECRETKEY123"), "{s}");
        assert!(s.contains("http://bt.example.org/ann?…"), "{s}");
        assert!(!s.contains("Caused by"), "{s}");
    }

    #[test]
    fn personal_keys_are_masked_wherever_trackers_put_them() {
        const KEY: &str = "0123456789abcdef0123456789abcdef";
        for (link, shown) in [
            (format!("https://t.example/{KEY}/announce"), "https://t.example/…/announce"),
            (format!("http://t.example:8080/announce/{KEY}"), "http://t.example:8080/announce/…"),
            ("https://t.example/aB3dE5gH7jK9mN1p/ann".to_owned(), "https://t.example/…/ann"),
            (
                "https://t.example/550e8400-e29b-41d4-a716-446655440000/ann".to_owned(),
                "https://t.example/…/ann",
            ),
            (format!("udp://t.example:2710/{KEY}"), "udp://t.example:2710/…"),
            (format!("udp://t.example:2710/ann?key={KEY}"), "udp://t.example:2710/ann?…"),
            (format!("wss://t.example/{KEY}?x={KEY}"), "wss://t.example/…?…"),
            (format!("https://me:{KEY}@t.example/ann"), "https://…@t.example/ann"),
            (
                format!("magnet:?xt=urn:btih:{KEY}01234567&tr=https%3A%2F%2Ft.example%2F{KEY}"),
                "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&…",
            ),
        ] {
            assert_eq!(sanitize(&link), shown);
            let error = format!("request for ({link}): timed out, then {link}");
            assert_eq!(
                sanitize(&error),
                format!("request for ({shown}): timed out, then {shown}")
            );
        }
        // Nothing here is a key.
        for plain in [
            "http://bt.t-example.org/ann",
            "udp://tracker.opentrackr.org:1337/announce",
            "https://example.org/releases/ubuntu-24.04.1-desktop-amd64.iso.torrent",
            "https://example.org/announcementsoftheyear/x",
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
            "The magnet: link has no hash",
            "httpd failed",
            "",
        ] {
            assert_eq!(sanitize(plain), plain);
        }
    }

    #[test]
    fn older_events_have_no_scope() {
        let event: Event = serde_json::from_str(
            r#"{"at_unix":1,"kind":"AdapterLost","text":"Adapter unavailable"}"#,
        )
        .unwrap();
        assert_eq!(event.scope, None);
    }

    #[test]
    fn starting_is_not_a_failure() {
        let starting = Link::Starting {
            reason: "Checking adapter…".to_owned(),
        };
        assert!(starting.is_starting());
        assert!(!starting.is_up());
        let waiting = Snapshot::empty("Startup failed").link;
        assert!(!waiting.is_starting());
        assert!(!waiting.is_up());
    }

    #[test]
    fn host_only() {
        assert_eq!(host_of("http://bt.example.org/ann?uk=KEY"), "bt.example.org");
        assert_eq!(
            host_of("udp://tracker.opentrackr.org:1337/announce"),
            "tracker.opentrackr.org"
        );
    }
}
