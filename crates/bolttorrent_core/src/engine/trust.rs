//! Pieces taken on trust (issues #21 and #29). A download whose saved bitfield fits its files
//! (their sizes, its length) starts from it without reading them, and every piece of it is hashed
//! before its first byte goes to a peer or a stream (`librqbit`'s upload gate). A piece that fails
//! is not sent: its bit goes, the journal says so, and the download is checked again in full.
//!
//! Issue #29: "Mark as complete" gives a download already in the list a bitfield made by hand
//! from the sizes of its files, asked for and confirmed by the user. It is taken the same way and
//! never plainly: equal sizes prove nothing of the bytes.

use super::{
    look::{self, Look},
    *,
};
use librqbit::UploadCheckFailure;

/// The journal's words for a piece that failed before upload. No ": " in them: the window
/// translates them link by link at ": ".
pub(super) fn upload_failure_text(failure: &UploadCheckFailure) -> String {
    let mut files = failure
        .files
        .iter()
        .take(3)
        .map(|f| f.replace(": ", " - "))
        .collect::<Vec<_>>()
        .join(", ");
    if failure.files.len() > 3 {
        files.push_str(&format!(" and {} more", failure.files.len() - 3));
    }
    let piece = failure.piece;
    match &failure.unreadable {
        None => format!(
            "Piece {piece} in {files} did not match its hash before upload. Nothing of it was sent. All files are checked again"
        ),
        Some(why) => format!(
            "Piece {piece} in {files} could not be read before upload ({}). Nothing of it was sent. All files are checked again",
            sanitize(why).replace(": ", " - ")
        ),
    }
}

/// One file of a download as "Mark as complete" sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompleteFile {
    /// Its index in the torrent.
    pub index: usize,
    /// Its path in the torrent, its parts joined with `/`.
    pub path: String,
    /// Its length in the torrent.
    pub expected: u64,
    /// One of the files the download fetches.
    pub chosen: bool,
    /// Where it is on disk (the name with the ending of unfinished files first); None when it is
    /// not there.
    pub on_disk: Option<PathBuf>,
    /// Its length there.
    pub found: Option<u64>,
    /// Both its own name and the one of an unfinished file (`on_disk`) are there: which one holds
    /// its data is not known, so the download cannot be marked complete.
    pub both_names: bool,
    /// Why its length could not be read.
    pub unreadable: Option<String>,
    /// Its size fits, and a check of it (issue #42) found only so many bytes whole.
    pub damaged: Option<u64>,
}

impl CompleteFile {
    /// The ending of unfinished files it has on disk (`.!qB` or another chosen one), if any.
    pub fn ending(&self) -> Option<&str> {
        let own = self.path.rsplit('/').next()?;
        let there = self.on_disk.as_ref()?.file_name()?.to_str()?;
        there.strip_prefix(own).filter(|e| !e.is_empty())
    }

    /// Its length on disk is the one in the torrent (an empty file may be missing).
    pub fn fits(&self) -> bool {
        !self.both_names
            && self.unreadable.is_none()
            && self.damaged.is_none()
            && match self.found {
                Some(length) => length == self.expected,
                None => self.expected == 0,
            }
    }
}

/// What marking a download complete would claim, and what stands in its way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompleteReport {
    pub hash: String,
    pub name: String,
    /// Every file of the torrent (padding files left out), in its order.
    pub files: Vec<CompleteFile>,
    /// The size of the chosen files.
    pub chosen_bytes: u64,
    /// Of them, the bytes of the files that have their full size on disk: what is claimed.
    pub claimed_bytes: u64,
    /// Why it cannot be marked complete; empty when it can.
    pub refused: Vec<String>,
}

impl CompleteReport {
    pub fn can_mark(&self) -> bool {
        self.refused.is_empty()
    }

    /// The chosen files whose size does not fit: their pieces are not claimed, they download.
    pub fn mismatched(&self) -> impl Iterator<Item = &CompleteFile> {
        self.files.iter().filter(|f| f.chosen && !f.fits())
    }

