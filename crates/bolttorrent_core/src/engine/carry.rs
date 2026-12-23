//! Settings and torrents of a copy of another profile (issue #37; the file itself is
//! `bolttorrent_services::backup`): the engine's settings written out and taken in as a whole, what
//! belongs to this computer kept, and the torrents of the copy put into the list, stopped.
//!
//! A setting added to `EngineSettings` later travels by itself. What it needs beyond the save is
//! here: `Engine::replace_settings` starts Intake's session again for everything it does not know
//! to be taken at once.
//!
//! A torrent comes back as its record says (counters, limits, trackers, names, places), but
//! nothing the copy says of its pieces is believed: they are checked when it is started, and so
//! are the ones it had left unread there (issue #32), whose marks stay on that computer. It is
//! stopped whatever it was, and one that is in the list already stays as it is here.

use std::{collections::BTreeSet, fmt};

use serde::{
    Deserialize, Deserializer,
    de::{Visitor, value::Error as ValueError},
    forward_to_deserialize_any,
};
use serde_json::{Map, Value};

use super::*;
use crate::share::ShareAction;
use librqbit::TorrentLayout;

/// The settings that belong to this computer or to the moment: never in a copy, never taken from
/// one. The categories travel by themselves (`Engine::set_categories`).
pub const OWN_SETTINGS: [&str; 9] = [
    "air_adapter",
    "air_vpns",
    "intake_adapter",
    "air_port",
    "intake_port",
    "air_port_lost",
    "intake_port_lost",
    "speed_mode",
    "categories",
];

/// The same inside a group: the window's download folder, which travels with the window's
/// settings, and the address of this computer told to trackers.
const OWN_IN_GROUPS: [(&str, &[&str]); 2] =
    [("adding", &["save_path"]), ("net", &["announce_ip", "announce_port"])];

/// How many torrents of a copy go into the list between two looks at the lock.
const BATCH: usize = 64;

/// The names of the fields `T` reads, those not written at their defaults too.
fn fields_of<'de, T: Deserialize<'de>>() -> &'static [&'static str] {
    struct Names<'a>(&'a mut &'static [&'static str]);
    impl<'de> Deserializer<'de> for Names<'_> {
        type Error = ValueError;
        fn deserialize_struct<V: Visitor<'de>>(
            self,
            _: &'static str,
            fields: &'static [&'static str],
            _: V,
        ) -> Result<V::Value, ValueError> {
            *self.0 = fields;
            Err(serde::de::Error::custom("only the names"))
        }
        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, ValueError> {
            Err(serde::de::Error::custom("not a struct"))
        }
        forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
            option unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier
            ignored_any
        }
    }
    let mut names: &'static [&'static str] = &[];
    let _ = T::deserialize(Names(&mut names));
    names
}

/// The engine's settings for a copy: all but this computer's own, and the names of those that are
/// at their defaults and not written (`skip_serializing_if`), so another program can tell them
/// from settings the copy does not know.
pub fn settings_out(s: &EngineSettings) -> anyhow::Result<(Map<String, Value>, Vec<&'static str>)> {
    let Value::Object(mut out) = serde_json::to_value(s)? else {
        bail!("unexpected settings");
    };
    let at_default = fields_of::<EngineSettings>()
        .iter()
        .copied()
        .filter(|f| !out.contains_key(*f) && !OWN_SETTINGS.contains(f))
        .collect();
    out.retain(|k, _| !OWN_SETTINGS.contains(&k.as_str()));
    for (group, names) in OWN_IN_GROUPS {
        if let Some(group) = out.get_mut(group).and_then(Value::as_object_mut) {
            group.retain(|k, _| !names.contains(&k.as_str()));
        }
    }
    Ok((out, at_default))
}

/// `next` laid over `now`: groups key by key, so a setting the copy does not know keeps its value
/// here; anything else, and a group with nothing in common (another choice of an enum), as it is
/// in `next`.
pub fn overlay(now: &mut Value, next: Value) {
    match (now, next) {
        (Value::Object(n), Value::Object(x)) if x.keys().any(|k| n.contains_key(k)) => {
            for (k, v) in x {
                match n.get_mut(&k) {
                    Some(slot) => overlay(slot, v),
                    None => {
                        n.insert(k, v);
                    }
                }
            }
        }
        (slot, v) => *slot = v,
    }
}

