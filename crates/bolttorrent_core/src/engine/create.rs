//! A new .torrent from a file or a folder, and its files into the list from where they lie.

use super::*;
use crate::preflight::validate_component;

/// What `Engine::create_torrent` makes.
#[derive(Debug, Clone, Default)]
pub struct CreateRequest {
    /// A file or a folder.
    pub path: PathBuf,
    /// The torrent's name. Default: the name of the file or folder.
    pub name: Option<String>,
    /// Announce URLs (http, https, udp), in order; each one is a tier of its own.
    pub trackers: Vec<String>,
    /// Sets `private=1`: no DHT, PEX or LSD for this torrent in any client.
    pub private: bool,
    /// A power of two from 16 KiB to 64 MiB. None = about 1500 pieces.
    pub piece_length: Option<u32>,
    pub comment: Option<String>,
    /// Where to write the .torrent file.
    pub output: PathBuf,
    /// Seed it right away from `path`, on this network.
    pub seed: Option<Kind>,
    /// v1 (default), v2 or hybrid (BEP 52).
    pub format: librqbit::TorrentFormat,
    /// The tier of each tracker in `trackers`. Empty: each tracker its own tier.
    pub tracker_tiers: Vec<u32>,
    /// BEP 19 web seeds (http, https).
    pub web_seeds: Vec<String>,
    /// `source` in the info dict (private trackers).
    pub source: Option<String>,
    /// Leave out files and folders whose names start with a dot.
    pub ignore_dotfiles: bool,
    /// v1 only: pad files put files of at least this many bytes at piece boundaries.
    pub align_files_from: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Created {
    pub info_hash: String,
    pub name: String,
    pub total_bytes: u64,
    pub piece_length: u32,
    pub pieces: u32,
    /// The .torrent file written.
    pub file: PathBuf,
    /// BEP 52: the v2 info hash (64 hex digits) of a v2 or hybrid torrent.
    pub info_hash_v2: Option<String>,
    /// The file was made, but the list did not take it: why.
    pub seed_error: Option<String>,
}

/// Clears the "torrent being created" slot when the creation ends, however it ends.
struct CreatingSlot<'a>(&'a Mutex<Option<Arc<CreateTorrentProgress>>>);

impl Drop for CreatingSlot<'_> {
    fn drop(&mut self) {
        *self.0.lock() = None;
    }
}

impl Engine {
    /// Makes a .torrent file from a file or a folder (one at a time) and, with `seed`, adds it
    /// to Air.
    pub async fn create_torrent(&self, req: CreateRequest) -> anyhow::Result<Created> {
        self.run(|sh| async move { sh.create_torrent(req).await })
            .await
    }

    /// (bytes hashed, bytes in total) while a torrent is being created.
    pub fn create_progress(&self) -> Option<(u64, u64)> {
        self.shared.creating.lock().as_ref().map(|p| p.get())
    }

    /// Stops the torrent being created; create_torrent then fails with "Torrent creation
    /// cancelled" and writes nothing.
    pub fn cancel_create(&self) {
        if let Some(p) = self.shared.creating.lock().as_ref() {
            p.cancel();
        }
    }
}

