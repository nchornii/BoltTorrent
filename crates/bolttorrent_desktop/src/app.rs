//! The root view (App.tsx): the layout of the window, the global shortcuts, files dropped on the
//! window, the theme that follows the tab and Windows; and `run`, which opens the window.
//!
//! Two looks. Tablo, top to bottom: title bar 44 px, the tiles, the main area (list column +
//! inspector), status bar 28 px; the details drawer lies over the main area on the right, under
//! the title bar. Classic (`views::classic`) has its own title bar, toolbar, sidebar, table,
//! details pane and status bar. Dialogs and toasts lie over either; the first-start choice of
//! the look lies over everything.

use crate::theme::{KeyStop as _, TextFont as _};
use std::{
    cell::OnceCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    },
    time::Duration,
};

use gpui_kit::component::{TitleBar, input::Undo};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, AsyncApp, Bounds, Context, Div, DragMoveEvent, Entity, ExternalPaths,
    FileDropEvent, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, TitlebarOptions,
    Window, WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowOptions, actions,
    div, px, size,
};

use crate::{
    api::{Backend, Kind, Source, ThemePref},
    appearance::Appearance,
    chrome::{self, Corners as _},
    i18n::L,
    keys,
    model::{AppModel, Gate, StartOptions, source_of},
    motion,
    prefs::{Look, Prefs},
    shell::{self, Task},
    sys,
    theme::{self, size as sz},
    tray::{self, WindowAction},
    views::{
        achievements::AchievementsView,
        add_window,
        classic::{ClassicView, picker::LookPicker},
        details::DetailsView,
        dialogs::{
            add_peers::AddPeersView, create::CreateView, edit::EditView, gate::GateView,
            logs::LogsView, remove::RemoveView,
        },
        hero::HeroView,
        list::ListView,
        mini,
        drop_halves::{DropHalves, Over},
        fixes::FixesView,
        palette::PaletteView,
        popout,
        rss::RssView,
        search::SearchView,
        search_plugins::PluginsDialog,
        session_ctl::{Held, hold},
        settings::SettingsView,
        side::SideView,
        stats::StatsView,
        status_bar::StatusBarView,
        title_bar::TitleBarView,
        toasts::ToastsView,
    },
};

actions!(
    bolttorrent,
    [
        /// Air, from the menus and the palette
        ShowAir,
        /// Intake, likewise
        ShowIntake,
        /// Statistics, likewise
        ShowStats,
        /// Ctrl+1, 2, 3: the tab in that place of the bar, as the user ordered them
        ShowTab1,
        ShowTab2,
        ShowTab3,
        /// Ctrl+O, Ctrl+N
        AddTorrent,
        /// Ctrl+F
        FindTorrent,
        /// Ctrl+L
        OpenLog,
        /// Ctrl+,
        OpenSettings,
        /// Ctrl+R
        OpenRss,
        /// Ctrl+K
        OpenSearch,
        /// «Remote qBittorrent» (issue #16)
        OpenRemote,
        /// Ctrl+Shift+N
        OpenCreate,
        /// Ctrl+Shift+Q
        ToggleQuiet,
        /// Ctrl+Shift+T
        CycleTheme,
        /// Ctrl+P
        OpenPalette,
        /// Ctrl+H
        ToggleHero,
        /// Ctrl+Shift+M
        ToggleMini,
        /// Esc
        CloseTop,
        /// Ctrl+V with a magnet or http(s) link (or a .torrent path) outside a text box
        PasteLink,
        /// F1
        ShowKeys,
        /// Ctrl+Z outside a text box: the torrents just removed come back
        BringBack,
        /// Ctrl+Shift+L, demo only: drop or bring back the adapter
        ToggleAdapter,
    ]
);

/// The key context of the window's root element (`AppView`): the global shortcuts live in it.
pub const WINDOW: &str = "BoltTorrent";

/// The global shortcuts of App.tsx, in the window's context. Not in no context: GPUI ranks a
/// binding without a context as deep as the focused element itself and lets the later of two
/// equally deep bindings win, so these (bound after the kit's) took Ctrl+V, Esc, Ctrl+A… away
/// from every text box, and Esc from the list, its search box and the menus. In the root's
/// context they rank below every deeper one: a key reaches the window only when what has the
/// focus does not take it (a text box lets Esc and Ctrl+F through).
pub fn bind_keys(cx: &mut App) {
    theme::watch_tab(cx);
    let w = Some(WINDOW);
    cx.bind_keys([
        keys::bind("ctrl-1", ShowTab1, w),
        keys::bind("ctrl-2", ShowTab2, w),
        keys::bind("ctrl-3", ShowTab3, w),
        // The last one is the one menus show: the buttons say Ctrl+O too.
        keys::bind("ctrl-n", AddTorrent, w),
        keys::bind("ctrl-o", AddTorrent, w),
        keys::bind("ctrl-f", FindTorrent, w),
        keys::bind("ctrl-l", OpenLog, w),
        keys::bind("ctrl-,", OpenSettings, w),
        keys::bind("ctrl-r", OpenRss, w),
        keys::bind("ctrl-k", OpenSearch, w),
        keys::bind("ctrl-shift-n", OpenCreate, w),
        keys::bind("ctrl-shift-q", ToggleQuiet, w),
        keys::bind("ctrl-shift-t", CycleTheme, w),
        keys::bind("ctrl-p", OpenPalette, w),
        keys::bind("ctrl-shift-p", OpenPalette, w),
        keys::bind("ctrl-h", ToggleHero, w),
        // The mini window has no root of this kind: it toggles from there too (`cx.on_action`
        // below), and no text box binds the key.
        keys::bind("ctrl-shift-m", ToggleMini, None),
        keys::bind("escape", CloseTop, w),
        keys::bind("ctrl-v", PasteLink, w),
        keys::bind("f1", ShowKeys, w),
        keys::bind("ctrl-z", BringBack, w),
        keys::bind("ctrl-shift-l", ToggleAdapter, w),
    ]);
    cx.on_action(|_: &ToggleMini, cx| cx.defer(mini::toggle));
    crate::views::list::bind_keys(cx);
    crate::views::classic::bind_keys(cx);
    crate::views::list::actions::bind_keys(cx);
}

pub struct AppView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    /// The window is on the Mica backdrop.
    mica: bool,
    /// The (dark, tab, look, appearance) the theme was last built for.
    applied: Option<Dress>,
    /// The height of the title bar a Mac's window buttons stand in the middle of.
    bar_height: f32,
    offscreen: bool,
    title_bar: Entity<TitleBarView>,
    hero: Entity<HeroView>,
    list: Entity<ListView>,
    side: Entity<SideView>,
    stats: Entity<StatsView>,
    status_bar: Entity<StatusBarView>,
    details: Entity<DetailsView>,
    gate: Entity<GateView>,
    create: Entity<CreateView>,
    remove: Entity<RemoveView>,
    add_peers: Entity<AddPeersView>,
    replace_trackers: Entity<crate::views::dialogs::replace_trackers::ReplaceTrackersView>,
    speeds: Entity<crate::views::dialogs::speeds::SpeedsView>,
    settings_file: Entity<crate::views::dialogs::settings_file::SettingsFileView>,
    session_stats: Entity<crate::views::dialogs::session_stats::SessionStatsView>,
    health: Entity<crate::views::dialogs::health::HealthView>,
    space: Entity<crate::views::dialogs::space::SpaceView>,
    month: Entity<crate::views::stats::month_dialog::MonthPictureView>,
    /// What a newer version brings, or the one that runs (`views::update`).
    news: Entity<crate::views::update::news::NewsView>,
    edit: Entity<EditView>,
    logs: Entity<LogsView>,
    settings: Entity<SettingsView>,
    rss: Entity<RssView>,
    search: Entity<SearchView>,
    remote: Entity<crate::views::remote::RemoteScreen>,
    plugins: Entity<PluginsDialog>,
    palette: Entity<PaletteView>,
    keys: Entity<crate::views::keys_card::KeysCard>,
    achievements: Entity<AchievementsView>,
    toasts: Entity<ToastsView>,
    classic: Entity<ClassicView>,
    picker: Entity<LookPicker>,
    /// The list «Что починить» under its badge.
    fixes: Entity<FixesView>,
    /// Files dragged over the window: the two halves (`views::drop_halves`).
    dropping: DropHalves,
    /// A question before quitting or checking, and the lock over everything.
    confirm: Entity<crate::views::dialogs::confirm::ConfirmView>,
    lock: Entity<crate::views::dialogs::lock::LockView>,
    /// Tells the model whether the window is on screen (`AppModel::shown`).
    _visibility: gpui_kit::Subscription,
    /// Takes the focus back when the focused element goes away (`focus_back`).
    _focus_back: gpui_kit::Subscription,
    /// Remembers where the window is and how big (`placement_changed`); not off screen or in
    /// the demo.
    _placing: Option<gpui_kit::Subscription>,
    save_place: Option<gpui_kit::Task<()>>,
}