/// The settings of a copy (`settings_out`) as this program has them, over the ones `here`:
/// checked as the window checks them, with this computer's own kept.
pub fn settings_in(
    mut copy: Map<String, Value>,
    at_default: &[String],
    here: &EngineSettings,
) -> anyhow::Result<EngineSettings> {
    copy.retain(|k, _| !OWN_SETTINGS.contains(&k.as_str()));
    let mut all = serde_json::to_value(here)?;
    let Value::Object(now) = &mut all else {
        bail!("unexpected settings");
    };
    for name in at_default {
        if !OWN_SETTINGS.contains(&name.as_str()) {
            now.remove(name);
        }
    }
    for (k, v) in copy {
        match now.get_mut(&k) {
            Some(slot) => overlay(slot, v),
            None => {
                now.insert(k, v);
            }
        }
    }
    let next = serde_json::from_value(all).context("A setting in the file cannot be read")?;
    checked(keep_own(next, here))
}

/// `next` with what belongs to this computer taken from `here`.
fn keep_own(mut next: EngineSettings, here: &EngineSettings) -> EngineSettings {
    next.air_adapter.clone_from(&here.air_adapter);
    next.air_vpns.clone_from(&here.air_vpns);
    next.intake_adapter.clone_from(&here.intake_adapter);
    next.air_port = here.air_port;
    next.intake_port = here.intake_port;
    next.air_port_lost = here.air_port_lost;
    next.intake_port_lost = here.intake_port_lost;
    next.speed_mode = here.speed_mode;
    next.categories.clone_from(&here.categories);
    next.adding.save_path.clone_from(&here.adding.save_path);
    next.net.announce_ip.clone_from(&here.net.announce_ip);
    next.net.announce_port = here.net.announce_port;
    next
}

/// `next` tidied and checked as the window's pages check each part of it, so a file made by hand
/// brings nothing the window would refuse.
fn checked(mut next: EngineSettings) -> anyhow::Result<EngineSettings> {
    ensure!(
        next.peer_limit_global != Some(0) && next.peer_limit_default != Some(0),
        "Peer limits must be at least 1"
    );
    validate_ratio(next.default_ratio_limit)?;
    for limit in [
        &mut next.upload_limit_kib,
        &mut next.download_limit_kib,
        &mut next.alt.up_kib,
        &mut next.alt.down_kib,
    ] {
        *limit = limit.filter(|&k| k > 0);
    }
    let text = |t: Option<String>| t.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    next.intake_proxy = text(next.intake_proxy);
    if let Some(proxy) = &next.intake_proxy {
        validate_proxy(proxy)?;
    }
    next.blocklist = text(next.blocklist);
    for rule in &next.banned {
        crate::netx::BanRule::parse(rule)?;
    }
    next.net.add_trackers_url = next.net.add_trackers_url.trim().to_owned();
    next.net.announce_ip = next.net.announce_ip.trim().to_owned();
    next.net.validate()?;
    next.i2p.sam_host = next.i2p.sam_host.trim().to_owned();
    next.i2p.validate()?;
    next.share = next.share.validated()?;
    next.rules = next.rules.validated()?;
    next.behaviour = next.behaviour.validated()?;
    next.adding = placing::clean_adding(next.adding)?;
    next.incomplete_suffix = next.incomplete_suffix.trim().to_owned();
    crate::disk::validate_incomplete_suffix(&next.incomplete_suffix)?;
    for folder in [&next.move_completed_to, &next.incomplete_folder].into_iter().flatten() {
        ensure!(folder.is_absolute(), "\"{}\" is not a full folder path", folder.display());
    }
    Ok(next)
}

