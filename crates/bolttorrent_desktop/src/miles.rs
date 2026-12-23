//! The road of copies («вехи»): where a torrent stands between two milestones, what it has grown
//! into and when the next one may come.
//!
//! The milestones go on without an end (1, 2, 5, 10, 20, 50, 100 …, `copy_milestones`); every
//! tenfold opens a [`Rank`]. The strip of a row, the details panel, Classic's facts, the journal
//! and the note about a new rank all read them from here.

use crate::{
    api::{Snapshot, StateName, Torrent, copy_milestones},
    format::{NB, bytes, percent, ratio},
    i18n::{L, Lf, count, plural},
    present::copies,
    views::classic::grouped,
};

/// What a torrent has grown into by the copies it gave away: the copies are the trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Shoot,
    Tree,
    Grove,
    Forest,
    Taiga,
}

impl Rank {
    pub const ALL: [Rank; 5] = [
        Rank::Shoot,
        Rank::Tree,
        Rank::Grove,
        Rank::Forest,
        Rank::Taiga,
    ];

    /// The milestone that opens it: 1, 10, 100, 1000, 10 000.
    pub fn opens_at(self) -> u32 {
        10u32.pow(self as u32)
    }

    /// The rank of `c` copies; None before the first one.
    pub fn of(c: f64) -> Option<Rank> {
        Rank::ALL
            .into_iter()
            .rev()
            .find(|r| c >= f64::from(r.opens_at()))
    }

    /// The rank that the milestone `m` opens.
    pub fn opened_by(m: u32) -> Option<Rank> {
        Rank::ALL.into_iter().find(|r| r.opens_at() == m)
    }

    pub fn name(self) -> &'static str {
        match self {
            Rank::Shoot => L("Sprout", "Росток"),
            Rank::Tree => L("Tree", "Дерево"),
            Rank::Grove => L("Grove", "Роща"),
            Rank::Forest => L("Forest", "Лес"),
            Rank::Taiga => L("Taiga", "Тайга"),
        }
    }

    /// Its mark in the icon set: solid once reached, a line while it is ahead.
    pub fn icon(self) -> &'static str {
        match self {
            Rank::Shoot => "shoot",
            Rank::Tree => "tree",
            Rank::Grove => "grove",
            Rank::Forest => "forest",
            Rank::Taiga => "taiga",
        }
    }
}

/// Where some copies stand on the road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub copies: f64,
    /// The last milestone passed; 0 before the first copy.
    pub last: u32,
    /// The next one (None only where `u32` ends).
    pub next: Option<u32>,
    /// How far from the last to the next, 0..1.
    pub share: f32,
}

impl Place {
    pub fn of(c: f64) -> Place {
        let next = copy_milestones().find(|&m| f64::from(m) > c);
        let last = copy_milestones()
            .take_while(|&m| f64::from(m) <= c)
            .last()
            .unwrap_or(0);
        let share = next.map_or(1., |n| {
            ((c - f64::from(last)) / f64::from(n - last)).clamp(0., 1.) as f32
        });
        Place {
            copies: c,
            last,
            next,
            share,
        }
    }

    pub fn rank(&self) -> Option<Rank> {
        Rank::of(self.copies)
    }

    /// The milestones of this tenfold already behind and still ahead, beside the step being
    /// walked: at 41×, whose step is 20 → 50, they are [20] and [100]. None before the first
    /// copy, which is a step of its own.
    pub fn beside(&self) -> (Vec<u32>, Vec<u32>) {
        if self.last == 0 {
            return (Vec::new(), Vec::new());
        }
        let from = 10u32.pow(self.last.ilog10());
        let end = from.saturating_mul(10);
        let behind = copy_milestones()
            .filter(|&m| m > from && m <= self.last)
            .collect();
        let ahead = copy_milestones()
            .filter(|&m| self.next.is_some_and(|n| m > n) && m <= end)
            .collect();
        (behind, ahead)
    }

