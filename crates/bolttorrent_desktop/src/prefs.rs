//! The window's own choices that outlive it, in
//! `%APPDATA%\bolttorrent\window.json`.
//!
//! The file is shared: the app's settings (crates/bolttorrent_services/src/state.rs: theme, download
//! folder, watch folders, local API, …) live in it too. Only the window's keys are
//! written here; every other key is kept as it is. The engine's own files next to it
//! (config.toml, seeds.json) are never touched.

use std::{collections::BTreeMap, path::PathBuf};

use serde_json::{Map, Value};

use crate::{
    api::{ChartSpan, EventKind, Kind, ThemePref},
    appearance::Appearance,
    i18n::Lang,
    layout::Layout,
};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Prefs {
    pub lang: Lang,
    pub theme: ThemePref,
    /// The window's look; `None` until the user picks one on the first start.
    pub look: Option<Look>,
    /// Theme presets, accent, fonts, sizes (ppearance.rs).
    pub appearance: Appearance,
    /// Panels, docks, columns, tiles (layout.rs).
    pub layout: Layout,
    pub mini: MiniPrefs,
    /// Where the main window was, as big as it was, and whether it was maximised.
    pub main: Option<MainPlacement>,
    /// Air's adapter has been up at least once here: from then on a missing adapter is «Нет
    /// адаптера», never «Адаптер не выбран» (`AppModel::adapter_chosen`).
    pub air_worked: bool,
    /// «Из qBittorrent можно перенести…» over the empty list was closed: it is not offered again.
    pub qb_declined: bool,
    /// The tab and the torrent open when the window was last used.
    pub last: LastOpen,
    /// Unset in older installations, which already remember the last folder.
    pub remember_download_folder: Option<bool>,
    /// Last manual destination shared by the two download dialogs.
    pub last_download: Option<LastDownload>,
    /// Where downloads were last sent to by hand, newest first (`model_folders.rs`).
    pub recent_folders: Vec<String>,
    /// «Создать .torrent» opens for a tracker (true) or for sharing by link; None until chosen.
    pub create_for_tracker: Option<bool>,
    /// The window was locked when BoltTorrent closed: it opens locked.
    pub locked: bool,
    /// Statistics were open when BoltTorrent restarted for an update: it opens on them, this once.
    pub reopen_stats: bool,
    /// Seeding through a VPN adapter (Air), a feature for those who publish torrents: shown
    /// or not, as the user chose; `None` until then (`AppModel::air_on`).
    pub air: Option<bool>,
    /// The troubles the user hid in «Что починить» (`views::fixes::Fix::mute`).
    pub hidden_fixes: Vec<String>,
    /// What the user cleared from the torrents' «Журнал», by info hash.
    pub journal_cleared: BTreeMap<String, JournalCleared>,
    /// The commands run last from the palette, the newest first (`views::palette`).
    pub palette_recent: Vec<String>,
    pub stats: StatsPrefs,
    /// How much time the speed charts show.
    pub charts: ChartPrefs,
}

/// What the user cleared from one torrent's «Журнал» (`views::details::journal`): every entry
/// up to `upto` («Очистить всё») and single entries after it. It holds for this life of the
/// torrent (`added`) and in its tab only: the window's Events, the charts, Health and the
/// statistics keep everything. What no longer hides anything goes at each change
/// (`AppModel::keep_journal_cleared`), so it stays a few lines per torrent.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct JournalCleared {
    pub added: u64,
    #[serde(default)]
    pub upto: Option<u64>,
    #[serde(default)]
    pub rows: Vec<JournalKey>,
}

/// An entry of a torrent's journal over restarts: its kind, its second, and how many older
/// entries of that kind share the second (two alike in one second stay two).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JournalKey(pub EventKind, pub u64, pub u32);

impl JournalCleared {
    pub fn hides(&self, key: &JournalKey) -> bool {
        self.upto.is_some_and(|upto| key.1 <= upto) || self.rows.contains(key)
    }

    /// Without the single entries that `upto` covers or the journal has no more (`there`).
    pub fn settle(&mut self, there: impl Fn(&JournalKey) -> bool) {
        let upto = self.upto;
        self.rows
            .retain(|k| upto.is_none_or(|upto| k.1 > upto) && there(k));
    }

