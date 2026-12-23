//! BoltTorrent (issue #51): the last useful peers of each torrent. A peer is useful when it was
//! connected and data went one way or the other. One that drops off is called back by the torrent
//! itself (`torrent_state::live::call_back`), without a tracker, the DHT or another peer naming it
//! again, and a torrent that starts calls the ones it knows at once.
//!
//! The book is the caller's: it outlives the session, and the caller may keep it on the disk
//! ([`PeerBook::all`], [`PeerBook::put`]). Give each network its own one: the peers met through
//! one adapter are none of the other's business.

use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use librqbit_core::hash_id::Id20;
use parking_lot::Mutex;
use tokio::sync::Notify;

/// Useful peers kept per torrent unless told otherwise, and the most a list may hold.
pub const REMEMBERED_PEERS: usize = 50;
pub const MAX_REMEMBERED_PEERS: usize = 500;

/// How long after its connection broke a peer is called: soon, then more and more rarely. After
/// the last of these it is given up, about a day after it was lost.
const LADDER: [Duration; 9] = [
    Duration::from_secs(10),
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
    Duration::from_secs(3600),
    Duration::from_secs(2 * 3600),
    Duration::from_secs(4 * 3600),
    Duration::from_secs(8 * 3600),
    Duration::from_secs(8 * 3600),
];
/// Tests climb the ladder this many times faster.
const FASTER: u32 = if cfg!(test) { 50 } else { 1 };
/// A call out of turn, made because more peers are wanted (issue #53), comes no sooner than this
/// after the last one; twice as long after each that brought nothing, up to an hour or so.
const OUT_OF_TURN_AFTER: Duration = Duration::from_secs(2 * 60);
const OUT_OF_TURN_DOUBLES: u32 = 5;

/// The pause before call number `tries` (from 0), a fifth shorter or longer as `luck` (0 to 1)
/// has it: the peers of a line that broke are not all called in the same second.
fn pause(tries: usize, luck: f64) -> Option<Duration> {
    LADDER.get(tries).map(|step| step.mul_f64(0.8 + 0.4 * luck))
}

/// A peer worth a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsefulPeer {
    /// Where it is reached: not the port it called us from.
    pub addr: SocketAddr,
    /// When it was last connected, in seconds since 1970.
    pub seen: u64,
    /// It had the whole torrent then.
    pub seed: bool,
    /// Where we know it from: a mask of `PEER_SOURCE_*`.
    pub from: u8,
}

struct Entry {
    peer: UsefulPeer,
    /// Calls planned since it last stayed for a while.
    tries: usize,
    again_at: Option<Instant>,
    /// When it was to be called, while a call out of turn is made: if that one brings nothing, the
    /// peer waits for its turn as before. So these calls neither use up the tries of the day nor
    /// put off the day it is given up.
    own_turn: Option<Instant>,
    /// Calls out of turn since it last stayed.
    out_of_turn: u32,
    /// When it was lost, or could last not be reached.
    lost_at: Option<Instant>,
}

impl Entry {
    fn new(peer: UsefulPeer) -> Self {
        Self { peer, tries: 0, again_at: None, own_turn: None, out_of_turn: 0, lost_at: None }
    }
}

#[derive(Default)]
struct List {
    peers: Vec<Entry>,
    /// Who sent bad data: never kept again.
    spoiled: HashSet<IpAddr>,
}

/// The useful peers of one torrent. Its lock is taken last: nothing else is locked under it.
#[derive(Default)]
pub(crate) struct TorrentPeers {
    list: Mutex<List>,
    /// A call was planned, or those put off may be made now.
    pub changed: Notify,
    common: Arc<Common>,
}

/// Whether the way to the network is the one the peers of the book were met on. `None`: there is
/// no network now.
pub type SameWay = Arc<dyn Fn() -> Option<bool> + Send + Sync>;

/// What the lists of a book share.
#[derive(Default)]
struct Common {
    revision: AtomicU64,
    /// Since when the network is reached the way it is now ([`PeerBook::other_way`]).
    this_way_since: Mutex<Option<Instant>>,
    same_way: Mutex<Option<SameWay>>,
}

impl TorrentPeers {
    fn touched(&self) {
        self.common.revision.fetch_add(1, Ordering::Relaxed);
    }

    /// Whether a connection made at `since` was made the way the network is reached now.
    pub fn met_this_way(&self, since: Instant) -> bool {
        self.common.this_way_since.lock().is_none_or(|from| since >= from)
    }

