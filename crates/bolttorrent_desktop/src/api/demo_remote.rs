//! The demo's qBittorrents on other computers (`views::remote`): a seedbox and a NAS, both saved
//! with their passwords, all made up. Nothing goes over the network. A new server signs in with
//! `admin` / `demo` or the key `qbt_demo`. A few addresses stand for the ways a real one fails, so
//! that the page's questions and errors can be seen: `https://untrusted.example` has a certificate
//! of its own, `offline.example` does not answer, `other.example` is no qBittorrent, `old.example`
//! is one too old, `moved.example` sends elsewhere, `asleep.example` lets in and then falls silent,
//! `slow.example` never says a word.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use bolttorrent_services::remote_url;
use parking_lot::Mutex;

use super::super::{RemoteApi, RemoteCall, types::*};

pub const DEMO_PASSWORD: &str = "demo";
pub const DEMO_KEY: &str = "qbt_demo";
/// The certificate of `untrusted.example`.
pub const DEMO_PRINT: &str = "4f0c8a5be2d97136a0b4c81f5e2d97036fa1b8c4d5e6073920174ab6c3d2e1f0";

const KB: u64 = 1024;
const MB: u64 = 1024 * KB;
const GB: u64 = 1024 * MB;
const DAY: i64 = 86_400;

/// One made-up server.
struct Box_ {
    server: RemoteServer,
    version: &'static str,
    api: &'static str,
    torrents: Vec<Arc<RemoteTorrent>>,
    categories: Vec<RemoteCategory>,
    limits: (u64, u64),
    alt: bool,
}

struct State {
    boxes: Vec<Box_>,
    last: Option<String>,
    open: Option<String>,
    /// How many were added, for their names and hashes.
    added: u32,
    now: i64,
}

pub struct DemoRemote {
    state: Mutex<State>,
    /// What the next calls answer instead (tests).
    pub failing: Mutex<Option<RemoteFault>>,
    /// How many times the list was asked for.
    pub refreshed: AtomicUsize,
    /// The acts in the order they came (tests).
    pub acts: Mutex<Vec<(Vec<String>, RemoteAct)>>,
    pub server_acts: Mutex<Vec<RemoteServerAct>>,
    pub added: Mutex<Vec<RemoteAdd>>,
    /// The next answer of the list never comes.
    pub silent: AtomicBool,
}

impl Default for DemoRemote {
    fn default() -> Self {
        let now = crate::clock::local().timestamp();
        let server = |id: &str, name: &str, url: &str| RemoteServer {
            id: id.into(),
            name: name.into(),
            url: url.into(),
            username: "admin".into(),
            auth: RemoteAuth::Password,
            has_secret: true,
            pinned: None,
        };
        Self {
            state: Mutex::new(State {
                boxes: vec![
                    Box_ {
                        server: server("demo-box", "Seedbox", "https://seedbox.example/qbittorrent/"),
                        version: "v5.3.1",
                        api: "2.17.0",
                        torrents: seedbox(now),
                        categories: vec![
                            category("linux", "/srv/torrents/linux"),
                            category("films", "/srv/torrents/films"),
                            category("books", ""),
                        ],
                        limits: (0, 20 * MB),
                        alt: false,
                    },
                    Box_ {
                        server: server("demo-nas", "NAS", "http://192.168.1.20:8080/"),
                        version: "v4.6.7",
                        api: "2.9.3",
                        torrents: nas(now),
                        categories: vec![category("backup", "/volume1/backup")],
                        limits: (0, 0),
                        alt: false,
                    },
                ],
                last: Some("demo-box".into()),
                open: None,
                added: 0,
                now,
            }),
            failing: Mutex::default(),
            refreshed: AtomicUsize::new(0),
            acts: Mutex::default(),
            server_acts: Mutex::default(),
            added: Mutex::default(),
            silent: AtomicBool::new(false),
        }
    }
}

fn category(name: &str, path: &str) -> RemoteCategory {
    RemoteCategory {
        name: name.into(),
        save_path: path.into(),
    }
}

/// A row of the made-up lists.
struct Row(
    &'static str,
    RemoteStatus,
    /// Share done, size, down and up a second.
    f64,
    u64,
    u64,
    u64,
    /// Ratio, days since it was added.
    f64,
    i64,
    /// Category, tags.
    &'static str,
    &'static [&'static str],
);

