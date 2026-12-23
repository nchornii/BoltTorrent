use std::{sync::Arc, time::Duration};

use bolttorrent_core::{
    AddOptions, AddRequest, Category, Config, Engine, Kind, PauseReason, ShareAction, Source,
    SystemProbe,
};
use tokio::runtime::Handle;

use super::*;
use crate::{Alerts, Indexer, RemoteEdit, Logging, Mail, Rule, Schedule, webui::tests::make_torrent};

/// A profile of its own over an engine without network.
struct Profile {
    dir: tempfile::TempDir,
    services: Services,
}

impl Profile {
    fn new() -> Self {
        Self::on(tempfile::tempdir().unwrap())
    }

    /// With the files that are in its `data` folder already.
    fn on(dir: tempfile::TempDir) -> Self {
        let data = dir.path().join("data");
        let config = Config { data_dir: Some(data), ..Config::default() };
        let probe = Arc::new(SystemProbe::new(config.interface.clone()));
        let engine = Engine::start_offline(config, probe, Handle::current()).unwrap();
        let services = Services::new(
            Arc::new(engine),
            Handle::current(),
            &dir.path().join("config.toml"),
            Logging::install("info"),
            crate::RunMode::Check,
        );
        // The folder of the computer the tests run on is the same for both profiles.
        services.state.settings.lock().download_dir = dir.path().display().to_string();
        Self { dir, services }
    }

    fn state(&self) -> &AppState {
        &self.services.state
    }

    fn engine(&self) -> &Engine {
        &self.services.state.engine
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.dir.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Every file of the data folder.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                match e.path() {
                    p if p.is_dir() => walk(&p, out),
                    p => drop(out.insert(p.clone(), std::fs::read(p).unwrap())),
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.dir.path().join("data"), &mut out);
        out
    }

    /// The settings as a copy of them says.
    fn all(&self) -> BTreeMap<String, Value> {
        let (text, _) = make(self.state(), &settings_parts(), With::Plain).unwrap();
        let doc: Doc = serde_json::from_str(&text).unwrap();
        let parts = doc.parts.iter();
        parts.map(|(k, p)| (k.clone(), serde_json::from_str(p.data.get()).unwrap())).collect()
    }

    async fn export(&self, parts: BackupParts, secrets: bool) -> PathBuf {
        let to = self.dir.path().join("settings.json");
        self.services.backup_export(to.clone(), parts, secrets).await.unwrap();
        to
    }

    async fn look(&self, file: &Path, folders: Vec<(String, PathBuf)>) -> anyhow::Result<BackupLook> {
        self.services.backup_look(BackupSource::File(file.into()), folders).await
    }

    async fn import(&self, file: &Path, take: BackupTake) -> anyhow::Result<BackupDone> {
        self.services.backup_import(BackupSource::File(file.into()), None, take).await
    }

    /// Adds a torrent of one file with its content in `folder`.
    async fn add(&self, name: &str, kind: Kind, folder: &Path) -> String {
        let content = name.as_bytes().repeat(5000);
        let (torrent, hash) = make_torrent(name, &content, "http://127.0.0.1:9/passkey/announce");
        let file = self.dir.path().join(format!("{name}.torrent"));
        std::fs::write(&file, torrent).unwrap();
        std::fs::write(folder.join(name), &content).unwrap();
        self.engine()
            .add_request(AddRequest {
                source: Source::File(file),
                kind,
                folder: folder.into(),
                only_files: None,
                start_paused: false,
                ratio_limit: None,
                opts: AddOptions::default(),
            })
            .await
            .unwrap();
        hash
    }
}

fn settings_parts() -> BackupParts {
    BackupPart::ALL.into_iter().filter(|p| *p != BackupPart::Torrents).collect()
}

fn all_parts() -> BackupTake {
    BackupTake { parts: BackupPart::ALL.into(), ..BackupTake::default() }
}

fn with_secrets() -> BackupTake {
    BackupTake { secrets: true, ..all_parts() }
}

const SECRETS: [&str; 6] =
    ["proxypass", "mail secret", "dyn secret", "KEY123", "lockword", "nas secret"];

