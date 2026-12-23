//! The always-on-top view of the current transfers: the speeds, what is downloading and, where
//! there is room, what uploads. With one list it tells of both networks, as the list does; with a
//! tab for each it shows one of them and has a switch.

use crate::theme::{KeyStop as _, Words as _, TextFont as _};
use std::{cmp::Reverse, sync::Arc, time::Duration};

use gpui_kit::{
    Animation, AnimationExt as _, AnyWindowHandle, App, AppContext as _, Bounds, Context, Div,
    Entity, FontWeight, Global, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, div, px, size,
};

use crate::{
    api::{Backend, Kind, StateName, Torrent},
    brand,
    format::{duration, percent, ratio, speed, speed_parts},
    i18n::{L, Lf, plural},
    model::AppModel,
    motion, present, sys,
    theme::{self, Palette},
    views::{
        dialogs::tip,
        list::actions,
        session_ctl,
        tablo::{
            figure::{figure, split_sign, with_unit},
            meters,
        },
    },
};

pub const SIZE: (f32, f32) = (360., 206.);

struct Windows {
    /// None before the first one, when BoltTorrent starts out of sight on Linux.
    main: Option<AnyWindowHandle>,
    /// On Linux: it was put away, and BoltTorrent goes on without it.
    #[cfg(target_os = "linux")]
    away: bool,
    /// On Linux: it was asked back, and GPUI is still making it.
    #[cfg(target_os = "linux")]
    coming: bool,
    /// The leave to bring it to the front (`sys::raise`), from the last press elsewhere.
    #[cfg(target_os = "linux")]
    leave: Option<String>,
    mini: Option<WindowHandle<MiniView>>,
    /// Asked for, and GPUI is still making it.
    opening: bool,
    target: Option<sys::WindowTarget>,
    model: Entity<AppModel>,
    offscreen: bool,
    main_closed: bool,
    /// The lock holds: the mini window, which names torrents, is out of sight.
    locked: bool,
}

impl Global for Windows {}

pub fn init(cx: &mut App, main: Option<AnyWindowHandle>, model: Entity<AppModel>, offscreen: bool) {
    let locked = model.read(cx).win.locked;
    cx.set_global(Windows {
        #[cfg(target_os = "linux")]
        away: main.is_none(),
        #[cfg(target_os = "linux")]
        coming: false,
        #[cfg(target_os = "linux")]
        leave: None,
        main,
        mini: None,
        opening: false,
        target: None,
        model,
        offscreen,
        main_closed: false,
        locked,
    });
}

/// The lock came or went: the mini window goes out of sight with it, and comes back.
pub fn sync_lock(cx: &mut App) {
    let Some(state) = cx.try_global::<Windows>() else {
        return;
    };
    let m = state.model.read(cx);
    let (locked, position) = (m.win.locked, m.prefs.mini.position);
    if state.locked == locked {
        return;
    }
    let state = cx.global_mut::<Windows>();
    state.locked = locked;
    // Here it cannot be hidden: it goes, and comes back after the lock if it was open.
    #[cfg(target_os = "linux")]
    if !state.offscreen {
        let mini = state.mini.take().filter(|_| locked);
        if let Some(mini) = mini {
            let _ = mini.update(cx, |_, window, _| window.remove_window());
        } else if !locked && state.model.clone().read(cx).prefs.mini.open {
            toggle(cx);
        }
        return;
    }
    let target = state.target.filter(|_| state.mini.is_some() && !state.offscreen);
    if let Some(target) = target {
        cx.spawn(async move |_| {
            if locked {
                sys::set_window_shown(target, false);
            } else {
                sys::show_mini(target, SIZE, position);
            }
        })
        .detach();
    }
}

