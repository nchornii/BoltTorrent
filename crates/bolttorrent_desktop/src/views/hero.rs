//! The row of tiles at the top of a tab (Tablo; it took the hero's place), 158 px high.
//!
//! The first tile is the tab's speed in big figures over half an hour of traffic (or as much as
//! its button says, up to a month: `ChartSpan`) in solid columns, with the engine's events riding over them as signs (▲ ✓ ! ✕, round 13 «Знаки»: a
//! click opens the journal at the event) and the brush that picks a stretch (drag, or ← → with
//! Shift). Then three small tiles, each with one answer (`tablo::glance`): Intake shows the upload
//! over the same time, when the queue is done, and what the last seven days brought; Air the
//! adapter, the copies given away and its seven days.
//!
//! The columns are painted on a canvas; the marks, the band, the tip and the bubble are absolute
//! elements over it, placed in the pixels of the canvas as it was last painted. When the width
//! changes the canvas asks for one more frame, so both agree again.
//!
//! The tiles are the user's to arrange (`layout::TabloLayout`): a tile's title is a handle that
//! drags it to another place in the row, a right click on it hides it or the whole row. In a low
//! window they fold to one line by themselves (`folded`), so the list keeps its rows; Ctrl+H folds
//! and unfolds them by hand.
//!
//! In `hero/`: `chart` (the seconds, the columns, their paint), `marks`, `bubble`, `menus`, `tile` (what a
//! tile is made of), `folded` (the row as one line).

mod folded;
mod chart;
mod marks;
mod bubble;
mod tile;
mod tiles;
mod menus;
#[cfg(test)]
mod tests;

use crate::theme::{KeyStop as _, Words as _};
use std::{cell::Cell, rc::Rc, time::UNIX_EPOCH};

use gpui_kit::component::menu::PopupMenu;
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, Context, DismissEvent, DispatchPhase, Div, DragMoveEvent,
    Entity, FocusHandle, Focusable as _, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Pixels, Point, Render, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, anchored, canvas, deferred, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{
        AfterDone, ChartSpan, EngineEvent, EventKind, History, IntakeLink, Kind, Link, Snapshot,
        StateName, WindowShare,
    },
    app::CloseTop,
    format::{bytes, clock, day_month_whole, duration, local, speed, speed_parts, weekday_short},
    i18n::{L, Lf, count, plural},
    layout::Tile,
    miles::{Place, left_to, mile},
    model::{AppModel, Brush, SettingsSection},
    model_chart::{ChartAt, span_name, span_short},
    motion,
    present::{EventTone, after_colon, engine_text, event_for, event_text, event_tone},
    theme::{self, Palette},
    views::{
        dialogs::tip,
        drag,
        tablo::{
            anim,
            figure::{figure, split_sign, with_unit},
            meters::{self, Snap},
            figures_width,
            glance::{self, Queue},
            text_width,
        },
    },
};

use chart::{
    Axis, ChartNow, Counted, bars_h, chart_h, columns, stretch, FIRST_WIDTH, MARKS_H, PITCH,
};
pub(crate) use chart::{moment, since};
use marks::{event_mark, mark_side, signs, MARK_DISC, MARK_FAR};
use bubble::bubble;
use tiles::{AdapterInfo, Copies, Kit, QueueNow, Today, Upload};
pub(in crate::views) use tile::{readout, tile};
use tile::{first_that_fits, readout_width, small_room, tile_foot, tile_head};
use menus::{TileMove, after_label, kind_switch};

/// The height of a tile's title, which is its drag handle.
fn handle_h() -> f32 {
    (32. * k()).round()
}

/// The row's height, and its share of the design's height, which the parts inside follow.
fn h() -> f32 {
    theme::size::hero()
}
fn k() -> f32 {
    h() / theme::Fit::DESIGN.hero
}
/// The height of the row folded to one line.
pub fn folded_h() -> f32 {
    (48. * k()).round()
}
/// The three small tiles, and how wide they get in a wide window.
const TILE_W: f32 = 174.;
const TILE_MAX: f32 = 232.;
/// The speed tile at its narrowest, and the gap between tiles.
const SPEED_MIN: f32 = 250.;
const TILE_GAP: f32 = 10.;

/// The width of a small tile in a row `room` px wide: a wide window is shared out among all of
/// them, the chart does not take the whole of it.
fn small_w(room: f32) -> f32 {
    (room * 0.158).round().clamp(TILE_W, TILE_MAX)
}

