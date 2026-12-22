//! The few types of librqbit that settings and requests are made of. In a browser, where librqbit
//! (sockets, files) is not built, the same ones stand here; keep the two alike.

#[cfg(not(target_family = "wasm"))]
pub use librqbit::{
    EncryptionMode, EnvProxy, HttpRoute, NameRules, PEER_SOURCE_DHT, PEER_SOURCE_LSD,
    PEER_SOURCE_PEX, StaticBytes, TorrentFormat, TorrentMetaV1, torrent_from_bytes,
};

#[cfg(target_family = "wasm")]
pub use browser::*;

#[cfg(target_family = "wasm")]
mod browser {
    pub use buffers::StaticBytes;
    pub use librqbit_core::torrent_metainfo::{NameRules, TorrentMetaV1, torrent_from_bytes};
    use serde::{Deserialize, Serialize};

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
