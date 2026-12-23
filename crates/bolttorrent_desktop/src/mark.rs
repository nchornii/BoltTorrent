//! The health mark of a torrent (round 14, idea 4): a download that may never finish, stands or
//! has few sources, and trackers gone silent. Only from what is known: a number nobody told yet
//! never makes a mark, and neither does a download in its first minutes, while peers are still
//! being found. The words of a mark are those of its hint in a list and of «Почему медленно?» in
//! the details (`why.rs`): one cause reads the same everywhere.

use crate::{
    api::{Kind, StateName, Torrent, Tracker},
    format::{duration, percent},
    i18n::{L, Lf, count, plural},
    model::DetailsTab,
    trouble,
};

/// What troubles a torrent, the worst first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// Nobody has every piece, and the connected peers together lack some. `have`: the share of
    /// the pieces they do have.
    WontFinish { have: f32 },
    /// Running and receiving nothing for this long.
    /// `alone`: no peer is connected now; what the trackers said, and whether only they can tell
    /// of peers.
    Stands { secs: u64, alone: bool, seeders: Option<u32>, trackers: Trackers, private: bool },
    /// So few sources that one leaving may stop it. `seeders`: in the swarm, when they are the
    /// reason.
    Few { seeders: Option<u32>, copies: Option<f32> },
    /// No tracker answers; for this long (the freshest answer), None: never in this run.
    Silent { secs: Option<u64>, private: bool },
}

/// What the trackers of a torrent have said so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trackers {
    /// It has none (one that answers only inside a provider's network does not count).
    None,
    /// None has answered yet, and not all have failed.
    Asking,
    /// Every one of them fails.
    Silent,
    Answer,
}

impl Trackers {
    pub fn of(t: &Torrent) -> Self {
        let mut asked = t.trackers.iter().filter(|x| trouble::counts(&x.host)).peekable();
        if asked.peek().is_none() {
            return Trackers::None;
        }
        let (mut answer, mut silent) = (false, true);
        for x in asked {
            answer |= x.error.is_none() && x.last_ok_secs.is_some();
            silent &= x.error.is_some();
        }
        match (answer, silent) {
            (true, _) => Trackers::Answer,
            (_, true) => Trackers::Silent,
            _ => Trackers::Asking,
        }
    }
}

/// A download younger than this in its session has no mark: trackers and peers are still
/// answering, after a restart too.
pub use bolttorrent_core::slow::YOUNG_SECS;
/// Standing, or silent trackers, count from here.
const LONG_SECS: u64 = 30 * 60;

/// The mark of `t`, the worst when several hold.
pub fn mark(t: &Torrent) -> Option<Mark> {
    if t.error.is_some() || t.direct.is_some() || t.running_secs < YOUNG_SECS {
        return None;
    }
    let downloading = match t.kind {
        // That nobody takes a torrent is normal for Air: only its trackers can trouble it.
        Kind::Air if t.state == StateName::Seeding => false,
        Kind::Intake if t.state == StateName::Downloading && !t.finished => true,
        _ => return None,
    };
    let of_sources = downloading.then(|| sources(t)).flatten();
    of_sources.or_else(|| silent(t))
}

fn sources(t: &Torrent) -> Option<Mark> {
    let peers = t.peers_connected > 0;
    let connected = crate::views::classic::seeds(t).0;
    // What the peers have says nothing while there are none.
    let copies = t.availability.filter(|_| peers);
    // A web seed has every piece and is in neither count.
    let web = t.web_seeds > 0;
    // The pieces the peers lack may all be here already.
    let lacking = t.lone_pieces.is_none_or(|n| n > 0);
    if let Some(have) = copies.filter(|c| *c < 1.)
        && t.seeders == Some(0)
        && connected == Some(0)
        && lacking
        && !web
    {
        return Some(Mark::WontFinish { have });
    }
    if t.stalled_secs > LONG_SECS {
        return Some(Mark::stands(t));
    }
    let few_seeders = t.seeders.filter(|n| *n <= 2 && connected.is_some_and(|c| c <= 1));
    let few_copies = copies.filter(|c| *c < 1.5);
    if !web && (few_seeders.is_some() || few_copies.is_some()) {
        return Some(Mark::Few {
            seeders: few_seeders,
            copies: few_copies,
        });
    }
    None
}

