//! The menus of a Mac, at the top of the screen, in both looks: the menus of Classic's own bar
//! (`super::lines`) laid out as macOS has them, with the app's menu first, the text commands in
//! Edit and a Window menu. GPUI builds the bar; which items are ticked, greyed or named another
//! way is then set on the system's items, so an open menu is never taken away from under the
//! pointer.
//!
//! The actions go to the window in front, as the keys do. What it does not take (the main window
//! is closed, or the mini window is in front) comes to `install`'s listeners: the main window
//! comes up and takes it.

use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

use async_channel::Sender;
use gpui_kit::component::input;
use gpui_kit::{
    Action, App, AsyncApp, Context, Div, Entity, InteractiveElement as _, MenuItem, OsAction,
    Stateful, actions,
};
use objc2::{MainThreadMarker, rc::Retained, runtime::Sel, sel};
use objc2_app_kit::{
    NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuItem,
};
use objc2_foundation::NSString;

use super::super::{
    About, AirSettings, CheckFirst, DownloadRest, InvertSelection, LookClassic, LookTablo,
    MarkComplete, PauseSelected, QueueDownSelected, QueueUpSelected, Quit, RemoveSelected,
    ResetFilters, SearchDht, SelectAll, ShowBothNets, StartSelected, ClassicView,
    SwapPaneDock, TogglePane, ToggleSide, about, arrange::Arrange, queue_room,
};
use super::{Line, Menu, Now, item, lines};
use crate::{
    api::{AfterDone, SpeedMode},
    app::{
        AddTorrent, BringBack, CycleTheme, FindTorrent, OpenCreate, OpenLog, OpenPalette, OpenRemote,
        OpenRss, OpenSearch, OpenSettings, ShowAir, ShowIntake, ShowKeys, ShowStats, ToggleHero,
        ToggleMini, ToggleQuiet,
    },
    i18n::{L, Lang, lang},
    keys,
    model::AppModel,
    prefs::Look,
    sys,
    tray::WindowAction,
    views::{
        list::{ListView, actions::*, menu::RowAct, sort::{pauses, starts}},
        mini,
    },
};

actions!(
    bolttorrent_mac,
    [
        /// Window → BoltTorrent (⌘0)
        ShowMain,
        /// File → Close window (⌘W)
        CloseWindow,
        /// Window → Minimize (⌘M), Zoom
        MinimizeWindow,
        ZoomWindow,
        /// BoltTorrent → Hide (⌘H), Hide others (⌥⌘H), Show all
        HideApp,
        HideOthers,
        ShowAll,
        /// Help → BoltTorrent on GitHub
        ProjectPage,
    ]
);

const PROJECT: &str = "https://github.com/Piwqust/BoltTorrent";

/// The listeners and keys of the bar, once; `tx` takes what the menu bar's icon asks for too
/// (none in the demo).
pub fn install(cx: &mut App, tx: Option<Sender<WindowAction>>) {
    cx.bind_keys([
        keys::bind("cmd-q", Quit, None),
        keys::bind("cmd-w", CloseWindow, None),
        keys::bind("cmd-m", MinimizeWindow, None),
        keys::bind("cmd-0", ShowMain, None),
        keys::bind("cmd-h", HideApp, None),
        keys::bind("cmd-alt-h", HideOthers, None),
    ]);
    cx.on_action(move |_: &Quit, cx| match &tx {
        // Asks first when "Ask before quitting" says so, in the main window.
        Some(tx) => {
            let _ = tx.try_send(WindowAction::Quit);
        }
        None => cx.quit(),
    });
    cx.on_action(|_: &ShowMain, cx| cx.defer(mini::show_main));
    cx.on_action(|_: &CloseWindow, cx| {
        // Outside the update: AppKit asks the window at once whether it may close.
        cx.spawn(async |_: &mut AsyncApp| sys::close_key_window()).detach();
    });
    cx.on_action(|_: &MinimizeWindow, cx| {
        if let Some(w) = cx.active_window() {
            let _ = w.update(cx, |_, window, _| window.minimize_window());
        }
    });
    cx.on_action(|_: &ZoomWindow, cx| {
        if let Some(w) = cx.active_window() {
            let _ = w.update(cx, |_, window, _| window.zoom_window());
        }
    });
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &ProjectPage, cx| cx.open_url(PROJECT));
    forward_all(cx);
}

