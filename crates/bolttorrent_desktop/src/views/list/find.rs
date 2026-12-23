//! What the search box and the tracker filters let through, as plain functions over torrents
//! (qBittorrent 5.3: the search also matches an info hash; the tracker filter has "Trackerless",
//! "Tracker error", "Other error" and "Warning" above the hosts).

use std::collections::BTreeMap;

use crate::{api::Torrent, i18n::L};

use super::{query, sort::cmp_names};

/// Parse pasted magnets, hash prefixes and conditions (`query`) once per edit, not once per
/// torrent.
pub(crate) struct Query<'a> {
    text: &'a str,
    prefix: Option<&'a str>,
    partial_hash: bool,
    parsed: query::Parsed,
    now: u64,
}

impl<'a> Query<'a> {
    /// Callers already trim and lowercase the query once per frame.
    pub(crate) fn new(text: &'a str) -> Self {
        let hash = text.rsplit_once("btmh:1220").or_else(|| text.rsplit_once("btih:"))
            .map_or(text, |(_, h)| h).split(['&', ' ']).next().unwrap_or_default();
        let prefix = (hash.len() >= 6 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash);
        let now = crate::clock::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self { text, prefix, partial_hash: hash == text, parsed: query::parse(text), now }
    }

    /// The name has every word (in any order) and none of those with a minus, and the torrent
    /// meets every condition.
    fn parts_match(&self, t: &Torrent, name: &str) -> bool {
        let p = &self.parsed;
        p.terms.iter().all(|x| x.matches(t, self.now))
            && p.words.iter().all(|w| name.contains(w.as_str()))
            && !p.not.iter().any(|w| name.contains(w.as_str()))
    }

    pub(super) fn prefix_matches(&self, t: &Torrent) -> bool {
        self.prefix.is_some_and(|q| t.hash_prefix(q))
    }

    pub(crate) fn matches(&self, t: &Torrent) -> bool {
        if self.text.is_empty() || self.prefix_matches(t)
            || (self.partial_hash && self.prefix.is_some_and(|q| t.info_hash.as_bytes().windows(q.len()).any(|s| s.eq_ignore_ascii_case(q.as_bytes()))))
        {
            return true;
        }
        let name = t.name.to_lowercase();
        name.contains(self.text) || self.parts_match(t, &name)
    }
}

#[cfg(test)]
fn search_matches(t: &Torrent, q: &str) -> bool { Query::new(q).matches(t) }

/// A line of the tracker filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackerFilter {
    /// Torrents without any tracker.
    Trackerless,
    /// Torrents none of whose trackers works (issue #36): the column's «Not working».
    NotWorking,
    /// A tracker answered with a failure reason (refused the torrent, the key, …).
    TrackerError,
    /// A tracker could not be reached or answered nonsense.
    OtherError,
    /// A tracker answered with a warning message.
    Warning,
    /// The torrents that announce to a site (`bt4.example.net` → `example.net`).
    Site(String),
}

/// `tracker returned failure. Failure reason: …` is what the tracker said itself; everything
/// else (timeouts, names that do not resolve, HTTP errors) is "other".
pub fn is_tracker_failure(error: &str) -> bool {
    error.to_ascii_lowercase().contains("failure reason")
}

impl TrackerFilter {
    pub fn passes(&self, t: &Torrent) -> bool {
        match self {
            TrackerFilter::Trackerless => t.trackers.is_empty(),
            TrackerFilter::NotWorking => {
                crate::present::tracker_summary(&t.trackers).state
                    == crate::present::TrackerState::NotWorking
            }
            TrackerFilter::TrackerError => t
                .trackers
                .iter()
                .any(|x| x.error.as_deref().is_some_and(is_tracker_failure)),
            TrackerFilter::OtherError => t
                .trackers
                .iter()
                .any(|x| x.error.as_deref().is_some_and(|e| !is_tracker_failure(e))),
            TrackerFilter::Warning => t
                .trackers
                .iter()
                .any(|x| x.error.is_none() && x.warning.is_some()),
            TrackerFilter::Site(s) => t
                .trackers
                .iter()
                .any(|x| crate::views::classic::site(&x.host) == *s),
        }
    }