    /// What lies past the next milestone: two more, and the next rank's own if it is not one of
    /// them, so a name is always in sight.
    pub fn later(&self) -> Vec<u32> {
        let Some(next) = self.next else {
            return Vec::new();
        };
        let mut out: Vec<u32> = copy_milestones().filter(|&m| m > next).take(2).collect();
        let rank = Rank::ALL
            .into_iter()
            .map(Rank::opens_at)
            .find(|&m| m > next);
        if let Some(m) = rank.filter(|m| !out.contains(m)) {
            out.push(m);
        }
        out
    }
}

/// "50×", "10 000×".
pub fn mile(m: u32) -> String {
    if m < 10_000 {
        format!("{m}×")
    } else {
        format!("{}×", grouped(u64::from(m)))
    }
}

/// The bytes still to give until `m` copies of `size` bytes, `sent` given so far.
pub fn left_to(m: u32, size: u64, sent: u64) -> u64 {
    u64::from(m).saturating_mul(size).saturating_sub(sent)
}

// ---- when ---------------------------------------------------------------------------------------

const HOUR: u64 = 3600;
/// Nothing sent for this long: the pace of the day before says nothing about what comes.
const QUIET: u64 = 6 * HOUR;

/// What can be said about the time until the next milestone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// It waits for something (a check, the adapter): nothing to add.
    Waits,
    /// Paused or stopped: the way goes on when the seeding does.
    Stands,
    /// Its share limit stops it before that.
    Limit(f64),
    /// Nothing went out for so many seconds (a day at the most).
    Quiet(u64),
    /// So many seconds at the pace of the last day.
    About(u64),
}

/// The time to `left` more bytes by the pace of the last 24 hours (or since it was added).
pub fn pace(t: &Torrent, goal: u32, left: u64, now: u64) -> Pace {
    match t.state {
        StateName::Paused | StateName::Done => return Pace::Stands,
        StateName::Seeding => {}
        _ => return Pace::Waits,
    }
    if let Some(limit) = stops_at(t).filter(|&l| l < f64::from(goal)) {
        return Pace::Limit(limit);
    }
    let age = now.saturating_sub(t.added_unix);
    let this_hour = now % HOUR;
    let total: u64 = t.up_hours.iter().sum();
    if t.up_bps == 0 {
        // The hours without a byte up to now: the running one and the whole ones before it.
        let empty = t.up_hours.iter().rev().take_while(|&&b| b == 0).count() as u64;
        let silent = match empty {
            _ if total == 0 => 24 * HOUR,
            0 => 0,
            n => this_hour + (n - 1) * HOUR,
        };
        if silent >= QUIET {
            return Pace::Quiet(silent.min(age));
        }
    }
    // A quarter of an hour at least: the first minutes of a torrent promise anything.
    let window = (23 * HOUR + this_hour).min(age).max(900);
    let rate = if total > 0 {
        total as f64 / window as f64
    } else {
        t.up_bps as f64
    };
    Pace::About((left as f64 / rate) as u64)
}

/// "about 3 days": a guess is said as one, in whole units.
pub fn about(secs: u64) -> String {
    let h = secs as f64 / 3600.;
    let d = h / 24.;
    let some = |v: f64, en: [&str; 2], ru: [&str; 3]| {
        let n = count(v.round().max(2.) as u64, en, ru).replace(' ', &NB.to_string());
        Lf!("about {n}", "примерно {n}")
    };
    if h < 0.75 {
        L("under an hour", "меньше часа").to_owned()
    } else if h < 1.5 {
        L("about an hour", "примерно час").to_owned()
    } else if h < 22. {
        some(h, ["hour", "hours"], ["час", "часа", "часов"])
    } else if d < 1.5 {
        L("about a day", "примерно день").to_owned()
    } else if d < 13.5 {
        some(d, ["day", "days"], ["день", "дня", "дней"])
    } else if d < 60. {
        some(d / 7., ["week", "weeks"], ["неделя", "недели", "недель"])
    } else if d < 345. {
        some(d / 30.4, ["month", "months"], ["месяц", "месяца", "месяцев"])
    } else if d < 550. {
        L("about a year", "примерно год").to_owned()
    } else {
        L("over a year", "больше года").to_owned()
    }
}

