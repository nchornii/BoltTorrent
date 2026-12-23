//! Air uses the configured adapter. Intake can use its own adapter or system routing.
//!
//! The kill switch has two layers:
//!
//! 1. every socket of the Air session is bound to the adapter (its address, plus the Windows
//!    `IP_UNICAST_IF` option), so packets cannot take another route even for an instant;
//! 2. the supervisor checks the adapter every `check_interval_ms` and, as soon as it is gone or
//!    its address changed, stops the Air session. When the adapter is back, a new session is
//!    started and the torrents are restored from `seeds.json` (resume data makes this fast).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    future::Future,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    num::NonZeroU32,
    path::{Path, PathBuf},
    pin::Pin,
    str::FromStr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::Poll,
    time::{Duration, Instant, SystemTime},
};

use anyhow::{Context, anyhow, bail, ensure};
use bytes::Bytes;
use futures::future::BoxFuture;
pub use librqbit::FileStream;
use librqbit::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, CreateTorrentProgress, DhtSessionConfig,
    Id20, IpRanges, Magnet, ManagedTorrent, ManagedTorrentState, Session, SessionOptions,
    SessionPersistenceConfig, TorrentStatsState,
    api::TorrentIdOrHash,
    create_torrent,
    limits::{Limits, LimitsConfig},
    spawn_utils::BlockingSpawner,
    storage::StorageFactoryExt,
};
use parking_lot::Mutex;
use tokio::{sync::watch, task::JoinHandle};
use tokio_util::sync::CancellationToken;

use crate::{
    adapter::{self, AdapterInfo, AdapterProbe, IntakeBinding},
    adding::Root,
    config::{Config, EXAMPLE_DIR},
    file_found::FilesCheckEnd,
    preflight::{Analysis, Metainfo, analyze_metainfo},
    status::{
        Asked, Event, EventKind, FileRow, IntakeLink, Link, SeedState, Snapshot, StartupStep,
        TorrentRow, host_of, sanitize,
    },
    store::{
        Category, EncryptionMode, EngineSettings, FilePriority, Kind, PauseReason, Seed, SpeedMode,
        Store, TrackerEntry,
    },
    telemetry::{Telemetry, unix_now},
};

// The sessions.
/// The loop that keeps both sessions as they should be: the kill switch, stops and starts.
mod supervisor;
/// A session's options, its port and its start.
mod sessions;
/// DHT, ports, adapters and encryption, as the window sets them.
mod network;
/// Whose adapter it is: the question when another VPN has got its name.
mod air_vpn;
/// The session's pause, starting paused, Mark-of-the-Web and the Advanced options.
mod session_ctl;
/// Settings of the engine that are no one torrent's.
mod options;
/// The list of refused addresses: its copy, its download, its renewal.
mod blocklist;
/// Intake's network extras: automatic trackers, NAT-PMP, the embedded tracker.
mod extras;
/// I2P, Intake only.
mod i2p_api;

// The engine at work.
/// The look at the sessions once a second, and the list on its way to the disk.
mod tick;
/// Which torrents run and which wait.
mod queue;
/// Seeding places by what the swarm needs (issue #37).
mod rotation;
/// The one line of checks of both sessions (issue #17).
mod check_queue;
/// A check of every piece again, and who is checked first.
mod recheck;
/// A starting Intake session and the downloads not in it yet.
mod load;
/// Issue #50: what the user asked and the engine has not come to yet.
mod asked;
/// What the window and the Web API see, twice a second.
mod snapshot;
/// The charts, the events and the days, read out.
mod history;
/// Issue #37: the torrent and peer journal, the DHT's statistics and its search by hand.
mod journal_api;

// A torrent comes and goes.
/// Files, links and magnets on their way to a .torrent.
mod sources;
/// A new torrent into the list.
mod add;
/// Content layout, excluded names, stop conditions, automatic management and the rest of
/// qBittorrent's adding options, as the engine applies them.
mod placing;
/// A new .torrent from a file or a folder.
mod create;
/// A torrent on its way into its session: its look at the disk, then its place in the session.
mod attach;
/// Issue #46: files from http(s) links that are not torrents.
mod direct;
/// A torrent off the list.
mod remove;
/// A torrent just removed from the list, brought back.
mod undo;
mod unwanted;
/// Settings and torrents of a copy of another profile (issue #37).
mod carry;
/// Commands on many torrents at once.
mod batch;

