use super::*;
use chrono::TimeZone;

#[test]
fn a_tick_tells_airs_part_and_the_peers_that_exchanged_data() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let seed = |hash: &str, kind| Seed {
        info_hash: hash.into(),
        kind,
        ..Seed::default()
    };
    let (mut air, mut intake, mut idle) = (
        seed("a", Kind::Air),
        seed("b", Kind::Intake),
        seed("c", Kind::Intake),
    );
    telemetry.add_traffic(&mut air, (100, 0, 0), 7, 1000);
    telemetry.add_traffic(&mut intake, (30, 500, 500), 20, 1000);
    telemetry.add_traffic(&mut idle, (0, 0, 0), 50, 1000);
    let (sample, detail) = telemetry.tick(1000);
    assert_eq!((sample.up, sample.down), (130, 500));
    assert_eq!(detail.air, UpDown { up: 100, down: 0 });
    assert_eq!(sample.air_up, 100);
    assert_eq!(telemetry.history(ChartSpan::HalfHour).air_up, [100]);
    // The idle torrent moved nothing: its peers did not exchange data.
    assert_eq!(detail.peers, 27);
    let (sample, detail) = telemetry.tick(1001);
    assert_eq!((sample.up, detail), (0, TickDetail::default()));
}

#[test]
fn live_copy_marks_keep_all_crossings_and_log_the_highest() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut seed = Seed {
        info_hash: "copies".into(),
        copy_marks_since: Some(98),
        ..Seed::default()
    };
    for (uploaded, at_unix, new_marks, event, text) in [
        (
            100,
            100,
            &[1][..],
            EventKind::FirstCopy,
            "Uploaded one full copy",
        ),
        (210, 110, &[2][..], EventKind::Copies, "2"),
        (510, 120, &[5][..], EventKind::Copies, "5"),
        (5000, 130, &[10, 20, 50][..], EventKind::Copies, "50"),
        // The marks do not stop at a thousand.
        (
            210_000,
            140,
            &[100, 200, 500, 1000, 2000][..],
            EventKind::Copies,
            "2000",
        ),
    ] {
        let revision = telemetry.events_rev();
        let previous_marks = seed.copy_marks.len();
        seed.uploaded_total = uploaded;
        assert!(telemetry.update_copy_marks(&mut seed, 100, at_unix));
        let expected: Vec<_> = new_marks
            .iter()
            .map(|&copies| CopyMark {
                copies,
                at_unix: Some(at_unix),
            })
            .collect();
        assert_eq!(seed.copy_marks[previous_marks..], expected);
        let (_, events) = telemetry.events_since(revision);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, event);
        assert_eq!(events[0].text, text);
        assert_eq!(events[0].at_unix, at_unix);
        assert_eq!(events[0].info_hash.as_deref(), Some("copies"));
        assert!(!telemetry.update_copy_marks(&mut seed, 100, at_unix + 1));
        assert_eq!(telemetry.events_rev(), revision + 1);
    }
    assert_eq!(seed.first_copy_unix, Some(100));
}

#[test]
fn hourly_upload_uses_deltas_and_keeps_a_rolling_clock_window() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut seed = Seed::default();
    let hour = 3600;
    telemetry.add_traffic(&mut seed, (11, 0, 0), 0, 10 * hour + 59);
    telemetry.add_traffic(&mut seed, (11, 5, 0), 0, 10 * hour + 60);
    telemetry.add_traffic(&mut seed, (18, 5, 0), 0, 11 * hour - 1);
    telemetry.add_traffic(&mut seed, (49, 5, 0), 0, 12 * hour);
    assert_eq!(&seed.up_hours.aligned(12 * hour)[21..], &[18, 0, 31]);
    assert_eq!(&seed.up_hours.aligned(13 * hour)[20..], &[18, 0, 31, 0]);

    let stored = serde_json::to_string(&seed).unwrap();
    let mut seed: Seed = serde_json::from_str(&stored).unwrap();
    let aligned = seed.up_hours.aligned(34 * hour);
    assert_eq!(aligned.len(), 24);
    assert_eq!(&aligned[..2], &[0, 31]);
    assert_eq!(aligned[2..], [0; 22]);
    telemetry.add_traffic(&mut seed, (52, 5, 0), 0, 36 * hour);
    assert_eq!(seed.up_hours.aligned(36 * hour)[23], 3);
    assert_eq!(seed.up_hours.aligned(36 * hour)[..23], [0; 23]);
    assert_eq!(seed.up_hours.aligned(60 * hour), [0; 24]);
}