    pub fn label(&self) -> String {
        match self {
            TrackerFilter::Trackerless => L("Trackerless", "Без трекера").to_owned(),
            TrackerFilter::NotWorking => L("No tracker works", "Трекеры не работают").to_owned(),
            TrackerFilter::TrackerError => L("Tracker error", "Ошибка трекера").to_owned(),
            TrackerFilter::OtherError => L("Other error", "Другая ошибка").to_owned(),
            TrackerFilter::Warning => L("Warning", "Предупреждение").to_owned(),
            TrackerFilter::Site(s) => s.clone(),
        }
    }

    /// The icon of its line (`icons/<name>.svg`).
    pub fn icon(&self) -> &'static str {
        match self {
            TrackerFilter::Trackerless => "circle-dashed",
            TrackerFilter::NotWorking => "unplug",
            TrackerFilter::TrackerError => "server-off",
            TrackerFilter::OtherError => "circle-alert",
            TrackerFilter::Warning => "octagon-alert",
            TrackerFilter::Site(_) => "globe",
        }
    }
}

/// The lines of the tracker filter with their counts: the groups (qBittorrent's four and «none
/// works»), then the sites, the busiest first, at most `sites`, and the chosen one wherever
/// it stands: a filter that works must be there to switch off.
pub fn tracker_groups(
    all: &[&Torrent],
    sites: usize,
    chosen: Option<&TrackerFilter>,
) -> Vec<(TrackerFilter, usize)> {
    let mut out: Vec<(TrackerFilter, usize)> = [
        TrackerFilter::Trackerless,
        TrackerFilter::NotWorking,
        TrackerFilter::TrackerError,
        TrackerFilter::OtherError,
        TrackerFilter::Warning,
    ]
    .into_iter()
    .map(|f| {
        let n = all.iter().filter(|t| f.passes(t)).count();
        (f, n)
    })
    // A line with nothing behind it is only in the way; the chosen one stays to be let go.
    .filter(|(f, n)| *n > 0 || chosen == Some(f))
    .collect();
    let mut by_site: BTreeMap<String, usize> = BTreeMap::new();
    for t in all {
        let mut mine: Vec<String> = t
            .trackers
            .iter()
            .map(|x| crate::views::classic::site(&x.host))
            .collect();
        mine.sort();
        mine.dedup();
        for s in mine {
            *by_site.entry(s).or_default() += 1;
        }
    }
    let mut by_site: Vec<(String, usize)> = by_site.into_iter().collect();
    by_site.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| cmp_names(&a.0, &b.0, false)));
    let kept = match chosen {
        Some(TrackerFilter::Site(s)) if !by_site.iter().take(sites).any(|(x, _)| x == s) => {
            let n = by_site.iter().find(|(x, _)| x == s).map_or(0, |(_, n)| *n);
            Some((s.clone(), n))
        }
        _ => None,
    };
    out.extend(
        by_site
            .into_iter()
            .take(sites)
            .chain(kept)
            .map(|(s, n)| (TrackerFilter::Site(s), n)),
    );
    out
}