// What a torrent has.
/// Its .torrent file, its magnet link, its files as streams.
mod info;
/// Its files, and which of them a download fetches.
mod file_list;
/// Its trackers.
mod trackers;
/// Its peers, banned addresses, web seeds.
mod peers;
/// Its limits and the global ones: ratio, time, speed, peers.
mod limits_api;
/// Its category and its tags.
mod categories;
/// qBittorrent's content and root paths and current tracker, for external programs.
mod program_values;

// Its files on the disk.
/// Whose a file is: Air's files are never a download's.
mod paths;
/// One look at each folder instead of several at each file.
mod look;
/// The useful peers of each torrent across restarts (issue #51).
mod peer_memory;
/// Files that lie on the disk under other names than the list reads (issues #43 and #44).
mod found_names;
/// The ending of unfinished files, chosen in the settings (issue #37).
mod endings;
/// The folder for unfinished files, preallocation, the order of pieces.
mod qb_disk;
/// What was complete is downloaded again only on the user's word.
mod again;
/// A download's files into another folder, and the moves of finished ones.
mod moves;
/// A slow download looks for more peers (issue #53).
mod more_peers;
/// "Use existing folder…" (issue #14).
mod relocate;
/// Files of a torrent deleted from the disk while it stays (issue #34).
mod drop_files;

// What a check found.
/// A check, file by file (issue #9).
mod checking;
/// Issue #42: a check of chosen files of a torrent, and of no others.
mod file_check;
/// A download that starts before all of its files are checked (issue #32).
mod rest;
/// Pieces taken on trust, hashed before upload, and "Mark as complete" (issues #21, #29).
mod trust;

#[cfg(test)]
mod names_tests;
#[cfg(test)]
mod rest_tests;

pub use supervisor::RestartHold;
pub use options::{EngineOptions, validate_proxy};
pub use journal_api::{JournalFilter, JournalLine, LogEvent};
pub use sources::{NOT_A_TORRENT, Preview, PreviewFile, Source};
pub use add::AddRequest;
pub use create::{CreateRequest, Created};
pub use undo::KEPT_FOR;
pub use carry::{
    OWN_SETTINGS, Restored, Returning, checked_categories, overlay, settings_in, settings_out,
};
pub use batch::{Batch, TorrentMeta};
pub use program_values::ProgramValues;
mod parts;
pub use paths::InUse;
pub use drop_files::{DeletedFiles, FileDeletion};
pub use trust::{CompleteFile, CompleteReport};
pub(crate) use journal_api::tell_event;

// What the files here share; they take it, and the names above, with `use super::*`.
use supervisor::{HeldRestarts, supervise};
use sessions::IntakeNet;
use options::upload_limit;
use sources::{FetchedUrl, MAGNET_LOOKUPS, MagnetLock, ResolvedMagnet};
use trackers::{configured_trackers, effective_trackers};
use peers::{PeerTrafficSample, PeerUploadSamples, snapshot_peers};
pub use limits_api::{LEAST_LIMIT_KIB, MOST_LIMIT_KIB};
use limits_api::{
    kib_to_bps, seed_limit_reached, selected_seed_bytes, torrent_limits, validate_ratio,
};
use paths::{normalize_path_case, path_key};
use qb_disk::piece_order;
use moves::waiting::PendingMove;
use trust::upload_failure_text;

#[derive(Clone)]
pub struct Engine {
    shared: Arc<Shared>,
    handle: tokio::runtime::Handle,
}

/// What a command of the engine answers once it is done. The command is under way already, and
/// goes on to its end also when nobody waits for this.
#[must_use = "the command runs, but nobody hears whether it worked"]
pub struct Answer<T>(BoxFuture<'static, anyhow::Result<T>>);

impl<T> Future for Answer<T> {
    type Output = anyhow::Result<T>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        self.0.as_mut().poll(cx)
    }
}

struct View {
    link: Link,
    intake_link: IntakeLink,
    air_up_since_unix: Option<u64>,
    intake_up_since_unix: Option<u64>,
    intake_binding: Option<IntakeBinding>,
    sessions: Sessions,
    /// Air's port where nothing of its session listens: over UDP while uTP is off.
    #[cfg(target_os = "linux")]
    air_held_port: Option<librqbit::dualstack::HeldPort>,
    /// See `AirReach::answers_past`.
    air_answers_past: bool,
    air_question: Option<crate::known_vpn::VpnQuestion>,
}

#[derive(Clone, Default)]
struct Sessions {
    air: Option<Arc<Session>>,
    intake: Option<Arc<Session>>,
}

impl Sessions {
    fn get(&self, kind: Kind) -> Option<&Arc<Session>> {
        match kind {
            Kind::Air => self.air.as_ref(),
            Kind::Intake => self.intake.as_ref(),
        }
    }
}

