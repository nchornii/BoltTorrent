//! «Здоровье Эфира» (round 14, idea 2) as facts and words: why Air seeds or does not, the checks
//! behind the answer, the last 24 hours and what happened in them. Read from the snapshot, the
//! engine's journal and the session's numbers; `views::dialogs::health` draws it.

use crate::{
    api::{AirHour, EngineEvent, EventKind, Kind, Link, SessionStats, Snapshot, StateName},
    format::{NB, bytes, clock, duration, when},
    i18n::{L, Lang, count, lang, plural},
    present::{after_colon, engine_text, event_for, event_text, human_error},
    trouble::{self, PortMove},
    views::hero::since,
};

/// Nobody has come in: worth a word only after this long (the adapter's tile and Settings say
/// the same).
pub const SETTLED_SECS: u64 = 600;
/// So many whole hours in a row without a visitor after some came: the port may have closed.
const QUIET_HOURS: usize = 6;
const DAY_SECS: u64 = 24 * 3600;
const HOUR: u64 = 3600;
/// How many lines «Что было» has, and how many dead trackers are named one by one.
const STORY: usize = 5;
const TRACKERS: usize = 3;

pub struct Input<'a> {
    pub s: &'a Snapshot,
    pub events: &'a [EngineEvent],
    pub stats: Option<&'a SessionStats>,
    /// No adapter was ever chosen (`AppModel::needs_adapter`).
    pub needs_adapter: bool,
    /// Air's session is paused by the user.
    pub paused: bool,
    pub now: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Calm,
    Amber,
    Red,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub level: Level,
    pub title: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ok,
    Warn,
    Bad,
    /// Not known yet, or nothing to say while Air does not run.
    Idle,
}

/// What a check's button does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    PickAdapter,
    RestorePort(u16),
    /// Off every torrent that has another one (`all`: each of them does).
    RemoveTracker {
        host: String,
        hashes: Vec<String>,
        all: bool,
    },
    AskAgain(Vec<String>),
}

/// A sentence of a check with its own buttons.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub text: String,
    pub acts: Vec<Act>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub key: &'static str,
    pub state: State,
    pub title: &'static str,
    pub value: String,
    pub parts: Vec<Part>,
}

/// A stretch without the adapter, or a change of its address (Air restarts on the new one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loss {
    pub at: u64,
    /// When Air was up again; None: still gone, or never noted (BoltTorrent was closed meanwhile).
    pub back: Option<u64>,
    pub moved: bool,
    pub gone: bool,
}

impl Loss {
    fn secs(&self) -> Option<u64> {
        self.back.map(|b| b.saturating_sub(self.at).max(1))
    }
}

/// Every loss in the journal, the oldest first.
pub fn losses(events: &[EngineEvent], s: &Snapshot) -> Vec<Loss> {
    // The journal is newest first; a stable sort keeps a loss before its return within a second.
    let mut in_time: Vec<&EngineEvent> = events.iter().rev().collect();
    in_time.sort_by_key(|e| e.at_unix);
    let mut out: Vec<Loss> = Vec::new();
    let mut open = false;
    for e in in_time {
        match e.kind {
            EventKind::AdapterLost => {
                out.push(Loss {
                    at: e.at_unix,
                    back: None,
                    moved: e.text.trim() == "Adapter address changed",
                    gone: false,
                });
                open = true;
            }
            EventKind::AdapterBack if open => {
                if let Some(last) = out.last_mut() {
                    last.back = Some(e.at_unix);
                }
                open = false;
            }
            _ => {}
        }
    }
    // Up again without a note of it: BoltTorrent was closed meanwhile, how long it lasted is not
    // known.
    if open
        && !s.link.is_up()
        && let Some(last) = out.last_mut()
    {
        last.gone = true;
    }
    out
}

/// What Air's hour was like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Up,
    /// The session did not run: no adapter, or BoltTorrent was closed.
    Down,
    /// Before BoltTorrent counted the hours.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hour {
    /// When it began.
    pub at: u64,
    pub up: u64,
    pub air: Option<AirHour>,
    pub run: Run,
    /// Nobody came in though Air has been up long enough: this zero is the trouble.
    pub shut: bool,
}

/// The sign of an event: the icon's key, whether its solid twin is drawn, its level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sign {
    pub icon: &'static str,
    pub filled: bool,
    pub level: Level,
}

const LOST: Sign = Sign { icon: "triangle", filled: true, level: Level::Red };
const MOVED: Sign = Sign { icon: "triangle", filled: true, level: Level::Amber };
const NOTE: Sign = Sign { icon: "circle-alert", filled: false, level: Level::Amber };

/// A line of «Что было».
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: u64,
    pub sign: Sign,
    pub text: String,
}

/// The last 24 clock hours; places in them are shares of the whole, 0 to 1.
#[derive(Clone, Debug)]
pub struct Day {
    pub hours: Vec<Hour>,
    /// Where now is in it: the last hour has only begun.
    pub now_x: f32,
    /// The stretches without the adapter and what their tooltips say.
    pub gaps: Vec<(f32, f32, String)>,
    /// Signs of the events, near ones together: the gravest sign, and a line for each.
    pub signs: Vec<(f32, Sign, Vec<String>)>,
    /// The adapter's losses of the day, address changes included.
    pub losses: usize,
}

pub struct Health {
    pub verdict: Verdict,
    pub checks: Vec<Check>,
    pub day: Day,
    pub story: Vec<Line>,
    /// Air's running torrents: whom «Проверить всё снова» asks to announce.
    pub running: Vec<String>,
    /// Nobody has come in since Air started, long enough to say so.
    pub unreached: bool,
}

fn l2(en: String, ru: String) -> String {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
    }
}

/// What the verdict and the checks read, worked out once.
struct Facts<'a> {
    i: &'a Input<'a>,
    /// Air's torrents: all, seeding, checking, in error, paused; their connected peers.
    total: usize,
    seeding: usize,
    checking: usize,
    errored: usize,
    paused: usize,
    peers: u64,
    up_for: Option<u64>,
    moved: Option<PortMove>,
    port: Option<u16>,
    unreached: bool,
    losses: Vec<Loss>,
}