#[test]
fn airs_incoming_is_counted_by_the_clock_hour_and_unknown_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut hours = AirHours::default();
    let hour = 3600;
    let cell = |incoming, up_secs| Some(crate::store::AirHour { incoming, up_secs });
    assert_eq!(hours.aligned(100 * hour), [None; 24], "nothing counted yet");

    telemetry.count_air(&mut hours, 0, 100 * hour + 3590);
    telemetry.count_air(&mut hours, 2, 100 * hour + 3595);
    telemetry.count_air(&mut hours, 5, 101 * hour + 5);
    let now = hours.aligned(101 * hour + 5);
    assert_eq!(now[21], None, "before the counting began");
    assert_eq!(now[22..], [cell(2, 5), cell(3, 10)]);

    // The next session counts from zero, and the time between them is not Air's.
    telemetry.air_stopped();
    telemetry.count_air(&mut hours, 1, 103 * hour);
    telemetry.count_air(&mut hours, 1, 103 * hour + 1);
    let now = hours.aligned(103 * hour + 1);
    assert_eq!(now[20..], [cell(2, 5), cell(3, 10), cell(0, 0), cell(1, 1)]);
    // A PC that slept for hours did not listen all that time.
    telemetry.count_air(&mut hours, 1, 106 * hour);
    assert_eq!(hours.aligned(106 * hour)[23], cell(0, LONGEST_STEP_SECS));

    // Saved and read back; a day later nothing of it is left, and the zeros are facts.
    let text = serde_json::to_string(&hours).unwrap();
    let back: AirHours = serde_json::from_str(&text).unwrap();
    assert_eq!(back.aligned(106 * hour), hours.aligned(106 * hour));
    assert_eq!(back.aligned(200 * hour), [cell(0, 0); 24]);
}

#[test]
fn a_download_stands_until_a_byte_comes_or_it_is_stopped() {
    let start = Instant::now();
    let at = |secs: u64| start + std::time::Duration::from_secs(secs);
    let mut obs = Observation::default();
    let mut seed = Seed::default();
    let mut look = |obs: &mut Observation, fetching, received, secs| {
        obs.count_stall(&mut seed, fetching, received, at(secs));
        seed.stalled_secs
    };
    use Fetching::*;
    assert_eq!(look(&mut obs, Going, false, 0), 0, "the first look starts the clock");
    assert_eq!(look(&mut obs, Going, false, 20), 20);
    // The session restarts: the time waits for it, and the stop itself is not counted.
    assert_eq!(look(&mut obs, Held, false, 30), 20);
    let mut obs = Observation::default();
    assert_eq!(look(&mut obs, Held, false, 500), 20, "the check at a start");
    assert_eq!(look(&mut obs, Going, false, 510), 20);
    assert_eq!(look(&mut obs, Going, false, 515), 25);
    // The PC slept for ten hours: a minute of it counts.
    assert_eq!(look(&mut obs, Going, false, 36_515), 25 + LONGEST_STEP_SECS);
    assert_eq!(look(&mut obs, Going, true, 36_516), 0, "a byte came");
    assert_eq!(look(&mut obs, Going, false, 36_520), 4);
    assert_eq!(look(&mut obs, Over, false, 36_521), 0, "paused, queued or finished");
    assert_eq!(look(&mut obs, Going, false, 36_600), 0);

    obs.note_running(true, at(100));
    obs.note_running(true, at(160));
    assert_eq!(obs.running_secs(at(161)), 61);
    obs.note_running(false, at(170));
    assert_eq!(obs.running_secs(at(171)), 0);
}

