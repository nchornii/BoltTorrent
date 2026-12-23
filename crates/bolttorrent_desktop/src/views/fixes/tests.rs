use super::*;
use super::found::{Facts, collect};
use super::view::{loudest, place};
use crate::{
    api::{
        Backend as _, Tracker,
        demo::{DemoBackend, DemoOptions},
    },
    i18n::{Lang, TEST_LOCK, set_lang},
    views::list::sort::tests::torrent as a_torrent,
};

const NOW: u64 = 1_800_000_000;

fn snap(torrents: Vec<Torrent>) -> Snapshot {
    let demo = DemoBackend::without_clock(DemoOptions::default());
    let mut s = futures::FutureExt::now_or_never(demo.snapshot())
        .expect("the demo answers at once")
        .unwrap();
    s.torrents = torrents;
    s.air_reach.up_since_unix = Some(NOW - 7200);
    s
}

fn read(s: &Snapshot, events: &[EngineEvent], needs_adapter: bool) -> Vec<Fix> {
    collect(&Facts {
        snap: s,
        events,
        now: NOW,
        run: NOW - 7200,
        needs_adapter,
        air: true,
        guard_gb: 5,
        free: &HashMap::new(),
    })
}

fn event(ago: u64, kind: EventKind, text: &str, hash: Option<&str>) -> EngineEvent {
    EngineEvent {
        id: 0,
        at_unix: NOW - ago,
        kind,
        info_hash: hash.map(str::to_owned),
        name: None,
        text: text.into(),
        scope: None,
        hidden: false,
    }
}

fn tracker(host: &str, error: Option<&str>, ok: Option<u64>) -> Tracker {
    Tracker {
        host: host.into(),
        seeders: None,
        leechers: None,
        last_ok_secs: ok,
        next_announce_secs: None,
        error: error.map(str::to_owned),
        contacted: true,
        updating: false,
        warning: None,
        sent_peers: None,
    }
}

fn broken(hash: &str, kind: Kind, error: &str) -> Torrent {
    let mut t = a_torrent(hash, kind, StateName::Error);
    t.error = Some(error.into());
    t.folder = "D:\\Downloads\\x".into();
    t
}

fn keys(list: &[Fix]) -> Vec<&str> {
    list.iter().map(|x| x.key.as_str()).collect()
}

fn acts(x: &Fix) -> Vec<&Act> {
    x.acts.iter().map(|b| &b.act).collect()
}

#[test]
fn nothing_wrong_is_an_empty_list() {
    let _g = TEST_LOCK.lock();
    let s = snap(vec![a_torrent("a", Kind::Air, StateName::Seeding)]);
    assert!(read(&s, &[], false).is_empty());
}

#[test]
fn a_missing_adapter_is_red_unless_none_was_ever_chosen() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::Ru);
    let mut s = snap(Vec::new());
    s.link = Link::Waiting {
        reason: "Adapter \"TorrentVPN\" not found".into(),
        adapter: "TorrentVPN".into(),
    };
    let lost = [event(720, EventKind::AdapterLost, "", None)];
    let list = read(&s, &lost, false);
    assert_eq!(keys(&list), ["adapter"]);
    assert!(list[0].red);
    assert!(
        list[0].text.starts_with("Эфир стоит 12\u{a0}мин."),
        "{}",
        list[0].text
    );
    assert_eq!(acts(&list[0]), [&Act::PickAdapter]);
    assert!(
        read(&s, &lost, true).is_empty(),
        "the first-run bar says it"
    );
    set_lang(Lang::En);
}

/// The adapter was lost three days ago and came back; today BoltTorrent started before the
/// VPN. Air has not stood for three days.
#[test]
fn an_old_loss_does_not_tell_how_long_air_stands_now() {
    let _g = TEST_LOCK.lock();
    let mut s = snap(Vec::new());
    s.link = Link::Waiting {
        reason: "Adapter \"VPN\" not found".into(),
        adapter: "VPN".into(),
    };
    let was = [
        event(3 * 86_400 - 60, EventKind::AdapterBack, "", None),
        event(3 * 86_400, EventKind::AdapterLost, "", None),
    ];
    let list = read(&s, &was, false);
    assert!(list[0].text.starts_with("Air has stopped."), "{}", list[0].text);
    assert_eq!(list[0].when, None);
}

