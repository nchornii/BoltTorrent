//! The queue of downloads, as the lists show it and change it. Plain functions over torrents, for
//! both looks.

use crate::api::{Kind, Torrent};

/// Counts the places in the queue from the first unfinished download, 0, 1, 2…: that is what
/// `Backend::move_in_queue` takes. The engine tells ranks, and a finished download keeps its own:
/// with the first three done the others stood at 3, 4 and 5, and one step up from 5 asked for the
/// place 4 of three.
pub fn settle(torrents: &mut [Torrent]) {
    let mut queue: Vec<(u32, usize)> = torrents
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == Kind::Intake && !t.finished)
        .filter_map(|(i, t)| Some((t.queue_pos?, i)))
        .collect();
    queue.sort_unstable();
    for (place, (_, i)) in queue.into_iter().enumerate() {
        torrents[i].queue_pos = Some(place as u32);
    }
}

/// The downloads that have a place in the queue, the first one first; `queue_pos` has been
/// through [`settle`].
pub fn line<'a>(all: &[&'a Torrent]) -> Vec<&'a Torrent> {
    let mut v: Vec<&Torrent> = all.iter().copied().filter(|t| in_line(t)).collect();
    v.sort_by_key(|t| t.queue_pos);
    v
}

/// It has a place in the queue, running, waiting or paused.
pub fn in_line(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.finished && t.queue_pos.is_some()
}

