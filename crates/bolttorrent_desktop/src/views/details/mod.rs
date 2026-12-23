//! The details drawer (components/Details.tsx with Pieces, FileTree and TorrentOptions): one
//! torrent's overview, files, peers, trackers and options, 460 px wide on the right, over the
//! main area under the title bar. It takes the colour of its torrent's tab.
//!
//! The drawer loads what its open tab shows (the piece map, files, peers, tracker addresses)
//! and refreshes it on the React window's timers while the tab stays open. It takes the focus
//! when it opens and gives it back when it closes; Esc closes it (an open select first).
//!
//! What it reads from the engine is in `loads`, its text boxes in `inputs`, the help for a torrent in
//! trouble in `mend`.

mod chart;
mod check_files;
mod comment;
mod copy_path;
mod delete_files;
pub(crate) mod direct;
mod file_sort;
mod facts;
mod files;
pub(crate) mod journal;
mod log;
mod long_chart;
pub(crate) mod many;
mod options;
mod overview;
mod pane;
mod panel;
mod mend;
mod loads;
mod inputs;
#[cfg(test)]
pub(crate) use panel::status_words;
mod peer_extra;
mod peers;
mod pieces;
mod rename;
mod share;
mod tracker_table;
mod trackers;
pub(crate) use trackers::tracker_sub;
pub(crate) mod ui;
mod v2;
mod why_plate;

use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap},
    rc::Rc,
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::{
    AnyElement, AppContext as _, AsyncApp, Context, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    WeakEntity, Window, anchored, deferred, div, point, prelude::FluentBuilder as _, px,
};

use crate::views::after::After as _;
use crate::theme::Words as _;
use crate::{
    api::{
        Backend, Call, ChartSpan, FileRow, Haves, Kind, PeerDetail, StateName, Torrent,
        TorrentInfo, TrackerRow, UploadDays,
    },
    i18n::{L, Lc, Lf, Lang, lang},
    model::{AppModel, DetailsTab, ToastAction, ToastTone},
    theme::{self, Palette, glyph, size},
    views::{
        list::viewport::Lines,
        tablo::anim,
    },
};

use peers::PeerSort;
use ui::{Variant, button};

pub use mend::{mend, mend_label};
use mend::mend_short;
use loads::wait_shown;

/// What picking the n-th choice of a select does.
type OnPick = Rc<dyn Fn(&mut DetailsView, usize, &mut Context<DetailsView>)>;

/// How far the drawer travels from the window's right edge as it comes and goes: enough to
/// say where it lives, short of a full slide.
const DRAWER_TRAVEL: f32 = 36.;

/// How long «Undo» stands after a tracker or an HTTP source was removed, in seconds.
const UNDO_FOR: u32 = 6;

/// A select whose choices are open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Popup {
    Category,
    Priority(u32),
    /// What happens at the share limits (Options).
    ShareAction,
    /// What the file list is ordered by (Tablo's Files tab).
    FileOrder,
    /// Which lines of the log are shown.
    LogShow,
    /// The tabs a narrow column has no room for.
    MoreTabs,
}

/// The text boxes of Options and the tracker editor; made on the first draw, which has the
/// window an input needs.
struct Inputs {
    name: Entity<InputState>,
    tags: Entity<InputState>,
    up: Entity<InputState>,
    down: Entity<InputState>,
    peers: Entity<InputState>,
    seed_time: Entity<InputState>,
    /// Own ratio and inactive seeding time (Options › Share limits).
    ratio: Entity<InputState>,
    idle: Entity<InputState>,
    trackers: Entity<TextareaState>,
    /// The Files tab's filter.
    files_q: Entity<InputState>,
}

pub struct DetailsView {
    model: Entity<AppModel>,
    /// The drawer itself: it takes the focus when it opens.
    focus: FocusHandle,
    /// The tab strip: ← and → move through the tabs while it has the focus.
    tabs_focus: FocusHandle,
    /// What had the focus before the drawer opened.
    back: Option<FocusHandle>,
    /// The torrent shown, and the open tab.
    hash: Option<String>,
    tab: DetailsTab,
    /// The drawer coming in and going out (Tablo): it slides from the right edge and back.
    shown: crate::motion::Presence,
    /// The torrent as the drawer last showed it, to draw it while it leaves.
    last: Option<Torrent>,
    /// A select's choices on their way out, drawn as they last were; forgotten by the select
    /// itself once they have left (hence the cell: it draws from `&self`).
    popup_gone: Cell<Option<Popup>>,
    scroll: ScrollHandle,
    /// The Journal's entry picked over the chart (`journal::Lit`).
    journal: journal::Lit,
    /// The Log tab's whole log, or one peer's (`log`).
    log: log::Log,
    /// The loads of the open tab; dropping the task stops them.
    poll: Option<Task<()>>,
    info_task: Option<Task<()>>,

