//! The demo engine as the window calls it: every call of [`Backend`], most of them a line that changes the
//! state and answers.

use super::*;

impl Backend for DemoBackend {
    fn is_demo(&self) -> bool {
        true
    }

    fn remote(&self) -> Arc<dyn RemoteApi> {
        self.remote.clone()
    }

    fn update_view(&self) -> UpdateView {
        self.demo_update_view()
    }

    fn check_update(&self) -> Call<()> {
        self.demo_check_update()
    }

    fn download_update(&self) -> Call<()> {
        self.demo_download_update()
    }

    fn cancel_update(&self) -> Call<()> {
        self.demo_cancel_update()
    }

    fn install_update(&self, _minimized: bool) -> Call<()> {
        self.demo_install_update()
    }

    fn update_picture(&self, p: &Picture) -> Call<PathBuf> {
        self.demo_update_picture(p)
    }

    fn move_to_applications(&self) -> Call<()> {
        self.demo_move_to_applications()
    }

    fn events(&self) -> async_channel::Receiver<BackendEvent> {
        self.rx.clone()
    }

    fn snapshot(&self) -> Call<Snapshot> {
        self.now(|s| Ok(s.snap()))
    }

    fn history(&self, span: ChartSpan) -> Call<History> {
        self.now(|s| {
            Ok(match span {
                ChartSpan::HalfHour => s.history(),
                long => s.long_history(long),
            })
        })
    }

    fn window(&self, span: ChartSpan, from_unix: u64, to_unix: u64) -> Call<Vec<WindowShare>> {
        self.now(|s| {
            Ok(match span {
                ChartSpan::HalfHour => s.window(from_unix, to_unix),
                long => s.long_window(long, from_unix, to_unix),
            })
        })
    }

    fn received(&self, hash: &str) -> Call<Received> {
        self.now(|s| s.received(hash))
    }

    fn upload_days(&self, hash: &str) -> Call<UploadDays> {
        self.now(|s| Ok(s.upload_days(hash)))
    }

    fn last_uploads(&self) -> Call<LastUploads> {
        self.now(|s| Ok(s.last_uploads()))
    }

    fn engine_events(&self) -> Call<Journal> {
        self.now(|s| Ok((s.events_rev, s.log.clone())))
    }

    fn hide_events(&self, ids: Vec<u64>, hidden: bool) -> Call<u64> {
        self.now(|s| {
            let ids: HashSet<_> = ids.into_iter().collect();
            let mut changed = false;
            for e in s.log.iter_mut().filter(|e| ids.contains(&e.id)) {
                changed |= e.hidden != hidden;
                e.hidden = hidden;
            }
            if changed {
                s.events_rev += 1;
            }
            Ok(s.events_rev)
        })
    }

    fn daily(&self) -> Call<DailyHistory> {
        self.now(|s| {
            Ok(DailyHistory {
                days: s.days.clone(),
                archive: Default::default(),
                given: s.given_by(),
            })
        })
    }

    fn files(&self, hash: &str) -> Call<Vec<FileRow>> {
        self.now(|s| s.files(hash))
    }

    fn haves(&self, hash: &str) -> Call<Haves> {
        self.now(|s| s.haves(hash))
    }

    fn minutes(&self, hash: &str) -> Call<Vec<u64>> {
        self.now(|s| {
            let t = s.find(hash)?;
            // The torrent's half hour of seconds, summed by the minute.
            let up = &t.hist.up;
            let start = up.len().saturating_sub(30 * 60);
            let mut out = vec![0u64; 30];
            for (i, v) in up[start..].iter().enumerate() {
                let k = (i + 30 * 60 - (up.len() - start)) / 60;
                out[k.min(29)] += *v as u64;
            }
            Ok(out)
        })
    }

    fn preview(&self, source: Source, air_folder: Option<String>, _kind: Kind) -> Call<Preview> {
        // Links are always resolved for Intake, which lives on the regular network.
        let ms = if matches!(source, Source::File(_)) {
            250
        } else {
            1400
        };
        #[cfg(test)]
        {
            self.state.lock().looked_for += 1;
        }
        self.later(ms, move |s| {
            // A link nobody has the files of.
            anyhow::ensure!(
                !source.key().contains("dn=nobody"),
                "Could not fetch magnet metadata within 60 seconds"
            );
            // Any address that is not one of a .torrent is a page here, unless a feed gave it:
            // some give the .torrent without saying so.
            if let Some(p) = links::preview(s, source.key()) {
                return Ok(p);
            }
            let fed = s.rss_list.iter().any(|x| x.link == source.key());
            anyhow::ensure!(
                fed || crate::views::dialogs::links::surely_torrent(&source),
                bolttorrent_core::engine::NOT_A_TORRENT
            );
            // A file that is there and is no torrent is told as the engine tells it.
            if let Source::File(path) = &source
                && let Ok(bytes) = std::fs::read(path)
            {
                bolttorrent_core::preflight::listing(&bytes)?;
            }
            Ok(s.preview(&source, air_folder))
        })
    }

    fn add(&self, req: AddRequest) -> Call<String> {
        #[cfg(test)]
        if let Some(why) = self.state.lock().refuse.take() {
            return ready(Err(anyhow!(why)));
        }
        self.later(200, move |s| {
            let link = req.source.key().to_owned();
            let hash = s.add(req)?;
            // As the services do: an article taken by hand is downloaded too.
            if let Some(x) = s.rss_list.iter_mut().find(|x| x.link == link) {
                (x.downloaded, x.read, x.info_hash) = (true, true, Some(hash.clone()));
                s.rss_changed();
            }
            Ok(hash)
        })
    }

    fn set_paused(&self, hashes: Vec<String>, paused: bool) -> Call<Batch> {
        self.now(|s| Ok(s.set_paused_many(&hashes, paused)))
    }

    fn seed_past_limits(&self, hashes: Vec<String>) -> Call<Batch> {
        self.now(|s| Ok(s.seed_past_limits(&hashes)))
    }

    fn pause_all(&self, kind: Option<Kind>, paused: bool) -> Call<Batch> {
        self.now(|s| Ok(s.pause_all(kind, paused)))
    }

    fn recheck(&self, hash: &str) -> Call<()> {
        self.now(|s| s.recheck(hash))
    }

    fn recheck_many(&self, hashes: Vec<String>) -> Call<Batch> {
        self.now(|s| Ok(s.each(hashes, |s, h| s.recheck(h))))
    }

    fn check_first(&self, hashes: Vec<String>) -> Call<()> {
        // The demo has no line of checks: one waiting starts its check at once.
        self.now(|s| {
            for h in &hashes {
                let t = s.find(h)?;
                if t.t.check_waits() {
                    t.t.check_fraction = Some(0.0);
                    t.sync_check();
                } else if t.t.in_check_line() {
                    checks::start_rest(t);
                }
            }
            s.emit();
            Ok(())
        })
    }

