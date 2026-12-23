//! BoltTorrent: what the DHT tells about itself (issue #37) and the search for one torrent's peers
//! started by hand.
//!
//! A lookup is one info hash in one address family: a torrent asks the IPv4 and the IPv6 tables
//! apart, and a hybrid torrent asks for its v1 hash and its truncated v2 hash. A torrent on a
//! dual-stack session is then two lookups, a hybrid one four.

use std::{
    collections::{HashMap, HashSet},
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use librqbit_core::hash_id::Id20;
use parking_lot::Mutex;
use serde::Serialize;
use tokio::sync::{
    Notify,
    mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
};

/// The shortest time between two searches of one torrent started by hand: clicks before it are
/// taken as the same search.
pub const MANUAL_SEARCH_GAP: Duration = Duration::from_secs(20);

/// The most searches started by hand that ask at one time: each asks up to hundreds of nodes, and
/// a click on "all torrents" must not become a flood.
pub const MANUAL_SEARCHES_AT_ONCE: usize = 16;

/// What a search started by hand did (`DhtState::search_now`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum SearchNow {
    /// A round was started in this many lookups.
    Started { lookups: usize },
    /// A round of this torrent is still asking nodes: the click joins it.
    Running,
    /// The last search by hand was a moment ago; the next one may start after this.
    TooSoon { wait_secs: u64 },
    /// `MANUAL_SEARCHES_AT_ONCE` searches by hand are asking already.
    TooMany,
    /// The routing tables are empty: there is nobody to ask yet.
    NoNodes,
    /// The DHT is not looking for this hash (a private torrent, one that is not running).
    NotSearching,
}

/// The counters of one DHT (`DhtStats`).
#[derive(Default)]
pub(crate) struct Counters {
    pub sent_bytes: AtomicU64,
    pub sent_packets: AtomicU64,
    pub received_bytes: AtomicU64,
    pub received_packets: AtomicU64,
    /// Rounds of get_peers started, in all lookups.
    pub rounds: AtomicU64,
    /// Of them, started by hand.
    pub manual_rounds: AtomicU64,
    /// Lookups that are asking nodes now.
    pub running: AtomicUsize,
}

impl Counters {
    pub fn sent(&self, bytes: usize) {
        self.sent_bytes.fetch_add(bytes as u64, Ordering::Relaxed);
        self.sent_packets.fetch_add(1, Ordering::Relaxed);
    }

    pub fn received(&self, bytes: usize) {
        self.received_bytes
            .fetch_add(bytes as u64, Ordering::Relaxed);
        self.received_packets.fetch_add(1, Ordering::Relaxed);
    }
}

/// The peers a search started by hand finds, an address as often as nodes name it. It ends when
/// the last lookup of the search has heard everybody out, or stopped with its torrent.
pub struct FoundByHand(UnboundedReceiver<SocketAddr>);

impl FoundByHand {
    pub async fn next(&mut self) -> Option<SocketAddr> {
        self.0.recv().await
    }
}

/// One of the `MANUAL_SEARCHES_AT_ONCE` places, given back when the search ends.
struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Held by every lookup of a search started by hand for as long as its round asks.
#[derive(Clone)]
pub(crate) struct ByHand {
    found: UnboundedSender<SocketAddr>,
    /// A person asked for it, and not the program for a slow download (issue #53).
    pub by_person: bool,
    _place: Arc<Place>,
}

/// What a round of a lookup has found so far.
#[derive(Default)]
pub(crate) struct Round {
    found: HashSet<SocketAddr>,
    by_hand: Option<ByHand>,
}

impl Round {
    pub fn add(&mut self, peer: SocketAddr) {
        self.found.insert(peer);
        if let Some(hand) = &self.by_hand {
            let _ = hand.found.send(peer);
        }
    }

    pub fn start_by_hand(&mut self, hand: Option<ByHand>) {
        if hand.is_some() {
            self.by_hand = hand;
        }
    }

    /// How many peers a round of the lookup's own schedule found; None for one started by hand,
    /// whose starter hears of them.
    pub fn scheduled(&self) -> Option<usize> {
        self.by_hand.is_none().then_some(self.found.len())
    }
}

/// Told after every round of a lookup that nobody started by hand: how many peers it found.
pub type RoundTold = Arc<dyn Fn(usize) + Send + Sync>;

