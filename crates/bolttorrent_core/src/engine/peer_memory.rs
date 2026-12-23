//! Issue #51: the last useful peers of each torrent, across restarts. The sessions keep them
//! (`librqbit::PeerBook`), Air and Intake each its own: who was met through Air's adapter is never
//! called past it. Here they get a file of their own, `peers.json`, away from the torrent list:
//! written when somebody came or went, at most every ten minutes, and as the program closes. It
//! may be lost at any time: the trackers name the peers again.
//!
//! In anonymous mode Intake's peers are forgotten with each of its sessions and never written: a
//! new session has a new name (peer ID), and one that called the same people at once would tell
//! them who it was before.
//!
//! For the same reason a list belongs to the way the network was reached when its peers were met: a
//! peer that knew the address at home would learn the one of a VPN with the first call through it.
//! The way ([`Road::way`]) is the proxy and the adapter with its IPv4 address; for downloads bound to
//! no adapter, the adapter the system sends them through. So a VPN that reconnects with the address
//! it had on its adapter is the same way, and with another one it is not, because it may be another
//! VPN. The way is compared when a session starts, once a second while it runs unbound
//! ([`Shared::follow_the_way`]), and right before each call. It stands in the file too, so the peers
//! of last time come back only over the way they were met on.

use std::{
    collections::{BTreeMap, HashMap},
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use librqbit::{Id20, PeerBook, UsefulPeer};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::Shared;
use crate::{
    store::{Kind, Seed, Store, write_atomic},
    telemetry::unix_now,
};

const FILE: &str = "peers.json";
/// One not seen for this long has another address by now, or left.
const KEPT_FOR_SECS: u64 = 7 * 86_400;

/// A peer as the file has it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Line {
    /// "1.2.3.4:6881", or an I2P peer's ".b32.i2p" name.
    at: String,
    seen: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    seed: bool,
    /// Where it was known from (`PEER_SOURCE_*`): what a private torrent may keep goes by it.
    from: u8,
}

/// The peers by torrent.
type Lines = BTreeMap<String, Vec<Line>>;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    /// The way each of the lists was met on; without one nobody knows, and the list is not used.
    air_way: Option<String>,
    intake_way: Option<String>,
    air: Lines,
    intake: Lines,
}

/// How a session reaches the network, from what it is started with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Road {
    /// The adapter it is bound to. None: the one the system chooses.
    pub adapter: Option<String>,
    pub proxy: Option<String>,
}

/// An adapter as it is now: its name and its IPv4 address.
type Adapter = (String, Ipv4Addr);
/// Looks at the adapter called so, or at the one the system sends traffic to the Internet through.
type Look = Arc<dyn Fn(Option<&str>) -> Option<Adapter> + Send + Sync>;

/// The address the system sends traffic to the Internet from. Asked of the system, not read from its
/// table of routes: VPN programs often leave the default route alone and put narrower ones over it.
/// Connecting a UDP socket sends nothing.
fn own_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(1, 1, 1, 1), 53)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// How this computer is looked at. The list of its adapters takes milliseconds, and many calls may
/// be due at once: while the address is the one of a moment ago, so is the adapter.
fn system() -> Look {
    const A_MOMENT: Duration = Duration::from_secs(2);
    let seen: Mutex<HashMap<Option<String>, (Instant, Adapter)>> = Mutex::default();
    Arc::new(move |wanted| {
        let own = if wanted.is_none() { Some(own_address()?) } else { None };
        let is_there = |ip: Ipv4Addr| match own {
            Some(own) => own == ip,
            None => UdpSocket::bind((ip, 0)).is_ok(),
        };
        let key = wanted.map(str::to_owned);
        let last = seen.lock().get(&key).cloned();
        if let Some((at, adapter)) = last
            && at.elapsed() < A_MOMENT
            && is_there(adapter.1)
        {
            return Some(adapter);
        }
        let adapters = librqbit::dualstack::list_adapters().ok()?;
        let found = adapters.into_iter().filter(|a| a.up).find(|a| match (wanted, own) {
            (Some(name), _) => a.is_called(name),
            (None, own) => own.is_some_and(|ip| a.ipv4.contains(&ip)),
        })?;
        let adapter = (found.name, own.or(found.ipv4.first().copied())?);
        seen.lock().insert(key, (Instant::now(), adapter.clone()));
        Some(adapter)
    })
}