/// One tracker of a big list goes silent: the tally is made at every draw of the title bar.
#[test]
fn a_silent_tracker_of_twenty_thousand_torrents_is_counted_at_once() {
    let _g = TEST_LOCK.lock();
    let list = (0..20_000)
        .map(|i| {
            let mut t = a_torrent("a", Kind::Air, StateName::Seeding);
            t.info_hash = format!("{i:040x}");
            t.trackers = vec![tracker("bt.example.org", Some("timed out"), Some(7200))];
            t
        })
        .collect();
    let s = snap(list);
    let t = std::time::Instant::now();
    let found = read(&s, &[], false);
    let took = t.elapsed();
    println!("20000 torrents, one silent tracker: {took:?}");
    assert_eq!(keys(&found), ["tracker-Air-bt.example.org"]);
    assert!(took < std::time::Duration::from_secs(2), "{took:?}");
}

#[test]
fn a_moved_port_counts_only_while_nobody_comes_in() {
    let _g = TEST_LOCK.lock();
    let mut s = snap(Vec::new());
    s.link = Link::Up {
        adapter: "VPN".into(),
        address: "10.8.0.6".into(),
        listen_port: Some(50122),
    };
    s.settings.air_port_lost = Some(51413);
    s.air_reach.incoming = 0;
    s.air_reach.up_since_unix = Some(NOW - 14 * 60);
    assert!(read(&s, &[], false).is_empty(), "too early to tell");
    s.air_reach.up_since_unix = Some(NOW - 15 * 60);
    let list = read(&s, &[], false);
    assert_eq!(keys(&list), ["air-port"]);
    assert!(!list[0].red, "Air goes on: amber");
    assert_eq!(acts(&list[0]), [&Act::RestorePort(Kind::Air)]);
    s.air_reach.incoming = 1;
    assert!(read(&s, &[], false).is_empty(), "they do come in");

    // Intake's matters only when the router does not follow it by itself.
    s.intake_link = IntakeLink::Up {
        listen_port: Some(50000),
    };
    s.settings.intake_port_lost = Some(6881);
    s.settings.intake_upnp = true;
    assert!(read(&s, &[], false).is_empty());
    s.settings.intake_upnp = false;
    assert_eq!(keys(&read(&s, &[], false)), ["intake-port"]);
}

#[test]
fn intakes_session_offers_a_port_only_when_the_port_is_to_blame() {
    let _g = TEST_LOCK.lock();
    let mut s = snap(Vec::new());
    let mut with = |reason: &str| {
        s.intake_link = IntakeLink::Error {
            reason: format!("Could not start the download session: {reason}"),
        };
        let list = read(&s, &[], false);
        assert_eq!(keys(&list), ["intake-session"]);
        assert!(list[0].red && list[0].net == Kind::Intake);
        list[0].acts[0].act.clone()
    };
    assert_eq!(
        with("Could not open a free TCP and UDP port"),
        Act::FreePort(51413)
    );
    assert_eq!(with("Adapter \"Wi-Fi\" not found"), Act::NetworkSettings);
}

