//! «Классика»: the second look of the main window, a standard torrent client made with care
//! for those used to qBittorrent. Top to bottom: the title bar
//! with its menus (40 px), the toolbar (48), the sidebar of filters (214 wide) beside the table
//! of torrents with the details pane under it, the status bar (28).
//!
//! The pane is the details view docked under the table or beside it
//! (`DetailsView::render_docked`); this view draws its tab strip, keeps its size and lets it be
//! dragged. The arrangement is the user's (`layout::ClassicLayout`): the sidebar's width and
//! sections, the columns, where the pane docks, the toolbar's labels, the menu bar, the status
//! bar's parts. Dialogs, toasts, the palette, Settings and the other windows stay the shared
//! overlays of the root view.
//!
//! Parts: `states` (the filters of the side bar), `pops` (the menus of the bars), `pane` (docking and
//! dragging it).

mod alt;
mod anim;
pub(crate) mod arrange;
pub mod empty_pane;
mod filter_acts;
mod filters;
pub(crate) mod groups;
mod hand;
mod labels;
pub mod many;
pub mod picker;
mod pop;
mod side;
pub(crate) mod size;
mod status;
mod strip;
pub(crate) mod tally;
pub(crate) mod table;
pub(crate) mod title;
mod states;
mod pops;
mod pane;
#[cfg(target_os = "macos")]
pub use title::mac as menu_bar;
mod toolbar;
pub(crate) mod ui;

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc, time::UNIX_EPOCH};

use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::{
    Anchor, App, AppContext as _, Bounds, Context, DragMoveEvent, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, ModifiersChangedEvent,
    MouseButton, ParentElement as _, Pixels, Point, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, actions, div,
    prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    api::{Kind, SessionStats, Snapshot, Source, StateName, Torrent},
    i18n::{L, Lf, Lang, lang},
    keys,
    layout::{self, ClassicLayout, Column, PaneDock, Panel, Section},
    model::{AppModel, Gate, ToastTone},
    motion,
    prefs::Look,
    theme,
    views::{
        details::DetailsView,
        drag,
        list::{actions as row_actions, menu::RowAct, sort::{pauses, starts}},
        popout,
        stats::StatsView,
    },
};

pub use status::drive_of;
pub use strip::tab_look;
pub use ui::{cat_color, text_w_in};
pub use table::{Sort, leeches, seeds};
pub use ui::{grouped, two};
#[cfg(test)]
pub(crate) use ui::look_of;

pub use states::{Status, complete, site, unverified};
pub(in crate::views) use pops::{Pop, after_menu};
use pops::Probes;
pub(crate) use pane::pane_width;

actions!(
    bolttorrent_classic,
    [
        /// File → Add magnet link: the one on the clipboard, else the add dialog
        AddMagnet,
        /// Edit → Start / Pause / Remove: the picked rows, or the selected one
        StartSelected,
        PauseSelected,
        RemoveSelected,
        /// Edit → Select all
        SelectAll,
        /// Edit → Invert selection (Ctrl+Shift+A)
        InvertSelection,
        /// Edit → Up / Down in the queue
        QueueUpSelected,
        QueueDownSelected,
        /// View → Details pane
        TogglePane,
        /// Ctrl+Shift+J: the details pane under the table or beside it
        SwapPaneDock,
        /// View → Sidebar (Ctrl+B)
        ToggleSide,
        /// Tools → Seeding through a VPN: where it is turned on
        AirSettings,
        /// View → Look
        LookTablo,
        LookClassic,
        /// View → Both networks: the merged list shows Intake and Air (the sidebar's «Все»)
        ShowBothNets,
        /// File → Quit
        Quit,
        /// Help → About
        About,
        /// Help → Keyboard shortcuts
        /// View → Reset the filters: the sidebar's and the search
        ResetFilters,
        /// Torrent → More: what the row menu's «Ещё» and the palette have for it too
        DownloadRest,
        MarkComplete,
        CheckFirst,
        SearchDht,
        /// F10: the keys go to the menu bar, as with Alt
        MenuBar,
        /// Shift+Del: remove the picked torrents, their files ticked in the question
        RemoveWithFiles,
        /// Page Up / Page Down in the table, with Shift too
        PagePrev,
        PageNext,
        ExtendPagePrev,
        ExtendPageNext,
    ]
);

/// The key context of the whole layout: the menus dispatch their actions from it.
const ROOT: &str = "ClassicRoot";
/// The table's contexts: the list keys of Tablo (`views::list::bind_keys`) apply in it, and those
/// of its own.
const TABLE_KEYS: &str = "TorrentList ClassicTable";
const TABLE: &str = "ClassicTable";

pub fn title_h() -> f32 {
    theme::fit().classic_title
}
pub fn tool_h() -> f32 {
    theme::fit().tool
}
pub fn status_h() -> f32 {
    theme::fit().status
}
/// The bar that holds a Mac's window buttons: Classic's own title bar, or on a Mac, which has
/// none, the toolbar.
pub fn bar_h() -> f32 {
    if title_h() > 0. { title_h() } else { tool_h() }
}
/// The pane's tab strip; a folded pane keeps only it.
pub const STRIP_H: f32 = 38.;
/// The table keeps at least this much beside a pane docked on the right.
const TABLE_MIN: f32 = 420.;

/// Hints in the menus for the keys the table already has.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        keys::bind("delete", RemoveSelected, Some(ROOT)),
        // A big keyboard of a Mac has ⌦ too.
        #[cfg(target_os = "macos")]
        gpui_kit::KeyBinding::new("delete", RemoveSelected, Some(ROOT)),
        // In the table alone: in a box of text it is the old key for Cut.
        keys::bind("shift-delete", RemoveWithFiles, Some(TABLE)),
        #[cfg(not(target_os = "macos"))]
        keys::bind("f10", MenuBar, Some(ROOT)),
        keys::bind("pageup", PagePrev, Some(TABLE)),
        keys::bind("pagedown", PageNext, Some(TABLE)),
        keys::bind("shift-pageup", ExtendPagePrev, Some(TABLE)),
        keys::bind("shift-pagedown", ExtendPageNext, Some(TABLE)),
        keys::bind("ctrl-a", SelectAll, Some(ROOT)),
        keys::bind("ctrl-shift-a", InvertSelection, Some(ROOT)),
        keys::bind("alt-up", QueueUpSelected, Some(ROOT)),
        keys::bind("alt-down", QueueDownSelected, Some(ROOT)),
        keys::bind("ctrl-j", TogglePane, Some(ROOT)),
        keys::bind("ctrl-shift-j", SwapPaneDock, Some(ROOT)),
        keys::bind("ctrl-b", ToggleSide, Some(ROOT)),
    ]);
}

