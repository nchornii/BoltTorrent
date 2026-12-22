//! What the engine is asked and what it answers, as plain data: the window needs these where the
//! engine itself cannot run (a browser).

use std::path::PathBuf;

use anyhow::{anyhow, ensure};

use crate::{
    preflight::Analysis,
    rq::{JournalEvent, JournalLevel, JournalTopic},
    status::EventKind,
    store::{Kind, Seed},
};

/// The engine-wide options the window sets in one go (`Engine::set_engine_options`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngineOptions {
    /// Most peers connected at once per session. None = no cap. Restarts the sessions.
    pub peer_limit_global: Option<u32>,
    /// Peer limit given to new torrents.
    pub peer_limit_default: Option<u32>,
    /// Finished downloads seeding at once.
    pub max_active_seeds: Option<u32>,
    /// Seeding time limit given to new downloads, minutes.
    pub default_seed_time_mins: Option<u32>,
    /// Where finished downloads are moved.
    pub move_completed_to: Option<PathBuf>,
    /// http(s) URL or local file of IP ranges to refuse.
    pub blocklist: Option<String>,
    /// socks5:// or socks5h:// proxy for Intake. Restarts Intake.
    pub intake_proxy: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Source {
    File(PathBuf),
    Magnet(String),
    /// An http(s) link to a .torrent file.
    Url(String),
}

/// What `Engine::create_torrent` makes.
#[derive(Debug, Clone, Default)]
pub struct CreateRequest {
    /// A file or a folder.
    pub path: PathBuf,
    /// The torrent's name. Default: the name of the file or folder.
    pub name: Option<String>,
    /// Announce URLs (http, https, udp), in order; each one is a tier of its own.
    pub trackers: Vec<String>,
    /// Sets `private=1`: no DHT, PEX or LSD for this torrent in any client.
    pub private: bool,
    /// A power of two from 16 KiB to 64 MiB. None = about 1500 pieces.
    pub piece_length: Option<u32>,
    pub comment: Option<String>,
    /// Where to write the .torrent file.
    pub output: PathBuf,
    /// Seed it right away from `path`, on this network.
    pub seed: Option<Kind>,
    /// v1 (default), v2 or hybrid (BEP 52).
    pub format: crate::rq::TorrentFormat,
    /// The tier of each tracker in `trackers`. Empty: each tracker its own tier.
    pub tracker_tiers: Vec<u32>,
    /// BEP 19 web seeds (http, https).
    pub web_seeds: Vec<String>,
    /// `source` in the info dict (private trackers).
    pub source: Option<String>,
    /// Leave out files and folders whose names start with a dot.
    pub ignore_dotfiles: bool,
    /// v1 only: pad files put files of at least this many bytes at piece boundaries.
    pub align_files_from: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Created {
    pub info_hash: String,
    pub name: String,
    pub total_bytes: u64,
    pub piece_length: u32,
    pub pieces: u32,
    /// The .torrent file written.
    pub file: PathBuf,
    /// BEP 52: the v2 info hash (64 hex digits) of a v2 or hybrid torrent.
    pub info_hash_v2: Option<String>,
    /// The file was made, but the list did not take it: why.
    pub seed_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PreviewFile {
    pub index: usize,
    pub path: Vec<String>,
    pub length: u64,
}

#[derive(Debug, Clone)]
pub struct Preview {
    pub info_hash: String,
    pub name: String,
    pub total_bytes: u64,
    pub private: bool,
    pub tracker_hosts: Vec<String>,
    pub files: Vec<PreviewFile>,
    /// Its files are in a folder of its name (a multi-file torrent), not one file alone.
    pub multi_file: bool,
    pub already: Option<Kind>,
    pub air: Option<Analysis>,
    /// The files a magnet link's `so=` chooses; None: all.
    pub select_only: Option<Vec<usize>>,
    /// BEP 52: the v2 info hash of a v2 or hybrid torrent.
    pub info_hash_v2: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AddRequest {
    pub source: Source,
    pub kind: Kind,
    pub folder: PathBuf,
    pub only_files: Option<Vec<usize>>,
    pub start_paused: bool,
    /// Use the engine's default_ratio_limit for the default offered to users.
    /// None explicitly means unlimited seeding.
    pub ratio_limit: Option<f32>,
    /// Layout, category, automatic mode, stop condition, queue place, skipping the check.
    pub opts: crate::adding::AddOptions,
}

/// One file of a download as "Mark as complete" sees it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CompleteFile {
    /// Its index in the torrent.
    pub index: usize,
    /// Its path in the torrent, its parts joined with `/`.
    pub path: String,
    /// Its length in the torrent.
    pub expected: u64,
    /// One of the files the download fetches.
    pub chosen: bool,
    /// Where it is on disk (the name with the ending of unfinished files first); None when it is
    /// not there.
    pub on_disk: Option<PathBuf>,
    /// Its length there.
    pub found: Option<u64>,
    /// Both its own name and the one of an unfinished file (`on_disk`) are there: which one holds
    /// its data is not known, so the download cannot be marked complete.
    pub both_names: bool,
    /// Why its length could not be read.
    pub unreadable: Option<String>,
}

impl CompleteFile {
    /// The ending of unfinished files it has on disk (`.!qB` or another chosen one), if any.
    pub fn ending(&self) -> Option<&str> {
        let own = self.path.rsplit('/').next()?;
        let there = self.on_disk.as_ref()?.file_name()?.to_str()?;
        there.strip_prefix(own).filter(|e| !e.is_empty())
    }

    /// Its length on disk is the one in the torrent (an empty file may be missing).
    pub fn fits(&self) -> bool {
        !self.both_names
            && self.unreadable.is_none()
            && match self.found {
                Some(length) => length == self.expected,
                None => self.expected == 0,
            }
    }
}

/// What marking a download complete would claim, and what stands in its way.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CompleteReport {
    pub hash: String,
    pub name: String,
    /// Every file of the torrent (padding files left out), in its order.
    pub files: Vec<CompleteFile>,
    /// The size of the chosen files.
    pub chosen_bytes: u64,
    /// Of them, the bytes of the files that have their full size on disk: what is claimed.
    pub claimed_bytes: u64,
    /// Why it cannot be marked complete; empty when it can.
    pub refused: Vec<String>,
}

impl CompleteReport {
    pub fn can_mark(&self) -> bool {
        self.refused.is_empty()
    }