fn rows(list: Vec<Row>, now: i64, seed: u64, folder: &str) -> Vec<Arc<RemoteTorrent>> {
    list.into_iter()
        .enumerate()
        .map(|(i, r)| {
            let Row(name, status, progress, size, down, up, ratio, days, cat, tags) = r;
            let moving = down > 0 || up > 0;
            let left = (size as f64 * (1. - progress)) as u64;
            let n = i as u64;
            let hash = format!("{:08x}{:032x}", seed + n * 0x0101_0357, (seed + n) * 0x9e37_79b9);
            Arc::new(RemoteTorrent {
                magnet: format!("magnet:?xt=urn:btih:{hash}&dn={}", name.replace(' ', "+")),
                hash,
                name: name.into(),
                status,
                forced: false,
                progress,
                size,
                left,
                downloaded: size - left,
                uploaded: (size as f64 * ratio) as u64,
                down_speed: down,
                up_speed: up,
                down_limit: 0,
                up_limit: if i == 0 { 2 * MB } else { 0 },
                eta: left.checked_div(down),
                ratio,
                seeds: if down > 0 { 14 + n * 3 } else { 0 },
                seeds_all: 40 + n * 17,
                peers: if moving { 3 + n * 2 } else { 0 },
                peers_all: 9 + n * 5,
                added_on: now - days * DAY - i as i64 * 1_731,
                finished_on: (progress >= 1.).then_some(now - days * DAY + 5_400),
                queue: if progress < 1. { n + 1 } else { 0 },
                category: cat.into(),
                tags: tags.iter().map(|t| (*t).to_owned()).collect(),
                save_path: if cat.is_empty() { folder.into() } else { format!("{folder}/{cat}") },
                tracker: "udp://tracker.example:6969/announce".into(),
                error: match status {
                    RemoteStatus::Error => "No space left on device".into(),
                    _ => String::new(),
                },
                stop_reason: String::new(),
                // What qBittorrent tells of a limit: one seedbox film stands at it.
                max_ratio: (cat == "films").then_some(2.).filter(|_| ratio <= 2.),
                max_seeding_mins: None,
                seeding_secs: 0,
            })
        })
        .collect()
}

fn seedbox(now: i64) -> Vec<Arc<RemoteTorrent>> {
    use RemoteStatus::*;
    rows(
        vec![
            Row("debian-13.2.0-amd64-DVD-1.iso", Downloading, 0.62, 4 * GB, 6_400 * KB, 420 * KB, 0.18, 0, "linux", &["iso"]),
            Row("Sintel (2010) 4K", Downloading, 0.081, 11 * GB, 3_100 * KB, 96 * KB, 0.02, 0, "films", &[]),
            Row("OpenStreetMap — Europe extract", Metadata, 0., 0, 0, 0, 0., 0, "", &[]),
            Row("LibreOffice 26.2 for all systems", Queued, 0.34, 2 * GB, 0, 0, 0.01, 1, "", &["work"]),
            Row("Kdenlive lessons", Stalled, 0.71, 6 * GB, 0, 0, 0.11, 2, "", &["lessons"]),
            Row("Fedora-Workstation-Live-43.iso", Seeding, 1., 2 * GB + GB / 4, 0, 1_250 * KB, 2.41, 8, "linux", &["iso"]),
            Row("Big Buck Bunny (2008) 4K", Seeding, 1., 9 * GB, 0, 2_900 * KB, 6.8, 21, "films", &["keep"]),
            Row("archlinux-2026.12.01-x86_64.iso", Seeding, 1., GB + GB / 5, 0, 310 * KB, 14.02, 19, "linux", &["iso"]),
            Row("Project Gutenberg, the 2025 collection", Seeding, 1., 61 * GB, 0, 0, 1.12, 140, "books", &["keep"]),
            Row("Tears of Steel (2012)", Completed, 1., 7 * GB, 0, 0, 2., 45, "films", &[]),
            Row("Blender Studio open files", Stopped, 0.18, 38 * GB, 0, 0, 0., 12, "", &["work"]),
            Row("Photo archive 2019–2023", Error, 0.93, 182 * GB, 0, 0, 0.4, 33, "", &[]),
            Row("Field recordings, winter", Checking, 0.43, 5 * GB, 0, 0, 0.9, 60, "", &[]),
        ],
        now,
        0x1c7e_4a05,
        "/srv/torrents",
    )
}