// ---- words --------------------------------------------------------------------------------------

/// The way to the next milestone, a sentence or two on one line.
pub fn to_go(t: &Torrent, now: u64) -> String {
    match way(t, now) {
        (way, Some(more)) => format!("{way}{stop}{more}", stop = crate::i18n::stop()),
        (way, None) => way,
    }
}

/// The way to the next milestone ("15.5 GB more to 50×, about 3 days"), and apart from it why
/// there is no telling when, for a torrent nobody downloads.
pub fn way(t: &Torrent, now: u64) -> (String, Option<String>) {
    let Some(next) = Place::of(copies(t)).next else {
        return (String::new(), None);
    };
    let left = left_to(next, t.selected_bytes, t.uploaded_bytes);
    let way = match next {
        1 => Lf!(
            "{size} more to the first full copy",
            "До первой полной копии ещё\u{a0}{size}",
            size = bytes(left),
        ),
        _ => Lf!(
            "{size} more to {ratio}",
            "До {ratio} ещё\u{a0}{size}",
            size = bytes(left),
            ratio = mile(next),
        ),
    };
    let no_telling = L("so no telling when", "срок не угадать");
    let way = match pace(t, next, left, now) {
        Pace::Waits => way,
        Pace::Stands => Lf!("{way}, once seeding goes on", "{way}, если продолжить раздачу"),
        Pace::Limit(r) => Lf!(
            "{way}, but seeding stops before that, at {ratio}",
            "{way}, но раздача остановится раньше, на\u{a0}{ratio}",
            ratio = ratio(r),
        ),
        Pace::Quiet(s) => {
            let hours = s / HOUR;
            let quiet = match hours {
                23.. => L("Nobody has downloaded for a day", "За сутки никто не качал").to_owned(),
                0 => L("Nobody is downloading yet", "Пока никто не качает").to_owned(),
                _ => Lf!("Nobody has downloaded for {hours}\u{a0}h", "Уже {hours}\u{a0}ч никто не качает"),
            };
            return (way, Some(format!("{quiet}{comma}{no_telling}", comma = crate::i18n::comma())));
        }
        Pace::About(s) => format!("{way}{comma}{}", about(s), comma = crate::i18n::comma()),
    };
    (way, None)
}

/// The same in a line of facts: "14.8 GB more to 50×".
pub fn ahead(t: &Torrent) -> Option<String> {
    let next = Place::of(copies(t)).next?;
    let left = bytes(left_to(next, t.selected_bytes, t.uploaded_bytes));
    Some(match next {
        1 => Lf!("{left} more to a full copy", "до целой копии ещё {left}"),
        _ => Lf!("{left} more to {ratio}", "до {ratio} ещё {left}", ratio = mile(next)),
    })
}

/// The share limit a running torrent stops at, when it has one.
pub fn stops_at(t: &Torrent) -> Option<f64> {
    t.ratio_limit
        .map(f64::from)
        .filter(|&l| l > 0. && !matches!(t.state, StateName::Paused | StateName::Done))
}

/// How far a torrent that is here in full came to its goal, 0..1: its own limit, where it stops,
/// else the next milestone.
pub fn given(t: &Torrent) -> f32 {
    if t.state == StateName::Done {
        return 1.;
    }
    let c = copies(t);
    match goal_limit(t) {
        Some(limit) => (c / limit) as f32,
        None => Place::of(c).share,
    }
}

/// The limit a torrent is on its way to; none once it is past it (it seeds on by its person's word).
pub fn goal_limit(t: &Torrent) -> Option<f64> {
    let c = copies(t);
    t.ratio_limit.map(f64::from).filter(|l| *l > 0. && c < *l)
}

