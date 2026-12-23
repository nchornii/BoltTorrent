//! What «Освободить место» knows without the window: the disks of the list, what is finished on
//! one of them and in which order, whose files are shared, and the words.

use std::{collections::HashMap, hash::{DefaultHasher, Hash as _, Hasher as _}};

use crate::{
    api::{DiskRoom, Kind, LastUploads, PauseReason, StateName, Torrent},
    format::{bytes, local},
    i18n::{L, Lf, count, here, has_trash, plural},
    present::copies,
    views::{
        classic::two,
        fixes::{disk_full, disk_of},
    },
};

/// A disk that holds something of the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Disk {
    /// "D:", or a share, or a Mac's disk by its name.
    pub name: String,
    /// A folder of ours on it: what the system is asked about, and what the button opens.
    pub folder: String,
    /// What the torrents of the list take there.
    pub ours: u64,
    /// Air's part of it, which is never deleted: how many torrents and how much.
    pub air: (usize, u64),
    /// What the downloads that run, wait or stopped for lack of room still have to fetch.
    pub need: u64,
    /// The folder most downloads there lie in: where more of them would go. Empty: there are none.
    pub base: String,
}

/// The folder a download lies in, its own folder left out.
fn lies_in(t: &Torrent) -> &str {
    if t.root.is_none() {
        return &t.folder;
    }
    match t.folder.trim_end_matches(['\\', '/']).rfind(['\\', '/']) {
        // "E:\Film" lies in "E:\".
        Some(i) if t.folder[..i].ends_with(':') => &t.folder[..=i],
        Some(i) => &t.folder[..i],
        None => &t.folder,
    }
}

/// What of its size a download still has to put on the disk; `reserved`: files take their whole
/// size at once, so one that began has its place already.
fn still_needs(t: &Torrent, reserved: bool) -> u64 {
    let wants = match t.state {
        StateName::Downloading | StateName::Queued | StateName::Loading | StateName::Checking => true,
        StateName::Paused => t.pause_reason == Some(PauseReason::DiskGuard),
        StateName::Error => disk_full(t),
        _ => false,
    };
    if t.finished || t.kind != Kind::Intake || !wants {
        return 0;
    }
    if reserved && t.progress_bytes > 0 && t.state != StateName::Error {
        return 0;
    }
    t.selected_bytes.saturating_sub(t.progress_bytes)
}

/// The disks of `list`, the one of `home` (the folder of new downloads) first, then the fullest of
/// ours; `asked`: the disk somebody is short of room on, which may hold nothing of ours yet.
pub fn disks(list: &[Torrent], home: &str, asked: Option<&str>, reserved: bool) -> Vec<Disk> {
    // Thousands of torrents lie in a few folders' parents: each folder is asked once.
    let mut at: HashMap<&str, usize> = HashMap::new();
    let mut out: Vec<Disk> = Vec::new();
    let find = |out: &mut Vec<Disk>, folder: &str| {
        let name = disk_of(folder);
        out.iter().position(|d| d.name == name).unwrap_or_else(|| {
            out.push(Disk { name, folder: folder.to_owned(), ..Default::default() });
            out.len() - 1
        })
    };
    if !home.is_empty() {
        find(&mut out, home);
    }
    let mut bases: HashMap<(usize, &str), usize> = HashMap::new();
    for t in list {
        let i = *at.entry(t.folder.as_str()).or_insert_with(|| find(&mut out, &t.folder));
        if t.kind == Kind::Intake {
            *bases.entry((i, lies_in(t))).or_default() += 1;
        }
        let d = &mut out[i];
        d.ours += t.progress_bytes;
        d.need += still_needs(t, reserved);
        if t.kind == Kind::Air {
            d.air.0 += 1;
            d.air.1 += t.progress_bytes;
        }
    }
    let mut most: Vec<usize> = vec![0; out.len()];
    for ((i, folder), n) in bases {
        // Of two alike the first by name, so that it is the same with every look.
        if (n, folder) > (most[i], out[i].base.as_str()) {
            (most[i], out[i].base) = (n, folder.to_owned());
        }
    }
    if !home.is_empty() {
        // New downloads go there anyway.
        out[0].base = home.to_owned();
    }
    if let Some(name) = asked.filter(|name| out.iter().all(|d| d.name != **name)) {
        out.push(Disk { name: name.to_owned(), folder: root_of(name), ..Default::default() });
    }
    let first = usize::from(!home.is_empty()).min(out.len());
    out[first..].sort_by_key(|d| std::cmp::Reverse(d.ours));
    out
}

