//! Finished files of a download that still downloads go to its own folder one by one
//! (`EngineSettings::move_completed_files`): from the folder for incomplete downloads into the
//! folder it moves to when finished (`move_completed_to` when that is set), or the newly chosen
//! files kept in the folder for incomplete downloads back into the download's folder
//! (`Seed::split`). Files already in the download's own folder follow it when that folder changes
//! (a category, automatic mode), whatever the option, once each of them is complete.
//!
//! The download goes on meanwhile: a file is renamed by the layout that reads it, or copied to
//! another drive and read from the copy once that is whole. One move at a time, by one worker,
//! with a manifest of a move of single files (`journal.rs`), saved when the list has the files in
//! the new folder. A copy keeps its original until then. An original another program holds, or
//! a manifest that could not be deleted, is kept on record and done later (`settle_leftover`),
//! before anything else moves that download's files. An original that still cannot go after a
//! few tries is told to the user, on the row and in the events, and its manifest is set aside:
//! the download's other moves go on, and the original goes when it can (`settle_left`), at once
//! when the user checks the download again. A download taken off the list meanwhile hands what
//! is left over (`hand_over_left`): its originals go by what is on the disk.
use super::*;
use journal::{Journal, Kept, Planned, Removed, Settled};

/// How long a left original waits before it is tried again.
const LEFTOVER_RETRY: Duration = Duration::from_secs(30);
/// Tries of a left original before the user is told and the download's other moves go on
/// without it: about two minutes.
pub(super) const LEFTOVER_TRIES: u32 = 4;
/// How long an original told to the user waits before it is tried again by itself.
const LEFT_RETRY: Duration = Duration::from_secs(5 * 60);

/// A download and its file moved by itself, or None for the files that follow its folder.
type FailureKey = (String, Option<usize>);

/// The files of one download to move now, all from one folder to another.
pub(in crate::engine) struct FileMove {
    pub(super) hash: String,
    pub(super) files: BTreeSet<usize>,
    pub(super) from: PathBuf,
    pub(super) to: PathBuf,
}

impl FileMove {
    /// What its failures are counted for: the file moved by itself, or (None) the files that
    /// follow a new folder of the download.
    fn key(&self) -> FailureKey {
        let file = match self.files.len() {
            1 => self.files.first().copied(),
            _ => None,
        };
        (self.hash.clone(), file)
    }
}

/// The worker that moves single files and what it keeps for this run.
#[derive(Default)]
pub(in crate::engine) struct FileMoves {
    worker: AtomicBool,
    /// Failed moves by download and file (`FileMove::key`): when it is tried again, failures so
    /// far. A file another program holds does not hold up the other files.
    failures: Mutex<HashMap<FailureKey, (Instant, u32)>>,
    /// Downloads whose last move of single files left its manifest: when that is tried again,
    /// failures so far.
    leftovers: Mutex<HashMap<String, (Instant, u32)>>,
    /// Manifests set aside (`journal::settle_left`): their download, when they are tried again.
    left: Mutex<HashMap<PathBuf, (String, Instant)>>,
    /// Those of `leftovers` (by download) and `left` (by manifest) being ended now, by one
    /// caller at a time.
    settling: Mutex<HashSet<String>>,
    /// What the rows say of a manifest left (`Shared::file_move_note`): its download, the text.
    notes: Mutex<HashMap<PathBuf, (String, String)>>,
    /// `path_key` of the folders compared, so that a tick does not ask the disk (a sleeping
    /// network drive) again and again.
    keys: Mutex<HashMap<PathBuf, PathBuf>>,
}

