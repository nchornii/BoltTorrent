//! The row of tiles at the top of a tab (Tablo; it took the hero's place), 158 px high.
//!
//! The first tile is the tab's speed in big figures over half an hour of traffic (or as much as
//! its button says, up to a month: `ChartSpan`) in solid columns, with the engine's events riding over them as signs (▲ ✓ ! ✕, round 13 «Знаки»: a
//! click opens the journal at the event) and the brush that picks a stretch (drag, or ← → with
//! Shift). Then three small tiles: Intake shows upload, the queue and today; Air the
//! adapter, the copies given away and today.
//!
//! The columns are painted on a canvas; the marks, the band, the tip and the bubble are absolute
//! elements over it, placed in the pixels of the canvas as it was last painted. When the width
//! changes the canvas asks for one more frame, so both agree again.
//!
//! The tiles are the user's to arrange (`layout::TabloLayout`): a tile's title is a handle that
//! drags it to another place in the row, a right click on it hides it or the whole row.

use crate::theme::KeyStop as _;
use std::{
    cell::Cell,
    rc::Rc,
};
use web_time::UNIX_EPOCH;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, Context, DismissEvent, DispatchPhase, Div, DragMoveEvent, Entity,
    FocusHandle, Focusable as _, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, anchored, canvas, deferred, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{
        AfterDone, ChartSpan, EngineEvent, EventKind, History, IntakeLink, Kind, Link, Snapshot,
        StateName, WindowShare,
    },
    app::CloseTop,
    format::{NB, bytes, clock, duration, local, month_short, speed, speed_parts, weekday_short},
    i18n::{L, Lang, count, lang, plural},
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
            figures_width, text_width,
        },
    },
};

/// A tile being dragged to another place in the row.
#[derive(Clone, Copy)]
struct TileMove(Tile);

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
/// The height of the row in its compact form (Ctrl+H).
pub const COMPACT_H: f32 = 52.;
/// The chart: the pitch of its columns (a column and its gap), their height, and the band for
/// the event marks above them.
const PITCH: f32 = 6.3;
fn bars_h() -> f32 {
    (38. * k()).round()
}
const MARKS_H: f32 = 9.;
fn chart_h() -> f32 {
    MARKS_H + bars_h()
}
/// The chart's width before its first paint.
const FIRST_WIDTH: f32 = 320.;
/// The three small tiles.
const TILE_W: f32 = 174.;
/// The speed tile at its narrowest, and the gap between tiles.
const SPEED_MIN: f32 = 250.;
const TILE_GAP: f32 = 10.;

/// What the computer does once the queue is done, as the queue tile and its menu say it.
pub fn after_label(v: AfterDone) -> &'static str {
    match v {
        AfterDone::Nothing => L("Nothing", "Ничего"),
        AfterDone::Sleep => L("Sleep", "Сон"),
        AfterDone::Shutdown => L("Shut down", "Выключить"),
        AfterDone::Quit => L("Quit", "Выйти"),
    }
}

/// The same in the tile's menu, which has room to say whom quitting closes.
fn after_menu_label(v: AfterDone) -> &'static str {
    match v {
        AfterDone::Quit => L("Quit BoltTorrent", "Выйти из BoltTorrent"),
        _ => after_label(v),
    }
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
/// The size of the big figure and of the small tiles' figures, and of their units.
fn big_size() -> f32 {
    (48. * k()).round()
}
fn small_size() -> f32 {
    (30. * k()).round()
}
const UNIT: f32 = 13.;
/// The button of the chart's span without its words: the padding, the gap and the arrow.
const SPAN_REST: f32 = 7. + 3. + 12. + 5.;

/// The steps of the history a column of `n` shows, out of `total`.
fn steps_of(c: usize, n: usize, total: usize) -> std::ops::Range<usize> {
    let n = n.max(1);
    let a = c * total / n;
    a..((c + 1) * total / n).max(a + 1)
}

/// The speeds of `total` steps (the last of them are `vals`) in `n` columns, each an average
/// over the time BoltTorrent ran (`secs`); `None` where it did not, or before the history begins.
fn columns(vals: &[u64], secs: &[u32], total: usize, n: usize) -> Vec<Option<f64>> {
    // Steps before the history begins.
    let offset = total.saturating_sub(vals.len());
    (0..n.max(1))
        .map(|c| {
            let (mut sum, mut ran) = (0f64, 0u64);
            for i in steps_of(c, n, total) {
                let Some(j) = i.checked_sub(offset) else {
                    continue;
                };
                sum += vals.get(j).copied().unwrap_or(0) as f64;
                ran += u64::from(secs.get(j).copied().unwrap_or(0));
            }
            (ran > 0).then(|| sum / ran as f64)
        })
        .collect()
}

/// How high a column stands, 0..1 of the chart; any traffic shows (the paint gives it at least
/// two pixels).
fn level(v: Option<f64>, peak: f64) -> f32 {
    match v {
        Some(v) if v > 0. && peak > 0. => ((v / peak) as f32).clamp(0.001, 1.),
        _ => 0.,
    }
}

/// The stretches without an adapter, oldest first; the last one stays open to `now` while the
/// adapter is still gone.
fn lost_spans(events: &[EngineEvent], now: u64, up: bool) -> Vec<(u64, u64)> {
    let mut sorted: Vec<&EngineEvent> = events.iter().collect();
    sorted.sort_by_key(|e| e.at_unix);
    let mut out = Vec::new();
    let mut open: Option<u64> = None;
    for e in sorted {
        if e.kind == EventKind::AdapterLost && open.is_none() {
            open = Some(e.at_unix);
        }
        if e.kind == EventKind::AdapterBack
            && let Some(from) = open.take()
        {
            out.push((from, e.at_unix));
        }
    }
    if let Some(from) = open
        && !up
    {
        out.push((from, now));
    }
    out
}

/// A chart of a day and more: an event is a point on it, not a moment.
fn far(span: ChartSpan) -> bool {
    span.secs() >= ChartSpan::Day.secs()
}

/// On the chart of a day and more only a loss of the adapter this long has a mark: most are the
/// seconds a VPN takes to connect again.
const LONG_LOSS: u64 = 300;

/// The events each tab marks on its chart. The chart of a day and more leaves out what comes by
/// the dozen: the checks of every start, a tracker that does not answer.
fn marked(mode: Kind, span: ChartSpan, k: EventKind) -> bool {
    use EventKind::*;
    if far(span) && matches!(k, CheckDone | TrackerError) {
        return false;
    }
    match mode {
        Kind::Air => matches!(
            k,
            AdapterLost
                | PortFallback
                | SessionError
                | FirstCopy
                | TrackerError
                | CheckDone
                | TorrentError
        ),
        Kind::Intake => matches!(
            k,
            PortFallback | SessionError | DownloadDone | RatioReached | TorrentError
        ),
    }
}

fn tone_color(t: EventTone, p: &Palette) -> Hsla {
    match t {
        EventTone::Red => p.red,
        EventTone::Gray => p.text_2,
        EventTone::Green => p.k,
        EventTone::Blue => p.text,
        EventTone::Amber => p.amber,
    }
}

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

/// The last `n` days of `daily`, oldest first, as shares of the busiest one.
fn days(daily: &[crate::api::DayTotal], n: usize, up: bool) -> Vec<f32> {
    let today = crate::clock::local().date_naive();
    let vals: Vec<u64> = (0..n)
        .rev()
        .map(|back| {
            let key = (today - chrono::Duration::days(back as i64))
                .format("%Y-%m-%d")
                .to_string();
            daily
                .iter()
                .find(|d| d.date == key)
                .map_or(0, |d| if up { d.air_up() } else { d.down })
        })
        .collect();
    let top = vals.iter().copied().max().unwrap_or(0).max(1) as f32;
    vals.into_iter().map(|v| v as f32 / top).collect()
}

/// Since when, after "since": the clock today, else the day and the month ("00:04", "9 Dec" /
/// "9 дек"), as the rest of the window writes dates.
pub(crate) fn since(t: u64, now: u64) -> String {
    use chrono::Datelike as _;
    let (at, today) = (local(t), local(now));
    if at.date_naive() == today.date_naive() {
        clock(t, false)
    } else {
        let date = at.date_naive();
        format!("{}{NB}{}", date.day(), month_short(date))
    }
}

/// A moment as the chart says it: the clock, with the day where the chart has several.
fn moment(t: u64, span: ChartSpan, seconds: bool) -> String {
    match day_of(t, span) {
        Some(day) => format!("{day} {}", clock(t, false)),
        None => clock(t, seconds),
    }
}

/// The day of a moment for the charts longer than one: "Thu" in a week, "5 Dec," in a month.
fn day_of(t: u64, span: ChartSpan) -> Option<String> {
    use chrono::Datelike as _;
    let at = local(t);
    match span {
        ChartSpan::Week => {
            Some(weekday_short(at.weekday().num_days_from_sunday() as usize).to_owned())
        }
        ChartSpan::Month => {
            let date = at.date_naive();
            Some(format!("{}{NB}{},", date.day(), month_short(date)))
        }
        _ => None,
    }
}

/// A stretch of the chart: "14:02–14:08", "Thu 18:00–21:00", "Thu 18:00 – Fri 03:00".
fn stretch(from: u64, to: u64, span: ChartSpan) -> String {
    if day_of(from, span) == day_of(to, span) {
        format!("{}–{}", moment(from, span, false), clock(to, false))
    } else {
        format!("{} – {}", moment(from, span, false), moment(to, span, false))
    }
}

/// Where the seconds of the chart are: x of a time and the time under an x.
#[derive(Clone, Copy, Debug)]
struct Axis {
    start: u64,
    /// Seconds in a step of the history, and how many steps.
    step: u64,
    total: usize,
    w: f32,
}

impl Axis {
    /// The chart ends with the step `end` is in.
    fn new(span: ChartSpan, end: u64, w: f32) -> Self {
        let step = span.step();
        Axis {
            start: (end / step * step).saturating_sub(span.secs() - step),
            step,
            total: (span.secs() / step) as usize,
            w: w.max(1.),
        }
    }
    /// From the first second to the last one.
    fn secs(&self) -> f64 {
        (self.total as u64 * self.step - 1) as f64
    }
    fn x_of(&self, t: u64) -> f32 {
        ((t as f64 - self.start as f64) / self.secs()) as f32 * self.w
    }
    fn t_of(&self, x: f32) -> u64 {
        let x = x.clamp(0., self.w);
        self.start + (f64::from(x / self.w) * self.secs()).round() as u64
    }
    /// The step a time is in.
    fn step_of(&self, t: u64) -> usize {
        ((t.saturating_sub(self.start) / self.step) as usize).min(self.total - 1)
    }
    /// The first second of a column of `n`.
    fn column(&self, c: usize, n: usize) -> u64 {
        self.start + (c * self.total / n.max(1)) as u64 * self.step
    }
    /// A stretch between two times, in whole steps: what it says is what it counts.
    fn brush(&self, from: u64, to: u64) -> Brush {
        let cut = |t: u64| self.start + self.step_of(t) as u64 * self.step;
        Brush {
            from: cut(from),
            to: cut(to) + self.step - 1,
        }
    }
}

/// What the canvas paints.
struct Scene {
    cols: Vec<Option<f64>>,
    peak: f64,
    /// Nothing moved in the whole span.
    empty: bool,
    lost: Vec<bool>,
    hover: Option<usize>,
    /// The pitch of the columns, already whole device pixels.
    pitch: f32,
    on: Hsla,
    off: Hsla,
    hot: Hsla,
    red: Hsla,
}