impl AppView {
    /// Statistics as this window shows them.
    #[cfg(test)]
    pub fn stats_page(&self) -> Entity<StatsView> {
        self.stats.clone()
    }

    pub fn new(
        model: Entity<AppModel>,
        mica: bool,
        offscreen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&model, window, |this, _, window, cx| {
            this.sync_theme(window, cx);
            this.sync_menus(cx);
            cx.notify();
        })
        .detach();
        cx.observe_window_appearance(window, |this, window, cx| this.sync_theme(window, cx))
            .detach();
        // A translation of the user's own that was saved in an editor is read when they come back.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.model.update(cx, |m, cx| m.look_at_own_languages(cx));
            }
        })
        .detach();
        // The first start asks for the look; checks off screen get Tablo without asking.
        if !offscreen && model.read(cx).prefs.look.is_none() {
            model.update(cx, |m, _| m.picking_look = true);
        }
        // Off screen (pictures, films) the window counts as shown whatever Windows says. Started
        // in the tray it is not, until it comes up.
        model.update(cx, |m, _| {
            m.shown = offscreen || window.visibility().is_visible();
        });
        let visibility = {
            let model = model.clone();
            window.observe_window_visibility(move |v, _, cx| {
                model.update(cx, |m, cx| m.set_shown(offscreen || v.is_visible(), cx));
            })
        };
        // A dialog that closes with its text box focused, a menu, a renamed tab, a panel that
        // goes: the focused element leaves the window and nothing has the focus, so no key
        // reaches the window's shortcuts (GPUI sends keys from the focused element, and from
        // above the root's context when there is none) until something is clicked. The focus
        // goes to the nearest part around it that is still there, else to the window.
        let focus_back = cx.on_focus_lost(window, |this, window, cx| {
            // The page of another computer has a place of its own for it: its list.
            let home = this.remote.read(cx).home();
            let back = home
                .or_else(|| window.focus_lost_restore_target(cx))
                .filter(|h| *h != this.focus)
                // A dialog closed: the keys are the list's again (Del, Del, Del down the rows),
                // unless one stands under it still (Search under the add dialog takes them itself).
                .or_else(|| {
                    let under = this.model.read(cx).modal_open();
                    if under { None } else { this.list.read(cx).home(cx) }
                })
                .unwrap_or_else(|| this.focus.clone());
            window.focus(&back, cx);
        });
        // In a low window the tiles fold to one line.
        let low = |window: &Window| chrome::room(window).height.as_f32() < theme::size::low_window();
        model.update(cx, |m, _| m.low = low(window));
        cx.observe_window_bounds(window, move |this: &mut Self, window, cx| {
            let low = low(window);
            this.model.update(cx, |m, cx| {
                if m.low != low {
                    m.low = low;
                    cx.notify();
                }
            });
        })
        .detach();
        let placing = (!offscreen && !model.read(cx).is_demo())
            .then(|| cx.observe_window_bounds(window, Self::placement_changed));
        let m = &model;
        let details = cx.new(|cx| DetailsView::new(m.clone(), cx));
        let stats = cx.new(|cx| StatsView::new(m.clone(), cx));
        if offscreen {
            stats.update(cx, |s, cx| s.off_screen(cx));
        }
        let (d, s) = (details.clone(), stats.clone());
        let settings = cx.new(|cx| SettingsView::new(m.clone(), cx));
        let mut this = AppView {
            focus: cx.focus_handle(),
            mica,
            applied: None,
            bar_height: 0.,
            offscreen,
            title_bar: cx.new(|cx| TitleBarView::new(m.clone(), cx)),
            hero: cx.new(|cx| HeroView::new(m.clone(), cx)),
            list: cx.new(|cx| ListView::new(m.clone(), cx)),
            side: cx.new(|cx| SideView::new(m.clone(), cx)),
            stats,
            status_bar: cx.new(|cx| StatusBarView::new(m.clone(), cx)),
            details,
            gate: cx.new(|cx| GateView::new(m.clone(), cx)),
            create: cx.new(|cx| CreateView::new(m.clone(), cx)),
            remove: cx.new(|cx| RemoveView::new(m.clone(), cx)),
            add_peers: cx.new(|cx| AddPeersView::new(m.clone(), cx)),
            speeds: cx.new(|cx| crate::views::dialogs::speeds::SpeedsView::new(m.clone(), cx)),
            replace_trackers: cx.new(|cx| {
                crate::views::dialogs::replace_trackers::ReplaceTrackersView::new(m.clone(), cx)
            }),
            settings_file: cx.new(|cx| {
                crate::views::dialogs::settings_file::SettingsFileView::new(m.clone(), cx)
            }),
            session_stats: cx.new(|cx| {
                crate::views::dialogs::session_stats::SessionStatsView::new(m.clone(), cx)
            }),
            health: cx.new(|cx| crate::views::dialogs::health::HealthView::new(m.clone(), cx)),
            space: cx.new(|cx| crate::views::dialogs::space::SpaceView::new(m.clone(), cx)),
            month: cx.new(|cx| {
                crate::views::stats::month_dialog::MonthPictureView::new(m.clone(), cx)
            }),
            news: cx.new(|cx| crate::views::update::news::NewsView::new(m.clone(), cx)),
            edit: cx.new(|cx| EditView::new(m.clone(), cx)),
            logs: cx.new(|cx| LogsView::new(m.clone(), cx)),
            settings: settings.clone(),
            rss: cx.new(|cx| RssView::new(m.clone(), cx)),
            search: cx.new(|cx| SearchView::new(m.clone(), cx)),
            remote: cx.new(|cx| crate::views::remote::RemoteScreen::new(m.clone(), cx)),
            plugins: cx.new(|cx| PluginsDialog::new(m.clone(), cx)),
            palette: cx.new(|cx| PaletteView::new(m.clone(), cx).with_settings(settings, cx)),
            keys: cx.new(|cx| crate::views::keys_card::KeysCard::new(m.clone(), window, cx)),
            achievements: cx.new(|cx| AchievementsView::new(m.clone(), cx)),
            toasts: cx.new(|cx| ToastsView::new(m.clone(), cx)),
            classic: cx.new(|cx| ClassicView::new(m.clone(), d, s, cx)),
            picker: cx.new(|cx| LookPicker::new(m.clone(), cx)),
            fixes: cx.new(|cx| FixesView::new(m.clone(), cx)),
            dropping: DropHalves::default(),
            confirm: cx.new(|cx| crate::views::dialogs::confirm::ConfirmView::new(m.clone(), cx)),
            lock: cx.new(|cx| crate::views::dialogs::lock::LockView::new(m.clone(), cx)),
            model,
            _visibility: visibility,
            _focus_back: focus_back,
            _placing: placing,
            save_place: None,
        };
        this.sync_theme(window, cx);
        this.sync_menus(cx);
        this
    }

    /// The menus at the top of a Mac's screen say what is so now.
    #[cfg(target_os = "macos")]
    fn sync_menus(&self, cx: &App) {
        use crate::views::classic::menu_bar;
        if self.offscreen {
            return;
        }
        let m = self.model.read(cx);
        crate::views::session_ctl::sync_beside(m, cx);
        let now = if m.look() == Look::Classic {
            self.classic.read(cx).now(cx)
        } else {
            menu_bar::now_in_tablo(m, cx)
        };
        menu_bar::sync(&now, cx);
    }

    #[cfg(not(target_os = "macos"))]
    fn sync_menus(&self, _: &App) {
        let _ = self.offscreen;
    }

    /// The window moved, was resized, maximised or restored: its place is saved a moment after
    /// the last change, for the next start (`run` opens it there).
    fn placement_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wb = window.window_bounds();
        let b = wb.get_bounds();
        let place = crate::prefs::MainPlacement {
            bounds: [
                b.origin.x.as_f32(),
                b.origin.y.as_f32(),
                b.size.width.as_f32(),
                b.size.height.as_f32(),
            ],
            maximized: sys::maximized(window)
                .unwrap_or(matches!(wb, WindowBounds::Maximized(_))),
            display: window
                .display(cx)
                .and_then(|d| d.uuid().ok())
                .map(|u| u.to_string()),
        };
        if !place.sane() {
            return;
        }
        if self.model.read(cx).prefs.main.as_ref() == Some(&place) {
            return;
        }
        self.model.update(cx, |m, _| m.prefs.main = Some(place));
        self.save_place = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.model.read(cx).save_main_place();
                this.save_place = None;
            });
        }));
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Builds the theme again when light/dark (the choice or Windows') or the tab changed.
    fn sync_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        sync_motion(&self.model, cx);
        let m = self.model.read(cx);
        // The first-start choice of the look has Classic's bar too.
        let bar_height = if m.picking_look {
            theme::Fit::DESIGN.classic_title
        } else if m.look() == Look::Classic {
            crate::views::classic::bar_h()
        } else {
            theme::size::title_bar()
        };
        if self.bar_height != bar_height {
            self.bar_height = bar_height;
            chrome::place_lights(bar_height, window);
        }
        let want = dress_of(m, window);
        let dark = want.0;
        if self.applied.as_ref() != Some(&want) {
            // Mica where Windows has it and the user keeps it on («Оформление»).
            let mica = self.mica && want.3.mica;
            if self.mica && self.applied.as_ref().is_some_and(|a| a.3.mica != mica) {
                window.set_background_appearance(if mica {
                    WindowBackgroundAppearance::MicaBackdrop
                } else {
                    WindowBackgroundAppearance::Opaque
                });
            }
            theme::apply(cx, dark, want.1, mica, want.2, &want.3);
            // Bigger text in the smallest window of a Mac: the window takes the room for it.
            let (now, min) = (chrome::room(window), sz::window_min(want.3.text_scale()));
            if self.applied.as_ref().is_some_and(|a| a.3.text_size < want.3.text_size)
                && (now.width < px(min.0) || now.height < px(min.1))
                && theme::on_mac()
            {
                window.resize(size(now.width.max(px(min.0)), now.height.max(px(min.1))));
            }
            self.applied = Some(want);
            // Fonts and sizes reach every view, not only those that watch the model.
            cx.refresh_windows();
        }
    }

    /// The global shortcuts wait while a dialog is open (App.tsx: `!modal`).
    fn free(&self, cx: &App) -> bool {
        !self.model.read(cx).modal_open()
    }

    /// Files let go over the window. Without a dialog they land in the half under the pointer;
    /// an open dialog keeps its own drop: the add dialog takes them all, any other lets the add
    /// dialog come over it.
    fn on_drop(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let drag = self.dropping.let_go(paths);
        cx.notify();
        let m = self.model.read(cx);
        match Over::of(m) {
            Over::Window => {
                let left = crate::views::drop_halves::is_left(
                    chrome::inside(window.mouse_position(), window).x,
                    chrome::room(window).width,
                );
                self.model.update(cx, |m, cx| drag.drop_on(left, m, cx));
                return;
            }
            Over::Create if drag.is_own() => {
                let busy = self.create.read(cx).busy();
                self.model.update(cx, |m, cx| {
                    if busy {
                        let text = L("Wait until this torrent is made", "Дождитесь, пока создастся этот торрент");
                        m.toast(text.to_owned(), crate::model::ToastTone::Info, None, None, cx);
                    } else {
                        drag.share(m, cx);
                    }
                });
                return;
            }
            _ => {}
        }
        if m.win.locked || m.picking_look {
            return;
        }
        if m.remote_on_top() {
            // They go to the server on screen, not to this computer.
            let paths = paths.paths().to_vec();
            self.remote.update(cx, |r, cx| r.take_files(&paths, window, cx));
            return;
        }
        let items: Vec<String> =
            paths.paths().iter().map(|p| p.to_string_lossy().into_owned()).collect();
        self.model.update(cx, |m, cx| m.take_incoming(&items, cx));
    }

    /// Files over the window, at `x`: what they are is read once, as they come in.
    fn on_files_over(
        &mut self,
        ev: &DragMoveEvent<ExternalPaths>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let x = chrome::inside(ev.event.position, window).x;
        let left = crate::views::drop_halves::is_left(x, chrome::room(window).width);
        let paths = ev.drag(cx);
        let news = self.dropping.over(paths, left);
        if news {
            cx.notify();
        }
    }

    /// Ctrl+Z: what was just removed is back. Not from a text box, whose own Undo has nothing
    /// left to do there, and not under a dialog.
    fn bring_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.free(cx) && !typing(window) {
            self.model.update(cx, |m, cx| m.bring_last_back(cx));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if !self.free(cx) {
            return;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        // Several links at once are a list of downloads.
        let (links, _) = crate::views::dialogs::links::parse_links(&text);
        if links.len() > 1 {
            self.model.update(cx, |m, cx| m.ask_about(Kind::Intake, links, cx));
            return;
        }
        let Some(source) = source_of(&text) else {
            return;
        };
        // The tab decides the network: a link pasted on Air is resolved only through the adapter.
        self.model.update(cx, |m, cx| {
            let gate = Gate {
                kind: m.mode,
                source: Some(source),
            };
            m.open_gate(Some(gate), cx)
        });
    }
}

