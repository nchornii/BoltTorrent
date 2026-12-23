//! The list of a remote server's torrents: what the search and the filters leave, in which
//! order, and how many each filter would show. Pure, so that it runs off the window's thread:
//! a server may hold thousands of torrents and answers every second or two.

use std::{cmp::Ordering, collections::HashMap, sync::Arc};

use crate::{
    api::{RemoteStatus, RemoteTorrent, RemoteView},
    i18n::L,
    views::list::sort::cmp_names,
};

/// The filter by state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum State {
    #[default]
    All,
    Downloading,
    Seeding,
    /// Something moves now.
    Active,
    Paused,
    Failed,
}

impl State {
    pub const ALL: [State; 6] = [
        State::All,
        State::Downloading,
        State::Seeding,
        State::Active,
        State::Paused,
        State::Failed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            State::All => L("All", "Все"),
            State::Downloading => L("Downloading", "Качаются"),
            State::Seeding => L("Seeding", "Раздаются"),
            State::Active => L("Active", "Активные"),
            // One that reached its share limit is here too, and it is not paused.
            State::Paused => L("Stopped", "Остановлены"),
            State::Failed => L("With errors", "С ошибкой"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            State::All => "layers",
            State::Downloading => "circle-arrow-down",
            State::Seeding => "circle-arrow-up",
            State::Active => "arrow-up-down",
            State::Paused => "circle-pause",
            State::Failed => "triangle-alert",
        }
    }

    pub fn takes(self, t: &RemoteTorrent) -> bool {
        let whole = t.progress >= 1.;
        match self {
            State::All => true,
            State::Downloading => !whole && !t.status.stopped() && !t.status.failed(),
            State::Seeding => whole && !t.status.stopped() && !t.status.failed(),
            State::Active => t.down_speed > 0 || t.up_speed > 0,
            State::Paused => t.status.stopped(),
            State::Failed => t.status.failed(),
        }
    }
}

/// What is shown. A category or tag: `Some("")` those without one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub state: State,
    pub category: Option<String>,
    pub tag: Option<String>,
    pub words: String,
}

