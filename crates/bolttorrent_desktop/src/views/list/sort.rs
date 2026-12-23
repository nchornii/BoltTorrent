//! The order and the groups of the list (`sorted`, `ORDER`, `filters`, `sorts` and the steady
//! order key of List.tsx). Plain functions over torrents, so they are tested without a window.

use std::{
    cmp::Ordering,
    collections::hash_map::DefaultHasher,
    hash::{Hash as _, Hasher as _},
};

use crate::{
    api::{Asked, Kind, StateName, Torrent},
    i18n::L,
    layout::{Column, GroupBy},
    model::{Filter, Order, SortKey},
    present::copies,
    views::classic::{groups, table},
};

/// Where a state stands in Air's default order (`ORDER` of List.tsx): trouble first.
fn order_of(s: StateName) -> u8 {
    match s {
        StateName::Error => 0,
        StateName::WaitingAdapter | StateName::WaitingNetwork => 1,
        StateName::Checking | StateName::Moving => 2,
        StateName::Downloading => 3,
        // Not loaded yet: with the others that run, not with what is wrong.
        StateName::Loading | StateName::Seeding => 4,
        StateName::Queued => 5,
        StateName::Paused => 6,
        StateName::Done => 7,
    }
}

/// How much of a torrent is there (`shareOf` of List.tsx): the check while checking, the move
/// while its files are moved, else the chosen bytes on disk; and, once finished with a ratio
/// limit, how far it is to that limit.
pub fn share_of(t: &Torrent) -> (f64, Option<f64>) {
    let share = if t.share_is_of_files() {
        t.check_fraction.unwrap_or(0.0) as f64
    } else {
        have_of(t)
    };
    let seed = match t.ratio_limit {
        Some(limit) if t.finished && limit != 0.0 => Some((copies(t) / limit as f64).min(1.0)),
        _ => None,
    };
    (share, seed)
}

/// The chosen bytes on disk, as a share of them all.
pub fn have_of(t: &Torrent) -> f64 {
    if t.selected_bytes > 0 {
        t.progress_bytes as f64 / t.selected_bytes as f64
    } else {
        0.0
    }
}

/// Paused or done: the play button resumes it (`pausedNow`).
pub fn paused_now(t: &Torrent) -> bool {
    matches!(t.state, StateName::Paused | StateName::Done) && !rests(t)
}

/// A file from a link (issue #46) that is here: there is nothing left to start or to pause.
pub fn rests(t: &Torrent) -> bool {
    t.direct.is_some() && t.finished
}

/// Pausing it does something.
pub fn pauses(t: &Torrent) -> bool {
    !starts(t) && !rests(t)
}

/// What the pause button and Space do to it: they start one that is paused, done or in error
/// (it tries again), and pause any other. One whose pause or start waits for its turn takes that
/// back (issue #50).
pub fn starts(t: &Torrent) -> bool {
    match t.asked {
        Some(Asked::Pause) => true,
        Some(Asked::Start) => false,
        Some(Asked::Check) | None => paused_now(t) || t.state == StateName::Error,
    }
}

