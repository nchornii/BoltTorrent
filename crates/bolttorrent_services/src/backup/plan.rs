//! What bringing a copy in would do, worked out before anything changes: the settings as they would
//! be, checked, each with what is different, and what the user should know first.

use std::{collections::HashSet, path::Path};

use anyhow::Context;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use bolttorrent_core::{
    Category, DownloadPath, EngineSettings, ShareAction, ShareTry, TmmChange,
    adding::same_folder,
    engine::{Returning, checked_categories, overlay, settings_in},
    store::{Kind, Seed},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, value::RawValue};

use super::{
    BackupChange, BackupLook, BackupNote as Note, BackupPart as Part, BackupService as Service,
    BackupTake, Copy, EnginePart, FolderOf, LAYOUT_WINDOWS, OWN_WINDOW, Secrets, places,
    places::Places, without_login,
};
use crate::{
    Alerts, AppSettings, Indexer,
    remote::{CarriedSecret, CarriedServer},
    rss::RssCarry,
    schedule::{Limits, Schedule},
    state::AppState,
    webui::WebUiSettings,
};

type EditWindow = Box<dyn FnOnce(&AppSettings) -> anyhow::Result<AppSettings> + Send>;

/// What to put in place (`super::apply`). None: not in the copy, not asked for, or as it is here.
#[derive(Default)]
pub(super) struct Plan {
    pub(super) told: BackupLook,
    pub(super) engine: Option<EngineSettings>,
    /// The limits that come back after the schedule's hours, while they are on.
    pub(super) normal_limits: Option<Limits>,
    pub(super) blocklist: Option<Option<String>>,
    pub(super) window: Option<EditWindow>,
    /// `window` brings more than the schedule.
    pub(super) window_settings: bool,
    /// The window's own keys of window.json.
    pub(super) look: Map<String, Value>,
    pub(super) alerts: Option<(Alerts, Option<String>)>,
    pub(super) indexers: Option<Vec<Indexer>>,
    pub(super) categories: Option<Vec<Category>>,
    pub(super) tags: Vec<String>,
    pub(super) rss: Option<RssCarry>,
    pub(super) webui: Option<WebUiSettings>,
    /// The remote servers, and the passwords taken of them.
    pub(super) remotes: Option<(Vec<CarriedServer>, Vec<CarriedSecret>)>,
    pub(super) torrents: Vec<Returning>,
}

struct Planner<'a, 'c> {
    state: &'a AppState,
    copy: &'a Copy<'c>,
    /// The passwords of the copy, when they are taken.
    secrets: Option<&'a Secrets>,
    places: Places,
    p: Plan,
}

pub(super) fn plan(state: &AppState, copy: &Copy, take: &BackupTake) -> anyhow::Result<Plan> {
    let has = copy.has();
    let mut planner = Planner {
        state,
        copy,
        // The user's own copy from before an import brings everything back as it was.
        secrets: copy.secrets.as_ref().filter(|_| take.secrets || copy.own),
        places: Places::new(&take.folders),
        p: Plan {
            told: BackupLook {
                fingerprint: copy.fingerprint.clone(),
                made_unix: copy.doc.made_unix,
                app_version: copy.doc.app_version.clone(),
                system: copy.doc.system.clone(),
                has: has.clone(),
                secrets: copy.secrets.is_some(),
                own: copy.own,
                ..BackupLook::default()
            },
            ..Plan::default()
        },
    };
    let taken = |part: Part| take.parts.contains(&part) && has.contains(&part);
    if taken(Part::Settings) {
        planner.engine()?;
        planner.window()?;
        planner.alerts()?;
        planner.indexers()?;
    }
    if taken(Part::Schedule) {
        planner.schedule()?;
    }
    if taken(Part::Categories) {
        planner.categories()?;
    }
    planner.limits();
    if taken(Part::Tags) {
        planner.tags()?;
    }
    if taken(Part::Rss) {
        planner.rss()?;
    }
    if taken(Part::WebUi) {
        planner.webui()?;
    }
    if taken(Part::Remotes) {
        planner.remotes()?;
    }
    if taken(Part::Torrents) {
        planner.torrents()?;
    }
    let mut p = planner.p;
    if copy.doc.bound && !copy.own && state.engine.snapshot().settings.intake_adapter.is_none() {
        for (part, comes) in
            [(Part::Rss, p.rss.is_some()), (Part::Torrents, !p.torrents.is_empty())]
        {
            if comes {
                p.told.notes.push((part, Note::OrdinaryNetwork));
            }
        }
    }
    p.told.gaps = planner.places.gaps();
    Ok(p)
}

