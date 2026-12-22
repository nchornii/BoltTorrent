//! Settings in the «Группы» look (round 11): a dialog over nearly the whole window (`card_size`,
//! round 25), with the sections down the left (232 px: «Настройки», the search, the groups of
//! sections, «Клавиши» pinned at the bottom) and the open one on the right (a 64 px header with
//! its name and what it holds, then its groups of rows, all of them open). With room enough a
//! column stands beside the page and does not scroll with it (`aside`): the table of contents
//! «На этой странице» (`toc`, round 26), on Appearance the preview. The open section is
//! `AppModel::settings_section`; `open_settings(true, Some(section), cx)` opens it at one.
//! Language and theme are `AppModel::set_lang` / `set_theme` (saved in window.json, applied at
//! once); the rest goes to the engine (`set_limits`, `set_engine_options`, …) or to the app's
//! settings (`set_app_settings`), the moment it changes, and the toast «Сохранено: … ·
//! Отменить» at the bottom can take it back for 6 s (`saved`).
//!
//! The search finds rows: the pages listed in `row_search` are built in a search pass and only
//! their rows that answer are shown, live, under the crumb of their section; the other pages are
//! found by section. How to build a page: the documentation of `ui`.
//!
//! One module per page or part of one: `general` (General), `appearance`, `layout`,
//! `downloads` (+ `disk`, `watch_opts`, and the categories and watch folders in `privacy`),
//! `speed`, `connections` (+ `limits`, `peerlist`), `network` (+ `netx`, `i2p`), `privacy`,
//! `search`, `search_plugins`, `alerts` (Notifications, RSS), `access` (+ `webui`), `advanced`
//! (+ `behaviour`); the real defaults are in `defaults`; the pieces they share are in `ui`.

mod access;
mod advanced;
mod alerts;
mod appearance;
mod behaviour;
mod category_rules;
mod connections;
mod defaults;
mod disk;
mod downloads;
pub(in crate::views) mod found;
mod general;
pub(in crate::views) mod help;
mod layout;
mod limits;
mod network;
mod netx;
mod i2p;
mod peerlist;
mod preview;
mod privacy;
mod qb_import;
mod read_cache;
mod rotation;
mod search;
mod search_plugins;
mod speed;
pub mod updates;
pub(in crate::views) mod ui;
mod watch_opts;
mod webui;
/// Every saver of this card: quick changes keep each other, «Сохранено» only after the engine
/// said yes, «Отменить» puts back what was there.
#[cfg(test)]
mod savers_test;

use crate::theme::KeyStop as _;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AnyWindowHandle, AppContext as _, AsyncApp,
    Bounds, ClickEvent, Context, Div, Entity, FocusHandle, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _,
    PathPromptOptions, Pixels, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, canvas, div,
    point, prelude::FluentBuilder as _, px,
};
use serde::{Serialize, de::DeserializeOwned};

use crate::{
    api::{
        AdapterInfo, AppSettings, Associations, EngineOptions, EngineSettings, Indexer, Snapshot,
    },
    i18n::{L, Lang, lang},
    model::{AppModel, Lane, Saving, SettingsSection, ToastAction, ToastTone},
    motion,
    prefs::Look,
    tabs::TabId,
    theme::{self, Palette, size as sz},
    views::{
        dialogs::{
            At, dialog_top, DialogFocus, Menus, Shown, card_at, close_button,
            icon_button, inert_cover, press_shade, scroll_thumb, smoke_still, tip,
        },
        smoke,
    },
};

/// The text boxes of the sections, each with its own way of saving.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Up,
    Down,
    SchFrom,
    SchTo,
    SchUp,
    SchDown,
    PeersGlobal,
    PeersDefault,
    Seeds,
    SeedTime,
    /// Downloads at once (1–10).
    Downloads,
    AirPort,
    /// The regular network's port (Intake's), set with its «Задать» like Air's.
    IntakePort,
    Blocklist,
    Proxy,
    RunOnDone,
    ApiPort,
    DiskGuardMinGb,
    CatName,
    /// The new name of the category whose pencil was pressed.
    CatRename,
    /// The name the user gives a tab of the title bar (Layout).
    TabName(TabId),
    // qBittorrent parity (limits.rs): Quiet mode limits, share limits, queue, slots.
    AltUp,
    AltDown,
    Inactive,
    MaxActive,
    SlowDown,
    SlowUp,
    SlowSecs,
    Slots,
    SlotsTorrent,
    PeerRequests,
    /// Issue #37: minutes between two looks at which seeds are needed most, and the least one
    /// seeds for.
    RotationInterval,
    RotationMinActive,
    // Behaviour and Advanced (behaviour.rs): timeouts, refresh, quitting, the log file.
    ConnTimeout,
    RwTimeout,
    RefreshMs,
    ShutdownSecs,
    LogBackupKib,
    LogKeep,
    /// Downloads whose files are checked at once.
    MaxChecking,
    /// The read cache for uploading (issue #37): its RAM in MiB, and the longest read.
    ReadCacheMib,
    LongestReadKib,
    /// The first DHT nodes (text).
    DhtNodes,
    /// The lock's new password (Enter saves its hash).
    LockPw,
    /// A box of the category whose options are open (`category_rules`).
    Cat(category_rules::CatBox),
    /// The ending of unfinished files (disk.rs).
    IncompleteSuffix,
}

/// A text box and what it last showed of the saved value (React's `useEffect(…, [value])`: a
/// new saved value replaces the text and clears the error).
struct Field {
    state: Entity<InputState>,
    error: Option<String>,
    synced: Option<String>,
    placeholder: Option<(Lang, String)>,
}

/// Something read from the engine when its section opens.
enum Load<T> {
    Loading,
    Failed,
    Ready(T),
}

/// The saves of one file, one at a time and the newest last. The engine runs calls side by
/// side, so two quick changes could land in the wrong order and the older one win; here a save
/// asked for while another is on its way waits for it, and of those waiting only the newest
/// goes (`merge` folds a waiting one into the next, e.g. to keep a typed password).
pub(super) struct Turns<T> {
    busy: bool,
    next: Option<T>,
    /// The toast of the change saved last with the save on its way, and with the next one.
    said: Option<Announce>,
    next_said: Option<Announce>,
}

impl<T> Default for Turns<T> {
    fn default() -> Self {
        Self {
            busy: false,
            next: None,
            said: None,
            next_said: None,
        }
    }
}

impl<T> Turns<T> {
    /// `v` is to be saved: it goes now (`Some`) or after the save on its way (`None`).
    pub(super) fn ask(&mut self, v: T, merge: impl FnOnce(T, T) -> T) -> Option<T> {
        if !self.busy {
            self.busy = true;
            return Some(v);
        }
        self.next = Some(match self.next.take() {
            Some(old) => merge(old, v),
            None => v,
        });
        None
    }

    /// The toast for the change `ask` was just called with.
    pub(super) fn announce(&mut self, a: Option<Announce>) {
        if self.next.is_some() {
            self.next_said = a;
        } else {
            self.said = a;
        }
    }

    /// The save on its way came back (`ok`: it was saved): the one to send next, if any (else
    /// the turn is over), and the toast to show now.
    pub(super) fn done(&mut self, ok: bool) -> (Option<T>, Option<Announce>) {
        let next = self.next.take();
        self.busy = next.is_some();
        let said = std::mem::replace(&mut self.said, self.next_said.take());
        (next, said.filter(|_| ok))
    }

    /// Whether a save is on its way (a reload now could show the value before it).
    pub(super) fn busy(&self) -> bool {
        self.busy
    }
}

/// The newer of two waiting saves (most files have nothing to keep from the older one).
pub(super) fn newest<T>(_: T, new: T) -> T {
    new
}

/// One indexer being edited: the tick and its three boxes.
struct IdxRow {
    enabled: bool,
    name: Entity<InputState>,
    url: Entity<InputState>,
    key: Entity<InputState>,
}

/// A number setting, for `SettingsView::num_row`: its box (`Key`, saved by `save_number`), title
/// and saved value; then `.hint(..)`, `.unit(..)` (inside the box), `.empty(..)` (what an empty
/// box means, shown in it: «без предела» unless said otherwise), `.sub(parent_on)` (a dependent
/// row) and `.default(d)` (its REAL default: the changed mark and «Вернуть как было»).
pub(super) struct Num {
    key: Key,
    title: SharedString,
    value: Option<u32>,
    hint: Option<SharedString>,
    unit: SharedString,
    empty: SharedString,
    parent: Option<bool>,
    default: Option<Option<u32>>,
}

impl Num {
    pub(super) fn new(key: Key, title: impl Into<SharedString>, value: Option<u32>) -> Self {
        Num {
            key,
            title: title.into(),
            value,
            hint: None,
            unit: SharedString::default(),
            empty: L("no limit", "без предела").into(),
            parent: None,
            default: None,
        }
    }

    pub(super) fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub(super) fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }

    pub(super) fn empty(mut self, empty: impl Into<SharedString>) -> Self {
        self.empty = empty.into();
        self
    }

    pub(super) fn sub(mut self, parent_on: bool) -> Self {
        self.parent = Some(parent_on);
        self
    }

    pub(super) fn default(mut self, default: Option<u32>) -> Self {
        self.default = Some(default);
        self
    }
}

/// The pages built from groups and rows (`ui`): the settings search looks into their rows.
/// The others are found by their section's name, description and keywords. Add a page here once
/// all of it is groups and rows.
fn row_search(s: SettingsSection) -> bool {
    matches!(
        s,
        SettingsSection::Downloads
            | SettingsSection::Connections
            | SettingsSection::Appearance
            | SettingsSection::General
            | SettingsSection::Layout
            | SettingsSection::Network
            | SettingsSection::Privacy
            | SettingsSection::Access
            | SettingsSection::Keys
            | SettingsSection::Notifications
            | SettingsSection::Speed
            | SettingsSection::Search
            | SettingsSection::Rss
            | SettingsSection::Advanced
    )
}

/// The name of the group of sections `s` is in («Передача» for Downloads), for the crumb of a
/// search result.
fn group_of(s: SettingsSection) -> &'static str {
    nav_groups()
        .into_iter()
        .find(|(_, secs)| secs.contains(&s))
        .map_or(L("System", "Система"), |(g, _)| g)
}

/// The sections in the order of the menu, «Клавиши» last.
fn menu_order() -> impl Iterator<Item = SettingsSection> {
    nav_groups()
        .into_iter()
        .flat_map(|(_, secs)| secs.iter().copied())
        .chain(std::iter::once(SettingsSection::Keys))
}

/// What «Отменить» runs: it saves what was there before the change.
type Undo = Box<dyn FnOnce(&mut SettingsView, &mut Context<SettingsView>)>;

/// What a folder row does with the folder picked (or None: cleared).
pub(super) type SaveFolder = Rc<dyn Fn(&mut SettingsView, Option<String>, &mut Context<SettingsView>)>;

/// The toast of a change still on its way to the engine: the row it names and how to take the
/// change back (`announce_later`).
pub(super) struct Announce {
    name: Option<SharedString>,
    undo: Undo,
}

/// The change saved last: what the toast names, and how to take it back.
struct Saved {
    name: Option<SharedString>,
    /// The name is the whole text (no «Сохранено:» before it).
    whole: bool,
    undo: Option<Undo>,
    gen_: u64,
}

/// How long the toast «Сохранено · Отменить» stays.
const SAVED_FOR: Duration = Duration::from_secs(6);

/// «Вернуть всё» of «Изменено вами», one row at a time: a row's reset is found when the page is
/// drawn, so the next one goes once the one before reads as done (or after `BULK_PATIENCE`
/// looks).
struct Bulk {
    /// The rows still to put back, in order.
    todo: Vec<SharedString>,
    /// The row being put back and how many looks it has had.
    current: Option<(SharedString, u32)>,
    /// What «Отменить» runs for each change made, in order.
    undos: Vec<Undo>,
    /// How many rows went back to their defaults.
    done: usize,
}

/// How often «Вернуть всё» looks whether the row it put back took, and how many looks it
/// waits before it goes on.
const BULK_STEP: Duration = Duration::from_millis(80);
const BULK_PATIENCE: u32 = 20;

/// «Часто нужно» of a section: the rows people come for most, as (row id, link text).
/// The rows «Часто нужно» links to on page `s` (the headless test opens each page and looks
/// for them).
#[cfg(test)]
pub(crate) fn often_ids(s: SettingsSection, air: bool, look: Look) -> Vec<&'static str> {
    section_often(s, air, look).into_iter().map(|(id, _)| id).collect()
}

/// The rows of every page that say a word starting with `q`, by id.
#[cfg(test)]
pub(crate) fn rows_saying(
    view: &mut SettingsView,
    q: &str,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<String> {
    let (Some(app), Some(snap)) = (view.app(cx), view.model.read(cx).snap.clone()) else {
        return Vec::new();
    };
    view.load_for_search(cx);
    let p = theme::colors(cx);
    let mut out = Vec::new();
    for s in menu_order().filter(|s| row_search(*s)) {
        ui::search_begin(q);
        let _ = view.page(s, &app, &snap, &p, window, cx);
        out.extend(ui::search_ids());
        assert!(!section_desc(s).to_lowercase().contains(q), "{s:?}: the line under its name");
    }
    out
}

/// `air`: Air is on, and its rows are there to link to; `look`: the window's, whose panels Layout
/// links to.
fn section_often(
    s: SettingsSection,
    air: bool,
    look: Look,
) -> Vec<(&'static str, &'static str)> {
    use SettingsSection::*;
    match s {
        General if cfg!(target_family = "wasm") => vec![
            ("set-lang-row", L("Language", "Язык")),
            ("set-confirm-remove", L("Confirmations", "Подтверждения")),
        ],
        General => vec![
            ("set-lang-row", L("Language", "Язык")),
            ("set-tray", L("Close to the tray", "Закрывать в трей")),
            ("set-autostart", L("Start with Windows", "Запуск с Windows")),
            ("set-assoc-torrent", L(".torrent files", "Файлы .torrent")),
        ],
        // Not the look and the themes: they open the page.
        Appearance => vec![
            ("set-text-row", L("Text size", "Размер текста")),
            ("set-density-row", L("Density", "Плотность")),
            ("set-font-row-text", L("Font", "Шрифт")),
            ("set-motion-row", L("Motion", "Анимация")),
        ],
        Layout if look == Look::Classic => vec![
            ("lay-tabs-row", L("Tabs", "Вкладки")),
            ("lay-pane-row", L("Details pane", "Панель подробностей")),
            ("lay-columns-row", L("Table columns", "Колонки таблицы")),
        ],
        Layout => vec![
            ("lay-tabs-row", L("Tabs", "Вкладки")),
            ("lay-tiles-row", L("Tiles", "Плитки")),
            ("lay-insp-row", L("Details column", "Колонка подробностей")),
        ],
        Notifications => vec![
            ("set-al-show", L("Notifications", "Уведомления")),
            ("set-al-on-done", L("Program when done", "Программа после загрузки")),
            ("set-al-mail", L("E-mail", "Письмо")),
        ],
        Downloads => vec![
            ("set-dl-dir", L("Download folder", "Папка загрузок")),
            ("set-dl-dialog", L("Add dialog", "Окно добавления")),
            ("set-cat-new", L("Categories", "Категории")),
            ("set-watch-on", L("Watched folders", "Папки слежения")),
        ],
        Speed => vec![
            ("set-num-Up", L("Upload limit", "Предел отдачи")),
            ("set-num-Down", L("Download limit", "Предел загрузки")),
            ("set-sch-on", L("Schedule", "Расписание")),
        ],
        Connections => vec![
            ("set-num-Downloads", L("Downloads at once", "Качать одновременно")),
            ("set-ratio-row", L("Seed up to a ratio", "Раздавать до рейтинга")),
            ("set-num-PeersGlobal", L("Peers in all", "Пиров всего")),
        ],
        Network => {
            let mut v = vec![
                ("set-in-port-row", L("Port", "Порт")),
                ("set-in-adapter", L("Network adapter", "Сетевой адаптер")),
                ("set-in-upnp", "UPnP"),
            ];
            if air {
                v.push((crate::model::ADAPTER_ROW, L("VPN adapter", "Адаптер VPN")));
            }
            v
        }
        Privacy => vec![
            ("set-proxy", L("Proxy", "Прокси")),
            ("set-blocklist", L("IP blocklist", "Чёрный список")),
            ("set-net-anon", L("Anonymous mode", "Анонимный режим")),
        ],
        Search => vec![
            ("set-plug-row", L("Search plugins", "Плагины")),
            ("set-plug-py-row", L("Python", "Python")),
            ("set-idx-how", L("Torznab indexers", "Индексаторы Torznab")),
        ],
        Rss => vec![
            ("set-rss-open-row", L("Feeds and rules", "Ленты и правила")),
            ("set-rss-fetch", L("Checking feeds", "Проверка лент")),
            ("set-rss-auto", L("Auto-download", "Автозагрузка")),
        ],
        Access => vec![
            ("set-web-on", L("Web UI", "Веб-интерфейс")),
            ("set-web-addr-row", L("Address and port", "Адрес и порт")),
            ("set-api", L("Local HTTP API", "HTTP API")),
        ],
        Advanced => vec![
            ("set-log-level-row", L("Log detail", "Подробность журнала")),
            ("set-open-log-row", L("Program log", "Журнал программы")),
            ("set-num-RefreshMs", L("Window refresh", "Обновление окна")),
        ],
        Keys => Vec::new(),
    }
}

pub(crate) fn section_svg(s: SettingsSection) -> &'static str {
    match s {
        SettingsSection::General => "toggle-right",
        SettingsSection::Appearance => "palette",
        SettingsSection::Layout => "layout-dashboard",
        SettingsSection::Notifications => "bell",
        SettingsSection::Downloads => "download",
        SettingsSection::Speed => "gauge",
        SettingsSection::Connections => "network",
        SettingsSection::Network => "shield-check",
        SettingsSection::Privacy => "spy",
        SettingsSection::Search => "telescope",
        SettingsSection::Rss => "rss",
        SettingsSection::Access => "monitor-smartphone",
        SettingsSection::Advanced => "wrench",
        SettingsSection::Keys => "keyboard",
    }
}

