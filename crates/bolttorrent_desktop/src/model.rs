//! The window's state: ui/src/app/store.ts as one GPUI entity. It holds what the engine said
//! (snapshot, history, events, daily totals, app settings, log lines) and the state of the UI
//! (tab, selection, filters, open dialogs, toasts). Views read it and change it through its
//! methods; engine calls go through `act`, which turns a failure into a toast.
//!
//! Here: the state (`AppModel`), its start, the engine's news (`on_event`: snapshots, log, events) and what
//! waits for the add dialog. What the window does with the state is in `model/`, a file for a subject:
//! `types` (tabs, filters, toasts as types), `tabs` (lists and what is selected in them), `details`,
//! `dialogs` (what is open and what Esc closes), `look` (language, theme, layout), `settings` (changes on
//! their way to the engine), `saved` (window.json), `journal`, `air`, `folders`, `start` (`--open` and the
//! like). Beside it: `model_toasts`, `model_chart`, `model_undo`, `model_update`, `model_folders`.

mod types;
mod start;
mod tabs;
mod details;
mod dialogs;
mod look;
mod saved;
mod settings;
mod journal;
mod air;
mod folders;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use futures::channel::oneshot;
use gpui_kit::{AsyncApp, Context, EventEmitter, Task, WeakEntity};

use crate::{
    api::{
        AfterDone, AppSettings, Award, AwardState, Backend, BackendEvent, Call, ChartSpan,
        DailyHistory,
        DayTotal, EngineEvent, EngineOptions, EngineSettings, EventKind, History, Kind, Link,
        LogLine, Snapshot, Source, SpeedMode, StateName, ThemePref, Torrent, WindowShare,
    },
    appearance::Appearance,
    format::{duration, speed},
    i18n::{L, Lf, Lang, count, lang},
    layout::{Column, Layout, Panel},
    miles::{Grown, Rank},
    prefs::{JournalCleared, JournalKey, LastOpen, Look, Prefs},
    tabs::{TabId, Tabs},
    views::update::news::NewsOf,
};

use types::{PerKind, cleared_text, power_message};
pub use types::{
    Brush, DetailsTab, Filter, Gate, LikeFrom, NewFeed, Order, PaneTab, RaisePanel, SettingsFile,
    SettingsSection, SortKey, SpeedAsk, SpeedList, Toast, ToastAction, ToastRun, ToastTone, UiEvent, ViewMode, failed_text,
};
pub use start::StartOptions;
pub use settings::{Lane, Saving};
use settings::EngineEdit;
pub use air::{ADAPTER_ROW, AIR_ROW};
pub use folders::QB_ROW;

/// Seconds of history the hero shows: half an hour.
pub const SPAN: usize = 1800;
/// Log lines kept for the log window.
const LOG_LINES: usize = 2000;

pub struct AppModel {
    backend: Arc<dyn Backend>,
    pub snap: Option<Arc<Snapshot>>,
    /// The last half hour, second by second.
    pub history: Option<History>,
    /// The longer histories the charts show now (`model_chart.rs`), and how many times a chart
    /// was asked for another one.
    pub(crate) trends: Vec<(ChartSpan, History)>,
    pub(crate) chart_turn: u32,
    /// The engine's journal, newest first, the rows the user cleared too (`EngineEvent::hidden`):
    /// the charts, Health, «Что починить» and the awards count them, only the lists skip them.
    pub events: Vec<EngineEvent>,
    /// The revision of `events`: a read that started before a newer one ended is dropped.
    journal_rev: u64,
    events_rev: Option<u64>,
    pub daily: Vec<DayTotal>,
    pub daily_archive: bolttorrent_core::DailyArchive,
    /// What each torrent gave in the last days and by the month.
    pub given: Arc<crate::api::GivenBy>,
    pub app: Option<AppSettings>,
    confirmed_app: Option<AppSettings>,
    app_in_flight: bool,
    app_dirty: bool,
    pending_app_what: String,
    /// Who waits to hear whether the app's settings were saved: with the save on its way, and
    /// with the one after it.
    app_sent: Vec<oneshot::Sender<bool>>,
    app_waiting: Vec<oneshot::Sender<bool>>,
    /// The engine's settings changed here and not in a snapshot yet, oldest first.
    engine_edits: Vec<EngineEdit>,
    engine_edit_id: u64,
    /// The last call of each lane: the next one waits for its end.
    engine_turn: [Option<oneshot::Receiver<()>>; 2],
    /// The log as it comes (`logs()` then `BackendEvent::Log`), oldest first.
    pub log_lines: Vec<LogLine>,
    /// Bumped when feeds or their items change: the RSS window reloads them.
    pub rss_rev: u64,
    /// `--rss rules|test`: what the RSS window opens on, taken by it once.
    pub rss_start: Option<String>,
    /// A search result whose next episodes are wanted; taken by the RSS window once.
    pub rss_like: Option<LikeFrom>,
    /// `--stats-hover`: where Statistics is pointed at when it first shows.
    pub stats_hover: Option<String>,
    /// `--folder-name`: what the add dialog's «Имя папки» says once its torrent is known, taken
    /// by it once.
    pub gate_folder_name: Option<String>,
    /// `--folder`: the folder the add dialog starts with, taken by it once.
    pub gate_folder: Option<String>,
    /// `--rename`: the names given in the add dialog's tree once its files are known, taken by it
    /// once.
    pub gate_names: Option<String>,
    /// `--settings-show`: what Settings shows when it first opens, taken by it once.
    pub settings_start: Option<String>,

