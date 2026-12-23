//! A check of chosen files of a torrent, and of no others (issue #42): it reads the pieces that
//! touch them, and only those change, in the list of pieces the torrent has. Everything else stays
//! as it was, checked or not.
//!
//! There is one job per torrent. It waits for its place in the line of checks, before everything
//! else that waits (`check_queue.rs`), and then reads piece after piece with handles that can only
//! read (`read.rs`), while the torrent does whatever it does: runs, stands paused, was not checked
//! yet, belongs to Air. Each piece is asked for first and settled after
//! (`ManagedTorrent::ask_piece`), so no piece is read while it is written; a torrent whose own
//! check has not begun has no pieces to ask, its saved ones change instead
//! (`Session::note_checked_pieces`).
//!
//! More files asked for meanwhile join the job. A full check takes over. A pause by hand ends it,
//! as it ends any check, and so does whatever moves, renames or deletes the files: it waits until
//! they are closed ([`Shared::end_file_check`]). What was read by then stays.

use std::collections::{BTreeMap, BTreeSet};

use librqbit::TorrentLayout;

use super::{moves::journal::Stamp, *};
use crate::{
    file_found::{FileFound, FileVerdict, FilesCheckRow, FilesChecked},
    status::{CheckingFile, FileCheck},
};
use read::{Reader, Step};
use work::Work;

mod cut;
mod read;
mod work;

/// What `Shared` holds of the checks of chosen files.
#[derive(Default)]
pub(super) struct FileChecks {
    /// By torrent: the one waiting or under way.
    jobs: Mutex<HashMap<String, Arc<Job>>>,
    /// By torrent and file: what was found in this run, until something changes.
    found: Mutex<HashMap<String, BTreeMap<usize, Kept>>>,
    asked: std::sync::atomic::AtomicU64,
}

/// What was found of a file, and by what it is told that it is still so.
#[derive(Clone)]
struct Kept {
    found: FileFound,
    /// How much of it the torrent had right after: None when the torrent did not know.
    known: Option<u64>,
    /// The very file that was read. None: it changed while it was read.
    stamp: Option<Stamp>,
}

/// One check of chosen files.
pub(super) struct Job {
    hash: String,
    kind: Kind,
    /// The one asked for first goes first.
    number: u64,
    work: Mutex<Work>,
    /// Its turn came (`start_file_checks`), and it reads.
    reading: AtomicBool,
    turn: tokio::sync::Notify,
    /// The extra bytes after the end of a file that turns out good are cut off (Web API).
    cut: AtomicBool,
    /// Why it is to end before it is done.
    end: Mutex<Option<FilesCheckEnd>>,
    stop: CancellationToken,
    /// Somebody who holds `op_lock` waits for the end: nothing more is saved.
    hurry: CancellationToken,
    /// Its files are closed, and it changes nothing any more.
    closed: CancellationToken,
    /// What it told, once it is over.
    told: Mutex<Option<Result<FilesChecked, String>>>,
    over: CancellationToken,
}

impl Job {
    fn end_with(&self, end: FilesCheckEnd) {
        self.end.lock().get_or_insert(end);
        self.stop.cancel();
    }

    async fn result(&self) -> anyhow::Result<FilesChecked> {
        self.over.cancelled().await;
        let told = self.told.lock().clone();
        told.unwrap_or_else(|| Err("The check was stopped".into())).map_err(|e| anyhow!(e))
    }

    fn row(&self) -> FilesCheckRow {
        let work = self.work.lock();
        let reading = self.reading.load(Ordering::Acquire);
        FilesCheckRow {
            files: u32::try_from(work.files.len()).unwrap_or(u32::MAX),
            bytes: work.total,
            fraction: reading.then(|| work.fraction()),
            file: if reading { work.reading_now() } else { None },
        }
    }
}

/// What the file list shows of the checks of chosen files.
pub(super) struct Rows {
    job: Option<Arc<Job>>,
    found: BTreeMap<usize, Kept>,
}

