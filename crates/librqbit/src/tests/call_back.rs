//! BoltTorrent (issue #51): a torrent calls back the peers that were useful to it, by itself. No
//! test here has a tracker that names anybody, DHT or local discovery. The pauses are fifty times
//! shorter than the program's: the first call comes after 0.2 s, the second after 1.2 s.
#![allow(clippy::cast_possible_truncation)]

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::Path,
    sync::Arc,
    time::Duration,
};

use peer_binary_protocol::{
    Message, Request,
    extended::{ExtendedMessage, handshake::ExtendedHandshake},
};
use tokio::net::TcpListener;

use super::{
    robust::{FakePeer, PIECE, add_peer, leech, seeder, session_with, wait_for},
    test_util::create_new_file_with_random_content,
};
use crate::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, PeerBook, PeerRulesConfig, PeerStatsFilter,
    PeerStatsFilterState, Session, SessionOptions, UsefulPeer,
    torrent_state::{
        ManagedTorrentHandle,
        live::peer::{PEER_SOURCE_INCOMING, PEER_SOURCE_PEX, PEER_SOURCE_TRACKER},
    },
};

const WITHIN: Duration = Duration::from_secs(5);
/// Longer than the pause before the first call.
const A_WHILE: Duration = Duration::from_millis(600);

async fn listener() -> (TcpListener, SocketAddr) {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = l.local_addr().unwrap();
    (l, addr)
}

impl FakePeer {
    /// Takes one piece from a seed.
    async fn take_a_piece(&mut self) {
        self.send(Message::Interested).await;
        let block = Request { index: 0, begin: 0, length: PIECE as u32 };
        self.send(Message::Request(block)).await;
        while !matches!(self.next(WITHIN).await.unwrap(), Message::Piece(_)) {}
    }

    /// Says on which port it takes connections.
    async fn listens_at(&mut self, addr: SocketAddr) {
        let mut hs = ExtendedHandshake::new();
        hs.p = Some(addr.port().into());
        self.send(Message::Extended(ExtendedMessage::Handshake(hs))).await;
    }
}

/// The next connection of the session, if it makes one soon.
async fn called(l: &TcpListener, t: &ManagedTorrentHandle, within: Duration) -> Option<FakePeer> {
    tokio::time::timeout(within, FakePeer::accept(l, t.info_hash())).await.ok()
}

/// In how many seconds each peer the torrent waits for will be called.
fn waiting(t: &ManagedTorrentHandle) -> Vec<(String, u32)> {
    let all = PeerStatsFilter { state: PeerStatsFilterState::All };
    let peers = t.live().unwrap().per_peer_stats_snapshot(all).peers;
    peers.into_iter().filter_map(|(a, p)| Some((a, p.reconnect_in?))).collect()
}

async fn waits_for(t: &ManagedTorrentHandle, addr: SocketAddr) {
    wait_for("the plan to call it back", WITHIN, || {
        waiting(t).iter().any(|(a, _)| *a == addr.to_string())
    })
    .await;
}

fn live(t: &ManagedTorrentHandle) -> u32 {
    t.live().unwrap().stats_snapshot().peer_stats.live
}

/// A seed's connection breaks, once and again. It calls sooner at first, and tells when.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_seed_calls_back_a_peer_that_took_something() {
    let dir = tempfile::tempdir().unwrap();
    let (seed, t, _) = seeder(dir.path(), 4).await;
    let (l, addr) = listener().await;
    // One that took nothing is let go, as before.
    let (idler, idler_addr) = listener().await;
    add_peer(&t, idler_addr);
    drop(called(&idler, &t, WITHIN).await.unwrap());

    add_peer(&t, addr);
    let mut p = called(&l, &t, WITHIN).await.unwrap();
    p.take_a_piece().await;
    drop(p);
    waits_for(&t, addr).await;
    assert_eq!(waiting(&t).len(), 1);
    // It drops off at once: the next call comes after a longer pause.
    drop(called(&l, &t, WITHIN).await.expect("not called back"));
    waits_for(&t, addr).await;
    assert!(called(&l, &t, A_WHILE).await.is_none(), "called again too soon");
    let _p = called(&l, &t, WITHIN).await.expect("not called the second time");
    wait_for("the peer", WITHIN, || live(&t) == 1).await;
    assert!(waiting(&t).is_empty(), "it is here");
    assert!(called(&idler, &t, Duration::from_millis(1)).await.is_none());
    seed.stop().await;
}

