//! `--scenario checks` (issues #9 and #10): downloads in each place of the check of their files.
//! One waits for its turn in the line of checks, one is read in full, one quickly against the
//! progress saved last time, and the check of one was paused midway. One more gets what is missing
//! while its files on the disk wait for their check (issue #32). Their names and their files' are
//! long, in the window's language, to see how they shorten in a narrow column.

use super::{
    CheckPhase, CheckRow, ContentHint, FileCheck, GB, Kind, MB, MockTorrent, PauseReason, RestRow,
    Seed, State, StateName, check_files,
};
use crate::i18n::{L, lang, Lang};

/// The four in the check come first, in that order ([`set`] takes them by it), then the one that
/// downloads meanwhile; a download and a seed as usual stand beside them. Each name has a part the
/// same in both languages, for `--pick`: 1080p, 2019, 18.06, 1890, 120.
pub(super) fn seeds() -> Vec<Seed> {
    use ContentHint::*;
    let checked = |name, size, content, amount, ago_days| Seed {
        ago_days,
        ratio: Some(2.0),
        state: Some(StateName::Checking),
        ..Seed::new(name, Kind::Intake, size, content, amount)
    };
    vec![
        checked(
            L(
                "Nature documentary series, complete collection, 1080p",
                "Документальный сериал о природе, полная коллекция, 1080p",
            ),
            38.0 * GB,
            Video,
            0.62,
            3,
        ),
        checked(
            L(
                "City philharmonic, concert recordings 2019–2025",
                "Городская филармония, записи концертов 2019–2025",
            ),
            9.4 * GB,
            Audio,
            0.8,
            5,
        ),
        checked(
            L(
                "Open course 18.06: linear algebra, lectures and notes",
                "Открытый курс 18.06: линейная алгебра, лекции и конспекты",
            ),
            6.2 * GB,
            Video,
            0.45,
            2,
        ),
        Seed {
            state: Some(StateName::Paused),
            pause: Some(PauseReason::Manual),
            ..checked(
                L(
                    "Scanned maps of the region, 1890–1960",
                    "Сканы карт области, 1890–1960",
                ),
                14.5 * GB,
                Image,
                0.3,
                9,
            )
        },
        Seed {
            down: Some(3.1 * MB),
            peers: Some(8),
            ago_days: 4,
            ratio: Some(2.0),
            ..Seed::new(
                L(
                    "Radio plays, all 120 episodes with the scripts",
                    "Радиоспектакли, все 120 выпусков со сценариями",
                ),
                Kind::Intake,
                5.6 * GB,
                Audio,
                0.21,
            )
        },
        Seed {
            down: Some(2.4 * MB),
            peers: Some(6),
            ago_days: 1,
            ..Seed::new("Fedora Workstation 41 Live x86_64", Kind::Intake, 2.2 * GB, Disk, 0.37)
        },
        Seed {
            up: Some(0.6 * MB),
            peers: Some(3),
            ago_days: 210,
            ..Seed::new("Blender Open Movies 4K", Kind::Air, 64.0 * GB, Video, 3.6)
        },
    ]
}