    pub mode: Kind,
    pub stats_open: bool,
    pub selected: PerKind<Option<String>>,
    /// The torrent whose details drawer is open.
    pub details: Option<String>,
    /// The tab the drawer opens at next (the row menu asks for Options).
    pub details_tab: Option<DetailsTab>,
    /// A torrent just shown from anywhere: its row must be in the list, so the list on screen
    /// drops the search and the filters that hide it, at its next draw.
    pub reveal_row: Option<String>,
    pub search: String,
    pub brush: Option<Brush>,
    pub shares: Option<Vec<WindowShare>>,
    pub gate: Option<Gate>,
    /// It has a window of its own (`model_gate.rs`).
    pub gate_apart: bool,
    /// Dropped or passed files waiting for the add dialog, one after another, with the network
    /// each was meant for.
    pub inbox: Vec<(Kind, Source)>,
    /// Which of the things added together the add dialog shows ("2 of 20"), from 1.
    pub gate_at: usize,
    /// The last save of the window's own settings failed, and the user knows.
    prefs_unsaved: bool,
    pub settings_open: bool,
    pub settings_section: SettingsSection,
    pub palette_open: bool,
    /// The card with the shortcuts that work now (`views::keys_card`).
    pub keys_open: bool,
    pub removing: Option<Vec<String>>,
    /// That question opens with «Удалить и файлы» ticked (Shift+Del in Classic).
    pub remove_ticked: bool,
    /// Rows picked with Ctrl/Shift for an action on several at once.
    pub picked: Vec<String>,
    /// Fixed end of a Shift range. A hash survives a reorder, a row number would not.
    range_anchor: Option<String>,
    /// Files picked in the Files tab of a torrent, for the palette (issue #42).
    pub files_picked: Option<(String, Vec<crate::views::check_files::Named>)>,
    pub filter: PerKind<Filter>,
    /// The merged tab's own filter (`cur_filter`).
    pub merged_filter: Filter,
    /// «Строки» or «Таблица»: the layout's, unless the command line asked for one.
    pub view: ViewMode,
    /// The side column in the table view, opened on demand.
    pub side_open: bool,
    pub logs_open: bool,
    pub rss_open: bool,
    pub search_open: bool,
    /// «Remote qBittorrent» (`views::remote`, issue #16).
    pub remote_open: bool,
    /// A remote server is saved: Tablo's bar shows the way to it.
    pub remote_saved: bool,
    /// Words Search opens with and looks for at once (`search_for`), taken by it.
    pub search_words: Option<String>,
    /// Links added in this run and the torrents they gave (`views::have`).
    pub added_links: HashMap<String, String>,
    /// What a search plugin fetched and the link it was offered under.
    pub fetched_links: HashMap<String, String>,
    pub create_open: bool,
    /// The file or folder the create dialog opens with (dropped on «Раздать свои файлы»), taken
    /// by it once.
    pub create_path: Option<String>,
    /// The list «Что починить» (`views::fixes`) is open, over whatever tab is.
    /// Goes up when the details are asked for while they already show: the panel lights up for a
    /// moment, so that the command does not look like nothing.
    pub details_called: usize,
    pub fixes_open: bool,
    /// The hidden troubles are unfolded at the foot of that list.
    pub fixes_hidden: bool,
    /// Where its badge was drawn last (the title bar in Tablo, the status bar in Classic): the
    /// list hangs from it.
    pub fixes_at: Rc<std::cell::Cell<Option<gpui_kit::Bounds<gpui_kit::Pixels>>>>,
    /// The press beside the list that closed it: the same press on the badge must not open it
    /// again.
    pub fixes_shut_at: Option<gpui_kit::Point<gpui_kit::Pixels>>,
    /// When the window started (unix): what the journal tells of earlier runs is not of now.
    pub run_unix: u64,
    /// The search plugins dialog (qBittorrent's "Search plugins…").
    pub plugins_open: bool,
    pub add_peers_for: Option<String>,
    /// qBittorrent's Statistics: the session's numbers (`dialogs::session_stats`).
    pub session_stats_open: bool,
    /// «Освободить место» (`dialogs::space`), and the disk it was asked about.
    pub space_open: bool,
    /// «Поделиться итогами месяца» (`views::stats::month_dialog`), for the month of this first day.
    pub month_picture: Option<chrono::NaiveDate>,
    pub space_disk: Option<String>,
    /// The window is low (`theme::size::low_window`): Tablo's tiles fold.
    pub low: bool,
    /// «Здоровье Эфира» (`dialogs::health`).
    pub health_open: bool,
    /// "Category, tags, limits" of these torrents.
    pub editing: Option<Vec<String>>,
    /// It opens for the limits: they are unfolded.
    pub edit_limits: bool,
    /// A speed that is typed once, or the speeds of the menus (issue #60).
    pub speeds: Option<SpeedAsk>,
    /// «Заменить адрес трекера» for these torrents (issue #28).
    pub replacing_trackers: Option<Vec<String>>,
    /// The settings go into a file, or come from one (issue #37).
    pub settings_file: Option<SettingsFile>,
    /// Which opening of it this is: the same file chosen again is read again.
    pub settings_file_turn: u64,
    /// Grows when settings came from a file: the settings page reads everything again.
    pub imported: u64,
    /// The log window opens on the engine's event journal (taken by it once).
    pub logs_events: bool,
    /// An event picked over the Air or Intake chart (`show_event`): this torrent's journal
    /// lights and scrolls to it, or the window's event journal does (each takes it once).
    pub journal_focus: Option<(String, EngineEvent)>,
    pub events_focus: Option<EngineEvent>,
    pub toasts: Vec<Toast>,
    pub(crate) next_toast: u64,
    /// Torrents just removed from the list that can come back (`model_undo.rs`).
    pub gone: Vec<crate::model_undo::Gone>,
    /// The time of the toasts (`model_toasts.rs`).
    pub toast_clock: crate::model_toasts::ToastClock,
    /// The toast of the after-done countdown, to replace when it is cancelled.
    pub(crate) countdown: Option<u64>,
    /// The toast that says sleep or shut down was chosen, with its «Отменить»: a newer choice
    /// replaces it.
    pub(crate) after_toast: Option<u64>,
    /// The toast of a lost adapter: it goes when the adapter is back.
    lost_toast: Option<u64>,
    /// The full-window choice between the two looks is on screen.
    pub picking_look: bool,
    /// Classic's bottom pane: its open tab and whether it is folded to its tab strip.
    pub pane_tab: PaneTab,
    /// The tab of Tablo's details panel (the right column with a torrent selected); it stays
    /// as the selection moves.
    pub panel_tab: DetailsTab,
    pub pane_folded: bool,
    /// The torrent whose name F2 wants changed: the details focus its box when they draw it.
    pub rename_wanted: Option<String>,
    /// Every achievement and its progress (`views::achievements`).
    pub achievements: Vec<AwardState>,
    /// The gallery of achievements is open; `achievements_focus` is the badge it opens at.
    pub achievements_open: bool,
    pub achievements_focus: Option<Award>,
    /// Unlocks whose toast was shown in this run.
    pub achievements_shown: HashSet<Award>,

