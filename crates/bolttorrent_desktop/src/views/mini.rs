//! Tablo's always-on-top view of the current transfers.

use crate::theme::KeyStop as _;
use std::{cmp::Reverse, time::Duration};

use gpui_kit::{
    Animation, AnimationExt as _, AnyWindowHandle, App, AppContext as _, Bounds, Context, Div,
    Entity, FontWeight, Global, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, div, px, size,
};

use crate::{
    api::{Kind, StateName, Torrent},
    brand,
    format::{duration, percent, ratio, speed_parts},
    i18n::{L, count},
    model::AppModel,
    motion, present, sys,
    theme::{self, Palette},
    tray,
    views::{
        session_ctl,
        tablo::{
            figure::{figure, split_sign, with_unit},
            meters,
        },
    },
};

pub const SIZE: (f32, f32) = (360., 206.);

struct Windows {
    main: AnyWindowHandle,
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

pub fn init(cx: &mut App, main: AnyWindowHandle, model: Entity<AppModel>, offscreen: bool) {
    let locked = model.read(cx).win.locked;
    cx.set_global(Windows {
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
    // A page has one window.
    if cfg!(target_family = "wasm") {
        return;
    }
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
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn main_window(cx: &App) -> Option<AnyWindowHandle> {
    cx.try_global::<Windows>().map(|w| w.main)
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
    let main = state.main;
    cx.spawn(async move |cx| {
        tray::show_window();
        cx.update(super::popout::sync);
        let _ = main.update(cx, |_, window, _| window.activate_window());
    })
    .detach();
}

fn downloads(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.finished && t.state == StateName::Downloading
}

fn queued(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.finished && t.state == StateName::Queued
}

fn busiest(torrents: &[Torrent], mode: Kind) -> Vec<&Torrent> {
    let mut rows: Vec<_> = torrents
        .iter()
        .filter(|t| match mode {
            Kind::Intake => downloads(t) || queued(t),
            Kind::Air => t.kind == Kind::Air && t.state == StateName::Seeding,
        })
        .collect();
    rows.sort_by_key(|t| match mode {
        Kind::Intake if downloads(t) => (false, Reverse(t.down_bps), 0),
        Kind::Intake => (true, Reverse(0), t.queue_pos.unwrap_or(u32::MAX)),
        Kind::Air => (false, Reverse(t.up_bps), 0),
    });
    rows.truncate(3);
    rows
}

fn queue_eta(torrents: &[Torrent]) -> Option<u64> {
    let bytes: u128 = torrents
        .iter()
        .filter(|t| downloads(t) || queued(t))
        .map(|t| u128::from(t.selected_bytes.saturating_sub(t.progress_bytes)))
        .sum();
    let bps: u128 = torrents
        .iter()
        .filter(|t| downloads(t))
        .map(|t| u128::from(t.down_bps))
        .sum();
    if bytes == 0 || bps == 0 {
        return None;
    }
    Some(u64::try_from(bytes.div_ceil(bps)).unwrap_or(u64::MAX))
}

/// Intake's time left for the queue, "—" while there is none; Air has no such line at all (a
/// lone dash with nothing to say what it stands for).
fn eta_line(torrents: &[Torrent], mode: Kind) -> Option<String> {
    match (mode, queue_eta(torrents)) {
        (Kind::Air, _) => None,
        (Kind::Intake, Some(secs)) => Some(format!("≈ {}", duration(secs))),
        (Kind::Intake, None) => Some("—".into()),
    }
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
        // Without Air there is one network, so nothing to name or to switch.
        let (mode, air_on) = (m.open_kind(self.mode), m.air_on());
        let snap = m.snap.clone();
        let torrents = snap
            .as_deref()
            .map_or(&[][..], |snap| snap.torrents.as_slice());
        let (down, up) = torrents
            .iter()
            .filter(|t| t.kind == mode)
            .fold((0u64, 0u64), |(down, up), t| {
                (down.saturating_add(t.down_bps), up.saturating_add(t.up_bps))
            });
        let active = m.busy_count(mode);
        let eta = eta_line(torrents, mode);
        let rows = busiest(torrents, mode);
        let tab = match mode {
            Kind::Intake => L("DOWNLOADS", "ЗАГРУЗКИ"),
            Kind::Air => L("AIR · VPN", "ЭФИР · VPN"),
        };
        let empty = match mode {
            Kind::Intake => L("Nothing is downloading", "Ничего не качается"),
            Kind::Air => L("Nothing is seeding", "Ничего не раздаётся"),
        };
        // «1 активная», «3 активных»: the word agrees with the number (раздача is understood).
        let active = count(
            active as u64,
            ["active", "active"],
            ["активная", "активных", "активных"],
        );
        // The two controls of the header answer the pointer with a shade over a box bigger than
        // their glyphs; the box's margins give its padding back, so nothing moves.
        let (hover, press, lit) = (p.raise_2, p.raise_3, p.text);
        let header = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(theme::fs(11.))
            .text_color(p.text_2)
            .child(brand::name(10., p.text, p.k))
            .child(div().flex_1())
            .children(air_on.then(|| {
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
            // Always on top: the pin is filled.
            .child(theme::svg_icon_as("pin", 12., p.text_2, true))
            .child(
                div()
                    .id("mini-close")
                    .p(px(4.))
                    .m(px(-4.))
                    .rounded(theme::r(6.))
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover).text_color(lit))
                    .active(move |s| s.bg(press))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.defer(close))
                    .child(theme::svg_icon_inherit("x", 16.)),
            );
        let speeds = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(readout(true, L("DOWN", "ПРИЁМ"), down, &p, window, cx))
            .child(readout(false, L("UP", "ОТДАЧА"), up, &p, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_right()
                    .text_size(theme::fs(11.))
                    .text_color(p.text_2)
                    .children(eta.map(|eta| div().truncate().child(eta)))
                    .child(div().truncate().child(active)),
            );
        // The rows stand in the middle of the room under the speeds, as much free space under
        // the last as over the first, rather than leaving the window's foot empty.
        let list = div().flex_1().min_h_0().flex().flex_col().justify_center();
        let list = if rows.is_empty() {
            list.text_size(theme::fs(11.5))
                .text_color(p.text_3)
                .child(empty)
        } else {
            list.gap(px(9.))
                .children(rows.into_iter().map(|t| torrent_row(t, &p)))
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
            .font_family(theme::font_text())
            .font_features(theme::tnum())
            .px(px(14.))
            .py(px(12.))
            .flex()
            .flex_col()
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
        .flex()
        .flex_col()
        .gap(px(4.))
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(3.))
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

fn torrent_row(t: &Torrent, p: &Palette) -> Div {
    let miss = p.piece_miss;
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
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .text_size(theme::fs(11.5))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(SharedString::from(t.name.clone())),
        )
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
    use crate::api::{
        Backend,
        demo::{DemoBackend, DemoOptions},
    };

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
        let names: Vec<_> = busiest(&torrents, Kind::Intake)
            .into_iter()
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(names, ["fast", "slow", "first"]);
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
        let names: Vec<_> = busiest(&torrents, Kind::Air)
            .into_iter()
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(names, ["fast", "idle"]);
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
        assert_eq!(queue_eta(&torrents), Some(18));
        assert_eq!(
            eta_line(&torrents, Kind::Intake).as_deref(),
            Some(L("≈ 18\u{a0}s", "≈ 18\u{a0}с"))
        );
        assert_eq!(eta_line(&torrents, Kind::Air), None);
        assert_eq!(eta_line(&torrents[1..], Kind::Intake).as_deref(), Some("—"));
        assert_eq!(eta_line(&[], Kind::Intake).as_deref(), Some("—"));
    }
}