/// A folder on the disk `disk_of` calls so.
fn root_of(name: &str) -> String {
    if name.ends_with(':') {
        format!("{name}\\")
    } else if cfg!(target_os = "macos") && !name.starts_with('/') {
        format!("/Volumes/{name}")
    } else {
        name.to_owned()
    }
}

/// What the downloads on this disk still have to fetch: `disks` for one of them.
pub fn need_on(list: &[Torrent], disk: &str, reserved: bool) -> u64 {
    let mut of: HashMap<&str, bool> = HashMap::new();
    list.iter()
        .map(|t| (t, still_needs(t, reserved)))
        .filter(|(t, n)| {
            *n > 0 && *of.entry(t.folder.as_str()).or_insert_with(|| disk_of(&t.folder) == disk)
        })
        .map(|(_, n)| n)
        .sum()
}

/// How much more the downloads of a disk need than it has; `keep`: what the guard leaves free.
pub fn short(d: &Disk, room: DiskRoom, keep: u64) -> u64 {
    if d.need == 0 { 0 } else { (d.need + keep).saturating_sub(room.free) }
}

/// A finished download that can go.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub hash: String,
    pub name: String,
    pub size: u64,
    /// When it uploaded last, as far as anybody counted.
    pub last: Option<u64>,
}

/// Finished, on the regular network, its files where they belong: it may be offered.
fn offered(t: &Torrent) -> bool {
    t.kind == Kind::Intake
        && t.finished
        && t.progress_bytes > 0
        && !matches!(t.state, StateName::Moving | StateName::Error)
}

/// What can go from `disk`: the biggest first, or those that gave nothing for the longest time.
pub fn rows(list: &[Torrent], disk: &str, old_first: bool, last: &LastUploads, now: u64) -> Vec<Row> {
    let mut of: HashMap<&str, bool> = HashMap::new();
    let mut out: Vec<Row> = list
        .iter()
        .filter(|t| offered(t))
        .filter(|t| *of.entry(t.folder.as_str()).or_insert_with(|| disk_of(&t.folder) == disk))
        .map(|t| Row {
            hash: t.info_hash.clone(),
            name: t.name.clone(),
            size: t.progress_bytes,
            last: if t.up_bps > 0 { Some(now) } else { last.at_unix.get(&t.info_hash).copied() },
        })
        .collect();
    if old_first {
        out.sort_by(|a, b| (a.last, b.size, &a.hash).cmp(&(b.last, a.size, &b.hash)));
    } else {
        out.sort_by(|a, b| (b.size, &a.hash).cmp(&(a.size, &b.hash)));
    }
    out
}

/// Tells one list from another without making its rows: which torrents, where, and of those that
/// can go how big. Speeds and progress change nothing in it.
pub fn print_of(list: &[Torrent]) -> u64 {
    let mut h = DefaultHasher::new();
    for t in list {
        (&t.info_hash, &t.folder, offered(t).then_some(t.progress_bytes)).hash(&mut h);
    }
    h.finish()
}

/// The downloads whose files may be another torrent's too: they lie in one folder, or one's folder
/// is inside the other's. Few of thousands: only these are worth the engine's look.
pub fn may_share(list: &[Torrent]) -> Vec<String> {
    let place = |t: &Torrent| {
        let folder = t.folder.trim_end_matches(['\\', '/']).to_lowercase();
        // Straight in a folder with others: its file is what tells it from them.
        if t.root.is_none() && t.kind == Kind::Intake {
            format!("{folder}\\{}\\{}", t.original_name.to_lowercase(), t.total_bytes)
        } else {
            folder
        }
    };
    let mut there: HashMap<String, usize> = HashMap::new();
    for t in list {
        *there.entry(place(t)).or_default() += 1;
    }
    let above = |mut p: &str| {
        while let Some(i) = p.rfind(['\\', '/']) {
            p = &p[..i];
            if there.contains_key(p) {
                return true;
            }
        }
        false
    };
    // Air's folders inside a download's.
    let mut holds = std::collections::HashSet::new();
    for t in list.iter().filter(|t| t.kind == Kind::Air) {
        let of = place(t);
        let mut p = of.as_str();
        while let Some(i) = p.rfind(['\\', '/']) {
            p = &p[..i];
            holds.insert(p.to_owned());
        }
    }
    list.iter()
        .filter(|t| offered(t))
        .filter(|t| {
            let p = place(t);
            there[&p] > 1 || holds.contains(&p) || above(&p)
        })
        .map(|t| t.info_hash.clone())
        .collect()
}

