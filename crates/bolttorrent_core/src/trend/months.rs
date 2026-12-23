//! What each torrent gave in each calendar month: the best of a month can be told long after its
//! days have rolled out of `Trend::days`. The two newest months know everyone who gave anything;
//! an older one keeps its largest and the sum of all. A torrent that left the list stays in the
//! months it gave in, as it does in the journal.

use std::collections::{BTreeMap, HashMap};

use chrono::Datelike as _;
use serde_json::{Value, json};

/// The months kept: three years.
const MONTHS_KEPT: usize = 36;
/// The torrents a finished month remembers, and how many of an open one are saved with their
/// names (the rest of it by hash alone: they get theirs back with the next byte they give).
const BEST_KEPT: usize = 5;
const NAMED: usize = 20;
/// The newest months that know everyone: a clock set back over the month's end finds the last
/// one as it was.
const OPEN: usize = 2;

/// What one torrent gave in a month.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BestGiven {
    pub info_hash: String,
    /// Empty when it is not known any more.
    pub name: String,
    /// All its files; 0 when it is not known.
    pub size: u64,
    pub up: u64,
}

/// What the torrents gave in one month (`Engine::months`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MonthGiven {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    /// Everything counted by torrent in it. The daily totals may know of more: what went out
    /// before the months were counted.
    pub up: u64,
    /// The largest first.
    pub best: Vec<BestGiven>,
}

#[derive(Clone, Debug, Default)]
struct Month {
    up: u64,
    who: HashMap<String, BestGiven>,
}

impl Month {
    fn add(&mut self, info_hash: &str, name: &str, size: u64, up: u64) {
        self.up = self.up.saturating_add(up);
        let Some(g) = self.who.get_mut(info_hash) else {
            self.who.insert(
                info_hash.to_owned(),
                BestGiven { info_hash: info_hash.to_owned(), name: name.to_owned(), size, up },
            );
            return;
        };
        g.up = g.up.saturating_add(up);
        g.size = size;
        if g.name != name {
            name.clone_into(&mut g.name);
        }
    }

    /// The `n` largest, the largest first.
    fn best(&self, n: usize) -> Vec<&BestGiven> {
        let mut all: Vec<&BestGiven> = self.who.values().filter(|g| g.up > 0).collect();
        all.sort_unstable_by(|a, b| b.up.cmp(&a.up).then_with(|| a.info_hash.cmp(&b.info_hash)));
        all.truncate(n);
        all
    }
}

/// The months by their number: whole months since the year 0.
#[derive(Clone, Debug, Default)]
pub(super) struct Months {
    by: BTreeMap<u32, Month>,
    /// They were counted before this run, or filled from the days: nothing to fill any more.
    pub known: bool,
}

/// The month a quarter of a local day (whole ones since 1970) is in.
pub(super) fn month_of(quarter: u64) -> u32 {
    let day = i32::try_from(quarter / 4).unwrap_or(0);
    // 1970-01-01 is day 719 163 of the common era.
    chrono::NaiveDate::from_num_days_from_ce_opt(719_163 + day)
        .and_then(|d| Some(u32::try_from(d.year()).ok()? * 12 + d.month0()))
        .unwrap_or(1970 * 12)
}

impl Months {
    pub fn add(&mut self, month: u32, info_hash: &str, name: &str, size: u64, up: u64) {
        self.by.entry(month).or_default().add(info_hash, name, size, up);
        while self.by.len() > MONTHS_KEPT {
            self.by.pop_first();
        }
    }

    /// Only the largest of each month that is over stay.
    fn close(&mut self) {
        for month in self.by.values_mut().rev().skip(OPEN) {
            if month.who.len() > BEST_KEPT {
                let best: Vec<BestGiven> = month.best(BEST_KEPT).into_iter().cloned().collect();
                month.who = best.into_iter().map(|g| (g.info_hash.clone(), g)).collect();
            }
        }
    }

    /// Oldest first.
    pub fn all(&self) -> Vec<MonthGiven> {
        self.by
            .iter()
            .map(|(n, m)| MonthGiven {
                year: (n / 12) as i32,
                month: n % 12 + 1,
                up: m.up,
                best: m.best(BEST_KEPT).into_iter().cloned().collect(),
            })
            .collect()
    }

    /// A month in the file: its number, its sum, the largest with their names and sizes, and
    /// the KiB of the rest by hash.
    pub fn doc(mut self) -> Value {
        self.close();
        self.by
            .iter()
            .map(|(n, m)| {
                let named = m.best(NAMED);
                let rest: serde_json::Map<String, Value> = m
                    .best(usize::MAX)
                    .into_iter()
                    .skip(NAMED)
                    .map(|g| (g.info_hash.clone(), json!(g.up.div_ceil(1024))))
                    .collect();
                json!({
                    "month": n,
                    "up": m.up,
                    "best": named
                        .iter()
                        .map(|g| json!([g.info_hash, g.up, g.size, g.name]))
                        .collect::<Vec<_>>(),
                    "rest": rest,
                })
            })
            .collect()
    }

    /// Reads what it can of `doc`'s; None in it: the file is of an older build.
    pub fn from_doc(doc: Option<&Value>) -> Self {
        let mut out = Self { known: doc.is_some(), ..Self::default() };
        for v in doc.and_then(Value::as_array).into_iter().flatten() {
            let Some(n) = v.get("month").and_then(Value::as_u64).and_then(|n| n.try_into().ok())
            else {
                continue;
            };
            let mut month = Month {
                up: v.get("up").and_then(Value::as_u64).unwrap_or(0),
                ..Month::default()
            };
            for g in v.get("best").and_then(Value::as_array).into_iter().flatten() {
                let text = |i: usize| g.get(i).and_then(Value::as_str).unwrap_or_default();
                let number = |i: usize| g.get(i).and_then(Value::as_u64).unwrap_or(0);
                if !text(0).is_empty() {
                    let given = BestGiven {
                        info_hash: text(0).to_owned(),
                        name: text(3).to_owned(),
                        size: number(2),
                        up: number(1),
                    };
                    month.who.insert(given.info_hash.clone(), given);
                }
            }
            for (hash, kib) in v.get("rest").and_then(Value::as_object).into_iter().flatten() {
                let up = kib.as_u64().unwrap_or(0).saturating_mul(1024);
                month
                    .who
                    .entry(hash.clone())
                    .or_insert_with(|| BestGiven { info_hash: hash.clone(), up, ..BestGiven::default() });
            }
            out.by.insert(n, month);
        }
        while out.by.len() > MONTHS_KEPT {
            out.by.pop_first();
        }
        out
    }
}
