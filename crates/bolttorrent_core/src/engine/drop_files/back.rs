//! A file deleted from the disk is chosen again (issue #34): it becomes an ordinary file of the
//! download, under its own name, with the bytes that were kept of it in their places, so the
//! files beside it stay whole all the while. The rest of it downloads. A file somebody put back
//! by hand (from the Recycle Bin) is taken as it is, and the torrent is checked.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions},
    io::{Read as _, Seek as _, SeekFrom, Write as _},
    path::{Path, PathBuf},
};

use anyhow::{Context, anyhow, ensure};
use librqbit::KeptEnds;

use crate::file_found::FilesCheckEnd;

use super::{
    super::{Shared, moves::journal, paths, torrent_handle},
    DropState, on_disk,
    record::{self, Entry, Record},
};
use crate::{
    disk::{self, Endings},
    store::{Kind, Seed},
};

/// The files that are back under their own names, or never had anything kept.
#[derive(Debug, Default)]
pub(super) struct Came {
    files: BTreeSet<usize>,
    /// One of them was there already, whole by its size: every piece is read again.
    check: bool,
}

/// A file `build` made: where, and the folder and the path there of the torrent's file it is.
struct Made {
    path: PathBuf,
    folder: PathBuf,
    rel: PathBuf,
}

/// The kept ends in `side` are those of the file at `path`.
fn same_ends(path: &Path, side: &Path, kept: &KeptEnds, length: u64) -> anyhow::Result<bool> {
    let (mut whole, mut small) = (File::open(path)?, File::open(side)?);
    let (mut a, mut b) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    for (offset, at, len) in [(0, 0, kept.head), (length - kept.tail, kept.head, kept.tail)] {
        whole.seek(SeekFrom::Start(offset))?;
        small.seek(SeekFrom::Start(at))?;
        let mut left = len;
        while left > 0 {
            let n = usize::try_from(left.min(a.len() as u64))?;
            whole.read_exact(&mut a[..n])?;
            small.read_exact(&mut b[..n])?;
            if a[..n] != b[..n] {
                return Ok(false);
            }
            left -= n as u64;
        }
    }
    Ok(true)
}

/// Whether the file is there under its own name, and is the one that was deleted: as long as it
/// was, with the ends that were kept. Another one is refused: a download would write over it.
fn is_back(file: &Entry, endings: &Endings, side: &Path, length: u64) -> anyhow::Result<bool> {
    let Some(path) = on_disk(&file.folder, &file.rel, endings, length)? else {
        return Ok(false);
    };
    let same = std::fs::metadata(&path)?.len() == length
        && (!record::is_whole(side, &file.kept) || same_ends(&path, side, &file.kept, length)?);
    ensure!(
        same,
        "{} is on the disk already and is not the file that was deleted. Move it away first",
        path.display()
    );
    Ok(true)
}

/// `path` is the whole file the kept ends in `side` are of.
pub(in crate::engine) fn is_same_file(
    path: &Path,
    side: &Path,
    kept: &KeptEnds,
    length: u64,
) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == length)
        && same_ends(path, side, kept, length).unwrap_or(false)
}

/// Makes the file at `to` out of what is kept of it in `side`. The rest of it is a hole. It is put
/// together under the name of `at` with another ending, on the drive of `to`.
pub(in crate::engine) fn rebuild(
    side: &Path,
    at: &Path,
    to: &Path,
    kept: &KeptEnds,
    length: u64,
) -> anyhow::Result<()> {
    let mut name = at.as_os_str().to_owned();
    name.push(record::UNFINISHED);
    let unfinished = PathBuf::from(name);
    let made = (|| {
        std::fs::create_dir_all(unfinished.parent().context("bug: no parent")?)?;
        let _ = std::fs::remove_file(&unfinished);
        let mut src = File::open(side)?;
        let mut dst = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&unfinished)?;
        #[cfg(windows)]
        librqbit::storage::filesystem::mark_file_sparse(&dst);
        dst.set_len(length)?;
        for (at, offset, len) in [(0, 0, kept.head), (kept.head, length - kept.tail, kept.tail)] {
            src.seek(SeekFrom::Start(at))?;
            dst.seek(SeekFrom::Start(offset))?;
            let copied = std::io::copy(&mut (&mut src).take(len), &mut dst)?;
            ensure!(copied == len, "what was kept of it is not all there");
        }
        dst.flush()?;
        dst.sync_all()?;
        drop(dst);
        std::fs::create_dir_all(to.parent().context("bug: no parent")?)?;
        disk::rename_noreplace(&unfinished, to)?;
        anyhow::Ok(())
    })();
    if let Err(e) = made {
        let _ = std::fs::remove_file(&unfinished);
        return Err(e).with_context(|| format!("Could not bring {} back", to.display()));
    }
    Ok(())
}

