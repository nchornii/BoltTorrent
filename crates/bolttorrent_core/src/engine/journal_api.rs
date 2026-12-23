//! Issue #37: the journal of a torrent and of one of its peers, what the DHT tells about itself,
//! and its search for a torrent's peers started by hand.
//!
//! Both sessions write into the one journal the engine owns (`Shared::journal`), so what Air or
//! Intake wrote stays over their restarts. Every event of the engine (`Telemetry`) goes into it
//! too, those kept from the last run first, so the journal of a torrent begins with what is known
//! of it and not with this start.

use std::{net::SocketAddr, path::Path, sync::Arc};

use anyhow::{Context as _, ensure};
use librqbit::{
    DhtSearch, Id20, Journal, JournalEvent, JournalLevel, JournalQuery, JournalScope, JournalTopic,
    TorrentStats,
    dht::Dht,
};

use super::{Engine, Shared};
use crate::{
    status::{DhtPart, Event, EventKind, sanitize},
    store::{Kind, Seed},
    telemetry::Telemetry,
};

/// What an entry tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEvent {
    /// The session's: a tracker, the DHT, a peer, a piece.
    Session(JournalEvent),
    /// The engine's, as in `Event`: its kind and its text.
    Engine(EventKind, String),
}

/// One entry of the journal as the window and the Web UI read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalLine {
    /// Grows with every entry; a reader asks for those after the last one it has.
    pub id: u64,
    pub at_ms: u64,
    pub level: JournalLevel,
    pub topic: JournalTopic,
    /// None: it concerns every torrent of its tab, or came before a torrent was known.
    pub info_hash: Option<String>,
    /// `ip:port`, an address alone (a ban), or an I2P address.
    pub peer: Option<String>,
    pub event: LogEvent,
}

impl JournalLine {
    /// The line in plain English.
    pub fn text(&self) -> String {
        match &self.event {
            LogEvent::Session(e) => e.text(),
            LogEvent::Engine(kind, text) => engine_text(*kind, text),
        }
    }
}

/// Which entries to read (`Engine::torrent_log`).
#[derive(Debug, Clone)]
pub struct JournalFilter {
    pub info_hash: Option<String>,
    /// As `JournalLine::peer` writes it; an address alone asks for all its connections.
    pub peer: Option<String>,
    /// Only those after this id.
    pub after: Option<u64>,
    /// Error, warning, info, debug.
    pub levels: [bool; 4],
    pub limit: usize,
}

impl Default for JournalFilter {
    fn default() -> Self {
        Self {
            info_hash: None,
            peer: None,
            after: None,
            levels: [true; 4],
            limit: usize::MAX,
        }
    }
}

/// How a journal's peer is written: an address alone without its port 0, an I2P peer by its own
/// address and not by its stand-in.
fn peer_name(peer: SocketAddr) -> String {
    match librqbit::i2p::b32_of(&peer) {
        Some(b32) => b32,
        None if peer.port() == 0 => peer.ip().to_canonical().to_string(),
        None => SocketAddr::new(peer.ip().to_canonical(), peer.port()).to_string(),
    }
}

/// `ip:port`, `[v6]:port` or an address alone (port 0: all its connections).
fn peer_filter(text: &str) -> Option<SocketAddr> {
    let bare = text.trim_start_matches('[').trim_end_matches(']');
    text.parse()
        .ok()
        .or_else(|| Some(SocketAddr::new(bare.parse().ok()?, 0)))
}

fn group(kind: Kind) -> u8 {
    match kind {
        Kind::Air => 1,
        Kind::Intake => 0,
    }
}

/// The kinds by the code the journal keeps them under.
const KINDS: [EventKind; 14] = [
    EventKind::AdapterLost,
    EventKind::AdapterBack,
    EventKind::PortFallback,
    EventKind::SessionError,
    EventKind::TrackerError,
    EventKind::CheckDone,
    EventKind::DownloadDone,
    EventKind::FirstCopy,
    EventKind::Copies,
    EventKind::Upload,
    EventKind::RatioReached,
    EventKind::Added,
    EventKind::Removed,
    EventKind::TorrentError,
];

