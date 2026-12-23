//!
//! This crate provides everything necessary to download [torrents](https://en.wikipedia.org/wiki/BitTorrent).
//!
//! # Quick usage example
//!
//! ```ignore
//! use librqbit::*;
//!
//! tokio_test::block_on(async {
//!     let session = Session::new("/tmp/where-to-download".into()).await.unwrap();
//!     let managed_torrent_handle = session.add_torrent(
//!        AddTorrent::from_url("magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862"),
//!        None // options
//!     ).await.unwrap().into_handle().unwrap();
//!     managed_torrent_handle.wait_until_completed().await.unwrap();
//! })
//! ```
//!
//! # Overview
//! The main type to start off with is [`Session`].
//!
//! It also proved useful to use the [`Api`] when building the rqbit desktop app, as it provides
//! a facade that works with simple serializable types.
//!

#![warn(clippy::cast_possible_truncation)]

macro_rules! aframe {
    ($e:expr) => {{
        #[cfg(feature = "async-bt")]
        {
            async_backtrace::frame!($e)
        }
        #[cfg(not(feature = "async-bt"))]
        {
            $e
        }
    }};
}

#[macro_use]
mod stat_gen;

pub mod api;
mod api_error;
mod bitv;
mod bitv_factory;
mod choker;
mod bound_net;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod tls_roots;
mod chunk_tracker;
mod create_torrent_file;
mod dht_utils;
mod error;
pub mod file_info;
mod file_ops;
/// BoltTorrent (issue #46): a file over HTTP(S), read as it comes.
mod http_get;
/// BoltTorrent: the way of each HTTP client, never reqwest's own look at the environment.
mod http_proxy;
mod ip_ranges;
pub mod journal;
pub mod limits;
mod listen;
mod merge_streams;
mod mse;
mod peer_connection;
mod peer_info_reader;
mod peer_sources;
pub mod peer_book;
pub mod peer_rules;
mod piece_tracker;
mod quiet_reads;
mod read_buf;
/// BoltTorrent (issue #37): blocks read for peers, kept in a bounded amount of RAM.
pub mod read_cache;
/// BoltTorrent (issue #14): a full check that only reads the files.
pub mod read_only_check;
mod scrape;
mod session;
mod session_persistence;
pub mod session_stats;
mod size_text;
pub mod spawn_utils;

pub mod storage;
mod stream_connect;
mod torrent_state;
mod type_aliases;
mod v2_layers;
mod vectored_traits;
/// BoltTorrent: I2P peers and trackers through a SAM bridge.
pub mod i2p;

pub use error::{Error, Result};

pub use api::Api;
pub use api_error::{ApiError, WithStatus, WithStatusError};
pub use create_torrent_file::{
    CreateTorrentCancelled, CreateTorrentOptions, CreateTorrentProgress, CreateTorrentResult,
    TorrentFormat, create_torrent,
};
pub use dht;
pub use http_get::{HttpAnswer, get_local};
pub use http_proxy::{EnvProxy, HttpRoute};
pub use ip_ranges::IpRanges;
pub use journal::{
    Journal, JournalEntry, JournalEvent, JournalLevel, JournalQuery, JournalScope, JournalTopic,
    JournalWire, PeerEnd,
};
pub use tracker_comms::TrackerOptions;
pub use librqbit_core::{Id20, merkle::sha256};
pub use librqbit_core::speed_estimator::SpeedEstimator;
pub use librqbit_dualstack_sockets as dualstack;
pub use librqbit_core::spawn_utils::spawn as librqbit_spawn;
pub use listen::{ListenerMode, ListenerOptions};
pub use mse::EncryptionMode;
pub use read_cache::{ReadCache, ReadCacheConfig, ReadCacheStats, ReadMode};
pub use read_only_check::{CheckedPieces, PieceRead, ReadOnlyCheck, TorrentLayout};
pub use storage::kept::{KEPT_FOLDER, KeptEnds};
pub use peer_connection::PeerConnectionOptions;
pub use peer_book::{MAX_REMEMBERED_PEERS, PeerBook, REMEMBERED_PEERS, SameWay, UsefulPeer};
pub use peer_rules::PeerRulesConfig;
pub use scrape::{MAX_SCRAPE, ScrapeReads, SwarmReport};
pub use session::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSearch, DhtSessionConfig, ListOnlyResponse,
    SUPPORTED_SCHEMES, Session, SessionOptions, SessionPersistenceConfig,
};
pub use stream_connect::{ConnectionKind, ConnectionOptions};
pub use torrent_state::live::peer::stats::snapshot::{
    PeerStats, PeerStatsFilter, PeerStatsFilterState, PeerStatsSnapshot,
};
pub use torrent_state::{
    AskedPiece, CheckFiles, CheckPhase, CheckStats, CheckedFile, FileStream, FoundPiece, HandMade,
    ManagedTorrent, ManagedTorrentShared, ManagedTorrentState, PieceToRead, RestOfCheck, TorrentMetadata, TorrentStateLive,
    TorrentStats, TorrentStatsState, TrackerStatus, UploadCheckFailure,
};
pub use type_aliases::FileInfos;
pub use torrent_state::live::peer::{
    PEER_SOURCE_DHT, PEER_SOURCE_LSD, PEER_SOURCE_PEX, PEER_SOURCE_TRACKER,
};
pub use spawn_utils::IoStats;
pub use tracker_comms::announces_in_flight;

pub use buffers::*;
pub use clone_to_owned::CloneToOwned;
pub use librqbit_core::magnet::*;
pub use librqbit_core::peer_id::*;
pub use librqbit_core::torrent_metainfo::*;


#[cfg(test)]
mod tests;

/// The cargo version of librqbit.
pub const fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub const fn client_name_and_version() -> &'static str {
    concat!("rqbit ", env!("CARGO_PKG_VERSION"))
}

pub fn try_increase_nofile_limit() -> anyhow::Result<u64> {
    Ok(rlimit::increase_nofile_limit(1024 * 1024)?)
}
