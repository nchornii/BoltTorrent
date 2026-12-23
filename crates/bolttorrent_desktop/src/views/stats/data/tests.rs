use super::*;
use super::ranks::GroupRow;
use crate::i18n::{Lang, TEST_LOCK, set_lang};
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
    assert_eq!(top(std::slice::from_ref(&t), Rank::Ratio, None, 5)[0].1, 2.);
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
        sent_peers: None,
    }];
    a.trackers = tracker.clone();
    let list = [a, b, c];
    let names = |v: Vec<(&Torrent, f64)>| {
        v.into_iter()
            .map(|(t, _)| t.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(top(&list, Rank::Uploaded, None, 5)), ["b", "a"]);
    assert_eq!(names(top(&list, Rank::Ratio, None, 5)), ["a", "b"]);
    assert_eq!(names(top(&list, Rank::Seeding, None, 1)), ["b"]);
    // In the last days another one gave the most.
    let given = HashMap::from([(list[0].info_hash.clone(), 90), (list[1].info_hash.clone(), 20)]);
    assert_eq!(names(top(&list, Rank::Uploaded, Some(&given), 5)), ["a", "b"]);
    assert_eq!(names(top(&list, Rank::Ratio, Some(&given), 1)), ["a"], "the ratio is of all time");

    let cats = groups(&list, Group::Category, Rank::Uploaded, None);
    let row = |r: &GroupRow| (r.name.clone(), r.torrents, r.value);
    assert_eq!(
        cats.iter().map(row).collect::<Vec<_>>(),
        [(None, 1, 500.), (Some("Linux".into()), 1, 300.)],
        "a category that sent nothing is no place it went"
    );
    assert_eq!(groups(&list, Group::Category, Rank::Downloaded, None), []);
    assert_eq!(groups(&list, Group::Category, Rank::Uploaded, Some(&given))[0].value, 90.);
    for flow in Flow::ALL {
        assert!(Rank::of(flow).iter().all(|r| {
            flow == Flow::All || (*r == Rank::Downloaded) == (flow == Flow::Down)
        }));
    }
    let trackers = groups(&list, Group::Tracker, Rank::Ratio, None);
    assert_eq!(trackers.len(), 2);
    assert_eq!(trackers[0].name, Some(tracker[0].host.clone()));
    assert_eq!((trackers[0].value, trackers[1].value), (3., 500. / 1100.));
    assert!(Group::ALL.iter().all(|g| g.telling(&list)));
    assert!(!Group::Tracker.telling(&list[1..]), "none of them has a tracker");
    assert!(!Group::Category.telling(&[]));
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
