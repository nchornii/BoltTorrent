//! «Почему медленно?»: why a download is slow or stands, in one sentence, with the one thing that
//! helps where there is one. Worked out from the snapshot alone, without the window: the details
//! draw it (`views/details/why_plate.rs`), a hint of a list may ask for the same words.
//!
//! It says only what is known. When all is well, when its person paused it and when no cause can
//! be named it says nothing. Of two causes that hold at once it names the one that can be helped.
//!
//! What troubles the swarm is a [`Mark`]: the sign in the list and the sentence here are of one
//! reading, so they never disagree.

use std::time::{Duration, Instant};

/// What counts as slow, as at a limit and as a busy disk: the engine's own search for more peers
/// goes by the same.
use bolttorrent_core::slow::{DISK_WAIT_MS, SLOW_BPS, at_limit};

use crate::{
    api::{IntakeLink, Kind, Snapshot, SpeedMode, StateName, Torrent},
    format::duration,
    i18n::{L, Lf, plural, count},
    mark::{self, Mark, Trackers},
    present::{after_colon, engine_text},
    stops::Stop,
    views::speed_menu::kib,
};

const LONG_WAY_SECS: u64 = 10 * 60;
/// Nobody has come in for this long: worth a word (the list of troubles says so of Air too).
const UNREACHED_SECS: u64 = 15 * 60;

/// What is known besides the torrent and the snapshot.
#[derive(Clone, Copy, Debug, Default)]
pub struct World {
    /// Its place among the queued, from 1 (`views::list::sort::queue_numbers`).
    pub place: Option<u32>,
    /// The disk guard's threshold, GB.
    pub guard_gb: u32,
    /// How long a downloaded block waited on average just now until it was written; None: not measured.
    pub disk_wait_ms: Option<u32>,
    /// Unix seconds.
    pub now: u64,
}

/// Whose speed limit it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cap {
    Own,
    Category(String),
    /// Of all the downloads together.
    Common,
    /// The same, while Quiet mode is on.
    Quiet,
    /// The same, in the schedule's hours: until when, if they end.
    Schedule(Option<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// The download session did not start: the engine's reason.
    NoNetwork(String),
    /// Paused with "Pause all", or with the whole session.
    PausedAll,
    PausedSession,
    /// The disk guard stopped it.
    LowDisk { disk: String, gb: u32 },
    /// Its files are checked first, or wait for that: so many are checked at once.
    Checking,
    CheckWaits { at_once: u32 },
    /// It waits its turn: how many are before it (None: not known), how many run at once, and
    /// whether that is the limit of all torrents rather than of downloads.
    Queue { ahead: Option<u32>, at_once: u32, all: bool },
    Limit { kib: u32, of: Cap },
    /// The first minutes: peers are still being found.
    Searching { dht: bool },
    /// The disk is behind: how long a write waits.
    Disk { ms: u32 },
    /// Nobody connected to this computer since the session came up, so long ago.
    Unreached { secs: u64, port: Option<u16> },
    /// The swarm.
    Mark(Mark),
}

/// What helps. The words of its button, and what it does to the torrent it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    NetworkSettings,
    ResumeAll,
    ResumeSession,
    MoveFiles,
    CheckFirst,
    StartNow,
    OwnLimit,
    CategoryLimit(String),
    CommonLimit,
    ScheduleLimit,
    FullSpeed,
    FindAnother,
    AskTrackers,
}

impl Act {
    pub fn label(&self) -> &'static str {
        match self {
            Act::NetworkSettings => L("Network settings", "Настройки сети"),
            Act::ResumeAll => L("Resume all", "Продолжить все"),
            Act::ResumeSession => L("Resume the session", "Продолжить сессию"),
            Act::MoveFiles => L("Move files…", "Перенести файлы…"),
            Act::CheckFirst => L("Check first", "Проверить первой"),
            Act::StartNow => L("Force start", "Запустить вне очереди"),
            Act::OwnLimit | Act::CategoryLimit(_) | Act::CommonLimit | Act::ScheduleLimit => {
                L("Change", "Изменить")
            }
            Act::FullSpeed => L("Full speed", "Полная скорость"),
            Act::FindAnother => L("Find another", "Найти другую"),
            Act::AskTrackers => L("Announce now", "Обновить трекеры"),
        }
    }
}

