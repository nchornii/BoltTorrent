//! The demo engine's search plugins: a few made-up ones (one broken, one off), Python found,
//! searches whose results come in over a second or two, and one saved search tab.

use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use bolttorrent_services::{ARCHIVE, archive_on};

use crate::api::{
    IndexerError, PluginSearchPage, PluginSettings, PluginUpdated, PluginsView, PythonState,
    PythonStatus, SavedFilter, SavedTab, SearchPlugin, SearchResult, SearchSession,
};

const GB: f64 = 1024.0 * 1024.0 * 1024.0;

/// A source of a search: what it finds, and when.
pub struct Source {
    pub name: String,
    /// (when it shows, the result)
    pub hits: Vec<(Duration, SearchResult)>,
    pub done_at: Duration,
    /// It fails when it is done.
    pub error: Option<String>,
}

struct Job {
    started: Instant,
    sources: Vec<Source>,
    /// Stopped after so long: what came until then stays.
    stopped: Option<Duration>,
}

/// What the built-in source finds: no seeds are known there.
const ARCHIVE_RESULTS: [(&str, f64, u64); 7] = [
    ("Night of the Living Dead", 4.7, 5400),
    ("Night of the Living Dead (1968) restored", 58.0, 1200),
    ("Nosferatu (1922)", 1.4, 4800),
    ("Big Buck Bunny", 0.9, 6100),
    ("Sintel, the open movie of the Blender Foundation, with subtitles in 38 languages and the making of", 5.2, 5600),
    ("Ubuntu 4.10 Warty Warthog, the first release", 0.6, 7000),
    ("Charlie Chaplin: The Immigrant (1917)", 0.7, 6600),
];

/// The plugins it starts with.
pub const PLUGINS: [&str; 4] = ["openfilms", "linuxtracker", "publicdomain", "oldindex"];

pub struct DemoPlugins {
    pub settings: PluginSettings,
    pub session: SearchSession,
    plugins: Vec<SearchPlugin>,
    jobs: Vec<Job>,
}

fn plugin(id: &str, name: &str, version: &str, url: &str, cats: &[&str], on: bool) -> SearchPlugin {
    SearchPlugin {
        id: id.into(),
        name: name.into(),
        version: version.into(),
        url: url.into(),
        categories: cats.iter().map(|c| (*c).to_owned()).collect(),
        enabled: on,
        downloads: id == "openfilms",
        error: None,
    }
}

/// (plugin, title, GB, seeds, leechers, days ago)
const RESULTS: [(&str, &str, f64, u32, u32, u64); 11] = [
    (
        "linuxtracker",
        "ubuntu-24.04.1-desktop-amd64.iso",
        6.1,
        2140,
        37,
        96,
    ),
    (
        "linuxtracker",
        "ubuntu-24.10-live-server-amd64.iso",
        2.7,
        512,
        9,
        54,
    ),
    (
        "linuxtracker",
        "kubuntu-24.04.1-desktop-amd64.iso",
        4.2,
        188,
        4,
        95,
    ),
    (
        "linuxtracker",
        "Fedora-Workstation-Live-x86_64-43",
        2.4,
        1310,
        21,
        12,
    ),
    (
        "linuxtracker",
        "debian-12.9.0-amd64-netinst.iso",
        0.65,
        377,
        3,
        30,
    ),
    (
        "openfilms",
        "Ubuntu 24.04 LTS Desktop (a mirror of the university, with the release notes in Russian and English)",
        6.0,
        41,
        2,
        120,
    ),
    (
        "openfilms",
        "Big Buck Bunny (2008) 1080p",
        0.69,
        233,
        5,
        800,
    ),
    ("openfilms", "Sintel (2010) 4K", 4.4, 187, 6, 700),
    (
        "openfilms",
        "Night of the Living Dead (1968)",
        1.2,
        96,
        1,
        900,
    ),
    (
        "openfilms",
        "Blender Open Movies collection",
        64.0,
        22,
        8,
        400,
    ),
    ("openfilms", "Elephants Dream (2006) HD", 0.82, 54, 0, 1000),
];

