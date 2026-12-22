//! BoltTorrent (issue #37): the journal of torrents and their peers.
//!
//! An entry is a typed event (`JournalEvent`) with the time, the torrent and the peer it is
//! about; a view of one torrent or one peer looks at those, never at words. What came from
//! outside (a tracker's message, a client's name) is cleaned before it is kept: links lose their
//! keys and sign-ins (`Journal::with_sanitizer`), only the first line stays, and not much of it.
//!
//! Every torrent has a journal of its own, in three lanes, so the chatter of its peers never
//! pushes out what its trackers said, and no torrent pushes out another's lines. All of them
//! together are bounded too (`Bounds`): over that, the longest journals give up their oldest
//! lines and the quiet torrents keep theirs. Ids grow by one with every entry, over all torrents
//! and every session the journal is given to, and are never used again.

use std::{
    collections::{HashMap, VecDeque},
    net::SocketAddr,
    time::{SystemTime, UNIX_EPOCH},
};

use librqbit_core::hash_id::Id20;
use parking_lot::Mutex;

mod event;
pub use event::{JournalEvent, JournalLevel, JournalTopic, JournalWire, PeerEnd, bytes};

/// Whose journal an entry is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JournalScope {
    Torrent(Id20),
    /// What concerns all the torrents of a group: the program numbers its groups.
    Group(u8),
    /// It happened before a torrent was known: a banned address that tried to connect.
    Nobody,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    pub id: u64,
    pub at_ms: u64,
    pub scope: JournalScope,
    /// The peer it is about. Port 0: the address alone (a ban is by address).
    pub peer: Option<SocketAddr>,
    pub event: JournalEvent,
}

/// Which entries to give (`Journal::query`).
#[derive(Debug, Clone)]
pub struct JournalQuery {
    /// Only entries newer than this id.
    pub after: Option<u64>,
    /// None: every torrent's, and those of no torrent.
    pub torrent: Option<Id20>,
    /// With `torrent`: the entries of its group as well.
    pub group: Option<u8>,
    /// Entries of this connection; an entry of the address alone (port 0) counts too, and port 0
    /// here asks for every port of the address.
    pub peer: Option<SocketAddr>,
    /// The levels to give.
    pub levels: [bool; 4],
    /// The newest this many, at most.
    pub limit: usize,
}

impl Default for JournalQuery {
    fn default() -> Self {
        Self {
            after: None,
            torrent: None,
            group: None,
            peer: None,
            levels: [true; 4],
            limit: usize::MAX,
        }
    }
}

fn same_peer(entry: SocketAddr, want: SocketAddr) -> bool {
    entry.ip().to_canonical() == want.ip().to_canonical()
        && (entry.port() == 0 || want.port() == 0 || entry.port() == want.port())
}

/// How many entries are kept.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    /// Of one torrent: what its trackers, the DHT and the torrent itself did.
    pub main: usize,
    /// Of one torrent: peers that came and went.
    pub peers: usize,
    /// Of one torrent: `JournalLevel::Debug`.
    pub detail: usize,
    /// Of all torrents together. An entry takes about 130 bytes with its words.
    pub all: usize,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            main: 300,
            peers: 400,
            detail: 200,
            all: 50_000,
        }
    }
}

/// The longest text from outside an entry keeps, in characters.
const LONGEST_TEXT: usize = 300;

struct Kept {
    id: u64,
    at_ms: u64,
    peer: Option<SocketAddr>,
    event: JournalEvent,
}

/// One torrent's entries, each lane in the order of the ids.
#[derive(Default)]
struct Lanes {
    detail: VecDeque<Kept>,
    peers: VecDeque<Kept>,
    main: VecDeque<Kept>,
}

impl Lanes {
    fn len(&self) -> usize {
        self.detail.len() + self.peers.len() + self.main.len()
    }

