//! Bringing back a torrent just removed from the list, as if it had never left: its place, its
//! category, its limits, its counters, its history and the pieces it is known to have.
//!
//! The removal itself is a removal: the saved list is at every moment either with the torrent or
//! without it, so a crash, a quit or a restart in between leaves it removed, as it was asked.
//! Only what would be deleted with it is put aside for `KEPT_FOR`: the record in memory, our copy
//! of the .torrent and its saved pieces in `removed\` of the data folder. `Engine::bring_back`
//! puts them where they were. What it left there by the end of the program goes at the next start.
//!
//! Kept is only what the window took off the list without its files (`Engine::remove_many`,
//! attended): files that went do not come back with the record, and a script or a phone that
//! removes a torrent has nobody here to change their mind.

use super::*;
use std::time::SystemTime;

/// How long a removed torrent can be brought back.
pub const KEPT_FOR: Duration = Duration::from_secs(600);

/// So many come back between two looks at `op_lock`: whoever waits for it (another command, the look
/// at the VPN's adapter) goes in between.
const AT_ONCE: usize = 32;

/// The folder of what is put aside, in the data folder.
const FOLDER: &str = "removed";

/// The extensions of what is put aside of a torrent, beside `torrent`: its saved pieces
/// (`librqbit`'s two forms of them) and what is known of those it shares with files left out.
const PIECES: [&str; 3] = ["bitv", "part", "border"];

/// The extensions of everything put aside of a torrent.
fn extensions() -> impl Iterator<Item = &'static str> {
    ["torrent", "json"].into_iter().chain(PIECES)
}

/// A torrent taken off the list that can still come back.
pub(super) struct Kept {
    seed: Seed,
    /// Its place in the list, and by that in every order that follows the list's.
    at: usize,
    /// What it sent on each quarter of a day (`Trend`).
    days: Vec<(u64, u64)>,
    /// Where its pieces were confirmed in this run (`Shared::verified`).
    verified: Option<PathBuf>,
    /// When it let go of its files: one written to later is not the file that was checked.
    since: SystemTime,
    /// When it left the list: one moment for all that went together.
    gone: Instant,
    /// Another record reads the same copy of the .torrent: it stays in its place.
    shared: bool,
}

/// What of a kept torrent is known when it can come back.
struct Ready {
    meta: Metainfo,
    /// `Kept::verified`, when no file was written to since.
    verified: Option<PathBuf>,
}

fn gone_for_good() -> anyhow::Error {
    anyhow!("It is not kept any more. Add it again")
}

/// What to sweep at the next start when the program ended before `let_go`: what is kept of a
/// torrent's deleted files (issue #34) lies in its own folder, not in ours.
#[derive(serde::Serialize, serde::Deserialize)]
struct Sides {
    hash: String,
    folder: PathBuf,
    /// The folder with the parts of its files left out (issue #55).
    #[serde(default)]
    parts: Option<PathBuf>,
}

/// The name of what is put aside of a torrent.
fn aside(data: &Path, hash: &str, extension: &str) -> PathBuf {
    data.join(FOLDER).join(format!("{hash}.{extension}"))
}

/// The saved pieces of a torrent, as `librqbit` names them.
fn pieces(data: &Path, seed: &Seed, extension: &str) -> Option<PathBuf> {
    let id = Id20::from_str(&seed.info_hash).ok()?;
    let folder = match seed.kind {
        Kind::Intake => "session-intake",
        Kind::Air => "session",
    };
    Some(data.join(folder).join(format!("{id:?}.{extension}")))
}

/// Moves a file; one that is not there is no error.
fn carry(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Err(e) if paths::is_absent(&e) => Ok(()),
        r => r,
    }
}

fn drop_aside(data: &Path, hash: &str) {
    for extension in extensions() {
        let path = aside(data, hash, extension);
        match std::fs::remove_file(&path) {
            Err(e) if !paths::is_absent(&e) => tracing::debug!("{}: {e}", path.display()),
            _ => {}
        }
    }
}

