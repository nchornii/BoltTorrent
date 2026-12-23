//! A copy of the settings in one file, and bringing one in (issue #37).
//!
//! The file is JSON: `format`, `version`, who made it, and `parts`, each with the SHA-256 of its
//! text, so a file cut short or changed is refused whole and changes nothing. A copy is looked at
//! first (`backup/plan.rs`: what would change, what is missing here); the import reads it again and
//! goes on only if it is still the one looked at. Before it changes anything it keeps the settings
//! as they were in `backups` of the data folder, a file of the same kind.
//!
//! What a copy never brings: this computer's adapters and ports, a program to run, and a service
//! that listens or reaches out switched on (the Web UI, the local API, the embedded tracker, I2P,
//! DynDNS). Passwords are in a part of their own, only when asked for. Torrents come back stopped,
//! and their files are checked before they seed. Nothing is ever removed by an import.
//!
//! **A new setting** in a structure that is copied (`EngineSettings`, `AppSettings`, the window's own
//! keys of window.json, `Alerts`, `WebUiSettings`, `RssOptions`) travels by itself. Name it in
//! `OWN_SETTINGS` (core), `OWN_WINDOW` or `take_out_secrets` when it belongs to this computer or is a
//! password; the window names it in `settings_file/names.rs`. **A new file** in the data folder does not travel until it has its part here: read in
//! `make`, compared in `plan`, put in place in `apply`, its passwords in `Secrets`. Left out on
//! purpose: `config.toml` (the program's own file, made for one computer), `events.json`, the
//! history and achievements, `plugins`, `i2p.key` (this program's address in I2P), `dht.json`,
//! `peers.json` (whom the torrents met from this computer).

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use anyhow::{Context, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use bolttorrent_core::{EngineOptions, ShareTry, engine::settings_out, store::write_atomic};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, value::RawValue};
use sha2::{Digest, Sha256};

use crate::{
    ServiceEvent, Services,
    files::now_unix,
    remote::{CarriedSecret, RemotesCarried},
    rss::RssCarried,
    search::Indexer,
    state::AppState,
};

mod places;
mod plan;

pub use places::{FolderGap, FolderOf};
use plan::Plan;

pub const FORMAT: &str = "bolttorrent-settings";
/// Raised when an older BoltTorrent could not take the file for what it is. A new setting or part
/// needs no new version: what a program does not know, it leaves.
pub const VERSION: u64 = 1;
/// A larger file is neither written nor read.
const MAX_FILE: u64 = 2 << 30;
/// Copies made before an import that are kept.
const KEEP_BEFORE: usize = 10;

/// The window's own keys (`window.json`) that belong to this computer or to the moment.
pub const OWN_WINDOW: [&str; 19] = [
    "after_done",
    "interface",
    "config_path",
    "data_dir",
    "start_with_windows",
    // Made from `watch_dirs`.
    "watch_dir",
    // A part of its own.
    "schedule",
    "main_window",
    "mini_open",
    "mini_position",
    "last_tab",
    "last_torrent",
    "last_download",
    "recent_folders",
    "locked",
    "air_worked",
    "qb_declined",
    "journal_cleared",
    "hidden_troubles",
];

/// The part of the window's `layout` that is this computer's: which panels stand in windows of their
/// own, and where.
const LAYOUT_WINDOWS: &str = "windows";

/// What of a copy is brought in or not, by the user's choice.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "lowercase")]
pub enum BackupPart {
    /// The engine's and the window's settings, notifications, the search sites.
    Settings,
    Categories,
    Tags,
    Rss,
    Schedule,
    WebUi,
    /// The saved servers of the remote client (issue #16).
    Remotes,
    /// Every torrent of the list with its .torrent file.
    Torrents,
}

impl BackupPart {
    pub const ALL: [Self; 8] = [
        Self::Settings,
        Self::Categories,
        Self::Tags,
        Self::Rss,
        Self::Schedule,
        Self::WebUi,
        Self::Remotes,
        Self::Torrents,
    ];

    /// Its name in the Web API.
    pub fn name(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Categories => "categories",
            Self::Tags => "tags",
            Self::Rss => "rss",
            Self::Schedule => "schedule",
            Self::WebUi => "webui",
            Self::Remotes => "remotes",
            Self::Torrents => "torrents",
        }
    }
}

