use super::*;

fn demo(scenario: Scenario) -> DemoBackend {
    DemoBackend::without_clock(DemoOptions {
        scenario,
        ..Default::default()
    })
}

fn snap(d: &DemoBackend) -> Snapshot {
    d.state.lock().snap()
}

#[test]
fn the_generator_is_mock_ts_mulberry32() {
    // The first numbers of mulberry32(20261207), as mock.ts draws them.
    let mut r = Rng::new(20261207);
    let a = r.next();
    let b = r.next();
    assert!((0.0..1.0).contains(&a) && (0.0..1.0).contains(&b));
    assert_ne!(a, b);
    // Same seed, same sequence.
    let mut r2 = Rng::new(20261207);
    assert_eq!(r2.next(), a);
    assert_eq!(r2.next(), b);
}

#[test]
fn the_made_up_data_is_the_same_every_run() {
    let (a, b) = (snap(&demo(Scenario::Normal)), snap(&demo(Scenario::Normal)));
    assert_eq!(a.torrents.len(), 16);
    let ids = |s: &Snapshot| -> Vec<String> {
        s.torrents.iter().map(|t| t.info_hash.clone()).collect()
    };
    assert_eq!(ids(&a), ids(&b));
    assert!(a.torrents.iter().all(|t| t.info_hash.len() == 40));
    assert_eq!(a.torrents[0].name, "Blender Open Movies 4K");
    assert_eq!(a.torrents.iter().filter(|t| t.kind == Kind::Air).count(), 8);
    assert!(snap(&demo(Scenario::Empty)).torrents.is_empty());
}

#[test]
fn a_tick_moves_the_engine_by_one_second() {
    let d = demo(Scenario::Normal);
    let rx = d.events();
    let before = snap(&d);
    let blender = |s: &Snapshot| s.torrents[0].clone();
    let checking = |s: &Snapshot| {
        s.torrents
            .iter()
            .find(|t| t.state == StateName::Checking)
            .cloned()
            .expect("a torrent is being checked")
    };
    d.tick();
    let after = snap(&d);
    assert_eq!(
        after.sample.unwrap().at_unix,
        before.sample.unwrap().at_unix + 1
    );
    assert!(blender(&after).up_bps > 0);
    assert_eq!(
        blender(&after).uploaded_bytes,
        blender(&before).uploaded_bytes + blender(&after).up_bps
    );
    let (f0, f1) = (
        checking(&before).check_fraction.unwrap(),
        checking(&after).check_fraction.unwrap(),
    );
    assert!((f1 - f0 - 0.004).abs() < 1e-4);
    // The window hears about it.
    let mut got_snapshot = false;
    while let Ok(ev) = rx.try_recv() {
        got_snapshot |= matches!(ev, BackendEvent::Snapshot(_));
    }
    assert!(got_snapshot);
    // The history grows at its end and keeps half an hour.
    let h = d.state.lock().history();
    assert_eq!(h.up.len(), SPAN);
    assert_eq!(h.end_unix, after.sample.unwrap().at_unix);
}

#[test]
fn lost_adapter_stops_air_but_not_intake() {
    let d = demo(Scenario::Lost);
    d.tick();
    let s = snap(&d);
    assert!(!s.link.is_up());
    let air_running = s
        .torrents
        .iter()
        .filter(|t| t.kind == Kind::Air)
        .any(|t| t.up_bps > 0);
    assert!(!air_running);
    // Air's own figure and graph say so too, whatever Intake gives away.
    assert_eq!(s.sample.unwrap().air_up, 0);
    assert!(s.sample.unwrap().up > 0);
    assert!(
        s.torrents
            .iter()
            .any(|t| t.kind == Kind::Air && t.state == StateName::WaitingAdapter)
    );
    assert!(
        s.torrents
            .iter()
            .any(|t| t.kind == Kind::Intake && t.state == StateName::Downloading)
    );
}

#[test]
fn a_waking_list_comes_in_one_a_second_seeds_first_then_checks() {
    let d = demo(Scenario::Waking);
    let s = snap(&d);
    assert_eq!(s.torrents.len(), 8);
    assert!(s.torrents.iter().all(|t| t.state == StateName::Loading));
    let start = s.startup.expect("the start says what it does");
    assert_eq!((start.step, start.done, start.total), (StartupStep::Loading, 1250, 3163));
    d.tick();
    let s = snap(&d);
    let woke: Vec<_> = s.torrents.iter().filter(|t| t.state != StateName::Loading).collect();
    assert_eq!(woke.len(), 1);
    assert!(woke[0].finished, "one that can seed comes first");
    for _ in 0..8 {
        d.tick();
    }
    let s = snap(&d);
    assert!(s.torrents.iter().all(|t| t.state != StateName::Loading));
    assert!(s.torrents.iter().any(|t| t.state == StateName::Downloading));
    let start = s.startup.expect("its checks go on");
    assert_eq!((start.step, start.total), (StartupStep::Checking, 40));
    for _ in 0..10 {
        d.tick();
    }
    assert!(snap(&d).startup.is_none(), "the start is over");
}

