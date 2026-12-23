//! The torrents of the demo: their names, sizes, trackers, peers and files, made up the same way each time.

use super::*;

/// mulberry32, exactly as mock.ts has it (32-bit wrapping arithmetic of `Math.imul`).
pub(super) struct Rng(u32);

pub(super) struct MockFile {
    pub(super) path: Vec<String>,
    pub(super) length: u64,
}

pub(super) struct MockTorrent {
    pub(super) t: Torrent,
    pub(super) files: Vec<MockFile>,
    pub(super) only: Option<HashSet<u32>>,
    /// Target speeds the live values drift around.
    pub(super) up_base: f64,
    pub(super) down_base: f64,
    pub(super) pieces: u32,
    pub(super) hist: Hist,
    /// Issue #9: its check of the files is a quick one (a few pieces against the saved progress).
    pub(super) quick: bool,
    /// Its check was paused when it had read this share of the files.
    pub(super) cut: Option<f64>,
    /// Issue #34: its files that are not chosen, on the disk or deleted.
    pub(super) dropped: drop_files::Dropped,
    /// Issue #42: the check of chosen files of it, and what such checks found.
    pub(super) chosen: check_files::Chosen,
}

impl Clone for MockTorrent {
    fn clone(&self) -> Self {
        MockTorrent {
            t: self.t.clone(),
            files: self
                .files
                .iter()
                .map(|f| MockFile {
                    path: f.path.clone(),
                    length: f.length,
                })
                .collect(),
            only: self.only.clone(),
            up_base: self.up_base,
            down_base: self.down_base,
            pieces: self.pieces,
            hist: Hist {
                up: self.hist.up.clone(),
                down: self.hist.down.clone(),
                peers: self.hist.peers.clone(),
            },
            quick: self.quick,
            cut: self.cut,
            dropped: self.dropped.clone(),
            chosen: self.chosen.clone(),
        }
    }
}

const HOSTS_PUBLIC: [&str; 3] = [
    "tracker.opentrackr.org",
    "open.stealth.si",
    "tracker.torrent.eu.org",
];

// A private tracker of the demo; example.org, so no real site is named in pictures.
const HOSTS_PRIVATE: [&str; 3] = ["bt.example.org", "bt2.example.org", "retracker.local"];

fn trackers_for(r: &mut Rng, private: bool, n: usize, broken: bool) -> Vec<Tracker> {
    let hosts = if private { HOSTS_PRIVATE } else { HOSTS_PUBLIC };
    hosts[..n]
        .iter()
        .enumerate()
        .map(|(i, &host)| {
            if host == "retracker.local" || (broken && i == 0) {
                Tracker {
                    host: host.to_owned(),
                    seeders: None,
                    leechers: None,
                    last_ok_secs: None,
                    next_announce_secs: Some((900.0 - r.below(600.0)) as u64),
                    error: Some(if host == "retracker.local" {
                        // Normal outside the ISP's network.
                        "error looking up hostname retracker.local: No such host is known. \
                         (os error 11001)"
                            .to_owned()
                    } else {
                        "tracker timed out after 20 s".to_owned()
                    }),
                    contacted: true,
                    updating: false,
                    warning: None,
                    sent_peers: None,
                }
            } else {
                let seeders = 4.0 + r.below(60.0);
                let leechers = r.below(18.0);
                let last_ok = r.below(1500.0);
                let next = 60.0 + r.below(1700.0);
                Tracker {
                    host: host.to_owned(),
                    seeders: Some(seeders as u32),
                    leechers: Some(leechers as u32),
                    last_ok_secs: Some(last_ok as u64),
                    next_announce_secs: Some(next as u64),
                    error: None,
                    contacted: true,
                    updating: false,
                    // A tracker that answers with a warning (the tracker filter's "Warning").
                    warning: (host == "bt2.example.org")
                        .then(|| "Please update your client to the latest version".to_owned()),
                    sent_peers: Some((seeders + leechers) as u32),
                }
            }
        })
        .collect()
}

pub(super) fn peers_for(r: &mut Rng, n: u32, up_total: f64) -> Vec<Peer> {
    let mut out = Vec::with_capacity(n as usize);
    let mut left = up_total;
    for i in 0..n {
        let share = if i == n - 1 {
            left
        } else {
            (left * (0.3 + r.next() * 0.4)).floor()
        };
        left -= share;
        out.push(Peer {
            progress: Some((r.next() * 0.95).min(0.99) as f32),
            up_bps: share.max(0.0) as u64,
        });
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.up_bps));
    out
}