impl<'a> Facts<'a> {
    fn of(i: &'a Input<'a>) -> Self {
        let air = || i.s.torrents.iter().filter(|t| t.kind == Kind::Air);
        let n = |state| air().filter(|t| t.state == state).count();
        let seeding = n(StateName::Seeding);
        let up_for = i
            .s
            .air_reach
            .up_since_unix
            .filter(|_| i.s.link.is_up())
            .map(|t| i.now.saturating_sub(t));
        Facts {
            total: air().count(),
            seeding,
            checking: n(StateName::Checking),
            errored: n(StateName::Error),
            paused: n(StateName::Paused),
            peers: air().map(|t| u64::from(t.peers_connected)).sum(),
            unreached: i.s.air_reach.incoming == 0
                && seeding > 0
                && up_for.is_some_and(|t| t > SETTLED_SECS),
            up_for,
            moved: trouble::port_moved(i.s, Kind::Air),
            port: match i.s.link {
                Link::Up { listen_port, .. } => listen_port,
                _ => None,
            },
            losses: losses(i.events, i.s),
            i,
        }
    }

    /// Nothing is seeded because the user stopped it. One paused torrent among broken ones is
    /// not that.
    fn all_paused(&self) -> bool {
        self.seeding + self.checking == 0
            && (self.i.paused || self.paused > 0 && self.errored == 0)
    }

    /// Whole hours in a row without a visitor up to now, Air running all the while.
    fn quiet_hours(&self) -> usize {
        let hours = &self.i.s.air_reach.hours;
        if hours[23].is_some_and(|h| h.incoming > 0) {
            return 0;
        }
        hours[..23]
            .iter()
            .rev()
            .take_while(|h| h.is_some_and(|h| h.incoming == 0 && h.up_secs > 3300))
            .count()
    }

    /// The adapter's losses that touch the last 24 hours.
    fn of_the_day(&self) -> Vec<Loss> {
        let from = self.i.now.saturating_sub(DAY_SECS);
        self.losses
            .iter()
            .filter(|l| l.gone || l.back.unwrap_or(l.at) >= from)
            .copied()
            .collect()
    }
}

impl Health {
    pub fn of(i: &Input) -> Health {
        let f = Facts::of(i);
        Health {
            verdict: verdict(&f),
            checks: vec![
                adapter(&f),
                protection(&f),
                incoming(&f),
                port(&f),
                trackers(&f),
                outgoing(&f),
            ],
            day: day(&f),
            story: story(&f),
            running: i
                .s
                .torrents
                .iter()
                .filter(|t| t.kind == Kind::Air && t.state == StateName::Seeding)
                .map(|t| t.info_hash.clone())
                .collect(),
            unreached: f.unreached,
        }
    }
}

// ---- the verdict ---------------------------------------------------------------------------