/// What a theme is made for: dark or light, the tab, the look and what is chosen under «Оформление».
type Dress = (bool, Kind, Look, Appearance);

fn dress_of(m: &AppModel, window: &Window) -> Dress {
    let dark = match m.prefs.theme {
        ThemePref::Dark => true,
        ThemePref::Light => false,
        ThemePref::System => matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    };
    (dark, m.mode, m.look(), m.prefs.appearance.clone())
}

fn sync_motion(model: &Entity<AppModel>, cx: &mut App) {
    let a = &model.read(cx).prefs.appearance;
    let (pref, smooth) = (a.motion, a.smooth_scroll);
    motion::sync_reduce(cx, pref);
    // Reduced motion scrolls a step at once, like the rest of the window.
    crate::smooth::set_enabled(smooth && !cx.reduce_motion());
}

/// The theme for a small window without the main one, which keeps it otherwise: on Linux that is
/// not there while it is in the tray.
pub fn dress_alone(window: &Window, cx: &mut App) {
    struct Worn(Dress);
    impl gpui_kit::Global for Worn {}
    if !mini::out_of_sight(cx) {
        return;
    }
    let Some(model) = mini::model(cx) else { return };
    let want = dress_of(model.read(cx), window);
    if cx.try_global::<Worn>().is_some_and(|worn| worn.0 == want) {
        return;
    }
    sync_motion(&model, cx);
    theme::apply(cx, want.0, want.1, false, want.2, &want.3);
    cx.set_global(Worn(want));
    cx.refresh_windows();
}

/// Whether a text box has the keys now.
fn typing(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains("Input"))
}

/// Tablo's inspector edge being dragged.
#[derive(Clone, Copy)]
struct InspectorDrag;

impl AppView {
    /// Tablo's main area: the tiles over the list, and the inspector beside them, on the left
    /// or the right as the layout has it, its inner edge dragged to resize it.
    fn tablo_main(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::Stateful<Div> {
        use crate::layout::{INSPECTOR_MAX, INSPECTOR_MIN, InspectorDock, LIST_MIN};
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let tl = &m.prefs.layout.tablo;
        let show_side = m.column_shown();
        let left = tl.inspector == InspectorDock::Left;
        let hero = tl.hero && !tl.tiles_of(m.mode).is_empty();
        let vw = chrome::room(window).width.as_f32();
        let side_w = tl.inspector_width(vw, LIST_MIN);
        // The list and the inspector are cached views: a frame asked for by something else (the
        // tiles' figures ticking, a hover in another region) reuses their last paint instead of
        // building them again. Each is laid out at the style its own root has. The tiles are
        // not: their height comes from their content.
        let list = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(10.))
            .when(hero, |d| {
                // The tiles have a height of their own (compact or not): cached too.
                let h = if m.hero_compact() {
                    crate::views::hero::folded_h()
                } else {
                    theme::size::hero()
                };
                d.child(
                    self.hero.clone().cached(
                        gpui_kit::StyleRefinement::default()
                            .w_full()
                            .h(px(h))
                            .flex_shrink_0(),
                    ),
                )
            })
            .child(
                self.list.clone().cached(
                    gpui_kit::StyleRefinement::default()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .h_full(),
                ),
            );
        // The grip sits in the 12 px gap between the list and the inspector.
        let edge = 12. + side_w + 6. - 3.5;
        let grip = show_side.then(|| {
            let model = self.model.clone();
            crate::views::drag::grip("tablo-side-grip", true, p.k.opacity(0.7))
                .map(|g| {
                    if left {
                        g.left(px(edge))
                    } else {
                        g.right(px(edge))
                    }
                })
                .on_drag(InspectorDrag, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
                .on_click(move |ev: &gpui_kit::ClickEvent, _, cx| {
                    if ev.click_count() == 2 {
                        model.update(cx, |m, cx| {
                            m.edit_layout(|l| l.tablo.inspector_w = None, cx)
                        });
                    }
                })
        });
        let model = self.model.clone();
        div()
            .id("tablo-main")
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(12.))
            .p(px(12.))
            .on_drag_move(
                move |ev: &gpui_kit::DragMoveEvent<InspectorDrag>, window, cx| {
                    let b = ev.bounds;
                    let x = ev.event.position.x;
                    let want = if left {
                        (x - b.left()).as_f32() - 12. - 6.
                    } else {
                        (b.right() - x).as_f32() - 12. - 6.
                    };
                    let room = chrome::room(window).width.as_f32() - LIST_MIN;
                    let w = want.clamp(INSPECTOR_MIN, INSPECTOR_MAX.min(room).max(INSPECTOR_MIN));
                    model.update(cx, |m, cx| {
                        if m.prefs.layout.tablo.inspector_w != Some(w) {
                            m.edit_layout(|l| l.tablo.inspector_w = Some(w), cx);
                        }
                    });
                },
            )
            .when(show_side && left, |d| d.child(self.side_column(side_w, cx)))
            .child(list)
            .when(show_side && !left, |d| {
                d.child(self.side_column(side_w, cx))
            })
            .children(grip)
    }