/// macOS starts an app with room for 256 open files, and the sessions keep the files of their
/// torrents open: a long list, or a torrent of a few hundred files, ran out of them ("Too many
/// open files"). Raised once, as far as the system lets this process go.
#[cfg(unix)]
fn raise_open_files() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| match librqbit::try_increase_nofile_limit() {
        Ok(limit) => tracing::info!("open files: up to {limit}"),
        Err(e) => tracing::warn!("could not raise the limit of open files: {e:#}"),
    });
}

/// Where several of these locks are held at once, they are taken in this order, or two threads
/// wait for each other for good: `options_lock`, `moves_in_flight`, `op_lock`,
/// `peer_upload_samples`, `last_list`, `view`, `store`, `share_watch`, `metadata`, `seed_errors`,
/// `telemetry`, `peer_detail_samples` or `rotation`, then `notice` and `blocklist`, or the
/// queues of finished downloads (`placing`, `motw`, `move_failures`, `pending_moves`,
/// `moving_soon`, `moving`, `move_shares`). `magnets` goes before `urls`; the others
/// (`intake_load` too) are held alone.
struct Shared {
    cfg: Config,
    data_dir: PathBuf,
    probe: Arc<dyn AdapterProbe>,
    store: Mutex<Store>,
    view: Mutex<View>,
    /// Serialises session lifecycle, queue decisions, and commands.
    op_lock: tokio::sync::Mutex<()>,
    /// What the user asked while it is held (issue #50).
    asked: asked::AskedFor,
    /// Restarts asked for while settings change together (`Engine::hold_restarts`).
    held_restarts: Mutex<HeldRestarts>,
    /// Torrents whose pieces a check (or the download itself) confirmed in this run, with the
    /// folder they were in then. A session restarted for a setting takes their saved bitfield
    /// as it is instead of reading samples of every file again (issue #6); a recheck, an error
    /// or another folder ends it.
    verified: Mutex<HashMap<String, PathBuf>>,
    /// Torrents waiting for their check that the user asked for (added, rechecked, started,
    /// "Check first"): they get the next free check before the background ones (issue #10).
    check_first: Mutex<HashSet<String>>,
    /// Paused torrents whose files are checked all the same when their turn comes, and that
    /// stay paused after: Air's paused ones at every start, a download rechecked while it stood
    /// paused or at its limits (issue #17, `check_queue.rs`).
    paused_checks: Mutex<HashSet<String>>,
    /// A check of a torrent's files has ended, in either session: its place is free
    /// (`Shared::pass_checks_on`).
    check_ended: Arc<tokio::sync::Notify>,
    /// Downloads attached with a saved bitfield: their check reads a sample, not every piece,
    /// so they go before the full checks and seed again within minutes (issue #6).
    has_fastresume: Mutex<HashSet<String>>,
    /// Downloads attached with files `prepare` found on no disk (issue #32): their check does
    /// not read them, so it is shorter, and with none of them there it reads nothing and takes
    /// no place in the line of checks.
    absent_files: Mutex<HashMap<String, check_queue::Absent>>,
    /// Downloads whose pieces taken on trust failed their hash before upload (issue #21): the
    /// next tick checks each of them again in full, once (`Shared::run_upload_rechecks`).
    rechecks_due: Mutex<HashSet<String>>,
    /// The downloads a starting Intake session has not taken yet (`load.rs`).
    intake_load: Mutex<load::IntakeLoad>,
    snap_tx: watch::Sender<Arc<Snapshot>>,
    shutdown: CancellationToken,
    notice: Mutex<Option<String>>,
    metadata: Mutex<HashMap<String, Arc<Metainfo>>>,
    /// One lookup per magnet link: whoever else asks for the same one waits and takes its answer.
    magnet_locks: Mutex<HashMap<(Kind, Id20), MagnetLock>>,
    air_magnet_slots: tokio::sync::Semaphore,
    intake_magnet_slots: tokio::sync::Semaphore,
    magnets: Mutex<VecDeque<(Kind, Id20, ResolvedMagnet)>>,
    /// Full metainfo downloaded from each URL, including its tracker fields: from a preview to
    /// its add, so a one-time link is asked once.
    urls: Mutex<VecDeque<FetchedUrl>>,
    telemetry: Mutex<Telemetry>,
    /// Issue #37: what happened to the torrents and their peers, in both sessions; it outlives
    /// their restarts (`journal_api`).
    journal: Arc<librqbit::Journal>,
    peer_memory: peer_memory::PeerMemory,
    /// Issue #53: which slow downloads looked for more peers, and when.
    more_peers: Mutex<more_peers::MorePeers>,
    /// Held while the chart's history is written: the last copy taken is the last one written.
    trend_file: Mutex<()>,
    adapter_was_down: Mutex<bool>,
    peer_upload_samples: Mutex<PeerUploadSamples>,
    /// Taken with the samples, by whoever makes a snapshot (`snapshot.rs`).
    last_list: Mutex<snapshot::LastList>,
    /// Somebody looks at the torrents (`Engine::set_watched`).
    watched: AtomicBool,
    peer_detail_samples: Mutex<HashMap<(Id20, String), PeerTrafficSample>>,
    creating: Mutex<Option<Arc<CreateTorrentProgress>>>,
    seed_errors: Mutex<HashMap<String, String>>,
    next_air_start_after: Mutex<Option<Instant>>,
    next_intake_start_after: Mutex<Option<Instant>>,
    upload_limiter: Arc<Limits>,
    supervisor: Mutex<Option<JoinHandle<()>>>,
    /// Downloads whose files are being moved, with their new folder. They stay out of the
    /// session until the move ends, and their new paths count as taken.
    moving: Mutex<HashMap<String, PathBuf>>,
    /// Torrents whose files are checked in a folder pointed at by hand (`relocate.rs`). They are
    /// in `moving` as well, with that folder, while the check reads it.
    verifying: Mutex<HashMap<String, Arc<relocate::Verifying>>>,
    /// Downloads whose interrupted move could not be recovered, with the reason. They are in
    /// `moving` too, and wait for the user (`moves.rs`).
    held_moves: Mutex<HashMap<String, String>>,
    /// Air's files while a session restores its downloads (`remember_air_files`).
    air_files: Mutex<Option<Arc<paths::Owned>>>,
    /// Removed downloads whose files are being deleted, with their folder: their names stay
    /// taken until that is over (`placing.rs`).
    deleting: Mutex<HashMap<String, (PathBuf, Arc<Metainfo>)>>,
    /// Downloads whose files are being deleted from the disk, or whose deletion was cut off and
    /// waits for its drive (issue #34, `drop_files.rs`).
    drops: Mutex<HashMap<String, drop_files::DropState>>,
    /// Interrupted moves with files to copy back, started by the next tick.
    recoveries: Mutex<Vec<moves::journal::Unfinished>>,
    /// How far each of them is, and the just finished ones waiting for their turn to move.
    move_shares: Mutex<HashMap<String, Arc<moves::MoveShare>>>,
    /// Moves release op_lock for slow copies. Shutdown still needs their commit or rollback.
    moves_in_flight: tokio::sync::RwLock<()>,
    /// Finished downloads waiting to be moved to `move_completed_to`, oldest first. One worker
    /// moves them one after another.
    pending_moves: Mutex<VecDeque<PendingMove>>,
    move_worker: AtomicBool,
    /// `Engine::hold_new_moves`.
    moves_held: AtomicBool,
    /// The downloads the worker took from `pending_moves` and has not finished with.
    moving_soon: Mutex<HashSet<String>>,
    /// The loaded blocklist and where it came from.
    blocklist: Mutex<Option<(String, Arc<IpRanges>)>>,
    /// Told when saved options name another list, or none (`blocklist.rs`).
    blocklist_changed: tokio::sync::Notify,
    /// One change of the engine options at a time, the blocklist download included; kept apart
    /// from `op_lock` so a slow blocklist never holds up the kill switch.
    options_lock: tokio::sync::Mutex<()>,
    /// Downloads already told that their udp:// trackers are skipped behind Intake's proxy.
    udp_skipped: Mutex<HashSet<String>>,
    retracker_skipped: Mutex<HashSet<String>>,
    /// Intake's network extras (`extras.rs`).
    extras: extras::Extras,
    /// Where the files of each download open in the Intake session are (`disk`).
    layouts: Mutex<HashMap<String, Arc<crate::disk::DiskLayout>>>,
    /// Slow torrents and share-limit removals between ticks (`share`).
    share_watch: Mutex<crate::share::Watch>,
    /// Work on completed downloads left for the next tick (`placing.rs`).
    placing: placing::Pending,
    /// Finished downloads whose move to their folder failed: (when it is tried again,
    /// failures so far). Kept for this run only.
    move_failures: Mutex<HashMap<String, (Instant, u32)>>,
    /// Finished downloads whose files get their Mark-of-the-Web (`session_ctl.rs`).
    motw: Mutex<Vec<String>>,
    /// Issue #37: blocks read for peers, one budget for Air and Intake (`Behaviour`).
    read_cache: Arc<librqbit::ReadCache>,
    /// Issue #37: which finished downloads the swarm needs most, between ticks (`rotation.rs`).
    rotation: Mutex<rotation::SeedRotation>,
    /// Torrents just removed from the list that can still come back (`undo.rs`).
    kept: Mutex<Vec<undo::Kept>>,
    /// Issue #42: the checks of chosen files, waiting and under way, and what they found.
    file_checks: file_check::FileChecks,
    /// Issue #46: files from http(s) links. Its locks are held alone, `live` before `list`.
    directs: direct::Directs,
    /// Issue #55: the folder for parts of files left out (`parts.rs`).
    parts: parts::PartsState,
}

