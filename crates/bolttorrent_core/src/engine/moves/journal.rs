//! Write-ahead manifest for one download. seeds.json is the commit point. If it
//! still names the source, only verified files missing there are moved back.
//!
//! A move that cannot be finished or undone (a drive is away, a file was replaced meanwhile)
//! does not keep the program from starting: its download waits with an error that names both
//! folders (`Shared::hold_move`), and what the user does with it decides.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
};

fn yes() -> bool {
    true
}

/// How a file is told from another one: by its volume and number where the file system keeps
/// one for each file, else by its size and time.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(in crate::engine) struct Stamp {
    volume: u64,
    id: u64,
    bytes: u64,
    modified: SystemTime,
    /// False on FAT, exFAT and network drives, where the number of a file can change when it
    /// is renamed or the drive is connected again.
    #[serde(default = "yes")]
    lasting_id: bool,
}

impl Stamp {
    pub(super) fn read(file: &File) -> std::io::Result<Self> {
        let meta = file.metadata()?;
        #[cfg(windows)]
        let (volume, id, lasting_id) = {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::{
                BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
                GetVolumeInformationByHandleW,
            };
            /// winnt.h: the numbers of files are lasting enough to open files by them.
            const FILE_SUPPORTS_OPEN_BY_FILE_ID: u32 = 0x0100_0000;
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            // SAFETY: the File owns the live handle and info is writable throughout the call.
            if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut flags = 0;
            // SAFETY: the handle is live, `flags` is writable, the rest is not asked for.
            let known = unsafe {
                GetVolumeInformationByHandleW(
                    file.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut flags,
                    std::ptr::null_mut(),
                    0,
                )
            } != 0;
            (
                u64::from(info.dwVolumeSerialNumber),
                (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
                known && flags & FILE_SUPPORTS_OPEN_BY_FILE_ID != 0,
            )
        };
        #[cfg(unix)]
        let (volume, id, lasting_id) = {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino(), true)
        };
        Ok(Self {
            volume,
            id,
            bytes: meta.len(),
            modified: meta.modified()?,
            lasting_id,
        })
    }

    pub(in crate::engine) fn at(path: &Path) -> anyhow::Result<Option<Self>> {
        match fs::symlink_metadata(path) {
            Err(e) if super::super::paths::is_absent(&e) => Ok(None),
            Err(e) => Err(e.into()),
            Ok(m) => {
                ensure!(m.is_file(), "Not a regular file: {}", path.display());
                Ok(Some(Self::read(&File::open(path)?)?))
            }
        }
    }

    /// The same file. Its time may have changed: Windows changes it when a Mark-of-the-Web is
    /// written, for one.
    fn same_file(&self, other: &Self) -> bool {
        self.volume == other.volume
            && self.bytes == other.bytes
            && if self.lasting_id && other.lasting_id {
                self.id == other.id
            } else {
                // FAT keeps times to two seconds.
                let (a, b) = (self.modified, other.modified);
                a.duration_since(b)
                    .or_else(|_| b.duration_since(a))
                    .is_ok_and(|d| d <= Duration::from_secs(2))
            }
    }

    /// The same file, not written to since.
    pub(in crate::engine) fn unchanged(&self, other: &Self) -> bool {
        self.same_file(other) && self.modified == other.modified
    }
}

#[derive(Serialize, Deserialize)]
struct Entry {
    rel: PathBuf,
    original: Stamp,
    /// The folder it moves from when that is not the move's `from`: a download whose files were
    /// in two folders (`Seed::split`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<Origin>,
    /// The torrent's file it is, in a move of some files only (`Journal::files`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<usize>,
}

/// A folder a file moves from, with the volume that held it when the move began.
#[derive(Clone, Serialize, Deserialize)]
struct Origin {
    folder: PathBuf,
    volume: u64,
}

/// A file a move is to take (`Journal::begin_with`).
pub(in crate::engine) struct Planned {
    /// Its path inside the folders, with the name it has on disk.
    pub rel: PathBuf,
    /// The folder it is in, when that is not the move's `from`.
    pub from: Option<PathBuf>,
    /// The torrent's file it is: needed by a move of some files only.
    pub file: Option<usize>,
}

/// A drive of the move is not there (or another disk has its letter): everything may still be
/// well once it is connected again.
#[derive(Debug)]
pub(in crate::engine) struct DriveAway(String);

impl DriveAway {
    pub(in crate::engine) fn new(text: String) -> Self {
        Self(text)
    }
}

impl std::fmt::Display for DriveAway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DriveAway {}

/// A drive letter can be reused by an entirely different disk between launches.
/// Record the volume hosting each folder, including when a new folder has no files.
pub(in crate::engine) fn volume(path: &Path) -> anyhow::Result<u64> {
    let existing = path
        .ancestors()
        .find(|p| p.is_dir())
        .context("Drive unavailable")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
        let dir = File::options()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(existing)?;
        Ok(Stamp::read(&dir)?.volume)
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(existing.metadata()?.dev())
    }
}

/// What is left to do for a move found at the start, or one that failed.
enum Step {
    Move {
        entry: usize,
        src: PathBuf,
        dst: PathBuf,
        stamp: Stamp,
    },
    /// Our own copy of a file that is safe in its place.
    DropCopy { path: PathBuf, stamp: Stamp },
}

#[derive(Serialize, Deserialize)]
pub(super) struct Journal {
    hash: String,
    operation: u64,
    volumes: [u64; 2],
    from: PathBuf,
    to: PathBuf,
    entries: Vec<Entry>,
    /// A move of these files of the download only, saved once the list has them in `to`
    /// (`Seed::file_folder`). None: of the whole download, saved once its folder is `to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    files: Option<BTreeSet<usize>>,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    pub(super) share: Arc<MoveShare>,
}

pub(in crate::engine) fn path_of(data: &Path, hash: &str) -> PathBuf {
    data.join("moves").join(format!("{hash}.json"))
}