    fn refusal(seed: &Seed, why: String) -> Self {
        Self {
            hash: seed.info_hash.clone(),
            name: seed.shown_name().to_owned(),
            files: Vec::new(),
            chosen_bytes: 0,
            claimed_bytes: 0,
            refused: vec![why],
        }
    }
}

/// The report of one download from its files on disk. Reads only their names and sizes. Blocks.
fn report_of(seed: &Seed) -> anyhow::Result<CompleteReport> {
    let (_, meta) = read_seed_metainfo(seed)?;
    let mut look = Look::default();
    look.plan(&seed.folder, &meta);
    if let Some(split) = &seed.split {
        look.plan(&split.folder, &paths::only_files(&meta, &split.files));
    }
    let home = look.files(&seed.folder, &meta)?;
    let apart = match &seed.split {
        Some(split) => look.files(&split.folder, &paths::only_files(&meta, &split.files))?,
        None => Vec::new(),
    };
    // Each file where it is (`Seed::file_folder`), as `attach::look_at` finds it.
    let kept_apart = |index: usize| seed.split.as_ref().is_some_and(|s| s.files.contains(&index));
    let mut where_now: HashMap<usize, &look::Placed> = home
        .iter()
        .filter(|p| !kept_apart(p.index))
        .map(|p| (p.index, p))
        .collect();
    where_now.extend(apart.iter().map(|p| (p.index, p)));
    let mut report = CompleteReport {
        hash: seed.info_hash.clone(),
        name: seed.shown_name().to_owned(),
        files: Vec::with_capacity(meta.files.len()),
        chosen_bytes: 0,
        claimed_bytes: 0,
        refused: Vec::new(),
    };
    for file in &meta.files {
        let placed = where_now.get(&file.index);
        // Left out, its parts in a folder of their own (issue #55).
        let part = seed.part_of(file.index);
        let on_disk = match &part {
            Some((path, _)) => path.is_file().then(|| path.clone()),
            None => placed.and_then(|p| p.on_disk()),
        };
        let (found, unreadable) = match &on_disk {
            Some(path) => match librqbit::storage::regular_file_length(path) {
                // Deleted (issue #34), and all that is kept of it is there: the pieces its
                // neighbours share with it can be claimed.
                Ok(Some(there)) if let Some((_, ends)) = &part => {
                    (Some(ends.whole_length(file.length, there)), None)
                }
                Ok(Some(there)) if let Some(gone) = meta.deleted.get(&file.index) => {
                    (Some(gone.kept.whole_length(file.length, there)), None)
                }
                Ok(found) => (found, None),
                Err(e) => (None, Some(format!("{e:#}"))),
            },
            None => (None, None),
        };
        let entry = CompleteFile {
            index: file.index,
            path: meta.own_path(file).join("/"),
            expected: file.length,
            chosen: seed
                .only_files
                .as_ref()
                .is_none_or(|chosen| chosen.contains(&file.index)),
            on_disk,
            found,
            both_names: part.is_none() && placed.is_some_and(|p| p.twice()),
            unreadable,
            damaged: None,
        };
        if entry.chosen {
            report.chosen_bytes += entry.expected;
            if entry.fits() {
                report.claimed_bytes += entry.expected;
            }
        }
        report.files.push(entry);
    }
    for file in report.files.iter().filter(|f| f.both_names) {
        report.refused.push(format!(
            "{} is there under its own name and with {} too",
            file.path,
            file.ending().unwrap_or(crate::disk::INCOMPLETE_EXT)
        ));
    }
    // Every chosen file whole, as the reporter of #29 asked: one that is not stops it, named.
    for file in report.files.iter().filter(|f| f.chosen && !f.both_names) {
        let why = match (&file.unreadable, file.found) {
            (Some(why), _) => format!("The size of {} could not be read ({why})", file.path),
            (None, None) if file.expected > 0 => format!("{} is missing", file.path),
            (None, Some(found)) if found != file.expected => format!(
                "{} has {found} bytes, not {}",
                file.path, file.expected
            ),
            _ => continue,
        };
        report.refused.push(why);
    }
    if report.refused.is_empty() && report.claimed_bytes == 0 {
        report
            .refused
            .push("None of the chosen files has data to seed".to_owned());
    }
    Ok(report)
}