impl Shared {
    pub(super) async fn create_torrent(self: &Arc<Self>, req: CreateRequest) -> anyhow::Result<Created> {
        ensure!(!self.shutdown.is_cancelled(), "Engine stopped");
        let path = std::path::absolute(&req.path)
            .with_context(|| format!("Invalid path: {}", req.path.display()))?;
        let source = tokio::fs::metadata(&path)
            .await
            .with_context(|| format!("Path not found: {}", path.display()))?;
        ensure!(
            source.is_file() || source.is_dir(),
            "{} is neither a file nor a folder",
            path.display()
        );
        let name = req
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        if let Some(name) = name {
            validate_component(name)?;
            ensure!(
                !(source.is_file()
                    && req.seed.is_some()
                    && path.file_name() != Some(name.as_ref())),
                "To seed a file, the torrent name must match the file name"
            );
        }
        let mut trackers = Vec::new();
        let mut tracker_tiers = Vec::new();
        for (i, tracker) in req.trackers.iter().enumerate() {
            let tracker = tracker.trim();
            if tracker.is_empty() {
                continue;
            }
            let url = url::Url::parse(tracker)
                .ok()
                .filter(|u| matches!(u.scheme(), "http" | "https" | "udp") && u.has_host());
            ensure!(url.is_some(), "Invalid tracker URL: {}", sanitize(tracker));
            if !trackers.iter().any(|t| t == tracker) {
                trackers.push(tracker.to_owned());
                // No tiers given: each tracker its own tier (as before).
                tracker_tiers.push(req.tracker_tiers.get(i).copied().unwrap_or(i as u32));
            }
        }
        let mut web_seeds = Vec::new();
        for seed in req.web_seeds.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let url = url::Url::parse(seed)
                .ok()
                .filter(|u| matches!(u.scheme(), "http" | "https") && u.has_host());
            ensure!(url.is_some(), "Invalid web seed URL: {}", sanitize(seed));
            if !web_seeds.iter().any(|s| s == seed) {
                web_seeds.push(seed.to_owned());
            }
        }
        if let Some(length) = req.piece_length {
            ensure!(
                length.is_power_of_two() && (16 * 1024..=64 * 1024 * 1024).contains(&length),
                "Piece size must be a power of two from 16 KiB to 64 MiB"
            );
        }
        let output = std::path::absolute(&req.output)
            .with_context(|| format!("Invalid path: {}", req.output.display()))?;
        ensure!(
            output.file_name().is_some() && !output.is_dir(),
            "Choose an output .torrent file"
        );
        {
            let _guard = self.op_lock.lock().await;
            self.check_torrent_output(&path, source.is_dir(), &output)?;
        }

        let progress = Arc::new(CreateTorrentProgress::default());
        {
            let mut creating = self.creating.lock();
            ensure!(
                creating.is_none(),
                "Another torrent is already being created"
            );
            *creating = Some(progress.clone());
        }
        let _slot = CreatingSlot(&self.creating);
        let created = create_torrent(
            &path,
            CreateTorrentOptions {
                name,
                trackers,
                piece_length: req.piece_length,
                private: req.private,
                comment: req
                    .comment
                    .as_deref()
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(str::to_owned),
                progress: Some(progress),
                web_seeds,
                format: req.format,
                tracker_tiers,
                source: req.source.clone(),
                ignore_dotfiles: req.ignore_dotfiles,
                align_files_from: req.align_files_from,
            },
            &BlockingSpawner::new(1),
        )
        .await
        .map_err(|e| {
            if e.is::<librqbit::CreateTorrentCancelled>() {
                anyhow!("Torrent creation cancelled")
            } else {
                anyhow!("Could not create torrent: {e:#}")
            }
        })?;
        let bytes = created.as_bytes()?;
        let piece_length = created.meta.info.data.piece_length;
        let meta = Metainfo::from_torrent(created.meta)?;
        let pieces = meta.pieces;
        let path = {
            let _guard = self.lock_open().await?;
            let output = output.clone();
            let shared = self.clone();
            let is_dir = source.is_dir();
            tokio::task::spawn_blocking(move || {
                shared.check_torrent_output(&path, is_dir, &output)?;
                write_torrent_output(&output, &bytes)?;
                anyhow::Ok(path)
            })
            .await??
        };
        let mut result = Created {
            seed_error: None,
            info_hash_v2: meta.info_hash_v2.clone(),
            info_hash: meta.info_hash,
            name: meta.name,
            total_bytes: meta.total_bytes,
            piece_length,
            pieces,
            file: output.clone(),
        };
        if let Some(kind) = req.seed {
            let seeded = self
                .add_request(own_files(Source::File(output), kind, path, source.is_dir()))
                .await;
            // Hours of hashing are done and the file is there: that is no failure to make it.
            if let Err(e) = seeded {
                tracing::warn!("\"{}\" was created but not added: {e:#}", result.name);
                result.seed_error = Some(format!("{e:#}"));
            }
        }
        Ok(result)
    }

    fn check_torrent_output(
        &self,
        source: &Path,
        is_dir: bool,
        output: &Path,
    ) -> anyhow::Result<()> {
        let source_key = path_key(source)?;
        let output_key = path_key(output)?;
        // Renaming replaces the directory entry, even when it points outside the source.
        let entry_key = path_key(
            output
                .parent()
                .context("Choose an output folder for the .torrent file")?,
        )?
        .join(normalize_path_case(
            output
                .file_name()
                .context("Choose an output .torrent file")?,
        ));
        if is_dir {
            ensure!(
                !output_key.starts_with(&source_key) && !entry_key.starts_with(&source_key),
                "The .torrent file cannot be saved inside the source folder"
            );
        } else {
            ensure!(
                output_key != source_key && entry_key != source_key,
                "The .torrent file cannot be the source file"
            );
        }
        let air = self.files_for_kind(Kind::Air);
        for key in [&output_key, &entry_key] {
            if let Some(name) = key.ancestors().find_map(|path| air.owner(path)) {
                bail!(
                    "{} is being seeded in Air ({name}). Choose a different output .torrent file",
                    output.display()
                );
            }
        }
        Ok(())
    }
}