impl Road {
    /// The session starts anew before its way can change.
    fn is_fixed(&self) -> bool {
        self.adapter.is_some() || self.proxy.is_some()
    }

    /// The way to the network now, as a mark that says nothing of it: a proxy's address may hold a
    /// password. None: there is no network, or it cannot be told.
    fn way(&self, look: &Look) -> Option<String> {
        let through = match (&self.adapter, &self.proxy) {
            // Whatever carries it to the proxy, the peers see the proxy.
            (None, Some(_)) => None,
            (adapter, _) => Some(look(adapter.as_deref())?),
        };
        let hash = librqbit::sha256(format!("{:?} {through:?}", self.proxy).as_bytes());
        Some(hash[..16].iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// The peers of one network.
#[derive(Default)]
struct Kept {
    book: Arc<PeerBook>,
    /// The way they were met on, and how the running session reaches the network.
    met_on: Arc<Mutex<Option<String>>>,
    road: Arc<Mutex<Road>>,
}

impl Kept {
    /// The book asks about the way before each call by itself (`PeerBook::ask_before_calls`).
    fn new(book: PeerBook, met_on: Option<String>, look: &Look) -> Self {
        let kept = Self { book: Arc::new(book), met_on: Arc::new(Mutex::new(met_on)), ..Default::default() };
        let (met_on, road, look) = (kept.met_on.clone(), kept.road.clone(), look.clone());
        kept.book.ask_before_calls(Arc::new(move || {
            let road = road.lock().clone();
            let way = road.way(&look)?;
            Some(met_on.lock().as_ref() == Some(&way))
        }));
        kept
    }

    /// Whether the way is another one than that of the list. The new one is noted, once `forget` has
    /// emptied the list.
    fn follow(&self, look: &Look, forget: impl FnOnce()) -> bool {
        let road = self.road.lock().clone();
        // Without a network nobody is called, and it may come back as it was.
        let Some(way) = road.way(look) else { return false };
        if self.met_on.lock().as_ref() == Some(&way) {
            return false;
        }
        forget();
        *self.met_on.lock() = Some(way);
        true
    }
}

pub(super) struct PeerMemory {
    path: PathBuf,
    air: Kept,
    intake: Kept,
    look: Look,
    /// Intake's running session is an anonymous one.
    anonymous: AtomicBool,
    /// The books' revisions as they were last written. Held while the file is written, and while
    /// a list is emptied for another way: the file never has the peers of one with the other.
    written: Mutex<(u64, u64)>,
}

impl PeerMemory {
    /// What the file says of the torrents in the list. One that cannot be read counts for nothing.
    pub fn load(data_dir: &Path, store: &Store) -> Self {
        Self::load_with(data_dir, store, system())
    }

    fn load_with(data_dir: &Path, store: &Store, look: Look) -> Self {
        let path = data_dir.join(FILE);
        let file: File = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                tracing::warn!("{FILE} is damaged, the peers in it are forgotten: {e}");
                File::default()
            }),
            Err(_) => File::default(),
        };
        let anonymous = store.settings.net.anonymous;
        let kinds: HashMap<&str, Kind> =
            store.seeds.iter().map(|s: &Seed| (s.info_hash.as_str(), s.kind)).collect();
        let now = unix_now();
        let book = |kind: Kind, lines: Lines| {
            let book = PeerBook::default();
            for (hash, peers) in lines {
                if kinds.get(hash.as_str()) == Some(&kind)
                    && let Ok(hash) = hash.parse::<Id20>()
                {
                    book.put(hash, peers.iter().filter_map(|line| line.read(now)));
                }
            }
            book
        };
        let intake = if anonymous { Lines::default() } else { file.intake };
        let (air, intake) = (book(Kind::Air, file.air), book(Kind::Intake, intake));
        let written = Mutex::new((air.revision(), intake.revision()));
        let air = Kept::new(air, file.air_way, &look);
        let intake = Kept::new(intake, file.intake_way, &look);
        Self { path, air, intake, look, anonymous: AtomicBool::new(anonymous), written }
    }

    fn kept(&self, kind: Kind) -> &Kept {
        match kind {
            Kind::Air => &self.air,
            Kind::Intake => &self.intake,
        }
    }