/// GPUI makes the window after this returns: the task ends once it is there.
pub fn open(cx: &mut App, mode: Option<Kind>) -> Task<anyhow::Result<Option<sys::WindowTarget>>> {
    let state = cx.global_mut::<Windows>();
    if std::mem::replace(&mut state.opening, true) {
        return Task::ready(Ok(None));
    }
    let model = state.model.clone();
    let offscreen = state.offscreen;
    let mode = mode.unwrap_or(model.read(cx).mode);
    let position = model.read(cx).prefs.mini.position;
    let display_id = cx.primary_display().map(|d| d.id());
    let bounds = Bounds::centered(display_id, size(px(SIZE.0), px(SIZE.1)), cx);
    let view_model = model.clone();
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id,
            kind: WindowKind::PopUp,
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            focus: false,
            // `sys::show_mini` shows it, in its place.
            show: !cfg!(any(windows, target_os = "macos")) && !offscreen,
            is_resizable: false,
            is_minimizable: false,
            window_decorations: crate::chrome::decorations(),
            ..Default::default()
        },
        move |window, cx| {
            window.on_window_should_close(cx, |_, cx| {
                cx.defer(close);
                false
            });
            let view = cx.new(|cx| MiniView::new(view_model, mode, offscreen, window, cx));
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
            view
        },
    );
    cx.spawn(async move |cx| {
        let opened = opening.await;
        let target = cx.update(|cx| -> anyhow::Result<_> {
            cx.global_mut::<Windows>().opening = false;
            let mini = opened?;
            let target = mini.update(cx, |_, window, _| sys::window_target(window))?;
            let state = cx.global_mut::<Windows>();
            state.mini = Some(mini);
            state.target = target;
            if !offscreen {
                model.update(cx, |m, _| {
                    if !m.prefs.mini.open {
                        m.prefs.mini.open = true;
                        m.save_mini_prefs();
                    }
                });
            }
            Ok(target)
        })?;
        // Outside the update: Windows calls the window back at once.
        if !offscreen && let Some(target) = target {
            sys::frame_mini(target);
            // Open when BoltTorrent closed locked: it waits for the password.
            if !cx.update(|cx| cx.global::<Windows>().locked) {
                sys::show_mini(target, SIZE, position);
            }
        }
        Ok(target)
    })
}

pub fn toggle(cx: &mut App) {
    // A Mac's menu bar is there before the window is made.
    let Some(state) = cx.try_global::<Windows>().filter(|s| !s.locked) else {
        return;
    };
    if state.mini.is_some() {
        return close(cx);
    }
    let opening = open(cx, None);
    cx.spawn(async move |_| {
        if let Err(e) = opening.await {
            tracing::warn!("Could not open the mini window: {e:#}");
        }
    })
    .detach();
}

fn close(cx: &mut App) {
    let state = cx.global_mut::<Windows>();
    let Some(mini) = state.mini.take() else {
        return;
    };
    let quit = state.main_closed;
    let _ = mini.update(cx, |view, window, cx| {
        if !view.offscreen {
            let position = sys::window_position(window);
            view.model.update(cx, |m, _| {
                m.prefs.mini.position = position.or(m.prefs.mini.position);
                m.prefs.mini.open = false;
                m.save_mini_prefs();
            });
        }
        window.remove_window();
    });
    if quit {
        // The main window was closed before it: this one was the program. "Ask before
        // quitting" asks here too, in the main window.
        let model = cx.global::<Windows>().model.clone();
        if session_ctl::exit_needs_asking(model.read(cx)) {
            show_main(cx);
            model.update(cx, session_ctl::ask_exit);
        } else {
            cx.quit();
        }
    }
}

pub fn keep_after_main_close(cx: &mut App, tray_active: bool) -> bool {
    let state = cx.global_mut::<Windows>();
    // A Mac's app goes on without its window: the Dock brings it back.
    let stays = tray_active || cfg!(target_os = "macos");
    // Under the lock the mini window is out of sight: it would leave nothing to come back by.
    let keep = stays || (state.mini.is_some() && !state.locked);
    state.main_closed = keep && !stays;
    keep
}

/// The main window, while it exists.
pub fn main_window(cx: &App) -> Option<AnyWindowHandle> {
    cx.try_global::<Windows>().and_then(|w| w.main)
}