/// A peer that had connected to us is called on the port it listens on, which is also how the
/// peer list names it then. If it comes by itself first, it is not called as well.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_peer_that_came_by_itself_is_called_where_it_listens() {
    let dir = tempfile::tempdir().unwrap();
    let (seed, t, _) = seeder(dir.path(), 4).await;
    let to = seed.listen_addr().unwrap();
    let (l, addr) = listener().await;
    for by_itself in [true, false] {
        let mut p = FakePeer::connect(to, t.info_hash()).await;
        p.listens_at(addr).await;
        p.take_a_piece().await;
        drop(p);
        waits_for(&t, addr).await;
        if by_itself {
            let mut p = FakePeer::connect(to, t.info_hash()).await;
            p.listens_at(addr).await;
            assert!(called(&l, &t, A_WHILE).await.is_none(), "called while it is here");
            assert!(waiting(&t).is_empty());
            p.take_a_piece().await;
        }
    }
    let all = PeerStatsFilter { state: PeerStatsFilterState::All };
    let known = t.live().unwrap().per_peer_stats_snapshot(all).peers;
    assert_eq!(known.len(), 1, "one peer, whatever ports it came from: {:?}", known.keys());
    assert!(known[&addr.to_string()].counters.uploaded_bytes > 0);
    assert!(called(&l, &t, WITHIN).await.is_some(), "not called back");
    // Without a port nobody knows where to call.
    let mut p = FakePeer::connect_as(9, to, t.info_hash()).await;
    p.take_a_piece().await;
    drop(p);
    wait_for("it to leave", WITHIN, || live(&t) == 0).await;
    assert!(waiting(&t).iter().all(|(a, _)| *a == addr.to_string()), "{:?}", waiting(&t));
    seed.stop().await;
}

/// The same while downloading. Also a peer whose port we do not hear, when it is one we had
/// connected to before: it is told by its peer ID.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_download_calls_back_who_gave_something() {
    const PIECES: usize = 20;
    let dir = tempfile::tempdir().unwrap();
    let (seed, _, torrent) = seeder(&dir.path().join("s"), PIECES).await;
    let data = std::fs::read(dir.path().join("s").join("data.bin")).unwrap();
    let s = session_with(&dir.path().join("l"), |_| {}).await;
    let t = leech(&s, &torrent, &dir.path().join("l"), None).await;
    let to = s.listen_addr().unwrap();
    let (l, addr) = listener().await;

    let mut p = FakePeer::connect(to, t.info_hash()).await;
    p.listens_at(addr).await;
    p.offer_all(PIECES).await;
    let r = p.next_request(WITHIN).await;
    p.answer(&r, &data).await;
    wait_for("the piece", WITHIN, || t.stats().progress_bytes >= PIECE as u64).await;
    drop(p);
    drop(called(&l, &t, WITHIN).await.expect("not called back"));

    // It comes by itself before the second call.
    waits_for(&t, addr).await;
    let p = FakePeer::connect(to, t.info_hash()).await;
    wait_for("the end of the wait", WITHIN, || waiting(&t).is_empty()).await;
    assert!(called(&l, &t, A_WHILE).await.is_none(), "called while it is here");
    drop(p);
    assert!(called(&l, &t, WITHIN).await.is_some(), "not called back the next time");
    s.stop().await;
    seed.stop().await;
}