    /// The peers a session of `kind` that is about to start calls.
    pub fn for_session(&self, kind: Kind, anonymous: bool, road: Road) -> Arc<PeerBook> {
        let _written = self.written.lock();
        let kept = self.kept(kind);
        if kind == Kind::Intake && (self.anonymous.swap(anonymous, Ordering::SeqCst) || anonymous) {
            kept.book.other_way();
        }
        *kept.road.lock() = road;
        if kept.follow(&self.look, || kept.book.other_way()) {
            tracing::info!(?kind, "The peers of earlier sessions are forgotten: another way to the network");
        }
        kept.book.clone()
    }

    /// The running downloads forget whom they met if the network is reached another way now.
    fn follow(&self, session: &librqbit::Session) -> bool {
        if self.intake.road.lock().is_fixed() {
            return false;
        }
        // While the file is written the next look will do: calls ask by themselves.
        let Some(_written) = self.written.try_lock() else { return false };
        self.intake.follow(&self.look, || session.network_changed())
    }

    /// The torrent is gone from the list for good.
    pub fn forget(&self, hash: &str) {
        if let Ok(hash) = hash.parse() {
            self.air.book.forget(hash);
            self.intake.book.forget(hash);
        }
    }

    /// Writes the file if somebody came or went since it was written, or if this is the `last`
    /// time: then for the days the peers were seen on. Blocks.
    fn save(&self, last: bool) -> anyhow::Result<()> {
        let mut written = self.written.lock();
        let now = (self.air.book.revision(), self.intake.book.revision());
        if now == *written && !last {
            return Ok(());
        }
        let mut file = File {
            air_way: self.air.met_on.lock().clone(),
            intake_way: self.intake.met_on.lock().clone(),
            air: lines(&self.air.book),
            intake: lines(&self.intake.book),
        };
        if self.anonymous.load(Ordering::SeqCst) {
            file.intake.clear();
        }
        if !file.air.is_empty() || !file.intake.is_empty() || self.path.exists() {
            write_atomic(&self.path, &serde_json::to_vec(&file)?)?;
        }
        *written = now;
        Ok(())
    }
}

fn lines(book: &PeerBook) -> Lines {
    let all = book.all().into_iter();
    all.map(|(hash, peers)| (hash.as_string(), peers.iter().filter_map(Line::of).collect()))
        .collect()
}

impl Line {
    fn of(peer: &UsefulPeer) -> Option<Self> {
        let at = if librqbit::i2p::is_i2p_addr(&peer.addr) {
            // The address stands for its name in this run only.
            librqbit::i2p::b32_of(&peer.addr)?
        } else {
            peer.addr.to_string()
        };
        Some(Self { at, seen: peer.seen, seed: peer.seed, from: peer.from })
    }

    fn read(&self, now: u64) -> Option<UsefulPeer> {
        let addr = match self.at.parse::<SocketAddr>() {
            Ok(addr) => addr,
            Err(_) => librqbit::i2p::addr_of_b32(&self.at)?,
        };
        (self.seen.saturating_add(KEPT_FOR_SECS) >= now).then_some(UsefulPeer {
            addr,
            seen: self.seen.min(now),
            seed: self.seed,
            from: self.from,
        })
    }
}

impl Shared {
    /// Downloads bound to no adapter go wherever the system sends them, and a VPN that comes or goes
    /// under them restarts nothing. The peers met until then are not called over the new way.
    /// A session with an adapter of its own starts anew when that changes, and looks then.
    pub(super) fn follow_the_way(&self) {
        let Some(session) = self.session(Kind::Intake) else { return };
        if self.peer_memory.follow(&session) {
            tracing::info!("The downloads reach the network another way: the peers met until now are not called again");
        }
    }