impl Engine {
    /// Starts Intake on `handle` and starts Air when the adapter is up.
    pub fn start(
        cfg: Config,
        probe: Arc<dyn AdapterProbe>,
        handle: tokio::runtime::Handle,
    ) -> anyhow::Result<Self> {
        Self::start_inner(cfg, probe, handle, true)
    }

    /// Builds the engine state without starting networking, for the classic window's demo.
    pub fn start_offline(
        cfg: Config,
        probe: Arc<dyn AdapterProbe>,
        handle: tokio::runtime::Handle,
    ) -> anyhow::Result<Self> {
        Self::start_inner(cfg, probe, handle, false)
    }

    fn start_inner(
        cfg: Config,
        probe: Arc<dyn AdapterProbe>,
        handle: tokio::runtime::Handle,
        start_network: bool,
    ) -> anyhow::Result<Self> {
        cfg.validate()?;
        #[cfg(unix)]
        raise_open_files();
        let data_dir = cfg.data_dir();
        crate::config::create_own(&data_dir.join("torrents"))
            .with_context(|| format!("cannot create {}", data_dir.display()))?;
        let mut store = Store::load(data_dir.join("seeds.json"))?;
        store.start_writer()?;
        // The adapter chosen in the window wins over config.toml's, which the probe looks at.
        if let Some(name) = &store.settings.air_adapter {
            probe.look_at(name);
        }
        if store.upload_limit_unset {
            // The Full-mode limit used to live in config.toml only.
            store.settings.upload_limit_kib = cfg.upload_limit_kib;
        }
        // "Start paused": what would run waits for the session to be resumed.
        let settings = store.settings.clone();
        Shared::start_paused(&mut store.seeds, &settings);
        if settings.behaviour.start_paused {
            session_ctl::set_paused_sessions(&mut store.paused_sessions, None, true);
        } else {
            // Older versions could leave an individual torrent running in a paused
            // session. Restore the hold before the first snapshot or network activity.
            for &kind in &store.paused_sessions {
                session_ctl::mark_session(&mut store.seeds, Some(kind), true);
            }
        }
        let metadata: HashMap<_, _> = store
            .seeds
            .iter()
            .filter_map(|seed| {
                let (_, meta) = read_seed_metainfo(seed).ok()?;
                Some((seed.info_hash.clone(), Arc::new(meta)))
            })
            .collect();
        let mut telemetry = Telemetry::load(&data_dir)?;
        let at_unix = unix_now();
        for seed in &mut store.seeds {
            let selected_bytes = selected_seed_bytes(seed, &metadata);
            if seed.copy_marks_since.is_none() {
                telemetry.update_copy_marks(seed, selected_bytes, at_unix);
            } else {
                crate::miles::mark_long_passed(seed, selected_bytes);
            }
        }
        telemetry.settle(&store.daily, &store.seeds, at_unix);
        let journal = journal_api::start(&mut telemetry, &store.seeds);
        let link = Link::Starting {
            reason: "Starting…".to_owned(),
        };
        let (snap_tx, _rx) = watch::channel(Arc::new(Snapshot {
            link: link.clone(),
            ..Snapshot::empty("")
        }));
        let upload_limiter = Arc::new(Limits::new(LimitsConfig {
            upload_bps: upload_limit(&cfg, &store.settings),
            download_bps: None,
        }));
        let directs = direct::Directs::load(&data_dir);
        let peer_memory = peer_memory::PeerMemory::load(&data_dir, &store);
        let read_cache = Arc::new(librqbit::ReadCache::new(store.settings.behaviour.read_cache()));
        let shared = Arc::new(Shared {
            cfg,
            data_dir,
            probe,
            store: Mutex::new(store),
            view: Mutex::new(View {
                link,
                intake_link: IntakeLink::Starting {
                    reason: "Starting the download session".to_owned(),
                },
                air_up_since_unix: None,
                intake_up_since_unix: None,
                intake_binding: None,
                sessions: Sessions::default(),
                #[cfg(target_os = "linux")]
                air_held_port: None,
                air_answers_past: false,
                air_question: None,
            }),
            op_lock: tokio::sync::Mutex::new(()),
            asked: asked::AskedFor::default(),
            held_restarts: Mutex::new(HeldRestarts::default()),
            verified: Mutex::new(HashMap::new()),
            check_first: Mutex::new(HashSet::new()),
            paused_checks: Mutex::new(HashSet::new()),
            check_ended: Arc::default(),
            has_fastresume: Mutex::new(HashSet::new()),
            absent_files: Mutex::new(HashMap::new()),
            rechecks_due: Mutex::new(HashSet::new()),
            intake_load: Mutex::new(Default::default()),
            snap_tx,
            shutdown: CancellationToken::new(),
            notice: Mutex::new(None),
            metadata: Mutex::new(metadata),
            magnet_locks: Mutex::new(HashMap::new()),
            air_magnet_slots: tokio::sync::Semaphore::new(MAGNET_LOOKUPS),
            intake_magnet_slots: tokio::sync::Semaphore::new(MAGNET_LOOKUPS),
            magnets: Mutex::new(VecDeque::new()),
            urls: Mutex::new(VecDeque::new()),
            telemetry: Mutex::new(telemetry),
            journal,
            peer_memory,
            more_peers: Mutex::default(),
            trend_file: Mutex::new(()),
            adapter_was_down: Mutex::new(false),
            peer_upload_samples: Mutex::new(HashMap::new()),
            last_list: Mutex::default(),
            watched: AtomicBool::new(true),
            peer_detail_samples: Mutex::new(HashMap::new()),
            creating: Mutex::new(None),
            seed_errors: Mutex::new(HashMap::new()),
            next_air_start_after: Mutex::new(None),
            next_intake_start_after: Mutex::new(None),
            upload_limiter,
            supervisor: Mutex::new(None),
            moving: Mutex::new(HashMap::new()),
            verifying: Mutex::new(HashMap::new()),
            held_moves: Mutex::new(HashMap::new()),
            air_files: Mutex::new(None),
            deleting: Mutex::new(HashMap::new()),
            drops: Mutex::new(HashMap::new()),
            recoveries: Mutex::new(Vec::new()),
            move_shares: Mutex::new(HashMap::new()),
            moves_in_flight: tokio::sync::RwLock::new(()),
            pending_moves: Mutex::new(VecDeque::new()),
            move_worker: AtomicBool::new(false),
            moves_held: AtomicBool::new(false),
            moving_soon: Mutex::new(HashSet::new()),
            blocklist: Mutex::new(None),
            blocklist_changed: tokio::sync::Notify::new(),
            options_lock: tokio::sync::Mutex::new(()),
            udp_skipped: Mutex::new(HashSet::new()),
            retracker_skipped: Mutex::new(HashSet::new()),
            extras: Default::default(),
            layouts: Mutex::new(HashMap::new()),
            share_watch: Mutex::new(Default::default()),
            placing: Default::default(),
            move_failures: Mutex::new(HashMap::new()),
            motw: Mutex::new(Vec::new()),
            read_cache,
            rotation: Mutex::new(Default::default()),
            kept: Mutex::new(Vec::new()),
            file_checks: Default::default(),
            directs,
            parts: Default::default(),
        });
        undo::sweep(&shared.data_dir, |hash| shared.seed(hash).is_ok());
        shared.recover_drops();
        shared.recover_parts();
        for recovery in moves::journal::recover_all(&shared) {
            if start_network {
                shared.recoveries.lock().push(recovery);
                continue;
            }
            let hash = recovery.hash().to_owned();
            match recovery.finish() {
                Ok(()) => {
                    shared.moving.lock().remove(&hash);
                    shared.note_leftover(&hash);
                }
                Err(e) => shared.hold_move(&hash, e),
            }
        }
        shared.note_left_records();
        // The list is known right away, so the window never flashes an empty list at startup.
        shared.publish();
        if start_network {
            let task = handle.spawn(supervise(shared.clone()));
            *shared.supervisor.lock() = Some(task);
            Self::start_extras(&shared, &handle);
        }
        Ok(Self { shared, handle })
    }

