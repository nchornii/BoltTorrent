//! Issue #53: a download that gets less than its share of the channel, with nothing else to hold
//! it, looks for more peers. This is the thinking, without the engine (`engine/more_peers.rs`):
//! how big the channel and a share of it are, which downloads are slow for want of peers, and
//! whose turn it is to search.
//!
//! A search asks up to hundreds of DHT nodes. A hundred torrents that did so every minute were
//! too much once (`dht::requery_in`), so here only a few begin at a time, one torrent searches once
//! a minute at most, and one whose search brought nothing waits 2, 5, then 15 minutes.

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use crate::slow::{DISK_WAIT_MS, SLOW_BPS, YOUNG_SECS, at_limit, reaches};

/// Speeds are averages over this long: a short dip is no slowness.
pub(crate) const AVERAGED_SECS: u64 = 30;
/// The pause after a search, by how many in a row have brought nothing, this one included.
const PAUSES: [Duration; 4] = [
    Duration::from_secs(60),
    Duration::from_secs(2 * 60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(15 * 60),
];
/// So many downloads begin a search within `TAKES`.
const AT_ONCE: usize = 3;
const TAKES: Duration = Duration::from_secs(30);
/// It is here in less than this: nobody found now would come in time.
const NEARLY_DONE_SECS: u64 = 60;

/// The channel for downloads, and what goes through it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Channel {
    /// The limit of all downloads together that holds now, KiB/s.
    pub limit_kib: Option<u32>,
    /// The best total speed of late, bytes a second. The size of the channel without a limit.
    pub best_bps: u64,
    pub total_bps: u64,
    /// Downloads that run.
    pub active: u64,
    /// How long a disk write takes, its wait for a turn included; None: not known.
    pub disk_wait_ms: Option<u32>,
}

impl Channel {
    fn bps(&self) -> u64 {
        match self.limit_kib {
            Some(kib) => u64::from(kib) * 1024,
            // Downloads that were slow all the time make no small channel of a big one.
            None => self.best_bps.max(SLOW_BPS.saturating_mul(self.active)),
        }
    }

    /// What is fair for one download.
    pub fn share(&self) -> u64 {
        self.bps() / self.active.max(1)
    }

    /// Something other than peers holds all of them: the channel is full, or the disk is behind.
    fn held(&self) -> bool {
        reaches(self.total_bps, self.bps()) || self.disk_wait_ms.is_some_and(|ms| ms >= DISK_WAIT_MS)
    }
}

/// A download that runs.
#[derive(Clone, Debug)]
pub(crate) struct Download<'a> {
    pub hash: &'a str,
    pub bps: u64,
    /// Its own limit, or its category's, KiB/s.
    pub limit_kib: Option<u32>,
    pub running_secs: u64,
    /// Bytes still to come.
    pub left: u64,
}

/// A download that is slow for want of peers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slow<'a> {
    pub hash: &'a str,
    pub bps: u64,
    /// What it could have: its share of the channel, or its own limit if that is less.
    pub share: u64,
}

/// `d` as a slow one, if it gets less than its share and nothing but peers can be missing. What
/// only the session knows (it has all the peers it may have) is asked after this.
pub(crate) fn slow<'a>(channel: &Channel, d: &Download<'a>) -> Option<Slow<'a>> {
    let share = match d.limit_kib {
        Some(kib) if at_limit(d.bps, kib) => return None,
        Some(kib) => channel.share().min(u64::from(kib) * 1024),
        None => channel.share(),
    };
    let done_soon = d.left.checked_div(d.bps).is_some_and(|secs| secs < NEARLY_DONE_SECS);
    let peers_would_help = !channel.held()
        && !reaches(d.bps, share)
        && d.running_secs >= YOUNG_SECS
        && d.left > 0
        && !done_soon;
    peers_would_help.then_some(Slow { hash: d.hash, bps: d.bps, share })
}

/// The last search of a download.
#[derive(Clone, Copy, Debug)]
struct Search {
    at: Instant,
    /// How many in a row brought nothing, the last one counted as such until it is judged.
    in_vain: usize,
    /// The addresses it knew and its speed then.
    known: u32,
    bps: u64,
}

impl Search {
    fn next(&self) -> Instant {
        self.at + PAUSES[self.in_vain.clamp(1, PAUSES.len()) - 1]
    }

