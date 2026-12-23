//! The bytes after the end of a file that is longer than the torrent says (issue #42) are cut off:
//! only when the person said so, only when every piece of the file was found whole and the file has
//! not changed since, and never of a file of Air, a link, a file another torrent has too, or one a
//! program has open.

use super::*;
use crate::file_found::CutFiles;

/// Opens the file so that nobody else has it open meanwhile, where the system can say so.
fn open_alone(path: &Path) -> anyhow::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.share_mode(0);
    }
    options.open(path).map_err(|e| match e.raw_os_error() {
        // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
        Some(32 | 33) if cfg!(windows) => {
            anyhow!("{} is open in another program. Close it and try again", path.display())
        }
        _ => anyhow::Error::new(e).context(format!("Could not cut {}", path.display())),
    })
}

/// How many names the file has on its drive.
fn names(file: &std::fs::File) -> std::io::Result<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle as _;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the File owns the live handle and info is writable throughout the call.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(u64::from(info.nNumberOfLinks))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        Ok(file.metadata()?.nlink())
    }
}

/// Cuts one file to `length`. The bytes that went, and the file as it is now.
fn cut_one(path: &Path, read: &Stamp, length: u64) -> anyhow::Result<(u64, Option<Stamp>)> {
    let link = std::fs::symlink_metadata(path)
        .with_context(|| format!("Could not check {}", path.display()))?;
    ensure!(!link.is_symlink() && link.is_file(), "{} is a link", path.display());
    let file = open_alone(path)?;
    ensure!(names(&file)? == 1, "{} is a link", path.display());
    ensure!(
        Stamp::read(&file)?.unchanged(read),
        "{} changed since it was checked. Check it again",
        path.display()
    );
    let there = file.metadata()?.len();
    ensure!(there > length, "{} is not longer than it should be", path.display());
    file.set_len(length).with_context(|| format!("Could not cut {}", path.display()))?;
    file.sync_all().with_context(|| format!("Could not cut {}", path.display()))?;
    Ok((there - length, Stamp::read(&file).ok()))
}

impl Engine {
    /// Cuts the bytes off the ends of these files that the torrent does not have. Each was checked
    /// before (`check_files`) and found good and longer than it should be, and has not changed
    /// since; any other stays as it is, with the reason. The person was asked, with the number of
    /// bytes.
    pub fn cut_extra(&self, hash: &str, files: Vec<usize>) -> Answer<CutFiles> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.cut_extra(&hash, files).await })
    }
}

impl Shared {
    pub(super) async fn cut_extra(&self, hash: &str, files: Vec<usize>) -> anyhow::Result<CutFiles> {
        let _guard = self.lock_open().await?;
        let seed = self.seed(hash)?;
        ensure!(
            seed.kind == Kind::Intake,
            "Air seeds your own files and never changes one"
        );
        self.ensure_not_moving(hash)?;
        self.ensure_drop_over(hash)?;
        ensure!(
            !self.file_checks.is_on(hash),
            "Its files are being checked. Try again when that is done"
        );
        let meta = self.metainfo(hash)?;
        let mut out = CutFiles::default();
        let mut plan = Vec::new();
        for index in files.into_iter().collect::<BTreeSet<_>>() {
            match self.plan_cut(&seed, &meta, index) {
                Ok(cut) => plan.push(cut),
                Err(e) => out.kept.push((index, format!("{e:#}"))),
            }
        }
        if plan.is_empty() {
            return Ok(out);
        }
        // Its own handles are closed for it. The queue lets it run on right after.
        let session = self.session(seed.kind);
        if let Some(session) = &session
            && let Some(handle) = torrent_handle(Some(session), hash)
            && handle.live().is_some()
        {
            self.collect(seed.kind, session);
            super::super::asked::pause_handle(session, &handle).await?;
        }
        let done = tokio::task::spawn_blocking(move || {
            plan.into_iter()
                .map(|(index, path, stamp, length)| (index, length, cut_one(&path, &stamp, length)))
                .collect::<Vec<_>>()
        })
        .await
        .context("Could not cut the files")?;
        for (index, length, cut) in done {
            match cut {
                Ok((bytes, stamp)) => {
                    let mut found = self.file_checks.found.lock();
                    if let Some(kept) = found.get_mut(hash).and_then(|f| f.get_mut(&index)) {
                        (kept.found.on_disk, kept.stamp) = (Some(length), stamp);
                    }
                    out.cut.push((index, bytes));
                }
                Err(e) => out.kept.push((index, format!("{e:#}"))),
            }
        }
        for (index, bytes) in &out.cut {
            let name = meta.files.iter().find(|f| f.index == *index).and_then(|f| f.path.last());
            let name = name.map(String::as_str).unwrap_or_default().replace(": ", " - ");
            let text = format!("Extra bytes cut off the end of a file: {name}: {bytes}");
            tracing::info!("\"{}\": {text}", seed.shown_name());
            self.event(EventKind::CheckDone, Some(&seed), &text);
        }
        self.finish_action(seed.kind).await?;
        Ok(out)
    }

    /// Where the file is that may be cut, as it was when it was read, and its length in the
    /// torrent.
    fn plan_cut(
        &self,
        seed: &Seed,
        meta: &Metainfo,
        index: usize,
    ) -> anyhow::Result<(usize, PathBuf, Stamp, u64)> {
        let file = meta
            .files
            .iter()
            .find(|f| f.index == index)
            .with_context(|| format!("There is no file {index} in this torrent"))?;
        let kept = (self.file_checks.found.lock().get(&seed.info_hash))
            .and_then(|found| found.get(&index).cloned())
            .context("Check the file first")?;
        ensure!(
            matches!(kept.found.verdict(), FileVerdict::Longer { .. }),
            "Only a file that was found whole, with something after its end, can be cut"
        );
        let folder = seed.file_folder(index);
        let path = folder.join(file.path.iter().collect::<PathBuf>());
        let path = crate::disk::names_of(&path, &meta.endings)
            .into_iter()
            .find(|p| p.is_file())
            .with_context(|| format!("{} is gone", path.display()))?;
        let stamp = kept.stamp.with_context(|| {
            format!("{} changed since it was checked. Check it again", path.display())
        })?;
        // Not through a link, and nobody else's.
        let part = paths::only_files(meta, &[index].into());
        paths::check_output_paths(folder, &part)?;
        if let Some((path, name)) = self.used_elsewhere(folder, &part)? {
            bail!("{} is a file of \"{name}\" too", path.display());
        }
        Ok((index, path, stamp, file.length))
    }
}