pub type BackupParts = BTreeSet<BackupPart>;

/// Something of a copy the user should know before bringing it in.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BackupNote {
    /// On in the copy and off here: it stays off, to be switched on by hand.
    StaysOff(BackupService),
    /// A program to run after a download, or after a torrent was added: not taken.
    ProgramLeft(String),
    /// It needs its password typed again; `in_file`: unless the copy's passwords are taken.
    PasswordNeeded { of: BackupService, in_file: bool },
    /// The downloads here go through this proxy, and in the copy through none.
    ProxyOff(String),
    /// The Web UI's address or its certificate files in the copy are not this computer's.
    WebUiAddressKept(String),
    WebUiFilesKept,
    /// The blocklist of the copy is neither a link nor a file here.
    BlocklistKept(String),
    /// A category of this name is here with another folder, which stays.
    CategoryFolderKept(String),
    /// Downloads here that the limits of the copy would remove at once: they get "stop" as their own
    /// action.
    LimitsPassed(usize),
    /// From now on a download that reaches its limit is removed; true: with its files.
    LimitsRemove(bool),
    /// Downloads in automatic mode whose files move to the new download folder.
    FilesMove(usize),
    /// Rules this version cannot read: they come switched off.
    RulesOff(usize),
    /// Torrents of the copy that cannot be read, by name: left out.
    TorrentsBad(Vec<String>),
    /// Torrents for Air: they seed only through the adapter chosen here, once started.
    AirTorrents { torrents: usize, adapter: String },
    /// Downloads there went through one adapter alone, a VPN perhaps, and here through the
    /// ordinary network.
    OrdinaryNetwork,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BackupService {
    WebUi,
    LocalApi,
    EmbeddedTracker,
    I2p,
    DynDns,
    /// The proxy of downloads.
    Proxy,
    Mail,
    SearchSites,
    RemoteServers,
}

/// A setting that would be another one. `key` is its place in the copy: `net.anonymous`,
/// `window.tray`, `alerts.added`, `webui.port`, `schedule.from`, `rss.fetching`.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct BackupChange {
    pub part: BackupPart,
    pub key: String,
    pub old: Value,
    pub new: Value,
}

/// What a copy holds and what bringing it in would do.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct BackupLook {
    /// Empty when it was sent through the Web API.
    pub file: PathBuf,
    /// The SHA-256 of the file: the import goes on only with the same one.
    pub fingerprint: String,
    pub made_unix: u64,
    pub app_version: String,
    /// "windows" or "macos".
    pub system: String,
    pub has: BackupParts,
    /// The file has passwords in it that can be read here.
    pub secrets: bool,
    /// Made by this very computer before an import: it brings everything back as it was.
    pub own: bool,
    pub changes: Vec<BackupChange>,
    pub categories_new: Vec<String>,
    /// Categories here that get the copy's limits, tags and masks.
    pub categories_changed: Vec<String>,
    pub tags_new: Vec<String>,
    pub rss: RssCarried,
    pub remotes: RemotesCarried,
    pub torrents_new: usize,
    pub torrents_here: usize,
    pub notes: Vec<(BackupPart, BackupNote)>,
    pub gaps: Vec<FolderGap>,
}

/// A copy written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupMade {
    pub file: PathBuf,
    pub bytes: u64,
    pub torrents: usize,
    /// Torrents whose .torrent file cannot be read: not in the copy.
    pub torrents_left: usize,
    pub secrets: bool,
}

/// What to bring in, and how.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackupTake {
    pub parts: BackupParts,
    /// The passwords of the copy too.
    pub secrets: bool,
    /// Folders of the copy and the ones here in their place.
    pub folders: Vec<(String, PathBuf)>,
}

/// A copy brought in.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct BackupDone {
    /// The settings as they were before.
    pub before: PathBuf,
    pub torrents_added: usize,
    /// Name and why.
    pub torrents_failed: Vec<(String, String)>,
    /// Parts that could not be brought in, and why; the others were.
    pub problems: Vec<(BackupPart, String)>,
}