/// The tiles of `order` that fit in a row `room` px wide (0: not measured yet, all of them).
/// The last small tiles give way first; the speed tile stays and takes the room they leave.
/// The user's arrangement is not changed: a wider window brings them back.
fn fitting(order: &[Tile], room: f32) -> Vec<Tile> {
    let mut out = order.to_vec();
    if room <= 0. {
        return out;
    }
    let need = |t: &Tile| if *t == Tile::Speed { SPEED_MIN } else { TILE_W };
    while out.len() > 1 {
        let total = out.iter().map(need).sum::<f32>() + TILE_GAP * (out.len() - 1) as f32;
        if total <= room + 0.5 {
            break;
        }
        match out.iter().rposition(|t| *t != Tile::Speed) {
            Some(i) => {
                out.remove(i);
            }
            None => break,
        }
    }
    out
}

/// Whether the row of tiles over a list `room` px wide shows the queue and what comes after it.
/// Folded to one line it does in any window.
pub fn queue_in_sight(m: &AppModel, room: f32) -> bool {
    let l = &m.prefs.layout.tablo;
    let order = l.tiles_of(Kind::Intake);
    l.hero && order.contains(&Tile::Queue) && (m.hero_compact() || fitting(&order, room).contains(&Tile::Queue))
}

/// Whether the tiles over a list `room` px wide tell both speeds of everything: the status bar
/// need not say them again.
pub fn speeds_in_sight(m: &AppModel, room: f32) -> bool {
    let l = &m.prefs.layout.tablo;
    let order = l.tiles_of(m.mode);
    let both = |shown: &[Tile]| shown.contains(&Tile::Speed) && shown.contains(&Tile::Upload);
    !m.stats_open && l.hero && both(&order) && (m.hero_compact() || both(&fitting(&order, room)))
}

/// The size of the big figure and of the small tiles' figures, and of their units.
fn big_size() -> f32 {
    (48. * k()).round()
}
fn small_size() -> f32 {
    (30. * k()).round()
}
/// The button of the chart's span without its words: the padding, the gap and the arrow.
const SPAN_REST: f32 = 7. + 3. + 12. + 5.;

fn now_unix() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn today_key() -> String {
    crate::clock::local().format("%Y-%m-%d").to_string()
}

/// "18.7 GB" as ("18.7", "GB").
pub(super) fn split_unit(s: String) -> (String, String) {
    match s.rsplit_once([' ', crate::format::NB]) {
        Some((n, u)) => (n.to_owned(), u.to_owned()),
        None => (s, String::new()),
    }
}

/// What Air's torrents give away now (before the first one-second sample).
fn air_speed(s: &Snapshot) -> u64 {
    s.torrents
        .iter()
        .filter(|t| t.kind == Kind::Air)
        .map(|t| t.up_bps)
        .sum()
}

/// The speed the tab is about: what comes in, or what Air sends.
fn speed_now(s: &Snapshot, mode: Kind) -> u64 {
    match (mode, s.sample) {
        (Kind::Air, Some(smp)) => smp.air_up,
        (Kind::Intake, Some(smp)) => smp.down,
        (Kind::Air, None) => air_speed(s),
        (Kind::Intake, None) => s.down_bps,
    }
}

/// A speed for a figure and its unit; a nought has a unit too.
fn parts_of(bps: u64) -> (String, String) {
    if bps > 0 { speed_parts(bps) } else { ("0".to_owned(), L("B/s", "Б/с").to_owned()) }
}