    /// Writes the useful peers of both sessions, those connected now included. Blocks, so never on
    /// the tick.
    pub(super) fn save_peers(&self, last: bool) {
        for kind in [Kind::Air, Kind::Intake] {
            if let Some(session) = self.session(kind) {
                session.note_useful_peers();
            }
        }
        if let Err(e) = self.peer_memory.save(last) {
            tracing::warn!("Could not save {FILE}: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AIR: [u8; 20] = [0xA1; 20];
    const INTAKE: [u8; 20] = [0x11; 20];

    fn store(dir: &Path) -> Store {
        let mut store = Store::load(dir.join("seeds.json")).unwrap();
        for (hash, kind) in [(AIR, Kind::Air), (INTAKE, Kind::Intake)] {
            let info_hash = Id20::new(hash).as_string();
            store.seeds.push(Seed { info_hash, kind, ..Seed::default() });
        }
        store
    }

    fn peer(addr: &str, seen: u64) -> UsefulPeer {
        UsefulPeer { addr: addr.parse().unwrap(), seen, seed: false, from: 1 }
    }

    fn addrs(book: &PeerBook) -> Vec<String> {
        let all = book.all();
        all.iter().flat_map(|(_, peers)| peers.iter().map(|p| p.addr.to_string())).collect()
    }

    /// The network of a test: what the system's own way is now, and an adapter "tun".
    #[derive(Clone, Default)]
    struct Net(Arc<Mutex<Option<Adapter>>>);

    impl Net {
        fn at(name: &str, ip: [u8; 4]) -> Self {
            let net = Self::default();
            net.goes_through(name, ip);
            net
        }

        fn goes_through(&self, name: &str, ip: [u8; 4]) {
            *self.0.lock() = Some((name.to_owned(), ip.into()));
        }

        fn off(&self) {
            *self.0.lock() = None;
        }

        fn load(&self, dir: &Path, store: &Store) -> PeerMemory {
            let net = self.0.clone();
            let look = move |wanted: Option<&str>| match wanted {
                Some(name) => Some((name.to_owned(), [10, 8, 0, 2].into())),
                None => net.lock().clone(),
            };
            let memory = PeerMemory::load_with(dir, store, Arc::new(look));
            for kept in [&memory.air, &memory.intake] {
                // As if a session had started and met nobody yet, on the way there is.
                if !dir.join(FILE).exists() {
                    kept.follow(&memory.look, || ());
                }
            }
            memory
        }
    }

    fn at_home(dir: &Path, store: &Store) -> PeerMemory {
        Net::at("Wi-Fi", [192, 168, 1, 5]).load(dir, store)
    }

    fn unbound() -> Road {
        Road::default()
    }

    fn proxied(url: &str) -> Road {
        Road { proxy: Some(url.to_owned()), ..Road::default() }
    }

    fn bound(name: &str) -> Road {
        Road { adapter: Some(name.to_owned()), ..Road::default() }
    }

    /// Who is still known when a session starts on `road`, after one on `before` that met somebody
    /// and a restart of the program in between.
    fn kept_over_a_restart(before: Road, road: Road, change: fn(&Net)) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let net = Net::at("Wi-Fi", [192, 168, 1, 5]);
        let memory = net.load(dir.path(), &store);
        let book = memory.for_session(Kind::Intake, false, before);
        book.put(Id20::new(INTAKE), [peer("10.0.0.1:1", unix_now())]);
        memory.save(true).unwrap();
        change(&net);
        let again = net.load(dir.path(), &store);
        assert_eq!(again.intake.book.all().len(), 1, "the file has it");
        let over_the_file = !again.for_session(Kind::Intake, false, road.clone()).all().is_empty();
        // The same without a restart.
        let at_once = !memory.for_session(Kind::Intake, false, road).all().is_empty();
        assert_eq!(over_the_file, at_once);
        // What is written from now on is of the new way.
        again.save(true).unwrap();
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(!text.contains("secret") && !text.contains("192.168"), "{text}");
        assert_eq!(text.contains("10.0.0.1:1"), over_the_file);
        at_once
    }

    #[test]
    fn peers_belong_to_the_way_they_were_met_on() {
        let stays: fn(&Net) = |_| ();
        let kept: fn(Road, Road, fn(&Net)) -> bool = kept_over_a_restart;
        assert!(kept(unbound(), unbound(), stays));
        // A VPN came, for downloads that go wherever the system sends them.
        assert!(!kept(unbound(), unbound(), |net| net.goes_through("WireGuard", [10, 2, 0, 2])));
        // The same adapter with another address: maybe another VPN.
        assert!(!kept(unbound(), unbound(), |net| net.goes_through("Wi-Fi", [10, 2, 0, 2])));
        assert!(!kept(unbound(), unbound(), |net| net.goes_through("Other", [192, 168, 1, 5])));
        // Bound to an adapter, freed, bound to another.
        assert!(!kept(unbound(), bound("tun"), stays));
        assert!(!kept(bound("tun"), unbound(), stays));
        assert!(!kept(bound("tun"), bound("tun2"), stays));
        // The VPN of the adapter connected again, and what the rest of the computer does is nothing
        // to it.
        assert!(kept(bound("tun"), bound("tun"), |net| net.goes_through("Other", [10, 0, 0, 9])));
        // A proxy: set, changed, taken away; whatever carries the traffic to it.
        let url = "socks5h://me:secret@203.0.113.5:1080";
        assert!(!kept(unbound(), proxied(url), stays));
        assert!(!kept(proxied(url), unbound(), stays));
        assert!(!kept(proxied(url), proxied("socks5h://me:secret@203.0.113.6:1080"), stays));
        assert!(kept(proxied(url), proxied(url), |net| net.goes_through("Other", [10, 0, 0, 9])));
        // No network at the start: nothing to compare yet, so the list waits (the next test).
        assert!(kept(unbound(), unbound(), Net::off));
    }

    #[test]
    fn a_list_whose_way_nobody_noted_is_not_used() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let line = Line { at: "10.0.0.1:1".into(), seen: unix_now(), seed: false, from: 1 };
        let intake = [(Id20::new(INTAKE).as_string(), vec![line])].into();
        let file = serde_json::to_vec(&File { intake, ..File::default() }).unwrap();
        std::fs::write(dir.path().join(FILE), file).unwrap();
        let memory = at_home(dir.path(), &store);
        assert!(memory.for_session(Kind::Intake, false, unbound()).all().is_empty());
    }

    /// Downloads bound to no adapter, running while the way changes under them, with a real session.
    #[tokio::test]
    async fn a_running_session_forgets_when_the_way_changes() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let net = Net::at("Wi-Fi", [192, 168, 1, 5]);
        let memory = net.load(dir.path(), &store);
        let book = memory.for_session(Kind::Intake, false, unbound());
        let options = librqbit::SessionOptions {
            dht: None,
            disable_trackers: true,
            disable_local_service_discovery: true,
            peer_book: Some(book.clone()),
            ..Default::default()
        };
        let session = librqbit::Session::new_with_opts(dir.path().into(), options).await.unwrap();
        let met = || book.put(Id20::new(INTAKE), [peer("10.0.0.1:1", unix_now())]);
        let same = || book.same_way();
        met();
        assert!(!memory.follow(&session) && same() == Some(true));
        // The network went away for a while and came back as it was.
        net.off();
        assert!(!memory.follow(&session) && same().is_none());
        net.goes_through("Wi-Fi", [192, 168, 1, 5]);
        assert!(!memory.follow(&session) && same() == Some(true));
        assert_eq!(book.all().len(), 1, "a pause of the network forgets nobody");
        // It comes back through a VPN. A call that is due before anybody looked asks first.
        net.off();
        assert!(!memory.follow(&session));
        net.goes_through("WireGuard", [10, 2, 0, 2]);
        assert_eq!(same(), Some(false));
        assert!(memory.follow(&session), "noticed");
        assert!(book.all().is_empty() && same() == Some(true));
        assert!(!memory.follow(&session), "once");
        met();
        memory.save(true).unwrap();
        // Whoever was met through the VPN is called through it only, after a restart too.
        let again = net.load(dir.path(), &store);
        assert_eq!(again.for_session(Kind::Intake, false, unbound()).all().len(), 1);
        net.goes_through("Wi-Fi", [192, 168, 1, 5]);
        assert!(again.for_session(Kind::Intake, false, unbound()).all().is_empty());
        session.stop().await;
    }

