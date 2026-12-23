//! Search (components/Search.tsx, grown into qBittorrent's search engine): a query goes to the
//! owner's Torznab indexers (Jackett, Prowlarr) and to the enabled search plugins at once; each
//! search opens a tab of its own whose results come in as each engine answers. Tabs and the
//! query history come back after a restart (Settings → Search); a middle click closes a tab.
//! What is picked downloads to Intake: magnets and links directly, a plugin's own links through
//! the plugin. `AppModel::search_for` opens it with words to look for (the demo's `--q` too).

#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, AsyncApp, Context, Entity, ScrollHandle, Subscription, WeakEntity, Window};
use bolttorrent_services::{ARCHIVE, archive_on, plugins::meta};

use crate::views::after::After as _;
use crate::{
    api::{
        Indexer, IndexerError, Kind, PluginSearchPage, PluginsView, PythonState, SavedFilter,
        SavedTab, SearchResult, SearchSession, Source,
    },
    i18n::{L, Lf},
    model::{AppModel, Gate, ToastTone},
    views::{
        dialogs::{DialogFocus, Menus, Shown},
        have::{self, Have},
        list::viewport::{Lines, line_key},
        offers::Walk,
        popup::Popup,
        rss::{no_source, source_of},
        search_filter as sf,
    },
};

/// Where Python comes from: the owner installs it, BoltTorrent only points the way.
pub const PYTHON_DOWNLOAD: &str = "https://www.python.org/downloads/windows/";
/// How often a running search is asked for what it found.
const POLL: Duration = Duration::from_millis(350);
/// The size boxes start in GB: what is looked for here is a film or a season (`sf::UNITS`).
const GB: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Seeders,
    Size,
    Date,
}

impl SortKey {
    fn of(self, r: &SearchResult) -> i128 {
        match self {
            SortKey::Seeders => r.seeders.map_or(-1, i128::from),
            SortKey::Size => r.size.map_or(-1, i128::from),
            SortKey::Date => r.pub_unix.map_or(-1, i128::from),
        }
    }
}

/// Biggest, most seeded or newest first (`desc`), else the other way round; unknown values
/// last either way; ties keep the engines' order. `rows`: places in `results`.
fn sort(results: &[SearchResult], rows: &mut [usize], key: SortKey, desc: bool) {
    if desc {
        rows.sort_by_key(|i| std::cmp::Reverse(key.of(&results[*i])));
    } else {
        rows.sort_by_key(|i| {
            let k = key.of(&results[*i]);
            (k < 0, k)
        });
    }
}

/// The filter row's boxes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum FBox {
    Text,
    SeedsMin,
    SeedsMax,
    SizeMin,
    SizeMax,
}

const FBOXES: [FBox; 5] = [
    FBox::Text,
    FBox::SeedsMin,
    FBox::SeedsMax,
    FBox::SizeMin,
    FBox::SizeMax,
];

/// One search: its query, what came back and what is still running.
struct Tab {
    id: u64,
    query: String,
    category: String,
    results: Vec<SearchResult>,
    /// The sources that did not answer.
    errors: Vec<IndexerError>,
    /// The search is being started.
    starting: bool,
    /// The search under way and where its next poll starts.
    job: Option<u64>,
    next: usize,
    /// Who has not answered yet, and how many were asked.
    waiting: Vec<String>,
    asked: u32,
    filter: SavedFilter,
    /// The unit both boxes of the size are in.
    unit: usize,
    /// The row of the exact filters was opened.
    filters_open: bool,
    /// Counts the changes of `results`: what is shown of them is worked out once for each.
    rev: u64,
    /// Came back from the last run; its results may not have been kept.
    restored: bool,
    /// No engine that is on knows the category, so none was asked.
    unasked: bool,
    /// The engines couldn't be asked (a toast said why).
    failed: bool,
}

impl Tab {
    fn new(id: u64, query: String, category: String) -> Self {
        Tab {
            id,
            query,
            category,
            results: Vec::new(),
            errors: Vec::new(),
            starting: false,
            job: None,
            next: 0,
            waiting: Vec::new(),
            asked: 0,
            filter: SavedFilter::default(),
            unit: GB,
            filters_open: false,
            rev: 0,
            restored: false,
            unasked: false,
            failed: false,
        }
    }

    fn busy(&self) -> bool {
        self.starting || self.job.is_some()
    }

