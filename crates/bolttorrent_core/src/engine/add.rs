//! A new torrent into the list and into its session. What qBittorrent's adding options make of
//! the request is decided in `placing.rs`.

use super::{
    sources::magnet_select_only,
    *,
};

#[derive(Debug, Clone)]
pub struct AddRequest {
    pub source: Source,
    pub kind: Kind,
    pub folder: PathBuf,
    pub only_files: Option<Vec<usize>>,
    pub start_paused: bool,
    /// Use the engine's default_ratio_limit for the default offered to users.
    /// None explicitly means unlimited seeding.
    pub ratio_limit: Option<f32>,
    /// Layout, category, automatic mode, stop condition, queue place, skipping the check.
    pub opts: crate::adding::AddOptions,
}

impl Engine {
    pub fn add_request(&self, req: AddRequest) -> Answer<String> {
        self.run(|sh| async move { Ok(sh.add_request(req).await?.0) })
    }

    /// Adds an Air torrent. The files must already be complete in the chosen folder.
    pub fn add<P: AsRef<Path>, Q: AsRef<Path>>(&self, torrent_file: P, folder: Q) -> Answer<Analysis> {
        let req = AddRequest {
            source: Source::File(torrent_file.as_ref().to_owned()),
            kind: Kind::Air,
            folder: folder.as_ref().to_owned(),
            only_files: None,
            start_paused: false,
            ratio_limit: None,
            opts: Default::default(),
        };
        self.run(|sh| async move { sh.add_request(req).await?.1.context("missing Air analysis") })
    }
}