fn files_for(r: &mut Rng, name: &str, total: f64, content: ContentHint) -> Vec<MockFile> {
    let ext = match content {
        ContentHint::Video => "mkv",
        ContentHint::Audio => "flac",
        ContentHint::Image => "cr3",
        ContentHint::Disk => "iso",
        ContentHint::Book => "pdf",
        _ => "zip",
    };
    if content == ContentHint::Disk && total < 7.0 * GB {
        let file = format!(
            "{}.iso",
            name.split_whitespace()
                .collect::<Vec<_>>()
                .join("-")
                .to_lowercase()
        );
        return vec![MockFile {
            path: vec![file],
            length: total as u64,
        }];
    }
    let n = match content {
        ContentHint::Image => 24,
        ContentHint::Audio => 14,
        _ => 8,
    };
    let mut files = Vec::with_capacity(n + 1);
    let mut left = total;
    for i in 0..n {
        let len = if i == n - 1 {
            left
        } else {
            ((total / n as f64) * (0.6 + r.next() * 0.8)).floor()
        };
        left -= len;
        let dir = match content {
            ContentHint::Image => (2019 + (i % 5)).to_string(),
            ContentHint::Audio => format!("CD{}", 1 + (i % 2)),
            _ => String::new(),
        };
        let file = format!("{:02} — part {}.{ext}", i + 1, i + 1);
        let path = if dir.is_empty() {
            vec![name.to_owned(), file]
        } else {
            vec![name.to_owned(), dir, file]
        };
        files.push(MockFile {
            path,
            length: len.max(1.0) as u64,
        });
    }
    files.push(MockFile {
        path: vec![name.to_owned(), "readme.txt".to_owned()],
        length: 2400,
    });
    files
}

pub(super) fn make_hash(r: &mut Rng, n: &mut u32) -> String {
    *n += 1;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let h: String = (0..40)
        .map(|_| HEX[r.below(16.0) as usize] as char)
        .collect();
    format!("{}{:02}", &h[..38], n)
}

pub(super) fn contains_any(s: &str, words: &[&str]) -> bool {
    let s = s.to_lowercase();
    words.iter().any(|w| s.contains(w))
}

pub(super) struct Seed {
    pub(super) name: &'static str,
    pub(super) kind: Kind,
    pub(super) size: f64,
    pub(super) content: ContentHint,
    pub(super) private: bool,
    /// Air: copies given away; intake: share downloaded.
    pub(super) amount: f64,
    pub(super) up: Option<f64>,
    pub(super) down: Option<f64>,
    pub(super) state: Option<StateName>,
    pub(super) ratio: Option<f32>,
    pub(super) queue: Option<u32>,
    pub(super) pause: Option<PauseReason>,
    pub(super) error: Option<&'static str>,
    pub(super) peers: Option<u32>,
    pub(super) seeders: Option<u32>,
    pub(super) folder: String,
    pub(super) ago_days: u64,
    pub(super) finished_ago: Option<u64>,
}

impl Seed {
    pub(super) fn new(name: &'static str, kind: Kind, size: f64, content: ContentHint, amount: f64) -> Self {
        Seed {
            name,
            kind,
            size,
            content,
            private: false,
            amount,
            up: None,
            down: None,
            state: None,
            ratio: None,
            queue: None,
            pause: None,
            error: None,
            peers: None,
            seeders: None,
            folder: DL.to_owned(),
            ago_days: 0,
            finished_ago: None,
        }
    }
}