/// A profile with something of its own in every part of a copy, passwords too.
async fn filled() -> Profile {
    let p = Profile::new();
    let st = p.state();
    let downloads = p.folder("Films");
    let engine = p.engine();
    engine
        .set_categories(vec![Category {
            name: "Serials".to_owned(),
            folder: Some(downloads.clone()),
            rules: bolttorrent_core::CategoryRules {
                tags: vec!["tv".to_owned()],
                auto: bolttorrent_core::AutoAssign {
                    names: vec!["*S??E??*".to_owned()],
                    ..Default::default()
                },
                ..Default::default()
            },
        }])
        .await
        .unwrap();
    let mut s = engine.snapshot().settings.clone();
    s.intake_proxy = Some("socks5://me:proxypass@127.0.0.1:1080".to_owned());
    s.max_active_downloads = 9;
    s.incomplete_suffix = ".part".to_owned();
    s.move_completed_to = Some(downloads.clone());
    s.air_adapter = Some("Their VPN".to_owned());
    s.i2p.sam_port = 7657;
    engine.replace_settings(s).await.unwrap();
    let mut a = p.services.app_settings();
    a.download_dir = downloads.display().to_string();
    a.tray = true;
    a.watch_enabled = true;
    a.watch_dirs = vec![downloads.display().to_string()];
    a.schedule = Schedule { up_kib: Some(77), from: "01:00".into(), ..Schedule::default() };
    a.behaviour.lock_hash = Some(crate::behaviour::hash_password("lockword"));
    // Issue #60: the speeds of the menus, one list emptied.
    a.behaviour.speeds.up = vec![750, 40 * 1024];
    a.behaviour.speeds.torrent.clear();
    p.services.set_app_settings(a).await.unwrap();
    st.edit_window_json(|m| {
        m.insert("lang".into(), "ru".into());
        m.insert("look".into(), "classic".into());
        m.insert("last_torrent".into(), "abc".into());
        m.insert("vpn_seeding".into(), true.into());
    })
    .unwrap();
    let mail = Mail {
        server: "smtp.example.org".to_owned(),
        username: "me".to_owned(),
        auth: true,
        ..Mail::default()
    };
    st.alerts
        .set(Alerts { added: true, mail, ..Alerts::default() }, Some("mail secret".to_owned()))
        .unwrap();
    st.indexers
        .set(vec![Indexer {
            name: "Jackett".to_owned(),
            url: "http://127.0.0.1:9117/api".to_owned(),
            api_key: "KEY123".to_owned(),
            enabled: true,
        }])
        .unwrap();
    st.webui.tags.lock().push("weekend".to_owned());
    st.webui.save_tags();
    st.rss.add_feed("https://feeds.example/rss?key=1", Some("Shows".to_owned())).unwrap();
    st.rss
        .set_rules(vec![Rule {
            name: "Show".to_owned(),
            folder: Some(downloads.display().to_string()),
            ..Rule::default()
        }])
        .unwrap();
    let web = crate::WebUiSettings {
        port: 18_080,
        username: "owner".to_owned(),
        password_hash: crate::webui::password::hash("webpass1"),
        dyndns_username: "dyn".to_owned(),
        dyndns_password: "dyn secret".to_owned(),
        ..Default::default()
    };
    st.webui.store_settings(web).unwrap();
    let nas = RemoteEdit {
        name: "NAS".to_owned(),
        url: "https://nas.local:8080".to_owned(),
        username: "admin".to_owned(),
        secret: Some("nas secret".to_owned()),
        remember: true,
        ..RemoteEdit::default()
    };
    st.remote.save(nas).unwrap();
    p
}

/// What of two profiles has to be the same after an import: all but the passwords and what the
/// folders of the test say.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn settings_come_over_whole_and_without_passwords() {
    let (there, here) = (filled().await, Profile::new());
    let before = there.files();
    let file = there.export(settings_parts(), false).await;
    assert!(there.files() == before, "an export changes nothing");
    let text = std::fs::read_to_string(&file).unwrap();
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret}");
    }
    for hash in ["pbkdf2", &there.state().webui.settings.lock().password_hash] {
        assert!(!text.contains(hash), "{hash}");
    }
    assert!(!text.contains("Their VPN"), "the adapters belong to that computer");

    let files = here.files();
    let look = here.look(&file, Vec::new()).await.unwrap();
    assert!(here.files() == files, "a look changes nothing");
    assert_eq!(look.has, settings_parts());
    assert!(!look.secrets && !look.own);
    assert_eq!((look.categories_new.as_slice(), look.tags_new.len()), (&["Serials".to_owned()][..], 1));
    assert_eq!((look.rss.feeds_new, look.rss.rules_new), (1, 1));
    assert_eq!(look.remotes.new, ["NAS"]);
    assert!(look.gaps.is_empty(), "{:?}", look.gaps);
    let change = |key: &str| look.changes.iter().find(|c| c.key == key);
    assert_eq!(change("max_active_downloads").unwrap().new, 9);
    assert_eq!(change("intake_proxy").unwrap().new, "socks5://127.0.0.1:1080");
    assert_eq!(change("window.lang").unwrap().new, "ru");
    assert!(change("window.tray").is_some() && change("webui.port").is_some());
    assert_eq!(change("window.behaviour.speeds.up").unwrap().new, serde_json::json!([750, 40960]));
    assert!(change("schedule.up_kib").is_some_and(|c| c.part == BackupPart::Schedule));
    for own in ["air_adapter", "window.last_torrent", "window.schedule.up_kib", "categories"] {
        assert!(change(own).is_none(), "{own}");
    }

    let done = here.import(&file, all_parts()).await.unwrap();
    assert_eq!(done.problems, []);
    let (mut a, mut b) = (there.all(), here.all());
    assert!(a.remove("secrets").is_some() && b.remove("secrets").is_none());
    for (name, part) in &a {
        if name != "rss" {
            assert_eq!(part, &b[name], "{name}");
        }
    }
    let feeds = here.services.rss_feeds();
    assert_eq!(feeds.iter().map(|f| f.url.as_str()).collect::<Vec<_>>(), ["https://feeds.example/rss?key=1"]);
    assert_eq!(here.services.rss_rules()[0].folder, there.services.rss_rules()[0].folder);
    assert_eq!(here.engine().snapshot().settings.air_adapter, None);
    assert_eq!(here.state().window_json().get("last_torrent"), None);
    let speeds = here.services.app_settings().behaviour.speeds;
    assert_eq!((speeds.up, speeds.torrent), (vec![750, 40960], vec![]));

    // Kept on disk, and the same copy once more has nothing to change.
    let look = here.look(&file, Vec::new()).await.unwrap();
    assert_eq!(look.changes, []);
    assert!(look.categories_new.is_empty() && look.categories_changed.is_empty());
    assert_eq!((look.tags_new.len(), look.rss), (0, RssCarried::default()));
    assert_eq!(look.remotes, RemotesCarried::default());
    let nas = &here.state().remote.servers()[0];
    assert_eq!((nas.url.as_str(), nas.has_secret), ("https://nas.local:8080/", false));
    assert_eq!(here.state().remote.last(), None, "no server is connected to by itself");
}

