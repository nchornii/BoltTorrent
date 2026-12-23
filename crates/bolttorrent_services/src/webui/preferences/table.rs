//! The tables of `app/preferences`: a line is one preference (`Pref`), its name, how it is told and
//! how it is taken back, so what a client reads and what it may send stay the same thing.

use std::path::PathBuf;

use serde_json::{Value, json};

use bolttorrent_core::{
    AddingSettings, ContentLayout, EncryptionMode, EngineSettings, I2pSettings, NetExtras,
    PeerRules, ReadMode, ShareAction, ShareSettings, StopCondition, TorrentFileAfter,
    behaviour::{Behaviour, DEFAULT_READ_CACHE_MIB, MAX_CHECKING, MAX_READ_CACHE_MIB},
};

use super::{
    super::{
        api::{bad, quiet_limits, to_kib},
        settings::{DynDnsService, WebUiSettings},
    },
    Json,
    pref::{Limit, LimitFrom0, Plain, Pref, Relocate, Taken, Trimmed, pref},
};
use crate::{Alerts, AppSettings, MailSecurity, RssOptions, log_file::AgeUnit};

// Told and sent as the place in the list, or as the name; what is not in it counts as the first.
const AFTER_WATCH: [TorrentFileAfter; 3] =
    [TorrentFileAfter::Never, TorrentFileAfter::IfAdded, TorrentFileAfter::Always];

const LIMIT_ACTIONS: [ShareAction; 4] =
    [ShareAction::Stop, ShareAction::Remove, ShareAction::SuperSeed, ShareAction::RemoveWithFiles];

const DYNDNS: [DynDnsService; 2] = [DynDnsService::DynDns, DynDnsService::NoIp];

const LAYOUTS: [(ContentLayout, &str); 3] = [
    (ContentLayout::Original, "Original"),
    (ContentLayout::Subfolder, "Subfolder"),
    (ContentLayout::NoSubfolder, "NoSubfolder"),
];

const STOPS: [(StopCondition, &str); 3] = [
    (StopCondition::None, "None"),
    (StopCondition::MetadataReceived, "MetadataReceived"),
    (StopCondition::FilesChecked, "FilesChecked"),
];

/// Not in a table of its own kind: a number that is none of these changes nothing.
const AGE_UNITS: [AgeUnit; 3] = [AgeUnit::Days, AgeUnit::Months, AgeUnit::Years];

/// The window's settings.
pub(super) const WINDOW: &[Pref<AppSettings>] = &[
    pref!("save_path", |s| s.download_dir.tell(), |s, j| j.with_str("save_path", |p| {
        if !p.trim().is_empty() {
            s.download_dir = p.trim().to_owned();
        }
    })),
    pref!("autorun_enabled", |s| s.run_on_done.is_some().into()),
    pref!("autorun_program", |s| text(&s.run_on_done), |s, j| {
        s.run_on_done = program(j, "autorun_enabled", "autorun_program", s.run_on_done.take());
        Ok(())
    }),
    pref!("rss_refresh_interval", |s| s.rss_refresh_mins.into(), |s, j| {
        j.with_i64("rss_refresh_interval", |m| {
            if m > 0 {
                s.rss_refresh_mins = whole(m, 1);
            }
        })
    }),
    pref!("scheduler_enabled", schedule.enabled),
    pref!("schedule_from_hour", |s| hm(&s.schedule.from).0.into(), |s, j| {
        take_time(&mut s.schedule.from, "schedule_from_hour", "schedule_from_min", j)
    }),
    pref!("schedule_from_min", |s| hm(&s.schedule.from).1.into()),
    pref!("schedule_to_hour", |s| hm(&s.schedule.to).0.into(), |s, j| {
        take_time(&mut s.schedule.to, "schedule_to_hour", "schedule_to_min", j)
    }),
    pref!("schedule_to_min", |s| hm(&s.schedule.to).1.into()),
    pref!("scheduler_days", |s| scheduler_days(&s.schedule.days).into(), |s, j| {
        // days picked one by one in the window read as "every day" here: they stay until another
        // choice comes
        if let Some(d) = j.i64("scheduler_days")
            && j.changed("scheduler_days")
        {
            s.schedule.days = days_from(d);
        }
        Ok(())
    }),
    pref!("resolve_peer_countries", resolve_peer_countries),
    pref!("resolve_peer_host_names", resolve_peer_hosts),
    pref!("file_log_enabled", behaviour.log_file.enabled),
    pref!(
        "file_log_path",
        |s, state| s.behaviour.log_file.dir(state.engine.data_dir()).display().to_string().into(),
        |s, j| {
            if let Some(p) = j.str("file_log_path")
                && j.changed("file_log_path")
            {
                let p = p.trim();
                if !p.is_empty() && !std::path::Path::new(p).is_absolute() {
                    return Err(bad(format!(
                        "Choose a full folder path for the log file, such as {}Logs",
                        bolttorrent_core::EXAMPLE_DIR
                    )));
                }
                s.behaviour.log_file.folder = (!p.is_empty()).then(|| p.to_owned());
            }
            Ok(())
        }
    ),
    pref!("file_log_backup_enabled", behaviour.log_file.backup),
    pref!("file_log_delete_old", behaviour.log_file.delete_old),
    pref!("file_log_max_size", |s| s.behaviour.log_file.backup_kib.into(), |s, j| {
        j.with_i64("file_log_max_size", |v| s.behaviour.log_file.backup_kib = whole(v, 1))
    }),
    pref!("file_log_age", |s| s.behaviour.log_file.keep.into(), |s, j| {
        j.with_i64("file_log_age", |v| s.behaviour.log_file.keep = whole(v, 1))
    }),
    pref!(
        "file_log_age_type",
        |s| AGE_UNITS.iter().position(|u| *u == s.behaviour.log_file.unit).into(),
        |s, j| j.with_i64("file_log_age_type", |n| {
            if let Some(unit) = usize::try_from(n).ok().and_then(|n| AGE_UNITS.get(n)) {
                s.behaviour.log_file.unit = *unit;
            }
        })
    ),
];