/// Everything that differs between two settings, group by group.
fn compare(part: Part, key: &str, old: &Value, new: &Value, out: &mut Vec<BackupChange>) {
    if old == new {
        return;
    }
    if let (Value::Object(o), Value::Object(n)) = (old, new) {
        let keys: std::collections::BTreeSet<&String> = o.keys().chain(n.keys()).collect();
        for k in keys {
            let of = |m: &Map<String, Value>| m.get(k).cloned().unwrap_or(Value::Null);
            let key = if key.is_empty() { k.clone() } else { format!("{key}.{k}") };
            compare(part, &key, &of(o), &of(n), out);
        }
        return;
    }
    out.push(BackupChange { part, key: key.to_owned(), old: old.clone(), new: new.clone() });
}

/// The same change without what is a password in it.
fn masked(mut change: BackupChange) -> BackupChange {
    match change.key.as_str() {
        "intake_proxy" => {
            for v in [&mut change.old, &mut change.new] {
                if let Some(text) = v.as_str() {
                    *v = without_login(text).into();
                }
            }
        }
        "window.behaviour.lock_hash" | "webui.password_hash" | "alerts.mail.password" => {
            for v in [&mut change.old, &mut change.new] {
                *v = v.as_str().is_some_and(|t| !t.is_empty()).into();
            }
        }
        _ => {}
    }
    change
}

impl Planner<'_, '_> {
    fn note(&mut self, part: Part, note: Note) {
        self.p.told.notes.push((part, note));
    }

    fn changes(&mut self, part: Part, key: &str, old: &Value, new: &Value) -> bool {
        let mut found = Vec::new();
        compare(part, key, old, new, &mut found);
        let any = !found.is_empty();
        self.p.told.changes.extend(found.into_iter().map(masked));
        any
    }

    /// `on` in the copy for something that listens or reaches out: true only when it is on here, or
    /// when the copy is this computer's own from before an import.
    fn may_run(&mut self, part: Part, of: Service, on: bool, here: bool) -> bool {
        if on && !here && !self.copy.own {
            self.note(part, Note::StaysOff(of));
            return false;
        }
        on
    }

    /// Settles the folder under `key`: where it is here, or gone from the group when it is not on
    /// this computer, so that the one of the settings here stays.
    fn folder_of(&mut self, group: &mut Map<String, Value>, key: &str, of: FolderOf) {
        let Some(path) = group.get(key).and_then(Value::as_str).map(str::to_owned) else {
            // None chosen (null), which is a choice too.
            return;
        };
        match Some(path.trim()).filter(|p| !p.is_empty()).and_then(|p| self.places.folder(p, of)) {
            Some(here) => group.insert(key.to_owned(), here.display().to_string().into()),
            None => group.remove(key),
        };
    }

