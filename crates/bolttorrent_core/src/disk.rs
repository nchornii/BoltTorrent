//! How a download keeps its files on disk (Intake only, never Air), as qBittorrent 5.3 does:
//!
//! * files and folders renamed inside a torrent (`Seed::renames`, applied to the metainfo so
//!   every path check of the engine sees the names on disk);
//! * the ending of files still downloading (`EngineSettings::incomplete_ext`), qBittorrent's
//!   `.!qB` unless another is chosen (issue #37, `Endings`): a file gets its real name once all
//!   its pieces are here, and the ending back if a recheck finds it incomplete;
//! * preallocation (`EngineSettings::preallocate`): a wanted file gets its full size on disk,
//!   not as a sparse file, once it has been checked. Skipped files are never preallocated.
//!
//! A `DiskStorage` reads and writes the files of one torrent; its `DiskLayout`, shared with
//! the engine, knows where each file is right now. Renaming a file renames it on disk while the
//! storage keeps it open (Windows allows that: files are opened with FILE_SHARE_DELETE).
//!
//! A file is opened when a piece of it is read or written, and only then: a queued or paused
//! download holds no file. A complete file is open for reading at most, so other programs can
//! run it, mount it or open it for themselves. A file nobody chose is created only when a piece
//! it shares with a chosen one is written, and then as a sparse file: without that Windows
//! fills everything before that piece with zeros on disk.

use std::{
    any::TypeId,
    collections::{BTreeMap, HashSet},
    fs::{File, OpenOptions},
    io::IoSlice,
    path::{Path, PathBuf},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use anyhow::{Context, bail, ensure};
use librqbit::{
    KEPT_FOLDER, KeptEnds, ManagedTorrentShared, TorrentMetadata,
    storage::{
        BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage,
        filesystem::{FilesystemStorageFactory, OurFileExt},
    },
};
use parking_lot::{Mutex, RwLock, RwLockWriteGuard};

use crate::preflight::{DeletedFile, Metainfo, validate_component};

/// The names of the files: their own, the ending while they are unfinished, renames.
mod naming;
/// Whether two paths lead to one place.
mod identity;
/// What the session reads and writes through.
mod storage;
/// Drives, their room, and renames that never replace.
mod volume;
pub(crate) use identity::*;
pub use naming::*;
pub(crate) use storage::*;
pub use volume::*;

/// A file of the torrent: where it belongs and where it is now.
struct Place {
    /// The folder its path starts from: the torrent's, or for a while another one
    /// (`Seed::split`). Every name of the file is looked for, made and changed only there.
    folder: PathBuf,
    /// Its path inside that folder.
    rel: PathBuf,
    length: u64,
    /// Deleted from the disk (issue #34): `rel` has only these ends of it. It has one name
    /// whatever the option for unfinished files, and no pass over the files touches it.
    kept: Option<KeptEnds>,
    /// `kept`, for a file left out: its parts are in the folder for them (issue #55), and one that
    /// is not there takes nothing from the others.
    apart: bool,
    /// Where the storage found or created it; None until then.
    on_disk: Option<PathBuf>,
    /// It got its full size on disk, so it must not become sparse.
    preallocated: bool,
}

impl Place {
    /// Its own name in its folder, without the `.!qB` ending.
    fn full(&self) -> PathBuf {
        self.folder.join(&self.rel)
    }

    /// `path` is `full()`, letter for letter. No path is put together for it: every file of every
    /// download is asked each second.
    fn is_full(&self, path: &Path) -> bool {
        let of = |p: &Path| p.as_os_str().as_encoded_bytes().len();
        let bytes = path.as_os_str().as_encoded_bytes();
        let (folder, rel) = (self.folder.as_os_str(), self.rel.as_os_str());
        bytes.len() == of(&self.folder) + 1 + of(&self.rel)
            && bytes.starts_with(folder.as_encoded_bytes())
            && bytes[folder.len()] == std::path::MAIN_SEPARATOR as u8
            && bytes.ends_with(rel.as_encoded_bytes())
    }

    /// It lies in qBittorrent's folder `.unwanted` (issue #54), which may still look for it by the
    /// name it has.
    fn is_aside(&self) -> bool {
        let folder = self.rel.parent().and_then(Path::file_name);
        folder.is_some_and(|name| name == crate::unwanted::FOLDER)
    }
}

/// The places of a download's files. Issue #63: a look over all of them that found nothing to do says so
/// here, and whoever may change one of them takes that back: `DerefMut` does.
struct Places {
    all: Vec<Option<Place>>,
    /// Every file has the name it should have, and no complete one is open for writing, while the
    /// files have so many bytes together.
    in_order: Option<u64>,
}

impl std::ops::Deref for Places {
    type Target = Vec<Option<Place>>;

    fn deref(&self) -> &Self::Target {
        &self.all
    }
}

impl std::ops::DerefMut for Places {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.in_order = None;
        &mut self.all
    }
}