pub(super) fn seeds() -> Vec<Seed> {
    use ContentHint::*;
    use Kind::*;
    use StateName as S;
    let air = |name, size, content, amount, folder: &str, ago_days| Seed {
        folder: folder.to_owned(),
        ago_days,
        ..Seed::new(name, Air, size, content, amount)
    };
    let intake = |name, size, content, amount, ago_days| Seed {
        ago_days,
        ratio: Some(2.0),
        ..Seed::new(name, Intake, size, content, amount)
    };
    vec![
        Seed {
            up: Some(1.9 * MB),
            peers: Some(5),
            ..air(
                "Blender Open Movies 4K",
                64.0 * GB,
                Video,
                3.6,
                "E:\\Video\\Blender Open Movies 4K",
                210,
            )
        },
        Seed {
            private: true,
            up: Some(0.9 * MB),
            peers: Some(3),
            seeders: Some(1),
            ..air(
                "MIT 18.01 Calculus lectures, 2024",
                23.4 * GB,
                Video,
                1.4,
                "E:\\Study\\Calculus 2024",
                95,
            )
        },
        Seed {
            private: true,
            up: Some(0.6 * MB),
            peers: Some(2),
            ..air(
                "Photo archive 2019–2023 (RAW)",
                182.0 * GB,
                Image,
                0.38,
                "F:\\Photos\\Archive",
                40,
            )
        },
        Seed {
            up: Some(0.31 * MB),
            peers: Some(4),
            ..air(
                "Ubuntu 24.04.1 Desktop amd64",
                5.8 * GB,
                Disk,
                12.2,
                "E:\\ISO",
                300,
            )
        },
        Seed {
            private: true,
            up: Some(0.0),
            peers: Some(0),
            ..air(
                "Moby-Dick, audiobook (LibriVox)",
                1.1 * GB,
                Audio,
                0.6,
                "E:\\Books\\Audio",
                12,
            )
        },
        Seed {
            up: Some(0.12 * MB),
            peers: Some(1),
            ..air(
                "Debian 12.8 DVD 1–3",
                11.9 * GB,
                Disk,
                1.02,
                "E:\\ISO\\Debian",
                3,
            )
        },
        Seed {
            private: true,
            state: Some(S::Checking),
            ..air(
                "Live recordings, 2025",
                7.6 * GB,
                Audio,
                0.0,
                "E:\\Music\\Live",
                0,
            )
        },
        Seed {
            state: Some(S::Error),
            error: Some(FILES_GONE),
            ..air(
                "Shareware games",
                2.4 * GB,
                Archive,
                0.2,
                "E:\\Games\\DOS",
                60,
            )
        },
        Seed {
            down: Some(4.8 * MB),
            up: Some(0.2 * MB),
            queue: Some(0),
            peers: Some(22),
            ..intake("Arch Linux 2026.12.01", 1.3 * GB, Disk, 0.64, 0)
        },
        Seed {
            down: Some(2.1 * MB),
            up: Some(0.05 * MB),
            queue: Some(1),
            peers: Some(9),
            ..intake("OpenStreetMap — Europe extract", 3.9 * GB, Archive, 0.22, 0)
        },
        Seed {
            down: Some(1.2 * MB),
            queue: Some(2),
            peers: Some(6),
            ..intake("Kdenlive — editing lessons", 6.2 * GB, Video, 0.07, 0)
        },
        Seed {
            state: Some(S::Queued),
            queue: Some(3),
            pause: Some(PauseReason::Queue),
            ..intake("Fedora Workstation 43 Live", 2.4 * GB, Disk, 0.0, 0)
        },
        Seed {
            state: Some(S::Paused),
            queue: Some(4),
            pause: Some(PauseReason::Manual),
            ..intake("Freesound — nature sounds", 0.9 * GB, Audio, 0.41, 1)
        },
        Seed {
            up: Some(0.7 * MB),
            state: Some(S::Seeding),
            finished_ago: Some(3600 * 20),
            peers: Some(3),
            ..intake("Sintel 4K", 4.4 * GB, Video, 1.0, 2)
        },
        Seed {
            state: Some(S::Done),
            pause: Some(PauseReason::Ratio),
            finished_ago: Some(3600 * 70),
            ..intake("Big Buck Bunny 60fps", 0.85 * GB, Video, 1.0, 4)
        },
        Seed {
            up: Some(0.25 * MB),
            state: Some(S::Seeding),
            finished_ago: Some(300),
            peers: Some(2),
            ..intake("Godot 4.5 — demo projects", 1.7 * GB, App, 1.0, 0)
        },
    ]
}

/// The torrents of `Scenario::Few`.
pub(super) fn few() -> Vec<Seed> {
    let of = |name, size: f64, copies, up: f64, peers, ago_days| Seed {
        up: Some(up * MB),
        peers: Some(peers),
        ago_days,
        folder: "E:\\Releases".to_owned(),
        ..Seed::new(name, Kind::Air, size * GB, ContentHint::App, copies)
    };
    vec![
        of("field-recorder-7-29-0-win64-installer-setup.exe", 1.7, 35.2, 0.0, 0, 4),
        of("field-recorder-7-29-0-win64-installer.exe", 1.7, 41.3, 0.9, 2, 7),
        of("node-composer-2026-33230-win64-installer-setup.exe", 2.6, 21.4, 2.3, 17, 10),
        of("node-composer-2026-33230-macos-universal-repack.dmg", 0.72, 31.1, 0.0, 0, 10),
    ]
}