    fn take(&mut self, page: PluginSearchPage) {
        self.rev += u64::from(!page.hits.is_empty());
        self.results.extend(page.hits);
        self.next = page.next;
        self.errors = page.errors;
        self.waiting = page.waiting;
        self.asked = page.asked;
        self.unasked = page.asked == 0;
        if page.running == 0 {
            self.job = None;
        }
    }
}

/// What the open menu is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Menu {
    /// A result, by its key.
    Result(u64),
    History,
}

/// The open tab's results that are shown, by their places in it, with the key of each. Worked out
/// again when the results, the filter or the order change, not with every frame.
#[derive(Default)]
struct Order {
    of: Option<(u64, u64, SavedFilter, SortKey, bool)>,
    rows: Rc<Vec<usize>>,
    keys: Rc<Vec<u64>>,
}

pub struct SearchView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    presence: Shown<()>,
    query: Option<Entity<InputState>>,
    boxes: HashMap<FBox, Entity<InputState>>,
    /// Filter boxes whose text isn't a number.
    bad: HashSet<FBox>,
    _subs: Vec<Subscription>,
    shown: bool,
    /// Bumped when the window closes: a late list of indexers is dropped.
    era: u64,
    indexers: Option<Vec<Indexer>>,
    failed: bool,
    plugins: Option<PluginsView>,
    tabs: Vec<Tab>,
    current: usize,
    next_tab: u64,
    history: Vec<String>,
    session_loaded: bool,
    /// The category new searches use (an index of `meta::CATEGORIES`).
    category: usize,
    sort: SortKey,
    /// Biggest first; a second click on the column's header turns it round.
    sort_desc: bool,
    menus: Menus,
    /// The tab whose filters the boxes show.
    synced_tab: Option<u64>,
    /// The tab whose words were put into the box.
    text_of: Option<u64>,
    /// The link a plugin is fetching.
    fetching: Option<String>,
    /// The plugins dialog was open: when it closes, the list is read again.
    plugins_was_open: bool,
    focus_query: bool,
    /// Words to put into the box on the next frame.
    pending_text: Option<String>,
    scroll: ScrollHandle,
    lines: Lines,
    /// The chosen result and the one under the pointer.
    walk: Walk,
    /// The open menu, and what it is of.
    popup: Option<Popup>,
    menu: Menu,
    /// The torrents of the list, to tell what is there already.
    have: Have,
    order: Order,
    /// The names of what the RSS feeds have, and the feeds: their next episodes can be had.
    fed: HashMap<String, Vec<String>>,
    /// The words in the box are chosen whole: the next letter starts a new query.
    select_query: bool,
    /// The tab strip: a new or picked tab is scrolled into sight (`reveal_tab`).
    tabs_scroll: ScrollHandle,
    reveal_tab: bool,
}

/// A source as the window calls it: the built-in one has a name in each language.
pub(crate) fn source_name(name: &str) -> &str {
    if name == ARCHIVE { L("Internet Archive", "Архив Интернета") } else { name }
}

/// Who a running search still waits for.
fn waiting_text(waiting: &[String], asked: u32) -> String {
    let left = waiting.len() as u32;
    let done = asked.saturating_sub(left);
    let who = match waiting {
        [] => return L("Searching\u{2026}", "Ищем\u{2026}").to_owned(),
        [a] => source_name(a).to_owned(),
        [a, b] => format!("{}{comma}{}", source_name(a), source_name(b), comma = crate::i18n::comma()),
        [a, ..] => Lf!(
            "{first} and {left} more",
            "{first} и ещё {left}",
            first = source_name(a),
            left = left - 1,
        ),
    };
    if done == 0 {
        Lf!("Asking {who}", "Спрашиваем: {who}")
    } else {
        Lf!("{done} of {asked} answered, waiting for {who}", "Ответили {done} из {asked}, ждём: {who}")
    }
}

fn is_magnet(link: &str) -> bool {
    link.trim().to_ascii_lowercase().starts_with("magnet:")
}