/// The passwords of a copy, as they are typed.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Secrets {
    /// The proxy's address with its user name and password.
    #[serde(skip_serializing_if = "Option::is_none")]
    proxy: Option<String>,
    /// The hash of the password that locks the window.
    #[serde(skip_serializing_if = "Option::is_none")]
    window_lock: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    webui_password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dyndns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mail: Option<String>,
    /// The API keys of the search sites by their addresses.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    search_sites: BTreeMap<String, String>,
    /// The passwords and API keys of the remote servers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    remotes: Vec<CarriedSecret>,
}

/// The part `secrets`: as text for another computer, or encrypted for this user of this one
/// (`Sealed`), in the copies made before an import.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kept {
    Plain(Secrets),
    Sealed(String),
}

/// What is encrypted in `Kept::Sealed`. Only this user of this computer can have made it, so its
/// copy is believed where another is not (`Copy::own`); `of` says which copy that is.
#[derive(Serialize, Deserialize)]
struct Sealed {
    of: String,
    secrets: Secrets,
}

/// The parts a copy has, in one line, its passwords left out.
fn digest(parts: &BTreeMap<String, PartText>) -> String {
    let all = parts.iter().filter(|(name, _)| *name != "secrets");
    sha(all.map(|(name, p)| format!("{name} {}\n", p.sha256.to_ascii_lowercase())).collect::<String>().as_bytes())
}

/// The part `engine`: the settings, and the names of those left at their defaults unwritten.
#[derive(Serialize, Deserialize, Default)]
struct EnginePart {
    settings: Map<String, Value>,
    #[serde(default)]
    at_default: Vec<String>,
}

/// One torrent of the part `torrents`.
#[derive(Serialize)]
struct TorrentOut<'a> {
    seed: &'a bolttorrent_core::store::Seed,
    /// Its .torrent file, base64.
    torrent: String,
}

#[derive(Serialize, Deserialize)]
struct PartText<'a> {
    sha256: String,
    #[serde(borrow)]
    data: &'a RawValue,
}

#[derive(Serialize, Deserialize)]
struct Doc<'a> {
    format: String,
    version: u64,
    #[serde(default)]
    made_unix: u64,
    #[serde(default)]
    app_version: String,
    #[serde(default)]
    system: String,
    /// Downloads there go through a chosen adapter alone (its name stays there).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    bound: bool,
    #[serde(borrow)]
    parts: BTreeMap<String, PartText<'a>>,
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Whose passwords go into a copy.
#[derive(Clone, Copy, PartialEq, Eq)]
enum With {
    None,
    Plain,
    Sealed,
}

/// A proxy's address without its user name and password.
fn without_login(proxy: &str) -> String {
    match url::Url::parse(proxy) {
        Ok(mut u) if !u.username().is_empty() || u.password().is_some() => {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.to_string()
        }
        _ => proxy.to_owned(),
    }
}

/// Takes the passwords out of the parts of a copy.
fn take_out_secrets(state: &AppState, parts: &mut BTreeMap<&'static str, Value>) -> Secrets {
    let mut out = Secrets::default();
    if let Some(engine) = parts.get_mut("engine")
        && let Some(proxy) = engine["settings"]["intake_proxy"].as_str()
    {
        let plain = without_login(proxy);
        if plain != proxy {
            out.proxy = Some(proxy.to_owned());
            engine["settings"]["intake_proxy"] = plain.into();
        }
    }
    if let Some(window) = parts.get_mut("window").and_then(|w| w.get_mut("behaviour"))
        && let Some(hash) = window.as_object_mut().and_then(|b| b.remove("lock_hash"))
    {
        out.window_lock = hash.as_str().map(str::to_owned);
    }
    if let Some(mail) = parts.get_mut("alerts").and_then(|a| a["mail"].as_object_mut()) {
        let sealed = mail.remove("password");
        let sealed = sealed.as_ref().and_then(Value::as_str).filter(|p| !p.is_empty());
        out.mail = sealed.and_then(|p| opened("The e-mail password", p));
    }
    if let Some(list) = parts.get_mut("indexers").and_then(Value::as_array_mut) {
        for one in list {
            let key = one["api_key"].take();
            if let Some(key) = key.as_str().filter(|k| !k.is_empty())
                && let Some(url) = one["url"].as_str()
            {
                out.search_sites.insert(url.to_owned(), key.to_owned());
            }
            one["api_key"] = "".into();
        }
    }
    if parts.contains_key("remotes") {
        // The part itself has none (`CarriedServer`).
        out.remotes = state.remote.secrets_out();
    }
    if let Some(web) = parts.get_mut("webui").and_then(Value::as_object_mut) {
        let hash = web.remove("password_hash");
        out.webui_password =
            hash.as_ref().and_then(Value::as_str).filter(|h| !h.is_empty()).map(str::to_owned);
        web.remove("dyndns_password_dpapi");
        out.dyndns = match state.webui.settings.lock().dyndns_password_plain() {
            Ok(p) => Some(p).filter(|p| !p.is_empty()),
            Err(e) => {
                tracing::warn!("Settings copy: the DynDNS password cannot be read: {e:#}");
                None
            }
        };
    }
    out
}

