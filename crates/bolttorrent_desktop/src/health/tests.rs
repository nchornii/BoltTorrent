use crate::i18n::Lang;
use super::*;
use crate::{
    api::{
        Backend as _, Torrent, Tracker,
        demo::{DemoBackend, DemoOptions},
    },
    views::list::sort::tests::torrent,
};

const NOW: u64 = 1_765_800_000;

fn snap() -> Snapshot {
    let demo = DemoBackend::without_clock(DemoOptions::default());
    let mut s = futures::FutureExt::now_or_never(demo.snapshot())
        .expect("the demo answers at once")
        .unwrap();
    s.torrents = vec![torrent("a", Kind::Air, StateName::Seeding)];
    s.air_reach.up_since_unix = Some(NOW - 2820);
    s.air_reach.incoming = 0;
    s.air_reach.private_address = true;
    s.air_reach.hours = [None; 24];
    s
}

fn ev(at: u64, kind: EventKind, text: &str) -> EngineEvent {
    EngineEvent {
        id: 0,
        at_unix: at,
        kind,
        info_hash: None,
        name: None,
        text: text.into(),
        scope: Some(Kind::Air),
        hidden: false,
    }
}

fn health(s: &Snapshot, events: &[EngineEvent]) -> Health {
    Health::of(&Input {
        s,
        events,
        stats: None,
        needs_adapter: false,
        paused: false,
        now: NOW,
    })
}

fn check<'a>(h: &'a Health, key: &str) -> &'a Check {
    h.checks.iter().find(|c| c.key == key).unwrap()
}

fn dead(t: &mut Torrent, host: &str, error: bool) {
    t.trackers.push(Tracker {
        host: host.into(),
        seeders: None,
        leechers: None,
        last_ok_secs: (!error).then_some(60),
        next_announce_secs: None,
        error: error.then(|| "timed out".to_owned()),
        contacted: true,
        updating: false,
        warning: None,
        sent_peers: None,
    });
}

#[test]
fn the_verdict_names_the_worst_thing() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::Ru);
    let of = |s: &Snapshot| {
        let v = health(s, &[]).verdict;
        (v.level, v.title)
    };
    let mut s = snap();
    let (level, title) = of(&s);
    assert_eq!((level, title.as_str()), (Level::Red, "К Эфиру никто не подключается"));
    // The port moved: the likely reason is said.
    s.link = Link::Up {
        adapter: "TorrentVPN".into(),
        address: "10.8.0.6".into(),
        listen_port: Some(50122),
    };
    s.settings.air_port_lost = Some(51413);
    let h = health(&s, &[]);
    assert_eq!(h.verdict.title, "Пиры не могут подключиться к Эфиру");
    assert!(h.verdict.text.contains("старый порт 51413, а Эфир слушает 50122"));
    assert!(h.unreached);
    assert_eq!(check(&h, "port").parts[0].acts, [Act::RestorePort(51413)]);
    assert_eq!(check(&h, "port").state, State::Bad);
    // A few minutes after a start nothing is certain.
    s.air_reach.up_since_unix = Some(NOW - 200);
    assert_eq!(of(&s), (Level::Amber, "Порт Эфира сменился".into()));
    s.settings.air_port_lost = None;
    assert_eq!(of(&s), (Level::Calm, "Эфир недавно запущен".into()));
    // Someone came in: all is well.
    s.air_reach.incoming = 3;
    assert_eq!(of(&s), (Level::Calm, "С Эфиром всё в порядке".into()));
    // A dead tracker the torrents can do without does not spoil it; the only one does.
    dead(&mut s.torrents[0], "dead.example", true);
    assert_eq!(of(&s), (Level::Amber, "Трекеры не отвечают".into()));
    // Its only tracker is never taken away.
    let h = health(&s, &[]);
    assert!(matches!(check(&h, "trackers").parts[0].acts[..], [Act::AskAgain(_)]));
    dead(&mut s.torrents[0], "ok.example", false);
    assert_eq!(of(&s).0, Level::Calm);
    let h = health(&s, &[]);
    assert_eq!(check(&h, "trackers").state, State::Warn);
    assert_eq!(check(&h, "trackers").value, "1 из 2 отвечает");
    assert_eq!(check(&h, "trackers").parts[0].acts.len(), 2);
    // Nothing seeds.
    s.torrents[0].state = StateName::Checking;
    assert_eq!(of(&s), (Level::Calm, "Идёт проверка файлов".into()));
    s.torrents[0].state = StateName::Paused;
    assert_eq!(of(&s), (Level::Amber, "Эфир на паузе".into()));
    s.torrents[0].state = StateName::Error;
    assert_eq!(of(&s), (Level::Amber, "Сейчас ничего не раздаётся".into()));
    // One paused by hand does not hide the one that broke.
    let mut other = s.torrents[0].clone();
    other.info_hash = "other".into();
    other.state = StateName::Paused;
    s.torrents.push(other);
    assert_eq!(of(&s), (Level::Amber, "Сейчас ничего не раздаётся".into()));
    s.torrents.pop();
    s.torrents.clear();
    assert_eq!(of(&s), (Level::Calm, "Раздавать пока нечего".into()));
    // Without the adapter the rest does not matter.
    s.link = Link::Waiting {
        reason: "Adapter \"TorrentVPN\" not found".into(),
        adapter: "TorrentVPN".into(),
    };
    let h = health(&s, &[ev(NOW - 300, EventKind::AdapterLost, "Adapter \"TorrentVPN\" not found")]);
    assert_eq!(h.verdict.title, "Эфир стоит: адаптера нет");
    assert!(h.verdict.text.contains("уже 5\u{a0}мин"), "{}", h.verdict.text);
    assert_eq!(check(&h, "adapter").state, State::Bad);
    assert_eq!(check(&h, "port").state, State::Idle);
    crate::i18n::set_lang(Lang::En);
}