pub(super) fn make_torrent(r: &mut Rng, hash_n: &mut u32, s: &Seed, now: u64) -> MockTorrent {
    let files = files_for(r, s.name, s.size, s.content);
    let total: u64 = files.iter().map(|f| f.length).sum();
    let total_f = total as f64;
    let intake = s.kind == Kind::Intake;
    let progress = if intake && s.amount < 1.0 {
        (total_f * s.amount).floor()
    } else {
        total_f
    };
    let finished_ago = s.finished_ago.filter(|&a| a > 0);
    let uploaded = if intake {
        if s.state == Some(StateName::Done) {
            total_f * 2.0
        } else if let Some(ago) = finished_ago {
            total_f * if ago > 3000 { 0.71 } else { 0.08 }
        } else {
            (progress * 0.05).floor()
        }
    } else {
        (total_f * s.amount).floor()
    };
    let state = s.state.unwrap_or(if intake && s.amount < 1.0 {
        StateName::Downloading
    } else {
        StateName::Seeding
    });
    let peers_n = s.peers.unwrap_or(0);
    let running = matches!(state, StateName::Seeding | StateName::Downloading);
    let up = if running { s.up.unwrap_or(0.0) } else { 0.0 };
    let checking = state == StateName::Checking;

    let info_hash = make_hash(r, hash_n);
    let seeders = if s.private {
        3.0 + r.below(20.0)
    } else {
        20.0 + r.below(400.0)
    };
    let leechers = r.below(30.0);
    let peers = peers_for(r, peers_n, up);
    let trackers = trackers_for(r, s.private, 3, s.state == Some(StateName::Error));

    let category = if !intake {
        None
    } else if contains_any(s.name, &["linux", "fedora", "arch", "debian", "godot"]) {
        Some("Linux".to_owned())
    } else if s.content == ContentHint::Video {
        Some(crate::i18n::L("Video", "Видео").to_owned())
    } else {
        None
    };
    // BEP 52: the Fedora image is a hybrid v1 + v2 torrent in the demo.
    let info_hash_v2 = s
        .name
        .contains("Fedora")
        .then(|| {
            // A hybrid's v2 hash is unrelated to its v1 hash (a pure v2 one starts with it).
            let rev: String = info_hash.chars().rev().collect();
            format!("{rev}{}", &info_hash[..24])
        });
    let t = Torrent {
        record: Arc::new(TorrentRecord {
            info_hash,
            name: s.name.to_owned(),
            folder: if intake {
                format!("{}\\{}", s.folder, s.name)
            } else {
                s.folder.clone()
            },
            root: intake.then(|| s.name.to_owned()),
            content: s.content,
            category,
            tags: if s.private {
                vec!["private".to_owned()]
            } else {
                Vec::new()
            },
            display_name: None,
            original_name: s.name.to_owned(),
            copy_marks: Vec::new(),
            up_hours: Vec::new(),
            final_folder: None,
            found_part: None,
            info_hash_v2,
        }),
        kind: s.kind,
        state,
        check_fraction: checking.then_some(0.42),
        total_bytes: total,
        selected_bytes: total,
        progress_bytes: if checking {
            (total_f * 0.42).floor() as u64
        } else {
            progress as u64
        },
        uploaded_bytes: uploaded as u64,
        downloaded_bytes: if intake { progress as u64 } else { 0 },
        up_bps: up as u64,
        down_bps: if state == StateName::Downloading {
            s.down.unwrap_or(0.0) as u64
        } else {
            0
        },
        eta_secs: None,
        seeders: Some(s.seeders.unwrap_or(seeders as u32)),
        leechers: Some(leechers as u32),
        peers_connected: peers_n,
        peers,
        error: s.error.map(str::to_owned),
        trackers,
        added_unix: now.saturating_sub(s.ago_days * 86400 + 3600),
        finished: intake && s.amount >= 1.0,
        finished_unix: s.finished_ago.map(|a| now.saturating_sub(a)),
        queue_pos: (intake && s.amount < 1.0).then(|| s.queue.unwrap_or(0)),
        ratio_limit: intake.then(|| s.ratio.unwrap_or(2.0)),
        pause_reason: s.pause,
        paused_with_all: false,
        first_copy_unix: (!intake && s.amount >= 1.0).then(|| now.saturating_sub(86400 * 2)),
        up_limit_kib: None,
        down_limit_kib: None,
        peer_limit: None,
        seed_time_limit_mins: None,
        seeding_secs: match finished_ago {
            Some(ago) if intake => ago,
            _ => 86400 * s.ago_days,
        },
        forced: false,
        super_seeding: false,
        web_seeds: if contains_any(s.name, &["linux", "fedora", "debian", "arch"]) {
            2
        } else {
            0
        },
        availability: matches!(state, StateName::Seeding | StateName::Downloading)
            .then(|| (peers_n as f32 * 0.45 * 100.).round() / 100. + 0.37),
        // The editing lessons are watched while they come in: pieces in order.
        sequential: s.name.starts_with("Kdenlive"),
        first_last_pieces: s.name.starts_with("Kdenlive"),
        note: None,
        share: limits::demo_share(intake, s.ratio),
        inactive_limit_mins: None,
        idle_secs: 0,
        stalled_secs: 0,
        running_secs: 0,
        lone_pieces: None,
        share_action: ShareAction::Stop,
        share_from: Default::default(),
        limits_hit: Default::default(),
        asked: None,
        auto_tmm: false,
        folder_by_hand: false,
        private: s.private,
        check: None,
        rest: None,
        file_check: None,
        direct: None,
    };
    let mut t = t;
    // The milestones passed, spread over the days since it was added (the oldest before the
    // dates were kept), and a day of hourly upload shaped like its speed.
    let copies = if total > 0 {
        t.uploaded_bytes as f64 / total as f64
    } else {
        0.
    };
    let reached: Vec<u32> = copy_milestones()
        .take_while(|&m| copies >= f64::from(m))
        .collect();
    let span = now.saturating_sub(t.added_unix).max(3600);
    let spread = |i: usize| t.added_unix + span * (i as u64 + 1) / (reached.len() as u64 + 1);
    // The first copy keeps the torrent's own date only while it comes before the next mark:
    // the milestones read in the order they were passed.
    let next_mark = if reached.len() > 1 { spread(1) } else { now };
    let first = t
        .first_copy_unix
        .filter(|&at| at < next_mark)
        .unwrap_or_else(|| spread(0));
    if t.first_copy_unix.is_some() && reached.first() == Some(&1) {
        // As the engine keeps them: the torrent's date and its first mark are one moment.
        t.first_copy_unix = Some(first);
    }
    t.copy_marks = reached
        .iter()
        .enumerate()
        .map(|(i, &m)| CopyMark {
            copies: m,
            at_unix: if m == 1 {
                Some(first)
            } else if i == 1 && reached.len() > 3 {
                None
            } else {
                Some(spread(i))
            },
        })
        .collect();
    if t.uploaded_bytes > 0 {
        let mut r = Rng::new(total as u32 ^ 0x9e37);
        let per_hour = s.up.unwrap_or(0.0) * 3600.0;
        let quiet_base = (t.uploaded_bytes as f64 / 400.0).min(400.0 * MB);
        t.up_hours = (0..24)
            .map(|h| {
                let wave = 0.55 + 0.45 * ((h as f64 / 24.0) * std::f64::consts::TAU + 1.3).sin();
                let v = if per_hour > 0.0 {
                    per_hour * wave * (0.6 + 0.8 * r.next())
                } else if (17..22).contains(&h) && r.next() > 0.25 {
                    quiet_base * wave * r.next()
                } else {
                    0.0
                };
                v as u64
            })
            .collect();
    }
    let mut m = MockTorrent {
        t,
        files,
        only: None,
        up_base: s.up.unwrap_or(0.0),
        down_base: s.down.unwrap_or(0.0),
        pieces: (total_f / (4.0 * MB)).round().clamp(64.0, 4000.0) as u32,
        hist: Hist::default(),
        quick: false,
        cut: None,
        dropped: Default::default(),
        chosen: Default::default(),
    };
    m.sync_check();
    m
}

