use super::*;
use bolttorrent_core::{AirReach, store::{DayHours, DayPeak}};

fn day(date: &str, up: u64, down: u64) -> (String, DayTotals) {
    (
        date.to_owned(),
        DayTotals {
            up,
            down,
            ..DayTotals::default()
        },
    )
}

fn inputs(now: &str) -> Inputs {
    let now = chrono::NaiveDateTime::parse_from_str(now, "%Y-%m-%d %H:%M").unwrap();
    Inputs {
        now: Local.from_local_datetime(&now).single().unwrap(),
        days: Vec::new(),
        archive: DailyArchive::default(),
        events: Vec::new(),
        feeds: 0,
        rules: 0,
        indexers: 0,
        schedule: false,
    }
}

fn torrent(hash: &str, size: u64, up: u64) -> TorrentRow {
    TorrentRow {
        record: bolttorrent_core::TorrentRecord {
            info_hash: hash.to_owned(),
            ..Default::default()
        }
        .into(),
        kind: Kind::Air,
        state: SeedState::Seeding,
        total_bytes: size,
        selected_bytes: size,
        uploaded_bytes: up,
        ..Default::default()
    }
}

fn earned(book: &Book) -> Vec<Award> {
    book.states()
        .into_iter()
        .filter(|s| s.earned())
        .map(|s| s.award)
        .collect()
}

#[test]
fn the_catalogue_is_in_the_order_of_the_awards() {
    for (i, r) in RULES.iter().enumerate() {
        assert_eq!(r.award as usize, i, "{:?}", r.award);
        assert_eq!(Award::from_key(r.key), Some(r.award));
        assert!(r.target > 0);
    }
    let keys: std::collections::HashSet<_> = RULES.iter().map(|r| r.key).collect();
    assert_eq!(keys.len(), RULES.len());
    let metrics: std::collections::HashSet<_> = Metric::ALL.iter().map(|m| m.key()).collect();
    assert_eq!(metrics.len(), Metric::ALL.len());
    for g in AwardGroup::ALL {
        assert!(RULES.iter().any(|r| r.group == g), "{g:?} is empty");
    }
    // Every metric some rule reads.
    for m in Metric::ALL {
        assert!(RULES.iter().any(|r| r.metric == m), "{m:?} is unused");
    }
}

#[test]
fn thresholds_are_exact_and_an_award_is_earned_once() {
    let mut book = Book::default();
    let mut f = Facts::default();
    f.set(Metric::Uploaded, 100 * GIB - 1);
    f.set(Metric::Streak, 7);
    assert_eq!(
        book.update(&f, 1_000, false, |_| None),
        vec![Award::Streak7]
    );
    f.set(Metric::Uploaded, 100 * GIB);
    assert_eq!(book.update(&f, 2_000, false, |_| None), vec![Award::Up100G]);
    // Earned stays earned with its first date, and a lower value never takes progress back.
    f.set(Metric::Uploaded, 0);
    assert!(book.update(&f, 3_000, false, |_| None).is_empty());
    let s = &book.states()[Award::Up100G as usize];
    assert_eq!((s.earned_unix, s.past, s.seen), (Some(2_000), false, false));
    assert_eq!(s.value, 100 * GIB);
    assert_eq!(book.states()[Award::Up1T as usize].value, 100 * GIB);
    assert!(book.states()[Award::Up1T as usize].fraction() < 0.1);
}

#[test]
fn the_past_takes_the_date_the_history_gives() {
    let mut book = Book::default();
    let mut f = Facts::default();
    f.set(Metric::Streak, 30);
    let new = book.update(&f, 5_000, true, |a| (a == Award::Streak7).then_some(1_000));
    assert_eq!(new, vec![Award::Streak7, Award::Streak30]);
    let s = book.states();
    assert_eq!(s[Award::Streak7 as usize].earned_unix, Some(1_000));
    assert_eq!(s[Award::Streak30 as usize].earned_unix, Some(5_000));
    assert!(s[Award::Streak30 as usize].past);
    assert!(book.mark_seen(&[Award::Streak7]));
    assert!(!book.mark_seen(&[Award::Streak7, Award::Up1T]));
    assert!(book.states()[Award::Streak7 as usize].seen);
}