/// Every action of the menus that the main window takes.
macro_rules! for_the_main_window {
    ($do:ident) => {
        $do!(
            AddTorrent, AddFromClipboard, AddLinks, OpenCreate, SaveTorrentFile, OpenRss,
            OpenSearch, OpenSearchPlugins, OpenRemote, FindTorrent, StartSelected, PauseSelected,
            ForceStart,
            RemoveSelected, ResumeAll, PauseAll, ToggleSession, QueueUpSelected,
            QueueDownSelected, QueueTop, QueueBottom, SelectAll, InvertSelection, Recheck,
            Reannounce, EditTorrents, SetLocation, UseFolder, SuperSeed, AddPeersTo, OpenFolder,
            ReplaceTrackerAddress, PlayTorrent, CopyName, CopyHash, CopyHashV2, CopyMagnet, CopyComment,
            CopyContentPath, ShowBothNets, ShowIntake, ShowAir, TogglePane, ToggleSide,
            SwapPaneDock, ResetFilters, RenameTorrent, DownloadRest, MarkComplete, CheckFirst,
            SearchDht,
            AirSettings,
            ToggleHero, ShowStats, ShowEvents, OpenLog, CycleTheme, LookTablo, LookClassic,
            OpenPalette, ToggleQuiet, LockWindow, ShowHealth, AfterDoneNothing, AfterDoneSleep,
            AfterDoneShutdown, AfterDoneQuit, OpenSpeedSettings, OpenQueueSettings, OpenSettings,
            ShowKeys,
            BringBack, LookForUpdates, ShowNews, About
        )
    };
}

fn forward_all(cx: &mut App) {
    macro_rules! listen {
        ($($action:ty),* $(,)?) => {$(
            cx.on_action(|a: &$action, cx| forward(a.boxed_clone(), cx));
        )*};
    }
    for_the_main_window!(listen);
    // One action for every line of the table's arrangement, each with what it changes.
    cx.on_action(|a: &Arrange, cx| forward(a.boxed_clone(), cx));
}

