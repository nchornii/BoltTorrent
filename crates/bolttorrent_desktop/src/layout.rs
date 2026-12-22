//! The user's arrangement of the window: which panels show, where they dock and how big they
//! are, the order and widths of the table's columns, the order of Tablo's tiles, the windows
//! that were taken out of the main one. Saved in `window.json` under `"layout"`; Settings →
//! «Раскладка» and the panels themselves (drag, resize, right-click) change it through
//! `AppModel::set_layout`.
//!
//! Every field has a default, and each is read on its own: an older, newer or hand-edited file
//! loses only the values it got wrong. Lists skip names they do not know.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    api::Kind,
    i18n::L,
    model::{Order, PaneTab, ViewMode},
};

// ---- reading leniently ----------------------------------------------------------------------

fn object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// `m[k]` into `slot` when it reads as a `T`; else `slot` keeps its default.
fn pick<T: DeserializeOwned>(m: &Map<String, Value>, k: &str, slot: &mut T) {
    if let Some(x) = m.get(k).and_then(|v| T::deserialize(v).ok()) {
        *slot = x;
    }
}

/// A list of names: the ones it knows, in their order.
fn pick_list<T: DeserializeOwned>(m: &Map<String, Value>, k: &str, slot: &mut Vec<T>) {
    if let Some(Value::Array(a)) = m.get(k) {
        *slot = a.iter().filter_map(|v| T::deserialize(v).ok()).collect();
    }
}

/// A finite number, or the default.
fn pick_f32(m: &Map<String, Value>, k: &str, slot: &mut f32) {
    if let Some(x) = m.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()) {
        *slot = x as f32;
    }
}

/// The widths of a table's columns: those it knows, with a number.
fn pick_widths(m: &Map<String, Value>) -> BTreeMap<Column, f32> {
    let Some(Value::Object(w)) = m.get("widths") else {
        return BTreeMap::new();
    };
    w.iter()
        .filter_map(|(k, v)| {
            let c = Column::deserialize(Value::String(k.clone())).ok()?;
            let x = v.as_f64().filter(|x| x.is_finite())?;
            Some((c, x as f32))
        })
        .collect()
}

/// A saved table lists every column it knew: one of `extra` that came since waits in the menu,
/// as it does in a new layout.
fn hide_new(m: &Map<String, Value>, extra: &[Column], hidden: &mut Vec<Column>) {
    for c in extra {
        let name = serde_json::to_value(c).unwrap_or_default();
        let knew = matches!(m.get("columns"), Some(Value::Array(a)) if a.contains(&name));
        if !knew && !hidden.contains(c) {
            hidden.push(*c);
        }
    }
}

/// Every item of `all` once: those of `order` first, in their order, then the missing ones
/// where the default order has them.
fn complete<T: Copy + PartialEq>(order: &mut Vec<T>, all: &[T]) {
    let mut seen = Vec::with_capacity(all.len());
    order.retain(|x| {
        let fresh = all.contains(x) && !seen.contains(x);
        seen.push(*x);
        fresh
    });
    for (i, x) in all.iter().enumerate() {
        if !order.contains(x) {
            // After the item that comes before it by default, else at the front.
            let at = all[..i]
                .iter()
                .rev()
                .find_map(|prev| order.iter().position(|o| o == prev))
                .map_or(0, |p| p + 1);
            order.insert(at, *x);
        }
    }
}

fn dedup<T: PartialEq>(v: &mut Vec<T>) {
    let mut i = 0;
    while i < v.len() {
        if v[..i].contains(&v[i]) {
            v.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Moves `x` to stand before (`after == false`) or after `target`; `None`: to the end.
fn move_in<T: Copy + PartialEq>(order: &mut Vec<T>, x: T, target: Option<T>, after: bool) {
    if target == Some(x) {
        return;
    }
    order.retain(|o| *o != x);
    let at = match target.and_then(|t| order.iter().position(|o| *o == t)) {
        Some(i) if after => i + 1,
        Some(i) => i,
        None => order.len(),
    };
    order.insert(at, x);
}

fn toggle<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if let Some(i) = v.iter().position(|o| *o == x) {
        v.remove(i);
    } else {
        v.push(x);
    }
}

// ---- the tables' columns -----------------------------------------------------------------------

/// The columns of the two tables: Classic's (`.t-cols` of variant A) and Tablo's («Таблица»,
/// `ListTable`), each with an arrangement of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    Num,
    Name,
    Size,
    Progress,
    Status,
    Seeds,
    Peers,
    Down,
    Up,
    Eta,
    Ratio,
    Category,
    Tags,
    /// The site of its first tracker.
    Tracker,
    /// Whether its trackers answer: the best of them, and how many of all work (issue #36).
    TrackerStatus,
    Added,
    Finished,
    /// What is left to download.
    Left,
    Downloaded,
    Uploaded,
    /// How long it has been seeding.
    Seeding,
    /// Its own limits: how fast it may go, what it seeds up to.
    Limits,
    Folder,
    /// Distributed copies among the connected peers (qBittorrent's Availability).
    Availability,
    /// What went out in the last 24 hours, hour by hour.
    Day,
}

/// The gap between cells and the padding at the table's sides.
pub const COL_GAP: f32 = 8.;
pub const COL_PAD: f32 = 12.;
/// The name keeps at least this much before other columns go.
pub const NAME_MIN: f32 = 150.;
/// The name's width in a table that scrolls sideways.
pub const NAME_WIDE: f32 = 300.;
/// No column is made wider than this by hand.
pub const COL_MAX: f32 = 420.;

impl Column {
    pub const ALL: [Column; 25] = [
        Column::Num,
        Column::Name,
        Column::Category,
        Column::Size,
        Column::Progress,
        Column::Status,
        Column::Seeds,
        Column::Peers,
        Column::Down,
        Column::Up,
        Column::Eta,
        Column::Ratio,
        Column::Tags,
        Column::Tracker,
        Column::TrackerStatus,
        Column::Added,
        Column::Finished,
        Column::Left,
        Column::Downloaded,
        Column::Uploaded,
        Column::Seeding,
        Column::Limits,
        Column::Folder,
        Column::Availability,
        Column::Day,
    ];

    /// The columns that wait in the header's menu until the user shows them: with all of them
    /// the table would be a spreadsheet.
    pub const EXTRA: [Column; 13] = [
        Column::Tags,
        Column::Tracker,
        Column::TrackerStatus,
        Column::Added,
        Column::Finished,
        Column::Left,
        Column::Downloaded,
        Column::Uploaded,
        Column::Seeding,
        Column::Limits,
        Column::Folder,
        Column::Availability,
        Column::Day,
    ];

    /// The columns a narrowing window lets go of, first to go first.
    pub const DROP: [Column; 20] = [
        Column::Day,
        Column::Availability,
        Column::Limits,
        Column::Seeding,
        Column::Folder,
        Column::Finished,
        Column::Tracker,
        Column::Downloaded,
        Column::Uploaded,
        Column::Left,
        Column::Added,
        Column::Tags,
        Column::Category,
        Column::Ratio,
        Column::Peers,
        Column::Seeds,
        Column::Eta,
        // Only shown by hand, to find the torrents no tracker answers: it outlasts the other
        // extras and the swarm's numbers.
        Column::TrackerStatus,
        Column::Num,
        Column::Size,
    ];

    /// The header menu's groups, so that two dozen names read at a glance.
    pub const GROUPS: [&'static [Column]; 4] = [
        &[
            Column::Num,
            Column::Size,
            Column::Progress,
            Column::Status,
            Column::Eta,
            Column::Left,
        ],
        &[
            Column::Down,
            Column::Up,
            Column::Day,
            Column::Seeds,
            Column::Peers,
            Column::Availability,
            Column::Limits,
        ],
        &[
            Column::Ratio,
            Column::Downloaded,
            Column::Uploaded,
            Column::Seeding,
            Column::Added,
            Column::Finished,
        ],
        &[
            Column::Category,
            Column::Tags,
            Column::Tracker,
            Column::TrackerStatus,
            Column::Folder,
        ],
    ];

    /// The concept's grid widths; the name takes what is left.
    pub fn default_width(self) -> f32 {
        match self {
            Column::Num => 22.,
            Column::Name => 0.,
            Column::Size => 66.,
            Column::Progress => 128.,
            // «Ждёт проверки», «Ещё не открыт», "Waiting for check" read whole beside their
            // icon; no wider, or a 1200 px window loses Seeds.
            Column::Status => 128.,
            Column::Seeds => 62.,
            Column::Peers => 56.,
            Column::Down => 74.,
            Column::Up => 68.,
            Column::Eta => 66.,
            Column::Ratio => 44.,
            Column::Category => 96.,
            Column::Tags => 120.,
            Column::Tracker => 120.,
            // «Не работает 0/2», "Not contacted yet" beside the dot.
            Column::TrackerStatus => 144.,
            Column::Added | Column::Finished => 96.,
            Column::Left | Column::Downloaded | Column::Uploaded => 72.,
            Column::Seeding => 84.,
            Column::Limits => 120.,
            Column::Folder => 170.,
            Column::Availability => 58.,
            Column::Day => 112.,
        }
    }

    /// The narrowest a column is drawn.
    pub fn min_width(self) -> f32 {
        match self {
            Column::Num => 18.,
            Column::Progress => 64.,
            Column::Status => 56.,
            _ => 36.,
        }
    }

    /// The header's text.
    pub fn label(self) -> &'static str {
        match self {
            Column::Num => "#",
            Column::Name => L("Name", "Название"),
            Column::Size => L("Size", "Размер"),
            Column::Progress => L("Progress", "Прогресс"),
            Column::Status => L("Status", "Статус"),
            Column::Seeds => L("Seeds", "Сиды"),
            Column::Peers => L("Peers", "Пиры"),
            Column::Down => L("Down", "Приём"),
            Column::Up => L("Up", "Отдача"),
            Column::Eta => L("ETA", "Осталось"),
            Column::Ratio => L("Ratio", "Рейт."),
            Column::Category => L("Category", "Категория"),
            Column::Tags => L("Tags", "Метки"),
            Column::Tracker => L("Tracker", "Трекер"),
            Column::TrackerStatus => L("Tracker status", "Статус трекера"),
            Column::Added => L("Added", "Добавлен"),
            Column::Finished => L("Completed", "Скачан"),
            Column::Left => L("Left", "Остаток"),
            Column::Downloaded => L("Received", "Принято"),
            Column::Uploaded => L("Sent", "Отдано"),
            Column::Seeding => L("Seeding for", "Раздаётся"),
            Column::Limits => L("Limits", "Пределы"),
            Column::Folder => L("Folder", "Папка"),
            Column::Availability => L("Avail.", "Доступн."),
            Column::Day => L("24 hours", "За сутки"),
        }
    }

    /// The column's name in menus and Settings.
    pub fn name(self) -> &'static str {
        match self {
            Column::Num => L("Number in the list (#)", "Номер в списке (#)"),
            Column::Eta => L("Time left", "Осталось времени"),
            Column::Ratio => L("Ratio", "Рейтинг"),
            Column::Availability => L("Availability", "Доступность"),
            Column::Down => L("Download speed", "Скорость приёма"),
            Column::Up => L("Upload speed", "Скорость отдачи"),
            Column::Added => L("Added on", "Когда добавлен"),
            Column::Finished => L("Completed on", "Когда скачан"),
            Column::Left => L("Left to download", "Осталось скачать"),
            Column::Seeding => L("Time seeding", "Время раздачи"),
            Column::Limits => L("Its own limits", "Свои пределы"),
            Column::TrackerStatus => L("Tracker status", "Состояние трекеров"),
            Column::Day => L("Sent in 24 hours, a chart", "Отдано за сутки, график"),
            c => c.label(),
        }
    }
}

