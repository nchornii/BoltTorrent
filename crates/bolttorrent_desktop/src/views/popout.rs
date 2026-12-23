//! Panels in windows of their own («перемещать окна»): Statistics and the details of the
//! selected torrent can leave the main window, as the mini window does. Each remembers its
//! place and size and whether it was open (`layout::Windows`) and opens again at the next
//! start; its × (or «Вернуть в окно») brings the panel back into the main window.
//!
//! Statistics hosts a `StatsView` of its own. The details host a `DetailsView` drawn as
//! Classic's pane in either look: its tabs are `AppModel::pane_tab`, its torrent the one
//! selected in the main window. While a panel is out, the main window asks it to come forward
//! instead of showing the panel itself (`model::RaisePanel`).
//!
//! The windows go with the main one: into the tray, out of it, and out of sight under the lock
//! (`sync`).

use std::collections::{HashMap, HashSet};

use gpui_kit::component::TitleBar;
use gpui_kit::{
    AnyView, AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, FocusHandle,
    FontWeight, Global, InteractiveElement as _, IntoElement, ParentElement as _, Point, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, div,
    prelude::FluentBuilder as _, px, size,
};

use crate::theme::{KeyStop as _, Words as _, TextFont as _};
use crate::{
    brand,
    chrome::{self, Corners as _},
    i18n::{L, Lang, lang},
    layout::Panel,
    model::{AppModel, PaneTab, RaisePanel},
    sys,
    theme::{self, Palette},
    views::{
        classic,
        details::DetailsView,
        dialogs::tip,
        stats::StatsView,
    },
};

struct Popouts {
    model: Entity<AppModel>,
    offscreen: bool,
    open: HashMap<Panel, Pop>,
    /// Asked for, and GPUI is still making their windows.
    opening: HashSet<Panel>,
    /// They are out of sight now, with the main window or under the lock.
    away: bool,
    /// Those of the last run still wait for the main window to come up.
    waiting: bool,
    _subs: Vec<Subscription>,
}

#[derive(Clone, Copy)]
struct Pop {
    window: AnyWindowHandle,
    target: Option<sys::WindowTarget>,
}

impl Global for Popouts {}

/// The title of a panel's window.
fn title(panel: Panel) -> &'static str {
    match panel {
        Panel::Stats => L("Statistics · BoltTorrent", "Статистика · BoltTorrent"),
        Panel::Details => L("Details · BoltTorrent", "Подробности · BoltTorrent"),
    }
}

pub fn default_size(panel: Panel) -> (f32, f32) {
    match panel {
        Panel::Stats => (1000., 720.),
        Panel::Details => (720., 560.),
    }
}

pub fn min_size(panel: Panel) -> (f32, f32) {
    match panel {
        Panel::Stats => (720., 520.),
        Panel::Details => (480., 360.),
    }
}

/// Wires the panels' windows to the main one: they come forward when the main window asks,
/// and close with it (keeping the note that they were open, so the next start opens them).
pub fn init(cx: &mut App, model: Entity<AppModel>, offscreen: bool) {
    let raise = cx.subscribe(&model, |_, ev: &RaisePanel, cx| raise(cx, ev.0));
    let closed = cx.on_window_closed(move |cx, id| {
        if super::mini::main_window(cx).is_some_and(|main| main.window_id() == id) {
            close_all_quietly(cx);
        }
    });
    // The lock, and the main window coming up.
    let follow = cx.observe(&model, |_, cx| sync(cx));
    let away = model.read(cx).win.locked;
    cx.set_global(Popouts {
        model,
        offscreen,
        open: HashMap::new(),
        opening: HashSet::new(),
        away,
        waiting: false,
        _subs: vec![raise, closed, follow],
    });
}

