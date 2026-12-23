//! The engine's side of `crate::adding`: what an add plans from the options (layout, excluded
//! names, automatic mode, stop condition, queue place), merging the trackers of a duplicate,
//! copies of .torrent files, the check on completion, automatic torrent management when a
//! category or a folder changes, and removing content to the Recycle Bin.
//!
//! Everything here that moves or deletes files is for Intake only: Air's files stay where they
//! are (the moves go through `move_storage`, which refuses Air; removal with files is refused
//! for Air before it gets here).

use super::{
    trackers::parse_tracker_url,
    *,
};
use crate::adding::{self, AddingSettings, ContentLayout, Filed, RemoveMode, StopCondition, TmmChange};

/// Work on completed downloads collected under the store's lock, done on the next tick.
#[derive(Default)]
pub(super) struct Pending {
    /// Downloads to check again ("Recheck torrents on completion").
    pub(super) rechecks: Mutex<Vec<String>>,
    /// The torrent's own name and its saved .torrent file, to copy to `copy_finished_to`.
    copies: Mutex<Vec<(String, PathBuf)>>,
    /// Finished files of downloads still downloading, moved to their folder one by one.
    pub(super) files: super::moves::files::FileMoves,
}

/// What `plan_add` decided for one add.
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// None for the original layout, so the record stays as before layouts existed.
    pub layout: Option<ContentLayout>,
    pub auto_tmm: bool,
    pub category: Option<String>,
    pub stop_when_checked: bool,
    pub add_to_top: bool,
    pub skip_check: bool,
    /// The name its own folder gets in place of the torrent's (`AddOptions::folder_name`).
    pub folder_name: Option<String>,
    /// The pieces another client has of it (`Carried::have`), of the torrent's length and with
    /// at least one piece. Intake only.
    pub have: Option<Box<[u8]>>,
}

/// The files of a removed download, deleted once the engine's lock is free.
pub(super) struct Deletion {
    pub seed: Seed,
    pub meta: Arc<Metainfo>,
    pub mode: RemoveMode,
    /// Somebody is there to answer a question of Windows.
    pub attended: bool,
    /// The originals moves of its files left that are its data
    /// (`journal::originals_without_copies`): they go as its files go, once they can
    /// (`Shared::hand_over_left`).
    pub originals: Vec<PathBuf>,
}

impl Deletion {
    /// Deletes the files, or puts them into the Recycle Bin, as the settings say. Only the
    /// torrent's files and the folders they leave empty go; a folder the files were put
    /// straight into (no folder of their own) stays. Returns the files that stay, and how many
    /// there were. Waits for the disk, and for the user when Windows asks him.
    fn run(self) -> (Vec<adding::Kept>, usize) {
        let own = self.seed.owns_folder(self.meta.multi_file);
        let (mut files, mut dirs) = (Vec::new(), Vec::new());
        for (folder, meta) in places(&self.seed, &self.meta) {
            let (f, d) = adding::removal_paths(&folder, &meta, own);
            files.extend(f);
            dirs.extend(d);
        }
        // What was kept of files deleted before (issue #34) is no file of the user's: it goes for
        // good, the Recycle Bin is not asked to keep it.
        let small: Vec<PathBuf> = self
            .meta
            .deleted
            .keys()
            .map(|&index| drop_files::kept_file(&self.seed.folder, &self.meta.info_hash, index))
            .collect();
        let of_deleted: Vec<PathBuf> = files.extract_if(.., |p| small.contains(p)).collect();
        adding::delete(&of_deleted);
        let kept = match self.mode {
            RemoveMode::Delete => adding::delete(&files),
            RemoveMode::RecycleBin => adding::recycle(&files, self.attended),
        };
        for dir in dirs {
            // Fails on a folder that still holds something: it stays.
            let _ = std::fs::remove_dir(dir);
        }
        (kept, files.len())
    }
}

/// A map of `pieces` pieces with every one set, as a `.bitv` keeps it.
fn every_piece(pieces: u32) -> Box<[u8]> {
    let pieces = pieces as usize;
    let mut map = vec![0xffu8; pieces.div_ceil(8)];
    if let (Some(last), tail @ 1..) = (map.last_mut(), pieces % 8) {
        *last = 0xff << (8 - tail);
    }
    map.into_boxed_slice()
}

