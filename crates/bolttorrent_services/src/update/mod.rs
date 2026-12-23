//! BoltTorrent updates itself from its releases on GitHub.
//!
//! 1. Twice a day (and when asked) it reads `bolttorrent-update.json` of the latest release over the
//!    regular network, never Air's. The file is signed (`manifest`); anything else is refused.
//! 2. The file of a newer version for this system (`bolttorrent-setup.exe`; a Mac: the packed app; Linux:
//!    the AppImage) is downloaded into `<data>\updates` (an AppImage: beside the old one) and kept only when
//!    its size and SHA-256 are the signed ones.
//!    What can be done while BoltTorrent runs is done now: the new files are unpacked and checked.
//! 3. The rest is done once BoltTorrent has quit, by `bolttorrent-setup --update` or, on a Mac and Linux, by the
//!    program itself as a helper (`mac`, `linux`): the new files take their place, everything goes back if a
//!    step fails, and BoltTorrent is started again. That happens when the user presses the button;
//!    with [`UpdateMode::Auto`] also by itself, when nobody is looking: on quitting, at the next
//!    start before there is a window, or after a while in the tray with nothing downloading (the
//!    window decides that, `AppModel::update_alone`).
//! 4. The next start sees what became of it (`Memo::pending`) and says so.
//!
//! A copy that was not installed (the portable zip, a build from source; a Mac: one that runs from
//! the disk image) is never changed: it only hears of new versions. So does one from a package of Linux.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod manifest;
pub mod news;
pub mod pictures;
mod place;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tokio::sync::{Notify, broadcast};

use crate::{ServiceEvent, state::AppState, sys};
use manifest::{MANIFEST_FILE, MANIFEST_MAX, Manifest, PUBLIC_KEYS, Pack, System, Version};
use news::News;
pub use news::{Highlight, Picture, Section, VersionNews};
use place::Place;

/// This build's version.
/// (`tools\update-test.ps1` builds the app once more as a higher version without touching the
/// crates: BOLTTORRENT_BUILD_VERSION.)
pub const VERSION: &str = match option_env!("BOLTTORRENT_BUILD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// Where BoltTorrent lives.
pub const REPOSITORY: &str = "https://github.com/Piwqust/bolttorrent";
/// Reads releases from another address, for checks against a local server. What it serves must
/// still be signed with BoltTorrent's key.
const BASE_VAR: &str = "BOLTTORRENT_UPDATE_BASE";
/// The public half of a key made for one check (`tools/linux/update-test.sh`), so that nobody has to take the real
/// one out for it. A release is built without: `tools/linux/build-packages.sh` puts it only into builds for checks.
const CHECK_KEY: Option<&str> = option_env!("BOLTTORRENT_BUILD_CHECK_KEY");
/// What such a build says of itself (`--help`), and what `build-packages.sh` looks for in the program: with these
/// words in it, it is never packed for people. In a release they are not there.
pub const FOR_CHECKS: Option<&str> = match CHECK_KEY {
    Some(_) => Some("This BoltTorrent was built for a check: it also trusts updates signed with a key made for it."),
    None => None,
};

/// Between two checks.
const EVERY: Duration = Duration::from_secs(12 * 3600);
/// After one that failed.
const RETRY: Duration = Duration::from_secs(3600);
/// The first look after a start: the sessions come up first.
const FIRST: Duration = Duration::from_secs(40);
const TICK: Duration = Duration::from_secs(60);
/// How long the button waits for the installer to unpack its files before BoltTorrent quits. After that
/// it quits all the same: the installer is slow, not wrong.
const UNPACKING: Duration = Duration::from_secs(20);
/// An installer that has not reported for this long is not going to.
const PATIENCE: u64 = 10 * 60;
/// How many times one version is installed without being asked: a version that cannot be installed
/// here must not restart BoltTorrent for ever.
const ALONE_TRIES: u32 = 2;
/// `mac::code::REFUSED`, `linux::code::REFUSED`: the system did not let the app be changed.
const NOT_ALLOWED: i32 = 20;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum UpdateMode {
    /// Downloads new versions and installs them when nobody is looking.
    #[default]
    Auto,
    /// Says that there is one; downloading and installing wait for the user.
    Ask,
    /// Never looks by itself.
    Off,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum UpdatePhase {
    /// Not looked yet.
    #[default]
    Idle,
    Checking,
    /// This is the latest version.
    Fresh,
    /// There is a newer one (`UpdateView::found`).
    Found,
    Downloading {
        done: u64,
        total: u64,
    },
    /// Downloaded and checked.
    Ready,
    /// The installer is running and waits for BoltTorrent to quit.
    Installing,
}

impl UpdatePhase {
    /// How much of the download is here, from 0 to 1; None when nothing is being downloaded.
    pub fn share(&self) -> Option<f32> {
        match *self {
            UpdatePhase::Downloading { done, total } => {
                Some((done as f64 / total.max(1) as f64).clamp(0., 1.) as f32)
            }
            _ => None,
        }
    }
}

/// Where this copy of BoltTorrent stands, and so what it can do about a new version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdatePlace {
    /// Installed (on a Mac: it stands in Applications; on Linux: an AppImage): updates itself.
    Installed,
    /// The portable copy of Windows, or a build: only tells, the person replaces the files.
    #[default]
    Portable,
    /// Linux: it came from a package, and with one a new version comes.
    Package(Package),
    /// A Mac: started from the disk image, from Downloads or another passing place, where macOS may
    /// also run a hidden copy of it. `can_move`: `Services::move_to_applications` can put it into
    /// Applications, and then it updates itself.
    Image { can_move: bool },
    /// It stands where an app belongs, but this user may not change it there (a Mac with several users, a
    /// folder that is an administrator's): the person who installed it has to.
    NoRight,
}

/// What a copy on Linux was installed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    Deb,
    Rpm,
    /// The `.tar.gz` with `install.sh`.
    Archive,
    /// Somebody else's package, or a build.
    Other,
}

