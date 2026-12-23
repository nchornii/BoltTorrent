//! A torrent's state in a line: what it does, what it waits for, how it goes on.

use super::*;

/// green: giving away; blue: busy (checking, downloading); gray: resting; red: needs a look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Green,
    Blue,
    Gray,
    Red,
}

pub fn tone(t: &Torrent) -> Tone {
    match t.state {
        StateName::Seeding => Tone::Green,
        StateName::Checking | StateName::Moving | StateName::Downloading => Tone::Blue,
        StateName::Error => Tone::Red,
        // Waiting for the adapter is not the torrent's fault: the title bar and the graph say
        // it once.
        _ => Tone::Gray,
    }
}

/// What was asked of a torrent and has not begun (issue #50): the engine is still at something else.
/// As the details and Classic's Status column say it.
pub fn asked_word(asked: Asked) -> &'static str {
    match asked {
        Asked::Pause => L("Pausing…", "Пауза…"),
        Asked::Start => L("Starting…", "Запуск…"),
        Asked::Check => L("Will be checked", "Будет проверена"),
    }
}

/// `asked_word` in a row of the list.
fn asked_low(asked: Asked) -> &'static str {
    match asked {
        Asked::Pause => L("pausing…", "пауза…"),
        Asked::Start => L("starting…", "запуск…"),
        Asked::Check => L("will be checked", "будет проверена"),
    }
}

/// What the wait is for, after either.
fn asked_after() -> &'static str {
    L("once BoltTorrent is free", "когда программа освободится")
}

pub fn state_word(t: &Torrent) -> &'static str {
    if let Some(asked) = t.asked {
        return asked_low(asked);
    }
    match t.state {
        StateName::Seeding if t.kind == Kind::Intake => L("seeding", "раздаётся"),
        StateName::Seeding => L("sharing", "отдаёт"),
        StateName::Checking if t.check_waits() => L("waiting for check", "ждёт проверки"),
        StateName::Checking => L("checking", "проверка"),
        StateName::Moving => L("moving files", "перенос файлов"),
        StateName::Downloading => L("downloading", "качается"),
        StateName::Queued => L("queued", "в очереди"),
        StateName::Paused if check_paused(t) => L("check paused", "проверка на паузе"),
        // Why it stands (issue #39): the cause, never "completed", the word of the filters.
        StateName::Paused | StateName::Done => Stop::of(t).map_or("", Stop::low),
        StateName::Error => L("error", "ошибка"),
        StateName::WaitingAdapter => L("waiting for adapter", "ждёт адаптер"),
        StateName::WaitingNetwork => L("waiting for network", "ждёт сеть"),
        // Issue #24: «загрузка» reads as downloading in Russian; BoltTorrent opens its own list.
        StateName::Loading => L("waiting to load", "ещё не открыта"),
    }
}

/// How many full copies were given away (uploaded / chosen size).
pub fn copies(t: &Torrent) -> f64 {
    if t.selected_bytes > 0 {
        t.uploaded_bytes as f64 / t.selected_bytes as f64
    } else {
        0.0
    }
}

/// The word of a torrent's tracker state, as the column, its hint and the row say it.
pub fn tracker_state_word(s: TrackerState) -> &'static str {
    match s {
        TrackerState::Working => L("Working", "Работает"),
        TrackerState::Updating => L("Updating…", "Обновляется…"),
        TrackerState::NotWorking => L("Not working", "Не работает"),
        TrackerState::NotContacted => L("Not contacted yet", "Ещё не опрошен"),
        TrackerState::Disabled => L("No trackers", "Без трекеров"),
    }
}

/// The tracker cell: the best state of its trackers and, with more than one, how many work
/// («Работает 1/3»). Whether one that works sent a warning.
pub fn tracker_status(t: &Torrent) -> (TrackerState, String, bool) {
    let s = tracker_summary(&t.trackers);
    let word = tracker_state_word(s.state);
    let text = if s.total > 1 {
        format!("{word} {}/{}", s.working, s.total)
    } else {
        word.to_owned()
    };
    (s.state, text, s.state == TrackerState::Working && s.message.is_some())
}