    /// Tablo's right column: the selected torrent's details (the panel), or the tab's own
    /// column (`SideView`) with nothing selected.
    /// Both are cached views: a frame asked for by something else (the tiles' figures, the
    /// list's glides) reuses their last paint. The panel's root fills the box (`size_full`).
    fn side_column(&self, w: f32, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let m = self.model.read(cx);
        let style = gpui_kit::StyleRefinement::default()
            .w(px(w))
            .flex_shrink_0()
            .h_full()
            .min_h_0();
        if m.tablo_panel() && m.selected_torrent().is_some() {
            self.details.clone().cached(style).into_any_element()
        } else {
            self.side.clone().cached(style).into_any_element()
        }
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("app");
        let p = theme::colors(cx);
        let model = self.model.clone();
        // "Show speed in title bar" (Behaviour).
        crate::views::session_ctl::sync_title(window, &model, cx);
        let (ready, look, stats_open, remote) = {
            let m = self.model.read(cx);
            (m.snap.is_some(), m.look(), m.stats_open, m.remote_open)
        };

        let body = if look == Look::Classic || remote {
            div()
        } else if ready {
            // Tablo: the tiles over the list, the inspector the full height beside them (on the
            // side the layout says), the status bar under both.
            let main = (!stats_open).then(|| self.tablo_main(window, cx));
            // Statistics carry their own button into a window of their own.
            let stats = stats_open.then(|| {
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(StatsView::page(&self.stats))
            });
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .children(stats)
                .children(main)
                .child(
                    self.status_bar.clone().cached(
                        gpui_kit::StyleRefinement::default()
                            .w_full()
                            .h(px(theme::size::status_bar()))
                            .flex_shrink_0(),
                    ),
                )
        } else {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    div()
                        .size(px(44.))
                        .rounded(theme::r(12.))
                        .bg(p.k.opacity(0.14))
                        .border_1()
                        .border_color(p.k.opacity(0.28))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(theme::svg_icon("radio-tower", 24., p.k)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_color(p.text_2)
                        .child(motion::spinner_in(
                            "app-boot-spin",
                            16.,
                            p.k,
                            cx.reduce_motion(),
                        ))
                        .child(L("Starting BoltTorrent…", "Запуск BoltTorrent…")),
                )
        };

        // The chosen look comes in with a short glide when the user switches looks; the one the
        // window opens with is simply there (nothing plays on the first frame).
        let seen = window.use_keyed_state("look-seen", cx, |_, _| (look, false));
        let (last, was_switched) = *seen.read(cx);
        let switched = was_switched || last != look;
        if last != look {
            seen.update(cx, |s, _| *s = (look, switched));
        }
        let layout = match look {
            Look::Classic => div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(self.classic.clone()),
            Look::Tablo => div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    self.title_bar.clone().cached(
                        gpui_kit::StyleRefinement::default()
                            .w_full()
                            .h(px(theme::size::title_bar()))
                            .flex_shrink_0(),
                    ),
                )
                .child(body),
        };
        let layout = if remote {
            // Another machine's page stands in place of all that is about this one.
            let page = div().flex_1().min_h_0().flex().flex_col().child(self.remote.clone());
            motion::enter_fade(page, "remote-in", motion::PAGE).into_any_element()
        } else if switched {
            motion::enter_fade(
                layout,
                gpui_kit::SharedString::from(format!("look-in-{}", look.as_str())),
                motion::PAGE,
            )
            .into_any_element()
        } else {
            layout.into_any_element()
        };