    /// Leaves `keep` entries: detail goes first, then peers, each from its oldest.
    fn shorten(&mut self, keep: usize) -> usize {
        let mut over = self.len().saturating_sub(keep);
        let dropped = over;
        for lane in [&mut self.detail, &mut self.peers, &mut self.main] {
            let n = over.min(lane.len());
            lane.drain(..n);
            // A lane that was long once does not keep its room for ever.
            lane.shrink_to(lane.len() * 2);
            over -= n;
        }
        dropped
    }
}

#[derive(Default)]
struct Books {
    next_id: u64,
    of: HashMap<JournalScope, Lanes>,
    /// Entries in all of `of`.
    len: usize,
}

pub struct Journal {
    books: Mutex<Books>,
    bounds: Bounds,
    sanitize: fn(&str) -> String,
}

impl Default for Journal {
    fn default() -> Self {
        Self::new(Bounds::default())
    }
}

impl Journal {
    pub fn new(bounds: Bounds) -> Self {
        Self {
            books: Mutex::default(),
            bounds: Bounds {
                main: bounds.main.max(1),
                peers: bounds.peers.max(1),
                detail: bounds.detail.max(1),
                all: bounds.all.max(1),
            },
            sanitize: plain_text,
        }
    }

    /// Cleans every text from outside with `f` before it is kept (the engine's own masking of
    /// keys), and then with `plain_text`.
    pub fn with_sanitizer(mut self, f: fn(&str) -> String) -> Self {
        self.sanitize = f;
        self
    }

    pub fn push(&self, scope: JournalScope, peer: Option<SocketAddr>, event: JournalEvent) -> u64 {
        let at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        self.push_at(at_ms, scope, peer, event)
    }

    /// Writes an event of the past: what the program kept from its last run.
    pub fn push_at(
        &self,
        at_ms: u64,
        scope: JournalScope,
        peer: Option<SocketAddr>,
        mut event: JournalEvent,
    ) -> u64 {
        if let Some(text) = event.free_texts() {
            let clean = plain_text(&(self.sanitize)(text));
            *text = clean.into();
        }
        let level = event.level();
        let topic = event.topic();
        let mut books = self.books.lock();
        // Taken under the lock: the lanes stay in the order of their ids.
        let id = books.next_id;
        books.next_id += 1;
        let lanes = books.of.entry(scope).or_default();
        let (lane, keep) = match (level, topic) {
            (JournalLevel::Debug, _) => (&mut lanes.detail, self.bounds.detail),
            (_, JournalTopic::Peer) => (&mut lanes.peers, self.bounds.peers),
            _ => (&mut lanes.main, self.bounds.main),
        };
        let full = lane.len() >= keep;
        if full {
            lane.pop_front();
        }
        lane.push_back(Kept {
            id,
            at_ms,
            peer,
            event,
        });
        if !full {
            books.len += 1;
            if books.len > self.bounds.all {
                books.make_room(self.bounds.all);
            }
        }
        id
    }

    /// The entries `q` takes, oldest first.
    pub fn query(&self, q: &JournalQuery) -> Vec<JournalEntry> {
        let books = self.books.lock();
        let mut found: Vec<(&JournalScope, &Kept)> = Vec::new();
        let mut look = |scope, lanes| look_through(q, scope, lanes, &mut found);
        match q.torrent {
            Some(hash) => {
                let scopes = [
                    Some(JournalScope::Torrent(hash)),
                    q.group.map(JournalScope::Group),
                    // A banned address is refused before it says which torrent it wants.
                    q.peer.map(|_| JournalScope::Nobody),
                ];
                for (scope, lanes) in scopes
                    .iter()
                    .flatten()
                    .filter_map(|s| books.of.get_key_value(s))
                {
                    look(scope, lanes);
                }
            }
            None => books.of.iter().for_each(|(scope, lanes)| look(scope, lanes)),
        }
        found.sort_unstable_by_key(|(_, e)| e.id);
        let skip = found.len().saturating_sub(q.limit);
        found[skip..]
            .iter()
            .map(|(scope, e)| JournalEntry {
                id: e.id,
                at_ms: e.at_ms,
                scope: **scope,
                peer: e.peer,
                event: e.event.clone(),
            })
            .collect()
    }