fn nas(now: i64) -> Vec<Arc<RemoteTorrent>> {
    use RemoteStatus::*;
    rows(
        vec![
            Row("Ubuntu 26.04 Desktop amd64", Seeding, 1., 6 * GB, 0, 180 * KB, 3.3, 90, "", &[]),
            Row("Home backup, November", Completed, 1., 240 * GB, 0, 0, 0., 22, "backup", &[]),
            Row("Creative Commons music, vol. 12", Stopped, 0.5, GB, 0, 0, 0., 5, "", &[]),
        ],
        now,
        0x7a11_0c33,
        "/volume1/downloads",
    )
}

/// The certificate `untrusted.example` shows.
pub fn demo_cert(changed: bool) -> RemoteCert {
    let now = crate::clock::local().timestamp();
    RemoteCert {
        fingerprint: DEMO_PRINT.into(),
        trouble: CertTrouble::Unknown,
        subject: "nas.local".into(),
        issuer: "nas.local".into(),
        names: vec!["nas.local".into(), "192.168.1.20".into()],
        from: now - 200 * DAY,
        until: now + 1_600 * DAY,
        changed,
    }
}

impl State {
    fn at(&mut self, id: &str) -> Result<&mut Box_, RemoteFault> {
        if self.open.as_deref() != Some(id) {
            return Err(RemoteFault::NotConnected);
        }
        self.boxes
            .iter_mut()
            .find(|b| b.server.id == id)
            .ok_or(RemoteFault::NotConnected)
    }

    fn view(&mut self, id: &str) -> Result<RemoteView, RemoteFault> {
        let b = self.at(id)?;
        let sum = |f: fn(&RemoteTorrent) -> u64| b.torrents.iter().map(|t| f(t)).sum::<u64>();
        let mut tags: Vec<String> = b.torrents.iter().flat_map(|t| t.tags.clone()).collect();
        tags.sort();
        tags.dedup();
        Ok(RemoteView {
            server: b.server.clone(),
            version: b.version.into(),
            api: b.api.into(),
            can: RemoteCan { tags: true },
            transfer: RemoteTransfer {
                down_speed: sum(|t| t.down_speed),
                up_speed: sum(|t| t.up_speed),
                downloaded: 38 * GB,
                uploaded: 51 * GB,
                down_limit: b.limits.0,
                up_limit: b.limits.1,
                alt_limits: b.alt,
                queueing: true,
                all_time_down: Some(2_400 * GB),
                all_time_up: Some(3_900 * GB),
                free_space: Some(812 * GB),
                connection: "connected".into(),
                dht_nodes: 412,
                peers: Some(sum(|t| t.seeds + t.peers)),
                refresh_ms: Some(1_500),
            },
            torrents: b.torrents.clone(),
            categories: b.categories.clone(),
            tags,
        })
    }

    fn save(&mut self, edit: &RemoteEdit, pinned: Option<String>) -> Result<RemoteServer, RemoteFault> {
        let url = remote_url(&edit.url)?.to_string();
        let old = edit
            .id
            .as_ref()
            .and_then(|id| self.boxes.iter().position(|b| b.server.id == *id));
        let was = old.map(|i| self.boxes[i].server.clone()).unwrap_or_default();
        let same = was.url == url && was.username == edit.username && was.auth == edit.auth;
        let server = RemoteServer {
            id: if was.id.is_empty() { format!("demo-{}", self.boxes.len() + 1) } else { was.id.clone() },
            name: if edit.name.trim().is_empty() {
                remote_url(&url)?.host_str().unwrap_or_default().to_owned()
            } else {
                edit.name.trim().to_owned()
            },
            has_secret: edit.remember && (edit.secret.is_some() || (same && was.has_secret)),
            pinned: pinned.or(was.pinned.filter(|_| was.url == url)),
            url,
            username: edit.username.clone(),
            auth: edit.auth,
        };
        match old {
            Some(i) => self.boxes[i].server = server.clone(),
            None => self.boxes.push(Box_ {
                server: server.clone(),
                version: "v5.1.2",
                api: "2.11.4",
                torrents: Vec::new(),
                categories: Vec::new(),
                limits: (0, 0),
                alt: false,
            }),
        }
        Ok(server)
    }