/// Puts our copy of the .torrent and the saved pieces aside. `shared`: another record reads the
/// same copy, so it stays where it is.
fn put_aside(data: &Path, seed: &Seed, shared: bool) -> anyhow::Result<()> {
    std::fs::create_dir_all(data.join(FOLDER))?;
    drop_aside(data, &seed.info_hash);
    let torrent = aside(data, &seed.info_hash, "torrent");
    if shared {
        std::fs::copy(&seed.torrent_file, &torrent)?;
    } else {
        std::fs::rename(&seed.torrent_file, &torrent)?;
    }
    for extension in PIECES {
        if let Some(saved) = pieces(data, seed, extension) {
            carry(&saved, &aside(data, &seed.info_hash, extension))?;
        }
    }
    let parts = seed.parts.as_ref().filter(|p| !p.files.is_empty()).map(|p| p.folder.clone());
    if !seed.deleted_files.is_empty() || parts.is_some() {
        let sides = Sides {
            hash: seed.info_hash.clone(),
            folder: seed.folder.clone(),
            parts,
        };
        crate::store::save_json(&aside(data, &seed.info_hash, "json"), &sides)?;
    }
    Ok(())
}

/// Puts it all back where it was.
fn take_back(data: &Path, seed: &Seed) -> anyhow::Result<()> {
    let torrent = aside(data, &seed.info_hash, "torrent");
    std::fs::rename(&torrent, &seed.torrent_file)
        .with_context(|| format!("Could not put {} back", seed.torrent_file.display()))?;
    for extension in PIECES {
        if let Some(saved) = pieces(data, seed, extension) {
            if let Some(folder) = saved.parent() {
                std::fs::create_dir_all(folder)?;
            }
            // Without them its files are checked, no more.
            if let Err(e) = carry(&aside(data, &seed.info_hash, extension), &saved) {
                tracing::warn!("\"{}\": {e}", seed.shown_name());
            }
        }
    }
    Ok(())
}

/// No file of the torrent was written to since `at` (asks only for names and times). FAT keeps
/// times to two seconds.
fn untouched_since(seed: &Seed, meta: &Metainfo, at: SystemTime) -> bool {
    let last = at + Duration::from_secs(2);
    meta.files.iter().all(|f| {
        let path = seed.file_folder(f.index).join(meta.own_path(f).iter().collect::<PathBuf>());
        crate::disk::names_of(&path, &meta.endings)
            .into_iter()
            .filter_map(|p| std::fs::metadata(p).ok())
            .all(|m| m.modified().is_ok_and(|t| t <= last))
    })
}

/// Whether this is a file put aside, by its name (`aside`).
fn is_aside(path: &Path) -> bool {
    let part = |p: Option<&std::ffi::OsStr>| p.and_then(|s| s.to_str()).unwrap_or_default().to_owned();
    let (hash, extension) = (part(path.file_stem()), part(path.extension()));
    hash.len() == 40
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && extensions().any(|e| e == extension)
        && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// The start: whatever was removed before the program ended stays removed, and what was put aside
/// of it goes. Nothing else that is in the folder: the data folder may be one the person chose, with
/// a `removed` of their own.
pub(super) fn sweep(data: &Path, listed: impl Fn(&str) -> bool) {
    let folder = data.join(FOLDER);
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()).filter(|p| is_aside(p)) {
        if path.extension().is_some_and(|x| x == "json")
            && let Some(sides) = std::fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Sides>(&bytes).ok())
            && !listed(&sides.hash)
        {
            drop_files::sweep_kept_ends(&sides.folder, &sides.hash);
            if let Some(parts) = &sides.parts {
                parts::sweep(parts, &sides.hash, |_| false);
            }
        }
        if let Err(e) = std::fs::remove_file(&path) {
            tracing::debug!("{}: {e}", path.display());
        }
    }
    // Empty, it goes too.
    let _ = std::fs::remove_dir(&folder);
}

/// Puts a kept record into the list: into its place, with its place in the queue. Whatever has
/// taken that one meanwhile moves down, and so does what is behind it.
fn insert(seeds: &mut Vec<Seed>, seed: Seed, at: usize) {
    let queued = |s: &Seed| s.kind == Kind::Intake && s.queue_pos >= seed.queue_pos;
    if seed.kind == Kind::Intake
        && (seeds.iter()).any(|s| s.kind == Kind::Intake && s.queue_pos == seed.queue_pos)
    {
        for s in seeds.iter_mut().filter(|s| queued(s)) {
            s.queue_pos = s.queue_pos.saturating_add(1);
        }
    }
    seeds.insert(at.min(seeds.len()), seed);
}