impl Shared {
    /// Starts the worker that moves finished files one by one, when a file is due to move or a
    /// left original is due to go. Called every tick, with `op_lock` held.
    pub(in crate::engine) fn start_file_moves(self: &Arc<Self>) {
        let moves = &self.placing.files;
        if self.moves_held.load(Ordering::SeqCst)
            || self.shutdown.is_cancelled()
            || moves.worker.load(Ordering::SeqCst)
        {
            return;
        }
        let now = Instant::now();
        let leftovers: Vec<String> = moves
            .leftovers
            .lock()
            .iter()
            .filter(|(_, (at, _))| now >= *at)
            .map(|(hash, _)| hash.clone())
            .collect();
        let left: Vec<PathBuf> = moves
            .left
            .lock()
            .iter()
            .filter(|(_, (_, at))| now >= *at)
            .map(|(path, _)| path.clone())
            .collect();
        let first = self.next_file_move();
        if first.is_none() && leftovers.is_empty() && left.is_empty() {
            return;
        }
        if moves.worker.swap(true, Ordering::SeqCst) {
            return;
        }
        let sh = self.clone();
        tokio::spawn(async move {
            let _flag = WorkerFlag(&sh.placing.files.worker);
            for hash in leftovers {
                if sh.shutdown.is_cancelled() {
                    return;
                }
                if let Err(e) = sh.settle_leftover(&hash, false).await {
                    tracing::debug!("{hash}: {e:#}");
                }
            }
            for path in left {
                if sh.shutdown.is_cancelled() {
                    return;
                }
                sh.settle_left(&path).await;
            }
            let mut next = first;
            while let Some(job) = next.take() {
                sh.move_files(job).await;
                if sh.shutdown.is_cancelled() || sh.moves_held.load(Ordering::SeqCst) {
                    break;
                }
                let _guard = sh.op_lock.lock().await;
                next = sh.next_file_move();
            }
        });
    }

    /// The next files due to move, of any download. Asks the disk only about a file that is
    /// complete and elsewhere, and only once per folder. Call with `op_lock` held.
    pub(super) fn next_file_move(&self) -> Option<FileMove> {
        let session = self.session(Kind::Intake);
        let (one_by_one, global, seeds) = {
            let store = self.store.lock();
            let one_by_one = store.settings.move_completed_files;
            let seeds: Vec<Seed> = store
                .seeds
                .iter()
                .filter(|s| {
                    s.kind == Kind::Intake
                        && s.finished_unix.is_none()
                        && (s.split.is_some() || (one_by_one && s.final_folder.is_some()))
                })
                .cloned()
                .collect();
            (one_by_one, store.settings.move_completed_to.clone(), seeds)
        };
        if seeds.is_empty() {
            return None;
        }
        let now = Instant::now();
        let failures = self.placing.files.failures.lock().clone();
        let leftovers: HashSet<String> =
            self.placing.files.leftovers.lock().keys().cloned().collect();
        for seed in seeds {
            let hash = &seed.info_hash;
            if self.moving.lock().contains_key(hash)
                || self.held_moves.lock().contains_key(hash)
                || leftovers.contains(hash)
                || self.file_checks.is_on(hash)
            {
                continue;
            }
            let waits = |file: Option<usize>| {
                failures
                    .get(&(hash.clone(), file))
                    .is_some_and(|(next, _)| now < *next)
            };
            // A folder pointed at by hand is not moved when finished: its files stay there too.
            let global = global.as_deref().filter(|_| !seed.folder_by_hand);
            match self.file_move_of(&seed, session.as_ref(), one_by_one, global, &waits)
            {
                Ok(Some(job)) => return Some(job),
                Ok(None) => {}
                Err(e) => tracing::debug!("\"{}\": {e:#}", seed.shown_name()),
            }
        }
        None
    }