/// A feed can be the search of an indexer, pasted with its key. Such an address goes without it: read
/// here, or where the indexer has its key again, the feed is asked with it (`Indexers::keyed`).
fn without_indexer_keys(rss: &mut Value, indexers: &[Indexer]) {
    let keys: Vec<&str> = indexers.iter().map(|i| i.api_key.as_str()).filter(|k| !k.is_empty()).collect();
    let clean = |address: &mut Value| {
        if let Some(a) = address.as_str().filter(|a| a.contains("://")) {
            *address = crate::search::without_params(a, |_, value| keys.contains(&value)).into();
        }
    };
    let list = |v: &mut Value, name: &str| v.get_mut(name).and_then(Value::as_array_mut).map(std::mem::take);
    if let Some(mut feeds) = list(rss, "feeds") {
        feeds.iter_mut().filter_map(|f| f.get_mut("url")).for_each(clean);
        rss["feeds"] = feeds.into();
    }
    // A rule names a feed that was removed by its address.
    for rule in rss.get_mut("rules").and_then(Value::as_array_mut).into_iter().flatten() {
        rule.get_mut("feeds").and_then(Value::as_array_mut).into_iter().flatten().for_each(clean);
    }
}

fn opened(what: &str, sealed: &str) -> Option<String> {
    crate::dpapi::unprotect(sealed)
        .inspect_err(|e| tracing::warn!("Settings copy: {what} cannot be read: {e:#}"))
        .ok()
}