fn verdict(f: &Facts) -> Verdict {
    let say = |level, title: String, text: String| Verdict { level, title, text };
    let s = f.i.s;
    if f.i.needs_adapter {
        return say(
            Level::Red,
            L("Air has no adapter yet", "У Эфира ещё нет адаптера").to_owned(),
            L(
                "Air seeds only through a VPN adapter. Choose one, and it starts.",
                "Эфир раздаёт только через адаптер VPN. Выберите его, и раздача начнётся.",
            )
            .to_owned(),
        );
    }
    match &s.link {
        Link::Starting { .. } => {
            return say(
                Level::Calm,
                L("Air is starting", "Эфир запускается").to_owned(),
                L("Looking for the adapter…", "Ищем адаптер…").to_owned(),
            );
        }
        Link::Waiting { reason, .. } => {
            let gone = f
                .losses
                .last()
                .filter(|l| l.gone)
                .map(|l| duration(f.i.now.saturating_sub(l.at)));
            let reason = engine_text(reason);
            let reason = reason.trim_end_matches('.');
            let lasts = match (gone, lang()) {
                (Some(d), Lang::En) => format!(", for {d} now"),
                (Some(d), Lang::Ru) => format!(", уже {d}"),
                (None, _) => String::new(),
            };
            let then = L(
                "Air goes on by itself once it is back; nothing goes out past the VPN.",
                "Вернётся — Эфир продолжит сам; мимо VPN ничего не уходит.",
            );
            return say(
                Level::Red,
                L("Air is stopped: the adapter is gone", "Эфир стоит: адаптера нет").to_owned(),
                format!("{reason}{lasts}. {then}"),
            );
        }
        Link::Up { .. } => {}
    }
    if f.total == 0 {
        return say(
            Level::Calm,
            L("Nothing to seed yet", "Раздавать пока нечего").to_owned(),
            L(
                "The adapter works, but there are no torrents in Air.",
                "Адаптер работает, но в Эфире нет ни одной раздачи.",
            )
            .to_owned(),
        );
    }
    if f.seeding == 0 {
        if f.all_paused() {
            return say(
                Level::Amber,
                L("Air is paused", "Эфир на паузе").to_owned(),
                L(
                    "The adapter works; the torrents were stopped by you. Resume them, and seeding goes on.",
                    "Адаптер работает, раздачи остановлены вами. Продолжите их, и отдача пойдёт.",
                )
                .to_owned(),
            );
        }
        if f.checking > 0 {
            return say(
                Level::Calm,
                L("Checking the files", "Идёт проверка файлов").to_owned(),
                L(
                    "Seeding starts once they are checked.",
                    "Раздача начнётся, когда файлы будут проверены.",
                )
                .to_owned(),
            );
        }
        let why = if f.errored > 0 {
            let n = count(
                f.errored as u64,
                ["torrent has", "torrents have"],
                ["раздачи", "раздач", "раздач"],
            );
            l2(
                format!("The adapter works, but {n} an error. «Errors» over the list shows them."),
                format!("Адаптер работает, но у {n} ошибка. Их покажет фильтр «Ошибки»."),
            )
        } else {
            L(
                "The adapter works, but every torrent has reached its limit.",
                "Адаптер работает, но все раздачи дошли до своих пределов.",
            )
            .to_owned()
        };
        return say(
            Level::Amber,
            L("Nothing is being seeded", "Сейчас ничего не раздаётся").to_owned(),
            why,
        );
    }
    let up_for = f.up_for.unwrap_or(0);
    if f.unreached {
        let d = duration(up_for);
        let lead = l2(
            format!("Only peers with an open port get anything: not one came in for {d}."),
            format!("Раздача идёт только тем, у кого открыт порт: за {d} ни одного входящего."),
        );
        if let Some(m) = f.moved {
            return say(
                Level::Red,
                L("Peers can't connect to Air", "Пиры не могут подключиться к Эфиру").to_owned(),
                l2(
                    format!(
                        "{lead} Most likely the VPN still forwards the old port {}, while Air listens on {}.",
                        m.wanted, m.now
                    ),
                    format!(
                        "{lead} Скорее всего, VPN пробрасывает старый порт {}, а Эфир слушает {}.",
                        m.wanted, m.now
                    ),
                ),
            );
        }
        let port = f.port.map_or_else(String::new, |p| format!(" {p}"));
        let why = if s.air_reach.private_address {
            l2(
                format!("The adapter's address is a private one: the VPN has to forward port{port} to this computer."),
                format!("Адрес у адаптера частный: нужно, чтобы VPN пробрасывал порт{port} на этот компьютер."),
            )
        } else {
            l2(
                format!("Check that port{port} is open on the VPN's side."),
                format!("Проверьте, открыт ли порт{port} на стороне VPN."),
            )
        };
        return say(
            Level::Red,
            L("Nobody connects to Air", "К Эфиру никто не подключается").to_owned(),
            format!("{lead} {why}"),
        );
    }
    let bad = trouble::bad_trackers(s, Kind::Air);
    let (answer, asked) = trouble::trackers_answering(s, Kind::Air);
    if asked > 0 && answer == 0 {
        return say(
            Level::Amber,
            L("The trackers don't answer", "Трекеры не отвечают").to_owned(),
            L(
                "Air seeds to those already connected; new peers hardly find it without the trackers.",
                "Эфир раздаёт тем, кто уже подключён; новые пиры без трекеров его почти не найдут.",
            )
            .to_owned(),
        );
    }
    let quiet = f.quiet_hours();
    if quiet >= QUIET_HOURS && s.air_reach.incoming > 0 {
        let d = duration(quiet as u64 * HOUR);
        return say(
            Level::Amber,
            L("Nobody has come in for long", "Давно никто не подключался").to_owned(),
            l2(
                format!("Peers used to connect by themselves, but none has for more than {d}. If that goes on, check the port on the VPN's side."),
                format!("Раньше пиры подключались сами, но уже больше {d} — никто. Если так и останется, проверьте порт на стороне VPN."),
            ),
        );
    }
    if s.air_reach.incoming == 0 {
        if let Some(m) = f.moved {
            return say(
                Level::Amber,
                L("Air's port has changed", "Порт Эфира сменился").to_owned(),
                l2(
                    format!("Port {} was busy, so Air listens on {}. If the VPN forwards the old one, peers won't get in.", m.wanted, m.now),
                    format!("Порт {} был занят, и Эфир слушает {}. Если VPN пробрасывает старый, пиры не подключатся.", m.wanted, m.now),
                ),
            );
        }
        return say(
            Level::Calm,
            L("Air has just started", "Эфир недавно запущен").to_owned(),
            l2(
                format!("It has run for {}. Whether peers get in shows after 10 minutes.", duration(up_for)),
                format!("Работает {}. Подключаются ли к нему пиры, будет видно через 10 минут.", duration(up_for)),
            ),
        );
    }
    if bad.iter().any(|b| !b.others_answer) {
        return say(
            Level::Amber,
            L("Air seeds, but a tracker is silent", "Эфир раздаёт, но не все трекеры отвечают").to_owned(),
            L(
                "Some torrents have no other tracker that answers: new peers hardly find them.",
                "У части раздач другого живого трекера нет: новые пиры их почти не найдут.",
            )
            .to_owned(),
        );
    }
    let n = s.air_reach.incoming;
    say(
        Level::Calm,
        L("All is well with Air", "С Эфиром всё в порядке").to_owned(),
        l2(
            format!(
                "Seeding {}, {} connected; peers came in by themselves {}.",
                count(f.seeding as u64, ["torrent", "torrents"], ["", "", ""]),
                count(f.peers, ["peer", "peers"], ["", "", ""]),
                count(n, ["time", "times"], ["", "", ""]),
            ),
            format!(
                "Раздаётся {}, на связи {}; пиры сами подключались {}.",
                count(f.seeding as u64, ["", ""], ["торрент", "торрента", "торрентов"]),
                count(f.peers, ["", ""], ["пир", "пира", "пиров"]),
                count(n, ["", ""], ["раз", "раза", "раз"]),
            ),
        ),
    )
}

// ---- the checks ----------------------------------------------------------------------------

fn plain(text: String) -> Vec<Part> {
    vec![Part { text, acts: Vec::new() }]
}

fn not_running(key: &'static str, title: &'static str) -> Check {
    Check {
        key,
        state: State::Idle,
        title,
        value: "—".to_owned(),
        parts: plain(L("Air is not running", "Эфир не работает").to_owned()),
    }
}

fn adapter(f: &Facts) -> Check {
    let (state, value, parts) = match &f.i.s.link {
        Link::Up { adapter, address, .. } => {
            let value = f.i.s.air_reach.up_since_unix.map_or_else(
                || L("works", "работает").to_owned(),
                |t| format!("{} {}", L("works since", "работает с"), since(t, f.i.now)),
            );
            (State::Ok, value, plain(format!("{adapter} · {address}")))
        }
        Link::Starting { adapter, .. } => {
            (State::Idle, L("looking for it", "ищем").to_owned(), plain(adapter.clone()))
        }
        Link::Waiting { reason, .. } => {
            let gone = f.losses.last().filter(|l| l.gone);
            let value = match gone.map(|l| duration(f.i.now.saturating_sub(l.at))) {
                Some(d) => l2(format!("gone for {d}"), format!("нет уже {d}")),
                None if f.i.needs_adapter => L("not chosen", "не выбран").to_owned(),
                None => L("not there", "нет").to_owned(),
            };
            let part = Part {
                text: engine_text(reason),
                acts: vec![Act::PickAdapter],
            };
            (State::Bad, value, vec![part])
        }
    };
    Check {
        key: "adapter",
        state,
        title: L("Adapter", "Адаптер"),
        value,
        parts,
    }
}