    /// What of this unfinished download is to move now, if anything.
    fn file_move_of(
        &self,
        seed: &Seed,
        session: Option<&Arc<Session>>,
        one_by_one: bool,
        global: Option<&Path>,
        waits: &dyn Fn(Option<usize>) -> bool,
    ) -> anyhow::Result<Option<FileMove>> {
        // Where its files belong once it is finished: where the move then takes it.
        let base = match (&seed.final_folder, global) {
            (Some(folder), global) => Some(global.unwrap_or(folder)),
            // In its own folder, going to the folder for completed downloads at the end: its
            // files go there all at once then, straight from where they are.
            (None, Some(_)) => return Ok(None),
            (None, None) => None,
        };
        let meta = self.metainfo(&seed.info_hash)?;
        let home = match base {
            Some(base) => seed.content_in(meta.multi_file, base),
            None => seed.folder.clone(),
        };
        let stats = torrent_handle(session, &seed.info_hash).map(|handle| handle.stats());
        if let Some(stats) = &stats {
            // Finished: the move of the whole download takes what is left (`moves.rs`).
            if stats.finished
                || !matches!(
                    stats.state,
                    TorrentStatsState::Live | TorrentStatsState::Paused
                )
            {
                return Ok(None);
            }
        }
        let layout = self.layouts.lock().get(&seed.info_hash).cloned();
        let mut to = home.clone();
        if let (Some(split), Some(_)) = (&seed.split, base) {
            if !self.same_folder(&split.folder, &home)? {
                // Its folder changed: the files there already follow it, all together. Not
                // while a failure of that move waits, counted as `move_files` counts it (a
                // single file by itself).
                let job = follow(seed, split, home, stats.as_ref(), layout.as_deref());
                return Ok(job.filter(|job| !waits(job.key().1)));
            }
            // By the name the list has for it.
            to = split.folder.clone();
        }
        if !one_by_one {
            return Ok(None);
        }
        // Complete and checked: as the download in its session has it now.
        let (Some(stats), Some(layout)) = (stats, layout) else {
            return Ok(None);
        };
        for (index, folder) in layout.complete_elsewhere(&stats.file_progress, &to) {
            // Where the list has it too, truly another folder, and not waiting after a failure.
            if folder != seed.file_folder(index)
                || waits(Some(index))
                || self.same_folder(&folder, &home)?
            {
                continue;
            }
            return Ok(Some(FileMove {
                hash: seed.info_hash.clone(),
                files: [index].into(),
                from: folder,
                to,
            }));
        }
        Ok(None)
    }

    /// Whether two folders are one, the disk asked once per folder.
    fn same_folder(&self, a: &Path, b: &Path) -> anyhow::Result<bool> {
        if a == b {
            return Ok(true);
        }
        Ok(self.folder_key(a)? == self.folder_key(b)?)
    }

    fn folder_key(&self, folder: &Path) -> anyhow::Result<PathBuf> {
        let keys = &self.placing.files.keys;
        if let Some(key) = keys.lock().get(folder) {
            return Ok(key.clone());
        }
        let key = path_key(folder)?;
        let mut keys = keys.lock();
        if keys.len() > 1000 {
            keys.clear();
        }
        keys.insert(folder.to_owned(), key.clone());
        Ok(key)
    }

    /// Moves the files of `job`; a failure is told once and tried again later, each time later,
    /// for that file alone.
    async fn move_files(self: &Arc<Self>, job: FileMove) {
        let result = self.try_move_files(&job).await;
        let failures = &self.placing.files.failures;
        let key = job.key();
        let Err(e) = result else {
            failures.lock().remove(&key);
            return;
        };
        let count = {
            let mut all = failures.lock();
            let entry = all.entry(key).or_insert((Instant::now(), 0));
            entry.1 += 1;
            entry.0 = Instant::now() + move_retry_delay(entry.1);
            entry.1
        };
        let seed = self.seed(&job.hash).ok();
        let name = seed.as_ref().map_or("", |s| s.shown_name());
        let text = format!(
            "Could not move finished files of \"{name}\" to {}: {e:#}. They stay in {}",
            job.to.display(),
            job.from.display()
        );
        if count == 1 {
            tracing::warn!("{text}");
            self.event(
                EventKind::TorrentError,
                seed.as_ref(),
                &format!("Could not move finished files to {}: {e:#}", job.to.display()),
            );
            self.publish();
        } else {
            tracing::debug!("{text} (try {count})");
        }
    }