    /// Asked right before a peer that was met is called ([`PeerBook::ask_before_calls`]).
    pub fn same_way(&self) -> Option<bool> {
        let ask = self.common.same_way.lock().clone();
        ask.map_or(Some(true), |ask| ask())
    }

    /// Keeps `peer`, or brings what is known of it up to date. Past `limit` the one seen longest
    /// ago goes.
    pub fn note(&self, peer: UsefulPeer, limit: usize) {
        let mut list = self.list.lock();
        if limit == 0 || list.spoiled.contains(&peer.addr.ip()) {
            return;
        }
        match list.peers.iter_mut().find(|e| e.peer.addr == peer.addr) {
            Some(e) => {
                let from = e.peer.from | peer.from;
                let news = (e.peer.from, e.peer.seed) != (from, peer.seed);
                e.peer = UsefulPeer { from, ..peer };
                if !news {
                    return;
                }
            }
            None => list.peers.push(Entry::new(peer)),
        }
        while list.peers.len() > limit {
            let last = list.peers.len() - 1;
            // Of those seen in the same second, the one noted first.
            let oldest = (0..list.peers.len())
                .filter(|i| list.peers[*i].peer.addr != peer.addr)
                .min_by_key(|i| list.peers[*i].peer.seen)
                .unwrap_or(last);
            list.peers.remove(oldest);
        }
        self.touched();
    }

    pub fn knows(&self, addr: SocketAddr) -> bool {
        self.list.lock().peers.iter().any(|e| e.peer.addr == addr)
    }

    /// Plans the next call to a peer that is gone. `stayed`: the connection that ended had lasted
    /// for a while. One that takes a block and goes, again and again, is called ever more rarely
    /// all the same. Returns false when the last call was made: the peer is given up and
    /// forgotten.
    pub fn plan(&self, addr: SocketAddr, stayed: bool) -> bool {
        self.plan_at(addr, stayed, Instant::now())
    }

    fn plan_at(&self, addr: SocketAddr, stayed: bool, now: Instant) -> bool {
        let mut list = self.list.lock();
        let Some(i) = list.peers.iter().position(|e| e.peer.addr == addr) else {
            return false;
        };
        let e = &mut list.peers[i];
        e.lost_at = Some(now);
        if stayed {
            (e.tries, e.out_of_turn, e.own_turn) = (0, 0, None);
        }
        if let Some(turn) = e.own_turn.take().filter(|turn| *turn > now) {
            e.again_at = Some(turn);
            drop(list);
            self.changed.notify_one();
            return true;
        }
        match pause(e.tries, rand::random_range(0.0..1.0)) {
            Some(pause) => {
                e.tries += 1;
                e.again_at = Some(now + pause / FASTER);
                drop(list);
                self.changed.notify_one();
                true
            }
            None => {
                list.peers.remove(i);
                self.touched();
                false
            }
        }
    }

    /// The peer is here again, or need not be called.
    pub fn unplan(&self, addr: SocketAddr) -> bool {
        let mut list = self.list.lock();
        let e = list.peers.iter_mut().find(|e| e.peer.addr == addr);
        e.is_some_and(|e| e.again_at.take().is_some())
    }

    /// More peers are wanted: those that wait are called now, out of turn, unless they were tried
    /// a short while ago ([`OUT_OF_TURN_AFTER`]). `at_once`: all of them, because a person has
    /// chosen more to download.
    pub fn call_out_of_turn(&self, at_once: bool) {
        self.call_out_of_turn_at(at_once, Instant::now());
        self.changed.notify_one();
    }

    fn call_out_of_turn_at(&self, at_once: bool, now: Instant) {
        for e in &mut self.list.lock().peers {
            let Some(turn) = e.again_at.filter(|at| *at > now) else {
                continue;
            };
            let rest = OUT_OF_TURN_AFTER * 2u32.pow(e.out_of_turn.min(OUT_OF_TURN_DOUBLES)) / FASTER;
            let tried_lately = e.lost_at.is_some_and(|at| now.saturating_duration_since(at) < rest);
            if at_once || !tried_lately {
                e.out_of_turn += 1;
                e.own_turn = Some(turn);
                e.again_at = Some(now);
            }
        }
    }

    /// When the next call is to be made.
    pub fn next_call(&self) -> Option<Instant> {
        self.list.lock().peers.iter().filter_map(|e| e.again_at).min()
    }

    /// The peers whose time has come.
    pub fn take_due(&self) -> Vec<SocketAddr> {
        self.take_due_at(Instant::now())
    }

    fn take_due_at(&self, now: Instant) -> Vec<SocketAddr> {
        let mut list = self.list.lock();
        let due = list.peers.iter_mut().filter(|e| e.again_at.is_some_and(|at| at <= now));
        due.map(|e| {
            e.again_at = None;
            e.peer.addr
        })
        .collect()
    }