/// Whether Intake's session has to start again for the change. Every setting counts but those
/// named here, which are taken at once, used later or not Intake's: one added later starts the
/// session once too often rather than waits for the next start of the program.
fn restarts_intake(before: &EngineSettings, after: &EngineSettings) -> bool {
    let rest = |s: &EngineSettings| {
        let none = EngineSettings::default();
        EngineSettings {
            max_active_downloads: none.max_active_downloads,
            max_active_seeds: none.max_active_seeds,
            default_ratio_limit: none.default_ratio_limit,
            default_seed_time_mins: none.default_seed_time_mins,
            peer_limit_default: none.peer_limit_default,
            speed_mode: none.speed_mode,
            upload_limit_kib: none.upload_limit_kib,
            download_limit_kib: none.download_limit_kib,
            alt: none.alt,
            rules: none.rules,
            share: none.share,
            categories: none.categories,
            adding: none.adding,
            blocklist: none.blocklist,
            banned: none.banned,
            preallocate: none.preallocate,
            incomplete_folder: none.incomplete_folder,
            incomplete_ext: none.incomplete_ext,
            incomplete_suffix: none.incomplete_suffix,
            move_completed_files: none.move_completed_files,
            move_completed_to: none.move_completed_to,
            // Taken by a session when it starts next, as after a change in the settings.
            behaviour: none.behaviour,
            // `net_extras_changed` says it of these.
            net: none.net,
            // While I2P stays off, nothing of it is in the session.
            i2p: if s.i2p.enabled { s.i2p.clone() } else { none.i2p },
            dht: none.dht,
            utp: none.utp,
            air_encryption: none.air_encryption,
            ..s.clone()
        }
    };
    rest(before) != rest(after)
}

/// A torrent of a copy, read and checked: its .torrent is the one of its record, its files have
/// safe names, and it is stopped.
pub struct Returning {
    seed: Seed,
    meta: Arc<Metainfo>,
    torrent: Vec<u8>,
}

impl fmt::Debug for Returning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Returning({})", self.seed.shown_name())
    }
}

impl Returning {
    /// `seed` as a copy has it, its folders already the ones of this computer, and its .torrent.
    pub fn new(mut seed: Seed, torrent: Vec<u8>) -> anyhow::Result<Self> {
        let mut meta = Metainfo::parse_with(&torrent, seed.name_rules())?;
        ensure!(
            meta.info_hash == seed.info_hash,
            "Its .torrent file is another torrent's"
        );
        let split = seed.split.as_ref().map(|s| &s.folder);
        for folder in [Some(&seed.folder), split, seed.final_folder.as_ref()].into_iter().flatten() {
            ensure!(folder.is_absolute(), "\"{}\" is not a full folder path", folder.display());
        }
        seed.total_bytes = meta.total_bytes;
        validate_ratio(seed.ratio_limit)?;
        if seed.kind == Kind::Air {
            meta.ensure_names_fit()?;
            // What only a download has.
            seed.only_files = None;
            seed.split = None;
            seed.final_folder = None;
            seed.renames.clear();
            seed.high_files.clear();
            seed.deleted_files.clear();
            seed.parts = None;
            seed.queue_pos = 0;
        }
        if !seed.deleted_files.is_empty() {
            // They stay not chosen, whatever becomes of them here (`settle_deleted`).
            let chosen = seed.only_files.take();
            let chosen = chosen.unwrap_or_else(|| meta.files.iter().map(|f| f.index).collect());
            let gone = |i: &usize| seed.deleted_files.contains_key(i);
            seed.only_files = Some(chosen.into_iter().filter(|i| !gone(i)).collect());
            seed.high_files.retain(|i| !seed.deleted_files.contains_key(i));
        }
        if let Some(files) = &mut seed.only_files {
            meta.validate_selection(files)?;
        }
        let known: BTreeSet<usize> = meta.files.iter().map(|f| f.index).collect();
        seed.high_files.retain(|i| known.contains(i));
        seed.parts = seed.parts.take().filter(|p| p.folder.is_absolute());
        let rules = seed.name_rules();
        if let Some(parts) = &mut seed.parts {
            // The bytes it says a small file has are those of this torrent, or it says nothing.
            let layout = TorrentLayout::of(torrent.clone().into(), rules)?;
            parts.files.retain(|i, ends| known.contains(i) && *ends == layout.kept_ends(*i));
        }
        for (index, path) in &seed.renames {
            ensure!(
                known.contains(index)
                    && !path.is_empty()
                    && path.iter().all(|c| crate::preflight::validate_component(c).is_ok()),
                "A file of it was renamed to a name that cannot be used"
            );
        }
        crate::disk::apply_renames(&mut meta, &seed.renames);
        meta.endings = seed.endings();
        seed.set_pause_reason(Some(PauseReason::Manual));
        seed.forced = false;
        seed.stop_when_checked = false;
        // Asked for over there, where the files were missing.
        seed.fetch_again = false;
        // No bitfield comes with it: a full check reads its pieces.
        seed.marked_complete = false;
        // No file moves because of a copy.
        (seed.move_due, seed.done_due) = (false, false);
        Ok(Self { seed, meta: Arc::new(meta), torrent })
    }

    pub fn seed(&self) -> &Seed {
        &self.seed
    }