    pub(super) async fn try_move_files(self: &Arc<Self>, job: &FileMove) -> anyhow::Result<()> {
        let hash = job.hash.as_str();
        // What the move before left is done first, else nothing moves.
        self.settle_leftover(hash, true).await?;
        let _in_flight = self.moves_in_flight.read().await;
        let (seed, meta, layout) = {
            let _guard = self.op_lock.lock().await;
            let Ok(seed) = self.seed(hash) else {
                return Ok(());
            };
            // Things changed since it was chosen (another move took the download, the files
            // went elsewhere, the program stops): nothing to do now, and nothing wrong.
            if self.shutdown.is_cancelled()
                || seed.kind != Kind::Intake
                || job.files.iter().any(|&i| seed.file_folder(i) != job.from)
                || self.moving.lock().contains_key(hash)
                || self.held_moves.lock().contains_key(hash)
            {
                return Ok(());
            }
            let meta = self.metainfo(hash)?;
            if let Some(handle) = torrent_handle(self.session(Kind::Intake).as_ref(), hash) {
                // Finished meanwhile (the move of the whole download takes it), or a file is
                // written again after a check: not now.
                let stats = handle.stats();
                let incomplete = meta.files.iter().any(|f| {
                    job.files.contains(&f.index)
                        && stats.file_progress.get(f.index).is_none_or(|&have| have < f.length)
                });
                if stats.finished || incomplete {
                    return Ok(());
                }
            }
            let part = paths::only_files(&meta, &job.files);
            // Not onto Air's files or another download's, not through a link, over nothing.
            self.check_download_paths(&job.to, &part)?;
            for (rel, _) in part.paths() {
                for path in crate::disk::names_of(&job.to.join(rel), &meta.endings) {
                    ensure!(!path.try_exists()?, "{} already exists", path.display());
                }
            }
            let layout = self.layouts.lock().get(hash).cloned();
            // Taken now: no other move, rename, check or removal while the files go.
            self.moving.lock().insert(hash.to_owned(), job.to.clone());
            (seed, meta, layout)
        };
        // By either name: out of its session a file not complete goes by the name it has.
        let mut planned = Vec::new();
        for file in meta.files.iter().filter(|f| job.files.contains(&f.index)) {
            let rel: PathBuf = file.path.iter().collect();
            for name in crate::disk::names_of(&rel, &meta.endings) {
                planned.push(Planned {
                    rel: name,
                    from: None,
                    file: Some(file.index),
                });
            }
        }
        let rels: Vec<PathBuf> = planned.iter().map(|p| p.rel.clone()).collect();
        let name = seed.shown_name().to_owned();
        let (data, from, to, files) = (
            self.data_dir.clone(),
            job.from.clone(),
            job.to.clone(),
            job.files.clone(),
        );
        let (id, live) = (hash.to_owned(), layout.clone());
        let moved = tokio::task::spawn_blocking(move || {
            // Nothing is written or moved when this fails.
            let journal = Journal::begin_with(&data, &id, &from, &to, &planned, Some(files))?;
            let copied = journal.transfer_live(live.as_deref(), &name);
            if let (Ok(copies), Some(layout)) = (&copied, &live) {
                // Read from the copies from now on.
                for (index, dst) in copies {
                    layout.moved_to(*index, dst, &to);
                }
            }
            Ok::<_, anyhow::Error>((journal, copied))
        })
        .await;
        let (journal, copied) = match moved {
            Ok(Ok(moved)) => moved,
            Ok(Err(e)) => {
                let _guard = self.op_lock.lock().await;
                self.moving.lock().remove(hash);
                return Err(e);
            }
            Err(e) => {
                let _guard = self.op_lock.lock().await;
                let e = anyhow::Error::new(e).context("File move worker stopped");
                if journal::path_of(&self.data_dir, hash)
                    .try_exists()
                    .unwrap_or(true)
                {
                    // Stopped half way: the manifest settles it at the next start.
                    self.leave_session(hash, layout.is_some()).await;
                    let text = format!("{e:#}");
                    self.hold_move(hash, e);
                    self.publish();
                    bail!(text);
                }
                self.moving.lock().remove(hash);
                return Err(e);
            }
        };
        let saved = match copied {
            Ok(_) => {
                let _guard = self.op_lock.lock().await;
                // The commit point: the list has the files in their new folder.
                self.edit_seed(hash, |s| s.put_files(&job.files, &job.to))
            }
            Err(e) => Err(e),
        };
        let after = match saved {
            Ok(after) => after,
            Err(e) => return self.undo_file_move(job, journal, layout, e).await,
        };
        // The folder it came from goes once empty, when nothing of the download is to be in it.
        let multi_file = seed.owns_folder(meta.multi_file);
        let root_too = multi_file
            && after.folder != job.from
            && after.split.as_ref().is_none_or(|s| s.folder != job.from);
        let from = job.from.clone();
        let cleared = tokio::task::spawn_blocking(move || {
            let kept = journal.drop_originals();
            let cleared = if kept.iter().any(|k| k.again) {
                Err(anyhow!("{}", originals_text(&kept)))
            } else {
                journal.clear().map(|()| kept)
            };
            let listed: Vec<(PathBuf, u64)> = rels.into_iter().map(|rel| (rel, 0)).collect();
            if root_too {
                remove_empty_dirs(&from, &listed, true);
            } else {
                let rels: Vec<PathBuf> = listed.into_iter().map(|(rel, _)| rel).collect();
                crate::disk::remove_empty_parents(&from, &rels);
            }
            cleared
        })
        .await
        .context("File move worker stopped")
        .and_then(|r| r);
        let _guard = self.op_lock.lock().await;
        self.moving.lock().remove(hash);
        match cleared {
            Ok(kept) => self.tell_kept(hash, None, &kept),
            Err(e) => {
                // Saved: the files are in their place. The rest is done later, before anything
                // else moves this download's files.
                tracing::warn!(
                    "\"{}\": the end of a move of its files is done later: {e:#}",
                    after.shown_name()
                );
                self.placing
                    .files
                    .leftovers
                    .lock()
                    .insert(hash.to_owned(), (Instant::now() + LEFTOVER_RETRY, 0));
            }
        }
        self.journal_moved(hash, Some(job.files.len()), &job.to);
        tracing::info!(
            "Moved {} finished file(s) of \"{}\" to {}",
            job.files.len(),
            after.shown_name(),
            job.to.display()
        );
        self.back_in_session(hash, &after).await;
        Ok(())
    }

