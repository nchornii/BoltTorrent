//! The GPUI window's adapter to the shared BoltTorrent services.
//!
//! In `live/convert.rs`: the types of the engine and the services as the window has them.

mod convert;
#[cfg(test)]
mod tests;

use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
};

use bolttorrent_core as core;
use bolttorrent_services::{self as service, ServiceEvent, Services};
use tokio::{runtime::Handle, sync::broadcast::error::RecvError};

use super::*;
use crate::tray::WindowAction;

use convert::{KeptRecords, core_categories, indices, log_line, snapshot};

pub struct LiveBackend {
    services: Services,
    rt: Handle,
    events: async_channel::Receiver<BackendEvent>,
    remote: Arc<remote::LiveRemote>,
}

impl LiveBackend {
    pub fn new(
        services: Services,
        rt: Handle,
        window: async_channel::Sender<WindowAction>,
    ) -> Arc<Self> {
        let (tx, events) = async_channel::unbounded();
        let source = services.subscribe();
        let live = services.clone();
        let mut kept = KeptRecords::default();
        rt.spawn(relay(source, tx, window, move |s| snapshot(&live, s, &mut kept)));
        Arc::new(Self {
            remote: remote::LiveRemote::new(services.clone(), rt.clone()),
            services,
            rt,
            events,
        })
    }

    fn call<T, F>(&self, f: impl FnOnce(Services) -> F + Send + 'static) -> Call<T>
    where
        T: Send + 'static,
        F: Future<Output = anyhow::Result<T>> + Send + 'static,
    {
        let services = self.services.clone();
        let task = core::task::run_on(&self.rt, Box::pin(async move { f(services).await }));
        Box::pin(async move { task.await? })
    }
}

/// Passes the services' events on to the window, for as long as either of them lives.
async fn relay(
    mut source: tokio::sync::broadcast::Receiver<ServiceEvent>,
    tx: async_channel::Sender<BackendEvent>,
    window: async_channel::Sender<WindowAction>,
    mut snapshot_of: impl FnMut(&core::Snapshot) -> Snapshot,
) {
    loop {
        let event = tokio::select! {
            _ = tx.closed() => break,
            event = source.recv() => event,
        };
        let update = match event {
            Ok(ServiceEvent::Snapshot(s)) => {
                BackendEvent::Snapshot(Arc::new(snapshot_of(&s)))
            }
            Ok(ServiceEvent::Log(lines)) => {
                BackendEvent::Log(lines.into_iter().map(log_line).collect())
            }
            Ok(ServiceEvent::RssChanged) => BackendEvent::RssChanged,
            Ok(ServiceEvent::AfterDone { action, seconds }) => BackendEvent::AfterDone {
                action: action.into(),
                seconds,
            },
            Ok(ServiceEvent::AfterDoneCancelled) => BackendEvent::AfterDoneCancelled,
            Ok(ServiceEvent::AfterDoneOver) => BackendEvent::AfterDoneOver,
            Ok(ServiceEvent::OpenItems(items)) => BackendEvent::Opened(items),
            Ok(ServiceEvent::DiskGuardPaused { volume }) => {
                BackendEvent::DiskGuardPaused(volume)
            }
            Ok(ServiceEvent::ShowRequested) => {
                let _ = window.try_send(WindowAction::Show);
                continue;
            }
            Ok(ServiceEvent::AppSettingsChanged) => {
                let _ = window.try_send(WindowAction::SettingsChanged);
                continue;
            }
            Ok(ServiceEvent::SettingsImported) => {
                let _ = window.try_send(WindowAction::SettingsImported);
                continue;
            }
            Ok(ServiceEvent::ExitRequested) => {
                let _ = window.try_send(WindowAction::Exit);
                continue;
            }
            Ok(ServiceEvent::Achievements(list)) => BackendEvent::Achievements(list),
            Ok(ServiceEvent::Update(v)) => BackendEvent::Update(v),
            Err(RecvError::Lagged(n)) => {
                tracing::warn!("The window missed {n} service events");
                continue;
            }
            Err(RecvError::Closed) => break,
        };
        if tx.try_send(update).is_err() {
            break;
        }
    }
}

impl Backend for LiveBackend {
    fn is_demo(&self) -> bool {
        false
    }

    fn set_watched(&self, watched: bool) {
        self.services.set_watched(watched);
    }

    fn remote(&self) -> Arc<dyn RemoteApi> {
        self.remote.clone()
    }

    fn update_view(&self) -> UpdateView {
        self.services.update_view()
    }

    fn check_update(&self) -> Call<()> {
        self.services.check_update();
        ready(Ok(()))
    }

    fn download_update(&self) -> Call<()> {
        self.services.download_update();
        ready(Ok(()))
    }