    pub fn config(&self) -> &Config {
        &self.shared.cfg
    }

    pub fn data_dir(&self) -> &Path {
        &self.shared.data_dir
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.shared.snap_tx.borrow().clone()
    }

    /// The snapshot without the direct downloads (issue #46), for what knows torrents only: the
    /// Web API and the programs that speak to it, the achievements.
    pub fn torrents_snapshot(&self) -> Arc<Snapshot> {
        let snap = self.snapshot();
        match snap.torrents_only() {
            std::borrow::Cow::Borrowed(_) => snap,
            std::borrow::Cow::Owned(torrents) => Arc::new(torrents),
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<Arc<Snapshot>> {
        self.shared.snap_tx.subscribe()
    }

    /// Starts a command on the engine's runtime.
    fn run<T, F>(&self, command: impl FnOnce(Arc<Shared>) -> F) -> Answer<T>
    where
        T: Send + 'static,
        F: Future<Output = anyhow::Result<T>> + Send + 'static,
    {
        self.on_rt(command(self.shared.clone()))
    }

    fn on_rt<T, F>(&self, fut: F) -> Answer<T>
    where
        T: Send + 'static,
        F: Future<Output = anyhow::Result<T>> + Send + 'static,
    {
        let join = crate::task::run_on(&self.handle, Box::pin(fut));
        Answer(Box::pin(async move { join.await.map_err(|e| anyhow!("Internal error: {e}"))? }))
    }
}

impl Shared {
    fn set_notice(&self, text: Option<String>) {
        *self.notice.lock() = text;
    }

    fn session(&self, kind: Kind) -> Option<Arc<Session>> {
        self.view.lock().sessions.get(kind).cloned()
    }

    fn require_session(&self, kind: Kind) -> anyhow::Result<Arc<Session>> {
        self.session(kind).context(network_unavailable(kind))
    }

    fn seed(&self, hash: &str) -> anyhow::Result<Seed> {
        ensure!(!self.directs.has(hash), "It came from a link and is no torrent, so this is not for it");
        self.store
            .lock()
            .find(hash)
            .cloned()
            .context("Torrent not found in the list")
    }

    fn metainfo(&self, hash: &str) -> anyhow::Result<Arc<Metainfo>> {
        self.metadata
            .lock()
            .get(hash)
            .cloned()
            .context("Torrent metadata unavailable")
    }

    fn event(&self, kind: EventKind, seed: Option<&Seed>, text: &str) {
        self.telemetry.lock().record_event(kind, seed, text);
    }

    fn link_event(&self, kind: EventKind, scope: Kind, text: &str) {
        self.telemetry.lock().record_link_event(kind, scope, text);
    }

    fn record_fault(&self, seed: &Seed, error: anyhow::Error) {
        let text = sanitize(&format!("{error:#}"));
        let mut errors = self.seed_errors.lock();
        if errors
            .insert(seed.info_hash.clone(), text.clone())
            .is_none()
        {
            self.event(EventKind::TorrentError, Some(seed), &text);
        }
    }

    /// `op_lock` for a change that an engine about to stop takes no more.
    async fn lock_open(&self) -> anyhow::Result<tokio::sync::MutexGuard<'_, ()>> {
        let guard = self.op_lock.lock().await;
        ensure!(!self.shutdown.is_cancelled(), "Engine stopped");
        Ok(guard)
    }

    /// Changes the settings and saves them. What `edit` refuses, or what cannot be saved, leaves
    /// them as they were. Returns them before and after.
    fn edit_settings(
        &self,
        edit: impl FnOnce(&mut EngineSettings) -> anyhow::Result<()>,
    ) -> anyhow::Result<(EngineSettings, EngineSettings)> {
        let mut store = self.store.lock();
        let before = store.settings.clone();
        if let Err(e) = edit(&mut store.settings).and_then(|()| store.save()) {
            store.settings = before;
            return Err(e);
        }
        Ok((before, store.settings.clone()))
    }

    /// Changes one torrent's record and saves the list, on the terms of `edit_settings`. Returns
    /// the record as it is now.
    fn edit_seed(
        &self,
        hash: &str,
        update: impl FnOnce(&mut Seed) -> anyhow::Result<()>,
    ) -> anyhow::Result<Seed> {
        let mut store = self.store.lock();
        let seed = store
            .find_mut(hash)
            .context("Torrent not found in the list")?;
        let previous = seed.clone();
        if let Err(e) = update(seed) {
            *seed = previous;
            return Err(e);
        }
        let seed = seed.clone();
        if let Err(e) = store.save() {
            *store.find_mut(hash).expect("edited seed still exists") = previous;
            return Err(e);
        }
        Ok(seed)
    }

    /// The end of a command: what the session did meanwhile, what runs and what waits now, the
    /// list saved and shown. Call with `op_lock` held.
    async fn finish_action(&self, kind: Kind) -> anyhow::Result<()> {
        let session = self.collected(kind);
        self.reconcile(kind, session.as_ref()).await;
        let result = self.save().await;
        self.publish();
        result
    }
}

fn network_unavailable(kind: Kind) -> &'static str {
    match kind {
        Kind::Air => "Adapter unavailable",
        Kind::Intake => "The download session is unavailable",
    }
}

