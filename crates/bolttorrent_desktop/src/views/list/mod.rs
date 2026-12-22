//! The list column (components/List.tsx and Menu.tsx): the tab's torrents as rows or a table,
//! with the filter chips, search, sort and category selects, several picked at once with their
//! bar, the keyboard of a listbox and the row menu.
//!
//! The order of the rows stays put while speeds change (`sort::order_key`); Ctrl+F arrives as
//! `UiEvent::FocusSearch` from the model and focuses the search box.

pub(crate) mod actions;
mod columns;
pub(crate) mod dht_search;
pub(crate) mod find;
pub(crate) mod query;
pub(crate) mod menu;
mod row;
pub(crate) mod viewport;
pub(crate) mod sort;
mod table;
pub(crate) mod ui;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::Duration,
};
use web_time::UNIX_EPOCH;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Bounds, ClickEvent, Context, Div, Entity,
    FocusHandle, Focusable as _, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, TextRun, WeakEntity, Window,
    actions, anchored, canvas, deferred, div, font, point, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Backend, Haves, Kind, StateName, Torrent, WindowShare},
    format::bytes,
    i18n::{L, Lang, lang},
    keys,
    layout::GroupBy,
    model::{AppModel, Filter, Gate, Order, SortKey, UiEvent, ViewMode},
    motion,
    prefs::Look,
    tabs::TabId,
    theme::{self, Palette, glyph},
    views::{
        classic::groups::{self, Group, Line},
        hints,
        tablo::anim,
    },
};

use menu::{
    Cat, Entry, Pick, RowAct, TableAct, cat_menu, columns_menu, filter_menu, row_menu, sort_menu,
};
use sort::{
    filter_label_in, filters_in, gathered, order_key, ordered, passes_in, queue_numbers,
    sort_label, sorts_in, state_group,
};
use ui::{Variant, button, icon, icon_button, quiet_icon, seg_button, select_box, text_width, tip};

const LIST: &str = "TorrentList";
const SEARCH: &str = "TorrentSearch";
const MENU: &str = "TorrentMenu";

actions!(
    bolttorrent_list,
    [
        /// ↑ / ↓
        SelectPrev,
        SelectNext,
        /// Shift+↑ / Shift+↓: pick the next one too
        ExtendPrev,
        ExtendNext,
        /// Alt+↑ / Alt+↓: move in the download queue (Intake)
        QueueUp,
        QueueDown,
        /// Home / End
        SelectFirst,
        SelectLast,
        ExtendFirst,
        ExtendLast,
        /// Enter
        OpenRow,
        /// Space: pause or resume
        ToggleRow,
        /// Del
        RemoveRows,
        /// The menu key, Shift+F10
        RowMenu,
        /// Ctrl+A
        PickAll,
        /// Ctrl+Shift+A: the picked rows turned inside out
        InvertPicked,
        /// Esc with several picked
        ClearPicked,
        /// Esc in the search box: empty it and go back to the list
        SearchEscape,
        /// ↑ / ↓ / Enter / Esc in the popup
        MenuPrev,
        MenuNext,
        MenuPick,
        MenuClose,
        /// → on a line that opens a list, ← back from it
        MenuInto,
        MenuBack,
    ]
);

/// ↑ / ↓ in Tablo's details panel while it has the focus (a click there takes it from the
/// list): the list moves its selection as its own keys would, and the panel follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepList(pub bool);

impl gpui_kit::EventEmitter<StepList> for AppModel {}

/// The list's own keys; they come before the window's (a deeper context), and Esc goes on to
/// the window's when the list has nothing to drop.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        keys::bind("up", SelectPrev, Some(LIST)),
        keys::bind("down", SelectNext, Some(LIST)),
        keys::bind("shift-up", ExtendPrev, Some(LIST)),
        keys::bind("shift-down", ExtendNext, Some(LIST)),
        keys::bind("alt-up", QueueUp, Some(LIST)),
        keys::bind("alt-down", QueueDown, Some(LIST)),
        keys::bind("home", SelectFirst, Some(LIST)),
        keys::bind("end", SelectLast, Some(LIST)),
        keys::bind("shift-home", ExtendFirst, Some(LIST)),
        keys::bind("shift-end", ExtendLast, Some(LIST)),
        keys::bind("enter", OpenRow, Some(LIST)),
        keys::bind("space", ToggleRow, Some(LIST)),
        keys::bind("delete", RemoveRows, Some(LIST)),
        // A big keyboard of a Mac has Home, End and ⌦ too, a small one none of them.
        #[cfg(target_os = "macos")]
        gpui_kit::KeyBinding::new("home", SelectFirst, Some(LIST)),
        #[cfg(target_os = "macos")]
        gpui_kit::KeyBinding::new("end", SelectLast, Some(LIST)),
        #[cfg(target_os = "macos")]
        gpui_kit::KeyBinding::new("delete", RemoveRows, Some(LIST)),
        #[cfg(target_os = "macos")]
        keys::bind("cmd-shift-up", ExtendFirst, Some(LIST)),
        #[cfg(target_os = "macos")]
        keys::bind("cmd-shift-down", ExtendLast, Some(LIST)),
        keys::bind("menu", RowMenu, Some(LIST)),
        keys::bind("shift-f10", RowMenu, Some(LIST)),
        keys::bind("ctrl-a", PickAll, Some(LIST)),
        keys::bind("ctrl-shift-a", InvertPicked, Some(LIST)),
        keys::bind("escape", ClearPicked, Some(LIST)),
        keys::bind("escape", SearchEscape, Some(SEARCH)),
        keys::bind("up", MenuPrev, Some(MENU)),
        keys::bind("down", MenuNext, Some(MENU)),
        keys::bind("enter", MenuPick, Some(MENU)),
        keys::bind("space", MenuPick, Some(MENU)),
        keys::bind("escape", MenuClose, Some(MENU)),
        keys::bind("right", MenuInto, Some(MENU)),
        keys::bind("left", MenuBack, Some(MENU)),
    ]);
}

/// The open popup: a row's menu at a point, one of the two selects under its box, or the
/// filters behind «More» (the chips the header could not show, `ListView::chips_shown` on)
/// under it.
#[derive(Clone, Debug, PartialEq)]
enum PopupKind {
    Row {
        hash: String,
        at: Point<Pixels>,
        /// The list that stands in the menu's place ("Queue ›", "Copy ›", "More ›").
        list: Option<Opened>,
    },
    Sort,
    Category,
    Filter,
    /// The table's columns and groups, at a heading or its button.
    Columns { at: Point<Pixels> },
}

/// A list of the row menu in the menu's place: its first line, the way back, lies on the line
/// that opened it, under the pointer that pressed it, and it is as wide as the menu was.
#[derive(Clone, Debug, PartialEq)]
struct Opened {
    act: RowAct,
    at: Point<Pixels>,
    width: Pixels,
}

/// The narrowest a popup gets.
const POPUP_W: Pixels = px(230.);
/// From the popup's edge to its lines: the border and the padding.
const POPUP_EDGE: Pixels = px(5.);

impl PopupKind {
    /// The slot of the columns' menu.
    const COLUMNS: usize = 4;

    /// Which of the popups this is: each comes and goes on its own (`POP_IDS`).
    fn slot(&self) -> usize {
        match self {
            PopupKind::Row { .. } => 0,
            PopupKind::Sort => 1,
            PopupKind::Category => 2,
            PopupKind::Filter => 3,
            PopupKind::Columns { .. } => Self::COLUMNS,
        }
    }

    fn least_w(&self) -> Pixels {
        match self {
            PopupKind::Row { list: Some(l), .. } => l.width,
            _ => POPUP_W,
        }
    }
}

/// The keys of the popups' presence, by `PopupKind::slot`.
const POP_IDS: [&str; 5] = [
    "list-pop-row",
    "list-pop-sort",
    "list-pop-cat",
    "list-pop-filter",
    "list-pop-columns",
];

struct Popup {
    kind: PopupKind,
    /// The entry the keyboard is on.
    hi: Option<usize>,
    /// It hangs above its point: there was no room below.
    up: bool,
}

/// A popup on its way out, drawn as it last was until its exit ends; it takes no clicks.
struct Gone {
    kind: PopupKind,
    entries: Vec<Entry>,
    hi: Option<usize>,
    up: bool,
}

/// What one frame of the list reads from the model.
struct Frame<'a> {
    /// What the tiles speak of; in the merged tab the list shows both networks (`scope`).
    mode: Kind,
    /// The network the list is limited to; none in the merged tab.
    scope: Option<Kind>,
    /// Seeding through a VPN is on (`AppModel::air_on`).
    air: bool,
    /// The merged tab's name, for its heading.
    merged_name: Option<String>,
    view: ViewMode,
    filter: Filter,
    order: Order,
    search: String,
    selected: Option<String>,
    picked: Vec<String>,
    brush: bool,
    shares: Option<HashMap<String, WindowShare>>,
    side_open: bool,
    all: Vec<&'a Torrent>,
    /// What the list shows, without the rows of the folded groups.
    rows: Vec<&'a Torrent>,
    /// The table's headings (none when there would be a single one), what it draws from top to
    /// bottom, and the sums of everything that passes the filters.
    groups: Vec<Group>,
    lines: Vec<Line>,
    total: Group,
    cats: Vec<String>,
    queue: HashMap<String, u32>,
    now: u64,
}

pub struct ListView {
    model: Entity<AppModel>,
    /// The rows (a listbox): the list keys work while it has focus.
    focus: FocusHandle,
    menu_focus: FocusHandle,
    /// Made on the first draw, which has the window an input needs.
    search: Option<Entity<InputState>>,
    /// The language of the search box's placeholder.
    /// The search box's placeholder.
    search_words: &'static str,
    subs: Vec<Subscription>,
    /// The model's requests (Ctrl+F, a row menu from the details panel), done on the next draw,
    /// which has the window they need.
    asked: Vec<UiEvent>,
    scroll: ScrollHandle,
    /// The steady order (hashes) and what it was worked out for.
    order: Vec<usize>,
    order_for: Option<(Option<Kind>, Order, GroupBy, u64)>,
    /// The table's groups: that of each torrent of `order`, their names, the folded ones.
    group_at: Vec<usize>,
    group_names: Vec<String>,
    folded: HashSet<String>,
    /// The visible rows of the last frame, in order: the keys move through them.
    rows: Vec<String>,
    /// The table's lines of the last frame; empty while a row's place is its line.
    lines: Vec<Line>,
    /// Where the lines of the last frame stand: the rows, the table's lower headings among them.
    steps: viewport::Steps,
    table: table::State,
    cat: Cat,
    /// The list (`AppModel::scope`) `cat` was chosen in.
    cat_for: Option<Kind>,
    popup: Option<Popup>,
    popup_gone: Option<Gone>,
    /// Where the lines of the row menu that open a list were drawn.
    openers: Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>,
    /// The popup (`PopupKind::slot`) a mouse down outside it just closed, and where: the
    /// click of that same press on the box that opened it must not open it again (a second
    /// click on a select, on «More» or on a «⋯» button closes its popup).
    closed_by: Option<(usize, Point<Pixels>)>,
    /// How many filter chips the header shows; the rest are in the «More» menu. Kept from the
    /// last header drawn, so an open menu follows a tab switch or a resize.
    chips_shown: usize,
    /// Where each popup is this frame (`POP_IDS`): 0 gone … 1 in place, `None` once it left.
    pops: [Option<f32>; 5],
    /// The keyboard moved last: a list without a chosen row shows that it has the keys, and
    /// the selection moves without a fade.
    kbd: bool,
    /// The row under the pointer: its shade fades in and out.
    hovered: Option<String>,
    /// The selection the list last scrolled to.
    scrolled_to: Option<String>,
    /// Piece maps of the rows still downloading, for their piece bars.
    haves: HashMap<String, Haves>,
    _haves_poll: Task<()>,
}