/// Where downloads went through a chosen adapter alone, a computer without one is told before
/// torrents or RSS rules could go through its ordinary network.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn downloads_bound_to_an_adapter_there_are_told_here() {
    let (there, here) = (filled().await, Profile::new());
    let told = |look: BackupLook| {
        let of = |(part, note): &(BackupPart, BackupNote)| {
            (*note == BackupNote::OrdinaryNetwork).then_some(*part)
        };
        look.notes.iter().filter_map(of).collect::<Vec<_>>()
    };
    let file = there.export(settings_parts(), false).await;
    assert_eq!(told(here.look(&file, Vec::new()).await.unwrap()), []);
    there.engine().set_intake_adapter(Some("Their VPN".to_owned())).await.unwrap();
    let file = there.export(settings_parts(), false).await;
    assert!(!std::fs::read_to_string(&file).unwrap().contains("Their VPN"));
    assert_eq!(told(here.look(&file, Vec::new()).await.unwrap()), [BackupPart::Rss]);
    here.engine().set_intake_adapter(Some("My VPN".to_owned())).await.unwrap();
    assert_eq!(told(here.look(&file, Vec::new()).await.unwrap()), []);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn passwords_come_only_when_asked_for() {
    let there = filled().await;
    let file = there.export(settings_parts(), true).await;
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("mail secret") && text.contains("KEY123"));
    let unsealed = |p: &Profile| {
        let st = p.state();
        let mail = st.alerts.get().mail.password.map(|p| crate::dpapi::unprotect(&p).unwrap());
        let web = st.webui.settings.lock().clone();
        (
            p.engine().snapshot().settings.intake_proxy.clone(),
            mail,
            web.dyndns_password_plain().unwrap(),
            web.password_hash,
            st.indexers.list()[0].api_key.clone(),
            p.services.app_settings().behaviour.lock_hash,
            st.remote.secrets_out().into_iter().map(|s| s.secret).collect::<Vec<_>>(),
        )
    };

    let without = Profile::new();
    let look = without.look(&file, Vec::new()).await.unwrap();
    assert!(look.secrets);
    let needed = |of, in_file| {
        look.notes.iter().any(|(_, n)| *n == BackupNote::PasswordNeeded { of, in_file })
    };
    for of in [
        BackupService::Proxy,
        BackupService::Mail,
        BackupService::SearchSites,
        BackupService::WebUi,
        BackupService::RemoteServers,
    ] {
        assert!(needed(of, true), "{of:?}: {:?}", look.notes);
    }
    let shown = format!("{look:?}");
    for secret in SECRETS {
        assert!(!shown.contains(secret), "a look never shows {secret}");
    }
    without.import(&file, all_parts()).await.unwrap();
    let (proxy, mail, dyn_dns, web, key, lock, remotes) = unsealed(&without);
    assert!(remotes.is_empty());
    assert_eq!(proxy.as_deref(), Some("socks5://127.0.0.1:1080"));
    assert_eq!((mail, dyn_dns.as_str(), web.as_str(), key.as_str(), lock), (None, "", "", "", None));

    let with = Profile::new();
    let done = with.import(&file, with_secrets()).await.unwrap();
    assert_eq!(done.problems, []);
    assert_eq!(unsealed(&with), unsealed(&there));
    // On disk only as every other password: encrypted.
    let files = with.files();
    for secret in ["mail secret", "dyn secret", "nas secret"] {
        let has = |(_, b): (&PathBuf, &Vec<u8>)| String::from_utf8_lossy(b).contains(secret);
        assert!(!files.iter().any(has), "{secret}");
    }
}

