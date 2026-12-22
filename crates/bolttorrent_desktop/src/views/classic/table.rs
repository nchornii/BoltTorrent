//! The table of torrents (`.t-cols` of variant A): # | name | size | progress | status | seeds |
//! peers | down | up | left | ratio. A header sorts by its column and turns the order round on
//! a second click; rows are picked with a click, Ctrl, Shift and the keys of Tablo's list; the
//! row menu is Tablo's, in a gpui-component popup. Narrow windows let the less important
//! columns go, down to the 960 px minimum.
//!
//! The columns are the user's (`layout::ClassicLayout`): a header dragged sideways moves its
//! column, an edge dragged resizes the column it belongs to (a double click fits it to what it
//! shows), a right click on the header shows and hides columns.

use std::{cmp::Ordering, collections::HashMap};

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, DragMoveEvent, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    Point, SharedString, StatefulInteractiveElement as _, Styled as _, TextRun, Transformation,
    Window, div, prelude::FluentBuilder as _, px, radians,
};

use crate::{
    api::{ContentHint, Kind, StateName, Torrent},
    format::{bytes, duration, speed, when},
    i18n::{L, Lang, lang},
    layout::{self, COL_GAP as GAP, COL_PAD as PAD, ClassicLayout, GroupBy, NAME_MIN, PaneDock, RowOpen},
    model::{Gate, SettingsSection, SortKey},
    motion,
    stops::Stop,
    theme::{self, Palette, mix},
    views::{
        drag, hints,
        list::{
            self as tablo,
            menu::{self, Entry, Item, Pick, RowAct, row_menu},
            sort::{cmp_names, order_key, share_of, sorted_in},
        },
    },
};

use super::{
    ClassicView, Frame, LIST, Pop, anim,
    groups::{self, Line, cmp_labels},
    labels::RowsMove,
    pop, row_actions, site,
    ui::{self, cat_color, look_of, tok, two},
};

pub use crate::layout::Column as Col;

pub fn head_height() -> f32 {
    theme::grow(theme::fit().head)
}
pub fn row_height() -> f32 {
    theme::grow(theme::fit().row)
}

/// A header being dragged to another place among the columns.
#[derive(Clone, Copy)]
pub(super) struct ColumnMove(Col);

/// A column's edge being dragged (its numbers are in `ClassicView::resizing`).
#[derive(Clone, Copy)]
pub(super) struct ColumnResize;

/// The sideways thumb of a table with every column, dragged.
#[derive(Clone, Copy)]
struct WideDrag;

/// Where a column's resize began: the column, which way widens it, the pointer's x, the width
/// and how much the name had above its minimum.
#[derive(Clone, Copy, Debug)]
pub(super) struct Resize {
    col: Col,
    sign: f32,
    x0: f32,
    w0: f32,
    room: f32,
}

impl Col {
    pub(crate) fn right(self) -> bool {
        matches!(
            self,
            Col::Size
                | Col::Seeds
                | Col::Peers
                | Col::Down
                | Col::Up
                | Col::Eta
                | Col::Ratio
                | Col::Left
                | Col::Downloaded
                | Col::Uploaded
                | Col::Seeding
                | Col::Added
                | Col::Finished
                | Col::Availability
        )
    }

    /// Big numbers first on the first click.
    pub(crate) fn first_desc(self) -> bool {
        matches!(
            self,
            Col::Size
                | Col::Progress
                | Col::Seeds
                | Col::Peers
                | Col::Down
                | Col::Up
                | Col::Ratio
                | Col::Left
                | Col::Downloaded
                | Col::Uploaded
                | Col::Seeding
                | Col::Added
                | Col::Finished
                | Col::Limits
                | Col::Availability
                | Col::Day
        )
    }

    /// An order that speeds do not move; the others are worked out again every few seconds.
    fn steady(self) -> bool {
        matches!(
            self,
            Col::Num | Col::Name | Col::Size | Col::Status | Col::Added | Col::Finished
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sort {
    pub col: Col,
    pub desc: bool,
    /// The column sorted by before, which orders the ties (qBittorrent 5.3's secondary sort
    /// column), and its way.
    pub then: Option<(Col, bool)>,
}

impl Default for Sort {
    fn default() -> Self {
        Sort {
            col: Col::Num,
            desc: false,
            then: None,
        }
    }
}

impl Sort {
    /// The order the layout keeps.
    pub(super) fn of(l: &ClassicLayout) -> Sort {
        Sort {
            col: l.sort.0,
            desc: l.sort.1,
            then: l.then,
        }
    }

    /// A click on a header: the same column turns round, another starts its own way and the
    /// one before orders its ties.
    fn click(self, col: Col) -> Sort {
        if self.col == col {
            Sort {
                desc: !self.desc,
                ..self
            }
        } else {
            Sort {
                col,
                desc: col.first_desc(),
                then: (self.col != Col::Num).then_some((self.col, self.desc)),
            }
        }
    }
}

fn size_of(t: &Torrent) -> u64 {
    match t.kind {
        Kind::Intake => t.selected_bytes,
        Kind::Air => t.total_bytes,
    }
}

/// Connected seeds (peers with every piece) and the swarm's seeds as the tracker counts them.
/// The connected count is known only when the peer list covers every connection and each
/// peer's share: a partial list would call most seeds leeches.
pub fn seeds(t: &Torrent) -> (Option<u32>, Option<u32>) {
    let whole =
        t.peers.len() as u32 >= t.peers_connected && t.peers.iter().all(|p| p.progress.is_some());
    let n = whole.then(|| {
        t.peers
            .iter()
            .filter(|p| p.progress.is_some_and(|x| x >= 0.999))
            .count() as u32
    });
    (n, t.seeders)
}

/// Connected peers that are not known seeds, and the swarm's downloaders.
pub fn leeches(t: &Torrent) -> (u32, Option<u32>) {
    let known_seeds = seeds(t).0.unwrap_or(0);
    (t.peers_connected.saturating_sub(known_seeds), t.leechers)
}

/// What went out in the last 24 hours.
pub(crate) fn day_sent(t: &Torrent) -> u64 {
    t.up_hours.iter().sum()
}

fn eta(t: &Torrent) -> Option<u64> {
    t.eta_secs
        .filter(|_| t.state == StateName::Downloading && t.down_bps > 0)
}

/// The time-left cell without an estimate, as the details pane says it: a dash where a time
/// means nothing now ([`crate::present::no_time_left`]), never at this rate for a download
/// standing still.
fn no_eta(t: &Torrent) -> &'static str {
    if crate::present::no_time_left(t) {
        "—"
    } else {
        "∞"
    }
}

/// A time left in its larger unit alone ("12 h", "3 d"), for a column too narrow for two.
fn coarse_duration(secs: u64) -> String {
    let (m, h) = (secs / 60, secs / 3600);
    if secs < 60 {
        duration(secs)
    } else if h < 1 {
        duration(m * 60)
    } else if h < 24 {
        duration(h * 3600)
    } else {
        duration(h / 24 * 86400)
    }
}

/// What is still to come of a download (none said while its files wait for a check).
pub(super) fn left(t: &Torrent) -> u64 {
    if t.finished || t.kind == Kind::Air || crate::present::share_unknown(t) {
        0
    } else {
        t.selected_bytes.saturating_sub(t.progress_bytes)
    }
}

fn tracker_of(t: &Torrent) -> Option<String> {
    t.trackers.first().map(|x| site(&x.host))
}

/// The torrent's limits in effect: its own speeds, and the ratio it stops at.
fn limits(t: &Torrent) -> String {
    let kib = |k: u32| speed(u64::from(k) * 1024);
    let mut v = Vec::new();
    v.extend(t.down_limit_kib.map(|k| format!("↓ {}", kib(k))));
    v.extend(t.up_limit_kib.map(|k| format!("↑ {}", kib(k))));
    v.extend(t.ratio_limit.map(|r| format!("{}×", two(f64::from(r)))));
    if v.is_empty() {
        "—".to_owned()
    } else {
        v.join(" · ")
    }
}

/// What a cell too narrow for it says in full under the pointer.
pub(crate) fn cell_tip(c: Col, t: &Torrent, now: u64) -> Option<String> {
    match c {
        Col::Folder => Some(t.folder.clone()),
        Col::Tracker if !t.trackers.is_empty() => Some(
            t.trackers
                .iter()
                .map(|x| x.host.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        Col::TrackerStatus => crate::present::tracker_status_tip(t),
        Col::Tags if !t.tags.is_empty() => Some(t.tags.join(", ")),
        Col::Category => t.category.clone(),
        Col::Added => Some(crate::format::ago(t.added_unix, now)),
        Col::Day => day_title(t, now),
        Col::Finished => t.finished_unix.map(|x| crate::format::ago(x, now)),
        Col::Limits => Some(limits(t)).filter(|s| s != "—"),
        _ => None,
    }
}

/// The hint of the Status cell: the word when the column cuts it, and under it the whole cause of
/// a torrent that stands (issue #39) or the text of an error.
fn state_tip(t: &Torrent, word: String, cut: bool) -> Option<String> {
    let why = match t.state {
        StateName::Error => t.error.as_deref().map(crate::present::engine_text),
        _ => crate::stops::hint(t),
    };
    match (cut, why) {
        (true, Some(why)) => Some(format!("{word}\n{why}")),
        (true, None) => Some(word),
        (false, why) => why,
    }
}

/// What the day's chart says in words: how much went out and in which hour the most did.
fn day_title(t: &Torrent, now: u64) -> Option<String> {
    let sum = day_sent(t);
    let (i, _) = t.up_hours.iter().enumerate().max_by_key(|(_, v)| **v)?;
    if sum == 0 {
        return None;
    }
    let back = (t.up_hours.len() - 1 - i) as u64;
    let at = crate::format::clock((now / 3600).saturating_sub(back) * 3600, false);
    let sum = bytes(sum);
    Some(match lang() {
        Lang::En => format!("{sum} sent in 24 hours, most of it at {at}"),
        Lang::Ru => format!("За сутки отдано {sum}, больше всего в {at}"),
    })
}

/// The day's chart of a torrent: an upright bar for each of the 24 hours, the tallest as high as
/// the cell; a quiet hour keeps its place on the line. Nothing where nothing went out.
pub(crate) fn day_chart(t: &Torrent, h: f32, p: &Palette) -> Option<gpui_kit::Canvas<()>> {
    let most = t.up_hours.iter().copied().max().filter(|m| *m > 0)? as f32;
    let heights = t.up_hours.iter().map(|v| *v as f32 / most).collect();
    Some(crate::views::tablo::meters::spark(heights, p.text_2, p.piece_miss).h(px(h)))
}

/// Where a torrent stands when sorted by its trackers: none working first (issue #36: a click
/// finds them), then by the share of its trackers that work, the fewest first.
fn tracker_rank(t: &Torrent) -> (crate::present::TrackerState, f64) {
    let s = crate::present::tracker_summary(&t.trackers);
    (s.state, if s.total > 0 { s.working as f64 / s.total as f64 } else { 0. })
}

/// The tracker cell's dot and words: red where none works, amber for a warning, green where one
/// works; quiet while it waits or has no tracker.
pub(crate) fn tracker_inks(
    state: crate::present::TrackerState,
    warned: bool,
    p: &Palette,
) -> (gpui_kit::Hsla, gpui_kit::Hsla) {
    use crate::present::TrackerState as S;
    match state {
        S::NotWorking => (p.red, p.red),
        S::Working if warned => (p.amber, p.text),
        S::Working => (p.green, p.text),
        S::Updating => (p.blue_text, p.text_2),
        S::NotContacted | S::Disabled => (p.text_3, p.text_3),
    }
}

/// The tracker cell's dot.
pub(crate) const TRACKER_DOT: f32 = 7.;

/// The tracker cell of both tables: a dot of its state's colour, then its words.
pub(crate) fn tracker_cell(t: &Torrent, p: &Palette) -> Div {
    let (state, text, warned) = crate::present::tracker_status(t);
    let (dot, ink) = tracker_inks(state, warned, p);
    div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(7.))
        .debug_selector(|| format!("tracker-status-{}", t.info_hash))
        .child(div().flex_shrink_0().size(px(TRACKER_DOT)).rounded_full().bg(dot))
        .child(div().min_w_0().truncate().text_color(ink).child(text))
}

/// Where a state stands when the table is sorted by status: busy first, trouble last; of those
/// that stand, the ones with one cause together.
fn rank(t: &Torrent) -> (u8, Option<Stop>) {
    let place = match t.state {
        StateName::Downloading => 0,
        StateName::Seeding => 1,
        StateName::Checking | StateName::Moving => 2,
        StateName::Queued => 3,
        StateName::WaitingAdapter | StateName::WaitingNetwork | StateName::Loading => 4,
        StateName::Paused => 5,
        StateName::Done => 6,
        StateName::Error => 7,
    };
    (place, Stop::of(t))
}

pub(crate) fn cmp(col: Col, a: &Torrent, b: &Torrent) -> Ordering {
    let f = |x: f64, y: f64| x.partial_cmp(&y).unwrap_or(Ordering::Equal);
    match col {
        Col::Num => Ordering::Equal,
        Col::Name => cmp_names(&a.name, &b.name, true),
        Col::Size => size_of(a).cmp(&size_of(b)),
        Col::Progress => f(share_of(a).0, share_of(b).0),
        Col::Status => rank(a).cmp(&rank(b)),
        Col::Seeds => seeds(a).cmp(&seeds(b)),
        Col::Peers => leeches(a).cmp(&leeches(b)),
        Col::Down => a.down_bps.cmp(&b.down_bps),
        Col::Up => a.up_bps.cmp(&b.up_bps),
        Col::Eta => eta(a).unwrap_or(u64::MAX).cmp(&eta(b).unwrap_or(u64::MAX)),
        Col::Ratio => f(crate::present::copies(a), crate::present::copies(b)),
        Col::Availability => f(
            a.availability.map_or(-1., f64::from),
            b.availability.map_or(-1., f64::from),
        ),
        Col::Category => cmp_labels(a.category.as_deref(), b.category.as_deref()),
        Col::Tags => cmp_labels(
            a.tags.first().map(String::as_str),
            b.tags.first().map(String::as_str),
        ),
        Col::Tracker => cmp_labels(tracker_of(a).as_deref(), tracker_of(b).as_deref()),
        Col::TrackerStatus => {
            let (x, y) = (tracker_rank(a), tracker_rank(b));
            x.0.cmp(&y.0).then_with(|| f(x.1, y.1))
        }
        Col::Folder => cmp_names(&a.folder, &b.folder, true),
        Col::Added => a.added_unix.cmp(&b.added_unix),
        Col::Finished => a
            .finished_unix
            .unwrap_or(0)
            .cmp(&b.finished_unix.unwrap_or(0)),
        Col::Left => left(a).cmp(&left(b)),
        Col::Downloaded => a.downloaded_bytes.cmp(&b.downloaded_bytes),
        Col::Uploaded => a.uploaded_bytes.cmp(&b.uploaded_bytes),
        Col::Day => day_sent(a).cmp(&day_sent(b)),
        Col::Seeding => a.seeding_secs.cmp(&b.seeding_secs),
        Col::Limits => (a.down_limit_kib, a.up_limit_kib)
            .cmp(&(b.down_limit_kib, b.up_limit_kib))
            .then_with(|| f(
                a.ratio_limit.map_or(-1., f64::from),
                b.ratio_limit.map_or(-1., f64::from),
            )),
    }
}

/// The rows in the order of `sort`; ties go by the column sorted before, then keep the
/// engine's order (`base`).
pub fn order<'a>(base: &[&'a Torrent], sort: Sort) -> Vec<&'a Torrent> {
    let mut v = base.to_vec();
    let Some((then, then_desc)) = sort.then else {
        v.sort_by(|a, b| cmp(sort.col, a, b));
        if sort.desc {
            v.reverse();
        }
        return v;
    };
    let way = |o: Ordering, desc: bool| if desc { o.reverse() } else { o };
    v.sort_by(|a, b| {
        way(cmp(sort.col, a, b), sort.desc).then_with(|| way(cmp(then, a, b), then_desc))
    });
    v
}

