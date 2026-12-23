//! Taking over the torrents of a qBittorrent installed on this computer: its list is read from
//! `%LOCALAPPDATA%\qBittorrent\BT_backup`, on macOS from its folder in Application Support
//! (`bolttorrent_core::qb_import`), and each torrent is
//! added to Intake where its files are. qBittorrent must be closed: it writes its list on quit,
//! and two programs must not share one file. Nothing of its is changed, so it can go on with
//! the same list later.

use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use anyhow::{Context, Result, ensure};
use bolttorrent_core::{
    Category, Source,
    qb_import::{self, Found, GlobalLimits},
};
use parking_lot::Mutex;
use serde_json::{Map, Value};

use crate::{Services, state::AppState};

/// What there is to take over.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QbLook {
    /// Torrents in qBittorrent's list; 0 without a list.
    pub total: usize,
    /// Of them, not in BoltTorrent's list yet.
    pub fresh: usize,
    /// qBittorrent is open: the import waits for it to be closed.
    pub open: bool,
    /// Its list is in a database (an experimental option there), which is not read.
    pub database: bool,
    /// The network adapter qBittorrent was bound to ("Network interface" in its Advanced
    /// options): a VPN, usually. Intake may go another way.
    pub bound: Option<String>,
}

/// How the import went.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QbImported {
    pub added: usize,
    /// Of them, stopped because their files are not where qBittorrent left them.
    pub lost: Vec<QbLost>,
    /// In BoltTorrent's list before.
    pub already: usize,
    /// Name and reason of the ones left out.
    pub failed: Vec<(String, String)>,
    /// Categories the import made whose action removed torrents (with or without their files)
    /// in qBittorrent: here they stop them. Only categories of torrents brought over.
    pub stopped_category_removals: BTreeSet<String>,
    /// Categories the import made whose folder for incomplete downloads could not come over
    /// (relative to qBittorrent's own, while BoltTorrent has none): they follow the global one.
    pub skipped_category_download_paths: BTreeSet<String>,
    /// Torrents qBittorrent managed automatically that stay in manual mode here: their category
    /// folder here is not where their files are, and automatic mode would move them.
    pub kept_manual: usize,
}

/// A torrent brought over stopped because its files are not where qBittorrent had them: the
/// window offers to point it at the folder they are in ("Use existing folder…").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QbLost {
    pub info_hash: String,
    pub name: String,
    /// Where qBittorrent had its files.
    pub folder: PathBuf,
    /// The one folder beside that one holding all its files with their sizes (renamed by
    /// hand, maybe). Only offered: it is read and checked before it is taken.
    pub beside: Option<PathBuf>,
}

/// Where qBittorrent keeps its things.
#[derive(Debug, Clone)]
struct Places {
    /// `%LOCALAPPDATA%\qBittorrent`, `~/.local/share/qBittorrent`: `BT_backup`, `torrents.db`.
    data: PathBuf,
    /// `%APPDATA%\qBittorrent`, `~/.config/qBittorrent`: `qBittorrent.ini`, `categories.json`.
    config: PathBuf,
}

impl Places {
    #[cfg(target_os = "linux")]
    fn of_user() -> Option<Self> {
        let var = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        Some(Self::of_linux(&std::env::home_dir()?, var("XDG_DATA_HOME"), var("XDG_CONFIG_HOME")))
    }

    /// Of a package and of Flatpak, the list saved last when there are both.
    #[cfg(target_os = "linux")]
    fn of_linux(home: &Path, data: Option<PathBuf>, config: Option<PathBuf>) -> Self {
        let data = data.unwrap_or_else(|| home.join(".local/share"));
        let config = config.unwrap_or_else(|| home.join(".config"));
        let flatpak = home.join(".var/app/org.qbittorrent.qBittorrent");
        let places = |data: PathBuf, config: PathBuf| Self {
            data: data.join("qBittorrent"),
            config: config.join("qBittorrent"),
        };
        let own = places(data.clone(), config.clone());
        let saved = |p: &Self| {
            let at = |path: PathBuf| path.metadata().and_then(|m| m.modified()).ok();
            at(p.backup()).max(at(p.data.join("torrents.db")))
        };
        [
            // Before 4.2 its list was here.
            places(data.join("data"), config),
            places(flatpak.join("data"), flatpak.join("config")),
        ]
        .into_iter()
        .filter(|p| saved(p).is_some())
        .fold(own, |best, p| if saved(&p) > saved(&best) { p } else { best })
    }

