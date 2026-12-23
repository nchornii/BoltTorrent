//! "Use existing folder…" / «Указать папку с файлами…» (issue #14): a torrent is pointed at a
//! folder that already holds its files, maybe under another name, and goes on from there; not a
//! file is moved. Air had this as its relocation; both networks go the same way now.
//!
//! It is one transaction. The folder is looked at (paths and sizes), the torrent leaves its
//! session, and its files there are checked by reading only (`librqbit::ReadOnlyCheck`): every
//! piece, no saved piece data, nothing in the folder written, sized, renamed or made. Only then,
//! under `op_lock` and with its conditions checked again, does the list name the new folder.
//! Nothing found, or anything failing, brings the torrent back to where it was, as it was. A crash
//! on the way leaves the list as it was: the record never names a folder that was not checked.
//!
//! All found: it goes on from there (a download seeds). A part found (downloads only): the list
//! names the folder, and the download stays paused until the user lets the rest download there
//! (`download_rest`). The folder is the user's: never removed, not moved when finished, no
//! category folder (`Seed::folder_by_hand`).

use std::collections::BTreeMap;

use librqbit::{CheckedPieces, KeptEnds, NameRules, ReadOnlyCheck};

use super::{batch::Which, *};
use crate::{
    adding::Root,
    disk::{Lies, lies},
    qb_names::QbNames,
    status::{FolderLook, FoundFiles},
};

/// Why a download that found only a part of its files does not start by itself.
pub(super) const REST_FIRST: &str = "Only a part of its files was found in the folder it was \
     pointed at. To let BoltTorrent download the rest there, choose \"Download the rest here\"";

/// A check under way of a folder pointed at by hand.
pub(super) struct Verifying {
    pub(super) check: ReadOnlyCheck,
    /// The torrent's files as they are looked for there.
    pub(super) files: Vec<PreviewFile>,
}

impl Verifying {
    /// How far the check is, 0.0..=1.0.
    pub(super) fn fraction(&self) -> f32 {
        let total = self.check.total_length().max(1);
        (self.check.checked_bytes() as f64 / total as f64).min(1.0) as f32
    }
}

/// One file of the torrent in the folder looked at.
#[derive(Debug, Clone)]
struct Spot {
    index: usize,
    length: u64,
    /// Where it is, under the name it has there (a download's unfinished one has its ending).
    path: Option<PathBuf>,
    /// That name without the ending, when it is not the one it was looked for by first.
    other: Option<Vec<String>>,
    /// Its size is the torrent's.
    sized: bool,
}

/// What the check read in the folder, with what it takes to say it file by file.
struct Read<'a> {
    checked: &'a CheckedPieces,
    spots: &'a [Spot],
    infos: &'a [librqbit::file_info::FileInfo],
    /// The names its files have there where they are not the torrent's own (`Seed::renames`).
    renames: &'a BTreeMap<usize, Vec<String>>,
}

/// The torrent as its files are looked for in a folder pointed at by hand.
struct Candidate {
    bytes: Bytes,
    /// Its .torrent read by today's rules (`NAMES_NOW`, what the record gets), with the names
    /// given in the window.
    meta: Metainfo,
    /// The other names a file may have there, by index: the torrent's own in place of a given one
    /// (an old record gave it under names read otherwise), and qBittorrent's (issue #44).
    others: HashMap<usize, Vec<Vec<String>>>,
    /// The torrent's own names, by index.
    own: HashMap<usize, Vec<String>>,
    /// The folder qBittorrent keeps it in.
    qb_root: String,
    /// It is not finished: what lies under its first name may be what the download has begun.
    begun: bool,
}