    fn completion_report(&self, hashes: Vec<String>) -> Call<Vec<super::super::CompleteReport>> {
        self.now(|s| s.completion_report(&hashes))
    }

    fn mark_complete(&self, hashes: Vec<String>) -> Call<Batch> {
        self.now(|s| Ok(s.mark_complete(hashes)))
    }

    fn remove_many(&self, hashes: Vec<String>, delete_files: bool) -> Call<Batch> {
        self.now(|s| Ok(s.each(hashes, |s, h| s.remove(h, delete_files))))
    }

    fn files_in_use(&self, hashes: Vec<String>) -> Call<Vec<InUse>> {
        self.now(|s| Ok(hashes.iter().filter_map(|h| s.in_use(h)).collect()))
    }

    fn bring_back(&self, hashes: Vec<String>) -> Call<Batch> {
        // The last one gone first: each finds the place it left.
        let last_first = hashes.into_iter().rev().collect();
        self.now(|s| {
            Ok(s.each(last_first, |s, h| {
                let i = s.kept.iter().position(|(_, k)| k.t.info_hash == h);
                let (at, t) = s.kept.remove(i.context("It is not kept any more. Add it again")?);
                if s.torrents.iter().any(|x| x.t.info_hash == h) {
                    bail!("\"{}\" is already in the list", t.t.name);
                }
                s.torrents.insert(at.min(s.torrents.len()), t);
                let left = s.log.iter_mut().find(|e| {
                    e.kind == EventKind::Removed && e.info_hash.as_deref() == Some(h)
                });
                if let Some(e) = left {
                    e.hidden = true;
                    s.events_rev += 1;
                }
                s.emit();
                Ok(())
            }))
        })
    }

    fn set_files(&self, hash: &str, files: Vec<u32>) -> Call<()> {
        self.now(|s| s.set_files(hash, files))
    }

    fn move_in_queue(&self, hash: &str, pos: u32) -> Call<()> {
        self.now(|s| s.move_in_queue(hash, pos))
    }

    fn set_ratio(&self, hash: &str, ratio: Option<f32>) -> Call<()> {
        self.now(|s| {
            let t = &mut s.find(hash)?.t;
            t.ratio_limit = ratio;
            t.share.ratio = limits::own_or_none(ratio);
            s.emit();
            Ok(())
        })
    }

    fn set_speed_mode(&self, mode: SpeedMode) -> Call<()> {
        self.now(|s| {
            s.settings.speed_mode = mode;
            s.emit();
            Ok(())
        })
    }

    fn set_max_active(&self, n: u32) -> Call<()> {
        self.now(|s| {
            s.settings.max_active_downloads = n.clamp(1, 10);
            s.emit();
            Ok(())
        })
    }

    fn set_default_ratio(&self, ratio: Option<f32>) -> Call<()> {
        self.now(|s| {
            s.settings.default_ratio_limit = ratio;
            s.resolve_shares();
            s.emit();
            Ok(())
        })
    }

    fn peers(&self, hash: &str) -> Call<Vec<PeerDetail>> {
        #[cfg(test)]
        self.peers_asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.now(|s| s.peers(hash))
    }

    fn session_stats(&self) -> Call<SessionStats> {
        self.now(|s| Ok(s.session_stats()))
    }

    fn set_limits(&self, upload_kib: Option<u32>, download_kib: Option<u32>) -> Call<()> {
        self.now(|s| {
            s.settings.upload_limit_kib = upload_kib;
            s.settings.download_limit_kib = download_kib;
            s.emit();
            Ok(())
        })
    }

    fn set_normal_limits(&self, upload_kib: Option<u32>, download_kib: Option<u32>) -> Call<()> {
        self.now(|s| {
            s.settings.set_normal_limits(upload_kib, download_kib);
            s.emit();
            Ok(())
        })
    }

    fn set_network(&self, kind: Kind, net: NetworkSettings) -> Call<()> {
        self.now(|s| s.set_network(kind, net))
    }

    fn add_peers(&self, _hash: &str, peers: Vec<String>) -> Call<u32> {
        ready(Ok(peers.iter().filter(|p| is_peer_addr(p)).count() as u32))
    }

    fn save_torrent(&self, _hash: &str, _to: String) -> Call<()> {
        ready(Ok(()))
    }

    fn save_cached_torrent(&self, _info_hash: &str, _to: String) -> Call<()> {
        ready(Ok(()))
    }

    fn create_torrent(&self, req: CreateRequest) -> Call<Created> {
        let state = self.state.clone();
        Box::pin(async move {
            let total = (23.4 * GB) as u64;
            state.lock().creating = Some((0, total));
            for i in 1..=25u64 {
                Delay::new(Duration::from_millis(100)).await;
                let mut s = state.lock();
                if std::mem::take(&mut s.create_cancelled) {
                    s.creating = None;
                    anyhow::bail!("Torrent creation cancelled");
                }
                s.creating = Some((total * i / 25, total));
            }
            Ok(state.lock().create_finish(&req, total))
        })
    }

    fn create_progress(&self) -> Call<Option<(u64, u64)>> {
        self.now(|s| Ok(s.creating))
    }

    fn cancel_create(&self) -> Call<()> {
        self.now(|s| {
            s.create_cancelled = s.creating.is_some();
            Ok(())
        })
    }

    fn open_in_player(&self, _hash: &str, _file_index: Option<u32>) -> Call<()> {
        ready(Ok(()))
    }

    fn logs(&self) -> Call<Vec<LogLine>> {
        self.now(|s| Ok(s.log_lines.clone()))
    }

    fn app_settings(&self) -> Call<AppSettings> {
        self.now(|s| Ok(s.app.clone()))
    }

    fn set_app_settings(&self, settings: AppSettings) -> Call<()> {
        self.now(|s| {
            s.app = AppSettings {
                disk_guard_min_gb: settings.disk_guard_min_gb.max(1),
                ..settings
            };
            Ok(())
        })
    }

    fn program_there(&self, command: &str) -> Call<bool> {
        ready(Ok(!command.contains("gone")))
    }

    fn free_space(&self, path: &str) -> Call<Option<u64>> {
        if unreached::on_the_drive_away(path) && self.state.lock().opts.scenario == Scenario::Unreached {
            return ready(Ok(None));
        }
        self.now(|s| Ok(Some(s.disk_room(path).free)))
    }

    fn disk_room(&self, path: &str) -> Call<Option<DiskRoom>> {
        if unreached::on_the_drive_away(path) && self.state.lock().opts.scenario == Scenario::Unreached {
            return ready(Ok(None));
        }
        self.now(|s| Ok(Some(s.disk_room(path))))
    }

    fn open_bin(&self) -> Call<()> {
        ready(Ok(()))
    }