    /// It found somebody new, and the download got faster by a fifth.
    fn helped(&self, known: u32, bps: u64) -> bool {
        known > self.known && bps > self.bps && bps.saturating_mul(5) >= self.bps.saturating_mul(6)
    }
}

/// Who searched and when.
#[derive(Debug, Default)]
pub(crate) struct Searches {
    of: HashMap<String, Search>,
}

impl Searches {
    /// Those of `slow` whose turn it is, noted as searching from `now` on. `known`: how many
    /// addresses of peers a download knows; None: it has no use for more now.
    pub fn choose<'a>(
        &mut self,
        slow: &[Slow<'a>],
        now: Instant,
        known: impl Fn(&str) -> Option<u32>,
    ) -> Vec<Slow<'a>> {
        let busy = self.of.values().filter(|s| now.saturating_duration_since(s.at) < TAKES).count();
        let mut due: Vec<(Option<Instant>, Slow<'a>)> = slow
            .iter()
            .map(|s| (self.of.get(s.hash).copied(), *s))
            .filter(|(last, _)| last.is_none_or(|last| last.next() <= now))
            .map(|(last, s)| (last.map(|l| l.at), s))
            .collect();
        // Who has waited longest since its last search, and of the new ones the slowest.
        due.sort_by_key(|(last, s)| (*last, s.bps));
        let mut chosen = Vec::new();
        for (_, s) in due {
            if chosen.len() + busy >= AT_ONCE {
                break;
            }
            let Some(known) = known(s.hash) else { continue };
            let in_vain = match self.of.get(s.hash) {
                Some(last) if !last.helped(known, s.bps) => last.in_vain + 1,
                _ => 1,
            };
            self.of.insert(s.hash.to_owned(), Search { at: now, in_vain, known, bps: s.bps });
            chosen.push(s);
        }
        chosen
    }