fn torrent_handle(session: Option<&Arc<Session>>, hash: &str) -> Option<Arc<ManagedTorrent>> {
    session?.get(TorrentIdOrHash::Hash(hash.parse().ok()?))
}

fn read_seed_metainfo(seed: &Seed) -> anyhow::Result<(Bytes, Metainfo)> {
    let bytes = std::fs::read(&seed.torrent_file)
        .with_context(|| format!("File not found: {}", seed.torrent_file.display()))?;
    with_names(seed, bytes.into())
}

/// The .torrent of `seed` with the names its record gives the files.
fn with_names(seed: &Seed, bytes: Bytes) -> anyhow::Result<(Bytes, Metainfo)> {
    let mut meta = Metainfo::parse_with(&bytes, seed.name_rules())?;
    ensure!(
        meta.info_hash == seed.info_hash,
        "Saved .torrent file does not match the record"
    );
    crate::disk::apply_renames(&mut meta, &seed.renames);
    crate::disk::apply_deleted(&mut meta, &seed.deleted_files);
    meta.endings = seed.endings();
    Ok((bytes, meta))
}

/// For tests: an engine without a network, its data in `<root>/state`.
#[cfg(test)]
fn offline(root: &Path) -> Engine {
    offline_in(&root.join("state"))
}