/// After a pause, and in another session (a restart of the program), the peers are called before
/// the tracker has said anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_start_calls_them_before_the_tracker_answers() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data.bin");
    create_new_file_with_random_content(&file, 4 * PIECE);
    // It takes the connection and stays silent.
    let (tracker, tracker_addr) = listener().await;
    let book = Arc::new(PeerBook::default());
    let trackers = |o: &mut SessionOptions, book: &Arc<PeerBook>| {
        o.disable_trackers = false;
        o.peer_book = Some(book.clone());
    };
    let s = session_with(dir.path(), |o| trackers(o, &book)).await;
    let (torrent, t) = s
        .create_and_serve_torrent(
            &file,
            CreateTorrentOptions {
                piece_length: Some(PIECE as u32),
                trackers: vec![format!("http://{tracker_addr}/announce")],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    t.wait_until_initialized().await.unwrap();
    let (l, addr) = listener().await;
    add_peer(&t, addr);
    let mut p = called(&l, &t, WITHIN).await.unwrap();
    p.take_a_piece().await;

    s.pause(&t).await.unwrap();
    assert_eq!(book.all()[0].1[0].addr, addr, "noted as it stops");
    drop(p);
    s.unpause(&t).await.unwrap();
    let p = called(&l, &t, Duration::from_secs(1)).await.expect("not called after a pause");
    s.stop().await;
    drop((p, s));

    // What a program keeps on its disk.
    let kept = Arc::new(PeerBook::default());
    for (hash, peers) in book.all() {
        kept.put(hash, peers);
    }
    let s = session_with(dir.path(), |o| trackers(o, &kept)).await;
    let t = leech(&s, &torrent.as_bytes().unwrap(), dir.path(), None).await;
    let _p = called(&l, &t, Duration::from_secs(1)).await.expect("not called after a restart");
    assert!(t.tracker_statuses().iter().all(|x| x.last_ok.is_none() && x.error.is_none()));
    drop(tracker);
    s.stop().await;
}

/// No more peers than allowed, and the one called back goes before an address nobody tried yet.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_waits_for_a_place_and_goes_first() {
    let dir = tempfile::tempdir().unwrap();
    let (seed, t, _) = seeder(dir.path(), 4).await;
    let (l, addr) = listener().await;
    add_peer(&t, addr);
    let mut p = called(&l, &t, WITHIN).await.unwrap();
    p.take_a_piece().await;
    let other = FakePeer::connect_as(9, seed.listen_addr().unwrap(), t.info_hash()).await;
    wait_for("both", WITHIN, || live(&t) == 2).await;
    // One place, and the other peer has it when this one is gone.
    t.set_peer_limit(Some(1));
    drop(p);
    waits_for(&t, addr).await;
    let (never_tried, never_tried_addr) = listener().await;
    add_peer(&t, never_tried_addr);
    assert!(called(&l, &t, A_WHILE).await.is_none(), "one more than allowed");
    drop(other);
    let _p = called(&l, &t, WITHIN).await.expect("not called when a place was free");
    wait_for("the peer", WITHIN, || live(&t) == 1).await;
    assert!(called(&never_tried, &t, A_WHILE).await.is_none(), "one more than allowed");
    seed.stop().await;
}

/// A seed does not call a seed, and nobody calls a peer that is banned.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn seeds_and_banned_peers_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (seed, t, _) = seeder(dir.path(), 4).await;
    let (l, addr) = listener().await;
    add_peer(&t, addr);
    let mut p = called(&l, &t, WITHIN).await.unwrap();
    p.take_a_piece().await;
    p.offer_all(4).await;
    wait_for("it to have everything", WITHIN, || {
        t.live().unwrap().stats_snapshot().peer_stats.live_seeders == 1
    })
    .await;
    drop(p);
    wait_for("it to leave", WITHIN, || live(&t) == 0).await;
    assert!(waiting(&t).is_empty());
    seed.note_useful_peers();
    assert!(seed.peer_book.all().is_empty());
    assert!(called(&l, &t, A_WHILE).await.is_none(), "a seed was called by a seed");

    let (l, addr) = listener().await;
    add_peer(&t, addr);
    let mut p = called(&l, &t, WITHIN).await.unwrap();
    p.take_a_piece().await;
    drop(p);
    waits_for(&t, addr).await;
    seed.set_banned([addr.ip()]);
    assert!(called(&l, &t, A_WHILE).await.is_none(), "a banned peer was called");
    seed.pause(&t).await.unwrap();
    seed.unpause(&t).await.unwrap();
    assert!(called(&l, &t, A_WHILE).await.is_none(), "a banned peer was called at the start");
    seed.stop().await;
}