/// The text of a copy of `state`: `take`, with the passwords or without.
fn make(state: &AppState, take: &BackupParts, with: With) -> anyhow::Result<(String, BackupMade)> {
    let mut made = BackupMade::default();
    let mut parts: BTreeMap<&'static str, Value> = BTreeMap::new();
    let window = state.settings.lock().clone();
    let engine = state.engine.snapshot().settings.clone();
    if take.contains(&BackupPart::Settings) {
        let mut own = engine.clone();
        // While the schedule's hours are on, the user's own limits are the ones that come back
        // after them.
        if let Some(now) = state.schedule.now(&window.schedule) {
            (own.upload_limit_kib, own.download_limit_kib) = now.normal;
        }
        // "As in config.toml" is said as what it is: that file does not travel.
        let (dht, utp) = state.engine.network();
        (own.dht, own.utp) = (Some(dht), Some(utp));
        let (settings, at_default) = settings_out(&own)?;
        let at_default = at_default.into_iter().map(str::to_owned).collect();
        parts.insert("engine", serde_json::to_value(EnginePart { settings, at_default })?);
        let mut look = state.window_json();
        if let Value::Object(now) = serde_json::to_value(&window)? {
            look.extend(now);
        }
        look.retain(|k, _| !OWN_WINDOW.contains(&k.as_str()));
        if let Some(layout) = look.get_mut("layout").and_then(Value::as_object_mut) {
            layout.remove(LAYOUT_WINDOWS);
        }
        parts.insert("window", Value::Object(look));
        parts.insert("alerts", serde_json::to_value(state.alerts.get())?);
        parts.insert("indexers", serde_json::to_value(state.indexers.list())?);
    }
    if take.contains(&BackupPart::Categories) {
        parts.insert("categories", serde_json::to_value(&engine.categories)?);
    }
    if take.contains(&BackupPart::Tags) {
        parts.insert("tags", serde_json::to_value(crate::webui::all_tags(state))?);
    }
    if take.contains(&BackupPart::Rss) {
        parts.insert("rss", serde_json::to_value(state.rss.carry_out())?);
    }
    if take.contains(&BackupPart::Schedule) {
        parts.insert("schedule", serde_json::to_value(&window.schedule)?);
    }
    if take.contains(&BackupPart::WebUi) {
        parts.insert("webui", serde_json::to_value(&*state.webui.settings.lock())?);
    }
    if take.contains(&BackupPart::Remotes) {
        parts.insert("remotes", serde_json::to_value(state.remote.carry_out())?);
    }
    let secrets = take_out_secrets(state, &mut parts);
    if with != With::Plain
        && let Some(rss) = parts.get_mut("rss")
    {
        without_indexer_keys(rss, &state.indexers.list());
    }
    let mut texts: BTreeMap<&str, String> = BTreeMap::new();
    for (name, value) in parts {
        texts.insert(name, serde_json::to_string(&value)?);
    }
    if take.contains(&BackupPart::Torrents) {
        // Written as they are read: every .torrent of a long list is not in memory twice over.
        let mut text = String::from("[");
        for seed in state.engine.seeds() {
            let bytes = match std::fs::read(&seed.torrent_file) {
                Ok(bytes) => bytes,
                Err(e) => {
                    let name = seed.shown_name();
                    tracing::warn!("Settings copy: \"{name}\" is left out, its .torrent file cannot be read: {e}");
                    made.torrents_left += 1;
                    continue;
                }
            };
            if made.torrents > 0 {
                text.push_str(",\n");
            }
            let one = TorrentOut { seed: &seed, torrent: B64.encode(bytes) };
            text.push_str(&serde_json::to_string(&one)?);
            ensure!((text.len() as u64) < MAX_FILE, TOO_LARGE);
            made.torrents += 1;
        }
        text.push(']');
        texts.insert("torrents", text);
    }
    let mut parts = BTreeMap::new();
    for (name, text) in &texts {
        parts.insert((*name).to_owned(), part_text(text)?);
    }
    let kept = match with {
        With::Plain if secrets != Secrets::default() => Some(Kept::Plain(secrets)),
        With::None | With::Plain => None,
        With::Sealed => serde_json::to_string(&Sealed { of: digest(&parts), secrets })
            .map_err(anyhow::Error::from)
            .and_then(|s| crate::dpapi::protect(&s))
            .inspect_err(|e| tracing::warn!("Settings copy: made without passwords: {e:#}"))
            .ok()
            .map(Kept::Sealed),
    };
    let kept = kept.map(|k| serde_json::to_string(&k)).transpose()?;
    if let Some(text) = &kept {
        parts.insert("secrets".to_owned(), part_text(text)?);
        made.secrets = true;
    }
    let text = serde_json::to_string_pretty(&Doc {
        format: FORMAT.to_owned(),
        version: VERSION,
        made_unix: now_unix(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        system: std::env::consts::OS.to_owned(),
        bound: engine.intake_adapter.is_some(),
        parts,
    })?;
    ensure!((text.len() as u64) < MAX_FILE, TOO_LARGE);
    made.bytes = text.len() as u64;
    Ok((text, made))
}

fn part_text(text: &str) -> anyhow::Result<PartText<'_>> {
    let data = serde_json::from_str::<&RawValue>(text)?;
    Ok(PartText { sha256: sha(data.get().as_bytes()), data })
}

const TOO_LARGE: &str = "The copy would be larger than 2 GB. Export the settings without the torrents";
const NOT_OURS: &str = "This is not a file of BoltTorrent's settings, or it is damaged";
const DAMAGED: &str = "The file is damaged or was changed after it was saved";

/// What the user is told; the reason goes to the log.
fn told(what: &'static str, why: &dyn std::fmt::Display) -> anyhow::Error {
    tracing::warn!("Settings copy: {what}: {why}");
    anyhow::anyhow!(what)
}

/// A copy read and checked: nothing of it is taken before every part of it is whole.
struct Copy<'a> {
    fingerprint: String,
    doc: Doc<'a>,
    secrets: Option<Secrets>,
    own: bool,
}

