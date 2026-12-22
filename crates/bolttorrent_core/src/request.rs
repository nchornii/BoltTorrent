//! What the engine is asked and what it answers, as plain data: the window needs these where the
//! engine itself cannot run (a browser).

use std::path::PathBuf;

use anyhow::{anyhow, ensure};

use crate::{preflight::Analysis, store::Kind};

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

/// What a command on many torrents did.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Batch {
    /// The torrents it changed, by info hash.
    pub done: Vec<String>,
    /// Of these, the finished ones that had reached a share limit and now seed without any.
    pub unlimited: Vec<String>,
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