/// Compare runs without allocating a vector or a string per run. A byte boundary
/// between ASCII digits and other characters is always a UTF-8 character boundary.
fn natural(mut a: &str, mut b: &str) -> Ordering {
    fn split(s: &str) -> (&str, &str, bool) {
        let digits = s.as_bytes()[0].is_ascii_digit();
        let end = s.bytes().position(|b| b.is_ascii_digit() != digits).unwrap_or(s.len());
        (&s[..end], &s[end..], digits)
    }
    while !a.is_empty() && !b.is_empty() {
        let (x, rest_a, dx) = split(a);
        let (y, rest_b, dy) = split(b);
        let cmp = if dx && dy {
            let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else { x.cmp(y) };
        if cmp != Ordering::Equal { return cmp; }
        (a, b) = (rest_a, rest_b);
    }
    a.len().cmp(&b.len())
}

pub fn cmp_names(a: &str, b: &str, numeric: bool) -> Ordering {
    let (la, lb) = (a.to_lowercase(), b.to_lowercase());
    let base = if numeric { natural(&la, &lb) } else { la.cmp(&lb) };
    base.then_with(|| b.cmp(a))
}

/// The order key includes the ordered sequence of hashes. Keep only the permutation
/// until it changes, so scrolling never needs a new hash map of the entire library.
pub(crate) fn indices(all: &[&Torrent], sorted: &[&Torrent]) -> Vec<usize> {
    let by_hash: std::collections::HashMap<_, _> = all.iter().enumerate()
        .map(|(i, t)| (t.info_hash.as_str(), i)).collect();
    sorted.iter().map(|t| by_hash[t.info_hash.as_str()]).collect()
}

pub(crate) fn update_rows(rows: &mut Vec<String>, visible: &[&Torrent]) {
    rows.truncate(visible.len());
    for (row, t) in rows.iter_mut().zip(visible) {
        if *row != t.info_hash { row.clone_from(&t.info_hash); }
    }
    rows.extend(visible[rows.len()..].iter().map(|t| t.info_hash.clone()));
}

/// The tab's torrents in the order of `key` (`sorted` of List.tsx).
pub fn sorted<'a>(list: &[&'a Torrent], kind: Kind, key: SortKey) -> Vec<&'a Torrent> {
    let mut v: Vec<&Torrent> = list.to_vec();
    let by = |v: &mut Vec<&Torrent>, f: &dyn Fn(&Torrent) -> f64| {
        v.sort_by(|a, b| {
            f(b).partial_cmp(&f(a))
                .unwrap_or(Ordering::Equal)
                .then_with(|| cmp_names(&a.name, &b.name, false))
        })
    };
    match key {
        SortKey::Name => v.sort_by(|a, b| cmp_names(&a.name, &b.name, true)),
        SortKey::Speed => by(&mut v, &|t| match kind {
            Kind::Intake => t.down_bps as f64 * 1e3 + t.up_bps as f64,
            Kind::Air => t.up_bps as f64,
        }),
        SortKey::Size => by(&mut v, &|t| match kind {
            Kind::Intake => t.selected_bytes as f64,
            Kind::Air => t.total_bytes as f64,
        }),
        // How far each has come in its life: the downloads by their share, then, past 100 %,
        // what is whole by the copies it gave away.
        SortKey::Progress => by(&mut v, &|t| {
            let share = share_of(t).0;
            if share < 1. { share } else { 1. + copies(t) }
        }),
        SortKey::Added => by(&mut v, &|t| t.added_unix as f64),
        SortKey::Ratio => by(&mut v, &copies),
        SortKey::Col(c) => v.sort_by(|a, b| {
            let o = table::cmp(c, a, b);
            let o = if c.first_desc() { o.reverse() } else { o };
            o.then_with(|| cmp_names(&a.name, &b.name, false))
        }),
        SortKey::State => match kind {
            // Unfinished in queue order first, then the finished ones, newest first.
            Kind::Intake => v.sort_by(|a, b| {
                if a.finished != b.finished {
                    return if a.finished {
                        Ordering::Greater
                    } else {
                        Ordering::Less
                    };
                }
                if !a.finished {
                    return a.queue_pos.unwrap_or(0).cmp(&b.queue_pos.unwrap_or(0));
                }
                b.finished_unix
                    .unwrap_or(0)
                    .cmp(&a.finished_unix.unwrap_or(0))
            }),
            Kind::Air => v.sort_by(|a, b| {
                order_of(a.state)
                    .cmp(&order_of(b.state))
                    .then_with(|| b.up_bps.cmp(&a.up_bps))
                    .then_with(|| cmp_names(&a.name, &b.name, false))
            }),
        },
    }
    v
}

/// When the order is worth working out again: for the keys that do not move with the speeds,
/// whenever a state, the set or the queue changes; for the others, every five seconds or when
/// the set grows or shrinks. So rows do not jump while speeds wiggle.
pub fn order_key(list: &[&Torrent], key: SortKey, now_unix: u64) -> u64 {
    let mut h = DefaultHasher::new();
    match key {
        SortKey::State | SortKey::Name | SortKey::Added | SortKey::Size => {
            for t in list {
                t.info_hash.hash(&mut h);
                t.name.hash(&mut h);
                t.selected_bytes.hash(&mut h);
                t.total_bytes.hash(&mut h);
                t.added_unix.hash(&mut h);
                t.finished_unix.hash(&mut h);
                (t.state as u8).hash(&mut h);
                t.queue_pos.hash(&mut h);
                t.finished.hash(&mut h);
            }
        }
        _ => {
            // List.tsx keys these on the count alone; the set itself is cheap and keeps a
            // swapped torrent from going missing until the next tick.
            for t in list {
                t.info_hash.hash(&mut h);
            }
            (now_unix / 5).hash(&mut h);
        }
    }
    h.finish()
}

/// The filter chips of a tab, in their order (`filters` of List.tsx). Air has no "done".
pub fn filters(kind: Kind) -> &'static [Filter] {
    match kind {
        Kind::Air => &[
            Filter::All,
            Filter::Active,
            Filter::Waiting,
            Filter::Attention,
        ],
        Kind::Intake => &[
            Filter::All,
            Filter::Active,
            Filter::Waiting,
            Filter::Done,
            Filter::Attention,
        ],
    }
}