/// A divider of the header resizes one column: those left of the name by their right edge,
/// those right of it by their left edge, so the edge under the pointer moves with it and the
/// name gives or takes the difference. `sign` is +1 when moving right widens the column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Divider {
    /// Where it is, from the table's left edge.
    pub x: f32,
    pub col: Column,
    pub sign: f32,
}

/// The width a column gets from a drag that began at `start` and moved `dx`; it keeps at least
/// its minimum and leaves the name at least `NAME_MIN` (`room`: what the name had above that).
pub fn resized(col: Column, start: f32, sign: f32, dx: f32, room: f32) -> f32 {
    let max = (start + room.max(0.)).clamp(col.min_width(), COL_MAX.max(start));
    (start + sign * dx).clamp(col.min_width(), max)
}

// ---- Classic: the sidebar, the pane, the bars --------------------------------------------------

/// The sections of Classic's sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    Status,
    /// The regular network and the VPN's; only while both are there (`AppModel::air_on`).
    Network,
    Categories,
    Tags,
    Trackers,
    /// The folders the torrents' files are in.
    Folders,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::Status,
        Section::Network,
        Section::Categories,
        Section::Tags,
        Section::Trackers,
        Section::Folders,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Section::Status => L("Status", "Статус"),
            Section::Network => L("Network", "Сеть"),
            Section::Categories => L("Categories", "Категории"),
            Section::Tags => L("Tags", "Метки"),
            Section::Trackers => L("Trackers", "Трекеры"),
            Section::Folders => L("Folders", "Папки"),
        }
    }
}

/// What the table's rows are gathered under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupBy {
    #[default]
    None,
    Status,
    Category,
    Tracker,
    Folder,
    Added,
}

impl GroupBy {
    pub const ALL: [GroupBy; 6] = [
        GroupBy::None,
        GroupBy::Status,
        GroupBy::Category,
        GroupBy::Tracker,
        GroupBy::Folder,
        GroupBy::Added,
    ];

    pub fn name(self) -> &'static str {
        match self {
            GroupBy::None => L("No groups", "Без групп"),
            GroupBy::Status => L("By status", "По статусу"),
            GroupBy::Category => L("By category", "По категории"),
            GroupBy::Tracker => L("By tracker", "По трекеру"),
            GroupBy::Folder => L("By folder", "По папке"),
            GroupBy::Added => L("By date added", "По дате добавления"),
        }
    }
}

/// What a double click on a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowOpen {
    #[default]
    Details,
    Toggle,
    Folder,
    /// The film or the music in the owner's player; the folder when there is nothing to play.
    Play,
}

impl RowOpen {
    pub const ALL: [RowOpen; 4] = [
        RowOpen::Details,
        RowOpen::Toggle,
        RowOpen::Folder,
        RowOpen::Play,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RowOpen::Details => L("Show the details", "Показать подробности"),
            RowOpen::Toggle => L("Start or pause", "Запустить или поставить на паузу"),
            RowOpen::Folder => L("Open the folder", "Открыть папку"),
            RowOpen::Play => L("Play in your player", "Смотреть в плеере"),
        }
    }
}

/// The buttons of the toolbar the user may take away or put there; «Добавить торрент», the
/// search box and the speed limits always stay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Link,
    Create,
    Search,
    Rss,
    Start,
    Pause,
    Remove,
    Recheck,
    Announce,
    Edit,
    QueueUp,
    QueueDown,
    Folder,
    Play,
    Quiet,
    Stats,
    Journal,
    Mini,
}

