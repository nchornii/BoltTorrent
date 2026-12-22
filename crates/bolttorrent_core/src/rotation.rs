//! Issue #37.2: seed rotation by rarity. With a cap on the finished downloads seeding at once
//! (`max_active_seeds`, or the overall cap `ShareSettings::max_active_torrents`), the places go
//! to the ones the swarm needs most instead of the first ones in the queue.
//!
//! What stands here is only the choice, without a clock, a disk or a network of its own; the
//! engine's part is `engine::rotation`, and what the trackers are asked is `scrape`.
//!
//! The order, worked out anew every `interval_mins`:
//!
//! 1. nobody else seeds it and somebody wants it: more peers waiting first;
//! 2. somebody wants it: fewer seeds for each waiting peer first;
//! 3. nothing is known of its swarm;
//! 4. nobody wants it, or its peers took nothing from us in half an hour ([`IDLE_SECS`]).
//!
//! So that places do not change hands over small things:
//!
//! * a download keeps a place it got for `min_active_mins`, whatever its numbers say meanwhile;
//! * after that it goes only for one needed clearly more: the peers of the one that has the
//!   place count a quarter more and two on top, and its seeds one less. Between equal ones it
//!   keeps the place too;
//! * the order stands between two reckonings; only a download that came meanwhile is put into
//!   it, by its own numbers.
//!
//! One with unknown numbers (no tracker answers for it, or it has none) would wait for ever
//! behind the wanted ones, so a quarter of the places are lent to such downloads in turn
//! (`lend`): running, one learns what its swarm looks like, from the trackers' answers or from
//! the peers it meets.
//!
//! Everything that stops a download at once (a pause by hand or of the session, a share limit,
//! the disk guard, an error, a move, a smaller cap) is decided before and does not ask here.

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(not(target_family = "wasm"))]
use librqbit::SwarmReport;
use serde::{Deserialize, Serialize};

#[cfg(not(target_family = "wasm"))]
pub(crate) mod scrape;

/// Numbers older than this say nothing any more.
pub(crate) const STALE: Duration = Duration::from_secs(6 * 3600);

/// Answers this much older than the newest one are left out when several trackers are compared.
const SAME_TIME: Duration = Duration::from_secs(3600);

/// A seed that uploaded nothing for this long (or for its minimum time, if that is longer) is
/// not needed, whatever the tracker says: peers who left some files out count as waiting for
/// ever. It is given another try after [`STALE`].
pub(crate) const IDLE_SECS: u64 = 30 * 60;

/// The longest interval and minimum time: a week.
pub const MAX_MINS: u32 = 7 * 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RotationSettings {
    /// Off: the places go by the queue's order.
    pub enabled: bool,
    /// How often the order is worked out anew, minutes.
    pub interval_mins: u32,
    /// How long a download keeps a place it got, at least, minutes.
    pub min_active_mins: u32,
}

impl Default for RotationSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_mins: 15,
            min_active_mins: 30,
        }
    }
}

impl RotationSettings {
    pub fn validated(self) -> anyhow::Result<Self> {
        for (mins, what) in [
            (self.interval_mins, "The time between two looks at the seeds"),
            (self.min_active_mins, "The time a seed keeps its place"),
        ] {
            anyhow::ensure!(
                (1..=MAX_MINS).contains(&mins),
                "{what} must be from 1 to {MAX_MINS} minutes"
            );
        }
        Ok(self)
    }

    fn min_active(&self) -> Duration {
        Duration::from_secs(u64::from(self.min_active_mins) * 60)
    }
}

/// A swarm without us.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Swarm {
    pub seeders: u32,
    pub leechers: u32,
}

/// The swarm as the tracker that knows most of it told: trackers of one torrent often know
/// different parts, and adding them up would count a peer twice. Both numbers are of one answer.
/// `finished_unix`: since when the download is complete; in answers to its announces since then
/// one of the seeds is us.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn swarm_of(
    reports: impl IntoIterator<Item = SwarmReport>,
    finished_unix: Option<u64>,
    now: SystemTime,
) -> Option<Swarm> {
    let age = |r: &SwarmReport| now.duration_since(r.at).unwrap_or_default();
    let reports: Vec<_> = reports.into_iter().filter(|r| age(r) <= STALE).collect();
    let newest = reports.iter().map(age).min()?;
    let as_a_seed = |r: &SwarmReport| {
        let at = r.at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        r.announced && finished_unix.is_some_and(|finished| at >= finished)
    };
    reports
        .into_iter()
        .filter(|r| age(r) <= newest + SAME_TIME)
        .map(|r| Swarm {
            seeders: r.seeders.saturating_sub(u32::from(as_a_seed(&r))),
            leechers: r.leechers,
        })
        .max_by_key(|s| (u64::from(s.seeders) + u64::from(s.leechers), s.leechers))
}