/// The columns: one a pitch, two device pixels of air between them, a faint ghost of the full
/// height behind each (the board's panel). A stretch without the adapter is a red floor. Where
/// BoltTorrent was not running, and in a span with no traffic at all, only the floor of each
/// column shows: a row of full-height ghosts and nothing in them read as a chart at its top.
fn paint_columns(s: &Scene, bounds: Bounds<Pixels>, window: &mut Window) {
    let snap = Snap::new(window);
    let n = s.cols.len();
    let left = snap.edge(bounds.origin.x.as_f32());
    let top = bounds.origin.y.as_f32() + MARKS_H;
    let bottom = top + bars_h();
    let gap = 2. * snap.one();
    for (x, v) in s.cols.iter().enumerate() {
        let x0 = left + x as f32 * s.pitch;
        let x1 = x0 + s.pitch - gap;
        let r = [1.5, 1.5, 0., 0.];
        if s.lost.get(x).copied().unwrap_or(false) {
            snap.rect(window, [x0, top, x1, bottom], r, s.red.opacity(0.1));
            snap.rect(window, [x0, bottom - 2., x1, bottom], [0.; 4], s.red);
            continue;
        }
        if s.empty || v.is_none() {
            let floor = Hsla {
                a: (s.off.a * 2.).min(1.),
                ..s.off
            };
            snap.rect(window, [x0, bottom - 2., x1, bottom], [0.; 4], floor);
            continue;
        }
        snap.rect(window, [x0, top, x1, bottom], r, s.off);
        let l = level(*v, s.peak);
        if l <= 0. {
            continue;
        }
        let c = if s.hover == Some(x) {
            s.hot
        } else if x + 1 == n {
            s.on
        } else {
            s.on.opacity(s.on.a * 0.86)
        };
        let tall = (l * bars_h()).max(2.);
        snap.rect(window, [x0, bottom - tall, x1, bottom], r, c);
    }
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

    fn tile_drag_over(&mut self, t: Tile, ev: &DragMoveEvent<TileMove>, cx: &mut Context<Self>) {
        let b = ev.bounds;
        let at = ev.event.position;
        if !b.contains(&at) {
            return;
        }
        let after = at.x > b.center().x;
        if self.tile_drop != Some((t, after)) {
            self.tile_drop = Some((t, after));
            cx.notify();
        }
    }

    fn drop_tile(&mut self, moved: Tile, cx: &mut Context<Self>) {
        if let Some((target, after)) = self.tile_drop.take()
            && target != moved
        {
            let mode = self.model.read(cx).mode;
            self.model.update(cx, |m, cx| {
                m.edit_layout(|l| l.tablo.move_tile(moved, Some(target), after), cx)
            });
            self.drops += 1;
            self.settled = Some((moved, mode, self.drops));
        }
        cx.notify();
    }

    /// The choices of the chart's span, the current one ticked.
    fn span_items(mut menu: PopupMenu, model: &Entity<AppModel>, now: ChartSpan) -> PopupMenu {
        for span in ChartSpan::ALL {
            let m = model.clone();
            menu = menu.item(
                PopupMenuItem::new(span_name(span))
                    .checked(span == now)
                    .on_click(move |_, _, cx| {
                        m.update(cx, |m, cx| m.set_chart(ChartAt::Tile, Some(span), cx))
                    }),
            );
        }
        menu
    }

    /// The menu of the button «30 мин ⌄».
    fn span_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (model, now) = (self.model.clone(), self.model.read(cx).chart_span());
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            Self::span_items(menu, &model, now).min_w(px(148.))
        });
        let b = self.span_at.get();
        let at = gpui_kit::point(b.left(), b.bottom() + px(4.));
        self.show_menu(menu, at, window, cx);
        self.span_open = true;
    }

    /// «30 мин ⌄» in the speed tile's title: how much time the chart shows.
    fn span_button(&self, span: ChartSpan, p: &Palette, cx: &Context<Self>) -> AnyElement {
        // On paper the first raised ground is the tile's own white.
        let (rest, hover, press) = if p.dark {
            (p.raise, p.raise_2, p.raise_3)
        } else {
            (p.raise_2, p.raise_3, p.raise_3)
        };
        let open = self.span_open;
        let at = self.span_at.clone();
        div()
            .id("hero-span")
            .debug_selector(|| "hero-span".into())
            // The title under it drags the tile.
            .occlude()
            .relative()
            .flex_shrink_0()
            .h(theme::fs(20.))
            .pl(px(7.))
            .pr(px(SPAN_REST - 7. - 3. - 12.))
            .rounded(theme::r(6.))
            .flex()
            .items_center()
            .gap(px(3.))
            .text_size(theme::fs(11.5))
            .text_color(if open { p.text } else { p.text_2 })
            .bg(if open { hover } else { rest })
            .whitespace_nowrap()
            .cursor_pointer()
            .key_stop()
            .hover(|s| s.bg(hover).text_color(p.text))
            .active(|s| s.bg(press))
            .child(canvas(move |b, _, _| at.set(b), |_, (), _, _| {}).absolute().top_0().left_0().size_full())
            .child(span_short(span))
            .child(theme::svg_icon_inherit("chevron-down", 12.))
            // The hint would cover the menu it opens.
            .when(self.menu.is_none(), |d| {
                d.tooltip(tip(L("How much time the chart shows", "За какое время график")))
            })
            .on_click(cx.listener(|this, _, window, cx| this.span_menu(window, cx)))
            .into_any_element()
    }

    /// The menu of a tile's title: hide the tile or the whole row; the speed tile's chooses the
    /// span of its chart too.
    fn tile_menu(
        &mut self,
        t: Tile,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (model, now) = (self.model.clone(), self.model.read(cx).chart_span());
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            let (m1, m2, m3) = (model.clone(), model.clone(), model.clone());
            if t == Tile::Speed {
                menu = menu.label(L("Chart for", "График за"));
                menu = Self::span_items(menu, &model, now).separator();
            }
            menu.label(t.name())
                .item(
                    PopupMenuItem::new(L("Hide this tile", "Скрыть плитку")).on_click(
                        move |_, _, cx| {
                            m1.update(cx, |m, cx| m.edit_layout(|l| l.tablo.toggle_tile(t), cx))
                        },
                    ),
                )
                .item(
                    PopupMenuItem::new(L("Hide the row of tiles", "Скрыть ряд плиток")).on_click(
                        move |_, _, cx| {
                            m2.update(cx, |m, cx| m.edit_layout(|l| l.tablo.hero = false, cx))
                        },
                    ),
                )
                .separator()
                .item(
                    PopupMenuItem::new(L("Layout settings…", "Настроить раскладку…")).on_click(
                        move |_, _, cx| {
                            m3.update(cx, |m, cx| {
                                m.open_settings(true, Some(SettingsSection::Layout), cx)
                            })
                        },
                    ),
                )
                .min_w(px(220.))
        });
        self.show_menu(menu, at, window, cx);
    }

    /// «когда всё ▾» of the queue tile: what happens once the queue is done, as a menu of the
    /// four choices with the current one ticked (a click used to step through them, and two
    /// stray clicks left the computer to shut itself down). Sleep, shut down and quit say so in
    /// a toast with «Отменить» (`AppModel::set_after_done`).
    fn after_menu(
        &mut self,
        at: Point<Pixels>,
        now: AfterDone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model = self.model.clone();
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            menu = menu.label(L("When the queue is done", "Когда очередь скачается"));
            for v in [AfterDone::Nothing, AfterDone::Sleep, AfterDone::Shutdown, AfterDone::Quit] {
                let m = model.clone();
                menu = menu.item(
                    PopupMenuItem::new(after_menu_label(v))
                        .checked(v == now)
                        .on_click(move |_, _, cx| m.update(cx, |m, cx| m.set_after_done(v, cx))),
                );
            }
            menu.min_w(px(200.))
        });
        self.show_menu(menu, at, window, cx);
    }

    /// Opens a menu built for a tile at `at`; Esc or a pick closes it.
    fn show_menu(
        &mut self,
        menu: Entity<PopupMenu>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sub = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, _, cx| {
            // It leaves as it was drawn; the subscription goes with it.
            this.menu_gone = this.menu.take().map(|(menu, at, _)| (menu, at));
            this.span_open = false;
            cx.notify();
        });
        let fh = menu.read(cx).focus_handle(cx);
        if self.menu.is_none() {
            self.menu_back = window.focused(cx);
        }
        window.focus(&fh, cx);
        self.menu_gone = None;
        self.span_open = false;
        self.menu = Some((menu, at, sub));
        cx.notify();
    }

    /// A tile in its place in the row: its title is a handle that drags it, the tile under a
    /// dragged one shows where it would land.
    fn place_tile(
        &self,
        t: Tile,
        el: AnyElement,
        stretch: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::colors(cx);
        let marker = match self.tile_drop {
            Some((target, after)) if target == t => Some(drag::marker(true, p.k).map(|m| {
                if after {
                    m.right(px(-6.))
                } else {
                    m.left(px(-6.))
                }
            })),
            _ => None,
        };
        let handle = div()
            .id(SharedString::from(format!("tile-handle-{t:?}")))
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(handle_h()))
            // Windows has no open hand in GPUI's cursors: the pointing hand says "take me".
            .cursor_pointer()
            .on_drag(TileMove(t), move |_, at, _, cx| {
                drag::Ghost::new(t.name(), Some("grip-vertical"), at, cx)
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.tile_menu(t, ev.position, window, cx);
                    // The row of tiles takes the focus on a mouse down unless told not to:
                    // the menu keeps it.
                    window.prevent_default();
                }),
            )
            // The hint would cover the menu it explains.
            .when(self.menu.is_none(), |d| {
                d.tooltip(tip(L(
                    "Drag to move the tile · right click to hide it",
                    "Перетащите, чтобы переставить плитку · правый щелчок — скрыть",
                )))
            });
        let wrap = div()
            .id(SharedString::from(format!("tile-slot-{t:?}")))
            .relative()
            .flex()
            .map(|d| {
                if stretch {
                    d.flex_1().min_w(px(TILE_W))
                } else if t == Tile::Speed {
                    d.flex_1().min_w(px(SPEED_MIN))
                } else {
                    d.flex_shrink_0()
                }
            })
            .on_drag_move(
                cx.listener(move |this, ev: &DragMoveEvent<TileMove>, _, cx| {
                    this.tile_drag_over(t, ev, cx)
                }),
            )
            // The speed tile's title has a button of its own: the handle lies under it.
            .map(|d| {
                if t == Tile::Speed {
                    d.child(handle).child(el)
                } else {
                    d.child(el).child(handle)
                }
            })
            .children(marker);
        // The tiles are simply there, at start and when the tab changes (that happens all day
        // long); only a tile the user just dropped rises into its new place.
        match self.settled {
            Some((s, _, n)) if s == t => motion::enter_fade_slide_y(
                wrap,
                SharedString::from(format!("tile-{t:?}-dropped-{n}")),
                motion::RISE,
                motion::MOVE,
            )
            .into_any_element(),
            _ => wrap.into_any_element(),
        }
    }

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
}

/// A tile: the panel all of them share.
pub(super) fn tile(p: &Palette) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(theme::pad(6.))
        .px(theme::pad(14.))
        .py(theme::pad(12.))
        .rounded(theme::r(16.))
        .bg(p.bg_2)
        .border_1()
        .border_color(p.line)
}