/// E-mail, and the program run when a torrent is added.
pub(super) const ALERTS: &[Pref<Alerts>] = &[
    pref!("mail_notification_enabled", mail.enabled),
    pref!("mail_notification_sender", mail.from => Trimmed),
    pref!("mail_notification_email", mail.to => Trimmed),
    pref!("mail_notification_smtp", mail.server => Trimmed),
    pref!("mail_notification_ssl_enabled", |a| (a.mail.security != MailSecurity::None).into(), |a, j| {
        j.with_bool("mail_notification_ssl_enabled", |on| {
            let m = &mut a.mail;
            m.security = match on {
                false => MailSecurity::None,
                // qBittorrent's one "requires a secure connection" box: TLS on 465, else STARTTLS
                true if m.security == MailSecurity::None && m.server.ends_with(":465") => {
                    MailSecurity::Tls
                }
                true if m.security == MailSecurity::None => MailSecurity::StartTls,
                true => m.security,
            };
        })
    }),
    pref!("mail_notification_auth_enabled", mail.auth),
    pref!("mail_notification_username", mail.username => Trimmed),
    // never sent back, as in qBittorrent; `set_preferences_now` takes a new one
    pref!("mail_notification_password", |_| "".into()),
    pref!("autorun_on_torrent_added_enabled", |a| a.run_on_added.is_some().into()),
    pref!("autorun_on_torrent_added_program", |a| text(&a.run_on_added), |a, j| {
        let keys = ("autorun_on_torrent_added_enabled", "autorun_on_torrent_added_program");
        let program = program(j, keys.0, keys.1, a.run_on_added.take());
        a.run_on_added = program.map(|p| p.trim().to_owned());
        Ok(())
    }),
];

/// RSS; the refresh interval is one of the window's settings.
pub(super) const RSS: &[Pref<RssOptions>] = &[
    pref!("rss_processing_enabled", fetching),
    pref!("rss_max_articles_per_feed", |r| r.max_articles.into(), |r, j| {
        j.with_i64("rss_max_articles_per_feed", |n| r.max_articles = whole(n, 0))
    }),
    pref!("rss_auto_downloading_enabled", auto_download),
    pref!("rss_download_repack_proper_episodes", download_repacks),
    pref!("rss_smart_episode_filters", |r| r.smart_filters.join("\n").into(), |r, j| {
        j.with_str("rss_smart_episode_filters", |t| r.smart_filters = lines(t, &r.smart_filters))
    }),
];

