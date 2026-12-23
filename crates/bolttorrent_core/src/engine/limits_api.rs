//! The engine's calls for share limits, queue extras, rate-limit rules and the Quiet mode's
//! own limits (`crate::share`, `crate::speed_rules`).

use super::*;
use crate::{
    share::{LimitChoice, SeedLimits, ShareAction, ShareSettings, ShareTry, TorrentTry, due_removal, resolve},
    speed_rules::{AltSpeed, PeerRules},
};

impl Engine {
    /// The share limit action, inactive seeding time, "match all", the overall queue cap and
    /// the slow-torrent exemption.
    pub fn set_share_settings(&self, share: ShareSettings) -> Answer<()> {
        self.update_settings(move |settings| {
            settings.share = share.validated()?;
            Ok(())
        })
    }

    /// Rate-limit rules, upload slots, outgoing connections of finished downloads and the
    /// request cap. The running sessions take them at once.
    pub fn set_peer_rules(&self, rules: PeerRules) -> Answer<()> {
        self.update_settings(move |settings| {
            settings.rules = rules.validated()?;
            Ok(())
        })
    }

    /// The Quiet mode's upload and download limits, KiB/s; None (or 0) = as before (upload:
    /// `quiet_upload_kib` of config.toml; download: the Full mode's limit).
    pub fn set_alt_limits(&self, up_kib: Option<u32>, down_kib: Option<u32>) -> Answer<()> {
        self.update_settings(move |settings| {
            settings.alt = AltSpeed {
                up_kib: up_kib.filter(|&k| k > 0),
                down_kib: down_kib.filter(|&k| k > 0),
            };
            Ok(())
        })
    }

    /// The downloads the global limits `t` would remove at once, though nothing removes them as
    /// things are: those that have reached a limit already. True: with their files.
    pub fn would_remove(&self, t: &ShareTry) -> Vec<(String, bool)> {
        let sh = &self.shared;
        // The store first, as everywhere: `collect` holds it when it takes the other one.
        let store = sh.store.lock();
        let metadata = sh.metadata.lock();
        let mut next = store.settings.clone();
        // What cannot be saved removes nothing: the save says what is wrong with it.
        let Ok(share) = t.share.clone().validated() else {
            return Vec::new();
        };
        next.share = share;
        next.default_ratio_limit = t.ratio;
        next.default_seed_time_mins = t.seed_time_mins;
        if let Some(categories) = &t.categories {
            next.categories = categories.clone();
        }
        store
            .seeds
            .iter()
            .filter_map(|seed| {
                let bytes = selected_seed_bytes(seed, &metadata);
                let action = due_removal(seed, bytes, &next)?;
                (due_removal(seed, bytes, &store.settings) != Some(action))
                    .then(|| (seed.info_hash.clone(), action == ShareAction::RemoveWithFiles))
            })
            .collect()
    }

    /// `would_remove` for limits given to the torrents themselves: which of them would leave the list
    /// at once, though nothing removes them as they are. True: with their files.
    pub fn would_remove_these(&self, t: &[TorrentTry]) -> Vec<(String, bool)> {
        let sh = &self.shared;
        let store = sh.store.lock();
        let metadata = sh.metadata.lock();
        t.iter()
            .filter_map(|t| {
                let seed = store.find(&t.info_hash)?;
                let bytes = selected_seed_bytes(seed, &metadata);
                let mut then = crate::store::Seed { category: t.category.clone(), ..seed.clone() };
                then.set_share_limits(t.limits);
                let action = due_removal(&then, bytes, &store.settings)?;
                (due_removal(seed, bytes, &store.settings) != Some(action))
                    .then(|| (t.info_hash.clone(), action == ShareAction::RemoveWithFiles))
            })
            .collect()
    }

    /// Keeps these downloads whatever the global action becomes: the action they have now
    /// becomes their own ("stop", if that one removes).
    pub fn keep_at_limit(&self, hashes: Vec<String>) -> Answer<()> {
        self.run(|sh| async move {
            let _guard = sh.op_lock.lock().await;
            {
                let mut store = sh.store.lock();
                let before = store.seeds.clone();
                let settings = store.settings.clone();
                for seed in store.seeds.iter_mut().filter(|s| hashes.contains(&s.info_hash)) {
                    let now = resolve(seed, &settings).action;
                    let keep = if now.removes() { ShareAction::Stop } else { now };
                    seed.share.action = Some(keep);
                }
                if let Err(e) = store.save() {
                    store.seeds = before;
                    return Err(e);
                }
            }
            sh.publish();
            Ok(())
        })
    }

