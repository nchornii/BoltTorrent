//! File ownership, aliases, and checks shared by add, rename, move and removal.
use super::*;
use std::collections::BTreeSet;

/// Every file the entries of Air or Intake use, with the torrent's name.
#[derive(Default)]
pub(super) struct Owned {
    files: HashMap<PathBuf, String>,
    /// Folders of torrents whose files could not be listed (a damaged .torrent, a drive that
    /// does not answer): everything in them counts as theirs.
    folders: Vec<(PathBuf, String)>,
}

impl Owned {
    pub(super) fn is_empty(&self) -> bool {
        self.files.is_empty() && self.folders.is_empty()
    }

    /// Whose file this is. `key` as `path_key` gives it.
    pub(super) fn owner(&self, key: &Path) -> Option<&str> {
        self.files.get(key).map(String::as_str).or_else(|| {
            self.folders
                .iter()
                .find(|(folder, _)| key.starts_with(folder))
                .map(|(_, name)| name.as_str())
        })
    }
}

impl Shared {
    /// Whose files are where. A download being moved uses its files in both folders, and one
    /// whose files are in two folders for a while (`Seed::split`) has them in its own folder
    /// as well: they come back there.
    pub(super) fn files_for_kind(&self, kind: Kind) -> Owned {
        let mut seeds: Vec<Seed> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| s.kind == kind)
            .cloned()
            .collect();
        if kind == Kind::Intake {
            let moving = self.moving.lock().clone();
            let targets: Vec<Seed> = seeds
                .iter()
                .filter_map(|seed| {
                    let folder = moving.get(&seed.info_hash)?.clone();
                    Some(Seed {
                        folder,
                        split: None,
                        ..seed.clone()
                    })
                })
                .collect();
            seeds.extend(targets);
        }
        let mut out = Owned::default();
        for seed in &seeds {
            let listed = self
                .metainfo(&seed.info_hash)
                .or_else(|_| read_seed_metainfo(seed).map(|(_, meta)| Arc::new(meta)))
                .and_then(|meta| {
                    let mut keys = Vec::new();
                    for file in &meta.files {
                        let rel: PathBuf = file.path.iter().collect();
                        let mut paths = vec![seed.folder.join(&rel)];
                        if seed.file_folder(file.index) != seed.folder {
                            paths.push(seed.file_folder(file.index).join(&rel));
                        }
                        for path in paths {
                            if kind == Kind::Intake {
                                // A download's unfinished file has its ending on disk.
                                for ending in meta.endings.all() {
                                    keys.push(path_key(&crate::disk::with_incomplete_ext(
                                        &path, ending,
                                    ))?);
                                }
                            }
                            keys.push(path_key(&path)?);
                        }
                    }
                    Ok(keys)
                });
            match listed {
                Ok(keys) => out
                    .files
                    .extend(keys.into_iter().map(|key| (key, seed.name.clone()))),
                Err(e) => {
                    // One such torrent must not stop every download.
                    tracing::debug!("The files of \"{}\" are not known: {e:#}", seed.name);
                    let folders = std::iter::once(&seed.folder).chain(seed.split.as_ref().map(|s| &s.folder));
                    for folder in folders {
                        let folder = path_key(folder)
                            .unwrap_or_else(|_| normalize_path_case(folder.as_os_str()));
                        out.folders.push((folder, seed.name.clone()));
                    }
                }
            }
        }
        out
    }

    /// `remember_these_air_files`, looked up now.
    #[cfg(test)]
    pub(super) fn remember_air_files(&self) -> impl Drop + '_ {
        self.remember_these_air_files(Arc::new(self.files_for_kind(Kind::Air)))
    }

    /// Air's files, looked up once for a batch of downloads that go into their session: with
    /// many of both, a lookup for each download took minutes (`load.rs` gives Air's list as it
    /// is now). Call with `op_lock` held, under which Air's list does not change; what it
    /// returns ends the use of that answer.
    pub(super) fn remember_these_air_files(&self, files: Arc<Owned>) -> impl Drop + '_ {
        struct Forget<'a>(&'a Shared);
        impl Drop for Forget<'_> {
            fn drop(&mut self) {
                *self.0.air_files.lock() = None;
            }
        }
        *self.air_files.lock() = Some(files);
        Forget(self)
    }

    /// Whose file `path` is now, by either of its names: Air's, or a download's in the list (the
    /// same torrent added again too), as `files_for_kind` counts them, but only the downloads
    /// whose folders hold it are looked at.
    pub(super) fn owner_of_file(&self, path: &Path) -> anyhow::Result<Option<String>> {
        let key = path_key(path)?;
        if let Some(name) = self.air_files().owner(&key) {
            return Ok(Some(name.to_owned()));
        }
        let moving = self.moving.lock().clone();
        let seeds: Vec<Seed> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| s.kind == Kind::Intake)
            .cloned()
            .collect();
        for seed in &seeds {
            let split = seed.split.as_ref().map(|s| (&s.folder, Some(&s.files)));
            let folders = std::iter::once((&seed.folder, None))
                .chain(split)
                .chain(moving.get(&seed.info_hash).map(|f| (f, None)));
            for (folder, only) in folders {
                let root = path_key(folder)?;
                if !key.starts_with(&root) {
                    continue;
                }
                let meta = match self
                    .metainfo(&seed.info_hash)
                    .or_else(|_| read_seed_metainfo(seed).map(|(_, meta)| Arc::new(meta)))
                {
                    Ok(meta) => meta,
                    // Its files are not known: everything in its folders counts as its.
                    Err(_) => return Ok(Some(seed.name.clone())),
                };
                let found = match only {
                    Some(files) => split_names(&root, &meta, files).any(|p| p == key),
                    None => download_names(&root, &meta).any(|p| p == key),
                };
                if found {
                    return Ok(Some(seed.shown_name().to_owned()));
                }
            }
        }
        Ok(None)
    }

    /// The first of `part` (some files of a download, in `folder`) that Air or another download
    /// of the list has as well, with its name: issue #34 deletes no file from under a torrent.
    pub(super) fn used_elsewhere(
        &self,
        folder: &Path,
        part: &Metainfo,
    ) -> anyhow::Result<Option<(PathBuf, String)>> {
        let root = path_key(folder)?;
        let wanted: HashSet<PathBuf> = download_names(&root, part).collect();
        // By the name the file has in the torrent, not by the key it is compared by.
        let shown = |key: &Path| {
            part.paths()
                .map(|(rel, _)| rel)
                .find(|rel| {
                    crate::disk::names_of(rel, &part.endings)
                        .iter()
                        .any(|name| normalize_path_case(root.join(name).as_os_str()) == key)
                })
                .map_or_else(|| key.to_owned(), |rel| folder.join(rel))
        };
        let air = self.air_files();
        if let Some((key, name)) = wanted.iter().find_map(|k| Some((k, air.owner(k)?))) {
            return Ok(Some((shown(key), name.to_owned())));
        }
        let moving = self.moving.lock().clone();
        let others: Vec<Seed> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| s.kind == Kind::Intake && s.info_hash != part.info_hash)
            .cloned()
            .collect();
        for seed in &others {
            let split = seed.split.as_ref().map(|s| (&s.folder, Some(&s.files)));
            let folders = std::iter::once((&seed.folder, None))
                .chain(split)
                .chain(moving.get(&seed.info_hash).map(|f| (f, None)));
            for (other, only) in folders {
                let other = path_key(other)?;
                if !root.starts_with(&other) && !other.starts_with(&root) {
                    continue;
                }
                let meta = self
                    .metainfo(&seed.info_hash)
                    .or_else(|_| read_seed_metainfo(seed).map(|(_, meta)| Arc::new(meta)))
                    .with_context(|| {
                        format!("The files of \"{}\" are not known", seed.shown_name())
                    })?;
                let shared = match only {
                    Some(files) => split_names(&other, &meta, files).find(|p| wanted.contains(p)),
                    None => download_names(&other, &meta).find(|p| wanted.contains(p)),
                };
                if let Some(path) = shared {
                    return Ok(Some((shown(&path), seed.shown_name().to_owned())));
                }
            }
        }
        Ok(None)
    }

    pub(super) fn air_files(&self) -> Arc<Owned> {
        let remembered = self.air_files.lock().clone();
        remembered.unwrap_or_else(|| Arc::new(self.files_for_kind(Kind::Air)))
    }

    /// A download writes to (and may later delete) every file of its torrent in its folder.
    /// None of them may be a file Air seeds: that file is the user's original.
    pub(super) fn ensure_apart_from_air(
        &self,
        folder: &Path,
        meta: &Metainfo,
    ) -> anyhow::Result<()> {
        let air = self.air_files();
        if air.is_empty() {
            return Ok(());
        }
        for (rel, _) in meta.paths() {
            // Its unfinished name too: the download writes there while the file is unfinished.
            for path in crate::disk::names_of(&folder.join(&rel), &meta.endings) {
                if let Some(name) = air.owner(&path_key(&path)?) {
                    anyhow::bail!(
                        "{} is being seeded in Air ({name}). The download would overwrite it. Choose a different folder",
                        path.display()
                    );
                }
            }
        }
        Ok(())
    }

    pub(super) fn ensure_apart_from_intake(
        &self,
        folder: &Path,
        meta: &Metainfo,
    ) -> anyhow::Result<()> {
        self.ensure_not_deleting(folder, meta)?;
        let intake = self.files_for_kind(Kind::Intake);
        for (rel, _) in meta.paths() {
            let path = folder.join(rel);
            if let Some(name) = intake.owner(&path_key(&path)?) {
                bail!(
                    "{} belongs to the download \"{name}\". Remove it from the list first and keep its files",
                    path.display()
                );
            }
        }
        Ok(())
    }

    /// Old lists can contain multiple downloads writing the same file. Block both
    /// owners before either one starts. Scan the list only once per session restore.
    pub(super) fn saved_download_conflicts(&self, seeds: &[Seed]) -> HashMap<String, PathBuf> {
        let mut owners = HashMap::new();
        let mut conflicts = HashMap::new();
        for seed in seeds.iter().filter(|s| s.kind == Kind::Intake) {
            let (Ok(root), Ok(meta)) = (path_key(&seed.folder), self.metainfo(&seed.info_hash))
            else {
                // attach reports a missing torrent or inaccessible folder separately.
                continue;
            };
            let apart = seed.split.as_ref().and_then(|split| {
                let root = path_key(&split.folder).ok()?;
                Some(split_names(&root, &meta, &split.files).collect::<Vec<_>>())
            });
            for path in download_names(&root, &meta).chain(apart.into_iter().flatten()) {
                if let Some(other) = owners.insert(path.clone(), &seed.info_hash) {
                    conflicts.insert(other.clone(), path.clone());
                    conflicts.insert(seed.info_hash.clone(), path);
                }
            }
        }
        conflicts
    }

    /// The files of a removed download may still be on their way out ("remove with files").
    pub(super) fn ensure_not_deleting(&self, folder: &Path, meta: &Metainfo) -> anyhow::Result<()> {
        let deleting: Vec<_> = self.deleting.lock().values().cloned().collect();
        if deleting.is_empty() {
            return Ok(());
        }
        let wanted: HashSet<_> = download_names(&path_key(folder)?, meta).collect();
        for (old, info) in deleting {
            if download_names(&path_key(&old)?, &info).any(|p| wanted.contains(&p)) {
                return Err(MoveBusy(format!(
                    "The files of \"{}\" in this folder are still being deleted. Try again when that is done",
                    info.name
                ))
                .into());
            }
        }
        Ok(())
    }

    /// `check_download_paths` where a download's files are: in its folder, and the files it
    /// keeps apart for a while in theirs (`Seed::split`).
    pub(super) fn check_seed_paths(&self, seed: &Seed, meta: &Metainfo) -> anyhow::Result<()> {
        self.check_download_paths(&seed.folder, meta)?;
        if let Some(split) = &seed.split {
            self.check_download_paths(&split.folder, &only_files(meta, &split.files))?;
        }
        Ok(())
    }

    /// Both names are reserved even before a queued download has opened its files.
    /// A move reserves its new paths as well until the record changes folders.
    pub(super) fn check_download_paths(
        &self,
        folder: &Path,
        meta: &Metainfo,
    ) -> anyhow::Result<()> {
        check_output_paths(folder, meta)?;
        self.ensure_apart_from_air(folder, meta)?;
        self.ensure_not_deleting(folder, meta)?;
        let root = path_key(folder)?;
        let wanted: HashSet<_> = download_names(&root, meta).collect();
        let moving = self.moving.lock().clone();
        let others: Vec<_> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| s.kind == Kind::Intake && s.info_hash != meta.info_hash)
            .map(|s| {
                (
                    s.info_hash.clone(),
                    s.folder.clone(),
                    s.shown_name().to_owned(),
                    s.split.clone(),
                )
            })
            .collect();
        for (hash, old, name, split) in others {
            if let Some(split) = split {
                // Its files kept in another folder for a while.
                let other_root = path_key(&split.folder)?;
                if root.starts_with(&other_root) || other_root.starts_with(&root) {
                    let info = self.metainfo(&hash).with_context(|| {
                        format!("Could not check the file paths for torrent \"{name}\"")
                    })?;
                    if let Some(path) =
                        split_names(&other_root, &info, &split.files).find(|p| wanted.contains(p))
                    {
                        bail!(
                            "{} belongs to the download \"{name}\". Choose a different folder",
                            path.display()
                        );
                    }
                }
            }
            for other in std::iter::once(&old).chain(moving.get(&hash)) {
                let other_root = path_key(other)?;
                if !root.starts_with(&other_root) && !other_root.starts_with(&root) {
                    continue;
                }
                let info = self.metainfo(&hash).with_context(|| {
                    format!("Could not check the file paths for torrent \"{name}\"")
                })?;
                if let Some(path) = download_names(&other_root, &info).find(|p| wanted.contains(p))
                {
                    if other != &old {
                        return Err(MoveBusy(format!(
                            "The download \"{name}\" is being moved to {}. Try again when that move is done",
                            path.display()
                        ))
                        .into());
                    }
                    bail!(
                        "{} belongs to the download \"{name}\". Choose a different folder",
                        path.display()
                    );
                }
            }
        }
        Ok(())
    }
}