/// The main window comes up and takes the action the window in front did not.
fn forward(action: Box<dyn Action>, cx: &mut App) {
    thread_local! {
        static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    // Back again: the main window does not take it either (it is locked, or still opening).
    let now = Instant::now();
    if LAST.replace(Some(now)).is_some_and(|t| now - t < Duration::from_millis(300)) {
        LAST.set(None);
        return;
    }
    mini::show_main(cx);
    let Some(main) = mini::main_window(cx) else { return };
    cx.spawn(async move |cx: &mut AsyncApp| {
        let _ = main.update(cx, |_, window, cx| window.dispatch_action(action, cx));
    })
    .detach();
}

/// The window's own side of the bar. Classic takes these commands at its root; here they are
/// for Tablo, and for Classic while the focus is outside it.
pub fn wire<V: 'static>(
    el: Stateful<Div>,
    model: &Entity<AppModel>,
    list: &Entity<ListView>,
    classic: &Entity<ClassicView>,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    macro_rules! on {
        ($el:expr, $($action:ty => $f:expr),* $(,)?) => {{
            let mut el = $el;
            $({
                let (m, list, classic) = (model.clone(), list.clone(), classic.clone());
                el = el.on_action(cx.listener(move |_, a: &$action, window, cx| {
                    if m.read(cx).modal_open() {
                        return;
                    }
                    if m.read(cx).look() == Look::Classic {
                        let focus = classic.read(cx).focus.clone();
                        if !focus.contains_focused(window, cx) {
                            window.focus(&focus, cx);
                            window.dispatch_action(a.boxed_clone(), cx);
                        }
                        return;
                    }
                    #[allow(clippy::redundant_closure_call)]
                    ($f)(&m, &list, cx);
                }));
            })*
            el
        }};
    }
    type M = Entity<AppModel>;
    type T = Entity<ListView>;
    fn pause<V: 'static>(m: &M, paused: bool, cx: &mut Context<V>) {
        let targets = targets(m.read(cx), None).into_iter().filter(|t| if paused { pauses(t) } else { starts(t) });
        let hashes = targets.map(|t| t.info_hash.clone()).collect();
        set_paused(m, hashes, paused, cx);
    }
    fn in_list(m: &M, list: &T, cx: &mut App, f: impl FnOnce(&mut ListView, &mut Context<ListView>)) {
        if !m.read(cx).stats_open {
            list.update(cx, f);
        }
    }
    on!(el,
        StartSelected => |m: &M, _: &T, cx: &mut Context<V>| pause(m, false, cx),
        PauseSelected => |m: &M, _: &T, cx: &mut Context<V>| pause(m, true, cx),
        RemoveSelected => |m: &M, l: &T, cx: &mut Context<V>| in_list(m, l, cx, |l, cx| l.remove_rows(cx)),
        SelectAll => |m: &M, l: &T, cx: &mut Context<V>| in_list(m, l, cx, |l, cx| l.pick_all(cx)),
        InvertSelection => |m: &M, l: &T, cx: &mut Context<V>| in_list(m, l, cx, |l, cx| l.invert_picked(cx)),
        QueueUpSelected => |m: &M, l: &T, cx: &mut Context<V>| in_list(m, l, cx, |l, cx| l.queue_step(true, cx)),
        QueueDownSelected => |m: &M, l: &T, cx: &mut Context<V>| in_list(m, l, cx, |l, cx| l.queue_step(false, cx)),
        TogglePane => |_: &M, _: &T, _: &mut Context<V>| (),
        ToggleSide => |_: &M, _: &T, _: &mut Context<V>| (),
        SwapPaneDock => |_: &M, _: &T, _: &mut Context<V>| (),
        ResetFilters => |_: &M, _: &T, _: &mut Context<V>| (),
        Arrange => |_: &M, _: &T, _: &mut Context<V>| (),
        DownloadRest => |m: &M, _: &T, cx: &mut Context<V>| run(m, RowAct::DownloadRest, None, cx),
        MarkComplete => |m: &M, _: &T, cx: &mut Context<V>| run(m, RowAct::MarkComplete, None, cx),
        CheckFirst => |m: &M, _: &T, cx: &mut Context<V>| run(m, RowAct::CheckFirst, None, cx),
        SearchDht => |m: &M, _: &T, cx: &mut Context<V>| run(m, RowAct::SearchDht, None, cx),
        AirSettings => |m: &M, _: &T, cx: &mut Context<V>| m.update(cx, |m, cx| {
            m.open_air_setting(cx)
        }),
        ShowBothNets => |_: &M, _: &T, _: &mut Context<V>| (),
        LookTablo => |_: &M, _: &T, _: &mut Context<V>| (),
        LookClassic => |m: &M, _: &T, cx: &mut Context<V>| m.update(cx, |m, cx| m.set_look(Look::Classic, cx)),
        About => |m: &M, _: &T, cx: &mut Context<V>| m.update(cx, about),
        ShowKeys => |m: &M, _: &T, cx: &mut Context<V>| m.update(cx, |m, cx| m.open_keys(true, cx)),
    )
}

/// What the menus show in Tablo, which has no table of Classic's to ask.
pub fn now_in_tablo(m: &AppModel, cx: &gpui_kit::App) -> Now {
    let targets = targets(m, None);
    let sel = m.selected.get(m.mode).clone();
    let cursor = targets
        .iter()
        .find(|t| Some(&t.info_hash) == sel.as_ref())
        .or(targets.first())
        .cloned();
    let (can_up, can_down) = queue_room(m, cursor.as_ref());
    Now {
        mode: m.mode,
        air: m.air_on(),
        side: false,
        look: m.look(),
        quiet: (m.snap.as_deref()).is_some_and(|s| s.settings.speed_mode == SpeedMode::Quiet),
        pane_shown: false,
        has_target: !targets.is_empty(),
        can_start: targets.iter().any(starts),
        can_pause: targets.iter().any(pauses),
        can_remove: !targets.is_empty(),
        gone: m.last_gone(cx).is_some(),
        can_up,
        can_down,
        can_queue: targets.iter().any(|t| {
            crate::views::list::menu::can_order(t) && t.queue_pos.is_some()
        }),
        net: None,
        cursor,
        after: m.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done),
        session_paused: crate::views::session_ctl::session_paused(m),
        table: None,
        update: m.update_say(),
    }
}

// ---- the bar ------------------------------------------------------------------------------------