    /// The folder it was put in: without the folder of its own, when it has one.
    pub fn base(&self) -> &Path {
        match self.seed.root(self.meta.multi_file) {
            Root::None => &self.seed.folder,
            _ => self.seed.folder.parent().unwrap_or(&self.seed.folder),
        }
    }

    /// Its files are in a folder of its own, the last part of its place.
    pub fn has_own_folder(&self) -> bool {
        self.seed.root(self.meta.multi_file) != Root::None
    }

    /// Puts it into its own folder `name` inside the folder it is in now.
    pub fn put_into_own(&mut self, name: &str) -> anyhow::Result<()> {
        crate::preflight::validate_component(name)?;
        self.seed.folder.push(name);
        Ok(())
    }

    /// Its folders as `place` names them. One that is not a full path leaves them as they are.
    pub fn place(&mut self, place: impl Fn(&Path) -> PathBuf) {
        let folder = |p: &mut PathBuf| {
            let next = place(p);
            if next.is_absolute() {
                *p = next;
            }
        };
        folder(&mut self.seed.folder);
        if let Some(split) = &mut self.seed.split {
            folder(&mut split.folder);
        }
        if let Some(target) = &mut self.seed.final_folder {
            folder(target);
        }
    }

    /// The first of its files is where its record says, by any of its names. One not finished
    /// may have none yet: then its folder is enough.
    pub fn files_there(&self) -> bool {
        let chosen = |i: &usize| self.seed.only_files.as_ref().is_none_or(|c| c.contains(i));
        let first = self.meta.files.iter().find(|f| f.length > 0 && chosen(&f.index));
        let Some(first) = first.filter(|_| {
            self.seed.kind == Kind::Air || self.seed.finished_unix.is_some()
        }) else {
            return self.base().is_dir();
        };
        let path = self
            .seed
            .file_folder(first.index)
            .join(first.path.iter().collect::<PathBuf>());
        crate::disk::names_of(&path, &self.meta.endings)
            .iter()
            .any(|p| std::fs::symlink_metadata(p).is_ok())
    }

    /// The files deleted from the disk there (issue #34), once its folder is known. What was kept
    /// of them for the files beside them does not travel. Where it is here all the same (the copy
    /// came home), they stay deleted. Any other is a file that is not chosen: nothing is said to
    /// be here of it, and what it shares with a chosen one is downloaded again.
    fn settle_deleted(&mut self) -> anyhow::Result<()> {
        if self.seed.deleted_files.is_empty() {
            return Ok(());
        }
        let layout = TorrentLayout::of(self.torrent.clone().into(), self.seed.name_rules())?;
        let mut still = std::mem::take(&mut self.seed.deleted_files);
        still.retain(|&index, kept| {
            let Some(file) = self.meta.files.iter().find(|f| f.index == index) else {
                return false;
            };
            let own = self.seed.folder.join(file.path.iter().collect::<PathBuf>());
            let side = drop_files::kept_file(&self.seed.folder, &self.seed.info_hash, index);
            // The ends a file made by hand names could be any.
            *kept == layout.kept_ends(index)
                && drop_files::is_kept_whole(&side, kept)
                && !crate::disk::names_of(&own, &self.meta.endings)
                    .iter()
                    .any(|p| std::fs::symlink_metadata(p).is_ok())
        });
        let mut meta = (*self.meta).clone();
        crate::disk::apply_deleted(&mut meta, &still);
        self.meta = Arc::new(meta);
        self.seed.deleted_files = still;
        Ok(())
    }

    /// The names of its files where its record says they are, every ending counted.
    fn names(&self, keys: &mut FolderKeys) -> Vec<PathBuf> {
        let mut folders = vec![keys.of(&self.seed.folder)];
        folders.extend(self.seed.split.as_ref().map(|s| keys.of(&s.folder)));
        let endings: Vec<&str> = std::iter::once("").chain(self.meta.endings.all()).collect();
        let endings = if self.seed.kind == Kind::Air { &endings[..1] } else { &endings[..] };
        folders
            .iter()
            .flat_map(|folder| {
                endings.iter().flat_map(|e| endings::names_in(folder, &self.meta, e))
            })
            .collect()
    }
}

/// `path_key` of folders, asked once for each folder they are in: a drive that is not there or a
/// server that does not answer would be asked for every torrent.
#[derive(Default)]
struct FolderKeys(HashMap<PathBuf, PathBuf>);