/// Whether a torrent can go up and down the download queue: not past its first and last places.
pub(crate) fn queue_room(m: &AppModel, t: Option<&Torrent>) -> (bool, bool) {
    let Some(q) = t
        .filter(|t| t.kind == Kind::Intake && !t.finished)
        .and_then(|t| t.queue_pos)
    else {
        return (false, false);
    };
    let last = m
        .torrents_of(Kind::Intake)
        .into_iter()
        .filter(|t| !t.finished)
        .filter_map(|t| t.queue_pos)
        .max()
        .unwrap_or(q);
    (q > 0, q < last)
}

/// Help → About, as a toast.
pub(crate) fn about(m: &mut AppModel, cx: &mut Context<AppModel>) {
    let name = m.adapter_name().unwrap_or_else(|| "VPN".to_owned());
    let more = if m.air_on() {
        Lf!(" · Air seeds only through {name}", " · Эфир раздаёт только через {name}")
    } else {
        String::new()
    };
    let text = format!("BoltTorrent {}{more}", bolttorrent_services::update::VERSION);
    let news = m.whats_new_action();
    m.toast(text, ToastTone::Info, None, news, cx);
}

/// The narrowest a Classic toast gets: a sidebar made narrower than this lets it reach out.
pub(crate) const TOAST_MIN_W: f32 = 190.;

/// Where Classic's toasts stand (round 13, «слева внизу»): at the bottom left, over the filter
/// sidebar and inside it, just above the status bar (no wider than Tablo's). The sidebar's lower
/// part is the window's quietest place; at the right they covered the table's seeds, peers and
/// speeds. With the sidebar hidden they keep the corner, clear of the details pane (above it
/// when it is under the table), at full width.
pub(crate) fn toast_room(
    l: &ClassicLayout,
    folded: bool,
    detached: bool,
    stats: bool,
    vh: f32,
) -> crate::views::toasts::Spot {
    use crate::views::toasts::{Spot, TOAST_W};
    let low = status_h() + 12.;
    if l.side {
        let w = (ClassicView::side_w(l) - 16.).clamp(TOAST_MIN_W, TOAST_W);
        return Spot::left(8., low, w);
    }
    let bottom = match l.pane {
        _ if detached || stats => low,
        PaneDock::Bottom if folded => low + STRIP_H,
        PaneDock::Bottom => {
            let main_h = vh - title_h() - tool_h() - status_h();
            low + l.pane_h.min(ClassicView::pane_max(main_h))
        }
        _ => low,
    };
    Spot::left(12., bottom, TOAST_W)
}

/// The pane's edge being dragged: its top under the table, its left beside it.
#[derive(Clone, Copy)]
struct PaneDrag;

/// The sidebar's right edge being dragged.
#[derive(Clone, Copy)]
struct SideDrag;

/// What one frame of the layout reads from the model.
pub(crate) struct Frame<'a> {
    pub mode: Kind,
    /// The network the rows are limited to; none when the merged list shows both.
    pub scope: Option<Kind>,
    pub ready: bool,
    pub stats_open: bool,
    /// How many torrents the list has without any filter.
    pub whole: usize,
    /// The open network's torrents, in the engine's order.
    pub all: Vec<&'a Torrent>,
    /// What passes the filters, in the table's order.
    pub rows: Vec<&'a Torrent>,
    /// The headings the rows are gathered under, if they are, and what the table draws.
    pub groups: Vec<groups::Group>,
    pub lines: Vec<groups::Line>,
    /// The size of all that passes, folded groups too.
    pub bytes: u64,
    pub selected: Option<String>,
    pub picked: Vec<String>,
    pub search: String,
}

impl Frame<'_> {
    /// How many torrents pass the filters, those of folded groups too.
    pub fn shown(&self) -> usize {
        if self.groups.is_empty() {
            self.rows.len()
        } else {
            self.groups.iter().map(|g| g.n).sum()
        }
    }
}

