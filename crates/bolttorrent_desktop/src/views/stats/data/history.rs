//! What the days tell of: sums, columns, records, pace.

use super::*;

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
    change_than(share, period.before())
}

/// The same against anything ("in October").
pub fn change_than(share: f64, than: &str) -> (String, String) {
    let percent = |p: f64| format!("{p}{}", format::percent_sign());
    let p = (share.abs() * 100.).round();
    if p < 1. {
        return (
            L("as much", "столько\u{a0}же").to_owned(),
            // translators: Follows "as much": what it is compared with.
            Lf!(" as {than}", ", сколько {than}"),
        );
    }
    if share >= 1. {
        let times = 1. + share;
        let n = format::ratio(times).trim_end_matches('×').to_owned();
        // "в 3 раза", "в 12 раз", but "в 2,4 раза": a fraction takes the second form.
        let whole = n.parse::<u64>().ok().or_else(|| {
            let (whole, rest) = n.split_once(['.', ','])?;
            (rest == "0").then(|| whole.parse().ok())?
        });
        let much = Lf!(
            "{n} times as much",
            "в\u{a0}{n}\u{a0}{ru_times} больше",
            ru_times = whole.map_or("раза", |w| plural(w, ["", ""], ["раз", "раза", "раз"])),
            n = whole.map_or_else(|| n.clone(), |w| w.to_string()),
        );
        // translators: Follows "3 times as much": what it is compared with.
        return (much, Lf!(" as {than}", ", чем {than}"));
    }
    let by = percent(p);
    let what = if share > 0. {
        Lf!("{by} more", "на\u{a0}{by} больше")
    } else {
        Lf!("{by} less", "на\u{a0}{by} меньше")
    };
    // translators: Follows "12% more": what it is compared with.
    (what, Lf!(" than {than}", ", чем {than}"))
}

/// How a ratio moved against the period before: "на 0,3× выше, чем за прошлые 30 дней".
pub fn ratio_words(now: f64, was: f64, period: Period) -> String {
    let than = period.before();
    let d = now - was;
    if d.abs() < 0.05 {
        return Lf!("the same as {than}", "такой\u{a0}же, как {than}");
    }
    let by = format::ratio(d.abs());
    if d > 0. {
        Lf!("{by} higher than {than}", "на\u{a0}{by} выше, чем {than}")
    } else {
        Lf!("{by} lower than {than}", "на\u{a0}{by} ниже, чем {than}")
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
    Lf!("{what} {before}", "{before} {what}")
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

/// Where the four shades of the week's map begin: the faintest of what counts as traffic, then
/// the 25th, 50th and 80th percentile of the busy hours, each at least a seventh over the one
/// before it, so that a week of even hours is one shade and not four. An hour that moved less
/// than a hundredth of a usual busy one is as good as quiet.
pub fn hour_steps(week: &WeekHours) -> [f64; 4] {
    let mut busy: Vec<f64> = week.cells.iter().flatten().copied().filter(|v| *v > 0.).collect();
    if busy.is_empty() {
        return [f64::INFINITY; 4];
    }
    let least = busy.iter().sum::<f64>() / busy.len() as f64 / 100.;
    busy.retain(|v| *v >= least);
    busy.sort_unstable_by(f64::total_cmp);
    let q = |p: f64| busy[((busy.len() - 1) as f64 * p).round() as usize];
    // A lone hour is the busiest there is.
    if busy.len() == 1 {
        return [least, least, least, busy[0]];
    }
    let mut out = [least, q(0.25), q(0.5), q(0.8)];
    for i in 1..4 {
        let floor = if i == 1 { busy[0] } else { out[i - 1] };
        out[i] = out[i].max(floor * 1.15);
    }
    out
}

impl WeekHours {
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
pub(in crate::views::stats) fn by_clock(row: &[u64; 24], clock: f64) -> u64 {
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
