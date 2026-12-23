//! Share limits and the queue's extras, as qBittorrent 5.3 has them.
//!
//! * A torrent stops seeding (or is removed, or switches to super seeding: the share limit
//!   action) when it reaches its ratio, its seeding time or its inactive seeding time (minutes
//!   seeding without uploading anything). By default any one limit is enough; with "match all"
//!   every limit that is set must be reached.
//! * Each limit of a torrent is the global one, none, or its own value (qBittorrent's Torrent
//!   Options). A torrent added with the default values follows the global ones, also when they
//!   change later.
//! * A torrent's limit that follows the global one takes its category's first, when its
//!   category has one (qBittorrent 5.x: torrent → category → global), the action and "match
//!   all" too (`CategoryShare`).
//! * Air seeds the owner's own releases: the global limits never apply to it, nor its
//!   category's, only limits set on the torrent itself, and its action never removes anything
//!   (Stop or super seeding only).
//! * The queue: "Maximum active torrents" counts downloads and seeds together, and a torrent
//!   slower than the thresholds for a while does not count towards any queue limit.

use std::{collections::HashMap, time::Instant};

use serde::{Deserialize, Serialize};

use crate::store::{EngineSettings, Kind, PauseReason, Seed};

/// What happens when a torrent reaches its share limits.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareAction {
    /// Stops seeding; the list shows it done (BoltTorrent's behaviour before 5.3 parity).
    #[default]
    Stop,
    /// Removes it from the list; its files stay.
    Remove,
    /// Removes it and deletes its files (Intake only).
    RemoveWithFiles,
    /// Switches super seeding on and keeps seeding.
    SuperSeed,
}

impl ShareAction {
    /// The torrent leaves the list (with or without its files).
    pub fn removes(self) -> bool {
        matches!(self, ShareAction::Remove | ShareAction::RemoveWithFiles)
    }

    /// Air never removes anything: a removing action stops it instead.
    pub fn for_kind(self, kind: Kind) -> Self {
        match (kind, self) {
            (Kind::Air, ShareAction::Remove | ShareAction::RemoveWithFiles) => ShareAction::Stop,
            _ => self,
        }
    }
}

/// One share limit of a torrent or a category: the global value, none, or its own. For a
/// torrent, "global" means its category's value first when its category has one (`resolve`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitChoice<T> {
    #[default]
    Global,
    Unlimited,
    Own(T),
}

impl<T> LimitChoice<T> {
    pub fn is_global(&self) -> bool {
        matches!(self, LimitChoice::Global)
    }
}

/// A category's share limits (qBittorrent 5.x): each the global one, none or its own, the
/// action at them and "match all". A torrent whose own limit follows the global one takes its
/// category's when that is not "global" too.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CategoryShare {
    #[serde(skip_serializing_if = "LimitChoice::is_global")]
    pub ratio: LimitChoice<f32>,
    #[serde(skip_serializing_if = "LimitChoice::is_global")]
    pub seed_time_mins: LimitChoice<u32>,
    #[serde(skip_serializing_if = "LimitChoice::is_global")]
    pub inactive_mins: LimitChoice<u32>,
    /// None = the global action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<ShareAction>,
    /// Act only when every limit that is set is reached; None = as the global setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_all: Option<bool>,
}

impl CategoryShare {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Where a limit in effect comes from, for the details ("from category serials").
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The torrent's own setting.
    Torrent,
    /// Its category's.
    Category,
    /// The global setting (or, for Air, none: it takes no global limit).
    #[default]
    Global,
}

/// The origin of each limit in effect (`Resolved::from`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Origins {
    pub ratio: Origin,
    pub seed_time: Origin,
    pub inactive: Origin,
    pub action: Origin,
}

impl<T: Copy> LimitChoice<T> {
    fn of(global: bool, own: Option<T>) -> Self {
        match (global, own) {
            (true, _) => LimitChoice::Global,
            (false, None) => LimitChoice::Unlimited,
            (false, Some(v)) => LimitChoice::Own(v),
        }
    }