    fn look_at_dir(&self, path: &str, probe: bool) -> Call<DirLook> {
        self.now(|s| {
            let look = dirs::look(path);
            Ok(DirLook {
                free: look.drive.then(|| s.disk_room(path).free),
                writable: look.writable.filter(|_| probe),
                ..look
            })
        })
    }

    /// As much as the demo's `create_torrent` hashes.
    fn weigh(&self, path: &str) -> Call<(u64, u64)> {
        let file = path.rsplit(['\\', '/']).next().is_some_and(|n| n.contains('.'));
        ready(Ok((if file { 1 } else { 128 }, (23.4 * GB) as u64)))
    }

    /// The real disk is looked at, not made up: tests and pictures put files into a folder.
    fn already_there(
        &self,
        folder: String,
        files: Vec<(u32, Vec<String>)>,
        ending: String,
    ) -> Call<Vec<(u32, u64)>> {
        ready(Ok(super::super::already_there(&folder, files, &ending)))
    }

    fn reveal(&self, _path: &str) -> Call<()> {
        ready(Ok(()))
    }

    fn cancel_after_done(&self) -> Call<()> {
        ready(Ok(()))
    }

    fn set_torrent_limits(
        &self,
        hash: &str,
        up_kib: Option<u32>,
        down_kib: Option<u32>,
        peer_limit: Option<u32>,
    ) -> Call<()> {
        self.now(|s| {
            let t = s.find(hash)?;
            t.t.up_limit_kib = up_kib;
            t.t.down_limit_kib = down_kib;
            t.t.peer_limit = peer_limit;
            s.emit();
            Ok(())
        })
    }

    fn set_file_priority(&self, hash: &str, indices: Vec<u32>, priority: Priority) -> Call<()> {
        self.now(|s| {
            let n = s.find(hash)?.files.len() as u32;
            let m = s.prio.entry(hash.to_owned()).or_default();
            for i in indices {
                m.insert(i, priority);
            }
            let keep: Vec<u32> = (0..n)
                .filter(|i| m.get(i).copied().unwrap_or(Priority::Normal) != Priority::Skip)
                .collect();
            s.set_files(hash, keep)
        })
    }

    fn file_deletion(&self, hash: &str, indices: Vec<u32>) -> Call<FileDeletion> {
        self.now(|s| s.file_deletion(hash, indices))
    }

    fn delete_files(&self, hash: &str, indices: Vec<u32>) -> Call<DeletedFiles> {
        self.now(|s| s.delete_files(hash, indices))
    }

    fn check_files(&self, hash: &str, indices: Vec<u32>) -> Call<FilesChecked> {
        let asked = self.now(|s| s.ask_check_files(hash, indices)).now_or_never_result();
        if let Err(e) = asked {
            return ready(Err(e));
        }
        let hash = hash.to_owned();
        // Long enough to be seen; the tests do not wait for that.
        self.later(if cfg!(test) { 600 } else { 3200 }, move |s| s.files_checked(&hash))
    }

    fn stop_file_check(&self, hash: &str) -> Call<()> {
        self.now(|s| s.stop_check_files(hash))
    }

    fn cut_extra(&self, hash: &str, indices: Vec<u32>) -> Call<CutFiles> {
        self.now(|s| s.cut_extra(hash, indices))
    }

    fn trackers(&self, hash: &str) -> Call<Vec<TrackerRow>> {
        self.now(|s| s.trackers(hash))
    }

    fn add_trackers(&self, hash: &str, urls: Vec<String>) -> Call<()> {
        self.now(|s| {
            let name = s.find(hash)?.t.name.clone();
            let scheme_ok = |u: &str| {
                let l = u.to_lowercase();
                ["http://", "https://", "udp://"]
                    .iter()
                    .any(|p| l.starts_with(p))
            };
            if let Some(bad) = urls.iter().find(|u| !scheme_ok(u)) {
                bail!("Not a tracker address: {bad}. Use http://, https:// or udp://");
            }
            let n = urls.len();
            s.extra_trackers
                .entry(hash.to_owned())
                .or_default()
                .extend(urls);
            s.add_log(
                LogLevel::Info,
                "bolttorrent_core::engine",
                format!("{name}: {n} tracker(s) added"),
            );
            Ok(())
        })
    }

    fn remove_tracker(&self, hash: &str, id: u64) -> Call<RemovedTracker> {
        self.now(|s| s.remove_tracker(hash, id))
    }

    fn restore_tracker(&self, hash: &str, tracker: RemovedTracker) -> Call<()> {
        self.now(|s| s.restore_tracker(hash, tracker))
    }

    fn replace_trackers(&self, hashes: Vec<String>, from: String, to: String) -> Call<TrackerReplace> {
        self.now(move |s| s.replace_trackers(&hashes, from.trim(), to.trim()))
    }

    fn reannounce(&self, hash: &str) -> Call<()> {
        self.now(|s| {
            let t = s.find(hash)?;
            for tr in &mut t.t.trackers {
                tr.next_announce_secs = Some(1);
            }
            let name = t.t.name.clone();
            s.add_log(
                LogLevel::Info,
                "tracker_comms",
                format!("{name}: announcing now"),
            );
            s.emit();
            Ok(())
        })
    }

    fn search_dht(&self, hash: &str) -> Call<DhtSearch> {
        self.now(|s| {
            let r = s.search_dht(hash)?;
            if r.line.is_some() {
                let name = s.find(hash)?.t.name.clone();
                s.add_log(LogLevel::Info, "dht", format!("{name}: searching the DHT now"));
            }
            Ok(r)
        })
    }

    fn torrent_log(
        &self,
        hash: &str,
        peer: Option<String>,
        after: Option<u64>,
    ) -> Call<Vec<JournalLine>> {
        self.now(|s| s.torrent_log(hash, peer.as_deref(), after))
    }

    fn move_storage(&self, hash: &str, folder: String) -> Call<()> {
        let before = match self
            .now(|s| {
                let t = &mut s.find(hash)?.t;
                if t.kind == Kind::Air {
                    bail!("Air's files are never moved: they are seeded where they are");
                }
                let before = t.state;
                t.state = StateName::Moving;
                t.check_fraction = Some(0.43);
                s.emit();
                Ok(before)
            })
            .now_or_never_result()
        {
            Ok(before) => before,
            Err(e) => return ready(Err(e)),
        };
        let hash = hash.to_owned();
        self.later(900, move |s| {
            let t = s.find(&hash)?;
            // Its own folder goes along by its name.
            let own = t.t.root.clone().unwrap_or_else(|| t.t.original_name.clone());
            t.t.folder = format!("{folder}\\{own}");
            (t.t.state, t.t.check_fraction) = (before, None);
            // It stood on a full disk: from the new place it goes on.
            if t.t.state == StateName::Error {
                t.t.state = StateName::Downloading;
                t.t.error = None;
            }
            let name = t.t.name.clone();
            s.add_log(
                LogLevel::Info,
                "bolttorrent_core::engine",
                format!("{name}: moved to {folder}"),
            );
            s.emit();
            Ok(())
        })
    }

