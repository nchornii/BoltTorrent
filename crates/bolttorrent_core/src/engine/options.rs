//! Settings of the engine that need no session of their own to restart, and the ones the window
//! saves in one go (`EngineOptions`). Limits: `limits_api.rs`, the network: `network.rs`.

use super::*;

/// The engine-wide options the window sets in one go (`Engine::set_engine_options`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngineOptions {
    /// Most peers connected at once per session. None = no cap. Restarts the sessions.
    pub peer_limit_global: Option<u32>,
    /// Peer limit given to new torrents.
    pub peer_limit_default: Option<u32>,
    /// Finished downloads seeding at once.
    pub max_active_seeds: Option<u32>,
    /// Seeding time limit given to new downloads, minutes.
    pub default_seed_time_mins: Option<u32>,
    /// Where finished downloads are moved.
    pub move_completed_to: Option<PathBuf>,
    /// http(s) URL or local file of IP ranges to refuse.
    pub blocklist: Option<String>,
    /// socks5:// or socks5h:// proxy for Intake. Restarts Intake.
    pub intake_proxy: Option<String>,
}

impl Engine {
    pub fn set_speed_mode(&self, mode: SpeedMode) -> Answer<()> {
        self.update_settings(move |settings| {
            settings.speed_mode = mode;
            Ok(())
        })
    }

    pub fn set_max_active(&self, n: u32) -> Answer<()> {
        self.update_settings(move |settings| {
            settings.max_active_downloads = n;
            Ok(())
        })
    }

    pub fn set_default_ratio(&self, limit: Option<f32>) -> Answer<()> {
        self.update_settings(move |settings| {
            validate_ratio(limit)?;
            settings.default_ratio_limit = limit;
            Ok(())
        })
    }

    /// Upload limit of the Full mode and download limit, KiB/s; None (or 0) = unlimited.
    /// Values below 16 KiB/s count as 16 (one block of a piece). The Quiet mode keeps
    /// `config.quiet_upload_kib` for uploads.
    pub fn set_limits(&self, up_kib: Option<u32>, down_kib: Option<u32>) -> Answer<()> {
        self.update_settings(move |settings| {
            settings.upload_limit_kib = up_kib.filter(|&k| k > 0);
            settings.download_limit_kib = down_kib.filter(|&k| k > 0);
            Ok(())
        })
    }

    pub(super) fn update_settings<F>(&self, update: F) -> Answer<()>
    where
        F: FnOnce(&mut EngineSettings) -> anyhow::Result<()> + Send + 'static,
    {
        self.run(|sh| async move { sh.update_settings(update).await.map(drop) })
    }

    /// Sets the engine-wide options at once. A changed session-wide peer cap restarts both
    /// sessions; a changed proxy restarts Intake; a changed blocklist is loaded first and
    /// applied without a restart.
    pub fn set_engine_options(&self, opts: EngineOptions) -> Answer<()> {
        self.run(|sh| async move { sh.set_engine_options(opts).await })
    }
}

impl Shared {
    /// Changes the settings, saves them and gives what changed to the running sessions. Returns
    /// them as they were.
    pub(super) async fn update_settings(
        &self,
        update: impl FnOnce(&mut EngineSettings) -> anyhow::Result<()>,
    ) -> anyhow::Result<EngineSettings> {
        let _guard = self.op_lock.lock().await;
        let (before, after) = self.edit_settings(update)?;
        let up = upload_limit(&self.cfg, &after);
        if upload_limit(&self.cfg, &before) != up {
            self.upload_limiter.set_upload_bps(up);
        }
        let session = self.session(Kind::Intake);
        if let Some(s) = &session {
            let down = kib_to_bps(crate::speed_rules::download_kib(&after));
            if kib_to_bps(crate::speed_rules::download_kib(&before)) != down {
                s.ratelimits.set_download_bps(down);
            }
        }
        if before.rules != after.rules {
            self.apply_peer_rules(&after);
        }
        if before.behaviour.read_cache() != after.behaviour.read_cache() {
            self.read_cache.configure(after.behaviour.read_cache());
        }
        if before.share.rotation != after.share.rotation {
            self.rotation_changed();
        }
        self.finish_action(Kind::Intake).await?;
        Ok(before)
    }