    /// Language and theme; saved in window.json unless this is the demo.
    pub prefs: Prefs,
    prefs_path: Option<PathBuf>,
    start: Option<StartOptions>,
    /// The layout's save, waiting for a drag to rest (`set_layout`).
    layout_save: Option<Task<()>>,
    /// The main window is on screen (not hidden in the tray, minimized or covered): the views'
    /// own loads (piece maps, peers, files) wait while it is not.
    pub shown: bool,
    /// The torrents whose new rank no note has told of yet, and the note that is out with the
    /// ones it names (`miles::grown`).
    grown: Vec<Grown>,
    grown_toast: Option<(u64, Vec<Grown>)>,
    /// The lock, the open question and the refresh interval (`views::session_ctl`).
    pub win: crate::views::session_ctl::WindowState,
    /// New versions of BoltTorrent (`model_update.rs`).
    pub update: crate::api::UpdateView,
    pub(crate) update_watch: crate::model_update::UpdateWatch,
    /// The window of the news (`views::update::news`), and which news it shows.
    pub news: Option<NewsOf>,
    /// The engine's journal came at least once: it knows whether Air's adapter was ever up.
    journal_read: bool,
    /// The open tab's and torrent's save, waiting for the clicks to rest (`note_open`).
    last_save: Option<Task<()>>,
    /// The torrent selected because it was at the last exit, until another one is.
    remembered: Option<String>,
    /// The free space of the download folder's disk, for the line over the empty Intake
    /// (`free_space_of`): the folder asked about, the answer once it came, when it was asked.
    free: Option<(String, Option<u64>, std::time::Instant)>,
    /// The remembered folder of the add dialogs and whether it was there at the last look
    /// (`check_add_folder`).
    add_folder_there: Option<(String, bool)>,
    /// Torrents of qBittorrent on this computer that are not here yet, for the line over the
    /// empty Intake (`qb_waiting`), and when it was asked.
    qb_fresh: Option<(usize, std::time::Instant)>,
}

impl EventEmitter<UiEvent> for AppModel {}
impl EventEmitter<RaisePanel> for AppModel {}