/// Brings the files of `record` back on the disk. An error: the disk is as it was. `ext`: a file
/// not complete gets the ending of the download's unfinished files. Returns the files made here,
/// too. Blocks.
fn build(
    record: &Record,
    lengths: &BTreeMap<usize, u64>,
    endings: &Endings,
    ext: bool,
    data: &Path,
) -> anyhow::Result<(Came, Vec<Made>)> {
    let mut came = Came::default();
    let mut made = Vec::new();
    let built = (|| {
        record.save(data)?;
        for file in &record.files {
            let length = *lengths.get(&file.index).context("bug: no length")?;
            let side = record::side_of(&record.home, &record.hash, file.index);
            if is_back(file, endings, &side, length)? {
                came.check = true;
            } else if record::is_whole(&side, &file.kept) {
                let own = file.folder.join(&file.rel);
                let to = if ext && file.kept.stored() < length {
                    disk::with_incomplete_ext(&own, &endings.now)
                } else {
                    own
                };
                rebuild(&side, &side, &to, &file.kept, length)?;
                made.push(Made {
                    path: to,
                    folder: file.folder.clone(),
                    rel: file.rel.clone(),
                });
            }
            came.files.insert(file.index);
        }
        anyhow::Ok(())
    })();
    if let Err(e) = built {
        undo(&made);
        record.forget(data);
        return Err(e);
    }
    Ok((came, made))
}

/// Takes back what `build` made.
fn undo(made: &[Made]) {
    for file in made {
        let _ = std::fs::remove_file(&file.path);
        disk::remove_empty_parents(&file.folder, std::slice::from_ref(&file.rel));
    }
}

/// What became of files on their way back when the program was cut off: those that got their
/// name are back, the others are deleted as before.
pub(super) fn outcome(record: &Record, seed: &Seed) -> anyhow::Result<Came> {
    let (_, meta) = super::super::read_seed_metainfo(seed)?;
    let mut came = Came::default();
    for file in &record.files {
        if journal::volume(&file.folder).ok() != Some(file.volume) {
            return Err(journal::DriveAway::new(format!(
                "A deleted file was on its way back. Is the drive of {} connected?",
                file.folder.display()
            ))
            .into());
        }
        let Some(length) = meta.files.iter().find(|f| f.index == file.index).map(|f| f.length)
        else {
            continue;
        };
        let side = record::side_of(&record.home, &record.hash, file.index);
        // One that is somebody else's stays where it is, and the torrent's stays deleted.
        if is_back(file, &meta.endings, &side, length).unwrap_or(false) {
            came.files.insert(file.index);
            came.check = true;
        }
    }
    Ok(came)
}

impl Shared {
    /// The files `files` chooses that were deleted from the disk.
    pub(in crate::engine) fn deleted_among(&self, hash: &str, files: &[usize]) -> BTreeSet<usize> {
        let store = self.store.lock();
        store.find(hash).map_or_else(BTreeSet::new, |seed| {
            files
                .iter()
                .copied()
                .filter(|index| seed.deleted_files.contains_key(index))
                .collect()
        })
    }