pub struct HeroView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    /// Where the chart canvas was last painted, in window pixels.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The row's width as last painted (0: not yet): a narrow one keeps the tiles that fit.
    row_w: Rc<Cell<f32>>,
    /// The end of the chart and its span, as last drawn.
    end: u64,
    span: ChartSpan,
    /// A drag in progress: where it started and where the pointer is, in chart pixels.
    drag: Option<(f32, f32)>,
    hover: Option<f32>,
    /// Keyboard: a cursor in seconds back from the end, and the anchor of a Shift selection.
    cursor: Option<u64>,
    anchor: Option<u64>,
    /// The event mark under the pointer (its time), whose label shows.
    hover_mark: Option<(u64, usize)>,
    /// The chart's column pitch rounded to the screen's pixels (set at every render).
    pitch: f32,
    /// Where a dragged tile would land: before (false) or after this one.
    tile_drop: Option<(Tile, bool)>,
    /// The tile dropped last, in which tab, and how many drops there were: it rises into its
    /// new place (once: another tab forgets it).
    settled: Option<(Tile, Kind, u32)>,
    drops: u32,
    /// A tile's menu (hide it, hide the row).
    menu: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
    /// The tile's menu on its way out, drawn as it was until its exit ends.
    menu_gone: Option<(Entity<PopupMenu>, Point<Pixels>)>,
    /// Where the focus was before the tile's menu took it; Esc gives it back.
    menu_back: Option<FocusHandle>,
    /// Where the button of the chart's span was last drawn (its menu hangs from it), and
    /// whether that menu is the one open.
    span_at: Rc<Cell<Bounds<Pixels>>>,
    span_open: bool,
}

