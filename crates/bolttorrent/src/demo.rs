//! Made-up data for `--demo`: lets one look at every state of the window without real torrents.

use std::{collections::HashMap, path::PathBuf};

use bolttorrent_core::{
    AdapterInfo, Analysis, IntakeLink, Link, PeerRow, SeedState, Snapshot, TorrentRow, TrackerRow,
};

use crate::ui::AddPanel;

/// The views `--demo` knows.
pub const KINDS: [&str; 7] = ["up", "down", "empty", "add", "error", "remove", "details"];

/// The demo's trackers ask for an announce every 30 minutes.
const INTERVAL: u64 = 30 * 60;

fn tracker(host: &str, seeders: u32, leechers: u32, ok: u64) -> TrackerRow {
    TrackerRow {
        host: host.to_owned(),
        seeders: Some(seeders),
        leechers: Some(leechers),
        last_ok_secs: Some(ok),
        next_announce_secs: Some(INTERVAL - ok),
        error: None,
        contacted: true,
        updating: false,
        warning: None,
        sent_peers: None,
    }
}

fn row(name: &str, state: SeedState, total_gib: f64, uploaded_gib: f64) -> TorrentRow {
    TorrentRow {
        record: bolttorrent_core::TorrentRecord {
            info_hash: format!("{:040x}", name.len() * 7919),
            name: name.to_owned(),
            folder: PathBuf::from(format!("D:\\Seeds\\{name}")),
            ..Default::default()
        }
        .into(),
        state,
        total_bytes: (total_gib * 1024.0 * 1024.0 * 1024.0) as u64,
        uploaded_bytes: (uploaded_gib * 1024.0 * 1024.0 * 1024.0) as u64,
        ..TorrentRow::default()
    }
}

pub fn snapshot(kind: &str) -> Snapshot {
    let adapter = AdapterInfo {
        name: "TorrentVPN".to_owned(),
        index: 32,
        ipv4: Some([172, 31, 254, 1].into()),
        ipv6: None,
    };
    let mut snap = Snapshot::empty("");
    snap.link = Link::Up {
        adapter,
        listen: Some("172.31.254.1:51413".parse().unwrap()),
    };
    snap.intake_link = IntakeLink::Up {
        listen_port: Some(51414),
    };
    if kind == "empty" {
        return snap;
    }

    let mut a = row(
        "Полевые записи 2026",
        SeedState::Seeding,
        17.4,
        40.2,
    );
    a.up_speed_bps = 2_300_000;
    a.seeders = Some(14);
    a.leechers = Some(3);
    a.peers_connected = 5;
    a.peers = vec![
        PeerRow {
            progress: Some(0.64),
            up_bps: 1_050_000,
        },
        PeerRow {
            progress: Some(0.81),
            up_bps: 720_000,
        },
        PeerRow {
            progress: Some(0.92),
            up_bps: 410_000,
        },
        PeerRow {
            progress: Some(0.07),
            up_bps: 120_000,
        },
        PeerRow {
            progress: Some(1.0),
            up_bps: 0,
        },
    ];
    a.trackers = vec![
        tracker("bt.example.org", 14, 3, 40),
        tracker("bt2.example.org", 14, 3, 95),
    ];

    let mut b = row(
        "Сборник музыки CC BY 2025",
        SeedState::Checking { fraction: 0.43 },
        6.8,
        0.0,
    );
    b.trackers = vec![TrackerRow {
        host: "bt.example.org".to_owned(),
        seeders: None,
        leechers: None,
        last_ok_secs: None,
        next_announce_secs: None,
        error: None,
        contacted: false,
        updating: false,
        warning: None,
        sent_peers: None,
    }];

    let mut c = row("Лекции по астрономии, курс 2", SeedState::Error, 42.1, 0.0);
    c.error = Some(
        "The files do not match the torrent: verified 39.2 of 42.1 GB (93.1%). This torrent is set \
         to seed only. Choose the folder with the complete original files and check again"
            .to_owned(),
    );

    let mut d = row("Инди-игра 1.4", SeedState::Seeding, 23.9, 8.4);
    d.peers_connected = 0;
    d.trackers = vec![TrackerRow {
        host: "bt.example.org".to_owned(),
        seeders: None,
        leechers: None,
        last_ok_secs: None,
        next_announce_secs: None,
        error: Some("tracker returned failure. Failure reason: Torrent not registered".to_owned()),
        contacted: true,
        updating: false,
        warning: None,
        sent_peers: None,
    }];

    let e = row("Документальный фильм 2024", SeedState::Paused, 3.1, 12.7);

    snap.notice = Some(
        "Port 51413 is reserved by Windows or in use. A random port was chosen. \
         To use port forwarding, set a different port in config.toml."
            .to_owned(),
    );
    snap.torrents = vec![a, b, c, d, e];
    snap.total_up_speed_bps = 2_300_000;

    if kind == "down" {
        snap.link = Link::Waiting {
            reason: "Adapter \"TorrentVPN\" not found".to_owned(),
        };
        snap.notice = None;
        for t in &mut snap.torrents {
            if t.state != SeedState::Paused {
                t.state = SeedState::WaitingAdapter;
            }
            t.up_speed_bps = 0;
            t.peers_connected = 0;
            t.peers.clear();
            t.error = None;
        }
        snap.total_up_speed_bps = 0;
    }
    snap
}

/// Ten minutes of upload, one sample a second, for the graphs: a calm random walk around what
/// each release sends now (the same every run). In `down` the last two minutes are silent.
pub fn history(kind: &str, snap: &Snapshot) -> (Vec<u64>, HashMap<String, Vec<u64>>) {
    const N: usize = 600;
    let mut seed: u64 = 0x05ee_db1d;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    let mut per = HashMap::new();
    let mut total = vec![0u64; N];
    for t in &snap.torrents {
        let mut v = vec![0u64; N];
        let target = match kind {
            "down" if t.state == SeedState::WaitingAdapter && t.uploaded_bytes > 0 => 2_000_000.0,
            _ => t.up_speed_bps as f64,
        };
        if target > 0.0 {
            let mut x = target * 0.6;
            for (i, s) in v.iter_mut().enumerate() {
                // Pulls toward the target, with bursts as leechers come and go.
                x += (target - x) * 0.02 + (next() - 0.5) * target * 0.18;
                if next() < 0.01 {
                    x *= 0.4;
                }
                x = x.clamp(0.0, target * 1.8);
                *s = if kind == "down" && i >= N - 125 {
                    0
                } else if i == N - 1 {
                    t.up_speed_bps
                } else {
                    x as u64
                };
            }
        }
        for (s, x) in total.iter_mut().zip(&v) {
            *s += x;
        }
        per.insert(t.info_hash.clone(), v);
    }
    (total, per)
}

pub fn add_panel() -> AddPanel {
    AddPanel {
        torrent: Some(PathBuf::from(
            "C:\\Users\\user\\Downloads\\Field Recordings 2026.torrent",
        )),
        folder: Some(PathBuf::from("D:\\Seeds")),
        result: Some(Ok(Analysis {
            info_hash: "ab".repeat(20),
            name: "Полевые записи 2026".to_owned(),
            total_bytes: (17.4 * 1024.0 * 1024.0 * 1024.0) as u64,
            files_total: 3,
            files_found: 3,
            missing: Vec::new(),
            wrong_size: Vec::new(),
            folder: PathBuf::from("D:\\Seeds\\Полевые записи 2026"),
            private: true,
            tracker_hosts: vec!["bt.example.org".to_owned(), "bt2.example.org".to_owned()],
        })),
        busy: false,
    }
}
