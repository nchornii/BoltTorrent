//! The engine's types and the services' as the window has them, and back.

use super::*;
use bolttorrent_core as core;

pub(super) fn indices(files: Vec<u32>) -> Vec<usize> {
    files.into_iter().map(|i| i as usize).collect()
}

pub(super) fn log_line(line: service::LogLine) -> LogLine {
    LogLine {
        at_ms: line.at_ms,
        level: match line.level {
            "ERROR" => LogLevel::Error,
            "WARN" => LogLevel::Warn,
            "DEBUG" => LogLevel::Debug,
            "TRACE" => LogLevel::Trace,
            _ => LogLevel::Info,
        },
        target: line.target,
        text: line.text,
    }
}

/// The window's records of the last snapshot, each beside the engine's one it was made from: one
/// that is still the same is not made again. Most of a snapshot was this, twice a second.
#[derive(Default)]
pub(super) struct KeptRecords(Vec<(Arc<core::TorrentRecord>, Arc<TorrentRecord>)>);

impl KeptRecords {
    /// Of the torrent at place `i`. A list one torrent shorter makes those after it once more.
    fn of(&mut self, i: usize, t: &core::TorrentRow, content: &str) -> Arc<TorrentRecord> {
        let content = content_hint(content);
        if let Some((from, made)) = self.0.get(i)
            && Arc::ptr_eq(from, &t.record)
            && made.content == content
        {
            return made.clone();
        }
        let made = Arc::new(record(&t.record, content));
        let kept = (t.record.clone(), made.clone());
        match self.0.get_mut(i) {
            Some(place) => *place = kept,
            None => self.0.push(kept),
        }
        made
    }
}

pub(super) fn snapshot(services: &Services, s: &core::Snapshot, kept: &mut KeptRecords) -> Snapshot {
    let adapter = services.adapter_name();
    let mut out = convert_snapshot(
        s,
        services.quiet_upload_bps(),
        services.network(),
        &adapter,
        |row| services.content_hint(row),
        kept,
    );
    out.settings.schedule_now = services.schedule_now();
    (out.settings.air_port_fixed, out.settings.intake_port_fixed) = services.fixed_ports();
    out
}