    fn engine(&mut self) -> anyhow::Result<()> {
        let Some(EnginePart { mut settings, at_default }) = self.copy.part("engine")? else {
            return Ok(());
        };
        let here = self.state.engine.snapshot().settings.clone();
        for (key, of) in [
            ("move_completed_to", FolderOf::Completed),
            ("incomplete_folder", FolderOf::Incomplete),
            ("parts_folder", FolderOf::Parts),
        ] {
            self.folder_of(&mut settings, key, of);
        }
        if let Some(Value::Object(mut adding)) = settings.remove("adding") {
            for (key, of) in [
                ("copy_torrents_to", FolderOf::CopyAdded),
                ("copy_finished_to", FolderOf::CopyFinished),
            ] {
                self.folder_of(&mut adding, key, of);
            }
            // What is done with the .torrent files of each watched folder: only of those here
            // (`window` names the folders).
            if let Some(Value::Array(list)) = adding.get_mut("watch") {
                list.retain_mut(|w| {
                    let there = |p: &Path| self.places.is_here(p);
                    let at = |v: &Value| self.places.find(Path::new(v.as_str()?), there).ok();
                    let Some(folder) = at(&w["folder"]) else {
                        return false;
                    };
                    let save = at(&w["save_path"]);
                    w["folder"] = folder.display().to_string().into();
                    w["save_path"] = save.map(|p| p.display().to_string()).into();
                    true
                });
                // The options of the folders watched here, which the copy does not know.
                for known in &here.adding.watch {
                    let same = |w: &Value| {
                        w["folder"].as_str().is_some_and(|f| same_folder(Path::new(f), &known.folder))
                    };
                    if !list.iter().any(same) {
                        list.push(serde_json::to_value(known)?);
                    }
                }
            }
            settings.insert("adding".to_owned(), Value::Object(adding));
        }
        self.proxy(&mut settings, &here);
        for (group, of, on) in [
            ("net", Service::EmbeddedTracker, here.net.tracker_enabled),
            ("i2p", Service::I2p, here.i2p.enabled),
        ] {
            let key = if group == "net" { "tracker_enabled" } else { "enabled" };
            if let Some(slot) = settings.get_mut(group).and_then(|g| g.get_mut(key)) {
                let wanted = slot.as_bool() == Some(true);
                *slot = self.may_run(Part::Settings, of, wanted, on).into();
            }
        }
        let list = settings.remove("blocklist");
        let mut next = settings_in(settings, &at_default, &here)
            .with_context(|| self.copy.unreadable("engine"))?;
        if let Some(list) = list {
            self.blocklist(list.as_str().map(str::trim).filter(|l| !l.is_empty()), &here);
        }
        if next.intake_proxy.is_none()
            && let Some(proxy) = &here.intake_proxy
        {
            self.note(Part::Settings, Note::ProxyOff(without_login(proxy)));
        }
        let mut shown = next.clone();
        if let Some(Some(list)) = &self.p.blocklist {
            shown.blocklist = Some(list.clone());
        } else if self.p.blocklist.is_some() {
            shown.blocklist = None;
        }
        let window = self.state.settings.lock().clone();
        let mut was = here.clone();
        // As in the copy: what stands in the settings, not what config.toml adds to it.
        let (dht, utp) = self.state.engine.network();
        (was.dht, was.utp) = (Some(dht), Some(utp));
        // The same as now: config.toml goes on saying it.
        for (next, now, here) in [(&mut next.dht, dht, here.dht), (&mut next.utp, utp, here.utp)] {
            if *next == Some(now) {
                *next = here;
            }
        }
        if let Some(now) = self.state.schedule.now(&window.schedule) {
            (was.upload_limit_kib, was.download_limit_kib) = now.normal;
            self.p.normal_limits = Some((next.upload_limit_kib, next.download_limit_kib));
            next.upload_limit_kib = here.upload_limit_kib;
            next.download_limit_kib = here.download_limit_kib;
        }
        let (was, shown) = (serde_json::to_value(was)?, serde_json::to_value(shown)?);
        if self.changes(Part::Settings, "", &was, &shown) {
            self.p.engine = Some(next);
        }
        Ok(())
    }

    /// The proxy with the login of the copy, or with the one it has here when it is the same proxy:
    /// a login never goes to another server.
    fn proxy(&mut self, settings: &mut Map<String, Value>, here: &EngineSettings) {
        let in_copy = self.copy.secrets.as_ref().and_then(|s| s.proxy.clone());
        let Some(slot) = settings.get_mut("intake_proxy") else {
            return;
        };
        let Some(proxy) = slot.as_str() else {
            return;
        };
        let same = here.intake_proxy.as_deref().filter(|h| without_login(h) == proxy);
        let login = self.secrets.and_then(|s| s.proxy.as_deref()).filter(|p| without_login(p) == proxy);
        if let Some(own) = login.or(same) {
            *slot = own.into();
        } else if in_copy.is_some() {
            let note = Note::PasswordNeeded { of: Service::Proxy, in_file: true };
            self.p.told.notes.push((Part::Settings, note));
        }
    }

    fn blocklist(&mut self, list: Option<&str>, here: &EngineSettings) {
        if list == here.blocklist.as_deref() {
            return;
        }
        let Some(list) = list else {
            self.p.blocklist = Some(None);
            return;
        };
        if bolttorrent_core::netx::is_http_link(list) {
            self.p.blocklist = Some(Some(list.to_owned()));
            return;
        }
        let file = |p: &Path| p.is_absolute() && (places::is_network(p) || p.is_file());
        match self.places.find(Path::new(list), file) {
            Ok(path) => {
                let path = path.display().to_string();
                if here.blocklist.as_ref() != Some(&path) {
                    self.p.blocklist = Some(Some(path));
                }
            }
            Err(_) => self.note(Part::Settings, Note::BlocklistKept(list.to_owned())),
        }
    }

