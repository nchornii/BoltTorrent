//! The window's state: ui/src/app/store.ts as one GPUI entity. It holds what the engine said
//! (snapshot, history, events, daily totals, app settings, log lines) and the state of the UI
//! (tab, selection, filters, open dialogs, toasts). Views read it and change it through its
//! methods; engine calls go through `act`, which turns a failure into a toast.

use std::{
    collections::{HashMap, HashSet, VecDeque},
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
    i18n::{L, Lang, lang},
    layout::{Column, Layout, Panel},
    miles::{Grown, Rank},
    prefs::{JournalCleared, JournalKey, LastOpen, Look, Prefs},
    tabs::{TabId, Tabs},
};

/// Seconds of history the hero shows: half an hour.
pub const SPAN: usize = 1800;
/// Log lines kept for the log window.
const LOG_LINES: usize = 2000;

/// Which changes of the engine's settings go one after another: the engine runs calls side by
/// side, and the older of two could land last. The options go apart from the rest, because a
/// blocklist behind a slow address may take minutes to load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Settings,
    Options,
}

/// The answer to a change sent: whether it was saved. May be left unread.
pub struct Saving(oneshot::Receiver<bool>);

impl Saving {
    pub async fn ok(self) -> bool {
        self.0.await.unwrap_or(false)
    }
}

/// A change of the engine's settings no snapshot shows yet (`AppModel::engine_now`).
struct EngineEdit {
    id: u64,
    lane: Lane,
    shown: Box<dyn Fn(&mut EngineSettings)>,
    /// Snapshots that came since the engine took it; None while it is on its way.
    seen: Option<u8>,
}

/// A change the engine took stays on top of the snapshots for at most this many: by then they
/// have it, or the engine tidied what was typed.
const EDIT_SNAPSHOTS: u8 = 4;

/// What a download received in each of the last 30 minutes. The engine keeps per-minute counts
/// of uploads only, so the window counts this itself, from the bytes the download had at each
/// snapshot: it knows the minutes since it opened (or since the download came), no earlier.
#[derive(Clone, Debug, Default)]
pub struct Received {
    /// The bytes at the last snapshot; none before the first.
    had: Option<u64>,
    /// The minute (unix / 60) the last bucket is for.
    minute: u64,
    /// Oldest first, at most 30; the last is the minute that runs now.
    buckets: VecDeque<u64>,
}

impl Received {
    /// The download had `had` bytes at `now`; only a download that is fetching counts (a check
    /// rereads what was already there).
    pub fn note(&mut self, had: u64, now: u64, fetching: bool) {
        let minute = now / 60;
        if self.buckets.is_empty() {
            self.minute = minute;
            self.buckets.push_back(0);
        }
        while self.minute < minute {
            self.minute += 1;
            self.buckets.push_back(0);
            if self.buckets.len() > 30 {
                self.buckets.pop_front();
            }
        }
        if let (true, Some(before), Some(last)) = (fetching, self.had, self.buckets.back_mut())
            && had > before
        {
            *last += had - before;
        }
        self.had = Some(had);
    }

    /// The last 30 minutes at `now`, oldest first (0 where nothing came or nothing was
    /// counted), and how many of them were counted.
    pub fn minutes(&self, now: u64) -> (Vec<u64>, usize) {
        let idle = (now / 60).saturating_sub(self.minute) as usize;
        let mut v: Vec<u64> = self.buckets.iter().copied().collect();
        v.extend(std::iter::repeat_n(0, idle.min(30)));
        let counted = v.len().min(30);
        if v.len() > 30 {
            v.drain(..v.len() - 30);
        }
        let mut out = vec![0; 30 - v.len()];
        out.extend(v);
        (out, counted)
    }
}

/// One value per tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PerKind<T> {
    pub air: T,
    pub intake: T,
}

impl<T> PerKind<T> {
    pub fn get(&self, k: Kind) -> &T {
        match k {
            Kind::Air => &self.air,
            Kind::Intake => &self.intake,
        }
    }

    pub fn get_mut(&mut self, k: Kind) -> &mut T {
        match k {
            Kind::Air => &mut self.air,
            Kind::Intake => &mut self.intake,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    #[default]
    State,
    Name,
    Speed,
    Size,
    Progress,
    Added,
    Ratio,
    /// A column of the table that the menu «Сортировка» has no line of its own for.
    Col(Column),
}

/// The order of one of Tablo's lists: by what, and whether turned round (the smallest first, the
/// names from the end).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, serde::Serialize, serde::Deserialize)]
pub struct Order {
    pub by: SortKey,
    #[serde(default)]
    pub turned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    #[default]
    Rows,
    Table,
}

/// All, or one group of states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Active,
    Waiting,
    Done,
    Attention,
}

/// The tabs of the details (`--tab 1..6`, in the order of `ALL`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DetailsTab {
    #[default]
    Overview,
    Files,
    Peers,
    Trackers,
    Options,
    /// The torrent's story by day: copies, adapter drops, tracker errors, spells of uploading.
    Journal,
    /// HTTP sources (web seeds), Intake only.
    Sources,
}

impl DetailsTab {
    /// The order of `--tab` (Journal came last, so the old numbers still mean the same tabs).
    pub const ALL: [DetailsTab; 7] = [
        DetailsTab::Overview,
        DetailsTab::Files,
        DetailsTab::Peers,
        DetailsTab::Trackers,
        DetailsTab::Options,
        DetailsTab::Journal,
        DetailsTab::Sources,
    ];
    /// The order on screen.
    pub const SHOWN: [DetailsTab; 7] = [
        DetailsTab::Overview,
        DetailsTab::Journal,
        DetailsTab::Peers,
        DetailsTab::Trackers,
        DetailsTab::Sources,
        DetailsTab::Files,
        DetailsTab::Options,
    ];
}

/// The tabs of Classic's bottom pane, in their order. The last one is kept in the layout
/// (`layout.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaneTab {
    #[default]
    General,
    Trackers,
    Peers,
    Files,
    Speed,
    Options,
    Journal,
    /// HTTP sources (web seeds).
    Sources,
}

impl PaneTab {
    pub const ALL: [PaneTab; 8] = [
        PaneTab::General,
        PaneTab::Journal,
        PaneTab::Trackers,
        PaneTab::Peers,
        PaneTab::Sources,
        PaneTab::Files,
        PaneTab::Speed,
        PaneTab::Options,
    ];

    /// Where a request for a drawer tab lands in the pane.
    pub fn of(t: DetailsTab) -> PaneTab {
        match t {
            DetailsTab::Overview => PaneTab::General,
            DetailsTab::Files => PaneTab::Files,
            DetailsTab::Peers => PaneTab::Peers,
            DetailsTab::Trackers => PaneTab::Trackers,
            DetailsTab::Options => PaneTab::Options,
            DetailsTab::Journal => PaneTab::Journal,
            DetailsTab::Sources => PaneTab::Sources,
        }
    }
}

/// The sections of Settings, in their canonical order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    General,
    Appearance,
    Layout,
    Notifications,
    Downloads,
    Speed,
    Connections,
    Network,
    Privacy,
    Search,
    Rss,
    Access,
    Advanced,
    Keys,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 14] = [
        SettingsSection::General,
        SettingsSection::Appearance,
        SettingsSection::Layout,
        SettingsSection::Notifications,
        SettingsSection::Downloads,
        SettingsSection::Speed,
        SettingsSection::Connections,
        SettingsSection::Network,
        SettingsSection::Privacy,
        SettingsSection::Search,
        SettingsSection::Rss,
        SettingsSection::Access,
        SettingsSection::Advanced,
        SettingsSection::Keys,
    ];

    pub fn key(self) -> &'static str {
        match self {
            SettingsSection::General => "general",
            SettingsSection::Appearance => "appearance",
            SettingsSection::Layout => "layout",
            SettingsSection::Notifications => "notifications",
            SettingsSection::Downloads => "downloads",
            SettingsSection::Speed => "speed",
            SettingsSection::Connections => "connections",
            SettingsSection::Network => "network",
            SettingsSection::Privacy => "privacy",
            SettingsSection::Search => "search",
            SettingsSection::Rss => "rss",
            SettingsSection::Access => "access",
            SettingsSection::Advanced => "advanced",
            SettingsSection::Keys => "keys",
        }
    }

    pub fn parse(s: &str) -> Option<SettingsSection> {
        let lower = s.trim().to_ascii_lowercase();
        match lower.as_str() {
            "windows" | "behaviour" | "behavior" => Some(SettingsSection::General),
            "folders" => Some(SettingsSection::Downloads),
            "schedule" => Some(SettingsSection::Speed),
            "logs" | "log" => Some(SettingsSection::Advanced),
            other => Self::ALL.into_iter().find(|x| x.key() == other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::General => L("General", "Общие"),
            SettingsSection::Appearance => L("Appearance", "Оформление"),
            SettingsSection::Layout => L("Layout", "Раскладка"),
            SettingsSection::Notifications => L("Notifications", "Уведомления"),
            SettingsSection::Downloads => L("Downloads", "Загрузки"),
            SettingsSection::Speed => L("Speed", "Скорость"),
            SettingsSection::Connections => L("Connections", "Соединения"),
            SettingsSection::Network => L("Network", "Сеть"),
            SettingsSection::Privacy => L("Privacy", "Приватность"),
            SettingsSection::Search => L("Search", "Поиск"),
            SettingsSection::Rss => L("RSS", "RSS"),
            SettingsSection::Access => L("Access", "Доступ"),
            SettingsSection::Advanced => L("Advanced", "Дополнительно"),
            SettingsSection::Keys => L("Shortcuts", "Клавиши"),
        }
    }
}

/// A stretch of the hero's graph picked with the mouse (unix seconds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Brush {
    pub from: u64,
    pub to: u64,
}

/// The add dialog: the tab it adds to and what it adds (None: it asks for a file or link).
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    pub kind: Kind,
    pub source: Option<Source>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Ok,
    Error,
}

/// What a toast's button does.
pub type ToastRun = Rc<dyn Fn(&mut AppModel, &mut Context<AppModel>)>;

/// A button on a toast ("Cancel" of the after-done countdown).
#[derive(Clone)]
pub struct ToastAction {
    pub label: String,
    pub run: ToastRun,
}

/// The dialog of the settings file (`dialogs::settings_file`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsFile {
    Export,
    /// The file chosen.
    Import(PathBuf),
}

#[derive(Clone)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub tone: ToastTone,
    pub action: Option<ToastAction>,
    /// When it came and how many seconds it stays (0: until closed), for its countdown dots.
    pub born: web_time::Instant,
    pub ttl: u32,
    /// Only power countdowns show live seconds and require an explicit Cancel button.
    pub power: Option<AfterDone>,
    /// Achievements it announces, with their badges (`views::achievements`); empty for a note.
    pub awards: Vec<Award>,
    /// An icon of the set in place of the dot: what the note is about.
    pub icon: Option<&'static str>,
}

impl Toast {
    pub fn message(&self) -> String {
        match self.power {
            Some(action) => power_message(
                action,
                u64::from(self.ttl).saturating_sub(self.born.elapsed().as_secs()),
            ),
            None => self.text.clone(),
        }
    }
}

fn power_message(action: AfterDone, seconds: u64) -> String {
    let d = duration(seconds);
    match (lang(), action) {
        (Lang::En, AfterDone::Shutdown) => {
            format!("All downloaded. The computer shuts down in {d}.")
        }
        (Lang::En, AfterDone::Quit) => format!("All downloaded. BoltTorrent quits in {d}."),
        (Lang::En, _) => format!("All downloaded. The computer goes to sleep in {d}."),
        (Lang::Ru, AfterDone::Shutdown) => format!("Всё скачано. Через {d} компьютер выключится."),
        (Lang::Ru, AfterDone::Quit) => format!("Всё скачано. Через {d} BoltTorrent закроется."),
        (Lang::Ru, _) => format!("Всё скачано. Через {d} компьютер уснёт."),
    }
}

/// The toast of a clear of a journal: how many entries left the list.
fn cleared_text(n: usize) -> String {
    match (lang(), n) {
        (Lang::En, 1) => "Entry cleared".to_owned(),
        (Lang::Ru, 1) => "Запись убрана".to_owned(),
        (Lang::En, n) => format!("Entries cleared: {n}"),
        (Lang::Ru, n) => format!("Убрано записей: {n}"),
    }
}