/// The entry of `Shared::deleting` for the files a removed download kept apart.
fn apart_key(hash: &str) -> String {
    format!("{hash}/apart")
}

/// Where a download's files are: its folder with the files there, and the folder of the files
/// it keeps apart for a while (`Seed::split`) with those. Only a file's own place is touched:
/// a file of that name in the other folder is somebody else's.
fn places(seed: &Seed, meta: &Arc<Metainfo>) -> Vec<(PathBuf, Arc<Metainfo>)> {
    let Some(split) = &seed.split else {
        return vec![(seed.folder.clone(), meta.clone())];
    };
    let mut home = (**meta).clone();
    home.files.retain(|f| !split.files.contains(&f.index));
    vec![
        (seed.folder.clone(), Arc::new(home)),
        (
            split.folder.clone(),
            Arc::new(paths::only_files(meta, &split.files)),
        ),
    ]
}

impl Engine {
    /// Replaces qBittorrent's adding options (Settings → Downloads). The download folder kept
    /// for automatic mode is not part of it: `set_save_path` keeps that one.
    pub fn set_adding(&self, adding: AddingSettings) -> Answer<()> {
        self.update_settings(move |settings| {
            let mut adding = clean_adding(adding)?;
            adding.save_path = settings.adding.save_path.clone();
            settings.adding = adding;
            Ok(())
        })
    }

    /// The window's download folder, where downloads in automatic mode without a category
    /// folder go. When it changes, those downloads follow `on_save_path_change`.
    pub fn set_save_path(&self, path: Option<PathBuf>) -> Answer<()> {
        self.run(|sh| async move { sh.set_save_path(path).await })
    }

    /// Automatic torrent management of one download: on, its files move to the folder of its
    /// category (or the download folder); off, they stay where they are.
    pub fn set_auto_tmm(&self, hash: &str, on: bool) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_auto_tmm(&hash, on).await })
    }
}

/// The options as typed, tidied and checked: folders must be full paths.
pub(super) fn clean_adding(mut a: AddingSettings) -> anyhow::Result<AddingSettings> {
    let folder = |p: Option<PathBuf>, what: &str| -> anyhow::Result<Option<PathBuf>> {
        let p = p.filter(|p| !p.as_os_str().is_empty());
        if let Some(p) = &p {
            ensure!(
                p.is_absolute(),
                "Choose a full folder path for {what}, such as {}Torrents",
                crate::config::EXAMPLE_DIR
            );
        }
        Ok(p)
    };
    a.copy_torrents_to = folder(a.copy_torrents_to, "the copies of added .torrent files")?;
    a.copy_finished_to = folder(a.copy_finished_to, "the copies of finished .torrent files")?;
    a.excluded_names = adding::parse_masks(&a.excluded_names.join("\n"));
    let mut watch: Vec<adding::WatchFolder> = Vec::new();
    for mut w in std::mem::take(&mut a.watch) {
        if w.folder.as_os_str().is_empty()
            || watch
                .iter()
                .any(|x| adding::same_folder(&x.folder, &w.folder))
        {
            continue;
        }
        w.save_path = folder(w.save_path, "a watch folder's downloads")?;
        w.category = w
            .category
            .map(|c| c.trim().to_owned())
            .filter(|c| !c.is_empty());
        watch.push(w);
    }
    a.watch = watch;
    Ok(a)
}

/// The tracker URLs of a magnet link (`tr`, `tr.1`, …).
fn magnet_trackers(link: &str) -> Vec<String> {
    let Some((_, query)) = link.trim().split_once('?') else {
        return Vec::new();
    };
    url::form_urlencoded::parse(query.as_bytes())
        .filter(|(key, _)| key == "tr" || key.starts_with("tr."))
        .map(|(_, value)| value.into_owned())
        .collect()
}

fn is_magnet(source: &Source) -> bool {
    let text = match source {
        Source::Magnet(s) | Source::Url(s) => s.as_str(),
        Source::File(p) => {
            return p
                .to_string_lossy()
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("magnet:");
        }
    };
    text.trim_start()
        .to_ascii_lowercase()
        .starts_with("magnet:")
}