#[test]
fn a_removed_torrent_keeps_what_it_gave() {
    let mut book = Book::default();
    let gb = GIB;
    assert!(book.track(
        Observed {
            hash: "aaaaaaaaaaaaaaaaaaaaaaaa",
            size: gb,
            up: 6 * gb,
            added: 1,
            downloaded: false,
            seeding: true,
            seeders: Some(4),
        },
        0,
    ));
    book.update(&Facts::default(), 1, false, |_| None);
    // Gone from the list: the copies and the best ratio stay.
    let mut f = Facts::default();
    let new = book.update(&f, 2, false, |_| None);
    assert!(new.is_empty());
    let e = earned(&book);
    assert!(e.contains(&Award::FirstCopy));
    assert!(e.contains(&Award::Ratio5));
    assert!(!e.contains(&Award::Ratio10));
    assert_eq!(book.states()[Award::Copies10 as usize].value, 600);
    // Another torrent adds its copies to the sum.
    book.track(
        Observed {
            hash: "bbbbbbbbbbbbbbbbbbbbbbbb",
            size: gb,
            up: 4 * gb,
            added: 1,
            downloaded: false,
            seeding: true,
            seeders: None,
        },
        0,
    );
    f.set(Metric::Uploaded, 10 * gb);
    assert!(
        book.update(&f, 3, false, |_| None)
            .contains(&Award::Copies10)
    );
}

#[test]
fn a_copy_stays_as_big_as_it_was_and_every_time_in_the_list_counts() {
    let mut book = Book::default();
    let mut t = Observed {
        hash: "eeeeeeeeeeeeeeee",
        size: 10 * GIB,
        up: 10 * GIB,
        added: 100,
        downloaded: false,
        seeding: true,
        seeders: None,
    };
    book.track(t, 0);
    // all but one file unticked: still one copy, not ten
    t.size = GIB;
    book.track(t, 0);
    let copies = |book: &mut Book| {
        book.update(&Facts::default(), 1, false, |_| None);
        book.states()[Award::Copies10 as usize].value
    };
    assert_eq!(copies(&mut book), 100);
    // a list restored from a little earlier is the same time in the list
    t.up = 9 * GIB;
    book.track(t, 0);
    assert_eq!(copies(&mut book), 100);
    // removed and added again: what it gives now is on top
    (t.added, t.up) = (200, 0);
    book.track(t, 0);
    t.up = 5 * GIB;
    book.track(t, 0);
    assert_eq!(copies(&mut book), 150);
    // a file of 2.1.0 knows only the sum
    let text = r#"{"torrents": {"eeeeeeeeeeeeeeee": {"size": 10737418240, "up": 21474836480}}}"#;
    let mut old: Book = serde_json::from_str(text).unwrap();
    old.track(t, 0);
    assert_eq!(copies(&mut old), 200);
}

#[test]
fn rescue_and_last_seed_need_a_lonely_torrent() {
    let mut book = Book::default();
    let mut t = Observed {
        hash: "cccccccccccccccc",
        size: 100,
        up: 99,
        added: 1,
        downloaded: false,
        seeding: true,
        seeders: Some(1),
    };
    book.track(t, 60);
    book.update(&Facts::default(), 1, false, |_| None);
    assert!(!earned(&book).contains(&Award::Rescuer));
    t.up = 100;
    t.seeders = Some(2);
    book.track(t, 60);
    book.update(&Facts::default(), 2, false, |_| None);
    assert!(!earned(&book).contains(&Award::Rescuer));
    t.seeders = Some(0);
    for _ in 0..(DAY / 60) {
        book.track(t, 60);
    }
    let new = book.update(&Facts::default(), 3, false, |_| None);
    assert!(new.contains(&Award::Rescuer));
    assert!(new.contains(&Award::LastSeed));
}

