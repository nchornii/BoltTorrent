//! The table view («Таблица»): one dense line per torrent, made to be compared down a column.
//!
//! A state is told once, by the icon before the name; the column «Состояние» has words only
//! where they add something (the time left, the place in the queue, what an error says). Cells
//! show rather than tell: a bar with its percent for a download, the milestones with the copies
//! for what is whole, the last day as a small chart. The figure that matters is in full ink, its
//! unit in grey, and where there is nothing there is nothing.
//!
//! The columns are the user's (`layout::ListTable`): a heading sorts by its column and turns the
//! order round, dragged it moves the column, its edge resizes it, a right click (or the button at
//! the end of the headings) shows and hides columns. In the order «по состоянию» the rows stand
//! under slim headings with the sums of each state in the columns they belong to; the same sums
//! of the whole list, or of what is picked, close the table.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, DragMoveEvent, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    Point, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, TextRun, Window,
    div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, Snapshot, StateName, Torrent},
    format::{NB, bytes, duration, percent, ratio, speed_parts, when},
    i18n::{L, Lf, Lang, lang},
    layout::{self, Column, GroupBy, ListTable},
    present::{check_paused, copies, engine_text, error_brief, rest_words, share_unknown, state_word},
    stops::{self, Stop},
    theme::{self, KeyStop as _, Palette, glyph},
    views::{
        classic::{
            cat_color,
            groups::{Group, Line},
            site,
            table::{
                TRACKER_DOT, cell_text_of, cell_tip, day_chart, day_sent, head_height, row_height,
                tracker_cell,
            },
        },
        drag,
        health_mark::sign,
        tablo::{anim, figure::split_sign, torrent_icon},
    },
};

use super::{
    Frame, ListView, PopupKind,
    bar::{self, whole},
    columns::{Fitted, Name, Want, cut_middle, fit},
    menu::pause_label,
    queue_drag::QueueList as _,
    row::bar_words,
    sort::{errors_heading, key_of, marked, rests, share_of, starts},
    ui::{icon, mix_over, tip},
};

/// The table's left padding, the state's icon and the gap after it: the names start here.
const PAD_L: f32 = 14.;
const ICON: f32 = 16.;
const NAME_X: f32 = PAD_L + ICON + 9.;
/// A cell's padding.
const PAD: f32 = 8.;
/// The room at the right end of every line: the scroll bar's, and the columns' button's.
const GUTTER: f32 = 26.;
/// The text of a row, of a unit beside a figure, of a heading.
const TEXT: f32 = 13.;
const UNIT: f32 = 11.5;
const HEAD: f32 = 12.;
/// Between a figure and its unit.
const UNIT_GAP: f32 = 3.;
/// The arrow of the sorted column beside its name.
const ARROW: f32 = 12.;
/// The bar of the progress cell: its least length, how much longer a wide window makes it.
const BAR: f32 = 68.;
const BAR_MORE: f32 = 70.;
/// The day's chart.
const DAY: f32 = 96.;
const DAY_MORE: f32 = 48.;
/// A row's button, and the three of them at the end of the name.
const TOOL: f32 = 24.;
const TOOLS: f32 = 3. * TOOL + 10.;
/// No name asks for more room than this.
const NAME_MOST: f32 = 620.;
/// A column of words (a category, a tracker) at the most.
const WORDS_MOST: f32 = 170.;
/// The state's words at the least, so that the column does not jump with every new one.
const WORDS_LEAST: f32 = 84.;
const ERROR: f32 = 140.;
const ERROR_MORE: f32 = 80.;

/// How high a row of the table is, at the user's density and text size. In whole device pixels,
/// as the window draws it: the card ends where its last row does.
pub(super) fn row_h(scale: f32) -> f32 {
    (theme::row_h(row_height()) * scale).floor() / scale
}

/// How high the heading of a group is: lower than a row, a label and no more.
pub(super) fn group_h(scale: f32) -> f32 {
    (theme::row_h(row_height()) * 0.765 * scale).floor() / scale
}

/// A heading dragged to another place among the columns.
#[derive(Clone, Copy)]
struct ColumnMove(Column);

/// A column's edge dragged (its numbers are in `State::resizing`).
#[derive(Clone, Copy)]
struct ColumnResize;

/// Where a resize began: the column, the pointer's x, its width, what the name can give.
#[derive(Clone, Copy)]
struct Resize {
    col: Column,
    x0: f32,
    w0: f32,
    room: f32,
}

/// What the table keeps between frames.
#[derive(Default)]
pub(super) struct State {
    /// The columns as last drawn.
    fitted: Fitted,
    /// Columns the user keeps that have nothing to show in this list.
    empty: Vec<Column>,
    resizing: Option<Resize>,
    moving: Option<Column>,
    /// Where a dragged heading would land: the column under the pointer, before or after it.
    drop: Option<(Column, bool)>,
    /// What the list has to show, and the state of the engine, the tab and the language it was
    /// looked through for: a frame without news does not go through the list.
    has: Rc<Has>,
    has_for: Option<(Arc<Snapshot>, Option<Kind>, Lang)>,
    /// The longest name of the list, and the order and font it was measured for.
    name: f32,
    name_for: u64,
    /// Widths of texts already measured, and the long names as they were cut, by `text_key`.
    widths: RefCell<HashMap<u64, f32>>,
    cuts: RefCell<HashMap<u64, Option<SharedString>>>,
}

/// A width of words in the design, at the user's text size.
fn grown(w: f32) -> f32 {
    w * theme::fs(16.).as_f32() / 16.
}

fn hash_of(x: impl std::hash::Hash) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one(x)
}

fn text_key(text: &str, size: f32, weight: FontWeight, room: f32) -> u64 {
    hash_of((
        text,
        theme::font_text(),
        size.to_bits(),
        weight.0.to_bits(),
        room.to_bits(),
    ))
}

impl State {
    fn has(&mut self, f: &Frame, snap: Option<&Arc<Snapshot>>) -> Rc<Has> {
        let same = match (&self.has_for, snap) {
            (Some((of, scope, l)), Some(snap)) => {
                Arc::ptr_eq(of, snap) && *scope == f.scope && *l == lang()
            }
            _ => false,
        };
        if !same {
            self.has = Rc::new(Has::of(f));
            self.has_for = snap.map(|s| (s.clone(), f.scope, lang()));
        }
        self.has.clone()
    }

