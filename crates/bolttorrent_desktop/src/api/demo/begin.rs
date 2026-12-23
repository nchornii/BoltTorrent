//! What the demo begins with: the state of the engine for each scenario, half an hour and a year behind it.

use super::*;

/// A slow random walk with a couple of waves: looks like a real day of seeding.
fn smooth(r: &mut Rng, n: usize, scale: f64, phase: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(n);
    let mut v = 0.6;
    for i in 0..n {
        v += (r.next() - 0.5) * 0.05;
        v = f64::clamp(v, 0.45, 1.05);
        let x = i as f64;
        let wave = 0.75 + 0.25 * (x / 180.0 + phase).sin() + 0.12 * (x / 37.0 + phase * 2.0).sin();
        let burst = if r.next() < 0.004 { 0.6 } else { 0.0 };
        out.push((scale * (v * wave + burst) * (0.92 + r.next() * 0.16)).max(0.0));
    }
    out
}

/// `sum || 1` of the mock: a divisor that is never zero.
pub(super) fn or_one(s: f64) -> f64 {
    if s == 0.0 { 1.0 } else { s }
}

/// `encodeURIComponent`.
pub(super) fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(super) const LOGS: [(LogLevel, &str, &str); 5] = [
    (
        LogLevel::Debug,
        "librqbit::peer_connection",
        "203.0.113.7:51413: handshake ok, client qBittorrent 5.0.3",
    ),
    (
        LogLevel::Info,
        "librqbit::torrent_state",
        "Arch Linux 2026.12.01: piece 412 verified",
    ),
    (
        LogLevel::Debug,
        "tracker_comms",
        "announce tracker.opentrackr.org: event=none, left=0",
    ),
    (
        LogLevel::Warn,
        "librqbit::peer_connection",
        "198.51.100.3:6881: connection reset by peer",
    ),
    (
        LogLevel::Info,
        "bolttorrent_core::engine",
        "queue: a slot is free, starting Fedora Workstation 43 Live",
    ),
];

/// A made-up day's traffic by hour over its first `hours` hours: seeding all day with the
/// evening busiest (weekends from noon), downloads mostly at night and in the evening. The
/// hours add up to `up` and `down` exactly.
fn demo_hours(
    r: &mut Rng,
    up: u64,
    down: u64,
    weekend: bool,
    hours: usize,
) -> bolttorrent_core::DayHours {
    let up_weight = |h: usize| match h {
        0..=1 => 0.9,
        2..=6 => 0.45,
        7..=11 => {
            if weekend {
                0.9
            } else {
                0.6
            }
        }
        12..=17 => {
            if weekend {
                1.5
            } else {
                0.85
            }
        }
        18..=19 => 1.5,
        20..=22 => 2.3,
        _ => 1.6,
    };
    let down_weight = |h: usize| match h {
        1..=5 => 2.4,
        19..=23 => 1.1,
        _ => 0.25,
    };
    let mut spread = |total: u64, weight: &dyn Fn(usize) -> f64| {
        let shares: Vec<f64> = (0..hours.clamp(1, 24))
            .map(|h| weight(h) * (0.7 + r.next() * 0.6))
            .collect();
        let sum: f64 = shares.iter().sum();
        let mut row = [0u64; 24];
        let mut given = 0;
        for (h, share) in shares.iter().enumerate() {
            row[h] = (total as f64 * share / sum) as u64;
            given += row[h];
        }
        row[shares.len() - 1] += total - given;
        row
    };
    bolttorrent_core::DayHours {
        up: spread(up, &up_weight),
        down: spread(down, &down_weight),
    }
}

impl State {
    pub(super) fn new(opts: DemoOptions, tx: async_channel::Sender<BackendEvent>) -> Self {
        let scenario = opts.scenario;
        let mut st = Self::blank(opts, tx);
        st.begin_torrents();
        st.begin_half_hour();
        if !scenario.empty() {
            st.begin_journal();
        }
        st.begin_year();
        st.begin_log();
        if scenario == Scenario::Unwell {
            st.make_unwell();
        }
        st.make_trend();
        if scenario == Scenario::Full {
            full::set(&mut st);
        }
        st
    }