/// Another disk of the list with the most room, for downloads to be moved to: its place among
/// `disks`, and how much it takes. What the guard keeps and what its own downloads still need is
/// not for them.
pub fn other_disk(
    disks: &[Disk],
    rooms: &HashMap<String, Option<DiskRoom>>,
    from: &str,
    keep: u64,
) -> Option<(usize, u64)> {
    let of = disks.iter().enumerate().filter(|(_, d)| d.name != from && !d.base.is_empty());
    let room = of.filter_map(|(i, d)| {
        let free = rooms.get(&d.name).copied().flatten()?.free;
        Some((i, free.saturating_sub(keep + d.need)))
    });
    room.filter(|(_, takes)| *takes > 0).max_by_key(|(_, takes)| *takes)
}

// ---- the words ----------------------------------------------------------------------------------

/// The question before moving: title and text; `to`: the disk, `folder`: where on it.
pub fn move_words(p: Picked, only: Option<&str>, to: &str, folder: &str) -> [String; 2] {
    let what = what_of(p, only);
    let size = bytes(p.bytes);
    [
        Lf!("Move {what} to {to}?", "Перенести {what} на\u{a0}{to}?"),
        Lf!(
            "The files ({size}) go to {folder}. Seeding goes on from there.",
            "Файлы ({size}) лягут в\u{a0}{folder}. Раздача продолжится оттуда.",
        ),
    ]
}

/// «Sintel», «3 раздачи».
fn what_of(p: Picked, only: Option<&str>) -> String {
    match only {
        Some(name) => Lf!("“{name}”", "«{name}»"),
        None => count(p.n as u64, ["torrent", "torrents"], ["раздачу", "раздачи", "раздач"]),
    }
}

fn day_of(unix: u64) -> String {
    crate::format::day_month_whole(local(unix).date_naive())
}

/// When it uploaded last, in days: «отдавала 3 дня назад».
pub fn last_words(t: &Torrent, last: Option<u64>, since: Option<u64>, now: u64) -> String {
    if t.up_bps > 0 {
        return L("uploading now", "отдаёт сейчас").to_owned();
    }
    if t.uploaded_bytes == 0 {
        return L("nothing uploaded yet", "ещё ничего не отдала").to_owned();
    }
    let Some(at) = last else {
        // Nobody saw it upload since the days are counted, or since it came.
        let from = since.unwrap_or(0).max(t.finished_unix.unwrap_or(t.added_unix));
        return Lf!("no upload since {day}", "не отдавала с\u{a0}{day}", day = day_of(from));
    };
    let days = (local(now).date_naive() - local(at).date_naive()).num_days().max(0) as u64;
    match days {
        0 => L("last upload today", "отдавала сегодня").to_owned(),
        1 => L("last upload yesterday", "отдавала вчера").to_owned(),
        2..=59 => {
            let n = count(days, ["day", "days"], ["день", "дня", "дней"]);
            Lf!("last upload {n} ago", "отдавала {n} назад")
        }
        _ => {
            let n = count(days / 30, ["month", "months"], ["месяц", "месяца", "месяцев"]);
            Lf!("last upload {n} ago", "отдавала {n} назад")
        }
    }
}

/// It seeds on towards a share limit it has not reached: some trackers count that.
pub fn owes(t: &Torrent) -> Option<f32> {
    t.ratio_limit
        .filter(|&limit| t.state != StateName::Done && copies(t) + 1e-3 < f64::from(limit))
}

/// The second line of a row: what it gave, of how much, and when last.
pub fn row_words(t: &Torrent, last: Option<u64>, since: Option<u64>, now: u64) -> String {
    let when = last_words(t, last, since, now);
    if t.uploaded_bytes == 0 {
        return when;
    }
    // As the row of the list says it, with the share limit it is still on its way to.
    let gave = match owes(t) {
        Some(limit) => crate::stops::ratio_fact(copies(t), f64::from(limit)),
        None => Lf!("ratio {ratio}", "рейтинг {ratio}", ratio = two(copies(t))),
    };
    format!("{gave} · {when}")
}