#[test]
fn measures_the_snapshot_the_journal_and_the_nights() {
    let mut book = Book::default();
    let mut inp = inputs("2026-01-01 02:30");
    inp.archive.add_day("2025-01-01", 5 * GIB, 0);
    inp.days = vec![day("2025-12-30", GIB, 2 * GIB), day("2025-12-31", GIB, 0)];
    inp.days.push(day("2026-01-01", GIB, 0));
    inp.days[1].1.peak = Some(DayPeak {
        bytes_per_sec: 120 * MIB,
        at_unix: noon("2025-12-31").unwrap() - 9 * 3600,
        kind: Kind::Air,
    });
    inp.events.push(Event {
        at_unix: 10,
        kind: EventKind::DownloadDone,
        scope: Some(Kind::Intake),
        info_hash: Some("dddddddddddddddddddd".into()),
        name: None,
        text: String::new(),
        hidden: false,
    });
    inp.feeds = 1;
    inp.rules = 1;
    let mut snap = Snapshot::empty("");
    snap.total_up_speed_bps = 1;
    let mut t = torrent("eeeeeeeeeeeeeeeeeeee", 100, 250);
    t.peers_connected = 30;
    t.tags = vec!["linux".into()];
    snap.torrents.push(t);
    snap.air_reach = AirReach {
        incoming: 3,
        private_address: true,
        up_since_unix: Some(0),
        ..AirReach::default()
    };
    let (f, changed) = measure(&mut book, &snap, &inp, 0);
    assert!(changed);
    assert_eq!(f.get(Metric::Uploaded), 8 * GIB);
    assert_eq!(f.get(Metric::Downloaded), 2 * GIB);
    assert_eq!(f.get(Metric::Streak), 3);
    assert_eq!(f.get(Metric::Age), 365);
    assert_eq!(f.get(Metric::NewYear), 1);
    assert_eq!(f.get(Metric::PeakSpeed), 120 * MIB);
    assert_eq!(f.get(Metric::Peers), 30);
    assert_eq!(f.get(Metric::Incoming), 3);
    assert_eq!(f.get(Metric::Labels), 1);
    assert_eq!(f.get(Metric::Rss), 2);
    // The link is not up: no uptime.
    assert_eq!(f.get(Metric::AirUptime), 0);
    // 03:00 on Air the 31st, and the upload going on now at 02:30.
    assert_eq!(book.nights, 2);
    let new = book.update(&f, inp.now_unix(), false, |_| None);
    for a in [
        Award::FirstCopy,
        Award::Ratio2,
        Award::FirstDownload,
        Award::FirstIncoming,
        Award::Crowd25,
        Award::Veteran,
        Award::Feeds,
        Award::Order,
        Award::NightShift,
        Award::Lightspeed,
        Award::NewYear,
    ] {
        assert!(new.contains(&a), "{a:?} not earned");
    }
    assert!(!new.contains(&Award::Streak7));
    // The same night again counts once.
    let (_, changed) = measure(&mut book, &snap, &inp, 0);
    assert!(!changed);
    assert_eq!(book.nights, 2);
}

#[test]
fn the_history_dates_the_first_run() {
    let mut inp = inputs("2026-03-01 12:00");
    inp.archive.add_day("2025-01-01", 60 * GIB, 0);
    inp.days = vec![
        day("2026-02-01", 30 * GIB, 0),
        day("2026-02-02", 30 * GIB, 0),
    ];
    let snap = Snapshot::empty("");
    assert_eq!(
        date_of(Award::Up100G, &snap, &inp),
        noon("2026-02-02"),
        "60 + 30 + 30 GB crosses 100 GB on the second day"
    );
    assert_eq!(date_of(Award::Up1T, &snap, &inp), None);
    assert_eq!(date_of(Award::Veteran, &snap, &inp), noon("2026-01-01"));
    assert_eq!(date_of(Award::Hush, &snap, &inp), None);
}

