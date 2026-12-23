//! Who gave the most, by torrent, tracker and category, and the table as a file.

use super::*;

/// How the top torrents are ranked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rank {
    #[default]
    Uploaded,
    Downloaded,
    Ratio,
    Seeding,
}

impl Rank {
    /// The ways to rank by what `flow` tells of.
    pub fn of(flow: Flow) -> &'static [Rank] {
        match flow {
            Flow::All => &[
                Rank::Uploaded,
                Rank::Downloaded,
                Rank::Ratio,
                Rank::Seeding,
            ],
            Flow::Up => &[Rank::Uploaded, Rank::Ratio, Rank::Seeding],
            Flow::Down => &[Rank::Downloaded],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Rank::Uploaded => L("Sent", "Отдано"),
            Rank::Downloaded => L("Received", "Скачано"),
            Rank::Ratio => L("Ratio", "Рейтинг"),
            Rank::Seeding => L("Time", "Время"),
        }
    }
}

/// What a torrent is ranked by. `given`: what each gave in the period chosen; without it the
/// upload is of all time.
fn worth(t: &Torrent, rank: Rank, given: Option<&HashMap<String, u64>>) -> f64 {
    match (rank, given) {
        (Rank::Uploaded, Some(given)) => given.get(&t.info_hash).copied().unwrap_or(0) as f64,
        (Rank::Uploaded, None) => t.uploaded_bytes as f64,
        (Rank::Downloaded, _) => t.downloaded_bytes as f64,
        // The same number the list and the details show.
        (Rank::Ratio, _) => crate::present::copies(t),
        (Rank::Seeding, _) => t.seeding_secs as f64,
    }
}

/// The first `n` torrents by `rank`, best first, with their value.
pub fn top<'a>(
    torrents: &'a [Torrent],
    rank: Rank,
    given: Option<&HashMap<String, u64>>,
    n: usize,
) -> Vec<(&'a Torrent, f64)> {
    let mut ranked: Vec<(&Torrent, f64)> = torrents
        .iter()
        .map(|t| (t, worth(t, rank, given)))
        .filter(|(_, v)| *v > 0.)
        .collect();
    let best = |a: &(&Torrent, f64), b: &(&Torrent, f64)| {
        b.1.total_cmp(&a.1).then_with(|| a.0.name.cmp(&b.0.name))
    };
    if ranked.len() > n {
        ranked.select_nth_unstable_by(n, best);
        ranked.truncate(n);
    }
    ranked.sort_by(best);
    ranked
}

/// What the list of the best tells of: the torrents one by one, or by where they belong.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    Torrent,
    Category,
    Tracker,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Torrent, Group::Category, Group::Tracker];

    pub fn label(self) -> &'static str {
        match self {
            Group::Torrent => L("Torrents", "Раздачи"),
            Group::Category => L("Categories", "Категории"),
            Group::Tracker => L("Trackers", "Трекеры"),
        }
    }

    /// Where a torrent belongs; None: to no category, or it has no tracker.
    pub(super) fn of(self, t: &Torrent) -> Option<&str> {
        match self {
            Group::Torrent => None,
            Group::Category => t.category.as_deref().filter(|c| !c.is_empty()),
            Group::Tracker => t.trackers.first().map(|tr| tr.host.as_str()),
        }
    }

    /// Whether it tells more than one row would: a list of one category says what the figures
    /// have said.
    pub fn telling(self, torrents: &[Torrent]) -> bool {
        self == Group::Torrent
            || torrents
                .first()
                .is_some_and(|first| torrents.iter().any(|t| self.of(t) != self.of(first)))
    }
}

/// A category or a tracker and what its torrents make together. `name` None: the torrents
/// without one.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupRow {
    pub name: Option<String>,
    pub torrents: u32,
    pub value: f64,
}

/// The torrents of the snapshot by category or by their first tracker, best first by `rank`;
/// the groups that have nothing of it are left out.
pub fn groups(
    torrents: &[Torrent],
    by: Group,
    rank: Rank,
    given: Option<&HashMap<String, u64>>,
) -> Vec<GroupRow> {
    let mut sums: HashMap<Option<&str>, (u32, f64, f64)> = HashMap::new();
    for t in torrents {
        let row = sums.entry(by.of(t)).or_default();
        row.0 += 1;
        // The ratio of a group is of its bytes, not the mean of its torrents' ratios.
        if rank == Rank::Ratio {
            row.1 += t.uploaded_bytes as f64;
            row.2 += t.selected_bytes as f64;
        } else {
            row.1 += worth(t, rank, given);
            row.2 = 1.;
        }
    }
    let mut rows: Vec<GroupRow> = sums
        .into_iter()
        .filter(|(_, (_, v, of))| *v > 0. && *of > 0.)
        .map(|(name, (torrents, v, of))| GroupRow {
            name: name.map(str::to_owned),
            torrents,
            value: v / of,
        })
        .collect();
    rows.sort_by(|a, b| b.value.total_cmp(&a.value).then_with(|| a.name.cmp(&b.name)));
    rows
}

/// The daily history as CSV, oldest first: bytes, Air's and Intake's parts (empty on days that
/// kept no split), the peak speed with its local time and tab, the most peers at once.
///
/// The first line names the separator for Excel: opened with a double click, it would split by
/// Windows' list separator, which is a semicolon with Russian settings, and put every row in
/// one column. Excel does not show the line; a program that reads the file on its own skips it.
///
/// One direction alone has its own columns only: the peak and the peers are of the two together.
pub fn csv(days: &[DayTotal], flow: Flow) -> String {
    let mut rows: Vec<&DayTotal> = days.iter().collect();
    rows.sort_by(|a, b| a.date.cmp(&b.date));
    if flow != Flow::All {
        let word = if flow == Flow::Up { "uploaded" } else { "downloaded" };
        let mut out =
            format!("sep=,\r\ndate,{word}_bytes,air_{word}_bytes,intake_{word}_bytes\r\n");
        for day in rows {
            let total = flow.of(day.up, day.down);
            let split = match day.air {
                Some(air) => {
                    let air = flow.of(air.up, air.down);
                    format!("{air},{}", total.saturating_sub(air))
                }
                None if total == 0 => "0,0".to_owned(),
                None => ",".to_owned(),
            };
            out.push_str(&format!("{},{total},{split}\r\n", day.date));
        }
        return out;
    }
    let mut out = String::from(
        "sep=,\r\n\
         date,uploaded_bytes,downloaded_bytes,air_uploaded_bytes,air_downloaded_bytes,\
         intake_uploaded_bytes,intake_downloaded_bytes,peak_bytes_per_sec,peak_at,peak_tab,\
         peers_max\r\n",
    );
    for day in rows {
        let split = match day.air {
            Some(air) => [
                air.up,
                air.down,
                day.up.saturating_sub(air.up),
                day.down.saturating_sub(air.down),
            ]
            .map(|v| v.to_string())
            .join(","),
            None if day.up == 0 && day.down == 0 => "0,0,0,0".to_owned(),
            None => ",,,".to_owned(),
        };
        let peak = match day.peak {
            Some(peak) => format!(
                "{},{},{}",
                peak.bytes_per_sec,
                format::local(peak.at_unix).format("%Y-%m-%d %H:%M"),
                match peak.kind {
                    Kind::Air => "air",
                    Kind::Intake => "intake",
                }
            ),
            None => ",,".to_owned(),
        };
        out.push_str(&format!(
            "{},{},{},{split},{peak},{}\r\n",
            day.date, day.up, day.down, day.peers_max
        ));
    }
    out
}