#[cfg(test)]
thread_local! {
    /// The tests' windows cannot be hidden: this says it for them.
    pub static IN_TRAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The main window is in the tray: hidden, or on Linux not there at all.
pub fn main_in_tray(cx: &App) -> bool {
    #[cfg(test)]
    if IN_TRAY.get() {
        return true;
    }
    out_of_sight(cx) || sys::main_in_tray()
}

/// BoltTorrent runs without its window. Only on Linux: elsewhere it is hidden and still there.
pub fn out_of_sight(cx: &App) -> bool {
    #[cfg(target_os = "linux")]
    return cx.try_global::<Windows>().is_some_and(|w| w.away);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cx;
        false
    }
}

/// The main window goes and BoltTorrent stays: no program can hide its window on Wayland.
#[cfg(target_os = "linux")]
pub fn put_away(cx: &mut App) {
    let state = cx.global_mut::<Windows>();
    state.away = true;
    let model = state.model.clone();
    model.update(cx, |m, cx| m.set_shown(false, cx));
}

/// The one that was asked back is there. Until then BoltTorrent is still without it: a small window
/// that closes in between is not the last one.
#[cfg(target_os = "linux")]
pub fn main_is_back(main: AnyWindowHandle, cx: &mut App) {
    let state = cx.global_mut::<Windows>();
    state.main = Some(main);
    (state.away, state.coming) = (false, false);
}

/// It could not be made: the next press tries again.
#[cfg(target_os = "linux")]
pub fn main_did_not_come(cx: &mut App) {
    cx.global_mut::<Windows>().coming = false;
}

pub fn model(cx: &App) -> Option<Entity<AppModel>> {
    cx.try_global::<Windows>().map(|w| w.model.clone())
}

#[cfg(target_os = "linux")]
pub fn take_note_of(leave: String, cx: &mut App) {
    if cx.has_global::<Windows>() {
        cx.global_mut::<Windows>().leave = Some(leave);
    }
}

#[cfg(target_os = "linux")]
pub fn take_leave(cx: &mut App) -> Option<String> {
    cx.global_mut::<Windows>().leave.take()
}

pub fn show_main(cx: &mut App) {
    // A Mac may ask before the window is made: it comes up by itself then.
    if !cx.has_global::<Windows>() {
        return;
    }
    let state = cx.global_mut::<Windows>();
    if state.offscreen {
        return;
    }
    state.main_closed = false;
    #[cfg(target_os = "linux")]
    show_main_as(false, cx);
    #[cfg(not(target_os = "linux"))]
    {
        let main = state.main;
        cx.spawn(async move |cx| {
            crate::tray::show_window();
            cx.update(super::popout::sync);
            if let Some(main) = main {
                let _ = main.update(cx, |_, window, _| window.activate_window());
            }
        })
        .detach();
    }
}

/// `minimized`: it comes back by itself and takes nobody's focus (`app::keep_a_way_back`).
#[cfg(target_os = "linux")]
pub fn show_main_as(minimized: bool, cx: &mut App) {
    let state = cx.global_mut::<Windows>();
    if state.away {
        if !std::mem::replace(&mut state.coming, true) {
            crate::app::open_main_again(minimized, cx);
        }
        return;
    }
    let main = state.main;
    cx.defer(move |cx| {
        let leave = take_leave(cx);
        if let Some(main) = main {
            let _ = main.update(cx, |_, window, _| sys::raise(window, leave));
        }
    });
}

fn downloads(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.finished && t.state == StateName::Downloading
}

fn queued(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.finished && t.state == StateName::Queued
}

/// It gives something away now and is not one of the downloads.
fn uploads(t: &Torrent) -> bool {
    t.up_bps > 0 && !downloads(t)
}

/// The network that is told of, or both.
fn within(t: &Torrent, scope: Option<Kind>) -> bool {
    scope.is_none_or(|k| t.kind == k)
}

/// The three rows: what downloads, the fastest first, what waits its turn to, then what uploads.
/// Air alone shows all it seeds.
fn busiest(torrents: &[Torrent], scope: Option<Kind>) -> Vec<&Torrent> {
    let air = scope == Some(Kind::Air);
    let mut rows: Vec<_> = torrents
        .iter()
        .filter(|t| within(t, scope))
        .filter(|t| match air {
            true => t.state == StateName::Seeding,
            false => downloads(t) || queued(t) || uploads(t),
        })
        .collect();
    rows.sort_by_key(|t| {
        if downloads(t) {
            (0, Reverse(t.down_bps), 0)
        } else if queued(t) {
            (1, Reverse(0), t.queue_pos.unwrap_or(u32::MAX))
        } else {
            (2, Reverse(t.up_bps), 0)
        }
    });
    rows.truncate(3);
    rows
}

