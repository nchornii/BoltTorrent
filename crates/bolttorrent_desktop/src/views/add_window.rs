//! The add dialog in a small window of its own (issue #58): a link is clicked in the browser while
//! BoltTorrent is in the tray, and only what it asks comes up, not the whole program. The dialog is
//! the same `GateView` the main window has; `AppModel::gate_apart` says which of the two is open
//! (`model_gate.rs` decides), and `sync` makes this window and takes it away.
//!
//! It is as high as what it shows, within limits, and grows with it, until the user gives it
//! another size. It comes up in the middle of the screen the pointer is on, and is gone for good
//! once the dialog is done.

use gpui_kit::component::TitleBar;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Context, Div, Entity, ExternalPaths,
    FocusHandle, Global, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    Stateful, Styled as _, Subscription, TitlebarOptions, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, canvas, div,
    prelude::FluentBuilder as _, px, size,
};
use std::time::Duration;

use crate::theme::{KeyStop as _, TextFont as _};
use crate::{
    api::Source,
    app::{self, WINDOW},
    brand,
    chrome::{self, Corners as _},
    i18n::{L, Lang, lang},
    model::AppModel,
    model_gate::RaiseGate,
    sys::{self, Grow},
    theme::{self, Palette},
    views::{
        dialogs::{self, gate::GateView},
        mini,
    },
};

/// The dialog is as wide as over the main window. Narrower, its lines would not fit.
const WIDE: f32 = dialogs::LIST_W;
/// The least and the most it takes by itself. The user can make it higher.
const LEAST: f32 = 280.;
pub const MOST: f32 = 780.;
/// What it leaves of the screen above and below it.
const AROUND: f32 = 32.;
/// A file is read in a moment: the window waits that long for it, to come up in its size.
const PATIENCE: u32 = 12;
const STEP: Duration = Duration::from_millis(20);

#[cfg(test)]
pub fn min_size() -> (f32, f32) {
    (WIDE, LEAST)
}

struct Own {
    model: Entity<AppModel>,
    offscreen: bool,
    open: Option<Open>,
    /// Asked for, and GPUI is still making it.
    opening: bool,
    _subs: Vec<Subscription>,
}

struct Open {
    window: AnyWindowHandle,
    #[cfg(test)]
    gate: Entity<GateView>,
    target: Option<sys::WindowTarget>,
    /// It is as big as it wants to be, and on screen.
    up: bool,
}

impl Global for Own {}

fn title() -> &'static str {
    L("Add a torrent · BoltTorrent", "Добавить торрент · BoltTorrent")
}

pub fn init(cx: &mut App, model: Entity<AppModel>, offscreen: bool) {
    let subs = vec![
        cx.observe(&model, |_, cx| sync(cx)),
        cx.subscribe(&model, |_, _: &RaiseGate, cx| raise(cx)),
    ];
    cx.set_global(Own { model, offscreen, open: None, opening: false, _subs: subs });
}

/// BoltTorrent was started into the tray by a link, which came before there was a window to be out
/// of sight: the dialog comes out of there.
pub fn catch_up(cx: &mut App) {
    let model = cx.global::<Own>().model.clone();
    model.update(cx, |m, cx| {
        if m.gate.is_some() && m.main_away(cx) {
            m.place_gate(false, cx);
            cx.notify();
        }
    });
}

/// The window, once it is on screen (or, off screen, ready for its picture).
pub fn target(cx: &App) -> Option<sys::WindowTarget> {
    cx.try_global::<Own>()?.open.as_ref().filter(|o| o.up)?.target
}

/// Makes the window when the dialog has none, and takes it away when that is over.
fn sync(cx: &mut App) {
    let own = cx.global::<Own>();
    let m = own.model.read(cx);
    let wanted = m.gate.is_some() && m.gate_apart;
    if wanted && own.open.is_none() && !own.opening {
        open(cx);
    } else if !wanted && let Some(open) = cx.global_mut::<Own>().open.take() {
        // Its view may be in the middle of what closed it.
        cx.defer(move |cx| {
            let _ = open.window.update(cx, |_, window, _| window.remove_window());
        });
    }
}

/// Something came for the dialog: its window comes to the front.
fn raise(cx: &mut App) {
    let own = cx.global::<Own>();
    if own.offscreen {
        return;
    }
    if let Some(window) = own.open.as_ref().filter(|o| o.up).map(|o| o.window) {
        cx.defer(move |cx| to_front(window, cx));
    }
}

