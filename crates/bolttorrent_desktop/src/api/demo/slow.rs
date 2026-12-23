//! `--scenario slow`: «Почему медленно?» (`crate::why`) with a download for every cause it names
//! that can stand beside the others, and one that is well and of which it says nothing.

use crate::api::types::{ContentHint, IntakeReach, Kind, PauseReason, StateName};

use super::{GB, MB, SPAN, Seed, State};

/// How long the download session is up here.
const UP_SECS: u64 = 40 * 60;

/// The names are found by [`set`] by their first words.
pub(super) fn seeds() -> Vec<Seed> {
    use ContentHint::*;
    use StateName as S;
    let of = |name, size: f64, content, amount, queue| Seed {
        ratio: Some(2.0),
        queue: Some(queue),
        ..Seed::new(name, Kind::Intake, size * GB, content, amount)
    };
    let gets = |down: f64, peers, seeders, seed| Seed {
        down: Some(down * MB),
        peers: Some(peers),
        seeders: Some(seeders),
        ..seed
    };
    let paused = |pause, seed| Seed { state: Some(S::Paused), pause: Some(pause), ..seed };
    vec![
        // Well: silent.
        gets(4.8, 22, 409, of("Arch Linux 2026.12.01", 1.3, Disk, 0.64, 0)),
        // Its own limit; its category's.
        gets(0.7, 9, 72, of("OpenStreetMap — Europe extract", 28.9, Archive, 0.22, 1)),
        gets(1.6, 6, 48, of("Kdenlive — editing lessons", 6.2, Video, 0.07, 2)),
        // Nobody has all of it.
        gets(0.04, 3, 0, of("Internet films — 1930s cartoons", 3.6, Video, 0.58, 3)),
        // Trackers silent; no seeds; seeds nobody can connect to; peers that send nothing.
        gets(0., 0, 0, of("Freesound — nature sounds", 0.9, Audio, 0.41, 4)),
        gets(0., 0, 0, of("Open course 18.06: linear algebra", 6.2, Book, 0.66, 5)),
        gets(0., 0, 12, of("Elephants Dream 4K", 2.3, Video, 0.12, 6)),
        gets(0., 5, 30, of("LibreOffice 26.2", 0.4, App, 0.3, 7)),
        // One seed; slow while nobody connects by himself.
        gets(0.9, 4, 1, of("Project Gutenberg, July 2026", 11.0, Book, 0.32, 8)),
        gets(0.06, 7, 26, of("Debian 12.8 DVD 1–3", 11.9, Disk, 0.18, 9)),
        Seed {
            state: Some(S::Queued),
            pause: Some(PauseReason::Queue),
            ..of("Fedora Workstation 43 Live", 2.4, Disk, 0.0, 10)
        },
        Seed {
            state: Some(S::Queued),
            pause: Some(PauseReason::Queue),
            ..of("Blender Open Movies 4K", 64.0, Video, 0.0, 11)
        },
        paused(PauseReason::Manual, of("Tears of Steel 4K", 6.6, Video, 0.35, 12)),
        paused(PauseReason::DiskGuard, of("Photo archive 2019–2023 (RAW)", 182.0, Image, 0.5, 13)),
        Seed { state: Some(S::Checking), ..of("Sintel 4K", 4.4, Video, 0.4, 14) },
    ]
}

