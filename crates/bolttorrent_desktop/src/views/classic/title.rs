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
    menu::{PopupMenu, PopupMenuItem},
};
use gpui_kit::{
    Action, Anchor, AnyElement, Context, Div, Focusable as _, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div, point,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{AfterDone, Kind, SpeedMode, Torrent},
    app::{
        AddTorrent, CycleTheme, FindTorrent, OpenCreate, OpenLog, OpenPalette, OpenRemote,
        OpenRss, OpenSearch, OpenSettings, ShowAir, ShowIntake, ShowStats, ToggleMini, ToggleQuiet,
    },
    brand,
    i18n::L,
    prefs::Look,
    theme::{self, Palette, glyph},
    views::list::{
        actions::{
            self as row_actions, AddFromClipboard, AddLinks, AddPeersTo, AfterDoneNothing,
            AfterDoneQuit, AfterDoneShutdown, AfterDoneSleep, CopyComment, CopyContentPath,
            CopyHash, CopyHashV2, CopyMagnet,
            CopyName, EditTorrents, ForceStart, LockWindow, OpenFolder, OpenQueueSettings,
            OpenSpeedSettings, PauseAll, PlayTorrent, QueueBottom, QueueTop, Reannounce, Recheck,
            ResumeAll, SaveTorrentFile, LookForUpdates, SetLocation, ShowEvents, ShowHealth, SuperSeed, ToggleSession,
            OpenSearchPlugins, ReplaceTrackerAddress, UseFolder,
        },
        menu::{can_force, can_order, can_super_seed, force_label, playable, super_seed_label},
    },
};

#[cfg(target_os = "macos")]
pub mod mac;

use super::{
    About, AirSettings, ClassicView, InvertSelection, LookClassic, LookTablo, PauseSelected,
    QueueDownSelected, QueueUpSelected, Quit, RemoveSelected, SelectAll, ShowBothNets, ShowKeys,
    StartSelected, TogglePane, ToggleSide,
};


/// Windows' minimize, maximize and close, through GPUI's window control areas (snap layouts
/// included), as Tablo's title bar draws them. A Mac draws its own (`crate::chrome`).
pub fn caption_buttons(p: &Palette, maximized: bool) -> Div {
    if crate::chrome::captions() == 0. {
        return div();
    }
    let cap = |id: &'static str, g: char, area: WindowControlArea, close: bool| {
        let (hover_bg, hover_fg): (Hsla, Hsla) = if close {
            (gpui_kit::rgb(0xc42b1c).into(), gpui_kit::white())
        } else {
            (p.raise_2, p.text)
        };
        div()
            .id(id)
            .w(px(theme::size::CAPTION_BUTTON))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(p.text_2)
            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            .window_control_area(area)
            .child(theme::caption_icon(g, 10.))
    };
    div()
        .flex()
        .flex_shrink_0()
        .h_full()
        .child(cap(
            "cl-cap-min",
            glyph::MINIMIZE,
            WindowControlArea::Min,
            false,
        ))
        .child(cap(
            "cl-cap-max",
            if maximized {
                glyph::RESTORE
            } else {
                glyph::MAXIMIZE
            },
            WindowControlArea::Max,
            false,
        ))
        .child(cap(
            "cl-cap-close",
            glyph::CLOSE,
            WindowControlArea::Close,
            true,
        ))
}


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
            can_up,
            can_down,
            can_queue: targets
                .iter()
                .any(|t| can_order(t) && t.queue_pos.is_some()),
            net: m.merged().then_some(self.net),
            cursor,
            after: m.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done),
            session_paused: crate::views::session_ctl::session_paused(m),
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