/// The handle of one file.
enum Slot {
    /// Not open: opened by the next read or write.
    Shut,
    Open { file: File, writable: bool },
    /// The torrent paused or stopped and another storage took over (`take`).
    Gone,
}

type Slots = Vec<RwLock<Slot>>;

/// Where each file of one download is, shared by the engine and the download's storage.
pub(crate) struct DiskLayout {
    /// The torrent's folder, where its files are unless a `Place` names another one.
    folder: PathBuf,
    /// By torrent file index; None for padding files.
    places: Mutex<Places>,
    /// By torrent file index: written since its data was last sent to the drive.
    unflushed: Vec<AtomicBool>,
    /// Sent to the drive, which may still hold it in a cache of its own. Locked while data is
    /// being sent, so `flush_data` never passes over a file `settle` is busy with.
    in_drive_cache: Mutex<bool>,
    /// The handles of the storage in use now.
    open: Mutex<Weak<Slots>>,
    /// `settle` is at work.
    settling: AtomicBool,
    preallocate: bool,
    /// The files deleted from the disk with what is kept of each, and their full length.
    kept: BTreeMap<usize, (KeptEnds, u64)>,
    incomplete_ext: AtomicBool,
    /// The endings its unfinished files get and may have (`Seed::endings`). Locked after
    /// `places`, never before.
    endings: Mutex<Endings>,
    /// The ending chosen in the settings that this download did not take, for a file of that
    /// name next to its own: not tried again in this run (`engine/endings.rs`).
    refused: Mutex<Option<String>>,
    /// The engine has just found where the files are (`found_already`): the storage's `init`
    /// takes that instead of asking the disk again, once.
    found: AtomicBool,
    /// Moves on every rename, move, copy, change of size or removal of a file: pieces taken on
    /// trust are hashed again before their next upload (issue #21,
    /// `TorrentStorage::files_changed`).
    changed: AtomicU64,
}

impl DiskLayout {
    #[cfg(test)]
    pub(crate) fn new(
        folder: &Path,
        meta: &Metainfo,
        preallocate: bool,
        incomplete_ext: bool,
    ) -> Arc<Self> {
        Self::with_parts(folder, meta, |_| None, preallocate, incomplete_ext)
    }

    /// `part_of`: `Seed::part_of`.
    fn with_parts(
        folder: &Path,
        meta: &Metainfo,
        part_of: impl Fn(usize) -> Option<(PathBuf, KeptEnds)>,
        preallocate: bool,
        incomplete_ext: bool,
    ) -> Arc<Self> {
        let count = meta.files.iter().map(|f| f.index + 1).max().unwrap_or(0);
        let mut places: Vec<Option<Place>> = (0..count).map(|_| None).collect();
        let mut kept = BTreeMap::new();
        for file in &meta.files {
            let mut place = Place {
                folder: folder.to_owned(),
                rel: file.path.iter().collect(),
                length: file.length,
                kept: meta.deleted.get(&file.index).map(|d| d.kept),
                apart: false,
                on_disk: None,
                preallocated: false,
            };
            if place.kept.is_none()
                && let Some((path, ends)) = part_of(file.index)
                && let (Some(dir), Some(name)) = (path.parent(), path.file_name())
            {
                (place.folder, place.rel) = (dir.to_owned(), name.into());
                (place.kept, place.apart) = (Some(ends), true);
            }
            kept.extend(place.kept.map(|ends| (file.index, (ends, file.length))));
            places[file.index] = Some(place);
        }
        Arc::new(Self {
            folder: folder.to_owned(),
            places: Mutex::new(Places { all: places, in_order: None }),
            unflushed: (0..count).map(|_| AtomicBool::new(false)).collect(),
            in_drive_cache: Mutex::new(false),
            open: Mutex::new(Weak::new()),
            settling: AtomicBool::new(false),
            preallocate,
            kept,
            incomplete_ext: AtomicBool::new(incomplete_ext),
            endings: Mutex::new(meta.endings.clone()),
            refused: Mutex::new(None),
            found: AtomicBool::new(false),
            changed: AtomicU64::new(0),
        })
    }