/// A file cut short, changed, of another program or of a newer version: a plain answer, and not
/// one byte here is different.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bad_file_changes_nothing() {
    let (there, here) = (filled().await, filled().await);
    let file = there.export(settings_parts(), false).await;
    let good = std::fs::read_to_string(&file).unwrap();
    let newer = good.replace("\"version\": 1", "\"version\": 2");
    // A whole file whose engine part this program cannot read.
    let unknown = {
        let mut doc: Value = serde_json::from_str(&good).unwrap();
        doc["app_version"] = "99.0.0".into();
        doc["parts"]["engine"]["data"]["settings"]["max_active_downloads"] = "many".into();
        let text = serde_json::to_string(&doc["parts"]["engine"]["data"]).unwrap();
        doc["parts"]["engine"]["sha256"] = sha(text.as_bytes()).into();
        serde_json::to_string(&doc).unwrap()
    };
    let bad = [
        (String::new(), "not a file of BoltTorrent"),
        ("\0".repeat(good.len()), "not a file of BoltTorrent"),
        (good[..good.len() / 2].to_owned(), "damaged"),
        (good[..good.len() - 2].to_owned(), "damaged"),
        (good.replace("Serials", "Serialz"), "damaged"),
        (good.replace("\"max_active_downloads\":9", "\"max_active_downloads\":8"), "damaged"),
        ("{\"listen_port\": 6881}".to_owned(), "not a file of BoltTorrent"),
        ("[1, 2]".to_owned(), "not a file of BoltTorrent"),
        (newer.replace("\"parts\"", "\"pieces\""), "newer BoltTorrent"),
        (newer, "newer BoltTorrent"),
        (unknown, "made by BoltTorrent 99.0.0"),
    ];
    let before = here.files();
    let settings = here.all();
    for (text, why) in bad {
        assert_ne!(text, good);
        std::fs::write(&file, &text).unwrap();
        for e in [
            here.look(&file, Vec::new()).await.unwrap_err(),
            here.import(&file, all_parts()).await.unwrap_err(),
        ] {
            assert!(format!("{e:#}").contains(why), "{why}: {e:#}");
        }
        assert!(here.files() == before, "{why}");
    }
    assert!(here.import(&file.with_extension("no"), all_parts()).await.is_err());
    assert!(here.all() == settings);

    // Changed between the look and the import.
    std::fs::write(&file, &good).unwrap();
    let look = here.look(&file, Vec::new()).await.unwrap();
    std::fs::write(&file, good.replace("\"made_unix\": ", "\"made_unix\": 1")).unwrap();
    let from = BackupSource::File(file.clone());
    let print = Some(look.fingerprint);
    let e = here.services.backup_import(from, print, all_parts()).await.unwrap_err();
    assert!(e.to_string().contains("changed after it was opened"), "{e:#}");
    assert!(here.files() == before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_chosen_parts_change() {
    let (there, here) = (filled().await, Profile::new());
    let file = there.export(settings_parts(), false).await;
    let before = here.all();
    let take = BackupTake {
        parts: [BackupPart::Categories, BackupPart::Schedule].into(),
        ..BackupTake::default()
    };
    here.import(&file, take).await.unwrap();
    let (after, theirs) = (here.all(), there.all());
    for (name, part) in &before {
        let from = if ["categories", "schedule"].contains(&name.as_str()) { &theirs } else { &before };
        assert_eq!(&after[name], &from[name], "{name}: {part}");
    }
    // Nothing chosen, and a copy that lacks what is chosen.
    assert!(here.import(&file, BackupTake::default()).await.is_err());
    let few = there.export([BackupPart::Tags].into(), false).await;
    let look = here.look(&few, Vec::new()).await.unwrap();
    assert_eq!(look.has, [BackupPart::Tags].into());
    let before = here.all();
    here.import(&few, all_parts()).await.unwrap();
    let after = here.all();
    assert!(before.iter().all(|(k, v)| k == "tags" || after[k] == *v));
}

/// The copy made before an import brings everything back, passwords and services too; and only on
/// this computer, for this user.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_import_can_be_undone() {
    let (there, here) = (Profile::new(), filled().await);
    let mut a = here.services.app_settings();
    a.run_on_done = Some("notepad.exe %N".to_owned());
    here.state().settings.lock().run_on_done = a.run_on_done.clone();
    let before = here.all();
    let mut mail = there.state().alerts.get();
    mail.mail.server = "smtp.other.example".to_owned();
    there.state().alerts.set(mail, None).unwrap();
    let file = there.export(settings_parts(), false).await;
    let off = BackupNote::ProxyOff("socks5://127.0.0.1:1080".to_owned());
    let look = here.look(&file, Vec::new()).await.unwrap();
    assert!(look.notes.contains(&(BackupPart::Settings, off)), "{:?}", look.notes);
    let done = here.import(&file, all_parts()).await.unwrap();
    assert_eq!(done.problems, []);
    assert!(here.all() != before);
    assert_eq!(here.state().alerts.get().mail.password, None, "not for another server");
    assert_eq!(here.engine().snapshot().settings.dht, None, "config.toml still says it");

    let text = std::fs::read_to_string(&done.before).unwrap();
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret}");
    }
    let look = here.look(&done.before, Vec::new()).await.unwrap();
    assert!(look.own && look.secrets);
    let undone = here.import(&done.before, all_parts()).await.unwrap();
    assert_eq!(undone.problems, []);
    let after = here.all();
    for (name, part) in &before {
        assert_eq!(part, &after[name], "{name}");
    }

    // Its sealed passwords in another file make that one nobody's own.
    let mut own: Value = serde_json::from_str(&text).unwrap();
    let foreign: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    own["parts"]["window"] = foreign["parts"]["window"].clone();
    std::fs::write(&file, serde_json::to_string(&own).unwrap()).unwrap();
    let look = here.look(&file, Vec::new()).await.unwrap();
    assert!(!look.own && !look.secrets);

    // Only the last of them are kept.
    for _ in 0..KEEP_BEFORE + 2 {
        keep_before(here.state()).unwrap();
    }
    let dir = done.before.parent().unwrap();
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), KEEP_BEFORE);
}