    /// How wide `text` is at `size` px of the design, with the table's figures.
    fn width(&self, window: &mut Window, text: &str, size: f32, weight: FontWeight) -> f32 {
        let size = theme::fs(size);
        let key = text_key(text, size.as_f32(), weight, 0.);
        if let Some(w) = self.widths.borrow().get(&key) {
            return *w;
        }
        let run = TextRun {
            len: text.len(),
            font: gpui_kit::Font {
                weight,
                features: theme::tnum(),
                ..theme::font_of(theme::font_text())
            },
            color: gpui_kit::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text.to_owned().into(), size, &[run], None);
        let w = f32::from(line.width);
        let mut widths = self.widths.borrow_mut();
        if widths.len() > 4096 {
            widths.clear();
        }
        widths.insert(key, w);
        w
    }

    /// `name` cut in the middle to fit `room`; None when it fits whole.
    fn cut(&self, window: &mut Window, name: &str, room: f32) -> Option<SharedString> {
        let key = text_key(name, theme::fs(TEXT).as_f32(), FontWeight::SEMIBOLD, room);
        if let Some(c) = self.cuts.borrow().get(&key) {
            return c.clone();
        }
        let c = cut_middle(name, room, |s| {
            self.width(window, s, TEXT, FontWeight::SEMIBOLD)
        })
        .map(SharedString::from);
        let mut cuts = self.cuts.borrow_mut();
        if cuts.len() > 2048 {
            cuts.clear();
        }
        cuts.insert(key, c.clone());
        c
    }
}

/// What the words of a state are: the time one waits for, a quiet word, trouble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Time,
    Quiet,
    Red,
}

/// The words of the column «Состояние»; none where the icon says it all.
fn words(t: &Torrent, queue: Option<u32>) -> Option<(String, Ink)> {
    let quiet = |s: &str| Some((s.to_owned(), Ink::Quiet));
    match t.state {
        StateName::Error => Some((
            t.error
                .as_deref()
                .map_or_else(|| L("error", "ошибка").to_owned(), error_brief),
            Ink::Red,
        )),
        StateName::Downloading => match t.eta_secs.filter(|_| t.down_bps > 0) {
            // Issue #32: with files on the disk not checked yet, its hint says so (`cell_hint`).
            Some(s) => Some((time_left(&crate::format::eta(s)), Ink::Time)),
            None if t.direct.is_some() => quiet(&t.direct.as_ref().map(of_a_file).unwrap_or_default()),
            None if t.rest.is_some() => quiet(&rest_words(t).unwrap_or_default()),
            None if t.peers_connected == 0 => quiet(no_peers()),
            None if t.down_bps == 0 => quiet(no_data()),
            None => None,
        },
        StateName::Queued => match queue.filter(|q| *q > 0) {
            Some(q) => Some((crate::present::place_in_line(q).0, Ink::Quiet)),
            None => quiet(state_word(t)),
        },
        StateName::Seeding if t.forced => quiet(L("forced", "вне очереди")),
        StateName::Seeding => None,
        _ => quiet(state_word(t)),
    }
}

/// A file from a link (issue #46) that receives nothing now, or whose server does not say when it
/// ends.
fn of_a_file(d: &crate::api::DirectRow) -> String {
    match &d.retry {
        // The row says it whole; here is room for the time alone.
        Some(again) => {
            let time = crate::present::soon(again.in_secs);
            Lf!("again in {time}", "снова через {time}")
        }
        None => d.host.clone(),
    }
}

fn no_peers() -> &'static str {
    L("waiting for peers", "ждёт пиров")
}

fn no_data() -> &'static str {
    L("waiting for data", "ждёт данных")
}

fn time_left(d: &str) -> String {
    Lf!("{d} left", "ещё {d}")
}

/// What the torrents of the list have to show: a column nobody fills stays away, and the others
/// are as wide as what is in them.
#[derive(Default)]
struct Has {
    /// Unfinished downloads, and the others: what the progress cell shows.
    part: bool,
    whole: bool,
    /// Some of them have grown into something: a mark stands after the name.
    ranks: bool,
    day: bool,
    /// Added in an earlier year: the date has the year.
    old: bool,
    error: bool,
    /// Downloads under way: the words of one change all the time, so there is room for any.
    loads: bool,
    /// The words of the other states, each once.
    words: Vec<String>,
    /// The longest of their kind.
    category: String,
    host: String,
    folder: String,
    /// Letters of the longest line of tags.
    tags: usize,
}

impl Has {
    fn of(f: &Frame) -> Self {
        use chrono::Datelike as _;
        let mut h = Has::default();
        let (mut category, mut host, mut folder) = ("", "", "");
        let year = u64::from(crate::format::local(f.now).ordinal()) * 86_400;
        let year = f.now.saturating_sub(year);
        let longer = |a: &str, b: &str| b.len() > a.len();
        // The words of a state are the same for all in it, but for the place in the queue and what
        // stopped one that stands.
        let mut seen: HashSet<(u8, bool, Option<Stop>, bool)> = HashSet::new();
        let mut last = None;
        for &t in &f.all {
            let part = t.kind == Kind::Intake && !t.finished;
            h.part |= part;
            h.whole |= !part;
            h.ranks = h.ranks || bar::rank_w(t) > 0.;
            h.day = h.day || t.up_hours.iter().any(|v| *v > 0);
            h.old |= t.added_unix < year;
            match t.state {
                StateName::Error => h.error = true,
                StateName::Queued => {
                    let q = f.queue.get(&t.info_hash).copied().unwrap_or(0);
                    if last.is_none_or(|(_, n)| q > n) {
                        last = Some((t, q));
                    }
                }
                StateName::Downloading => h.loads = true,
                s => {
                    let quiet = t.forced || t.peers_connected == 0;
                    if seen.insert((s as u8, quiet, Stop::of(t), check_paused(t)))
                        && let Some((w, _)) = words(t, None)
                    {
                        h.words.push(w);
                    }
                }
            }
            if let Some(c) = t.category.as_deref().filter(|c| longer(category, c)) {
                category = c;
            }
            if let Some(x) = t.trackers.first().filter(|x| longer(host, &x.host)) {
                host = &x.host;
            }
            if longer(folder, &t.folder) {
                folder = &t.folder;
            }
            if !t.tags.is_empty() {
                h.tags = h.tags.max(t.tags.iter().map(|x| x.chars().count() + 2).sum());
            }
        }
        if let Some((t, q)) = last {
            h.words.extend(words(t, Some(q)).map(|w| w.0));
        }
        (h.category, h.host, h.folder) = (category.into(), host.into(), folder.into());
        h
    }

