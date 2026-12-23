//! The list of torrents being seeded, kept in `seeds.json`. It is the source of truth: the
//! sessions are rebuilt from it when they start.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
pub mod recovery;
mod reserve;
mod writer;

use anyhow::Context;
pub use librqbit::EncryptionMode;
use librqbit::KeptEnds;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Air,
    Intake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PauseReason {
    Manual,
    Queue,
    Ratio,
    DiskGuard,
    /// Stopped by the pause of the whole session (`Engine::pause_session`): resuming the
    /// session starts exactly these again.
    Session,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeedMode {
    #[default]
    Full,
    Quiet,
}

/// A category a download can be filed under. With a folder, new downloads in it go there by
/// default (the window passes that folder when adding). Its other options (`rules`: the folder
/// for incomplete downloads, share limits, speed limits, tags, masks that file new torrents
/// under it) are kept beside the name and the folder; a category that keeps their defaults is
/// written as before.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    #[serde(default)]
    pub folder: Option<PathBuf>,
    #[serde(flatten)]
    pub rules: crate::category::CategoryRules,
}

impl Category {
    /// A category with only a name and maybe a folder; its other options follow the global ones.
    pub fn new(name: impl Into<String>, folder: Option<PathBuf>) -> Self {
        Self {
            name: name.into(),
            folder,
            rules: Default::default(),
        }
    }
}

/// A tracker of a torrent whose list was changed from the window. Trackers of one tier are
/// alternatives of each other in the .torrent file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerEntry {
    pub url: String,
    #[serde(default)]
    pub tier: u32,
}

/// How a file of a download is fetched.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilePriority {
    /// Not downloaded.
    Skip,
    #[default]
    Normal,
    /// Its pieces are fetched before the normal files' (a player's pieces still come first).
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineSettings {
    pub max_active_downloads: u32,
    pub default_ratio_limit: Option<f32>,
    pub speed_mode: SpeedMode,
    /// Upload limit of the Full mode, KiB/s. None = unlimited. (Quiet mode uses
    /// `config.quiet_upload_kib`, never more than this.) Until a seeds.json has this key, the
    /// value comes from `config.upload_limit_kib`.
    pub upload_limit_kib: Option<u32>,
    /// Download limit, KiB/s, in every mode. None = unlimited.
    pub download_limit_kib: Option<u32>,
    /// DHT on or off, set from the window. None = as in config.toml.
    pub dht: Option<bool>,
    /// uTP on or off, set from the window. None = as in config.toml.
    pub utp: Option<bool>,
    pub air_port: Option<u16>,
    pub intake_port: Option<u16>,
    /// The port a network was told to use and found busy; it took another (`air_port` is that
    /// one now), and a VPN or a router may still forward this one. None once a port is set.
    pub air_port_lost: Option<u16>,
    pub intake_port_lost: Option<u16>,
    /// Air's adapter, chosen in the window. None = `interface` of config.toml.
    pub air_adapter: Option<String>,
    /// The VPNs Air has gone through under names that are given in turn (`tun0`), the newest last:
    /// another one is asked about (`known_vpn.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub air_vpns: Vec<crate::known_vpn::KnownVpn>,
    pub intake_adapter: Option<String>,
    pub intake_dht: bool,
    pub intake_utp: bool,
    pub intake_lsd: bool,
    pub intake_upnp: bool,
    /// Most peers connected at once in each session, all torrents together. None = no cap.
    pub peer_limit_global: Option<u32>,
    /// Peer limit given to each new torrent. None = the library's default (128).
    pub peer_limit_default: Option<u32>,
    /// Finished downloads seeding at once; the others wait their turn. None = all.
    pub max_active_seeds: Option<u32>,
    /// Seeding time limit given to each new download, minutes. None = no limit.
    pub default_seed_time_mins: Option<u32>,
    /// A finished download is moved here.
    pub move_completed_to: Option<PathBuf>,
    pub categories: Vec<Category>,
    /// An http(s) URL or a local file with IP ranges to refuse, for both sessions.
    pub blocklist: Option<String>,
    /// Peer addresses refused by both sessions, as typed IPs.
    pub banned: Vec<String>,
    /// socks5:// or socks5h:// proxy for Intake's peer and tracker connections. Never Air.
    pub intake_proxy: Option<String>,
    /// Protocol encryption (MSE) of each session's peer connections.
    pub air_encryption: EncryptionMode,
    pub intake_encryption: EncryptionMode,
    /// Intake's trackers, NAT-PMP, anonymous mode, embedded tracker (`netx`).
    pub net: crate::netx::NetExtras,
    /// Intake: reserve the full size of each wanted file on disk once it is checked.
    pub preallocate: bool,
    /// Intake: new downloads go here until finished, then move to their own folder.
    pub incomplete_folder: Option<PathBuf>,
    /// Intake: a file still downloading is named `<name>` plus an ending (`incomplete_suffix`).
    pub incomplete_ext: bool,
    /// The ending of unfinished files. Each download has the one its files have in its record
    /// (`Seed::incomplete_suffix`) and takes this one when it can (`engine/endings.rs`). `.!qB`
    /// (`disk::INCOMPLETE_EXT`) in a list from before it could be chosen.
    #[serde(default = "qb_suffix", skip_serializing_if = "is_qb_suffix")]
    pub incomplete_suffix: String,
    /// Intake: each finished file goes from the folder for incomplete downloads to the
    /// download's own folder at once, the rest downloads on (`engine/moves/files.rs`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub move_completed_files: bool,
    /// Intake (issue #55): the parts of files left out that chosen ones share pieces with are kept
    /// in this folder, one for all downloads, and not among the torrent's files. None: those files
    /// are made in the torrent's folder (`engine/parts.rs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parts_folder: Option<PathBuf>,
    /// Share limit action, inactive seeding time, "match all", the overall queue cap and the
    /// slow-torrent exemption (`share`).
    pub share: crate::share::ShareSettings,
    /// Rate-limit rules, upload slots and the per-peer request cap (`speed_rules`).
    pub rules: crate::speed_rules::PeerRules,
    /// The Quiet mode's own upload and download limits.
    pub alt: crate::speed_rules::AltSpeed,
    /// qBittorrent's options for adding torrents and placing their files (`adding.rs`).
    pub adding: crate::adding::AddingSettings,
    /// I2P for Intake through a SAM bridge (`i2p`); off by default.
    pub i2p: crate::i2p::I2pSettings,
    /// Start paused, Mark-of-the-Web, and the advanced knobs the engine honours
    /// (`behaviour.rs`).
    pub behaviour: crate::behaviour::Behaviour,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            max_active_downloads: 3,
            default_ratio_limit: Some(2.0),
            speed_mode: SpeedMode::Full,
            upload_limit_kib: None,
            download_limit_kib: None,
            dht: None,
            utp: None,
            air_port: None,
            intake_port: None,
            air_port_lost: None,
            intake_port_lost: None,
            air_adapter: None,
            air_vpns: Vec::new(),
            intake_adapter: None,
            intake_dht: true,
            intake_utp: false,
            intake_lsd: true,
            intake_upnp: true,
            peer_limit_global: None,
            peer_limit_default: None,
            max_active_seeds: None,
            default_seed_time_mins: None,
            move_completed_to: None,
            categories: Vec::new(),
            blocklist: None,
            banned: Vec::new(),
            intake_proxy: None,
            air_encryption: EncryptionMode::Prefer,
            intake_encryption: EncryptionMode::Prefer,
            net: Default::default(),
            preallocate: false,
            incomplete_folder: None,
            incomplete_ext: false,
            incomplete_suffix: qb_suffix(),
            move_completed_files: false,
            parts_folder: None,
            share: Default::default(),
            rules: Default::default(),
            alt: Default::default(),
            adding: crate::adding::AddingSettings::default(),
            i2p: Default::default(),
            behaviour: crate::behaviour::Behaviour::default(),
        }
    }
}