/// What went wrong the last time, in words the window knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateFault {
    /// No answer from GitHub (the reason, in English).
    Offline(String),
    /// The page has no release with an update file.
    NoRelease,
    /// The update file or the installer is not what was signed.
    Untrusted(String),
    NoSpace,
    Disk(String),
    /// Files are on their way to another folder: BoltTorrent could not close before that is over.
    Moving,
    /// The installer ended with this exit code (None: it never reported).
    Install(Option<i32>),
    /// The system did not let BoltTorrent change its own files (a Mac: System Settings → Privacy &
    /// Security → App Management). The version stayed the same.
    NotAllowed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundUpdate {
    pub version: String,
    /// What is downloaded for this system.
    pub size: u64,
    /// The newest version first, down to the one after the present one: versions that were skipped
    /// are told of too. Never empty.
    pub news: Arc<News>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateView {
    pub current: String,
    pub place: UpdatePlace,
    pub phase: UpdatePhase,
    pub fault: Option<UpdateFault>,
    pub found: Option<FoundUpdate>,
    pub checked_unix: Option<u64>,
    /// This is the first run of a new version; the one before it.
    pub updated_from: Option<String>,
    /// What the version that runs now brought, first in the list; after an update the versions
    /// skipped by it follow. Known without a connection. Empty only in a build nobody released.
    pub news: Arc<News>,
    /// It may still be installed without asking (`ALONE_TRIES`).
    pub alone: bool,
}

impl Default for UpdateView {
    fn default() -> Self {
        UpdateView {
            current: VERSION.to_owned(),
            place: UpdatePlace::default(),
            phase: UpdatePhase::Idle,
            fault: None,
            found: None,
            checked_unix: None,
            updated_from: None,
            news: Arc::default(),
            alone: true,
        }
    }
}

impl UpdateView {
    /// This copy can be updated by itself.
    pub fn installed(&self) -> bool {
        self.place == UpdatePlace::Installed
    }
}

/// What `current` brought, and what came with it when it followed `from`.
fn news_since(from: Option<&str>, current: &str) -> Arc<News> {
    let Some(now) = Version::parse(current) else {
        return Arc::default();
    };
    let own = news::own();
    let list = match from.and_then(Version::parse) {
        Some(from) => news::between(own, from, now),
        None => own.iter().filter(|r| r.number() == Some(now)).cloned().collect(),
    };
    Arc::new(News::of(&list))
}

/// The release page of `version`.
pub fn release_page(version: &str) -> String {
    format!("{REPOSITORY}/releases/tag/v{version}")
}

/// `updates\state.json`.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Memo {
    checked_unix: Option<u64>,
    /// The version that was out then.
    newest: Option<String>,
    /// The version Windows' notification has told of.
    told: Option<String>,
    /// How many times a version's installer was started.
    tries: Option<(String, u32)>,
    pending: Option<Pending>,
    /// The version an update installed last, and the one before it.
    updated: Option<(String, String)>,
}

/// An installer was started; the next start looks what became of it.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Pending {
    from: String,
    to: String,
    at_unix: u64,
}

/// How BoltTorrent is started again after an update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Relaunch {
    /// The user pressed the button and waits for the window, whatever «Start minimized» says.
    #[default]
    Shown,
    /// It was out of sight and stays there.
    Hidden,
    /// It was being started and had shown nothing yet: as if nothing had happened.
    Plain,
}

/// Where updates come from, and what they are measured against.
struct Source {
    base: String,
    keys: Vec<String>,
    current: String,
    /// Whose file is taken, and for which version of the system.
    system: System,
    os: (u32, u32),
    /// A local server stands in for GitHub.
    local: bool,
}

impl Source {
    fn github() -> Self {
        let local = std::env::var(BASE_VAR)
            .ok()
            .map(|b| b.trim().trim_end_matches('/').to_owned())
            .filter(|b| b.starts_with("http://127.0.0.1:"));
        Source {
            local: local.is_some(),
            base: local.clone().unwrap_or_else(|| REPOSITORY.to_owned()),
            // A build for checks trusts a key made for the check, and only a server on this computer.
            keys: PUBLIC_KEYS
                .iter()
                .copied()
                .chain(local.is_some().then_some(CHECK_KEY).flatten())
                .map(str::to_owned)
                .collect(),
            current: VERSION.to_owned(),
            system: System::here(),
            #[cfg(target_os = "macos")]
            os: mac::system(),
            #[cfg(target_os = "linux")]
            os: linux::glibc(),
            #[cfg(windows)]
            os: (0, 0),
        }
    }

    fn manifest_url(&self) -> String {
        format!("{}/releases/latest/download/{MANIFEST_FILE}", self.base)
    }

    /// As the page of the release has it: the file of the repository at the version's tag.
    fn picture_url(&self, p: &Picture) -> String {
        format!("{}/raw/v{v}/docs/media/releases/{v}/{}", self.base, p.file, v = p.version)
    }

    fn pack_url(&self, version: &str, pack: &Pack) -> String {
        format!("{}/releases/download/v{version}/{}", self.base, pack.file)
    }

    /// The file of `m` for this computer. None: it brings nothing new here.
    fn pack(&self, m: &Manifest) -> Option<Pack> {
        m.pack(self.system, self.os)
    }
}