/// The title of a tile, and its caption on the right or under it; a `mono` caption is an
/// address.
pub(super) fn tile_head(
    title: &str,
    caption: Option<(String, bool)>,
    right: bool,
    p: &Palette,
) -> Div {
    let cap = caption.map(|(text, mono)| {
        div()
            .when(mono, |d| d.font_family(theme::font_mono()))
            .text_size(theme::fs(if mono { 10.5 } else { 11.5 }))
            .text_color(p.text_3)
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .child(text)
    });
    let title = div()
        .text_size(theme::fs(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .whitespace_nowrap()
        .child(title.to_owned());
    if right {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(title)
            .child(div().flex_1())
            .children(cap)
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(title)
            .children(cap)
    }
}

/// The one list's switch in the speed tile while Air is on: the tiles speak of everything,
/// downloads first, or of Air alone. The list keeps showing both.
fn kind_switch(mode: Kind, p: &Palette, cx: &Context<HeroView>) -> Div {
    // Arrows only: the tile's title says which side is shown, the hint says it in words.
    let item = |k: Kind, glyph: &'static str, hint: &'static str| {
        let on = mode == k;
        let (hover, press) = (p.text_2, p.raise_3);
        div()
            .id(SharedString::from(format!("hero-kind-{k:?}")))
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded(theme::r(6.))
            .text_color(if on { p.text } else { p.text_3 })
            .when(on, |d| d.bg(p.raise_2))
            .when(!on, |d| {
                d.cursor_pointer().key_stop()
                    .hover(move |s| s.text_color(hover))
                    .active(move |s| s.bg(press))
            })
            .child(theme::svg_icon_inherit_as(glyph, 16., on))
            .tooltip(tip(hint))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.update(cx, |m, cx| m.set_mode(k, cx));
            }))
    };
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(theme::r(8.))
        .border_1()
        .border_color(p.line)
        .child(item(
            Kind::Intake,
            "inbox",
            L(
                "Downloads: the speed coming in, the queue and what all torrents upload",
                "Загрузки: приём, очередь и отдача всех торрентов",
            ),
        ))
        .child(item(
            Kind::Air,
            "radio-tower",
            L(
                "Air · VPN seeding: what goes out through the adapter",
                "Эфир · раздача через VPN: что уходит через адаптер",
            ),
        ))
}

/// A figure `size` px high and its unit, side by side on the figure's baseline.
pub(super) fn readout(digits: Div, unit: impl Into<SharedString>, size: f32, p: &Palette) -> Div {
    with_unit(digits, size, unit, UNIT, p.text_2)
}

/// The room inside a small tile: its width less its padding and hairline.
fn small_room() -> f32 {
    TILE_W - 2. * theme::pad(14.).as_f32() - 2.
}

/// The first of `words` that is no wider than `room` at this size, longest first; the last one
/// where none is.
fn first_that_fits<'a>(
    window: &Window,
    words: &[&'a str],
    size: f32,
    weight: FontWeight,
    room: f32,
) -> &'a str {
    let fits = |w: &&&str| figures_width(window, w, theme::fs(size), weight) <= room;
    words.iter().find(fits).or(words.last()).copied().unwrap_or_default()
}

/// How wide a small tile's figure and its unit are drawn (`readout` at `small_size()`).
fn readout_width(window: &mut Window, num: &str, unit: &str) -> f32 {
    let figure = text_width(window, num, theme::fs(small_size()), FontWeight::SEMIBOLD);
    if unit.is_empty() {
        return figure;
    }
    let gap = (small_size() * 0.13).round().max(3.);
    figure + gap + text_width(window, unit, theme::fs(UNIT), FontWeight::MEDIUM)
}

