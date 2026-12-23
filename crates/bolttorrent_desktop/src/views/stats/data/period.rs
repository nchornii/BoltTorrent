//! The periods of Statistics and what they are cut into.

use super::*;

/// What the screen sums up: the figures, the chart, the line beside the records and the hours
/// of the week follow it; the records and the calendar do not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    /// Today, by the hour.
    Day,
    Week,
    #[default]
    Month,
    Year,
    All,
}

/// What a column of the chart stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Hour,
    Day,
    Month,
}

impl Period {
    pub const ALL: [Period; 5] = [
        Period::Day,
        Period::Week,
        Period::Month,
        Period::Year,
        Period::All,
    ];

    /// `--stats-period` and window.json: 1d, 7d, 30d, 12m or all.
    pub fn parse(s: &str) -> Option<Period> {
        Period::ALL.into_iter().find(|p| p.key() == s)
    }

    pub fn key(self) -> &'static str {
        match self {
            Period::Day => "1d",
            Period::Week => "7d",
            Period::Month => "30d",
            Period::Year => "12m",
            Period::All => "all",
        }
    }

    /// The period a history of `days` days fills: what the page shows until one is picked.
    pub fn fitting(days: u64) -> Period {
        match days {
            0..=1 => Period::Day,
            2..=7 => Period::Week,
            _ => Period::Month,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Period::Day => L("Today", "Сегодня"),
            Period::Week => L("7 days", "7 дней"),
            Period::Month => L("30 days", "30 дней"),
            Period::Year => L("12 months", "12 месяцев"),
            Period::All => L("All time", "Всё время"),
        }
    }

    /// The period before it, as a comparison ends: "than in the last 7 days before".
    pub(super) fn before(self) -> &'static str {
        match self {
            Period::Day => L("yesterday by this hour", "вчера к\u{a0}этому часу"),
            Period::Week => L("in the previous 7 days", "за\u{a0}прошлые 7\u{a0}дней"),
            Period::Month => L("in the previous 30 days", "за\u{a0}прошлые 30\u{a0}дней"),
            Period::Year => L("in the previous 12 months", "за\u{a0}прошлые 12\u{a0}месяцев"),
            Period::All => "",
        }
    }

    /// The days the period covers, up to today; `first` is the first day of the daily
    /// history. Twelve months are whole calendar months, the current one so far.
    pub fn span(self, today: NaiveDate, first: Option<NaiveDate>) -> Span {
        let start = match self {
            Period::Day => today,
            Period::Week => today - Days::new(6),
            Period::Month => today - Days::new(29),
            Period::Year => month_start(today) - Months::new(11),
            Period::All => first.unwrap_or(today).min(today),
        };
        Span { start, end: today }
    }

    /// What a column stands for when the chart spans `shown`: long spans go by the month.
    pub fn unit(self, shown: Span) -> Unit {
        match self {
            Period::Day => Unit::Hour,
            Period::Week | Period::Month => Unit::Day,
            Period::Year | Period::All if shown.days() > 62 => Unit::Month,
            Period::Year | Period::All => Unit::Day,
        }
    }
}

/// Days from `start` to `end`, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

impl Span {
    pub fn days(self) -> u64 {
        (self.end - self.start).num_days().max(0) as u64 + 1
    }

    pub fn contains(self, date: NaiveDate) -> bool {
        (self.start..=self.end).contains(&date)
    }

    /// The span as long right before this one, to compare with.
    pub fn before(self) -> Span {
        let end = self.start - Days::new(1);
        Span {
            start: end - Days::new(self.days() - 1),
            end,
        }
    }
}
