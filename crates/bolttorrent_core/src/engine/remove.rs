//! A torrent off the list, with its files or without. The files go after `op_lock` is let go
//! (`delete_content`); a torrent just removed can come back (`undo.rs`).

use super::*;

impl Engine {
    pub fn remove(&self, hash: &str, delete_files: bool) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.remove(&hash, delete_files, true).await })
    }

    /// `remove` from a browser or a phone: nobody may be at this computer to answer a question
    /// of Windows, so a file the Recycle Bin cannot take stays, and the error tells which.
    pub fn remove_unattended(&self, hash: &str, delete_files: bool) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.remove(&hash, delete_files, false).await })
    }
}

impl Shared {
    pub(super) async fn remove(self: &Arc<Self>, hash: &str, delete_files: bool, attended: bool) -> anyhow::Result<()> {
        if self.directs.has(hash) {
            let batch = self.remove_directs(vec![hash.to_owned()], delete_files, attended).await;
            let left = batch.left.first().map(|(_, why)| anyhow!("{why}"));
            batch.one()?;
            return left.map_or(Ok(()), Err);
        }
        // Taken before the list changes: closing the program then waits for the files too.
        let _in_flight = self.moves_in_flight.read().await;
        let deletion = {
            let _guard = self.lock_open().await?;
            let kind = self.seed(hash)?.kind;
            self.collected(kind);
            // The same torrent added again later is checked as any new one.
            self.verified.lock().remove(hash);
            self.check_first.lock().remove(hash);
            self.paused_checks.lock().remove(hash);
            self.absent_files.lock().remove(hash);
            self.remove_locked(hash, delete_files, attended).await?
        };
        self.delete_content(deletion).await
    }

    /// The torrent as it may be removed now, and what is to be done with its files (None: they
    /// stay on the disk). `attended`: the user asked for it here and can answer a question of
    /// Windows. Call with `op_lock` held.
    pub(super) fn removal_of(
        &self,
        hash: &str,
        delete_files: bool,
        attended: bool,
    ) -> anyhow::Result<Option<placing::Deletion>> {
        self.settle_held_move(hash, delete_files)?;
        self.ensure_not_moving(hash)?;
        let seed = self.seed(hash)?;
        ensure!(
            !delete_files || seed.kind == Kind::Intake,
            "Files seeded in Air cannot be deleted"
        );
        let deletion = if delete_files {
            let meta = match self.metainfo(hash) {
                Ok(meta) => meta,
                Err(_) => Arc::new(read_seed_metainfo(&seed)?.1),
            };
            // Another torrent's files stay: said as what it means here, not as a folder to choose.
            self.check_seed_paths(&seed, &meta).map_err(|e| match e.downcast::<paths::Taken>() {
                Ok(taken) => anyhow!(
                    "The files were not deleted, because the torrent \"{}\" uses them too. To take this one off the list, remove it without its files",
                    taken.by
                ),
                Err(e) => e,
            })?;
            let mode = self.store.lock().settings.adding.remove_mode;
            let originals = moves::journal::originals_without_copies(&self.data_dir, hash);
            if mode == crate::adding::RemoveMode::RecycleBin {
                // Before the list changes, so the torrent stays there with its files.
                crate::adding::ensure_recycle_bin(&seed.folder)?;
                if let Some(split) = &seed.split {
                    crate::adding::ensure_recycle_bin(&split.folder)?;
                }
                for original in &originals {
                    crate::adding::ensure_recycle_bin(original.parent().unwrap_or(original))?;
                }
            }
            Some(placing::Deletion {
                seed: seed.clone(),
                meta,
                mode,
                attended,
                originals,
            })
        } else {
            None
        };
        Ok(deletion)
    }

    /// Takes a torrent off the list. Called after collecting the latest stats, with `op_lock`
    /// held. Its files are left to `delete_content`, after the lock: deleting them can take
    /// long, and meanwhile the adapter must be checked and commands must run.
    pub(super) async fn remove_locked(
        &self,
        hash: &str,
        delete_files: bool,
        attended: bool,
    ) -> anyhow::Result<Option<placing::Deletion>> {
        let deletion = self.removal_of(hash, delete_files, attended)?;
        let seed = {
            let mut store = self.store.lock();
            let pos = store
                .seeds
                .iter()
                .position(|s| s.info_hash == hash)
                .context("Torrent not found in the list")?;
            let seed = store.seeds.remove(pos);
            if let Err(e) = store.save() {
                store.seeds.insert(pos, seed);
                return Err(e);
            }
            seed
        };
        let session = self.session(seed.kind);
        self.after_removal(&seed, session.as_ref(), deletion.as_ref(), None)
            .await;
        // The list without it is saved already.
        if let Err(e) = self.finish_action(seed.kind).await {
            tracing::warn!("{e:#}");
        }
        Ok(deletion)
    }

    /// The torrent is out of the saved list: out of the session too. The names of the files that
    /// are to go stay taken until `delete_content` is done with them. `keep`: it may come back
    /// (`undo`) to this place in the list, which it left at that moment.
    pub(super) async fn after_removal(
        &self,
        seed: &Seed,
        session: Option<&Arc<Session>>,
        deletion: Option<&placing::Deletion>,
        keep: Option<(usize, Instant)>,
    ) {
        let hash = seed.info_hash.as_str();
        let keep = keep.filter(|_| deletion.is_none() && self.can_keep(hash));
        self.end_file_check(hash, FilesCheckEnd::Interrupted).await;
        self.file_checks.forget(hash);
        // Not to be loaded any more, if it was still waiting for that.
        self.loaded(hash);
        let days = self.telemetry.lock().remove_seed(hash);
        self.pending_moves.lock().retain(|p| p.hash != hash);
        self.move_shares.lock().remove(hash);
        self.move_failures.lock().remove(hash);

        if let Some(session) = session
            && let Some(handle) = torrent_handle(Some(session), hash)
        {
            let id = TorrentIdOrHash::Hash(handle.info_hash());
            let out = if keep.is_some() {
                session.forget_keep_fastresume(id).await
            } else {
                session.delete(id, false).await
            };
            if let Err(e) = out {
                tracing::warn!("\"{}\": {e:#}", seed.shown_name());
            }
        }
        let kept = match keep {
            Some(place) => self.keep(seed, place, days).await,
            None => false,
        };
        if !kept {
            if let Some(session) = session {
                if let Ok(hash) = hash.parse() {
                    let _ = session.clear_fastresume(hash).await;
                    let _ = session.forget_part_sums(hash).await;
                }
            } else if seed.kind == Kind::Intake
                && let Err(e) = self.forget_pieces(Kind::Intake, hash).await
            {
                // Removed while Intake is not running: its piece data goes too (issue #30).
                tracing::warn!("\"{}\": {e:#}", seed.shown_name());
            }
            let _ = tokio::fs::remove_file(&seed.torrent_file).await;
        }
        self.metadata.lock().remove(hash);
        self.layouts.lock().remove(hash);
        self.seed_errors.lock().remove(hash);
        self.event(EventKind::Removed, Some(seed), "Torrent removed");
        if !kept {
            self.forget_journal(hash);
        }
        if let Some(deletion) = deletion {
            self.reserve_deletion(seed, &deletion.meta);
        }
        // An original a move of its files left goes by what is on the disk now.
        self.hand_over_left(seed, deletion);
        if !kept {
            self.forget_deleted_files(seed, deletion.is_some());
        }
    }
}