/// Each tracker on a line of its own: its host (never the address, it may hold a key), what it
/// said, the swarm it counted and when it is asked next.
pub fn tracker_status_tip(t: &Torrent) -> Option<String> {
    if t.trackers.is_empty() {
        return None;
    }
    let lines: Vec<String> = t
        .trackers
        .iter()
        .map(|x| {
            let mut parts = vec![x.host.clone(), crate::views::details::tracker_sub(x)];
            if let Some(w) = x.warning.as_ref().filter(|_| x.error.is_none()) {
                parts.push(w.clone());
            }
            match (x.seeders, x.leechers) {
                (Some(s), Some(l)) => {
                    parts.push(Lf!("{s} seeds, {l} peers", "сидов {s}, пиров {l}"))
                }
                (Some(s), None) => parts.push(Lf!("{s} seeds", "сидов {s}")),
                (None, Some(l)) => parts.push(Lf!("{l} peers", "пиров {l}")),
                (None, None) if x.silent() => {
                    parts.push(L("doesn't report numbers", "не сообщает чисел").to_owned())
                }
                (None, None) => {}
            }
            if let Some(n) = x.next_announce_secs.filter(|_| !x.updating) {
                let d = if n < 60 { L("a minute", "минуту").to_owned() } else { duration(n) };
                parts.push(Lf!("next in {d}", "снова через {d}"));
            }
            parts.join(" · ")
        })
        .collect();
    Some(lines.join("\n"))
}

/// The row's fact about its trackers, while it runs and none of them answers.
pub fn tracker_fact(t: &Torrent) -> Option<String> {
    if !matches!(t.state, StateName::Downloading | StateName::Seeding) {
        return None;
    }
    let s = tracker_summary(&t.trackers);
    (s.state == TrackerState::NotWorking).then(|| {
        let n = s.total;
        if n > 1 {
            Lf!("no tracker works, 0/{n}", "трекеры не работают, 0/{n}")
        } else {
            L("tracker not working", "трекер не работает").to_owned()
        }
    })
}

/// `story` with the tracker fact after its first part, where a narrow row keeps it longest.
pub fn with_tracker_fact(story: String, t: &Torrent) -> String {
    let Some(fact) = tracker_fact(t) else {
        return story;
    };
    match story.split_once(" · ") {
        Some((first, rest)) => format!("{first} · {fact} · {rest}"),
        None if story.is_empty() => fact,
        None => format!("{story} · {fact}"),
    }
}

fn downloaded() -> String {
    L("downloaded", "скачано").to_owned()
}

/// "sent 140 MB".
fn sent(t: &Torrent) -> String {
    if t.uploaded_bytes == 0 {
        return L("nothing sent yet", "пока ничего не отдано").to_owned();
    }
    let sent = bytes(t.uploaded_bytes);
    Lf!("sent {sent}", "отдано {sent}")
}

/// What a seed gave back, and of how much: «отдано 140 МБ из 3,4 ГБ» up to its limit, the twin of
/// a download's «856 МБ из 1,3 ГБ», so that nobody has to know what a ratio is. Without that limit,
/// what holds it instead, or how far the next milestone is.
fn given_back(t: &Torrent) -> Vec<String> {
    if t.ratio_limit == Some(0.) {
        return vec![L("don't seed", "не раздавать").to_owned()];
    }
    if let Some(limit) = crate::miles::goal_limit(t) {
        let all = bytes((limit * t.selected_bytes as f64) as u64);
        let part = bytes(t.uploaded_bytes);
        return vec![Lf!("sent {part} of {all}", "отдано {part} из {all}")];
    }
    let mut out = vec![sent(t)];
    match (t.seed_time_limit_mins, t.inactive_limit_mins) {
        (Some(m), _) => {
            let d = duration(u64::from(m) * 60);
            out.push(Lf!("seeding for {d} at most", "раздаём не дольше {d}"));
        }
        (None, Some(m)) => {
            let d = duration(u64::from(m) * 60);
            out.push(Lf!("seeding until idle for {d}", "раздаём до простоя в {d}"));
        }
        (None, None) if t.uploaded_bytes > 0 => out.extend(crate::miles::ahead(t)),
        (None, None) => {}
    }
    out
}