impl Shared {
    /// Whether a torrent that leaves the list now can be kept: not one a deletion of some of its
    /// files was cut off in (issue #34), whose record would point at half of the work.
    pub(super) fn can_keep(&self, hash: &str) -> bool {
        !self.drops.lock().contains_key(hash)
    }

    /// Puts aside what `after_removal` would delete. The torrent is out of the saved list and out
    /// of its session already. False: it could not be done, and it is deleted as ever.
    pub(super) async fn keep(&self, seed: &Seed, (at, gone): (usize, Instant), days: Vec<(u64, u64)>) -> bool {
        let verified = self.verified.lock().remove(&seed.info_hash);
        let shared = (self.store.lock().seeds.iter())
            .any(|s| s.torrent_file.as_os_str() == seed.torrent_file.as_os_str());
        let (data, of) = (self.data_dir.clone(), seed.clone());
        let done = tokio::task::spawn_blocking(move || {
            let done = put_aside(&data, &of, shared);
            if done.is_err() {
                // Half of it put aside is not a torrent that can come back.
                let _ = take_back(&data, &of);
                drop_aside(&data, &of.info_hash);
            }
            done
        })
        .await;
        if let Err(e) = done.map_err(anyhow::Error::from).and_then(|r| r) {
            tracing::warn!("\"{}\" cannot be brought back: {e:#}", seed.shown_name());
            return false;
        }
        self.kept.lock().push(Kept {
            seed: seed.clone(),
            at,
            days,
            verified,
            since: SystemTime::now(),
            gone,
            shared,
        });
        true
    }

    /// Lets go of what is kept of these torrents: they are gone for good. Before the same torrent
    /// is added again (it begins anew), when their time is over.
    fn let_go(&self, going: impl Fn(&Kept) -> bool) {
        let over: Vec<Kept> = self.kept.lock().extract_if(.., |k| going(k)).collect();
        if over.is_empty() {
            return;
        }
        for k in &over {
            self.forget_journal(&k.seed.info_hash);
            self.forget_deleted_files(&k.seed, false);
        }
        let data = self.data_dir.clone();
        let sweep = move || {
            for k in &over {
                drop_aside(&data, &k.seed.info_hash);
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(sweep)),
            Err(_) => sweep(),
        }
    }

    /// The torrent is added again: what is kept of its last time here is of no use. The files put
    /// aside go before this returns, so that they are never taken for the new ones.
    pub(super) fn let_go_of(&self, hash: &str) {
        let over: Vec<Kept> = (self.kept.lock())
            .extract_if(.., |k| k.seed.info_hash == hash)
            .collect();
        for k in over {
            self.forget_journal(hash);
            self.forget_deleted_files(&k.seed, false);
            drop_aside(&self.data_dir, hash);
        }
    }

    /// `let_go_of` a torrent that a copy of the settings puts back as `seed`: the ends of the files
    /// that are deleted there too are its own from now on (`Returning::settle_deleted`) and stay.
    pub(super) fn let_go_for(&self, seed: &Seed) {
        let hash = &seed.info_hash;
        let over: Vec<Kept> = (self.kept.lock())
            .extract_if(.., |k| k.seed.info_hash == *hash)
            .collect();
        for k in over {
            self.forget_journal(hash);
            drop_aside(&self.data_dir, hash);
            // One folder may be written in two ways; where that cannot be told the parts stay.
            let is_one = match (&k.seed.parts, &seed.parts) {
                (Some(was), Some(now)) => crate::disk::same_folder(&was.folder, &now.folder).unwrap_or(true),
                _ => false,
            };
            if !is_one {
                self.forget_parts(&k.seed);
            }
            if let Some(parts) = &seed.parts {
                self.parts_come(hash, &parts.folder);
            }
            let here = path_key(&k.seed.folder).ok() == path_key(&seed.folder).ok();
            let still: HashSet<usize> = seed.deleted_files.keys().copied().filter(|_| here).collect();
            if !k.seed.deleted_files.is_empty() {
                let hash = hash.clone();
                self.on_blocking(move || drop_files::sweep_ends_but(&k.seed.folder, &hash, &still));
            }
        }
    }