fn to_front(window: AnyWindowHandle, cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.activate(true);
    #[cfg(target_os = "linux")]
    let leave = mini::take_leave(cx);
    let _ = window.update(cx, |_, window, _| {
        #[cfg(target_os = "linux")]
        sys::raise(window, leave);
        #[cfg(not(target_os = "linux"))]
        window.activate_window();
    });
}

/// About how high it will be: Linux shows a window as soon as it is there.
fn guess(m: &AppModel) -> f32 {
    let n = m.gate_sources().count() as f32;
    match m.gate.as_ref().and_then(|g| g.source.as_ref()) {
        None => 372.,
        Some(_) if n > 1. => 290. + 46. * n,
        Some(Source::File(_)) => 480.,
        Some(_) => 420.,
    }
    .clamp(LEAST, MOST)
}

fn open(cx: &mut App) {
    let own = cx.global_mut::<Own>();
    own.opening = true;
    let (model, offscreen) = (own.model.clone(), own.offscreen);
    let h = guess(model.read(cx));
    let (w, h) = chrome::with_frame((WIDE, h));
    let pointer = sys::pointer_display().filter(|_| !offscreen);
    let display = cx.displays().into_iter().find(|d| Some(u64::from(d.id())) == pointer);
    let display_id = display.or_else(|| cx.primary_display()).map(|d| d.id());
    let options = WindowOptions {
        display_id,
        app_id: Some("bolttorrent".into()),
        // `sys::fit_window` shows it, once it has its size.
        show: !cfg!(any(windows, target_os = "macos")) && !offscreen,
        focus: false,
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            display_id,
            size(px(w), px(h)),
            cx,
        ))),
        window_background: WindowBackgroundAppearance::Opaque,
        titlebar: Some(TitlebarOptions {
            title: Some(title().into()),
            traffic_light_position: Some(chrome::lights(theme::Fit::DESIGN.classic_title)),
            ..TitleBar::title_bar_options()
        }),
        window_min_size: Some(size(px(WIDE), px(LEAST))),
        window_decorations: chrome::decorations(),
        ..TitleBar::window_options()
    };
    let view: std::rc::Rc<std::cell::OnceCell<Entity<AddWindow>>> = Default::default();
    let made = view.clone();
    let opening = cx.open_window(options, move |window, cx| {
        chrome::on_close(window, cx, |_, cx| {
            cx.defer(cancel);
            false
        });
        let view = cx.new(|cx| AddWindow::new(model, offscreen, window, cx));
        let _ = made.set(view.clone());
        cx.new(|cx| {
            let root = gpui_kit::base::Root::new(view, window, cx);
            // Round corners (`chrome::Corners`): the root's own ground would fill them.
            if cfg!(target_os = "linux") { root.bg(gpui_kit::transparent_black()) } else { root }
        })
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        let opened = opening.await;
        let window: AnyWindowHandle = match opened {
            Ok(window) => window.into(),
            Err(e) => {
                tracing::warn!("Could not open a window for the add dialog: {e:#}");
                return cx.update(in_the_main_one);
            }
        };
        let view = view.get().expect("an open window has its view").clone();
        cx.update(|cx| {
            let target = window.update(cx, |_, window, _| sys::window_target(window));
            let target = target.ok().flatten();
            #[cfg(test)]
            let gate = view.read(cx).gate.clone();
            let own = cx.global_mut::<Own>();
            own.opening = false;
            own.open = Some(Open {
                window,
                #[cfg(test)]
                gate,
                target,
                up: false,
            });
            // Over before it was there.
            sync(cx);
        });
        // A Linux desktop says in a moment what size its windows have.
        cx.background_executor().timer(STEP).await;
        for _ in 0..PATIENCE {
            // Nothing draws a window nobody sees.
            let ready = window.update(cx, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                view.read(cx).gate.read(cx).settled()
            });
            match ready {
                Ok(true) => break,
                Ok(false) => cx.background_executor().timer(STEP).await,
                Err(_) => return,
            }
        }
        let shown = window.update(cx, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            view.update(cx, |v, cx| v.come_up(window, cx))
        });
        let Ok(shown) = shown else { return };
        shown.await;
        cx.update(|cx| {
            // Unless it was closed meanwhile, and the next one is there already.
            let open = cx.global_mut::<Own>().open.as_mut();
            let Some(open) = open.filter(|o| o.window == window) else { return };
            open.up = true;
            if !offscreen {
                to_front(window, cx);
            }
        });
    })
    .detach();
}