    /// A download out of its session after its files moved is put in it, when there is one:
    /// nothing is attached while files move, so a session that started meanwhile passed it by,
    /// whether it was in the one before or the network was down until then. Not one with an
    /// error or a move to settle: those wait for the user.
    async fn back_in_session(self: &Arc<Self>, hash: &str, seed: &Seed) {
        let session = self.session(Kind::Intake);
        // Asked before: `attach` takes these locks again.
        let waits =
            self.seed_errors.lock().contains_key(hash) || self.held_moves.lock().contains_key(hash);
        if let Some(session) = &session
            && torrent_handle(Some(session), hash).is_none()
            && !waits
        {
            self.attach(session, seed, Vec::new(), false).await;
            if let Err(e) = self.finish_action(Kind::Intake).await {
                tracing::warn!("{e:#}");
            }
        } else {
            self.publish();
        }
    }

    /// Refuses a rename while a saved move of the download's files waits to be ended
    /// (`leftovers`): its manifest names the files by the names they had, and one renamed
    /// meanwhile would make it an unknown file at the next start, the download an interrupted
    /// move. Set aside after a few tries (`settle_leftover`), the manifest no longer stands in
    /// the way: its original stays then, named in the events.
    pub(in crate::engine) fn ensure_no_leftover(&self, hash: &str) -> anyhow::Result<()> {
        if self.placing.files.leftovers.lock().contains_key(hash) {
            return Err(MoveBusy(
                "The original of a moved file is still open in another program. Try again in a \
                 few minutes"
                    .into(),
            )
            .into());
        }
        Ok(())
    }

    /// A download whose last move of single files left its manifest: settled when there is one.
    pub(in crate::engine) fn note_leftover(&self, hash: &str) {
        if journal::path_of(&self.data_dir, hash)
            .try_exists()
            .unwrap_or(true)
        {
            self.placing
                .files
                .leftovers
                .lock()
                .insert(hash.to_owned(), (Instant::now(), 0));
        }
    }

    /// The manifests set aside in an earlier run (`journal::left_records`): tried again at once,
    /// those of a download not in the list any more too (`journal::settle_left`). Call at the
    /// start.
    pub(in crate::engine) fn note_left_records(&self) {
        for (hash, path) in journal::left_records(&self.data_dir) {
            self.placing
                .files
                .left
                .lock()
                .insert(path, (hash, Instant::now()));
        }
        journal::tidy_removed(&self.data_dir);
    }