/// A cleared row is only hidden: the one picked of two alike, kept on disk, still read by
/// whatever counts events (the adapter's losses, the awards), and never news again.
#[test]
fn clearing_journal_rows_hides_exactly_them_and_keeps_them_counted() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = Telemetry::load(dir.path()).unwrap();
    for _ in 0..2 {
        t.record_event_at(EventKind::AdapterLost, None, "same", 10);
    }
    let (before, rows) = t.journal();
    t.record_event_at(EventKind::AdapterBack, None, "back", 11);
    let after = t.hide_events(&[rows[0].0], true).unwrap();
    assert!(after > before);
    let (rev, kept) = t.journal();
    assert_eq!(rev, after);
    assert_eq!(t.events().len(), 3);
    let hidden: Vec<u64> = kept
        .iter()
        .filter(|(_, e)| e.hidden)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(hidden, [rows[0].0]);
    // Only the return is news to the programs; the cleared row is not.
    assert_eq!(t.events_since(before).1.len(), 1);
    let back = Telemetry::load(dir.path()).unwrap().events();
    assert_eq!(back.len(), 3);
    assert_eq!(back.iter().filter(|e| e.hidden).count(), 1);

    // Cleared again: nothing to write, no new revision.
    assert_eq!(t.hide_events(&[rows[0].0], true).unwrap(), after);
    // «Отменить»: shown again, and the file is as an older BoltTorrent writes it.
    t.hide_events(&[rows[0].0], false).unwrap();
    assert!(t.events().iter().all(|e| !e.hidden));
    assert!(t.events_since(after).1.is_empty());
    let file = std::fs::read_to_string(dir.path().join("events.json")).unwrap();
    assert!(!file.contains("hidden"));
}

#[test]
fn a_failed_clear_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = Telemetry::load(dir.path()).unwrap();
    t.record_event_at(EventKind::CheckDone, None, "keep", 10);
    let rev = t.events_rev();
    std::fs::create_dir(&t.path).unwrap();
    assert!(t.hide_events(&[rev], true).is_err());
    assert_eq!(t.events_rev(), rev);
    assert!(t.events().iter().all(|e| !e.hidden));
    assert!(t.dirty);
}

#[test]
fn dead_trackers_and_checks_do_not_empty_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let seed = Seed::default();
    telemetry.record_link_event(EventKind::AdapterLost, Kind::Air, "gone");
    telemetry.record_event(EventKind::DownloadDone, Some(&seed), "done");
    for i in 0..1500 {
        telemetry.record_event(EventKind::TrackerError, Some(&seed), &i.to_string());
        telemetry.record_event(EventKind::CheckDone, Some(&seed), "");
    }
    let events = telemetry.events();
    assert_eq!(events.len(), EVENT_CAP);
    let last = &events[EVENT_CAP - 2..];
    assert_eq!(last[0].kind, EventKind::DownloadDone);
    assert_eq!(last[1].kind, EventKind::AdapterLost);
    let newest = events.iter().find(|e| e.kind == EventKind::TrackerError);
    assert_eq!(newest.unwrap().text, "1499");

    // What is new since a revision is told by the revision, not by the place in the list
    // or the clock.
    let rev = telemetry.events_rev();
    telemetry.record_event_at(EventKind::Added, Some(&seed), "", 5);
    telemetry.record_event_at(EventKind::TrackerError, Some(&seed), "", 4);
    let (now, new) = telemetry.events_since(rev);
    let kinds: Vec<_> = new.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [EventKind::TrackerError, EventKind::Added]);
    assert!(telemetry.events_since(now).1.is_empty());
    assert!(telemetry.events_since(u64::MAX).1.is_empty());

    // Read back in the same order.
    telemetry.save_events().unwrap();
    let back = Telemetry::load(dir.path()).unwrap();
    let order = |t: &Telemetry| -> Vec<_> {
        let events = t.events();
        events.into_iter().map(|e| (e.at_unix, e.kind, e.text)).collect()
    };
    assert_eq!(order(&back), order(&telemetry));
    assert!(back.events_since(back.events_rev()).1.is_empty());
    assert_eq!(back.events_since(back.events_rev() - 1).1.len(), 1);
}

