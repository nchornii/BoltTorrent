use crate::i18n::Lang;
use super::*;
use super::chart::{lost_spans, marked, readout_at};
use super::bubble::bubble_x;
use super::chart::{level, steps_of};
use super::marks::mark_sign;

#[test]
fn a_narrow_row_lets_the_last_small_tiles_go_and_keeps_the_speed() {
    let order = [Tile::Today, Tile::Speed, Tile::Queue, Tile::Upload];
    // Not measured yet, or wide: all of them (250 + 3 × 174 + 3 × 10 = 802).
    assert_eq!(fitting(&order, 0.), order.to_vec());
    assert_eq!(fitting(&order, 802.), order.to_vec());
    assert_eq!(
        fitting(&order, 801.),
        vec![Tile::Today, Tile::Speed, Tile::Queue]
    );
    // Three need 250 + 2 × 174 + 2 × 10 = 618.
    assert_eq!(
        fitting(&order, 618.),
        vec![Tile::Today, Tile::Speed, Tile::Queue]
    );
    assert_eq!(fitting(&order, 617.), vec![Tile::Today, Tile::Speed]);
    assert_eq!(fitting(&order, 300.), vec![Tile::Speed]);
    // Without the speed tile one small tile always stays.
    assert_eq!(
        fitting(&[Tile::Queue, Tile::Upload], 100.),
        vec![Tile::Queue]
    );
}

fn ev(at: u64, kind: EventKind) -> EngineEvent {
    EngineEvent {
        id: 0,
        at_unix: at,
        kind,
        info_hash: None,
        name: None,
        text: String::new(),
        scope: None,
        hidden: false,
    }
}

#[test]
fn columns_skip_the_time_before_the_history() {
    // 600 s of history: the first two thirds of the columns have none.
    let vals = vec![100u64; 600];
    let c = columns(&vals, &[1; 600], 1800, 30);
    assert_eq!(c.len(), 30);
    assert!(c[..19].iter().all(Option::is_none));
    assert!(
        c[21..]
            .iter()
            .all(|v| v.is_some_and(|v| (v - 100.).abs() < 1e-9))
    );
}

/// A long chart: a column is the average over the time BoltTorrent ran, and the time it did
/// not is a gap, whatever is around it.
#[test]
fn columns_average_the_time_it_ran_and_leave_the_gaps() {
    // Twelve hours of a week (672 steps of 15 minutes), 28 columns of six hours.
    let (mut vals, mut secs) = (vec![0u64; 672], vec![900u32; 672]);
    vals[..24].fill(900 * 1000);
    // A night closed, and a step it ran for a minute of.
    secs[24..48].fill(0);
    secs[48..71].fill(0);
    (secs[71], vals[71]) = (60, 60 * 500);
    let c = columns(&vals, &secs, 672, 28);
    assert_eq!(c[..4], [Some(1000.), None, Some(500.), Some(0.)]);
    // Every column has a step of its own in the widest tile there is.
    for span in ChartSpan::ALL {
        let total = (span.secs() / span.step()) as usize;
        let n = 3840 / PITCH as usize;
        assert!((0..n).all(|c| steps_of(c, n, total).end <= total), "{span:?}");
        assert!(total >= n, "{span:?}");
    }
}

#[test]
fn a_single_busy_second_lights_its_column() {
    let mut vals = vec![0u64; 1800];
    vals[900] = 4000;
    let c = columns(&vals, &[1; 1800], 1800, 40);
    let busy: Vec<_> = c.iter().filter(|v| v.is_some_and(|v| v > 0.)).collect();
    assert_eq!(busy.len(), 1);
    let peak = c.iter().flatten().fold(0f64, |a, &b| a.max(b));
    assert_eq!(level(Some(peak), peak), 1.);
    assert!(level(Some(peak / 1e6), peak) > 0., "any traffic shows");
    assert!((level(Some(peak / 4.), peak) - 0.25).abs() < 1e-6);
    assert_eq!(level(Some(0.), peak), 0.);
    assert_eq!(level(None, peak), 0.);
}

#[test]
fn lost_spans_pair_losses_with_returns() {
    // Newest first, as the journal comes.
    let events = vec![
        ev(500, EventKind::AdapterLost),
        ev(300, EventKind::AdapterBack),
        ev(100, EventKind::AdapterLost),
    ];
    assert_eq!(
        lost_spans(&events, 900, false),
        vec![(100, 300), (500, 900)]
    );
    // The adapter is back up: the open loss is not drawn to now.
    assert_eq!(lost_spans(&events, 900, true), vec![(100, 300)]);
}