pub fn filter_label(kind: Kind, f: Filter) -> &'static str {
    match (kind, f) {
        (_, Filter::All) => L("All", "Все"),
        (Kind::Air, Filter::Active) => L("Seeding", "Отдают"),
        (Kind::Air, Filter::Waiting) => L("Stopped", "Стоят"),
        (Kind::Intake, Filter::Active) => L("Downloading", "Качаются"),
        (Kind::Intake, Filter::Waiting) => L("Stopped", "Стоят"),
        (_, Filter::Done) => L("Completed", "Завершены"),
        (_, Filter::Attention) => L("Errors", "Ошибки"),
    }
}

/// What "Completed" holds, in both looks and the Web API: all of it is downloaded, and looked at
/// in this run.
fn downloaded(t: &Torrent) -> bool {
    t.finished && !crate::views::classic::unverified(t)
}

/// Whether a torrent is in a filter's group. A filter the tab has not (Done on Air) passes
/// nothing, as `filters()[mode].find(..)` would fall back to all; it never comes up there.
pub fn passes(kind: Kind, f: Filter, t: &Torrent) -> bool {
    use StateName as S;
    match (kind, f) {
        (_, Filter::All) => true,
        (Kind::Air, Filter::Active) => matches!(t.state, S::Seeding | S::Checking),
        // One stopped at its own limit stands too: Air has no group «Done».
        (Kind::Air, Filter::Waiting) => {
            matches!(t.state, S::Paused | S::WaitingAdapter | S::Done)
        }
        (Kind::Air, Filter::Done) => true,
        // A finished one is not among the completed while its files are checked, or at a start
        // before it is opened (issue #24): it is with the others that are, as in Classic.
        (Kind::Intake, Filter::Active) => {
            t.state == S::Checking || !t.finished && matches!(t.state, S::Downloading | S::Moving)
        }
        (Kind::Intake, Filter::Waiting) => {
            t.state == S::Loading
                || crate::present::check_paused(t)
                || !t.finished && matches!(t.state, S::Queued | S::Paused | S::WaitingNetwork)
        }
        (Kind::Intake, Filter::Done) => downloaded(t),
        (_, Filter::Attention) => t.state == S::Error,
    }
}

/// The choices of the sort select (`sorts` of List.tsx); Air has no "by progress".
pub fn sorts(kind: Kind) -> Vec<SortKey> {
    [
        SortKey::State,
        SortKey::Name,
        SortKey::Speed,
        SortKey::Size,
        SortKey::Progress,
        SortKey::Ratio,
        SortKey::Added,
    ]
    .into_iter()
    .filter(|k| kind == Kind::Intake || *k != SortKey::Progress)
    .collect()
}

pub fn sort_label(k: SortKey) -> &'static str {
    match k {
        SortKey::State => L("By state", "по состоянию"),
        SortKey::Name => L("By name", "по названию"),
        SortKey::Speed => L("By speed", "по скорости"),
        SortKey::Size => L("By size", "по размеру"),
        SortKey::Progress => L("By progress", "по готовности"),
        SortKey::Ratio => L("By amount shared", "по отданному"),
        SortKey::Added => L("By date added", "по дате добавления"),
        SortKey::Col(c) => match c {
            Column::Down => L("By download speed", "по приёму"),
            Column::Up => L("By upload speed", "по отдаче"),
            Column::Day => L("By sent in 24 hours", "по отданному за сутки"),
            Column::Peers => L("By peers", "по пирам"),
            Column::Seeds => L("By seeds", "по сидам"),
            Column::Uploaded => L("By bytes sent", "по объёму отданного"),
            Column::Downloaded => L("By bytes received", "по скачанному"),
            Column::Left => L("By bytes left", "по остатку"),
            Column::Eta => L("By time left", "по времени до конца"),
            Column::Category => L("By category", "по категории"),
            Column::Tags => L("By tags", "по меткам"),
            Column::Tracker => L("By tracker", "по трекеру"),
            Column::TrackerStatus => L("By tracker status", "по статусу трекера"),
            Column::Folder => L("By folder", "по папке"),
            Column::Finished => L("By date completed", "по дате скачивания"),
            Column::Seeding => L("By time seeding", "по времени раздачи"),
            Column::Limits => L("By limits", "по пределам"),
            Column::Availability => L("By availability", "по доступности"),
            c => c.label(),
        },
    }
}

