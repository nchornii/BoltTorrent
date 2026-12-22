//! The torrent engine of bolttorrent.
//!
//! * `engine` runs Air through the configured adapter and Intake through its own adapter or system routing.
//! * `preflight` checks a .torrent against a folder without hashing.
//! * `store` remembers what is being seeded.

// The window in a browser takes the types and the rules from here; what does the work stays
// on the server.
#![cfg_attr(target_family = "wasm", allow(dead_code, unused_imports, unused_variables))]

pub mod adapter;
pub mod adding;
pub mod behaviour;
pub mod config;
pub mod disk;
#[cfg(not(target_family = "wasm"))]
pub mod engine;
pub mod i2p;
pub mod miles;
pub mod netx;
pub mod peer_facts;
pub mod preflight;
pub mod request;
mod rq;
#[cfg(not(target_family = "wasm"))]
pub mod qb_import;
pub mod share;
pub mod speed_rules;
pub mod status;
pub mod store;
#[cfg(not(target_family = "wasm"))]
mod telemetry;
#[cfg(not(target_family = "wasm"))]
pub mod tracker_server;
pub mod trend;
pub mod web_seeds;

pub use adapter::{AdapterInfo, AdapterProbe, AdapterRow, SystemProbe};
pub use adding::{
    AddOptions, AddingSettings, Carried, ContentLayout, FolderNameProblem, RemoveMode,
    StopCondition, TmmChange, TorrentFileAfter, WatchFolder, folder_name_problem,
};
pub use config::{Config, DnsServer, EXAMPLE_DIR};
/// BEP 52: the format of a torrent being created (v1, v2, hybrid).
pub use rq::TorrentFormat;
#[cfg(not(target_family = "wasm"))]
pub use engine::{Engine, FileStream, RestartHold};
pub use request::{
    AddRequest, Batch, CreateRequest, Created, EngineOptions, Preview, PreviewFile, Source,
    TorrentMeta, validate_proxy,
};
pub use i2p::{I2pSettings, I2pState, I2pView};
pub use miles::copy_milestones;
pub use rq::{EnvProxy, HttpRoute};
pub use netx::{BanRule, HttpUser, NetExtras, NetExtrasStatus, NetExtrasView, http_route};
pub use preflight::{Analysis, analyze};
pub use share::{LimitChoice, SeedLimits, ShareAction, ShareSettings, ShareTry};
pub use speed_rules::{AltSpeed, PeerRules};
pub use status::{
    AirReach, CheckPhase, CheckRow, CheckingFile, ConnStat, DhtStats, Event, EventKind, FileCheck,
    FileRow, FolderLook, FoundFiles, History, IntakeLink, Link, PeerDetail, PeerRow,
    RemovedTracker, Sample, SeedState, SessionStats, Snapshot, Startup, StartupStep, TorrentInfo,
    TorrentRow, TrackerListRow, TrackerRow, WindowShare, host_of,
};
pub use store::{
    AirHour, Category, DailyArchive, DayHours, DayPeak, DayTotals, EncryptionMode, EngineSettings,
    FilePriority, Kind, PauseReason, SpeedMode, TrackerEntry, UpDown,
};
pub use trend::{ChartSpan, UploadDays};