impl DemoPlugins {
    pub fn new() -> Self {
        let now = crate::clock::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut me = Self {
            settings: PluginSettings {
                warned: true,
                ..Default::default()
            },
            session: SearchSession::default(),
            plugins: vec![
                plugin(
                    "openfilms",
                    "Open Films",
                    "1.4",
                    "https://openfilms.example",
                    &["all", "books", "movies", "music", "software"],
                    true,
                ),
                plugin(
                    "linuxtracker",
                    "LinuxTracker",
                    "2.1",
                    "https://linuxtracker.org",
                    &["all", "software"],
                    true,
                ),
                plugin(
                    "publicdomain",
                    "Public Domain Torrents",
                    "1.02",
                    "https://www.publicdomaintorrents.info",
                    &["all", "movies"],
                    false,
                ),
                SearchPlugin {
                    error: Some(
                        "AttributeError: type object 'oldindex' has no attribute 'supported_categories'"
                            .into(),
                    ),
                    ..plugin("oldindex", "", "0.9", "", &[], false)
                },
            ],
            jobs: Vec::new(),
        };
        // One tab kept from the last time, with its results.
        let results = me.matching("big buck bunny", "all", now);
        me.session = SearchSession {
            tabs: vec![SavedTab {
                query: "big buck bunny".into(),
                category: "all".into(),
                results,
                filter: SavedFilter::default(),
            }],
            current: 0,
            history: vec![
                "big buck bunny".into(),
                "sintel".into(),
                "debian netinst".into(),
            ],
        };
        me
    }

    pub fn view(&self) -> PluginsView {
        PluginsView {
            python: PythonStatus {
                state: PythonState::Ok,
                exe: Some(
                    "C:\\Users\\you\\AppData\\Local\\Programs\\Python\\Python313\\python.exe"
                        .into(),
                ),
                version: Some("3.13.1".into()),
                min: "3.9".into(),
            },
            plugins: self.plugins.clone(),
            settings: self.settings.clone(),
        }
    }

    pub fn set_enabled(&mut self, id: &str, on: bool) -> anyhow::Result<()> {
        let p = self
            .plugins
            .iter_mut()
            .find(|p| p.id == id)
            .context("no such plugin")?;
        p.enabled = on;
        Ok(())
    }

    pub fn install(&mut self, source: &str) -> anyhow::Result<SearchPlugin> {
        let s = source.trim().trim_matches('"');
        let file = s.rsplit(['/', '\\']).next().unwrap_or(s);
        let Some(id) = file.strip_suffix(".py").filter(|id| !id.is_empty()) else {
            bail!("Pick the plugin's .py file");
        };
        let mut name = id.replace('_', " ");
        if let Some(first) = name.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        let p = plugin(
            id,
            &name,
            "1.0",
            &format!("https://{id}.example"),
            &["all"],
            true,
        );
        self.plugins.retain(|x| x.id != id);
        self.plugins.push(p.clone());
        self.plugins.sort_by_key(|p| p.name.to_lowercase());
        self.settings.warned = true;
        Ok(p)
    }

    pub fn uninstall(&mut self, id: &str) -> anyhow::Result<()> {
        self.plugins.retain(|p| p.id != id);
        Ok(())
    }

    pub fn update(&mut self) -> Vec<PluginUpdated> {
        let Some(p) = self.plugins.iter_mut().find(|p| p.id == "linuxtracker") else {
            return Vec::new();
        };
        if p.version == "2.2" {
            return Vec::new();
        }
        let from = std::mem::replace(&mut p.version, "2.2".into());
        vec![PluginUpdated {
            id: p.id.clone(),
            from,
            to: "2.2".into(),
            error: None,
        }]
    }

