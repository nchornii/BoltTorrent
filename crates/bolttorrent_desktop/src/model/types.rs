//! The words the window's state is told in: tabs, filters, orders, sections of Settings, what a dialog or
//! a toast holds.

use super::*;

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
        DetailsTab::Files,
        DetailsTab::Journal,
        DetailsTab::Peers,
        DetailsTab::Trackers,
        DetailsTab::Sources,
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
        SettingsSection::Access,
        SettingsSection::Search,
        SettingsSection::Rss,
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
            "queue" | "seeding" => Some(SettingsSection::Connections),
            "peers" => Some(SettingsSection::Network),
            "proxy" => Some(SettingsSection::Privacy),
            "remote" | "webui" => Some(SettingsSection::Access),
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
            SettingsSection::Connections => L("Queue and seeding", "Очередь и раздача"),
            SettingsSection::Network => L("Network", "Сеть"),
            SettingsSection::Privacy => L("Privacy", "Приватность"),
            SettingsSection::Search => L("Search", "Поиск"),
            SettingsSection::Rss => L("RSS", "RSS"),
            SettingsSection::Access => L("Remote access", "Удалённый доступ"),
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

impl ToastAction {
    pub fn new(
        label: impl Into<String>,
        run: impl Fn(&mut AppModel, &mut Context<AppModel>) + 'static,
    ) -> Self {
        ToastAction { label: label.into(), run: Rc::new(run) }
    }

    /// «Отменить»: puts back what was there before.
    pub fn undo(run: impl Fn(&mut AppModel, &mut Context<AppModel>) + 'static) -> Self {
        Self::new(L("Undo", "Отменить"), run)
    }
}

/// «Качать новые серии» pressed on a search result: RSS opens on the page that makes the rule.
#[derive(Clone, Debug, Default)]
pub struct LikeFrom {
    pub title: String,
    /// It is in the list, or was downloaded.
    pub had: bool,
    /// The feeds that have releases of the same name.
    pub feeds: Vec<String>,
    /// None of them has: the search itself becomes a feed.
    pub search: Option<NewFeed>,
}

/// A search of an indexer as a feed that is not added yet.
#[derive(Clone, Debug)]
pub struct NewFeed {
    pub url: String,
    pub name: String,
}

/// The dialog of the settings file (`dialogs::settings_file`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsFile {
    Export,
    /// The file chosen.
    Import(PathBuf),
}

/// A list of speeds the menus offer (`SpeedLists`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedList {
    Down,
    Up,
    /// The limits of one torrent, both ways.
    Torrent,
}

impl SpeedList {
    pub const ALL: [SpeedList; 3] = [SpeedList::Down, SpeedList::Up, SpeedList::Torrent];

    pub fn key(self) -> &'static str {
        match self {
            SpeedList::Down => "down",
            SpeedList::Up => "up",
            SpeedList::Torrent => "torrent",
        }
    }
}

/// What the dialog of the speeds is open for (`dialogs::speeds`, issue #60).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpeedAsk {
    /// «Other…»: a limit typed once, for everything or for these torrents.
    Once { up: bool, torrents: Vec<String> },
    /// «Edit speeds…», the caret in this list.
    Lists(SpeedList),
}

#[derive(Clone)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub tone: ToastTone,
    pub action: Option<ToastAction>,
    /// When it came.
    pub born: std::time::Instant,
    /// Since when its clock runs (the executor's), moved on by the time it stood still, and how
    /// many seconds it stays (0: until closed): `model_toasts.rs`.
    pub since: std::time::Instant,
    pub ttl: u32,
    /// How often the same was said while it was out.
    pub times: u32,
    /// What several like it have in common, and what each told of (`AppModel::toast_joined`).
    pub topic: Option<&'static str>,
    pub items: Vec<String>,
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

pub(super) fn power_message(action: AfterDone, seconds: u64) -> String {
    let d = duration(seconds);
    match action {
        AfterDone::Shutdown => Lf!(
            "All downloaded. The computer shuts down in {d}.",
            "Всё скачано. Через {d} компьютер выключится.",
        ),
        AfterDone::Quit => Lf!(
            "All downloaded. BoltTorrent quits in {d}.",
            "Всё скачано. Через {d} BoltTorrent закроется.",
        ),
        _ => Lf!(
            "All downloaded. The computer goes to sleep in {d}.",
            "Всё скачано. Через {d} компьютер уснёт.",
        ),
    }
}

/// The toast of a clear of a journal: how many entries left the list.
pub(super) fn cleared_text(n: usize) -> String {
    match n {
        1 => L("Entry cleared", "Запись убрана").to_owned(),
        n => Lf!("Entries cleared: {n}", "Убрано записей: {n}"),
    }
}

/// «Couldn't …: reason.» in the reader's words, and, where the reason is known, what to do about it.
pub fn failed_text(what: &str, e: &anyhow::Error) -> String {
    let raw = format!("{e:#}");
    let lower = raw.to_lowercase();
    // The engine's reason in the reader's words, after the colon.
    let why = crate::present::after_colon(&crate::present::engine_text(&raw));
    let why = why.trim_end_matches(crate::i18n::STOPS);
    let hint = if lower.contains("adapter") || lower.contains("адаптер") {
        L(
            " Wait for the adapter and try again.",
            " Дождитесь адаптера и повторите.",
        )
    } else {
        ""
    };
    format!("{what}{colon}{why}{end}{hint}", colon = crate::i18n::colon(), end = crate::i18n::stop().trim_end())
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