    /// (follows the global value, own value) as kept in the seed.
    fn parts(self) -> (bool, Option<T>) {
        match self {
            LimitChoice::Global => (true, None),
            LimitChoice::Unlimited => (false, None),
            LimitChoice::Own(v) => (false, Some(v)),
        }
    }
}

/// A torrent's share limits as its Options show them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeedLimits {
    pub ratio: LimitChoice<f32>,
    pub seed_time_mins: LimitChoice<u32>,
    pub inactive_mins: LimitChoice<u32>,
    /// None = the global action.
    pub action: Option<ShareAction>,
}

impl Default for SeedLimits {
    fn default() -> Self {
        Self {
            ratio: LimitChoice::Global,
            seed_time_mins: LimitChoice::Global,
            inactive_mins: LimitChoice::Global,
            action: None,
        }
    }
}

/// The share-limit part of a seed in seeds.json. The own ratio and seeding time stay where
/// they were (`Seed::ratio_limit`, `Seed::seed_time_limit_mins`), so an older file reads as
/// "own value or none" for both, as it meant.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeedShare {
    /// The ratio limit is the global one (`settings.default_ratio_limit`).
    #[serde(skip_serializing_if = "is_false")]
    pub ratio_global: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub seed_time_global: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub inactive_global: bool,
    /// Own inactive seeding time limit, minutes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inactive_mins: Option<u32>,
    /// Own action; None = the global one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<ShareAction>,
    /// Seconds seeding without uploading, since the last byte went out.
    #[serde(skip_serializing_if = "is_zero")]
    pub idle_secs: u64,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl SeedShare {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The global share limits and queue extras of the Settings (besides the older
/// `default_ratio_limit`, `default_seed_time_mins`, `max_active_downloads`, `max_active_seeds`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShareSettings {
    pub action: ShareAction,
    /// Inactive seeding time limit, minutes. None = off.
    pub inactive_mins: Option<u32>,
    /// Act only when every limit that is set is reached (qBittorrent 5.3); else any one.
    pub match_all: bool,
    /// Downloads and seeds running at once, together. None = no such cap.
    pub max_active_torrents: Option<u32>,
    /// "Do not count slow torrents in these limits".
    pub skip_slow: bool,
    /// A torrent is slow below both rates (KiB/s) for `slow_secs`.
    pub slow_down_kib: u32,
    pub slow_up_kib: u32,
    pub slow_secs: u32,
    /// Issue #37: the seeding places go to the finished downloads the swarm needs most
    /// (`rotation`). Off by default: they go by the queue's order.
    pub rotation: crate::rotation::RotationSettings,
}

impl Default for ShareSettings {
    fn default() -> Self {
        // qBittorrent's defaults for the slow-torrent thresholds.
        Self {
            action: ShareAction::Stop,
            inactive_mins: None,
            match_all: false,
            max_active_torrents: None,
            skip_slow: false,
            slow_down_kib: 2,
            slow_up_kib: 2,
            slow_secs: 60,
            rotation: Default::default(),
        }
    }
}

impl ShareSettings {
    pub fn validated(mut self) -> anyhow::Result<Self> {
        anyhow::ensure!(
            self.max_active_torrents != Some(0),
            "Maximum active torrents must be at least 1. Leave it empty for no limit"
        );
        self.inactive_mins = self.inactive_mins.filter(|&m| m > 0);
        self.slow_secs = self.slow_secs.max(1);
        self.rotation = self.rotation.validated()?;
        Ok(self)
    }
}

impl Seed {
    pub fn share_limits(&self) -> SeedLimits {
        SeedLimits {
            ratio: LimitChoice::of(self.share.ratio_global, self.ratio_limit),
            seed_time_mins: LimitChoice::of(self.share.seed_time_global, self.seed_time_limit_mins),
            inactive_mins: LimitChoice::of(self.share.inactive_global, self.share.inactive_mins),
            action: self.share.action,
        }
    }

    pub(crate) fn set_share_limits(&mut self, limits: SeedLimits) {
        (self.share.ratio_global, self.ratio_limit) = limits.ratio.parts();
        (self.share.seed_time_global, self.seed_time_limit_mins) = limits.seed_time_mins.parts();
        (self.share.inactive_global, self.share.inactive_mins) = limits.inactive_mins.parts();
        self.share.action = limits.action;
    }

    /// Resuming a torrent that reached its limits means seeding on without any.
    pub(crate) fn clear_share_limits(&mut self) {
        self.set_share_limits(SeedLimits {
            ratio: LimitChoice::Unlimited,
            seed_time_mins: LimitChoice::Unlimited,
            inactive_mins: LimitChoice::Unlimited,
            action: self.share.action,
        });
    }
}

/// A new download: the seeding time it got is the default one, and a ratio equal to the
/// default is the default; both then follow the global values, like the inactive time and
/// the action. Air keeps what it has (no limits).
pub(crate) fn follow_defaults(seed: &mut Seed, default_ratio: Option<f32>) {
    if seed.kind != Kind::Intake {
        return;
    }
    let same = match (seed.ratio_limit, default_ratio) {
        (Some(a), Some(b)) => (a - b).abs() < 0.005,
        (None, None) => true,
        _ => false,
    };
    let ratio = if same {
        LimitChoice::Global
    } else {
        LimitChoice::of(false, seed.ratio_limit)
    };
    seed.set_share_limits(SeedLimits {
        ratio,
        ..SeedLimits::default()
    });
}

/// A torrent's limits in effect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolved {
    pub ratio: Option<f32>,
    pub seed_time_mins: Option<u32>,
    pub inactive_mins: Option<u32>,
    pub action: ShareAction,
    pub match_all: bool,
    /// Where each of them comes from.
    pub from: Origins,
}