    /// A file may hold other bytes now (see `changed`).
    fn mark_changed(&self) {
        self.changed.fetch_add(1, Ordering::AcqRel);
    }

    /// Where each file is on disk now, as the engine found it a moment ago with one look at each
    /// folder (`engine/look.rs`): the storage the session opens next does not look again, file
    /// by file, while the list waits for it (issue #11).
    pub(crate) fn found_already(&self, found: &[(usize, Option<PathBuf>)]) {
        let mut places = self.places.lock();
        for (index, on_disk) in found {
            // What lies at the place of a file whose parts are elsewhere is not read.
            if let Some(Some(place)) = places.get_mut(*index)
                && !place.apart
            {
                place.on_disk = on_disk.clone();
            }
        }
        self.found.store(true, Ordering::SeqCst);
    }

    /// The layout of a download as its record has it: the files of `Seed::split` in their own
    /// folder.
    pub(crate) fn of_seed(
        seed: &crate::store::Seed,
        meta: &Metainfo,
        preallocate: bool,
        incomplete_ext: bool,
    ) -> Arc<Self> {
        let part_of = |index| seed.part_of(index);
        let layout = Self::with_parts(&seed.folder, meta, part_of, preallocate, incomplete_ext);
        if let Some(split) = &seed.split {
            for (index, place) in layout.places.lock().iter_mut().enumerate() {
                if let Some(place) = place
                    && !place.apart
                    && split.files.contains(&index)
                {
                    place.folder = split.folder.clone();
                }
            }
        }
        layout
    }

    pub(crate) fn set_incomplete_ext(&self, on: bool) {
        let mut places = self.places.lock();
        places.in_order = None;
        self.incomplete_ext.store(on, Ordering::SeqCst);
    }

    /// Nothing is to be done with the names and the handles of the files (`sync_names_but`,
    /// `to_settle`) while they have `have` bytes together: the last look over them found so, and no file has
    /// been opened, moved or named since (issue #63: with thousands of torrents nearly all are complete).
    pub(crate) fn in_order(&self, have: u64) -> bool {
        self.places.lock().in_order == Some(have)
    }

    /// The next second looks at the files again, whatever this one found.
    pub(crate) fn look_again(&self) {
        self.places.lock().in_order = None;
    }

    /// Where file `index` is on disk now, if it was opened.
    pub(crate) fn on_disk(&self, index: usize) -> Option<PathBuf> {
        self.places
            .lock()
            .get(index)?
            .as_ref()?
            .on_disk
            .clone()
    }

    /// The torrent's folder, then every other folder one of its files is in.
    fn folders(&self) -> Vec<PathBuf> {
        let mut folders = vec![self.folder.clone()];
        for place in self.places.lock().iter().flatten().filter(|p| !p.apart) {
            if !folders.contains(&place.folder) {
                folders.push(place.folder.clone());
            }
        }
        folders
    }

    /// The folder file `index` is in now.
    #[cfg(test)]
    pub(crate) fn folder_of(&self, index: usize) -> Option<PathBuf> {
        Some(self.places.lock().get(index)?.as_ref()?.folder.clone())
    }

    fn new_slots(&self, count: usize) -> Arc<Slots> {
        let slots = Arc::new((0..count).map(|_| RwLock::new(Slot::Shut)).collect());
        *self.open.lock() = Arc::downgrade(&slots);
        slots
    }

    /// Where `len` bytes at `offset` of file `index` are in the file on disk: the same place,
    /// but for a file deleted from the disk (issue #34). An error for bytes that are gone: a
    /// read of them never gives others.
    fn place_in_file(&self, index: usize, offset: u64, len: usize) -> anyhow::Result<u64> {
        match self.kept.get(&index) {
            None => Ok(offset),
            Some((kept, length)) => kept
                .place(*length, offset, len as u64)
                .context("the file was deleted from the disk"),
        }
    }

