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
#[cfg(not(target_family = "wasm"))]
use librqbit::{
    ManagedTorrentShared, TorrentMetadata,
    storage::{
        BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage,
        filesystem::{FilesystemStorageFactory, OurFileExt},
    },
};
use parking_lot::{Mutex, RwLock, RwLockWriteGuard};

use crate::{
    preflight::{DeletedFile, Metainfo, validate_component},
    rq::{KEPT_FOLDER, KeptEnds},
};

/// What qBittorrent appends to the name of a file that is not complete yet. Also the ending of
/// every download added before another could be chosen, and of every one brought over from
/// qBittorrent, until the chosen one takes its place (`engine/endings.rs`).
pub const INCOMPLETE_EXT: &str = ".!qB";

/// The longest ending of unfinished files that can be chosen, in UTF-16 units (Windows counts
/// those, 255 in a name, and the file's own name needs the rest).
pub const MAX_SUFFIX_UTF16: usize = 24;
/// The longest file name, in the same units.
const MAX_NAME_UTF16: usize = 255;

/// Endings that would let a double click run an unfinished file, or let a watched folder take
/// it for a torrent to add. Compared without case, with what follows the ending's last dot.
const RISKY_ENDINGS: &[&str] = &[
    "app", "appref-ms", "application", "bat", "cmd", "com", "command", "cpl", "desktop", "dll",
    "exe", "gadget", "hta", "inf", "ins", "isp", "jar", "js", "jse", "lnk", "magnet", "msc", "msi",
    "msp", "mst", "pif", "pkg", "ps1", "ps1xml", "psc1", "psm1", "reg", "scf", "scr", "sct", "sh",
    "shb", "sys", "torrent", "url", "vb", "vbe", "vbs", "website", "workflow", "ws", "wsc", "wsf",
    "wsh",
];

/// Endings of files people have: with one of them an unfinished file would pass for a finished
/// one, and would often be the name of another file next to it.
const REAL_ENDINGS: &[&str] = &[
    "7z", "aac", "ape", "apk", "ass", "avi", "bin", "bmp", "bz2", "cbr", "cbz", "cue", "deb",
    "djvu", "dmg", "doc", "docx", "epub", "fb2", "flac", "flv", "gif", "gz", "htm", "html", "ico",
    "idx", "img", "ini", "ipa", "iso", "jpeg", "jpg", "json", "log", "m2ts", "m4a", "m4b", "m4v",
    "mds", "mdf", "mka", "mkv", "mobi", "mov", "mp3", "mp4", "mpeg", "mpg", "nfo", "nrg", "odt",
    "ogg", "ogv", "opus", "pdf", "png", "psd", "py", "rar", "rpm", "rtf", "sfv", "srt", "ssa",
    "sub", "sup", "tar", "tgz", "tif", "tiff", "ts", "txt", "vob", "wav", "webm", "webp", "wma",
    "wmv", "wv", "xls", "xlsx", "xml", "xz", "zip", "zst",
];

/// Why `suffix` cannot be the ending of unfinished files: it must start with a dot, be short,
/// be a valid end of a file name on Windows and on a Mac, and must not turn the file into one
/// that runs, a shortcut, a torrent or what passes for a finished file. `.!qB`, `.!bt`, `.part`,
/// `.incomplete` are all fine.
pub fn validate_incomplete_suffix(suffix: &str) -> anyhow::Result<()> {
    // No ": " in these messages: the window translates them link by link at ": ".
    ensure!(
        suffix.starts_with('.'),
        "The ending of unfinished files must start with a dot"
    );
    let units = suffix.encode_utf16().count();
    ensure!(units >= 2, "Type the ending after the dot");
    ensure!(
        units <= MAX_SUFFIX_UTF16,
        "The ending of unfinished files can be {MAX_SUFFIX_UTF16} characters at most"
    );
    ensure!(
        !suffix.chars().any(|c| "\\/:*?\"<>|".contains(c)),
        "The ending cannot contain any of \\/:*?\"<>|"
    );
    ensure!(
        !suffix.chars().any(|c| c.is_control() || c.is_whitespace()),
        "The ending cannot contain spaces or control characters"
    );
    ensure!(
        !suffix.ends_with('.'),
        "The ending cannot end with a dot"
    );
    let last = suffix.rsplit('.').next().unwrap_or_default().to_lowercase();
    ensure!(
        !RISKY_ENDINGS.contains(&last.as_str()),
        "This ending would let an unfinished file run or open on a double click"
    );
    ensure!(
        !REAL_ENDINGS.contains(&last.as_str()),
        "Finished files have this ending. Choose one that no file has, such as .part"
    );
    Ok(())
}

/// `suffix` when it is a valid ending, `.!qB` otherwise (a record changed by hand must never
/// lead a name astray).
pub fn checked_suffix(suffix: Option<&str>) -> &str {
    match suffix {
        Some(s) if validate_incomplete_suffix(s).is_ok() => s,
        _ => INCOMPLETE_EXT,
    }
}

/// The endings of a download's unfinished files on disk (`Seed::endings`): the one they get, and
/// the ones some of them may still have, from before another was chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Endings {
    pub now: String,
    pub before: Vec<String>,
}

impl Default for Endings {
    fn default() -> Self {
        Self::only(INCOMPLETE_EXT)
    }
}

impl Endings {
    pub fn only(now: &str) -> Self {
        Self {
            now: now.to_owned(),
            before: Vec::new(),
        }
    }

    /// `next` from now on; the files may have any of the ones before until they are renamed.
    pub fn then(&self, next: &str) -> Self {
        let mut before = Vec::new();
        for s in self.all().chain(self.before.iter().map(String::as_str)) {
            if s != next && !before.iter().any(|b| b == s) {
                before.push(s.to_owned());
            }
        }
        Self {
            now: next.to_owned(),
            before,
        }
    }

    pub fn all(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.now.as_str()).chain(self.before.iter().map(String::as_str))
    }
}