/// How often the strips of downloading rows reload their piece maps.
const HAVES_EVERY: Duration = Duration::from_millis(1500);
/// At most this many maps per round: the rows a window shows.
const HAVES_MAX: usize = 16;

fn unix_now() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl ListView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // Whatever the list shows (a search box or not): the requests wait for the next draw.
        cx.subscribe(&model, |this: &mut Self, model, ev: &UiEvent, cx| {
            if model.read(cx).look() != Look::Tablo {
                return;
            }
            this.asked.push(ev.clone());
            cx.notify();
        })
        .detach();
        cx.subscribe(&model, |this: &mut Self, model, ev: &StepList, cx| {
            if model.read(cx).look() == Look::Tablo {
                this.step(ev.0, false, cx);
            }
        })
        .detach();
        let poll = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok((backend, hashes)) = this.update(cx, |this, cx| this.haves_wanted(cx))
                else {
                    break;
                };
                for hash in hashes {
                    if let Ok(h) = backend.haves(&hash).await
                        && this
                            .update(cx, |this, cx| {
                                if this.haves.get(&hash) != Some(&h) {
                                    this.haves.insert(hash, h);
                                    cx.notify();
                                }
                            })
                            .is_err()
                    {
                        return;
                    }
                }
                cx.background_executor().timer(HAVES_EVERY).await;
            }
        });
        Self {
            model,
            focus: cx.focus_handle().tab_stop(true).tab_index(0),
            menu_focus: cx.focus_handle(),
            search: None,
            search_words: L("Find in the list", "Найти в списке"),
            subs: Vec::new(),
            asked: Vec::new(),
            scroll: ScrollHandle::new(),
            order: Vec::new(),
            order_for: None,
            group_at: Vec::new(),
            group_names: Vec::new(),
            folded: HashSet::new(),
            rows: Vec::new(),
            lines: Vec::new(),
            steps: viewport::Steps::default(),
            table: table::State::default(),
            cat: Cat::All,
            cat_for: None,
            popup: None,
            popup_gone: None,
            openers: Rc::default(),
            closed_by: None,
            chips_shown: 0,
            pops: [None; 5],
            kbd: false,
            hovered: None,
            scrolled_to: None,
            haves: HashMap::new(),
            _haves_poll: poll,
        }
    }

    /// The rows whose strips need a piece map (unfinished Intake rows that are not just
    /// queued), and forgets the maps of the others.
    fn haves_wanted(&mut self, cx: &App) -> (Arc<dyn Backend>, Vec<String>) {
        let m = self.model.read(cx);
        // Off screen nothing is drawn: the maps wait (and the old ones stay for the return). The
        // table draws plain bars.
        if !m.shown || m.view == ViewMode::Table {
            return (m.backend(), Vec::new());
        }
        let h = row_height();
        let first = ((-self.scroll.offset().y.as_f32() / h).floor() as usize).saturating_sub(1);
        let wanted: Vec<String> = self
            .rows
            .iter().skip(first).take(100)
            .filter_map(|h| m.torrent(h))
            .filter(|t| {
                t.kind == Kind::Intake
                    && !t.finished
                    && t.progress_bytes > 0
                    && matches!(t.state, StateName::Downloading | StateName::Paused)
            })
            .take(HAVES_MAX)
            .map(|t| t.info_hash.clone())
            .collect();
        self.haves.retain(|h, _| wanted.contains(h));
        (m.backend(), wanted)
    }

    /// The search box's state, and the wiring between it and `AppModel::search`; `words` is its
    /// placeholder.
    fn ensure_search(
        &mut self,
        words: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(s) = &self.search {
            if self.search_words != words {
                self.search_words = words;
                s.update(cx, |s, cx| s.set_placeholder(words, window, cx));
            }
            return s.clone();
        }
        let initial = self.model.read(cx).search.clone();
        let state = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(words);
            if !initial.is_empty() {
                s.set_value(initial, window, cx);
            }
            s
        });
        // Typing filters the list.
        self.subs.push(
            cx.subscribe_in(&state, window, |this, state, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let v = state.read(cx).value().to_string();
                    this.model.update(cx, |m, cx| {
                        if m.search != v {
                            m.set_search(v, cx)
                        }
                    });
                } else if matches!(ev, InputEvent::PressEnter { .. }) && !this.rows.is_empty() {
                    this.select_at(0, false, cx);
                    window.focus(&this.focus, cx);
                }
            }),
        );
        // The model empties it (another tab, "Show all"): the box follows.
        self.subs.push(
            cx.observe_in(&self.model, window, |this, model, window, cx| {
                let Some(state) = this.search.clone() else {
                    return;
                };
                let want = model.read(cx).search.clone();
                state.update(cx, |s, cx| {
                    if s.value().as_ref() != want.as_str() {
                        s.set_value(want, window, cx);
                    }
                });
            }),
        );
        self.search = Some(state.clone());
        self.search_words = words;
        state
    }

    /// Does what the model asked for since the last draw.
    fn answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for ev in std::mem::take(&mut self.asked) {
            // Classic has its own filter box and menus; this list is not on screen then.
            if self.model.read(cx).look() == Look::Classic {
                continue;
            }
            match ev {
                UiEvent::FocusSearch => {
                    self.ensure_search(self.search_words, window, cx).update(cx, |s, cx| {
                        s.focus(window, cx);
                        s.select_all(window, cx);
                    });
                }
                // The details panel's "More" button: the row's own menu, at the button. A
                // press on the button while its menu is open only closes the menu.
                UiEvent::RowMenu(hash, at) => {
                    if self.closed_by.take() == Some((0, at)) {
                        continue;
                    }
                    self.open_row_menu(hash, at, window, cx)
                }
            }
        }
    }

    // ---- reading -------------------------------------------------------------------------

    /// A torrent shown from elsewhere (`AppModel::reveal_row`): the search and the filters that
    /// hide its row let go.
    fn let_through(&mut self, torrents: &[Torrent], cx: &mut Context<Self>) {
        if self.model.read(cx).reveal_row.is_none() {
            return;
        }
        let hash = self.model.update(cx, |m, _| m.reveal_row.take());
        let m = self.model.read(cx);
        let scope = m.scope();
        let Some(t) = torrents
            .iter()
            .find(|t| Some(&t.info_hash) == hash.as_ref() && scope.is_none_or(|k| t.kind == k))
        else {
            return;
        };
        if !self.cat.passes(t) {
            self.cat = Cat::All;
        }
        let text = m.search.trim().to_lowercase();
        let searched = find::Query::new(&text).matches(t);
        let filtered = passes_in(scope, m.cur_filter(), t);
        let by = m.prefs.layout.tablo.table.group;
        let heading = match by {
            GroupBy::Status => state_group(t).1.to_owned(),
            by => groups::group_of(by, t, unix_now()).1,
        };
        self.folded.remove(&heading);
        self.model.update(cx, |m, cx| {
            if !searched {
                m.set_search(String::new(), cx);
            }
            if !filtered {
                m.set_filter(Filter::All, cx);
            }
        });
    }

    fn frame<'a>(
        &mut self,
        torrents: &'a [Torrent],
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Frame<'a> {
        let scope = self.model.read(cx).scope();
        if scope != self.cat_for {
            // A category or a tracker of one network would leave the other's list empty.
            self.cat_for = scope;
            self.cat = Cat::All;
        }
        self.let_through(torrents, cx);
        let m = self.model.read(cx);
        let mode = m.mode;
        let all: Vec<&Torrent> = torrents.iter().filter(|t| scope.is_none_or(|k| t.kind == k)).collect();
        let order = m.cur_order();
        let filter = m.cur_filter();
        // The rows view has no headings.
        let by = match m.view {
            ViewMode::Table => m.prefs.layout.tablo.table.groups_by(order),
            ViewMode::Rows => GroupBy::None,
        };
        let cats = categories(m);
        // Removed or renamed in Settings: the list would stay empty under a name that is gone.
        if matches!(&self.cat, Cat::Named(c) if !cats.contains(c)) {
            self.cat = Cat::All;
        }
        let mut f = Frame {
            mode,
            scope,
            air: m.air_on(),
            merged_name: m.merged().then(|| m.tab_name(TabId::All)),
            view: m.view,
            filter,
            order,
            search: m.search.clone(),
            selected: m.selected.get(mode).clone(),
            picked: m.picked.clone(),
            brush: m.brush.is_some(),
            shares: m
                .shares
                .as_ref()
                .map(|v| v.iter().map(|s| (s.info_hash.clone(), s.clone())).collect()),
            side_open: m.side_open,
            all,
            rows: Vec::new(),
            groups: Vec::new(),
            lines: Vec::new(),
            total: Group::default(),
            cats,
            queue: HashMap::new(),
            now: unix_now(),
        };

        let stamp = {
            use std::hash::{Hash as _, Hasher as _};
            let mut h = std::hash::DefaultHasher::new();
            order_key(&f.all, order.by, f.now).hash(&mut h);
            // Edits of what the rows are gathered by; the days turn with the hour.
            if by != GroupBy::None {
                (f.now / 3600, lang() as u8).hash(&mut h);
                for t in &f.all {
                    (t.state as u8).hash(&mut h);
                    groups::stamp(by, t, &mut h);
                }
            }
            h.finish()
        };
        let key = (scope, order, by, stamp);
        if self.order_for != Some(key) {
            let sorted = ordered(&f.all, scope, order);
            let (rows, at, names) = gathered(&sorted, by, order.turned, f.now);
            if self.order_for.is_some_and(|k| k.2 != by) {
                self.folded.clear();
            }
            self.order = sort::indices(&f.all, &rows);
            (self.group_at, self.group_names) = (at, names);
            self.order_for = Some(key);
        }
        f.queue = queue_numbers(&f.all).into_iter().collect();
        let text = f.search.trim().to_lowercase();
        let query = crate::views::list::find::Query::new(&text);
        let passing: Vec<(usize, &Torrent)> = self
            .order
            .iter()
            .enumerate()
            .map(|(k, &i)| (k, f.all[i]))
            .filter(|(_, t)| {
                passes_in(scope, filter, t) && self.cat.passes(t) && query.matches(t)
            })
            .collect();
        f.groups = self
            .group_names
            .iter()
            .map(|n| Group {
                label: n.clone(),
                folded: self.folded.contains(n),
                ..Group::default()
            })
            .collect();
        for (k, t) in &passing {
            f.total.add(t);
            if let Some(&g) = self.group_at.get(*k) {
                f.groups[g].add(t);
            }
        }
        // One heading over everything says nothing: the list goes without it.
        if f.groups.iter().filter(|g| g.n > 0).count() < 2 {
            f.groups.clear();
        }
        f.rows = passing
            .into_iter()
            .filter(|(k, _)| f.groups.is_empty() || !f.groups[self.group_at[*k]].folded)
            .map(|(_, t)| t)
            .collect();
        f.lines = groups::lines(&f.groups, f.rows.len());
        self.lines.clear();
        if !f.groups.is_empty() {
            self.lines.extend_from_slice(&f.lines);
        }
        let heads = (self.lines.iter().enumerate())
            .filter(|(_, l)| matches!(l, Line::Head(_)))
            .map(|(i, _)| i)
            .collect();
        let (row, low) = match f.view {
            ViewMode::Rows => (row_height(), 0.),
            ViewMode::Table => (table::row_h(scale), table::group_h(scale)),
        };
        self.steps = viewport::Steps::new(f.lines.len(), row, low, heads);
        crate::views::list::sort::update_rows(&mut self.rows, &f.rows);
        if f.rows.len() < f.all.len() {
            self.model.update(cx, |m, cx| {
                m.retain_visible(&self.rows, cx);
                f.selected = m.selected.get(mode).clone();
                f.picked = m.picked.clone();
            });
        }
        f
    }

    // ---- engine calls (`actions`, shared with the Classic table) ----------------------------

    fn toggle_pause(&self, t: &Torrent, cx: &mut Context<Self>) {
        actions::toggle_pause(&self.model, t, cx);
    }

    fn reveal(&self, t: &Torrent, cx: &mut Context<Self>) {
        actions::reveal(&self.model, t, cx);
    }

    fn move_in_queue(&self, hash: &str, pos: u32, cx: &mut Context<Self>) {
        actions::move_in_queue(&self.model, hash, pos, cx);
    }

    fn run_row(&mut self, act: RowAct, hash: &str, cx: &mut Context<Self>) {
        actions::run_row(&self.model, act, hash, cx);
    }

    // ---- selection -----------------------------------------------------------------------

    fn selected(&self, cx: &App) -> Option<String> {
        let m = self.model.read(cx);
        m.selected.get(m.mode).clone()
    }

    fn select(&self, hash: Option<String>, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.select(hash, cx));
    }

    fn set_picked(&self, hashes: Vec<String>, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.set_picked(hashes, cx));
    }

    /// A click on a row (`onClick` of List.tsx): Ctrl adds or drops it, Shift picks the stretch
    /// from the selected one; a double click opens the details.
    fn click_row(
        &mut self,
        hash: &str,
        ev: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kbd = false;
        window.focus(&self.focus, cx);
        let mods = ev.modifiers();
        self.model.update(cx, |m, cx| {
            m.pick_row(&self.rows, hash, mods.secondary(cx), mods.shift, cx);
        });
        if ev.click_count() == 2 {
            let h = hash.to_owned();
            self.model
                .update(cx, |m, cx| m.open_details(Some(h), None, cx));
        }
    }

    fn cur_index(&self, cx: &App) -> Option<usize> {
        let sel = self.selected(cx)?;
        self.rows.iter().position(|h| *h == sel)
    }

    /// ↑/↓ with or without Shift (`onKey` of List.tsx).
    fn step(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        // Every group folded: no row to go to.
        if self.rows.is_empty() {
            return;
        }
        let i = self.cur_index(cx).map_or(0, |i| {
            if down {
                (i + 1).min(self.rows.len() - 1)
            } else {
                i.saturating_sub(1)
            }
        });
        self.select_at(i, extend, cx);
    }

    fn select_at(&mut self, i: usize, extend: bool, cx: &mut Context<Self>) {
        self.kbd = true;
        if let Some(h) = self.rows.get(i) {
            self.model
                .update(cx, |m, cx| m.pick_row(&self.rows, h, false, extend, cx));
        }
    }

    /// Alt+↑/↓: on Intake, a torrent in the queue moves; anywhere else the keys just move the
    /// selection, as in List.tsx.
    /// The rows the keys remove: the picked ones, else the one the cursor is on.
    pub(crate) fn remove_rows(&mut self, cx: &mut Context<Self>) {
        let picked = self.model.read(cx).picked.clone();
        let hashes = if !picked.is_empty() {
            picked
        } else if let Some(i) = self.cur_index(cx) {
            vec![self.rows[i].clone()]
        } else {
            return;
        };
        self.model
            .update(cx, |m, cx| m.ask_remove(Some(hashes), cx));
    }

    pub(crate) fn pick_all(&mut self, cx: &mut Context<Self>) {
        self.set_picked(self.rows.clone(), cx);
    }

    pub(crate) fn invert_picked(&mut self, cx: &mut Context<Self>) {
        self.model
            .update(cx, |m, cx| m.invert_picked(&self.rows, cx));
    }

    pub(crate) fn queue_step(&mut self, up: bool, cx: &mut Context<Self>) {
        let cur = self
            .cur_index(cx)
            .and_then(|i| self.model.read(cx).torrent(&self.rows[i]).cloned());
        if let Some(t) = cur
            && t.kind == Kind::Intake
            && let Some(q) = t.queue_pos
        {
            self.kbd = true;
            if up {
                if q > 0 {
                    self.move_in_queue(&t.info_hash, q - 1, cx);
                }
            } else {
                self.move_in_queue(&t.info_hash, q + 1, cx);
            }
            return;
        }
        self.step(!up, false, cx);
    }

    // ---- the popup -------------------------------------------------------------------------

    fn popup_entries(&self, cx: &App) -> Vec<Entry> {
        let Some(p) = &self.popup else {
            return Vec::new();
        };
        let m = self.model.read(cx);
        match &p.kind {
            PopupKind::Row { hash, list, .. } => m
                .torrent(hash)
                .map(|t| match list {
                    Some(l) => menu::in_place(t, l.act),
                    None if m.details_shown(hash) => {
                        menu::with_details_shown(row_menu(t, t.kind))
                    }
                    None => row_menu(t, t.kind),
                })
                .unwrap_or_default(),
            PopupKind::Sort => sort_menu(m.scope().unwrap_or(Kind::Intake), m.cur_order().by),
            PopupKind::Columns { .. } => {
                columns_menu(&m.prefs.layout.tablo.table, |c| self.column_note(c))
            }
            PopupKind::Category => {
                let f = categories(m);
                cat_menu(&f, &self.cat, &tracker_lines(m, &self.cat))
            }
            PopupKind::Filter => {
                let all = m.list_torrents();
                let chips = chip_list(m.scope(), m.cur_filter(), &all);
                filter_menu(
                    m.scope(),
                    chips.get(self.chips_shown..).unwrap_or_default(),
                    m.cur_filter(),
                )
            }
        }
    }

    /// Whether the press of this click already closed the popup of `slot` (its mouse down
    /// fell outside the popup, on the box that opened it): then the click leaves it closed.
    fn just_closed(&mut self, slot: usize, ev: &ClickEvent) -> bool {
        let Some((s, at)) = self.closed_by.take() else {
            return false;
        };
        match ev {
            ClickEvent::Mouse(m) => s == slot && m.down.position == at,
            _ => false,
        }
    }

    fn open_popup(&mut self, kind: PopupKind, window: &mut Window, cx: &mut Context<Self>) {
        self.closed_by = None;
        // Another popup open goes out as this one comes in; the same one coming back turns
        // its exit around.
        if self
            .popup
            .as_ref()
            .is_some_and(|p| p.kind.slot() != kind.slot())
        {
            self.let_go(cx);
        }
        if self
            .popup_gone
            .as_ref()
            .is_some_and(|g| g.kind.slot() == kind.slot())
        {
            self.popup_gone = None;
        }
        self.popup = Some(Popup {
            kind,
            hi: None,
            up: false,
        });
        let entries = self.popup_entries(cx);
        let hi = entries
            .iter()
            .position(|e| matches!(e, Entry::Item(i) if i.on && !i.disabled))
            .or_else(|| entries.iter().position(|e| e.item().is_some()));
        let vh = window.viewport_size().height;
        if let Some(p) = &mut self.popup {
            p.hi = hi;
            // A row's menu near the bottom hangs above its point, as Windows' menus do.
            if let PopupKind::Row { at, .. } = &p.kind {
                p.up = anim::opens_up(at.y, menu_height(&entries), vh);
            }
        }
        window.focus(&self.menu_focus, cx);
        cx.notify();
    }

    /// The open popup goes: it leaves as it was drawn.
    fn let_go(&mut self, cx: &App) {
        let entries = self.popup_entries(cx);
        if let Some(p) = self.popup.take() {
            self.popup_gone = Some(Gone {
                kind: p.kind,
                entries,
                hi: p.hi,
                up: p.up,
            });
        }
    }

    fn close_popup(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup.is_some() {
            self.let_go(cx);
            if refocus {
                window.focus(&self.focus, cx);
            }
            cx.notify();
        }
    }

    fn popup_move(&mut self, down: bool, cx: &mut Context<Self>) {
        let entries = self.popup_entries(cx);
        let usable: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.item().is_some())
            .map(|(i, _)| i)
            .collect();
        if usable.is_empty() {
            return;
        }
        if let Some(p) = &mut self.popup {
            let at = p.hi.and_then(|h| usable.iter().position(|&i| i == h));
            let n = usable.len();
            let next = match at {
                Some(k) if down => (k + 1) % n,
                Some(k) => (k + n - 1) % n,
                None if down => 0,
                None => n - 1,
            };
            p.hi = Some(usable[next]);
            cx.notify();
        }
    }

    /// The pointer is on a line: the keys go on from there, and only that line is lit.
    fn popup_hover(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.popup
            && p.hi != Some(i)
        {
            p.hi = Some(i);
            cx.notify();
        }
    }

    /// The row menu turns into the list its line `i` opens; false when that line opens none.
    /// With the keys (`by_keys`) its first choice is lit, else the way back, where the pointer is.
    fn popup_into(&mut self, i: usize, by_keys: bool, cx: &mut Context<Self>) -> bool {
        let entries = self.popup_entries(cx);
        let Some(Pick::Row(act)) = entries.get(i).and_then(|e| e.item()).map(|x| x.pick.clone())
        else {
            return false;
        };
        let line = self.openers.borrow().get(&i).copied();
        let Some(p) = &mut self.popup else {
            return false;
        };
        let PopupKind::Row { list, at, hash } = &mut p.kind else {
            return false;
        };
        let opens = self
            .model
            .read(cx)
            .torrent(hash)
            .is_some_and(|t| menu::submenu(t, act).is_some());
        if !opens {
            return false;
        }
        *list = Some(match line {
            Some(b) => Opened {
                act,
                at: point(b.left() - POPUP_EDGE, b.top() - POPUP_EDGE),
                width: b.size.width + POPUP_EDGE * 2.,
            },
            None => Opened {
                act,
                at: *at,
                width: POPUP_W,
            },
        });
        p.hi = Some(if by_keys { 2 } else { 0 });
        p.up = false;
        cx.notify();
        true
    }

    /// From a list in the row menu's place back to the menu, on the line that opened it; false
    /// when the menu itself stands there.
    fn popup_back(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(Popup {
            kind: PopupKind::Row { list, at, .. },
            ..
        }) = &mut self.popup
        else {
            return false;
        };
        let (Some(was), at) = (list.take(), *at) else {
            return false;
        };
        let entries = self.popup_entries(cx);
        let hi = entries
            .iter()
            .position(|e| e.item().is_some_and(|x| x.pick == Pick::Row(was.act)));
        if let Some(p) = &mut self.popup {
            p.hi = hi;
            p.up = anim::opens_up(at.y, menu_height(&entries), window.viewport_size().height);
        }
        cx.notify();
        true
    }

    fn popup_pick(&mut self, i: usize, by_keys: bool, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.popup_entries(cx);
        let Some(item) = entries.get(i).and_then(|e| e.item()).cloned() else {
            return;
        };
        if item.pick == Pick::Back {
            self.popup_back(window, cx);
            return;
        }
        if self.popup_into(i, by_keys, cx) {
            return;
        }
        if let Pick::Table(act) = item.pick {
            if !act.stays() {
                self.close_popup(true, window, cx);
            }
            self.arrange_table(act, cx);
            return;
        }
        let kind = self.popup.as_ref().map(|p| p.kind.clone());
        self.close_popup(true, window, cx);
        match (item.pick, kind) {
            (Pick::Sort(k), _) => self.model.update(cx, |m, cx| m.set_sort(k, cx)),
            (Pick::Filter(fk), _) => self.model.update(cx, |m, cx| m.set_filter(fk, cx)),
            (Pick::Cat(c), _) => {
                self.cat = c;
                cx.notify();
            }
            (Pick::Row(act), Some(PopupKind::Row { hash, .. })) => self.run_row(act, &hash, cx),
            _ => {}
        }
    }

    /// A line of the columns' menu: the table behind it changes at once.
    fn arrange_table(&mut self, act: TableAct, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            let by_state = act == TableAct::Group(GroupBy::Status);
            m.edit_layout(
                |l| {
                    let t = &mut l.tablo.table;
                    match act {
                        TableAct::Column(c) => t.toggle_column(c),
                        TableAct::Group(g) => t.group = g,
                        TableAct::Totals => t.totals = !t.totals,
                        TableAct::Reset => t.reset_columns(),
                    }
                },
                cx,
            );
            // The states have their headings in their own order.
            if by_state && m.cur_order().by != SortKey::State {
                m.set_sort(SortKey::State, cx);
            }
        });
        cx.notify();
    }

    fn open_row_menu(
        &mut self,
        hash: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_popup(
            PopupKind::Row {
                hash,
                at,
                list: None,
            },
            window,
            cx,
        );
    }

    /// The open popup (`live`), or the one on its way out, which takes no keys or clicks. The
    /// keyboard's entry is lit at once: moves inside a menu never animate.
    fn render_popup(
        &self,
        entries: Vec<Entry>,
        hi: Option<usize>,
        live: bool,
        least: Pixels,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<Div> {
        self.openers.borrow_mut().clear();
        let mut card = div()
            .id(if live {
                "list-popup"
            } else {
                "list-popup-gone"
            })
            .when(live, |card| {
                card.track_focus(&self.menu_focus)
                    .key_context(MENU)
                    .on_action(cx.listener(|this, _: &MenuPrev, _, cx| this.popup_move(false, cx)))
                    .on_action(cx.listener(|this, _: &MenuNext, _, cx| this.popup_move(true, cx)))
                    .on_action(cx.listener(|this, _: &MenuPick, window, cx| {
                        if let Some(i) = this.popup.as_ref().and_then(|p| p.hi) {
                            this.popup_pick(i, true, window, cx);
                        }
                    }))
                    .on_action(cx.listener(|this, _: &MenuInto, _, cx| {
                        if let Some(i) = this.popup.as_ref().and_then(|p| p.hi) {
                            this.popup_into(i, true, cx);
                        }
                    }))
                    .on_action(cx.listener(|this, _: &MenuBack, window, cx| {
                        this.popup_back(window, cx);
                    }))
                    // Esc goes out of a list first, then out of the menu.
                    .on_action(cx.listener(|this, _: &MenuClose, window, cx| {
                        if !this.popup_back(window, cx) {
                            this.close_popup(true, window, cx)
                        }
                    }))
                    .on_mouse_down_out(cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                        this.closed_by = this.popup.as_ref().map(|p| (p.kind.slot(), ev.position));
                        let refocus = this.menu_focus.is_focused(window);
                        this.close_popup(refocus, window, cx);
                    }))
                    .occlude()
            })
            .when(live, |card| card.debug_selector(|| "row-menu".into()))
            .min_w(least)
            .flex()
            .flex_col()
            .p(px(4.))
            .bg(p.menu)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(8.))
            .shadow(p.shadow_sm())
            .text_size(theme::fs(13.))
            .font_weight(FontWeight::NORMAL);
        // The menu of the table's columns is all in sight, its groups side by side; a plain menu
        // is one column of lines.
        let wide = entries.iter().any(|e| matches!(e, Entry::Head(_)));
        let block = || div().flex().flex_col().min_w(px(160.));
        let mut blocks = [block(), block(), block(), block()];
        let mut heads = 0;
        let mut foot: Option<Div> = None;
        for (i, e) in entries.into_iter().enumerate() {
            match e {
                Entry::Sep if wide => foot = Some(div().flex().justify_between().gap(px(8.))),
                Entry::Sep => {
                    card = card.child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(p.line));
                }
                Entry::Head(name) => {
                    let head = div()
                        .px(px(6.))
                        .pt(px(if heads == HEADS_UNDER { 12. } else { 6. }))
                        .pb(px(4.))
                        .text_size(theme::fs(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_3)
                        .child(name);
                    put(&mut blocks[block_of(heads)], head);
                    heads += 1;
                }
                Entry::Item(it) => {
                    let fg = if it.danger { p.red } else { p.text };
                    let ic = if it.danger { p.red } else { p.text_2 };
                    let hover = p.raise_2;
                    let press = anim::pressed(hover, fg);
                    let disabled = it.disabled;
                    let usable = live && !disabled;
                    let back = it.pick == Pick::Back;
                    let reset = it.pick == Pick::Table(TableAct::Reset);
                    let name = match &it.pick {
                        Pick::Row(act) => format!("menu-{act:?}"),
                        Pick::Back => "menu-back".to_owned(),
                        _ => format!("list-popup-{i}"),
                    };
                    // A line that opens a list: the list comes where the line is.
                    let opener = matches!(
                        it.pick,
                        Pick::Row(RowAct::QueueMenu | RowAct::CopyMenu | RowAct::MoreMenu)
                    )
                    .then(|| {
                        let openers = self.openers.clone();
                        canvas(
                            move |b, _, _| {
                                openers.borrow_mut().insert(i, b);
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0()
                    });
                    let line = div()
                            .id(SharedString::from(format!("list-popup-{i}")))
                            .when(live, |s| s.debug_selector(move || name))
                            .relative()
                            .children(opener)
                            .when(foot.is_none(), |s| s.w_full())
                            .flex()
                            .items_center()
                            // Four groups side by side have to fit the smallest window.
                            .gap(px(if wide { 7. } else { 10. }))
                            .px(px(if wide { 6. } else { 10. }))
                            .py(px(6.))
                            .rounded(theme::r(5.))
                            .text_color(fg)
                            .when(disabled, |s| s.opacity(0.4))
                            .when(!disabled && hi == Some(i), |s| s.bg(hover))
                            .when(usable, |s| {
                                s.hover(move |s| s.bg(hover)).active(move |s| s.bg(press))
                            })
                            .child(
                                div()
                                    .w(px(16.))
                                    .flex_shrink_0()
                                    .text_color(ic)
                                    // A chosen choice's glyph is filled.
                                    .when_some(it.glyph, |s, g| {
                                        s.child(theme::icon_inherit_as(g, 16., it.on))
                                    })
                                    .when(it.on && it.glyph.is_none(), |s| {
                                        s.child(icon(glyph::CHECK, 12.).text_color(p.k))
                                    })
                                    .when(reset, |s| {
                                        s.child(theme::svg_icon_inherit("rotate-ccw", 16.))
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .whitespace_nowrap()
                                    .when(back, |s| {
                                        s.font_weight(FontWeight::SEMIBOLD).text_color(p.text_2)
                                    })
                                    .child(it.label),
                            )
                            .when_some(it.count, |s, n| {
                                s.child(
                                    div()
                                        .text_size(theme::fs(12.))
                                        // As on the chips: the errors' count in red.
                                        .text_color(
                                            if n > 0 && it.pick == Pick::Filter(Filter::Attention) {
                                                p.red
                                            } else {
                                                p.text_3
                                            },
                                        )
                                        .child(n.to_string()),
                                )
                            })
                            .when_some(it.hint, |s, h| {
                                s.child(
                                    div()
                                        .text_size(theme::fs(11.))
                                        .text_color(p.text_3)
                                        .child(crate::keys::shown(h)),
                                )
                            })
                            .when(usable, |s| {
                                s.on_mouse_move(cx.listener(move |this, _, _, cx| {
                                    this.popup_hover(i, cx)
                                }))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.popup_pick(i, false, window, cx)
                                }))
                            });
                    match &mut foot {
                        Some(foot) => put(foot, line),
                        None if wide => put(&mut blocks[block_of(heads - 1)], line),
                        None => card = card.child(line),
                    }
                }
            }
        }
        if wide {
            card = card
                .child(div().flex().items_start().gap(px(4.)).pb(px(4.)).children(blocks))
                .child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(p.line))
                .children(foot);
        }
        card
    }

    /// The popup of `slot` at its place this frame, with drop applied: the open one, or the
    /// one on its way out. `None` when it is not on screen.
    fn popup_at(
        &self,
        slot: usize,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<(gpui_kit::Stateful<Div>, PopupKind, bool)> {
        let v = self.pops[slot]?;
        if let Some(open) = self.popup.as_ref().filter(|x| x.kind.slot() == slot) {
            let (kind, hi, up) = (open.kind.clone(), open.hi, open.up);
            let card = self.render_popup(self.popup_entries(cx), hi, true, kind.least_w(), p, cx);
            return Some((anim::popped(card, v, up), kind, up));
        }
        let gone = self.popup_gone.as_ref().filter(|g| g.kind.slot() == slot)?;
        let (kind, entries, hi, up) = (gone.kind.clone(), gone.entries.clone(), gone.hi, gone.up);
        let card = self.render_popup(entries, hi, false, kind.least_w(), p, cx);
        Some((anim::popped(card, v, up), kind, up))
    }

    // ---- drawing ------------------------------------------------------------------------------

    /// The list column's width: the window less Tablo's padding and the column beside it, as
    /// `app.rs` lays them out. The header and the controls fit their parts to it.
    fn list_width(&self, window: &Window, cx: &App) -> f32 {
        let m = self.model.read(cx);
        let vw = window.viewport_size().width.as_f32();
        let tl = &m.prefs.layout.tablo;
        let side = match m.view {
            ViewMode::Rows => tl.inspector != crate::layout::InspectorDock::Hidden,
            ViewMode::Table => m.side_open,
        };
        let side_w = if side {
            tl.inspector_width(vw, crate::layout::LIST_MIN) + 12.
        } else {
            0.
        };
        vw - 24. - side_w
    }

    fn render_header(
        &mut self,
        f: &Frame,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let n_all = f.all.len();
        let title = match (&f.merged_name, f.mode) {
            (Some(name), _) => name.clone(),
            (None, Kind::Air) => L("Seeding", "Раздачи").to_owned(),
            (None, Kind::Intake) => L("Downloads", "Загрузки").to_owned(),
        };
        let total = if n_all > 0 {
            n_all.to_string()
        } else {
            String::new()
        };
        let all = &f.all;
        let mut chips = if n_all > 0 {
            chip_list(f.scope, f.filter, all)
        } else {
            Vec::new()
        };
        // «Все 4» beside «Отдают 4» divides nothing: the chips come when there are two groups.
        if chips.len() < 3 && f.filter == Filter::All {
            chips.clear();
        }
        // The chip «Все» has the number already.
        let total = if chips.is_empty() { total } else { String::new() };
        let on = chips
            .iter()
            .position(|(fk, _)| *fk == f.filter)
            .unwrap_or(0);
        // The errors stay in sight: hidden behind «More», they light a red dot on it.
        let errors = chips
            .iter()
            .position(|(fk, n)| *fk == Filter::Attention && *n > 0);
        let mode = if f.scope.is_none() {
            Kind::Intake
        } else {
            f.mode
        };
        let add_label = if mode == Kind::Air {
            L("Seed files", "Раздать файлы")
        } else {
            L("Add", "Добавить")
        };
        let create_label = L("Create .torrent", "Создать .torrent");
        let more_label = L("More", "Ещё");

        // What fits in one row (`head_fit`), from the widths of the parts as drawn below.
        let fit = {
            let tw = |window: &mut Window, s: &str, size: f32, w: FontWeight| {
                text_width(window, s, theme::fs(size), w)
            };
            let chip_w = |window: &mut Window, label: &str, n: Option<usize>| {
                22. + tw(window, label, 12., FontWeight::MEDIUM)
                    + n.map_or(0., |n| {
                        6. + tw(window, &n.to_string(), 12., FontWeight::MEDIUM)
                    })
            };
            let widths: Vec<f32> = chips
                .iter()
                .map(|&(fk, n)| chip_w(window, filter_label_in(f.scope, fk), Some(n)))
                .collect();
            let (on_fk, on_n) = chips.get(on).copied().unwrap_or((f.filter, 0));
            let w = HeadWidths {
                // A few pixels of slack for the rounding of the layout.
                list: self.list_width(window, cx) - 4.,
                title: tw(window, &title, 18., FontWeight::SEMIBOLD)
                    + 6.
                    + tw(window, &total, 13., FontWeight::NORMAL),
                chips: widths,
                on,
                errors,
                more: chip_w(window, more_label, None) + 6. + 12.,
                more_errors: chip_w(window, more_label, None) + 6. + 6. + 6. + 12.,
                more_on: chip_w(window, filter_label_in(f.scope, on_fk), Some(on_n)) + 6. + 12.,
                search: n_all > 0 || !f.search.is_empty(),
                create: (f.scope == Some(Kind::Air)).then(|| {
                    (
                        32. + 16. + 7. + 2. + tw(window, create_label, 13., FontWeight::SEMIBOLD),
                        32.,
                    )
                }),
                rest: if f.scope.is_none() && f.air { 12. + 30. } else { 0. }
                    + 12.
                    + 32.
                    + 16.
                    + 7.
                    + tw(window, add_label, 13., FontWeight::BOLD),
            };
            head_fit(&w)
        };

        let mut head = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(34.))
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(theme::font_display())
                    .text_size(theme::fs(18.))
                    .line_height(theme::fs(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(title),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .ml(px(-6.))
                    .text_size(theme::fs(13.))
                    .text_color(p.text_3)
                    .child(total),
            );
        if !chips.is_empty() {
            // One row at every width: the chips that do not fit wait behind «More».
            let k = fit.chips.min(chips.len());
            self.chips_shown = k;
            // The window grew and every chip fits again: «More» and its menu go.
            if k == chips.len()
                && matches!(
                    self.popup.as_ref().map(|x| &x.kind),
                    Some(PopupKind::Filter)
                )
            {
                self.close_popup(false, window, cx);
            }
            let mut row = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(4.))
                .ml(px(4.));
            for &(fk, n) in &chips[..k] {
                row = row.child(
                    ui::chip(
                        SharedString::from(format!("chip-{fk:?}")),
                        filter_label_in(f.scope, fk),
                        n,
                        fk == f.filter,
                        fk == Filter::Attention,
                        p,
                    )
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        this.model.update(cx, |m, cx| m.set_filter(fk, cx));
                        // A chip is a Tab stop; a click on it leaves the keys with the rows it
                        // filters, as a toolbar's buttons do.
                        if !ev.is_keyboard() {
                            window.focus(&this.focus, cx);
                        }
                    })),
                );
            }
            if k < chips.len() {
                let hidden_on = on >= k;
                // The errors behind «More» light its dot unless they are the filter it shows.
                let hidden_errors = errors.filter(|i| *i >= k && *i != on);
                let (label, n) = if hidden_on {
                    (filter_label_in(f.scope, chips[on].0), Some(chips[on].1))
                } else {
                    (more_label, None)
                };
                let open = matches!(
                    self.popup.as_ref().map(|x| &x.kind),
                    Some(PopupKind::Filter)
                );
                let card = self.popup_at(3, p, cx).map(|(card, ..)| card);
                row = row.child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .child(
                            ui::more_chip(
                                "chip-more",
                                label,
                                n,
                                hidden_on,
                                hidden_errors.is_some(),
                                p,
                            )
                            .when(!open, |d| {
                                d.tooltip(tip(if hidden_errors.is_some() {
                                    L(
                                        "More filters; some torrents have errors",
                                        "Другие фильтры; есть раздачи с ошибками",
                                    )
                                } else {
                                    L("More filters", "Другие фильтры")
                                }))
                            })
                            .on_click(cx.listener(
                                move |this, ev: &ClickEvent, window, cx| {
                                    if this.just_closed(PopupKind::Filter.slot(), ev) {
                                        return;
                                    }
                                    if matches!(
                                        this.popup.as_ref().map(|x| &x.kind),
                                        Some(PopupKind::Filter)
                                    ) {
                                        this.close_popup(true, window, cx);
                                    } else {
                                        this.open_popup(PopupKind::Filter, window, cx);
                                    }
                                },
                            )),
                        )
                        .when_some(card, |this, card| {
                            this.child(
                                div().absolute().top(px(30.)).left_0().child(
                                    deferred(
                                        anchored().snap_to_window_with_margin(px(4.)).child(card),
                                    )
                                    .with_priority(2),
                                ),
                            )
                        }),
                );
            }
            head = head.child(row);
        }
        head = head.child(div().flex_1());
        if n_all > 0 || !f.search.is_empty() {
            // The shortcut's hint leaves a narrowed box: what the box is for comes first.
            let hint = fit.search_w >= SEARCH_W - 2.;
            let keys = crate::keys::shown("Ctrl+F");
            let hint_w = 6. + 10. + text_width(window, &keys, theme::fs(10.5), FontWeight::MEDIUM);
            let room = fit.search_w - 2. - 10. - 6. - 16. - 6. - if hint { hint_w } else { 0. };
            let words = L("Find in the list", "Найти в списке");
            let whole = text_width(window, words, theme::fs(13.), FontWeight::NORMAL) <= room;
            let words = if whole { words } else { L("Find", "Найти") };
            let state = self.ensure_search(words, window, cx);
            let field = state.clone();
            let focused = state.focus_handle(cx).is_focused(window);
            let empty = state.read(cx).value().trim().is_empty();
            head = head.child(
                div()
                    .id("list-search")
                    .key_context(SEARCH)
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if !field.focus_handle(cx).is_focused(window) {
                            field.update(cx, |s, cx| s.focus(window, cx));
                        }
                        window.prevent_default();
                    })
                    .on_action(cx.listener(|this, _: &SearchEscape, window, cx| {
                        this.model
                            .update(cx, |m, cx| m.set_search(String::new(), cx));
                        window.focus(&this.focus, cx);
                    }))
                    .flex_shrink_0()
                    .w(px(fit.search_w))
                    .h(theme::ctl(30.))
                    .rounded(theme::r(6.))
                    .bg(p.raise_2)
                    .border_1()
                    .border_color(if focused {
                        p.line_2
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .pl(px(10.))
                    .pr(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(p.text_3)
                    .child(icon(glyph::SEARCH, 16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(theme::fs(13.))
                            .text_color(p.text)
                            .child(
                                Input::new(&state)
                                    .appearance(false)
                                    .bordered(false)
                                    .h(theme::ctl(26.))
                                    .px_0()
                                    .text_size(theme::fs(13.)),
                            ),
                    )
                    .when(!focused && empty && hint, |this| {
                        this.child(
                            div()
                                .flex_shrink_0()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(theme::r(4.))
                                .bg(p.raise_3)
                                .text_size(theme::fs(10.5))
                                .line_height(theme::fs(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_3)
                                .child(keys),
                        )
                    })
                    .tooltip(tip(L(
                        "Find by name (Ctrl+F)",
                        "Найти по названию (Ctrl+F)",
                    ))),
            );
        }
        // An empty list has the same ways in, larger, in its middle: the header does not
        // repeat them.
        if f.all.is_empty() {
            return head.into_any_element();
        }
        // Air only: the merged tab has its own way to seed (the round button beside Add), and
        // Ctrl+Shift+N, the palette and the menus still create a .torrent there. Short of room
        // it keeps only its icon.
        if f.scope == Some(Kind::Air) {
            let create = if fit.tight {
                let (hover_bg, press) = (p.raise_3, anim::pressed(p.raise_3, p.text));
                div()
                    .id("list-create")
                    .flex_shrink_0()
                    .size(theme::ctl(32.))
                    .rounded_full()
                    .border_1()
                    .border_color(p.line_2)
                    .bg(p.raise_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.text)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(press))
                    .child(icon(glyph::CREATE, 16.))
            } else {
                button(
                    "list-create",
                    Variant::Ghost,
                    false,
                    Some(glyph::CREATE),
                    create_label,
                    p,
                )
            };
            head = head.child(
                create
                    .tooltip(tip(L(
                        "Create a .torrent from your own folder",
                        "Создать .torrent из своей папки",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_create(true, cx))
                    })),
            );
        }
        // One list with Air on has both ways in, the seeding one as a round button beside Add,
        // so the header keeps room for its chips.
        if f.scope.is_none() && f.air {
            head = head.child(
                icon_button("list-seed", glyph::AIR, p)
                    .tooltip(tip(L(
                        "Seed your own files through the VPN",
                        "Раздать свои файлы через VPN",
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |m, cx| {
                            m.open_gate(
                                Some(Gate {
                                    kind: Kind::Air,
                                    source: None,
                                }),
                                cx,
                            )
                        })
                    })),
            );
        }
        head.child(
            button(
                "list-add",
                if mode == Kind::Air {
                    Variant::Tint
                } else {
                    Variant::Primary
                },
                false,
                Some(glyph::ADD),
                add_label,
                p,
            )
            .tooltip(tip(L("Ctrl+O", "Ctrl+O")))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.update(cx, |m, cx| {
                    m.open_gate(
                        Some(Gate {
                            kind: mode,
                            source: None,
                        }),
                        cx,
                    )
                })
            })),
        )
        .into_any_element()
    }

    fn render_controls(
        &mut self,
        f: &Frame,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // As tall as the view switch, so the bar of the picked ones that takes its place at a
        // selection is exactly as tall and nothing under it moves.
        let bar_h = controls_h();
        let bar = div().flex().items_center().gap(px(10.)).h(px(bar_h));
        // The bar of the picked ones rises in where the controls were; picked from the
        // keyboard, it is simply there.
        let picked = !f.picked.is_empty();
        let shown = motion::tween_unless(
            window,
            cx,
            "bulk-bar",
            if picked { 1. } else { 0. },
            motion::POP_IN,
            self.kbd,
        );
        if picked {
            return bar
                .child(motion::rise_by(self.render_bulk(f, p, window, cx), shown, 6.))
                .into_any_element();
        }
        let sort_open = matches!(self.popup.as_ref().map(|x| &x.kind), Some(PopupKind::Sort));
        let cat_open = matches!(
            self.popup.as_ref().map(|x| &x.kind),
            Some(PopupKind::Category)
        );
        // A column of the table that the menu has no line for, and the order turned round, say so
        // here too.
        let sort_now = if f.order.turned {
            format!("{} ↑", sort_label(f.order.by))
        } else {
            sort_label(f.order.by).to_owned()
        };
        let mut sort_labels: Vec<&str> = sorts_in(f.scope).into_iter().map(sort_label).collect();
        sort_labels.push(&sort_now);
        let sort_w = fit_width(window, &sort_labels);
        let trackers = tracker_lines(self.model.read(cx), &self.cat);
        let cat_w = (!f.cats.is_empty() || !trackers.is_empty()).then(|| {
            let mut labels: Vec<String> = vec![Cat::All.label(), Cat::None.label()];
            labels.extend(f.cats.iter().cloned());
            labels.extend(trackers.iter().map(|(t, _)| t.label()));
            let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
            fit_width(window, &refs)
        });
        let finds = f.scope != Some(Kind::Air);
        let side_label = if f.side_open {
            L("Hide summary", "Скрыть сводку")
        } else {
            L("Summary and queue", "Сводка и очередь")
        };
        let (rows_label, table_label) = (L("Rows", "Строки"), L("Table", "Таблица"));

        // What fits in one row (`ctrl_fit`): the words of the buttons go first, then the
        // selects narrow.
        let fit = {
            let tw = |window: &mut Window, s: &str, w: FontWeight| {
                text_width(window, s, theme::fs(12.), w)
            };
            let quiet = |window: &mut Window, s: &str| {
                (24. + 16. + 7. + tw(window, s, FontWeight::SEMIBOLD), 28.)
            };
            let seg =
                |window: &mut Window, s: &str| 20. + 16. + 6. + tw(window, s, FontWeight::MEDIUM);
            let mut tools = Vec::new();
            if finds {
                tools.push(quiet(window, L("Find torrents", "Найти торрент")));
                tools.push(quiet(window, "RSS"));
            }
            let seg_full = 6. + 2. + seg(window, rows_label) + seg(window, table_label);
            ctrl_fit(&CtrlWidths {
                list: self.list_width(window, cx) - 4.,
                sort: sort_w,
                cat: cat_w,
                tools,
                side: (f.view == ViewMode::Table).then(|| quiet(window, side_label)),
                seg: (seg_full, 6. + 2. + 2. * (20. + 16.)),
            })
        };

        // An empty list has nothing to sort; the bar stays for Search, RSS and the view.
        let mut bar = bar.when(!f.all.is_empty(), |bar| {
            bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .flex_shrink_0()
                    .text_color(p.text_3)
                    .child(icon(glyph::SORT, 16.))
                    .child(self.select_with_popup(
                        "list-sort",
                        &sort_now,
                        fit.sort_w,
                        sort_open,
                        PopupKind::Sort,
                        p,
                        cx,
                    )),
            )
        });
        if cat_w.is_some() && !f.all.is_empty() {
            bar = bar.child(self.select_with_popup(
                "list-cat",
                &self.cat.label(),
                fit.cat_w,
                cat_open,
                PopupKind::Category,
                p,
                cx,
            ));
        }
        bar = bar.child(div().flex_1());
        // Short of room these keep only their glyphs; the tooltips say what they are.
        let quiet = |id: &'static str, g: char, label: &'static str, word: bool| {
            if word {
                button(id, Variant::Quiet, true, Some(g), label, p)
            } else {
                quiet_icon(id, g, p)
            }
        };
        if finds {
            bar = bar
                .child(
                    quiet(
                        "list-tsearch",
                        glyph::FIND,
                        L("Find torrents", "Найти торрент"),
                        fit.words,
                    )
                    .tooltip(tip(L(
                        "Find torrents through search plugins and indexers",
                        "Найти торренты через плагины поиска и индексаторы",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_search(true, cx))
                    })),
                )
                .child(
                    quiet("list-rss", glyph::RSS, "RSS", fit.words)
                        .tooltip(tip(L(
                            "RSS feeds and auto-download rules",
                            "RSS-ленты и правила автозагрузки",
                        )))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| m.open_rss(true, cx))
                        })),
                );
        }
        if f.view == ViewMode::Table {
            bar = bar.child(
                quiet("list-side", glyph::SIDE, side_label, fit.side_word)
                    .when(!fit.side_word, |d| d.tooltip(tip(side_label)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.toggle_side(cx))
                    })),
            );
        }
        let seg = |id: &'static str, g, label, title, v: ViewMode, cx: &mut Context<Self>| {
            seg_button(
                id,
                g,
                if fit.seg_words { label } else { "" },
                f.view == v,
                p,
            )
            .tooltip(tip(title))
            .on_click(
                cx.listener(move |this, _, _, cx| this.model.update(cx, |m, cx| m.set_view(v, cx))),
            )
        };
        bar.child(
            div()
                .flex_shrink_0()
                .flex()
                .gap(px(2.))
                .p(px(3.))
                .rounded(theme::r(8.))
                .bg(p.raise_2)
                .child(seg(
                    "list-rows",
                    glyph::LIST,
                    rows_label,
                    L("Rows with details", "Строки с подробностями"),
                    ViewMode::Rows,
                    cx,
                ))
                .child(seg(
                    "list-table",
                    glyph::TABLE,
                    table_label,
                    L("Dense table with columns", "Плотная таблица со столбцами"),
                    ViewMode::Table,
                    cx,
                )),
        )
        .into_any_element()
    }

    /// A select box and, while it is open (or on its way out), its choices under it.
    #[allow(clippy::too_many_arguments)]
    fn select_with_popup(
        &self,
        id: &'static str,
        label: &str,
        width: f32,
        open: bool,
        kind: PopupKind,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let card = self.popup_at(kind.slot(), p, cx).map(|(card, ..)| card);
        div()
            .relative()
            .flex_shrink_0()
            .child(select_box(id, label, width, open, p).on_click(cx.listener(
                move |this, ev: &ClickEvent, window, cx| {
                    if this.just_closed(kind.slot(), ev) {
                        return;
                    }
                    if this.popup.as_ref().map(|x| &x.kind) == Some(&kind) {
                        this.close_popup(true, window, cx);
                    } else {
                        this.open_popup(kind.clone(), window, cx);
                    }
                },
            )))
            .when_some(card, |this, card| {
                this.child(
                    div().absolute().top(px(30.)).left_0().child(
                        deferred(anchored().snap_to_window_with_margin(px(4.)).child(card))
                            .with_priority(2),
                    ),
                )
            })
            .into_any_element()
    }

    fn render_bulk(
        &mut self,
        f: &Frame,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let picked: HashSet<_> = f.picked.iter().collect();
        let list: Vec<&Torrent> = f
            .all
            .iter()
            .copied()
            .filter(|t| picked.contains(&t.info_hash))
            .collect();
        let size: u64 = list.iter().map(|t| t.selected_bytes).sum();
        let n = list.len();
        let count_text = match lang() {
            Lang::En => format!("{n} selected"),
            Lang::Ru => format!("Выбрано {n}"),
        };
        let size_text = bytes(size);
        let (pause_l, resume_l, check_l, remove_l) = (
            L("Pause", "Пауза"),
            L("Resume", "Продолжить"),
            L("Check", "Проверить"),
            L("Remove…", "Убрать…"),
        );
        // The bar never runs past the column (Russian words in a 960 px window did): short of
        // room the three commands keep only their glyphs, then «Remove» too and the size goes.
        let level = {
            let tw = |window: &mut Window, s: &str, size: f32, w: FontWeight| {
                text_width(window, s, theme::fs(size), w)
            };
            let btn = |window: &mut Window, s: &str| {
                24. + 16. + 7. + 2. + tw(window, s, 12., FontWeight::SEMIBOLD)
            };
            let quiet = |window: &mut Window, s: &str| {
                24. + 16. + 7. + tw(window, s, 12., FontWeight::SEMIBOLD)
            };
            let fixed = 12. + 4. + 2. + 8. * 8. + 30. + 30.;
            let head = tw(window, &count_text, 13., FontWeight::SEMIBOLD);
            let size_w = tw(window, &size_text, 12., FontWeight::NORMAL);
            let words = btn(window, pause_l) + btn(window, resume_l) + btn(window, check_l);
            let remove_w = quiet(window, remove_l);
            let room = self.list_width(window, cx) - 4.;
            if fixed + head + size_w + words + remove_w <= room {
                0
            } else if fixed + head + size_w + 3. * 30. + remove_w <= room {
                1
            } else {
                2
            }
        };
        let cmd = |id: &'static str, g: char, label: &'static str| -> gpui_kit::Stateful<Div> {
            if level == 0 {
                button(id, Variant::Ghost, true, Some(g), label, p)
            } else {
                icon_button(id, g, p).tooltip(tip(label))
            }
        };
        let remove = if level < 2 {
            button(
                "bulk-remove",
                Variant::Quiet,
                true,
                Some(glyph::DELETE),
                remove_l,
                p,
            )
        } else {
            icon_button("bulk-remove", glyph::DELETE, p).tooltip(tip(remove_l))
        };
        div()
            .flex_1()
            .h(px(controls_h()))
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(4.))
            .rounded(theme::r(8.))
            .bg(ui::mix_over(p.k, p.raise, 0.16))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(theme::fs(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(count_text),
            )
            .when(level < 2, |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_size(theme::fs(12.))
                        .text_color(p.text_3)
                        .child(size_text),
                )
            })
            .child(div().flex_1())
            .child(
                cmd("bulk-pause", glyph::PAUSE, pause_l).on_click(cx.listener(|this, _, _, cx| {
                    actions::run(&this.model, RowAct::Pause, None, cx)
                })),
            )
            .child(
                cmd("bulk-resume", glyph::PLAY, resume_l).on_click(cx.listener(|this, _, _, cx| {
                    actions::run(&this.model, RowAct::Resume, None, cx)
                })),
            )
            .child(
                // As the row menu's check: "Confirm torrent recheck" asks first.
                cmd("bulk-check", glyph::RECHECK, check_l).on_click(cx.listener(|this, _, _, cx| {
                    actions::run(&this.model, RowAct::Check, None, cx)
                })),
            )
            .child(
                // An icon only: the bar has to fit a 960 px window.
                icon_button("bulk-edit", glyph::EDIT, p)
                    .tooltip(tip(L(
                        "Category, tags, limits (Alt+Enter)",
                        "Категория, метки, пределы (Alt+Enter)",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        actions::run(&this.model, RowAct::Edit, None, cx)
                    })),
            )
            .child(
                remove.on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| {
                        let picked: HashSet<_> = m.picked.iter().collect();
                        let hashes: Vec<String> = m
                            .list_torrents()
                            .into_iter()
                            .filter(|t| picked.contains(&t.info_hash))
                            .map(|t| t.info_hash.clone())
                            .collect();
                        m.ask_remove(Some(hashes), cx)
                    })
                })),
            )
            .child(
                icon_button("bulk-clear", glyph::CANCEL, p)
                    .tooltip(tip(L("Clear selection (Esc)", "Снять выделение (Esc)")))
                    .on_click(cx.listener(|this, _, _, cx| this.set_picked(Vec::new(), cx))),
            )
    }

    /// The list has nothing yet (`Empty` of List.tsx); `scope`: its network, none in the one
    /// list.
    fn render_empty(
        &self,
        scope: Option<Kind>,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mode = scope.unwrap_or(Kind::Intake);
        let picture = window.viewport_size().height.as_f32() >= hints::SHORT_WINDOW;
        let gate = move |this: &mut Self, cx: &mut Context<Self>| {
            this.model.update(cx, |m, cx| {
                m.open_gate(
                    Some(Gate {
                        kind: mode,
                        source: None,
                    }),
                    cx,
                )
            })
        };
        let (title, text) = match scope {
            // What Air is, in a line («Вид и подсказки», round 13).
            Some(Kind::Air) => (
                L("No seeds yet", "Раздач пока нет"),
                L(
                    "Seed your own files or create a .torrent. Air is seeding through a VPN adapter only.",
                    "Раздайте свои файлы или создайте .torrent. Эфир — это раздача только через адаптер VPN.",
                ),
            ),
            Some(Kind::Intake) => (
                L("No downloads yet", "Загрузок пока нет"),
                L(
                    "Drop a .torrent on the window or paste a magnet or http link (Ctrl+V). Downloads use your regular internet connection, not the VPN.",
                    "Перетащите .torrent в окно или вставьте magnet- или http-ссылку (Ctrl+V). Загрузки идут через обычный интернет, а не через VPN.",
                ),
            ),
            None => (
                L("No torrents yet", "Торрентов пока нет"),
                L(
                    "Drop a .torrent on the window or paste a magnet or http link (Ctrl+V).",
                    "Перетащите .torrent в окно или вставьте magnet- или http-ссылку (Ctrl+V).",
                ),
            ),
        };
        let buttons = match mode {
            Kind::Air => div()
                .flex()
                .gap(px(10.))
                .child(
                    button(
                        "empty-seed",
                        Variant::Tint,
                        false,
                        Some(glyph::ADD),
                        L("Seed your files", "Раздать свои файлы"),
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| gate(this, cx))),
                )
                .child(
                    button(
                        "empty-create",
                        Variant::Ghost,
                        false,
                        Some(glyph::CREATE),
                        L("Create .torrent", "Создать .torrent"),
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_create(true, cx))
                    })),
                ),
            // Nothing to download yet is when a newcomer needs the search most.
            Kind::Intake => div()
                .flex()
                .gap(px(10.))
                .child(
                    button(
                        "empty-add",
                        Variant::Primary,
                        false,
                        Some(glyph::ADD),
                        if scope.is_none() {
                            L("Add torrent", "Добавить торрент")
                        } else {
                            L("Add download", "Добавить загрузку")
                        },
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| gate(this, cx))),
                )
                .child(
                    button(
                        "empty-find",
                        Variant::Ghost,
                        false,
                        Some(glyph::FIND),
                        L("Find a torrent", "Найти торрент"),
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_search(true, cx))
                    })),
                ),
        };
        let empty = div()
            .min_h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .p(px(24.))
            .children(picture.then(|| {
                div()
                    .size(px(60.))
                    .flex_shrink_0()
                    .rounded(theme::r(16.))
                    .bg(p.k.opacity(0.08))
                    .border_1()
                    .border_color(p.k.opacity(0.22))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(44.))
                            .rounded(theme::r(11.))
                            .bg(p.k.opacity(0.16))
                            .text_color(p.k)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(
                                if mode == Kind::Air {
                                    glyph::AIR
                                } else {
                                    glyph::INTAKE
                                },
                                20.,
                            )),
                    )
            }))
            .child(
                div()
                    .font_family(theme::font_display())
                    .text_size(theme::fs(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(440.))
                    .mb(px(6.))
                    .text_center()
                    .text_size(theme::fs(13.))
                    .line_height(theme::fs(18.5))
                    .text_color(p.text_2)
                    .child(text),
            )
            .child(buttons.flex_wrap().justify_center());
        // In a low window it scrolls: it ran over the status bar.
        let empty = div()
            .id("list-empty")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .border_1()
            .border_dashed()
            .border_color(p.line_2)
            .rounded(theme::r(12.))
            .child(empty);
        // A first-run screen: it rises in once, the one place the list has an entrance.
        motion::enter_fade_slide_y(empty, "list-empty-anim", 8., motion::PAGE).into_any_element()
    }

    /// No row passes the filters (`.none` of List.tsx): it says what hides the rows and offers
    /// the way back.
    fn render_none(&self, f: &Frame, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let q = f.search.trim();
        let mut scope: Vec<String> = Vec::new();
        if f.filter != Filter::All {
            scope.push(filter_label_in(f.scope, f.filter).to_owned());
        }
        if self.cat != Cat::All {
            scope.push(self.cat.label());
        }
        let scope = scope.join(" · ");
        let text = match (q.is_empty(), scope.is_empty(), lang()) {
            (false, false, Lang::En) => format!("No matches for “{q}” in “{scope}”."),
            (false, false, Lang::Ru) => format!("В «{scope}» ничего не найдено по запросу «{q}»."),
            (false, true, Lang::En) => format!("No matches for “{q}”."),
            (false, true, Lang::Ru) => format!("По запросу «{q}» ничего не найдено."),
            (true, false, Lang::En) => format!("Nothing is in “{scope}” right now."),
            (true, false, Lang::Ru) => format!("Сейчас в «{scope}» ничего нет."),
            (true, true, _) => L("Nothing found.", "Ничего не нашлось.").to_owned(),
        };
        let hint = if q.is_empty() {
            L(
                "The filter hides the rest of the tab.",
                "Остальное на вкладке скрыто фильтром.",
            )
        } else {
            L(
                "Try part of the name or at least 6 digits of the info hash.",
                "Введите часть названия или хотя бы 6 символов хеша раздачи.",
            )
        };
        div()
            .id("list-none")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .px(px(24.))
            .py(px(28.))
            .child(
                div()
                    .size(theme::ctl(36.))
                    .mb(px(2.))
                    .rounded_full()
                    .border_1()
                    .border_color(p.line_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.text_3)
                    .child(icon(glyph::SEARCH, 16.)),
            )
            .child(
                div()
                    .max_w(px(460.))
                    .text_center()
                    .text_size(theme::fs(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(text),
            )
            .child(
                div()
                    .text_size(theme::fs(12.5))
                    .text_color(p.text_3)
                    .child(hint),
            )
            .child(
                button(
                    "list-show-all",
                    Variant::Ghost,
                    true,
                    None,
                    L("Show all", "Показать все"),
                    p,
                )
                .mt(px(6.))
                .on_click(cx.listener(|this, _, _, cx| {
                    // List.tsx clears the search and the filter; the category goes too, or
                    // "Show all" could still show nothing.
                    this.cat = Cat::All;
                    cx.notify();
                    this.model.update(cx, |m, cx| {
                        m.set_search(String::new(), cx);
                        m.set_filter(Filter::All, cx);
                    });
                })),
            )
            .into_any_element()
    }
}

/// The place of a heading of the columns' menu among its four blocks: the fourth one
/// («Метки и место») stands under the first, which is short.
fn block_of(head: usize) -> usize {
    match head {
        HEADS_UNDER => 0,
        n if n > HEADS_UNDER => n - 1,
        n => n,
    }
}

const HEADS_UNDER: usize = 3;

/// Adds a child to an element kept by reference.
fn put(to: &mut Div, child: impl IntoElement) {
    *to = std::mem::replace(to, div()).child(child);
}

/// How high a row of the rows view is, at the user's density and text size.
fn row_height() -> f32 {
    theme::row_h(theme::grow(theme::fit().tablo_row))
}

/// The categories of the open tab: those of Settings, then those only torrents have.
fn categories(m: &AppModel) -> Vec<String> {
    let mut cats: Vec<String> = m
        .snap
        .as_deref()
        .map(|s| {
            s.settings
                .categories
                .iter()
                .map(|c| c.name.clone())
                .collect()
        })
        .unwrap_or_default();
    for t in m.list_torrents() {
        if let Some(c) = &t.category
            && !cats.contains(c)
        {
            cats.push(c.clone());
        }
    }
    cats
}

/// The tracker filter's lines of the open tab (none while no torrent has a tracker).
fn tracker_lines(m: &AppModel, cat: &Cat) -> Vec<(find::TrackerFilter, usize)> {
    let all = m.list_torrents();
    if all.iter().all(|t| t.trackers.is_empty()) {
        return Vec::new();
    }
    let chosen = match cat {
        Cat::Tracker(f) => Some(f),
        _ => None,
    };
    find::tracker_groups(&all, 8, chosen)
}

/// The chips of the header in their order, each with its count: All, the chosen one, and the
/// others that have something in them.
fn chip_list(scope: Option<Kind>, current: Filter, all: &[&Torrent]) -> Vec<(Filter, usize)> {
    filters_in(scope)
        .iter()
        .map(|&fk| (fk, all.iter().filter(|t| passes_in(scope, fk, t)).count()))
        .filter(|&(fk, n)| fk == Filter::All || n > 0 || fk == current)
        .collect()
}

/// The search box of the header: wide, narrow, and the least it narrows to (it drops its hint
/// below the narrow width).
const SEARCH_W: f32 = 196.;
const SEARCH_TIGHT: f32 = 156.;
const SEARCH_MIN: f32 = 120.;

/// How wide the header's parts are, in the user's font and text size.
#[derive(Clone, Debug, Default)]
struct HeadWidths {
    list: f32,
    /// The heading with its count.
    title: f32,
    /// Each chip in its order; the chosen one, and the errors' chip if it has any.
    chips: Vec<f32>,
    on: usize,
    errors: Option<usize>,
    /// «More» alone, with the errors' count, and showing the chosen filter instead.
    more: f32,
    more_errors: f32,
    more_on: f32,
    /// Whether there is a search box; "Create .torrent" whole and as an icon.
    search: bool,
    create: Option<(f32, f32)>,
    /// Everything after those (the seed button, Add) with the gaps before them.
    rest: f32,
}

/// What the header keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HeadFit {
    /// "Create .torrent" keeps only its icon.
    tight: bool,
    /// How many chips show; the rest wait behind «More».
    chips: usize,
    search_w: f32,
}

