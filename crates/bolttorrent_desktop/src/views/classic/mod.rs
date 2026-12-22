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

mod anim;
pub mod empty_pane;
mod filter_acts;
pub(crate) mod groups;
mod labels;
pub mod many;
pub mod picker;
mod pop;
mod side;
mod status;
mod strip;
pub(crate) mod table;
pub(crate) mod title;
#[cfg(target_os = "macos")]
pub use title::mac as menu_bar;
mod toolbar;
pub(crate) mod ui;

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
};
use web_time::UNIX_EPOCH;

use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::{
    Anchor, App, AppContext as _, Bounds, Context, DragMoveEvent, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    ModifiersChangedEvent, MouseButton, ParentElement as _, Pixels, Point, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, actions, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, SessionStats, Source, StateName, Torrent},
    i18n::{L, Lang, lang},
    keys,
    layout::{self, ClassicLayout, Column, PaneDock, Panel, Section},
    model::{AppModel, Gate, ToastTone},
    motion,
    prefs::Look,
    theme,
    views::{
        details::DetailsView,
        drag,
        list::{actions as row_actions, sort::starts},
        popout,
        stats::StatsView,
    },
};

pub use status::drive_of;
pub use strip::tab_look;
pub use ui::{cat_color, text_w_in};
pub use table::{Sort, leeches, seeds};
pub use title::caption_buttons;
pub use ui::{grouped, two};
#[cfg(test)]
pub(crate) use ui::look_of;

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
        ShowKeys,
    ]
);

/// The key context of the whole layout: the menus dispatch their actions from it.
const ROOT: &str = "ClassicRoot";
/// The table's context: the list keys of Tablo (`views::list::bind_keys`) apply in it.
const LIST: &str = "TorrentList";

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
        keys::bind("ctrl-a", SelectAll, Some(ROOT)),
        keys::bind("ctrl-shift-a", InvertSelection, Some(ROOT)),
        keys::bind("alt-up", QueueUpSelected, Some(ROOT)),
        keys::bind("alt-down", QueueDownSelected, Some(ROOT)),
        keys::bind("ctrl-j", TogglePane, Some(ROOT)),
        keys::bind("ctrl-shift-j", SwapPaneDock, Some(ROOT)),
        keys::bind("ctrl-b", ToggleSide, Some(ROOT)),
    ]);
}

/// How wide the docked details pane is drawn in a window `vw` wide: beside the table, the
/// user's width as far as the table keeps its least; under it, the window less the sidebar.
/// The pane's content lays itself out by it (`DetailsView::pane_width`).
pub(crate) fn pane_width(l: &ClassicLayout, vw: f32) -> f32 {
    let main_w = vw - ClassicView::side_room(l);
    match l.pane {
        PaneDock::Right => l.pane_w.min(ClassicLayout::pane_w_max(main_w, TABLE_MIN)),
        _ => main_w,
    }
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
    let more = match lang() {
        _ if !m.air_on() => String::new(),
        Lang::En => format!(" · Air seeds only through {name}"),
        Lang::Ru => format!(" · Эфир раздаёт только через {name}"),
    };
    let text = format!("BoltTorrent {}{more}", bolttorrent_services::update::VERSION);
    m.toast(text, ToastTone::Info, None, None, cx);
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

/// A download counts as standing still after this long without a byte.
const STALLED_SECS: u64 = 60;

/// The status groups of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    All,
    /// Something moves right now, in or out.
    Active,
    Downloading,
    Seeding,
    Completed,
    Paused,
    Queued,
    /// Downloads that receive nothing.
    Stalled,
    Checking,
    Errors,
}

impl Status {
    pub const ALL: [Status; 10] = [
        Status::All,
        Status::Active,
        Status::Downloading,
        Status::Seeding,
        Status::Completed,
        Status::Paused,
        Status::Queued,
        Status::Stalled,
        Status::Checking,
        Status::Errors,
    ];

