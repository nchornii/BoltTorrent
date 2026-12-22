//! What the seed rotation asks the trackers, and when. A download that waits for a seeding place
//! does not announce, so its numbers would stay as they were when it last ran, or unknown. They
//! are asked for with scrapes: one request tells of up to 50 torrents and joins no swarm.
//!
//! The trackers are left in peace: each torrent is asked about every half an hour (libtorrent's
//! `auto_scrape_interval` for stopped torrents) at no more than three of its trackers, a tracker
//! gets no second request within five seconds, and one that fails is let rest, twice as long
//! each time, up to half a day.

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

use librqbit::{MAX_SCRAPE, ScrapeReads};
use url::Url;

/// How old a tracker's numbers for a torrent get before it is asked again.
pub(crate) const EVERY: Duration = Duration::from_secs(30 * 60);
/// Between two requests to one tracker.
const APART: Duration = Duration::from_secs(5);
/// Trackers asked about one torrent.
const TRACKERS: usize = 3;
/// Requests on their way at once, each to another tracker.
const AT_ONCE: usize = 4;
/// The list of what to ask is made again when it is used up, at most this often...
const LIST_EVERY: Duration = Duration::from_secs(60);
/// ...and after this long anyway: a slow tracker's part of it takes hours, and others are due.
const LIST_KEEPS: Duration = Duration::from_secs(5 * 60);
/// The first rest after a failure, and the longest.
const REST: Duration = Duration::from_secs(60);
const LONGEST_REST: Duration = Duration::from_secs(12 * 3600);
/// The rotation waits this long for the first answers before it hands out places by what it has.
const FIRST_LOOK: Duration = Duration::from_secs(3 * 60);

/// A torrent that waits for a place, with the trackers it can be asked about at, in the order of
/// their tiers, and how long ago each of them last told its numbers.
#[derive(Debug, Clone)]
pub(crate) struct Waiting {
    pub hash: String,
    pub trackers: Vec<(Url, Option<Duration>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    pub tracker: Url,
    pub hashes: Vec<String>,
    /// For `Session::scrape`: this tracker has shown that it reads every hash of a request.
    pub reads_all: bool,
}

/// A tracker by its host and port: all its addresses are asked as one.
#[derive(Debug)]
struct Site {
    busy: bool,
    not_before: Instant,
    failures: u32,
    /// Whether it reads every hash of a request, once that is known.
    reads_all: Option<bool>,
    /// Requests about several torrents that failed.
    refused_many: u32,
    /// The last request about several failed: the next one asks about one, to tell a tracker
    /// that refuses long requests from one that is down.
    careful: bool,
}

impl Site {
    fn new(now: Instant) -> Self {
        Self {
            busy: false,
            not_before: now,
            failures: 0,
            reads_all: None,
            refused_many: 0,
            careful: false,
        }
    }

    fn free(&self, now: Instant) -> bool {
        !self.busy && now >= self.not_before
    }

    fn resting(&self, now: Instant) -> bool {
        self.failures > 0 && now < self.not_before
    }