impl Tool {
    /// The buttons in the toolbar's order, in the groups its rules part.
    pub const GROUPS: [&'static [Tool]; 5] = [
        &[Tool::Link, Tool::Create, Tool::Search, Tool::Rss],
        &[Tool::Start, Tool::Pause, Tool::Remove],
        &[Tool::Recheck, Tool::Announce, Tool::Edit],
        &[Tool::QueueUp, Tool::QueueDown, Tool::Folder, Tool::Play],
        &[Tool::Quiet, Tool::Stats, Tool::Journal, Tool::Mini],
    ];

    /// The buttons that wait in the toolbar's menu until the user puts them there.
    pub const EXTRA: [Tool; 8] = [
        Tool::Create,
        Tool::Recheck,
        Tool::Announce,
        Tool::Edit,
        Tool::Play,
        Tool::Stats,
        Tool::Journal,
        Tool::Mini,
    ];
}

/// Where Classic's details pane sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaneDock {
    #[default]
    Bottom,
    Right,
    Hidden,
}

/// The parts of Classic's status bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusItem {
    /// What is picked in the table, or what it shows: how many and how big.
    Picked,
    Connection,
    Dht,
    Down,
    Up,
    Totals,
    Vpn,
    Free,
}

impl StatusItem {
    pub const ALL: [StatusItem; 8] = [
        StatusItem::Picked,
        StatusItem::Connection,
        StatusItem::Dht,
        StatusItem::Down,
        StatusItem::Up,
        StatusItem::Totals,
        StatusItem::Vpn,
        StatusItem::Free,
    ];

    pub fn name(self) -> &'static str {
        match self {
            StatusItem::Picked => L("The picked torrents", "Выбранные раздачи"),
            StatusItem::Connection => L("Connection and port", "Подключение и порт"),
            StatusItem::Dht => L("DHT nodes", "Узлы DHT"),
            StatusItem::Down => L("Download speed", "Скорость приёма"),
            StatusItem::Up => L("Upload speed", "Скорость отдачи"),
            StatusItem::Totals => L("Session totals", "Итоги сессии"),
            StatusItem::Vpn => L("Adapter address", "Адрес адаптера"),
            StatusItem::Free => L("Free space", "Свободное место"),
        }
    }
}

pub const SIDE_W: f32 = 214.;
pub const SIDE_MIN: f32 = 168.;
pub const SIDE_MAX: f32 = 360.;
pub const PANE_H: f32 = 270.;
pub const PANE_MIN: f32 = 140.;
pub const PANE_W: f32 = 480.;
pub const PANE_W_MIN: f32 = 400.;
pub const PANE_W_MAX: f32 = 760.;

/// «Классика».
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct ClassicLayout {
    /// Every column once, in the table's order.
    pub columns: Vec<Column>,
    /// Columns the user hid (never the name).
    pub hidden: Vec<Column>,
    /// Widths set by hand; the others keep their default.
    pub widths: BTreeMap<Column, f32>,
    /// Columns that do not fit stay, and the table scrolls sideways; off, the minor ones step
    /// aside.
    pub wide: bool,
    /// The order of the rows: the column, turned round or not; then the one that settles ties.
    pub sort: (Column, bool),
    pub then: Option<(Column, bool)>,
    pub group: GroupBy,
    /// Every other row is shaded.
    pub stripes: bool,
    /// A name takes the colour of its torrent's state.
    pub tint: bool,
    /// A double click on a row: of a torrent still downloading, of a finished one.
    pub open_active: RowOpen,
    pub open_done: RowOpen,
    /// The toolbar's buttons that are not there.
    pub hidden_tools: Vec<Tool>,
    /// The live speed with its graph at the foot of the sidebar.
    pub speed_card: bool,
    /// The sidebar leaves out filters nothing passes.
    pub hide_empty: bool,
    pub side: bool,
    pub side_w: f32,
    /// Every section once, in the sidebar's order.
    pub sections: Vec<Section>,
    pub hidden_sections: Vec<Section>,
    pub folded_sections: Vec<Section>,
    pub pane: PaneDock,
    pub pane_h: f32,
    pub pane_w: f32,
    pub pane_tab: PaneTab,
    /// The toolbar's buttons say what they do.
    pub labels: bool,
    /// The menu bar shows; when not, Alt shows it.
    pub menu_bar: bool,
    pub status_hidden: Vec<StatusItem>,
}

impl Default for ClassicLayout {
    fn default() -> Self {
        Self {
            columns: Column::ALL.to_vec(),
            hidden: Column::EXTRA.to_vec(),
            widths: BTreeMap::new(),
            wide: false,
            sort: (Column::Num, false),
            then: None,
            group: GroupBy::None,
            stripes: false,
            tint: false,
            open_active: RowOpen::Details,
            open_done: RowOpen::Details,
            hidden_tools: Tool::EXTRA.to_vec(),
            speed_card: true,
            hide_empty: true,
            side: true,
            side_w: SIDE_W,
            sections: Section::ALL.to_vec(),
            hidden_sections: Vec::new(),
            folded_sections: Vec::new(),
            pane: PaneDock::Bottom,
            pane_h: PANE_H,
            pane_w: PANE_W,
            pane_tab: PaneTab::General,
            labels: true,
            menu_bar: true,
            status_hidden: Vec::new(),
        }
    }
}

impl From<Value> for ClassicLayout {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut l = Self::default();
        pick_list(&m, "columns", &mut l.columns);
        pick_list(&m, "hidden", &mut l.hidden);
        hide_new(&m, &Column::EXTRA, &mut l.hidden);
        pick(&m, "wide", &mut l.wide);
        pick(&m, "sort", &mut l.sort);
        pick(&m, "then", &mut l.then);
        pick(&m, "group", &mut l.group);
        pick(&m, "stripes", &mut l.stripes);
        pick(&m, "tint", &mut l.tint);
        pick(&m, "open_active", &mut l.open_active);
        pick(&m, "open_done", &mut l.open_done);
        pick_list(&m, "hidden_tools", &mut l.hidden_tools);
        pick(&m, "speed_card", &mut l.speed_card);
        pick(&m, "hide_empty", &mut l.hide_empty);
        l.widths = pick_widths(&m);
        pick(&m, "side", &mut l.side);
        pick_f32(&m, "side_w", &mut l.side_w);
        pick_list(&m, "sections", &mut l.sections);
        pick_list(&m, "hidden_sections", &mut l.hidden_sections);
        pick_list(&m, "folded_sections", &mut l.folded_sections);
        pick(&m, "pane", &mut l.pane);
        pick_f32(&m, "pane_h", &mut l.pane_h);
        pick_f32(&m, "pane_w", &mut l.pane_w);
        pick(&m, "pane_tab", &mut l.pane_tab);
        pick(&m, "labels", &mut l.labels);
        pick(&m, "menu_bar", &mut l.menu_bar);
        pick_list(&m, "status_hidden", &mut l.status_hidden);
        l.normalized()
    }
}

impl ClassicLayout {
    /// Every list complete and without repeats, every size in its range.
    pub fn normalized(mut self) -> Self {
        complete(&mut self.columns, &Column::ALL);
        dedup(&mut self.hidden);
        self.hidden.retain(|c| *c != Column::Name);
        self.widths.remove(&Column::Name);
        for (c, w) in self.widths.iter_mut() {
            *w = w.clamp(c.min_width(), COL_MAX);
        }
        self.side_w = self.side_w.clamp(SIDE_MIN, SIDE_MAX);
        complete(&mut self.sections, &Section::ALL);
        dedup(&mut self.hidden_sections);
        dedup(&mut self.folded_sections);
        dedup(&mut self.hidden_tools);
        self.pane_h = self.pane_h.max(PANE_MIN);
        self.pane_w = self.pane_w.clamp(PANE_W_MIN, PANE_W_MAX);
        dedup(&mut self.status_hidden);
        self
    }