pub struct Updates {
    src: Source,
    /// `<data>\updates`.
    dir: PathBuf,
    config: PathBuf,
    place: Place,
    /// The way of BoltTorrent's own requests (`route`); a local test server's, straight.
    http: crate::route::Client,
    events: broadcast::Sender<ServiceEvent>,
    view: Mutex<UpdateView>,
    /// The newer version, with the signed file as it came.
    found: Mutex<Option<(Manifest, Vec<u8>)>>,
    memo: Mutex<Memo>,
    /// One check, download or install at a time.
    job: tokio::sync::Mutex<()>,
    /// And one picture of the news.
    drawing: tokio::sync::Mutex<()>,
    stop: AtomicBool,
    stopped: Notify,
    /// Quitting must not start the installer (`Services::hold_update`).
    held: AtomicBool,
    /// This BoltTorrent is a check off screen.
    unseen: AtomicBool,
}

impl Updates {
    pub fn load(
        data_dir: &Path,
        config: &Path,
        events: broadcast::Sender<ServiceEvent>,
        route: crate::route::Route,
    ) -> Self {
        let place = std::env::current_exe()
            .map(|exe| place::of(&exe))
            .unwrap_or(Place::Loose);
        Self::with(Source::github(), place, data_dir, config, events, route)
    }