/// Adds a torrent just made from `path`, seeding the files from where they are. Air does that
/// by itself; on the regular network they are a download that is already there. The options for
/// new downloads are not for the user's originals, so none of them applies: no folder of their
/// own, no automatic folder, no move once finished, no share limit whose action could delete
/// them.
pub(super) fn own_files(source: Source, kind: Kind, path: PathBuf, is_dir: bool) -> AddRequest {
    let (folder, opts) = match kind {
        Kind::Air => (path, Default::default()),
        Kind::Intake => {
            let base = if is_dir {
                path
            } else {
                path.parent().map(Path::to_owned).unwrap_or(path)
            };
            let opts = crate::adding::AddOptions {
                layout: Some(crate::adding::ContentLayout::NoSubfolder),
                auto_tmm: Some(false),
                // Not filed by a category's name rules either (issue #19): its tags, speed
                // limits and folders are for new downloads.
                category: Some(String::new()),
                stop_condition: Some(crate::adding::StopCondition::None),
                files_chosen: true,
                carried: Some(Box::new(crate::adding::Carried {
                    finished_unix: Some(unix_now()),
                    limits: crate::share::SeedLimits {
                        ratio: crate::share::LimitChoice::Unlimited,
                        seed_time_mins: crate::share::LimitChoice::Unlimited,
                        inactive_mins: crate::share::LimitChoice::Unlimited,
                        action: None,
                    },
                    ..Default::default()
                })),
                ..Default::default()
            };
            (base, opts)
        }
    };
    AddRequest {
        source,
        kind,
        folder,
        only_files: None,
        start_paused: false,
        ratio_limit: None,
        opts,
    }
}

fn write_torrent_output(output: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let dir = output
        .parent()
        .context("Choose an output folder for the .torrent file")?;
    std::fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    let write = || -> std::io::Result<()> {
        // Not `tempfile_in` and `persist`, for the reasons `store::write_atomic` gives: the empty
        // file the Web UI makes to hold the name may be open in the virus scan of a file just
        // made, or in a client that waits for the .torrent.
        let mut tmp = tempfile::Builder::new()
            .prefix(".bolttorrent-")
            .make_in(dir, |p| std::fs::File::create_new(p))?;
        tmp.write_all(bytes)?;
        tmp.as_file().sync_all()?;
        std::fs::rename(tmp.path(), output)?;
        tmp.disable_cleanup(true);
        Ok(())
    };
    write().with_context(|| format!("Could not write {}", output.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name the Web UI holds with an empty file is filled even while something reads that
    /// file (the virus scan of a file just made, a client waiting for it), and the .torrent is
    /// not marked temporary.
    #[test]
    fn a_new_torrent_replaces_its_placeholder_while_it_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("out").join("made.torrent");
        std::fs::create_dir_all(output.parent().unwrap()).unwrap();
        std::fs::File::create_new(&output).unwrap();
        // Opened as Rust and most programs open a file to read it: they let it be deleted.
        let reader = std::fs::File::open(&output).unwrap();
        write_torrent_output(&output, b"d4:infode").unwrap();
        drop(reader);
        assert_eq!(std::fs::read(&output).unwrap(), b"d4:infode");
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt as _;
            const TEMPORARY: u32 = 0x100;
            assert_eq!(std::fs::metadata(&output).unwrap().file_attributes() & TEMPORARY, 0);
        }
        let left: Vec<_> = std::fs::read_dir(output.parent().unwrap()).unwrap().collect();
        assert_eq!(left.len(), 1, "no temporary file is left: {left:?}");
    }
}