    /// Those whose time is over (each second, `tick`).
    pub(super) fn let_go_of_old(&self) {
        if !self.kept.lock().is_empty() {
            self.let_go(|k| k.gone.elapsed() >= KEPT_FOR);
        }
    }

    async fn bring_torrents_back(self: &Arc<Self>, hashes: Vec<String>) -> anyhow::Result<Batch> {
        let mut batch = Batch::default();
        // The last removal first, each in the order the list had: every one finds its own place, and
        // of two with one file the later has it.
        let order: Vec<String> = {
            let kept = self.kept.lock();
            let mut back: Vec<&Kept> = kept.iter().filter(|k| hashes.contains(&k.seed.info_hash)).collect();
            back.sort_by_key(|k| (std::cmp::Reverse(k.gone), k.at));
            back.into_iter().map(|k| k.seed.info_hash.clone()).collect()
        };
        let known: HashSet<&String> = order.iter().collect();
        for hash in hashes.iter().filter(|h| !known.contains(h)) {
            batch.fail(hash, &gone_for_good());
        }
        let mut taken = None;
        for part in order.chunks(AT_ONCE) {
            let _guard = self.op_lock.lock().await;
            let done = match self.shutdown.is_cancelled() {
                true => Err(anyhow!("Engine stopped")),
                false => self.bring_some_back(part, &mut taken, &mut batch).await,
            };
            if let Err(e) = done {
                if batch.done.is_empty() {
                    return Err(e);
                }
                // Those before them are in the list and stay: the rest is told.
                let told: HashSet<String> =
                    batch.done.iter().chain(batch.failed.iter().map(|(h, _)| h)).cloned().collect();
                order.iter().filter(|h| !told.contains(*h)).for_each(|h| batch.fail(h, &e));
                break;
            }
        }
        Ok(batch)
    }

    /// Brings `hashes` back, in this order, with `op_lock` held.
    async fn bring_some_back(
        self: &Arc<Self>,
        hashes: &[String],
        taken: &mut Option<carry::Taken>,
        batch: &mut Batch,
    ) -> anyhow::Result<()> {
        let back: Vec<Kept> = {
            let mut kept = self.kept.lock();
            let mut find = |hash: &String| {
                let at = kept.iter().position(|k| k.seed.info_hash == *hash);
                if at.is_none() {
                    batch.fail(hash, &gone_for_good());
                }
                Some(kept.remove(at?))
            };
            hashes.iter().filter_map(&mut find).collect()
        };
        // The disk is asked away from the async threads.
        let (sh, mut names) = (self.clone(), taken.take());
        let looked = tokio::task::spawn_blocking(move || {
            let of = sh.taken_now(&mut names);
            let looked: Vec<_> = back
                .into_iter()
                .map(|k| {
                    let ready = sh.ready(&k, of);
                    (k, ready)
                })
                .collect();
            (names, looked)
        });
        let (names, looked) = looked.await.context("Could not look at the files of the torrents")?;
        *taken = names;
        let mut ready: Vec<(Kept, Ready)> = Vec::new();
        for (k, r) in looked {
            match r {
                Ok(r) => ready.push((k, r)),
                Err(e) => {
                    batch.fail(&k.seed.info_hash, &e);
                    self.kept.lock().push(k);
                }
            }
        }
        if ready.is_empty() {
            return Ok(());
        }
        let saved = {
            let mut store = self.store.lock();
            let before = store.seeds.clone();
            for (k, _) in &mut ready {
                // The session may have been paused or resumed meanwhile.
                if k.seed.pause_reason == Some(PauseReason::Session)
                    && !store.paused_sessions.contains(&k.seed.kind)
                {
                    k.seed.set_pause_reason(None);
                }
                Shared::added_while_session_paused(&store.paused_sessions, &mut k.seed);
                insert(&mut store.seeds, k.seed.clone(), k.at);
            }
            let saved = store.save();
            if saved.is_err() {
                store.seeds = before;
            }
            saved
        };
        if let Err(e) = saved {
            // As it was: removed, and kept.
            *taken = None;
            for (k, _) in ready {
                if let Err(e) = put_aside(&self.data_dir, &k.seed, k.shared) {
                    tracing::warn!("\"{}\": {e:#}", k.seed.shown_name());
                }
                self.kept.lock().push(k);
            }
            return Err(e);
        }
        let sessions = self.view.lock().sessions.clone();
        let _air = self.remember_these_air_files(self.air_files_now());
        let seeds: Vec<Seed> = ready.iter().map(|(k, _)| k.seed.clone()).collect();
        let mut back = Vec::new();
        for (k, r) in ready {
            let hash = k.seed.info_hash;
            self.telemetry.lock().put_days(&hash, k.days);
            moves::journal::listed_again(&self.data_dir, &hash);
            if let Some(folder) = r.verified {
                self.verified.lock().insert(hash.clone(), folder);
            }
            self.metadata.lock().insert(hash.clone(), Arc::new(r.meta));
            drop_aside(&self.data_dir, &hash);
            back.push(hash);
        }
        for kind in [Kind::Air, Kind::Intake] {
            let Some(session) = sessions.get(kind) else { continue };
            let seeds: Vec<Seed> = seeds.iter().filter(|s| s.kind == kind).cloned().collect();
            let prepared = self.prepare_many(&seeds).await;
            for (seed, prepared) in seeds.iter().zip(prepared) {
                self.attach_ready(session, seed, Some(prepared), Vec::new(), false).await;
            }
        }
        // They never left, as far as the journal is concerned.
        self.telemetry.lock().hide_removals(&back);
        batch.done.extend(back);
        self.settle(&sessions).await;
        Ok(())
    }