/// A torrent's limits in effect: its own, else its category's, else the global ones
/// (qBittorrent: torrent → category → global). Air takes neither the global limits nor its
/// category's: only those set on the torrent itself.
pub fn resolve(seed: &Seed, settings: &EngineSettings) -> Resolved {
    let air = seed.kind == Kind::Air;
    let cat = (!air)
        .then(|| crate::category::find(&settings.categories, seed.category.as_deref()))
        .flatten()
        .map(|c| c.rules.share);
    fn pick<T: Copy>(
        air: bool,
        global: bool,
        own: Option<T>,
        cat: Option<LimitChoice<T>>,
        default: Option<T>,
    ) -> (Option<T>, Origin) {
        match (global, air, cat) {
            (false, _, _) => (own, Origin::Torrent),
            (true, true, _) => (None, Origin::Global),
            (true, false, Some(LimitChoice::Own(v))) => (Some(v), Origin::Category),
            (true, false, Some(LimitChoice::Unlimited)) => (None, Origin::Category),
            (true, false, _) => (default, Origin::Global),
        }
    }
    let share = &seed.share;
    let (ratio, ratio_from) = pick(
        air,
        share.ratio_global,
        seed.ratio_limit,
        cat.map(|c| c.ratio),
        settings.default_ratio_limit,
    );
    let (seed_time_mins, seed_time_from) = pick(
        air,
        share.seed_time_global,
        seed.seed_time_limit_mins,
        cat.map(|c| c.seed_time_mins),
        settings.default_seed_time_mins,
    );
    let (inactive_mins, inactive_from) = pick(
        air,
        share.inactive_global,
        share.inactive_mins,
        cat.map(|c| c.inactive_mins),
        settings.share.inactive_mins,
    );
    let (action, action_from) = match (share.action, cat.and_then(|c| c.action)) {
        (Some(own), _) => (own, Origin::Torrent),
        (None, _) if air => (ShareAction::Stop, Origin::Global),
        (None, Some(of_category)) => (of_category, Origin::Category),
        (None, None) => (settings.share.action, Origin::Global),
    };
    Resolved {
        ratio,
        seed_time_mins,
        inactive_mins,
        action: action.for_kind(seed.kind),
        match_all: cat
            .and_then(|c| c.match_all)
            .unwrap_or(settings.share.match_all),
        from: Origins {
            ratio: ratio_from,
            seed_time: seed_time_from,
            inactive: inactive_from,
            action: action_from,
        },
    }
}

/// Which limit was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Ratio,
    SeedTime,
    Inactive,
}