/// The queue's time left; nothing while there is none.
fn eta_line(torrents: &[Torrent], scope: Option<Kind>) -> Option<String> {
    let secs = crate::present::all_done_in(torrents).filter(|_| scope != Some(Kind::Air))?;
    Some(format!("≈ {}", duration(secs)))
}

/// What is going on, in the words of the list's chips: «качаются 3», else «отдают 2».
fn busy_line(torrents: &[Torrent], scope: Option<Kind>) -> Option<String> {
    let of = |is: fn(&Torrent) -> bool| {
        torrents.iter().filter(|t| within(t, scope) && is(t)).count() as u64
    };
    let (down, up) = (of(downloads), of(uploads));
    let (n, word) = match (down, up) {
        (0, 0) => return None,
        (0, up) => (up, plural(up, ["uploading"; 2], ["отдаёт", "отдают", "отдают"])),
        (down, _) => (down, plural(down, ["downloading"; 2], ["качается", "качаются", "качаются"])),
    };
    Some(Lf!("{n} {word}", "{word} {n}"))
}

/// What «Приостановить все» would do: stop what runs or waits (true), start again what was
/// stopped by hand (false), or nothing.
fn pause_all(torrents: &[Torrent], scope: Option<Kind>) -> Option<bool> {
    use StateName::*;
    let any = |states: &[StateName]| {
        torrents.iter().any(|t| within(t, scope) && states.contains(&t.state))
    };
    if any(&[Downloading, Seeding, Queued, Checking]) {
        Some(true)
    } else {
        any(&[Paused]).then_some(false)
    }
}

/// Why there is no row.
fn empty_words(torrents: &[Torrent], scope: Option<Kind>) -> String {
    let paused = torrents
        .iter()
        .filter(|t| within(t, scope) && t.state == StateName::Paused)
        .count();
    if paused > 0 {
        return Lf!("Paused: {paused}", "На паузе: {paused}");
    }
    match scope {
        None => L("Nothing is moving right now", "Сейчас ничего не передаётся"),
        Some(Kind::Intake) => L("Nothing is downloading", "Ничего не качается"),
        Some(Kind::Air) => L("Nothing is seeding", "Ничего не раздаётся"),
    }
    .to_owned()
}

struct MiniView {
    model: Entity<AppModel>,
    mode: Kind,
    offscreen: bool,
    focus: gpui_kit::FocusHandle,
    drag_start: Option<Point<Pixels>>,
    save_position: Option<Task<()>>,
}

impl MiniView {
    fn new(
        model: Entity<AppModel>,
        mode: Kind,
        offscreen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<Palette>(|_, cx| cx.notify()).detach();
        if !offscreen {
            cx.observe_window_bounds(window, Self::position_changed)
                .detach();
            cx.on_app_quit(|this, cx| {
                if this.save_position.take().is_some() {
                    this.model.read(cx).save_mini_prefs();
                }
                std::future::ready(())
            })
            .detach();
        }
        Self {
            model,
            mode,
            offscreen,
            focus: cx.focus_handle(),
            drag_start: None,
            save_position: None,
        }
    }

    fn position_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(position) = sys::window_position(window) else {
            return;
        };
        if self.model.read(cx).prefs.mini.position == Some(position) {
            return;
        }
        self.model
            .update(cx, |m, _| m.prefs.mini.position = Some(position));
        self.save_position = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.model.read(cx).save_mini_prefs();
                this.save_position.take();
            });
        }));
    }
}

