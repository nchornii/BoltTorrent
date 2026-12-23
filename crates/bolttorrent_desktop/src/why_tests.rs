use super::*;
use crate::{
    api::{
        Backend as _, IntakeReach, PauseReason, Tracker,
        demo::{DemoBackend, DemoOptions, Scenario},
    },
    api::{Peer, ScheduleNow},
    i18n::{Lang, TEST_LOCK, set_lang},
    views::list::sort::tests::torrent,
};

const NOW: u64 = 1_800_000_000;

/// The world of an ordinary computer with nothing in the way: no limits, peers come in.
fn snap() -> Snapshot {
    let demo = DemoBackend::without_clock(DemoOptions { scenario: Scenario::Plain, ..Default::default() });
    let mut s = futures::FutureExt::now_or_never(demo.snapshot())
        .expect("the demo answers at once")
        .unwrap();
    s.torrents.clear();
    (s.down_bps, s.up_bps) = (0, 0);
    s.intake_link = IntakeLink::Up { listen_port: Some(6881) };
    s.intake_reach = IntakeReach { incoming: 9, up_since_unix: Some(NOW - 3600) };
    s.settings.intake_proxy = None;
    s.settings.download_limit_kib = None;
    s.settings.speed_mode = SpeedMode::Full;
    s.settings.schedule_now = None;
    s
}

fn world() -> World {
    World { place: None, guard_gb: 2, disk_wait_ms: None, now: NOW }
}

/// A download an hour old at 3 MB/s, with 5 peers in a swarm full of seeds.
fn download() -> Torrent {
    let mut t = torrent("a", Kind::Intake, StateName::Downloading);
    (t.total_bytes, t.selected_bytes, t.progress_bytes) = (4_000_000_000, 4_000_000_000, 1_000_000_000);
    t.down_bps = 3_000_000;
    t.running_secs = 3600;
    t.seeders = Some(40);
    t.availability = Some(3.2);
    t.lone_pieces = Some(0);
    t.trackers = vec![tracker(None)];
    peers(&mut t, 5);
    t
}

fn peers(t: &mut Torrent, n: u32) {
    t.peers_connected = n;
    t.peers = (0..n).map(|_| Peer { progress: Some(0.5), up_bps: 0 }).collect();
}

fn tracker(error: Option<&str>) -> Tracker {
    Tracker {
        host: "t.example".into(),
        seeders: None,
        leechers: None,
        last_ok_secs: error.is_none().then_some(60),
        next_announce_secs: None,
        error: error.map(str::to_owned),
        contacted: true,
        updating: false,
        warning: None,
        sent_peers: None,
    }
}

fn of(t: &Torrent, s: &Snapshot) -> Option<Why> {
    why(t, s, &world())
}

#[test]
fn it_says_nothing_when_all_is_well_or_nothing_is_known() {
    let s = snap();
    assert_eq!(of(&download(), &s), None);
    // Slow, and no cause to be seen: no guess.
    let mut t = download();
    t.down_bps = 20_000;
    assert_eq!(of(&t, &s), None);
    // Paused by its person, finished, or in error (its red plate says why).
    let mut t = download();
    t.state = StateName::Paused;
    assert_eq!(of(&t, &s), None);
    let mut t = download();
    t.error = Some("disk full".into());
    t.state = StateName::Error;
    assert_eq!(of(&t, &s), None);
    let mut t = download();
    (t.finished, t.state, t.down_bps) = (true, StateName::Seeding, 0);
    assert_eq!(of(&t, &s), None);
    // The first seconds without a byte.
    let mut t = download();
    (t.down_bps, t.stalled_secs) = (0, 20);
    assert_eq!(of(&t, &s), None);
}