    fn look_at_folder(&self, hash: &str, folder: String) -> Call<FolderLook> {
        self.now(|s| {
            let folder = folder.trim_end_matches(['\\', '/']).to_owned();
            if folder.is_empty() {
                bail!("Choose the folder that holds the files");
            }
            Ok(found_look(s.find(hash)?, &folder))
        })
    }

    fn use_folder(&self, hash: &str, folder: String) -> Call<FoundFiles> {
        let look = self
            .now(|s| {
                let t = s.find(hash)?;
                let folder = folder.trim_end_matches(['\\', '/']).to_owned();
                if folder.is_empty() {
                    bail!("Choose the folder that holds the files");
                }
                if folder.eq_ignore_ascii_case(t.t.folder.trim_end_matches(['\\', '/'])) {
                    bail!("Its files are read from {folder} already. \"Check files\" checks them again");
                }
                let look = found_look(t, &folder);
                if look.sized == 0 {
                    bail!("None of the files of \"{}\" are in {folder}. Nothing was changed", t.t.name);
                }
                // Every piece there is read; the list names the folder only after.
                t.t.state = StateName::Checking;
                t.t.check_fraction = Some(0.0);
                t.t.error = None;
                t.cut = None;
                // Out of its session while it is read: no peers, no speed.
                (t.t.up_bps, t.t.down_bps, t.up_base, t.down_base) = (0, 0, 0.0, 0.0);
                t.sync_check();
                s.emit();
                Ok(look)
            })
            .now_or_never_result();
        let look = match look {
            Ok(look) => look,
            Err(e) => return ready(Err(e)),
        };
        let hash = hash.to_owned();
        self.later(2400, move |s| {
            let t = s.find(&hash)?;
            let found = found_in(t, &look);
            let name = t.t.name.clone();
            let folder = look.folder.display().to_string();
            s.add_log(
                LogLevel::Info,
                "bolttorrent_core::engine",
                format!("{name}: goes on from {folder}"),
            );
            s.emit();
            Ok(found)
        })
    }

    fn download_again(&self, hash: &str) -> Call<()> {
        self.now(|s| {
            let t = s.find(hash)?;
            if t.t.kind != Kind::Intake {
                bail!("Air only seeds and downloads nothing");
            }
            t.t.error = None;
            t.t.state = StateName::Downloading;
            t.t.pause_reason = None;
            t.t.finished = false;
            t.t.progress_bytes = 0;
            s.emit();
            Ok(())
        })
    }

    fn download_rest(&self, hash: &str) -> Call<()> {
        self.now(|s| {
            let t = s.find(hash)?;
            if t.t.kind != Kind::Intake {
                bail!("Air only seeds and downloads nothing");
            }
            t.t.found_part = None;
            t.t.state = StateName::Downloading;
            t.t.pause_reason = None;
            s.emit();
            Ok(())
        })
    }

    fn set_forced(&self, hash: &str, forced: bool) -> Call<()> {
        self.now(|s| {
            let match_all = s.settings.share.match_all;
            if forced && limits::past(&s.find(hash)?.t, match_all) {
                s.seed_past_limits(&[hash.to_owned()]);
            }
            let t = s.find(hash)?;
            t.t.forced = forced;
            if forced && matches!(t.t.state, StateName::Queued | StateName::Paused) {
                t.t.state = if t.t.finished {
                    StateName::Seeding
                } else {
                    StateName::Downloading
                };
                t.t.pause_reason = None;
            }
            s.emit();
            Ok(())
        })
    }

    fn set_torrent_meta(
        &self,
        hash: &str,
        name: Option<String>,
        category: Option<String>,
        tags: Vec<String>,
    ) -> Call<()> {
        let edit = TorrentMeta {
            hash: hash.to_owned(),
            name,
            category,
            tags,
        };
        self.now(|s| s.set_torrent_meta(edit))
    }

    fn set_torrents_meta(&self, edits: Vec<TorrentMeta>) -> Call<Batch> {
        self.now(|s| {
            let mut batch = Batch::default();
            for edit in edits {
                let hash = edit.hash.clone();
                match s.set_torrent_meta(edit) {
                    Ok(()) => batch.done.push(hash),
                    Err(e) => batch.failed.push((hash, format!("{e:#}"))),
                }
            }
            Ok(batch)
        })
    }

    fn torrent_info(&self, hash: &str) -> Call<TorrentInfo> {
        self.now(|s| {
            let t = s.find(hash)?;
            let private = t.t.trackers.iter().any(|x| x.host.ends_with("example.org"));
            Ok(TorrentInfo {
                // A private tracker's comment: the page of the release in its forum.
                comment: private.then(|| {
                    "https://bt.example.org/forum/viewtopic.php?t=6512340\n\
                     The description, screenshots and talk are there."
                        .to_owned()
                }),
                created_by: Some(
                    if private {
                        "uTorrent/3.6"
                    } else {
                        "mktorrent 1.1"
                    }
                    .into(),
                ),
                info_hash_v2: t.t.info_hash_v2.clone(),
                creation_unix: Some(t.t.added_unix.saturating_sub(86400 * 3)),
                piece_length: if t.t.total_bytes as f64 > 8.0 * GB {
                    (16.0 * MB) as u64
                } else {
                    (4.0 * MB) as u64
                },
                pieces: t.pieces,
                private,
            })
        })
    }

    fn friend_link(&self, hash: &str) -> Call<String> {
        self.now(|s| Ok(s.magnet_link(hash)?.split("&tr=").next().unwrap_or_default().to_owned()))
    }

    fn magnet_link(&self, hash: &str) -> Call<String> {
        self.now(|s| s.magnet_link(hash))
    }

    fn set_engine_options(&self, o: EngineOptions) -> Call<()> {
        self.now(|s| {
            let x = &mut s.settings;
            x.peer_limit_global = o.peer_limit_global;
            x.peer_limit_default = o.peer_limit_default;
            x.max_active_seeds = o.max_active_seeds;
            x.default_seed_time_mins = o.default_seed_time_mins;
            x.move_completed_to = o.move_completed_to;
            x.blocklist_count = if o.blocklist.is_some() { 312_406 } else { 0 };
            x.blocklist = o.blocklist;
            x.intake_proxy = o.intake_proxy;
            s.resolve_shares();
            s.emit();
            Ok(())
        })
    }

    fn set_categories(&self, categories: Vec<Category>) -> Call<()> {
        self.restore_categories(categories, Vec::new())
    }