    /// Whether a kept torrent can come back now, its names `taken` then; its files of ours are in
    /// their places. Asks the disk.
    fn ready(&self, k: &Kept, taken: &mut carry::Taken) -> anyhow::Result<Ready> {
        let hash = &k.seed.info_hash;
        ensure!(
            self.store.lock().find(hash).is_none(),
            "\"{}\" is already in the list",
            k.seed.shown_name()
        );
        take_back(&self.data_dir, &k.seed)?;
        let ready = read_seed_metainfo(&k.seed).and_then(|(_, meta)| {
            self.ensure_not_deleting(&k.seed.folder, &meta)?;
            if k.seed.kind == Kind::Intake {
                paths::check_output_paths(&k.seed.folder, &meta)?;
                if let Some(split) = &k.seed.split {
                    let part = paths::only_files(&meta, &split.files);
                    paths::check_output_paths(&split.folder, &part)?;
                    self.ensure_not_deleting(&split.folder, &part)?;
                }
            }
            // Another download may have taken its files meanwhile, or one that comes back with it.
            taken.take(&k.seed, paths::names_of_seed(&k.seed, &meta)?)?;
            let sure = |_: &PathBuf| untouched_since(&k.seed, &meta, k.since);
            let verified = k.verified.clone().filter(sure);
            Ok(Ready { meta, verified })
        });
        match &ready {
            Ok(_) => drop(taken.known.insert(hash.clone())),
            Err(_) => {
                if let Err(e) = put_aside(&self.data_dir, &k.seed, k.shared) {
                    tracing::warn!("\"{}\": {e:#}", k.seed.shown_name());
                }
            }
        }
        ready
    }
}

impl Engine {
    /// Brings back torrents removed from the list in the last `KEPT_FOR` (`remove_many`, without
    /// their files), as if they had never left. `Batch::failed` tells of those that cannot come
    /// back: their time is over, they were added again, another download has their files.
    pub fn bring_back(&self, hashes: Vec<String>) -> Answer<Batch> {
        self.run(|sh| async move {
            let (back, rest) = sh.bring_directs_back(hashes);
            let mut batch = Batch { done: back, ..Batch::default() };
            if !rest.is_empty() {
                batch.join(sh.bring_torrents_back(rest).await?);
            }
            Ok(batch)
        })
    }
}

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;