    /// Forgets the downloads that do not run any more.
    pub fn keep(&mut self, running: &HashSet<&str>) {
        self.of.retain(|hash, _| running.contains(hash.as_str()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    fn channel(limit_mb: Option<u32>, active: u64) -> Channel {
        Channel { limit_kib: limit_mb.map(|mb| mb * 1024), active, ..Channel::default() }
    }

    fn download(bps: u64) -> Download<'static> {
        Download { hash: "a", bps, limit_kib: None, running_secs: 3600, left: 100_000 * MB }
    }

    #[test]
    fn a_share_is_the_channel_among_those_that_run() {
        assert_eq!(channel(Some(15), 5).share(), 3 * MB, "the example of the issue");
        // Without a limit the best speed of late is the channel.
        let best = |best_bps, active| Channel { best_bps, active, ..Channel::default() }.share();
        assert_eq!(best(12 * MB, 4), 3 * MB);
        // Everything was slow so far: that is no reason to call it the most there can be.
        assert_eq!(best(20 * 1024, 4), SLOW_BPS);
        assert_eq!(best(0, 1), SLOW_BPS);
        assert_eq!(channel(Some(1), 0).share(), MB, "nobody runs: nothing to divide by");
    }

    #[test]
    fn slow_is_less_than_its_share_with_nothing_else_to_blame() {
        let c = Channel { total_bps: 5 * MB, ..channel(Some(15), 5) };
        let share = |c: &Channel, d: &Download| slow(c, d).map(|s| s.share);
        assert_eq!(share(&c, &download(MB)), Some(3 * MB));
        assert_eq!(share(&c, &download(0)), Some(3 * MB), "one that stands");
        assert_eq!(share(&c, &download(28 * MB / 10)), None, "as good as its share");
        // The channel is full: others have more than theirs.
        assert_eq!(share(&Channel { total_bps: 14 * MB, ..c }, &download(MB)), None);
        // The disk.
        let disk = |ms| Channel { disk_wait_ms: Some(ms), ..c };
        assert_eq!(share(&disk(DISK_WAIT_MS), &download(MB)), None);
        assert!(share(&disk(20), &download(MB)).is_some());
        // Its own limit: at it nothing helps, far below it peers do.
        let own = |bps, kib| Download { limit_kib: Some(kib), ..download(bps) };
        assert_eq!(share(&c, &own(MB, 1024)), None);
        assert_eq!(share(&c, &own(MB / 4, 1024)), Some(MB));
        assert_eq!(share(&c, &own(MB, 100 * 1024)), Some(3 * MB));
        // In its first minutes everybody is being asked already.
        assert_eq!(share(&c, &Download { running_secs: YOUNG_SECS - 1, ..download(MB) }), None);
        // Half a minute to go, or nothing (the chosen files are here).
        assert_eq!(share(&c, &Download { left: 30 * MB, ..download(MB) }), None);
        assert_eq!(share(&c, &Download { left: 0, ..download(0) }), None);
    }

    struct Clock {
        searches: Searches,
        now: Instant,
    }

    impl Clock {
        fn new() -> Self {
            Self { searches: Searches::default(), now: Instant::now() }
        }

        /// The minutes from now at which `a` searches, looked at every second.
        fn times(&mut self, minutes: u64, see: impl Fn(usize) -> (u32, u64)) -> Vec<u64> {
            let mut at = Vec::new();
            for sec in 0..minutes * 60 {
                let (known, bps) = see(at.len());
                let one = Slow { hash: "a", bps, share: MB };
                let now = self.now + Duration::from_secs(sec);
                if !self.searches.choose(&[one], now, |_| Some(known)).is_empty() {
                    at.push(sec / 60);
                }
            }
            at
        }
    }

    #[test]
    fn a_search_in_vain_makes_the_next_one_wait_longer() {
        // Nobody new and no faster.
        let at = Clock::new().times(60, |_| (10, 1000));
        assert_eq!(at, [0, 1, 3, 8, 23, 38, 53]);
        // New addresses that made nothing faster, and more speed without anybody new, are in vain too.
        assert_eq!(Clock::new().times(20, |n| (n as u32, 1000)), [0, 1, 3, 8]);
        assert_eq!(Clock::new().times(20, |n| (10, 1000 * 2u64.pow(n as u32))), [0, 1, 3, 8]);
        // While it helps, once a minute.
        let better = |n: usize| (n as u32, 1000 * 2u64.pow(n as u32));
        assert_eq!(Clock::new().times(5, better), [0, 1, 2, 3, 4]);
        // It helped once after two in vain: from the start.
        let once = |n: usize| if n < 3 { (10, 1000) } else { (20, 5000) };
        assert_eq!(Clock::new().times(14, once), [0, 1, 3, 8, 9, 11]);
    }

    #[test]
    fn a_few_search_at_a_time_and_everybody_gets_a_turn() {
        let names: Vec<String> = (0..40).map(|i| format!("{i:02}")).collect();
        let slow: Vec<Slow> =
            names.iter().zip(0..).map(|(n, i)| Slow { hash: n, bps: 100 - i, share: MB }).collect();
        let mut c = Clock::new();
        let mut searched = Vec::new();
        for step in 0..12 * 60 {
            let now = c.now + Duration::from_secs(5 * step);
            let chosen = c.searches.choose(&slow, now, |_| Some(7));
            assert!(chosen.len() <= AT_ONCE);
            searched.extend(chosen.iter().map(|s| (step * 5, s.hash.to_owned())));
        }
        for at in searched.iter().map(|(at, _)| *at) {
            let near = searched.iter().filter(|(t, _)| (at..at + TAKES.as_secs()).contains(t));
            assert!(near.count() <= AT_ONCE, "too many from second {at}");
        }
        assert_eq!(searched[0].1, "39", "the slowest first");
        let first: HashSet<&str> = searched.iter().take(40).map(|(_, h)| h.as_str()).collect();
        assert_eq!(first.len(), 40, "nobody twice before everybody once");
        // An hour: less than a sixth of what one search a minute for each would be.
        assert!(searched.len() < 40 * 60 / 6, "{}", searched.len());
    }

    #[test]
    fn one_without_room_for_peers_takes_nobodys_place() {
        let mut c = Clock::new();
        let of = |hash| Slow { hash, bps: 0, share: MB };
        let all = [of("full"), of("a"), of("b"), of("c"), of("d")];
        let chosen = c.searches.choose(&all, c.now, |h| (h != "full").then_some(1));
        assert_eq!(chosen.iter().map(|s| s.hash).collect::<Vec<_>>(), ["a", "b", "c"]);
        // One that stopped and runs again begins anew.
        c.searches.keep(&HashSet::from(["b", "c"]));
        let later = c.now + TAKES;
        assert_eq!(c.searches.choose(&all[1..3], later, |_| Some(1)), [of("a")]);
    }
}