impl Hit {
    /// The engine event's text (the window words it in Russian by its start).
    pub fn text(self) -> &'static str {
        match self {
            Hit::Ratio => "Ratio limit reached",
            Hit::SeedTime => "Seeding time limit reached",
            Hit::Inactive => "Inactive seeding time limit reached",
        }
    }
}

/// The share limits a torrent has reached (issue #39: the list names them with their numbers).
/// None of them while the torrent is not due for its action: with "match all", until every
/// limit that is set is reached.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Hits {
    pub ratio: bool,
    pub seed_time: bool,
    pub inactive: bool,
}

impl Hits {
    pub fn any(self) -> bool {
        self.ratio || self.seed_time || self.inactive
    }
}

/// What a torrent gave so far: the share limits are held against it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Given {
    pub uploaded: u64,
    /// The size of its chosen files (the ratio counts against them).
    pub selected: u64,
    pub seeding_secs: u64,
    pub idle_secs: u64,
}

impl Given {
    pub fn of(seed: &Seed, selected: u64) -> Self {
        Self {
            uploaded: seed.uploaded_total,
            selected,
            seeding_secs: seed.seeding_secs,
            idle_secs: seed.share.idle_secs,
        }
    }

    /// Which of the limits `r` it has reached.
    pub fn hits(self, r: &Resolved) -> Hits {
        let ratio = r.ratio.map(|limit| {
            self.selected > 0 && self.uploaded as f64 >= self.selected as f64 * f64::from(limit)
        });
        let long = |secs: u64, mins: Option<u32>| mins.map(|m| secs >= u64::from(m) * 60);
        let time = long(self.seeding_secs, r.seed_time_mins);
        let idle = long(self.idle_secs, r.inactive_mins);
        if r.match_all && [ratio, time, idle].contains(&Some(false)) {
            return Hits::default();
        }
        Hits {
            ratio: ratio == Some(true),
            seed_time: time == Some(true),
            inactive: idle == Some(true),
        }
    }
}

/// The limit reached, if the torrent is due for its action. `selected_bytes` = the size of its
/// chosen files.
pub fn reached(seed: &Seed, selected_bytes: u64, r: &Resolved) -> Option<Hit> {
    let hits = Given::of(seed, selected_bytes).hits(r);
    [
        (Hit::Ratio, hits.ratio),
        (Hit::SeedTime, hits.seed_time),
        (Hit::Inactive, hits.inactive),
    ]
    .into_iter()
    .find_map(|(hit, on)| on.then_some(hit))
}

/// Whether a finished torrent that is started would stop (or leave the list) at its limits at
/// once. Not where the action is super seeding: that one seeds on.
pub(crate) fn stops_at_once(seed: &Seed, selected_bytes: u64, settings: &EngineSettings) -> bool {
    let limits = resolve(seed, settings);
    seed.finished_unix.is_some()
        && limits.action != ShareAction::SuperSeed
        && reached(seed, selected_bytes, &limits).is_some()
}

/// The global limits as they would be, for `Engine::would_remove`; with `categories`, the
/// categories as they would be too (their limits and actions).
#[derive(Debug, Clone, PartialEq)]
pub struct ShareTry {
    pub share: ShareSettings,
    pub ratio: Option<f32>,
    pub seed_time_mins: Option<u32>,
    pub categories: Option<Vec<crate::store::Category>>,
}

/// One torrent's share limits and category as they would be, for `Engine::would_remove_these`.
#[derive(Debug, Clone, PartialEq)]
pub struct TorrentTry {
    pub info_hash: String,
    pub limits: SeedLimits,
    pub category: Option<String>,
}

/// The removing action a finished download is due for under `settings`, now or once its
/// session goes on. One paused by hand waits: resuming it takes its limits away.
pub(crate) fn due_removal(
    seed: &Seed,
    selected_bytes: u64,
    settings: &EngineSettings,
) -> Option<ShareAction> {
    if seed.kind != Kind::Intake
        || seed.finished_unix.is_none()
        || seed.pause_reason == Some(PauseReason::Manual)
    {
        return None;
    }
    let limits = resolve(seed, settings);
    limits.action.removes().then_some(())?;
    reached(seed, selected_bytes, &limits).map(|_| limits.action)
}