pub(super) fn convert_snapshot(
    s: &core::Snapshot,
    quiet_upload_bps: u64,
    (dht, utp): (bool, bool),
    adapter: &str,
    content: impl Fn(&core::TorrentRow) -> &'static str,
    kept: &mut KeptRecords,
) -> Snapshot {
    let link = match &s.link {
        core::Link::Starting { reason } => Link::Starting {
            reason: reason.clone(),
            adapter: adapter.to_owned(),
        },
        core::Link::Waiting { reason } => Link::Waiting {
            reason: reason.clone(),
            adapter: adapter.to_owned(),
        },
        core::Link::Up { adapter, listen } => Link::Up {
            adapter: adapter.name.clone(),
            address: adapter.addresses(),
            listen_port: listen.map(|addr| addr.port()),
        },
    };
    let intake_link = match &s.intake_link {
        core::IntakeLink::Starting { reason } => IntakeLink::Starting {
            reason: reason.clone(),
        },
        core::IntakeLink::Error { reason } => IntakeLink::Error {
            reason: reason.clone(),
        },
        core::IntakeLink::Up { listen_port } => IntakeLink::Up {
            listen_port: *listen_port,
        },
    };
    let settings = &s.settings;
    let mut torrents: Vec<Torrent> = (s.torrents.iter().enumerate())
        .map(|(i, t)| torrent(t, kept.of(i, t, content(t))))
        .collect();
    kept.0.truncate(torrents.len());
    crate::views::list::queue::settle(&mut torrents);
    Snapshot {
        link,
        intake_link,
        air_reach: AirReach {
            incoming: s.air_reach.incoming,
            private_address: s.air_reach.private_address,
            up_since_unix: s.air_reach.up_since_unix,
            hours: s.air_reach.hours,
            answers_past: s.air_reach.answers_past,
        },
        intake_reach: s.intake_reach,
        torrents,
        up_bps: s.total_up_speed_bps,
        down_bps: s.total_down_speed_bps,
        notice: s.notice.clone(),
        settings: EngineSettings {
            quiet_upload_bps,
            schedule_now: None,
            air_port_fixed: None,
            intake_port_fixed: None,
            dht,
            utp,
            max_active_downloads: settings.max_active_downloads,
            default_ratio_limit: settings.default_ratio_limit,
            upload_limit_kib: settings.upload_limit_kib,
            download_limit_kib: settings.download_limit_kib,
            intake_dht: settings.intake_dht,
            intake_utp: settings.intake_utp,
            intake_lsd: settings.intake_lsd,
            intake_upnp: settings.intake_upnp,
            peer_limit_global: settings.peer_limit_global,
            peer_limit_default: settings.peer_limit_default,
            max_active_seeds: settings.max_active_seeds,
            default_seed_time_mins: settings.default_seed_time_mins,
            air_port: settings.air_port,
            intake_port: settings.intake_port,
            air_port_lost: settings.air_port_lost,
            intake_port_lost: settings.intake_port_lost,
            speed_mode: settings.speed_mode.into(),
            move_completed_to: settings
                .move_completed_to
                .as_ref()
                .map(|p| p.display().to_string()),
            categories: settings
                .categories
                .iter()
                .map(Category::from_core)
                .collect(),
            blocklist: settings.blocklist.clone(),
            blocklist_count: s.blocklist_count as u64,
            banned: settings.banned.clone(),
            intake_proxy: settings.intake_proxy.clone(),
            air_encryption: settings.air_encryption.into(),
            intake_encryption: settings.intake_encryption.into(),
            air_adapter: settings.air_adapter.clone(),
            intake_adapter: settings.intake_adapter.clone(),
            preallocate: settings.preallocate,
            incomplete_folder: settings
                .incomplete_folder
                .as_ref()
                .map(|p| p.display().to_string()),
            incomplete_ext: settings.incomplete_ext,
            incomplete_suffix: settings.incomplete_suffix.clone(),
            move_completed_files: settings.move_completed_files,
            parts_folder: settings.parts_folder.as_ref().map(|p| p.display().to_string()),
            share: settings.share.clone(),
            rules: settings.rules.clone(),
            alt: settings.alt,
            adding: settings.adding.clone(),
            behaviour: settings.behaviour.clone(),
        },
        sample: s.sample.map(|p| Sample {
            at_unix: p.at_unix,
            up: p.up,
            air_up: p.air_up,
            down: p.down,
            disk: p.disk,
        }),
        events_rev: s.events_rev,
        startup: s.startup.clone(),
        parts_gone: s.parts_gone.clone(),
        air_question: s.air_question.clone(),
    }
}

fn content_hint(content: &str) -> ContentHint {
    match content {
        "video" => ContentHint::Video,
        "audio" => ContentHint::Audio,
        "image" => ContentHint::Image,
        "archive" => ContentHint::Archive,
        "disk" => ContentHint::Disk,
        "book" => ContentHint::Book,
        "app" => ContentHint::App,
        _ => ContentHint::Other,
    }
}

fn record(t: &core::TorrentRecord, content: ContentHint) -> TorrentRecord {
    TorrentRecord {
        info_hash: t.info_hash.clone(),
        name: t.name.clone(),
        display_name: t.display_name.clone(),
        original_name: t.original_name.clone(),
        category: t.category.clone(),
        tags: t.tags.clone(),
        folder: t.folder.display().to_string(),
        root: t.root.clone(),
        content,
        copy_marks: t
            .copy_marks
            .iter()
            .map(|mark| CopyMark {
                copies: mark.copies,
                at_unix: mark.at_unix,
            })
            .collect(),
        up_hours: t.up_hours.clone(),
        final_folder: t.final_folder.as_ref().map(|p| p.display().to_string()),
        found_part: t.found_part.clone(),
        info_hash_v2: t.info_hash_v2.clone(),
    }
}