/// "64.2%" / "64,2 %": one decimal while it moves.
fn pct(f: f64) -> String {
    let p = (f.clamp(0., 1.) * 100.).max(0.);
    let sign = match lang() {
        Lang::En => "%",
        Lang::Ru => " %",
    };
    if p >= 100. {
        return format!("100{sign}");
    }
    if p <= 0. {
        return format!("0{sign}");
    }
    // 100% only when everything is there.
    let s = format!("{:.1}", p.min(99.9));
    let s = match lang() {
        Lang::Ru => s.replace('.', ","),
        Lang::En => s,
    };
    format!("{s}{sign}")
}

/// The figure of the progress cell: a dash while the files wait for a check (the share it had,
/// or 0 %, would say what nobody knows yet).
fn progress_text(t: &Torrent) -> String {
    if crate::present::share_unknown(t) {
        "—".to_owned()
    } else {
        pct(share_of(t).0)
    }
}

/// «connected (swarm)»; a dash where the connected count is not known.
fn pair((n, swarm): (Option<u32>, Option<u32>)) -> String {
    let n = n.map_or_else(|| "—".to_owned(), |n| n.to_string());
    match swarm {
        Some(s) => format!("{n} ({s})"),
        None => n,
    }
}

/// What a cell shows as text (`status`: the state's word), and the room its icon or bar takes
/// beside it: what a double click on a column's edge fits the column to.
pub(crate) fn cell_text_of(
    numbers: &HashMap<String, usize>,
    c: Col,
    t: &Torrent,
    status: &str,
) -> (String, f32) {
    let running = matches!(t.state, StateName::Downloading | StateName::Seeding);
    match c {
        Col::Num => (
            numbers
                .get(&t.info_hash)
                .map(|n| n.to_string())
                .unwrap_or_default(),
            0.,
        ),
        Col::Name => (t.name.clone(), ICON_ROOM),
        Col::Category => (
            t.category.clone().unwrap_or_else(|| "—".to_owned()),
            15.,
        ),
        // The chips' paddings and gaps.
        Col::Tags if !t.tags.is_empty() => (t.tags.join(""), t.tags.len() as f32 * 16.),
        Col::Tracker => (tracker_of(t).unwrap_or_else(|| "—".to_owned()), 0.),
        // The dot and its gap.
        Col::TrackerStatus => (crate::present::tracker_status(t).1, TRACKER_DOT + 7.),
        Col::Folder if !t.folder.is_empty() => (t.folder.clone(), 0.),
        Col::Added => (when(t.added_unix, super::unix_now()), 0.),
        Col::Finished => (
            t.finished_unix
                .map_or_else(|| "—".to_owned(), |x| when(x, super::unix_now())),
            0.,
        ),
        Col::Left if left(t) > 0 => (bytes(left(t)), 0.),
        Col::Downloaded => (bytes(t.downloaded_bytes), 0.),
        Col::Uploaded => (bytes(t.uploaded_bytes), 0.),
        Col::Day => (bytes(day_sent(t)), 0.),
        Col::Seeding if t.seeding_secs > 0 => (coarse_duration(t.seeding_secs), 0.),
        Col::Limits => (limits(t), 0.),
        Col::Tags | Col::Left | Col::Seeding | Col::Folder => ("—".to_owned(), 0.),
        Col::Size => (bytes(size_of(t)), 0.),
        Col::Progress => (progress_text(t), 36.),
        Col::Status => (status.to_owned(), 19.),
        Col::Seeds => (pair(seeds(t)), 0.),
        Col::Peers => {
            let (n, s) = leeches(t);
            (pair((Some(n), s)), 0.)
        }
        Col::Down if running => (speed(t.down_bps), 0.),
        Col::Up if running => (speed(t.up_bps), 0.),
        Col::Down | Col::Up => ("—".to_owned(), 0.),
        Col::Eta => (
            eta(t).map_or_else(|| no_eta(t).to_owned(), crate::format::eta),
            0.,
        ),
        Col::Ratio => (two(crate::present::copies(t)), 0.),
        Col::Availability => (
            t.availability
                .map_or_else(|| "—".to_owned(), |v| two(f64::from(v))),
            0.,
        ),
    }
}

/// The colour of a content type's square, when the torrent has no category.
fn content_color(c: ContentHint, p: &Palette) -> (gpui_kit::Hsla, &'static str) {
    let rgb =
        |d: u32, l: u32| -> gpui_kit::Hsla { gpui_kit::rgb(if p.dark { d } else { l }).into() };
    match c {
        ContentHint::Video => (rgb(0xf472b6, 0xec4899), "film"),
        ContentHint::Audio => (rgb(0xf59e0b, 0xf59e0b), "music"),
        ContentHint::Image => (rgb(0x34d399, 0x10b981), "image"),
        ContentHint::Archive => (rgb(0xa78bfa, 0x8b5cf6), "archive"),
        ContentHint::Disk => (rgb(0x60a5fa, 0x3b82f6), "disc"),
        ContentHint::Book => (rgb(0xfbbf24, 0xd97706), "book-open"),
        ContentHint::App => (rgb(0x22d3ee, 0x0891b2), "code"),
        ContentHint::Other => (p.gray, "file"),
    }
}