/// The values mock.ts makes up (read with node from ui/src/app/api/mock.ts): the port draws
/// the same numbers in the same order, so both windows show the same demo.
#[test]
fn the_demo_matches_mock_ts() {
    let d = demo(Scenario::Normal);
    let s = snap(&d);
    let t = &s.torrents[0];
    assert_eq!(t.info_hash, "4d21151c7b566844342445bd7d1334682e7d7201");
    assert_eq!((t.seeders, t.leechers), (Some(389), Some(26)));
    let peers: Vec<u64> = t.peers.iter().map(|p| p.up_bps).collect();
    assert_eq!(peers, [1326206, 437699, 91423, 69781, 67185]);
    let next: Vec<Option<u64>> = t.trackers.iter().map(|x| x.next_announce_secs).collect();
    assert_eq!(next, [Some(919), Some(158), Some(559)]);
    let godot = &s.torrents[15];
    assert_eq!(godot.name, "Godot 4.5 — demo projects");
    assert_eq!(godot.info_hash, "aeb153b1e71666c1046f728b5e7444ce294f3e16");
    let h = d.state.lock().history();
    assert_eq!(h.up[..3], [11438145, 10730535, 12123153]);
    assert_eq!(h.up.last(), Some(&5011115));
    assert_eq!(h.disk[3..6], [1438548, 1371400, 1185829]);
}

#[test]
fn statistics_demo_has_a_year_of_traffic_and_a_23_day_streak() {
    let d = demo(Scenario::Normal);
    let state = d.state.lock();
    let days = &state.days;
    assert_eq!(days.len(), 365);
    let parse = |day: &DayTotal| crate::format::parse_ymd(&day.date).unwrap();
    assert_eq!((parse(&days[364]) - parse(&days[0])).num_days(), 364);
    assert_eq!(days.iter().rev().take_while(|day| day.up > 0).count(), 23);
    let peak = days
        .iter()
        .filter_map(|day| day.peak)
        .max_by_key(|peak| peak.bytes_per_sec)
        .unwrap();
    assert_eq!(
        (peak.kind, peak.bytes_per_sec),
        (Kind::Air, (18.3 * MB) as u64)
    );
    // Every day that moved has Air's part, its hours adding up and its peers.
    for day in days.iter().filter(|day| day.up + day.down > 0) {
        let air = day.air.unwrap();
        assert!(air.up > day.up / 2 && air.up < day.up, "{day:?}");
        let hours = day.hours.unwrap();
        assert_eq!(hours.up.iter().sum::<u64>(), day.up);
        assert_eq!(hours.down.iter().sum::<u64>(), day.down);
        assert!(day.peers_max > 0);
    }
    assert_eq!(days.iter().map(|day| day.peers_max).max(), Some(187));
}

#[test]
fn the_first_day_and_the_empty_demo_have_only_today() {
    for (scenario, moved) in [(Scenario::FirstDay, true), (Scenario::Empty, false)] {
        let d = demo(scenario);
        let state = d.state.lock();
        assert_eq!(state.days.len(), 1);
        assert_eq!(state.days[0].up > 0, moved);
    }
}

#[test]
fn the_demo_has_earned_some_awards_and_not_others() {
    let d = demo(Scenario::Normal);
    let list = d.achievements().now_or_never_result().unwrap();
    assert_eq!(list.len(), bolttorrent_services::RULES.len());
    let earned = list.iter().filter(|s| s.earned()).count();
    assert!((10..30).contains(&earned), "{earned} earned");
    // Greeted already: the demo starts without toasts.
    assert!(list.iter().all(|s| !s.earned() || s.seen));
    assert!(list.iter().any(|s| s.secret() && s.earned()));
    assert!(list.iter().any(|s| s.secret() && !s.earned()));
    assert!(list.iter().any(|s| !s.earned() && s.fraction() > 0.5));
}

#[test]
fn helpers_read_addresses_like_the_mock() {
    assert_eq!(ip_of("[::1]:6881"), "::1");
    assert_eq!(ip_of("1.2.3.4:51413"), "1.2.3.4");
    assert!(is_peer_addr("203.0.113.7:51413"));
    assert!(is_peer_addr("[2001:db8::1]:6881"));
    assert!(!is_peer_addr("example.com:80"));
    assert_eq!(
        host_of("https://distrowatch.com/news/torrents.xml"),
        "distrowatch.com"
    );
    assert_eq!(encode_uri_component("a b/c"), "a%20b%2Fc");
}

#[test]
fn the_session_pause_is_the_engines_state_not_the_torrents() {
    let d = demo(Scenario::Normal);
    assert!(!d.session_paused(None));
    d.pause_session(Some(Kind::Intake), true)
        .now_or_never_result()
        .unwrap();
    assert!(d.session_paused(Some(Kind::Intake)) && d.session_paused(None));
    assert!(!d.session_paused(Some(Kind::Air)));
    // nothing waits for the pause any more (every torrent of the tab removed or paused by
    // hand): the session is still paused, as in the engine
    for x in d.state.lock().torrents.iter_mut() {
        x.t.pause_reason = Some(PauseReason::Manual);
    }
    assert!(d.session_paused(Some(Kind::Intake)));
    d.pause_session(None, false).now_or_never_result().unwrap();
    assert!(!d.session_paused(None));
    // pausing with nothing running still pauses it
    let empty = demo(Scenario::Empty);
    empty
        .pause_session(Some(Kind::Air), true)
        .now_or_never_result()
        .unwrap();
    assert!(empty.session_paused(Some(Kind::Air)));
    assert!(!empty.session_paused(Some(Kind::Intake)));
}