    fn matching(&self, query: &str, category: &str, now: u64) -> Vec<SearchResult> {
        let words: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        RESULTS
            .iter()
            .filter(|(pid, title, ..)| {
                let p = self.plugins.iter().find(|p| p.id == *pid);
                p.is_some_and(|p| {
                    p.enabled && (category == "all" || p.categories.iter().any(|c| c == category))
                }) && words
                    .iter()
                    .all(|w| title.to_lowercase().contains(w.as_str()))
            })
            .map(|(pid, title, gb, seeds, leech, days)| {
                let p = self.plugins.iter().find(|p| p.id == *pid);
                let base = p.map_or("", |p| p.url.as_str());
                let slug = title.to_lowercase().replace([' ', '(', ')'], "");
                SearchResult {
                    title: (*title).into(),
                    size: Some((gb * GB) as u64),
                    seeders: Some(*seeds),
                    leechers: Some(*leech),
                    link: if *pid == "openfilms" {
                        format!("{base}/download/{slug}/{slug}_archive.torrent")
                    } else {
                        format!("magnet:?xt=urn:btih:{:040x}&dn={slug}", slug.len() * 7919)
                    },
                    indexer: p.map_or(*pid, |p| p.name.as_str()).to_owned(),
                    pub_unix: Some(now.saturating_sub(days * 86400)),
                    info_url: Some(format!("{base}/details/{slug}")),
                    plugin: Some((*pid).into()),
                    info_hash: None,
                }
            })
            .collect()
    }