/// A menu of the bar, from Classic's lines.
fn bar(n: &Now) -> Vec<(&'static str, Vec<Line>)> {
    let act = |label: &str, a: Box<dyn Action>| Line::Item {
        label: label.to_owned(),
        icon: None,
        action: a,
        disabled: false,
        check: None,
    };
    macro_rules! act {
        ($label:expr, $action:expr) => {
            act($label, Box::new($action))
        };
    }
    // Classic's menu without the lines that stand elsewhere on a Mac.
    let without = |menu: Menu, drop: &[&str]| -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        for l in lines(menu, n) {
            match &l {
                Line::Item { action, .. } if drop.contains(&action.name()) => {}
                // No line at the top, and no two in a row.
                Line::Sep if matches!(out.last(), None | Some(Line::Sep)) => {}
                _ => out.push(l),
            }
        }
        while matches!(out.last(), Some(Line::Sep)) {
            out.pop();
        }
        out
    };
    let name = |a: &dyn Action| a.name();

    let app = vec![
        act!(L("About BoltTorrent", "О BoltTorrent"), About),
        act!(&n.update.menu(), LookForUpdates),
        Line::Sep,
        act!(L("Settings…", "Настройки…"), OpenSettings),
        Line::Sep,
        act!(L("Hide BoltTorrent", "Скрыть BoltTorrent"), HideApp),
        act!(L("Hide others", "Скрыть остальные"), HideOthers),
        act!(L("Show all", "Показать все"), ShowAll),
        Line::Sep,
        act!(L("Quit BoltTorrent", "Завершить BoltTorrent"), Quit),
    ];

    let mut file = without(Menu::File, &[name(&Quit)]);
    file.extend([Line::Sep, act!(L("Close window", "Закрыть окно"), CloseWindow)]);

    let edit = vec![
        act!(L("Undo", "Отменить"), input::Undo),
        act!(L("Redo", "Повторить"), input::Redo),
        Line::Sep,
        act!(L("Cut", "Вырезать"), input::Cut),
        act!(L("Copy", "Скопировать"), input::Copy),
        act!(L("Paste", "Вставить"), input::Paste),
        act!(L("Select all the text", "Выделить весь текст"), input::SelectAll),
        Line::Sep,
        item(L("Find…", "Найти…"), "search", FindTorrent),
    ];

    // The commands on torrents stand in one menu: there Edit is for text.
    let mut torrent = without(Menu::Edit, &[name(&FindTorrent)]);
    torrent.push(Line::Sep);
    torrent.extend(without(Menu::Torrent, &[]));

    let in_tablo = n.look == Look::Tablo;
    let mut view = without(
        Menu::View,
        if in_tablo {
            &["bolttorrent_classic::TogglePane", "bolttorrent_classic::ToggleSide"]
        } else {
            &[]
        },
    );
    if in_tablo {
        view.extend([
            Line::Sep,
            act!(L("Fold or unfold the tiles", "Свернуть или развернуть плитки"), ToggleHero),
        ]);
    }
    // «Full screen» under them is macOS' own: it adds it to this menu by itself.

    let tools = without(Menu::Tools, &[name(&OpenSettings), name(&ToggleMini)]);

    let window = vec![
        act!(L("Minimize", "Свернуть"), MinimizeWindow),
        act!(L("Zoom", "Изменить масштаб"), ZoomWindow),
        Line::Sep,
        act!("BoltTorrent", ShowMain),
        item(L("Mini window", "Мини-окно"), "picture-in-picture-2", ToggleMini),
    ];

    let mut help = without(Menu::Help, &[name(&LookForUpdates), name(&About)]);
    help.extend([
        Line::Sep,
        act!(L("BoltTorrent on GitHub", "BoltTorrent на GitHub"), ProjectPage),
    ]);

    vec![
        ("BoltTorrent", app),
        (Menu::File.label(), file),
        (Menu::Edit.label(), edit),
        (Menu::Torrent.label(), torrent),
        (Menu::View.label(), view),
        (Menu::Tools.label(), tools),
        (L("Window", "Окно"), window),
        (Menu::Help.label(), help),
    ]
}

/// An item as it is to show.
#[derive(Clone, PartialEq, Debug)]
struct Shown {
    action: &'static str,
    label: String,
    on: bool,
    tick: bool,
}