/// What the window can be asked to show at start: the demo address options of the React window
/// (`#mode=intake&open=details&pick=arch&tab=5`) as command-line flags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartOptions {
    pub mode: Option<Kind>,
    /// details | gate | settings | logs | rss | search | create | player | addpeers | remove |
    /// stats | look | achievements
    pub open: Option<String>,
    /// A part of a torrent's name; else the first one that is not in error.
    pub pick: Option<String>,
    /// The details tab, 1-based.
    pub tab: Option<usize>,
    pub view: Option<ViewMode>,
    pub section: Option<SettingsSection>,
    /// "a-b": minutes ago, from and to.
    pub brush: Option<(u64, u64)>,
    /// `chart=30m|3h|12h|24h|7d|30d`: the span of the speed chart (and of Classic's speed tab).
    pub chart: Option<ChartSpan>,
    /// The search window's query.
    pub q: Option<String>,
    /// `src=none`: the add dialog opens on its first step.
    pub src_none: bool,
    /// `src=<file.torrent>`: the add dialog opens on this file (the demo reads a real one).
    pub src: Option<String>,
    /// `folder-name=<text>`: the add dialog's «Имя папки» has this typed in (for pictures).
    pub folder_name: Option<String>,
    /// `--folder`: the folder the add dialog starts with, for pictures.
    pub folder: Option<String>,
    /// `--rename`: names given in the add dialog's tree (`gate::names`), for pictures.
    pub rename: Option<String>,
    /// Pick this many rows.
    pub bulk: usize,
    /// Toasts to show at start, for pictures: countdown | error | info | achievement | all.
    pub toast: Option<String>,
    /// `rss=rules`: the RSS window opens on its rules; `rss=test` also tests the first rule.
    pub rss: Option<String>,
    /// `indexers=none`: the demo engine forgets its indexers (search's empty state).
    pub indexers_none: bool,
    /// `stats-period=1d|7d|30d|12m|all`: the period Statistics opens on.
    pub stats_period: Option<String>,
    /// `stats-flow=all|sent|received`: what Statistics tells of.
    pub stats_flow: Option<crate::prefs::Flow>,
    /// `stats-hover=<column>[,<weekday>,<hour>]`: Statistics as if pointed at (for pictures).
    pub stats_hover: Option<String>,
    /// `settings-show=changed|tall|help:<row id>|jump:<row id>`: Settings opens on «Изменено
    /// вами», as high as the window, with a row's «?» card out, or brought to a row by «Часто
    /// нужно» (for pictures).
    pub settings_show: Option<String>,
}

/// News for views that is not state: they subscribe with `cx.subscribe(&model, ...)`.
#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    /// Ctrl+F: the list's search box takes the focus.
    FocusSearch,
    /// Tablo's list opens a torrent's row menu at this point of the window (the details
    /// panel's "More" button).
    RowMenu(String, gpui_kit::Point<gpui_kit::Pixels>),
}

/// A panel that lives in a window of its own was asked for: its window comes forward
/// (`views::popout`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaisePanel(pub Panel);

pub struct AppModel {
    backend: Arc<dyn Backend>,
    pub snap: Option<Arc<Snapshot>>,
    /// The last half hour, second by second.
    pub history: Option<History>,
    /// The longer histories the charts show now (`model_chart.rs`), and how many times a chart
    /// was asked for another one.
    pub(crate) trends: Vec<(ChartSpan, History)>,
    pub(crate) chart_turn: u32,
    /// What each download received minute by minute, counted by the window (`Received`).
    pub received: HashMap<String, Received>,
    /// The engine's journal, newest first, the rows the user cleared too (`EngineEvent::hidden`):
    /// the charts, Health, «Что починить» and the awards count them, only the lists skip them.
    pub events: Vec<EngineEvent>,
    /// The revision of `events`: a read that started before a newer one ended is dropped.
    journal_rev: u64,
    events_rev: Option<u64>,
    pub daily: Vec<DayTotal>,
    pub daily_archive: bolttorrent_core::DailyArchive,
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
    pub removing: Option<Vec<String>>,
    /// Rows picked with Ctrl/Shift for an action on several at once.
    pub picked: Vec<String>,
    /// Fixed end of a Shift range. A hash survives a reorder, a row number would not.
    range_anchor: Option<String>,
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
    /// The search window's query.
    pub search_query: String,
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
    /// «Здоровье Эфира» (`dialogs::health`).
    pub health_open: bool,
    /// "Add links": several magnet or http(s) links at once; the text it opens with.
    pub links: Option<String>,
    /// "Category, tags, limits" of these torrents.
    pub editing: Option<Vec<String>>,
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
    next_toast: u64,
    /// The toast of the after-done countdown, to replace when it is cancelled.
    countdown: Option<u64>,
    /// The toast that says sleep or shut down was chosen, with its «Отменить»: a newer choice
    /// replaces it.
    after_toast: Option<u64>,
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
    /// The engine's journal came at least once: it knows whether Air's adapter was ever up.
    journal_read: bool,
    /// The open tab's and torrent's save, waiting for the clicks to rest (`note_open`).
    last_save: Option<Task<()>>,
    /// The torrent selected because it was at the last exit, until another one is.
    remembered: Option<String>,
    /// The free space of the download folder's disk, for the line over the empty Intake
    /// (`free_space_of`): the folder asked about, the answer once it came, when it was asked.
    free: Option<(String, Option<u64>, web_time::Instant)>,
    /// The remembered folder of the add dialogs and whether it was there at the last look
    /// (`check_add_folder`).
    add_folder_there: Option<(String, bool)>,
    /// Torrents of qBittorrent on this computer that are not here yet, for the line over the
    /// empty Intake (`qb_waiting`), and when it was asked.
    qb_fresh: Option<(usize, web_time::Instant)>,
}