pub struct ClassicView {
    model: Entity<AppModel>,
    details: Entity<DetailsView>,
    stats: Entity<StatsView>,
    /// The whole layout: the menus send their actions from here.
    focus: FocusHandle,
    /// The table: the list keys work while it has the focus.
    table_focus: FocusHandle,
    /// The filter box of the toolbar, made on the first draw (an input needs the window).
    search: Option<Entity<InputState>>,
    search_lang: Option<Lang>,
    subs: Vec<Subscription>,
    scroll: ScrollHandle,
    side_scroll: ScrollHandle,
    /// The sidebar's filters within the open network.
    status: Status,
    /// The empty string: torrents without a category, without tags.
    category: Option<String>,
    tag: Option<String>,
    folder: Option<String>,
    tracker: Option<crate::views::list::find::TrackerFilter>,
    /// The merged list's network filter (the sidebar's «Сеть» items); none: both.
    net: Option<Kind>,
    filters_for: Option<Kind>,
    sort: Sort,
    /// The steady order of the table, its "#" numbers, and what they were worked out for.
    order: Vec<usize>,
    numbers: HashMap<String, usize>,
    order_for: Option<crate::views::list::calm::For<hand::Asked>>,
    /// The hand over the rows.
    hand: hand::Hand,
    /// The group of each torrent of `order`, and the groups' names; empty without groups.
    group_at: Vec<usize>,
    group_names: Vec<String>,
    /// What the table drew last, headings and rows, while it has headings.
    lines: Vec<groups::Line>,
    folded_groups: std::collections::HashSet<String>,
    grouped_by: layout::GroupBy,
    /// The table's sideways scroll, while its columns do not step aside (`ClassicLayout::wide`).
    wide_scroll: ScrollHandle,
    /// The window has room for the speed graph of the sidebar, and how much higher than usual
    /// it may be.
    tall: bool,
    speed_spare: f32,
    /// The point of that graph under the pointer.
    speed_at: Option<usize>,
    /// The sidebar's trackers with their counts, kept for a snapshot: taking every tracker's
    /// host apart at each move of the pointer is dear with thousands of torrents.
    sites: RefCell<Option<side::Sites>>,
    /// The other numbers of the sidebar, and the rows that pass: once a snapshot (`tally`).
    tally: RefCell<Option<Rc<tally::Tally>>>,
    kept: Option<tally::Rows>,
    mend: tally::Mend,
    /// What the longest word of the Status column wants, in the design's px.
    status_need: f32,
    /// The sidebar lists every tracker, every folder (`side::cut`).
    all_sites: bool,
    all_folders: bool,
    /// A name being typed in the sidebar: a new category or tag, or another name for one.
    naming: Option<labels::Naming>,
    /// The rows of the last frame, in order: the keys move through them.
    rows: Vec<String>,
    hovered: Option<String>,
    /// The keyboard moved last.
    kbd: bool,
    scrolled_to: Option<String>,
    /// The row menu, or a menu of the header, the sidebar, the status bar or the speed limits:
    /// one at a time, at the pointer or under its button.
    row_menu: Option<pop::Shown>,
    /// The open menu of the menu bar (its `tag` says which).
    bar: Option<pop::Shown>,
    probes: Probes,
    /// The pill of a newer version (`views::update::button`).
    update: crate::views::update::button::Pill,
    session: Option<SessionStats>,
    /// The folder new downloads go to and the free bytes of its disk.
    free: Option<(String, u64)>,
    /// «Освободить место» is open: once it closes the disk is asked again.
    freeing: bool,
    focus_taken: bool,
    /// A dialog was open last frame (`AppModel::modal_open`), and until when the table takes
    /// back a focus the closed dialog left outside the layout.
    modal_was: bool,
    reclaim_until: Option<std::time::Instant>,
    /// Where a dragged column or section would land: before (false) or after this one.
    col_drop: Option<(Column, bool)>,
    /// The column whose header is being dragged.
    col_moving: Option<Column>,
    section_drop: Option<(Section, bool)>,
    /// A column's edge being dragged.
    resizing: Option<table::Resize>,
    /// The table's width this frame, and its height with its header and what stands over it.
    table_w: f32,
    table_h: f32,
    /// The place of a unit after a size and after a speed (`amount`), this frame.
    units: (f32, f32),
    /// The menu bar is shown by Alt while the layout hides it.
    menu_peek: bool,
    /// Alt on its way down and up; the bar while the keys walk along it.
    alt: alt::AltTap,
    walk: Option<alt::Walk>,
    bar_focus: FocusHandle,
    /// The name being typed in the table.
    typed: crate::views::jump::Typed,
    /// How the pane and the sidebar showed last frame, and how many times that changed: their
    /// content fades in after a change (not when the window opens).
    pane_as: Option<(PaneDock, bool)>,
    pane_turn: usize,
    side_as: Option<bool>,
    side_turn: usize,
    _polls: Vec<Task<()>>,
}

