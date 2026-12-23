//! Why a torrent stands (issue #39): the word of each cause, the whole of it for a hint, and the
//! question before one past its share limit is resumed. The two looks, the details, the palette
//! and the menus take their words here, so that one cause reads the same everywhere and no two
//! causes read alike. «Завершены» / "Completed" is no word of a state: only the filters have it,
//! for what is downloaded.

use std::rc::Rc;

use gpui_kit::Context;

use crate::{
    api::{Origin, PauseReason, ShareAction, StateName, Torrent},
    format::duration,
    i18n::{L, Lf},
    model::{AppModel, ToastRun, ToastTone},
    views::{
        classic::two,
        list::actions::{batch_in, bulk_in, force_what, pause_what},
        session_ctl::{self, Confirm},
    },
};

/// What a torrent whose state is `Paused` or `Done` stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stop {
    /// Paused by its person: at this computer, by the Web API, or added paused.
    ByHand,
    /// Paused together with all the others ("Pause all").
    All,
    /// The whole session is paused.
    Session,
    /// The disk guard: too little space left on the disk.
    LowDisk,
    /// Only a part of its files was found in the folder chosen for it (issue #14).
    PartFound,
    /// Seeding stopped at a share limit.
    Limit,
    /// A file from a link (issue #46) is here, and nothing is left to do.
    Here,
}

impl Stop {
    #[cfg(test)]
    pub const EVERY: [Stop; 6] =
        [Stop::ByHand, Stop::All, Stop::Session, Stop::LowDisk, Stop::PartFound, Stop::Limit];

    pub fn of(t: &Torrent) -> Option<Self> {
        match t.state {
            StateName::Done if t.direct.is_some() => Some(Stop::Here),
            StateName::Done => Some(Stop::Limit),
            StateName::Paused => Some(match t.pause_reason {
                _ if t.found_part.is_some() => Stop::PartFound,
                Some(PauseReason::DiskGuard) => Stop::LowDisk,
                Some(PauseReason::Session) => Stop::Session,
                _ if t.paused_with_all => Stop::All,
                _ => Stop::ByHand,
            }),
            _ => None,
        }
    }

    /// Its word in a status column. Short: Classic's column is narrow.
    pub fn word(self) -> &'static str {
        match self {
            Stop::ByHand => L("Paused", "Пауза"),
            Stop::All => L("All paused", "Всё на паузе"),
            Stop::Session => L("Session paused", "Сессия на паузе"),
            Stop::LowDisk => L("Low disk space", "Мало места"),
            Stop::PartFound => L("Not all files", "Не все файлы"),
            Stop::Limit => L("Limit reached", "Предел достигнут"),
            Stop::Here => L("Downloaded", "Скачан"),
        }
    }

    /// The same word inside a line.
    pub fn low(self) -> &'static str {
        match self {
            Stop::ByHand => L("paused", "пауза"),
            Stop::All => L("all paused", "всё на паузе"),
            Stop::Session => L("session paused", "сессия на паузе"),
            Stop::LowDisk => L("low disk space", "мало места"),
            Stop::PartFound => L("not all files", "не все файлы"),
            Stop::Limit => L("limit reached", "предел достигнут"),
            Stop::Here => L("downloaded", "скачан"),
        }
    }

    /// What goes after the word in the details: the numbers of a limit, or how it goes on.
    pub fn aside(self, t: &Torrent) -> String {
        match self {
            Stop::ByHand if t.direct.as_ref().is_some_and(|d| !d.resumes && t.progress_bytes > 0) => {
                L("starts over when resumed", "начнётся заново").to_owned()
            }
            Stop::ByHand if t.kind == crate::api::Kind::Air || t.finished => {
                L("not announced to the trackers", "трекерам не сообщает").to_owned()
            }
            Stop::ByHand => String::new(),
            Stop::All => L("with all the others", "вместе с остальными").to_owned(),
            Stop::Session => L("goes on with the session", "продолжится вместе с ней").to_owned(),
            Stop::LowDisk => {
                L("goes on once there is room", "продолжится, когда будет место").to_owned()
            }
            Stop::PartFound => {
                L("the rest waits for your choice", "остальное ждёт вашего решения").to_owned()
            }
            Stop::Limit => limit_facts(t).unwrap_or_else(changed_since),
            Stop::Here => String::new(),
        }
    }
}