impl Engine {
    /// The journal's entries `filter` takes, oldest first. A torrent's own come with what
    /// happened to all of its tab: the adapter gone and back, another port.
    pub fn torrent_log(&self, filter: &JournalFilter) -> anyhow::Result<Vec<JournalLine>> {
        let torrent = filter
            .info_hash
            .as_deref()
            .map(|h| h.parse::<Id20>().context("Not an info hash"))
            .transpose()?;
        let wanted = filter.peer.as_deref().map(str::trim);
        // An I2P peer is known by its name only here: its stand-in stays inside.
        let i2p = wanted.filter(|p| p.ends_with(".b32.i2p"));
        let peer = match wanted {
            Some(p) if i2p.is_none() => Some(peer_filter(p).context("Not a peer's address")?),
            _ => None,
        };
        let seed = filter.info_hash.as_deref().map(|h| self.shared.seed(h));
        let q = JournalQuery {
            after: filter.after,
            torrent,
            group: seed.and_then(|s| s.ok()).map(|s| group(s.kind)),
            peer,
            levels: filter.levels,
            limit: if i2p.is_some() { usize::MAX } else { filter.limit },
        };
        let mut lines: Vec<JournalLine> = self
            .shared
            .journal
            .query(&q)
            .into_iter()
            .map(|e| JournalLine {
                id: e.id,
                at_ms: e.at_ms,
                level: e.event.level(),
                topic: e.event.topic(),
                info_hash: match e.scope {
                    JournalScope::Torrent(hash) => Some(hash.as_string()),
                    JournalScope::Group(_) | JournalScope::Nobody => None,
                },
                peer: e.peer.map(peer_name),
                event: match e.event {
                    JournalEvent::App { code, text, .. } if usize::from(code) < KINDS.len() => {
                        LogEvent::Engine(KINDS[usize::from(code)], text.into())
                    }
                    event => LogEvent::Session(event),
                },
            })
            .collect();
        if let Some(name) = i2p {
            lines.retain(|l| l.peer.as_deref() == Some(name));
            lines.drain(..lines.len().saturating_sub(filter.limit));
        }
        Ok(lines)
    }

    /// Asks the DHT for the peers of a running public download now (issue #37). Trackers are not
    /// asked; no other torrent is woken. What it found is the journal's entry after
    /// `DhtSearch::line`. Refused for a torrent of Air, a private one, one through I2P only, one
    /// not running and a session without DHT; the result says when the click joined a search
    /// already on its way or came too soon after one.
    pub fn search_dht(&self, hash: &str) -> anyhow::Result<DhtSearch> {
        let seed = self.shared.seed(hash)?;
        ensure!(
            seed.kind == Kind::Intake,
            "A torrent in Air is never searched for in the DHT by hand"
        );
        let session = self.shared.require_session(seed.kind)?;
        let handle = self.shared.opened(&session, hash)?;
        session.search_dht_now(&handle)
    }
}

/// The journal at the start: what the last run left of the torrents still in the list.
pub(super) fn start(telemetry: &mut Telemetry, seeds: &[Seed]) -> Arc<Journal> {
    let journal = Arc::new(Journal::default().with_sanitizer(sanitize));
    let listed: std::collections::HashSet<&str> =
        seeds.iter().map(|s| s.info_hash.as_str()).collect();
    for event in telemetry.events().iter().rev() {
        let gone = |h: &String| !listed.contains(h.as_str());
        if !event.hidden && !event.info_hash.as_ref().is_some_and(gone) {
            tell_event(&journal, event, true);
        }
    }
    telemetry.told = Some(journal.clone());
    journal
}