    fn rename_category(&self, from: &str, to: &str) -> Call<()> {
        use bolttorrent_core::adding::rename_in;
        self.now(|s| {
            for c in &mut s.settings.categories {
                rename_in(&mut c.name, from, to);
            }
            for w in &mut s.settings.adding.watch {
                if let Some(c) = &mut w.category {
                    rename_in(c, from, to);
                }
            }
            for t in &mut s.torrents {
                if let Some(c) = &mut t.t.category {
                    rename_in(c, from, to);
                }
            }
            s.emit();
            Ok(())
        })
    }

    fn restore_categories(&self, categories: Vec<Category>, filed: Vec<Filed>) -> Call<()> {
        self.now(|s| {
            for t in &mut s.torrents {
                if let Some(f) = filed.iter().find(|f| f.info_hash == t.t.info_hash)
                    && t.t.category.as_ref().is_none_or(|c| *c == f.category)
                {
                    t.t.category = Some(f.category.clone());
                    t.t.auto_tmm |= f.auto_tmm;
                }
                if t.t.category.as_ref().is_some_and(|c| !categories.iter().any(|x| x.name == *c)) {
                    t.t.category = None;
                }
            }
            s.settings.categories = categories;
            // Their limits may come from a category that changed.
            let settings = s.settings.clone();
            for t in &mut s.torrents {
                limits::resolve(&mut t.t, &settings);
            }
            s.emit();
            Ok(())
        })
    }

    fn ban_peer(&self, addr: &str) -> Call<()> {
        self.now(|s| {
            // A range or CIDR as the engine keeps it; a peer's address as before.
            let ip = match BanRule::parse(addr) {
                Ok(rule @ BanRule::Range(..)) => rule.to_text(),
                _ => ip_of(addr),
            };
            if !s.settings.banned.contains(&ip) {
                s.settings.banned.push(ip);
            }
            s.emit();
            Ok(())
        })
    }

    fn set_encryption(&self, kind: Kind, mode: Encryption) -> Call<()> {
        self.now(|s| {
            match kind {
                Kind::Air => s.settings.air_encryption = mode,
                Kind::Intake => s.settings.intake_encryption = mode,
            }
            let word = match mode {
                Encryption::Prefer => "prefer",
                Encryption::Require => "require",
                Encryption::Allow => "allow",
                Encryption::Off => "off",
            };
            let tab = if kind == Kind::Air { "Air" } else { "Download" };
            s.add_log(
                LogLevel::Info,
                "bolttorrent_core::engine",
                format!("{tab} session restarted: encryption {word}"),
            );
            s.emit();
            Ok(())
        })
    }

    fn set_super_seeding(&self, hash: &str, on: bool) -> Call<()> {
        self.now(|s| {
            let t = s.find(hash)?;
            if !(t.t.kind == Kind::Air || t.t.finished) {
                bail!("Super seeding is for torrents you have complete");
            }
            t.t.super_seeding = on;
            s.emit();
            Ok(())
        })
    }

    fn set_ports(&self, air: Option<u16>, intake: Option<u16>) -> Call<()> {
        self.now(|s| {
            if [air, intake].into_iter().flatten().any(|p| p < 1024) {
                bail!("A port is a number from 1024 to 65535");
            }
            let mut pick = || 49152 + s.r.below(16000.0) as u16;
            let air = air.unwrap_or_else(&mut pick);
            let intake = intake.unwrap_or_else(&mut pick);
            if s.settings.air_port != Some(air) {
                s.settings.air_port_lost = None;
            }
            if s.settings.intake_port != Some(intake) {
                s.settings.intake_port_lost = None;
            }
            s.settings.air_port = Some(air);
            s.settings.intake_port = Some(intake);
            if let Link::Up { listen_port, .. } = &mut s.link {
                *listen_port = Some(air);
            }
            s.intake_link = IntakeLink::Up {
                listen_port: Some(intake),
            };
            s.emit();
            Ok(())
        })
    }

    fn adapters(&self) -> Call<Vec<AdapterInfo>> {
        self.now(|s| {
            let air = s.link.adapter().to_owned();
            // While Air waits for it, the computer has no such adapter.
            let there = s.link.is_up() || air != DEMO_ADAPTER;
            Ok(demo_adapters()
                .into_iter()
                .filter(|a| there || a.name != DEMO_ADAPTER)
                .map(|a| AdapterInfo {
                    air: a.name == air,
                    ..a
                })
                .collect())
        })
    }

    fn allow_air_vpn(&self, vpn: crate::api::KnownVpn) -> Call<()> {
        self.now(|s| {
            s.air_question = None;
            s.link = Link::Up {
                address: vpn.says(),
                adapter: vpn.name,
                listen_port: s.settings.air_port,
            };
            s.emit();
            Ok(())
        })
    }

    fn set_air_adapter(&self, name: Option<String>) -> Call<()> {
        self.now(|s| {
            let wanted = name.clone().unwrap_or_else(|| DEMO_ADAPTER.into());
            if s.settings.intake_adapter.as_ref() == Some(&wanted) {
                bail!("Downloads use this adapter: choose another one for them first");
            }
            s.settings.air_adapter = name;
            let found = demo_adapters().into_iter().find(|a| a.name == wanted);
            s.link = match found.and_then(|a| a.ipv4) {
                Some(address) => Link::Up {
                    adapter: wanted,
                    address,
                    listen_port: s.settings.air_port,
                },
                None => Link::Waiting {
                    reason: format!("Adapter \"{wanted}\" is down"),
                    adapter: wanted,
                },
            };
            s.emit();
            Ok(())
        })
    }

    fn qb_look(&self) -> Call<QbLook> {
        self.now(|s| {
            Ok(QbLook {
                total: DEMO_QB,
                fresh: if s.qb_imported { 0 } else { DEMO_QB },
                ..QbLook::default()
            })
        })
    }

    fn qb_progress(&self) -> Option<(usize, usize)> {
        self.state.lock().qb_at.map(|i| (i, DEMO_QB))
    }

    fn qb_import(&self, _stopped: bool) -> Call<QbImported> {
        self.state.lock().qb_at = Some(DEMO_QB / 3);
        self.later(900, |s| {
            s.qb_at = None;
            s.qb_imported = true;
            // Two downloads of the list stand for the ones that came without their files: one
            // has a folder beside that holds them all (renamed by hand), one has none.
            let lost = ["Kdenlive", "Freesound"]
                .iter()
                .filter_map(|name| s.torrents.iter().find(|t| t.t.name.starts_with(name)))
                .enumerate()
                .map(|(i, t)| QbLost {
                    info_hash: t.t.info_hash.clone(),
                    name: t.t.name.clone(),
                    folder: t.t.folder.clone().into(),
                    beside: (i == 0).then(|| format!("{}{DEMO_RENAMED}", t.t.folder).into()),
                })
                .collect();
            Ok(QbImported {
                added: DEMO_QB - 1,
                lost,
                failed: vec![("Old show".into(), "No file of it is chosen in qBittorrent".into())],
                ..QbImported::default()
            })
        })
    }