/// Issue #9: a check that read `share` of the files, in their order: the file it reads now, and
/// each file's place in it with what it found whole. The demo finds the second file a little
/// short, so a part shows.
pub(super) fn check_files(files: &[MockFile], share: f64) -> (Option<CheckingFile>, Vec<(FileCheck, u64)>) {
    let total: u64 = files.iter().map(|f| f.length).sum();
    let at = (total as f64 * share.clamp(0., 1.)) as u64;
    let mut start = 0;
    let mut reading = None;
    let rows = files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let from = start;
            start += f.length;
            if start <= at {
                let have = if i == 1 { f.length / 100 * 93 } else { f.length };
                (FileCheck::Checked { unreadable: false }, have)
            } else if reading.is_none() {
                let checked = at - from;
                reading = Some(CheckingFile {
                    index: i,
                    path: f.path.clone(),
                    checked,
                    length: f.length,
                });
                (FileCheck::Reading { checked: Some(checked) }, checked)
            } else {
                (FileCheck::Waiting, 0)
            }
        })
        .collect();
    (reading, rows)
}

/// `addr` without its port and brackets: "[::1]:6881" → "::1", "1.2.3.4:5" → "1.2.3.4".
pub(super) fn ip_of(addr: &str) -> String {
    let s = addr.strip_prefix('[').unwrap_or(addr);
    let s = match s.rfind(':') {
        Some(i) if i + 1 < s.len() && s[i + 1..].bytes().all(|b| b.is_ascii_digit()) => {
            s[..i].strip_suffix(']').unwrap_or(&s[..i])
        }
        _ => s,
    };
    s.strip_suffix(']').unwrap_or(s).to_owned()
}

