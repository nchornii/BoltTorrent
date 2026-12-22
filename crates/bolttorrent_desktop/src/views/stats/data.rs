//! The numbers of the Statistics screen, apart from how they are drawn: the periods, the
//! columns of the chart, the records, the ratio over time, the hours of the week, the
//! breakdowns of the torrents and the CSV export. Everything here is plain data, so it is
//! tested without a window.

use std::collections::BTreeMap;

use chrono::{Datelike as _, Days, Months, NaiveDate};
use bolttorrent_core::{DailyArchive, UpDown};

use crate::{
    api::{DayPeak, DayTotal, Kind, Torrent},
    format::{self, parse_ymd},
    i18n::{L, Lang, lang, plural},
    prefs::Flow,
};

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
    fn before(self) -> &'static str {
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

/// Traffic added up over some days (or one hour).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sum {
    pub up: u64,
    pub down: u64,
    /// Air's part, from the days that kept it.
    pub air: UpDown,
    /// The traffic of days that kept no split (their traffic came before it was kept).
    pub unsplit: UpDown,
    pub peak: Option<DayPeak>,
    pub peers: u32,
    /// Days with something sent.
    pub active: u32,
}

impl Sum {
    fn add(&mut self, day: &DayTotal) {
        self.up = self.up.saturating_add(day.up);
        self.down = self.down.saturating_add(day.down);
        match day.air {
            Some(air) => {
                self.air.up = self.air.up.saturating_add(air.up);
                self.air.down = self.air.down.saturating_add(air.down);
            }
            None => {
                self.unsplit.up = self.unsplit.up.saturating_add(day.up);
                self.unsplit.down = self.unsplit.down.saturating_add(day.down);
            }
        }
        if let Some(peak) = day.peak
            && self
                .peak
                .is_none_or(|best| peak.bytes_per_sec > best.bytes_per_sec)
        {
            self.peak = Some(peak);
        }
        self.peers = self.peers.max(day.peers_max);
        self.active += u32::from(day.up > 0);
    }

    /// Intake's part: what is neither Air's nor unsplit.
    pub fn intake(&self) -> UpDown {
        UpDown {
            up: self.up.saturating_sub(self.air.up + self.unsplit.up),
            down: self.down.saturating_sub(self.air.down + self.unsplit.down),
        }
    }

    pub fn ratio(&self) -> Option<f64> {
        ratio(self.up, self.down)
    }
}

pub fn ratio(up: u64, down: u64) -> Option<f64> {
    (down > 0).then(|| up as f64 / down as f64)
}

/// The change from `before` to `now` as a share (0.12 for +12 %); None when there was nothing
/// before to compare with.
pub fn change(now: f64, before: f64) -> Option<f64> {
    (before > 0.).then(|| now / before - 1.)
}

/// A change in words: what changed ("на 12 % больше") and against what (", чем за прошлые
/// 30 дней"). `share` is `change`'s: −1 (all gone) and up; from twice as much on it counts times.
pub fn change_words(share: f64, period: Period) -> (String, String) {
    let than = period.before();
    let percent = |p: f64| match lang() {
        Lang::En => format!("{p}%"),
        Lang::Ru => format!("{p}\u{a0}%"),
    };
    let p = (share.abs() * 100.).round();
    if p < 1. {
        return match lang() {
            Lang::En => ("as much".into(), format!(" as {than}")),
            Lang::Ru => ("столько\u{a0}же".into(), format!(", сколько {than}")),
        };
    }
    if share >= 1. {
        let times = 1. + share;
        let n = format::ratio(times).trim_end_matches('×').to_owned();
        // "в 3 раза", "в 12 раз", but "в 2,4 раза": a fraction takes the second form.
        let whole = n.parse::<u64>().ok().or_else(|| {
            let (whole, rest) = n.split_once(['.', ','])?;
            (rest == "0").then(|| whole.parse().ok())?
        });
        return match lang() {
            Lang::En => match whole {
                Some(w) => (format!("{w} times as much"), format!(" as {than}")),
                None => (format!("{n} times as much"), format!(" as {than}")),
            },
            Lang::Ru => {
                let word = whole.map_or("раза", |w| plural(w, ["", ""], ["раз", "раза", "раз"]));
                let n = whole.map_or(n, |w| w.to_string());
                (
                    format!("в\u{a0}{n}\u{a0}{word} больше"),
                    format!(", чем {than}"),
                )
            }
        };
    }
    let more = share > 0.;
    match lang() {
        Lang::En => (
            format!("{} {}", percent(p), if more { "more" } else { "less" }),
            format!(" than {than}"),
        ),
        Lang::Ru => (
            format!(
                "на\u{a0}{} {}",
                percent(p),
                if more { "больше" } else { "меньше" }
            ),
            format!(", чем {than}"),
        ),
    }
}

/// How a ratio moved against the period before: "на 0,3× выше, чем за прошлые 30 дней".
pub fn ratio_words(now: f64, was: f64, period: Period) -> String {
    let than = period.before();
    let d = now - was;
    if d.abs() < 0.05 {
        return match lang() {
            Lang::En => format!("the same as {than}"),
            Lang::Ru => format!("такой\u{a0}же, как {than}"),
        };
    }
    let by = format::ratio(d.abs());
    match lang() {
        Lang::En => format!("{by} {} than {than}", if d > 0. { "higher" } else { "lower" }),
        Lang::Ru => format!(
            "на\u{a0}{by} {}, чем {than}",
            if d > 0. { "выше" } else { "ниже" }
        ),
    }
}

/// What the period before had, when the two cannot be told as a share: nothing then, or
/// nothing now.
pub fn before_words(was: u64, period: Period) -> String {
    let before = period.before();
    let what = if was == 0 {
        L("nothing", "ничего").to_owned()
    } else {
        format::bytes(was)
    };
    match lang() {
        Lang::En => format!("{what} {before}"),
        Lang::Ru => format!("{before} {what}"),
    }
}

/// One column of the chart: an hour of today, a day, or a month of long periods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bucket {
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// The hour of `start` it stands for.
    pub hour: Option<u32>,
    pub sum: Sum,
}

/// The busiest hour of some days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BestHour {
    pub date: NaiveDate,
    pub hour: usize,
    pub value: u64,
}

/// The best of something and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Best<T> {
    pub date: NaiveDate,
    pub value: T,
}