#[test]
fn a_clock_set_back_takes_the_graph_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut seed = Seed {
        info_hash: "a".into(),
        ..Seed::default()
    };
    for (at_unix, up) in [(20_000, 100), (20_001, 300)] {
        telemetry.add_traffic(&mut seed, (up, 0, 0), 1, at_unix);
        telemetry.tick(at_unix);
    }
    // Nearly three hours back.
    for (at_unix, up) in [(10_000, 700), (10_001, 800), (10_002, 800)] {
        telemetry.add_traffic(&mut seed, (up, 0, 0), 1, at_unix);
        telemetry.tick(at_unix);
    }
    let history = telemetry.history(ChartSpan::HalfHour);
    assert_eq!(history.up, [100, 200, 400, 100, 0], "a second stays a second");
    assert_eq!(history.end_unix, 10_002);
    assert_eq!(telemetry.window(ChartSpan::HalfHour, 9_998, 9_999)[0].up, 300, "the old seconds moved along");

    // An ordinary correction of a second is folded into the last one, as before.
    telemetry.add_traffic(&mut seed, (850, 0, 0), 1, 10_001);
    telemetry.tick(10_001);
    assert_eq!(telemetry.history(ChartSpan::HalfHour).up, [100, 200, 400, 100, 50]);
    assert_eq!(telemetry.history(ChartSpan::HalfHour).end_unix, 10_002);
}

#[test]
fn a_night_asleep_is_not_seeding_time_and_reaches_no_limit() {
    let start = Instant::now();
    let at = |secs: u64| start + std::time::Duration::from_secs(secs);
    let mut obs = Observation::default();
    let mut seed = Seed::default();
    obs.count_seeding(&mut seed, true, at(0));
    obs.count_seeding(&mut seed, true, at(10));
    assert_eq!(seed.seeding_secs, 10);
    // Ten hours of sleep between two looks.
    let before = seed.seeding_secs;
    obs.count_seeding(&mut seed, true, at(36_010));
    assert_eq!(seed.seeding_secs, 10 + LONGEST_STEP_SECS);
    // The idle time grows by the same step (`collect`): an hour's limit is far away.
    let step = seed.seeding_secs - before;
    crate::share::count_idle(&mut seed, step, false);
    let limits = crate::share::Resolved {
        ratio: None,
        seed_time_mins: Some(60),
        inactive_mins: Some(60),
        action: crate::share::ShareAction::RemoveWithFiles,
        match_all: false,
        from: Default::default(),
    };
    assert_eq!(crate::share::reached(&seed, 1, &limits), None);
    obs.count_seeding(&mut seed, true, at(36_015));
    assert_eq!(seed.seeding_secs, 15 + LONGEST_STEP_SECS);
}

#[test]
fn the_minutes_of_a_download_are_known_without_anybody_looking() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut a = Seed { info_hash: "a".into(), kind: Kind::Intake, ..Seed::default() };
    for (at_unix, down) in [(1000, 5), (1059, 15), (1060, 40), (1119, 49)] {
        telemetry.add_traffic(&mut a, (0, down, 0), 0, at_unix);
        telemetry.tick(at_unix);
    }
    let r = telemetry.received("a", 0);
    assert_eq!(r.minutes.len(), 30);
    assert_eq!(r.minutes[28..], [15, 34]);
    assert_eq!(r.minutes.iter().sum::<u64>(), 49);
    assert_eq!(r.hours.iter().sum::<u64>(), 49);
    // Added at the second minute: the first is not this torrent's.
    assert_eq!(telemetry.received("a", 1060).minutes[28..], [0, 34]);
    assert_eq!(telemetry.minutes("a"), vec![0; 30], "nothing went out");
}