    /// Whichever of its names the file has on disk, if any. What is kept of a deleted one has one.
    fn find(&self, place: &Place) -> anyhow::Result<Option<PathBuf>> {
        if place.kept.is_some() {
            let full = place.full();
            let there = full.try_exists();
            // A drive that is away has none of the parts; the chosen files need not wait for it.
            let there = if place.apart { there.unwrap_or(false) } else { there? };
            return Ok(there.then_some(full));
        }
        let mut found: Option<PathBuf> = None;
        for name in names_of(&place.full(), &self.endings.lock()) {
            if !name.try_exists()? {
                continue;
            }
            if let Some(first) = &found {
                bail!(
                    "Both {} and {} exist. Move one of them away first",
                    first.display(),
                    name.display()
                );
            }
            found = Some(name);
        }
        Ok(found)
    }

    /// Issue #32: the length of file `index` on the disk now, under either of its names; None
    /// when it is under neither. Where it is is noted, as `find` notes it for a read. A drive
    /// that is not connected (or a share that does not answer) is an error, never a file that
    /// is not there: its pieces would be forgotten.
    fn length_on_disk(&self, index: usize) -> anyhow::Result<Option<u64>> {
        let mut places = self.places.lock();
        let place = places
            .get_mut(index)
            .and_then(Option::as_mut)
            .context("no such file")?;
        if let Some(kept) = place.kept.filter(|_| place.apart) {
            place.on_disk = self.find(place)?;
            let there = place.on_disk.as_ref().and_then(|p| std::fs::metadata(p).ok());
            return Ok(there.map(|m| kept.whole_length(place.length, m.len())));
        }
        ensure!(
            volume_is_there(&volume_root(&place.folder)),
            "Could not open {}. Is its drive connected?",
            place.folder.display()
        );
        place.on_disk = self.find(place)?;
        let Some(path) = &place.on_disk else {
            ensure_reachable(&place.full())?;
            return Ok(None);
        };
        let meta = std::fs::metadata(path)
            .with_context(|| format!("Could not check {}", path.display()))?;
        ensure!(meta.is_file(), "{} is not a file", path.display());
        Ok(Some(match place.kept {
            Some(kept) => kept.whole_length(place.length, meta.len()),
            None => meta.len(),
        }))
    }

    fn open_for_reading(&self, index: usize) -> anyhow::Result<File> {
        // Held while opening, so that a rename (`sync_names`) does not move the file away.
        let mut places = self.places.lock();
        let place = places
            .get_mut(index)
            .and_then(Option::as_mut)
            .context("no such file")?;
        if place.on_disk.is_none() {
            place.on_disk = self.find(place)?;
        }
        let path = place.on_disk.as_ref().context("the file is not there yet")?;
        File::open(path).with_context(|| format!("Could not open {}", path.display()))
    }