/// Where rows let go in the queue go: right before a download of it, or right after one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place<'a> {
    Before(&'a str),
    After(&'a str),
}

/// The queue once `taken` are let go at `to`; they keep their order among themselves. The queue as
/// it is when the place is one of `taken`, or not in it at all.
pub fn moved(queue: &[String], taken: &[String], to: Place) -> Vec<String> {
    let (Place::Before(by) | Place::After(by)) = to;
    let is_taken = |h: &String| taken.contains(h);
    let mut rest: Vec<String> = queue.iter().filter(|h| !is_taken(h)).cloned().collect();
    let Some(i) = rest.iter().position(|h| h == by) else {
        return queue.to_vec();
    };
    let i = if matches!(to, Place::After(_)) { i + 1 } else { i };
    rest.splice(i..i, queue.iter().filter(|h| is_taken(h)).cloned());
    rest
}

/// The queue once `taken` went up (or down) by one place. Those at the end already stay, and the
/// others close up to them.
pub fn stepped(queue: &[String], taken: &[String], up: bool) -> Vec<String> {
    let mut v = queue.to_vec();
    let is_taken = |h: &String| taken.contains(h);
    let n = v.len();
    if up {
        for i in 1..n {
            if is_taken(&v[i]) && !is_taken(&v[i - 1]) {
                v.swap(i, i - 1);
            }
        }
    } else {
        for i in (1..n).rev() {
            if is_taken(&v[i - 1]) && !is_taken(&v[i]) {
                v.swap(i, i - 1);
            }
        }
    }
    v
}

/// The whole `queue` once the rows of it that a list shows, `shown`, stand there as in `goal`,
/// where `taken` moved: each of them right behind the row before it, or right before the next one
/// at the head. Those the list does not show (paused, filtered away) are passed over, not counted
/// as a step nobody sees.
pub fn through(queue: &[String], shown: &[String], goal: &[String], taken: &[String]) -> Vec<String> {
    let mut q = queue.to_vec();
    if shown == goal {
        return q;
    }
    for (i, h) in goal.iter().enumerate().filter(|(_, h)| taken.contains(h)) {
        let to = match i.checked_sub(1) {
            Some(k) => Place::After(&goal[k]),
            None => match goal.iter().find(|x| !taken.contains(x)) {
                Some(next) => Place::Before(next),
                None => continue,
            },
        };
        q = moved(&q, std::slice::from_ref(h), to);
    }
    q
}

/// The calls of `Backend::move_in_queue`, one after another, that turn `queue` into `goal`, where
/// only `taken` changed their places: each of them goes right behind the one it stands behind in
/// the end, so it does not matter where the others are meanwhile.
pub fn steps(queue: &[String], taken: &[String], goal: &[String]) -> Vec<(String, u32)> {
    let mut now = queue.to_vec();
    let mut out = Vec::new();
    for (i, h) in goal.iter().enumerate().filter(|(_, h)| taken.contains(h)) {
        let Some(from) = now.iter().position(|x| x == h) else {
            continue;
        };
        now.remove(from);
        let to = match i.checked_sub(1).map(|k| &goal[k]) {
            Some(before) => now.iter().position(|x| x == before).map_or(now.len(), |k| k + 1),
            None => 0,
        };
        now.insert(to, h.clone());
        if to != from {
            out.push((h.clone(), to as u32));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::StateName, views::list::sort::tests::torrent};

    fn ranked(name: &str, rank: u32) -> Torrent {
        let mut t = torrent(name, Kind::Intake, StateName::Queued);
        t.queue_pos = Some(rank);
        t
    }

    #[test]
    fn finished_downloads_take_no_place() {
        let mut done = ranked("done", 0);
        done.finished = true;
        done.queue_pos = None;
        let seed = torrent("seed", Kind::Air, StateName::Seeding);
        // Two of one rank keep the order of the list, as the engine has it.
        let mut list = [ranked("c", 9), done, ranked("a", 4), seed, ranked("b", 7), ranked("d", 9)];
        settle(&mut list);
        let places: Vec<_> = list.iter().map(|t| t.queue_pos).collect();
        assert_eq!(places, [Some(2), None, Some(0), None, Some(1), Some(3)]);
    }

    fn names(s: &str) -> Vec<String> {
        s.chars().map(String::from).collect()
    }

    /// What the engine has after the calls (`Shared::move_in_queue`).
    fn played(queue: &str, calls: &[(String, u32)]) -> String {
        let mut q = names(queue);
        for (h, to) in calls {
            q.retain(|x| x != h);
            q.insert((*to as usize).min(q.len()), h.clone());
        }
        q.concat()
    }

    fn drop_at(queue: &str, taken: &str, to: Place) -> String {
        let (q, t) = (names(queue), names(taken));
        let goal = moved(&q, &t, to);
        let calls = steps(&q, &t, &goal);
        assert_eq!(played(queue, &calls), goal.concat(), "{calls:?}");
        goal.concat()
    }

    #[test]
    fn one_goes_where_it_is_let_go() {
        assert_eq!(drop_at("abcde", "d", Place::Before("a")), "dabce");
        assert_eq!(drop_at("abcde", "a", Place::After("c")), "bcade");
        assert_eq!(drop_at("abcde", "a", Place::After("e")), "bcdea");
        // Where it was: nothing to ask of the engine.
        for to in [Place::Before("b"), Place::After("b"), Place::Before("c"), Place::After("a")] {
            assert_eq!(drop_at("abcde", "b", to), "abcde", "{to:?}");
            let q = names("abcde");
            assert!(steps(&q, &names("b"), &moved(&q, &names("b"), to)).is_empty());
        }
        // Not in the queue (it finished meanwhile).
        assert_eq!(drop_at("abcde", "b", Place::After("x")), "abcde");
    }

    #[test]
    fn several_go_together_and_keep_their_order() {
        assert_eq!(drop_at("abcdef", "eb", Place::Before("a")), "beacdf");
        assert_eq!(drop_at("abcdef", "be", Place::After("c")), "acbedf");
        assert_eq!(drop_at("abcdef", "abf", Place::After("d")), "cdabfe");
        // Let go on one of themselves.
        assert_eq!(drop_at("abcdef", "be", Place::After("e")), "abcdef");
    }

    #[test]
    fn a_step_passes_over_what_the_list_does_not_show() {
        // «p» and «q» are paused and stand under another heading.
        let (queue, shown) = (names("apbqc"), names("abc"));
        let step = |taken: &str, up| {
            let t = names(taken);
            through(&queue, &shown, &stepped(&shown, &t, up), &t).concat()
        };
        assert_eq!(step("b", true), "bapqc");
        assert_eq!(step("c", true), "acpbq");
        assert_eq!(step("b", false), "apqcb");
        assert_eq!(step("a", true), "apbqc", "at the head already");
        assert_eq!(step("bc", true), "bcapq");
    }

    #[test]
    fn a_step_moves_the_picked_up_to_the_end() {
        let step = |queue: &str, taken: &str, up| {
            let (q, t) = (names(queue), names(taken));
            let goal = stepped(&q, &t, up);
            assert_eq!(played(queue, &steps(&q, &t, &goal)), goal.concat());
            goal.concat()
        };
        assert_eq!(step("abcd", "c", true), "acbd");
        assert_eq!(step("abcd", "a", true), "abcd");
        assert_eq!(step("abcd", "acd", true), "acdb");
        assert_eq!(step("abcd", "ab", false), "cabd");
        assert_eq!(step("abcd", "cd", false), "abcd");
        assert_eq!(step("abcd", "ad", false), "bacd");
    }
}