impl Rows {
    /// Where the check is with this file; None when nobody asked for it, or it is read.
    pub(super) fn check(&self, file: usize) -> Option<FileCheck> {
        let job = self.job.as_ref()?;
        let work = job.work.lock();
        if !work.waits(file) {
            return None;
        }
        let now = work.reading_now().filter(|_| job.reading.load(Ordering::Acquire));
        Some(match now.filter(|now: &CheckingFile| now.index == file) {
            Some(now) => FileCheck::Reading { checked: Some(now.checked) },
            None => FileCheck::Waiting,
        })
    }

    /// What was found of it, unless something changed since: `known` is what the torrent has of it
    /// now, when it can tell.
    pub(super) fn found(&self, file: usize, known: Option<u64>) -> Option<FileFound> {
        let kept = self.found.get(&file)?;
        let same = match (kept.known, known) {
            (Some(then), Some(now)) => then == now,
            // It went through its own check since.
            (None, Some(now)) => now == kept.found.good,
            (_, None) => true,
        };
        same.then(|| kept.found.clone())
    }
}

impl FileChecks {
    pub(super) fn is_on(&self, hash: &str) -> bool {
        self.jobs.lock().contains_key(hash)
    }

    pub(super) fn is_reading(&self, hash: &str) -> bool {
        self.jobs.lock().get(hash).is_some_and(|j| j.reading.load(Ordering::Acquire))
    }

    /// How many read now.
    pub(super) fn reading(&self) -> usize {
        self.jobs.lock().values().filter(|j| j.reading.load(Ordering::Acquire)).count()
    }

    pub(super) fn row(&self, hash: &str) -> Option<FilesCheckRow> {
        self.jobs.lock().get(hash).map(|job| job.row())
    }

    pub(super) fn rows(&self, hash: &str) -> Rows {
        Rows {
            job: self.jobs.lock().get(hash).cloned(),
            found: self.found.lock().get(hash).cloned().unwrap_or_default(),
        }
    }

    /// What was found of the files of this torrent says nothing any more.
    pub(super) fn forget(&self, hash: &str) {
        self.found.lock().remove(hash);
    }

    /// Asks the check of this torrent to stop, if there is one. What it has read stays.
    pub(super) fn stop(&self, hash: &str) {
        if let Some(job) = self.jobs.lock().get(hash) {
            job.end_with(FilesCheckEnd::Stopped);
        }
    }

    /// The files whose check found something wrong that their size does not tell, for "Mark as
    /// complete": how much of each is whole.
    pub(super) fn damaged(&self, hash: &str) -> BTreeMap<usize, FileFound> {
        let found = self.found.lock();
        let bad = |k: &Kept| matches!(k.found.verdict(), FileVerdict::Damaged | FileVerdict::Part);
        let of = found.get(hash).into_iter().flatten();
        of.filter(|(_, k)| bad(k)).map(|(i, k)| (*i, k.found.clone())).collect()
    }
}

/// What came of asking.
enum Asked {
    /// It waits for its turn, or reads.
    Job(Arc<Job>),
    /// Every file is being read now anyway.
    AllChecked,
}

impl Engine {
    /// Checks these files of a torrent, by index, and no others: reads the pieces that touch them.
    /// Its place in the line of checks is ahead of those nobody asked for. Ready when they are
    /// read, or the check was stopped. Files asked for while another check of chosen files of the
    /// torrent waits or runs join it, and the answer is of all of them.
    pub fn check_files(&self, hash: &str, files: Vec<usize>) -> Answer<FilesChecked> {
        let hash = hash.to_owned();
        self.run(|sh| async move {
            match sh.ask_file_check(&hash, files, false).await? {
                Asked::Job(job) => job.result().await,
                Asked::AllChecked => Ok(FilesChecked {
                    end: FilesCheckEnd::AllChecked,
                    ..Default::default()
                }),
            }
        })
    }

    /// `check_files` that is ready as soon as the check has its place in the line. `cut_extra`:
    /// a file that turns out good and longer than the torrent says loses the bytes after its end.
    pub fn start_file_check(&self, hash: &str, files: Vec<usize>, cut_extra: bool) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.ask_file_check(&hash, files, cut_extra).await.map(drop) })
    }

    /// Stops the check of chosen files of a torrent; false when there is none. What it has read
    /// by then stays.
    pub fn stop_file_check(&self, hash: &str) -> bool {
        let on = self.shared.file_checks.is_on(hash);
        self.shared.file_checks.stop(hash);
        on
    }
}