impl HeroView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: cx.focus_handle().tab_stop(true).tab_index(0),
            bounds: Rc::new(Cell::new(Bounds::default())),
            row_w: Rc::new(Cell::new(0.)),
            end: now_unix(),
            span: ChartSpan::default(),
            drag: None,
            hover: None,
            cursor: None,
            anchor: None,
            hover_mark: None,
            pitch: PITCH,
            tile_drop: None,
            settled: None,
            drops: 0,
            menu: None,
            menu_gone: None,
            menu_back: None,
            span_at: Rc::new(Cell::new(Bounds::default())),
            span_open: false,
        }
    }

    // ---- the tiles' arrangement ------------------------------------------------------------

    fn width(&self) -> f32 {
        let w = self.bounds.get().size.width.as_f32();
        if w > 1. { w } else { FIRST_WIDTH }
    }

    /// The columns that fit the chart, and the width they take.
    fn grid(&self) -> (usize, f32) {
        let n = ((self.width() / self.pitch).floor() as usize).max(12);
        (n, n as f32 * self.pitch)
    }

    fn axis(&self) -> Axis {
        Axis::new(self.span, self.end, self.grid().1)
    }

    fn local_x(&self, x: Pixels) -> f32 {
        (x - self.bounds.get().origin.x).as_f32()
    }

    fn mouse_move(&mut self, x: f32, inside: bool, cx: &mut Context<Self>) {
        if let Some((x0, _)) = self.drag {
            self.drag = Some((x0, x));
            cx.notify();
            return;
        }
        let hover = (inside && !self.model.read(cx).modal_open()).then_some(x);
        if hover != self.hover {
            self.hover = hover;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some((x0, _)) = self.drag.take() else {
            return;
        };
        let (a, b) = (x0.min(x), x0.max(x));
        let axis = self.axis();
        let brush = (b - a >= 6.).then(|| axis.brush(axis.t_of(a), axis.t_of(b)));
        self.model.update(cx, |m, cx| m.set_brush(brush, cx));
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = e.keystroke.key.as_str();
        let all = self.span.secs();
        // A minute and five of the half hour, and as far on the longer charts.
        let step = if k == "pageup" || k == "pagedown" {
            all / 6
        } else {
            all / 30
        };
        let cur = self.cursor.unwrap_or(0);
        let next = match k {
            "left" | "pageup" => (cur + step).min(all - 1),
            "right" | "pagedown" => cur.saturating_sub(step),
            "home" => all - 1,
            "end" => 0,
            _ => return,
        };
        cx.stop_propagation();
        if e.keystroke.modifiers.shift {
            let a = self.anchor.unwrap_or(cur);
            self.anchor = Some(a);
            let from = self.end.saturating_sub(a.max(next));
            let to = self.end.saturating_sub(a.min(next));
            if to - from >= all / 60 {
                let brush = self.axis().brush(from, to);
                self.model
                    .update(cx, |m, cx| m.set_brush(Some(brush), cx));
            }
        } else {
            self.anchor = None;
        }
        self.cursor = Some(next);
        cx.notify();
    }

    /// The speed tile: the big figure, how much time the chart shows, and the chart.
    fn speed_tile(&self, now: ChartNow, kit: &Kit, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (p, w, span) = (kit.p, self.width(), self.span);
        let m = self.model.read(cx);
        let mode = m.mode;
        // One list with Air on: a switch in the speed tile tells what the tiles speak of.
        let switch = m.merged() && m.air_on();
        let snap = m.snap.as_deref();
        let value = snap.map_or(0, |s| speed_now(s, mode));
        let (num, unit) = parts_of(value);
        let session_down = (mode == Kind::Intake && !snap.is_some_and(|s| s.intake_link.is_up()))
            .then(|| match snap.map(|s| &s.intake_link) {
                Some(IntakeLink::Error { reason }) => Lf!(
                    "The download session stopped: {reason}. BoltTorrent retries by itself.",
                    "Сессия загрузок остановилась: {reason}. BoltTorrent повторит сам.",
                    // The engine's reason in the reader's words, after the colon.
                    reason = after_colon(&engine_text(reason)),
                ),
                _ => match snap.and_then(|s| s.startup.as_ref()) {
                    Some(st) => crate::present::startup_text(st),
                    None => L("Starting the download session…", "Запускаем сессию загрузок…")
                        .to_owned(),
                },
            });
        let big = figure(
            "hero-led",
            &num,
            big_size(),
            if value > 0 { p.text } else { p.faint },
            window,
            cx,
        );
        let fastest = now.fastest;
        let chart = self.chart(now, &p, cx);
        let title = if mode == Kind::Air {
            L("Upload", "Отдача")
        } else {
            L("Download", "Приём")
        };
        // Beside the title: whole or not at all. The chart below is as wide as this line.
        let mut beside = w - text_width(window, title, theme::fs(12.5), FontWeight::SEMIBOLD) - 16.;
        let caption = if self.cursor.is_some() {
            let hint = L(
                "← → time · Shift to select · Esc to clear",
                "← → время · Shift — выделить · Esc — снять",
            );
            let clear = L("Esc to clear", "Esc — снять");
            Some(first_that_fits(window, &[hint, clear], 11.5, FontWeight::NORMAL, beside).to_owned())
        } else {
            // The last pixels are the layout's rounding.
            beside -= 8. + 3. + SPAN_REST + text_width(window, span_short(span), theme::fs(11.5), FontWeight::NORMAL);
            fastest
                .map(|b| Lf!("peak {speed}", "пик {speed}", speed = speed(b)))
                .filter(|c| figures_width(window, c, theme::fs(11.5), FontWeight::NORMAL) <= beside)
        };
        let span_button = self.cursor.is_none().then(|| self.span_button(span, &p, cx));
        tile(&p)
            .flex_1()
            .min_w(px(250.))
            .child(
                tile_head(title, None, true, &p)
                .children(span_button)
                .children(caption.map(|text| {
                    div()
                        .text_size(theme::fs(11.5))
                        .text_color(p.text_3)
                        .truncate()
                        .child(text)
                })),
            )
            .child(
                div()
                    .row(10.)
                    .child(readout(big, unit, big_size(), &p))
                    .when(switch, |d| {
                        d.child(div().flex_1()).child(kind_switch(mode, &p, cx))
                    }),
            )
            .child(div().flex_1())
            .child(match session_down {
                Some(msg) => div()
                    .h(px(chart_h()))
                    .flex()
                    .items_end()
                    .text_size(theme::fs(12.))
                    .text_color(p.red)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(msg)
                    .into_any_element(),
                None => chart.into_any_element(),
            })
            // Tab is on the chart: ← and → walk along it, and then its cursor shows where.
            .children(
                theme::list_wash(
                    self.focus.is_focused(window) && window.last_input_was_keyboard() && self.cursor.is_none(),
                )
                .map(|d| d.rounded(theme::r(16.))),
            )
    }
}

/// The press became a drag: the pointer went further than a click lets it.
fn dragged(e: &ClickEvent) -> bool {
    match e {
        ClickEvent::Mouse(m) => {
            let by = m.up.position - m.down.position;
            by.x.as_f32().abs() > 4. || by.y.as_f32().abs() > 4.
        }
        _ => false,
    }
}

