//! What the window and the remote client tell each other: saved servers, the server's view, a
//! torrent's details, actions, and why a call did not work.

use std::{path::PathBuf, sync::Arc};

use serde::{Deserialize, Deserializer, de};

use super::cert::RemoteCert;

/// Why a call to the remote server did not work, in words the window turns into its language
/// (`Display` is the English one, for the log). Never carries the password or the API key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteFault {
    /// Not an http:// or https:// address.
    BadUrl,
    /// The address holds a user name or a password (`https://user:pass@host`).
    CredentialsInUrl,
    /// The server wants a password (or key), and none was typed or saved.
    NoSecret,
    /// The saved password or key could not be read back (another user, another computer).
    SavedSecret,
    /// The password or key could not be encrypted, so it was not saved.
    SecretNotSaved,
    /// `remotes.json` could not be written, or it is there and cannot be read.
    NotSaved(String),
    /// No connection: the name is not known, nothing listens, the network is down.
    Unreachable(String),
    Timeout,
    /// This computer does not trust the server's certificate, and the person has not agreed to
    /// it. Nothing was sent.
    Certificate(Box<RemoteCert>),
    /// The secure connection failed for another reason (plain HTTP on this port, no common
    /// cipher).
    Handshake(String),
    /// The server sends us elsewhere (an http:// address that moved to https://, a path).
    Redirected(String),
    WrongLogin,
    /// The API key is not the server's, or the server knows no keys (qBittorrent before 5.2).
    WrongKey,
    /// Too many wrong passwords: the server bans this address for a while.
    Banned,
    /// The server does not answer to this name (qBittorrent's "Server domains").
    HostRefused,
    /// A proxy in front of the server asks for a password of its own.
    ProxyLogin,
    /// Something answers, but not qBittorrent's WebAPI.
    NotQbittorrent,
    /// qBittorrent before 4.1, whose WebAPI is another one; its version when it said it.
    TooOld(String),
    /// This version of the server has no such call.
    Unsupported,
    /// The torrent is not on the server any more.
    Gone,
    NotConnected,
    /// The server refused the request: its status and its own words.
    Refused(u16, String),
    /// Something came that is not what the WebAPI says.
    BadAnswer,
    /// A .torrent file that is too big or unreadable: its name.
    TorrentFile(String),
    /// None of the links and files was taken.
    NothingAdded,
}

impl RemoteFault {
    /// The session cannot go on: the person has to look at the server's address, password or
    /// certificate.
    pub fn ends_session(&self) -> bool {
        matches!(
            self,
            Self::WrongLogin
                | Self::WrongKey
                | Self::Banned
                | Self::NotConnected
                | Self::Certificate(_)
                | Self::HostRefused
                | Self::ProxyLogin
        )
    }

    /// Nobody answered: worth trying again by itself.
    pub fn passing(&self) -> bool {
        matches!(
            self,
            Self::Unreachable(_) | Self::Timeout | Self::Handshake(_) | Self::BadAnswer
        ) || matches!(self, Self::Refused(s, _) if *s >= 500)
    }
}

impl std::fmt::Display for RemoteFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadUrl => f.write_str("The address must start with http:// or https://"),
            Self::CredentialsInUrl => f.write_str(
                "Put the user name and the password in their own boxes, not in the address",
            ),
            Self::NoSecret => f.write_str("The server asks for a password"),
            Self::SavedSecret => {
                f.write_str("The saved password could not be read on this computer")
            }
            Self::SecretNotSaved => f.write_str("The password could not be encrypted"),
            Self::NotSaved(why) => write!(f, "The list of servers could not be saved: {why}"),
            Self::Unreachable(why) => write!(f, "Could not connect to the server: {why}"),
            Self::Timeout => f.write_str("The server did not answer in time"),
            Self::Certificate(c) => {
                write!(f, "The server's certificate is not trusted ({:?})", c.trouble)
            }
            Self::Handshake(why) => write!(f, "The secure connection failed: {why}"),
            Self::Redirected(to) => write!(f, "The server sends you to {to}"),
            Self::WrongLogin => f.write_str("Wrong user name or password"),
            Self::WrongKey => f.write_str("The server does not take this API key"),
            Self::Banned => f.write_str("The server banned this address after failed sign-ins"),
            Self::HostRefused => f.write_str("The server does not answer to this name"),
            Self::ProxyLogin => f.write_str("A proxy in front of the server asks for a password"),
            Self::NotQbittorrent => f.write_str("No qBittorrent Web UI at this address"),
            Self::TooOld(v) => write!(f, "qBittorrent {v} is too old: 4.1 or later is needed"),
            Self::Unsupported => f.write_str("This version of qBittorrent has no such call"),
            Self::Gone => f.write_str("The torrent is not on the server any more"),
            Self::NotConnected => f.write_str("Not connected"),
            Self::Refused(status, words) if words.is_empty() => {
                write!(f, "The server refused it (HTTP {status})")
            }
            Self::Refused(status, words) => {
                write!(f, "The server refused it (HTTP {status}): {words}")
            }
            Self::BadAnswer => f.write_str("The server's answer makes no sense"),
            Self::TorrentFile(name) => write!(f, "{name} is not a .torrent file"),
            Self::NothingAdded => f.write_str("The server did not add any of them"),
        }
    }
}