/// Refuses a finished download whose files were deleted or moved by hand, or whose drive is not
/// there. Attached without this, it would count as a new download into empty files.
pub(super) fn ensure_files_in_place(seed: &Seed, meta: &Metainfo) -> anyhow::Result<()> {
    let wanted: Vec<_> = meta
        .files
        .iter()
        .filter(|f| {
            f.length > 0
                && seed
                    .only_files
                    .as_ref()
                    .is_none_or(|chosen| chosen.contains(&f.index))
        })
        .collect();
    let missing = wanted
        .iter()
        .filter(|f| {
            let path = seed
                .file_folder(f.index)
                .join(f.path.iter().collect::<PathBuf>());
            !crate::disk::names_of(&path, &seed.endings())
                .iter()
                .any(|p| p.try_exists().unwrap_or(false))
        })
        .count();
    // No ": " in these messages: the window translates them link by link at ": ".
    let todo = "Put them back and check again. A check without them downloads them once more";
    let folder = seed.folder.display();
    ensure!(
        missing < wanted.len() || wanted.is_empty(),
        "The files are not in {folder}. {todo}"
    );
    ensure!(
        missing == 0,
        "{missing} of {} files are not in {folder}. {todo}",
        wanted.len()
    );
    Ok(())
}

/// There is nothing at the path. One that goes through a file is told apart on a Mac; on Windows
/// it is not found like any other.
pub(super) fn is_absent(e: &std::io::Error) -> bool {
    use std::io::ErrorKind;
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

pub(super) fn normalize_path_case(part: &std::ffi::OsStr) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(part.to_string_lossy().replace('/', "\\").to_lowercase())
    } else if cfg!(target_os = "macos") {
        // A Mac's drive keeps the case of a name and ignores it, as Windows does.
        PathBuf::from(part.to_string_lossy().to_lowercase())
    } else {
        PathBuf::from(part)
    }
}