impl FolderKeys {
    fn of(&mut self, folder: &Path) -> PathBuf {
        let key = |p: &Path| path_key(p).unwrap_or_else(|_| normalize_path_case(p.as_os_str()));
        match (folder.parent(), folder.file_name()) {
            (Some(parent), Some(name)) => self
                .0
                .entry(parent.to_owned())
                .or_insert_with(|| key(parent))
                .join(normalize_path_case(name)),
            _ => key(folder),
        }
    }
}

/// Torrents of a copy put into the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restored {
    /// Their info hashes.
    pub added: Vec<String>,
    /// In the list already: left as they are.
    pub here: usize,
    /// Name and why.
    pub failed: Vec<(String, String)>,
}

/// Whose file each name is, for torrents that come into the list together (those of a copy, those
/// brought back): the list's as it was when the first of them came, and theirs. The disk is asked
/// about the list's folders once, not once for each that comes.
pub(super) struct Taken {
    /// The torrents counted in.
    pub(super) known: HashSet<String>,
    air: HashMap<PathBuf, String>,
    air_before: Arc<paths::Owned>,
    downloads: HashMap<PathBuf, String>,
    /// Folders of downloads whose .torrent cannot be read: everything in them counts as theirs.
    unread: Vec<(PathBuf, String)>,
}

impl Taken {
    /// Why `seed` cannot be in the list with its files under these `names` (`paths::names_of_seed`);
    /// else they are taken.
    pub(super) fn take(&mut self, seed: &Seed, names: Vec<PathBuf>) -> anyhow::Result<()> {
        let download = seed.kind == Kind::Intake;
        for name in &names {
            let air = self
                .air_before
                .owner(name)
                .or_else(|| self.air.get(name).map(String::as_str))
                .filter(|_| download);
            if let Some(owner) = air {
                bail!("{} is a file Air seeds ({owner})", name.display());
            }
            let folder = || self.unread.iter().find(|(folder, _)| name.starts_with(folder));
            if let Some(owner) = self.downloads.get(name).or_else(|| Some(&folder()?.1)) {
                bail!("{} is a file of the download \"{owner}\"", name.display());
            }
        }
        let list = if download { &mut self.downloads } else { &mut self.air };
        list.extend(names.into_iter().map(|n| (n, seed.shown_name().to_owned())));
        Ok(())
    }
}

/// Categories as `Engine::set_categories` would keep them, or why it refuses them.
pub fn checked_categories(list: Vec<Category>) -> anyhow::Result<Vec<Category>> {
    Shared::clean_categories(list)
}

impl Engine {
    /// Replaces the engine's settings with `next` (`settings_in`), this computer's own and the
    /// categories kept as they are at that moment: saved in one go, then given to the sessions; one
    /// whose own settings changed starts again.
    ///
    /// The blocklist is not loaded here: `set_engine_options` loads one before it is kept.
    pub fn replace_settings(&self, next: EngineSettings) -> Answer<()> {
        self.run(|sh| async move {
            let next = checked(next)?;
            let before = sh
                .update_settings(|s| {
                    let mut next = keep_own(next, s);
                    next.blocklist.clone_from(&s.blocklist);
                    *s = next;
                    Ok(())
                })
                .await?;
            sh.settings_replaced(&before).await;
            Ok(())
        })
    }

    /// The torrents of the list as they are kept, for a copy.
    pub fn seeds(&self) -> Vec<Seed> {
        self.shared.store.lock().seeds.clone()
    }

    /// Puts torrents of a copy into the list, stopped, after the ones there are. Each is taken or
    /// refused by itself: one whose files are Air's or another download's is refused.
    pub fn restore(&self, list: Vec<Returning>) -> Answer<Restored> {
        self.run(|sh| async move { sh.restore(list).await })
    }
}

impl Shared {
    /// What `update_settings` does not do for settings changed all at once.
    async fn settings_replaced(self: &Arc<Self>, before: &EngineSettings) {
        let _guard = self.op_lock.lock().await;
        if self.shutdown.is_cancelled() {
            return;
        }
        let after = self.store.lock().settings.clone();
        for layout in self.layouts.lock().values() {
            layout.set_incomplete_ext(after.incomplete_ext);
        }
        if before.banned != after.banned {
            self.apply_filters_to_sessions();
        }
        if before.intake_proxy != after.intake_proxy {
            self.udp_skipped.lock().clear();
        }
        let net = self.net_extras_changed(&before.net, &after.net);
        let reason = "Importing settings";
        let air = |s: &EngineSettings| {
            let (dht, utp) = (s.dht.unwrap_or(self.cfg.dht), s.utp.unwrap_or(self.cfg.utp));
            (dht, utp, s.air_encryption, s.peer_limit_global)
        };
        if air(before) != air(&after) {
            self.restart_session(Kind::Air, reason).await;
        }
        if net || restarts_intake(before, &after) {
            self.restart_session(Kind::Intake, reason).await;
        }
        self.extras.wake();
        self.publish();
    }

