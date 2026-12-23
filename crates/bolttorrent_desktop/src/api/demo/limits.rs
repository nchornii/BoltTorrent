//! The demo engine's share limits, queue extras, rate-limit rules and Quiet mode limits: kept
//! and shown, the limits in effect worked out the engine's way (`bolttorrent_core::share`).

use anyhow::bail;

use super::{Call, DemoBackend, State};
use crate::api::{
    AutoAssign, CategoryRules, EngineSettings, Hits, Kind, LimitChoice, Origin, Origins,
    PauseReason, PeerRules, SeedLimits, ShareAction, ShareSettings, ShareTry, StateName, Torrent, TorrentTry,
};

/// The demo's video category: it takes new films by their files, so the editor has something to
/// show; its limits follow the global ones (the demo's downloads keep theirs).
pub(super) fn demo_video_rules() -> CategoryRules {
    CategoryRules {
        auto: AutoAssign {
            names: Vec::new(),
            files: vec!["*.mkv".into(), "*.mp4".into()],
        },
        ..CategoryRules::default()
    }
}

/// The made-up torrents' own choices: downloads follow the global limits unless they have a
/// ratio of their own; Air has none.
pub(super) fn demo_share(intake: bool, ratio: Option<f32>) -> SeedLimits {
    if !intake {
        return SeedLimits {
            ratio: LimitChoice::Unlimited,
            seed_time_mins: LimitChoice::Unlimited,
            inactive_mins: LimitChoice::Unlimited,
            action: None,
        };
    }
    SeedLimits {
        ratio: match ratio {
            Some(r) if (r - 2.0).abs() > 0.01 => LimitChoice::Own(r),
            _ => LimitChoice::Global,
        },
        ..SeedLimits::default()
    }
}

/// A value set from the older calls (`set_ratio`, `set_seed_limits`): its own, or none.
pub(super) fn own_or_none<T>(v: Option<T>) -> LimitChoice<T> {
    v.map_or(LimitChoice::Unlimited, LimitChoice::Own)
}

/// The limits in effect of `t`, from its choices, its category's and the settings (Air takes no
/// global one, nothing from a category, and never removes).
pub(super) fn resolve(t: &mut Torrent, s: &EngineSettings) {
    let air = t.kind == Kind::Air;
    let category = (!air)
        .then(|| s.categories.iter().find(|c| Some(&c.name) == t.category.as_ref()))
        .flatten()
        .map(|c| c.rules.share)
        .unwrap_or_default();
    fn pick<T: Copy>(
        air: bool,
        c: LimitChoice<T>,
        cat: LimitChoice<T>,
        global: Option<T>,
    ) -> (Option<T>, Origin) {
        match (c, cat) {
            (LimitChoice::Own(v), _) => (Some(v), Origin::Torrent),
            (LimitChoice::Unlimited, _) => (None, Origin::Torrent),
            (LimitChoice::Global, _) if air => (None, Origin::Global),
            (LimitChoice::Global, LimitChoice::Own(v)) => (Some(v), Origin::Category),
            (LimitChoice::Global, LimitChoice::Unlimited) => (None, Origin::Category),
            (LimitChoice::Global, LimitChoice::Global) => (global, Origin::Global),
        }
    }
    let mut from = Origins::default();
    (t.ratio_limit, from.ratio) = pick(air, t.share.ratio, category.ratio, s.default_ratio_limit);
    (t.seed_time_limit_mins, from.seed_time) =
        pick(air, t.share.seed_time_mins, category.seed_time_mins, s.default_seed_time_mins);
    (t.inactive_limit_mins, from.inactive) =
        pick(air, t.share.inactive_mins, category.inactive_mins, s.share.inactive_mins);
    let (action, origin) = match (t.share.action, category.action) {
        (Some(a), _) => (a, Origin::Torrent),
        (None, _) if air => (ShareAction::Stop, Origin::Global),
        (None, Some(a)) => (a, Origin::Category),
        (None, None) => (s.share.action, Origin::Global),
    };
    from.action = origin;
    t.share_from = from;
    t.share_action = match action {
        ShareAction::Remove | ShareAction::RemoveWithFiles if air => ShareAction::Stop,
        a => a,
    };
}

/// The limits in effect a finished torrent has reached, worked out by the engine itself.
pub(super) fn hits(t: &Torrent, match_all: bool) -> Hits {
    if !t.finished && t.kind == Kind::Intake {
        return Hits::default();
    }
    let limits = bolttorrent_core::Resolved {
        ratio: t.ratio_limit,
        seed_time_mins: t.seed_time_limit_mins,
        inactive_mins: t.inactive_limit_mins,
        action: t.share_action,
        match_all,
        from: t.share_from,
    };
    let given = bolttorrent_core::Given {
        uploaded: t.uploaded_bytes,
        selected: t.selected_bytes,
        seeding_secs: t.seeding_secs,
        idle_secs: t.idle_secs,
    };
    given.hits(&limits)
}