/// A finished download that may take a place.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Candidate<'a> {
    pub hash: &'a str,
    /// It runs now.
    pub running: bool,
    /// Since when it has been seeding in this run of the program, seconds.
    pub seeding_secs: u64,
    /// Seeding without uploading anything, seconds.
    pub idle_secs: u64,
}

/// Where a download stands; the smaller goes first. A total order: every part of it is a value
/// of the download alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rank {
    class: Class,
    seeders: u32,
    /// The waiting peers, in quarters of a peer; 0 for one that is not wanted.
    demand: u64,
    holds: bool,
    last_seeded: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    /// Peers wait and there is no seed.
    Starved,
    Wanted,
    Unknown,
    Unwanted,
}

impl Ord for Rank {
    fn cmp(&self, other: &Self) -> Ordering {
        self.class
            .cmp(&other.class)
            .then_with(|| match self.class {
                Class::Starved | Class::Wanted => {
                    // seeds / peers, compared without dividing.
                    let ours = u128::from(self.seeders) * u128::from(other.demand);
                    let theirs = u128::from(other.seeders) * u128::from(self.demand);
                    ours.cmp(&theirs).then(other.demand.cmp(&self.demand))
                }
                Class::Unknown | Class::Unwanted => Ordering::Equal,
            })
            .then(other.holds.cmp(&self.holds))
            // Of those nobody wants, the ones with fewer seeds.
            .then(self.seeders.cmp(&other.seeders))
            // Never seeded, then the longest ago.
            .then(self.last_seeded.cmp(&other.last_seeded))
    }
}

impl PartialOrd for Rank {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// What the rotation keeps between two ticks. Not saved: after a start of the program the seeds
/// that had the places have them again, and keep them for their minimum time.
#[derive(Debug, Default)]
pub(crate) struct Rotation {
    /// When the order was worked out last; None: it is due.
    ranked_at: Option<Instant>,
    ranks: HashMap<String, Rank>,
    /// The ones with unknown numbers a place is lent to, and since when each runs; None: it is
    /// next to get one.
    lent: HashMap<String, Option<Instant>>,
    lent_last: Option<Instant>,
    /// Since when each one holds the place it has. None before the first tick.
    since: Option<HashMap<String, Instant>>,
    last_seeded: HashMap<String, Instant>,
}

impl Rotation {
    /// Whether the next `order` works the order out anew.
    pub fn due(&self, settings: &RotationSettings, now: Instant) -> bool {
        let interval = Duration::from_secs(u64::from(settings.interval_mins) * 60);
        self.ranked_at
            .is_none_or(|at| now.saturating_duration_since(at) >= interval)
    }