    fn with(
        src: Source,
        place: Place,
        data_dir: &Path,
        config: &Path,
        events: broadcast::Sender<ServiceEvent>,
        route: crate::route::Route,
    ) -> Self {
        let dir = data_dir.join("updates");
        let memo: Memo = std::fs::read(dir.join("state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let (agent, local) = (format!("BoltTorrent/{}", src.current), src.local);
        let route = if local { Default::default() } else { route };
        let http = crate::route::Client::new(route, move |way| {
            let builder = reqwest::Client::builder()
                .user_agent(&agent)
                .connect_timeout(Duration::from_secs(15))
                // No limit on the whole: an installer takes as long as the line needs.
                .read_timeout(Duration::from_secs(45))
                .https_only(!local);
            way.apply(builder)
                .and_then(|b| Ok(b.build()?))
                .unwrap_or_else(|_| crate::feed::straight())
        });
        let view = UpdateView {
            current: src.current.clone(),
            place: place.shown(),
            checked_unix: memo.checked_unix,
            news: news_since(
                memo.updated
                    .as_ref()
                    .filter(|(to, _)| *to == src.current)
                    .map(|(_, from)| from.as_str()),
                &src.current,
            ),
            ..UpdateView::default()
        };
        Updates {
            http,
            dir,
            config: config.to_owned(),
            place,
            events,
            view: Mutex::new(view),
            found: Mutex::new(None),
            memo: Mutex::new(memo),
            job: tokio::sync::Mutex::new(()),
            drawing: tokio::sync::Mutex::new(()),
            stop: AtomicBool::new(false),
            stopped: Notify::new(),
            held: AtomicBool::new(false),
            unseen: AtomicBool::new(false),
            src,
        }
    }

    pub fn view(&self) -> UpdateView {
        self.view.lock().clone()
    }

    fn phase(&self) -> UpdatePhase {
        self.view.lock().phase.clone()
    }

    /// Changes what the window sees and tells it.
    fn set(&self, f: impl FnOnce(&mut UpdateView)) {
        let now = {
            let mut v = self.view.lock();
            f(&mut v);
            v.clone()
        };
        let _ = self.events.send(ServiceEvent::Update(Box::new(now)));
    }

    fn remember(&self, f: impl FnOnce(&mut Memo)) {
        let memo = {
            let mut m = self.memo.lock();
            f(&mut m);
            m.clone()
        };
        if let Err(e) = write_json(&self.dir.join("state.json"), &memo) {
            tracing::warn!("Could not note the state of updates: {e}");
        }
    }

    fn current(&self) -> Version {
        Version::parse(&self.src.current).unwrap_or(Version(0, 0, 0))
    }

    fn installed(&self) -> bool {
        self.place.shown() == UpdatePlace::Installed
    }

    // ---- what is there after a start ---------------------------------------------------------

    /// What became of the update started before this run, and whether a downloaded one waits.
    async fn settle(&self) {
        let mut fault = None;
        let pending = self.memo.lock().pending.clone();
        if let Some(p) = pending {
            let code = self.take_result();
            if Version::parse(&p.to).is_some_and(|to| self.current() >= to) {
                tracing::info!("BoltTorrent was updated from {} to {}", p.from, self.src.current);
                self.remember(|m| {
                    m.pending = None;
                    m.tries = None;
                    m.updated = Some((self.src.current.clone(), p.from.clone()));
                });
                self.clear_files();
                self.set(|v| {
                    v.news = news_since(Some(&p.from), &v.current);
                    v.updated_from = Some(p.from);
                });
            } else if code.is_some() || unix_now().saturating_sub(p.at_unix) > PATIENCE {
                tracing::warn!(
                    "The update to {} did not go through (installer exit code: {code:?})",
                    p.to
                );
                self.remember(|m| m.pending = None);
                fault = Some(match code {
                    Some(NOT_ALLOWED) => UpdateFault::NotAllowed,
                    code => UpdateFault::Install(code),
                });
            }
            // Else its installer may still be at work; the next start looks again.
        }
        let stored = self.stored().await;
        let ready = stored.is_some();
        self.take_found(stored);
        // The last look found nothing newer than this version: that still stands until the next.
        let latest = {
            let m = self.memo.lock();
            let newest = m.newest.as_deref().and_then(Version::parse);
            m.checked_unix.is_some() && newest.is_some_and(|v| v <= self.current())
        };
        self.set(|v| {
            if ready {
                v.phase = UpdatePhase::Ready;
            } else if latest {
                v.phase = UpdatePhase::Fresh;
            }
            v.fault = fault;
        });
        self.clear_pictures();
    }

    /// The exit code the installer wrote, once.
    fn take_result(&self) -> Option<i32> {
        let file = self.dir.join("result");
        let code = std::fs::read_to_string(&file).ok()?.trim().parse().ok();
        let _ = std::fs::remove_file(file);
        code
    }

    /// Where the file of `version` is kept.
    fn pack_path(&self, version: &str) -> PathBuf {
        #[cfg(target_os = "linux")]
        if let Place::AppImage { file } = &self.place {
            return linux::ready_path(file);
        }
        self.dir.join(match self.src.system {
            System::MacArm | System::MacIntel => format!("bolttorrent-update-{version}.tar.xz"),
            _ => format!("bolttorrent-setup-{version}.exe"),
        })
    }

    /// Does with a file that has just come and is the signed one what can be done before BoltTorrent
    /// quits.
    async fn make_ready(&self, _m: &Manifest) -> Result<(), UpdateFault> {
        #[cfg(target_os = "macos")]
        if let Place::Bundle { app } = &self.place {
            let (pack, ready) = (self.pack_path(&_m.version), mac::ready_path(&self.dir, app));
            let (app, version) = (app.clone(), _m.version.clone());
            let file = pack.clone();
            let made = tokio::task::spawn_blocking(move || mac::make_ready(&pack, &ready, &app, &version));
            made.await.unwrap_or_else(|e| Err(UpdateFault::Disk(e.to_string())))?;
            // The app itself is here now.
            let _ = std::fs::remove_file(file);
        }
        #[cfg(target_os = "linux")]
        if let Place::AppImage { file } = &self.place {
            linux::make_ready(&self.pack_path(&_m.version), file)?;
        }
        Ok(())
    }

    /// What `install` is about to use is there, whole and the one that was signed.
    async fn is_ready(&self, m: &Manifest) -> bool {
        #[cfg(target_os = "macos")]
        if let Place::Bundle { app } = &self.place {
            let ready = mac::ready_path(&self.dir, app);
            let (app, version) = (app.clone(), m.version.clone());
            return tokio::task::spawn_blocking(move || mac::is_ready(&ready, &app, &version))
                .await
                .unwrap_or(false);
        }
        match self.src.pack(m) {
            Some(pack) => fits(self.pack_path(&m.version), &pack).await,
            None => false,
        }
    }

    /// A version downloaded earlier: its signed file and an installer that still fits it. What
    /// does not fit is thrown away.
    async fn stored(&self) -> Option<(Manifest, Vec<u8>)> {
        let raw = std::fs::read(self.dir.join(MANIFEST_FILE)).ok()?;
        let keys: Vec<&str> = self.src.keys.iter().map(String::as_str).collect();
        let m = Manifest::open(&raw, &keys)
            .ok()
            .filter(|m| m.number().is_some_and(|v| v > self.current()));
        if let Some(m) = m
            && self.is_ready(&m).await
        {
            return Some((m, raw));
        }
        self.clear_files();
        None
    }

    fn take_found(&self, found: Option<(Manifest, Vec<u8>)>) {
        let shown = found.as_ref().map(|(m, _)| FoundUpdate {
            version: m.version.clone(),
            size: self.src.pack(m).map_or(0, |p| p.size),
            news: Arc::new(m.news_after(self.current())),
        });
        let alone = found
            .as_ref()
            .is_none_or(|(m, _)| self.tries(&m.version) < ALONE_TRIES);
        *self.found.lock() = found;
        let mut v = self.view.lock();
        v.found = shown;
        v.alone = alone;
    }

    fn tries(&self, version: &str) -> u32 {
        let m = self.memo.lock();
        m.tries
            .as_ref()
            .filter(|(v, _)| v == version)
            .map_or(0, |(_, n)| *n)
    }

    /// Everything downloaded goes; the memory stays.
    fn clear_files(&self) {
        for f in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if name == MANIFEST_FILE
                || name.starts_with("bolttorrent-setup-")
                || name.starts_with("bolttorrent-update-")
                || name == "result.staged"
            {
                // The installer that has just started this run may still hold its file: the next
                // look takes it.
                let _ = std::fs::remove_file(f.path());
            }
        }
        // On a Mac after an update this is the version before it: the new one runs, so it may go.
        #[cfg(target_os = "macos")]
        if let Place::Bundle { app } = &self.place {
            mac::clear(&mac::ready_path(&self.dir, app));
        }
        #[cfg(target_os = "linux")]
        if let Place::AppImage { file } = &self.place {
            linux::clear(file);
        }
    }

    // ---- looking -----------------------------------------------------------------------------

    fn due(&self) -> bool {
        // Nothing is known yet in this run, or a newer version was seen and not downloaded.
        if self.phase() == UpdatePhase::Idle {
            return true;
        }
        let now = unix_now();
        self.memo
            .lock()
            .checked_unix
            // A clock set back must not stop the checks.
            .is_none_or(|t| t > now || now - t >= EVERY.as_secs())
    }

    /// Asks for the latest release. False when there was no usable answer.
    async fn check(&self) -> bool {
        let Ok(_job) = self.job.try_lock() else {
            return true;
        };
        let was = self.phase();
        self.set(|v| {
            v.phase = UpdatePhase::Checking;
            v.fault = None;
        });
        match self.fetch_manifest().await {
            Ok((m, raw)) => {
                let now = unix_now();
                self.remember(|memo| {
                    memo.checked_unix = Some(now);
                    memo.newest = Some(m.version.clone());
                });
                let mut newer = m.number().is_some_and(|v| v > self.current());
                if newer && self.src.pack(&m).is_none() {
                    tracing::info!("BoltTorrent {} is out, but not for this system", m.version);
                    newer = false;
                }
                let phase = if !newer {
                    self.take_found(None);
                    self.clear_files();
                    UpdatePhase::Fresh
                } else {
                    let same = self
                        .found
                        .lock()
                        .as_ref()
                        .is_some_and(|(old, _)| {
                            old.version == m.version && self.src.pack(old) == self.src.pack(&m)
                        });
                    tracing::info!("BoltTorrent {} is out", m.version);
                    self.take_found(Some((m, raw)));
                    if same && was == UpdatePhase::Ready {
                        UpdatePhase::Ready
                    } else {
                        UpdatePhase::Found
                    }
                };
                self.set(|v| {
                    v.phase = phase;
                    v.checked_unix = Some(now);
                });
                true
            }
            Err(fault) => {
                tracing::info!("Could not look for a new version: {fault:?}");
                self.set(|v| {
                    v.phase = was;
                    v.fault = Some(fault);
                });
                false
            }
        }
    }

    async fn fetch_manifest(&self) -> Result<(Manifest, Vec<u8>), UpdateFault> {
        let mut resp = self.get(&self.src.manifest_url()).await?;
        let mut raw = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(offline)? {
            raw.extend_from_slice(&chunk);
            if raw.len() > MANIFEST_MAX {
                return Err(UpdateFault::Untrusted("the update file is too large".into()));
            }
        }
        let keys: Vec<&str> = self.src.keys.iter().map(String::as_str).collect();
        match Manifest::open(&raw, &keys) {
            Ok(m) => Ok((m, raw)),
            Err(e) => Err(UpdateFault::Untrusted(format!("{e:#}"))),
        }
    }

    async fn get(&self, url: &str) -> Result<reqwest::Response, UpdateFault> {
        let resp = self.http.get().get(url).send().await.map_err(offline)?;
        match resp.status() {
            s if s.is_success() => Ok(resp),
            reqwest::StatusCode::NOT_FOUND => Err(UpdateFault::NoRelease),
            s => Err(UpdateFault::Offline(format!("the server answered {s}"))),
        }
    }

    // ---- downloading -------------------------------------------------------------------------

    /// Downloads the version `check` found. False when it did not work out.
    async fn download(&self) -> bool {
        let Ok(_job) = self.job.try_lock() else {
            return true;
        };
        let Some((m, raw)) = self.found.lock().clone() else {
            return true;
        };
        if self.phase() == UpdatePhase::Ready || !self.installed() {
            return true;
        }
        self.stop.store(false, Ordering::SeqCst);
        let Some(pack) = self.src.pack(&m) else {
            return true;
        };
        let total = pack.size;
        self.set(|v| {
            v.phase = UpdatePhase::Downloading { done: 0, total };
            v.fault = None;
        });
        let got = self.fetch_pack(&m, &pack, &raw).await;
        let (phase, fault) = match got {
            Ok(true) => {
                tracing::info!("BoltTorrent {} is downloaded and checked", m.version);
                (UpdatePhase::Ready, None)
            }
            // «Stop».
            Ok(false) => (UpdatePhase::Found, None),
            Err(fault) => {
                tracing::warn!("Could not download BoltTorrent {}: {fault:?}", m.version);
                (UpdatePhase::Found, Some(fault))
            }
        };
        let ok = fault.is_none();
        self.set(|v| {
            v.phase = phase;
            v.fault = fault;
        });
        ok
    }

    /// Ok(false): stopped by the user.
    async fn fetch_pack(&self, m: &Manifest, pack: &Pack, raw: &[u8]) -> Result<bool, UpdateFault> {
        use std::io::Write as _;

        let disk = |e: std::io::Error| disk_fault(&e);
        self.clear_files();
        std::fs::create_dir_all(&self.dir).map_err(disk)?;
        let total = pack.size;
        let target = self.pack_path(&m.version);
        // The installer unpacks about twice its size beside this file; an AppImage is the program as it is.
        let need = if cfg!(target_os = "linux") { total + total / 8 } else { total * 4 };
        if sys::free_space(target.parent().unwrap_or(&self.dir)).is_some_and(|free| free < need) {
            return Err(UpdateFault::NoSpace);
        }
        let mut resp = self.get(&self.src.pack_url(&m.version, pack)).await?;
        let part = target.with_added_extension("part");
        let mut file = std::fs::File::create(&part).map_err(disk)?;
        let (mut hash, mut done) = (Sha256::new(), 0u64);
        let mut told = Instant::now();
        let wrong = |why: &str| Err(UpdateFault::Untrusted(why.to_owned()));
        let result = loop {
            let chunk = tokio::select! {
                c = resp.chunk() => c,
                _ = self.stopped.notified() => break Ok(false),
            };
            if self.stop.load(Ordering::SeqCst) {
                break Ok(false);
            }
            match chunk {
                Err(e) => break Err(offline(e)),
                Ok(None) if done != total => break wrong("the installer came cut short"),
                Ok(None) if hex::encode(hash.finalize_reset()) != pack.sha256 => {
                    break wrong("the installer's checksum does not match");
                }
                Ok(None) => break Ok(true),
                Ok(Some(c)) => {
                    done += c.len() as u64;
                    if done > total {
                        break wrong("the installer is larger than it should be");
                    }
                    hash.update(&c);
                    if let Err(e) = file.write_all(&c) {
                        break Err(disk(e));
                    }
                    if told.elapsed() >= Duration::from_millis(200) {
                        told = Instant::now();
                        self.set(|v| v.phase = UpdatePhase::Downloading { done, total });
                    }
                }
            }
        };
        let mut result = match result {
            Ok(true) => file
                .sync_all()
                .and_then(|()| {
                    drop(file);
                    std::fs::rename(&part, &target)
                })
                .map(|()| true)
                .map_err(disk),
            other => {
                drop(file);
                other
            }
        };
        if let Ok(true) = result {
            result = self.make_ready(m).await.and_then(|()| {
                // Last: a signed file in the folder means that everything beside it is whole.
                write_whole(&self.dir.join(MANIFEST_FILE), raw).map_err(disk)?;
                Ok(true)
            });
            if result.is_err() {
                self.clear_files();
            }
        } else {
            let _ = std::fs::remove_file(&part);
        }
        result
    }

    fn cancel(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.stopped.notify_waiters();
    }

    // ---- installing --------------------------------------------------------------------------

    /// Starts the installer, which waits for this BoltTorrent to quit. `again`: how to start
    /// BoltTorrent afterwards; None leaves it closed (it was quitting anyway).
    async fn install(&self, again: Option<&Relaunch>) -> Result<(), UpdateFault> {
        let _job = self.job.lock().await;
        let Some((m, _)) = self.found.lock().clone() else {
            return Err(UpdateFault::Untrusted("nothing is downloaded".into()));
        };
        if !self.installed() {
            return Err(UpdateFault::Install(None));
        }
        // Looked at once more: it may have lain there for days.
        if self.phase() != UpdatePhase::Ready || !self.is_ready(&m).await {
            self.clear_files();
            let fault = UpdateFault::Untrusted("the downloaded installer has changed".into());
            self.set(|v| {
                v.phase = UpdatePhase::Found;
                v.fault = Some(fault.clone());
            });
            return Err(fault);
        }
        let result = self.dir.join("result");
        let _ = std::fs::remove_file(&result);
        let _ = std::fs::remove_file(result.with_extension("staged"));
        let tries = self.tries(&m.version) + 1;
        self.remember(|memo| {
            memo.tries = Some((m.version.clone(), tries));
            memo.pending = Some(Pending {
                from: self.src.current.clone(),
                to: m.version.clone(),
                at_unix: unix_now(),
            });
        });
        tracing::info!("Installing BoltTorrent {}", m.version);
        self.set(|v| {
            v.phase = UpdatePhase::Installing;
            v.fault = None;
        });
        let started = match self.start_installing(&m, &result, again) {
            Err(e) => Err(UpdateFault::Disk(e.to_string())),
            // Quitting anyway: it goes on by itself.
            Ok(None) => Ok(()),
            Ok(Some(_)) if again.is_none() => Ok(()),
            Ok(Some(installer)) => self.unpacked(installer, &result).await,
        };
        if let Err(fault) = &started {
            self.remember(|memo| memo.pending = None);
            // Out of sight it is not tried every ten minutes for ever.
            let alone = self.tries(&m.version) < ALONE_TRIES;
            self.set(|v| {
                v.phase = UpdatePhase::Ready;
                v.fault = Some(fault.clone());
                v.alone = alone;
            });
        }
        started
    }

    /// Waits until the installer has unpacked and checked the new files: only then need BoltTorrent
    /// close. An installer that ends before that has failed, and BoltTorrent stays open.
    async fn unpacked(&self, mut installer: std::process::Child, result: &Path) -> Result<(), UpdateFault> {
        let until = Instant::now() + UNPACKING;
        while Instant::now() < until && !result.with_extension("staged").exists() {
            if let Ok(Some(end)) = installer.try_wait() {
                let code = self.take_result().or(end.code());
                tracing::warn!("The installer ended before BoltTorrent did (exit code {code:?})");
                return Err(UpdateFault::Install(code));
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        Ok(())
    }

    fn launch_args(&self, r: &Relaunch) -> Vec<String> {
        let mut args = launch_args(r, &self.config);
        if self.unseen.load(Ordering::SeqCst) {
            // A check: the new one keeps off the screen as well.
            args.push("--offscreen".into());
        }
        args
    }

    /// A Mac: what a check gives on to the next BoltTorrent.
    #[cfg(target_os = "macos")]
    fn launch_env(&self) -> Vec<String> {
        let base = self.src.local.then(|| format!("{BASE_VAR}={}", self.src.base));
        base.into_iter().collect()
    }

    /// Starts what waits for this process to end and then puts the new version in.
    fn start_installing(
        &self,
        m: &Manifest,
        result: &Path,
        again: Option<&Relaunch>,
    ) -> std::io::Result<Option<std::process::Child>> {
        let args = again.map(|r| self.launch_args(r));
        match &self.place {
            Place::Installed { sandbox } => place::start(
                &self.pack_path(&m.version),
                &setup_args(result, args.map(|a| command_line(&a)), sandbox.as_deref()),
            )
            .map(Some),
            #[cfg(target_os = "macos")]
            Place::Bundle { app } => {
                let own = mac::Bundle::read(app).map_err(std::io::Error::other)?;
                let job = mac::Job {
                    wait: std::process::id() as i32,
                    swap: Some(mac::Swap {
                        ready: mac::ready_path(&self.dir, app),
                        app: app.clone(),
                        id: own.id,
                        from: self.src.current.clone(),
                        to: m.version.clone(),
                    }),
                    open: args.map(|args| mac::Open {
                        app: app.clone(),
                        args,
                        hidden: again == Some(&Relaunch::Hidden),
                        env: self.launch_env(),
                    }),
                    eject: None,
                    result: result.to_owned(),
                };
                // The new app was made ready when it came: nothing to wait for.
                mac::start(&own.exe, &self.dir.join("job.json"), &job).map(|()| None)
            }
            #[cfg(target_os = "linux")]
            Place::AppImage { file } => {
                let pack = self.src.pack(m).ok_or_else(|| std::io::Error::other("nothing for this computer"))?;
                let job = linux::Job {
                    wait: std::process::id() as i32,
                    was: linux::Stamp::of(file)?,
                    file: file.clone(),
                    ready: linux::ready_path(file),
                    pack,
                    open: args,
                    result: result.to_owned(),
                };
                linux::start(&self.dir.join("job.json"), &job).map(|()| None)
            }
            _ => Err(std::io::Error::other("this copy is not updated by itself")),
        }
    }

    /// Quitting leaves a downloaded version alone from now on.
    pub fn hold(&self) {
        self.held.store(true, Ordering::SeqCst);
    }

    /// See `Services::move_to_applications`.
    async fn move_to_applications(&self) -> Result<(), UpdateFault> {
        let _job = self.job.lock().await;
        #[cfg(target_os = "macos")]
        if let Place::Passing { app, from, can_move: true } = &self.place {
            let (app, from, dir) = (app.clone(), from.clone(), self.dir.clone());
            let (args, env) = (self.launch_args(&Relaunch::Shown), self.launch_env());
            let moved = tokio::task::spawn_blocking(move || {
                mac::move_to_applications(&app, &from, &dir, args, env)
            });
            return match moved.await {
                Ok(Ok(())) => {
                    // What was found while it ran from there is looked for again by the new one.
                    self.held.store(true, Ordering::SeqCst);
                    Ok(())
                }
                Ok(Err(e)) => {
                    tracing::warn!("BoltTorrent could not move into Applications: {e:#}");
                    Err(UpdateFault::Disk(format!("{e:#}")))
                }
                Err(e) => Err(UpdateFault::Disk(e.to_string())),
            };
        }
        Err(UpdateFault::NotAllowed)
    }

    /// Whether a downloaded version may be installed now without asking.
    fn may_install_alone(&self, mode: UpdateMode) -> bool {
        let v = self.view.lock();
        mode == UpdateMode::Auto
            && v.phase == UpdatePhase::Ready
            && v.installed()
            && v.alone
            && !self.held.load(Ordering::SeqCst)
    }
}

/// The installer's command line.
fn setup_args(result: &Path, again: Option<String>, sandbox: Option<&Path>) -> Vec<String> {
    let mut args = vec![
        "--update".to_owned(),
        "--result".to_owned(),
        result.display().to_string(),
    ];
    if let Some(a) = again {
        args.push("--launch".to_owned());
        if !a.is_empty() {
            args.push("--launch-args".to_owned());
            args.push(a);
        }
    }
    if let Some(root) = sandbox {
        args.push("--root".to_owned());
        args.push(root.display().to_string());
    }
    args
}

/// How BoltTorrent is started again: as it was, with its own config file if it had one.
fn launch_args(r: &Relaunch, config: &Path) -> Vec<String> {
    let mut args: Vec<String> = match r {
        Relaunch::Shown => vec!["--shown".into()],
        Relaunch::Hidden => vec!["--minimized".into()],
        Relaunch::Plain => Vec::new(),
    };
    if config != bolttorrent_core::Config::default_dir().join("config.toml") {
        let full = std::path::absolute(config).unwrap_or_else(|_| config.to_owned());
        args.push("--config".into());
        args.push(full.display().to_string());
    }
    args
}

/// Arguments as one line of Windows'. A path holds no quotes there.
fn command_line(args: &[String]) -> String {
    let quoted = |a: &String| {
        let plain = a.starts_with("--") && !a.contains(' ');
        if plain { a.clone() } else { format!("\"{a}\"") }
    };
    args.iter().map(quoted).collect::<Vec<_>>().join(" ")
}

/// A full disk or a used-up quota, as each system says it, or another trouble with files.
fn disk_fault(e: &std::io::Error) -> UpdateFault {
    let full: &[i32] = if cfg!(windows) {
        &[112, 39]
    } else if cfg!(target_os = "macos") {
        &[28, 69]
    } else {
        &[28, 122]
    };
    match e.raw_os_error() {
        Some(n) if full.contains(&n) => UpdateFault::NoSpace,
        _ => UpdateFault::Disk(e.to_string()),
    }
}

/// The file is there, whole and the one that was signed.
async fn fits(file: PathBuf, want: &Pack) -> bool {
    let want = want.clone();
    tokio::task::spawn_blocking(move || is_whole(&file, &want)).await.unwrap_or(false)
}

fn is_whole(file: &Path, want: &Pack) -> bool {
    let measured = || {
        let f = std::fs::File::open(file)?;
        if f.metadata()?.len() != want.size {
            return Ok(false);
        }
        let mut h = Sha256::new();
        std::io::copy(&mut std::io::BufReader::with_capacity(1 << 18, f), &mut h)?;
        Ok::<_, std::io::Error>(hex::encode(h.finalize()) == want.sha256)
    };
    measured().unwrap_or(false)
}

fn offline(e: reqwest::Error) -> UpdateFault {
    UpdateFault::Offline(format!("{:#}", crate::feed::http_error(e)))
}

fn write_whole(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(tmp, path)
}

fn write_json(path: &Path, v: &impl Serialize) -> std::io::Result<()> {
    write_whole(path, &serde_json::to_vec_pretty(v)?)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// ---- the app's side ------------------------------------------------------------------------------

/// Looks, and goes on as the mode says. False when there was no usable answer.
async fn round(state: &Arc<AppState>) -> bool {
    let u = &state.updates;
    let ok = u.check().await;
    if !ok || u.phase() != UpdatePhase::Found {
        return ok;
    }
    if mode(state) == UpdateMode::Auto && u.installed() {
        return download(u).await;
    }
    tell(state);
    true
}

/// The version that was found, then the pictures of its news. False when it did not work out.
async fn download(u: &Updates) -> bool {
    let ok = u.download().await;
    let news = u.view().found.filter(|_| u.phase() == UpdatePhase::Ready).map(|f| f.news);
    if let Some(news) = news {
        u.bring_pictures(&news).await;
    }
    ok
}

fn mode(state: &AppState) -> UpdateMode {
    state.settings.lock().behaviour.updates
}

/// Windows' notification of a new version, once for each.
fn tell(state: &AppState) {
    let Some(version) = state.updates.view().found.map(|f| f.version) else {
        return;
    };
    // Not marked as told either: with notifications on again it is still news.
    if !state.alerts.get().show || state.updates.memo.lock().told.as_ref() == Some(&version) {
        return;
    }
    state.updates.remember(|m| m.told = Some(version.clone()));
    crate::notify::show(
        state,
        crate::notify::localize("A new version of BoltTorrent", "Новая версия BoltTorrent"),
        format!(
            "{version}. {}",
            crate::notify::localize(
                "The button in its title bar shows what's new",
                "Что в\u{a0}ней нового, покажет кнопка в\u{a0}заголовке окна"
            )
        ),
    );
}

/// The background job: what an earlier update came to, then a look twice a day.
pub(crate) fn start(state: &Arc<AppState>) {
    // Checks off screen never go online, unless a local server stands in for GitHub.
    state.updates.unseen.store(state.background && cfg!(unix), Ordering::SeqCst);
    if state.background && !state.updates.src.local {
        return;
    }
    let state = state.clone();
    state.rt.clone().spawn(async move {
        let u = &state.updates;
        u.settle().await;
        let wait = if u.src.local { Duration::from_millis(300) } else { FIRST };
        tokio::time::sleep(wait).await;
        let mut failed: Option<Instant> = None;
        loop {
            let rested = failed.is_none_or(|t| t.elapsed() >= RETRY);
            let now = mode(&state);
            if now != UpdateMode::Off && rested {
                let ok = if u.due() {
                    round(&state).await
                } else if now == UpdateMode::Auto && u.phase() == UpdatePhase::Found {
                    // Found while the mode was another, or a download that broke off.
                    download(u).await
                } else {
                    true
                };
                failed = (!ok).then(Instant::now);
            }
            tokio::time::sleep(TICK).await;
        }
    });
}

/// The same for a server, which only looks and says so in its log: the person who put it there
/// replaces it (a container's image, a file started by a task).
pub(crate) fn watch_as_a_server(state: &Arc<AppState>) {
    let state = state.clone();
    state.rt.clone().spawn(async move {
        let u = &state.updates;
        tokio::time::sleep(FIRST).await;
        let mut failed: Option<Instant> = None;
        loop {
            let rested = failed.is_none_or(|t| t.elapsed() >= RETRY);
            if mode(&state) != UpdateMode::Off && rested && u.due() {
                failed = (!u.check().await).then(Instant::now);
                if u.phase() == UpdatePhase::Found
                    && let Some(new) = u.view().found
                {
                    tracing::info!(
                        "BoltTorrent {} is out, this is {}. The server does not update itself: \
                         https://github.com/Piwqust/BoltTorrent/releases/latest",
                        new.version,
                        u.src.current
                    );
                }
            }
            tokio::time::sleep(TICK).await;
        }
    });
}

impl crate::Services {
    pub fn update_view(&self) -> UpdateView {
        self.state.updates.view()
    }

    /// «Check now»: the answer comes as `ServiceEvent::Update`.
    pub fn check_update(&self) {
        let state = self.state.clone();
        self.state.rt.spawn(async move { round(&state).await });
    }

    /// Downloads the version that was found, whatever the mode.
    pub fn download_update(&self) {
        let state = self.state.clone();
        self.state
            .rt
            .spawn(async move { download(&state.updates).await });
    }

    pub fn cancel_update(&self) {
        self.state.updates.cancel();
    }

    /// The file of a picture of the news: from `updates\pictures`, else downloaded and kept there.
    pub async fn update_picture(&self, p: &Picture) -> Result<PathBuf, UpdateFault> {
        self.state.updates.picture(p).await
    }

    /// A Mac: copies BoltTorrent into Applications and starts it from there once this one has quit;
    /// the caller then quits it. The disk image it came from is ejected.
    pub async fn move_to_applications(&self) -> Result<(), UpdateFault> {
        if self.state.engine.moves_running() {
            return Err(UpdateFault::Moving);
        }
        self.state.updates.move_to_applications().await
    }

    /// A restart would cut something off: a player is being sent a file, or files are on their way
    /// to another folder (BoltTorrent would stay closed until that is over).
    pub fn busy(&self) -> bool {
        self.state.playing.load(Ordering::SeqCst) > 0 || self.state.engine.moves_running()
    }

    /// Starts the installer of the downloaded version; the caller then quits BoltTorrent.
    pub async fn install_update(&self, again: Relaunch) -> Result<(), UpdateFault> {
        if self.state.engine.moves_running() {
            return Err(UpdateFault::Moving);
        }
        self.state.updates.install(Some(&again)).await
    }

    /// Quitting leaves a downloaded update alone: the installer itself asked BoltTorrent to quit, or
    /// the computer is about to be switched off.
    pub fn hold_update(&self) {
        self.state.updates.hold();
    }

    /// The last thing a quitting BoltTorrent does: installs a downloaded version (`UpdateMode::Auto`).
    pub async fn install_update_on_exit(&self) {
        let u = &self.state.updates;
        if (!self.state.background || u.src.local)
            && u.may_install_alone(mode(&self.state))
            && !sys::windows_is_closing()
        {
            let _ = u.install(None).await;
        }
    }
}

/// A start with a downloaded version waiting: installs it before anything is opened. Quitting does it
/// as a rule; who switches the computer off never quits.
/// True: the installer is running and starts BoltTorrent again (`again`), this one must end.
pub async fn install_at_start(data_dir: &Path, config: &Path, again: Relaunch, offscreen: bool) -> bool {
    if crate::state::saved_update_mode(data_dir) != UpdateMode::Auto {
        return false;
    }
    // Installs what is there already: no request.
    let u = Updates::load(data_dir, config, broadcast::channel(8).0, Default::default());
    if offscreen && !u.src.local {
        return false;
    }
    u.unseen.store(offscreen && cfg!(unix), Ordering::SeqCst);
    if !u.installed() || u.memo.lock().pending.is_some() {
        return false;
    }
    u.settle().await;
    u.may_install_alone(UpdateMode::Auto)
        && u.install(Some(&again)).await.is_ok()
}

#[cfg(test)]
mod tests;