    /// Whether some torrent of the list has something in column `c`.
    fn fills(&self, c: Column) -> bool {
        match c {
            Column::Status => self.error || self.loads || !self.words.is_empty(),
            Column::Down | Column::Eta | Column::Left => self.part,
            Column::Day => self.day,
            Column::Category => !self.category.is_empty(),
            Column::Tracker => !self.host.is_empty(),
            Column::Tags => self.tags > 0,
            _ => true,
        }
    }
}

/// The heading of a column; the progress cell's says what is in it.
fn label(c: Column, has: &Has) -> &'static str {
    match c {
        Column::Status => L("State", "Состояние"),
        Column::Progress => match (has.part, has.whole) {
            (true, true) => L("Done · copies", "Готово · копии"),
            (false, true) => L("Copies", "Копии"),
            _ => L("Done", "Готово"),
        },
        Column::Added => L("Added", "Добавлена"),
        Column::Finished => L("Completed", "Скачана"),
        Column::Ratio => L("Ratio", "Рейтинг"),
        c => c.label(),
    }
}

/// The columns whose cells are a figure with its unit.
fn amount(c: Column, t: &Torrent) -> Option<u64> {
    Some(match c {
        Column::Size if t.kind == Kind::Intake => t.selected_bytes,
        Column::Size => t.total_bytes,
        Column::Uploaded => t.uploaded_bytes,
        Column::Downloaded => t.downloaded_bytes,
        Column::Left if whole(t) || share_unknown(t) => 0,
        Column::Left => t.selected_bytes.saturating_sub(t.progress_bytes),
        Column::Down => t.down_bps,
        Column::Up => t.up_bps,
        _ => return None,
    })
}

/// The same of several torrents together.
fn sum_of(c: Column, g: &Group) -> Option<u64> {
    Some(match c {
        Column::Size => g.bytes,
        Column::Uploaded => g.sent,
        Column::Downloaded => g.got,
        Column::Left => g.left,
        Column::Down => g.down,
        Column::Up => g.up,
        _ => return None,
    })
}

fn is_speed(c: Column) -> bool {
    matches!(c, Column::Down | Column::Up)
}

/// "4,2" and "ГБ", or "МБ/с".
fn split(c: Column, v: u64) -> (String, String) {
    if is_speed(c) {
        return speed_parts(v);
    }
    let s = bytes(v);
    s.split_once(NB)
        .map_or((s.clone(), String::new()), |(n, u)| (n.to_owned(), u.to_owned()))
}

/// Every unit a column of amounts may have, up to the terabytes.
fn units(c: Column) -> impl Iterator<Item = String> {
    (0..5).map(move |i| split(c, 1 << (10 * i)).1)
}

impl ListView {
    /// How wide the widest unit of the column is: every unit stands in a box this wide, so the
    /// figures before it end on one line.
    fn unit_w(&self, window: &mut Window, c: Column) -> f32 {
        units(c)
            .map(|u| self.table.width(window, &u, UNIT, FontWeight::NORMAL))
            .fold(0., f32::max)
            .ceil()
    }

    /// The boxes of the progress cell's figure and of its sign.
    fn share_w(&self, window: &mut Window) -> (f32, f32) {
        let mut widest = |of: [&str; 2], size: f32, weight: FontWeight| {
            of.into_iter()
                .map(|s| self.table.width(window, s, size, weight).ceil())
                .fold(0., f32::max)
        };
        (
            widest(["0,00", "000"], TEXT, FontWeight::MEDIUM),
            widest(["%", "×"], UNIT, FontWeight::NORMAL),
        )
    }

    /// The room a column asks for: its heading with the arrow, or the widest thing it shows.
    fn want(&self, c: Column, has: &Has, l: &ListTable, window: &mut Window) -> Want {
        let long = duration(23 * 3600 + 59 * 60);
        let head = self.table.width(window, label(c, has), HEAD, FontWeight::MEDIUM) + 4. + ARROW;
        let mut tw = |s: &str| self.table.width(window, s, TEXT, FontWeight::NORMAL);
        let mut more = 0.;
        let value = match c {
            Column::Status => {
                let mut w = has.words.iter().map(|s| tw(s)).fold(0., f32::max);
                if has.loads {
                    for s in [&time_left(&long), no_peers(), no_data()] {
                        w = w.max(tw(s));
                    }
                }
                w = w.clamp(grown(WORDS_LEAST), grown(WORDS_MOST));
                // An error is a sentence: its beginning, and all of it where there is room.
                if has.error {
                    w = w.max(grown(ERROR));
                    more = grown(ERROR_MORE);
                }
                w
            }
            Column::Progress => {
                more = BAR_MORE;
                let (num, sign) = self.share_w(window);
                BAR + 8. + num + 2. + sign
            }
            Column::Day => {
                more = DAY_MORE;
                DAY
            }
            Column::Down
            | Column::Up
            | Column::Size
            | Column::Uploaded
            | Column::Downloaded
            | Column::Left => {
                let num = ["00,0", "000"]
                    .iter()
                    .map(|s| self.table.width(window, s, TEXT, FontWeight::MEDIUM))
                    .fold(0., f32::max);
                num + UNIT_GAP + self.unit_w(window, c)
            }
            Column::Peers => tw("000"),
            Column::Seeds => tw("00 (0000)"),
            Column::Ratio | Column::Availability => tw("000,00"),
            Column::Added | Column::Finished => {
                let month = L("00 May", "00 ноя");
                let w = tw(L("yesterday", "вчера")).max(tw(month));
                if has.old { w.max(tw(&format!("{month} 0000"))) } else { w }
            }
            Column::Eta => tw(&long),
            Column::Seeding => tw(&format!("00{NB}{}", L("min", "мин"))),
            Column::Limits => grown(120.),
            Column::Category => (tw(&has.category) + 15.).min(grown(WORDS_MOST)),
            Column::Tracker => tw(&site(&has.host)).min(grown(WORDS_MOST)),
            Column::TrackerStatus => {
                use crate::present::{TrackerState as S, tracker_state_word};
                let widest = [S::Working, S::Updating, S::NotWorking, S::NotContacted, S::Disabled]
                    .map(|s| tw(&format!("{} 00/00", tracker_state_word(s))))
                    .into_iter()
                    .fold(0., f32::max);
                (widest + TRACKER_DOT + 7.).min(grown(WORDS_MOST))
            }
            Column::Tags => (has.tags as f32 * tw("0")).min(grown(WORDS_MOST)),
            Column::Folder => tw(&has.folder).min(grown(220.)),
            Column::Name | Column::Num => 0.,
        };
        Want {
            col: c,
            base: (head.max(value) + 2. * PAD + 1.).ceil(),
            more,
            set: l.widths.get(&c).copied(),
        }
    }