    fn cancel_update(&self) -> Call<()> {
        self.services.cancel_update();
        ready(Ok(()))
    }

    fn install_update(&self, minimized: bool) -> Call<()> {
        self.call(async move |s| {
            use service::update::Relaunch;
            s.install_update(if minimized { Relaunch::Hidden } else { Relaunch::Shown })
                .await
                .map_err(|f| anyhow::anyhow!(crate::views::settings::updates::fault_words(&f)))
        })
    }

    fn update_picture(&self, p: &Picture) -> Call<PathBuf> {
        let p = p.clone();
        self.call(async move |s| {
            s.update_picture(&p).await.map_err(|f| anyhow::anyhow!("{}: {f:?}", p.file))
        })
    }

    fn move_to_applications(&self) -> Call<()> {
        self.call(async move |s| {
            s.move_to_applications()
                .await
                .map_err(|f| anyhow::anyhow!(crate::views::settings::updates::fault_words(&f)))
        })
    }

    fn busy(&self) -> bool {
        self.services.busy()
    }

    fn events(&self) -> async_channel::Receiver<BackendEvent> {
        self.events.clone()
    }

    fn snapshot(&self) -> Call<Snapshot> {
        self.call(async move |s| Ok(snapshot(&s, &s.snapshot(), &mut KeptRecords::default())))
    }

    fn history(&self, span: ChartSpan) -> Call<History> {
        self.call(async move |s| Ok(s.history(span)))
    }

    fn window(&self, span: ChartSpan, from_unix: u64, to_unix: u64) -> Call<Vec<WindowShare>> {
        self.call(async move |s| Ok(s.window_shares(span, from_unix, to_unix)))
    }

    fn engine_events(&self) -> Call<Journal> {
        self.call(async move |s| {
            let (rev, rows) = s.journal();
            let rows = rows
                .into_iter()
                .map(|(id, e)| EngineEvent { id, ..e.into() })
                .collect();
            Ok((rev, rows))
        })
    }

    fn hide_events(&self, ids: Vec<u64>, hidden: bool) -> Call<u64> {
        self.call(async move |s| s.hide_events(&ids, hidden))
    }

    fn daily(&self) -> Call<DailyHistory> {
        self.call(async move |s| {
            let (days, archive) = s.daily();
            Ok(DailyHistory {
                days: days
                    .into_iter()
                    .map(|(date, d)| DayTotal {
                        date,
                        up: d.up,
                        down: d.down,
                        peak: d.peak.map(|peak| DayPeak {
                            bytes_per_sec: peak.bytes_per_sec,
                            at_unix: peak.at_unix,
                            kind: peak.kind.into(),
                        }),
                        air: d.air,
                        hours: d.hours,
                        peers_max: d.peers_max,
                    })
                    .collect(),
                archive,
                given: GivenBy {
                    days: [1, 7, 30].map(|days| s.given(days)),
                    months: s.months(),
                },
            })
        })
    }

    fn files(&self, hash: &str) -> Call<Vec<FileRow>> {
        let hash = hash.to_owned();
        self.call(async move |s| Ok(s.files(&hash)?.into_iter().map(Into::into).collect()))
    }

    fn haves(&self, hash: &str) -> Call<Haves> {
        let hash = hash.to_owned();
        self.call(async move |s| {
            let (bits, pieces) = s.haves(&hash)?;
            Ok(Haves { bits, pieces })
        })
    }

    fn minutes(&self, hash: &str) -> Call<Vec<u64>> {
        let hash = hash.to_owned();
        self.call(async move |s| Ok(s.minutes(&hash)))
    }

    fn received(&self, hash: &str) -> Call<Received> {
        let hash = hash.to_owned();
        self.call(async move |s| Ok(s.received(&hash)))
    }

    fn upload_days(&self, hash: &str) -> Call<UploadDays> {
        let hash = hash.to_owned();
        self.call(async move |s| Ok(s.upload_days(&hash)))
    }

    fn last_uploads(&self) -> Call<LastUploads> {
        self.call(async move |s| Ok(s.last_uploads()))
    }

    fn preview(&self, source: Source, air_folder: Option<String>, kind: Kind) -> Call<Preview> {
        self.call(async move |s| {
            s.preview_any(source.into(), air_folder.map(PathBuf::from), kind.into())
                .await
                .map(Into::into)
        })
    }

    fn add(&self, req: AddRequest) -> Call<String> {
        self.call(async move |s| {
            s.add_any(core::AddRequest {
                source: req.source.into(),
                kind: req.kind.into(),
                folder: req.folder.into(),
                only_files: req.only_files.map(indices),
                start_paused: req.start_paused,
                ratio_limit: req.ratio_limit,
                opts: req.opts,
            })
            .await
        })
    }