    /// The peers that will be called, and in how long.
    pub fn waiting(&self) -> HashMap<SocketAddr, Duration> {
        let now = Instant::now();
        let list = self.list.lock();
        list.peers
            .iter()
            .filter_map(|e| Some((e.peer.addr, e.again_at?.saturating_duration_since(now))))
            .collect()
    }

    /// The torrent starts: everyone, those seen last first, as if none had been called yet.
    pub fn begin(&self, limit: usize) -> Vec<UsefulPeer> {
        let mut list = self.list.lock();
        list.peers.sort_by_key(|e| std::cmp::Reverse(e.peer.seen));
        if list.peers.len() > limit {
            list.peers.truncate(limit);
            self.touched();
        }
        let begun = list.peers.iter_mut().map(|e| {
            *e = Entry::new(e.peer);
            e.peer
        });
        begun.collect()
    }

    pub fn forget(&self, addr: SocketAddr) {
        let mut list = self.list.lock();
        let before = list.peers.len();
        list.peers.retain(|e| e.peer.addr != addr);
        if list.peers.len() != before {
            self.touched();
        }
    }

    /// This address sent a piece that does not match its hash.
    pub fn spoil(&self, ip: IpAddr) {
        /// More of them say something of the torrent rather than of the peers.
        const MAX_NOTED: usize = 1000;
        let mut list = self.list.lock();
        if list.spoiled.len() < MAX_NOTED {
            list.spoiled.insert(ip);
        }
        let before = list.peers.len();
        list.peers.retain(|e| e.peer.addr.ip() != ip);
        if list.peers.len() != before {
            self.touched();
        }
    }

    pub fn is_spoiled(&self, ip: IpAddr) -> bool {
        self.list.lock().spoiled.contains(&ip)
    }

    fn all(&self) -> Vec<UsefulPeer> {
        self.list.lock().peers.iter().map(|e| e.peer).collect()
    }

    fn clear(&self) {
        let mut list = self.list.lock();
        if !list.peers.is_empty() {
            list.peers.clear();
            self.touched();
        }
    }
}

/// The useful peers of the torrents of one network.
#[derive(Default)]
pub struct PeerBook {
    torrents: Mutex<HashMap<Id20, Arc<TorrentPeers>>>,
    common: Arc<Common>,
}

impl std::fmt::Debug for PeerBook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeerBook").field("torrents", &self.torrents.lock().len()).finish()
    }
}

impl PeerBook {
    pub(crate) fn of(&self, torrent: Id20) -> Arc<TorrentPeers> {
        let mut torrents = self.torrents.lock();
        let list = torrents.entry(torrent).or_insert_with(|| {
            Arc::new(TorrentPeers { common: self.common.clone(), ..Default::default() })
        });
        list.clone()
    }

    /// The torrents that have useful peers, with them.
    pub fn all(&self) -> Vec<(Id20, Vec<UsefulPeer>)> {
        let torrents = self.torrents.lock();
        let lists = torrents.iter().map(|(hash, list)| (*hash, list.all()));
        lists.filter(|(_, peers)| !peers.is_empty()).collect()
    }

    /// Gives a torrent the peers kept of it.
    pub fn put(&self, torrent: Id20, peers: impl IntoIterator<Item = UsefulPeer>) {
        let list = self.of(torrent);
        for peer in peers {
            list.note(peer, MAX_REMEMBERED_PEERS);
        }
    }

    /// The torrent is gone from the list.
    pub fn forget(&self, torrent: Id20) {
        if let Some(list) = self.torrents.lock().remove(&torrent) {
            list.clear();
        }
    }

    /// Nobody is remembered. A running torrent goes on with an empty list.
    pub fn clear(&self) {
        for list in self.torrents.lock().values() {
            list.clear();
        }
    }

    /// The network is reached another way than before (another adapter, a proxy, a VPN that came or
    /// went): whoever was met until now would learn that both addresses are one computer's, so
    /// everybody is forgotten, and who is still connected from before is not remembered either.
    /// For a session that runs meanwhile there is `Session::network_changed`.
    pub fn other_way(&self) {
        *self.common.this_way_since.lock() = Some(Instant::now());
        self.clear();
    }

    /// `same_way` is asked right before each call to a peer that was met, because the way may have
    /// changed a moment ago with nobody told yet. It has to be quick.
    pub fn ask_before_calls(&self, same_way: SameWay) {
        *self.common.same_way.lock() = Some(same_way);
    }