/// For a download held stopped at its limits (`PauseReason::Ratio`): queues its removal again
/// when its action still removes it and a limit is still reached. qBittorrent applies the
/// action to every finished torrent at its limits, stopped ones included.
pub(crate) fn retry_removal(
    watch: &mut Watch,
    seed: &Seed,
    selected_bytes: u64,
    settings: &EngineSettings,
    now: Instant,
) -> bool {
    let limits = resolve(seed, settings);
    let with_files = match limits.action {
        ShareAction::Remove => false,
        ShareAction::RemoveWithFiles => true,
        _ => return false,
    };
    reached(seed, selected_bytes, &limits).is_some()
        && watch.queue_removal(&seed.info_hash, with_files, now)
}

/// Adds `secs` of seeding to the inactive time, or starts it again after an upload.
pub(crate) fn count_idle(seed: &mut Seed, secs: u64, uploaded: bool) {
    seed.share.idle_secs = if uploaded {
        0
    } else {
        seed.share.idle_secs.saturating_add(secs)
    };
}

/// What the engine keeps between ticks for the share limits and the queue.
#[derive(Default)]
pub(crate) struct Watch {
    /// When each running torrent became slow.
    slow_since: HashMap<String, Instant>,
    /// Torrents whose action removes them: (hash, with its files).
    pub removals: Vec<(String, bool)>,
    /// Why the last try to remove each of them failed.
    removal_failed: HashMap<String, String>,
    /// Removals queued and not over yet, or failed: not queued again before this time.
    removal_hold: HashMap<String, Instant>,
}

/// How long a failed removal by share limit waits before it is tried again.
pub(crate) const REMOVAL_RETRY: std::time::Duration = std::time::Duration::from_secs(60);

impl Watch {
    /// Queues the removal of a torrent that reached its limits with a removing action, unless
    /// it is queued already or failed less than `REMOVAL_RETRY` ago. A torrent left stopped at
    /// its limits (the removal failed, it was being moved, or the program stopped first) is
    /// looked at again every tick, so its removal happens later.
    pub fn queue_removal(&mut self, hash: &str, with_files: bool, now: Instant) -> bool {
        if self.removal_hold.get(hash).is_some_and(|until| now < *until) {
            return false;
        }
        // Held while it runs; `removal_over` sets when it may be tried again.
        self.removal_hold
            .insert(hash.to_owned(), now + std::time::Duration::from_secs(3600));
        self.removals.push((hash.to_owned(), with_files));
        true
    }

    /// Whether this failure of a removal is news: each minute's try fails for the same reason.
    pub fn tell_failure(&mut self, hash: &str, why: &str) -> bool {
        self.removal_failed.insert(hash.to_owned(), why.to_owned()).as_deref() != Some(why)
    }

    /// The queued removal ended: done (or no longer due), or failed and tried again later.
    pub fn removal_over(&mut self, hash: &str, failed: bool, now: Instant) {
        if failed {
            self.removal_hold.insert(hash.to_owned(), now + REMOVAL_RETRY);
        } else {
            self.removal_hold.remove(hash);
            self.removal_failed.remove(hash);
        }
    }

    /// Whether the torrent is slow long enough not to count in the queue. `running`: it is
    /// not paused or queued; rates in bytes per second.
    pub fn slow(
        &mut self,
        hash: &str,
        running: bool,
        (up_bps, down_bps): (u64, u64),
        s: &ShareSettings,
        now: Instant,
    ) -> bool {
        let slow = running
            && s.skip_slow
            && down_bps < u64::from(s.slow_down_kib) * 1024
            && up_bps < u64::from(s.slow_up_kib) * 1024;
        if !slow {
            self.slow_since.remove(hash);
            return false;
        }
        let since = *self.slow_since.entry(hash.to_owned()).or_insert(now);
        now.saturating_duration_since(since).as_secs() >= u64::from(s.slow_secs)
    }