/// Whether, started, it would stop at its limits at once.
pub(super) fn past(t: &Torrent, match_all: bool) -> bool {
    hits(t, match_all).any() && t.share_action != ShareAction::SuperSeed
}

impl State {
    /// Works the limits in effect out again after the global ones changed.
    pub(super) fn resolve_shares(&mut self) {
        let settings = self.settings.clone();
        for t in &mut self.torrents {
            resolve(&mut t.t, &settings);
        }
    }
}

/// The removing action a finished download is due for, by its ratio.
fn due(t: &Torrent) -> Option<ShareAction> {
    let ratio = t.uploaded_bytes as f64 / t.selected_bytes.max(1) as f64;
    let got = t.ratio_limit.is_some_and(|r| ratio >= f64::from(r) - 0.005);
    (t.kind == Kind::Intake && t.finished && got && t.share_action.removes()).then_some(t.share_action)
}

impl DemoBackend {
    pub(super) fn demo_would_remove_these(&self, limits: Vec<TorrentTry>) -> Call<Vec<(String, bool)>> {
        self.now(|s| {
            let mut out = Vec::new();
            for one in limits {
                let Some(t) = s.torrents.iter().map(|t| &t.t).find(|t| t.info_hash == one.info_hash) else {
                    continue;
                };
                let mut then = Torrent { share: one.limits, ..t.clone() };
                then.category = one.category;
                resolve(&mut then, &s.settings);
                if let Some(a) = due(&then)
                    && due(t) != Some(a)
                {
                    out.push((one.info_hash, a == ShareAction::RemoveWithFiles));
                }
            }
            Ok(out)
        })
    }

    /// As the engine, from what the demo knows: the finished downloads whose ratio got there.
    pub(super) fn demo_would_remove(&self, limits: ShareTry) -> Call<Vec<(String, bool)>> {
        self.now(|s| {
            let mut next = s.settings.clone();
            next.share = limits.share;
            next.default_ratio_limit = limits.ratio;
            next.default_seed_time_mins = limits.seed_time_mins;
            if let Some(list) = limits.categories {
                next.categories = list.iter().map(super::Category::from_core).collect();
            }
            let mut out = Vec::new();
            for t in &s.torrents {
                let mut then = t.t.clone();
                resolve(&mut then, &next);
                if let Some(a) = due(&then)
                    && due(&t.t) != Some(a)
                {
                    out.push((then.info_hash.clone(), a == ShareAction::RemoveWithFiles));
                }
            }
            Ok(out)
        })
    }

    pub(super) fn demo_share_settings(&self, share: ShareSettings) -> Call<()> {
        self.now(|s| {
            if share.max_active_torrents == Some(0) {
                bail!("Maximum active torrents must be at least 1. Leave it empty for no limit");
            }
            s.settings.share = share;
            s.resolve_shares();
            s.emit();
            Ok(())
        })
    }

    pub(super) fn demo_peer_rules(&self, rules: PeerRules) -> Call<()> {
        self.now(|s| {
            s.settings.rules = rules;
            s.emit();
            Ok(())
        })
    }

    pub(super) fn demo_alt_limits(&self, up_kib: Option<u32>, down_kib: Option<u32>) -> Call<()> {
        self.now(|s| {
            s.settings.alt.up_kib = up_kib.filter(|&k| k > 0);
            s.settings.alt.down_kib = down_kib.filter(|&k| k > 0);

            s.emit();
            Ok(())
        })
    }

    pub(super) fn demo_share_limits(&self, hash: &str, limits: SeedLimits) -> Call<()> {
        self.now(|s| {
            let settings = s.settings.clone();
            let t = s.find(hash)?;
            if t.t.kind == Kind::Air
                && matches!(
                    limits.action,
                    Some(ShareAction::Remove | ShareAction::RemoveWithFiles)
                )
            {
                bail!("Air never removes your releases. Choose to stop seeding or super seeding");
            }
            t.t.share = limits;
            resolve(&mut t.t, &settings);
            // Stopped at a limit that was raised or taken off, it seeds on.
            if t.t.state == StateName::Done && !hits(&t.t, settings.share.match_all).any() {
                (t.t.state, t.t.pause_reason) = (StateName::Seeding, None::<PauseReason>);
            }
            s.emit();
            Ok(())
        })
    }
}