    /// Drops what the journal keeps about a torrent: it was removed, and the same hash added
    /// again starts a journal of its own.
    pub fn forget(&self, info_hash: Id20) {
        let mut books = self.books.lock();
        if let Some(lanes) = books.of.remove(&JournalScope::Torrent(info_hash)) {
            books.len -= lanes.len();
        }
    }

    /// The entries kept now, of all torrents.
    pub fn len(&self) -> usize {
        self.books.lock().len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn look_through<'a>(
    q: &JournalQuery,
    scope: &'a JournalScope,
    lanes: &'a Lanes,
    found: &mut Vec<(&'a JournalScope, &'a Kept)>,
) {
    for lane in [&lanes.detail, &lanes.peers, &lanes.main] {
        let from = q.after.map_or(0, |after| lane.partition_point(|e| e.id <= after));
        found.extend(
            lane.range(from..)
                .filter(|e| {
                    q.levels[e.event.level() as usize]
                        && q.peer
                            .is_none_or(|want| e.peer.is_some_and(|p| same_peer(p, want)))
                })
                .map(|e| (scope, e)),
        );
    }
}

impl Books {
    /// Makes room for a tenth of `all`, from the longest journals: all of them are cut to one
    /// length, and those shorter than it lose nothing.
    fn make_room(&mut self, all: usize) {
        let target = all - all / 10;
        let mut lens: Vec<usize> = self.of.values().map(Lanes::len).collect();
        lens.sort_unstable();
        let mut left = target;
        let mut keep = 0;
        for (i, len) in lens.iter().enumerate() {
            // What each of the journals not looked at yet may have, this one included.
            keep = left / (lens.len() - i);
            if *len > keep {
                break;
            }
            left -= len;
        }
        for lanes in self.of.values_mut() {
            if lanes.len() > keep {
                self.len -= lanes.shorten(keep);
            }
        }
        self.of.retain(|_, lanes| lanes.len() > 0);
    }
}

/// The first line, without control characters and not longer than `LONGEST_TEXT`, with every
/// link cut down to its scheme and host: a tracker's path and query may hold a personal key, and
/// its host a sign-in. The engine gives a finer one.
pub fn plain_text(text: &str) -> String {
    let first = text.trim_start().lines().next().unwrap_or("").trim();
    let mut out = String::with_capacity(first.len().min(4 * LONGEST_TEXT));
    let mut rest = first;
    while let Some(at) = rest.find("://") {
        out.push_str(&rest[..at + 3]);
        let link = &rest[at + 3..];
        let end = link
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | '>'))
            .unwrap_or(link.len());
        let authority = link[..end].split(['/', '?', '#']).next().unwrap_or("");
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        out.push_str(host);
        if authority.contains('@') || end > authority.len() {
            out.push('…');
        }
        rest = &link[end..];
    }
    out.push_str(rest);
    out.retain(|c| !c.is_control());
    if let Some((at, _)) = out.char_indices().nth(LONGEST_TEXT) {
        out.truncate(at);
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(n: u32) -> Id20 {
        let mut b = [0; 20];
        b[..4].copy_from_slice(&n.to_be_bytes());
        Id20::new(b)
    }

    fn torrent(n: u32) -> JournalScope {
        JournalScope::Torrent(hash(n))
    }

    fn peer(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    fn app(text: &str) -> JournalEvent {
        JournalEvent::App {
            level: JournalLevel::Info,
            topic: JournalTopic::Torrent,
            code: 0,
            text: text.into(),
        }
    }

    fn debug(text: &str) -> JournalEvent {
        JournalEvent::PeerClient { name: text.into() }
    }

    fn texts(j: &Journal, q: JournalQuery) -> Vec<String> {
        j.query(&q).into_iter().map(|e| e.event.text()).collect()
    }

    fn of(n: u32) -> JournalQuery {
        JournalQuery {
            torrent: Some(hash(n)),
            ..Default::default()
        }
    }

    #[test]
    fn a_torrent_and_a_peer_see_only_their_own_entries() {
        let j = Journal::default();
        let p = peer("10.0.0.1:5000");
        let came = |over| JournalEvent::PeerConnected {
            incoming: true,
            over,
            encrypted: false,
        };
        j.push(torrent(1), Some(p), came(JournalWire::Tcp));
        // the same address in another torrent
        j.push(torrent(2), Some(p), came(JournalWire::Utp));
        // the same address on another port: another connection
        j.push(torrent(1), Some(peer("10.0.0.1:6000")), debug("other port"));
        // refused before any torrent was known: the address alone
        j.push(
            JournalScope::Nobody,
            Some(peer("10.0.0.1:0")),
            JournalEvent::PeerBanned { incoming: true },
        );
        j.push(
            torrent(1),
            None,
            JournalEvent::TrackerWarned {
                host: "t".into(),
                text: "slow down".into(),
            },
        );
        j.push(JournalScope::Group(1), None, app("the adapter is gone"));
        let banned = "A banned address tried to connect: refused";
        assert_eq!(
            texts(&j, of(1)),
            ["Connected: incoming, TCP", "Client: other port", "t warns: slow down"]
        );
        let with_peer = |p: &str| JournalQuery {
            peer: Some(peer(p)),
            ..of(1)
        };
        assert_eq!(
            texts(&j, with_peer("10.0.0.1:5000")),
            ["Connected: incoming, TCP", banned]
        );
        // the address on any port
        assert_eq!(
            texts(&j, with_peer("10.0.0.1:0")),
            ["Connected: incoming, TCP", "Client: other port", banned]
        );
        // an IPv4 address is the same when it comes written as IPv6
        assert_eq!(
            texts(&j, with_peer("[::ffff:10.0.0.1]:5000")),
            ["Connected: incoming, TCP", banned]
        );
        assert_eq!(
            texts(
                &j,
                JournalQuery {
                    peer: Some(p),
                    ..Default::default()
                }
            ),
            ["Connected: incoming, TCP", "Connected: incoming, uTP", banned]
        );
        // the group's entries only when they are asked for
        assert_eq!(
            texts(
                &j,
                JournalQuery {
                    group: Some(1),
                    ..of(2)
                }
            ),
            ["Connected: incoming, uTP", "the adapter is gone"]
        );
        let mut levels = [false; 4];
        levels[JournalLevel::Warning as usize] = true;
        assert_eq!(
            texts(
                &j,
                JournalQuery {
                    levels,
                    ..Default::default()
                }
            ),
            [banned, "t warns: slow down"]
        );
        // a reader goes on from where it stopped
        assert_eq!(
            texts(
                &j,
                JournalQuery {
                    after: Some(2),
                    ..of(1)
                }
            ),
            ["t warns: slow down"]
        );
    }

    #[test]
    fn a_lane_keeps_the_newest_and_the_peers_never_push_out_the_rest() {
        let bounds = Bounds::default();
        let j = Journal::default();
        j.push(torrent(1), None, app("the first"));
        for i in 0..5000 {
            j.push(torrent(1), None, debug(&i.to_string()));
            j.push(
                torrent(1),
                Some(peer("10.0.0.1:1")),
                JournalEvent::PeerLeft { why: PeerEnd::Closed },
            );
        }
        let all = j.query(&of(1));
        assert_eq!(all.len(), 1 + bounds.detail + bounds.peers);
        assert_eq!(j.len(), all.len());
        assert_eq!(all[0].event.text(), "the first");
        assert!(all.windows(2).all(|w| w[0].id < w[1].id), "in the order it happened");
        for i in 0..bounds.main {
            j.push(torrent(1), None, app(&format!("info {i}")));
        }
        // one more than fits: the oldest goes
        let info = [true, true, true, false];
        let main = texts(&j, JournalQuery { levels: info, ..of(1) });
        assert!(!main.contains(&"the first".to_owned()));
        assert!(main.contains(&"info 0".to_owned()));
        // the limit keeps the newest, oldest of them first
        assert_eq!(
            texts(&j, JournalQuery { limit: 3, ..of(1) }),
            ["info 297", "info 298", "info 299"]
        );
    }

    /// Thousands of torrents: the whole journal stays within its bound, a torrent that said
    /// little keeps every line of it, and the noisy ones are cut alike.
    #[test]
    fn thousands_of_torrents_stay_within_the_bound_and_the_quiet_keep_their_lines() {
        let bounds = Bounds {
            all: 10_000,
            ..Default::default()
        };
        let j = Journal::new(bounds);
        for n in 0..3000 {
            j.push(torrent(n), None, app("added"));
            j.push(torrent(n), None, app("checked"));
        }
        for round in 0..200 {
            for n in 0..100 {
                j.push(torrent(n), None, app(&format!("round {round}")));
                j.push(torrent(n), None, debug("noise"));
                assert!(j.len() <= bounds.all, "{}", j.len());
            }
        }
        for n in [100, 1500, 2999] {
            assert_eq!(texts(&j, of(n)), ["added", "checked"], "{n}");
        }
        let lens: Vec<usize> = (0..100).map(|n| j.query(&of(n)).len()).collect();
        let (least, most) = (lens.iter().min().unwrap(), lens.iter().max().unwrap());
        assert!(*least >= 20, "{lens:?}");
        assert!(most - least <= 20, "{lens:?}");
        // the newest line of a noisy one is there, its detail went before its story
        assert!(texts(&j, of(7)).contains(&"round 199".to_owned()));
        let counted: usize = (0..3000).map(|n| j.query(&of(n)).len()).sum();
        assert_eq!(counted, j.len(), "the count is right after the cuts");
    }

    #[test]
    fn a_removed_torrent_takes_its_entries_along() {
        let j = Journal::default();
        j.push(torrent(1), None, app("old life"));
        j.push(torrent(2), None, app("other"));
        j.forget(hash(1));
        assert_eq!(j.len(), 1);
        let id = j.push(torrent(1), None, app("new life"));
        let got = j.query(&of(1));
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id, got[0].event.text().as_str()), (id, "new life"));
        assert_eq!(id, 2, "ids are not used again");
    }

    #[test]
    fn keys_and_sign_ins_never_reach_the_journal() {
        let j = Journal::default();
        let bad = "error sending request for url (https://user:pw@t.example.org/ann/abc123?passkey=SECRET)\nsecond line SECRET";
        for event in [
            JournalEvent::TrackerFailed {
                host: "t.example.org".into(),
                error: bad.into(),
                again: false,
            },
            JournalEvent::TrackerWarned {
                host: "t.example.org".into(),
                text: bad.into(),
            },
            JournalEvent::PeerClient { name: bad.into() },
            JournalEvent::PeerLeft {
                why: PeerEnd::Other(bad.into()),
            },
            JournalEvent::PeerNotReached {
                why: PeerEnd::Other(bad.into()),
            },
            app(bad),
        ] {
            j.push(torrent(1), None, event);
        }
        let all = texts(&j, of(1));
        assert_eq!(all.len(), 6);
        for text in all {
            assert!(
                text.ends_with("error sending request for url (https://t.example.org…)"),
                "{text}"
            );
        }
        assert_eq!(
            plain_text("udp://t.example.org:6969 timed out"),
            "udp://t.example.org:6969 timed out"
        );
        // a whole page instead of a message, and control characters
        assert_eq!(plain_text(&"я".repeat(5000)).chars().count(), LONGEST_TEXT + 1);
        assert_eq!(plain_text("\n\n  a\u{1b}[31mb\0  \nc"), "a[31mb");

        let j = Journal::default().with_sanitizer(|_| "masked".into());
        j.push(torrent(1), None, app("anything"));
        assert_eq!(texts(&j, of(1)), ["masked"]);
    }
}