    async fn set_engine_options(self: &Arc<Self>, opts: EngineOptions) -> anyhow::Result<()> {
        ensure!(
            opts.peer_limit_global != Some(0) && opts.peer_limit_default != Some(0),
            "Peer limits must be at least 1. Leave the field empty for no limit"
        );
        let move_completed_to = opts.move_completed_to.filter(|p| !p.as_os_str().is_empty());
        if let Some(folder) = &move_completed_to {
            ensure!(
                folder.is_absolute(),
                "Choose a full folder path to move finished downloads to, such as {EXAMPLE_DIR}Done"
            );
        }
        let blocklist = opts
            .blocklist
            .map(|b| b.trim().to_owned())
            .filter(|b| !b.is_empty());
        let intake_proxy = opts
            .intake_proxy
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty());
        if let Some(proxy) = &intake_proxy {
            validate_proxy(proxy)?;
        }
        // One change at a time from here to the save, so two quick saves cannot undo each other;
        // not under `op_lock`, which a slow blocklist download must never hold up.
        let _options = self.options_lock.lock().await;
        let old_blocklist = self.store.lock().settings.blocklist.clone();
        let mut new_list = None;
        if let Some(source) = &blocklist
            && blocklist != old_blocklist
            && !self
                .blocklist
                .lock()
                .as_ref()
                .is_some_and(|(loaded, _)| loaded == source)
        {
            // A new address is loaded before it is kept: one that does not work is refused.
            // The saved one is not loaded again, so a dead saved address never blocks saving
            // the other options.
            new_list = Some(blocklist::fetch_blocklist(source, &self.app_http_route()).await?);
        }

        let _guard = self.lock_open().await?;
        let (before, after) = self.edit_settings(|s| {
            s.peer_limit_global = opts.peer_limit_global;
            s.peer_limit_default = opts.peer_limit_default;
            s.max_active_seeds = opts.max_active_seeds;
            s.default_seed_time_mins = opts.default_seed_time_mins;
            s.move_completed_to = move_completed_to;
            s.blocklist = blocklist;
            s.intake_proxy = intake_proxy;
            Ok(())
        })?;
        if after.blocklist != old_blocklist {
            if let (Some(source), Some(list)) = (&after.blocklist, new_list) {
                self.install_blocklist(source, list);
            } else if after.blocklist.is_none() {
                self.drop_blocklist();
            }
            self.blocklist_changed.notify_one();
        }
        if before.intake_proxy != after.intake_proxy {
            self.udp_skipped.lock().clear();
        }
        if before.peer_limit_global != after.peer_limit_global {
            self.restart_session(Kind::Air, "Changing the peer limit")
                .await;
            self.restart_session(Kind::Intake, "Changing the peer limit")
                .await;
        } else if before.intake_proxy != after.intake_proxy {
            self.restart_session(Kind::Intake, "Changing the proxy")
                .await;
        }
        self.finish_action(Kind::Intake).await
    }
}

pub(super) fn upload_limit(cfg: &Config, settings: &EngineSettings) -> Option<NonZeroU32> {
    kib_to_bps(match settings.speed_mode {
        SpeedMode::Full => settings.upload_limit_kib,
        SpeedMode::Quiet => {
            Some(crate::speed_rules::quiet_upload_kib(settings, cfg.quiet_upload_kib))
        }
    })
}

/// Checks that a SOCKS5 proxy URL has a valid scheme, host, and non-zero port.
pub fn validate_proxy(proxy: &str) -> anyhow::Result<()> {
    let url = url::Url::parse(proxy).ok();
    ensure!(
        url.as_ref().is_some_and(|u| {
            matches!(u.scheme(), "socks5" | "socks5h")
                && u.has_host()
                && u.port().is_some_and(|p| p > 0)
        }),
        "The proxy must look like socks5://host:port or socks5h://host:port"
    );
    Ok(())
}