pub(super) const SPEED: &[Pref<EngineSettings>] = &[
    pref!("dl_limit", |s| bytes(s.download_limit_kib), |s, j| {
        j.with_i64("dl_limit", |v| s.download_limit_kib = to_kib(v))
    }),
    pref!("up_limit", |s| bytes(s.upload_limit_kib), |s, j| {
        j.with_i64("up_limit", |v| s.upload_limit_kib = to_kib(v))
    }),
];

/// The Quiet mode's limits. One that is not set is told as it acts, and stays unset until another
/// number comes.
pub(super) const QUIET: &[Pref<EngineSettings>] = &[
    pref!("alt_dl_limit", |_s, state| bytes(quiet_limits(state).1), |s, j| {
        if j.changed("alt_dl_limit") {
            j.with_i64("alt_dl_limit", |v| s.alt.down_kib = to_kib(v))?;
        }
        Ok(())
    }),
    pref!("alt_up_limit", |_s, state| bytes(quiet_limits(state).0), |s, j| {
        if j.changed("alt_up_limit") {
            j.with_i64("alt_up_limit", |v| s.alt.up_kib = to_kib(v))?;
        }
        Ok(())
    }),
];

pub(super) const ADDING: &[Pref<AddingSettings>] = &[
    pref!("torrent_content_layout", content_layout named LAYOUTS),
    // The older name of the same: only when the new one was not sent.
    pref!(
        "create_subfolder_enabled",
        |a| (a.content_layout != ContentLayout::NoSubfolder).into(),
        |a, j| match j.str("torrent_content_layout") {
            Some(_) => Ok(()),
            None => j.with_bool("create_subfolder_enabled", |sub| {
                a.content_layout =
                    if sub { ContentLayout::Original } else { ContentLayout::NoSubfolder };
            }),
        }
    ),
    pref!("add_to_top_of_queue", add_to_top),
    // Two names of one thing: the newer one, taken last, counts.
    pref!("start_paused_enabled", start_paused),
    pref!("add_stopped_enabled", start_paused),
    pref!("torrent_stop_condition", stop_condition named STOPS),
    pref!("merge_trackers", merge_trackers),
    pref!("auto_delete_mode", watch_after in AFTER_WATCH),
    pref!("auto_tmm_enabled", auto_tmm),
    pref!("torrent_changed_tmm_enabled", on_category_change => Relocate),
    pref!("save_path_changed_tmm_enabled", on_save_path_change => Relocate),
    pref!("category_changed_tmm_enabled", on_category_folder_change => Relocate),
    pref!("excluded_file_names_enabled", |a| (!a.excluded_names.is_empty()).into()),
    pref!("excluded_file_names", |a| a.excluded_names.join("\n").into(), |a, j| {
        if j.bool("excluded_file_names_enabled") == Some(false) {
            a.excluded_names.clear();
            return Ok(());
        }
        j.with_str("excluded_file_names", |t| a.excluded_names = lines(t, &a.excluded_names))
    }),
    pref!("exclude_files_without_extension", exclude_no_extension),
    pref!("recheck_completed_torrents", recheck_on_completion),
    pref!("export_dir", |a| path_text(&a.copy_torrents_to)),
    pref!("torrent_files_backup_enabled", |a| a.copy_torrents_to.is_some().into()),
    pref!("torrent_files_backup_dir", |a| path_text(&a.copy_torrents_to), |a, j| {
        a.copy_torrents_to = opt_path(
            j.bool("torrent_files_backup_enabled"),
            j.str("torrent_files_backup_dir").or(j.str("export_dir")),
            &a.copy_torrents_to,
        );
        Ok(())
    }),
    pref!("export_dir_fin", |a| path_text(&a.copy_finished_to)),
    pref!("torrent_files_finished_backup_dir_enabled", |a| a.copy_finished_to.is_some().into()),
    pref!("torrent_files_finished_backup_dir", |a| path_text(&a.copy_finished_to), |a, j| {
        a.copy_finished_to = opt_path(
            j.bool("torrent_files_finished_backup_dir_enabled"),
            j.str("torrent_files_finished_backup_dir").or(j.str("export_dir_fin")),
            &a.copy_finished_to,
        );
        Ok(())
    }),
];

pub(super) const DISK: &[Pref<EngineSettings>] = &[
    pref!("preallocate_all", preallocate),
    pref!("temp_path_enabled", |s| s.incomplete_folder.is_some().into()),
    pref!("temp_path", |s| path_text(&s.incomplete_folder), |s, j| {
        let (on, path) = (j.bool("temp_path_enabled"), j.str("temp_path"));
        s.incomplete_folder = opt_path(on, path, &s.incomplete_folder);
        Ok(())
    }),
    pref!("incomplete_files_ext", incomplete_ext),
    pref!("move_completed_files_early", move_completed_files),
];