/// The all-time highs of one direction or of both. A best of one is no record: the day, the
/// week and the month are there once there was another to beat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Records {
    /// The most in a day, a week (Monday on) and a calendar month.
    pub day: Option<Best<u64>>,
    pub week: Option<Best<u64>>,
    /// The best week's last day so far: its Sunday, or today for this week.
    pub week_end: Option<NaiveDate>,
    pub month: Option<Best<u64>>,
    /// The busiest hour: one direction's stand-in for the peak speed, which is kept for the
    /// two together.
    pub hour: Option<BestHour>,
    pub peak: Option<DayPeak>,
    pub streak: u32,
    pub longest_streak: u32,
    /// The first day of the longest streak, when the kept days still hold it.
    pub longest_from: Option<NaiveDate>,
    pub peers: Option<Best<u32>>,
}

/// The ratio after each step of a span (a day, an hour of today), sent over received since the
/// first day of all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RatioLine {
    /// The ratio when the span began; None while nothing was received.
    pub before: Option<f64>,
    /// None: before the first download, and the hours of today to come.
    pub points: Vec<Option<f64>>,
}

/// How a period's total grew, beside the period before it: points of (how far into the
/// period, 0..1; the total by then).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pace {
    pub now: Vec<(f64, f64)>,
    /// Empty when the history does not reach back over the whole period before.
    pub before: Vec<(f64, f64)>,
}

/// Traffic by weekday (Monday first) and hour: the average day of each weekday.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeekHours {
    pub cells: [[f64; 24]; 7],
    /// Days of each weekday whose hours are known.
    pub known: [u32; 7],
}

impl WeekHours {
    pub fn max(&self) -> f64 {
        self.cells.iter().flatten().copied().fold(0., f64::max)
    }

    /// The busiest weekday and hour.
    pub fn busiest(&self) -> Option<(usize, usize)> {
        let mut best = None;
        let mut top = 0.;
        for (wd, row) in self.cells.iter().enumerate() {
            for (h, &v) in row.iter().enumerate() {
                if v > top {
                    top = v;
                    best = Some((wd, h));
                }
            }
        }
        best
    }
}

/// The daily history with its dates read, oldest first.
pub struct History<'a> {
    pub days: Vec<(NaiveDate, &'a DayTotal)>,
    pub archive: &'a DailyArchive,
    pub today: NaiveDate,
    /// How many hours of today have passed, the current one by its part.
    pub clock: f64,
}

/// `row` up to `clock` hours into the day, the hour it falls in by its part.
fn by_clock(row: &[u64; 24], clock: f64) -> u64 {
    let whole = (clock.floor() as usize).min(24);
    let part = row
        .get(whole)
        .map_or(0., |v| *v as f64 * (clock - clock.floor()));
    row[..whole].iter().sum::<u64>() + part as u64
}

impl<'a> History<'a> {
    pub fn new(days: &'a [DayTotal], archive: &'a DailyArchive, today: NaiveDate) -> Self {
        let mut days: Vec<_> = days
            .iter()
            .filter_map(|day| Some((parse_ymd(&day.date)?, day)))
            .filter(|(date, _)| *date <= today)
            .collect();
        days.sort_by_key(|(date, _)| *date);
        Self {
            days,
            archive,
            today,
            clock: 24.,
        }
    }

    /// The same history at an hour of today.
    pub fn at(self, clock: f64) -> Self {
        Self {
            clock: clock.clamp(0., 24.),
            ..self
        }
    }

