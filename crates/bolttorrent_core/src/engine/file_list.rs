//! The files of a torrent: how much is there of each, and which of them a download fetches.

use super::*;

impl Engine {
    pub fn files(&self, hash: &str) -> anyhow::Result<Vec<FileRow>> {
        if let Some(files) = self.shared.direct_files(hash) {
            return Ok(files);
        }
        let seed = self.shared.seed(hash)?;
        let metadata = self.shared.metainfo(hash)?;
        let handle = torrent_handle(self.shared.session(seed.kind).as_ref(), hash);
        // Checked in a folder pointed at by hand: what that check found of each file.
        let verifying = self.shared.verifying.lock().get(hash).cloned();
        // Issue #32: of a download that runs already, the files that wait for their check.
        let mut rest = None;
        let (progress, check) = match (verifying, handle) {
            (Some(job), _) => (Vec::new(), Some((job.check.files(), false))),
            (None, Some(handle)) => {
                let stats = handle.stats();
                let paused = checking::held(stats.state, seed.pause_reason.is_some());
                // Issue #9: while the files are checked, each says where the check is with it,
                // not what the torrent had before (all of it, or nothing).
                let check = handle
                    .check_files()
                    .filter(|c| checking::shows_check(&c.stats, paused))
                    .map(|c| (c, paused));
                rest = stats.rest.map(|rest| (rest, handle.unread_files()));
                (stats.file_progress, check)
            }
            (None, None) => (Vec::new(), None),
        };
        // Issue #42: the files somebody asked to check, and what was found of them.
        let asked = self.shared.file_checks.rows(hash);
        let set = |files: &[usize]| files.iter().copied().collect::<HashSet<usize>>();
        let (only, high) = (seed.only_files.as_deref().map(set), set(&seed.high_files));
        Ok(metadata
            .files
            .iter()
            .map(|file| {
                let included = only.as_ref().is_none_or(|files| files.contains(&file.index));
                let (check, have_bytes) = match &check {
                    Some((c, paused)) => {
                        let (state, have) =
                            checking::file_in_check(c, *paused, file.index, file.length);
                        (Some(state), have)
                    }
                    // Deleted: the bytes kept of it are its neighbours', not a part of it.
                    None if metadata.deleted.contains_key(&file.index) => (None, 0),
                    None => (
                        rest.as_ref().and_then(|(rest, unread)| {
                            let unread = unread.get(file.index).copied().unwrap_or(0);
                            rest::file(rest, unread, file.index)
                        }),
                        progress.get(file.index).copied().unwrap_or_else(|| {
                            if included && seed.finished_unix.is_some() {
                                file.length
                            } else {
                                0
                            }
                        }),
                    ),
                };
                let known = progress.get(file.index).copied();
                let found = asked.found(file.index, known).filter(|_| check.is_none());
                // What its own check has not looked at yet, this one has.
                let have_bytes = match &found {
                    Some(found) if known.is_none() => found.good,
                    _ => have_bytes,
                };
                let check = check.or_else(|| asked.check(file.index));
                FileRow {
                    index: file.index,
                    path: metadata.own_path(file).to_vec(),
                    length: file.length,
                    have_bytes,
                    included,
                    priority: if !included {
                        FilePriority::Skip
                    } else if high.contains(&file.index) {
                        FilePriority::High
                    } else {
                        FilePriority::Normal
                    },
                    folder: (seed.file_folder(file.index) != seed.folder)
                        .then(|| seed.file_folder(file.index).to_owned()),
                    check,
                    deleted: metadata.deleted.contains_key(&file.index),
                    found,
                }
            })
            .collect())
    }

    pub fn haves(&self, hash: &str) -> anyhow::Result<(Vec<u8>, u32)> {
        let session = self.shared.require_session(self.shared.seed(hash)?.kind)?;
        torrent_handle(Some(&session), hash)
            .with_context(|| self.shared.not_open(hash))?
            .have_pieces()
    }

    pub fn set_only_files(&self, hash: &str, files: Vec<usize>) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_only_files(&hash, files).await })
    }

    /// Sets how files of a download are fetched: `Skip` leaves them out, `High` fetches
    /// their pieces before the `Normal` ones.
    pub fn set_file_priority(&self, hash: &str, indices: Vec<usize>, priority: FilePriority) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_file_priority(&hash, indices, priority).await })
    }
}

impl Shared {
    pub(super) async fn set_only_files(&self, hash: &str, files: Vec<usize>) -> anyhow::Result<()> {
        let _guard = self.op_lock.lock().await;
        self.select_files(hash, files).await
    }

    /// Changes the files a download fetches. Call with `op_lock` held.
    async fn select_files(&self, hash: &str, mut files: Vec<usize>) -> anyhow::Result<()> {
        let (back, parts) = (self.deleted_among(hash, &files), self.parts_among(hash, &files));
        // Files left out now may leave parts for the folder for them (issue #55).
        self.parts_due(hash);
        if back.is_empty() && parts.is_empty() {
            return self.select_files_there(hash, files).await;
        }
        self.ensure_not_moving(hash)?;
        self.metainfo(hash)?.validate_selection(&mut files)?;
        if !back.is_empty() {
            // Issue #34: deleted from the disk before, these download again.
            self.bring_back(hash, &back).await?;
        }
        if !parts.is_empty() {
            self.out_of_parts(hash, &parts).await?;
        }
        let chosen = self.select_files_there(hash, files).await;
        self.back_to_session(hash).await;
        chosen
    }