    fn set_paused(&self, hashes: Vec<String>, paused: bool) -> Call<Batch> {
        self.call(async move |s| {
            if paused {
                s.set_paused_many(hashes, true).await
            } else {
                s.resume(hashes).await
            }
        })
    }

    fn seed_past_limits(&self, hashes: Vec<String>) -> Call<Batch> {
        self.call(async move |s| s.seed_past_limits(hashes).await)
    }

    fn pause_all(&self, kind: Option<Kind>, paused: bool) -> Call<Batch> {
        self.call(async move |s| s.pause_all(kind.map(Into::into), paused).await)
    }

    fn recheck(&self, hash: &str) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.recheck(&hash).await)
    }

    fn recheck_many(&self, hashes: Vec<String>) -> Call<Batch> {
        self.call(async move |s| s.recheck_many(hashes).await)
    }

    fn check_first(&self, hashes: Vec<String>) -> Call<()> {
        self.call(async move |s| s.check_first(hashes).await)
    }

    fn completion_report(&self, hashes: Vec<String>) -> Call<Vec<CompleteReport>> {
        self.call(async move |s| s.completion_report(hashes).await)
    }

    fn mark_complete(&self, hashes: Vec<String>) -> Call<Batch> {
        self.call(async move |s| s.mark_complete(hashes).await)
    }

    fn remove_many(&self, hashes: Vec<String>, delete_files: bool) -> Call<Batch> {
        self.call(async move |s| s.remove_many(hashes, delete_files).await)
    }

    fn files_in_use(&self, hashes: Vec<String>) -> Call<Vec<InUse>> {
        self.call(async move |s| s.files_in_use(hashes).await)
    }

    fn bring_back(&self, hashes: Vec<String>) -> Call<Batch> {
        self.call(async move |s| s.bring_back(hashes).await)
    }

    fn set_files(&self, hash: &str, files: Vec<u32>) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_files(&hash, indices(files)).await)
    }

    fn move_in_queue(&self, hash: &str, pos: u32) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.move_in_queue(&hash, pos as usize).await)
    }

    fn set_ratio(&self, hash: &str, ratio: Option<f32>) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_ratio(&hash, ratio).await)
    }

    fn set_speed_mode(&self, mode: SpeedMode) -> Call<()> {
        self.call(async move |s| s.set_speed_mode(mode.into()).await)
    }

    fn set_max_active(&self, n: u32) -> Call<()> {
        self.call(async move |s| s.set_max_active(n).await)
    }

    fn set_default_ratio(&self, ratio: Option<f32>) -> Call<()> {
        self.call(async move |s| s.set_default_ratio(ratio).await)
    }

    fn peers(&self, hash: &str) -> Call<Vec<PeerDetail>> {
        let hash = hash.to_owned();
        self.call(async move |s| Ok(s.peers(&hash)?.into_iter().map(Into::into).collect()))
    }

    fn session_stats(&self) -> Call<SessionStats> {
        self.call(async move |s| Ok(s.session_stats().into()))
    }

    fn set_limits(&self, upload_kib: Option<u32>, download_kib: Option<u32>) -> Call<()> {
        self.call(async move |s| s.set_limits(upload_kib, download_kib).await)
    }

    fn set_normal_limits(&self, upload_kib: Option<u32>, download_kib: Option<u32>) -> Call<()> {
        self.call(async move |s| s.set_normal_limits(upload_kib, download_kib).await)
    }

    fn set_network(&self, kind: Kind, net: NetworkSettings) -> Call<()> {
        self.call(async move |s| {
            s.set_network(kind.into(), net.dht, net.utp, net.lsd, net.upnp)
                .await
        })
    }

    fn add_peers(&self, hash: &str, peers: Vec<String>) -> Call<u32> {
        let hash = hash.to_owned();
        self.call(async move |s| Ok(s.add_peers(&hash, peers).await?.try_into()?))
    }

    fn save_torrent(&self, hash: &str, to: String) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| {
            let export = s.save_torrent(&hash)?;
            tokio::task::spawn_blocking(move || export.write_to(Path::new(&to))).await?
        })
    }

    fn save_cached_torrent(&self, info_hash: &str, to: String) -> Call<()> {
        let hash = info_hash.to_owned();
        self.call(async move |s| {
            let export = s.save_cached_torrent(&hash)?;
            tokio::task::spawn_blocking(move || export.write_to(Path::new(&to))).await?
        })
    }

    fn create_torrent(&self, req: CreateRequest) -> Call<Created> {
        self.call(async move |s| {
            let piece_length = req.piece_length.map(u32::try_from).transpose()?;
            s.create_torrent(core::CreateRequest {
                path: req.path.into(),
                name: req.name,
                trackers: req.trackers,
                private: req.private,
                piece_length,
                comment: req.comment,
                output: req.output.into(),
                seed: req.seed.map(Into::into),
                format: match req.format {
                    TorrentFormat::V1 => core::TorrentFormat::V1,
                    TorrentFormat::V2 => core::TorrentFormat::V2,
                    TorrentFormat::Hybrid => core::TorrentFormat::Hybrid,
                },
                tracker_tiers: req.tracker_tiers,
                web_seeds: req.web_seeds,
                source: req.source,
                ignore_dotfiles: req.ignore_dotfiles,
                align_files_from: req.align_files_from,
            })
            .await
            .map(Into::into)
        })
    }

    fn create_progress(&self) -> Call<Option<(u64, u64)>> {
        self.call(async move |s| Ok(s.create_progress()))
    }

    fn cancel_create(&self) -> Call<()> {
        self.call(async move |s| {
            s.cancel_create();
            Ok(())
        })
    }

    fn open_in_player(&self, hash: &str, file_index: Option<u32>) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| {
            s.open_in_player(&hash, file_index.map(|i| i as usize))
                .await
        })
    }

    fn logs(&self) -> Call<Vec<LogLine>> {
        self.call(async move |s| Ok(s.logs().into_iter().map(log_line).collect()))
    }

    fn damaged_settings(&self) -> Option<String> {
        let copy = self.services.damaged_settings()?;
        Some(copy.display().to_string())
    }

    fn app_settings(&self) -> Call<AppSettings> {
        self.call(async move |s| Ok(s.app_settings().into()))
    }

    fn set_app_settings(&self, s: AppSettings) -> Call<()> {
        self.call(async move |services| services.set_app_settings(s.into()).await)
    }

    fn edit_app_settings(&self, base: AppSettings, next: AppSettings) -> Call<()> {
        self.call(async move |s| s.change_app_settings(base.into(), next.into()).await)
    }

    fn program_there(&self, command: &str) -> Call<bool> {
        let command = command.to_owned();
        self.call(async move |s| Ok(s.program_there(command).await))
    }

    fn free_space(&self, path: &str) -> Call<Option<u64>> {
        let path = PathBuf::from(path);
        self.call(async move |s| Ok(s.free_space(path).await))
    }

    fn disk_room(&self, path: &str) -> Call<Option<DiskRoom>> {
        let path = PathBuf::from(path);
        self.call(async move |s| Ok(s.disk_room(path).await))
    }

    fn open_bin(&self) -> Call<()> {
        self.call(async move |s| s.open_bin().await)
    }

    fn look_at_dir(&self, path: &str, probe: bool) -> Call<DirLook> {
        let path = PathBuf::from(path);
        // The drive may take its time: a network one that went away, for seconds.
        self.call(async move |_| {
            Ok(tokio::task::spawn_blocking(move || super::dir_look::look(&path, probe)).await?)
        })
    }

    fn weigh(&self, path: &str) -> Call<(u64, u64)> {
        const MOST: std::time::Duration = std::time::Duration::from_secs(20);
        let path = PathBuf::from(path);
        self.call(async move |_| {
            let sum = tokio::task::spawn_blocking(move || super::dir_look::weigh(&path, MOST));
            sum.await?.ok_or_else(|| anyhow::anyhow!("Too many files to count"))
        })
    }

    fn already_there(
        &self,
        folder: String,
        files: Vec<(u32, Vec<String>)>,
        ending: String,
    ) -> Call<Vec<(u32, u64)>> {
        // The drive may take its time.
        self.call(async move |_| {
            Ok(tokio::task::spawn_blocking(move || super::already_there(&folder, files, &ending)).await?)
        })
    }

    fn reveal(&self, path: &str) -> Call<()> {
        let path = PathBuf::from(path);
        self.call(async move |s| s.reveal(path).await)
    }

    fn cancel_after_done(&self) -> Call<()> {
        self.call(async move |s| {
            s.cancel_after_done();
            Ok(())
        })
    }

    fn set_torrent_limits(
        &self,
        hash: &str,
        up_kib: Option<u32>,
        down_kib: Option<u32>,
        peer_limit: Option<u32>,
    ) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| {
            s.set_torrent_limits(&hash, up_kib, down_kib, peer_limit)
                .await
        })
    }

    fn set_file_priority(&self, hash: &str, files: Vec<u32>, priority: Priority) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| {
            s.set_file_priority(&hash, indices(files), priority.into())
                .await
        })
    }

    fn file_deletion(&self, hash: &str, files: Vec<u32>) -> Call<FileDeletion> {
        let hash = hash.to_owned();
        self.call(async move |s| s.file_deletion(&hash, indices(files)).await)
    }

    fn delete_files(&self, hash: &str, files: Vec<u32>) -> Call<DeletedFiles> {
        let hash = hash.to_owned();
        self.call(async move |s| s.delete_files(&hash, indices(files)).await)
    }

    fn check_files(&self, hash: &str, files: Vec<u32>) -> Call<FilesChecked> {
        let hash = hash.to_owned();
        self.call(async move |s| s.check_files(&hash, indices(files)).await)
    }

    fn stop_file_check(&self, hash: &str) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| {
            s.stop_file_check(&hash);
            Ok(())
        })
    }

    fn cut_extra(&self, hash: &str, files: Vec<u32>) -> Call<CutFiles> {
        let hash = hash.to_owned();
        self.call(async move |s| s.cut_extra(&hash, indices(files)).await)
    }

    fn trackers(&self, hash: &str) -> Call<Vec<TrackerRow>> {
        let hash = hash.to_owned();
        self.call(async move |s| Ok(s.trackers(&hash)?.into_iter().map(Into::into).collect()))
    }

    fn add_trackers(&self, hash: &str, urls: Vec<String>) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.add_trackers(&hash, urls).await)
    }

    fn remove_tracker(&self, hash: &str, id: u64) -> Call<RemovedTracker> {
        let hash = hash.to_owned();
        self.call(async move |s| s.remove_tracker(&hash, id).await)
    }

    fn restore_tracker(&self, hash: &str, tracker: RemovedTracker) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.restore_tracker(&hash, tracker).await)
    }

    fn replace_trackers(&self, hashes: Vec<String>, from: String, to: String) -> Call<TrackerReplace> {
        self.call(async move |s| s.replace_tracker_prefix(Some(hashes), &from, &to).await)
    }

    fn reannounce(&self, hash: &str) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.reannounce(&hash))
    }

    fn search_dht(&self, hash: &str) -> Call<DhtSearch> {
        let hash = hash.to_owned();
        self.call(async move |s| s.search_dht(&hash))
    }

    fn torrent_log(
        &self,
        hash: &str,
        peer: Option<String>,
        after: Option<u64>,
    ) -> Call<Vec<JournalLine>> {
        let filter = core::JournalFilter {
            info_hash: Some(hash.to_owned()),
            peer,
            after,
            ..Default::default()
        };
        self.call(async move |s| s.torrent_log(&filter))
    }

    fn move_storage(&self, hash: &str, folder: String) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.move_storage(&hash, folder.into()).await)
    }

    fn look_at_folder(&self, hash: &str, folder: String) -> Call<FolderLook> {
        let hash = hash.to_owned();
        self.call(async move |s| s.look_at_folder(&hash, folder.into()).await)
    }

    fn use_folder(&self, hash: &str, folder: String) -> Call<FoundFiles> {
        let hash = hash.to_owned();
        self.call(async move |s| s.use_folder(&hash, folder.into()).await)
    }

    fn download_rest(&self, hash: &str) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.download_rest(&hash).await)
    }

    fn download_again(&self, hash: &str) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.download_again(&hash).await)
    }

    fn set_forced(&self, hash: &str, forced: bool) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_forced(&hash, forced).await)
    }

    fn set_torrent_meta(
        &self,
        hash: &str,
        name: Option<String>,
        category: Option<String>,
        tags: Vec<String>,
    ) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_torrent_meta(&hash, name, category, tags).await)
    }

    fn set_torrents_meta(&self, edits: Vec<TorrentMeta>) -> Call<Batch> {
        self.call(async move |s| s.set_torrents_meta(edits).await)
    }

    fn torrent_info(&self, hash: &str) -> Call<TorrentInfo> {
        let hash = hash.to_owned();
        self.call(async move |s| s.torrent_info(&hash).map(Into::into))
    }

    fn friend_link(&self, hash: &str) -> Call<String> {
        let hash = hash.to_owned();
        self.call(async move |s| s.bare_link(&hash))
    }

    fn magnet_link(&self, hash: &str) -> Call<String> {
        let hash = hash.to_owned();
        self.call(async move |s| s.magnet_link(&hash))
    }

    fn set_engine_options(&self, o: EngineOptions) -> Call<()> {
        fn text(s: Option<String>) -> Option<String> {
            s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
        }
        self.call(async move |s| {
            s.set_engine_options(core::EngineOptions {
                peer_limit_global: o.peer_limit_global,
                peer_limit_default: o.peer_limit_default,
                max_active_seeds: o.max_active_seeds,
                default_seed_time_mins: o.default_seed_time_mins,
                move_completed_to: text(o.move_completed_to).map(PathBuf::from),
                blocklist: text(o.blocklist),
                intake_proxy: text(o.intake_proxy),
            })
            .await
        })
    }

    fn set_categories(&self, categories: Vec<Category>) -> Call<()> {
        self.call(async move |s| s.set_categories(core_categories(categories)).await)
    }

    fn rename_category(&self, from: &str, to: &str) -> Call<()> {
        let (from, to) = (from.to_owned(), to.to_owned());
        self.call(async move |s| s.rename_category(&from, &to).await)
    }

    fn restore_categories(&self, categories: Vec<Category>, filed: Vec<Filed>) -> Call<()> {
        self.call(async move |s| s.restore_categories(core_categories(categories), filed).await)
    }

    fn ban_peer(&self, addr: &str) -> Call<()> {
        let addr = addr.to_owned();
        self.call(async move |s| s.ban_peer(&addr).await)
    }

    fn set_encryption(&self, kind: Kind, mode: Encryption) -> Call<()> {
        self.call(async move |s| s.set_encryption(kind.into(), mode.into()).await)
    }

    fn set_super_seeding(&self, hash: &str, on: bool) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_super_seeding(&hash, on).await)
    }

    fn set_ports(&self, air: Option<u16>, intake: Option<u16>) -> Call<()> {
        self.call(async move |s| s.set_ports(air.map(i64::from), intake.map(i64::from)).await)
    }

    fn adapters(&self) -> Call<Vec<AdapterInfo>> {
        self.call(async move |s| Ok(s.adapters()?.into_iter().map(Into::into).collect()))
    }

    fn set_air_adapter(&self, name: Option<String>) -> Call<()> {
        self.call(async move |s| s.set_air_adapter(name).await)
    }

    fn allow_air_vpn(&self, vpn: KnownVpn) -> Call<()> {
        self.call(async move |s| s.allow_air_vpn(vpn).await)
    }

    fn set_intake_adapter(&self, name: Option<String>) -> Call<()> {
        self.call(async move |s| s.set_intake_adapter(name).await)
    }

    fn qb_look(&self) -> Call<QbLook> {
        self.call(async move |s| s.qb_look().await)
    }

    fn qb_progress(&self) -> Option<(usize, usize)> {
        self.services.qb_progress()
    }

    fn qb_import(&self, stopped: bool) -> Call<QbImported> {
        self.call(async move |s| s.qb_import(stopped).await)
    }

    fn backup_export(&self, to: PathBuf, parts: BackupParts, secrets: bool) -> Call<BackupMade> {
        self.call(async move |s| s.backup_export(to, parts, secrets).await)
    }

    fn backup_look(&self, file: PathBuf, folders: Vec<(String, PathBuf)>) -> Call<BackupLook> {
        self.call(async move |s| s.backup_look(BackupSource::File(file), folders).await)
    }

    fn backup_import(
        &self,
        file: PathBuf,
        fingerprint: String,
        take: BackupTake,
    ) -> Call<BackupDone> {
        self.call(async move |s| {
            s.backup_import(BackupSource::File(file), Some(fingerprint), take).await
        })
    }

    fn unban_peer(&self, ip: &str) -> Call<()> {
        let ip = ip.to_owned();
        self.call(async move |s| s.unban_peer(&ip).await)
    }

    fn rss_feeds(&self) -> Call<Vec<RssFeed>> {
        self.call(async move |s| Ok(s.rss_feeds().into_iter().map(Into::into).collect()))
    }

    fn rss_add_feed(&self, url: String, name: Option<String>) -> Call<String> {
        self.call(async move |s| s.rss_add_feed(&url, name))
    }

    fn rss_look(&self, url: String) -> Call<Vec<RssItem>> {
        self.call(async move |s| Ok(s.rss_look(&url).await?.into_iter().map(Into::into).collect()))
    }

    fn rss_remove_feed(&self, id: &str) -> Call<()> {
        let id = id.to_owned();
        self.call(async move |s| s.rss_remove_feed(&id))
    }

    fn rss_set_feed(&self, id: &str, name: String, enabled: bool) -> Call<()> {
        let id = id.to_owned();
        self.call(async move |s| s.rss_set_feed(&id, Some(name), enabled))
    }

    fn rss_set_feed_url(&self, id: &str, url: String) -> Call<()> {
        let id = id.to_owned();
        self.call(async move |s| s.rss_set_feed_url(&id, &url))
    }

    fn rss_refresh(&self, id: Option<String>) -> Call<()> {
        self.call(async move |s| s.rss_refresh(id).await)
    }

    fn rss_items(&self, feed_id: Option<String>) -> Call<Vec<RssItem>> {
        self.call(async move |s| {
            Ok(s.rss_items(feed_id.as_deref())
                .into_iter()
                .map(Into::into)
                .collect())
        })
    }

    fn rss_rules(&self) -> Call<Vec<RssRule>> {
        self.call(async move |s| Ok(s.rss_rules()))
    }

    fn rss_set_rules(&self, rules: Vec<RssRule>) -> Call<()> {
        self.call(async move |s| s.rss_set_rules(rules).map(|_| ()))
    }

    fn rss_test_rule(&self, rule: RssRule) -> Call<Vec<String>> {
        self.call(async move |s| s.rss_test_rule(&rule))
    }

    fn indexers(&self) -> Call<Vec<Indexer>> {
        self.call(async move |s| Ok(s.indexers()))
    }

    fn set_indexers(&self, indexers: Vec<Indexer>) -> Call<()> {
        self.call(async move |s| s.set_indexers(indexers))
    }

    fn associations(&self) -> Call<Associations> {
        self.call(async move |s| s.associations().map(Into::into))
    }

    fn set_associations(&self, a: Associations) -> Call<()> {
        self.call(async move |s| s.set_associations(a.torrent, a.magnet).map(|_| ()))
    }

    fn achievements(&self) -> Call<Vec<AwardState>> {
        self.call(async move |s| Ok(s.achievements()))
    }

    fn achievements_seen(&self, awards: Vec<Award>) -> Call<()> {
        self.call(async move |s| s.achievements_seen(&awards))
    }

    fn achievements_opened(&self) -> Call<()> {
        self.call(async move |s| {
            s.achievements_opened();
            Ok(())
        })
    }

    fn piece_availability(&self, hash: &str) -> Call<Vec<u32>> {
        let hash = hash.to_owned();
        self.call(async move |s| s.piece_availability(&hash))
    }

    fn web_seeds(&self, hash: &str) -> Call<Vec<HttpSource>> {
        let hash = hash.to_owned();
        self.call(async move |s| s.web_seeds(&hash))
    }

    fn set_web_seeds(&self, hash: &str, urls: Vec<HttpSource>) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_web_seeds(&hash, urls).await)
    }

    fn net_extras(&self) -> Call<NetExtrasView> {
        self.call(async move |s| Ok(s.net_extras()))
    }

    fn set_net_extras(&self, settings: NetExtras) -> Call<()> {
        self.call(async move |s| s.set_net_extras(settings).await)
    }

    fn i2p(&self) -> Call<I2pView> {
        self.call(async move |s| Ok(s.i2p()))
    }

    fn set_i2p(&self, settings: I2pSettings) -> Call<()> {
        self.call(async move |s| s.set_i2p(settings).await)
    }

    fn set_sequential(&self, hash: &str, on: bool) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_sequential(&hash, on).await)
    }

    fn set_first_last_pieces(&self, hash: &str, on: bool) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_first_last_pieces(&hash, on).await)
    }

    fn rename_path(&self, hash: &str, from: Vec<String>, new_name: String) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.rename_path(&hash, from, new_name).await)
    }

    fn set_disk_options(
        &self,
        preallocate: bool,
        incomplete_folder: Option<String>,
        incomplete_ext: bool,
        move_completed_files: bool,
    ) -> Call<()> {
        self.call(async move |s| {
            s.set_disk_options(preallocate, incomplete_folder, incomplete_ext, move_completed_files)
                .await
        })
    }

    fn set_incomplete_suffix(&self, suffix: String) -> Call<()> {
        self.call(async move |s| s.set_incomplete_suffix(suffix).await)
    }

    fn set_parts_folder(&self, folder: Option<String>) -> Call<()> {
        self.call(async move |s| s.set_parts_folder(folder).await)
    }

    fn would_remove(&self, limits: ShareTry) -> Call<Vec<(String, bool)>> {
        self.call(async move |s| Ok(s.would_remove(&limits)))
    }

    fn would_remove_these(&self, limits: Vec<TorrentTry>) -> Call<Vec<(String, bool)>> {
        self.call(async move |s| Ok(s.would_remove_these(&limits)))
    }

    fn keep_at_limit(&self, hashes: Vec<String>) -> Call<()> {
        self.call(async move |s| s.keep_at_limit(hashes).await)
    }

    fn set_share_settings(&self, share: ShareSettings) -> Call<()> {
        self.call(async move |s| s.set_share_settings(share).await)
    }

    fn set_peer_rules(&self, rules: PeerRules) -> Call<()> {
        self.call(async move |s| s.set_peer_rules(rules).await)
    }

    fn set_alt_limits(&self, up_kib: Option<u32>, down_kib: Option<u32>) -> Call<()> {
        self.call(async move |s| s.set_alt_limits(up_kib, down_kib).await)
    }

    fn set_share_limits(&self, hash: &str, limits: SeedLimits) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_share_limits(&hash, limits).await)
    }

    fn set_adding(&self, adding: AddingSettings) -> Call<()> {
        self.call(async move |s| s.set_adding(adding).await)
    }

    fn set_auto_tmm(&self, hash: &str, on: bool) -> Call<()> {
        let hash = hash.to_owned();
        self.call(async move |s| s.set_auto_tmm(&hash, on).await)
    }

    fn webui(&self) -> Call<WebUiView> {
        self.call(async move |s| Ok(s.webui()))
    }

    fn set_webui(&self, settings: WebUiSettings, password: Option<String>) -> Call<()> {
        self.call(async move |s| s.set_webui(settings, password).await)
    }

    fn pause_session(&self, kind: Option<Kind>, paused: bool) -> Call<usize> {
        let kind = kind.map(core::Kind::from);
        self.call(async move |s| s.pause_session(kind, paused).await)
    }

    fn session_paused(&self, kind: Option<Kind>) -> bool {
        self.services.session_paused(kind.map(core::Kind::from))
    }

    fn moves_running(&self) -> bool {
        self.services.moves_running()
    }

    fn hold_new_moves(&self) {
        self.services.hold_new_moves();
    }

    fn set_engine_behaviour(&self, behaviour: EngineBehaviour) -> Call<()> {
        self.call(async move |s| s.set_engine_behaviour(behaviour).await)
    }

    fn tell(&self, text: String) {
        self.services.tell("BoltTorrent", text);
    }

    fn alerts(&self) -> Call<Alerts> {
        self.call(async move |s| Ok(s.alerts()))
    }

    fn set_alerts(&self, alerts: Alerts, password: Option<String>) -> Call<()> {
        self.call(async move |s| s.set_alerts(alerts, password))
    }

    fn send_test_mail(&self, mail: Mail, password: Option<String>) -> Call<String> {
        self.call(async move |s| s.send_test_mail(mail, password).await)
    }

    fn rss_options(&self) -> Call<RssOptions> {
        self.call(async move |s| Ok(s.rss_options()))
    }

    fn set_rss_options(&self, options: RssOptions) -> Call<()> {
        self.call(async move |s| s.rss_set_options(options))
    }

    fn rss_folders(&self) -> Call<Vec<String>> {
        self.call(async move |s| Ok(s.rss_folders()))
    }

    fn rss_feed_op(&self, op: FeedOp) -> Call<()> {
        self.call(async move |s| s.rss_feed_op(op))
    }

    fn rss_rules_to_qb(&self, rules: Vec<RssRule>) -> Call<String> {
        self.call(async move |s| s.rss_rules_to_qb(&rules))
    }

    fn rss_rules_from_qb(&self, json: String) -> Call<Vec<RssRule>> {
        self.call(async move |s| s.rss_rules_from_qb(&json))
    }

    fn search_plugins(&self, fresh_python: bool) -> Call<PluginsView> {
        self.call(async move |s| Ok(s.search_plugins(fresh_python).await))
    }

    fn set_plugin_settings(&self, settings: PluginSettings) -> Call<()> {
        self.call(async move |s| s.set_plugin_settings(settings))
    }

    fn set_plugin_enabled(&self, id: &str, on: bool) -> Call<()> {
        let id = id.to_owned();
        self.call(async move |s| s.set_plugin_enabled(&id, on))
    }

    fn install_plugin(&self, source: String) -> Call<SearchPlugin> {
        self.call(async move |s| s.install_plugin(&source).await)
    }

    fn uninstall_plugin(&self, id: &str) -> Call<()> {
        let id = id.to_owned();
        self.call(async move |s| s.uninstall_plugin(&id).await)
    }

    fn update_plugins(&self) -> Call<Vec<PluginUpdated>> {
        self.call(async move |s| s.update_plugins().await)
    }

    fn find_start(&self, query: String, category: String) -> Call<u64> {
        self.call(async move |s| s.find_start(&query, &category).await)
    }

    fn plugin_search_poll(&self, job: u64, from: usize) -> Call<PluginSearchPage> {
        self.call(async move |s| s.plugin_search_poll(job, from))
    }

    fn plugin_search_stop(&self, job: u64) -> Call<()> {
        self.call(async move |s| {
            s.plugin_search_stop(job);
            Ok(())
        })
    }

    fn plugin_download(&self, plugin: &str, url: &str) -> Call<String> {
        let (plugin, url) = (plugin.to_owned(), url.to_owned());
        self.call(async move |s| s.plugin_download(&plugin, &url).await)
    }

    fn search_session(&self) -> Call<SearchSession> {
        self.call(async move |s| Ok(s.search_session()))
    }

    fn set_search_session(&self, session: SearchSession) -> Call<()> {
        self.call(async move |s| s.set_search_session(session))
    }
}