    haves: Option<Haves>,
    haves_failed: bool,
    /// The torrent the user is about to give its first HTTP source: it has the tab meanwhile.
    first_source: Option<String>,
    info: Option<TorrentInfo>,
    /// The .torrent's comment, ready to draw, and its menu (`comment.rs`).
    comment: comment::Comment,
    hash_copied: bool,
    magnet_copied: bool,
    path_copied: bool,

    files: Option<Vec<FileRow>>,
    sel: Option<BTreeSet<u32>>,
    /// The ticks were changed and not applied yet.
    dirty: bool,
    /// Folders opened or closed by hand (by tree id); the rest follow their depth.
    open_dirs: HashMap<String, bool>,
    /// Another torrent opened: empty the file filter on the next draw (it needs the window).
    clear_files_q: bool,
    /// Another torrent opened: the palette offers nothing for the files picked in the last one.
    forget_picked: bool,
    /// The line of the file list under the pointer ("f3" a file, "d<tree id>" a folder):
    /// Tablo shows the priority, Play, rename and copy of that line only.
    file_hover: Option<String>,
    /// The line of the file list Tab brought the focus to: it shows its controls too.
    file_key: Option<String>,
    /// The pointer is over the file list: a new order by progress waits until it leaves.
    files_pointed: bool,

    /// The files by folders (`files.rs`); None until the tab is drawn.
    file_tree: Option<files::FileTree>,
    /// The file list's and the peer table's rows as they were measured.
    file_lines: Lines,
    peer_lines: Lines,

    peers: Option<Vec<PeerDetail>>,
    /// The peers' order. It stays from torrent to torrent.
    peer_sort: PeerSort,
    /// A second click turned it round.
    peer_back: bool,
    peers_all: bool,
    /// The point of the Speed tab's graph under the pointer.
    speed_at: Option<usize>,

    tracker_rows: Option<Vec<TrackerRow>>,
    /// The added addresses went in, or another torrent opened: empty the box on the next draw
    /// (it needs the window).
    clear_trackers_box: bool,

    inputs: Option<Inputs>,
    /// The torrent and language the boxes were filled for.
    inputs_for: Option<(String, Lang)>,
    /// What the boxes were filled with: a box that still says it was not touched, and follows
    /// the torrent when it changes elsewhere.
    filled: options::Filled,
    /// What Options has under way (`options.rs`).
    edit: options::Edit,
    /// «Own» was pressed and its value is not in effect yet, by limit: what its box started
    /// with. Nothing is sent to the engine before the value is confirmed (`share.rs`).
    own_open: [Option<String>; 3],
    /// The share limit's box loses the focus without its value being meant (Esc, a press of
    /// another choice): leaving it applies nothing this once.
    skip_blur: bool,
    moving: bool,
    popup: Option<Popup>,
    subs: Vec<Subscription>,
    /// Drawn as Classic's bottom pane or Tablo's panel last (`pane.rs`, `panel.rs`): the
    /// drawer starts afresh after it.
    docked: bool,
    /// Drawn as Tablo's panel (the right column): its Overview loads the upload by the minute.
    panel: bool,
    /// How wide the panel's content is, in px (the column less its hairlines and padding): the
    /// panel's column is narrow (as little as ~260 px), so its tabs and their bodies lay out
    /// for it. None where they have their full width (the drawer, Classic's pane, the details'
    /// own window).
    room: Option<f32>,
    /// The panel's status line under the name was too long for one line for this torrent in this
    /// room: what follows the state's word has a line of its own (`panel_top`). Kept while the
    /// same torrent shows in the same room, so a line whose figures change does not jump between
    /// one line and two.
    status_split: Option<(String, u32)>,
    /// The torrent's upload in each of the last 30 minutes (the panel's chart).
    minutes: Option<Vec<u64>>,
    /// The copy milestones of the tenfolds before this one are unfolded.
    miles_open: bool,
    /// Its upload by the quarter of a day, a month back; asked for while the chart shows it.
    days: Option<UploadDays>,
    /// What the panel's chart shows: the half hour, the day, the week or the month.
    /// None: the shortest span with something in it.
    chart: Option<ChartSpan>,
    /// What the download received lately (`chart.rs`).
    received: Option<crate::api::Received>,
    /// Whether the loads under way bring the torrent's own traffic (`wants_traffic`).
    asked_traffic: bool,
    /// Always drawn as the pane, whatever the look: the details' own window (`views::popout`).
    pub always_docked: bool,
    /// That window is on screen (not minimized).
    pub own_shown: bool,
    /// What `on_screen` said last: back on screen, the loads start at once.
    seen: bool,
    /// The peer menu, the availability counts and the HTTP sources (`peer_extra.rs`).
    extra: peer_extra::Extra,
    /// A file or folder being renamed in place (`rename.rs`).
    renaming: Option<rename::Renaming>,
    /// Why the download is slow, as the overview says it (`why_plate.rs`).
    why: why_plate::Cause,
}