/// How often the kill switch worked in the last day. Every loss stops Air's session first
/// (`Engine::check_link`), and its sockets are bound to the adapter: nothing goes past it.
fn protection(f: &Facts) -> Check {
    let day = f.of_the_day();
    let n = day.len() as u64;
    let value = if n == 0 {
        L("was not needed", "не понадобилась").to_owned()
    } else {
        l2(
            format!("{} in 24 h", count(n, ["time", "times"], ["", "", ""])),
            format!("{} за сутки", count(n, ["", ""], ["раз", "раза", "раз"])),
        )
    };
    let text = if n == 0 {
        L(
            "The adapter never went in the last 24 hours. If it does, Air stops at once: nothing goes out past the VPN",
            "За сутки адаптер не пропадал. Пропадёт — Эфир сразу встанет: мимо VPN раздача не идёт",
        )
        .to_owned()
    } else {
        let end = match (n, lang()) {
            (1, Lang::En) => "Air stopped: nothing went out past the VPN",
            (1, Lang::Ru) => "Эфир вставал: мимо VPN раздача не шла",
            (_, Lang::En) => "Air stopped each time: nothing went out past the VPN",
            (_, Lang::Ru) => "Эфир каждый раз вставал: мимо VPN раздача не шла",
        };
        format!("{}. {end}", tell(&day))
    };
    Check {
        key: "protection",
        state: State::Ok,
        title: L("Kill switch", "Защита"),
        value,
        parts: plain(text),
    }
}

/// «Адаптер пропадал в 03:02 на 6 мин и в 11:19 на 40 с, в 14:33 сменил адрес».
fn tell(day: &[Loss]) -> String {
    let (moves, drops): (Vec<&Loss>, Vec<&Loss>) = day.iter().partition(|l| l.moved);
    let at = |l: &Loss| l2(format!("at {}", clock(l.at, false)), format!("в{NB}{}", clock(l.at, false)));
    let one = |l: &Loss| {
        let lasted = match (l.secs(), l.gone, lang()) {
            (Some(s), _, Lang::En) => format!(" for {}", duration(s)),
            (Some(s), _, Lang::Ru) => format!(" на {}", duration(s)),
            (None, true, Lang::En) => " and is still gone".to_owned(),
            (None, true, Lang::Ru) => " и ещё не вернулся".to_owned(),
            (None, false, _) => String::new(),
        };
        format!("{}{lasted}", at(l))
    };
    let and = L(" and ", " и ");
    let listed = |v: &[String]| match v {
        [] => String::new(),
        [a] => a.clone(),
        [a @ .., last] => format!("{}{and}{last}", a.join(", ")),
    };
    let mut out = String::new();
    if !drops.is_empty() {
        let went = L("The adapter went", "Адаптер пропадал");
        if drops.len() <= 3 {
            let all: Vec<String> = drops.iter().map(|l| one(l)).collect();
            out = format!("{went} {}", listed(&all));
        } else {
            let times = drops.len() as u64;
            let whole = duration(drops.iter().filter_map(|l| l.secs()).sum());
            let last = one(drops[drops.len() - 1]);
            out = l2(
                format!("{went} {times} times, {whole} in all, last {last}"),
                format!(
                    "{went} {}, всего на {whole}, последний раз {last}",
                    count(times, ["", ""], ["раз", "раза", "раз"])
                ),
            );
        }
    }
    if let Some(last) = moves.last() {
        let changed = match (moves.len() as u64, lang()) {
            (1, Lang::En) => format!("changed its address {}", at(last)),
            (1, Lang::Ru) => format!("{} сменил адрес", at(last)),
            (n, Lang::En) => format!("changed its address {n} times"),
            (n, Lang::Ru) => format!("{} менял адрес", count(n, ["", ""], ["раз", "раза", "раз"])),
        };
        out = if out.is_empty() {
            format!("{} {changed}", L("The adapter", "Адаптер"))
        } else {
            format!("{out}, {changed}")
        };
    }
    out
}

fn incoming(f: &Facts) -> Check {
    let title = L("Incoming", "Входящие");
    let reach = &f.i.s.air_reach;
    let (Some(up_for), Some(up_since)) = (f.up_for, reach.up_since_unix) else {
        return not_running("incoming", title);
    };
    let n = reach.incoming;
    let (state, value, text) = if n > 0 {
        let hour = reach.hours[23].map(|h| h.incoming).filter(|h| *h > 0);
        let lately = hour.map_or_else(String::new, |h| {
            l2(format!(". {h} in this hour"), format!(". В этом часу — {h}"))
        });
        (
            State::Ok,
            format!("{n} {} {}", L("since", "с"), since(up_since, f.i.now)),
            format!(
                "{}{lately}",
                L("Peers connect to you by themselves: the port is open", "Пиры подключаются к вам сами: порт открыт")
            ),
        )
    } else {
        let value = l2(format!("0 in {}", duration(up_for)), format!("0 за {}", duration(up_for)));
        if f.unreached {
            let before = before(f, up_since).map_or_else(String::new, |h| {
                let at = clock(up_since, false);
                l2(format!(". Before {at} it was {h} an hour"), format!(". До {at} — {h} за час"))
            });
            (
                State::Bad,
                value,
                format!(
                    "{}{before}",
                    L("Not a single peer has connected to you by itself", "Ни один пир не подключился к вам сам")
                ),
            )
        } else if f.seeding == 0 {
            (
                State::Idle,
                value,
                L("Nothing is being seeded, so nobody comes", "Ничего не раздаётся, поэтому никто и не приходит").to_owned(),
            )
        } else {
            (
                State::Idle,
                value,
                L("Air started a short while ago: peers are still finding it", "Эфир запущен недавно: пиры ещё находят его").to_owned(),
            )
        }
    };
    Check {
        key: "incoming",
        state,
        title,
        value,
        parts: plain(text),
    }
}