    /// Stays in the sidebar also when no torrent is in it.
    pub fn always(self) -> bool {
        matches!(
            self,
            Status::All
                | Status::Active
                | Status::Downloading
                | Status::Seeding
                | Status::Completed
                | Status::Paused
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::All => L("All", "Все"),
            Status::Active => L("Active", "Активные"),
            Status::Stalled => L("Stalled", "Застряли"),
            Status::Downloading => L("Downloading", "Качаются"),
            Status::Seeding => L("Seeding", "Раздаются"),
            Status::Completed => L("Completed", "Завершены"),
            // One stopped at its share limit is here too, and it is not paused.
            Status::Paused => L("Stopped", "Остановлены"),
            Status::Queued => L("Queued", "В очереди"),
            Status::Checking => L("Checking, moving", "Проверка, перенос"),
            Status::Errors => L("Errors", "Ошибки"),
        }
    }

    pub fn passes(self, t: &Torrent) -> bool {
        use StateName as S;
        match self {
            Status::All => true,
            Status::Active => t.down_bps > 0 || t.up_bps > 0,
            Status::Stalled => {
                t.state == S::Downloading && t.down_bps == 0 && t.stalled_secs >= STALLED_SECS
            }
            Status::Downloading => t.state == S::Downloading || (t.state == S::Moving && !t.finished),
            Status::Seeding => t.state == S::Seeding,
            // Issue #24: not one still to be opened or checked in this run, whatever the list
            // said of it last time: «Проверка, перенос» holds those.
            Status::Completed => complete(t) && !unverified(t),
            Status::Paused => matches!(t.state, S::Paused | S::Done),
            Status::Queued => matches!(t.state, S::Queued | S::WaitingAdapter | S::WaitingNetwork),
            // Not loaded yet at a start: qBittorrent shows that under "Checking" too.
            Status::Checking => matches!(t.state, S::Checking | S::Moving | S::Loading),
            Status::Errors => t.state == S::Error,
        }
    }
}

/// All of it is on disk (qBittorrent's "Completed"): finished downloads and Air's own files.
pub fn complete(t: &Torrent) -> bool {
    t.finished
        || (t.selected_bytes > 0
            && t.progress_bytes >= t.selected_bytes
            && !t.state.on_files()
            && t.state != StateName::Error)
}

/// What is on disk is not confirmed in this run yet: the torrent is not opened at a start, its
/// check waits or runs, or was paused midway. Its files may be whole by the list, not by a look.
pub fn unverified(t: &Torrent) -> bool {
    matches!(t.state, StateName::Loading | StateName::Checking) || crate::present::check_paused(t)
}

/// The site of a tracker host, the way a sidebar groups them: "bt4.example.net" → "example.net".
pub fn site(host: &str) -> String {
    let host = host.split(':').next().unwrap_or(host);
    if host.parse::<std::net::Ipv4Addr>().is_ok() {
        return host.to_owned();
    }
    let parts: Vec<&str> = host.split('.').filter(|s| !s.is_empty()).collect();
    // "co.uk", "com.ua": a country's ending of two words, not a site.
    const HALF: [&str; 9] = ["co", "com", "net", "org", "ac", "gov", "edu", "or", "ne"];
    let n = match parts[..] {
        [_, .., half, country] if country.len() == 2 && HALF.contains(&half) => 3,
        _ => 2,
    };
    parts[parts.len().saturating_sub(n)..].join(".")
}

/// Runs `f` once a menu whose line was just pressed has closed and given the focus back to the
/// table: what takes the focus for itself comes after that.
pub(super) fn after_menu(
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    window.defer(cx, move |window, cx| window.defer(cx, f));
}

/// Where the controls that open menus were drawn last frame, by name: the menus hang from them.
pub(super) type Probes = Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>;

/// What a menu of the layout runs on the view.
pub(super) type Run = std::rc::Rc<dyn Fn(&mut ClassicView, &mut Window, &mut Context<ClassicView>)>;

/// A line of a menu of the layout (`ClassicView::popup`).
#[derive(Clone)]
pub(super) enum Pop {
    Sep,
    Title(&'static str),
    Sub {
        label: String,
        icon: &'static str,
        items: Vec<Pop>,
    },
    Item {
        label: String,
        icon: Option<&'static str>,
        checked: bool,
        disabled: bool,
        run: Run,
    },
}

impl Pop {
    pub(super) fn sub(label: impl Into<String>, icon: &'static str, items: Vec<Pop>) -> Pop {
        Pop::Sub {
            label: label.into(),
            icon,
            items,
        }
    }

