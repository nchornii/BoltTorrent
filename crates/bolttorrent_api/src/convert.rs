//! The engine's words and the window's, both ways, where the views need them without an engine.

use bolttorrent_core as core;

use super::*;

impl From<core::Kind> for Kind {
    fn from(value: core::Kind) -> Self {
        match value {
            core::Kind::Air => Self::Air,
            core::Kind::Intake => Self::Intake,
        }
    }
}

impl From<Kind> for core::Kind {
    fn from(value: Kind) -> Self {
        match value {
            Kind::Air => Self::Air,
            Kind::Intake => Self::Intake,
        }
    }
}

impl From<core::SpeedMode> for SpeedMode {
    fn from(value: core::SpeedMode) -> Self {
        match value {
            core::SpeedMode::Full => Self::Full,
            core::SpeedMode::Quiet => Self::Quiet,
        }
    }
}

impl From<SpeedMode> for core::SpeedMode {
    fn from(value: SpeedMode) -> Self {
        match value {
            SpeedMode::Full => Self::Full,
            SpeedMode::Quiet => Self::Quiet,
        }
    }
}

impl From<core::EncryptionMode> for Encryption {
    fn from(value: core::EncryptionMode) -> Self {
        match value {
            core::EncryptionMode::Prefer => Self::Prefer,
            core::EncryptionMode::Require => Self::Require,
            core::EncryptionMode::Allow => Self::Allow,
            core::EncryptionMode::Off => Self::Off,
        }
    }
}

impl From<Encryption> for core::EncryptionMode {
    fn from(value: Encryption) -> Self {
        match value {
            Encryption::Prefer => Self::Prefer,
            Encryption::Require => Self::Require,
            Encryption::Allow => Self::Allow,
            Encryption::Off => Self::Off,
        }
    }
}

impl From<core::EventKind> for EventKind {
    fn from(value: core::EventKind) -> Self {
        match value {
            core::EventKind::AdapterLost => Self::AdapterLost,
            core::EventKind::AdapterBack => Self::AdapterBack,
            core::EventKind::PortFallback => Self::PortFallback,
            core::EventKind::SessionError => Self::SessionError,
            core::EventKind::TrackerError => Self::TrackerError,
            core::EventKind::CheckDone => Self::CheckDone,
            core::EventKind::DownloadDone => Self::DownloadDone,
            core::EventKind::FirstCopy => Self::FirstCopy,
            core::EventKind::Copies => Self::Copies,
            core::EventKind::Upload => Self::Upload,
            core::EventKind::RatioReached => Self::RatioReached,
            core::EventKind::Added => Self::Added,
            core::EventKind::Removed => Self::Removed,
            core::EventKind::TorrentError => Self::TorrentError,
        }
    }
}