/// The category whose masks a new torrent matches (issue #19), by its name and the files it
/// downloads: those chosen, else all but the excluded names (Intake). Its metadata is known
/// here, a magnet link's too: it is fetched before the add is planned.
fn auto_category(req: &AddRequest, meta: &Metainfo, settings: &EngineSettings) -> Option<String> {
    let a = &settings.adding;
    let wanted = |index: usize, path: &[String]| match (&req.only_files, req.kind) {
        (_, Kind::Air) => true,
        (Some(only), _) => only.contains(&index),
        (None, _) => {
            req.opts.files_chosen
                || !adding::is_excluded(path, &a.excluded_names, a.exclude_no_extension)
        }
    };
    let files: Vec<&[String]> = meta
        .files
        .iter()
        .filter(|f| wanted(f.index, &f.path))
        .map(|f| f.path.as_slice())
        .collect();
    let picked =
        crate::category::auto_category(&settings.categories, &meta.name, files.iter().copied())?;
    tracing::info!(
        "\"{}\" is filed under category \"{picked}\" by its masks",
        meta.name
    );
    Some(picked)
}

/// The folder a download in automatic mode belongs in: its category's, else the download
/// folder. None while neither is known.
fn auto_folder(settings: &EngineSettings, category: Option<&str>) -> Option<PathBuf> {
    match category {
        Some(c) => adding::category_folder(
            &settings.categories,
            c,
            settings.adding.save_path.as_deref(),
        ),
        None => settings.adding.save_path.clone(),
    }
}

impl Shared {
    /// Applies the adding options to a request before anything is checked: the category, the
    /// folder of automatic mode, the excluded names, the stop condition.
    pub(super) fn plan_add(&self, req: &mut AddRequest, meta: &Metainfo) -> anyhow::Result<Plan> {
        // A map of another length is of another torrent; one without a piece saves no reading.
        let have = req
            .opts
            .carried
            .as_mut()
            .and_then(|c| c.have.take())
            .filter(|map| {
                req.kind == Kind::Intake
                    && map.len() == (meta.pieces as usize).div_ceil(8)
                    && map.iter().any(|&b| b != 0)
            });
        let settings = self.store.lock().settings.clone();
        let a = &settings.adding;
        let category = match req.opts.category.as_deref().map(str::trim) {
            // Chosen by whoever adds it ("" = none): that wins over the masks.
            Some(c) => (!c.is_empty()).then(|| c.to_owned()),
            None => auto_category(req, meta, &settings),
        };
        let o = &req.opts;
        if let Some(c) = &category {
            ensure!(
                settings.categories.iter().any(|x| &x.name == c),
                "There is no category \"{c}\". Add it in Settings first"
            );
        }
        if req.kind == Kind::Air {
            // Air seeds the files where they are: nothing of the placing applies to it.
            return Ok(Plan {
                category,
                ..Plan::default()
            });
        }
        let auto_tmm = o.auto_tmm.unwrap_or(a.auto_tmm);
        if auto_tmm && let Some(folder) = auto_folder(&settings, category.as_deref()) {
            req.folder = folder;
        }
        let layout = o.layout.unwrap_or(a.content_layout);
        let folder_name = o.folder_name.as_deref().map(str::trim).filter(|n| !n.is_empty());
        // One from another client is the folder its files are in already, checked as theirs.
        if let Some(name) = folder_name
            && o.carried.is_none()
            && let Some(problem) = adding::folder_name_problem(name)
        {
            bail!("{}: \"{name}\"", problem.words());
        }
        let folder_name = folder_name.map(str::to_owned);
        if req.only_files.is_none() && !o.files_chosen {
            let excluded = adding::excluded_indices(
                meta.files.iter().map(|f| (f.index, f.path.as_slice())),
                &a.excluded_names,
                a.exclude_no_extension,
            );
            if !excluded.is_empty() {
                let keep: Vec<usize> = meta
                    .files
                    .iter()
                    .map(|f| f.index)
                    .filter(|i| !excluded.contains(i))
                    .collect();
                ensure!(
                    !keep.is_empty(),
                    "Every file of \"{}\" matches the excluded file names (Settings → Downloads), so there is nothing to download",
                    meta.name
                );
                tracing::info!(
                    "\"{}\": {} file(s) skipped by the excluded file names",
                    meta.name,
                    excluded.len()
                );
                req.only_files = Some(keep);
            }
        }
        let stop = o.stop_condition.unwrap_or(a.stop_condition);
        if stop == StopCondition::MetadataReceived && is_magnet(&req.source) {
            // The metadata of a magnet link is fetched before it is added: it is added stopped.
            req.start_paused = true;
        }
        Ok(Plan {
            layout: (layout != ContentLayout::Original).then_some(layout),
            auto_tmm,
            category,
            stop_when_checked: stop == StopCondition::FilesChecked && !req.start_paused,
            add_to_top: o.add_to_top.unwrap_or(a.add_to_top),
            skip_check: o.skip_check,
            folder_name,
            have,
        })
    }