fn lines(which: Menu, n: &Now) -> Vec<Line> {
    let any = n.has_target;
    let t = n.cursor.as_ref();
    match which {
        Menu::File => {
            let mut v = vec![
            item(L("Add torrent…", "Добавить торрент…"), "plus", AddTorrent),
            item(
                L("Add magnet link…", "Добавить магнет-ссылку…"),
                "link",
                AddFromClipboard,
            ),
            item(L("Add links…", "Добавить ссылки…"), "list-plus", AddLinks),
            item(
                L("Create torrent…", "Создать торрент…"),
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
                L("Search torrents…", "Поиск торрентов…"),
                "telescope",
                OpenSearch,
            ),
            item(
                L("Search plugins…", "Поисковые плагины…"),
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
            ];
            // A page is closed as any other: the server goes on without it. It shows no other
            // server either: the last three go.
            if cfg!(target_family = "wasm") {
                v.truncate(v.len() - 3);
            }
            v
        }
        Menu::Edit => vec![
            item_if(L("Start", "Старт"), "play", StartSelected, n.can_start),
            item_if(L("Pause", "Пауза"), "pause", PauseSelected, n.can_pause),
            item_if(
                t.map_or(L("Force start", "Запустить вне очереди"), force_label),
                "fast-forward",
                ForceStart,
                any && t.is_none_or(can_force),
            ),
            item_if(L("Remove…", "Удалить…"), "trash", RemoveSelected, n.can_remove),
            Line::Sep,
            item(L("Start all", "Запустить все"), "circle-play", ResumeAll),
            item(L("Pause all", "Пауза для всех"), "hand", PauseAll),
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
                item(L("Statistics", "Статистика"), "chart-column", ShowStats),
                item(L("Event journal", "Журнал событий"), "history", ShowEvents),
                item(L("App log", "Журнал программы"), "scroll-text", OpenLog),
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
            check(L("Quiet upload", "Тихая отдача"), n.quiet, ToggleQuiet),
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
            // A page has one window.
            if cfg!(target_family = "wasm") {
                v.remove(1);
            }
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
            item(L("App log", "Журнал программы"), "scroll-text", OpenLog),
            Line::Sep,
            item(
                L("Check for updates…", "Проверить обновления…"),
                "package",
                LookForUpdates,
            ),
            item(L("About BoltTorrent", "О BoltTorrent"), "badge-info", About),
        ],
    }
}

/// Draws the lines into a gpui-component menu.
fn build(
    mut menu: PopupMenu,
    lines: Vec<Line>,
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
                action,
                disabled,
                check: Some(on),
                ..
            } if !slots => menu.menu_with_check_and_disabled(label, on, action, disabled),
            Line::Item {
                label,
                icon,
                action,
                disabled,
                check,
            } if slots => menu.item(
                PopupMenuItem::new(label)
                    .icon(theme::menu_icon(icon, check == Some(true)))
                    .checked(check == Some(true))
                    .disabled(disabled)
                    .action(action),
            ),
            Line::Item {
                label,
                action,
                disabled,
                ..
            } => menu.menu_with_disabled(label, action, disabled),
            Line::Sub {
                label,
                icon: i,
                lines,
            } => menu.submenu_with_icon(
                Some(theme::menu_icon(Some(i), false)),
                label,
                window,
                cx,
                move |m, w, cx| build(m.min_w(px(220.)), lines.clone(), w, cx),
            ),
        };
    }
    menu
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Menu {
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
        match self {
            Menu::File => L("File", "Файл"),
            Menu::Edit => L("Edit", "Правка"),
            Menu::Torrent => L("Torrent", "Раздача"),
            Menu::View => L("View", "Вид"),
            Menu::Tools => L("Tools", "Инструменты"),
            Menu::Help => L("Help", "Справка"),
        }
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
    fn open_bar(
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
                menu.action_context(ctx)
                    .min_w(px(if which == Menu::Help { 230. } else { 260. }));
            build(menu, lines(which, &n), window, cx)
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
            if let Some(b) = self.bar.as_mut()
                && b.close()
            {
                self.bar = None;
            }
            window.focus(&self.table_focus, cx);
            cx.notify();
            return;
        }
        self.open_bar(which, false, window, cx);
    }

    /// ← and → in an open menu: the neighbour opens in its place.
    pub(super) fn step_bar(&mut self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.bar_open() else { return };
        let n = Menu::ALL.len();
        let i = open as usize;
        let j = if next { (i + 1) % n } else { (i + n - 1) % n };
        self.open_bar(Menu::ALL[j], true, window, cx);
    }

    fn menu_button(&self, which: Menu, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let style = ButtonCustomVariant::new(cx)
            .foreground(p.text_2)
            .hover_foreground(p.text)
            .hover(p.raise_2)
            .active(p.raise_3);
        let id = which as usize;
        let open = self.bar_open() == Some(which);
        div()
            .id(("cl-menu-wrap", id))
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

    pub(super) fn render_title(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::colors(cx);
        let demo = self.model.read(cx).is_demo();
        let mut menus = div().flex().items_center().gap(px(2.)).ml(px(10.));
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
                    .children(demo_badge),
            )
            .child(caption_buttons(&p, window.is_maximized()))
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
            can_up: queue,
            can_down: queue,
            can_queue: queue,
            net: None,
            cursor,
            after: AfterDone::Sleep,
            session_paused: false,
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
            AddFromClipboard.name(),
            AddLinks.name(),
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