/// The trackers silent for long, whatever else troubles it.
pub fn silent(t: &Torrent) -> Option<Mark> {
    let asked: Vec<&Tracker> = t
        .trackers
        .iter()
        .filter(|x| trouble::counts(&x.host))
        .collect();
    let long = |x: &&Tracker| {
        x.error.is_some() && x.last_ok_secs.unwrap_or(t.running_secs) > LONG_SECS
    };
    (!asked.is_empty() && asked.iter().all(long)).then(|| Mark::Silent {
        secs: asked.iter().filter_map(|x| x.last_ok_secs).min(),
        private: t.private,
    })
}

impl Mark {
    /// `t` receives nothing now: the facts of it, however short it has been.
    pub fn stands(t: &Torrent) -> Self {
        Mark::Stands {
            secs: t.stalled_secs,
            alone: t.peers_connected == 0,
            seeders: t.seeders,
            trackers: Trackers::of(t),
            private: t.private,
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            Mark::WontFinish { .. } => "triangle-alert",
            Mark::Stands { .. } => "hourglass",
            Mark::Few { .. } => "circle-alert",
            Mark::Silent { .. } => "server-off",
        }
    }

    /// Where a press on it leads.
    pub fn tab(&self) -> DetailsTab {
        match self {
            Mark::Silent { .. } => DetailsTab::Trackers,
            _ => DetailsTab::Peers,
        }
    }

    /// The bold line of its tooltip.
    pub fn title(&self) -> String {
        match *self {
            Mark::WontFinish { .. } => {
                L("Won't finish without a seed", "Без раздающего не докачается").to_owned()
            }
            Mark::Few { .. } => L("Few sources", "Мало источников").to_owned(),
            Mark::Stands { secs, .. } => {
                let d = duration(secs);
                Lf!("Receiving nothing for {d}", "Стоит, ничего не приходит {d}")
            }
            Mark::Silent { secs, .. } => {
                let name = L("The trackers are silent", "Трекеры молчат");
                match secs.map(duration) {
                    Some(d) => Lf!("{name} for {d}", "{name} {d}"),
                    None => name.to_owned(),
                }
            }
        }
    }

