//! In what order the files and the trackers of a torrent stand.

use super::*;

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

/// What Classic's table of a torrent's trackers is ordered by (issue #56).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackerKey {
    #[default]
    Tracker,
    Status,
    Seeds,
    Peers,
    Next,
}

impl TrackerKey {
    /// The most seeds and peers first; names from A, the broken and the soonest asked first.
    pub fn first_desc(self) -> bool {
        matches!(self, TrackerKey::Seeds | TrackerKey::Peers)
    }

    pub fn label(self) -> &'static str {
        match self {
            TrackerKey::Tracker => Column::Tracker.label(),
            TrackerKey::Status => Column::Status.label(),
            TrackerKey::Seeds => Column::Seeds.label(),
            TrackerKey::Peers => Column::Peers.label(),
            TrackerKey::Next => L("Next announce", "Следующий запрос"),
        }
    }
}

/// The order of that table, one for every torrent, as [`FileOrder`] is of the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct TrackerOrder {
    pub by: TrackerKey,
    pub turned: bool,
}

impl From<Value> for TrackerOrder {
    fn from(v: Value) -> Self {
        let m = object(v);
        let mut o = Self::default();
        pick(&m, "by", &mut o.by);
        pick(&m, "turned", &mut o.turned);
        o
    }
}

impl TrackerOrder {
    pub fn descending(self) -> bool {
        self.by.first_desc() != self.turned
    }

    /// `by` chosen: another key starts its own way round, the same one turns round.
    pub fn pick(self, by: TrackerKey) -> Self {
        Self {
            by,
            turned: self.by == by && !self.turned,
        }
    }
}
