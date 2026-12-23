//! The names a download's files have on the disk: their own, the ending while they are unfinished
//! (`Endings`), and what is kept of the deleted ones. Which of the names a file has now is for
//! `DiskLayout` to know.

use super::*;

/// What qBittorrent appends to the name of a file that is not complete yet. Also the ending of
/// every download added before another could be chosen, and of every one brought over from
/// qBittorrent, until the chosen one takes its place (`engine/endings.rs`).
pub const INCOMPLETE_EXT: &str = ".!qB";

/// The longest ending of unfinished files that can be chosen, in UTF-16 units: a name has 255
/// (`name_units`), and the file's own needs the rest.
pub const MAX_SUFFIX_UTF16: usize = 24;
/// The longest name of a file or folder, in `name_units`.
pub(crate) const MAX_NAME: usize = 255;

/// The length of a name or a part of it as the drive counts it: Windows and a Mac in UTF-16 units,
/// Linux in bytes, of which a Russian letter takes two and a Chinese one three.
pub(crate) fn name_units(name: &str) -> usize {
    if cfg!(target_os = "linux") { name.len() } else { name.encode_utf16().count() }
}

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

/// `path` with `suffix` appended to its file name.
pub(crate) fn with_incomplete_ext(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Every name a download's file may have on disk: its own first, then the one with the ending of
/// unfinished files, then those with the endings before it.
pub(crate) fn names_of(path: &Path, endings: &Endings) -> Vec<PathBuf> {
    std::iter::once(path.to_owned())
        .chain(endings.all().map(|e| with_incomplete_ext(path, e)))
        .collect()
}

/// The ending of unfinished files `path` has, when it is one of the names of the file `full`.
pub(super) fn ending_of<'a>(path: &Path, full: &Path, endings: &'a Endings) -> Option<&'a str> {
    endings.all().find(|e| path == with_incomplete_ext(full, e))
}

/// Whether the files of the torrent can have `suffix` while unfinished: no other file of it has
/// that name (`a.mkv` and `a.mkv.part` with the ending `.part`; Windows ignores case), and none
/// gets too long for a name. One deleted from the disk (issue #34) counts: it may come back.
pub(crate) fn suffix_fits(meta: &Metainfo, suffix: &str) -> bool {
    let (small, units) = (suffix.to_lowercase(), name_units(suffix));
    let last = |f: &crate::PreviewFile| meta.own_path(f).last().cloned().unwrap_or_default();
    if meta
        .files
        .iter()
        .any(|f| name_units(&last(f)) + units > MAX_NAME)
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
    // An unfinished file needs room for its ending.
    let room = INCOMPLETE_EXT.len().max(name_units(suffix));
    ensure!(
        name_units(name) + room <= MAX_NAME,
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

/// Where what is kept of the deleted file `index` of torrent `info_hash` is, in the folder the
/// file was in. Two torrents may lie in one folder: the name tells them apart.
pub(crate) fn kept_path(info_hash: &str, index: usize) -> Vec<String> {
    let hash = info_hash.get(..16).unwrap_or(info_hash);
    vec![KEPT_FOLDER.to_owned(), format!("{hash}-{index}.kept")]
}

/// Where the parts of file `index`, left out of torrent `info_hash`, are in the folder for them
/// (issue #55, `Seed::part_of`): a folder for each torrent, a small file for each of its files.
pub(crate) fn part_path(folder: &Path, info_hash: &str, index: usize) -> PathBuf {
    folder.join(info_hash).join(format!("{index}{PART_EXT}"))
}

/// The ending of those small files.
pub(crate) const PART_EXT: &str = ".part";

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