#[test]
fn the_queue_tells_the_place_and_how_many_run() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::Ru);
    let mut s = snap();
    s.settings.max_active_downloads = 3;
    s.torrents = vec![download(), download(), download()];
    let mut t = download();
    (t.state, t.down_bps) = (StateName::Queued, 0);
    let at = |place, s: &Snapshot| why(&t, s, &World { place, ..world() }).unwrap();
    let w = at(Some(1), &s);
    assert_eq!(w, Why::Queue { ahead: Some(0), at_once: 3, all: false });
    assert_eq!(w.text(), "Следующая в очереди. Одновременно качаются 3.");
    assert_eq!(w.act(), Some(Act::StartNow));
    assert_eq!(at(Some(4), &s).text(), "Ждёт в очереди, перед ней 3. Одновременно качаются 3.");
    assert!(at(None, &s).text().starts_with("Ждёт своей очереди."));
    // There is a place among the downloads: the limit of all torrents holds it.
    s.torrents.truncate(1);
    s.settings.share.max_active_torrents = Some(5);
    assert_eq!(at(Some(1), &s), Why::Queue { ahead: Some(0), at_once: 5, all: true });
    set_lang(Lang::En);
    assert_eq!(at(Some(2), &s).text(), "Waiting in the queue, 1 before it. 5 torrents run at once.");
}

#[test]
fn a_limit_is_named_by_whose_it_is() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let mut s = snap();
    let mut t = download();
    // Its own.
    t.down_limit_kib = Some(500);
    t.down_bps = 490 * 1024;
    assert_eq!(of(&t, &s), Some(Why::Limit { kib: 500, of: Cap::Own }));
    assert_eq!(of(&t, &s).unwrap().act(), Some(Act::OwnLimit));
    // Far from it, the limit holds nothing.
    t.down_bps = 300 * 1024;
    assert_eq!(of(&t, &s), None);
    // Its category's, unless it has one of its own.
    s.settings.categories = vec![crate::api::Category::new("Films", None)];
    s.settings.categories[0].rules.down_limit_kib = Some(1024);
    t.category = Some("Films".into());
    (t.down_limit_kib, t.down_bps) = (Some(4096), 1000 * 1024);
    assert_eq!(of(&t, &s), None, "its own is another");
    t.down_limit_kib = None;
    let w = of(&t, &s).unwrap();
    assert_eq!(w, Why::Limit { kib: 1024, of: Cap::Category("Films".into()) });
    assert_eq!(w.text(), "Held by the limit of the category “Films”: 1\u{a0}MB/\u{feff}s.");
    // The limit of all of them: it is what they get together that counts.
    let mut t = download();
    t.down_bps = 700 * 1024;
    s.settings.download_limit_kib = Some(2048);
    s.down_bps = 1200 * 1024;
    assert_eq!(of(&t, &s), None);
    s.down_bps = 2000 * 1024;
    assert_eq!(of(&t, &s), Some(Why::Limit { kib: 2048, of: Cap::Common }));
    // The schedule's hours put it there.
    s.settings.schedule_now = Some(ScheduleNow { normal: (None, None), until: Some("08:00".into()) });
    let w = of(&t, &s).unwrap();
    assert_eq!(w, Why::Limit { kib: 2048, of: Cap::Schedule(Some("08:00".into())) });
    assert!(w.text().ends_with("until 08:00."), "{}", w.text());
    // The same limit outside those hours is the person's own.
    s.settings.schedule_now = Some(ScheduleNow { normal: (None, Some(2048)), until: None });
    assert_eq!(of(&t, &s), Some(Why::Limit { kib: 2048, of: Cap::Common }));
    // Quiet mode.
    s.settings.speed_mode = SpeedMode::Quiet;
    s.settings.alt.down_kib = Some(1024);
    s.down_bps = 1020 * 1024;
    let w = of(&t, &s).unwrap();
    assert_eq!((&w, w.act()), (&Why::Limit { kib: 1024, of: Cap::Quiet }, Some(Act::FullSpeed)));
    // Quiet mode without a limit of its own for downloads leaves the common one.
    s.settings.alt.down_kib = None;
    s.down_bps = 2000 * 1024;
    assert_eq!(of(&t, &s), Some(Why::Limit { kib: 2048, of: Cap::Common }));
}