    /// Searches with the plugins that are on, the built-in source when it is asked, and `more`
    /// (the indexers). «slow» in the query: one source never answers; «fail»: one fails.
    pub fn start(&mut self, query: &str, category: &str, more: Vec<Source>) -> u64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let words = |w: &&str| !["slow", "fail"].contains(w);
        let (slow, fail) = (query.contains("slow"), query.contains("fail"));
        let bare = query.split_whitespace().filter(words).collect::<Vec<_>>().join(" ");
        let others = !more.is_empty() || self.plugins.iter().any(|p| p.enabled && p.error.is_none());
        let mut sources = more;
        let found = self.matching(&bare, category, now);
        for p in self.plugins.iter().filter(|p| p.enabled) {
            if p.error.is_none() && category != "all" && !p.categories.iter().any(|c| c == category) {
                continue;
            }
            // LinuxTracker answers first, Open Films later.
            let base = if p.id == "linuxtracker" { 300 } else { 1100 };
            let mine = found.iter().filter(|r| r.plugin.as_deref() == Some(p.id.as_str()));
            let hits: Vec<(Duration, SearchResult)> = mine
                .enumerate()
                .map(|(i, r)| (Duration::from_millis(base + 120 * i as u64), r.clone()))
                .collect();
            let broken = p.error.as_ref().map(|e| format!("the plugin doesn't load ({e})"));
            sources.push(Source {
                name: p.display_name().to_owned(),
                done_at: match (broken.is_some(), hits.last()) {
                    (true, _) => Duration::ZERO,
                    (_, Some((at, _))) => *at + Duration::from_millis(150),
                    _ => Duration::from_millis(base + 400),
                },
                hits,
                error: broken,
            });
        }
        if archive_on(self.settings.archive, others) && category != "anime" {
            let hits = self.archive(&bare, now);
            sources.push(Source {
                name: ARCHIVE.into(),
                hits: hits.into_iter().map(|h| (Duration::from_millis(900), h)).collect(),
                done_at: Duration::from_millis(900),
                error: None,
            });
        }
        #[cfg(test)]
        if super::AT_ONCE.get() {
            for s in &mut sources {
                s.done_at = Duration::ZERO;
                s.hits.iter_mut().for_each(|h| h.0 = Duration::ZERO);
            }
        }
        if let Some(s) = sources.last_mut().filter(|_| slow) {
            s.done_at = Duration::from_secs(3600);
            s.hits.clear();
        }
        if let Some(s) = sources.first_mut().filter(|_| fail) {
            s.hits.clear();
            s.error = Some("could not connect to the server (connection refused)".into());
        }
        self.jobs.push(Job { started: Instant::now(), sources, stopped: None });
        self.jobs.len() as u64
    }

    fn archive(&self, query: &str, now: u64) -> Vec<SearchResult> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        ARCHIVE_RESULTS
            .iter()
            .filter(|(t, ..)| words.iter().all(|w| t.to_lowercase().contains(w.as_str())))
            .enumerate()
            .map(|(i, (title, gb, days))| SearchResult {
                title: (*title).into(),
                size: Some((gb * GB) as u64),
                seeders: None,
                leechers: None,
                link: format!("https://archive.org/download/item-{i}/item-{i}_archive.torrent"),
                indexer: ARCHIVE.into(),
                pub_unix: Some(now.saturating_sub(days * 86400)),
                info_url: Some(format!("https://archive.org/details/item-{i}")),
                plugin: None,
                info_hash: Some(format!("{:040x}", (title.len() + 77) * 104_729)),
            })
            .collect()
    }

    pub fn poll(&self, job: u64, from: usize) -> anyhow::Result<PluginSearchPage> {
        let j = self
            .jobs
            .get((job as usize).wrapping_sub(1))
            .context("no such search")?;
        let t = j.stopped.unwrap_or_else(|| j.started.elapsed());
        // In the order they came, so that a page goes on where the last one ended.
        let mut shown: Vec<&(Duration, SearchResult)> =
            j.sources.iter().flat_map(|s| &s.hits).filter(|(at, _)| *at <= t).collect();
        shown.sort_by_key(|(at, _)| *at);
        let done = |s: &&Source| s.done_at <= t;
        let waiting: Vec<String> = match j.stopped {
            Some(_) => Vec::new(),
            None => j.sources.iter().filter(|s| !done(s)).map(|s| s.name.clone()).collect(),
        };
        let failed = |s: &Source| Some(IndexerError { indexer: s.name.clone(), error: s.error.clone()? });
        let from = from.min(shown.len());
        Ok(PluginSearchPage {
            next: shown.len(),
            hits: shown[from..].iter().map(|(_, r)| r.clone()).collect(),
            running: waiting.len() as u32,
            errors: j.sources.iter().filter(done).filter_map(failed).collect(),
            waiting,
            asked: j.sources.len() as u32,
        })
    }

    pub fn stop(&mut self, job: u64) {
        if let Some(j) = self.jobs.get_mut((job as usize).wrapping_sub(1)) {
            j.stopped.get_or_insert(j.started.elapsed());
        }
    }

    pub fn download(&self, plugin: &str, url: &str) -> anyhow::Result<String> {
        if !self.plugins.iter().any(|p| p.id == plugin) {
            bail!("The plugin \"{plugin}\" isn't installed any more");
        }
        let name = url
            .rsplit('/')
            .next()
            .filter(|n| n.ends_with(".torrent"))
            .unwrap_or("result.torrent");
        Ok(format!(
            "C:\\Users\\you\\AppData\\Roaming\\bolttorrent\\search\\downloads\\{name}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_streams_and_stops() {
        let mut d = DemoPlugins::new();
        let job = d.start("ubuntu", "all", Vec::new());
        let first = d.poll(job, 0).unwrap();
        assert!(first.running > 0 && first.hits.is_empty());
        d.stop(job);
        let after = d.poll(job, 0).unwrap();
        assert_eq!(after.running, 0);
        // The broken plugin is enabled, so it says so; the disabled one doesn't search.
        let job = d.start("night", "movies", Vec::new());
        std::thread::sleep(Duration::from_millis(50));
        d.stop(job);
        assert!(
            d.poll(job, 0)
                .unwrap()
                .hits
                .iter()
                .all(|h| h.indexer != "Public Domain Torrents")
        );
        assert_eq!(d.session.tabs[0].results.len(), 1);
        assert_eq!(d.update().len(), 1);
        assert!(d.update().is_empty());
        assert_eq!(d.install("C:\\x\\my_site.py").unwrap().name, "My site");
        assert!(d.install("C:\\x\\notes.txt").is_err());
    }
}