/// The extension of a manifest set aside (`Journal::set_aside`): `<hash>.<operation>.left`.
const LEFT: &str = "left";

/// An original of a moved file that is still in its old folder after the move was saved.
pub(in crate::engine) struct Kept {
    pub(in crate::engine) path: PathBuf,
    /// Why it is there.
    pub(in crate::engine) why: String,
    /// Whether deleting it later may work (another program has it open, its drive is away);
    /// else it is not known for the moved original any more, and is not deleted.
    pub(in crate::engine) again: bool,
}

impl Kept {
    fn again(path: PathBuf, why: String) -> Self {
        Self {
            path,
            why,
            again: true,
        }
    }
}

/// Why the original of an entry is not deleted now (`Journal::drop_originals_but`).
enum Spare {
    /// It stays, for this reason; whether deleting it later may work (`Kept::again`).
    Stays(String, bool),
    /// A file of Air or of a download in the list now: none of the move's business any more.
    Theirs,
}

/// What is kept of a download taken off the list while what a move of its files left waits to
/// go (`hand_over`), in `<hash>.removed` beside its manifests: its name for the events, and
/// whether its files were deleted with it at the user's word.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(in crate::engine) struct Removed {
    pub(in crate::engine) name: String,
    pub(in crate::engine) files: bool,
    /// The originals that were its data then (`originals_without_copies`), its files put into
    /// the Recycle Bin: they go there too. Any other original deleted with its files is a
    /// second copy of one that went, and goes for good.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::engine) recycle: Vec<PathBuf>,
}

/// The extension of the file `Removed` is kept in.
const REMOVED: &str = "removed";

fn removed_path(data: &Path, hash: &str) -> PathBuf {
    data.join("moves").join(format!("{hash}.{REMOVED}"))
}

/// Whether a manifest of the download is there: its own, or one set aside.
fn has_manifests(data: &Path, hash: &str) -> bool {
    path_of(data, hash).try_exists().unwrap_or(true)
        || left_records(data).iter().any(|(of, _)| of == hash)
}

/// A download taken off the list (the list without it is saved): what is kept of it for the
/// manifests its moves left, when there are any (`Journal::settle_removed`). Returns whether
/// there are.
pub(in crate::engine) fn hand_over(data: &Path, hash: &str, removed: &Removed) -> anyhow::Result<bool> {
    if !has_manifests(data, hash) {
        return Ok(false);
    }
    crate::store::save_json(&removed_path(data, hash), removed)?;
    Ok(true)
}