/// How many came in during the last whole hour Air ran before this session, when some did.
fn before(f: &Facts, up_since: u64) -> Option<u64> {
    let first = f.i.now / HOUR - 23;
    let at = (up_since / HOUR).checked_sub(first)? as usize;
    f.i.s.air_reach.hours[..at.min(24)]
        .iter()
        .rev()
        .flatten()
        .find(|h| h.up_secs > 0)
        .map(|h| h.incoming)
        .filter(|n| *n > 0)
}

/// The port Air listens on. Whether it is open from outside is not asked of anyone: the
/// incoming count is what tells.
fn port(f: &Facts) -> Check {
    let title = L("Port", "Порт");
    let Some(now) = f.port else {
        return not_running("port", title);
    };
    let reached = f.i.s.air_reach.incoming > 0;
    let (state, value, part) = match f.moved {
        Some(m) => (
            if f.unreached {
                State::Bad
            } else if reached {
                State::Ok
            } else {
                State::Warn
            },
            l2(format!("{now} instead of {}", m.wanted), format!("{now} вместо {}", m.wanted)),
            Part {
                text: l2(
                    format!("Port {0} was busy at the start, so Air took {now}. If the VPN forwards {0}, go back to it", m.wanted),
                    format!("При запуске порт {0} был занят, Эфир взял {now}. Если VPN пробрасывает {0}, верните его", m.wanted),
                ),
                acts: vec![Act::RestorePort(m.wanted)],
            },
        ),
        None => (
            if f.unreached { State::Warn } else { State::Ok },
            now.to_string(),
            Part {
                text: L(
                    "Air listens on it. This is the port the VPN has to forward",
                    "Эфир слушает его. Этот порт и должен пробрасывать VPN",
                )
                .to_owned(),
                acts: Vec::new(),
            },
        ),
    };
    Check {
        key: "port",
        state,
        title,
        value,
        parts: vec![part],
    }
}

fn trackers(f: &Facts) -> Check {
    let title = L("Trackers", "Трекеры");
    if !f.i.s.link.is_up() {
        return not_running("trackers", title);
    }
    let bad = trouble::bad_trackers(f.i.s, Kind::Air);
    let (ok, all) = trouble::trackers_answering(f.i.s, Kind::Air);
    if all == 0 {
        return Check {
            key: "trackers",
            state: State::Idle,
            title,
            value: "—".to_owned(),
            parts: plain(
                L("None has been asked yet", "Ни один ещё не спрошен").to_owned(),
            ),
        };
    }
    let value = l2(
        format!("{ok} of {all} answer"),
        format!("{ok} из {all} {}", plural(ok as u64, ["", ""], ["отвечает", "отвечают", "отвечают"])),
    );
    let mut parts: Vec<Part> = bad
        .iter()
        .take(TRACKERS)
        .map(|b| {
            let n = b.hashes.len() as u64;
            let whose = l2(
                format!("on {}", count(n, ["torrent", "torrents"], ["", "", ""])),
                format!("у {}", count(n, ["", ""], ["раздачи", "раздач", "раздач"])),
            );
            // The engine keeps a private torrent's only tracker, and without any a public one
            // would be found through DHT alone: it stays there.
            let spare: Vec<String> = b
                .hashes
                .iter()
                .filter(|h| {
                    f.i.s
                        .torrents
                        .iter()
                        .any(|t| t.info_hash == **h && t.trackers.len() > 1)
                })
                .cloned()
                .collect();
            let mut acts = Vec::new();
            if !spare.is_empty() {
                acts.push(Act::RemoveTracker {
                    host: b.host.clone(),
                    all: spare.len() == b.hashes.len(),
                    hashes: spare,
                });
            }
            acts.push(Act::AskAgain(b.hashes.clone()));
            Part {
                text: format!("{}: {}, {whose}", b.host, after_colon(&human_error(&b.error))),
                acts,
            }
        })
        .collect();
    let rest = bad.len().saturating_sub(TRACKERS) as u64;
    if rest > 0 {
        parts.extend(plain(l2(
            format!("And {rest} more; each torrent's are on its Trackers tab"),
            format!("И ещё {rest}; свои у каждой раздачи — на вкладке «Трекеры»"),
        )));
    }
    if parts.is_empty() {
        parts = plain(
            L("All of them know about your torrents", "Все они знают о ваших раздачах").to_owned(),
        );
    }
    Check {
        key: "trackers",
        state: match (bad.is_empty(), ok) {
            (true, _) => State::Ok,
            (false, 0) => State::Bad,
            (false, _) => State::Warn,
        },
        title,
        value,
        parts,
    }
}

/// The connections we make. The session's numbers count both networks together and are said to.
fn outgoing(f: &Facts) -> Check {
    let title = L("Outgoing", "Исходящие");
    if !f.i.s.link.is_up() {
        return not_running("outgoing", title);
    }
    let value = count(f.peers, ["peer", "peers"], ["пир", "пира", "пиров"]);
    let Some(s) = f.i.stats else {
        return Check {
            key: "outgoing",
            state: State::Idle,
            title,
            value,
            parts: plain(L("Counting…", "Считаем…").to_owned()),
        };
    };
    let made = |name: &str, c: &crate::api::ConnStat| {
        l2(
            format!("{name} {} of {} succeeded", c.successes, c.attempts),
            format!("{name} {} из {} удачно", c.successes, c.attempts),
        )
    };
    let mut facts = Vec::new();
    if s.tcp.attempts > 0 || s.utp.attempts == 0 {
        facts.push(made("TCP", &s.tcp));
    }
    if s.utp.attempts > 0 {
        facts.push(made("uTP", &s.utp));
    }
    facts.push(match &s.dht {
        Some(d) => format!(
            "DHT {}",
            count(u64::from(d.nodes), ["node", "nodes"], ["узел", "узла", "узлов"])
        ),
        None => L("DHT off", "DHT выключен").to_owned(),
    });
    let (tries, good) = (s.tcp.attempts + s.utp.attempts, s.tcp.successes + s.utp.successes);
    Check {
        key: "outgoing",
        // Dozens of tries and not one through: something stops them all.
        state: if tries >= 50 && good == 0 { State::Warn } else { State::Ok },
        title,
        value,
        parts: plain(format!(
            "{}: {}",
            L("We connect to peers ourselves, both networks together", "Сами подключаемся к пирам, обе сети вместе"),
            facts.join(", ")
        )),
    }
}

