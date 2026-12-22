//! The few types of librqbit that settings and requests are made of. In a browser, where librqbit
//! (sockets, files) is not built, the same ones stand here; keep the two alike.

#[cfg(not(target_family = "wasm"))]
pub use librqbit::{
    EncryptionMode, EnvProxy, HttpRoute, NameRules, PEER_SOURCE_DHT, PEER_SOURCE_LSD,
    PEER_SOURCE_PEX, StaticBytes, TorrentFormat, TorrentMetaV1, torrent_from_bytes,
    DhtSearch, JournalEvent, JournalLevel, JournalTopic, JournalWire, KEPT_FOLDER, KeptEnds,
    PeerEnd,
    ReadCacheConfig, ReadCacheStats, ReadMode,
    dht::SearchNow as DhtSearchResult,
    journal::bytes as journal_bytes,
    read_cache::{
        DEFAULT_WINDOW as READ_CACHE_DEFAULT_WINDOW, MAX_WINDOW as READ_CACHE_MAX_WINDOW,
        MIN_WINDOW as READ_CACHE_MIN_WINDOW, TTL as READ_CACHE_TTL,
    },
};

#[cfg(target_family = "wasm")]
pub use browser::*;

// These two need nothing of a session, so they are librqbit's own files.
#[cfg(target_family = "wasm")]
#[path = "../../librqbit/src/journal/event.rs"]
mod event;
#[cfg(target_family = "wasm")]
#[path = "../../librqbit/src/storage/kept.rs"]
mod kept;

#[cfg(target_family = "wasm")]
mod browser {
    use std::time::Duration;

    pub use buffers::StaticBytes;
    pub use librqbit_core::torrent_metainfo::{NameRules, TorrentMetaV1, torrent_from_bytes};
    use serde::{Deserialize, Serialize};

    pub use super::event::{
        JournalEvent, JournalLevel, JournalTopic, JournalWire, PeerEnd, bytes as journal_bytes,
    };
    pub use super::kept::{KEPT_FOLDER, KeptEnds};

    pub const READ_CACHE_DEFAULT_WINDOW: u32 = 1024 * 1024;
    pub const READ_CACHE_MIN_WINDOW: u32 = 64 * 1024;
    pub const READ_CACHE_MAX_WINDOW: u32 = 8 * 1024 * 1024;
    pub const READ_CACHE_TTL: Duration = Duration::from_secs(60);

    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum ReadMode {
        #[default]
        Off,
        Asked,
        Ahead,
        Whole,
    }

    impl ReadMode {
        pub const ALL: [Self; 4] = [Self::Off, Self::Asked, Self::Ahead, Self::Whole];
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ReadCacheConfig {
        pub mode: ReadMode,
        pub capacity: u64,
        pub window: u32,
    }

    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub struct ReadCacheStats {
        pub mode: ReadMode,
        pub capacity_bytes: u64,
        pub window_bytes: u32,
        pub hits: u64,
        pub coalesced: u64,
        pub misses: u64,
        pub bypassed: u64,
        pub evictions: u64,
        pub invalidations: u64,
        pub resident_bytes: u64,
        pub reserved_bytes: u64,
        pub requested_bytes: u64,
        pub read_bytes: u64,
        pub reads: u64,
        pub wasted_bytes: u64,
    }

    impl ReadCacheStats {
        fn percent_of_requests(&self, n: u64) -> f64 {
            let all = self.hits + self.misses + self.bypassed;
            if all == 0 {
                return 0.0;
            }
            n as f64 * 100.0 / all as f64
        }
        pub fn hit_percent(&self) -> f64 {
            self.percent_of_requests(self.hits)
        }
        pub fn overload_percent(&self) -> f64 {
            self.percent_of_requests(self.bypassed)
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(tag = "result", rename_all = "snake_case")]
    pub enum DhtSearchResult {
        Started { lookups: usize },
        Running,
        TooSoon { wait_secs: u64 },
        TooMany,
        NoNodes,
        NotSearching,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub struct DhtSearch {
        pub result: DhtSearchResult,
        pub line: Option<u64>,
    }

    pub const PEER_SOURCE_DHT: u8 = 2;
    pub const PEER_SOURCE_PEX: u8 = 4;
    pub const PEER_SOURCE_LSD: u8 = 8;

    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum EncryptionMode {
        #[default]
        Prefer,
        Require,
        Allow,
        Off,
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub enum TorrentFormat {
        #[default]
        V1,
        V2,
        Hybrid,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct EnvProxy {
        pub http: Option<String>,
        pub https: Option<String>,
        pub all: Option<String>,
        pub no: Option<String>,
    }

    impl EnvProxy {
        pub fn is_empty(&self) -> bool {
            self.http.is_none() && self.https.is_none() && self.all.is_none()
        }
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub enum HttpRoute {
        #[default]
        Direct,
        Own(String),
        Env(EnvProxy),
    }
}
