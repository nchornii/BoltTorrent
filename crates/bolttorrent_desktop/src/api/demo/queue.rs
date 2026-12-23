//! `--scenario queue`: two downloads at a time and five that wait for their turn, to see the queue
//! and to move it by hand. `--scenario many`: five thousand torrents with all sorts of names, to
//! see how the lists bear it (neither `--help` nor the words of a wrong `--scenario` name it: `fit::`
//! looks at every scenario they do, and at each torrent of it).

use crate::{
    api::types::{ContentHint, Kind, PauseReason, StateName},
    i18n::L,
};

use super::{GB, MB, Seed, State};

pub(super) fn seeds() -> Vec<Seed> {
    use ContentHint::*;
    use StateName as S;
    let of = |name, size: f64, content, amount| Seed {
        ratio: Some(2.0),
        ..Seed::new(name, Kind::Intake, size * GB, content, amount)
    };
    let waits = |queue, seed| Seed {
        state: Some(S::Queued),
        queue: Some(queue),
        pause: Some(PauseReason::Queue),
        ..seed
    };
    vec![
        Seed {
            down: Some(4.1 * MB),
            queue: Some(0),
            peers: Some(14),
            ..of("Cosmos Laundromat 4K", 5.2, Video, 0.38)
        },
        Seed {
            down: Some(2.6 * MB),
            queue: Some(1),
            peers: Some(9),
            ..of("Open course 18.06: linear algebra", 6.2, Video, 0.12)
        },
        waits(2, of("Tears of Steel 4K", 6.6, Video, 0.0)),
        waits(3, of("OpenStreetMap — Europe extract", 28.9, Archive, 0.04)),
        waits(4, of("Sintel 4K", 4.4, Video, 0.0)),
        waits(5, of("Fedora Workstation 43 Live", 2.4, Disk, 0.0)),
        waits(6, of("Freesound — nature sounds", 0.9, Audio, 0.41)),
        Seed {
            state: Some(S::Paused),
            queue: Some(7),
            pause: Some(PauseReason::Manual),
            ..of("Project Gutenberg, July 2026", 11.0, Book, 0.32)
        },
        Seed {
            up: Some(0.6 * MB),
            state: Some(S::Seeding),
            finished_ago: Some(3600 * 20),
            peers: Some(3),
            ..of("Big Buck Bunny 60fps", 0.85, Video, 1.0)
        },
    ]
}

pub(super) fn set(st: &mut State) {
    st.settings.max_active_downloads = 2;
}

/// So many torrents have a past told second by second and hour by hour. For five thousand of them
/// it took a minute at the start, 800 MB, and more of the processor each second than the window.
pub(super) const TOLD: usize = 200;

/// The torrents of the list again and again, to five thousand, under names of every kind.
pub(super) fn many(st: &mut State) {
    let mut own = st.torrents.clone();
    // Three hundred errors would be another story.
    own.retain(|t| t.t.state != StateName::Error);
    let long = L(
        "Documentary films and series about nature and travel",
        "Документальные фильмы и сериалы о природе и путешествиях",
    );
    for i in own.len()..5000 {
        let mut t = own[i % own.len()].clone();
        t.t.info_hash = format!("{i:040x}");
        t.t.name = match i % 7 {
            0 => format!("{} {i}", t.t.name),
            1 => format!("the.nature.of.things.s{:02}e{:02}.2160p.web-dl.hdr10plus.hevc-{i}.mkv", i % 60, i % 13),
            2 => format!("Городская филармония, записи концертов, том {i}: оркестр, хор и солисты, полное собрание с буклетами"),
            3 => format!("IMG_{i}"),
            4 => format!("node-composer-{i}-win64-installer-setup.exe"),
            5 => format!("[archive.example] Lectures {i}"),
            _ => format!("№ {i}"),
        };
        if i % 11 == 0 {
            t.t.category = Some(long.to_owned());
        }
        if i % 13 == 0 {
            t.t.tags = ["2160p", "hdr", "season", "keep"].map(str::to_owned).to_vec();
        }
        if let Some(q) = &mut t.t.queue_pos {
            *q = i as u32;
        }
        t.t.added_unix = t.t.added_unix.saturating_sub(i as u64 * 3000);
        st.torrents.push(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Backend as _, demo::{DemoBackend, DemoOptions, Scenario}};

    /// The past of the first few is made up, the others have none and answer all the same. It took a
    /// minute to make for them all.
    #[test]
    fn five_thousand_do_not_carry_their_last_half_hour() {
        let _g = crate::i18n::TEST_LOCK.lock();
        let demo = DemoBackend::without_clock(DemoOptions { scenario: Scenario::Many, ..Default::default() });
        demo.tick();
        let all = futures::executor::block_on(demo.snapshot()).unwrap().torrents;
        assert!(all.len() >= 5000);
        let state = demo.state.lock();
        assert!(state.torrents[..TOLD].iter().all(|t| !t.hist.up.is_empty()));
        assert!(state.torrents[TOLD..].iter().all(|t| t.hist.up.is_empty() && t.hist.peers.is_empty()));
        drop(state);
        let minutes = futures::executor::block_on(demo.minutes(&all[4999].info_hash)).unwrap();
        assert_eq!(minutes.len(), 30);
    }
}