impl std::error::Error for RemoteFault {}

pub type Result<T> = std::result::Result<T, RemoteFault>;

/// How the server knows the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteAuth {
    /// A user name and a password.
    #[default]
    Password,
    /// qBittorrent's API key (5.2 and later), sent as `Authorization: Bearer`.
    Key,
}

/// A saved server, as the window shows it. The password or key itself is never in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteServer {
    pub id: String,
    /// The person's name for it, or its host.
    pub name: String,
    pub url: String,
    pub username: String,
    pub auth: RemoteAuth,
    /// A password (or key) is saved for it, encrypted.
    pub has_secret: bool,
    /// The SHA-256 of the certificate the person agreed to.
    pub pinned: Option<String>,
}

/// What the form of a server holds. A new server has no `id`.
#[derive(Clone, Default)]
pub struct RemoteEdit {
    pub id: Option<String>,
    pub name: String,
    pub url: String,
    pub username: String,
    pub auth: RemoteAuth,
    /// The password or key as typed; None: the saved one.
    pub secret: Option<String>,
    /// Keep the password or key (encrypted); false forgets a saved one.
    pub remember: bool,
}

impl std::fmt::Debug for RemoteEdit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteEdit")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("url", &self.url)
            .field("username", &self.username)
            .field("auth", &self.auth)
            .field("secret", &self.secret.as_ref().map(|_| "…"))
            .field("remember", &self.remember)
            .finish()
    }
}

impl From<&RemoteServer> for RemoteEdit {
    fn from(s: &RemoteServer) -> Self {
        Self {
            id: Some(s.id.clone()),
            name: s.name.clone(),
            url: s.url.clone(),
            username: s.username.clone(),
            auth: s.auth,
            secret: None,
            remember: s.has_secret,
        }
    }
}

/// The server's totals (`server_state` of `sync/maindata`). Bytes and bytes per second.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteTransfer {
    pub down_speed: u64,
    pub up_speed: u64,
    /// This session of the server.
    pub downloaded: u64,
    pub uploaded: u64,
    /// 0: no limit.
    pub down_limit: u64,
    pub up_limit: u64,
    /// The alternative limits are on.
    pub alt_limits: bool,
    /// The server keeps a queue: only then a torrent can be moved in it.
    pub queueing: bool,
    pub all_time_down: Option<u64>,
    pub all_time_up: Option<u64>,
    /// In the server's default download folder.
    pub free_space: Option<u64>,
    /// "connected", "firewalled" or "disconnected".
    pub connection: String,
    pub dht_nodes: u64,
    pub peers: Option<u64>,
    /// How often the server's own page asks, in milliseconds.
    pub refresh_ms: Option<u64>,
}

/// What a torrent is doing, from qBittorrent's `state`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RemoteStatus {
    Downloading,
    /// Waiting for peers, nothing moves.
    Stalled,
    Seeding,
    /// Stopped (paused) before it was whole.
    Stopped,
    /// Whole and stopped: by hand, or at a share limit. qBittorrent does not say which.
    Completed,
    Queued,
    Checking,
    /// Getting the metadata of a magnet link.
    Metadata,
    Moving,
    /// The files are not where they were.
    Missing,
    Error,
    #[default]
    Other,
}

impl RemoteStatus {
    /// qBittorrent's states of 4.x and 5.x.
    pub fn of(state: &str, progress: f64) -> Self {
        match state {
            "downloading" | "forcedDL" => Self::Downloading,
            "stalledDL" => Self::Stalled,
            "uploading" | "forcedUP" | "stalledUP" => Self::Seeding,
            "pausedDL" | "stoppedDL" => Self::Stopped,
            "pausedUP" | "stoppedUP" => Self::Completed,
            "queuedDL" | "queuedUP" | "queuedForChecking" => Self::Queued,
            "checkingDL" | "checkingUP" | "checkingResumeData" | "allocating" => Self::Checking,
            "metaDL" | "forcedMetaDL" => Self::Metadata,
            "moving" => Self::Moving,
            "missingFiles" => Self::Missing,
            "error" => Self::Error,
            _ if progress >= 1. => Self::Seeding,
            _ => Self::Other,
        }
    }