impl Stop {
    /// The cause that a server running BoltTorrent names in its Web API (`stop_reason`).
    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "user" => Stop::ByHand,
            "pause_all" => Stop::All,
            "session" => Stop::Session,
            "low_disk" => Stop::LowDisk,
            "partial_files" => Stop::PartFound,
            "limit" => Stop::Limit,
            _ => return None,
        })
    }

    /// The whole cause, without the numbers and places of one torrent.
    pub fn why(self) -> &'static str {
        match self {
            Stop::ByHand => L(
                "Paused by hand, or added paused.",
                "Поставлена на паузу вручную или добавлена на паузе.",
            ),
            Stop::All => L(
                "Paused together with all the others. Resume it alone, or all of them at once.",
                "На паузе вместе с остальными. Продолжить можно её одну или сразу все.",
            ),
            Stop::Session => L(
                "The whole session is paused. This one goes on when the session is resumed.",
                "На паузе вся сессия. Раздача продолжится вместе с ней.",
            ),
            Stop::LowDisk => L(
                "Too little space left on the disk. The download goes on by itself once there is room.",
                "На диске мало места. Загрузка продолжится сама, когда место освободится.",
            ),
            Stop::PartFound => L(
                "Only a part of its files is in the folder you chose. Download the rest there, or choose another folder.",
                "В выбранной папке только часть её файлов. Докачайте остальное туда или выберите другую папку.",
            ),
            Stop::Limit => L(
                "Seeding stopped at its share limit.",
                "Раздача дошла до своего предела и остановлена.",
            ),
            Stop::Here => L("The file is in its folder.", "Файл лежит в своей папке."),
        }
    }
}

fn changed_since() -> String {
    L("the limit has changed since", "предел с тех пор изменился").to_owned()
}

/// The share limits a torrent has reached, each with its numbers and the category it comes from:
/// "ratio 3.00 of 3.00", "seeded 7 d of 7 d (category “Series”)". None when none is reached: it
/// was raised or taken off after the stop.
pub fn limit_facts(t: &Torrent) -> Option<String> {
    facts(t, true)
}

/// The same for a row of the list, which has no room for the category (its hint names it).
pub fn limit_facts_short(t: &Torrent) -> Option<String> {
    facts(t, false)
}

fn facts(t: &Torrent, origin: bool) -> Option<String> {
    let mut facts = Vec::new();
    let mut add = |fact: String, from: Origin| {
        let category = t.category.as_deref().filter(|_| origin && from == Origin::Category);
        facts.push(match category {
            Some(c) => Lf!("{fact} (category “{c}”)", "{fact} (категория «{c}»)"),
            None => fact,
        });
    };
    if let Some(limit) = t.ratio_limit.filter(|_| t.limits_hit.ratio) {
        add(ratio_fact(crate::present::copies(t), f64::from(limit)), t.share_from.ratio);
    }
    if let Some(limit) = t.seed_time_limit_mins.filter(|_| t.limits_hit.seed_time) {
        add(seeded_fact(t.seeding_secs, u64::from(limit)), t.share_from.seed_time);
    }
    if let Some(limit) = t.inactive_limit_mins.filter(|_| t.limits_hit.inactive) {
        let (a, b) = (duration(t.idle_secs), duration(u64::from(limit) * 60));
        let fact = Lf!("nothing sent for {a} of {b}", "без отдачи {a} из {b}");
        add(fact, t.share_from.inactive);
    }
    (!facts.is_empty()).then(|| facts.join(crate::i18n::comma()))
}

/// "ratio 3.00 of 3.00"; a limit of 0 is no ratio to reach but a wish not to seed.
pub fn ratio_fact(ratio: f64, limit: f64) -> String {
    if limit <= 0. {
        return L("set not to seed", "задано не раздавать").to_owned();
    }
    let (a, b) = (two(ratio), two(limit));
    Lf!("ratio {a} of {b}", "рейтинг {a} из {b}")
}

/// "seeded 7 d of 7 d".
pub fn seeded_fact(secs: u64, limit_mins: u64) -> String {
    let (a, b) = (duration(secs), duration(limit_mins * 60));
    Lf!("seeded {a} of {b}", "раздача шла {a} из {b}")
}

/// "Seeding stopped at its limit: ratio 3.00 of 3.00."
pub fn limit_hint(facts: &str) -> String {
    Lf!("Seeding stopped at its limit: {facts}.", "Раздача дошла до своего предела и остановлена: {facts}.")
}

/// The whole reason of a state for the pointer: which limit with its numbers, what paused it and
/// how it goes on, what a queued one waits for. None for one at work, and where the words beside
/// the pointer say all there is.
pub fn hint(t: &Torrent) -> Option<String> {
    if t.state == StateName::Queued {
        // A place goes to the first in line, or with the rotation (issue #37) to the rarest.
        let text = if t.finished {
            L(
                "Waiting for a place: only so many finished downloads seed at once (Settings → Queue and seeding). Force start skips the queue.",
                "Ждёт места: одновременно раздаются не все готовые загрузки (Настройки → Очередь и раздача). «Запустить вне очереди» начнёт сразу.",
            )
        } else {
            L(
                "Waiting its turn: only so many download at once (Settings → Queue and seeding). Force start skips the queue.",
                "Ждёт своей очереди: одновременно качаются не все (Настройки → Очередь и раздача). «Запустить вне очереди» начнёт сразу.",
            )
        };
        return Some(text.to_owned());
    }
    if crate::present::check_paused(t) {
        return None;
    }
    let stop = Stop::of(t)?;
    Some(match stop {
        Stop::LowDisk => {
            let disk = crate::views::fixes::disk_of(&t.folder);
            Lf!(
                "Too little space left on disk {disk}. The download goes on by itself once there is room.",
                "На диске {disk} мало места. Загрузка продолжится сама, когда место освободится.",
            )
        }
        Stop::Limit => match limit_facts(t) {
            Some(facts) => limit_hint(&facts),
            None => L(
                "Seeding stopped at a limit that has changed since. You can resume it.",
                "Предел, на котором раздача остановилась, с тех пор изменился. Её можно продолжить.",
            )
            .to_owned(),
        },
        _ => stop.why().to_owned(),
    })
}