fn candidate(seed: &Seed) -> anyhow::Result<Candidate> {
    let bytes = std::fs::read(&seed.torrent_file)
        .with_context(|| format!("File not found: {}", seed.torrent_file.display()))?;
    let mut meta = Metainfo::parse_with(&bytes, NameRules::Utf8)?;
    ensure!(
        meta.info_hash == seed.info_hash,
        "Saved .torrent file does not match the record"
    );
    let own: HashMap<usize, Vec<String>> =
        meta.files.iter().map(|f| (f.index, f.path.clone())).collect();
    crate::disk::apply_renames(&mut meta, &seed.renames);
    let mut others: HashMap<usize, Vec<Vec<String>>> = HashMap::new();
    for file in meta.files.iter().filter(|f| own[&f.index] != f.path) {
        others.entry(file.index).or_default().push(own[&file.index].clone());
    }
    // Air seeds files under the torrent's own names only.
    let qb_names = match seed.kind {
        Kind::Intake => QbNames::of(&bytes).unwrap_or_default(),
        Kind::Air => QbNames::default(),
    };
    for (index, path) in qb_names.others(meta.files.iter().map(|f| (f.index, f.path.as_slice()))) {
        others.entry(index).or_default().push(path.to_vec());
    }
    meta.endings = seed.endings();
    // Another client's unfinished files may be there: qBittorrent's are known by its ending,
    // whatever ending is chosen here.
    let qb = crate::disk::INCOMPLETE_EXT;
    if seed.kind == Kind::Intake
        && !meta.endings.all().any(|e| e == qb)
        && crate::disk::suffix_fits(&meta, qb)
    {
        meta.endings.before.push(qb.to_owned());
    }
    let begun = seed.finished_unix.is_none();
    Ok(Candidate { bytes: bytes.into(), meta, others, own, qb_root: qb_names.root, begun })
}

/// Each file of the torrent in `folder`: under its name or one of its other names, or for a
/// download (`marked`) under one of those with an ending of unfinished files (`disk::Endings`).
/// Of several that are there, the one that lies best; of two alike the first, or the one under
/// another name when the first may be what the download itself has begun.
fn spots_in(candidate: &Candidate, folder: &Path, marked: bool) -> Vec<Spot> {
    let meta = &candidate.meta;
    let none = Vec::new();
    meta.files
        .iter()
        .map(|f| {
            let mut best: Option<(Lies, PathBuf, Option<&Vec<String>>)> = None;
            let others = candidate.others.get(&f.index).unwrap_or(&none);
            let tries = std::iter::once((&f.path, None)).chain(others.iter().map(|p| (p, Some(p))));
            for (path, other) in tries {
                let full = folder.join(path.iter().collect::<PathBuf>());
                let names = if marked {
                    crate::disk::names_of(&full, &meta.endings)
                } else {
                    vec![full]
                };
                for name in names.into_iter().filter(|p| p.is_file()) {
                    let lies = lies(&name, f.length);
                    let alike = candidate.begun && other.is_some() && lies == Lies::Whole;
                    if best.as_ref().is_none_or(|(b, _, _)| lies > *b || alike && lies == *b) {
                        best = Some((lies, name, other));
                    }
                }
            }
            Spot {
                index: f.index,
                length: f.length,
                sized: best.as_ref().is_some_and(|(l, _, _)| *l > Lies::Not),
                other: best.as_ref().and_then(|(_, _, other)| other.cloned()),
                path: best.map(|(_, p, _)| p),
            }
        })
        .collect()
}

/// Where in `chosen` the files of `meta` are: in it, or in the torrent's own folder inside it;
/// the one with more of them by size, then at all, the chosen one when even. A chosen file
/// stands for its folder. Reads the disk.
fn look(candidate: &Candidate, chosen: &Path, marked: bool) -> (PathBuf, Vec<Spot>) {
    let meta = &candidate.meta;
    let mut candidates = Vec::new();
    if chosen.is_file() {
        candidates.extend(chosen.parent().map(Path::to_owned));
    } else {
        candidates.push(chosen.to_owned());
        if meta.multi_file && !meta.name.is_empty() {
            candidates.push(chosen.join(&meta.name));
            let qb = &candidate.qb_root;
            if *qb != meta.name && crate::preflight::validate_component(qb).is_ok() {
                candidates.push(chosen.join(qb));
            }
        }
    }
    let mut best: Option<(PathBuf, Vec<Spot>, (usize, usize))> = None;
    for folder in candidates {
        let spots = spots_in(candidate, &folder, marked);
        let score = (
            spots.iter().filter(|s| s.sized).count(),
            spots.iter().filter(|s| s.path.is_some()).count(),
        );
        if best.as_ref().is_none_or(|(_, _, b)| score > *b) {
            best = Some((folder, spots, score));
        }
    }
    match best {
        Some((folder, spots, _)) => (folder, spots),
        None => (chosen.to_owned(), Vec::new()),
    }
}