    pub fn is_empty(&self) -> bool {
        self.upto.is_none() && self.rows.is_empty()
    }
}

/// Writes one value of window.json; the rest of it stays.
fn keep(path: &std::path::Path, key: &str, value: impl serde::Serialize) -> anyhow::Result<()> {
    bolttorrent_services::update_window_json(path, |m| {
        m.insert(key.into(), serde_json::json!(value));
    })
}

/// Keeps in window.json what was cleared from the torrents' journals (`Prefs::journal_cleared`).
pub fn save_journal_cleared(
    path: &std::path::Path,
    cleared: &BTreeMap<String, JournalCleared>,
) -> anyhow::Result<()> {
    keep(path, "journal_cleared", cleared)
}

/// Keeps in window.json which commands were run last from the palette.
pub fn save_palette_recent(path: &std::path::Path, keys: &[String]) -> anyhow::Result<()> {
    keep(path, "palette_recent", keys)
}

/// What Statistics tells of: everything, only what was sent, or only what was received.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Flow {
    #[default]
    All,
    Up,
    Down,
}

impl Flow {
    pub const ALL: [Flow; 3] = [Flow::All, Flow::Up, Flow::Down];

    pub fn parse(s: &str) -> Option<Flow> {
        match s {
            "all" => Some(Flow::All),
            "sent" => Some(Flow::Up),
            "received" => Some(Flow::Down),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Flow::All => "all",
            Flow::Up => "sent",
            Flow::Down => "received",
        }
    }

    /// Its part of what went up and what came down.
    pub fn of(self, up: u64, down: u64) -> u64 {
        match self {
            Flow::All => up.saturating_add(down),
            Flow::Up => up,
            Flow::Down => down,
        }
    }
}

/// How Statistics was last looked at, for the next start.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct StatsPrefs {
    pub flow: Flow,
    /// The period by its key ("30d"); `None` until one is picked: the page then takes the one
    /// its history fills.
    pub period: Option<String>,
    /// The award (its key) whose arrival the page has shown: the next one comes with its scene.
    pub award: Option<String>,
}