impl Shared {
    async fn ask_file_check(
        self: &Arc<Self>,
        hash: &str,
        files: Vec<usize>,
        cut_extra: bool,
    ) -> anyhow::Result<Asked> {
        let _guard = self.lock_open().await?;
        let seed = self.seed(hash)?;
        ensure!(
            !cut_extra || seed.kind == Kind::Intake,
            "Air seeds your own files and never changes one"
        );
        let meta = self.metainfo(hash)?;
        let files: BTreeSet<usize> = files.into_iter().collect();
        ensure!(!files.is_empty(), "Choose the files to check");
        for index in &files {
            ensure!(
                meta.files.iter().any(|f| f.index == *index),
                "There is no file {index} in this torrent"
            );
        }
        self.ensure_not_moving(hash)?;
        self.ensure_drop_over(hash)?;
        let session = self.require_session(seed.kind)?;
        if let Some(handle) = torrent_handle(Some(&session), hash)
            && let Some(check) = handle.stats().check
            && handle.is_checking()
            && check.phase == librqbit::CheckPhase::Full
        {
            return Ok(Asked::AllChecked);
        }
        let there = self.file_checks.jobs.lock().get(hash).cloned();
        let job = match there.filter(|j| !j.stop.is_cancelled() && j.work.lock().join(&files)) {
            Some(job) => job,
            None => {
                // One that was just stopped, or is over, closes its files first.
                self.end_file_check(hash, FilesCheckEnd::Stopped).await;
                let of = seed.clone();
                let layout = tokio::task::spawn_blocking(move || {
                    let (bytes, _) = read_seed_metainfo(&of)?;
                    TorrentLayout::of(bytes, of.name_rules())
                })
                .await
                .context("Could not read the .torrent file")??;
                let mut work = Work::new(layout, &meta);
                work.add(&files);
                let job = Arc::new(Job {
                    hash: hash.to_owned(),
                    kind: seed.kind,
                    number: self.file_checks.asked.fetch_add(1, Ordering::Relaxed),
                    work: Mutex::new(work),
                    reading: AtomicBool::new(false),
                    turn: tokio::sync::Notify::new(),
                    cut: AtomicBool::new(false),
                    end: Mutex::new(None),
                    stop: self.shutdown.child_token(),
                    hurry: self.shutdown.child_token(),
                    closed: CancellationToken::new(),
                    told: Mutex::new(None),
                    over: CancellationToken::new(),
                });
                self.file_checks.jobs.lock().insert(hash.to_owned(), job.clone());
                tokio::spawn(self.clone().run_file_check(job.clone()));
                job
            }
        };
        if cut_extra {
            job.cut.store(true, Ordering::Release);
        }
        if let Some(found) = self.file_checks.found.lock().get_mut(hash) {
            found.retain(|index, _| !files.contains(index));
        }
        // It may have its turn at once.
        self.finish_action(seed.kind).await?;
        Ok(Asked::Job(job))
    }

    /// Gives the free places in the line of checks (`free` of them) to the checks of chosen files
    /// of `kind`'s torrents that wait, the first asked for first. How many it gave.
    pub(super) fn start_file_checks(
        &self,
        kind: Kind,
        session: &Arc<Session>,
        free: usize,
    ) -> usize {
        let mut waiting: Vec<Arc<Job>> = (self.file_checks.jobs.lock().values())
            .filter(|j| j.kind == kind && !j.reading.load(Ordering::Acquire))
            .filter(|j| !j.stop.is_cancelled())
            .cloned()
            .collect();
        waiting.sort_by_key(|j| j.number);
        let mut started = 0;
        for job in waiting {
            if started >= free {
                break;
            }
            // Not in its session yet, or in its own check: a check under way is never cut off.
            let Some(handle) = torrent_handle(Some(session), &job.hash) else { continue };
            if handle.is_checking() || handle.looks_for_missing() {
                continue;
            }
            // Its own check reads nothing, and begins in this very look: it runs first.
            if handle.trusts_saved_pieces()
                && self.seed(&job.hash).is_ok_and(|seed| !seed.paused)
                && !self.seed_errors.lock().contains_key(&job.hash)
            {
                continue;
            }
            if handle.rest_of_check().is_some_and(|rest| rest.checking) {
                // The check of the rest (issue #32) goes on from where it is, after this one.
                handle.rest_stands_aside();
                continue;
            }
            if self.moving.lock().contains_key(&job.hash) {
                continue;
            }
            job.reading.store(true, Ordering::Release);
            job.turn.notify_one();
            started += 1;
        }
        started
    }