#[test]
fn what_stopped_it_is_told_and_goes_on_by_its_button() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let mut s = snap();
    let mut t = download();
    (t.state, t.down_bps) = (StateName::Paused, 0);
    t.folder = "D:\\Films\\A".into();
    t.paused_with_all = true;
    assert_eq!(of(&t, &s), Some(Why::PausedAll));
    t.paused_with_all = false;
    t.pause_reason = Some(PauseReason::Session);
    assert_eq!(of(&t, &s).and_then(|w| w.act()), Some(Act::ResumeSession));
    t.pause_reason = Some(PauseReason::DiskGuard);
    let w = of(&t, &s).unwrap();
    assert_eq!(w, Why::LowDisk { disk: "D:".into(), gb: 2 });
    assert_eq!(w.act(), Some(Act::MoveFiles));
    t.pause_reason = None;
    // The session that did not start, and the one that only starts.
    t.state = StateName::WaitingNetwork;
    s.intake_link = IntakeLink::Starting { reason: String::new() };
    assert_eq!(of(&t, &s), None, "the state says it");
    s.intake_link = IntakeLink::Error {
        reason: "Could not start the download session: port 6881 is in use".into(),
    };
    let w = of(&t, &s).unwrap();
    assert!(w.text().starts_with("The network did not start: port 6881"), "{}", w.text());
    assert_eq!(w.act(), Some(Act::NetworkSettings));
}

#[test]
fn a_check_comes_before_the_download() {
    let mut s = snap();
    s.settings.behaviour.max_checking = 3;
    let mut t = download();
    (t.state, t.down_bps) = (StateName::Checking, 0);
    t.check_fraction = Some(0.3);
    assert_eq!(of(&t, &s), Some(Why::Checking));
    t.check_fraction = None;
    assert_eq!(of(&t, &s), Some(Why::CheckWaits { at_once: 3 }));
}

#[test]
fn a_swarm_without_all_of_it_and_one_with_nobody() {
    let s = snap();
    let mut t = download();
    t.seeders = Some(0);
    t.availability = Some(0.87);
    t.lone_pieces = Some(12);
    let w = of(&t, &s).unwrap();
    assert_eq!(w, Why::Mark(Mark::WontFinish { have: 0.87 }));
    assert_eq!(w.act(), Some(Act::FindAnother));
    assert!(w.grave(&t));
    // Nobody connected: what the trackers say decides the words and the button.
    let mut t = download();
    peers(&mut t, 0);
    (t.down_bps, t.stalled_secs) = (0, 90);
    let w = of(&t, &s).unwrap();
    assert!(!w.grave(&t), "the list marks it only after half an hour");
    assert_eq!(w.act(), Some(Act::AskTrackers), "there are seeds, and none is connected");
    t.seeders = Some(0);
    assert_eq!(of(&t, &s).unwrap().act(), Some(Act::FindAnother));
    t.trackers = vec![tracker(Some("timed out"))];
    assert_eq!(of(&t, &s).unwrap().act(), Some(Act::AskTrackers));
    t.trackers.clear();
    assert_eq!(of(&t, &s).unwrap().act(), None);
    // Peers that send nothing.
    let mut t = download();
    (t.down_bps, t.stalled_secs) = (0, 90);
    let w = of(&t, &s).unwrap();
    assert!(matches!(w, Why::Mark(Mark::Stands { alone: false, .. })));
    assert_eq!(w.act(), None);
}

#[test]
fn the_first_minutes_are_a_search() {
    let mut s = snap();
    let mut t = download();
    peers(&mut t, 0);
    (t.down_bps, t.running_secs, t.stalled_secs) = (0, 30, 30);
    s.settings.intake_dht = true;
    assert_eq!(of(&t, &s), Some(Why::Searching { dht: true }));
    // A private one asks its trackers alone.
    t.private = true;
    assert_eq!(of(&t, &s), Some(Why::Searching { dht: false }));
    // Trackers that all failed are no search any more.
    t.trackers = vec![tracker(Some("timed out"))];
    t.stalled_secs = 61;
    assert!(matches!(of(&t, &s), Some(Why::Mark(Mark::Stands { .. }))));
}