#[test]
fn a_silent_tracker_counts_after_half_an_hour() {
    let _g = TEST_LOCK.lock();
    let with = |ok: Option<u64>, other: Option<&str>, events: &[EngineEvent]| {
        let mut t = a_torrent("a", Kind::Air, StateName::Seeding);
        t.trackers = vec![
            tracker("dead.example", Some("timed out"), ok),
            tracker("ok.example", other, Some(10)),
        ];
        let mut b = a_torrent("b", Kind::Air, StateName::Seeding);
        b.trackers = t.trackers.clone();
        read(&snap(vec![t, b]), events, false)
    };
    assert!(
        with(Some(1700), None, &[]).is_empty(),
        "one time-out is nothing"
    );
    let list = with(Some(1800), None, &[]);
    assert_eq!(keys(&list), ["tracker-Air-dead.example"]);
    assert!(!list[0].red, "the others answer: amber");
    let both = vec!["a".to_owned(), "b".to_owned()];
    assert_eq!(
        acts(&list[0]),
        [
            &Act::RemoveTracker("dead.example".into(), both.clone()),
            &Act::AskTrackers(both)
        ]
    );
    assert_eq!(list[0].hash, None, "it is about two torrents");
    // Never answered in this run: as soon as the first tries are over.
    assert_eq!(with(None, None, &[]).len(), 1);
    let at = |ago| {
        let text = "dead.example · timed out";
        [event(ago, EventKind::TrackerError, text, Some("a"))]
    };
    assert!(
        with(None, None, &at(60)).is_empty(),
        "it has only just started"
    );
    assert_eq!(with(None, None, &at(600)).len(), 1);
    // No one else answers: red, and the other silent one is not long enough silent.
    let list = with(Some(4000), Some("timed out"), &[]);
    assert_eq!(list.len(), 1);
    assert!(list[0].red);
    let both = vec!["a".to_owned(), "b".to_owned()];
    assert_eq!(
        acts(&list[0]),
        [&Act::AskTrackers(both)],
        "the last one they have is not offered to be removed"
    );
}

#[test]
fn each_error_of_a_torrent_names_its_own_way_out() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::Ru);
    let one = |t: Torrent| {
        let list = read(&snap(vec![t]), &[], false);
        assert_eq!(list.len(), 1);
        assert!(list[0].red);
        assert!(list[0].hash.is_some());
        list.into_iter().next().unwrap()
    };
    let gone = "The files do not match the torrent: verified 2147483648 of 2576980377 bytes (83.3%). This torrent is set to seed only. Choose the folder";
    let x = one(broken("a", Kind::Air, gone));
    assert_eq!(acts(&x), [&Act::Mend("a".into()), &Act::Check("a".into())]);
    assert_eq!(x.acts[0].label, "Указать папку с файлами…");
    assert_eq!(x.acts[0].tone, Tone::Main);
    assert_eq!(
        x.text,
        "Сверено 2,0\u{a0}ГБ из 2,4\u{a0}ГБ. Укажите папку с полными исходными файлами"
    );
    for code in if cfg!(windows) { [112, 39] } else { [112, 28] } {
        let mut t = broken(
            "b",
            Kind::Intake,
            &format!("write failed (os error {code})"),
        );
        t.selected_bytes = 3 << 30;
        t.progress_bytes = 1 << 30;
        let x = one(t);
        assert!(x.title.ends_with("на диске D: нет места"), "{}", x.title);
        assert_eq!(x.text, "Нужно ещё 2,0\u{a0}ГБ");
        assert_eq!(
            acts(&x),
            [
                &Act::FreeSpace("D:".into()),
                &Act::MoveFiles("b".into()),
            ]
        );
        assert_eq!((x.acts[0].tone, x.acts[1].tone), (Tone::Main, Tone::Plain));
    }
    for code in if cfg!(windows) { [5, 32, 21] } else { [13, 16, 6] } {
        let x = one(broken(
            "c",
            Kind::Intake,
            &format!("read failed (os error {code})"),
        ));
        assert_eq!(
            acts(&x),
            [
                &Act::Reveal("D:\\Downloads\\x".into()),
                &Act::Check("c".into())
            ],
            "{code}"
        );
    }
    let moved = "2 of 3 files are not in D:\\dl. Put them back and check again, choose the folder they are in, or download them again";
    let x = one(broken("e", Kind::Intake, moved));
    assert_eq!(
        acts(&x),
        [
            &Act::Mend("e".into()),
            &Act::Check("e".into()),
            &Act::Again("e".into())
        ],
        "files moved by hand: the folder they are in now comes first, downloading them last"
    );
    assert_eq!(x.acts[0].label, "Указать папку с файлами…");
    let x = one(broken("d", Kind::Intake, "something else"));
    assert_eq!(acts(&x), [&Act::Check("d".into())]);
    set_lang(Lang::En);
}

