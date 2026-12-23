//! "Delete from disk" for chosen files of a download (issue #34): they leave the disk, are not
//! downloaded from now on, and the download goes on seeding the rest.
//!
//! A piece can lie across a file that goes and one that stays. Its bytes in the file that goes
//! are the only thing kept: at most the first and the last piece's worth of it, in a small file
//! under a hidden folder of the torrent's folder (`disk::kept_path`). A file cut down in its own
//! place would have done as well, but its name would stay in the folder, as large as before to
//! look at, with nothing in it to open; and on an exFAT or a network drive, which know no sparse
//! files, it would not free a byte. The small file is the torrent's file in the place of the
//! deleted one (`disk::apply_deleted`): a move, a rename of the folder, a check, "remove with
//! files" all take it along without knowing of it.
//!
//! BitTorrent has no word for "I no longer have this piece". So the download leaves its session
//! and comes back with a smaller map of pieces: every peer is disconnected and gets the new map
//! when it connects again. A piece that is gone is not in the map, and its bytes cannot be read
//! (`KeptEnds::place`), so nobody is ever sent others in their place.
//!
//! Nothing is deleted until everything was looked at: the paths (no link, no file of Air or of
//! another download, nothing larger than the torrent says), what other programs have open, the
//! Recycle Bin, the room for the small files, and every shared piece, read back from the small
//! files and hashed. A file that changed meanwhile stops it. What is done is noted before it is
//! begun (`record.rs`), and a start after a power cut finishes from there.

use super::*;
use std::collections::{BTreeMap, BTreeSet};

use librqbit::{KeptEnds, ReadOnlyCheck, TorrentLayout};

use crate::{
    adding::{self, RemoveMode},
    disk::Endings,
};
use moves::journal::{self, Stamp};
use record::{Entry, Record};

mod back;
mod record;
pub(super) use back::{is_same_file, rebuild};
pub(super) use record::{
    UNFINISHED, has_unread, is_whole as is_kept_whole, saved_pieces, side_of as kept_file, write_side,
};

/// The event of files deleted while their torrent stays begins with this; their number follows.
pub(super) const FILES_DELETED: &str = "Files deleted from the disk";

/// Said before the reason a deletion was refused for.
const NOTHING: &str = "Nothing was deleted";

/// The download runs with what it lacks, and some of its files wait for their check (issue #32).
const NOT_ALL_CHECKED: &str =
    "Some of its files are not checked yet. Try again when their check is over";

/// What "Delete from disk" would do with chosen files of a download, told before it is done.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileDeletion {
    /// The files, by index, sorted, each once. Files deleted before are left out.
    pub files: Vec<usize>,
    /// Their sizes in the torrent, together.
    pub bytes: u64,
    /// How many of them are on the disk now, whole or in part.
    pub on_disk: u32,
    /// The room they take on the drive now (a sparse file less than its size), less what is kept.
    pub freed_bytes: u64,
    /// Kept in small hidden files: parts of pieces that files that stay need.
    pub kept_bytes: u64,
    /// They go to the Recycle Bin (the Trash on a Mac), not for good.
    pub to_bin: bool,
}

/// What `delete_files` did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeletedFiles {
    /// Files gone from the disk and not downloaded any more.
    pub deleted: u32,
    /// Files still on the disk, with the reason.
    pub kept: Vec<String>,
}

/// A download whose deletion of files is not over (`Shared::drops`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DropState {
    /// Its files are going now.
    Working,
    /// It was cut off and cannot be finished yet (the drive is away).
    Left,
}

/// The bit of piece `piece` in a map of pieces as a session keeps it (the first piece in the
/// highest bit of the first byte).
fn has(have: &[u8], piece: u32) -> bool {
    let i = piece as usize;
    have.get(i / 8).is_some_and(|b| b & (0x80 >> (i % 8)) != 0)
}

fn clear(have: &mut [u8], piece: u32) {
    let i = piece as usize;
    if let Some(b) = have.get_mut(i / 8) {
        *b &= !(0x80 >> (i % 8));
    }
}