    pub fn width_of(&self, c: Column) -> f32 {
        self.widths
            .get(&c)
            .copied()
            .unwrap_or_else(|| c.default_width())
    }

    /// The columns the user keeps, in order.
    pub fn shown(&self) -> Vec<Column> {
        self.columns
            .iter()
            .copied()
            .filter(|c| *c == Column::Name || !self.hidden.contains(c))
            .collect()
    }

    /// How wide the table wants to be when every shown column stays (`wide`): no less than
    /// `width`.
    pub fn wide_width(&self, width: f32) -> f32 {
        let cols = self.shown();
        let others: f32 = cols
            .iter()
            .filter(|c| **c != Column::Name)
            .map(|c| self.width_of(*c))
            .sum();
        let gaps = COL_GAP * cols.len().saturating_sub(1) as f32 + 2. * COL_PAD;
        (others + gaps + NAME_WIDE).max(width)
    }

    /// The columns that fit in a table `width` wide, with their widths (the name's is what is
    /// left). A narrow window lets the minor ones go first, then others from the right.
    pub fn fit(&self, width: f32) -> Vec<(Column, f32)> {
        let mut cols = self.shown();
        let fixed = |cols: &[Column]| {
            cols.iter()
                .filter(|c| **c != Column::Name)
                .map(|c| self.width_of(*c))
                .sum::<f32>()
                + COL_GAP * cols.len().saturating_sub(1) as f32
                + 2. * COL_PAD
        };
        let fits = |cols: &[Column]| width - fixed(cols) >= NAME_MIN;
        for c in Column::DROP {
            if fits(&cols) {
                break;
            }
            cols.retain(|x| *x != c);
        }
        while !fits(&cols) {
            match cols.iter().rposition(|c| *c != Column::Name) {
                Some(i) => {
                    cols.remove(i);
                }
                None => break,
            }
        }
        let name = (width - fixed(&cols)).max(0.);
        cols.into_iter()
            .map(|c| {
                let w = if c == Column::Name {
                    name
                } else {
                    self.width_of(c)
                };
                (c, w)
            })
            .collect()
    }

    /// The dividers between the columns `fit` gave.
    pub fn dividers(cols: &[(Column, f32)]) -> Vec<Divider> {
        let name = cols.iter().position(|(c, _)| *c == Column::Name);
        let mut x = COL_PAD;
        let mut out = Vec::new();
        for (i, (_, w)) in cols.iter().enumerate() {
            x += w;
            if i + 1 == cols.len() {
                break;
            }
            let (col, sign) = match name {
                Some(n) if i >= n => (cols[i + 1].0, -1.),
                _ => (cols[i].0, 1.),
            };
            out.push(Divider {
                x: x + COL_GAP / 2.,
                col,
                sign,
            });
            x += COL_GAP;
        }
        out
    }

    pub fn set_width(&mut self, c: Column, w: f32) {
        if c != Column::Name && w.is_finite() {
            self.widths.insert(c, w.clamp(c.min_width(), COL_MAX));
        }
    }

    pub fn move_column(&mut self, c: Column, target: Option<Column>, after: bool) {
        move_in(&mut self.columns, c, target, after);
    }

    pub fn toggle_column(&mut self, c: Column) {
        if c != Column::Name {
            toggle(&mut self.hidden, c);
        }
    }

    pub fn reset_columns(&mut self) {
        let d = Self::default();
        self.columns = d.columns;
        self.hidden = d.hidden;
        self.widths = d.widths;
        self.wide = d.wide;
    }

    /// Whether the toolbar has the button.
    pub fn has_tool(&self, t: Tool) -> bool {
        !self.hidden_tools.contains(&t)
    }

    pub fn toggle_tool(&mut self, t: Tool) {
        toggle(&mut self.hidden_tools, t);
    }

    /// The sections that show, in order.
    pub fn shown_sections(&self) -> Vec<Section> {
        self.sections
            .iter()
            .copied()
            .filter(|s| !self.hidden_sections.contains(s))
            .collect()
    }

    pub fn move_section(&mut self, s: Section, target: Option<Section>, after: bool) {
        move_in(&mut self.sections, s, target, after);
    }

    /// One step up or down among all sections.
    pub fn step_section(&mut self, s: Section, up: bool) {
        let Some(i) = self.sections.iter().position(|x| *x == s) else {
            return;
        };
        let j = if up {
            i.checked_sub(1)
        } else {
            (i + 1 < self.sections.len()).then_some(i + 1)
        };
        if let Some(j) = j {
            self.sections.swap(i, j);
        }
    }

    pub fn toggle_fold(&mut self, s: Section) {
        toggle(&mut self.folded_sections, s);
    }

    pub fn folded(&self, s: Section) -> bool {
        self.folded_sections.contains(&s)
    }

    pub fn toggle_section(&mut self, s: Section) {
        toggle(&mut self.hidden_sections, s);
    }

    pub fn shows(&self, item: StatusItem) -> bool {
        !self.status_hidden.contains(&item)
    }

    pub fn toggle_status(&mut self, item: StatusItem) {
        toggle(&mut self.status_hidden, item);
    }

    /// The highest the bottom pane may be in a main column of `main_h`: the table keeps a
    /// header and three rows.
    pub fn pane_max(main_h: f32, head_h: f32, row_h: f32) -> f32 {
        (main_h - head_h - 3. * row_h).max(PANE_MIN)
    }

    /// The widest the right pane may be beside a table that keeps `table_min`.
    pub fn pane_w_max(main_w: f32, table_min: f32) -> f32 {
        (main_w - table_min).clamp(PANE_W_MIN, PANE_W_MAX)
    }
}

// ---- Tablo ------------------------------------------------------------------------------------

/// The tiles of Tablo's row. Upload and Queue belong to Intake, Adapter and Copies to Air.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tile {
    /// The speed and its half-hour chart.
    Speed,
    Upload,
    Queue,
    Adapter,
    Copies,
    Today,
}

impl Tile {
    pub const ALL: [Tile; 6] = [
        Tile::Speed,
        Tile::Upload,
        Tile::Queue,
        Tile::Adapter,
        Tile::Copies,
        Tile::Today,
    ];

    /// Whether the tile is in this tab's row.
    pub fn of(self, k: Kind) -> bool {
        match self {
            Tile::Speed | Tile::Today => true,
            Tile::Upload | Tile::Queue => k == Kind::Intake,
            Tile::Adapter | Tile::Copies => k == Kind::Air,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tile::Speed => L("Speed and chart", "Скорость и график"),
            Tile::Upload => L("Upload", "Отдача"),
            Tile::Queue => L("Queue", "Очередь"),
            Tile::Adapter => L("Adapter", "Адаптер"),
            Tile::Copies => L("Copies", "Копии"),
            Tile::Today => L("Today", "Сегодня"),
        }
    }
}

/// Where Tablo's inspector stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InspectorDock {
    #[default]
    Right,
    Left,
    Hidden,
}

/// The right column's width when left as it was: since round 8 it holds the selected
/// torrent's details (the panel), whose six tabs want about this much.
pub const INSPECTOR_W: f32 = 384.;
/// The width it takes in a window under 1120 px when left as it was.
pub const INSPECTOR_NARROW: f32 = 300.;
pub const INSPECTOR_MIN: f32 = 240.;
pub const INSPECTOR_MAX: f32 = 520.;
/// The window keeps at least this much for the list beside the inspector (with the paddings):
/// below it the list's header no longer fits on its lines.
pub const LIST_MIN: f32 = 690.;