/// The strip's tooltip: what was given, what the torrent is now and the way on.
pub fn title(t: &Torrent, now: u64) -> String {
    let c = copies(t);
    // «Это 8 % размера» needs no knowledge of ratios; past the first copy the number does.
    let (sent, c_text) = (bytes(t.uploaded_bytes), if c < 1. { percent(c) } else { ratio(c) });
    let rank = Rank::of(c).map_or_else(String::new, |r| format!(": {}", r.name()));
    let so_far = if c < 1. {
        Lf!("Sent {sent}, {share} of the size", "Отдано {sent}, это {share} от размера", share = c_text)
    } else {
        Lf!("Sent {sent}, {ratio} the size", "Отдано {sent}, это {ratio} от размера", ratio = c_text) + &rank
    };
    // The limit ends the road, so it is the goal the bar shows.
    if let Some(limit) = goal_limit(t).filter(|_| stops_at(t).is_some()) {
        let left = bytes(((limit - c) * t.selected_bytes as f64) as u64);
        return Lf!(
            "{so_far}. Seeding stops at {ratio}, {left} more",
            "{so_far}. Раздача остановится на\u{a0}{ratio}, ещё\u{a0}{left}",
            ratio = ratio(limit),
        );
    }
    format!("{so_far}{stop}{}", to_go(t, now), stop = crate::i18n::stop())
}

// ---- a new rank ---------------------------------------------------------------------------------

/// A torrent that reached a new rank while the window watched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grown {
    pub hash: String,
    pub name: String,
    pub rank: Rank,
}

/// The rank of a torrent by the milestones the engine marked.
fn marked(t: &Torrent) -> Option<Rank> {
    let top = t.copy_marks.iter().map(|m| m.copies).max()?;
    Rank::of(f64::from(top))
}

/// The torrents that grew between two looks at the engine. A milestone always leaves an event,
/// so looks with the same journal cost nothing; a torrent that just came has no news to tell.
pub fn grown(old: &Snapshot, new: &Snapshot) -> Vec<Grown> {
    if old.events_rev == new.events_rev {
        return Vec::new();
    }
    let was: std::collections::HashMap<&str, Option<Rank>> = old
        .torrents
        .iter()
        .map(|t| (t.info_hash.as_str(), marked(t)))
        .collect();
    new.torrents
        .iter()
        .filter_map(|t| {
            let rank = marked(t)?;
            (*was.get(t.info_hash.as_str())? < Some(rank)).then(|| Grown {
                hash: t.info_hash.clone(),
                name: t.name.clone(),
                rank,
            })
        })
        .collect()
}