    /// A download taken off the list (the list without it is saved) while what a move of its
    /// files left waits to go: what is known of it is kept on record (`journal::hand_over`) and
    /// it is tried at once, its originals going by what is on the disk; with its files
    /// (`deletion`), those that are its data the way its files go. What its row said goes with
    /// the row: the events say it again, with what is to be done now. Call with `op_lock` held.
    pub(in crate::engine) fn hand_over_left(
        &self,
        seed: &Seed,
        deletion: Option<&placing::Deletion>,
    ) {
        let hash = seed.info_hash.as_str();
        let removed = Removed {
            name: seed.shown_name().to_owned(),
            files: deletion.is_some(),
            recycle: deletion
                .filter(|d| d.mode == crate::adding::RemoveMode::RecycleBin)
                .map(|d| d.originals.clone())
                .unwrap_or_default(),
        };
        match journal::hand_over(&self.data_dir, hash, &removed) {
            Ok(true) => {}
            Ok(false) => return,
            // Gone with it is only what makes an original go once its copy is deleted.
            Err(e) => tracing::warn!("\"{}\": {e:#}", seed.shown_name()),
        }
        let moves = &self.placing.files;
        let now = Instant::now();
        if journal::path_of(&self.data_dir, hash)
            .try_exists()
            .unwrap_or(true)
        {
            moves.leftovers.lock().entry(hash.to_owned()).or_insert((now, 0)).0 = now;
        }
        for (of, at) in moves.left.lock().values_mut() {
            if of == hash {
                *at = now;
            }
        }
        moves.notes.lock().retain(|_, (of, _)| of != hash);
    }

    /// Ends what a saved move of this download's files left (`journal::settle_saved`): at once
    /// with `now`, else when it is due. Err while something of it is left: no other move of the
    /// download's files may start meanwhile. An original that still cannot go after
    /// `LEFTOVER_TRIES` is told to the user and set aside: the other moves go on.
    pub(in crate::engine) async fn settle_leftover(
        self: &Arc<Self>,
        hash: &str,
        now: bool,
    ) -> anyhow::Result<()> {
        let (due, tries) = match self.placing.files.leftovers.lock().get(hash) {
            None => return Ok(()),
            Some((at, tries)) => (now || Instant::now() >= *at, *tries),
        };
        let busy = || {
            anyhow::Error::new(MoveBusy(
                "The original of a moved file is still open in another program: it goes first"
                    .into(),
            ))
        };
        if !due {
            return Err(busy());
        }
        // One at a time: the worker and the move of the finished download come in the same tick,
        // and a second would find the manifest half gone, or delete the next move's.
        let settling = &self.placing.files.settling;
        if !settling.lock().insert(hash.to_owned()) {
            return Err(busy());
        }
        let _turn = Turn(settling, hash.to_owned());
        let let_go = tries + 1 >= LEFTOVER_TRIES;
        let (sh, id) = (self.clone(), hash.to_owned());
        let settled = tokio::task::spawn_blocking(move || journal::settle_saved(&sh, &id, let_go))
            .await
            .context("File move worker stopped")
            .and_then(|r| r);
        let manifest = journal::path_of(&self.data_dir, hash);
        let retry = (Instant::now() + LEFTOVER_RETRY, tries + 1);
        match settled {
            Ok(Settled {
                kept,
                record: None,
                removed,
            }) => {
                self.placing.files.leftovers.lock().remove(hash);
                self.unnote(&manifest);
                self.tell_kept(hash, removed.as_ref(), &kept);
                Ok(())
            }
            Ok(Settled {
                kept,
                record: Some(record),
                removed,
            }) if record != manifest => {
                // Out of the way of the download's other moves: the originals go when they can.
                self.placing.files.leftovers.lock().remove(hash);
                self.unnote(&manifest);
                self.placing
                    .files
                    .left
                    .lock()
                    .insert(record.clone(), (hash.to_owned(), Instant::now() + LEFT_RETRY));
                if kept.iter().any(|k| k.again) {
                    let text = left_text(&kept, removed.is_some());
                    self.note_left(hash, removed.as_ref(), &record, text);
                } else {
                    // Only the manifest could not go: nothing for the user to do.
                    self.tell_kept(hash, removed.as_ref(), &kept);
                }
                Ok(())
            }
            Ok(Settled { .. }) => {
                self.placing.files.leftovers.lock().insert(hash.to_owned(), retry);
                Err(busy())
            }
            Err(e) => {
                self.placing.files.leftovers.lock().insert(hash.to_owned(), retry);
                if let_go {
                    let removed = self
                        .seed(hash)
                        .is_err()
                        .then(|| journal::removed_of(&self.data_dir, hash));
                    let text = match removed {
                        None => format!(
                            "A move of its files cannot be ended: {e:#}. Its other files move \
                             once that is done; Check again tries at once"
                        ),
                        // Taken off the list: nothing else waits for it.
                        Some(_) => format!("A move of its files cannot be ended: {e:#}"),
                    };
                    self.note_left(hash, removed.as_ref(), &manifest, text);
                }
                Err(e)
            }
        }
    }