    #[cfg(target_os = "macos")]
    fn of_user() -> Option<Self> {
        let home = std::env::home_dir()?;
        Some(Self {
            data: home.join("Library/Application Support/qBittorrent"),
            config: home.join(".config/qBittorrent"),
        })
    }

    #[cfg(windows)]
    fn of_user() -> Option<Self> {
        let dir = |var: &str| Some(PathBuf::from(std::env::var_os(var)?).join("qBittorrent"));
        Some(Self {
            data: dir("LOCALAPPDATA")?,
            config: dir("APPDATA")?,
        })
    }

    fn backup(&self) -> PathBuf {
        self.data.join("BT_backup")
    }

    fn look(&self, have: &HashSet<String>, open: bool) -> QbLook {
        let hashes = qb_import::list(&self.backup()).unwrap_or_default();
        QbLook {
            total: hashes.len(),
            fresh: hashes.iter().filter(|h| !have.contains(*h)).count(),
            open,
            database: hashes.is_empty() && self.data.join("torrents.db").is_file(),
            bound: bound(&self.ini()),
        }
    }

    /// The text of `qBittorrent.ini`; empty without one.
    fn ini(&self) -> String {
        let name = if cfg!(target_os = "linux") { "qBittorrent.conf" } else { "qBittorrent.ini" };
        std::fs::read(self.config.join(name))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    }

    /// Read once for the whole queue, including categories shared by thousands of torrents.
    fn categories(&self) -> Map<String, Value> {
        std::fs::read(self.config.join("categories.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
}

fn category_options<'a>(all: &'a Map<String, Value>, name: &str) -> Option<(&'a String, &'a Value)> {
    all.get_key_value(name)
        .or_else(|| all.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)))
}

impl QbImported {
    /// What of a category the import made could not come over as it was, once per category.
    fn note_category(&mut self, name: &str, made: &qb_import::QbCategory) {
        if made.removal_stopped && self.stopped_category_removals.insert(name.to_owned()) {
            tracing::warn!(
                "Import from qBittorrent: category {name:?} removed torrents at their share limits; here it stops them"
            );
        }
        if made.download_path_lost && self.skipped_category_download_paths.insert(name.to_owned())
        {
            tracing::warn!(
                "Import from qBittorrent: the folder for incomplete downloads of category {name:?} was not imported"
            );
        }
    }
}

/// The adapter qBittorrent was bound to: its name, else its id. None: any.
fn bound(ini: &str) -> Option<String> {
    let value = |key: &str| {
        ini.lines()
            .filter_map(|l| l.trim().split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().trim_matches('"').to_owned())
            .filter(|v| !v.is_empty())
    };
    let id = value("Session\\Interface")?;
    Some(value("Session\\InterfaceName").unwrap_or(id))
}

/// Torrents done and all of them, while an import runs.
fn running() -> &'static Mutex<Option<(usize, usize)>> {
    static RUNNING: OnceLock<Mutex<Option<(usize, usize)>>> = OnceLock::new();
    RUNNING.get_or_init(Mutex::default)
}

/// Says that no import runs, however this one ended.
struct Done;

impl Drop for Done {
    fn drop(&mut self) {
        *running().lock() = None;
    }
}

impl Services {
    /// Looks at qBittorrent's list. Reads only names, so it is quick.
    pub async fn qb_look(&self) -> Result<QbLook> {
        let Some(places) = Places::of_user() else {
            return Ok(QbLook::default());
        };
        let have = listed(&self.state);
        Ok(tokio::task::spawn_blocking(move || places.look(&have, is_open())).await?)
    }

    /// Torrents done and all of them, while an import runs.
    pub fn qb_progress(&self) -> Option<(usize, usize)> {
        *running().lock()
    }

    /// Takes over every torrent of qBittorrent's that is not here yet, in the order of its
    /// queue. `stopped` adds them all stopped.
    pub async fn qb_import(&self, stopped: bool) -> Result<QbImported> {
        let places = Places::of_user().context("There is no qBittorrent on this computer")?;
        ensure!(
            !is_open(),
            "qBittorrent is open. Close it first: it saves its list when it quits"
        );
        import(&self.state, places, stopped).await
    }
}