    #[test]
    fn this_computers_way_is_always_told_the_same() {
        let look = system();
        let mut roads = vec![unbound(), bound("no such adapter")];
        if let Some((name, _)) = look(None) {
            roads.push(bound(&name));
        }
        for road in roads {
            let way = road.way(&look);
            assert!((0..200).all(|_| road.way(&look) == way), "{road:?}");
        }
        assert_eq!(bound("no such adapter").way(&look), None);
    }

    #[test]
    fn peers_come_back_after_a_restart_each_to_its_network() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let memory = at_home(dir.path(), &store);
        memory.save(true).unwrap();
        assert!(!dir.path().join(FILE).exists(), "nobody to write of");
        let now = unix_now();
        memory.air.book.put(Id20::new(AIR), [peer("10.0.0.1:1", now), peer("[fd00::1]:2", now)]);
        let friend = librqbit::i2p::addr_of_b32(&librqbit_b32([7; 32])).unwrap();
        let seed = UsefulPeer { addr: friend, seen: now, seed: true, from: 16 };
        memory.intake.book.put(Id20::new(INTAKE), [seed]);
        // The torrent it is of has left the list, or is the other network's.
        memory.intake.book.put(Id20::new([9; 20]), [peer("10.0.0.3:1", now)]);
        memory.intake.book.put(Id20::new(AIR), [peer("10.0.0.4:1", now)]);
        memory.save(false).unwrap();
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(text.contains(".b32.i2p") && !text.contains(&friend.to_string()), "{text}");