    /// A download already in the list, added to Intake again: with "merge trackers" on, the
    /// new trackers join the ones it has and the add ends there (`Some(hash)`). Otherwise
    /// None, and the add goes on to refuse it as before. Never across Air and Intake: a
    /// torrent Air seeds never gets trackers from an add to Intake, nor the other way round.
    pub(super) async fn merge_duplicate(
        &self,
        req: &AddRequest,
        meta: &Metainfo,
    ) -> anyhow::Result<Option<String>> {
        let hash = meta.info_hash.clone();
        let merge = {
            let store = self.store.lock();
            let Some(existing) = store.find(&hash) else {
                return Ok(None);
            };
            if existing.kind != Kind::Intake || req.kind != Kind::Intake {
                return Ok(None);
            }
            req.opts.merge_trackers.unwrap_or(store.settings.adding.merge_trackers)
        };
        if !merge {
            return Ok(None);
        }
        ensure!(
            !meta.private,
            "\"{}\" is already in the list. The trackers of a private torrent are not merged",
            meta.name
        );
        let mut urls: Vec<String> = meta.trackers.iter().map(|(u, _)| u.clone()).collect();
        if let Source::Magnet(link) = &req.source {
            urls.extend(magnet_trackers(link));
        }
        let _guard = self.lock_open().await?;
        let seed = self.seed(&hash)?;
        ensure!(
            seed.kind == Kind::Intake,
            "\"{}\" is already in the list",
            meta.name
        );
        let known = match self.metainfo(&hash) {
            Ok(meta) => meta,
            Err(_) => Arc::new(read_seed_metainfo(&seed)?.1),
        };
        let mut list = configured_trackers(&seed, &known);
        let mut tier = list.iter().map(|t| t.tier + 1).max().unwrap_or(0);
        let mut added = 0;
        for url in urls.iter().map(|u| u.trim()) {
            if parse_tracker_url(url).is_none() || list.iter().any(|t| t.url == url) {
                continue;
            }
            list.push(TrackerEntry {
                url: url.to_owned(),
                tier,
            });
            tier += 1;
            added += 1;
        }
        if added > 0 {
            self.apply_trackers(&seed, list).await?;
        }
        tracing::info!(
            "\"{}\" is already in the list: {added} new tracker(s) merged",
            seed.shown_name()
        );
        Ok(Some(hash))
    }

    /// After a new torrent is in the list: the copy of its .torrent file and its pieces saved
    /// as verified before the session first checks it: those another client had (`Plan::have`),
    /// or all of them for "skip hash check". The first check then reads only a sample of them.
    pub(super) async fn after_add(
        &self,
        seed: &Seed,
        meta: &Metainfo,
        bytes: &Bytes,
        plan: &Plan,
        session: Option<&Arc<Session>>,
    ) {
        let copy_to = self.store.lock().settings.adding.copy_torrents_to.clone();
        if let Some(dir) = copy_to {
            let (name, bytes) = (seed.name.clone(), bytes.clone());
            // Not waited for: the folder can be on a drive that does not answer, and the engine
            // is locked here.
            tokio::task::spawn_blocking(move || match adding::copy_torrent(&dir, &name, &bytes) {
                Ok(path) => tracing::debug!("Copied the .torrent file to {}", path.display()),
                Err(e) => tracing::warn!("Could not copy the .torrent file: {e:#}"),
            });
        }
        let have = plan
            .have
            .clone()
            .or_else(|| plan.skip_check.then(|| every_piece(meta.pieces)));
        let Ok(id) = Id20::from_str(&seed.info_hash) else {
            return;
        };
        if seed.kind != Kind::Intake {
            return;
        }
        // Piece data of an earlier download of it, removed while Intake was not running, says nothing
        // of this one.
        if let Err(e) = self.forget_pieces(Kind::Intake, &seed.info_hash).await {
            tracing::warn!("\"{}\": {e:#}", seed.shown_name());
        }
        let Some(have) = have else { return };
        let from = if plan.have.is_some() { "the pieces brought over" } else { "every piece" };
        match self.save_pieces(session, id, have).await {
            Ok(()) => tracing::info!(
                "\"{}\": {from} taken as checked, only a sample of them is read",
                seed.shown_name()
            ),
            Err(e) => tracing::warn!("Could not save {from} as checked: {e:#}"),
        }
    }