/// The line at the bottom of a small tile: a label and a bold value; a `mono` value is an
/// address.
pub(super) fn tile_foot(label: &str, value: String, mono: bool, p: &Palette) -> Div {
    div()
        .mt_auto()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.))
        .text_size(theme::fs(11.))
        .text_color(p.text_2)
        .child(div().whitespace_nowrap().child(label.to_owned()))
        .child(
            div()
                .when(mono, |d| d.font_family(theme::font_mono()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(value),
        )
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

/// What the adapter tile says.
struct AdapterInfo {
    sub: String,
    /// `Some(true)` up, `Some(false)` gone, `None` still checking.
    up: Option<bool>,
    status: String,
    note: Option<String>,
    /// The note in a few words, for a tile with one line for it.
    brief: Option<String>,
    warn: bool,
    incoming: u64,
    /// The adapter is gone: the foot is the way to choose another (Settings → Network).
    pick: bool,
}

/// The three small tiles' numbers, read from the model.
enum Smalls {
    Intake {
        up_bps: u64,
        seeding: usize,
        peers: u64,
        eta: Option<u64>,
        at_once: u32,
        waiting: usize,
        blocks: (usize, usize, usize),
        after: AfterDone,
    },
    Air {
        adapter: AdapterInfo,
        /// The bytes given and the bytes of all the torrents; None without any.
        copies: Option<(u64, u64)>,
    },
}

impl Render for HeroView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("hero");
        let p = theme::colors(cx);
        self.pitch = meters::whole_px(PITCH, window.scale_factor());
        let pitch = self.pitch;
        let focused = self.focus.is_focused(window);
        if !focused {
            self.cursor = None;
            self.anchor = None;
        }
        {
            let m = self.model.read(cx);
            if m.hero_compact() {
                return render_compact_hero(m, m.mode, &p, cx).into_any_element();
            }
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
        // The tile's menu drops in at the pointer and leaves the same way.
        let menu_v = anim::pop(window, cx, "hero-tile-menu", self.menu.is_some());
        if menu_v.is_none() {
            self.menu_gone = None;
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
        let w = self.width();
        let (n, wc) = self.grid();

        // Everything read from the model, so the digits below can borrow the app.
        let m = self.model.read(cx);
        let mode = m.mode;
        // One list with Air on: a switch in the speed tile tells what the tiles speak of.
        let switch = m.merged() && m.air_on();
        // The user's tiles of this tab; without the speed tile the others share its room.
        let order = m.prefs.layout.tablo.tiles_of(mode);
        let stretch = !order.contains(&Tile::Speed);
        let sized = move |d: Div| {
            if stretch {
                d.flex_1().min_w(px(TILE_W))
            } else {
                d.w(px(TILE_W))
            }
        };
        let span = m.chart_span();
        let history: Option<&History> = m.history_of(span);
        self.end = history.map_or_else(now_unix, |h| h.end_unix);
        self.span = span;
        let end = self.end;
        let axis = Axis::new(span, end, wc);
        let start = axis.start;

        let series: &[u64] = match (history, mode) {
            (Some(h), Kind::Air) => &h.air_up,
            (Some(h), Kind::Intake) => &h.down,
            (None, _) => &[],
        };
        let disk: Option<&[u64]> = match (history, mode) {
            (Some(h), Kind::Intake) => Some(&h.disk),
            _ => None,
        };
        let secs: &[u32] = history.map_or(&[], |h| &h.secs);
        let cols = columns(series, secs, axis.total, n);
        let top = cols.iter().flatten().fold(0f64, |a, &b| a.max(b));
        let has_data = top > 0.;
        // A long chart's column is an average of hours: the peak is the fastest ten seconds.
        let peaks: &[u64] = match (history, mode) {
            (Some(h), Kind::Air) => &h.peak_air_up,
            (Some(h), Kind::Intake) => &h.peak_down,
            (None, _) => &[],
        };
        let fastest = peaks.iter().copied().max().unwrap_or(0).max(top as u64);
        let peak = top.max(64. * 1024.);

        let snap = m.snap.as_deref();
        let link_up = snap.is_some_and(|s| s.link.is_up());
        let spans = if mode == Kind::Air {
            lost_spans(&m.events, end, link_up)
        } else {
            Vec::new()
        };
        // Red where the adapter was gone for most of the column; ▲ tells of the shorter losses.
        let lost: Vec<bool> = (0..n)
            .map(|c| {
                let (from, to) = (axis.column(c, n), axis.column(c + 1, n));
                let gone: u64 = spans
                    .iter()
                    .map(|&(a, b)| (b + 1).min(to).saturating_sub(a.max(from)))
                    .sum();
                gone * 2 > to - from && cols[c].is_some()
            })
            .collect();

        let kind_of = |h: &str| m.kind_of(h);
        let marks: Vec<EngineEvent> = m
            .events
            .iter()
            .filter(|e| {
                let passing = || {
                    let lasted = spans.iter().find(|s| s.0 == e.at_unix).map(|s| s.1 - s.0);
                    far(span)
                        && e.kind == EventKind::AdapterLost
                        && lasted.is_some_and(|secs| secs < LONG_LOSS)
                };
                e.at_unix >= start
                    && marked(mode, span, e.kind)
                    && event_for(e, mode, kind_of)
                    && !passing()
            })
            .cloned()
            .collect();
        // A label shows on hover only: the tiles beside the chart have no room for one that
        // stays (the adapter tile tells about the latest loss in words).
        let sign = mark_side(window.scale_factor());
        let places: Vec<(f32, EventTone)> = marks
            .iter()
            .map(|e| (axis.x_of(e.at_unix), event_tone(e)))
            .collect();
        let groups = signs(&places, if far(span) { MARK_FAR } else { MARK_DISC });
        // Over a sign its own label speaks: the column's tip would lie across it.
        let on_mark = self.hover_mark.is_some_and(|(at, i)| {
            groups.get(i).is_some_and(|g| marks[g[0]].at_unix == at)
        });
        let mark_els: Vec<AnyElement> = groups
            .iter()
            .enumerate()
            .map(|(i, group)| {
                let told: Vec<&EngineEvent> = group.iter().map(|&k| &marks[k]).collect();
                let (head, x) = (told[0], places[group[0]].0);
                let show = self.hover_mark == Some((head.at_unix, i));
                // Where a click leads: a torrent's journal, or the window's.
                let to_torrent = m.journal_of(head).is_some();
                event_mark(&told, span, i, x, show, to_torrent, sign, &p, cx)
            })
            .collect();

        let band = match (self.drag, m.brush) {
            (Some((x0, x1)), _) => Some((x0.min(x1), x0.max(x1))),
            (None, Some(b)) => Some((axis.x_of(b.from), axis.x_of(b.to))),
            _ => None,
        };
        let bubble = match (m.brush, band, history, self.drag) {
            (Some(b), Some(band), Some(h), None) => {
                // The window's edges, as the chart counts its own width.
                let left = self.bounds.get().origin.x.as_f32();
                let room = (8. - left, window.viewport_size().width.as_f32() - left - 8.);
                Some(bubble(
                    b,
                    span,
                    band,
                    room,
                    &axis,
                    Counted { secs: &h.secs, series, disk },
                    mode,
                    m.shares.as_deref(),
                    bubble_v,
                    window,
                    &p,
                ))
            }
            _ => None,
        };

        let cursor_x = self.cursor.map(|c| axis.x_of(end.saturating_sub(c)));
        // A menu over the chart has the pointer to itself.
        let pointer = self
            .hover
            .or(cursor_x)
            .filter(|x| !on_mark && self.menu.is_none() && *x >= 0. && *x < wc);
        let hover_col = pointer.map(|x| ((x / pitch).floor() as usize).min(n - 1));
        let tip_el = match (pointer, hover_col, self.drag, history) {
            (Some(x), Some(c), None, Some(h)) => {
                let of = Counted { secs: &h.secs, series, disk };
                Some((x, readout_at(of, span, &cols, &axis, x, c)))
            }
            _ => None,
        };

        let value = snap.map_or(0, |s| match (mode, s.sample) {
            (Kind::Air, Some(smp)) => smp.air_up,
            (Kind::Intake, Some(smp)) => smp.down,
            (Kind::Air, None) => air_speed(s),
            (Kind::Intake, None) => s.down_bps,
        });
        let (num, unit) = if value > 0 {
            speed_parts(value)
        } else {
            ("0".to_owned(), L("B/s", "Б/с").to_owned())
        };

        let list = m.torrents_of(mode);
        let day = m.daily.iter().find(|d| d.date == today_key());
        let today = day.map_or(0, |d| if mode == Kind::Air { d.air_up() } else { d.down });
        let (today_num, today_unit) = split_unit(bytes(today));
        let last_days = days(&m.daily, 24, mode == Kind::Air);

        let session_down = (mode == Kind::Intake && !snap.is_some_and(|s| s.intake_link.is_up()))
            .then(|| match snap.map(|s| &s.intake_link) {
                Some(IntakeLink::Error { reason }) => match lang() {
                    // The engine's reason in the reader's words, after the colon.
                    Lang::Ru => {
                        let reason = after_colon(&engine_text(reason));
                        format!("Сессия загрузок остановилась: {reason}. BoltTorrent повторит сам.")
                    }
                    Lang::En => {
                        format!(
                            "The download session stopped: {reason}. BoltTorrent retries by itself."
                        )
                    }
                },
                _ => match snap.and_then(|s| s.startup.as_ref()) {
                    Some(st) => crate::present::startup_text(st),
                    None => L("Starting the download session…", "Запускаем сессию загрузок…")
                        .to_owned(),
                },
            });

        let smalls = match mode {
            Kind::Intake => {
                let downloading: Vec<_> = list
                    .iter()
                    .filter(|t| t.state == StateName::Downloading)
                    .collect();
                let queued = list.iter().filter(|t| t.state == StateName::Queued).count();
                let unfinished = list.iter().filter(|t| !t.finished).count();
                // The whole queue's time left, as the mini window says it: what the running
                // ones and the waiting ones still have to fetch, at today's speed. ("When done"
                // waits for all of them.)
                let left: u64 = list
                    .iter()
                    .filter(|t| {
                        !t.finished
                            && matches!(t.state, StateName::Downloading | StateName::Queued)
                    })
                    .map(|t| t.selected_bytes.saturating_sub(t.progress_bytes))
                    .sum();
                let rate: u64 = downloading.iter().map(|t| t.down_bps).sum();
                let shown = unfinished.min(9);
                // The upload tile sums what the list shows: in the one list, both networks.
                let all = m.list_torrents();
                Smalls::Intake {
                    up_bps: all.iter().map(|t| t.up_bps).sum(),
                    seeding: all
                        .iter()
                        .filter(|t| t.state == StateName::Seeding)
                        .count(),
                    peers: all.iter().map(|t| t.peers_connected as u64).sum(),
                    eta: (rate > 0 && left > 0).then(|| left / rate),
                    at_once: snap.map_or(3, |s| s.settings.max_active_downloads),
                    waiting: queued,
                    blocks: (
                        shown,
                        (downloading.len() + queued).min(shown),
                        downloading.len().min(shown),
                    ),
                    after: m.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done),
                }
            }
            Kind::Air => {
                let now = now_unix();
                let adapter_name = m
                    .adapter_name()
                    .unwrap_or_else(|| L("Adapter", "Адаптер").to_owned());
                let adapter = match snap.map(|s| (&s.link, &s.air_reach)) {
                    Some((
                        Link::Up {
                            adapter, address, ..
                        },
                        reach,
                    )) => {
                        let back = m
                            .events
                            .iter()
                            .filter(|e| e.kind == EventKind::AdapterBack)
                            .max_by_key(|e| e.at_unix);
                        let loss = back.and_then(|b| {
                            m.events
                                .iter()
                                .filter(|e| {
                                    e.kind == EventKind::AdapterLost && e.at_unix <= b.at_unix
                                })
                                .max_by_key(|e| e.at_unix)
                                .map(|l| (l.at_unix, b.at_unix))
                        });
                        let unreachable = reach.incoming == 0
                            && reach
                                .up_since_unix
                                .is_some_and(|t| now.saturating_sub(t) > 600)
                            && list.iter().any(|t| t.state == StateName::Seeding);
                        let mut brief = None;
                        let note = if unreachable {
                            brief = Some(L("Nobody came in ›", "Входящих нет ›").to_owned());
                            Some(
                                L(
                                    "No peer has connected in yet. Why?",
                                    "Ни один пир ещё не подключился. Почему?",
                                )
                                .to_owned(),
                            )
                        } else if let Some((lost_at, back_at)) = loss {
                            let lasted = duration(back_at.saturating_sub(lost_at).max(1));
                            brief = Some(format!("{} {lasted}", L("Lost for", "Пропадал на")));
                            // The clock for today, the date for an older day.
                            let at = since(lost_at, now);
                            let today = at == clock(lost_at, false);
                            Some(match (lang(), today) {
                                (Lang::En, true) => {
                                    format!("Lost for {lasted} at {at}, back by itself")
                                }
                                (Lang::En, false) => {
                                    format!("Lost for {lasted} on {at}, back by itself")
                                }
                                // "в" keeps to its time: it never hangs at a line's end.
                                (Lang::Ru, true) => {
                                    format!("Пропадал на {lasted} в{NB}{at}, вернулся сам")
                                }
                                (Lang::Ru, false) => {
                                    format!("Пропадал на {lasted} {at}, вернулся сам")
                                }
                            })
                        } else {
                            reach.up_since_unix.map(|t| {
                                format!("{} {}", L("Steady since", "Без сбоев с"), since(t, now))
                            })
                        };
                        AdapterInfo {
                            sub: format!("{} · {address}", adapter.to_uppercase()),
                            up: Some(true),
                            status: L("Up · kill switch on", "Работает · с защитой")
                                .to_owned(),
                            note,
                            brief,
                            warn: unreachable,
                            incoming: reach.incoming,
                            pick: false,
                        }
                    }
                    // A first start without an adapter: nothing went, so nothing comes back.
                    Some((Link::Waiting { .. }, reach)) if m.needs_adapter() => AdapterInfo {
                        sub: "VPN".to_owned(),
                        up: Some(false),
                        status: L("No adapter chosen", "Адаптер не выбран").to_owned(),
                        // The bar over the list says what it is for.
                        note: None,
                        brief: None,
                        warn: false,
                        incoming: reach.incoming,
                        pick: true,
                    },
                    Some((Link::Waiting { .. }, reach)) => {
                        // A loss it has not come back from (`health::losses`), not just the
                        // last one in the journal.
                        let gone = snap
                            .and_then(|s| crate::health::losses(&m.events, s).pop())
                            .filter(|l| l.gone)
                            .map(|l| duration(now.saturating_sub(l.at)));
                        AdapterInfo {
                            sub: format!(
                                "{} · {}",
                                adapter_name.to_uppercase(),
                                L("NOT FOUND", "НЕ НАЙДЕН")
                            ),
                            up: Some(false),
                            status: L("No adapter · Air stopped", "Адаптера нет · Эфир стоит")
                                .to_owned(),
                            brief: gone.as_ref().map(|a| format!("{} {a}", L("Gone for", "Нет уже"))),
                            // Two lines at the most: the tile's footer stays on the row's line.
                            note: Some(match (lang(), gone) {
                                (Lang::En, Some(a)) => {
                                    format!("Gone for {a}; resumes when it is back")
                                }
                                (Lang::Ru, Some(a)) => {
                                    format!("Нет уже {a}. Вернётся{NB}— продолжим")
                                }
                                (Lang::En, None) => "Resumes when it is back".to_owned(),
                                (Lang::Ru, None) => format!("Вернётся{NB}— продолжим"),
                            }),
                            warn: false,
                            incoming: reach.incoming,
                            // If it does not come back by itself: where to choose another.
                            pick: true,
                        }
                    }
                    _ => AdapterInfo {
                        sub: adapter_name.to_uppercase(),
                        up: None,
                        status: L("Checking…", "Проверка…").to_owned(),
                        note: None,
                        brief: None,
                        warn: false,
                        incoming: 0,
                        pick: false,
                    },
                };
                let size: u64 = list.iter().map(|t| t.total_bytes).sum();
                let sent: u64 = list.iter().map(|t| t.uploaded_bytes).sum();
                Smalls::Air {
                    adapter,
                    copies: (size > 0).then_some((sent, size)),
                }
            }
        };

        // ---- the elements ---------------------------------------------------------------

        let panel_off = p.text.opacity(if p.dark { 0.055 } else { 0.07 });
        let big = figure(
            "hero-led",
            &num,
            big_size(),
            if value > 0 { p.text } else { p.faint },
            window,
            cx,
        );
        // The tip's place: it begins at the pointer and never leaves the chart.
        let tip_el = tip_el.map(|(x, text)| {
            let chip = text_width(window, &text, theme::fs(11.5), FontWeight::MEDIUM) + 16.;
            ((x - 6.).min(wc - chip).max(0.), text)
        });
        let today_led = figure("hero-today", &today_num, small_size(), p.text, window, cx);

        let scene = Scene {
            cols,
            peak,
            empty: !has_data,
            lost,
            hover: hover_col,
            pitch,
            on: p.text,
            off: panel_off,
            hot: p.k,
            red: p.red,
        };
        let bounds_cell = self.bounds.clone();
        let weak = cx.entity().downgrade();
        let graph = canvas(
            {
                let weak = weak.clone();
                move |bounds, window, _| {
                    bounds_cell.set(bounds);
                    // The marks were placed for another width: draw once more.
                    if (bounds.size.width.as_f32() - w).abs() > 0.5 {
                        window.on_next_frame(move |_, cx| {
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        });
                    }
                }
            },
            move |bounds, (), window, _| {
                paint_columns(&scene, bounds, window);
                let w1 = weak.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let x = (e.position.x - bounds.origin.x).as_f32();
                    let inside = bounds.contains(&e.position);
                    let _ = w1.update(cx, |this, cx| this.mouse_move(x, inside, cx));
                });
                let w2 = weak.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
                        return;
                    }
                    let x = (e.position.x - bounds.origin.x).as_f32();
                    let _ = w2.update(cx, |this, cx| this.mouse_up(x, cx));
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let chart = div()
            .id("hero-chart")
            .debug_selector(|| "hero-chart".into())
            .relative()
            .h(px(chart_h()))
            .w_full()
            .flex_shrink_0()
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    let x = this.local_x(e.position.x);
                    this.drag = Some((x, x));
                    this.hover = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.tile_menu(Tile::Speed, e.position, window, cx);
                    window.prevent_default();
                }),
            )
            .child(graph)
            .children(mark_els)
            .when_some(band, |el, (a, b)| {
                el.child(
                    div()
                        .absolute()
                        .top(px(MARKS_H - 3.))
                        .bottom(px(-3.))
                        .left(px(a))
                        .w(px((b - a).max(1.)))
                        .rounded(theme::r(3.))
                        .bg(p.text.opacity(0.07))
                        .border_l_1()
                        .border_r_1()
                        .border_color(p.text.opacity(0.45)),
                )
            })
            .when_some(tip_el, |el, (x, text)| {
                let chip = div()
                    .debug_selector(|| "hero-tip".to_owned())
                    .absolute()
                    .bottom(px(chart_h() + 4.))
                    .px(px(7.))
                    .py(px(2.))
                    .rounded(theme::r(6.))
                    .bg(p.menu)
                    .border_1()
                    .border_color(p.line_2)
                    .text_size(theme::fs(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .whitespace_nowrap()
                    .child(text);
                el.child(deferred(chip.left(px(x))).with_priority(1))
            })
            .children(bubble.map(|b| deferred(b).with_priority(2)));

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
            has_data
                .then(|| format!("{} {}", L("peak", "пик"), speed(fastest)))
                .filter(|c| figures_width(window, c, theme::fs(11.5), FontWeight::NORMAL) <= beside)
        };
        let span_button = self.cursor.is_none().then(|| self.span_button(span, &p, cx));
        let main = tile(&p)
            .flex_1()
            .min_w(px(250.))
            .child(
                tile_head(title, None, true, &p)
                .children(span_button)
                .children(caption.map(|text| {
                    div()
                        .text_size(theme::fs(11.5))
                        .text_color(p.text_3)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(text)
                })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(readout(big, unit, big_size(), &p))
                    .when(value > 0, |d| d.child(motion::status_dot(6., p.k, true)))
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
                    focused && window.last_input_was_keyboard() && self.cursor.is_none(),
                )
                .map(|d| d.rounded(theme::r(16.))),
            );

        let sent = if mode == Kind::Air {
            L("sent since midnight", "отдано с полуночи")
        } else {
            L("received since midnight", "принято с полуночи")
        };
        let short = L("since midnight", "с полуночи");
        let sent = first_that_fits(window, &[sent, short], 11.5, FontWeight::NORMAL, small_room());
        let today_tile = tile(&p)
            .map(sized)
            .flex_shrink_0()
            .child(tile_head(
                L("Today", "Сегодня"),
                Some((sent.to_owned(), false)),
                false,
                &p,
            ))
            .child(readout(today_led, today_unit, small_size(), &p))
            .child(
                div()
                    .mt_auto()
                    .id("hero-days")
                    .tooltip(tip(L("The last 24 days", "Последние 24 дня")))
                    .child(
                        meters::columns(last_days, Some(23), p.text, panel_off)
                            .w_full()
                            .h(px(24.)),
                    ),
            );

        let smalls: Vec<(Tile, AnyElement)> = match smalls {
            Smalls::Intake {
                up_bps,
                seeding,
                peers,
                eta,
                at_once,
                waiting,
                blocks,
                after,
            } => {
                let (up_num, up_unit) = if up_bps > 0 {
                    speed_parts(up_bps)
                } else {
                    ("0".to_owned(), L("B/s", "Б/с").to_owned())
                };
                let up_led = figure(
                    "hero-up",
                    &up_num,
                    small_size(),
                    if up_bps > 0 { p.text } else { p.faint },
                    window,
                    cx,
                );
                let (eta_num, eta_unit, eta_short) = match eta {
                    Some(s) if s < 3600 => (
                        s.div_ceil(60).max(1).to_string(),
                        L("min left", "мин осталось"),
                        L("min", "мин"),
                    ),
                    Some(s) => (
                        format!("{}:{:02}", s / 3600, (s % 3600) / 60),
                        L("h left", "ч осталось"),
                        L("h", "ч"),
                    ),
                    None => ("—".to_owned(), "", ""),
                };
                // Big text or a narrow font: the unit keeps its first word rather than running
                // into the tile's edge.
                let eta_unit = if readout_width(window, &eta_num, eta_unit) <= small_room() {
                    eta_unit
                } else {
                    eta_short
                };
                let eta_led = figure(
                    "hero-eta",
                    &eta_num,
                    small_size(),
                    if eta.is_some() { p.text } else { p.faint },
                    window,
                    cx,
                );
                let up_tile = tile(&p)
                    .map(sized)
                    .flex_shrink_0()
                    .child(tile_head(
                        L("Upload", "Отдача"),
                        Some((
                            match lang() {
                                Lang::En => format!("{seeding} seeding"),
                                Lang::Ru => format!(
                                    "{} {seeding}",
                                    plural(seeding as u64, ["", ""], ["раздаётся", "раздаются", "раздаются"])
                                ),
                            },
                            false,
                        )),
                        false,
                        &p,
                    ))
                    .child(readout(up_led, up_unit, small_size(), &p))
                    .child(tile_foot(L("peers", "пиры"), peers.to_string(), false, &p));
                let (shown, on, hot) = blocks;
                let what = format!("{} ▾", after_label(after));
                let when = [L("when done", "когда всё"), L("after", "потом")];
                let room = small_room() - 6.
                    - text_width(window, &what, theme::fs(11.), FontWeight::SEMIBOLD);
                let when = first_that_fits(window, &when, 11., FontWeight::NORMAL, room);
                let queue_tile = tile(&p)
                    .map(sized)
                    .flex_shrink_0()
                    .child(tile_head(
                        L("Queue", "Очередь"),
                        Some((
                            match lang() {
                                Lang::En => format!("{at_once} at once · {waiting} waiting"),
                                Lang::Ru => format!(
                                    "по {at_once} · {} {waiting}",
                                    plural(waiting as u64, ["", ""], ["ждёт", "ждут", "ждут"])
                                ),
                            },
                            false,
                        )),
                        false,
                        &p,
                    ))
                    .child(readout(eta_led, eta_unit, small_size(), &p))
                    .when(shown > 0, |d| {
                        d.child(meters::blocks(shown, on, hot, p.text, p.line_2))
                    })
                    .child(
                        tile_foot(
                            when,
                            what,
                            false,
                            &p,
                        )
                        .id("hero-after")
                        .debug_selector(|| "hero-after".into())
                        .cursor_pointer()
                        .key_stop()
                        .hover(|s| s.text_color(p.text))
                        .active(|s| s.text_color(p.text).opacity(0.7))
                        // The hint would cover the menu it opens.
                        .when(self.menu.is_none(), |d| {
                            d.tooltip(tip(L(
                                "What happens when the queue is done",
                                "Что сделать, когда очередь скачается",
                            )))
                        })
                        .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                            this.after_menu(ev.position(), after, window, cx);
                        })),
                    );
                vec![
                    (Tile::Upload, up_tile.into_any_element()),
                    (Tile::Queue, queue_tile.into_any_element()),
                ]
            }
            Smalls::Air {
                adapter,
                copies,
            } => {
                let given = copies.map(|(sent, size)| sent as f64 / size as f64);
                let (copies_num, copies_unit) = match given {
                    Some(c) => split_sign(&crate::format::ratio(c)),
                    None => ("—".to_owned(), String::new()),
                };
                let copies_led = figure(
                    "hero-copies",
                    &copies_num,
                    small_size(),
                    if copies.is_some() { p.text } else { p.faint },
                    window,
                    cx,
                );
                let dot_c = match adapter.up {
                    Some(true) => p.k,
                    Some(false) => p.red,
                    None => p.text_3,
                };
                let warn = adapter.warn;
                // The status on one line when it fits; else it breaks where its «·» is, each part
                // on a line of its own, never a word left alone on the second.
                let status_room = small_room() - 6. - 7.;
                let status_lines: Vec<String> = if text_width(
                    window,
                    &adapter.status,
                    theme::fs(12.),
                    FontWeight::SEMIBOLD,
                ) <= status_room
                {
                    vec![adapter.status.clone()]
                } else {
                    adapter.status.split(" · ").map(str::to_owned).collect()
                };
                // The road of copies, for all the torrents together: to the next milestone.
                let road = copies.zip(given).and_then(|((sent, size), c)| {
                    let at = Place::of(c);
                    let m = at.next?;
                    let left = crate::format::bytes(left_to(m, size, sent));
                    let (to, left) = match lang() {
                        Lang::En => (format!("to {}", mile(m)), format!("{left} more")),
                        Lang::Ru => (format!("до {}", mile(m)), format!("ещё {left}")),
                    };
                    Some(
                        div()
                            .mt_auto()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(meters::road(&at, 8., 6., &p).w_full())
                            .child(tile_foot(&to, left, false, &p)),
                    )
                });
                // Tighter than the other tiles: a lost adapter needs two lines of status and two
                // of note. Bigger text leaves the note fewer lines (the tile does not grow): what
                // it may take is the tile's height less its padding and hairline, the head, the
                // status, the foot and the gaps (GPUI's line height is 1.618 where none is set).
                let s = theme::fs(16.).as_f32() / 16.;
                let used = 2. * 12. + 2. + 3. * 4. + 2. + 1.
                    + s * ((12.5 + 10.5) * 1.618 + status_lines.len() as f32 * 15. + 11. * 1.618);
                let fit = ((h() - used) / (13.5 * s)).floor().clamp(0., 2.) as usize;
                // A warning keeps a line (it says why to press the tile); the foot gives way.
                let squeezed = warn && fit == 0 && adapter.note.is_some();
                let note_lines = if squeezed { 1 } else { fit };
                // One line rarely has the room for a sentence: it says the same in a few words, and
                // the tooltip has it whole.
                let fits = adapter.note.as_ref().is_none_or(|n| {
                    figures_width(window, n, theme::fs(11.), FontWeight::NORMAL) <= small_room()
                });
                let brief = adapter.brief.clone().filter(|_| note_lines == 1 && !fits);
                // A note with no room at all is the status's tooltip.
                let note_tip = adapter.note.clone().filter(|_| note_lines == 0);
                let adapter_tile =
                    tile(&p)
                        .map(sized)
                        .id("hero-adapter")
                        .debug_selector(|| "hero-adapter".into())
                        .flex_shrink_0()
                        .gap(px(4.))
                        // The whole tile asks «why»: it opens «Здоровье Эфира».
                        .when(!unset, |d| {
                            d.cursor_pointer()
                                .key_stop()
                                .hover(|s| s.border_color(p.line_2))
                                .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                                    // Its title drags the tile: where it is let go is no click.
                                    if !dragged(e) {
                                        this.model.update(cx, |m, cx| m.open_health(true, cx));
                                    }
                                }))
                        })
                        .child(tile_head(
                            L("Adapter", "Адаптер"),
                            Some((adapter.sub, true)),
                            false,
                            &p,
                        ))
                        .child(
                            div()
                                .id("hero-adapter-status")
                                .when_some(note_tip, |d, n| d.tooltip(tip(n)))
                                .mt(px(2.))
                                .flex()
                                .items_start()
                                .gap(px(7.))
                                .child(
                                    div().h(px(15.)).flex().items_center().child(
                                        motion::status_dot(6., dot_c, adapter.up == Some(true)),
                                    ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(theme::fs(12.))
                                        .line_height(theme::fs(15.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if adapter.up == Some(false) {
                                            p.red
                                        } else {
                                            p.text
                                        })
                                        .children(status_lines.into_iter().map(|l| div().child(l))),
                                ),
                        )
                        .children(adapter.note.filter(|_| note_lines > 0).map(|n| {
                            // Cut with "…" to its lines; the tooltip has it whole.
                            div()
                                .id("hero-adapter-note")
                                .text_size(theme::fs(11.))
                                .line_height(theme::fs(13.5))
                                .line_clamp(note_lines)
                                .text_ellipsis()
                                .tooltip(tip(n.clone()))
                                .text_color(if warn { p.amber } else { p.text_2 })
                                // «Почему?»: the tile's own click answers it.
                                .when(warn, |d| d.underline())
                                .child(brief.unwrap_or(n))
                        }))
                        .when(!squeezed && !adapter.pick, |d| {
                            d.child(tile_foot(
                                L("reached by", "входящих"),
                                adapter.incoming.to_string(),
                                false,
                                &p,
                            ))
                        })
                        // No one comes in without an adapter: the foot leads to where another
                        // one is chosen, the first row of Settings → Network.
                        .when(adapter.pick, |d| {
                            d.child(
                                div()
                                    .id("hero-adapter-pick")
                                    .mt_auto()
                                    .text_size(theme::fs(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .whitespace_nowrap()
                                    .cursor_pointer()
                                    .key_stop()
                                    .hover(|s| s.underline())
                                    .tooltip(tip(L(
                                        "Settings → Network → Adapter",
                                        "Настройки → Сеть → Адаптер",
                                    )))
                                    .child(L("Choose the adapter ›", "Выбрать адаптер ›"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.model.update(cx, |m, cx| m.pick_adapter(cx));
                                    })),
                            )
                        });
                let copies_tile = tile(&p)
                    .map(sized)
                    .flex_shrink_0()
                    .child(tile_head(
                        L("Copies", "Копии"),
                        Some((L("given away in all", "отдано всего").to_owned(), false)),
                        false,
                        &p,
                    ))
                    .child(readout(copies_led, copies_unit, small_size(), &p))
                    .children(road);
                vec![
                    (Tile::Adapter, adapter_tile.into_any_element()),
                    (Tile::Copies, copies_tile.into_any_element()),
                ]
            }
        };

        // The tiles in the user's order.
        let mut els: Vec<(Tile, AnyElement)> = smalls;
        els.push((Tile::Speed, main.into_any_element()));
        els.push((Tile::Today, today_tile.into_any_element()));
        let mut placed = Vec::new();
        for t in fitting(&order, self.row_w.get()).iter() {
            if let Some(pos) = els.iter().position(|(x, _)| x == t) {
                let (_, el) = els.swap_remove(pos);
                placed.push(self.place_tile(*t, el, stretch, cx));
            }
        }
        // The tiles' titles are at the top of the window: the menu always opens downward.
        let live = self
            .menu
            .as_ref()
            .map(|(menu, at, _)| (menu.clone(), *at, true));
        let gone = self.menu_gone.clone().map(|(menu, at)| (menu, at, false));
        let menu = menu_v.zip(live.or(gone)).map(|(v, (menu, at, live))| {
            let card = div()
                .relative()
                .debug_selector(|| "hero-menu".into())
                .child(menu)
                // On its way out it is only a picture: a clear sheet over it takes the clicks.
                .when(!live, |d| {
                    d.child(
                        div()
                            .id("hero-menu-gone")
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .occlude(),
                    )
                });
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(anim::popped(card, v, false)),
            )
            .with_priority(2)
        });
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
        .absolute()
        .top_0()
        .left_0()
        .size_full();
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
                // The app binds Esc after the kit does, so in a tile's menu Esc comes here as
                // CloseTop, not as the menu's own Cancel: close it the way Cancel would.
                if let Some((menu, _, _)) = &this.menu {
                    let menu = menu.clone();
                    menu.update(cx, |_, cx| cx.emit(DismissEvent));
                    let back = this.menu_back.take().unwrap_or_else(|| this.focus.clone());
                    window.focus(&back, cx);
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

/// The sign of an event over the chart (round 13, «Знаки»), so its shape speaks without its
/// colour: ▲ the adapter went away, ✓ a copy, a check or a download done, ! a tracker or the
/// port, ✕ an error. The icon's key and whether its solid twin is drawn.
fn mark_sign(k: EventKind) -> (&'static str, bool) {
    use EventKind::*;
    match k {
        AdapterLost => ("triangle", true),
        FirstCopy | Copies | CheckDone | DownloadDone | RatioReached | AdapterBack => {
            ("check", false)
        }
        TorrentError | SessionError => ("x", false),
        TrackerError | PortFallback | Added | Removed | Upload => ("circle-alert", false),
    }
}

/// The side of a mark's target and of the disc its sign sits on.
const MARK_HIT: f32 = 24.;
const MARK_DISC: f32 = 16.;
/// How near two signs of a long chart may stand: its events are many, and a row of signs side by
/// side says nothing.
const MARK_FAR: f32 = 36.;

/// The side of a mark's sign at this display scale: 13 px, in whole device pixels so it stays
/// as crisp as the icon set's own sizes (`icons::SIZES` has no 13).
fn mark_side(scale: f32) -> f32 {
    (13. * scale).round() / scale
}

/// Which events share a sign: two nearer than `gap` would cover each other. Each group is its
/// sign's events, the gravest first (the newest of equals); the sign stands at that one's time.
/// `marks`: where each event is and its tone, newest first.
fn signs(marks: &[(f32, EventTone)], gap: f32) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..marks.len()).collect();
    order.sort_by_key(|&i| match marks[i].1 {
        EventTone::Red => 0,
        EventTone::Amber => 1,
        EventTone::Green => 2,
        EventTone::Blue | EventTone::Gray => 3,
    });
    let mut out: Vec<Vec<usize>> = Vec::new();
    for i in order {
        let far = |g: &Vec<usize>| (marks[g[0]].0 - marks[i].0).abs();
        match out
            .iter_mut()
            .filter(|g| far(g) < gap)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
        {
            Some(g) => g.push(i),
            None => out.push(vec![i]),
        }
    }
    out
}