    pub fn forget(&mut self, hash: &str) {
        self.slow_since.remove(hash);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn seed(kind: Kind) -> Seed {
        Seed {
            info_hash: "ab".repeat(20),
            kind,
            uploaded_total: 0,
            ..Seed::default()
        }
    }

    #[test]
    fn each_limit_is_global_none_or_own() {
        let mut settings = EngineSettings {
            default_ratio_limit: Some(2.0),
            default_seed_time_mins: Some(60),
            ..EngineSettings::default()
        };
        settings.share.inactive_mins = Some(30);
        settings.share.action = ShareAction::Remove;
        let mut s = seed(Kind::Intake);
        s.set_share_limits(SeedLimits::default());
        let r = resolve(&s, &settings);
        assert_eq!(
            (r.ratio, r.seed_time_mins, r.inactive_mins, r.action),
            (Some(2.0), Some(60), Some(30), ShareAction::Remove)
        );
        // The global values follow the settings.
        settings.default_ratio_limit = Some(3.0);
        assert_eq!(resolve(&s, &settings).ratio, Some(3.0));

        s.set_share_limits(SeedLimits {
            ratio: LimitChoice::Own(0.5),
            seed_time_mins: LimitChoice::Unlimited,
            inactive_mins: LimitChoice::Own(5),
            action: Some(ShareAction::SuperSeed),
        });
        let r = resolve(&s, &settings);
        assert_eq!(
            (r.ratio, r.seed_time_mins, r.inactive_mins, r.action),
            (Some(0.5), None, Some(5), ShareAction::SuperSeed)
        );
        assert_eq!(s.share_limits().seed_time_mins, LimitChoice::Unlimited);
        assert_eq!(s.share_limits().ratio, LimitChoice::Own(0.5));

        // An older seed: its own values or none, never the global ones.
        let old: Seed = serde_json::from_str(
            r#"{"info_hash":"ab","name":"x","total_bytes":1,"folder":"f","torrent_file":"t",
                "added_unix":1,"uploaded_total":0,"paused":false,"kind":"intake","ratio_limit":1.5}"#,
        )
        .unwrap();
        let r = resolve(&old, &settings);
        assert_eq!(
            (r.ratio, r.seed_time_mins, r.inactive_mins),
            (Some(1.5), None, None)
        );
        assert_eq!(r.action, ShareAction::Remove, "the global action");
    }

    #[test]
    fn a_removal_that_did_not_happen_is_queued_again_later() {
        let mut settings = EngineSettings::default();
        settings.share.action = ShareAction::RemoveWithFiles;
        let mut s = seed(Kind::Intake);
        s.set_share_limits(SeedLimits {
            seed_time_mins: LimitChoice::Own(1),
            ..SeedLimits::default()
        });
        s.seeding_secs = 120;
        let mut w = Watch::default();
        let t0 = Instant::now();
        assert!(retry_removal(&mut w, &s, 10, &settings, t0));
        assert_eq!(w.removals, [(s.info_hash.clone(), true)]);
        w.removals.clear();
        // Queued and not over: not again.
        assert!(!retry_removal(&mut w, &s, 10, &settings, t0 + Duration::from_secs(5)));
        // It failed: again a minute later, not before.
        w.removal_over(&s.info_hash, true, t0 + Duration::from_secs(10));
        assert!(!retry_removal(&mut w, &s, 10, &settings, t0 + Duration::from_secs(30)));
        assert!(retry_removal(&mut w, &s, 10, &settings, t0 + Duration::from_secs(71)));
        // A stopping action, or limits no longer reached: nothing to remove.
        w = Watch::default();
        settings.share.action = ShareAction::Stop;
        assert!(!retry_removal(&mut w, &s, 10, &settings, t0));
        settings.share.action = ShareAction::Remove;
        s.seeding_secs = 0;
        assert!(!retry_removal(&mut w, &s, 10, &settings, t0));
        // Air never.
        let mut air = seed(Kind::Air);
        air.seeding_secs = 120;
        assert!(!retry_removal(&mut w, &air, 10, &settings, t0));
    }