/// The files of `seed` deleted from the disk (issue #34) that stay deleted in `folder`: a whole
/// one that lies there under its own name is an ordinary file of the torrent again. `meta` and
/// `spots` get the small file with what is kept of each of the others, when it came along.
fn still_deleted(
    seed: &Seed,
    meta: &mut Metainfo,
    folder: &Path,
    spots: &mut [Spot],
) -> BTreeMap<usize, KeptEnds> {
    let mut kept = seed.deleted_files.clone();
    kept.retain(|index, _| !spots.iter().any(|s| s.index == *index && s.sized));
    crate::disk::apply_deleted(meta, &kept);
    for spot in spots.iter_mut() {
        let Some(ends) = kept.get(&spot.index) else {
            continue;
        };
        let small: PathBuf = crate::disk::kept_path(&meta.info_hash, spot.index).iter().collect();
        let small = folder.join(small);
        let there = std::fs::symlink_metadata(&small);
        spot.path = there
            .is_ok_and(|m| m.is_file() && ends.stored() > 0 && m.len() >= ends.stored())
            .then_some(small);
        spot.sized = false;
    }
    kept
}

/// The files that count: chosen and not empty.
fn counts(spot: &Spot, only: Option<&[usize]>) -> bool {
    spot.length > 0 && only.is_none_or(|o| o.contains(&spot.index))
}

fn folder_look(folder: &Path, spots: &[Spot], only: Option<&[usize]>) -> FolderLook {
    let mut look = FolderLook {
        folder: folder.to_owned(),
        ..FolderLook::default()
    };
    for spot in spots.iter().filter(|s| counts(s, only)) {
        look.total += 1;
        match (&spot.path, spot.sized) {
            (Some(_), true) => look.sized += 1,
            (Some(_), false) => look.other_size += 1,
            (None, _) => {}
        }
    }
    look
}

/// What the check found of the files that count. `infos`: the torrent's files as librqbit has
/// them, by index, with the pieces each one is in.
fn found_files(
    folder: &Path,
    spots: &[Spot],
    only: Option<&[usize]>,
    checked: &CheckedPieces,
    infos: &[librqbit::file_info::FileInfo],
) -> FoundFiles {
    let mut found = FoundFiles {
        folder: folder.to_owned(),
        ..FoundFiles::default()
    };
    let have = |piece: u32| {
        let at = piece as usize;
        checked
            .have
            .get(at / 8)
            .is_some_and(|byte| byte & (0x80 >> (at % 8)) != 0)
    };
    // A piece one of whose files is missing or cannot be read says nothing of the others.
    let readable: HashMap<usize, bool> = spots
        .iter()
        .map(|s| {
            let unreadable = checked.unreadable.get(s.index).copied().unwrap_or(true);
            (s.index, s.path.is_some() && !unreadable)
        })
        .collect();
    let mut blocked = HashSet::new();
    for (index, info) in infos.iter().enumerate() {
        if info.len > 0 && !info.attrs.padding && !readable.get(&index).copied().unwrap_or(false) {
            blocked.extend(info.piece_range.clone());
        }
    }
    // A piece that could be checked and was not whole: what the torrent says is not there.
    let broken = |index: usize| {
        infos
            .get(index)
            .is_some_and(|i| i.piece_range.clone().any(|p| !have(p) && !blocked.contains(&p)))
    };
    for spot in spots.iter().filter(|s| counts(s, only)) {
        let good = checked
            .good
            .get(spot.index)
            .copied()
            .unwrap_or(0)
            .min(spot.length);
        found.total += 1;
        found.selected_bytes += spot.length;
        found.verified_bytes += good;
        if spot.path.is_none() {
            continue;
        }
        found.found += 1;
        let unreadable = checked.unreadable.get(spot.index).copied().unwrap_or(false);
        if good >= spot.length {
            found.verified += 1;
        } else if good > 0 {
            found.partly += 1;
        } else if spot.sized && unreadable {
            // Its size is right, yet it could not be read: locked, or a bad place on the disk.
            found.unreadable += 1;
        } else if spot.sized && !broken(spot.index) {
            found.unchecked += 1;
        } else {
            found.mismatched += 1;
        }
    }
    found
}