    /// A torrent's share limits: each the global one, none or its own, and its action.
    /// Air takes no global limit and never a removing action.
    pub fn set_share_limits(&self, hash: &str, limits: SeedLimits) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_share_limits(&hash, limits).await })
    }
}

impl Shared {
    async fn set_share_limits(&self, hash: &str, limits: SeedLimits) -> anyhow::Result<()> {
        if let LimitChoice::Own(r) = limits.ratio {
            validate_ratio(Some(r))?;
        }
        self.change_limits(hash, |seed| {
            ensure!(
                seed.kind == Kind::Intake
                    || !matches!(
                        limits.action,
                        Some(ShareAction::Remove | ShareAction::RemoveWithFiles)
                    ),
                "Air never removes your releases. Choose to stop seeding or super seeding"
            );
            seed.set_share_limits(limits);
            Ok(())
        })
        .await
    }

    /// Gives the running sessions the rules from `settings`.
    pub(super) fn apply_peer_rules(&self, settings: &crate::store::EngineSettings) {
        for kind in [Kind::Air, Kind::Intake] {
            if let Some(session) = self.session(kind) {
                session.set_peer_rules(settings.rules.for_session(kind));
            }
        }
    }

    /// The rules a new session of `kind` starts with.
    pub(super) fn session_rules(&self, kind: Kind) -> librqbit::PeerRulesConfig {
        self.store.lock().settings.rules.for_session(kind)
    }

    /// Removes the torrents whose share limit action says so, one after another, each only if
    /// it still waits stopped at its limits. One that cannot be removed now (its files are
    /// being moved, an error) stays stopped at its limits and is tried again a minute later
    /// (`share::retry_removal`), after a restart too.
    pub(super) fn start_share_removals(self: &Arc<Self>) {
        let removals = std::mem::take(&mut self.share_watch.lock().removals);
        if removals.is_empty() {
            return;
        }
        let sh = self.clone();
        tokio::spawn(async move {
            for (hash, files) in removals {
                let failed = match sh.remove_at_limit(&hash, files).await {
                    Ok(()) => false,
                    Err(e) => {
                        // Out of the list already, only its files could not go: not again.
                        let seed = sh.seed(&hash);
                        let listed = seed.is_ok();
                        let why = format!("Could not remove at its share limit: {e:#}");
                        if let Ok(seed) = seed
                            && !sh.moving.lock().contains_key(&hash)
                            && sh.share_watch.lock().tell_failure(&hash, &why)
                        {
                            // Nobody watches this removal, so the journal tells.
                            sh.event(EventKind::TorrentError, Some(&seed), &why);
                        }
                        tracing::warn!(
                            "Share limit: could not remove {hash}: {e:#}{}",
                            if listed {
                                ". Trying again in a minute"
                            } else {
                                ""
                            }
                        );
                        listed
                    }
                };
                sh.share_watch
                    .lock()
                    .removal_over(&hash, failed, std::time::Instant::now());
            }
        });
    }

    /// Settings, selection and pause ownership can change while a removal waits its turn.
    /// Revalidate under the same lock as deletion, including the exact action requested.
    pub(super) async fn remove_at_limit(&self, hash: &str, files: bool) -> anyhow::Result<()> {
        let _in_flight = self.moves_in_flight.read().await;
        let guard = self.op_lock.lock().await;
        if self.shutdown.is_cancelled() {
            return Ok(());
        }
        self.collected(Kind::Intake);
        let Ok(seed) = self.seed(hash) else {
            return Ok(());
        };
        let limits = crate::share::resolve(&seed, &self.store.lock().settings);
        let requested = if files {
            ShareAction::RemoveWithFiles
        } else {
            ShareAction::Remove
        };
        let bytes = super::selected_seed_bytes(&seed, &self.metadata.lock());
        if seed.kind == Kind::Intake
            && seed.pause_reason == Some(PauseReason::Ratio)
            && seed.finished_unix.is_some()
            && limits.action == requested
            && crate::share::reached(&seed, bytes, &limits).is_some()
        {
            let deletion = self.remove_locked(hash, files, false).await?;
            drop(guard);
            self.delete_content(deletion).await?;
        }
        Ok(())
    }
}