/// The name's icon and the gap after it.
const ICON_ROOM: f32 = 20. + 8.;

/// A 20 px square tinted softly with what the content is: its icon in the same colour. The
/// category has a column of its own.
fn type_icon(t: &Torrent, p: &Palette) -> Div {
    let (c, icon) = if t.state == StateName::Error {
        (p.red, "triangle-alert")
    } else {
        content_color(t.content, p)
    };
    div()
        .flex_shrink_0()
        .size(px(20.))
        .rounded(theme::r(6.))
        .flex()
        .items_center()
        .justify_center()
        .bg(c.opacity(if p.dark { 0.16 } else { 0.12 }))
        .child(theme::svg_icon(icon, 12., c))
}

/// A tag as a small chip.
fn tag_chip(tag: &str, p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .px(px(6.))
        .h(px(18.))
        .flex()
        .items_center()
        .rounded(theme::r(5.))
        .bg(p.raise_2)
        .text_size(theme::fs(11.))
        .text_color(p.text_2)
        .child(tag.to_owned())
}

/// Whether `name` is cut short in a cell `room` px wide, in the table's text.
fn name_cut(name: &str, room: f32, window: &mut Window) -> bool {
    let size = theme::fs(12.5).as_f32();
    // Most names are short: no shaping for those (no glyph is narrower than a quarter em).
    if name.chars().count() as f32 * size * 0.25 < room {
        return false;
    }
    ui::text_w(window, name, size) > room
}

/// `.t-chip.t-air`: a torrent going out through TorrentVPN right now.
fn air_chip(p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .px(px(6.))
        .h(px(18.))
        .flex()
        .items_center()
        .rounded(theme::r(5.))
        .border_1()
        .border_color(p.green.opacity(0.4))
        .text_size(theme::fs(10.5))
        .text_color(p.green)
        .child(L("Air", "Эфир"))
}

/// A line of the row menu or of one of its lists, run on the torrent `hash`: its icon (or the
/// tick of what is on) in the 16 px slot every line has, its shortcut faint on the right, as
/// Tablo's menu shows it.
fn row_line(it: Item, hash: &str, view: &gpui_kit::WeakEntity<ClassicView>) -> PopupMenuItem {
    let hint = it.hint.filter(|_| !it.danger);
    let mut item = match hint {
        Some(hint) => theme::menu_hinted(it.label, hint, it.disabled),
        None => PopupMenuItem::new(it.label),
    }
    .checked(it.on)
    .disabled(it.disabled)
    .icon(theme::menu_icon(it.glyph.and_then(theme::glyph_key), it.on));
    if let Pick::Row(act) = it.pick {
        let (hash, view) = (hash.to_owned(), view.clone());
        item = item.on_click(move |_, _, cx| {
            let _ = view.update(cx, |this, cx| this.run_row(act, &hash, cx));
        });
    }
    if it.danger { item.danger() } else { item }
}

impl ClassicView {
    /// The steady order and the "#" numbers, worked out again only when the set, a state or
    /// the queue changes (or every few seconds for orders that follow speeds).
    pub(super) fn reorder(&mut self, f: &Frame, now: u64) {
        let refs = &f.all;
        let by = if self.sort.col.steady() {
            SortKey::State
        } else {
            SortKey::Speed
        };
        let group = self.grouped_by;
        let stamp = {
            use std::hash::{Hash as _, Hasher as _};
            let mut h = std::hash::DefaultHasher::new();
            order_key(refs, by, now).hash(&mut h);
            // Edits of what the rows are gathered by; the days turn with the hour.
            if group != GroupBy::None {
                (now / 3600).hash(&mut h);
                (lang() as u8).hash(&mut h);
                for t in refs {
                    (t.state as u8).hash(&mut h);
                    groups::stamp(group, t, &mut h);
                }
            }
            h.finish()
        };
        let key = (f.scope, self.sort, group, stamp);
        if self.order_for == Some(key) {
            return;
        }
        let base = sorted_in(refs, f.scope, SortKey::State);
        self.numbers = base
            .iter()
            .enumerate()
            .map(|(i, t)| (t.info_hash.clone(), i + 1))
            .collect();
        let (rows, at, names) = groups::gather(&order(&base, self.sort), group, now);
        self.group_at = at;
        self.group_names = names;
        self.order = crate::views::list::sort::indices(refs, &rows);
        self.order_for = Some(key);
    }

    // ---- selection (as Tablo's list) ----------------------------------------------------------

    fn selected(&self, cx: &gpui_kit::App) -> Option<String> {
        let m = self.model.read(cx);
        m.selected.get(m.mode).clone()
    }