impl SearchView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            presence: Shown::default(),
            query: None,
            boxes: HashMap::new(),
            bad: HashSet::new(),
            _subs: Vec::new(),
            shown: false,
            era: 0,
            indexers: None,
            failed: false,
            plugins: None,
            tabs: Vec::new(),
            current: 0,
            next_tab: 0,
            history: Vec::new(),
            session_loaded: false,
            category: 0,
            sort: SortKey::Seeders,
            sort_desc: true,
            menus: Menus::default(),
            synced_tab: None,
            text_of: None,
            fetching: None,
            plugins_was_open: false,
            focus_query: false,
            pending_text: None,
            scroll: ScrollHandle::new(),
            lines: Lines::default(),
            walk: Walk::new(cx),
            popup: None,
            menu: Menu::History,
            have: Have::default(),
            order: Order::default(),
            fed: HashMap::new(),
            select_query: false,
            tabs_scroll: ScrollHandle::new(),
            reveal_tab: false,
        }
    }

    fn ensure_query(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(q) = &self.query {
            return q.clone();
        }
        let q = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L(
                "Name of a release, such as ubuntu 24.04",
                "Название раздачи, например ubuntu 24.04",
            ))
        });
        self._subs
            .push(cx.subscribe(&q, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.run(None, cx),
                _ => {}
            }));
        self.query = Some(q.clone());
        q
    }

    /// The filter boxes, made once.
    fn ensure_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.boxes.is_empty() {
            return;
        }
        for b in FBOXES {
            let ph = match b {
                FBox::Text => L("Filter by name", "Фильтр по названию"),
                FBox::SeedsMin | FBox::SizeMin => L("from", "от"),
                FBox::SeedsMax | FBox::SizeMax => L("to", "до"),
            };
            let s = cx.new(|cx| InputState::new(window, cx).placeholder(ph));
            self._subs
                .push(cx.subscribe(&s, move |this, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        this.filter_changed(b, cx);
                    }
                }));
            self.boxes.insert(b, s);
        }
    }

    fn box_text(&self, b: FBox, cx: &Context<Self>) -> String {
        self.boxes
            .get(&b)
            .map(|s| s.read(cx).value().to_string())
            .unwrap_or_default()
    }

    /// A box changed: its value goes into the open tab's filter when it reads.
    fn filter_changed(&mut self, b: FBox, cx: &mut Context<Self>) {
        let t = self.box_text(b, cx);
        let Some(tab) = self.tabs.get_mut(self.current) else {
            return;
        };
        let ok = match b {
            FBox::Text => {
                tab.filter.text = t;
                true
            }
            FBox::SeedsMin => sf::parse_count(&t)
                .map(|v| tab.filter.min_seeds = v)
                .is_ok(),
            FBox::SeedsMax => sf::parse_count(&t)
                .map(|v| tab.filter.max_seeds = v)
                .is_ok(),
            FBox::SizeMin => sf::parse_size(&t, tab.unit)
                .map(|v| tab.filter.min_size = v)
                .is_ok(),
            FBox::SizeMax => sf::parse_size(&t, tab.unit)
                .map(|v| tab.filter.max_size = v)
                .is_ok(),
        };
        if ok {
            self.bad.remove(&b);
        } else {
            self.bad.insert(b);
        }
        cx.notify();
    }

    /// The boxes show the open tab's filters (after a switch of tabs).
    fn sync_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.current) else {
            return;
        };
        if self.synced_tab == Some(tab.id) {
            return;
        }
        self.synced_tab = Some(tab.id);
        let f = tab.filter.clone();
        let (unit, query) = (tab.unit, tab.query.clone());
        let category = meta::CATEGORIES.iter().position(|c| *c == tab.category).unwrap_or(0);
        let n = |v: Option<u32>| v.map(|v| v.to_string()).unwrap_or_default();
        let values = [
            (FBox::Text, f.text.clone()),
            (FBox::SeedsMin, n(f.min_seeds)),
            (FBox::SeedsMax, n(f.max_seeds)),
            (FBox::SizeMin, sf::size_text(f.min_size, unit)),
            (FBox::SizeMax, sf::size_text(f.max_size, unit)),
        ];
        for (b, v) in values {
            if let Some(s) = self.boxes.get(&b) {
                s.update(cx, |s, cx| s.set_value(v, window, cx));
            }
        }
        self.bad.clear();
        // The box says what the results answer, and where they were looked for. Only when another
        // tab came: words typed since are the person's.
        let id = tab.id;
        if self.text_of != Some(id) {
            self.text_of = Some(id);
            self.category = category;
            self.pending_text.get_or_insert(query);
        }
    }

    fn text(&self, cx: &Context<Self>) -> String {
        self.query
            .as_ref()
            .map(|q| q.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.menus.close() || self.popup.take().is_some() {
            cx.notify();
            return;
        }
        self.save_session(cx);
        self.model.update(cx, |m, cx| m.open_search(false, cx));
    }

    fn open_plugins(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_plugins(true, cx));
    }

    fn enabled_indexers(&self) -> Vec<String> {
        self.indexers
            .iter()
            .flatten()
            .filter(|x| x.enabled)
            .map(|x| x.name.clone())
            .collect()
    }

    /// Enabled plugins that load (their own names).
    fn enabled_plugins(&self) -> Vec<String> {
        self.plugins
            .iter()
            .flat_map(|v| &v.plugins)
            .filter(|p| p.enabled && p.error.is_none())
            .map(|p| p.display_name().to_owned())
            .collect()
    }

    fn python_ok(&self) -> bool {
        self.plugins
            .as_ref()
            .is_some_and(|v| v.python.state == PythonState::Ok)
    }

    /// A source of the owner's own would answer: an indexer that is on, or a plugin that is on
    /// with Python to run it.
    fn own_sources(&self) -> bool {
        !self.enabled_indexers().is_empty()
            || (!self.enabled_plugins().is_empty() && self.python_ok())
    }

    /// The built-in source is asked (`archive_on`).
    fn archive(&self) -> bool {
        self.plugins
            .as_ref()
            .is_some_and(|v| archive_on(v.settings.archive, self.own_sources()))
    }

    /// Someone would answer. Without that a search would open a tab that only says «nothing
    /// found».
    fn can_search(&self) -> bool {
        self.own_sources() || self.archive()
    }

    fn tab_index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    // ---- searching -------------------------------------------------------------------------

    /// Searches for `text` (the demo's query; else what is typed) in a new tab.
    fn run(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        let query = text.unwrap_or_else(|| self.text(cx)).trim().to_owned();
        if query.is_empty() || !self.can_search() {
            return;
        }
        let cat = meta::CATEGORIES[self.category.min(meta::CATEGORIES.len() - 1)].to_owned();
        // The same words once more: the open tab asks again, there is nothing for a second one.
        if let Some(t) = self.tabs.get(self.current)
            && t.query == query
            && t.category == cat
        {
            if !t.busy() {
                self.again(t.id, cx);
            }
            return;
        }
        let len = self
            .plugins
            .as_ref()
            .map_or(50, |v| v.settings.history_len as usize);
        sf::remember(&mut self.history, &query, len);
        self.next_tab += 1;
        self.tabs.push(Tab::new(self.next_tab, query, cat));
        self.current = self.tabs.len() - 1;
        self.reveal_tab = true;
        self.start(self.next_tab, cx);
    }

    /// The tab `id` asks every engine again (a tab brought back without its results).
    fn again(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(i) = self.tab_index(id) {
            let t = &mut self.tabs[i];
            t.results.clear();
            t.rev += 1;
            t.errors.clear();
            t.restored = false;
            self.start(id, cx);
        }
    }

    /// Asks every source that is on for the tab `id`.
    fn start(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else { return };
        let t = &mut self.tabs[i];
        let (query, cat) = (t.query.clone(), t.category.clone());
        t.starting = true;
        t.unasked = false;
        t.failed = false;
        t.next = 0;
        t.waiting.clear();
        let call = self.model.read(cx).backend().find_start(query, cat);
        let task = self.model.update(cx, |m, cx| {
            m.act(L("Couldn't search", "Не удалось выполнить поиск"), call, cx)
        });
        cx.after(task, move |this, job, cx| {
            let at = this.tab_index(id).filter(|i| this.tabs[*i].starting);
            let Some(i) = at else {
                // Closed or stopped before it started: the search ends at once.
                if let Some(job) = job {
                    let call = this.model.read(cx).backend().plugin_search_stop(job);
                    cx.background_spawn(call).detach();
                }
                return;
            };
            let t = &mut this.tabs[i];
            t.starting = false;
            t.failed = job.is_none();
            t.job = job;
            if let Some(job) = job {
                this.poll(id, job, cx);
            }
            this.finished(cx);
        });
        cx.notify();
    }

    /// A part of a search ended: when nothing runs any more, the tabs are kept.
    fn finished(&mut self, cx: &mut Context<Self>) {
        if !self.tabs.iter().any(Tab::busy) {
            self.save_session(cx);
        }
        cx.notify();
    }

    /// Asks the search `job` of the tab `id` for news until it is over: at once, as who is asked is
    /// known from the start, then every `POLL`.
    fn poll(&mut self, id: u64, job: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let call = this.update(cx, |this, cx| {
                    let i = this.tab_index(id).filter(|i| this.tabs[*i].job == Some(job))?;
                    let b = this.model.read(cx).backend();
                    Some(b.plugin_search_poll(job, this.tabs[i].next))
                });
                let Ok(Some(call)) = call else { return };
                let page = call.await;
                let on = this.update(cx, |this, cx| {
                    // Closed, stopped or asked again meanwhile.
                    let Some(i) = this.tab_index(id).filter(|i| this.tabs[*i].job == Some(job)) else {
                        return false;
                    };
                    let t = &mut this.tabs[i];
                    match page {
                        Ok(p) => t.take(p),
                        Err(_) => {
                            t.job = None;
                            t.failed = true;
                        }
                    }
                    let on = t.job.is_some();
                    this.finished(cx);
                    on
                });
                if !on.unwrap_or(false) {
                    return;
                }
                cx.background_executor().timer(POLL).await;
            }
        })
        .detach();
    }

    /// Stops the open tab's search; what came stays.
    fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.tabs.get_mut(self.current) else {
            return;
        };
        t.starting = false;
        t.waiting.clear();
        if let Some(job) = t.job.take() {
            let b = self.model.read(cx).backend();
            // What it found up to now still comes in.
            let (id, next) = (t.id, t.next);
            let stop = b.plugin_search_stop(job);
            let poll = b.plugin_search_poll(job, next);
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let _ = stop.await;
                let page = poll.await;
                let _ = this.update(cx, |this, cx| {
                    if let (Some(i), Ok(p)) = (this.tab_index(id), page) {
                        this.tabs[i].take(p);
                    }
                    this.finished(cx);
                });
            })
            .detach();
        }
        self.finished(cx);
    }

    fn close_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        let t = self.tabs.remove(i);
        if let Some(job) = t.job {
            let call = self.model.read(cx).backend().plugin_search_stop(job);
            cx.background_spawn(call).detach();
        }
        if self.current >= self.tabs.len() {
            self.current = self.tabs.len().saturating_sub(1);
        } else if i < self.current {
            self.current -= 1;
        }
        self.synced_tab = None;
        self.reveal_tab = true;
        self.save_session(cx);
        cx.notify();
    }

    fn pick_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        if i < self.tabs.len() && i != self.current {
            self.current = i;
            self.synced_tab = None;
            self.reveal_tab = true;
            cx.notify();
        }
    }

    // ---- what is shown -------------------------------------------------------------------

    /// The open tab's results that pass its filter, in the chosen order.
    fn order(&mut self) -> (Rc<Vec<usize>>, Rc<Vec<u64>>) {
        let Some(t) = self.tabs.get(self.current) else {
            return Default::default();
        };
        let of = (t.id, t.rev, t.filter.clone(), self.sort, self.sort_desc);
        if self.order.of.as_ref() != Some(&of) {
            let mut rows: Vec<usize> = (0..t.results.len())
                .filter(|i| sf::passes(&t.results[*i], &t.filter, &t.query))
                .collect();
            sort(&t.results, &mut rows, self.sort, self.sort_desc);
            let key = |i: &usize| {
                let r = &t.results[*i];
                line_key((&r.link, &r.title, &r.indexer))
            };
            self.order.keys = Rc::new(rows.iter().map(key).collect());
            self.order.rows = Rc::new(rows);
            self.order.of = Some(of);
        }
        (self.order.rows.clone(), self.order.keys.clone())
    }

    /// The result with this key, if it is shown.
    fn result(&mut self, key: u64) -> Option<SearchResult> {
        let (rows, keys) = self.order();
        let i = rows[keys.iter().position(|k| *k == key)?];
        self.tabs.get(self.current)?.results.get(i).cloned()
    }

    // ---- what is kept --------------------------------------------------------------------

    fn save_session(&mut self, cx: &mut Context<Self>) {
        if !self.session_loaded {
            return;
        }
        let s = SearchSession {
            tabs: self
                .tabs
                .iter()
                .map(|t| SavedTab {
                    query: t.query.clone(),
                    category: t.category.clone(),
                    results: t.results.clone(),
                    filter: t.filter.clone(),
                })
                .collect(),
            current: self.current,
            history: self.history.clone(),
        };
        let call = self.model.read(cx).backend().set_search_session(s);
        self.model
            .update(cx, |m, cx| {
                m.act(
                    L(
                        "Couldn't keep the search tabs",
                        "Не удалось сохранить вкладки поиска",
                    ),
                    call,
                    cx,
                )
            })
            .detach();
    }

    fn restore(&mut self, s: SearchSession) {
        self.history = s.history;
        for t in s.tabs {
            self.next_tab += 1;
            let mut tab = Tab::new(self.next_tab, t.query, t.category);
            if let Some(size) = t.filter.min_size.or(t.filter.max_size) {
                tab.unit = sf::unit_for(Some(size));
            }
            tab.results = t.results;
            tab.filter = t.filter;
            tab.restored = true;
            self.tabs.push(tab);
        }
        self.current = s.current.min(self.tabs.len().saturating_sub(1));
        self.synced_tab = None;
        self.reveal_tab = true;
    }

    // ---- downloading ---------------------------------------------------------------------

    /// To Intake: through the add dialog, which opens over the results and gives them back, or at
    /// once (`now`, or when the dialog is switched off).
    fn add(&mut self, source: Source, now: bool, cx: &mut Context<Self>) {
        self.save_session(cx);
        self.model.update(cx, |m, cx| {
            let direct = now
                || m.snap
                    .as_deref()
                    .is_some_and(|s| !s.settings.adding.show_dialog);
            if direct {
                crate::views::dialogs::quick::add_now(m, vec![source], cx);
            } else {
                m.open_gate(
                    Some(Gate {
                        kind: Kind::Intake,
                        source: Some(source),
                    }),
                    cx,
                );
            }
        });
    }

    fn download(&mut self, r: SearchResult, now: bool, cx: &mut Context<Self>) {
        let own = r.plugin.as_deref().filter(|pid| {
            !is_magnet(&r.link)
                && self
                    .plugins
                    .iter()
                    .flat_map(|v| &v.plugins)
                    .any(|p| p.id == *pid && p.downloads)
        });
        let Some(pid) = own.map(str::to_owned) else {
            match source_of(&r.link) {
                Some(source) => self.add(source, now, cx),
                None => self.model.update(cx, |m, cx| {
                    m.say(no_source(), ToastTone::Error, cx);
                }),
            }
            return;
        };
        // The plugin fetches its own result (5.3), then it is added like a file.
        let link = r.link.clone();
        self.fetching = Some(link.clone());
        let call = self.model.read(cx).backend().plugin_download(&pid, &r.link);
        let task = self.model.update(cx, |m, cx| {
            m.act(
                L(
                    "The plugin couldn't download the torrent",
                    "Плагин не смог скачать торрент",
                ),
                call,
                cx,
            )
        });
        cx.after(task, move |this, path, cx| {
            this.fetching = None;
            if let Some(got) = path {
                // some plugins find a magnet instead of saving a file
                let source = match is_magnet(&got) {
                    true => Source::Magnet(got.trim().to_owned()),
                    false => Source::File(got),
                };
                this.model.update(cx, |m, _| have::fetched(m, &source, &link));
                this.add(source, now, cx);
            }
            cx.notify();
        });
        cx.notify();
    }

    // ---- loading ---------------------------------------------------------------------------

    fn load(&mut self, cx: &mut Context<Self>) {
        let era = self.era;
        let b = self.model.read(cx).backend();
        let (ix_call, pl_call) = (b.indexers(), b.search_plugins(false));
        let session_call = (!self.session_loaded).then(|| b.search_session());
        self.read_fed(cx);
        let task = self.model.update(cx, |m, cx| {
            m.act(
                L(
                    "Couldn't read where to search",
                    "Не удалось прочитать, где искать",
                ),
                ix_call,
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let plugins = pl_call.await.ok();
            let session = match session_call {
                Some(c) => Some(c.await.unwrap_or_default()),
                None => None,
            };
            let r = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(s) = session
                    && !this.session_loaded
                {
                    this.session_loaded = true;
                    this.restore(s);
                }
                this.plugins = plugins.or(this.plugins.take());
                if this.era != era {
                    return;
                }
                let Some(list) = r else {
                    this.failed = true;
                    cx.notify();
                    return;
                };
                this.indexers = Some(list);
                let any_on = this.can_search();
                this.focus_query = any_on;
                this.select_query = this.focus_query;
                cx.notify();
            });
        })
        .detach();
    }

    /// The sources again (after «Где искать» closed).
    fn load_plugins(&mut self, cx: &mut Context<Self>) {
        let b = self.model.read(cx).backend();
        let call = futures::future::try_join(b.search_plugins(false), b.indexers());
        cx.after_ok(call, move |this, (v, list), cx| {
            this.plugins = Some(v);
            this.indexers = Some(list);
            cx.notify();
        });
    }
}

mod bar;
mod draw;
mod follow;
mod table;