/// The columns of Tablo's table («Таблица»): which show, in what order and how wide, and what
/// its rows are gathered under. The name is always there and always first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct ListTable {
    /// Every column of `ListTable::ALL` once, in the table's order.
    pub columns: Vec<Column>,
    pub hidden: Vec<Column>,
    /// Widths set by hand; the others are as wide as what they show.
    pub widths: BTreeMap<Column, f32>,
    /// By state only while the list is in the order «по состоянию» (`ListTable::groups_by`).
    pub group: GroupBy,
    /// The line of sums under the rows.
    pub totals: bool,
}

impl Default for ListTable {
    fn default() -> Self {
        Self {
            columns: Self::ALL.to_vec(),
            hidden: Self::EXTRA.to_vec(),
            widths: BTreeMap::new(),
            group: GroupBy::Status,
            totals: true,
        }
    }
}

impl From<Value> for ListTable {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut l = Self::default();
        pick_list(&m, "columns", &mut l.columns);
        pick_list(&m, "hidden", &mut l.hidden);
        hide_new(&m, &Self::EXTRA, &mut l.hidden);
        pick(&m, "group", &mut l.group);
        pick(&m, "totals", &mut l.totals);
        l.widths = pick_widths(&m);
        l.normalized()
    }
}

impl ListTable {
    /// Every column it can show, in the order out of the box (Classic's «#» is not one: the rows
    /// have no number here).
    pub const ALL: [Column; 24] = [
        Column::Name,
        Column::Category,
        Column::Status,
        Column::Progress,
        Column::Down,
        Column::Up,
        Column::Day,
        Column::Peers,
        Column::Size,
        Column::Uploaded,
        Column::Tracker,
        Column::TrackerStatus,
        Column::Added,
        Column::Tags,
        Column::Eta,
        Column::Left,
        Column::Downloaded,
        Column::Ratio,
        Column::Seeds,
        Column::Availability,
        Column::Limits,
        Column::Seeding,
        Column::Finished,
        Column::Folder,
    ];

    /// Those that wait in the menu of the heading until the user shows them.
    pub const EXTRA: [Column; 12] = [
        Column::Tags,
        Column::Eta,
        Column::Left,
        Column::Downloaded,
        Column::Ratio,
        Column::Seeds,
        Column::Availability,
        Column::Limits,
        Column::Seeding,
        Column::Finished,
        Column::Folder,
        Column::TrackerStatus,
    ];

    /// What a narrowing table lets go of, first to go first: what the wide window only adds,
    /// then what the user asked for himself, then the size and the peers. The state, the
    /// progress and the speeds stay to the last.
    pub const DROP: [Column; 19] = [
        Column::Tracker,
        Column::Category,
        Column::Added,
        Column::Uploaded,
        Column::Day,
        Column::Folder,
        Column::Finished,
        Column::Seeding,
        Column::Limits,
        Column::Availability,
        Column::Seeds,
        Column::Ratio,
        Column::Downloaded,
        Column::Left,
        Column::Tags,
        Column::Eta,
        Column::Peers,
        Column::Size,
        // Only shown by hand, to find the torrents no tracker answers: the last to go.
        Column::TrackerStatus,
    ];

    pub fn normalized(mut self) -> Self {
        complete(&mut self.columns, &Self::ALL);
        let first = self.columns[0];
        move_in(&mut self.columns, Column::Name, Some(first), false);
        dedup(&mut self.hidden);
        self.hidden.retain(|c| *c != Column::Name);
        self.widths.retain(|c, _| *c != Column::Name && Self::ALL.contains(c));
        for (c, w) in self.widths.iter_mut() {
            *w = w.clamp(c.min_width(), COL_MAX);
        }
        self
    }

    /// The columns the user keeps, after the name.
    pub fn shown(&self) -> Vec<Column> {
        self.columns
            .iter()
            .copied()
            .filter(|c| *c != Column::Name && !self.hidden.contains(c))
            .collect()
    }

    pub fn toggle_column(&mut self, c: Column) {
        if c != Column::Name {
            toggle(&mut self.hidden, c);
        }
    }

    /// `c` before or after `target`; dropped on the name it comes right after it.
    pub fn move_column(&mut self, c: Column, target: Column, after: bool) {
        if c != Column::Name {
            move_in(&mut self.columns, c, Some(target), after || target == Column::Name);
        }
    }

    pub fn set_width(&mut self, c: Column, w: f32) {
        if c != Column::Name && w.is_finite() {
            self.widths.insert(c, w.clamp(c.min_width(), COL_MAX));
        }
    }

    pub fn reset_columns(&mut self) {
        let d = Self::default();
        self.columns = d.columns;
        self.hidden = d.hidden;
        self.widths = d.widths;
    }

    /// What the rows are gathered under in this order. The states' headings go with the order
    /// «по состоянию» alone: in any other they would tear apart the very row the user asked for.
    pub fn groups_by(&self, order: Order) -> GroupBy {
        if self.group == GroupBy::Status && order.by != crate::model::SortKey::State {
            GroupBy::None
        } else {
            self.group
        }
    }
}

/// How Tablo's lists are ordered: the merged one and each network's own.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Orders {
    pub all: Order,
    pub air: Order,
    pub intake: Order,
}

impl From<Value> for Orders {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut o = Self::default();
        pick(&m, "all", &mut o.all);
        pick(&m, "air", &mut o.air);
        pick(&m, "intake", &mut o.intake);
        o
    }
}

impl Orders {
    /// The order of the list of `scope` (none: the merged one).
    pub fn of(&mut self, scope: Option<Kind>) -> &mut Order {
        match scope {
            None => &mut self.all,
            Some(Kind::Air) => &mut self.air,
            Some(Kind::Intake) => &mut self.intake,
        }
    }
}

/// «Табло».
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct TabloLayout {
    /// «Строки» or «Таблица», as last chosen.
    pub view: ViewMode,
    pub orders: Orders,
    pub table: ListTable,
    /// The row of tiles shows.
    pub hero: bool,
    /// The tiles are folded to one line (Ctrl+H).
    pub compact: bool,
    /// Every tile once, in the row's order.
    pub tiles: Vec<Tile>,
    pub hidden_tiles: Vec<Tile>,
    pub inspector: InspectorDock,
    /// Set by hand; `None` keeps the width that follows the window.
    pub inspector_w: Option<f32>,
}

impl Default for TabloLayout {
    fn default() -> Self {
        Self {
            view: ViewMode::Rows,
            orders: Orders::default(),
            table: ListTable::default(),
            hero: true,
            compact: false,
            tiles: Tile::ALL.to_vec(),
            hidden_tiles: Vec::new(),
            inspector: InspectorDock::Right,
            inspector_w: None,
        }
    }
}

impl From<Value> for TabloLayout {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut l = Self::default();
        pick(&m, "view", &mut l.view);
        pick(&m, "orders", &mut l.orders);
        pick(&m, "table", &mut l.table);
        pick(&m, "hero", &mut l.hero);
        pick(&m, "compact", &mut l.compact);
        pick_list(&m, "tiles", &mut l.tiles);
        pick_list(&m, "hidden_tiles", &mut l.hidden_tiles);
        pick(&m, "inspector", &mut l.inspector);
        if let Some(x) = m
            .get("inspector_w")
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite())
        {
            l.inspector_w = Some(x as f32);
        }
        l.normalized()
    }
}

impl TabloLayout {
    pub fn normalized(mut self) -> Self {
        complete(&mut self.tiles, &Tile::ALL);
        dedup(&mut self.hidden_tiles);
        self.inspector_w = self
            .inspector_w
            .map(|w| w.clamp(INSPECTOR_MIN, INSPECTOR_MAX));
        self
    }

    /// The tiles of a tab's row that show, in order.
    pub fn tiles_of(&self, k: Kind) -> Vec<Tile> {
        self.tiles
            .iter()
            .copied()
            .filter(|t| t.of(k) && !self.hidden_tiles.contains(t))
            .collect()
    }