#[test]
fn the_disk_guard_is_one_amber_line_a_disk() {
    let _g = TEST_LOCK.lock();
    let held = |h: &str, folder: &str| {
        let mut t = a_torrent(h, Kind::Intake, StateName::Paused);
        t.pause_reason = Some(PauseReason::DiskGuard);
        t.folder = folder.into();
        t
    };
    let mut by_hand = a_torrent("m", Kind::Intake, StateName::Paused);
    by_hand.pause_reason = Some(PauseReason::Manual);
    let s = snap(vec![
        held("a", "D:\\a"),
        held("b", "d:\\b"),
        held("c", "E:\\c"),
        by_hand,
    ]);
    let list = read(&s, &[], false);
    assert_eq!(keys(&list), ["guard-D:", "guard-E:"]);
    assert!(list.iter().all(|x| !x.red));
    assert_eq!(list[0].hash, None);
    assert_eq!(list[1].hash.as_deref(), Some("c"));
}

#[test]
fn air_comes_first_and_red_before_amber() {
    let _g = TEST_LOCK.lock();
    let mut quiet = a_torrent("q", Kind::Air, StateName::Seeding);
    quiet.trackers = vec![
        tracker("dead.example", Some("timed out"), Some(9000)),
        tracker("ok.example", None, Some(5)),
    ];
    let s = snap(vec![
        broken("i", Kind::Intake, "x"),
        quiet,
        broken("a", Kind::Air, "x"),
    ]);
    assert_eq!(
        keys(&read(&s, &[], false)),
        ["torrent-a", "tracker-Air-dead.example", "torrent-i"]
    );
}

/// Of all the buttons in the list one is bright.
#[test]
fn the_first_way_out_is_the_bright_one() {
    let list = read(
        &snap(vec![
            broken("a", Kind::Intake, "The files do not match the torrent: verified 1 of 2 bytes"),
            broken("b", Kind::Intake, "The files do not match the torrent: verified 1 of 2 bytes"),
        ]),
        &[],
        false,
    );
    assert_eq!((list.len(), loudest(&list)), (2, Some(0)));
    let mut quiet = list;
    quiet[0].acts.retain(|a| a.tone != Tone::Main);
    assert_eq!(loudest(&quiet), Some(1), "one without a main way out leaves it to the next");
    assert_eq!(loudest(&[]), None);
}

/// All folders of one disk are one disk; a drive somebody plugged in goes by its place.
#[cfg(target_os = "linux")]
#[test]
fn a_disk_on_linux_is_where_it_is_mounted() {
    assert_eq!(disk_of("/usr/share/a"), "/");
    assert_eq!(disk_of("/usr/share/a"), disk_of("/usr/lib/b"));
    assert_eq!(disk_of("/run/media/ann/My Stick/Films/New"), "/run/media/ann/My Stick");
}

#[test]
fn the_list_never_leaves_the_window() {
    // Tablo: under the badge, its right edge on the badge's.
    let (x, y, w, h) = place(Look::Tablo, (900., 8., 950., 36.), 1200., 820.);
    assert_eq!((x, y, w), (480., 42., 470.));
    assert_eq!(y + h, 812.);
    // A badge near the left edge of a narrow window.
    assert_eq!(place(Look::Tablo, (200., 8., 250., 36.), 960., 640.).0, 8.);
    assert_eq!(
        place(Look::Tablo, (200., 8., 250., 36.), 400., 640.).2,
        384.
    );
    // Classic: on the status bar, from the badge's left edge.
    let (x, up, _, h) = place(Look::Classic, (12., 795., 90., 815.), 1200., 820.);
    assert_eq!((x, up), (12., 31.));
    assert_eq!(820. - up - h, 8.);
}