/// How many events a sign's label tells; the rest are a number.
const MARK_LINES: usize = 3;

/// The sign of an event over the chart, riding over the tops of the columns on a small disc of
/// the tile's colour (so it reads over a column too). Under the pointer its 24 px target lights
/// and the label says when, what, and that a click opens the journal at it. `told`: the event
/// and those that share its sign (`signs`).
#[allow(clippy::too_many_arguments)]
fn event_mark(
    told: &[&EngineEvent],
    span: ChartSpan,
    i: usize,
    x: f32,
    show: bool,
    to_torrent: bool,
    sign: f32,
    p: &Palette,
    cx: &Context<HeroView>,
) -> AnyElement {
    let e = told[0];
    let tone = event_tone(e);
    let line = |e: &EngineEvent| {
        let text = format!(
            "{} · {}{}",
            moment(e.at_unix, span, false),
            e.name
                .as_ref()
                .map(|n| format!("{n}: "))
                .unwrap_or_default(),
            event_text(e)
        );
        div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if event_tone(e) == EventTone::Red {
                p.red
            } else {
                p.text
            })
            .child(text)
    };
    let more = told.len().saturating_sub(MARK_LINES);
    let key = (e.at_unix, i);
    let label_el = div()
        .debug_selector(|| "hero-ev-label".to_owned())
        .max_w(theme::fs(540.))
        .px(px(9.))
        .py(px(6.))
        .rounded(theme::r(8.))
        .bg(p.menu)
        .border_1()
        .border_color(p.line_2)
        .shadow(p.shadow())
        .flex()
        .flex_col()
        .gap(px(2.))
        .text_size(theme::fs(11.5))
        .children(told.iter().take(MARK_LINES).map(|e| line(e)))
        .when(more > 0, |d| {
            d.child(div().text_color(p.text_2).child(match crate::i18n::lang() {
                crate::i18n::Lang::En => format!("and {more} more"),
                crate::i18n::Lang::Ru => format!("и\u{a0}ещё {more}"),
            }))
        })
        .child(div().text_color(p.text_2).child(if to_torrent {
            L(
                "Click to open the journal at this event",
                "Щёлкните\u{a0}— откроется журнал на\u{a0}этом событии",
            )
        } else {
            L(
                "Click to open the event journal at this event",
                "Щёлкните\u{a0}— откроется общий журнал на\u{a0}этом событии",
            )
        }));
    // Under the sign, over the columns (the figure above stays in sight), and never past the
    // window's edge.
    let label_el = div()
        .absolute()
        .top(px(MARK_HIT + 2.))
        .left_0()
        .child(
            deferred(
                anchored()
                    .snap_to_window_with_margin(px(8.))
                    .child(label_el),
            )
            .with_priority(1),
        );
    let (icon, solid) = mark_sign(e.kind);
    let color = tone_color(tone, p);
    let ev = e.clone();
    let (hot, ring) = (p.raise_2, p.line_2);
    div()
        .id(SharedString::from(format!("hero-ev-{i}")))
        .debug_selector(move || format!("hero-ev-{i}"))
        .absolute()
        // The sign's middle a little above the columns' tops: it rides over them.
        .top(px(MARKS_H * 0.6 - MARK_HIT / 2.))
        .left(px(x - MARK_HIT / 2.))
        .size(px(MARK_HIT))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .key_stop()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.hover_mark = None;
            this.model.update(cx, |m, cx| m.show_event(&ev, cx));
        }))
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered {
                this.hover_mark = Some(key);
            } else if this.hover_mark == Some(key) {
                this.hover_mark = None;
            }
            cx.notify();
        }))
        .child(
            div()
                .size(px(if show { MARK_HIT } else { MARK_DISC }))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .map(|d| {
                    if show {
                        d.bg(hot).border_1().border_color(ring)
                    } else {
                        d.bg(p.bg_2)
                    }
                })
                .child(
                    gpui_kit::svg()
                        .path(theme::icon_path(icon, solid))
                        .size(px(sign))
                        .flex_shrink_0()
                        .text_color(color),
                ),
        )
        .when(show, |el| el.child(label_el))
        .into_any_element()
}