    /// Opens the file for writing. A file that was never there is created. One that was there
    /// and is gone (deleted or moved by hand) is made anew only `after_check`, which counted its
    /// pieces as missing; later they would pass for downloaded in a new empty file.
    fn open_for_writing(&self, index: usize, after_check: bool) -> anyhow::Result<File> {
        let mut places = self.places.lock();
        let place = places
            .get_mut(index)
            .and_then(Option::as_mut)
            .context("no such file")?;
        if place.on_disk.is_none() {
            place.on_disk = self.find(place)?;
        }
        let known = place.on_disk.is_some();
        let path = match &place.on_disk {
            Some(path) => path.clone(),
            None => {
                // A new file gets the ending while the option is on.
                let full = place.full();
                if place.kept.is_none() && self.incomplete_ext.load(Ordering::SeqCst) {
                    with_incomplete_ext(&full, &self.endings.lock().now)
                } else {
                    full
                }
            }
        };
        if !known || after_check {
            let dir = path.parent().context("bug: no parent")?;
            std::fs::create_dir_all(dir)
                .with_context(|| format!("Could not create {}", dir.display()))?;
        }
        // A download always resumes over its own files (`AddTorrentOptions::overwrite`).
        let file = match OpenOptions::new()
            .create(!known || after_check)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(e) if known && !after_check && e.kind() == std::io::ErrorKind::NotFound => {
                bail!(
                    "{} is gone from the disk. Check the files again to download it once more",
                    path.display()
                );
            }
            Err(e) => {
                return Err(e).with_context(|| format!("Could not open {}", path.display()));
            }
        };
        if let Some(kept) = place.kept {
            // Both ends have their place in it from the start: `length_on_disk` goes by its size.
            if file.metadata()?.len() < kept.stored() {
                file.set_len(kept.stored())?;
            }
            hide_kept_folder(&place.folder);
            place.on_disk = Some(path);
            return Ok(file);
        }
        #[cfg(windows)]
        if !place.preallocated {
            librqbit::storage::filesystem::mark_file_sparse(&file);
        }
        place.on_disk = Some(path);
        Ok(file)
    }

    fn written(&self, index: usize) {
        if let Some(unflushed) = self.unflushed.get(index) {
            unflushed.store(true, Ordering::Release);
        }
    }

    /// Brings what was written since the last call from Windows' cache to the disk itself. The
    /// saved list of checked pieces is written after it, so that after a power cut it never
    /// vouches for data that did not reach the disk.
    pub(crate) fn flush_data(&self) -> anyhow::Result<()> {
        let mut in_drive_cache = self.in_drive_cache.lock();
        let mut last = None;
        for index in 0..self.unflushed.len() {
            if self.send_to_drive(index, &mut in_drive_cache)? {
                last = Some(index);
            }
        }
        if *in_drive_cache {
            // One flush of any file empties the cache of the drive, which all of them share:
            // with many small files that costs a small part of a flush of each.
            let file = last
                .into_iter()
                .chain(0..self.unflushed.len())
                .find_map(|index| self.flush_handle(index).ok().flatten());
            match file {
                Some(file) => file.sync_data().context("Could not flush the drive's cache")?,
                // No file is left there, or each is in use in a way that does not let us.
                None => bail!("Could not flush the drive's cache"),
            }
            *in_drive_cache = false;
        }
        Ok(())
    }

    /// Sends what was written to the file to its drive. False when there was nothing to send.
    fn send_to_drive(&self, index: usize, in_drive_cache: &mut bool) -> anyhow::Result<bool> {
        if !self.unflushed[index].swap(false, Ordering::AcqRel) {
            return Ok(false);
        }
        match self.flush_handle(index).and_then(|file| match file {
            Some(file) => Ok(Some(send_to_drive(&file)?)),
            None => Ok(None),
        }) {
            Ok(None) => Ok(false),
            Ok(Some(())) => {
                *in_drive_cache = true;
                Ok(true)
            }
            Err(e) => {
                self.unflushed[index].store(true, Ordering::Release);
                Err(e).context("Could not flush the downloaded data to the disk")
            }
        }
    }

    /// A handle of its own to flush the file with, so that reads, writes and a pause do not wait
    /// for the disk. None when the file is gone: the next check finds that.
    fn flush_handle(&self, index: usize) -> anyhow::Result<Option<File>> {
        if let Some(slots) = self.open.lock().upgrade()
            && let Some(slot) = slots.get(index)
            && let Slot::Open {
                file,
                writable: true,
            } = &*slot.read()
        {
            return Ok(Some(file.try_clone()?));
        }
        // Flushing any handle flushes all the cached data of the file.
        let places = self.places.lock();
        let Some(path) = places
            .get(index)
            .and_then(Option::as_ref)
            .and_then(|p| p.on_disk.as_ref())
        else {
            return Ok(None);
        };
        match OpenOptions::new().write(true).open(path) {
            Ok(file) => Ok(Some(file)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("Could not open {}", path.display())),
        }
    }

    /// The complete files still open for writing. `progress` is the bytes each file has.
    pub(crate) fn to_settle(&self, progress: &[u64]) -> Vec<usize> {
        let Some(slots) = self.open.lock().upgrade() else {
            return Vec::new();
        };
        let mut places = self.places.lock();
        let (mut writable, mut busy) = (Vec::new(), false);
        for (index, (place, have)) in places.iter().zip(progress).enumerate() {
            if let (Some(place), Some(slot)) = (place, slots.get(index))
                && *have >= place.length
            {
                match slot.try_read() {
                    Some(slot) if matches!(*slot, Slot::Open { writable: true, .. }) => {
                        writable.push(index);
                    }
                    Some(_) => {}
                    None => busy = true,
                }
            }
        }
        if busy || !writable.is_empty() {
            places.in_order = None;
        }
        writable
    }

    /// Closes these complete files; they open again for reading. While a program holds a file
    /// open for writing, Windows does not run it, mount it, or give it to a program that wants
    /// it unchanged. Waits for the disk: not on an async thread.
    pub(crate) fn settle(&self, files: &[usize]) {
        if self.settling.swap(true, Ordering::AcqRel) {
            return;
        }
        for &index in files {
            let sent = self.send_to_drive(index, &mut self.in_drive_cache.lock());
            if let Err(e) = sent {
                tracing::debug!("{e:#}");
                continue;
            }
            let Some(slots) = self.open.lock().upgrade() else {
                break;
            };
            if let Some(slot) = slots.get(index) {
                let mut slot = slot.write();
                if matches!(*slot, Slot::Open { writable: true, .. })
                    && !self.unflushed[index].load(Ordering::Acquire)
                {
                    *slot = Slot::Shut;
                }
            }
        }
        self.settling.store(false, Ordering::Release);
    }

    /// Gives every file the name it should have now: its name and the ending (`Endings::now`)
    /// while it is incomplete and the option is on, its own name otherwise. `progress` is the
    /// bytes each file has. Returns what could not be renamed.
    #[cfg(test)]
    pub(crate) fn sync_names(&self, progress: &[u64]) -> Vec<String> {
        self.sync_names_but(progress, |_| false)
    }

    /// `sync_names`, the files `keep` names left with the name they have. When nothing is left to do
    /// `in_order` says so from now on.
    pub(crate) fn sync_names_but(
        &self,
        progress: &[u64],
        keep: impl Fn(usize) -> bool,
    ) -> Vec<String> {
        let mut problems = Vec::new();
        let mut places = self.places.lock();
        let ext = self.incomplete_ext.load(Ordering::SeqCst);
        let suffix = self.endings.lock().now.clone();
        let mut kept_back = false;
        for (index, place) in places.iter_mut().enumerate() {
            let Some(place) = place.as_mut().filter(|p| p.kept.is_none()) else {
                continue;
            };
            let Some(current) = &place.on_disk else {
                continue;
            };
            let Some(&have) = progress.get(index).filter(|_| !keep(index)) else {
                kept_back = true;
                continue;
            };
            let unfinished = ext && have < place.length;
            if !unfinished && place.is_full(current) || place.is_aside() {
                continue;
            }
            // In its own folder: a file kept elsewhere for now is never pulled back by a rename.
            let full = place.full();
            let wanted = if unfinished {
                with_incomplete_ext(&full, &suffix)
            } else {
                full
            };
            if *current == wanted {
                continue;
            }
            if std::fs::symlink_metadata(&wanted).is_ok() {
                problems.push(format!(
                    "Could not rename {}: {} already exists",
                    current.display(),
                    wanted.display()
                ));
                continue;
            }
            match rename_noreplace(current, &wanted) {
                Ok(()) => {
                    place.on_disk = Some(wanted);
                    self.mark_changed();
                }
                Err(e) => problems.push(format!(
                    "Could not rename {} to {}: {e}",
                    current.display(),
                    wanted.display()
                )),
            }
        }
        places.in_order = (problems.is_empty() && !kept_back).then(|| progress.iter().sum());
        problems
    }

    /// Moves file `index` to `rel` inside its folder, on disk too (keeping its ending, if it has
    /// one). The storage may not have opened it yet (a paused or queued download
    /// after a restart): then whichever of its names is on disk moves. Returns the old and the
    /// new place on disk when a file was moved.
    pub(crate) fn rename(
        &self,
        index: usize,
        rel: &Path,
    ) -> anyhow::Result<Option<(PathBuf, PathBuf)>> {
        let mut places = self.places.lock();
        let endings = self.endings.lock().clone();
        let place = places
            .get_mut(index)
            .and_then(Option::as_mut)
            .context("No such file in the torrent")?;
        if place.kept.is_some() {
            // What is kept of a deleted file is named by the torrent, not by the file.
            return Ok(None);
        }
        let moved = match place.on_disk.clone() {
            Some(current) => {
                let full = place.folder.join(rel);
                let target = match ending_of(&current, &place.full(), &endings) {
                    Some(ending) => with_incomplete_ext(&full, ending),
                    None => full,
                };
                rename_file(&current, &target)?;
                place.on_disk = Some(target.clone());
                Some((current, target))
            }
            None => {
                let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
                for (from, to) in names_of(&place.full(), &endings)
                    .into_iter()
                    .zip(names_of(&place.folder.join(rel), &endings))
                {
                    if std::fs::symlink_metadata(&from).is_err() {
                        continue;
                    }
                    if let Err(e) = rename_file(&from, &to) {
                        for (from, to) in moved.iter().rev() {
                            let _ = rename_noreplace(to, from);
                        }
                        return Err(e);
                    }
                    moved.push((from, to));
                }
                moved.into_iter().next()
            }
        };
        place.rel = rel.to_owned();
        self.mark_changed();
        Ok(moved)
    }
}