impl Engine {
    /// A first look at `folder` for the torrent before "Use existing folder…": which of its files
    /// are there by their path and size. Reads no file's content.
    pub fn look_at_folder(&self, hash: &str, folder: PathBuf) -> Answer<FolderLook> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.look_at_folder(&hash, folder).await })
    }

    /// "Use existing folder…": the torrent goes on from `folder` (the folder of its files, or the
    /// one that holds it), where the owner has its files, maybe under another name. Nothing is
    /// moved and the old folder is not touched. The files there are checked first, only by reading
    /// them; the list names the new folder only after that. All found: it goes on from there. A
    /// part found (downloads only): it stays paused until `download_rest`. Nothing found, or
    /// anything failing: refused, and it stays where it was.
    pub fn use_folder(&self, hash: &str, folder: PathBuf) -> Answer<FoundFiles> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.use_folder(&hash, folder).await })
    }

    /// "Download the rest here": a download that found only a part of its files in the folder it
    /// was pointed at downloads the rest there.
    pub fn download_rest(&self, hash: &str) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.download_rest(&hash).await })
    }
}

/// The folder pointed at by hand, from its drive on.
fn full_path(chosen: &Path) -> anyhow::Result<PathBuf> {
    ensure!(!chosen.as_os_str().is_empty(), "Choose the folder that holds the files");
    std::path::absolute(chosen)
        .with_context(|| format!("{} is not a valid folder path", chosen.display()))
}

impl Shared {
    async fn look_at_folder(&self, hash: &str, chosen: PathBuf) -> anyhow::Result<FolderLook> {
        let chosen = full_path(&chosen)?;
        let seed = self.seed(hash)?;
        let intake = seed.kind == Kind::Intake;
        tokio::task::spawn_blocking(move || {
            let (folder, spots) = look(&candidate(&seed)?, &chosen, intake);
            Ok(folder_look(&folder, &spots, seed.only_files.as_deref()))
        })
        .await
        .map_err(|e| anyhow!("Internal error: {e}"))?
    }

    /// Where a torrent's files may be read from, as for an add: a download's are not Air's
    /// files nor another download's, and no link inside its folder; Air's are no download's.
    fn check_place(&self, seed: &Seed, folder: &Path, meta: &Metainfo) -> anyhow::Result<()> {
        match seed.kind {
            Kind::Intake => self.check_download_paths(folder, meta),
            Kind::Air => self.ensure_apart_from_intake(folder, meta),
        }
    }