/// Brings the panels' windows (and, for the lock, the mini window) in line with the main one:
/// out of sight while it is in the tray or locked, back when it is back. They take no focus.
pub fn sync(cx: &mut App) {
    super::mini::sync_lock(cx);
    let Some(s) = cx.try_global::<Popouts>() else {
        return;
    };
    let m = s.model.read(cx);
    let shown = m.shown;
    let away = m.win.locked || (!s.offscreen && sys::main_in_tray());
    if away != s.away {
        let s = cx.global_mut::<Popouts>();
        s.away = away;
        // On Linux no program can hide its window: they go, and come back after the lock.
        #[cfg(target_os = "linux")]
        {
            s.waiting |= !s.open.is_empty();
            if away && !s.offscreen {
                close_all_quietly(cx);
            }
        }
        let s = cx.global_mut::<Popouts>();
        let targets: Vec<_> = s.open.values().filter_map(|p| p.target).collect();
        if !s.offscreen && !targets.is_empty() {
            // Outside the update: Windows calls the windows back at once.
            cx.spawn(async move |_| {
                for t in targets {
                    sys::set_window_shown(t, !away);
                }
            })
            .detach();
        }
    }
    let s = cx.global_mut::<Popouts>();
    if s.waiting && shown && !away {
        s.waiting = false;
        restore(cx);
    }
    note_up(cx);
}

/// Tells the model whether a panel is on screen outside the main window: someone may be looking
/// at it (`AppModel::update_alone`).
fn note_up(cx: &mut App) {
    let s = cx.global::<Popouts>();
    let (model, up) = (s.model.clone(), !s.open.is_empty() && !s.away);
    if model.read(cx).win.panels_up != up {
        model.update(cx, |m, _| m.win.panels_up = up);
    }
}

/// `restore` as soon as the main window is on screen: not while it starts in the tray or
/// minimised, nor under the lock.
pub fn restore_with_main(cx: &mut App) {
    if cx.has_global::<Popouts>() {
        cx.global_mut::<Popouts>().waiting = true;
        sync(cx);
    }
}

/// The display a saved place is on: the one noted with it, or, in a file from before that was
/// kept, the one its middle is on. GPUI drops a place that is not on the display it is given.
fn display_of(
    display: Option<&str>,
    bounds: Bounds<gpui_kit::Pixels>,
    cx: &App,
) -> Option<gpui_kit::DisplayId> {
    let all = cx.displays();
    match display {
        Some(want) => all
            .iter()
            .find(|d| d.uuid().ok().is_some_and(|u| u.to_string() == want)),
        None => all.iter().find(|d| d.bounds().contains(&bounds.center())),
    }
    .map(|d| d.id())
}

pub fn is_open(cx: &App, panel: Panel) -> bool {
    cx.try_global::<Popouts>()
        .is_some_and(|s| s.open.contains_key(&panel))
}

/// The windows that were open when the app last closed open again, beside the main one, which
/// keeps the focus.
fn restore(cx: &mut App) {
    let Some(s) = cx.try_global::<Popouts>() else {
        return;
    };
    let model = s.model.clone();
    let w = model.read(cx).prefs.layout.windows.clone();
    for panel in [Panel::Stats, Panel::Details] {
        if !w.get(panel).open {
            continue;
        }
        let opening = open_as(cx, panel, false);
        let model = model.clone();
        cx.spawn(async move |cx| {
            if let Err(e) = opening.await {
                tracing::warn!("Could not open a panel's window: {e:#}");
                // Back in the main window, or it would never show.
                model.update(cx, |m, cx| {
                    m.edit_layout(|l| l.windows.get_mut(panel).open = false, cx)
                });
            }
        })
        .detach();
    }
}

/// Opens a panel in its own window (or brings the open one forward). GPUI makes the window after
/// this returns: the task ends once the panel is in it.
pub fn open(cx: &mut App, panel: Panel) -> Task<anyhow::Result<Option<sys::WindowTarget>>> {
    open_as(cx, panel, true)
}

/// `open`, for a menu or a button: nobody waits for the window.
pub fn take_out(cx: &mut App, panel: Panel) {
    let opening = open(cx, panel);
    cx.spawn(async move |_| {
        if let Err(e) = opening.await {
            tracing::warn!("Could not open a panel's window: {e:#}");
        }
    })
    .detach();
}

