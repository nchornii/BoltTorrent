//! Tablo's arrangement: the tiles, the column beside the list, its table and the order of its lists.

use super::*;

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
    /// Unfolded by hand in a low window, where they fold by themselves.
    pub unfolded_when_low: bool,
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
            unfolded_when_low: false,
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
        pick(&m, "unfolded_when_low", &mut l.unfolded_when_low);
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