/// What is ticked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    pub n: usize,
    pub bytes: u64,
    /// Of private trackers, and those still short of their share limit.
    pub private: usize,
    pub owing: usize,
}

/// The two lines at the foot: what removing the ticked ones gives, and what that means.
pub fn sum_words(p: Picked, disk: &str, room: Option<DiskRoom>, short: u64, bin: bool) -> [String; 2] {
    if p.n == 0 {
        let next = L("Tick what you no longer need", "Отметьте то, что больше не нужно");
        return [L("Nothing is ticked", "Ничего не отмечено").to_owned(), next.to_owned()];
    }
    let size = bytes(p.bytes);
    if bin {
        return [
            if has_trash() {
                Lf!("{size} go to the Trash", "В корзину: {size}")
            } else {
                here(Lf!("{size} go to the Recycle Bin", "В корзину: {size}"))
            },
            L("The space is free once you empty it", "Место освободится, когда вы её очистите").to_owned(),
        ];
    }
    let frees = Lf!("Frees {size}", "Освободится {size}");
    let then = match (short, room) {
        (0, None) => String::new(),
        (0, Some(room)) => {
            let free = bytes(room.free + p.bytes);
            match disk.is_empty() {
                false => Lf!(
                    "{disk} will have {free} free",
                    "На\u{a0}{disk} станет свободно {free}",
                ),
                true => Lf!("{free} will be free", "Станет свободно {free}"),
            }
        }
        (short, _) if p.bytes >= short => {
            L("Enough for the downloads", "Загрузкам этого хватит").to_owned()
        }
        (short, _) => {
            let more = bytes(short - p.bytes);
            Lf!("The downloads need {more} more", "Загрузкам нужно ещё {more}")
        }
    };
    [frees, then]
}

/// The two lines at the foot when the ticked ones can also be moved to another disk: both ways
/// free the same, the bin only later.
pub fn sum_with_move(p: Picked, disk: &str, room: Option<DiskRoom>, short: u64, bin: bool) -> [String; 2] {
    if !bin || p.n == 0 {
        return sum_words(p, disk, room, short, false);
    }
    let size = bytes(p.bytes);
    [
        Lf!("{size} ticked", "Отмечено {size}"),
        L(
            "Moving frees it at once, the Recycle Bin has to be emptied",
            "Перенос освободит место сразу, корзину нужно ещё очистить",
        )
        .to_owned(),
    ]
}

/// What speaks against removing them, as a sentence.
fn against(p: Picked) -> Option<String> {
    let of = |n: usize, en: [&'static str; 2], ru: [&'static str; 3]| {
        (n > 0).then(|| plural(n as u64, en, ru))
    };
    let private = of(
        p.private,
        ["is from a private tracker", "are from private trackers"],
        ["с\u{a0}закрытого трекера", "с\u{a0}закрытых трекеров", "с\u{a0}закрытых трекеров"],
    );
    let owing = of(
        p.owing,
        ["has not reached its share limit yet", "have not reached their share limit yet"],
        [
            "ещё не\u{a0}дошла до\u{a0}предела раздачи",
            "ещё не\u{a0}дошли до\u{a0}предела раздачи",
            "ещё не\u{a0}дошли до\u{a0}предела раздачи",
        ],
    );
    let said = if p.n == 1 {
        match (private, owing) {
            (Some(a), Some(b)) => Lf!("It {a} and {b}.", "Она {a} и {b}."),
            (Some(a), None) | (None, Some(a)) => Lf!("It {a}.", "Она {a}."),
            (None, None) => return None,
        }
    } else {
        let (n, m) = (p.private, p.owing);
        match (private, owing) {
            (Some(a), Some(b)) => Lf!(
                "{n} of them {a} and {m} {b}.",
                "Из них {n} {a} и {m} {b}.",
            ),
            (Some(a), None) => Lf!("{n} of them {a}.", "Из них {n} {a}."),
            (None, Some(b)) => Lf!("{m} of them {b}.", "Из них {m} {b}."),
            (None, None) => return None,
        }
    };
    Some(said)
}