    /// Puts the lines into a menu; they run on `view`.
    pub(super) fn fill(
        mut menu: PopupMenu,
        items: Vec<Pop>,
        view: &gpui_kit::WeakEntity<ClassicView>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        // A menu with icons gives every line a 16 px slot (its icon, the check or a blank), so
        // the labels line up.
        let slots = items.iter().any(|i| {
            matches!(
                i,
                Pop::Item { icon: Some(_), .. } | Pop::Item { checked: true, .. } | Pop::Sub { .. }
            )
        });
        for it in items {
            menu = match it {
                Pop::Sep => menu.separator(),
                Pop::Title(t) if slots => menu.item(theme::menu_title(t)),
                Pop::Title(t) => menu.label(t),
                Pop::Sub { label, icon, items } => {
                    let view = view.clone();
                    menu.submenu_with_icon(
                        Some(theme::menu_icon(Some(icon), false)),
                        label,
                        window,
                        cx,
                        move |m, w, cx| {
                            // A long list (tags, categories) scrolls.
                            let long = items.len() > 18;
                            let m = m.min_w(px(200.)).when(long, |m| m.scrollable(true));
                            Pop::fill(m, items.clone(), &view, w, cx)
                        },
                    )
                }
                Pop::Item {
                    label,
                    icon,
                    checked,
                    disabled,
                    run,
                } => {
                    let view = view.clone();
                    let mut item = gpui_kit::component::menu::PopupMenuItem::new(label)
                        .checked(checked)
                        .disabled(disabled)
                        .on_click(move |_, window, cx| {
                            let _ = view.update(cx, |this, cx| run(this, window, cx));
                        });
                    if slots {
                        item = item.icon(theme::menu_icon(icon, checked));
                    }
                    menu.item(item)
                }
            };
        }
        menu
    }

    pub(super) fn item(
        label: impl Into<String>,
        icon: Option<&'static str>,
        run: impl Fn(&mut ClassicView, &mut Window, &mut Context<ClassicView>) + 'static,
    ) -> Pop {
        Pop::Item {
            label: label.into(),
            icon,
            checked: false,
            disabled: false,
            run: std::rc::Rc::new(run),
        }
    }

    pub(super) fn check(
        label: impl Into<String>,
        checked: bool,
        disabled: bool,
        run: impl Fn(&mut ClassicView, &mut Window, &mut Context<ClassicView>) + 'static,
    ) -> Pop {
        Pop::Item {
            label: label.into(),
            icon: None,
            checked,
            disabled,
            run: std::rc::Rc::new(run),
        }
    }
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
    /// The open network's torrents, in the engine's order.
    pub all: Vec<&'a Torrent>,
    /// What passes the filters, in the table's order.
    pub rows: Vec<&'a Torrent>,
    /// The headings the rows are gathered under, if they are, and what the table draws.
    pub groups: Vec<groups::Group>,
    pub lines: Vec<groups::Line>,
    pub selected: Option<String>,
    pub picked: Vec<String>,
    pub search: String,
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
    order_for: Option<(Option<Kind>, Sort, layout::GroupBy, u64)>,
    /// The group of each torrent of `order`, and the groups' names; empty without groups.
    group_at: Vec<usize>,
    group_names: Vec<String>,
    /// What the table drew last, headings and rows, while it has headings.
    lines: Vec<groups::Line>,
    folded_groups: std::collections::HashSet<String>,
    grouped_by: layout::GroupBy,
    /// The table's sideways scroll, while its columns do not step aside (`ClassicLayout::wide`).
    wide_scroll: ScrollHandle,
    /// The window has room for the speed card of the sidebar.
    tall: bool,
    /// The sidebar's trackers with their counts, kept for a snapshot: taking every tracker's
    /// host apart at each move of the pointer is dear with thousands of torrents.
    sites: RefCell<Option<side::Sites>>,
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
    session: Option<SessionStats>,
    /// The drive of the download folder and its free bytes.
    free: Option<(String, u64)>,
    focus_taken: bool,
    /// A dialog was open last frame (`AppModel::modal_open`), and until when the table takes
    /// back a focus the closed dialog left outside the layout.
    modal_was: bool,
    reclaim_until: Option<web_time::Instant>,
    /// Where a dragged column or section would land: before (false) or after this one.
    col_drop: Option<(Column, bool)>,
    /// The column whose header is being dragged.
    col_moving: Option<Column>,
    section_drop: Option<(Section, bool)>,
    /// A column's edge being dragged.
    resizing: Option<table::Resize>,
    /// The table's width this frame.
    table_w: f32,
    /// The menu bar is shown by Alt while the layout hides it.
    menu_peek: bool,
    /// Alt is down and nothing was pressed with it yet.
    alt_alone: bool,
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
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let mode = model.read(cx).mode;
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
            naming: None,
            tall: true,
            sites: RefCell::new(None),
            order: Vec::new(),
            numbers: HashMap::new(),
            order_for: None,
            rows: Vec::new(),
            hovered: None,
            kbd: false,
            scrolled_to: None,
            row_menu: None,
            bar: None,
            probes: Probes::default(),
            session: None,
            free: None,
            focus_taken: false,
            modal_was: false,
            reclaim_until: None,
            col_drop: None,
            col_moving: None,
            section_drop: None,
            resizing: None,
            table_w: 0.,
            menu_peek: false,
            alt_alone: false,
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