fn open_as(
    cx: &mut App,
    panel: Panel,
    focus: bool,
) -> Task<anyhow::Result<Option<sys::WindowTarget>>> {
    let Some(state) = cx.try_global::<Popouts>() else {
        return Task::ready(Ok(None));
    };
    if state.open.contains_key(&panel) {
        raise(cx, panel);
        return Task::ready(Ok(None));
    }
    if state.opening.contains(&panel) {
        return Task::ready(Ok(None));
    }
    let model = state.model.clone();
    let offscreen = state.offscreen;
    let place = model.read(cx).prefs.layout.windows.get(panel).clone();
    let (w, h) = chrome::with_frame(default_size(panel));
    let (display_id, bounds) = place
        .bounds
        .filter(|_| !offscreen)
        .map(|[x, y, w, h]| Bounds::new(Point::new(px(x), px(y)), size(px(w), px(h))))
        .and_then(|b| Some((Some(display_of(place.display.as_deref(), b, cx)?), b)))
        // A place on a screen that is no longer there opens in the middle of the main one.
        .unwrap_or_else(|| {
            let id = cx.primary_display().map(|d| d.id());
            (id, Bounds::centered(id, size(px(w), px(h)), cx))
        });
    let (min_w, min_h) = min_size(panel);
    let options = WindowOptions {
        display_id,
        show: !offscreen,
        focus: focus && !offscreen,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_background: WindowBackgroundAppearance::Opaque,
        titlebar: Some(TitlebarOptions {
            title: Some(title(panel).into()),
            traffic_light_position: Some(chrome::lights(crate::theme::Fit::DESIGN.classic_title)),
            ..TitleBar::title_bar_options()
        }),
        window_min_size: Some(size(px(min_w), px(min_h))),
        window_decorations: chrome::decorations(),
        ..TitleBar::window_options()
    };
    cx.global_mut::<Popouts>().opening.insert(panel);
    let opening = cx.open_window(options, move |window, cx| {
        chrome::on_close(window, cx, move |_, cx| {
            cx.defer(move |cx| close(cx, panel));
            false
        });
        let view = cx.new(|cx| PopView::new(model, panel, offscreen, window, cx));
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
        cx.new(|cx| {
            let root = gpui_kit::base::Root::new(view, window, cx);
            // Round corners (`chrome::Corners`): the root's own ground would fill them.
            if cfg!(target_os = "linux") { root.bg(gpui_kit::transparent_black()) } else { root }
        })
    });
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| {
            cx.global_mut::<Popouts>().opening.remove(&panel);
            Ok(moved_out(cx, panel, opened?.into()))
        })
    })
}

/// A panel's window is there: the panel leaves the main one.
fn moved_out(cx: &mut App, panel: Panel, any: AnyWindowHandle) -> Option<sys::WindowTarget> {
    let target = any
        .update(cx, |_, window, _| sys::window_target(window))
        .ok()
        .flatten();
    let pop = Pop {
        window: any,
        target,
    };
    let state = cx.global_mut::<Popouts>();
    state.open.insert(panel, pop);
    let (model, offscreen, away) = (state.model.clone(), state.offscreen, state.away);
    note_up(cx);
    model.update(cx, |m, cx| {
        match panel {
            Panel::Stats => m.close_stats(cx),
            Panel::Details => {
                if m.details.is_some() {
                    m.open_details(None, None, cx);
                }
                m.fold_pane(false, cx);
            }
        }
        if !offscreen {
            m.edit_layout(|l| l.windows.get_mut(panel).open = true, cx);
        }
    });
    if !offscreen && let Some(t) = target {
        sys::round_window_corners(t);
        if away {
            // The lock came, or the main window left, while this one was being made.
            cx.spawn(async move |_| sys::set_window_shown(t, false)).detach();
        }
    }
    target
}

