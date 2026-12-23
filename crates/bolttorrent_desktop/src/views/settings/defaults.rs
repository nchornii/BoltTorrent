//! The real defaults behind the changed marks and «Вернуть как было»: what a new install has.
//!
//! * The engine's come from `bolttorrent_core`, whose `Default`s are the real ones
//!   (`EngineSettings`, and in it `AddingSettings`, `ShareSettings`, `PeerRules`).
//! * The window's are the serde defaults of `bolttorrent_services::AppSettings` (it has no
//!   `Default`), copied here; a test checks them against the services.
//!
//! A setting whose default depends on the machine (the download folder) has none here: its row
//! shows no mark. Never take a default from a `derive(Default)` of a UI struct: that is zeros and
//! empties, not what the app starts with.

use std::sync::LazyLock;

/// The engine's settings on a new install (3 downloads at once, ratio 2.0, no peer caps, …).
pub(super) fn engine() -> &'static bolttorrent_core::EngineSettings {
    static E: LazyLock<bolttorrent_core::EngineSettings> =
        LazyLock::new(|| bolttorrent_core::EngineSettings {
            adding: bolttorrent_core::AddingSettings::of_new_list(),
            ..Default::default()
        });
    &E
}

/// «Раздавать через VPN» (`AppModel::air_on`): an extra, off until it is wanted.
pub(super) const AIR: bool = false;
/// «Защита от нехватки места».
pub(super) const DISK_GUARD: bool = true;
/// «Минимум свободного места», GB.
pub(super) const DISK_GUARD_MIN_GB: u32 = bolttorrent_services::DEFAULT_DISK_GUARD_MIN_GB;
/// «Добавлять .torrent из папок слежения».
pub(super) const WATCH_ENABLED: bool = false;
/// «Показывать страны пиров» (off, as in qBittorrent 5.3).
pub(super) const PEER_COUNTRIES: bool = false;
/// «Показывать имена хостов пиров».
pub(super) const PEER_HOSTS: bool = false;
/// «Локальный HTTP API» (off).
pub(super) const API_ENABLED: bool = false;
/// The local API's port.
pub(super) const API_PORT: u16 = 3030;

/// The window's settings on a new install, as the services fill them in (notifications, the
/// schedule, the RSS interval, the log level, `behaviour` with the log file). Its paths and
/// theme are empty: they depend on the machine, and no row compares against them.
pub(super) fn window() -> &'static bolttorrent_services::AppSettings {
    static W: LazyLock<bolttorrent_services::AppSettings> = LazyLock::new(|| {
        serde_json::from_value(serde_json::json!({
            "theme": "",
            "after_done": "nothing",
            "download_dir": "",
            "interface": "",
            "config_path": "",
            "data_dir": "",
        }))
        .expect("the services fill in the rest")
    });
    &W
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_defaults_are_the_services_own() {
        let fresh: bolttorrent_services::AppSettings = serde_json::from_value(serde_json::json!({
            "theme": "",
            "after_done": "nothing",
            "download_dir": "",
            "interface": "",
            "config_path": "",
            "data_dir": "",
        }))
        .expect("the services fill in the rest");
        assert_eq!(fresh.disk_guard, DISK_GUARD);
        assert_eq!(fresh.disk_guard_min_gb, DISK_GUARD_MIN_GB);
        assert_eq!(fresh.watch_enabled, WATCH_ENABLED);
        assert_eq!(fresh.resolve_peer_countries, PEER_COUNTRIES);
        assert_eq!(fresh.resolve_peer_hosts, PEER_HOSTS);
        assert_eq!(fresh.api_enabled, API_ENABLED);
        assert_eq!(fresh.api_port, API_PORT);
    }

    #[test]
    fn the_window_defaults_are_not_zeros() {
        let w = window();
        assert!(!w.notify_done && w.notify_adapter);
        assert_eq!(w.log_level, "info");
        assert_eq!(w.rss_refresh_mins, 30);
        assert_eq!(w.behaviour.refresh_ms, 500);
        assert!(!w.behaviour.log_file.enabled && w.behaviour.log_file.backup_kib == 65);
        assert!(!w.schedule.enabled && w.schedule.days.len() == 7);
    }

    #[test]
    fn the_engine_defaults_are_not_zeros() {
        let e = engine();
        assert_eq!(e.max_active_downloads, 3);
        assert_eq!(e.default_ratio_limit, Some(2.0));
        assert!(e.adding.show_dialog, "the add dialog is on out of the box");
        assert!(e.rules.limit_utp && e.rules.limit_lan && e.rules.seeding_outgoing);
        assert_eq!(e.share.slow_secs, 60);
    }
}
