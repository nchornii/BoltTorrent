//! "Delete from disk…" of single files in the demo (issue #34): what is still on the disk of a
//! file that was unticked, which files were deleted, and the deletion itself.

use std::collections::HashSet;

use crate::api::types::{
    DeletedFiles, EventKind, FileDeletion, FileRow, Kind, Priority, RemoveMode,
};

use super::{MockTorrent, State};

/// The files of a torrent that are not chosen: those still on the disk whole, and those deleted.
#[derive(Clone, Default)]
pub(super) struct Dropped {
    left: HashSet<u32>,
    gone: HashSet<u32>,
}

impl MockTorrent {
    fn chosen(&self, i: u32) -> bool {
        self.only.as_ref().is_none_or(|o| o.contains(&i))
    }

    /// `only` is about to be chosen: a finished torrent has the files unticked now on its disk,
    /// and a deleted file ticked again is an ordinary one.
    pub(super) fn choosing(&mut self, only: &HashSet<u32>) {
        for i in 0..self.files.len() as u32 {
            if only.contains(&i) {
                self.dropped.left.remove(&i);
                self.dropped.gone.remove(&i);
            } else if self.t.finished && self.chosen(i) {
                self.dropped.left.insert(i);
            }
        }
    }

    pub(super) fn deleted(&self, i: u32) -> bool {
        self.dropped.gone.contains(&i)
    }

    /// How much of a file that is not chosen lies on the disk.
    pub(super) fn left_of(&self, i: u32) -> u64 {
        if self.dropped.left.contains(&i) {
            self.files[i as usize].length
        } else {
            0
        }
    }
}

impl State {
    /// What deleting these files would do. Of several, a little is kept for the files that stay,
    /// as with a real torrent whose files share pieces.
    pub(super) fn file_deletion(&mut self, h: &str, files: Vec<u32>) -> anyhow::Result<FileDeletion> {
        let to_bin = self.settings.adding.remove_mode == RemoveMode::RecycleBin;
        let rows = self.files(h)?;
        let t = self.find(h)?;
        anyhow::ensure!(
            t.t.kind == Kind::Intake,
            "Air seeds your own files and never deletes one"
        );
        let asked: HashSet<u32> = files.into_iter().collect();
        let files: Vec<u32> = (0..t.files.len() as u32)
            .filter(|i| asked.contains(i) && !t.deleted(*i))
            .collect();
        anyhow::ensure!(!files.is_empty(), "Choose the files to delete");
        anyhow::ensure!(
            (0..t.files.len() as u32).any(|i| t.chosen(i) && !asked.contains(&i)),
            "At least one file must stay. To delete all of them, remove the torrent with its files"
        );
        let on_disk = files.iter().filter(|i| rows[**i as usize].have_bytes > 0).count();
        anyhow::ensure!(on_disk > 0, "None of these files is on the disk");
        let sum = |of: fn(&FileRow) -> u64| files.iter().map(|i| of(&rows[*i as usize])).sum();
        let (bytes, have): (u64, u64) = (sum(|f| f.length), sum(|f| f.have_bytes));
        let kept_bytes = if files.len() > 1 { (3 << 20).min(have / 2) } else { 0 };
        Ok(FileDeletion {
            files: files.into_iter().map(|i| i as usize).collect(),
            bytes,
            on_disk: on_disk as u32,
            freed_bytes: have - kept_bytes,
            kept_bytes,
            to_bin,
        })
    }

    pub(super) fn delete_files(&mut self, h: &str, files: Vec<u32>) -> anyhow::Result<DeletedFiles> {
        let done = self.file_deletion(h, files)?;
        let t = self.find(h)?;
        let gone: HashSet<u32> = done.files.iter().map(|i| *i as u32).collect();
        let stay = (0..t.files.len() as u32)
            .filter(|i| t.chosen(*i) && !gone.contains(i))
            .collect();
        self.set_files(h, stay)?;
        let t = self.find(h)?;
        t.dropped.left.retain(|i| !gone.contains(i));
        t.dropped.gone.extend(&gone);
        let prio = self.prio.entry(h.to_owned()).or_default();
        for i in gone {
            prio.insert(i, Priority::Skip);
        }
        let deleted = done.files.len() as u32;
        self.event(EventKind::Removed, &format!("Files deleted from the disk: {deleted}"), h);
        Ok(DeletedFiles { deleted, kept: Vec::new() })
    }
}