impl AppModel {
    pub fn new_with_prefs(
        backend: Arc<dyn Backend>,
        prefs: Prefs,
        prefs_path: Option<PathBuf>,
        start: StartOptions,
        cx: &mut Context<Self>,
    ) -> Self {
        let remote_saved = !backend.remote().servers().0.is_empty();
        let mut prefs = prefs;
        if backend.is_demo() && prefs.recent_folders.is_empty() {
            prefs.recent_folders = crate::api::demo::recent_folders();
        }
        let mut m = AppModel {
            backend,
            snap: None,
            history: None,
            events: Vec::new(),
            journal_rev: 0,
            events_rev: None,
            daily: Vec::new(),
            daily_archive: Default::default(),
            given: Default::default(),
            app: None,
            confirmed_app: None,
            app_in_flight: false,
            app_dirty: false,
            pending_app_what: String::new(),
            app_sent: Vec::new(),
            app_waiting: Vec::new(),
            engine_edits: Vec::new(),
            engine_edit_id: 0,
            engine_turn: [None, None],
            log_lines: Vec::new(),
            rss_rev: 0,
            rss_start: None,
            rss_like: None,
            stats_hover: None,
            gate_folder_name: None,
            gate_folder: None,
            gate_names: None,
            settings_start: None,
            mode: start.mode.or(prefs.last.tab).unwrap_or(Kind::Intake),
            stats_open: false,
            selected: PerKind::default(),
            details: None,
            details_tab: None,
            reveal_row: None,
            search: String::new(),
            brush: None,
            shares: None,
            trends: Vec::new(),
            chart_turn: 0,
            gate: None,
            gate_apart: false,
            inbox: Vec::new(),
            gate_at: 1,
            prefs_unsaved: false,
            settings_open: false,
            settings_section: SettingsSection::General,
            palette_open: false,
            keys_open: false,
            removing: None,
            remove_ticked: false,
            picked: Vec::new(),
            files_picked: None,
            range_anchor: None,
            filter: PerKind::default(),
            merged_filter: Filter::All,
            view: start.view.unwrap_or(prefs.layout.tablo.view),
            side_open: false,
            logs_open: false,
            rss_open: false,
            search_open: false,
            remote_open: false,
            remote_saved,
            search_words: None,
            added_links: HashMap::new(),
            fetched_links: HashMap::new(),
            create_open: false,
            create_path: None,
            details_called: 0,
            fixes_open: false,
            fixes_hidden: false,
            fixes_at: Rc::default(),
            fixes_shut_at: None,
            run_unix: unix_now(),
            plugins_open: false,
            add_peers_for: None,
            session_stats_open: false,
            space_open: false,
            month_picture: None,
            space_disk: None,
            low: false,
            health_open: false,
            editing: None,
            edit_limits: false,
            speeds: None,
            replacing_trackers: None,
            settings_file: None,
            settings_file_turn: 0,
            imported: 0,
            logs_events: false,
            journal_focus: None,
            events_focus: None,
            toasts: Vec::new(),
            next_toast: 0,
            toast_clock: Default::default(),
            gone: Vec::new(),
            countdown: None,
            after_toast: None,
            lost_toast: None,
            picking_look: false,
            pane_tab: prefs.layout.classic.pane_tab,
            panel_tab: DetailsTab::Overview,
            pane_folded: false,
            rename_wanted: None,
            achievements: Vec::new(),
            achievements_open: false,
            achievements_focus: None,
            achievements_shown: HashSet::new(),
            prefs,
            prefs_path,
            start: Some(start),
            layout_save: None,
            shown: true,
            grown: Vec::new(),
            grown_toast: None,
            win: Default::default(),
            update: Default::default(),
            update_watch: Default::default(),
            news: None,
            journal_read: false,
            last_save: None,
            remembered: None,
            free: None,
            add_folder_there: None,
            qb_fresh: None,
        };
        m.win.locked = m.prefs.locked;
        m.check_add_folder(cx);
        // A change still waiting for its save is written before the app goes.
        cx.on_app_quit(|m: &mut AppModel, cx| {
            if m.layout_save.take().is_some() {
                m.save_prefs(cx);
            }
            if m.last_save.take().is_some() {
                m.save_last_open();
            }
            std::future::ready(())
        })
        .detach();
        // Whatever changes the tab or the selection tells the model's watchers.
        cx.observe_self(Self::note_open).detach();
        m.connect(cx);
        m
    }

    /// The engine, for calls: `model.act(what, model.backend().set_paused(h, true), cx)`.
    pub fn backend(&self) -> Arc<dyn Backend> {
        self.backend.clone()
    }

    pub fn is_demo(&self) -> bool {
        self.backend.is_demo()
    }

    // ---- reading ---------------------------------------------------------------------------

    /// The torrents of a tab, in the engine's order.
    pub fn torrents_of(&self, kind: Kind) -> Vec<&Torrent> {
        self.snap
            .as_deref()
            .map(|s| s.torrents.iter().filter(|t| t.kind == kind).collect())
            .unwrap_or_default()
    }

    pub fn torrent(&self, hash: &str) -> Option<&Torrent> {
        self.snap
            .as_deref()?
            .torrents
            .iter()
            .find(|t| t.info_hash == hash)
    }

    /// The tab a torrent is in, for `present::event_for`.
    pub fn kind_of(&self, hash: &str) -> Option<Kind> {
        self.torrent(hash).map(|t| t.kind)
    }

    /// The torrent of the open drawer.
    pub fn details_torrent(&self) -> Option<&Torrent> {
        self.torrent(self.details.as_deref()?)
    }

    // ---- engine calls ---------------------------------------------------------------------