/// The hashes in BoltTorrent's list.
fn listed(state: &AppState) -> HashSet<String> {
    let snap = state.engine.snapshot();
    snap.torrents.iter().map(|t| t.info_hash.clone()).collect()
}

async fn import(state: &Arc<AppState>, places: Places, stopped: bool) -> Result<QbImported> {
    let _done = {
        let mut running = running().lock();
        ensure!(running.is_none(), "The import is already running");
        *running = Some((0, 0));
        Done
    };
    let backup = places.backup();
    let hashes = qb_import::list(&backup)
        .with_context(|| format!("Could not read {}", backup.display()))?;
    ensure!(!hashes.is_empty(), "qBittorrent's list is empty");
    let limits = GlobalLimits::from_ini(&places.ini());
    let categories = places.categories();
    let have = listed(state);
    let mut out = QbImported::default();
    let todo: Vec<String> = hashes.into_iter().filter(|h| !have.contains(h)).collect();
    tracing::info!("Import from qBittorrent: {} torrent(s)", todo.len());
    for (i, hash) in todo.iter().enumerate() {
        *running().lock() = Some((i, todo.len()));
        let (from, name) = (backup.clone(), hash.clone());
        // On the disk: whether its files are there, and if not, a folder beside that holds them.
        let found = tokio::task::spawn_blocking(move || {
            qb_import::read(&from, &name, limits).map(|found| {
                let lost = found.files_lost().then(|| found.beside());
                (found, lost)
            })
        })
        .await?;
        let (name, result) = match found {
            Ok((found, lost)) => {
                let name = found.name.clone();
                let options = found
                    .category
                    .as_deref()
                    .and_then(|n| category_options(&categories, n))
                    .map(|(_, one)| one);
                let result = add(state, options, found, lost, stopped).await;
                if let Ok(one) = &result {
                    if let Some((name, made)) = &one.made {
                        out.note_category(name, made);
                    }
                    out.kept_manual += usize::from(one.kept_manual);
                }
                (name, result.map(|one| one.added))
            }
            Err(e) => (hash.clone(), Err(e)),
        };
        match result {
            Ok(Added::New) => out.added += 1,
            Ok(Added::WithoutFiles(lost)) => {
                out.added += 1;
                out.lost.push(lost);
            }
            Ok(Added::Already) => out.already += 1,
            Err(e) => {
                tracing::warn!("Import from qBittorrent: \"{name}\" left out: {e:#}");
                out.failed.push((name, format!("{e:#}")));
            }
        }
    }
    tracing::info!(
        "Import from qBittorrent: {} added, {} already in the list, {} left out",
        out.added,
        out.already,
        out.failed.len()
    );
    Ok(out)
}

enum Added {
    New,
    WithoutFiles(QbLost),
    Already,
}

/// One torrent brought over.
struct AddedOne {
    added: Added,
    /// The category the import made for it, by its name here, and what of it did not come over.
    made: Option<(String, qb_import::QbCategory)>,
    /// qBittorrent managed it automatically; here it stays in manual mode.
    kept_manual: bool,
}