    pub fn day(&self, date: NaiveDate) -> Option<&'a DayTotal> {
        let i = self.days.binary_search_by_key(&date, |(d, _)| *d).ok()?;
        Some(self.days[i].1)
    }

    /// The first day of the daily history.
    pub fn first(&self) -> Option<NaiveDate> {
        self.days.first().map(|(date, _)| *date)
    }

    /// The first day anything was noted, the archive's included.
    pub fn since(&self) -> Option<NaiveDate> {
        let archived = self.archive.first_day.as_deref().and_then(parse_ymd);
        match (archived, self.first()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Whether anything of `flow` ever moved.
    pub fn moved(&self, flow: Flow) -> bool {
        flow.of(self.archive.up, self.archive.down) > 0
            || self.days.iter().any(|(_, d)| flow.of(d.up, d.down) > 0)
    }

    pub fn span(&self, period: Period) -> Span {
        period.span(self.today, self.first())
    }

    /// The part of the period the pictures span: a history younger than the period is drawn
    /// from its first day on, a week at least, not as a frame that is mostly empty.
    pub fn shown(&self, period: Period) -> Span {
        let span = self.span(period);
        let Some(first) = self.first().filter(|_| period != Period::Day) else {
            return span;
        };
        let from = first.min(self.today - Days::new(6));
        Span {
            start: if period == Period::All {
                from
            } else {
                from.max(span.start)
            },
            ..span
        }
    }

    /// The period before, as long, to compare with; None when the history does not reach back
    /// over all of it. Today is compared with yesterday up to the same time of day.
    pub fn previous(&self, period: Period) -> Option<Sum> {
        if period == Period::All {
            return None;
        }
        let before = self.span(period).before();
        if !self.covers(before) {
            return None;
        }
        if period != Period::Day {
            return Some(self.sum(before));
        }
        let Some(day) = self.day(before.end) else {
            return Some(Sum::default());
        };
        match &day.hours {
            Some(hours) => Some(Sum {
                up: by_clock(&hours.up, self.clock),
                down: by_clock(&hours.down, self.clock),
                ..Sum::default()
            }),
            None => (day.up == 0 && day.down == 0).then(Sum::default),
        }
    }

    /// The day of `span` with the most of `flow`, the earliest of equals.
    pub fn best_day(&self, span: Span, flow: Flow) -> Option<Best<u64>> {
        self.within(span)
            .map(|(date, d)| Best {
                date: *date,
                value: flow.of(d.up, d.down),
            })
            .filter(|b| b.value > 0)
            .rev()
            .max_by_key(|b| b.value)
    }

    /// The hour of `span` with the most of `flow`, among the days whose hours are known.
    pub fn best_hour(&self, span: Span, flow: Flow) -> Option<BestHour> {
        self.within(span)
            .filter_map(|(date, d)| Some((*date, d.hours.as_ref()?)))
            .flat_map(|(date, h)| {
                (0..24).map(move |hour| BestHour {
                    date,
                    hour,
                    value: flow.of(h.up[hour], h.down[hour]),
                })
            })
            .filter(|b| b.value > 0)
            .rev()
            .max_by_key(|b| b.value)
    }

    /// How many days of `span` moved anything of `flow`, and how many have history.
    pub fn ran(&self, span: Span, flow: Flow) -> (u64, u64) {
        self.within(span).fold((0, 0), |(ran, all), (_, d)| {
            (ran + u64::from(flow.of(d.up, d.down) > 0), all + 1)
        })
    }

    /// Hours of today with traffic of `flow`.
    pub fn active_hours(&self, flow: Flow) -> usize {
        self.day(self.today)
            .and_then(|d| d.hours.as_ref())
            .map_or(0, |h| {
                (0..24).filter(|&i| flow.of(h.up[i], h.down[i]) > 0).count()
            })
    }

    /// The average day of the 30 before today, and how many of them are known.
    pub fn usual_day(&self, flow: Flow) -> Option<(u64, u64)> {
        let span = Span {
            start: self.today - Days::new(30),
            end: self.today - Days::new(1),
        };
        let known = self.within(span).count() as u64;
        let sum = self.sum(span);
        (known > 0).then(|| (flow.of(sum.up, sum.down) / known, known))
    }

    fn within(
        &self,
        span: Span,
    ) -> impl DoubleEndedIterator<Item = &(NaiveDate, &'a DayTotal)> {
        self.days
            .iter()
            .filter(move |(date, _)| span.contains(*date))
    }

    pub fn sum(&self, span: Span) -> Sum {
        let mut sum = Sum::default();
        for (_, day) in self.within(span) {
            sum.add(day);
        }
        sum
    }

    /// How many days of `span` have history: what "a day" is an average over. The program may
    /// be younger than the period, or was not started on some of its days.
    pub fn kept_days(&self, span: Span) -> u64 {
        (self.within(span).count() as u64).max(1)
    }

    /// Whether the daily history reaches back to the start of `span`, so its sum is whole.
    pub fn covers(&self, span: Span) -> bool {
        self.first().is_some_and(|first| first <= span.start)
    }

    /// The columns of the chart: the hours of today, a day each, or a month each.
    pub fn buckets(&self, unit: Unit, span: Span) -> Vec<Bucket> {
        if unit == Unit::Hour {
            let hours = self.day(self.today).and_then(|d| d.hours).unwrap_or_default();
            return (0..24)
                .map(|h| Bucket {
                    start: self.today,
                    end: self.today,
                    hour: Some(h as u32),
                    sum: Sum {
                        up: hours.up[h],
                        down: hours.down[h],
                        ..Sum::default()
                    },
                })
                .collect();
        }
        let monthly = unit == Unit::Month;
        let mut buckets: Vec<Bucket> = if monthly {
            (0..=months_between(span.start, span.end))
                .map(|i| {
                    let month = month_start(span.start) + Months::new(i as u32);
                    Bucket {
                        start: month.max(span.start),
                        end: month_end(month).min(span.end),
                        hour: None,
                        sum: Sum::default(),
                    }
                })
                .collect()
        } else {
            span.start
                .iter_days()
                .take(span.days() as usize)
                .map(|date| Bucket {
                    start: date,
                    end: date,
                    hour: None,
                    sum: Sum::default(),
                })
                .collect()
        };
        for (date, day) in self.within(span) {
            let i = if monthly {
                months_between(span.start, *date) as usize
            } else {
                (*date - span.start).num_days() as usize
            };
            if let Some(bucket) = buckets.get_mut(i) {
                bucket.sum.add(day);
            }
        }
        buckets
    }

    /// The all-time highs of `flow`. `totals` is the archive with every day added (it knows the
    /// best day and the longest upload streak of all time), `streak` the current upload streak.
    /// The archive kept its best day for both directions together, so one direction's records
    /// are the kept days'.
    pub fn records(&self, totals: &DailyArchive, streak: u32, flow: Flow) -> Records {
        let mut days = u32::from(self.archive.first_day.is_some());
        let mut weeks: BTreeMap<NaiveDate, u64> = BTreeMap::new();
        let mut months: BTreeMap<NaiveDate, u64> = BTreeMap::new();
        let mut peak = self.archive.peak.map(|p| DayPeak {
            bytes_per_sec: p.bytes_per_sec,
            at_unix: p.at_unix,
            kind: p.kind.into(),
        });
        let mut peers = self.archive.most_peers.as_ref().and_then(|(date, n)| {
            Some(Best {
                date: parse_ymd(date)?,
                value: *n,
            })
        });
        for (date, day) in &self.days {
            let total = flow.of(day.up, day.down);
            if total > 0 {
                days += 1;
                *weeks.entry(week_start(*date)).or_default() += total;
                *months.entry(month_start(*date)).or_default() += total;
            }
            if let Some(p) = day.peak
                && peak.is_none_or(|best| p.bytes_per_sec > best.bytes_per_sec)
            {
                peak = Some(p);
            }
            if day.peers_max > 0 && peers.is_none_or(|best| day.peers_max > best.value) {
                peers = Some(Best {
                    date: *date,
                    value: day.peers_max,
                });
            }
        }
        let best = |map: BTreeMap<NaiveDate, u64>| {
            if map.len() < 2 {
                return None;
            }
            map.into_iter()
                // The earliest of equals: `max_by_key` keeps the last, so walk backwards.
                .rev()
                .max_by_key(|(_, v)| *v)
                .map(|(date, value)| Best { date, value })
        };
        let week = best(weeks);
        let kept = Span {
            start: self.first().unwrap_or(self.today),
            end: self.today,
        };
        let day = match flow {
            Flow::All => totals.best_day.as_ref().and_then(|(date, value)| {
                Some(Best {
                    date: parse_ymd(date)?,
                    value: *value,
                })
            }),
            Flow::Up | Flow::Down => self.best_day(kept, flow),
        };
        let (streak, longest) = match flow {
            Flow::All | Flow::Up => (streak, totals.longest_upload_streak),
            Flow::Down => self.down_streak(),
        };
        Records {
            day: day.filter(|_| days > 1),
            hour: self.best_hour(kept, flow),
            week,
            // This week's days to come are not part of it yet.
            week_end: week.map(|b| (b.date + Days::new(6)).min(self.today)),
            month: best(months),
            peak,
            streak,
            longest_streak: longest,
            longest_from: self
                .runs(flow)
                .find(|(_, _, n)| longest > 0 && *n >= longest)
                .map(|(from, _, _)| from),
            peers,
        }
    }

    /// Days in a row with a download: up to today (or yesterday, until today has one), and the
    /// most of the kept days.
    fn down_streak(&self) -> (u32, u32) {
        let (mut now, mut longest) = (0, 0);
        for (_, last, n) in self.runs(Flow::Down) {
            longest = longest.max(n);
            if last == self.today || last.succ_opt() == Some(self.today) {
                now = n;
            }
        }
        (now, longest)
    }

    /// The runs of days in a row with traffic of `flow` (both: with an upload), day by day:
    /// the run's first day, the day it has come to and its length by then.
    fn runs(&self, flow: Flow) -> impl Iterator<Item = (NaiveDate, NaiveDate, u32)> {
        let mut run: Option<(NaiveDate, NaiveDate, u32)> = None;
        self.days.iter().filter_map(move |(date, day)| {
            let v = if flow == Flow::Down { day.down } else { day.up };
            run = match run {
                _ if v == 0 => None,
                Some((from, last, len)) if last.succ_opt() == Some(*date) => {
                    Some((from, *date, len + 1))
                }
                _ => Some((*date, *date, 1)),
            };
            run
        })
    }

    /// The ratio after each hour of today so far, counting everything since the first day.
    pub fn ratio_today(&self) -> RatioLine {
        let mut line = self.ratio_line(Span {
            start: self.today,
            end: self.today,
        });
        let Some(today) = self.day(self.today) else {
            return line;
        };
        let Some(hours) = &today.hours else {
            return line;
        };
        let all = |pick: fn(&DayTotal) -> u64| -> u64 {
            self.days.iter().map(|(_, d)| pick(d)).sum()
        };
        // What came before today, then hour by hour.
        let mut up = (self.archive.up + all(|d| d.up)).saturating_sub(today.up);
        let mut down = (self.archive.down + all(|d| d.down)).saturating_sub(today.down);
        line.points = (0..24)
            .map(|h| {
                up += hours.up[h];
                down += hours.down[h];
                (h as f64 <= self.clock).then(|| ratio(up, down)).flatten()
            })
            .collect();
        line
    }

    /// How the total of `flow` grew over the period, beside the period before it. All of time
    /// starts from what the archive had.
    pub fn pace(&self, period: Period, flow: Flow) -> Pace {
        if period == Period::Day {
            let line = |date: NaiveDate, clock: f64| -> Option<Vec<(f64, f64)>> {
                let hours = self.day(date).and_then(|d| d.hours.as_ref())?;
                let row = match flow {
                    Flow::All => std::array::from_fn(|i| hours.up[i] + hours.down[i]),
                    Flow::Up => hours.up,
                    Flow::Down => hours.down,
                };
                let total = row.iter().sum::<u64>();
                let whole = (0..=clock.floor() as usize)
                    .map(|h| (h as f64 / 24., by_clock(&row, h as f64) as f64));
                // Today ends at this minute with all it has.
                Some(
                    whole
                        .chain((clock.fract() > 0.).then_some((clock / 24., total as f64)))
                        .collect(),
                )
            };
            return Pace {
                now: line(self.today, self.clock).unwrap_or_default(),
                before: self
                    .previous(period)
                    .and_then(|_| line(self.today - Days::new(1), 24.))
                    .unwrap_or_default(),
            };
        }
        let line = |span: Span, from: u64| -> Vec<(f64, f64)> {
            let n = span.days() as f64;
            let mut total = from;
            let mut days = self.within(span).peekable();
            std::iter::once((0., from as f64))
                .chain(span.start.iter_days().take(span.days() as usize).enumerate().map(
                    move |(i, date)| {
                        while let Some((_, d)) = days.next_if(|(d, _)| *d == date) {
                            total = total.saturating_add(flow.of(d.up, d.down));
                        }
                        ((i + 1) as f64 / n, total as f64)
                    },
                ))
                .collect()
        };
        let from = if period == Period::All {
            flow.of(self.archive.up, self.archive.down)
        } else {
            0
        };
        Pace {
            now: line(self.shown(period), from),
            before: match self.previous(period) {
                Some(_) => line(self.span(period).before(), 0),
                None => Vec::new(),
            },
        }
    }

    /// The ratio after each day of `span`, counting everything since the first day of all.
    pub fn ratio_line(&self, span: Span) -> RatioLine {
        let (mut up, mut down) = (self.archive.up, self.archive.down);
        for (date, day) in &self.days {
            if *date < span.start {
                up = up.saturating_add(day.up);
                down = down.saturating_add(day.down);
            }
        }
        let before = ratio(up, down);
        let mut points = Vec::with_capacity(span.days() as usize);
        let mut days = self.within(span).peekable();
        for date in span.start.iter_days().take(span.days() as usize) {
            while let Some((_, day)) = days.next_if(|(d, _)| *d == date) {
                up = up.saturating_add(day.up);
                down = down.saturating_add(day.down);
            }
            points.push(ratio(up, down));
        }
        RatioLine { before, points }
    }

    /// The average day of each weekday by the hour, over the days of `span` whose hours are
    /// known. A day without traffic counts as a quiet one.
    pub fn week_hours(&self, span: Span, flow: Flow) -> WeekHours {
        let mut sums = [[0u64; 24]; 7];
        let mut count = [0u32; 7];
        for (date, day) in self.within(span) {
            let wd = date.weekday().num_days_from_monday() as usize;
            match &day.hours {
                Some(hours) => {
                    for (h, sum) in sums[wd].iter_mut().enumerate() {
                        *sum = sum.saturating_add(flow.of(hours.up[h], hours.down[h]));
                    }
                }
                None if day.up == 0 && day.down == 0 => {}
                None => continue,
            }
            count[wd] += 1;
        }
        let mut out = WeekHours {
            known: count,
            ..WeekHours::default()
        };
        for wd in 0..7 {
            if count[wd] > 0 {
                for h in 0..24 {
                    out.cells[wd][h] = sums[wd][h] as f64 / count[wd] as f64;
                }
            }
        }
        if !self.within(span).any(|(_, day)| day.hours.is_some()) {
            out.known = [0; 7];
        }
        out
    }
}

// ---- the torrents of the snapshot --------------------------------------------------------------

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

/// The first `n` torrents by `rank`, best first, with their value.
pub fn top(torrents: &[Torrent], rank: Rank, n: usize) -> Vec<(&Torrent, f64)> {
    let mut ranked: Vec<(&Torrent, f64)> = torrents
        .iter()
        .filter_map(|t| {
            let v = match rank {
                Rank::Uploaded => t.uploaded_bytes as f64,
                Rank::Downloaded => t.downloaded_bytes as f64,
                // The same number the list and the details show.
                Rank::Ratio => crate::present::copies(t),
                Rank::Seeding => t.seeding_secs as f64,
            };
            (v > 0.).then_some((t, v))
        })
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.name.cmp(&b.0.name)));
    ranked.truncate(n);
    ranked
}