pub(super) const NETWORK: &[Pref<EngineSettings>] = &[
    pref!("upnp", intake_upnp),
    pref!("dht", intake_dht),
    pref!("lsd", intake_lsd),
    pref!("bittorrent_protocol", |s| (if s.intake_utp { 0 } else { 1 }).into(), |s, j| {
        j.with_i64("bittorrent_protocol", |v| s.intake_utp = matches!(v, 0 | 2))
    }),
];

pub(super) const I2P: &[Pref<I2pSettings>] = &[
    pref!("i2p_enabled", enabled),
    pref!("i2p_address", sam_host),
    pref!("i2p_port", sam_port),
    pref!("i2p_mixed_mode", mixed_mode),
    pref!("i2p_inbound_quantity", inbound_quantity),
    pref!("i2p_outbound_quantity", outbound_quantity),
    pref!("i2p_inbound_length", inbound_length),
    pref!("i2p_outbound_length", outbound_length),
];

/// Issue #37: `disk_cache` is qBittorrent's own size in MiB (0: none, -1: as the program thinks
/// best), taken only when it changed; BoltTorrent's keys say more. A number out of range is
/// refused by the engine, which says which it takes.
pub(super) const BEHAVIOUR: &[Pref<Behaviour>] = &[
    pref!("disk_cache", |b| (if b.read_mode == ReadMode::Off { 0 } else { b.read_cache_mib }).into(), |b, j| {
        if let Some(mib) = j.i64("disk_cache")
            && j.changed("disk_cache")
        {
            if mib == 0 {
                b.read_mode = ReadMode::Off;
            } else {
                if b.read_mode == ReadMode::Off {
                    b.read_mode = ReadMode::Ahead;
                }
                b.read_cache_mib = u32::try_from(mib)
                    .map_or(DEFAULT_READ_CACHE_MIB, |mib| mib.min(MAX_READ_CACHE_MIB));
            }
        }
        Ok(())
    }),
    // "off", "asked", "ahead" or "whole", MiB of RAM and KiB of one read.
    pref!("bolttorrent_read_mode", |b| json!(b.read_mode), |b, j| {
        if let Some(mode) = j.str("bolttorrent_read_mode") {
            b.read_mode = serde_json::from_value(mode.into())
                .map_err(|_| bad("bolttorrent_read_mode must be off, asked, ahead or whole"))?;
        }
        Ok(())
    }),
    pref!("bolttorrent_read_cache_mib", |b| b.read_cache_mib.into(), |b, j| {
        j.with_i64("bolttorrent_read_cache_mib", |v| b.read_cache_mib = whole(v, 0))
    }),
    pref!("bolttorrent_longest_read_kib", |b| b.longest_read_kib.into(), |b, j| {
        j.with_i64("bolttorrent_longest_read_kib", |v| b.longest_read_kib = whole(v, 0))
    }),
    pref!("max_active_checking_torrents", |b| b.max_checking.into(), |b, j| {
        if j.changed("max_active_checking_torrents") {
            // -1 (qBittorrent's "no limit") and anything above are the most BoltTorrent runs.
            j.with_i64("max_active_checking_torrents", |n| {
                b.max_checking = u32::try_from(n).map_or(MAX_CHECKING, |n| n.clamp(1, MAX_CHECKING));
            })?;
        }
        Ok(())
    }),
    // Issue #21: seed at once, each piece hashed before its first upload.
    pref!("bolttorrent_verify_on_upload", verify_on_upload),
];

pub(super) const RATIO: &[Pref<EngineSettings>] = &[
    pref!("max_ratio_enabled", |s| s.default_ratio_limit.is_some().into()),
    pref!("max_ratio", |s| s.default_ratio_limit.map_or(-1.0, short).into(), |s, j| {
        let enabled = j.bool("max_ratio_enabled").unwrap_or(true);
        s.default_ratio_limit = match j.f64("max_ratio") {
            _ if !enabled => None,
            Some(r) => (r >= 0.0).then_some(r as f32),
            None => s.default_ratio_limit,
        };
        Ok(())
    }),
];

