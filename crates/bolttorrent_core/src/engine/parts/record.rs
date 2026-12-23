//! What is noted before parts of files left out change their place, in `parts/<hash>.json` of the
//! data folder. Until the list names the new small files the old ones are untouched, and a start
//! after a power cut removes the new ones; from then on it removes the old ones, each only while it
//! is the very file that was read.

use std::{
    fs::{File, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
};

use anyhow::Context;
use serde::{Deserialize, Serialize};

use super::{
    super::{drop_files::UNFINISHED, moves::journal::Stamp, paths},
    sweep,
};
use crate::{
    disk::{self, part_path},
    store::Seed,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Record {
    pub hash: String,
    /// The folder the parts go into.
    pub target: PathBuf,
    pub files: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    pub index: usize,
    /// What they are taken from, as it was when it was read.
    pub from: Option<PathBuf>,
    pub stamp: Option<Stamp>,
    /// The folder it is in, and its path there.
    pub root: PathBuf,
    pub rel: PathBuf,
}

fn folder_of(data: &Path) -> PathBuf {
    data.join("parts")
}

fn path_of(data: &Path, hash: &str) -> PathBuf {
    folder_of(data).join(format!("{hash}.json"))
}

/// A copy of a small file, on the drive before it takes the name. One that is there was left by a
/// change that was cut off: the list knows of none. It goes when the new one is whole, and never when
/// it is `from` itself.
pub(super) fn copy(from: &Path, to: &Path) -> anyhow::Result<()> {
    let mut name = to.as_os_str().to_owned();
    name.push(UNFINISHED);
    let unfinished = PathBuf::from(name);
    let copied = (|| {
        std::fs::create_dir_all(to.parent().context("bug: no parent")?)?;
        match std::fs::remove_file(&unfinished) {
            Err(e) if !paths::is_absent(&e) => return Err(e.into()),
            _ => {}
        }
        let mut src = File::open(from)?;
        let mut dst = OpenOptions::new().write(true).create_new(true).open(&unfinished)?;
        std::io::copy(&mut src, &mut dst)?;
        dst.flush()?;
        dst.sync_all()?;
        drop(dst);
        disk::put_in_place(&unfinished, to, from)
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&unfinished);
        return Err(e).with_context(|| format!("Could not copy {}", from.display()));
    }
    Ok(())
}

impl Record {
    pub fn save(&self, data: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(folder_of(data))?;
        crate::store::save_json(&path_of(data, &self.hash), self)
            .context("Could not note what is being done, so nothing was")
    }

    pub fn forget(&self, data: &Path) {
        if let Err(e) = std::fs::remove_file(path_of(data, &self.hash))
            && !paths::is_absent(&e)
        {
            tracing::warn!("Could not remove the record of parts of files: {e}");
        }
    }

    /// The list names the new small files.
    pub fn is_listed(&self, seed: &Seed) -> bool {
        seed.parts.as_ref().is_some_and(|p| {
            p.folder == self.target && self.files.iter().all(|f| p.files.contains_key(&f.index))
        })
    }

    /// The new small file of `file` is there, and is another one than the file it was taken from.
    fn is_copied(&self, file: &Entry) -> bool {
        let part = part_path(&self.target, &self.hash, file.index);
        part.is_file() && !file.from.as_ref().is_some_and(|from| disk::same_file(from, &part))
    }

    /// The list names the new small files: what they were taken from goes. How many files went.
    pub fn finish(&self, data: &Path) -> usize {
        let mut gone = 0;
        for file in &self.files {
            let (Some(from), Some(stamp)) = (&file.from, &file.stamp) else { continue };
            let is_same = matches!(Stamp::at(from), Ok(Some(now)) if now.unchanged(stamp));
            if !self.is_copied(file) || !is_same {
                continue;
            }
            match std::fs::remove_file(from) {
                Ok(()) => {
                    gone += 1;
                    disk::remove_empty_parents(&file.root, std::slice::from_ref(&file.rel));
                }
                Err(e) => tracing::info!("{} stays: {e}", from.display()),
            }
        }
        self.forget(data);
        gone
    }

    /// The list knows nothing of the new small files: they go.
    pub fn undo(&self, data: &Path, seed: &Seed) {
        let listed = |index: usize| {
            seed.parts.as_ref().is_some_and(|p| {
                p.folder == self.target && p.files.contains_key(&index)
            })
        };
        // What was there before and is only pointed at is not ours to undo.
        let made = |index: usize| {
            self.files.iter().any(|f| f.index == index && f.from.is_some() && self.is_copied(f))
        };
        sweep(&self.target, &self.hash, |index| listed(index) || !made(index));
        self.forget(data);
    }
}

/// Every record there is. One that cannot be read is left where it is.
pub(super) fn all(data: &Path) -> Vec<Record> {
    let read = |path: PathBuf| -> Option<Record> {
        let record: Record = serde_json::from_slice(&std::fs::read(&path).ok()?)
            .inspect_err(|e| tracing::warn!("{} is damaged: {e}", path.display()))
            .ok()?;
        (path_of(data, &record.hash) == path).then_some(record)
    };
    let entries = std::fs::read_dir(folder_of(data)).into_iter().flatten().flatten();
    entries.filter_map(|e| read(e.path())).collect()
}