    /// The room the longest name asks for, its icon and padding with it. Worked out when the list
    /// itself changes, and only the few names with the most letters are measured.
    fn name_room(&mut self, f: &Frame, has: &Has, window: &mut Window) -> Name {
        let size = theme::fs(TEXT).as_f32().to_bits();
        let now = hash_of((self.order_for, f.all.len(), theme::font_text(), size));
        if self.table.name_for != now {
            let mut long: Vec<(usize, &str)> = f
                .all
                .iter()
                .map(|t| (t.name.chars().count(), t.name.as_str()))
                .collect();
            if long.len() > 12 {
                long.select_nth_unstable_by(11, |a, b| b.0.cmp(&a.0));
                long.truncate(12);
            }
            self.table.name = long
                .iter()
                .map(|(_, s)| self.table.width(window, s, TEXT, FontWeight::SEMIBOLD))
                .fold(0., f32::max);
            self.table.name_for = now;
        }
        Name {
            need: (NAME_X + self.table.name + if has.ranks { bar::RANK_W } else { 0. } + 2. * PAD)
                .ceil()
                .min(NAME_MOST),
            tools: TOOLS,
            grow: grown(1.),
        }
    }

    fn edit_table(&self, edit: impl FnOnce(&mut ListTable), cx: &mut Context<Self>) {
        self.model
            .update(cx, |m, cx| m.edit_layout(|l| edit(&mut l.tablo.table), cx));
    }