/// Why `t` is slow or stands; None: it is not, or there is nothing sure to say.
pub fn why(t: &Torrent, s: &Snapshot, w: &World) -> Option<Why> {
    // A file from a link (issue #46) says it all in its own line: it has a server, no swarm.
    if t.error.is_some() || t.direct.is_some() {
        return None;
    }
    if t.kind == Kind::Air || t.finished {
        // Nobody waits for it: only what the list marks is worth a word.
        return mark::mark(t).map(Why::Mark);
    }
    match t.state {
        StateName::WaitingNetwork => match &s.intake_link {
            IntakeLink::Error { reason } => Some(Why::NoNetwork(reason.clone())),
            _ => None,
        },
        StateName::Paused => match Stop::of(t)? {
            _ if crate::present::check_paused(t) => None,
            Stop::All => Some(Why::PausedAll),
            Stop::Session => Some(Why::PausedSession),
            Stop::LowDisk => Some(Why::LowDisk {
                disk: crate::views::fixes::disk_of(&t.folder),
                gb: w.guard_gb,
            }),
            // Its person knows; the button under it says how it goes on.
            Stop::ByHand | Stop::PartFound | Stop::Limit | Stop::Here => None,
        },
        StateName::Checking if t.check_waits() => {
            Some(Why::CheckWaits { at_once: s.settings.behaviour.max_checking })
        }
        StateName::Checking => Some(Why::Checking),
        StateName::Queued => Some(queue(s, w)),
        StateName::Downloading => running(t, s, w),
        _ => None,
    }
}

fn queue(s: &Snapshot, w: &World) -> Why {
    let at_once = s.settings.max_active_downloads;
    let running = s
        .torrents
        .iter()
        .filter(|x| x.kind == Kind::Intake && !x.finished && x.state == StateName::Downloading)
        .count();
    // There is a place among the downloads, so the limit of all torrents holds it.
    let all = s.settings.share.max_active_torrents.filter(|_| running < at_once as usize);
    Why::Queue {
        ahead: w.place.map(|p| p.saturating_sub(1)),
        at_once: all.unwrap_or(at_once),
        all: all.is_some(),
    }
}

fn running(t: &Torrent, s: &Snapshot, w: &World) -> Option<Why> {
    if let Some(limit) = limit(t, s) {
        return Some(limit);
    }
    let mark = mark::mark(t);
    if let Some(m @ Mark::WontFinish { .. }) = mark {
        return Some(Why::Mark(m));
    }
    let unreached = unreached(s, w);
    if t.down_bps == 0 {
        let alone = t.peers_connected == 0;
        // Seeds there are, and nobody can reach this computer: that is what can be helped.
        if alone && t.seeders.is_some_and(|n| n > 0) && unreached.is_some() {
            return unreached;
        }
        if alone && t.running_secs < mark::YOUNG_SECS && Trackers::of(t) != Trackers::Silent {
            let dht = s.settings.intake_dht && !t.private;
            return Some(Why::Searching { dht });
        }
        // A second without a byte is no standing still.
        return (t.stalled_secs >= 60 || mark.is_some()).then(|| Why::Mark(Mark::stands(t)));
    }
    let left = t.selected_bytes.saturating_sub(t.progress_bytes);
    if t.down_bps < SLOW_BPS && left / t.down_bps > LONG_WAY_SECS {
        if let Some(ms) = w.disk_wait_ms.filter(|ms| *ms >= DISK_WAIT_MS) {
            return Some(Why::Disk { ms });
        }
        if unreached.is_some() {
            return unreached;
        }
        if let Some(silent) = mark::silent(t).filter(|_| mark.is_some()) {
            return Some(Why::Mark(silent));
        }
    }
    mark.map(Why::Mark)
}