// ---- the day and the story -----------------------------------------------------------------

fn day(f: &Facts) -> Day {
    let i = f.i;
    let start = (i.now / HOUR).saturating_sub(23) * HOUR;
    let end = start + DAY_SECS;
    let x = |t: u64| (t.clamp(start, end) - start) as f32 / DAY_SECS as f32;
    let up_since = i.s.air_reach.up_since_unix.filter(|_| i.s.link.is_up());
    let hours: Vec<Hour> = (0..24)
        .map(|h| {
            let at = start + h as u64 * HOUR;
            let up = i
                .s
                .torrents
                .iter()
                .filter(|t| t.kind == Kind::Air)
                .filter_map(|t| t.up_hours.get(h))
                .sum();
            let air = i.s.air_reach.hours[h];
            let ran = up > 0
                || air.is_some_and(|a| a.up_secs > 0 || a.incoming > 0)
                || up_since.is_some_and(|t| t < at + HOUR);
            let run = match (ran, air) {
                (true, _) => Run::Up,
                (false, Some(_)) => Run::Down,
                (false, None) => Run::Unknown,
            };
            let shut = f.unreached
                && air.is_some_and(|a| a.incoming == 0)
                && up_since.is_some_and(|t| t < at + HOUR);
            Hour {
                at,
                up,
                air,
                run,
                shut,
            }
        })
        .collect();

    let in_day: Vec<Loss> = f
        .losses
        .iter()
        .filter(|l| l.gone || l.back.unwrap_or(l.at) >= start)
        .copied()
        .collect();
    let gaps = in_day
        .iter()
        .map(|l| {
            let to = if l.gone { i.now } else { l.back.unwrap_or(l.at) };
            let when = if l.gone || l.back.is_none() {
                clock(l.at, false)
            } else {
                format!("{}–{}", clock(l.at, false), clock(to, false))
            };
            (x(l.at), x(to), format!("{when} · {}", loss_text(l, i)))
        })
        .collect();

    // Signs nearer than an hour share one: they would cover each other.
    let mut told: Vec<(u64, Sign, String)> = in_day
        .iter()
        .filter(|l| l.at >= start)
        .map(|l| (l.at, if l.moved { MOVED } else { LOST }, loss_text(l, i)))
        .collect();
    told.extend(
        notes(i)
            .filter(|e| e.at_unix >= start)
            .map(|e| (e.at_unix, NOTE, event_text(e))),
    );
    told.sort_by_key(|(at, _, _)| *at);
    let mut signs: Vec<(u64, Sign, Vec<String>)> = Vec::new();
    for (at, sign, text) in told {
        let line = format!("{} · {text}", clock(at, false));
        match signs.last_mut().filter(|(first, _, _)| at - *first < HOUR) {
            Some((_, s, lines)) => {
                if rank(sign) > rank(*s) {
                    *s = sign;
                }
                lines.push(line);
            }
            None => signs.push((at, sign, vec![line])),
        }
    }
    Day {
        hours,
        now_x: x(i.now),
        gaps,
        signs: signs.into_iter().map(|(at, s, l)| (x(at), s, l)).collect(),
        losses: f.of_the_day().len(),
    }
}

fn rank(s: Sign) -> u8 {
    u8::from(s.filled) + 2 * u8::from(s.level == Level::Red)
}

/// The journal's port, session and tracker troubles of Air, newest first.
fn notes<'a>(i: &'a Input) -> impl Iterator<Item = &'a EngineEvent> {
    let kind_of = |h: &str| i.s.torrents.iter().find(|t| t.info_hash == h).map(|t| t.kind);
    i.events.iter().filter(move |e| {
        matches!(
            e.kind,
            EventKind::PortFallback | EventKind::SessionError | EventKind::TrackerError
        ) && event_for(e, Kind::Air, kind_of)
    })
}

fn loss_text(l: &Loss, i: &Input) -> String {
    let name = match i.s.link.adapter() {
        "" => L("The adapter", "Адаптер"),
        n => n,
    };
    if l.moved {
        return match (l.secs(), lang()) {
            (Some(s), Lang::En) => format!("The adapter changed its address: Air restarted in {}", duration(s)),
            (Some(s), Lang::Ru) => format!("Адаптер сменил адрес: Эфир перезапущен за {}", duration(s)),
            (None, Lang::En) => "The adapter changed its address".to_owned(),
            (None, Lang::Ru) => "Адаптер сменил адрес".to_owned(),
        };
    }
    match (l.secs(), l.gone, lang()) {
        (Some(s), _, Lang::En) => format!("{name} went for {}, back by itself", duration(s)),
        (Some(s), _, Lang::Ru) => format!("{name} пропал на {}, вернулся сам", duration(s)),
        (None, true, Lang::En) => format!("{name} went and is not back yet"),
        (None, true, Lang::Ru) => format!("{name} пропал и ещё не вернулся"),
        (None, false, Lang::En) => format!("{name} went"),
        (None, false, Lang::Ru) => format!("{name} пропадал"),
    }
}

fn story(f: &Facts) -> Vec<Line> {
    let i = f.i;
    let mut lines: Vec<Line> = f
        .losses
        .iter()
        .map(|l| Line {
            at: l.at,
            sign: if l.moved { MOVED } else { LOST },
            text: loss_text(l, i),
        })
        .collect();
    // A dead tracker writes the same line every half hour: its latest one speaks for all.
    let mut said: Vec<String> = Vec::new();
    for e in notes(i) {
        let text = event_text(e);
        if !said.contains(&text) {
            lines.push(Line {
                at: e.at_unix,
                sign: NOTE,
                text: text.clone(),
            });
            said.push(text);
        }
    }
    lines.sort_by_key(|l| std::cmp::Reverse(l.at));
    lines.truncate(STORY);
    lines
}

/// The time of a line: the clock today, yesterday's with its day, else the date.
pub fn line_time(at: u64, now: u64) -> String {
    let (day, time) = (when(at, now), clock(at, false));
    if day == time { time } else { format!("{day}, {time}") }
}