    /// The chosen files whose size does not fit: their pieces are not claimed, they download.
    pub fn mismatched(&self) -> impl Iterator<Item = &CompleteFile> {
        self.files.iter().filter(|f| f.chosen && !f.fits())
    }

    pub(crate) fn refusal(seed: &Seed, why: String) -> Self {
        Self {
            hash: seed.info_hash.clone(),
            name: seed.shown_name().to_owned(),
            files: Vec::new(),
            chosen_bytes: 0,
            claimed_bytes: 0,
            refused: vec![why],
        }
    }
}

/// What "Delete from disk" would do with chosen files of a download, told before it is done.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileDeletion {
    /// The files, by index, sorted, each once. Files deleted before are left out.
    pub files: Vec<usize>,
    /// Their sizes in the torrent, together.
    pub bytes: u64,
    /// How many of them are on the disk now, whole or in part.
    pub on_disk: u32,
    /// The room they take on the drive now (a sparse file less than its size), less what is kept.
    pub freed_bytes: u64,
    /// Kept in small hidden files: parts of pieces that files that stay need.
    pub kept_bytes: u64,
    /// They go to the Recycle Bin (the Trash on a Mac), not for good.
    pub to_bin: bool,
}

/// What `delete_files` did.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeletedFiles {
    /// Files gone from the disk and not downloaded any more.
    pub deleted: u32,
    /// Files still on the disk, with the reason.
    pub kept: Vec<String>,
}

/// What an entry tells.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LogEvent {
    /// The session's: a tracker, the DHT, a peer, a piece.
    Session(JournalEvent),
    /// The engine's, as in `Event`: its kind and its text.
    Engine(EventKind, String),
}