/// Another VPN got the name: nothing is guessed, both are named, and the answer is one press.
#[test]
fn another_vpn_under_the_name_is_a_question() {
    let vpn = |ip: [u8; 4], connection: &str| KnownVpn {
        name: "tun0".into(),
        ipv4: Some(ip.into()),
        ipv6: None,
        wireguard: false,
        connection: Some(connection.into()),
    };
    let mut s = snap();
    s.link = Link::Waiting {
        reason: "Adapter \"tun0\" is another VPN than before".into(),
        adapter: "tun0".into(),
    };
    let now = vpn([172, 16, 4, 9], "Work");
    s.air_question = Some(VpnQuestion { was: vpn([10, 8, 0, 6], "Mullvad"), now: now.clone() });
    let h = health(&s, &[]);
    assert_eq!(h.verdict.level, Level::Red);
    for part in ["10.8.0.6 (Mullvad)", "172.16.4.9 (Work)"] {
        assert!(h.verdict.text.contains(part), "{}", h.verdict.text);
    }
    assert_eq!(check(&h, "adapter").parts[0].acts, [Act::AllowVpn(now), Act::PickAdapter]);
}

/// The system's own answers go past the VPN: the health says so, and hands over the cure.
#[test]
fn a_missing_rule_is_said_with_its_command() {
    let mut s = snap();
    s.air_reach.incoming = 3;
    s.link = Link::Up {
        adapter: "wg0".into(),
        address: "10.2.0.2, fd00:2::2".into(),
        listen_port: Some(51413),
    };
    assert_eq!(health(&s, &[]).verdict.level, Level::Calm);
    assert_eq!(check(&health(&s, &[]), "protection").state, State::Ok);
    s.air_reach.answers_past = true;
    let h = health(&s, &[]);
    assert_eq!(h.verdict.level, Level::Amber);
    let c = check(&h, "protection");
    assert_eq!((c.state, c.parts.len()), (State::Warn, 2));
    let cure = "sudo sh -c 'ip route replace default dev wg0 table 51820 && ip rule add from 10.2.0.2 table 51820'";
    assert_eq!(c.parts[1].acts, [Act::CopyCommand(cure.into())]);
}

#[test]
fn long_silence_after_visitors_is_amber() {
    let mut s = snap();
    s.air_reach.incoming = 40;
    s.air_reach.up_since_unix = Some(NOW - 20 * HOUR);
    let full = |incoming| Some(AirHour { incoming, up_secs: 3600 });
    s.air_reach.hours = [full(5); 24];
    assert_eq!(health(&s, &[]).verdict.level, Level::Calm);
    for h in &mut s.air_reach.hours[17..] {
        *h = full(0);
    }
    assert_eq!(health(&s, &[]).verdict.level, Level::Amber);
    // Hours nobody counted are not silence.
    s.air_reach.hours[20] = None;
    assert_eq!(health(&s, &[]).verdict.level, Level::Calm);
}