pub(super) fn peers(t: &Torrent) -> String {
    if t.peers_connected > 0 {
        count(
            t.peers_connected as u64,
            ["peer", "peers"],
            ["пир", "пира", "пиров"],
        )
    } else {
        L("no peers yet", "пиров пока нет").to_owned()
    }
}

pub(super) fn ordinal(n: u32) -> String {
    let suffix = if (11..=13).contains(&(n % 100)) {
        "th"
    } else {
        ["th", "st", "nd", "rd"]
            .get((n % 10) as usize)
            .unwrap_or(&"th")
    };
    format!("{n}{suffix}")
}

/// "queued, 2nd in line".
fn queued_text(n: Option<u32>) -> String {
    match n {
        Some(n) if n > 0 => Lf!("queued, {nth} in line", "в очереди, {n}-я", nth = ordinal(n)),
        _ => L("queued", "в очереди").to_owned(),
    }
}

/// The place in the queue where the speed of a running one stands: "2nd in line", and in fewer
/// letters.
pub fn place_in_line(n: u32) -> (String, String) {
    if n == 0 {
        let s = L("queued", "в очереди").to_owned();
        return (s.clone(), s);
    }
    (
        Lf!("{nth} in line", "{n}-я в очереди", nth = ordinal(n)),
        // translators: The place in the queue in as few letters as it can be: "2nd", or only {n}.
        Lf!("{nth}", "{n}-я", nth = ordinal(n)),
    )
}

/// How much of a download is here: the line of one that waits, where its place is said elsewhere.
pub fn what_is_here(t: &Torrent) -> String {
    let size = bytes(t.selected_bytes);
    let mut parts = vec![if t.progress_bytes > 0 {
        let here = bytes(t.progress_bytes);
        Lf!("{here} of {size}", "{here} из {size}")
    } else {
        Lf!("{size}, not started yet", "{size}, ещё не начата")
    }];
    parts.extend(rest_words(t));
    parts.extend(t.direct.as_ref().map(|d| d.host.clone()));
    parts.join(" · ")
}

/// Issue #9: the check of its files was paused midway (the engine keeps where it stood). It reads
/// every file again once started: what is whole on disk is not known till then.
pub fn check_paused(t: &Torrent) -> bool {
    t.state == StateName::Paused && t.check.is_some()
}

/// What is on disk waits for a check: its turn has not come, or the check was paused midway; or
/// a download unfinished last time is not opened yet at a start (issue #24: the list keeps
/// whether it was finished, not how much of it is here, and the engine sends 0). No share of it
/// is shown then, neither the last one nor 0 %: a dash, and the words of [`check_aside`] or
/// [`line`].
pub fn share_unknown(t: &Torrent) -> bool {
    // Issue #46: the server did not say how large its file is.
    if let Some(d) = &t.direct {
        return !d.size_known && !t.finished;
    }
    // Issue #32: of one that downloads before its check is over, what is here for sure is known.
    t.rest.is_none()
        && (t.check_waits() || check_paused(t) || (t.state == StateName::Loading && !t.finished))
}

/// Issue #32: a download gets what is missing at once, and its files on the disk wait for their
/// check or are read meanwhile: how much of them is not read yet, or how far their check is. A
/// part of a line («800 MB waiting for check», «checking files, 34%»); None where the state
/// itself is the check's.
pub fn rest_words(t: &Torrent) -> Option<String> {
    // Issue #42: files somebody waits for, whatever the torrent does.
    if t.state != StateName::Error
        && let Some(words) = crate::views::check_files::row_words(t)
    {
        return Some(words);
    }
    let rest = t.rest.filter(|_| !t.state.on_files() && t.state != StateName::Error)?;
    let left = bytes(rest.bytes);
    Some(match rest.fraction {
        Some(f) => {
            let p = percent(f64::from(f));
            Lf!("checking files, {p}", "проверка файлов, {p}")
        }
        None if t.state == StateName::Downloading => {
            Lf!("{left} waiting for check", "{left} ждут проверки")
        }
        // It stands: nothing is read till it goes on.
        None => Lf!("{left} not checked yet", "{left} ещё не проверено"),
    })
}