/// One family's loop of a peer search: its own wake-up and whether its round is still asking.
#[derive(Default)]
pub(crate) struct Family {
    pub wake: Notify,
    pub busy: AtomicBool,
    /// Left for the round `wake` starts.
    pub by_hand: Mutex<Option<ByHand>>,
}

/// One torrent's peer search (one `RequestPeersStream`): its IPv4 and IPv6 loops.
pub(crate) struct Search {
    pub v4: Family,
    pub v6: Family,
    last_manual: Mutex<Option<Instant>>,
}

impl Search {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            v4: Family::default(),
            v6: Family::default(),
            last_manual: Mutex::new(None),
        })
    }

    pub fn family(&self, is_v4: bool) -> &Family {
        if is_v4 { &self.v4 } else { &self.v6 }
    }

    fn busy(&self) -> bool {
        self.v4.busy.load(Ordering::Relaxed) || self.v6.busy.load(Ordering::Relaxed)
    }
}

/// The running searches by info hash.
#[derive(Default)]
pub(crate) struct Searches {
    by_hash: Mutex<HashMap<Id20, Vec<Arc<Search>>>>,
    /// Searches started by hand that ask now.
    by_hand: Arc<AtomicUsize>,
}

impl Searches {
    pub fn add(&self, hash: Id20, search: Arc<Search>) {
        self.by_hash.lock().entry(hash).or_default().push(search);
    }

    pub fn remove(&self, hash: Id20, search: &Arc<Search>) {
        let mut map = self.by_hash.lock();
        if let Some(list) = map.get_mut(&hash) {
            list.retain(|s| !Arc::ptr_eq(s, search));
            if list.is_empty() {
                map.remove(&hash);
            }
        }
    }

    /// Info hashes searched for.
    pub fn hashes(&self) -> usize {
        self.by_hash.lock().len()
    }

    /// Wakes the searches of `hash` once (`families`: which tables have nodes to ask). What they
    /// find comes with `Started` only.
    pub fn search_now(
        &self,
        hash: Id20,
        families: [bool; 2],
        now: Instant,
        by_person: bool,
    ) -> (SearchNow, Option<FoundByHand>) {
        let map = self.by_hash.lock();
        let Some(list) = map.get(&hash).filter(|l| !l.is_empty()) else {
            return (SearchNow::NotSearching, None);
        };
        let lookups = families.iter().filter(|f| **f).count() * list.len();
        if lookups == 0 {
            return (SearchNow::NoNodes, None);
        }
        if list.iter().any(|s| s.busy()) {
            return (SearchNow::Running, None);
        }
        let last = list.iter().filter_map(|s| *s.last_manual.lock()).max();
        if let Some(wait) = last
            .map(|at| MANUAL_SEARCH_GAP.saturating_sub(now.saturating_duration_since(at)))
            .filter(|w| !w.is_zero())
        {
            let wait_secs = wait.as_secs_f64().ceil() as u64;
            return (SearchNow::TooSoon { wait_secs }, None);
        }
        // Counted under `by_hash`: two clicks at once cannot both take the last place.
        if self.by_hand.load(Ordering::Relaxed) >= MANUAL_SEARCHES_AT_ONCE {
            return (SearchNow::TooMany, None);
        }
        self.by_hand.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = unbounded_channel();
        let hand = ByHand {
            found: tx,
            by_person,
            _place: Arc::new(Place(self.by_hand.clone())),
        };
        for s in list {
            *s.last_manual.lock() = Some(now);
            for (is_v4, has_nodes) in [(true, families[0]), (false, families[1])] {
                if has_nodes {
                    let family = s.family(is_v4);
                    *family.by_hand.lock() = Some(hand.clone());
                    // A stored permit: a loop between its rounds takes it on its next wait.
                    family.wake.notify_one();
                }
            }
        }
        (SearchNow::Started { lookups }, Some(FoundByHand(rx)))
    }
}

/// Keeps `Counters::running` right while a lookup's round asks nodes, also when its task is
/// aborted half-way.
pub(crate) struct Running<'a> {
    counters: &'a Counters,
    family: &'a Family,
    on: bool,
}

impl<'a> Running<'a> {
    pub fn new(counters: &'a Counters, family: &'a Family) -> Self {
        Self {
            counters,
            family,
            on: false,
        }
    }