    /// Deletes the originals a manifest set aside names, when they can go now
    /// (`journal::settle_left`). What still stays is on the row (`file_move_note`).
    pub(in crate::engine) async fn settle_left(self: &Arc<Self>, path: &Path) {
        let Some((hash, _)) = self.placing.files.left.lock().get(path).cloned() else {
            return;
        };
        let settling = &self.placing.files.settling;
        let key = path.display().to_string();
        if !settling.lock().insert(key.clone()) {
            return;
        }
        let _turn = Turn(settling, key);
        let (sh, record) = (self.clone(), path.to_owned());
        let settled = tokio::task::spawn_blocking(move || journal::settle_left(&sh, &record))
            .await
            .context("File move worker stopped")
            .and_then(|r| r);
        let retry = (hash.clone(), Instant::now() + LEFT_RETRY);
        match settled {
            Ok(Settled {
                kept,
                record: None,
                removed,
            }) => {
                self.placing.files.left.lock().remove(path);
                self.unnote(path);
                self.tell_kept(&hash, removed.as_ref(), &kept);
                tracing::info!("{}: the originals it named are gone", path.display());
            }
            Ok(Settled { kept, removed, .. }) => {
                self.placing.files.left.lock().insert(path.to_owned(), retry);
                let text = left_text(&kept, removed.is_some());
                self.note_left(&hash, removed.as_ref(), path, text);
            }
            Err(e) => {
                tracing::debug!("{}: {e:#}", path.display());
                self.placing.files.left.lock().insert(path.to_owned(), retry);
            }
        }
    }

    /// Checking a download again tries what its moves left at once (`settle_leftover`,
    /// `settle_left`).
    pub(in crate::engine) async fn settle_left_now(self: &Arc<Self>, hash: &str) {
        if let Err(e) = self.settle_leftover(hash, true).await {
            tracing::debug!("{hash}: {e:#}");
        }
        let records: Vec<PathBuf> = self
            .placing
            .files
            .left
            .lock()
            .iter()
            .filter(|(_, (of, _))| of == hash)
            .map(|(path, _)| path.clone())
            .collect();
        for path in records {
            self.settle_left(&path).await;
        }
    }

    /// The download for the events: in the list, or as it was when it was taken off it.
    fn whose(&self, hash: &str, removed: Option<&Removed>) -> Option<Seed> {
        self.seed(hash).ok().or_else(|| {
            let name = &removed?.name;
            (!name.is_empty()).then(|| Seed {
                info_hash: hash.to_owned(),
                name: name.clone(),
                kind: Kind::Intake,
                ..Seed::default()
            })
        })
    }

    /// Tells the user of originals that stay for good (not `Kept::again`), in the events.
    fn tell_kept(&self, hash: &str, removed: Option<&Removed>, kept: &[Kept]) {
        let seed = self.whose(hash, removed);
        for k in kept.iter().filter(|k| !k.again) {
            let text = format!(
                "The original of a moved file stays at {}: {}. Delete it if you do not need it",
                k.path.display(),
                k.why
            );
            tracing::warn!("\"{}\": {text}", seed.as_ref().map_or("", |s| s.shown_name()));
            self.event(EventKind::TorrentError, seed.as_ref(), &text);
        }
    }

    /// Puts what a manifest left on its download's row (`file_move_note`); in the events too
    /// the first time.
    fn note_left(&self, hash: &str, removed: Option<&Removed>, record: &Path, text: String) {
        let first = self
            .placing
            .files
            .notes
            .lock()
            .insert(record.to_owned(), (hash.to_owned(), text.clone()))
            .is_none();
        if first {
            let seed = self.whose(hash, removed);
            tracing::warn!("\"{}\": {text}", seed.as_ref().map_or("", |s| s.shown_name()));
            self.event(EventKind::TorrentError, seed.as_ref(), &text);
        }
        self.publish();
    }

    fn unnote(&self, record: &Path) {
        if self.placing.files.notes.lock().remove(record).is_some() {
            self.publish();
        }
    }