/// `Removed` of a download, or (none kept: it went before it was written) nothing known of it,
/// its files not deleted.
pub(in crate::engine) fn removed_of(data: &Path, hash: &str) -> Removed {
    fs::read(removed_path(data, hash))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// The originals the moves of single files of a download left (its manifest and those set
/// aside) that are its data: their copies are not where the moves put them (deleted or moved by
/// hand, or on a drive that is away). One that cannot be looked at counts as such.
pub(in crate::engine) fn originals_without_copies(data: &Path, hash: &str) -> Vec<PathBuf> {
    let own = read(&path_of(data, hash)).ok().filter(|j| j.files.is_some());
    let left = left_records(data)
        .into_iter()
        .filter(|(of, _)| of == hash)
        .filter_map(|(_, path)| read_left(&path).ok());
    let mut found = Vec::new();
    for journal in own.into_iter().chain(left) {
        for (i, entry) in journal.entries.iter().enumerate() {
            let src = journal.source(entry).join(&entry.rel);
            let original = match Stamp::at(&src) {
                Ok(Some(now)) => now.same_file(&entry.original),
                Ok(None) => false,
                Err(_) => true,
            };
            let copied = match Stamp::at(&journal.to.join(&entry.rel)) {
                Ok(Some(copy)) => journal.our_copy(i, true, &copy).unwrap_or(false),
                _ => false,
            };
            if original && !copied {
                found.push(src);
            }
        }
    }
    found
}

/// `Removed` of a download goes with its last manifest.
fn forget_removed(data: &Path, hash: &str) {
    if !has_manifests(data, hash) {
        let _ = fs::remove_file(removed_path(data, hash));
    }
}

impl Journal {
    /// A move of all these files from `from`, as the moves before `begin_with` were written.
    #[cfg(test)]
    pub(super) fn begin(
        data: &Path,
        hash: &str,
        from: &Path,
        to: &Path,
        files: &[(PathBuf, u64)],
    ) -> anyhow::Result<Self> {
        let planned: Vec<Planned> = files
            .iter()
            .map(|(rel, _)| Planned {
                rel: rel.clone(),
                from: None,
                file: None,
            })
            .collect();
        Self::begin_with(data, hash, from, to, &planned, None)
    }

    /// Writes down a move of the files that are on disk (the others have nothing to move), each
    /// from `from` or from a folder of its own; of the whole download, or of `files` only.
    pub(in crate::engine) fn begin_with(
        data: &Path,
        hash: &str,
        from: &Path,
        to: &Path,
        planned: &[Planned],
        files: Option<BTreeSet<usize>>,
    ) -> anyhow::Result<Self> {
        let path = path_of(data, hash);
        ensure!(!path.try_exists()?, "A previous move still needs recovery");
        let mut entries = Vec::new();
        let mut volumes: HashMap<PathBuf, u64> = HashMap::new();
        for p in planned {
            ensure!(
                files.is_none() || p.file.is_some(),
                "bug: a move of single files without the file"
            );
            let source = p.from.as_deref().unwrap_or(from);
            if let Some(original) = Stamp::at(&source.join(&p.rel))? {
                ensure!(
                    !to.join(&p.rel).try_exists()?,
                    "Destination already exists: {}",
                    to.join(&p.rel).display()
                );
                let origin = match &p.from {
                    Some(folder) => {
                        let id = match volumes.get(folder) {
                            Some(id) => *id,
                            None => {
                                let id = volume(folder)?;
                                volumes.insert(folder.clone(), id);
                                id
                            }
                        };
                        Some(Origin {
                            folder: folder.clone(),
                            volume: id,
                        })
                    }
                    None => None,
                };
                entries.push(Entry {
                    rel: p.rel.clone(),
                    original,
                    origin,
                    file: p.file,
                });
            }
        }
        let plan = Self {
            hash: hash.into(),
            operation: rand::random(),
            volumes: [volume(from)?, volume(to)?],
            from: from.into(),
            to: to.into(),
            entries,
            files,
            path,
            share: Arc::default(),
        };
        plan.ensure_room()?;
        fs::create_dir_all(data.join("moves"))?;
        crate::store::save_json(&plan.path, &plan)?;
        Ok(plan)
    }

    /// The folder `entry` moves from.
    fn source<'a>(&'a self, entry: &'a Entry) -> &'a Path {
        entry.origin.as_ref().map_or(&self.from, |o| &o.folder)
    }

    /// Whether some file goes to another drive: copied, which takes long.
    pub(super) fn crosses_volumes(&self) -> bool {
        self.entries.iter().any(|e| {
            e.origin.as_ref().map_or(self.volumes[0], |o| o.volume) != self.volumes[1]
        })
    }

    /// Refuses a move to another drive that has no room for it, before the first file is
    /// copied.
    fn ensure_room(&self) -> anyhow::Result<()> {
        let needed = self.entries.iter().fold(0u64, |sum, e| {
            if e.origin.as_ref().map_or(self.volumes[0], |o| o.volume) == self.volumes[1] {
                // Renamed on its drive.
                return sum;
            }
            sum.saturating_add(crate::disk::room_taken(&self.source(e).join(&e.rel), e.original.bytes))
        });
        if needed == 0 {
            return Ok(());
        }
        // The folder may not exist yet.
        let free = self.to.ancestors().find_map(crate::disk::free_room);
        if let Some(free) = free
            && free < needed
        {
            bail!(
                "Not enough room in {} ({} needed, {} free)",
                self.to.display(),
                crate::disk::size_text(needed),
                crate::disk::size_text(free)
            );
        }
        Ok(())
    }

    // A rename keeps its file ID. A copy gets a new ID, recorded before publication. Named by
    // the move, not by the manifest's file: a manifest set aside keeps them (`set_aside`).
    pub(super) fn receipt(&self, n: usize, forward: bool) -> PathBuf {
        self.path.with_file_name(format!(
            "{}.{}.{n}.{}",
            self.hash,
            self.operation,
            if forward { "out" } else { "back" }
        ))
    }

    /// Whether `stamp`, found in the old folder (`at_new` false) or the new one, is the file
    /// that was to be moved, or the copy made of it there.
    fn ours(&self, n: usize, at_new: bool, stamp: &Stamp) -> anyhow::Result<bool> {
        Ok(stamp.same_file(&self.entries[n].original) || self.our_copy(n, at_new, stamp)?)
    }

    fn our_copy(&self, n: usize, at_new: bool, stamp: &Stamp) -> anyhow::Result<bool> {
        let proof = self.receipt(n, at_new);
        if !proof.try_exists()? {
            return Ok(false);
        }
        Ok(serde_json::from_slice::<Stamp>(&fs::read(proof)?)?.same_file(stamp))
    }

    /// Whether the disks that had the new folder (`new`), or the old ones, when the move began
    /// are there.
    fn drive_is_back(&self, new: bool) -> Result<(), DriveAway> {
        let there = |folder: &Path, was: u64| match volume(folder) {
            Ok(now) if now == was => Ok(()),
            Ok(_) => Err(DriveAway(format!(
                "A different disk is mounted at {}",
                folder.display()
            ))),
            Err(e) => {
                tracing::debug!("{}: {e:#}", folder.display());
                Err(DriveAway(format!("{} is not connected", folder.display())))
            }
        };
        if new {
            return there(&self.to, self.volumes[1]);
        }
        there(&self.from, self.volumes[0])?;
        for origin in self.entries.iter().filter_map(|e| e.origin.as_ref()) {
            there(&origin.folder, origin.volume)?;
        }
        Ok(())
    }

    /// Moves every file to the new folder. A file there already is never replaced.
    pub(super) fn transfer(&self, name: &str) -> anyhow::Result<()> {
        let steps = self.preflight()?;
        self.run(steps, true, name)
    }

    /// What `transfer` does, each file checked before even one is changed.
    fn preflight(&self) -> anyhow::Result<Vec<Step>> {
        self.drive_is_back(false)?;
        self.drive_is_back(true)?;
        let mut steps = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
            let (src, dst) = (self.source(entry).join(&entry.rel), self.to.join(&entry.rel));
            ensure!(
                Stamp::at(&dst)?.is_none(),
                "File already exists: {}",
                dst.display()
            );
            let stamp = Stamp::at(&src)?
                .with_context(|| format!("File not found: {}", src.display()))?;
            ensure!(
                self.ours(i, false, &stamp)?,
                "File changed: {}",
                src.display()
            );
            steps.push(Step::Move {
                entry: i,
                src,
                dst,
                stamp,
            });
        }
        Ok(steps)
    }

    /// `transfer` of a move of single files while the download goes on (`moves/files.rs`): a
    /// file is renamed by the layout that reads it, which knows its new place at once; one that
    /// goes to another drive is copied and keeps its original until the list is saved
    /// (`drop_originals`). Returns the copies, which the layout is to read from now.
    pub(in crate::engine) fn transfer_live(
        &self,
        layout: Option<&crate::disk::DiskLayout>,
        name: &str,
    ) -> anyhow::Result<Vec<(usize, PathBuf)>> {
        let steps = self.preflight()?;
        let mut progress = MoveProgress {
            name,
            total: steps.iter().fold(0u64, |n, step| match step {
                Step::Move { stamp, .. } => n.saturating_add(stamp.bytes),
                Step::DropCopy { .. } => n,
            }),
            done: 0,
            logged: Instant::now(),
            share: &self.share,
        };
        let mut copies = Vec::new();
        for step in steps {
            let Step::Move {
                entry,
                src,
                dst,
                stamp,
            } = step
            else {
                continue;
            };
            let index = self.entries[entry]
                .file
                .context("bug: a file move without its file")?;
            ensure!(
                Stamp::at(&src)?.is_some_and(|now| now.same_file(&stamp)),
                "File changed: {}",
                src.display()
            );
            if let Some(dir) = dst.parent() {
                fs::create_dir_all(dir)
                    .with_context(|| format!("Could not create {}", dir.display()))?;
            }
            let renamed = match layout {
                Some(layout) => layout.rename_to(index, &src, &dst, &self.to)?,
                None => match crate::disk::rename_noreplace(&src, &dst) {
                    Ok(()) => true,
                    Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => false,
                    Err(e) => {
                        return Err(e).with_context(|| format!("Could not move {}", src.display()));
                    }
                },
            };
            if !renamed {
                copy_across(&src, &dst, &mut progress, Some(&self.receipt(entry, true)))?;
                copies.push((index, dst));
            }
            progress.done = progress.done.saturating_add(stamp.bytes);
            progress.report(0);
        }
        Ok(copies)
    }

    /// After the list was saved with the files in their new folder: the originals of the copies
    /// go, while each copy is there and the original is the file that was copied. Returns the
    /// originals that stay. One that could not be deleted (another program has it open) keeps
    /// the manifest, so that it is deleted later (`settle_saved`) and never left behind
    /// unaccounted for.
    pub(in crate::engine) fn drop_originals(&self) -> Vec<Kept> {
        self.drop_originals_but(&HashMap::new(), None)
    }

    /// `drop_originals` but for the entries in `spared` (`spared`, `spared_removed`). Of a
    /// download taken off the list with its files (`removed`) an original goes also when its copy
    /// is not there any more, its drive there; into the Recycle Bin when it was the download's
    /// data and its files went there (`Removed::recycle`).
    fn drop_originals_but(
        &self,
        spared: &HashMap<usize, Spare>,
        removed: Option<&Removed>,
    ) -> Vec<Kept> {
        let deleted = removed.is_some_and(|r| r.files);
        let mut kept = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
            let src = self.source(entry).join(&entry.rel);
            let now = match Stamp::at(&src) {
                Ok(Some(now)) => now,
                // A file renamed into place is not there any more.
                Ok(None) => continue,
                Err(e) => {
                    kept.push(Kept::again(src, format!("{e:#}")));
                    continue;
                }
            };
            if !now.same_file(&entry.original) {
                // Another file by that name: not this move's.
                continue;
            }
            match spared.get(&i) {
                Some(Spare::Stays(why, again)) => {
                    kept.push(Kept {
                        path: src,
                        why: why.clone(),
                        again: *again,
                    });
                    continue;
                }
                Some(Spare::Theirs) => {
                    tracing::info!(
                        "{} is a file of another torrent now: the move that left it does not \
                         delete it",
                        src.display()
                    );
                    continue;
                }
                None => {}
            }
            let copy = Stamp::at(&self.to.join(&entry.rel))
                .and_then(|copy| match copy {
                    Some(copy) => self.our_copy(i, true, &copy),
                    // Deleted with the download's files, as the user asked.
                    None => Ok(deleted && self.drive_is_back(true).is_ok()),
                });
            match copy {
                Ok(true) if removed.is_some_and(|r| r.recycle.contains(&src)) => {
                    // Nobody may be there to answer: what the bin cannot take stays.
                    let stays = crate::adding::recycle(std::slice::from_ref(&src), false).pop();
                    if let Some(stays) = stays {
                        let again = stays.why != crate::adding::UNFIT;
                        kept.push(Kept {
                            path: src,
                            why: stays.why,
                            again,
                        });
                    }
                }
                Ok(true) => match fs::remove_file(&src) {
                    Ok(()) => {}
                    Err(e) => {
                        tracing::debug!(
                            "The original of a moved file stays at {} for now: {e}",
                            src.display()
                        );
                        kept.push(Kept::again(src, e.to_string()));
                    }
                },
                Ok(false) => kept.push(match self.drive_is_back(true) {
                    // The copy's drive is away: it may be there again later.
                    Err(away) => Kept::again(src, away.to_string()),
                    Ok(()) => Kept {
                        path: src,
                        why: "its copy was renamed or moved since, so it is not deleted".into(),
                        again: false,
                    },
                }),
                Err(e) => kept.push(Kept::again(src, format!("{e:#}"))),
            }
        }
        kept
    }

    /// The entries whose original is not to be deleted now, with the reason and whether that may
    /// change (`Kept::again`): for good when the file has another name in the torrent now or
    /// the download has it in that folder again; for now while the path is Air's or another
    /// download's, or the torrent is not known.
    fn spared(&self, shared: &Shared, seed: &Seed) -> HashMap<usize, Spare> {
        let mut spared = HashMap::new();
        let meta = match shared.metainfo(&self.hash) {
            Ok(meta) => meta,
            Err(e) => {
                for i in 0..self.entries.len() {
                    spared.insert(i, Spare::Stays(format!("{e:#}"), true));
                }
                return spared;
            }
        };
        for (i, entry) in self.entries.iter().enumerate() {
            let Some(file) = entry.file else { continue };
            let named = meta.files.iter().find(|f| f.index == file).is_some_and(|f| {
                crate::disk::names_of(&f.path.iter().collect::<PathBuf>(), &meta.endings)
                    .contains(&entry.rel)
            });
            let source = self.source(entry);
            let (why, again) = if !named {
                ("the file has another name in the torrent now, so it is not deleted".to_owned(), false)
            } else if seed.file_folder(file) == source {
                ("the download has its file there again, so it is not deleted".to_owned(), false)
            } else {
                let only = crate::engine::paths::only_files(&meta, &[file].into());
                match shared.check_download_paths(source, &only) {
                    Ok(()) => continue,
                    Err(e) => (format!("{e:#}"), true),
                }
            };
            spared.insert(i, Spare::Stays(why, again));
        }
        spared
    }

    /// `spared` of a download taken off the list, whose torrent is not known any more: an
    /// original that is a file of Air or of a download in the list now (the same torrent added
    /// again too) is theirs.
    fn spared_removed(&self, shared: &Shared) -> HashMap<usize, Spare> {
        let mut spared = HashMap::new();
        for (i, entry) in self.entries.iter().enumerate() {
            match shared.owner_of_file(&self.source(entry).join(&entry.rel)) {
                Ok(None) => {}
                Ok(Some(_)) => {
                    spared.insert(i, Spare::Theirs);
                }
                Err(e) => {
                    spared.insert(i, Spare::Stays(format!("{e:#}"), true));
                }
            }
        }
        spared
    }

    /// `settle_saved` and `settle_left` of a download taken off the list: its originals go by
    /// what is on the disk (`spared_removed`): each while its copy is where the move put it, or
    /// was deleted with the download's files (`Removed::files`). The list does not tell any more
    /// whether the move was saved, but a copy a receipt vouches for is whole, and one that is
    /// not there with the files kept keeps its original. While one may still go the manifest is
    /// set aside, out of the way of the same torrent added again.
    fn settle_removed(mut self, shared: &Shared) -> anyhow::Result<Settled> {
        let removed = removed_of(&shared.data_dir, &self.hash);
        let kept = self.drop_originals_but(&self.spared_removed(shared), Some(&removed));
        if kept.iter().any(|k| k.again) {
            if self.path.extension().is_some_and(|x| x == "json") {
                self.set_aside()?;
            }
            return Ok(Settled {
                kept,
                record: Some(self.path),
                removed: Some(removed),
            });
        }
        self.clear()?;
        forget_removed(&shared.data_dir, &self.hash);
        Ok(Settled {
            kept,
            record: None,
            removed: Some(removed),
        })
    }

    /// Takes the manifest of a saved move of single files out of the way of the next move of
    /// the download, with its receipts, while originals of it stay that another program holds:
    /// they are deleted later from there (`settle_left`).
    pub(in crate::engine) fn set_aside(&mut self) -> anyhow::Result<()> {
        ensure!(self.files.is_some(), "bug: only a move of single files is set aside");
        let left = self.path.with_file_name(format!("{}.{}.{LEFT}", self.hash, self.operation));
        fs::rename(&self.path, &left)
            .with_context(|| format!("Could not rename {}", self.path.display()))?;
        self.path = left;
        Ok(())
    }

    /// `undo` of a move of single files while the download goes on: a file renamed into the new
    /// folder is renamed back by the layout that reads it, and one read from its copy is read
    /// from its original again before the copy goes. The download keeps running.
    pub(in crate::engine) fn undo_live(
        &self,
        layout: Option<&crate::disk::DiskLayout>,
        name: &str,
    ) -> anyhow::Result<()> {
        let Some(layout) = layout else {
            return self.undo(name);
        };
        for entry in &self.entries {
            let (Some(index), src) = (entry.file, self.source(entry).join(&entry.rel)) else {
                continue;
            };
            if layout.on_disk(index) == Some(self.to.join(&entry.rel))
                && Stamp::at(&src)?.is_some_and(|now| now.same_file(&entry.original))
            {
                layout.moved_to(index, &src, self.source(entry));
            }
        }
        let steps = self.plan(false, &BTreeSet::new())?;
        let mut rest = Vec::new();
        for step in steps {
            match step {
                Step::Move {
                    entry,
                    src,
                    dst,
                    stamp,
                } if self.entries[entry]
                    .file
                    .is_some_and(|index| layout.on_disk(index).as_ref() == Some(&src)) =>
                {
                    let index = self.entries[entry].file.unwrap_or_default();
                    ensure!(
                        Stamp::at(&src)?.is_some_and(|now| now.same_file(&stamp)),
                        "File changed: {}",
                        src.display()
                    );
                    let folder = self.source(&self.entries[entry]);
                    ensure!(
                        layout.rename_to(index, &src, &dst, folder)?,
                        "Could not move {} back",
                        src.display()
                    );
                }
                step => rest.push(step),
            }
        }
        self.run(rest, false, name)
    }

    /// Puts every file back where it was.
    pub(super) fn undo(&self, name: &str) -> anyhow::Result<()> {
        self.run(self.plan(false, &BTreeSet::new())?, false, name)
    }

    /// What brings the files into the folder seeds.json names: the new one when the move was
    /// `saved`, else the old one. Looks at every file before anything is changed: a detached
    /// drive must not be mistaken for an empty folder or for a successful rollback. The entries
    /// in `skip` are left as they are (`recovery`: renamed in the torrent since).
    fn plan(&self, saved: bool, skip: &BTreeSet<usize>) -> anyhow::Result<Vec<Step>> {
        self.drive_is_back(saved)?;
        let other_away = self.drive_is_back(!saved).err();
        let mut steps = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
            if skip.contains(&i) {
                continue;
            }
            let (home, other) = if saved {
                (self.to.as_path(), self.source(entry))
            } else {
                (self.source(entry), self.to.as_path())
            };
            let (here, there) = (home.join(&entry.rel), other.join(&entry.rel));
            let found = Stamp::at(&here)?;
            if let Some(away) = &other_away {
                // The file is in its place: what is on the other drive is not needed.
                match &found {
                    Some(found) if self.ours(i, saved, found)? => continue,
                    _ => return Err(DriveAway(away.0.clone()).into()),
                }
            }
            match (found, Stamp::at(&there)?) {
                (Some(found), None) => ensure!(
                    !saved || self.ours(i, true, &found)?,
                    "File changed: {}",
                    here.display()
                ),
                (Some(found), Some(copy)) => {
                    ensure!(
                        self.ours(i, saved, &found)?,
                        "File already exists or changed: {}",
                        here.display()
                    );
                    if !saved && self.our_copy(i, true, &copy)? {
                        steps.push(Step::DropCopy {
                            path: there,
                            stamp: copy,
                        });
                    } else if saved && self.files.is_some() && copy.same_file(&entry.original) {
                        // A move of single files keeps the original until the list is saved
                        // (`drop_originals`): the program stopped before it went.
                        steps.push(Step::DropCopy {
                            path: there,
                            stamp: copy,
                        });
                    }
                }
                (None, Some(stamp)) => {
                    ensure!(
                        self.ours(i, !saved, &stamp)?,
                        "File changed: {}",
                        there.display()
                    );
                    steps.push(Step::Move {
                        entry: i,
                        src: there,
                        dst: here,
                        stamp,
                    });
                }
                (None, None) => bail!("File missing from both folders: {}", entry.rel.display()),
            }
        }
        Ok(steps)
    }

    fn run(&self, steps: Vec<Step>, to_new: bool, name: &str) -> anyhow::Result<()> {
        let mut progress = MoveProgress {
            name,
            total: steps.iter().fold(0u64, |n, step| match step {
                Step::Move { stamp, .. } => n.saturating_add(stamp.bytes),
                Step::DropCopy { .. } => n,
            }),
            done: 0,
            logged: Instant::now(),
            share: &self.share,
        };
        let (moves, copies): (Vec<_>, Vec<_>) = steps
            .into_iter()
            .partition(|step| matches!(step, Step::Move { .. }));
        // The copies go last, when every original is known to be in its place.
        for step in moves.into_iter().chain(copies) {
            match step {
                Step::Move {
                    entry,
                    src,
                    dst,
                    stamp,
                } => {
                    ensure!(
                        Stamp::at(&src)?.is_some_and(|now| now.same_file(&stamp)),
                        "File changed: {}",
                        src.display()
                    );
                    move_file(&src, &dst, &mut progress, Some(&self.receipt(entry, to_new)))?;
                    progress.done = progress.done.saturating_add(stamp.bytes);
                    progress.report(0);
                }
                Step::DropCopy { path, stamp } => {
                    if Stamp::at(&path)?.is_some_and(|now| now.unchanged(&stamp))
                        && let Err(e) = fs::remove_file(&path)
                    {
                        tracing::warn!(
                            "A copy of an unfinished move stays at {}: {e}",
                            path.display()
                        );
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn clear(&self) -> anyhow::Result<()> {
        fs::remove_file(&self.path)?;
        // Most moves are on one volume and have no receipts. Avoid a pair of
        // failing filesystem operations per file in that common case.
        let prefix = format!("{}.{}.", self.hash, self.operation);
        if let Some(dir) = self.path.parent()
            && let Ok(entries) = fs::read_dir(dir)
        {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(tail) = name.to_str().and_then(|s| s.strip_prefix(&prefix)) else {
                    continue;
                };
                if let Some((index, "out" | "back")) = tail.split_once('.')
                    && index.parse::<usize>().is_ok_and(|i| i < self.entries.len())
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        Ok(())
    }

    /// Both folders, the one `seed` does not name first.
    fn other_folder(&self, seed: &Seed) -> PathBuf {
        if seed.folder == self.to {
            self.from.clone()
        } else {
            self.to.clone()
        }
    }

    /// Whether the list has the files in the new folder, the move's commit point: the
    /// download's folder for a whole move, the folder of each file for a move of single files.
    /// Refused when the list has them in neither place: the manifest is not about them.
    fn saved(&self, seed: &Seed) -> anyhow::Result<bool> {
        ensure!(seed.kind == Kind::Intake, "The saved folder has changed");
        let Some(files) = &self.files else {
            ensure!(
                seed.folder == self.from || seed.folder == self.to,
                "The saved folder has changed"
            );
            return Ok(seed.folder == self.to);
        };
        ensure!(!files.is_empty(), "Invalid move manifest");
        let moved = files.iter().filter(|&&i| seed.file_folder(i) == self.to).count();
        if moved == files.len() {
            return Ok(true);
        }
        ensure!(moved == 0, "The saved folder has changed");
        for entry in &self.entries {
            let file = entry.file.context("Invalid move manifest")?;
            ensure!(
                files.contains(&file) && seed.file_folder(file) == self.source(entry),
                "The saved folder has changed"
            );
        }
        Ok(false)
    }

    /// Whether `entry` of a move of single files is a file of the move that has another name in
    /// the torrent now: an older build let a file be renamed while the original of its saved move
    /// waited to go. The file itself is where the list has it, by its new name; nothing of the
    /// move is left to do for it but its original, which a copy no longer vouches for: it stays,
    /// and is named in the events when the manifest is ended (`spared`).
    fn renamed_since(&self, meta: &Metainfo, entry: &Entry) -> bool {
        let (Some(files), Some(index)) = (&self.files, entry.file) else {
            return false;
        };
        files.contains(&index)
            && meta.files.iter().any(|f| {
                f.index == index
                    && !crate::disk::names_of(&f.path.iter().collect::<PathBuf>(), &meta.endings)
                        .contains(&entry.rel)
            })
    }

    /// Checks that the manifest is about this download, and says what is left to do and
    /// whether the move was saved. A file renamed since a saved move of single files is left
    /// out (`renamed_since`).
    fn recovery(&self, shared: &Shared, seed: &Seed) -> anyhow::Result<(Vec<Step>, bool)> {
        let saved = self.saved(seed)?;
        let meta = shared.metainfo(&self.hash)?;
        let origins: Vec<&Path> = self
            .entries
            .iter()
            .filter_map(|e| e.origin.as_ref().map(|o| o.folder.as_path()))
            .collect();
        ensure!(
            self.from.is_absolute()
                && self.to.is_absolute()
                && path_key(&self.from)? != path_key(&self.to)?
                && origins.iter().all(|o| o.is_absolute()),
            "Invalid move roots"
        );
        for origin in &origins {
            ensure!(path_key(origin)? != path_key(&self.to)?, "Invalid move roots");
        }
        let mut allowed: HashSet<_> = meta
            .files
            .iter()
            .flat_map(|f| {
                let rel: PathBuf = f.path.iter().collect();
                crate::disk::names_of(&rel, &meta.endings).into_iter().map(|p| (p, f.index))
            })
            .collect();
        let mut renamed = BTreeSet::new();
        for (i, entry) in self.entries.iter().enumerate() {
            let known = match entry.file {
                Some(file) => allowed.remove(&(entry.rel.clone(), file)),
                None => {
                    let found = allowed.iter().find(|(p, _)| *p == entry.rel).cloned();
                    found.is_some_and(|key| allowed.remove(&key))
                }
            };
            if !known && saved && self.renamed_since(&meta, entry) {
                renamed.insert(i);
                continue;
            }
            ensure!(known, "Unknown file in move manifest");
        }
        let steps = self.plan(saved, &renamed)?;
        if !steps.is_empty() {
            // Something is to be changed: not through a link, nor in another torrent's files.
            shared.check_download_paths(&self.from, &meta)?;
            shared.check_download_paths(&self.to, &meta)?;
            for origin in origins {
                shared.check_download_paths(origin, &meta)?;
            }
        }
        Ok((steps, saved))
    }

    fn finish(&self, steps: Vec<Step>, saved: bool, seed: &Seed) -> anyhow::Result<()> {
        self.run(steps, saved, seed.shown_name())?;
        let origins = self.entries.iter().filter_map(|e| e.origin.as_ref().map(|o| &o.folder));
        for folder in [&self.from, &self.to].into_iter().chain(origins) {
            self.remove_half_copies(folder);
        }
        if saved && self.files.is_some() && !self.drop_originals().is_empty() {
            // An original another program holds stays on the record, deleted later
            // (`settle_saved`).
            return Ok(());
        }
        self.clear()
    }

    /// A copy that a power cut broke off in the middle still has its temporary name.
    fn remove_half_copies(&self, folder: &Path) {
        let dirs: HashSet<PathBuf> = self
            .entries
            .iter()
            .filter_map(|e| Some(folder.join(&e.rel).parent()?.to_owned()))
            .collect();
        for dir in dirs {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = entry.file_name();
                if name
                    .to_str()
                    .and_then(|n| n.strip_prefix(COPY_PREFIX))
                    .is_some_and(|n| n.len() == 6 && n.chars().all(|c| c.is_ascii_alphanumeric()))
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// A recovery that has files to copy from one drive to another, which can take long.
pub(in crate::engine) struct Unfinished {
    journal: Journal,
    steps: Vec<Step>,
    saved: bool,
    seed: Seed,
}

impl Unfinished {
    pub(in crate::engine) fn hash(&self) -> &str {
        &self.seed.info_hash
    }

    /// How far it is, for the rows.
    pub(in crate::engine) fn share(&self) -> Arc<MoveShare> {
        self.journal.share.clone()
    }

    /// Waits for the disks: not on an async thread.
    pub(in crate::engine) fn finish(self) -> anyhow::Result<()> {
        self.journal.finish(self.steps, self.saved, &self.seed)
    }
}

fn read(path: &Path) -> anyhow::Result<Journal> {
    let mut journal: Journal = serde_json::from_slice(&fs::read(path)?)
        .with_context(|| format!("Unreadable move manifest: {}", path.display()))?;
    ensure!(
        path.file_stem() == Some(journal.hash.as_ref()) && Id20::from_str(&journal.hash).is_ok(),
        "Invalid move manifest: {}",
        path.display()
    );
    path.clone_into(&mut journal.path);
    Ok(journal)
}

/// Recovers one move: at once when only names change, else the work comes back to be done by
/// the caller. The folders of the move are reserved while it lasts.
pub(super) fn recover(shared: &Shared, path: &Path) -> anyhow::Result<Option<Unfinished>> {
    let hash = path.file_stem().unwrap_or_default().to_string_lossy();
    let seed = shared.seed(&hash)?;
    let journal = read(path)?;
    let (steps, saved) = journal.recovery(shared, &seed)?;
    shared
        .moving
        .lock()
        .insert(seed.info_hash.clone(), journal.other_folder(&seed));
    if journal.crosses_volumes() && steps.iter().any(|s| matches!(s, Step::Move { .. })) {
        return Ok(Some(Unfinished {
            journal,
            steps,
            saved,
            seed,
        }));
    }
    journal.finish(steps, saved, &seed)?;
    shared.note_leftover(&seed.info_hash);
    Ok(None)
}

/// What is left of a saved move of single files (`settle_saved`, `settle_left`).
#[derive(Default)]
pub(in crate::engine) struct Settled {
    /// The originals that stay in their old folder.
    pub(in crate::engine) kept: Vec<Kept>,
    /// Where its manifest is now, while one of them may still go (`Kept::again`).
    pub(in crate::engine) record: Option<PathBuf>,
    /// The download is not in the list any more: what is known of it (`settle_removed`).
    pub(in crate::engine) removed: Option<Removed>,
}

/// Ends a saved move of single files whose manifest was left: the originals that could not be
/// deleted (`drop_originals`), or the manifest itself. While an original may still go the
/// manifest stays; with `let_go` it is set aside (`Journal::set_aside`), out of the way of the
/// download's next move. Of a download taken off the list meanwhile the originals go by what is
/// on the disk (`Journal::settle_removed`). Waits for the disk: not on an async thread.
pub(in crate::engine) fn settle_saved(
    shared: &Shared,
    hash: &str,
    let_go: bool,
) -> anyhow::Result<Settled> {
    let path = path_of(&shared.data_dir, hash);
    if !path.try_exists()? {
        return Ok(Settled::default());
    }
    let mut journal = read(&path)?;
    let Ok(seed) = shared.seed(hash) else {
        // Taken off the list meanwhile. A manifest of a whole move waits for the next start.
        if journal.files.is_none() {
            return Ok(Settled::default());
        }
        return journal.settle_removed(shared);
    };
    ensure!(
        journal.files.is_some() && journal.saved(&seed)?,
        "The move of {} was not saved",
        seed.shown_name()
    );
    let kept = journal.drop_originals_but(&journal.spared(shared, &seed), None);
    if !kept.iter().any(|k| k.again) {
        match journal.clear() {
            Ok(()) => return Ok(Settled { kept, ..Settled::default() }),
            // Nothing is left to do but the manifest cannot go: out of the way at least.
            Err(e) if let_go => {
                if journal.set_aside().is_err() {
                    return Err(e);
                }
            }
            Err(e) => return Err(e),
        }
    } else if let_go {
        journal.set_aside()?;
    }
    Ok(Settled {
        kept,
        record: Some(journal.path),
        removed: None,
    })
}

/// The manifests set aside (`Journal::set_aside`), with their downloads.
pub(in crate::engine) fn left_records(data: &Path) -> Vec<(String, PathBuf)> {
    let dir = data.join("moves");
    let mut found = Vec::new();
    for path in fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|x| x != LEFT) {
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some((hash, _)) = name.split_once('.') {
            found.push((hash.to_owned(), path.clone()));
        }
    }
    found
}

/// `Removed` of downloads none of whose manifests are left (the last one went before it was
/// written) goes. Call at the start.
pub(in crate::engine) fn tidy_removed(data: &Path) {
    for path in fs::read_dir(data.join("moves")).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.extension().is_some_and(|x| x == REMOVED)
            && let Some(hash) = path.file_stem().and_then(|s| s.to_str())
        {
            forget_removed(data, hash);
        }
    }
}

/// Deletes the originals a manifest set aside still names, now that another program may have
/// let them go: the manifest goes once none of them may. Of a download taken off the list they
/// go by what is on the disk (`Journal::settle_removed`). Waits for the disk: not on an async
/// thread.
pub(in crate::engine) fn settle_left(shared: &Shared, path: &Path) -> anyhow::Result<Settled> {
    if !path.try_exists()? {
        // Deleted by hand: nothing to do.
        return Ok(Settled::default());
    }
    let journal = read_left(path)?;
    let Ok(seed) = shared.seed(&journal.hash) else {
        return journal.settle_removed(shared);
    };
    let kept = journal.drop_originals_but(&journal.spared(shared, &seed), None);
    if kept.iter().any(|k| k.again) {
        return Ok(Settled {
            kept,
            record: Some(journal.path),
            removed: None,
        });
    }
    journal.clear()?;
    Ok(Settled { kept, ..Settled::default() })
}

/// A manifest set aside (`Journal::set_aside`).
fn read_left(path: &Path) -> anyhow::Result<Journal> {
    let mut journal: Journal = serde_json::from_slice(&fs::read(path)?)
        .with_context(|| format!("Unreadable move manifest: {}", path.display()))?;
    ensure!(
        journal.files.is_some()
            && Id20::from_str(&journal.hash).is_ok()
            && path.file_name().and_then(|n| n.to_str())
                == Some(&format!("{}.{}.{LEFT}", journal.hash, journal.operation)),
        "Invalid move manifest: {}",
        path.display()
    );
    path.clone_into(&mut journal.path);
    Ok(journal)
}

/// The folders of a move that could not be recovered: the old one, the new one.
pub(super) fn folders(shared: &Shared, hash: &str) -> Option<[PathBuf; 2]> {
    let journal = read(&path_of(&shared.data_dir, hash)).ok()?;
    Some([journal.from, journal.to])
}

/// Forgets the move: the user decided what to do with the download. The files stay where they
/// are, in both folders.
pub(super) fn give_up(shared: &Shared, hash: &str) -> anyhow::Result<()> {
    let path = path_of(&shared.data_dir, hash);
    match read(&path) {
        Ok(journal) => {
            tracing::warn!(
                "The move from {} to {} is not finished: files can be in both folders",
                journal.from.display(),
                journal.to.display()
            );
            journal.clear()
        }
        Err(_) => Ok(fs::remove_file(&path)?),
    }
}

/// Runs before either session opens any files. Returns the recoveries that have files to copy
/// between drives. A move that cannot be recovered holds only its own download.
pub(in crate::engine) fn recover_all(shared: &Shared) -> Vec<Unfinished> {
    let dir = shared.data_dir.join("moves");
    let mut unfinished = Vec::new();
    for path in fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let hash = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if shared.seed(&hash).is_err() {
            // Not in the list: taken off it while the original of a moved file waited to go,
            // or an older list was restored. A move of single files is set aside: its originals
            // go by what is on the disk (`Journal::settle_removed`). Any other is out of the way
            // of the next move of that torrent, kept for who looks for the files.
            if let Ok(mut journal) = read(&path)
                && journal.files.is_some()
                && journal.set_aside().is_ok()
            {
                tracing::info!(
                    "{} is about a torrent that is not in the list: set aside",
                    path.display()
                );
                continue;
            }
            tracing::warn!("{} is about a torrent that is not in the list", path.display());
            let _ = fs::rename(&path, path.with_extension("json.old"));
            continue;
        }
        match recover(shared, &path) {
            Ok(None) => {
                shared.moving.lock().remove(&hash);
            }
            Ok(Some(work)) => unfinished.push(work),
            Err(e) => shared.hold_move(&hash, e),
        }
    }
    unfinished
}