    /// The sentence that explains it.
    pub fn text(&self) -> String {
        match *self {
            Mark::WontFinish { have } => {
                let share = percent(f64::from(have));
                Lf!(
                    "Nobody has all of it: the peers together have {share} of the pieces. It finishes only if a seed comes.",
                    "Целиком её нет ни у кого: у пиров вместе {share} кусков. Докачается, если придёт раздающий.",
                )
            }
            Mark::Stands { alone: false, .. } => L(
                "Peers are connected, but none of them sends anything.",
                "Пиры на связи, но ничего не присылают.",
            )
            .to_owned(),
            Mark::Stands { seeders, trackers, private, .. } => match (trackers, private) {
                (Trackers::None, true) => L(
                    "This private torrent has no tracker, so there is nowhere to ask for peers.",
                    "У закрытой раздачи нет трекера, и спросить о пирах негде.",
                )
                .to_owned(),
                (Trackers::None, false) => L(
                    "It has no trackers, and nobody is connected.",
                    "Трекеров у неё нет, и на связи никого.",
                )
                .to_owned(),
                (Trackers::Asking, _) => L(
                    "The trackers have not said yet whether there are peers.",
                    "Трекеры ещё не ответили, есть ли пиры.",
                )
                .to_owned(),
                (Trackers::Silent, true) => L(
                    "The private tracker doesn't answer, and this torrent has no other way to find peers.",
                    "Закрытый трекер не отвечает, а по-другому найти пиров эта раздача не может.",
                )
                .to_owned(),
                (Trackers::Silent, false) => L(
                    "None of its trackers answers, and nobody is connected.",
                    "Ни один трекер не отвечает, и на связи никого.",
                )
                .to_owned(),
                (Trackers::Answer, _) => match seeders {
                    Some(0) => L(
                        "The trackers know of no seeds right now.",
                        "Трекеры не знают сейчас ни одного раздающего.",
                    )
                    .to_owned(),
                    Some(n) => Lf!(
                        "Seeds: {n}, but none of them is connected now.",
                        "Раздающих {n}, но сейчас ни с кем нет связи.",
                    ),
                    None => L(
                        "Nobody is connected, and the trackers don't say whether anyone seeds it.",
                        "На связи никого, и трекеры не говорят, раздаёт ли её кто-нибудь.",
                    )
                    .to_owned(),
                },
            },
            Mark::Few { seeders, copies } => {
                let swarm = seeders.map(|n| match n {
                    0 => L("The swarm has no seeds", "В рое нет раздающих").to_owned(),
                    n => Lf!(
                        "The swarm has {seeds}",
                        "В рое {n}\u{a0}{ru_seeds}",
                        seeds = count(u64::from(n), ["seed", "seeds"], ["", "", ""]),
                        ru_seeds = plural(u64::from(n), ["", ""], ["раздающий", "раздающих", "раздающих"]),
                    ),
                });
                let near = copies.map(|c| {
                    if c < 1. {
                        L("the connected peers lack some pieces", "у подключённых пиров есть не все куски")
                    } else {
                        L(
                            "about one of the connected peers has each piece",
                            "у подключённых пиров каждый кусок есть примерно у одного",
                        )
                    }
                });
                let facts = match (swarm, near) {
                    (Some(s), Some(n)) => format!("{s}{comma}{n}", comma = crate::i18n::comma()),
                    (Some(s), None) => s,
                    (None, n) => capital(n.unwrap_or_default()),
                };
                let risk = L(
                    "If a source leaves, the download may stop.",
                    "Если источник уйдёт, загрузка может встать.",
                );
                format!("{facts}{stop}{risk}", stop = crate::i18n::stop())
            }
            Mark::Silent { private: true, .. } => L(
                "The private tracker doesn't answer. Peers already connected stay, but there is nowhere to get new ones.",
                "Закрытый трекер не отвечает. Подключённые пиры остаются, а новых взять негде.",
            )
            .to_owned(),
            Mark::Silent { private: false, .. } => L(
                "None of its trackers answers. Peers already connected stay; new ones can find it only through DHT, if that is on.",
                "Ни один её трекер не отвечает. Подключённые пиры остаются, а новые найдут её только через DHT, если он включён.",
            )
            .to_owned(),
        }
    }

    /// What a press does, the tooltip's last line.
    pub fn hint(&self) -> &'static str {
        match self {
            Mark::Silent { .. } => L("Click to open Trackers", "Щёлкните — откроются «Трекеры»"),
            _ => L("Click to open Peers", "Щёлкните — откроются «Пиры»"),
        }
    }
}