pub(super) fn path_key(path: &Path) -> anyhow::Result<PathBuf> {
    let full =
        std::path::absolute(path).with_context(|| format!("Invalid path: {}", path.display()))?;
    for ancestor in full.ancestors().take_while(|path| path.is_absolute()) {
        let mut canonical = match std::fs::canonicalize(ancestor) {
            Ok(path) => path,
            Err(e) if is_absent(&e) => continue,
            Err(e) => {
                return Err(e).with_context(|| format!("Could not check {}", path.display()));
            }
        };
        let tail = full.strip_prefix(ancestor).expect("ancestor is a prefix");
        for component in tail.components() {
            match component {
                Component::ParentDir => {
                    canonical.pop();
                }
                Component::Normal(name) => canonical.push(name),
                _ => {}
            }
        }
        return Ok(normalize_path_case(canonical.as_os_str()));
    }
    Ok(normalize_path_case(full.as_os_str()))
}

/// root has already been canonicalized. All components below it are checked for links.
fn download_names(root: &Path, meta: &Metainfo) -> impl Iterator<Item = PathBuf> {
    meta.paths()
        .flat_map(move |(rel, _)| crate::disk::names_of(&root.join(rel), &meta.endings))
        .map(|p| normalize_path_case(p.as_os_str()))
}

