//! The title bar (`.t-title`, 40 px): the mark, the name, the menu bar and Windows' caption
//! buttons. The menus are gpui-component popup menus over the app's own actions, so every item
//! shows its shortcut; they dispatch from the layout's root, where the actions are handled
//! (the torrent commands by `views::list::actions`, the same ones the row menu and the keys
//! run). The menus are data first (`lines`), so tests can read them.
//!
//! The menu bar behaves as Windows' own: a press opens a menu, and while one is open the
//! pointer or ← and → open its neighbours at once, without a new entrance (`pop::Shown`).
//! Empty parts of the bar move the window, as in Tablo's title bar.

use gpui_kit::component::{
    Selectable as _, Sizable as _,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    menu::PopupMenu,
};
use gpui_kit::{
    Action, Anchor, AnyElement, Context, FocusHandle, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{AfterDone, Kind, SpeedMode, Torrent},
    app::{
        AddTorrent, BringBack, CycleTheme, FindTorrent, OpenCreate, OpenLog, OpenPalette, OpenRemote,
        OpenRss, OpenSearch, OpenSettings, ShowAir, ShowIntake, ShowKeys, ShowStats, ToggleMini, ToggleQuiet,
    },
    brand,
    chrome::Corners as _,
    i18n::L,
    layout::PaneDock,
    prefs::Look,
    theme::{self, Palette},
    views::list::{
        actions::{
            self as row_actions, AddPeersTo, AfterDoneNothing,
            AfterDoneQuit, AfterDoneShutdown, AfterDoneSleep, CopyComment, CopyContentPath,
            CopyHash, CopyHashV2, CopyMagnet,
            CopyName, EditTorrents, ForceStart, LockWindow, OpenFolder, OpenQueueSettings,
            OpenSpeedSettings, PauseAll, PlayTorrent, QueueBottom, QueueTop, Reannounce, Recheck,
            RenameTorrent, ResumeAll, SaveTorrentFile, LookForUpdates, ShowNews, SetLocation, ShowEvents, ShowHealth, SuperSeed, ToggleSession,
            OpenSearchPlugins, ReplaceTrackerAddress, UseFolder,
        },
        dht_search::can_search_dht,
        menu::{
            can_force, can_mark_complete, can_order, can_super_seed, force_label, playable,
            super_seed_label,
        },
    },
    views::update::{button, say::Say},
};

#[cfg(target_os = "macos")]
pub mod mac;

use super::{
    About, AirSettings, CheckFirst, ClassicView, DownloadRest, InvertSelection, LookClassic,
    LookTablo, MarkComplete, PauseSelected, QueueDownSelected, QueueUpSelected, Quit,
    RemoveSelected, ResetFilters, SearchDht, SelectAll, ShowBothNets, StartSelected,
    SwapPaneDock, TogglePane, ToggleSide,
    arrange::{Arrange, Node, Table},
};


/// Where the words of the title bar end (`ClassicView::probes`), and the air around the pill of a
/// newer version.
const TITLE_END: &str = "cl-title-end";
const PILL_GAP: f32 = 8.;

/// What the menus need to know when they open.
#[derive(Clone)]
pub struct Now {
    mode: Kind,
    /// Seeding through a VPN is on: the networks and Air's health have something to say.
    air: bool,
    /// The sidebar is there.
    side: bool,
    look: Look,
    quiet: bool,
    /// The docked details pane is on screen: not hidden by the layout, not folded, not in a
    /// window of its own.
    pane_shown: bool,
    /// Something to act on: the picked rows or the selected one.
    has_target: bool,
    /// What the layout's own Start, Pause and Remove would change (`ClassicView::can_act`).
    can_start: bool,
    can_pause: bool,
    can_remove: bool,
    /// Something that left the list can still come back.
    gone: bool,
    /// The selected torrent can go up or down the queue; some target can go to its ends.
    can_up: bool,
    can_down: bool,
    can_queue: bool,
    /// The merged list: the network the sidebar shows (`None`: both); `None` when split.
    net: Option<Option<Kind>>,
    /// The torrent the toggles read: the selected one, else the first picked.
    cursor: Option<Torrent>,
    after: AfterDone,
    /// The open tab's session is paused (Edit → Pause the session is ticked).
    session_paused: bool,
    /// How Classic's table is arranged; none in Tablo.
    table: Option<Table>,
    /// What there is to say of a newer version: «Проверить обновления…» says it.
    update: Say,
}

impl ClassicView {
    pub(crate) fn now(&self, cx: &gpui_kit::App) -> Now {
        let m = self.model.read(cx);
        let targets = row_actions::targets(m, None);
        let sel = m.selected.get(m.mode).clone();
        let cursor = targets
            .iter()
            .find(|t| Some(&t.info_hash) == sel.as_ref())
            .or(targets.first())
            .cloned();
        let (can_start, can_pause, can_remove) = self.can_act(cx);
        let (can_up, can_down) = self.queue_room(cx);
        let detached = crate::views::popout::is_open(cx, crate::layout::Panel::Details);
        Now {
            mode: m.mode,
            air: m.air_on(),
            side: m.prefs.layout.classic.side,
            look: m.look(),
            quiet: m
                .snap
                .as_deref()
                .is_some_and(|s| s.settings.speed_mode == SpeedMode::Quiet),
            pane_shown: !m.pane_folded
                && !detached
                && m.prefs.layout.classic.pane != crate::layout::PaneDock::Hidden,
            has_target: !targets.is_empty(),
            can_start,
            can_pause,
            can_remove,
            gone: m.last_gone(cx).is_some(),
            can_up,
            can_down,
            can_queue: targets
                .iter()
                .any(|t| can_order(t) && t.queue_pos.is_some()),
            net: m.merged().then_some(self.net),
            cursor,
            after: m.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done),
            session_paused: crate::views::session_ctl::session_paused(m),
            table: Some(self.table_now(cx)),
            update: m.update_say(),
        }
    }
}