#[test]
fn losses_pair_with_returns_and_say_what_is_not_known() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::Ru);
    let s = snap();
    use EventKind::*;
    // Newest first, as the engine keeps them; the change and the return share a second.
    let t = NOW - 2825;
    let events = [
        ev(t + 5, PortFallback, "Air port 51413 is reserved or in use. Using port 50122."),
        ev(t + 5, AdapterBack, "Adapter available again"),
        ev(t, AdapterLost, "Adapter address changed"),
        ev(NOW - 15000 + 40, AdapterBack, "Adapter available again"),
        ev(NOW - 15000, AdapterLost, "Adapter \"TorrentVPN\" not found"),
        // BoltTorrent was closed while it was gone.
        ev(NOW - 40000, AdapterLost, "Adapter \"TorrentVPN\" not found"),
        ev(NOW - 200_000, AdapterLost, "Adapter \"TorrentVPN\" not found"),
    ];
    let l = losses(&events, &s);
    assert_eq!(l.len(), 4);
    assert_eq!((l[3].moved, l[3].secs()), (true, Some(5)));
    assert_eq!((l[2].moved, l[2].secs()), (false, Some(40)));
    assert_eq!((l[1].back, l[1].gone), (None, false));
    let h = health(&s, &events);
    let c = check(&h, "protection");
    assert_eq!(c.value, "3 раза за сутки");
    assert!(c.parts[0].text.contains("на 40\u{a0}с, в\u{a0}"), "{}", c.parts[0].text);
    assert!(c.parts[0].text.ends_with("мимо VPN раздача не шла"));
    assert_eq!(h.day.losses, 3);
    assert_eq!(h.day.gaps.len(), 3);
    // The address and the port changed together: one sign, the graver one, two lines.
    let last = h.day.signs.last().unwrap();
    assert_eq!((last.1, last.2.len()), (MOVED, 2));
    assert_eq!(h.story.len(), STORY);
    assert!(h.story.iter().any(|l| l.text == "Адаптер сменил адрес: Эфир перезапущен за 5\u{a0}с"));
    // None in a day.
    let h = health(&s, &events[6..]);
    assert_eq!(check(&h, "protection").value, "не понадобилась");
    crate::i18n::set_lang(Lang::En);
}

#[test]
fn a_dead_tracker_is_told_once() {
    let s = snap();
    let events: Vec<EngineEvent> = (0..9)
        .map(|i| ev(NOW - i * 1800, EventKind::TrackerError, "t.example · timed out"))
        .collect();
    let h = health(&s, &events);
    assert_eq!(h.story.len(), 1);
    assert_eq!(h.story[0].at, NOW);
}

#[test]
fn hours_without_data_are_not_zeros() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    let mut s = snap();
    s.air_reach.up_since_unix = Some(NOW - 100);
    s.torrents[0].up_hours = vec![0; 24];
    s.torrents[0].up_hours[10] = 5 << 20;
    s.air_reach.hours[21] = Some(AirHour::default());
    s.air_reach.hours[22] = Some(AirHour { incoming: 4, up_secs: 900 });
    s.air_reach.hours[23] = Some(AirHour { incoming: 0, up_secs: 90 });
    let d = health(&s, &[]).day;
    assert_eq!(d.hours[0].run, Run::Unknown);
    assert_eq!(d.hours[10].run, Run::Up, "it sent something then");
    assert_eq!((d.hours[21].run, d.hours[22].run, d.hours[23].run), (Run::Down, Run::Up, Run::Up));
    assert!(hour_tip(&d.hours[0], Row::In).contains("no data"));
    assert!(hour_tip(&d.hours[10], Row::In).contains("no data"));
    assert!(hour_tip(&d.hours[10], Row::Up).ends_with("5.0\u{a0}MB sent"));
    assert!(hour_tip(&d.hours[21], Row::In).contains("not running"));
    assert!(hour_tip(&d.hours[22], Row::In).ends_with("4 peers came in"));
    assert!(hour_tip(&d.hours[23], Row::In).ends_with("0 peers came in"));
    assert!(d.now_x > 22.9 / 24. && d.now_x <= 1.);
}

#[test]
fn what_came_in_before_the_restart_is_told() {
    let mut s = snap();
    let up_at = (s.air_reach.up_since_unix.unwrap() / HOUR + 23 - NOW / HOUR) as usize;
    s.air_reach.hours[up_at - 1] = Some(AirHour { incoming: 37, up_secs: 3600 });
    let h = health(&s, &[]);
    assert!(check(&h, "incoming").parts[0].text.contains("37"));
    assert_eq!(check(&h, "incoming").state, State::Bad);
    s.air_reach.hours[up_at - 1] = None;
    assert!(!check(&health(&s, &[]), "incoming").parts[0].text.contains("37"));
}