/// It could not be made: the dialog is over the main window after all.
fn in_the_main_one(cx: &mut App) {
    let own = cx.global_mut::<Own>();
    own.opening = false;
    own.model.clone().update(cx, |m, cx| {
        m.gate_apart = false;
        cx.notify();
    });
    mini::show_main(cx);
}

/// The window is closed: with all that waits for its turn in it.
pub fn cancel(cx: &mut App) {
    let model = cx.global::<Own>().model.clone();
    model.update(cx, |m, cx| {
        if m.gate_apart {
            m.cancel_all_gates(cx);
        }
    });
}

#[cfg(test)]
pub fn dialog(cx: &App) -> Option<Entity<GateView>> {
    Some(cx.try_global::<Own>()?.open.as_ref()?.gate.clone())
}

/// The same length: a screen's scale rounds them.
fn alike(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() <= px(2.)
}

/// The root of the window: a bar to move it by, and the dialog.
struct AddWindow {
    model: Entity<AppModel>,
    gate: Entity<GateView>,
    offscreen: bool,
    focus: FocusHandle,
    /// The language of the window's title.
    lang: Lang,
    /// The heights it was last given, the newest last: a size that is none of them is the user's.
    asked: Vec<f32>,
    seen: gpui_kit::Size<Pixels>,
    /// How high it was made.
    first: f32,
    /// It is being given one now: on its way to a screen of another scale it has others too.
    giving: bool,
    /// The user gave it another size, or the desktop did: it keeps that.
    by_hand: bool,
    up: bool,
    _subs: Vec<Subscription>,
}

impl AddWindow {
    fn new(
        model: Entity<AppModel>,
        offscreen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let gate = cx.new(|cx| GateView::apart(model.clone(), cx));
        let card = gate.read(cx).card();
        window.focus(&card, cx);
        let subs = vec![
            cx.observe_in(&model, window, |_, _, window, cx| {
                app::dress_alone(window, cx);
                cx.notify();
            }),
            cx.observe_window_appearance(window, |_, window, cx| app::dress_alone(window, cx)),
            cx.observe_window_bounds(window, Self::sized),
            // A box or a menu that goes leaves the keys to the dialog.
            cx.on_focus_lost(window, move |_, window, cx| {
                let back = window.focus_lost_restore_target(cx).unwrap_or_else(|| card.clone());
                window.focus(&back, cx);
            }),
        ];
        app::dress_alone(window, cx);
        Self {
            model,
            gate,
            offscreen,
            focus: cx.focus_handle(),
            lang: lang(),
            asked: Vec::new(),
            seen: chrome::room(window),
            first: chrome::room(window).height.as_f32(),
            giving: false,
            by_hand: false,
            up: false,
            _subs: subs,
        }
    }

    /// How high it may be by itself on the screen it is on.
    fn most(&self, window: &Window, cx: &App) -> f32 {
        let screen = window.display(cx).or_else(|| cx.primary_display());
        let screen = screen.map(|d| d.visible_bounds().size.height.as_f32());
        let room = screen.map_or(MOST, |h| {
            if cfg!(target_os = "linux") {
                // No program can move its window there: it grows downward from where the desktop
                // put it, mostly in the middle.
                (h + self.first) / 2. - AROUND
            } else {
                h - 2. * AROUND
            }
        });
        MOST.min(room).max(LEAST)
    }

    /// As high as the dialog in it wants it to be.
    fn wants(&self, window: &Window, cx: &App) -> Option<f32> {
        let lacks = self.gate.read(cx).lacks()?;
        let h = (chrome::room(window).height + lacks).as_f32().ceil();
        Some(h.clamp(LEAST, self.most(window, cx)))
    }

