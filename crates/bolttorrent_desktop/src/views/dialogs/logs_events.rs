//! What the journal's first page shows: the engine's events by the day, the newest first. What
//! happened again and again on one day is one line with the number of times, and one tracker
//! that failed for ten torrents is one line too; a press on the number shows each of them.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;

use crate::{
    api::{EngineEvent, EventKind},
    format::{self, local},
    i18n::L,
    present::event_text,
};

/// Which events are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    All,
    /// What came in: added, downloaded, checked, removed.
    Downloads,
    /// What went out: copies, spells of uploading, limits.
    Seeding,
    /// What went wrong, and the adapter's coming back.
    Problems,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::All, Sort::Downloads, Sort::Seeding, Sort::Problems];

    pub fn label(self) -> &'static str {
        match self {
            Sort::All => L("All", "Все"),
            Sort::Downloads => L("Downloading", "Скачивание"),
            Sort::Seeding => L("Seeding", "Раздача"),
            Sort::Problems => L("Problems", "Ошибки"),
        }
    }

    pub fn has(self, kind: EventKind) -> bool {
        let of = match kind {
            EventKind::Added
            | EventKind::DownloadDone
            | EventKind::CheckDone
            | EventKind::Removed => Sort::Downloads,
            EventKind::FirstCopy
            | EventKind::Copies
            | EventKind::Upload
            | EventKind::RatioReached => Sort::Seeding,
            EventKind::AdapterLost
            | EventKind::AdapterBack
            | EventKind::PortFallback
            | EventKind::TrackerError
            | EventKind::TorrentError
            | EventKind::SessionError => Sort::Problems,
        };
        self == Sort::All || self == of
    }
}

/// One line: an event, or several of one day that say the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The newest first, never empty.
    pub events: Vec<EngineEvent>,
}

impl Entry {
    pub fn newest(&self) -> &EngineEvent {
        &self.events[0]
    }

    pub fn ids(&self) -> Vec<u64> {
        self.events.iter().map(|e| e.id).collect()
    }

    /// What the line is known by while it grows: its oldest event.
    pub fn key(&self) -> u64 {
        self.events.last().map_or(0, |e| e.id)
    }

    /// How many torrents it is about.
    fn torrents(&self) -> usize {
        self.events.iter().filter_map(whose).collect::<HashSet<_>>().len()
    }

    /// The name in front of the words: the torrent's, or how many there are.
    pub fn name(&self) -> Option<String> {
        match self.torrents() {
            0 => None,
            1 => self.newest().name.clone(),
            n => Some(crate::i18n::count(
                n as u64,
                ["torrent", "torrents"],
                ["раздача", "раздачи", "раздач"],
            )),
        }
    }

    /// The torrent it leads to: only when it is about one.
    pub fn hash(&self) -> Option<&str> {
        (self.torrents() <= 1).then(|| self.newest().info_hash.as_deref())?
    }

    /// What unfolds it: "3 times", or, when it was once for each torrent, "which".
    pub fn times(&self) -> Option<String> {
        let n = self.events.len();
        if n < 2 {
            return None;
        }
        let one_each = self.torrents() == n;
        Some(if one_each {
            L("which", "какие").to_owned()
        } else {
            crate::i18n::count(n as u64, ["time", "times"], ["раз", "раза", "раз"])
        })
    }
}

fn whose(e: &EngineEvent) -> Option<&str> {
    e.info_hash.as_deref().or(e.name.as_deref())
}

/// The lines of one day.
#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    pub lines: Vec<Entry>,
}

/// The events (newest first, as the engine keeps them) by the local day, with the alike ones of
/// a day in one line where the newest of them stands.
pub fn days(events: &[&EngineEvent]) -> Vec<Day> {
    let mut out: Vec<Day> = Vec::new();
    // What a line of this day says → its place.
    let mut at: HashMap<(KindKey, Option<&str>, &str), usize> = HashMap::new();
    for e in events {
        let date = local(e.at_unix).date_naive();
        if out.last().is_none_or(|d| d.date != date) {
            out.push(Day { date, lines: Vec::new() });
            at.clear();
        }
        let Some(day) = out.last_mut() else {
            continue;
        };
        // A tracker is one thing, however many torrents asked it.
        let who = if e.kind == EventKind::TrackerError { None } else { whose(e) };
        let key = (KindKey(e.kind), who, e.text.as_str());
        match at.get(&key) {
            Some(&i) => day.lines[i].events.push((*e).clone()),
            None => {
                at.insert(key, day.lines.len());
                day.lines.push(Entry { events: vec![(*e).clone()] });
            }
        }
    }
    out
}