    /// The menu bar shows: by the layout, or for a while by Alt.
    pub(super) fn menus_shown(&self, cx: &App) -> bool {
        // A Mac has them at the top of the screen (`title::mac`).
        if cfg!(target_os = "macos") {
            return false;
        }
        self.menu_peek || self.model.read(cx).prefs.layout.classic.menu_bar
    }

    /// Alt alone shows a hidden menu bar, or hides it again, as in Windows' own programs.
    fn modifiers(&mut self, ev: &ModifiersChangedEvent, cx: &mut Context<Self>) {
        let m = ev.modifiers;
        if m.alt && !m.control && !m.shift && !m.platform {
            self.alt_alone = true;
        } else if !m.alt && std::mem::take(&mut self.alt_alone) {
            if !self.layout(cx).menu_bar {
                self.menu_peek = !self.menu_peek;
                cx.notify();
            }
        } else {
            self.alt_alone = false;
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

    fn frame<'a>(&mut self, torrents: &'a [Torrent], cx: &mut Context<Self>) -> Frame<'a> {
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
            rows: Vec::new(),
            groups: Vec::new(),
            lines: Vec::new(),
            selected: m.selected.get(mode).clone(),
            picked: m.picked.clone(),
            search: m.search.clone(),
            all,
        };
        self.reorder(&f, unix_now());
        let text = f.search.trim().to_lowercase();
        let query = crate::views::list::find::Query::new(&text);
        f.groups = self
            .group_names
            .iter()
            .map(|n| groups::Group {
                label: n.clone(),
                folded: self.folded_groups.contains(n),
                ..Default::default()
            })
            .collect();
        for (k, &i) in self.order.iter().enumerate() {
            let t = f.all[i];
            if !self.passes(t) || !query.matches(t) {
                continue;
            }
            if let Some(&g) = self.group_at.get(k) {
                f.groups[g].add(t);
                if f.groups[g].folded {
                    continue;
                }
            }
            f.rows.push(t);
        }
        f.lines = groups::lines(&f.groups, f.rows.len());
        self.lines.clear();
        if !f.groups.is_empty() {
            self.lines.extend_from_slice(&f.lines);
        }
        crate::views::list::sort::update_rows(&mut self.rows, &f.rows);
        if f.rows.len() < f.all.len() || self.net.is_some() {
            self.model.update(cx, |m, cx| {
                m.retain_visible(&self.rows, cx);
                f.selected = m.selected.get(mode).clone();
                f.picked = m.picked.clone();
            });
        }
        f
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
        let list = m.list_torrents().into_iter();
        if m.picked.is_empty() {
            // One row, the usual case: no set of every row for it.
            let Some(sel) = m.selected.get(m.mode).as_ref() else {
                return Vec::new();
            };
            if !self.rows.contains(sel) {
                return Vec::new();
            }
            return list.filter(|t| t.info_hash == *sel).cloned().collect();
        }
        let picked: std::collections::HashSet<_> = m.picked.iter().collect();
        let visible: std::collections::HashSet<_> =
            self.rows.iter().filter(|h| picked.contains(h)).collect();
        list.filter(|t| visible.contains(&t.info_hash))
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
            targets.iter().any(|t| !starts(t)),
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
        let targets = self.targets(cx).into_iter().filter(|t| starts(t) != paused);
        let hashes = targets.map(|t| t.info_hash).collect();
        row_actions::set_paused(&self.model, hashes, paused, cx);
    }