    fn window(&mut self) -> anyhow::Result<()> {
        let Some(mut window) = self.copy.part::<Map<String, Value>>("window")? else {
            return Ok(());
        };
        window.retain(|k, _| !OWN_WINDOW.contains(&k.as_str()));
        let here = self.state.settings.lock().clone();
        self.folder_of(&mut window, "download_dir", FolderOf::Downloads);
        if let Some(Value::Array(dirs)) = window.get_mut("watch_dirs") {
            let mut found: Vec<Value> = Vec::new();
            for dir in std::mem::take(dirs) {
                if let Some(path) = dir.as_str().filter(|d| !d.trim().is_empty())
                    && let Some(path) = self.places.folder(path, FolderOf::Watch)
                {
                    found.push(path.display().to_string().into());
                }
            }
            if found.is_empty() {
                // None of them is here: the ones here stay.
                window.remove("watch_dirs");
                window.remove("watch_enabled");
            } else {
                *dirs = found;
            }
        }
        if let Some(Value::Object(mut behaviour)) = window.remove("behaviour") {
            if let Some(Value::Object(log)) = behaviour.get_mut("log_file") {
                self.folder_of(log, "folder", FolderOf::LogFile);
            }
            behaviour.remove("lock_hash");
            if let Some(lock) = self.secrets.and_then(|s| s.window_lock.as_ref()) {
                behaviour.insert("lock_hash".to_owned(), lock.as_str().into());
            }
            window.insert("behaviour".to_owned(), Value::Object(behaviour));
        }
        if !self.copy.own
            && let Some(program) = window.remove("run_on_done")
            && let Some(program) = program.as_str().filter(|p| !p.trim().is_empty())
            && here.run_on_done.as_deref() != Some(program)
        {
            self.note(Part::Settings, Note::ProgramLeft(program.to_owned()));
        }
        if let Some(on) = window.get("api_enabled").and_then(Value::as_bool) {
            let on = self.may_run(Part::Settings, Service::LocalApi, on, here.api_enabled);
            window.insert("api_enabled".to_owned(), on.into());
        }
        let was = serde_json::to_value(&here)?;
        let names: HashSet<String> =
            was.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
        // The keys of the window itself: the look, the colours, the layout, the language.
        let mut own = Map::new();
        window.retain(|k, v| {
            let known = names.contains(k);
            if !known {
                own.insert(k.clone(), v.take());
            }
            known
        });
        let part = window;
        let next = laid_over(&here, &part).with_context(|| self.copy.unreadable("window"))?;
        next.behaviour.clone().tidied().with_context(|| self.copy.unreadable("window"))?;
        if self.changes(Part::Settings, "window", &was, &serde_json::to_value(&next)?) {
            let moved = self.state.engine.seeds();
            let moved = moved.iter().filter(|s| s.auto_tmm && s.kind == Kind::Intake).count();
            let engine = self.state.engine.snapshot().settings.clone();
            let policy = self.p.engine.as_ref().unwrap_or(&engine).adding.on_save_path_change;
            if next.download_dir != here.download_dir && moved > 0 && policy == TmmChange::Relocate {
                self.note(Part::Settings, Note::FilesMove(moved));
            }
            self.p.window_settings = true;
            self.p.window = Some(Box::new(move |now| laid_over(now, &part)));
        }
        let now = self.state.window_json();
        if let Some(layout) = own.get_mut("layout").and_then(Value::as_object_mut) {
            layout.remove(LAYOUT_WINDOWS);
            if let Some(here) = now.get("layout").and_then(|l| l.get(LAYOUT_WINDOWS)) {
                layout.insert(LAYOUT_WINDOWS.to_owned(), here.clone());
            }
        }
        own.retain(|k, v| now.get(k) != Some(v));
        for (key, new) in &own {
            let old = now.get(key).cloned().unwrap_or(Value::Null);
            let key = format!("window.{key}");
            // The colours, the panels: groups the user knows as one thing.
            self.p.told.changes.push(BackupChange { part: Part::Settings, key, old, new: new.clone() });
        }
        self.p.look = own;
        Ok(())
    }