/// `/^\[?[0-9a-f.:]+\]?:\d+$/i`: an address with a port.
pub(super) fn is_peer_addr(s: &str) -> bool {
    let s = s.trim();
    let Some(i) = s.rfind(':') else { return false };
    let (host, port) = (&s[..i], &s[i + 1..]);
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let host = host.strip_prefix('[').unwrap_or(host);
    let host = host.strip_suffix(']').unwrap_or(host);
    !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'.' || b == b':')
}

/// What `TrackerRow::id` holds: the address in a number.
pub(super) fn address_id(url: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    h.finish()
}

pub(super) fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or(rest)
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_owned()
}

impl Rng {
    pub(super) fn new(seed: u32) -> Self {
        Rng(seed)
    }

    /// A number in 0..1.
    pub(super) fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    }

    /// `Math.floor(rand() * n)`.
    pub(super) fn below(&mut self, n: f64) -> f64 {
        (self.next() * n).floor()
    }
}

impl MockTorrent {
    /// Issue #9: while it is checked, the file the check reads now.
    pub(super) fn sync_check(&mut self) {
        self.t.check = self.file_checks().map(|c| c.0);
    }

    /// Issue #9, as the engine has it: where the check of its files is, and each file's place in
    /// it with what it found whole (None: no check is on). One waiting in the line of checks reads
    /// every file again; a quick one does not say how much of a file it read; one paused midway
    /// keeps what it found before it stopped.
    pub(super) fn file_checks(&self) -> Option<(CheckRow, Vec<(FileCheck, u64)>)> {
        let idle = CheckRow {
            phase: CheckPhase::Waiting,
            file: None,
        };
        match (self.t.state, self.t.check_fraction, self.cut) {
            (StateName::Checking, None, _) => {
                Some((idle, vec![(FileCheck::Waiting, 0); self.files.len()]))
            }
            (StateName::Checking, Some(f), _) => {
                let (file, mut rows) = check_files(&self.files, f64::from(f));
                let phase = if self.quick {
                    for r in &mut rows {
                        if let FileCheck::Reading { checked } = &mut r.0 {
                            *checked = None;
                        }
                    }
                    let total = self.pieces.min(96);
                    CheckPhase::Quick {
                        done: (f64::from(total) * f64::from(f)).floor() as u32,
                        total,
                    }
                } else {
                    CheckPhase::Full
                };
                Some((CheckRow { phase, file }, rows))
            }
            (StateName::Paused, _, Some(cut)) => {
                let (_, mut rows) = check_files(&self.files, cut);
                for r in &mut rows {
                    if matches!(r.0, FileCheck::Reading { .. }) {
                        *r = (FileCheck::Waiting, 0);
                    }
                }
                Some((idle, rows))
            }
            _ => None,
        }
    }
}