/// The pieces the torrent has that file `index` shares with a file that is not in `gone`: the
/// first and the last one at most.
fn shared_pieces(
    layout: &TorrentLayout,
    index: usize,
    gone: &BTreeSet<usize>,
    have: &[u8],
) -> BTreeSet<u32> {
    let pieces = layout.pieces_of_file(index);
    if pieces.is_empty() {
        return BTreeSet::new();
    }
    [pieces.start, pieces.end - 1]
        .into_iter()
        .filter(|&p| has(have, p) && layout.files_of_piece(p).any(|other| !gone.contains(&other)))
        .collect()
}

/// A file to delete.
#[derive(Debug, Clone)]
struct Doomed {
    index: usize,
    folder: PathBuf,
    rel: PathBuf,
    length: u64,
    kept: KeptEnds,
}

/// What is known without looking at the files.
struct Plan {
    seed: Seed,
    torrent: Bytes,
    layout: TorrentLayout,
    meta: Arc<Metainfo>,
    files: Vec<Doomed>,
    /// The files off the disk once this is done, those of earlier deletions included.
    gone: BTreeSet<usize>,
    mode: RemoveMode,
}

/// Where a file is on the disk: under its own name or with an ending of unfinished files, None
/// when under none of them. Refused when two are there, when it is no plain file (a link, a
/// folder), or when it is larger than the torrent says: then it is not the torrent's file.
fn on_disk(
    folder: &Path,
    rel: &Path,
    endings: &Endings,
    length: u64,
) -> anyhow::Result<Option<PathBuf>> {
    let mut found: Option<PathBuf> = None;
    for path in crate::disk::names_of(&folder.join(rel), endings) {
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if paths::is_absent(&e) => continue,
            Err(e) => return Err(e).with_context(|| format!("Could not check {}", path.display())),
        };
        ensure!(
            !meta.is_symlink() && meta.is_file(),
            "{} is not a plain file",
            path.display()
        );
        ensure!(
            meta.len() <= length,
            "{} is larger than the torrent says",
            path.display()
        );
        if let Some(other) = &found {
            bail!(
                "Both {} and {} exist. Move one of them away first",
                other.display(),
                path.display()
            );
        }
        found = Some(path);
    }
    Ok(found)
}

/// Refuses a file another program has open in a way that does not let it be deleted, before
/// anything is changed. A Mac deletes open files.
fn ensure_not_in_use(path: &Path) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        /// winnt.h: the right to delete the file, and with it nothing of its data.
        const DELETE: u32 = 0x0001_0000;
        std::fs::OpenOptions::new()
            .access_mode(DELETE)
            .open(path)
            .with_context(|| {
                format!(
                    "{} cannot be deleted now. Close the program that has it open and try again",
                    path.display()
                )
            })?;
    }
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}

impl Plan {
    /// The files whose ends a file that stays needs.
    fn with_sides(&self, have: &[u8]) -> Vec<&Doomed> {
        self.files
            .iter()
            .filter(|f| !shared_pieces(&self.layout, f.index, &self.gone, have).is_empty())
            .collect()
    }

    /// Looks at each file on the disk. Changes nothing; blocks.
    fn look(&self, have: &[u8]) -> anyhow::Result<(FileDeletion, Vec<(usize, PathBuf)>)> {
        let mut there = Vec::new();
        let mut out = FileDeletion {
            files: self.files.iter().map(|f| f.index).collect(),
            bytes: self.files.iter().map(|f| f.length).sum(),
            kept_bytes: self.with_sides(have).iter().map(|f| f.kept.stored()).sum(),
            to_bin: self.mode == RemoveMode::RecycleBin,
            ..Default::default()
        };
        for file in &self.files {
            if let Some(path) = on_disk(&file.folder, &file.rel, &self.meta.endings, file.length)? {
                ensure_not_in_use(&path)?;
                let length = std::fs::metadata(&path).map_or(0, |m| m.len());
                out.freed_bytes += crate::disk::room_taken(&path, length);
                there.push((file.index, path));
            }
        }
        ensure!(!there.is_empty(), "None of these files is on the disk");
        out.on_disk = u32::try_from(there.len()).unwrap_or(u32::MAX);
        out.freed_bytes = out.freed_bytes.saturating_sub(out.kept_bytes);
        Ok((out, there))
    }