impl Engine {
    /// Issue #29: what "Mark as complete" would claim for each of these downloads, from the names
    /// and sizes of their files. Changes nothing.
    pub fn completion_report(&self, hashes: Vec<String>) -> Answer<Vec<CompleteReport>> {
        self.run(|sh| async move {
            let mut reports = Vec::with_capacity(hashes.len());
            for hash in hashes {
                reports.push(sh.completion_report(&hash).await?);
            }
            Ok(reports)
        })
    }

    /// Issue #29: takes the files of these downloads as complete when every chosen file is there
    /// with its size, without reading them; each piece is hashed before it is uploaded, and one that fails sends the
    /// download to a full check. `confirmed`: the user was shown the report and agreed. All or
    /// nothing: when one of them cannot be marked, none is.
    pub fn mark_complete(&self, hashes: Vec<String>, confirmed: bool) -> Answer<Batch> {
        self.run(|sh| async move { sh.mark_complete(hashes, confirmed).await })
    }
}

impl Shared {
    async fn completion_report(&self, hash: &str) -> anyhow::Result<CompleteReport> {
        let seed = self.seed(hash)?;
        if seed.kind != Kind::Intake {
            return Ok(CompleteReport::refusal(
                &seed,
                "Only downloads can be marked complete".to_owned(),
            ));
        }
        if self.moving.lock().contains_key(hash) {
            return Ok(CompleteReport::refusal(
                &seed,
                "Its files are being moved".to_owned(),
            ));
        }
        if self.session(seed.kind).is_none() {
            return Ok(CompleteReport::refusal(
                &seed,
                network_unavailable(seed.kind).to_owned(),
            ));
        }
        let look = seed.clone();
        let report = tokio::task::spawn_blocking(move || report_of(&look))
            .await
            .context("Could not look at the files of the torrent")?;
        let mut report = match report {
            Ok(report) => report,
            Err(e) => return Ok(CompleteReport::refusal(&seed, format!("{e:#}"))),
        };
        // Issue #42: a check of these very files found them damaged. Their size proves nothing then.
        let damaged = self.file_checks.damaged(hash);
        for file in report.files.iter_mut().filter(|f| f.chosen && f.fits()) {
            if let Some(found) = damaged.get(&file.index).filter(|d| d.on_disk == file.found) {
                file.damaged = Some(found.good);
                report.claimed_bytes -= file.expected;
                report.refused.push(format!(
                    "Of {} only {} bytes of {} are whole",
                    file.path, found.good, file.expected
                ));
            }
        }
        Ok(report)
    }

    async fn mark_complete(&self, hashes: Vec<String>, confirmed: bool) -> anyhow::Result<Batch> {
        ensure!(
            confirmed,
            "Marking a torrent complete needs a confirmation. Its files are not read; each piece is checked before it is uploaded"
        );
        let _guard = self.my_turn().await;
        ensure!(!self.shutdown.is_cancelled(), "Engine stopped");
        let mut batch = Batch::default();
        let mut reports = Vec::with_capacity(hashes.len());
        for hash in &hashes {
            match self.completion_report(hash).await {
                Ok(report) => reports.push(report),
                Err(e) => batch.fail(hash, &e),
            }
        }
        let refused: Vec<(String, String)> = reports
            .iter()
            .filter(|r| !r.can_mark())
            .map(|r| (r.hash.clone(), r.refused.join(". ")))
            .collect();
        if !batch.failed.is_empty() || !refused.is_empty() {
            // All or nothing: the others stay as they are, and say why.
            batch.failed.extend(refused);
            for report in &reports {
                if report.can_mark() {
                    batch.failed.push((
                        report.hash.clone(),
                        "Not changed, another of the torrents cannot be marked complete".to_owned(),
                    ));
                }
            }
            return Ok(batch);
        }
        for report in &reports {
            match self.mark_one(report).await {
                Ok(()) => batch.done.push(report.hash.clone()),
                Err(e) => batch.fail(&report.hash, &e),
            }
        }
        let sessions = self.view.lock().sessions.clone();
        self.settle(&sessions).await;
        self.save().await?;
        Ok(batch)
    }