pub(super) fn torrent(t: &core::TorrentRow, record: Arc<TorrentRecord>) -> Torrent {
    use core::SeedState;
    let (state, check_fraction) = match t.state {
        SeedState::WaitingAdapter => (StateName::WaitingAdapter, None),
        SeedState::WaitingNetwork => (StateName::WaitingNetwork, None),
        SeedState::LoadWaiting => (StateName::Loading, None),
        SeedState::Checking { fraction } => (StateName::Checking, Some(fraction)),
        // Under "Checking", with no fraction yet: `Torrent::check_waits`.
        SeedState::CheckWaiting => (StateName::Checking, None),
        SeedState::Moving { fraction } => (StateName::Moving, Some(fraction)),
        SeedState::Seeding => (StateName::Seeding, None),
        SeedState::Downloading => (StateName::Downloading, None),
        SeedState::Queued => (StateName::Queued, None),
        SeedState::Paused => (StateName::Paused, None),
        SeedState::Done => (StateName::Done, None),
        SeedState::Error => (StateName::Error, None),
    };
    Torrent {
        record,
        direct: t.direct.clone(),
        error: t.error.clone(),
        total_bytes: t.total_bytes,
        selected_bytes: t.selected_bytes,
        progress_bytes: t.progress_bytes,
        uploaded_bytes: t.uploaded_bytes,
        downloaded_bytes: t.downloaded_bytes,
        eta_secs: t.eta_secs,
        seeders: t.seeders,
        leechers: t.leechers,
        peers_connected: t.peers_connected,
        added_unix: t.added_unix,
        finished: t.finished,
        finished_unix: t.finished_unix,
        queue_pos: t.queue_pos,
        ratio_limit: t.ratio_limit,
        first_copy_unix: t.first_copy_unix,
        up_limit_kib: t.up_limit_kib,
        down_limit_kib: t.down_limit_kib,
        peer_limit: t.peer_limit,
        seed_time_limit_mins: t.seed_time_limit_mins,
        seeding_secs: t.seeding_secs,
        forced: t.forced,
        super_seeding: t.super_seeding,
        web_seeds: t.web_seeds,
        auto_tmm: t.auto_tmm,
        folder_by_hand: t.folder_by_hand,
        private: t.private,
        check: t.check.clone(),
        rest: t.rest,
        file_check: t.file_check.clone(),
        availability: t.availability,
        sequential: t.sequential,
        first_last_pieces: t.first_last_pieces,
        note: t.note.clone(),
        share: t.share,
        inactive_limit_mins: t.inactive_limit_mins,
        idle_secs: t.idle_secs,
        stalled_secs: t.stalled_secs,
        running_secs: t.running_secs,
        lone_pieces: t.lone_pieces,
        share_action: t.share_action,
        share_from: t.share_from,
        limits_hit: t.limits_hit,
        asked: t.asked,
        paused_with_all: t.paused_with_all,
        kind: t.kind.into(),
        state,
        check_fraction,
        up_bps: t.up_speed_bps,
        down_bps: t.down_speed_bps,
        peers: t
            .peers
            .iter()
            .map(|p| Peer {
                progress: p.progress,
                up_bps: p.up_bps,
            })
            .collect(),
        trackers: t.trackers.clone(),
        pause_reason: t.pause_reason.map(Into::into),
    }
}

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

impl From<core::PauseReason> for PauseReason {
    fn from(value: core::PauseReason) -> Self {
        match value {
            core::PauseReason::Manual => Self::Manual,
            core::PauseReason::Queue => Self::Queue,
            core::PauseReason::Ratio => Self::Ratio,
            core::PauseReason::DiskGuard => Self::DiskGuard,
            core::PauseReason::Session => Self::Session,
        }
    }
}