    /// Ends the check of chosen files of this torrent, if there is one, and waits until its files
    /// are closed: something is about to happen to them. Call it with `op_lock` held; the check
    /// does not wait for that lock then.
    pub(super) async fn end_file_check(&self, hash: &str, end: FilesCheckEnd) {
        let job = self.file_checks.jobs.lock().get(hash).cloned();
        if let Some(job) = job {
            job.end_with(end);
            job.hurry.cancel();
            job.closed.cancelled().await;
            let mut jobs = self.file_checks.jobs.lock();
            if jobs.get(hash).is_some_and(|now| Arc::ptr_eq(now, &job)) {
                jobs.remove(hash);
            }
        }
    }

    async fn run_file_check(self: Arc<Self>, job: Arc<Job>) {
        let read = self.read_files(&job).await;
        let hash = job.hash.as_str();
        // The torrent goes on as before, whatever was read of it.
        let seed = self.seed(hash);
        if let Ok(seed) = &seed
            && let Some(handle) = torrent_handle(self.session(seed.kind).as_ref(), hash)
        {
            let (lost, gained) = job.work.lock().changed();
            handle.files_checked(lost, gained);
        }
        job.reading.store(false, Ordering::Release);
        job.closed.cancel();
        {
            let mut jobs = self.file_checks.jobs.lock();
            if jobs.get(hash).is_some_and(|now| Arc::ptr_eq(now, &job)) {
                jobs.remove(hash);
            }
        }
        let mut told = match read {
            Ok(()) => {
                let end = match *job.end.lock() {
                    Some(end) => end,
                    None if job.stop.is_cancelled() => FilesCheckEnd::Stopped,
                    None => FilesCheckEnd::Done,
                };
                let only = seed.as_ref().ok().and_then(|s| s.only_files.clone());
                let mut told = job.work.lock().told(end, only.as_deref());
                if job.kind == Kind::Air {
                    // It downloads nothing: a damaged file stops it.
                    told.again = 0;
                }
                Ok(told)
            }
            Err(e) => Err(format!("{e:#}")),
        };
        if let Ok(checked) = &mut told
            && checked.end == FilesCheckEnd::Done
        {
            if let Ok(seed) = &seed {
                self.event(EventKind::CheckDone, Some(seed), &event_text(checked));
            }
            if job.cut.load(Ordering::Acquire) {
                let longer: Vec<usize> = (checked.files.iter())
                    .filter(|(_, f)| matches!(f.verdict(), FileVerdict::Longer { .. }))
                    .map(|(index, _)| *index)
                    .collect();
                if !longer.is_empty() {
                    match self.cut_extra(hash, longer).await {
                        Ok(done) => checked.cut = done.cut.iter().map(|(_, bytes)| bytes).sum(),
                        Err(e) => tracing::warn!("Could not cut the extra bytes: {e:#}"),
                    }
                }
            }
        }
        if let Err(e) = &told {
            tracing::warn!("The check of chosen files of {hash} stopped: {e}");
        }
        *job.told.lock() = Some(told);
        job.over.cancel();
        // The next in the line does not wait for the tick; the list shows what was found.
        if let Ok(seed) = seed
            && !self.shutdown.is_cancelled()
        {
            let _guard = self.op_lock.lock().await;
            if let Err(e) = self.finish_action(seed.kind).await {
                tracing::warn!("{e:#}");
            }
        }
    }