    fn remove_selected(&mut self, cx: &mut Context<Self>) {
        let hashes: Vec<String> = self.targets(cx).into_iter().map(|t| t.info_hash).collect();
        if !hashes.is_empty() {
            self.model
                .update(cx, |m, cx| m.ask_remove(Some(hashes), cx));
        }
    }

    fn queue_selected(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(t) = self.cursor(cx) else { return };
        let Some(q) = t
            .queue_pos
            .filter(|_| t.kind == Kind::Intake && !t.finished)
        else {
            return;
        };
        let (can_up, can_down) = self.queue_room(cx);
        if (up && !can_up) || (!up && !can_down) {
            return;
        }
        let pos = if up { q - 1 } else { q + 1 };
        row_actions::move_in_queue(&self.model, &t.info_hash, pos, cx);
    }

    fn add_magnet(&mut self, cx: &mut Context<Self>) {
        let model = self.model.clone();
        crate::pick::clipboard(cx, move |text, cx| {
            let clip = text
                .and_then(|t| crate::model::source_of(&t))
                .filter(|s| matches!(s, Source::Magnet(_)));
            model.update(cx, |m, cx| match clip {
                Some(s) => m.receive(vec![s], cx),
                None => {
                    let gate = Gate {
                        kind: m.mode,
                        source: None,
                    };
                    m.open_gate(Some(gate), cx)
                }
            });
        });
    }