/// The picked rows turned inside out among the shown ones (qBittorrent's "Invert selection").
pub fn inverted(shown: &[String], picked: &[String]) -> Vec<String> {
    let picked: std::collections::HashSet<_> = picked.iter().collect();
    shown
        .iter()
        .filter(|h| !picked.contains(h))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Kind, StateName, Tracker};
    use crate::views::list::sort::tests::torrent;

    fn tracker(host: &str, error: Option<&str>, warning: Option<&str>) -> Tracker {
        Tracker {
            host: host.into(),
            seeders: None,
            leechers: None,
            last_ok_secs: None,
            next_announce_secs: None,
            error: error.map(Into::into),
            contacted: true,
            updating: false,
            warning: warning.map(Into::into),
            sent_peers: None,
        }
    }

    #[test]
    fn the_search_finds_a_name_or_an_info_hash() {
        let mut t = torrent("Ubuntu 24.04", Kind::Intake, StateName::Seeding);
        t.info_hash = "AB12CD34EF56ab12cd34ef56ab12cd34ef56ab12".into();
        assert!(search_matches(&t, ""));
        assert!(search_matches(&t, "ubuntu"));
        assert!(search_matches(&t, "ab12cd"), "a prefix of the hash");
        assert!(search_matches(&t, "ef56ab12cd34"), "a part of the hash");
        assert!(
            search_matches(&t, "ab12cd34ef56ab12cd34ef56ab12cd34ef56ab12"),
            "the whole hash, whatever its case"
        );
        assert!(!search_matches(&t, "ab12c"), "too short to be a hash");
        assert!(!search_matches(&t, "ffffff"));
        assert!(!search_matches(&t, "debian"));
    }

    #[test]
    fn tracker_groups_count_errors_warnings_and_sites() {
        let mut a = torrent("a", Kind::Intake, StateName::Seeding);
        a.trackers = vec![
            tracker("bt4.example.net", None, None),
            tracker("bt2.example.net", None, None),
        ];
        let mut b = torrent("b", Kind::Intake, StateName::Seeding);
        b.trackers = vec![tracker(
            "bt.example.net",
            Some("tracker returned failure. Failure reason: Torrent not registered"),
            None,
        )];
        let mut c = torrent("c", Kind::Intake, StateName::Seeding);
        c.trackers = vec![
            tracker(
                "tracker.opentrackr.org:1337",
                Some("tracker timed out"),
                None,
            ),
            tracker("open.demonii.com", None, Some("Please update your client")),
        ];
        let d = torrent("d", Kind::Intake, StateName::Seeding);
        let all = [&a, &b, &c, &d];
        let g = tracker_groups(&all, 8, None);
        let count = |f: TrackerFilter| g.iter().find(|(x, _)| *x == f).map(|(_, n)| *n);
        assert_eq!(count(TrackerFilter::Trackerless), Some(1));
        assert_eq!(count(TrackerFilter::TrackerError), Some(1));
        assert_eq!(count(TrackerFilter::OtherError), Some(1));
        assert_eq!(count(TrackerFilter::Warning), Some(1));
        // Issue #36: only b has no tracker that works; c has one that answers.
        assert_eq!(count(TrackerFilter::NotWorking), Some(1));
        assert!(TrackerFilter::NotWorking.passes(&b) && !TrackerFilter::NotWorking.passes(&c));
        assert!(!TrackerFilter::NotWorking.passes(&d), "no tracker is not a broken one");
        // A torrent with two trackers of one site counts once; the busiest site comes first.
        assert_eq!(g[5], (TrackerFilter::Site("example.net".into()), 2));
        assert_eq!(count(TrackerFilter::Site("opentrackr.org".into())), Some(1));
        assert_eq!(count(TrackerFilter::Site("demonii.com".into())), Some(1));
        // The five groups stay even when the sites are cut short.
        assert_eq!(tracker_groups(&all, 1, None).len(), 6);
        // The chosen site stays in the list, also when no torrent has it any more.
        let gone = TrackerFilter::Site("gone.example".into());
        let g = tracker_groups(&all, 1, Some(&gone));
        assert_eq!((g.len(), g.last()), (7, Some(&(gone.clone(), 0))));
        let first = g[5].0.clone();
        assert_eq!(tracker_groups(&all, 1, Some(&first)).len(), 6, "once");
        // A tracker asked again is not counted as broken while it waits for the answer.
        let mut retry = b.clone();
        retry.trackers[0].updating = true;
        assert!(!TrackerFilter::NotWorking.passes(&retry));
        // A warning under an error is the error's.
        let mut e = torrent("e", Kind::Intake, StateName::Seeding);
        e.trackers = vec![tracker("x.org", Some("timed out"), Some("old"))];
        assert!(!TrackerFilter::Warning.passes(&e));
        assert!(TrackerFilter::OtherError.passes(&e));
    }

    #[test]
    fn inverting_the_picked_takes_the_rest_of_the_shown() {
        let shown: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        let picked: Vec<String> = ["b", "d", "gone"].map(String::from).to_vec();
        assert_eq!(inverted(&shown, &picked), ["a", "c"]);
        assert_eq!(inverted(&shown, &[]), shown);
        assert!(inverted(&shown, &shown).is_empty());
    }
}