/// What goes into `EngineOptions`.
pub(super) const OPTIONS: &[Pref<EngineSettings>] = &[
    pref!("max_connec", peer_limit_global => Limit),
    pref!("max_connec_per_torrent", peer_limit_default => Limit),
    pref!("max_active_uploads", max_active_seeds => LimitFrom0),
    pref!("max_seeding_time_enabled", |s| s.default_seed_time_mins.is_some().into()),
    pref!("max_seeding_time", |s| Limit::tell(&s.default_seed_time_mins), |s, j| {
        let v = &mut s.default_seed_time_mins;
        LimitFrom0::take_switched(v, "max_seeding_time_enabled", "max_seeding_time", j)
    }),
    pref!("ip_filter_enabled", |s| s.blocklist.is_some().into()),
    pref!("ip_filter_path", |s| text(&s.blocklist), |s, j| {
        if j.any(&["ip_filter_enabled", "ip_filter_path"]) {
            s.blocklist = match (j.bool("ip_filter_enabled"), j.str("ip_filter_path")) {
                (Some(false), _) => None,
                (_, Some(p)) => Some(p.trim().to_owned()).filter(|p| !p.is_empty()),
                (_, None) => s.blocklist.take(),
            };
        }
        Ok(())
    }),
    pref!("proxy_type", |s| (if s.intake_proxy.is_some() { "SOCKS5" } else { "None" }).into(), |s, j| {
        take_proxy(&mut s.intake_proxy, j)
    }),
    pref!("proxy_ip", |s| shown_proxy(s).host.into()),
    pref!("proxy_port", |s| shown_proxy(s).port.into()),
    pref!("proxy_auth_enabled", |s| {
        let p = shown_proxy(s);
        (!(p.user.is_empty() && p.pass.is_empty())).into()
    }),
    pref!("proxy_username", |s| shown_proxy(s).user.into()),
    pref!("proxy_password", |s| shown_proxy(s).pass.into()),
    pref!("proxy_hostname_lookup", |s| shown_proxy(s).names.into()),
];

pub(super) const SHARE: &[Pref<ShareSettings>] = &[
    pref!("max_ratio_act", action in LIMIT_ACTIONS),
    pref!("max_inactive_seeding_time_enabled", |s| s.inactive_mins.is_some().into()),
    pref!("max_inactive_seeding_time", |s| Limit::tell(&s.inactive_mins), |s, j| {
        let keys = ("max_inactive_seeding_time_enabled", "max_inactive_seeding_time");
        LimitFrom0::take_switched(&mut s.inactive_mins, keys.0, keys.1, j)
    }),
    pref!("share_limits_mode", |s| (if s.match_all { "MatchAll" } else { "MatchAny" }).into(), |s, j| {
        j.with_str("share_limits_mode", |m| s.match_all = m == "MatchAll")
    }),
    pref!("max_active_torrents", max_active_torrents => LimitFrom0),
    pref!("dont_count_slow_torrents", skip_slow),
    pref!("slow_torrent_dl_rate_threshold", slow_down_kib),
    pref!("slow_torrent_ul_rate_threshold", slow_up_kib),
    pref!("slow_torrent_inactive_timer", slow_secs),
    // Issue #37: of the finished torrents the rarest seed first; minutes.
    pref!("bolttorrent_seed_rotation", rotation.enabled),
    pref!("bolttorrent_seed_rotation_interval", rotation.interval_mins),
    pref!("bolttorrent_seed_rotation_min_active", rotation.min_active_mins),
];

pub(super) const RULES: &[Pref<PeerRules>] = &[
    pref!("limit_utp_rate", limit_utp),
    pref!("limit_tcp_overhead", limit_overhead),
    pref!("limit_lan_peers", limit_lan),
    pref!("max_uploads", upload_slots => Limit),
    pref!("max_uploads_per_torrent", upload_slots_per_torrent => Limit),
    pref!("seeding_outgoing_connections", seeding_outgoing),
    pref!("max_outstanding_block_requests", |r| r.max_peer_requests.unwrap_or(0).into(), |r, j| {
        Limit::take(&mut r.max_peer_requests, "max_outstanding_block_requests", j)
    }),
    pref!("bolttorrent_remembered_peers", |r| r.remembered_peers.into(), |r, j| {
        if let Some(n) = j.i64("bolttorrent_remembered_peers") {
            r.remembered_peers = u32::try_from(n)
                .map_err(|_| bad("bolttorrent_remembered_peers must be 0 or more"))?;
        }
        Ok(())
    }),
    pref!("bolttorrent_search_when_slow", search_when_slow),
];