/// One entry of the journal as the window and the Web UI read it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JournalLine {
    /// Grows with every entry; a reader asks for those after the last one it has.
    pub id: u64,
    pub at_ms: u64,
    pub level: JournalLevel,
    pub topic: JournalTopic,
    /// None: it concerns every torrent of its tab, or came before a torrent was known.
    pub info_hash: Option<String>,
    /// `ip:port`, an address alone (a ban), or an I2P address.
    pub peer: Option<String>,
    pub event: LogEvent,
}

impl JournalLine {
    /// The line in plain English.
    pub fn text(&self) -> String {
        match &self.event {
            LogEvent::Session(e) => e.text(),
            LogEvent::Engine(kind, text) => engine_text(*kind, text),
        }
    }
}

/// An event of the engine in English: two kinds keep numbers instead of words.
fn engine_text(kind: EventKind, text: &str) -> String {
    let words = match kind {
        EventKind::Copies => text
            .parse::<u64>()
            .ok()
            .map(|n| format!("{n} full copies uploaded")),
        EventKind::Upload => upload_text(text),
        _ => None,
    };
    words.unwrap_or_else(|| text.to_owned())
}

/// `bytes=1048576;secs=90;peers=3` of a spell of uploading.
fn upload_text(text: &str) -> Option<String> {
    let mut numbers = [None; 3];
    for part in text.split(';') {
        let (key, value) = part.split_once('=')?;
        let at = ["bytes", "secs", "peers"].iter().position(|k| *k == key)?;
        numbers[at] = Some(value.parse::<u64>().ok()?);
    }
    let [Some(bytes), Some(secs), Some(peers)] = numbers else {
        return None;
    };
    let time = match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs / 60),
        _ => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
    };
    let peers = match peers {
        1 => "1 peer".to_owned(),
        n => format!("{n} peers at most"),
    };
    Some(format!("Uploaded {} in {time}, {peers}", crate::rq::journal_bytes(bytes)))
}

/// What a command on many torrents did.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Batch {
    /// The torrents it changed, by info hash.
    pub done: Vec<String>,
    /// Of these, the finished ones that had reached a share limit and now seed without any.
    pub unlimited: Vec<String>,
    /// Finished ones left as they were: past their share limits, they would stop again at once
    /// (issue #39). The window asks about them (`Engine::resume`, `Engine::pause_all`).
    pub past_limit: Vec<String>,
    /// The torrents it could not be done to, each with the reason.
    pub failed: Vec<(String, String)>,
    /// Of `done`, the removed ones some of whose files could not be deleted, each with what
    /// stays and why ("Removed from the list, but ...").
    pub left: Vec<(String, String)>,
}

impl Batch {
    pub(crate) fn fail(&mut self, hash: &str, error: &anyhow::Error) {
        self.failed.push((hash.to_owned(), format!("{error:#}")));
    }

    /// The answer of a command on one torrent: its failure, if any.
    pub fn one(self) -> anyhow::Result<Self> {
        match self.failed.into_iter().next() {
            Some((_, why)) => Err(anyhow!(why)),
            None => Ok(Self {
                failed: Vec::new(),
                ..self
            }),
        }
    }
}

/// A torrent's name in the list, category and tags, as `set_torrents_meta` takes them.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct TorrentMeta {
    pub hash: String,
    /// None or empty: the torrent's own name.
    pub name: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
}

/// Checks that a SOCKS5 proxy URL has a valid scheme, host, and non-zero port.
pub fn validate_proxy(proxy: &str) -> anyhow::Result<()> {
    let url = url::Url::parse(proxy).ok();
    ensure!(
        url.as_ref().is_some_and(|u| {
            matches!(u.scheme(), "socks5" | "socks5h")
                && u.has_host()
                && u.port().is_some_and(|p| p > 0)
        }),
        "The proxy must look like socks5://host:port or socks5h://host:port"
    );
    Ok(())
}