pub(super) fn set(st: &mut State) {
    let downloading = |s: &StateName| *s == StateName::Downloading;
    st.settings.max_active_downloads =
        st.torrents.iter().filter(|t| downloading(&t.t.state)).count() as u32;
    let video = crate::i18n::L("Video", "Видео");
    for c in &mut st.settings.categories {
        if c.name == video {
            c.rules.down_limit_kib = Some(1024);
        }
    }
    for x in &mut st.torrents {
        let t = &mut x.t;
        if downloading(&t.state) {
            t.running_secs = UP_SECS;
            t.lone_pieces = Some(0);
        }
        // The names must not make web seeds of them (`make_torrent`).
        t.web_seeds = 0;
        match t.name.split([' ', ':']).next().unwrap_or_default() {
            "OpenStreetMap" => t.down_limit_kib = Some(500),
            "Internet" => {
                t.availability = Some(0.87);
                t.lone_pieces = Some(120);
            }
            "Freesound" => {
                t.stalled_secs = 2 * 3600;
                for tracker in &mut t.trackers {
                    tracker.error = Some("timed out".into());
                    tracker.last_ok_secs = Some(2 * 3600);
                    (tracker.seeders, tracker.leechers) = (None, None);
                }
            }
            "Open" => t.stalled_secs = 3 * 3600,
            "Elephants" => t.stalled_secs = 900,
            "LibreOffice" => t.stalled_secs = 45 * 60,
            "Project" => t.availability = Some(1.2),
            "Tears" => t.paused_with_all = true,
            "Sintel" => t.check_fraction = None,
            _ => {}
        }
    }
}

impl State {
    /// The download session: up since the start, visited now and then; in this scenario by nobody.
    pub(super) fn intake_reach(&self) -> IntakeReach {
        let slow = self.opts.scenario == super::Scenario::Slow;
        let up = if slow { UP_SECS } else { SPAN as u64 };
        IntakeReach {
            incoming: if slow { 0 } else { 14 },
            up_since_unix: self.intake_link.is_up().then(|| self.started.saturating_sub(up)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DemoBackend, DemoOptions, Scenario};
    use crate::{
        mark::Mark,
        views::list::sort::queue_numbers,
        why::{Cap, Why, World, why},
    };

    /// Each cause is there, and stays as the demo runs.
    #[test]
    fn the_scenario_has_the_causes() {
        let d = DemoBackend::without_clock(DemoOptions { scenario: Scenario::Slow, ..Default::default() });
        for ticks in [0, 30] {
            for _ in 0..ticks {
                d.state.lock().tick();
            }
            let snap = d.state.lock().snap();
            let now = d.state.lock().now;
            let list: Vec<_> = snap.torrents.iter().collect();
            let places = queue_numbers(&list);
            let of = |name: &str| {
                let t = snap.torrents.iter().find(|t| t.name.starts_with(name)).unwrap();
                let place = places.iter().find(|(h, _)| *h == t.info_hash).map(|p| p.1);
                why(t, &snap, &World { place, guard_gb: 2, now, ..World::default() })
            };
            assert_eq!(of("Arch"), None, "it is well");
            assert_eq!(of("OpenStreetMap"), Some(Why::Limit { kib: 500, of: Cap::Own }));
            assert!(matches!(of("Kdenlive"), Some(Why::Limit { kib: 1024, of: Cap::Category(_) })));
            assert!(matches!(of("Internet"), Some(Why::Mark(Mark::WontFinish { .. }))));
            for name in ["Freesound", "Open course", "LibreOffice"] {
                assert!(matches!(of(name), Some(Why::Mark(Mark::Stands { .. }))), "{name}: {:?}", of(name));
            }
            assert!(matches!(of("Elephants"), Some(Why::Unreached { .. })), "{:?}", of("Elephants"));
            assert!(matches!(of("Project"), Some(Why::Mark(Mark::Few { .. }))), "{:?}", of("Project"));
            assert!(matches!(of("Debian"), Some(Why::Unreached { .. })), "{:?}", of("Debian"));
            assert!(matches!(of("Fedora"), Some(Why::Queue { ahead: Some(0), all: false, .. })));
            assert!(matches!(of("Blender"), Some(Why::Queue { ahead: Some(1), .. })));
            assert_eq!(of("Tears"), Some(Why::PausedAll));
            assert!(matches!(of("Photo"), Some(Why::LowDisk { gb: 2, .. })));
            assert!(matches!(of("Sintel"), Some(Why::CheckWaits { .. })));
        }
    }
}