/// Puts the four in their places: waiting for its turn, a full check at 37 %, a quick one at
/// 55 %, and one paused when its check had read 48 %; their files get long names.
pub(super) fn set(st: &mut State) {
    let names: [fn(usize) -> String; 4] = [
        |n| {
            say(
                format!("Episode {n}. The longest journey of migrating birds across the continent.mkv"),
                format!("Серия {n}. Самый долгий перелёт птиц через весь континент и обратно.mkv"),
            )
        },
        |n| {
            say(
                format!("{n:02}. Symphony No. {n} in D minor, live in the great hall.flac"),
                format!("{n:02}. Симфония № {n} ре минор, запись из большого зала филармонии.flac"),
            )
        },
        |n| {
            say(
                format!("Lecture {n}. Vector spaces, bases and the dimension of a subspace.mkv"),
                format!("Лекция {n}. Векторные пространства, базисы и размерность подпространства.mkv"),
            )
        },
        |n| {
            say(
                format!("Sheet {n:03}, topographic map of the northern districts, 1 to 42000.tif"),
                format!("Лист {n:03}, топографическая карта северных уездов, 1 к 42000.tif"),
            )
        },
    ];
    for (i, t) in st.torrents.iter_mut().take(4).enumerate() {
        let mut n = 0;
        for f in &mut t.files {
            let Some(last) = f.path.last_mut() else { continue };
            if last.as_str() != "readme.txt" {
                n += 1;
                *last = names[i](n);
            }
        }
        // Nothing is known of what is whole while its files wait for the check.
        t.t.progress_bytes = 0;
        match i {
            0 => t.t.check_fraction = None,
            1 => t.t.check_fraction = Some(0.37),
            2 => {
                t.quick = true;
                t.t.check_fraction = Some(0.55);
            }
            _ => {
                t.cut = Some(0.48);
                t.t.check_fraction = None;
            }
        }
        // The pieces the check has found (or had, when paused) are in its map of pieces.
        if let Some(f) = t.t.check_fraction.map(f64::from).or(t.cut) {
            t.t.progress_bytes = (t.t.total_bytes as f64 * f) as u64;
        }
        t.sync_check();
    }
    // The first files of the fifth were on the disk, the others were not.
    if let Some(t) = st.torrents.get_mut(REST) {
        t.t.rest = Some(RestRow { bytes: there(t), fraction: None });
    }
    // Every one of them has a place: none is queued beside the checks.
    st.settings.max_active_downloads = 6;
}

/// The place of the download that started before its files were checked.
const REST: usize = 4;

/// A step of the check of the files a download found on the disk, once "Check first" began it:
/// what was read is here.
pub(super) fn read_rest(t: &mut MockTorrent) {
    let Some(RestRow { bytes, fraction: Some(was) }) = t.t.rest else {
        return;
    };
    let now = was + 0.02;
    let left = if now >= 1.0 {
        0
    } else {
        (bytes as f64 * f64::from((1.0 - now) / (1.0 - was))) as u64
    };
    t.t.progress_bytes += bytes - left;
    set_rest(t, left, now);
}

/// The check of them begins ("Check first").
pub(super) fn start_rest(t: &mut MockTorrent) {
    if let Some(rest) = t.t.rest {
        set_rest(t, rest.bytes, 0.0);
    }
}

/// `left` bytes are not read yet, `read` of the check is behind; none left, the check is over.
fn set_rest(t: &mut MockTorrent, left: u64, read: f32) {
    t.t.rest = (left > 0).then_some(RestRow { bytes: left, fraction: Some(read) });
    t.t.check = t.t.rest.map(|_| CheckRow {
        phase: CheckPhase::Full,
        file: check_files(&t.files, THERE * f64::from(read)).0,
    });
}

/// How much of the files was on the disk.
const THERE: f64 = 0.34;

/// The same in bytes.
fn there(t: &MockTorrent) -> u64 {
    (t.files.iter().map(|f| f.length).sum::<u64>() as f64 * THERE) as u64
}

/// Where the check is with each file of such a download, and what it found whole; None for the
/// files that were not on the disk.
pub(super) fn rest_files(t: &MockTorrent) -> Vec<Option<(FileCheck, u64)>> {
    let Some(rest) = t.t.rest else {
        return vec![None; t.files.len()];
    };
    let read = f64::from(rest.fraction.unwrap_or(0.0));
    let (_, rows) = check_files(&t.files, THERE * read);
    let there = there(t);
    let mut start = 0;
    let mut out = Vec::new();
    for (f, row) in t.files.iter().zip(rows) {
        let waits = rest.fraction.is_none();
        out.push((start < there).then_some(if waits { (FileCheck::Waiting, 0) } else { row }));
        start += f.length;
    }
    out
}

fn say(en: String, ru: String) -> String {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
    }
}