/// The header stays one row at every width. Short of room the search box narrows and "Create
/// .torrent" keeps only its icon; then the last chips go behind «More» (which shows the chosen
/// filter when it is one of them); at the last the search box narrows to its least.
fn head_fit(w: &HeadWidths) -> HeadFit {
    let n = w.chips.len();
    let total = |f: &HeadFit| -> f32 {
        let chips = if n == 0 {
            0.
        } else {
            let k = f.chips.min(n);
            let shown = w.chips[..k].iter().sum::<f32>() + 4. * k.saturating_sub(1) as f32;
            let more = if k == n {
                0.
            } else {
                let gap = if k > 0 { 4. } else { 0. };
                gap + if w.on >= k {
                    // The chosen filter on «More», and the errors' dot beside it.
                    w.more_on
                        + if w.errors.is_some_and(|i| i >= k && i != w.on) {
                            12.
                        } else {
                            0.
                        }
                } else if w.errors.is_some_and(|i| i >= k) {
                    w.more_errors
                } else {
                    w.more
                }
            };
            12. + 4. + shown + more
        };
        let search = if w.search { 12. + f.search_w } else { 0. };
        let create = w
            .create
            .map_or(0., |(full, icon)| 12. + if f.tight { icon } else { full });
        w.title + chips + 12. + search + create + w.rest
    };
    let mut f = HeadFit {
        tight: false,
        chips: n,
        search_w: SEARCH_W,
    };
    if total(&f) <= w.list {
        return f;
    }
    f.tight = true;
    f.search_w = SEARCH_TIGHT;
    while total(&f) > w.list && f.chips > 0 {
        f.chips -= 1;
    }
    if w.search && total(&f) > w.list {
        f.search_w = (SEARCH_TIGHT - (total(&f) - w.list)).max(SEARCH_MIN);
    }
    f
}