#[test]
fn minutes_are_per_torrent_and_end_at_the_last_frame() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut a = Seed {
        info_hash: "a".into(),
        ..Seed::default()
    };
    let mut b = Seed {
        info_hash: "b".into(),
        ..Seed::default()
    };
    assert_eq!(telemetry.minutes("a"), vec![0; 30]);
    for (at_unix, a_up, b_up) in [
        (1000, 5, 60),
        (1059, 15, 70),
        (1060, 40, 100),
        (1060, 42, 101),
        (1119, 49, 103),
    ] {
        telemetry.add_traffic(&mut a, (a_up, 200, 0), 0, at_unix);
        telemetry.add_traffic(&mut b, (b_up, 0, 0), 0, at_unix);
        telemetry.tick(at_unix);
    }
    let mut expected = vec![0; 30];
    expected[28..].copy_from_slice(&[15, 34]);
    assert_eq!(telemetry.minutes("a"), expected);
    expected[28..].copy_from_slice(&[70, 33]);
    assert_eq!(telemetry.minutes("b"), expected);
    assert_eq!(telemetry.minutes("missing"), vec![0; 30]);
    telemetry.tick(2859);
    let mut expected = vec![0; 30];
    expected[0] = 34;
    assert_eq!(telemetry.minutes("a"), expected);
}

#[test]
fn upload_spells_end_after_ten_quiet_minutes_and_skip_small_or_removed_spells() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut seed = Seed {
        info_hash: "upload".into(),
        display_name: Some("Shown name".into()),
        kind: Kind::Intake,
        ..Seed::default()
    };
    let start = Local
        .with_ymd_and_hms(2025, 1, 15, 12, 0, 0)
        .unwrap()
        .timestamp() as u64;
    telemetry.add_traffic(&mut seed, (40_000, 0, 0), 7, start);
    telemetry.add_traffic(&mut seed, (65_536, 0, 0), 3, start + 5);
    telemetry.tick(start + 604);
    assert!(telemetry.events().is_empty());
    telemetry.tick(start + 605);
    let events = telemetry.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::Upload);
    assert_eq!(events[0].scope, Some(Kind::Intake));
    assert_eq!(events[0].info_hash.as_deref(), Some("upload"));
    assert_eq!(events[0].name.as_deref(), Some("Shown name"));
    assert_eq!(events[0].text, "bytes=65536;secs=6;peers=7");

    telemetry.add_traffic(&mut seed, (131_071, 0, 0), 1, start + 606);
    telemetry.tick(start + 1206);
    telemetry.add_traffic(&mut seed, (262_144, 0, 0), 1, start + 1207);
    telemetry.remove_seed("upload");
    telemetry.tick(start + 1807);
    assert_eq!(telemetry.events().len(), 1);
}

#[test]
fn local_midnight_splits_a_continuous_upload() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut seed = Seed::default();
    let midnight = Local
        .with_ymd_and_hms(2025, 1, 16, 0, 0, 0)
        .unwrap()
        .timestamp() as u64;
    telemetry.add_traffic(&mut seed, (70_000, 0, 0), 2, midnight - 1);
    telemetry.tick(midnight);
    let events = telemetry.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].text, "bytes=70000;secs=1;peers=2");
    // It stays on the day its traffic went out.
    assert_eq!(events[0].at_unix, midnight - 1);

    let midnight = Local
        .with_ymd_and_hms(2025, 1, 17, 0, 0, 0)
        .unwrap()
        .timestamp() as u64;
    telemetry.add_traffic(&mut seed, (145_000, 0, 0), 3, midnight - 1);
    telemetry.add_traffic(&mut seed, (225_000, 0, 0), 4, midnight);
    telemetry.tick(midnight);
    let events = telemetry.events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].text, "bytes=75000;secs=1;peers=3");
    telemetry.tick(midnight + 600);
    assert_eq!(telemetry.events()[0].text, "bytes=80000;secs=1;peers=4");
}