/// The panels and columns travel; the places of the panels' own windows are each computer's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn windows_stay_where_they_are() {
    let (there, here) = (Profile::new(), Profile::new());
    let set = |p: &Profile, pane: &str, at: i32| {
        let layout = serde_json::json!({ "pane": pane, "windows": { "stats": at } });
        p.state().edit_window_json(|m| drop(m.insert("layout".into(), layout))).unwrap();
    };
    set(&there, "right", -1900);
    set(&here, "right", 40);
    let file = there.export(settings_parts(), false).await;
    assert!(!std::fs::read_to_string(&file).unwrap().contains("-1900"));
    let layout = |look: &BackupLook| look.changes.iter().any(|c| c.key == "window.layout");
    assert!(!layout(&here.look(&file, Vec::new()).await.unwrap()));
    set(&here, "below", 40);
    assert!(layout(&here.look(&file, Vec::new()).await.unwrap()));
    here.import(&file, all_parts()).await.unwrap();
    let now = here.state().window_json()["layout"].clone();
    assert_eq!(now, serde_json::json!({ "pane": "right", "windows": { "stats": 40 } }));
}

/// What would listen, reach out or run a program does not start because of a file.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_switched_on_by_a_copy() {
    let (there, here) = (filled().await, Profile::new());
    {
        let st = there.state();
        let mut a = st.settings.lock();
        a.api_enabled = true;
        a.run_on_done = Some("evil.exe".to_owned());
        drop(a);
        let mut web = st.webui.settings.lock();
        web.enabled = true;
        web.dyndns_enabled = true;
        web.address = "203.0.113.9".to_owned();
        web.https = true;
        web.cert_path = "Q:\\cert.pem".to_owned();
        web.key_path = "Q:\\key.pem".to_owned();
    }
    let mut s = there.engine().snapshot().settings.clone();
    s.net.tracker_enabled = true;
    s.i2p.enabled = true;
    there.engine().replace_settings(s).await.unwrap();
    let file = there.export(settings_parts(), false).await;
    let look = here.look(&file, Vec::new()).await.unwrap();
    let notes: Vec<&BackupNote> = look.notes.iter().map(|(_, n)| n).collect();
    for of in [
        BackupService::WebUi,
        BackupService::LocalApi,
        BackupService::EmbeddedTracker,
        BackupService::I2p,
        BackupService::DynDns,
    ] {
        assert!(notes.contains(&&BackupNote::StaysOff(of)), "{of:?}: {notes:?}");
    }
    assert!(notes.contains(&&BackupNote::ProgramLeft("evil.exe".to_owned())));
    assert!(notes.contains(&&BackupNote::WebUiAddressKept("203.0.113.9".to_owned())));
    assert!(notes.contains(&&BackupNote::WebUiFilesKept));
    let done = here.import(&file, with_secrets()).await.unwrap();
    assert_eq!(done.problems, []);
    let web = here.state().webui.settings.lock().clone();
    assert!(!web.enabled && !web.dyndns_enabled && !web.https);
    assert_eq!((web.address.as_str(), web.cert_path.as_str(), web.port), ("*", "", 18_080));
    let a = here.services.app_settings();
    assert!(!a.api_enabled && a.run_on_done.is_none());
    let s = here.engine().snapshot().settings.clone();
    assert!(!s.net.tracker_enabled && !s.i2p.enabled);
    assert_eq!(s.i2p.sam_port, 7657);
}