impl<'a> Copy<'a> {
    fn open(bytes: &'a [u8]) -> anyhow::Result<Self> {
        #[derive(Deserialize)]
        struct Head {
            format: String,
            version: u64,
        }
        // Read first and by itself: the rest of a newer file may look otherwise.
        let head: Head = serde_json::from_slice(bytes).map_err(|e| told(NOT_OURS, &e))?;
        ensure!(head.format == FORMAT, NOT_OURS);
        ensure!(
            head.version <= VERSION,
            "The file was made by a newer BoltTorrent. Update BoltTorrent, then import it"
        );
        ensure!(head.version > 0, NOT_OURS);
        let doc: Doc = serde_json::from_slice(bytes).map_err(|e| told(DAMAGED, &e))?;
        for (name, part) in &doc.parts {
            if !sha(part.data.get().as_bytes()).eq_ignore_ascii_case(&part.sha256) {
                return Err(told(DAMAGED, &format!("the part \"{name}\" is not as it was written")));
            }
        }
        let mut out = Self { fingerprint: sha(bytes), doc, secrets: None, own: false };
        match out.part::<Kept>("secrets")? {
            Some(Kept::Plain(s)) => out.secrets = Some(s),
            // Another user or another computer: as without passwords.
            Some(Kept::Sealed(text)) => {
                let sealed = crate::dpapi::unprotect(&text).ok();
                let sealed = sealed.and_then(|s| serde_json::from_str::<Sealed>(&s).ok());
                if let Some(sealed) = sealed.filter(|s| s.of == digest(&out.doc.parts)) {
                    out.secrets = Some(sealed.secrets);
                    out.own = true;
                }
            }
            None => {}
        }
        Ok(out)
    }

    fn text(&self, name: &str) -> Option<&'a str> {
        self.doc.parts.get(name).map(|p| p.data.get())
    }

    fn part<T: DeserializeOwned>(&self, name: &str) -> anyhow::Result<Option<T>> {
        self.text(name)
            .map(serde_json::from_str)
            .transpose()
            .with_context(|| self.unreadable(name))
    }

    fn unreadable(&self, name: &str) -> String {
        let made_by = &self.doc.app_version;
        if made_by != env!("CARGO_PKG_VERSION") && !made_by.is_empty() {
            format!("The part \"{name}\" cannot be read. The file was made by BoltTorrent {made_by}")
        } else {
            format!("The part \"{name}\" of the file cannot be read")
        }
    }

    fn has(&self) -> BackupParts {
        BackupPart::ALL
            .into_iter()
            .filter(|p| match p {
                BackupPart::Settings => self.text("engine").is_some() || self.text("window").is_some(),
                p => self.text(p.name()).is_some(),
            })
            .collect()
    }
}

fn read(file: &Path) -> anyhow::Result<Vec<u8>> {
    let size = std::fs::metadata(file)
        .with_context(|| format!("Could not open {}", file.display()))?
        .len();
    ensure!(size < MAX_FILE, NOT_OURS);
    std::fs::read(file).with_context(|| format!("Could not read {}", file.display()))
}

/// Keeps the settings as they are now in `backups` of the data folder, the passwords encrypted for
/// this user, and only the last few of those copies.
fn keep_before(state: &AppState) -> anyhow::Result<PathBuf> {
    let parts = BackupPart::ALL.into_iter().filter(|p| *p != BackupPart::Torrents).collect();
    let (text, _) = make(state, &parts, With::Sealed)?;
    let dir = state.engine.data_dir().join("backups");
    std::fs::create_dir_all(&dir).with_context(|| format!("Could not create {}", dir.display()))?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let mut file = dir.join(format!("{BEFORE} {stamp}.json"));
    for n in 2.. {
        if !file.exists() {
            break;
        }
        file = dir.join(format!("{BEFORE} {stamp} ({n}).json"));
    }
    write_atomic(&file, text.as_bytes())
        .context("The settings as they are now could not be kept, so nothing was changed")?;
    let mut old: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&dir)?
        .filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            let ours = name.starts_with(BEFORE) && name.ends_with(".json");
            ours.then(|| Some((e.metadata().ok()?.modified().ok()?, e.path())))?
        })
        .collect();
    old.sort();
    for (_, path) in old.iter().take(old.len().saturating_sub(KEEP_BEFORE)) {
        if *path != file {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(file)
}

/// The names of the copies made before an import begin with this.
const BEFORE: &str = "before import";

/// What was brought in is told part by part: one that fails does not stop the others.
struct Told<'a>(&'a mut BackupDone);