    /// Why a column that is on is not in the table now, for its line in the menu.
    pub(super) fn column_note(&self, c: Column) -> Option<&'static str> {
        if self.table.empty.contains(&c) {
            Some(L("empty", "пусто"))
        } else if self.table.fitted.out.contains(&c) {
            Some(L("no room", "нет места"))
        } else {
            None
        }
    }

    // ---- the headings --------------------------------------------------------------------------

    fn render_head(
        &self,
        f: &Frame,
        has: &Has,
        l: &ListTable,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fitted = &self.table.fitted;
        let mut head = div()
            .id("tt-head")
            .relative()
            .flex()
            .flex_shrink_0()
            .h(px(head_height()))
            .pr(px(GUTTER))
            .bg(p.bg_2)
            .rounded_t(theme::r_in(16., 1.))
            .border_b_1()
            .border_color(p.line_2)
            .text_size(theme::fs(HEAD))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text_3)
            // A heading dragged out of the row lands nowhere.
            .on_drag_move(cx.listener(|this, ev: &DragMoveEvent<ColumnMove>, _, cx| {
                if !ev.bounds.contains(&ev.event.position) && this.table.drop.take().is_some() {
                    cx.notify();
                }
            }))
            .on_drag_move(
                cx.listener(|this, ev: &DragMoveEvent<ColumnResize>, _, cx| this.resize(ev, cx)),
            )
            .on_drop(cx.listener(|this, m: &ColumnMove, _, cx| {
                this.table.moving = None;
                if let Some((target, after)) = this.table.drop.take() {
                    let c = m.0;
                    this.edit_table(|l| l.move_column(c, target, after), cx);
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.open_columns(ev.position, window, cx);
                    // The menu keeps the focus, as a row's does.
                    window.prevent_default();
                }),
            );
        let ratio = !l.hidden.contains(&Column::Ratio);
        let cells = std::iter::once((Column::Name, fitted.name)).chain(fitted.cols.iter().copied());
        for (c, w) in cells {
            let on = marked(c, f.scope, f.order.by, ratio);
            // The way it runs: down from the biggest, up from the smallest or from «А».
            let down = c.first_desc() != f.order.turned;
            let arrow = on.then(|| {
                let g = if down { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_UP };
                icon(g, ARROW).flex_shrink_0()
            });
            let (hover, press) = (p.text, p.raise_2);
            let key = key_of(c, f.scope);
            let moving = self.table.moving == Some(c);
            let name = label(c, has);
            // The arrow stands on the free side, so that the heading and the figures under it
            // keep one edge.
            let (before, after) = if c.right() { (arrow, None) } else { (None, arrow) };
            let cell = div()
                .id(SharedString::from(format!("th-{c:?}")))
                .debug_selector(|| format!("th-{c:?}"))
                .w(px(w))
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(PAD))
                .when(c == Column::Name, |d| d.pl(px(PAD_L)))
                .when(c.right(), |d| d.justify_end())
                .overflow_hidden()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(on, |d| d.text_color(p.text))
                .when(!on, |d| d.hover(move |s| s.text_color(hover)))
                .active(move |s| s.text_color(hover).bg(press))
                // The heading being dragged stays behind, faint, while its ghost travels.
                .when(moving, |d| d.opacity(0.4))
                .children(before)
                .child(div().min_w_0().truncate().child(name))
                .children(after)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |m, cx| m.set_sort(key, cx))
                }))
                .on_drag_move(
                    cx.listener(move |this, ev: &DragMoveEvent<ColumnMove>, _, cx| {
                        this.drag_over(c, ev, cx)
                    }),
                )
                // The name stays first.
                .when(c != Column::Name, |d| {
                    d.on_drag(ColumnMove(c), move |_, at, _, cx| {
                        drag::Ghost::new(name, Some("grip-vertical"), at, cx)
                    })
                });
            head = head.child(cell);
        }
        // The edges that resize: each column by its left one, the name gives or takes the rest.
        // While a heading is dragged they step aside, or they would catch the drop.
        if self.table.moving.is_none() {
            let room = fitted.name - fitted.easy;
            for (i, &(c, w)) in fitted.cols.iter().enumerate() {
                head = head.child(
                    drag::grip(
                        SharedString::from(format!("th-edge-{c:?}")),
                        true,
                        p.text_3.opacity(0.7),
                    )
                    .debug_selector(|| format!("th-edge-{c:?}"))
                    .left(px(fitted.left_of(i) - 3.5))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, _| {
                            this.table.resizing = Some(Resize {
                                col: c,
                                x0: ev.position.x.as_f32(),
                                w0: w,
                                room,
                            });
                        }),
                    )
                    .on_drag(ColumnResize, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        if ev.click_count() == 2 {
                            // As wide as what it shows, again.
                            this.edit_table(
                                |l| {
                                    l.widths.remove(&c);
                                },
                                cx,
                            );
                        }
                    }))
                    .tooltip(tip(L(
                        "Drag to resize · double click to fit",
                        "Перетащите, чтобы изменить ширину · двойной щелчок подгонит по содержимому",
                    ))),
                );
            }
        }
        // Where a dragged heading would land.
        if let Some((target, after)) = self.table.drop {
            let at = match fitted.cols.iter().position(|x| x.0 == target) {
                Some(i) => fitted.left_of(i) + if after { fitted.cols[i].1 } else { 0. },
                None => fitted.name,
            };
            head = head.child(drag::marker(true, p.k).left(px(at - 1.)));
        }
        let open = matches!(
            self.popup.as_ref().map(|x| &x.kind),
            Some(PopupKind::Columns { .. })
        );
        let button = quiet("th-columns", "columns-3", open, p)
            .when(!open, |d| {
                d.tooltip(tip(L("Columns and groups", "Колонки и\u{a0}группировка")))
            })
            .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                if this.just_closed(PopupKind::COLUMNS, ev) {
                    return;
                }
                this.open_columns(ev.position(), window, cx);
            }));
        head.child(
            div()
                .absolute()
                .right(px(4.))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(button),
        )
        .into_any_element()
    }

    /// The menu of columns and groups, under the headings: what it changes stays in sight.
    fn open_columns(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let at = gpui_kit::point(at.x, at.y + px(head_height() / 2.));
        self.open_popup(PopupKind::Columns { at }, window, cx);
    }

    /// The heading under a dragged one takes it before or after itself; the name always after.
    fn drag_over(&mut self, c: Column, ev: &DragMoveEvent<ColumnMove>, cx: &mut Context<Self>) {
        let moving = ev.drag(cx).0;
        if self.table.moving != Some(moving) {
            self.table.moving = Some(moving);
            cx.notify();
        }
        let (b, at) = (ev.bounds, ev.event.position);
        if !b.contains(&at) {
            return;
        }
        let after = c == Column::Name || at.x > b.center().x;
        if self.table.drop != Some((c, after)) {
            self.table.drop = Some((c, after));
            cx.notify();
        }
    }

    /// The first move of a drag keeps every column as wide as it is now; from then on only the
    /// dragged one changes, and the name.
    fn resize(&mut self, ev: &DragMoveEvent<ColumnResize>, cx: &mut Context<Self>) {
        let Some(r) = self.table.resizing else { return };
        let dx = ev.event.position.x.as_f32() - r.x0;
        let w = layout::resized(r.col, r.w0, -1., dx, r.room).round();
        let all = self.table.fitted.cols.clone();
        if all.iter().any(|x| x.0 == r.col && x.1 == w) {
            return;
        }
        self.edit_table(
            |l| {
                l.widths.extend(all);
                l.set_width(r.col, w);
            },
            cx,
        );
    }

    // ---- the cells -----------------------------------------------------------------------------

    /// A figure and its unit at the right edge of a cell.
    fn qty(
        &self,
        c: Column,
        v: u64,
        (ink, weight): (Hsla, FontWeight),
        unit_w: f32,
        p: &Palette,
    ) -> Div {
        let (num, unit) = split(c, v);
        div()
            .flex()
            .items_baseline()
            .whitespace_nowrap()
            .text_color(ink)
            .font_weight(weight)
            .child(num)
            .child(
                div()
                    .ml(px(UNIT_GAP))
                    .w(px(unit_w))
                    .map(on_line)
                    .text_size(theme::fs(UNIT))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(p.text_3)
                    .child(unit),
            )
    }

    /// The bar and its figure: how much of a download is here, how many copies of what is whole
    /// went out. What stands is paler.
    fn progress(&self, t: &Torrent, w: f32, (num_w, sign_w): (f32, f32), p: &Palette) -> Div {
        let room = w - 2. * PAD - 8. - num_w - 2. - sign_w;
        let still = !matches!(
            t.state,
            StateName::Seeding | StateName::Downloading | StateName::Checking | StateName::Moving
        );
        let (text, nothing) = if whole(t) {
            let c = copies(t);
            (ratio(c), c <= 0.)
        } else if share_unknown(t) {
            // Its files wait for a check: a dash, not the share it had.
            ("—".to_owned(), true)
        } else {
            let share = share_of(t).0;
            (percent(share), share <= 0.)
        };
        let (num, sign) = split_sign(&text);
        let ink = match (nothing, still) {
            (true, _) => p.text_3,
            (_, true) => p.text_2,
            _ => p.text,
        };
        div()
            .w_full()
            .flex()
            .items_center()
            .child(bar::boxed(t, room, bar::CELL, p))
            .child(
                div()
                    .ml(px(8.))
                    .flex_shrink_0()
                    .flex()
                    .items_baseline()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .w(px(num_w))
                            .flex()
                            .justify_end()
                            .text_color(ink)
                            .font_weight(FontWeight::MEDIUM)
                            .child(num),
                    )
                    .child(
                        div()
                            .ml(px(2.))
                            .w(px(sign_w))
                            .map(on_line)
                            .text_size(theme::fs(UNIT))
                            .text_color(p.text_3)
                            .child(sign),
                    ),
            )
    }

    /// What a row shows in column `c`; None where it has nothing to say.
    fn cell(
        &self,
        c: Column,
        t: &Torrent,
        f: &Frame,
        look: &Look,
        w: f32,
        p: &Palette,
    ) -> Option<AnyElement> {
        let text = |s: String, ink: Hsla| {
            let d = div().min_w_0().truncate().text_color(ink).child(s);
            Some(d.into_any_element())
        };
        match c {
            Column::Status => {
                let queue = f.queue.get(&t.info_hash).copied();
                let (s, ink) = words(t, queue)?;
                text(
                    s,
                    match ink {
                        Ink::Time => p.text_2,
                        Ink::Quiet => p.text_3,
                        Ink::Red => p.red,
                    },
                )
            }
            Column::Progress => Some(self.progress(t, w, look.share_w, p).into_any_element()),
            Column::Day => day_chart(t, 15., p).map(|c| c.w_full().into_any_element()),
            Column::Peers if t.peers_connected == 0 => None,
            Column::Peers => text(t.peers_connected.to_string(), p.text_2),
            Column::Added => text(when(t.added_unix, f.now), p.text_3),
            Column::Finished => text(when(t.finished_unix?, f.now), p.text_3),
            Column::Category => {
                let name = t.category.clone()?;
                let dot = div()
                    .flex_shrink_0()
                    .size(px(8.))
                    .rounded(theme::r(3.))
                    .bg(cat_color(&name, p));
                let d = div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(dot)
                    .child(div().min_w_0().truncate().text_color(p.text_2).child(name));
                Some(d.into_any_element())
            }
            Column::Tags if t.tags.is_empty() => None,
            Column::Tags => text(t.tags.join(", "), p.text_2),
            Column::TrackerStatus => Some(tracker_cell(t, p).into_any_element()),
            c => {
                if let Some(v) = amount(c, t) {
                    // The speeds are what one looks at; the sizes stand behind them.
                    let ink = if is_speed(c) {
                        (p.text, FontWeight::MEDIUM)
                    } else {
                        (p.text_2, FontWeight::NORMAL)
                    };
                    return (v > 0)
                        .then(|| self.qty(c, v, ink, look.unit_w(c), p).into_any_element());
                }
                let s = cell_text_of(&HashMap::new(), c, t, "").0;
                if matches!(s.as_str(), "" | "—" | "∞") {
                    return None;
                }
                text(s, p.text_2)
            }
        }
    }

    /// The sums of a group, or of the whole table, each under the column it is the sum of.
    fn sums(&self, g: &Group, ink: (Hsla, FontWeight), look: &Look, p: &Palette) -> Vec<Div> {
        let cols = &self.table.fitted.cols;
        cols.iter()
            .map(|&(c, w)| {
                let cell = cell_box(c, w);
                if let Some(v) = sum_of(c, g).filter(|v| *v > 0) {
                    cell.child(self.qty(c, v, ink, look.unit_w(c), p))
                } else if c == Column::Peers && g.peers > 0 {
                    cell.child(div().text_color(ink.0).child(g.peers.to_string()))
                } else {
                    cell
                }
            })
            .collect()
    }

    // ---- the lines -----------------------------------------------------------------------------

    /// The heading of a group: its name, how many are in it, the sums in their columns. A press
    /// folds it.
    fn group_head(
        &self,
        i: usize,
        g: &Group,
        trouble: bool,
        look: &Look,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = g.label.clone();
        let hover = p.raise;
        let mark = if g.folded { glyph::CHEVRON_RIGHT } else { glyph::CHEVRON_DOWN };
        let title = div()
            .w(px(self.table.fitted.name))
            .flex_shrink_0()
            .h_full()
            .flex()
            .items_center()
            .pl(px(PAD_L))
            .pr(px(PAD))
            .overflow_hidden()
            .text_size(theme::fs(HEAD))
            .text_color(p.text_3)
            .child(
                div()
                    .w(px(ICON))
                    .mr(px(NAME_X - PAD_L - ICON))
                    .flex_shrink_0()
                    .flex()
                    .justify_center()
                    .child(icon(mark, 12.)),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if trouble { p.red } else { p.text_2 })
                    .child(name.clone()),
            )
            .child(div().ml(px(8.)).flex_shrink_0().child(g.n.to_string()));
        div()
            .id(("tt-group", i))
            .debug_selector(|| format!("tt-group-{}", g.label))
            .flex_shrink_0()
            .h(px(self.steps.low))
            .flex()
            .items_center()
            .pr(px(GUTTER))
            .border_b_1()
            .border_color(p.line)
            .bg(p.text.opacity(if p.dark { 0.028 } else { 0.032 }))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .font_features(theme::tnum())
            .text_size(theme::fs(TEXT))
            .whitespace_nowrap()
            .child(title)
            .children(self.sums(g, (p.text_3, FontWeight::NORMAL), look, p))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.folded.remove(&name) {
                    this.folded.insert(name.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// The three buttons of a row at the end of its name, which is cut shorter for them: the
    /// figures do not move and nothing is covered.
    fn tools(&self, t: &Torrent, stop: bool, p: &Palette, cx: &mut Context<Self>) -> Div {
        let tips = self.popup.is_none();
        let h = &t.info_hash;
        let (hp, hf, hm) = (h.clone(), h.clone(), h.clone());
        let go = if starts(t) { "play" } else { "pause" };
        div()
            .flex()
            .flex_shrink_0()
            .gap(px(1.))
            .children((!rests(t)).then(|| {
                quiet(format!("tt-pause-{h}"), go, false, p)
                    .tab_stop(stop)
                    .when(tips, |d| d.tooltip(tip(pause_label(t))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.select(Some(hp.clone()), cx);
                        if let Some(t) = this.model.read(cx).torrent(&hp).cloned() {
                            this.toggle_pause(&t, cx);
                        }
                    }))
            }))
            .child(
                quiet(format!("tt-folder-{h}"), "folder-open", false, p)
                    .tab_stop(stop)
                    .when(tips, |d| d.tooltip(tip(L("Open folder", "Открыть папку"))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.select(Some(hf.clone()), cx);
                        if let Some(t) = this.model.read(cx).torrent(&hf).cloned() {
                            this.reveal(&t, cx);
                        }
                    })),
            )
            .child(
                quiet(format!("tt-more-{h}"), "ellipsis", false, p)
                    .tab_stop(stop)
                    .when(tips, |d| d.tooltip(tip(L("More", "Ещё"))))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        // A second click on «⋯» closes the menu it opened.
                        if this.just_closed(0, ev) {
                            return;
                        }
                        this.select(Some(hm.clone()), cx);
                        let at = ev.position();
                        let at = gpui_kit::point(at.x, at.y + px(8.));
                        this.open_row_menu(hm.clone(), at, window, cx);
                    })),
            )
    }

    /// The state's icon; what troubles the torrent stands in its place, in amber.
    fn state_mark(
        &self,
        t: &Torrent,
        selected: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(m) = crate::mark::mark(t) {
            let h = t.info_hash.clone();
            return sign(format!("tt-health-{h}"), m, self.popup.is_none(), selected, p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.select(Some(h.clone()), cx);
                    this.model.update(cx, |x, cx| {
                        x.open_details(Some(h.clone()), Some(m.tab()), cx)
                    });
                }))
                .into_any_element();
        }
        let ink = if t.state == StateName::Error {
            p.red
        } else if t.up_bps > 0 || t.down_bps > 0 || (t.state.on_files() && !t.check_waits()) {
            p.text
        } else {
            p.text_3
        };
        torrent_icon(t, ICON, ink).into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        t: &Torrent,
        f: &Frame,
        picked: bool,
        last: bool,
        look: &Look,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let h = t.info_hash.clone();
        let key = |what: &str| SharedString::from(format!("tt-{what}-{h}"));
        let selected = f.selected.as_deref() == Some(h.as_str());
        let over = self.hovered.as_ref() == Some(&h);
        // As the rows': hover fades in briefly, a selection and a pick land at once.
        let hov = anim::fade(window, cx, key("hov"), over, false);
        let ground = match (picked, selected) {
            (true, _) => Some(mix_over(p.k, p.raise, if selected { 0.2 } else { 0.12 })),
            (false, true) => Some(p.raise_3),
            (false, false) => (hov > 0.001).then(|| p.raise.opacity(hov)),
        };
        let tips = self.popup.is_none();
        let name_w = self.table.fitted.name;
        // The row under the pointer has its buttons; the selected one keeps them while its whole
        // name fits beside them.
        let rank = bar::rank_w(t);
        let beside = (name_w - NAME_X - PAD - TOOLS - rank).max(0.);
        let tools = over || (selected && self.table.cut(window, &t.name, beside).is_none());
        let room = if tools { beside } else { name_w - NAME_X - PAD - rank };
        let cut = self.table.cut(window, &t.name, room.max(0.));
        // No hint while a menu is open: it opens on the line, under the pointer.
        let full = (cut.is_some() && tips).then(|| t.name.clone());
        let name = cut.unwrap_or_else(|| t.name.clone().into());
        let name_cell = div()
            .relative()
            .w(px(name_w))
            .flex_shrink_0()
            .h_full()
            .flex()
            .items_center()
            .pl(px(PAD_L))
            .pr(px(PAD))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text)
            .child(
                div()
                    .w(px(ICON))
                    .mr(px(NAME_X - PAD_L - ICON))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.state_mark(t, selected, p, cx)),
            )
            .child(
                div()
                    .id(key("name"))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(name)
                    .when_some(full, |d, full| d.tooltip(tip(full))),
            )
            .children(
                bar::rank_mark(key("rank"), t, tips, p).map(|m| m.ml(px(bar::RANK_GAP))),
            )
            .child(div().flex_1())
            .when(tools, |d| d.child(self.tools(t, selected, p, cx)));
        let mut line = div()
            .id(SharedString::from(format!("tt-{h}")))
            .relative()
            .flex()
            .flex_shrink_0()
            .h(px(self.steps.row))
            .pr(px(GUTTER))
            .text_size(theme::fs(TEXT))
            .font_features(theme::tnum())
            .when(!last, |d| d.border_b_1().border_color(p.line))
            .children(ground.map(|c| div().absolute().top_0().left_0().size_full().bg(c)))
            .child(name_cell);
        for &(c, w) in &self.table.fitted.cols {
            let cell = cell_box(c, w).children(self.cell(c, t, f, look, w, p));
            let hint = if tips { cell_hint(c, t, f.now) } else { None };
            line = line.child(match hint {
                Some(s) => cell
                    .id(key(&format!("{c:?}")))
                    .tooltip(tip(s))
                    .into_any_element(),
                None => cell.into_any_element(),
            });
        }
        let line = line.children(self.grip(t, 1., p, cx));
        self.row_events(self.queue_row(line, t, cx), &h, cx).into_any_element()
    }

    pub(super) fn render_table(
        &mut self,
        f: &Frame,
        picked: &HashSet<&str>,
        extra: Option<AnyElement>,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !cx.has_active_drag() {
            // A drag let go outside the headings ends without a drop.
            self.table.moving = None;
            self.table.drop = None;
        }
        let l = self.model.read(cx).prefs.layout.tablo.table.clone();
        let by_state = l.groups_by(f.order) == GroupBy::Status;
        let has = self.table.has(f, self.model.read(cx).snap.as_ref());
        let (shown, empty): (Vec<Column>, Vec<Column>) =
            l.shown().into_iter().partition(|c| has.fills(*c));
        let wants: Vec<Want> = shown
            .iter()
            .map(|c| self.want(*c, &has, &l, window))
            .collect();
        let name = self.name_room(f, &has, window);
        let width = self.list_width(window, cx) - 2. - GUTTER;
        self.table.fitted = fit(&wants, width, name);
        self.table.empty = empty;
        let look = Look {
            units: shown
                .iter()
                .filter(|c| sum_of(**c, &Group::default()).is_some())
                .map(|c| (*c, self.unit_w(window, *c)))
                .collect(),
            share_w: self.share_w(window),
        };

        let head = self.render_head(f, &has, &l, p, cx);
        let n = f.lines.len();
        let (shown, above, below) = self.steps.part(&self.scroll, window);
        let spare = |h: f32| (h > 0.).then(|| div().flex_shrink_0().h(px(h)));
        // One row would only be said twice.
        let foot = (l.totals && f.total.n > 1).then(|| self.render_foot(f, picked, &look, p));
        let mut body = div()
            .id("list-scroll")
            .debug_selector(|| "list-scroll".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .children(spare(above));
        for i in shown {
            body = body.child(match f.lines[i] {
                Line::Head(i) => {
                    let g = &f.groups[i];
                    let trouble = by_state && g.label == errors_heading();
                    self.group_head(i, g, trouble, &look, p, cx)
                }
                Line::Row(r) => {
                    let t = f.rows[r];
                    let pk = picked.contains(t.info_hash.as_str());
                    self.line(t, f, pk, i + 1 == n, &look, p, window, cx)
                }
            });
        }
        // A short list is a short card: its sums come right under the last row, and what is
        // left of the window is the window's.
        let height = 2.
            + head_height()
            + self.steps.height()
            + if foot.is_some() { head_height() } else { 0. };
        div()
            .relative()
            .min_h_0()
            .map(|d| if extra.is_some() { d.flex_1() } else { d.h(px(height)) })
            .rounded(theme::r(16.))
            .bg(p.bg_2)
            .border_1()
            .border_color(p.line)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(body.children(spare(below)).children(extra))
                    .children(self.landing(p.k))
                    .children(crate::views::dialogs::scroll_thumb(&self.scroll, p.line_2)),
            )
            .children(foot)
            // A line scrolled half under a corner keeps it round.
            .child(crate::views::dialogs::round_corners(
                theme::r(16.),
                1.,
                Some(p.line),
                p.window_bg(),
            ))
            .into_any_element()
    }

    /// The line of sums under the rows: of what is picked, else of every row of the list.
    fn render_foot(&self, f: &Frame, picked: &HashSet<&str>, look: &Look, p: &Palette) -> Div {
        let mut some = Group::default();
        for t in f.rows.iter().filter(|t| picked.contains(t.info_hash.as_str())) {
            some.add(t);
        }
        let g = if some.n > 0 { &some } else { &f.total };
        let (n, all) = (g.n, f.all.len());
        let text = match (some.n > 0, n < all) {
            (true, _) => Lf!("{n} selected", "Выбрано {n}"),
            (_, true) => Lf!("{n} of {all}", "{n} из {all}"),
            _ => L("Total", "Всего").to_owned(),
        };
        div()
            .debug_selector(|| "tt-foot".into())
            .flex()
            .flex_shrink_0()
            .h(px(head_height()))
            .items_center()
            .pr(px(GUTTER))
            .bg(p.bg_2)
            .border_t_1()
            .border_color(p.line_2)
            .rounded_b(theme::r_in(16., 1.))
            .font_features(theme::tnum())
            .text_size(theme::fs(TEXT))
            .child(
                div()
                    .w(px(self.table.fitted.name))
                    .flex_shrink_0()
                    .pl(px(PAD_L))
                    .pr(px(PAD))
                    .truncate()
                    .text_size(theme::fs(HEAD))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_3)
                    .child(text),
            )
            .children(self.sums(g, (p.text_2, FontWeight::MEDIUM), look, p))
    }
}