    /// Deletes the files, the download being out of its session. An error: nothing was deleted,
    /// the disk is as it was. Else the record of it, for `Shared::finish_drop`, and why files
    /// stay that do. Blocks, and waits for the user when Windows asks him.
    fn run(&self, data: &Path, have: &[u8], ask: bool) -> anyhow::Result<(Record, Vec<String>)> {
        let (_, there) = self.look(have)?;
        let mut stamps = Vec::new();
        for (_, path) in &there {
            stamps.push(Stamp::at(path)?.with_context(|| {
                format!("{} is gone", path.display())
            })?);
        }
        let record = Record {
            hash: self.seed.info_hash.clone(),
            home: self.seed.folder.clone(),
            files: self
                .files
                .iter()
                .map(|f| {
                    Ok(Entry {
                        index: f.index,
                        folder: f.folder.clone(),
                        rel: f.rel.clone(),
                        volume: journal::volume(&f.folder)?,
                        kept: f.kept,
                    })
                })
                .collect::<anyhow::Result<_>>()?,
            back: false,
        };
        let prepared = (|| {
            self.keep_shared(&record, &there, data, have)?;
            for ((_, path), stamp) in there.iter().zip(&stamps) {
                ensure!(
                    Stamp::at(path)?.is_some_and(|now| now.unchanged(stamp)),
                    "{} changed meanwhile. Try again",
                    path.display()
                );
            }
            Ok(())
        })();
        if let Err(e) = prepared {
            record.undo(data, &self.seed);
            return Err(e);
        }
        #[cfg(test)]
        tests::reached(&self.seed.info_hash, tests::At::BeforeDelete);
        let paths: Vec<PathBuf> = there.into_iter().map(|(_, path)| path).collect();
        let kept = match self.mode {
            RemoveMode::Delete => adding::delete(&paths),
            RemoveMode::RecycleBin => adding::recycle(&paths, ask),
        };
        #[cfg(test)]
        tests::reached(&self.seed.info_hash, tests::At::AfterDelete);
        let kept = kept
            .into_iter()
            .map(|k| {
                let path = k.path.display();
                match k.why.as_str() {
                    "" => path.to_string(),
                    why => format!("{path}: {why}"),
                }
            })
            .collect();
        Ok((record, kept))
    }

    /// Notes the deletion, writes the small files with what the files that stay need, and hashes
    /// every shared piece the download has, read as it will be read from now on.
    fn keep_shared(
        &self,
        record: &Record,
        there: &[(usize, PathBuf)],
        data: &Path,
        have: &[u8],
    ) -> anyhow::Result<()> {
        let sides = self.with_sides(have);
        let need: u64 = sides.iter().map(|f| f.kept.stored()).sum();
        if let Some(free) = crate::disk::free_room(&record.home) {
            ensure!(
                need == 0 || free > need,
                "The files that stay need {} of these, and the drive has no room for a copy of that",
                crate::disk::size_text(need)
            );
        }
        record.save(data)?;
        let side = |index: usize| record::side_of(&record.home, &record.hash, index);
        let mut pieces = BTreeSet::new();
        for file in &sides {
            let (_, path) = there
                .iter()
                .find(|(index, _)| *index == file.index)
                .with_context(|| {
                    format!(
                        "{} is not on the disk, although the list has parts of it. Check the files first",
                        file.folder.join(&file.rel).display()
                    )
                })?;
            record::write_side(path, &side(file.index), &file.kept, file.length)?;
            pieces.extend(shared_pieces(&self.layout, file.index, &self.gone, have));
        }
        #[cfg(test)]
        tests::reached(&self.seed.info_hash, tests::At::SidesWritten);
        if pieces.is_empty() {
            return Ok(());
        }
        crate::disk::hide_kept_folder(&record.home);
        let kept: BTreeMap<usize, KeptEnds> = self
            .files
            .iter()
            .map(|f| (f.index, f.kept))
            .chain(self.seed.deleted_files.iter().map(|(i, k)| (*i, *k)))
            .collect();
        // Those of files left out are in a folder of their own (issue #55).
        let apart: BTreeMap<usize, KeptEnds> =
            parts::kept_apart(&self.seed).filter(|(i, _)| !kept.contains_key(i)).collect();
        let check = ReadOnlyCheck::new(
            self.torrent.clone(),
            self.seed.name_rules(),
            |index, _| {
                if kept.contains_key(&index) {
                    return Some(side(index));
                }
                if apart.contains_key(&index) {
                    return self.seed.part_of(index).map(|(path, _)| path);
                }
                let file = self.meta.files.iter().find(|f| f.index == index)?;
                let path = self.seed.file_folder(index).join(file.path.iter().collect::<PathBuf>());
                crate::disk::names_of(&path, &self.meta.endings).into_iter().find(|p| p.is_file())
            },
        )?
        .kept(kept.clone())
        .kept(apart.clone());
        let pieces: Vec<u32> = pieces.into_iter().collect();
        let whole = check.check_pieces(&pieces)?;
        ensure!(
            whole.iter().all(|ok| *ok),
            "A part these files share with one that stays is damaged on the disk. Check the files first"
        );
        Ok(())
    }
}