#[test]
fn a_port_nobody_reaches_is_named_only_when_it_may_be_the_cause() {
    let mut s = snap();
    s.intake_reach = IntakeReach { incoming: 0, up_since_unix: Some(NOW - 2400) };
    let unreached = Why::Unreached { secs: 2400, port: Some(6881) };
    assert_eq!(of(&download(), &s), None, "it is fast all the same");
    let mut slow = download();
    slow.down_bps = 50 * 1024;
    assert_eq!(of(&slow, &s), Some(unreached.clone()));
    // Nearly done: no cause is worth a word.
    slow.progress_bytes = slow.selected_bytes - 1_000_000;
    assert_eq!(of(&slow, &s), None);
    // Seeds nobody is connected to.
    let mut alone = download();
    peers(&mut alone, 0);
    (alone.down_bps, alone.stalled_secs, alone.seeders) = (0, 120, Some(12));
    assert_eq!(of(&alone, &s), Some(unreached));
    // No seeds at all: the port is not why.
    alone.seeders = Some(0);
    assert!(matches!(of(&alone, &s), Some(Why::Mark(Mark::Stands { .. }))));
    alone.seeders = Some(12);
    // Somebody came in, the session is young, or a proxy stands between.
    let quiet = |s: &Snapshot| matches!(of(&alone, s), Some(Why::Mark(_)));
    s.intake_reach.incoming = 1;
    assert!(quiet(&s));
    s.intake_reach = IntakeReach { incoming: 0, up_since_unix: Some(NOW - 600) };
    assert!(quiet(&s));
    s.intake_reach.up_since_unix = Some(NOW - 2400);
    s.settings.intake_proxy = Some("socks5://p:1080".into());
    assert!(quiet(&s));
}

#[test]
fn a_disk_that_is_behind_is_named_before_the_port() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::Ru);
    let mut s = snap();
    s.intake_reach = IntakeReach { incoming: 0, up_since_unix: Some(NOW - 2400) };
    let mut t = download();
    t.down_bps = 100 * 1024;
    let at = |ms| why(&t, &s, &World { disk_wait_ms: Some(ms), ..world() }).unwrap();
    assert_eq!(at(400).text(), "Диск не успевает: каждая запись ждёт 0,4\u{a0}с.");
    assert!(matches!(at(100), Why::Unreached { .. }));
    set_lang(Lang::En);
}

/// Two causes at once: the one that can be helped is named.
#[test]
fn of_two_causes_the_one_that_can_be_helped() {
    let s = snap();
    let mut t = download();
    // One seed, and its own limit: the limit is the person's to take off.
    (t.seeders, t.down_limit_kib, t.down_bps) = (Some(1), Some(100), 100 * 1024);
    assert!(matches!(of(&t, &s), Some(Why::Limit { .. })));
    // One seed, and silent trackers that can be asked again.
    t.down_limit_kib = None;
    t.trackers = vec![Tracker { last_ok_secs: Some(7200), ..tracker(Some("timed out")) }];
    assert!(matches!(of(&t, &s), Some(Why::Mark(Mark::Silent { .. }))));
    // Fast: the list's mark is what the panel explains.
    t.down_bps = 3_000_000;
    assert!(matches!(of(&t, &s), Some(Why::Mark(Mark::Few { .. }))));
}

/// The list and the details never disagree: what is marked there is explained here.
#[test]
fn every_mark_of_the_list_is_explained() {
    for scenario in [Scenario::Unwell, Scenario::Slow, Scenario::Troubles] {
        let demo = DemoBackend::without_clock(DemoOptions { scenario, ..Default::default() });
        let s = futures::FutureExt::now_or_never(demo.snapshot()).unwrap().unwrap();
        for t in s.torrents.iter().filter(|t| mark::mark(t).is_some()) {
            let w = World { now: crate::model::unix_now(), ..world() };
            assert!(why(t, &s, &w).is_some(), "{}", t.name);
        }
    }
}