    /// What [`Self::ask_before_calls`] was given says now.
    pub fn same_way(&self) -> Option<bool> {
        let ask = self.common.same_way.lock().clone();
        ask.map_or(Some(true), |ask| ask())
    }

    /// Another number when a peer came into a list or left one, not each time one is seen.
    pub fn revision(&self) -> u64 {
        self.common.revision.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(n: u8, seen: u64) -> UsefulPeer {
        UsefulPeer { addr: ([10, 0, 0, n], 6881).into(), seen, seed: false, from: 1 }
    }

    fn known(list: &TorrentPeers) -> Vec<u8> {
        let mut known: Vec<u8> = list
            .all()
            .iter()
            .map(|p| match p.addr.ip() {
                IpAddr::V4(a) => a.octets()[3],
                IpAddr::V6(_) => 0,
            })
            .collect();
        known.sort_unstable();
        known
    }

    #[test]
    fn the_pauses_grow_and_end() {
        let secs = |tries, luck| pause(tries, luck).map(|d| d.as_secs());
        assert_eq!((secs(0, 0.0), secs(0, 0.5), secs(0, 1.0)), (Some(8), Some(10), Some(12)));
        assert_eq!((secs(1, 0.0), secs(1, 0.5), secs(1, 1.0)), (Some(48), Some(60), Some(72)));
        assert_eq!(secs(2, 0.5), Some(300));
        let whole: u64 = (0..).map_while(|n| secs(n, 0.5)).sum();
        assert!((23 * 3600..24 * 3600).contains(&whole), "{whole}");
        assert_eq!(secs(LADDER.len(), 0.0), None);
    }

    #[test]
    fn the_oldest_make_room_and_a_limit_of_zero_keeps_nobody() {
        let list = TorrentPeers::default();
        for (n, seen) in [(1, 100), (2, 50), (3, 200)] {
            list.note(peer(n, seen), 3);
        }
        list.note(peer(4, 10), 3);
        assert_eq!(known(&list), [1, 3, 4], "the new one stays, however old");
        list.note(peer(4, 300), 3);
        list.note(peer(5, 300), 3);
        assert_eq!(known(&list), [3, 4, 5]);
        assert_eq!(list.begin(2).iter().map(|p| p.seen).collect::<Vec<_>>(), [300, 300]);
        assert_eq!(known(&list), [4, 5]);
        list.note(peer(6, 400), 0);
        assert_eq!(known(&list), [4, 5]);
    }

    #[test]
    fn a_peer_is_given_up_unless_it_stays() {
        let list = TorrentPeers::default();
        let p = peer(1, 1);
        assert!(!list.plan(p.addr, true), "not one of ours");
        list.note(p, 5);
        for n in 0..LADDER.len() {
            assert!(list.plan(p.addr, false), "call {n}");
        }
        assert!(list.waiting().contains_key(&p.addr));
        // It was here for a while: from the start.
        for n in 0..LADDER.len() {
            assert!(list.plan(p.addr, n == 0), "call {n} after it was here");
        }
        assert!(list.unplan(p.addr) && list.next_call().is_none());
        assert!(!list.plan(p.addr, false));
        assert!(!list.knows(p.addr) && list.next_call().is_none());
    }

    /// A peer that is off, and a slow download that looks for more peers all day (at the minutes
    /// `more_peers` searches at when nothing comes of it). Returns how many calls were made in turn and
    /// out of turn, and after how many hours it was given up. Every call takes ten seconds.
    fn a_day_away(searches: bool) -> (usize, usize, f64) {
        let real = |d: Duration| d.as_secs_f64() * f64::from(FASTER);
        let list = TorrentPeers::default();
        let p = peer(1, 1);
        list.note(p, 5);
        let begin = Instant::now();
        let mut searches: Vec<Duration> = match searches {
            true => [0, 1, 3, 8].into_iter().chain((0..400).map(|n| 23 + 15 * n)).collect(),
            false => Vec::new(),
        }
        .into_iter()
        .map(|min: u64| Duration::from_secs(min * 60) / FASTER)
        .collect();
        searches.reverse();
        assert!(list.plan_at(p.addr, true, begin));
        let (mut all, mut extra) = (0, 0);
        loop {
            let turn = list.next_call().expect("it waits for a call");
            if let Some(search) = searches.last().map(|s| begin + *s).filter(|s| *s < turn) {
                searches.pop();
                list.call_out_of_turn_at(false, search);
                if list.next_call() != Some(search) {
                    continue;
                }
                extra += 1;
            }
            let now = list.next_call().unwrap();
            assert_eq!(list.take_due_at(now), [p.addr]);
            all += 1;
            let failed = now + Duration::from_secs(10) / FASTER;
            if !list.plan_at(p.addr, false, failed) {
                return (all - extra, extra, real(failed - begin) / 3600.0);
            }
        }
    }

    #[test]
    fn searches_neither_use_up_the_day_nor_make_it_longer() {
        let (own, extra, hours) = a_day_away(false);
        assert_eq!((own, extra), (LADDER.len(), 0));
        assert!((18.0..29.0).contains(&hours), "{hours}");
        let (own, extra, hours) = a_day_away(true);
        assert!((18.0..29.0).contains(&hours), "given up after {hours} h");
        // A turn that comes in the ten seconds of a call out of turn is that call.
        assert!(own + 2 >= LADDER.len(), "every try of the day is there: {own}");
        // Every quarter of an hour somebody wanted more peers, a hundred times in all.
        assert!((10..35).contains(&extra), "{extra} calls out of turn");
        assert!(!TorrentPeers::default().plan(peer(1, 1).addr, false));
    }

    #[test]
    fn a_call_out_of_turn_gives_the_turn_back() {
        let list = TorrentPeers::default();
        let p = peer(1, 1);
        list.note(p, 5);
        let begin = Instant::now();
        let after = |secs: u64| begin + Duration::from_secs(secs) / FASTER;
        for n in 0..4 {
            assert!(list.plan_at(p.addr, n == 0, begin));
        }
        let turn = list.next_call();
        list.call_out_of_turn_at(false, after(100));
        assert_eq!(list.next_call(), turn, "tried less than two minutes ago");
        list.call_out_of_turn_at(true, after(100));
        assert_eq!(list.next_call(), Some(after(100)), "a person wants it");
        // Asked again while that call is made: nothing more to do.
        assert_eq!(list.take_due_at(after(100)), [p.addr]);
        list.call_out_of_turn_at(true, after(101));
        assert_eq!(list.next_call(), None);
        assert!(list.plan_at(p.addr, false, after(110)));
        assert_eq!(list.next_call(), turn);
        // The next one has to wait twice as long.
        list.call_out_of_turn_at(false, after(110 + 239));
        assert_eq!(list.next_call(), turn);
        list.call_out_of_turn_at(false, after(110 + 241));
        assert_eq!(list.next_call(), Some(after(110 + 241)));
        // It came and stayed: from the start.
        list.take_due_at(after(400));
        list.unplan(p.addr);
        assert!(list.plan_at(p.addr, true, after(9000)));
        assert!(list.next_call() < Some(after(9013)));
    }

    #[test]
    fn another_way_to_the_network_is_a_new_book() {
        let book = PeerBook::default();
        let a = Id20::new([1; 20]);
        book.put(a, [peer(1, 1)]);
        let running = book.of(a);
        let before = Instant::now();
        assert!(running.met_this_way(before) && running.same_way() == Some(true));
        std::thread::sleep(Duration::from_millis(5));
        book.other_way();
        assert!(book.all().is_empty());
        assert!(!running.met_this_way(before) && running.met_this_way(Instant::now()));
        assert!(!book.of(Id20::new([2; 20])).met_this_way(before), "for every torrent");
        book.ask_before_calls(Arc::new(|| Some(false)));
        assert_eq!(running.same_way(), Some(false));
    }

    #[test]
    fn who_sent_bad_data_is_not_kept_on_any_port() {
        let list = TorrentPeers::default();
        list.note(peer(1, 1), 5);
        list.note(peer(2, 1), 5);
        list.spoil([10, 0, 0, 1].into());
        assert_eq!(known(&list), [2]);
        list.note(UsefulPeer { addr: ([10, 0, 0, 1], 7000).into(), ..peer(1, 2) }, 5);
        assert_eq!(known(&list), [2]);
    }

    #[test]
    fn a_book_counts_who_comes_and_goes() {
        let book = PeerBook::default();
        let (a, b) = (Id20::new([1; 20]), Id20::new([2; 20]));
        book.put(a, [peer(1, 1), peer(2, 2)]);
        let _nobody = book.of(b);
        assert_eq!(book.all().len(), 1);
        let before = book.revision();
        book.put(a, [peer(1, 5)]);
        assert_eq!(book.revision(), before, "seen again: nothing to write for");
        let running = book.of(a);
        book.clear();
        assert!(book.revision() > before && running.all().is_empty());
        running.note(peer(3, 3), 5);
        assert_eq!(book.all().len(), 1, "a running torrent keeps its place in the book");
        book.forget(a);
        assert!(book.all().is_empty());
    }
}