/// Closes a panel's window: the panel comes back into the main window.
pub fn close(cx: &mut App, panel: Panel) {
    if !cx.has_global::<Popouts>() {
        return;
    }
    let state = cx.global_mut::<Popouts>();
    let Some(pop) = state.open.remove(&panel) else {
        return;
    };
    let (model, offscreen) = (state.model.clone(), state.offscreen);
    let _ = pop.window.update(cx, |_, window, _| window.remove_window());
    note_up(cx);
    if !offscreen {
        model.update(cx, |m, cx| {
            m.edit_layout(|l| l.windows.get_mut(panel).open = false, cx)
        });
    }
}

pub fn toggle(cx: &mut App, panel: Panel) {
    if is_open(cx, panel) {
        close(cx, panel);
    } else {
        take_out(cx, panel);
    }
}

/// The button in a panel's header that takes it out into a window of its own.
pub fn button(id: &'static str, panel: Panel, p: &Palette) -> gpui_kit::Stateful<gpui_kit::Div> {
    let (hover, press, lit) = (p.raise_2, p.raise_3, p.text);
    div()
        .id(id)
        .flex_shrink_0()
        .size(px(26.))
        .rounded(theme::r(6.))
        .middle()
        .text_color(p.text_3)
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.bg(hover).text_color(lit))
        .active(move |s| s.bg(press))
        .child(theme::svg_icon_inherit("external-link", 16.))
        .tooltip(tip(match panel {
            Panel::Stats => L(
                "Statistics in a window of their own",
                "Статистика в отдельном окне",
            ),
            Panel::Details => L(
                "Details in a window of their own",
                "Подробности в отдельном окне",
            ),
        }))
        .on_click(move |_, _, cx| cx.defer(move |cx| toggle(cx, panel)))
}

/// The main window went: its panels go with it, still marked open for the next start.
fn close_all_quietly(cx: &mut App) {
    if !cx.has_global::<Popouts>() {
        return;
    }
    let state = cx.global_mut::<Popouts>();
    let open: Vec<AnyWindowHandle> = state.open.drain().map(|(_, p)| p.window).collect();
    for h in open {
        let _ = h.update(cx, |_, window, _| window.remove_window());
    }
}

/// Brings a panel's window forward (not in checks off screen: they never take the focus).
fn raise(cx: &mut App, panel: Panel) {
    let Some(state) = cx.try_global::<Popouts>() else {
        return;
    };
    if state.offscreen || state.away {
        return;
    }
    if let Some(p) = state.open.get(&panel).copied() {
        let _ = p.window.update(cx, |_, window, _| window.activate_window());
    }
}

/// The root of a panel's window: a title bar to move it by, and the panel.
struct PopView {
    model: Entity<AppModel>,
    panel: Panel,
    body: AnyView,
    /// The details shown (the details' window): its file list gives the Files tab its count.
    details: Option<Entity<DetailsView>>,
    /// The Statistics shown (the Statistics' window).
    stats: Option<Entity<StatsView>>,
    focus: FocusHandle,
    /// The language of the window's title.
    lang: Lang,
    _subs: Vec<Subscription>,
}

impl PopView {
    fn new(
        model: Entity<AppModel>,
        panel: Panel,
        offscreen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subs = vec![cx.observe(&model, |_, _, cx| cx.notify())];
        if !offscreen {
            subs.push(cx.observe_window_bounds(window, |this, window, cx| {
                let b = window.window_bounds().get_bounds();
                let saved = [
                    b.origin.x.as_f32(),
                    b.origin.y.as_f32(),
                    b.size.width.as_f32(),
                    b.size.height.as_f32(),
                ];
                let display = window
                    .display(cx)
                    .and_then(|d| d.uuid().ok())
                    .map(|u| u.to_string());
                let panel = this.panel;
                this.model.update(cx, |m, cx| {
                    m.edit_layout(
                        |l| {
                            let w = l.windows.get_mut(panel);
                            w.bounds = Some(saved);
                            w.display = display;
                        },
                        cx,
                    );
                });
            }));
        }
        let mut stats = None;
        let (body, details): (AnyView, Option<Entity<DetailsView>>) = match panel {
            Panel::Stats => {
                let s = cx.new(|cx| {
                    let mut s = StatsView::new(model.clone(), cx);
                    s.docked = false;
                    if offscreen {
                        s.off_screen(cx);
                    }
                    s
                });
                stats = Some(s.clone());
                (s.into(), None)
            }
            Panel::Details => {
                let d = cx.new(|cx| {
                    let mut d = DetailsView::new(model.clone(), cx);
                    d.always_docked = true;
                    d
                });
                // The tabs' counts follow what the details load (the file list).
                subs.push(cx.observe(&d, |_, _, cx| cx.notify()));
                // Minimized, nobody sees them: their loads wait.
                let seen = d.clone();
                subs.push(window.observe_window_visibility(move |v, _, cx| {
                    seen.update(cx, |d, cx| d.set_own_shown(offscreen || v.is_visible(), cx));
                }));
                (d.clone().into(), Some(d))
            }
        };
        Self {
            model,
            panel,
            body,
            details,
            stats,
            focus: cx.focus_handle(),
            lang: lang(),
            _subs: subs,
        }
    }