/// What every row of one frame is drawn with.
struct Look {
    /// The boxes of the units, so that the figures of a column end on one line.
    units: HashMap<Column, f32>,
    /// The progress cell's figure and sign.
    share_w: (f32, f32),
}

impl Look {
    fn unit_w(&self, c: Column) -> f32 {
        self.units.get(&c).copied().unwrap_or(0.)
    }
}

/// Lifts a unit to the line its figure stands on: aligned by their own boxes the smaller letters
/// hang a pixel under it.
fn on_line(d: Div) -> Div {
    d.relative().top((theme::fs(UNIT) - theme::fs(TEXT)) * 0.65)
}

/// The box of a cell: its width and padding, figures at its right edge.
fn cell_box(c: Column, w: f32) -> Div {
    div()
        .relative()
        .w(px(w))
        .flex_shrink_0()
        .h_full()
        .flex()
        .items_center()
        .px(px(PAD))
        .overflow_hidden()
        .when(c.right(), |s| s.justify_end())
}

/// What a cell says in full under the pointer.
fn cell_hint(c: Column, t: &Torrent, now: u64) -> Option<String> {
    match c {
        Column::Status if t.state != StateName::Error => {
            // What of its files is not checked yet stands in its line (issue #32).
            let line = rest_words(t).map(|_| crate::present::line(t, None));
            match (line, stops::hint(t)) {
                (Some(line), Some(why)) => Some(format!("{line}\n{why}")),
                (line, why) => line.or(why),
            }
        }
        Column::Status => {
            let e = t.error.as_deref().filter(|_| t.state == StateName::Error)?;
            Some(engine_text(e))
        }
        Column::Progress => Some(bar_words(t)),
        Column::Day if day_sent(t) == 0 => None,
        c => cell_tip(c, t, now),
    }
}