/// A peer whose data was wrong is not called back, whatever it gave before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_sent_bad_data_is_not_called_back() {
    const PIECES: usize = 20;
    let dir = tempfile::tempdir().unwrap();
    let (seed, _, torrent) = seeder(&dir.path().join("s"), PIECES).await;
    let data = std::fs::read(dir.path().join("s").join("data.bin")).unwrap();
    let s = session_with(&dir.path().join("l"), |_| {}).await;
    let t = leech(&s, &torrent, &dir.path().join("l"), None).await;
    let (l, addr) = listener().await;
    let mut p = FakePeer::connect(s.listen_addr().unwrap(), t.info_hash()).await;
    p.listens_at(addr).await;
    p.offer_all(PIECES).await;
    let r = p.next_request(WITHIN).await;
    p.answer(&r, &data).await;
    wait_for("the piece", WITHIN, || t.stats().progress_bytes >= PIECE as u64).await;
    s.note_useful_peers();
    assert_eq!(s.peer_book.all().len(), 1);
    let r = p.next_request(WITHIN).await;
    p.answer(&r, &vec![0u8; data.len()]).await;
    while p.next(WITHIN).await.is_ok() {}
    wait_for("it to leave", WITHIN, || live(&t) == 0).await;
    assert!(s.peer_book.all().is_empty());
    assert!(called(&l, &t, A_WHILE).await.is_none(), "called back with bad data");
    s.stop().await;
    seed.stop().await;
}

/// A private torrent keeps whom its own trackers named and who came by themselves.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_private_torrent_keeps_only_whom_it_may() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data.bin");
    create_new_file_with_random_content(&file, 4 * PIECE);
    let s = session_with(dir.path(), |_| {}).await;
    let options = CreateTorrentOptions {
        piece_length: Some(PIECE as u32),
        private: true,
        ..Default::default()
    };
    let (_, t) = s.create_and_serve_torrent(&file, options).await.unwrap();
    t.wait_until_initialized().await.unwrap();
    let kept = || -> Vec<(SocketAddr, u8)> {
        s.note_useful_peers();
        let all = s.peer_book.all();
        all.iter().flat_map(|(_, peers)| peers.iter().map(|p| (p.addr, p.from))).collect()
    };

    // Nobody knows where from: typed in by hand.
    let (l, addr) = listener().await;
    add_peer(&t, addr);
    let mut p = called(&l, &t, WITHIN).await.unwrap();
    p.take_a_piece().await;
    assert_eq!(kept(), []);
    drop(p);
    assert!(called(&l, &t, A_WHILE).await.is_none(), "called back a peer of unknown origin");

    let (named, named_addr) = listener().await;
    s.note_peer_source(t.info_hash(), named_addr, PEER_SOURCE_TRACKER);
    add_peer(&t, named_addr);
    let mut p = called(&named, &t, WITHIN).await.unwrap();
    p.take_a_piece().await;
    assert_eq!(kept(), [(named_addr, PEER_SOURCE_TRACKER)]);

    let (own, own_addr) = listener().await;
    let mut q = FakePeer::connect_as(9, s.listen_addr().unwrap(), t.info_hash()).await;
    q.listens_at(own_addr).await;
    q.take_a_piece().await;
    assert!(kept().contains(&(own_addr, PEER_SOURCE_INCOMING)), "{:?}", kept());
    drop((p, q));
    assert!(called(&named, &t, WITHIN).await.is_some());
    assert!(called(&own, &t, WITHIN).await.is_some());

    // A list from elsewhere is held to the same.
    let (l, addr) = listener().await;
    s.pause(&t).await.unwrap();
    let stranger = UsefulPeer { addr, seen: u64::MAX, seed: false, from: PEER_SOURCE_PEX };
    s.peer_book.put(t.info_hash(), [stranger]);
    s.unpause(&t).await.unwrap();
    assert!(called(&own, &t, WITHIN).await.is_some());
    assert!(called(&l, &t, A_WHILE).await.is_none(), "called a peer another peer had named");
    s.stop().await;
}