    /// The count a tab shows after its name, as in Classic's docked pane: trackers, connected
    /// peers, files, HTTP sources.
    fn tab_count(&self, tab: PaneTab, cx: &App) -> Option<usize> {
        let m = self.model.read(cx);
        let t = m.selected.get(m.mode).as_deref().and_then(|h| m.torrent(h))?;
        match tab {
            PaneTab::Trackers => Some(t.trackers.len()),
            PaneTab::Peers => Some(t.peers_connected as usize),
            PaneTab::Files => self
                .details
                .as_ref()
                .and_then(|d| d.read(cx).pane_files_count(&t.info_hash)),
            PaneTab::Sources if t.web_seeds > 0 => Some(t.web_seeds as usize),
            _ => None,
        }
        .filter(|n| *n > 0)
    }

    /// Classic's pane tabs, for the details' window.
    fn tabs(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let open = self.model.read(cx).pane_tab;
        // A small window (or a longer language) can't hold every name: the tabs other than
        // the open one keep their icons alone, with the name as a tooltip.
        let counts: Vec<Option<usize>> = PaneTab::ALL.iter().map(|t| self.tab_count(*t, cx)).collect();
        let need: f32 = 20.
            + PaneTab::ALL
                .iter()
                .zip(&counts)
                .map(|(t, n)| {
                    let w = classic::text_w_in(
                        window,
                        classic::tab_look(*t).1,
                        theme::fs(12.5).as_f32(),
                        FontWeight::MEDIUM,
                    );
                    let count = n.map_or(0., |n| {
                        6. + classic::text_w_in(
                            window,
                            &n.to_string(),
                            theme::fs(11.).as_f32(),
                            FontWeight::MEDIUM,
                        )
                    });
                    24. + theme::fs(14.).as_f32() + 6. + w + count + 2.
                })
                .sum::<f32>();
        let icons_only = need > chrome::room(window).width.as_f32();
        let mut strip = div()
            .flex_shrink_0()
            .h(px(classic::STRIP_H))
            .row(2.)
            .px(px(10.))
            .border_b_1()
            .border_color(p.line);
        for (tab, count) in PaneTab::ALL.into_iter().zip(counts) {
            let on = tab == open;
            let (icon, name) = classic::tab_look(tab);
            let (hover_bg, hover_fg, press_bg) = (p.raise_2, p.text, p.raise_3);
            let icon_only = icons_only && !on;
            strip = strip.child(
                div()
                    .id(SharedString::from(format!("pop-tab-{tab:?}")))
                    .flex_shrink_0()
                    .h(px(28.))
                    .px(px(if icon_only { 7. } else { 11. }))
                    .rounded(theme::r(7.))
                    .row(6.)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .border_1()
                    // One weight for every tab: the chosen one is told by its box and colour,
                    // so picking a tab never reflows the strip.
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if on { p.text } else { p.text_2 })
                    .key_stop()
                    .when(on, |d| d.bg(p.raise_2).border_color(p.line_2))
                    .when(!on, |d| {
                        d.border_color(gpui_kit::transparent_black())
                            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                            .active(move |s| s.bg(press_bg))
                    })
                    // The open tab's icon is filled.
                    .child(theme::svg_icon_inherit_as(icon, 16., on))
                    .when(!icon_only, |d| d.child(name))
                    .when(icon_only, |d| d.tooltip(tip(name)))
                    .when_some(count.filter(|_| !icon_only), |d, n| {
                        d.child(
                            div()
                                .text_size(theme::fs(11.))
                                .text_color(p.text_3)
                                .child(n.to_string()),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.set_pane_tab(tab, cx));
                    })),
            );
        }
        strip.into_any_element()
    }
}