    pub fn move_tile(&mut self, t: Tile, target: Option<Tile>, after: bool) {
        move_in(&mut self.tiles, t, target, after);
    }

    pub fn toggle_tile(&mut self, t: Tile) {
        toggle(&mut self.hidden_tiles, t);
    }

    /// The inspector's width in a window `window_w` wide beside a list that keeps `list_min`.
    pub fn inspector_width(&self, window_w: f32, list_min: f32) -> f32 {
        let auto = if window_w < 1120. {
            INSPECTOR_NARROW
        } else {
            INSPECTOR_W
        };
        let want = self.inspector_w.unwrap_or(auto);
        let room = (window_w - list_min).max(INSPECTOR_MIN);
        want.min(room).clamp(INSPECTOR_MIN, INSPECTOR_MAX)
    }
}

// ---- a torrent's files --------------------------------------------------------------------------

/// What the file list of a torrent's details is ordered by (issue #8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKey {
    #[default]
    Name,
    Size,
    Progress,
    Priority,
    Left,
}

impl FileKey {
    /// In the order of Classic's header.
    pub const ALL: [FileKey; 5] = [
        FileKey::Name,
        FileKey::Progress,
        FileKey::Priority,
        FileKey::Size,
        FileKey::Left,
    ];

    /// Numbers start from the most, as the torrent list's do; names from A.
    pub fn first_desc(self) -> bool {
        self != FileKey::Name
    }

    pub fn label(self) -> &'static str {
        match self {
            FileKey::Name => L("Name", "Имя"),
            FileKey::Size => L("Size", "Размер"),
            FileKey::Progress => L("Done", "Готово"),
            FileKey::Priority => L("Priority", "Приоритет"),
            FileKey::Left => L("Left", "Осталось"),
        }
    }

    /// Whether the files of a torrent that is seeded as it is (Air: every file whole, none
    /// with a priority) differ by it.
    pub fn for_air(self) -> bool {
        matches!(self, FileKey::Name | FileKey::Size | FileKey::Progress)
    }
}

/// The order of the file lists, one for every torrent: by what, and whether turned round. The
/// default, the names from A, is the order they always had.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct FileOrder {
    pub by: FileKey,
    pub turned: bool,
}

impl From<Value> for FileOrder {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut o = Self::default();
        pick(&m, "by", &mut o.by);
        pick(&m, "turned", &mut o.turned);
        o
    }
}

impl FileOrder {
    /// The most (or the names from Z) first.
    pub fn descending(self) -> bool {
        self.by.first_desc() != self.turned
    }

    /// `by` chosen: another key starts its own way round, the same one turns round.
    pub fn pick(self, by: FileKey) -> Self {
        Self {
            by,
            turned: self.by == by && !self.turned,
        }
    }

    /// The order a torrent's files are put in: one seeded as it is goes by name where the key
    /// means nothing for it.
    pub fn of(self, air: bool) -> Self {
        if air && !self.by.for_air() {
            Self::default()
        } else {
            self
        }
    }
}

// ---- windows taken out of the main one ----------------------------------------------------------

/// A panel that opens in its own window: whether it was open and where.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Detached {
    pub open: bool,
    /// Logical pixels: x, y, width, height.
    pub bounds: Option<[f32; 4]>,
    /// The id of the display it is on (`PlatformDisplay::uuid`); none in older files.
    pub display: Option<String>,
}

impl From<Value> for Detached {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut d = Self::default();
        pick(&m, "open", &mut d.open);
        d.bounds = m
            .get("bounds")
            .and_then(|b| <[f32; 4]>::deserialize(b).ok())
            .filter(|b| b.iter().all(|x| x.is_finite()) && b[2] >= 200. && b[3] >= 150.);
        pick(&m, "display", &mut d.display);
        d
    }
}

/// The panels that can live in a window of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Stats,
    Details,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Windows {
    pub stats: Detached,
    pub details: Detached,
}

impl From<Value> for Windows {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut w = Self::default();
        pick(&m, "stats", &mut w.stats);
        pick(&m, "details", &mut w.details);
        w
    }
}

impl Windows {
    pub fn get(&self, p: Panel) -> &Detached {
        match p {
            Panel::Stats => &self.stats,
            Panel::Details => &self.details,
        }
    }

    pub fn get_mut(&mut self, p: Panel) -> &mut Detached {
        match p {
            Panel::Stats => &mut self.stats,
            Panel::Details => &mut self.details,
        }
    }
}

// ---- all of it --------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Layout {
    pub classic: ClassicLayout,
    pub tablo: TabloLayout,
    pub windows: Windows,
    /// The title bar's tabs: order, names, merged, Statistics hidden (`tabs.rs`).
    pub tabs: crate::tabs::Tabs,
    /// The order of a torrent's file list, in both looks.
    pub files: FileOrder,
}

impl From<Value> for Layout {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut l = Self::default();
        pick(&m, "classic", &mut l.classic);
        pick(&m, "tablo", &mut l.tablo);
        pick(&m, "windows", &mut l.windows);
        pick(&m, "tabs", &mut l.tabs);
        pick(&m, "files", &mut l.files);
        l
    }
}

/// `--layout`: `default`, or a file with a layout object (or a whole window.json, whose
/// "layout" is taken). A file that cannot be read says so and gives the default.
pub fn from_arg(arg: &str) -> Layout {
    if arg == "default" {
        return Layout::default();
    }
    match std::fs::read_to_string(arg) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(mut m)) if m.contains_key("layout") => {
                Layout::from(m.remove("layout").unwrap_or_default())
            }
            Ok(v) => Layout::from(v),
            Err(e) => {
                eprintln!("{arg} is not JSON ({e}); the default layout is used");
                Layout::default()
            }
        },
        Err(e) => {
            eprintln!("Could not read {arg} ({e}); the default layout is used");
            Layout::default()
        }
    }
}