    /// Gives one download the bitfield of `report` and puts it into its session anew. Call with
    /// `op_lock` held. When it fails after the download left its session, its old bitfield is put
    /// back and it goes in again as it was.
    async fn mark_one(&self, report: &CompleteReport) -> anyhow::Result<()> {
        let hash = report.hash.as_str();
        let seed = self.seed(hash)?;
        ensure!(seed.kind == Kind::Intake, "Only downloads can be marked complete");
        let session = self.require_session(seed.kind)?;
        let id = Id20::from_str(hash).map_err(|e| anyhow!("{e}"))?;
        let handle = torrent_handle(Some(&session), hash)
            .context("The torrent is not in its session yet. Try again in a moment")?;
        let old = session.load_fastresume(id).await?;
        // A file left out takes nothing from the chosen ones, however much of it there is: the
        // pieces it shares with them stay when they were here (issue #62), and otherwise are looked for
        // on the disk while the download counts as complete without them.
        let on_disk: HashMap<usize, u64> =
            report.files.iter().filter_map(|f| Some((f.index, f.found?))).collect();
        let had = handle.have_pieces().ok().map(|(have, _)| have.into_boxed_slice());
        let said = handle.made_by_hand(
            seed.only_files.as_deref(),
            |index| on_disk.get(&index).copied(),
            had.as_deref().or(old.as_deref()),
        )?;
        ensure!(
            !said.says_nothing(),
            "None of its pieces lies wholly in files of their full size"
        );
        self.settle_held_move(hash, true)?;
        self.ensure_not_moving(hash)?;
        self.ensure_drop_over(hash)?;
        self.end_file_check(hash, FilesCheckEnd::Interrupted).await;
        self.collect(seed.kind, &session);
        drop(handle);
        // Out of its session, its saved bitfield kept, so a failure below can put it back.
        session
            .forget_keep_fastresume(TorrentIdOrHash::Hash(id))
            .await?;
        let marked = async {
            session.store_hand_made(id, said).await?;
            self.edit_seed(hash, |seed| {
                seed.marked_complete = true;
                seed.stalled_secs = 0;
                Ok(())
            })
        }
        .await;
        if let Err(e) = marked {
            // Nothing that was said is left, of the shared pieces either.
            let back = self.forget_pieces(seed.kind, hash).await;
            let back = match old {
                Some(old) => session.store_fastresume(id, old).await,
                None => back,
            };
            if let Err(back) = back {
                tracing::warn!("Could not put back the saved pieces of {hash}: {back:#}");
            }
            if let Some(seed) = self.store.lock().find_mut(hash) {
                seed.marked_complete = false;
            }
            self.attach(&session, &seed, Vec::new(), false).await;
            return Err(e);
        }
        self.verified.lock().remove(hash);
        self.seed_errors.lock().remove(hash);
        self.telemetry.lock().observed.remove(hash);
        // Its check only reads the sizes: first in line, it takes no slot.
        self.check_soon(hash);
        let seed = self.seed(hash)?;
        self.attach(&session, &seed, Vec::new(), false).await;
        self.event(
            EventKind::CheckDone,
            Some(&seed),
            "Marked complete by hand. Each piece is checked before it is uploaded",
        );
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    //! On files of a temporary folder, in a session of its own without network.
    use super::*;
    use crate::adding::AddOptions;
    use librqbit::{CreateTorrentOptions, create_torrent};
    use std::{fs, time::Duration};
    use tokio::io::AsyncReadExt;

    pub(in crate::engine) const PIECE: usize = 16384;

    fn noise(seed: u64, len: usize) -> Vec<u8> {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 24) as u8
            })
            .collect()
    }

    /// a.bin in pieces 0-1, b/b.bin in 2-4, c.bin in 5-6.
    pub(in crate::engine) fn set_files() -> Vec<(&'static str, Vec<u8>)> {
        files_of(0)
    }

    /// `set_files` with other bytes for another torrent.
    fn files_of(other: u64) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("a.bin", noise(1 + other, 2 * PIECE)),
            ("b/b.bin", noise(2 + other, 3 * PIECE)),
            ("c.bin", noise(3 + other, PIECE + 100)),
        ]
    }

    pub(in crate::engine) fn put(folder: &Path, files: &[(&str, Vec<u8>)]) {
        for (name, data) in files {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
    }

    /// The torrent "Set" in the list, not in a session yet; its info hash.
    pub(in crate::engine) async fn listed(engine: &Engine, root: &Path) -> String {
        listed_as(engine, root, "Set", 0).await
    }

    /// The torrent `name` of `files_of(other)` in the list, not in a session yet.
    pub(in crate::engine) async fn listed_as(engine: &Engine, root: &Path, name: &str, other: u64) -> String {
        let source = root.join("made").join(name);
        put(&source, &files_of(other));
        let created = create_torrent(
            &source,
            CreateTorrentOptions {
                piece_length: Some(PIECE as u32),
                ..Default::default()
            },
            &BlockingSpawner::new(2),
        )
        .await
        .unwrap();
        let torrent = root.join(format!("{name}.torrent"));
        fs::write(&torrent, created.as_bytes().unwrap()).unwrap();
        fs::remove_dir_all(root.join("made")).unwrap();
        let folder = root.join("in");
        fs::create_dir_all(&folder).unwrap();
        engine
            .add_request(AddRequest {
                source: Source::File(torrent),
                kind: Kind::Intake,
                folder,
                only_files: None,
                start_paused: false,
                ratio_limit: None,
                opts: AddOptions::default(),
            })
            .await
            .unwrap()
    }

    /// Intake's session: no ports, no DHT, no trackers.
    pub(in crate::engine) async fn session(engine: &Engine, root: &Path) -> Arc<Session> {
        let session = Session::new_with_opts(
            root.join("unused"),
            SessionOptions {
                fastresume: true,
                disable_persistence_restore: true,
                persistence: Some(SessionPersistenceConfig::Json {
                    folder: Some(root.join("state").join("session-intake")),
                }),
                listen: None,
                dht: None,
                disable_trackers: true,
                disable_local_service_discovery: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let sh = &engine.shared;
        sh.view.lock().sessions = Sessions {
            air: None,
            intake: Some(session.clone()),
        };
        let mut store = sh.store.lock();
        store.settings.behaviour.max_checking = 1;
        store.settings.max_active_downloads = 10;
        drop(store);
        session
    }

    /// A tick of the engine for Intake, the rechecks it asks for included.
    async fn tick(engine: &Engine, session: &Arc<Session>) {
        let sh = &engine.shared;
        let _guard = sh.op_lock.lock().await;
        sh.collect(Kind::Intake, session);
        sh.run_upload_rechecks().await;
        sh.reconcile(Kind::Intake, Some(session)).await;
    }

    /// Ticks until `done` says so of the torrent in its session, live and checked.
    async fn until(
        engine: &Engine,
        session: &Arc<Session>,
        hash: &str,
        done: impl Fn(&ManagedTorrent) -> bool,
    ) -> Arc<ManagedTorrent> {
        for _ in 0..1000 {
            tick(engine, session).await;
            if let Some(handle) = torrent_handle(Some(session), hash)
                && matches!(handle.stats().state, TorrentStatsState::Live)
                && done(&handle)
            {
                // Its check may have ended after that tick had looked: the list hears of it now.
                tick(engine, session).await;
                return handle;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the torrent did not get there");
    }

    async fn read_file(handle: &Arc<ManagedTorrent>, file: usize) -> std::io::Result<Vec<u8>> {
        let mut stream = handle.clone().stream(file).await.map_err(std::io::Error::other)?;
        let mut out = Vec::new();
        stream.read_to_end(&mut out).await?;
        Ok(out)
    }

    /// Issue #29 from the report to the upload: sizes are only told; a confirmation is needed;
    /// a file under both names stops the whole batch; marked, the bitfield is taken without
    /// reading the files, every piece is hashed before a stream gets it, and the damaged one is
    /// withheld and sends the download to a full check, which finds what is really there.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_download_marked_complete_is_hashed_before_upload_and_checked_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let hash = listed(&engine, root).await;
        let content = sh.seed(&hash).unwrap().folder;
        let files = set_files();
        let session = session(&engine, root).await;

        // a.bin whole, b.bin its size with a byte of piece 3 changed, c.bin short: refused, the
        // short file named, and nothing changes.
        let mut on_disk = files.clone();
        on_disk[1].1[PIECE + 5] ^= 0xFF;
        on_disk[2].1.truncate(100);
        put(&content, &on_disk);
        let report = &engine.completion_report(vec![hash.clone()]).await.unwrap()[0];
        assert!(!report.can_mark(), "{report:?}");
        let mismatched: Vec<_> = report.mismatched().map(|f| f.path.as_str()).collect();
        assert_eq!(mismatched, ["c.bin"]);
        assert_eq!(report.refused, [format!("c.bin has 100 bytes, not {}", PIECE + 100)]);
        assert_eq!(report.chosen_bytes, (5 * PIECE + PIECE + 100) as u64);
        assert_eq!(report.claimed_bytes, (5 * PIECE) as u64);
        let batch = engine.mark_complete(vec![hash.clone()], true).await.unwrap();
        assert!(batch.done.is_empty() && batch.failed.len() == 1, "{batch:?}");
        assert!(!sh.seed(&hash).unwrap().marked_complete);
        // Missing: named as such.
        fs::remove_file(content.join("c.bin")).unwrap();
        let report = &engine.completion_report(vec![hash.clone()]).await.unwrap()[0];
        assert_eq!(report.refused, ["c.bin is missing"]);
        put(&content, &on_disk[2..]);

        // Under both names: refused, and nothing changes.
        fs::write(content.join("a.bin.!qB"), b"x").unwrap();
        let report = &engine.completion_report(vec![hash.clone()]).await.unwrap()[0];
        assert!(!report.can_mark());
        assert!(report.refused[0].contains("a.bin"), "{:?}", report.refused);
        let batch = engine.mark_complete(vec![hash.clone()], true).await.unwrap();
        assert!(batch.done.is_empty() && batch.failed.len() == 1, "{batch:?}");
        assert!(!sh.seed(&hash).unwrap().marked_complete);
        fs::remove_file(content.join("a.bin.!qB")).unwrap();

        // c.bin its size now, but other bytes in it.
        put(&content, &[("c.bin", noise(9, PIECE + 100))]);
        {
            let _guard = sh.op_lock.lock().await;
            let seed = sh.seed(&hash).unwrap();
            sh.attach(&session, &seed, Vec::new(), false).await;
        }
        // The full check finds pieces 0, 1, 2 and 4.
        let handle = until(&engine, &session, &hash, |h| h.stats().progress_bytes > 0).await;
        assert_eq!(handle.stats().progress_bytes, (4 * PIECE) as u64);
        assert_eq!(handle.unverified_pieces(), 0);
        assert!(sh.verified.lock().contains_key(&hash));

        // Without a confirmation nothing happens.
        assert!(engine.mark_complete(vec![hash.clone()], false).await.is_err());
        assert!(!sh.seed(&hash).unwrap().marked_complete);

        let batch = engine.mark_complete(vec![hash.clone()], true).await.unwrap();
        assert_eq!(batch.done, std::slice::from_ref(&hash), "{batch:?}");
        let handle = until(&engine, &session, &hash, |h| h.unverified_pieces() > 0).await;
        assert_eq!(handle.unverified_pieces(), 7, "every piece taken, none hashed");
        assert!(handle.stats().finished);
        let seed = sh.seed(&hash).unwrap();
        assert!(seed.marked_complete);
        assert!(!sh.verified.lock().contains_key(&hash), "not a confirmation");
        let saved = Store::load(root.join("state/seeds.json")).unwrap();
        assert!(saved.find(&hash).unwrap().marked_complete);

        // A whole file reads, each piece hashed first.
        assert_eq!(read_file(&handle, 0).await.unwrap(), files[0].1);
        assert_eq!(handle.unverified_pieces(), 5);
        // The damaged piece is not given out.
        assert!(read_file(&handle, 1).await.is_err());

        // The journal says so, and the download is checked again in full.
        let handle = until(&engine, &session, &hash, |h| {
            h.unverified_pieces() == 0 && !h.stats().finished && h.stats().progress_bytes > 0
        })
        .await;
        let told = engine
            .events()
            .iter()
            .any(|e| e.kind == EventKind::TorrentError && e.text.contains("did not match its hash"));
        assert!(told, "{:?}", engine.events());
        assert_eq!(handle.stats().progress_bytes, (4 * PIECE) as u64);
        assert!(!sh.seed(&hash).unwrap().marked_complete);
        // The files themselves are as they were: nothing was written over them.
        assert_eq!(fs::read(content.join("a.bin")).unwrap(), files[0].1);
        assert_eq!(fs::read(content.join("b/b.bin")).unwrap(), on_disk[1].1);
        assert_eq!(fs::read(content.join("c.bin")).unwrap(), noise(9, PIECE + 100));
        session.stop().await;
    }

    /// Issue #29, all or nothing: when one download of a batch cannot be marked (a file of it is
    /// missing), none is, and the one that could says why it was left as it was.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_batch_with_one_refusal_marks_none() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let first = listed_as(&engine, root, "Set", 0).await;
        let second = listed_as(&engine, root, "Other", 10).await;
        put(&sh.seed(&first).unwrap().folder, &files_of(0));
        let mut other = files_of(10);
        other.pop();
        put(&sh.seed(&second).unwrap().folder, &other);
        let session = session(&engine, root).await;
        let batch = engine
            .mark_complete(vec![first.clone(), second.clone()], true)
            .await
            .unwrap();
        assert!(batch.done.is_empty(), "{batch:?}");
        let why = |hash: &str| {
            let (_, why) = batch.failed.iter().find(|(h, _)| h == hash).unwrap();
            why.clone()
        };
        assert_eq!(why(&second), "c.bin is missing");
        assert!(why(&first).starts_with("Not changed"), "{}", why(&first));
        assert!(!sh.seed(&first).unwrap().marked_complete);
        assert!(!sh.seed(&second).unwrap().marked_complete);
        let id = Id20::from_str(&first).unwrap();
        assert!(session.load_fastresume(id).await.unwrap().is_none(), "no bitfield written");
        session.stop().await;
    }

    /// Issue #21: trust is withdrawn when a file of a running download changes. A piece hashed
    /// before is hashed again before its next upload, so bytes another program wrote into it
    /// meanwhile are found then. No event tells of such a write by itself: until something does
    /// (a rename here, a move, a pause), the piece hashed in this run is read as it is.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_rename_makes_the_pieces_taken_on_trust_wait_for_a_new_hash() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let hash = listed(&engine, root).await;
        let content = sh.seed(&hash).unwrap().folder;
        let files = set_files();
        put(&content, &files);
        let session = session(&engine, root).await;
        sh.store.lock().settings.behaviour.verify_on_upload = true;
        let id = Id20::from_str(&hash).unwrap();
        session.store_fastresume(id, Box::new([0xFE])).await.unwrap();
        {
            let _guard = sh.op_lock.lock().await;
            let seed = sh.seed(&hash).unwrap();
            sh.attach(&session, &seed, Vec::new(), false).await;
        }
        let handle = until(&engine, &session, &hash, |h| h.unverified_pieces() > 0).await;
        assert_eq!(read_file(&handle, 0).await.unwrap(), files[0].1);
        assert_eq!(handle.unverified_pieces(), 5);

        let mut changed = files[0].1.clone();
        changed[10] ^= 0xFF;
        fs::write(content.join("a.bin"), &changed).unwrap();
        assert_eq!(read_file(&handle, 0).await.unwrap(), changed, "no event yet");

        engine
            .rename_path(&hash, vec!["c.bin".to_owned()], "d.bin".to_owned())
            .await
            .unwrap();
        let handle = torrent_handle(Some(&session), &hash).unwrap();
        assert!(read_file(&handle, 0).await.is_err(), "hashed again, and withheld");
        assert_eq!(handle.take_upload_check_failures()[0].piece, 0);
        session.stop().await;
    }

    /// Issue #21: a saved bitfield of a download (pieces 0-4, files a and b) as after a restart.
    /// Off (the default), it is checked as before and nothing waits to be hashed. On, it is taken
    /// without reading the files and every piece waits to be hashed before upload; a file of
    /// another size than the torrent says gets a full check instead.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_setting_takes_a_fitting_saved_bitfield_and_hashes_it_before_upload() {
        for (on, b_short) in [(false, false), (true, false), (true, true)] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let engine = offline(root);
            let sh = engine.shared.clone();
            assert!(!sh.store.lock().settings.behaviour.verify_on_upload, "off by default");
            let hash = listed(&engine, root).await;
            let content = sh.seed(&hash).unwrap().folder;
            let mut files = set_files();
            if b_short {
                files[1].1.truncate(PIECE);
            }
            put(&content, &files);
            let session = session(&engine, root).await;
            sh.store.lock().settings.behaviour.verify_on_upload = on;
            let id = Id20::from_str(&hash).unwrap();
            session.store_fastresume(id, Box::new([0xF8])).await.unwrap();
            {
                let _guard = sh.op_lock.lock().await;
                let seed = sh.seed(&hash).unwrap();
                sh.attach(&session, &seed, Vec::new(), false).await;
            }
            // The end of a short file is known to be missing: it comes before the check of the rest
            // (issue #32).
            let handle = until(&engine, &session, &hash, |h| h.rest_of_check().is_none()).await;
            let case = format!("on {on}, b short {b_short}");
            if on && !b_short {
                assert_eq!(handle.unverified_pieces(), 5, "{case}");
                assert_eq!(handle.stats().progress_bytes, (5 * PIECE) as u64, "{case}");
                assert!(!sh.verified.lock().contains_key(&hash), "{case}");
                // Hashed on the way out, it becomes a checked piece.
                assert_eq!(read_file(&handle, 0).await.unwrap(), files[0].1, "{case}");
                assert_eq!(handle.unverified_pieces(), 3, "{case}");
            } else {
                assert_eq!(handle.unverified_pieces(), 0, "{case}");
                assert!(sh.verified.lock().contains_key(&hash), "{case}");
            }
            if b_short {
                // A full check: of b.bin only its first piece is there; c.bin, not in the saved
                // bitfield, is found too.
                assert_eq!(handle.stats().progress_bytes, (4 * PIECE + 100) as u64, "{case}");
            }
            session.stop().await;
        }
    }
}