/// What the note about new ranks says: the torrent and what it gave, or several by a line each.
pub fn grown_text(list: &[Grown]) -> String {
    let short = |s: &str| -> String {
        if s.chars().count() <= 30 {
            return s.to_owned();
        }
        let head: String = s.chars().take(28).collect();
        format!("{}…", head.trim_end())
    };
    if let [one] = list {
        let n = one.rank.opens_at();
        let (name, rank) = (short(&one.name), one.rank.name());
        return match n {
            1 => Lf!(
                "{name}\nNow a {rank}, the first copy",
                "{name}\nТеперь {rank}, первая копия",
            ),
            _ => Lf!(
                "{name}\nNow a {rank}, {n} copies",
                "{name}\nТеперь {rank}, {n} копий",
                n = grouped(n.into()),
            ),
        };
    }
    let mut named: Vec<String> = list
        .iter()
        .take(2)
        .map(|g| format!("{}{NB}— {}", short(&g.name), g.rank.name()))
        .collect();
    let rest = list.len().saturating_sub(2) as u64;
    if rest > 0 {
        named.push(Lf!("and {rest} more", "и\u{a0}ещё {rest}"));
    }
    let n = list.len() as u64;
    let head = Lf!(
        "{torrents} have grown",
        "{ru_grew} {torrents}",
        torrents = count(n, ["torrent", "torrents"], ["раздача", "раздачи", "раздач"]),
        ru_grew = plural(n, ["", ""], ["Подросла", "Подросли", "Подросли"]),
    );
    format!("{head}\n{}", named.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{CopyMark, Kind},
        i18n::{Lang, TEST_LOCK, set_lang},
        views::list::sort::tests::torrent,
    };

    const GB: u64 = 1 << 30;
    const NOW: u64 = 1_800_000_000; // on the hour

    fn seeding(copies: f64) -> Torrent {
        let mut t = torrent("aa", Kind::Air, StateName::Seeding);
        t.selected_bytes = GB;
        t.total_bytes = GB;
        t.uploaded_bytes = (copies * GB as f64) as u64;
        t.added_unix = NOW - 30 * 24 * HOUR;
        t.ratio_limit = None;
        t.up_hours = vec![0; 24];
        t
    }

    #[test]
    fn ranks_open_at_every_tenfold() {
        assert_eq!(Rank::of(0.97), None);
        assert_eq!(Rank::of(1.), Some(Rank::Shoot));
        assert_eq!(Rank::of(9.99), Some(Rank::Shoot));
        assert_eq!(Rank::of(41.), Some(Rank::Tree));
        assert_eq!(Rank::of(730.), Some(Rank::Grove));
        assert_eq!(Rank::of(1400.), Some(Rank::Forest));
        assert_eq!(Rank::of(7e6), Some(Rank::Taiga));
        assert_eq!(Rank::opened_by(100), Some(Rank::Grove));
        assert_eq!(Rank::opened_by(50), None);
    }

    #[test]
    fn a_place_on_the_road_tells_the_step_and_its_neighbours() {
        let first = Place::of(0.3);
        assert_eq!((first.last, first.next), (0, Some(1)));
        assert!((first.share - 0.3).abs() < 1e-6);
        assert_eq!(first.beside(), (vec![], vec![]));
        assert_eq!(first.later(), [2, 5, 10]);

        let p = Place::of(41.);
        assert_eq!((p.last, p.next), (20, Some(50)));
        assert!((p.share - 0.7).abs() < 1e-6);
        assert_eq!(p.beside(), (vec![20], vec![100]));
        // The next rank is a hundred: it is one of the two after the goal.
        assert_eq!(p.later(), [100, 200]);

        // On a milestone a new step begins, and the old one is behind.
        let p = Place::of(50.);
        assert_eq!((p.last, p.next, p.share), (50, Some(100), 0.));
        assert_eq!(p.beside(), (vec![20, 50], vec![]));
        assert_eq!(p.later(), [200, 500, 1000]);
        assert_eq!(Place::of(100.).beside(), (vec![], vec![500, 1000]));

        // The road does not end where the ranks do.
        let p = Place::of(34_000.);
        assert_eq!((p.last, p.next), (20_000, Some(50_000)));
        assert_eq!(p.later(), [100_000, 200_000]);
        assert_eq!(Place::of(3e9).next, None);
    }

    #[test]
    fn the_time_to_the_next_milestone_follows_the_last_day() {
        // 15 GB to go, 5 GB in the last day: three days.
        let mut t = seeding(35.);
        for h in [2, 9, 20, 21] {
            t.up_hours[h] = GB + GB / 4;
        }
        let left = left_to(50, t.selected_bytes, t.uploaded_bytes);
        assert_eq!(left, 15 * GB);
        let Pace::About(s) = pace(&t, 50, left, NOW) else {
            panic!("a pace")
        };
        // The day's window is the 23 whole hours and the running one.
        assert_eq!(s / HOUR, 69);

        // Added an hour ago: what it gave in that hour, not in a day.
        t.added_unix = NOW - HOUR;
        t.up_hours = vec![0; 24];
        t.up_hours[22] = GB;
        assert_eq!(pace(&t, 50, left, NOW), Pace::About(15 * HOUR));
    }

    #[test]
    fn no_date_is_made_up_for_a_quiet_torrent() {
        let mut t = seeding(35.);
        assert_eq!(pace(&t, 50, GB, NOW), Pace::Quiet(24 * HOUR));
        // It went out last eight hours ago: the pace of that hour says nothing now.
        t.up_hours[15] = GB;
        assert_eq!(pace(&t, 50, GB, NOW), Pace::Quiet(7 * HOUR));
        // Two hours of silence are a pause between two peers.
        t.up_hours[21] = GB;
        assert!(matches!(pace(&t, 50, GB, NOW), Pace::About(_)));
        // Not running: no word about the pace at all.
        t.state = StateName::Paused;
        assert_eq!(pace(&t, 50, GB, NOW), Pace::Stands);
        t.state = StateName::WaitingAdapter;
        assert_eq!(pace(&t, 50, GB, NOW), Pace::Waits);
        // The limit comes first.
        t.state = StateName::Seeding;
        t.ratio_limit = Some(2.);
        assert_eq!(pace(&t, 5, GB, NOW), Pace::Limit(2.));
        assert!(matches!(pace(&t, 2, GB, NOW), Pace::About(_)));
    }

    #[test]
    fn the_way_on_is_said_in_plain_words() {
        let _g = TEST_LOCK.lock();
        let mut t = seeding(35.);
        for h in [2, 9, 20, 21] {
            t.up_hours[h] = GB + GB / 4;
        }
        set_lang(Lang::Ru);
        let plain = |s: String| s.replace(NB, " ");
        assert_eq!(
            plain(to_go(&t, NOW)),
            "До 50× ещё 15,0 ГБ, примерно 3 дня"
        );
        assert_eq!(
            plain(title(&t, NOW)),
            "Отдано 35,0 ГБ, это 35× от размера: Дерево. До 50× ещё 15,0 ГБ, примерно 3 дня"
        );
        let quiet = seeding(0.5);
        assert_eq!(
            plain(to_go(&quiet, NOW)),
            "До первой полной копии ещё 512 МБ. За сутки никто не качал, срок не угадать"
        );
        set_lang(Lang::En);
        assert_eq!(plain(to_go(&t, NOW)), "15.0 GB more to 50×, about 3 days");
        assert_eq!(about(20 * 60), "under an hour");
        assert_eq!(plain(about(5 * HOUR)), "about 5 hours");
        assert_eq!(about(26 * HOUR), "about a day");
        assert_eq!(plain(about(20 * 24 * HOUR)), "about 3 weeks");
        assert_eq!(plain(about(100 * 24 * HOUR)), "about 3 months");
        assert_eq!(about(3 * 365 * 24 * HOUR), "over a year");
    }

    #[test]
    fn only_a_new_rank_of_a_torrent_already_here_is_news() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let mark = |copies| CopyMark {
            copies,
            at_unix: None,
        };
        let with = |hash: &str, top: &[u32]| {
            let mut t = torrent(hash, Kind::Air, StateName::Seeding);
            t.name = hash.to_owned();
            t.copy_marks = top.iter().copied().map(mark).collect();
            t
        };
        let demo = crate::api::demo::DemoBackend::without_clock(Default::default());
        let base = futures::executor::block_on(crate::api::Backend::snapshot(&demo)).unwrap();
        let snap = |rev, torrents| Snapshot {
            events_rev: rev,
            torrents,
            ..base.clone()
        };
        let old = snap(1, vec![with("a", &[1, 2, 5]), with("b", &[1, 2]), with("c", &[])]);
        let new = snap(
            2,
            vec![
                with("a", &[1, 2, 5, 10, 20]),
                with("b", &[1, 2, 5]),
                with("c", &[1]),
                with("new", &[1, 2, 5, 10, 20, 50, 100]),
            ],
        );
        let news = grown(&old, &new);
        let got: Vec<_> = news.iter().map(|g| (g.hash.as_str(), g.rank)).collect();
        assert_eq!(got, [("a", Rank::Tree), ("c", Rank::Shoot)]);
        assert_eq!(
            grown_text(&news).replace(NB, " "),
            "Подросли 2 раздачи\na — Дерево\nc — Росток"
        );
        assert_eq!(
            grown_text(&news[..1]).replace(NB, " "),
            "a\nТеперь Дерево, 10 копий"
        );
        // The same journal: nothing is looked through.
        let same = snap(1, new.torrents.clone());
        assert!(grown(&old, &same).is_empty());
    }
}