/// The same under Classic's bars, as [`check_aside`]: the word, then what follows it.
pub fn rest_aside(t: &Torrent) -> Option<(&'static str, String)> {
    let rest = t.rest.filter(|r| r.fraction.is_none())?;
    let left = bytes(rest.bytes);
    match t.state {
        StateName::Downloading => Some((
            L("Waiting for check", "Ждёт проверки"),
            Lf!(
                "{left} on the disk; what is missing downloads meanwhile",
                "{left} на диске; недостающее пока качается",
            ),
        )),
        StateName::Paused | StateName::Queued => Some((
            L("Not checked yet", "Ещё не проверено"),
            Lf!("{left} on the disk", "{left} на диске"),
        )),
        _ => None,
    }
}

/// A time left would mean nothing now: a dash for it, not the ∞ of a download that stands for
/// want of speed (queued, paused, nobody to download from). Nothing is left (finished, or seeded
/// through the VPN as it is), its files are checked or moved, it is in error, what it has waits
/// for a check, or it waits for its session or its turn to be loaded.
pub fn no_time_left(t: &Torrent) -> bool {
    t.finished
        || t.kind == Kind::Air
        || t.state.on_files()
        || share_unknown(t)
        || matches!(
            t.state,
            StateName::Error
                | StateName::Loading
                | StateName::WaitingNetwork
                | StateName::WaitingAdapter
        )
}

/// Seconds until all of `list` that runs or waits its turn is here, at the speeds of now: what the
/// queue's tile, the mini window and the panel of several picked say. No sooner than the slowest
/// of them says of itself in the list, and no sooner than all that is to come takes at their speeds
/// together (the rest of the queue comes after those that run). None while nothing comes in.
pub fn all_done_in<'a>(list: impl IntoIterator<Item = &'a Torrent>) -> Option<u64> {
    let (mut left, mut rate, mut slowest) = (0u128, 0u128, 0u64);
    for t in list.into_iter().filter(|t| t.kind == Kind::Intake && !t.finished) {
        match t.state {
            StateName::Downloading => {
                rate += u128::from(t.down_bps);
                slowest = slowest.max(t.eta_secs.filter(|_| t.down_bps > 0).unwrap_or(0));
            }
            StateName::Queued => {}
            _ => continue,
        }
        left += u128::from(t.selected_bytes.saturating_sub(t.progress_bytes));
    }
    if left == 0 || rate == 0 {
        return None;
    }
    Some(u64::try_from(left.div_ceil(rate)).unwrap_or(u64::MAX).max(slowest))
}

/// What was asked of it and has not begun (issue #50), or a check that reads nothing now, as the
/// details say it: the word, then what follows. The same
/// words in Tablo's status line and under Classic's bars.
pub fn check_aside(t: &Torrent) -> Option<(&'static str, &'static str)> {
    // Short: a narrow column cuts what follows the word.
    if let Some(asked) = t.asked {
        Some((asked_word(asked), asked_after()))
    } else if t.check_waits() {
        Some((
            L("Waiting for check", "Ждёт проверки"),
            L("in the line of checks", "в очереди проверок"),
        ))
    } else if check_paused(t) {
        Some((
            L("Check paused", "Проверка на паузе"),
            L("starts over when resumed", "начнётся заново"),
        ))
    } else {
        None
    }
}