/// The torrent with only these files: what is checked in the folder they are kept in.
pub(super) fn only_files(meta: &Metainfo, files: &BTreeSet<usize>) -> Metainfo {
    let mut part = meta.clone();
    part.files.retain(|f| files.contains(&f.index));
    part
}

/// `download_names` of the files of `Seed::split` only, in their folder.
fn split_names<'a>(
    root: &'a Path,
    meta: &'a Metainfo,
    files: &'a BTreeSet<usize>,
) -> impl Iterator<Item = PathBuf> + 'a {
    meta.files
        .iter()
        .filter(|f| files.contains(&f.index))
        .flat_map(move |f| {
            crate::disk::names_of(&root.join(f.path.iter().collect::<PathBuf>()), &meta.endings)
        })
        .map(|p| normalize_path_case(p.as_os_str()))
}

pub(super) fn check_output_paths(folder: &Path, meta: &Metainfo) -> anyhow::Result<()> {
    fn check(path: &Path, directory: bool) -> anyhow::Result<bool> {
        let metadata = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if is_absent(&e) => return Ok(false),
            Err(e) => {
                return Err(e).with_context(|| format!("Could not check {}", path.display()));
            }
        };
        // Symbolic links and junctions, which lead elsewhere. Other marks of the same kind do
        // not: OneDrive puts one on every file and folder it keeps.
        ensure!(
            !metadata.is_symlink()
                && if directory {
                    metadata.is_dir()
                } else {
                    metadata.is_file()
                },
            "Unsafe download path: {}",
            path.display()
        );
        Ok(true)
    }

    ensure!(!folder.as_os_str().is_empty(), "Choose a download folder");
    // The folder itself may be a link: the user chose it, or made it so. Whose files are there
    // is compared by where it leads (`path_key`).
    match std::fs::metadata(folder) {
        Ok(meta) => ensure!(
            meta.is_dir(),
            "Unsafe download path: {}",
            folder.display()
        ),
        Err(e) if is_absent(&e) => {}
        Err(e) => return Err(e).with_context(|| format!("Could not check {}", folder.display())),
    }
    let mut names = HashSet::new();
    for (file, _) in meta.paths() {
        for rel in crate::disk::names_of(&file, &meta.endings) {
            ensure!(
                names.insert(normalize_path_case(rel.as_os_str())),
                "Two files in the torrent would use the same path: {}",
                rel.display()
            );
        }
        let mut path = folder.to_owned();
        if let Some(parent) = file.parent() {
            for part in parent.components() {
                path.push(part);
                check(&path, true)?;
            }
        }
        let path = folder.join(file);
        let mut there: Option<PathBuf> = None;
        for name in crate::disk::names_of(&path, &meta.endings) {
            if !check(&name, false)? {
                continue;
            }
            if let Some(first) = &there {
                bail!(
                    "Both {} and {} exist. Move one of them away first",
                    first.display(),
                    name.display()
                );
            }
            there = Some(name);
        }
    }
    Ok(())
}