impl StatsPrefs {
    pub fn save_to(&self, path: &std::path::Path) -> anyhow::Result<()> {
        bolttorrent_services::update_window_json(path, |m| {
            m.insert("stats_flow".into(), self.flow.as_str().into());
            if let Some(period) = &self.period {
                m.insert("stats_period".into(), period.as_str().into());
            }
            if let Some(award) = &self.award {
                m.insert("stats_award".into(), award.as_str().into());
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ChartPrefs {
    /// Tablo's speed tile.
    pub tile: ChartSpan,
    /// Classic's speed tab; `None`: its five minutes.
    pub pane: Option<ChartSpan>,
    /// The graph at the foot of Classic's sidebar; `None`: its three minutes.
    pub side: Option<ChartSpan>,
    /// That tab speaks of all torrents together, not of the one picked.
    pub pane_all: bool,
}

impl ChartPrefs {
    pub fn save_to(self, path: &std::path::Path) -> anyhow::Result<()> {
        bolttorrent_services::update_window_json(path, |m| {
            m.insert("chart_span".into(), self.tile.key().into());
            m.insert(
                "speed_tab_span".into(),
                serde_json::json!(self.pane.map(ChartSpan::key)),
            );
            m.insert(
                "side_graph_span".into(),
                serde_json::json!(self.side.map(ChartSpan::key)),
            );
            m.insert("speed_tab_all".into(), self.pane_all.into());
        })
    }
}

/// A new default in Settings takes precedence over an older manual choice.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LastDownload {
    pub folder: String,
    pub default_dir: String,
}

impl LastDownload {
    pub fn save_to(&self, path: &std::path::Path) -> anyhow::Result<()> {
        bolttorrent_services::update_window_json(path, |m| {
            m.insert("last_download".into(), serde_json::json!(self));
        })
    }
}

/// Keeps in window.json the folders last chosen by hand (`Prefs::recent_folders`).
pub fn save_recent_folders(path: &std::path::Path, list: &[String]) -> anyhow::Result<()> {
    keep(path, "recent_folders", list)
}

/// Keeps in window.json which way «Создать .torrent» opens (`Prefs::create_for_tracker`).
pub fn save_create_way(path: &std::path::Path, for_tracker: bool) -> anyhow::Result<()> {
    keep(path, "create_for_tracker", for_tracker)
}

/// The network's tab and the torrent selected in it, for the next start
/// (`AppModel::note_open`). Files from before it was kept have neither key.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LastOpen {
    pub tab: Option<Kind>,
    /// Its info hash. It may be gone, or in the other tab, by the next start.
    pub torrent: Option<String>,
}

impl LastOpen {
    pub fn save_to(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let tab = self.tab.map(|k| match k {
            Kind::Air => "air",
            Kind::Intake => "intake",
        });
        bolttorrent_services::update_window_json(path, |m| {
            m.insert("last_tab".into(), serde_json::json!(tab));
            m.insert("last_torrent".into(), serde_json::json!(self.torrent));
        })
    }
}

/// Keeps in window.json whether seeding through a VPN shows (`Prefs::air`).
pub fn save_air(path: &std::path::Path, on: bool) -> anyhow::Result<()> {
    keep(path, "vpn_seeding", on)
}

/// Keeps in window.json the hidden troubles (`Prefs::hidden_fixes`).
pub fn save_hidden_fixes(path: &std::path::Path, hidden: &[String]) -> anyhow::Result<()> {
    keep(path, "hidden_troubles", hidden)
}

/// Keeps in window.json that the next start opens on Statistics (`Prefs::reopen_stats`).
pub fn save_reopen_stats(path: &std::path::Path, on: bool) -> anyhow::Result<()> {
    bolttorrent_services::update_window_json(path, |m| {
        if on {
            m.insert("reopen_stats".into(), true.into());
        } else {
            m.remove("reopen_stats");
        }
    })
}

/// Keeps in window.json whether the window is locked (`Prefs::locked`).
pub fn save_locked(path: &std::path::Path, locked: bool) -> anyhow::Result<()> {
    keep(path, "locked", locked)
}

/// Notes in window.json whether the offer to move from qBittorrent was declined
/// (`Prefs::qb_declined`).
pub fn save_qb_declined(path: &std::path::Path, declined: bool) -> anyhow::Result<()> {
    bolttorrent_services::update_window_json(path, |m| {
        if declined {
            m.insert("qb_declined".into(), true.into());
        } else {
            m.remove("qb_declined");
        }
    })
}

/// Notes in window.json that Air's adapter was up once (`Prefs::air_worked`).
pub fn save_air_worked(path: &std::path::Path) -> anyhow::Result<()> {
    keep(path, "air_worked", true)
}

/// The main window's place as GPUI gives it (`Window::window_bounds`: the size it has when not
/// maximised, in logical pixels) and takes it at open, with the display it was on.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MainPlacement {
    /// x, y, width, height.
    pub bounds: [f32; 4],
    pub maximized: bool,
    /// The display's id from Windows (`PlatformDisplay::uuid`); a display that is gone puts
    /// the window back in the middle of the main one.
    #[serde(default)]
    pub display: Option<String>,
}

impl MainPlacement {
    /// A size the window could have: not less than nothing, and not absurd.
    pub fn sane(&self) -> bool {
        let [x, y, w, h] = self.bounds;
        [x, y, w, h].iter().all(|v| v.is_finite())
            && (200. ..=20_000.).contains(&w)
            && (150. ..=20_000.).contains(&h)
    }

    pub fn save_to(&self, path: &std::path::Path) -> anyhow::Result<()> {
        bolttorrent_services::update_window_json(path, |m| {
            m.insert("main_window".into(), serde_json::json!(self));
        })
    }
}

/// The two looks of the main window, picked on the first start and in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Look {
    /// «Табло»: the tiles over the list and the inspector on the right.
    #[default]
    Tablo,
    /// «Классика»: a standard torrent client (toolbar, filters, table, details pane below).
    Classic,
}

impl Look {
    pub fn parse(s: &str) -> Option<Look> {
        match s {
            "tablo" => Some(Look::Tablo),
            "classic" => Some(Look::Classic),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Look::Tablo => "tablo",
            Look::Classic => "classic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MiniPrefs {
    pub open: bool,
    /// Physical screen coordinates, including negative origins on secondary monitors.
    pub position: Option<[i32; 2]>,
}

impl MiniPrefs {
    pub fn save_to(self, path: &std::path::Path) -> anyhow::Result<()> {
        bolttorrent_services::update_window_json(path, |m| {
            m.insert("mini_open".into(), self.open.into());
            m.insert("mini_position".into(), serde_json::json!(self.position));
        })
    }
}

pub fn path() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        return Some(bolttorrent_core::Config::default_dir().join("window.json"));
    }
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("bolttorrent").join("window.json"))
}