    fn about(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, about);
    }

    // ---- the row menu ------------------------------------------------------------------------

    /// The row menu (or a menu in its place) goes: it fades out, or goes at once when the keys
    /// closed it. A menu already on its way out is left alone.
    fn close_row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.row_menu.as_mut().filter(|m| m.is_open()) else {
            return;
        };
        if m.close() {
            self.row_menu = None;
        }
        window.focus(&self.table_focus, cx);
        cx.notify();
    }

    /// Puts `menu` in the row menu's place, opening at `at` from `corner` (`None`: downward
    /// from the pointer, or upward without room below).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show_menu(
        &mut self,
        menu: Entity<PopupMenu>,
        at: Point<Pixels>,
        corner: Option<Anchor>,
        lines: (usize, usize),
        tag: usize,
        by_keys: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let corner = corner.unwrap_or_else(|| {
            let h = pop::height_of(lines.0, lines.1);
            pop::corner_at(at, h, window.viewport_size().height.as_f32())
        });
        let sub = cx.subscribe_in(
            &menu,
            window,
            |this, _, _: &gpui_kit::DismissEvent, window, cx| this.close_row_menu(window, cx),
        );
        let fh = menu.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        self.row_menu = Some(pop::Shown::new(menu, at, corner, tag, by_keys, sub));
        cx.notify();
    }

    /// Whether the row menu's place holds the menu `tag`, open or leaving.
    pub(super) fn menu_is(&self, tag: usize) -> bool {
        self.row_menu.as_ref().is_some_and(|m| m.tag == tag)
    }

    /// A menu of the layout (the table's header, a sidebar section) at `at`, in the place of
    /// the row menu.
    pub(super) fn popup(
        &mut self,
        at: Point<Pixels>,
        items: Vec<Pop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_at(at, None, pop::MENU, items, window, cx);
    }

    /// `popup` hanging from a corner of its own (a button's menu).
    pub(super) fn popup_at(
        &mut self,
        at: Point<Pixels>,
        corner: Option<Anchor>,
        tag: usize,
        items: Vec<Pop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let seps = items.iter().filter(|i| matches!(i, Pop::Sep)).count();
        let lines = (items.len() - seps, seps);
        let view = cx.weak_entity();
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            Pop::fill(menu.min_w(px(220.)), items, &view, window, cx)
        });
        self.show_menu(menu, at, corner, lines, tag, false, window, cx);
    }

    // ---- the pane ----------------------------------------------------------------------------

    /// The highest the pane may be in a main column of `main_h`: the table keeps a header and
    /// three rows.
    fn pane_max(main_h: f32) -> f32 {
        ClassicLayout::pane_max(main_h, table::head_height(), table::row_height())
    }

    /// The pane's edge follows the pointer; `ev.bounds` is the main area (table and pane).
    fn drag_pane(&mut self, ev: &DragMoveEvent<PaneDrag>, cx: &mut Context<Self>) {
        let l = self.layout(cx);
        let b = ev.bounds;
        let at = ev.event.position;
        match l.pane {
            PaneDock::Bottom => {
                let want = (b.bottom() - at.y).as_f32();
                let h = want.clamp(layout::PANE_MIN, Self::pane_max(b.size.height.as_f32()));
                if (l.pane_h - h).abs() > 0.5 {
                    self.edit_layout(cx, |l| l.pane_h = h);
                }
            }
            PaneDock::Right => {
                let want = (b.right() - at.x).as_f32();
                let max = ClassicLayout::pane_w_max(b.size.width.as_f32(), TABLE_MIN);
                let w = want.clamp(layout::PANE_W_MIN, max);
                if (l.pane_w - w).abs() > 0.5 {
                    self.edit_layout(cx, |l| l.pane_w = w);
                }
            }
            PaneDock::Hidden => {}
        }
        if self.model.read(cx).pane_folded {
            self.model.update(cx, |m, cx| m.fold_pane(false, cx));
        }
    }

    /// Ctrl+J: folds or unfolds the pane; a hidden pane comes back under the table, and the
    /// details in a window of their own come back into the pane.
    fn toggle_pane(&mut self, cx: &mut Context<Self>) {
        if popout::is_open(cx, Panel::Details) {
            cx.defer(|cx| popout::close(cx, Panel::Details));
            self.model.update(cx, |m, cx| m.fold_pane(false, cx));
            return;
        }
        if self.layout(cx).pane == PaneDock::Hidden {
            self.edit_layout(cx, |l| l.pane = PaneDock::Bottom);
            self.model.update(cx, |m, cx| m.fold_pane(false, cx));
            return;
        }
        self.model.update(cx, |m, cx| {
            let folded = !m.pane_folded;
            m.fold_pane(folded, cx)
        });
    }

    /// A double click or Enter on a row: its details, in the pane (a hidden one comes back
    /// under the table) or in their own window when they are there.
    pub(super) fn open_row(&mut self, hash: String, cx: &mut Context<Self>) {
        self.show_hidden_pane(cx);
        self.model
            .update(cx, |m, cx| m.open_details(Some(hash), None, cx));
    }

    /// A pane the layout hid comes back under the table (the details in their own window
    /// stay there).
    pub(super) fn show_hidden_pane(&mut self, cx: &mut Context<Self>) {
        if self.layout(cx).pane == PaneDock::Hidden && !popout::is_open(cx, Panel::Details) {
            self.edit_layout(cx, |l| l.pane = PaneDock::Bottom);
        }
    }

    /// The pane under the table or beside it.
    pub(super) fn dock_pane(&mut self, dock: PaneDock, cx: &mut Context<Self>) {
        self.edit_layout(cx, |l| l.pane = dock);
        if dock != PaneDock::Hidden {
            self.model.update(cx, |m, cx| m.fold_pane(false, cx));
        }
    }

    /// The details pane with its strip and the grip of its edge, in a main area `main` (width,
    /// height) big.
    fn render_pane(
        &mut self,
        f: &Frame,
        l: &ClassicLayout,
        (main_w, main_h): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = theme::colors(cx);
        let folded = self.model.read(cx).pane_folded;
        let right = l.pane == PaneDock::Right;
        let strip = self.render_strip(f, right, window, cx);
        // The pane takes its new size at once (easing it would lay the table out again every
        // frame); its content fades in after a fold, an unfold or a move (`pane_turn`).
        let content = div().size_full().child(self.details.clone());
        let content = if self.pane_turn == 0 {
            content.into_any_element()
        } else {
            anim::fade_in(content, ("cl-pane-in", self.pane_turn), motion::MOVE).into_any_element()
        };
        // Folded, only the strip is there: the details are not drawn, so a new selection loads
        // nothing until the pane unfolds.
        let body = div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .when(!folded, |d| d.child(content));
        if right {
            let max = ClassicLayout::pane_w_max(main_w, TABLE_MIN);
            let w = if folded { 0. } else { l.pane_w.min(max) };
            let grip = drag::grip("cl-pane-grip-v", true, p.blue.opacity(0.6))
                .left(px(-4.))
                .on_drag(PaneDrag, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
                .on_click(cx.listener(|this, ev: &gpui_kit::ClickEvent, _, cx| {
                    if ev.click_count() == 2 {
                        this.edit_layout(cx, |l| l.pane_w = layout::PANE_W);
                    }
                }));
            return div()
                .relative()
                .flex_shrink_0()
                .w(px(w))
                .h_full()
                .flex()
                .flex_col()
                .when(w > 0.5, |d| d.border_l_1())
                .border_color(p.line_2)
                .bg(p.window_bg())
                .overflow_hidden()
                .child(strip)
                .child(body)
                .when(!folded, |d| d.child(grip))
                .into_any_element();
        }
        let h = if folded {
            STRIP_H
        } else {
            l.pane_h.min(Self::pane_max(main_h))
        };
        let grip = drag::grip("cl-pane-grip", false, p.blue.opacity(0.6))
            .top(px(-4.))
            .on_drag(PaneDrag, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
            .on_click(cx.listener(|this, ev: &gpui_kit::ClickEvent, _, cx| {
                if ev.click_count() == 2 {
                    this.edit_layout(cx, |l| l.pane_h = layout::PANE_H);
                }
            }));
        div()
            .relative()
            .flex_shrink_0()
            .h(px(h))
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(p.line_2)
            .bg(p.window_bg())
            .child(strip)
            .child(body)
            .child(grip)
            .into_any_element()
    }
}

impl Render for ClassicView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("classic");
        let p = theme::colors(cx);
        let snapshot = self.model.read(cx).snap.clone();
        let f = self.frame(snapshot.as_deref().map_or(&[], |s| &s.torrents), cx);

        // A row menu whose torrent went away closes.
        if self.row_menu.is_some() && f.all.is_empty() {
            self.row_menu = None;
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
            self.reclaim_until = Some(web_time::Instant::now() + std::time::Duration::from_secs(1));
        }
        self.modal_was = modal;
        let reclaim = self
            .reclaim_until
            .is_some_and(|t| web_time::Instant::now() < t);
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
        let vp = window.viewport_size();
        self.tall = Self::tall_enough(vp.height.as_f32());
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

        let main = if f.stats_open {
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .child(self.stats.clone())
                .into_any_element()
        } else {
            let table = self.render_table(&f, window, cx);
            let pane = (pane_dock != PaneDock::Hidden)
                .then(|| self.render_pane(&f, &l, (main_w, main_h), window, cx));
            div()
                .id("cl-main")
                .flex_1()
                .min_w_0()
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
            let content = self.render_side(&f, side_w, cx);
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
            .flex()
            .flex_col()
            .text_size(theme::fs(12.5))
            // The app binds Esc to CloseTop with no context, so in an open menu Esc arrives as
            // CloseTop rather than as the menu's own Cancel: close the menu the way Cancel would.
            .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                let open = [this.bar.as_mut(), this.row_menu.as_mut()]
                    .into_iter()
                    .flatten()
                    .find(|m| m.is_open());
                let Some(m) = open else {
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
            .on_action(cx.listener(|this, _: &ShowKeys, _, cx| {
                this.model.update(cx, |m, cx| {
                    m.open_settings(true, Some(crate::model::SettingsSection::Keys), cx)
                });
            }))
            .on_modifiers_changed(
                cx.listener(|this, ev: &ModifiersChangedEvent, _, cx| this.modifiers(ev, cx)),
            )
            .capture_key_down(cx.listener(|this, _: &KeyDownEvent, _, _| {
                this.alt_alone = false;
            }))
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