/// Compact 52 px horizontal telemetry bar (`Ctrl+H`) when the chart is collapsed.
fn render_compact_hero(
    m: &AppModel,
    mode: Kind,
    p: &Palette,
    cx: &Context<HeroView>,
) -> impl IntoElement {
    let snap = m.snap.as_deref();
    let value = snap.map_or(0, |s| match (mode, s.sample) {
        (Kind::Air, Some(smp)) => smp.air_up,
        (Kind::Intake, Some(smp)) => smp.down,
        (Kind::Air, None) => air_speed(s),
        (Kind::Intake, None) => s.down_bps,
    });
    let (num, unit) = if value > 0 {
        speed_parts(value)
    } else {
        ("0".to_owned(), L("B/s", "Б/с").to_owned())
    };
    let day = m.daily.iter().find(|d| d.date == today_key());
    let list = m.torrents_of(mode);
    let mut kpis: Vec<(String, String)> = Vec::new();
    match mode {
        Kind::Air => {
            if let Some(d) = day {
                kpis.push((L("Today", "Сегодня").to_owned(), bytes(d.air_up())));
            }
            let giving = list.iter().filter(|t| t.up_bps > 0).count();
            kpis.push((
                L("Sending", "Отдают").to_owned(),
                format!("{giving} / {}", list.len()),
            ));
        }
        Kind::Intake => {
            if let Some(d) = day {
                kpis.push((L("Today", "Сегодня").to_owned(), bytes(d.down)));
            }
            let active = list
                .iter()
                .filter(|t| t.state == StateName::Downloading)
                .count();
            kpis.push((L("Downloading", "Качается").to_owned(), active.to_string()));
        }
    }

    div()
        .id("hero-compact")
        .relative()
        .h(px(COMPACT_H))
        .w_full()
        .flex_shrink_0()
        .font_features(theme::tnum())
        .bg(p.bg_2)
        .border_b_1()
        .border_color(p.line)
        .px(px(24.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .when(value > 0, |this| {
                            this.child(motion::status_dot(6., p.k, true))
                        })
                        .child(
                            div()
                                .text_size(theme::fs(11.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.k)
                                .child(if mode == Kind::Air {
                                    L("AIR · UPLOAD", "ЭФИР · ОТДАЧА")
                                } else {
                                    L("DOWNLOAD", "ПРИЁМ")
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(5.))
                        .font_family(theme::font_display())
                        .child(
                            div()
                                .text_size(theme::fs(22.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if value > 0 { p.text } else { p.faint })
                                .child(num),
                        )
                        .child(
                            div()
                                .text_size(theme::fs(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_2)
                                .child(unit),
                        ),
                )
                .children(kpis.into_iter().map(|(label, val)| {
                    div()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(theme::r(6.))
                        .bg(p.raise)
                        .border_1()
                        .border_color(p.line)
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(theme::fs(12.))
                        .child(div().text_color(p.text_3).child(label))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .child(val),
                        )
                })),
        )
        .child(
            div()
                .id("hero-expand")
                .h(px(28.))
                .px(px(9.))
                .rounded(theme::r(6.))
                .bg(p.raise_2)
                .border_1()
                .border_color(p.line)
                .flex()
                .items_center()
                .gap(px(5.))
                .text_size(theme::fs(12.))
                .text_color(p.text_2)
                .cursor_pointer()
                .key_stop()
                .hover(|s| s.bg(p.raise_3).text_color(p.text))
                .active(|s| s.bg(anim::pressed(p.raise_3, p.text)).text_color(p.text))
                .child(theme::svg_icon_inherit("chevrons-down", 12.))
                .child(L("Chart", "График"))
                .tooltip(tip(L(
                    "Expand chart (Ctrl+H)",
                    "Развернуть график (Ctrl+H)",
                )))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| m.toggle_hero_compact(cx));
                })),
        )
}