    fn select(&self, hash: Option<String>, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.select(hash, cx));
    }

    fn set_picked(&self, hashes: Vec<String>, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.set_picked(hashes, cx));
    }

    fn cur_index(&self, cx: &gpui_kit::App) -> Option<usize> {
        let sel = self.selected(cx)?;
        self.rows.iter().position(|h| *h == sel)
    }

    /// A click on a row: Ctrl adds or drops it, Shift picks the stretch from the selected one,
    /// a double click opens the details pane on it.
    fn click_row(
        &mut self,
        hash: &str,
        ev: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kbd = false;
        window.focus(&self.table_focus, cx);
        let mods = ev.modifiers();
        self.model.update(cx, |m, cx| {
            m.pick_row(&self.rows, hash, mods.secondary(cx), mods.shift, cx);
        });
        if ev.click_count() == 2 {
            self.double_click(hash, cx);
        }
    }

    /// A double click does what the user chose, for a torrent that downloads and for a finished
    /// one apart (the table's menu → «Двойной щелчок»).
    fn double_click(&mut self, hash: &str, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let Some(t) = m.torrent(hash).cloned() else {
            return;
        };
        let l = &m.prefs.layout.classic;
        let what = if super::complete(&t) { l.open_done } else { l.open_active };
        match what {
            RowOpen::Details => self.open_row(hash.to_owned(), cx),
            RowOpen::Toggle => row_actions::toggle_pause(&self.model, &t, cx),
            RowOpen::Play if crate::views::list::menu::playable(&t) => {
                row_actions::run_row(&self.model, RowAct::Play, hash, cx)
            }
            RowOpen::Folder | RowOpen::Play => row_actions::reveal(&self.model, &t, cx),
        }
    }

    /// ↑/↓ with or without Shift.
    fn step(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        // Every group folded: no row to go to.
        if self.rows.is_empty() {
            return;
        }
        let i = self.cur_index(cx).map_or(0, |i| {
            if down {
                (i + 1).min(self.rows.len() - 1)
            } else {
                i.saturating_sub(1)
            }
        });
        self.select_at(i, extend, cx);
    }

    pub(super) fn select_at(&mut self, i: usize, extend: bool, cx: &mut Context<Self>) {
        self.kbd = true;
        if let Some(h) = self.rows.get(i) {
            self.model
                .update(cx, |m, cx| m.pick_row(&self.rows, h, false, extend, cx));
        }
    }

    // ---- the row menu ------------------------------------------------------------------------

    pub(super) fn run_row(&mut self, act: RowAct, hash: &str, cx: &mut Context<Self>) {
        // «Details» shows them in the pane, which comes back if the layout hid it.
        if act == RowAct::Details {
            self.show_hidden_pane(cx);
        }
        row_actions::run_row(&self.model, act, hash, cx);
    }

    /// The row menu of `hash` at `at`; `by_keys` (the Menu key) shows it without its entrance.
    /// Its shortcuts are Tablo's (`Item::hint`); its icons stand 8 px from their text.
    fn open_row_menu(
        &mut self,
        hash: String,
        at: Point<Pixels>,
        by_keys: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = self.model.read(cx);
        let Some(t) = m.torrent(&hash).cloned() else {
            return;
        };
        // The row's own network: in the merged list it may not be the open one.
        let mut entries = row_menu(&t, t.kind);
        // The pane says it all about this one already: its details can only go to a window.
        let l = &m.prefs.layout;
        let in_pane = !l.windows.details.open
            && l.classic.pane != PaneDock::Hidden
            && !m.pane_folded
            && m.selected_torrent().is_some_and(|x| x.info_hash == hash);
        if in_pane {
            entries = menu::with_details_shown(entries);
        }
        let targets = row_actions::targets(m, Some(&hash));
        // Here a category, a tag and a limit are one press each; the line with all of them
        // goes to the head of «Ещё ›».
        let edit = |e: &Entry| matches!(e, Entry::Item(i) if i.pick == Pick::Row(RowAct::Edit));
        let filing = [
            self.category_pop(&targets, cx),
            self.tags_pop(&targets, cx),
            self.limits_pop(&targets),
        ];
        let seps = entries.iter().filter(|e| matches!(e, Entry::Sep)).count();
        let lines = (entries.len() - seps + filing.len() - 1, seps);
        let lists: Vec<(RowAct, Vec<Entry>)> =
            [RowAct::QueueMenu, RowAct::CopyMenu, RowAct::MoreMenu]
                .into_iter()
                .filter_map(|act| {
                    let mut list = menu::submenu(&t, act)?;
                    if act == RowAct::MoreMenu {
                        let all = entries.iter().find(|e| edit(e)).cloned();
                        list.splice(0..0, all.into_iter().chain([Entry::Sep]));
                    }
                    Some((act, list))
                })
                .collect();
        let view = cx.weak_entity();
        let menu = PopupMenu::build(window, cx, move |mut menu, window, cx| {
            for e in entries {
                if edit(&e) {
                    menu = Pop::fill(menu, filing.to_vec(), &view, window, cx);
                    continue;
                }
                let Entry::Item(it) = e else {
                    menu = menu.separator();
                    continue;
                };
                let list = lists.iter().find(|(act, _)| it.pick == Pick::Row(*act));
                menu = match list {
                    Some((_, list)) => {
                        let (list, h, view) = (list.clone(), hash.clone(), view.clone());
                        let icon = theme::menu_icon(it.glyph.and_then(theme::glyph_key), false);
                        menu.submenu_with_icon(Some(icon), it.label, window, cx, move |sub, _, _| {
                            list.iter().fold(sub, |sub, e| match e {
                                Entry::Sep | Entry::Head(_) => sub.separator(),
                                Entry::Item(it) => sub.item(row_line(it.clone(), &h, &view)),
                            })
                        })
                    }
                    None => menu.item(row_line(it, &hash, &view)),
                };
            }
            menu.min_w(px(232.))
        });
        self.show_menu(menu, at, None, lines, pop::MENU, by_keys, window, cx);
    }

    // ---- the columns' arrangement ------------------------------------------------------------

    /// A double click on a column's edge: as wide as the widest of its cells and its header.
    fn fit_column(&mut self, c: Col, window: &mut Window, cx: &mut Context<Self>) {
        if c == Col::Name {
            return;
        }
        let measure = |text: &str, size: f32, window: &mut Window| -> f32 {
            if text.is_empty() {
                return 0.;
            }
            let mut font = gpui_kit::font(theme::font_text());
            font.features = theme::tnum();
            let run = TextRun {
                len: text.len(),
                font,
                color: gpui_kit::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(text.to_owned().into(), px(size), &[run], None)
                .width
                .as_f32()
        };
        let head = measure(c.label(), 11.5, window) + 15.;
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let rows: Vec<Torrent> = m.torrents_of(m.mode).into_iter().cloned().collect();
        let mut w = head;
        for t in &rows {
            let (text, extra) = cell_text_of(&self.numbers, c, t, &ui::state_text(t, &look_of(t, &p)));
            w = w.max(measure(&text, 12.5, window) + extra);
        }
        // Measured at the design's text size: the layout's widths are, and grow with the
        // user's text size when drawn.
        let w = (w + 4.).ceil();
        let l = self.layout(cx);
        let cols = l.fit(self.table_w / ui::text_scale());
        let room = cols
            .iter()
            .find(|x| x.0 == Col::Name)
            .map_or(0., |x| x.1 - NAME_MIN);
        let w = w.min(l.width_of(c) + room.max(0.));
        self.edit_layout(cx, |l| l.set_width(c, w));
    }

    /// While a header is dragged, the one under the pointer takes it before or after itself.
    fn column_drag_over(&mut self, c: Col, ev: &DragMoveEvent<ColumnMove>, cx: &mut Context<Self>) {
        let moving = ev.drag(cx).0;
        if self.col_moving != Some(moving) {
            self.col_moving = Some(moving);
            cx.notify();
        }
        let b = ev.bounds;
        let at = ev.event.position;
        if !b.contains(&at) {
            return;
        }
        let after = at.x > b.center().x;
        if self.col_drop != Some((c, after)) {
            self.col_drop = Some((c, after));
            cx.notify();
        }
    }

    fn resize_column(&mut self, ev: &DragMoveEvent<ColumnResize>, cx: &mut Context<Self>) {
        let Some(r) = self.resizing else { return };
        let dx = (ev.event.position.x.as_f32() - r.x0) / ui::text_scale();
        let w = layout::resized(r.col, r.w0, r.sign, dx, r.room);
        if (self.layout(cx).width_of(r.col) - w).abs() > 0.25 {
            self.edit_layout(cx, |l| l.set_width(r.col, w));
        }
    }

    /// «Столбцы ›», in four groups: what the header's menu and the table's view offer.
    pub(super) fn column_pops(&self, cx: &gpui_kit::App) -> Vec<Pop> {
        let l = self.layout(cx);
        let names = [
            (L("Download", "Загрузка"), "download"),
            (L("Network", "Сеть"), "network"),
            (L("Seeding and dates", "Раздача и даты"), "calendar"),
            (L("Labels and place", "Метки и место"), "tag"),
        ];
        layout::Column::GROUPS
            .iter()
            .zip(names)
            .map(|(cols, (name, icon))| {
                let items = cols
                    .iter()
                    .map(|&c| {
                        Pop::check(c.name(), !l.hidden.contains(&c), false, move |this, _, cx| {
                            this.edit_layout(cx, |l| l.toggle_column(c))
                        })
                    })
                    .collect();
                Pop::sub(name, icon, items)
            })
            .collect()
    }

    /// Whether columns that do not fit step aside or the table scrolls sideways.
    pub(super) fn wide_pop(&self, cx: &gpui_kit::App) -> Pop {
        Pop::check(
            L("Scroll sideways, hide nothing", "Прокручивать вбок, а не прятать"),
            self.layout(cx).wide,
            false,
            |this, _, cx| this.edit_layout(cx, |l| l.wide = !l.wide),
        )
    }

    /// «Группировка ›».
    pub(super) fn group_pop(&self, cx: &gpui_kit::App) -> Pop {
        let now = self.layout(cx).group;
        let items = GroupBy::ALL
            .into_iter()
            .map(|g| {
                Pop::check(g.name(), now == g, false, move |this, _, cx| {
                    this.edit_layout(cx, |l| l.group = g)
                })
            })
            .collect();
        Pop::sub(L("Group rows", "Группировка"), "rows", items)
    }

    /// The header's menu: the columns to show, fitting and resetting them.
    fn header_menu(
        &mut self,
        on: Option<Col>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut items = vec![Pop::Title(L("Columns", "Колонки"))];
        items.extend(self.column_pops(cx));
        items.push(self.wide_pop(cx));
        items.push(Pop::Sep);
        items.push(self.group_pop(cx));
        items.push(Pop::Sep);
        if let Some(c) = on.filter(|c| *c != Col::Name) {
            items.push(Pop::item(
                format!("{} {}", L("Fit", "Подогнать"), ui::quoted(c.label())),
                Some("columns-3"),
                move |this, window, cx| this.fit_column(c, window, cx),
            ));
            items.push(Pop::item(
                format!("{} {}", L("Hide", "Скрыть"), ui::quoted(c.label())),
                Some("eye-off"),
                move |this, _, cx| this.edit_layout(cx, |l| l.toggle_column(c)),
            ));
        }
        items.push(Pop::item(
            L("Reset the columns", "Сбросить колонки"),
            Some("rotate-ccw"),
            |this, _, cx| this.edit_layout(cx, ClassicLayout::reset_columns),
        ));
        items.push(Pop::item(
            L("Layout settings…", "Настроить раскладку…"),
            Some("layout-dashboard"),
            |this, _, cx| {
                this.model.update(cx, |m, cx| {
                    m.open_settings(true, Some(SettingsSection::Layout), cx)
                });
            },
        ));
        self.popup(at, items, window, cx);
    }

    // ---- drawing -----------------------------------------------------------------------------

    fn render_head(
        &self,
        cols: &[(Col, f32)],
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sort = self.sort;
        let s = ui::text_scale();
        let mut head = div()
            .id("cl-head")
            .relative()
            .flex_shrink_0()
            .h(px(head_height()))
            .flex()
            .items_center()
            .gap(px(GAP))
            .px(px(PAD))
            .border_b_1()
            .border_color(p.line)
            .text_size(theme::fs(11.5))
            .text_color(p.text_3)
            // A header dragged out of the row lands nowhere.
            .on_drag_move(cx.listener(|this, ev: &DragMoveEvent<ColumnMove>, _, cx| {
                if !ev.bounds.contains(&ev.event.position) && this.col_drop.take().is_some() {
                    cx.notify();
                }
            }))
            .on_drag_move(
                cx.listener(|this, ev: &DragMoveEvent<ColumnResize>, _, cx| {
                    this.resize_column(ev, cx)
                }),
            )
            .on_drop(cx.listener(|this, m: &ColumnMove, _, cx| {
                if let Some((target, after)) = this.col_drop.take() {
                    let c = m.0;
                    this.edit_layout(cx, |l| l.move_column(c, Some(target), after));
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.header_menu(None, ev.position, window, cx)
                }),
            );
        for &(c, w) in cols {
            let on = sort.col == c;
            let (hover, press) = (p.text_2, p.text);
            // The sorted column says so in colour, not weight (a bolder name would push its
            // neighbours), and its arrow turns over when the order does.
            let arrow = on.then(|| {
                let turn = anim::slide(
                    window,
                    cx,
                    SharedString::from(format!("cl-th-turn-{c:?}")),
                    if sort.desc { 1. } else { 0. },
                );
                gpui_kit::svg()
                    .path(theme::icon_path("chevron-up", false))
                    .size(px(12.))
                    .flex_shrink_0()
                    .text_color(p.text)
                    .with_transformation(Transformation::rotate(radians(
                        turn * std::f32::consts::PI,
                    )))
            });
            let moving = self.col_moving == Some(c);
            let cell = div()
                .id(SharedString::from(format!("cl-th-{c:?}")))
                .h_full()
                .flex()
                .items_center()
                .gap(px(3.))
                .when(c.right(), |d| d.justify_end())
                .whitespace_nowrap()
                .overflow_hidden()
                .cursor_pointer()
                .when(on, |d| d.text_color(p.text))
                .when(!on, |d| d.hover(move |s| s.text_color(hover)))
                .active(move |s| s.text_color(press))
                // The header being dragged stays behind, faint, while its ghost travels.
                .when(moving, |d| d.opacity(0.4))
                .map(|d| match c {
                    Col::Name => d.flex_1().min_w_0(),
                    _ => d.w(px(w)).flex_shrink_0(),
                })
                .child(c.label())
                .children(arrow)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let s = this.sort.click(c);
                    this.sort = s;
                    this.edit_layout(cx, |l| {
                        l.sort = (s.col, s.desc);
                        l.then = s.then;
                    });
                    cx.notify();
                }))
                .on_drag(ColumnMove(c), move |_, at, _, cx| {
                    drag::Ghost::new(c.label(), Some("grip-vertical"), at, cx)
                })
                .on_drag_move(
                    cx.listener(move |this, ev: &DragMoveEvent<ColumnMove>, _, cx| {
                        this.column_drag_over(c, ev, cx)
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.header_menu(Some(c), ev.position, window, cx)
                    }),
                );
            head = head.child(cell);
        }

        // The edges that resize. The room the name gives up is in the layout's units. While a
        // header is moved they step aside: a header is dropped between columns, right where
        // they are, and they would catch the drop.
        let name_w = if self.layout(cx).wide {
            // The table grows instead.
            f32::INFINITY
        } else {
            cols.iter().find(|x| x.0 == Col::Name).map_or(0., |x| x.1) / s
        };
        let edges = if self.col_moving.is_some() {
            Vec::new()
        } else {
            ClassicLayout::dividers(cols)
        };
        for (i, d) in edges.into_iter().enumerate() {
            let start_w = self.layout_width(d.col, cx);
            let grip = drag::grip(
                SharedString::from(format!("cl-th-edge-{i}")),
                true,
                p.blue.opacity(0.6),
            )
            .left(px(d.x - 3.5))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, _| {
                    this.resizing = Some(Resize {
                        col: d.col,
                        sign: d.sign,
                        x0: ev.position.x.as_f32(),
                        w0: start_w,
                        room: name_w - NAME_MIN,
                    });
                }),
            )
            .on_drag(ColumnResize, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                if ev.click_count() == 2 {
                    this.fit_column(d.col, window, cx);
                }
            }))
            .tooltip(ui::tip(L(
                "Drag to resize · double click to fit",
                "Перетащите, чтобы изменить ширину · двойной щелчок — по содержимому",
            )));
            head = head.child(grip);
        }

        // Where a dragged header would land.
        if let Some((target, after)) = self.col_drop {
            let mut x = PAD;
            for &(c, w) in cols {
                if c == target {
                    let at = if after {
                        x + w + GAP / 2.
                    } else {
                        x - GAP / 2.
                    };
                    head = head.child(drag::marker(true, p.blue).left(px(at - 1.)));
                    break;
                }
                x += w + GAP;
            }
        }
        head.into_any_element()
    }

    fn layout_width(&self, c: Col, cx: &gpui_kit::App) -> f32 {
        self.model.read(cx).prefs.layout.classic.width_of(c)
    }

    /// One row. The hover fades; the selection and the cursor's mark do not: rows are picked a
    /// hundred times a day, often with the keys, and the answer has to be there at once. The
    /// mark shows only while the table has the keyboard.
    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &self,
        t: &Torrent,
        cols: &[(Col, f32)],
        highlighted: bool,
        cursor: bool,
        (odd, tint): (bool, bool),
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tk = tok(p);
        let now = super::unix_now();
        let h = t.info_hash.clone();
        let id = |what: &str| SharedString::from(format!("cl-{what}-{h}"));
        let hov = anim::fade(
            window,
            cx,
            id("hov"),
            self.hovered.as_deref() == Some(h.as_str()),
            anim::FADE,
        );
        let sel = if highlighted { 1. } else { 0. };
        let bar = if cursor && self.table_focus.contains_focused(window, cx) {
            1.
        } else {
            0.
        };
        let lk = look_of(t, p);
        let share = share_of(t).0;
        // New data shows as it comes: a bar gliding after every update kept the table moving.
        let shown = if crate::present::share_unknown(t) { 0. } else { share as f32 };
        let err = t.state == StateName::Error;
        let muted = |s: String| div().text_color(p.text_3).child(s);
        let num = |s: String, zero: bool| {
            if zero { muted(s) } else { div().child(s) }
        };
        let running = matches!(t.state, StateName::Downloading | StateName::Seeding);

        let mut row = div()
            .id(id("row"))
            .debug_selector(|| format!("torrent-row-{h}"))
            .relative()
            .flex_shrink_0()
            .h(px(theme::row_h(row_height())))
            .font_features(theme::tnum())
            .flex()
            .items_center()
            .gap(px(GAP))
            .px(px(PAD))
            .border_b_1()
            .border_color(p.line)
            .when(odd, |d| d.bg(p.text.opacity(if p.dark { 0.022 } else { 0.026 })))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(tk.hov.opacity(hov * (1. - sel))),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(tk.sel.opacity(sel)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(px(2.))
                    .bg(p.select.opacity(bar)),
            );
        for &(c, w) in cols {
            let cell = div()
                .relative()
                .h_full()
                .flex()
                .items_center()
                .when(c.right(), |d| d.justify_end())
                .whitespace_nowrap()
                // The status cuts its own word; its mark lights up past the cell's edge.
                .when(c != Col::Status, |d| d.overflow_hidden())
                .map(|d| match c {
                    Col::Name => d.flex_1().min_w_0(),
                    _ => d.w(px(w)).flex_shrink_0(),
                });
            let body: AnyElement = match c {
                Col::Num => muted(
                    self.numbers
                        .get(&h)
                        .map(|n| n.to_string())
                        .unwrap_or_default(),
                )
                .into_any_element(),
                Col::Name => {
                    let live_air = t.kind == Kind::Air
                        && t.state == StateName::Seeding
                        && (t.up_bps > 0 || t.peers_connected > 0);
                    // A name cut short shows in full under the pointer.
                    let room = w - ICON_ROOM - if live_air { 56. } else { 0. };
                    let cut = name_cut(&t.name, room, window);
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(type_icon(t, p))
                        .child(
                            div()
                                .id(id("name"))
                                .min_w_0()
                                .truncate()
                                .text_color(if err {
                                    p.red
                                } else if tint {
                                    mix(lk.color, p.text, 0.7)
                                } else {
                                    p.text
                                })
                                .child(t.name.clone())
                                .when(cut, |d| d.tooltip(ui::tip(t.name.clone()))),
                        )
                        .when(live_air, |d| d.child(air_chip(p)))
                        .when(
                            self.hovered.as_deref() == Some(h.as_str()) && !cx.has_active_drag(),
                            |d| d.child(self.row_tools(t, p, cx)),
                        )
                        .into_any_element()
                }
                Col::Size => div().child(bytes(size_of(t))).into_any_element(),
                Col::Progress => {
                    // A finished, stopped torrent's bar is paler: the fill as it shows over the
                    // track, so its figure's ink is chosen against what is really there.
                    let fill = if lk.dim {
                        mix(lk.color, tk.track, 0.55)
                    } else {
                        lk.color
                    };
                    ui::progress(shown, progress_text(t), fill, w, p).into_any_element()
                }
                Col::Status => div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .text_color(if err { p.red } else { p.text })
                    .child(match crate::mark::mark(t) {
                        // What troubles it, in amber, in the state's place; the words stay.
                        Some(m) => {
                            let hk = h.clone();
                            crate::views::health_mark::sign(id("health"), m, true, cursor, p)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if !this.model.read(cx).picked.contains(&hk) {
                                        this.set_picked(Vec::new(), cx);
                                    }
                                    this.select(Some(hk.clone()), cx);
                                    this.model.update(cx, |x, cx| {
                                        x.open_details(Some(hk.clone()), Some(m.tab()), cx)
                                    });
                                }))
                                .into_any_element()
                        }
                        None => theme::svg_icon_as(lk.icon, 16., lk.color, ui::solid(t))
                            .into_any_element(),
                    })
                    .child({
                        // A word cut short ("Waiting for check" in a narrow column) shows in
                        // full under the pointer, like the name.
                        // What follows the word ("Downloading · 1.9 GB waiting for check") shows
                        // where it fits whole.
                        let text = ui::state_text(t, &lk);
                        let room = w - 16. - 6.;
                        let cut = if text == lk.word {
                            name_cut(&text, room, window)
                        } else {
                            ui::text_w(window, &text, theme::fs(12.5).as_f32()) > room
                        };
                        let shown = if cut { lk.word.to_owned() } else { text.clone() };
                        div()
                            .id(id("state"))
                            .debug_selector(|| format!("cl-state-{h}"))
                            .min_w_0()
                            .truncate()
                            .child(shown)
                            .map(|d| match state_tip(t, text, cut) {
                                Some(tip) => d.tooltip(ui::tip(tip)),
                                None => d,
                            })
                    })
                    .into_any_element(),
                Col::Seeds | Col::Peers => {
                    let v = if c == Col::Seeds {
                        seeds(t)
                    } else {
                        let (n, s) = leeches(t);
                        (Some(n), s)
                    };
                    if running || v.0.is_some_and(|n| n > 0) {
                        div().child(pair(v)).into_any_element()
                    } else {
                        muted("—".into()).into_any_element()
                    }
                }
                Col::Down => num(
                    if running {
                        speed(t.down_bps)
                    } else {
                        "—".into()
                    },
                    t.down_bps == 0,
                )
                .into_any_element(),
                Col::Up => num(
                    if running {
                        speed(t.up_bps)
                    } else {
                        "—".into()
                    },
                    t.up_bps == 0,
                )
                .into_any_element(),
                Col::Eta => match eta(t) {
                    Some(s) => {
                        // As the details pane says it; a column too narrow for both units
                        // keeps the larger one.
                        let full = crate::format::eta(s);
                        let size = theme::fs(12.5).as_f32();
                        if ui::text_w(window, &full, size) <= w {
                            div().child(full).into_any_element()
                        } else {
                            div().child(coarse_duration(s)).into_any_element()
                        }
                    }
                    None => muted(no_eta(t).into()).into_any_element(),
                },
                Col::Ratio => div()
                    .child(two(crate::present::copies(t)))
                    .into_any_element(),
                Col::Category => match &t.category {
                    Some(name) => div()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(
                            div()
                                .flex_shrink_0()
                                .size(px(8.))
                                .rounded(theme::r(3.))
                                .bg(cat_color(name, p)),
                        )
                        .child(div().min_w_0().truncate().child(name.clone()))
                        .into_any_element(),
                    None => muted("—".into()).into_any_element(),
                },
                Col::Tags if !t.tags.is_empty() => div()
                    .flex()
                    .gap(px(4.))
                    .children(t.tags.iter().map(|x| tag_chip(x, p)))
                    .into_any_element(),
                Col::Tags
                | Col::Tracker
                | Col::Folder
                | Col::Added
                | Col::Finished
                | Col::Left
                | Col::Downloaded
                | Col::Uploaded
                | Col::Seeding
                | Col::Limits => {
                    let text = cell_text_of(&self.numbers, c, t, "").0;
                    let nothing = text == "—";
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(if nothing { p.text_3 } else { p.text })
                        .child(text)
                        .into_any_element()
                }
                Col::TrackerStatus => tracker_cell(t, p).into_any_element(),
                Col::Day => match day_chart(t, 16., p) {
                    Some(chart) => chart.w_full().into_any_element(),
                    None => muted("—".into()).into_any_element(),
                },
                Col::Availability => match t.availability {
                    Some(v) => div().child(two(f64::from(v))).into_any_element(),
                    None => muted("—".into()).into_any_element(),
                },
            };
            let cell = cell.child(body);
            row = row.child(match cell_tip(c, t, now) {
                Some(text) => cell
                    .id(id(&format!("{c:?}")))
                    .tooltip(ui::tip(text))
                    .into_any_element(),
                None => cell.into_any_element(),
            });
        }
        let (h1, h2, h3) = (h.clone(), h.clone(), h.clone());
        // Dragged to a category or a tag of the sidebar, with the other picked ones.
        let (name, model) = (t.name.clone(), self.model.clone());
        row = row.on_drag(RowsMove(h.clone()), move |v, at, _, cx| {
            let n = row_actions::targets(model.read(cx), Some(&v.0)).len();
            let label = if n > 1 {
                match lang() {
                    Lang::En => format!("{n} torrents"),
                    Lang::Ru => format!("Раздач: {n}"),
                }
            } else if name.chars().count() > 40 {
                name.chars().take(39).chain(['…']).collect()
            } else {
                name.clone()
            };
            drag::Ghost::new(label, Some("layers"), at, cx)
        });
        row.on_hover(cx.listener(move |this, on: &bool, _, cx| {
            if *on {
                this.hovered = Some(h1.clone());
            } else if this.hovered.as_deref() == Some(h1.as_str()) {
                this.hovered = None;
            }
            cx.notify();
        }))
        .on_click(cx.listener(move |this, ev, window, cx| this.click_row(&h2, ev, window, cx)))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                this.kbd = false;
                this.select(Some(h3.clone()), cx);
                this.open_row_menu(h3.clone(), ev.position, false, window, cx);
                // Keep keyboard focus in the popup. Otherwise Esc clears the table's range.
                window.prevent_default();
            }),
        )
        .into_any_element()
    }

    /// The buttons over the end of the name while the pointer is on the row: pause or start,
    /// the folder, the player. They lie over the name, so nothing moves under the pointer.
    fn row_tools(&self, t: &Torrent, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        use crate::views::list::{menu::playable, sort::starts};
        let h = t.info_hash.clone();
        let (hover, press, ink) = (p.raise_2, p.raise_3, p.text);
        let button = |what: &'static str, icon: &'static str, hint: &'static str, act: RowAct| {
            let h = h.clone();
            div()
                .id(SharedString::from(format!("cl-rt-{what}-{h}")))
                .debug_selector(|| format!("row-tool-{what}"))
                .size(px(22.))
                .rounded(theme::r(5.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.text_2)
                .cursor_pointer()
                .hover(move |s| s.bg(hover).text_color(ink))
                .active(move |s| s.bg(press))
                .child(theme::svg_icon_inherit(icon, 16.))
                .tooltip(ui::tip(hint))
                // The press is the button's: it neither picks the row nor drags it.
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    // This row alone, whatever is picked.
                    let t = this.model.read(cx).torrent(&h).cloned();
                    let Some(t) = t else { return };
                    match act {
                        RowAct::Play => row_actions::play(&this.model, &t, cx),
                        RowAct::OpenFolder => row_actions::reveal(&this.model, &t, cx),
                        _ => row_actions::toggle_pause(&this.model, &t, cx),
                    }
                }))
        };
        let toggle = if starts(t) {
            button("go", "play", crate::views::list::menu::pause_label(t), RowAct::Resume)
        } else {
            button("go", "pause", L("Pause", "Пауза"), RowAct::Pause)
        };
        div()
            .absolute()
            .right_0()
            .flex()
            .items_center()
            .gap(px(1.))
            .p(px(1.))
            .rounded(theme::r(7.))
            .bg(p.menu)
            .border_1()
            .border_color(p.line_2)
            .child(toggle)
            .when(playable(t), |d| {
                d.child(button(
                    "play",
                    "clapperboard",
                    L("Play in your player", "Смотреть в плеере"),
                    RowAct::Play,
                ))
            })
            .child(button(
                "folder",
                "folder-open",
                L("Open folder", "Открыть папку"),
                RowAct::OpenFolder,
            ))
            .into_any_element()
    }

    /// The network has no torrents yet.
    fn render_empty(
        &self,
        mode: Kind,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picture = window.viewport_size().height.as_f32() >= hints::SHORT_WINDOW;
        let air = self.model.read(cx).air_on();
        // One list: what it is empty of is torrents, not downloads.
        let one = self.model.read(cx).merged();
        let (icon, title, text) = match mode {
            _ if one || !air => (
                "inbox",
                L("No torrents yet", "Торрентов пока нет"),
                L(
                    "Drop a .torrent on the window or paste a magnet link (Ctrl+V). What you download and what you seed will be here together.",
                    "Перетащите .torrent в окно или вставьте magnet-ссылку (Ctrl+V). Здесь вместе будет всё, что вы качаете и раздаёте.",
                )
                .to_owned(),
            ),
            // What Air is, in a line («Вид и подсказки», round 13).
            Kind::Air => (
                "radio-tower",
                L("No seeds yet", "Раздач пока нет"),
                L(
                    "Seed your own files or create a .torrent. Air seeds only through the VPN adapter.",
                    "Раздайте свои файлы или создайте .torrent. Эфир раздаёт только через адаптер VPN.",
                )
                .to_owned(),
            ),
            Kind::Intake => (
                "inbox",
                L("No downloads yet", "Загрузок пока нет"),
                L(
                    "Drop a .torrent on the window or paste a magnet link (Ctrl+V). Downloads use your regular connection, not the VPN.",
                    "Перетащите .torrent в окно или вставьте magnet-ссылку (Ctrl+V). Загрузки идут через обычный интернет, а не через VPN.",
                )
                .to_owned(),
            ),
        };
        let content = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .p(px(if picture { 24. } else { 8. }))
            .children(picture.then(|| {
                div()
                    .size(px(44.))
                    .rounded(theme::r(12.))
                    .bg(tok(p).card)
                    .border_1()
                    .border_color(p.line_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(theme::svg_icon(icon, 20., p.k))
            }))
            .child(
                div()
                    .font_family(theme::font_display())
                    .text_size(theme::fs(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(18.))
                    .text_color(p.text_2)
                    .child(text),
            )
            .child(
                ui::tool_button(
                    "cl-empty-add",
                    ui::Btn::Primary,
                    "plus",
                    Some(match mode {
                        _ if one => L("Add torrent", "Добавить торрент"),
                        Kind::Air => L("Seed your files", "Раздать свои файлы"),
                        Kind::Intake => L("Add torrent", "Добавить торрент"),
                    }),
                    true,
                    p,
                )
                // The button's hit area reaches 4 px above its face: this leaves the face
                // where it was.
                .mt(px(0.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |m, cx| {
                        m.open_gate(
                            Some(Gate {
                                kind: mode,
                                source: None,
                            }),
                            cx,
                        )
                    })
                })),
            );
        motion::enter_fade_slide_y(content, "cl-empty-anim", motion::RISE, motion::PAGE)
            .into_any_element()
    }

    /// Nothing passes the filters: what hides the torrents, and the way back to all of them.
    fn render_none(&self, f: &Frame, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        // The filters at work, in the sidebar's and the search box's words.
        let mut on: Vec<String> = Vec::new();
        if self.status != super::Status::All {
            on.push(ui::quoted(self.status.label()));
        }
        if let Some(c) = &self.category {
            on.push(ui::quoted(if c.is_empty() {
                L("No category", "Без категории")
            } else {
                c
            }));
        }
        if let Some(x) = &self.tag {
            on.push(ui::quoted(if x.is_empty() {
                L("No tags", "Без меток")
            } else {
                x
            }));
        }
        if let Some(x) = &self.folder {
            on.push(ui::quoted(x));
        }
        if let Some(t) = &self.tracker {
            on.push(ui::quoted(&t.label()));
        }
        let q = f.search.trim();
        if !q.is_empty() {
            on.push(format!("{} {}", L("search", "поиск"), ui::quoted(q)));
        }
        let how = if on.is_empty() {
            L(
                "The filters hide every torrent of this network.",
                "Фильтры скрывают все раздачи этой сети.",
            )
            .to_owned()
        } else {
            format!("{} {}.", L("Filters:", "Фильтры:"), on.join(" · "))
        };
        let all = f.all.len();
        let content = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .p(px(24.))
            .child(
                div()
                    .size(px(40.))
                    .rounded(theme::r(11.))
                    .bg(tok(p).card)
                    .border_1()
                    .border_color(p.line_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(theme::svg_icon("funnel-x", 20., p.text_2)),
            )
            .child(
                div()
                    .font_family(theme::font_display())
                    .text_size(theme::fs(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(L(
                        "Nothing matches the filters",
                        "Под фильтры ничего не подходит",
                    )),
            )
            .child(
                div()
                    .max_w(px(440.))
                    .text_center()
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(18.))
                    .text_color(p.text_2)
                    .child(how),
            )
            .child(
                ui::tool_button(
                    "cl-reset-filters",
                    ui::Btn::Outline,
                    "funnel-x",
                    Some(&format!(
                        "{} ({all})",
                        L("Show all torrents", "Показать все раздачи")
                    )),
                    true,
                    p,
                )
                .mt(px(0.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.clear_filters();
                    this.net = None;
                    this.model
                        .update(cx, |m, cx| m.set_search(String::new(), cx));
                    cx.notify();
                })),
            );
        anim::fade_in(content, "cl-none-in", motion::POP_IN).into_any_element()
    }

    pub(super) fn render_table(
        &mut self,
        f: &Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::colors(cx);
        // The user's columns that fit, at their widths at once (easing a width would lay every
        // row out again each frame). The widths are the design's and grow with the user's
        // text size, so bigger figures keep their room; the name takes what is left.
        let s = ui::text_scale();
        let mut l = self.layout(cx);
        // A column of dashes is not worth its room: categories show once there is one.
        if f.all.iter().all(|t| t.category.is_none()) && !l.hidden.contains(&Col::Category) {
            l.hidden.push(Col::Category);
        }
        // With sideways scrolling every column stays and the table is as wide as they need.
        let full_w = if l.wide {
            l.wide_width(self.table_w / s) * s
        } else {
            self.table_w
        };
        let fit = l.fit(full_w / s);
        let others: f32 = fit
            .iter()
            .filter(|x| x.0 != Col::Name)
            .map(|x| x.1 * s)
            .sum();
        let edges = GAP * fit.len().saturating_sub(1) as f32 + 2. * PAD;
        let cols: Vec<(Col, f32)> = fit
            .iter()
            .map(|&(c, w)| {
                let w = if c == Col::Name {
                    (full_w - others - edges).max(0.)
                } else {
                    w * s
                };
                (c, w)
            })
            .collect();

        // Keep the selected row in sight when the selection changes.
        // Not before the list was laid out once: its height is not known yet, and the row would
        // go to the very top with those above it out of sight.
        if f.selected != self.scrolled_to && self.scroll.bounds().size.height > px(0.) {
            if let Some(sel) = &f.selected
                && let Some(i) = f.rows.iter().position(|t| &t.info_hash == sel)
                && let Some(i) = groups::line_of(&f.lines, i)
            {
                let h = theme::row_h(row_height());
                // The first row of a group shows with its heading.
                if i > 0 && matches!(f.lines[i - 1], Line::Head(_)) {
                    crate::views::list::viewport::Rows::reveal(&self.scroll, i - 1, h);
                }
                crate::views::list::viewport::Rows::reveal(&self.scroll, i, h);
            }
            self.scrolled_to = f.selected.clone();
        }

        let body: AnyElement = if !f.ready {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .text_color(p.text_2)
                .child(motion::spinner_in("cl-boot-spin", 16., p.k, cx.reduce_motion()))
                .child(L("Starting BoltTorrent…", "Запуск BoltTorrent…"))
                .into_any_element()
        } else if f.all.is_empty() {
            self.render_empty(f.mode, &p, window, cx)
        } else if f.lines.is_empty() {
            self.render_none(f, &p, cx)
        } else {
            let mut list = div()
                .id("cl-rows")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                // The wheel turns the rows; sideways it is the table's (`wide`).
                .when(l.wide, |d| d.restrict_scroll_to_axis())
                .track_scroll(&self.scroll)
                .flex()
                .flex_col();
            let shown = crate::views::list::viewport::Rows::new(&self.scroll, f.lines.len(), theme::row_h(row_height()), window);
            list = list.children(shown.before());
            for &line in &f.lines[shown.range.clone()] {
                let i = match line {
                    Line::Head(g) => {
                        list = list.child(self.render_group(g, &f.groups[g], l.group, &p, cx));
                        continue;
                    }
                    Line::Row(i) => i,
                };
                let t = f.rows[i];
                let h = t.info_hash.as_str();
                let picked = f.picked.iter().any(|x| x == h);
                let cursor = f.selected.as_deref() == Some(h);
                let highlighted = picked || (f.picked.is_empty() && cursor);
                let look = (l.stripes && i % 2 == 1, l.tint);
                list = list.child(self.render_row(t, &cols, highlighted, cursor, look, &p, window, cx));
            }
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(list.children(shown.after()))
                .when(!l.wide, |d| {
                    d.children(crate::views::dialogs::scroll_thumb(&self.scroll, p.line_2))
                })
                .into_any_element()
        };
        let head = self.render_head(&cols, &p, window, cx);
        let table: AnyElement = if l.wide && !f.lines.is_empty() {
            self.render_wide(full_w, head, body, &p)
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(head)
                .child(body)
                .into_any_element()
        };

        div()
            .id("cl-table")
            .key_context(LIST)
            .track_focus(&self.table_focus)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.kbd = false;
                    window.focus(&this.table_focus, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &tablo::SelectPrev, _, cx| this.step(false, false, cx)),
            )
            .on_action(cx.listener(|this, _: &tablo::SelectNext, _, cx| this.step(true, false, cx)))
            .on_action(cx.listener(|this, _: &tablo::ExtendPrev, _, cx| this.step(false, true, cx)))
            .on_action(cx.listener(|this, _: &tablo::ExtendNext, _, cx| this.step(true, true, cx)))
            .on_action(cx.listener(|this, _: &tablo::QueueUp, _, cx| this.queue_selected(true, cx)))
            .on_action(
                cx.listener(|this, _: &tablo::QueueDown, _, cx| this.queue_selected(false, cx)),
            )
            .on_action(cx.listener(|this, _: &tablo::SelectFirst, _, cx| {
                this.select_at(0, false, cx);
            }))
            .on_action(cx.listener(|this, _: &tablo::SelectLast, _, cx| {
                this.select_at(this.rows.len().saturating_sub(1), false, cx);
            }))
            .on_action(cx.listener(|this, _: &tablo::ExtendFirst, _, cx| {
                this.select_at(0, true, cx);
            }))
            .on_action(cx.listener(|this, _: &tablo::ExtendLast, _, cx| {
                this.select_at(this.rows.len().saturating_sub(1), true, cx);
            }))
            .on_action(cx.listener(|this, _: &tablo::OpenRow, window, cx| {
                // A button in a row has the focus: the key presses that.
                if !this.table_focus.is_focused(window) {
                    cx.propagate();
                    return;
                }
                if let Some(i) = this.cur_index(cx) {
                    let h = this.rows[i].clone();
                    this.open_row(h, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &tablo::ToggleRow, window, cx| {
                // A button in a row has the focus: the key presses that.
                if !this.table_focus.is_focused(window) {
                    cx.propagate();
                    return;
                }
                let t = this
                    .cur_index(cx)
                    .and_then(|i| this.model.read(cx).torrent(&this.rows[i]).cloned());
                if let Some(t) = t {
                    row_actions::toggle_row(&this.model, &t, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &tablo::RemoveRows, _, cx| this.remove_selected(cx)))
            .on_action(cx.listener(|this, _: &tablo::RowMenu, window, cx| {
                let Some(i) = this.cur_index(cx) else { return };
                let h = this.rows[i].clone();
                let at = crate::views::list::viewport::Rows::under(
                    &this.scroll,
                    groups::line_of(&this.lines, i).unwrap_or(i),
                    theme::row_h(row_height()),
                );
                this.open_row_menu(h, at, true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &tablo::PickAll, _, cx| {
                let all = this.rows.clone();
                this.set_picked(all, cx);
            }))
            .on_action(cx.listener(|this, _: &tablo::ClearPicked, _, cx| {
                if this.model.read(cx).picked.is_empty() {
                    cx.propagate();
                } else {
                    this.set_picked(Vec::new(), cx);
                }
            }))
            .relative()
            .children(self.render_hint(f, &p, cx))
            .child(table)
            .children(theme::list_wash(
                window.last_input_was_keyboard()
                    && self.table_focus.is_focused(window)
                    && self.cur_index(cx).is_none(),
            ))
            .into_any_element()
    }

    /// The table with every column, scrolled sideways under its thumb.
    fn render_wide(&self, w: f32, head: AnyElement, body: AnyElement, p: &Palette) -> AnyElement {
        let h = &self.wide_scroll;
        let (view, max) = (h.bounds().size.width.as_f32(), h.max_offset().x.as_f32());
        let thumb = (max > 1. && view > 0.).then(|| {
            let len = (view * view / (view + max)).max(40.).min(view);
            let left = (-h.offset().x.as_f32() / max).clamp(0., 1.) * (view - len);
            let handle = h.clone();
            div()
                .id("cl-wide-thumb")
                .absolute()
                .bottom(px(1.))
                .left(px(left))
                .w(px(len))
                .h(px(8.))
                .flex()
                .items_center()
                .child(div().w_full().h(px(5.)).rounded_full().bg(p.line_2))
                .on_drag(WideDrag, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
                .on_drag_move(move |ev: &DragMoveEvent<WideDrag>, window, _| {
                    let b = handle.bounds();
                    let room = (b.size.width.as_f32() - len).max(1.);
                    let x = (ev.event.position.x - b.left()).as_f32() - len / 2.;
                    let mut at = handle.offset();
                    at.x = px(-(x / room).clamp(0., 1.) * handle.max_offset().x.as_f32());
                    handle.set_offset(at);
                    window.refresh();
                })
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("cl-wide")
                    .flex_1()
                    .min_h_0()
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(h)
                    .child(
                        div()
                            .w(px(w))
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(head)
                            .child(body),
                    ),
            )
            .children(thumb)
            .child(
                div()
                    .absolute()
                    .top(px(head_height()))
                    .bottom_0()
                    .right_0()
                    .w(px(10.))
                    .children(crate::views::dialogs::scroll_thumb(&self.scroll, p.line_2)),
            )
            .into_any_element()
    }

    /// The hint over the table (`views::hints`): on Air whose adapter was never chosen, what to
    /// do; on the empty Intake, where downloads will go.
    fn render_hint(&self, f: &Frame, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !f.ready {
            return None;
        }
        let air = f.scope != Some(Kind::Intake) && self.net != Some(Kind::Intake);
        let model = self.model.clone();
        let hint = if air && self.model.read(cx).needs_adapter() {
            let pick = ui::tool_button(
                "cl-air-need-pick",
                ui::Btn::Outline,
                "settings",
                Some(hints::adapter_button()),
                true,
                p,
            )
            .debug_selector(|| "cl-air-need-pick".into())
            .on_click(move |_, _, cx| model.update(cx, |m, cx| m.pick_adapter(cx)));
            hints::adapter_bar(pick.into_any_element(), true, p)
        } else if f.mode == Kind::Intake && f.all.is_empty() {
            let folder = hints::download_folder(self.model.read(cx))?;
            let free = self.model.update(cx, |m, cx| m.free_space_of(&folder, cx));
            let change = ui::tool_button(
                "cl-intake-folder-change",
                ui::Btn::Outline,
                "folder-open",
                Some(hints::folder_button()),
                true,
                p,
            )
            .debug_selector(|| "cl-intake-folder-change".into())
            .on_click(move |_, _, cx| hints::pick_download_dir(model.clone(), cx));
            let line = hints::folder_line(&folder, free, change.into_any_element(), true, p);
            let qb = self.model.update(cx, |m, cx| m.qb_waiting(cx));
            let model = self.model.clone();
            let qb_line = (qb > 0).then(|| {
                let go = ui::tool_button(
                    "cl-intake-qb-go",
                    ui::Btn::Outline,
                    "log-in",
                    Some(hints::qb_button()),
                    true,
                    p,
                )
                .debug_selector(|| "cl-intake-qb-go".into())
                .on_click(move |_, _, cx| model.update(cx, |m, cx| m.open_qb_import(cx)));
                hints::qb_line(qb, go.into_any_element(), true, p)
            });
            div()
                .id("cl-intake-hints")
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(line)
                .children(qb_line)
        } else {
            return None;
        };
        Some(
            div()
                .flex_shrink_0()
                .px(px(8.))
                .pt(px(8.))
                .pb(px(4.))
                .child(hint)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::list::sort::tests::torrent;

    #[test]
    fn every_column_measures_as_text() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let mut t = torrent("Arch Linux", Kind::Intake, StateName::Downloading);
        t.down_bps = 2048;
        t.eta_secs = Some(90);
        let numbers = HashMap::from([(t.info_hash.clone(), 7)]);
        for c in Col::ALL {
            let (text, extra) = cell_text_of(&numbers, c, &t, "Downloading");
            assert!(extra >= 0.);
            assert!(!text.is_empty(), "{c:?}");
        }
        assert_eq!(cell_text_of(&numbers, Col::Num, &t, "").0, "7");
        assert_eq!(cell_text_of(&numbers, Col::Eta, &t, "").0, "1\u{a0}min");
        // As the details pane: nothing left of a finished torrent, never for a stalled one.
        t.eta_secs = None;
        assert_eq!(cell_text_of(&numbers, Col::Eta, &t, "").0, "∞");
        t.finished = true;
        assert_eq!(cell_text_of(&numbers, Col::Eta, &t, "").0, "—");
        assert_eq!(coarse_duration(12 * 3600 + 34 * 60), "12\u{a0}h");
        assert_eq!(
            cell_text_of(&numbers, Col::Status, &t, "Downloading"),
            ("Downloading".to_owned(), 19.)
        );
    }

    /// A download that waits for its turn to be loaded, for its session or for its check has no
    /// time left to tell, as in the details: a dash, not the ∞ of one standing for want of speed.
    #[test]
    fn a_download_waiting_for_its_turn_has_no_time_left() {
        let numbers = HashMap::new();
        let eta = |state, f: fn(&mut Torrent)| {
            let mut t = torrent("Freesound", Kind::Intake, state);
            t.progress_bytes = 41;
            f(&mut t);
            cell_text_of(&numbers, Col::Eta, &t, "").0
        };
        for state in [StateName::Loading, StateName::WaitingNetwork, StateName::WaitingAdapter] {
            assert_eq!(eta(state, |_| ()), "—", "{state:?}");
        }
        // Waiting for its check, and its check paused midway.
        assert_eq!(eta(StateName::Checking, |_| ()), "—");
        let paused_check = |t: &mut Torrent| {
            t.check = Some(crate::api::CheckRow {
                phase: crate::api::CheckPhase::Full,
                file: None,
            })
        };
        assert_eq!(eta(StateName::Paused, paused_check), "—");
        // Queued, paused, or nobody to download from: never at this rate.
        for state in [StateName::Queued, StateName::Paused, StateName::Downloading] {
            assert_eq!(eta(state, |_| ()), "∞", "{state:?}");
        }
    }

    fn tr(host: &str, error: Option<&str>, contacted: bool, updating: bool) -> crate::api::Tracker {
        crate::api::Tracker {
            host: host.into(),
            error: error.map(Into::into),
            contacted,
            updating,
            ..Default::default()
        }
    }

    /// Issue #36: the column says the best state with a count, and a click puts the torrents
    /// without a working tracker first.
    #[test]
    fn the_tracker_column_counts_and_sorts_errors_first() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let mut ok = torrent("ok", Kind::Intake, StateName::Seeding);
        ok.trackers = vec![tr("a.example", Some("timed out"), true, false), tr("b.example", None, true, false)];
        let mut half = torrent("half", Kind::Intake, StateName::Seeding);
        half.trackers = vec![
            tr("a.example", None, true, false),
            tr("b.example", None, true, false),
            tr("c.example", Some("refused"), true, false),
        ];
        let mut broken = torrent("broken", Kind::Intake, StateName::Seeding);
        broken.trackers = vec![
            tr("plab.site", Some("connection closed before message completed"), true, false),
            tr("x.example", Some("timed out"), true, false),
        ];
        let mut asking = torrent("asking", Kind::Intake, StateName::Seeding);
        asking.trackers = vec![tr("plab.site", Some("timed out"), true, true)];
        let mut fresh = torrent("fresh", Kind::Intake, StateName::Queued);
        fresh.trackers = vec![tr("plab.site", None, false, false)];
        let none = torrent("none", Kind::Intake, StateName::Seeding);
        let numbers = HashMap::new();
        let text = |t: &Torrent| cell_text_of(&numbers, Col::TrackerStatus, t, "").0;
        assert_eq!(text(&ok), "Working 1/2");
        assert_eq!(text(&half), "Working 2/3");
        assert_eq!(text(&broken), "Not working 0/2");
        assert_eq!(text(&asking), "Updating…");
        assert_eq!(text(&fresh), "Not contacted yet");
        assert_eq!(text(&none), "No trackers");
        let base = [&none, &half, &fresh, &ok, &asking, &broken];
        let names = |v: Vec<&Torrent>| v.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        let up = Sort { col: Col::TrackerStatus, desc: false, then: None };
        assert_eq!(
            names(order(&base, up)),
            ["broken", "asking", "fresh", "ok", "half", "none"],
            "none working first; among the working, the smaller share first"
        );
        assert!(!Col::TrackerStatus.first_desc());
        // The words a hint shows: every tracker on its line, its host and what it said.
        let tip = cell_tip(Col::TrackerStatus, &broken, 0).unwrap();
        assert_eq!(tip.lines().count(), 2, "{tip}");
        assert!(tip.starts_with("plab.site · "), "{tip}");
        assert!(cell_tip(Col::TrackerStatus, &none, 0).is_none());
    }

    /// The hint names hosts only: the key in an address never reaches it, nor the row.
    #[test]
    fn the_tracker_hint_keeps_keys_out() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let mut t = torrent("t", Kind::Intake, StateName::Seeding);
        let host = bolttorrent_core::host_of("http://plab.site/ann?uk=SECRET_KEY");
        let error = bolttorrent_core::status::sanitize(
            "error sending request for url (http://plab.site/ann?uk=SECRET_KEY&info_hash=x): timed out",
        );
        t.trackers = vec![crate::api::Tracker {
            host,
            error: Some(error),
            contacted: true,
            seeders: Some(12),
            leechers: Some(3),
            next_announce_secs: Some(1500),
            ..Default::default()
        }];
        let tip = cell_tip(Col::TrackerStatus, &t, 0).unwrap();
        assert!(!tip.contains("SECRET_KEY"), "{tip}");
        assert!(tip.contains("plab.site") && tip.contains("12 seeds, 3 peers"), "{tip}");
        assert!(tip.contains("next in 25"), "{tip}");
        let line = crate::present::with_tracker_fact(crate::present::line(&t, None), &t);
        assert!(line.contains("tracker not working") && !line.contains("SECRET_KEY"), "{line}");
        // A paused torrent's old answers are not news.
        t.state = StateName::Paused;
        assert!(crate::present::tracker_fact(&t).is_none());
    }

    /// The dot reads on the table in both looks, light and dark, and the states differ.
    #[test]
    fn the_tracker_dot_reads_in_both_themes() {
        use crate::present::TrackerState as S;
        for look in [crate::prefs::Look::Classic, crate::prefs::Look::Tablo] {
            for dark in [false, true] {
                let p = Palette::new(dark, Kind::Intake, false, look);
                let (bad, bad_ink) = tracker_inks(S::NotWorking, false, &p);
                let (good, _) = tracker_inks(S::Working, false, &p);
                let (warned, _) = tracker_inks(S::Working, true, &p);
                let (asking, _) = tracker_inks(S::Updating, false, &p);
                for (what, c) in [("bad", bad), ("good", good), ("warned", warned), ("asking", asking)] {
                    assert!(
                        theme::contrast(c, p.bg) >= 2.,
                        "{look:?} dark={dark}: the {what} dot fades into the ground"
                    );
                }
                assert!(theme::contrast(bad_ink, p.bg) >= 4.5, "{look:?} dark={dark}");
                assert!(bad != good && good != warned && asking != good);
            }
        }
    }

    #[test]
    fn a_second_click_turns_the_order_round() {
        let s = Sort::default().click(Col::Down);
        assert_eq!(
            s,
            Sort {
                col: Col::Down,
                desc: true,
                then: None,
            }
        );
        assert_eq!(
            s.click(Col::Down),
            Sort {
                col: Col::Down,
                desc: false,
                then: None,
            }
        );
        // Another column: the one before orders its ties.
        assert_eq!(
            s.click(Col::Name),
            Sort {
                col: Col::Name,
                desc: false,
                then: Some((Col::Down, true)),
            }
        );
    }

    #[test]
    fn ties_go_by_the_column_sorted_before() {
        let mut a = torrent("a", Kind::Intake, StateName::Downloading);
        a.down_bps = 5;
        let mut b = torrent("b", Kind::Intake, StateName::Downloading);
        b.down_bps = 9;
        let mut c = torrent("c", Kind::Intake, StateName::Paused);
        c.down_bps = 7;
        let base = [&a, &b, &c];
        let names = |v: Vec<&Torrent>| v.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        // By speed, then by status: the two downloading ones keep the speed order.
        let s = Sort::default().click(Col::Down).click(Col::Status);
        assert_eq!(s.then, Some((Col::Down, true)));
        assert_eq!(names(order(&base, s)), ["b", "a", "c"]);
        // Turned round, the status goes the other way, the ties still by speed.
        assert_eq!(names(order(&base, s.click(Col::Status))), ["c", "b", "a"]);
    }

    #[test]
    fn rows_sort_by_their_column_and_keep_the_engine_order_on_ties() {
        let mut a = torrent("a", Kind::Intake, StateName::Downloading);
        a.down_bps = 5;
        let mut b = torrent("b", Kind::Intake, StateName::Downloading);
        b.down_bps = 9;
        let c = torrent("c", Kind::Intake, StateName::Paused);
        let base = [&a, &b, &c];
        let names = |v: Vec<&Torrent>| v.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        let down = Sort {
            col: Col::Down,
            desc: true,
            then: None,
        };
        assert_eq!(names(order(&base, down)), ["b", "a", "c"]);
        assert_eq!(names(order(&base, Sort::default())), ["a", "b", "c"]);
        let status = Sort {
            col: Col::Status,
            desc: false,
            then: None,
        };
        assert_eq!(names(order(&base, status)), ["a", "b", "c"]);
    }

    #[test]
    fn connected_seeds_are_counted_only_from_the_whole_peer_list() {
        use crate::api::Peer;
        let peer = |progress| Peer {
            progress,
            up_bps: 0,
        };
        let mut t = torrent("a", Kind::Intake, StateName::Downloading);
        t.seeders = Some(409);
        t.leechers = Some(25);
        t.peers_connected = 22;
        t.peers = vec![peer(Some(1.)), peer(Some(0.4)), peer(None)];
        assert_eq!(seeds(&t), (None, Some(409)), "a partial list says nothing");
        assert_eq!(leeches(&t), (22, Some(25)));
        assert_eq!(pair(seeds(&t)), "— (409)");
        t.peers_connected = 2;
        t.peers = vec![peer(Some(1.)), peer(Some(0.4))];
        assert_eq!(seeds(&t), (Some(1), Some(409)));
        assert_eq!(leeches(&t), (1, Some(25)));
        assert_eq!(pair(seeds(&t)), "1 (409)");
    }

    #[test]
    fn progress_reads_with_one_decimal() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        assert_eq!(pct(0.642), "64.2%");
        assert_eq!(pct(1.0), "100%");
        assert_eq!(pct(0.99999), "99.9%", "100% only when it is all there");
        assert_eq!(pct(0.0), "0%");
        crate::i18n::set_lang(Lang::Ru);
        assert_eq!(pct(0.094), "9,4 %");
        crate::i18n::set_lang(Lang::En);
    }
}