/// Another ending of unfinished files (issue #37, `engine/endings.rs`).
impl DiskLayout {
    pub(crate) fn endings(&self) -> Endings {
        self.endings.lock().clone()
    }

    /// Whether `chosen` is to be offered to this download: it has another ending, and did not
    /// refuse this one.
    pub(crate) fn wants_ending(&self, chosen: &str) -> bool {
        self.endings.lock().now != chosen && self.refused.lock().as_deref() != Some(chosen)
    }

    /// It has files the ending is for. Of a `finished` download those are only skipped files
    /// that are on the disk in part.
    pub(crate) fn has_unfinished(&self, progress: &[u64], finished: bool) -> bool {
        self.places.lock().iter().zip(progress).any(|(place, have)| {
            place.as_ref().is_some_and(|p| {
                p.kept.is_none()
                    && !p.is_aside()
                    && *have < p.length
                    && (!finished || p.on_disk.is_some())
            })
        })
    }

    pub(crate) fn refuse_ending(&self, chosen: &str) {
        *self.refused.lock() = Some(chosen.to_owned());
    }

    /// The first file in the download's folders that has a name one of its own files would get
    /// with `ending` and is not that file: with it there, the ending cannot be taken, for the
    /// two would be one name.
    pub(crate) fn in_the_way_of(&self, ending: &str) -> anyhow::Result<Option<PathBuf>> {
        for place in self.places.lock().iter().flatten().filter(|p| p.kept.is_none()) {
            let name = with_incomplete_ext(&place.full(), ending);
            if place.on_disk.as_ref() == Some(&name) {
                continue;
            }
            match std::fs::symlink_metadata(&name) {
                Ok(_) => return Ok(Some(name)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(e).with_context(|| format!("Could not check {}", name.display()));
                }
            }
        }
        Ok(None)
    }

