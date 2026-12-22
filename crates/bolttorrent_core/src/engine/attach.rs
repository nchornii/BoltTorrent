//! A torrent on its way into its session in two steps (issue #11): what it needs from the disk is
//! found first, without `op_lock` and away from the async threads (`prepare`), and only then is
//! it checked against what the engine holds now and given to the session (`attach_prepared`).

use super::{
    look::{self, Look},
    *,
};

/// What a torrent needs from the disk before it goes into its session.
pub(super) struct Prepared {
    pub(super) bytes: Bytes,
    pub(super) meta: Metainfo,
    /// Intake: every name of every file in its folder, with the name `path_key` gives it, for the
    /// look at Air's files; or why one could not be had.
    pub(super) keys: anyhow::Result<Vec<(PathBuf, PathBuf)>>,
    /// Intake: by file index, the name the file has on disk now, if any (`DiskLayout`).
    pub(super) found: Vec<(usize, Option<PathBuf>)>,
    /// Intake: a saved bitfield is there, so its check reads a sample.
    pub(super) saved_bitfield: bool,
}

/// Reads the torrent's .torrent file and looks at its folders: `check_output_paths` in its folder
/// and in the folder of the files it keeps apart, `ensure_files_in_place` for a finished one, the
/// names `path_key` gives its files and where each is on disk. Blocks; asks nothing of `Shared`.
pub(super) fn prepare(seed: &Seed, data_dir: &Path, look: &mut Look) -> anyhow::Result<Prepared> {
    let (bytes, meta) = read_seed_metainfo(seed)?;
    plan(look, seed, &meta);
    look_at(seed, data_dir, look, bytes, meta)
}

/// `prepare` for the torrents of one drive, one after another: the folders they share are read
/// once.
fn prepare_group(seeds: &[Seed], data_dir: &Path) -> Vec<anyhow::Result<Prepared>> {
    let mut look = Look::default();
    let read: Vec<_> = seeds.iter().map(read_seed_metainfo).collect();
    for (seed, read) in seeds.iter().zip(&read) {
        if let Ok((_, meta)) = read {
            plan(&mut look, seed, meta);
        }
    }
    seeds
        .iter()
        .zip(read)
        .map(|(seed, read)| {
            let (bytes, meta) = read?;
            look_at(seed, data_dir, &mut look, bytes, meta)
        })
        .collect()
}

/// The names `look_at` will look for.
fn plan(look: &mut Look, seed: &Seed, meta: &Metainfo) {
    if seed.kind != Kind::Intake {
        return;
    }
    look.plan(&seed.folder, meta);
    if let Some(split) = &seed.split {
        look.plan(&split.folder, &paths::only_files(meta, &split.files));
    }
}

/// The drive a folder is on, as far as its path tells: torrents on one drive are looked at one
/// after another, the drives at the same time.
fn drive_of(folder: &Path) -> PathBuf {
    let mut parts = folder.components();
    match parts.next() {
        Some(Component::Prefix(prefix)) => PathBuf::from(prefix.as_os_str()),
        // A Mac's other drives are under /Volumes.
        Some(Component::RootDir) => match (parts.next(), parts.next()) {
            (Some(Component::Normal(top)), Some(Component::Normal(name))) if top == "Volumes" => {
                Path::new("/Volumes").join(name)
            }
            _ => PathBuf::from("/"),
        },
        _ => PathBuf::new(),
    }
}