/// The speed limit it runs at: it has nine tenths of it or more.
fn limit(t: &Torrent, s: &Snapshot) -> Option<Why> {
    if let Some(kib) = t.down_limit_kib.filter(|k| at_limit(t.down_bps, *k)) {
        return Some(Why::Limit { kib, of: Cap::Own });
    }
    let category = t
        .category
        .as_ref()
        .filter(|_| t.down_limit_kib.is_none())
        .and_then(|n| s.settings.categories.iter().find(|c| c.name == *n));
    if let Some((c, kib)) = category
        .and_then(|c| Some((c, c.rules.down_limit_kib?)))
        .filter(|(_, k)| at_limit(t.down_bps, *k))
    {
        return Some(Why::Limit { kib, of: Cap::Category(c.name.clone()) });
    }
    let kib = s.settings.limits_now().1.filter(|k| at_limit(s.down_bps, *k))?;
    let quiet = s.settings.speed_mode == SpeedMode::Quiet && s.settings.alt.down_kib.is_some();
    let of = match &s.settings.schedule_now {
        _ if quiet => Cap::Quiet,
        Some(now) if now.normal.1 != Some(kib) => Cap::Schedule(now.until.clone()),
        _ => Cap::Common,
    };
    // One that gets nothing at all is held by something else.
    (t.down_bps > 0).then_some(Why::Limit { kib, of })
}

/// Nobody has connected to this computer in all the time the session is up. Behind a proxy
/// nobody can, and it is the person's own choice.
fn unreached(s: &Snapshot, w: &World) -> Option<Why> {
    let IntakeLink::Up { listen_port } = s.intake_link else {
        return None;
    };
    let secs = w.now.saturating_sub(s.intake_reach.up_since_unix?);
    (s.intake_reach.incoming == 0 && secs >= UNREACHED_SECS && s.settings.intake_proxy.is_none())
        .then_some(Why::Unreached { secs, port: listen_port })
}