fn unix_now() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl ClassicView {
    pub fn new(
        model: Entity<AppModel>,
        details: Entity<DetailsView>,
        stats: Entity<StatsView>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&model, |this: &mut Self, model, cx| {
            let open = model.read(cx).space_open;
            if std::mem::replace(&mut this.freeing, open) && !open {
                this._polls[1] = status::poll_free(&model, cx);
            }
            cx.notify();
        })
        .detach();
        let mode = model.read(cx).mode;
        // The second one is started anew above.
        let polls = vec![
            status::poll_session(&model, cx),
            status::poll_free(&model, cx),
        ];
        Self {
            model,
            details,
            stats,
            focus: cx.focus_handle(),
            table_focus: cx.focus_handle().tab_stop(true).tab_index(0),
            search: None,
            search_lang: None,
            subs: Vec::new(),
            scroll: ScrollHandle::new(),
            side_scroll: ScrollHandle::new(),
            status: Status::All,
            category: None,
            tag: None,
            folder: None,
            tracker: None,
            net: None,
            filters_for: Some(mode),
            sort: Sort::default(),
            group_at: Vec::new(),
            group_names: Vec::new(),
            lines: Vec::new(),
            folded_groups: Default::default(),
            grouped_by: layout::GroupBy::None,
            wide_scroll: ScrollHandle::new(),
            all_sites: false,
            all_folders: false,
            naming: None,
            tall: true,
            speed_spare: 0.,
            speed_at: None,
            sites: RefCell::new(None),
            tally: RefCell::new(None),
            kept: None,
            mend: tally::Mend::default(),
            status_need: 0.,
            order: Vec::new(),
            numbers: HashMap::new(),
            order_for: None,
            hand: hand::Hand::default(),
            rows: Vec::new(),
            hovered: None,
            kbd: false,
            scrolled_to: None,
            row_menu: None,
            bar: None,
            probes: Probes::default(),
            update: Default::default(),
            session: None,
            free: None,
            freeing: false,
            focus_taken: false,
            modal_was: false,
            reclaim_until: None,
            col_drop: None,
            col_moving: None,
            section_drop: None,
            resizing: None,
            table_w: 0.,
            table_h: 0.,
            units: (0., 0.),
            menu_peek: false,
            alt: Default::default(),
            walk: None,
            bar_focus: cx.focus_handle(),
            typed: Default::default(),
            pane_as: None,
            pane_turn: 0,
            side_as: None,
            side_turn: 0,
            _polls: polls,
        }
    }

    // ---- the arrangement ---------------------------------------------------------------------

    pub(super) fn layout(&self, cx: &App) -> ClassicLayout {
        self.model.read(cx).prefs.layout.classic.clone()
    }

    /// Changes the arrangement (saved shortly after).
    pub(super) fn edit_layout(
        &self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut ClassicLayout),
    ) {
        self.model
            .update(cx, |m, cx| m.edit_layout(|l| edit(&mut l.classic), cx));
    }

    /// Alt alone goes to the menu bar, or away from it again (`alt`).
    fn modifiers(&mut self, ev: &ModifiersChangedEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.alt.change(ev.modifiers) {
            self.toggle_walk(window, cx);
        }
    }

    /// The sidebar's width as drawn: the user's, grown with the user's text size so its names
    /// keep their room; 0 when it is hidden.
    pub(super) fn side_w(l: &ClassicLayout) -> f32 {
        if l.side {
            (l.side_w * ui::text_scale()).round()
        } else {
            0.
        }
    }

    /// The width of the side bar as drawn (0 when it is hidden), with its border.
    fn side_room(l: &ClassicLayout) -> f32 {
        if l.side { Self::side_w(l) + 1. } else { 0. }
    }

    fn drag_side(&mut self, ev: &DragMoveEvent<SideDrag>, cx: &mut Context<Self>) {
        let w = (ev.event.position.x - ev.bounds.left()).as_f32() / ui::text_scale();
        let w = w.clamp(layout::SIDE_MIN, layout::SIDE_MAX);
        if (self.layout(cx).side_w - w).abs() > 0.5 {
            self.edit_layout(cx, |l| l.side_w = w);
        }
    }

    // ---- reading -----------------------------------------------------------------------------

    /// A torrent shown from elsewhere (`AppModel::reveal_row`): the search and the sidebar's
    /// filters that hide its row let go.
    fn let_through(&mut self, torrents: &[Torrent], cx: &mut Context<Self>) {
        if self.model.read(cx).reveal_row.is_none() {
            return;
        }
        let hash = self.model.update(cx, |m, _| m.reveal_row.take());
        let m = self.model.read(cx);
        let Some(t) = torrents
            .iter()
            .find(|t| Some(&t.info_hash) == hash.as_ref() && (m.merged() || t.kind == m.mode))
        else {
            return;
        };
        let text = m.search.trim().to_lowercase();
        let searched = crate::views::list::find::Query::new(&text).matches(t);
        if self.net.is_some_and(|k| k != t.kind) {
            self.net = None;
        }
        if !self.passes(t) {
            self.clear_filters();
        }
        let by = m.prefs.layout.classic.group;
        self.folded_groups
            .remove(&groups::group_of(by, t, unix_now()).1);
        if !searched {
            self.model.update(cx, |m, cx| m.set_search(String::new(), cx));
        }
    }

    /// The sidebar's filters let go; the search box is the model's.
    fn clear_filters(&mut self) {
        self.status = Status::All;
        self.category = None;
        self.tag = None;
        self.folder = None;
        self.tracker = None;
    }

    fn frame<'a>(&mut self, snap: Option<&'a Arc<Snapshot>>, cx: &mut Context<Self>) -> Frame<'a> {
        let torrents: &'a [Torrent] = snap.map_or(&[], |s| &s.torrents);
        self.let_through(torrents, cx);
        let m = self.model.read(cx);
        let by = m.prefs.layout.classic.group;
        self.sort = Sort::of(&m.prefs.layout.classic);
        if self.grouped_by != by {
            self.grouped_by = by;
            self.folded_groups.clear();
        }
        let mode = m.mode;
        if !m.merged() {
            self.net = None;
        }
        // The network the rows show: the open one, or in the merged list the one picked in
        // the sidebar (none: both).
        let scope = if m.merged() { self.net } else { Some(mode) };
        if scope != self.filters_for {
            // Categories and trackers belong to a network; the status filter carries over.
            self.filters_for = scope;
            self.category = None;
            self.tag = None;
            self.folder = None;
            self.tracker = None;
        }
        let all: Vec<&Torrent> = torrents.iter().filter(|t| scope.is_none_or(|k| t.kind == k)).collect();
        // Removed or renamed in Settings: the table would stay empty with no line picked.
        if let Some(c) = self.category.as_ref().filter(|c| !c.is_empty())
            && !all.iter().any(|t| t.category.as_ref() == Some(c))
            && !(m.snap.iter()).any(|s| s.settings.categories.iter().any(|x| x.name == *c))
        {
            self.category = None;
        }
        if let Some(x) = self.tag.as_ref().filter(|x| !x.is_empty())
            && !all.iter().any(|t| t.tags.contains(x))
        {
            self.tag = None;
        }
        if let Some(x) = &self.folder
            && !all.iter().any(|t| groups::place(t) == *x)
        {
            self.folder = None;
        }
        let mut f = Frame {
            mode,
            scope,
            ready: m.snap.is_some(),
            stats_open: m.stats_open,
            whole: if m.merged() { torrents.len() } else { all.len() },
            rows: Vec::new(),
            groups: Vec::new(),
            lines: Vec::new(),
            bytes: 0,
            selected: m.selected.get(mode).clone(),
            picked: m.picked.clone(),
            search: m.search.clone(),
            all,
        };
        // Worked out once for a snapshot and what is asked of it, not for every frame.
        let key = snap.map(|s| tally::RowsKey {
            snap: s.clone(),
            scope,
            sort: self.sort,
            by,
            lang: lang(),
            parts: self.filter_parts(&f.search),
            folded: self.folded_groups.clone(),
        });
        let held = self.rows_held(cx);
        let settles = self.settles(held);
        let kept = self.kept.take().filter(|k| !settles && Some(&k.key) == key.as_ref());
        let kept = match (kept, key) {
            (Some(k), _) => Some(k),
            (None, Some(key)) => {
                self.reorder(&f, held, unix_now(), cx);
                let stay = self.staying(held, scope, &key.parts);
                let k = self.pass(&f, key, &stay);
                let rows: Vec<&Torrent> = k.at.iter().map(|&i| f.all[i]).collect();
                self.pass_on(&mut f, &rows, cx);
                crate::views::list::sort::update_rows(&mut self.rows, &rows);
                Some(k)
            }
            (None, None) => {
                self.rows.clear();
                None
            }
        };
        if let Some(k) = &kept {
            f.rows = k.at.iter().map(|&i| f.all[i]).collect();
            f.groups = k.groups.clone();
            f.bytes = k.bytes;
        }
        self.kept = kept;
        f.lines = groups::lines(&f.groups, f.rows.len());
        self.lines.clear();
        if !f.groups.is_empty() {
            self.lines.extend_from_slice(&f.lines);
        }
        if f.rows.len() < f.all.len() || self.net.is_some() {
            self.model.update(cx, |m, cx| {
                m.retain_visible(&self.rows, cx);
                f.selected = m.selected.get(mode).clone();
                f.picked = m.picked.clone();
            });
        }
        self.note_frame(&f);
        f
    }

    /// The torrents of `f` that pass the filters, and those that `stay` for the hand over them, in
    /// the table's order (`reorder`).
    fn pass(&self, f: &Frame, key: tally::RowsKey, stay: &[String]) -> tally::Rows {
        #[cfg(test)]
        tally::COUNTED.set(tally::COUNTED.get() + 1);
        let text = f.search.trim().to_lowercase();
        let query = crate::views::list::find::Query::new(&text);
        let stay: std::collections::HashSet<&str> = stay.iter().map(String::as_str).collect();
        let mut groups: Vec<groups::Group> = self
            .group_names
            .iter()
            .map(|n| groups::Group {
                label: n.clone(),
                folded: self.folded_groups.contains(n),
                ..Default::default()
            })
            .collect();
        let (mut at, mut bytes) = (Vec::new(), 0);
        for (k, &i) in self.order.iter().enumerate() {
            let t = f.all[i];
            if !stay.contains(t.info_hash.as_str()) && (!self.passes(t) || !query.matches(t)) {
                continue;
            }
            bytes += t.selected_bytes;
            if let Some(&g) = self.group_at.get(k) {
                groups[g].add(t);
                if groups[g].folded {
                    continue;
                }
            }
            at.push(i);
        }
        tally::Rows { key, at, groups, bytes }
    }

    /// The sidebar's filters (the search box is applied with them).
    fn passes(&self, t: &Torrent) -> bool {
        self.status.passes(t)
            && self
                .category
                .as_ref()
                .is_none_or(|c| t.category.as_deref().unwrap_or_default() == c)
            && self.tag.as_ref().is_none_or(|x| {
                if x.is_empty() {
                    t.tags.is_empty()
                } else {
                    t.tags.contains(x)
                }
            })
            && self.folder.as_ref().is_none_or(|x| groups::place(t) == *x)
            && self
                .tracker
                .as_ref()
                .is_none_or(|f| f.passes(t))
    }

    /// The torrents an action of the toolbar or the menus works on: the picked rows, else the
    /// selected one; only rows the table shows (a filter of the sidebar, the network of the
    /// merged list or the search may hide a picked or selected one).
    fn targets(&self, cx: &App) -> Vec<Torrent> {
        let m = self.model.read(cx);
        if m.stats_open {
            return Vec::new();
        }
        if m.picked.is_empty() {
            // One row, the usual case: no set of every row for it.
            let Some(sel) = m.selected.get(m.mode).as_ref() else {
                return Vec::new();
            };
            if !self.rows.contains(sel) {
                return Vec::new();
            }
            return m.torrent(sel).cloned().into_iter().collect();
        }
        let picked: std::collections::HashSet<_> = m.picked.iter().collect();
        let visible: std::collections::HashSet<_> =
            self.rows.iter().filter(|h| picked.contains(h)).collect();
        m.list_torrents()
            .into_iter()
            .filter(|t| visible.contains(&t.info_hash))
            .cloned()
            .collect()
    }

    /// The selected torrent, for the queue buttons (when the table shows it).
    fn cursor(&self, cx: &App) -> Option<Torrent> {
        let m = self.model.read(cx);
        if m.stats_open {
            return None;
        }
        let sel = m.selected.get(m.mode).clone()?;
        m.torrent(&sel)
            .filter(|t| (m.merged() || t.kind == m.mode) && self.rows.contains(&t.info_hash))
            .cloned()
    }

    /// What Start, Pause and Remove of the toolbar and the menu bar would change: some target
    /// to start, some to pause, any target at all.
    fn can_act(&self, cx: &App) -> (bool, bool, bool) {
        let targets = self.targets(cx);
        (
            targets.iter().any(starts),
            targets.iter().any(pauses),
            !targets.is_empty(),
        )
    }

    /// Whether the selected torrent can go up and down the download queue: not past its
    /// first and last places.
    fn queue_room(&self, cx: &App) -> (bool, bool) {
        queue_room(self.model.read(cx), self.cursor(cx).as_ref())
    }

    // ---- what the toolbar and the menus do ---------------------------------------------------

    fn start_selected(&mut self, cx: &mut Context<Self>) {
        self.set_paused_selected(false, cx);
    }

    fn pause_selected(&mut self, cx: &mut Context<Self>) {
        self.set_paused_selected(true, cx);
    }

    fn set_paused_selected(&mut self, paused: bool, cx: &mut Context<Self>) {
        let targets = self.targets(cx).into_iter().filter(|t| if paused { pauses(t) } else { starts(t) });
        let hashes = targets.map(|t| t.info_hash.clone()).collect();
        row_actions::set_paused(&self.model, hashes, paused, cx);
    }

    fn remove_selected(&mut self, cx: &mut Context<Self>) {
        let hashes: Vec<String> = self.targets(cx).into_iter().map(|t| t.info_hash.clone()).collect();
        if !hashes.is_empty() {
            self.model
                .update(cx, |m, cx| m.ask_remove(Some(hashes), cx));
        }
    }

    /// Shift+Del, as in qBittorrent: the same question with the files ticked, asked also where
    /// removing asks nothing.
    fn remove_with_files(&mut self, cx: &mut Context<Self>) {
        let hashes: Vec<String> = self.targets(cx).into_iter().map(|t| t.info_hash.clone()).collect();
        if !hashes.is_empty() {
            self.model
                .update(cx, |m, cx| m.ask_delete(hashes, cx));
        }
    }

    fn add_magnet(&mut self, cx: &mut Context<Self>) {
        let clip = cx
            .read_from_clipboard()
            .and_then(|c| c.text())
            .and_then(|t| crate::model::source_of(&t))
            .filter(|s| matches!(s, Source::Magnet(_)));
        self.model.update(cx, |m, cx| match clip {
            Some(s) => m.receive(vec![s], cx),
            None => {
                let gate = Gate {
                    kind: m.mode,
                    source: None,
                };
                m.open_gate(Some(gate), cx)
            }
        });
    }

    fn about(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, about);
    }
}