    fn connect(&mut self, edit: RemoteEdit, accept: Option<String>) -> Result<RemoteConnected, RemoteFault> {
        let url = remote_url(&edit.url)?;
        let saved = self
            .boxes
            .iter()
            .find(|b| Some(&b.server.id) == edit.id.as_ref())
            .map(|b| b.server.clone())
            .unwrap_or_default();
        let known = saved.has_secret && saved.url == url.as_str() && saved.username == edit.username;
        match url.host_str().unwrap_or_default() {
            "untrusted.example" => {
                let agreed = accept.as_ref().or(saved.pinned.as_ref());
                if agreed.map(String::as_str) != Some(DEMO_PRINT) {
                    return Err(RemoteFault::Certificate(Box::new(demo_cert(agreed.is_some()))));
                }
            }
            "offline.example" => return Err(RemoteFault::Unreachable("connection refused".into())),
            "other.example" => return Err(RemoteFault::NotQbittorrent),
            "old.example" => return Err(RemoteFault::TooOld("v3.3.16".into())),
            "moved.example" => return Err(RemoteFault::Redirected("https://seedbox.example/".into())),
            _ => {}
        }
        match (&edit.secret, edit.auth) {
            (None, _) if known => {}
            (None, _) => return Err(RemoteFault::NoSecret),
            (Some(s), RemoteAuth::Key) if s != DEMO_KEY => return Err(RemoteFault::WrongKey),
            (Some(s), RemoteAuth::Password) if s != DEMO_PASSWORD || edit.username != "admin" => {
                return Err(RemoteFault::WrongLogin);
            }
            _ => {}
        }
        let server = self.save(&edit, accept)?;
        self.open = Some(server.id.clone());
        self.last = Some(server.id.clone());
        Ok(RemoteConnected {
            view: self.view(&server.id)?,
            unsaved: None,
        })
    }

    fn add(&mut self, id: &str, req: &RemoteAdd) -> Result<RemoteAdded, RemoteFault> {
        let mut names: Vec<String> = req
            .links
            .iter()
            .map(|l| {
                l.split("dn=")
                    .nth(1)
                    .and_then(|n| n.split('&').next())
                    .map(|n| n.replace('+', " "))
                    .unwrap_or_else(|| l.chars().take(40).collect())
            })
            .collect();
        names.extend(req.files.iter().map(|f| {
            f.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        }));
        if names.is_empty() {
            return Err(RemoteFault::NothingAdded);
        }
        let n = names.len() as u32;
        let now = self.now;
        for name in names {
            self.added += 1;
            let k = self.added;
            self.at(id)?.torrents.push(Arc::new(RemoteTorrent {
                hash: format!("{:040x}", 0xfeed_0000_u64 + u64::from(k)),
                name,
                status: if req.stopped { RemoteStatus::Stopped } else { RemoteStatus::Metadata },
                added_on: now + i64::from(k),
                category: req.category.clone().unwrap_or_default(),
                tags: req.tags.clone(),
                save_path: req.save_path.clone().unwrap_or_else(|| "/srv/torrents".into()),
                ..Default::default()
            }));
        }
        Ok(RemoteAdded { added: n, failed: 0 })
    }