    fn backup_export(&self, to: PathBuf, parts: BackupParts, secrets: bool) -> Call<BackupMade> {
        #[cfg(test)]
        self.state.lock().settings_file.push(format!(
            "export {parts:?} secrets={secrets} to {}",
            to.file_name().unwrap_or_default().display()
        ));
        self.later(400, move |s| Ok(settings_file::made(s.torrents.len(), to, &parts, secrets)))
    }

    fn backup_look(&self, file: PathBuf, folders: Vec<(String, PathBuf)>) -> Call<BackupLook> {
        #[cfg(test)]
        self.state.lock().settings_file.push(format!("look {folders:?}"));
        self.later(150, move |_| settings_file::look(file, &folders))
    }

    fn backup_import(&self, _: PathBuf, _: String, take: BackupTake) -> Call<BackupDone> {
        #[cfg(test)]
        self.state.lock().settings_file.push(format!(
            "import {:?} secrets={} folders={}",
            take.parts,
            take.secrets,
            take.folders.len()
        ));
        self.later(700, move |_| Ok(settings_file::done(&take)))
    }

    fn set_intake_adapter(&self, name: Option<String>) -> Call<()> {
        self.now(|s| {
            if name.as_deref() == Some("TorrentVPN") {
                bail!("Downloads cannot use Air's adapter");
            }
            let on = name.clone().unwrap_or_else(|| "Windows routing".into());
            s.settings.intake_adapter = name;
            s.add_log(
                LogLevel::Info,
                "bolttorrent_core::engine",
                format!("Download session restarted on {on}"),
            );
            s.emit();
            Ok(())
        })
    }

    fn unban_peer(&self, ip: &str) -> Call<()> {
        self.now(|s| {
            s.settings.banned.retain(|x| x != ip);
            s.emit();
            Ok(())
        })
    }

    fn rss_feeds(&self) -> Call<Vec<RssFeed>> {
        self.now(|s| {
            s.fill_rss();
            Ok(s.feeds.clone())
        })
    }