    /// True when this ended a round.
    pub fn set(&mut self, on: bool) -> bool {
        if on == self.on {
            return false;
        }
        self.on = on;
        self.family.busy.store(on, Ordering::Relaxed);
        if on {
            self.counters.running.fetch_add(1, Ordering::Relaxed);
        } else {
            self.counters.running.fetch_sub(1, Ordering::Relaxed);
        }
        !on
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(b: u8) -> Id20 {
        Id20::new([b; 20])
    }

    #[test]
    fn a_search_by_hand_wakes_only_its_own_torrent() {
        let searches = Searches::default();
        let (a, b) = (Search::new(), Search::new());
        searches.add(hash(1), a.clone());
        searches.add(hash(2), b.clone());
        let now = Instant::now();
        let ask = |h, families, at| searches.search_now(hash(h), families, at, true).0;
        assert_eq!(ask(1, [true, false], now), SearchNow::Started { lookups: 1 });
        // a's IPv4 loop holds a permit, nobody else does
        let permit = |f: &Family| {
            let mut n = std::pin::pin!(f.wake.notified());
            n.as_mut().enable()
        };
        assert!(permit(&a.v4));
        assert!(!permit(&a.v6), "no nodes in the IPv6 table: nothing to wake");
        assert!(!permit(&b.v4) && !permit(&b.v6));
        // clicks right after are the same search
        assert_eq!(
            ask(1, [true, false], now + Duration::from_secs(5)),
            SearchNow::TooSoon { wait_secs: 15 }
        );
        assert_eq!(
            ask(1, [true, true], now + MANUAL_SEARCH_GAP),
            SearchNow::Started { lookups: 2 }
        );
        assert_eq!(ask(3, [true, true], now), SearchNow::NotSearching);
        assert_eq!(ask(2, [false, false], now), SearchNow::NoNodes);
        searches.remove(hash(2), &b);
        assert_eq!(searches.hashes(), 1);
    }

    #[test]
    fn a_running_round_takes_the_click_and_is_counted_once() {
        let searches = Searches::default();
        let counters = Counters::default();
        let a = Search::new();
        searches.add(hash(1), a.clone());
        {
            let mut running = Running::new(&counters, &a.v4);
            assert!(!running.set(true));
            assert!(!running.set(true));
            assert_eq!(counters.running.load(Ordering::Relaxed), 1);
            assert_eq!(
                searches.search_now(hash(1), [true, true], Instant::now(), true).0,
                SearchNow::Running
            );
            assert!(running.set(false), "the round is over");
            running.set(true);
            // dropped while asking: the task was aborted
        }
        assert_eq!(counters.running.load(Ordering::Relaxed), 0);
        assert!(!a.v4.busy.load(Ordering::Relaxed));
    }

    /// "Search DHT now" on a thousand torrents starts sixteen; the next may go when one of them
    /// is done, also when its torrent stopped before the search came to its turn.
    #[tokio::test]
    async fn only_so_many_searches_by_hand_ask_at_once() {
        let searches = Searches::default();
        let all: Vec<_> = (0..30).map(|i| (hash(i), Search::new())).collect();
        for (h, s) in &all {
            searches.add(*h, s.clone());
        }
        let now = Instant::now();
        let mut started = Vec::new();
        for (h, _) in &all {
            match searches.search_now(*h, [true, true], now, true) {
                (SearchNow::Started { lookups: 2 }, Some(found)) => started.push(found),
                (SearchNow::TooMany, None) => {}
                (other, _) => panic!("{other:?}"),
            }
        }
        assert_eq!(started.len(), MANUAL_SEARCHES_AT_ONCE);
        let more = || searches.search_now(all[20].0, [true, true], now, true).0;

        // The first one's two lookups ask, one after the other ends.
        let peer: SocketAddr = "10.0.0.1:1".parse().unwrap();
        let round = |family: &Family| {
            let mut round = Round::default();
            round.start_by_hand(family.by_hand.lock().take());
            round.add(peer);
            assert_eq!(round.scheduled(), None);
            round
        };
        drop(round(&all[0].1.v4));
        assert_eq!(more(), SearchNow::TooMany, "its other lookup still asks");
        drop(round(&all[0].1.v6));
        assert_eq!(started[0].next().await, Some(peer));
        assert_eq!(started[0].next().await, Some(peer));
        assert_eq!(started[0].next().await, None, "both are done");
        assert_eq!(more(), SearchNow::Started { lookups: 2 });

        // The second one's torrent stops before its search asked anybody.
        let (h, s) = &all[1];
        searches.remove(*h, s);
        *s.v4.by_hand.lock() = None;
        *s.v6.by_hand.lock() = None;
        assert_eq!(started[1].next().await, None);
    }
}