/// What the torrents are grouped by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Category,
    Tracker,
}

impl Group {
    pub const ALL: [Group; 2] = [Group::Category, Group::Tracker];

    pub fn label(self) -> &'static str {
        match self {
            Group::Category => L("Categories", "Категории"),
            Group::Tracker => L("Trackers", "Трекеры"),
        }
    }
}

/// A category or a tracker with its torrents' traffic. `name` None: the torrents without one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupRow {
    pub name: Option<String>,
    pub torrents: u32,
    pub up: u64,
    pub down: u64,
}

/// The torrents of the snapshot by category or by their first tracker, the ones with the most
/// of `flow` first; the groups that moved nothing of it are left out.
pub fn groups(torrents: &[Torrent], by: Group, flow: Flow) -> Vec<GroupRow> {
    let mut rows: BTreeMap<Option<String>, GroupRow> = BTreeMap::new();
    for t in torrents {
        let name = match by {
            Group::Category => t.category.clone().filter(|c| !c.is_empty()),
            Group::Tracker => t.trackers.first().map(|tr| tr.host.clone()),
        };
        let row = rows.entry(name.clone()).or_insert(GroupRow {
            name,
            torrents: 0,
            up: 0,
            down: 0,
        });
        row.torrents += 1;
        row.up = row.up.saturating_add(t.uploaded_bytes);
        row.down = row.down.saturating_add(t.downloaded_bytes);
    }
    let value = |r: &GroupRow| flow.of(r.up, r.down);
    let mut rows: Vec<GroupRow> = rows.into_values().filter(|r| value(r) > 0).collect();
    // The named ones by what they moved; the torrents without a name last.
    rows.sort_by(|a, b| {
        a.name
            .is_none()
            .cmp(&b.name.is_none())
            .then(value(b).cmp(&value(a)))
            .then_with(|| a.name.cmp(&b.name))
    });
    rows
}