/// Settings → Network's row of Air's adapter, where «Выбрать адаптер» leads
/// (`AppModel::pick_adapter`).
pub const ADAPTER_ROW: &str = "set-air-adapter";
/// Settings → Network's switch that turns seeding through a VPN on (`AppModel::set_air`).
pub const AIR_ROW: &str = "set-air-on";
/// Settings → Downloads' row that brings qBittorrent's torrents over (`AppModel::open_qb_import`).
pub const QB_ROW: &str = "set-qb-import";
/// How long an answer about free space stands before it is asked again.
const FREE_EVERY: Duration = Duration::from_secs(30);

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
        let mut m = AppModel {
            backend,
            snap: None,
            history: None,
            received: HashMap::new(),
            events: Vec::new(),
            journal_rev: 0,
            events_rev: None,
            daily: Vec::new(),
            daily_archive: Default::default(),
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
            inbox: Vec::new(),
            gate_at: 1,
            prefs_unsaved: false,
            settings_open: false,
            settings_section: SettingsSection::General,
            palette_open: false,
            removing: None,
            picked: Vec::new(),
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
            search_query: String::new(),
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
            health_open: false,
            links: None,
            editing: None,
            replacing_trackers: None,
            settings_file: None,
            settings_file_turn: 0,
            imported: 0,
            logs_events: false,
            journal_focus: None,
            events_focus: None,
            toasts: Vec::new(),
            next_toast: 0,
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

    // ---- the tabs (tabs.rs): names, merged lists ---------------------------------------------

    /// The tabs as they show: one list while there is one network (`air_on`).
    pub fn tabs(&self) -> Tabs {
        Tabs {
            merged: self.merged(),
            ..self.prefs.layout.tabs.clone()
        }
    }

    /// All torrents show in one list: the way it is until the user gives the two networks a
    /// tab each, and always while seeding through a VPN is off.
    pub fn merged(&self) -> bool {
        self.prefs.layout.tabs.merged || !self.air_on()
    }

    /// Seeding through a VPN adapter (Air) shows in the window: its tiles, its settings, its
    /// place in the add dialog. A feature for the few who publish torrents, so it is off
    /// until it is turned on (`set_air`), or until this copy has used it: an adapter that was
    /// up once, or a torrent that is there. With torrents in it, it cannot hide.
    pub fn air_on(&self) -> bool {
        self.prefs.air.unwrap_or(self.prefs.air_worked) || self.air_torrents() > 0
    }

    /// The torrents seeded through the VPN adapter: with any, the feature stays.
    pub fn air_torrents(&self) -> usize {
        self.snap
            .as_deref()
            .map_or(0, |s| s.torrents.iter().filter(|t| t.kind == Kind::Air).count())
    }

    /// Turns seeding through a VPN on or off. While torrents are seeded there it stays on: they
    /// have nowhere else to go.
    pub fn set_air(&mut self, on: bool, cx: &mut Context<Self>) {
        if !on && self.air_torrents() > 0 {
            return;
        }
        let was = self.merged();
        self.prefs.air = Some(on);
        self.settle_mode();
        self.relist(was);
        if !self.is_demo()
            && let Some(path) = self.prefs_path.clone()
        {
            let saved = crate::prefs::save_air(&path, on);
            self.prefs_saved(saved, cx);
        }
        cx.notify();
    }

    /// Without Air there is nothing of it to speak of.
    fn settle_mode(&mut self) {
        if self.mode == Kind::Air && self.snap.is_some() && !self.air_on() {
            self.mode = Kind::Intake;
        }
    }

    /// A tab's name: the user's, or its own.
    pub fn tab_name(&self, t: TabId) -> String {
        self.prefs.layout.tabs.name(t)
    }

    /// The name of a network's tab («Загрузки», or what the user called it).
    pub fn kind_name(&self, k: Kind) -> String {
        self.tab_name(TabId::of(k))
    }

    /// The torrents the open list shows: its tab's, or all of them in the merged tab.
    pub fn list_torrents(&self) -> Vec<&Torrent> {
        if self.merged() {
            self.snap
                .as_deref()
                .map(|s| s.torrents.iter().collect())
                .unwrap_or_default()
        } else {
            self.torrents_of(self.mode)
        }
    }

    /// The network the list is limited to; none in the merged tab.
    pub fn scope(&self) -> Option<Kind> {
        (!self.merged()).then_some(self.mode)
    }

    /// The tab the bar lights up.
    pub fn active_tab(&self) -> TabId {
        if self.stats_open {
            TabId::Stats
        } else if self.merged() {
            TabId::All
        } else {
            TabId::of(self.mode)
        }
    }

    /// The list's filter: each tab keeps its own, the merged tab too.
    pub fn cur_filter(&self) -> Filter {
        if self.merged() {
            self.merged_filter
        } else {
            *self.filter.get(self.mode)
        }
    }

    /// The list's order: each tab keeps its own, the merged tab too.
    pub fn cur_order(&self) -> Order {
        let mut o = self.prefs.layout.tablo.orders;
        *o.of(self.scope())
    }

    /// How many torrents of a tab are busy: giving something away (Air) or downloading
    /// (Intake). The title bar's mode switch shows it.
    /// The torrents of a network in its first filter chip («Отдают», «Качаются»): what the
    /// tab's number says.
    pub fn active_count(&self, kind: Kind) -> usize {
        self.torrents_of(kind)
            .into_iter()
            .filter(|t| crate::views::list::sort::passes(kind, Filter::Active, t))
            .count()
    }

    pub fn busy_count(&self, kind: Kind) -> usize {
        self.torrents_of(kind)
            .into_iter()
            .filter(|t| match kind {
                Kind::Air => t.up_bps > 0,
                Kind::Intake => t.state == StateName::Downloading,
            })
            .count()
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
        let raw = format!("{e:#}");
        let lower = raw.to_lowercase();
        // The engine's reason in the reader's words, after the colon.
        let why = crate::present::after_colon(&crate::present::engine_text(&raw));
        let why = why.trim_end_matches('.');
        let hint = if lower.contains("adapter") || lower.contains("адаптер") {
            L(
                " Wait for the adapter and try again.",
                " Дождитесь адаптера и повторите.",
            )
        } else {
            ""
        };
        self.toast(
            format!("{what}: {why}.{hint}"),
            ToastTone::Error,
            None,
            None,
            cx,
        );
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
                    let text = match lang() {
                        Lang::En => format!("The engine did not answer: {why}"),
                        Lang::Ru => format!("Движок не ответил: {why}"),
                    };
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
            }
        }
        cx.notify();
    }

    pub(crate) fn on_event(&mut self, ev: BackendEvent, cx: &mut Context<Self>) {
        match ev {
            BackendEvent::Snapshot(s) => {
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
                    web_time::Instant::now(),
                );
                if !news && !due {
                    self.settle_engine_edits();
                    self.note_trends(&s, cx);
                    self.history = with_sample(self.history.take(), &s);
                    self.note_received(&s);
                    return;
                }
                crate::format::set_eta_seconds(self.app.as_ref().is_some_and(|a| a.eta_seconds));
                self.note_trends(&s, cx);
                self.history = with_sample(self.history.take(), &s);
                self.note_received(&s);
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
            BackendEvent::Opened(items) => self.take_incoming(&items, cx),
            BackendEvent::DiskGuardPaused(volume) => {
                let text = format!(
                    "{} {volume}",
                    L(
                        "Low disk space. Downloads paused on",
                        "Мало места. Приостановлены загрузки на диске",
                    ),
                );
                self.toast(text, ToastTone::Error, None, None, cx);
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

    fn refresh_events(&mut self, rev: u64, cx: &mut Context<Self>) {
        self.events_rev = Some(rev);
        let call = self.backend.engine_events();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = call.await;
            let _ = this.update(cx, |m, cx| match result {
                Ok((revision, rows)) if revision >= m.journal_rev => {
                    m.journal_rev = revision;
                    m.take_journal(rows);
                    cx.notify();
                }
                Ok(_) => {}                    // An older read finished after a clear.
                Err(_) => m.events_rev = None, // Retry on the next snapshot.
            });
        })
        .detach();
    }

    /// Clears rows of the engine's journal (`EngineEvent::id`, the ones shown when the user
    /// asked) from the lists: the window's Events, the side's journal, the torrents' «Журнал».
    /// Nothing is deleted: the charts, Health, «Что починить» and the awards go on counting
    /// them, and «Отменить» in the toast brings the rows back.
    pub fn hide_events(&mut self, ids: Vec<u64>, cx: &mut Context<Self>) {
        self.set_events_hidden(ids, true, cx);
    }

    fn set_events_hidden(&mut self, ids: Vec<u64>, hidden: bool, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        let call = self.backend.hide_events(ids.clone(), hidden);
        let what = if hidden {
            L("Couldn't clear the journal", "Не удалось очистить журнал")
        } else {
            L("Couldn't bring the entries back", "Не удалось вернуть записи")
        };
        let task = self.act(what, call, cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Some(rev) = task.await else { return };
            let _ = this.update(cx, |m, cx| {
                // At once, as the engine wrote it; a read that started before is dropped.
                let set: HashSet<u64> = ids.iter().copied().collect();
                for e in m.events.iter_mut().filter(|e| set.contains(&e.id)) {
                    e.hidden = hidden;
                }
                m.journal_rev = m.journal_rev.max(rev);
                m.refresh_events(rev, cx);
                if hidden {
                    let n = ids.len();
                    let undo = ToastAction {
                        label: L("Undo", "Отменить").to_owned(),
                        run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                            m.set_events_hidden(ids.clone(), false, cx)
                        }),
                    };
                    m.toast(cleared_text(n), ToastTone::Info, Some(8), Some(undo), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Clears one entry of a torrent's «Журнал» from that tab (`prefs::JournalCleared`).
    pub fn clear_journal_entry(&mut self, hash: &str, key: JournalKey, cx: &mut Context<Self>) {
        self.change_journal_cleared(hash, |c| c.rows.push(key), 1, cx);
    }

    /// «Очистить всё» of a torrent's «Журнал»: every entry up to `upto` (the newest one shown,
    /// `n` of them) leaves that tab; the ones that come later show.
    pub fn clear_journal_upto(
        &mut self,
        hash: &str,
        upto: u64,
        n: usize,
        cx: &mut Context<Self>,
    ) {
        self.change_journal_cleared(
            hash,
            |c| c.upto = Some(c.upto.map_or(upto, |u| u.max(upto))),
            n,
            cx,
        );
    }

    /// `change` to what is cleared from `hash`'s «Журнал», `n` entries, with «Отменить» in the
    /// toast: it puts back what was cleared before.
    fn change_journal_cleared(
        &mut self,
        hash: &str,
        change: impl FnOnce(&mut JournalCleared),
        n: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(added) = self.torrent(hash).map(|t| t.added_unix) else {
            return;
        };
        let was = self
            .prefs
            .journal_cleared
            .get(hash)
            .filter(|c| c.added == added)
            .cloned();
        let mut now = was.clone().unwrap_or(JournalCleared {
            added,
            ..Default::default()
        });
        change(&mut now);
        if self.keep_journal_cleared(hash, Some(now), cx) {
            let hash = hash.to_owned();
            let undo = ToastAction {
                label: L("Undo", "Отменить").to_owned(),
                run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                    m.keep_journal_cleared(&hash, was.clone(), cx);
                }),
            };
            self.toast(cleared_text(n), ToastTone::Info, Some(8), Some(undo), cx);
        }
    }

    /// Writes what is cleared from the torrents' «Журнал», `hash`'s set to `cleared`. What no
    /// longer hides anything goes: torrents removed or added again, single entries under
    /// «Очистить всё» or let go of by the engine's journal (it keeps the last thousand).
    fn keep_journal_cleared(
        &mut self,
        hash: &str,
        cleared: Option<JournalCleared>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut all = self.prefs.journal_cleared.clone();
        match cleared {
            Some(c) => all.insert(hash.to_owned(), c),
            None => all.remove(hash),
        };
        if let Some(snap) = self.snap.as_deref() {
            all.retain(|h, c| {
                let Some(t) = snap
                    .torrents
                    .iter()
                    .find(|t| t.info_hash == *h && t.added_unix == c.added)
                else {
                    return false;
                };
                // The whole journal of the torrent, what is cleared included; until the
                // engine's journal came, its rows are not known.
                if self.journal_read {
                    let keys: Vec<JournalKey> =
                        crate::views::details::journal::entries(t, &self.events)
                            .iter()
                            .map(|e| e.key)
                            .collect();
                    c.settle(|k| keys.contains(k));
                }
                !c.is_empty()
            });
        }
        if !self.is_demo()
            && let Some(path) = &self.prefs_path
            && let Err(e) = crate::prefs::save_journal_cleared(path, &all)
        {
            self.failed(
                L("Couldn't clear the journal", "Не удалось очистить журнал"),
                &e,
                cx,
            );
            return false;
        }
        self.prefs.journal_cleared = all;
        cx.notify();
        true
    }

    /// The engine's journal, newest first.
    pub(crate) fn take_journal(&mut self, events: Vec<EngineEvent>) {
        self.events = events;
        self.journal_read = true;
        // Only an adapter that was up can go or come back.
        let was_up = |e: &EngineEvent| {
            matches!(e.kind, EventKind::AdapterLost | EventKind::AdapterBack)
        };
        if self.events.iter().any(was_up) {
            self.note_air_worked();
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
        self.take_sources(self.mode, sources, cx);
    }

    /// Things to add to a network: several, or one while the add dialog is open, are announced
    /// (they wait their turn).
    pub fn take_sources(&mut self, kind: Kind, sources: Vec<Source>, cx: &mut Context<Self>) {
        // Without the dialog they are all added now, and that says so itself.
        let asks = !crate::views::dialogs::quick::skips_dialog(self, kind);
        if asks && (sources.len() > 1 || self.gate.is_some()) {
            let n = sources.len();
            let text = match (lang(), self.gate.is_some()) {
                (Lang::En, true) => format!("Adding {n} one by one, after the current window"),
                (Lang::Ru, true) => format!("Добавим по очереди: {n} — после текущего окна"),
                (Lang::En, false) => format!("Adding {n} one by one"),
                (Lang::Ru, false) => format!("Добавим по очереди: {n}"),
            };
            self.toast(text, ToastTone::Info, None, None, cx);
        }
        self.receive_as(kind, sources, cx);
    }

    /// Files or links to add to the open tab's network: the first opens the dialog, the rest
    /// wait their turn.
    pub fn receive(&mut self, sources: Vec<Source>, cx: &mut Context<Self>) {
        self.receive_as(self.mode, sources, cx);
    }

    /// `receive` for a network chosen otherwise (the half of the window they were dropped on).
    pub fn receive_as(&mut self, kind: Kind, sources: Vec<Source>, cx: &mut Context<Self>) {
        let kind = self.open_kind(kind);
        if crate::views::dialogs::quick::skips_dialog(self, kind) {
            // "Show the add dialog" is off: straight to the list with the defaults.
            crate::views::dialogs::quick::add_now(self, sources, cx);
            return;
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
            if self.gate.is_some() {
                self.inbox.push((kind, source));
            } else {
                self.gate_at = 1;
                self.gate = Some(next);
            }
        }
        cx.notify();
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
        cx.notify();
    }

    /// The main window came on screen or left it. Back on screen, the views draw what came
    /// in meanwhile.
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown != shown {
            self.shown = shown;
            if shown {
                // What was earned meanwhile is greeted now.
                let list = std::mem::take(&mut self.achievements);
                self.set_achievements(list, cx);
                self.tell_grown(cx);
                cx.notify();
            }
        }
    }

    /// One note for the torrents that reached a new rank: those that come while it is still out
    /// join it, and those of the time the window was away wait until it is back. Settings →
    /// Notifications can turn it off.
    fn tell_grown(&mut self, cx: &mut Context<Self>) {
        if !self.shown || self.grown.is_empty() {
            return;
        }
        let news = std::mem::take(&mut self.grown);
        let call = self.backend.alerts();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if call.await.is_ok_and(|a| a.show && a.ranks) {
                let _ = this.update(cx, |m, cx| m.grown_note(news, cx));
            }
        })
        .detach();
    }

    fn grown_note(&mut self, news: Vec<Grown>, cx: &mut Context<Self>) {
        let mut list = match self.grown_toast.take() {
            Some((id, told)) if self.toasts.iter().any(|t| t.id == id) => {
                self.dismiss(id, cx);
                told
            }
            _ => Vec::new(),
        };
        // A torrent that grew twice in that time is named once, as it is now.
        list.retain(|g| !news.iter().any(|n| n.hash == g.hash));
        list.extend(news);
        let open = match list.as_slice() {
            [one] => {
                let hash = one.hash.clone();
                Some(ToastAction {
                    label: L("Open", "Открыть").to_owned(),
                    run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                        if m.torrent(&hash).is_some() {
                            m.open_details(Some(hash.clone()), Some(DetailsTab::Overview), cx);
                        }
                    }),
                })
            }
            _ => None,
        };
        let text = crate::miles::grown_text(&list);
        let top = list.iter().map(|g| g.rank).max();
        let id = self.toast(text, ToastTone::Ok, Some(9), open, cx);
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.icon = top.map(Rank::icon);
        }
        self.grown_toast = Some((id, list));
    }

    /// `kind` while Air is on; with Air off everything belongs to the regular network.
    pub fn open_kind(&self, kind: Kind) -> Kind {
        if self.air_on() { kind } else { Kind::Intake }
    }

    pub fn set_mode(&mut self, m: Kind, cx: &mut Context<Self>) {
        let m = self.open_kind(m);
        // In the merged tab both lists stay: only what the tiles speak of changes.
        if self.merged() {
            self.mode = m;
            self.stats_open = false;
            cx.notify();
            return;
        }
        self.mode = m;
        self.stats_open = false;
        self.details = None;
        self.search.clear();
        self.picked.clear();
        self.range_anchor = None;
        cx.notify();
    }

    /// Opens a tab of the bar.
    pub fn open_tab(&mut self, t: TabId, cx: &mut Context<Self>) {
        match t {
            TabId::Stats => self.open_stats(cx),
            TabId::All => self.close_stats(cx),
            TabId::Air | TabId::Intake => {
                if let Some(k) = t.kind() {
                    self.set_mode(k, cx);
                }
            }
        }
    }

    /// Ctrl+1, 2, 3: the tab in that place of the bar. Past the last one, Ctrl+3 still opens a
    /// hidden Statistics.
    pub fn open_tab_at(&mut self, i: usize, cx: &mut Context<Self>) {
        let shown = self.tabs().shown();
        match shown.get(i) {
            Some(&t) => self.open_tab(t, cx),
            None if self.tabs().stats_hidden => self.open_stats(cx),
            None => {}
        }
    }

    /// Changes the tabs' arrangement (and saves it with the layout). Merging carries the
    /// selection over to both lists; splitting gives each list back only its own.
    pub fn edit_tabs(&mut self, edit: impl FnOnce(&mut Tabs), cx: &mut Context<Self>) {
        let was = self.merged();
        // Edited as they show. While one list is all there can be, the choice to split it
        // stays as it was.
        let mut tabs = self.tabs();
        edit(&mut tabs);
        if tabs.merged == was {
            tabs.merged = self.prefs.layout.tabs.merged;
        }
        let tabs = tabs.normalized();
        if tabs == self.prefs.layout.tabs {
            return;
        }
        self.edit_layout(|l| l.tabs = tabs, cx);
        self.relist(was);
        cx.notify();
    }

    /// The lists became one or two (`was`: one before): the selection goes over to both, or
    /// each list gets back only its own.
    fn relist(&mut self, was: bool) {
        let now = self.merged();
        if was != now {
            self.range_anchor = None;
        }
        if now && !was {
            let sel = self.selected.get(self.mode).clone();
            self.selected = PerKind {
                air: sel.clone(),
                intake: sel,
            };
            self.picked.clear();
        } else if was && !now {
            for k in [Kind::Air, Kind::Intake] {
                let keep = self
                    .selected
                    .get(k)
                    .as_deref()
                    .is_some_and(|h| self.kind_of(h) == Some(k));
                if !keep {
                    *self.selected.get_mut(k) = None;
                }
            }
            self.picked.clear();
            self.search.clear();
        }
    }

    pub fn open_stats(&mut self, cx: &mut Context<Self>) {
        // Statistics in a window of their own come forward instead.
        if self.prefs.layout.windows.stats.open {
            cx.emit(RaisePanel(Panel::Stats));
            return;
        }
        self.stats_open = true;
        self.details = None;
        cx.notify();
    }

    /// What Statistics tells of and over which period (its key, "30d"), kept for the next start.
    pub fn edit_stats(
        &mut self,
        edit: impl FnOnce(&mut crate::prefs::StatsPrefs),
        cx: &mut Context<Self>,
    ) {
        let was = self.prefs.stats.clone();
        edit(&mut self.prefs.stats);
        if self.prefs.stats == was {
            return;
        }
        if !self.is_demo()
            && let Some(path) = self.prefs_path.clone()
        {
            let saved = self.prefs.stats.save_to(&path);
            self.prefs_saved(saved, cx);
        }
        cx.notify();
    }

    /// Back from Statistics to the tab that was open.
    pub fn close_stats(&mut self, cx: &mut Context<Self>) {
        if self.stats_open {
            self.stats_open = false;
            cx.notify();
        }
    }

    /// Classic's bottom pane: shows a tab and unfolds. The tab is remembered in the layout.
    pub fn set_pane_tab(&mut self, tab: PaneTab, cx: &mut Context<Self>) {
        self.pane_tab = tab;
        self.pane_folded = false;
        self.edit_layout(|l| l.classic.pane_tab = tab, cx);
        cx.notify();
    }

    pub fn fold_pane(&mut self, folded: bool, cx: &mut Context<Self>) {
        self.pane_folded = folded;
        cx.notify();
    }

    /// Selects a torrent named elsewhere than in the list, and brings its row into the list
    /// whatever the list is narrowed to.
    pub fn show_in_list(&mut self, hash: String, cx: &mut Context<Self>) {
        self.reveal_row = Some(hash.clone());
        self.select(Some(hash), cx);
    }

    pub fn select(&mut self, hash: Option<String>, cx: &mut Context<Self>) {
        self.set_selected(hash);
        cx.notify();
    }

    /// The selection of the open list; the merged tab has one for both networks, so the
    /// tiles' switch between them keeps it.
    fn set_selected(&mut self, hash: Option<String>) {
        // E.g. right-clicking outside the old selection must retarget Delete as well.
        self.range_anchor = None;
        if hash.as_ref().is_none_or(|h| !self.picked.contains(h)) {
            self.picked.clear();
        }
        if self.merged() {
            self.selected = PerKind {
                air: hash.clone(),
                intake: hash,
            };
        } else {
            *self.selected.get_mut(self.mode) = hash;
        }
    }

    /// Tablo keeps a right column for the details: the inspector is not hidden (in the rows
    /// view), or the table view's column can open. Without it the details are the drawer.
    pub fn tablo_panel_column(&self) -> bool {
        match self.view {
            ViewMode::Rows => {
                self.prefs.layout.tablo.inspector != crate::layout::InspectorDock::Hidden
            }
            ViewMode::Table => true,
        }
    }

    /// Tablo's right column shows the selected torrent's details now (not in a window of their
    /// own, the column on screen).
    pub fn tablo_panel(&self) -> bool {
        self.look() == Look::Tablo
            && !self.prefs.layout.windows.details.open
            && match self.view {
                ViewMode::Rows => self.tablo_panel_column(),
                ViewMode::Table => self.side_open,
            }
    }

    /// Tablo's right column shows the details of this torrent already.
    pub fn details_shown(&self, hash: &str) -> bool {
        self.tablo_panel()
            && self
                .selected_torrent()
                .is_some_and(|t| t.info_hash == hash)
    }

    /// The selected torrent of the open tab, if it belongs to it (the merged tab has both).
    pub fn selected_torrent(&self) -> Option<&Torrent> {
        self.selected
            .get(self.mode)
            .as_deref()
            .and_then(|h| self.torrent(h))
            .filter(|t| self.merged() || t.kind == self.mode)
    }

    pub fn open_details(
        &mut self,
        hash: Option<String>,
        tab: Option<DetailsTab>,
        cx: &mut Context<Self>,
    ) {
        if let Some(h) = &hash {
            if tab.is_none() && self.details_shown(h) {
                self.details_called += 1;
            }
            self.set_selected(Some(h.clone()));
            self.reveal_row = Some(h.clone());
        }
        let detached = self.prefs.layout.windows.details.open;
        if self.look() == Look::Tablo && !detached && self.tablo_panel_column() {
            // Tablo: the details are the right column whenever a torrent is selected, so
            // "open the details" picks the row, shows the column and turns to the tab.
            if hash.is_some() {
                if self.view == ViewMode::Table {
                    self.side_open = true;
                }
                if let Some(t) = tab {
                    self.panel_tab = t;
                }
            }
            self.details = None;
            self.details_tab = None;
            cx.notify();
            return;
        }
        if self.look() == Look::Classic || detached {
            // Classic has no drawer: its bottom pane always shows the selected torrent, so
            // "open the details" picks the row, unfolds the pane and turns to the tab. The
            // details in a window of their own do the same, in either look.
            if hash.is_some() {
                if let Some(t) = tab {
                    self.pane_tab = PaneTab::of(t);
                    self.edit_layout(|l| l.classic.pane_tab = PaneTab::of(t), cx);
                }
                self.pane_folded = false;
                if detached {
                    cx.emit(RaisePanel(Panel::Details));
                }
            }
            self.details = None;
            self.details_tab = None;
            cx.notify();
            return;
        }
        self.details = hash;
        self.details_tab = tab;
        cx.notify();
    }

    /// The torrent's Options (its category, tags and limits), where its details are. A pane
    /// that Classic's layout hid comes back for them.
    pub fn open_options(&mut self, hash: String, cx: &mut Context<Self>) {
        let detached = self.prefs.layout.windows.details.open;
        if self.look() == Look::Classic
            && !detached
            && self.prefs.layout.classic.pane == crate::layout::PaneDock::Hidden
        {
            self.edit_layout(|l| l.classic.pane = crate::layout::PaneDock::Bottom, cx);
        }
        // They stand there already: the panel answers as it does to «Подробнее».
        if self.panel_tab == DetailsTab::Options
            && self.details_shown(&hash)
            && self.rename_wanted.is_none()
        {
            self.details_called += 1;
        }
        self.open_details(Some(hash), Some(DetailsTab::Options), cx);
    }

    /// F2: the torrent's Options with the cursor in the box of its name, all of it selected
    /// (`DetailsView` takes `rename_wanted` when it draws the tab).
    pub fn rename_torrent(&mut self, hash: String, cx: &mut Context<Self>) {
        self.rename_wanted = Some(hash.clone());
        self.open_options(hash, cx);
    }

    pub fn set_search(&mut self, s: String, cx: &mut Context<Self>) {
        self.search = s;
        cx.notify();
    }

    /// Picks a stretch of the graph and asks the engine what moved in it.
    pub fn set_brush(&mut self, brush: Option<Brush>, cx: &mut Context<Self>) {
        self.brush = brush;
        self.shares = None;
        cx.notify();
        let Some(b) = brush else { return };
        let call = self.backend.window(self.chart_span(), b.from, b.to);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(shares) = call.await {
                let _ = this.update(cx, |m, cx| {
                    // Drop a late answer for a band that was moved meanwhile.
                    if m.brush == Some(b) {
                        m.shares = Some(shares);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Opens or closes the add dialog; closing it opens the next waiting file, if any.
    pub fn open_gate(&mut self, gate: Option<Gate>, cx: &mut Context<Self>) {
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
            self.check_add_folder(cx);
        }
        cx.notify();
    }

    pub fn open_settings(
        &mut self,
        open: bool,
        section: Option<SettingsSection>,
        cx: &mut Context<Self>,
    ) {
        self.settings_open = open;
        if let Some(s) = section {
            self.settings_section = s;
        }
        cx.notify();
    }

    pub fn ask_remove(&mut self, hashes: Option<Vec<String>>, cx: &mut Context<Self>) {
        let hashes = hashes.filter(|h| !h.is_empty());
        // "Confirm when removing" off (qBittorrent): removed from the list at once, the files
        // stay.
        if let Some(list) = &hashes
            && self
                .app
                .as_ref()
                .is_some_and(|a| !a.behaviour.confirm_remove)
        {
            crate::views::list::actions::remove_now(self, list.clone(), cx);
            return;
        }
        self.removing = hashes;
        cx.notify();
    }

    pub fn set_picked(&mut self, hashes: Vec<String>, cx: &mut Context<Self>) {
        self.range_anchor = None;
        self.picked = hashes;
        if !self.picked.is_empty()
            && self
                .selected
                .get(self.mode)
                .as_ref()
                .is_none_or(|h| !self.picked.contains(h))
        {
            self.set_selected(self.picked.first().cloned());
        }
        cx.notify();
    }

    /// Both views know their final rows only after applying their own sidebar/chip filters.
    /// Drop hidden targets together, including the fallback used by window shortcuts.
    pub(crate) fn retain_visible(&mut self, rows: &[String], cx: &mut Context<Self>) {
        let selected = self.selected.get(self.mode).as_ref();
        let hidden = selected.is_some_and(|h| !rows.contains(h) && self.torrent(h).is_some());
        let before = self.picked.len();
        if before > 0 {
            let visible: HashSet<_> = rows.iter().collect();
            self.picked.retain(|h| visible.contains(h));
        }
        if hidden {
            self.set_selected(self.picked.first().cloned());
        }
        if hidden || before != self.picked.len() {
            self.range_anchor = None;
            cx.notify();
        }
    }

    /// Mouse and keyboard use the same range in the displayed order of either list.
    pub(crate) fn pick_row(
        &mut self,
        rows: &[String],
        hash: &str,
        toggle: bool,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        let current = self.selected.get(self.mode).as_ref();
        if toggle {
            if self.picked.is_empty() {
                self.picked
                    .extend(current.filter(|h| rows.contains(h)).cloned());
            }
            let next = if let Some(i) = self.picked.iter().position(|h| h == hash) {
                self.picked.remove(i);
                current
                    .filter(|h| self.picked.contains(h))
                    .or(self.picked.last())
                    .cloned()
            } else {
                self.picked.push(hash.to_owned());
                Some(hash.to_owned())
            };
            self.select(next, cx);
            return;
        }
        let index = |h: &String| rows.iter().position(|r| r == h);
        let anchor = self.range_anchor.as_ref().or(current).and_then(index);
        if extend
            && let Some(a) = anchor
            && let Some(b) = rows.iter().position(|h| h == hash)
        {
            self.picked = rows[a.min(b)..=a.max(b)].to_vec();
            self.set_selected(Some(hash.to_owned()));
            self.range_anchor = Some(rows[a].clone());
        } else {
            self.picked.clear();
            self.set_selected(Some(hash.to_owned()));
        }
        cx.notify();
    }

    pub(crate) fn invert_picked(&mut self, rows: &[String], cx: &mut Context<Self>) {
        let picked = if self.picked.is_empty() {
            self.selected.get(self.mode).as_slice()
        } else {
            &self.picked
        };
        let next = crate::views::list::find::inverted(rows, picked);
        if next.is_empty() {
            // Unlike Esc, inverting all must not leave the cursor as a fallback target.
            self.select(None, cx);
        } else {
            self.set_picked(next, cx);
        }
    }

    pub fn set_filter(&mut self, f: Filter, cx: &mut Context<Self>) {
        if self.merged() {
            self.merged_filter = f;
        } else {
            *self.filter.get_mut(self.mode) = f;
        }
        self.picked.clear();
        self.range_anchor = None;
        cx.notify();
    }

    /// The list in the order of `k`; picked again, the same order turns round.
    pub fn set_sort(&mut self, k: SortKey, cx: &mut Context<Self>) {
        let now = self.cur_order();
        let next = Order {
            by: k,
            turned: now.by == k && !now.turned,
        };
        let scope = self.scope();
        self.edit_layout(|l| *l.tablo.orders.of(scope) = next, cx);
    }

    /// The order of every torrent's file list (Classic's header, Tablo's select and ↑↓); kept
    /// in the layout.
    pub fn set_file_order(&mut self, order: crate::layout::FileOrder, cx: &mut Context<Self>) {
        if self.prefs.layout.files != order {
            self.edit_layout(|l| l.files = order, cx);
        }
    }

    pub fn set_view(&mut self, v: ViewMode, cx: &mut Context<Self>) {
        self.view = v;
        self.edit_layout(|l| l.tablo.view = v, cx);
        cx.notify();
    }

    pub fn toggle_side(&mut self, cx: &mut Context<Self>) {
        self.side_open = !self.side_open;
        cx.notify();
    }

    pub fn open_logs(&mut self, open: bool, cx: &mut Context<Self>) {
        self.logs_open = open;
        cx.notify();
    }

    pub fn open_rss(&mut self, open: bool, cx: &mut Context<Self>) {
        self.rss_open = open;
        cx.notify();
    }

    pub fn open_search(&mut self, open: bool, cx: &mut Context<Self>) {
        self.search_open = open;
        cx.notify();
    }

    /// The screen of a qBittorrent on another computer (`views::remote`).
    pub fn open_remote(&mut self, open: bool, cx: &mut Context<Self>) {
        self.remote_open = open && !cfg!(target_family = "wasm");
        cx.notify();
    }

    /// The search plugins dialog, over the search window or on its own.
    pub fn open_plugins(&mut self, open: bool, cx: &mut Context<Self>) {
        self.plugins_open = open;
        cx.notify();
    }

    pub fn open_create(&mut self, open: bool, cx: &mut Context<Self>) {
        self.create_open = open;
        cx.notify();
    }

    /// The create dialog with this file or folder already chosen, to be seeded at once.
    pub fn open_create_from(&mut self, path: String, cx: &mut Context<Self>) {
        self.create_path = Some(path);
        self.open_create(true, cx);
    }

    /// Opens or closes the list «Что починить»; with nothing to mend it does not open.
    pub fn open_fixes(&mut self, open: bool, cx: &mut Context<Self>) {
        let open = open && !crate::views::fixes::of(self).is_empty();
        if self.fixes_open != open {
            self.fixes_open = open;
            self.fixes_hidden = false;
            cx.notify();
        }
    }

    pub fn ask_add_peers(&mut self, hash: Option<String>, cx: &mut Context<Self>) {
        self.add_peers_for = hash;
        cx.notify();
    }

    /// Opens or closes the session's Statistics.
    pub fn open_session_stats(&mut self, open: bool, cx: &mut Context<Self>) {
        self.session_stats_open = open;
        cx.notify();
    }

    /// Opens or closes «Здоровье Эфира»; with Air off, or before any adapter was chosen, it
    /// leads to the setting instead, where everything starts.
    pub fn open_health(&mut self, open: bool, cx: &mut Context<Self>) {
        if open && (self.needs_adapter() || !self.air_on()) {
            return self.pick_adapter(cx);
        }
        self.health_open = open;
        cx.notify();
    }

    /// The network's state in Tablo's title: Air's opens its health, Intake's its settings.
    pub fn open_net_state(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Kind::Air => self.open_health(true, cx),
            Kind::Intake => self.open_connection(cx),
        }
    }

    /// Opens "Add links" with this text in it, or closes it (None).
    pub fn open_links(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        self.links = text;
        if self.links.is_none() {
            self.after_links(cx);
        } else {
            self.check_add_folder(cx);
        }
        cx.notify();
    }

    /// «Add links» is gone: what waited for the add dialog before it comes up now.
    fn after_links(&mut self, cx: &mut Context<Self>) {
        if self.gate.is_none() && !self.inbox.is_empty() && !self.win.locked {
            self.open_gate(None, cx);
        }
    }

    /// Opens "Category, tags, limits" for these torrents, or closes it (None).
    pub fn ask_edit(&mut self, hashes: Option<Vec<String>>, cx: &mut Context<Self>) {
        self.editing = hashes.filter(|h| !h.is_empty());
        cx.notify();
    }

    /// Opens «Заменить адрес трекера» for these torrents, or closes it with `None`.
    pub fn ask_replace_trackers(&mut self, hashes: Option<Vec<String>>, cx: &mut Context<Self>) {
        self.replacing_trackers = hashes.filter(|h| !h.is_empty());
        cx.notify();
    }

    /// Opens "Export settings" or the import of a file over what is open, or closes it (None).
    pub fn open_settings_file(&mut self, what: Option<SettingsFile>, cx: &mut Context<Self>) {
        self.settings_file_turn += u64::from(what.is_some());
        self.settings_file = what;
        cx.notify();
    }

    /// The log window on its Events page.
    pub fn open_events(&mut self, cx: &mut Context<Self>) {
        self.logs_events = true;
        self.logs_open = true;
        cx.notify();
    }

    /// The torrent whose «Журнал» tells about `e`: the event's own while it is in the list; for
    /// the adapter's drops and returns, the selected one of Air that was there at the time.
    pub fn journal_of(&self, e: &EngineEvent) -> Option<&Torrent> {
        match e.info_hash.as_deref() {
            Some(h) => self.torrent(h),
            None if e.kind.is_adapter() => self
                .selected_torrent()
                .filter(|t| t.kind == Kind::Air && t.added_unix <= e.at_unix),
            None => None,
        }
    }

    /// Where a mark over the chart leads (round 13, «Знаки»): to the details on «Журнал», lit
    /// and scrolled to the event (`journal_of`); an event no torrent's journal has (the port, a
    /// session, a torrent removed since, the adapter with nothing selected) opens the window's
    /// event journal at it.
    pub fn show_event(&mut self, e: &EngineEvent, cx: &mut Context<Self>) {
        match self.journal_of(e).map(|t| t.info_hash.clone()) {
            Some(h) => {
                self.journal_focus = Some((h.clone(), e.clone()));
                self.open_details(Some(h), Some(DetailsTab::Journal), cx);
            }
            None => {
                self.events_focus = Some(e.clone());
                self.open_events(cx);
            }
        }
    }

    pub fn open_palette(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.palette_open != open {
            self.palette_open = open;
            cx.notify();
        }
    }

    pub fn toggle_palette(&mut self, cx: &mut Context<Self>) {
        self.palette_open = !self.palette_open;
        cx.notify();
    }

    /// Tablo's tiles are folded to one line (Ctrl+H).
    pub fn hero_compact(&self) -> bool {
        self.prefs.layout.tablo.compact
    }

    /// Classic has no tiles: there it does nothing.
    pub fn toggle_hero_compact(&mut self, cx: &mut Context<Self>) {
        if self.look() == Look::Tablo {
            self.edit_layout(|l| l.tablo.compact = !l.tablo.compact, cx);
        }
    }

    /// Whether a dialog is open: the global shortcuts wait while one is.
    pub fn modal_open(&self) -> bool {
        self.remote_open || self.dialog_open()
    }

    /// The page of a remote server has the window, with no dialog over it.
    pub fn remote_on_top(&self) -> bool {
        self.remote_open && !self.dialog_open()
    }

    fn dialog_open(&self) -> bool {
        self.palette_open
            || self.picking_look
            || self.gate.is_some()
            || self.settings_open
            || self.removing.is_some()
            || self.logs_open
            || self.rss_open
            || self.search_open
            || self.create_open
            || self.add_peers_for.is_some()
            || self.replacing_trackers.is_some()
            || self.settings_file.is_some()
            || self.session_stats_open
            || self.health_open
            || self.links.is_some()
            || self.editing.is_some()
            || self.achievements_open
            || self.plugins_open
            || self.win.confirm.is_some()
            || self.win.locked
    }

    /// Every dialog closes at once (the lock comes over the window).
    pub fn close_all_dialogs(&mut self, cx: &mut Context<Self>) {
        self.fixes_open = false;
        self.palette_open = false;
        self.gate = None;
        self.settings_open = false;
        self.removing = None;
        self.logs_open = false;
        self.rss_open = false;
        self.search_open = false;
        self.remote_open = false;
        self.create_open = false;
        self.add_peers_for = None;
        self.replacing_trackers = None;
        self.settings_file = None;
        self.session_stats_open = false;
        self.health_open = false;
        self.links = None;
        self.editing = None;
        self.achievements_open = false;
        self.plugins_open = false;
        self.win.confirm = None;
        cx.notify();
    }

    /// Closes the dialog on top, if one is open (in the order they are drawn, top first).
    /// Ported dialogs that handle Esc themselves never get here.
    pub fn close_top_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        let links = self.links.is_some();
        // A question lies over every dialog: it goes first, unanswered.
        if self.win.confirm.take().is_some()
            || std::mem::take(&mut self.palette_open)
            || self.removing.take().is_some()
            || self.add_peers_for.take().is_some()
            || self.replacing_trackers.take().is_some()
            || std::mem::take(&mut self.session_stats_open)
            || self.editing.take().is_some()
            || self.links.take().is_some()
            || std::mem::take(&mut self.plugins_open)
            || std::mem::take(&mut self.search_open)
            || std::mem::take(&mut self.remote_open)
            || std::mem::take(&mut self.rss_open)
            || std::mem::take(&mut self.logs_open)
            || std::mem::take(&mut self.create_open)
            || self.settings_file.take().is_some()
            || std::mem::take(&mut self.settings_open)
            || std::mem::take(&mut self.achievements_open)
            || std::mem::take(&mut self.health_open)
        {
            if links && self.links.is_none() {
                self.after_links(cx);
            }
            cx.notify();
            return true;
        }
        if self.gate.is_some() {
            self.open_gate(None, cx);
            return true;
        }
        false
    }

    /// Esc: closes the dialog on top; outside dialogs the list «Что починить», the drawer, else
    /// the brush.
    pub fn escape(&mut self, cx: &mut Context<Self>) {
        if self.close_top_dialog(cx) {
            return;
        }
        if self.fixes_open {
            self.open_fixes(false, cx);
            return;
        }
        if self.details.is_some() {
            self.open_details(None, None, cx);
        } else if self.tablo_panel() && self.selected.get(self.mode).is_some() {
            // The details panel stands for the selection: Esc lets the column show the tab.
            self.select(None, cx);
        } else if self.brush.is_some() {
            self.set_brush(None, cx);
        }
    }

    /// Ctrl+F: asks the list to focus its search box.
    pub fn focus_search(&mut self, cx: &mut Context<Self>) {
        self.close_stats(cx);
        cx.emit(UiEvent::FocusSearch);
    }

    /// The language changes for every text; saved unless this is the demo.
    pub fn set_lang(&mut self, l: Lang, cx: &mut Context<Self>) {
        crate::i18n::set_lang(l);
        if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
            tray.sync_language();
        }
        crate::shell::sync_language(cx);
        #[cfg(all(target_os = "macos", not(test)))]
        if !self.is_demo() {
            crate::sys::speak(l);
        }
        self.prefs.lang = l;
        self.save_prefs(cx);
        cx.refresh_windows();
        cx.notify();
    }

    /// The theme choice; the root view applies it. Saved unless this is the demo.
    pub fn set_theme(&mut self, t: ThemePref, cx: &mut Context<Self>) {
        self.prefs.theme = t;
        self.save_prefs(cx);
        cx.notify();
    }

    /// The window's look; Tablo until one is picked.
    pub fn look(&self) -> Look {
        self.prefs.look.unwrap_or_default()
    }

    /// The look picked on the first start or in Settings; the root view applies it. Saved
    /// unless this is the demo.
    pub fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.prefs.look = Some(look);
        self.save_prefs(cx);
        // An open drawer becomes the pane's torrent.
        if look == Look::Classic
            && let Some(h) = self.details.take()
        {
            let tab = self.details_tab.take();
            self.open_details(Some(h), tab, cx);
        }
        cx.notify();
    }

    /// Theme preset, accent, fonts and sizes; the root view applies them. Saved unless this is
    /// the demo.
    pub fn set_appearance(&mut self, a: Appearance, cx: &mut Context<Self>) {
        if self.prefs.appearance != a {
            self.prefs.appearance = a;
            self.save_prefs(cx);
            cx.notify();
        }
    }

    /// The arrangement of panels, columns and tiles. Saved unless this is the demo, once the
    /// changes rest for a moment: a drag sends one every frame.
    pub fn set_layout(&mut self, l: Layout, cx: &mut Context<Self>) {
        if self.prefs.layout == l {
            return;
        }
        // «Сбросить раскладку» brings the rows back too.
        if self.prefs.layout.tablo.view != l.tablo.view {
            self.view = l.tablo.view;
        }
        self.prefs.layout = l;
        if !self.is_demo() {
            self.layout_save = Some(cx.spawn(
                async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                    cx.background_executor()
                        .timer(Duration::from_millis(400))
                        .await;
                    let _ = this.update(cx, |m, cx| {
                        m.layout_save = None;
                        m.save_prefs(cx);
                    });
                },
            ));
        }
        cx.notify();
    }

    /// A change of the layout still waiting for its save is saved now: window.json is about to be
    /// copied.
    pub fn save_layout_now(&mut self, cx: &mut Context<Self>) {
        if self.layout_save.take().is_some() {
            self.save_prefs(cx);
        }
    }

    /// `set_layout` with a change made to a copy of the current one.
    pub fn edit_layout(&mut self, edit: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        let mut l = self.prefs.layout.clone();
        edit(&mut l);
        self.set_layout(l, cx);
    }

    /// Toggles `Full` <-> `Quiet` upload speed cap and shows a confirmation toast.
    pub fn toggle_quiet(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.snap.as_deref() else {
            return;
        };
        let next = match s.settings.speed_mode {
            SpeedMode::Full => SpeedMode::Quiet,
            SpeedMode::Quiet => SpeedMode::Full,
        };
        let quiet_bps = u64::from(s.settings.quiet_up_kib()) * 1024;
        let call = self.backend.set_speed_mode(next);
        let task = self.act(
            L(
                "Couldn't switch upload speed mode",
                "Не удалось переключить режим скорости отдачи",
            ),
            call,
            cx,
        );
        let text = match (next, lang()) {
            (SpeedMode::Quiet, Lang::En) => {
                format!("Quiet mode on (upload capped at {})", speed(quiet_bps))
            }
            (SpeedMode::Quiet, Lang::Ru) => {
                format!("Тихий режим включён (отдача до {})", speed(quiet_bps))
            }
            (SpeedMode::Full, Lang::En) => "Full upload speed restored".to_owned(),
            (SpeedMode::Full, Lang::Ru) => "Полная скорость отдачи восстановлена".to_owned(),
        };
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if task.await.is_some() {
                let _ = this.update(cx, |m, cx| m.toast(text, ToastTone::Info, None, None, cx));
            }
        })
        .detach();
    }

    /// The speed menu: the limit of the upload (`up`) or of the download, KiB/s; None: no limit.
    /// What is picked works at once: Quiet mode, when it holds this direction now, ends.
    pub fn set_speed_limit(&mut self, up: bool, kib: Option<u32>, cx: &mut Context<Self>) {
        let Some(s) = self.engine_now() else {
            return;
        };
        let (u, d) = if up {
            (kib, s.download_limit_kib)
        } else {
            (s.upload_limit_kib, kib)
        };
        let ends = s.speed_mode == SpeedMode::Quiet && (up || s.alt.down_kib.is_some());
        self.save_engine_settings(
            Lane::Settings,
            L(
                "Couldn't change the speed limits",
                "Не удалось сменить пределы скорости",
            ),
            move |s| {
                (s.upload_limit_kib, s.download_limit_kib) = (u, d);
                if ends {
                    s.speed_mode = SpeedMode::Full;
                }
            },
            move |b| {
                let limits = b.set_limits(u, d);
                let full = ends.then(|| b.set_speed_mode(SpeedMode::Full));
                Box::pin(async move {
                    limits.await?;
                    match full {
                        Some(full) => full.await,
                        None => Ok(()),
                    }
                })
            },
            cx,
        );
    }

    /// Cycles `Dark -> Light -> System` theme and saves it in `window.json` + app settings.
    pub fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        let next = match self.prefs.theme {
            ThemePref::Dark => ThemePref::Light,
            ThemePref::Light => ThemePref::System,
            ThemePref::System => ThemePref::Dark,
        };
        self.set_theme(next, cx);
        self.save_app_settings(
            L("Couldn't save the theme", "Не удалось сохранить тему"),
            move |a| a.theme = next,
            cx,
        );
        let label = match (next, lang()) {
            (ThemePref::Dark, Lang::En) => "Theme: Dark",
            (ThemePref::Dark, Lang::Ru) => "Тема: тёмная",
            (ThemePref::Light, Lang::En) => "Theme: Light",
            (ThemePref::Light, Lang::Ru) => "Тема: светлая",
            (ThemePref::System, _) => L("Theme: Match Windows", "Тема: как в Windows"),
        };
        self.toast(label, ToastTone::Info, None, None, cx);
    }

    fn save_prefs(&mut self, cx: &mut Context<Self>) {
        if self.is_demo() {
            return;
        }
        let saved = self.prefs.save_to(self.prefs_path.as_deref());
        self.prefs_saved(saved, cx);
    }

    /// Says that the window's own settings (the look, the theme, the layout) were not saved:
    /// once, until they are saved again.
    pub fn prefs_saved(&mut self, saved: anyhow::Result<()>, cx: &mut Context<Self>) {
        let told = std::mem::replace(&mut self.prefs_unsaved, saved.is_err());
        if let Err(e) = saved
            && !told
        {
            self.failed(
                L(
                    "Couldn't save the window's settings",
                    "Не удалось сохранить настройки окна",
                ),
                &e,
                cx,
            );
        }
    }

    /// The main window's place, for the next start (`sys::place_main`); not in the demo.
    pub fn save_main_place(&self) {
        if self.is_demo() {
            return;
        }
        if let (Some(path), Some(place)) = (&self.prefs_path, &self.prefs.main)
            && let Err(e) = place.save_to(path)
        {
            eprintln!("Could not save the window's place: {e:#}");
        }
    }

    /// The troubles the user hid, for the next start; not in the demo.
    pub(crate) fn write_hidden_fixes(&self) -> anyhow::Result<()> {
        match &self.prefs_path {
            Some(path) if !self.is_demo() => {
                crate::prefs::save_hidden_fixes(path, &self.prefs.hidden_fixes)
            }
            _ => Ok(()),
        }
    }

    /// Whether the window is locked, for the next start; not in the demo.
    pub fn save_locked(&mut self, locked: bool) {
        self.prefs.locked = locked;
        if self.is_demo() {
            return;
        }
        if let Some(path) = &self.prefs_path
            && let Err(e) = crate::prefs::save_locked(path, locked)
        {
            eprintln!("Could not save the window's lock: {e:#}");
        }
    }

    /// Keeps the open tab and the selected torrent for the next start, once the clicks (or a
    /// held arrow key) rest for a moment. Runs at every change of the model: cheap when
    /// neither moved.
    fn note_open(&mut self, cx: &mut Context<Self>) {
        // Before the first snapshot the selection is not restored yet.
        if self.start.is_some() {
            return;
        }
        let torrent = self.selected.get(self.mode);
        if self.remembered.is_some() && self.remembered != *torrent {
            self.remembered = None;
        }
        if self.prefs.last.tab == Some(self.mode) && self.prefs.last.torrent == *torrent {
            return;
        }
        self.prefs.last = LastOpen {
            tab: Some(self.mode),
            torrent: torrent.clone(),
        };
        if self.prefs_path.is_none() {
            return;
        }
        self.last_save = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                let _ = this.update(cx, |m, _| {
                    m.last_save = None;
                    m.save_last_open();
                });
            }),
        );
    }

    /// The window's own window.json, where it has one.
    pub(crate) fn prefs_path(&self) -> Option<PathBuf> {
        self.prefs_path.clone()
    }

    /// A window.json of a test's own, for what the window saves by itself.
    #[cfg(test)]
    pub fn keep_prefs_in(&mut self, path: PathBuf) {
        self.prefs_path = Some(path);
    }

    fn save_last_open(&self) {
        if let Some(path) = &self.prefs_path
            && let Err(e) = self.prefs.last.save_to(path)
        {
            eprintln!("Could not save the open tab: {e:#}");
        }
    }

    /// Selects the torrent that was selected at the last exit, if the open list still has it;
    /// else the choice of a first start stays.
    fn restore_selected(&mut self) {
        let Some(hash) = self.prefs.last.torrent.clone() else {
            return;
        };
        let here = self
            .kind_of(&hash)
            .is_some_and(|k| self.merged() || k == self.mode);
        if here {
            self.set_selected(Some(hash.clone()));
            self.remembered = Some(hash);
        }
    }

    /// A torrent handed to BoltTorrent was added without the dialog (`dialogs::quick`): it takes
    /// the selection from the one only remembered from the last run, not from the user's own.
    pub fn show_added(&mut self, hash: String, cx: &mut Context<Self>) {
        if self.remembered.take().is_some() && self.mode == Kind::Intake {
            self.select(Some(hash), cx);
        }
    }

    /// The tray's finished download: its folder in Explorer, as the notification's «Открыть
    /// папку» does.
    pub fn open_folder_of(&mut self, hash: &str, cx: &mut Context<Self>) {
        let Some(folder) = self.torrent(hash).map(|t| t.folder.clone()) else {
            return;
        };
        let call = self.backend.reveal(&folder);
        self.act(
            L("Couldn't open the folder", "Не удалось открыть папку"),
            call,
            cx,
        )
        .detach();
    }

    pub fn save_mini_prefs(&self) {
        if let Some(path) = &self.prefs_path
            && let Err(e) = self.prefs.mini.save_to(path)
        {
            eprintln!("Could not save the mini window's settings: {e:#}");
        }
    }

    /// Serialises app-settings changes, updating optimistically and rolling back to the last
    /// server-confirmed copy if a save fails. The answer says whether they were saved.
    pub fn save_app_settings(
        &mut self,
        what: impl Into<String>,
        edit: impl FnOnce(&mut AppSettings),
        cx: &mut Context<Self>,
    ) -> Saving {
        let (tx, saved) = oneshot::channel();
        let Some(mut next) = self.app.clone() else {
            return Saving(saved);
        };
        edit(&mut next);
        crate::format::set_eta_seconds(next.eta_seconds);
        self.app = Some(next);
        self.app_dirty = true;
        self.pending_app_what = what.into();
        self.app_waiting.push(tx);
        cx.notify();
        self.flush_app_settings(cx);
        Saving(saved)
    }

    /// Some of window.json could not be read at this start; `copy` is the file as it was.
    fn tell_damaged(&mut self, copy: String, cx: &mut Context<Self>) {
        let text = L(
            "Some saved settings could not be read and are back to their defaults. The file as it was is kept.",
            "Часть сохранённых настроек не прочиталась: вместо них стандартные. Прежний файл сохранён",
        );
        let show = ToastAction {
            label: L("Show", "Показать").to_owned(),
            run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                let call = m.backend.reveal(&copy);
                let what = L("Couldn't open the folder", "Не удалось открыть папку");
                m.act(what, call, cx).detach();
            }),
        };
        self.toast(text, ToastTone::Error, None, Some(show), cx);
    }

    /// The app's settings were changed somewhere else (the Web UI, the local API): they are read
    /// again, so that the window shows them and does not save the old ones over them. A save on
    /// its way reads them itself when it is over.
    pub fn refresh_app_settings(&mut self, cx: &mut Context<Self>) {
        if self.app_in_flight || self.app_dirty {
            return;
        }
        let call = self.backend.app_settings();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(fresh) = call.await else { return };
            let _ = this.update(cx, |m, cx| {
                if m.app_in_flight || m.app_dirty || m.app.as_ref() == Some(&fresh) {
                    return;
                }
                crate::format::set_eta_seconds(fresh.eta_seconds);
                m.confirmed_app = Some(fresh.clone());
                m.app = Some(fresh);
                cx.notify();
            });
        })
        .detach();
    }

    /// The settings of a file were brought in: the window's own part of them is read from
    /// window.json again. What is of this window alone (its place, the open torrent, the lock, what
    /// was cleared or hidden) stays.
    pub fn settings_imported(&mut self, cx: &mut Context<Self>) {
        let came = (!self.is_demo()).then(|| Prefs::read(self.prefs_path.as_deref()));
        self.settings_came(came, cx);
    }

    /// The same with window.json read already (a browser asks the server for it); None: the demo.
    pub fn settings_came(&mut self, came: Option<anyhow::Result<Prefs>>, cx: &mut Context<Self>) {
        self.imported += 1;
        if let Some(came) = came {
            // A change of the layout still waiting for its save is older than what came.
            self.layout_save = None;
            match came {
                Ok(came) => self.take_prefs(came, cx),
                Err(e) => eprintln!("Could not read the window's settings again: {e:#}"),
            }
        }
        // The button of «Remote qBittorrent», when its first server came.
        self.remote_saved = !self.backend.remote().servers().0.is_empty();
        self.refresh_app_settings(cx);
        cx.notify();
    }

    pub(crate) fn take_prefs(&mut self, came: Prefs, cx: &mut Context<Self>) {
        let was = self.merged();
        let now = std::mem::take(&mut self.prefs);
        let mut layout = came.layout;
        // Which panels stand in windows of their own, and where.
        layout.windows = now.layout.windows;
        let (lang, look) = (came.lang, came.look.or(now.look));
        self.prefs = Prefs {
            layout,
            look,
            mini: now.mini,
            main: now.main,
            air_worked: now.air_worked,
            last: now.last,
            last_download: now.last_download.filter(|_| came.remember_download_folder != Some(false)),
            locked: now.locked,
            hidden_fixes: now.hidden_fixes,
            journal_cleared: now.journal_cleared,
            ..came
        };
        self.view = self.prefs.layout.tablo.view;
        self.pane_tab = self.prefs.layout.classic.pane_tab;
        self.settle_mode();
        self.relist(was);
        self.load_trends(cx);
        self.set_lang(lang, cx);
        if let Some(look) = look {
            self.set_look(look, cx);
        }
    }

    /// Counts what each unfinished download received since the last snapshot (`Received`);
    /// one that finished or left is forgotten.
    pub(crate) fn note_received(&mut self, s: &Snapshot) {
        let now = crate::clock::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let fetching = |t: &&Torrent| t.kind == Kind::Intake && !t.finished;
        let still: HashSet<&str> = s
            .torrents
            .iter()
            .filter(fetching)
            .map(|t| t.info_hash.as_str())
            .collect();
        self.received.retain(|h, _| still.contains(h.as_str()));
        for t in s.torrents.iter().filter(fetching) {
            self.received.entry(t.info_hash.clone()).or_default().note(
                t.progress_bytes,
                now,
                t.state == StateName::Downloading,
            );
        }
    }

    /// The toast of a lost adapter: Air waits for it, and «Выбрать адаптер» opens Settings →
    /// Network at the adapter's row.
    fn adapter_lost(&mut self, name: String, cx: &mut Context<Self>) {
        if !self.air_on() {
            return;
        }
        let text = match (lang(), name.is_empty()) {
            (Lang::En, false) => {
                format!("Adapter {name} is gone: seeding through the VPN stopped. It resumes when the adapter is back.")
            }
            (Lang::Ru, false) => {
                format!("Адаптер {name} пропал: раздача через VPN стоит. Вернётся — продолжим.")
            }
            (Lang::En, true) => {
                "The VPN's adapter is gone: seeding through it stopped. It resumes when the adapter is back.".to_owned()
            }
            (Lang::Ru, true) => {
                "Адаптер VPN пропал: раздача через него стоит. Вернётся — продолжим.".to_owned()
            }
        };
        let pick = ToastAction {
            label: L("Choose adapter", "Выбрать адаптер").to_owned(),
            run: Rc::new(|m: &mut AppModel, cx: &mut Context<AppModel>| m.pick_adapter(cx)),
        };
        self.lost_toast = Some(self.toast(text, ToastTone::Error, Some(12), Some(pick), cx));
    }

    /// Air has an adapter the user set up: it is up now, or was up once (window.json, the
    /// engine's journal), or it was chosen in Settings, or config.toml names another one than
    /// the default, or Air's torrents have given something away. False only before any of that, on a first start with the
    /// default name and no such adapter: the window then says «Адаптер не выбран» instead of
    /// «Нет адаптера» and shows how to choose one (`needs_adapter`).
    fn adapter_chosen(&self) -> bool {
        let Some(s) = self.snap.as_deref() else {
            return true;
        };
        // Until the journal is here nothing is known of earlier runs: no hint flashes by.
        if s.link.is_up()
            || s.settings.air_adapter.is_some()
            || self.prefs.air_worked
            || !self.journal_read
        {
            return true;
        }
        let named = self
            .app
            .as_ref()
            .map(|a| a.interface.trim())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| s.link.adapter().trim());
        let default = bolttorrent_core::Config::default().interface;
        (!named.is_empty() && !named.eq_ignore_ascii_case(&default))
            || s.torrents
                .iter()
                .any(|t| t.kind == Kind::Air && t.uploaded_bytes > 0)
    }

    /// Air waits for an adapter that was never chosen: the bar over Air's list, «Адаптер не
    /// выбран» in the title and the status bar. Not while the engine still looks for one.
    pub fn needs_adapter(&self) -> bool {
        self.air_on()
            && self
                .snap
                .as_deref()
                .is_some_and(|s| matches!(s.link, Link::Waiting { .. }))
            && !self.adapter_chosen()
    }

    /// «Выбрать адаптер»: Settings → Network, brought to the adapter's row and lit; while Air
    /// is off, to the switch that brings the row there.
    pub fn pick_adapter(&mut self, cx: &mut Context<Self>) {
        let row = if self.air_on() { ADAPTER_ROW } else { AIR_ROW };
        self.open_network_at(row, cx);
    }

    /// «Раздача через VPN…»: Settings → Network, brought to the feature's switch and lit.
    pub fn open_air_setting(&mut self, cx: &mut Context<Self>) {
        self.open_network_at(AIR_ROW, cx);
    }

    fn open_network_at(&mut self, row: &str, cx: &mut Context<Self>) {
        self.open_settings_at(SettingsSection::Network, row, cx);
    }

    /// Settings at `section`, brought to its row `row` (an id), which lights up for a moment.
    pub fn open_settings_at(
        &mut self,
        section: SettingsSection,
        row: &str,
        cx: &mut Context<Self>,
    ) {
        self.settings_start = Some(format!("jump:{row}"));
        self.open_settings(true, Some(section), cx);
    }

    /// Settings → Network, from the connection in the title and the status bar; Air without its
    /// adapter goes straight to the adapter's row.
    pub fn open_connection(&mut self, cx: &mut Context<Self>) {
        let waiting = self.mode == Kind::Air
            && self
                .snap
                .as_deref()
                .is_some_and(|s| matches!(s.link, Link::Waiting { .. }));
        if waiting {
            self.pick_adapter(cx);
        } else {
            self.open_settings(true, Some(SettingsSection::Network), cx);
        }
    }

    /// Air's adapter is or was up: noted once in window.json, so that a missing one reads «Нет
    /// адаптера» from then on (`adapter_chosen`).
    fn note_air_worked(&mut self) {
        if self.prefs.air_worked {
            return;
        }
        self.prefs.air_worked = true;
        if let Some(path) = &self.prefs_path
            && let Err(e) = crate::prefs::save_air_worked(path)
        {
            eprintln!("Could not save the window's settings: {e:#}");
        }
    }

    /// How many torrents of qBittorrent could come over, as last answered (0 until the first
    /// answer); asked again when the answer is half a minute old.
    pub fn qb_waiting(&mut self, cx: &mut Context<Self>) -> usize {
        let (known, fresh) = match self.qb_fresh {
            Some((n, at)) => (n, at.elapsed() < FREE_EVERY),
            None => (0, false),
        };
        if !fresh {
            self.qb_fresh = Some((known, web_time::Instant::now()));
            let call = self.backend.qb_look();
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                if let Ok(look) = call.await {
                    let _ = this.update(cx, |m, cx| {
                        if let Some((n, _)) = m.qb_fresh.as_mut()
                            && *n != look.fresh
                        {
                            *n = look.fresh;
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
        known
    }

    /// «Перенести…»: Settings → Downloads, brought to the row that does it and lit.
    pub fn open_qb_import(&mut self, cx: &mut Context<Self>) {
        self.settings_start = Some(format!("jump:{QB_ROW}"));
        self.open_settings(true, Some(SettingsSection::Downloads), cx);
    }

    /// The free space on `folder`'s disk as last answered (`None` until the first answer);
    /// asked again when the folder changes or the answer is half a minute old.
    pub fn free_space_of(&mut self, folder: &str, cx: &mut Context<Self>) -> Option<u64> {
        let (known, fresh) = match &self.free {
            Some((f, v, at)) if f == folder => (*v, at.elapsed() < FREE_EVERY),
            _ => (None, false),
        };
        if !fresh {
            self.free = Some((folder.to_owned(), known, web_time::Instant::now()));
            let call = self.backend.free_space(folder);
            let asked = folder.to_owned();
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                if let Ok(v) = call.await {
                    let _ = this.update(cx, |m, cx| {
                        if let Some((f, old, _)) = m.free.as_mut()
                            && *f == asked
                            && *old != v
                        {
                            *old = v;
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
        known
    }

    /// The initial destination for interactive downloads only. The remembered folder is taken
    /// only while the last look found it there (`check_add_folder`).
    pub fn add_folder(&self, auto: bool) -> String {
        let default_dir = self.app.as_ref().map_or("", |a| a.download_dir.as_str());
        let there = |f: &str| {
            self.add_folder_there
                .as_ref()
                .is_some_and(|(seen, there)| seen == f && *there)
        };
        self.prefs.add_folder(default_dir, auto, there)
    }

    pub fn set_remember_download_folder(
        &mut self,
        enabled: bool,
        restore: Option<crate::prefs::LastDownload>,
        cx: &mut Context<Self>,
    ) -> bool {
        let path = if self.is_demo() {
            None
        } else {
            self.prefs_path.as_deref()
        };
        let saved = self
            .prefs
            .set_remember_download_folder(enabled, restore, path);
        let ok = saved.is_ok();
        self.prefs_saved(saved, cx);
        if ok {
            self.add_folder_there = None;
            self.check_add_folder(cx);
            cx.notify();
        }
        ok
    }

    /// Looks whether the remembered folder of the add dialogs is there, off the window's thread:
    /// a network drive that went away can keep `is_dir` waiting for seconds. The answer serves
    /// the next opening.
    pub fn check_add_folder(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.prefs.last_download.as_ref().map(|l| l.folder.clone()) else {
            return;
        };
        let path = std::path::PathBuf::from(&folder);
        let look = cx
            .background_executor()
            .spawn(async move { cfg!(target_family = "wasm") || path.is_dir() });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let there = look.await;
            let _ = this.update(cx, |m, _| {
                // A folder check can finish after the user has forgotten or replaced it.
                if m.prefs
                    .last_download
                    .as_ref()
                    .is_some_and(|last| last.folder == folder)
                {
                    m.add_folder_there = Some((folder, there));
                }
            });
        })
        .detach();
    }

    /// A folder chosen by hand in Add Torrent or Add Links, once something was added to it.
    pub fn remember_add_folder(&mut self, folder: &str, cx: &mut Context<Self>) {
        if !self.prefs.remembers_download_folder() {
            return;
        }
        let Some(app) = &self.app else { return };
        let last = crate::prefs::LastDownload {
            folder: folder.to_owned(),
            default_dir: app.download_dir.clone(),
        };
        if !self.is_demo()
            && let Some(path) = &self.prefs_path
        {
            let saved = last.save_to(path);
            self.prefs_saved(saved, cx);
        }
        // A torrent was just added there: it is there.
        self.add_folder_there = Some((last.folder.clone(), true));
        self.prefs.last_download = Some(last);
        cx.notify();
    }

    /// New downloads go to `folder` («Изменить» on the line over the empty Intake): saved as
    /// Settings saves it, with «Отменить» in the toast.
    pub fn set_download_dir(&mut self, folder: String, cx: &mut Context<Self>) {
        let Some(before) = self.app.as_ref().map(|a| a.download_dir.clone()) else {
            return;
        };
        if before == folder {
            return;
        }
        let what = L(
            "Couldn't save the settings",
            "Не удалось сохранить настройки",
        );
        self.save_app_settings(what, move |a| a.download_dir = folder, cx);
        let undo = ToastAction {
            label: L("Undo", "Отменить").to_owned(),
            run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                let back = before.clone();
                m.save_app_settings(what, move |a| a.download_dir = back, cx);
            }),
        };
        self.toast(
            L("Saved: Download folder", "Сохранено: Папка загрузок"),
            ToastTone::Info,
            Some(6),
            Some(undo),
            cx,
        );
    }

    /// Air's adapter by name: the one the engine reports, else the one the settings name; none
    /// before either is known.
    pub fn adapter_name(&self) -> Option<String> {
        self.snap
            .as_deref()
            .map(|s| s.link.adapter().to_owned())
            .filter(|n| !n.is_empty())
            .or_else(|| {
                self.app
                    .as_ref()
                    .map(|a| a.interface.clone())
                    .filter(|n| !n.is_empty())
            })
    }

    /// What the computer does once every download is done, from any of the places that choose
    /// it (the queue tile's menu, the side panel, Classic's menu, the palette). Sleep, shut
    /// down and quit are said in a toast with «Отменить», which puts back the choice before: a
    /// stray click must not leave the computer to switch itself off unnoticed.
    pub fn set_after_done(&mut self, v: AfterDone, cx: &mut Context<Self>) {
        let before = self.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done);
        if before == v {
            return;
        }
        self.store_after_done(v, cx);
        if let Some(id) = self.after_toast.take() {
            self.dismiss(id, cx);
        }
        let text = match v {
            AfterDone::Nothing => return,
            AfterDone::Sleep => L(
                "When everything is downloaded, the computer will go to sleep",
                "Когда всё скачается, компьютер уснёт",
            ),
            AfterDone::Shutdown => L(
                "When everything is downloaded, the computer will shut down",
                "Когда всё скачается, компьютер выключится",
            ),
            AfterDone::Quit => L(
                "When everything is downloaded, BoltTorrent will quit",
                "Когда всё скачается, BoltTorrent закроется",
            ),
        };
        let undo = ToastAction {
            label: L("Undo", "Отменить").to_owned(),
            run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                m.after_toast = None;
                m.store_after_done(before, cx);
            }),
        };
        let id = self.toast(text, ToastTone::Info, Some(8), Some(undo), cx);
        self.after_toast = Some(id);
    }

    fn store_after_done(&mut self, v: AfterDone, cx: &mut Context<Self>) {
        self.save_app_settings(
            L(
                "Couldn't save the setting",
                "Не удалось сохранить настройку",
            ),
            move |app| app.after_done = v,
            cx,
        );
    }

    /// The after-done toast on screen, if any (tests).
    #[cfg(test)]
    pub fn after_toast(&self) -> Option<&Toast> {
        self.after_toast
            .and_then(|id| self.toasts.iter().find(|t| t.id == id))
    }

    fn flush_app_settings(&mut self, cx: &mut Context<Self>) {
        if self.app_in_flight || !self.app_dirty {
            return;
        }
        let Some(sending) = self.app.clone() else {
            self.app_dirty = false;
            return;
        };
        self.app_dirty = false;
        self.app_in_flight = true;
        self.app_sent = std::mem::take(&mut self.app_waiting);
        let what = self.pending_app_what.clone();
        // Only what was changed here goes: the Web UI may have changed the rest meanwhile.
        let base = self.confirmed_app.clone().unwrap_or_else(|| sending.clone());
        let backend = self.backend.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let res = backend.edit_app_settings(base, sending.clone()).await;
            // Read back after a failure too: a part may have been saved (the settings were, the
            // entry of "Start with Windows" was not).
            let fresh = backend.app_settings().await.ok();
            let _ = this.update(cx, |m, cx| {
                m.app_in_flight = false;
                let ok = res.is_ok();
                for waits in m.app_sent.drain(..) {
                    let _ = waits.send(ok);
                }
                match res {
                    // Changed here again meanwhile: the next save is what differs from this one,
                    // not from what the Web UI may have saved since.
                    Ok(()) if m.app_dirty => {
                        m.confirmed_app = Some(sending);
                        m.flush_app_settings(cx);
                    }
                    Ok(()) => {
                        let confirmed = fresh.unwrap_or(sending);
                        m.confirmed_app = Some(confirmed.clone());
                        m.app = Some(confirmed);
                    }
                    Err(e) => {
                        if let Some(fresh) = fresh {
                            m.confirmed_app = Some(fresh);
                        }
                        m.app_dirty = false;
                        m.app = m.confirmed_app.clone();
                        for waits in m.app_waiting.drain(..) {
                            let _ = waits.send(false);
                        }
                        m.failed(&what, &e, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The engine's settings as the last snapshot has them, with every change made here since on
    /// top. Settings shows these and builds the next change on them: two changes made close
    /// together (while a session restarts, say) keep each other.
    pub fn engine_now(&self) -> Option<EngineSettings> {
        let mut s = self.snap.as_deref()?.settings.clone();
        for e in &self.engine_edits {
            (e.shown)(&mut s);
        }
        Some(s)
    }

    /// How many changes are not in a snapshot yet.
    #[cfg(test)]
    pub fn engine_edits_left(&self) -> usize {
        self.engine_edits.len()
    }

    /// The engine options as the next save will build on them.
    pub fn engine_options_now(&self) -> Option<EngineOptions> {
        self.engine_now().map(|s| engine_options_of(&s))
    }

    /// Sends a change of the engine's settings after those of its lane still on their way.
    /// `shown` is the change as `engine_now` has it until a snapshot does. The answer says
    /// whether the engine took it; a refusal is told in a toast and the change is dropped.
    pub fn save_engine_settings(
        &mut self,
        lane: Lane,
        what: impl Into<String>,
        shown: impl Fn(&mut EngineSettings) + 'static,
        call: impl FnOnce(&dyn Backend) -> Call<()> + 'static,
        cx: &mut Context<Self>,
    ) -> Saving {
        self.engine_edit_id += 1;
        let id = self.engine_edit_id;
        self.engine_edits.push(EngineEdit {
            id,
            lane,
            shown: Box::new(shown),
            seen: None,
        });
        let what = what.into();
        let (tx, saved) = oneshot::channel();
        let (over, turn) = oneshot::channel();
        let before = self.engine_turn[lane as usize].replace(turn);
        let backend = self.backend.clone();
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Some(before) = before {
                let _ = before.await;
            }
            let res = call(backend.as_ref()).await;
            drop(over);
            let _ = tx.send(res.is_ok());
            let _ = this.update(cx, |m, cx| {
                match res {
                    Ok(()) => {
                        if let Some(e) = m.engine_edits.iter_mut().find(|e| e.id == id) {
                            e.seen = Some(0);
                        }
                    }
                    Err(e) => {
                        m.engine_edits.retain(|e| e.id != id);
                        m.failed(&what, &e, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        Saving(saved)
    }

    /// A snapshot came: the changes it has go.
    fn settle_engine_edits(&mut self) {
        if self.engine_edits.is_empty() {
            return;
        }
        for e in &mut self.engine_edits {
            if let Some(n) = &mut e.seen {
                *n = n.saturating_add(1);
            }
        }
        let taken = self.engine_edits.iter().all(|e| e.seen.is_some());
        if taken && self.engine_now().as_ref() == self.snap.as_deref().map(|s| &s.settings) {
            self.engine_edits.clear();
            return;
        }
        // In order: without its newer ones an older change would show through again.
        let mut held = Vec::new();
        self.engine_edits.retain(|e| {
            let keep = held.contains(&e.lane) || e.seen.is_none_or(|n| n < EDIT_SNAPSHOTS);
            if keep {
                held.push(e.lane);
            }
            keep
        });
    }

    /// The engine options with a change on top, sent whole.
    pub fn save_engine_options(
        &mut self,
        what: impl Into<String>,
        edit: impl FnOnce(&mut EngineOptions),
        cx: &mut Context<Self>,
    ) -> Saving {
        let Some(mut opts) = self.engine_options_now() else {
            return Saving(oneshot::channel().1);
        };
        edit(&mut opts);
        let next = opts.clone();
        self.save_engine_settings(
            Lane::Options,
            what,
            move |s| {
                s.peer_limit_global = opts.peer_limit_global;
                s.peer_limit_default = opts.peer_limit_default;
                s.max_active_seeds = opts.max_active_seeds;
                s.default_seed_time_mins = opts.default_seed_time_mins;
                s.move_completed_to = opts.move_completed_to.clone();
                s.blocklist = opts.blocklist.clone();
                s.intake_proxy = opts.intake_proxy.clone();
            },
            move |b| b.set_engine_options(next),
            cx,
        )
    }

    // ---- toasts ------------------------------------------------------------------------------

    /// Shows a toast; `ttl` seconds (None: 4, errors stay until closed). Returns its id.
    pub fn toast(
        &mut self,
        text: impl Into<String>,
        tone: ToastTone,
        ttl: Option<u32>,
        action: Option<ToastAction>,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.next_toast += 1;
        let id = self.next_toast;
        let ttl = ttl.unwrap_or(if tone == ToastTone::Error { 0 } else { 4 });
        self.toasts.push(Toast {
            id,
            text: text.into(),
            tone,
            action,
            born: web_time::Instant::now(),
            ttl,
            power: None,
            awards: Vec::new(),
            icon: None,
        });
        // Keep four; drop the oldest plain ones first, so a countdown with its Cancel stays.
        while self.toasts.len() > 4 {
            let i = self
                .toasts
                .iter()
                .position(|t| t.action.is_none())
                .or_else(|| self.toasts.iter().position(|t| t.power.is_none()))
                .unwrap_or(0);
            self.toasts.remove(i);
        }
        if ttl > 0 {
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                cx.background_executor()
                    .timer(Duration::from_secs(ttl as u64))
                    .await;
                let _ = this.update(cx, |m, cx| m.dismiss(id, cx));
            })
            .detach();
        }
        cx.notify();
        id
    }

    pub fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        self.toasts.retain(|t| t.id != id);
        if self.countdown == Some(id) {
            self.countdown = None;
        }
        if self.after_toast == Some(id) {
            self.after_toast = None;
        }
        cx.notify();
    }

    /// Runs a toast's button and closes the toast.
    pub fn run_toast_action(&mut self, id: u64, cx: &mut Context<Self>) {
        let action = self
            .toasts
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.action.clone());
        if let Some(a) = action {
            (a.run)(self, cx);
        }
        self.dismiss(id, cx);
    }

    // ---- the demo address -------------------------------------------------------------------

    /// What `--mode/--open/--pick/...` asked for, once the first snapshot is here.
    pub fn apply_start(&mut self, o: StartOptions, cx: &mut Context<Self>) {
        if let Some(m) = o.mode {
            self.mode = m;
            self.settle_mode();
        }
        let list = self.torrents_of(self.mode);
        let pick = match &o.pick {
            Some(p) => {
                let p = p.to_lowercase();
                list.iter().find(|t| t.name.to_lowercase().contains(&p))
            }
            None => list.iter().find(|t| t.state != StateName::Error),
        }
        .or(list.first())
        .map(|t| t.info_hash.clone());
        let bulk: Vec<String> = list
            .iter()
            .filter(|t| t.state != StateName::Error)
            .take(o.bulk)
            .map(|t| t.info_hash.clone())
            .collect();
        if let Some(h) = &pick {
            self.set_selected(Some(h.clone()));
        }
        let tab = o
            .tab
            .and_then(|n| DetailsTab::ALL.get(n.saturating_sub(1)).copied());
        if o.stats_period.is_some() {
            self.prefs.stats.period = o.stats_period.clone();
        }
        if let Some(flow) = o.stats_flow {
            self.prefs.stats.flow = flow;
        }
        self.stats_hover = o.stats_hover.clone();
        self.settings_start = o.settings_show.clone();
        match o.open.as_deref() {
            Some("stats") => self.open_stats(cx),
            Some("details") if pick.is_some() => self.open_details(pick.clone(), tab, cx),
            Some("gate") => {
                self.gate_folder_name = o.folder_name.clone();
                self.gate_folder = o.folder.clone();
                self.gate_names = o.rename.clone();
                self.gate = Some(Gate {
                    kind: self.mode,
                    source: (!o.src_none).then(|| {
                        Source::File(o.src.clone().unwrap_or_else(|| {
                            "C:\\Users\\you\\Downloads\\Fedora-Workstation-Live-43.torrent".into()
                        }))
                    }),
                })
            }
            Some("settings") => self.open_settings(true, o.section, cx),
            Some("updates") => {
                self.show_updates(crate::views::settings::updates::UPDATE_ROW, cx)
            }
            Some("logs") => self.logs_open = true,
            Some("rss") => {
                self.rss_open = true;
                self.rss_start = o.rss.clone();
            }
            Some("search") => {
                self.search_open = true;
                self.search_query = o.q.clone().unwrap_or_default();
            }
            Some("create") => self.create_open = true,
            Some("remote") => self.remote_open = true,
            Some("plugins") => self.plugins_open = true,
            Some("fixes") => self.open_fixes(true, cx),
            Some("addpeers") => self.add_peers_for = pick.clone(),
            Some("replacetrackers") => self.replacing_trackers = pick.clone().map(|h| vec![h]),
            Some("exportsettings") => self.settings_file = Some(SettingsFile::Export),
            Some("importsettings") => {
                let file = o.src.clone().unwrap_or_else(|| {
                    "C:\\Users\\you\\Documents\\BoltTorrent-settings-2026-12-18.json".into()
                });
                self.settings_file = Some(SettingsFile::Import(file.into()));
            }
            Some("sessionstats") => self.session_stats_open = true,
            Some("health") => self.health_open = true,
            Some("remove") => self.removing = pick.clone().map(|h| vec![h]),
            Some("links") => self.links = Some(
                "magnet:?xt=urn:btih:5a8062c076fa85e8056451c0d9aa04349ae27909&dn=Big+Buck+Bunny\n\
                     magnet:?xt=urn:btih:2c6b6858d61da9543d4231a71db4b1c9264b0685&dn=Sintel\n\
                     https://releases.example.org/arch-2026.12.01.torrent"
                    .to_owned(),
            ),
            Some("edit") => {
                self.editing = if bulk.is_empty() {
                    pick.clone().map(|h| vec![h])
                } else {
                    Some(bulk.clone())
                }
            }
            Some("events") => {
                self.logs_open = true;
                self.logs_events = true;
            }
            Some("palette") => self.palette_open = true,
            Some("lock") => self.win.locked = true,
            Some("confirm") => {
                let n = crate::views::session_ctl::active_now(self);
                self.win.confirm = Some(crate::views::session_ctl::exit_question(
                    n,
                    std::rc::Rc::new(|_, _| {}),
                ));
            }
            Some("logpeers") => {
                self.logs_open = true;
                self.win.logs_peers = true;
            }
            Some("look") => self.picking_look = true,
            Some("usefolder") => {
                if let Some(h) = pick.clone() {
                    let name = self.torrent(&h).map(|t| t.name.clone()).unwrap_or_default();
                    let dir = format!("D:\\Video\\{name}");
                    crate::views::dialogs::use_folder::ask_about(cx.entity(), h, dir, cx);
                }
            }
            Some("achievements") => self.achievements_open = true,
            // "player": the in-window player is gone; Play opens the owner's player.
            _ => {}
        }
        if let Some(v) = o.view {
            self.view = v;
        }
        if !bulk.is_empty() {
            self.picked = bulk;
        }
        if o.chart.is_some() {
            self.prefs.charts.tile = o.chart.unwrap_or_default();
            self.prefs.charts.pane = o.chart;
            self.load_trends(cx);
        }
        if let (Some((a, b)), Some(h)) = (o.brush, &self.history) {
            let end = h.end_unix;
            let brush = Brush {
                from: end.saturating_sub(a * 60),
                to: end.saturating_sub(b * 60),
            };
            self.set_brush(Some(brush), cx);
        }
        if let Some(t) = o.toast.as_deref() {
            self.demo_toasts(t, cx);
        }
        if o.indexers_none && self.is_demo() {
            // The demo engine answers at once: the search window reads the empty list.
            let call = self.backend.set_indexers(Vec::new());
            self.act(
                L(
                    "Couldn't change the indexers",
                    "Не удалось изменить индексаторы",
                ),
                call,
                cx,
            )
            .detach();
        }
        cx.notify();
    }

    /// `--film`'s «open <what>»: what `--open` would show, in the middle of a run.
    pub fn film_open(&mut self, what: &str, cx: &mut Context<Self>) {
        let o = StartOptions {
            open: Some(what.to_owned()),
            mode: Some(self.mode),
            ..StartOptions::default()
        };
        self.apply_start(o, cx);
    }

    /// `--film`'s «toast <kind>».
    pub fn film_toast(&mut self, which: &str, cx: &mut Context<Self>) {
        self.demo_toasts(which, cx);
    }

    /// `--toast`: the toasts the demo engine never sends by itself, to photograph them.
    fn demo_toasts(&mut self, which: &str, cx: &mut Context<Self>) {
        let all = which == "all";
        if all || which == "info" {
            let text = L(
                "Added: Arch Linux 2026.12.01",
                "Добавлено: Arch Linux 2026.12.01",
            );
            self.toast(text, ToastTone::Ok, Some(600), None, cx);
        }
        if all || which == "error" {
            // What the engine answers when the torrent was removed meanwhile.
            let e = anyhow::anyhow!("Torrent not found in the list");
            self.failed(L("Couldn't pause", "Не удалось поставить на паузу"), &e, cx);
        }
        if all || which == "countdown" {
            self.countdown(AfterDone::Sleep, 60, cx);
        }
        // Not in "all": the toasts' own picture keeps its note, error and countdown.
        if which == "achievement" {
            self.demo_achievement_toasts(cx);
        }
        if which == "rank" {
            let list: Vec<Grown> = (self.snap.iter().flat_map(|s| &s.torrents))
                .filter_map(|t| {
                    Some(Grown {
                        hash: t.info_hash.clone(),
                        name: t.name.clone(),
                        rank: Rank::of(crate::present::copies(t))?,
                    })
                })
                .take(3)
                .collect();
            self.grown_note(list, cx);
        }
    }
}

/// Builds a full `EngineOptions` snapshot payload for `set_engine_options`.
pub fn engine_options_of(s: &EngineSettings) -> EngineOptions {
    EngineOptions {
        peer_limit_global: s.peer_limit_global,
        peer_limit_default: s.peer_limit_default,
        max_active_seeds: s.max_active_seeds,
        default_seed_time_mins: s.default_seed_time_mins,
        move_completed_to: s.move_completed_to.clone(),
        blocklist: s.blocklist.clone(),
        intake_proxy: s.intake_proxy.clone(),
    }
}

/// Now, in unix seconds.
pub fn unix_now() -> u64 {
    crate::clock::now()
        .duration_since(web_time::UNIX_EPOCH)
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

    /// Audit 9: a download's chart shows what came in, minute by minute, counted by the window.
    #[test]
    fn received_counts_bytes_per_minute_from_the_first_snapshot() {
        let mut r = Received::default();
        let t0 = 60 * 1000 + 5;
        // The first snapshot only says where it stands: nothing counted.
        r.note(500, t0, true);
        r.note(800, t0 + 1, true);
        // A check rereads the files: what it adds is no download.
        r.note(900, t0 + 2, false);
        r.note(1000, t0 + 3, true);
        let (v, counted) = r.minutes(t0 + 3);
        assert_eq!(v.len(), 30);
        assert_eq!((v[29], counted), (400, 1));
        // Three minutes later, two quiet minutes in between.
        r.note(1500, t0 + 180, true);
        let (v, counted) = r.minutes(t0 + 180);
        assert_eq!(&v[26..], &[400, 0, 0, 500]);
        assert_eq!(counted, 4);
        // An hour on, the half hour is all quiet and all counted.
        let (v, counted) = r.minutes(t0 + 3600);
        assert!(v.iter().all(|&b| b == 0));
        assert_eq!(counted, 30);
    }
}
