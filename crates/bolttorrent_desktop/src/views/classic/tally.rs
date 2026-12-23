//! What the list has, counted once for each snapshot of the engine: the sidebar's numbers and the
//! rows that pass the filters. The window is drawn again at every move of the pointer over a row,
//! and with thousands of torrents each count of them all was felt in the hand.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::App;

use crate::{
    api::{Kind, Snapshot},
    i18n::{Lang, lang},
    layout::GroupBy,
    model::AppModel,
    theme::Palette,
    views::list::sort::cmp_names,
};

use super::{ClassicView, Sort, Status, filters::Part, groups, ui::look_of};

#[cfg(test)]
thread_local! {
    /// How many times everything was counted anew (`input_tests::polish_classic`).
    pub(crate) static COUNTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The sidebar's numbers over the torrents of a network, or of both.
pub(super) struct Tally {
    snap: Arc<Snapshot>,
    scope: Option<Kind>,
    lang: Lang,
    status: [usize; Status::ALL.len()],
    /// Those of Settings, then those only torrents have.
    pub cats: Vec<(String, usize)>,
    pub no_cat: usize,
    /// By name.
    pub tags: Vec<(String, usize)>,
    pub no_tag: usize,
    /// The fullest first.
    pub folders: Vec<(String, usize)>,
    pub any_tracker: bool,
    /// How many there are of each network, whatever the scope.
    nets: [usize; 2],
    /// The words the Status column has to hold.
    pub words: Vec<&'static str>,
}

impl Tally {
    fn of(snap: &Arc<Snapshot>, scope: Option<Kind>, p: &Palette) -> Tally {
        #[cfg(test)]
        COUNTED.set(COUNTED.get() + 1);
        let mut t = Tally {
            snap: snap.clone(),
            scope,
            lang: lang(),
            status: [0; Status::ALL.len()],
            cats: Vec::new(),
            no_cat: 0,
            tags: Vec::new(),
            no_tag: 0,
            folders: Vec::new(),
            any_tracker: false,
            nets: [0; 2],
            words: Vec::new(),
        };
        let mut cats: HashMap<&str, usize> = HashMap::new();
        let mut tags: HashMap<&str, usize> = HashMap::new();
        let mut folders: HashMap<&str, usize> = HashMap::new();
        // The names in the order they come, for the categories of torrents alone.
        let known: HashSet<&str> = snap.settings.categories.iter().map(|c| c.name.as_str()).collect();
        let mut others: Vec<&str> = Vec::new();
        for x in &snap.torrents {
            t.nets[x.kind as usize] += 1;
            // A category stays listed when its torrents are of the other network.
            if let Some(c) = x.category.as_deref()
                && !known.contains(c)
                && !cats.contains_key(c)
                && !others.contains(&c)
            {
                others.push(c);
            }
            if scope.is_some_and(|k| x.kind != k) {
                continue;
            }
            for (n, s) in t.status.iter_mut().zip(Status::ALL) {
                *n += usize::from(s.passes(x));
            }
            match x.category.as_deref() {
                Some(c) => *cats.entry(c).or_default() += 1,
                None => t.no_cat += 1,
            }
            if x.tags.is_empty() {
                t.no_tag += 1;
            }
            for tag in &x.tags {
                *tags.entry(tag).or_default() += 1;
            }
            *folders.entry(groups::place(x)).or_default() += 1;
            t.any_tracker |= !x.trackers.is_empty();
            let word = look_of(x, p).word;
            if !t.words.contains(&word) {
                t.words.push(word);
            }
        }
        let count = |c: &str| (c.to_owned(), cats.get(c).copied().unwrap_or(0));
        t.cats = snap
            .settings
            .categories
            .iter()
            .map(|c| c.name.as_str())
            .chain(others)
            .map(count)
            .collect();
        t.tags = tags.into_iter().map(|(a, n)| (a.to_owned(), n)).collect();
        t.tags.sort_by(|a, b| cmp_names(&a.0, &b.0, true).then_with(|| a.0.cmp(&b.0)));
        t.folders = folders.into_iter().map(|(a, n)| (a.to_owned(), n)).collect();
        t.folders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        t
    }

    pub fn status(&self, s: Status) -> usize {
        Status::ALL.iter().position(|x| *x == s).map_or(0, |i| self.status[i])
    }

    /// How many torrents a network has; none: both.
    pub fn net(&self, k: Option<Kind>) -> usize {
        k.map_or_else(|| self.nets.iter().sum(), |k| self.nets[k as usize])
    }
}

/// What the rows of the table were worked out for: while it is the same, they are.
pub(super) struct RowsKey {
    pub snap: Arc<Snapshot>,
    pub scope: Option<Kind>,
    pub sort: Sort,
    pub by: GroupBy,
    pub lang: Lang,
    pub parts: Vec<Part>,
    pub folded: HashSet<String>,
}

impl PartialEq for RowsKey {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.snap, &o.snap)
            && (self.scope, self.sort, self.by, self.lang) == (o.scope, o.sort, o.by, o.lang)
            && self.parts == o.parts
            && self.folded == o.folded
    }
}

