//! Classic's arrangement: the table's columns, the side bar's sections, the toolbar, the pane, the status bar.

use super::*;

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
            RowOpen::Toggle => L("Pause or resume", "Пауза или продолжить"),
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
    pub const EXTRA: [Tool; 9] = [
        Tool::Create,
        Tool::Recheck,
        Tool::Announce,
        Tool::Edit,
        Tool::Play,
        // The first line of the speed limits' menu, beside them.
        Tool::Quiet,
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

pub const SPEED_H: f32 = 104.;

pub const SPEED_MIN: f32 = 80.;

pub const SPEED_MAX: f32 = 320.;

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
    /// How high that graph is, with its words.
    pub speed_h: f32,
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
            speed_h: SPEED_H,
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
        pick_f32(&m, "speed_h", &mut l.speed_h);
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
        self.speed_h = self.speed_h.clamp(SPEED_MIN, SPEED_MAX);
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

    /// The least a column gives itself up to before another one goes: the bar beside the percent and
    /// the room after a state's word are not worth a column of figures. A width set by hand holds.
    fn soft_width(&self, c: Column, status: f32) -> f32 {
        let w = self.width_of(c);
        match c {
            _ if self.widths.contains_key(&c) => w,
            Column::Progress => w.min(92.),
            Column::Status => status,
            _ => w,
        }
    }

    /// The width a column has where there is room: Status grows with a word longer than its own
    /// («Предел достигнут»), while the table has one.
    fn roomy_width(&self, c: Column, status: f32) -> f32 {
        let w = self.width_of(c);
        if c == Column::Status && !self.widths.contains_key(&c) { w.max(status) } else { w }
    }

    /// The columns that fit in a table `width` wide, with their widths (the name's is what is
    /// left). A narrow window lets the minor ones go; before the time left and the size go the
    /// roomy ones become narrower; then others go from the right. A short name gets some of the
    /// roomy ones' width too.
    #[cfg(test)]
    pub fn fit(&self, width: f32) -> Vec<(Column, f32)> {
        self.fit_words(width, 106.)
    }

    /// The longest word of the Status column wants `status` px: it is never cut for the room.
    pub fn fit_words(&self, width: f32, status: f32) -> Vec<(Column, f32)> {
        let mut cols = self.shown();
        let sum = |cols: &[Column], of: &dyn Fn(Column) -> f32| {
            cols.iter()
                .filter(|c| **c != Column::Name)
                .map(|c| of(*c))
                .sum::<f32>()
                + COL_GAP * cols.len().saturating_sub(1) as f32
                + 2. * COL_PAD
        };
        let fits = |cols: &[Column]| width - sum(cols, &|c| self.soft_width(c, status)) >= NAME_MIN;
        let roomy = |c: Column| self.roomy_width(c, status);
        let whole = |cols: &[Column]| width - sum(cols, &roomy) >= NAME_MIN;
        for c in Column::DROP {
            if whole(&cols) || (c.worth_room() && fits(&cols)) {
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
        // What the name lacks comes from the roomy ones, in equal parts of what each can give.
        let give = |c: Column| roomy(c) - self.soft_width(c, status);
        let all: f32 = cols.iter().map(|c| give(*c)).sum();
        let lacks = NAME_FAIR - (width - sum(&cols, &roomy));
        let part = if all > 0. { (lacks / all).clamp(0., 1.) } else { 0. };
        let drawn = |c: Column| roomy(c) - (give(c) * part).ceil();
        let name = (width - sum(&cols, &drawn)).max(0.);
        cols.into_iter()
            .map(|c| (c, if c == Column::Name { name } else { drawn(c) }))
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