fn date(text: &str) -> NaiveDate {
    parse_day(text).unwrap()
}

/// What one day with this upload, hour by hour, brings.
fn feats(date_: &str, up: [u64; 24]) -> Vec<Metric> {
    let d = DayTotals {
        up: up.iter().sum(),
        hours: Some(DayHours {
            up,
            ..DayHours::default()
        }),
        ..DayTotals::default()
    };
    day_feats(date(date_), &d)
        .into_iter()
        .filter_map(|(m, has)| has.then_some(m))
        .collect()
}

#[test]
fn some_days_are_feats() {
    let noon_only = std::array::from_fn(|h| u64::from(h == 12));
    assert_eq!(feats("2026-01-01", noon_only), [Metric::NewYear]);
    assert_eq!(feats("2028-02-29", noon_only), [Metric::LeapDay]);
    assert_eq!(feats("2026-02-13", noon_only), [Metric::Friday13]);
    assert_eq!(feats("2026-01-13", noon_only), [], "a Tuesday");
    assert_eq!(feats("2026-02-13", [0; 24]), [], "nothing given");
    // All 24 hours, or all but one.
    assert_eq!(feats("2026-06-10", [5; 24]), [Metric::AllDay]);
    assert_eq!(feats("2026-06-10", std::array::from_fn(|h| u64::from(h != 7))), []);
}

#[test]
fn the_full_moon_is_where_the_almanac_has_it() {
    let at = |text: &str| {
        let t = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap();
        t.and_utc().timestamp() as u64
    };
    for full in [
        "2024-08-19 18:26",
        "2025-01-13 22:27",
        "2026-01-03 10:03",
        "2026-12-24 01:28",
    ] {
        assert!(from_full_moon(at(full)) < 0.1, "{full}: {}", from_full_moon(at(full)));
    }
    // A new moon is as far from it as it gets.
    assert!(from_full_moon(at("2026-01-18 19:52")) > 13.5);
    let small_hours = std::array::from_fn(|h| u64::from(h == 3));
    assert_eq!(feats("2026-12-24", small_hours), [Metric::FullMoon]);
    assert_eq!(feats("2026-12-28", small_hours), []);
    let evening = std::array::from_fn(|h| u64::from(h == 20));
    assert_eq!(feats("2026-12-24", evening), [], "not at night");
    // One moon a month: one or two nights of it.
    let nights = (0..354)
        .filter(|i| full_moon_night(date("2026-01-01") + chrono::Days::new(*i)))
        .count();
    assert!((12..=25).contains(&nights), "{nights}");
}

/// An Intake download finished `took` seconds after it was added.
fn download(hash: &str, size: u64, added: u64, took: u64) -> TorrentRow {
    TorrentRow {
        kind: Kind::Intake,
        finished: true,
        downloaded_bytes: size,
        added_unix: added,
        finished_unix: Some(added + took),
        ..torrent(hash, size, 0)
    }
}

/// The award keys that a snapshot earns.
fn earns(rows: Vec<TorrentRow>, inp: &Inputs) -> Vec<Award> {
    let mut book = Book::default();
    let mut snap = Snapshot::empty("");
    snap.torrents = rows;
    let (f, _) = measure(&mut book, &snap, inp, 0);
    book.update(&f, inp.now_unix(), false, |_| None)
}