    /// What the row of the download says of what its moves left (`TorrentRow::note`).
    pub(in crate::engine) fn file_move_note(&self, hash: &str) -> Option<String> {
        let notes = self.placing.files.notes.lock();
        let mut texts: Vec<&str> = notes
            .values()
            .filter(|(of, _)| of == hash)
            .map(|(_, text)| text.as_str())
            .collect();
        texts.sort_unstable();
        (!texts.is_empty()).then(|| texts.join(". "))
    }

    /// Takes a download whose move cannot be settled out of its session, its saved pieces
    /// kept; its layout goes too. Call with `op_lock` held.
    pub(in crate::engine) async fn leave_session(&self, hash: &str, live: bool) {
        let session = self.session(Kind::Intake);
        if live
            && let Some(session) = &session
            && let Some(handle) = torrent_handle(Some(session), hash)
            && let Err(e) = session
                .forget_keep_fastresume(TorrentIdOrHash::Hash(handle.info_hash()))
                .await
        {
            tracing::warn!("{e:#}");
        }
        self.telemetry.lock().observed.remove(hash);
        self.layouts.lock().remove(hash);
    }

    /// The files go back where the list has them, through the layout that reads them: the
    /// download keeps running. Only one that cannot be put back leaves its session.
    async fn undo_file_move(
        self: &Arc<Self>,
        job: &FileMove,
        journal: Journal,
        layout: Option<Arc<crate::disk::DiskLayout>>,
        error: anyhow::Error,
    ) -> anyhow::Result<()> {
        let hash = job.hash.as_str();
        let name = self
            .seed(hash)
            .map(|s| s.shown_name().to_owned())
            .unwrap_or_default();
        let live = layout.clone();
        let undone = tokio::task::spawn_blocking(move || {
            journal.undo_live(live.as_deref(), &name)?;
            journal.clear()
        })
        .await
        .context("File recovery worker stopped")
        .and_then(|r| r);
        let _guard = self.op_lock.lock().await;
        let error = match undone {
            Ok(()) => error,
            Err(back) => {
                let error = error.context(format!("The files could not be put back ({back:#})"));
                if journal::path_of(&self.data_dir, hash)
                    .try_exists()
                    .unwrap_or(true)
                {
                    // Nothing may touch either folder until the user decides.
                    self.leave_session(hash, layout.is_some()).await;
                    let text = format!("{error:#}");
                    self.hold_move(hash, error);
                    self.publish();
                    bail!(text);
                }
                // No manifest is left: the files are where the list has them.
                error
            }
        };
        self.moving.lock().remove(hash);
        if let Ok(seed) = self.seed(hash) {
            self.back_in_session(hash, &seed).await;
        }
        Err(error)
    }
}

/// The files kept in the download's old folder, to follow it into `home`: when each is complete
/// by its own name. One written again after a check stays where the list has it until it is
/// complete; the download waits for it. Out of its session nothing writes them, and they go by
/// the name they have.
fn follow(
    seed: &Seed,
    split: &crate::store::Split,
    home: PathBuf,
    stats: Option<&librqbit::TorrentStats>,
    layout: Option<&crate::disk::DiskLayout>,
) -> Option<FileMove> {
    let ready = match (stats, layout) {
        (Some(stats), Some(layout)) => {
            let complete: BTreeSet<usize> = layout
                .complete_elsewhere(&stats.file_progress, &home)
                .into_iter()
                .filter(|(_, folder)| *folder == split.folder)
                .map(|(index, _)| index)
                .collect();
            split.files.iter().all(|i| complete.contains(i))
        }
        (Some(_), None) => false,
        (None, _) => true,
    };
    ready.then(|| FileMove {
        hash: seed.info_hash.clone(),
        files: split.files.clone(),
        from: split.folder.clone(),
        to: home,
    })
}

/// The originals that stay, with why.
fn originals_text(kept: &[Kept]) -> String {
    let each: Vec<String> = kept
        .iter()
        .map(|k| {
            format!(
                "The original of a moved file stays at {}: {}",
                k.path.display(),
                k.why
            )
        })
        .collect();
    each.join(". ")
}

/// What the row says of originals that stay after a few tries, and the way out; of a download
/// taken off the list (`removed`), in the events only, with no download to check again.
fn left_text(kept: &[Kept], removed: bool) -> String {
    let again = if removed { "" } else { "; Check again tries at once" };
    format!(
        "{}. Close the program that holds it, or delete it yourself{again}",
        originals_text(kept)
    )
}