impl Why {
    /// The sentence.
    pub fn text(&self) -> String {
        match self {
            Why::NoNetwork(reason) => {
                let why = reason
                    .strip_prefix("Could not start the download session: ")
                    .unwrap_or(reason);
                let why = after_colon(engine_text(why).trim_end_matches(crate::i18n::STOPS));
                Lf!(
                    "The network did not start: {why}. BoltTorrent keeps trying.",
                    "Сеть не запустилась: {why}. BoltTorrent пробует снова.",
                )
            }
            Why::PausedAll => L(
                "Paused together with all the others.",
                "На паузе вместе с остальными.",
            )
            .to_owned(),
            Why::PausedSession => {
                L("The whole session is paused.", "На паузе вся сессия.").to_owned()
            }
            Why::LowDisk { disk, gb } => Lf!(
                "Less than {gb} GB is free on disk {disk}. It goes on by itself once there is room.",
                "На диске {disk} свободно меньше {gb} ГБ. Загрузка продолжится сама, когда место появится.",
            ),
            Why::Checking => L(
                "Its files are checked first; the download goes on by itself after that.",
                "Сначала проверяются её файлы, потом загрузка продолжится сама.",
            )
            .to_owned(),
            Why::CheckWaits { at_once } => {
                let n = *at_once;
                Lf!(
                    "Waiting for its files to be checked: {n} at a time.",
                    "Ждёт проверки файлов. Одновременно проверяется не больше {n}.",
                )
            }
            Why::Queue { ahead, at_once, all } => {
                let line = match ahead {
                    None => L("Waiting its turn.", "Ждёт своей очереди.").to_owned(),
                    Some(0) => L("Next in the queue.", "Следующая в очереди.").to_owned(),
                    Some(n) => Lf!("Waiting in the queue, {n} before it.", "Ждёт в очереди, перед ней {n}."),
                };
                let n = *at_once;
                let runs = if *all {
                    Lf!(
                        "{torrents_run} at once.",
                        "Одновременно работают не больше {n}.",
                        torrents_run = count(u64::from(n), ["torrent runs", "torrents run"], ["", "", ""]),
                    )
                } else {
                    Lf!(
                        "{n} {download} at once.",
                        "Одновременно {download} {n}.",
                        download = plural(u64::from(n), ["downloads", "download"], ["качается", "качаются", "качаются"]),
                    )
                };
                format!("{line} {runs}")
            }
            Why::Limit { kib: k, of } => {
                // The unit is not broken at its slash (U+FEFF joins, and the font has it).
                let k = kib(*k).replace('/', "/\u{feff}");
                match of {
                    Cap::Own => Lf!("Held by its own limit: {k}.", "Скорость держит её предел: {k}."),
                    Cap::Category(c) => Lf!(
                        "Held by the limit of the category “{c}”: {k}.",
                        "Скорость держит предел категории «{c}»: {k}.",
                    ),
                    Cap::Common => Lf!(
                        "Held by the limit of all downloads together: {k}.",
                        "Скорость держит общий предел: {k} на все загрузки.",
                    ),
                    Cap::Quiet => Lf!(
                        "Quiet mode is on: {k} for all downloads together.",
                        "Включён тихий режим: {k} на все загрузки.",
                    ),
                    Cap::Schedule(Some(until)) => Lf!(
                        "The schedule limits all downloads to {k} until {until}.",
                        "По расписанию до {until} на все загрузки {k}.",
                    ),
                    Cap::Schedule(None) => Lf!(
                        "The schedule limits all downloads to {k}.",
                        "По расписанию на все загрузки {k}.",
                    ),
                }
            }
            Why::Searching { dht: true } => L(
                "Looking for peers: asking the trackers and the DHT.",
                "Ищем пиров: спрашиваем трекеры и DHT.",
            )
            .to_owned(),
            Why::Searching { dht: false } => L(
                "Looking for peers: asking the trackers.",
                "Ищем пиров: спрашиваем трекеры.",
            )
            .to_owned(),
            Why::Disk { ms } => {
                let secs = crate::format::decimal(format!("{:.1}", f64::from(*ms) / 1000.));
                Lf!(
                    "The disk can't keep up: each write waits {secs}\u{a0}s.",
                    "Диск не успевает: каждая запись ждёт {secs}\u{a0}с.",
                )
            }
            Why::Unreached { secs, port } => {
                let d = duration(*secs);
                match port {
                    Some(p) => Lf!(
                        "No peer has connected to you in {d}. Check that port {p} is open in the router.",
                        "За {d} ни один пир не подключился к вам сам. Проверьте, открыт ли порт {p} в роутере.",
                    ),
                    None => Lf!(
                        "No peer has connected to you in {d}. Check the port in the router.",
                        "За {d} ни один пир не подключился к вам сам. Проверьте порт в роутере.",
                    ),
                }
            }
            // How long it stands goes first: the sentence of the mark has it in its title.
            Why::Mark(m @ Mark::Stands { secs, .. }) if *secs >= 300 => {
                let d = duration(*secs);
                Lf!(
                    "Nothing has come for {d}. {text}",
                    "Уже {d} ничего не приходит. {text}",
                    text = m.text(),
                )
            }
            Why::Mark(m) => m.text(),
        }
    }

    pub fn act(&self) -> Option<Act> {
        Some(match self {
            Why::NoNetwork(_) | Why::Unreached { .. } => Act::NetworkSettings,
            Why::PausedAll => Act::ResumeAll,
            Why::PausedSession => Act::ResumeSession,
            Why::LowDisk { .. } => Act::MoveFiles,
            Why::CheckWaits { .. } => Act::CheckFirst,
            Why::Queue { .. } => Act::StartNow,
            Why::Limit { of, .. } => match of {
                Cap::Own => Act::OwnLimit,
                Cap::Category(c) => Act::CategoryLimit(c.clone()),
                Cap::Common => Act::CommonLimit,
                Cap::Quiet => Act::FullSpeed,
                Cap::Schedule(_) => Act::ScheduleLimit,
            },
            Why::Mark(m) => match m {
                Mark::WontFinish { .. } => Act::FindAnother,
                Mark::Stands { alone: true, trackers: Trackers::Answer, seeders: Some(0), .. } => {
                    Act::FindAnother
                }
                Mark::Stands { alone: true, trackers, .. } if *trackers != Trackers::None => {
                    Act::AskTrackers
                }
                Mark::Silent { .. } => Act::AskTrackers,
                Mark::Stands { .. } | Mark::Few { .. } => return None,
            },
            Why::Checking | Why::Searching { .. } | Why::Disk { .. } => return None,
        })
    }