    /// The endings from now on. No file is renamed here: `sync_names` does it, and until then a
    /// file is found by any of them.
    pub(crate) fn set_endings(&self, endings: Endings) {
        // Not while a name is looked for or a file is renamed.
        let mut places = self.places.lock();
        places.in_order = None;
        *self.endings.lock() = endings;
    }

    /// No file of the download has an ending from before (`Endings::before`) any more. One deleted
    /// from the disk (issue #34) may come back out of the Recycle Bin with the ending it had then.
    pub(crate) fn past_endings_gone(&self) -> bool {
        let places = self.places.lock();
        if places.iter().flatten().any(|p| p.kept.is_some() && !p.apart) {
            return false;
        }
        let endings = self.endings.lock();
        places.iter().flatten().filter(|p| !p.apart).all(|place| {
            let full = place.full();
            endings.before.iter().all(|e| {
                let name = with_incomplete_ext(&full, e);
                place.on_disk.as_ref() != Some(&name)
                    && (place.on_disk.is_some()
                        || std::fs::symlink_metadata(&name)
                            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound))
            })
        })
    }
}

/// Folders a rename into acts as if they were on another drive: the copy is tested so.
#[cfg(test)]
pub(crate) static OTHER_DRIVE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Files in another folder than the torrent's (`Seed::split`).
impl DiskLayout {
    /// Moves file `index` from `src` to `dst`, which is in `folder`, while nothing can open it
    /// by its old name: a complete file going to its place while the download goes on. Its
    /// handle stays good (the same file). False, and nothing done, when the two are on
    /// different drives: then it is copied, and `moved_to` points here at the copy.
    pub(crate) fn rename_to(
        &self,
        index: usize,
        src: &Path,
        dst: &Path,
        folder: &Path,
    ) -> anyhow::Result<bool> {
        let mut places = self.places.lock();
        let endings = self.endings.lock().clone();
        let place = places
            .get_mut(index)
            .and_then(Option::as_mut)
            .context("No such file in the torrent")?;
        // By its own name, or by the name of a file not complete when nothing writes it.
        let full = place.full();
        let ending = ending_of(src, &full, &endings);
        ensure!(
            place.on_disk.as_deref().is_none_or(|p| p == src) && (src == full || ending.is_some()),
            "{} is not where the download has it",
            src.display()
        );
        let place_there = folder.join(&place.rel);
        ensure!(
            dst == match ending {
                Some(ending) => with_incomplete_ext(&place_there, ending),
                None => place_there,
            },
            "bug: {} is not the place of {}",
            dst.display(),
            src.display()
        );
        if let Some(dir) = dst.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("Could not create {}", dir.display()))?;
        }
        #[cfg(test)]
        if OTHER_DRIVE.lock().iter().any(|d| dst.starts_with(d)) {
            return Ok(false);
        }
        match rename_noreplace(src, dst) {
            Ok(()) => {
                place.folder = folder.to_owned();
                place.on_disk = Some(dst.to_owned());
                self.mark_changed();
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                bail!("{} already exists", dst.display())
            }
            Err(e) => Err(e).with_context(|| format!("Could not move {}", src.display())),
        }
    }

    /// File `index` is read from `dst` in `folder` from now on: a copy of the one it was. The
    /// handle of the old one is closed; the next read opens the copy.
    pub(crate) fn moved_to(&self, index: usize, dst: &Path, folder: &Path) {
        // A copy: its bytes were never hashed (issue #21). Counted before the switch, and again
        // with the old handle shut, so no read of the copy passes for one of the original.
        self.mark_changed();
        {
            let mut places = self.places.lock();
            if let Some(place) = places.get_mut(index).and_then(Option::as_mut) {
                place.folder = folder.to_owned();
                place.on_disk = Some(dst.to_owned());
            }
        }
        if let Some(slots) = self.open.lock().upgrade()
            && let Some(slot) = slots.get(index)
        {
            let mut slot = slot.write();
            if matches!(*slot, Slot::Open { .. }) {
                *slot = Slot::Shut;
            }
            self.mark_changed();
        } else {
            self.mark_changed();
        }
    }

    /// The complete files with their final name in a folder other than `home`, with that
    /// folder. `progress` is the bytes each file has.
    pub(crate) fn complete_elsewhere(&self, progress: &[u64], home: &Path) -> Vec<(usize, PathBuf)> {
        self.places
            .lock()
            .iter()
            .enumerate()
            .filter_map(|(index, place)| {
                let place = place.as_ref()?;
                let have = *progress.get(index)?;
                (have >= place.length
                    && place.kept.is_none()
                    && place.folder != home
                    && place.on_disk.as_ref() == Some(&place.full()))
                .then(|| (index, place.folder.clone()))
            })
            .collect()
    }

    /// Files not on disk yet are to be made in `folder`. Refused when one is on the disk in
    /// either place: then nothing changes. One whose place is `folder` already stays as it is.
    pub(crate) fn place_new(&self, files: &[usize], folder: &Path) -> anyhow::Result<()> {
        let mut places = self.places.lock();
        for &index in files {
            let Some(place) = places.get(index).and_then(Option::as_ref) else {
                continue;
            };
            if place.folder == folder {
                continue;
            }
            let there = Place {
                folder: folder.to_owned(),
                rel: place.rel.clone(),
                length: place.length,
                kept: place.kept,
                apart: place.apart,
                on_disk: None,
                preallocated: false,
            };
            for at in [place, &there] {
                ensure!(
                    place.on_disk.is_none() && self.find(at)?.is_none(),
                    "{} is on the disk already",
                    at.full().display()
                );
            }
        }
        for &index in files {
            if let Some(place) = places.get_mut(index).and_then(Option::as_mut) {
                place.folder = folder.to_owned();
            }
        }
        self.mark_changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