/// The same in a list of `scope`: where downloads are, the order by state is the queue's.
pub fn sort_label_in(scope: Option<Kind>, k: SortKey) -> &'static str {
    match k {
        SortKey::State if scope != Some(Kind::Air) => L("By state and queue", "по состоянию и очереди"),
        k => sort_label(k),
    }
}

/// What a click on the heading of `c` sorts by in a list of `scope`: the menu's own line where
/// there is one that means the same.
pub fn key_of(c: Column, scope: Option<Kind>) -> SortKey {
    match c {
        Column::Name => SortKey::Name,
        Column::Status => SortKey::State,
        Column::Size => SortKey::Size,
        Column::Added => SortKey::Added,
        Column::Ratio => SortKey::Ratio,
        // Everything in Air is whole: there only the copies tell one from another.
        Column::Progress if scope == Some(Kind::Air) => SortKey::Ratio,
        Column::Progress => SortKey::Progress,
        Column::Down if scope == Some(Kind::Intake) => SortKey::Speed,
        Column::Up if scope == Some(Kind::Air) => SortKey::Speed,
        c => SortKey::Col(c),
    }
}

/// Whether the heading of `c` carries the mark of the order `by`: its own key, and what the menu
/// sorts by when `c` is where that is seen («по скорости» of one list is both speeds together,
/// the copies are in the progress cell while they have no column of their own).
pub fn marked(c: Column, scope: Option<Kind>, by: SortKey, ratio_shown: bool) -> bool {
    by == key_of(c, scope)
        || match by {
            SortKey::Speed => scope.is_none() && matches!(c, Column::Down | Column::Up),
            SortKey::Ratio => c == Column::Progress && !ratio_shown,
            _ => false,
        }
}

/// `sorted_in` the way `order` runs: turned round, the last one first.
pub fn ordered<'a>(list: &[&'a Torrent], scope: Option<Kind>, order: Order) -> Vec<&'a Torrent> {
    let mut v = sorted_in(list, scope, order.by);
    if order.turned {
        v.reverse();
    }
    v
}

/// The rows of `sorted` under the headings of `by`: the rows, the group of each and the groups'
/// names. The states are few here, as the order «по состоянию» has them: trouble, what is on its
/// way (the queue and all), what is given away, what was stopped; the other way round when the
/// order is `turned`. A heading for each of the ten states would stand over a row or two.
pub fn gathered<'a>(
    sorted: &[&'a Torrent],
    by: GroupBy,
    turned: bool,
    now: u64,
) -> (Vec<&'a Torrent>, Vec<usize>, Vec<String>) {
    if by != GroupBy::Status {
        return groups::gather(sorted, by, now);
    }
    groups::gather_by(sorted, |t| {
        let (place, name) = state_group(t);
        (if turned { 5 - place } else { place }, name.to_owned())
    })
}

/// The heading a torrent stands under in the order «по состоянию», and that heading's place.
pub fn state_group(t: &Torrent) -> (u8, &'static str) {
    match t.state {
        StateName::Error => (0, errors_heading()),
        // Nobody stopped it: a file from a link (issue #46) is here, and that is all.
        _ if rests(t) => (5, L("Downloaded files", "Скачанные файлы")),
        StateName::Paused | StateName::Done => (4, L("Stopped", "Остановлены")),
        StateName::WaitingAdapter | StateName::WaitingNetwork => {
            (3, L("Waiting for network", "Ждут сеть"))
        }
        _ if t.kind == Kind::Intake && !t.finished => (1, L("Downloading", "Качаются")),
        _ => (2, L("Seeding", "Раздаются")),
    }
}

/// The one heading in red.
pub fn errors_heading() -> &'static str {
    L("Errors", "Ошибки")
}

// ---- a list of one network, or of both (the merged tab) ---------------------------------------
//
// `scope` is the network the list is limited to; `None` is the merged tab, where each torrent
// is judged by its own network.

