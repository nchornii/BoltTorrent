//! A torrent on its way into its session in two steps (issue #11): what it needs from the disk is
//! found first, without `op_lock` and away from the async threads (`prepare`), and only then is
//! it checked against what the engine holds now and given to the session (`attach_prepared`).

use super::{
    again,
    found_names::{self, Mended, Names},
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
    /// Its files lie under other names than the list reads: the record as it becomes. The rest
    /// here is of that one.
    pub(super) mended: Option<Box<Mended>>,
    /// Not all of them do, and it was complete: it is refused once the list has the names.
    pub(super) lost: Option<again::FilesLost>,
    /// Its files left out were looked for in qBittorrent's folder `.unwanted` (issue #54): the
    /// record as it becomes. The rest here is of that one.
    pub(super) aside: Option<Box<unwanted::Aside>>,
}

/// Reads the torrent's .torrent file and looks at its folders: `check_output_paths` in its folder
/// and in the folder of the files it keeps apart, `again::ensure_there` for a finished one, the
/// names `path_key` gives its files and where each is on disk. Blocks; asks nothing of `Shared`.
pub(super) fn prepare(seed: &Seed, data_dir: &Path, look: &mut Look) -> anyhow::Result<Prepared> {
    let (bytes, meta) = read_seed_metainfo(seed)?;
    plan(look, seed, &meta);
    look_at(seed, data_dir, look, bytes, meta)
}

/// `prepare` for the torrents of one drive, one after another: the folders they share are read
/// once.
fn prepare_group(seeds: &[Seed], data_dir: &Path) -> Vec<anyhow::Result<Prepared>> {
    let mut out = Vec::with_capacity(seeds.len());
    prepare_each(seeds, data_dir, |_, prepared| {
        out.push(prepared);
        true
    });
    out
}