/// What the chart counted: for how long BoltTorrent ran in each step, the series it draws, and
/// for downloads the disk's.
struct Counted<'a> {
    secs: &'a [u32],
    series: &'a [u64],
    disk: Option<&'a [u64]>,
}

/// What the pointer reads off the chart at `x`, over column `c`: the second under it in the half
/// hour, the column's average on the longer charts, or that BoltTorrent was not running.
fn readout_at(
    of: Counted,
    span: ChartSpan,
    cols: &[Option<f64>],
    axis: &Axis,
    x: f32,
    c: usize,
) -> String {
    let offset = axis.total.saturating_sub(of.series.len());
    let off = L("BoltTorrent was not running", "BoltTorrent не работал");
    if span == ChartSpan::HalfHour {
        let t = axis.t_of(x);
        let i = axis.step_of(t).checked_sub(offset);
        let ran = i.and_then(|i| of.secs.get(i)).is_some_and(|s| *s > 0);
        let v = i.and_then(|i| of.series.get(i)).copied().unwrap_or(0);
        let said = if ran { speed(v) } else { off.to_owned() };
        return format!("{} · {said}", clock(t, true));
    }
    let said = match cols.get(c).copied().flatten() {
        Some(v) if v >= 1. => format!("{} {}", L("on average", "в среднем"), speed(v as u64)),
        Some(_) => L("quiet", "тихо").to_owned(),
        None => {
            // Before the first step that was ever counted nobody knows.
            let first = of.secs.iter().position(|s| *s > 0).map(|i| i + offset);
            let known = first.is_some_and(|i| steps_of(c, cols.len(), axis.total).end > i);
            if known { off } else { L("not counted yet", "ещё не считали") }.to_owned()
        }
    };
    format!("{} · {said}", moment(axis.column(c, cols.len()), span, false))
}

/// Where a bubble `w` wide begins beside the band `a`–`b`: after it, else before it, and always
/// inside `room`, the window's edges.
fn bubble_x((a, b): (f32, f32), w: f32, room: (f32, f32)) -> f32 {
    let (after, before) = (b + 10., a - 10. - w);
    let x = if after + w > room.1 && before >= room.0 {
        before
    } else {
        after
    };
    x.min(room.1 - w).max(room.0)
}