#[test]
fn axis_maps_both_ways() {
    let a = Axis::new(ChartSpan::HalfHour, 10_000, 1799.);
    assert_eq!(a.start, 10_000 - 1799);
    assert!((a.x_of(a.start)).abs() < 1e-3);
    assert!((a.x_of(10_000) - 1799.).abs() < 1e-3);
    assert_eq!(a.t_of(-50.), a.start);
    assert_eq!(a.t_of(5000.), 10_000);
    assert_eq!(a.t_of(a.x_of(9_000)), 9_000);
}

/// The longer charts end with the step that runs now, and a brush takes whole steps.
#[test]
fn a_long_axis_ends_with_the_step_that_runs_now() {
    let now = 1_797_249_600 + 1234;
    for span in ChartSpan::ALL {
        let (step, w) = (span.step(), 350.);
        let a = Axis::new(span, now, w);
        let end = now / step * step + step;
        assert_eq!(end - a.start, span.secs(), "{span:?}");
        assert!(a.x_of(now) <= w + 0.01 && a.x_of(now) > w * 0.99, "{span:?}");
        assert_eq!(a.step_of(now), a.total - 1);
        assert_eq!((a.column(0, 55), a.column(55, 55)), (a.start, end));
        let t = a.start + span.secs() / 3;
        assert!(a.t_of(a.x_of(t)).abs_diff(t) <= span.secs() / 1_000_000 + 1, "{span:?}");
        let b = a.brush(t, t + span.secs() / 10);
        assert_eq!((b.from % step, (b.to + 1) % step), (0, 0), "{span:?}");
        assert!(b.from <= t && b.to >= t + span.secs() / 10);
    }
}

#[test]
fn the_bubble_stays_in_the_window() {
    // The leftmost tile of a wide window, then the rightmost of a narrow one.
    let room = (-20., 1200.);
    assert_eq!(bubble_x((100., 150.), 300., room), 160.);
    assert_eq!(bubble_x((300., 350.), 300., room), 360.);
    let room = (-500., 360.);
    assert_eq!(bubble_x((100., 150.), 300., room), -210.);
    // Neither side has the place: as far as the window goes.
    assert_eq!(bubble_x((100., 150.), 300., (-20., 360.)), 60.);
    assert_eq!(bubble_x((0., 350.), 390., (-20., 370.)), -20.);
}

#[test]
fn times_say_the_day_where_the_chart_has_several() {
    use chrono::TimeZone as _;
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::Ru);
    let at = |d, h, m| {
        let t = chrono::Local.with_ymd_and_hms(2026, 12, d, h, m, 7).unwrap();
        t.timestamp() as u64
    };
    let (a, b, c) = (at(3, 18, 0), at(3, 21, 30), at(4, 3, 0));
    assert_eq!(moment(a, ChartSpan::HalfHour, true), "18:00:07");
    assert_eq!(moment(a, ChartSpan::Day, true), "18:00:07");
    assert_eq!(moment(a, ChartSpan::Week, true), "чт 18:00");
    assert_eq!(moment(a, ChartSpan::Month, false), "3\u{a0}дек, 18:00");
    assert_eq!(stretch(a, b, ChartSpan::Hours12), "18:00–21:30");
    assert_eq!(stretch(a, c, ChartSpan::Hours12), "18:00–03:00");
    assert_eq!(stretch(a, b, ChartSpan::Week), "чт 18:00–21:30");
    assert_eq!(stretch(a, c, ChartSpan::Week), "чт 18:00 – пт 03:00");
    crate::i18n::set_lang(Lang::En);
}

/// The tip tells a quiet time from one BoltTorrent was closed, and both from the time
/// before anything was counted.
#[test]
fn the_tip_tells_quiet_from_closed_from_unknown() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::Ru);
    let axis = Axis::new(ChartSpan::Week, 1_797_249_600, 28.);
    let (mut vals, mut secs) = (vec![0u64; 672], vec![0u32; 672]);
    secs[48..].fill(900);
    vals[72..96].fill(900 << 20);
    secs[96..120].fill(0);
    let cols = columns(&vals, &secs, 672, 28);
    let said = |c: usize| {
        let of = Counted { secs: &secs, series: &vals, disk: None };
        let text = readout_at(of, ChartSpan::Week, &cols, &axis, c as f32, c);
        text.split_once(" · ").unwrap().1.to_owned()
    };
    assert_eq!(said(0), "ещё не считали");
    assert_eq!(said(2), "тихо");
    assert_eq!(said(3), "в среднем 1,0\u{a0}МБ/с");
    assert_eq!(said(4), "BoltTorrent не работал");
    // The half hour reads the second, and has fewer of them at first.
    let axis = Axis::new(ChartSpan::HalfHour, 10_000, 1799.);
    let of = |secs: &'static [u32]| Counted { secs, series: &[2048, 0, 2048], disk: None };
    let at = |secs, x| readout_at(of(secs), ChartSpan::HalfHour, &[], &axis, x, 0);
    assert!(at(&[1, 1, 1], 1799.).ends_with("2,0\u{a0}КБ/с"));
    assert!(at(&[1, 0, 1], 1798.).ends_with("не работал"));
    assert!(at(&[1, 1, 1], 1000.).ends_with("не работал"));
    crate::i18n::set_lang(Lang::En);
}