/// `sorted` for a list of `scope`. Merged, «by state» puts trouble first, then the downloads in
/// queue order, then the seeds busiest first, then the finished downloads newest first.
pub fn sorted_in<'a>(list: &[&'a Torrent], scope: Option<Kind>, key: SortKey) -> Vec<&'a Torrent> {
    if let Some(k) = scope {
        return sorted(list, k, key);
    }
    let mut v: Vec<&Torrent> = list.to_vec();
    let rate = |t: &Torrent| -> f64 { (t.down_bps + t.up_bps) as f64 };
    let size = |t: &Torrent| -> f64 {
        match t.kind {
            Kind::Intake => t.selected_bytes as f64,
            Kind::Air => t.total_bytes as f64,
        }
    };
    let group = |t: &Torrent| -> u8 {
        match (t.state, t.kind, t.finished) {
            (StateName::Error, _, _) => 0,
            (_, Kind::Intake, false) => 1,
            (_, Kind::Air, _) => 2,
            (_, Kind::Intake, true) => 3,
        }
    };
    match key {
        SortKey::Speed | SortKey::Size => {
            let f: &dyn Fn(&Torrent) -> f64 = if key == SortKey::Speed { &rate } else { &size };
            v.sort_by(|a, b| {
                f(b).partial_cmp(&f(a))
                    .unwrap_or(Ordering::Equal)
                    .then_with(|| cmp_names(&a.name, &b.name, false))
            });
        }
        SortKey::State => v.sort_by(|a, b| {
            group(a).cmp(&group(b)).then_with(|| match group(a) {
                1 => a.queue_pos.unwrap_or(0).cmp(&b.queue_pos.unwrap_or(0)),
                3 => b
                    .finished_unix
                    .unwrap_or(0)
                    .cmp(&a.finished_unix.unwrap_or(0)),
                _ => order_of(a.state)
                    .cmp(&order_of(b.state))
                    .then_with(|| b.up_bps.cmp(&a.up_bps))
                    .then_with(|| cmp_names(&a.name, &b.name, false)),
            })
        }),
        // Names, progress, dates and amounts mean the same on both networks.
        _ => return sorted(list, Kind::Intake, key),
    }
    v
}

/// `filters` of a list of `scope`; merged, every group.
pub fn filters_in(scope: Option<Kind>) -> &'static [Filter] {
    match scope {
        Some(k) => filters(k),
        None => &[
            Filter::All,
            Filter::Active,
            Filter::Waiting,
            Filter::Done,
            Filter::Attention,
        ],
    }
}

pub fn filter_label_in(scope: Option<Kind>, f: Filter) -> &'static str {
    match (scope, f) {
        (Some(k), f) => filter_label(k, f),
        (None, Filter::Active) => L("Active", "Активные"),
        (None, Filter::Waiting) => L("Stopped", "Стоят"),
        (None, f) => filter_label(Kind::Intake, f),
    }
}

/// `passes` in a list of `scope`; merged, each torrent by its own network, and «Done» is the
/// finished downloads.
pub fn passes_in(scope: Option<Kind>, f: Filter, t: &Torrent) -> bool {
    match (scope, f) {
        (Some(k), f) => passes(k, f, t),
        (None, Filter::Done) => t.kind == Kind::Intake && downloaded(t),
        (None, f) => passes(t.kind, f, t),
    }
}

pub fn sorts_in(scope: Option<Kind>) -> Vec<SortKey> {
    sorts(scope.unwrap_or(Kind::Intake))
}