/// Issue #53: a download that wants more peers tries those it knows now, whenever they were due,
/// and the useful one first. One that has just been tried is left alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wanting_more_peers_tries_those_it_knows() {
    const PIECES: usize = 20;
    let dir = tempfile::tempdir().unwrap();
    let (seed, _, torrent) = seeder(&dir.path().join("s"), PIECES).await;
    let data = std::fs::read(dir.path().join("s").join("data.bin")).unwrap();
    let s = session_with(&dir.path().join("l"), |_| {}).await;
    let t = leech(&s, &torrent, &dir.path().join("l"), None).await;
    let ((useful, useful_addr), (other, other_addr)) = (listener().await, listener().await);
    add_peer(&t, useful_addr);
    let mut p = called(&useful, &t, WITHIN).await.unwrap();
    p.offer_all(PIECES).await;
    let r = p.next_request(WITHIN).await;
    p.answer(&r, &data).await;
    wait_for("the piece", WITHIN, || t.stats().progress_bytes >= PIECE as u64).await;
    drop(p);
    // Two calls that came to nothing: the third would be six seconds away.
    for _ in 0..2 {
        drop(called(&useful, &t, WITHIN).await.expect("not called back"));
    }
    waits_for(&t, useful_addr).await;
    let turn = || waiting(&t).iter().find(|(a, _)| *a == useful_addr.to_string()).map(|w| w.1);
    assert!(turn() > Some(3), "{:?}", turn());
    // Never useful, and lost: tried again after ten seconds or more.
    add_peer(&t, other_addr);
    drop(called(&other, &t, WITHIN).await.unwrap());
    wait_for("both to be gone", WITHIN, || live(&t) == 0).await;
    let now = Duration::from_millis(500);
    s.look_for_more_peers(&t);
    assert!(called(&useful, &t, now).await.is_none(), "again at once");
    assert!(called(&other, &t, now).await.is_none(), "again at once");
    // A test waits 1 s and 2.4 s where the program waits two minutes.
    tokio::time::sleep(Duration::from_millis(1600)).await;
    s.look_for_more_peers(&t);
    drop(called(&useful, &t, now).await.expect("the useful one waits on"));
    waits_for(&t, useful_addr).await;
    assert!(turn() > Some(0), "its own turn is still to come");
    let _here = called(&other, &t, now).await.expect("a known address is not tried");
    assert_eq!(t.peers_heard_of(), Some(2));
    // It has the only place there is: no use for anybody else.
    t.set_peer_limit(Some(1));
    wait_for("no room for more", WITHIN, || t.peers_heard_of().is_none()).await;
    s.stop().await;
    seed.stop().await;
}

/// The network is reached another way: nobody met before is called over it, neither those who wait
/// nor those whose connection ends only later, whatever makes the calls. One that is named again
/// is a new peer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_was_met_another_way_is_not_called() {
    use std::sync::atomic::{AtomicBool, Ordering};
    // More than all of them ask for at once, so each is asked for something.
    const PIECES: usize = 600;
    let dir = tempfile::tempdir().unwrap();
    let (seed, _, torrent) = seeder(&dir.path().join("s"), PIECES).await;
    let data = std::fs::read(dir.path().join("s").join("data.bin")).unwrap();
    let book = Arc::new(PeerBook::default());
    let same = Arc::new(AtomicBool::new(true));
    let way = same.clone();
    book.ask_before_calls(Arc::new(move || Some(way.load(Ordering::SeqCst))));
    let s = session_with(&dir.path().join("l"), |o| o.peer_book = Some(book.clone())).await;
    let t = leech(&s, &torrent, &dir.path().join("l"), None).await;
    let known = |addr: SocketAddr| {
        let all = PeerStatsFilter { state: PeerStatsFilterState::All };
        let peers = t.live().unwrap().per_peer_stats_snapshot(all).peers;
        peers.contains_key(&addr.to_string())
    };
    // Each gives a piece.
    let mut useful = Vec::new();
    for n in 1..=3u64 {
        let (l, addr) = listener().await;
        add_peer(&t, addr);
        let mut p = FakePeer::accept_as(10 + n as u8, &l, t.info_hash()).await;
        p.offer_all(PIECES).await;
        let r = p.next_request(WITHIN).await;
        p.answer(&r, &data).await;
        wait_for("the piece", WITHIN, || t.stats().progress_bytes >= n * PIECE as u64).await;
        useful.push((l, addr, Some(p)));
    }
    // One that gave nothing: rqbit's own pause after the error brings it back.
    let (idler, idler_addr) = listener().await;
    add_peer(&t, idler_addr);
    drop(called(&idler, &t, WITHIN).await.unwrap());

    // The first is lost just as the way changes, and nobody has noticed that yet.
    same.store(false, Ordering::SeqCst);
    let (l, addr, p) = &mut useful[0];
    *p = None;
    waits_for(&t, *addr).await;
    assert!(called(l, &t, A_WHILE).await.is_none(), "called over the new way");
    wait_for("it to be forgotten", WITHIN, || !known(*addr)).await;
    // The second waits when it is noticed.
    let (l, addr, p) = &mut useful[1];
    *p = None;
    waits_for(&t, *addr).await;
    s.network_changed();
    same.store(true, Ordering::SeqCst);
    assert!(!known(*addr) && !known(idler_addr));
    assert!(called(l, &t, A_WHILE).await.is_none(), "called over the new way");
    // The third is still connected from before: neither kept nor called.
    s.note_useful_peers();
    assert!(book.all().is_empty());
    let (_, addr, p) = &mut useful[2];
    assert!(known(*addr));
    *p = None;
    wait_for("it to be forgotten", WITHIN, || !known(*addr)).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    s.look_for_more_peers(&t);
    s.pause(&t).await.unwrap();
    s.unpause(&t).await.unwrap();
    for l in [&useful[0].0, &useful[1].0, &useful[2].0, &idler] {
        assert!(called(l, &t, Duration::from_millis(200)).await.is_none(), "called over the new way");
    }
    // Named over the new way, useful, lost: called back as ever.
    let (l, addr, _) = &useful[0];
    add_peer(&t, *addr);
    let mut p = called(l, &t, WITHIN).await.unwrap();
    p.offer_all(PIECES).await;
    let r = p.next_request(WITHIN).await;
    p.answer(&r, &data).await;
    wait_for("the piece", WITHIN, || t.stats().progress_bytes >= 4 * PIECE as u64).await;
    drop(p);
    assert!(called(l, &t, WITHIN).await.is_some(), "not called back");
    s.stop().await;
    seed.stop().await;
}

