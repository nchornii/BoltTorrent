//! What the demo does with torrents: adding, pausing, removing, their files and their creation.

use super::*;

/// What the demo finds of a torrent's files in a folder pointed at by hand: Air all of them, a
/// download of several files about two in three (a part found, as the window shows it).
/// What the pretend check found in the folder `look` saw, and the torrent pointed there: a part
/// waits on pause for "Download the rest here", all of it seeds.
pub(super) fn found_in(t: &mut MockTorrent, look: &FolderLook) -> FoundFiles {
    let intake = t.t.kind == Kind::Intake;
    let selected = t.t.selected_bytes.max(1);
    let part = look.sized < look.total;
    let found = FoundFiles {
        folder: look.folder.clone(),
        total: look.total,
        found: look.sized,
        verified: if part { look.sized.saturating_sub(1) } else { look.sized },
        partly: u32::from(part && look.sized > 1),
        verified_bytes: selected * u64::from(look.sized) / u64::from(look.total.max(1)),
        selected_bytes: selected,
        ..FoundFiles::default()
    };
    t.t.folder = look.folder.display().to_string();
    t.t.folder_by_hand = intake;
    t.t.check_fraction = None;
    if part {
        t.t.found_part = Some(found.clone());
        t.t.state = StateName::Paused;
        t.t.pause_reason = Some(PauseReason::Manual);
        t.t.progress_bytes = found.verified_bytes;
        t.t.finished = false;
    } else {
        t.t.found_part = None;
        t.t.state = StateName::Seeding;
        t.t.pause_reason = None;
        t.t.progress_bytes = t.t.selected_bytes;
        t.t.finished = true;
    }
    t.sync_check();
    found
}

/// The end of the name of a folder renamed by hand that holds all the files of a download the
/// pretend import brought over without them.
pub(super) const DEMO_RENAMED: &str = " (renamed)";

/// What a first look sees in `folder`: a download misses a third of its files there (none in a
/// folder renamed by hand).
pub(super) fn found_look(t: &MockTorrent, folder: &str) -> FolderLook {
    let total = t.files.iter().filter(|f| f.length > 0).count().max(1) as u32;
    let part = t.t.kind == Kind::Intake && !folder.ends_with(DEMO_RENAMED);
    let missing = if part { total / 3 } else { 0 };
    FolderLook {
        folder: std::path::PathBuf::from(folder),
        total,
        sized: total - missing,
        other_size: 0,
    }
}