    fn schedule(&mut self) -> anyhow::Result<()> {
        let Some(schedule) = self.copy.part::<Schedule>("schedule")? else {
            return Ok(());
        };
        let schedule = schedule.normalized()?;
        let here = self.state.settings.lock().schedule.clone();
        let (was, next) = (serde_json::to_value(here)?, serde_json::to_value(&schedule)?);
        if self.changes(Part::Schedule, "schedule", &was, &next) {
            let before = self.p.window.take();
            self.p.window = Some(Box::new(move |now| {
                let settings = match before {
                    Some(edit) => edit(now)?,
                    None => now.clone(),
                };
                Ok(AppSettings { schedule, ..settings })
            }));
        }
        Ok(())
    }

    fn alerts(&mut self) -> anyhow::Result<()> {
        let Some(mut part) = self.copy.part::<Map<String, Value>>("alerts")? else {
            return Ok(());
        };
        let here = self.state.alerts.for_window();
        if !self.copy.own
            && let Some(program) = part.remove("run_on_added")
            && let Some(program) = program.as_str().filter(|p| !p.trim().is_empty())
            && here.run_on_added.as_deref() != Some(program)
        {
            self.note(Part::Settings, Note::ProgramLeft(program.to_owned()));
        }
        if let Some(mail) = part.get_mut("mail").and_then(Value::as_object_mut) {
            mail.remove("password");
        }
        let was = serde_json::to_value(&here)?;
        let mut next: Alerts =
            laid_over(&here, &part).with_context(|| self.copy.unreadable("alerts"))?;
        let same = next.mail.server == here.mail.server && next.mail.username == here.mail.username;
        let in_copy = self.copy.secrets.as_ref().is_some_and(|s| s.mail.is_some());
        let password = match self.secrets.and_then(|s| s.mail.clone()) {
            Some(p) => Some(p),
            // The password here is for the server here: it is not sent to another one.
            None if !same && here.mail.password.is_some() => Some(String::new()),
            None => None,
        };
        let has = match &password {
            Some(p) => !p.is_empty(),
            None => here.mail.password.is_some(),
        };
        next.mail.password = has.then(String::new);
        if next.mail.auth && !has && (in_copy || !same) {
            let note = Note::PasswordNeeded { of: Service::Mail, in_file: in_copy };
            self.note(Part::Settings, note);
        }
        let changed = self.changes(Part::Settings, "alerts", &was, &serde_json::to_value(&next)?);
        if changed || password.is_some() {
            self.p.alerts = Some((next, password));
        }
        Ok(())
    }