    /// The candidates, as indexes, in the order they get the places. They come in the queue's
    /// order, which decides between equal ones. `places`: how many there are for them.
    /// `numbers`: a candidate's swarm; asked only for the ones ranked now.
    pub fn order(
        &mut self,
        candidates: &[Candidate],
        settings: &RotationSettings,
        places: u32,
        now: Instant,
        mut numbers: impl FnMut(usize) -> Option<Swarm>,
    ) -> Vec<usize> {
        self.first_look(candidates, now);
        if self.due(settings, now) {
            self.ranked_at = Some(now);
            self.ranks.clear();
            let all: HashSet<&str> = candidates.iter().map(|c| c.hash).collect();
            self.last_seeded.retain(|h, _| all.contains(h.as_str()));
            for (i, c) in candidates.iter().enumerate() {
                let rank = self.rank(c, numbers(i), settings, now);
                self.ranks.insert(c.hash.to_owned(), rank);
            }
            self.lend(candidates, settings, places, now);
        } else {
            for (i, c) in candidates.iter().enumerate() {
                if !self.ranks.contains_key(c.hash) {
                    let rank = self.rank(c, numbers(i), settings, now);
                    self.ranks.insert(c.hash.to_owned(), rank);
                }
            }
        }
        let min_active = settings.min_active();
        let mut order: Vec<(u8, Rank, usize)> = candidates
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let tier = if c.running && self.protected(c.hash, min_active, now) {
                    0
                } else if self.lent.contains_key(c.hash) {
                    1
                } else {
                    2
                };
                (tier, self.ranks[c.hash], i)
            })
            .collect();
        order.sort_unstable();
        order.into_iter().map(|(_, _, i)| i).collect()
    }

    /// The order while nothing is known yet (the trackers are being asked): the ones that run go
    /// on, the others go by the queue. The next `order` is due.
    pub fn as_they_are(&mut self, candidates: &[Candidate], now: Instant) -> Vec<usize> {
        self.first_look(candidates, now);
        self.ranked_at = None;
        let mut order: Vec<usize> = (0..candidates.len()).collect();
        order.sort_by_key(|&i| !candidates[i].running);
        order
    }

    /// The places are given: `holders` have one now, all of them.
    pub fn settle<'a>(&mut self, holders: impl IntoIterator<Item = &'a str>, now: Instant) {
        let old = self.since.take().unwrap_or_default();
        let mut since = HashMap::with_capacity(old.len());
        for hash in holders {
            since.insert(hash.to_owned(), old.get(hash).copied().unwrap_or(now));
            self.last_seeded.insert(hash.to_owned(), now);
            if let Some(runs) = self.lent.get_mut(hash) {
                runs.get_or_insert(now);
            }
        }
        self.since = Some(since);
    }

    /// The settings changed: the order is worked out anew at the next tick.
    pub fn reset(&mut self) {
        self.ranked_at = None;
    }

    /// For tests of the engine: everything noted so far was that much earlier.
    #[cfg(test)]
    pub fn let_time_pass(&mut self, by: Duration) {
        let earlier = |at: &mut Instant| *at = at.checked_sub(by).expect("a clock that old");
        self.ranked_at.iter_mut().for_each(earlier);
        self.lent_last.iter_mut().for_each(earlier);
        self.lent.values_mut().flatten().for_each(earlier);
        self.last_seeded.values_mut().for_each(earlier);
        self.since.iter_mut().flat_map(HashMap::values_mut).for_each(earlier);
    }

    /// What ran before the rotation was turned on has had its minimum time already.
    fn first_look(&mut self, candidates: &[Candidate], now: Instant) {
        if self.since.is_some() {
            return;
        }
        let since = |secs| now.checked_sub(Duration::from_secs(secs)).unwrap_or(now);
        self.since = Some(
            candidates
                .iter()
                .filter(|c| c.running)
                .map(|c| (c.hash.to_owned(), since(c.seeding_secs)))
                .collect(),
        );
    }

    fn protected(&self, hash: &str, min_active: Duration, now: Instant) -> bool {
        self.since
            .as_ref()
            .and_then(|s| s.get(hash))
            .is_some_and(|&at| now.saturating_duration_since(at) < min_active)
    }

    fn rank(
        &self,
        c: &Candidate,
        swarm: Option<Swarm>,
        settings: &RotationSettings,
        now: Instant,
    ) -> Rank {
        let last_seeded = self.last_seeded.get(c.hash).copied();
        // One that stands still has nothing to be judged by after a while.
        let lately = last_seeded.is_some_and(|at| now.saturating_duration_since(at) < STALE);
        let idle = (c.running || lately)
            && c.idle_secs >= IDLE_SECS.max(settings.min_active().as_secs());
        let (class, seeders, demand) = match swarm {
            None => (Class::Unknown, 0, 0),
            Some(s) if s.leechers == 0 || idle => (Class::Unwanted, s.seeders, 0),
            Some(s) => {
                let leechers = u64::from(s.leechers);
                // The one that has the place is ahead by a little (see the module).
                let (seeders, demand) = if c.running {
                    (s.seeders.saturating_sub(1), leechers * 5 + 8)
                } else {
                    (s.seeders, leechers * 4)
                };
                let class = if seeders == 0 { Class::Starved } else { Class::Wanted };
                (class, seeders, demand)
            }
        };
        Rank {
            class,
            seeders,
            demand,
            holds: c.running,
            last_seeded,
        }
    }

    /// Lends a quarter of the places to downloads with unknown numbers, those that never seeded
    /// or seeded longest ago first, each for the minimum time. With fewer than four places one
    /// of them is lent a quarter of the time.
    fn lend(
        &mut self,
        candidates: &[Candidate],
        settings: &RotationSettings,
        places: u32,
        now: Instant,
    ) {
        let term = settings.min_active();
        let runs: HashMap<&str, bool> = candidates.iter().map(|c| (c.hash, c.running)).collect();
        self.lent.retain(|hash, since| match runs.get(hash.as_str()) {
            None => false,
            Some(running) => {
                if *running {
                    // Perhaps without a place: a slow one.
                    since.get_or_insert(now);
                }
                since.is_none_or(|at| now.saturating_duration_since(at) < term)
            }
        });
        let pause = match places {
            0 => return,
            1..4 => term * 4 / places,
            _ => Duration::ZERO,
        };
        let last = *self.lent_last.get_or_insert(now);
        let free = usize::try_from((places / 4).max(1)).unwrap_or(1);
        let free = free.saturating_sub(self.lent.len());
        if free == 0 || now.saturating_duration_since(last) < pause {
            return;
        }
        let mut unknown: Vec<(Rank, usize)> = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.running && !self.lent.contains_key(c.hash))
            .map(|(i, c)| (self.ranks[c.hash], i))
            .filter(|(rank, _)| rank.class == Class::Unknown)
            .collect();
        unknown.sort_unstable();
        for (_, i) in unknown.into_iter().take(free) {
            self.lent.insert(candidates[i].hash.to_owned(), None);
            self.lent_last = Some(now);
        }
    }
}

#[cfg(test)]
mod tests;