/// The place in line of each queued torrent, from 1 (`queueNo` of List.tsx).
pub fn queue_numbers(all: &[&Torrent]) -> Vec<(String, u32)> {
    let mut q: Vec<&Torrent> = all
        .iter()
        .copied()
        .filter(|t| t.state == StateName::Queued)
        .collect();
    q.sort_by_key(|t| t.queue_pos.unwrap_or(0));
    // Files from links (issue #46) wait in a line of their own.
    let (mut torrents, mut files) = (0, 0);
    let mut number = |t: &Torrent| {
        let line = if t.direct.is_some() { &mut files } else { &mut torrents };
        *line += 1;
        *line
    };
    q.iter().map(|t| (t.info_hash.clone(), number(t))).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use super::*;

    pub fn torrent(name: &str, kind: Kind, state: StateName) -> Torrent {
        Torrent {
            record: Arc::new(crate::api::TorrentRecord {
                info_hash: name.to_lowercase().replace(' ', "-"),
                name: name.to_owned(),
                original_name: name.to_owned(),
                ..Default::default()
            }),
            kind,
            state,
            check_fraction: None,
            total_bytes: 100,
            selected_bytes: 100,
            progress_bytes: 0,
            uploaded_bytes: 0,
            downloaded_bytes: 0,
            up_bps: 0,
            down_bps: 0,
            eta_secs: None,
            seeders: None,
            leechers: None,
            peers_connected: 0,
            peers: Vec::new(),
            error: None,
            trackers: Vec::new(),
            added_unix: 0,
            finished: false,
            finished_unix: None,
            queue_pos: None,
            ratio_limit: None,
            pause_reason: None,
            paused_with_all: false,
            first_copy_unix: None,
            up_limit_kib: None,
            down_limit_kib: None,
            peer_limit: None,
            seed_time_limit_mins: None,
            seeding_secs: 0,
            forced: false,
            super_seeding: false,
            web_seeds: 0,
            availability: None,
            sequential: false,
            first_last_pieces: false,
            note: None,
            share: crate::api::SeedLimits::default(),
            inactive_limit_mins: None,
            idle_secs: 0,
            stalled_secs: 0,
            running_secs: 0,
            lone_pieces: None,
            share_action: crate::api::ShareAction::Stop,
            share_from: Default::default(),
            limits_hit: Default::default(),
            asked: None,
            auto_tmm: false,
            folder_by_hand: false,
            private: false,
            check: None,
            rest: None,
            file_check: None,
            direct: None,
        }
    }

    /// The search box finds a torrent by either of its hashes (BEP 52), also from a link.
    #[test]
    fn search_by_v1_or_v2_hash() {
        let mut t = torrent("Hybrid", Kind::Intake, StateName::Seeding);
        t.info_hash = "514c76c1f27ec61ca8b37851bcd1cbf0b26cf120".into();
        t.info_hash_v2 =
            Some("518fbaf39b37020c896e8768a967da6d76bbd5ef7a02c761021b65a72c6cfa11".into());
        let hash_matches = |text: &str| super::super::find::Query::new(&text.to_lowercase()).prefix_matches(&t);
        assert!(hash_matches("514C76C1"));
        assert!(hash_matches("518fbaf39b37020c896e8768a967da6d76bbd5ef7a02c761021b65a72c6cfa11"));
        assert!(hash_matches("magnet:?xt=urn:btmh:1220518fbaf39b37&dn=x"));
        assert!(hash_matches("xt=urn:btih:514c76c1f27e"));
        assert!(!hash_matches("514c7"), "too short");
        assert!(!hash_matches("hybrid"));
        assert!(!hash_matches("518fbb"));
    }

    fn names(v: &[&Torrent]) -> Vec<String> {
        v.iter().map(|t| t.name.clone()).collect()
    }

    #[test]
    fn air_puts_trouble_first_then_the_busiest() {
        let mut a = torrent("b seeding slow", Kind::Air, StateName::Seeding);
        a.up_bps = 10;
        let mut b = torrent("a seeding fast", Kind::Air, StateName::Seeding);
        b.up_bps = 99;
        let c = torrent("paused one", Kind::Air, StateName::Paused);
        let d = torrent("broken", Kind::Air, StateName::Error);
        let list = [&a, &b, &c, &d];
        let got = sorted(&list, Kind::Air, SortKey::State);
        assert_eq!(
            names(&got),
            ["broken", "a seeding fast", "b seeding slow", "paused one"]
        );
    }

    #[test]
    fn intake_follows_the_queue_then_the_newest_finished() {
        let mut q1 = torrent("q1", Kind::Intake, StateName::Queued);
        q1.queue_pos = Some(1);
        let mut q0 = torrent("q0", Kind::Intake, StateName::Downloading);
        q0.queue_pos = Some(0);
        let mut old = torrent("old", Kind::Intake, StateName::Done);
        old.finished = true;
        old.finished_unix = Some(10);
        let mut new = torrent("new", Kind::Intake, StateName::Seeding);
        new.finished = true;
        new.finished_unix = Some(20);
        let list = [&old, &q1, &new, &q0];
        let got = sorted(&list, Kind::Intake, SortKey::State);
        assert_eq!(names(&got), ["q0", "q1", "new", "old"]);
    }

    #[test]
    fn names_sort_numbers_as_numbers() {
        let a = torrent("Part 10", Kind::Air, StateName::Seeding);
        let b = torrent("part 2", Kind::Air, StateName::Seeding);
        let c = torrent("Alpha", Kind::Air, StateName::Seeding);
        let list = [&a, &b, &c];
        assert_eq!(
            names(&sorted(&list, Kind::Air, SortKey::Name)),
            ["Alpha", "part 2", "Part 10"]
        );
    }

    #[test]
    fn speed_on_intake_weighs_the_download_first() {
        let mut a = torrent("up only", Kind::Intake, StateName::Seeding);
        a.up_bps = 5_000_000;
        let mut b = torrent("down", Kind::Intake, StateName::Downloading);
        b.down_bps = 10_000;
        let list = [&a, &b];
        assert_eq!(
            names(&sorted(&list, Kind::Intake, SortKey::Speed)),
            ["down", "up only"]
        );
    }

    #[test]
    fn renamed_or_resized_torrents_refresh_the_order_without_a_state_change() {
        let mut a = torrent("Part 3", Kind::Intake, StateName::Downloading);
        let b = torrent("Part 12", Kind::Intake, StateName::Downloading);
        let before = order_key(&[&a, &b], SortKey::Name, 1);
        a.name = "Part 25".into();
        assert_ne!(before, order_key(&[&a, &b], SortKey::Name, 1));
        let sizes = order_key(&[&a, &b], SortKey::Size, 1);
        a.selected_bytes += 1;
        assert_ne!(sizes, order_key(&[&a, &b], SortKey::Size, 1));
        let rows = [&a, &b];
        assert_eq!(indices(&rows, &sorted(&rows, Kind::Intake, SortKey::Name)), [1, 0]);
    }

    #[test]
    fn the_order_stays_while_speeds_change() {
        let mut a = torrent("a", Kind::Air, StateName::Seeding);
        let b = torrent("b", Kind::Air, StateName::Seeding);
        let k1 = order_key(&[&a, &b], SortKey::State, 100);
        a.up_bps = 12345;
        assert_eq!(k1, order_key(&[&a, &b], SortKey::State, 107));
        a.state = StateName::Paused;
        assert_ne!(k1, order_key(&[&a, &b], SortKey::State, 100));
        let s1 = order_key(&[&a, &b], SortKey::Speed, 100);
        assert_eq!(s1, order_key(&[&a, &b], SortKey::Speed, 104));
        assert_ne!(s1, order_key(&[&a, &b], SortKey::Speed, 105));
    }

    #[test]
    fn progress_goes_on_past_a_hundred_percent_by_the_copies() {
        let of = |name: &str, kind, have: u64, sent: u64| {
            let mut t = torrent(name, kind, StateName::Downloading);
            t.progress_bytes = have;
            t.uploaded_bytes = sent;
            t
        };
        let (half, done, seed) = (
            of("half", Kind::Intake, 50, 900),
            of("done", Kind::Intake, 100, 40),
            of("seed", Kind::Air, 100, 360),
        );
        let list = [&half, &done, &seed];
        let order = |by, turned| names(&ordered(&list, None, Order { by, turned }));
        assert_eq!(order(SortKey::Progress, false), ["seed", "done", "half"]);
        assert_eq!(order(SortKey::Progress, true), ["half", "done", "seed"]);
        // A column of its own: the biggest first, the other way round when turned.
        let sent = SortKey::Col(Column::Uploaded);
        assert_eq!(order(sent, false), ["half", "seed", "done"]);
        assert_eq!(order(sent, true), ["done", "seed", "half"]);
    }

    #[test]
    fn a_heading_and_the_sort_menu_mean_the_same_order() {
        for scope in [None, Some(Kind::Air), Some(Kind::Intake)] {
            // Every line of the menu is marked on some heading.
            for key in sorts_in(scope) {
                let on = |c: &&Column| marked(**c, scope, key, false);
                assert!(
                    crate::layout::ListTable::ALL.iter().any(|c| on(&c)),
                    "{scope:?} {key:?}"
                );
            }
            // And a click on a heading marks that very heading.
            for c in crate::layout::ListTable::ALL {
                assert!(marked(c, scope, key_of(c, scope), true), "{scope:?} {c:?}");
            }
        }
        assert_eq!(key_of(Column::Up, Some(Kind::Air)), SortKey::Speed);
        assert_eq!(key_of(Column::Up, None), SortKey::Col(Column::Up));
        assert!(marked(Column::Down, None, SortKey::Speed, true));
    }

    #[test]
    fn the_headings_of_states_start_with_trouble() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(crate::i18n::Lang::En);
        let a = torrent("a", Kind::Air, StateName::Seeding);
        let b = torrent("b", Kind::Intake, StateName::Paused);
        let c = torrent("c", Kind::Air, StateName::Error);
        let d = torrent("d", Kind::Intake, StateName::Downloading);
        let e = torrent("e", Kind::Intake, StateName::Queued);
        let (rows, of, heads) = gathered(&[&a, &b, &c, &e, &d], GroupBy::Status, false, 0);
        assert_eq!(heads, ["Errors", "Downloading", "Seeding", "Stopped"]);
        // Within a group the order is the list's own: the queue's.
        assert_eq!(names(&rows), ["c", "e", "d", "a", "b"]);
        assert_eq!(of, [0, 1, 1, 2, 3]);
        let heads = gathered(&[&a, &b, &c], GroupBy::Status, true, 0).2;
        assert_eq!(heads, ["Stopped", "Seeding", "Errors"]);
    }

    #[test]
    fn filters_split_the_tab_by_state() {
        let mut done = torrent("d", Kind::Intake, StateName::Seeding);
        done.finished = true;
        let q = torrent("q", Kind::Intake, StateName::Queued);
        assert!(passes(Kind::Intake, Filter::Done, &done));
        assert!(!passes(Kind::Intake, Filter::Waiting, &done));
        assert!(passes(Kind::Intake, Filter::Waiting, &q));
        let w = torrent("w", Kind::Air, StateName::WaitingAdapter);
        assert!(passes(Kind::Air, Filter::Waiting, &w));
        // Air has no group «Done»: a torrent stopped at its limit stands.
        let stopped = torrent("s", Kind::Air, StateName::Done);
        assert!(passes(Kind::Air, Filter::Waiting, &stopped));
        assert!(!filters(Kind::Air).contains(&Filter::Done));
        assert!(!sorts(Kind::Air).contains(&SortKey::Progress));
        assert!(sorts(Kind::Intake).contains(&SortKey::Progress));
    }

    /// "Completed" is what is downloaded and looked at in this run, as in Classic and the Web API
    /// (issues #24 and #39): a finished download being checked, or not opened yet, is with the
    /// others that are. None of them is in no group at all.
    #[test]
    fn completed_is_only_what_is_downloaded() {
        use StateName::*;
        let groups = |t: &Torrent| -> Vec<Filter> {
            let all = [Filter::Active, Filter::Waiting, Filter::Done, Filter::Attention];
            all.into_iter().filter(|f| passes(Kind::Intake, *f, t)).collect()
        };
        let mut t = torrent("t", Kind::Intake, Seeding);
        t.finished = true;
        for (state, group) in [
            (Seeding, Filter::Done),
            (Queued, Filter::Done),
            (Paused, Filter::Done),
            (Done, Filter::Done),
            (Moving, Filter::Done),
            (Checking, Filter::Active),
            (Loading, Filter::Waiting),
        ] {
            t.state = state;
            assert_eq!(groups(&t), [group], "{state:?}");
            let classic = crate::views::classic::Status::Completed.passes(&t);
            assert_eq!(classic, group == Filter::Done, "the same in Classic, {state:?}");
        }
        // Its check was paused midway: not looked at to the end.
        t.state = Paused;
        t.check = Some(crate::api::CheckRow { phase: crate::api::CheckPhase::Waiting, file: None });
        assert_eq!(groups(&t), [Filter::Waiting]);
    }

    #[test]
    fn the_merged_list_puts_trouble_then_downloads_then_seeds_then_the_finished() {
        let err = torrent("err", Kind::Air, StateName::Error);
        let mut dl = torrent("dl", Kind::Intake, StateName::Downloading);
        dl.queue_pos = Some(1);
        let mut seed = torrent("seed", Kind::Air, StateName::Seeding);
        seed.up_bps = 10;
        let mut done = torrent("done", Kind::Intake, StateName::Seeding);
        done.finished = true;
        let v = sorted_in(&[&done, &seed, &dl, &err], None, SortKey::State);
        assert_eq!(names(&v), vec!["err", "dl", "seed", "done"]);
        // Each torrent by its own network: an Air seed is active, the finished download done.
        assert!(passes_in(None, Filter::Active, &seed));
        assert!(passes_in(None, Filter::Done, &done));
        assert!(!passes_in(None, Filter::Done, &seed));
        assert_eq!(filters_in(None).len(), 5);
        assert!(sorts_in(None).contains(&SortKey::Progress));
        // A network's own list is as before.
        assert_eq!(
            names(&sorted_in(&[&seed, &err], Some(Kind::Air), SortKey::State)),
            vec!["err", "seed"]
        );
    }

    #[test]
    fn queue_numbers_count_only_the_queued() {
        let mut a = torrent("a", Kind::Intake, StateName::Queued);
        a.queue_pos = Some(5);
        let mut b = torrent("b", Kind::Intake, StateName::Queued);
        b.queue_pos = Some(3);
        let mut c = torrent("c", Kind::Intake, StateName::Downloading);
        c.queue_pos = Some(0);
        let q = queue_numbers(&[&a, &b, &c]);
        assert_eq!(q, vec![("b".to_owned(), 1), ("a".to_owned(), 2)]);
    }

    #[test]
    fn share_reaches_toward_the_ratio_limit() {
        let mut t = torrent("t", Kind::Intake, StateName::Seeding);
        t.progress_bytes = 100;
        t.uploaded_bytes = 50;
        t.finished = true;
        t.ratio_limit = Some(2.0);
        let (share, seed) = share_of(&t);
        assert!((share - 1.0).abs() < 1e-9);
        assert!((seed.unwrap() - 0.25).abs() < 1e-9);
    }
}