/// The height of the controls row: the view switch's (its text line and padding). The bar of
/// the picked ones that takes its place is as tall.
fn controls_h() -> f32 {
    (theme::fs(18.).as_f32() + 12.).max(32.)
}

/// How wide the controls' parts are: the two selects as they fit their longest choice, the
/// quiet buttons whole and as a glyph (Search and RSS; the summary's), the view switch with
/// its words and without.
#[derive(Clone, Debug, Default)]
struct CtrlWidths {
    list: f32,
    sort: f32,
    cat: Option<f32>,
    tools: Vec<(f32, f32)>,
    side: Option<(f32, f32)>,
    seg: (f32, f32),
}

/// What the controls keep.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CtrlFit {
    /// Search and RSS say their words; the summary's button does; the view switch does.
    words: bool,
    side_word: bool,
    seg_words: bool,
    sort_w: f32,
    cat_w: f32,
}

/// A select narrowed past its longest choice cuts the shown one with "…", down to this.
const SELECT_MIN: f32 = 110.;

/// The controls stay one row and inside the list's card: Search and RSS keep only their
/// glyphs, then the summary's button, then the view switch; at the last the selects narrow.
fn ctrl_fit(w: &CtrlWidths) -> CtrlFit {
    let mut f = CtrlFit {
        words: true,
        side_word: true,
        seg_words: true,
        sort_w: w.sort,
        cat_w: w.cat.unwrap_or(0.),
    };
    let total = |f: &CtrlFit| -> f32 {
        let pick = |(full, icon): (f32, f32), word: bool| if word { full } else { icon };
        // The sort select has its glyph beside it.
        12. + 6.
            + f.sort_w
            + w.cat.map_or(0., |_| 10. + f.cat_w)
            + 10.
            + w.tools.iter().map(|t| 10. + pick(*t, f.words)).sum::<f32>()
            + w.side.map_or(0., |s| 10. + pick(s, f.side_word))
            + 10.
            + pick(w.seg, f.seg_words)
    };
    let steps: [fn(&mut CtrlFit); 3] = [
        |f| f.words = false,
        |f| f.side_word = false,
        |f| f.seg_words = false,
    ];
    for drop in steps {
        if total(&f) <= w.list {
            return f;
        }
        drop(&mut f);
    }
    let over = total(&f) - w.list;
    if over > 0. {
        // The category gives first, then the sort.
        let cat_least = f.cat_w.min(SELECT_MIN);
        let cut = over.min(f.cat_w - cat_least);
        f.cat_w -= cut;
        let sort_least = f.sort_w.min(SELECT_MIN);
        f.sort_w -= (over - cut).min(f.sort_w - sort_least);
    }
    f
}