#[test]
fn marks_follow_the_tab() {
    let half = ChartSpan::HalfHour;
    assert!(marked(Kind::Air, half, EventKind::AdapterLost));
    assert!(!marked(Kind::Intake, half, EventKind::AdapterLost));
    assert!(marked(Kind::Intake, half, EventKind::DownloadDone));
    assert!(!marked(Kind::Air, half, EventKind::Added));
    // What comes by the dozen has no place over a month.
    assert!(marked(Kind::Air, ChartSpan::Hours12, EventKind::TrackerError));
    assert!(!marked(Kind::Air, ChartSpan::Month, EventKind::TrackerError));
    assert!(marked(Kind::Air, ChartSpan::Month, EventKind::AdapterLost));
}

/// «Знаки»: the four kinds of Air's marks have four shapes, and every marked event of
/// either tab has one of them, drawn from the set.
#[test]
fn every_mark_has_a_sign_and_the_four_kinds_differ() {
    use EventKind::*;
    let lost = mark_sign(AdapterLost);
    assert_eq!(lost, ("triangle", true), "▲ solid");
    assert_eq!(mark_sign(FirstCopy).0, "check");
    assert_eq!(mark_sign(CheckDone).0, "check");
    assert_eq!(mark_sign(TrackerError).0, "circle-alert");
    assert_eq!(mark_sign(TorrentError).0, "x");
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        let side = mark_side(scale);
        assert_eq!(side * scale, (side * scale).round(), "whole pixels at {scale}");
        assert!((12.5..=13.5).contains(&side), "{side} at {scale}");
    }
    let four: std::collections::HashSet<_> =
        [AdapterLost, FirstCopy, TrackerError, TorrentError]
            .into_iter()
            .map(|k| mark_sign(k).0)
            .collect();
    assert_eq!(four.len(), 4);
    let all = [
        AdapterLost, AdapterBack, PortFallback, TrackerError, CheckDone, DownloadDone,
        FirstCopy, RatioReached, Added, Removed, TorrentError, SessionError, Copies, Upload,
    ];
    for k in all {
        let half = ChartSpan::HalfHour;
        if marked(Kind::Air, half, k) || marked(Kind::Intake, half, k) {
            let (icon, solid) = mark_sign(k);
            assert!(crate::icons::find(&format!("icons/{icon}.svg")).is_some(), "{k:?}");
            assert!(crate::icons::find(&crate::icons::path(icon, solid)).is_some(), "{k:?}");
        }
    }
}

/// Signs never cover each other: events too near for two share the gravest one's, at its
/// time, and none is lost.
#[test]
fn near_events_share_the_gravest_ones_sign() {
    use EventTone::*;
    // Newest first: the port and the return just after the loss, a copy far from them.
    let marks = [(212., Gray), (211., Amber), (200., Red), (40., Green)];
    assert_eq!(signs(&marks, 16.), vec![vec![2, 1, 0], vec![3]]);
    // Equals: the newest. Just far enough: two signs.
    assert_eq!(signs(&[(50., Red), (45., Red)], 16.), vec![vec![0, 1]]);
    assert_eq!(signs(&[(50., Red), (34., Red)], 16.), vec![vec![0], vec![1]]);
    // A long row of them: the signs keep their distance.
    let row: Vec<(f32, EventTone)> = (0..40).map(|i| (i as f32 * 5., Amber)).collect();
    let got = signs(&row, 16.);
    assert_eq!(got.iter().map(Vec::len).sum::<usize>(), row.len());
    for (a, g) in got.iter().enumerate() {
        for h in &got[a + 1..] {
            assert!((row[g[0]].0 - row[h[0]].0).abs() >= 16.);
        }
    }
}

#[test]
fn units_split_off_the_number() {
    assert_eq!(split_unit("18.7 GB".into()), ("18.7".into(), "GB".into()));
    assert_eq!(split_unit("0".into()), ("0".into(), String::new()));
}
