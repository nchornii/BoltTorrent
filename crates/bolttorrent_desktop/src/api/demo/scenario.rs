//! What the demo engine is started with (`--scenario`, `--awards`, …): the states of a list that a picture or
//! a test wants.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scenario {
    #[default]
    Normal,
    /// The adapter is gone (for 95 s already).
    Lost,
    /// No torrents, no history.
    Empty,
    /// The engine is still looking for the adapter.
    Starting,
    /// The torrents of Normal, but the daily history is today's alone (the first day).
    FirstDay,
    /// The torrents of Normal with twelve days of history behind them.
    Young,
    /// A first start without an adapter: Empty, and config.toml's default adapter is not
    /// there («Адаптер не выбран», the hints of round 13).
    NoAdapter,
    /// The torrents of Normal with troubles of every kind (round 14, «Что починить»): Air's
    /// port moved and nobody connects, a dead tracker and a silent one, files gone, a full disk.
    Troubles,
    /// Nobody gets into Air since its port moved, and three downloads are in trouble
    /// (`demo/health.rs`).
    Unwell,
    /// As most people have it: downloads and seeds on the regular network, no VPN adapter and
    /// no Air.
    Plain,
    /// Plain with everything that Settings can help with: the port was busy and nobody gets in, the
    /// router keeps silent, the web interface answers only here and has no password, the download
    /// folder's drive is away.
    Unreached,
    /// Four seeds whose long names differ only at the end, and nothing else (round 25: how the
    /// owner's own list looks).
    Few,
    /// Two downloads at a time and five waiting for their turn (`demo/queue.rs`).
    Queue,
    /// Five thousand torrents (`demo/queue.rs`).
    Many,
    /// Torrents all along the road of copies, 0× to 34 000× (`demo/miles.rs`).
    Miles,
    /// Hardly any room left on D:, and many finished downloads on it (`demo/full.rs`).
    Full,
    /// The torrents of Normal while the download session takes a long list (issue #12): it is
    /// up, the first downloads seed, the rest wait for their turn to load.
    Loading,
    /// Downloads waiting for their check, checked in full and quickly, and paused midway in it,
    /// with long names (issues #9 and #10, `demo/checks.rs`).
    Checks,
    /// The torrents of Normal, one download of many files pointed by hand at a folder that holds
    /// a part of them: paused, with "Download the rest here" (issue #14).
    Found,
    /// The downloads of Plain while a long list starts (2.5.0's story): one comes into the session
    /// each second, those that can seed first, while the start counts the list in, then its checks.
    Waking,
    /// The torrents of Normal with every state of the tracker column (issue #36,
    /// `demo/tracker_states.rs`).
    Trackers,
    /// The torrents of Normal, one stopped by each cause there is (issue #39,
    /// `demo/stop_states.rs`).
    Stops,
    /// Downloads on the regular network, one held back by each cause «Почему медленно?» names
    /// (`demo/slow.rs`).
    Slow,
    /// Chosen files of a download checked, each with another result, and such a check under way
    /// (issue #42, `demo/check_files.rs`).
    Chosen,
    /// Files from http(s) links (issue #46, `demo/links.rs`).
    Links,
}

/// What the demo address of the React window chose for the engine itself.
#[derive(Clone, Debug, Default)]
pub struct DemoOptions {
    pub scenario: Scenario,
    /// `reach=none`: Air's session has had no incoming connection.
    pub reach_none: bool,
    /// `--awards`: how far the awards have come, whatever the scenario.
    pub awards: Option<DemoAwards>,
    /// The app settings' theme (`theme=` of the address).
    pub theme: ThemePref,
    /// `--update`: how things stand with a new version (`update::STATES`).
    pub update: Option<&'static str>,
}

/// The states of the awards that no scenario comes to by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoAwards {
    None,
    /// The first one, and nothing else.
    One,
    /// Every award but the secrets.
    Secrets,
    All,
}

impl Scenario {
    pub fn parse(s: &str) -> Option<Scenario> {
        match s {
            "normal" => Some(Scenario::Normal),
            "lost" => Some(Scenario::Lost),
            "empty" => Some(Scenario::Empty),
            "starting" => Some(Scenario::Starting),
            "firstday" => Some(Scenario::FirstDay),
            "young" => Some(Scenario::Young),
            "noadapter" => Some(Scenario::NoAdapter),
            "troubles" => Some(Scenario::Troubles),
            "unwell" => Some(Scenario::Unwell),
            "plain" => Some(Scenario::Plain),
            "unreached" => Some(Scenario::Unreached),
            "few" => Some(Scenario::Few),
            "queue" => Some(Scenario::Queue),
            "many" => Some(Scenario::Many),
            "miles" => Some(Scenario::Miles),
            "full" => Some(Scenario::Full),
            "loading" => Some(Scenario::Loading),
            "checks" => Some(Scenario::Checks),
            "found" => Some(Scenario::Found),
            "waking" => Some(Scenario::Waking),
            "trackers" => Some(Scenario::Trackers),
            "stops" => Some(Scenario::Stops),
            "slow" => Some(Scenario::Slow),
            "chosen" => Some(Scenario::Chosen),
            "links" => Some(Scenario::Links),
            _ => None,
        }
    }

    /// No torrents and no history yet.
    pub(super) fn empty(self) -> bool {
        matches!(self, Scenario::Empty | Scenario::NoAdapter)
    }
}

impl DemoAwards {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "none" => DemoAwards::None,
            "one" => DemoAwards::One,
            "secrets" => DemoAwards::Secrets,
            "all" => DemoAwards::All,
            _ => return None,
        })
    }

    pub(super) fn apply(self, list: &mut [AwardState], now: u64) {
        for (i, s) in list.iter_mut().enumerate() {
            let earned = match self {
                DemoAwards::None => false,
                DemoAwards::One => s.award == Award::FirstCopy,
                DemoAwards::Secrets => !s.secret(),
                DemoAwards::All => true,
            };
            if earned {
                let days = 3 + (i as u64 * 37) % 300;
                s.earned_unix = s.earned_unix.or(Some(now.saturating_sub(days * DAY)));
                s.value = s.value.max(s.target);
            } else {
                // Some of the way, each its own.
                let share = (i as u64 * 37) % 80;
                s.earned_unix = None;
                s.value = s.value.min(s.target / 100 * share + s.target % 100 * share / 100);
            }
            s.seen = true;
        }
    }
}