/// `prepare_group`, each told as soon as it is looked at, by its place among `seeds`; until `told` says
/// that nobody waits for the others any more.
fn prepare_each(
    seeds: &[Seed],
    data_dir: &Path,
    mut told: impl FnMut(usize, anyhow::Result<Prepared>) -> bool,
) {
    let mut look = Look::default();
    let read: Vec<_> = seeds.iter().map(read_seed_metainfo).collect();
    for (seed, read) in seeds.iter().zip(&read) {
        if let Ok((_, meta)) = read {
            plan(&mut look, seed, meta);
        }
    }
    for (i, (seed, read)) in seeds.iter().zip(read).enumerate() {
        #[cfg(test)]
        slow::wait_for(&seed.folder);
        let prepared =
            read.and_then(|(bytes, meta)| look_at(seed, data_dir, &mut look, bytes, meta));
        if !told(i, prepared) {
            return;
        }
    }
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

/// What `prepare` finds, after `plan`: the files as `look_by_names` finds them, those left out in
/// qBittorrent's folder `.unwanted` when they lie there (`unwanted.rs`).
fn look_at(
    seed: &Seed,
    data_dir: &Path,
    look: &mut Look,
    bytes: Bytes,
    meta: Metainfo,
) -> anyhow::Result<Prepared> {
    let looked = look_by_names(seed, data_dir, look, bytes, meta)?;
    if looked.mended.is_some() || looked.lost.is_some() {
        return Ok(looked);
    }
    let found = unwanted::look_for(seed, &looked.bytes, &looked.meta, data_dir);
    let aside = found.unwrap_or_else(|e| {
        tracing::debug!("\"{}\": {e:#}", seed.shown_name());
        None
    });
    let Some(aside) = aside else {
        return Ok(looked);
    };
    let (bytes, meta) = with_names(&aside.seed, looked.bytes)?;
    let mut look = Look::default();
    plan(&mut look, &aside.seed, &meta);
    let looked = look_where_listed(&aside.seed, data_dir, &mut look, bytes, meta)?;
    Ok(Prepared { aside: Some(Box::new(aside)), ..looked })
}

/// Where the list has the files, or under the other names they have on the disk (`found_names`),
/// when something of them is not there.
fn look_by_names(
    seed: &Seed,
    data_dir: &Path,
    look: &mut Look,
    bytes: Bytes,
    meta: Metainfo,
) -> anyhow::Result<Prepared> {
    let mut looked = look_where_listed(seed, data_dir, look, bytes.clone(), meta);
    let doubtful = match &looked {
        Ok(p) => seed.finished_unix.is_none() || !under_own_names(seed, p),
        Err(e) => e.is::<again::FilesLost>(),
    };
    if seed.kind != Kind::Intake || !doubtful {
        return looked;
    }
    match found_names::look_for(seed, &bytes) {
        None => {}
        Some(Names::Partly { folder, found }) => {
            if let Err(e) = &mut looked
                && let Some(lost) = e.downcast_mut::<again::FilesLost>()
            {
                lost.other = Some((folder, found));
            }
        }
        Some(Names::Mended(mended)) => {
            let (bytes, meta) = with_names(&mended.seed, bytes)?;
            let mut look = Look::default();
            plan(&mut look, &mended.seed, &meta);
            let again =
                look_where_listed(&mended.seed, data_dir, &mut look, bytes.clone(), meta.clone());
            looked = match again {
                Ok(p) => Ok(Prepared { mended: Some(mended), saved_bitfield: false, ..p }),
                Err(e) => e.downcast::<again::FilesLost>().map(|lost| Prepared {
                    bytes,
                    meta,
                    keys: Ok(Vec::new()),
                    found: Vec::new(),
                    saved_bitfield: false,
                    mended: Some(mended),
                    lost: Some(lost),
                    aside: None,
                }),
            };
        }
    }
    looked
}

/// Every chosen file is where the list has it, under its own name.
fn under_own_names(seed: &Seed, prepared: &Prepared) -> bool {
    again::wanted(seed, &prepared.meta).all(|f| {
        let at = prepared.found.binary_search_by_key(&f.index, |(index, _)| *index);
        let there = at.ok().and_then(|at| prepared.found[at].1.as_ref());
        there.is_some_and(|p| *p == seed.file_folder(f.index).join(f.path.iter().collect::<PathBuf>()))
    })
}

fn look_where_listed(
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
            mended: None,
            lost: None,
            aside: None,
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
        again::ensure_there(seed, &meta, |f| {
            where_now.get(&f.index).is_some_and(|p| p.there.iter().any(|t| *t))
        })?;
    } else if again::was_complete(seed) {
        // One left of its files is enough: it was on its way.
        let left = |f: &PreviewFile| {
            let path = where_now.get(&f.index).and_then(|p| p.on_disk());
            path.is_some_and(|p| !again::is_blank(&p, f.length))
        };
        if !again::wanted(seed, &meta).any(left) {
            again::ensure_there(seed, &meta, |_| false)?;
        }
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
        mended: None,
        lost: None,
        aside: None,
    })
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
            let drive = crate::disk::volume_root(&seed.folder);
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

    /// `prepare` for downloads of one drive, on a thread of their own, each given out as soon as it has
    /// been looked at. Dropped, it looks at no more of them.
    pub(super) fn prepare_lane(
        &self,
        seeds: Vec<Seed>,
    ) -> tokio::sync::mpsc::UnboundedReceiver<(Seed, anyhow::Result<Prepared>)> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let data = self.data_dir.clone();
        tokio::task::spawn_blocking(move || {
            prepare_each(&seeds, &data, |i, prepared| tx.send((seeds[i].clone(), prepared)).is_ok());
        });
        rx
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

impl Shared {
    pub(super) async fn attach(
        &self,
        session: &Arc<Session>,
        seed: &Seed,
        peers: Vec<SocketAddr>,
        recheck: bool,
    ) {
        self.attach_ready(session, seed, None, peers, recheck)
            .await;
    }

    /// `attach`, with the look at the disk taken already (`prepare_many`) or not (None).
    pub(super) async fn attach_ready(
        &self,
        session: &Arc<Session>,
        seed: &Seed,
        prepared: Option<anyhow::Result<attach::Prepared>>,
        peers: Vec<SocketAddr>,
        recheck: bool,
    ) {
        let held = self.held_moves.lock().get(&seed.info_hash).cloned();
        if let Some(reason) = held {
            self.record_fault(seed, anyhow!(reason));
        } else if self.moving.lock().contains_key(&seed.info_hash) {
            // Its files are on their way; the move attaches it when done.
        } else {
            // A deletion of its files that was cut off is finished first (issue #34); what was
            // looked at before is not true any more then.
            let fresh = match self.finish_left_drop(&seed.info_hash).await {
                Ok(false) => None,
                Ok(true) => self.seed(&seed.info_hash).ok(),
                Err(e) => {
                    self.record_fault(seed, e);
                    self.loaded(&seed.info_hash);
                    return;
                }
            };
            let prepared = if fresh.is_some() { None } else { prepared };
            let seed = fresh.as_ref().unwrap_or(seed);
            let attached = match prepared {
                Some(Ok(prepared)) => {
                    self.attach_prepared(session, seed, prepared, peers, recheck)
                        .await
                }
                Some(Err(e)) => Err(e),
                None => {
                    self.add_seed_to_session(session, seed, peers, recheck)
                        .await
                }
            };
            if let Err(e) = attached {
                self.record_fault(seed, e);
            }
        }
        // In its session now, or kept out with a reason it shows: it waits to be loaded no more.
        self.loaded(&seed.info_hash);
    }