impl Engine {
    pub fn set_ratio_limit(&self, hash: &str, limit: Option<f32>) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_ratio_limit(&hash, limit).await })
    }

    /// Seeding stops at whichever comes first: the ratio or the seeding time.
    pub fn set_seed_limits(&self, hash: &str, ratio: Option<f32>, seed_time_mins: Option<u32>) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_seed_limits(&hash, ratio, seed_time_mins).await })
    }

    /// This torrent's own upload and download limits in KiB/s (None or 0 = none; the global
    /// limits still apply on top) and its peer limit (None = the default). Applied at once.
    pub fn set_torrent_limits(
        &self,
        hash: &str,
        up_kib: Option<u32>,
        down_kib: Option<u32>,
        peer_limit: Option<u32>,
    ) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move {
            sh.set_torrent_limits(&hash, up_kib, down_kib, peer_limit)
                .await
        })
    }

    /// Switches super seeding (BEP 16) of a torrent on or off, at once and for later
    /// sessions. It acts while the torrent has every piece (Air always; Intake once
    /// finished): peers that connect get one rare piece at a time instead of the full list.
    pub fn set_super_seeding(&self, hash: &str, on: bool) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.set_super_seeding(&hash, on).await })
    }
}

impl Shared {
    /// New seeding limits for one torrent: stopped at the old ones and under the new, it seeds on.
    async fn change_limits(
        &self,
        hash: &str,
        change: impl FnOnce(&mut Seed) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let _guard = self.op_lock.lock().await;
        let metadata = self.metainfo(hash)?;
        let settings = self.store.lock().settings.clone();
        let seed = self.edit_seed(hash, |seed| {
            change(seed)?;
            let bytes = metadata.selected_bytes(seed.only_files.as_deref());
            if seed.pause_reason == Some(PauseReason::Ratio)
                && !seed_limit_reached(seed, bytes, &settings)
            {
                seed.set_pause_reason(None);
            }
            Ok(())
        })?;
        self.finish_action(seed.kind).await
    }

    async fn set_ratio_limit(&self, hash: &str, limit: Option<f32>) -> anyhow::Result<()> {
        validate_ratio(limit)?;
        self.change_limits(hash, |seed| {
            ensure!(
                seed.kind == Kind::Intake,
                "The ratio limit is available only for downloads"
            );
            seed.ratio_limit = limit;
            seed.share.ratio_global = false;
            Ok(())
        })
        .await
    }

    async fn set_seed_limits(
        &self,
        hash: &str,
        ratio: Option<f32>,
        seed_time_mins: Option<u32>,
    ) -> anyhow::Result<()> {
        validate_ratio(ratio)?;
        self.change_limits(hash, |seed| {
            ensure!(
                seed.kind == Kind::Intake,
                "Seeding limits are available only for downloads. Air seeds your files until you pause it"
            );
            seed.ratio_limit = ratio;
            seed.seed_time_limit_mins = seed_time_mins;
            seed.share.ratio_global = false;
            seed.share.seed_time_global = false;
            Ok(())
        })
        .await
    }

    async fn set_torrent_limits(
        &self,
        hash: &str,
        up_kib: Option<u32>,
        down_kib: Option<u32>,
        peer_limit: Option<u32>,
    ) -> anyhow::Result<()> {
        ensure!(
            peer_limit != Some(0),
            "The peer limit must be at least 1. Leave it empty for no limit"
        );
        let _guard = self.op_lock.lock().await;
        let seed = self.edit_seed(hash, |seed| {
            seed.up_limit_kib = up_kib.filter(|&k| k > 0);
            seed.down_limit_kib = down_kib.filter(|&k| k > 0);
            seed.peer_limit = peer_limit;
            Ok(())
        })?;
        let ratelimits = torrent_limits(&seed, &self.store.lock().settings);
        if let Some(handle) = torrent_handle(self.session(seed.kind).as_ref(), hash) {
            handle.set_ratelimits(ratelimits);
            handle.set_peer_limit(seed.peer_limit.map(|n| n as usize));
        }
        self.publish();
        Ok(())
    }