// ---- export ----------------------------------------------------------------------------------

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{TEST_LOCK, set_lang};
    use bolttorrent_core::DayHours;

    fn date(s: &str) -> NaiveDate {
        parse_ymd(s).unwrap()
    }

    fn day(d: &str, up: u64, down: u64) -> DayTotal {
        DayTotal {
            date: d.into(),
            up,
            down,
            air: Some(UpDown {
                up: up / 2,
                down: 0,
            }),
            ..DayTotal::default()
        }
    }

    #[test]
    fn periods_cover_their_days_and_compare_with_as_many_before() {
        let today = date("2026-12-09");
        let week = Period::Week.span(today, None);
        assert_eq!((week.start, week.days()), (date("2026-12-03"), 7));
        assert_eq!(
            week.before(),
            Span {
                start: date("2026-11-26"),
                end: date("2026-12-02")
            }
        );
        assert_eq!(Period::Month.span(today, None).days(), 30);
        let year = Period::Year.span(today, None);
        assert_eq!(year.start, date("2026-01-01"));
        assert_eq!(year.before().end, date("2025-12-31"));
        assert_eq!(year.before().days(), year.days());
        assert_eq!(
            Period::All.span(today, Some(date("2026-11-01"))).start,
            date("2026-11-01")
        );
        assert_eq!(Period::All.span(today, None).days(), 1);
        let unit = |p: Period, first: &str| p.unit(p.span(today, Some(date(first))));
        assert_eq!(unit(Period::All, "2026-10-10"), Unit::Day);
        assert_eq!(unit(Period::All, "2026-01-10"), Unit::Month);
        assert_eq!(unit(Period::Year, "2026-12-01"), Unit::Month);
        assert_eq!(unit(Period::Day, "2026-12-01"), Unit::Hour);
        assert_eq!(Period::Day.span(today, None).days(), 1);
        for p in Period::ALL {
            assert_eq!(Period::parse(p.key()), Some(p));
        }
        assert_eq!(Period::parse("year"), None);
        let fits = [0, 1, 2, 7, 8, 400].map(Period::fitting);
        assert_eq!(
            fits,
            [
                Period::Day,
                Period::Day,
                Period::Week,
                Period::Week,
                Period::Month,
                Period::Month
            ]
        );
    }

    #[test]
    fn sums_split_air_intake_and_days_without_the_split() {
        let archive = DailyArchive::default();
        let mut days = vec![day("2026-12-08", 100, 40), day("2026-12-09", 60, 0)];
        days.push(DayTotal {
            date: "2026-12-07".into(),
            up: 10,
            down: 10,
            peers_max: 9,
            ..DayTotal::default()
        });
        days[0].peers_max = 4;
        let h = History::new(&days, &archive, date("2026-12-09"));
        assert_eq!(h.first(), Some(date("2026-12-07")));
        let sum = h.sum(Period::Week.span(h.today, h.first()));
        assert_eq!((sum.up, sum.down, sum.active, sum.peers), (170, 50, 3, 9));
        let week = Period::Week.span(h.today, None);
        assert_eq!((h.ran(week, Flow::Up), h.ran(week, Flow::Down)), ((3, 3), (2, 3)));
        assert_eq!(sum.air, UpDown { up: 80, down: 0 });
        assert_eq!(sum.unsplit, UpDown { up: 10, down: 10 });
        assert_eq!(sum.intake(), UpDown { up: 80, down: 40 });
        assert_eq!(sum.ratio(), Some(3.4));
        assert!(h.covers(Span {
            start: date("2026-12-07"),
            end: date("2026-12-09")
        }));
        assert!(!h.covers(Period::Week.span(h.today, None)));
    }

    #[test]
    fn an_average_day_is_one_that_has_history() {
        let archive = DailyArchive::default();
        let days = [
            day("2026-12-07", 10, 0),
            day("2026-12-08", 20, 0),
            day("2026-12-09", 0, 0),
        ];
        let h = History::new(&days, &archive, date("2026-12-09"));
        let span = h.span(Period::Month);
        assert_eq!((span.days(), h.kept_days(span)), (30, 3));
        assert_eq!(h.sum(span).up / h.kept_days(span), 10);
        // Nothing kept yet: no division by zero.
        assert_eq!(History::new(&[], &archive, h.today).kept_days(span), 1);
    }

    /// The history keeps two years, so twelve months have twelve to compare with.
    #[test]
    fn twelve_months_compare_with_the_twelve_before() {
        let archive = DailyArchive::default();
        let today = date("2026-12-31");
        let days: Vec<DayTotal> = (0..762)
            .map(|i| day(&(today - Days::new(i)).to_string(), 1, 0))
            .collect();
        let h = History::new(&days, &archive, today);
        let before = h.span(Period::Year).before();
        assert!(h.covers(before), "{before:?}");
        assert_eq!(h.sum(before).up, before.days());
    }

    #[test]
    fn buckets_are_days_or_calendar_months() {
        let archive = DailyArchive::default();
        let days = [
            day("2026-01-15", 5, 0),
            day("2026-11-30", 7, 1),
            day("2026-12-01", 3, 0),
            day("2026-12-09", 1, 1),
        ];
        let h = History::new(&days, &archive, date("2026-12-09"));
        let span = h.span(Period::Month);
        let daily = h.buckets(Unit::Day, span);
        assert_eq!(daily.len(), 30);
        assert_eq!(daily[0].start, date("2026-11-10"));
        assert_eq!(daily[20].sum.up, 7);
        assert_eq!(daily[29].sum.down, 1);
        let span = h.span(Period::Year);
        let monthly = h.buckets(Unit::Month, span);
        assert_eq!(monthly.len(), 12);
        assert_eq!(
            (monthly[0].start, monthly[0].end),
            (date("2026-01-01"), date("2026-01-31"))
        );
        assert_eq!(monthly[0].sum.up, 5);
        assert_eq!((monthly[10].sum.up, monthly[11].sum.up), (7, 4));
        assert_eq!(monthly[11].end, date("2026-12-09"));
        let all = h.buckets(Unit::Month, h.span(Period::All));
        assert_eq!(all.len(), 12);
        assert_eq!(all[0].start, date("2026-01-15"));
    }

    #[test]
    fn records_take_weeks_months_peaks_and_peers_from_days_and_the_archive() {
        let mut archive = DailyArchive::default();
        archive.add_day("2024-03-01", 900, 0);
        archive.most_peers = Some(("2024-03-01".into(), 50));
        archive.peak = Some(bolttorrent_core::DayPeak {
            bytes_per_sec: 10,
            at_unix: 1,
            kind: bolttorrent_core::Kind::Air,
        });
        let mut days = vec![
            day("2026-11-30", 100, 0),
            day("2026-12-01", 100, 0),
            day("2026-12-06", 150, 0),
            day("2026-12-07", 120, 0),
        ];
        days[3].peers_max = 70;
        days[1].peak = Some(DayPeak {
            bytes_per_sec: 99,
            at_unix: 5,
            kind: Kind::Intake,
        });
        let h = History::new(&days, &archive, date("2026-12-09"));
        let mut totals = archive.clone();
        for (_, d) in &h.days {
            totals.add_day(&d.date, d.up, d.down);
        }
        let r = h.records(&totals, 0, Flow::All);
        assert_eq!(
            r.day.map(|b| (b.date, b.value)),
            Some((date("2024-03-01"), 900))
        );
        // The archive's best day is of the two directions together: one alone has the kept days'.
        assert_eq!(
            h.records(&totals, 0, Flow::Up).day.map(|b| b.date),
            Some(date("2026-12-06"))
        );
        let down = h.records(&totals, 0, Flow::Down);
        assert_eq!((down.day, down.week, down.longest_streak), (None, None, 0));
        // Mon 30 Nov – Sun 6 Dec.
        assert_eq!(
            r.week.map(|b| (b.date, b.value)),
            Some((date("2026-11-30"), 350))
        );
        assert_eq!(
            r.month.map(|b| (b.date, b.value)),
            Some((date("2026-12-01"), 370))
        );
        assert_eq!(r.peak.map(|p| p.bytes_per_sec), Some(99));
        assert_eq!(
            r.peers.map(|b| (b.date, b.value)),
            Some((date("2026-12-07"), 70))
        );
        assert_eq!(r.longest_streak, 2);
        // The best week is a finished one; the earliest of the two two-day runs is found.
        assert_eq!(r.week_end, Some(date("2026-12-06")));
        assert_eq!(r.longest_from, Some(date("2026-11-30")));
        // This week, so far: it ends today, not on a Sunday to come.
        let days = [day("2026-12-01", 2, 0), day("2026-12-07", 500, 0)];
        let h = History::new(&days, &archive, date("2026-12-09"));
        let r = h.records(&archive, 0, Flow::All);
        assert_eq!(r.week.map(|b| b.date), Some(date("2026-12-07")));
        assert_eq!(r.week_end, Some(date("2026-12-09")));
    }

    #[test]
    fn a_best_of_one_is_no_record() {
        let archive = DailyArchive::default();
        let days = [day("2026-12-07", 500, 5), day("2026-12-08", 1, 0)];
        let records = |days: &[DayTotal], flow| {
            let mut totals = DailyArchive::default();
            for d in days {
                totals.add_day(&d.date, d.up, d.down);
            }
            History::new(days, &archive, date("2026-12-08")).records(&totals, 2, flow)
        };
        let one = records(&days[..1], Flow::All);
        assert_eq!((one.day, one.week, one.month), (None, None, None));
        let two = records(&days, Flow::All);
        assert_eq!(two.day.map(|b| b.value), Some(505));
        assert_eq!((two.week, two.month), (None, None), "one week, one month");
        assert_eq!(records(&days, Flow::Down).day, None, "one day with a download");
        // The streaks are each direction's own: yesterday's download still counts.
        let down = records(&days, Flow::Down);
        assert_eq!((down.streak, down.longest_streak), (1, 1));
        assert_eq!(down.longest_from, Some(date("2026-12-07")));
        assert_eq!(records(&days, Flow::Up).longest_streak, 2);
    }

    /// The hours of a day: `v` sent at each of `hours`, half of it received.
    fn with_hours(d: &str, v: u64, hours: &[usize]) -> DayTotal {
        let mut row = DayHours::default();
        for &h in hours {
            row.up[h] = v;
            row.down[h] = v / 2;
        }
        let n = hours.len() as u64;
        DayTotal {
            hours: Some(row),
            ..day(d, v * n, v / 2 * n)
        }
    }

    #[test]
    fn today_goes_by_the_hour_and_compares_with_yesterday_by_this_time() {
        let archive = DailyArchive::default();
        let days = [
            with_hours("2026-12-08", 100, &[0, 10, 12, 20]),
            with_hours("2026-12-09", 300, &[0, 11]),
        ];
        // 12:30: half of yesterday's 12 o'clock has passed.
        let h = History::new(&days, &archive, date("2026-12-09")).at(12.5);
        let was = h.previous(Period::Day).unwrap();
        assert_eq!((was.up, was.down), (250, 125));
        let hours = h.buckets(Unit::Hour, h.shown(Period::Day));
        assert_eq!(hours.len(), 24);
        assert_eq!((hours[11].hour, hours[11].sum.up), (Some(11), 300));
        assert_eq!(h.active_hours(Flow::Up), 2);
        assert_eq!(h.usual_day(Flow::Down), Some((200, 1)));
        let best = h.best_hour(h.span(Period::Week), Flow::Up).unwrap();
        assert_eq!(
            (best.date, best.hour, best.value),
            (date("2026-12-09"), 0, 300),
            "the earliest of equals"
        );
        let pace = h.pace(Period::Day, Flow::Up);
        assert_eq!(pace.now.first(), Some(&(0., 0.)));
        assert_eq!(pace.now.last(), Some(&(12.5 / 24., 600.)));
        assert_eq!((pace.before.len(), pace.before[24]), (25, (1., 400.)));
        let ratio = h.ratio_today();
        assert_eq!(ratio.points.len(), 24);
        assert_eq!((ratio.points[12], ratio.points[13]), (Some(2.), None));
        // The first day of all has no yesterday; a yesterday without its hours is unknown.
        let h = History::new(&days[1..], &archive, date("2026-12-09")).at(12.5);
        assert_eq!(h.previous(Period::Day), None);
        assert!(h.pace(Period::Day, Flow::Up).before.is_empty());
        let blind = [day("2026-12-08", 5, 5), days[1].clone()];
        let h = History::new(&blind, &archive, date("2026-12-09")).at(12.5);
        assert_eq!(h.previous(Period::Day), None);
    }

    #[test]
    fn a_young_history_is_drawn_from_its_first_day_a_week_at_least() {
        let archive = DailyArchive::default();
        let today = date("2026-12-18");
        let shown = |first: &str, period| {
            let days = [day(first, 1, 1), day("2026-12-18", 1, 1)];
            let span = History::new(&days, &archive, today).shown(period);
            (span.start, span.days())
        };
        for period in [Period::Month, Period::Year, Period::All] {
            assert_eq!(shown("2026-12-07", period), (date("2026-12-07"), 12));
            assert_eq!(shown("2026-12-17", period), (date("2026-12-12"), 7));
        }
        assert_eq!(shown("2026-01-01", Period::Month).1, 30);
        assert_eq!(shown("2026-12-07", Period::Week).1, 7);
        assert_eq!(shown("2026-12-07", Period::Day).1, 1);
    }

    #[test]
    fn the_pace_adds_up_and_stands_beside_the_period_before() {
        let mut archive = DailyArchive::default();
        archive.add_day("2025-01-01", 1000, 10);
        let today = date("2026-12-14");
        let days: Vec<DayTotal> = (0..14)
            .map(|i| day(&(today - Days::new(13 - i)).to_string(), i + 1, 1))
            .collect();
        let h = History::new(&days, &archive, today);
        let pace = h.pace(Period::Week, Flow::Up);
        assert_eq!((pace.now.len(), pace.before.len()), (8, 8));
        assert_eq!(pace.now[7], (1., (8..=14).sum::<u64>() as f64));
        assert_eq!(pace.before[7], (1., (1..=7).sum::<u64>() as f64));
        assert!(h.pace(Period::Month, Flow::Up).before.is_empty());
        let all = h.pace(Period::All, Flow::Down);
        assert_eq!((all.now[0].1, all.now[14].1), (10., 24.));
        assert!(all.before.is_empty());
    }

    #[test]
    fn the_ratio_line_counts_from_the_first_day_of_all() {
        let mut archive = DailyArchive::default();
        archive.add_day("2025-01-01", 10, 10);
        let days = [
            day("2026-12-01", 30, 0),
            day("2026-12-07", 0, 20),
            day("2026-12-08", 60, 0),
        ];
        let h = History::new(&days, &archive, date("2026-12-09"));
        let line = h.ratio_line(Period::Week.span(h.today, h.first()));
        assert_eq!(line.before, Some(4.));
        assert_eq!(line.points.len(), 7);
        assert_eq!(line.points[0], Some(4.));
        assert_eq!(line.points[4], Some(40. / 30.));
        assert_eq!(line.points[6], Some(100. / 30.));
        let empty = DailyArchive::default();
        let h = History::new(&days[..1], &empty, date("2026-12-09"));
        assert_eq!(h.ratio_line(h.span(Period::Week)).points[6], None);
    }

    #[test]
    fn week_hours_average_each_weekday_and_skip_unknown_days() {
        let archive = DailyArchive::default();
        let hours = |h: usize, v: u64| {
            let mut row = DayHours::default();
            row.up[h] = v;
            row.down[h] = v / 2;
            Some(row)
        };
        let days = [
            // Two Mondays: 21:00 averages 100 and 300.
            DayTotal {
                hours: hours(21, 100),
                ..day("2026-11-30", 100, 50)
            },
            DayTotal {
                hours: hours(21, 300),
                ..day("2026-12-07", 300, 150)
            },
            // A quiet Tuesday counts; a Wednesday with traffic but no hours does not.
            day("2026-12-08", 0, 0),
            day("2026-12-09", 40, 0),
        ];
        let h = History::new(&days, &archive, date("2026-12-09"));
        let week = h.week_hours(h.span(Period::Month), Flow::Up);
        assert_eq!(week.known, [2, 1, 0, 0, 0, 0, 0]);
        assert_eq!(week.cells[0][21], 200.);
        assert_eq!(week.busiest(), Some((0, 21)));
        assert_eq!(
            h.week_hours(h.span(Period::Month), Flow::Down).cells[0][21],
            100.
        );
        assert_eq!(
            h.week_hours(h.span(Period::Month), Flow::All).cells[0][21],
            300.
        );
        let none = History::new(&days[2..], &archive, date("2026-12-09"));
        assert_eq!(none.week_hours(none.span(Period::Month), Flow::Up).known, [0; 7]);
    }

    fn torrent(name: &str, up: u64, size: u64, secs: u64) -> Torrent {
        let mut t = crate::views::list::sort::tests::torrent(
            name,
            Kind::Air,
            crate::api::StateName::Seeding,
        );
        t.uploaded_bytes = up;
        (t.total_bytes, t.selected_bytes) = (size, size);
        t.seeding_secs = secs;
        t
    }

    /// With a tenth of its files chosen, a torrent's ratio counts the chosen ones, as the list
    /// and the details do.
    #[test]
    fn the_top_shows_the_lists_ratio() {
        let mut t = torrent("part", 200, 1000, 10);
        t.selected_bytes = 100;
        assert_eq!(top(std::slice::from_ref(&t), Rank::Ratio, 5)[0].1, 2.);
        assert_eq!(crate::present::copies(&t), 2.);
    }

    #[test]
    fn torrents_rank_and_group() {
        let mut a = torrent("a", 300, 100, 10);
        let b = torrent("b", 500, 1000, 50);
        let mut c = torrent("c", 0, 100, 0);
        a.category = Some("Linux".into());
        c.category = Some("Video".into());
        let tracker = vec![crate::api::Tracker {
            host: "tracker.example".into(),
            seeders: None,
            leechers: None,
            last_ok_secs: None,
            next_announce_secs: None,
            error: None,
            contacted: false,
            updating: false,
            warning: None,
        }];
        a.trackers = tracker.clone();
        let list = [a, b, c];
        let names = |v: Vec<(&Torrent, f64)>| {
            v.into_iter()
                .map(|(t, _)| t.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(top(&list, Rank::Uploaded, 5)), ["b", "a"]);
        assert_eq!(names(top(&list, Rank::Ratio, 5)), ["a", "b"]);
        assert_eq!(names(top(&list, Rank::Seeding, 1)), ["b"]);
        let cats = groups(&list, Group::Category, Flow::Up);
        let row = |r: &GroupRow| (r.name.clone(), r.torrents, r.up);
        assert_eq!(
            cats.iter().map(row).collect::<Vec<_>>(),
            [(Some("Linux".into()), 1, 300), (None, 1, 500)],
            "a category that sent nothing is no place it went"
        );
        assert_eq!(groups(&list, Group::Category, Flow::Down), []);
        for flow in Flow::ALL {
            assert!(Rank::of(flow).iter().all(|r| {
                flow == Flow::All || (*r == Rank::Downloaded) == (flow == Flow::Down)
            }));
        }
        let trackers = groups(&list, Group::Tracker, Flow::Up);
        assert_eq!(trackers.len(), 2);
        assert_eq!(trackers[0].name, Some(tracker[0].host.clone()));
    }

    #[test]
    fn csv_has_a_row_a_day_and_blank_split_for_old_days() {
        let mut days = vec![day("2026-12-09", 10, 4), day("2026-12-08", 0, 0)];
        days.push(DayTotal {
            date: "2026-12-07".into(),
            up: 3,
            down: 1,
            ..DayTotal::default()
        });
        days[0].peers_max = 12;
        let text = csv(&days, Flow::All);
        assert!(text.starts_with("sep=,\r\n"), "Excel splits it with any list separator");
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].starts_with("date,uploaded_bytes"));
        assert_eq!(lines[0].split(',').count(), 11);
        assert_eq!(lines[1], "2026-12-07,3,1,,,,,,,,0");
        assert_eq!(lines[2], "2026-12-08,0,0,0,0,0,0,,,,0");
        assert_eq!(lines[3], "2026-12-09,10,4,5,0,5,4,,,,12");
        assert!(lines.iter().all(|l| l.split(',').count() == 11));
        // One direction alone: its own columns, nothing of the other.
        let text = csv(&days, Flow::Up);
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert_eq!(
            lines,
            [
                "date,uploaded_bytes,air_uploaded_bytes,intake_uploaded_bytes",
                "2026-12-07,3,,",
                "2026-12-08,0,0,0",
                "2026-12-09,10,5,5",
            ]
        );
        let down = csv(&days, Flow::Down);
        assert!(down.contains("2026-12-09,4,0,4") && !down.contains("uploaded"));
    }

    #[test]
    fn changes_read_as_words() {
        let _g = TEST_LOCK.lock();
        let said = |share: f64, period: Period| {
            let (what, than) = change_words(share, period);
            format!("{what}{than}").replace('\u{a0}', " ")
        };
        set_lang(Lang::Ru);
        for (share, text) in [
            (0.124, "на 12 % больше, чем за прошлые 30 дней"),
            (-0.08, "на 8 % меньше, чем за прошлые 30 дней"),
            (0.001, "столько же, сколько за прошлые 30 дней"),
            (1.43, "в 2,4 раза больше, чем за прошлые 30 дней"),
            (2., "в 3 раза больше, чем за прошлые 30 дней"),
            (4.02, "в 5 раз больше, чем за прошлые 30 дней"),
            (20.2, "в 21 раз больше, чем за прошлые 30 дней"),
        ] {
            assert_eq!(said(share, Period::Month), text);
        }
        assert_eq!(
            said(0.5, Period::Day),
            "на 50 % больше, чем вчера к этому часу"
        );
        let plain = |s: String| s.replace('\u{a0}', " ");
        assert_eq!(
            plain(ratio_words(3.2, 3.5, Period::Week)),
            "на 0,3× ниже, чем за прошлые 7 дней"
        );
        assert_eq!(
            plain(ratio_words(3.5, 3.5, Period::Week)),
            "такой же, как за прошлые 7 дней"
        );
        assert_eq!(
            plain(before_words(0, Period::Day)),
            "вчера к этому часу ничего"
        );
        set_lang(Lang::En);
        assert_eq!(
            said(0.5, Period::Week),
            "50% more than in the previous 7 days"
        );
        assert_eq!(
            said(2., Period::Year),
            "3 times as much as in the previous 12 months"
        );
        assert_eq!(change(110., 100.).map(|c| (c * 100.).round()), Some(10.));
        assert_eq!(change(5., 0.), None);
    }
}
