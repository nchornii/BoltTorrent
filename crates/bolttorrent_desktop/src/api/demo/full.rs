//! `--scenario full`: a disk with hardly any room left, for «Освободить место»: finished downloads
//! of every kind on D:, a few on E:, one that stopped because D: is full, and Air's files beside
//! them. What is removed with its files is really gone from the disk of the demo.

use super::{
    ContentHint, GB, Kind, MB, PauseReason, RemoveMode, Seed, State, StateName, troubles::DISK_FULL,
};
use crate::api::{DiskRoom, InUse};

const DAY: u64 = 86_400;

/// A finished download: its share, and how long ago it uploaded last (None: never since it is
/// counted).
struct Done {
    name: &'static str,
    gb: f64,
    content: ContentHint,
    folder: &'static str,
    share: f64,
    last: Option<u64>,
    private: bool,
    days: u64,
}

const D: &str = "D:\\Downloads";
const E: &str = "E:\\Video";

fn done() -> Vec<Done> {
    use ContentHint::*;
    let of = |name, gb, content, folder, share, last, days| Done {
        name,
        gb,
        content,
        folder,
        share,
        last,
        private: false,
        days,
    };
    vec![
        of("Blender Open Movies, every film in 4K", 62.1, Video, D, 2.6, Some(3 * DAY), 210),
        of("Silent films of the 1920s, restored", 48.3, Video, D, 1.9, Some(26 * DAY), 160),
        Done {
            private: true,
            ..of("Live recordings, spring tour 2025", 31.0, Audio, D, 0.4, Some(12 * DAY), 90)
        },
        of("Nature sounds, the whole library", 22.4, Audio, D, 2.0, Some(48 * DAY), 300),
        of("OpenStreetMap — planet extract", 18.7, Archive, D, 0.2, Some(0), 2),
        of("Caminandes 1–3, source files", 14.9, Video, D, 3.1, Some(DAY), 45),
        of("Public domain comics, 1938–1956", 9.6, Book, D, 0.0, None, 120),
        of("Big Buck Bunny 60fps", 8.7, Video, D, 1.2, Some(5 * DAY), 60),
        of("Ubuntu 24.04.1 Desktop amd64", 5.8, Disk, D, 2.0, Some(75 * DAY), 330),
        of("Godot 4.5 — demo projects", 1.7, App, D, 0.9, Some(0), 1),
        of("Moby-Dick, audiobook (LibriVox)", 1.1, Audio, D, 5.2, Some(8 * DAY), 200),
        of("MIT 18.01 Calculus lectures, 2024", 23.4, Video, E, 1.4, Some(2 * DAY), 95),
        of("Tears of Steel, 4K", 6.5, Video, E, 2.0, Some(31 * DAY), 140),
        of("Sintel 4K", 4.4, Video, E, 0.7, Some(0), 2),
    ]
}

pub(super) fn seeds() -> Vec<Seed> {
    let mut all: Vec<Seed> = done()
        .into_iter()
        .map(|x| {
            let now = x.last == Some(0);
            let at_limit = x.share >= 2.;
            Seed {
                state: Some(if at_limit { StateName::Done } else { StateName::Seeding }),
                pause: at_limit.then_some(PauseReason::Ratio),
                up: now.then_some(0.6 * MB),
                peers: Some(if now { 3 } else { 0 }),
                folder: x.folder.to_owned(),
                private: x.private,
                ago_days: x.days,
                finished_ago: Some((x.days * DAY).max(7200) - 3600),
                ..Seed::new(x.name, Kind::Intake, x.gb * GB, x.content, 1.0)
            }
        })
        .collect();
    let stopped = |s| Seed { peers: Some(0), ..s };
    all.extend([
        stopped(Seed {
            state: Some(StateName::Error),
            error: Some(DISK_FULL),
            queue: Some(0),
            ..Seed::new("Kdenlive — editing lessons", Kind::Intake, 6.2 * GB, ContentHint::Video, 0.07)
        }),
        Seed {
            down: Some(3.4 * MB),
            queue: Some(1),
            peers: Some(11),
            folder: E.to_owned(),
            ..Seed::new("Cosmos Laundromat, 4K", Kind::Intake, 7.8 * GB, ContentHint::Video, 0.45)
        },
        // The same files as the download of that name: they are Air's, nobody deletes them.
        Seed {
            up: Some(0.3 * MB),
            peers: Some(2),
            folder: format!("{D}\\Big Buck Bunny 60fps"),
            ago_days: 60,
            ..Seed::new("Big Buck Bunny 60fps", Kind::Air, 8.7 * GB, ContentHint::Video, 1.6)
        },
        Seed {
            up: Some(0.5 * MB),
            peers: Some(4),
            folder: "D:\\Photos\\RAW".to_owned(),
            ago_days: 40,
            ..Seed::new("Photo archive 2019–2023 (RAW)", Kind::Air, 111.3 * GB, ContentHint::Image, 0.6)
        },
    ]);
    all
}