impl Shared {
    /// Everything about deleting `files` of `hash` that can be told without looking at them.
    /// Call with `op_lock` held.
    fn plan_drop(&self, hash: &str, files: Vec<usize>) -> anyhow::Result<Plan> {
        ensure!(!self.shutdown.is_cancelled(), "Engine stopped");
        let seed = self.seed(hash)?;
        ensure!(
            seed.kind == Kind::Intake,
            "Air seeds your own files and never deletes one"
        );
        self.ensure_not_moving(hash)?;
        self.ensure_drop_over(hash)?;
        ensure!(
            !self.held_moves.lock().contains_key(hash)
                && !journal::path_of(&self.data_dir, hash).try_exists().unwrap_or(true),
            "A move of its files is not finished yet. Try again when it is done"
        );
        let meta = self.metainfo(hash)?;
        let mut wanted: BTreeSet<usize> = files.into_iter().collect();
        ensure!(!wanted.is_empty(), "Choose the files to delete");
        for index in &wanted {
            ensure!(
                meta.files.iter().any(|f| f.index == *index),
                "There is no file {index} in this torrent"
            );
        }
        wanted.retain(|index| !seed.deleted_files.contains_key(index));
        ensure!(!wanted.is_empty(), "These files are deleted already");
        ensure!(
            meta.files.iter().any(|f| {
                !wanted.contains(&f.index)
                    && seed.only_files.as_ref().is_none_or(|chosen| chosen.contains(&f.index))
            }),
            "At least one file must stay. To delete all of them, remove the torrent with its files"
        );
        let mode = self.store.lock().settings.adding.remove_mode;
        let mut after = (*meta).clone();
        let (torrent, _) = read_seed_metainfo(&seed)?;
        let layout = TorrentLayout::of(torrent.clone(), seed.name_rules())?;
        let ends: BTreeMap<usize, KeptEnds> =
            wanted.iter().map(|&index| (index, layout.kept_ends(index))).collect();
        crate::disk::apply_deleted(&mut after, &ends);
        // Each in the folder it is in (`Seed::split`): not through a link, and nobody else's.
        let mut folders: BTreeMap<PathBuf, BTreeSet<usize>> = BTreeMap::new();
        for &index in &wanted {
            folders.entry(seed.file_folder(index).to_owned()).or_default().insert(index);
        }
        for (folder, files) in &folders {
            let part = paths::only_files(&meta, files);
            paths::check_output_paths(folder, &part)?;
            if let Some((path, name)) = self.used_elsewhere(folder, &part)? {
                bail!(
                    "{} is a file of \"{name}\" too",
                    path.display()
                );
            }
            if mode == RemoveMode::RecycleBin {
                adding::ensure_recycle_bin(folder)?;
            }
        }
        // The small files go into the torrent's own folder, wherever the file was.
        paths::check_output_paths(&seed.folder, &paths::only_files(&after, &wanted))?;
        let files = meta
            .files
            .iter()
            .filter(|f| wanted.contains(&f.index))
            .map(|f| Doomed {
                index: f.index,
                folder: seed.file_folder(f.index).to_owned(),
                rel: f.path.iter().collect(),
                length: f.length,
                kept: ends.get(&f.index).copied().unwrap_or_default(),
            })
            .collect();
        wanted.extend(seed.deleted_files.keys());
        Ok(Plan {
            seed,
            torrent,
            layout,
            meta,
            files,
            gone: wanted,
            mode,
        })
    }