pub(super) const NET: &[Pref<NetExtras>] = &[
    pref!("add_trackers_enabled", add_trackers_enabled),
    pref!("add_trackers", add_trackers),
    pref!("add_trackers_from_url_enabled", add_trackers_url_enabled),
    pref!("add_trackers_url", add_trackers_url),
    pref!("anonymous_mode", anonymous),
    pref!("enable_embedded_tracker", tracker_enabled),
    pref!("embedded_tracker_port", tracker_port),
    pref!("embedded_tracker_port_forwarding", tracker_port_forwarding),
    pref!("announce_to_all_trackers", announce_all_in_tier),
    pref!("announce_to_all_tiers", announce_all_tiers),
    pref!("announce_ip", announce_ip),
    pref!("announce_port", announce_port),
    pref!("max_concurrent_http_announces", |n| n.max_http_announces.into(), |n, j| {
        j.with_i64("max_concurrent_http_announces", |v| {
            n.max_http_announces = u32::try_from(v.max(1)).unwrap_or(1);
        })
    }),
    pref!("stop_tracker_timeout", |n| n.stop_tracker_timeout_secs.into(), |n, j| {
        j.with_i64("stop_tracker_timeout", |v| {
            n.stop_tracker_timeout_secs = u32::try_from(v).unwrap_or(0);
        })
    }),
    pref!("reannounce_when_address_changed", reannounce_on_address_change),
    pref!("validate_https_tracker_certificate", validate_https_trackers),
    // BoltTorrent's own: "Use the system proxy (HTTP_PROXY, HTTPS_PROXY)".
    pref!("bolttorrent_use_system_proxy", system_proxy),
];

/// The Web UI's own settings. A new password (`web_ui_password`) is told nowhere.
pub(super) const WEB: &[Pref<WebUiSettings>] = &[
    pref!("web_ui_domain_list", domains),
    pref!("web_ui_address", address),
    pref!("web_ui_port", port),
    pref!("web_ui_upnp", upnp),
    pref!("web_ui_username", username),
    pref!("web_ui_csrf_protection_enabled", csrf),
    pref!("web_ui_clickjacking_protection_enabled", clickjacking),
    pref!("web_ui_secure_cookie_enabled", secure_cookie),
    pref!("web_ui_max_auth_fail_count", max_auth_fail),
    pref!("web_ui_ban_duration", ban_secs),
    pref!("web_ui_session_timeout", session_timeout_secs),
    pref!("web_ui_sessions_count_limit", max_sessions),
    pref!("web_ui_host_header_validation_enabled", host_validation),
    pref!("bypass_local_auth", bypass_local_auth),
    pref!("bypass_auth_subnet_whitelist_enabled", bypass_whitelist_enabled),
    pref!("bypass_auth_subnet_whitelist", bypass_whitelist),
    pref!("alternative_webui_enabled", alt_webui_enabled),
    pref!("alternative_webui_path", alt_webui_path),
    pref!("use_https", https),
    pref!("web_ui_https_cert_path", cert_path),
    pref!("web_ui_https_key_path", key_path),
    pref!("web_ui_use_custom_http_headers_enabled", custom_headers_enabled),
    pref!("web_ui_custom_http_headers", custom_headers),
    pref!("web_ui_reverse_proxy_enabled", reverse_proxy),
    pref!("web_ui_reverse_proxies_list", trusted_proxies),
    pref!("dyndns_enabled", dyndns_enabled),
    pref!("dyndns_service", dyndns_service in DYNDNS),
    pref!("dyndns_username", dyndns_username),
    // write-only: a client can set it but never read it back
    pref!("dyndns_password", |_| "".into(), |w, j| w.dyndns_password.take("dyndns_password", j)),
    pref!("dyndns_domain", dyndns_domain),
];

/// Told here; `set_preferences_now` takes each by itself, when it says something new.
pub(super) const ALONE: &[Pref<EngineSettings>] = &[
    pref!("listen_port", |s| s.intake_port.unwrap_or(0).into()),
    pref!("encryption", |s| encryption_number(s.intake_encryption).into()),
    pref!("current_network_interface", |s| text(&s.intake_adapter)),
    pref!("bolttorrent_incomplete_files_ext", |s| s.incomplete_suffix.tell()),
    pref!("max_active_downloads", |s| {
        let n = s.max_active_downloads;
        (if n >= ANY_DOWNLOADS { -1 } else { i64::from(n) }).into()
    }),
    pref!("banned_IPs", |s| s.banned.join("\n").into()),
];