    fn rss_add_feed(&self, url: String, name: Option<String>) -> Call<String> {
        self.now(|s| {
            let l = url.to_lowercase();
            if !(l.starts_with("http://") || l.starts_with("https://")) {
                bail!("A feed address starts with http:// or https://");
            }
            let id = (1u64..)
                .map(|n| format!("f{n}"))
                .find(|id| !s.feeds.iter().any(|f| f.id == *id))
                .unwrap();
            for f in s.rules.iter_mut().flat_map(|r| &mut r.feeds) {
                if *f == url {
                    f.clone_from(&id);
                }
            }
            let name = name
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| host_of(&url));
            s.feeds.push(RssFeed {
                id: id.clone(),
                url,
                name,
                enabled: true,
                last_unix: Some(s.now),
                error: None,
                items: 0,
                folder: String::new(),
                unread: 0,
                fails: 0,
            });
            if let Some((_, items)) = s.looked.take_if(|(u, _)| s.feeds.last().is_some_and(|f| f.url == *u)) {
                s.fill_rss();
                let own = items.into_iter().map(|x| RssItem { id: format!("{id}-{}", x.id), feed_id: id.clone(), ..x });
                s.rss_list.extend(own);
                s.count_rss();
            }
            s.rss_changed();
            Ok(id)
        })
    }

    fn rss_look(&self, url: String) -> Call<Vec<RssItem>> {
        self.later(900, move |s| {
            if url.contains("unanswered") {
                bail!("the indexer did not answer in time");
            }
            let items = s.search_as_feed(&url);
            s.looked = Some((url, items.clone()));
            Ok(items)
        })
    }

    fn rss_remove_feed(&self, id: &str) -> Call<()> {
        self.now(|s| {
            if let Some(removed) = s.feeds.iter().find(|f| f.id == id) {
                for f in s.rules.iter_mut().flat_map(|r| &mut r.feeds) {
                    if *f == id {
                        f.clone_from(&removed.url);
                    }
                }
            }
            s.feeds.retain(|x| x.id != id);
            s.rss_list.retain(|x| x.feed_id != id);
            s.rss_changed();
            Ok(())
        })
    }

    fn rss_set_feed(&self, id: &str, name: String, enabled: bool) -> Call<()> {
        self.now(|s| {
            if let Some(f) = s.feeds.iter_mut().find(|x| x.id == id) {
                f.name = name;
                f.enabled = enabled;
            }
            s.rss_changed();
            Ok(())
        })
    }

    fn rss_set_feed_url(&self, id: &str, url: String) -> Call<()> {
        self.now(|s| {
            if let Some(f) = s.feeds.iter_mut().find(|x| x.id == id) {
                f.url = url;
                f.error = None;
                f.fails = 0;
            }
            s.rss_changed();
            Ok(())
        })
    }

    fn rss_refresh(&self, _id: Option<String>) -> Call<()> {
        self.later(700, |s| {
            let now = s.now;
            for f in &mut s.feeds {
                f.last_unix = Some(now);
            }
            s.rss_changed();
            Ok(())
        })
    }

    fn rss_items(&self, feed_id: Option<String>) -> Call<Vec<RssItem>> {
        self.now(|s| {
            s.fill_rss();
            let mut items: Vec<RssItem> = s
                .rss_list
                .iter()
                .filter(|x| feed_id.as_ref().is_none_or(|f| &x.feed_id == f))
                .cloned()
                .collect();
            items.sort_by_key(|x| std::cmp::Reverse(x.pub_unix.unwrap_or(0)));
            Ok(items)
        })
    }

    fn rss_rules(&self) -> Call<Vec<RssRule>> {
        self.now(|s| Ok(s.rules.clone()))
    }

    fn rss_set_rules(&self, rules: Vec<RssRule>) -> Call<()> {
        self.now(|s| {
            s.rules = rules;
            Ok(())
        })
    }

    fn rss_test_rule(&self, rule: RssRule) -> Call<Vec<String>> {
        self.now(|s| s.rss_test_rule(&rule))
    }

    fn indexers(&self) -> Call<Vec<Indexer>> {
        self.now(|s| Ok(s.idx.clone()))
    }

    fn set_indexers(&self, indexers: Vec<Indexer>) -> Call<()> {
        self.now(|s| {
            s.idx = indexers;
            Ok(())
        })
    }

    fn associations(&self) -> Call<Associations> {
        self.now(|s| Ok(s.assoc))
    }

    fn set_associations(&self, a: Associations) -> Call<()> {
        self.now(|s| {
            s.assoc = a;
            Ok(())
        })
    }

    fn achievements(&self) -> Call<Vec<AwardState>> {
        self.now(|s| Ok(s.achievements()))
    }

    fn achievements_seen(&self, _awards: Vec<Award>) -> Call<()> {
        ready(Ok(()))
    }

    fn achievements_opened(&self) -> Call<()> {
        ready(Ok(()))
    }

    fn toggle_adapter(&self) {
        self.state.lock().toggle_adapter();
    }

    fn piece_availability(&self, hash: &str) -> Call<Vec<u32>> {
        self.now(|s| {
            let t = s.find(hash)?;
            Ok(demo_piece_availability(&t.t, t.pieces))
        })
    }

    fn web_seeds(&self, hash: &str) -> Call<Vec<HttpSource>> {
        self.now(|s| Ok(qb::demo_web_seeds(&s.find(hash)?.t)))
    }

    fn set_web_seeds(&self, hash: &str, urls: Vec<HttpSource>) -> Call<()> {
        self.now(|s| {
            anyhow::ensure!(
                s.find(hash)?.t.kind == Kind::Intake,
                "Air does not use web seeds: they would go around the adapter"
            );
            let (web, http) = bolttorrent_core::web_seeds::clean_sources(urls)?;
            let n = (web.len() + http.len()) as u32;
            qb::demo_set_web_seeds(hash, bolttorrent_core::web_seeds::join(&web, &http));
            if let Ok(t) = s.find(hash) {
                t.t.web_seeds = n;
            }
            Ok(())
        })
    }

    fn net_extras(&self) -> Call<NetExtrasView> {
        ready(Ok(self.net.lock().clone()))
    }

    fn set_net_extras(&self, settings: NetExtras) -> Call<()> {
        let net = self.net.clone();
        let mut settings = settings;
        settings.add_trackers_url = settings.add_trackers_url.trim().to_owned();
        settings.announce_ip = settings.announce_ip.trim().to_owned();
        let checked = settings.validate();
        ready(checked.map(|()| {
            let mut view = net.lock();
            view.status = demo_net_status(&settings, view.status.clone());
            view.settings = settings;
        }))
    }

    fn i2p(&self) -> Call<I2pView> {
        ready(Ok(i2p::view()))
    }

    fn set_i2p(&self, settings: I2pSettings) -> Call<()> {
        ready(i2p::set(settings))
    }

    fn set_sequential(&self, hash: &str, on: bool) -> Call<()> {
        self.now(|s| {
            let t = s.find(hash)?;
            if t.t.kind == Kind::Air {
                bail!("Air only seeds, it has no pieces to download");
            }
            t.t.sequential = on;
            s.emit();
            Ok(())
        })
    }

    fn set_first_last_pieces(&self, hash: &str, on: bool) -> Call<()> {
        self.now(|s| {
            let t = s.find(hash)?;
            if t.t.kind == Kind::Air {
                bail!("Air only seeds, it has no pieces to download");
            }
            t.t.first_last_pieces = on;
            s.emit();
            Ok(())
        })
    }

    fn set_adding(&self, adding: AddingSettings) -> Call<()> {
        self.now(|s| {
            let save_path = s.settings.adding.save_path.clone();
            s.settings.adding = AddingSettings {
                save_path,
                ..adding
            };
            s.emit();
            Ok(())
        })
    }

    fn set_auto_tmm(&self, hash: &str, on: bool) -> Call<()> {
        self.now(|s| {
            let cats = s.settings.categories.clone();
            let t = s.find(hash)?;
            if t.t.kind == Kind::Air {
                bail!("Automatic management is for downloads. Air seeds your files where they are");
            }
            t.t.auto_tmm = on;
            if on
                && let Some(folder) =
                    t.t.category
                        .as_ref()
                        .and_then(|c| cats.iter().find(|x| &x.name == c))
                        .and_then(|c| c.folder.clone())
            {
                let own = t.t.root.clone().unwrap_or_else(|| t.t.original_name.clone());
                t.t.folder = format!("{folder}\\{own}");
            }
            s.emit();
            Ok(())
        })
    }

    fn webui(&self) -> Call<WebUiView> {
        ready(Ok(self.web.lock().clone()))
    }

    fn set_webui(&self, settings: WebUiSettings, password: Option<String>) -> Call<()> {
        let settings = settings.normalized();
        let checked = settings.validate().and_then(|()| match &password {
            Some(p) if p.chars().count() < 6 => {
                bail!("The password must be at least 6 characters long")
            }
            _ => Ok(()),
        });
        let web = self.web.clone();
        ready(checked.map(|()| {
            let mut v = web.lock();
            let has_password = v.has_password || password.is_some();
            let has_dyndns_password = v.has_dyndns_password || !settings.dyndns_password.is_empty();
            let mut status = v.status.clone();
            status.listening = if settings.enabled {
                vec![std::net::SocketAddr::from(([0, 0, 0, 0], settings.port))]
            } else {
                Vec::new()
            };
            *v = WebUiView::new(settings, status, v.addresses.clone());
            v.has_password = has_password;
            v.has_dyndns_password = has_dyndns_password;
        }))
    }

    fn alerts(&self) -> Call<Alerts> {
        self.now(|s| Ok(s.alerts.clone()))
    }

    fn set_alerts(&self, alerts: Alerts, password: Option<String>) -> Call<()> {
        self.now(move |s| {
            let keep = s.alerts.mail.password.clone();
            s.alerts = alerts;
            s.alerts.mail.password = match password {
                Some(p) if p.is_empty() => None,
                Some(_) => Some(String::new()),
                None => keep,
            };
            Ok(())
        })
    }

    fn send_test_mail(&self, mail: Mail, _password: Option<String>) -> Call<String> {
        self.later(900, move |_| {
            if mail.server.trim().is_empty() {
                bail!("Write the SMTP server, for example smtp.gmail.com");
            }
            Ok(mail
                .to
                .split([',', ';'])
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(", "))
        })
    }

    fn rss_options(&self) -> Call<RssOptions> {
        self.now(|s| Ok(s.rss_options.clone()))
    }

    fn set_rss_options(&self, options: RssOptions) -> Call<()> {
        self.now(move |s| {
            bolttorrent_services::validate_smart_filters(&options.smart_filters)?;
            s.rss_options = options;
            Ok(())
        })
    }

    fn rss_folders(&self) -> Call<Vec<String>> {
        self.now(|s| Ok(s.rss_folders.clone()))
    }

    fn rss_feed_op(&self, op: FeedOp) -> Call<()> {
        self.now(move |s| {
            s.fill_rss();
            demo_feed_op(s, op)?;
            s.count_rss();
            s.rss_changed();
            Ok(())
        })
    }

    fn rss_rules_to_qb(&self, rules: Vec<RssRule>) -> Call<String> {
        self.now(move |s| {
            let feeds: Vec<(String, String)> = s
                .feeds
                .iter()
                .map(|f| (f.id.clone(), f.url.clone()))
                .collect();
            bolttorrent_services::rules_to_qb(&rules, &feeds)
        })
    }

    fn rss_rules_from_qb(&self, json: String) -> Call<Vec<RssRule>> {
        self.now(move |s| {
            let feeds: Vec<(String, String)> = s
                .feeds
                .iter()
                .map(|f| (f.id.clone(), f.url.clone()))
                .collect();
            bolttorrent_services::rules_from_qb(&json, &feeds)
        })
    }

    fn search_plugins(&self, _fresh_python: bool) -> Call<PluginsView> {
        ready(Ok(self.plugins.lock().view()))
    }

    fn set_plugin_settings(&self, s: PluginSettings) -> Call<()> {
        self.plugins.lock().settings = s;
        ready(Ok(()))
    }

    fn set_plugin_enabled(&self, id: &str, on: bool) -> Call<()> {
        ready(self.plugins.lock().set_enabled(id, on))
    }

    fn install_plugin(&self, source: String) -> Call<SearchPlugin> {
        let plugins = self.plugins.clone();
        Box::pin(async move {
            Delay::new(Duration::from_millis(600)).await;
            plugins.lock().install(&source)
        })
    }

    fn uninstall_plugin(&self, id: &str) -> Call<()> {
        ready(self.plugins.lock().uninstall(id))
    }

    fn update_plugins(&self) -> Call<Vec<PluginUpdated>> {
        let plugins = self.plugins.clone();
        Box::pin(async move {
            Delay::new(Duration::from_millis(900)).await;
            Ok(plugins.lock().update())
        })
    }

    fn find_start(&self, query: String, category: String) -> Call<u64> {
        // Torznab has no pictures: nobody there is asked for them.
        let known = category == "all" || bolttorrent_services::plugins::meta::torznab_category(&category).is_some();
        let more = if known { self.state.lock().search(&query) } else { Vec::new() };
        ready(Ok(self.plugins.lock().start(&query, &category, more)))
    }

    fn plugin_search_poll(&self, job: u64, from: usize) -> Call<PluginSearchPage> {
        ready(self.plugins.lock().poll(job, from))
    }

    fn plugin_search_stop(&self, job: u64) -> Call<()> {
        self.plugins.lock().stop(job);
        ready(Ok(()))
    }

    fn plugin_download(&self, plugin: &str, url: &str) -> Call<String> {
        let r = self.plugins.lock().download(plugin, url);
        Box::pin(async move {
            Delay::new(Duration::from_millis(500)).await;
            r
        })
    }

    fn search_session(&self) -> Call<SearchSession> {
        ready(Ok(self.plugins.lock().session.clone()))
    }

    fn set_search_session(&self, s: SearchSession) -> Call<()> {
        self.plugins.lock().session = s;
        ready(Ok(()))
    }

    fn rename_path(&self, hash: &str, from: Vec<String>, new_name: String) -> Call<()> {
        self.now(|s| {
            bolttorrent_core::disk::validate_file_name(&new_name)?;
            let t = s.find(hash)?;
            if t.t.kind == Kind::Air {
                bail!(
                    "Files seeded in Air are never renamed. Air seeds your originals as they are"
                );
            }
            let depth = from.len();
            if depth == 0 {
                bail!("Choose a file or a folder to rename");
            }
            let is_file = t.files.iter().any(|f| f.path == from);
            let mut paths: Vec<Vec<String>> = t.files.iter().map(|f| f.path.clone()).collect();
            let mut moved = 0;
            for p in &mut paths {
                let hit = if is_file {
                    *p == from
                } else {
                    p.len() > depth && p[..depth] == from[..]
                };
                if hit {
                    p[depth - 1] = new_name.clone();
                    moved += 1;
                }
            }
            if moved == 0 {
                bail!("No such file or folder in the torrent");
            }
            let mut seen = HashSet::new();
            for p in &paths {
                if !seen.insert(p.join("\\").to_lowercase()) {
                    bail!("The torrent already has a file named \"{}\"", p.join("\\"));
                }
            }
            for (f, p) in t.files.iter_mut().zip(paths) {
                f.path = p;
            }
            s.emit();
            Ok(())
        })
    }

    fn set_disk_options(
        &self,
        preallocate: bool,
        incomplete_folder: Option<String>,
        incomplete_ext: bool,
        move_completed_files: bool,
    ) -> Call<()> {
        self.now(|s| {
            s.settings.preallocate = preallocate;
            s.settings.incomplete_folder = incomplete_folder
                .map(|f| f.trim().to_owned())
                .filter(|f| !f.is_empty());
            s.settings.incomplete_ext = incomplete_ext;
            s.settings.move_completed_files = move_completed_files;
            s.emit();
            Ok(())
        })
    }

    fn set_incomplete_suffix(&self, suffix: String) -> Call<()> {
        self.now(|s| {
            let suffix = suffix.trim().to_owned();
            bolttorrent_core::disk::validate_incomplete_suffix(&suffix)?;
            s.settings.incomplete_suffix = suffix;
            s.emit();
            Ok(())
        })
    }

    fn set_parts_folder(&self, folder: Option<String>) -> Call<()> {
        self.now(|s| {
            s.settings.parts_folder =
                folder.map(|f| f.trim().to_owned()).filter(|f| !f.is_empty());
            s.parts_gone = None;
            s.emit();
            Ok(())
        })
    }

    fn would_remove(&self, limits: ShareTry) -> Call<Vec<(String, bool)>> {
        self.demo_would_remove(limits)
    }

    fn would_remove_these(&self, limits: Vec<TorrentTry>) -> Call<Vec<(String, bool)>> {
        self.demo_would_remove_these(limits)
    }

    fn keep_at_limit(&self, hashes: Vec<String>) -> Call<()> {
        self.now(|s| {
            for t in s.torrents.iter_mut().filter(|t| hashes.contains(&t.t.info_hash)) {
                t.t.share.action = Some(ShareAction::Stop);
            }
            s.resolve_shares();
            s.emit();
            Ok(())
        })
    }

    fn set_share_settings(&self, share: ShareSettings) -> Call<()> {
        self.demo_share_settings(share)
    }

    fn set_peer_rules(&self, rules: PeerRules) -> Call<()> {
        self.demo_peer_rules(rules)
    }

    fn set_alt_limits(&self, up_kib: Option<u32>, down_kib: Option<u32>) -> Call<()> {
        self.demo_alt_limits(up_kib, down_kib)
    }

    fn set_share_limits(&self, hash: &str, limits: SeedLimits) -> Call<()> {
        self.demo_share_limits(hash, limits)
    }

    fn pause_session(&self, kind: Option<Kind>, paused: bool) -> Call<usize> {
        self.demo_pause_session(kind, paused)
    }

    fn session_paused(&self, kind: Option<Kind>) -> bool {
        self.demo_session_paused(kind)
    }

    #[cfg(test)]
    fn moves_running(&self) -> bool {
        MOVES_RUNNING.get()
    }

    fn set_engine_behaviour(&self, behaviour: EngineBehaviour) -> Call<()> {
        self.demo_engine_behaviour(behaviour)
    }
}