/// `.bubble`: what moved in the brushed stretch and who moved the most; `shown` 0..1 as it
/// rises in.
#[allow(clippy::too_many_arguments)]
fn bubble(
    brush: Brush,
    span: ChartSpan,
    band: (f32, f32),
    room: (f32, f32),
    axis: &Axis,
    of: Counted,
    mode: Kind,
    shares: Option<&[WindowShare]>,
    shown: f32,
    window: &mut Window,
    p: &Palette,
) -> AnyElement {
    let offset = axis.total.saturating_sub(of.series.len());
    let steps = axis.step_of(brush.from)..=axis.step_of(brush.to);
    let over = |v: &[u64]| -> u64 {
        let at = |i: usize| v.get(i.checked_sub(offset)?).copied();
        steps.clone().filter_map(at).sum()
    };
    let sum = over(of.series);
    let sum_disk = of.disk.map_or(0, over);
    let ran = steps
        .clone()
        .filter_map(|i| of.secs.get(i.checked_sub(offset)?))
        .any(|s| *s > 0);
    let moved = |s: &WindowShare| if mode == Kind::Air { s.up } else { s.down };
    let mine: Vec<&WindowShare> = shares
        .unwrap_or_default()
        .iter()
        .filter(|s| s.air == (mode == Kind::Air) && moved(s) > 0)
        .collect();
    // The steps of the long charts remember the largest torrents alone.
    let cut = mine.iter().map(|s| moved(s)).sum::<u64>() < sum / 100 * 98;

    let bold = |t: String| {
        div()
            .text_color(p.text)
            .font_weight(FontWeight::BOLD)
            .child(t)
    };
    let plain = |t: String| div().child(t);
    // The line wraps only between its facts, and a separator stays at the end of the fact
    // before it: a wrapped line never starts with «·».
    let fact = || div().flex().gap(px(4.));
    // A long chart's stretch ends where its last step does.
    let when = stretch(brush.from, brush.to + u64::from(axis.step > 1), span);
    let mut line = format!("{when} · ");
    let mut first = div()
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .child(fact().child(bold(when)).child(plain("·".to_owned())));
    if mode == Kind::Air {
        line += &format!("{} {}", L("sent", "ушло"), bytes(sum));
        first = first.child(
            fact()
                .child(plain(L("sent", "ушло").to_owned()))
                .child(bold(bytes(sum))),
        );
    } else {
        let disk = format!("{} {}", L("to disk", "на диск"), bytes(sum_disk));
        line += &format!("{} {} · {disk}", L("received", "пришло"), bytes(sum));
        first = first
            .child(
                fact()
                    .child(plain(L("received", "пришло").to_owned()))
                    .child(bold(bytes(sum)))
                    .child(plain("·".to_owned())),
            )
            .child(plain(disk));
    }

    let second = match (shares, mine.first()) {
        (None, _) => L("working out who…", "считаем, кто…").to_owned(),
        (Some(_), Some(top)) => {
            let peers = if mode == Kind::Air && top.peers_max > 0 {
                let n = count(
                    top.peers_max as u64,
                    ["peer", "peers"],
                    ["пира", "пиров", "пиров"],
                );
                match crate::i18n::lang() {
                    crate::i18n::Lang::En => format!(", up to {n}"),
                    crate::i18n::Lang::Ru => format!(", до {n}"),
                }
            } else {
                String::new()
            };
            format!(
                "{}{}: {}{peers}",
                if mine.len() > 1 {
                    L("most: ", "больше всех — ")
                } else {
                    ""
                },
                top.name,
                bytes(moved(top)),
            )
        }
        // Hours taken from the daily totals at the first start with a long history.
        (Some(_), None) if sum > 0 => L(
            "which torrents those were was not kept",
            "какие это были торренты, не записано",
        )
        .to_owned(),
        (Some(_), None) if !ran => L(
            "BoltTorrent was not running then",
            "BoltTorrent тогда не работал",
        )
        .to_owned(),
        (Some(_), None) => L(
            "nothing moved in this time",
            "в это время ничего не передавалось",
        )
        .to_owned(),
    };
    let third = (mine.len() > 1).then(|| {
        let n = count(
            (mine.len() - 1) as u64,
            ["more", "more"],
            ["раздача", "раздачи", "раздач"],
        );
        match (crate::i18n::lang(), cut) {
            (Lang::En, false) => format!("and {n}, highlighted in the list"),
            (Lang::En, true) => format!("and {n} of the largest, highlighted in the list"),
            (Lang::Ru, false) => format!("и ещё {n} — подсвечены в списке"),
            (Lang::Ru, true) => format!("и ещё {n} из самых крупных — подсвечены в списке"),
        }
    });

    // As wide as its longest line: a narrow tile does not squeeze it, the window alone does.
    let size = theme::fs(12.);
    // The tile's figures are tabular: a «1» takes the room of any other.
    let wide = |t: &str, w| text_width(window, &t.replace('1', "0"), size, w);
    let w = (wide(&line, FontWeight::BOLD) + 8.)
        .max(wide(&second, FontWeight::NORMAL))
        .max(third.as_ref().map_or(0., |t| wide(t, FontWeight::NORMAL)));
    let w = (w.ceil() + 27.).min(440. * size.as_f32() / 12.).min(room.1 - room.0);

    let el = div()
        .id("hero-bubble")
        .debug_selector(|| "hero-bubble".into())
        .absolute()
        .bottom(px(chart_h() + 8.))
        .left(px(bubble_x(band, w, room)))
        .w(px(w))
        .px(px(12.))
        .py(px(8.))
        .rounded(theme::r(8.))
        .border_1()
        .border_color(p.line_2)
        .bg(p.surface)
        .shadow(p.shadow_sm())
        .text_size(theme::fs(12.))
        .line_height(theme::fs(18.6))
        .text_color(p.text_2)
        .child(first)
        .child(
            div()
                .text_color(p.text)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(second),
        )
        .children(third.map(|t| div().text_color(p.text_3).child(t)));
    motion::rise_by(el, shown, 6.).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_row_lets_the_last_small_tiles_go_and_keeps_the_speed() {
        let order = [Tile::Today, Tile::Speed, Tile::Queue, Tile::Upload];
        // Not measured yet, or wide: all of them (250 + 3 × 174 + 3 × 10 = 802).
        assert_eq!(fitting(&order, 0.), order.to_vec());
        assert_eq!(fitting(&order, 802.), order.to_vec());
        assert_eq!(
            fitting(&order, 801.),
            vec![Tile::Today, Tile::Speed, Tile::Queue]
        );
        // Three need 250 + 2 × 174 + 2 × 10 = 618.
        assert_eq!(
            fitting(&order, 618.),
            vec![Tile::Today, Tile::Speed, Tile::Queue]
        );
        assert_eq!(fitting(&order, 617.), vec![Tile::Today, Tile::Speed]);
        assert_eq!(fitting(&order, 300.), vec![Tile::Speed]);
        // Without the speed tile one small tile always stays.
        assert_eq!(
            fitting(&[Tile::Queue, Tile::Upload], 100.),
            vec![Tile::Queue]
        );
    }

    fn ev(at: u64, kind: EventKind) -> EngineEvent {
        EngineEvent {
            id: 0,
            at_unix: at,
            kind,
            info_hash: None,
            name: None,
            text: String::new(),
            scope: None,
            hidden: false,
        }
    }

    #[test]
    fn columns_skip_the_time_before_the_history() {
        // 600 s of history: the first two thirds of the columns have none.
        let vals = vec![100u64; 600];
        let c = columns(&vals, &[1; 600], 1800, 30);
        assert_eq!(c.len(), 30);
        assert!(c[..19].iter().all(Option::is_none));
        assert!(
            c[21..]
                .iter()
                .all(|v| v.is_some_and(|v| (v - 100.).abs() < 1e-9))
        );
    }

    /// A long chart: a column is the average over the time BoltTorrent ran, and the time it did
    /// not is a gap, whatever is around it.
    #[test]
    fn columns_average_the_time_it_ran_and_leave_the_gaps() {
        // Twelve hours of a week (672 steps of 15 minutes), 28 columns of six hours.
        let (mut vals, mut secs) = (vec![0u64; 672], vec![900u32; 672]);
        vals[..24].fill(900 * 1000);
        // A night closed, and a step it ran for a minute of.
        secs[24..48].fill(0);
        secs[48..71].fill(0);
        (secs[71], vals[71]) = (60, 60 * 500);
        let c = columns(&vals, &secs, 672, 28);
        assert_eq!(c[..4], [Some(1000.), None, Some(500.), Some(0.)]);
        // Every column has a step of its own in the widest tile there is.
        for span in ChartSpan::ALL {
            let total = (span.secs() / span.step()) as usize;
            let n = 3840 / PITCH as usize;
            assert!((0..n).all(|c| steps_of(c, n, total).end <= total), "{span:?}");
            assert!(total >= n, "{span:?}");
        }
    }

    #[test]
    fn a_single_busy_second_lights_its_column() {
        let mut vals = vec![0u64; 1800];
        vals[900] = 4000;
        let c = columns(&vals, &[1; 1800], 1800, 40);
        let busy: Vec<_> = c.iter().filter(|v| v.is_some_and(|v| v > 0.)).collect();
        assert_eq!(busy.len(), 1);
        let peak = c.iter().flatten().fold(0f64, |a, &b| a.max(b));
        assert_eq!(level(Some(peak), peak), 1.);
        assert!(level(Some(peak / 1e6), peak) > 0., "any traffic shows");
        assert!((level(Some(peak / 4.), peak) - 0.25).abs() < 1e-6);
        assert_eq!(level(Some(0.), peak), 0.);
        assert_eq!(level(None, peak), 0.);
    }

    #[test]
    fn lost_spans_pair_losses_with_returns() {
        // Newest first, as the journal comes.
        let events = vec![
            ev(500, EventKind::AdapterLost),
            ev(300, EventKind::AdapterBack),
            ev(100, EventKind::AdapterLost),
        ];
        assert_eq!(
            lost_spans(&events, 900, false),
            vec![(100, 300), (500, 900)]
        );
        // The adapter is back up: the open loss is not drawn to now.
        assert_eq!(lost_spans(&events, 900, true), vec![(100, 300)]);
    }

    #[test]
    fn axis_maps_both_ways() {
        let a = Axis::new(ChartSpan::HalfHour, 10_000, 1799.);
        assert_eq!(a.start, 10_000 - 1799);
        assert!((a.x_of(a.start)).abs() < 1e-3);
        assert!((a.x_of(10_000) - 1799.).abs() < 1e-3);
        assert_eq!(a.t_of(-50.), a.start);
        assert_eq!(a.t_of(5000.), 10_000);
        assert_eq!(a.t_of(a.x_of(9_000)), 9_000);
    }

    /// The longer charts end with the step that runs now, and a brush takes whole steps.
    #[test]
    fn a_long_axis_ends_with_the_step_that_runs_now() {
        let now = 1_797_249_600 + 1234;
        for span in ChartSpan::ALL {
            let (step, w) = (span.step(), 350.);
            let a = Axis::new(span, now, w);
            let end = now / step * step + step;
            assert_eq!(end - a.start, span.secs(), "{span:?}");
            assert!(a.x_of(now) <= w + 0.01 && a.x_of(now) > w * 0.99, "{span:?}");
            assert_eq!(a.step_of(now), a.total - 1);
            assert_eq!((a.column(0, 55), a.column(55, 55)), (a.start, end));
            let t = a.start + span.secs() / 3;
            assert!(a.t_of(a.x_of(t)).abs_diff(t) <= span.secs() / 1_000_000 + 1, "{span:?}");
            let b = a.brush(t, t + span.secs() / 10);
            assert_eq!((b.from % step, (b.to + 1) % step), (0, 0), "{span:?}");
            assert!(b.from <= t && b.to >= t + span.secs() / 10);
        }
    }

    #[test]
    fn the_bubble_stays_in_the_window() {
        // The leftmost tile of a wide window, then the rightmost of a narrow one.
        let room = (-20., 1200.);
        assert_eq!(bubble_x((100., 150.), 300., room), 160.);
        assert_eq!(bubble_x((300., 350.), 300., room), 360.);
        let room = (-500., 360.);
        assert_eq!(bubble_x((100., 150.), 300., room), -210.);
        // Neither side has the place: as far as the window goes.
        assert_eq!(bubble_x((100., 150.), 300., (-20., 360.)), 60.);
        assert_eq!(bubble_x((0., 350.), 390., (-20., 370.)), -20.);
    }

    #[test]
    fn times_say_the_day_where_the_chart_has_several() {
        use chrono::TimeZone as _;
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::Ru);
        let at = |d, h, m| {
            let t = chrono::Local.with_ymd_and_hms(2026, 12, d, h, m, 7).unwrap();
            t.timestamp() as u64
        };
        let (a, b, c) = (at(3, 18, 0), at(3, 21, 30), at(4, 3, 0));
        assert_eq!(moment(a, ChartSpan::HalfHour, true), "18:00:07");
        assert_eq!(moment(a, ChartSpan::Day, true), "18:00:07");
        assert_eq!(moment(a, ChartSpan::Week, true), "чт 18:00");
        assert_eq!(moment(a, ChartSpan::Month, false), "3\u{a0}дек, 18:00");
        assert_eq!(stretch(a, b, ChartSpan::Hours12), "18:00–21:30");
        assert_eq!(stretch(a, c, ChartSpan::Hours12), "18:00–03:00");
        assert_eq!(stretch(a, b, ChartSpan::Week), "чт 18:00–21:30");
        assert_eq!(stretch(a, c, ChartSpan::Week), "чт 18:00 – пт 03:00");
        crate::i18n::set_lang(Lang::En);
    }

    /// The tip tells a quiet time from one BoltTorrent was closed, and both from the time
    /// before anything was counted.
    #[test]
    fn the_tip_tells_quiet_from_closed_from_unknown() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::Ru);
        let axis = Axis::new(ChartSpan::Week, 1_797_249_600, 28.);
        let (mut vals, mut secs) = (vec![0u64; 672], vec![0u32; 672]);
        secs[48..].fill(900);
        vals[72..96].fill(900 << 20);
        secs[96..120].fill(0);
        let cols = columns(&vals, &secs, 672, 28);
        let said = |c: usize| {
            let of = Counted { secs: &secs, series: &vals, disk: None };
            let text = readout_at(of, ChartSpan::Week, &cols, &axis, c as f32, c);
            text.split_once(" · ").unwrap().1.to_owned()
        };
        assert_eq!(said(0), "ещё не считали");
        assert_eq!(said(2), "тихо");
        assert_eq!(said(3), "в среднем 1,0\u{a0}МБ/с");
        assert_eq!(said(4), "BoltTorrent не работал");
        // The half hour reads the second, and has fewer of them at first.
        let axis = Axis::new(ChartSpan::HalfHour, 10_000, 1799.);
        let of = |secs: &'static [u32]| Counted { secs, series: &[2048, 0, 2048], disk: None };
        let at = |secs, x| readout_at(of(secs), ChartSpan::HalfHour, &[], &axis, x, 0);
        assert!(at(&[1, 1, 1], 1799.).ends_with("2,0\u{a0}КБ/с"));
        assert!(at(&[1, 0, 1], 1798.).ends_with("не работал"));
        assert!(at(&[1, 1, 1], 1000.).ends_with("не работал"));
        crate::i18n::set_lang(Lang::En);
    }

    #[test]
    fn marks_follow_the_tab() {
        let half = ChartSpan::HalfHour;
        assert!(marked(Kind::Air, half, EventKind::AdapterLost));
        assert!(!marked(Kind::Intake, half, EventKind::AdapterLost));
        assert!(marked(Kind::Intake, half, EventKind::DownloadDone));
        assert!(!marked(Kind::Air, half, EventKind::Added));
        // What comes by the dozen has no place over a month.
        assert!(marked(Kind::Air, ChartSpan::Hours12, EventKind::TrackerError));
        assert!(!marked(Kind::Air, ChartSpan::Month, EventKind::TrackerError));
        assert!(marked(Kind::Air, ChartSpan::Month, EventKind::AdapterLost));
    }

    /// «Знаки»: the four kinds of Air's marks have four shapes, and every marked event of
    /// either tab has one of them, drawn from the set.
    #[test]
    fn every_mark_has_a_sign_and_the_four_kinds_differ() {
        use EventKind::*;
        let lost = mark_sign(AdapterLost);
        assert_eq!(lost, ("triangle", true), "▲ solid");
        assert_eq!(mark_sign(FirstCopy).0, "check");
        assert_eq!(mark_sign(CheckDone).0, "check");
        assert_eq!(mark_sign(TrackerError).0, "circle-alert");
        assert_eq!(mark_sign(TorrentError).0, "x");
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let side = mark_side(scale);
            assert_eq!(side * scale, (side * scale).round(), "whole pixels at {scale}");
            assert!((12.5..=13.5).contains(&side), "{side} at {scale}");
        }
        let four: std::collections::HashSet<_> =
            [AdapterLost, FirstCopy, TrackerError, TorrentError]
                .into_iter()
                .map(|k| mark_sign(k).0)
                .collect();
        assert_eq!(four.len(), 4);
        let all = [
            AdapterLost, AdapterBack, PortFallback, TrackerError, CheckDone, DownloadDone,
            FirstCopy, RatioReached, Added, Removed, TorrentError, SessionError, Copies, Upload,
        ];
        for k in all {
            let half = ChartSpan::HalfHour;
            if marked(Kind::Air, half, k) || marked(Kind::Intake, half, k) {
                let (icon, solid) = mark_sign(k);
                assert!(crate::icons::find(&format!("icons/{icon}.svg")).is_some(), "{k:?}");
                assert!(crate::icons::find(&crate::icons::path(icon, solid)).is_some(), "{k:?}");
            }
        }
    }

    /// Signs never cover each other: events too near for two share the gravest one's, at its
    /// time, and none is lost.
    #[test]
    fn near_events_share_the_gravest_ones_sign() {
        use EventTone::*;
        // Newest first: the port and the return just after the loss, a copy far from them.
        let marks = [(212., Gray), (211., Amber), (200., Red), (40., Green)];
        assert_eq!(signs(&marks, 16.), vec![vec![2, 1, 0], vec![3]]);
        // Equals: the newest. Just far enough: two signs.
        assert_eq!(signs(&[(50., Red), (45., Red)], 16.), vec![vec![0, 1]]);
        assert_eq!(signs(&[(50., Red), (34., Red)], 16.), vec![vec![0], vec![1]]);
        // A long row of them: the signs keep their distance.
        let row: Vec<(f32, EventTone)> = (0..40).map(|i| (i as f32 * 5., Amber)).collect();
        let got = signs(&row, 16.);
        assert_eq!(got.iter().map(Vec::len).sum::<usize>(), row.len());
        for (a, g) in got.iter().enumerate() {
            for h in &got[a + 1..] {
                assert!((row[g[0]].0 - row[h[0]].0).abs() >= 16.);
            }
        }
    }

    #[test]
    fn units_split_off_the_number() {
        assert_eq!(split_unit("18.7 GB".into()), ("18.7".into(), "GB".into()));
        assert_eq!(split_unit("0".into()), ("0".into(), String::new()));
    }
}