    /// Reads until everything asked for is read, or the job is to end.
    async fn read_files(self: &Arc<Self>, job: &Arc<Job>) -> anyhow::Result<()> {
        loop {
            if !job.reading.load(Ordering::Acquire) {
                tokio::select! {
                    biased;
                    _ = job.stop.cancelled() => return Ok(()),
                    _ = job.turn.notified() => {}
                }
            }
            let result = self.read_while_it_has_its_turn(job).await;
            // Read, and not in any list yet: of a torrent whose own check has not begun.
            let saved = self.save_read(job).await;
            let over = result?;
            saved?;
            if over && (job.stop.is_cancelled() || job.work.lock().is_over()) {
                return Ok(());
            }
            if over {
                // More files were asked for in the last moment.
                continue;
            }
            // Its torrent left its session, or its own check began: it waits again.
            job.reading.store(false, Ordering::Release);
        }
    }

    /// False: it has to wait for another turn.
    async fn read_while_it_has_its_turn(self: &Arc<Self>, job: &Arc<Job>) -> anyhow::Result<bool> {
        let mut reader: Option<Arc<Reader>> = None;
        let mut saved = Instant::now();
        // The run of the torrent whose missing pieces are held back for this.
        let mut held = None;
        loop {
            #[cfg(test)]
            tests::wait_at_gate(&job.hash, &job.stop).await;
            if job.stop.is_cancelled() {
                return Ok(true);
            }
            let reopen = job.work.lock().take_new_files();
            if reader.is_none() || reopen {
                let seed = self.seed(&job.hash)?;
                let wanted = job.work.lock().files_to_open();
                let open = tokio::task::spawn_blocking(move || Reader::open(&seed, wanted));
                reader = Some(Arc::new(open.await.context("Could not open the files")??));
            }
            let reader = reader.clone().context("bug: no reader")?;
            let Some(handle) = torrent_handle(self.session(job.kind).as_ref(), &job.hash) else {
                return Ok(false);
            };
            let run = handle.live().map(|live| Arc::as_ptr(&live) as usize);
            if reopen || held != Some(run) {
                held = Some(run);
                let mut work = job.work.lock();
                work.opened(&reader);
                // Nobody writes over what is about to be read.
                handle.hold_for_check(work.todo());
            }
            let (sh, of) = (self.clone(), job.clone());
            let step = tokio::task::spawn_blocking(move || sh.read_some(&of, &reader, &handle));
            match step.await.context("The files could not be read")?? {
                Step::More => {}
                Step::Done => return Ok(true),
                Step::NotNow => return Ok(false),
            }
            if saved.elapsed() > Duration::from_secs(30) {
                self.save_read(job).await?;
                saved = Instant::now();
            }
        }
    }

    /// Puts the pieces read of a torrent whose own check has not begun into its saved ones. While
    /// somebody who holds `op_lock` waits for the end of the job, they are let go of: the old state
    /// stays.
    async fn save_read(&self, job: &Job) -> anyhow::Result<()> {
        if !job.work.lock().has_unsaved() {
            return Ok(());
        }
        let _guard = tokio::select! {
            biased;
            _ = job.hurry.cancelled() => return Ok(()),
            guard = self.op_lock.lock() => guard,
        };
        let session = self.require_session(job.kind)?;
        let Some(handle) = torrent_handle(Some(&session), &job.hash) else { return Ok(()) };
        let waits = handle.with_state(|s| matches!(s, ManagedTorrentState::Initializing(_)));
        if !waits || handle.is_checking() {
            return Ok(());
        }
        let (pieces, read) = job.work.lock().take_unsaved();
        // Air's pieces are only noted where they were noted before.
        let anew = job.kind == Kind::Intake;
        session
            .note_checked_pieces(handle.info_hash(), pieces, &read, anew)
            .await
            .context("Could not save what was checked")
    }
}

/// The journal's words. The window translates them link by link at ": ".
fn event_text(checked: &FilesChecked) -> String {
    let (good, all) = (checked.good(), checked.files.len());
    let whole = format!("Chosen files checked: {all}, whole: {good}");
    match checked.again {
        0 => whole,
        again => {
            format!("{whole}, damaged and downloaded again: {}", crate::disk::size_text(again))
        }
    }
}

#[cfg(test)]
#[path = "file_check_tests.rs"]
pub(in crate::engine) mod tests;