    /// The saved piece data of a torrent (of its folder until now) goes: the next check reads
    /// every piece.
    pub(super) async fn forget_pieces(&self, kind: Kind, hash: &str) -> anyhow::Result<()> {
        let id = Id20::from_str(hash).map_err(|e| anyhow!("{e}"))?;
        let result = match self.session(kind) {
            Some(session) => session.clear_fastresume(id).await,
            None => {
                let folder = match kind {
                    Kind::Intake => "session-intake",
                    Kind::Air => "session",
                };
                let saved = self.data_dir.join(folder).join(format!("{id:?}.bitv"));
                // Of one whose files were not all checked (issue #32).
                let part = std::fs::remove_file(saved.with_extension("part"));
                let _ = std::fs::remove_file(saved.with_extension("border"));
                match std::fs::remove_file(saved) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => part,
                    r => r,
                }
                .map_err(anyhow::Error::from)
            }
        };
        match result {
            Err(e)
                if !e
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                Err(e.context("Could not clear the saved piece data of its folder"))
            }
            _ => Ok(()),
        }
    }

    pub(super) async fn use_folder(
        self: &Arc<Self>,
        hash: &str,
        chosen: PathBuf,
    ) -> anyhow::Result<FoundFiles> {
        let chosen = full_path(&chosen)?;
        // What a move of single files left goes first, as before a move (`files.rs`).
        self.settle_leftover(hash, true).await?;
        let seed = self.seed(hash)?;
        let intake = seed.kind == Kind::Intake;
        // Looking at the folder and opening its files may take a while: outside the lock.
        let s = seed.clone();
        let prepared = tokio::task::spawn_blocking(move || {
            let candidate = candidate(&s)?;
            let (folder, mut spots) = look(&candidate, &chosen, intake);
            let Candidate { bytes, mut meta, own, .. } = candidate;
            // From here on each file has the name it was found by.
            for spot in &mut spots {
                if let Some(path) = spot.other.take()
                    && let Some(file) = meta.files.iter_mut().find(|f| f.index == spot.index)
                {
                    file.path = path;
                }
            }
            let renames: BTreeMap<usize, Vec<String>> = meta
                .files
                .iter()
                .filter(|f| own[&f.index] != f.path)
                .map(|f| (f.index, f.path.clone()))
                .collect();
            let first = folder_look(&folder, &spots, s.only_files.as_deref());
            if intake {
                ensure!(
                    first.sized + first.other_size > 0,
                    "None of the files of \"{}\" are in {}. Nothing was changed",
                    s.shown_name(),
                    folder.display()
                );
            } else {
                let all = spots.iter().filter(|s| s.length > 0).count();
                let sized = spots.iter().filter(|s| s.length > 0 && s.sized).count();
                ensure!(
                    sized == all,
                    "In {}, found {sized} of {all} files with their sizes. Air seeds only complete \
                     originals, so nothing was changed",
                    folder.display()
                );
            }
            let kept = still_deleted(&s, &mut meta, &folder, &mut spots);
            let mut by_index: HashMap<usize, PathBuf> = spots
                .iter()
                .filter_map(|s| Some((s.index, s.path.clone()?)))
                .collect();
            // Files left out, their parts in a folder of their own (issue #55).
            for (index, _) in parts::kept_apart(&s) {
                by_index.extend(s.part_of(index).map(|(path, _)| (index, path)));
            }
            let check = ReadOnlyCheck::new(bytes, NameRules::Utf8, |index, _| {
                by_index.get(&index).cloned()
            })?
            .kept(kept)
            .kept(parts::kept_apart(&s));
            Ok::<_, anyhow::Error>((meta, folder, spots, check, renames))
        })
        .await
        .map_err(|e| anyhow!("Internal error: {e}"))??;
        let (meta, folder, spots, check, renames) = prepared;
        let meta = Arc::new(meta);
        let job = Arc::new(Verifying {
            check,
            files: meta
                .files
                .iter()
                .map(|f| PreviewFile {
                    path: meta.own_path(f).to_vec(),
                    ..f.clone()
                })
                .collect(),
        });

        // Out of its session; the folder is held for it while it is read.
        {
            let _guard = self.lock_open().await?;
            let now = self.seed(hash)?;
            ensure!(
                now.folder == seed.folder
                    && now.renames == seed.renames
                    && now.deleted_files == seed.deleted_files,
                "The torrent changed meanwhile. Try again"
            );
            // Also while its files are checked in another folder already.
            self.ensure_not_moving(hash)?;
            self.ensure_drop_over(hash)?;
            // The folder it has already, with other names than the list reads there: that is what
            // it is pointed at (issue #43).
            ensure!(
                path_key(&folder)? != path_key(&now.folder)? || self.named_otherwise(hash, &meta),
                "Its files are read from {} already. \"Check files\" checks them again",
                folder.display()
            );
            self.check_place(&now, &folder, &meta)?;
            self.end_file_check(hash, FilesCheckEnd::Interrupted).await;
            self.file_checks.forget(hash);
            if let Some(session) = self.session(now.kind) {
                self.collect(now.kind, &session);
                if let Some(handle) = torrent_handle(Some(&session), hash) {
                    // Its saved pieces stay, for the way back.
                    session
                        .forget_keep_fastresume(TorrentIdOrHash::Hash(handle.info_hash()))
                        .await
                        .context("Could not stop the torrent to check the folder. Try again")?;
                }
            }
            self.telemetry.lock().observed.remove(hash);
            self.seed_errors.lock().remove(hash);
            // The old layout points at the old folder: nothing renames there meanwhile.
            self.layouts.lock().remove(hash);
            self.moving.lock().insert(hash.to_owned(), folder.clone());
            self.verifying.lock().insert(hash.to_owned(), job.clone());
            self.publish();
        }

        // Every piece, only reading. A pause of the torrent, or the program's end, stops it.
        let stopper = {
            let token = self.shutdown.clone();
            let job = job.clone();
            tokio::spawn(async move {
                token.cancelled().await;
                job.check.stop();
            })
        };
        #[cfg(test)]
        tests::wait_at_gate(hash, &self.shutdown).await;
        let reader = job.clone();
        let checked = tokio::task::spawn_blocking(move || reader.check.run())
            .await
            .map_err(|e| anyhow!("Internal error: {e}"))
            .and_then(|r| r);
        stopper.abort();

        let _guard = self.op_lock.lock().await;
        self.verifying.lock().remove(hash);
        self.moving.lock().remove(hash);
        let committed = match checked {
            Ok(checked) => {
                let infos = job.check.file_infos();
                let read = Read {
                    checked: &checked,
                    spots: &spots,
                    infos,
                    renames: &renames,
                };
                self.commit_folder(hash, &seed, &folder, &meta, &read).await
            }
            Err(e) => Err(e),
        };
        let found = match committed {
            Ok(found) => return Ok(found),
            Err(e) => e,
        };
        // Back where it was, as it was: its record did not change.
        let session = self.session(seed.kind);
        if !self.shutdown.is_cancelled()
            && let Some(session) = &session
            && let Ok(now) = self.seed(hash)
        {
            self.attach(session, &now, Vec::new(), false).await;
        }
        if let Err(e) = self.finish_action(seed.kind).await {
            tracing::warn!("{e:#}");
        }
        tracing::info!(
            "\"{}\" stays with {}: {found:#}",
            seed.shown_name(),
            seed.folder.display()
        );
        Err(found)
    }

    /// Names the checked folder in the list and puts the torrent into its session from there, or
    /// refuses with the reason; refused, nothing has changed. Call with `op_lock` held.
    async fn commit_folder(
        &self,
        hash: &str,
        before: &Seed,
        folder: &Path,
        meta: &Arc<Metainfo>,
        read: &Read<'_>,
    ) -> anyhow::Result<FoundFiles> {
        let seed = self.seed(hash)?;
        let only = seed.only_files.as_deref();
        let found = found_files(folder, read.spots, only, read.checked, read.infos);
        // What may have changed while it read: the torrent, Air's files, the other downloads.
        ensure!(
            seed.folder == before.folder
                && seed.renames == before.renames
                && seed.deleted_files == before.deleted_files,
            "The torrent changed while its files were checked. Nothing was changed"
        );
        self.check_place(&seed, folder, meta)?;
        // The counts go to the journal; the reason is said in words the window can translate.
        tracing::info!("\"{}\" in {}: {}", seed.shown_name(), folder.display(), found.summary());
        ensure!(
            found.verified_bytes > 0,
            "Not a piece of its files in {} is what the torrent says. Nothing was changed",
            folder.display()
        );
        let complete = found.is_complete();
        // Paused while it was read: that stays.
        let paused_meanwhile = seed.pause_reason != before.pause_reason;
        ensure!(
            complete || seed.kind == Kind::Intake,
            "Some of its files in {} are not what the torrent says. Air seeds only complete \
             originals, so nothing was changed",
            folder.display()
        );
        // The saved piece data was the old folder's: gone before the list names the new one, so a
        // crash between the two leaves a full check, never the old folder's pieces vouched for.
        self.forget_pieces(seed.kind, hash).await?;
        let intake = seed.kind == Kind::Intake;
        // Of the endings from before, the ones its files have here.
        let mut named = (**meta).clone();
        named.endings.before.retain(|e| {
            read.spots.iter().any(|s| {
                let own = meta.files.iter().find(|f| f.index == s.index);
                own.is_some_and(|f| {
                    let full = folder.join(f.path.iter().collect::<PathBuf>());
                    s.path.as_ref() == Some(&crate::disk::with_incomplete_ext(&full, e))
                })
            })
        });
        let meta = &Arc::new(named);
        let part = (!complete).then(|| found.clone());
        // The folder it had, read by other names: it stays what it was to the download.
        let moved = path_key(folder)? != path_key(&seed.folder)?;
        let named_before = std::fs::read(&seed.torrent_file)
            .ok()
            .and_then(|bytes| Metainfo::parse_with(&bytes, seed.name_rules()).ok())
            .is_some_and(|before| before.name == seed.name);
        let saved = self.edit_seed(hash, |s| {
            if moved {
                s.folder = folder.to_owned();
                s.root = Some(if meta.multi_file { Root::Found } else { Root::None });
            }
            if named_before {
                s.name.clone_from(&meta.name);
            }
            s.names = crate::store::NAMES_NOW;
            s.renames.clone_from(read.renames);
            s.split = None;
            s.deleted_files = meta.deleted.iter().map(|(i, d)| (*i, d.kept)).collect();
            s.suffixes_before.clone_from(&meta.endings.before);
            s.final_folder = None;
            s.move_due = false;
            s.done_due = false;
            if intake && moved {
                s.folder_by_hand = true;
                s.auto_tmm = false;
            }
            match &part {
                None => {
                    s.found_part = None;
                    if intake {
                        // Its files are there and checked: done, without a "Download complete",
                        // a move or a program run for it.
                        s.finished_unix.get_or_insert_with(unix_now);
                        // Pointed at its whole files, it seeds: a stop by hand is over.
                        if s.pause_reason == Some(PauseReason::Manual) && !paused_meanwhile {
                            s.set_pause_reason(None);
                        }
                    }
                }
                Some(part) => {
                    s.found_part = Some(part.clone());
                    s.finished_unix = None;
                    s.forced = false;
                    s.set_pause_reason(Some(PauseReason::Manual));
                }
            }
            Ok(())
        })?;
        // The list names the new folder now: what follows only logs what fails.
        self.metadata.lock().insert(hash.to_owned(), meta.clone());
        self.verified.lock().remove(hash);
        let session = self.session(seed.kind);
        if let Some(session) = &session {
            let id = Id20::from_str(hash).map_err(|e| anyhow!("{e}"))?;
            match session.store_fastresume(id, read.checked.have.clone()).await {
                // Checked in this run in this very folder: taken as it is (`trust_fastresume`).
                Ok(()) => {
                    self.verified
                        .lock()
                        .insert(hash.to_owned(), folder.to_owned());
                }
                Err(e) => tracing::warn!(
                    "\"{}\": its pieces will be read again: {e:#}",
                    seed.shown_name()
                ),
            }
        }
        let text = format!("Files in {}: {}", folder.display(), found.summary());
        tracing::info!("\"{}\" goes on from {}", saved.shown_name(), folder.display());
        self.event(EventKind::CheckDone, Some(&saved), &text);
        if let Some(session) = &session {
            self.check_soon(hash);
            self.attach(session, &saved, Vec::new(), false).await;
        }
        if let Err(e) = self.finish_action(saved.kind).await {
            tracing::warn!("{e:#}");
        }
        Ok(found)
    }

    /// Whether the files of `meta` have other names than the list reads now.
    fn named_otherwise(&self, hash: &str, meta: &Metainfo) -> bool {
        self.metainfo(hash).is_ok_and(|now| {
            let mut now = now.files.iter().map(|f| now.own_path(f));
            !meta.files.iter().all(|f| now.next() == Some(meta.own_path(f)))
        })
    }

    /// Stops the checks of folders pointed at by hand of these torrents (a pause asked for them):
    /// they stay where they were.
    pub(super) fn stop_folder_checks<'a>(&self, hashes: impl Iterator<Item = &'a str>) {
        let verifying = self.verifying.lock();
        for hash in hashes {
            if let Some(job) = verifying.get(hash) {
                job.check.stop();
            }
            self.file_checks.stop(hash);
        }
    }

    pub(super) async fn download_rest(self: &Arc<Self>, hash: &str) -> anyhow::Result<()> {
        {
            let _guard = self.op_lock.lock().await;
            let seed = self.seed(hash)?;
            ensure!(
                seed.kind == Kind::Intake,
                "Air only seeds and downloads nothing"
            );
            if seed.found_part.is_some() {
                self.edit_seed(hash, |s| {
                    s.found_part = None;
                    Ok(())
                })?;
                tracing::info!(
                    "\"{}\": the rest of its files download in {}",
                    seed.shown_name(),
                    seed.folder.display()
                );
            }
        }
        self.pause_many(Which::One(hash.to_owned()), false, batch::PastLimit::SeedOn)
            .await?
            .one()
            .map(drop)
    }
}

#[cfg(test)]
#[path = "relocate_tests.rs"]
mod tests;