fn unix_now() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn tab_name(t: DetailsTab) -> &'static str {
    match t {
        DetailsTab::Overview => L("General", "Общее"),
        DetailsTab::Files => L("Files", "Файлы"),
        DetailsTab::Peers => L("Peers", "Пиры"),
        DetailsTab::Trackers => L("Trackers", "Трекеры"),
        DetailsTab::Options => L("Options", "Параметры"),
        DetailsTab::Journal => L("Log", "Журнал"),
        DetailsTab::Sources => L("HTTP sources", "HTTP-источники"),
    }
}

/// The next tab to the right (or left) of the ones shown, round.
fn step_tab(shown: &[DetailsTab], cur: DetailsTab, right: bool) -> DetailsTab {
    let i = shown.iter().position(|x| *x == cur).unwrap_or(0);
    let n = shown.len().max(1);
    shown[(i + if right { 1 } else { n - 1 }) % n]
}

impl DetailsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |this, model, cx| {
            this.follow_screen(cx);
            this.follow_file_check(cx);
            // Tablo's panel left the screen (the selection went, Statistics opened, the column
            // closed): its loads stop now, not at its next draw, which may never come. It
            // loads afresh when it shows again.
            if this.panel && !this.always_docked && this.hash.is_some() {
                let m = model.read(cx);
                let shown = m.tablo_panel() && !m.stats_open && m.selected_torrent().is_some();
                if !shown {
                    this.save_boxes(cx);
                    this.poll = None;
                    this.info_task = None;
                    this.hash = None;
                }
            }
            cx.notify();
        })
        .detach();
        Self {
            model,
            focus: cx.focus_handle(),
            tabs_focus: cx.focus_handle().tab_stop(true),
            back: None,
            hash: None,
            tab: DetailsTab::Overview,
            shown: crate::motion::Presence::default(),
            last: None,
            popup_gone: Cell::new(None),
            scroll: ScrollHandle::new(),
            journal: journal::Lit::default(),
            log: log::Log::new(cx.focus_handle()),
            poll: None,
            info_task: None,
            haves: None,
            haves_failed: false,
            first_source: None,
            info: None,
            comment: Default::default(),
            hash_copied: false,
            magnet_copied: false,
            path_copied: false,
            files: None,
            sel: None,
            dirty: false,
            open_dirs: HashMap::new(),
            clear_files_q: false,
            forget_picked: false,
            file_hover: None,
            file_key: None,
            files_pointed: false,
            peers: None,
            file_tree: None,
            file_lines: Lines::default(),
            peer_lines: Lines::default(),
            peer_sort: PeerSort::Up,
            peer_back: false,
            peers_all: false,
            speed_at: None,
            tracker_rows: None,
            clear_trackers_box: false,
            inputs: None,
            inputs_for: None,
            filled: Default::default(),
            edit: Default::default(),
            own_open: Default::default(),
            skip_blur: false,
            moving: false,
            popup: None,
            subs: Vec::new(),
            docked: false,
            panel: false,
            room: None,
            status_split: None,
            minutes: None,
            miles_open: false,
            days: None,
            chart: None,
            received: None,
            asked_traffic: false,
            always_docked: false,
            own_shown: true,
            seen: true,
            extra: Default::default(),
            renaming: None,
            why: Default::default(),
        }
    }

    // ---- engine calls ----------------------------------------------------------------------

    /// One engine call through `AppModel::act` (its failure becomes a toast).
    fn call<T: Send + 'static>(
        &self,
        what: &str,
        make: impl FnOnce(&Arc<dyn Backend>) -> Call<T>,
        cx: &mut Context<Self>,
    ) -> Task<Option<T>> {
        let what = what.to_owned();
        self.model.update(cx, |m, cx| {
            let b = m.backend();
            let call = make(&b);
            m.act(what, call, cx)
        })
    }

    /// A call whose only answer is "done": runs it and forgets it.
    fn fire(
        &self,
        what: &str,
        make: impl FnOnce(&Arc<dyn Backend>) -> Call<()>,
        cx: &mut Context<Self>,
    ) {
        self.call(what, make, cx).detach();
    }

    /// `fire` for a share limit of the torrent's own: asked first when it would take the torrent off
    /// the list at once (`views::removals`).
    fn fire_limit(
        &self,
        what: &'static str,
        t: &Torrent,
        limits: crate::api::SeedLimits,
        make: impl FnOnce(&Arc<dyn Backend>) -> Call<()> + 'static,
        cx: &mut Context<Self>,
    ) {
        let next = vec![crate::views::removals::with_limits(t, limits)];
        let asked = self.model.update(cx, |m, cx| crate::views::removals::ask_for(m, next, cx));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if asked.await {
                let _ = this.update(cx, |this, cx| this.fire(what, make, cx));
            }
        })
        .detach();
    }

    /// A call that says so in a green toast when it worked.
    fn fire_then_toast(
        &self,
        what: &str,
        make: impl FnOnce(&Arc<dyn Backend>) -> Call<()>,
        ok: String,
        cx: &mut Context<Self>,
    ) {
        let task = self.call(what, make, cx);
        let model = self.model.clone();
        cx.spawn(async move |_: WeakEntity<Self>, cx: &mut AsyncApp| {
            if task.await.is_some() {
                model.update(cx, |m, cx| {
                    m.say(ok, ToastTone::Ok, cx);
                });
            }
        })
        .detach();
    }

    /// "… removed" with «Undo» in a toast: `back` puts the thing back (it works after this
    /// view is gone too), then `reload` reads the list again if the torrent is still shown.
    /// `failed` is what the toast says when it could not.
    fn offer_back(
        &self,
        said: String,
        failed: &'static str,
        hash: String,
        back: impl Fn(&Arc<dyn Backend>) -> Call<()> + 'static,
        reload: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let undo = ToastAction::new(L("Undo", "Вернуть"), move |m, cx| {
            let call = back(&m.backend());
            let task = m.act(failed, call, cx);
            let (weak, hash) = (weak.clone(), hash.clone());
            cx.spawn(async move |_: WeakEntity<AppModel>, cx: &mut AsyncApp| {
                task.await;
                let _ = weak.update(cx, |this, cx| {
                    if this.hash.as_deref() == Some(hash.as_str()) {
                        reload(this, cx);
                    }
                });
            })
            .detach();
        });
        self.model.update(cx, |m, cx| {
            m.toast(said, ToastTone::Info, Some(UNDO_FOR), Some(undo), cx);
        });
    }

    // ---- loading ---------------------------------------------------------------------------

    /// Sets a flag now and clears it 1.5 s later (the tick on "copied" buttons).
    fn flash(&mut self, set: fn(&mut Self, bool), cx: &mut Context<Self>) {
        set(self, true);
        cx.notify();
        cx.after_time(Duration::from_millis(1500), move |this, cx| {
            set(this, false);
            cx.notify();
        }).detach();
    }

    // ---- tabs and focus ----------------------------------------------------------------------

    fn set_tab(&mut self, tab: DetailsTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.save_boxes(cx);
        if self.tab == DetailsTab::Journal {
            // Asked for again by its tab, it is the torrent's and not the peer's of last time.
            self.log.forget();
        }
        self.tab = tab;
        self.popup = None;
        self.popup_gone.set(None);
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.restart(cx);
        cx.notify();
    }

    /// The model opened, changed or closed the drawer: load the new torrent and move the focus.
    fn follow(
        &mut self,
        want: Option<String>,
        tab: Option<DetailsTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_open = self.hash.is_some();
        self.save_boxes(cx);
        self.hash = want;
        if self.hash.is_none() {
            // Closing: the loads stop and the focus goes back to where it was; what the drawer
            // showed stays, to draw it while it slides out (the next torrent starts afresh).
            self.poll = None;
            self.info_task = None;
            // An open select goes with it at once: its choices float above the drawer and
            // would not fade with it.
            self.popup = None;
            self.popup_gone.set(None);
            if let Some(back) = self.back.take() {
                window.focus(&back, cx);
            }
            return;
        }
        self.reset_for_torrent();
        self.tab = tab.unwrap_or_default();
        self.scroll.set_offset(point(px(0.), px(0.)));
        if !was_open {
            self.back = window.focused(cx);
        }
        window.focus(&self.focus, cx);
        self.restart(cx);
        self.load_info(cx);
        // The file list tells whether Files has a tab (the Files tab loads it itself).
        if self.tab != DetailsTab::Files {
            self.reload_files(cx);
        }
    }
}