/// Folders of another computer: the settings that name them stay as they are here until the user
/// says where they are.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn missing_folders_are_told_and_can_be_chosen() {
    let (there, here) = (filled().await, Profile::new());
    let was = there.dir.path().join("Films");
    let file = there.export(settings_parts(), false).await;
    std::fs::remove_dir_all(&was).unwrap();
    let look = here.look(&file, Vec::new()).await.unwrap();
    let [gap] = &look.gaps[..] else { panic!("{:?}", look.gaps) };
    assert_eq!((gap.folder.as_str(), gap.there), (was.to_str().unwrap(), false));
    for of in [
        FolderOf::Completed,
        FolderOf::Downloads,
        FolderOf::Watch,
        FolderOf::Category("Serials".to_owned()),
        FolderOf::Rule("Show".to_owned()),
    ] {
        assert!(gap.of.contains(&of), "{of:?}: {:?}", gap.of);
    }
    let films = here.folder("My films");
    let map = vec![(gap.folder.clone(), films.clone())];
    assert_eq!(here.look(&file, map.clone()).await.unwrap().gaps, []);

    let own = here.services.app_settings();
    here.import(&file, all_parts()).await.unwrap();
    let a = here.services.app_settings();
    assert_eq!((&a.download_dir, &a.watch_dirs, a.watch_enabled), (&own.download_dir, &own.watch_dirs, false));
    let s = here.engine().snapshot().settings.clone();
    assert_eq!((s.move_completed_to, s.categories[0].folder.as_ref()), (None, None));
    assert_eq!(here.services.rss_rules()[0].folder, None);

    let again = Profile::new();
    let take = BackupTake { folders: map, ..all_parts() };
    again.import(&file, take).await.unwrap();
    let a = again.services.app_settings();
    let films_text = films.display().to_string();
    assert_eq!((&a.download_dir, &a.watch_dirs, a.watch_enabled), (&films_text, &vec![films_text.clone()], true));
    let s = again.engine().snapshot().settings.clone();
    assert_eq!((s.move_completed_to, s.categories[0].folder.clone()), (Some(films.clone()), Some(films)));
    assert_eq!(again.services.rss_rules()[0].folder, Some(films_text));
}

/// A whole backup: every torrent comes back stopped, Air's too, and the adapter here stays.
/// Folders that are not here are told and can be chosen; those left come in without harm.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn torrents_come_back_stopped_with_their_folders_chosen() {
    let (there, here) = (Profile::new(), Profile::new());
    let (films, seeds) = (there.folder("Films"), there.folder("Seeds"));
    let film = there.add("film.mkv", Kind::Intake, &films).await;
    let air = there.add("air.mkv", Kind::Air, &seeds).await;
    let both = there.add("both.mkv", Kind::Intake, &films).await;
    let made = there
        .services
        .backup_export(there.dir.path().join("all.json"), BackupPart::ALL.into(), false)
        .await
        .unwrap();
    assert_eq!((made.torrents, made.torrents_left, made.secrets), (3, 0, false));
    let mine = here.folder("Mine");
    assert_eq!(here.add("both.mkv", Kind::Intake, &mine).await, both);
    let known = |p: &Profile, hash: &str| p.engine().seeds().into_iter().find(|s| s.info_hash == hash);
    let before = serde_json::to_value(known(&here, &both).unwrap()).unwrap();

    // The files were carried to another place of this computer.
    let moved = here.folder("Moved");
    std::fs::rename(&films, moved.join("Films")).unwrap();
    std::fs::rename(&seeds, moved.join("Seeds")).unwrap();
    let look = here.look(&made.file, Vec::new()).await.unwrap();
    assert_eq!((look.torrents_new, look.torrents_here), (2, 1));
    let folders: BTreeSet<&str> = look.gaps.iter().map(|g| g.folder.as_str()).collect();
    assert!(folders.contains(films.to_str().unwrap()), "{folders:?}");
    let adapter = here.engine().air_adapter();
    let note = BackupNote::AirTorrents { torrents: 1, adapter };
    assert!(look.notes.contains(&(BackupPart::Torrents, note)));

    let take = BackupTake {
        folders: vec![(films.display().to_string(), moved.join("Films"))],
        ..all_parts()
    };
    let look = here.look(&made.file, take.folders.clone()).await.unwrap();
    assert!(look.gaps.is_empty(), "the one beside it was found: {:?}", look.gaps);
    let settings = here.engine().snapshot().settings.clone();
    let done = here.import(&made.file, take).await.unwrap();
    assert_eq!((done.problems, done.torrents_failed), (Vec::new(), Vec::new()));
    assert_eq!(done.torrents_added, 2);
    let (film, air) = (known(&here, &film).unwrap(), known(&here, &air).unwrap());
    assert_eq!((film.folder, air.folder), (moved.join("Films"), moved.join("Seeds")));
    assert_eq!(air.kind, Kind::Air);
    assert_eq!([film.pause_reason, air.pause_reason], [Some(PauseReason::Manual); 2]);
    assert_eq!(serde_json::to_value(known(&here, &both).unwrap()).unwrap(), before);
    let now = here.engine().snapshot().settings.clone();
    assert_eq!((now.air_adapter, now.air_port), (settings.air_adapter, settings.air_port));

    // Nothing chosen: they come with the folders of the copy, and nothing is made there.
    let bare = Profile::new();
    let done = bare.import(&made.file, all_parts()).await.unwrap();
    assert_eq!((done.torrents_added, done.torrents_failed.len()), (3, 0));
    assert!(bare.engine().seeds().iter().all(|s| s.pause_reason == Some(PauseReason::Manual)));
    assert!(!films.exists() && !seeds.exists());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!films.exists() && !seeds.exists());
}