pub use alerts::{ALERTS_KEYWORDS, RSS_KEYWORDS};

fn section_desc(s: SettingsSection) -> &'static str {
    match s {
        SettingsSection::General => L(
            "Language, startup, tray, sleep, confirmations, .torrent files",
            "Язык, запуск, трей, сон компьютера, подтверждения, .torrent",
        ),
        // One line in the header at 960 px and 125 % text (about 60 letters); a Mac's smaller
        // window gives them two.
        SettingsSection::Appearance => L(
            "Window look, themes, accent, fonts, text size and density",
            "Вид окна, темы, акцент, шрифты, размер текста и плотность",
        ),
        SettingsSection::Layout => L(
            "Tabs, panels and where they dock, table columns and tiles",
            "Вкладки, панели и где они стоят, колонки таблицы и плитки",
        ),
        SettingsSection::Notifications => L(
            "Notifications, a program to run and an e-mail when done",
            "Уведомления, запуск программы и письмо о\u{a0}готовой загрузке",
        ),
        SettingsSection::Downloads => L(
            "Save folders, disk space, adding, categories, watch folders",
            "Куда сохранять, место на диске, добавление, категории",
        ),
        SettingsSection::Speed => L(
            "Speed limits, Quiet mode and schedule",
            "Пределы скорости, тихий режим и расписание",
        ),
        SettingsSection::Connections => L(
            "How many peers and downloads at once, when to stop seeding",
            "Сколько пиров и загрузок сразу, когда прекращать раздачу",
        ),
        SettingsSection::Network => L(
            "How BoltTorrent reaches the network and finds peers",
            "Как BoltTorrent выходит в\u{a0}сеть и находит пиров",
        ),
        SettingsSection::Privacy => L(
            "Who not to connect to, proxy and anonymous mode",
            "С\u{a0}кем не соединяться, прокси и анонимный режим",
        ),
        SettingsSection::Search => L(
            "Search plugins, Python, search tabs and Torznab indexers",
            "Поисковые плагины, Python, вкладки поиска и индексаторы Torznab",
        ),
        SettingsSection::Rss => L(
            "Feed checks, items kept, auto-download and the episode filter",
            "Проверка лент, число записей, автозагрузка и фильтр эпизодов",
        ),
        SettingsSection::Access => L(
            "Control BoltTorrent from other programs and a browser",
            "Управление BoltTorrent из других программ и из браузера",
        ),
        SettingsSection::Advanced => L(
            "Log and fine tuning: timeouts, DHT nodes, quitting",
            "Журнал и тонкая настройка: тайм-ауты, узлы DHT, выход",
        ),
        SettingsSection::Keys => L(
            "Keyboard shortcuts across navigation, queue, and speed chart",
            "Горячие клавиши для навигации, очереди и графика скорости",
        ),
    }
}

fn section_keywords(s: SettingsSection) -> &'static str {
    match s {
        SettingsSection::General => {
            "update version release export import backup обновление версия экспорт импорт копия language eta seconds time left tray startup launch notifications magnet associations window confirm exit remove lock password recheck speed title paused motw wake sleep защита экран сон язык папка секунды осталось трей автозапуск уведомления ссылки подтверждение выход удаление блокировка пароль заголовок"
        }
        SettingsSection::Appearance => {
            "theme dark light look tablo classic colors accent font size density corners motion mica тема тёмная светлая вид окна табло классика цвет акцент шрифт размер плотность углы анимация оформление"
        }
        SettingsSection::Layout => {
            "tabs rename merge panels columns dock tiles move вкладки переименовать объединить панели колонки плитки раскладка"
        }
        SettingsSection::Notifications => alerts::ALERTS_KEYWORDS,
        SettingsSection::Downloads => downloads::DOWNLOADS_KEYWORDS,
        SettingsSection::Speed => {
            "limit upload download quiet bandwidth alternative utp lan overhead schedule hours days calendar weekdays weekends скорость лимит тихо запасная локальная служебные расписание часы дни будни выходные"
        }
        SettingsSection::Connections => {
            "peers queue ratio time slots slow inactive idle share action remove super seeding requests outgoing country countries geoip flag host dns resolve очередь пиры порты предел слоты медленные простой суперсид запросы страна страны хост имена"
        }
        SettingsSection::Network => {
            "vpn adapter dht utp upnp lsd encryption port адаптер сеть шифрование порт nat-pmp natpmp tracker trackers embedded announce tier webtorrent трекер трекеры встроенный анонс уровень роутер проброс i2p sam b32 mixed tunnels pex router смешанный туннели маршрутизатор"
        }
        SettingsSection::Privacy => {
            "blocklist proxy socks anonymous ban range cidr прокси приватность анонимный блокировка диапазон"
        }
        SettingsSection::Search => {
            "torznab jackett prowlarr indexers индексаторы поиск plugins python history tabs middle плагины питон история вкладки"
        }
        SettingsSection::Rss => alerts::RSS_KEYWORDS,
        SettingsSection::Access => "http api localhost loopback port webui web ui qbittorrent vuetorrent sonarr radarr remote https password dyndns доступ порт веб-интерфейс пароль удалённый",
        SettingsSection::Advanced => advanced::ADVANCED_KEYWORDS,
        SettingsSection::Keys => "shortcuts hotkeys keyboard клавиши команды",
    }
}

/// The sidebar's groups of sections, in order (`Keys` is pinned to the sidebar footer).
fn nav_groups() -> [(&'static str, &'static [SettingsSection]); 4] {
    [
        (
            L("App", "Приложение"),
            &[
                SettingsSection::General,
                SettingsSection::Appearance,
                SettingsSection::Layout,
                SettingsSection::Notifications,
            ],
        ),
        (
            L("Transfers", "Передача"),
            &[
                SettingsSection::Downloads,
                SettingsSection::Speed,
                SettingsSection::Connections,
            ],
        ),
        (
            L("Network", "Сеть"),
            &[SettingsSection::Network, SettingsSection::Privacy],
        ),
        (
            L("System", "Система"),
            &[
                SettingsSection::Search,
                SettingsSection::Rss,
                SettingsSection::Access,
                SettingsSection::Advanced,
            ],
        ),
    ]
}

/// The height of an item of the menu: 30 px, taller with larger text.
fn nav_item_h() -> f32 {
    (f32::from(theme::fs(18.)) + 12.).max(30.)
}

/// The room between the search and «Изменено вами» under it.
const CHANGED_GAP: f32 = 6.;

/// The width of the menu of sections, and the room at either side of a page beside it.
const NAV_W: f32 = 232.;
const BODY_X: f32 = 28.;

/// The room the card leaves at the window's sides and bottom (as under the title bar,
/// `dialog_top`), and its size in a window that has more: past that a page's rows only drift
/// apart.
const EDGE: f32 = 8.;
const MAX_W: f32 = 1284.;
const MAX_H: f32 = 900.;

/// The card's size in a window `vw` × `vh`: nearly all of it, up to `MAX_W` × `MAX_H` (the menu
/// of sections always fits a tall window). `tall`: as high as the window (for pictures).
fn card_size(vw: f32, vh: f32, tall: bool) -> (f32, f32) {
    let h = (vh - dialog_top() - EDGE).max(360.);
    (
        (vw - 2. * EDGE).clamp(640., MAX_W),
        if tall { h } else { h.min(nav_height().max(MAX_H)) },
    )
}

/// How much nearer to the header a page's first group stands than one group to another.
const TOP_LIFT: f32 = 10.;

/// The width of the table of contents beside a page `page_w` px wide (the two together), when the
/// cards keep room enough for a title, its hint and a folder on one line.
fn toc_width(page_w: f32) -> Option<f32> {
    let ts = ui::text_scale();
    let w = (186. * ts).round();
    (page_w - w - appearance::ASIDE_GAP >= (580. * ts).max(590.)).then_some(w)
}

/// Which part of a page is being read: `tops` are where the parts begin, `y` how far the page is
/// turned (at most `max`), `view` how much of it is seen. The line one reads at goes from the top
/// of the view on the first lines to its bottom at the end, so every part has its turn.
fn reading(tops: &[f32], y: f32, max: f32, view: f32) -> usize {
    let t = if max > 0. { (y / max).clamp(0., 1.) } else { 0. };
    let line = y + 48. + t * (view - 48.).max(0.);
    tops.iter().rposition(|top| *top <= line).unwrap_or(0)
}

/// The height the menu of sections + pinned «Клавиши» needs: at the default text size it fits
/// without scrolling (`<= 716`).
fn nav_height() -> f32 {
    let fs = |v: f32| f32::from(theme::fs(v));
    // «Настройки», the search and «Изменено вами»: 16 above, 10 and 6 between, 10 under.
    let head = 16. + fs(24.) + 10. + 32. + CHANGED_GAP + nav_item_h() + 10.;
    let groups = nav_groups();
    let rows: usize = groups.iter().map(|(_, s)| s.len()).sum();
    let captions = groups.len();
    // A caption: 2 px above the first, 12 above the others, 4 under each.
    let caption_room = 2. + 12. * (captions - 1) as f32 + (fs(14.) + 4.) * captions as f32;
    let gaps = (rows + captions - 1) as f32;
    let footer = 1. + 16. + nav_item_h();
    head + caption_room + nav_item_h() * rows as f32 + gaps + 10. + footer + 2.
}

/// Whether a section answers the search `q` (lowercase; empty: every one).
fn section_matches(s: SettingsSection, q: &str) -> bool {
    q.is_empty()
        || s.label().to_lowercase().contains(q)
        || section_desc(s).to_lowercase().contains(q)
        || section_keywords(s).to_lowercase().contains(q)
}

pub struct SettingsView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    presence: Shown<()>,
    search: Option<Entity<InputState>>,
    search_query: String,
    _search_sub: Option<Subscription>,
    fields: HashMap<Key, Field>,
    subs: Vec<Subscription>,
    menus: Menus,
    scroll: ScrollHandle,
    /// The list of sections down the left: it scrolls when the window is too short for it.
    nav_scroll: ScrollHandle,
    /// The section drawn last while open: entering another one loads what it needs.
    shown: Option<SettingsSection>,
    /// Bumped on every entry, so an answer for a section left meanwhile is dropped.
    load_gen: u64,
    adapters: Option<Vec<AdapterInfo>>,
    assoc: Option<Load<Associations>>,
    idx: Option<Load<Vec<IdxRow>>>,
    idx_saved: Vec<Indexer>,
    idx_reveal: Vec<usize>,
    /// (row, which box: false name, true address) → what is wrong.
    idx_errors: HashMap<(usize, bool), String>,
    idx_busy: bool,
    idx_subs: Vec<Subscription>,
    /// The folder of the category being added.
    cat_folder: Option<String>,
    /// The category being renamed, and what is wrong with the name typed.
    cat_rename: Option<(String, Option<String>)>,
    cat_error: Option<String>,
    /// «Оформление»: the open font list, the search and colour boxes.
    look_page: appearance::Page,
    /// «Раскладка»: where a line dragged by its grip would land (list, line, after it).
    row_drop: Option<(&'static str, usize, bool)>,
    /// The regular network's extras (Network and Privacy).
    net: netx::NetPage,
    web: webui::WebPage,
    /// «Загрузки»: the box of excluded file names.
    dl_page: downloads::Page,
    /// «Загрузки»: the category whose options are open.
    cat_page: category_rules::Page,
    /// «Загрузки»: what qBittorrent on this computer has to bring over.
    qb: qb_import::Page,
    /// «Уведомления» and «RSS».
    alerts: alerts::AlertsPage,
    /// «Поиск»: search plugins, Python and the search tabs.
    plug: search_plugins::Page,
    /// I2P (Network).
    i2p: i2p::I2pPage,
    /// Last section change was keyboard Up/Down.
    nav_kbd: bool,
    /// The search that led to the open section (a result, a section of the menu or Enter
    /// pressed during a search): its rows are marked, and the first one is brought into view
    /// once it has been laid out (`find_at` is where it was drawn last).
    find_q: String,
    /// While searching: the section of the first result (Enter opens it).
    first_found: Option<SettingsSection>,
    find_pending: bool,
    find_at: std::rc::Rc<std::cell::Cell<Option<gpui_kit::Bounds<gpui_kit::Pixels>>>>,
    /// The change saved last, for the toast «Сохранено · Отменить» (`saved`).
    saved: Option<Saved>,
    saved_gen: u64,
    /// «Отменить» is putting a change back: that save shows no toast of its own.
    undoing: bool,
    /// The titles of the number boxes drawn by `num_row`: the toast names the box that was
    /// left.
    titles: HashMap<Key, SharedString>,
    /// «Справка рядом»: the row whose «?» card is open, the one drawn last (it fades out from
    /// there), the press beside the card that closed it (the same press on its «?» must not
    /// open it again) and the focus handles of the «?».
    help_open: Option<SharedString>,
    help_last: Option<SharedString>,
    help_closed_at: Option<(SharedString, gpui_kit::Point<Pixels>)>,
    help_focus: Rc<RefCell<ui::FocusPool>>,
    /// «Часто нужно»: the row to bring into view (and how many frames it was looked for),
    /// where it was laid out last, and the row lit after the jump.
    jump: Option<(SharedString, u8)>,
    jump_at: Rc<Cell<Option<Bounds<Pixels>>>>,
    flash: Option<(SharedString, Instant)>,
    /// «Изменено вами» is open instead of a section.
    changed_view: bool,
    /// How many rows differ from their defaults: (count, `saved_gen` then, when counted).
    changed_count: Option<(usize, u64, Instant)>,
    /// When Settings was opened: the pages load what they show a moment later.
    opened_at: Instant,
    /// Those rows, by id in the order of the menu, with what puts each back: as the last
    /// frame found them (pages are built only while a frame is drawn).
    changed_resets: Vec<(SharedString, ui::Reset)>,
    /// «Вернуть всё», or taking it back, under way.
    bulk: Option<Bulk>,
    /// The window the card is in (the steps of «Вернуть всё» need it).
    window_handle: Option<AnyWindowHandle>,
    /// The width of the column beside the open page (Appearance's preview), when it has one.
    aside: Option<f32>,
    /// The parts of the page as it was drawn last, and the top of it then: the table of contents
    /// beside it lights the one being read.
    parts: Vec<ui::Part>,
    page_top: ui::Spot,
    /// The part a press in the table of contents went to, and where the page stood then: it is
    /// the one being read until the page moves (the last ones cannot come to the top).
    part_held: Option<(usize, Pixels)>,
    /// `--settings-show tall`: the card as high as the window, for a picture of a whole page.
    tall: bool,
    /// `AppModel::imported` as this page last saw it.
    imported: u64,
}