async fn with_rules(dir: &Path, rules: PeerRulesConfig) -> (Arc<Session>, ManagedTorrentHandle) {
    let file = dir.join("data.bin");
    create_new_file_with_random_content(&file, 4 * PIECE);
    let s = session_with(dir, |o| o.peer_rules = rules).await;
    let options = CreateTorrentOptions { piece_length: Some(PIECE as u32), ..Default::default() };
    let spawner = crate::spawn_utils::BlockingSpawner::new(1);
    let torrent = crate::create_torrent(&file, options, &spawner).await.unwrap();
    let torrent = torrent.as_bytes().unwrap();
    let options = AddTorrentOptions { overwrite: true, ..Default::default() };
    let t = s.add_torrent(AddTorrent::from_bytes(torrent), Some(options)).await.unwrap();
    let t = t.into_handle().unwrap();
    t.wait_until_initialized().await.unwrap();
    (s, t)
}

/// 0 turns it off, also while peers wait for their call.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_limit_of_zero_turns_it_off() {
    let dir = tempfile::tempdir().unwrap();
    let on = PeerRulesConfig::default();
    let off = PeerRulesConfig { remembered_peers: 0, ..on };
    let (s, t) = with_rules(dir.path(), off).await;
    for rules in [off, on] {
        s.set_peer_rules(rules);
        let (l, addr) = listener().await;
        add_peer(&t, addr);
        let mut p = called(&l, &t, WITHIN).await.unwrap();
        p.take_a_piece().await;
        s.note_useful_peers();
        assert_eq!(s.peer_book.all().len(), rules.remembered_peers.min(1));
        drop(p);
        if rules == on {
            waits_for(&t, addr).await;
            s.set_peer_rules(off);
        }
        wait_for("it to leave", WITHIN, || live(&t) == 0).await;
        assert!(called(&l, &t, A_WHILE).await.is_none(), "called with {rules:?}");
        assert!(waiting(&t).is_empty() && s.peer_book.all().is_empty());
    }
    s.stop().await;
}

/// "Finished downloads connect to peers" is off: nobody is called, and those that wait are called
/// when it is turned on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_finished_torrent_that_may_not_connect_calls_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let on = PeerRulesConfig::default();
    let (s, t) = with_rules(dir.path(), PeerRulesConfig { seeding_outgoing: false, ..on }).await;
    let (l, addr) = listener().await;
    let mut p = FakePeer::connect(s.listen_addr().unwrap(), t.info_hash()).await;
    p.listens_at(addr).await;
    p.take_a_piece().await;
    drop(p);
    wait_for("it to leave", WITHIN, || live(&t) == 0).await;
    assert!(called(&l, &t, A_WHILE).await.is_none(), "it may not connect");
    assert!(waiting(&t).is_empty(), "nor say that it will");
    s.set_peer_rules(on);
    assert!(called(&l, &t, WITHIN).await.is_some(), "not called when it may");
    s.stop().await;
}