/// The items of the bar in their order, submenus' included.
fn flat(lines: &[Line], out: &mut Vec<Shown>) {
    for l in lines {
        match l {
            Line::Sep => {}
            Line::Item {
                label,
                action,
                disabled,
                check,
                ..
            } => out.push(Shown {
                action: action.name(),
                label: label.clone(),
                on: !disabled,
                tick: *check == Some(true),
            }),
            Line::Sub { lines, .. } => flat(lines, out),
        }
    }
}

fn to_gpui(lines: Vec<Line>) -> Vec<MenuItem> {
    lines
        .into_iter()
        .map(|l| match l {
            Line::Sep => MenuItem::Separator,
            Line::Item { label, action, .. } => {
                // The system's own panels (Save as…) take these from the bar.
                let os_action = match action.name() {
                    n if n == input::Cut.name() => Some(OsAction::Cut),
                    n if n == input::Copy.name() => Some(OsAction::Copy),
                    n if n == input::Paste.name() => Some(OsAction::Paste),
                    n if n == input::SelectAll.name() => Some(OsAction::SelectAll),
                    _ => None,
                };
                MenuItem::Action {
                    name: label.into(),
                    action,
                    os_action,
                    checked: false,
                    disabled: false,
                }
            }
            Line::Sub { label, lines, .. } => {
                MenuItem::Submenu(gpui_kit::Menu::new(label).items(to_gpui(lines)))
            }
        })
        .collect()
}

struct Built {
    lang: Lang,
    shown: Vec<Shown>,
    /// The system's items of `shown`, and the selector each works by.
    items: Vec<(Retained<NSMenuItem>, Option<Sel>)>,
}

thread_local! {
    static BUILT: RefCell<Option<Built>> = const { RefCell::new(None) };
}