    /// Issue #27: the owner's qBittorrent had "serials" at ratio 3 with super seeding and
    /// "Other" following the global limits; a torrent's own limit still wins.
    #[test]
    fn a_limit_comes_from_the_torrent_then_its_category_then_the_global_settings() {
        use crate::store::Category;
        let mut settings = EngineSettings {
            default_ratio_limit: Some(2.0),
            default_seed_time_mins: Some(60),
            ..EngineSettings::default()
        };
        settings.share.action = ShareAction::Stop;
        let mut serials = Category::new("serials", None);
        serials.rules.share = CategoryShare {
            ratio: LimitChoice::Own(3.0),
            seed_time_mins: LimitChoice::Unlimited,
            action: Some(ShareAction::SuperSeed),
            match_all: Some(true),
            ..CategoryShare::default()
        };
        settings.categories = vec![serials, Category::new("Other", None)];
        let mut s = seed(Kind::Intake);
        s.set_share_limits(SeedLimits::default());
        s.category = Some("serials".into());
        let r = resolve(&s, &settings);
        assert_eq!(
            (r.ratio, r.seed_time_mins, r.action, r.match_all),
            (Some(3.0), None, ShareAction::SuperSeed, true)
        );
        assert_eq!(
            r.from,
            Origins {
                ratio: Origin::Category,
                seed_time: Origin::Category,
                inactive: Origin::Global,
                action: Origin::Category,
            }
        );
        // Its own values win.
        s.set_share_limits(SeedLimits {
            ratio: LimitChoice::Own(1.0),
            action: Some(ShareAction::Stop),
            ..SeedLimits::default()
        });
        let r = resolve(&s, &settings);
        assert_eq!((r.ratio, r.action), (Some(1.0), ShareAction::Stop));
        assert_eq!((r.from.ratio, r.from.action), (Origin::Torrent, Origin::Torrent));
        // A category that follows the global settings, and one that is gone.
        s.set_share_limits(SeedLimits::default());
        for category in [Some("Other"), Some("gone"), None] {
            s.category = category.map(str::to_owned);
            let r = resolve(&s, &settings);
            assert_eq!(
                (r.ratio, r.seed_time_mins, r.action, r.match_all),
                (Some(2.0), Some(60), ShareAction::Stop, false),
                "{category:?}"
            );
            assert_eq!(r.from, Origins::default());
        }
        // Air takes nothing of its category.
        let mut air = seed(Kind::Air);
        air.category = Some("serials".into());
        let r = resolve(&air, &settings);
        assert_eq!((r.ratio, r.action, r.match_all), (None, ShareAction::Stop, false));
    }

    #[test]
    fn air_takes_no_global_limit_and_never_removes() {
        let mut settings = EngineSettings::default();
        settings.share.action = ShareAction::RemoveWithFiles;
        settings.share.inactive_mins = Some(1);
        let mut s = seed(Kind::Air);
        s.set_share_limits(SeedLimits::default());
        let r = resolve(&s, &settings);
        assert_eq!(
            (r.ratio, r.seed_time_mins, r.inactive_mins),
            (None, None, None)
        );
        assert_eq!(r.action, ShareAction::Stop);
        s.set_share_limits(SeedLimits {
            ratio: LimitChoice::Own(1.0),
            action: Some(ShareAction::Remove),
            ..SeedLimits::default()
        });
        let r = resolve(&s, &settings);
        assert_eq!((r.ratio, r.action), (Some(1.0), ShareAction::Stop));
        s.share.action = Some(ShareAction::SuperSeed);
        assert_eq!(resolve(&s, &settings).action, ShareAction::SuperSeed);
    }