impl Told<'_> {
    fn of<T>(&mut self, part: BackupPart, result: anyhow::Result<T>) -> Option<T> {
        result
            .inspect_err(|e| {
                tracing::warn!("Settings copy: {} not brought in: {e:#}", part.name());
                self.0.problems.push((part, format!("{e:#}")));
            })
            .ok()
    }
}

async fn apply(services: &Services, p: Plan, done: &mut BackupDone) {
    let state = &services.state;
    let engine = &state.engine;
    let mut told = Told(done);
    if p.engine.is_some() || p.categories.is_some() {
        let now = engine.snapshot().settings.clone();
        let next = p.engine.as_ref().unwrap_or(&now);
        let passed = engine.would_remove(&ShareTry {
            share: next.share.clone(),
            ratio: next.default_ratio_limit,
            seed_time_mins: next.default_seed_time_mins,
            categories: Some(p.categories.clone().unwrap_or_else(|| now.categories.clone())),
        });
        if !passed.is_empty() {
            let hashes = passed.into_iter().map(|(hash, _)| hash).collect();
            if told.of(BackupPart::Settings, engine.keep_at_limit(hashes).await).is_none() {
                // Without it the new limits could remove downloads.
                return;
            }
        }
    }
    // One restart of a session for all of it.
    let hold = engine.hold_restarts();
    if let Some(categories) = p.categories {
        told.of(BackupPart::Categories, engine.set_categories(categories).await);
    }
    if let Some(mut next) = p.engine {
        if let Some(normal) = p.normal_limits
            && told.of(BackupPart::Settings, state.schedule.set_normal(normal)) == Some(false)
        {
            // The hours ended a moment ago.
            (next.upload_limit_kib, next.download_limit_kib) = normal;
        }
        told.of(BackupPart::Settings, engine.replace_settings(next).await);
    }
    if let Some(list) = p.blocklist {
        let s = engine.snapshot().settings.clone();
        let opts = EngineOptions {
            peer_limit_global: s.peer_limit_global,
            peer_limit_default: s.peer_limit_default,
            max_active_seeds: s.max_active_seeds,
            default_seed_time_mins: s.default_seed_time_mins,
            move_completed_to: s.move_completed_to.clone(),
            blocklist: list,
            intake_proxy: s.intake_proxy.clone(),
        };
        let loaded = engine.set_engine_options(opts).await.context("The blocklist was not loaded");
        told.of(BackupPart::Settings, loaded);
    }
    hold.finish().await;
    if let Some(edit) = p.window {
        let part = if p.window_settings { BackupPart::Settings } else { BackupPart::Schedule };
        told.of(part, services.edit_app_settings(edit).await);
    }
    if !p.look.is_empty()
        && told.of(BackupPart::Settings, state.edit_window_json(|m| m.extend(p.look))).is_some()
    {
        // At once: an open window would put what it has back over it with its next change.
        let _ = state.events.send(ServiceEvent::SettingsImported);
    }
    if let Some((alerts, password)) = p.alerts {
        told.of(BackupPart::Settings, state.alerts.set(alerts, password));
    }
    if let Some(list) = p.indexers {
        told.of(BackupPart::Settings, state.indexers.set(list));
    }
    if !p.tags.is_empty() {
        {
            let mut tags = state.webui.tags.lock();
            for tag in p.tags {
                if !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
        }
        state.webui.save_tags();
    }
    if let Some(rss) = p.rss
        && told.of(BackupPart::Rss, state.rss.carry_in(rss)).is_some()
    {
        let _ = state.events.send(ServiceEvent::RssChanged);
    }
    if let Some((servers, secrets)) = p.remotes {
        let carried = state.remote.carry_in(&servers, &secrets);
        told.of(BackupPart::Remotes, carried.map_err(Into::into));
    }
    if !p.torrents.is_empty()
        && let Some(restored) =
            told.of(BackupPart::Torrents, engine.restore(p.torrents).await)
    {
        told.0.torrents_added = restored.added.len();
        told.0.torrents_failed = restored.failed;
    }
    if let Some(web) = p.webui {
        told.of(BackupPart::WebUi, crate::webui::replace(state, web).await);
    }
    let _ = state.events.send(ServiceEvent::SettingsImported);
}

/// Where a copy is read from.
pub enum BackupSource {
    File(PathBuf),
    /// Sent through the Web API.
    Sent(Vec<u8>),
}

impl BackupSource {
    fn read(self) -> anyhow::Result<(PathBuf, Vec<u8>)> {
        match self {
            Self::File(file) => read(&file).map(|bytes| (file, bytes)),
            Self::Sent(bytes) => Ok((PathBuf::new(), bytes)),
        }
    }
}

impl Services {
    /// The text of a copy without passwords, for the Web API.
    pub(crate) async fn backup_text(&self, parts: BackupParts) -> anyhow::Result<String> {
        ensure!(!parts.is_empty(), "Choose what to export");
        let state = self.state.clone();
        tokio::task::spawn_blocking(move || Ok(make(&state, &parts, With::None)?.0)).await?
    }

    /// Writes a copy to `to`; `secrets`: with the passwords, as plain text.
    pub async fn backup_export(
        &self,
        to: PathBuf,
        parts: BackupParts,
        secrets: bool,
    ) -> anyhow::Result<BackupMade> {
        ensure!(!parts.is_empty(), "Choose what to export");
        let state = self.state.clone();
        tokio::task::spawn_blocking(move || {
            let data = state.engine.data_dir();
            if to.parent().is_some_and(|p| bolttorrent_core::adding::same_folder(p, data)) {
                bail!("Choose another folder. BoltTorrent keeps its own files in {}", data.display());
            }
            let with = if secrets { With::Plain } else { With::None };
            let (text, mut made) = make(&state, &parts, with)?;
            write_atomic(&to, text.as_bytes())
                .with_context(|| format!("Could not save {}", to.display()))?;
            tracing::info!("Settings exported to {}", to.display());
            made.file = to;
            Ok(made)
        })
        .await?
    }

    /// What a copy holds and what bringing all of it in would do, with these folders in the place of
    /// the copy's. Changes nothing.
    pub async fn backup_look(
        &self,
        from: BackupSource,
        folders: Vec<(String, PathBuf)>,
    ) -> anyhow::Result<BackupLook> {
        let state = self.state.clone();
        tokio::task::spawn_blocking(move || {
            let (file, bytes) = from.read()?;
            let copy = Copy::open(&bytes)?;
            let take = BackupTake { parts: copy.has(), secrets: false, folders };
            let mut look = plan::plan(&state, &copy, &take)?.told;
            look.file = file;
            Ok(look)
        })
        .await?
    }

    /// Brings in what `take` says of a copy, if it is still the one looked at (`fingerprint`). The
    /// settings as they were are kept first.
    pub async fn backup_import(
        &self,
        from: BackupSource,
        fingerprint: Option<String>,
        take: BackupTake,
    ) -> anyhow::Result<BackupDone> {
        ensure!(!take.parts.is_empty(), "Choose what to import");
        let Ok(turn) = self.state.importing.clone().try_lock_owned() else {
            bail!("Settings are being imported already");
        };
        let services = self.clone();
        // By itself: whoever asked may go away half-way, and it must not stop there.
        let work = async move {
            let _turn = turn;
            let state = services.state.clone();
            let (plan, before) = tokio::task::spawn_blocking(move || {
                let (_, bytes) = from.read()?;
                let copy = Copy::open(&bytes)?;
                ensure!(
                    fingerprint.is_none_or(|f| f == copy.fingerprint),
                    "The file changed after it was opened. Open it again"
                );
                let plan = plan::plan(&state, &copy, &take)?;
                anyhow::Ok((plan, keep_before(&state)?))
            })
            .await??;
            tracing::info!("Importing settings; the ones before are in {}", before.display());
            let mut done = BackupDone { before, ..BackupDone::default() };
            apply(&services, plan, &mut done).await;
            anyhow::Ok(done)
        };
        self.state.rt.spawn(work).await?
    }
}

#[cfg(test)]
mod tests;