/// An event of the engine in the journal. `kept`: from the last run, when nobody else told what
/// this one tells.
pub(crate) fn tell_event(journal: &Journal, event: &Event, kept: bool) {
    let scope = match (&event.info_hash, event.scope) {
        (Some(hash), _) => match hash.parse::<Id20>() {
            Ok(hash) => JournalScope::Torrent(hash),
            Err(_) => return,
        },
        (None, Some(kind)) => JournalScope::Group(group(kind)),
        (None, None) => return,
    };
    let (level, topic) = match event.kind {
        // The session wrote it already, with the tracker's words.
        EventKind::TrackerError if !kept => return,
        EventKind::TrackerError => (JournalLevel::Warning, JournalTopic::Tracker),
        // Written with what the check found (`journal_checked`).
        EventKind::CheckDone if !kept && event.text == "File check complete" => return,
        // The torrent's journal goes with it, unless only files of it went (issue #34).
        EventKind::Removed if !event.text.starts_with(super::drop_files::FILES_DELETED) => return,
        EventKind::TorrentError | EventKind::SessionError => {
            (JournalLevel::Error, JournalTopic::Torrent)
        }
        EventKind::AdapterLost | EventKind::PortFallback => {
            (JournalLevel::Warning, JournalTopic::Torrent)
        }
        EventKind::AdapterBack
        | EventKind::CheckDone
        | EventKind::DownloadDone
        | EventKind::FirstCopy
        | EventKind::Copies
        | EventKind::Upload
        | EventKind::RatioReached
        | EventKind::Removed
        | EventKind::Added => (JournalLevel::Info, JournalTopic::Torrent),
    };
    let code = KINDS.iter().position(|k| *k == event.kind).unwrap_or(KINDS.len());
    journal.push_at(
        event.at_unix.saturating_mul(1000),
        scope,
        None,
        JournalEvent::App {
            level,
            topic,
            code: u8::try_from(code).unwrap_or(u8::MAX),
            text: event.text.as_str().into(),
        },
    );
}

/// An event of the engine in English: two kinds keep numbers instead of words.
fn engine_text(kind: EventKind, text: &str) -> String {
    let words = match kind {
        EventKind::Copies => text
            .parse::<u64>()
            .ok()
            .map(|n| format!("{n} full copies uploaded")),
        EventKind::Upload => upload_text(text),
        _ => None,
    };
    words.unwrap_or_else(|| text.to_owned())
}

/// `bytes=1048576;secs=90;peers=3` of a spell of uploading.
fn upload_text(text: &str) -> Option<String> {
    let mut numbers = [None; 3];
    for part in text.split(';') {
        let (key, value) = part.split_once('=')?;
        let at = ["bytes", "secs", "peers"].iter().position(|k| *k == key)?;
        numbers[at] = Some(value.parse::<u64>().ok()?);
    }
    let [Some(bytes), Some(secs), Some(peers)] = numbers else {
        return None;
    };
    let time = match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs / 60),
        _ => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
    };
    let peers = match peers {
        1 => "1 peer".to_owned(),
        n => format!("{n} peers at most"),
    };
    Some(format!("Uploaded {} in {time}, {peers}", librqbit::journal::bytes(bytes)))
}

impl Shared {
    /// What a check of a torrent's files found.
    pub(super) fn journal_checked(&self, hash: &str, stats: &TorrentStats) {
        self.journal_torrent(
            hash,
            JournalEvent::FilesChecked {
                have: stats.progress_bytes,
                total: stats.total_bytes,
            },
        );
    }

    /// The torrent's files are in `folder` now, or `files` of them.
    pub(super) fn journal_moved(&self, hash: &str, files: Option<usize>, folder: &Path) {
        self.journal_torrent(
            hash,
            JournalEvent::FilesMoved {
                files: files.map(|n| u32::try_from(n).unwrap_or(u32::MAX)),
                to: folder.display().to_string().into(),
            },
        );
    }

    pub(super) fn journal_torrent(&self, hash: &str, event: JournalEvent) {
        if let Ok(hash) = hash.parse::<Id20>() {
            self.journal.push(JournalScope::Torrent(hash), None, event);
        }
    }

    /// The torrent is gone from the list: so are its journal and the peers it remembered, and the
    /// same hash added again starts a new one.
    pub(super) fn forget_journal(&self, hash: &str) {
        self.peer_memory.forget(hash);
        if let Ok(hash) = hash.parse::<Id20>() {
            self.journal.forget(hash);
        }
    }
}