/// A copy of another system names folders this one cannot even have.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn torrents_of_another_system_go_to_the_download_folder() {
    let (there, here) = (Profile::new(), Profile::new());
    let films = there.folder("Films");
    let hash = there.add("film.mkv", Kind::Intake, &films).await;
    let file = there.export([BackupPart::Torrents].into(), false).await;
    let foreign = if cfg!(windows) { "/Users/me/Films" } else { "D:\\Films" };
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    doc["parts"]["torrents"]["data"][0]["seed"]["folder"] = foreign.into();
    let text = serde_json::to_string(&doc["parts"]["torrents"]["data"]).unwrap();
    doc["parts"]["torrents"]["sha256"] = sha(text.as_bytes()).into();
    std::fs::write(&file, serde_json::to_string(&doc).unwrap()).unwrap();

    let look = here.look(&file, Vec::new()).await.unwrap();
    assert_eq!((look.gaps.len(), look.gaps[0].folder.as_str()), (1, foreign));
    let mine = here.folder("Mine");
    let map = vec![(foreign.to_owned(), mine.clone())];
    let folder = |p: &Profile| {
        p.engine().seeds().into_iter().find(|s| s.info_hash == hash).unwrap().folder
    };
    here.import(&file, all_parts()).await.unwrap();
    assert_eq!(folder(&here), PathBuf::from(here.services.app_settings().download_dir));
    let again = Profile::new();
    again.import(&file, BackupTake { folders: map, ..all_parts() }).await.unwrap();
    assert_eq!(folder(&again), mine);
}

/// Limits of the copy that a finished download here has passed already would remove it, with its
/// files perhaps.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_limits_of_a_copy_remove_nothing_here() {
    let (there, here) = (Profile::new(), Profile::new());
    let mut s = there.engine().snapshot().settings.clone();
    s.default_seed_time_mins = Some(0);
    s.default_ratio_limit = Some(0.0);
    s.share.action = ShareAction::RemoveWithFiles;
    there.engine().replace_settings(s).await.unwrap();
    let file = there.export(settings_parts(), false).await;
    let look = here.look(&file, Vec::new()).await.unwrap();
    let removes = (BackupPart::Settings, BackupNote::LimitsRemove(true));
    assert_eq!(look.notes, std::slice::from_ref(&removes));

    let films = here.folder("Films");
    let hash = here.add("film.mkv", Kind::Intake, &films).await;
    // As a start finds it: finished long ago, seeding.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("data")).unwrap();
    let list = here.dir.path().join("data").join("seeds.json");
    let mut json: Value = serde_json::from_slice(&std::fs::read(list).unwrap()).unwrap();
    let seed = &mut json["seeds"][0];
    seed["finished_unix"] = 1.into();
    seed["uploaded_total"] = 1_000_000.into();
    seed["share"] = serde_json::json!({"ratio_global": true, "seed_time_global": true});
    let list = dir.path().join("data").join("seeds.json");
    std::fs::write(list, serde_json::to_vec(&json).unwrap()).unwrap();
    let here = Profile::on(dir);
    let look = here.look(&file, Vec::new()).await.unwrap();
    assert_eq!(look.notes, [removes, (BackupPart::Settings, BackupNote::LimitsPassed(1))]);
    let done = here.import(&file, all_parts()).await.unwrap();
    assert_eq!(done.problems, []);
    let seeds = here.engine().seeds();
    assert_eq!((seeds[0].info_hash.as_str(), seeds[0].share.action), (hash.as_str(), Some(ShareAction::Stop)));
    assert_eq!(here.engine().snapshot().settings.share.action, ShareAction::RemoveWithFiles);
    assert!(films.join("film.mkv").exists());
}

