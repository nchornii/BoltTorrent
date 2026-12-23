//! The columns of a table of torrents: their names, widths and places.

use super::*;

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

/// Where the name is narrower than this, the roomy columns beside it give it some of theirs.
pub const NAME_FAIR: f32 = 200.;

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
        Column::Num,
        Column::Eta,
        // Only shown by hand, to find the torrents no tracker answers: it outlasts the other
        // extras and the swarm's numbers.
        Column::TrackerStatus,
        Column::Size,
    ];

    /// The last ones to go: for them the roomy columns become narrower first.
    pub(super) fn worth_room(self) -> bool {
        matches!(self, Column::Eta | Column::TrackerStatus | Column::Size)
    }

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
            // «Ждёт проверки», «Ещё не открыта», "Waiting for check" read whole beside their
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
            Column::Added => L("Added", "Добавлена"),
            Column::Finished => L("Completed", "Скачана"),
            Column::Left => L("Left", "Остаток"),
            Column::Downloaded => L("Received", "Скачано"),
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
            Column::Added => L("Added on", "Когда добавлена"),
            Column::Finished => L("Completed on", "Когда скачана"),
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