impl Render for DetailsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("details");
        if self.always_docked || self.model.read(cx).look() == crate::prefs::Look::Classic {
            self.panel = false;
            self.room = None;
            return self.render_docked(window, cx);
        }
        if self.model.read(cx).tablo_panel() {
            return self.render_panel(window, cx);
        }
        self.panel = false;
        if std::mem::take(&mut self.docked) {
            self.hash = None;
            self.reset_for_torrent();
        }
        let m = self.model.read(cx);
        let want = m.details.clone();
        let want_tab = m.details_tab;
        let live = m.details_torrent().cloned();
        if want != self.hash {
            self.follow(want, want_tab, window, cx);
        }
        // The drawer slides in from the right edge and back out to it, interruptibly: closing
        // it while it comes in turns it around from where it is.
        let open = self.hash.is_some() && live.is_some();
        if open {
            self.last = live.clone();
        }
        let Some(v) = self.shown.tick(
            open,
            crate::motion::DRAWER_IN,
            crate::motion::DRAWER_OUT,
            window,
            cx,
        ) else {
            if self.last.take().is_some() && self.hash.is_none() {
                self.reset_for_torrent();
            }
            return div().into_any_element();
        };
        let leaving = self.shown.leaving();
        let Some(t) = live.filter(|_| open).or_else(|| self.last.clone()) else {
            return div().into_any_element();
        };
        // A tab the torrent has not got (Files of a single file, HTTP sources of Air's) shows
        // the Overview, as in the column.
        let files_n = self.files.as_ref().map(Vec::len);
        let tabs = panel::tabs_of(&t, files_n, self.has_sources(&t));
        if !leaving && (files_n.is_some() || self.tab != DetailsTab::Files) && !tabs.contains(&self.tab) {
            self.set_tab(DetailsTab::Overview, cx);
        }
        let mut p = theme::colors(cx);
        (p.k, p.k_ink) = p.accent(t.kind);
        self.room = Some(size::DRAWER - 1. - 2. * 16.);

        let shadow = gpui_kit::BoxShadow {
            color: if p.dark {
                gpui_kit::black().opacity(0.35)
            } else {
                gpui_kit::hsla(0.58, 0.36, 0.09, 0.14)
            },
            offset: point(px(if p.dark { -20. } else { -16. }), px(0.)),
            blur_radius: px(if p.dark { 60. } else { 48. }),
            spread_radius: px(0.),
            inset: false,
        };
        let drawer = div()
            .named("drawer")
            .track_focus(&self.focus)
            .occlude()
            .absolute()
            .top(px(size::title_bar()))
            .right_0()
            .bottom_0()
            .w(px(size::DRAWER))
            .col()
            .bg(p.bg_2)
            .border_l_1()
            .border_color(p.line_2)
            .shadow(vec![shadow])
            .text_size(theme::fs(13.))
            .on_action(cx.listener(Self::esc_in_panel));
        let drawer = self
            .panel_page(drawer, &t, &tabs, &p, window, cx)
            // On its way out it is only a picture: a clear sheet over it takes the clicks.
            .when(leaving, |d| {
                d.child(
                    div()
                        .id("drawer-leaving")
                        .cover()
                        .occlude(),
                )
            });
        crate::motion::slide_in_right(drawer, v, DRAWER_TRAVEL).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_go_round_the_tabs() {
        let all = DetailsTab::SHOWN;
        assert_eq!(
            step_tab(&all, DetailsTab::Overview, true),
            DetailsTab::Files
        );
        assert_eq!(
            step_tab(&all, DetailsTab::Overview, false),
            DetailsTab::Options
        );
        assert_eq!(
            step_tab(&all, DetailsTab::Options, true),
            DetailsTab::Overview
        );
        // A hidden tab is stepped over.
        let some = [DetailsTab::Overview, DetailsTab::Peers];
        assert_eq!(
            step_tab(&some, DetailsTab::Overview, true),
            DetailsTab::Peers
        );
    }
}