    /// It stands, so «Start» starts it.
    pub fn stopped(self) -> bool {
        matches!(self, Self::Stopped | Self::Completed)
    }

    pub fn failed(self) -> bool {
        matches!(self, Self::Error | Self::Missing)
    }
}

/// One torrent of the server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteTorrent {
    pub hash: String,
    pub name: String,
    pub status: RemoteStatus,
    /// Started past the queue.
    pub forced: bool,
    /// 0..=1.
    pub progress: f64,
    /// The size of what is wanted.
    pub size: u64,
    pub left: u64,
    pub downloaded: u64,
    pub uploaded: u64,
    pub down_speed: u64,
    pub up_speed: u64,
    /// Bytes per second; 0: no limit of its own.
    pub down_limit: u64,
    pub up_limit: u64,
    /// Seconds; None: unknown or infinite.
    pub eta: Option<u64>,
    pub ratio: f64,
    /// Connected, and in the whole swarm.
    pub seeds: u64,
    pub seeds_all: u64,
    pub peers: u64,
    pub peers_all: u64,
    /// Unix seconds.
    pub added_on: i64,
    pub finished_on: Option<i64>,
    /// The place in the queue; 0: not in it.
    pub queue: u64,
    pub category: String,
    pub tags: Vec<String>,
    pub save_path: String,
    pub tracker: String,
    pub magnet: String,
    /// Why it stands in error, when the server says (WebAPI 2.17).
    pub error: String,
    /// Why it is stopped, in BoltTorrent's word (`stop_reason`, issue #39); empty from
    /// qBittorrent, which has none.
    pub stop_reason: String,
    /// The share limits in effect; None: none, or not told.
    pub max_ratio: Option<f64>,
    pub max_seeding_mins: Option<u64>,
    /// How long it has been seeded, seconds.
    pub seeding_secs: u64,
}

impl RemoteTorrent {
    /// The share limits it has reached: its ratio, its seeding time. (How long it sends nothing
    /// the server does not tell.)
    pub fn limits_hit(&self) -> (bool, bool) {
        (
            self.progress >= 1. && self.max_ratio.is_some_and(|m| self.ratio >= m),
            self.progress >= 1. && self.max_seeding_mins.is_some_and(|m| self.seeding_secs >= m * 60),
        )
    }
}

/// A category of the server and its folder there (empty: the default one).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteCategory {
    pub name: String,
    pub save_path: String,
}

/// What this version of the server can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteCan {
    /// Tags came with WebAPI 2.3 (qBittorrent 4.2).
    pub tags: bool,
}

/// The server and everything it has, as the window shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteView {
    pub server: RemoteServer,
    /// "v5.0.3".
    pub version: String,
    /// "2.11.2".
    pub api: String,
    pub can: RemoteCan,
    pub transfer: RemoteTransfer,
    pub torrents: Vec<Arc<RemoteTorrent>>,
    pub categories: Vec<RemoteCategory>,
    pub tags: Vec<String>,
}

/// A server that let us in.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteConnected {
    pub view: RemoteView,
    /// Why the server could not be saved as asked (it works until the window closes).
    pub unsaved: Option<RemoteFault>,
}

/// What «Add» sends: links (magnet, http) and .torrent files from this computer.
#[derive(Clone, Debug, Default)]
pub struct RemoteAdd {
    pub links: Vec<String>,
    pub files: Vec<PathBuf>,
    /// Added stopped.
    pub stopped: bool,
    /// The folder on the server; None: the server's default.
    pub save_path: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
    /// Pieces in order, to watch while it downloads.
    pub sequential: bool,
}

/// How «Add» went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RemoteAdded {
    /// Taken (or waiting for their metadata) by the server.
    pub added: u32,
    pub failed: u32,
}

/// Where in the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteQueue {
    Up,
    Down,
    Top,
    Bottom,
}

/// What to do with torrents of the server.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoteAct {
    Start,
    Stop,
    /// Start past the queue, or back into it.
    Force(bool),
    Recheck,
    Reannounce,
    /// Off the server; `files`: what they downloaded there too.
    Remove { files: bool },
    /// Bytes per second; 0: none.
    Limits { down: u64, up: u64 },
    /// Empty: none.
    Category(String),
    Tags { add: Vec<String>, remove: Vec<String> },
    Queue(RemoteQueue),
    /// Of one torrent: its files by their index.
    Files { files: Vec<u32>, priority: RemotePriority },
}

/// The whole server.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoteServerAct {
    /// Bytes per second; 0: none.
    Limits { down: u64, up: u64 },
    AltLimits(bool),
    NewCategory(RemoteCategory),
}

