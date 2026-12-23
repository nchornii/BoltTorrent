//! A list whose rows do not swap places under the pointer. The speeds and the states that order it
//! change all the time; while somebody aims at a row (the pointer moves over the rows, a button is
//! down, a menu is open, a row is dragged) every row stays where it is. It settles once the pointer
//! leaves or rests, and at once for what was asked for: another order, another filter, a place in
//! the queue, a torrent added or removed. For both looks.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};


/// A pointer that did not move for so long is not aiming; the order goes on under it.
const REST: Duration = Duration::from_secs(10);

/// What the hand does in the list now.
#[derive(Default)]
pub(crate) struct Hand {
    moved: Option<Instant>,
    pressed: bool,
}

impl Hand {
    /// The pointer moved over the rows, with a button down or none.
    pub fn moves(&mut self, held: bool, now: Instant) {
        self.moved = Some(now);
        // A press let go where the window did not hear of it.
        self.pressed &= held;
    }

    pub fn press(&mut self) {
        self.pressed = true;
    }

    pub fn let_go(&mut self) {
        self.pressed = false;
    }

    /// Whether the rows keep their places; `over`: a row is under the pointer.
    pub fn holds(&self, over: bool, now: Instant) -> bool {
        self.pressed || over && self.moved.is_some_and(|t| now.duration_since(t) < REST)
    }
}

/// What the order in the list was worked out for. `A`: the list, its order and its headings (in this
/// language), as the look keeps them: the person asked for them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct For<A> {
    pub asked: A,
    /// Which torrents there are.
    pub set: u64,
    /// The values the order goes by: only these wait.
    pub values: u64,
}

impl<A: PartialEq> For<A> {
    /// Whether the order has to be worked out again now; `holds`: the rows keep their places.
    pub fn stale(self, was: Option<&For<A>>, holds: bool) -> bool {
        was.is_none_or(|was| {
            was.asked != self.asked || was.set != self.set || (was.values != self.values && !holds)
        })
    }
}

/// Whether the downloads that were in the queue `was` stand in another order `now`: somebody moved
/// one. That others have finished and left it is no such move.
pub(crate) fn queue_moved<'a>(was: &[String], now: impl IntoIterator<Item = &'a str>) -> bool {
    let place: HashMap<&str, usize> = was.iter().enumerate().map(|(i, h)| (h.as_str(), i)).collect();
    let places: Vec<usize> = now.into_iter().filter_map(|h| place.get(h).copied()).collect();
    !places.is_sorted()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_over_the_list_holds_it_until_it_rests() {
        let t = Instant::now();
        let mut h = Hand::default();
        assert!(!h.holds(true, t), "a row came under a pointer that never moved");
        h.moves(false, t);
        assert!(h.holds(true, t + Duration::from_secs(9)));
        assert!(!h.holds(true, t + Duration::from_secs(11)));
        assert!(!h.holds(false, t), "it left the rows");
        h.press();
        assert!(h.holds(false, t + Duration::from_secs(60)), "a press is not over");
        h.moves(true, t);
        assert!(h.pressed);
        h.moves(false, t);
        assert!(!h.pressed, "let go outside the window");
    }

    #[test]
    fn only_values_wait() {
        let was = For { asked: "by name", set: 1, values: 1 };
        assert!(!was.stale(Some(&was), false));
        assert!(was.stale(None, true));
        let values = For { values: 2, ..was };
        assert!(values.stale(Some(&was), false) && !values.stale(Some(&was), true));
        assert!(For { set: 2, ..was }.stale(Some(&was), true));
        assert!(For { asked: "by size", ..was }.stale(Some(&was), true));
    }

    #[test]
    fn a_finished_download_is_no_move_in_the_queue() {
        let was = ["a", "b", "c"].map(str::to_owned);
        assert!(!queue_moved(&was, ["a", "b", "c"]));
        assert!(!queue_moved(&was, ["b", "c"]));
        assert!(!queue_moved(&was, ["a", "new", "c"]));
        assert!(queue_moved(&was, ["c", "a", "b"]));
    }
}