    /// Files of this download are being deleted now, or a deletion that was cut off waits for
    /// its drive: nothing else may touch its files.
    pub(super) fn ensure_drop_over(&self, hash: &str) -> anyhow::Result<()> {
        match self.drops.lock().get(hash) {
            None => Ok(()),
            Some(DropState::Working) => {
                bail!("Files of this download are being deleted. Wait until that is done")
            }
            Some(DropState::Left) => {
                bail!("A deletion of its files is not finished. Connect their drive and check the files")
            }
        }
    }

    /// The pieces the download has now. While it runs or is paused its session knows; one that
    /// is paused since the start has not been looked at, and its saved pieces are taken (each
    /// shared one is hashed anyway). Refused while it is checked, and while some of its pieces
    /// were not read yet (issue #32): what is saved after a deletion is a plain map, in which
    /// those would be missing, and be downloaded over what may be there.
    async fn pieces_now(
        &self,
        hash: &str,
    ) -> anyhow::Result<(Arc<Session>, Arc<ManagedTorrent>, Vec<u8>)> {
        let session = self.require_session(Kind::Intake)?;
        let handle = torrent_handle(Some(&session), hash).with_context(|| self.not_open(hash))?;
        let have = match handle.stats().state {
            TorrentStatsState::Live | TorrentStatsState::Paused => {
                // An empty answer: every piece is known.
                ensure!(handle.unread_files().is_empty(), NOT_ALL_CHECKED);
                handle.have_pieces()?.0
            }
            TorrentStatsState::Initializing { .. } if !handle.is_checking() => {
                match session.load_fastresume(handle.info_hash()).await? {
                    Some(have) => have.into_vec(),
                    None if record::has_unread(&self.data_dir, handle.info_hash()) => {
                        bail!(NOT_ALL_CHECKED)
                    }
                    None => bail!("Its files were never checked. Check them first"),
                }
            }
            TorrentStatsState::Error => {
                bail!("The torrent stopped with an error. Check its files first")
            }
            _ => bail!("Its files are being checked. Try again when that is done"),
        };
        Ok((session, handle, have))
    }

    async fn file_deletion(&self, hash: &str, files: Vec<usize>) -> anyhow::Result<FileDeletion> {
        let (plan, have) = {
            let _guard = self.op_lock.lock().await;
            let plan = self.plan_drop(hash, files)?;
            let (_, _, have) = self.pieces_now(hash).await?;
            (plan, have)
        };
        tokio::task::spawn_blocking(move || Ok(plan.look(&have)?.0))
            .await
            .context("Could not look at the files of the torrent")?
    }