    async fn add_seed_to_session(
        &self,
        session: &Arc<Session>,
        seed: &Seed,
        peers: Vec<SocketAddr>,
        recheck: bool,
    ) -> anyhow::Result<()> {
        let prepared = if recheck && seed.kind == Kind::Intake {
            // A recheck can retry a blocked entry: every rule of a new download, against the
            // list as it is now.
            let (bytes, meta) = read_seed_metainfo(seed)?;
            self.check_seed_paths(seed, &meta)?;
            attach::Prepared {
                bytes,
                meta,
                keys: Ok(Vec::new()),
                found: Vec::new(),
                saved_bitfield: false,
                mended: None,
                lost: None,
                aside: None,
            }
        } else {
            self.prepare_off_thread(seed).await?
        };
        self.attach_prepared(session, seed, prepared, peers, recheck)
            .await
    }

    /// Gives the session a torrent whose look at the disk `attach::prepare` took for this very
    /// record. Call with `op_lock` held.
    async fn attach_prepared(
        &self,
        session: &Arc<Session>,
        seed: &Seed,
        prepared: attach::Prepared,
        peers: Vec<SocketAddr>,
        recheck: bool,
    ) -> anyhow::Result<()> {
        let attach::Prepared {
            bytes,
            meta,
            keys,
            found,
            saved_bitfield,
            mended,
            lost,
            aside,
        } = prepared;
        let renamed = match (&mended, aside) {
            (Some(mended), _) => Some(self.take_names(mended, &meta).await?),
            (None, Some(aside)) => match self.take_aside(*aside, &meta).await {
                Ok(seed) => Some(seed),
                Err(e) => {
                    // As it was, then (issue #54), and looked at again the next time.
                    tracing::warn!("\"{}\": {e:#}", seed.shown_name());
                    let seed = Seed { looked_aside: true, ..self.seed(&seed.info_hash)? };
                    let again = self.add_seed_to_session(session, &seed, peers, recheck);
                    return Box::pin(again).await;
                }
            },
            (None, None) => None,
        };
        if let Some(lost) = lost {
            return Err(lost.into());
        }
        let seed = renamed.as_ref().unwrap_or(seed);
        let intake = seed.kind == Kind::Intake;
        let mut only_files = if intake {
            seed.only_files.clone()
        } else {
            None
        };
        if intake {
            // Air's list as it is now (a batch of a starting list keeps it for the batch,
            // `remember_these_air_files`).
            // New and moved downloads reserve their paths before attaching.
            if !recheck {
                self.apart_behind_links(seed, &keys).await?;
                self.keys_apart_from_air(keys)?;
            }
            if let Some(selection) = &mut only_files {
                meta.validate_selection(selection)?;
            }
        }
        let initial_peers = (!meta.private && !peers.is_empty()).then_some(peers);
        let trackers = if !intake || self.intake_proxied() {
            let all = configured_trackers(seed, &meta)
                .into_iter()
                .map(|t| t.url)
                .collect();
            Some(self.session_trackers(seed, all))
        } else {
            seed.trackers
                .as_ref()
                .map(|list| list.iter().map(|t| t.url.clone()).collect::<Vec<_>>())
        };
        let tracker_tiers = trackers
            .as_ref()
            .map(|urls| Shared::tracker_tiers_of(seed, &meta, urls));
        let layout = intake.then(|| self.disk_layout(seed, &meta));
        if let Some(layout) = &layout
            && !found.is_empty()
        {
            // Where `prepare` found the files: the session's storage asks the disk nothing more.
            layout.found_already(&found);
        }
        // Issue #32: the files on no disk are missing without a read (the check asks again).
        let absent = if intake {
            check_queue::Absent::of(&meta, &found)
        } else {
            None
        };
        self.metadata
            .lock()
            .insert(seed.info_hash.clone(), Arc::new(meta));
        let ratelimits = torrent_limits(seed, &self.store.lock().settings);
        // Issue #21: a download with a saved bitfield may seed at once, each piece hashed before
        // its first upload: when the owner asked for it, or always for one marked complete by
        // hand (#29), whose bitfield nothing else may take.
        let hand_made = intake && seed.marked_complete && !recheck;
        let verify_on_upload = intake
            && !recheck
            && saved_bitfield
            && (hand_made || self.store.lock().settings.behaviour.verify_on_upload);
        let options = AddTorrentOptions {
            ratelimits,
            peer_limit: seed.peer_limit.map(|n| n as usize),
            replace_trackers: trackers.is_some(),
            trackers,
            tracker_tiers,
            output_folder: Some(
                seed.folder
                    .to_str()
                    .context("Path must be valid Unicode")?
                    .to_owned(),
            ),
            overwrite: true,
            // Every check, Air's too, waits for its turn in the line of checks (issue #17): the
            // queue starts it, or starts it paused (`paused_checks`).
            paused: true,
            seed_only: !intake,
            defer_initial_check: true,
            only_files,
            initial_peers,
            storage_factory: layout.map(|l| crate::disk::DiskStorageFactory::new(l).boxed()),
            super_seeding: seed.super_seeding,
            web_seeds: if intake { seed.web_seeds.clone() } else { None },
            http_seeds: if intake {
                seed.http_seeds.clone()
            } else {
                None
            },
            piece_order: piece_order(seed),
            // Air opens the files by the names the session reads.
            name_rules: seed.name_rules(),
            // Confirmed in this run in this very folder: a session restarted for a setting
            // reads nothing of it again and does not queue it behind the full checks.
            // `verified` holds a download only once every piece it took on trust was hashed
            // (`collect`), and a bitfield made by hand is never taken plainly.
            trust_fastresume: !recheck
                && !hand_made
                && self
                    .verified
                    .lock()
                    .get(&seed.info_hash)
                    .is_some_and(|folder| *folder == seed.folder),
            absent_files: absent.as_ref().map(|a| a.files.clone()),
            no_place_for: self.no_place_for(seed),
            verify_on_upload,
            saved_bitfield_unchecked: hand_made,
            // One that has to be read whole after all goes back into the line of checks (issue #62).
            full_check_waits: true,
            ..Default::default()
        };
        // Paused, its files are checked all the same, as before the line: Air's paused ones at
        // every start, a download rechecked while it stood paused or at its limits, and one whose
        // files were just found under other names, so that the list knows it is complete.
        let check_paused = if intake {
            (recheck || renamed.as_ref().is_some_and(|s| s.finished_unix.is_none()))
                && matches!(
                    seed.pause_reason,
                    Some(PauseReason::Manual | PauseReason::Ratio)
                )
        } else {
            seed.paused
        };
        {
            let mut paused_checks = self.paused_checks.lock();
            if check_paused {
                paused_checks.insert(seed.info_hash.clone());
            } else {
                paused_checks.remove(&seed.info_hash);
            }
        }
        if intake {
            // A saved bitfield makes a short check, which the queue of checks lets go before the
            // full ones.
            let saved = !recheck && saved_bitfield;
            let mut known = self.has_fastresume.lock();
            if saved {
                known.insert(seed.info_hash.clone());
            } else {
                known.remove(&seed.info_hash);
            }
        }
        {
            let mut known = self.absent_files.lock();
            match absent {
                Some(absent) => known.insert(seed.info_hash.clone(), absent),
                None => known.remove(&seed.info_hash),
            };
        }
        let handle = session
            .add_torrent(AddTorrent::from_bytes(bytes), Some(options))
            .await
            .context("Could not add torrent to the session")?
            .into_handle();
        if recheck && let Some(handle) = &handle {
            // The user wants all of it read, not a download over what is not (issue #32).
            handle.check_all_first();
        }
        if intake
            && !seed.high_files.is_empty()
            && let Some(handle) = handle
        {
            handle.set_high_priority_files(&seed.high_files);
        }
        Ok(())
    }
}

/// Folders of a drive that does not answer yet.
#[cfg(test)]
pub(super) mod slow {
    use super::*;
    use parking_lot::Condvar;

    static WAIT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    static OVER: Condvar = Condvar::new();

    /// The look at this folder stands until the answer is let go.
    pub(crate) struct Busy(PathBuf);

    pub(crate) fn busy(folder: &Path) -> Busy {
        WAIT.lock().push(folder.to_owned());
        Busy(folder.to_owned())
    }

    impl Drop for Busy {
        fn drop(&mut self) {
            WAIT.lock().retain(|f| *f != self.0);
            OVER.notify_all();
        }
    }

    pub(super) fn wait_for(folder: &Path) {
        let mut wait = WAIT.lock();
        while wait.iter().any(|f| f == folder) {
            OVER.wait(&mut wait);
        }
    }
}