    fn indexers(&mut self) -> anyhow::Result<()> {
        let Some(list) = self.copy.part::<Vec<Indexer>>("indexers")? else {
            return Ok(());
        };
        let here = self.state.indexers.list();
        let mut all = here.clone();
        let mut needed = false;
        for mut one in list {
            one.take_key();
            let url = one.url.trim().to_ascii_lowercase();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                continue;
            }
            let key = self.secrets.and_then(|s| s.search_sites.get(&one.url)).cloned();
            match all.iter_mut().find(|i| i.url == one.url) {
                Some(known) => {
                    if let Some(key) = key {
                        known.api_key = key;
                    }
                }
                None => {
                    let in_copy = self.copy.secrets.as_ref();
                    needed |= key.is_none()
                        && in_copy.is_some_and(|s| s.search_sites.contains_key(&one.url));
                    one.api_key = key.unwrap_or_default();
                    all.push(one);
                }
            }
        }
        if needed {
            let note = Note::PasswordNeeded { of: Service::SearchSites, in_file: true };
            self.note(Part::Settings, note);
        }
        if all == here {
            return Ok(());
        }
        if all.len() != here.len() {
            let names = |l: &[Indexer]| -> Value { l.iter().map(|i| i.name.clone()).collect() };
            self.changes(Part::Settings, "indexers", &names(&here), &names(&all));
        }
        self.p.indexers = Some(all);
        Ok(())
    }

    fn categories(&mut self) -> anyhow::Result<()> {
        let Some(list) = self.copy.part::<Vec<Category>>("categories")? else {
            return Ok(());
        };
        let here = self.state.engine.snapshot().settings.categories.clone();
        let mut all = here.clone();
        for mut one in list {
            one.name = one.name.trim().to_owned();
            if one.name.is_empty() {
                continue;
            }
            let of = FolderOf::Category(one.name.clone());
            let folder = one.folder.take().filter(|f| !f.as_os_str().is_empty());
            if let DownloadPath::Folder(path) = &one.rules.download_path {
                one.rules.download_path = self
                    .places
                    .folder(&path.to_string_lossy(), of.clone())
                    .map_or(DownloadPath::Global, DownloadPath::Folder);
            }
            if let Some(known) = all.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&one.name)) {
                let folder = folder.map(|f| {
                    self.places.find(&f, |p| self.places.is_here(p)).unwrap_or_else(|p| p)
                });
                if folder.is_some() && folder != known.folder {
                    let note = Note::CategoryFolderKept(known.name.clone());
                    self.p.told.notes.push((Part::Categories, note));
                }
                if known.rules != one.rules {
                    known.rules = one.rules;
                    self.p.told.categories_changed.push(known.name.clone());
                }
                continue;
            }
            one.folder = folder.and_then(|f| self.places.folder(&f.to_string_lossy(), of));
            self.p.told.categories_new.push(one.name.clone());
            all.push(one);
        }
        let all = checked_categories(all).with_context(|| self.copy.unreadable("categories"))?;
        self.p.categories = (all != here).then_some(all);
        Ok(())
    }

    /// What the copy's share limits would do to the downloads here.
    fn limits(&mut self) {
        if self.p.engine.is_none() && self.p.categories.is_none() {
            return;
        }
        let here = self.state.engine.snapshot().settings.clone();
        let next = self.p.engine.as_ref().unwrap_or(&here);
        let categories = self.p.categories.as_ref().unwrap_or(&here.categories);
        let passed = self.state.engine.would_remove(&ShareTry {
            share: next.share.clone(),
            ratio: next.default_ratio_limit,
            seed_time_mins: next.default_seed_time_mins,
            categories: Some(categories.clone()),
        });
        let action = next.share.action;
        let removes = matches!(action, ShareAction::Remove | ShareAction::RemoveWithFiles)
            && action != here.share.action;
        if removes {
            self.note(Part::Settings, Note::LimitsRemove(action == ShareAction::RemoveWithFiles));
        }
        if !passed.is_empty() {
            let part = if self.p.engine.is_some() { Part::Settings } else { Part::Categories };
            self.note(part, Note::LimitsPassed(passed.len()));
        }
    }

    fn tags(&mut self) -> anyhow::Result<()> {
        let Some(list) = self.copy.part::<Vec<String>>("tags")? else {
            return Ok(());
        };
        let mut known: HashSet<String> = crate::webui::all_tags(self.state).into_iter().collect();
        for tag in list {
            let tag = tag.trim();
            let fits = !tag.is_empty() && !tag.contains(',') && !tag.chars().any(char::is_control);
            if fits && known.insert(tag.to_owned()) {
                self.p.tags.push(tag.to_owned());
            }
        }
        self.p.told.tags_new.clone_from(&self.p.tags);
        Ok(())
    }

    fn rss(&mut self) -> anyhow::Result<()> {
        let Some(mut rss) = self.copy.part::<RssCarry>("rss")? else {
            return Ok(());
        };
        // The category of a rule by the name it has here: "films" of the copy is "Films" then.
        let here = self.state.engine.snapshot().settings.categories.clone();
        let categories = self.p.categories.as_ref().unwrap_or(&here).clone();
        for rule in &mut rss.rules {
            if let Some(name) = &mut rule.category
                && let Some(known) = categories.iter().find(|c| c.name.eq_ignore_ascii_case(name))
            {
                name.clone_from(&known.name);
            }
            if let Some(folder) = rule.folder.take().filter(|f| !f.trim().is_empty()) {
                let of = FolderOf::Rule(rule.name.clone());
                rule.folder = self.places.folder(&folder, of).map(|p| p.display().to_string());
            }
        }
        let look = self.state.rss.carry_look(&rss);
        if look.rules_off > 0 {
            self.note(Part::Rss, Note::RulesOff(look.rules_off));
        }
        let was = serde_json::to_value(self.state.rss.options())?;
        let next = serde_json::to_value(&rss.options)?;
        let changed = self.changes(Part::Rss, "rss", &was, &next);
        if changed || look.feeds_new + look.rules_new + look.rules_replaced > 0 {
            self.p.rss = Some(rss);
        }
        self.p.told.rss = look;
        Ok(())
    }

    fn webui(&mut self) -> anyhow::Result<()> {
        let Some(mut part) = self.copy.part::<Map<String, Value>>("webui")? else {
            return Ok(());
        };
        let here = self.state.webui.settings.lock().clone();
        for own in ["password_hash", "dyndns_password", "dyndns_password_dpapi"] {
            part.remove(own);
        }
        let was = serde_json::to_value(&here)?;
        let next: WebUiSettings =
            laid_over(&here, &part).with_context(|| self.copy.unreadable("webui"))?;
        let mut next = next.normalized();
        if next.address != "*" && next.address != here.address {
            let air = self.state.webui.air_addresses(self.state);
            let known = crate::webui::address_choices(self.state, &air);
            if !known.iter().any(|c| c.address == next.address && !c.air) {
                self.note(Part::WebUi, Note::WebUiAddressKept(next.address.clone()));
                next.address.clone_from(&here.address);
            }
        }
        let file = |p: &str| p.is_empty() || Path::new(p).is_file();
        let mut kept = false;
        if !file(&next.cert_path) || !file(&next.key_path) {
            kept = true;
            next.https = here.https;
            next.cert_path.clone_from(&here.cert_path);
            next.key_path.clone_from(&here.key_path);
        }
        if !next.alt_webui_path.is_empty() && !Path::new(&next.alt_webui_path).is_dir() {
            kept = true;
            next.alt_webui_enabled = here.alt_webui_enabled;
            next.alt_webui_path.clone_from(&here.alt_webui_path);
        }
        if kept {
            self.note(Part::WebUi, Note::WebUiFilesKept);
        }
        next.enabled = self.may_run(Part::WebUi, Service::WebUi, next.enabled, here.enabled);
        next.dyndns_enabled =
            self.may_run(Part::WebUi, Service::DynDns, next.dyndns_enabled, here.dyndns_enabled);
        if let Some(hash) = self.secrets.and_then(|s| s.webui_password.clone()) {
            next.password_hash = hash;
        }
        let in_copy = self.copy.secrets.as_ref();
        if next.password_hash.is_empty() && in_copy.is_some_and(|s| s.webui_password.is_some()) {
            self.note(Part::WebUi, Note::PasswordNeeded { of: Service::WebUi, in_file: true });
        }
        // The DynDNS password here is for the account here.
        let account = |s: &WebUiSettings| {
            (s.dyndns_service, s.dyndns_domain.clone(), s.dyndns_username.clone())
        };
        match self.secrets.and_then(|s| s.dyndns.clone()) {
            Some(password) => next.dyndns_password = password,
            None if account(&next) != account(&here)
                && !(here.dyndns_password_dpapi.is_empty() && here.dyndns_password.is_empty()) =>
            {
                (next.dyndns_service, next.dyndns_domain, next.dyndns_username) = account(&here);
                let in_file = in_copy.is_some_and(|s| s.dyndns.is_some());
                self.note(Part::WebUi, Note::PasswordNeeded { of: Service::DynDns, in_file });
            }
            None => {}
        }
        next.validate().with_context(|| self.copy.unreadable("webui"))?;
        let changed = self.changes(Part::WebUi, "webui", &was, &serde_json::to_value(&next)?);
        if changed || !next.dyndns_password.is_empty() {
            self.p.webui = Some(next);
        }
        Ok(())
    }

    fn remotes(&mut self) -> anyhow::Result<()> {
        let Some(list) = self.copy.part::<Vec<CarriedServer>>("remotes")? else {
            return Ok(());
        };
        let secrets = self.secrets.map(|s| s.remotes.clone()).unwrap_or_default();
        let told = self.state.remote.carry_look(&list);
        let in_copy = self.copy.secrets.as_ref().is_some_and(|s| !s.remotes.is_empty());
        if !told.new.is_empty() && in_copy && secrets.is_empty() {
            let note = Note::PasswordNeeded { of: Service::RemoteServers, in_file: true };
            self.note(Part::Remotes, note);
        }
        if told.bad > 0 {
            tracing::warn!("Settings copy: remote servers without a usable address: {}", told.bad);
        }
        if !told.new.is_empty() || !secrets.is_empty() {
            self.p.remotes = Some((list, secrets));
        }
        self.p.told.remotes = told;
        Ok(())
    }

    fn torrents(&mut self) -> anyhow::Result<()> {
        let Some(text) = self.copy.text("torrents") else {
            return Ok(());
        };
        #[derive(Deserialize)]
        struct One<'a> {
            #[serde(borrow)]
            seed: &'a RawValue,
            torrent: std::borrow::Cow<'a, str>,
        }
        let list: Vec<&RawValue> =
            serde_json::from_str(text).with_context(|| self.copy.unreadable("torrents"))?;
        let mut known: HashSet<String> =
            self.state.engine.seeds().into_iter().map(|s| s.info_hash).collect();
        let mut bad = Vec::new();
        let mut air = 0;
        for text in list {
            // As bytes, as the store reads its list: the reading of a torrent is compiled once then.
            let read = serde_json::from_str::<One>(text.get())
                .map_err(anyhow::Error::from)
                .and_then(|one| Ok((serde_json::from_slice::<Seed>(one.seed.get().as_bytes())?, one.torrent)));
            let (seed, torrent) = match read {
                Ok(read) => read,
                Err(e) => {
                    tracing::warn!("Settings copy: a torrent cannot be read: {e:#}");
                    bad.push(String::new());
                    continue;
                }
            };
            if !known.insert(seed.info_hash.clone()) {
                self.p.told.torrents_here += 1;
                continue;
            }
            let name = seed.shown_name().to_owned();
            let one = B64
                .decode(torrent.as_bytes())
                .map_err(anyhow::Error::from)
                .and_then(|bytes| self.returning(seed, bytes));
            match one {
                Ok(one) => {
                    air += usize::from(one.seed().kind == Kind::Air);
                    self.p.torrents.push(one);
                }
                Err(e) => {
                    tracing::warn!("Settings copy: \"{name}\" cannot be brought in: {e:#}");
                    bad.push(name);
                }
            }
        }
        self.p.told.torrents_new = self.p.torrents.len();
        if !bad.is_empty() {
            self.note(Part::Torrents, Note::TorrentsBad(bad));
        }
        if air > 0 {
            let adapter = self.state.engine.air_adapter();
            self.note(Part::Torrents, Note::AirTorrents { torrents: air, adapter });
        }
        Ok(())
    }

    /// The torrent with its folders on this computer: where they are in the copy, or where the user
    /// said. One whose files are in neither comes all the same, to be pointed at them later.
    fn returning(&mut self, mut seed: Seed, torrent: Vec<u8>) -> anyhow::Result<Returning> {
        // Of another system: it cannot even be named here, so it is looked for by the folders
        // chosen, else it goes to the download folder.
        let mut foreign = None;
        if !seed.folder.is_absolute() {
            let was = seed.folder.clone();
            let lead = self.places.find(&was, Path::is_absolute);
            let target = seed.final_folder.take();
            seed.split = None;
            match lead {
                Ok(folder) => {
                    seed.folder = folder;
                    seed.final_folder =
                        target.and_then(|t| self.places.find(&t, Path::is_absolute).ok());
                }
                Err(_) => {
                    foreign = Some(was);
                    let downloads = self.state.settings.lock().download_dir.clone();
                    seed.folder = downloads.into();
                }
            }
        }
        let mut one = Returning::new(seed, torrent)?;
        if let Some(was) = foreign {
            let own = one.has_own_folder().then(|| places::last_part(&was)).flatten();
            if let Some(own) = &own {
                one.put_into_own(own)?;
            }
            // Its folder in the copy, without the one of its own.
            let base = match own {
                Some(_) => places::above(&was),
                None => was,
            };
            self.places.torrent(&base);
            return Ok(one);
        }
        let network = places::is_network(&one.seed().folder);
        if network || one.files_there() {
            return Ok(one);
        }
        // Not there: the folders the user chose are tried one after another.
        let was = one.base().to_owned();
        if let Ok(base) = self.places.find(&was, |p| p != was && self.places.is_here(p)) {
            one.place(|p| match p.strip_prefix(&was) {
                // `join("")` would leave a separator at the end.
                Ok(rest) => rest.components().fold(base.clone(), |b, c| b.join(c)),
                Err(_) => {
                    let found = self.places.find(p, |q| self.places.is_here(q));
                    found.unwrap_or_else(|_| p.to_owned())
                }
            });
            if one.files_there() {
                return Ok(one);
            }
        }
        self.places.torrent(one.base());
        Ok(one)
    }
}

/// The settings `now` with those of the copy over them: what the copy does not have, and what it
/// has and this program does not know, changes nothing.
fn laid_over<T: Serialize + DeserializeOwned>(now: &T, part: &Map<String, Value>) -> anyhow::Result<T> {
    let mut all = serde_json::to_value(now)?;
    for (key, value) in part {
        if let Some(slot) = all.get_mut(key) {
            overlay(slot, value.clone());
        }
    }
    Ok(serde_json::from_value(all)?)
}