/// What `prepare` finds, after `plan`.
fn look_at(
    seed: &Seed,
    data_dir: &Path,
    look: &mut Look,
    bytes: Bytes,
    meta: Metainfo,
) -> anyhow::Result<Prepared> {
    if seed.kind != Kind::Intake {
        return Ok(Prepared {
            bytes,
            meta,
            keys: Ok(Vec::new()),
            found: Vec::new(),
            saved_bitfield: false,
        });
    }
    if !meta.deleted.is_empty() {
        // A move made the folder anew, without the attribute.
        crate::disk::hide_kept_folder(&seed.folder);
    }
    let home = look.files(&seed.folder, &meta)?;
    let apart = match &seed.split {
        Some(split) => look.files(&split.folder, &paths::only_files(&meta, &split.files))?,
        None => Vec::new(),
    };
    // Each file where it is (`Seed::file_folder`): the ones kept apart in their folder.
    let kept_apart = |index: usize| seed.split.as_ref().is_some_and(|s| s.files.contains(&index));
    let mut where_now: HashMap<usize, &look::Placed> = home
        .iter()
        .filter(|p| !kept_apart(p.index))
        .map(|p| (p.index, p))
        .collect();
    where_now.extend(apart.iter().map(|p| (p.index, p)));
    if seed.finished_unix.is_some() {
        files_in_place(seed, &meta, &where_now)?;
    }
    let keys = home
        .iter()
        .chain(&apart)
        .flat_map(|p| p.paths.iter().cloned().zip(p.keys.iter().cloned()))
        .map(|(path, key)| key.map(|key| (path, key)).map_err(|e| anyhow!(e)))
        .collect();
    let mut found: Vec<(usize, Option<PathBuf>)> =
        where_now.values().map(|p| (p.index, p.on_disk())).collect();
    found.sort_unstable_by_key(|(index, _)| *index);
    let saved_bitfield = Id20::from_str(&seed.info_hash).is_ok_and(|id| {
        data_dir
            .join("session-intake")
            .join(format!("{id:?}.bitv"))
            .exists()
    });
    Ok(Prepared {
        bytes,
        meta,
        keys,
        found,
        saved_bitfield,
    })
}

/// `paths::ensure_files_in_place` from what `Look::files` saw: the same answer, the same words.
fn files_in_place(
    seed: &Seed,
    meta: &Metainfo,
    where_now: &HashMap<usize, &look::Placed>,
) -> anyhow::Result<()> {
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
        .filter(|f| !where_now.get(&f.index).is_some_and(|p| p.there.iter().any(|t| *t)))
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

impl Shared {
    /// `prepare` on a thread that may wait for the disk.
    pub(super) async fn prepare_off_thread(&self, seed: &Seed) -> anyhow::Result<Prepared> {
        let seed = seed.clone();
        let data = self.data_dir.clone();
        tokio::task::spawn_blocking(move || prepare(&seed, &data, &mut Look::default()))
            .await
            .context("Could not look at the files of the torrent")?
    }

    /// `prepare` for many torrents, in their order: those of one drive one after another on a
    /// thread of their own (a hard disk asked two things at once answers both slower), the
    /// drives at the same time.
    pub(super) async fn prepare_many(&self, seeds: &[Seed]) -> Vec<anyhow::Result<Prepared>> {
        let mut drives: Vec<(PathBuf, Vec<usize>)> = Vec::new();
        for (i, seed) in seeds.iter().enumerate() {
            let drive = drive_of(&seed.folder);
            match drives.iter_mut().find(|(d, _)| *d == drive) {
                Some((_, list)) => list.push(i),
                None => drives.push((drive, vec![i])),
            }
        }
        let jobs = drives.into_iter().map(|(_, list)| {
            let group: Vec<Seed> = list.iter().map(|&i| seeds[i].clone()).collect();
            let data = self.data_dir.clone();
            let job = tokio::task::spawn_blocking(move || prepare_group(&group, &data));
            async move { (list, job.await) }
        });
        let mut out: Vec<Option<anyhow::Result<Prepared>>> = seeds.iter().map(|_| None).collect();
        for (list, done) in futures::future::join_all(jobs).await {
            match done {
                Ok(results) => {
                    for (i, result) in list.into_iter().zip(results) {
                        out[i] = Some(result);
                    }
                }
                Err(e) => {
                    for i in list {
                        out[i] = Some(Err(anyhow!("Could not look at the files of the torrent: {e}")));
                    }
                }
            }
        }
        out.into_iter()
            .map(|r| r.unwrap_or_else(|| Err(anyhow!("Could not look at the files of the torrent"))))
            .collect()
    }

    /// A download writes to (and may later delete) every file of its torrent in its folder: none
    /// of them may be a file Air seeds, as `ensure_apart_from_air` says, by the names `prepare`
    /// found.
    pub(super) fn keys_apart_from_air(
        &self,
        keys: anyhow::Result<Vec<(PathBuf, PathBuf)>>,
    ) -> anyhow::Result<()> {
        let air = self.air_files();
        if air.is_empty() {
            return Ok(());
        }
        for (path, key) in keys? {
            if let Some(name) = air.owner(&key) {
                bail!(
                    "{} is being seeded in Air ({name}). The download would overwrite it. Choose a different folder",
                    path.display()
                );
            }
        }
        Ok(())
    }
}