/// The language until one is chosen: the system's, if BoltTorrent speaks it well enough. English
/// where nobody is asked (the demo, the tests).
fn first_lang() -> Lang {
    #[cfg(all(windows, not(test)))]
    return Lang::of_system(bolttorrent_lang::windows_languages());
    #[cfg(all(target_os = "macos", not(test)))]
    return Lang::of_system(crate::sys::languages());
    #[allow(unreachable_code)]
    Lang::default()
}

/// A structured key; missing or unreadable reads as the default.
fn object_key<T: serde::de::DeserializeOwned + Default>(m: &Map<String, Value>, k: &str) -> T {
    m.get(k)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// The keys of a JSON object; anything else reads as none.
fn object(text: Option<&str>) -> Map<String, Value> {
    match text.and_then(|t| serde_json::from_str::<Value>(t).ok()) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

impl Prefs {
    pub(crate) fn from_json(text: &str) -> Prefs {
        let m = object(Some(text));
        let key = |k: &str| m.get(k).and_then(Value::as_str);
        let remember_download_folder = m.get("remember_download_folder").and_then(Value::as_bool);
        let one_list = m
            .get("layout")
            .and_then(|l| l.get("tabs")?.get("one_list"))
            .is_some();
        Prefs {
            lang: match key("lang") {
                Some(l) => Lang::parse(l).unwrap_or_default(),
                None => first_lang(),
            },
            theme: key("theme").and_then(ThemePref::parse).unwrap_or_default(),
            look: key("look").and_then(Look::parse),
            appearance: object_key(&m, "appearance"),
            layout: object_key(&m, "layout"),
            mini: MiniPrefs {
                open: m
                    .get("mini_open")
                    .and_then(Value::as_bool)
                    .unwrap_or_default(),
                position: m
                    .get("mini_position")
                    .and_then(|v| serde_json::from_value(v.clone()).ok()),
            },
            main: m
                .get("main_window")
                .and_then(|v| serde_json::from_value::<MainPlacement>(v.clone()).ok())
                .filter(MainPlacement::sane),
            air_worked: m
                .get("air_worked")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            qb_declined: m
                .get("qb_declined")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            remember_download_folder,
            last_download: if remember_download_folder == Some(false) {
                None
            } else {
                object_key(&m, "last_download")
            },
            recent_folders: if remember_download_folder == Some(false) {
                Vec::new()
            } else {
                let mut list: Vec<String> = object_key(&m, "recent_folders");
                list.retain(|f| !f.trim().is_empty());
                list.truncate(crate::model_folders::RECENT);
                list
            },
            last: LastOpen {
                // A file from before the one list kept the tab of the two: the one list opens
                // on the tiles of everything.
                tab: key("last_tab")
                    .filter(|_| one_list)
                    .and_then(Kind::parse),
                torrent: key("last_torrent")
                    .filter(|h| !h.is_empty())
                    .map(str::to_owned),
            },
            create_for_tracker: m.get("create_for_tracker").and_then(Value::as_bool),
            locked: m.get("locked").and_then(Value::as_bool).unwrap_or_default(),
            reopen_stats: m.get("reopen_stats").and_then(Value::as_bool).unwrap_or_default(),
            air: m.get("vpn_seeding").and_then(Value::as_bool),
            hidden_fixes: object_key(&m, "hidden_troubles"),
            journal_cleared: object_key(&m, "journal_cleared"),
            palette_recent: object_key(&m, "palette_recent"),
            stats: StatsPrefs {
                flow: key("stats_flow").and_then(Flow::parse).unwrap_or_default(),
                period: key("stats_period").map(str::to_owned),
                award: key("stats_award").map(str::to_owned),
            },
            charts: ChartPrefs {
                tile: key("chart_span")
                    .and_then(ChartSpan::parse)
                    .unwrap_or_default(),
                pane: key("speed_tab_span").and_then(ChartSpan::parse),
                side: key("side_graph_span").and_then(ChartSpan::parse),
                pane_all: m.get("speed_tab_all").and_then(Value::as_bool).unwrap_or_default(),
            },
        }
    }

    pub fn remembers_download_folder(&self) -> bool {
        self.remember_download_folder.unwrap_or(true)
    }

    /// Save both keys together. Only Undo supplies a folder when turning this back on. Off, the
    /// recent folders go too: nothing of where downloads went is kept.
    pub fn set_remember_download_folder(
        &mut self,
        enabled: bool,
        restore: Option<LastDownload>,
        path: Option<&std::path::Path>,
    ) -> anyhow::Result<()> {
        let last = restore.filter(|_| enabled);
        if let Some(path) = path {
            bolttorrent_services::update_window_json(path, |m| {
                m.insert("remember_download_folder".into(), enabled.into());
                if let Some(folder) = &last {
                    m.insert("last_download".into(), serde_json::json!(folder));
                } else {
                    m.remove("last_download");
                }
                if !enabled {
                    m.remove("recent_folders");
                }
            })?;
        }
        self.remember_download_folder = Some(enabled);
        self.last_download = last;
        if !enabled {
            self.recent_folders.clear();
        }
        Ok(())
    }

    /// Only manual additions can use a remembered folder. A removable drive may be gone:
    /// `there` says whether the folder was found (`AppModel::check_add_folder` looks off the
    /// window's thread).
    pub fn add_folder(
        &self,
        default_dir: &str,
        auto: bool,
        there: impl Fn(&str) -> bool,
    ) -> String {
        if !auto
            && self.remembers_download_folder()
            && let Some(last) = &self.last_download
            && last.default_dir == default_dir
            && there(&last.folder)
        {
            return last.folder.clone();
        }
        default_dir.to_owned()
    }

    /// Without what the window noted about the user's own torrents: the demo has others.
    pub fn forget_use(&mut self) {
        self.air_worked = false;
        self.last = LastOpen::default();
        self.last_download = None;
        self.recent_folders.clear();
        self.create_for_tracker = None;
        self.locked = false;
        self.reopen_stats = false;
        self.air = None;
        self.hidden_fixes.clear();
        self.journal_cleared.clear();
        self.palette_recent.clear();
        self.stats = StatsPrefs::default();
        self.charts = ChartPrefs::default();
    }

    /// The saved choices; the file is created with the defaults when it is missing.
    /// window.json as it is now; unlike `load_from`, a file that cannot be read is an error.
    pub fn read(path: Option<&std::path::Path>) -> anyhow::Result<Prefs> {
        let owned = path.map(PathBuf::from).or_else(self::path);
        let path = owned.ok_or_else(|| anyhow::anyhow!("APPDATA is not set"))?;
        Ok(Prefs::from_json(&std::fs::read_to_string(&path)?))
    }

    pub fn load_from(path: Option<&std::path::Path>) -> Prefs {
        let owned = path.map(PathBuf::from).or_else(self::path);
        let Some(path) = owned else {
            return Prefs::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => Prefs::from_json(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let p = Prefs { lang: first_lang(), ..Prefs::default() };
                if let Err(e) = p.save_to(Some(&path)) {
                    eprintln!("Could not create {}: {e:#}", path.display());
                }
                p
            }
            Err(e) => {
                eprintln!("Could not read {}: {e:#}", path.display());
                Prefs::default()
            }
        }
    }

    pub fn save_to(&self, path: Option<&std::path::Path>) -> anyhow::Result<()> {
        let owned = path
            .map(PathBuf::from)
            .or_else(self::path)
            .ok_or_else(|| anyhow::anyhow!("APPDATA is not set"))?;
        bolttorrent_services::update_window_json(&owned, |m| self.write_keys(m))
    }

    /// The window's own keys; the look only once it was picked.
    fn write_keys(&self, m: &mut Map<String, Value>) {
        m.insert("lang".into(), self.lang.as_str().into());
        m.insert("theme".into(), self.theme.as_str().into());
        if let Some(look) = self.look {
            m.insert("look".into(), look.as_str().into());
        }
        for (k, v) in [
            ("appearance", serde_json::to_value(&self.appearance)),
            ("layout", serde_json::to_value(&self.layout)),
        ] {
            if let Ok(v) = v {
                m.insert(k.into(), v);
            }
        }
    }

    #[cfg(test)]
    fn merged_into(&self, existing: Option<&str>) -> String {
        let mut m = object(existing);
        self.write_keys(&mut m);
        serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes_and_survives_junk() {
        let p = Prefs {
            lang: Lang::Ru,
            theme: ThemePref::Light,
            ..Prefs::default()
        };
        assert_eq!(Prefs::from_json(&p.merged_into(None)), p);
        assert_eq!(Prefs::from_json("not json"), Prefs::default());
        assert_eq!(
            Prefs::from_json(r#"{"lang":"de","theme":"dark"}"#),
            Prefs {
                lang: Lang::En,
                theme: ThemePref::Dark,
                ..Prefs::default()
            }
        );
    }

    #[test]
    fn keeps_the_app_settings_that_share_the_file() {
        let app = r#"{"theme":"system","download_dir":"D:\\Downloads","tray":true}"#;
        let p = Prefs {
            lang: Lang::Ru,
            theme: ThemePref::Dark,
            ..Prefs::default()
        };
        let v: Value = serde_json::from_str(&p.merged_into(Some(app))).unwrap();
        assert_eq!(v["download_dir"], "D:\\Downloads");
        assert_eq!(v["tray"], true);
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["lang"], "ru");
    }

    /// What was cleared from a torrent's journal comes back from window.json, hides what it
    /// says, keeps only single entries past «Очистить всё» that are still there, and is not the
    /// demo's.
    #[test]
    fn a_cleared_journal_is_kept_small_and_reset_for_the_demo() {
        let up = JournalKey(EventKind::Upload, 50, 0);
        let lost = JournalKey(EventKind::AdapterLost, 40, 1);
        let cleared = JournalCleared {
            added: 10,
            upto: Some(30),
            rows: vec![JournalKey(EventKind::Copies, 20, 0), up, lost],
        };
        let saved = serde_json::json!({ "journal_cleared": { "aa": &cleared } });
        let mut prefs = Prefs::from_json(&saved.to_string());
        let mut back = prefs.journal_cleared["aa"].clone();
        assert_eq!(back, cleared);
        assert!(back.hides(&JournalKey(EventKind::Added, 10, 0)));
        assert!(back.hides(&lost));
        assert!(!back.hides(&JournalKey(EventKind::AdapterLost, 40, 0)));
        assert!(!back.hides(&JournalKey(EventKind::Upload, 60, 0)));
        // The milestone is under «Очистить всё», the drop of the adapter has left the journal.
        back.settle(|k| *k != lost);
        assert_eq!(back.rows, [up]);
        assert!(!back.is_empty());
        prefs.forget_use();
        assert!(prefs.journal_cleared.is_empty());
    }

    #[test]
    fn the_look_is_unset_until_picked() {
        assert_eq!(Prefs::from_json(r#"{"theme":"dark"}"#).look, None);
        assert_eq!(Prefs::from_json(r#"{"look":"wide"}"#).look, None);
        let p = Prefs {
            look: Some(Look::Classic),
            ..Prefs::default()
        };
        assert_eq!(
            Prefs::from_json(&p.merged_into(None)).look,
            Some(Look::Classic)
        );
        let unset: Value = serde_json::from_str(&Prefs::default().merged_into(None)).unwrap();
        assert!(unset.get("look").is_none());
    }

    /// After an import the window reads its file again; one that is not there changes nothing, where
    /// a start would take the defaults and write them.
    #[test]
    fn reading_again_needs_the_file() {
        let dir = std::env::temp_dir().join(format!("sb-prefs-again-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("window.json");
        assert!(Prefs::read(Some(&path)).is_err() && !path.exists());
        std::fs::write(&path, r#"{"look":"classic","theme":"light"}"#).unwrap();
        let p = Prefs::read(Some(&path)).unwrap();
        assert_eq!((p.look, p.theme), (Some(Look::Classic), ThemePref::Light));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_the_main_window_place_and_drops_a_bad_one() {
        let p = Prefs::from_json(
            r#"{"main_window":{"bounds":[-1800,40,1240,860],"maximized":true,"display":"a-b"}}"#,
        );
        assert_eq!(
            p.main,
            Some(MainPlacement {
                bounds: [-1800., 40., 1240., 860.],
                maximized: true,
                display: Some("a-b".into()),
            })
        );
        assert_eq!(
            Prefs::from_json(r#"{"main_window":{"bounds":[0,0,10,10],"maximized":false}}"#).main,
            None
        );
        assert_eq!(Prefs::from_json(r#"{"main_window":[1,2]}"#).main, None);
    }

    #[test]
    fn the_last_download_survives_restart_without_changing_the_default() {
        let dir = std::env::temp_dir().join(format!("sb-last-download-{}", std::process::id()));
        let picked = dir.join("Selected folder");
        std::fs::create_dir_all(&picked).unwrap();
        let file = dir.join("window.json");
        std::fs::write(&file, r#"{"download_dir":"default","other":42}"#).unwrap();
        let last = LastDownload {
            folder: picked.display().to_string(),
            default_dir: "default".into(),
        };
        last.save_to(&file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let saved: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(saved["download_dir"], "default");
        assert_eq!(saved["other"], 42);
        let mut prefs = Prefs::from_json(&text);
        let there = |f: &str| std::path::Path::new(f).is_dir();
        assert_eq!(prefs.add_folder("default", false, there), last.folder);
        assert_eq!(prefs.add_folder("default", true, there), "default");
        assert_eq!(prefs.add_folder("new default", false, there), "new default");
        std::fs::remove_dir(&picked).unwrap();
        assert_eq!(prefs.add_folder("default", false, there), "default");
        prefs.forget_use();
        assert!(prefs.last_download.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn disabling_folder_memory_forgets_the_path_and_survives_restart() {
        let dir = std::env::temp_dir().join(format!("sb-remember-folder-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("window.json");
        let old =
            r#"{"download_dir":"base","last_download":{"folder":"other","default_dir":"base"}}"#;
        std::fs::write(&file, old).unwrap();
        let mut prefs = Prefs::from_json(old);
        assert!(Prefs::default().remembers_download_folder());
        assert!(prefs.remembers_download_folder());
        assert_eq!(prefs.add_folder("base", false, |_| true), "other");
        prefs
            .set_remember_download_folder(false, None, Some(&file))
            .unwrap();

        let text = std::fs::read_to_string(&file).unwrap();
        let saved: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(saved["download_dir"], "base");
        assert!(saved.get("last_download").is_none());
        let mut reloaded = Prefs::from_json(&text);
        assert!(!reloaded.remembers_download_folder());
        assert_eq!(
            reloaded.add_folder("base", false, |_| panic!("must not probe a path")),
            "base"
        );

        reloaded
            .set_remember_download_folder(true, None, Some(&file))
            .unwrap();
        let back = Prefs::load_from(Some(&file));
        assert!(back.remembers_download_folder());
        assert!(back.last_download.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_recent_folders_survive_a_restart_and_go_with_the_setting() {
        let dir = std::env::temp_dir().join(format!("sb-recent-folders-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("window.json");
        std::fs::write(&file, r#"{"download_dir":"base","kept":7}"#).unwrap();
        // An older file has none of them, and a spoilt one costs only itself.
        assert!(Prefs::load_from(Some(&file)).recent_folders.is_empty());
        assert!(Prefs::from_json(r#"{"recent_folders":"E:"}"#).recent_folders.is_empty());
        let list = ["films".to_owned(), "series".to_owned()];
        save_recent_folders(&file, &list).unwrap();
        let mut prefs = Prefs::load_from(Some(&file));
        assert_eq!(prefs.recent_folders, list);
        prefs.set_remember_download_folder(false, None, Some(&file)).unwrap();
        assert!(prefs.recent_folders.is_empty());
        let saved = object(Some(&std::fs::read_to_string(&file).unwrap()));
        assert!(!saved.contains_key("recent_folders") && saved["kept"] == 7);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_folder_setting_write_keeps_the_previous_choice() {
        let dir = std::env::temp_dir().join(format!("sb-remember-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("window.json");
        std::fs::write(&file, "broken").unwrap();
        let mut prefs =
            Prefs::from_json(r#"{"last_download":{"folder":"other","default_dir":"base"}}"#);
        assert!(
            prefs
                .set_remember_download_folder(false, None, Some(&file))
                .is_err()
        );
        assert!(prefs.remembers_download_folder());
        assert_eq!(prefs.add_folder("base", false, |_| true), "other");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "broken");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_or_invalid_folder_preferences_use_the_default() {
        for text in [
            "{}",
            r#"{"last_download":3}"#,
            r#"{"last_download":{"folder":""}}"#,
        ] {
            let prefs = Prefs::from_json(text);
            assert_eq!(prefs.add_folder("default", false, |_| true), "default");
        }
    }

    #[test]
    fn the_open_tab_and_torrent_are_kept_and_an_old_file_has_neither() {
        // A file from before they were kept, and two with junk in their place.
        for old in [
            r#"{"theme":"dark","look":"classic"}"#,
            r#"{"look":"classic","last_tab":"stats","last_torrent":7}"#,
            r#"{"look":"classic","last_tab":null,"last_torrent":""}"#,
        ] {
            let p = Prefs::from_json(old);
            assert_eq!(p.last, LastOpen::default(), "{old}");
            assert_eq!(p.look, Some(Look::Classic));
        }
        let dir = std::env::temp_dir().join(format!("sb-last-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("window.json");
        std::fs::write(
            &file,
            r#"{"lang":"ru","download_dir":"D:\\dl","layout":{"tabs":{"one_list":true}}}"#,
        )
        .unwrap();
        let last = LastOpen {
            tab: Some(Kind::Intake),
            torrent: Some("abc".into()),
        };
        last.save_to(&file).unwrap();
        save_air_worked(&file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let mut p = Prefs::from_json(&text);
        assert_eq!(p.last, last);
        assert!(p.air_worked);
        assert_eq!(p.lang, Lang::Ru, "the other keys stay");
        assert!(text.contains("download_dir"));
        save_locked(&file, true).unwrap();
        save_reopen_stats(&file, true).unwrap();
        assert!(Prefs::load_from(Some(&file)).reopen_stats);
        save_reopen_stats(&file, false).unwrap();
        assert!(!Prefs::load_from(Some(&file)).reopen_stats);
        p = Prefs::from_json(&std::fs::read_to_string(&file).unwrap());
        assert!(p.locked && p.last == last);
        assert_eq!(p.air, None);
        save_air(&file, true).unwrap();
        let on = Prefs::from_json(&std::fs::read_to_string(&file).unwrap());
        assert_eq!(on.air, Some(true));
        let declined = || Prefs::from_json(&std::fs::read_to_string(&file).unwrap()).qb_declined;
        assert!(!declined());
        save_qb_declined(&file, true).unwrap();
        assert!(declined(), "the offer of qBittorrent stays closed after a restart");
        save_qb_declined(&file, false).unwrap();
        assert!(!declined());
        p.forget_use();
        assert!(!p.locked, "the demo is never locked by the user's lock");
        assert!(!p.air_worked && p.last == LastOpen::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn how_statistics_was_looked_at_is_kept_and_junk_reads_as_everything() {
        assert_eq!(Prefs::from_json(r#"{"theme":"dark"}"#).stats, StatsPrefs::default());
        let odd = Prefs::from_json(r#"{"stats_flow":"sideways","stats_period":7}"#);
        assert_eq!(odd.stats, StatsPrefs::default());
        let dir = std::env::temp_dir().join(format!("sb-stats-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("window.json");
        std::fs::write(&file, r#"{"download_dir":"D:\\dl"}"#).unwrap();
        for flow in Flow::ALL {
            let stats = StatsPrefs {
                flow,
                period: Some("7d".into()),
                award: Some("ratio_5".into()),
            };
            stats.save_to(&file).unwrap();
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(text.contains("download_dir"));
            let mut p = Prefs::from_json(&text);
            assert_eq!(p.stats, stats);
            p.forget_use();
            assert_eq!(p.stats, StatsPrefs::default());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_mini_state_and_ignores_invalid_coordinates() {
        assert_eq!(
            Prefs::from_json(r#"{"mini_open":true,"mini_position":[-420,72]}"#).mini,
            MiniPrefs {
                open: true,
                position: Some([-420, 72])
            },
        );
        assert_eq!(
            Prefs::from_json(r#"{"mini_open":"true","mini_position":[42]}"#).mini,
            MiniPrefs::default(),
        );
    }
}