    pub fn icon(&self) -> &'static str {
        match self {
            Why::NoNetwork(_) => "server",
            Why::PausedAll | Why::PausedSession => "circle-pause",
            Why::LowDisk { .. } | Why::Disk { .. } => "hard-drive",
            Why::Checking | Why::CheckWaits { .. } => "scan-search",
            Why::Queue { .. } => "clock",
            Why::Limit { .. } => "gauge",
            Why::Searching { .. } => "search",
            Why::Unreached { .. } => "router",
            Why::Mark(m) => m.icon(),
        }
    }

    /// Whether it is the trouble the list marks `t` with: the same amber sign then.
    pub fn grave(&self, t: &Torrent) -> bool {
        matches!(self, Why::Mark(_)) && mark::mark(t).is_some()
            || matches!(self, Why::NoNetwork(_) | Why::LowDisk { .. })
    }

    /// Read from a speed or a count that goes up and down by the second, not from the state.
    fn of_figures(&self) -> bool {
        matches!(
            self,
            Why::Limit { .. }
                | Why::Searching { .. }
                | Why::Disk { .. }
                | Why::Unreached { .. }
                | Why::Mark(Mark::Stands { .. } | Mark::Few { .. })
        )
    }

    fn same_kind(&self, other: &Why) -> bool {
        use std::mem::discriminant;
        match (self, other) {
            (Why::Mark(a), Why::Mark(b)) => discriminant(a) == discriminant(b),
            _ => discriminant(self) == discriminant(other),
        }
    }
}

/// How long a cause read from figures must hold to appear, and be gone to leave.
const APPEARS: Duration = Duration::from_secs(5);
const LEAVES: Duration = Duration::from_secs(10);

/// The cause as the details show it: a speed that swings round a limit does not make its line
/// come and go. What the state says changes at once.
#[derive(Clone, Debug, Default)]
pub struct Steady {
    hash: String,
    shown: Option<Why>,
    /// Another answer (or none) than the one shown, and since when.
    other: Option<(Option<Why>, Instant)>,
}

impl Steady {
    pub fn settle(&mut self, hash: &str, new: Option<Why>, now: Instant) -> Option<Why> {
        let same = |a: &Option<Why>, b: &Option<Why>| match (a, b) {
            (Some(a), Some(b)) => a.same_kind(b),
            (None, None) => true,
            _ => false,
        };
        // Another torrent: its answer is there at once.
        if self.hash != hash {
            *self = Steady { hash: hash.to_owned(), shown: new, other: None };
            return self.shown.clone();
        }
        if same(&self.shown, &new) {
            self.shown = new;
            self.other = None;
            return self.shown.clone();
        }
        let figures = |w: &Option<Why>| w.as_ref().is_none_or(Why::of_figures);
        let wait = match (figures(&self.shown), figures(&new)) {
            (true, true) if new.is_none() => LEAVES,
            (true, true) => APPEARS,
            // The state changed: what it said is over, what it says now holds.
            _ => Duration::ZERO,
        };
        let since = match &self.other {
            Some((o, at)) if same(o, &new) => *at,
            _ => now,
        };
        if now.saturating_duration_since(since) >= wait {
            self.shown = new;
            self.other = None;
        } else {
            self.other = Some((new, since));
        }
        self.shown.clone()
    }
}

#[cfg(test)]
#[path = "why_tests.rs"]
mod tests;