/// One line of a menu, as data: the tests read it, `build` draws it. Every item is an action,
/// so the menu shows the key bound to it.
enum Line {
    Sep,
    Item {
        label: String,
        icon: Option<&'static str>,
        action: Box<dyn Action>,
        disabled: bool,
        /// A check mark instead of an icon.
        check: Option<bool>,
    },
    Sub {
        label: String,
        icon: &'static str,
        lines: Vec<Line>,
    },
}

impl Clone for Line {
    fn clone(&self) -> Self {
        match self {
            Line::Sep => Line::Sep,
            Line::Item {
                label,
                icon,
                action,
                disabled,
                check,
            } => Line::Item {
                label: label.clone(),
                icon: *icon,
                action: action.boxed_clone(),
                disabled: *disabled,
                check: *check,
            },
            Line::Sub { label, icon, lines } => Line::Sub {
                label: label.clone(),
                icon,
                lines: lines.clone(),
            },
        }
    }
}

fn item(label: &str, icon: &'static str, action: impl Action) -> Line {
    item_if(label, icon, action, true)
}

fn item_if(label: &str, icon: &'static str, action: impl Action, on: bool) -> Line {
    Line::Item {
        label: label.to_owned(),
        icon: Some(icon),
        action: Box::new(action),
        disabled: !on,
        check: None,
    }
}

fn check(label: &str, on: bool, action: impl Action) -> Line {
    Line::Item {
        label: label.to_owned(),
        icon: None,
        action: Box::new(action),
        disabled: false,
        check: Some(on),
    }
}

/// A line of the table's arrangement (`arrange`).
fn arrange(node: Node) -> Line {
    match node {
        Node::Sep => Line::Sep,
        Node::Check(label, on, change) => check(label, on, Arrange(change)),
        Node::Sub(label, icon, nodes) => Line::Sub {
            label: label.to_owned(),
            icon,
            lines: nodes.into_iter().map(arrange).collect(),
        },
    }
}