impl From<core::FilePriority> for Priority {
    fn from(value: core::FilePriority) -> Self {
        match value {
            core::FilePriority::Skip => Self::Skip,
            core::FilePriority::Normal => Self::Normal,
            core::FilePriority::High => Self::High,
        }
    }
}

impl From<Priority> for core::FilePriority {
    fn from(value: Priority) -> Self {
        match value {
            Priority::Skip => Self::Skip,
            Priority::Normal => Self::Normal,
            Priority::High => Self::High,
        }
    }
}

impl From<service::AfterDone> for AfterDone {
    fn from(value: service::AfterDone) -> Self {
        match value {
            service::AfterDone::Nothing => Self::Nothing,
            service::AfterDone::Sleep => Self::Sleep,
            service::AfterDone::Shutdown => Self::Shutdown,
            service::AfterDone::Quit => Self::Quit,
        }
    }
}

impl From<AfterDone> for service::AfterDone {
    fn from(value: AfterDone) -> Self {
        match value {
            AfterDone::Nothing => Self::Nothing,
            AfterDone::Sleep => Self::Sleep,
            AfterDone::Shutdown => Self::Shutdown,
            AfterDone::Quit => Self::Quit,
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

impl From<Source> for core::Source {
    fn from(s: Source) -> Self {
        match s {
            Source::File(p) => Self::File(p.into()),
            Source::Magnet(m) => Self::Magnet(m),
            Source::Url(u) => Self::Url(u),
        }
    }
}

/// Without its row's revision (`id` 0): the journal's reading puts it in.
impl From<core::Event> for EngineEvent {
    fn from(v: core::Event) -> Self {
        Self {
            id: 0,
            at_unix: v.at_unix,
            info_hash: v.info_hash,
            name: v.name,
            text: v.text,
            kind: v.kind.into(),
            scope: v.scope.map(Into::into),
            hidden: v.hidden,
        }
    }
}

impl From<core::FileRow> for FileRow {
    fn from(v: core::FileRow) -> Self {
        Self {
            path: v.path,
            length: v.length,
            have_bytes: v.have_bytes,
            included: v.included,
            index: v.index as u32,
            priority: v.priority.into(),
            folder: v.folder.map(|p| p.display().to_string()),
            check: v.check,
            deleted: v.deleted,
            found: v.found,
        }
    }
}

impl From<core::Preview> for Preview {
    fn from(v: core::Preview) -> Self {
        Self {
            direct: v.direct,
            info_hash_v2: v.info_hash_v2,
            info_hash: v.info_hash,
            name: v.name,
            total_bytes: v.total_bytes,
            private: v.private,
            tracker_hosts: v.tracker_hosts,
            files: v
                .files
                .into_iter()
                .map(|f| PreviewFile {
                    index: f.index as u32,
                    path: f.path,
                    length: f.length,
                })
                .collect(),
            multi_file: v.multi_file,
            already: v.already.map(Into::into),
            air: v.air.map(|a| AirCheck {
                folder: a.folder.display().to_string(),
                files_total: a.files_total as u32,
                files_found: a.files_found as u32,
                missing: a.missing,
                wrong_size: a.wrong_size,
            }),
            select_only: v
                .select_only
                .map(|so| so.into_iter().map(|i| i as u32).collect()),
        }
    }
}

impl From<core::PeerDetail> for PeerDetail {
    fn from(v: core::PeerDetail) -> Self {
        // An I2P peer shows its short b32 address, the whole one in the tooltip.
        let i2p_short = core::i2p::short_b32(&v.addr);
        Self {
            addr: v.addr,
            client: v.client,
            conn_kind: v.conn_kind,
            encrypted: v.encrypted,
            state: v.state,
            progress: v.progress,
            downloaded_bytes: v.downloaded_bytes,
            uploaded_bytes: v.uploaded_bytes,
            down_bps: v.down_bps,
            up_bps: v.up_bps,
            flags: v.flags,
            relevance: v.relevance,
            files: v.files,
            contribution: v.contribution,
            country: v.country,
            host: v.host.or(i2p_short),
            reconnect_in: v.reconnect_in,
        }
    }
}

impl From<core::SessionStats> for SessionStats {
    fn from(v: core::SessionStats) -> Self {
        Self {
            uptime_secs: v.uptime_secs,
            downloaded_bytes: v.downloaded_bytes,
            uploaded_bytes: v.uploaded_bytes,
            peers_live: v.peers_live,
            peers_connecting: v.peers_connecting,
            peers_queued: v.peers_queued,
            peers_seen: v.peers_seen,
            peers_dead: v.peers_dead,
            peers_not_needed: v.peers_not_needed,
            blocked_incoming: v.blocked_incoming,
            blocked_outgoing: v.blocked_outgoing,
            tcp: v.tcp.into(),
            utp: v.utp.into(),
            dht: v.dht.map(|d| DhtStats {
                nodes: d.nodes,
                outstanding_requests: d.outstanding_requests,
                intake: d.intake,
                air: d.air,
            }),
            wasted_bytes: v.wasted_bytes,
            requests_answered: v.requests_answered,
            request_latency_ms_total: v.request_latency_ms_total,
            io_queued_jobs: v.io_queued_jobs,
            io_queued_bytes: v.io_queued_bytes,
            io_started_jobs: v.io_started_jobs,
            io_wait_us_total: v.io_wait_us_total,
            io_written_jobs: v.io_written_jobs,
            io_write_us_total: v.io_write_us_total,
            announces_in_flight: v.announces_in_flight,
            read_cache: v.read_cache,
            all_time_up: v.all_time_up,
            all_time_down: v.all_time_down,
        }
    }
}

impl From<core::ConnStat> for ConnStat {
    fn from(v: core::ConnStat) -> Self {
        Self {
            attempts: v.attempts,
            successes: v.successes,
            errors: v.errors,
        }
    }
}

impl From<core::TrackerListRow> for TrackerRow {
    fn from(v: core::TrackerListRow) -> Self {
        Self {
            id: v.id,
            url: v.url,
            tier: v.tier,
        }
    }
}

impl From<core::TorrentInfo> for TorrentInfo {
    fn from(v: core::TorrentInfo) -> Self {
        Self {
            comment: v.comment,
            created_by: v.created_by,
            creation_unix: v.creation_unix,
            pieces: v.pieces,
            private: v.private,
            piece_length: v.piece_length.into(),
            info_hash_v2: v.info_hash_v2,
        }
    }
}

impl From<core::Created> for Created {
    fn from(v: core::Created) -> Self {
        Self {
            info_hash: v.info_hash,
            name: v.name,
            total_bytes: v.total_bytes,
            pieces: v.pieces,
            piece_length: v.piece_length.into(),
            file: v.file.display().to_string(),
            info_hash_v2: v.info_hash_v2,
            seed_error: v.seed_error,
        }
    }
}

impl From<core::AdapterRow> for AdapterInfo {
    fn from(v: core::AdapterRow) -> Self {
        Self {
            name: v.name,
            description: v.description,
            up: v.up,
            default_route: v.default_route,
            vpn: v.vpn,
            air: v.air,
            ipv4: v.ipv4.map(|addr| addr.to_string()),
        }
    }
}

impl From<service::RssFeed> for RssFeed {
    fn from(v: service::RssFeed) -> Self {
        Self {
            id: v.id,
            url: v.url,
            name: v.name,
            enabled: v.enabled,
            last_unix: v.last_unix,
            error: v.error,
            items: v.items as u32,
            folder: v.folder,
            unread: v.unread as u32,
            fails: v.fails,
        }
    }
}

impl From<service::RssItem> for RssItem {
    fn from(v: service::RssItem) -> Self {
        Self {
            id: v.id,
            feed_id: v.feed_id,
            title: v.title,
            link: v.link,
            size: v.size,
            pub_unix: v.pub_unix,
            downloaded: v.downloaded,
            info_url: v.info_url,
            content_links: v.content_links,
            page_link: v.page_link,
            read: v.read,
            info_hash: v.info_hash,
        }
    }
}

impl From<service::Assoc> for Associations {
    fn from(v: service::Assoc) -> Self {
        Self {
            torrent: v.torrent,
            magnet: v.magnet,
        }
    }
}

impl From<service::Schedule> for Schedule {
    fn from(v: service::Schedule) -> Self {
        Self {
            enabled: v.enabled,
            from: v.from,
            to: v.to,
            days: v.days,
            up_kib: v.up_kib,
            down_kib: v.down_kib,
        }
    }
}

impl From<Schedule> for service::Schedule {
    fn from(v: Schedule) -> Self {
        Self {
            enabled: v.enabled,
            from: v.from,
            to: v.to,
            days: v.days,
            up_kib: v.up_kib,
            down_kib: v.down_kib,
        }
    }
}

pub(super) fn core_categories(list: Vec<Category>) -> Vec<core::Category> {
    list.iter().map(Category::to_core).collect()
}

impl From<service::AppSettings> for AppSettings {
    fn from(v: service::AppSettings) -> Self {
        Self {
            download_dir: v.download_dir,
            interface: v.interface,
            config_path: v.config_path,
            data_dir: v.data_dir,
            watch_enabled: v.watch_enabled,
            watch_dir: v.watch_dir,
            api_enabled: v.api_enabled,
            api_port: v.api_port,
            log_level: v.log_level,
            tray: v.tray,
            start_minimized: v.start_minimized,
            start_with_windows: v.start_with_windows,
            notify_done: v.notify_done,
            keep_awake: v.keep_awake,
            disk_guard: v.disk_guard,
            disk_guard_min_gb: v.disk_guard_min_gb,
            run_on_done: v.run_on_done,
            watch_dirs: v.watch_dirs,
            rss_refresh_mins: v.rss_refresh_mins,
            notify_adapter: v.notify_adapter,
            resolve_peer_countries: v.resolve_peer_countries,
            resolve_peer_hosts: v.resolve_peer_hosts,
            eta_seconds: v.eta_seconds,
            behaviour: v.behaviour,
            theme: ThemePref::parse(&v.theme).unwrap_or_default(),
            after_done: v.after_done.into(),
            schedule: v.schedule.into(),
        }
    }
}

impl From<AppSettings> for service::AppSettings {
    fn from(v: AppSettings) -> Self {
        Self {
            download_dir: v.download_dir,
            interface: v.interface,
            config_path: v.config_path,
            data_dir: v.data_dir,
            watch_enabled: v.watch_enabled,
            watch_dir: v.watch_dir,
            api_enabled: v.api_enabled,
            api_port: v.api_port,
            log_level: v.log_level,
            tray: v.tray,
            start_minimized: v.start_minimized,
            start_with_windows: v.start_with_windows,
            notify_done: v.notify_done,
            keep_awake: v.keep_awake,
            disk_guard: v.disk_guard,
            disk_guard_min_gb: v.disk_guard_min_gb,
            run_on_done: v.run_on_done,
            watch_dirs: v.watch_dirs,
            rss_refresh_mins: v.rss_refresh_mins,
            notify_adapter: v.notify_adapter,
            resolve_peer_countries: v.resolve_peer_countries,
            resolve_peer_hosts: v.resolve_peer_hosts,
            eta_seconds: v.eta_seconds,
            behaviour: v.behaviour,
            theme: v.theme.as_str().to_owned(),
            after_done: v.after_done.into(),
            schedule: v.schedule.into(),
        }
    }
}