/// `lost`: its files are not where qBittorrent had them, with the folder beside that holds
/// them when there is one. `options`: its category in qBittorrent's `categories.json`.
async fn add(
    state: &Arc<AppState>,
    options: Option<&Value>,
    mut found: Found,
    lost: Option<Option<PathBuf>>,
    stopped: bool,
) -> Result<AddedOne> {
    let mut one = AddedOne {
        added: Added::Already,
        made: None,
        kept_manual: false,
    };
    // qBittorrent files a hybrid torrent under its other hash, so its name alone does not say.
    if listed(state).contains(&found.info_hash) {
        return Ok(one);
    }
    let lost = lost.map(|beside| QbLost {
        info_hash: found.info_hash.clone(),
        name: found.name.clone(),
        folder: found.content().to_owned(),
        beside,
    });
    let mut here = None;
    if let Some(name) = found.category.clone() {
        let (name, made) = category(state, &name, options).await?;
        one.made = made.map(|m| (name.clone(), m));
        // Its "Default" limits follow the category as it is here (made now, or there before).
        let settings = state.engine.snapshot().settings.clone();
        if let Some(c) = settings.categories.iter().find(|c| c.name == name) {
            found.follow_category(&c.rules.share);
        }
        here = Some(name);
    }
    // Automatic mode only where it leaves the files where they are: their category's folder
    // here (or the download folder) is the one qBittorrent had them in.
    if found.auto_tmm {
        let settings = state.engine.snapshot().settings.clone();
        let auto = match &here {
            Some(c) => bolttorrent_core::adding::category_folder(
                &settings.categories,
                c,
                settings.adding.save_path.as_deref(),
            ),
            None => settings.adding.save_path.clone(),
        };
        let same = auto.is_some_and(|a| bolttorrent_core::adding::same_folder(&a, &found.request.folder));
        if same && lost.is_none() {
            found.request.opts.auto_tmm = Some(true);
        } else {
            one.kept_manual = true;
            tracing::info!(
                "Import from qBittorrent: \"{}\" was in automatic mode there; it stays in manual mode \
                 in {}, since its category's folder here is another one",
                found.name,
                found.request.folder.display()
            );
        }
    }
    let mut request = found.request;
    if let Some(name) = here {
        request.opts.category = Some(name);
    }
    request.start_paused |= stopped || lost.is_some();
    if let Some(lost) = &lost {
        // What qBittorrent had is not there: nothing of it is taken as checked.
        request.opts.skip_check = false;
        if let Some(carried) = request.opts.carried.as_deref_mut() {
            carried.have = None;
        }
        let beside = match &lost.beside {
            Some(dir) => format!("; {} holds files of the same names and sizes", dir.display()),
            None => String::new(),
        };
        tracing::warn!(
            "Import from qBittorrent: the files of \"{}\" are not in {}, so it is added \
             stopped{beside}",
            found.name,
            lost.folder.display(),
        );
    }
    // The engine reads a .torrent from a file and keeps its own copy of it.
    let file = Temp(
        state
            .engine
            .data_dir()
            .join(format!("import-{}.torrent", found.info_hash)),
    );
    tokio::fs::write(&file.0, &found.torrent)
        .await
        .with_context(|| format!("Could not save {}", file.0.display()))?;
    request.source = Source::File(file.0.clone());
    state.engine.add_request(request).await?;
    one.added = lost.map_or(Added::New, Added::WithoutFiles);
    Ok(one)
}

/// A file removed when it is not needed any more.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The category of that name here (names that differ only in capital letters are one category
/// in BoltTorrent); made when there is none, with its folder, its folder for incomplete
/// downloads and its share limits from qBittorrent's `categories.json` (`options`). One that
/// is here already keeps what it has. Returns its name, and what was made.
async fn category(
    state: &Arc<AppState>,
    name: &str,
    options: Option<&Value>,
) -> Result<(String, Option<qb_import::QbCategory>)> {
    let name = name.trim();
    let settings = state.engine.snapshot().settings.clone();
    let mut all = settings.categories.clone();
    if let Some(here) = all.iter().find(|c| c.name.eq_ignore_ascii_case(name)) {
        return Ok((here.name.clone(), None));
    }
    let made = options
        .map(|one| qb_import::category(name, one, settings.incomplete_folder.as_deref()))
        .unwrap_or_default();
    all.push(Category { rules: made.rules.clone(), ..Category::new(name, made.folder.clone()) });
    state.engine.set_categories(all).await?;
    Ok((name.to_owned(), Some(made)))
}

/// qBittorrent runs on this computer.
#[cfg(windows)]
fn is_open() -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    };
    // SAFETY: the snapshot handle is checked and closed; the entry is a plain struct whose size
    // is set as the API asks.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut more = Process32FirstW(snap, &mut e);
        while more != 0 && !found {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            found = is_qbittorrent(&String::from_utf16_lossy(&e.szExeFile[..len]));
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        found
    }
}

/// The user's own processes, by name only.
#[cfg(target_os = "linux")]
fn is_open() -> bool {
    use std::os::unix::fs::MetadataExt as _;
    // SAFETY: always succeeds.
    let user = unsafe { libc::getuid() };
    std::fs::read_dir("/proc").is_ok_and(|all| {
        all.filter_map(|p| Some(p.ok()?.path()))
            .filter(|p| p.metadata().is_ok_and(|m| m.uid() == user))
            .filter_map(|p| std::fs::read_to_string(p.join("comm")).ok())
            .any(|name| is_qbittorrent(name.trim()))
    })
}