        // Files dragged over the window cover everything under the title bar (in Classic, under
        // the toolbar) with two halves, or with one area where a dialog takes them. Another dialog
        // has the window to itself: there the drop is only caught, so that it is not lost on what
        // lies over the window's own ground.
        if !cx.has_active_drag() {
            self.dropping.clear();
        }
        let over = Over::of(self.model.read(cx));
        let halves = self
            .dropping
            .render(&self.model, over, look, window, cx)
            .map(|d| {
                let to = self.model.read(cx).remote_on_top().then(|| self.remote.read(cx).drop_card(&p));
                d.children(to.flatten()).on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                    this.on_drop(paths, window, cx)
                }))
            });
        let left_window = cx.weak_entity();
        chrome::sync(true, window, cx);
        div()
            .id("app")
            .key_context(WINDOW)
            .key_root()
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(p.window_bg())
            .window_corners(window)
            .text_color(p.text)
            .text_font()
            // No tabular figures here: they widen Inter's hyphen. Elements that show live numbers
            // set `theme::tnum()` themselves.
            .text_size(theme::fs(14.))
            .when_some(theme::fit().leading, |d, l| d.line_height(gpui_kit::relative(l)))
            .on_drag_move(
                cx.listener(|this, ev: &DragMoveEvent<ExternalPaths>, window, cx| {
                    this.on_files_over(ev, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ShowAir, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.set_mode(Kind::Air, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ShowIntake, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.set_mode(Kind::Intake, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ShowStats, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_stats(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ShowTab1, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_tab_at(0, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ShowTab2, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_tab_at(1, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ShowTab3, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_tab_at(2, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &AddTorrent, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| {
                        let gate = Gate {
                            kind: m.mode,
                            source: None::<Source>,
                        };
                        m.open_gate(Some(gate), cx)
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &FindTorrent, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.focus_search(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenLog, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_logs(true, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| {
                if this.free(cx) {
                    this.model
                        .update(cx, |m, cx| m.open_settings(true, None, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenRss, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_rss(true, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenSearch, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_search(true, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenRemote, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_remote(true, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenCreate, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.open_create(true, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleQuiet, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.toggle_quiet(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &CycleTheme, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.cycle_theme(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenPalette, _, cx| {
                if this.free(cx) || this.model.read(cx).palette_open {
                    this.model.update(cx, |m, cx| m.toggle_palette(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleHero, _, cx| {
                if this.free(cx) {
                    this.model.update(cx, |m, cx| m.toggle_hero_compact(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &CloseTop, _, cx| {
                // Under the lock and the first-start choice of the look Esc changes nothing
                // that cannot be seen.
                let m = this.model.read(cx);
                if m.win.locked || m.picking_look {
                    return;
                }
                this.model.update(cx, |m, cx| m.escape(cx));
            }))
            .on_action(cx.listener(|this, _: &PasteLink, _, cx| this.paste(cx)))
            .on_action(cx.listener(|this, _: &ShowKeys, _, cx| {
                this.model.update(cx, |m, cx| m.open_keys(true, cx));
            }))
            // «?» is another key in every layout: the sign counts, not where it is.
            .on_key_down(cx.listener(|this, e: &gpui_kit::KeyDownEvent, window, cx| {
                if e.keystroke.key_char.as_deref() == Some("?") && !typing(window) {
                    this.model.update(cx, |m, cx| m.open_keys(true, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &BringBack, window, cx| this.bring_back(window, cx)))
            // A Mac's menu «Правка → Отменить» takes ⌘Z first and says it so.
            .on_action(cx.listener(|this, _: &Undo, window, cx| this.bring_back(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleAdapter, _, cx| {
                this.model.read(cx).backend().toggle_adapter();
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.on_drop(paths, window, cx)
            }))
            .map(|this| crate::views::list::actions::wire(this, &model, cx))
            .map(|this| {
                #[cfg(target_os = "macos")]
                let this = crate::views::classic::menu_bar::wire(
                    this,
                    &model,
                    &self.list,
                    &self.classic,
                    cx,
                );
                this
            })
            .child(layout)
            // Right over the page they stand on: a trophy that moves draws itself, not the page.
            .children((stats_open && ready && !remote).then(|| self.stats.read(cx).trophies()))
            // The drawer, when Tablo has no column for the details (the inspector hidden).
            .when(
                look == Look::Tablo && !remote && !self.model.read(cx).tablo_panel_column(),
                |this| this.child(self.details.clone()),
            )
            .child(self.fixes.clone())
            .child(self.remove.clone())
            .child(self.add_peers.clone())
            .child(self.replace_trackers.clone())
            .child(self.session_stats.clone())
            // Under the journal and the settings it opens: closing them comes back to it.
            .child(self.health.clone())
            .child(self.edit.clone())
            // Over the limits of a torrent, whose lists it edits.
            .child(self.speeds.clone())
            .child(self.settings.clone())
            // Over the settings, where its buttons are.
            .child(self.settings_file.clone())
            .child(self.create.clone())
            .child(self.logs.clone())
            .child(self.rss.clone())
            .child(self.search.clone())
            // Closed, it draws nothing; it is asked all the same, to see that it was closed.
            .when(!remote, |this| this.child(self.remote.clone()))
            .child(self.plugins.clone())
            // Over the settings, where a row opens it.
            .child(self.news.clone())
            // Over the dialogs it can open from (a .torrent opened in Explorer or a second
            // launch while one of them is open): never behind them. Awards stay over it: a
            // toast's «Open» shows them while it is open.
            .child(self.gate.clone())
            // Over the add dialog too: that one may lack the room this one makes.
            .child(self.space.clone())
            .child(self.month.clone())
            .child(self.achievements.clone())
            .child(self.palette.clone())
            .child(self.keys.clone())
            .child(self.confirm.clone())
            .child(self.toasts.clone())
            .child(self.picker.clone())
            .child(self.lock.clone())
            .children(halves)
            // The files left the window, or the drag was called off.
            .child(
                gpui_kit::canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        window.on_mouse_event(move |e: &FileDropEvent, _, _, cx| {
                            if matches!(e, FileDropEvent::Exited | FileDropEvent::Ended) {
                                let _ = left_window.update(cx, |this, cx| {
                                    this.dropping.clear();
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
            .child(crate::smooth::layer())
    }
}

/// Mica needs Windows 11 22H2 (build 22621): GPUI asks DWM for it only from that build on.
pub const MICA_BUILD: u32 = 22621;

/// What `run` needs besides the engine.
pub struct RunOptions {
    pub prefs: Prefs,
    pub prefs_path: Option<std::path::PathBuf>,
    pub start: StartOptions,
    pub offscreen: bool,
    /// Logical size of the window.
    pub size: (f32, f32),
    /// Photograph the window into this PNG after `shot_delay`, then quit.
    pub shot: Option<std::path::PathBuf>,
    pub shot_delay: Duration,
    /// Frames while a script plays (`--film`), then quit.
    pub film: Option<crate::film::Film>,
    pub live: Option<LiveRun>,
}

pub struct LiveRun {
    pub services: bolttorrent_services::Services,
    pub rt: tokio::runtime::Handle,
    pub win_tx: async_channel::Sender<WindowAction>,
    pub win_rx: async_channel::Receiver<WindowAction>,
    pub starts_minimized: bool,
    /// Takes the files and links macOS hands over.
    #[cfg(target_os = "macos")]
    pub open: std::rc::Rc<dyn Fn(Vec<String>)>,
    /// Closes the engine: on a Mac `run` never comes back.
    #[cfg(target_os = "macos")]
    pub at_exit: Option<Box<dyn FnOnce()>>,
}

impl LiveRun {
    fn sync_tray(&self, offscreen: bool, cx: &mut App) {
        cx.global_mut::<tray::Tray>()
            .sync(&self.services, offscreen, &self.win_tx);
    }
}

/// How the main window opens: at the start, and on Linux each time it comes back from the tray
/// (`mini::put_away`: a window out of sight is one that is not there).
#[derive(Clone)]
struct MainWindow {
    mica: bool,
    offscreen: bool,
    show: bool,
    size: (f32, f32),
    /// Not a picture, a film or the demo: it opens where it was.
    keeps_place: bool,
}

impl gpui_kit::Global for MainWindow {}

impl MainWindow {
    fn options(&self, prefs: &Prefs, cx: &App) -> WindowOptions {
        // Size and display are chosen together: with several monitors of different scale
        // GPUI throws a size away that does not belong to the display the window opens on.
        let (w, h) = chrome::with_frame(self.size);
        let (min_w, min_h) = sz::window_min(prefs.appearance.text_scale());
        // The real window opens where it was last time, as big, maximised if it was, on
        // the display it was on (`AppView::placement_changed`). A display that is gone, or
        // a place off it (GPUI checks), opens it in the middle of the main one. Pictures,
        // films and the demo keep their own size.
        let saved = self
            .keeps_place
            .then(|| prefs.main.clone())
            .flatten()
            .and_then(|p| {
                let want = p.display.clone()?;
                let d = cx
                    .displays()
                    .into_iter()
                    .find(|d| d.uuid().ok().is_some_and(|u| u.to_string() == want))?;
                Some((d.id(), p))
            });
        let (display_id, window_bounds) = match saved {
            Some((id, p)) => {
                let [x, y, bw, bh] = p.bounds;
                let b = Bounds::new(
                    gpui_kit::point(px(x), px(y)),
                    size(px(bw.max(min_w)), px(bh.max(min_h))),
                );
                (
                    Some(id),
                    if p.maximized {
                        WindowBounds::Maximized(b)
                    } else {
                        WindowBounds::Windowed(b)
                    },
                )
            }
            None => {
                let display_id = cx.primary_display().map(|d| d.id());
                let bounds = Bounds::centered(display_id, size(px(w), px(h)), cx);
                (display_id, WindowBounds::Windowed(bounds))
            }
        };
        let base = TitleBar::window_options();
        WindowOptions {
            // A window behind others is drawn half as often: one off screen is looked at in
            // films and measured, as the one in front would be.
            inactive_frame_interval: base.inactive_frame_interval.filter(|_| !self.offscreen),
            display_id,
            app_id: Some("bolttorrent".into()),
            // `--offscreen`: created hidden and never activated; `sys` shows it parked
            // and transparent, so automatic checks flash nothing on the user's screen.
            show: self.show,
            focus: self.show,
            window_bounds: Some(window_bounds),
            window_background: if self.mica && prefs.appearance.mica {
                WindowBackgroundAppearance::MicaBackdrop
            } else {
                WindowBackgroundAppearance::Opaque
            },
            titlebar: Some(TitlebarOptions {
                title: Some("BoltTorrent".into()),
                ..TitleBar::title_bar_options()
            }),
            window_min_size: Some(size(px(min_w), px(min_h))),
            window_decorations: chrome::decorations(),
            ..base
        }
    }

    fn root(
        &self,
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<gpui_kit::base::Root> {
        let view = cx.new(|cx| AppView::new(model, self.mica, self.offscreen, window, cx));
        let focus = view.read(cx).focus_handle();
        window.focus(&focus, cx);
        cx.new(|cx| {
            let root = gpui_kit::base::Root::new(view, window, cx);
            // `AppView` paints the ground itself. On Linux its corners are round, and the
            // root's own ground would fill them.
            if self.mica || cfg!(target_os = "linux") {
                root.bg(gpui_kit::transparent_black())
            } else {
                root
            }
        })
    }
}

/// What the close button of the main window does.
#[cfg(not(target_os = "linux"))]
fn asks_to_close(model: Entity<AppModel>, window: &mut Window, cx: &mut App) {
    chrome::on_close(window, cx, move |_, cx| {
        let tray_active = cx.try_global::<tray::Tray>().is_some_and(tray::Tray::active);
        if mini::keep_after_main_close(cx, tray_active) {
            cx.spawn(async |cx: &mut AsyncApp| {
                tray::hide_window();
                // The panels' windows go into the tray with it.
                cx.update(popout::sync);
            })
            .detach();
            return false;
        }
        may_quit(&model, cx)
    });
}

/// The same on Linux: the window goes, and BoltTorrent stays without it.
#[cfg(target_os = "linux")]
fn asks_to_close(model: Entity<AppModel>, window: &mut Window, cx: &mut App) {
    chrome::on_close(window, cx, move |window, cx| {
        let (wanted, shown) = cx
            .try_global::<tray::Tray>()
            .map_or((false, false), |t| (t.wanted(), t.active()));
        // Where the desktop draws the frame it tiles its windows, and says it can minimise them
        // whether or not anything comes of it.
        let can = window.window_controls().minimize
            && window.window_decorations() != gpui_kit::Decorations::Server;
        match tray::on_close(wanted, shown, can) {
            tray::OnClose::Minimize => {
                window.minimize_window();
                false
            }
            what => {
                let tray = what == tray::OnClose::Hide;
                if mini::keep_after_main_close(cx, tray) {
                    mini::put_away(cx);
                    return true;
                }
                may_quit(&model, cx)
            }
        }
    });
}

/// Closing quits here: "Confirm on exit" asks first.
fn may_quit(model: &Entity<AppModel>, cx: &mut App) -> bool {
    let asks = crate::views::session_ctl::exit_needs_asking(model.read(cx));
    if asks {
        model.update(cx, crate::views::session_ctl::ask_exit);
    }
    !asks
}

/// The main window comes back: out of the tray, or for the first time after a start out of
/// sight. `minimized`: nobody asked for it, but the icon it could be called by is gone.
#[cfg(target_os = "linux")]
pub fn open_main_again(minimized: bool, cx: &mut App) {
    let Some(how) = cx.try_global::<MainWindow>().cloned() else { return };
    let Some(model) = mini::model(cx) else { return };
    let options = how.options(&model.read(cx).prefs, cx);
    let m = model.clone();
    let opening = cx.open_window(options, move |window, cx| how.root(m, window, cx));
    cx.spawn(async move |cx: &mut AsyncApp| {
        let opened = match opening.await {
            Ok(window) => window,
            Err(e) => {
                tracing::error!("Could not open the window again: {e:#}");
                return cx.update(mini::main_did_not_come);
            }
        };
        cx.update(|cx| {
            mini::main_is_back(opened.into(), cx);
            let _ = opened.update(cx, |_, window, cx| {
                asks_to_close(model, window, cx);
                if minimized {
                    window.minimize_window();
                } else {
                    sys::raise(window, mini::take_leave(cx));
                }
            });
            popout::restore_with_main(cx);
        });
    })
    .detach();
}

/// The tests' windows come back as the real one does.
#[cfg(all(test, target_os = "linux"))]
pub fn remember_main(cx: &mut App) {
    let size = (1200., 820.);
    let how = MainWindow { mica: false, offscreen: false, show: true, size, keeps_place: false };
    cx.set_global(how);
}

/// How long a panel may take to appear after BoltTorrent, at sign-in or when it restarts.
#[cfg(target_os = "linux")]
const PANEL: Duration = Duration::from_secs(10);

/// Nobody shows the icon of a window that is out of sight: if none comes, it stands minimised, or
/// open where the desktop does not minimise.
#[cfg(target_os = "linux")]
fn keep_a_way_back(wait: Duration, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        cx.background_executor().timer(wait).await;
        cx.update(|cx| {
            if mini::out_of_sight(cx) && !cx.global::<tray::Tray>().active() {
                tracing::info!("Nothing here shows tray icons: the window is back");
                mini::show_main_as(true, cx);
            }
        });
    })
    .detach();
}

static EXIT_CODE: AtomicI32 = AtomicI32::new(0);

/// Opens the window and runs until it closes. Returns the exit code; on a Mac it does not return:
/// the system ends the program once its quit callbacks have run.
#[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
pub fn run(backend: Arc<dyn Backend>, mut o: RunOptions) -> i32 {
    // A parked `--offscreen` window is layered, and DWM puts no backdrop behind those: it draws
    // the plain background, so the pictures show what a user without Mica sees.
    let mica = !o.offscreen && sys::windows_build() >= MICA_BUILD;

    let application = gpui_kit::application().with_assets(crate::icons::Assets);
    // Before `run`: the file or the link the app is opened with comes at once.
    #[cfg(target_os = "macos")]
    {
        if let Some(live) = &o.live {
            let open = live.open.clone();
            application.on_open_urls(move |urls| {
                let items: Vec<String> = urls.iter().filter_map(|u| sys::item_of_url(u)).collect();
                tracing::info!("macOS opens {} with BoltTorrent", items.len());
                if !items.is_empty() {
                    open(items);
                }
            });
        }
        application.on_reopen(mini::show_main);
    }
    application
        .run(move |cx: &mut App| {
            theme::init_kit(cx);
            theme::load_fonts(cx);
            bind_keys(cx);
            #[cfg(target_os = "macos")]
            {
                // Every way out ends here: ⌘Q, the Dock's Quit, logging out.
                let mut at_exit = o.live.as_mut().and_then(|l| l.at_exit.take());
                cx.on_app_quit(move |_| {
                    if let Some(close) = at_exit.take() {
                        close();
                    }
                    let code = EXIT_CODE.load(Ordering::SeqCst);
                    if code != 0 {
                        std::process::exit(code);
                    }
                    std::future::ready(())
                })
                .detach();
                if o.live.is_some() && !o.offscreen {
                    bolttorrent_services::mac::no_nap();
                    show_notifications(cx);
                }
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() && !mini::out_of_sight(cx) {
                    cx.quit();
                }
            })
            .detach();

            if let Some(live) = &o.live {
                cx.set_global(tray::Tray::default());
                live.sync_tray(o.offscreen, cx);
                // Windows ends the program at log-off before `main` can close the engine: the
                // list is saved and the trackers are told here, in the few seconds it gives.
                let (services, rt) = (live.services.clone(), live.rt.clone());
                cx.on_app_quit(move |_| {
                    if shell::session_ending() {
                        rt.block_on(services.shutdown_within(Duration::from_secs(3)));
                    }
                    std::future::ready(())
                })
                .detach();
            }
            let starts_minimized = o.live.as_ref().is_some_and(|l| l.starts_minimized);
            // Opened by macOS at login: the window waits for a click in the Dock.
            #[cfg(target_os = "macos")]
            let starts_minimized = starts_minimized
                || (o.live.is_some() && !o.offscreen && sys::opened_at_login());
            let show = !o.offscreen && !starts_minimized;
            let open_mini = o.start.open.as_deref() == Some("mini");
            let restore_mini = !o.offscreen && o.prefs.mini.open;
            // `--open stats-window|details-window`: a panel in its own window, for pictures.
            let open_pop = match o.start.open.as_deref() {
                Some("stats-window") => Some(crate::layout::Panel::Stats),
                Some("details-window") => Some(crate::layout::Panel::Details),
                _ => None,
            };
            // The add dialog in a window of its own (issue #58), likewise.
            let open_add = o.offscreen
                && matches!(
                    o.start.open.as_deref(),
                    Some("gate-window" | "several-window" | "links-window")
                );

            let how = MainWindow {
                mica,
                offscreen: o.offscreen,
                show,
                size: o.size,
                keeps_place: o.live.is_some()
                    && !o.offscreen
                    && o.shot.is_none()
                    && o.film.is_none(),
            };
            let (prefs, prefs_path, start) = (o.prefs, o.prefs_path, o.start.clone());
            #[cfg(target_os = "macos")]
            if !o.offscreen {
                let tx = o.live.as_ref().map(|l| l.win_tx.clone());
                crate::views::classic::menu_bar::install(cx, tx);
            }
            // The model is made with the window, not before it: the engine's first answers must find
            // the window laid out, or a picked row and a setting asked for are not scrolled to.
            let made: Rc<OnceCell<Entity<AppModel>>> = Rc::default();
            let options = how.options(&prefs, cx);
            let make = move |cx: &mut App| {
                cx.new(|cx| AppModel::new_with_prefs(backend, prefs, prefs_path, start, cx))
            };
            // On Linux GPUI shows every window it makes: one that starts out of sight is not made.
            let without = cfg!(target_os = "linux") && starts_minimized;
            #[cfg(target_os = "linux")]
            {
                cx.set_quit_mode(gpui_kit::QuitMode::Explicit);
                cx.set_global(MainWindow { show: true, ..how.clone() });
            }
            let model = made.clone();
            let opening = if without {
                let _ = made.set(make(cx));
                None
            } else {
                Some(cx.open_window(options, move |window, cx| {
                    let model = made.get_or_init(|| make(cx));
                    how.root(model.clone(), window, cx)
                }))
            };
            // GPUI makes the window after this closure has returned: the rest waits for it.
            cx.spawn(async move |cx: &mut AsyncApp| {
                let opened = match opening {
                    Some(opening) => opening.await.map(Some),
                    None => Ok(None),
                };
                let opened = match opened {
                    Ok(window) => window,
                    Err(e) => {
                        #[cfg(target_os = "linux")]
                        let reason = sys::start::no_window(&format!("{e:#}"));
                        #[cfg(not(target_os = "linux"))]
                        let reason = format!("Could not open the window: {e:#}");
                        if o.live.is_some() && !o.offscreen {
                            sys::fatal(&reason);
                        } else {
                            eprintln!("{reason}");
                        }
                        EXIT_CODE.store(1, Ordering::SeqCst);
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                #[cfg(target_os = "linux")]
                sys::start::opened();
                let model = model.get().expect("an open window has its model").clone();
                let film_model = model.clone();
                let main_target = cx.update(|cx| {
                    mini::init(cx, opened.map(Into::into), model.clone(), o.offscreen);
                    popout::init(cx, model.clone(), o.offscreen);
                    add_window::init(cx, model.clone(), o.offscreen);
                    if model.read(cx).win.locked
                        && let Some(tray) = cx.try_global::<tray::Tray>()
                    {
                        tray.set_locked(true);
                    }
                    let close_model = model.clone();
                    let main_target = opened.and_then(|opened| {
                        let target = opened.update(cx, |_, window, cx| {
                            if !o.offscreen {
                                asks_to_close(close_model, window, cx);
                            }
                            sys::window_target(window)
                        });
                        target.ok().flatten()
                    });
                    if let Some(main) = main_target {
                        sys::set_main_window(main);
                    }
                    main_target
                });
                let mini_target = if open_mini || restore_mini {
                    let opening = cx.update(|cx| mini::open(cx, o.start.mode));
                    match opening.await {
                        Ok(target) => target,
                        Err(e) if open_mini && o.shot.is_some() => {
                            eprintln!("Could not open the mini window: {e:#}");
                            EXIT_CODE.store(1, Ordering::SeqCst);
                            cx.update(|cx| cx.quit());
                            return;
                        }
                        Err(e) => {
                            tracing::warn!("Could not open the mini window: {e:#}");
                            None
                        }
                    }
                } else {
                    None
                };
                // The panels that were in windows of their own open there again.
                let pop_target = match open_pop {
                    Some(panel) => {
                        let opening = cx.update(|cx| popout::open(cx, panel));
                        match opening.await {
                            Ok(target) => target,
                            Err(e) => {
                                eprintln!("Could not open the panel's window: {e:#}");
                                EXIT_CODE.store(1, Ordering::SeqCst);
                                cx.update(|cx| cx.quit());
                                return;
                            }
                        }
                    }
                    None if open_add => {
                        // The dialog's file is read first (`add_window::open`).
                        let mut target = None;
                        for _ in 0..100 {
                            target = cx.update(|cx| add_window::target(cx));
                            if target.is_some() {
                                break;
                            }
                            cx.background_executor().timer(Duration::from_millis(50)).await;
                        }
                        target
                    }
                    None => {
                        if !o.offscreen {
                            // Started in the tray (or minimised), they come with the main window.
                            cx.update(popout::restore_with_main);
                        }
                        None
                    }
                };

                if let Some(live) = o.live {
                    let offscreen = o.offscreen;
                    if let Some(opened) = opened.filter(|_| !offscreen) {
                        let _ = opened.update(cx, |_, window, cx| {
                            shell::install(window, cx, &model, live.win_tx.clone());
                        });
                    }
                    // Started minimised, not into the tray.
                    #[cfg(target_os = "linux")]
                    if without && !cx.update(|cx| cx.global::<tray::Tray>().wanted()) {
                        cx.update(|cx| keep_a_way_back(Duration::ZERO, cx));
                    }
                    #[cfg(not(target_os = "linux"))]
                    let minimize_to_taskbar =
                        starts_minimized && !cx.update(|cx| cx.global::<tray::Tray>().active());
                    cx.spawn(async move |cx: &mut AsyncApp| {
                        #[cfg(not(target_os = "linux"))]
                        if minimize_to_taskbar {
                            tray::minimize_window();
                        }
                        cx.update(add_window::catch_up);
                        while let Ok(action) = live.win_rx.recv().await {
                            let show = match &action {
                                WindowAction::Show => true,
                                // The add dialog need not bring the whole window out of the tray.
                                WindowAction::Do(task) => {
                                    let apart = || cx.update(|cx| model.read(cx).main_away(cx));
                                    task.opens_window() && !(task.adds() && apart())
                                }
                                _ => false,
                            };
                            if show && !offscreen {
                                cx.update(mini::show_main);
                            }
                            match action {
                                WindowAction::Show => {}
                                WindowAction::ToggleMini => cx.update(mini::toggle),
                                WindowAction::Do(task) => match task {
                                    Task::Quit => {
                                        // The installer and deploy.ps1 ask this way: they are about
                                        // to change the files themselves.
                                        live.services.hold_update();
                                        model.update(cx, crate::views::session_ctl::leave);
                                    }
                                    Task::PauseAll | Task::ResumeAll => {
                                        let pause = task == Task::PauseAll;
                                        let services = live.services.clone();
                                        let work = live.rt.spawn({
                                            let services = services.clone();
                                            async move { services.pause_all(None, pause).await }
                                        });
                                        let model = model.clone();
                                        cx.spawn(async move |cx: &mut AsyncApp| {
                                            let Ok(result) = work.await else { return };
                                            model.update(cx, |m, cx| {
                                                paused_from_the_tray(m, &services, pause, result, cx)
                                            });
                                        })
                                        .detach();
                                    }
                                    _ => {
                                        model.update(cx, |m, cx| apply_shell_task(task, m, cx));
                                    }
                                },
                                WindowAction::Update => {
                                    let at_once =
                                        model.update(cx, |m, cx| m.update_from_the_tray(cx));
                                    if !at_once && !offscreen {
                                        cx.update(mini::show_main);
                                    }
                                }
                                WindowAction::OpenFolder(hash) => {
                                    model.update(cx, |m, cx| {
                                        // The menu was open when the lock came.
                                        if !m.win.locked {
                                            m.open_folder_of(&hash, cx);
                                        }
                                    });
                                }
                                #[cfg(target_os = "linux")]
                                WindowAction::Leave(token) => {
                                    cx.update(|cx| mini::take_note_of(token, cx));
                                }
                                #[cfg(target_os = "linux")]
                                WindowAction::Panel(there) => {
                                    // Settings say what the close button does now.
                                    model.update(cx, |_, cx| cx.notify());
                                    if !there {
                                        cx.update(|cx| keep_a_way_back(PANEL, cx));
                                    }
                                }
                                #[cfg(windows)]
                                WindowAction::TaskbarCreated => cx.update(shell::taskbar_created),
                                WindowAction::SettingsChanged => {
                                    cx.update(|cx| live.sync_tray(offscreen, cx));
                                    model.update(cx, |m, cx| m.refresh_app_settings(cx));
                                }
                                WindowAction::SettingsImported => {
                                    model.update(cx, |m, cx| m.settings_imported(cx));
                                    cx.update(|cx| live.sync_tray(offscreen, cx));
                                }
                                WindowAction::Quit => {
                                    // "Confirm on exit" (Behaviour): the window comes up and asks.
                                    let ask = cx.update(|cx| {
                                        crate::views::session_ctl::exit_needs_asking(model.read(cx))
                                    });
                                    if ask && !offscreen {
                                        cx.update(mini::show_main);
                                        model.update(cx, crate::views::session_ctl::ask_exit);
                                        continue;
                                    }
                                    cx.update(|cx| cx.quit());
                                    break;
                                }
                                WindowAction::Exit => {
                                    model.update(cx, crate::views::session_ctl::leave);
                                }
                            }
                        }
                    })
                    .detach();
                }

                let target = if open_mini {
                    mini_target
                } else if open_pop.is_some() || open_add {
                    pop_target
                } else {
                    main_target
                };
                if o.offscreen {
                    // The add dialog's window has parked itself, in the size it wants.
                    if let Some(target) = target.filter(|_| !open_add) {
                        let size = if open_mini {
                            sys::frame_mini(target);
                            mini::SIZE
                        } else {
                            o.size
                        };
                        sys::park_window(target, size);
                    }
                } else if let Some(main) = main_target {
                    sys::round_window_corners(main);
                }
                if let Some(film) = o.film {
                    let t0 = std::time::Instant::now();
                    // The script plays on the main thread while the frames are taken
                    // on another; both count from t0.
                    let acts = film.acts.clone();
                    let model = film_model.clone();
                    cx.spawn(async move |cx: &mut AsyncApp| {
                        for (at, act) in acts {
                            let due = t0 + Duration::from_millis(at);
                            let now = std::time::Instant::now();
                            if due > now {
                                cx.background_executor().timer(due - now).await;
                            }
                            // Through the window, not the root view: a key's action reaches
                            // the root view, which must not be leased while it runs.
                            let Some(opened) = opened else { return };
                            let _ = cx.update_window(opened.into(), |_, window, cx| {
                                crate::film::perform(&act, &model, window, cx)
                            });
                        }
                    })
                    .detach();
                    let (from, to) = (film.from, film.to);
                    let frames = cx
                        .background_executor()
                        .spawn(async move {
                            let mut frames = Vec::new();
                            let start = t0 + Duration::from_millis(from);
                            let end = t0 + Duration::from_millis(to);
                            let now = std::time::Instant::now();
                            if start > now {
                                std::thread::sleep(start - now);
                            }
                            while std::time::Instant::now() < end {
                                let at = t0.elapsed().as_millis() as u64;
                                match sys::grab_window(target) {
                                    Ok(f) => frames.push((at, f)),
                                    Err(e) => return Err(e),
                                }
                                std::thread::sleep(Duration::from_millis(4));
                            }
                            for (at, (w, h, rgb)) in &frames {
                                sys::write_png(
                                    &film.dir.join(format!("f{at:06}.png")),
                                    *w,
                                    *h,
                                    rgb,
                                )?;
                            }
                            Ok::<usize, anyhow::Error>(frames.len())
                        })
                        .await;
                    match frames {
                        Ok(n) => println!("saved {n} frames"),
                        Err(e) => {
                            eprintln!("Could not film the window: {e:#}");
                            EXIT_CODE.store(1, Ordering::SeqCst);
                        }
                    }
                    cx.update(|cx| cx.quit());
                    return;
                }
                if let Some(out) = o.shot {
                    #[cfg(all(target_os = "macos", feature = "pictures"))]
                    let taken = picture(target, o.shot_delay, &out, cx).await.map(|s| (out, s));
                    #[cfg(not(all(target_os = "macos", feature = "pictures")))]
                    cx.background_executor().timer(o.shot_delay).await;
                    #[cfg(not(all(target_os = "macos", feature = "pictures")))]
                    let taken = cx
                        .background_executor()
                        .spawn(async move { sys::capture_window(target, &out).map(|s| (out, s)) })
                        .await;
                    match taken {
                        Ok((out, (w, h))) => println!("saved {} ({w}x{h})", out.display()),
                        Err(e) => {
                            eprintln!("Could not take the picture: {e:#}");
                            EXIT_CODE.store(1, Ordering::SeqCst);
                        }
                    }
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    EXIT_CODE.load(Ordering::SeqCst)
}

/// A Mac's picture of a window that is never shown: it is drawn by hand, for the system draws
/// nothing that cannot be seen, and the renderer gives the last frame.
#[cfg(all(target_os = "macos", feature = "pictures"))]
async fn picture(
    target: Option<sys::WindowTarget>,
    delay: Duration,
    out: &std::path::Path,
    cx: &mut AsyncApp,
) -> anyhow::Result<(u32, u32)> {
    use anyhow::Context as _;
    let window = cx
        .update(|cx| {
            cx.windows().into_iter().find(|w| {
                let of = w.update(cx, |_, window, _| sys::window_target(window));
                of.ok().flatten() == target
            })
        })
        .context("the window is gone")?;
    let end = std::time::Instant::now() + delay;
    loop {
        window.update(cx, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        if std::time::Instant::now() >= end {
            break;
        }
        cx.background_executor().timer(Duration::from_millis(40)).await;
    }
    let image = window.update(cx, |_, window, _| window.render_to_image())??;
    let rgb: Vec<u8> = image.pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
    sys::write_png(out, image.width(), image.height(), &rgb)?;
    Ok((image.width(), image.height()))
}

/// The notifications of the services, shown by macOS under the app's name; a press on one, or on
/// its button, goes back to who sent it.
#[cfg(target_os = "macos")]
fn show_notifications(cx: &mut App) {
    use bolttorrent_services::mac::toast::{Toast, taken};
    use gpui_kit::{SystemNotification, SystemNotificationAction};
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};
    /// The oldest are forgotten: a press on one only brings the window up.
    const KEPT: usize = 64;
    let shown: Rc<RefCell<VecDeque<(String, Toast)>>> = Rc::default();
    cx.on_system_notification_response({
        let shown = shown.clone();
        move |answer, cx| {
            let toast = {
                let mut shown = shown.borrow_mut();
                let at = shown.iter().position(|(tag, _)| *tag == *answer.tag);
                at.and_then(|i| shown.remove(i))
            };
            match toast {
                Some((_, toast)) => toast.activate(answer.action_id.map(|id| id.to_string())),
                None => mini::show_main(cx),
            }
        }
    });
    let mut taken = taken();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let mut n = 0u64;
        while let Some(toast) = taken.recv().await {
            n += 1;
            let tag = format!("bolttorrent-{}-{n}", std::process::id());
            let actions = toast.buttons.iter().map(|(label, id)| SystemNotificationAction {
                id: id.clone().into(),
                label: label.clone().into(),
            });
            let notification = SystemNotification {
                tag: tag.clone().into(),
                title: toast.title.clone().into(),
                body: toast.text.clone().into(),
                actions: actions.collect(),
            };
            {
                let mut shown = shown.borrow_mut();
                shown.push_back((tag, toast));
                while shown.len() > KEPT {
                    shown.pop_front();
                }
            }
            cx.update(|cx| cx.show_system_notification(notification));
        }
    })
    .detach();
}

/// What "Pause all" or "Resume all" of the tray and the taskbar could not do: in the window,
/// or in a notification while there is no window to see it in.
fn paused_from_the_tray(
    m: &mut AppModel,
    services: &bolttorrent_services::Services,
    pause: bool,
    result: anyhow::Result<crate::api::Batch>,
    cx: &mut Context<AppModel>,
) {
    use crate::views::list::actions::{batch_trouble, pause_what, report_batch};
    let what = pause_what(pause);
    if !m.shown {
        let trouble = match &result {
            Ok(batch) => batch_trouble(m, what, batch).or_else(|| {
                let left = batch.past_limit.len();
                (left > 0).then(|| crate::stops::left_text(left))
            }),
            Err(e) => Some(format!("{what}: {}", crate::present::engine_text(&format!("{e:#}")))),
        };
        if let Some(text) = trouble {
            services.tell("BoltTorrent", text);
        }
    }
    report_batch(m, what, result, None, cx);
}

pub(crate) fn apply_shell_task(task: Task, m: &mut AppModel, cx: &mut Context<AppModel>) {
    let magnet = (task == Task::Magnet)
        .then(|| cx.read_from_clipboard().and_then(|item| item.text()))
        .flatten()
        .filter(|text| matches!(source_of(text), Some(Source::Magnet(_))));
    if m.win.locked && task.opens_window() {
        // The link as it is now: the clipboard may hold something else by then.
        let what = match magnet {
            Some(link) => Held::Items(vec![link]),
            None => Held::Task(task),
        };
        return hold(m, what, cx);
    }
    match task {
        Task::Add | Task::Magnet => {
            if let Some(source) = magnet.as_deref().and_then(source_of) {
                m.receive(vec![source], cx);
            } else if m.gate.is_none() {
                m.open_gate(
                    Some(Gate {
                        kind: m.mode,
                        source: None,
                    }),
                    cx,
                );
            } else {
                // It is open already: where it can be seen.
                m.place_gate(false, cx);
                cx.notify();
            }
        }
        Task::Create => m.open_create(true, cx),
        Task::Search => m.open_search(true, cx),
        Task::Rss => m.open_rss(true, cx),
        Task::Quiet => m.toggle_quiet(cx),
        Task::PauseAll | Task::ResumeAll | Task::Quit => {}
    }
}