/// A kind that can be a key.
#[derive(Clone, Copy, PartialEq, Eq)]
struct KindKey(EventKind);

impl std::hash::Hash for KindKey {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        std::mem::discriminant(&self.0).hash(h);
    }
}

/// "Today", "Yesterday", "Sun, 20 Dec".
pub fn day_name(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        0 => L("Today", "Сегодня").to_owned(),
        1 => L("Yesterday", "Вчера").to_owned(),
        _ => format::day(date),
    }
}

/// The events of a sort that match the search (name or text), newest first as the engine keeps
/// them.
pub fn filter<'a>(events: &[&'a EngineEvent], sort: Sort, q: &str) -> Vec<&'a EngineEvent> {
    let needle = q.trim().to_lowercase();
    events
        .iter()
        .copied()
        .filter(|e| sort.has(e.kind))
        .filter(|e| {
            needle.is_empty()
                || e.text.to_lowercase().contains(&needle)
                || event_text(e).to_lowercase().contains(&needle)
                || e.name
                    .as_deref()
                    .is_some_and(|n| n.to_lowercase().contains(&needle))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn at(day: u32, hour: u32) -> u64 {
        use chrono::TimeZone as _;
        chrono::Local.with_ymd_and_hms(2026, 12, day, hour, 0, 0).unwrap().timestamp() as u64
    }

    fn event(id: u64, at_unix: u64, kind: EventKind, name: Option<&str>, text: &str) -> EngineEvent {
        EngineEvent {
            id,
            at_unix,
            kind,
            info_hash: name.map(str::to_lowercase),
            name: name.map(str::to_owned),
            text: text.into(),
            scope: None,
            hidden: false,
        }
    }

    #[test]
    fn a_day_says_the_same_thing_once() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        use EventKind::*;
        let list = [
            event(9, at(22, 9), AdapterBack, None, "back"),
            event(8, at(22, 8), AdapterLost, None, "lost"),
            event(7, at(22, 7), DownloadDone, Some("Kino"), "done"),
            event(6, at(22, 6), AdapterBack, None, "back"),
            event(5, at(22, 5), AdapterLost, None, "lost"),
            event(4, at(21, 23), AdapterLost, None, "lost"),
            event(3, at(21, 22), TrackerError, Some("A"), "t.org · timeout"),
            event(2, at(21, 22), TrackerError, Some("B"), "t.org · timeout"),
            event(1, at(21, 21), DownloadDone, Some("B"), "done"),
        ];
        let days = days(&list.iter().collect::<Vec<_>>());
        let ids = |d: &Day| d.lines.iter().map(Entry::ids).collect::<Vec<_>>();
        assert_eq!(days.len(), 2);
        assert_eq!(ids(&days[0]), [vec![9, 6], vec![8, 5], vec![7]]);
        assert_eq!(ids(&days[1]), [vec![4], vec![3, 2], vec![1]], "another day is another line");
        let lost = &days[0].lines[1];
        assert_eq!((lost.key(), lost.times().as_deref(), lost.name()), (5, Some("2 раза"), None));
        assert_eq!(days[0].lines[2].hash(), Some("kino"));
        assert_eq!(days[0].lines[2].times(), None);
        let tracker = &days[1].lines[1];
        assert_eq!(tracker.name().as_deref(), Some("2 раздачи"));
        assert_eq!((tracker.hash(), tracker.times().as_deref()), (None, Some("какие")));
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        assert_eq!(day_name(days[1].date, today), "Вчера");
    }

    #[test]
    fn a_sort_and_a_word_narrow_the_list() {
        use EventKind::*;
        let list = [
            event(3, 30, TrackerError, Some("Debian"), "timeout"),
            event(2, 20, DownloadDone, Some("Debian"), "done"),
            event(1, 10, Upload, Some("Arch"), "bytes=1;secs=1;peers=1"),
        ];
        let all: Vec<&EngineEvent> = list.iter().collect();
        let ids = |sort, q| filter(&all, sort, q).iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(ids(Sort::All, " DEBIAN "), [3, 2]);
        assert_eq!(ids(Sort::Problems, "debian"), [3]);
        assert_eq!(ids(Sort::Downloads, ""), [2]);
        assert_eq!(ids(Sort::Seeding, ""), [1]);
    }
}