fn lines(which: Menu, n: &Now) -> Vec<Line> {
    let any = n.has_target;
    let t = n.cursor.as_ref();
    match which {
        Menu::File => vec![
            item(L("Add torrent or link…", "Добавить торрент или ссылку…"), "plus", AddTorrent),
            item(
                L("Share a folder or file…", "Поделиться папкой или файлом…"),
                "file-plus",
                OpenCreate,
            ),
            Line::Sep,
            item_if(
                L("Save .torrent…", "Сохранить .torrent…"),
                "save",
                SaveTorrentFile,
                any,
            ),
            Line::Sep,
            item(L("RSS feeds…", "RSS-ленты…"), "rss", OpenRss),
            item(
                L("Find torrents…", "Найти торрент…"),
                "telescope",
                OpenSearch,
            ),
            item(
                L("Where to search…", "Где искать…"),
                "puzzle",
                OpenSearchPlugins,
            ),
            item(
                L("Remote qBittorrent…", "Удалённый qBittorrent…"),
                "satellite-dish",
                OpenRemote,
            ),
            Line::Sep,
            item(L("Quit", "Выход"), "power", Quit),
        ],
        Menu::Edit => vec![
            item_if(L("Resume", "Продолжить"), "play", StartSelected, n.can_start),
            item_if(L("Pause", "Пауза"), "pause", PauseSelected, n.can_pause),
            item_if(
                t.map_or(L("Force start", "Запустить вне очереди"), force_label),
                "fast-forward",
                ForceStart,
                any && t.is_none_or(can_force),
            ),
            item_if(L("Remove…", "Убрать…"), "trash", RemoveSelected, n.can_remove),
            // Ctrl+Z: what left the list a moment ago comes back whole.
            item_if(L("Bring back the removed", "Вернуть убранное"), "undo-2", BringBack, n.gone),
            Line::Sep,
            item(L("Resume all", "Продолжить все"), "circle-play", ResumeAll),
            item(L("Pause all", "Приостановить все"), "hand", PauseAll),
            check(
                L("Pause the session", "Приостановить сессию"),
                n.session_paused,
                ToggleSession,
            ),
            Line::Sep,
            item_if(
                L("Up in the queue", "Выше в очереди"),
                "circle-chevron-up",
                QueueUpSelected,
                n.can_up,
            ),
            item_if(
                L("Down in the queue", "Ниже в очереди"),
                "circle-chevron-down",
                QueueDownSelected,
                n.can_down,
            ),
            item_if(
                L("Top of the queue", "Первой в очереди"),
                "arrow-up-to-line",
                QueueTop,
                n.can_queue,
            ),
            item_if(
                L("Bottom of the queue", "Последней в очереди"),
                "arrow-down-to-line",
                QueueBottom,
                n.can_queue,
            ),
            Line::Sep,
            item(L("Select all", "Выделить все"), "list-checks", SelectAll),
            item(
                L("Invert selection", "Обратить выделение"),
                "arrow-left-right",
                InvertSelection,
            ),
            item(L("Find…", "Найти…"), "search", FindTorrent),
        ],
        Menu::Torrent => vec![
            item_if(L("Rename…", "Переименовать…"), "pencil", RenameTorrent, any),
            item_if(
                L("Check files", "Проверить файлы"),
                "file-check",
                Recheck,
                any,
            ),
            item_if(
                L("Announce now", "Обновить трекеры"),
                "megaphone",
                Reannounce,
                any,
            ),
            Line::Sep,
            item_if(
                L("Category, tags, limits…", "Категория, метки, пределы…"),
                "square-pen",
                EditTorrents,
                any,
            ),
            item_if(
                // Air's files are seeded where they are: only a download's are moved.
                L("Move files…", "Перенести файлы…"),
                "folder-input",
                SetLocation,
                any && t.map_or(n.mode, |t| t.kind) == Kind::Intake,
            ),
            item_if(
                crate::views::dialogs::use_folder::label(),
                "folder-search",
                UseFolder,
                any,
            ),
            item_if(
                t.map_or(
                    L("Start super seeding", "Включить суперсид"),
                    super_seed_label,
                ),
                "sprout",
                SuperSeed,
                t.is_some_and(can_super_seed),
            ),
            item_if(
                L("Add peers…", "Добавить пиров…"),
                "user-plus",
                AddPeersTo,
                any,
            ),
            item_if(
                crate::views::dialogs::replace_trackers::label(),
                "replace",
                ReplaceTrackerAddress,
                any,
            ),
            Line::Sep,
            item_if(
                L("Open folder", "Открыть папку"),
                "folder-open",
                OpenFolder,
                any,
            ),
            item_if(
                L("Play in your player", "Смотреть в плеере"),
                "clapperboard",
                PlayTorrent,
                t.is_some_and(playable),
            ),
            Line::Sep,
            Line::Sub {
                label: L("Copy", "Скопировать").to_owned(),
                icon: "copy",
                lines: vec![
                    item_if(L("Name", "Название"), "copy", CopyName, any),
                    item_if(L("Info hash v1", "Инфо-хеш v1"), "hash", CopyHash, any),
                    item_if(
                        L("Info hash v2", "Инфо-хеш v2"),
                        "hash",
                        CopyHashV2,
                        t.is_some_and(|t| t.info_hash_v2.is_some()),
                    ),
                    item_if(L("Magnet link", "Magnet-ссылка"), "magnet", CopyMagnet, any),
                    item_if(
                        L("Comment", "Комментарий"),
                        "message-square",
                        CopyComment,
                        any,
                    ),
                    item_if(
                        L("Content path", "Путь к содержимому"),
                        "signpost",
                        CopyContentPath,
                        any,
                    ),
                ],
            },
            Line::Sub {
                label: L("More", "Ещё").to_owned(),
                icon: "ellipsis",
                lines: vec![
                    item_if(
                        L("Search DHT now", "Искать в DHT"),
                        "atom",
                        SearchDht,
                        t.is_some_and(can_search_dht),
                    ),
                    item_if(
                        L("Check first", "Проверить первым"),
                        "scan-search",
                        CheckFirst,
                        t.is_some_and(Torrent::in_check_line),
                    ),
                    item_if(
                        crate::views::mark_complete::label(),
                        "file-check",
                        MarkComplete,
                        t.is_some_and(can_mark_complete),
                    ),
                    item_if(
                        crate::views::dialogs::use_folder::rest_label(),
                        "download",
                        DownloadRest,
                        t.is_some_and(|t| t.kind == Kind::Intake && t.found_part.is_some()),
                    ),
                ],
            },
        ],
        Menu::View => {
            // Split, the networks are the tabs; merged, they filter the one list as the
            // sidebar's «Сеть» does, «all» included.
            let shows = |k: Kind| match n.net {
                Some(net) => net == Some(k),
                None => n.mode == k,
            };
            let mut v = Vec::new();
            if let Some(net) = n.net.filter(|_| n.air) {
                v.push(check(
                    L("Both networks", "Обе сети"),
                    net.is_none(),
                    ShowBothNets,
                ));
            }
            if n.air {
                v.extend([
                    check(
                        L("Regular network", "Обычная сеть"),
                        shows(Kind::Intake),
                        ShowIntake,
                    ),
                    check(
                        L("Air (through the VPN)", "Эфир (через VPN)"),
                        shows(Kind::Air),
                        ShowAir,
                    ),
                    Line::Sep,
                ]);
            }
            v.extend([
                check(L("Sidebar", "Боковая панель"), n.side, ToggleSide),
                check(
                    L("Details pane", "Панель подробностей"),
                    n.pane_shown,
                    TogglePane,
                ),
            ]);
            if let Some(t) = &n.table {
                v.extend([
                    check(
                        L("Details beside the table", "Подробности справа"),
                        t.l.pane == PaneDock::Right,
                        SwapPaneDock,
                    ),
                    Line::Sep,
                    arrange(t.columns()),
                    arrange(t.rows()),
                    arrange(t.groups()),
                    arrange(t.double_click()),
                    item_if(L("Reset the filters", "Сбросить фильтры"), "funnel-x", ResetFilters, t.filtered),
                    Line::Sep,
                ]);
            }
            v.extend([
                item(L("Statistics", "Статистика"), "chart-column", ShowStats),
                item(L("Event log", "Журнал событий"), "history", ShowEvents),
                item(L("Technical log", "Технический журнал"), "scroll-text", OpenLog),
                Line::Sep,
                item(L("Switch theme", "Сменить тему"), "sun-moon", CycleTheme),
                check(
                    L("Look: Tablo", "Вид: Табло"),
                    n.look == Look::Tablo,
                    LookTablo,
                ),
                check(
                    L("Look: Classic", "Вид: Классика"),
                    n.look == Look::Classic,
                    LookClassic,
                ),
            ]);
            v
        }
        Menu::Tools => {
            let mut v = vec![
            item(
                L("Command palette", "Палитра команд"),
                "command",
                OpenPalette,
            ),
            item(
                L("Mini window", "Мини-окно"),
                "picture-in-picture-2",
                ToggleMini,
            ),
            check(L("Quiet mode", "Тихий режим"), n.quiet, ToggleQuiet),
            item(L("Lock BoltTorrent", "Заблокировать BoltTorrent"), "lock", LockWindow),
            if n.air {
                item(L("Air health…", "Здоровье Эфира…"), "heart-pulse", ShowHealth)
            } else {
                item(
                    L("Seeding through a VPN…", "Раздача через VPN…"),
                    "radio-tower",
                    AirSettings,
                )
            },
            ];
            v.extend([
            Line::Sep,
            Line::Sub {
                label: L("When downloads finish", "Когда всё скачается").to_owned(),
                icon: "power",
                lines: vec![
                    check(
                        L("Do nothing", "Ничего не делать"),
                        n.after == AfterDone::Nothing,
                        AfterDoneNothing,
                    ),
                    check(
                        L("Sleep", "Перевести в сон"),
                        n.after == AfterDone::Sleep,
                        AfterDoneSleep,
                    ),
                    check(
                        L("Shut down", "Выключить компьютер"),
                        n.after == AfterDone::Shutdown,
                        AfterDoneShutdown,
                    ),
                    check(
                        L("Quit BoltTorrent", "Выйти из BoltTorrent"),
                        n.after == AfterDone::Quit,
                        AfterDoneQuit,
                    ),
                ],
            },
            item(
                L("Speed limits…", "Пределы скорости…"),
                "gauge",
                OpenSpeedSettings,
            ),
            item(
                L("Queue and seeding…", "Очередь и раздача…"),
                "list-ordered",
                OpenQueueSettings,
            ),
            Line::Sep,
            item(L("Settings…", "Настройки…"), "settings", OpenSettings),
            ]);
            v
        }
        Menu::Help => vec![
            item(
                L("Keyboard shortcuts", "Горячие клавиши"),
                "keyboard",
                ShowKeys,
            ),
            item(L("Technical log", "Технический журнал"), "scroll-text", OpenLog),
            Line::Sep,
            item(&n.update.menu(), "package", LookForUpdates),
            item(
                L("What's new in BoltTorrent", "Что нового в BoltTorrent"),
                "newspaper",
                ShowNews,
            ),
            item(L("About BoltTorrent", "О BoltTorrent"), "badge-info", About),
        ],
    }
}