fn path_text(p: &Option<PathBuf>) -> Value {
    p.as_ref().map(|p| p.display().to_string()).unwrap_or_default().into()
}

pub(super) fn text(v: &Option<String>) -> Value {
    v.clone().unwrap_or_default().into()
}

/// A limit in bytes a second; 0: none.
fn bytes(kib: Option<u32>) -> Value {
    kib.map_or(0, |k| i64::from(k) * 1024).into()
}

/// A number no smaller than `least`; one too big is the biggest there is.
fn whole(v: i64, least: i64) -> u32 {
    u32::try_from(v.max(least)).unwrap_or(u32::MAX)
}

pub(super) fn opt_u32(v: i64) -> Option<u32> {
    (v > 0).then(|| whole(v, 1))
}

pub(super) fn from_0(v: i64) -> Option<u32> {
    (v >= 0).then(|| whole(v, 0))
}

pub(super) fn encryption_number(m: EncryptionMode) -> i64 {
    match m {
        EncryptionMode::Prefer | EncryptionMode::Allow => 0,
        EncryptionMode::Require => 1,
        EncryptionMode::Off => 2,
    }
}

/// A program to run, with a switch beside it.
fn program(
    j: &Json,
    on: &'static str,
    key: &'static str,
    now: Option<String>,
) -> Option<String> {
    match (j.bool(on), j.str(key)) {
        (Some(false), _) => None,
        (_, Some(p)) => Some(p).filter(|p| !p.trim().is_empty()),
        (_, None) => now,
    }
}

/// `HH:MM` from an hour and minutes, either of which may stay.
fn take_time(now: &mut String, hour: &'static str, min: &'static str, j: &Json) -> Taken {
    if j.any(&[hour, min]) {
        let (h, m) = hm(now);
        let (h, m) = (j.i64(hour).unwrap_or(h), j.i64(min).unwrap_or(m));
        *now = format!("{:02}:{:02}", h.clamp(0, 23), m.clamp(0, 59));
    }
    Ok(())
}

fn opt_path(enabled: Option<bool>, path: Option<String>, cur: &Option<PathBuf>) -> Option<PathBuf> {
    match enabled {
        Some(false) => None,
        _ => match path {
            Some(p) if p.trim().is_empty() => None,
            Some(p) => Some(PathBuf::from(p.trim())),
            None => cur.clone(),
        },
    }
}

/// A list given as text, a line each; the one there is when the text is the same.
fn lines(text: &str, cur: &[String]) -> Vec<String> {
    if text == cur.join("\n") {
        return cur.to_vec();
    }
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// qBittorrent's `scheduler_days` from BoltTorrent's list of days (0 = Sunday).
fn scheduler_days(days: &[u8]) -> i64 {
    let mut d = days.to_vec();
    d.sort_unstable();
    d.dedup();
    match d.as_slice() {
        [0, 1, 2, 3, 4, 5, 6] => 0,
        [1, 2, 3, 4, 5] => 1,
        [0, 6] => 2,
        [1] => 3,
        [2] => 4,
        [3] => 5,
        [4] => 6,
        [5] => 7,
        [6] => 8,
        [0] => 9,
        _ => 0,
    }
}

fn days_from(n: i64) -> Vec<u8> {
    match n {
        1 => vec![1, 2, 3, 4, 5],
        2 => vec![0, 6],
        3..=8 => vec![(n - 2) as u8],
        9 => vec![0],
        _ => (0..7).collect(),
    }
}

fn hm(text: &str) -> (i64, i64) {
    let (h, m) = text.split_once(':').unwrap_or(("0", "0"));
    (h.parse().unwrap_or(0), m.parse().unwrap_or(0))
}

/// The proxy of Intake as qBittorrent describes one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Proxy {
    host: String,
    port: u16,
    user: String,
    pass: String,
    /// `socks5h`: the proxy looks names up, so the provider does not see which trackers are
    /// asked (qBittorrent's "Perform hostname lookup via proxy").
    names: bool,
}

/// What `preferences` shows while there is no proxy.
impl Default for Proxy {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 8080,
            user: String::new(),
            pass: String::new(),
            names: true,
        }
    }
}