impl Render for PopView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let panel = self.panel;
        if self.lang != lang() {
            self.lang = lang();
            window.set_window_title(title(panel));
        }
        let m = self.model.read(cx);
        let sub: Option<String> = match panel {
            Panel::Stats => None,
            Panel::Details => m
                .selected
                .get(m.mode)
                .as_deref()
                .and_then(|h| m.torrent(h))
                .map(|t| t.name.clone()),
        };
        // The torrent's name goes before the words of the button in a narrow window: the tooltip
        // has them.
        let words = chrome::room(window).width.as_f32() >= theme::fs(12.).as_f32() * 50. || sub.is_none();
        let (back_hover, back_press, back_lit) = (p.raise_2, p.raise_3, p.text);
        let back = div()
            .id("pop-back")
            .occlude()
            .flex_shrink_0()
            .h(px(28.))
            .px(px(10.))
            .mr(px(6.))
            .rounded(theme::r(7.))
            .row(6.)
            .text_size(theme::fs(12.))
            .text_color(p.text_2)
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(back_hover).text_color(back_lit))
            .active(move |s| s.bg(back_press))
            .child(theme::svg_icon_inherit("log-in", 16.))
            .when(words, |d| d.child(L("Back into the window", "Вернуть в окно")))
            .tooltip(tip(L(
                "Close this window and show the panel in the main one",
                "Закрыть это окно и показать панель в главном",
            )))
            .on_click(move |_, _, cx| cx.defer(move |cx| close(cx, panel)));
        chrome::sync(false, window, cx);
        let bar = div()
            .id("pop-title")
            .window_top(window)
            .h(px(crate::theme::Fit::DESIGN.classic_title))
            .flex_shrink_0()
            .flex()
            .items_center()
            .bg(p.bg_2)
            .border_b_1()
            .border_color(p.line)
            .child(
                div()
                    .id("pop-drag")
                    .rest()
                    .h_full()
                    .row(10.)
                    .pl(px(chrome::lead(14., window)))
                    .map(|d| chrome::drag(d, window, cx))
                    .child(brand::tile(20.))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(theme::fs(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(match panel {
                                Panel::Stats => L("Statistics", "Статистика"),
                                Panel::Details => L("Details", "Подробности"),
                            }),
                    )
                    .children(sub.map(|s| {
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::fs(12.))
                            .text_color(p.text_3)
                            .child(s)
                    })),
            )
            .child(back)
            .child(chrome::buttons(&p, window.is_maximized()));
        let body = match panel {
            Panel::Stats => div()
                .flex_1()
                .min_h_0()
                .col()
                .children(self.stats.as_ref().map(StatsView::page)),
            Panel::Details => div()
                .flex_1()
                .min_h_0()
                .col()
                .text_size(theme::fs(12.5))
                .child(self.tabs(&p, window, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(self.body.clone()),
                ),
        };
        div()
            .id("popout")
            .key_root()
            .track_focus(&self.focus)
            .size_full()
            .col()
            .bg(p.window_bg())
            .window_corners(window)
            .text_color(p.text)
            .text_font()
            // As in the main window: Statistics sets the figures of its columns itself, and its
            // big ones stand as letters do.
            .when(panel == Panel::Details, |d| d.font_features(theme::tnum()))
            .text_size(theme::fs(14.))
            .child(bar)
            .child(body)
            .children(self.stats.as_ref().map(|s| s.read(cx).trophies()))
            .child(crate::smooth::layer())
    }
}