impl Render for MiniView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        // One list tells of everything; a tab for each network has its own numbers here too.
        let mode = m.open_kind(self.mode);
        let scope = (!m.merged()).then_some(mode);
        let snap = m.snap.clone();
        let torrents = snap
            .as_deref()
            .map_or(&[][..], |snap| snap.torrents.as_slice());
        let (down, up) = torrents
            .iter()
            .filter(|t| within(t, scope))
            .fold((0u64, 0u64), |(down, up), t| {
                (down.saturating_add(t.down_bps), up.saturating_add(t.up_bps))
            });
        let busy = busy_line(torrents, scope);
        let eta = eta_line(torrents, scope);
        let rows = busiest(torrents, scope);
        let pause = pause_all(torrents, scope);
        let empty = rows.is_empty().then(|| empty_words(torrents, scope));
        let tab = match mode {
            Kind::Intake => L("DOWNLOADS", "ЗАГРУЗКИ"),
            Kind::Air => L("AIR · VPN", "ЭФИР · VPN"),
        };
        // The controls of the header answer the pointer with a shade over a box bigger than their
        // glyphs; the box's margins give its padding back, so nothing moves.
        let (hover, press, lit) = (p.raise_2, p.raise_3, p.text);
        let tool = |id: &'static str, icon: &'static str, hint: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .p(px(4.))
                .m(px(-4.))
                .rounded(theme::r(6.))
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover).text_color(lit))
                .active(move |s| s.bg(press))
                .tooltip(tip(hint))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(theme::svg_icon_inherit(icon, 16.))
        };
        let header = div()
            .row(8.)
            .text_size(theme::fs(11.))
            .text_color(p.text_2)
            .child(brand::name(10., p.text, p.k))
            .child(div().flex_1())
            .children(scope.map(|_| {
                div()
                    .id("mini-tab")
                    .px(px(6.))
                    .py(px(3.))
                    .mx(px(-6.))
                    .my(px(-3.))
                    .rounded(theme::r(6.))
                    .cursor_pointer()
                    .key_stop()
                    .text_size(theme::fs(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(move |s| s.bg(hover).text_color(lit))
                    .active(move |s| s.bg(press))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mode = this.mode.other();
                        cx.notify();
                    }))
                    .child(tab)
            }))
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .children(pause.map(|pause| {
                        let (icon, hint) = match pause {
                            true => ("pause", L("Pause all", "Приостановить все")),
                            false => ("play", L("Resume all", "Продолжить все")),
                        };
                        tool("mini-pause", icon, hint)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let all = |b: &Arc<dyn Backend>| b.pause_all(scope, pause);
                                actions::batch(&this.model, actions::pause_what(pause), all, None, cx);
                            }))
                    }))
                    .child(
                        tool("mini-main", "app-window", L("Open BoltTorrent", "Открыть BoltTorrent"))
                            .on_click(|_, _, cx| cx.defer(show_main)),
                    )
                    .child(
                        tool("mini-close", "x", L("Close", "Закрыть"))
                            .on_click(|_, _, cx| cx.defer(close)),
                    ),
            );
        let speeds = div()
            .row(12.)
            .child(readout(true, L("DOWN", "ПРИЁМ"), down, &p, window, cx))
            .child(readout(false, L("UP", "ОТДАЧА"), up, &p, window, cx))
            .child(
                div()
                    .rest()
                    .text_right()
                    .text_size(theme::fs(11.))
                    .text_color(p.text_2)
                    .children(eta.map(|eta| div().truncate().child(eta)))
                    .children(busy.map(|busy| div().truncate().child(busy))),
            );
        // The rows stand in the middle of the room under the speeds, as much free space under
        // the last as over the first, rather than leaving the window's foot empty.
        let list = div().flex_1().min_h_0().col().justify_center();
        let list = match empty {
            Some(empty) => list.text_size(theme::fs(11.5)).text_color(p.text_3).child(empty),
            None => list
                .gap(px(9.))
                .children(rows.into_iter().map(|t| torrent_row(t, scope, &p))),
        };

        div()
            .id("mini-window")
            .track_focus(&self.focus)
            .size_full()
            .rounded(theme::r(16.))
            .border_1()
            .border_color(p.line)
            .bg(p.bg)
            .text_color(p.text)
            .text_font()
            .font_features(theme::tnum())
            .px(px(14.))
            .py(px(12.))
            .col()
            .gap(px(9.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui_kit::MouseDownEvent, _, cx| {
                    this.drag_start = if event.click_count == 2 {
                        cx.defer(show_main);
                        None
                    } else {
                        Some(event.position)
                    };
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.drag_start = None),
            )
            .on_mouse_move(
                cx.listener(|this, event: &gpui_kit::MouseMoveEvent, window, _| {
                    if event.pressed_button == Some(MouseButton::Left)
                        && let Some(start) = this.drag_start
                        && ((event.position.x - start.x).abs() >= px(4.)
                            || (event.position.y - start.y).abs() >= px(4.))
                    {
                        this.drag_start = None;
                        sys::start_mini_move(window);
                    }
                }),
            )
            .child(header)
            .child(speeds)
            .child(list)
            // The window comes in with a quick fade of what it shows (its background is
            // transparent, so the whole card fades); it is opened now and then, not all day.
            .with_animation(
                "mini-enter",
                Animation::new(motion::d(motion::POP_IN)).with_easing(motion::ease_out),
                |this, v| this.opacity(v),
            )
    }
}