/// How much there is to mend («5 ошибок» of the status bar and of Tablo's title), once for a
/// snapshot: `fixes::tally` looks through every torrent and its trackers.
#[derive(Default)]
pub(crate) struct Mend(RefCell<Option<Mended>>);

/// What was found, and what it was asked of.
struct Mended {
    snap: Arc<Snapshot>,
    /// The events, what the user hid, the minute (some troubles come with time), the adapter.
    of: (usize, usize, u64, bool, bool),
    found: (usize, bool),
}

impl Mend {
    pub fn tally(&self, m: &AppModel) -> (usize, bool) {
        let Some(snap) = &m.snap else { return (0, false) };
        let of = (
            m.events.len(),
            m.prefs.hidden_fixes.len(),
            super::unix_now() / 60,
            m.needs_adapter(),
            m.air_on(),
        );
        let mut kept = self.0.borrow_mut();
        if let Some(k) = kept.as_ref().filter(|k| Arc::ptr_eq(&k.snap, snap) && k.of == of) {
            return k.found;
        }
        let found = crate::views::fixes::tally(m);
        *kept = Some(Mended { snap: snap.clone(), of, found });
        found
    }
}

/// The rows that pass, as places among the network's torrents, and the groups they stand in.
pub(super) struct Rows {
    pub key: RowsKey,
    pub at: Vec<usize>,
    pub groups: Vec<groups::Group>,
    /// Their size together.
    pub bytes: u64,
}

impl ClassicView {
    pub(super) fn mend(&self, cx: &App) -> (usize, bool) {
        self.mend.tally(self.model.read(cx))
    }

    /// The numbers of this snapshot, counted at the first question.
    pub(super) fn tally(&self, scope: Option<Kind>, p: &Palette, cx: &App) -> Option<Rc<Tally>> {
        let snap = self.model.read(cx).snap.as_ref()?;
        let mut kept = self.tally.borrow_mut();
        let good = kept
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(&t.snap, snap) && t.scope == scope && t.lang == lang());
        if !good {
            *kept = Some(Rc::new(Tally::of(snap, scope, p)));
        }
        kept.clone()
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{
            Backend as _, Torrent,
            demo::{DemoBackend, DemoOptions},
        },
        prefs::Look,
    };

    /// Counted in one pass, as by asking each filter of each torrent.
    #[test]
    fn the_tally_is_what_the_filters_pass() {
        let _g = crate::i18n::TEST_LOCK.lock();
        let demo = DemoBackend::without_clock(DemoOptions::default());
        let mut snap = futures::executor::block_on(demo.snapshot()).unwrap();
        snap.torrents[2].tags = vec!["one".into(), "two".into()];
        snap.torrents[3].category = Some("Nobody's".into());
        let snap = Arc::new(snap);
        let p = Palette::new(true, Kind::Intake, false, Look::Classic);
        for scope in [None, Some(Kind::Intake), Some(Kind::Air)] {
            let t = Tally::of(&snap, scope, &p);
            let all: Vec<&Torrent> =
                snap.torrents.iter().filter(|x| scope.is_none_or(|k| x.kind == k)).collect();
            let n = |f: &dyn Fn(&Torrent) -> bool| all.iter().filter(|x| f(x)).count();
            for s in Status::ALL {
                assert_eq!(t.status(s), n(&|x| s.passes(x)), "{s:?} of {scope:?}");
            }
            for (c, k) in &t.cats {
                assert_eq!(*k, n(&|x| x.category.as_ref() == Some(c)), "{c}");
            }
            assert!(t.cats.iter().any(|c| c.0 == "Nobody's"), "a category of torrents alone");
            for (g, k) in &t.tags {
                assert_eq!(*k, n(&|x| x.tags.contains(g)), "{g}");
            }
            for (d, k) in &t.folders {
                assert_eq!(*k, n(&|x| groups::place(x) == d), "{d}");
            }
            assert_eq!(t.no_cat, n(&|x| x.category.is_none()));
            assert_eq!(t.no_tag, n(&|x| x.tags.is_empty()));
            assert_eq!(t.net(None), snap.torrents.len());
            assert_eq!(t.net(Some(Kind::Air)) + t.net(Some(Kind::Intake)), t.net(None));
            assert!(all.iter().all(|x| t.words.contains(&look_of(x, &p).word)));
        }
    }
}