impl Layout {
    /// The arrangement without the windows' places: «Сбросить раскладку» keeps those.
    pub fn reset(&self) -> Layout {
        Layout {
            windows: self.windows.clone(),
            ..Layout::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> Layout {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn junk_reads_as_the_default() {
        let l: Layout = serde_json::from_str(r#"{"no_such_key": 1}"#).unwrap();
        assert_eq!(l, Layout::default());
        assert_eq!(read("[1, 2]"), Layout::default());
        assert_eq!(read(r#"{"classic": "wide"}"#), Layout::default());
    }

    #[test]
    fn reads_what_it_writes() {
        let mut l = Layout::default();
        l.classic
            .move_column(Column::Ratio, Some(Column::Name), false);
        l.classic.toggle_column(Column::Peers);
        l.classic.set_width(Column::Size, 90.);
        l.classic.pane = PaneDock::Right;
        l.classic.pane_tab = PaneTab::Peers;
        l.classic.toggle_fold(Section::Trackers);
        l.classic.labels = false;
        l.tablo.inspector = InspectorDock::Left;
        l.tablo.compact = true;
        l.tablo.inspector_w = Some(360.);
        l.tablo.toggle_tile(Tile::Today);
        l.windows.stats = Detached {
            open: true,
            bounds: Some([100., 80., 900., 640.]),
            display: Some("a-b".into()),
        };
        l.files = FileOrder {
            by: FileKey::Left,
            turned: true,
        };
        let text = serde_json::to_string(&l).unwrap();
        assert_eq!(read(&text), l);
        assert!(text.contains(r#""pane":"right""#), "{text}");
        assert!(text.contains(r#""pane_tab":"peers""#), "{text}");
        assert!(text.contains(r#""files":{"by":"left","turned":true}"#), "{text}");
    }

    /// Issue #8: the files' order is kept like the lists' ones; a file from before it, or with
    /// a key it does not know, has the names from A, the order the files always had.
    #[test]
    fn the_files_order_is_read_leniently() {
        assert_eq!(read(r#"{"tablo": {}}"#).files, FileOrder::default());
        assert_eq!(FileOrder::default().by, FileKey::Name);
        assert!(!FileOrder::default().descending());
        let l = read(r#"{"files": {"by": "colour", "turned": true}}"#);
        assert_eq!(l.files, FileOrder { by: FileKey::Name, turned: true });
        assert_eq!(read(r#"{"files": "size"}"#).files, FileOrder::default());
        let l = read(r#"{"files": {"by": "priority", "turned": "yes"}}"#);
        assert_eq!(l.files, FileOrder { by: FileKey::Priority, turned: false });
        // A number starts from the most; picked again it turns round, another key starts anew.
        let size = FileOrder::default().pick(FileKey::Size);
        assert!(size.descending() && !size.turned);
        assert!(!size.pick(FileKey::Size).descending());
        assert!(!size.pick(FileKey::Size).pick(FileKey::Left).turned);
        // Air's files have no priority and nothing left: they go by name.
        let prio = FileOrder { by: FileKey::Priority, turned: true };
        assert_eq!(prio.of(true), FileOrder::default());
        assert_eq!(prio.of(false), prio);
        assert_eq!(size.of(true), size);
    }

    #[test]
    fn one_bad_value_costs_only_itself() {
        let l = read(
            r#"{"classic": {"pane": "floating", "pane_h": "tall", "side_w": 250,
                "columns": ["ratio", "nonsense", "name", "ratio"],
                "widths": {"size": 80, "bogus": 9, "up": "x"}},
               "tablo": {"inspector": "left", "tiles": 5}}"#,
        );
        let c = &l.classic;
        assert_eq!(c.pane, PaneDock::Bottom);
        assert_eq!(c.pane_h, PANE_H);
        assert_eq!(c.side_w, 250.);
        // Unknown names drop, repeats drop, the missing come back where they belong: the number
        // first, the size after the name, and so on.
        assert_eq!(
            c.shown()[..5],
            [Column::Num, Column::Ratio, Column::Name, Column::Category, Column::Size],
            "{:?}",
            c.columns
        );
        assert_eq!(c.columns.len(), Column::ALL.len());
        // The columns the file did not know yet wait in the menu.
        assert_eq!(c.hidden, Column::EXTRA);
        assert_eq!(c.widths.len(), 1);
        assert_eq!(c.width_of(Column::Size), 80.);
        assert_eq!(l.tablo.inspector, InspectorDock::Left);
        assert_eq!(l.tablo.tiles, Tile::ALL.to_vec());
    }

    #[test]
    fn sizes_are_clamped() {
        let l = read(
            r#"{"classic": {"side_w": 5, "pane_w": 4000, "pane_h": 10,
                "widths": {"num": 1, "size": 9999}}, "tablo": {"inspector_w": 12}}"#,
        );
        assert_eq!(l.classic.side_w, SIDE_MIN);
        assert_eq!(l.classic.pane_w, PANE_W_MAX);
        assert_eq!(l.classic.pane_h, PANE_MIN);
        assert_eq!(l.classic.width_of(Column::Num), Column::Num.min_width());
        assert_eq!(l.classic.width_of(Column::Size), COL_MAX);
        assert_eq!(l.tablo.inspector_w, Some(INSPECTOR_MIN));
        let mut c = ClassicLayout::default();
        c.set_width(Column::Name, 300.);
        c.set_width(Column::Eta, f32::NAN);
        assert!(c.widths.is_empty());
    }

    #[test]
    fn the_name_cannot_be_hidden() {
        let mut c = ClassicLayout::default();
        c.toggle_column(Column::Name);
        c.toggle_column(Column::Seeds);
        assert!(c.shown().contains(&Column::Name));
        assert!(!c.shown().contains(&Column::Seeds));
        c.toggle_column(Column::Seeds);
        assert_eq!(c.hidden, Column::EXTRA);
        // A file from before the new columns: the extra ones wait, Category shows.
        let l = read(r#"{"classic": {"hidden": ["name", "eta", "eta"]}}"#);
        assert_eq!(l.classic.hidden[0], Column::Eta);
        assert_eq!(l.classic.hidden.len(), 1 + Column::EXTRA.len());
        assert!(l.classic.shown().contains(&Column::Category));
        // Once the user shows it, the saved layout keeps it shown.
        let mut c = ClassicLayout::default();
        c.toggle_column(Column::Availability);
        let saved = serde_json::to_value(&c).unwrap();
        let back = ClassicLayout::from(saved);
        assert!(back.shown().contains(&Column::Availability));
    }

    #[test]
    fn columns_move_before_or_after_another() {
        let mut c = ClassicLayout::default();
        c.move_column(Column::Ratio, Some(Column::Num), false);
        assert_eq!(c.columns[..2], [Column::Ratio, Column::Num]);
        c.move_column(Column::Ratio, Some(Column::Size), true);
        assert_eq!(
            c.columns[..4],
            [Column::Num, Column::Name, Column::Category, Column::Size]
        );
        assert_eq!(c.columns[4], Column::Ratio);
        // Onto itself: nothing moves.
        let before = c.columns.clone();
        c.move_column(Column::Size, Some(Column::Size), true);
        assert_eq!(c.columns, before);
        c.move_column(Column::Num, None, false);
        assert_eq!(c.columns.last(), Some(&Column::Num));
        c.reset_columns();
        assert_eq!(c, ClassicLayout::default());
    }

    #[test]
    fn narrow_tables_let_the_minor_columns_go() {
        let c = ClassicLayout::default();
        let names = |v: Vec<(Column, f32)>| v.into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(c.fit(1200. - 215.).len(), 11);
        // A 1200 px window's client area is a little narrower than 1200; the category needs a
        // wider one.
        assert_eq!(c.fit(1184. - 215.).len(), 11);
        assert!(names(c.fit(1440. - 215.)).contains(&Column::Category));
        assert!(!names(c.fit(1200. - 215.)).contains(&Column::Category));
        assert!(c.wide_width(600.) > 1000. && c.wide_width(4000.) == 4000.);
        let at_min = names(c.fit(960. - 215.));
        assert!(at_min.contains(&Column::Name) && at_min.contains(&Column::Progress));
        for gone in [Column::Ratio, Column::Peers, Column::Seeds, Column::Eta] {
            assert!(!at_min.contains(&gone), "{gone:?} should go at 960 px");
        }
        assert!(at_min.contains(&Column::Down) && at_min.contains(&Column::Up));
    }

    #[test]
    fn the_auto_hiding_works_on_the_users_choice() {
        let mut c = ClassicLayout::default();
        // Hidden by hand: the space goes to the name, so Ratio comes back at 1000.
        assert!(!c.fit(1000. - 215.).iter().any(|x| x.0 == Column::Ratio));
        c.toggle_column(Column::Seeds);
        c.toggle_column(Column::Peers);
        c.toggle_column(Column::Eta);
        let cols = c.fit(1000. - 215.);
        assert!(cols.iter().any(|x| x.0 == Column::Ratio));
        assert!(!cols.iter().any(|x| x.0 == Column::Seeds));
        // Very wide columns of the user's: past the minor ones, the rightmost go.
        let mut c = ClassicLayout::default();
        c.set_width(Column::Progress, 400.);
        c.set_width(Column::Status, 400.);
        let cols = c.fit(745.);
        let name = cols.iter().find(|x| x.0 == Column::Name).unwrap().1;
        assert!(name >= NAME_MIN, "{cols:?}");
        assert!(cols.iter().any(|x| x.0 == Column::Progress), "{cols:?}");
        // The order is the user's.
        c.move_column(Column::Up, Some(Column::Num), false);
        assert_eq!(c.fit(1200.)[0].0, Column::Up);
        // The name takes the rest.
        let cols = ClassicLayout::default().fit(1000.);
        let sum: f32 = cols.iter().map(|x| x.1).sum::<f32>()
            + COL_GAP * (cols.len() - 1) as f32
            + 2. * COL_PAD;
        assert!((sum - 1000.).abs() < 0.01);
    }

    #[test]
    fn dividers_move_the_edge_under_the_pointer() {
        let c = ClassicLayout::default();
        let cols = c.fit(1000.);
        let d = ClassicLayout::dividers(&cols);
        assert_eq!(d.len(), cols.len() - 1);
        // # | Name: the number's right edge.
        assert_eq!((d[0].col, d[0].sign), (Column::Num, 1.));
        assert_eq!(d[0].x, COL_PAD + 22. + COL_GAP / 2.);
        // Name | Size and Size | Progress: the left edges of Size and Progress.
        assert_eq!((d[1].col, d[1].sign), (Column::Size, -1.));
        assert_eq!((d[2].col, d[2].sign), (Column::Progress, -1.));
        let last = d.last().unwrap();
        assert_eq!(last.col, Column::Ratio);
        // Its edge is the table's right edge minus the padding and the ratio's width.
        assert!((last.x - (1000. - COL_PAD - 44. - COL_GAP / 2.)).abs() < 0.01);
    }

    #[test]
    fn a_resize_keeps_the_minimum_and_the_names_room() {
        // Widening by 100 with 40 to spare stops at +40.
        assert_eq!(resized(Column::Size, 66., 1., 100., 40.), 106.);
        // Narrowing never goes under the minimum.
        assert_eq!(resized(Column::Size, 66., 1., -500., 40.), 36.);
        // Right of the name: moving left widens.
        assert_eq!(resized(Column::Down, 74., -1., -20., 200.), 94.);
        // No room: it may only shrink.
        assert_eq!(resized(Column::Up, 68., 1., 30., 0.), 68.);
        assert_eq!(resized(Column::Up, 68., 1., 500., 1000.), COL_MAX);
    }

    #[test]
    fn sections_fold_hide_and_move() {
        let mut c = ClassicLayout::default();
        c.toggle_fold(Section::Network);
        assert!(c.folded(Section::Network));
        c.toggle_section(Section::Categories);
        assert_eq!(
            c.shown_sections(),
            [
                Section::Status,
                Section::Network,
                Section::Tags,
                Section::Trackers,
                Section::Folders
            ]
        );
        c.move_section(Section::Trackers, Some(Section::Status), false);
        assert_eq!(c.sections[0], Section::Trackers);
        c.step_section(Section::Trackers, true);
        assert_eq!(c.sections[0], Section::Trackers);
        c.step_section(Section::Trackers, false);
        assert_eq!(c.sections[..2], [Section::Status, Section::Trackers]);
    }

    #[test]
    fn tablos_table_is_kept_and_an_old_file_still_opens() {
        use crate::model::SortKey;
        // A file from before the table had columns of its own.
        let old = read(r#"{"tablo": {"compact": true}}"#);
        assert_eq!(old.tablo.table, ListTable::default());
        assert_eq!((old.tablo.view, old.tablo.orders), (ViewMode::Rows, Orders::default()));

        let mut l = Layout::default();
        l.tablo.view = ViewMode::Table;
        *l.tablo.orders.of(Some(Kind::Air)) = Order { by: SortKey::Col(Column::Day), turned: true };
        let t = &mut l.tablo.table;
        t.toggle_column(Column::Ratio);
        t.toggle_column(Column::Name);
        t.move_column(Column::Ratio, Column::Name, false);
        t.move_column(Column::Name, Column::Size, true);
        t.set_width(Column::Up, 5.);
        t.group = GroupBy::Tracker;
        t.totals = false;
        assert_eq!(t.columns[..2], [Column::Name, Column::Ratio], "the name stays first");
        assert_eq!(t.shown()[0], Column::Ratio);
        assert_eq!(t.widths[&Column::Up], Column::Up.min_width());
        assert_eq!(read(&serde_json::to_string(&l).unwrap()), l);

        // Words of a newer version, a column that does not exist here, junk.
        let t = read(
            r#"{"tablo": {"view": "map", "orders": {"all": {"by": "moon", "turned": true}},
                "table": {"columns": ["size", "num", "comet", "name"], "hidden": ["name", "up"],
                    "group": "weather", "widths": {"num": 90, "down": 100}}}}"#,
        )
        .tablo;
        assert_eq!((t.view, t.orders.all.by), (ViewMode::Rows, SortKey::State));
        assert_eq!(t.table.columns[..2], [Column::Name, Column::Size]);
        assert_eq!(t.table.columns.len(), ListTable::ALL.len());
        assert_eq!(t.table.hidden[0], Column::Up);
        assert_eq!(t.table.group, GroupBy::Status);
        assert_eq!(t.table.widths.len(), 1);
    }

    #[test]
    fn every_column_and_tool_has_one_place_in_its_menu() {
        let mut cols: Vec<Column> = Column::GROUPS.concat();
        cols.push(Column::Name);
        assert_eq!(cols.len(), Column::ALL.len());
        assert!(Column::ALL.iter().all(|c| cols.contains(c)));
        let tools: Vec<Tool> = Tool::GROUPS.concat();
        assert!(Tool::EXTRA.iter().all(|t| tools.contains(t)));
        let mut c = ClassicLayout::default();
        assert!(c.has_tool(Tool::Start) && !c.has_tool(Tool::Recheck));
        c.toggle_tool(Tool::Recheck);
        c.toggle_tool(Tool::Start);
        let back = ClassicLayout::from(serde_json::to_value(&c).unwrap());
        assert!(back.has_tool(Tool::Recheck) && !back.has_tool(Tool::Start));
        assert_eq!(back, c);
    }

    #[test]
    fn tiles_follow_the_tab_and_the_users_order() {
        let mut t = TabloLayout::default();
        assert_eq!(
            t.tiles_of(Kind::Intake),
            [Tile::Speed, Tile::Upload, Tile::Queue, Tile::Today]
        );
        assert_eq!(
            t.tiles_of(Kind::Air),
            [Tile::Speed, Tile::Adapter, Tile::Copies, Tile::Today]
        );
        t.move_tile(Tile::Today, Some(Tile::Speed), false);
        t.toggle_tile(Tile::Copies);
        assert_eq!(
            t.tiles_of(Kind::Air),
            [Tile::Today, Tile::Speed, Tile::Adapter]
        );
        assert_eq!(
            t.tiles_of(Kind::Intake),
            [Tile::Today, Tile::Speed, Tile::Upload, Tile::Queue]
        );
    }

    #[test]
    fn the_inspector_follows_the_window_unless_set() {
        let mut t = TabloLayout::default();
        assert_eq!(t.inspector_width(1200., 500.), INSPECTOR_W);
        assert_eq!(t.inspector_width(1000., 500.), INSPECTOR_NARROW);
        t.inspector_w = Some(480.);
        // The list keeps its room.
        assert_eq!(t.inspector_width(960., 600.), 360.);
        assert_eq!(t.inspector_width(1600., 600.), 480.);
    }

    #[test]
    fn a_reset_keeps_the_windows_places() {
        let mut l = Layout::default();
        l.classic.pane = PaneDock::Hidden;
        l.windows.details.open = true;
        let r = l.reset();
        assert_eq!(r.classic, ClassicLayout::default());
        assert!(r.windows.details.open);
        let bad = read(r#"{"windows": {"stats": {"open": true, "bounds": [0, 0, 10, 10]}}}"#);
        assert!(bad.windows.stats.open);
        assert_eq!(bad.windows.stats.bounds, None);
    }
}