    /// Saves `have` as the piece data of a download not checked yet: through Intake's session,
    /// else straight into its folder, where the session finds it when it starts, after a
    /// restart too. Flushed before it takes the name, like the list.
    pub(super) async fn save_pieces(
        &self,
        session: Option<&Arc<Session>>,
        id: Id20,
        have: Box<[u8]>,
    ) -> anyhow::Result<()> {
        if let Some(session) = session {
            return session.store_fastresume(id, have).await;
        }
        let folder = self.data_dir.join("session-intake");
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&folder)
                .with_context(|| format!("Could not create {}", folder.display()))?;
            crate::store::write_atomic(&folder.join(format!("{id:?}.bitv")), &have)
        })
        .await?
    }

    /// Called by `collect` for each torrent of the session: the stop condition "files
    /// checked", and the work on a download that just completed. Returns whether the record
    /// changed.
    pub(super) fn placing_collected(
        &self,
        seed: &mut Seed,
        live: bool,
        completed: bool,
        adding: &AddingSettings,
    ) -> bool {
        let mut changed = false;
        if seed.stop_when_checked && live {
            // The check is over once the torrent runs: it stops as asked.
            seed.stop_when_checked = false;
            seed.forced = false;
            seed.set_pause_reason(Some(PauseReason::Manual));
            changed = true;
        }
        if completed {
            if adding.recheck_on_completion {
                self.placing.rechecks.lock().push(seed.info_hash.clone());
            }
            if adding.copy_finished_to.is_some() {
                self.placing
                    .copies
                    .lock()
                    .push((seed.name.clone(), seed.torrent_file.clone()));
            }
        }
        changed
    }

    /// The work `placing_collected` left: copies of finished .torrent files, then the checks
    /// on completion. Call with `op_lock` held (from `tick`).
    pub(super) async fn run_placing(&self) -> bool {
        let copies = std::mem::take(&mut *self.placing.copies.lock());
        let copy_to = self.store.lock().settings.adding.copy_finished_to.clone();
        if !copies.is_empty()
            && let Some(dir) = copy_to
        {
            // Not waited for, as in `after_add`.
            tokio::task::spawn_blocking(move || {
                for (name, file) in copies {
                    let copied = std::fs::read(&file)
                        .with_context(|| format!("Could not read {}", file.display()))
                        .and_then(|bytes| adding::copy_torrent(&dir, &name, &bytes));
                    match copied {
                        Ok(path) => {
                            tracing::info!("Copied the .torrent file to {}", path.display())
                        }
                        Err(e) => {
                            tracing::warn!("Could not copy the finished .torrent file: {e:#}")
                        }
                    }
                }
            });
        }
        let rechecks = std::mem::take(&mut *self.placing.rechecks.lock());
        let mut later = Vec::new();
        let mut checked = false;
        for hash in rechecks {
            if self.moving.lock().contains_key(&hash) && !self.held_moves.lock().contains_key(&hash)
            {
                // Its files are moving (to the folder for completed downloads, or one by one):
                // checked once they are in their place, on a later tick.
                later.push(hash);
                continue;
            }
            checked = true;
            if let Err(e) = self.recheck_locked(&hash).await {
                tracing::warn!("Could not check the completed download again: {e:#}");
            } else {
                tracing::info!("Checking the completed download {hash} again");
            }
        }
        self.placing.rechecks.lock().extend(later);
        checked
    }

    /// The names of the files of a download just taken off the list stay taken until
    /// `delete_content` is done with them: in its folder and, for the files it kept apart, in
    /// theirs.
    pub(super) fn reserve_deletion(&self, seed: &Seed, meta: &Arc<Metainfo>) {
        let mut deleting = self.deleting.lock();
        deleting.insert(seed.info_hash.clone(), (seed.folder.clone(), meta.clone()));
        if let Some(split) = &seed.split {
            let apart = Arc::new(paths::only_files(meta, &split.files));
            deleting.insert(apart_key(&seed.info_hash), (split.folder.clone(), apart));
        }
    }

    /// The files of a download just taken off the list ("remove with files"). Call without
    /// `op_lock`. What could not be deleted is told: in the answer and in the journal.
    pub(super) async fn delete_content(&self, deletion: Option<Deletion>) -> anyhow::Result<()> {
        let Some(deletion) = deletion else {
            return Ok(());
        };
        let seed = deletion.seed.clone();
        let kept = tokio::task::spawn_blocking(move || deletion.run()).await;
        {
            let mut deleting = self.deleting.lock();
            deleting.remove(&seed.info_hash);
            deleting.remove(&apart_key(&seed.info_hash));
        }
        let (kept, total) = kept.context("The files could not be deleted")?;
        let Some(first) = kept.first() else {
            return Ok(());
        };
        let text = format!(
            "Removed from the list, but {} of {total} files could not be deleted and stay in {}: {}: {}",
            kept.len(),
            seed.folder.display(),
            first.path.display(),
            first.why
        );
        self.event(EventKind::TorrentError, Some(&seed), &text);
        self.publish();
        bail!(text)
    }

    /// `set_meta_many`, then the downloads in automatic mode follow their new category.
    pub(super) async fn set_meta_following(
        self: &Arc<Self>,
        edits: Vec<TorrentMeta>,
    ) -> anyhow::Result<Batch> {
        let (directs, edits): (Vec<_>, Vec<_>) =
            edits.into_iter().partition(|e| self.directs.has(&e.hash));
        let filed = self.set_direct_meta(directs);
        if edits.is_empty() {
            return Ok(filed);
        }
        let (mut batch, moved) = self.set_meta_many(edits).await?;
        batch.join(filed);
        let policy = self.store.lock().settings.adding.on_category_change;
        for (hash, category) in moved {
            let follows = self.seed(&hash).is_ok_and(|seed| {
                seed.auto_tmm && seed.kind == Kind::Intake && seed.category != category
            });
            if follows && let Err(e) = self.follow(&hash, policy).await {
                batch.done.retain(|h| *h != hash);
                batch.failed.push((hash, format!("{e:#}")));
            }
        }
        Ok(batch)
    }

    /// `set_categories`, then the downloads in automatic mode whose category folder changed
    /// follow `on_category_folder_change`.
    pub(super) async fn set_categories_following(
        self: &Arc<Self>,
        categories: Vec<Category>,
    ) -> anyhow::Result<()> {
        let before = self.auto_folders();
        self.set_categories(categories, &[]).await?;
        let left: HashSet<String> = {
            let store = self.store.lock();
            store.settings.categories.iter().map(|c| c.name.clone()).collect()
        };
        self.refile_directs(|_, c| c.filter(|c| left.contains(c)));
        let policy = self.store.lock().settings.adding.on_category_folder_change;
        self.follow_changed(before, policy).await
    }

    /// `set_categories` with the torrents of `filed` back where they were filed; those in
    /// automatic mode go back to their category's folder.
    pub(super) async fn restore_categories(
        self: &Arc<Self>,
        categories: Vec<Category>,
        filed: Vec<Filed>,
    ) -> anyhow::Result<()> {
        self.set_categories(categories, &filed).await?;
        self.refile_directs(|id, c| {
            filed.iter().find(|f| f.info_hash == id).map(|f| f.category.clone()).or(c)
        });
        let mut first_error = None;
        for f in filed.iter().filter(|f| f.auto_tmm) {
            let there = self
                .seed(&f.info_hash)
                .is_ok_and(|s| s.auto_tmm && s.category.as_ref() == Some(&f.category));
            if there && let Err(e) = self.move_to_auto_folder(&f.info_hash).await {
                tracing::warn!("{e:#}");
                first_error.get_or_insert(e);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    pub(super) async fn rename_category(
        self: &Arc<Self>,
        from: &str,
        to: &str,
    ) -> anyhow::Result<()> {
        let to = to.trim();
        let before = self.auto_folders();
        {
            let _guard = self.op_lock.lock().await;
            let mut store = self.store.lock();
            ensure!(
                store.settings.categories.iter().any(|c| c.name == from),
                "There is no category \"{from}\""
            );
            let mut categories = store.settings.categories.clone();
            for c in &mut categories {
                adding::rename_in(&mut c.name, from, to);
            }
            let categories = Self::clean_categories(categories)?;
            let had = (store.settings.clone(), store.seeds.clone());
            store.settings.categories = categories;
            for w in &mut store.settings.adding.watch {
                if let Some(c) = &mut w.category {
                    adding::rename_in(c, from, to);
                }
            }
            for s in &mut store.seeds {
                if let Some(c) = &mut s.category {
                    adding::rename_in(c, from, to);
                }
            }
            if let Err(e) = store.save() {
                (store.settings, store.seeds) = had;
                return Err(e);
            }
        }
        self.refile_directs(|_, c| {
            c.map(|mut c| {
                adding::rename_in(&mut c, from, to);
                c
            })
        });
        self.publish();
        // A category without a folder of its own can be named by its folder ("Films/Old").
        let policy = self.store.lock().settings.adding.on_category_folder_change;
        self.follow_changed(before, policy).await
    }

    async fn set_save_path(self: &Arc<Self>, path: Option<PathBuf>) -> anyhow::Result<()> {
        let path = path.filter(|p| !p.as_os_str().is_empty() && p.is_absolute());
        // Asked again on every start with the same folder: answered without waiting for the
        // lock, which a starting session holds for minutes (the Web UI waited for it).
        if self.store.lock().settings.adding.save_path == path {
            return Ok(());
        }
        let before = self.auto_folders();
        let had = {
            let _guard = self.op_lock.lock().await;
            let mut store = self.store.lock();
            if store.settings.adding.save_path == path {
                return Ok(());
            }
            let had = std::mem::replace(&mut store.settings.adding.save_path, path.clone());
            if let Err(e) = store.save() {
                store.settings.adding.save_path = had;
                return Err(e);
            }
            had
        };
        self.publish();
        if had.is_none() {
            // The first time the app says where its downloads go: nothing has changed.
            return Ok(());
        }
        let policy = self.store.lock().settings.adding.on_save_path_change;
        self.follow_changed(before, policy).await
    }

    async fn set_auto_tmm(self: &Arc<Self>, hash: &str, on: bool) -> anyhow::Result<()> {
        {
            let _guard = self.op_lock.lock().await;
            let seed = self.seed(hash)?;
            ensure!(
                seed.kind == Kind::Intake,
                "Automatic management is for downloads. Air seeds your files where they are"
            );
            ensure!(
                !on || !seed.folder_by_hand,
                "Its folder was pointed at by hand, and automatic management would move it. To \
                 put it in its category's folder, move its files there with \"Move files\""
            );
            self.edit_seed(hash, |s| {
                s.auto_tmm = on;
                Ok(())
            })?;
            self.publish();
        }
        if !on {
            return Ok(());
        }
        if let Err(e) = self.move_to_auto_folder(hash).await {
            // Automatic means "in its category's folder": a download that could not go there
            // stays manual.
            let _guard = self.op_lock.lock().await;
            let _ = self.edit_seed(hash, |s| {
                s.auto_tmm = false;
                Ok(())
            });
            self.publish();
            return Err(e);
        }
        Ok(())
    }

    /// Where each download in automatic mode belongs now.
    fn auto_folders(&self) -> Vec<(String, Option<PathBuf>)> {
        let store = self.store.lock();
        store
            .seeds
            .iter()
            .filter(|s| s.kind == Kind::Intake && s.auto_tmm)
            .map(|s| {
                (
                    s.info_hash.clone(),
                    auto_folder(&store.settings, s.category.as_deref()),
                )
            })
            .collect()
    }

    /// The downloads whose automatic folder is not what it was follow `policy`.
    async fn follow_changed(
        self: &Arc<Self>,
        before: Vec<(String, Option<PathBuf>)>,
        policy: TmmChange,
    ) -> anyhow::Result<()> {
        let now: HashMap<String, Option<PathBuf>> = self.auto_folders().into_iter().collect();
        let mut first_error = None;
        for (hash, old) in before {
            let Some(new) = now.get(&hash) else { continue };
            if *new == old {
                continue;
            }
            if let Err(e) = self.follow(&hash, policy).await {
                tracing::warn!("{e:#}");
                first_error.get_or_insert(e);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    async fn follow(self: &Arc<Self>, hash: &str, policy: TmmChange) -> anyhow::Result<()> {
        match policy {
            TmmChange::Relocate => self.move_to_auto_folder(hash).await,
            TmmChange::Manual => {
                let _guard = self.op_lock.lock().await;
                self.edit_seed(hash, |s| {
                    s.auto_tmm = false;
                    Ok(())
                })?;
                self.publish();
                Ok(())
            }
        }
    }

    /// Moves a download in automatic mode into its folder, when it is not there yet.
    async fn move_to_auto_folder(self: &Arc<Self>, hash: &str) -> anyhow::Result<()> {
        let (seed, settings) = {
            let store = self.store.lock();
            let seed = store
                .find(hash)
                .cloned()
                .context("Torrent not found in the list")?;
            (seed, store.settings.clone())
        };
        let Some(base) = auto_folder(&settings, seed.category.as_deref()) else {
            return Ok(());
        };
        if seed.folder_by_hand {
            // Pointed at by hand: it stays where it is (`set_auto_tmm` refuses to turn it on).
            return Ok(());
        }
        if seed.finished_unix.is_none() && seed.final_folder.is_some() {
            // Still in the folder for incomplete downloads: it moves when it is finished.
            let _guard = self.op_lock.lock().await;
            self.edit_seed(hash, |s| {
                if s.final_folder.is_some() {
                    s.final_folder = Some(base);
                }
                Ok(())
            })?;
            self.publish();
            return Ok(());
        }
        let meta = match self.metainfo(hash) {
            Ok(meta) => meta,
            Err(_) => Arc::new(read_seed_metainfo(&seed)?.1),
        };
        let target = seed.content_in(meta.multi_file, &base);
        if path_key(&target)? == path_key(&seed.folder)? {
            return Ok(());
        }
        self.move_storage(hash, base).await.with_context(|| {
            format!(
                "\"{}\" could not move to the folder of its category",
                seed.shown_name()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnet_trackers_and_kinds_of_source() {
        let link = "magnet:?xt=urn:btih:abc&tr=udp%3A%2F%2Fa%3A1&dn=x&tr.1=http://b/announce";
        assert_eq!(magnet_trackers(link), ["udp://a:1", "http://b/announce"]);
        assert!(is_magnet(&Source::Magnet(link.into())));
        assert!(is_magnet(&Source::File(" MAGNET:?xt".into())));
        assert!(!is_magnet(&Source::File("C:\\a.torrent".into())));
        assert!(!is_magnet(&Source::Url("https://x/a.torrent".into())));
    }

    #[test]
    fn typed_options_are_tidied_and_folders_must_be_full_paths() {
        let a = AddingSettings {
            excluded_names: vec![" *.txt ".into(), "".into(), "*.TXT".into()],
            copy_torrents_to: Some(PathBuf::new()),
            watch: vec![
                adding::WatchFolder {
                    folder: "C:\\W".into(),
                    category: Some("  ".into()),
                    ..Default::default()
                },
                adding::WatchFolder {
                    folder: "c:\\w\\".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let a = clean_adding(a).unwrap();
        assert_eq!(a.excluded_names, ["*.txt"]);
        assert_eq!(a.copy_torrents_to, None);
        assert_eq!(a.watch.len(), 1);
        assert_eq!(a.watch[0].category, None);
        let bad = AddingSettings {
            copy_finished_to: Some("relative\\dir".into()),
            ..Default::default()
        };
        assert!(clean_adding(bad).is_err());
    }
}