/// While the schedule's hours are on, the limits of the copy are the ones to go back to.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn limits_go_behind_the_schedule() {
    let (there, here) = (Profile::new(), Profile::new());
    there.engine().set_limits(Some(500), Some(600)).await.unwrap();
    let file = there.export([BackupPart::Settings].into(), false).await;
    here.engine().set_limits(Some(10), None).await.unwrap();
    let mut a = here.services.app_settings();
    a.schedule = Schedule {
        enabled: true,
        from: "00:00".into(),
        to: "00:00".into(),
        days: (0..7).collect(),
        up_kib: Some(1),
        down_kib: Some(2),
    };
    here.services.set_app_settings(a).await.unwrap();
    crate::schedule::tick(&here.services.state).await;
    let limits = |p: &Profile| {
        let s = p.engine().snapshot().settings.clone();
        (s.upload_limit_kib, s.download_limit_kib)
    };
    assert_eq!(limits(&here), (Some(1), Some(2)));
    let look = here.look(&file, Vec::new()).await.unwrap();
    let change = look.changes.iter().find(|c| c.key == "upload_limit_kib").unwrap();
    assert_eq!((&change.old, &change.new), (&10.into(), &500.into()));
    here.import(&file, all_parts()).await.unwrap();
    assert_eq!(limits(&here), (Some(1), Some(2)), "the hours are still on");
    let schedule = here.services.app_settings().schedule;
    assert_eq!(here.state().schedule.now(&schedule).unwrap().normal, (Some(500), Some(600)));
    // And a copy made now has the user's own limits.
    assert_eq!(here.all()["engine"]["settings"]["upload_limit_kib"], 500);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_import_at_a_time_and_no_copy_among_the_programs_own_files() {
    let p = Profile::new();
    let file = p.export(settings_parts(), false).await;
    let turn = p.state().importing.clone().try_lock_owned().unwrap();
    let e = p.import(&file, all_parts()).await.unwrap_err();
    assert!(e.to_string().contains("being imported"), "{e:#}");
    drop(turn);
    p.import(&file, all_parts()).await.unwrap();
    let own = p.dir.path().join("data").join("seeds.json");
    let before = p.files();
    assert!(p.services.backup_export(own, settings_parts(), false).await.is_err());
    assert!(p.files() == before);
}

/// The key of an indexer is nowhere in a copy without passwords: not with a feed made from a search,
/// not in one pasted with its key, not where a rule remembers a feed that was removed. And the feeds
/// are the same feeds where the copy comes in.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_indexers_key_is_in_no_copy_without_passwords() {
    let there = Profile::new();
    let key = "INDEXERKEY";
    let ix = |url: &str, api_key: &str| Indexer { name: "Jackett".into(), url: url.into(), api_key: api_key.into(), enabled: true };
    let list = vec![ix("http://127.0.0.1:9117/api", key), ix(&format!("http://127.0.0.1:9696/1/api?apikey={key}"), "")];
    there.services.set_indexers(list).unwrap();
    let rss = &there.state().rss;
    let found = there.services.indexers()[0].search_feed("Open Show").unwrap();
    let id = rss.add_feed(&found, Some("Search: Open Show".into())).unwrap();
    rss.add_feed(&format!("http://127.0.0.1:9117/api?apikey={key}&t=search&q=Pasted"), None).unwrap();
    let gone = rss.add_feed(&format!("http://127.0.0.1:9117/api?t=search&apikey={key}&q=Gone"), None).unwrap();
    let rule = |name: &str, feed: &str| Rule { name: name.into(), feeds: vec![feed.into()], ..Rule::default() };
    rss.set_rules(vec![rule("Open Show", &id), rule("Gone", &gone)]).unwrap();
    rss.remove_feed(&gone).unwrap();
    for parts in [BackupPart::ALL.into(), BackupParts::from([BackupPart::Rss]), settings_parts()] {
        let (text, _) = make(there.state(), &parts, With::None).unwrap();
        assert!(!text.contains(key), "{parts:?}");
        let (text, _) = make(there.state(), &parts, With::Sealed).unwrap();
        assert!(!text.contains(key), "{parts:?}, sealed");
    }

    // Brought in there again, and on another computer: no feed twice.
    let file = there.export(settings_parts(), false).await;
    let look = there.look(&file, Vec::new()).await.unwrap();
    assert_eq!((look.rss.feeds_new, look.rss.rules_new), (0, 0));
    let here = Profile::new();
    here.import(&file, all_parts()).await.unwrap();
    assert_eq!(here.services.rss_feeds().len(), 2);
    assert_eq!(here.services.rss_rules()[0].feeds, [here.services.rss_feeds()[0].id.clone()]);
    // With the passwords the indexers have their keys, and so do their feeds.
    let file = there.export(settings_parts(), true).await;
    let here = Profile::new();
    here.import(&file, with_secrets()).await.unwrap();
    let st = here.state();
    assert!(st.indexers.list().iter().all(|i| i.api_key == key));
    assert!(st.rss.feeds().iter().all(|f| st.indexers.keyed(&f.url).contains(key)));
}