/// The one question before it: title and text.
pub fn question_words(p: Picked, only: Option<&str>, bin: bool) -> [String; 2] {
    let what = what_of(p, only);
    let title = Lf!("Delete {what} with files?", "Удалить {what} вместе с\u{a0}файлами?");
    let size = bytes(p.bytes);
    let mut text = if bin && has_trash() {
        Lf!(
            "The files ({size}) go to the Trash. The space is free once you empty it.",
            "Файлы ({size}) окажутся в\u{a0}корзине. Место освободится, когда вы её очистите.",
        )
    } else if bin {
        here(Lf!(
            "The files ({size}) go to the Recycle Bin. The space is free once you empty it.",
            "Файлы ({size}) окажутся в\u{a0}корзине. Место освободится, когда вы её очистите.",
        ))
    } else {
        Lf!(
            "This frees {size}. The files can't be restored.",
            "Освободится {size}. Вернуть файлы будет нельзя.",
        )
    };
    if let Some(but) = against(p) {
        text.push(' ');
        text.push_str(&but);
    }
    [title, text]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{Lang, TEST_LOCK, set_lang},
        views::list::sort::tests::torrent,
    };

    const NOW: u64 = 1_797_940_000;
    const DAY: u64 = 86_400;

    fn done(name: &str, folder: &str, gb: u64) -> Torrent {
        let mut t = torrent(name, Kind::Intake, StateName::Seeding);
        (t.finished, t.folder, t.root) = (true, format!("{folder}\\{name}"), Some(name.into()));
        (t.total_bytes, t.selected_bytes, t.progress_bytes) = (gb << 30, gb << 30, gb << 30);
        (t.up_bps, t.uploaded_bytes, t.ratio_limit) = (0, gb << 30, None);
        t
    }

    #[cfg(windows)]
    fn names(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    #[cfg(windows)]
    fn a_disk_counts_what_lies_on_it_and_what_is_still_to_come() {
        let mut stopped = done("stopped", "d:\\Films", 10);
        (stopped.finished, stopped.state) = (false, StateName::Error);
        stopped.progress_bytes = 1 << 30;
        stopped.error = Some("no room. (os error 112)".into());
        let mut waits = stopped.clone();
        (waits.state, waits.progress_bytes) = (StateName::Queued, 0);
        let mut by_hand = waits.clone();
        (by_hand.state, by_hand.pause_reason) = (StateName::Paused, Some(PauseReason::Manual));
        let mut air = done("air", "D:\\Mine", 7);
        air.kind = Kind::Air;
        let list = [done("a", "E:\\Video", 40), stopped, waits, by_hand, air];
        let named = |d: &[Disk]| d.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
        let d = disks(&list, "C:\\Users\\me\\Downloads", Some("E:"), false);
        assert_eq!(named(&d), ["C:", "E:", "D:"]);
        // Asked about one with nothing of ours: it is there all the same.
        let more = disks(&list, "C:\\dl", Some("F:"), false);
        assert_eq!(named(&more), ["C:", "E:", "D:", "F:"]);
        assert_eq!(more[3].folder, "F:\\");
        assert_eq!((d[0].ours, d[0].need), (0, 0), "where new ones go is there, empty");
        assert_eq!((d[2].need, d[2].air), (19 << 30, (1, 7 << 30)), "paused by hand waits for nothing");
        assert_eq!((need_on(&list, "D:", false), need_on(&list, "E:", false)), (19 << 30, 0));
        let room = DiskRoom { free: 4 << 30, total: 100 << 30 };
        assert_eq!(short(&d[2], room, 0), 15 << 30);
        assert_eq!(short(&d[2], room, 5 << 30), 20 << 30, "what the guard keeps is not for them");
        assert_eq!(short(&d[1], room, 5 << 30), 0, "nobody needs anything there");
        // Files that take their whole size at once have it already.
        let mut runs = list[1].clone();
        (runs.state, runs.error) = (StateName::Downloading, None);
        assert_eq!(disks(&[runs], "", None, true)[0].need, 0);
    }

    #[test]
    #[cfg(windows)]
    fn downloads_move_to_the_roomiest_other_disk() {
        let gb = |n: u64| n << 30;
        let room = |free: u64| Some(DiskRoom { free: gb(free), total: gb(1000) });
        let mut loose = done("loose", "E:\\Video", 1);
        (loose.folder, loose.root) = ("E:\\Video".into(), None);
        let mut waits = done("waits", "E:\\New", 30);
        (waits.finished, waits.state, waits.progress_bytes) = (false, StateName::Queued, 0);
        let mut air = done("air", "G:\\Mine", 7);
        air.kind = Kind::Air;
        let list = [
            done("a", "D:\\x", 40),
            done("b", "E:\\Video", 4),
            loose,
            waits,
            air,
            done("top", "F:", 1),
        ];
        let d = disks(&list, "D:\\Downloads", None, false);
        let base = |n: &str| d.iter().find(|d| d.name == n).unwrap().base.as_str();
        assert_eq!((base("D:"), base("E:"), base("F:"), base("G:")), ("D:\\Downloads", "E:\\Video", "F:\\", ""));
        let mut rooms: HashMap<String, Option<DiskRoom>> =
            [("D:", room(1)), ("E:", room(500)), ("F:", room(400)), ("G:", room(900))]
                .map(|(n, r)| (n.to_owned(), r))
                .into();
        let to = |rooms: &_, from: &str, keep| {
            other_disk(&d, rooms, from, gb(keep)).map(|(i, takes)| (d[i].name.as_str(), takes >> 30))
        };
        assert_eq!(to(&rooms, "D:", 10), Some(("E:", 460)), "less the guard's and its own download's");
        assert_eq!(to(&rooms, "E:", 10), Some(("F:", 390)), "a disk of Air alone is not offered");
        rooms.insert("E:".into(), None);
        assert_eq!(to(&rooms, "D:", 10), Some(("F:", 390)), "one that does not answer");
        rooms.insert("F:".into(), room(5));
        assert_eq!(to(&rooms, "D:", 10), None);
    }

    #[test]
    #[cfg(windows)]
    fn the_biggest_or_the_quietest_come_first() {
        let mut busy = done("busy", "D:\\x", 5);
        busy.up_bps = 10;
        let mut moving = done("moving", "D:\\x", 99);
        moving.state = StateName::Moving;
        let mut air = done("air", "D:\\x", 98);
        air.kind = Kind::Air;
        let list = [
            done("small", "D:\\x", 1),
            busy,
            done("big", "D:\\x", 50),
            done("never", "D:\\x", 2),
            done("elsewhere", "E:\\x", 77),
            moving,
            air,
        ];
        let mut last = LastUploads { since_unix: Some(NOW - 90 * DAY), ..Default::default() };
        last.at_unix.insert(list[0].info_hash.clone(), NOW - 40 * DAY);
        last.at_unix.insert(list[2].info_hash.clone(), NOW - DAY);
        assert_eq!(names(&rows(&list, "D:", false, &last, NOW)), ["big", "busy", "never", "small"]);
        assert_eq!(names(&rows(&list, "D:", true, &last, NOW)), ["never", "small", "big", "busy"]);
        // A speed is no news for the list, a size or a place is.
        let print = print_of(&list);
        let mut later = list.clone();
        later[1].up_bps = 0;
        assert_eq!(print_of(&later), print);
        later[1].folder = "E:\\x\\busy".into();
        assert_ne!(print_of(&later), print);
    }

    #[test]
    fn only_neighbours_are_worth_a_look() {
        let mut flat = done("flat", "D:\\x", 1);
        (flat.folder, flat.root) = ("D:\\x".into(), None);
        let mut beside = flat.clone();
        (beside.info_hash, beside.original_name) = ("b".repeat(40), "another file".into());
        let mut air = done("pack", "D:\\X", 3);
        (air.kind, air.info_hash, air.root) = (Kind::Air, "c".repeat(40), None);
        let mut inside = done("deep", "D:\\y", 3);
        inside.info_hash = "e".repeat(40);
        let mut held = air.clone();
        (held.folder, held.info_hash) = ("D:\\y\\deep\\one".into(), "f".repeat(40));
        let pack = done("pack", "D:\\x", 3);
        let list = [flat, beside, air, pack.clone(), done("alone", "D:\\x", 4), inside.clone(), held];
        assert_eq!(may_share(&list), [pack.info_hash.clone(), inside.info_hash.clone()]);
    }

    #[test]
    fn a_row_says_when_it_gave_last() {
        let _g = TEST_LOCK.lock();
        let mut t = done("a", "D:\\x", 1);
        t.finished_unix = Some(NOW - 200 * DAY);
        set_lang(Lang::Ru);
        let said = |t: &Torrent, ago: Option<u64>| {
            last_words(t, ago.map(|d| NOW - d * DAY), Some(NOW - 30 * DAY), NOW).replace('\u{a0}', " ")
        };
        assert_eq!(said(&t, Some(0)), "отдавала сегодня");
        assert_eq!(said(&t, Some(1)), "отдавала вчера");
        assert_eq!(said(&t, Some(3)), "отдавала 3 дня назад");
        assert_eq!(said(&t, Some(75)), "отдавала 2 месяца назад");
        assert!(said(&t, None).starts_with("не отдавала с "), "{}", said(&t, None));
        t.uploaded_bytes = 0;
        assert_eq!(said(&t, None), "ещё ничего не отдала");
        t.up_bps = 5;
        assert_eq!(said(&t, None), "отдаёт сейчас");
        set_lang(Lang::En);
        assert_eq!(last_words(&t, None, None, NOW), "uploading now");
        (t.up_bps, t.ratio_limit) = (0, Some(2.));
        assert_eq!(row_words(&t, None, None, NOW), "nothing uploaded yet", "said once");
        t.uploaded_bytes = 1 << 29;
        let said = row_words(&t, Some(NOW - 5 * DAY), None, NOW);
        assert_eq!(said, "ratio 0.50 of 2.00 · last upload 5 days ago");
        t.state = StateName::Done;
        assert_eq!(owes(&t), None, "stopped at another limit: it owes nothing");
    }

    #[test]
    fn the_foot_tells_what_it_gives() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let room = Some(DiskRoom { free: 1 << 30, total: 100 << 30 });
        let p = |gb: u64| Picked { n: 1, bytes: gb << 30, ..Default::default() };
        let say = |p, short: u64, bin| {
            sum_words(p, "D:", room, short << 30, bin).map(|s| s.replace('\u{a0}', " "))
        };
        assert_eq!(say(Picked::default(), 5, false)[0], "Ничего не отмечено");
        assert_eq!(say(p(3), 0, false), ["Освободится 3,0 ГБ", "На D: станет свободно 4,0 ГБ"]);
        assert_eq!(say(p(3), 5, false)[1], "Загрузкам нужно ещё 2,0 ГБ");
        assert_eq!(say(p(5), 5, false)[1], "Загрузкам этого хватит");
        // The bin keeps the files: nothing is free yet, and nothing is promised.
        assert_eq!(say(p(5), 5, true), ["В корзину: 5,0 ГБ", "Место освободится, когда вы её очистите"]);
        let both = |p, bin| sum_with_move(p, "D:", room, 0, bin).map(|s| s.replace('\u{a0}', " "));
        assert_eq!(both(p(3), false), ["Освободится 3,0 ГБ", "На D: станет свободно 4,0 ГБ"]);
        assert_eq!(both(p(3), true)[0], "Отмечено 3,0 ГБ");
        assert!(both(p(3), true)[1].starts_with("Перенос освободит место сразу"));
        assert_eq!(both(Picked::default(), true)[0], "Ничего не отмечено");
        let [title, text] = move_words(p(5), Some("Sintel"), "E:", "E:\\Video").map(|s| s.replace('\u{a0}', " "));
        assert_eq!(title, "Перенести «Sintel» на E:?");
        assert_eq!(text, "Файлы (5,0 ГБ) лягут в E:\\Video. Раздача продолжится оттуда.");
        let [title, text] = question_words(p(5), Some("Sintel"), false).map(|s| s.replace('\u{a0}', " "));
        assert_eq!(title, "Удалить «Sintel» вместе с файлами?");
        assert_eq!(text, "Освободится 5,0 ГБ. Вернуть файлы будет нельзя.");
        let three = Picked { n: 3, bytes: 5 << 30, private: 1, owing: 2 };
        let [title, text] = question_words(three, None, true).map(|s| s.replace('\u{a0}', " "));
        assert_eq!(title, "Удалить 3 раздачи вместе с файлами?");
        assert!(text.ends_with("Из них 1 с закрытого трекера и 2 ещё не дошли до предела раздачи."), "{text}");
        assert!(text.contains("в корзине"), "{text}");
        let one = Picked { n: 1, bytes: 5 << 30, private: 1, owing: 1 };
        let said = against(one).unwrap().replace('\u{a0}', " ");
        assert_eq!(said, "Она с закрытого трекера и ещё не дошла до предела раздачи.");
        set_lang(Lang::En);
        assert_eq!(against(Picked { n: 4, owing: 3, ..one }).unwrap(), "1 of them is from a private tracker and 3 have not reached their share limit yet.");
        assert_eq!(against(Picked { n: 4, ..Default::default() }), None);
    }
}