impl Proxy {
    fn url(&self) -> String {
        // not "+" for a space: only a form reads it as one
        let enc = |s: &str| {
            url::form_urlencoded::byte_serialize(s.as_bytes())
                .collect::<String>()
                .replace('+', "%20")
        };
        let login = if self.user.is_empty() && self.pass.is_empty() {
            String::new()
        } else {
            format!("{}:{}@", enc(&self.user), enc(&self.pass))
        };
        let scheme = if self.names { "socks5h" } else { "socks5" };
        let host = &self.host;
        if host.contains(':') && !host.starts_with('[') {
            format!("{scheme}://{login}[{host}]:{}", self.port)
        } else {
            format!("{scheme}://{login}{host}:{}", self.port)
        }
    }
}

fn proxy_of(url: &Option<String>) -> Option<Proxy> {
    use crate::plugins::meta::percent_decode;
    let u = url::Url::parse(url.as_deref()?).ok()?;
    Some(Proxy {
        host: u.host_str()?.to_owned(),
        port: u.port().unwrap_or(1080),
        user: percent_decode(u.username()),
        pass: percent_decode(u.password().unwrap_or("")),
        names: u.scheme() == "socks5h",
    })
}

fn shown_proxy(s: &EngineSettings) -> Proxy {
    proxy_of(&s.intake_proxy).unwrap_or_default()
}

fn take_proxy(now: &mut Option<String>, j: &Json) -> Taken {
    if !j.any(&[
        "proxy_type",
        "proxy_ip",
        "proxy_port",
        "proxy_auth_enabled",
        "proxy_username",
        "proxy_password",
        "proxy_hostname_lookup",
    ]) {
        return Ok(());
    }
    let had = proxy_of(now);
    let kind = j.str("proxy_type").unwrap_or_else(|| {
        if had.is_some() { "SOCKS5" } else { "None" }.to_owned()
    });
    match kind.as_str() {
        "None" | "-1" | "0" => *now = None,
        "SOCKS5" | "2" | "4" => {
            let mut p = had.clone().unwrap_or_default();
            p.host.take("proxy_ip", j)?;
            p.host = p.host.trim().to_owned();
            p.port.take("proxy_port", j)?;
            p.user.take("proxy_username", j)?;
            p.pass.take("proxy_password", j)?;
            p.names.take("proxy_hostname_lookup", j)?;
            if j.bool("proxy_auth_enabled") == Some(false) {
                p.user.clear();
                p.pass.clear();
            }
            // the same proxy stays as it is written
            if had.as_ref() != Some(&p) {
                *now = Some(p.url());
            }
        }
        _ => {
            return Err(bad(
                "BoltTorrent's proxy for downloads is SOCKS5 only (Settings → Privacy)",
            ));
        }
    }
    Ok(())
}

/// qBittorrent's "no limit" (-1) for downloads at once; the engine always has a number.
pub(super) const ANY_DOWNLOADS: u32 = 9999;

/// A fraction as it was typed: 1.1, not 1.100000023841858.
fn short(v: f32) -> f64 {
    v.to_string().parse().unwrap_or_else(|_| f64::from(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_survives_the_way_to_a_client_and_back() {
        for url in [
            "socks5h://127.0.0.1:9050",
            "socks5://proxy.lan:1080",
            "socks5h://us%3Aer:p%40s%20s%2B%25@proxy.lan:1080",
            "socks5://[::1]:1080",
        ] {
            let p = proxy_of(&Some(url.into())).unwrap();
            let back = proxy_of(&Some(p.url())).unwrap();
            assert_eq!(back, p, "{url}");
            assert_eq!(p.url(), url);
        }
        let p = proxy_of(&Some("socks5h://us%3Aer:p%40s%20s%2B%25@proxy.lan:1080".into())).unwrap();
        assert_eq!((p.user.as_str(), p.pass.as_str()), ("us:er", "p@s s+%"));
        assert!(p.names);
    }

    #[test]
    fn fractions_are_told_as_they_were_typed() {
        for v in [1.1f32, 0.1, 1.25, 2.0, 1.2345] {
            assert_eq!(short(v) as f32, v);
            assert_eq!(short(v).to_string(), v.to_string());
        }
        assert_eq!(short(1.1), 1.1);
    }

    #[test]
    fn schedule_days_round_trip() {
        for n in 0..=9 {
            assert_eq!(scheduler_days(&days_from(n)), n);
        }
    }
}