    /// The engine before anything happened: the settings of each scenario, and no torrents.
    fn blank(opts: DemoOptions, tx: async_channel::Sender<BackendEvent>) -> Self {
        let now = unix_now();
        let stands = opts.update.unwrap_or("fresh");
        let mut st = State {
            #[cfg(test)]
            quiet: false,
            #[cfg(test)]
            refuse: None,
            #[cfg(test)]
            settings_file: Vec::new(),
            qb_at: None,
            qb_imported: false,
            r: Rng::new(20261207),
            hash_n: 0,
            now,
            started: now,
            torrents: Vec::new(),
            kept: Vec::new(),
            link: Link::Up {
                adapter: "TorrentVPN".into(),
                address: "10.8.0.6".into(),
                listen_port: Some(51413),
            },
            intake_link: IntakeLink::Up {
                listen_port: Some(6881),
            },
            hist: HistF {
                end_unix: now,
                up: Vec::new(),
                air_up: Vec::new(),
                down: Vec::new(),
                disk: Vec::new(),
            },
            trend: Default::default(),
            given: Default::default(),
            disks: Default::default(),
            log: Vec::new(),
            events_rev: 1,
            parts_gone: None,
            air_question: None,
            days: Vec::new(),
            settings: EngineSettings {
                max_active_downloads: 3,
                default_ratio_limit: Some(2.0),
                speed_mode: SpeedMode::Full,
                quiet_upload_bps: 256 * 1024,
                schedule_now: None,
                air_port_fixed: None,
                intake_port_fixed: None,
                upload_limit_kib: None,
                download_limit_kib: None,
                dht: false,
                utp: false,
                intake_dht: true,
                intake_utp: false,
                intake_lsd: true,
                intake_upnp: true,
                peer_limit_global: None,
                peer_limit_default: Some(128),
                max_active_seeds: None,
                default_seed_time_mins: None,
                move_completed_to: None,
                categories: vec![
                    Category::new("Linux", Some("D:\\Downloads\\Linux".into())),
                    Category {
                        rules: limits::demo_video_rules(),
                        ..Category::new(crate::i18n::L("Video", "Видео"), Some("E:\\Video".into()))
                    },
                ],
                blocklist: None,
                blocklist_count: 0,
                banned: Vec::new(),
                intake_proxy: None,
                air_encryption: Encryption::Prefer,
                intake_encryption: Encryption::Prefer,
                air_port: Some(51413),
                intake_port: Some(6881),
                air_port_lost: None,
                intake_port_lost: None,
                air_adapter: None,
                intake_adapter: None,
                preallocate: true,
                incomplete_folder: Some("D:\\Downloads\\Incomplete".into()),
                incomplete_ext: true,
                incomplete_suffix: ".!qB".into(),
                move_completed_files: false,
                parts_folder: None,
                share: ShareSettings::default(),
                rules: PeerRules::default(),
                alt: AltSpeed::default(),
                // A list of excluded names, so the add dialog shows a file skipped by them.
                adding: AddingSettings {
                    excluded_names: vec!["*.txt".into(), "Thumbs.db".into()],
                    save_path: Some(DL.into()),
                    ..AddingSettings::default()
                },
                behaviour: Default::default(),
            },
            app: AppSettings {
                theme: opts.theme,
                after_done: AfterDone::Nothing,
                download_dir: DL.into(),
                interface: "TorrentVPN".into(),
                config_path: "C:\\Users\\you\\AppData\\Roaming\\bolttorrent\\config.toml".into(),
                data_dir: "C:\\Users\\you\\AppData\\Roaming\\bolttorrent".into(),
                watch_enabled: false,
                watch_dir: "D:\\Torrents\\New".into(),
                api_enabled: false,
                api_port: 3030,
                log_level: "info".into(),
                tray: false,
                start_minimized: false,
                start_with_windows: false,
                notify_done: true,
                keep_awake: true,
                disk_guard: true,
                disk_guard_min_gb: bolttorrent_services::DEFAULT_DISK_GUARD_MIN_GB,
                run_on_done: None,
                watch_dirs: Vec::new(),
                schedule: Schedule {
                    enabled: false,
                    from: "09:00".into(),
                    to: "18:00".into(),
                    days: vec![1, 2, 3, 4, 5],
                    up_kib: Some(512),
                    down_kib: None,
                },
                rss_refresh_mins: 30,
                notify_adapter: true,
                // On in the demo so the peer tables show what the settings add.
                resolve_peer_countries: true,
                resolve_peer_hosts: true,
                eta_seconds: false,
                // The log file on in the demo, so Settings → Log shows its options.
                behaviour: crate::api::WindowBehaviour {
                    log_file: bolttorrent_services::log_file::LogFileSettings {
                        enabled: true,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            },
            sess_up: 6.2 * GB,
            sess_down: 9.8 * GB,
            log_lines: Vec::new(),
            creating: None,
            create_cancelled: false,
            lost_since: None,
            previews: HashMap::new(),
            prio: HashMap::new(),
            extra_trackers: HashMap::new(),
            gone_trackers: HashMap::new(),
            journal: journal::DemoJournal::default(),
            assoc: Associations {
                torrent: false,
                magnet: false,
            },
            feeds: vec![
                RssFeed {
                    id: "f1".into(),
                    url: "https://distrowatch.com/news/torrents.xml".into(),
                    name: "DistroWatch torrents".into(),
                    enabled: true,
                    last_unix: None,
                    error: None,
                    items: 0,
                    folder: "Linux".into(),
                    unread: 0,
                    fails: 0,
                },
                RssFeed {
                    id: "f2".into(),
                    url: "https://archive.org/services/collection-rss.php?collection=opensource_movies".into(),
                    name: "Internet Archive films".into(),
                    enabled: true,
                    last_unix: None,
                    error: None,
                    items: 0,
                    folder: "Films".into(),
                    unread: 0,
                    fails: 0,
                },
                RssFeed {
                    id: "f3".into(),
                    url: "https://showrss.example/user/12345.rss".into(),
                    name: "Open Movie series".into(),
                    enabled: true,
                    last_unix: None,
                    error: None,
                    items: 0,
                    folder: "Films\\Series".into(),
                    unread: 0,
                    fails: 0,
                },
                RssFeed {
                    id: "f4".into(),
                    url: "https://tracker.example/rss/new".into(),
                    name: "Tracker news".into(),
                    enabled: true,
                    last_unix: None,
                    error: Some("could not connect to the server (connection refused)".into()),
                    items: 0,
                    folder: String::new(),
                    unread: 0,
                    fails: 3,
                },
            ],
            rss_list: Vec::new(),
            #[cfg(test)]
            looked_for: 0,
            looked: None,
            rules: vec![
                RssRule {
                    id: "r1".into(),
                    name: "Fedora releases".into(),
                    enabled: true,
                    feeds: vec!["f1".into()],
                    must_contain: "fedora".into(),
                    must_not_contain: "beta|rc".into(),
                    category: Some("Linux".into()),
                    syntax: 1,
                    ..Default::default()
                },
                RssRule {
                    id: "r2".into(),
                    name: "Open Movie series, season 1".into(),
                    enabled: true,
                    feeds: vec!["f3".into()],
                    must_contain: "open movie 1080p".into(),
                    must_not_contain: "x265|hevc".into(),
                    episode_filter: "1x1-;".into(),
                    smart_filter: true,
                    previously_matched: vec!["1x1".into(), "1x2".into()],
                    ignore_days: 0,
                    last_match: Some(now - 3 * 86_400),
                    tags: vec!["series".into(), "hd".into()],
                    content_layout: Some(ContentLayout::Subfolder),
                    syntax: 1,
                    ..Default::default()
                },
            ],
            idx: vec![Indexer {
                name: "Jackett".into(),
                url: "http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab".into(),
                api_key: String::new(),
                enabled: true,
            }],
            tx,
            opts,
            rss_options: RssOptions::default(),
            rss_folders: vec!["Linux".into(), "Films".into(), "Films\\Series".into()],
            alerts: Alerts {
                added: true,
                io_errors: true,
                run_on_added: Some("\"C:\\Tools\\added.cmd\" \"%N\" \"%L\" \"%G\"".into()),
                mail: Mail {
                    enabled: true,
                    from: "bolttorrent@example.org".into(),
                    to: "me@example.org, family@example.org".into(),
                    server: "smtp.example.org".into(),
                    security: MailSecurity::StartTls,
                    auth: true,
                    username: "me@example.org".into(),
                    password: Some(String::new()),
                },
                ..Default::default()
            },
            paused_sessions: Vec::new(),
            update: update::view(stands, now),
        };
        // One that was found and not downloaded waits for the person.
        if stands == "found" {
            st.app.behaviour.updates = crate::api::UpdateMode::Ask;
        }
        st
    }

    /// The torrents of the scenario, each in the state it wants to show.
    fn begin_torrents(&mut self) {
        let (now, scenario) = (self.now, self.opts.scenario);
        if !scenario.empty() {
            let list = match scenario {
                Scenario::Few => few(),
                Scenario::Queue => queue::seeds(),
                Scenario::Miles => miles::seeds(),
                Scenario::Full => full::seeds(),
                Scenario::Checks => checks::seeds(),
                Scenario::Stops => stop_states::seeds(),
                Scenario::Slow => slow::seeds(),
                Scenario::Chosen => check_files::seeds(),
                _ => seeds(),
            };
            for s in list {
                let t = make_torrent(&mut self.r, &mut self.hash_n, &s, now);
                if !matches!(scenario, Scenario::Plain | Scenario::Unreached | Scenario::Waking)
                    || t.t.kind == Kind::Intake
                {
                    self.torrents.push(t);
                }
            }
        }
        match scenario {
            Scenario::Lost => {
                self.link = Link::Waiting {
                    reason: NO_ADAPTER.into(),
                    adapter: DEMO_ADAPTER.into(),
                };
                self.lost_since = Some(now - 95);
            }
            Scenario::Starting => {
                self.link = Link::Starting {
                    reason: "Starting session…".into(),
                    adapter: DEMO_ADAPTER.into(),
                };
            }
            Scenario::Loading => {
                // The later half of the downloads is not in the session yet.
                let intake: Vec<usize> = (0..self.torrents.len())
                    .filter(|&i| self.torrents[i].t.kind == Kind::Intake)
                    .collect();
                for &i in &intake[intake.len() / 2..] {
                    let t = &mut self.torrents[i];
                    t.t.state = StateName::Loading;
                    (t.t.up_bps, t.t.down_bps, t.up_base, t.down_base) = (0, 0, 0.0, 0.0);
                }
            }
            // Never there: no loss to tell of.
            Scenario::NoAdapter
            | Scenario::Plain
            | Scenario::Unreached
            | Scenario::Waking
            | Scenario::Slow => {
                self.link = Link::Waiting {
                    reason: NO_ADAPTER.into(),
                    adapter: DEMO_ADAPTER.into(),
                };
            }
            _ => {}
        }
        // None of the downloads is in the session yet; `tick` brings them in.
        if scenario == Scenario::Waking {
            for t in &mut self.torrents {
                t.t.state = StateName::Loading;
                (t.t.up_bps, t.t.down_bps) = (0, 0);
            }
        }

        if scenario == Scenario::Troubles {
            troubles::set(self);
        }
        if scenario == Scenario::Unreached {
            unreached::set(self);
        }
        if scenario == Scenario::Queue {
            queue::set(self);
        }
        if scenario == Scenario::Many {
            queue::many(self);
        }
        if scenario == Scenario::Checks {
            checks::set(self);
        }
        if scenario == Scenario::Trackers {
            tracker_states::set(self);
        }
        if scenario == Scenario::Stops {
            stop_states::set(self);
        }
        if scenario == Scenario::Slow {
            slow::set(self);
        }
        if scenario == Scenario::Chosen {
            check_files::set(self);
        }
        if scenario == Scenario::Links {
            links::set(self);
        }
        if scenario == Scenario::Found {
            let many = |t: &MockTorrent| {
                t.t.kind == Kind::Intake && t.files.iter().filter(|f| f.length > 0).count() > 2
            };
            if let Some(t) = self.torrents.iter_mut().find(|t| many(t)) {
                let look = found_look(t, &format!("D:\\Video\\{}", t.t.name));
                found_in(t, &look);
                (t.t.up_bps, t.t.down_bps, t.up_base, t.down_base) = (0, 0, 0.0, 0.0);
            }
            // A complete one whose files are not found: nothing is downloaded before a word.
            let gone = |t: &MockTorrent| t.t.kind == Kind::Intake && t.t.finished;
            if let Some(t) = self.torrents.iter_mut().find(|t| gone(t)) {
                t.t.state = StateName::Error;
                t.t.error = Some(format!(
                    "The files are not in {}. Put them back and check again, choose the folder \
                     they are in, or download them again",
                    t.t.folder
                ));
                (t.t.up_bps, t.t.down_bps, t.up_base, t.down_base) = (0, 0, 0.0, 0.0);
            }
        }
    }

    /// The speed of the last half hour, second by second, and each torrent's part of it.
    fn begin_half_hour(&mut self) {
        let (now, scenario) = (self.now, self.opts.scenario);
        // 30 minutes of history, with the adapter gone for 40 seconds 14 minutes ago. The
        // made-up past ends where the live numbers start, so the graph has no jump at "now".
        let running =
            |t: &MockTorrent| matches!(t.t.state, StateName::Seeding | StateName::Downloading);
        let up_now: f64 = self
            .torrents
            .iter()
            .map(|t| if running(t) { t.up_base } else { 0.0 })
            .sum();
        let down_now: f64 = self
            .torrents
            .iter()
            .map(|t| {
                if t.t.state == StateName::Downloading {
                    t.down_base
                } else {
                    0.0
                }
            })
            .sum();
        let fit = |a: Vec<f64>, target: f64| -> Vec<f64> {
            let tail = a[a.len() - 90..].iter().sum::<f64>() / 90.0;
            let tail = if tail == 0.0 { 1.0 } else { tail };
            a.into_iter().map(|v| v * target / tail).collect()
        };
        let mut up = fit(smooth(&mut self.r, SPAN, MB, 0.4), up_now);
        let down_raw: Vec<f64> = smooth(&mut self.r, SPAN, MB, 2.1)
            .into_iter()
            .enumerate()
            .map(|(i, v)| if i < 260 { v * 0.2 } else { v })
            .collect();
        let down = fit(down_raw, down_now);
        let lost_at = SPAN - 840;
        for v in &mut up[lost_at..lost_at + 40] {
            *v *= 0.08;
        }
        for (j, v) in up[lost_at + 40..lost_at + 70].iter_mut().enumerate() {
            *v *= 0.08 + (0.92 * j as f64) / 30.0;
        }
        if scenario == Scenario::Lost {
            for v in &mut up[SPAN - 95..] {
                *v *= 0.08;
            }
        }
        let mut disk = Vec::with_capacity(SPAN);
        for i in 0..SPAN {
            disk.push(if i < 3 {
                0.0
            } else {
                down[i - 3] * (0.9 + self.r.next() * 0.15)
            });
        }

        // Per torrent: shares of the total that follow their speeds.
        let up_sum = or_one(self.torrents.iter().map(|t| t.up_base).sum());
        let down_sum = or_one(self.torrents.iter().map(|t| t.down_base).sum());
        for t in self.torrents.iter_mut().take(queue::TOLD) {
            t.hist.up = up.iter().map(|v| v * t.up_base / up_sum).collect();
            t.hist.down = down.iter().map(|v| v * t.down_base / down_sum).collect();
            t.hist.peers = vec![t.t.peers_connected; up.len()];
        }
        // Air's part: what its torrents gave, nothing while the adapter was gone.
        let mut air_up: Vec<f64> = (0..SPAN)
            .map(|i| {
                self.torrents
                    .iter()
                    .filter(|t| t.t.kind == Kind::Air)
                    .map(|t| t.hist.up.get(i).copied().unwrap_or(up[i] * t.up_base / up_sum))
                    .sum()
            })
            .collect();
        air_up[lost_at..lost_at + 40].fill(0.0);
        if scenario == Scenario::Lost {
            air_up[SPAN - 95..].fill(0.0);
        }
        self.hist = HistF {
            end_unix: now,
            up,
            air_up,
            down,
            disk,
        };
    }

    /// What the engine wrote down before the window opened.
    fn begin_journal(&mut self) {
        let (now, scenario) = (self.now, self.opts.scenario);
        let find = |st: &State, prefix: &str| {
            st.torrents
                .iter()
                .find(|t| t.t.name.starts_with(prefix))
                .map(|t| (t.t.info_hash.clone(), t.t.name.clone(), t.t.kind))
        };
        let ev = |st: &mut State,
                  ago: u64,
                  kind: EventKind,
                  text: &str,
                  t: Option<(String, String, Kind)>| {
            let scope = t.as_ref().map(|t| t.2).unwrap_or(Kind::Air);
            let (info_hash, name) = match t {
                Some((h, n, _)) => (Some(h), Some(n)),
                None => (None, None),
            };
            st.events_rev += 1;
            st.log.push(EngineEvent {
                id: st.events_rev,
                at_unix: now - ago,
                kind,
                info_hash,
                name,
                text: text.to_owned(),
                scope: Some(scope),
                hidden: false,
            });
        };
        let t = find(self, "Debian");
        ev(
            self,
            1650,
            EventKind::FirstCopy,
            "Uploaded one full copy",
            t,
        );
        ev(self, 840, EventKind::AdapterLost, NO_ADAPTER, None);
        ev(
            self,
            800,
            EventKind::AdapterBack,
            "Adapter available again",
            None,
        );
        ev(self, 799, EventKind::PortFallback, PORT_MOVED, None);
        // The torrent in error said so when its files were checked (the chart's ✕).
        let t = find(self, "Shareware");
        ev(self, 1080, EventKind::TorrentError, FILES_GONE, t);
        let t = find(self, "MIT");
        ev(
            self,
            420,
            EventKind::TrackerError,
            "bt.example.org · tracker timed out after 20 s",
            t,
        );
        let t = find(self, "Godot");
        ev(
            self,
            300,
            EventKind::DownloadDone,
            "Download complete",
            t,
        );
        let t = find(self, "Big Buck");
        ev(
            self,
            120,
            EventKind::RatioReached,
            "Ratio limit reached",
            t,
        );
        let t = find(self, "Live recordings");
        ev(self, 40, EventKind::CheckDone, "File check complete", t);
        // Copy milestones and spells of uploading, for the details' journal.
        let t = find(self, "Blender");
        ev(self, 86400 * 9 + 3000, EventKind::Copies, "2", t.clone());
        let spell = |bytes: f64, secs: u64, peers: u32| {
            UploadSpell {
                bytes: bytes as u64,
                secs,
                peers,
            }
            .text()
        };
        ev(
            self,
            86400 + 5400,
            EventKind::Upload,
            &spell(41.0 * GB, 6 * 3600 + 1320, 9),
            t.clone(),
        );
        ev(
            self,
            86400 * 2 + 600,
            EventKind::Upload,
            &spell(18.6 * GB, 3 * 3600 + 600, 6),
            t,
        );
        let t = find(self, "Ubuntu");
        ev(
            self,
            86400 * 4 + 7200,
            EventKind::Copies,
            "10",
            t.clone(),
        );
        ev(
            self,
            3 * 3600,
            EventKind::Upload,
            &spell(2.4 * GB, 2 * 3600 + 900, 4),
            t,
        );
        // For the marks of the longer charts: the downloads that finished days ago, and one
        // long loss of the adapter.
        for (name, ago) in [("Sintel", 3600 * 20), ("Big Buck", 3600 * 70)] {
            let t = find(self, name);
            ev(self, ago, EventKind::DownloadDone, "Download complete", t);
        }
        const LONG_AGO: u64 = 86400 * 5 + 7000;
        ev(self, LONG_AGO, EventKind::AdapterLost, NO_ADAPTER, None);
        ev(self, LONG_AGO - 1500, EventKind::AdapterBack, "Adapter available again", None);
        let t = find(self, "Moby");
        ev(
            self,
            1320,
            EventKind::Upload,
            &spell(37.0 * MB, 240, 1),
            t,
        );
        let t = find(self, "Debian");
        ev(
            self,
            86400 + 600,
            EventKind::Upload,
            &spell(3.1 * GB, 4 * 3600, 3),
            t,
        );
        if scenario == Scenario::Lost {
            ev(self, 95, EventKind::AdapterLost, NO_ADAPTER, None);
        }
        if matches!(
            scenario,
            Scenario::Plain | Scenario::Unreached | Scenario::Waking | Scenario::Slow
        ) {
            self.log.retain(|e| e.scope != Some(Kind::Air));
        }
        if scenario == Scenario::Miles {
            miles::set(self);
        }
        self.log.sort_by_key(|e| std::cmp::Reverse(e.at_unix));
    }

    /// A year of days for Statistics.
    fn begin_year(&mut self) {
        let scenario = self.opts.scenario;
        // The last 365 days, with exactly 23 consecutive upload days in the demo. The details
        // (Air's part, the hours, the peers) have a generator of their own, so the totals stay
        // what they were before the details came.
        let local_now = crate::clock::local();
        let today = local_now.date_naive();
        let mut daily_rng = Rng::new(17);
        let mut detail_rng = Rng::new(29);
        let first = match scenario {
            Scenario::FirstDay => 0,
            Scenario::Young => 11,
            // No history: the engine has noted today, and nothing moved yet.
            _ if scenario.empty() => 0,
            _ => 364,
        };
        for d in (0..=first).rev() {
            let date = today - chrono::Days::new(d);
            let wd = date.weekday().num_days_from_sunday();
            let weekend = wd == 0 || wd == 6;
            let varied = daily_rng.next();
            let off = scenario.empty()
                || (d >= 23 && d != 25 && ((d - 23).is_multiple_of(28) || varied < 0.15));
            let up = if off {
                0.
            } else if d == 0 {
                18.4
            } else if d == 25 {
                36.
            } else {
                (if weekend { 8. } else { 5. }) * (0.25 + varied * 1.5)
            };
            let down = if d == 0 && !off {
                18.7
            } else {
                up * (0.08 + daily_rng.next() * 0.30)
            };
            // Who only downloads has films on some days and nothing on others.
            let down = match (scenario, d) {
                (Scenario::Plain | Scenario::Waking | Scenario::Full, 1..=6) => {
                    [4.2, 11.6, 0., 26.3, 14.8, 1.9][d as usize - 1]
                }
                _ => down,
            };
            let peak = (!off)
                .then_some(date.and_hms_opt(if d == 0 { 0 } else { 21 }, 40, 0))
                .flatten()
                .and_then(|time| chrono::Local.from_local_datetime(&time).earliest())
                .map(|time| DayPeak {
                    bytes_per_sec: (if d == 7 { 18.3 } else { 3. + varied * 12. } * MB) as u64,
                    at_unix: (time.timestamp() as u64).min(self.now),
                    kind: if d == 7 || !d.is_multiple_of(3) {
                        Kind::Air
                    } else {
                        Kind::Intake
                    },
                });
            let (up, down) = ((up * GB) as u64, (down * GB) as u64);
            let hours_so_far = if d == 0 {
                chrono::Timelike::hour(&local_now) as usize + 1
            } else {
                24
            };
            let moved = up > 0 || down > 0;
            self.days.push(DayTotal {
                date: date.format("%Y-%m-%d").to_string(),
                up,
                down,
                peak,
                air: moved.then(|| bolttorrent_core::UpDown {
                    up: (up as f64 * (0.52 + detail_rng.next() * 0.3)) as u64,
                    down: 0,
                }),
                hours: moved.then(|| demo_hours(&mut detail_rng, up, down, weekend, hours_so_far)),
                peers_max: if !moved {
                    0
                } else if d == 5 {
                    187
                } else {
                    (24. + varied * 70. + detail_rng.next() * 30. + if weekend { 25. } else { 0. })
                        as u32
                },
            });
        }
    }

    /// The first lines of the technical log.
    fn begin_log(&mut self) {
        let t0 = unix_ms().saturating_sub(60_000);
        let dos = format!("Shareware games: {FILES_GONE}");
        let lines = [
            (
                LogLevel::Info,
                "bolttorrent_desktop",
                concat!(
                    "BoltTorrent ",
                    env!("CARGO_PKG_VERSION"),
                    ", data in C:\\Users\\you\\AppData\\Roaming\\bolttorrent"
                ),
            ),
            (
                LogLevel::Info,
                "bolttorrent_core::engine",
                "TorrentVPN adapter found: 10.8.0.6",
            ),
            (
                LogLevel::Info,
                "librqbit::session",
                "listening on 10.8.0.6:51413 (TCP)",
            ),
            (
                LogLevel::Warn,
                "bolttorrent_core::engine",
                "Air port 51413 is unavailable: Only one usage of each socket address \
                 (protocol/network address/port) is normally permitted. (os error 10048)",
            ),
            (
                LogLevel::Info,
                "librqbit::torrent_state",
                "Blender Open Movies 4K: fastresume check, 0 pieces to recheck",
            ),
            (
                LogLevel::Info,
                "tracker_comms",
                "tracker.opentrackr.org: 53 seeders, 2 leechers, next announce in 30 min",
            ),
            (
                LogLevel::Warn,
                "tracker_comms",
                "bt.example.org: tracker timed out after 20 s",
            ),
            (
                LogLevel::Info,
                "librqbit::session",
                "Banned peer 192.0.2.4: incoming connection refused",
            ),
            (
                LogLevel::Info,
                "librqbit::torrent_state::live",
                "Banned peer 198.51.100.17: not connecting to it",
            ),
            (LogLevel::Error, "bolttorrent_core::engine", &dos),
        ];
        for (i, (level, target, text)) in lines.into_iter().enumerate() {
            self.log_lines.push(LogLine {
                at_ms: t0 + i as u64 * 3500,
                level,
                target: target.into(),
                text: text.into(),
            });
        }
    }
}