/// qBittorrent's priorities of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RemotePriority {
    Skip,
    #[default]
    Normal,
    High,
    Max,
}

impl RemotePriority {
    pub(super) fn of(n: i64) -> Self {
        match n {
            0 => Self::Skip,
            6 => Self::High,
            7 => Self::Max,
            // 1 (normal) and the ones older versions had
            _ => Self::Normal,
        }
    }

    pub(super) fn number(self) -> u32 {
        match self {
            Self::Skip => 0,
            Self::Normal => 1,
            Self::High => 6,
            Self::Max => 7,
        }
    }
}

/// Which details of a torrent to ask for: the open tab's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RemoteTab {
    #[default]
    General,
    Files,
    Trackers,
    Peers,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RemoteDetails {
    General(Box<RemoteProps>),
    Files(Vec<RemoteFile>),
    Trackers(Vec<RemoteTracker>),
    Peers(Vec<RemotePeer>),
}

/// `torrents/properties`, what the list does not already say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteProps {
    pub total_size: u64,
    pub pieces: u64,
    pub piece_size: u64,
    pub pieces_have: u64,
    pub connections: u64,
    /// None: no limit.
    pub connections_limit: Option<u64>,
    pub wasted: u64,
    /// Seconds.
    pub active: u64,
    pub seeding: u64,
    /// Until the next announce; None: none is due.
    pub reannounce: Option<u64>,
    /// Unix seconds.
    pub last_seen: Option<i64>,
    pub created_on: Option<i64>,
    pub created_by: String,
    pub comment: String,
    pub private: Option<bool>,
    pub save_path: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteFile {
    pub index: u32,
    /// With its folders.
    pub path: String,
    pub size: u64,
    pub progress: f64,
    pub priority: RemotePriority,
}

/// What a tracker last did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RemoteTrackerState {
    Off,
    #[default]
    NotContacted,
    Working,
    Updating,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteTracker {
    /// Its address, or "DHT", "PeX", "LSD".
    pub url: String,
    /// None: not a tracker (DHT, PeX, LSD).
    pub tier: Option<i64>,
    pub state: RemoteTrackerState,
    pub seeds: Option<u64>,
    pub leeches: Option<u64>,
    pub peers: Option<u64>,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemotePeer {
    /// "203.0.113.7:51413", or an I2P name.
    pub address: String,
    pub client: String,
    /// Two letters, or empty.
    pub country: String,
    pub progress: f64,
    pub down_speed: u64,
    pub up_speed: u64,
    pub downloaded: u64,
    pub uploaded: u64,
    pub flags: String,
}

// ---- reading the server's numbers -----------------------------------------------------------

/// Any number (or its text, or nothing) as a whole one: versions and forks differ in what they
/// write, and one odd field must not lose the whole list.
pub(super) fn whole<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<i64>, D::Error> {
    Ok(real(d)?.map(|f| f as i64))
}

/// Any number (or its text, or nothing) as it is.
pub(super) fn real<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<f64>, D::Error> {
    struct V;
    impl<'de> de::Visitor<'de> for V {
        type Value = Option<f64>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a number")
        }
        fn visit_i64<E>(self, v: i64) -> std::result::Result<Self::Value, E> {
            Ok(Some(v as f64))
        }
        fn visit_u64<E>(self, v: u64) -> std::result::Result<Self::Value, E> {
            Ok(Some(v as f64))
        }
        fn visit_f64<E>(self, v: f64) -> std::result::Result<Self::Value, E> {
            Ok(v.is_finite().then_some(v))
        }
        fn visit_bool<E>(self, v: bool) -> std::result::Result<Self::Value, E> {
            Ok(Some(f64::from(u8::from(v))))
        }
        fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
            Ok(v.trim().parse().ok().filter(|f: &f64| f.is_finite()))
        }
        fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_map<A: de::MapAccess<'de>>(
            self,
            mut m: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            while m.next_entry::<de::IgnoredAny, de::IgnoredAny>()?.is_some() {}
            Ok(None)
        }
        fn visit_seq<A: de::SeqAccess<'de>>(
            self,
            mut s: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            while s.next_element::<de::IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }
    d.deserialize_any(V)
}

/// A whole number that is a size, a speed or a count: what is below zero says "none".
pub(super) fn size(v: Option<i64>) -> u64 {
    v.unwrap_or(0).max(0) as u64
}

/// The same, with nothing told from zero.
pub(super) fn known(v: Option<i64>) -> Option<u64> {
    v.and_then(|v| u64::try_from(v).ok())
}

/// A moment, unix seconds: 0 and below, and the "never" of unsigned 32 bits, are none.
pub(super) fn moment(v: Option<i64>) -> Option<i64> {
    v.filter(|v| *v > 0 && *v != i64::from(u32::MAX))
}