/// The keys that run `action` in the layout, the shorter of two (the palette has Ctrl+P and
/// Ctrl+Shift+P).
fn keys_of(action: &dyn Action, layout: &FocusHandle, window: &Window) -> Option<String> {
    let mut all = window.bindings_for_action_in(action, layout);
    if all.is_empty() {
        all = window.bindings_for_action(action);
    }
    all.iter().filter_map(crate::keys::written).min_by_key(|k| k.chars().count())
}

/// Draws the lines into a gpui-component menu. `layout`: what their actions are run on. The keys
/// are written as everywhere in the program, which gpui-kit would write its own way.
fn build(
    mut menu: PopupMenu,
    lines: Vec<Line>,
    layout: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    // A menu with icons gives every line a 16 px slot (its icon, the check or a blank), so the
    // labels line up: gpui-kit's own check and blank are 12 px.
    let slots = lines.iter().any(|l| match l {
        Line::Item { icon, check, .. } => icon.is_some() || *check == Some(true),
        Line::Sub { .. } => true,
        Line::Sep => false,
    });
    for l in lines {
        menu = match l {
            Line::Sep => menu.separator(),
            Line::Item {
                label,
                icon,
                action,
                disabled,
                check,
            } => {
                let on = check == Some(true);
                let item = match keys_of(&*action, layout, window) {
                    Some(keys) => theme::menu_keyed(label, keys, disabled),
                    None => theme::menu_item(label).disabled(disabled),
                };
                let layout = layout.clone();
                let mut item = item.checked(on).on_click(move |_, window, cx| {
                    layout.focus(window, cx);
                    window.dispatch_action(action.boxed_clone(), cx);
                });
                if slots {
                    item = item.icon(theme::menu_icon(icon, on));
                }
                menu.item(item)
            }
            Line::Sub {
                label,
                icon: i,
                lines,
            } => {
                let layout = layout.clone();
                menu.submenu_with_icon(
                    Some(theme::menu_icon(Some(i), false)),
                    label,
                    window,
                    cx,
                    move |m, w, cx| build(m.min_w(px(220.)), lines.clone(), &layout, w, cx),
                )
            }
        };
    }
    menu
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Menu {
    File,
    Edit,
    Torrent,
    View,
    Tools,
    Help,
}

impl Menu {
    const ALL: [Menu; 6] = [
        Menu::File,
        Menu::Edit,
        Menu::Torrent,
        Menu::View,
        Menu::Tools,
        Menu::Help,
    ];

    /// The name its button is drawn under (`ClassicView::probes`).
    fn probe(self) -> &'static str {
        match self {
            Menu::File => "cl-menu-file",
            Menu::Edit => "cl-menu-edit",
            Menu::Torrent => "cl-menu-torrent",
            Menu::View => "cl-menu-view",
            Menu::Tools => "cl-menu-tools",
            Menu::Help => "cl-menu-help",
        }
    }

    fn label(self) -> &'static str {
        let (en, ru) = self.names();
        L(en, ru)
    }

    fn names(self) -> (&'static str, &'static str) {
        match self {
            Menu::File => ("File", "Файл"),
            Menu::Edit => ("Edit", "Правка"),
            Menu::Torrent => ("Torrent", "Раздача"),
            Menu::View => ("View", "Вид"),
            Menu::Tools => ("Tools", "Инструменты"),
            Menu::Help => ("Help", "Справка"),
        }
    }

    /// The next menu of the bar, or the one before; round its ends.
    pub(super) fn beside(self, next: bool) -> Menu {
        let n = Menu::ALL.len();
        let i = self as usize;
        Menu::ALL[if next { (i + 1) % n } else { (i + n - 1) % n }]
    }

    /// The menu whose name begins with `letter`, looking on from this one, and whether it is the only
    /// one. A Latin letter finds the English name too: the keyboard may be on its other language.
    pub(super) fn by_letter(self, letter: &str) -> Option<(Menu, bool)> {
        let letter = letter.to_lowercase();
        let begins = |name: &str| name.to_lowercase().starts_with(&letter);
        let find = |hit: &dyn Fn(Menu) -> bool| {
            let mut at = self;
            let mut found = Vec::new();
            for _ in Menu::ALL {
                at = at.beside(true);
                if hit(at) {
                    found.push(at);
                }
            }
            found.first().map(|m| (*m, found.len() == 1))
        };
        find(&|m| begins(m.label())).or_else(|| find(&|m| begins(m.names().0)))
    }
}

