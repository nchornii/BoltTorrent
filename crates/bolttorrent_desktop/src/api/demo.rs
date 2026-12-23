//! A pretend engine for working on the window and for screenshots: ui/src/app/api/mock.ts in
//! Rust. It moves like the real one: speeds drift, downloads finish, the queue advances, the
//! adapter can drop. The torrents and live graphs use the seeded generator from mock.ts, and
//! the Statistics page has its own year of daily traffic.
//!
//! Scenario (`--scenario`): normal | lost | empty | starting | firstday | young | noadapter | troubles |
//! unwell | plain | few | miles | full | loading | checks | found | waking | trackers.
//! `--reach none`: nobody reached Air.
//!
//! Here: the engine's state (`State`) and `DemoBackend`. In `demo/`: `scenario` (the options), `mock` (the
//! torrents), `begin` (what each scenario starts with), `clock` (what a second changes), `backend` (every call
//! of `Backend`), and the subjects: `torrents`, `peers`, `feeds`, `awards`, `network`, `limits`, …

mod scenario;
mod mock;
mod begin;
mod clock;
mod torrents;
mod peers;
mod feeds;
mod awards;
mod network;
mod backend;
#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Weak},
    time::{Duration, UNIX_EPOCH},
};

use anyhow::{Context as _, anyhow, bail};
use chrono::{Datelike as _, TimeZone as _};
use futures_timer::Delay;
use parking_lot::Mutex;

use super::{
    Backend, BackendEvent, Batch, Call, DirLook, Journal, RemoteApi, TorrentMeta, ready, types::*,
};

mod qb;
use qb::{demo_peer_extra, demo_piece_availability};
mod i2p;
mod journal;
mod troubles;
mod unreached;
mod slow;
mod stop_states;
mod tracker_states;
mod check_files;
mod drop_files;
mod queue;
mod limits;
mod update;
pub use update::STATES as UPDATE_STATES;
mod window;
mod health;
mod miles;
mod full;
mod links;
mod trend;
mod search_plugins;
pub use search_plugins::PLUGINS;
mod checks;
mod complete;
pub mod remote;
mod dirs;
pub use dirs::recent_folders;

pub use scenario::{DemoAwards, DemoOptions, Scenario};
use mock::{
    MockFile, MockTorrent, Rng, Seed, address_id, check_files, contains_any, few, host_of, ip_of,
    is_peer_addr, make_hash, make_torrent, peers_for, seeds,
};
use begin::{encode_uri_component, or_one, LOGS};
use torrents::{DEMO_RENAMED, found_in, found_look};
use feeds::demo_feed_op;
use awards::DAY;
use network::{demo_adapters, demo_net_extras, demo_net_status, demo_webui};
mod settings_file;

const GB: f64 = 1024.0 * 1024.0 * 1024.0;
const MB: f64 = 1024.0 * 1024.0;
/// Seconds of history kept: half an hour.
const SPAN: usize = 1800;
const DL: &str = "D:\\Downloads";

// What the real engine says, word for word (bolttorrent_core, librqbit), so the window shows the
// demo's texts the way it shows the engine's.
/// `AdapterProbe::probe` when the adapter is gone.
const NO_ADAPTER: &str = "Adapter \"TorrentVPN\" not found";
/// The demo's adapter, as its config.toml would name it.
const DEMO_ADAPTER: &str = "TorrentVPN";
/// `build_session` when the saved port is taken.
const PORT_MOVED: &str = "Air port 51413 is reserved or in use. Using port 50122.";
/// librqbit, an Air torrent whose files were moved or deleted (2.0 of 2.4 GB still match).
const FILES_GONE: &str = "The files do not match the torrent: verified 2147483648 of 2576980377 bytes (83.3%). This torrent is set to seed only. Choose the folder with the complete original files and check again";