impl Render for ClassicView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("classic");
        let p = theme::colors(cx);
        let snapshot = self.model.read(cx).snap.clone();
        let f = self.frame(snapshot.as_ref(), cx);

        // A press somewhere else took the keys from the menu bar.
        if self.walk.is_some() && !self.bar_focus.is_focused(window) {
            self.walk = None;
            cx.notify();
        }
        // A row menu whose torrent went away closes, and gives the keys back.
        let row_gone = |h: &String| !f.all.iter().any(|t| t.info_hash == *h);
        if (self.row_menu.as_ref()).is_some_and(|m| m.is_open() && m.row.as_ref().is_some_and(row_gone)) {
            self.close_row_menu(window, cx);
        }
        if f.ready && !f.stats_open && !self.focus_taken {
            self.focus_taken = true;
            window.focus(&self.table_focus, cx);
        }
        // The keys belong to the table whenever nothing else here asked for them: the
        // layout's root holds the focus only for a moment (a menu of the bar runs its command
        // from it), and a dialog gives the focus back to it, to nothing, or to the window's
        // root when it closes (its own give-back runs at the end of the frame, so for a moment
        // after a dialog the focus is taken from outside the layout too). Without this the
        // arrows, Space, Enter and Del did nothing until the table was clicked. A field here
        // that has the focus keeps it.
        let modal = self.model.read(cx).modal_open();
        if self.modal_was && !modal {
            self.reclaim_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
        }
        self.modal_was = modal;
        let reclaim = self
            .reclaim_until
            .is_some_and(|t| std::time::Instant::now() < t);
        if !reclaim {
            self.reclaim_until = None;
        }
        let menu_open = [self.bar.as_ref(), self.row_menu.as_ref()]
            .into_iter()
            .flatten()
            .any(|m| m.is_open());
        if f.ready && !f.stats_open && !modal && !menu_open {
            let stray = match window.focused(cx) {
                None => true,
                Some(_) if self.focus.is_focused(window) => true,
                Some(_) => reclaim && !self.focus.contains_focused(window, cx),
            };
            if stray {
                window.focus(&self.table_focus, cx);
            }
        }

        // Drops that ended outside their targets leave nothing behind. A column's resize is
        // kept: it is noted on the press, before the drag begins, and a frame drawn in
        // between (the engine's snapshot comes twice a second) must not forget it, or the
        // drag that follows would resize nothing. The next press on an edge replaces it.
        if !cx.has_active_drag() {
            self.col_drop = None;
            self.col_moving = None;
            self.section_drop = None;
        }
        let l = self.layout(cx);
        // A menu bar put away takes its open menu with it.
        if self.bar.is_some() && !self.menus_shown(cx) {
            self.bar = None;
        }
        let vp = crate::chrome::room(window);
        self.tall = Self::tall_enough(vp.height.as_f32());
        self.speed_spare = Self::speed_spare(vp.height.as_f32());
        let main_h = vp.height.as_f32() - title_h() - tool_h() - status_h();
        let main_w = vp.width.as_f32() - Self::side_room(&l);
        let folded = self.model.read(cx).pane_folded;
        // The details in a window of their own leave the table the whole main area.
        let detached = popout::is_open(cx, Panel::Details);
        let pane_dock = if detached { PaneDock::Hidden } else { l.pane };
        // The pane's and the sidebar's content fade in after they change, not when the window
        // opens.
        let pane_as = (pane_dock, folded);
        if self.pane_as != Some(pane_as) {
            if self.pane_as.is_some() {
                self.pane_turn += 1;
            }
            self.pane_as = Some(pane_as);
        }
        if self.side_as != Some(l.side) {
            if self.side_as.is_some() {
                self.side_turn += 1;
            }
            self.side_as = Some(l.side);
        }
        self.table_w = match pane_dock {
            PaneDock::Right if !folded => {
                main_w - 1. - l.pane_w.min(ClassicLayout::pane_w_max(main_w, TABLE_MIN))
            }
            _ => main_w,
        };

        self.table_h = match pane_dock {
            PaneDock::Bottom if folded => main_h - STRIP_H,
            PaneDock::Bottom => main_h - l.pane_h.min(Self::pane_max(main_h)),
            _ => main_h,
        };

        let main = if f.stats_open {
            div()
                .relative()
                .rest()
                .min_h_0()
                .col()
                .child(StatsView::page(&self.stats))
                .into_any_element()
        } else {
            let table = self.render_table(&f, window, cx);
            let pane = (pane_dock != PaneDock::Hidden)
                .then(|| self.render_pane(&f, &l, (main_w, main_h), window, cx));
            div()
                .id("cl-main")
                .rest()
                .min_h_0()
                .flex()
                .when(pane_dock != PaneDock::Right, |d| d.flex_col())
                .on_drag_move(
                    cx.listener(|this, ev: &DragMoveEvent<PaneDrag>, _, cx| this.drag_pane(ev, cx)),
                )
                .child(table)
                .children(pane)
                .into_any_element()
        };

        // The sidebar, at its size at once; its content fades in when it comes back, and its
        // right edge resizes it.
        let side_w = Self::side_w(&l);
        let side = (side_w > 0.5).then(|| {
            let content = self.render_side(&f, side_w, window, cx);
            let content = if self.side_turn == 0 {
                content
            } else {
                anim::fade_in(
                    div().size_full().child(content),
                    ("cl-side-in", self.side_turn),
                    motion::MOVE,
                )
                .into_any_element()
            };
            div()
                .flex_shrink_0()
                .w(px(side_w))
                .h_full()
                .overflow_hidden()
                .child(content)
        });
        let side_grip = l.side.then(|| {
            drag::grip("cl-side-grip", true, p.blue.opacity(0.6))
                .left(px(side_w - 4.))
                .on_drag(SideDrag, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
                .on_click(cx.listener(|this, ev: &gpui_kit::ClickEvent, _, cx| {
                    if ev.click_count() == 2 {
                        this.edit_layout(cx, |l| l.side_w = layout::SIDE_W);
                    }
                }))
        });

        let row_menu = pop::draw(self, |v| &mut v.row_menu, "cl-row-menu", false, window, cx);
        let bar_menu = pop::draw(self, |v| &mut v.bar, "cl-bar-menu", true, window, cx);

        div()
            .id("classic")
            .key_context(ROOT)
            .track_focus(&self.focus)
            .size_full()
            .col()
            .text_size(theme::fs(12.5))
            // The app binds Esc to CloseTop with no context, so in an open menu Esc arrives as
            // CloseTop rather than as the menu's own Cancel: close the menu the way Cancel would.
            .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                let open = [this.bar.as_mut(), this.row_menu.as_mut()]
                    .into_iter()
                    .flatten()
                    .find(|m| m.is_open());
                let Some(m) = open else {
                    if this.leave_walk(window, cx) {
                        return;
                    }
                    // A menu bar that Alt showed goes again, as in Windows' own programs.
                    if std::mem::take(&mut this.menu_peek) {
                        cx.notify();
                        return;
                    }
                    cx.propagate();
                    return;
                };
                m.keys_close();
                let menu = m.menu.clone();
                menu.update(cx, |_, cx| cx.emit(gpui_kit::DismissEvent));
                window.focus(&this.table_focus, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AddMagnet, _, cx| this.add_magnet(cx)))
            .on_action(cx.listener(|this, _: &StartSelected, _, cx| this.start_selected(cx)))
            .on_action(cx.listener(|this, _: &PauseSelected, _, cx| this.pause_selected(cx)))
            .on_action(cx.listener(|this, _: &RemoveSelected, _, cx| this.remove_selected(cx)))
            .on_action(cx.listener(|this, _: &RemoveWithFiles, _, cx| this.remove_with_files(cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                if this.model.read(cx).stats_open {
                    return;
                }
                let all = this.rows.clone();
                this.model.update(cx, |m, cx| m.set_picked(all, cx));
            }))
            .on_action(cx.listener(|this, _: &InvertSelection, _, cx| {
                if !this.model.read(cx).stats_open {
                    this.model
                        .update(cx, |m, cx| m.invert_picked(&this.rows, cx));
                }
            }))
            .on_action(
                cx.listener(|this, _: &QueueUpSelected, _, cx| this.queue_selected(true, cx)),
            )
            .on_action(
                cx.listener(|this, _: &QueueDownSelected, _, cx| this.queue_selected(false, cx)),
            )
            .on_action(cx.listener(|this, _: &TogglePane, _, cx| this.toggle_pane(cx)))
            .on_action(cx.listener(|this, _: &ToggleSide, _, cx| {
                this.edit_layout(cx, |l| l.side = !l.side);
            }))
            .on_action(cx.listener(|this, _: &AirSettings, _, cx| {
                this.model.update(cx, |m, cx| m.open_air_setting(cx));
            }))
            .on_action(cx.listener(|this, _: &SwapPaneDock, _, cx| {
                let next = match this.layout(cx).pane {
                    PaneDock::Right => PaneDock::Bottom,
                    _ => PaneDock::Right,
                };
                this.dock_pane(next, cx);
            }))
            // View → a network: in the merged list it filters the rows as the sidebar's «Сеть»
            // does (the window's own handler then makes it the open network).
            .on_action(cx.listener(|this, _: &crate::app::ShowIntake, _, cx| {
                if this.model.read(cx).merged() {
                    this.net = Some(Kind::Intake);
                    cx.notify();
                }
                cx.propagate();
            }))
            .on_action(cx.listener(|this, _: &crate::app::ShowAir, _, cx| {
                if this.model.read(cx).merged() {
                    this.net = Some(Kind::Air);
                    cx.notify();
                }
                cx.propagate();
            }))
            .on_action(cx.listener(|this, _: &ShowBothNets, _, cx| {
                this.net = None;
                this.model.update(cx, |m, cx| m.close_stats(cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &LookTablo, _, cx| {
                this.model.update(cx, |m, cx| m.set_look(Look::Tablo, cx));
            }))
            .on_action(cx.listener(|this, _: &LookClassic, _, cx| {
                this.model.update(cx, |m, cx| m.set_look(Look::Classic, cx));
            }))
            .on_action(cx.listener(|this, _: &Quit, _, cx| {
                crate::views::session_ctl::quit(&this.model, cx)
            }))
            .on_action(cx.listener(|this, _: &About, _, cx| this.about(cx)))
            .on_action(cx.listener(Self::on_arrange))
            .on_action(cx.listener(|this, _: &ResetFilters, _, cx| this.reset_filters(cx)))
            .on_action(cx.listener(|this, _: &DownloadRest, _, cx| {
                row_actions::run(&this.model, RowAct::DownloadRest, None, cx)
            }))
            .on_action(cx.listener(|this, _: &MarkComplete, _, cx| {
                row_actions::run(&this.model, RowAct::MarkComplete, None, cx)
            }))
            .on_action(cx.listener(|this, _: &CheckFirst, _, cx| {
                row_actions::run(&this.model, RowAct::CheckFirst, None, cx)
            }))
            .on_action(cx.listener(|this, _: &SearchDht, _, cx| {
                row_actions::run(&this.model, RowAct::SearchDht, None, cx)
            }))
            .on_modifiers_changed(
                cx.listener(|this, ev: &ModifiersChangedEvent, window, cx| {
                    this.modifiers(ev, window, cx)
                }),
            )
            .capture_key_down(cx.listener(|this, _: &KeyDownEvent, _, _| this.alt.spoil()))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.alt.spoil()))
            .on_action(cx.listener(|this, _: &MenuBar, window, cx| this.toggle_walk(window, cx)))
            // A press on anything that takes no focus itself (a toolbar button, a filter of
            // the sidebar, the status bar, the pane's tabs) leaves the keys with the table
            // rather than with this root, which the press would focus otherwise (it tracks
            // the focus for the menus). Fields and menus focus themselves first.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if window.default_prevented() || this.model.read(cx).stats_open {
                        return;
                    }
                    window.focus(&this.table_focus, cx);
                    window.prevent_default();
                }),
            )
            // A Mac's menus are in its menu bar: the toolbar is the window's title bar there.
            .when(title_h() > 0., |d| d.child(self.render_title(window, cx)))
            .child(self.render_toolbar(&f, window, cx))
            .child(
                div()
                    .id("cl-body")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .on_drag_move(cx.listener(|this, ev: &DragMoveEvent<SideDrag>, _, cx| {
                        this.drag_side(ev, cx)
                    }))
                    // A click in the window puts away a menu bar that Alt showed.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if std::mem::take(&mut this.menu_peek) {
                                cx.notify();
                            }
                        }),
                    )
                    .children(side)
                    .child(main)
                    .children(side_grip),
            )
            .child(self.render_status(&f, window, cx))
            .children(row_menu)
            .children(bar_menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::list::sort::tests::torrent;

    #[test]
    fn the_pane_is_laid_out_by_the_width_it_is_drawn() {
        let _g = crate::i18n::TEST_LOCK.lock();
        let mut l = ClassicLayout {
            pane: PaneDock::Right,
            ..ClassicLayout::default()
        };
        // Beside the table: the user's width, but the table keeps its least in a small window.
        assert_eq!(pane_width(&l, 1200.), layout::PANE_W);
        assert_eq!(pane_width(&l, 960.), layout::PANE_W_MIN);
        // Under the table: the window less the sidebar and its border.
        l.pane = PaneDock::Bottom;
        assert_eq!(pane_width(&l, 1200.), 1200. - ClassicView::side_room(&l));
        l.side = false;
        assert_eq!(pane_width(&l, 1200.), 1200.);
    }

    #[test]
    fn toasts_stand_over_the_sidebar_and_keep_the_corner_without_it() {
        let _g = crate::i18n::TEST_LOCK.lock();
        let mut l = ClassicLayout::default();
        // Over the sidebar: at the left, just above the status bar, about as wide as it.
        let s = toast_room(&l, false, false, false, 820.);
        assert!(s.left);
        assert_eq!(s.bottom, status_h() + 12.);
        assert!(s.w >= TOAST_MIN_W);
        assert!(s.x + s.w <= ClassicView::side_w(&l), "inside the sidebar: {s:?}");
        // A wide sidebar: no wider than a toast.
        l.side_w = layout::SIDE_MAX;
        assert!(toast_room(&l, false, false, false, 820.).w <= crate::views::toasts::TOAST_W);
        // The pane under the table does not move them: they are beside it, not over it.
        l.pane = PaneDock::Bottom;
        assert_eq!(toast_room(&l, false, false, false, 820.).bottom, status_h() + 12.);
        // The sidebar hidden: the same corner, above the pane under the table.
        l.side = false;
        let s = toast_room(&l, false, false, false, 820.);
        assert!(s.left);
        assert!(s.bottom > status_h() + 12. + 100., "clear of the pane: {s:?}");
        assert_eq!(s.w, crate::views::toasts::TOAST_W);
        assert_eq!(toast_room(&l, true, false, false, 820.).bottom, status_h() + 12. + STRIP_H);
        // With Statistics open (no pane) or the details in a window of their own: down low.
        assert_eq!(toast_room(&l, false, false, true, 820.).bottom, status_h() + 12.);
        assert_eq!(toast_room(&l, false, true, false, 820.).bottom, status_h() + 12.);
    }

    #[test]
    fn trackers_group_by_site() {
        assert_eq!(site("bt4.example.net"), "example.net");
        assert_eq!(site("tracker.opentrackr.org:1337"), "opentrackr.org");
        assert_eq!(site("archlinux.org"), "archlinux.org");
        assert_eq!(site("bt.tracker.co.uk:80"), "tracker.co.uk");
        assert_eq!(site("bt2.toloka.com.ua"), "toloka.com.ua");
        assert_eq!(site("com.ua"), "com.ua");
        assert_eq!(site("bt.t-example.org"), "t-example.org");
        assert_eq!(site("10.0.0.2:80"), "10.0.0.2");
    }

    #[test]
    fn the_status_groups_split_a_network() {
        let mut done = torrent("d", Kind::Intake, StateName::Done);
        done.finished = true;
        assert!(Status::Completed.passes(&done));
        assert!(Status::Paused.passes(&done));
        assert!(!Status::Seeding.passes(&done));
        let mut air = torrent("a", Kind::Air, StateName::Seeding);
        air.progress_bytes = air.selected_bytes;
        assert!(Status::Completed.passes(&air) && Status::Seeding.passes(&air));
        let mut broken = torrent("b", Kind::Air, StateName::Error);
        broken.progress_bytes = broken.selected_bytes;
        assert!(!Status::Completed.passes(&broken) && Status::Errors.passes(&broken));
        let wait = torrent("w", Kind::Air, StateName::WaitingAdapter);
        assert!(Status::Queued.passes(&wait) && Status::All.passes(&wait));
    }

    /// Issue #24: a finished torrent not opened yet at a start, or whose check waits, runs or was
    /// paused midway, is not «Завершены» (482 of them were, each with a dash for its share): it
    /// is under «Проверка, перенос» until its check passes.
    #[test]
    fn completed_holds_only_what_this_run_has_looked_at() {
        use crate::api::{CheckPhase, CheckRow};
        let mut seeding = torrent("s", Kind::Intake, StateName::Seeding);
        (seeding.finished, seeding.progress_bytes) = (true, seeding.selected_bytes);
        assert!(Status::Completed.passes(&seeding));
        let waiting = CheckRow {
            phase: CheckPhase::Waiting,
            file: None,
        };
        let not_yet = |state: StateName, check: Option<CheckRow>, fraction: Option<f32>| {
            let mut t = seeding.clone();
            (t.state, t.check, t.check_fraction) = (state, check, fraction);
            t
        };
        for (what, t) in [
            ("not opened", not_yet(StateName::Loading, None, None)),
            ("waiting for check", not_yet(StateName::Checking, Some(waiting.clone()), None)),
            ("being checked", not_yet(StateName::Checking, Some(waiting.clone()), Some(0.4))),
            ("check paused", not_yet(StateName::Paused, Some(waiting.clone()), None)),
        ] {
            assert!(complete(&t), "{what}: the list says it is whole");
            assert!(!Status::Completed.passes(&t), "{what}: not completed yet");
            let checking = Status::Checking.passes(&t) || Status::Paused.passes(&t);
            assert!(checking, "{what}: shown elsewhere");
        }
        // Paused after its check passed: completed, as before.
        let paused = not_yet(StateName::Paused, None, None);
        assert!(Status::Completed.passes(&paused));
    }
}