/// One session's DHT for the statistics.
pub(super) fn dht_part(dht: &Dht) -> DhtPart {
    let s = dht.stats();
    let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    DhtPart {
        nodes_v4: n(s.routing_table_size),
        nodes_v6: n(s.routing_table_size_v6),
        buckets_v4: n(s.buckets),
        buckets_v6: n(s.buckets_v6),
        searched: n(s.searched_hashes),
        lookups_running: n(s.lookups_running),
        rounds: s.lookup_rounds,
        manual_rounds: s.manual_rounds,
        sent_bytes: s.sent_bytes,
        sent_packets: s.sent_packets,
        received_bytes: s.received_bytes,
        received_packets: s.received_packets,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use librqbit::{
        AddTorrent, AddTorrentOptions, DhtSessionConfig, PeerEnd, Session, SessionOptions,
        dht::SearchNow,
    };

    use super::*;
    use crate::engine::offline;

    /// A one-file torrent of 4 bytes, `private` or not, in the engine's list (Intake).
    pub(in crate::engine) fn listed(engine: &Engine, root: &Path, name: &str, private: bool) -> (Seed, Vec<u8>) {
        let mut bytes = format!(
            "d4:infod6:lengthi4e4:name{}:{name}12:piece lengthi16384e6:pieces20:",
            name.len()
        )
        .into_bytes();
        bytes.extend([name.len() as u8; 20]);
        if private {
            bytes.extend(b"7:privatei1e");
        }
        bytes.extend(b"ee");
        let meta = crate::preflight::Metainfo::parse(&bytes).unwrap();
        let folder = root.join("in");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), b"abcd").unwrap();
        let seed = Seed {
            info_hash: meta.info_hash.clone(),
            name: name.to_owned(),
            folder,
            torrent_file: root.join(format!("{name}.torrent")),
            kind: Kind::Intake,
            ..Default::default()
        };
        engine.shared.store.lock().seeds.push(seed.clone());
        (seed, bytes)
    }

    /// A session with a DHT that knows nobody and asks nobody: no bootstrap, no saved table.
    pub(in crate::engine) async fn session(root: &Path, journal: Arc<librqbit::Journal>, dht: bool) -> Arc<Session> {
        Session::new_with_opts(
            root.join("out"),
            SessionOptions {
                dht: dht.then(|| DhtSessionConfig {
                    bootstrap_addrs: Some(Vec::new()),
                    port: None,
                    persistence: None,
                }),
                disable_trackers: true,
                disable_local_service_discovery: true,
                listen: None,
                journal: Some(journal),
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    pub(in crate::engine) async fn add(session: &Arc<Session>, seed: &Seed, bytes: Vec<u8>, paused: bool) {
        session
            .add_torrent(
                AddTorrent::from_bytes(bytes),
                Some(AddTorrentOptions {
                    output_folder: Some(seed.folder.to_string_lossy().into_owned()),
                    paused,
                    overwrite: true,
                    ..Default::default()
                }),
            )
            .await
            .unwrap();
    }

    /// A search by hand reaches the DHT for a running public torrent only; a private one, a
    /// paused one, a session without DHT and an unknown hash are refused and send nothing.
    #[tokio::test]
    async fn the_dht_is_searched_by_hand_only_where_it_may_be() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let (public, public_bytes) = listed(&engine, root, "public", false);
        let (private, private_bytes) = listed(&engine, root, "private!", true);
        let (paused, paused_bytes) = listed(&engine, root, "paused..", false);

        let error = |r: anyhow::Result<DhtSearch>| format!("{:#}", r.unwrap_err());
        assert!(error(engine.search_dht(&public.info_hash)).contains("unavailable"));

        let session = session(root, sh.journal.clone(), true).await;
        add(&session, &public, public_bytes, false).await;
        add(&session, &private, private_bytes.clone(), false).await;
        add(&session, &paused, paused_bytes, true).await;
        sh.view.lock().sessions.intake = Some(session.clone());

        let live = |s: &Seed| {
            let h = crate::engine::torrent_handle(Some(&session), &s.info_hash).unwrap();
            async move {
                for _ in 0..200 {
                    if h.live().is_some() {
                        return;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                panic!("never went live");
            }
        };
        live(&public).await;
        live(&private).await;

        // An empty routing table: nobody to ask, but the search is there.
        assert_eq!(
            engine.search_dht(&public.info_hash).unwrap(),
            DhtSearch {
                result: SearchNow::NoNodes,
                line: None
            }
        );
        assert!(error(engine.search_dht(&private.info_hash)).contains("private"));
        assert!(error(engine.search_dht(&paused.info_hash)).contains("not running"));
        assert!(engine.search_dht("00").is_err());
        // The same torrent in Air, even with a DHT in Air's session.
        let to = |kind| {
            let mut store = sh.store.lock();
            store.find_mut(&public.info_hash).unwrap().kind = kind;
        };
        to(Kind::Air);
        sh.view.lock().sessions.air = Some(session.clone());
        assert!(error(engine.search_dht(&public.info_hash)).contains("in Air"));
        to(Kind::Intake);
        let rounds = session.get_dht().unwrap().stats().manual_rounds;
        assert_eq!(rounds, 0, "nothing was sent");

        // Without DHT in the session.
        let bare = self::session(&root.join("bare"), sh.journal.clone(), false).await;
        let (other, other_bytes) = listed(&engine, root, "other", false);
        add(&bare, &other, other_bytes, false).await;
        sh.view.lock().sessions.intake = Some(bare);
        assert!(error(engine.search_dht(&other.info_hash)).contains("DHT is off"));
    }

    fn texts(engine: &Engine, filter: JournalFilter) -> Vec<(JournalLevel, String)> {
        let lines = engine.torrent_log(&filter).unwrap();
        lines.into_iter().map(|l| (l.level, l.text())).collect()
    }

    fn of(seed: &Seed) -> JournalFilter {
        JournalFilter {
            info_hash: Some(seed.info_hash.clone()),
            ..Default::default()
        }
    }

    /// Files of a torrent deleted from the disk are news of it; the torrent's removal is not, its
    /// journal goes.
    #[tokio::test]
    async fn deleted_files_are_told_and_a_removal_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let engine = offline(dir.path());
        let sh = engine.shared.clone();
        let (a, _) = listed(&engine, dir.path(), "a", false);
        let deleted = format!("{}: 2", crate::engine::drop_files::FILES_DELETED);
        sh.event(EventKind::Removed, Some(&a), &deleted);
        sh.event(EventKind::Removed, Some(&a), "Removed from the list");
        assert_eq!(texts(&engine, of(&a)), [(JournalLevel::Info, deleted)]);
    }

    /// The engine's own events reach the torrent's journal, with what happened to its whole tab;
    /// removing the torrent clears it, so the same hash added again starts with nothing. Other
    /// torrents keep theirs.
    #[tokio::test]
    async fn a_torrents_journal_is_its_own_and_goes_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let (a, _) = listed(&engine, root, "a", false);
        let (b, _) = listed(&engine, root, "bb", false);
        sh.event(EventKind::Added, Some(&a), "Torrent added");
        sh.event(EventKind::TorrentError, Some(&b), "Disk full");
        sh.event(EventKind::Copies, Some(&a), "5");
        sh.event(EventKind::Upload, Some(&a), "bytes=3145728;secs=150;peers=4");
        // The session writes these two itself, with more in them.
        sh.event(EventKind::TrackerError, Some(&a), "t.example.org · timed out");
        sh.event(EventKind::CheckDone, Some(&a), "File check complete");
        sh.link_event(EventKind::PortFallback, Kind::Intake, "Port 5000 is taken");
        sh.link_event(EventKind::AdapterLost, Kind::Air, "The adapter is gone");
        sh.journal_moved(&a.info_hash, None, Path::new("D:/films"));
        let (info, warning) = (JournalLevel::Info, JournalLevel::Warning);
        assert_eq!(
            texts(&engine, of(&a)),
            [
                (info, "Torrent added".to_owned()),
                (info, "5 full copies uploaded".to_owned()),
                (info, "Uploaded 3.0 MiB in 2 min, 4 peers at most".to_owned()),
                (warning, "Port 5000 is taken".to_owned()),
                (info, "Files moved to D:/films".to_owned()),
            ]
        );
        let errors = |levels| JournalFilter { levels, ..of(&b) };
        assert_eq!(
            texts(&engine, errors([true, false, false, false])),
            [(JournalLevel::Error, "Disk full".to_owned())]
        );
        assert_eq!(texts(&engine, errors([false, false, true, true])), []);
        sh.forget_journal(&a.info_hash);
        assert_eq!(texts(&engine, of(&a)).len(), 1, "only its tab's line is left");
        assert_eq!(texts(&engine, of(&b)).len(), 2);
        let bad = |filter: JournalFilter| engine.torrent_log(&filter).is_err();
        assert!(bad(JournalFilter {
            info_hash: Some("not a hash".into()),
            ..Default::default()
        }));
        assert!(bad(JournalFilter {
            peer: Some("nowhere".into()),
            ..Default::default()
        }));
    }

    /// One peer's lines by any way to write it, an I2P peer by its own address.
    #[tokio::test]
    async fn a_peers_lines_are_found_by_its_address() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let (a, _) = listed(&engine, root, "a", false);
        let hash: Id20 = a.info_hash.parse().unwrap();
        let left = |peer: SocketAddr| {
            let event = JournalEvent::PeerLeft { why: PeerEnd::Closed };
            sh.journal.push(JournalScope::Torrent(hash), Some(peer), event);
        };
        let i2p = i2p_sam::addr::remember_hash([7; 32]).unwrap();
        left("192.0.2.7:5000".parse().unwrap());
        left("192.0.2.7:6000".parse().unwrap());
        left("[2001:db8::1]:5000".parse().unwrap());
        left(i2p);
        let peers = |peer: &str| -> Vec<String> {
            let filter = JournalFilter {
                peer: Some(peer.to_owned()),
                ..of(&a)
            };
            let lines = engine.torrent_log(&filter).unwrap();
            lines.into_iter().map(|l| l.peer.unwrap()).collect()
        };
        assert_eq!(peers("192.0.2.7:5000"), ["192.0.2.7:5000"]);
        assert_eq!(peers("192.0.2.7"), ["192.0.2.7:5000", "192.0.2.7:6000"]);
        assert_eq!(peers("[2001:db8::1]:5000"), ["[2001:db8::1]:5000"]);
        assert_eq!(peers("2001:db8::1"), ["[2001:db8::1]:5000"]);
        let b32 = librqbit::i2p::b32_of(&i2p).unwrap();
        assert_eq!(peers(&b32), [b32.as_str()]);
        assert_eq!(peers(&format!("{}.b32.i2p", "a".repeat(52))), [""; 0]);
    }

    /// What the last run kept is there after a start, in its order and with its time, but not of
    /// a torrent that is gone, nor what the user cleared.
    #[test]
    fn the_journal_goes_on_over_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut telemetry = Telemetry::load(dir.path()).unwrap();
        let seed = |b: u8| Seed {
            info_hash: Id20::new([b; 20]).as_string(),
            ..Default::default()
        };
        let (here, gone) = (seed(1), seed(2));
        telemetry.record_event(EventKind::Added, Some(&here), "Torrent added");
        telemetry.record_event(EventKind::TrackerError, Some(&here), "t.example.org · timed out");
        telemetry.record_event(EventKind::Added, Some(&gone), "Torrent added");
        telemetry.record_event(EventKind::CheckDone, Some(&here), "File check complete");
        telemetry.record_event(EventKind::TorrentError, Some(&here), "cleared");
        telemetry.hide_events(&[5], true).unwrap();
        let journal = start(&mut telemetry, std::slice::from_ref(&here));
        let kept = journal.query(&JournalQuery::default());
        let words: Vec<_> = kept.iter().map(|e| e.event.text()).collect();
        assert_eq!(
            words,
            ["Torrent added", "t.example.org · timed out", "File check complete"]
        );
        assert!(kept.iter().all(|e| e.at_ms > 1_700_000_000_000 && e.at_ms % 1000 == 0));
        // and what happens from now on follows
        telemetry.record_event(EventKind::DownloadDone, Some(&here), "Download complete");
        assert_eq!(journal.len(), 4);
    }

    /// Every kind keeps its own code: one that lost its place would be told as another.
    #[test]
    fn every_kind_of_event_comes_back_as_itself() {
        for (code, kind) in KINDS.iter().enumerate() {
            assert_eq!(*kind as usize, code, "{kind:?}");
        }
    }
}