    /// Makes deleted files ordinary ones of the download again, not chosen yet. The download is
    /// out of its session after it: the caller changes what it chooses and puts it back
    /// (`back_to_session`). When it fails nothing has changed and the download is back already.
    /// Call with `op_lock` held.
    pub(in crate::engine) async fn bring_back(
        &self,
        hash: &str,
        back: &BTreeSet<usize>,
    ) -> anyhow::Result<()> {
        self.ensure_drop_over(hash)?;
        let seed = self.seed(hash)?;
        let meta = self.metainfo(hash)?;
        let mut own = paths::only_files(&meta, back);
        for file in &mut own.files {
            file.path = meta.own_path(file).to_vec();
        }
        // As for any file a download makes: not through a link, and nobody else's.
        paths::check_output_paths(&seed.folder, &own)?;
        if let Some((path, name)) = self.used_elsewhere(&seed.folder, &own)? {
            anyhow::bail!("{} is a file of \"{name}\" now", path.display());
        }
        let record = Record {
            hash: hash.to_owned(),
            home: seed.folder.clone(),
            files: own
                .files
                .iter()
                .map(|f| {
                    Ok(Entry {
                        index: f.index,
                        folder: seed.folder.clone(),
                        rel: f.path.iter().collect(),
                        volume: journal::volume(&seed.folder)?,
                        kept: seed.deleted_files.get(&f.index).copied().unwrap_or_default(),
                    })
                })
                .collect::<anyhow::Result<_>>()?,
            back: true,
        };
        self.end_file_check(hash, FilesCheckEnd::Interrupted).await;
        let session = self.session(Kind::Intake);
        if let Some(session) = &session
            && let Some(handle) = torrent_handle(Some(session), hash)
        {
            self.take_out(session, &handle).await?;
        }
        let ext = self.store.lock().settings.incomplete_ext;
        let lengths = own.files.iter().map(|f| (f.index, f.length)).collect();
        let (data, work, endings) = (self.data_dir.clone(), record.clone(), seed.endings());
        let built = tokio::task::spawn_blocking(move || build(&work, &lengths, &endings, ext, &data))
            .await
            .map_err(|e| anyhow!("Internal error: {e}"))
            .and_then(|built| built);
        let built = match built {
            // A save of its pieces may be under way, and would bring them back under the other
            // name (issue #32): its session waits for that first.
            Ok((came, made)) if came.check => {
                match self.forget_pieces(Kind::Intake, hash).await {
                    Ok(()) => Ok((came, made)),
                    Err(e) => {
                        undo(&made);
                        Err(e)
                    }
                }
            }
            built => built,
        };
        #[cfg(test)]
        super::tests::reached(hash, super::tests::At::BackOnDisk);
        let done = built.and_then(|(came, made)| {
            self.commit_back(&record, &came, &self.data_dir).inspect_err(|_| undo(&made))
        });
        if let Err(e) = done {
            record.forget(&self.data_dir);
            self.back_to_session(hash).await;
            return Err(e);
        }
        Ok(())
    }

    /// The list has the files as ordinary ones again; what was kept of them goes.
    pub(super) fn commit_back(
        &self,
        record: &Record,
        came: &Came,
        data: &Path,
    ) -> anyhow::Result<()> {
        let hash = record.hash.as_str();
        if came.check {
            // The pieces of a file put back are not known: all are read again, once. Before the
            // list changes: with the old pieces it would download the file over itself.
            self.verified.lock().remove(hash);
            let id = hash.parse().map_err(|e| anyhow!("{e}"))?;
            record::forget_pieces(data, id)
                .context("Could not clear the saved piece data of its folder")?;
        }
        let seed = self.edit_seed(hash, |seed| {
            seed.deleted_files.retain(|index, _| !came.files.contains(index));
            Ok(())
        })?;
        self.refresh_metainfo(&seed);
        record::sweep_sides(&record.home, hash, |index| seed.deleted_files.contains_key(&index));
        record.forget(data);
        self.drops.lock().retain(|h, state| h != hash || *state != DropState::Left);
        Ok(())
    }
}