/// A small button of the table: no edge of its own, it lights up under the pointer on any ground.
fn quiet(id: impl Into<SharedString>, name: &'static str, on: bool, p: &Palette) -> Stateful<Div> {
    let id: SharedString = id.into();
    let selector = id.to_string();
    let (ink, hover, press) = (p.text, p.text.opacity(0.1), p.text.opacity(0.17));
    div()
        .id(id)
        .debug_selector(move || selector)
        .flex_shrink_0()
        .size(px(TOOL))
        .rounded(theme::r(7.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(if on { p.text } else { p.text_2 })
        .when(on, |d| d.bg(hover))
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.bg(hover).text_color(ink))
        .active(move |s| s.bg(press).text_color(ink))
        .child(theme::svg_icon_inherit(name, 16.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::list::sort::tests::torrent;

    #[test]
    fn the_state_speaks_only_when_it_adds_something() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let of = |state| torrent("t", Kind::Intake, state);
        assert_eq!(words(&of(StateName::Seeding), None), None);
        let mut t = of(StateName::Downloading);
        t.peers_connected = 3;
        t.down_bps = 1000;
        t.eta_secs = Some(90);
        assert_eq!(words(&t, None), Some((format!("1{NB}min left"), Ink::Time)));
        (t.down_bps, t.peers_connected) = (0, 0);
        assert_eq!(words(&t, None).unwrap().0, "waiting for peers");
        assert_eq!(cell_hint(Column::Status, &t, 0), None);
        t.rest = Some(crate::api::RestRow { bytes: 5 << 20, fraction: None });
        assert_eq!(words(&t, None).unwrap().0, format!("5.0{NB}MB waiting for check"));
        let hint = cell_hint(Column::Status, &t, 0).unwrap();
        assert!(hint.contains("waiting for check · no peers yet"), "{hint}");
        assert_eq!(words(&of(StateName::Paused), None).unwrap().0, "paused");
        assert_eq!(words(&of(StateName::Queued), Some(2)).unwrap().0, "2nd in line");
        let mut e = of(StateName::Error);
        e.error = Some("No space left on the disk".into());
        let said = words(&e, None);
        assert_eq!(said, Some(("no space left on the disk".into(), Ink::Red)));
    }

    #[test]
    fn an_amount_splits_into_a_figure_and_its_unit() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::Ru);
        assert_eq!(split(Column::Size, 3 << 29), ("1,5".into(), "ГБ".into()));
        assert_eq!(split(Column::Up, 1 << 20), ("1,0".into(), "МБ/с".into()));
        assert_eq!(units(Column::Down).nth(3).unwrap(), "ГБ/с");
        crate::i18n::set_lang(Lang::En);
    }
}