impl State {
    pub(super) fn files(&mut self, h: &str) -> anyhow::Result<Vec<FileRow>> {
        let prio = self.prio.get(h).cloned().unwrap_or_default();
        let t = self.find(h)?;
        let share = if t.t.selected_bytes > 0 {
            t.t.progress_bytes as f64 / t.t.selected_bytes as f64
        } else {
            0.0
        };
        // Issue #9: while it is checked, each file says where the check is with it.
        let unread = checks::rest_files(t);
        let checks = t.file_checks().map(|c| c.1);
        Ok(t.files
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let index = i as u32;
                let included = t.only.as_ref().is_none_or(|o| o.contains(&index));
                let check = checks.as_ref().map(|c| c[i]).or(unread[i]);
                let have = if let Some((_, have)) = check {
                    have
                } else if !included {
                    t.left_of(index)
                } else if t.t.finished || t.t.kind == Kind::Air {
                    f.length
                } else {
                    (f.length as f64 * (share * (0.6 + (index % 3) as f64 * 0.3)).min(1.0)).floor()
                        as u64
                };
                // Issue #42: what was asked of this file by itself.
                let (asked, found) = t.chosen_file(index);
                let have = found.as_ref().map_or(have, |f| f.good);
                FileRow {
                    index,
                    path: f.path.clone(),
                    length: f.length,
                    have_bytes: have.min(f.length),
                    included,
                    priority: if included {
                        prio.get(&index).copied().unwrap_or(Priority::Normal)
                    } else {
                        Priority::Skip
                    },
                    folder: None,
                    check: check.map(|(state, _)| state).or(asked),
                    deleted: t.deleted(index),
                    found,
                }
            })
            .collect())
    }

    pub(super) fn haves(&mut self, h: &str) -> anyhow::Result<Haves> {
        let t = self.find(h)?;
        let pieces = t.pieces;
        let mut bits = vec![0u8; pieces.div_ceil(8) as usize];
        let share = if t.t.kind == Kind::Air || t.t.finished {
            1.0
        } else {
            t.t.progress_bytes as f64 / t.t.selected_bytes.max(1) as f64
        };
        let mut r = Rng::new(pieces);
        for i in 0..pieces {
            // Downloads fill in runs, not uniformly: more at the start, some islands later.
            let bias = 1.0 - i as f64 / pieces as f64;
            if r.next() < share * (0.55 + bias * 0.9) {
                bits[(i >> 3) as usize] |= 0x80 >> (i & 7);
            }
        }
        Ok(Haves { bits, pieces })
    }

    pub(super) fn preview(&mut self, source: &Source, air_folder: Option<String>) -> Preview {
        let link = !matches!(source, Source::File(_));
        let key = source.key().to_owned();
        // A real .torrent on the disk shows its own name and files (pictures of a given one).
        let real = match source {
            Source::File(path) if !self.previews.contains_key(&key) => std::fs::read(path)
                .ok()
                .and_then(|b| bolttorrent_core::preflight::listing(&b).ok()),
            _ => None,
        };
        if !self.previews.contains_key(&key) {
            let base = if let Some((name, ..)) = &real {
                name.clone()
            } else if let (true, Some(name)) = (link, crate::views::dialogs::links::name_in(&key)) {
                // A magnet is what it says it is.
                name
            } else if link {
                "Wikipedia — article dump, December 2026".to_owned()
            } else {
                let leaf = key.rsplit(['\\', '/']).next().unwrap_or("torrent");
                match leaf.len().checked_sub(8) {
                    Some(cut) if leaf[cut..].eq_ignore_ascii_case(".torrent") => {
                        leaf[..cut].to_owned()
                    }
                    _ => leaf.to_owned(),
                }
            };
            let content = if contains_any(&base, &["iso", "linux", "ubuntu", "fedora", "debian"]) {
                ContentHint::Disk
            } else if contains_any(&base, &["flac", "mp3", "музык", "audio"]) {
                ContentHint::Audio
            } else {
                ContentHint::Video
            };
            let size = if link {
                22.0
            } else {
                3.0 + self.r.next() * 18.0
            } * GB;
            let name: &'static str = Box::leak(base.into_boxed_str());
            let seed = Seed::new(name, Kind::Intake, size, content, 0.0);
            let mut t = make_torrent(&mut self.r, &mut self.hash_n, &seed, self.now);
            if let Some((_, _, files)) = real {
                let total = files.iter().map(|f| f.length).sum();
                t.files = files
                    .into_iter()
                    .map(|f| MockFile {
                        path: f.path,
                        length: f.length,
                    })
                    .collect();
                (t.t.total_bytes, t.t.selected_bytes) = (total, total);
            }
            self.previews.insert(key.clone(), t);
        }
        // What the list has by the same name is the same torrent; it has other trackers here.
        let name = self.previews[&key].t.name.clone();
        let twin = self.torrents.iter().find(|x| x.t.original_name == name);
        let twin = twin.map(|x| (x.t.info_hash.clone(), x.t.kind));
        if let Some((hash, _)) = &twin
            && let Some(t) = self.previews.get_mut(&key)
        {
            t.t.info_hash.clone_from(hash);
        }
        let already = twin.map(|(_, kind)| kind);
        // A file and the magnet of the same torrent.
        let other = self.previews.iter().find(|(k, x)| **k != key && x.t.name == name);
        if let (None, Some(hash)) = (already, other.map(|(_, x)| x.t.info_hash.clone()))
            && let Some(t) = self.previews.get_mut(&key)
        {
            t.t.info_hash = hash;
        }
        let t = &self.previews[&key];
        let files: Vec<PreviewFile> = t
            .files
            .iter()
            .enumerate()
            .map(|(i, f)| PreviewFile {
                index: i as u32,
                path: f.path.clone(),
                length: f.length,
            })
            .collect();
        let air = air_folder.map(|folder| {
            let empty = contains_any(&folder, &["пуст", "empty"]);
            AirCheck {
                files_total: files.len() as u32,
                files_found: if empty { 0 } else { files.len() as u32 },
                missing: if empty {
                    files.iter().map(|f| f.path.join(std::path::MAIN_SEPARATOR_STR)).collect()
                } else {
                    Vec::new()
                },
                wrong_size: Vec::new(),
                folder,
            }
        });
        Preview {
            direct: None,
            info_hash: t.t.info_hash.clone(),
            name: t.t.name.clone(),
            total_bytes: t.t.total_bytes,
            private: false,
            tracker_hosts: match already {
                Some(_) => vec!["open.example.org".into()],
                None => t.t.trackers.iter().map(|x| x.host.clone()).collect(),
            },
            // One file alone has no folder of its own; the demo makes no others like that.
            multi_file: files.len() != 1 || files[0].path.len() > 1,
            files,
            already,
            air,
            select_only: None,
            info_hash_v2: t.t.info_hash_v2.clone(),
        }
    }

    pub(super) fn add(&mut self, req: AddRequest) -> anyhow::Result<String> {
        let key = req.source.key().to_owned();
        if links::gives_a_file(&key) {
            let name = req.opts.renames.get(&0).and_then(|p| p.last().cloned());
            let category = req.opts.category.filter(|c| !c.is_empty());
            let id = links::add(self, &key, &req.folder, name, req.start_paused, category);
            self.emit();
            return id.context("This download is already in the list");
        }
        let Some(mut t) = self.previews.remove(&key) else {
            bail!("Preview the torrent first");
        };
        if let Some(there) = self.torrents.iter_mut().find(|x| x.t.info_hash == t.t.info_hash) {
            let merge = req.opts.merge_trackers.unwrap_or(self.settings.adding.merge_trackers);
            anyhow::ensure!(merge, "\"{}\" is already in the list", there.t.name);
            if let Some(mut one) = there.t.trackers.first().cloned() {
                one.host = "open.example.org".into();
                there.t.trackers.push(one);
            }
            let hash = there.t.info_hash.clone();
            self.emit();
            return Ok(hash);
        }
        t.t.kind = req.kind;
        t.hist = Hist {
            up: vec![0.0; self.hist.up.len()],
            down: vec![0.0; self.hist.down.len()],
            peers: vec![0; self.hist.up.len()],
        };
        t.only = req.only_files.map(|o| o.into_iter().collect());
        t.t.selected_bytes = match &t.only {
            Some(only) => t
                .files
                .iter()
                .enumerate()
                .filter(|(i, _)| only.contains(&(*i as u32)))
                .map(|(_, f)| f.length)
                .sum(),
            None => t.t.total_bytes,
        };
        t.t.added_unix = self.now;
        if req.kind == Kind::Air {
            t.t.folder = req.folder;
            t.t.state = StateName::Checking;
            t.t.check_fraction = Some(0.0);
            t.t.progress_bytes = 0;
            t.t.ratio_limit = None;
            t.t.queue_pos = None;
        } else {
            for (index, path) in &req.opts.renames {
                if let Some(file) = t.files.get_mut(*index) {
                    file.path.clone_from(path);
                }
            }
            let a = &self.settings.adding;
            t.t.auto_tmm = req.opts.auto_tmm.unwrap_or(a.auto_tmm);
            t.t.category = req.opts.category.clone().filter(|c| !c.is_empty());
            let base = match (&t.t.category, t.t.auto_tmm) {
                (Some(c), true) => self
                    .settings
                    .categories
                    .iter()
                    .find(|x| &x.name == c)
                    .and_then(|x| x.folder.clone())
                    .unwrap_or_else(|| req.folder.clone()),
                _ => req.folder.clone(),
            };
            // Its own folder by the name asked for in the dialog, or its own.
            let own = req
                .opts
                .folder_name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(&t.t.name)
                .to_owned();
            (t.t.folder, t.t.root) = match req.opts.layout.unwrap_or(a.content_layout) {
                ContentLayout::NoSubfolder => (base, None),
                _ => (format!("{base}\\{own}"), Some(own)),
            };
            t.t.state = if req.start_paused {
                StateName::Paused
            } else {
                StateName::Queued
            };
            t.t.pause_reason = Some(if req.start_paused {
                PauseReason::Manual
            } else {
                PauseReason::Queue
            });
            t.t.ratio_limit = req.ratio_limit;
            if req
                .opts
                .add_to_top
                .unwrap_or(self.settings.adding.add_to_top)
            {
                for x in &mut self.torrents {
                    if let Some(q) = &mut x.t.queue_pos {
                        *q += 1;
                    }
                }
                t.t.queue_pos = Some(0);
            } else {
                t.t.queue_pos = Some(
                    self.torrents
                        .iter()
                        .filter_map(|x| x.t.queue_pos)
                        .max()
                        .map_or(0, |m| m + 1),
                );
            }
        }
        let hash = t.t.info_hash.clone();
        self.torrents.push(t);
        self.event(EventKind::Added, "Torrent added", &hash);
        self.emit();
        Ok(hash)
    }

    /// `Engine::set_paused_many` (a pause) and `Engine::resume` on the made-up list: those past
    /// their limits are told, not started.
    pub(super) fn set_paused_many(&mut self, hashes: &[String], paused: bool) -> Batch {
        let several = hashes.len() > 1;
        let match_all = self.settings.share.match_all;
        let mut batch = Batch::default();
        for h in hashes {
            let is = |s: &mut Self, f: &dyn Fn(&Torrent) -> bool| s.find(h).is_ok_and(|t| f(&t.t));
            if paused && several && is(self, &|t| t.state == StateName::Done) {
                continue;
            }
            if !paused && is(self, &|t| t.state != StateName::Error && limits::past(t, match_all)) {
                batch.past_limit.push(h.clone());
                continue;
            }
            match self.set_paused(h, paused) {
                Ok(()) => batch.done.push(h.clone()),
                Err(e) => batch.failed.push((h.clone(), format!("{e:#}"))),
            }
        }
        batch
    }

    /// `Engine::seed_past_limits` on the made-up list.
    pub(super) fn seed_past_limits(&mut self, hashes: &[String]) -> Batch {
        let settings = self.settings.clone();
        for t in self.torrents.iter_mut().filter(|t| hashes.contains(&t.t.info_hash)) {
            let action = t.t.share.action;
            t.t.share = SeedLimits { action, ..limits::demo_share(false, None) };
            limits::resolve(&mut t.t, &settings);
        }
        let mut batch = self.set_paused_many(hashes, false);
        batch.unlimited = batch.done.clone();
        batch
    }

    /// `Engine::pause_all` on the made-up list.
    pub(super) fn pause_all(&mut self, kind: Option<Kind>, paused: bool) -> Batch {
        use StateName::{Done, Error, Paused};
        let hashes = self
            .torrents
            .iter()
            .filter(|t| kind.is_none_or(|k| t.t.kind == k))
            .filter(|t| match paused {
                true => !matches!(t.t.state, Paused | Done | Error),
                false => t.t.state == Paused,
            });
        // Resuming, those paused each by itself wait on while there are others.
        let (with_all, alone): (Vec<_>, Vec<_>) =
            hashes.map(|t| (t.t.paused_with_all, t.t.info_hash.clone())).partition(|(all, _)| *all);
        let names = |of: Vec<(bool, String)>| of.into_iter().map(|(_, h)| h).collect::<Vec<_>>();
        let (mut hashes, mut own_pause) = (names(with_all), names(alone));
        if paused || hashes.is_empty() {
            hashes.append(&mut own_pause);
        }
        let batch = Batch { own_pause, ..self.set_paused_many(&hashes, paused) };
        for t in self.torrents.iter_mut().filter(|t| batch.done.contains(&t.t.info_hash)) {
            t.t.paused_with_all = paused;
        }
        self.emit();
        batch
    }

    /// One call after another on the made-up list, with the answer of a batch.
    pub(super) fn each(
        &mut self,
        hashes: Vec<String>,
        mut act: impl FnMut(&mut Self, &str) -> anyhow::Result<()>,
    ) -> Batch {
        let mut batch = Batch::default();
        for h in hashes {
            match act(self, &h) {
                Ok(()) => batch.done.push(h),
                Err(e) => batch.failed.push((h, format!("{e:#}"))),
            }
        }
        batch
    }

    pub(super) fn set_torrent_meta(&mut self, edit: TorrentMeta) -> anyhow::Result<()> {
        let t = self.find(&edit.hash)?;
        let name = edit.name.map(|n| n.trim().to_owned());
        t.t.display_name = name.filter(|n| !n.is_empty());
        t.t.name = t.t.display_name.clone().unwrap_or_else(|| t.t.original_name.clone());
        let moves = t.t.auto_tmm && t.t.category != edit.category;
        t.t.category = edit.category;
        t.t.tags = edit.tags;
        // Its limits may come from its new category.
        let settings = self.settings.clone();
        let t = &mut self.find(&edit.hash)?.t;
        limits::resolve(t, &settings);
        // A download in automatic mode goes to the folder of its category.
        let of = |c: &String| settings.categories.iter().find(|x| x.name == *c)?.folder.clone();
        let base = t.category.as_ref().and_then(of).or_else(|| {
            settings.adding.save_path.as_ref().map(|p| p.display().to_string())
        });
        if let Some(base) = base.filter(|_| moves) {
            let own = t.root.clone().unwrap_or_else(|| t.original_name.clone());
            t.folder = format!("{base}\\{own}");
        }
        self.emit();
        Ok(())
    }

    pub(super) fn set_paused(&mut self, h: &str, paused: bool) -> anyhow::Result<()> {
        let t = self.find(h)?;
        if !paused && t.t.found_part.is_some() {
            bail!(
                "Only a part of its files was found in the folder it was pointed at. To let \
                 BoltTorrent download the rest there, choose \"Download the rest here\""
            );
        }
        if !paused {
            t.t.error = None;
        }
        t.t.paused_with_all = false;
        if paused {
            // Issue #9: a check paused midway keeps where it stood; one that waited for its turn
            // had read nothing.
            if t.t.state == StateName::Checking {
                t.cut = t.t.check_fraction.map(f64::from);
                t.t.check_fraction = None;
            }
            t.t.state = StateName::Paused;
            t.t.pause_reason = Some(PauseReason::Manual);
        } else if t.cut.take().is_some() {
            // Started again, the check reads every file from the first.
            t.t.state = StateName::Checking;
            t.t.check_fraction = Some(0.0);
            t.t.pause_reason = None;
        } else if t.t.direct.is_some() && !t.t.finished {
            // A file from a link (issue #46) has places of its own; here there is always one.
            t.t.state = StateName::Downloading;
            t.t.pause_reason = None;
            t.down_base = t.down_base.max(6. * MB);
        } else if t.t.kind == Kind::Intake && !t.t.finished {
            t.t.state = StateName::Queued;
            t.t.pause_reason = Some(PauseReason::Queue);
        } else {
            t.t.state = StateName::Seeding;
            t.t.pause_reason = None;
            if t.up_base == 0.0 {
                t.up_base = 0.2 * MB;
            }
        }
        t.sync_check();
        self.emit();
        Ok(())
    }

    pub(super) fn recheck(&mut self, h: &str) -> anyhow::Result<()> {
        let t = self.find(h)?;
        t.t.state = StateName::Checking;
        t.t.check_fraction = Some(0.0);
        t.t.error = None;
        t.cut = None;
        t.sync_check();
        self.emit();
        Ok(())
    }

    pub(super) fn remove(&mut self, h: &str, delete_files: bool) -> anyhow::Result<()> {
        let t = self.find(h)?;
        if delete_files && t.t.kind == Kind::Air {
            bail!("Files of Air torrents are never deleted");
        }
        if delete_files && let Some(used) = self.in_use(h) {
            bail!(
                "The files were not deleted, because the torrent \"{}\" uses them too. To take this one off the list, remove it without its files",
                used.by
            );
        }
        let t = self.find(h)?;
        let (hash, name, kind) = (t.t.info_hash.clone(), t.t.name.clone(), t.t.kind);
        self.leaves_disk(h, delete_files);
        if let Some(at) = self.torrents.iter().position(|x| x.t.info_hash == h) {
            let t = self.torrents.remove(at);
            self.kept.retain(|(_, k)| k.t.info_hash != h);
            if !delete_files {
                self.kept.push((at, t));
            }
        }
        self.event_raw(
            EventKind::Removed,
            "Torrent removed",
            Some((hash, name)),
            Some(kind),
        );
        self.emit();
        Ok(())
    }

    pub(super) fn set_files(&mut self, h: &str, files: Vec<u32>) -> anyhow::Result<()> {
        let only: HashSet<u32> = files.into_iter().collect();
        if let Some(m) = self.prio.get_mut(h) {
            m.retain(|i, p| *p != Priority::Skip || !only.contains(i));
        }
        let t = self.find(h)?;
        t.choosing(&only);
        t.t.selected_bytes = t
            .files
            .iter()
            .enumerate()
            .filter(|(i, _)| only.contains(&(*i as u32)))
            .map(|(_, f)| f.length)
            .sum();
        t.t.progress_bytes = t.t.progress_bytes.min(t.t.selected_bytes);
        t.only = Some(only);
        self.emit();
        Ok(())
    }

    pub(super) fn move_in_queue(&mut self, h: &str, pos: u32) -> anyhow::Result<()> {
        self.find(h)?;
        let mut q: Vec<usize> = (0..self.torrents.len())
            .filter(|&i| self.torrents[i].t.kind == Kind::Intake && !self.torrents[i].t.finished)
            .collect();
        q.sort_by_key(|&i| self.torrents[i].t.queue_pos.unwrap_or(0));
        let me = self.torrents.iter().position(|t| t.t.info_hash == h);
        q.retain(|&i| Some(i) != me);
        if let Some(me) = me {
            q.insert((pos as usize).min(q.len()), me);
        }
        for (n, i) in q.into_iter().enumerate() {
            self.torrents[i].t.queue_pos = Some(n as u32);
        }
        self.tick();
        Ok(())
    }

    pub(super) fn create_finish(&mut self, req: &CreateRequest, total: u64) -> Created {
        self.creating = None;
        let name = req
            .name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| {
                req.path
                    .rsplit(['\\', '/'])
                    .find(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "release".to_owned());
        let info_hash = make_hash(&mut self.r, &mut self.hash_n);
        let piece = (8.0 * MB) as u64;
        let created = Created {
            info_hash: info_hash.clone(),
            name: name.clone(),
            total_bytes: total,
            piece_length: piece,
            pieces: total.div_ceil(piece) as u32,
            file: req.output.clone(),
            seed_error: None,
            // A pure v2 torrent's own hash is its v2 hash cut to 40 digits.
            info_hash_v2: (req.format != TorrentFormat::V1).then(|| {
                let more = make_hash(&mut self.r, &mut self.hash_n);
                if req.format == TorrentFormat::V2 {
                    format!("{info_hash}{}", &more[..24])
                } else {
                    format!("{more}{}", &info_hash[..24])
                }
            }),
        };
        if let Some(kind) = req.seed {
            let leaked: &'static str = Box::leak(name.into_boxed_str());
            let seed = Seed {
                state: Some(StateName::Checking),
                private: req.private,
                folder: req.path.clone(),
                // The files are all there: Air's "amount" is what it gave away, a download's
                // what it has.
                ..Seed::new(
                    leaked,
                    kind,
                    total as f64,
                    ContentHint::Video,
                    if kind == Kind::Air { 0.0 } else { 1.0 },
                )
            };
            let mut t = make_torrent(&mut self.r, &mut self.hash_n, &seed, self.now);
            t.t.info_hash = info_hash.clone();
            t.t.check_fraction = Some(0.0);
            t.t.folder = req.path.clone();
            (t.t.uploaded_bytes, t.t.downloaded_bytes, t.t.ratio_limit) = (0, 0, None);
            self.torrents.push(t);
            self.event(EventKind::Added, "Torrent added", &info_hash);
            self.emit();
        }
        created
    }

    pub(super) fn magnet_link(&mut self, h: &str) -> anyhow::Result<String> {
        let rows = self.trackers(h)?;
        let t = self.find(h)?;
        let tr: String = rows
            .iter()
            .map(|x| format!("&tr={}", encode_uri_component(&x.url)))
            .collect();
        Ok(format!(
            "magnet:?xt=urn:btih:{}&dn={}{tr}",
            t.t.info_hash,
            encode_uri_component(&t.t.original_name)
        ))
    }
}