    async fn restore(self: &Arc<Self>, mut list: Vec<Returning>) -> anyhow::Result<Restored> {
        // Air's first, whose files no download may write; the downloads in their queue's order.
        list.sort_by_key(|r| (r.seed.kind == Kind::Intake, r.seed.queue_pos));
        let mut out = Restored::default();
        let mut taken: Option<Taken> = None;
        let mut keys = FolderKeys::default();
        let mut downloads: HashSet<String> = HashSet::new();
        let mut list = list.into_iter().peekable();
        while list.peek().is_some() {
            let batch: Vec<Returning> = list.by_ref().take(BATCH).collect();
            let guard = self.lock_open().await?;
            let names: Vec<String> =
                batch.iter().map(|r| r.seed.shown_name().to_owned()).collect();
            let seeds = match self.restore_batch(batch, &mut taken, &mut keys, &mut out).await {
                Ok(seeds) => seeds,
                Err(e) => {
                    // The list cannot be saved: what is in it already stays, the rest is told.
                    let rest = list.by_ref().map(|r| r.seed.shown_name().to_owned());
                    out.failed.extend(names.into_iter().chain(rest).map(|n| (n, format!("{e:#}"))));
                    break;
                }
            };
            let air: Vec<Seed> = seeds.iter().filter(|s| s.kind == Kind::Air).cloned().collect();
            downloads.extend(
                seeds.iter().filter(|s| s.kind == Kind::Intake).map(|s| s.info_hash.clone()),
            );
            if let Some(session) = self.session(Kind::Air).filter(|_| !air.is_empty()) {
                let prepared = self.prepare_many(&air).await;
                for (seed, prepared) in air.iter().zip(prepared) {
                    self.attach_ready(&session, seed, Some(prepared), Vec::new(), false).await;
                }
                self.collect(Kind::Air, &session);
                self.reconcile(Kind::Air, Some(&session)).await;
            }
            drop(guard);
            self.publish();
        }
        if !downloads.is_empty() {
            // They go into a running session as the list does at a start, a batch at a time.
            let _guard = self.op_lock.lock().await;
            if let Some(session) = self.session(Kind::Intake) {
                downloads.extend(self.unloaded());
                let generation = self.wait_for_load(downloads);
                self.load_in_background(generation, &session);
            }
        }
        self.publish();
        tracing::info!(
            "Torrents of a copy: {} put into the list, {} there already, {} refused",
            out.added.len(),
            out.here,
            out.failed.len()
        );
        Ok(out)
    }