/// Issue #9: what the check of the files reads now, as the details say it: the word, then the
/// file and how far into it («Checking» · «Episode 3.mkv, 1.2 GB of 4.0 GB»). A quick check of
/// the saved progress reads a few pieces of each file: it counts them. None while nothing is read.
pub fn check_now(t: &Torrent) -> Option<(&'static str, String)> {
    // Issue #42: a file somebody asked about.
    if let Some(f) = t.file_check.as_ref().and_then(|c| c.file.as_ref()) {
        let (name, a, b) = (f.path.last().cloned().unwrap_or_default(), bytes(f.checked), bytes(f.length));
        return Some((
            L("Checking a file", "Проверяется файл"),
            Lf!("{name}, {a} of {b}", "{name}, {a} из {b}"),
        ));
    }
    // Issue #32: a download's files are read while it goes on.
    let reads = t.state == StateName::Checking
        || (t.state == StateName::Downloading && t.rest.is_some_and(|r| r.fraction.is_some()));
    let c = t.check.as_ref().filter(|_| reads)?;
    let f = c.file.as_ref()?;
    let name = f.path.last().cloned().unwrap_or_default();
    Some(match c.phase {
        CheckPhase::Quick { done, total } => (
            L("Quick check", "Быстрая проверка"),
            Lf!("{name}, piece {done} of {total}", "{name}, кусок {done} из {total}"),
        ),
        CheckPhase::Full | CheckPhase::Waiting => {
            let (a, b) = (bytes(f.checked), bytes(f.length));
            (
                L("Checking", "Проверяется"),
                Lf!("{name}, {a} of {b}", "{name}, {a} из {b}"),
            )
        }
    })
}

/// The second line of a list row. `queue_no` is the place in line among queued torrents.
pub fn line(t: &Torrent, queue_no: Option<u32>) -> String {
    if let Some(d) = t.direct.as_ref().filter(|_| t.state != StateName::Error) {
        return file_line(t, d);
    }
    if let Some(asked) = t.asked {
        return format!("{} · {}", asked_low(asked), asked_after());
    }
    match t.state {
        StateName::Error => {
            // In the row's lower case, like the other lines; the details say it as a sentence.
            // A torrent's error is its own (files, storage), not a tracker's: a path holding a
            // network word must not read as "the tracker's address was not found".
            return t.error.as_deref().map_or_else(
                || L("error", "ошибка").to_owned(),
                |e| after_colon(&engine_text(e)),
            );
        }
        StateName::Checking if t.check_waits() => {
            // The words of `check_aside`: the row, the details and Classic's pane say the same.
            return L(
                "waiting for check · in the line of checks",
                "ждёт проверки · в очереди проверок",
            )
            .to_owned();
        }
        StateName::Checking => {
            let p = percent(t.check_fraction.unwrap_or(0.0) as f64);
            // A quick check reads a few pieces against the progress saved last time.
            if t.check.as_ref().is_some_and(|c| matches!(c.phase, CheckPhase::Quick { .. })) {
                return Lf!("quick check · {p}", "быстрая проверка · {p}");
            }
            return Lf!("checking files · {p}", "проверка файлов · {p}");
        }
        // What it had is not known until the check runs again: no «0 B of 4 GB».
        StateName::Paused if check_paused(t) => {
            return L(
                "check paused · starts over when resumed",
                "проверка на паузе · начнётся заново",
            )
            .to_owned();
        }
        StateName::Moving => {
            let p = percent(t.check_fraction.unwrap_or(0.0) as f64);
            return Lf!("moving files · {p}", "перенос файлов · {p}");
        }
        _ => {}
    }
    let mut parts: Vec<String> = Vec::new();
    if t.kind == Kind::Air {
        if let Some(stop) = Stop::of(t) {
            parts.push(stop.low().to_owned());
            if stop == Stop::Limit {
                parts.extend(stops::limit_facts_short(t));
            }
            parts.push(sent(t));
        } else if t.state == StateName::Seeding {
            parts.extend(given_back(t));
            parts.push(peers(t));
        } else {
            parts.push(sent(t));
        }
        parts.extend(rest_words(t));
        return parts.join(" · ");
    }
    let of = |a: u64, b: u64| {
        let (a, b) = (bytes(a), bytes(b));
        Lf!("{a} of {b}", "{a} из {b}")
    };
    match t.state {
        StateName::Downloading => {
            parts.push(of(t.progress_bytes, t.selected_bytes));
            parts.extend(rest_words(t));
            if let Some(eta) = t.eta_secs.filter(|_| t.down_bps > 0) {
                let d = crate::format::eta(eta);
                parts.push(Lf!("{d} left", "ещё {d}"));
            }
            parts.push(peers(t));
        }
        StateName::Queued => {
            parts.push(queued_text(queue_no));
            parts.push(bytes(t.selected_bytes));
            parts.extend(rest_words(t));
        }
        // Its sign and the right column say that it stands; what stopped it but its person, the
        // line says first (issue #39).
        StateName::Paused => {
            if let Some(stop) = Stop::of(t).filter(|s| *s != Stop::ByHand) {
                parts.push(stop.low().to_owned());
            }
            if t.finished {
                parts.extend([downloaded(), sent(t)]);
            } else {
                parts.push(of(t.progress_bytes, t.selected_bytes));
            }
            parts.extend(rest_words(t));
        }
        StateName::Seeding => {
            parts.push(downloaded());
            parts.extend(given_back(t));
            if t.peers_connected > 0 {
                parts.push(peers(t));
            }
            parts.extend(rest_words(t));
        }
        // Which limit, with its numbers: "limit reached · ratio 3.00 of 3.00".
        StateName::Done => {
            parts.push(Stop::Limit.low().to_owned());
            parts.push(stops::limit_facts_short(t).unwrap_or_else(|| sent(t)));
            parts.extend(rest_words(t));
        }
        // The chip says what is going on; the line keeps the numbers: nothing is lost while it
        // waits to be loaded.
        StateName::WaitingAdapter | StateName::WaitingNetwork | StateName::Loading => {
            // Nothing else in the row says it waits to be loaded: its word first, as a check
            // waiting its turn has («ждёт проверки · …»).
            if t.state == StateName::Loading {
                parts.push(state_word(t).to_owned());
            }
            parts.push(if t.finished {
                format!("{} · {}", downloaded(), sent(t))
            } else if share_unknown(t) {
                // Issue #24: what comes once it is open (it downloads on), not a «0 B of» that
                // reads as lost.
                let size = bytes(t.selected_bytes);
                Lf!("not finished · {size}", "не докачана · {size}")
            } else {
                of(t.progress_bytes, t.selected_bytes)
            })
        }
        StateName::Error | StateName::Checking | StateName::Moving => {}
    }
    if t.note.is_some() {
        // The details say which file and why.
        parts.push(L("a moved file's original stays", "оригинал перенесённого файла остался").to_owned());
    }
    parts.join(" · ")
}