/// `path` with `suffix` appended to its file name.
pub(crate) fn with_incomplete_ext(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The root of the drive `folder` is on, as far as its path tells: `D:\`, `\\server\share\`, a
/// Mac's `/Volumes/<name>`, else `/`. While it is not there, nothing under it can be said to be
/// missing.
pub(crate) fn volume_root(folder: &Path) -> PathBuf {
    use std::path::Component;
    let mut parts = folder.components();
    match parts.next() {
        Some(Component::Prefix(prefix)) => {
            let mut root = PathBuf::from(prefix.as_os_str());
            root.push(std::path::MAIN_SEPARATOR_STR);
            root
        }
        Some(Component::RootDir) => match (parts.next(), parts.next()) {
            (Some(Component::Normal(top)), Some(Component::Normal(name))) if top == "Volumes" => {
                Path::new("/Volumes").join(name)
            }
            _ => PathBuf::from("/"),
        },
        _ => PathBuf::from("."),
    }
}

/// Issue #32: a file under neither of its names is missing only if the folders above it answer.
/// The nearest one that is there must be a folder, or a link (a junction, a folder a drive is
/// mounted on) that leads to one. A link to a drive that is gone, or a folder that cannot be
/// asked ("access denied"), is an error: the file may well be behind it.
fn ensure_reachable(path: &Path) -> anyhow::Result<()> {
    for dir in path.ancestors().skip(1) {
        match std::fs::symlink_metadata(dir) {
            Ok(m) if m.file_type().is_symlink() => {
                ensure!(
                    std::fs::metadata(dir).is_ok_and(|m| m.is_dir()),
                    "Could not open {}. Is its drive connected?",
                    dir.display()
                );
                return Ok(());
            }
            Ok(m) => {
                ensure!(m.is_dir(), "{} is not a folder", dir.display());
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(e).with_context(|| format!("Could not check {}", dir.display()));
            }
        }
    }
    bail!("Could not open {}. Is its drive connected?", path.display())
}

/// Every name a download's file may have on disk: its own first, then the one with the ending of
/// unfinished files, then those with the endings before it.
pub(crate) fn names_of(path: &Path, endings: &Endings) -> Vec<PathBuf> {
    std::iter::once(path.to_owned())
        .chain(endings.all().map(|e| with_incomplete_ext(path, e)))
        .collect()
}

/// Whether the files of the torrent can have `suffix` while unfinished: no other file of it has
/// that name (`a.mkv` and `a.mkv.part` with the ending `.part`; Windows ignores case), and none
/// gets too long for a name. One deleted from the disk (issue #34) counts: it may come back.
pub(crate) fn suffix_fits(meta: &Metainfo, suffix: &str) -> bool {
    let (small, units) = (suffix.to_lowercase(), suffix.encode_utf16().count());
    let last = |f: &crate::PreviewFile| meta.own_path(f).last().cloned().unwrap_or_default();
    if meta
        .files
        .iter()
        .any(|f| last(f).encode_utf16().count() + units > MAX_NAME_UTF16)
    {
        return false;
    }
    // Only a torrent with such a file needs a look at all the names.
    if !meta.files.iter().any(|f| last(f).to_lowercase().ends_with(&small)) {
        return true;
    }
    let names: HashSet<String> = meta
        .files
        .iter()
        .map(|f| meta.own_path(f).join("/").to_lowercase())
        .collect();
    !names.iter().any(|n| names.contains(&format!("{n}{small}")))
}

/// The ending a new download gets: the one chosen in the settings when its files can have it
/// (`suffix_fits`), else qBittorrent's.
pub(crate) fn suffix_for_new(meta: &Metainfo, chosen: &str) -> String {
    let chosen = checked_suffix(Some(chosen));
    if suffix_fits(meta, chosen) || !suffix_fits(meta, INCOMPLETE_EXT) {
        chosen.to_owned()
    } else {
        INCOMPLETE_EXT.to_owned()
    }
}

/// Checks a new name for a file or folder of a torrent like qBittorrent 5.3: not empty, no
/// path separators, no characters or device names Windows refuses, no trailing dot or space.
pub fn validate_file_name(name: &str) -> anyhow::Result<()> {
    validate_file_name_with(name, INCOMPLETE_EXT)
}

/// `validate_file_name` for a download whose unfinished files end in `suffix`: a name cannot
/// end in it either, and must leave room for it.
pub fn validate_file_name_with(name: &str, suffix: &str) -> anyhow::Result<()> {
    ensure!(!name.trim().is_empty(), "Type a name");
    ensure!(
        name != "." && name != "..",
        "\"{name}\" cannot be used as a name"
    );
    // No ": " in these messages: the window translates them link by link at ": ".
    ensure!(
        !name.chars().any(|c| "\\/:*?\"<>|".contains(c)),
        "A name cannot contain any of \\/:*?\"<>|"
    );
    ensure!(
        !name.chars().any(char::is_control),
        "A name cannot contain control characters"
    );
    ensure!(
        !name.ends_with(['.', ' ']),
        "A name cannot end with a dot or a space"
    );
    for ending in [INCOMPLETE_EXT, suffix] {
        ensure!(
            !name.to_lowercase().ends_with(&ending.to_lowercase()),
            "A name cannot end with {ending}, which marks unfinished files"
        );
    }
    // Windows counts UTF-16 units, 255 of them in a name, and an unfinished file needs room for
    // its ending.
    let room = INCOMPLETE_EXT.len().max(suffix.encode_utf16().count());
    ensure!(
        name.encode_utf16().count() + room <= MAX_NAME_UTF16,
        "The name is too long"
    );
    validate_component(name).map_err(|_| anyhow::anyhow!("\"{name}\" is reserved by Windows"))
}

/// Gives the files their renamed paths (`Seed::renames`). Entries for unknown files, or that
/// are not safe paths, are ignored: the file keeps its name from the .torrent.
pub(crate) fn apply_renames(meta: &mut Metainfo, renames: &BTreeMap<usize, Vec<String>>) {
    if renames.is_empty() {
        return;
    }
    for file in &mut meta.files {
        if let Some(path) = renames.get(&file.index)
            && !path.is_empty()
            && path.iter().all(|c| validate_component(c).is_ok())
        {
            file.path = path.clone();
        }
    }
}

/// Where what is kept of the deleted file `index` of torrent `info_hash` is, in the folder the
/// file was in. Two torrents may lie in one folder: the name tells them apart.
pub(crate) fn kept_path(info_hash: &str, index: usize) -> Vec<String> {
    let hash = info_hash.get(..16).unwrap_or(info_hash);
    vec![KEPT_FOLDER.to_owned(), format!("{hash}-{index}.kept")]
}

/// Puts the small file of what is kept in the place of each file deleted from the disk
/// (`Seed::deleted_files`): from here on that is the file of the torrent there. `meta.deleted`
/// keeps its own path.
pub(crate) fn apply_deleted(meta: &mut Metainfo, deleted: &BTreeMap<usize, KeptEnds>) {
    for file in &mut meta.files {
        if let Some(kept) = deleted.get(&file.index) {
            let path = std::mem::replace(&mut file.path, kept_path(&meta.info_hash, file.index));
            meta.deleted.insert(file.index, DeletedFile { path, kept: *kept });
        }
    }
}

/// Hides the folder with what is kept of deleted files, as the dot in its name does on a Mac.
pub(crate) fn hide_kept_folder(folder: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};
        let dir = folder.join(KEPT_FOLDER);
        if let Ok(meta) = std::fs::symlink_metadata(&dir)
            && meta.is_dir()
            && meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN == 0
        {
            // SAFETY: the path ends with a 0. A folder that stays visible does no harm.
            unsafe {
                SetFileAttributesW(
                    wide(&dir).as_ptr(),
                    meta.file_attributes() | FILE_ATTRIBUTE_HIDDEN,
                )
            };
        }
    }
    #[cfg(not(windows))]
    let _ = folder;
}

/// What renaming `from` (a file's path, or a folder: the path shared by the files under it)
/// to `new_name` changes: the new path of every file it moves (`names::plan`).
pub(crate) fn plan_rename(
    meta: &Metainfo,
    from: &[String],
    new_name: &str,
) -> anyhow::Result<Vec<(usize, Vec<String>)>> {
    let files: Vec<(usize, &[String])> =
        meta.files.iter().map(|f| (f.index, f.path.as_slice())).collect();
    crate::names::plan(&files, from, new_name, &meta.endings.now)
}

#[cfg(not(target_family = "wasm"))]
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
    /// Where the storage found or created it; None until then.
    on_disk: Option<PathBuf>,
    /// It got its full size on disk, so it must not become sparse.
    preallocated: bool,
}

#[cfg(not(target_family = "wasm"))]
impl Place {
    /// Its own name in its folder, without the `.!qB` ending.
    fn full(&self) -> PathBuf {
        self.folder.join(&self.rel)
    }
}

#[cfg(not(target_family = "wasm"))]
/// The handle of one file.
enum Slot {
    /// Not open: opened by the next read or write.
    Shut,
    Open { file: File, writable: bool },
    /// The torrent paused or stopped and another storage took over (`take`).
    Gone,
}

#[cfg(not(target_family = "wasm"))]
type Slots = Vec<RwLock<Slot>>;

#[cfg(not(target_family = "wasm"))]
/// Where each file of one download is, shared by the engine and the download's storage.
pub(crate) struct DiskLayout {
    /// The torrent's folder, where its files are unless a `Place` names another one.
    folder: PathBuf,
    /// By torrent file index; None for padding files.
    places: Mutex<Vec<Option<Place>>>,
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

#[cfg(not(target_family = "wasm"))]
impl DiskLayout {
    pub(crate) fn new(
        folder: &Path,
        meta: &Metainfo,
        preallocate: bool,
        incomplete_ext: bool,
    ) -> Arc<Self> {
        let count = meta.files.iter().map(|f| f.index + 1).max().unwrap_or(0);
        let mut places: Vec<Option<Place>> = (0..count).map(|_| None).collect();
        for file in &meta.files {
            places[file.index] = Some(Place {
                folder: folder.to_owned(),
                rel: file.path.iter().collect(),
                length: file.length,
                kept: meta.deleted.get(&file.index).map(|d| d.kept),
                on_disk: None,
                preallocated: false,
            });
        }
        let kept = meta
            .files
            .iter()
            .filter_map(|f| Some((f.index, (meta.deleted.get(&f.index)?.kept, f.length))))
            .collect();
        Arc::new(Self {
            folder: folder.to_owned(),
            places: Mutex::new(places),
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
            if let Some(Some(place)) = places.get_mut(*index) {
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
        let layout = Self::new(&seed.folder, meta, preallocate, incomplete_ext);
        if let Some(split) = &seed.split {
            for (index, place) in layout.places.lock().iter_mut().enumerate() {
                if let Some(place) = place
                    && split.files.contains(&index)
                {
                    place.folder = split.folder.clone();
                }
            }
        }
        layout
    }

    pub(crate) fn set_incomplete_ext(&self, on: bool) {
        self.incomplete_ext.store(on, Ordering::SeqCst);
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
        for place in self.places.lock().iter().flatten() {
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
            return Ok(full.try_exists()?.then_some(full));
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
        let volume = volume_root(&place.folder);
        ensure!(
            volume.is_dir(),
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
        let places = self.places.lock();
        places
            .iter()
            .enumerate()
            .filter(|(index, place)| {
                let complete = place.as_ref().is_some_and(|p| {
                    progress.get(*index).is_some_and(|&have| have >= p.length)
                });
                complete
                    && slots.get(*index).and_then(|s| s.try_read()).is_some_and(|s| {
                        matches!(*s, Slot::Open { writable: true, .. })
                    })
            })
            .map(|(index, _)| index)
            .collect()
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

    /// `sync_names`, the files `keep` names left with the name they have.
    pub(crate) fn sync_names_but(
        &self,
        progress: &[u64],
        keep: impl Fn(usize) -> bool,
    ) -> Vec<String> {
        let ext = self.incomplete_ext.load(Ordering::SeqCst);
        let mut problems = Vec::new();
        let mut places = self.places.lock();
        let suffix = self.endings.lock().now.clone();
        for (index, place) in places.iter_mut().enumerate() {
            let Some(place) = place.as_mut().filter(|p| p.kept.is_none()) else {
                continue;
            };
            let Some(current) = &place.on_disk else {
                continue;
            };
            let Some(&have) = progress.get(index).filter(|_| !keep(index)) else {
                continue;
            };
            // In its own folder: a file kept elsewhere for now is never pulled back by a rename.
            let full = place.full();
            let wanted = if ext && have < place.length {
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

/// The ending of unfinished files `path` has, when it is one of the names of the file `full`.
fn ending_of<'a>(path: &Path, full: &Path, endings: &'a Endings) -> Option<&'a str> {
    endings.all().find(|e| path == with_incomplete_ext(full, e))
}

#[cfg(not(target_family = "wasm"))]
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
                p.kept.is_none() && *have < p.length && (!finished || p.on_disk.is_some())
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
        let _places = self.places.lock();
        *self.endings.lock() = endings;
    }

    /// No file of the download has an ending from before (`Endings::before`) any more. One deleted
    /// from the disk (issue #34) may come back out of the Recycle Bin with the ending it had then.
    pub(crate) fn past_endings_gone(&self) -> bool {
        if !self.kept.is_empty() {
            return false;
        }
        let places = self.places.lock();
        let endings = self.endings.lock();
        places.iter().flatten().all(|place| {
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

#[cfg(not(target_family = "wasm"))]
/// Folders a rename into acts as if they were on another drive: the copy is tested so.
#[cfg(test)]
pub(crate) static OTHER_DRIVE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

#[cfg(not(target_family = "wasm"))]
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

/// Writes the file's data from Windows' cache to its drive, without the much slower order to
/// the drive to empty its own cache.
#[cfg(windows)]
fn send_to_drive(file: &File) -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::{
        Wdk::Storage::FileSystem::NtFlushBuffersFileEx, Win32::System::IO::IO_STATUS_BLOCK,
    };
    /// ntifs.h: write the data and the metadata, do not send the drive a SYNC.
    const FLUSH_FLAGS_NO_SYNC: u32 = 2;
    let mut status = IO_STATUS_BLOCK::default();
    // SAFETY: the File owns the live handle, `status` is writable throughout the call, and no
    // parameters are passed.
    let code = unsafe {
        NtFlushBuffersFileEx(
            file.as_raw_handle(),
            FLUSH_FLAGS_NO_SYNC,
            std::ptr::null(),
            0,
            &mut status,
        )
    };
    if code >= 0 {
        return Ok(());
    }
    // A file system that does not know the flag.
    file.sync_data()
}

/// macOS: `fsync` sends the data to the drive; only `F_FULLFSYNC` (what `sync_data` is there)
/// also orders the drive to empty its cache.
#[cfg(target_os = "macos")]
fn send_to_drive(file: &File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd as _;
    // SAFETY: the File owns the live descriptor.
    if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
        return Ok(());
    }
    file.sync_data()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn send_to_drive(file: &File) -> std::io::Result<()> {
    file.sync_data()
}

/// Gives the file its size and the room for it on the drive. Windows does both with the size;
/// elsewhere a size alone makes a sparse file.
pub(crate) fn set_len_with_room(file: &File, length: u64) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::{fd::AsRawFd as _, unix::fs::MetadataExt as _};
        let has = file.metadata()?.blocks() * 512;
        if length > has {
            let mut want = libc::fstore_t {
                fst_flags: libc::F_ALLOCATECONTIG | libc::F_ALLOCATEALL,
                fst_posmode: libc::F_PEOFPOSMODE,
                fst_offset: 0,
                fst_length: i64::try_from(length - has).unwrap_or(i64::MAX),
                fst_bytesalloc: 0,
            };
            // SAFETY: the File owns the live descriptor and `want` outlives both calls.
            let given = unsafe {
                libc::fcntl(file.as_raw_fd(), libc::F_PREALLOCATE, &raw mut want) == 0 || {
                    want.fst_flags = libc::F_ALLOCATEALL; // not in one piece
                    libc::fcntl(file.as_raw_fd(), libc::F_PREALLOCATE, &raw mut want) == 0
                }
            };
            if !given {
                let e = std::io::Error::last_os_error();
                // exFAT and network drives do not know it: the size alone, as before.
                if e.kind() == std::io::ErrorKind::StorageFull {
                    return Err(e);
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    if let Ok(want) = i64::try_from(length)
        && length > file.metadata()?.len()
    {
        use std::os::fd::AsRawFd as _;
        // SAFETY: the File owns the live descriptor.
        if unsafe { libc::fallocate64(file.as_raw_fd(), 0, 0, want) } != 0 {
            let e = std::io::Error::last_os_error();
            // Network drives and FUSE may not know it: the size alone.
            if e.kind() == std::io::ErrorKind::StorageFull {
                return Err(e);
            }
        }
    }
    file.set_len(length)
}

/// Whether the file can have parts that were never written and take no room.
pub(crate) fn is_sparse(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_SPARSE_FILE;
        meta.file_attributes() & FILE_ATTRIBUTE_SPARSE_FILE != 0
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = meta;
        false
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        meta.blocks() * 512 < meta.len()
    }
}

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// The room a file of `length` takes: less than its length when it is sparse.
pub(crate) fn room_taken(path: &Path, length: u64) -> u64 {
    #[cfg(windows)]
    if std::fs::metadata(path).is_ok_and(|m| is_sparse(&m)) {
        use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};
        let mut high = 0;
        // SAFETY: the path ends with a 0 and `high` is writable.
        let low = unsafe { GetCompressedFileSizeW(wide(path).as_ptr(), &mut high) };
        if low != INVALID_FILE_SIZE {
            return length.min((u64::from(high) << 32) | u64::from(low));
        }
    }
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(path) {
        use std::os::unix::fs::MetadataExt as _;
        return length.min(meta.blocks() * 512);
    }
    length
}

/// The room left for us on the drive of an existing folder.
pub fn free_room(folder: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let mut free = 0;
        // SAFETY: the path ends with a 0, `free` is writable, the rest is not asked for.
        let known = unsafe {
            GetDiskFreeSpaceExW(
                wide(folder).as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } != 0;
        known.then_some(free)
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        // `statfs`, not `statvfs`: the latter counts blocks in 32 bits here.
        // SAFETY: all zeros is a valid statfs, the path ends with a 0.
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        let known = unsafe { libc::statfs(path.as_ptr(), &raw mut s) } == 0;
        known.then(|| s.f_bavail.saturating_mul(u64::from(s.f_bsize)))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        // SAFETY: all zeros is a valid statvfs, the path ends with a 0.
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        let known = unsafe { libc::statvfs(path.as_ptr(), &raw mut s) } == 0;
        #[allow(clippy::unnecessary_cast)] // 32 bits wide on some systems
        known.then(|| (s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = folder;
        None
    }
}

/// "1.5 GB" for a message.
pub(crate) fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000. && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The destination can appear after preflight. Ask the system to check at the rename itself.
#[cfg(windows)]
pub fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
        let mut units: Vec<_> = path.as_os_str().encode_wide().collect();
        if units.contains(&0) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        if units.len() >= 248
            && let (Some(dir), Some(name)) = (path.parent(), path.file_name())
        {
            // Canonical Windows paths use the extended-length prefix. The destination
            // itself must not exist, so only resolve its parent.
            units = dir
                .canonicalize()?
                .join(name)
                .as_os_str()
                .encode_wide()
                .collect();
        }
        units.push(0);
        Ok(units)
    }
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both UTF-16 buffers are NUL-terminated and live through the call.
    // No MOVEFILE_REPLACE_EXISTING and no implicit copy across volumes.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::{ffi::OsStrExt as _, fs::MetadataExt as _};
    let c = |p: &Path| {
        std::ffi::CString::new(p.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))
    };
    let (c_from, c_to) = (c(from)?, c(to)?);
    // SAFETY: both paths end with a 0 and live through the call.
    if unsafe { libc::renamex_np(c_from.as_ptr(), c_to.as_ptr(), libc::RENAME_EXCL) } == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    let same_file = || {
        let id = |p: &Path| std::fs::symlink_metadata(p).map(|m| (m.dev(), m.ino()));
        id(from).is_ok_and(|a| id(to).is_ok_and(|b| a == b))
    };
    match e.raw_os_error() {
        // Only the case changes: the "other" file is this one.
        Some(libc::EEXIST) if same_file() => std::fs::rename(from, to),
        // A drive that cannot promise it (exFAT, a network share).
        Some(libc::ENOTSUP | libc::EINVAL) => {
            if std::fs::symlink_metadata(to).is_ok() {
                return Err(std::io::ErrorKind::AlreadyExists.into());
            }
            std::fs::rename(from, to)
        }
        _ => Err(e),
    }
}

#[cfg(target_os = "linux")]
pub fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;
    let c = |p: &Path| {
        std::ffi::CString::new(p.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))
    };
    let (c_from, c_to) = (c(from)?, c(to)?);
    // The call itself, not glibc's `renameat2`: musl has none.
    // SAFETY: both paths end with a 0 and live through the call.
    let done = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            c_from.as_ptr(),
            libc::AT_FDCWD,
            c_to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } == 0;
    if done {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        // A drive that cannot promise it (NFS, FUSE), or an old kernel.
        Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP) => {
            if std::fs::symlink_metadata(to).is_ok() {
                return Err(std::io::ErrorKind::AlreadyExists.into());
            }
            std::fs::rename(from, to)
        }
        _ => Err(e),
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to)?;
    if let Err(e) = std::fs::remove_file(from) {
        let _ = std::fs::remove_file(to);
        return Err(e);
    }
    Ok(())
}

/// Renames a file, making its folder first. Never over another file; a change of case only
/// is allowed (the same file on Windows and macOS).
pub(crate) fn rename_file(from: &Path, to: &Path) -> anyhow::Result<()> {
    let same_file = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if !same_file && std::fs::symlink_metadata(to).is_ok() {
        bail!("{} already exists", to.display());
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    }
    rename_noreplace(from, to)
        .with_context(|| format!("Could not rename {} to {}", from.display(), to.display()))
}

/// Removes the folders under `root` that held `rels` and are empty now (deepest first).
pub(crate) fn remove_empty_parents(root: &Path, rels: &[PathBuf]) {
    let mut dirs: Vec<PathBuf> = rels
        .iter()
        .flat_map(|rel| {
            rel.ancestors()
                .skip(1)
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| root.join(p))
                .collect::<Vec<_>>()
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    dirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for dir in dirs {
        let _ = std::fs::remove_dir(dir);
    }
}

#[cfg(not(target_family = "wasm"))]
/// Makes `DiskStorage`s over one `DiskLayout`. It counts as a filesystem storage, so the
/// session keeps its fast-resume data.
#[derive(Clone)]
pub(crate) struct DiskStorageFactory {
    layout: Arc<DiskLayout>,
}

#[cfg(not(target_family = "wasm"))]
impl DiskStorageFactory {
    pub(crate) fn new(layout: Arc<DiskLayout>) -> Self {
        Self { layout }
    }
}

#[cfg(not(target_family = "wasm"))]
impl StorageFactory for DiskStorageFactory {
    type Storage = DiskStorage;

    fn create(
        &self,
        _shared: &ManagedTorrentShared,
        _metadata: &TorrentMetadata,
    ) -> anyhow::Result<DiskStorage> {
        Ok(DiskStorage {
            layout: self.layout.clone(),
            slots: Arc::new(Vec::new()),
            checked: false,
        })
    }

    fn is_type_id(&self, type_id: TypeId) -> bool {
        type_id == TypeId::of::<Self>() || type_id == TypeId::of::<FilesystemStorageFactory>()
    }

    fn clone_box(&self) -> BoxStorageFactory {
        self.clone().boxed()
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) struct DiskStorage {
    layout: Arc<DiskLayout>,
    /// By torrent file index.
    slots: Arc<Slots>,
    /// False until the check of the files is over (the storage that ran it is then replaced).
    checked: bool,
}

#[cfg(not(target_family = "wasm"))]
impl DiskStorage {
    fn slot(&self, index: usize) -> anyhow::Result<&RwLock<Slot>> {
        self.slots.get(index).context("no such file")
    }

    /// Runs `f` on the file, opened for reading if it is not open yet.
    fn read<R>(
        &self,
        file_id: usize,
        f: impl FnOnce(&File) -> anyhow::Result<R>,
    ) -> anyhow::Result<R> {
        let lock = self.slot(file_id)?;
        let mut slot = lock.read();
        if matches!(*slot, Slot::Shut) {
            drop(slot);
            let mut open = lock.write();
            if matches!(*open, Slot::Shut) {
                *open = Slot::Open {
                    file: self.layout.open_for_reading(file_id)?,
                    writable: false,
                };
            }
            slot = RwLockWriteGuard::downgrade(open);
        }
        let Slot::Open { file, .. } = &*slot else {
            bail!("the file is closed");
        };
        f(file)
    }

    /// Runs `f` on the file, opened for writing.
    fn write<R>(
        &self,
        index: usize,
        f: impl FnOnce(&File) -> anyhow::Result<R>,
    ) -> anyhow::Result<R> {
        let lock = self.slot(index)?;
        let mut slot = lock.read();
        if !matches!(*slot, Slot::Open { writable: true, .. }) {
            drop(slot);
            let mut open = lock.write();
            match *open {
                Slot::Open { writable: true, .. } => {}
                Slot::Gone => bail!("the file is closed"),
                _ => {
                    *open = Slot::Open {
                        file: self.layout.open_for_writing(index, !self.checked)?,
                        writable: true,
                    }
                }
            }
            slot = RwLockWriteGuard::downgrade(open);
        }
        let Slot::Open { file, .. } = &*slot else {
            bail!("the file is closed");
        };
        f(file)
    }
}

#[cfg(not(target_family = "wasm"))]
impl TorrentStorage for DiskStorage {
    /// Finds the files that are there. Nothing is opened or created yet.
    fn init(
        &mut self,
        _shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<()> {
        // An unplugged drive must not pass for a download that has nothing yet: the check
        // would forget its pieces. Each folder its files are in.
        for folder in self.layout.folders() {
            ensure!(
                folder.ancestors().any(Path::is_dir),
                "Could not open {}. Is its drive connected?",
                folder.display()
            );
        }
        {
            // Found a moment ago by the engine: once, for the storage of the check.
            let found = self.layout.found.swap(false, Ordering::SeqCst);
            let mut places = self.layout.places.lock();
            for (index, info) in metadata.file_infos.iter().enumerate() {
                if info.attrs.padding {
                    continue;
                }
                let place = places
                    .get_mut(index)
                    .and_then(Option::as_mut)
                    .with_context(|| format!("bug: no place for file {index}"))?;
                if !found {
                    place.on_disk = self.layout.find(place)?;
                }
            }
        }
        self.slots = self.layout.new_slots(metadata.file_infos.len());
        Ok(())
    }

    fn pread_exact(&self, file_id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        if buf.is_empty() {
            return Ok(());
        }
        let at = self.layout.place_in_file(file_id, offset, buf.len())?;
        self.read(file_id, |file| file.pread_exact(at, buf))
    }

    fn pwrite_all(&self, file_id: usize, offset: u64, buf: &[u8]) -> anyhow::Result<()> {
        if buf.is_empty() {
            return Ok(());
        }
        let at = self.layout.place_in_file(file_id, offset, buf.len())?;
        self.write(file_id, |file| file.pwrite_all(at, buf))?;
        self.layout.written(file_id);
        Ok(())
    }

    fn pwrite_all_vectored(
        &self,
        file_id: usize,
        offset: u64,
        bufs: [IoSlice<'_>; 2],
    ) -> anyhow::Result<usize> {
        if bufs.iter().all(|b| b.is_empty()) {
            return Ok(0);
        }
        let len = bufs.iter().map(|b| b.len()).sum();
        let at = self.layout.place_in_file(file_id, offset, len)?;
        let written = self.write(file_id, |file| file.pwrite_all_vectored(at, bufs))?;
        self.layout.written(file_id);
        Ok(written)
    }

    fn remove_file(&self, file_id: usize, _filename: &Path) -> anyhow::Result<()> {
        let path = self
            .layout
            .places
            .lock()
            .get(file_id)
            .and_then(Option::as_ref)
            .and_then(|p| p.on_disk.clone())
            .context("no such file")?;
        self.layout.mark_changed();
        Ok(std::fs::remove_file(path)?)
    }

    fn remove_directory_if_empty(&self, path: &Path) -> anyhow::Result<()> {
        for folder in self.layout.folders() {
            let path = folder.join(path);
            if path.is_dir() && std::fs::read_dir(&path)?.next().is_none() {
                std::fs::remove_dir(&path)?;
            }
        }
        Ok(())
    }

    /// Called for every wanted file once the torrent is checked, and for a file chosen later.
    /// Preallocated files get their clusters now; the others are sparse, as rqbit's own storage
    /// makes them.
    fn ensure_file_length(&self, file_id: usize, length: u64) -> anyhow::Result<()> {
        if self.layout.kept.contains_key(&file_id) {
            // Deleted: nobody downloads it, and what is kept of it has the size it needs.
            return Ok(());
        }
        {
            let mut places = self.layout.places.lock();
            let place = places
                .get_mut(file_id)
                .and_then(Option::as_mut)
                .context("no such file")?;
            place.preallocated = self.layout.preallocate;
            // A complete file, or one that got its size before: no need to open it for writing.
            if let Some(path) = &place.on_disk
                && std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == length)
            {
                return Ok(());
            }
        }
        let reserve = self.layout.preallocate;
        // Another size, other bytes (issue #21): counted before and after, so a hash that read
        // the file meanwhile counts for nothing.
        self.layout.mark_changed();
        let sized = self.write(file_id, |file| {
            if reserve {
                set_len_with_room(file, length)?;
            } else {
                file.set_len(length)?;
            }
            Ok(())
        });
        self.layout.mark_changed();
        sized
    }

    fn data_flusher(&self) -> Option<librqbit::storage::DataFlusher> {
        let layout = self.layout.clone();
        Some(Arc::new(move || layout.flush_data()))
    }

    fn length_on_disk(&self, file_id: usize) -> anyhow::Result<Option<u64>> {
        let there = self.layout.length_on_disk(file_id)?;
        if there.is_none() {
            // Deleted by hand and still open here, it would take what is written next, and
            // vanish with it (issue #32): the next write makes it anew.
            let mut slot = self.slot(file_id)?.write();
            if matches!(*slot, Slot::Open { .. }) {
                *slot = Slot::Shut;
            }
        }
        Ok(there)
    }

    fn gone_from_disk(&self, file_id: usize) -> Option<std::ops::Range<u64>> {
        let (kept, length) = self.layout.kept.get(&file_id)?;
        Some(kept.gone(*length))
    }

    /// Issue #37: by the open handle, which asks nothing of the disk.
    fn file_stamp(&self, file_id: usize) -> Option<librqbit::storage::FileStamp> {
        self.read(file_id, |file| Ok(librqbit::storage::FileStamp::of(file)))
            .ok()?
    }

    /// Issue #21: the layout's count of renames, moves, copies, changes of size and removals.
    fn files_changed(&self) -> u64 {
        self.layout.changed.load(Ordering::Acquire)
    }

    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        for slot in self.slots.iter() {
            // Waits for a read or a write under way; later ones are refused.
            *slot.write() = Slot::Gone;
        }
        Ok(Box::new(Self {
            layout: self.layout.clone(),
            slots: self.layout.new_slots(self.slots.len()),
            checked: true,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::PreviewFile;

    fn meta(paths: &[&str]) -> Metainfo {
        let mut meta = Metainfo::parse(&single_torrent()).unwrap();
        meta.files = paths
            .iter()
            .enumerate()
            .map(|(index, p)| PreviewFile {
                index,
                path: p.split('/').map(str::to_owned).collect(),
                length: 10,
            })
            .collect();
        meta
    }

    fn single_torrent() -> Vec<u8> {
        // d4:infod6:lengthi10e4:name1:a12:piece lengthi16384e6:pieces20:<20 bytes>ee
        let mut t = b"d4:infod6:lengthi10e4:name1:a12:piece lengthi16384e6:pieces20:".to_vec();
        t.extend_from_slice(&[0u8; 20]);
        t.extend_from_slice(b"ee");
        t
    }

    fn s(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).to_owned()).collect()
    }

    #[test]
    fn names_are_checked_like_qbittorrent() {
        for ok in ["Movie (2026).mkv", "файл.txt", ".hidden", "a b"] {
            validate_file_name(ok).unwrap_or_else(|e| panic!("{ok}: {e:#}"));
        }
        for bad in [
            "", "  ", ".", "..", "a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b",
            "a\u{1}b", "name.", "name ", "x.!qB",
        ] {
            assert!(validate_file_name(bad).is_err(), "{bad:?} must be refused");
        }
        // Names of devices on Windows, ordinary ones elsewhere.
        for device in ["CON", "con.txt", "LPT1", "COM9.log", "NUL"] {
            assert_eq!(validate_file_name(device).is_err(), cfg!(windows), "{device:?}");
        }
        // Windows counts UTF-16 units, and ".!qB" must still fit.
        validate_file_name(&"ю".repeat(251)).unwrap();
        for long in ["ю".repeat(252), "a".repeat(252), "😀".repeat(126)] {
            assert!(validate_file_name(&long).is_err());
        }
    }

    /// Issue #37: the ending of unfinished files can be chosen, within safe bounds.
    #[test]
    fn endings_of_unfinished_files_are_checked() {
        for ok in [".!qB", ".!bt", ".part", ".incomplete", ".!ut", ".crdownload", ".недокачан"] {
            validate_incomplete_suffix(ok).unwrap_or_else(|e| panic!("{ok}: {e:#}"));
        }
        for bad in [
            "", ".", "part", ".mkv", ".x.MP4", ".zip", ".txt", " .part", ".part ", ".pa rt", ".a/b", ".a\\b", "..\\x", ".a:b",
            ".a*", ".a?", ".a\"", ".a<", ".a>", ".a|", ".a\u{1}", ".part.", ".exe", ".EXE",
            ".x.bat", ".lnk", ".url", ".torrent", ".Torrent", ".ps1", ".scr", ".js",
            ".this-ending-is-far-too-long",
        ] {
            assert!(validate_incomplete_suffix(bad).is_err(), "{bad:?} must be refused");
        }
        // A record changed by hand never leads a name astray.
        assert_eq!(checked_suffix(None), INCOMPLETE_EXT);
        assert_eq!(checked_suffix(Some("\\..\\x")), INCOMPLETE_EXT);
        assert_eq!(checked_suffix(Some(".exe")), INCOMPLETE_EXT);
        assert_eq!(checked_suffix(Some(".part")), ".part");
    }

    /// A name may not end in the download's own ending, and must leave room for it.
    #[test]
    fn names_leave_room_for_the_downloads_ending() {
        validate_file_name_with("film.mkv", ".part").unwrap();
        assert!(validate_file_name_with("film.part", ".part").is_err());
        assert!(validate_file_name_with("film.PART", ".part").is_err());
        assert!(validate_file_name_with("film.!qB", ".part").is_err());
        let suffix = ".incomplete-file";
        let fits = "ю".repeat(255 - suffix.len());
        validate_file_name_with(&fits, suffix).unwrap();
        assert!(validate_file_name_with(&format!("{fits}ю"), suffix).is_err());
        let mut m = meta(&["a.bin"]);
        m.endings = Endings::only(".part");
        assert!(plan_rename(&m, &s(&["a.bin"]), "a.part").is_err());
        assert!(plan_rename(&m, &s(&["a.bin"]), "a.mkv").is_ok());
    }

    /// Two files whose names could be one file on disk keep qBittorrent's ending, and so does a
    /// torrent with a name that would get too long.
    #[test]
    fn an_ending_that_would_join_two_files_is_not_used() {
        let m = meta(&["a.mkv", "A.MKV.part", "b.bin"]);
        assert!(!suffix_fits(&m, ".part"));
        assert!(suffix_fits(&m, ".!qB"));
        assert_eq!(suffix_for_new(&m, ".part"), ".!qB");
        assert_eq!(suffix_for_new(&m, ".!bt"), ".!bt");
        assert_eq!(suffix_for_new(&meta(&["a.mkv"]), ".part"), ".part");
        // A file that only ends so is no other file's name.
        assert_eq!(suffix_for_new(&meta(&["a.part", "b.mkv"]), ".part"), ".part");
        // A setting that is not valid falls back to qBittorrent's.
        assert_eq!(suffix_for_new(&meta(&["a.mkv"]), "../x"), ".!qB");
        let long = "ю".repeat(250);
        assert_eq!(suffix_for_new(&meta(&[long.as_str()]), ".incomplete"), ".!qB");
        assert_eq!(suffix_for_new(&meta(&[long.as_str()]), ".part"), ".part");
    }

    /// Another ending: the files of the one before are found and renamed, a stranger's file in
    /// the way stops it, and a finished file only loses it.
    #[test]
    fn an_unfinished_file_takes_another_ending() {
        let dir = tempfile::tempdir().unwrap();
        let m = meta(&["a.bin", "sub/b.bin", "c.bin"]);
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("a.bin.!qB"), b"0123456789").unwrap();
        std::fs::write(dir.path().join("sub/b.bin.!qB"), b"01234").unwrap();
        let layout = DiskLayout::new(dir.path(), &m, false, true);
        for i in 0..3 {
            let _ = layout.length_on_disk(i).unwrap();
        }
        assert!(layout.wants_ending(".part") && !layout.wants_ending(".!qB"));
        // Somebody's file: the ending is not taken.
        std::fs::write(dir.path().join("sub/b.bin.part"), b"theirs").unwrap();
        assert_eq!(
            layout.in_the_way_of(".part").unwrap(),
            Some(dir.path().join("sub").join("b.bin.part"))
        );
        std::fs::remove_file(dir.path().join("sub/b.bin.part")).unwrap();
        assert_eq!(layout.in_the_way_of(".part").unwrap(), None);
        layout.set_endings(layout.endings().then(".part"));
        // Not renamed yet, and found all the same, by a layout made after a crash too.
        assert!(!layout.past_endings_gone());
        let mut after_crash = m.clone();
        after_crash.endings = layout.endings();
        let again = DiskLayout::new(dir.path(), &after_crash, false, true);
        assert_eq!(again.length_on_disk(1).unwrap(), Some(5));
        assert_eq!(again.on_disk(1), Some(dir.path().join("sub/b.bin.!qB")));
        // a.bin is complete, sub/b.bin is not, c.bin is not there at all.
        assert!(layout.sync_names(&[10, 5, 0]).is_empty());
        assert!(dir.path().join("a.bin").exists());
        assert_eq!(std::fs::read(dir.path().join("sub/b.bin.part")).unwrap(), b"01234");
        assert!(!dir.path().join("sub/b.bin.!qB").exists());
        assert!(layout.past_endings_gone());
        // A chain of changes keeps every ending a file may have, once each.
        let e = Endings::only(".!qB").then(".part").then(".!bt").then(".part");
        assert_eq!(e.now, ".part");
        assert_eq!(e.before, [".!bt", ".!qB"]);
    }

    /// A download with its own ending names, finds and renames its files by it, and never
    /// touches a file with qBittorrent's ending next to them.
    #[test]
    fn a_download_keeps_its_own_ending() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = meta(&["a.bin", "sub/b.bin"]);
        m.endings = Endings::only(".part");
        let layout = DiskLayout::new(dir.path(), &m, false, true);
        // Somebody else's file with qBittorrent's ending stays as it is.
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("a.bin.!qB"), b"theirs").unwrap();
        let file = layout.open_for_writing(0, false).unwrap();
        drop(file);
        assert_eq!(layout.on_disk(0).unwrap(), dir.path().join("a.bin.part"));
        std::fs::write(dir.path().join("sub/b.bin.part"), b"0123456789").unwrap();
        assert_eq!(
            layout.find(layout.places.lock()[1].as_ref().unwrap()).unwrap(),
            Some(dir.path().join("sub/b.bin.part"))
        );
        let moved = layout.rename(0, Path::new("c.bin")).unwrap().unwrap();
        assert_eq!(moved.1, dir.path().join("c.bin.part"));
        assert!(layout.sync_names(&[10, 0]).is_empty());
        assert!(dir.path().join("c.bin").exists());
        assert_eq!(std::fs::read(dir.path().join("a.bin.!qB")).unwrap(), b"theirs");
    }

    #[test]
    fn a_file_and_a_folder_are_renamed() {
        let m = meta(&["a.bin", "sub/b.bin", "sub/deep/c.bin", "notes.txt"]);
        assert_eq!(
            plan_rename(&m, &s(&["a.bin"]), "A movie.bin").unwrap(),
            vec![(0, s(&["A movie.bin"]))]
        );
        assert_eq!(
            plan_rename(&m, &s(&["sub"]), "Extras").unwrap(),
            vec![
                (1, s(&["Extras", "b.bin"])),
                (2, s(&["Extras", "deep", "c.bin"]))
            ]
        );
        assert_eq!(
            plan_rename(&m, &s(&["sub", "deep"]), "more").unwrap(),
            vec![(2, s(&["sub", "more", "c.bin"]))]
        );
        assert!(plan_rename(&m, &s(&["a.bin"]), "a.bin").unwrap().is_empty());
        // Only the case changes: allowed, it is the same name to nobody else.
        assert_eq!(
            plan_rename(&m, &s(&["a.bin"]), "A.BIN").unwrap(),
            vec![(0, s(&["A.BIN"]))]
        );
    }

    #[test]
    fn renames_that_clash_are_refused() {
        let m = meta(&["a.bin", "sub/b.bin", "notes.txt"]);
        let err = |from: &[&str], to: &str| {
            format!("{:#}", plan_rename(&m, &s(from), to).unwrap_err())
        };
        assert!(err(&["a.bin"], "NOTES.txt").contains("already has"));
        assert!(err(&["a.bin"], "sub").contains("both a file and a folder"));
        assert!(err(&["sub"], "a.bin").contains("both a file and a folder"));
        assert!(err(&["missing"], "x").contains("No such"));
        assert!(err(&["a.bin"], "bad|name").contains("cannot contain"));
    }

    #[test]
    fn renames_are_applied_to_the_metainfo() {
        let mut m = meta(&["a.bin", "sub/b.bin"]);
        let mut renames = BTreeMap::new();
        renames.insert(1, s(&["Extras", "b.bin"]));
        renames.insert(7, s(&["ghost"]));
        renames.insert(0, s(&["..", "escape"]));
        apply_renames(&mut m, &renames);
        assert_eq!(m.files[0].path, s(&["a.bin"]), "an unsafe path is ignored");
        assert_eq!(m.files[1].path, s(&["Extras", "b.bin"]));
    }

    #[test]
    fn names_follow_progress_and_the_option() {
        let dir = tempfile::tempdir().unwrap();
        let m = meta(&["a.bin", "sub/b.bin"]);
        let layout = DiskLayout::new(dir.path(), &m, false, true);
        {
            let mut places = layout.places.lock();
            for (i, rel) in ["a.bin.!qB", "sub/b.bin.!qB"].iter().enumerate() {
                let path = dir.path().join(rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, b"0123456789").unwrap();
                places[i].as_mut().unwrap().on_disk = Some(path);
            }
        }
        assert!(layout.sync_names(&[10, 3]).is_empty());
        assert_eq!(layout.on_disk(0).unwrap(), dir.path().join("a.bin"));
        assert!(dir.path().join("a.bin").exists());
        assert_eq!(
            layout.on_disk(1).unwrap(),
            dir.path().join("sub/b.bin.!qB")
        );
        layout.set_incomplete_ext(false);
        assert!(layout.sync_names(&[10, 3]).is_empty());
        assert!(dir.path().join("sub/b.bin").exists());
        layout.set_incomplete_ext(true);
        assert!(layout.sync_names(&[10, 3]).is_empty());
        assert!(dir.path().join("sub/b.bin.!qB").exists());

        // A rename keeps the ending of an unfinished file.
        layout
            .rename(1, Path::new("Extras/b2.bin"))
            .unwrap()
            .unwrap();
        assert!(dir.path().join("Extras/b2.bin.!qB").exists());
        assert!(!dir.path().join("sub/b.bin.!qB").exists());
        layout.rename(0, Path::new("A.bin")).unwrap();
        assert_eq!(layout.on_disk(0).unwrap(), dir.path().join("A.bin"));
    }

    /// Issue #32: what the check asks of the disk before it reads: the length of each file under
    /// either of its names, None only when it is under neither, in its own folder. A drive that
    /// is not there is an error, never a missing file.
    #[test]
    fn the_length_on_the_disk_is_asked_under_both_names() {
        let home = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let m = meta(&["a.bin", "sub/b.bin", "c.bin", "d.bin"]);
        let layout = DiskLayout::new(home.path(), &m, false, true);
        layout.places.lock()[3].as_mut().unwrap().folder = other.path().to_owned();
        std::fs::write(home.path().join("a.bin"), b"0123456789").unwrap();
        std::fs::create_dir_all(home.path().join("sub")).unwrap();
        std::fs::write(home.path().join("sub/b.bin.!qB"), b"012").unwrap();
        std::fs::write(other.path().join("d.bin.!qB"), b"0").unwrap();
        // The engine's look a moment ago said a.bin is not there: the check looks again.
        layout.found_already(&[(0, None)]);
        let disk = storage(&layout, 4);
        assert_eq!(disk.length_on_disk(0).unwrap(), Some(10));
        assert_eq!(layout.on_disk(0).unwrap(), home.path().join("a.bin"), "noted for the read");
        assert_eq!(disk.length_on_disk(1).unwrap(), Some(3));
        assert_eq!(disk.length_on_disk(2).unwrap(), None);
        assert_eq!(disk.length_on_disk(3).unwrap(), Some(1), "in its own folder");
        // Gone since it was found: not there any more, not an error.
        std::fs::remove_file(home.path().join("a.bin")).unwrap();
        assert_eq!(disk.length_on_disk(0).unwrap(), None);
        assert_eq!(layout.on_disk(0), None);
        // Both names at once: the files cannot be told apart.
        std::fs::write(home.path().join("sub/b.bin"), b"x").unwrap();
        assert!(disk.length_on_disk(1).is_err());

        assert_eq!(volume_root(home.path()).parent(), None, "a drive's root");
        assert!(volume_root(home.path()).is_dir());
        if cfg!(windows) {
            assert_eq!(volume_root(Path::new(r"D:\a\b")), Path::new(r"D:\"));
            assert_eq!(volume_root(Path::new(r"\\srv\share\a")), Path::new(r"\\srv\share\"));
            // A drive letter that is not there: its files are not said to be missing.
            let free = ('E'..='Z')
                .map(|l| format!("{l}:\\"))
                .find(|root| !Path::new(root).exists());
            if let Some(free) = free {
                let gone = DiskLayout::new(&Path::new(&free).join("Downloads"), &m, false, true);
                let err = storage(&gone, 4).length_on_disk(0).unwrap_err();
                assert!(format!("{err:#}").contains("Is its drive connected"), "{err:#}");
            }
        } else {
            assert_eq!(volume_root(Path::new("/Volumes/Ext/a")), Path::new("/Volumes/Ext"));
            assert_eq!(volume_root(Path::new("/Users/me/a")), Path::new("/"));
            let gone = DiskLayout::new(Path::new("/Volumes/no-such-drive-32/in"), &m, false, true);
            let err = storage(&gone, 4).length_on_disk(0).unwrap_err();
            assert!(format!("{err:#}").contains("Is its drive connected"), "{err:#}");
        }
    }

    /// Issue #32: a folder that is not there at all (a download moved away, or not begun) holds
    /// no file; a link to a folder that is gone (a junction, a drive mounted on a folder, then
    /// unplugged) or a folder that cannot be asked is an error, never an empty folder.
    #[test]
    fn a_folder_that_cannot_be_asked_is_not_an_empty_one() {
        let root = tempfile::tempdir().unwrap();
        let m = meta(&["a.bin", "sub/b.bin"]);
        let length = |folder: &Path, index| {
            let layout = DiskLayout::new(folder, &m, false, true);
            storage(&layout, 2).length_on_disk(index)
        };
        // Not there, nor any folder of it: nothing to read.
        let moved = root.path().join("moved/away");
        assert_eq!(length(&moved, 0).unwrap(), None);
        assert_eq!(length(&moved, 1).unwrap(), None);
        // A link whose folder is gone.
        let target = root.path().join("target");
        std::fs::create_dir(&target).unwrap();
        let link = root.path().join("link");
        #[cfg(windows)]
        {
            // A junction needs no rights of an administrator, unlike a symbolic link.
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&link)
                .arg(&target)
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(length(&link, 1).unwrap(), None, "the link leads to a folder");
        std::fs::remove_dir(&target).unwrap();
        let err = length(&link, 0).unwrap_err();
        assert!(format!("{err:#}").contains("Is its drive connected"), "{err:#}");
        let err = length(&link.join("deeper"), 1).unwrap_err();
        assert!(format!("{err:#}").contains("Is its drive connected"), "{err:#}");
        // A folder that cannot be looked into: what is in it is not known.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = root.path().join("locked");
            std::fs::create_dir(&locked).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
            // Root reads every folder: nothing to try then.
            if std::fs::read_dir(&locked).is_err() {
                assert!(length(&locked, 0).is_err());
                assert!(length(&locked.join("in"), 0).is_err());
            }
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// A storage over `layout`, as the session has it after the check.
    fn storage(layout: &Arc<DiskLayout>, files: usize) -> DiskStorage {
        DiskStorage {
            layout: layout.clone(),
            slots: layout.new_slots(files),
            checked: true,
        }
    }

    #[test]
    fn complete_files_are_closed_for_writing_once_their_data_is_on_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let m = meta(&["a.bin", "sub/b.bin"]);
        let layout = DiskLayout::new(dir.path(), &m, false, true);
        let disk = storage(&layout, 2);
        assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none(), "nothing yet");
        disk.pwrite_all(0, 0, b"0123456789").unwrap();
        disk.pwrite_all(1, 0, b"012").unwrap();
        assert!(dir.path().join("a.bin.!qB").exists() && dir.path().join("sub/b.bin.!qB").exists());
        let unflushed = || {
            layout
                .unflushed
                .iter()
                .map(|f| f.load(Ordering::SeqCst))
                .collect::<Vec<_>>()
        };
        assert_eq!(unflushed(), [true, true]);

        let progress = [10, 3];
        assert_eq!(layout.to_settle(&progress), [0], "only the complete one");
        layout.settle(&[0]);
        assert!(layout.to_settle(&progress).is_empty());
        assert_eq!(unflushed(), [false, true]);
        assert!(*layout.in_drive_cache.lock(), "the drive has not been told to write it yet");
        let mut buf = [0u8; 10];
        disk.pread_exact(0, 0, &mut buf).unwrap();
        assert_eq!(&buf, b"0123456789");
        assert!(layout.to_settle(&progress).is_empty(), "reading opens it for reading");

        layout.flush_data().unwrap();
        assert_eq!(unflushed(), [false, false]);
        assert!(!*layout.in_drive_cache.lock());

        // A pause closes everything; what was not flushed yet still is.
        disk.pwrite_all(1, 3, b"345").unwrap();
        let next = disk.take().unwrap();
        assert!(disk.pwrite_all(1, 6, b"6").is_err(), "the old storage is closed");
        layout.flush_data().unwrap();
        assert_eq!(unflushed(), [false, false]);

        // A file deleted by hand does not come back empty, with its pieces counted as there.
        std::fs::remove_file(dir.path().join("sub/b.bin.!qB")).unwrap();
        let err = next.pwrite_all(1, 6, b"6789").unwrap_err();
        assert!(format!("{err:#}").contains("gone from the disk"), "{err:#}");
        assert!(!dir.path().join("sub/b.bin.!qB").exists());
    }

    /// Issue #21: every rename, move, copy, change of size and removal moves the count that
    /// makes pieces taken on trust wait for a new hash; reads and writes of pieces do not, nor a
    /// size that is right already. A storage `take` makes shares it.
    #[test]
    fn changes_of_the_files_are_counted_for_the_upload_check() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let m = meta(&["a.bin", "b.bin"]);
        let layout = DiskLayout::new(dir.path(), &m, false, true);
        let disk = storage(&layout, 2);
        let seen = std::cell::Cell::new(disk.files_changed());
        let moved = |what: &str| {
            let now = disk.files_changed();
            assert!(now > seen.get(), "{what} was not counted");
            seen.set(now);
        };
        disk.pwrite_all(0, 0, b"0123456789").unwrap();
        disk.pwrite_all(1, 0, b"0123456789").unwrap();
        let mut buf = [0u8; 10];
        disk.pread_exact(0, 0, &mut buf).unwrap();
        disk.ensure_file_length(0, 10).unwrap();
        assert_eq!(disk.files_changed(), seen.get(), "writes, reads and a right size");

        layout.sync_names(&[10, 10]);
        moved("the .!qB ending dropped");
        layout.rename(0, Path::new("A.bin")).unwrap();
        moved("a rename");
        disk.ensure_file_length(1, 12).unwrap();
        moved("a change of size");
        std::fs::copy(dir.path().join("b.bin"), other.path().join("b.bin")).unwrap();
        layout.moved_to(1, &other.path().join("b.bin"), other.path());
        moved("a copy to another folder");
        disk.remove_file(0, Path::new("A.bin")).unwrap();
        moved("a removal");
        let next = disk.take().unwrap();
        assert_eq!(next.files_changed(), seen.get(), "shared by the storage after a pause");
    }

    /// Files kept in another folder for a while (`Seed::split`): found, made, named and renamed
    /// there; never pulled into the torrent's folder, not even over a file of that name there.
    #[test]
    fn a_file_in_another_folder_stays_in_it() {
        let home = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let m = meta(&["a.bin", "sub/b.bin", "c.bin"]);
        let layout = DiskLayout::new(home.path(), &m, false, true);
        for i in [1, 2] {
            layout.places.lock()[i].as_mut().unwrap().folder = other.path().to_owned();
        }
        assert_eq!(layout.folders(), [home.path(), other.path()]);
        std::fs::write(other.path().join("c.bin"), b"0123456789").unwrap();
        std::fs::write(home.path().join("c.bin"), b"not ours").unwrap();
        let disk = storage(&layout, 3);

        let mut buf = [0u8; 10];
        disk.pread_exact(2, 0, &mut buf).unwrap();
        assert_eq!(&buf, b"0123456789", "found in its own folder");
        assert_eq!(layout.on_disk(2).unwrap(), other.path().join("c.bin"));

        disk.pwrite_all(1, 0, b"012").unwrap();
        let marked = other.path().join("sub/b.bin.!qB");
        assert!(marked.exists(), "made there, with the ending");
        assert!(!home.path().join("sub").exists());
        assert!(layout.sync_names(&[0, 3, 10]).is_empty());
        assert_eq!(layout.on_disk(1).unwrap(), marked);
        disk.pwrite_all(1, 3, b"3456789").unwrap();
        assert!(layout.sync_names(&[0, 10, 10]).is_empty());
        assert_eq!(layout.on_disk(1).unwrap(), other.path().join("sub/b.bin"));
        assert!(other.path().join("sub/b.bin").exists() && !marked.exists());
        assert_eq!(layout.on_disk(2).unwrap(), other.path().join("c.bin"));
        assert_eq!(std::fs::read(home.path().join("c.bin")).unwrap(), b"not ours");

        layout.rename(1, Path::new("Extras/b2.bin")).unwrap().unwrap();
        assert!(other.path().join("Extras/b2.bin").exists());
        assert!(!home.path().join("Extras").exists());

        // Not opened yet (a paused download after a restart): renamed where it is.
        let fresh = DiskLayout::new(home.path(), &m, false, true);
        fresh.places.lock()[2].as_mut().unwrap().folder = other.path().to_owned();
        fresh.rename(2, Path::new("d.bin")).unwrap().unwrap();
        assert!(other.path().join("d.bin").exists() && !other.path().join("c.bin").exists());
        assert_eq!(std::fs::read(home.path().join("c.bin")).unwrap(), b"not ours");
        assert!(!home.path().join("d.bin").exists());
    }

    #[test]
    fn a_layout_puts_the_files_kept_apart_in_their_folder() {
        let m = meta(&["a.bin", "b.bin"]);
        let seed = crate::store::Seed {
            folder: "/h".into(),
            split: Some(crate::store::Split {
                folder: "/i".into(),
                files: [1].into(),
            }),
            ..Default::default()
        };
        let layout = DiskLayout::of_seed(&seed, &m, false, true);
        assert_eq!(layout.folders(), [Path::new("/h"), Path::new("/i")]);
        let places = layout.places.lock();
        assert_eq!(places[0].as_ref().unwrap().full(), Path::new("/h/a.bin"));
        assert_eq!(places[1].as_ref().unwrap().full(), Path::new("/i/b.bin"));
    }

    #[test]
    fn files_not_opened_yet_are_renamed_on_disk() {
        // A paused download after a restart: its storage never opened the files.
        let dir = tempfile::tempdir().unwrap();
        let m = meta(&["a.bin", "sub/b.bin", "c.bin"]);
        let layout = DiskLayout::new(dir.path(), &m, false, true);
        std::fs::write(dir.path().join("a.bin"), b"done").unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/b.bin.!qB"), b"part").unwrap();

        let moved = layout.rename(0, Path::new("A movie.bin")).unwrap();
        assert_eq!(
            moved,
            Some((dir.path().join("a.bin"), dir.path().join("A movie.bin")))
        );
        assert!(dir.path().join("A movie.bin").exists());
        assert!(!dir.path().join("a.bin").exists());
        assert_eq!(layout.on_disk(0), None, "still not opened");

        layout.rename(1, Path::new("Extras/b.bin")).unwrap();
        assert!(dir.path().join("Extras/b.bin.!qB").exists());
        assert!(!dir.path().join("sub/b.bin.!qB").exists());

        // Nothing on disk yet: only the name in the list changes.
        assert_eq!(layout.rename(2, Path::new("d.bin")).unwrap(), None);
        assert_eq!(layout.places.lock()[2].as_ref().unwrap().rel, Path::new("d.bin"));
        assert_eq!(
            layout.places.lock()[0].as_ref().unwrap().rel,
            Path::new("A movie.bin")
        );
    }
}