    /// `select_files` for files none of which was deleted from the disk.
    async fn select_files_there(&self, hash: &str, mut files: Vec<usize>) -> anyhow::Result<()> {
        self.ensure_not_moving(hash)?;
        self.ensure_drop_over(hash)?;
        let seed = self.seed(hash)?;
        ensure!(
            seed.kind == Kind::Intake,
            "File selection is available only for downloads"
        );
        self.metainfo(hash)?.validate_selection(&mut files)?;
        if seed.only_files.as_ref() == Some(&files) {
            return Ok(());
        }
        let session = self.collected(seed.kind);
        let handle = torrent_handle(session.as_ref(), hash);
        // Out of qBittorrent's folder `.unwanted` (issue #54).
        let seed = self.out_of_unwanted(seed, &files).await?;
        // Before the session can make them (`qb_disk.rs`).
        let apart = self.keep_new_files_apart(&seed, &files)?;
        if let (Some(session), Some(handle)) = (&session, &handle) {
            let chosen = async {
                if !handle.is_paused() && !matches!(handle.stats().state, TorrentStatsState::Error)
                {
                    session.pause(handle).await?;
                }
                session
                    .update_only_files(handle, &files.iter().copied().collect())
                    .await
            };
            if let Err(e) = chosen.await {
                if let Some(new) = &apart {
                    self.forget_new_files_apart(hash, new);
                }
                return Err(e);
            }
        }
        // Still complete with fewer files; and one whose files are gone does not become a new
        // download by this: it asks before it downloads any of them.
        let fewer = seed.only_files.as_ref().is_none_or(|had| files.iter().all(|i| had.contains(i)));
        let complete = handle.as_ref().is_some_and(|h| h.stats().finished)
            || seed.finished_unix.is_some() && fewer
            || handle.is_none() && self.is_lost(&seed).await;
        let result = self.edit_seed(hash, |seed| {
            seed.high_files.retain(|i| files.contains(i));
            seed.only_files = Some(files);
            if !complete {
                seed.finished_unix = None;
                if seed.pause_reason == Some(PauseReason::Ratio) {
                    seed.set_pause_reason(None);
                }
            }
            Ok(())
        });
        if let Err(error) = &result
            && let (Some(session), Some(handle)) = (&session, &handle)
        {
            let old = match &seed.only_files {
                Some(files) => files.iter().copied().collect(),
                None => self.metainfo(hash)?.files.iter().map(|f| f.index).collect(),
            };
            if let Err(rollback) = session.update_only_files(handle, &old).await {
                tracing::warn!("failed to roll back file selection after {error:#}: {rollback:#}");
            }
        }
        if result.is_err()
            && let Some(new) = &apart
        {
            self.forget_new_files_apart(hash, new);
        }
        if let Some(obs) = self.telemetry.lock().observed.get_mut(hash) {
            obs.finished = None;
        }
        self.finish_action(seed.kind).await?;
        result.map(|_| ())
    }

    async fn set_file_priority(
        &self,
        hash: &str,
        mut indices: Vec<usize>,
        priority: FilePriority,
    ) -> anyhow::Result<()> {
        let _guard = self.op_lock.lock().await;
        let seed = self.seed(hash)?;
        ensure!(
            seed.kind == Kind::Intake,
            "File priority is available only for downloads. Air seeds every file it has"
        );
        let meta = self.metainfo(hash)?;
        indices.sort_unstable();
        indices.dedup();
        for index in &indices {
            ensure!(
                meta.files.iter().any(|f| f.index == *index),
                "No file at position {index} in this torrent. Refresh the file list and try again"
            );
        }
        let mut selected: Vec<usize> = match &seed.only_files {
            Some(files) => files.clone(),
            None => meta.files.iter().map(|f| f.index).collect(),
        };
        let mut high = seed.high_files.clone();
        match priority {
            FilePriority::Skip => {
                selected.retain(|i| !indices.contains(i));
                high.retain(|i| !indices.contains(i));
            }
            FilePriority::Normal => {
                selected.extend(&indices);
                high.retain(|i| !indices.contains(i));
            }
            FilePriority::High => {
                selected.extend(&indices);
                high.extend(&indices);
            }
        }
        selected.sort_unstable();
        selected.dedup();
        high.sort_unstable();
        high.dedup();
        ensure!(
            !selected.is_empty(),
            "At least one file must be downloaded. To stop the whole download, pause it"
        );
        self.select_files(hash, selected).await?;
        let seed = self.edit_seed(hash, |seed| {
            seed.high_files = high;
            Ok(())
        })?;
        if let Some(handle) = torrent_handle(self.session(Kind::Intake).as_ref(), hash) {
            handle.set_high_priority_files(&seed.high_files);
        }
        self.publish();
        Ok(())
    }
}