/// The shares and the last uploads of `done`, after the demo's own history was made.
pub(super) fn set(st: &mut State) {
    let now = st.now;
    for x in done() {
        let is = |t: &&mut super::MockTorrent| t.t.kind == Kind::Intake && t.t.name == x.name;
        let Some(t) = st.torrents.iter_mut().find(is) else { continue };
        let t = &mut t.t;
        t.uploaded_bytes = (t.total_bytes as f64 * x.share) as u64;
        st.trend.take(&t.info_hash);
        if x.last != Some(0) {
            t.up_hours = vec![0; 24];
        }
        let Some(ago) = x.last else { continue };
        let sent = (t.uploaded_bytes / 8).max(1);
        for k in 0..8 {
            st.trend.count_day(&t.info_hash, now - ago - (7 - k) * DAY, sent);
        }
    }
    let ours = st.on_disk("D:");
    st.disks = Disks {
        other: Some((TOTAL_D - LEFT_D).saturating_sub(ours)),
        kept: 0,
    };
}

const TOTAL_D: u64 = 1_000_203_087_872;
const LEFT_D: u64 = (0.31 * GB) as u64;

/// What the demo's disk D: holds beside the torrents of the list; none: as roomy as ever.
#[derive(Default)]
pub(super) struct Disks {
    other: Option<u64>,
    /// Files that left the list and stayed, or lie in the Recycle Bin.
    kept: u64,
}

impl State {
    /// The bytes of the torrents on that disk; files two of them share count once.
    fn on_disk(&self, disk: &str) -> u64 {
        let mut folders = std::collections::HashSet::new();
        let there = self.torrents.iter().filter(|t| t.t.folder.starts_with(disk));
        there.filter(|t| folders.insert(&t.t.folder)).map(|t| t.t.progress_bytes).sum()
    }

    /// Another torrent seeds from the folder of `h`: they have the same files.
    pub(super) fn in_use(&self, h: &str) -> Option<InUse> {
        let mine = &self.torrents.iter().find(|t| t.t.info_hash == h)?.t.folder;
        let other = self.torrents.iter().find(|t| t.t.info_hash != h && &t.t.folder == mine)?;
        Some(InUse {
            info_hash: h.to_owned(),
            by: other.t.name.clone(),
            air: other.t.kind == Kind::Air,
        })
    }

    /// The Recycle Bin is emptied.
    #[cfg(test)]
    pub(super) fn empty_bin(&mut self) {
        self.disks.kept = 0;
    }

    /// `h` leaves the list: where its files go.
    pub(super) fn leaves_disk(&mut self, h: &str, delete_files: bool) {
        let bin = self.settings.adding.remove_mode == RemoveMode::RecycleBin;
        let Some(t) = self.torrents.iter().find(|t| t.t.info_hash == h) else { return };
        if t.t.folder.starts_with("D:") && (!delete_files || bin) {
            self.disks.kept += t.t.progress_bytes;
        }
    }

    pub(super) fn disk_room(&self, path: &str) -> DiskRoom {
        let at = path.get(..2).unwrap_or_default().to_ascii_uppercase();
        let gb = |n: f64| (n * GB) as u64;
        let little = self.opts.scenario == super::Scenario::Troubles;
        match (at.as_str(), self.disks.other) {
            ("C:", _) => DiskRoom { free: gb(38.), total: gb(476.) },
            ("D:", Some(other)) => {
                let used = other + self.disks.kept + self.on_disk("D:");
                DiskRoom { free: TOTAL_D.saturating_sub(used), total: TOTAL_D }
            }
            _ if little => DiskRoom { free: gb(0.3), total: gb(931.5) },
            ("E:", Some(_)) => DiskRoom { free: gb(1264.), total: gb(1863.) },
            ("E:", None) => DiskRoom { free: gb(186.), total: gb(1863.) },
            _ => DiskRoom { free: gb(412.), total: gb(931.5) },
        }
    }
}
