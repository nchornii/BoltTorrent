//! `--scenario stops` (issue #39): one torrent stopped by each cause there is, so that their words
//! and hints can be looked at side by side: each share limit (one from its category), a limit
//! raised since, one paused by hand that is past its limit (resuming it asks first), "Pause all",
//! the session's pause, a full disk, files found in part, the queue and an error.

use crate::api::types::{ContentHint, Kind, LimitChoice, PauseReason, StateName};

use super::{FILES_GONE, GB, MB, Seed, State, found_in, found_look};

/// The names say what each shows; [`set`] finds them by it.
pub(super) fn seeds() -> Vec<Seed> {
    use ContentHint::*;
    use StateName as S;
    let of = |name, size: f64, content, amount, ago_days| Seed {
        ago_days,
        ratio: Some(2.0),
        ..Seed::new(name, Kind::Intake, size * GB, content, amount)
    };
    let paused = |pause, seed| Seed { state: Some(S::Paused), pause: Some(pause), ..seed };
    let done = |seed| Seed {
        state: Some(S::Done),
        pause: Some(PauseReason::Ratio),
        finished_ago: Some(86_400 * 9),
        ..seed
    };
    vec![
        done(of("Big Buck Bunny 60fps", 0.85, Video, 1.0, 12)),
        done(of("LibreOffice 26.2", 0.4, App, 1.0, 11)),
        done(of("Freesound — city sounds", 1.2, Audio, 1.0, 14)),
        done(of("Elephants Dream 4K", 2.3, Video, 1.0, 40)),
        paused(
            PauseReason::Manual,
            Seed { finished_ago: Some(86_400 * 6), ..of("Tears of Steel 4K", 6.6, Video, 1.0, 9) },
        ),
        paused(PauseReason::Manual, of("Freesound — nature sounds", 0.9, Audio, 0.41, 1)),
        paused(PauseReason::Manual, of("Kdenlive — editing lessons", 6.2, Video, 0.07, 2)),
        paused(PauseReason::Session, of("Project Gutenberg, July 2026", 11.0, Book, 0.32, 3)),
        paused(PauseReason::DiskGuard, of("OpenStreetMap — Europe extract", 28.9, Archive, 0.22, 2)),
        paused(PauseReason::Manual, of("Open course 18.06: linear algebra", 6.2, Video, 0.5, 4)),
        Seed {
            down: Some(4.8 * MB),
            queue: Some(0),
            peers: Some(22),
            ..of("Arch Linux 2026.12.01", 1.3, Disk, 0.64, 0)
        },
        Seed {
            state: Some(S::Queued),
            queue: Some(1),
            pause: Some(PauseReason::Queue),
            ..of("Fedora Workstation 43 Live", 2.4, Disk, 0.0, 0)
        },
        Seed {
            up: Some(0.7 * MB),
            state: Some(S::Seeding),
            finished_ago: Some(3600 * 20),
            peers: Some(3),
            ..of("Sintel 4K", 4.4, Video, 1.0, 2)
        },
        Seed {
            state: Some(S::Error),
            error: Some(FILES_GONE),
            ..of("Shareware games", 2.4, Archive, 0.2, 60)
        },
        Seed {
            state: Some(S::Done),
            pause: Some(PauseReason::Ratio),
            ago_days: 300,
            folder: "E:\\ISO".to_owned(),
            ..Seed::new("Ubuntu 24.04.1 Desktop amd64", Kind::Air, 5.8 * GB, Disk, 12.2)
        },
    ]
}

pub(super) fn set(st: &mut State) {
    // One download at a time, so that one waits; the films' category seeds them to 3.
    st.settings.max_active_downloads = 1;
    for c in &mut st.settings.categories {
        if c.name == crate::i18n::L("Video", "Видео") {
            c.rules.share.ratio = LimitChoice::Own(3.0);
        }
    }
    for x in &mut st.torrents {
        let t = &mut x.t;
        let shared = |copies: f64| (t.selected_bytes as f64 * copies).ceil() as u64;
        match t.name.split([' ', ':']).next().unwrap_or_default() {
            "Big" => t.uploaded_bytes = shared(3.0),
            "LibreOffice" => {
                t.uploaded_bytes = shared(1.31);
                t.share.seed_time_mins = LimitChoice::Own(7 * 24 * 60);
                t.seeding_secs = 7 * 86_400;
            }
            "Freesound" if t.finished => {
                t.uploaded_bytes = shared(0.42);
                t.share.inactive_mins = LimitChoice::Own(120);
                t.idle_secs = 7200;
            }
            // Its category went from 2 to 3 since.
            "Elephants" => t.uploaded_bytes = shared(2.0),
            "Tears" => t.uploaded_bytes = shared(3.07),
            "Kdenlive" => t.paused_with_all = true,
            "Ubuntu" => t.share.ratio = LimitChoice::Own(12.0),
            "Open" => {
                let look = found_look(x, "D:\\Study\\Algebra");
                found_in(x, &look);
            }
            _ => {}
        }
    }
    st.resolve_shares();
}

#[cfg(test)]
mod tests {
    use super::super::{DemoBackend, DemoOptions, Scenario};
    use crate::{api::types::StateName, stops::{Stop, asks, limit_facts}};

    /// Every cause is in the list, and stays as the demo runs.
    #[test]
    fn the_scenario_has_every_cause() {
        let d = DemoBackend::without_clock(DemoOptions { scenario: Scenario::Stops, ..Default::default() });
        for ticks in [0, 30] {
            for _ in 0..ticks {
                d.state.lock().tick();
            }
            let snap = d.state.lock().snap();
            for stop in Stop::EVERY {
                assert!(snap.torrents.iter().any(|t| Stop::of(t) == Some(stop)), "{stop:?}");
            }
            for state in [StateName::Queued, StateName::Error, StateName::Downloading, StateName::Seeding] {
                assert!(snap.torrents.iter().any(|t| t.state == state), "{state:?}");
            }
            let one = |name: &str| snap.torrents.iter().find(|t| t.name.starts_with(name)).unwrap();
            assert_eq!(limit_facts(one("Big")).as_deref(), Some("ratio 3.00 of 3.00 (category “Video”)"));
            assert_eq!(limit_facts(one("Elephants")), None, "raised since");
            assert!(asks(one("Tears")) && !asks(one("Elephants")));
        }
    }
}