/// The size of a speed and of its unit.
const FIG: f32 = 24.;
const FIG_UNIT: f32 = 11.;

fn readout(
    down: bool,
    label: &'static str,
    bps: u64,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let (number, unit) = speed_parts(bps);
    let id = if down { "mini-down" } else { "mini-up" };
    div()
        .col()
        .gap(px(4.))
        .flex_shrink_0()
        .child(
            div()
                .row(3.)
                .text_size(theme::fs(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_3)
                .child(theme::svg_icon(
                    if down { "arrow-down" } else { "arrow-up" },
                    12.,
                    p.text_3,
                ))
                .child(label),
        )
        .child(with_unit(
            figure(
                id,
                &number,
                FIG,
                if bps > 0 { p.text } else { p.faint },
                window,
                cx,
            ),
            FIG,
            unit,
            FIG_UNIT,
            p.text_2,
        ))
}

fn torrent_row(t: &Torrent, scope: Option<Kind>, p: &Palette) -> Div {
    let miss = p.piece_miss;
    let line = div().row(10.).text_size(theme::fs(11.5));
    let name = div()
        .rest()
        .truncate()
        .child(SharedString::from(t.name.clone()));
    // Among downloads an upload says how fast it goes: it has nothing to fill a bar with.
    if uploads(t) && scope != Some(Kind::Air) {
        let speed = speed(t.up_bps);
        return line.child(name).child(
            div()
                .flex_shrink_0()
                .row(4.)
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_2)
                .child(theme::svg_icon("arrow-up", 12., p.text_3))
                .child(speed),
        );
    }
    let (strip, value) = match t.kind {
        Kind::Intake => {
            let fraction = t.progress_bytes as f64 / t.selected_bytes.max(1) as f64;
            (
                meters::piece_bar(
                    meters::cells_from_left(fraction as f32, 60),
                    meters::BarStyle::line(4., p.text, miss),
                ),
                percent(fraction),
            )
        }
        Kind::Air => {
            let copies = present::copies(t);
            (
                meters::road(&crate::miles::Place::of(copies), 8., 4., p),
                ratio(copies),
            )
        }
    };
    let (num, sign) = split_sign(&value);
    line.child(name)
        .child(div().w(px(128.)).flex_shrink_0().child(strip.w_full()))
        .child(
            div()
                .min_w(px(34.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_2)
                .child(num)
                .child(div().ml(px(1.)).text_color(p.text_3).child(sign)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::demo::{DemoBackend, DemoOptions};

    fn torrent(name: &str, kind: Kind, state: StateName) -> Torrent {
        let demo = DemoBackend::without_clock(DemoOptions::default());
        let mut t = futures::executor::block_on(demo.snapshot())
            .unwrap()
            .torrents[0]
            .clone();
        t.name = name.into();
        t.kind = kind;
        t.state = state;
        t.finished = false;
        t.selected_bytes = 100;
        t.progress_bytes = 40;
        t.down_bps = 0;
        t.up_bps = 0;
        t.queue_pos = None;
        t
    }

    #[test]
    fn intake_prefers_faster_downloads_then_queue_order() {
        let mut fast = torrent("fast", Kind::Intake, StateName::Downloading);
        fast.down_bps = 100;
        let mut slow = fast.clone();
        slow.name = "slow".into();
        slow.down_bps = 2;
        let mut queued = torrent("later", Kind::Intake, StateName::Queued);
        queued.queue_pos = Some(2);
        let mut first = queued.clone();
        first.name = "first".into();
        first.queue_pos = Some(1);
        let paused = torrent("paused", Kind::Intake, StateName::Paused);
        let air = torrent("air", Kind::Air, StateName::Seeding);
        let torrents = [queued, slow, paused, first, air, fast];
        for scope in [None, Some(Kind::Intake)] {
            assert_eq!(names(&busiest(&torrents, scope)), ["fast", "slow", "first"]);
        }
    }

    fn names<'a>(rows: &[&'a Torrent]) -> Vec<&'a str> {
        rows.iter().map(|t| t.name.as_str()).collect()
    }

    /// One list: what uploads takes the rows the downloads leave, whichever network it is on.
    /// 3.4 MB/s went out while the window said that nothing was going on.
    #[test]
    fn uploads_are_seen_too() {
        let _lang = crate::i18n::TEST_LOCK.lock();
        let mut film = torrent("film", Kind::Intake, StateName::Seeding);
        (film.finished, film.up_bps) = (true, 50);
        let mut air = torrent("air", Kind::Air, StateName::Seeding);
        air.up_bps = 700;
        let idle = torrent("idle", Kind::Air, StateName::Seeding);
        let mut runs = torrent("runs", Kind::Intake, StateName::Downloading);
        (runs.down_bps, runs.up_bps) = (9, 1);
        let list = [film, air, idle, runs];
        assert_eq!(names(&busiest(&list, None)), ["runs", "air", "film"]);
        assert_eq!(names(&busiest(&list, Some(Kind::Intake))), ["runs", "film"]);
        assert_eq!(names(&busiest(&list, Some(Kind::Air))), ["air", "idle"]);
        let said = |list: &[Torrent]| busy_line(list, None).unwrap();
        assert_eq!(said(&list), L("1 downloading", "качается 1"));
        assert_eq!(said(&list[..3]), L("2 uploading", "отдают 2"));
        assert_eq!(busy_line(&list[2..3], None), None);
        assert_eq!(pause_all(&list, None), Some(true));
        let stopped = [torrent("a", Kind::Intake, StateName::Paused)];
        assert_eq!(pause_all(&stopped, None), Some(false));
        assert_eq!(pause_all(&stopped, Some(Kind::Air)), None);
        assert_eq!(empty_words(&stopped, None), L("Paused: 1", "На паузе: 1"));
        assert_eq!(pause_all(&[], None), None);
    }

    #[test]
    fn air_uses_only_seeding_air_sorted_by_upload() {
        let mut fast = torrent("fast", Kind::Air, StateName::Seeding);
        fast.up_bps = 7;
        let idle = torrent("idle", Kind::Air, StateName::Seeding);
        let mut paused = torrent("paused", Kind::Air, StateName::Paused);
        paused.up_bps = 200;
        let mut intake = torrent("intake", Kind::Intake, StateName::Seeding);
        intake.up_bps = 200;
        let torrents = [idle, paused, intake, fast];
        assert_eq!(names(&busiest(&torrents, Some(Kind::Air))), ["fast", "idle"]);
    }

    #[test]
    fn eta_uses_the_whole_intake_queue_and_needs_download_speed() {
        let _lang = crate::i18n::TEST_LOCK.lock();
        let mut downloading = torrent("running", Kind::Intake, StateName::Downloading);
        downloading.down_bps = 7;
        let mut queued = torrent("queued", Kind::Intake, StateName::Queued);
        queued.down_bps = 1_000;
        let paused = torrent("paused", Kind::Intake, StateName::Paused);
        let mut finished = downloading.clone();
        finished.finished = true;
        let torrents = [downloading, queued, paused, finished];
        assert_eq!(
            eta_line(&torrents, None).as_deref(),
            Some(L("≈ 18\u{a0}s", "≈ 18\u{a0}с"))
        );
        assert_eq!(eta_line(&torrents, Some(Kind::Air)), None);
        assert_eq!(eta_line(&torrents[1..], None), None, "no lone dash");
    }
}