    async fn delete_files(
        &self,
        hash: &str,
        files: Vec<usize>,
        attended: bool,
    ) -> anyhow::Result<DeletedFiles> {
        // What can be refused is, before the download is stopped for it.
        self.file_deletion(hash, files.clone()).await.context(NOTHING)?;
        // Closing the program waits for it, as for a move.
        let _in_flight = self.moves_in_flight.read().await;
        let (plan, have) = {
            let _guard = self.op_lock.lock().await;
            let plan = self.plan_drop(hash, files)?;
            self.end_file_check(hash, FilesCheckEnd::Interrupted).await;
            let (session, handle, have) = self.pieces_now(hash).await?;
            let have = self.take_out(&session, &handle).await?.unwrap_or(have);
            // Nothing else may touch its files, and their names stay taken.
            self.drops.lock().insert(hash.to_owned(), DropState::Working);
            self.moving.lock().insert(hash.to_owned(), plan.seed.folder.clone());
            self.publish();
            (plan, have)
        };
        let data = self.data_dir.clone();
        let pieces = have.clone();
        let done = tokio::task::spawn_blocking(move || plan.run(&data, &pieces, attended))
            .await
            .map_err(|e| anyhow!("Internal error: {e}"));

        let _guard = self.op_lock.lock().await;
        self.moving.lock().remove(hash);
        self.drops.lock().remove(hash);
        let result = match done {
            Ok(Ok((record, kept))) => match self.finish_drop(&record, Some(have)).await {
                Ok(deleted) => Ok(DeletedFiles { deleted, kept }),
                Err(e) => {
                    // The record stays: the next try to open the torrent finishes from it.
                    self.drops.lock().insert(hash.to_owned(), DropState::Left);
                    Err(e)
                }
            },
            Ok(Err(e)) => Err(e.context(NOTHING)),
            Err(e) => {
                // It broke off in the middle: whatever is gone, the record says how to go on.
                self.drops.lock().insert(hash.to_owned(), DropState::Left);
                Err(e)
            }
        };
        self.back_to_session(hash).await;
        result
    }

    /// Takes the download out of its session, all its files closed, and returns the pieces it
    /// had at the end when its session knew them. Its saved pieces stay. Call with `op_lock`
    /// held.
    pub(super) async fn take_out(
        &self,
        session: &Arc<Session>,
        handle: &Arc<ManagedTorrent>,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        let hash = handle.info_hash().as_string();
        self.collect(Kind::Intake, session);
        let left = async {
            // Stopped first, so no piece comes in after they are counted.
            if matches!(handle.stats().state, TorrentStatsState::Live) {
                session.pause(handle).await?;
            }
            let have = match handle.stats().state {
                TorrentStatsState::Paused => Some(handle.have_pieces()?.0),
                _ => None,
            };
            session
                .forget_keep_fastresume(TorrentIdOrHash::Hash(handle.info_hash()))
                .await?;
            anyhow::Ok(have)
        };
        let have = match left.await {
            Ok(have) => have,
            Err(e) => {
                // Still in its session: it goes on there.
                if let Err(e) = self.finish_action(Kind::Intake).await {
                    tracing::warn!("{e:#}");
                }
                return Err(e.context("Could not stop the torrent to change its files. Try again"));
            }
        };
        self.telemetry.lock().observed.remove(&hash);
        self.layouts.lock().remove(&hash);
        self.absent_files.lock().remove(&hash);
        Ok(have)
    }

    /// The download goes into its session again, as the list has it now. Call with `op_lock`
    /// held.
    pub(super) async fn back_to_session(&self, hash: &str) {
        let session = self.session(Kind::Intake);
        if !self.shutdown.is_cancelled()
            && let Some(session) = &session
            && let Ok(seed) = self.seed(hash)
        {
            self.attach(session, &seed, Vec::new(), false).await;
        }
        if let Err(e) = self.finish_action(Kind::Intake).await {
            tracing::warn!("{e:#}");
        }
    }