/// The line of a file from a link (issue #46): how much is here, and where it comes from.
fn file_line(t: &Torrent, d: &DirectRow) -> String {
    let mut parts: Vec<String> = Vec::new();
    match t.state {
        StateName::Paused => parts.extend(Stop::of(t).filter(|s| *s != Stop::ByHand).map(|s| s.low().to_owned())),
        StateName::Done | StateName::Queued | StateName::WaitingNetwork => parts.push(state_word(t).to_owned()),
        _ => {}
    }
    if t.finished {
        parts.push(bytes(t.total_bytes));
    } else {
        parts.push(how_much(t, d));
    }
    if let Some(again) = &d.retry {
        parts.push(asked_again(again));
    } else if let Some(eta) = t.eta_secs.filter(|_| t.state == StateName::Downloading && t.down_bps > 0) {
        let time = crate::format::eta(eta);
        parts.push(Lf!("{time} left", "ещё {time}"));
    }
    parts.push(d.host.clone());
    parts.join(" · ")
}

/// "12 MB of 40 MB", or only what came while the server does not say how much there is.
pub fn how_much(t: &Torrent, d: &DirectRow) -> String {
    let here = bytes(t.progress_bytes);
    if d.size_known {
        let all = bytes(t.total_bytes);
        Lf!("{here} of {all}", "{here} из {all}")
    } else {
        Lf!("{here}, size unknown", "{here}, размер неизвестен")
    }
}