    fn act(&mut self, id: &str, hashes: &[String], act: &RemoteAct) -> Result<(), RemoteFault> {
        let b = self.at(id)?;
        if let RemoteAct::Remove { .. } = act {
            b.torrents.retain(|t| !hashes.contains(&t.hash));
            return Ok(());
        }
        for t in b.torrents.iter_mut().filter(|t| hashes.contains(&t.hash)) {
            let t = Arc::make_mut(t);
            let done = t.progress >= 1.;
            match act {
                RemoteAct::Start | RemoteAct::Force(_) => {
                    t.status = if done { RemoteStatus::Seeding } else { RemoteStatus::Stalled };
                    t.forced = *act == RemoteAct::Force(true);
                }
                RemoteAct::Stop => {
                    t.status = if done { RemoteStatus::Completed } else { RemoteStatus::Stopped };
                    (t.down_speed, t.up_speed, t.eta) = (0, 0, None);
                }
                RemoteAct::Recheck => t.status = RemoteStatus::Checking,
                RemoteAct::Limits { down, up } => (t.down_limit, t.up_limit) = (*down, *up),
                RemoteAct::Category(c) => t.category = c.clone(),
                RemoteAct::Tags { add, remove } => {
                    t.tags.retain(|x| !remove.contains(x) && !add.contains(x));
                    t.tags.extend(add.iter().cloned());
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn details(&mut self, id: &str, hash: &str, tab: RemoteTab) -> Result<RemoteDetails, RemoteFault> {
        let now = self.now;
        let b = self.at(id)?;
        let t = b.torrents.iter().find(|t| t.hash == hash).ok_or(RemoteFault::Gone)?;
        Ok(match tab {
            RemoteTab::General => RemoteDetails::General(Box::new(RemoteProps {
                total_size: t.size,
                pieces: (t.size / (4 * MB)).max(1),
                piece_size: 4 * MB,
                pieces_have: (t.size as f64 * t.progress / (4 * MB) as f64) as u64,
                connections: t.seeds + t.peers,
                connections_limit: Some(100),
                wasted: 3 * MB,
                active: 3 * 86_400 + 5_000,
                seeding: if t.progress >= 1. { 2 * 86_400 } else { 0 },
                reannounce: (!t.status.stopped()).then_some(1_260),
                last_seen: Some(now - 600),
                created_on: Some(now - 40 * DAY),
                created_by: "mktorrent 1.1".into(),
                comment: "Made for the demo".into(),
                private: Some(false),
                save_path: t.save_path.clone(),
            })),
            RemoteTab::Files => {
                let file = |i: u32, name: &str, part: f64, done: f64, priority| RemoteFile {
                    index: i,
                    path: format!("{}/{name}", t.name),
                    size: (t.size as f64 * part) as u64,
                    progress: done,
                    priority,
                };
                RemoteDetails::Files(if t.size == 0 {
                    Vec::new()
                } else {
                    vec![
                        file(0, "disc/image.iso", 0.9, t.progress, RemotePriority::Normal),
                        file(1, "disc/extras.zip", 0.0998, t.progress * 0.9, RemotePriority::High),
                        file(2, "SHA256SUMS", 0.0001, 1., RemotePriority::Max),
                        file(3, "readme.txt", 0.0001, 0., RemotePriority::Skip),
                    ]
                })
            }
            RemoteTab::Trackers => {
                let own = |url: &str| RemoteTracker {
                    url: url.into(),
                    state: RemoteTrackerState::Working,
                    ..Default::default()
                };
                RemoteDetails::Trackers(vec![
                    own("DHT"),
                    own("PeX"),
                    RemoteTracker {
                        url: t.tracker.clone(),
                        tier: Some(0),
                        state: RemoteTrackerState::Working,
                        seeds: Some(t.seeds_all),
                        leeches: Some(t.peers_all),
                        peers: Some(50),
                        message: String::new(),
                    },
                    RemoteTracker {
                        url: "https://second.example/announce".into(),
                        tier: Some(1),
                        state: RemoteTrackerState::Failed,
                        message: "Connection timed out".into(),
                        ..Default::default()
                    },
                ])
            }
            RemoteTab::Peers => RemoteDetails::Peers(
                (0..(t.seeds + t.peers).min(9))
                    .map(|i| RemotePeer {
                        address: format!("203.0.113.{}:{}", 7 + i * 11, 51_413 + i),
                        client: ["qBittorrent/5.1.2", "Transmission 4.0.6", "BoltTorrent 2.5.0"][i as usize % 3].into(),
                        country: ["DE", "NL", "FI", "FR"][i as usize % 4].into(),
                        progress: if i % 3 == 0 { 1. } else { 0.2 * (i % 5) as f64 },
                        down_speed: t.down_speed / (i + 2),
                        up_speed: t.up_speed / (i + 3),
                        downloaded: 40 * MB * (i + 1),
                        uploaded: 7 * MB * i,
                        flags: "D X E P".into(),
                    })
                    .collect(),
            ),
        })
    }
}

impl DemoRemote {
    fn answer<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut State) -> Result<T, RemoteFault>,
    ) -> RemoteCall<T> {
        let failing = self.failing.lock().clone();
        let r = match failing {
            Some(e) => {
                let mut s = self.state.lock();
                if e.ends_session() {
                    s.open = None;
                }
                Err(e)
            }
            None => f(&mut self.state.lock()),
        };
        Box::pin(async move { r })
    }

    /// Fills the open server with `n` more torrents (tests of a long list).
    #[cfg(test)]
    pub fn fill(&self, n: usize) {
        let mut s = self.state.lock();
        let base = s.boxes[0].torrents[5].clone();
        s.boxes[0].torrents.extend((0..n).map(|i| {
            Arc::new(RemoteTorrent {
                hash: format!("{:040x}", 0xf111_0000_u64 + i as u64),
                name: format!("Filler {i:05}"),
                ..(*base).clone()
            })
        }));
    }

    /// The state of a torrent of the open server by its name (tests).
    #[cfg(test)]
    pub fn find(&self, name: &str) -> Option<Arc<RemoteTorrent>> {
        let s = self.state.lock();
        let b = s.boxes.iter().find(|b| Some(&b.server.id) == s.open.as_ref())?;
        b.torrents.iter().find(|t| t.name == name).cloned()
    }

    /// Every saved server as if the person had agreed to another certificate before.
    #[cfg(test)]
    pub fn pin(&self, print: &str) {
        for b in &mut self.state.lock().boxes {
            b.server.pinned = Some(print.to_owned());
        }
    }

    /// The saved servers.
    #[cfg(test)]
    pub fn saved(&self) -> Vec<RemoteServer> {
        self.state.lock().boxes.iter().map(|b| b.server.clone()).collect()
    }

    /// No saved servers, as on a first visit (tests, pictures).
    #[cfg(test)]
    pub fn empty(&self) {
        let mut s = self.state.lock();
        s.boxes.clear();
        (s.last, s.open) = (None, None);
    }
}

impl RemoteApi for DemoRemote {
    fn servers(&self) -> (Vec<RemoteServer>, Option<String>) {
        let s = self.state.lock();
        (s.boxes.iter().map(|b| b.server.clone()).collect(), s.last.clone())
    }

    fn connected(&self) -> Option<RemoteServer> {
        let s = self.state.lock();
        let open = s.open.as_ref()?;
        s.boxes.iter().find(|b| b.server.id == *open).map(|b| b.server.clone())
    }

    fn connect(&self, edit: RemoteEdit, accept: Option<String>) -> RemoteCall<RemoteConnected> {
        if edit.url.contains("slow.example") {
            return Box::pin(std::future::pending());
        }
        self.answer(|s| s.connect(edit, accept))
    }

    fn give_up(&self) {}

    fn disconnect(&self) -> RemoteCall<()> {
        self.state.lock().open = None;
        Box::pin(async { Ok(()) })
    }

    fn save(&self, edit: RemoteEdit) -> RemoteCall<RemoteServer> {
        self.answer(|s| s.save(&edit, None))
    }

    fn forget(&self, id: String) -> RemoteCall<()> {
        self.answer(|s| {
            s.boxes.retain(|b| b.server.id != id);
            for x in [&mut s.open, &mut s.last] {
                x.take_if(|x| *x == id);
            }
            Ok(())
        })
    }

    fn refresh(&self, id: String) -> RemoteCall<RemoteView> {
        self.refreshed.fetch_add(1, Ordering::SeqCst);
        if self.silent.swap(false, Ordering::SeqCst) {
            return Box::pin(std::future::pending());
        }
        self.answer(|s| {
            if s.at(&id)?.server.url.contains("asleep.example") {
                return Err(RemoteFault::Unreachable("connection refused".into()));
            }
            s.view(&id)
        })
    }

    fn details(&self, id: String, hash: String, tab: RemoteTab) -> RemoteCall<RemoteDetails> {
        self.answer(|s| s.details(&id, &hash, tab))
    }

    fn add(&self, id: String, req: RemoteAdd) -> RemoteCall<RemoteAdded> {
        self.added.lock().push(req.clone());
        self.answer(|s| s.add(&id, &req))
    }

    fn act(&self, id: String, hashes: Vec<String>, act: RemoteAct) -> RemoteCall<()> {
        self.acts.lock().push((hashes.clone(), act.clone()));
        self.answer(|s| s.act(&id, &hashes, &act))
    }

    fn server_act(&self, id: String, act: RemoteServerAct) -> RemoteCall<()> {
        self.server_acts.lock().push(act.clone());
        self.answer(|s| {
            let b = s.at(&id)?;
            match act {
                RemoteServerAct::Limits { down, up } => b.limits = (down, up),
                RemoteServerAct::AltLimits(on) => b.alt = on,
                RemoteServerAct::NewCategory(c) => b.categories.push(c),
            }
            Ok(())
        })
    }
}