impl Shared {
    pub(super) async fn add_request(&self, mut req: AddRequest) -> anyhow::Result<(String, Option<Analysis>)> {
        let source = self.load_source(req.kind, &req.source, false).await?;
        let meta = Arc::new(Metainfo::parse(&source.bytes)?);
        if req.kind == Kind::Air {
            meta.ensure_names_fit()?;
        }
        if let Some(hash) = self.merge_duplicate(&req, &meta).await? {
            self.forget_urls(&hash);
            return Ok((hash, None));
        }
        // A magnet's `so=` chooses the files when the caller did not (read before the excluded
        // names fill `only_files`).
        let so = (req.kind == Kind::Intake && req.only_files.is_none() && !req.opts.files_chosen)
            .then(|| magnet_select_only(&req.source, &meta.files))
            .flatten();
        // Names chosen before the add (issue #40), checked before anything is made. The masks of
        // the excluded names and of the categories go by the torrent's own.
        let ending = self.store.lock().settings.incomplete_suffix.clone();
        let renames = crate::names::for_add(
            &meta,
            std::mem::take(&mut req.opts.renames),
            crate::disk::checked_suffix(Some(&ending)),
        )?;
        ensure!(
            req.kind == Kind::Intake || renames.is_empty(),
            "Files seeded in Air are never renamed. Air seeds your originals as they are"
        );
        let plan = self.plan_add(&mut req, &meta)?;
        if req.kind == Kind::Intake {
            validate_ratio(req.ratio_limit)?;
            if let Some(so) = so {
                // The excluded names apply after the link's choice, as in qBittorrent (they
                // skip files the selection took). When they leave nothing, the add is refused
                // rather than fetching files the settings exclude.
                let files: Vec<usize> = match &req.only_files {
                    Some(keep) => so.iter().copied().filter(|i| keep.contains(i)).collect(),
                    None => so,
                };
                ensure!(
                    !files.is_empty(),
                    "Every file the magnet link chooses has an excluded name, so there is nothing to download"
                );
                req.only_files = Some(files);
            }
            if let Some(files) = &mut req.only_files {
                meta.validate_selection(files)?;
            }
        } else {
            req.only_files = None;
            req.ratio_limit = None;
        }
        let hash = meta.info_hash.clone();
        let air = if req.kind == Kind::Air {
            let meta = meta.clone();
            let folder = req.folder.clone();
            let analysis =
                tokio::task::spawn_blocking(move || analyze_metainfo(&meta, &folder)).await??;
            if let Some(problem) = analysis.problem() {
                bail!(problem);
            }
            Some(analysis)
        } else {
            None
        };
        // What it brings from another client says where its files are: it stays there.
        let carried = (req.kind == Kind::Intake)
            .then(|| req.opts.carried.take())
            .flatten();
        let meta = match carried.as_ref().map_or(&renames, |c| &c.renames) {
            names if names.is_empty() => meta,
            names => {
                let mut named = (*meta).clone();
                crate::disk::apply_renames(&mut named, names);
                Arc::new(named)
            }
        };
        // The endings its unfinished files get and may have there already (issue #37).
        let meta = self.with_endings_of_new(meta, req.kind, carried.as_deref());
        // The folder of its own it gets in the chosen one, by the name asked for or the
        // torrent's; none when its files go straight in there.
        let own_root = crate::adding::root_folder_name(
            plan.layout.unwrap_or_default(),
            &meta,
            plan.folder_name.as_deref(),
        );
        let content_in = |base: &Path| match &own_root {
            Some(name) => base.join(name),
            None => base.to_owned(),
        };
        let final_folder = (req.kind == Kind::Intake
            && carried.is_none()
            && qb_disk::starts_incomplete(plan.skip_check, &meta, &content_in(&req.folder)))
        .then(|| self.incomplete_target(&mut req.folder, plan.category.as_deref()))
        .flatten();
        let (folder, root) = if let Some(analysis) = &air {
            let root = if meta.multi_file { Root::Found } else { Root::None };
            (analysis.folder.clone(), root)
        } else {
            let root = if own_root.is_some() { Root::Own } else { Root::None };
            (content_in(&req.folder), root)
        };
        let meta = endings::without_absent(meta, &folder);
        // Removed with its files a moment ago and added again: they are gone in a moment.
        for _ in 0..40 {
            if self.ensure_not_deleting(&folder, &meta).is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let _guard = self.lock_open().await?;
        if req.kind == Kind::Intake {
            self.check_download_paths(&folder, &meta)?;
            if let Some(target) = &final_folder {
                // Where it moves when finished must not be Air's either.
                let moved_to = content_in(target);
                self.ensure_apart_from_air(&moved_to, &meta)?;
            }
        } else {
            self.ensure_apart_from_intake(&folder, &meta)?;
        }
        ensure!(
            self.store.lock().find(&hash).is_none(),
            "\"{}\" is already in the list",
            meta.name
        );
        // Removed a moment ago and added again: it begins anew, not as it was (`undo`).
        self.let_go_of(&hash);
        let copy = self
            .data_dir
            .join("torrents")
            .join(format!("{hash}.torrent"));
        // Flushed, like the list: after a power cut a copy full of zeros stopped the torrent.
        crate::store::write_atomic(&copy, &source.bytes)
            .with_context(|| format!("Could not save {}", copy.display()))?;
        let (peer_limit, seed_time_limit_mins, default_ratio) = {
            let settings = &self.store.lock().settings;
            (
                settings.peer_limit_default,
                if req.kind == Kind::Intake {
                    settings.default_seed_time_mins
                } else {
                    None
                },
                settings.default_ratio_limit,
            )
        };
        let added_unix = unix_now();
        let mut seed = Seed {
            info_hash: hash.clone(),
            name: meta.name.clone(),
            total_bytes: meta.total_bytes,
            folder,
            torrent_file: copy,
            added_unix,
            uploaded_total: 0,
            paused: req.start_paused,
            kind: req.kind,
            only_files: req.only_files,
            queue_pos: 0,
            ratio_limit: req.ratio_limit,
            downloaded_total: 0,
            finished_unix: None,
            first_copy_unix: None,
            copy_marks_since: Some(added_unix),
            pause_reason: req.start_paused.then_some(PauseReason::Manual),
            magnet: match req.source {
                Source::Magnet(url) if url.trim_start().starts_with("magnet:") => Some(url),
                _ => None,
            },
            peer_limit,
            seed_time_limit_mins,
            final_folder,
            layout: plan.layout,
            auto_tmm: plan.auto_tmm,
            category: plan.category.clone(),
            stop_when_checked: plan.stop_when_checked,
            names: crate::store::NAMES_NOW,
            root: Some(root),
            ..Seed::default()
        };
        seed.set_endings(&meta.endings);
        if let Some(carried) = carried {
            carried.apply(&mut seed);
            // The copies it gave away before are marks without a date, not events.
            seed.copy_marks_since = None;
            let selected = meta.selected_bytes(seed.only_files.as_deref());
            self.telemetry
                .lock()
                .update_copy_marks(&mut seed, selected, added_unix);
        } else {
            seed.renames = renames;
            // "Automatically add these trackers to new downloads" (`extras.rs`).
            self.add_auto_trackers(&mut seed, &meta);
            // A download added with the default limits follows the global ones (qBittorrent).
            crate::share::follow_defaults(&mut seed, default_ratio);
            // The tags its category gives its new downloads (Intake: of a category, Air takes
            // only the name).
            let tags = {
                let store = self.store.lock();
                crate::category::find(&store.settings.categories, seed.category.as_deref())
                    .filter(|_| seed.kind == Kind::Intake)
                    .map(|c| c.rules.tags.clone())
                    .unwrap_or_default()
            };
            for tag in tags {
                if !seed.tags.contains(&tag) {
                    seed.tags.push(tag);
                }
            }
        }
        self.give_parts_a_place(&mut seed, &meta, &source.bytes);
        {
            let mut store = self.store.lock();
            let queue_before: Vec<u32> = store.seeds.iter().map(|s| s.queue_pos).collect();
            if seed.kind == Kind::Intake && plan.add_to_top {
                // First in the queue: every other download moves one place down.
                for s in store.seeds.iter_mut().filter(|s| s.kind == Kind::Intake) {
                    s.queue_pos = s.queue_pos.saturating_add(1);
                }
            } else if seed.kind == Kind::Intake {
                seed.queue_pos = store
                    .seeds
                    .iter()
                    .filter(|s| s.kind == Kind::Intake)
                    .map(|s| s.queue_pos)
                    .max()
                    .map_or(0, |p| p.saturating_add(1));
            }
            // Added while its session is paused: it waits for the session, like the others.
            Shared::added_while_session_paused(&store.paused_sessions, &mut seed);
            store.seeds.push(seed.clone());
            if let Err(e) = store.save() {
                store.seeds.pop();
                for (s, pos) in store.seeds.iter_mut().zip(queue_before) {
                    s.queue_pos = pos;
                }
                let _ = std::fs::remove_file(&seed.torrent_file);
                return Err(e);
            }
        }
        self.metadata.lock().insert(hash.clone(), meta.clone());
        self.forget_urls(&hash);
        self.event(EventKind::Added, Some(&seed), "Torrent added");
        let session = self.session(seed.kind);
        self.after_add(&seed, &meta, &source.bytes, &plan, session.as_ref())
            .await;
        if let Some(session) = &session {
            // Added now: its check (none at all when its files are not there) goes before the
            // background ones, which on a long list take hours (issue #10).
            self.check_soon(&hash);
            self.attach(session, &seed, source.peers, false).await;
        }
        self.finish_action(seed.kind).await?;
        Ok((hash, air))
    }
}