    fn at_a_time(&self) -> usize {
        if self.careful || self.reads_all == Some(false) {
            1
        } else {
            MAX_SCRAPE
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct ScrapePlan {
    sites: HashMap<String, Site>,
    /// What is to be asked: each tracker address with its torrents.
    queue: VecDeque<(Url, VecDeque<String>)>,
    listed_at: Option<Instant>,
    in_flight: usize,
    /// One torrent a tracker failed to tell of, and when: others go before it.
    failed: HashMap<(String, Url), Instant>,
    /// When the plan was first asked whether it is ready.
    began: Option<Instant>,
    /// Every tracker due was asked once.
    looked: bool,
}

fn site_of(tracker: &Url) -> String {
    let host = tracker.host_str().unwrap_or_default();
    let port = tracker.port_or_known_default().unwrap_or(0);
    format!("{host}:{port}")
}

impl ScrapePlan {
    /// The trackers have been asked about every torrent once, or it is time to go on without.
    pub fn ready(&mut self, now: Instant) -> bool {
        let began = *self.began.get_or_insert(now);
        self.looked || now.saturating_duration_since(began) >= FIRST_LOOK
    }

    /// Whether `list` wants the waiting torrents now.
    pub fn wants_list(&self, now: Instant) -> bool {
        self.listed_at.is_none_or(|at| {
            let age = now.saturating_duration_since(at);
            age >= LIST_KEEPS || (self.queue.is_empty() && age >= LIST_EVERY)
        })
    }

    /// Lists anew what is to be asked: for each tracker the torrents whose numbers are due, the
    /// ones never asked about first, then the oldest.
    pub fn list(&mut self, waiting: &[Waiting], now: Instant) {
        self.listed_at = Some(now);
        self.failed
            .retain(|_, at| now.saturating_duration_since(*at) < EVERY);
        let mut due: HashMap<&Url, Vec<(Option<Duration>, &str)>> = HashMap::new();
        for w in waiting {
            let asked = w
                .trackers
                .iter()
                .filter(|(t, _)| {
                    let site = self.sites.get(&site_of(t));
                    !site.is_some_and(|s| s.resting(now))
                })
                .take(TRACKERS);
            for (tracker, age) in asked {
                let fresh = age.is_some_and(|age| age < EVERY);
                let failed = !self.failed.is_empty()
                    && self.failed.contains_key(&(w.hash.clone(), tracker.clone()));
                if !fresh && !failed {
                    due.entry(tracker).or_default().push((*age, &w.hash));
                }
            }
        }
        let mut queue: Vec<(Url, VecDeque<String>)> = due
            .into_iter()
            .map(|(tracker, mut torrents)| {
                // None (never told) first, then the longest ago; the queue's order within.
                torrents.sort_by_key(|(age, _)| age.map(std::cmp::Reverse));
                let hashes = torrents.into_iter().map(|(_, h)| h.to_owned()).collect();
                (tracker.clone(), hashes)
            })
            .collect();
        queue.sort_by(|a, b| a.0.cmp(&b.0));
        self.queue = queue.into();
    }

    /// The next request to send, if one may go now. Each is to be closed with `done`.
    pub fn next(&mut self, now: Instant) -> Option<Request> {
        if self.in_flight >= AT_ONCE {
            return None;
        }
        let free = |sites: &HashMap<String, Site>, tracker: &Url| {
            sites.get(&site_of(tracker)).is_none_or(|s| s.free(now))
        };
        let Some(at) = self.queue.iter().position(|(t, _)| free(&self.sites, t)) else {
            let all_asked = self.queue.iter().all(|(t, _)| {
                let site = self.sites.get(&site_of(t));
                site.is_some_and(|s| s.failures > 0)
            });
            self.looked |= self.listed_at.is_some() && self.in_flight == 0 && all_asked;
            return None;
        };
        let (tracker, mut hashes) = self.queue.remove(at)?;
        let site = self
            .sites
            .entry(site_of(&tracker))
            .or_insert_with(|| Site::new(now));
        site.busy = true;
        let take = site.at_a_time().min(hashes.len());
        let request = Request {
            hashes: hashes.drain(..take).collect(),
            reads_all: site.reads_all == Some(true),
            tracker: tracker.clone(),
        };
        if !hashes.is_empty() {
            // Behind the others, so every tracker gets its turn.
            self.queue.push_back((tracker, hashes));
        }
        self.in_flight += 1;
        Some(request)
    }

    /// How a request went; None: it failed.
    pub fn done(&mut self, request: &Request, answer: Option<ScrapeReads>, now: Instant) {
        self.in_flight = self.in_flight.saturating_sub(1);
        let Some(site) = self.sites.get_mut(&site_of(&request.tracker)) else {
            return;
        };
        site.busy = false;
        match (answer, &request.hashes[..]) {
            (Some(reads), _) => {
                site.failures = 0;
                site.careful = false;
                site.not_before = now + APART;
                match reads {
                    ScrapeReads::All => site.reads_all = Some(true),
                    ScrapeReads::One => site.reads_all = Some(false),
                    ScrapeReads::Unclear => {}
                }
            }
            (None, [one]) => {
                self.failed
                    .insert((one.clone(), request.tracker.clone()), now);
                site.failures = site.failures.saturating_add(1);
                let rest = REST * 2u32.saturating_pow(site.failures - 1);
                site.not_before = now + rest.min(LONGEST_REST);
            }
            (None, _) => {
                site.careful = true;
                site.refused_many += 1;
                if site.refused_many >= 2 && site.reads_all.is_none() {
                    site.reads_all = Some(false);
                }
                site.not_before = now + APART;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    fn waiting(n: usize, trackers: &[&str]) -> Vec<Waiting> {
        (0..n)
            .map(|i| Waiting {
                hash: format!("{i:04}"),
                trackers: trackers.iter().map(|t| (url(t), None)).collect(),
            })
            .collect()
    }

    /// Runs the plan for `secs` seconds with a tick each second and answers at once; the
    /// requests with their second.
    fn run(
        plan: &mut ScrapePlan,
        list: &mut [Waiting],
        t0: Instant,
        secs: std::ops::Range<u64>,
        answer: impl Fn(&Request) -> Option<ScrapeReads>,
    ) -> Vec<(u64, Request)> {
        let mut sent = Vec::new();
        let mut told: HashMap<(String, Url), u64> = HashMap::new();
        for s in secs {
            let now = t0 + Duration::from_secs(s);
            for w in list.iter_mut() {
                for (t, age) in &mut w.trackers {
                    if let Some(at) = told.get(&(w.hash.clone(), t.clone())) {
                        *age = Some(Duration::from_secs(s - at));
                    }
                }
            }
            if plan.wants_list(now) {
                plan.list(list, now);
            }
            while let Some(r) = plan.next(now) {
                let reads = answer(&r);
                if reads.is_some() {
                    let only = if reads == Some(ScrapeReads::One) { 1 } else { r.hashes.len() };
                    for h in &r.hashes[..only] {
                        told.insert((h.clone(), r.tracker.clone()), s);
                    }
                }
                plan.done(&r, reads, now);
                sent.push((s, r));
            }
        }
        sent
    }

    #[test]
    fn many_torrents_go_into_few_requests_every_half_an_hour() {
        let t0 = Instant::now();
        let mut plan = ScrapePlan::default();
        let mut list = waiting(5000, &["udp://a.test:80", "http://b.test/announce"]);
        let mut sent = run(&mut plan, &mut list, t0, 0..3000, |_| Some(ScrapeReads::All));
        let again: Vec<_> = sent.extract_if(.., |(s, _)| *s >= 1800).collect();
        assert_eq!(sent.len(), 200, "100 to each tracker");
        assert!(sent.iter().all(|(_, r)| r.hashes.len() == 50));
        assert!(sent.last().unwrap().0 < 600, "{}", sent.last().unwrap().0);
        // Each tracker is left alone for five seconds after each request.
        for host in ["a.test", "b.test"] {
            let at: Vec<u64> = sent
                .iter()
                .filter(|(_, r)| r.tracker.host_str() == Some(host))
                .map(|(s, _)| *s)
                .collect();
            assert!(at.windows(2).all(|w| w[1] - w[0] >= 5), "{at:?}");
        }
        assert!(!sent[0].1.reads_all && sent[2].1.reads_all);
        // The next half an hour asks them again.
        assert_eq!(again.len(), 200);
    }

    #[test]
    fn the_first_look_is_over_when_all_were_asked_or_after_three_minutes() {
        let t0 = Instant::now();
        let after = |s| t0 + Duration::from_secs(s);
        let mut plan = ScrapePlan::default();
        assert!(!plan.ready(t0));
        plan.list(&waiting(60, &["udp://a.test:80"]), t0);
        let first = plan.next(t0).unwrap();
        assert_eq!(plan.next(t0), None, "one at a time to one tracker");
        assert!(!plan.ready(after(1)), "its answer is on its way");
        plan.done(&first, Some(ScrapeReads::All), after(1));
        assert_eq!(plan.next(after(2)), None);
        assert!(!plan.ready(after(2)), "ten more to ask about");
        let second = plan.next(after(6)).unwrap();
        assert_eq!(second.hashes.len(), 10);
        plan.done(&second, Some(ScrapeReads::All), after(7));
        assert_eq!(plan.next(after(7)), None);
        assert!(plan.ready(after(7)));
        // Nothing to ask: over at the first look. A tracker that does not answer: in time.
        let mut plan = ScrapePlan::default();
        plan.list(&[], t0);
        assert_eq!(plan.next(t0), None);
        assert!(plan.ready(t0));
        let mut plan = ScrapePlan::default();
        assert!(!plan.ready(t0));
        plan.list(&waiting(1, &["udp://a.test:80"]), t0);
        plan.next(t0).unwrap();
        assert!(!plan.ready(after(179)));
        assert!(plan.ready(after(180)));
    }

    #[test]
    fn a_tracker_that_reads_one_hash_is_asked_one_at_a_time() {
        let t0 = Instant::now();
        let mut plan = ScrapePlan::default();
        let mut list = waiting(20, &["http://one.test/announce"]);
        let sent = run(&mut plan, &mut list, t0, 0..400, |r| {
            Some(if r.hashes.len() > 1 { ScrapeReads::One } else { ScrapeReads::Unclear })
        });
        assert_eq!(sent[0].1.hashes.len(), 20);
        assert!(sent[1..].iter().all(|(_, r)| r.hashes.len() == 1));
        // The first request told of one, the others follow, each once.
        let mut asked: Vec<&String> = sent[1..].iter().flat_map(|(_, r)| &r.hashes).collect();
        asked.sort();
        asked.dedup();
        assert_eq!((sent.len(), asked.len()), (20, 19));
    }

    /// A tracker that refuses requests about several is asked one at a time after the second
    /// refusal; one lost answer does not do that.
    #[test]
    fn a_refusal_of_many_is_told_from_a_tracker_that_is_down() {
        let t0 = Instant::now();
        let mut list = waiting(200, &["http://t.test/announce"]);
        let sent = run(&mut ScrapePlan::default(), &mut list, t0, 0..600, |r| {
            (r.hashes.len() == 1).then_some(ScrapeReads::Unclear)
        });
        let sizes: Vec<usize> = sent.iter().map(|(_, r)| r.hashes.len()).collect();
        assert_eq!(sizes[..4], [50, 1, 50, 1]);
        assert!(sizes[4..].iter().all(|&n| n == 1));

        let mut list = waiting(200, &["http://t.test/announce"]);
        let lost = std::cell::Cell::new(true);
        let sent = run(&mut ScrapePlan::default(), &mut list, t0, 0..600, |r| {
            let many = r.hashes.len() > 1;
            (!lost.replace(false)).then_some(if many { ScrapeReads::All } else { ScrapeReads::Unclear })
        });
        let sizes: Vec<usize> = sent.iter().map(|(_, r)| r.hashes.len()).collect();
        assert_eq!(sizes, [50, 1, 50, 50, 49, 50]);
    }

    #[test]
    fn a_tracker_that_is_down_rests_longer_each_time_and_the_next_ones_are_asked() {
        let t0 = Instant::now();
        let mut plan = ScrapePlan::default();
        let trackers = ["udp://1.test:1", "udp://2.test:1", "udp://3.test:1", "udp://4.test:1"];
        let mut list = waiting(3, &trackers);
        let sent = run(&mut plan, &mut list, t0, 0..6 * 3600, |r| {
            (r.tracker.host_str() != Some("1.test")).then_some(ScrapeReads::All)
        });
        let of = |host: &str| -> Vec<u64> {
            sent.iter()
                .filter(|(_, r)| r.tracker.host_str() == Some(host))
                .map(|(s, _)| *s)
                .collect()
        };
        // Six hours: a dozen looks at the ones that work, and fewer and fewer at the dead one.
        assert!((11..=13).contains(&of("2.test").len()), "{:?}", of("2.test"));
        assert!(of("1.test").len() < 14, "{:?}", of("1.test"));
        let gaps: Vec<u64> = of("1.test").windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps[gaps.len() - 1] > 3600, "{gaps:?}");
        // While it rests, the fourth is asked in its stead.
        assert!(!of("4.test").is_empty());
    }

    /// One torrent a tracker fails on does not hold up the others there.
    #[test]
    fn a_torrent_the_tracker_refuses_goes_behind_the_others() {
        let t0 = Instant::now();
        let mut plan = ScrapePlan::default();
        let mut list = waiting(5, &["http://t.test/announce"]);
        let sent = run(&mut plan, &mut list, t0, 0..1200, |r| match &r.hashes[..] {
            [one] => (one != "0000").then_some(ScrapeReads::Unclear),
            _ => None,
        });
        let mut told: Vec<&str> = sent
            .iter()
            .filter(|(_, r)| r.hashes.len() == 1 && r.hashes[0] != "0000")
            .map(|(_, r)| r.hashes[0].as_str())
            .collect();
        told.sort();
        assert_eq!(told, ["0001", "0002", "0003", "0004"]);
    }

    /// Addresses of their own on one host (a key for each torrent) are one tracker.
    #[test]
    fn a_host_is_one_tracker_whatever_the_address() {
        let t0 = Instant::now();
        let mut plan = ScrapePlan::default();
        let mut list: Vec<Waiting> = (0..10)
            .map(|i| Waiting {
                hash: format!("{i}"),
                trackers: vec![(url(&format!("http://t.test/key{i}/announce")), None)],
            })
            .collect();
        let sent = run(&mut plan, &mut list, t0, 0..100, |_| Some(ScrapeReads::Unclear));
        assert_eq!(sent.len(), 10);
        assert!(sent.windows(2).all(|w| w[1].0 - w[0].0 >= 5));
    }
}