#[test]
fn a_stopping_session_ends_its_spells_and_keeps_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let mut telemetry = Telemetry::load(dir.path()).unwrap();
    let mut air = Seed {
        info_hash: "air".into(),
        kind: Kind::Air,
        ..Seed::default()
    };
    let mut intake = Seed {
        info_hash: "intake".into(),
        kind: Kind::Intake,
        ..Seed::default()
    };
    telemetry.add_traffic(&mut air, (100_000, 0, 0), 2, 1_000);
    telemetry.add_traffic(&mut air, (200_000, 0, 0), 2, 1_030);
    telemetry.add_traffic(&mut intake, (100_000, 0, 0), 1, 1_030);
    telemetry.close_spells(Kind::Air);
    let events = telemetry.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].info_hash.as_deref(), Some("air"));
    assert_eq!(events[0].text, "bytes=200000;secs=31;peers=2");
    assert_eq!(events[0].at_unix, 1_030);
    // Intake's spell goes on.
    telemetry.close_spells(Kind::Air);
    assert_eq!(telemetry.events().len(), 1);
    telemetry.close_spells(Kind::Intake);
    assert_eq!(telemetry.events().len(), 2);
}

/// The half hour over sleep, a slow disk and a restart: only the time BoltTorrent ran counts.
#[test]
fn the_half_hour_knows_when_it_was_not_running_and_goes_on_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let now = unix_now();
    let mut t = Telemetry::load(dir.path()).unwrap();
    let mut seed = Seed {
        info_hash: "a".into(),
        name: "Film".into(),
        kind: Kind::Intake,
        ..Seed::default()
    };
    // A step of ten seconds begins here: twenty seconds of it, 15 minutes ago.
    let start = (now - 900) / 10 * 10;
    for i in 0..20 {
        t.add_traffic(&mut seed, (0, (i + 1) * 100, 0), 2, start + i);
        t.tick(start + i);
    }
    // Twenty seconds without a look are zeros; two minutes asleep are not.
    t.tick(start + 39);
    t.tick(start + 160);
    let h = t.history(ChartSpan::HalfHour);
    assert_eq!((h.step, h.secs.len()), (1, 161));
    assert!(h.secs[..40].iter().all(|&s| s == 1));
    assert!(h.secs[40..160].iter().all(|&s| s == 0));
    assert_eq!(h.secs[160], 1);

    t.trend().save(dir.path()).unwrap();
    let mut back = Telemetry::load(dir.path()).unwrap();
    assert!(back.sample().is_none(), "this run has counted nothing yet");
    let h = back.history(ChartSpan::HalfHour);
    assert_eq!(h.down.iter().sum::<u64>(), 2000);
    assert_eq!(h.secs[..40].iter().sum::<u32>(), 40);
    back.tick(start + 200);
    let h = back.history(ChartSpan::HalfHour);
    assert_eq!((h.end_unix, h.secs.len()), (start + 200, 201));
    assert_eq!(h.secs[161..200].iter().sum::<u32>(), 0, "closed");
    assert_eq!(back.sample().map(|s| s.at_unix), Some(start + 200));
    let who = back.window(ChartSpan::HalfHour, start, start + 9);
    assert_eq!((who[0].name.as_str(), who[0].down, who[0].air), ("Film", 1000, false));
    assert_eq!(back.window(ChartSpan::Week, start, start + 19)[0].down, 2000);
}

/// Midnight and a day change split nothing: the long history counts unix time.
#[test]
fn midnight_does_not_break_the_long_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = Telemetry::load(dir.path()).unwrap();
    let mut seed = Seed { info_hash: "a".into(), ..Seed::default() };
    let midnight = Local
        .with_ymd_and_hms(2025, 1, 16, 0, 0, 0)
        .unwrap()
        .timestamp() as u64;
    for i in 0..120 {
        t.add_traffic(&mut seed, ((i + 1) * 10, 0, 0), 1, midnight - 60 + i);
        t.tick(midnight - 60 + i);
    }
    let h = t.history(ChartSpan::Day);
    assert_eq!(h.up[1438..], [600, 600]);
    assert_eq!(h.secs[1438..], [60, 60]);
    assert_eq!(t.window(ChartSpan::Day, midnight, midnight)[0].up, 600);
}