impl Render for HeroView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("hero");
        let p = theme::colors(cx);
        self.pitch = meters::whole_px(PITCH, window.scale_factor());
        if !self.focus.is_focused(window) {
            self.cursor = None;
            self.anchor = None;
        }
        // The tile's menu drops in at the pointer and leaves the same way.
        let menu_v = anim::pop(window, cx, "hero-tile-menu", self.menu.is_some());
        if menu_v.is_none() {
            self.menu_gone = None;
        }
        if self.model.read(cx).hero_compact() {
            return self.folded(menu_v, window, cx);
        }
        if !cx.has_active_drag() {
            self.tile_drop = None;
        }
        // A dropped tile rises once, in its own tab; coming back to it later it is just there.
        let mode_now = self.model.read(cx).mode;
        let unset = self.model.read(cx).needs_adapter();
        if self.settled.is_some_and(|(_, k, _)| k != mode_now) {
            self.settled = None;
        }
        // The brush's bubble rises in when a stretch is picked with the pointer; picked from
        // the keyboard it is simply there.
        let bubbled = {
            let m = self.model.read(cx);
            m.brush.is_some() && m.history_of(m.chart_span()).is_some() && self.drag.is_none()
        };
        let bubble_v = motion::tween_unless(
            window,
            cx,
            "hero-bubble",
            if bubbled { 1. } else { 0. },
            motion::POP_IN,
            self.cursor.is_some(),
        );
        let m = self.model.read(cx);
        let mode = m.mode;
        // The user's tiles of this tab; without the speed tile the others share its room.
        let order = m.prefs.layout.tablo.tiles_of(mode);
        let stretch = !order.contains(&Tile::Speed);
        let span = m.chart_span();
        let end = m.history_of(span).map_or_else(now_unix, |h| h.end_unix);
        (self.span, self.end) = (span, end);
        let kit = Kit {
            p,
            small: if stretch { TILE_W } else { small_w(self.row_w.get()) },
            stretch,
            off: p.text.opacity(if p.dark { 0.055 } else { 0.07 }),
        };

        let now = self.chart_now(kit.off, bubble_v, window, cx);
        let speed = self.speed_tile(now, &kit, window, cx).into_any_element();
        let today = Today::of(self.model.read(cx)).tile(&kit, window, cx);
        let mut els = vec![(Tile::Speed, speed), (Tile::Today, today)];
        match mode {
            Kind::Intake => {
                let up = Upload::of(self.model.read(cx), kit.small, self.pitch, end);
                els.push((Tile::Upload, up.tile(&kit, window, cx)));
                let queue = QueueNow::of(self.model.read(cx));
                els.push((Tile::Queue, queue.tile(&kit, self.menu.is_none(), window, cx)));
            }
            Kind::Air => {
                let adapter = AdapterInfo::of(self.model.read(cx));
                els.push((Tile::Adapter, adapter.tile(&kit, unset, window, cx)));
                let copies = Copies::of(self.model.read(cx));
                els.push((Tile::Copies, copies.tile(&kit, window, cx)));
            }
        }

        // The tiles in the user's order.
        let mut placed = Vec::new();
        for t in fitting(&order, self.row_w.get()).iter() {
            if let Some(pos) = els.iter().position(|(x, _)| x == t) {
                let (_, el) = els.swap_remove(pos);
                placed.push(self.place_tile(*t, el, stretch, cx));
            }
        }
        let menu = self.menu_layer(menu_v);
        // The row's width, measured as it is painted: when it changes, the tiles that fit are
        // counted again on the next frame.
        let row_cell = self.row_w.clone();
        let row_weak = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, window, _| {
                let w = bounds.size.width.as_f32();
                if (row_cell.get() - w).abs() > 0.5 {
                    row_cell.set(w);
                    window.on_next_frame(move |_, cx| {
                        let _ = row_weak.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, (), _, _| {},
        )
        .cover();
        div()
            .id("hero")
            .track_focus(&self.focus)
            .relative()
            .flex()
            .gap(px(TILE_GAP))
            .h(px(h()))
            .w_full()
            .flex_shrink_0()
            .font_features(theme::tnum())
            .child(measure)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key(e, cx)))
            .on_action(cx.listener(|this, _: &CloseTop, window, cx| {
                if this.close_menu(window, cx) {
                    return;
                }
                let brushed = this.model.read(cx).brush.is_some();
                if brushed || this.anchor.is_some() {
                    this.anchor = None;
                    this.model.update(cx, |m, cx| m.set_brush(None, cx));
                    cx.notify();
                } else {
                    cx.propagate();
                }
            }))
            .on_drop(cx.listener(|this, m: &TileMove, _, cx| this.drop_tile(m.0, cx)))
            .children(placed)
            .children(menu)
            .into_any_element()
    }
}