    /// Gives the running downloads (those of `only`, or all) their speed limits again: their
    /// category, or its limits, changed.
    pub(super) fn apply_speed_limits(&self, only: Option<&HashSet<String>>) {
        let Some(session) = self.session(Kind::Intake) else {
            return;
        };
        let limits: Vec<(String, LimitsConfig)> = {
            let store = self.store.lock();
            store
                .seeds
                .iter()
                .filter(|s| s.kind == Kind::Intake)
                .filter(|s| only.is_none_or(|o| o.contains(&s.info_hash)))
                .map(|s| (s.info_hash.clone(), torrent_limits(s, &store.settings)))
                .collect()
        };
        for (hash, limits) in limits {
            if let Some(handle) = torrent_handle(Some(&session), &hash) {
                handle.set_ratelimits(limits);
            }
        }
    }

    pub(super) async fn set_super_seeding(&self, hash: &str, on: bool) -> anyhow::Result<()> {
        let _guard = self.op_lock.lock().await;
        let seed = self.edit_seed(hash, |seed| {
            seed.super_seeding = on;
            Ok(())
        })?;
        if let Some(handle) = torrent_handle(self.session(seed.kind).as_ref(), hash) {
            handle.set_super_seeding(on);
        }
        self.publish();
        Ok(())
    }
}

/// The slowest limit there is, KiB/s. The limiter hands out whole 16 KiB blocks: a smaller budget
/// would stall every transfer.
pub const LEAST_LIMIT_KIB: u32 = 16;
/// The fastest one, 4 GiB/s: the limiter counts bytes in 32 bits, and holds more than that to it.
pub const MOST_LIMIT_KIB: u32 = 4 * 1024 * 1024;

pub(super) fn kib_to_bps(kib: Option<u32>) -> Option<NonZeroU32> {
    kib.filter(|&k| k > 0)
        .and_then(|k| NonZeroU32::new(k.max(LEAST_LIMIT_KIB).saturating_mul(1024)))
}

pub(super) fn validate_ratio(limit: Option<f32>) -> anyhow::Result<()> {
    ensure!(
        limit.is_none_or(|r| r.is_finite() && r >= 0.0),
        "The ratio limit must be a finite, non-negative number"
    );
    Ok(())
}

/// The torrent's speed limits for the library: its own, else its category's.
pub(super) fn torrent_limits(seed: &Seed, settings: &EngineSettings) -> LimitsConfig {
    let (up, down) = crate::category::speed_limits(seed, settings);
    LimitsConfig {
        upload_bps: kib_to_bps(up),
        download_bps: kib_to_bps(down),
    }
}

/// The torrent is due for its share limit action (`share`).
pub(super) fn seed_limit_reached(seed: &Seed, selected_bytes: u64, settings: &EngineSettings) -> bool {
    crate::share::reached(seed, selected_bytes, &crate::share::resolve(seed, settings)).is_some()
}

pub(super) fn selected_seed_bytes(seed: &Seed, metadata: &HashMap<String, Arc<Metainfo>>) -> u64 {
    metadata
        .get(&seed.info_hash)
        .map_or(seed.total_bytes, |meta| {
            meta.selected_bytes(seed.only_files.as_deref())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_in_kib_become_bytes_per_second() {
        assert_eq!(kib_to_bps(None), None);
        assert_eq!(kib_to_bps(Some(0)), None);
        assert_eq!(kib_to_bps(Some(1)), NonZeroU32::new(16 * 1024));
        assert_eq!(kib_to_bps(Some(256)), NonZeroU32::new(256 * 1024));
        let most = kib_to_bps(Some(MOST_LIMIT_KIB));
        assert_eq!(most, NonZeroU32::new(u32::MAX));
        assert_eq!(kib_to_bps(Some(MOST_LIMIT_KIB * 2)), most, "no faster than that");
        assert_ne!(kib_to_bps(Some(MOST_LIMIT_KIB - 1)), most);
    }
}