/// Whether resuming it asks first: it is past its limits, and started as it is it would stop
/// again at once, or leave the list.
pub fn asks(t: &Torrent) -> bool {
    Stop::of(t).is_some() && t.limits_hit.any() && t.share_action != ShareAction::SuperSeed
}

/// What the answer to the question does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    /// Seeds them on without a limit.
    Resume,
    /// The same, past the queues ("Force start").
    Force,
}

/// One question about all of `hashes`, which were asked to run and are past their limits;
/// `started` others run already. Where nobody can answer (the window is hidden, as with the
/// tray's "Resume all", or locked) it is said and nothing is asked.
pub fn ask(
    m: &mut AppModel,
    hashes: Vec<String>,
    started: usize,
    go: Go,
    cx: &mut Context<AppModel>,
) {
    if hashes.is_empty() {
        return;
    }
    if !m.shown || m.win.locked {
        m.say(left_text(hashes.len()), ToastTone::Info, cx);
        return;
    }
    let list: Vec<Torrent> = hashes.iter().filter_map(|h| m.torrent(h).cloned()).collect();
    let limits: ToastRun = {
        let hashes = hashes.clone();
        Rc::new(move |m, cx| match &hashes[..] {
            [one] => m.open_options(one.clone(), cx),
            _ => m.ask_limits(hashes.clone(), cx),
        })
    };
    let run: ToastRun = Rc::new(move |m, cx| {
        let list = hashes.clone();
        match go {
            Go::Resume => batch_in(m, pause_what(false), |b| b.seed_past_limits(list), None, cx),
            Go::Force => bulk_in(m, force_what(), list, |b, h| b.set_forced(h, true), None, cx),
        }
    });
    let refs: Vec<&Torrent> = list.iter().collect();
    session_ctl::ask(m, question(&refs, started, run, limits), cx);
}

/// What is said instead of the question where nobody can answer it.
pub fn left_text(n: usize) -> String {
    Lf!(
        "Past their share limit and left stopped: {n}. Resume them in the window to seed without a limit",
        "Дошли до предела и остались остановленными: {n}. Чтобы раздавать их без предела, продолжите их в окне",
    )
}

/// The question: what has been reached, what a plain start would do, what the answer does.
fn question(list: &[&Torrent], started: usize, run: ToastRun, limits: ToastRun) -> Confirm {
    let action = |a: ShareAction| list.iter().any(|t| t.share_action == a);
    let (files, leaves) = (action(ShareAction::RemoveWithFiles), action(ShareAction::Remove));
    let text = match list {
        [t] => {
            let facts = limit_facts(t).unwrap_or_else(changed_since);
            let then = if files {
                L("leaves the list at once, together with its files", "сразу уйдёт из списка вместе с файлами")
            } else if leaves {
                L("leaves the list at once; its files stay", "сразу уйдёт из списка, файлы останутся")
            } else {
                L("stops again at once", "сразу снова остановится")
            };
            Lf!(
                "Limit reached: {facts}. Resumed with that limit, it {then}. Without a limit it seeds until you stop it.",
                "Предел достигнут: {facts}. С этим пределом раздача {then}. Без предела она идёт, пока вы её не остановите.",
            )
        }
        _ => {
            let n = list.len();
            let then = if files {
                L("stop again at once or leave the list, some with their files", "сразу снова остановятся или уйдут из списка, часть вместе с файлами")
            } else if leaves {
                L("stop again at once or leave the list", "сразу снова остановятся или уйдут из списка")
            } else {
                L("stop again at once", "сразу снова остановятся")
            };
            let mut text = Lf!(
                "Torrents past their limits: {n}. Resumed with those limits, they {then}. Without limits they seed until you stop them.",
                "Раздач, дошедших до предела: {n}. С этими пределами они {then}. Без пределов они идут, пока вы их не остановите.",
            );
            if started > 0 {
                text += &Lf!(
                    " The other {started} have been resumed.",
                    " Остальные ({started}) уже продолжены.",
                );
            }
            text
        }
    };
    let many = list.len() != 1;
    Confirm {
        about: list.first().filter(|_| !many).map(|t| t.name.clone()),
        title: if many {
            L("Seed without limits?", "Раздавать без пределов?")
        } else {
            L("Seed without a limit?", "Раздавать без предела?")
        }
        .to_owned(),
        text,
        // The title says without what: longer, the three buttons do not fit in Russian.
        ok: L("Seed", "Раздавать").to_owned(),
        danger: false,
        run,
        other: Some((
            if many {
                L("Change limits…", "Изменить пределы…")
            } else {
                L("Change the limit…", "Изменить предел…")
            }
            .to_owned(),
            limits,
        )),
    }
}

#[cfg(test)]
#[path = "stops_tests.rs"]
mod tests;
