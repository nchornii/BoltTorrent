//! The numbers of the Statistics screen, apart from how they are drawn: the periods, the
//! columns of the chart, the records, the ratio over time, the hours of the week, the
//! breakdowns of the torrents and the CSV export. Everything here is plain data, so it is
//! tested without a window.
//!
//! In `data/`: `period`, `history` (what the days tell of), `ranks` (who gave the most, and the CSV).

mod period;
mod history;
mod ranks;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike as _, Days, Months, NaiveDate};
use bolttorrent_core::{DailyArchive, UpDown};

use crate::{
    api::{DayPeak, DayTotal, Kind, Torrent},
    format::{self, parse_ymd},
    i18n::{L, Lf, plural},
    prefs::Flow,
};

pub use period::{Period, Span, Unit};
pub use history::{
    BestHour, Bucket, History, Pace, RatioLine, Records, Sum, WeekHours, before_words, change,
    change_than, change_words, hour_steps, ratio, ratio_words,
};
pub(in crate::views::stats) use history::by_clock;
pub use ranks::{Group, Rank, csv, groups, top};

/// A month on its own, "May" / "май": the short names of `format` are for dates ("9 мая").
pub fn month_name(date: NaiveDate) -> &'static str {
    match format::month_short(date) {
        "мая" => "май",
        other => other,
    }
}

pub fn month_start(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

fn month_end(date: NaiveDate) -> NaiveDate {
    (month_start(date) + Months::new(1)) - Days::new(1)
}

/// Months from `a`'s to `b`'s.
pub fn months_between(a: NaiveDate, b: NaiveDate) -> i64 {
    (b.year() as i64 * 12 + b.month0() as i64) - (a.year() as i64 * 12 + a.month0() as i64)
}

/// The Monday of `date`'s week.
pub fn week_start(date: NaiveDate) -> NaiveDate {
    date - Days::new(date.weekday().num_days_from_monday().into())
}