#[cfg(target_os = "macos")]
fn is_open() -> bool {
    // The programs of this user, by name only.
    std::process::Command::new("/bin/ps")
        .args(["-x", "-c", "-o", "comm="])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| is_qbittorrent(l.trim())))
}

fn is_qbittorrent(exe: &str) -> bool {
    Path::new(exe)
        .file_stem()
        .is_some_and(|s| s.to_string_lossy().to_ascii_lowercase().starts_with("qbittorrent"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bolttorrent_core::{Config, Engine, Kind, LimitChoice, PauseReason, SystemProbe};

    /// One import runs at a time in the whole program, so do the tests of it.
    static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    fn text(s: &str) -> String {
        format!("{}:{s}", s.len())
    }

    /// A finished one-file torrent of qBittorrent's with its single piece packed MSB first.
    fn put(places: &Places, name: &str, save_path: &Path, category: &str) -> String {
        let info = format!(
            "d6:lengthi5e4:name{}12:piece lengthi16384e6:pieces20:{}e",
            text(name),
            "x".repeat(20)
        );
        let torrent = format!("d4:info{info}e");
        let hash = bolttorrent_core::qb_import::info_hash(torrent.as_bytes()).unwrap();
        let mut resume = b"d10:added_timei1700000000e12:auto_managedi1e14:completed_timei1700000100e\
            12:file-versioni2e6:pausedi0e6:pieces1:\x80".to_vec();
        let rest = format!(
            "12:qBt-category{}9:save_path{}14:total_uploadedi9e8:trackersll{}eee",
            text(category),
            text(&save_path.display().to_string().replace('\\', "/")),
            text("http://tracker.test/announce"),
        );
        resume.extend(rest.as_bytes());
        let backup = places.backup();
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(backup.join(format!("{hash}.torrent")), torrent).unwrap();
        std::fs::write(backup.join(format!("{hash}.fastresume")), resume).unwrap();
        hash
    }

    /// Only what did not come over is said: limits, actions and folders that did are quiet.
    #[test]
    fn only_what_a_category_lost_is_reported() {
        let mut done = QbImported::default();
        let made = |one: Value| qb_import::category("x", &one, None);
        for one in [
            serde_json::json!({"save_path": "Films"}),
            serde_json::json!({"ratio_limit": 3.0, "share_limit_action": "EnableSuperSeeding",
                               "share_limits_mode": "MatchAll", "download_path": false}),
            serde_json::json!({"ratio_limit": "three", "seeding_time_limit": -5,
                               "share_limit_action": "Unknown", "download_path": {}}),
        ] {
            done.note_category("Quiet", &made(one));
        }
        assert!(done.stopped_category_removals.is_empty());
        assert!(done.skipped_category_download_paths.is_empty());
        for action in ["Remove", "RemoveWithContent"] {
            done.note_category("Films", &made(serde_json::json!({"share_limit_action": action})));
            assert!(done.stopped_category_removals.remove("Films"), "{action}");
        }
        for path in [Value::Bool(true), Value::String("Temp".into())] {
            done.note_category("Shows", &made(serde_json::json!({"download_path": path})));
            assert!(done.skipped_category_download_paths.remove("Shows"));
        }
        assert!(done.stopped_category_removals.is_empty());
    }

    #[tokio::test]
    async fn the_list_of_qbittorrent_comes_over_once_and_stays_there() {
        let _one = ONE_AT_A_TIME.lock().await;
        let tmp = tempfile::tempdir().unwrap();
        let at = |name: &str| tmp.path().join(name);
        let places = Places {
            data: at("local"),
            config: at("roaming"),
        };
        let films = at("Films");
        std::fs::create_dir_all(&films).unwrap();
        std::fs::create_dir_all(&places.config).unwrap();
        std::fs::write(films.join("film.mkv"), b"12345").unwrap();
        let there = put(&places, "film.mkv", &films, "Movies");
        let lost = put(&places, "gone.mkv", &films, "movies");
        std::fs::write(
            places.backup().join(format!("{}.fastresume", "a".repeat(40))),
            b"damaged",
        )
        .unwrap();
        std::fs::write(
            places.config.join("qBittorrent.ini"),
            "[BitTorrent]\r\nSession\\GlobalMaxRatio=2\r\n",
        )
        .unwrap();
        let folder = films.display().to_string().replace('\\', "/");
        std::fs::write(
            places.config.join("categories.json"),
            serde_json::json!({
                "Movies": {
                    "save_path": folder,
                    "ratio_limit": 3,
                    "share_limit_action": "RemoveWithContent",
                    "download_path": "Temp"
                },
                "Unused": {"share_limit_action": "EnableSuperSeeding"}
            }).to_string(),
        )
        .unwrap();

        let config = Config {
            data_dir: Some(at("data")),
            ..Config::default()
        };
        let rt = tokio::runtime::Handle::current();
        let probe = Arc::new(SystemProbe::new(config.interface.clone()));
        let engine = Arc::new(Engine::start_offline(config, probe, rt.clone()).unwrap());
        let logging = crate::Logging::install("info");
        let services = Services::new(engine, rt, &at("config.toml"), logging, crate::RunMode::Check);
        let look = || places.look(&listed(&services.state), false);
        assert_eq!((look().total, look().fresh, look().database), (3, 3, false));

        let done = import(&services.state, places.clone(), false).await.unwrap();
        assert_eq!((done.added, done.lost.len(), done.already), (2, 1, 0));
        // Named as the first of its torrents spells it: which one comes first is not fixed.
        let stopped: Vec<_> = done.stopped_category_removals.iter().collect();
        assert!(matches!(stopped[..], [name] if name.eq_ignore_ascii_case("movies")), "{stopped:?}");
        assert_eq!(done.skipped_category_download_paths, done.stopped_category_removals);
        assert_eq!(done.kept_manual, 1, "the one without its files stays manual");
        let without = &done.lost[0];
        assert_eq!((&without.info_hash, &without.folder), (&lost, &films));
        assert_eq!(without.beside, None, "no folder beside holds gone.mkv");
        assert_eq!(done.failed.len(), 1, "{:?}", done.failed);
        let snap = services.snapshot();
        let row = |hash: &str| {
            let found = snap.torrents.iter().find(|t| t.info_hash == hash);
            found.unwrap().clone()
        };
        let film = row(&there);
        assert_eq!((film.kind, film.folder.as_path()), (Kind::Intake, films.as_path()));
        assert_eq!(film.pause_reason, None);
        assert_eq!(
            row(&lost).pause_reason,
            Some(PauseReason::Manual),
            "without its file it would be downloaded again"
        );
        assert_eq!(snap.settings.categories.len(), 1, "one category, not two");
        let category = Some(snap.settings.categories[0].name.clone());
        assert_eq!((&film.category, &row(&lost).category), (&category, &category));
        assert_eq!(film.uploaded_bytes, 9);
        // Issue #27: its "Default" limits follow its category, which came over with them; the
        // category's "remove with files" stops it here.
        assert_eq!(film.share.ratio, LimitChoice::Global);
        assert_eq!(film.ratio_limit, Some(3.));
        assert_eq!(film.share.action, None);
        assert_eq!(film.share_action, bolttorrent_core::ShareAction::Stop);
        let movies = &snap.settings.categories[0];
        assert_eq!(movies.rules.share.ratio, LimitChoice::Own(3.));
        assert_eq!(movies.rules.share.action, Some(bolttorrent_core::ShareAction::Stop));
        assert_eq!(snap.settings.categories[0].folder.as_deref(), Some(films.as_path()));
        // Automatic there and its category's folder is where its files are: automatic here.
        assert!(film.auto_tmm);
        assert!(!row(&lost).auto_tmm);
        assert_eq!(std::fs::read(films.join("film.mkv")).unwrap(), b"12345");
        // Its map of pieces is saved without Intake's session (issue #30); none for the lost one.
        let map = |hash: &str| {
            std::fs::read(at("data").join("session-intake").join(format!("{hash}.bitv")))
        };
        assert_eq!(map(&there).unwrap(), [0x80]);
        assert!(map(&lost).is_err());

        // A second time only the damaged one is left to try, and qBittorrent's files are as
        // they were.
        assert_eq!(look().fresh, 1);
        let again = import(&services.state, places.clone(), false).await.unwrap();
        assert_eq!((again.added, again.failed.len()), (0, 1));
        assert!(again.stopped_category_removals.is_empty());
        assert!(again.skipped_category_download_paths.is_empty());
        assert_eq!(std::fs::read_dir(places.backup()).unwrap().count(), 5);
        // A category from before share rules existed still brings its folder over quietly.
        std::fs::write(
            places.config.join("categories.json"),
            serde_json::json!({"Old": {"save_path": folder}}).to_string(),
        )
        .unwrap();
        std::fs::write(films.join("old.mkv"), b"12345").unwrap();
        put(&places, "old.mkv", &films, "Old");
        let old = import(&services.state, places, true).await.unwrap();
        assert_eq!(old.added, 1);
        assert!(old.stopped_category_removals.is_empty());
        assert!(old.skipped_category_download_paths.is_empty());
        assert!(services.snapshot().settings.categories.iter().any(|c| {
            c.name == "Old" && c.folder.as_deref() == Some(films.as_path())
        }));
        assert!(services.qb_progress().is_none());
        let leftovers = std::fs::read_dir(at("data")).unwrap().flatten();
        assert!(
            !leftovers.into_iter().any(|e| e.file_name().to_string_lossy().starts_with("import-")),
            "the temporary .torrent files are gone"
        );
        services.shutdown().await;
    }

    /// A finished one-file torrent of qBittorrent's whose one piece is `content` (SHA-1 of
    /// "12345"), as `put`. Returns its hash.
    fn put_checked(places: &Places, name: &str, save_path: &Path) -> String {
        const SHA1_12345: [u8; 20] = [
            0x8c, 0xb2, 0x23, 0x7d, 0x06, 0x79, 0xca, 0x88, 0xdb, 0x64, 0x64, 0xea, 0xc6, 0x0d,
            0xa9, 0x63, 0x45, 0x51, 0x39, 0x64,
        ];
        let mut info = format!(
            "d6:lengthi5e4:name{}12:piece lengthi16384e6:pieces20:",
            text(name)
        )
        .into_bytes();
        info.extend(SHA1_12345);
        info.push(b'e');
        let mut torrent = b"d4:info".to_vec();
        torrent.extend(&info);
        torrent.push(b'e');
        let hash = bolttorrent_core::qb_import::info_hash(&torrent).unwrap();
        let resume = format!(
            "d10:added_timei1700000000e12:auto_managedi1e14:completed_timei1700000100e6:pausedi0e\
             6:pieces1:\u{1}9:save_path{}e",
            text(&save_path.display().to_string().replace('\\', "/")),
        );
        let backup = places.backup();
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(backup.join(format!("{hash}.torrent")), torrent).unwrap();
        std::fs::write(backup.join(format!("{hash}.fastresume")), resume).unwrap();
        hash
    }

    /// Issue #14: a torrent whose folder was renamed by hand comes over stopped and nothing of
    /// it is taken as checked; the one folder beside that holds its file is only offered, and
    /// taken, it is read and checked first: a file of the same name and size with other bytes
    /// in it is refused.
    #[tokio::test]
    async fn the_folder_beside_is_offered_and_checked_before_it_is_taken() {
        let _one = ONE_AT_A_TIME.lock().await;
        let tmp = tempfile::tempdir().unwrap();
        let at = |name: &str| tmp.path().join(name);
        let places = Places {
            data: at("local"),
            config: at("roaming"),
        };
        std::fs::create_dir_all(&places.config).unwrap();
        let files = [("Renamed", "film.mkv", b"12345"), ("Other", "show.mkv", b"abcde")];
        for (dir, file, bytes) in files {
            std::fs::create_dir_all(at(dir)).unwrap();
            std::fs::write(at(dir).join(file), bytes).unwrap();
        }
        let film = put_checked(&places, "film.mkv", &at("Films"));
        let show = put_checked(&places, "show.mkv", &at("Shows"));

        let config = Config {
            data_dir: Some(at("data")),
            ..Config::default()
        };
        let rt = tokio::runtime::Handle::current();
        let probe = Arc::new(SystemProbe::new(config.interface.clone()));
        let engine = Arc::new(Engine::start_offline(config, probe, rt.clone()).unwrap());
        let logging = crate::Logging::install("info");
        let services = Services::new(engine, rt, &at("config.toml"), logging, crate::RunMode::Check);

        let done = import(&services.state, places.clone(), false).await.unwrap();
        assert_eq!((done.added, done.lost.len()), (2, 2), "{done:?}");
        let lost = |hash: &str| done.lost.iter().find(|l| l.info_hash == hash).unwrap().clone();
        assert_eq!(lost(&film).folder, at("Films"));
        assert_eq!(lost(&film).beside, Some(at("Renamed")));
        assert_eq!(lost(&show).beside, Some(at("Other")));
        let row = |hash: &str| {
            let snap = services.snapshot();
            snap.torrents.iter().find(|t| t.info_hash == hash).unwrap().clone()
        };
        assert_eq!(row(&film).pause_reason, Some(PauseReason::Manual));
        assert_eq!(row(&film).folder, at("Films"), "the folder beside is not taken by itself");

        let picture = |path: &Path| {
            let meta = std::fs::metadata(path).unwrap();
            (std::fs::read(path).unwrap(), meta.len(), meta.modified().unwrap())
        };
        let (film_file, show_file) = (at("Renamed").join("film.mkv"), at("Other").join("show.mkv"));
        let before = (picture(&film_file), picture(&show_file));
        let found = services.use_folder(&film, at("Renamed")).await.unwrap();
        assert!(found.is_complete() && found.verified == 1, "{found:?}");
        assert_eq!(row(&film).folder, at("Renamed"));
        let err = services.use_folder(&show, at("Other")).await.unwrap_err();
        assert!(format!("{err:#}").contains("Not a piece of its files in"), "{err:#}");
        assert_eq!(row(&show).folder, at("Shows"), "refused: it stays where it was");
        assert_eq!((picture(&film_file), picture(&show_file)), before, "read, never written");
        services.shutdown().await;
    }

    #[test]
    fn the_adapter_it_was_bound_to_is_read() {
        let of = |lines: &str| bound(&format!("[BitTorrent]\r\n{lines}\r\n"));
        let both = "Session\\Interface={1A-2B}\r\nSession\\InterfaceName=My VPN";
        assert_eq!(of(both).as_deref(), Some("My VPN"));
        assert_eq!(of("Session\\Interface={1A-2B}").as_deref(), Some("{1A-2B}"));
        assert_eq!(of("Session\\Interface=\r\nSession\\InterfaceName="), None);
        assert_eq!(of("Session\\Port=1"), None);
    }

    #[test]
    fn qbittorrent_is_known_by_its_exe() {
        for exe in ["qbittorrent.exe", "qBittorrent.exe", "qbittorrent-nox.exe"] {
            assert!(is_qbittorrent(exe), "{exe}");
        }
        assert!(!is_qbittorrent("bolttorrent.exe") && !is_qbittorrent(""));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_list_saved_last_is_taken_of_a_package_and_of_flatpak() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let own = home.join(".local/share/qBittorrent");
        let flatpak = home.join(".var/app/org.qbittorrent.qBittorrent");
        let found = || Places::of_linux(home, None, None);
        assert_eq!((found().data, found().config), (own.clone(), home.join(".config/qBittorrent")));
        let made = |dir: PathBuf, at: u64| {
            std::fs::create_dir_all(&dir).unwrap();
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at);
            std::fs::File::open(dir).unwrap().set_modified(at).unwrap();
        };
        made(flatpak.join("data/qBittorrent/BT_backup"), 1_700_000_000);
        assert_eq!(found().data, flatpak.join("data/qBittorrent"));
        assert_eq!(found().config, flatpak.join("config/qBittorrent"));
        made(own.join("BT_backup"), 1_800_000_000);
        assert_eq!(found().data, own);
        made(home.join(".local/share/data/qBittorrent/BT_backup"), 1_900_000_000);
        assert_eq!(found().data, home.join(".local/share/data/qBittorrent"));
        let other = Places::of_linux(home, Some("/d".into()), Some("/c".into()));
        assert_eq!(other.config, flatpak.join("config/qBittorrent"), "only that one is there");
    }

    #[test]
    fn a_list_in_the_database_is_said() {
        let tmp = tempfile::tempdir().unwrap();
        let places = Places {
            data: tmp.path().into(),
            config: tmp.path().into(),
        };
        assert_eq!(places.look(&HashSet::new(), false), QbLook::default());
        std::fs::write(tmp.path().join("torrents.db"), b"x").unwrap();
        assert!(places.look(&HashSet::new(), false).database);
    }
}