impl SettingsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            presence: Shown::default(),
            search: None,
            search_query: String::new(),
            _search_sub: None,
            fields: HashMap::new(),
            subs: Vec::new(),
            menus: Menus::default(),
            scroll: ScrollHandle::new(),
            nav_scroll: ScrollHandle::new(),
            shown: None,
            load_gen: 0,
            adapters: None,
            assoc: None,
            idx: None,
            idx_saved: Vec::new(),
            idx_reveal: Vec::new(),
            idx_errors: HashMap::new(),
            idx_busy: false,
            idx_subs: Vec::new(),
            cat_folder: None,
            cat_rename: None,
            cat_error: None,
            look_page: appearance::Page::default(),
            row_drop: None,
            net: netx::NetPage::default(),
            web: webui::WebPage::default(),
            dl_page: downloads::Page::default(),
            cat_page: category_rules::Page::default(),
            qb: qb_import::Page::default(),
            alerts: alerts::AlertsPage::default(),
            plug: search_plugins::Page::default(),
            i2p: i2p::I2pPage::default(),
            nav_kbd: false,
            find_q: String::new(),
            first_found: None,
            find_pending: false,
            find_at: Default::default(),
            saved: None,
            saved_gen: 0,
            undoing: false,
            titles: HashMap::new(),
            help_open: None,
            help_last: None,
            help_closed_at: None,
            help_focus: Rc::default(),
            jump: None,
            jump_at: Rc::default(),
            flash: None,
            changed_view: false,
            changed_count: None,
            opened_at: Instant::now(),
            changed_resets: Vec::new(),
            bulk: None,
            window_handle: None,
            parts: Vec::new(),
            page_top: Rc::default(),
            part_held: None,
            aside: None,
            tall: false,
            imported: 0,
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.menus.close() {
            cx.notify();
            return;
        }
        self.help_open = None;
        self.model
            .update(cx, |m, cx| m.open_settings(false, None, cx));
    }

    /// Opens a section; the focus goes to the card, so ↑ ↓ keep moving through the list.
    fn go(&mut self, s: SettingsSection, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus.handle, cx);
        self.leave_changed_view();
        self.model
            .update(cx, |m, cx| m.open_settings(true, Some(s), cx));
        cx.notify();
    }

    /// «Изменено вами» gives way to a section (or the search).
    fn leave_changed_view(&mut self) {
        if self.changed_view {
            self.changed_view = false;
            self.help_open = None;
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
    }

    /// Opens «Изменено вами»: every row whose value is not the default, from every section.
    fn open_changed_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search_query.is_empty() {
            self.search_query.clear();
            self.find_q.clear();
            self.find_pending = false;
            if let Some(st) = self.search.clone() {
                st.update(cx, |st, cx| st.set_value("", window, cx));
            }
        }
        window.focus(&self.focus.handle, cx);
        self.changed_view = true;
        self.help_open = None;
        self.menus.close();
        self.scroll.set_offset(point(px(0.), px(0.)));
        // The rows of the pages that load what they show must be there to be listed.
        self.load_for_search(cx);
        cx.notify();
    }

    // ---- «Справка рядом» -------------------------------------------------------------------

    /// A press on a row's «?»: its card opens, or closes when it was open. The press that went
    /// down beside the open card (and closed it) does not open it again.
    fn toggle_help(&mut self, e: &ui::HelpPress, cx: &mut Context<Self>) {
        let closed_now = e
            .at
            .is_some_and(|at| self.help_closed_at.as_ref() == Some(&(e.id.clone(), at)));
        self.help_closed_at = None;
        if closed_now {
            return;
        }
        self.help_open = if self.help_open.as_ref() == Some(&e.id) {
            None
        } else {
            Some(e.id.clone())
        };
        cx.notify();
    }

    /// A press beside the open card closes it.
    fn help_outside(&mut self, e: &ui::HelpPress, cx: &mut Context<Self>) {
        if self.help_open.as_ref() == Some(&e.id) {
            self.help_open = None;
            self.help_closed_at = e.at.map(|at| (e.id.clone(), at));
            cx.notify();
        }
    }

    // ---- «Изменено вами» -------------------------------------------------------------------

    /// The rows of every section whose value is not the default (the pages are built in a
    /// changed pass, as the search builds them), in the order of the menu.
    fn changed_rows(
        &mut self,
        app: &AppSettings,
        snap: &Snapshot,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(SettingsSection, Vec<ui::Row>)> {
        let mut out = Vec::new();
        for s in menu_order() {
            if !row_search(s) {
                continue;
            }
            ui::changed_begin();
            let _ = self.page(s, app, snap, p, window, cx);
            let rows = ui::changed_end();
            if !rows.is_empty() {
                out.push((s, rows));
            }
        }
        out
    }

    /// Keeps the rows a frame found changed (the steps of «Вернуть всё» read them).
    fn keep_changed(&mut self, list: &[(SettingsSection, Vec<ui::Row>)]) {
        self.changed_resets = list
            .iter()
            .flat_map(|(_, rows)| rows)
            .filter_map(|r| r.reset().map(|f| (r.id().clone(), f)))
            .collect();
    }

    /// The rows not at their defaults as the last frame found them, by id, with what puts
    /// each back.
    fn changed_now(&self) -> HashMap<SharedString, ui::Reset> {
        self.changed_resets.iter().cloned().collect()
    }

    /// «Вернуть всё»: every changed row goes back to its default, one after another; then
    /// the toast «Возвращено: N · Отменить».
    fn start_reset_all(&mut self, cx: &mut Context<Self>) {
        if self.bulk.is_some() {
            return;
        }
        let todo: Vec<SharedString> = self.changed_resets.iter().map(|(id, _)| id.clone()).collect();
        if todo.is_empty() {
            return;
        }
        self.saved = None;
        self.bulk = Some(Bulk {
            todo,
            current: None,
            undos: Vec::new(),
            done: 0,
        });
        self.run_bulk(cx);
    }

    /// «Отменить» after «Вернуть всё»: every change is taken back, the last one first, so that
    /// rows saved together (both speed limits, the switches of one network) end as they were.
    fn start_undo_all(&mut self, undos: Vec<Undo>, cx: &mut Context<Self>) {
        if self.bulk.is_some() {
            return;
        }
        self.undoing = true;
        for undo in undos.into_iter().rev() {
            undo(self, cx);
        }
        self.undoing = false;
        cx.notify();
    }

    /// Steps the bulk change every `BULK_STEP` until it is done.
    fn run_bulk(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.window_handle else {
            self.bulk = None;
            return;
        };
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let step = cx.update_window(handle, |_, _, cx| {
                    this.update(cx, |this, cx| {
                        let reset = this.bulk_step(cx);
                        (reset, this.bulk.is_some())
                    })
                });
                let Ok(Ok((reset, going))) = step else { break };
                if let Some(f) = reset {
                    // Outside the view's update: a row's reset updates the view itself.
                    let click = ClickEvent::Keyboard(Default::default());
                    let _ = cx.update_window(handle, |_, window, cx| f(&click, window, cx));
                }
                if !going {
                    break;
                }
                cx.background_executor().timer(BULK_STEP).await;
            }
        })
        .detach();
    }

    /// One look at the bulk change: the next row's reset to run (outside this update), or
    /// None while the last one has not taken yet.
    fn bulk_step(&mut self, cx: &mut Context<Self>) -> Option<ui::Reset> {
        self.bulk.as_ref()?;
        // The next frame finds the rows again for the step after this one.
        cx.notify();
        let changed = self.changed_now();
        let b = self.bulk.as_mut()?;
        if let Some((id, looks)) = b.current.as_mut() {
            if changed.contains_key(id) && *looks < BULK_PATIENCE {
                *looks += 1;
                return None;
            }
            if !changed.contains_key(id) {
                b.done += 1;
            }
            b.current = None;
        }
        while !b.todo.is_empty() {
            let id = b.todo.remove(0);
            if let Some(f) = changed.get(&id) {
                b.current = Some((id, 0));
                return Some(f.clone());
            }
        }
        self.finish_reset_all(cx);
        None
    }

    /// Settings closed during «Вернуть всё»: the rows left go back at once, and the window's own
    /// toast offers to take it all back (the card with its toast is gone).
    fn finish_reset_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = self.bulk.as_mut() else { return };
        let changed: HashMap<SharedString, ui::Reset> =
            self.changed_resets.iter().cloned().collect();
        let rest: Vec<ui::Reset> = std::mem::take(&mut b.todo)
            .iter()
            .filter_map(|id| changed.get(id).cloned())
            .collect();
        b.done += rest.len() + usize::from(b.current.take().is_some());
        let this = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let click = ClickEvent::Keyboard(Default::default());
            for f in rest {
                f(&click, window, cx);
            }
            let _ = this.update(cx, |this, cx| {
                let Some(b) = this.bulk.take() else { return };
                let undos = RefCell::new(Some(b.undos));
                let view = cx.weak_entity();
                let undo = ToastAction {
                    label: L("Undo", "Отменить").to_owned(),
                    run: Rc::new(move |_: &mut AppModel, cx: &mut Context<AppModel>| {
                        let Some(undos) = undos.take() else { return };
                        let view = view.clone();
                        cx.defer(move |cx| {
                            let _ = view.update(cx, |v, cx| v.start_undo_all(undos, cx));
                        });
                    }),
                };
                let text = tr(
                    format!("Reset to default: {}", b.done),
                    format!("Возвращено как было: {}", b.done),
                );
                this.model.update(cx, |m, cx| {
                    m.toast(text, ToastTone::Ok, Some(8), Some(undo), cx);
                });
            });
        });
    }

    /// Every row is back: the toast names how many, and «Отменить» brings them all back.
    fn finish_reset_all(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.bulk.take() else { return };
        let n = b.done;
        let undos = b.undos;
        let name = tr(
            format!("Reset to default: {n}"),
            format!("Возвращено как было: {n}"),
        );
        self.show_saved(
            Some(name.into()),
            true,
            Box::new(move |this: &mut Self, cx: &mut Context<Self>| this.start_undo_all(undos, cx)),
            cx,
        );
    }

    /// What a section needs when it opens (React mounts the section's component again).
    fn enter(&mut self, s: SettingsSection, window: &mut Window, cx: &mut Context<Self>) {
        self.load_gen += 1;
        match s {
            SettingsSection::General => self.load_associations(cx),
            SettingsSection::Network => {
                self.load_adapters(cx);
                self.load_net_extras(cx);
                self.load_i2p(cx);
                self.poll_status(s, cx);
            }
            SettingsSection::Privacy => self.load_net_extras(cx),
            SettingsSection::Access => {
                self.load_webui(cx);
                self.poll_status(s, cx);
            }
            SettingsSection::Notifications | SettingsSection::Rss => self.load_alerts(cx),
            SettingsSection::Search => {
                self.load_plugin_settings(cx);
                self.load_indexers(window, cx)
            }
            SettingsSection::Downloads => {
                self.cat_folder = None;
                self.cat_error = None;
                if let Some(f) = self.fields.get(&Key::CatName) {
                    f.state.update(cx, |s, cx| s.set_value("", window, cx));
                }
                self.qb_enter(cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// While Network or Access stays open, what it shows of the engine's state (the router's
    /// answer, the embedded tracker, I2P's session, the Web UI) is read again every few
    /// seconds: a router or an I2P tunnel takes its time, and the page would wait for a reopen.
    fn poll_status(&mut self, s: SettingsSection, cx: &mut Context<Self>) {
        let gen_ = self.load_gen;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(3))
                    .await;
                let go_on = this
                    .update(cx, |this, cx| {
                        let open = this.load_gen == gen_
                            && this.shown == Some(s)
                            && this.model.read(cx).settings_open;
                        if open {
                            match s {
                                SettingsSection::Network => {
                                    if !this.net.turns.busy() {
                                        this.load_net_extras(cx);
                                    }
                                    if !this.i2p.turns.busy() {
                                        this.load_i2p(cx);
                                    }
                                }
                                SettingsSection::Access if !this.web.turns.busy() => {
                                    this.load_webui(cx);
                                }
                                _ => {}
                            }
                        }
                        open
                    })
                    .unwrap_or(false);
                if !go_on {
                    break;
                }
            }
        })
        .detach();
    }

    // ---- text boxes ------------------------------------------------------------------------

    /// The box of `key`: made the first time, given `value` when the saved value changed
    /// (None: the box keeps its own text) and the placeholder of the current language.
    fn field(
        &mut self,
        key: Key,
        value: Option<String>,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if !self.fields.contains_key(&key) {
            let state = cx.new(|cx| InputState::new(window, cx));
            self.subs.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::Change => {
                        this.recheck(key, cx);
                        cx.notify();
                    }
                    InputEvent::Blur => this.commit(key, false, window, cx),
                    InputEvent::PressEnter { .. } => this.commit(key, true, window, cx),
                    InputEvent::Focus => {}
                },
            ));
            self.fields.insert(
                key,
                Field {
                    state,
                    error: None,
                    synced: None,
                    placeholder: None,
                },
            );
        }
        let Some(f) = self.fields.get_mut(&key) else {
            unreachable!("the field was just made")
        };
        if let Some(v) = value
            && f.synced.as_deref() != Some(v.as_str())
        {
            f.state
                .update(cx, |s, cx| s.set_value(v.clone(), window, cx));
            f.synced = Some(v);
            f.error = None;
        }
        let want = (lang(), placeholder.to_owned());
        if f.placeholder.as_ref() != Some(&want) {
            f.state
                .update(cx, |s, cx| s.set_placeholder(want.1.clone(), window, cx));
            f.placeholder = Some(want);
        }
        f.state.clone()
    }

    fn text_of(&self, key: Key, cx: &Context<Self>) -> String {
        self.fields
            .get(&key)
            .map(|f| f.state.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn set_error(&mut self, key: Key, error: Option<String>, cx: &mut Context<Self>) {
        if let Some(f) = self.fields.get_mut(&key)
            && f.error != error
        {
            f.error = error;
            cx.notify();
        }
    }

    /// Puts the saved value back in the box.
    fn reset(&mut self, key: Key, value: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.fields.get_mut(&key) {
            f.state
                .update(cx, |s, cx| s.set_value(value.clone(), window, cx));
            f.synced = Some(value);
            f.error = None;
        }
        cx.notify();
    }

    /// A box that shows an error is checked again as it is typed in, and the error goes the
    /// moment the text is right (it is saved when the box is left, as before). A box without
    /// one is not judged before it is left.
    fn recheck(&mut self, key: Key, cx: &mut Context<Self>) {
        // The new category's error is the card's, not the box's.
        if key == Key::CatName && self.cat_error.is_some() {
            let t = self.text_of(key, cx);
            let t = t.trim().to_lowercase();
            let taken = self
                .engine(cx)
                .is_some_and(|s| s.categories.iter().any(|c| c.name.to_lowercase() == t));
            if !t.is_empty() && !taken {
                self.cat_error = None;
                cx.notify();
            }
            return;
        }
        if key == Key::CatRename {
            if let Some((_, error)) = &mut self.cat_rename
                && error.take().is_some()
            {
                cx.notify();
            }
            return;
        }
        if self.fields.get(&key).is_none_or(|f| f.error.is_none()) {
            return;
        }
        let raw = self.text_of(key, cx);
        let t = raw.trim();
        let still = match key {
            Key::Blocklist => !t.is_empty() && list_check(t).is_some(),
            Key::Proxy => !t.is_empty() && proxy_check(t).is_some(),
            Key::SchFrom | Key::SchTo => parse_hhmm(t).is_none(),
            Key::ApiPort => api_port(t).is_none(),
            Key::AirPort | Key::IntakePort => air_port(t).is_none(),
            Key::LockPw => raw.chars().count() < 4,
            Key::DhtNodes => dht_nodes(t).is_err(),
            Key::RunOnDone => bolttorrent_services::check_program(t).is_err(),
            Key::IncompleteSuffix => bolttorrent_core::disk::validate_incomplete_suffix(t).is_err(),
            Key::CatName | Key::CatRename | Key::TabName(_) => false,
            Key::Cat(b) => category_rules::check(b, t).is_err(),
            _ => number_check(key, t).is_err(),
        };
        if !still {
            self.set_error(key, None, cx);
        }
    }

    /// A box lost the focus (`enter`: or Enter was pressed in it): check and save. The toast is
    /// named after the box's row; the row pressed to leave the box keeps its name for its own
    /// change.
    fn commit(&mut self, key: Key, enter: bool, window: &mut Window, cx: &mut Context<Self>) {
        let pressed = ui::take_touched();
        if let Some(t) = self.titles.get(&key).cloned() {
            ui::touch(t);
        }
        self.commit_box(key, enter, window, cx);
        ui::untouch();
        if let Some(t) = pressed {
            ui::touch(t);
        }
        // Left by closing Settings: nobody sees the error under the box.
        if !self.model.read(cx).settings_open {
            self.tell_refused(cx);
        }
    }

    /// The boxes whose value was refused go back to the saved one, as Settings closes or
    /// another page opens; a toast says what was not saved and why.
    fn tell_refused(&mut self, cx: &mut Context<Self>) {
        let mut told = None;
        for (key, f) in &mut self.fields {
            if let Some(why) = f.error.take() {
                f.synced = None;
                told = Some((self.titles.get(key).cloned(), why));
            }
        }
        let Some((title, why)) = told else { return };
        let text = match title {
            Some(t) => tr(format!("Not saved: {t}. {why}"), format!("Не сохранено: {t}. {why}")),
            None => tr(format!("Not saved. {why}"), format!("Не сохранено. {why}")),
        };
        self.model
            .update(cx, |m, cx| m.toast(text, ToastTone::Error, None, None, cx));
    }

    fn commit_box(&mut self, key: Key, enter: bool, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            Key::CatName => {
                if enter {
                    self.add_category(window, cx);
                }
            }
            // As a file's name: Enter renames, a click elsewhere keeps the old name.
            Key::CatRename => {
                if enter {
                    self.rename_typed(cx);
                } else {
                    self.cat_rename = None;
                    cx.notify();
                }
            }
            // Enter in Air's port box is its «Set»; leaving it keeps the text for the button.
            Key::AirPort => {
                if enter {
                    self.set_air_port(window, cx);
                }
            }
            Key::IntakePort => {
                if enter {
                    self.set_intake_port(window, cx);
                }
            }
            Key::SchFrom | Key::SchTo => self.commit_time(key, window, cx),
            Key::ApiPort => self.commit_api_port(cx),
            Key::Blocklist | Key::Proxy | Key::RunOnDone => self.commit_text(key, cx),
            Key::TabName(t) => self.commit_tab_name(t, cx),
            Key::DhtNodes => self.commit_dht_nodes(cx),
            Key::Cat(b) => self.commit_cat_box(b, cx),
            Key::IncompleteSuffix => self.commit_suffix(cx),
            Key::LockPw => {
                if enter {
                    self.commit_lock_password(window, cx);
                }
            }
            _ => self.commit_number(key, cx),
        }
    }

    /// A tab's name box: its text becomes the tab's name; empty, the tab's own.
    fn commit_tab_name(&mut self, t: TabId, cx: &mut Context<Self>) {
        let text = self.text_of(Key::TabName(t), cx);
        self.model
            .update(cx, |m, cx| m.edit_tabs(|tabs| tabs.set_name(t, &text), cx));
    }

    /// The engine's settings with the changes still on their way to it.
    /// Whether the pages speak of Air at all (`AppModel::air_on`).
    fn air_on(&self, cx: &Context<Self>) -> bool {
        self.model.read(cx).air_on()
    }

    fn engine(&self, cx: &Context<Self>) -> Option<EngineSettings> {
        self.model.read(cx).engine_now()
    }

    fn app(&self, cx: &Context<Self>) -> Option<AppSettings> {
        self.model.read(cx).app.clone()
    }

    /// `NumberSetting.save`: empty means none; else a whole number in range.
    fn commit_number(&mut self, key: Key, cx: &mut Context<Self>) {
        let (Some(s), Some(app)) = (self.engine(cx), self.app(cx)) else {
            return;
        };
        let value = number_value(key, &s, &app);
        match number_check(key, &self.text_of(key, cx)) {
            Err(bad) => self.set_error(key, Some(bad), cx),
            Ok(n) => {
                self.set_error(key, None, cx);
                if n != value {
                    self.save_number(key, n, cx);
                }
            }
        }
    }

    fn save_number(&mut self, key: Key, v: Option<u32>, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        match key {
            Key::Up | Key::Down => {
                let (old_up, old_down) = s.normal_limits();
                let (up, down, old, what) = if key == Key::Up {
                    (
                        v,
                        old_down,
                        old_up,
                        L(
                            "Couldn't change the upload limit",
                            "Не удалось сменить предел отдачи",
                        ),
                    )
                } else {
                    (
                        old_up,
                        v,
                        old_down,
                        L(
                            "Couldn't change the download limit",
                            "Не удалось сменить предел загрузки",
                        ),
                    )
                };
                self.change_engine(
                    what,
                    cx,
                    move |s| s.set_normal_limits(up, down),
                    move |b| b.set_normal_limits(up, down),
                    move |this, cx| this.save_number(key, old, cx),
                );
            }
            Key::SchUp => self.edit_app(cx, |a| a.schedule.up_kib = v),
            Key::SchDown => self.edit_app(cx, |a| a.schedule.down_kib = v),
            Key::DiskGuardMinGb => self.edit_app(cx, |a| {
                a.disk_guard_min_gb = v.unwrap_or(bolttorrent_services::DEFAULT_DISK_GUARD_MIN_GB);
            }),
            Key::PeersGlobal => self.save_engine(
                L(
                    "Couldn't change the peer limit",
                    "Не удалось сменить предел пиров",
                ),
                cx,
                |o| o.peer_limit_global = v,
            ),
            Key::PeersDefault => self.save_engine(
                L(
                    "Couldn't change the peer limit",
                    "Не удалось сменить предел пиров",
                ),
                cx,
                |o| o.peer_limit_default = v,
            ),
            Key::Seeds => self.save_engine(
                L(
                    "Couldn't change how many seed at once",
                    "Не удалось сменить число раздач",
                ),
                cx,
                |o| o.max_active_seeds = v,
            ),
            Key::SeedTime => {
                let Some(next) = self.share_try(cx, |t| t.seed_time_mins = v) else {
                    return;
                };
                self.ask_removals(next, cx, move |this, cx| {
                    this.save_engine(
                        L(
                            "Couldn't change the seed time limit",
                            "Не удалось сменить предел времени раздачи",
                        ),
                        cx,
                        |o| o.default_seed_time_mins = v,
                    )
                })
            }
            Key::Downloads => {
                if let Some(n) = v {
                    let old = s.max_active_downloads;
                    self.change_engine(
                        L("Couldn't change the queue", "Не удалось изменить очередь"),
                        cx,
                        move |s| s.max_active_downloads = n,
                        move |b| b.set_max_active(n),
                        move |this, cx| this.save_number(Key::Downloads, Some(old), cx),
                    );
                }
            }
            key if limits::owns(key) => self.save_limit_number(key, v, cx),
            key if behaviour::owns(key) => self.save_behaviour_number(key, v, cx),
            _ => {}
        }
    }

    /// `TextSetting.save`: empty means off; a non-empty value is checked first.
    fn commit_text(&mut self, key: Key, cx: &mut Context<Self>) {
        let (Some(s), Some(app)) = (self.engine(cx), self.app(cx)) else {
            return;
        };
        let t = self.text_of(key, cx);
        let t = t.trim();
        let error = if t.is_empty() {
            None
        } else {
            match key {
                Key::Blocklist => list_check(t),
                Key::Proxy => proxy_check(t),
                // A program the app would refuse: the reason here, not a toast later.
                Key::RunOnDone => bolttorrent_services::check_program(t).err(),
                _ => None,
            }
        };
        let bad = error.is_some();
        self.set_error(key, error, cx);
        if bad {
            return;
        }
        let next = (!t.is_empty()).then(|| t.to_owned());
        match key {
            Key::Blocklist if next != s.blocklist => self.save_engine(
                L(
                    "Couldn't change the blocklist",
                    "Не удалось сменить чёрный список",
                ),
                cx,
                |o| o.blocklist = next,
            ),
            Key::Proxy if next != s.intake_proxy => self.save_engine(
                L("Couldn't change the proxy", "Не удалось сменить прокси"),
                cx,
                |o| o.intake_proxy = next,
            ),
            Key::RunOnDone if next != app.run_on_done => {
                self.edit_app(cx, |a| a.run_on_done = next)
            }
            _ => {}
        }
    }

    /// `TimeField`: a time of day (7:30 or 07:30) is saved as "HH:MM"; anything else stays in
    /// the box with the error under the row, until it is right.
    fn commit_time(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = self.app(cx) else { return };
        let saved = if key == Key::SchFrom {
            app.schedule.from.clone()
        } else {
            app.schedule.to.clone()
        };
        let typed = self.text_of(key, cx);
        let Some(t) = parse_hhmm(typed.trim()) else {
            let e = L(
                "A time of day from 00:00 to 23:59, such as 07:30.",
                "Время суток от 00:00 до 23:59, например 07:30.",
            );
            self.set_error(key, Some(e.to_owned()), cx);
            return;
        };
        self.set_error(key, None, cx);
        if t != typed {
            // "7:30" reads as "07:30".
            self.reset(key, t.clone(), window, cx);
        }
        if t != saved {
            self.edit_app(cx, move |a| {
                if key == Key::SchFrom {
                    a.schedule.from = t;
                } else {
                    a.schedule.to = t;
                }
            });
        }
    }

    /// The local API's port: 1024–65535, else the error under the row until it is right.
    fn commit_api_port(&mut self, cx: &mut Context<Self>) {
        let Some(app) = self.app(cx) else { return };
        match api_port(self.text_of(Key::ApiPort, cx).trim()) {
            Some(n) => {
                self.set_error(Key::ApiPort, None, cx);
                if n != app.api_port {
                    self.edit_app(cx, move |a| a.api_port = n);
                }
            }
            None => {
                let e = L(
                    "A port from 1024 to 65535.",
                    "Порт от 1024 до 65535.",
                );
                self.set_error(Key::ApiPort, Some(e.to_owned()), cx);
            }
        }
    }

    // ---- saving ----------------------------------------------------------------------------

    /// The app's settings as they are now, with some changed («Отменить» puts the fields that
    /// changed back).
    fn edit_app(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut AppSettings)) {
        let old = self.app(cx);
        let saved = self.model.update(cx, |m, cx| {
            m.save_app_settings(
                L(
                    "Couldn't save the settings",
                    "Не удалось сохранить настройки",
                ),
                edit,
                cx,
            )
        });
        self.app_saved(old, saved, cx);
    }

    /// The app's settings were saved over `old`: «Отменить» puts back what changed. (Apart
    /// from `edit_app`: a closure made in a generic fn would make the next call generic again.)
    fn app_saved(
        &mut self,
        old: Option<AppSettings>,
        saved: Saving,
        cx: &mut Context<Self>,
    ) {
        if let (Some(old), Some(new)) = (old, self.app(cx))
            && old != new
        {
            self.saved_when(
                saved.ok(),
                move |this, cx| this.edit_app(cx, move |a| carry_app(a, &new, &old)),
                cx,
            );
        }
    }

    /// `saveEngine`: set_engine_options takes every option, read at call time («Отменить» puts
    /// the options that changed back).
    fn save_engine(
        &mut self,
        what: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut EngineOptions),
    ) {
        let what = what.to_owned();
        let old = self.model.read(cx).engine_options_now();
        let w = what.clone();
        let saved = self
            .model
            .update(cx, |m, cx| m.save_engine_options(w, edit, cx));
        self.engine_saved(what, old, saved, cx);
    }

    /// The engine options were saved over `old`: «Отменить» puts back what changed.
    fn engine_saved(
        &mut self,
        what: String,
        old: Option<EngineOptions>,
        saved: Saving,
        cx: &mut Context<Self>,
    ) {
        let new = self.model.read(cx).engine_options_now();
        if let (Some(old), Some(new)) = (old, new)
            && old != new
        {
            self.saved_when(
                saved.ok(),
                move |this, cx| this.save_engine(&what, cx, move |o| carry_engine(o, &new, &old)),
                cx,
            );
        }
    }

    /// Changes the engine's settings with one of its calls (`AppModel::save_engine_settings`:
    /// `shown` is what the rows show meanwhile); `undo` is what «Отменить» runs.
    pub(super) fn change_engine(
        &mut self,
        what: &str,
        cx: &mut Context<Self>,
        shown: impl Fn(&mut EngineSettings) + 'static,
        call: impl FnOnce(&dyn crate::api::Backend) -> crate::api::Call<()> + 'static,
        undo: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let saved = self.model.update(cx, |m, cx| {
            m.save_engine_settings(Lane::Settings, what, shown, call, cx)
        });
        self.saved_when(saved.ok(), undo, cx);
    }

    /// A change was saved: the toast «Сохранено: <row> · Отменить» comes for 6 s, named after
    /// the row pressed last (or the box left), and `undo` waits for «Отменить» (it saves what
    /// was there before; that save shows no toast). For what is saved at once; a change sent to
    /// the engine or a service goes through `saved_when`.
    pub(super) fn saved(
        &mut self,
        undo: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let a = self.announce_later(Box::new(undo));
        self.say(a, cx);
    }

    /// `saved` for a change on its way: the toast comes once `done` says it was saved. A failed
    /// one has the toast of its own that says why.
    pub(super) fn saved_when(
        &mut self,
        done: impl Future<Output = bool> + 'static,
        undo: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let a = self.announce_later(Box::new(undo));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if done.await {
                let _ = this.update(cx, |this, cx| this.say(a, cx));
            }
        })
        .detach();
    }

    /// The toast for a change just sent, named after the row pressed. None for a change that
    /// «Отменить» makes, and during «Вернуть всё», which keeps the undo for its own toast.
    pub(super) fn announce_later(&mut self, undo: Undo) -> Option<Announce> {
        if self.undoing {
            return None;
        }
        self.saved_gen += 1;
        if let Some(b) = self.bulk.as_mut() {
            b.undos.push(undo);
            return None;
        }
        Some(Announce {
            name: ui::take_touched(),
            undo,
        })
    }

    /// Shows the toast of a change that was saved.
    pub(super) fn say(&mut self, a: Option<Announce>, cx: &mut Context<Self>) {
        if let Some(a) = a {
            self.show_saved(a.name, false, a.undo, cx);
        }
    }

    /// The toast «Сохранено: <name> · Отменить» (`whole`: «<name> · Отменить») for 6 s;
    /// «Отменить» runs `undo`.
    fn show_saved(
        &mut self,
        name: Option<SharedString>,
        whole: bool,
        undo: Undo,
        cx: &mut Context<Self>,
    ) {
        self.saved_gen += 1;
        let gen_ = self.saved_gen;
        self.saved = Some(Saved {
            name,
            whole,
            undo: Some(undo),
            gen_,
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(SAVED_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this.saved.as_ref().is_some_and(|s| s.gen_ == gen_) {
                    this.saved = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// «Отменить» in the toast: the change saved last is taken back.
    fn undo_saved(&mut self, cx: &mut Context<Self>) {
        let Some(mut s) = self.saved.take() else {
            return;
        };
        if let Some(undo) = s.undo.take() {
            self.undoing = true;
            undo(self, cx);
            self.undoing = false;
        }
        cx.notify();
    }

    /// Runs an engine call with the toast of a failure.
    fn call<T: Send + 'static>(
        &mut self,
        what: &str,
        cx: &mut Context<Self>,
        make: impl FnOnce(&dyn crate::api::Backend) -> crate::api::Call<T>,
    ) {
        let what = what.to_owned();
        self.model.update(cx, |m, cx| {
            let b = m.backend();
            let call = make(b.as_ref());
            m.act(what, call, cx).detach();
        });
    }

    /// Asks for a folder (`folder`) or a file, then hands the path on.
    fn pick_path(
        &mut self,
        folder: bool,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, String, &mut Context<Self>) + 'static,
    ) {
        let rx = crate::pick::paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: None,
        }, cx);
        let model = self.model.clone();
        // The row that asked: the change made after the picker is named after it.
        let asker = ui::touched();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let picked = match rx.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(e)) => {
                    let what = if folder {
                        L(
                            "Couldn't open the folder picker",
                            "Не удалось открыть выбор папки",
                        )
                    } else {
                        L(
                            "Couldn't open the file picker",
                            "Не удалось открыть выбор файла",
                        )
                    };
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    None
                }
                _ => None,
            };
            let Some(path) = picked else { return };
            let path = path.to_string_lossy().into_owned();
            let _ = this.update(cx, |this, cx| {
                if let Some(t) = asker {
                    ui::touch(t);
                }
                then(this, path, cx)
            });
        })
        .detach();
    }

    /// What a page shows when its settings couldn't be read: the line and «Try again».
    fn read_failed(
        &self,
        id: &'static str,
        what: &str,
        p: &Palette,
        cx: &mut Context<Self>,
        again: fn(&mut Self, &mut Context<Self>),
    ) -> Div {
        ui::empty(theme::glyph::WARNING, what.to_owned(), p).child(
            crate::views::dialogs::btn(
                id,
                crate::views::dialogs::Btn::Ghost,
                crate::views::dialogs::Size::Sm,
                Some(theme::glyph::REFRESH),
                L("Try again", "Повторить"),
                false,
                p,
            )
            .on_click(cx.listener(move |this, _, _, cx| again(this, cx))),
        )
    }

    fn toast_info(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.to_owned();
        self.model
            .update(cx, |m, cx| m.toast(text, ToastTone::Info, None, None, cx));
    }

    // ---- drawing ---------------------------------------------------------------------------

    fn ensure_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let placeholder = L("Find a setting", "Найти настройку");
        if let Some(s) = &self.search {
            s.update(cx, |st, cx| st.set_placeholder(placeholder, window, cx));
            return s.clone();
        }
        let s = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        self._search_sub = Some(cx.subscribe_in(
            &s,
            window,
            |this, st, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let value = st.read(cx).value().to_string();
                    if value == this.search_query {
                        return;
                    }
                    let was_empty = this.search_query.trim().is_empty();
                    this.search_query = value;
                    // The results start at the top; the page the search led to is forgotten.
                    this.find_q.clear();
                    this.find_pending = false;
                    this.help_open = None;
                    this.jump = None;
                    if !this.search_query.trim().is_empty() {
                        this.leave_changed_view();
                    }
                    this.scroll.set_offset(point(px(0.), px(0.)));
                    if was_empty && !this.search_query.trim().is_empty() {
                        this.load_for_search(cx);
                    }
                    cx.notify();
                }
                // Enter opens the section of the first result, at its first row.
                InputEvent::PressEnter { .. } => {
                    if let Some(s) = this.first_found {
                        this.open_found(s, window, cx);
                    }
                }
                _ => {}
            },
        ));
        self.search = Some(s.clone());
        s
    }

    /// The data the pages of `row_search` load when they open, loaded for a search that
    /// starts (their rows must be there to be found). Downloads and Connections need nothing
    /// beyond the engine's snapshot and the app's settings; a page that does adds its loads
    /// here.
    fn load_for_search(&mut self, cx: &mut Context<Self>) {
        // General: what Windows says about .torrent files and magnet links.
        if self.assoc.is_none() {
            self.load_associations(cx);
        }
        // Network, Privacy and Access: the adapters, the extras, I2P and the Web UI.
        self.load_net_for_search(cx);
        // Notifications and RSS (`alerts.json`, the RSS options); Search's plugins and
        // Python (its indexers need the window for their boxes: they are found once the page
        // has read them).
        self.load_alerts(cx);
        self.load_plugin_settings(cx);
    }

    /// Opens section `s` from the search: the search box is emptied, the section shows its
    /// rows with the query marked and brings the first of them into view.
    fn open_found(&mut self, s: SettingsSection, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.search_query.trim().to_lowercase();
        self.search_query.clear();
        if let Some(st) = self.search.clone() {
            st.update(cx, |st, cx| st.set_value("", window, cx));
        }
        self.find_q = q;
        self.find_pending = true;
        self.nav_kbd = true;
        self.go(s, window, cx);
        cx.notify();
    }

    /// Scrolls the page so that `hit` (laid out at the current offset) is in view, a little
    /// below the top; one already in view stays where it is.
    fn bring_into_view(&mut self, hit: gpui_kit::Bounds<gpui_kit::Pixels>) {
        let view = self.scroll.bounds();
        if view.size.height <= px(0.) {
            return;
        }
        let top = view.origin.y + px(8.);
        let bottom = view.origin.y + view.size.height - px(8.);
        if hit.origin.y >= top && hit.origin.y + hit.size.height <= bottom {
            return;
        }
        let off = self.scroll.offset();
        let max = self.scroll.max_offset().y.max(px(0.));
        // Where the hit is in the page, from the page's top.
        let at = hit.origin.y - view.origin.y - off.y;
        let y = (at - px(56.)).max(px(0.)).min(max);
        self.scroll.set_offset(point(px(0.), -y));
    }

    /// Empties the search and leaves the caret in it, for the next try.
    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_query.clear();
        self.find_q.clear();
        self.find_pending = false;
        self.scroll.set_offset(point(px(0.), px(0.)));
        if let Some(s) = self.search.clone() {
            s.update(cx, |st, cx| st.set_value("", window, cx));
            let f = s.read(cx).focus_handle(cx);
            window.focus(&f, cx);
        }
        cx.notify();
    }

    /// `.g-nav`: «Настройки», the search, the groups of sections and «Клавиши» at the bottom.
    /// While searching (`hits`: rows found per section), the open section is not lit, every
    /// section with hits shows how many and the others are dimmed.
    fn nav(
        &mut self,
        section: SettingsSection,
        hits: Option<&[(SettingsSection, usize)]>,
        changed: usize,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let search_state = self.ensure_search(window, cx);
        let searching = hits.is_some();
        let changed_view = self.changed_view && !searching;
        // The list's edge and bar are read from its last layout: its first one is drawn twice.
        if self.nav_scroll.bounds().size.height <= px(0.) {
            window.request_animation_frame();
        }
        let item_h = nav_item_h();
        let k_soft = theme::mix(p.k, p.bg, if p.dark { 0.16 } else { 0.12 });

        let nav_row = |s: SettingsSection, cx: &mut Context<Self>| {
            let on = s == section && !searching && !changed_view;
            // Found by name only: not dimmed, but no number.
            let found = hits.and_then(|h| h.iter().find(|(x, _)| *x == s).map(|(_, n)| *n));
            let count = found.filter(|n| *n > 0);
            let dim = searching && found.is_none();
            let (hover_bg, hover_fg) = (p.raise_2, p.text);
            let press_bg = press_shade(gpui_kit::transparent_black(), hover_bg, p);
            div()
                .id(SharedString::from(format!("set-nav-{}", s.key())))
                .relative()
                .flex_shrink_0()
                .h(px(item_h))
                .pl(px(12.))
                .pr(px(10.))
                .rounded(theme::r(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(theme::fs(13.))
                .line_height(theme::fs(18.))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .key_stop()
                .map(|this| {
                    if on {
                        this.bg(p.raise_2).text_color(p.text)
                    } else {
                        this.text_color(if dim { p.text_3 } else { p.text_2 })
                            .hover(move |st| st.bg(hover_bg).text_color(hover_fg))
                            .active(move |st| st.bg(press_bg).text_color(hover_fg))
                    }
                })
                .when(on, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(3.))
                            .top(px(8.))
                            .bottom(px(8.))
                            .w(px(3.))
                            .rounded(px(2.))
                            .bg(p.k),
                    )
                })
                .child(
                    div()
                        .text_color(if on { p.text } else { p.text_3 })
                        // The open section's icon is its Fill twin.
                        .child(theme::svg_icon_inherit_as(section_svg(s), 16., on)),
                )
                .child(div().flex_1().min_w_0().truncate().child(s.label()))
                .when_some(count, |d, n| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .min_w(px(20.))
                            .h(px(18.))
                            .px(px(6.))
                            .rounded(px(9.))
                            .bg(k_soft)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(theme::fs(11.))
                            .line_height(theme::fs(12.))
                            .text_color(p.text)
                            .child(n.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.help_open = None;
                    if this.search_query.trim().is_empty() {
                        this.nav_kbd = false;
                        this.find_q.clear();
                        this.go(s, window, cx);
                    } else {
                        // From a search: the section opens with its hits marked.
                        this.open_found(s, window, cx);
                    }
                }))
        };

        let mut list = div()
            .id("set-nav-scroll")
            .track_scroll(&self.nav_scroll)
            .key_scroll(&self.nav_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(10.))
            .pb(px(10.))
            .flex()
            .flex_col()
            .gap(px(1.));
        for (gi, (g_title, secs)) in nav_groups().into_iter().enumerate() {
            list = list.child(
                theme::caps(g_title, p)
                    .mt(px(if gi == 0 { 2. } else { 12. }))
                    .mb(px(4.))
                    .mx(px(10.)),
            );
            for s in secs {
                list = list.child(nav_row(*s, cx));
            }
        }

        let q_empty = self.search_query.is_empty();
        let search_focused = search_state.read(cx).focus_handle(cx).is_focused(window);
        let search_box = div()
            .h(px(32.))
            .pl(px(10.))
            .pr(px(6.))
            .rounded(theme::r(8.))
            .bg(p.raise_2)
            .border_1()
            .border_color(if search_focused { p.text_3 } else { p.line })
            .flex()
            .items_center()
            .gap(px(7.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(theme::svg_icon("search", 16., p.text_3))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&search_state)
                        .appearance(false)
                        .bordered(false)
                        .h(px(26.))
                        .px_0()
                        .text_size(theme::fs(12.5)),
                ),
            )
            .map(|this| {
                if q_empty && ui::text_scale() > 1.05 {
                    // At a larger text size the placeholder needs the room.
                    this
                } else if q_empty {
                    // The key that brings the caret here.
                    this.child(
                        div()
                            .flex_shrink_0()
                            .px(px(5.))
                            .py(px(3.))
                            .rounded(theme::r(5.))
                            .border_1()
                            .border_color(p.line_2)
                            .text_size(theme::fs(10.5))
                            .line_height(theme::fs(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_3)
                            .child(crate::keys::shown("Ctrl+F")),
                    )
                } else {
                    this.child(
                        // 22 px to the eye, the box's whole height to the pointer.
                        icon_button(
                            "set-search-clear",
                            theme::svg_icon_inherit("x", 12.),
                            22.,
                            28.,
                            6.,
                            p.text_3,
                            p.text,
                            p,
                        )
                        .tooltip(tip(L("Clear the search", "Очистить поиск")))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.clear_search(window, cx)),
                        ),
                    )
                }
            });

        // «Изменено вами»: every row not at its default, from every section.
        let changed_item = {
            let on = changed_view;
            let (hover_bg, hover_fg) = (p.raise_2, p.text);
            let press_bg = press_shade(gpui_kit::transparent_black(), hover_bg, p);
            div()
                .id("set-nav-changed")
                .debug_selector(|| "set-nav-changed".to_owned())
                .relative()
                .flex_shrink_0()
                .mt(px(CHANGED_GAP - 10.))
                .mx(px(-2.))
                .h(px(item_h))
                .pl(px(12.))
                .pr(px(10.))
                .rounded(theme::r(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(theme::fs(13.))
                .line_height(theme::fs(18.))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .map(|this| {
                    if on {
                        this.bg(p.raise_2).text_color(p.text)
                    } else {
                        this.text_color(p.text_2)
                            .hover(move |st| st.bg(hover_bg).text_color(hover_fg))
                            .active(move |st| st.bg(press_bg).text_color(hover_fg))
                    }
                })
                .when(on, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(3.))
                            .top(px(8.))
                            .bottom(px(8.))
                            .w(px(3.))
                            .rounded(px(2.))
                            .bg(p.k),
                    )
                })
                .child(
                    div()
                        .text_color(if on { p.text } else { p.text_3 })
                        .child(theme::svg_icon_inherit_as("user-pen", 16., on)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(L("Changed by you", "Изменено вами")),
                )
                // The count as a quiet figure, not a pill: «Изменено вами» keeps its whole
                // width at 125 % text.
                .when(changed > 0, |d| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .ml(px(-4.))
                            .text_size(theme::fs(12.))
                            .line_height(theme::fs(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if on { p.text } else { p.text_3 })
                            .child(changed.to_string()),
                    )
                })
                .on_click(cx.listener(|this, _, window, cx| this.open_changed_view(window, cx)))
        };
        let keys_item = nav_row(SettingsSection::Keys, cx);
        div()
            .flex_shrink_0()
            .w(px(NAV_W))
            .h_full()
            .bg(p.bg_2)
            .border_r_1()
            .border_color(p.line)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(12.))
                    .pt(px(16.))
                    .pb(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .pl(px(6.))
                            .font_family(theme::font_display())
                            .text_size(theme::fs(19.))
                            .line_height(theme::fs(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(L("Settings", "Настройки")),
                    )
                    .child(search_box)
                    .child(changed_item),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(list)
                    .children(scroll_thumb(&self.nav_scroll, p.line_2)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(10.))
                    .py(px(8.))
                    .border_t_1()
                    .border_color(p.line)
                    .child(keys_item),
            )
    }

    /// The «Группы» card (`card_size`): the menu on the left; on the right a 64 px header
    /// (`title`, `desc`, the close button) over the body that scrolls (beside it `aside` with its
    /// width, which stays), and the toast of the last change at the bottom.
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        icon: Option<&'static str>,
        title: SharedString,
        desc: SharedString,
        nav: Div,
        body: Div,
        aside: Option<(f32, AnyElement)>,
        at: At,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let caps = crate::chrome::captions();
        let vp = window.viewport_size();
        let (card_w, card_h) = card_size(vp.width.as_f32(), vp.height.as_f32(), self.tall);
        let leaving = at.leaving;
        let focus: FocusHandle = self.focus.handle.clone();
        // `.g-hic`: the section's icon on a quiet tile before its name.
        let tile = icon.map(|i| {
            div()
                .flex_shrink_0()
                .size(px(36.))
                .rounded(theme::r(10.))
                .bg(p.raise_2)
                .border_1()
                .border_color(p.line)
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.text)
                .child(theme::svg_icon_inherit(i, 20.))
        });
        let header = div()
            .debug_selector(|| "set-frame-head".to_owned())
            .flex_shrink_0()
            .h(px((f32::from(theme::fs(22.)) + f32::from(theme::fs(16.)) + 26.).max(64.)))
            .pl(px(BODY_X))
            .pr(px(14.))
            .border_b_1()
            .border_color(p.line)
            .flex()
            .items_center()
            .gap(px(12.))
            .children(tile)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_family(theme::font_display())
                            .text_size(theme::fs(18.))
                            .line_height(theme::fs(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(title),
                    )
                    .child(
                        div()
                            .line_clamp(2)
                            .text_ellipsis()
                            .mt(px(1.))
                            .text_size(theme::fs(12.5))
                            .line_height(theme::fs(17.))
                            .text_color(p.text_2)
                            .child(desc),
                    ),
            )
            .child(
                close_button("settings-close".into(), p).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.menus.close();
                        this.close(window, cx)
                    },
                )),
            );
        let toast = self.toast(p, cx);
        let page_top = self.page_top.clone();
        let right_pane = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.surface)
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("set-body")
                            .track_scroll(&self.scroll)
                            .key_scroll(&self.scroll)
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .pl(px(BODY_X))
                            .pr(px(match &aside {
                                Some((w, _)) => BODY_X + w + appearance::ASIDE_GAP,
                                None => BODY_X,
                            }))
                            .pt(px(4.))
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .flex_col()
                                    .pb(px(72.))
                                    .child(
                                        canvas(
                                            move |b, _, _| page_top.set(Some(b)),
                                            |_, _, _, _| {},
                                        )
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .size_full(),
                                    )
                                    .child(body),
                            ),
                    )
                    // Over the page, so the wheel turns the page wherever the pointer is.
                    .children(aside.map(|(w, el)| {
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right(px(BODY_X))
                            .w(px(w))
                            .child(el)
                    }))
                    .children(scroll_thumb(&self.scroll, p.line_2))
                    .children(toast),
            );

        // On its way out the card keeps its look but takes no keys (no focus, no actions) and,
        // under its cover, no clicks.
        let card = div().id("settings-dlg");
        let card = if leaving {
            card
        } else {
            card.track_focus(&focus)
                .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                    // An open «?» card closes first; the focus stays on its «?».
                    if this.help_open.take().is_some() {
                        cx.notify();
                        return;
                    }
                    if this.menus.close() {
                        cx.notify();
                        return;
                    }
                    // Esc in a text box leaves it (and saves it, as a click beside it does);
                    // the next Esc closes Settings.
                    let in_search = this
                        .search
                        .as_ref()
                        .is_some_and(|s| s.read(cx).focus_handle(cx).is_focused(window));
                    if !in_search
                        && !this.focus.handle.is_focused(window)
                        && this.focus.handle.contains_focused(window, cx)
                    {
                        window.focus(&this.focus.handle, cx);
                        cx.notify();
                        return;
                    }
                    if !this.search_query.is_empty() {
                        this.clear_search(window, cx);
                    } else {
                        this.close(window, cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &crate::app::FindTorrent, window, cx| {
                    let s = this.ensure_search(window, cx);
                    let f = s.read(cx).focus_handle(cx);
                    window.focus(&f, cx);
                }))
        };
        let card = card
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let k = &e.keystroke;
                if k.modifiers.modified() || !this.focus.handle.is_focused(window) {
                    return;
                }
                let step: i32 = match k.key.as_str() {
                    "up" => -1,
                    "down" => 1,
                    _ => return,
                };
                let all = SettingsSection::ALL;
                let cur = this.model.read(cx).settings_section;
                let i = all.iter().position(|s| *s == cur).unwrap_or(0) as i32;
                let next = (i + step).clamp(0, all.len() as i32 - 1) as usize;
                if all[next] != cur {
                    this.nav_kbd = true;
                    this.find_q.clear();
                    this.go(all[next], window, cx);
                }
                cx.stop_propagation();
            }))
            // A press beside the rows: a change saved after it is not named after an old row.
            .capture_any_mouse_down(|_, _, _| ui::untouch())
            .capture_key_down(|e, _, _| {
                if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                    ui::untouch()
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    // A press in a text box (it marks the press as handled) keeps its focus:
                    // only a press beside the boxes takes it back to the card.
                    if !window.default_prevented() && !this.focus.handle.is_focused(window) {
                        window.focus(&this.focus.handle, cx);
                    }
                }),
            )
            .occlude()
            .debug_selector(|| "set-card".to_owned())
            .flex_shrink_0()
            .w(px(card_w))
            .h(px(card_h))
            .flex()
            .flex_row()
            .bg(p.surface)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(14.))
            .overflow_hidden()
            .shadow(p.shadow())
            .text_size(theme::fs(14.))
            .line_height(theme::fs(20.))
            .text_color(p.text)
            .child(nav.rounded_l(theme::r_in(14., 1.)))
            .child(right_pane.rounded_r(theme::r_in(14., 1.)))
            .when(leaving, |this| this.child(inert_cover("settings")));
        let smoke = if leaving {
            smoke_still(p)
        } else {
            smoke("settings", p)
                .child(
                    div()
                        .id("settings-out-bar")
                        .absolute()
                        .top_0()
                        .left_0()
                        .right(px(caps))
                        .h(px(sz::title_bar()))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.menus.close();
                            this.close(window, cx)
                        })),
                )
                .child(
                    div()
                        .id("settings-out")
                        .absolute()
                        .top(px(sz::title_bar()))
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.menus.close();
                            this.close(window, cx)
                        })),
                )
        };
        // The card and its smoke come and go as one (`dialogs::dialog` does the same).
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(smoke.opacity(at.v))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .pt(px(dialog_top()))
                    .px(px(EDGE))
                    .pb(px(EDGE))
                    // Tab and Shift+Tab go round the card's boxes, never to the window under it.
                    .child(if leaving {
                        card_at(card, at).into_any_element()
                    } else {
                        let trap = gpui_kit::base::FocusTrapElement::focus_trap(
                            card,
                            "settings-dlg",
                            &focus,
                        );
                        card_at(trap, at).into_any_element()
                    }),
            )
            .into_any_element()
    }

    /// `.g-toast`: «Сохранено: <row> · Отменить» at the bottom of the body for 6 s after a
    /// change. It rises in over 180 ms (the only motion of the page) and stays still.
    fn toast(&mut self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.saved.as_ref()?;
        let text = match &s.name {
            Some(n) if s.whole => n.to_string(),
            Some(n) => format!("{}: {n}", L("Saved", "Сохранено")),
            None => L("Saved", "Сохранено").to_owned(),
        };
        let gen_ = s.gen_;
        let (undo_bg, undo_hover) = (p.raise_2, p.raise_3);
        let mut shadow = p.shadow_sm();
        shadow.push(gpui_kit::BoxShadow {
            color: p.line_2,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(1.),
            inset: false,
        });
        // It takes presses, not the wheel: the page scrolls on under it.
        let pill = div()
            .id("set-saved")
            .relative()
            .block_mouse_except_scroll()
            .min_h(px(40.))
            .py(px(4.))
            .pl(px(14.))
            .pr(px(5.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(20.))
            .bg(p.menu)
            .shadow(shadow)
            .whitespace_nowrap()
            .text_size(theme::fs(12.5))
            .line_height(theme::fs(16.))
            .text_color(p.text)
            .child(theme::svg_icon("circle-check", 16., p.text_2))
            // The name of a long row takes a second line.
            .child(
                div().min_w_0().max_w(px(420.)).whitespace_normal().line_clamp(2).text_ellipsis().child(text),
            )
            .child(
                div()
                    .id("set-saved-undo")
                    .debug_selector(|| "set-saved-undo".into())
                    .flex_shrink_0()
                    .h(px(30.))
                    .px(px(13.))
                    .rounded(px(15.))
                    .bg(undo_bg)
                    .flex()
                    .items_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(undo_hover))
                    .child(L("Undo", "Отменить"))
                    .on_click(cx.listener(|this, _, _, cx| this.undo_saved(cx))),
            );
        let pill = if motion::reduced() {
            pill.into_any_element()
        } else {
            pill.with_animation(
                ("set-saved-in", gen_ as usize),
                Animation::new(motion::d(Duration::from_millis(180))).with_easing(motion::ease_out),
                |el, v| el.opacity(v).top(px(6. * (1. - v))),
            )
            .into_any_element()
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(18.))
                .flex()
                .justify_center()
                .child(pill)
                .into_any_element(),
        )
    }

    // ---- rows of the «Группы» pages ------------------------------------------------------

    /// A number setting as a row (`ui::num_box`): what empty means and the unit sit inside the
    /// box; the error of a refused value replaces the hint, in red, and goes as soon as the
    /// value is right; a press on the title puts the caret in the box; the box is saved when it
    /// is left or Enter is pressed (`commit`), and the toast names this row.
    pub(super) fn num_row(
        &mut self,
        n: Num,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let Num {
            key,
            title,
            value,
            hint,
            unit,
            empty,
            parent,
            default,
        } = n;
        let text = value.map(|v| v.to_string()).unwrap_or_default();
        let state = self.field(key, Some(text), &empty, window, cx);
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.fields.get(&key).and_then(|f| f.error.clone());
        self.titles.insert(key, title.clone());
        let inert = parent == Some(false);
        let boxed = ui::num_box_saying(
            &state,
            focus.clone(),
            focused,
            error.is_some(),
            &unit,
            &empty,
            inert,
            p,
        );
        ui::Row::new(SharedString::from(format!("set-num-{key:?}")), title)
            .control(boxed)
            .error(error)
            .focus_on_label(focus)
            .when_some(hint, |r, h| r.hint(h))
            .when_some(parent, |r, on| r.sub(on))
            .when_some(default, |r, d| {
                r.changed(
                    value != d,
                    cx.listener(move |this, _, _, cx| this.save_number(key, d, cx)),
                )
            })
    }

    /// The one folder control as a row (`ui::folder_control`): the folder in a field
    /// («Не выбрана» when there is none), «Обзор…» and, when `off` says what no folder means,
    /// × to clear it. `save` gets the folder picked, or None when it is cleared. The hint is
    /// `on` while there is a folder, else `off`. A folder that may be empty has empty as its
    /// default: such a row shows the changed mark while one is set, and «Вернуть как было»
    /// clears it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn folder_row(
        &mut self,
        id: &'static str,
        title: &str,
        now: Option<String>,
        on: &str,
        off: Option<&str>,
        save: SaveFolder,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let pick = save.clone();
        let browse: ui::OnClick = Box::new(cx.listener(move |this, _, _, cx| {
            let pick = pick.clone();
            this.pick_path(true, cx, move |this, f, cx| pick(this, Some(f), cx));
        }));
        let clear = off.map(|_| {
            let save = save.clone();
            Box::new(cx.listener(move |this, _, _, cx| save(this, None, cx))) as ui::OnClick
        });
        let hint = match (&now, off) {
            (None, Some(off)) => off,
            _ => on,
        };
        let set = now.is_some();
        let row = ui::Row::new(id, title.to_owned())
            .hint(hint.to_owned())
            .control(ui::folder_control(id, now.as_deref(), browse, clear, p));
        if off.is_some() {
            row.changed(set, cx.listener(move |this, _, _, cx| save(this, None, cx)))
        } else {
            row
        }
    }

    /// The page of section `s`, as its module builds it.
    fn page(
        &mut self,
        s: SettingsSection,
        app: &AppSettings,
        snap: &Snapshot,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let es = &self.engine(cx).unwrap_or_else(|| snap.settings.clone());
        match s {
            SettingsSection::General => self.general(app, es, p, window, cx),
            SettingsSection::Appearance => self.appearance(app, p, window, cx),
            SettingsSection::Layout => self.layout(app, p, window, cx),
            SettingsSection::Notifications => self.notifications(app, p, window, cx),
            SettingsSection::Downloads => self.downloads(app, es, p, window, cx),
            SettingsSection::Speed => self.speed(app, es, p, window, cx),
            SettingsSection::Connections => self.connections(app, es, p, window, cx),
            SettingsSection::Network => self.network(app, snap, es, p, window, cx),
            SettingsSection::Privacy => self.privacy(es, p, window, cx),
            SettingsSection::Search => self.search_page(p, window, cx),
            SettingsSection::Rss => self.rss_settings(app, p, window, cx),
            SettingsSection::Access => self.access(app, p, window, cx),
            SettingsSection::Advanced => self.advanced(app, es, p, window, cx),
            SettingsSection::Keys => access::keys(p),
        }
    }

    /// The search for `q`: the rows that answer it on the pages of `row_search` (each page in
    /// a search pass), and a link to each other section whose name, description or keywords
    /// hold it. In the order of the menu.
    fn search_all(
        &mut self,
        q: &str,
        app: &AppSettings,
        snap: &Snapshot,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(SettingsSection, Vec<AnyElement>, bool)> {
        let mut out = Vec::new();
        for s in menu_order() {
            let mut rows = Vec::new();
            if row_search(s) {
                ui::search_begin(q);
                let _ = self.page(s, app, snap, p, window, cx);
                rows = ui::search_end(p);
            }
            if !rows.is_empty() {
                out.push((s, rows, true));
            } else if section_matches(s, q) {
                // No row says it, but the section is about it (its name, description or
                // words): a link to the page, as for a page without rows.
                ui::search_begin(q);
                let link = ui::Row::new(SharedString::from(format!("set-find-{}", s.key())), s.label())
                    .hint(section_desc(s))
                    .control(ui::chevron(p))
                    .link()
                    .ends(true, true)
                    .on_click(cx.listener(move |this, _, window, cx| this.open_found(s, window, cx)))
                    .draw(p);
                let _ = ui::search_end(p);
                out.push((s, vec![link], false));
            }
        }
        out
    }

    /// The body while searching: the results under the crumbs of their sections, or what to
    /// try instead.
    fn results(
        &mut self,
        q: &str,
        found: Vec<(SettingsSection, Vec<AnyElement>, bool)>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        if found.is_empty() {
            let (hover, press) = (p.raise_2, p.raise_3);
            return div()
                .pt(px(70.))
                .px(px(40.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .text_color(p.text_2)
                .child(
                    div()
                        .size(px(48.))
                        .rounded_full()
                        .bg(p.raise_2)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(theme::svg_icon("search", 20., p.text_2)),
                )
                .child(
                    div()
                        .text_size(theme::fs(15.))
                        .line_height(theme::fs(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(tr(
                            format!("Nothing for “{q}”"),
                            format!("По «{q}» ничего нет"),
                        )),
                )
                .child(
                    div()
                        .text_size(theme::fs(12.5))
                        .line_height(theme::fs(18.))
                        .child(L(
                            "Try another word: “folder”, “peers”, “limit”, “port”.",
                            "Попробуйте другое слово: «папка», «пиры», «лимит», «порт»",
                        )),
                )
                .child(
                    div()
                        .id("set-search-none-clear")
                        .mt(px(6.))
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(theme::r(6.))
                        .flex()
                        .items_center()
                        .text_size(theme::fs(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .cursor_pointer()
                        .key_stop()
                        .hover(move |s| s.bg(hover))
                        .active(move |s| s.bg(press))
                        .child(L("Clear the search", "Очистить поиск"))
                        .on_click(cx.listener(|this, _, window, cx| this.clear_search(window, cx))),
                );
        }
        let mut body = div().flex().flex_col();
        for (s, rows, _) in found {
            let words = ui::crumb_words(group_of(s), s.label(), p);
            let frame =
                ui::group_frame(Some(section_svg(s)), words, None, None, ui::card(rows, p), p);
            body = body.child(ui::part(s.label(), false, frame, p));
        }
        body
    }

    /// The part of the page being read: its place in `parts`, as they were laid out last.
    fn part_now(&self, parts: &[ui::Part]) -> usize {
        let same = parts.len() == self.parts.len()
            && parts.iter().zip(&self.parts).all(|(a, b)| a.name == b.name);
        let Some(top) = self.page_top.get().filter(|_| same) else {
            return 0;
        };
        let y = -self.scroll.offset().y;
        if let Some((i, _)) = self.part_held.filter(|(_, at)| (*at - y).abs() < px(1.)) {
            return i.min(parts.len().saturating_sub(1));
        }
        let tops: Vec<f32> = self
            .parts
            .iter()
            .map(|s| s.at.get().map_or(0., |b| (b.top() - top.top()).as_f32() + ui::GROUP_GAP))
            .collect();
        let max = self.scroll.max_offset().y.as_f32();
        reading(&tops, y.as_f32(), max, self.scroll.bounds().size.height.as_f32())
    }

    /// Brings part `i` of the page to the top (as far as the page goes) and lights it.
    fn go_part(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(b) = self.parts.get(i).and_then(|s| s.at.get()) else {
            return;
        };
        self.flash = Some((ui::part_id(i), Instant::now()));
        self.help_open = None;
        let (view, off) = (self.scroll.bounds(), self.scroll.offset());
        let max = self.scroll.max_offset().y.max(px(0.));
        let y = (b.top() + px(ui::GROUP_GAP - 20.) - view.top() - off.y).max(px(0.)).min(max);
        self.scroll.set_offset(point(px(0.), -y));
        self.part_held = Some((i, y));
        cx.notify();
    }

    /// «На этой странице»: the parts of the page just built, beside it in a column `w` wide; the
    /// one being read is lit, a press goes to one. None when there is no room for it.
    fn toc(
        &mut self,
        w: Option<f32>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<(f32, AnyElement)> {
        let parts = ui::parts_end();
        let now = self.part_now(&parts);
        let twice = |s: &ui::Part| parts.iter().filter(|x| x.name == s.name).count() > 1;
        let (text, press) = (p.text, p.text_2);
        // A pixel in: the mark of the part being read is wider than the line it lies on.
        let mut list = div().ml(px(1.)).flex().flex_col().border_l_1().border_color(p.line_2);
        for (i, s) in parts.iter().enumerate() {
            let on = i == now;
            let id = SharedString::from(format!("set-part-{i}"));
            let name = if s.air && twice(s) {
                SharedString::from(format!("{} · {}", s.name, L("Air", "Эфир")))
            } else {
                s.name.clone()
            };
            list = list.child(
                div()
                    .id(id.clone())
                    .debug_selector(|| id.to_string())
                    .relative()
                    .pl(px(14.))
                    .py(px(5.))
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(17.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if on { p.text } else { p.text_3 })
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |d| d.text_color(text))
                    .active(move |d| d.text_color(press))
                    .when(on, |d| {
                        d.child(
                            div()
                                .debug_selector(|| "set-part-now".to_owned())
                                .absolute()
                                .left(px(-2.))
                                .top(px(5.))
                                .bottom(px(5.))
                                .w(px(2.))
                                .rounded(px(1.))
                                .bg(p.k),
                        )
                    })
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| this.go_part(i, cx))),
            );
        }
        let many = parts.len() > 1;
        self.parts = parts;
        let w = w?;
        let column = div().debug_selector(|| "set-parts".to_owned()).size_full().overflow_hidden();
        let column = column.when(many, |d| {
            d.pt(px(4. + ui::GROUP_GAP - TOP_LIFT)).flex().flex_col().gap(px(10.)).child(
                div()
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(22.))
                    .text_color(p.text_3)
                    .child(L("On this page", "На этой странице")),
            )
            .child(list)
        });
        Some((w, column.into_any_element()))
    }

    /// `.q-often`: «Часто нужно:» and links to the rows of the section people come for most;
    /// a link scrolls its row into view and lights it for a moment.
    fn often_line(
        &mut self,
        s: SettingsSection,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let links = section_often(s, self.air_on(cx), self.model.read(cx).look());
        if links.is_empty() {
            return None;
        }
        let mut line = div().flex().flex_wrap().items_center().gap_x(px(16.)).gap_y(px(6.));
        let (text_2, text, line_2) = (p.text_2, p.text, p.line_2);
        for (id, label) in links {
            let link_id = SharedString::from(format!("set-often-{id}"));
            line = line.child(
                div()
                    .id(link_id.clone())
                    .debug_selector(|| link_id.to_string())
                    .whitespace_nowrap()
                    .text_size(theme::fs(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(text_2)
                    .border_b_1()
                    .border_color(line_2)
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |st| st.text_color(text).border_color(text))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.help_open = None;
                        this.jump = Some((SharedString::from(id), 0));
                        this.jump_at.set(None);
                        this.flash = None;
                        cx.notify();
                    })),
            );
        }
        Some(ui::line_frame(L("Often needed:", "Часто нужно:"), line, p))
    }

    /// The body of «Изменено вами»: what it is and «Вернуть всё», then the changed rows of
    /// each section under its crumb, each with «Вернуть»; or, when nothing is changed, a line
    /// that says so.
    fn changed_body(
        &mut self,
        found: Vec<(SettingsSection, Vec<ui::Row>)>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        if found.is_empty() {
            return div()
                .pt(px(70.))
                .px(px(40.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .text_color(p.text_2)
                .child(
                    div()
                        .size(px(48.))
                        .rounded_full()
                        .bg(p.raise_2)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(theme::svg_icon("circle-check", 20., p.text_2)),
                )
                .child(
                    div()
                        .text_size(theme::fs(15.))
                        .line_height(theme::fs(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(L("Everything is as installed", "Всё как после установки")),
                )
                .child(
                    div()
                        .text_size(theme::fs(12.5))
                        .line_height(theme::fs(18.))
                        .child(L(
                            "Settings you change will be listed here.",
                            "Здесь появятся настройки, которые вы поменяли",
                        )),
                );
        }
        let busy = self.bulk.is_some();
        let top = div()
            .mt(px(18.))
            .mx(px(2.))
            .flex()
            .items_center()
            .gap(px(14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(18.))
                    .text_color(p.text_2)
                    .child(help::nb(L(
                        "Settings that differ from a new install. “Reset” on a row puts back only that one.",
                        "Настройки, которые отличаются от значений после установки. «Вернуть» у строки возвращает только её",
                    ))),
            )
            .child(
                ui::button_if(
                    "set-reset-all",
                    Some("undo-2"),
                    if busy {
                        L("Resetting…", "Возвращаю…")
                    } else {
                        L("Reset all", "Вернуть всё")
                    },
                    !busy,
                    p,
                )
                .when(!busy, |b| {
                    b.on_click(
                        cx.listener(|this, _, _, cx| this.start_reset_all(cx)),
                    )
                }),
            );
        let mut body = div().flex().flex_col().child(top);
        for (s, rows) in found {
            let words = ui::crumb_words(group_of(s), s.label(), p);
            let rows = ui::card(ui::draw_changed(rows, p), p);
            let frame = ui::group_frame(Some(section_svg(s)), words, None, None, rows, p);
            body = body.child(ui::part(s.label(), false, frame, p));
        }
        body
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("settings");
        let p = theme::colors(cx);
        let (open, section, app, snap) = {
            let m = self.model.read(cx);
            (
                m.settings_open,
                m.settings_section,
                m.app.clone(),
                m.snap.clone(),
            )
        };
        let ready = open && app.is_some() && snap.is_some();
        self.focus.sync(ready, window, cx);
        // On its way out the page stays as it was: the search box and the section are cleared
        // once it has gone.
        let Some(at) = self.presence.tick_open(ready, window, cx) else {
            if self.shown.take().is_some() {
                self.menus.close();
                self.search_query.clear();
                self.find_q.clear();
                self.find_pending = false;
                self.nav_kbd = false;
                self.saved = None;
                self.look_page.forget();
                self.parts.clear();
                self.part_held = None;
                self.help_open = None;
                self.help_last = None;
                self.jump = None;
                self.flash = None;
                self.changed_view = false;
                self.changed_count = None;
                self.finish_reset_closed(window, cx);
                cx.defer_in(window, |this, _, cx| this.tell_refused(cx));
                if let Some(s) = &self.search {
                    s.update(cx, |st, cx| st.set_value("", window, cx));
                }
            }
            return div().into_any_element();
        };
        self.window_handle = Some(window.window_handle());
        // Settings came from a file: every page reads its own again, as on opening, and a change
        // made before is not offered to be taken back.
        let imported = self.model.read(cx).imported;
        if ready && std::mem::replace(&mut self.imported, imported) != imported {
            self.shown = None;
            self.saved = None;
            self.changed_count = None;
            self.load_net_extras(cx);
            self.load_i2p(cx);
            self.load_webui(cx);
        }
        if !ready {
            self.menus.close();
        } else if self.shown != Some(section) {
            if self.shown.is_none() {
                // Settings just opened: the pages that load what they show load it now, so
                // «Изменено вами» counts their rows too.
                self.opened_at = Instant::now();
                cx.defer_in(window, |this, _, cx| this.load_for_search(cx));
            } else {
                self.leave_changed_view();
            }
            self.help_open = None;
            self.jump = None;
            self.flash = None;
            // A new page appears at once: no fade between pages.
            self.shown = Some(section);
            self.nav_kbd = false;
            self.menus.close();
            self.scroll.set_offset(point(px(0.), px(0.)));
            self.part_held = None;
            // Where the last section's search hit was is no place in this one.
            self.find_at.set(None);
            // A section opened again starts from the saved values (React mounts it anew): a
            // box left with a refused value and its error shows the saved value again. Such a
            // box waits for `tell_refused`: this frame may build its page too (the count of
            // «Изменено вами»), and the error would go before it is told.
            for f in self.fields.values_mut().filter(|f| f.error.is_none()) {
                f.synced = None;
            }
            cx.defer_in(window, |this, _, cx| this.tell_refused(cx));
            self.net.forget();
            self.web.forget();
            self.i2p.forget();
            self.alerts.forget();
            self.plug.forget();
            self.dl_page.forget();
            self.look_page.forget();
            cx.defer_in(window, move |this, window, cx| {
                this.enter(section, window, cx)
            });
        }
        // `--settings-show` (for pictures): «Изменено вами», a row's «?» card (the row brought
        // into sight first), a «Часто нужно» jump, or the whole page at once. Taken once.
        if ready && let Some(show) = self.model.update(cx, |m, _| m.settings_start.take()) {
            if show == "changed" {
                cx.defer_in(window, |this, window, cx| this.open_changed_view(window, cx));
            } else if let Some(id) = show.strip_prefix("help:") {
                let id = SharedString::from(id.to_owned());
                self.jump = Some((id.clone(), 0));
                self.help_open = Some(id);
            } else if let Some(id) = show.strip_prefix("jump:") {
                self.jump = Some((SharedString::from(id.to_owned()), 0));
            } else if let Some(name) = show.strip_prefix("cat:") {
                // A category's options, open under its row (Classic's sidebar, pictures), from
                // their first row or, after "@", the one named (`cat:Video@set-catrule-files-row`).
                let (name, row) = name.split_once('@').unwrap_or((name, "set-catrule-part-row"));
                self.cat_page.open = Some(name.to_owned());
                self.jump = Some((SharedString::from(row.to_owned()), 0));
            } else {
                self.tall = true;
            }
        }
        let (Some(app), Some(snap)) = (app, snap) else {
            return div().into_any_element();
        };

        // What stands beside the page: Appearance's preview, else the page's table of contents.
        let q = self.search_query.trim().to_lowercase();
        let vp = window.viewport_size();
        let page_w = card_size(vp.width.as_f32(), vp.height.as_f32(), self.tall).0
            - 2.
            - NAV_W
            - 2. * BODY_X;
        let looks = section == SettingsSection::Appearance && q.is_empty() && !self.changed_view;
        self.aside = looks.then(|| appearance::aside_width(page_w)).flatten();
        let toc = if looks { None } else { toc_width(page_w) };

        // «Справка рядом»: which card is out, and what the «?» of the rows do.
        let help_open = self.help_open.clone();
        if help_open.is_some() {
            self.help_last = help_open.clone();
        }
        let help_v = motion::presence(
            window,
            cx,
            "set-help-pop",
            help_open.is_some(),
            motion::POP_IN,
            motion::POP_OUT,
        );
        self.help_focus
            .borrow_mut()
            .top_up(24, || cx.focus_handle().tab_stop(true));
        ui::help_begin(Some(ui::HelpCtx {
            shown: help_v.and_then(|v| self.help_last.clone().map(|id| (id, v))),
            leaving: help_open.is_none(),
            toggle: Rc::new(cx.listener(|this, e: &ui::HelpPress, _, cx| this.toggle_help(e, cx))),
            outside: Rc::new(
                cx.listener(|this, e: &ui::HelpPress, _, cx| this.help_outside(e, cx)),
            ),
            focus: self.help_focus.clone(),
        }));
        // The row a «Часто нужно» link brought into view: lit at once, fading after a beat.
        let lit = self.flash.as_ref().and_then(|(id, t)| {
            let (hold, fade) = (0.25, 0.65);
            let el = t.elapsed().as_secs_f32();
            if el >= hold + fade {
                return None;
            }
            window.request_animation_frame();
            let v = if el < hold || motion::reduced() {
                1.
            } else {
                1. - motion::ease_out((el - hold) / fade)
            };
            Some((id.clone(), v))
        });
        if lit.is_none() {
            self.flash = None;
        }
        ui::flash(lit);

        // How many rows differ from their defaults (the menu shows it): counted again after a
        // change, else every few seconds (the engine's settings may change from elsewhere).
        let mut changed_list = None;
        // Just opened, the rows of the pages still loading come one after another.
        let soon = self.opened_at.elapsed() < Duration::from_secs(4);
        let every = Duration::from_millis(if soon { 400 } else { 3000 });
        if self.changed_view || self.bulk.is_some() {
            let list = self.changed_rows(&app, &snap, &p, window, cx);
            let n = list.iter().map(|(_, r)| r.len()).sum();
            self.changed_count = Some((n, self.saved_gen, Instant::now()));
            self.keep_changed(&list);
            changed_list = Some(list);
        } else if self.changed_count.as_ref().is_none_or(|(_, g, t)| {
            *g != self.saved_gen || t.elapsed() > every
        }) {
            let list = self.changed_rows(&app, &snap, &p, window, cx);
            let n = list.iter().map(|(_, r)| r.len()).sum();
            self.changed_count = Some((n, self.saved_gen, Instant::now()));
            self.keep_changed(&list);
        }
        let changed_n = self.changed_count.as_ref().map_or(0, |(n, _, _)| *n);

        if !q.is_empty() {
            // A search: the rows that answer it, from every page that has rows.
            let found = self.search_all(&q, &app, &snap, &p, window, cx);
            self.first_found = found.first().map(|(s, _, _)| *s);
            let hits: Vec<(SettingsSection, usize)> = found
                .iter()
                .map(|(s, rows, real)| (*s, if *real { rows.len() } else { 0 }))
                .collect();
            let total: usize = hits.iter().map(|(_, n)| n).sum();
            let links = found.iter().filter(|(_, _, real)| !real).count();
            let desc = if found.is_empty() {
                L("Nothing found", "Ничего не нашлось").to_owned()
            } else if total == 0 {
                tr(
                    format!("Sections: {links}"),
                    format!("Разделов: {links}"),
                )
            } else {
                tr(format!("Found: {total}"), format!("Найдено: {total}"))
            };
            ui::parts_begin();
            let body = self.results(&q, found, &p, cx);
            let aside = self.toc(toc, &p, cx);
            // A section found by its name (no rows) shows no number but is not dimmed.
            let nav = self.nav(section, Some(&hits), changed_n, &p, window, cx);
            return self.frame(
                None,
                L("Search", "Поиск").into(),
                desc.into(),
                nav,
                body,
                aside,
                at,
                &p,
                window,
                cx,
            );
        }
        self.first_found = None;

        if self.changed_view {
            let list = changed_list.unwrap_or_default();
            let n: usize = list.iter().map(|(_, r)| r.len()).sum();
            let desc = if n == 0 {
                L("Everything is as installed", "Всё как после установки").to_owned()
            } else {
                tr(
                    format!(
                        "{n} {} not as installed",
                        if n == 1 { "setting" } else { "settings" }
                    ),
                    format!(
                        "{n} {} не как после установки",
                        plural_ru(n, "настройка", "настройки", "настроек")
                    ),
                )
            };
            ui::parts_begin();
            let body = self.changed_body(list, &p, cx);
            let aside = self.toc(toc, &p, cx);
            let nav = self.nav(section, None, changed_n, &p, window, cx);
            return self.frame(
                Some("undo-2"),
                L("Changed by you", "Изменено вами").into(),
                desc.into(),
                nav,
                body,
                aside,
                at,
                &p,
                window,
                cx,
            );
        }

        // The search's first hit on this page, laid out in the last frame, comes into view.
        if self.find_pending
            && let Some(hit) = self.find_at.get()
        {
            self.find_pending = false;
            self.bring_into_view(hit);
        }
        self.find_at.set(None);
        // The row a «Часто нужно» link asked for, laid out in the last frame, comes into view
        // and is lit; a row the page does not draw now is given up after a few frames.
        // While Network waits for the engine, the rows above may still come and push it down:
        // the jump waits with it.
        let settled =
            section != SettingsSection::Network || (self.net.settled() && self.i2p.settled());
        let mut jumping = None;
        if !settled {
            jumping = self.jump.take();
        } else if let Some((id, tries)) = self.jump.take() {
            match self.jump_at.take() {
                Some(hit) => {
                    self.bring_into_view(hit);
                    self.flash = Some((id, Instant::now()));
                    window.request_animation_frame();
                }
                None if tries < 3 => jumping = Some((id, tries + 1)),
                None => {}
            }
        }
        ui::page_begin(&self.find_q, self.find_at.clone());
        if let Some((id, _)) = jumping.as_ref().filter(|_| settled) {
            ui::page_jump(id.clone(), self.jump_at.clone());
            window.request_animation_frame();
        }
        self.jump = jumping;
        ui::parts_begin();
        let page = self.page(section, &app, &snap, &p, window, cx);
        // A hit to bring into view is laid out in this frame: the next one scrolls to it.
        if ui::page_end() && self.find_pending {
            window.request_animation_frame();
        }
        // The table of contents names every part of the page; without it, the most needed rows.
        let often = if toc.is_some() { None } else { self.often_line(section, &p, cx) };
        let lift = if often.is_some() { 0. } else { TOP_LIFT };
        let body =
            div().flex().flex_col().children(often).child(div().mt(px(-lift)).child(page));
        let parts = self.toc(toc, &p, cx);
        let aside = match self.aside {
            Some(w) => {
                let h = card_size(vp.width.as_f32(), vp.height.as_f32(), false).1;
                Some((w, self.look_aside(w, h, &p, cx).into_any_element()))
            }
            None => parts,
        };
        let nav = self.nav(section, None, changed_n, &p, window, cx);
        self.frame(
            Some(section_svg(section)),
            section.label().into(),
            section_desc(section).into(),
            nav,
            body,
            aside,
            at,
            &p,
            window,
            cx,
        )
    }
}

/// The Russian form of a count: 1 настройка, 2 настройки, 5 настроек.
fn plural_ru(n: usize, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    let (a, b) = (n % 10, n % 100);
    if a == 1 && b != 11 {
        one
    } else if (2..=4).contains(&a) && !(12..=14).contains(&b) {
        few
    } else {
        many
    }
}

// ---- taking a change back --------------------------------------------------------------------

/// `fn $name(cur, from, to)`: the fields that differ between `from` and `to` are set in `cur`
/// as in `to`; the others keep what `cur` has (so «Отменить» takes back one change, not what
/// changed elsewhere meanwhile). Every field must be listed: a new one breaks the build here.
macro_rules! carry_fields {
    ($name:ident, $ty:ident { $($f:ident),* $(,)? }) => {
        fn $name(cur: &mut $ty, from: &$ty, to: &$ty) {
            let $ty { $($f: _),* } = to;
            $(
                if from.$f != to.$f {
                    cur.$f = to.$f.clone();
                }
            )*
        }
    };
}

carry_fields!(carry_app, AppSettings {
    theme,
    after_done,
    download_dir,
    interface,
    config_path,
    data_dir,
    watch_enabled,
    watch_dir,
    api_enabled,
    api_port,
    log_level,
    tray,
    start_minimized,
    start_with_windows,
    notify_done,
    keep_awake,
    disk_guard,
    disk_guard_min_gb,
    run_on_done,
    watch_dirs,
    schedule,
    rss_refresh_mins,
    notify_adapter,
    resolve_peer_countries,
    resolve_peer_hosts,
    eta_seconds,
    behaviour,
});

carry_fields!(carry_engine, EngineOptions {
    peer_limit_global,
    peer_limit_default,
    max_active_seeds,
    default_seed_time_mins,
    move_completed_to,
    blocklist,
    intake_proxy,
});

/// `carry_fields` for a struct the engine keeps as JSON (`AddingSettings`, `ShareSettings`,
/// `PeerRules`, …): `cur` with the top-level fields that differ between `from` and `to` as in
/// `to`.
pub(super) fn carry<T: Serialize + DeserializeOwned + Clone>(cur: &T, from: &T, to: &T) -> T {
    use serde_json::Value;
    let (Ok(Value::Object(mut c)), Ok(Value::Object(f)), Ok(Value::Object(t))) = (
        serde_json::to_value(cur),
        serde_json::to_value(from),
        serde_json::to_value(to),
    ) else {
        return to.clone();
    };
    for (k, v) in t {
        if f.get(&k) != Some(&v) {
            c.insert(k, v);
        }
    }
    serde_json::from_value(Value::Object(c)).unwrap_or_else(|_| to.clone())
}

// ---- values and checks ---------------------------------------------------------------------

/// The saved value behind a number box.
fn number_value(key: Key, s: &EngineSettings, app: &AppSettings) -> Option<u32> {
    match key {
        Key::Up => s.normal_limits().0,
        Key::Down => s.normal_limits().1,
        Key::SchUp => app.schedule.up_kib,
        Key::SchDown => app.schedule.down_kib,
        Key::DiskGuardMinGb => Some(app.disk_guard_min_gb),
        Key::PeersGlobal => s.peer_limit_global,
        Key::PeersDefault => s.peer_limit_default,
        Key::Seeds => s.max_active_seeds,
        Key::SeedTime => s.default_seed_time_mins,
        Key::Downloads => Some(s.max_active_downloads),
        key if limits::owns(key) => limits::value(key, s),
        key if behaviour::owns(key) => behaviour::value(key, s, app),
        _ => None,
    }
}

/// The range of a number box and what to say outside it.
fn number_spec(key: Key) -> (u32, u32, String) {
    let whole = |max: u32| match lang() {
        Lang::En => format!(
            "Enter a whole number from 1 to {}, or leave it empty for no limit.",
            fmt_num(max as u64)
        ),
        Lang::Ru => format!(
            "Целое число от 1 до {}, или пусто\u{a0}— без предела",
            fmt_num(max as u64)
        ),
    };
    match key {
        Key::DiskGuardMinGb => (
            1,
            u32::MAX,
            L(
                "Enter a positive whole number of GB.",
                "Введите целое число ГБ больше нуля.",
            )
            .to_owned(),
        ),
        Key::PeersGlobal | Key::PeersDefault => (1, 100_000, whole(100_000)),
        Key::Downloads => (
            1,
            10,
            L(
                "Enter a whole number from 1 to 10.",
                "Целое число от 1 до 10.",
            )
            .to_owned(),
        ),
        Key::Seeds => (1, 10_000, whole(10_000)),
        key if limits::owns(key) => limits::spec(key),
        key if behaviour::owns(key) => behaviour::spec(key),
        Key::SeedTime => (
            1,
            525_600,
            match lang() {
                Lang::En => format!(
                    "Enter whole minutes from 1 to {} (a year), or leave it empty.",
                    fmt_num(525_600)
                ),
                Lang::Ru => format!(
                    "Целое число минут от 1 до {} (год), или пусто.",
                    fmt_num(525_600)
                ),
            },
        ),
        _ => (
            16,
            10_000_000,
            L(
                "Enter a whole number of KB/s from 16 up, or leave it empty for no limit.",
                "Целое число КБ/с от 16, или пусто\u{a0}— без предела",
            )
            .to_owned(),
        ),
    }
}

/// `n.toLocaleString()`: 100,000 in English, 100 000 in Russian.
/// What a number box's text means: none (empty), a number in range, or what is wrong.
fn number_check(key: Key, t: &str) -> Result<Option<u32>, String> {
    let (min, max, bad) = number_spec(key);
    let t = t.trim();
    if t.is_empty() {
        // The queue always has a size; the rest read empty as "no limit".
        return if key == Key::Downloads {
            Err(bad)
        } else {
            Ok(None)
        };
    }
    match t.parse::<i64>() {
        Ok(n) if n >= min as i64 && n <= max as i64 => Ok(Some(n as u32)),
        _ => Err(bad),
    }
}

fn fmt_num(n: u64) -> String {
    let digits = n.to_string();
    let sep = match lang() {
        Lang::En => ",",
        Lang::Ru => "\u{a0}",
    };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

/// The text in the current language, both already made.
fn tr(en: String, ru: String) -> String {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
    }
}

/// A time of day, "H:MM" or "HH:MM" (00:00–23:59), as "HH:MM".
fn parse_hhmm(t: &str) -> Option<String> {
    let (h, m) = t.split_once(':')?;
    let digits = |s: &str, n: std::ops::RangeInclusive<usize>| {
        n.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
    };
    if !digits(h, 1..=2) || !digits(m, 2..=2) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// The local API's port (1024–65535).
fn api_port(t: &str) -> Option<u16> {
    t.parse::<u16>().ok().filter(|n| *n >= 1024)
}

/// Air's port (1–65535).
fn air_port(t: &str) -> Option<u16> {
    t.trim().parse::<u16>().ok().filter(|n| *n > 0)
}

/// The DHT nodes box: `host:port` separated by commas, spaces, semicolons or lines; or what
/// is wrong with the first one that isn't.
fn dht_nodes(text: &str) -> Result<Vec<String>, String> {
    let nodes: Vec<String> = text
        .split([',', ';', ' ', '\n'])
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .collect();
    match nodes
        .iter()
        .find(|n| bolttorrent_core::behaviour::check_node(n).is_err())
    {
        Some(bad) => Err(tr(
            format!("“{bad}” is not host:port, such as router.bittorrent.com:6881."),
            format!("«{bad}»\u{a0}— не хост:порт, например router.bittorrent.com:6881"),
        )),
        None => Ok(nodes),
    }
}

/// `^https?://\S+$` (any case)
fn is_http_url(t: &str) -> bool {
    let lower = t.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"));
    matches!(rest, Some(r) if !r.is_empty() && !r.chars().any(char::is_whitespace))
}

/// `listCheck`: an http(s) address or a full path (`C:\`, `\\server`, `/`).
fn list_check(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let drive =
        b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    if is_http_url(t) || drive || t.starts_with("\\\\") || t.starts_with('/') {
        None
    } else {
        Some(
            L(
                "Enter an http(s):// address or the full path to a file, such as C:\\Lists\\blocklist.p2p.",
                "Нужен адрес http(s):// или полный путь к файлу, например C:\\Lists\\blocklist.p2p.",
            )
            .to_owned(),
        )
    }
}

/// SOCKS5 / SOCKS5h URL with host and port 1–65535.
fn is_socks5(t: &str) -> bool {
    bolttorrent_core::validate_proxy(t).is_ok()
}

fn proxy_check(t: &str) -> Option<String> {
    (!is_socks5(t)).then(|| {
        L(
            "Write it as socks5://host:port or socks5h://host:port, with user:password@ before the host if the proxy asks for a login.",
            "Формат: socks5://хост:порт или socks5h://хост:порт; если прокси просит вход\u{a0}— логин:пароль@ перед хостом",
        )
        .to_owned()
    })
}

/// `samePath`: the same folder, whatever the case and a trailing slash.
fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches(['\\', '/']).to_lowercase() == b.trim_end_matches(['\\', '/']).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table of contents: every part has its turn while the page is turned from its top to
    /// its end, also the short ones that never reach the top.
    #[test]
    fn every_part_of_a_page_has_its_turn() {
        let (tops, view, height) = ([36., 400., 900., 1500., 1620., 1700.], 800., 1900.);
        let max = height - view;
        let mut seen = Vec::new();
        for y in 0..=max as usize {
            let now = reading(&tops, y as f32, max, view);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        assert_eq!(seen, [0, 1, 2, 3, 4, 5]);
        // A page that fits stays at its first part.
        assert_eq!(reading(&tops[..2], 0., 0., view), 0);
    }

    /// The words of the sections, for the links `search_all` gives when no row of a page says
    /// the word. The rows themselves are searched live in
    /// `input_tests::settings_search_finds_limits_ratio_and_peer_countries`.
    #[test]
    fn the_sections_answer_their_words() {
        for q in ["geoip", "country", "страна", "dns", "host"] {
            assert!(section_matches(SettingsSection::Connections, q), "{q}");
        }
        for q in ["eta", "seconds", "секунд"] {
            assert!(section_matches(SettingsSection::General, q), "{q}");
        }
        for q in ["schedule", "расписание"] {
            assert!(section_matches(SettingsSection::Speed, q), "{q}");
        }
        for q in ["watch", "категории", "log", "журнал"] {
            assert!(
                section_matches(SettingsSection::Downloads, q)
                    || section_matches(SettingsSection::Advanced, q),
                "{q}"
            );
        }
    }

    #[test]
    fn legacy_section_aliases_and_nav_height() {
        for (alias, want) in [
            ("windows", SettingsSection::General),
            ("behaviour", SettingsSection::General),
            ("behavior", SettingsSection::General),
            ("folders", SettingsSection::Downloads),
            ("schedule", SettingsSection::Speed),
            ("logs", SettingsSection::Advanced),
            ("log", SettingsSection::Advanced),
        ] {
            assert_eq!(SettingsSection::parse(alias), Some(want), "{alias}");
        }
        assert!(
            nav_height() <= 716.,
            "nav_height()={} exceeded the 716 px card",
            nav_height()
        );
    }

    #[test]
    fn checks_of_typed_values() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        assert_eq!(parse_hhmm("07:30").as_deref(), Some("07:30"));
        assert_eq!(parse_hhmm("7:30").as_deref(), Some("07:30"));
        assert_eq!(parse_hhmm("23:59").as_deref(), Some("23:59"));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("12:60"), None);
        assert_eq!(parse_hhmm("99:99"), None);
        assert_eq!(parse_hhmm("07-30"), None);
        assert_eq!(parse_hhmm("7:5"), None);
        assert_eq!(parse_hhmm("+7:30"), None);
        assert_eq!(api_port("8080"), Some(8080));
        assert_eq!(api_port("80"), None);
        assert_eq!(air_port(" 51413 "), Some(51413));
        assert_eq!(air_port("0"), None);
        assert_eq!(air_port("70000"), None);
        assert!(dht_nodes("router.bittorrent.com:6881, dht.example.org:6881").is_ok());
        assert!(dht_nodes("").is_ok_and(|n| n.is_empty()));
        assert!(dht_nodes("router.bittorrent.com").is_err());
        assert!(list_check("https://example.org/list.p2p").is_none());
        assert!(list_check("C:\\Lists\\blocklist.p2p").is_none());
        assert!(list_check("\\\\nas\\lists\\a.p2p").is_none());
        assert!(list_check("/home/a.p2p").is_none());
        assert!(list_check("lists\\a.p2p").is_some());
        assert!(list_check("ftp://x").is_some());
        assert!(is_socks5("socks5h://127.0.0.1:1080"));
        assert!(is_socks5("SOCKS5://user:pw@proxy.lan:1080/"));
        assert!(is_socks5("socks5://[::1]:9050"));
        assert!(!is_socks5("socks5://127.0.0.1"));
        assert!(!is_socks5("socks5://127.0.0.1:0"));
        assert!(!is_socks5("socks5://127.0.0.1:70000"));
        assert!(!is_socks5("http://127.0.0.1:1080"));
        assert!(!is_socks5("socks5://a b:1080"));
        assert_eq!(fmt_num(525_600), "525,600");
        assert_eq!(fmt_num(16), "16");
        crate::i18n::set_lang(Lang::Ru);
        assert_eq!(fmt_num(100_000), "100\u{a0}000");
        crate::i18n::set_lang(Lang::En);
        assert!(same_path("D:\\Torrents\\", "d:\\torrents"));
    }
}