impl ClassicView {
    /// The open menu of the bar, if it is open (not on its way out).
    fn bar_open(&self) -> Option<Menu> {
        self.bar
            .as_ref()
            .filter(|b| b.is_open())
            .and_then(|b| Menu::ALL.get(b.tag).copied())
    }

    /// Opens `which` under its button; with another menu of the bar open it takes that one's
    /// place at once.
    pub(super) fn open_bar(
        &mut self,
        which: Menu,
        by_keys: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(b) = self.probes.borrow().get(which.probe()).copied() else {
            return;
        };
        let at = point(b.left(), b.bottom() + px(4.));
        let n = self.now(cx);
        let ctx = self.focus.clone();
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu =
                menu.action_context(ctx.clone())
                    // No bar over a menu that fits, and none taller than the window.
                    .max_h(crate::chrome::room(window).height - crate::chrome::inside(at, window).y - px(8.))
                    .min_w(px(if which == Menu::Help { 230. } else { 260. }));
            build(menu, lines(which, &n), &ctx, window, cx)
        });
        let sub = cx.subscribe_in(
            &menu,
            window,
            |this, menu, _: &gpui_kit::DismissEvent, window, cx| {
                let Some(b) = this.bar.as_mut().filter(|b| b.is_open() && b.menu == *menu) else {
                    return;
                };
                if b.close() {
                    this.bar = None;
                }
                // The menu hands the focus back to the layout's root, where its actions are
                // handled; the table takes it from there, so the arrows, Space and Enter work
                // again at once. An action that moved the focus elsewhere (a dialog's field)
                // keeps it there.
                if this.focus.is_focused(window) {
                    window.focus(&this.table_focus, cx);
                }
                cx.notify();
            },
        );
        let fh = menu.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        let tag = which as usize;
        match self.bar.as_mut().filter(|b| b.is_open()) {
            Some(b) => b.swap(menu, at, tag, sub),
            None => {
                self.bar = Some(super::pop::Shown::new(
                    menu,
                    at,
                    Anchor::TopLeft,
                    tag,
                    by_keys,
                    sub,
                ))
            }
        }
        cx.notify();
    }

    /// A press on a menu's name: opens it, or closes it when it is the open one.
    fn press_bar(&mut self, which: Menu, window: &mut Window, cx: &mut Context<Self>) {
        if self.bar_open() == Some(which) {
            self.close_bar(window, cx);
            return;
        }
        self.walk = None;
        self.open_bar(which, false, window, cx);
    }

    /// Puts the open menu of the bar away; false when none is open.
    pub(super) fn close_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(b) = self.bar.as_mut().filter(|b| b.is_open()) else {
            return false;
        };
        if b.close() {
            self.bar = None;
        }
        window.focus(&self.table_focus, cx);
        cx.notify();
        true
    }

    /// ← and → in an open menu: the neighbour opens in its place.
    pub(super) fn step_bar(&mut self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.bar_open() else { return };
        self.open_bar(open.beside(next), true, window, cx);
    }

    fn menu_button(&self, which: Menu, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let style = ButtonCustomVariant::new(cx)
            .foreground(p.text_2)
            .hover_foreground(p.text)
            .hover(p.raise_2)
            .active(p.raise_3);
        let id = which as usize;
        let open = self.bar_open() == Some(which) || self.walks_at() == Some(which);
        div()
            .id(("cl-menu-wrap", id))
            .debug_selector(move || which.probe().to_owned())
            .relative()
            .occlude()
            .child(
                Button::new(("cl-menu", id))
                    .label(which.label())
                    .custom(style)
                    .small()
                    .compact()
                    .rounded(theme::r(6.))
                    .px(px(9.))
                    .h(px(26.))
                    .text_size(theme::fs(12.5))
                    .selected(open)
                    // A menu opens on the press, as Windows' own.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.press_bar(which, window, cx);
                        }),
                    ),
            )
            .child(super::ui::probe(self.probes.clone(), which.probe()))
            // While a menu of the bar is open, the pointer opens the one it comes to.
            .on_hover(cx.listener(move |this, on: &bool, window, cx| {
                if *on && this.bar_open().is_some_and(|m| m != which) {
                    this.open_bar(which, false, window, cx);
                }
            }))
            .into_any_element()
    }

    pub(super) fn render_title(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::colors(cx);
        let demo = self.model.read(cx).is_demo();
        // The pill of a newer version says its word where the menus leave it room.
        let model = self.model.clone();
        let word = {
            let [full, _] = button::widths(&model.read(cx).update_say(), window);
            let menus = self.probes.borrow().get(TITLE_END).map_or(0., |b| crate::chrome::inside(b.origin, window).x.as_f32());
            let free = crate::chrome::room(window).width.as_f32() - crate::chrome::captions() - menus;
            free >= full + 2. * PILL_GAP
        };
        let pill = self.update.draw(&model, word, &p, window, cx);
        let (ends, view) = (self.probes.clone(), cx.entity_id());
        let menus = div().id("cl-menus").flex().items_center().gap(px(2.)).ml(px(10.));
        let mut menus = self.walkable(menus, cx);
        // The layout may hide the menu bar; Alt shows it (`ClassicView::menus_shown`).
        if self.menus_shown(cx) {
            for which in Menu::ALL {
                menus = menus.child(self.menu_button(which, &p, cx));
            }
        }
        let brand = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(brand::tile(20.))
            .child(
                div()
                    .text_size(theme::fs(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child("BoltTorrent"),
            );
        let demo_badge = demo.then(|| {
            div()
                .id("cl-demo")
                .occlude()
                .ml(px(4.))
                .px(px(6.))
                .h(px(18.))
                .flex()
                .items_center()
                .rounded(theme::r(5.))
                .border_1()
                .border_color(p.amber.opacity(0.45))
                .text_size(theme::fs(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.amber)
                .child(L("DEMO", "ДЕМО"))
                .tooltip(super::ui::tip(L(
                    "The window runs on demo data",
                    "Окно работает на демонстрационных данных",
                )))
        });
        div()
            .id("cl-title")
            .window_top(window)
            .h(px(super::title_h()))
            .flex_shrink_0()
            .flex()
            .items_center()
            .bg(p.bg_2)
            .child(
                div()
                    .id("cl-drag")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .pl(px(crate::chrome::lead(14., window)))
                    .map(|d| crate::chrome::drag(d, window, cx))
                    .child(brand)
                    .child(menus)
                    .children(demo_badge)
                    // Where the menus end: from here the bar is free.
                    .child(
                        canvas(
                            move |b, window, _| {
                                let was = ends.borrow_mut().insert(TITLE_END, b);
                                if was != Some(b) {
                                    window.on_next_frame(move |_, cx| cx.notify(view));
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .w(px(0.))
                        .h_full()
                        .flex_shrink_0(),
                    )
                    .child(div().flex_1())
                    .children(pill.map(|pill| div().flex_shrink_0().mx(px(PILL_GAP)).child(pill))),
            )
            .child(crate::chrome::buttons(&p, window.is_maximized()))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::StateName,
        i18n::{Lang, TEST_LOCK, set_lang},
        views::list::sort::tests::torrent,
    };

    fn now_with(cursor: Option<Torrent>, mode: Kind) -> Now {
        let some = cursor.is_some();
        let queue = cursor
            .as_ref()
            .is_some_and(|t| can_order(t) && t.queue_pos.is_some());
        Now {
            mode,
            air: true,
            side: true,
            look: Look::Classic,
            quiet: false,
            pane_shown: true,
            has_target: some,
            can_start: some,
            can_pause: some,
            can_remove: some,
            gone: false,
            can_up: queue,
            can_down: queue,
            can_queue: queue,
            net: None,
            cursor,
            after: AfterDone::Sleep,
            session_paused: false,
            table: Some(Table {
                l: Default::default(),
                density: Default::default(),
                filtered: false,
            }),
            update: Say::Nothing,
        }
    }

    /// (label, action, disabled, checked) of every item, submenus included.
    fn items(lines: &[Line]) -> Vec<(String, &'static str, bool, Option<bool>)> {
        let mut out = Vec::new();
        for l in lines {
            match l {
                Line::Sep => {}
                Line::Item {
                    label,
                    action,
                    disabled,
                    check,
                    ..
                } => out.push((label.clone(), action.name(), *disabled, *check)),
                Line::Sub { lines, .. } => out.extend(items(lines)),
            }
        }
        out
    }

    fn all(n: &Now) -> Vec<(String, &'static str, bool, Option<bool>)> {
        Menu::ALL
            .iter()
            .flat_map(|m| items(&lines(*m, n)))
            .collect()
    }

    #[test]
    fn every_torrent_command_is_in_the_menu_bar() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut t = torrent("x", Kind::Intake, StateName::Downloading);
        t.progress_bytes = 10;
        t.content = crate::api::ContentHint::Video;
        let n = now_with(Some(t), Kind::Intake);
        let names: Vec<&str> = all(&n).iter().map(|i| i.1).collect();
        for a in [
            StartSelected.name(),
            PauseSelected.name(),
            ForceStart.name(),
            RemoveSelected.name(),
            ResumeAll.name(),
            PauseAll.name(),
            QueueUpSelected.name(),
            QueueDownSelected.name(),
            QueueTop.name(),
            QueueBottom.name(),
            Recheck.name(),
            Reannounce.name(),
            EditTorrents.name(),
            SetLocation.name(),
            UseFolder.name(),
            SuperSeed.name(),
            AddPeersTo.name(),
            ReplaceTrackerAddress.name(),
            OpenFolder.name(),
            PlayTorrent.name(),
            CopyName.name(),
            CopyMagnet.name(),
            CopyHash.name(),
            CopyHashV2.name(),
            CopyComment.name(),
            CopyContentPath.name(),
            ToggleSession.name(),
            LockWindow.name(),
            InvertSelection.name(),
            SaveTorrentFile.name(),
            AddTorrent.name(),
            OpenCreate.name(),
            OpenRss.name(),
            OpenSearch.name(),
            OpenSearchPlugins.name(),
            OpenRemote.name(),
            ShowEvents.name(),
            ShowHealth.name(),
            OpenLog.name(),
            ShowStats.name(),
            AfterDoneNothing.name(),
            AfterDoneSleep.name(),
            AfterDoneShutdown.name(),
            AfterDoneQuit.name(),
            OpenSpeedSettings.name(),
            OpenQueueSettings.name(),
            OpenSettings.name(),
        ] {
            assert!(names.contains(&a), "{a} is not in the menu bar");
        }
    }

    /// What the palette can do with a torrent has a line in the menu bar.
    #[test]
    fn the_menu_bar_has_every_torrent_command_of_the_palette() {
        use crate::views::list::menu::RowAct as R;
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut t = torrent("x", Kind::Intake, StateName::Checking);
        t.queue_pos = Some(1);
        t.content = crate::api::ContentHint::Video;
        t.info_hash_v2 = Some("ff".into());
        t.found_part = Some(crate::api::FoundFiles::default());
        let mut names: Vec<&str> = all(&now_with(Some(t.clone()), Kind::Intake)).iter().map(|i| i.1).collect();
        t.state = StateName::Downloading;
        names.extend(all(&now_with(Some(t.clone()), Kind::Intake)).iter().map(|i| i.1));
        let mut acts = Vec::new();
        for state in [StateName::Checking, StateName::Downloading, StateName::Paused] {
            t.state = state;
            acts.extend(crate::views::palette::selection_commands(&t, true).into_iter().map(|c| c.4));
        }
        assert!(acts.len() > 60, "{}", acts.len());
        for a in acts {
            let name = match a {
                R::AddPeers => AddPeersTo.name(),
                R::Pause => PauseSelected.name(),
                R::Resume => StartSelected.name(),
                R::Remove => RemoveSelected.name(),
                R::Announce => Reannounce.name(),
                R::Check => Recheck.name(),
                R::CheckFirst => CheckFirst.name(),
                R::CopyComment => CopyComment.name(),
                R::CopyHash => CopyHash.name(),
                R::CopyHashV2 => CopyHashV2.name(),
                R::CopyMagnet => CopyMagnet.name(),
                R::CopyName => CopyName.name(),
                R::CopyPath => CopyContentPath.name(),
                R::DownloadRest => DownloadRest.name(),
                R::Edit => EditTorrents.name(),
                R::Force => ForceStart.name(),
                R::MarkComplete => MarkComplete.name(),
                R::MoveFiles => SetLocation.name(),
                R::OpenFolder => OpenFolder.name(),
                R::Play => PlayTorrent.name(),
                R::QueueBottom => QueueBottom.name(),
                R::QueueTop => QueueTop.name(),
                R::Rename => RenameTorrent.name(),
                R::ReplaceTrackers => ReplaceTrackerAddress.name(),
                R::SaveTorrent => SaveTorrentFile.name(),
                R::SearchDht => SearchDht.name(),
                R::SuperSeed => SuperSeed.name(),
                R::UseFolder => UseFolder.name(),
                // A tab of the pane under the table.
                R::Options => continue,
                a => panic!("{a:?} is in the palette and has no line in the menu bar"),
            };
            assert!(names.contains(&name), "{name} is not in the menu bar");
        }
    }

    /// One line adds a torrent, a link or several: three opened the same page.
    #[test]
    fn one_line_of_the_file_menu_adds() {
        let _g = TEST_LOCK.lock();
        for (lang, add) in [(Lang::En, "Add "), (Lang::Ru, "Добавить ")] {
            set_lang(lang);
            let file = items(&lines(Menu::File, &now_with(None, Kind::Intake)));
            let adds: Vec<_> = file.iter().filter(|i| i.0.starts_with(add)).map(|i| i.1).collect();
            assert_eq!(adds, [AddTorrent.name()]);
        }
        set_lang(Lang::En);
    }

    /// «Вид» has the whole look of the table, ticked as it is; Tablo's window (a Mac's bar) has none
    /// of it.
    #[test]
    fn the_view_menu_arranges_the_table() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let mut n = now_with(None, Kind::Intake);
        let view = items(&lines(Menu::View, &n));
        let of = |label: &str| view.iter().find(|i| i.0 == label).unwrap_or_else(|| panic!("no «{label}»"));
        assert_eq!(of("Обычно").3, Some(true));
        assert_eq!(of("Плотно").3, Some(false));
        assert_eq!(of("Размер").3, Some(true), "a column that shows");
        assert_eq!(of("Папка").3, Some(false), "one that waits");
        assert!(of("Сбросить фильтры").2, "nothing to reset");
        n.table.as_mut().unwrap().filtered = true;
        n.table.as_mut().unwrap().density = crate::appearance::Density::Compact;
        let view = items(&lines(Menu::View, &n));
        assert!(view.iter().any(|i| i.0 == "Сбросить фильтры" && !i.2));
        assert!(view.iter().any(|i| i.0 == "Плотно" && i.3 == Some(true)));
        n.table = None;
        let view = items(&lines(Menu::View, &n));
        assert!(!view.iter().any(|i| i.1 == Arrange::name_for_type() || i.1 == ResetFilters.name()));
        set_lang(Lang::En);
    }

    #[test]
    fn torrent_items_wait_for_a_torrent_and_follow_it() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let none = now_with(None, Kind::Air);
        for (label, _, disabled, _) in items(&lines(Menu::Torrent, &none)) {
            assert!(disabled, "{label} works without a torrent");
        }
        let mut air = torrent("a", Kind::Air, StateName::Seeding);
        air.super_seeding = true;
        let n = now_with(Some(air), Kind::Air);
        let got = items(&lines(Menu::Torrent, &n));
        assert!(got.iter().any(|i| i.0 == "Use existing folder…" && !i.2));
        assert!(got.iter().any(|i| i.0 == "Move files…" && i.2), "Air's files stay");
        assert!(got.iter().any(|i| i.0 == "Stop super seeding" && !i.2));
        assert!(
            got.iter().any(|i| i.0 == "Play in your player" && i.2),
            "nothing to play in a torrent of other files"
        );
        assert!(
            got.iter().any(|i| i.0 == "Info hash v2" && i.2),
            "a v1 torrent has no v2 hash"
        );
        // Air has no queue.
        for i in items(&lines(Menu::Edit, &n)) {
            if i.1 == QueueTop.name() || i.1 == QueueUpSelected.name() {
                assert!(i.2);
            }
        }
    }

    #[test]
    fn merged_the_networks_of_the_view_menu_follow_the_sidebar() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let checked = |n: &Now| -> Vec<&'static str> {
            items(&lines(Menu::View, n))
                .into_iter()
                .filter(|i| i.3 == Some(true))
                .map(|i| i.1)
                .collect()
        };
        // Split: the open network.
        let mut n = now_with(None, Kind::Intake);
        assert!(checked(&n).contains(&ShowIntake.name()));
        assert!(!items(&lines(Menu::View, &n)).iter().any(|i| i.1 == ShowBothNets.name()));
        // Merged, both shown: «Both networks» alone, whatever network is open.
        n.net = Some(None);
        let c = checked(&n);
        assert!(c.contains(&ShowBothNets.name()));
        assert!(!c.contains(&ShowIntake.name()) && !c.contains(&ShowAir.name()));
        // Merged, Air picked in the sidebar.
        n.net = Some(Some(Kind::Air));
        let c = checked(&n);
        assert!(c.contains(&ShowAir.name()) && !c.contains(&ShowBothNets.name()));
        // A pane that does not show is not ticked.
        n.pane_shown = false;
        assert!(!checked(&n).contains(&TogglePane.name()));
    }

    /// Nothing of the VPN in the menus until it is turned on, but the way to it.
    #[test]
    fn without_the_vpn_the_menus_do_not_speak_of_networks() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let mut n = now_with(None, Kind::Intake);
        n.net = Some(None);
        n.air = false;
        for (label, action, _, _) in all(&n) {
            assert!(!label.contains("Эфир") && !label.contains("сеть"), "{label}");
            assert_ne!(action, ShowAir.name());
        }
        assert!(all(&n).iter().any(|i| i.1 == AirSettings.name()));
        n.air = true;
        assert!(all(&n).iter().any(|i| i.1 == ShowHealth.name()));
        set_lang(Lang::En);
    }

    #[test]
    fn edit_items_wait_for_something_to_change() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let t = torrent("x", Kind::Intake, StateName::Downloading);
        let mut n = now_with(Some(t), Kind::Intake);
        n.can_start = false;
        n.can_down = false;
        let edit = items(&lines(Menu::Edit, &n));
        let off = |a: &str| edit.iter().any(|i| i.1 == a && i.2);
        assert!(off(StartSelected.name()), "nothing to start");
        assert!(off(QueueDownSelected.name()), "the queue's last can't go down");
        assert!(!off(PauseSelected.name()));
    }

    #[test]
    fn the_after_done_choice_is_checked() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let n = now_with(None, Kind::Intake);
        let tools = items(&lines(Menu::Tools, &n));
        let checked: Vec<&str> = tools
            .iter()
            .filter(|i| i.3 == Some(true))
            .map(|i| i.1)
            .collect();
        assert!(checked.contains(&AfterDoneSleep.name()));
        assert!(!checked.contains(&AfterDoneShutdown.name()));
        set_lang(Lang::En);
    }

    /// Issue #20: Tools → When downloads finish has «Выйти из BoltTorrent», ticked when chosen.
    #[test]
    fn when_done_quit_is_in_classic_tools_menu() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let mut n = now_with(None, Kind::Intake);
        n.after = AfterDone::Quit;
        let tools = items(&lines(Menu::Tools, &n));
        let quit = tools.iter().find(|i| i.1 == AfterDoneQuit.name());
        let quit = quit.expect("the quit choice is in the menu");
        assert_eq!(quit.0, "Выйти из BoltTorrent");
        assert_eq!(quit.3, Some(true));
        // one choice at a time
        let choices = [AfterDoneNothing.name(), AfterDoneSleep.name(), AfterDoneShutdown.name()];
        let others: Vec<_> = tools.iter().filter(|i| choices.contains(&i.1)).collect();
        assert_eq!(others.len(), 3);
        assert!(others.iter().all(|i| i.3 == Some(false)));
        set_lang(Lang::En);
    }
}
