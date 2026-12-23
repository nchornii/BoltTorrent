//! The torrent engine of bolttorrent.
//!
//! * `engine` runs Air through the configured adapter and Intake through its own adapter or system routing.
//! * `preflight` checks a .torrent against a folder without hashing.
//! * `store` remembers what is being seeded.

pub mod adapter;
pub mod adding;
pub mod behaviour;
pub mod category;
pub mod config;
pub mod direct;
pub mod disk;
pub mod engine;
mod file_found;
pub mod i2p;
pub mod known_vpn;
pub mod miles;
mod more_peers;
#[cfg(target_os = "linux")]
mod mounts;
pub mod names;
pub mod netx;
pub mod peer_facts;
pub mod preflight;
pub mod qb_import;
mod qb_names;
pub mod rotation;
pub mod share;
pub mod slow;
pub mod speed_rules;
pub mod status;
pub mod store;
pub mod task;
mod telemetry;
pub mod tracker_server;
pub mod trend;
mod unwanted;
pub mod web_seeds;

pub use adapter::{AdapterInfo, AdapterProbe, AdapterRow, SystemProbe};
pub use adding::{
    AddOptions, AddingSettings, Carried, ContentLayout, FolderNameProblem, RemoveMode,
    StopCondition, TmmChange, TorrentFileAfter, WatchFolder, folder_name_problem,
};
pub use config::{Config, DnsServer, EXAMPLE_DIR};
/// BEP 52: the format of a torrent being created (v1, v2, hybrid).
pub use librqbit::TorrentFormat;
pub use engine::{
    KEPT_FOR,
    AddRequest, Batch, CompleteFile, CompleteReport, CreateRequest, Created, DeletedFiles, Engine,
    EngineOptions, FileDeletion, FileStream, InUse, JournalFilter, JournalLine, LEAST_LIMIT_KIB,
    LogEvent, MOST_LIMIT_KIB, Preview, PreviewFile, RestartHold, Source, TorrentMeta, validate_proxy,
};
/// Issue #37: what the journal tells, and what a DHT search by hand did.
pub use librqbit::{
    DhtSearch, JournalEvent, JournalLevel, JournalTopic, JournalWire, PeerEnd,
    dht::SearchNow as DhtSearchResult,
};
pub use direct::{DirectLook, DirectRetry, DirectRow};
pub use i2p::{I2pSettings, I2pState, I2pView};
pub use known_vpn::{KnownVpn, VpnQuestion};
pub use miles::copy_milestones;
pub use librqbit::{EnvProxy, HttpRoute, ReadCacheStats, ReadMode, read_cache::TTL as READ_CACHE_TTL};
pub use netx::{BanRule, HttpUser, NetExtras, NetExtrasStatus, NetExtrasView, http_route};
pub use preflight::{Analysis, analyze};
pub use category::{AutoAssign, CategoryRules, DownloadPath};
pub use share::{
    CategoryShare, Given, Hits, LimitChoice, Origin, Origins, Resolved, SeedLimits, ShareAction,
    ShareSettings, ShareTry, TorrentTry,
};
pub use speed_rules::{AltSpeed, PeerRules};
pub use file_found::{
    CutFiles, FileFound, FileVerdict, FilesCheckEnd, FilesCheckRow, FilesChecked,
};
pub use status::{
    AirReach, Asked, CheckPhase, CheckRow, CheckingFile, ConnStat, DhtPart, DhtStats, Event, EventKind,
    FileCheck,
    FileRow, FolderLook, FoundFiles, History, IntakeLink, IntakeReach, Link, PartsGone, PeerDetail,
    PeerRow,
    RemovedTracker, RestRow, Sample, SeedState, SessionStats, Snapshot, Startup, StartupStep, TorrentInfo,
    TorrentRecord, TorrentRow, TrackerListRow, TrackerReplace, TrackerReplaceFailure, TrackerRow, TrackerState,
    TrackerSummary, WindowShare, host_of, tracker_summary,
};
pub use store::{
    AirHour, Category, DailyArchive, DayHours, DayPeak, DayTotals, EncryptionMode, EngineSettings,
    FilePriority, Kind, PauseReason, SpeedMode, TrackerEntry, UpDown,
};
pub use trend::{
    BestGiven, ChartSpan, GivenDays, LastUploads, MonthGiven, Received, UploadDays,
};