/// Brings the menu bar in line with the window.
pub fn sync(now: &Now, cx: &App) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    // Not while a menu is open: the next change comes within a second.
    if sys::tracking() {
        return;
    }
    let menus = bar(now);
    let mut want = Vec::new();
    for (_, lines) in &menus {
        flat(lines, &mut want);
    }
    BUILT.with_borrow_mut(|built| {
        let same = built.as_ref().is_some_and(|b| {
            b.lang == lang()
                && b.shown.len() == want.len()
                && b.shown.iter().zip(&want).all(|(a, b)| a.action == b.action)
        });
        if !same {
            let titles: Vec<&str> = menus.iter().map(|(t, _)| *t).collect();
            let (window, help) = (titles[titles.len() - 2], titles[titles.len() - 1]);
            cx.set_menus(
                menus
                    .into_iter()
                    .map(|(title, lines)| gpui_kit::Menu::new(title).items(to_gpui(lines))),
            );
            let app = NSApplication::sharedApplication(mtm);
            let Some(bar) = app.mainMenu() else { return };
            let menu = |title: &str| {
                bar.itemWithTitle(&NSString::from_str(title)).and_then(|i| i.submenu())
            };
            app.setWindowsMenu(menu(window).as_deref());
            app.setHelpMenu(menu(help).as_deref());
            let mut items = Vec::new();
            collect(&bar, &mut items);
            if items.len() != want.len() {
                tracing::warn!("The menu bar has {} items, not {}", items.len(), want.len());
                items.clear();
            }
            *built = Some(Built {
                lang: lang(),
                shown: want
                    .iter()
                    .map(|w| Shown {
                        on: true,
                        tick: false,
                        ..w.clone()
                    })
                    .collect(),
                items,
            });
        }
        let Some(b) = built.as_mut() else { return };
        for (((item, selector), was), want) in b.items.iter().zip(&mut b.shown).zip(&want) {
            if was.label != want.label {
                item.setTitle(&NSString::from_str(&want.label));
            }
            if was.tick != want.tick {
                item.setState(if want.tick {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
            }
            if was.on != want.on {
                // An item with nothing to do is greyed by AppKit itself.
                // SAFETY: the item's own selector, as GPUI set it.
                unsafe { item.setAction(selector.filter(|_| want.on)) };
            }
            *was = want.clone();
        }
    });
}

/// The items GPUI made, in their order; those macOS adds by itself work by other selectors.
fn collect(menu: &NSMenu, out: &mut Vec<(Retained<NSMenuItem>, Option<Sel>)>) {
    for item in menu.itemArray().to_vec() {
        if let Some(sub) = item.submenu() {
            collect(&sub, out);
            continue;
        }
        let ours = [
            sel!(handleGPUIMenuItem:),
            sel!(cut:),
            sel!(copy:),
            sel!(paste:),
            sel!(selectAll:),
        ];
        let action = item.action();
        if action.is_some_and(|a| ours.contains(&a)) {
            out.push((item, action));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{TEST_LOCK, set_lang},
        views::classic::arrange::Table,
    };

    fn now(look: Look) -> Now {
        Now {
            mode: crate::api::Kind::Intake,
            air: true,
            side: true,
            look,
            quiet: false,
            pane_shown: true,
            has_target: false,
            can_start: false,
            can_pause: false,
            can_remove: false,
            gone: false,
            can_up: false,
            can_down: false,
            can_queue: false,
            net: None,
            cursor: None,
            after: AfterDone::Nothing,
            session_paused: false,
            table: (look == Look::Classic).then(|| Table {
                l: Default::default(),
                density: Default::default(),
                filtered: false,
            }),
            update: Default::default(),
        }
    }

    fn all(look: Look) -> Vec<Shown> {
        let mut out = Vec::new();
        for (_, lines) in bar(&now(look)) {
            flat(&lines, &mut out);
        }
        out
    }

    /// Each item does something wherever the windows are: the app's own commands, the text's, or
    /// one the main window takes.
    #[test]
    fn every_item_has_somebody_to_take_it() {
        let mut known: Vec<&str> = vec![
            ShowMain.name(), CloseWindow.name(), MinimizeWindow.name(), ZoomWindow.name(),
            HideApp.name(), HideOthers.name(), ShowAll.name(),
            ProjectPage.name(), Quit.name(), ToggleMini.name(), input::Undo.name(),
            input::Redo.name(), input::Cut.name(), input::Copy.name(), input::Paste.name(),
            input::SelectAll.name(),
        ];
        macro_rules! names {
            ($($action:ident),* $(,)?) => { known.extend([$($action.name()),*]) };
        }
        for_the_main_window!(names);
        known.push(Arrange::name_for_type());
        for look in [Look::Tablo, Look::Classic] {
            let items = all(look);
            assert!(items.len() > 60, "{}", items.len());
            for i in &items {
                assert!(known.contains(&i.action), "{} ({})", i.label, i.action);
            }
            // `Arrange` stands in many lines, with another change in each.
            let one = |i: &&Shown| i.action != Arrange::name_for_type();
            let mut names: Vec<_> = items.iter().filter(one).map(|i| i.action).collect();
            names.sort_unstable();
            let before = names.len();
            names.dedup();
            // The app log is in View and in Help, as in Classic's own bar.
            assert!(before - names.len() <= 1, "an item stands twice");
        }
    }

    #[test]
    fn the_bar_is_a_macs_in_both_languages() {
        let _lang = TEST_LOCK.lock();
        for (l, settings, close) in [
            (Lang::Ru, "Настройки…", "Закрыть окно"),
            (Lang::En, "Settings…", "Close window"),
        ] {
            set_lang(l);
            let menus = bar(&now(Look::Classic));
            assert_eq!(menus.len(), 8);
            assert_eq!(menus[0].0, "BoltTorrent");
            let has = |i: usize, text: &str| {
                let mut v = Vec::new();
                flat(&menus[i].1, &mut v);
                v.iter().any(|s| s.label == text)
            };
            assert!(has(0, settings) && !has(5, settings));
            assert!(has(1, close));
            for (title, lines) in &menus {
                assert!(!matches!(lines.first(), None | Some(Line::Sep)), "{title}");
                assert!(!matches!(lines.last(), Some(Line::Sep)), "{title}");
                let twice = lines.windows(2).any(|w| matches!(w, [Line::Sep, Line::Sep]));
                assert!(!twice, "{title}");
            }
        }
        set_lang(Lang::En);
    }

    #[test]
    fn nothing_to_act_on_greys_the_commands() {
        let items = all(Look::Tablo);
        let find = |name: &str| items.iter().find(|i| i.action == name).unwrap();
        assert!(!find(Recheck.name()).on);
        assert!(!find(PauseSelected.name()).on);
        assert!(find(AddTorrent.name()).on);
        assert!(find(LookTablo.name()).tick && !find(LookClassic.name()).tick);
        assert!(!items.iter().any(|i| i.action == TogglePane.name()), "Classic's alone");
    }
}