    /// Runs an engine call; a failure becomes the toast "`what`: reason." (like `act` of
    /// store.ts). `what` reads like "Couldn't pause": pass `L(..)`. Detach the task unless
    /// you await its answer.
    pub fn act<T: Send + 'static>(
        &mut self,
        what: impl Into<String>,
        call: Call<T>,
        cx: &mut Context<Self>,
    ) -> Task<Option<T>> {
        let what = what.into();
        cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match call.await {
                Ok(v) => Some(v),
                Err(e) => {
                    let _ = this.update(cx, |m, cx| m.failed(&what, &e, cx));
                    None
                }
            },
        )
    }

    /// The toast of a failed call: "Couldn't …: reason." and, where the reason is known, what
    /// to do about it.
    pub fn failed(&mut self, what: &str, e: &anyhow::Error, cx: &mut Context<Self>) {
        self.toast(failed_text(what, e), ToastTone::Error, None, None, cx);
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        let b = self.backend.clone();
        let rx = b.events();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let first =
                futures::future::try_join4(
                    b.snapshot(),
                    b.history(ChartSpan::HalfHour),
                    b.app_settings(),
                    b.logs(),
                )
                .await;
            let ok = this.update(cx, |m, cx| match first {
                Ok((snap, history, app, logs)) => m.connected(snap, history, app, logs, cx),
                Err(e) => {
                    let why = crate::present::after_colon(&crate::present::engine_text(&format!(
                        "{e:#}"
                    )));
                    let text = Lf!("The engine did not answer: {why}", "Движок не ответил: {why}");
                    m.toast(text, ToastTone::Error, Some(0), None, cx);
                }
            });
            if ok.is_err() {
                return;
            }
            while let Ok(ev) = rx.recv().await {
                if this.update(cx, |m, cx| m.on_event(ev, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // Daily totals change slowly: once a minute is enough.
        let b = self.backend.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
                let Ok(daily) = b.daily().await else { continue };
                let told = this.update(cx, |m, cx| {
                    m.set_daily(daily, cx);
                    m.load_trends(cx);
                });
                if told.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn connected(
        &mut self,
        snap: Snapshot,
        history: History,
        app: AppSettings,
        logs: Vec<LogLine>,
        cx: &mut Context<Self>,
    ) {
        let rev = snap.events_rev;
        if snap.link.is_up() {
            self.note_air_worked();
        }
        self.snap = Some(Arc::new(snap));
        self.settle_mode();
        self.history = Some(history);
        self.load_trends(cx);
        crate::format::set_eta_seconds(app.eta_seconds);
        self.app = Some(app.clone());
        // Locked when it last closed, and there is no password any more: nothing to ask for.
        if self.prefs.locked && app.behaviour.lock_hash.is_none() {
            crate::views::session_ctl::set_locked(self, false, cx);
        }
        self.confirmed_app = Some(app);
        self.log_lines = logs;
        if let Some(copy) = self.backend.damaged_settings() {
            self.tell_damaged(copy, cx);
        }
        self.refresh_events(rev, cx);
        let daily = self.backend.daily();
        let what = L(
            "Couldn't load the daily history",
            "Не удалось загрузить историю по дням",
        );
        let task = self.act(what, daily, cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Some(daily) = task.await {
                let _ = this.update(cx, |m, cx| m.set_daily(daily, cx));
            }
        })
        .detach();
        self.load_achievements(cx);
        let update = self.backend.update_view();
        self.take_update(update, cx);
        if let Some(start) = self.start.take() {
            // What the command line asks to show comes before what was open last time.
            let plain = start == StartOptions::default() || self.win.locked;
            // Nothing opens under the lock.
            if !self.win.locked {
                self.apply_start(start, cx);
            }
            if plain {
                self.restore_selected();
                self.reopen_after_update(cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn on_event(&mut self, ev: BackendEvent, cx: &mut Context<Self>) {
        match ev {
            BackendEvent::Snapshot(s) => {
                self.tell_watched(cx);
                if s.link.is_up() {
                    self.note_air_worked();
                }
                // A refresh interval longer than the engine's (Advanced): the graph keeps
                // every second, the figures of the window wait. What a command changed does
                // not: a switch would stand still under the pointer, and the next edit would
                // be built on the old settings and put them back.
                let every = self.app.as_ref().map_or(
                    bolttorrent_services::behaviour::DEFAULT_REFRESH_MS,
                    |a| a.behaviour.refresh_ms,
                );
                let news = self
                    .snap
                    .as_deref()
                    .is_none_or(|old| crate::views::session_ctl::tells_news(old, &s));
                let due = crate::views::session_ctl::take_snapshot(
                    &mut self.win.snap_at,
                    every,
                    std::time::Instant::now(),
                );
                if !news && !due {
                    self.settle_engine_edits();
                    self.note_trends(&s, cx);
                    self.history = with_sample(self.history.take(), &s);
                    return;
                }
                crate::format::set_eta_seconds(self.app.as_ref().is_some_and(|a| a.eta_seconds));
                self.note_trends(&s, cx);
                self.history = with_sample(self.history.take(), &s);
                if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
                    tray.set_speeds(s.down_bps, s.up_bps);
                    tray.set_snapshot(&s);
                }
                if self.events_rev != Some(s.events_rev) {
                    self.refresh_events(s.events_rev, cx);
                }
                // The adapter went while the window watched: say so, and where another one is
                // chosen if it does not come back by itself.
                if self.snap.as_deref().is_some_and(|o| o.link.is_up())
                    && matches!(s.link, Link::Waiting { .. })
                {
                    self.adapter_lost(s.link.adapter().to_owned(), cx);
                } else if s.link.is_up()
                    && let Some(id) = self.lost_toast.take()
                {
                    // It is back: the word of its loss is not true any more.
                    self.dismiss(id, cx);
                }
                self.tell_parts_gone(&s, cx);
                self.drop_missing_targets(&s);
                let was = self.merged();
                if let Some(old) = self.snap.as_deref() {
                    self.grown.extend(crate::miles::grown(old, &s));
                }
                self.snap = Some(s);
                self.settle_hidden_fixes();
                self.tell_grown(cx);
                self.settle_mode();
                self.relist(was);
                self.settle_engine_edits();
                self.update_alone(cx);
            }
            BackendEvent::Log(lines) => {
                self.log_lines.extend(lines);
                if self.log_lines.len() > LOG_LINES {
                    let extra = self.log_lines.len() - LOG_LINES;
                    self.log_lines.drain(..extra);
                }
            }
            BackendEvent::RssChanged => self.rss_rev += 1,
            BackendEvent::Opened(items) => self.opened_with(&items, cx),
            BackendEvent::DiskGuardPaused(volume) => {
                let text = Lf!(
                    "Low disk space. Downloads paused on {volume}",
                    "Мало места. Приостановлены загрузки на диске {volume}",
                );
                let disk = crate::views::fixes::disk_of(&volume);
                let free = ToastAction {
                    label: L("Free up space", "Освободить место").to_owned(),
                    run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                        m.open_space(Some(disk.clone()), cx)
                    }),
                };
                self.toast(text, ToastTone::Error, None, Some(free), cx);
            }
            BackendEvent::AfterDone { action, seconds } => self.countdown(action, seconds, cx),
            BackendEvent::AfterDoneOver => {
                if let Some(id) = self.countdown.take() {
                    self.dismiss(id, cx);
                }
                // The saved ones too: the same choice made again differs from them.
                for app in [&mut self.app, &mut self.confirmed_app].into_iter().flatten() {
                    app.after_done = AfterDone::Nothing;
                }
                cx.notify();
            }
            BackendEvent::AfterDoneCancelled => {
                let mut was = None;
                if let Some(id) = self.countdown.take() {
                    was = self.toasts.iter().find(|t| t.id == id).and_then(|t| t.power);
                    self.dismiss(id, cx);
                }
                self.toast(
                    if was == Some(AfterDone::Quit) {
                        L(
                            "Countdown cancelled. BoltTorrent stays open.",
                            "Отсчёт отменён. BoltTorrent останется открытым.",
                        )
                    } else {
                        L(
                            "Countdown cancelled. The computer will stay on.",
                            "Отсчёт отменён. Компьютер останется включённым.",
                        )
                    },
                    ToastTone::Info,
                    None,
                    None,
                    cx,
                );
            }
            BackendEvent::Achievements(list) => self.set_achievements(list, cx),
            BackendEvent::Update(v) => self.take_update(*v, cx),
        }
        cx.notify();
    }

    /// A torrent can disappear while a question is open. An empty dialog draws nothing,
    /// but would keep blocking shortcuts and could even reopen on a later add of the hash.
    fn drop_missing_targets(&mut self, s: &Snapshot) {
        let here = |h: &String| s.torrents.iter().any(|t| &t.info_hash == h);
        if self.details.as_ref().is_some_and(|h| !here(h)) {
            self.details = None;
            self.details_tab = None;
        }
        if self.add_peers_for.as_ref().is_some_and(|h| !here(h)) {
            self.add_peers_for = None;
        }
        if !self.picked.is_empty()
            || self.removing.is_some()
            || self.editing.is_some()
            || self.replacing_trackers.is_some()
        {
            let live: HashSet<_> = s.torrents.iter().map(|t| &t.info_hash).collect();
            self.picked.retain(|h| live.contains(h));
            for dialog in [&mut self.removing, &mut self.editing, &mut self.replacing_trackers] {
                if let Some(hashes) = dialog {
                    hashes.retain(|h| live.contains(h));
                    if hashes.is_empty() {
                        *dialog = None;
                    }
                }
            }
        }
        // A newly added torrent may be selected before its first snapshot arrives.
        for kind in [Kind::Air, Kind::Intake] {
            if self
                .selected
                .get(kind)
                .as_ref()
                .is_some_and(|h| !here(h) && self.torrent(h).is_some())
            {
                *self.selected.get_mut(kind) = if self.merged() || kind == self.mode {
                    self.picked.first().cloned()
                } else {
                    None
                };
            }
        }
        if self.range_anchor.as_ref().is_some_and(|h| !here(h)) {
            self.range_anchor = None;
        }
    }

    fn countdown(&mut self, action: AfterDone, seconds: u64, cx: &mut Context<Self>) {
        let text = power_message(action, seconds);
        let cancel = ToastAction {
            label: L("Cancel", "Отменить").to_owned(),
            run: Rc::new(|m: &mut AppModel, cx: &mut Context<AppModel>| {
                let call = m.backend.cancel_after_done();
                m.act(L("Couldn't cancel", "Не удалось отменить"), call, cx)
                    .detach();
            }),
        };
        if let Some(id) = self.countdown.take() {
            self.dismiss(id, cx);
        }
        let id = self.toast(
            text,
            ToastTone::Info,
            Some(seconds.min(u32::MAX as u64) as u32),
            Some(cancel),
            cx,
        );
        self.countdown = Some(id);
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.power = Some(action);
        }
    }

    // ---- incoming files and links ------------------------------------------------------------

    /// Dropped paths, pasted text or command-line items for the add dialog. Under the lock
    /// they wait for the password.
    pub fn take_incoming(&mut self, items: &[String], cx: &mut Context<Self>) {
        if self.win.locked {
            use crate::views::session_ctl::{Held, hold};
            if !items.is_empty() {
                hold(self, Held::Items(items.to_vec()), cx);
            }
            return;
        }
        let sources: Vec<Source> = items.iter().filter_map(|s| source_of(s)).collect();
        if sources.is_empty() {
            if !items.is_empty() {
                self.toast(
                    L(
                        "Drop a .torrent file or a magnet link",
                        "Перетащите .torrent-файл или magnet-ссылку",
                    ),
                    ToastTone::Info,
                    None,
                    None,
                    cx,
                );
            }
            return;
        }
        // What comes while the dialog is open joins what is in it.
        let kind = self.gate.as_ref().map_or(self.mode, |g| g.kind);
        self.receive_as(kind, sources, cx);
    }

    /// Files or links to add to the open tab's network.
    pub fn receive(&mut self, sources: Vec<Source>, cx: &mut Context<Self>) {
        self.receive_as(self.mode, sources, cx);
    }

    /// `receive` for a network chosen otherwise (the half of the window they were dropped on).
    pub fn receive_as(&mut self, kind: Kind, sources: Vec<Source>, cx: &mut Context<Self>) {
        let kind = self.open_kind(kind);
        // The dialog opened by hand asks for a torrent: this is it.
        let asked = self.gate.as_ref().is_some_and(|g| g.source.is_none());
        if !asked && crate::views::dialogs::quick::skips_dialog(self, kind) {
            // "Show the add dialog" is off: straight to the list with the defaults.
            crate::views::dialogs::quick::add_now(self, sources, cx);
            return;
        }
        self.ask_about(kind, sources, cx);
    }

    /// The add dialog about these, whatever the settings say of showing it. Downloads are a list
    /// in one dialog; what goes into Air is asked about one after another, for each has a folder
    /// of its own to show.
    pub fn ask_about(&mut self, kind: Kind, sources: Vec<Source>, cx: &mut Context<Self>) {
        let kind = self.open_kind(kind);
        let fresh = self.gate.is_none();
        self.place_gate(fresh, cx);
        if fresh {
            self.uncover_gate();
            self.check_add_folder(cx);
        }
        for source in sources {
            // Opened twice (a double click on the same file): once in the dialog is enough.
            // The dialog would not notice that the next one, equal to the last, is another.
            let next = Gate {
                kind,
                source: Some(source.clone()),
            };
            if self.gate.as_ref() == Some(&next) || self.inbox.contains(&(kind, source.clone())) {
                continue;
            }
            match &mut self.gate {
                Some(g) if g.source.is_none() => *g = next,
                Some(_) => self.inbox.push((kind, source)),
                None => {
                    self.gate_at = 1;
                    self.gate = Some(next);
                }
            }
        }
        cx.notify();
    }

    /// The torrents the add dialog is about: a download and the ones that came with it or after
    /// it, or one for Air.
    pub fn gate_sources(&self) -> impl Iterator<Item = &Source> {
        let downloads = self.gate.as_ref().is_some_and(|g| g.kind == Kind::Intake);
        let first = self.gate.as_ref().and_then(|g| g.source.as_ref());
        let rest = self.inbox.iter().filter(move |(k, _)| downloads && *k == Kind::Intake);
        first.into_iter().chain(rest.map(|(_, s)| s))
    }

    /// These torrents of the add dialog are dealt with: the rest stays in it (what came while they
    /// were being added too), and with none left it goes. For Air the next one's turn comes.
    pub fn leave_gate(&mut self, done: &[Source], cx: &mut Context<Self>) {
        self.inbox.retain(|(k, s)| *k != Kind::Intake || !done.contains(s));
        let Some(gate) = self.gate.as_mut() else {
            return;
        };
        if gate.kind != Kind::Intake {
            if gate.source.as_ref().is_some_and(|s| done.contains(s)) {
                self.open_gate(None, cx);
            }
            return;
        }
        if gate.source.as_ref().is_some_and(|s| done.contains(s)) {
            let next = self.inbox.iter().position(|(k, _)| *k == Kind::Intake);
            match next {
                Some(i) => gate.source = Some(self.inbox.remove(i).1),
                None => return self.open_gate(None, cx),
            }
        }
        cx.notify();
    }

    /// The dialog goes back to its first page: the link in it was wrong.
    pub fn ask_again(&mut self, cx: &mut Context<Self>) {
        if let Some(gate) = &mut self.gate {
            gate.source = None;
            cx.notify();
        }
    }

    /// Closes the add dialog and forgets what waits behind it.
    pub fn cancel_all_gates(&mut self, cx: &mut Context<Self>) {
        self.inbox.clear();
        self.open_gate(None, cx);
    }

    // ---- UI state (store.ts setters) -----------------------------------------------------

    fn set_daily(&mut self, daily: DailyHistory, cx: &mut Context<Self>) {
        self.daily = daily.days;
        self.daily_archive = daily.archive;
        self.given = Arc::new(daily.given);
        cx.notify();
    }

    /// The main window came on screen or left it. Back on screen, the views draw what came
    /// in meanwhile.
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown != shown {
            self.shown = shown;
            self.tell_watched(cx);
            self.set_toast_clock(cx);
            if shown {
                // What was earned meanwhile is greeted now.
                let list = std::mem::take(&mut self.achievements);
                self.set_achievements(list, cx);
                self.tell_grown(cx);
                cx.notify();
            }
        }
    }

    /// Opens or closes the add dialog. The downloads in it go with it; what waits for its turn
    /// behind it (Air's come one by one) opens then.
    pub fn open_gate(&mut self, gate: Option<Gate>, cx: &mut Context<Self>) {
        if self.gate_apart
            && self.gate.is_some()
            && let Some(g) = &gate
        {
            // At work in a window of its own: what is asked for in this one joins it there.
            return match g.source.clone() {
                Some(source) => self.ask_about(g.kind, vec![source], cx),
                None => self.place_gate(false, cx),
            };
        }
        let fresh = gate.is_some() || self.gate.is_none();
        if self.gate.as_ref().is_some_and(|g| g.kind == Kind::Intake) {
            self.inbox.retain(|(k, _)| *k != Kind::Intake);
        }
        self.gate = match gate {
            None if !self.inbox.is_empty() => {
                let (kind, source) = self.inbox.remove(0);
                self.gate_at += 1;
                Some(Gate {
                    kind,
                    source: Some(source),
                })
            }
            g => {
                self.gate_at = 1;
                g.map(|g| Gate {
                    kind: self.open_kind(g.kind),
                    ..g
                })
            }
        };
        if self.gate.is_some() {
            if fresh {
                self.place_gate(true, cx);
            }
            self.uncover_gate();
            self.check_add_folder(cx);
        }
        cx.notify();
    }

    /// The add dialog comes: what is drawn over it (`AppView`) goes. Under one of these it would be
    /// a darker window that has the keys, where Enter starts a download nobody sees. What is asked
    /// from the dialog itself («Освободить место») comes after it, and stays over it.
    fn uncover_gate(&mut self) {
        if self.gate_apart {
            return;
        }
        self.space_open = false;
        self.month_picture = None;
        self.achievements_open = false;
        self.achievements_focus = None;
        self.palette_open = false;
        self.keys_open = false;
    }

    /// Something stands over the add dialog and has the keys: what it was asked from there, or a
    /// question, which waits for its answer over everything.
    pub fn gate_covered(&self) -> bool {
        self.win.confirm.is_some()
            || self.palette_open
            || self.achievements_open
            || self.month_picture.is_some()
            || self.space_open
    }

    /// A torrent handed to BoltTorrent was added without the dialog (`dialogs::quick`): it takes
    /// the selection from the one only remembered from the last run, not from the user's own.
    pub fn show_added(&mut self, hash: String, cx: &mut Context<Self>) {
        if self.remembered.take().is_some() && self.mode == Kind::Intake {
            self.select(Some(hash), cx);
        }
    }

    fn open_network_at(&mut self, row: &str, cx: &mut Context<Self>) {
        self.open_settings_at(SettingsSection::Network, row, cx);
    }
}

/// Now, in unix seconds.
pub fn unix_now() -> u64 {
    crate::clock::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A dropped path, pasted text or command-line item as something to add.
pub fn source_of(item: &str) -> Option<Source> {
    let s = item.trim();
    let lower = s.to_lowercase();
    if lower.starts_with("magnet:?") {
        return Some(Source::Magnet(s.to_owned()));
    }
    if (lower.starts_with("http://") || lower.starts_with("https://"))
        && !s.contains(char::is_whitespace)
    {
        return Some(Source::Url(s.to_owned()));
    }
    if lower.ends_with(".torrent") {
        return Some(Source::File(s.to_owned()));
    }
    None
}

/// Appends the snapshot's one-second sample to the local copy of the history.
pub fn with_sample(h: Option<History>, s: &Snapshot) -> Option<History> {
    let Some(smp) = s.sample else { return h };
    let mut h = h?;
    // The clock was set back: the engine moved what it has along, and so does this copy.
    if smp.at_unix + 5 < h.end_unix {
        h.end_unix = smp.at_unix.saturating_sub(1);
    }
    if smp.at_unix <= h.end_unix {
        return Some(h);
    }
    // No history yet: start from this second instead of padding half an hour with zeros.
    if h.up.is_empty() {
        return Some(History {
            end_unix: smp.at_unix,
            step: 1,
            secs: vec![1],
            up: vec![smp.up],
            air_up: vec![smp.air_up],
            down: vec![smp.down],
            disk: vec![smp.disk],
            ..History::default()
        });
    }
    let gap = ((smp.at_unix - h.end_unix) as usize).min(SPAN);
    let grow = |a: &mut Vec<u64>, v: u64| {
        a.extend(std::iter::repeat_n(0, gap - 1));
        a.push(v);
        if a.len() > SPAN {
            a.drain(..a.len() - SPAN);
        }
    };
    // Seconds without news for over a minute: the computer slept through them.
    let ran = u32::from(gap <= 60);
    h.secs.extend(std::iter::repeat_n(ran, gap - 1));
    h.secs.push(1);
    let over = h.secs.len().saturating_sub(SPAN);
    h.secs.drain(..over);
    grow(&mut h.up, smp.up);
    grow(&mut h.air_up, smp.air_up);
    grow(&mut h.down, smp.down);
    grow(&mut h.disk, smp.disk);
    h.end_unix = smp.at_unix;
    Some(h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Backend, demo::DemoBackend};

    #[test]
    fn links_and_files_become_sources() {
        assert_eq!(
            source_of(" magnet:?xt=urn:btih:abc "),
            Some(Source::Magnet("magnet:?xt=urn:btih:abc".into()))
        );
        assert_eq!(
            source_of("https://example.org/a.torrent"),
            Some(Source::Url("https://example.org/a.torrent".into()))
        );
        assert_eq!(
            source_of("C:\\x\\Ubuntu.TORRENT"),
            Some(Source::File("C:\\x\\Ubuntu.TORRENT".into()))
        );
        assert_eq!(source_of("hello"), None);
    }

    #[test]
    fn samples_extend_the_history() {
        let demo = DemoBackend::without_clock(Default::default());
        let h = futures::executor::block_on(demo.history(ChartSpan::HalfHour)).unwrap();
        demo.tick();
        demo.tick();
        let s = futures::executor::block_on(demo.snapshot()).unwrap();
        let h2 = with_sample(Some(h.clone()), &s).unwrap();
        assert_eq!(h2.end_unix, h.end_unix + 2);
        assert_eq!((h2.up.len(), h2.secs.len()), (SPAN, SPAN));
        // The skipped second is a zero, the new one is the sample.
        assert_eq!(h2.up[SPAN - 2], 0);
        assert_eq!(h2.up[SPAN - 1], s.sample.unwrap().up);
        assert_eq!(h2.air_up[SPAN - 1], s.sample.unwrap().air_up);
        assert!(h2.air_up[SPAN - 1] < h2.up[SPAN - 1], "Intake seeds too");

        // The clock was three hours fast and was corrected: the graph goes on.
        let fast = History {
            end_unix: h2.end_unix + 3 * 3600,
            ..h2.clone()
        };
        let h3 = with_sample(Some(fast), &s).unwrap();
        assert_eq!(h3.end_unix, h2.end_unix);
        assert_eq!(h3.up[..SPAN - 1], h2.up[1..]);
        // An old sample changes nothing.
        assert_eq!(with_sample(Some(h2.clone()), &s), Some(h2));
    }
}
