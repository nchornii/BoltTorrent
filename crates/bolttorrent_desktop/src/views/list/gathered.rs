//! What the list shows, kept from one frame to the next: the rows in their order, their groups and
//! sums, the numbers of the chips and of the queue. The window is drawn again at every step of a
//! scroll and every move of the pointer, and with thousands of torrents each count of them all was
//! felt in the hand. It is worked out anew (`ListView::gather`) when the engine tells something, and
//! when something else is asked of the list.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use crate::{
    api::{Kind, Snapshot},
    model::Filter,
    views::classic::groups::{Group, Line},
};

use super::{Asked, Frame, menu::Cat};

#[cfg(test)]
thread_local! {
    /// How many times the list was gathered (`input_tests::list`).
    pub(crate) static GATHERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// All that the rows depend on.
pub(super) struct Key {
    pub snap: Option<Arc<Snapshot>>,
    pub asked: Asked,
    pub filter: Filter,
    pub cat: Cat,
    /// The search, as it is compared.
    pub text: String,
    /// The hand is over the rows: they keep their places. When it goes they take the ones they have
    /// by now.
    pub holds: bool,
    /// Groups by date turn with it.
    pub hour: u64,
    pub folded: HashSet<String>,
}

impl PartialEq for Key {
    fn eq(&self, o: &Self) -> bool {
        self.snap.as_ref().map(Arc::as_ptr) == o.snap.as_ref().map(Arc::as_ptr)
            && (self.asked, self.filter, self.holds, self.hour)
                == (o.asked, o.filter, o.holds, o.hour)
            && (&self.cat, &self.text, &self.folded) == (&o.cat, &o.text, &o.folded)
    }
}

pub(super) struct Rest {
    /// Places among the torrents of the list (`Frame::all`).
    pub rows: Vec<usize>,
    pub groups: Vec<Group>,
    pub lines: Vec<Line>,
    pub total: Group,
    pub cats: Rc<[String]>,
    pub chips: Rc<[(Filter, usize)]>,
    pub queue: Rc<HashMap<String, u32>>,
}

pub(super) struct Gathered {
    pub key: Key,
    rest: Rest,
}

impl Rest {
    pub fn with(self, key: Key) -> Gathered {
        #[cfg(test)]
        GATHERED.set(GATHERED.get() + 1);
        Gathered { key, rest: self }
    }
}

impl std::ops::Deref for Gathered {
    type Target = Rest;

    fn deref(&self) -> &Rest {
        &self.rest
    }
}

impl Gathered {
    /// Gathered from this snapshot, for a list of `scope`: its categories are the same.
    pub fn is_of(&self, snap: Option<&Arc<Snapshot>>, scope: Option<Kind>) -> bool {
        self.key.asked.0 == scope && self.key.snap.as_ref().map(Arc::as_ptr) == snap.map(Arc::as_ptr)
    }

    pub fn show<'a>(&self, f: &mut Frame<'a>) {
        f.rows = self.rows.iter().map(|&i| f.all[i]).collect();
        f.groups.clone_from(&self.groups);
        f.lines.clone_from(&self.lines);
        f.total = self.total.clone();
        f.chips = self.chips.clone();
        f.queue = self.queue.clone();
    }
}