fn qb_suffix() -> String {
    crate::disk::INCOMPLETE_EXT.to_owned()
}

fn is_qb_suffix(s: &str) -> bool {
    s == crate::disk::INCOMPLETE_EXT
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DayTotals {
    pub up: u64,
    pub down: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak: Option<DayPeak>,
    /// Air's part of `up` and `down`; Intake has the rest. None on a day whose traffic came
    /// before the split was kept (older files) and on a day without traffic.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub air: Option<UpDown>,
    /// `up` and `down` by the local hour they came in; None like `air`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hours: Option<DayHours>,
    /// The most peers exchanging data in one second; 0 when unknown.
    #[serde(skip_serializing_if = "is_zero")]
    pub peers_max: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_secs(n: &u64) -> bool {
    *n == 0
}

/// The rules a torrent added now has its names read by (`Seed::names`): `name.utf-8` and
/// `path.utf-8` where it has them.
pub const NAMES_NOW: u32 = 1;

impl DayTotals {
    /// Adds a second of traffic: `air` is Air's part of it, `hour` the local hour it came in
    /// and `peers` how many peers exchanged data in it.
    pub fn add_traffic(&mut self, up: u64, down: u64, air: UpDown, hour: u32, peers: u32) {
        // A day that already had traffic without the split never gets one: half a day's split
        // would put Air's morning on Intake.
        let fresh = self.up == 0 && self.down == 0;
        if up > 0 || down > 0 {
            if fresh || self.air.is_some() {
                let part = self.air.get_or_insert_default();
                part.up = part.up.saturating_add(air.up);
                part.down = part.down.saturating_add(air.down);
            }
            if fresh || self.hours.is_some() {
                let hours = self.hours.get_or_insert_default();
                let h = (hour as usize).min(23);
                hours.up[h] = hours.up[h].saturating_add(up);
                hours.down[h] = hours.down[h].saturating_add(down);
            }
        }
        self.up = self.up.saturating_add(up);
        self.down = self.down.saturating_add(down);
        self.peers_max = self.peers_max.max(peers);
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpDown {
    pub up: u64,
    pub down: u64,
}

/// Days of the history kept one by one: two years and a month, so that twelve months can be
/// compared with the twelve before them. Older ones are added up in the archive.
const DAYS_KEPT: usize = 762;
/// Days that keep their hours too (they take most of a day's room in the file).
const HOURS_KEPT: usize = 400;

/// A day's traffic by local hour. Each row is saved as one string of 24 numbers, so 400 days
/// of hours stay a few lines each in seeds.json.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DayHours {
    #[serde(with = "hour_row")]
    pub up: [u64; 24],
    #[serde(with = "hour_row")]
    pub down: [u64; 24],
}

/// `[u64; 24]` as "0 0 5120 …". Reading is lenient: a list of numbers works too, and a missing
/// or unreadable hour is 0, since a damaged row must not keep the seeds from loading.
mod hour_row {
    use serde::{Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(row: &[u64; 24], s: S) -> Result<S::Ok, S::Error> {
        let text: Vec<String> = row.iter().map(u64::to_string).collect();
        s.serialize_str(&text.join(" "))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u64; 24], D::Error> {
        struct Row;
        impl<'de> de::Visitor<'de> for Row {
            type Value = [u64; 24];

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("24 numbers")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                let mut row = [0; 24];
                for (slot, word) in row.iter_mut().zip(v.split_ascii_whitespace()) {
                    *slot = word.parse().unwrap_or(0);
                }
                Ok(row)
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut row = [0; 24];
                let mut i = 0;
                while let Some(v) = seq.next_element::<serde_json::Value>()? {
                    if let Some(slot) = row.get_mut(i) {
                        *slot = v.as_u64().unwrap_or(0);
                    }
                    i += 1;
                }
                Ok(row)
            }
        }
        d.deserialize_any(Row)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyMark {
    pub copies: u32,
    pub at_unix: Option<u64>,
}

/// A count (bytes, connections, seconds) by Unix clock hour, with the most recent recorded
/// hour at the end.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HourRing {
    last_hour: Option<u64>,
    #[serde(with = "hour_row")]
    bytes: [u64; 24],
}

impl HourRing {
    fn is_empty(&self) -> bool {
        self.last_hour.is_none()
    }

    pub(crate) fn add(&mut self, at_unix: u64, bytes: u64) {
        let hour = at_unix / 3600;
        if let Some(last) = self.last_hour
            && let Some(age) = last.checked_sub(hour)
            && age < 24
        {
            let slot = &mut self.bytes[23 - age as usize];
            *slot = slot.saturating_add(bytes);
        } else {
            self.bytes = self.aligned(at_unix);
            self.bytes[23] = bytes;
            self.last_hour = Some(hour);
        }
    }

    pub(crate) fn aligned(&self, at_unix: u64) -> [u64; 24] {
        let hour = at_unix / 3600;
        let mut bytes = [0; 24];
        if let Some(last) = self.last_hour {
            let shift = hour.abs_diff(last).min(24) as usize;
            if hour >= last {
                bytes[..24 - shift].copy_from_slice(&self.bytes[shift..]);
            } else {
                bytes[shift..].copy_from_slice(&self.bytes[..24 - shift]);
            }
        }
        bytes
    }
}

/// One clock hour of Air: what happened while BoltTorrent counted it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AirHour {
    /// Peers that connected to us themselves.
    pub incoming: u64,
    /// How long Air's session was running in this hour; 0: it was not (no adapter, or BoltTorrent
    /// was closed).
    pub up_secs: u64,
}

/// Air's incoming connections and its running time, by the hour.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AirHours {
    /// When the counting began: the hours before it are unknown, not zero.
    since_unix: Option<u64>,
    incoming: HourRing,
    up_secs: HourRing,
}

impl AirHours {
    fn is_empty(&self) -> bool {
        self.since_unix.is_none()
    }

    pub(crate) fn add(&mut self, at_unix: u64, incoming: u64, up_secs: u64) {
        self.since_unix.get_or_insert(at_unix);
        if incoming > 0 {
            self.incoming.add(at_unix, incoming);
        }
        if up_secs > 0 {
            self.up_secs.add(at_unix, up_secs);
        }
    }

    /// The last 24 clock hours, oldest first; the last is the current one so far. None: before
    /// the counting began.
    pub(crate) fn aligned(&self, at_unix: u64) -> [Option<AirHour>; 24] {
        let hour = at_unix / 3600;
        let incoming = self.incoming.aligned(at_unix);
        let up_secs = self.up_secs.aligned(at_unix);
        std::array::from_fn(|i| {
            let this = hour.checked_sub(23 - i as u64)?;
            (this >= self.since_unix? / 3600).then_some(AirHour {
                incoming: incoming[i],
                up_secs: up_secs[i],
            })
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayPeak {
    pub bytes_per_sec: u64,
    pub at_unix: u64,
    pub kind: Kind,
}

/// A summary of the days that have rolled out of the daily history.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DailyArchive {
    pub up: u64,
    pub down: u64,
    pub first_day: Option<String>,
    pub best_day: Option<(String, u64)>,
    pub last_day: Option<String>,
    pub upload_streak: u32,
    pub longest_upload_streak: u32,
    /// The fastest moment of the days rolled out since this was kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak: Option<DayPeak>,
    /// The day with the most peers at once among those rolled out, and how many.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub most_peers: Option<(String, u32)>,
}

impl DailyArchive {
    /// [`Self::add_day`] with the rest a day keeps: its peak speed and its peers.
    pub fn add_totals(&mut self, date: &str, day: &DayTotals) {
        self.add_day(date, day.up, day.down);
        if let Some(peak) = day.peak
            && self
                .peak
                .is_none_or(|best| peak.bytes_per_sec > best.bytes_per_sec)
        {
            self.peak = Some(peak);
        }
        if day.peers_max > 0
            && self
                .most_peers
                .as_ref()
                .is_none_or(|(_, most)| day.peers_max > *most)
        {
            self.most_peers = Some((date.to_owned(), day.peers_max));
        }
    }

    /// Extend the summary with one day in chronological order.
    pub fn add_day(&mut self, date: &str, up: u64, down: u64) {
        self.up = self.up.saturating_add(up);
        self.down = self.down.saturating_add(down);
        self.first_day.get_or_insert_with(|| date.to_owned());
        let total = up.saturating_add(down);
        if total > 0 && self.best_day.as_ref().is_none_or(|(_, best)| total > *best) {
            self.best_day = Some((date.to_owned(), total));
        }
        let parse = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
        let yesterday = parse(date).and_then(|d| d.pred_opt());
        self.upload_streak = if up == 0 {
            0
        } else if yesterday.is_some() && self.last_day.as_deref().and_then(parse) == yesterday {
            self.upload_streak.saturating_add(1)
        } else {
            1
        };
        self.longest_upload_streak = self.longest_upload_streak.max(self.upload_streak);
        self.last_day = Some(date.to_owned());
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seed {
    /// Lower-case hex info hash.
    pub info_hash: String,
    pub name: String,
    pub total_bytes: u64,
    /// The folder the torrent's files are read from.
    pub folder: PathBuf,
    /// Our copy of the .torrent file.
    pub torrent_file: PathBuf,
    pub added_unix: u64,
    pub uploaded_total: u64,
    pub paused: bool,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub only_files: Option<Vec<usize>>,
    #[serde(default)]
    pub queue_pos: u32,
    #[serde(default)]
    pub ratio_limit: Option<f32>,
    #[serde(default)]
    pub downloaded_total: u64,
    #[serde(default)]
    pub finished_unix: Option<u64>,
    #[serde(default)]
    pub first_copy_unix: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copy_marks: Vec<CopyMark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_marks_since: Option<u64>,
    #[serde(default, skip_serializing_if = "HourRing::is_empty")]
    pub up_hours: HourRing,
    /// Saved as an older build reads it: a pause by the session's pause is written as a
    /// manual one plus `session_paused` (an older build refuses the whole file over a reason
    /// it does not know). Both forms are read.
    #[serde(default, serialize_with = "pause_reason_compat")]
    pub pause_reason: Option<PauseReason>,
    #[serde(default)]
    pub magnet: Option<String>,
    /// This torrent's own upload limit, KiB/s; the global limits apply on top.
    #[serde(default)]
    pub up_limit_kib: Option<u32>,
    #[serde(default)]
    pub down_limit_kib: Option<u32>,
    /// Most peers connected at once. None = the library's default.
    #[serde(default)]
    pub peer_limit: Option<u32>,
    /// Files fetched before the others (Intake).
    #[serde(default)]
    pub high_files: Vec<usize>,
    /// The tracker list as changed from the window. None = the .torrent file's.
    #[serde(default)]
    pub trackers: Option<Vec<TrackerEntry>>,
    /// Stop seeding after this long (Intake); whichever of this and the ratio comes first.
    #[serde(default)]
    pub seed_time_limit_mins: Option<u32>,
    /// Time spent seeding so far.
    #[serde(default)]
    pub seeding_secs: u64,
    /// Ignores the download and seed queues until paused.
    #[serde(default)]
    pub forced: bool,
    /// The name shown in the list instead of the torrent's own. Files are not renamed.
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// BEP 16 super seeding while this torrent has every piece.
    #[serde(default)]
    pub super_seeding: bool,
    /// The web seeds (HTTP sources, BEP 19) as changed from the window (Intake). None = the
    /// .torrent file's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_seeds: Option<Vec<String>>,
    /// The BEP 17 HTTP seeds as changed from the window, saved with `web_seeds`. None = the
    /// .torrent file's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_seeds: Option<Vec<String>>,
    /// Intake: pieces in the torrent's order (qBittorrent's "Download in sequential order").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sequential: bool,
    /// Intake: the first and last pieces of each file before the others.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_last_pieces: bool,
    /// Intake: files renamed from the window, by file index: the new path inside `folder`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub renames: BTreeMap<usize, Vec<String>>,
    /// Intake: files deleted from the disk while the rest is seeded (issue #34), by file index:
    /// what is kept of each for the files it shares pieces with (`disk::kept_path`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub deleted_files: BTreeMap<usize, KeptEnds>,
    /// Intake, while it downloads into the folder for incomplete downloads: the folder it
    /// moves to when finished (multi-file torrents keep their own folder inside it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_folder: Option<PathBuf>,
    /// Intake: finished, and its move to the folder for finished downloads
    /// (`EngineSettings::move_completed_to`) is still to be made. Kept here so that a failed
    /// move, or one the program's end came before, is made later.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub move_due: bool,
    /// Intake: "Download complete" is said after that move.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done_due: bool,
    /// Which share limits follow the global ones, the inactive seeding time and the action
    /// (`share`).
    #[serde(default, skip_serializing_if = "crate::share::SeedShare::is_default")]
    pub share: crate::share::SeedShare,
    /// How the files were placed in the chosen folder; None = as the torrent has it (all
    /// downloads added before layouts existed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<crate::adding::ContentLayout>,
    /// Automatic torrent management (Intake): the folder follows the category.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_tmm: bool,
    /// Stop condition "files checked": paused once the check that is running ends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop_when_checked: bool,
    /// Paused by the session's pause (`pause_reason` is then saved as `manual`, see there).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub session_paused: bool,
    /// Paused by hand together with all the others ("Pause all"), not alone: the list says so
    /// (issue #39). `pause_reason` is `Manual` then, as for one paused by itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused_with_all: bool,
    /// Seconds an unfinished, running download has received nothing (`Telemetry`), since its
    /// last byte.
    #[serde(default, skip_serializing_if = "is_zero_secs")]
    pub stalled_secs: u64,
    /// Intake: files that are in another folder than `folder` for a while, the folder for
    /// incomplete downloads or the download's own one (`Seed::file_folder`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Split>,
    /// The rules its .torrent's names are read by (`Seed::name_rules`), as when it was added:
    /// 0 in a record from before `name.utf-8` was read, whose files keep the names they got
    /// then; `NAMES_NOW` in a new one, and in an old one whose files turned out to lie under
    /// today's names (`engine/found_names.rs`). Nothing on the disk is renamed when the rules
    /// change.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub names: u32,
    /// What the last part of `folder` is: a folder of its own, the folder it was found in, or
    /// none (its files lie straight in `folder`). None in a record from before it was kept:
    /// `Seed::root` says it by the layout then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<crate::adding::Root>,
    /// Intake: its folder was pointed at by hand ("Use existing folder…", issue #14). It stays
    /// there: no move to the folder for completed downloads, no category folder. A move asked
    /// for ("Move files…") still takes it elsewhere.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folder_by_hand: bool,
    /// Intake: the folder pointed at by hand holds only a part of its files, found so. It stays
    /// paused until the user lets the rest download there (`Engine::download_rest`); a plain
    /// start is refused meanwhile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found_part: Option<crate::status::FoundFiles>,
    /// Intake (issue #29): its saved bitfield was marked complete by hand ("Mark as complete"),
    /// never checked. Until a full check reads its pieces, each one is hashed before its first
    /// upload; the bitfield is never taken plainly or by a sample (a sample could miss a damaged
    /// piece), and when it cannot be taken so, every piece is checked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marked_complete: bool,
    /// Intake: the ending its unfinished files get, so its files are always found under the name
    /// they were given, whatever the settings say now. None: `.!qB`, as in every record from
    /// before the ending could be chosen and every download brought over from qBittorrent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incomplete_suffix: Option<String>,
    /// Intake: the endings some of its files may still have, from before `incomplete_suffix`
    /// (issue #37). Saved before the first file is renamed and emptied when none has them any
    /// more, so a crash in between, or a file another program holds, loses no file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suffixes_before: Vec<String>,
    /// Intake: complete once, its files not found, and the user let it download them again
    /// (`Engine::download_again`). Until it is complete a start does not ask once more.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fetch_again: bool,
    /// Intake: its files left out were looked for in qBittorrent's folder `.unwanted` (issue #54,
    /// `engine/unwanted.rs`). That reads pieces, so it is done once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looked_aside: bool,
    /// Intake (issue #55): the files left out whose parts are kept apart from the torrent's files.
    /// None: it was not looked at so yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<Parts>,
}

/// Where parts of files left out are kept (`EngineSettings::parts_folder` as it was when they were
/// put there).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parts {
    pub folder: PathBuf,
    /// By torrent file index: which bytes of the file its small file has.
    #[serde(default)]
    pub files: BTreeMap<usize, KeptEnds>,
}

/// Files of a download kept apart from its folder: the new files of a finished download in the
/// folder for incomplete downloads, or the finished files of one still downloading there,
/// already in the download's own folder.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Split {
    /// Taken like `Seed::folder`: a multi-file torrent's own folder is part of it.
    pub folder: PathBuf,
    /// By torrent file index.
    pub files: BTreeSet<usize>,
}

/// `PauseReason::Session` goes to the file as `manual` (with `Seed::session_paused`).
fn pause_reason_compat<S: serde::Serializer>(
    reason: &Option<PauseReason>,
    s: S,
) -> Result<S::Ok, S::Error> {
    let saved = match reason {
        Some(PauseReason::Session) => Some(PauseReason::Manual),
        other => *other,
    };
    saved.serialize(s)
}

impl Seed {
    /// The endings its unfinished files get and may have; one that is not valid counts as
    /// `.!qB` (`disk::checked_suffix`).
    pub(crate) fn endings(&self) -> crate::disk::Endings {
        let mut endings =
            crate::disk::Endings::only(crate::disk::checked_suffix(self.incomplete_suffix.as_deref()));
        for s in &self.suffixes_before {
            let s = crate::disk::checked_suffix(Some(s));
            if !endings.all().any(|e| e == s) {
                endings.before.push(s.to_owned());
            }
        }
        endings
    }

    pub(crate) fn set_endings(&mut self, endings: &crate::disk::Endings) {
        self.incomplete_suffix =
            (endings.now != crate::disk::INCOMPLETE_EXT).then(|| endings.now.clone());
        self.suffixes_before.clone_from(&endings.before);
    }

    /// How its .torrent's names are read (`names`): every time the torrent is read again, at a
    /// start, by Air, for a rename, the Web API.
    pub fn name_rules(&self) -> librqbit::NameRules {
        match self.names {
            0 => librqbit::NameRules::Legacy,
            _ => librqbit::NameRules::Utf8,
        }
    }

    /// What the last part of `folder` is (`adding::Root`). A record from before it was kept
    /// says it by its layout, as then: its own folder when its files were put in one, the
    /// folder Air found a multi-file torrent in.
    pub fn root(&self, multi_file: bool) -> crate::adding::Root {
        use crate::adding::Root;
        match (self.root, self.kind) {
            (Some(root), _) => root,
            (None, Kind::Air) if multi_file => Root::Found,
            (None, Kind::Air) => Root::None,
            (None, Kind::Intake) => crate::adding::root_of(self.layout, multi_file),
        }
    }

    /// The name of its root folder, the last part of `folder`; None when its files lie
    /// straight in `folder`.
    pub fn root_name(&self, multi_file: bool) -> Option<&std::ffi::OsStr> {
        match self.root(multi_file) {
            crate::adding::Root::None => None,
            _ => self.folder.file_name(),
        }
    }

    /// Where its files are when it is put into `base`: its root folder goes along by its name.
    pub fn content_in(&self, multi_file: bool, base: &Path) -> PathBuf {
        match self.root_name(multi_file) {
            Some(name) => base.join(name),
            None => base.to_owned(),
        }
    }

    /// Where it goes once finished, if anywhere: `global`, the folder for completed downloads,
    /// or the folder it was added for while it downloads in the one for incomplete downloads.
    /// A folder pointed at by hand stays where it is.
    pub fn done_folder<'a>(&'a self, global: Option<&'a PathBuf>) -> Option<&'a PathBuf> {
        let global = global.filter(|_| !self.folder_by_hand);
        global.or(self.final_folder.as_ref())
    }

    /// Its folder was made for it (`Root::Own`): it goes with its files once empty. A folder
    /// chosen or found stays.
    pub fn owns_folder(&self, multi_file: bool) -> bool {
        self.root(multi_file) == crate::adding::Root::Own
    }

    pub(crate) fn set_pause_reason(&mut self, reason: Option<PauseReason>) {
        self.pause_reason = reason;
        self.paused = reason.is_some();
        self.session_paused = reason == Some(PauseReason::Session);
        self.paused_with_all = false;
    }

    /// The name shown in the list and the journal.
    pub fn shown_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }

    /// Of a file left out whose parts are kept apart (issue #55): the small file they are in, which
    /// may not be there yet, and which bytes of the file it has.
    pub(crate) fn part_of(&self, index: usize) -> Option<(PathBuf, KeptEnds)> {
        let parts = self.parts.as_ref()?;
        let ends = parts.files.get(&index)?;
        Some((crate::disk::part_path(&parts.folder, &self.info_hash, index), *ends))
    }

    /// The folder file `index` is in now: `folder`, or the other one for a file in `split`.
    pub fn file_folder(&self, index: usize) -> &Path {
        match &self.split {
            Some(split) if split.files.contains(&index) => &split.folder,
            _ => &self.folder,
        }
    }

    /// Notes that `files` are in `folder` now. Refused when that would leave the download's
    /// files in three folders: the list could not say where each one is.
    pub(crate) fn put_files(&mut self, files: &BTreeSet<usize>, folder: &Path) -> anyhow::Result<()> {
        if folder == self.folder {
            if let Some(split) = &mut self.split {
                split.files.retain(|i| !files.contains(i));
                if split.files.is_empty() {
                    self.split = None;
                }
            }
            return Ok(());
        }
        let kept = match self.split.take() {
            None => Split {
                folder: folder.to_owned(),
                files: files.clone(),
            },
            Some(mut split) if split.folder == folder => {
                split.files.extend(files);
                split
            }
            // All the files kept apart go to the new place.
            Some(split) if split.files.is_subset(files) => Split {
                folder: folder.to_owned(),
                files: files.clone(),
            },
            Some(split) => {
                let text = format!(
                    "The files of \"{}\" would be in three folders: {}, {} and {}",
                    self.shown_name(),
                    self.folder.display(),
                    split.folder.display(),
                    folder.display()
                );
                self.split = Some(split);
                anyhow::bail!(text);
            }
        };
        self.split = Some(kept);
        Ok(())
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Store {
    #[serde(skip)]
    writer: Option<writer::Writer>,
    #[serde(skip)]
    path: PathBuf,
    pub seeds: Vec<Seed>,
    #[serde(default)]
    pub settings: EngineSettings,
    #[serde(default)]
    pub daily: BTreeMap<String, DayTotals>,
    #[serde(default)]
    pub daily_archive: DailyArchive,
    /// The file had no `settings.upload_limit_kib` yet (new or older file): the engine takes
    /// the limit from config.toml once.
    #[serde(skip)]
    pub(crate) upload_limit_unset: bool,
    /// The networks whose session is paused (`Engine::pause_session`), kept even when no
    /// torrent was running to be stopped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paused_sessions: Vec<Kind>,
    /// Air's incoming connections by the hour; absent until Air has run once.
    #[serde(default, skip_serializing_if = "AirHours::is_empty")]
    pub air_hours: AirHours,
}

impl Store {
    pub fn load(path: PathBuf) -> anyhow::Result<Self> {
        let damaged = || {
            let backup = path.with_extension("json.bak");
            if backup.is_file() {
                format!(
                    "{} is damaged. The list was not changed. Check the previous copy at {} before restoring it.",
                    path.display(),
                    backup.display()
                )
            } else {
                format!("{} is damaged", path.display())
            }
        };
        let mut store = match std::fs::read(&path) {
            Ok(text) => {
                let value: serde_json::Value =
                    serde_json::from_slice(&text).with_context(damaged)?;
                let has_limit = value
                    .get("settings")
                    .and_then(|s| s.get("upload_limit_kib"))
                    .is_some();
                let mut store = serde_json::from_value::<Self>(value).with_context(damaged)?;
                store.upload_limit_unset = !has_limit;
                store
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let backup = path.with_extension("json.bak");
                anyhow::ensure!(
                    !backup.try_exists()?,
                    "{} is missing. Check the previous copy at {} before starting a new list.",
                    path.display(),
                    backup.display()
                );
                Self {
                    upload_limit_unset: true,
                    ..Self::default()
                }
            }
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        };
        store.path = path;
        for seed in &mut store.seeds {
            let reason = match seed.pause_reason {
                // Saved for older builds as a manual pause with the session's mark.
                Some(PauseReason::Manual) if seed.session_paused => Some(PauseReason::Session),
                reason => reason.or(seed.paused.then_some(PauseReason::Manual)),
            };
            let with_all = seed.paused_with_all && reason == Some(PauseReason::Manual);
            seed.set_pause_reason(reason);
            seed.paused_with_all = with_all;
        }
        store.trim_daily();
        Ok(store)
    }

    /// Writes through a temporary file so a crash cannot leave half a file.
    fn write_direct(&self) -> anyhow::Result<()> {
        #[cfg(test)]
        if let Some((_, left)) = FAILING_SAVES.lock().iter_mut().find(|(p, _)| *p == self.path) {
            anyhow::ensure!(*left > 0, "Could not save {}: a test said so", self.path.display());
            *left -= 1;
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Avoid megabytes of indentation in the selected-file arrays of large libraries.
        // Both forms use the same schema and are accepted by every previous version.
        let bytes = if self.seeds.len() >= 1_000 {
            serde_json::to_vec(self)?
        } else {
            serde_json::to_vec_pretty(self)?
        };
        reserve::with_reserve(&self.path, bytes.len() as u64, || {
            write_generation::<Self>(&self.path, &bytes)
        })
    }

    pub fn find(&self, info_hash: &str) -> Option<&Seed> {
        self.seeds.iter().find(|s| s.info_hash == info_hash)
    }

    pub fn find_mut(&mut self, info_hash: &str) -> Option<&mut Seed> {
        self.seeds.iter_mut().find(|s| s.info_hash == info_hash)
    }

    pub(crate) fn trim_daily(&mut self) {
        for _ in 0..self.daily.len().saturating_sub(DAYS_KEPT) {
            let (date, day) = self
                .daily
                .pop_first()
                .expect("daily history is over capacity");
            self.daily_archive.add_totals(&date, &day);
        }
        // Called every second: the days past the limit lost their hours before, so the walk
        // ends at the first one that has none.
        for day in self.daily.values_mut().rev().skip(HOURS_KEPT) {
            if day.hours.take().is_none() {
                break;
            }
        }
    }
}

/// Lists whose saves fail from some save on, by their path: how many saves still go well. A save
/// that fails after one that worked is what moving a seeds.json out of the way cannot make.
#[cfg(test)]
static FAILING_SAVES: parking_lot::Mutex<Vec<(PathBuf, usize)>> = parking_lot::Mutex::new(Vec::new());

/// Tests: the saves of the list at `list` fail once `good` more have gone well, until
/// `saves_work_again`.
#[cfg(test)]
pub(crate) fn saves_fail_after(list: &Path, good: usize) {
    let mut failing = FAILING_SAVES.lock();
    failing.retain(|(p, _)| p != list);
    failing.push((list.to_owned(), good));
}

#[cfg(test)]
pub(crate) fn saves_work_again(list: &Path) {
    FAILING_SAVES.lock().retain(|(p, _)| p != list);
}

/// Flush a complete JSON document before replacing the destination in the same folder.
pub fn save_json(path: &std::path::Path, value: &impl Serialize) -> anyhow::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(value)?)
}

/// Keep one independently flushed, readable generation. Never rotate truncated JSON or
/// a document of the wrong shape into the backup, even if the primary changed after load.
pub fn save_json_with_backup<T: Serialize + serde::de::DeserializeOwned>(
    path: &std::path::Path,
    value: &T,
) -> anyhow::Result<()> {
    write_generation::<T>(path, &serde_json::to_vec_pretty(value)?)
}

fn write_generation<T: serde::de::DeserializeOwned>(path: &std::path::Path, bytes: &[u8]) -> anyhow::Result<()> {
    let backup = path.with_extension("json.bak");
    match std::fs::read(path) {
        Ok(old) => {
            if old == bytes && backup.is_file() {
                return Ok(());
            }
            if serde_json::from_slice::<T>(&old).is_ok()
                && let Err(e) = write_atomic(&backup, &old)
            {
                // A read-only backup must never block saving the running session.
                tracing::warn!("Cannot save {}: {e:#}", backup.display());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            write_atomic(path, bytes)?;
            if !backup.exists()
                && let Err(e) = write_atomic(&backup, bytes)
            {
                tracing::warn!("Cannot save {}: {e:#}", backup.display());
            }
            return Ok(());
        }
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
    write_atomic(path, bytes)
}

/// Writes a complete document to a separate file before publishing its name.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write as _;
    let dir = path.parent().context("missing JSON file name")?;
    // Not `NamedTempFile::new_in`: it marks its files temporary, and the list would keep the mark.
    let mut file = tempfile::Builder::new().make_in(dir, |p| std::fs::File::create_new(p))?;
    file.write_all(bytes)?;
    // After a power cut a renamed file whose data was never flushed can read back as zeros.
    file.as_file().sync_all()?;
    // Not `persist`: its MoveFileEx says "Access is denied" while anything has the old file open,
    // even a reader that lets it be replaced (another thread, the installer counting the torrents,
    // the virus scan of the version written a moment before). `rename` then replaces it the way
    // Unix does, where the drive allows.
    std::fs::rename(file.path(), path)?;
    file.disable_cleanup(true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "manual large-library disk benchmark"]
    fn large_library_writes() {
        use std::time::Instant;
        for count in [5000, 20000] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("seeds.json");
            let mut store = Store::load(path.clone()).unwrap();
            store.seeds = (0..count).map(|i| Seed {
                info_hash: format!("{i:040x}"),
                name: format!("Archive {i}"),
                folder: dir.path().join(format!("data-{i}")),
                torrent_file: dir.path().join(format!("{i}.torrent")),
                only_files: Some((0..100).collect()),
                ..Seed::default()
            }).collect();
            store.save().unwrap();
            store.start_writer().unwrap();
            let mut samples = Vec::new();
            let mut locks = Vec::new();
            for n in 1..=5 {
                store.seeds[0].uploaded_total = n;
                let t = Instant::now();
                let receipt = store.enqueue().unwrap();
                locks.push(t.elapsed().as_micros());
                receipt.blocking_recv().unwrap().unwrap();
                samples.push(t.elapsed().as_micros());
            }
            locks.sort();
            println!("{count} rows, median lock {} us", locks[2]);
            samples.sort();
            println!("{count} rows, {} bytes, median save {} us", std::fs::metadata(&path).unwrap().len(), samples[2]);
            assert_eq!(Store::load(path).unwrap().seeds[0].uploaded_total, 5);
        }
    }

    #[test]
    fn recovery_copy_is_validated_and_never_resumed_silently() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        let backup = dir.path().join("seeds.json.bak");
        let mut store = Store::load(path.clone()).unwrap();
        store.seeds.push(Seed {
            name: "original".into(),
            ..Seed::default()
        });
        store.save().unwrap();
        let first = std::fs::read(&path).unwrap();
        assert_eq!(std::fs::read(&backup).unwrap(), first);
        store.seeds[0].name = "renamed".into();
        store.save().unwrap();
        assert_eq!(std::fs::read(&backup).unwrap(), first);
        for bad in [br#"{"seeds":"#.as_slice(), b"{}", &[0; 20], &[0xff]] {
            std::fs::write(&path, bad).unwrap();
            let err = Store::load(path.clone()).unwrap_err().to_string();
            assert!(err.contains("seeds.json.bak"), "{err}");
            assert_eq!(std::fs::read(&path).unwrap(), bad);
            // A running instance still has a good in-memory list.
            store.save().unwrap();
            assert_eq!(std::fs::read(&backup).unwrap(), first);
        }
        std::fs::remove_file(&path).unwrap();
        assert!(Store::load(path.clone()).is_err());
        assert!(!path.exists());
        assert_eq!(Store::load(backup).unwrap().seeds[0].name, "original");
    }

    /// Something reading the list at that moment (another thread, the installer, the virus scan
    /// of the version just written) does not make a save fail with "Access is denied", and the
    /// saved list is an ordinary file, not one marked temporary.
    #[test]
    fn a_save_replaces_a_list_that_is_open_for_reading() {
        use std::io::Read as _;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        let mut store = Store::load(path.clone()).unwrap();
        store.save().unwrap();
        // Opened as Rust and most programs open a file to read it: they let it be deleted.
        let mut reader = std::fs::File::open(&path).unwrap();
        store.seeds.push(Seed {
            name: "new".into(),
            ..Seed::default()
        });
        store.save().unwrap();
        let mut old = String::new();
        reader.read_to_string(&mut old).unwrap();
        assert!(!old.contains("\"new\""), "the reader keeps the version it opened: {old}");
        drop(reader);
        assert_eq!(Store::load(path.clone()).unwrap().seeds[0].name, "new");
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt as _;
            const TEMPORARY: u32 = 0x100;
            for file in [&path, &path.with_extension("json.bak")] {
                let attributes = std::fs::metadata(file).unwrap().file_attributes();
                assert_eq!(attributes & TEMPORARY, 0, "{}", file.display());
            }
        }
    }

    #[test]
    fn legacy_daily_history_rolls_into_the_archive_and_peaks_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        std::fs::write(
            &path,
            r#"{"seeds":[],"daily":{"2025-01-01":{"up":7,"down":11}}}"#,
        )
        .unwrap();
        let mut store = Store::load(path.clone()).unwrap();
        assert_eq!(store.daily["2025-01-01"].peak, None);
        let first = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let peak = DayPeak {
            bytes_per_sec: 100,
            at_unix: 1,
            kind: Kind::Air,
        };
        for offset in 1..=DAYS_KEPT as u64 {
            let date = first + chrono::Days::new(offset);
            store.daily.insert(
                date.to_string(),
                DayTotals {
                    up: 1,
                    down: 0,
                    peak: Some(peak),
                    hours: Some(DayHours::default()),
                    ..DayTotals::default()
                },
            );
        }
        store.trim_daily();
        store.save().unwrap();
        let store = Store::load(path).unwrap();
        assert_eq!(store.daily.len(), DAYS_KEPT);
        let with_hours = store.daily.values().filter(|d| d.hours.is_some()).count();
        assert_eq!(with_hours, HOURS_KEPT, "the newest keep their hours");
        assert!(store.daily.values().next_back().unwrap().hours.is_some());
        assert_eq!(store.daily["2025-01-02"].peak, Some(peak));
        assert_eq!((store.daily_archive.up, store.daily_archive.down), (7, 11));
        assert_eq!(store.daily_archive.first_day.as_deref(), Some("2025-01-01"));
        assert_eq!(store.daily_archive.upload_streak, 1);
    }

    #[test]
    fn days_keep_the_air_split_hours_and_peers_and_old_days_read_without_them() {
        let air = |up, down| UpDown { up, down };
        let mut day = DayTotals::default();
        day.add_traffic(0, 0, air(0, 0), 3, 0);
        assert_eq!((day.air, day.hours), (None, None));
        day.add_traffic(100, 40, air(70, 0), 21, 12);
        day.add_traffic(10, 0, air(0, 0), 23, 30);
        day.add_traffic(5, 5, air(5, 0), 99, 4);
        assert_eq!((day.up, day.down, day.peers_max), (115, 45, 30));
        assert_eq!(day.air, Some(air(75, 0)));
        let hours = day.hours.unwrap();
        assert_eq!((hours.up[21], hours.down[21]), (100, 40));
        assert_eq!((hours.up[23], hours.down[23]), (15, 5));
        assert_eq!(hours.up.iter().sum::<u64>(), day.up);

        // Saved compactly and read back the same; a list of numbers reads too.
        let text = serde_json::to_string(&day).unwrap();
        assert!(text.contains(r#""up":"0 0 0"#), "{text}");
        assert_eq!(serde_json::from_str::<DayTotals>(&text).unwrap(), day);
        let listed: DayTotals = serde_json::from_str(
            r#"{"up":3,"down":0,"hours":{"up":[0,1,2,"x"],"down":"7 bad 9"}}"#,
        )
        .unwrap();
        let hours = listed.hours.unwrap();
        assert_eq!(
            (hours.up[..4].to_vec(), hours.up[23]),
            (vec![0, 1, 2, 0], 0)
        );
        assert_eq!(hours.down[..3], [7, 0, 9]);

        // A day of an older file had traffic before the split: it never gets half of one.
        let mut old: DayTotals = serde_json::from_str(r#"{"up":7,"down":11}"#).unwrap();
        assert_eq!((old.air, old.hours, old.peers_max), (None, None, 0));
        old.add_traffic(10, 0, air(10, 0), 5, 2);
        assert_eq!(
            (old.up, old.air, old.hours, old.peers_max),
            (17, None, None, 2)
        );
        assert_eq!(
            serde_json::to_string(&old).unwrap(),
            r#"{"up":17,"down":11,"peers_max":2}"#
        );
    }

    #[test]
    fn the_archive_keeps_the_peak_and_the_most_peers_of_rolled_out_days() {
        let peak = |bytes_per_sec| DayPeak {
            bytes_per_sec,
            at_unix: bytes_per_sec,
            kind: Kind::Intake,
        };
        let mut archive = DailyArchive::default();
        let day = |up, fast, peers_max| DayTotals {
            up,
            peak: Some(peak(fast)),
            peers_max,
            ..DayTotals::default()
        };
        archive.add_totals("2025-01-01", &day(5, 200, 9));
        archive.add_totals("2025-01-02", &day(6, 100, 40));
        archive.add_totals("2025-01-03", &DayTotals::default());
        assert_eq!(archive.peak, Some(peak(200)));
        assert_eq!(archive.most_peers, Some(("2025-01-02".into(), 40)));
        assert_eq!((archive.up, archive.longest_upload_streak), (11, 2));
        // An archive of an older file reads without them.
        let old: DailyArchive = serde_json::from_str(r#"{"up":1,"down":2}"#).unwrap();
        assert_eq!((old.peak, old.most_peers), (None, None));
    }

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        let mut s = Store::load(path.clone()).unwrap();
        assert!(s.seeds.is_empty());
        let seed = Seed {
            info_hash: "ab".repeat(20),
            name: "Release".into(),
            total_bytes: 10,
            folder: "Rel".into(),
            torrent_file: "x.torrent".into(),
            added_unix: 1,
            uploaded_total: 5,
            paused: false,
            kind: Kind::Intake,
            only_files: Some(vec![1]),
            queue_pos: 2,
            ratio_limit: Some(0.5),
            downloaded_total: 10,
            finished_unix: Some(4),
            first_copy_unix: None,
            pause_reason: None,
            magnet: None,
            up_limit_kib: Some(64),
            peer_limit: Some(20),
            high_files: vec![1],
            trackers: Some(vec![TrackerEntry {
                url: "http://t/announce".into(),
                tier: 2,
            }]),
            seed_time_limit_mins: Some(90),
            seeding_secs: 33,
            forced: true,
            display_name: Some("Shown".into()),
            category: Some("Films".into()),
            tags: vec!["a".into()],
            super_seeding: true,
            ..Default::default()
        };
        s.seeds.push(seed);
        s.settings.intake_encryption = EncryptionMode::Require;
        s.settings.categories.push(Category::new("Films", Some("D:\\Films".into())));
        s.settings.banned.push("10.0.0.1".into());
        s.save().unwrap();
        let s2 = Store::load(path).unwrap();
        assert_eq!(s2.seeds.len(), 1);
        let got = &s2.seeds[0];
        assert_eq!(got.uploaded_total, 5);
        assert_eq!(got.kind, Kind::Intake);
        assert_eq!(got.only_files, Some(vec![1]));
        assert_eq!(got.ratio_limit, Some(0.5));
        assert_eq!((got.up_limit_kib, got.down_limit_kib), (Some(64), None));
        assert_eq!(got.peer_limit, Some(20));
        assert_eq!(got.high_files, vec![1]);
        assert_eq!(got.trackers.as_ref().unwrap()[0].tier, 2);
        assert_eq!((got.seed_time_limit_mins, got.seeding_secs), (Some(90), 33));
        assert!(got.forced);
        assert_eq!(got.shown_name(), "Shown");
        assert_eq!(got.category.as_deref(), Some("Films"));
        assert_eq!(got.tags, ["a"]);
        assert_eq!(s2.settings.categories, s.settings.categories);
        assert_eq!(s2.settings.banned, ["10.0.0.1"]);
        assert!(got.super_seeding);
        assert_eq!(s2.settings.air_encryption, EncryptionMode::Prefer);
        assert_eq!(s2.settings.intake_encryption, EncryptionMode::Require);
        let text = std::fs::read_to_string(dir.path().join("seeds.json")).unwrap();
        assert!(text.contains(r#""intake_encryption": "require""#));
    }

    /// A seeds.json written before per-torrent controls existed loads with every new field at
    /// its default.
    #[test]
    fn older_store_loads_without_the_new_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        std::fs::write(
            &path,
            r#"{"seeds":[{"info_hash":"abcd","name":"Release","total_bytes":10,"folder":"Rel",
               "torrent_file":"x.torrent","added_unix":1,"uploaded_total":5,"paused":false,
               "kind":"intake","only_files":[0],"queue_pos":3,"ratio_limit":2.0}],
               "settings":{"max_active_downloads":4,"default_ratio_limit":1.5,"upload_limit_kib":null,
               "intake_dht":false}}"#,
        )
        .unwrap();
        let s = Store::load(path).unwrap();
        let seed = &s.seeds[0];
        assert_eq!(seed.kind, Kind::Intake);
        assert_eq!(seed.queue_pos, 3);
        assert_eq!(
            (seed.up_limit_kib, seed.down_limit_kib, seed.peer_limit),
            (None, None, None)
        );
        assert!(seed.high_files.is_empty() && seed.trackers.is_none());
        assert_eq!((seed.seed_time_limit_mins, seed.seeding_secs), (None, 0));
        assert!(!seed.forced);
        assert_eq!(seed.shown_name(), "Release");
        assert!(seed.category.is_none() && seed.tags.is_empty());
        assert_eq!(s.settings.max_active_downloads, 4);
        assert!(!s.settings.intake_dht);
        assert_eq!(s.settings.max_active_seeds, None);
        assert_eq!(s.settings.peer_limit_global, None);
        assert!(s.settings.categories.is_empty() && s.settings.banned.is_empty());
        assert_eq!(s.settings.blocklist, None);
        assert_eq!(s.settings.intake_proxy, None);
        assert_eq!(s.settings.air_port, None);
        assert_eq!(s.settings.intake_port, None);
        assert_eq!(s.settings.intake_adapter, None);
        assert!(!seed.super_seeding);
        assert_eq!(s.settings.air_encryption, EncryptionMode::Prefer);
        assert_eq!(s.settings.intake_encryption, EncryptionMode::Prefer);
        assert_eq!(seed.stalled_secs, 0);
        assert_eq!(s.air_hours.aligned(1_000_000), [None; 24]);
    }

    /// The counters of «Здоровье Эфира» and of the health mark: kept, and not written while
    /// there is nothing in them.
    #[test]
    fn air_hours_and_the_time_a_download_stands_survive_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        let mut s = Store::load(path.clone()).unwrap();
        s.seeds.push(Seed::default());
        s.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("air_hours") && !text.contains("stalled_secs"), "{text}");

        s.seeds[0].stalled_secs = 7200;
        s.air_hours.add(50 * 3600, 4, 30);
        s.save().unwrap();
        let back = Store::load(path).unwrap();
        assert_eq!(back.seeds[0].stalled_secs, 7200);
        let hours = back.air_hours.aligned(51 * 3600);
        assert_eq!(hours[21], None);
        assert_eq!(hours[22], Some(AirHour { incoming: 4, up_secs: 30 }));
        assert_eq!(hours[23], Some(AirHour::default()));
    }

    #[test]
    fn legacy_store_is_air_with_manual_pause() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        std::fs::write(&path, r#"{"seeds":[{"info_hash":"abcd","name":"Release","total_bytes":10,"folder":"Rel","torrent_file":"x.torrent","added_unix":1,"uploaded_total":5,"paused":true}]}"#).unwrap();
        let s = Store::load(path.clone()).unwrap();
        assert_eq!(s.seeds[0].kind, Kind::Air);
        assert_eq!(s.seeds[0].pause_reason, Some(PauseReason::Manual));
        assert_eq!(s.settings, EngineSettings::default());
        assert!(s.upload_limit_unset, "an old file has no upload limit yet");
        assert_eq!(s.seeds[0].name, "Release");
        s.save().unwrap();
        let s2 = Store::load(path).unwrap();
        assert_eq!(s2.seeds.len(), 1);
        assert_eq!(s2.seeds[0].uploaded_total, 5);
        // Saved once, "no limit" is an explicit choice that config.toml no longer overrides.
        assert!(!s2.upload_limit_unset);
        assert_eq!(s2.settings.upload_limit_kib, None);
    }

    #[test]
    fn older_network_settings_keep_air_overrides_and_default_intake() {
        let settings: EngineSettings = serde_json::from_str(r#"{"dht":true,"utp":false}"#).unwrap();
        assert_eq!((settings.dht, settings.utp), (Some(true), Some(false)));
        assert!(settings.intake_dht && settings.intake_lsd && settings.intake_upnp);
        assert!(!settings.intake_utp);
    }

    /// A torrent paused by the session's pause is saved so that an older build (which knows
    /// no `session` reason) still reads the file: as a manual pause plus `session_paused`.
    /// Both that and the `session` form are read back as the session's pause.
    #[test]
    fn session_pause_is_saved_as_older_builds_read_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        let mut s = Store::load(path.clone()).unwrap();
        let mut seed = Seed {
            info_hash: "abcd".into(),
            name: "Release".into(),
            ..Default::default()
        };
        seed.set_pause_reason(Some(PauseReason::Session));
        let mut other = seed.clone();
        other.info_hash = "ef01".into();
        other.set_pause_reason(Some(PauseReason::Manual));
        s.seeds = vec![seed, other];
        s.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("\"session\""), "{text}");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["seeds"][0]["pause_reason"], "manual");
        assert_eq!(v["seeds"][0]["session_paused"], true);
        assert!(v["seeds"][1].get("session_paused").is_none());

        // What a build before the session's pause knew.
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "lowercase")]
        #[allow(dead_code)]
        enum OldReason {
            Manual,
            Queue,
            Ratio,
            DiskGuard,
        }
        #[derive(serde::Deserialize)]
        #[allow(dead_code)]
        struct OldSeed {
            pause_reason: Option<OldReason>,
        }
        #[derive(serde::Deserialize)]
        #[allow(dead_code)]
        struct OldStore {
            seeds: Vec<OldSeed>,
        }
        serde_json::from_str::<OldStore>(&text).expect("an older build reads the file");

        let back = Store::load(path.clone()).unwrap();
        assert_eq!(back.seeds[0].pause_reason, Some(PauseReason::Session));
        assert_eq!(back.seeds[1].pause_reason, Some(PauseReason::Manual));
        // The form this build wrote before: still read.
        let old = text.replacen("\"manual\"", "\"session\"", 1).replace(",\"session_paused\":true", "");
        std::fs::write(&path, old).unwrap();
        let back = Store::load(path).unwrap();
        assert_eq!(back.seeds[0].pause_reason, Some(PauseReason::Session));
        assert!(back.seeds[0].session_paused && back.seeds[0].paused);
    }

    /// Where each file of a download is: its folder, or the one of the files kept apart. A
    /// change that would leave them in three folders is refused and changes nothing.
    #[test]
    fn files_kept_apart_say_where_they_are() {
        let (home, inc, other) = (Path::new("/h"), Path::new("/i"), Path::new("/o"));
        let mut seed = Seed {
            folder: home.to_owned(),
            ..Default::default()
        };
        let text = serde_json::to_string(&seed).unwrap();
        assert!(!text.contains("split"), "nothing written while nothing is apart");
        seed.put_files(&[1, 2].into(), inc).unwrap();
        assert_eq!((seed.file_folder(0), seed.file_folder(2)), (home, inc));
        seed.put_files(&[3].into(), inc).unwrap();
        let text = serde_json::to_string(&seed).unwrap();
        let back: Seed = serde_json::from_str(&text).unwrap();
        assert_eq!(back.split, seed.split);
        let before = seed.split.clone();
        assert!(seed.put_files(&[1].into(), other).is_err());
        assert_eq!(seed.split, before);
        seed.put_files(&[1, 2, 3, 4].into(), other).unwrap();
        assert_eq!(seed.file_folder(4), other);
        seed.put_files(&[1, 2].into(), home).unwrap();
        assert_eq!((seed.file_folder(1), seed.file_folder(3)), (home, other));
        seed.put_files(&[3, 4].into(), home).unwrap();
        assert_eq!(seed.split, None);
    }
}