#[cfg(test)]
fn offline_in(data_dir: &Path) -> Engine {
    let config = Config {
        data_dir: Some(data_dir.to_owned()),
        ..Config::default()
    };
    let probe = Arc::new(crate::SystemProbe::new(config.interface.clone()));
    Engine::start_offline(config, probe, tokio::runtime::Handle::current()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn legacy_snapshot_backfills_copy_marks_without_events() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds.json");
        std::fs::write(
            &path,
            r#"{"seeds":[{"info_hash":"legacy","name":"Legacy","total_bytes":100,"folder":"data",
                "torrent_file":"missing.torrent","added_unix":1,"uploaded_total":550,"paused":false,
                "first_copy_unix":42}]}"#,
        )
        .unwrap();
        let store = Store::load(path.clone()).unwrap();
        assert!(store.seeds[0].copy_marks.is_empty());
        assert_eq!(store.seeds[0].copy_marks_since, None);
        let engine = offline_in(dir.path());
        let snapshot = engine.snapshot();
        let row = &snapshot.torrents[0];
        let expected = [
            crate::store::CopyMark {
                copies: 1,
                at_unix: Some(42),
            },
            crate::store::CopyMark {
                copies: 2,
                at_unix: None,
            },
            crate::store::CopyMark {
                copies: 5,
                at_unix: None,
            },
        ];
        assert_eq!(row.copy_marks, expected);
        assert_eq!(row.up_hours, [0; 24]);
        assert!(engine.events().is_empty());

        engine.shared.save().await.unwrap();
        let store = Store::load(path).unwrap();
        assert_eq!(store.seeds[0].copy_marks, expected);
        assert!(store.seeds[0].copy_marks_since.is_some());
    }

    /// Versions up to 2.3 marked no milestone past a thousand: the first start of a newer one
    /// marks what was passed long ago, and tells nobody of it as news.
    #[tokio::test]
    async fn milestones_passed_before_they_were_marked_are_no_news() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("seeds.json"),
            r#"{"seeds":[{"info_hash":"old","name":"Old","total_bytes":100,"folder":"data",
                "torrent_file":"missing.torrent","added_unix":1,"uploaded_total":530000,
                "paused":false,"first_copy_unix":42,"copy_marks_since":1,
                "copy_marks":[{"copies":500,"at_unix":50},{"copies":1000,"at_unix":60}]}]}"#,
        )
        .unwrap();
        let engine = offline_in(dir.path());
        let marks: Vec<_> = engine.snapshot().torrents[0]
            .copy_marks
            .iter()
            .map(|m| (m.copies, m.at_unix))
            .collect();
        assert_eq!(
            marks,
            [(500, Some(50)), (1000, Some(60)), (2000, None), (5000, None)]
        );
        assert!(engine.events().is_empty());
    }
}