    /// Brings the list in line with what a deletion did on the disk, and clears up after it.
    /// Returns how many files are gone. An error leaves the record: this can be done again.
    /// Call with `op_lock` held and the download out of its session.
    async fn finish_drop(&self, record: &Record, have: Option<Vec<u8>>) -> anyhow::Result<u32> {
        let seed = self.seed(&record.hash)?;
        let look = record.clone();
        let outcome = tokio::task::spawn_blocking(move || look.outcome(&seed, have))
            .await
            .context("Could not look at the files of the torrent")??;
        if let Some(have) = &outcome.have {
            let id = Id20::from_str(&record.hash).map_err(|e| anyhow!("{e}"))?;
            let session = self.session(Kind::Intake);
            let have = have.clone().into_boxed_slice();
            if let Err(e) = self.save_pieces(session.as_ref(), id, have).await {
                // The old ones vouch for files that are gone: every piece is read again.
                tracing::warn!("\"{}\": {e:#}", record.hash);
                self.verified.lock().remove(&record.hash);
                self.forget_pieces(Kind::Intake, &record.hash).await?;
            }
        }
        #[cfg(test)]
        tests::reached(&record.hash, tests::At::PiecesSaved);
        let gone = self.commit_drop(record, &outcome)?;
        #[cfg(test)]
        tests::reached(&record.hash, tests::At::ListSaved);
        let (record, data) = (record.clone(), self.data_dir.clone());
        let cleaned = tokio::task::spawn_blocking(move || record.clean(&data, &outcome)).await;
        if let Err(e) = cleaned {
            tracing::warn!("Could not clear up after a deletion of files: {e}");
        }
        Ok(gone)
    }

    /// The list says which files are deleted and chooses only the others.
    fn commit_drop(&self, record: &Record, outcome: &record::Outcome) -> anyhow::Result<u32> {
        let hash = record.hash.as_str();
        if outcome.gone.is_empty() {
            return Ok(0);
        }
        let meta = self.metainfo(hash)?;
        // Of a file that could not be deleted the list may lack a piece now, one it shared with a
        // file that went. It is not downloaded again for that: it was not wanted.
        let skipped = |index: usize| {
            outcome.gone.contains_key(&index) || outcome.lost.contains(&index)
        };
        let seed = self.edit_seed(hash, |seed| {
            let chosen = match &seed.only_files {
                Some(chosen) => chosen.clone(),
                None => meta.files.iter().map(|f| f.index).collect(),
            };
            seed.only_files = Some(chosen.into_iter().filter(|i| !skipped(*i)).collect());
            seed.high_files.retain(|i| !skipped(*i));
            // What is kept of them is in the torrent's own folder, wherever the files were.
            let home = seed.folder.clone();
            seed.put_files(&outcome.gone.keys().copied().collect(), &home)?;
            seed.deleted_files.extend(&outcome.gone);
            if outcome.complete == Some(false) {
                seed.finished_unix = None;
                if seed.pause_reason == Some(PauseReason::Ratio) {
                    seed.set_pause_reason(None);
                }
            }
            Ok(())
        })?;
        self.refresh_metainfo(&seed);
        let gone = u32::try_from(outcome.gone.len()).unwrap_or(u32::MAX);
        let text = format!("{FILES_DELETED}: {gone}");
        tracing::info!("\"{}\": {text}", seed.shown_name());
        self.event(EventKind::Removed, Some(&seed), &text);
        Ok(gone)
    }

    /// The torrent's files as the record of it has them now.
    pub(super) fn refresh_metainfo(&self, seed: &Seed) {
        match read_seed_metainfo(seed) {
            Ok((_, meta)) => {
                self.metadata.lock().insert(seed.info_hash.clone(), Arc::new(meta));
            }
            Err(e) => tracing::warn!("\"{}\": {e:#}", seed.shown_name()),
        }
    }

    /// Finishes a deletion of files that was cut off, if there is one for this torrent: before
    /// it goes into its session. Returns whether the list changed. Call with `op_lock` held.
    pub(super) async fn finish_left_drop(&self, hash: &str) -> anyhow::Result<bool> {
        if self.drops.lock().get(hash) != Some(&DropState::Left) {
            return Ok(false);
        }
        let Some(record) = record::read(&self.data_dir, hash)? else {
            self.drops.lock().remove(hash);
            return Ok(false);
        };
        if record.back {
            let data = self.data_dir.clone();
            let seed = self.seed(hash)?;
            tokio::task::spawn_blocking(move || back::outcome(&record, &seed).map(|o| (record, o, data)))
                .await
                .context("Could not look at the files of the torrent")?
                .and_then(|(record, came, data)| self.commit_back(&record, &came, &data))?;
        } else {
            let id = Id20::from_str(hash).map_err(|e| anyhow!("{e}"))?;
            let have = record::saved_pieces(&self.data_dir, id);
            self.finish_drop(&record, have).await?;
        }
        self.drops.lock().remove(hash);
        Ok(true)
    }