/// What an hour's column of «Отдача» and «Входящие», and its stretch of the strip say.
pub fn hour_tip(h: &Hour, row: Row) -> String {
    let span = format!("{}–{}", clock(h.at, false), clock(h.at + HOUR, false));
    let stood = || L("Air was not running", "Эфир не работал").to_owned();
    let unknown = || {
        L("no data: not counted before this version", "нет данных: до этой версии не считали").to_owned()
    };
    let what = match (row, h.run) {
        (Row::Adapter, Run::Up) => L("the adapter worked", "адаптер работал").to_owned(),
        (Row::Adapter, Run::Unknown) => unknown(),
        (_, Run::Down) => stood(),
        (Row::Up, _) => l2(format!("{} sent", bytes(h.up)), format!("отдано {}", bytes(h.up))),
        (Row::In, _) => match h.air {
            Some(a) => l2(
                format!("{} came in", count(a.incoming, ["peer", "peers"], ["", "", ""])),
                count(a.incoming, ["", ""], ["входящее", "входящих", "входящих"]),
            ),
            None => unknown(),
        },
    };
    format!("{span} · {what}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Adapter,
    Up,
    In,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{
            Backend as _, Torrent, Tracker,
            demo::{DemoBackend, DemoOptions},
        },
        views::list::sort::tests::torrent,
    };

    const NOW: u64 = 1_765_800_000;

    fn snap() -> Snapshot {
        let demo = DemoBackend::without_clock(DemoOptions::default());
        let mut s = futures::FutureExt::now_or_never(demo.snapshot())
            .expect("the demo answers at once")
            .unwrap();
        s.torrents = vec![torrent("a", Kind::Air, StateName::Seeding)];
        s.air_reach.up_since_unix = Some(NOW - 2820);
        s.air_reach.incoming = 0;
        s.air_reach.private_address = true;
        s.air_reach.hours = [None; 24];
        s
    }

    fn ev(at: u64, kind: EventKind, text: &str) -> EngineEvent {
        EngineEvent {
            id: 0,
            at_unix: at,
            kind,
            info_hash: None,
            name: None,
            text: text.into(),
            scope: Some(Kind::Air),
            hidden: false,
        }
    }

    fn health(s: &Snapshot, events: &[EngineEvent]) -> Health {
        Health::of(&Input {
            s,
            events,
            stats: None,
            needs_adapter: false,
            paused: false,
            now: NOW,
        })
    }

    fn check<'a>(h: &'a Health, key: &str) -> &'a Check {
        h.checks.iter().find(|c| c.key == key).unwrap()
    }

    fn dead(t: &mut Torrent, host: &str, error: bool) {
        t.trackers.push(Tracker {
            host: host.into(),
            seeders: None,
            leechers: None,
            last_ok_secs: (!error).then_some(60),
            next_announce_secs: None,
            error: error.then(|| "timed out".to_owned()),
            contacted: true,
            updating: false,
            warning: None,
        });
    }

    #[test]
    fn the_verdict_names_the_worst_thing() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::Ru);
        let of = |s: &Snapshot| {
            let v = health(s, &[]).verdict;
            (v.level, v.title)
        };
        let mut s = snap();
        let (level, title) = of(&s);
        assert_eq!((level, title.as_str()), (Level::Red, "К Эфиру никто не подключается"));
        // The port moved: the likely reason is said.
        s.link = Link::Up {
            adapter: "TorrentVPN".into(),
            address: "10.8.0.6".into(),
            listen_port: Some(50122),
        };
        s.settings.air_port_lost = Some(51413);
        let h = health(&s, &[]);
        assert_eq!(h.verdict.title, "Пиры не могут подключиться к Эфиру");
        assert!(h.verdict.text.contains("старый порт 51413, а Эфир слушает 50122"));
        assert!(h.unreached);
        assert_eq!(check(&h, "port").parts[0].acts, [Act::RestorePort(51413)]);
        assert_eq!(check(&h, "port").state, State::Bad);
        // A few minutes after a start nothing is certain.
        s.air_reach.up_since_unix = Some(NOW - 200);
        assert_eq!(of(&s), (Level::Amber, "Порт Эфира сменился".into()));
        s.settings.air_port_lost = None;
        assert_eq!(of(&s), (Level::Calm, "Эфир недавно запущен".into()));
        // Someone came in: all is well.
        s.air_reach.incoming = 3;
        assert_eq!(of(&s), (Level::Calm, "С Эфиром всё в порядке".into()));
        // A dead tracker the torrents can do without does not spoil it; the only one does.
        dead(&mut s.torrents[0], "dead.example", true);
        assert_eq!(of(&s), (Level::Amber, "Трекеры не отвечают".into()));
        // Its only tracker is never taken away.
        let h = health(&s, &[]);
        assert!(matches!(check(&h, "trackers").parts[0].acts[..], [Act::AskAgain(_)]));
        dead(&mut s.torrents[0], "ok.example", false);
        assert_eq!(of(&s).0, Level::Calm);
        let h = health(&s, &[]);
        assert_eq!(check(&h, "trackers").state, State::Warn);
        assert_eq!(check(&h, "trackers").value, "1 из 2 отвечает");
        assert_eq!(check(&h, "trackers").parts[0].acts.len(), 2);
        // Nothing seeds.
        s.torrents[0].state = StateName::Checking;
        assert_eq!(of(&s), (Level::Calm, "Идёт проверка файлов".into()));
        s.torrents[0].state = StateName::Paused;
        assert_eq!(of(&s), (Level::Amber, "Эфир на паузе".into()));
        s.torrents[0].state = StateName::Error;
        assert_eq!(of(&s), (Level::Amber, "Сейчас ничего не раздаётся".into()));
        // One paused by hand does not hide the one that broke.
        let mut other = s.torrents[0].clone();
        other.info_hash = "other".into();
        other.state = StateName::Paused;
        s.torrents.push(other);
        assert_eq!(of(&s), (Level::Amber, "Сейчас ничего не раздаётся".into()));
        s.torrents.pop();
        s.torrents.clear();
        assert_eq!(of(&s), (Level::Calm, "Раздавать пока нечего".into()));
        // Without the adapter the rest does not matter.
        s.link = Link::Waiting {
            reason: "Adapter \"TorrentVPN\" not found".into(),
            adapter: "TorrentVPN".into(),
        };
        let h = health(&s, &[ev(NOW - 300, EventKind::AdapterLost, "Adapter \"TorrentVPN\" not found")]);
        assert_eq!(h.verdict.title, "Эфир стоит: адаптера нет");
        assert!(h.verdict.text.contains("уже 5\u{a0}мин"), "{}", h.verdict.text);
        assert_eq!(check(&h, "adapter").state, State::Bad);
        assert_eq!(check(&h, "port").state, State::Idle);
        crate::i18n::set_lang(Lang::En);
    }

    #[test]
    fn long_silence_after_visitors_is_amber() {
        let mut s = snap();
        s.air_reach.incoming = 40;
        s.air_reach.up_since_unix = Some(NOW - 20 * HOUR);
        let full = |incoming| Some(AirHour { incoming, up_secs: 3600 });
        s.air_reach.hours = [full(5); 24];
        assert_eq!(health(&s, &[]).verdict.level, Level::Calm);
        for h in &mut s.air_reach.hours[17..] {
            *h = full(0);
        }
        assert_eq!(health(&s, &[]).verdict.level, Level::Amber);
        // Hours nobody counted are not silence.
        s.air_reach.hours[20] = None;
        assert_eq!(health(&s, &[]).verdict.level, Level::Calm);
    }

    #[test]
    fn losses_pair_with_returns_and_say_what_is_not_known() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::Ru);
        let s = snap();
        use EventKind::*;
        // Newest first, as the engine keeps them; the change and the return share a second.
        let t = NOW - 2825;
        let events = [
            ev(t + 5, PortFallback, "Air port 51413 is reserved or in use. Using port 50122."),
            ev(t + 5, AdapterBack, "Adapter available again"),
            ev(t, AdapterLost, "Adapter address changed"),
            ev(NOW - 15000 + 40, AdapterBack, "Adapter available again"),
            ev(NOW - 15000, AdapterLost, "Adapter \"TorrentVPN\" not found"),
            // BoltTorrent was closed while it was gone.
            ev(NOW - 40000, AdapterLost, "Adapter \"TorrentVPN\" not found"),
            ev(NOW - 200_000, AdapterLost, "Adapter \"TorrentVPN\" not found"),
        ];
        let l = losses(&events, &s);
        assert_eq!(l.len(), 4);
        assert_eq!((l[3].moved, l[3].secs()), (true, Some(5)));
        assert_eq!((l[2].moved, l[2].secs()), (false, Some(40)));
        assert_eq!((l[1].back, l[1].gone), (None, false));
        let h = health(&s, &events);
        let c = check(&h, "protection");
        assert_eq!(c.value, "3 раза за сутки");
        assert!(c.parts[0].text.contains("на 40\u{a0}с, в\u{a0}"), "{}", c.parts[0].text);
        assert!(c.parts[0].text.ends_with("мимо VPN раздача не шла"));
        assert_eq!(h.day.losses, 3);
        assert_eq!(h.day.gaps.len(), 3);
        // The address and the port changed together: one sign, the graver one, two lines.
        let last = h.day.signs.last().unwrap();
        assert_eq!((last.1, last.2.len()), (MOVED, 2));
        assert_eq!(h.story.len(), STORY);
        assert!(h.story.iter().any(|l| l.text == "Адаптер сменил адрес: Эфир перезапущен за 5\u{a0}с"));
        // None in a day.
        let h = health(&s, &events[6..]);
        assert_eq!(check(&h, "protection").value, "не понадобилась");
        crate::i18n::set_lang(Lang::En);
    }

    #[test]
    fn a_dead_tracker_is_told_once() {
        let s = snap();
        let events: Vec<EngineEvent> = (0..9)
            .map(|i| ev(NOW - i * 1800, EventKind::TrackerError, "t.example · timed out"))
            .collect();
        let h = health(&s, &events);
        assert_eq!(h.story.len(), 1);
        assert_eq!(h.story[0].at, NOW);
    }

    #[test]
    fn hours_without_data_are_not_zeros() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let mut s = snap();
        s.air_reach.up_since_unix = Some(NOW - 100);
        s.torrents[0].up_hours = vec![0; 24];
        s.torrents[0].up_hours[10] = 5 << 20;
        s.air_reach.hours[21] = Some(AirHour::default());
        s.air_reach.hours[22] = Some(AirHour { incoming: 4, up_secs: 900 });
        s.air_reach.hours[23] = Some(AirHour { incoming: 0, up_secs: 90 });
        let d = health(&s, &[]).day;
        assert_eq!(d.hours[0].run, Run::Unknown);
        assert_eq!(d.hours[10].run, Run::Up, "it sent something then");
        assert_eq!((d.hours[21].run, d.hours[22].run, d.hours[23].run), (Run::Down, Run::Up, Run::Up));
        assert!(hour_tip(&d.hours[0], Row::In).contains("no data"));
        assert!(hour_tip(&d.hours[10], Row::In).contains("no data"));
        assert!(hour_tip(&d.hours[10], Row::Up).ends_with("5.0\u{a0}MB sent"));
        assert!(hour_tip(&d.hours[21], Row::In).contains("not running"));
        assert!(hour_tip(&d.hours[22], Row::In).ends_with("4 peers came in"));
        assert!(hour_tip(&d.hours[23], Row::In).ends_with("0 peers came in"));
        assert!(d.now_x > 22.9 / 24. && d.now_x <= 1.);
    }

    #[test]
    fn what_came_in_before_the_restart_is_told() {
        let mut s = snap();
        let up_at = (s.air_reach.up_since_unix.unwrap() / HOUR + 23 - NOW / HOUR) as usize;
        s.air_reach.hours[up_at - 1] = Some(AirHour { incoming: 37, up_secs: 3600 });
        let h = health(&s, &[]);
        assert!(check(&h, "incoming").parts[0].text.contains("37"));
        assert_eq!(check(&h, "incoming").state, State::Bad);
        s.air_reach.hours[up_at - 1] = None;
        assert!(!check(&health(&s, &[]), "incoming").parts[0].text.contains("37"));
    }
}