    /// Whose files are where, for the list as it is: `last`, unless a torrent was added or removed
    /// since. Asks the disk; call with `op_lock` held.
    pub(super) fn taken_now<'a>(&self, last: &'a mut Option<Taken>) -> &'a mut Taken {
        let seeds = self.store.lock().seeds.clone();
        let listed: HashSet<String> = seeds.iter().map(|s| s.info_hash.clone()).collect();
        if last.as_ref().is_some_and(|t| t.known != listed) {
            *last = None;
        }
        last.get_or_insert_with(|| {
            let moving = self.moving.lock().clone();
            let mut taken = Taken {
                known: listed,
                air: HashMap::new(),
                air_before: self.air_files_now(),
                downloads: HashMap::new(),
                unread: Vec::new(),
            };
            for seed in seeds.iter().filter(|s| s.kind == Kind::Intake) {
                let name = seed.shown_name();
                // One being moved has its files in both folders.
                let there = moving.get(&seed.info_hash).map(|folder| Seed {
                    folder: folder.clone(),
                    split: None,
                    ..seed.clone()
                });
                for seed in std::iter::once(seed).chain(&there) {
                    match self.metainfo(&seed.info_hash) {
                        Ok(meta) => match paths::names_of_seed(seed, &meta) {
                            Ok(names) => taken.downloads.extend(names.into_iter().map(|n| (n, name.to_owned()))),
                            // Its row tells of a folder that cannot be looked at.
                            Err(e) => tracing::debug!("\"{name}\": {e:#}"),
                        },
                        Err(_) => {
                            let folder = path_key(&seed.folder);
                            taken.unread.extend(folder.ok().map(|f| (f, name.to_owned())));
                        }
                    }
                }
            }
            taken
        })
    }

    /// Puts one batch into the list and saves it, with `op_lock` held. Returns the ones taken.
    async fn restore_batch(
        &self,
        batch: Vec<Returning>,
        taken: &mut Option<Taken>,
        keys: &mut FolderKeys,
        out: &mut Restored,
    ) -> anyhow::Result<Vec<Seed>> {
        let taken = self.taken_now(taken);
        let now = unix_now();
        let mut coming: Vec<(Seed, Arc<Metainfo>)> = Vec::new();
        for mut one in batch {
            if taken.known.contains(&one.seed.info_hash) {
                out.here += 1;
                continue;
            }
            match self.prepare_return(&mut one, taken, keys).await {
                Ok(seed) => {
                    taken.known.insert(seed.info_hash.clone());
                    coming.push((seed, one.meta));
                }
                Err(e) => {
                    let name = one.seed.shown_name().to_owned();
                    tracing::warn!("\"{name}\" of the copy was not put into the list: {e:#}");
                    out.failed.push((name, format!("{e:#}")));
                }
            }
        }
        {
            let mut store = self.store.lock();
            let settings = store.settings.clone();
            let mut last = store.seeds.iter().filter(|s| s.kind == Kind::Intake).map(|s| s.queue_pos).max();
            let before = store.seeds.len();
            for (seed, meta) in &mut coming {
                if seed.kind == Kind::Intake {
                    let next = last.map_or(0, |p| p.saturating_add(1));
                    seed.queue_pos = next;
                    last = Some(next);
                }
                if let Some(name) = &seed.category {
                    // "films" of the copy is "Films" here (`clean_categories`).
                    let known =
                        settings.categories.iter().find(|k| k.name.eq_ignore_ascii_case(name));
                    // Without it, as when a category is removed.
                    seed.auto_tmm &= known.is_some();
                    seed.category = known.map(|k| k.name.clone());
                }
                let bytes = meta.selected_bytes(seed.only_files.as_deref());
                let started = Seed { pause_reason: None, ..seed.clone() };
                if crate::share::due_removal(&started, bytes, &settings).is_some() {
                    // The limits here would remove it, with its files perhaps, as soon as it is
                    // started.
                    seed.share.action = Some(ShareAction::Stop);
                }
                if seed.copy_marks_since.is_none() {
                    self.telemetry.lock().update_copy_marks(seed, bytes, now);
                }
                store.seeds.push(seed.clone());
            }
            if let Err(e) = store.save() {
                store.seeds.truncate(before);
                for (seed, _) in &coming {
                    let _ = std::fs::remove_file(&seed.torrent_file);
                }
                return Err(e);
            }
        }
        let mut metadata = self.metadata.lock();
        let mut seeds = Vec::with_capacity(coming.len());
        for (seed, meta) in coming {
            metadata.insert(seed.info_hash.clone(), meta);
            out.added.push(seed.info_hash.clone());
            seeds.push(seed);
        }
        Ok(seeds)
    }

    /// Checks the place of a torrent of a copy and saves its .torrent.
    async fn prepare_return(
        &self,
        one: &mut Returning,
        taken: &mut Taken,
        keys: &mut FolderKeys,
    ) -> anyhow::Result<Seed> {
        one.settle_deleted()?;
        let hash = &one.seed.info_hash;
        self.ensure_not_deleting(&one.seed.folder, &one.meta)?;
        taken.take(&one.seed, one.names(keys))?;
        self.let_go_for(&one.seed);
        // Of a torrent removed here before, perhaps: nothing of it says what is on the disk now.
        self.forget_pieces(one.seed.kind, hash).await?;
        let file = self.data_dir.join("torrents").join(format!("{hash}.torrent"));
        crate::store::write_atomic(&file, &one.torrent)
            .with_context(|| format!("Could not save {}", file.display()))?;
        Ok(Seed { torrent_file: file, ..one.seed.clone() })
    }
}

#[cfg(test)]
#[path = "carry_tests.rs"]
mod tests;