    /// Deletions of files a crash or a power cut stopped, finished before any session opens a
    /// file. One that cannot be (its drive is away) keeps its torrent out of the session, with
    /// the reason, until it can (`finish_left_drop`).
    pub(super) fn recover_drops(&self) {
        for record in record::all(&self.data_dir) {
            let hash = record.hash.clone();
            let Ok(seed) = self.seed(&hash) else {
                // Off the list since: what was kept is of no use to anybody.
                record::sweep_sides(&record.home, &hash, |_| false);
                record.forget(&self.data_dir);
                continue;
            };
            let finished = if record.back {
                back::outcome(&record, &seed)
                    .and_then(|came| self.commit_back(&record, &came, &self.data_dir))
            } else {
                self.finish_drop_now(&record, &seed)
            };
            if let Err(e) = finished {
                tracing::warn!("\"{}\": {e:#}", seed.shown_name());
                self.drops.lock().insert(hash, DropState::Left);
            }
        }
    }

    /// `finish_drop` at the start, no session being there.
    fn finish_drop_now(&self, record: &Record, seed: &Seed) -> anyhow::Result<()> {
        let id = Id20::from_str(&record.hash).map_err(|e| anyhow!("{e}"))?;
        let outcome = record.outcome(seed, record::saved_pieces(&self.data_dir, id))?;
        if let Some(have) = &outcome.have {
            crate::store::write_atomic(&record::pieces_path(&self.data_dir, id), have)?;
        }
        self.commit_drop(record, &outcome)?;
        record.clean(&self.data_dir, &outcome);
        Ok(())
    }

    /// A torrent leaves the list: what was kept of its deleted files goes too, when its files
    /// stay on the disk (deleting them takes that along), and so does what a deletion that was
    /// cut off made.
    pub(super) fn forget_deleted_files(&self, seed: &Seed, files_go: bool) {
        self.forget_parts(seed);
        let left = self.drops.lock().remove(&seed.info_hash).is_some();
        if left && let Ok(Some(record)) = record::read(&self.data_dir, &seed.info_hash) {
            record.forget(&self.data_dir);
        }
        if left || (!seed.deleted_files.is_empty() && !files_go) {
            let (home, hash) = (seed.folder.clone(), seed.info_hash.clone());
            self.on_blocking(move || record::sweep_sides(&home, &hash, |_| false));
        }
    }

    pub(super) fn on_blocking(&self, work: impl FnOnce() + Send + 'static) {
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(work)),
            Err(_) => work(),
        }
    }
}

/// What is kept of the deleted files of a torrent goes from its folder.
pub(super) fn sweep_kept_ends(folder: &Path, hash: &str) {
    sweep_ends_but(folder, hash, &HashSet::new());
}

/// The same, but for what is kept of the files `still` deleted.
pub(super) fn sweep_ends_but(folder: &Path, hash: &str, still: &HashSet<usize>) {
    record::sweep_sides(folder, hash, |index| still.contains(&index));
}

impl Engine {
    /// "Delete from disk" of files of a download, as it would be done now. Changes nothing, and
    /// refuses what `delete_files` refuses.
    pub fn file_deletion(&self, hash: &str, files: Vec<usize>) -> Answer<FileDeletion> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.file_deletion(&hash, files).await })
    }

    /// Deletes files of a download from the disk, for good or into the Recycle Bin as the
    /// settings say for a torrent removed with its files; they are not downloaded any more, and
    /// the rest is seeded on. `attended`: somebody is there to answer a question of Windows.
    pub fn delete_files(&self, hash: &str, files: Vec<usize>, attended: bool) -> Answer<DeletedFiles> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.delete_files(&hash, files, attended).await })
    }
}

#[cfg(test)]
#[path = "drop_files_tests.rs"]
pub(super) mod tests;