#[test]
fn downloads_bring_their_feats() {
    let inp = inputs("2026-06-15 18:00");
    let noon = noon("2026-06-10").unwrap();
    let big = 200 * MIB;
    let first = Award::FirstDownload;
    let got = |rows| earns(rows, &inp);
    assert_eq!(got(vec![download("a", big, noon, 59)]), [first, Award::Sprint]);
    assert_eq!(got(vec![download("a", big, noon, 60)]), [first]);
    assert_eq!(got(vec![download("a", 5 * MIB, noon, 5)]), [first], "too small");
    // Nearly all of it was on the disk already.
    let mut half = download("a", 4 * GIB, noon, 30);
    half.downloaded_bytes = big;
    assert_eq!(got(vec![half]), [first]);
    assert_eq!(
        got(vec![download("a", big, noon - 12 * 3600 - 300, 330)]),
        [first, Award::Midnight]
    );
    assert_eq!(
        got(vec![download("a", big, noon - 31 * DAY, 31 * DAY)]),
        [first, Award::Patience]
    );
    assert_eq!(got(vec![download("a", WHALE, noon, 9000)]), [first, Award::Whale]);
    // Ten on one day; nine and one on the next are not.
    let many = |last: u64| {
        (0..10u64)
            .map(|i| {
                let later = if i == 9 { last } else { 0 };
                download(&format!("{i:016}"), big, noon + i * 60 + later, 900)
            })
            .collect::<Vec<_>>()
    };
    assert!(got(many(0)).contains(&Award::BigCatch));
    assert!(!got(many(DAY)).contains(&Award::BigCatch));
}

#[test]
fn a_small_copy_and_a_year_with_one_torrent() {
    let inp = inputs("2026-06-15 18:00");
    let year = inp.now_unix() - 365 * DAY;
    let mut t = torrent("aaaaaaaaaaaaaaaa", MIB - 1, MIB - 1);
    t.added_unix = year + 60;
    assert_eq!(earns(vec![t.clone()], &inp), [Award::FirstCopy, Award::Ant]);
    t.added_unix = year;
    assert!(earns(vec![t.clone()], &inp).contains(&Award::Faithful));
    t.state = SeedState::Paused;
    assert!(!earns(vec![t.clone()], &inp).contains(&Award::Faithful));
    // Whole since a week: the year runs from there.
    t.state = SeedState::Seeding;
    t.finished_unix = Some(inp.now_unix() - 7 * DAY);
    assert!(!earns(vec![t], &inp).contains(&Award::Faithful));
}

#[test]
fn the_balance_is_the_day_one_overtakes_the_other() {
    let mut inp = inputs("2026-06-15 18:00");
    inp.archive.add_day("2026-05-01", 2 * GIB, 30 * GIB);
    inp.days = vec![
        day("2026-06-01", 10 * GIB, 0),
        day("2026-06-02", 30 * GIB, GIB),
        day("2026-06-03", 90 * GIB, 0),
    ];
    assert_eq!(balanced_on(&inp), Some("2026-06-02"));
    let snap = Snapshot::empty("");
    assert_eq!(date_of(Award::Balance, &snap, &inp), noon("2026-06-02"));
    // Always ahead: never the same.
    inp.archive.up = 99 * GIB;
    assert_eq!(balanced_on(&inp), None);
    // Small numbers cross by chance.
    inp.archive = DailyArchive::default();
    inp.days = vec![day("2026-06-01", 1, GIB), day("2026-06-02", 5 * GIB, GIB)];
    assert_eq!(balanced_on(&inp), None);
}

#[test]
fn an_anniversary_comes_once_a_year() {
    let first = date("2024-02-29");
    assert!(!is_anniversary(first, first), "the first day itself");
    assert!(is_anniversary(first, date("2025-02-28")));
    assert!(!is_anniversary(first, date("2025-03-01")));
    assert!(is_anniversary(first, date("2028-02-29")));
    assert!(!is_anniversary(first, date("2028-02-28")));
    assert!(is_anniversary(date("2025-12-18"), date("2026-12-18")));
}