    #[test]
    fn any_limit_or_all_of_them() {
        let mut s = seed(Kind::Intake);
        s.uploaded_total = 300;
        s.seeding_secs = 10 * 60;
        s.share.idle_secs = 0;
        let mut r = Resolved {
            ratio: Some(2.0),
            seed_time_mins: Some(5),
            inactive_mins: Some(1),
            action: ShareAction::Stop,
            match_all: false,
            from: Origins::default(),
        };
        // Which of the ratio, the seeding time and the inactive time the list names (issue #39).
        let hits = |s: &Seed, r: &Resolved| {
            let h = Given::of(s, 100).hits(r);
            (h.ratio, h.seed_time, h.inactive)
        };
        // Ratio 3.0 of 100 bytes and 10 minutes seeding; never idle.
        assert_eq!(reached(&s, 100, &r), Some(Hit::Ratio));
        assert_eq!(hits(&s, &r), (true, true, false));
        r.match_all = true;
        assert_eq!(reached(&s, 100, &r), None, "not inactive yet");
        assert_eq!(hits(&s, &r), (false, false, false), "none while one is missing");
        s.share.idle_secs = 60;
        assert_eq!(reached(&s, 100, &r), Some(Hit::Ratio));
        assert_eq!(hits(&s, &r), (true, true, true));
        // Unset limits do not count; none set: never.
        r.inactive_mins = None;
        s.share.idle_secs = 0;
        assert_eq!(reached(&s, 100, &r), Some(Hit::Ratio));
        let none = Resolved {
            ratio: None,
            seed_time_mins: None,
            inactive_mins: None,
            ..r
        };
        assert_eq!(reached(&s, 100, &none), None);
        // Nothing selected: the ratio is never reached.
        r.match_all = false;
        r.seed_time_mins = None;
        assert_eq!(reached(&s, 0, &r), None);
        // The inactive time alone.
        let idle = Resolved {
            ratio: None,
            seed_time_mins: None,
            inactive_mins: Some(2),
            ..r
        };
        s.share.idle_secs = 119;
        assert_eq!(reached(&s, 100, &idle), None);
        count_idle(&mut s, 1, false);
        assert_eq!(reached(&s, 100, &idle), Some(Hit::Inactive));
        count_idle(&mut s, 5, true);
        assert_eq!(s.share.idle_secs, 0);
    }

    #[test]
    fn resuming_clears_every_limit_but_keeps_the_action() {
        let mut s = seed(Kind::Intake);
        s.set_share_limits(SeedLimits {
            action: Some(ShareAction::SuperSeed),
            ..SeedLimits::default()
        });
        s.clear_share_limits();
        let l = s.share_limits();
        assert_eq!(l.ratio, LimitChoice::Unlimited);
        assert_eq!(l.seed_time_mins, LimitChoice::Unlimited);
        assert_eq!(l.inactive_mins, LimitChoice::Unlimited);
        assert_eq!(l.action, Some(ShareAction::SuperSeed));
    }

    #[test]
    fn a_torrent_is_slow_after_the_timer() {
        let s = ShareSettings {
            skip_slow: true,
            slow_secs: 60,
            ..ShareSettings::default()
        };
        let mut w = Watch::default();
        let t0 = Instant::now();
        assert!(!w.slow("a", true, (100, 100), &s, t0));
        assert!(!w.slow("a", true, (100, 100), &s, t0 + Duration::from_secs(59)));
        assert!(w.slow("a", true, (100, 100), &s, t0 + Duration::from_secs(60)));
        // Fast again: the timer starts over.
        assert!(!w.slow("a", true, (100, 4096), &s, t0 + Duration::from_secs(61)));
        assert!(!w.slow("a", true, (0, 0), &s, t0 + Duration::from_secs(90)));
        // Paused, or the option off: never slow.
        assert!(!w.slow("a", false, (0, 0), &s, t0 + Duration::from_secs(500)));
        let off = ShareSettings::default();
        assert!(!w.slow("b", true, (0, 0), &off, t0));
        assert!(!w.slow("b", true, (0, 0), &off, t0 + Duration::from_secs(500)));
    }

    #[test]
    fn settings_and_seeds_read_without_the_new_fields() {
        let s: EngineSettings = serde_json::from_str(r#"{"max_active_downloads":2}"#).unwrap();
        assert_eq!(s.share, ShareSettings::default());
        assert_eq!(s.share.action, ShareAction::Stop);
        assert!(!s.share.match_all && !s.share.skip_slow);
        let json = serde_json::to_string(&SeedShare::default()).unwrap();
        assert_eq!(json, "{}");
        let action: ShareAction = serde_json::from_str(r#""remove_with_files""#).unwrap();
        assert_eq!(action, ShareAction::RemoveWithFiles);
        assert!(
            ShareSettings {
                max_active_torrents: Some(0),
                ..ShareSettings::default()
            }
            .validated()
            .is_err()
        );
    }
}