pub(crate) fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|a| a.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use crate::i18n::Lang;
    use super::*;
    use crate::{api::Peer, views::list::sort::tests::torrent};

    /// A download that has run for an hour with five peers, none of them a seed, in a swarm
    /// with plenty of seeds: nothing to mark.
    fn download() -> Torrent {
        let mut t = torrent("a", Kind::Intake, StateName::Downloading);
        t.running_secs = 3600;
        t.seeders = Some(40);
        t.availability = Some(3.2);
        t.lone_pieces = Some(0);
        peers(&mut t, &[0.5; 5]);
        t
    }

    fn peers(t: &mut Torrent, progress: &[f32]) {
        t.peers_connected = progress.len() as u32;
        t.peers = progress
            .iter()
            .map(|p| Peer { progress: Some(*p), up_bps: 0 })
            .collect();
    }

    fn tracker(error: Option<&str>, ok: Option<u64>) -> Tracker {
        Tracker {
            host: "t.example".into(),
            seeders: None,
            leechers: None,
            last_ok_secs: ok,
            next_announce_secs: None,
            error: error.map(str::to_owned),
            contacted: true,
            updating: false,
            warning: None,
            sent_peers: None,
        }
    }

    #[test]
    fn a_download_nobody_can_finish_is_the_worst() {
        let mut t = download();
        assert_eq!(mark(&t), None);
        t.seeders = Some(0);
        t.availability = Some(0.87);
        t.lone_pieces = Some(12);
        t.stalled_secs = 9000;
        assert_eq!(mark(&t), Some(Mark::WontFinish { have: 0.87 }));
        // What the peers lack is here already: only few sources.
        t.lone_pieces = Some(0);
        t.stalled_secs = 0;
        assert!(matches!(mark(&t), Some(Mark::Few { .. })));
        t.lone_pieces = Some(12);
        // A seed among the connected, or in the swarm: it can finish.
        peers(&mut t, &[1., 0.5]);
        assert!(!matches!(mark(&t), Some(Mark::WontFinish { .. })));
        peers(&mut t, &[0.5]);
        t.seeders = Some(1);
        assert!(matches!(mark(&t), Some(Mark::Few { seeders: Some(1), .. })));
        // A web seed has it all.
        t.seeders = Some(0);
        t.web_seeds = 1;
        assert_eq!(mark(&t), None);
    }

    #[test]
    fn few_sources_are_two_seeds_or_one_and_a_half_copies() {
        let mut t = download();
        t.seeders = Some(2);
        assert!(matches!(mark(&t), Some(Mark::Few { seeders: Some(2), copies: None })));
        peers(&mut t, &[1., 1., 0.2]);
        assert_eq!(mark(&t), None, "two of them are connected");
        t.seeders = Some(3);
        peers(&mut t, &[0.2]);
        assert_eq!(mark(&t), None);
        t.availability = Some(1.4);
        assert!(matches!(mark(&t), Some(Mark::Few { seeders: None, copies: Some(_) })));
        t.availability = Some(1.5);
        assert_eq!(mark(&t), None);
    }

    #[test]
    fn unknown_numbers_make_no_mark() {
        let mut t = download();
        (t.seeders, t.availability, t.lone_pieces) = (None, None, None);
        assert_eq!(mark(&t), None);
        // Which of the peers are seeds is not known while one has not said what it has.
        t.seeders = Some(1);
        t.peers[0].progress = None;
        assert_eq!(mark(&t), None);
        t.seeders = Some(0);
        t.availability = Some(0.5);
        assert!(!matches!(mark(&t), Some(Mark::WontFinish { .. })));
        // No peers: their pieces say nothing.
        let mut t = download();
        peers(&mut t, &[]);
        t.availability = Some(0.);
        assert_eq!(mark(&t), None);
    }

    #[test]
    fn a_young_download_has_none_and_half_an_hour_is_long() {
        let mut t = download();
        t.seeders = Some(0);
        t.availability = Some(0.4);
        t.lone_pieces = Some(5);
        t.stalled_secs = 7200;
        t.running_secs = YOUNG_SECS - 1;
        assert_eq!(mark(&t), None, "just started: peers are still coming");
        let mut t = download();
        t.stalled_secs = LONG_SECS;
        assert_eq!(mark(&t), None);
        t.stalled_secs = LONG_SECS + 1;
        assert!(matches!(mark(&t), Some(Mark::Stands { alone: false, .. })));
        peers(&mut t, &[]);
        assert!(matches!(mark(&t), Some(Mark::Stands { alone: true, .. })));
    }

    #[test]
    fn silent_trackers_mark_air_too_and_nothing_else_does() {
        let mut t = torrent("a", Kind::Air, StateName::Seeding);
        t.running_secs = 4 * 3600;
        (t.seeders, t.availability) = (Some(0), Some(0.1));
        t.stalled_secs = 9000;
        assert_eq!(mark(&t), None, "nobody takes it: normal for Air");
        t.trackers = vec![tracker(Some("timed out"), Some(3 * 3600)), tracker(Some("no"), None)];
        assert_eq!(mark(&t), Some(Mark::Silent { secs: Some(3 * 3600), private: false }));
        // One answered ten minutes ago, or answers now.
        t.trackers[1].last_ok_secs = Some(600);
        assert_eq!(mark(&t), None);
        t.trackers[1] = tracker(None, Some(5));
        assert_eq!(mark(&t), None);
        // Never an answer, but the session is young.
        t.trackers = vec![tracker(Some("timed out"), None)];
        assert_eq!(mark(&t), Some(Mark::Silent { secs: None, private: false }));
        t.running_secs = LONG_SECS;
        assert_eq!(mark(&t), None);
        // `retracker.local` is silent outside its provider's network: it does not count.
        t.running_secs = 4 * 3600;
        t.trackers[0].host = "retracker.local".into();
        assert_eq!(mark(&t), None);
        // Intake's download has it as the least of its marks.
        let mut d = download();
        d.trackers = vec![tracker(Some("timed out"), Some(7200))];
        assert!(matches!(mark(&d), Some(Mark::Silent { .. })));
        d.seeders = Some(1);
        assert!(matches!(mark(&d), Some(Mark::Few { .. })));
    }

    #[test]
    fn only_what_runs_is_marked() {
        use StateName::*;
        for state in [Paused, Queued, Checking, Moving, Done, Error, Seeding, WaitingNetwork] {
            let mut t = download();
            t.seeders = Some(0);
            t.stalled_secs = 9000;
            t.trackers = vec![tracker(Some("timed out"), Some(9000))];
            assert!(mark(&t).is_some());
            t.state = state;
            assert_eq!(mark(&t), None, "{state:?}");
        }
        let mut t = download();
        t.stalled_secs = 9000;
        t.finished = true;
        assert_eq!(mark(&t), None);
        t.finished = false;
        t.error = Some("disk full".into());
        assert_eq!(mark(&t), None);
    }

    #[test]
    fn the_words_are_plain() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::Ru);
        let stands = |alone, seeders, trackers, private| Mark::Stands {
            secs: 7200,
            alone,
            seeders,
            trackers,
            private,
        };
        let m = stands(true, Some(0), Trackers::Answer, false);
        assert_eq!(m.title(), "Стоит, ничего не приходит 2\u{a0}ч");
        assert_eq!(m.text(), "Трекеры не знают сейчас ни одного раздающего.");
        assert!(stands(true, Some(12), Trackers::Answer, false).text().contains("Раздающих 12"));
        assert!(stands(true, None, Trackers::Silent, false).text().starts_with("Ни один трекер"));
        assert!(stands(true, None, Trackers::Silent, true).text().starts_with("Закрытый трекер"));
        assert!(stands(false, Some(3), Trackers::Silent, true).text().starts_with("Пиры на связи"));
        let m = Mark::Few { seeders: Some(1), copies: Some(1.2) };
        assert!(
            m.text().starts_with("В рое 1\u{a0}раздающий, у подключённых пиров каждый кусок"),
            "{}",
            m.text()
        );
        let m = Mark::Few { seeders: None, copies: Some(1.2) };
        assert!(m.text().starts_with("У подключённых"), "{}", m.text());
        let m = Mark::WontFinish { have: 0.87 };
        assert!(m.text().contains("87\u{a0}%"), "{}", m.text());
        crate::i18n::set_lang(Lang::En);
        for m in [m, Mark::Silent { secs: Some(10800), private: false }, Mark::Few { seeders: Some(1), copies: None }] {
            assert!(m.text().is_ascii() || m.text().contains('\u{a0}'), "{}", m.text());
            assert!(crate::icons::find(&format!("icons/{}.svg", m.icon())).is_some());
        }
    }
}