/// An update brings new awards: what the history already shows of them is the past (one
/// toast), and only the first time. The old ones go on as they were.
#[test]
fn new_awards_count_the_history_once() {
    let text = r#"{"earned":{"streak_7":{"at":5,"seen":true}},"best":{"uploaded":1},"nights":100}"#;
    let mut book: Book = serde_json::from_str(text).unwrap();
    assert!(book.behind());
    let mut f = Facts::default();
    f.set(Metric::Uploaded, 800 * GIB);
    f.set(Metric::Streak, 30);
    f.set(Metric::Age, 800);
    let new = book.update(&f, 9_000, false, |a| (a == Award::Jackpot).then_some(700));
    let s = book.states();
    let of = |a: Award| (s[a as usize].earned_unix, s[a as usize].past);
    assert_eq!(of(Award::Streak7), (Some(5), false));
    assert_eq!(of(Award::Streak30), (Some(9_000), false), "an old award is news");
    assert_eq!(of(Award::Jackpot), (Some(700), true));
    assert_eq!(of(Award::Veteran2), (Some(9_000), true));
    assert_eq!(of(Award::Night100), (Some(9_000), true));
    assert!(new.contains(&Award::Veteran2) && !book.behind());
    // From now on a new award is news like any other.
    f.set(Metric::Age, 3 * 365);
    assert_eq!(book.update(&f, 9_500, false, |_| Some(1)), [Award::Veteran3]);
    let s = &book.states()[Award::Veteran3 as usize];
    assert_eq!((s.earned_unix, s.past), (Some(9_500), false));
}

fn services(data: &Path) -> crate::Services {
    use bolttorrent_core::{Config, Engine, SystemProbe};
    let config = Config {
        data_dir: Some(data.into()),
        ..Config::default()
    };
    let rt = tokio::runtime::Handle::current();
    let probe = Arc::new(SystemProbe::new(config.interface.clone()));
    let engine = Arc::new(Engine::start_offline(config, probe, rt.clone()).unwrap());
    crate::Services::new(
        engine,
        rt,
        &data.join("config.toml"),
        crate::Logging::install("info"),
        crate::RunMode::Check,
    )
}

#[tokio::test]
async fn the_first_run_counts_the_history_once() {
    let data = tempfile::tempdir().unwrap();
    let s = services(data.path());
    s.set_indexers(vec![crate::Indexer {
        name: "Jackett".into(),
        url: "http://127.0.0.1:9117/api".into(),
        api_key: String::new(),
        enabled: true,
    }])
    .unwrap();
    let list = s.achievements();
    assert_eq!(list.len(), RULES.len());
    let seeker = &list[Award::Seeker as usize];
    assert!(seeker.earned() && seeker.past && !seeker.seen);
    assert!(data.path().join("achievements.json").exists());
    s.achievements_seen(&[Award::Seeker]).unwrap();
    s.shutdown().await;

    // The next start remembers it, greeted, and counts nothing as the past any more.
    let again = services(data.path());
    let list = again.achievements();
    let seeker = &list[Award::Seeker as usize];
    assert!(seeker.earned() && seeker.past && seeker.seen);
    assert!(!again.state.achievements.inner.lock().fresh);
    again.shutdown().await;
}

#[test]
fn the_file_loads_old_and_new_shapes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("achievements.json");
    // An older file with fewer fields and a newer one's unknown award: both kept.
    std::fs::write(
        &path,
        r#"{"earned":{"streak_7":{"at":5},"from_the_future":{"at":9,"seen":true}},"nights":2}"#,
    )
    .unwrap();
    let ach = Achievements::load(dir.path());
    assert!(!ach.inner.lock().fresh);
    let s = ach.states();
    assert_eq!(s[Award::Streak7 as usize].earned_unix, Some(5));
    assert!(!s[Award::Streak7 as usize].seen);
    assert_eq!(s[Award::NightShift as usize].earned_unix, None);
    {
        let mut inner = ach.inner.lock();
        inner.book.update(&Facts::default(), 50, false, |_| None);
        inner.dirty = true;
    }
    ach.flush();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("from_the_future"));
    let again = Achievements::load(dir.path());
    assert_eq!(
        again.states()[Award::NightShift as usize].earned_unix,
        Some(50)
    );
    assert!(
        Achievements::load(&dir.path().join("none"))
            .inner
            .lock()
            .fresh
    );
}