#[test]
fn a_figure_that_swings_does_not_make_the_line_blink() {
    let t0 = Instant::now();
    let s = |n| t0 + Duration::from_secs(n);
    let limit = |kib| Some(Why::Limit { kib, of: Cap::Own });
    let mut st = Steady::default();
    // The torrent just picked has its answer at once.
    assert_eq!(st.settle("a", limit(500), s(0)), limit(500));
    // Under the limit for a moment: it stays; longer: it goes.
    assert_eq!(st.settle("a", None, s(1)), limit(500));
    assert_eq!(st.settle("a", limit(500), s(2)), limit(500));
    assert_eq!(st.settle("a", None, s(3)), limit(500));
    assert_eq!(st.settle("a", None, s(12)), limit(500));
    assert_eq!(st.settle("a", None, s(13)), None);
    // It comes back after it has held for five seconds.
    assert_eq!(st.settle("a", limit(500), s(20)), None);
    assert_eq!(st.settle("a", limit(500), s(25)), limit(500));
    // The figure of the same cause is new at once.
    assert_eq!(st.settle("a", limit(600), s(26)), limit(600));
    // A state is told at once, and is over at once.
    let queue = Some(Why::Queue { ahead: Some(0), at_once: 3, all: false });
    assert_eq!(st.settle("a", queue.clone(), s(27)), queue);
    assert_eq!(st.settle("a", None, s(28)), None);
    // Another torrent begins anew.
    assert_eq!(st.settle("b", limit(100), s(29)), limit(100));
}

#[test]
fn every_cause_has_words_a_sign_and_no_dash() {
    let _g = TEST_LOCK.lock();
    let stands = |alone, trackers, seeders, private| {
        Why::Mark(Mark::Stands { secs: 7200, alone, seeders, trackers, private })
    };
    let mut all = vec![
        Why::NoNetwork("port in use".into()),
        Why::PausedAll,
        Why::PausedSession,
        Why::LowDisk { disk: "D:".into(), gb: 2 },
        Why::Checking,
        Why::CheckWaits { at_once: 1 },
        Why::Searching { dht: true },
        Why::Searching { dht: false },
        Why::Disk { ms: 1300 },
        Why::Unreached { secs: 2400, port: Some(6881) },
        Why::Unreached { secs: 2400, port: None },
        Why::Mark(Mark::WontFinish { have: 0.5 }),
        Why::Mark(Mark::Silent { secs: None, private: true }),
        Why::Mark(Mark::Silent { secs: None, private: false }),
        Why::Mark(Mark::Few { seeders: Some(1), copies: Some(1.2) }),
        stands(false, Trackers::Answer, None, false),
    ];
    for of in [Cap::Own, Cap::Category("X".into()), Cap::Common, Cap::Quiet, Cap::Schedule(None)] {
        all.push(Why::Limit { kib: 500, of });
    }
    for trackers in [Trackers::None, Trackers::Asking, Trackers::Silent, Trackers::Answer] {
        for (seeders, private) in [(None, false), (Some(0), true), (Some(3), false)] {
            all.push(stands(true, trackers, seeders, private));
        }
    }
    for lang in [Lang::Ru, Lang::En] {
        set_lang(lang);
        for w in &all {
            let text = w.text();
            assert!(text.ends_with('.') && !text.contains('—') && !text.contains("  "), "{text}");
            assert!(crate::icons::find(&format!("icons/{}.svg", w.icon())).is_some(), "{}", w.icon());
            if lang == Lang::En {
                assert!(!text.chars().any(|c| ('а'..='я').contains(&c)), "{text}");
            }
        }
    }
    set_lang(Lang::En);
}