    /// Its first size, in its place. Ends once it is there.
    fn come_up(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::Task<()> {
        self.up = true;
        let (first, now) = (self.seen, chrome::room(window));
        self.seen = now;
        if sys::window_target(window).is_none() && !(alike(first.width, now.width) && alike(first.height, now.height)) {
            // A desktop that tiles its windows gave it a place: it fills that.
            self.keep_size(cx);
            return gpui_kit::Task::ready(());
        }
        let h = self.wants(window, cx).unwrap_or(self.seen.height.as_f32());
        self.give(h, if self.offscreen { Grow::Parked } else { Grow::Open }, window, cx)
    }

    /// Follows what the dialog shows, after each frame.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.by_hand || !self.up {
            return;
        }
        let Some(h) = self.wants(window, cx) else { return };
        if self.asked.last().is_some_and(|last| (last - h).abs() < 1.) {
            return;
        }
        let how = match self.gate.read(cx).holds_its_foot() {
            _ if self.offscreen => Grow::Parked,
            true => Grow::Foot,
            false => Grow::Middle,
        };
        self.give(h, how, window, cx).detach();
    }

    fn give(
        &mut self,
        h: f32,
        how: Grow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Task<()> {
        self.asked.push(h);
        if self.asked.len() > 4 {
            self.asked.remove(0);
        }
        let Some(target) = sys::window_target(window) else {
            let frame = chrome::around(window);
            window.resize(size(px(WIDE) + frame.width, px(h) + frame.height));
            return gpui_kit::Task::ready(());
        };
        self.giving = true;
        // Outside the update: the system calls the window back at once.
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if how == Grow::Parked {
                sys::park_window(target, (WIDE, h));
            }
            sys::fit_window(target, (WIDE, h), how);
            let _ = this.update(cx, |this, _| this.giving = false);
        })
    }

    /// It has another size: one it was given, or one of the user's own.
    fn sized(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.up {
            return;
        }
        let now = chrome::room(window);
        let moved = alike(now.width, self.seen.width) && alike(now.height, self.seen.height);
        self.seen = now;
        if moved || self.giving || self.by_hand {
            return;
        }
        if !alike(now.width, px(WIDE)) || !self.asked.iter().any(|h| alike(now.height, px(*h))) {
            self.keep_size(cx);
        }
    }

    fn keep_size(&mut self, cx: &mut Context<Self>) {
        self.by_hand = true;
        self.gate.update(cx, |g, cx| {
            g.roomy = true;
            cx.notify();
        });
    }

    fn bar(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("add-title")
            .window_top(window)
            .h(px(theme::Fit::DESIGN.classic_title))
            .flex_shrink_0()
            .flex()
            .items_center()
            .child(
                div()
                    .id("add-drag")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    // The name stands over the dialog's own.
                    .pl(px(chrome::lead(24., window)))
                    .map(|d| chrome::drag(d, window, cx))
                    .child(brand::tile(20.))
                    .child(brand::name(9., p.text_2, p.text_2)),
            )
            .child(chrome::buttons(p, window.is_maximized()))
    }
}

impl Render for AddWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        if self.lang != lang() {
            self.lang = lang();
            window.set_window_title(title());
        }
        chrome::sync(false, window, cx);
        let kind = self.model.read(cx).gate.as_ref().map(|g| g.kind);
        let accent = kind.map_or(p.k, |k| p.accent(k).0);
        let me = cx.weak_entity();
        div()
            .id("add-window")
            .key_context(WINDOW)
            .key_root()
            .track_focus(&self.focus)
            .group("add-window")
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(p.surface)
            .window_corners(window)
            .text_color(p.text)
            .text_font()
            .text_size(theme::fs(14.))
            .when_some(theme::fit().leading, |d, l| d.line_height(gpui_kit::relative(l)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let items: Vec<String> =
                    paths.paths().iter().map(|p| p.to_string_lossy().into_owned()).collect();
                this.model.update(cx, |m, cx| m.take_incoming(&items, cx));
            }))
            .child(self.bar(&p, window, cx))
            .child(div().relative().flex_1().min_h_0().child(self.gate.clone()))
            // Files over the window: it takes them.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .window_corners(window)
                    .border_2()
                    .border_color(accent)
                    .opacity(0.)
                    .group_drag_over::<ExternalPaths>("add-window", |s| s.opacity(1.)),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, cx| {
                        window.defer(cx, move |window, cx| {
                            let _ = me.update(cx, |this, cx| this.follow(window, cx));
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
            .child(crate::smooth::layer())
    }
}