/// How tall a popup of `entries` is drawn (`render_popup`): its border and padding, a 13 px
/// line between 6 px of air for each choice, 9 px for each rule.
fn menu_height(entries: &[Entry]) -> f32 {
    let line = theme::fs(13.).as_f32() * 1.618;
    let (items, rules) = entries.iter().fold((0., 0.), |(i, r), e| match e {
        Entry::Sep => (i, r + 1.),
        Entry::Head(_) | Entry::Item(_) => (i + 1., r),
    });
    2. + 8. + items * (12. + line) + rules * 9.
}

/// The width of a select that fits its longest choice, as a native one does.
fn fit_width(window: &mut Window, labels: &[&str]) -> f32 {
    let mut f = font(theme::font_text());
    f.weight = FontWeight::MEDIUM;
    let widest = labels
        .iter()
        .map(|s| {
            let run = TextRun {
                len: s.len(),
                font: f.clone(),
                color: gpui_kit::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(
                SharedString::from(s.to_string()),
                theme::fs(12.),
                &[run],
                None,
            );
            f32::from(line.width)
        })
        .fold(0.0f32, f32::max);
    // `select_box`: padding 10 + 8, the gap, the chevron (an 11 px glyph at the least), the
    // border, and a pixel of air for rounding, so the longest choice is never cut short.
    (widest + 10. + 8. + 6. + 11. + 2. + 1.).ceil()
}

impl Render for ListView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("list");
        self.answer(window, cx);
        let p = theme::colors(cx);
        let snapshot = self.model.read(cx).snap.clone();
        let torrents = snapshot.as_deref().map_or(&[][..], |s| &s.torrents);
        let f = self.frame(torrents, window.scale_factor(), cx);

        // A row menu whose torrent went away closes.
        if let Some(Popup {
            kind: PopupKind::Row { hash, .. },
            ..
        }) = &self.popup
            && !f.all.iter().any(|t| &t.info_hash == hash)
        {
            self.popup = None;
        }

        // Every popup comes and goes on its own; one that has left is forgotten.
        let open = self.popup.as_ref().map(|x| x.kind.slot());
        for (slot, id) in POP_IDS.into_iter().enumerate() {
            self.pops[slot] = anim::pop(window, cx, id, open == Some(slot));
        }
        if let Some(g) = &self.popup_gone
            && self.pops[g.kind.slot()].is_none()
        {
            self.popup_gone = None;
        }

        // Keep the selected row in sight when the selection changes. Not before the list was laid
        // out once: its height is not known yet, and the row would go to the very top.
        if f.selected != self.scrolled_to && self.scroll.bounds().size.height > px(0.) {
            if let Some(sel) = &f.selected
                && let Some(i) = f.rows.iter().position(|t| &t.info_hash == sel)
                && let Some(i) = groups::line_of(&f.lines, i)
            {
                // The first row of a group shows with its heading.
                if i > 0 && matches!(f.lines[i - 1], Line::Head(_)) {
                    self.steps.reveal(&self.scroll, i - 1);
                }
                self.steps.reveal(&self.scroll, i);
            }
            self.scrolled_to = f.selected.clone();
        }

        let header = self.render_header(&f, &p, window, cx);
        // Always: Search and RSS are wanted most when there is nothing to download yet.
        let controls = Some(self.render_controls(&f, &p, window, cx));
        // Air whose adapter was never chosen: the bar over the list says what to do.
        let adapter_bar = (f.scope != Some(Kind::Intake) && self.model.read(cx).needs_adapter())
            .then(|| {
                let model = self.model.clone();
                let pick = button(
                    "air-need-pick",
                    Variant::Primary,
                    true,
                    None,
                    hints::adapter_button(),
                    &p,
                )
                .child(icon(glyph::CHEVRON_RIGHT, 12.))
                .debug_selector(|| "air-need-pick".into())
                .on_click(move |_, _, cx| model.update(cx, |m, cx| m.pick_adapter(cx)));
                hints::adapter_bar(pick.into_any_element(), false, &p)
            });

        // Over the empty Intake: where downloads will go.
        let folder_line = (f.all.is_empty() && f.scope != Some(Kind::Air))
            .then(|| hints::download_folder(self.model.read(cx)))
            .flatten()
            .map(|folder| {
                let free = self.model.update(cx, |m, cx| m.free_space_of(&folder, cx));
                let model = self.model.clone();
                let change = button(
                    "intake-folder-change",
                    Variant::Ghost,
                    true,
                    None,
                    hints::folder_button(),
                    &p,
                )
                .debug_selector(|| "intake-folder-change".into())
                .on_click(move |_, _, cx| hints::pick_download_dir(model.clone(), cx));
                hints::folder_line(&folder, free, change.into_any_element(), false, &p)
            });
        let qb = if folder_line.is_some() {
            self.model.update(cx, |m, cx| m.qb_waiting(cx))
        } else {
            0
        };
        let qb_line = (qb > 0).then(|| {
            let model = self.model.clone();
            let go = button(
                "intake-qb-go",
                Variant::Ghost,
                true,
                None,
                hints::qb_button(),
                &p,
            )
            .debug_selector(|| "intake-qb-go".into())
            .on_click(move |_, _, cx| model.update(cx, |m, cx| m.open_qb_import(cx)));
            hints::qb_line(qb, go.into_any_element(), false, &p)
        });

        let body: AnyElement = if f.all.is_empty() {
            self.render_empty(f.scope, &p, window, cx)
        } else {
            let ring = (self.kbd || window.last_input_was_keyboard())
                && self.focus.is_focused(window);
            let picked: HashSet<&str> = f.picked.iter().map(String::as_str).collect();
            let none = f.lines.is_empty().then(|| self.render_none(&f, &p, cx));
            let content = match f.view {
                ViewMode::Rows => self.render_rows(&f, &picked, none, &p, window, cx),
                ViewMode::Table => self.render_table(&f, &picked, none, &p, window, cx),
            };
            div()
                .id("list-rows")
                .key_context(LIST)
                .track_focus(&self.focus)
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.kbd = false;
                        window.focus(&this.focus, cx);
                    }),
                )
                .on_action(cx.listener(|this, _: &SelectPrev, _, cx| this.step(false, false, cx)))
                .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(true, false, cx)))
                .on_action(cx.listener(|this, _: &ExtendPrev, _, cx| this.step(false, true, cx)))
                .on_action(cx.listener(|this, _: &ExtendNext, _, cx| this.step(true, true, cx)))
                .on_action(cx.listener(|this, _: &QueueUp, _, cx| this.queue_step(true, cx)))
                .on_action(cx.listener(|this, _: &QueueDown, _, cx| this.queue_step(false, cx)))
                .on_action(cx.listener(|this, _: &SelectFirst, _, cx| {
                    this.select_at(0, false, cx);
                }))
                .on_action(cx.listener(|this, _: &SelectLast, _, cx| {
                    this.select_at(this.rows.len().saturating_sub(1), false, cx);
                }))
                .on_action(cx.listener(|this, _: &ExtendFirst, _, cx| {
                    this.select_at(0, true, cx);
                }))
                .on_action(cx.listener(|this, _: &ExtendLast, _, cx| {
                    this.select_at(this.rows.len().saturating_sub(1), true, cx);
                }))
                .on_action(cx.listener(|this, _: &OpenRow, window, cx| {
                    // A button in a row has the focus: the key presses that.
                    if !this.focus.is_focused(window) {
                        cx.propagate();
                        return;
                    }
                    if let Some(i) = this.cur_index(cx) {
                        let h = this.rows[i].clone();
                        this.model
                            .update(cx, |m, cx| m.open_details(Some(h), None, cx));
                    }
                }))
                .on_action(cx.listener(|this, _: &ToggleRow, window, cx| {
                    // A button in a row has the focus: the key presses that.
                    if !this.focus.is_focused(window) {
                        cx.propagate();
                        return;
                    }
                    let t = this
                        .cur_index(cx)
                        .and_then(|i| this.model.read(cx).torrent(&this.rows[i]).cloned());
                    if let Some(t) = t {
                        actions::toggle_row(&this.model, &t, cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &RemoveRows, _, cx| this.remove_rows(cx)))
                .on_action(cx.listener(|this, _: &RowMenu, window, cx| {
                    let Some(i) = this.cur_index(cx) else { return };
                    let h = this.rows[i].clone();
                    let line = groups::line_of(&this.lines, i).unwrap_or(i);
                    let at = this.steps.under(&this.scroll, line);
                    this.open_row_menu(h, at, window, cx);
                }))
                .on_action(cx.listener(|this, _: &PickAll, _, cx| this.pick_all(cx)))
                .on_action(cx.listener(|this, _: &InvertPicked, _, cx| this.invert_picked(cx)))
                .on_action(cx.listener(|this, _: &ClearPicked, _, cx| {
                    if this.model.read(cx).picked.is_empty() {
                        cx.propagate();
                    } else {
                        this.set_picked(Vec::new(), cx);
                    }
                }))
                .relative()
                .child(content)
                .children(theme::list_wash(ring && self.cur_index(cx).is_none()))
                .into_any_element()
        };

        let popup = match self.popup_at(0, &p, cx) {
            Some((card, PopupKind::Row { at, list, .. }, up)) => Some(
                deferred(
                    anchored()
                        .position(list.map_or(at, |l| l.at))
                        .when(up, |a| a.anchor(gpui_kit::Anchor::BottomLeft))
                        .snap_to_window_with_margin(px(4.))
                        .child(card),
                )
                .with_priority(2),
            ),
            _ => None,
        };
        let columns = match self.popup_at(PopupKind::COLUMNS, &p, cx) {
            Some((card, PopupKind::Columns { at }, _)) => Some(
                deferred(
                    anchored()
                        .position(at)
                        .snap_to_window_with_margin(px(8.))
                        .child(card),
                )
                .with_priority(2),
            ),
            _ => None,
        };

        // `min_h_0`: under the tiles in a short window the column shrinks and the rows scroll,
        // instead of running under the status bar.
        // Cached by the window, laid out on its own: the whole box it was given, so a wide
        // header wraps its chips instead of pushing the list under the inspector.
        div()
            .w_full()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(adapter_bar)
            .children(folder_line)
            .children(qb_line)
            .child(header)
            .children(controls)
            .child(body)
            .children(popup)
            .children(columns)
    }
}