#[cfg(test)]
thread_local! {
    /// The answer of the demo's `Backend::moves_running` in a test.
    pub static MOVES_RUNNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// ---- seeded randomness --------------------------------------------------------------------

fn unix_now() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn unix_ms() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---- made-up torrents ---------------------------------------------------------------------

#[derive(Default)]
struct Hist {
    up: Vec<f64>,
    down: Vec<f64>,
    peers: Vec<u32>,
}

// ---- the engine's state ---------------------------------------------------------------------

struct HistF {
    end_unix: u64,
    up: Vec<f64>,
    air_up: Vec<f64>,
    down: Vec<f64>,
    disk: Vec<f64>,
}

/// Torrents of the demo's qBittorrent.
const DEMO_QB: usize = 87;

struct State {
    /// Tests: no snapshot goes out, as while the engine restarts a session.
    #[cfg(test)]
    quiet: bool,
    /// Tests: the next call fails with this.
    #[cfg(test)]
    refuse: Option<String>,
    /// Tests: what was asked of the settings file, a line each.
    #[cfg(test)]
    settings_file: Vec<String>,
    opts: DemoOptions,
    /// The import from qBittorrent: how far it is, and whether it is over.
    qb_at: Option<usize>,
    qb_imported: bool,
    r: Rng,
    hash_n: u32,
    now: u64,
    started: u64,
    torrents: Vec<MockTorrent>,
    /// Removed without their files a moment ago, with their places: they can come back.
    kept: Vec<(usize, MockTorrent)>,
    link: Link,
    /// Intake runs on the regular network: the adapter coming and going never touches it.
    intake_link: IntakeLink,
    hist: HistF,
    /// The longer spans of the chart (`demo/trend.rs`).
    trend: bolttorrent_core::trend::Trend,
    /// What each torrent gave in the last 1, 7 and 30 days.
    given: [bolttorrent_core::GivenDays; 3],
    /// How full the disks are (`demo/full.rs`).
    disks: full::Disks,
    log: Vec<EngineEvent>,
    events_rev: u64,
    parts_gone: Option<crate::api::PartsGone>,
    air_question: Option<crate::api::VpnQuestion>,
    days: Vec<DayTotal>,
    settings: EngineSettings,
    app: AppSettings,
    sess_up: f64,
    sess_down: f64,
    log_lines: Vec<LogLine>,
    creating: Option<(u64, u64)>,
    /// `cancel_create` was asked for while the made-up creation runs.
    create_cancelled: bool,
    lost_since: Option<u64>,
    previews: HashMap<String, MockTorrent>,
    prio: HashMap<String, HashMap<u32, Priority>>,
    extra_trackers: HashMap<String, Vec<String>>,
    /// Trackers taken off with their state, by their address: "Undo" puts them back.
    gone_trackers: HashMap<String, Tracker>,
    /// The torrents' journals and the DHT searches by hand (`demo/journal.rs`).
    journal: journal::DemoJournal,
    assoc: Associations,
    feeds: Vec<RssFeed>,
    rss_list: Vec<RssItem>,
    /// How many torrents the add dialog asked the files of.
    #[cfg(test)]
    looked_for: usize,
    /// What a feed that is not in the list was seen to have (`rss_look`), with its address.
    looked: Option<(String, Vec<RssItem>)>,
    rules: Vec<RssRule>,
    idx: Vec<Indexer>,
    tx: async_channel::Sender<BackendEvent>,
    rss_options: RssOptions,
    rss_folders: Vec<String>,
    alerts: Alerts,
    /// The networks whose session is paused (`demo/window.rs`), as the engine keeps them.
    paused_sessions: Vec<Kind>,
    update: UpdateView,
}

/// Issue #37: the read cache's numbers, once a mode is chosen.
fn demo_read_cache(b: &bolttorrent_core::behaviour::Behaviour) -> bolttorrent_core::ReadCacheStats {
    if b.read_mode == bolttorrent_core::ReadMode::Off {
        return Default::default();
    }
    let capacity = b.read_cache().capacity;
    bolttorrent_core::ReadCacheStats {
        mode: b.read_mode,
        capacity_bytes: capacity,
        hits: 41_870,
        misses: 3_930,
        reads: 3_930,
        requested_bytes: 45_800 * 16 * 1024,
        read_bytes: 46_350 * 16 * 1024,
        wasted_bytes: 550 * 16 * 1024,
        resident_bytes: capacity / 2,
        ..Default::default()
    }
}

impl State {
    // ---- simulation -----------------------------------------------------------------------

    fn add_log(&mut self, level: LogLevel, target: &str, text: String) {
        let line = LogLine {
            at_ms: unix_ms(),
            level,
            target: target.to_owned(),
            text,
        };
        self.log_lines.push(line.clone());
        if self.log_lines.len() > 2000 {
            self.log_lines.remove(0);
        }
        let _ = self.tx.try_send(BackendEvent::Log(vec![line]));
    }

    fn find(&mut self, h: &str) -> anyhow::Result<&mut MockTorrent> {
        self.torrents
            .iter_mut()
            .find(|t| t.t.info_hash == h)
            .ok_or_else(|| anyhow!("No such torrent"))
    }

    fn history(&self) -> History {
        let round = |a: &Vec<f64>| a.iter().map(|v| v.round() as u64).collect();
        History {
            end_unix: self.hist.end_unix,
            step: 1,
            secs: vec![1; self.hist.up.len()],
            up: round(&self.hist.up),
            air_up: round(&self.hist.air_up),
            down: round(&self.hist.down),
            disk: round(&self.hist.disk),
            ..History::default()
        }
    }

    fn window(&self, from: u64, to: u64) -> Vec<WindowShare> {
        let end = self.hist.end_unix as i64;
        let last = SPAN as i64 - 1;
        let a = (last - (end - from as i64)).max(0);
        let b = (last - (end - to as i64)).min(last);
        let mut out = Vec::new();
        for t in &self.torrents {
            let (mut up, mut down, mut peers) = (0.0, 0.0, 0);
            for i in a..=b {
                let i = i as usize;
                up += t.hist.up.get(i).copied().unwrap_or(0.0);
                down += t.hist.down.get(i).copied().unwrap_or(0.0);
                peers = peers.max(t.hist.peers.get(i).copied().unwrap_or(0));
            }
            if up + down > 0.0 {
                out.push(WindowShare {
                    info_hash: t.t.info_hash.clone(),
                    name: t.t.name.clone(),
                    air: t.t.kind == Kind::Air,
                    up: up as u64,
                    down: down as u64,
                    peers_max: peers,
                });
            }
        }
        out.sort_by_key(|x| std::cmp::Reverse(x.up + x.down));
        out
    }
}

// ---- achievements ---------------------------------------------------------------------------------

pub struct DemoBackend {
    state: Arc<Mutex<State>>,
    rx: async_channel::Receiver<BackendEvent>,
    /// Intake's network extras with a made-up NAT-PMP and embedded tracker status.
    web: Arc<Mutex<WebUiView>>,
    net: Arc<Mutex<NetExtrasView>>,
    /// Search plugins, their searches and the saved search tabs.
    plugins: Arc<Mutex<search_plugins::DemoPlugins>>,
    /// A made-up qBittorrent on another computer (`views::remote`).
    pub remote: Arc<remote::DemoRemote>,
    /// How many times the peers were asked for.
    #[cfg(test)]
    pub peers_asked: std::sync::atomic::AtomicUsize,
}

impl DemoBackend {
    /// The demo engine with its one-second clock running on a thread of its own.
    pub fn start(opts: DemoOptions) -> Arc<Self> {
        let backend = Arc::new(Self::without_clock(opts));
        let weak: Weak<Mutex<State>> = Arc::downgrade(&backend.state);
        std::thread::Builder::new()
            .name("bolttorrent-demo".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let Some(state) = weak.upgrade() else { break };
                    state.lock().tick();
                }
            })
            .expect("could not start the demo clock");
        backend
    }

    /// The demo engine standing still; `tick` moves it by one second (tests).
    pub fn without_clock(opts: DemoOptions) -> Self {
        let (tx, rx) = async_channel::unbounded();
        let (mut net, mut web) = (demo_net_extras(), demo_webui());
        if opts.scenario == Scenario::Unreached {
            unreached::set_net(&mut net.status);
            unreached::set_web(&mut web);
        }
        DemoBackend {
            state: Arc::new(Mutex::new(State::new(opts, tx))),
            rx,
            net: Arc::new(Mutex::new(net)),
            web: Arc::new(Mutex::new(web)),
            plugins: Arc::new(Mutex::new(search_plugins::DemoPlugins::new())),
            remote: Default::default(),
            #[cfg(test)]
            peers_asked: Default::default(),
        }
    }

    #[cfg(test)]
    pub fn empty_bin(&self) {
        self.state.lock().empty_bin();
    }

    /// Every finished download has given twice what it took.
    #[cfg(test)]
    pub fn gave_twice(&self) {
        let mut s = self.state.lock();
        for t in s.torrents.iter_mut().filter(|t| t.t.kind == Kind::Intake && t.t.finished) {
            t.t.uploaded_bytes = 2 * t.t.selected_bytes;
        }
        s.emit();
    }

    /// Puts `n` finished downloads more on D:, each of its own size.
    #[cfg(test)]
    pub fn many_finished(&self, n: usize) {
        let mut s = self.state.lock();
        let one = s.torrents.iter().find(|t| t.t.kind == Kind::Intake && t.t.finished);
        let one = one.expect("the demo has a finished download").clone();
        for i in 0..n {
            let mut t = one.clone();
            t.t.info_hash = format!("{i:040x}");
            t.t.name = format!("Finished download {i:05}");
            t.t.folder = format!("D:\\Downloads\\{}", t.t.name);
            t.t.progress_bytes = (i as u64 + 1) << 20;
            s.torrents.push(t);
        }
        s.emit();
    }

    /// Gives the first download `files` files in folders of a hundred, and `peers` peers.
    /// Returns its hash.
    #[cfg(test)]
    pub fn big_torrent(&self, files: usize, peers: usize) -> String {
        let mut s = self.state.lock();
        let t = s
            .torrents
            .iter_mut()
            .find(|t| t.t.kind == Kind::Intake && t.t.state == StateName::Downloading)
            .expect("the demo downloads something");
        t.files = (0..files)
            .map(|i| MockFile {
                path: vec![
                    "Archive".into(),
                    format!("Folder {:03}", i / 100),
                    format!("Chapter {i:05} of the archive.txt"),
                ],
                length: 1000 + i as u64,
            })
            .collect();
        t.only = None;
        if peers > 0 {
            t.t.peers = (0..peers)
                .map(|i| Peer {
                    progress: Some(0.5),
                    up_bps: i as u64,
                })
                .collect();
            t.t.peers_connected = peers as u32;
        }
        t.t.info_hash.clone()
    }

    /// A .torrent of `files` files, a hundred in a folder, to open in the add dialog.
    #[cfg(test)]
    pub fn big_preview(&self, files: usize) -> Source {
        let source = Source::File("C:\\big.torrent".into());
        let mut s = self.state.lock();
        s.preview(&source, None);
        s.previews.get_mut(source.key()).expect("made just now").files = (0..files)
            .map(|i| MockFile {
                path: vec![
                    "Archive".into(),
                    format!("Folder {:03}", i / 100),
                    format!("Chapter {i:05} of the archive.txt"),
                ],
                length: 1000 + i as u64,
            })
            .collect();
        source
    }

    /// Fills the first feed with `n` articles, each a minute older than the one before.
    #[cfg(test)]
    pub fn big_feed(&self, n: usize) {
        let mut s = self.state.lock();
        s.fill_rss();
        let one = s.rss_list[1].clone();
        let newest = one.pub_unix.unwrap_or(0);
        s.rss_list = (0..n)
            .map(|i| RssItem {
                id: format!("big{i}"),
                title: format!("Article {i:05} of the feed, with a name of the usual length"),
                link: format!("https://example.org/{i}.torrent"),
                pub_unix: Some(newest - i as u64 * 60),
                ..one.clone()
            })
            .collect();
        s.count_rss();
    }

    /// Copies of the first download until `kind` has `n` torrents, the list of issue #31 (3164
    /// in Classic). Returns their hashes, in the order they were made.
    #[cfg(test)]
    pub fn many_torrents(&self, kind: Kind, n: usize) -> Vec<String> {
        let mut s = self.state.lock();
        let one = s
            .torrents
            .iter()
            .find(|t| t.t.kind == kind)
            .expect("the demo has a torrent of this kind")
            .clone();
        let have = s.torrents.iter().filter(|t| t.t.kind == kind).count();
        (have..n)
            .map(|i| {
                let mut t = one.clone();
                t.t.info_hash = format!("{:040x}", 0x31_0000_0000u64 + i as u64);
                t.t.name = format!("Copy {i:05} of {}", one.t.name);
                let h = t.t.info_hash.clone();
                s.torrents.push(t);
                h
            })
            .collect()
    }

    /// One second of the simulation.
    #[cfg(test)]
    pub fn tick(&self) {
        self.state.lock().tick();
    }

    fn now<T: Send + 'static>(&self, f: impl FnOnce(&mut State) -> anyhow::Result<T>) -> Call<T> {
        #[cfg(test)]
        if let Some(why) = self.state.lock().refuse.take() {
            return ready(Err(anyhow!(why)));
        }
        ready(f(&mut self.state.lock()))
    }

    #[cfg(test)]
    pub fn looked_for(&self) -> usize {
        self.state.lock().looked_for
    }

    /// Holds the snapshots back (`true`), or lets them go and sends one.
    #[cfg(test)]
    pub fn hold_snapshots(&self, quiet: bool) {
        let mut s = self.state.lock();
        s.quiet = quiet;
        s.emit();
    }

    /// Changes the engine's settings behind the window's back.
    #[cfg(test)]
    pub fn edit_settings(&self, edit: impl FnOnce(&mut EngineSettings)) {
        let mut s = self.state.lock();
        edit(&mut s.settings);
        s.emit();
    }

    /// Another VPN has the name of Air's adapter.
    #[cfg(test)]
    pub fn ask_about_vpn(&self, question: crate::api::VpnQuestion) {
        let mut s = self.state.lock();
        let adapter = question.now.name.clone();
        s.link = Link::Waiting { reason: format!("Adapter \"{adapter}\" is another VPN than before"), adapter };
        s.air_question = Some(question);
        s.emit();
    }

    /// The folder for parts of files goes, or comes back (issue #55).
    #[cfg(test)]
    pub fn lose_parts(&self, gone: Option<crate::api::PartsGone>) {
        let mut s = self.state.lock();
        s.parts_gone = gone;
        s.emit();
    }

    /// The next call fails with `why`.
    #[cfg(test)]
    pub fn refuse_next(&self, why: &str) {
        self.state.lock().refuse = Some(why.to_owned());
    }

    /// What was asked of the settings file so far.
    #[cfg(test)]
    pub fn settings_file(&self) -> Vec<String> {
        self.state.lock().settings_file.clone()
    }

    /// Answers after `ms`, like the mock's `await sleep(ms)` before its work.
    fn later<T: Send + 'static>(
        &self,
        ms: u64,
        f: impl FnOnce(&mut State) -> anyhow::Result<T> + Send + 'static,
    ) -> Call<T> {
        let state = self.state.clone();
        #[cfg(test)]
        if AT_ONCE.get() {
            return Box::pin(async move { f(&mut state.lock()) });
        }
        Box::pin(async move {
            Delay::new(Duration::from_millis(ms)).await;
            #[cfg(test)]
            while ON_HOLD.get() {
                Delay::new(Duration::from_millis(5)).await;
            }
            f(&mut state.lock())
        })
    }
}

#[cfg(test)]
thread_local! {
    /// The demo engine answers without its pauses (a test that goes through every view).
    pub static AT_ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Nothing is answered yet: a busy computer may take longer over a press than the pauses are.
    pub static ON_HOLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The result of a `Call` that is already decided (`ready`), without an executor.
trait NowOrNever<T> {
    fn now_or_never_result(self) -> anyhow::Result<T>;
}

impl<T> NowOrNever<T> for Call<T> {
    fn now_or_never_result(self) -> anyhow::Result<T> {
        futures::FutureExt::now_or_never(self).unwrap_or_else(|| Err(anyhow!("not ready")))
    }
}