impl Filter {
    /// A filter that names what the server no longer has shows everything again.
    pub fn keep_known(&mut self, v: &RemoteView) {
        if self.category.as_ref().is_some_and(|c| !c.is_empty() && !v.categories.iter().any(|x| x.name == *c)) {
            self.category = None;
        }
        if self.tag.as_ref().is_some_and(|t| !t.is_empty() && !v.tags.contains(t)) {
            self.tag = None;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Col {
    Queue,
    Name,
    Size,
    Progress,
    Status,
    Seeds,
    Peers,
    Down,
    Up,
    Eta,
    Ratio,
    Category,
    Added,
}

impl Col {
    /// As they stand from left to right.
    pub const ALL: [Col; 13] = [
        Col::Queue,
        Col::Name,
        Col::Size,
        Col::Progress,
        Col::Status,
        Col::Seeds,
        Col::Peers,
        Col::Down,
        Col::Up,
        Col::Eta,
        Col::Ratio,
        Col::Category,
        Col::Added,
    ];
    /// The first to go when the window is narrow; the rest always stay.
    const SPARE: [Col; 8] = [
        Col::Added,
        Col::Queue,
        Col::Category,
        Col::Peers,
        Col::Seeds,
        Col::Ratio,
        Col::Size,
        Col::Eta,
    ];
    /// The room the name asks for before a column goes.
    const NAME: f32 = 210.;
    pub const GAP: f32 = 10.;
    pub const PAD: f32 = 14.;

    pub fn label(self) -> &'static str {
        match self {
            Col::Queue => "#",
            Col::Name => L("Name", "Название"),
            Col::Size => L("Size", "Размер"),
            Col::Progress => L("Progress", "Прогресс"),
            Col::Status => L("Status", "Статус"),
            Col::Seeds => L("Seeds", "Сиды"),
            Col::Peers => L("Peers", "Пиры"),
            Col::Down => L("Down", "Приём"),
            Col::Up => L("Up", "Отдача"),
            Col::Eta => L("Left", "Осталось"),
            Col::Ratio => L("Ratio", "Рейтинг"),
            Col::Category => L("Category", "Категория"),
            Col::Added => L("Added", "Добавлена"),
        }
    }

    /// Its width at the design's text size.
    pub fn width(self) -> f32 {
        match self {
            Col::Name => 0.,
            Col::Queue => 26.,
            Col::Size => 68.,
            Col::Progress => 112.,
            Col::Status => 134.,
            Col::Seeds | Col::Peers => 62.,
            Col::Down | Col::Up => 82.,
            Col::Eta => 72.,
            Col::Ratio => 58.,
            Col::Category => 96.,
            Col::Added => 104.,
        }
    }

    pub fn right(self) -> bool {
        !matches!(self, Col::Name | Col::Progress | Col::Status | Col::Category | Col::Added)
    }

    /// Down from the biggest first: figures; names from «А».
    pub fn desc_first(self) -> bool {
        !matches!(self, Col::Name | Col::Status | Col::Category | Col::Queue | Col::Eta)
    }

    /// The columns that fit `width`, with the width of each; the name takes what is left.
    /// `scale`: the person's text size. `queue`: the server keeps a queue.
    pub fn fit(width: f32, scale: f32, queue: bool, categories: bool) -> Vec<(Col, f32)> {
        let mut cols: Vec<Col> = Col::ALL
            .into_iter()
            .filter(|c| (queue || *c != Col::Queue) && (categories || *c != Col::Category))
            .collect();
        let taken = |cols: &[Col]| {
            cols.iter().map(|c| c.width() * scale).sum::<f32>()
                + Col::GAP * cols.len().saturating_sub(1) as f32
                + 2. * Col::PAD
        };
        for spare in Col::SPARE {
            if width - taken(&cols) >= Col::NAME * scale {
                break;
            }
            cols.retain(|c| *c != spare);
        }
        let name = (width - taken(&cols)).max(80.);
        cols.into_iter()
            .map(|c| (c, if c == Col::Name { name } else { c.width() * scale }))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub by: Col,
    pub desc: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self { by: Col::Added, desc: true }
    }
}

impl Sort {
    /// A click on a heading: that column, or the other way round.
    pub fn click(self, c: Col) -> Self {
        if self.by == c {
            Self { by: c, desc: !self.desc }
        } else {
            Self { by: c, desc: c.desc_first() }
        }
    }
}

/// How many torrents each filter would show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub states: [usize; 6],
    pub categories: HashMap<String, usize>,
    pub tags: HashMap<String, usize>,
}

/// The rows to draw and the counts beside the filters.
#[derive(Clone, Debug, Default)]
pub struct Derived {
    pub rows: Vec<Arc<RemoteTorrent>>,
    pub counts: Counts,
}

/// The rank of a state in the Status column: what goes on first, what failed before all.
fn rank(s: RemoteStatus) -> u8 {
    match s {
        RemoteStatus::Error | RemoteStatus::Missing => 0,
        RemoteStatus::Downloading => 1,
        RemoteStatus::Metadata => 2,
        RemoteStatus::Stalled => 3,
        RemoteStatus::Checking => 4,
        RemoteStatus::Moving => 5,
        RemoteStatus::Queued => 6,
        RemoteStatus::Seeding => 7,
        RemoteStatus::Stopped => 8,
        RemoteStatus::Completed => 9,
        RemoteStatus::Other => 10,
    }
}

/// Values first, those without one last whichever way the column runs.
fn known_first<T: Ord>(a: Option<T>, b: Option<T>, desc: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            let o = a.cmp(&b);
            if desc { o.reverse() } else { o }
        }
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

fn compare(a: &RemoteTorrent, b: &RemoteTorrent, s: Sort) -> Ordering {
    let way = |o: Ordering| if s.desc { o.reverse() } else { o };
    match s.by {
        Col::Name => way(cmp_names(&a.name, &b.name, true)),
        Col::Queue => known_first(
            (a.queue > 0).then_some(a.queue),
            (b.queue > 0).then_some(b.queue),
            s.desc,
        ),
        Col::Size => way(a.size.cmp(&b.size)),
        Col::Progress => way(a.progress.total_cmp(&b.progress)),
        Col::Status => way(rank(a.status).cmp(&rank(b.status))),
        Col::Seeds => way((a.seeds, a.seeds_all).cmp(&(b.seeds, b.seeds_all))),
        Col::Peers => way((a.peers, a.peers_all).cmp(&(b.peers, b.peers_all))),
        Col::Down => way(a.down_speed.cmp(&b.down_speed)),
        Col::Up => way(a.up_speed.cmp(&b.up_speed)),
        Col::Eta => known_first(a.eta, b.eta, s.desc),
        Col::Ratio => way(a.ratio.total_cmp(&b.ratio)),
        Col::Category => known_first(
            (!a.category.is_empty()).then(|| a.category.to_lowercase()),
            (!b.category.is_empty()).then(|| b.category.to_lowercase()),
            s.desc,
        ),
        Col::Added => way(a.added_on.cmp(&b.added_on)),
    }
}

pub fn derive(v: &RemoteView, f: &Filter, s: Sort) -> Derived {
    let words: Vec<String> = f.words.split_whitespace().map(str::to_lowercase).collect();
    let found = |t: &RemoteTorrent| {
        if words.is_empty() {
            return true;
        }
        let name = t.name.to_lowercase();
        words.iter().all(|w| {
            name.contains(w)
                || t.hash.starts_with(w.as_str())
                || t.category.to_lowercase().contains(w)
                || t.tags.iter().any(|x| x.to_lowercase().contains(w))
        })
    };
    let mut counts = Counts::default();
    let mut rows = Vec::new();
    for t in &v.torrents {
        for (n, state) in counts.states.iter_mut().zip(State::ALL) {
            *n += usize::from(state.takes(t));
        }
        *counts.categories.entry(t.category.clone()).or_default() += 1;
        if t.tags.is_empty() {
            *counts.tags.entry(String::new()).or_default() += 1;
        }
        for tag in &t.tags {
            *counts.tags.entry(tag.clone()).or_default() += 1;
        }
        let takes = f.state.takes(t)
            && f.category.as_ref().is_none_or(|c| *c == t.category)
            && f.tag.as_ref().is_none_or(|x| {
                if x.is_empty() { t.tags.is_empty() } else { t.tags.contains(x) }
            })
            && found(t);
        if takes {
            rows.push(t.clone());
        }
    }
    rows.sort_by(|a, b| {
        compare(a, b, s)
            .then_with(|| cmp_names(&a.name, &b.name, true))
            .then_with(|| a.hash.cmp(&b.hash))
    });
    Derived { rows, counts }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(name: &str, status: RemoteStatus, progress: f64) -> RemoteTorrent {
        RemoteTorrent {
            hash: format!("{:040x}", name.bytes().fold(7u64, |h, b| h * 31 + u64::from(b))),
            name: name.into(),
            status,
            progress,
            ..Default::default()
        }
    }

    fn view(list: Vec<RemoteTorrent>) -> RemoteView {
        RemoteView {
            server: Default::default(),
            version: String::new(),
            api: String::new(),
            can: crate::api::RemoteCan { tags: true },
            transfer: Default::default(),
            torrents: list.into_iter().map(Arc::new).collect(),
            categories: Vec::new(),
            tags: Vec::new(),
        }
    }

    fn names(v: &RemoteView, f: &Filter, s: Sort) -> Vec<String> {
        derive(v, f, s).rows.iter().map(|t| t.name.clone()).collect()
    }

    fn some() -> RemoteView {
        let mut linux = t("Linux 10", RemoteStatus::Downloading, 0.5);
        linux.down_speed = 10;
        linux.eta = Some(60);
        linux.category = "iso".into();
        linux.tags = vec!["work".into()];
        let mut older = t("Linux 9", RemoteStatus::Seeding, 1.);
        older.added_on = 5;
        let mut film = t("Фильм", RemoteStatus::Completed, 1.);
        film.added_on = 9;
        film.tags = vec!["keep".into()];
        view(vec![linux, older, film, t("Broken", RemoteStatus::Missing, 0.2)])
    }

    #[test]
    fn remote_list_filters_and_counts() {
        let v = some();
        let s = Sort { by: Col::Name, desc: false };
        let state = |state| names(&v, &Filter { state, ..Default::default() }, s);
        assert_eq!(state(State::All), ["Broken", "Linux 9", "Linux 10", "Фильм"]);
        assert_eq!(state(State::Downloading), ["Linux 10"]);
        assert_eq!(state(State::Seeding), ["Linux 9"]);
        assert_eq!(state(State::Active), ["Linux 10"]);
        assert_eq!(state(State::Paused), ["Фильм"]);
        assert_eq!(state(State::Failed), ["Broken"]);
        let d = derive(&v, &Filter::default(), s);
        assert_eq!(d.counts.states, [4, 1, 1, 1, 1, 1]);
        assert_eq!((d.counts.categories["iso"], d.counts.categories[""]), (1, 3));
        assert_eq!((d.counts.tags["keep"], d.counts.tags[""]), (1, 2));
        // The counts do not depend on what is typed.
        let f = Filter { words: "фильм".into(), ..Default::default() };
        assert_eq!(derive(&v, &f, s).counts, d.counts);
        assert_eq!(names(&v, &f, s), ["Фильм"]);
        let by = |f: Filter| names(&v, &f, s);
        assert_eq!(by(Filter { words: "10 linux".into(), ..Default::default() }), ["Linux 10"]);
        assert_eq!(by(Filter { words: "work".into(), ..Default::default() }), ["Linux 10"]);
        assert_eq!(by(Filter { category: Some("iso".into()), ..Default::default() }), ["Linux 10"]);
        assert_eq!(by(Filter { tag: Some("keep".into()), ..Default::default() }), ["Фильм"]);
        assert_eq!(by(Filter { tag: Some(String::new()), ..Default::default() }), ["Broken", "Linux 9"]);
    }

    #[test]
    fn remote_list_sorts_and_keeps_the_unknown_last() {
        let v = some();
        let f = Filter::default();
        assert_eq!(names(&v, &f, Sort::default())[..2], ["Фильм", "Linux 9"]);
        for desc in [false, true] {
            // Only one has a time left: it stands first whichever way the column runs.
            assert_eq!(names(&v, &f, Sort { by: Col::Eta, desc })[0], "Linux 10");
            assert_eq!(names(&v, &f, Sort { by: Col::Category, desc })[0], "Linux 10");
        }
        let s = Sort::default().click(Col::Name);
        assert_eq!(s, Sort { by: Col::Name, desc: false });
        assert_eq!(s.click(Col::Name), Sort { by: Col::Name, desc: true });
        assert_eq!(s.click(Col::Down), Sort { by: Col::Down, desc: true });
    }

    #[test]
    fn remote_list_forgets_filters_the_server_lost() {
        let mut v = some();
        v.categories = vec![crate::api::RemoteCategory { name: "iso".into(), save_path: String::new() }];
        v.tags = vec!["keep".into()];
        let mut f = Filter {
            category: Some("iso".into()),
            tag: Some("gone".into()),
            ..Default::default()
        };
        f.keep_known(&v);
        assert_eq!((f.category.as_deref(), f.tag.as_deref()), (Some("iso"), None));
        f.category = Some(String::new());
        f.keep_known(&v);
        assert_eq!(f.category.as_deref(), Some(""), "«no category» is always there");
    }

    #[test]
    fn remote_columns_fit_the_window() {
        let has = |w: f32, c: Col| Col::fit(w, 1., true, true).iter().any(|x| x.0 == c);
        for w in [520., 640., 760., 960., 1200., 1900.] {
            let cols = Col::fit(w, 1., true, true);
            let sum = cols.iter().map(|x| x.1).sum::<f32>()
                + Col::GAP * (cols.len() - 1) as f32
                + 2. * Col::PAD;
            assert!((sum - w).abs() < 1. || cols.iter().any(|x| x.0 == Col::Name && x.1 == 80.), "{w}: {sum}");
            for c in [Col::Name, Col::Progress, Col::Status, Col::Down, Col::Up] {
                assert!(has(w, c), "{c:?} at {w}");
            }
        }
        assert!(!has(760., Col::Added) && has(1900., Col::Added));
        assert!(!Col::fit(1900., 1., false, false).iter().any(|x| matches!(x.0, Col::Queue | Col::Category)));
        // Bigger text: fewer columns, the name still has its room.
        assert!(Col::fit(1200., 1.4, true, true).len() < Col::fit(1200., 1., true, true).len());
    }
}