        let again = at_home(dir.path(), &store);
        assert_eq!(addrs(&again.air.book), ["10.0.0.1:1", "[fd00::1]:2"]);
        assert_eq!(again.intake.book.all(), [(Id20::new(INTAKE), vec![seed])]);

        again.forget(&Id20::new(AIR).as_string());
        again.save(false).unwrap();
        let third = at_home(dir.path(), &store);
        assert!(third.air.book.all().is_empty() && !third.intake.book.all().is_empty());
    }

    fn librqbit_b32(hash: [u8; 32]) -> String {
        i2p_sam::b32_name(&hash)
    }

    #[test]
    fn a_damaged_file_and_old_peers_count_for_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let path = dir.path().join(FILE);
        let hash = Id20::new(AIR).as_string();
        for damaged in [
            &b"\0\0\0\0"[..],
            b"",
            b"{\"air\":[1,2]}",
            format!("{{\"air\":{{\"{hash}\":[{{\"at\":5}}]}}}}").as_bytes(),
        ] {
            std::fs::write(&path, damaged).unwrap();
            assert!(at_home(dir.path(), &store).air.book.all().is_empty());
        }
        let now = unix_now();
        let line = |at: &str, seen| Line { at: at.into(), seen, seed: false, from: 1 };
        let peers = vec![
            line("10.0.0.1:1", now - KEPT_FOR_SECS - 60),
            line("no address", now),
            line("10.0.0.2:1", now - KEPT_FOR_SECS + 60),
            line("10.0.0.3:1", u64::MAX),
        ];
        let file = File { air: [(hash, peers)].into(), ..File::default() };
        std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();
        let memory = at_home(dir.path(), &store);
        assert_eq!(addrs(&memory.air.book), ["10.0.0.2:1", "10.0.0.3:1"]);
        let seen: Vec<u64> = memory.air.book.all()[0].1.iter().map(|p| p.seen).collect();
        assert!(seen.iter().all(|s| *s <= unix_now()), "the clock was ahead then: {seen:?}");
    }

    #[test]
    fn the_file_is_written_only_when_somebody_came_or_went() {
        let dir = tempfile::tempdir().unwrap();
        let memory = at_home(dir.path(), &store(dir.path()));
        let path = dir.path().join(FILE);
        let put = |addr, seen| memory.air.book.put(Id20::new(AIR), [peer(addr, seen)]);
        put("10.0.0.1:1", 1);
        memory.save(false).unwrap();
        std::fs::remove_file(&path).unwrap();
        put("10.0.0.1:1", 2);
        memory.save(false).unwrap();
        assert!(!path.exists(), "written because it was seen again");
        memory.save(true).unwrap();
        assert!(path.exists());
        std::fs::remove_file(&path).unwrap();
        put("10.0.0.2:1", 2);
        memory.save(false).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn anonymous_sessions_begin_knowing_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = store(dir.path());
        let memory = at_home(dir.path(), &store);
        let now = unix_now();
        let fill = |memory: &PeerMemory| {
            memory.intake.book.put(Id20::new(INTAKE), [peer("10.0.0.1:1", now)]);
            memory.air.book.put(Id20::new(AIR), [peer("10.0.0.2:1", now)]);
        };
        let known = |memory: &PeerMemory, anonymous| {
            addrs(&memory.for_session(Kind::Intake, anonymous, Road::default())).len()
        };
        fill(&memory);
        assert_eq!((known(&memory, false), known(&memory, true)), (1, 0), "turned on");
        fill(&memory);
        memory.save(true).unwrap();
        assert_eq!(addrs(&memory.intake.book).len(), 1, "within the session they are called back");
        let saved = at_home(dir.path(), &store);
        assert!(saved.intake.book.all().is_empty(), "nothing of it is on the disk");
        assert_eq!(addrs(&saved.for_session(Kind::Air, true, Road::default())), ["10.0.0.2:1"], "Intake's only");
        assert_eq!(known(&memory, false), 0, "turned off");
        fill(&memory);
        assert_eq!(known(&memory, false), 1);
        // What was written before it was turned on.
        memory.save(true).unwrap();
        store.settings.net.anonymous = true;
        assert!(at_home(dir.path(), &store).intake.book.all().is_empty());
    }
}
