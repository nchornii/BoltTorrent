use super::*;

/// A download of the tests: its swarm without us, and whether it runs.
#[derive(Debug, Clone)]
struct Seed {
    hash: String,
    swarm: Option<Swarm>,
    running: bool,
    idle_secs: u64,
}

fn seed(hash: &str, swarm: Option<(u32, u32)>) -> Seed {
    Seed {
        hash: hash.to_owned(),
        swarm: swarm.map(|(seeders, leechers)| Swarm { seeders, leechers }),
        running: false,
        idle_secs: 0,
    }
}

fn settings(interval_mins: u32, min_active_mins: u32) -> RotationSettings {
    RotationSettings {
        enabled: true,
        interval_mins,
        min_active_mins,
    }
}

fn mins(m: u64) -> Duration {
    Duration::from_secs(m * 60)
}

fn order(rot: &mut Rotation, seeds: &[Seed], s: &RotationSettings, places: u32, now: Instant) -> Vec<usize> {
    let candidates: Vec<Candidate> = seeds
        .iter()
        .map(|c| Candidate {
            hash: &c.hash,
            running: c.running,
            seeding_secs: 0,
            idle_secs: c.idle_secs,
        })
        .collect();
    rot.order(&candidates, s, places, now, |i| seeds[i].swarm)
}

/// One tick as the engine makes it; the ones that run after it, in the order of their places.
fn tick(rot: &mut Rotation, seeds: &mut [Seed], s: &RotationSettings, places: u32, now: Instant) -> Vec<String> {
    let order = order(rot, seeds, s, places, now);
    let holders: Vec<String> = order
        .iter()
        .take(places as usize)
        .map(|&i| seeds[i].hash.clone())
        .collect();
    let running: HashSet<&String> = holders.iter().collect();
    for c in seeds.iter_mut() {
        c.running = running.contains(&c.hash);
    }
    rot.settle(holders.iter().map(String::as_str), now);
    holders
}

fn names(seeds: &[Seed], order: Vec<usize>) -> Vec<&str> {
    order.into_iter().map(|i| seeds[i].hash.as_str()).collect()
}

/// The issue's own example: one place and (4, 2), (1, 10), (0, 0). The second wins; a change of
/// demand within the minimum time does not take its place; after it, at the next reckoning, the
/// first wins.
#[test]
fn the_rarest_wins_and_keeps_its_place_for_the_minimum_time() {
    let t0 = Instant::now();
    let (mut rot, s) = (Rotation::default(), settings(5, 15));
    let mut seeds = vec![seed("a", Some((4, 2))), seed("b", Some((1, 10))), seed("c", Some((0, 0)))];
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0), ["b"]);
    seeds[1].swarm = Some(Swarm { seeders: 8, leechers: 1 });
    seeds[0].swarm = Some(Swarm { seeders: 1, leechers: 30 });
    for m in [1, 6, 11, 14] {
        assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(m)), ["b"], "{m} min");
    }
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(16)), ["a"]);
}

#[test]
fn the_order_waits_for_its_interval() {
    let t0 = Instant::now();
    let (mut rot, s) = (Rotation::default(), settings(10, 1));
    let mut seeds = vec![seed("a", Some((5, 5))), seed("b", Some((5, 1)))];
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0), ["a"]);
    seeds[1].swarm = Some(Swarm { seeders: 0, leechers: 30 });
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(5)), ["a"]);
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(10)), ["b"]);
    // New settings do not wait for it.
    seeds[0].swarm = Some(Swarm { seeders: 0, leechers: 90 });
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(12)), ["b"]);
    rot.reset();
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(12)), ["a"]);
}

#[test]
fn the_needs_are_ordered_starved_wanted_unknown_unwanted() {
    let seeds = vec![
        seed("unwanted-few", Some((1, 0))),
        seed("unknown", None),
        seed("wanted-3", Some((3, 1))),
        seed("unwanted-none", Some((0, 0))),
        seed("starved-2", Some((0, 2))),
        seed("wanted-half", Some((1, 2))),
        seed("starved-9", Some((0, 9))),
        // As rare as wanted-half, more peers waiting: first of the two.
        seed("wanted-half-big", Some((2, 4))),
        seed("huge", Some((u32::MAX, u32::MAX - 1))),
        seed("huge-rarer", Some((u32::MAX - 1, u32::MAX))),
        Seed { idle_secs: 9999, running: true, ..seed("took-nothing", Some((0, 5))) },
    ];
    // The minimum time of the one that runs is over: it is no matter of protection.
    let mut rot = Rotation {
        since: Some(HashMap::new()),
        ..Default::default()
    };
    let got = order(&mut rot, &seeds, &settings(5, 15), 1, Instant::now());
    let want = [
        "starved-9",
        "starved-2",
        "wanted-half-big",
        "wanted-half",
        "huge-rarer",
        "huge",
        "wanted-3",
        "unknown",
        "took-nothing",
        "unwanted-none",
        "unwanted-few",
    ];
    assert_eq!(names(&seeds, got), want);
}

/// Between equal ones the one that runs goes on, and so it does against one a little rarer; of
/// two that wait, the one that seeded longest ago is first, then the queue's order.
#[test]
fn small_differences_do_not_change_hands() {
    let t0 = Instant::now();
    let (mut rot, s) = (Rotation::default(), settings(1, 1));
    let mut seeds = vec![seed("a", Some((20, 20))), seed("b", Some((20, 20))), seed("c", Some((20, 20)))];
    for m in 0..5 {
        assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(m)), ["a"]);
    }
    seeds[1].swarm = Some(Swarm { seeders: 20, leechers: 26 });
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(5)), ["a"], "a quarter more");
    seeds[1].swarm = Some(Swarm { seeders: 20, leechers: 29 });
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(6)), ["b"], "clearly more");
    // The numbers of small swarms jump by one or two: that is nothing yet.
    let mut rot = Rotation::default();
    let mut seeds = vec![seed("a", Some((0, 1))), seed("b", Some((0, 1)))];
    tick(&mut rot, &mut seeds, &s, 1, t0);
    for m in 1..9u32 {
        seeds[1].swarm = Some(Swarm { seeders: 0, leechers: 1 + m % 3 });
        assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(m.into())), ["a"]);
    }
    // a stops for good (a pause): of those that wait, c has never seeded, b did.
    let mut rot = Rotation::default();
    let mut seeds = vec![seed("b", Some((2, 2))), seed("c", Some((2, 2)))];
    tick(&mut rot, &mut seeds[..1], &s, 1, t0);
    seeds[0].running = false;
    rot.settle([], t0);
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(2)), ["c"]);
}

#[test]
fn a_seed_nobody_takes_from_gives_its_place_up_for_a_while() {
    let t0 = Instant::now();
    let (mut rot, s) = (Rotation::default(), settings(15, 30));
    // The tracker counts a peer that leaves some files out as waiting.
    let mut seeds = vec![seed("stuck", Some((0, 1))), seed("wanted", Some((9, 3)))];
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0), ["stuck"]);
    seeds[0].idle_secs = 1801;
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(31)), ["wanted"]);
    for m in [60, 180, 350] {
        assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(m)), ["wanted"], "{m} min");
    }
    // Six hours later it is tried again.
    assert_eq!(tick(&mut rot, &mut seeds, &s, 1, t0 + mins(370)), ["stuck"]);
}

/// A quarter of the places goes round the downloads nothing is known of, so none of them waits
/// for ever, and the wanted ones keep the rest.
#[test]
fn unknown_ones_get_a_quarter_of_the_places_in_turn() {
    for (places, waits) in [(1u32, 6u32), (2, 6), (4, 6), (8, 20)] {
        let t0 = Instant::now();
        let (mut rot, s) = (Rotation::default(), settings(15, 30));
        let mut seeds: Vec<Seed> = (0..20u32).map(|i| seed(&format!("w{i}"), Some((1, 90 - i)))).collect();
        seeds.extend((0..waits).map(|i| seed(&format!("u{i}"), None)));
        let mut had: HashSet<String> = HashSet::new();
        let (mut lent, mut all) = (0, 0);
        for m in 0..24 * 60 {
            let now = t0 + mins(m);
            let holders = tick(&mut rot, &mut seeds, &s, places, now);
            assert_eq!(holders.len(), places as usize);
            all += holders.len();
            let unknown: Vec<String> = holders.into_iter().filter(|h| h.starts_with('u')).collect();
            lent += unknown.len();
            had.extend(unknown);
        }
        assert_eq!(had.len(), waits as usize, "{places} places: {had:?}");
        let share = lent as f64 / all as f64;
        assert!((0.12..=0.26).contains(&share), "{places} places: {share}");
    }
}

#[test]
fn a_newcomer_is_placed_by_its_own_numbers() {
    let t0 = Instant::now();
    let (mut rot, s) = (Rotation::default(), settings(30, 5));
    let mut seeds = vec![seed("a", Some((3, 1))), seed("b", Some((1, 9)))];
    assert_eq!(tick(&mut rot, &mut seeds, &s, 2, t0), ["b", "a"]);
    seeds.push(seed("worse", Some((9, 1))));
    assert_eq!(tick(&mut rot, &mut seeds, &s, 2, t0 + mins(6)), ["b", "a"]);
    seeds.push(seed("better", Some((0, 5))));
    assert_eq!(tick(&mut rot, &mut seeds, &s, 2, t0 + mins(7)), ["better", "b"]);
}

/// What ran before the rotation was turned on has had its time; at a start of the program the
/// ones that had the places keep them, for the minimum time and while the trackers are asked.
#[test]
fn a_start_goes_on_with_the_seeds_that_ran() {
    let t0 = Instant::now();
    let s = settings(15, 30);
    let seeds = [seed("queue-first", Some((0, 9))), seed("ran", Some((5, 1)))];
    let of = |seeding_secs| {
        [0, 1].map(|i| Candidate {
            hash: &seeds[i].hash,
            running: i == 1,
            seeding_secs,
            idle_secs: 0,
        })
    };
    let mut rot = Rotation::default();
    assert_eq!(rot.as_they_are(&of(0), t0), [1, 0]);
    rot.settle(["ran"], t0);
    assert!(rot.due(&s, t0));
    assert_eq!(rot.order(&of(60), &s, 1, t0 + mins(1), |i| seeds[i].swarm), [1, 0]);
    assert_eq!(rot.order(&of(60), &s, 1, t0 + mins(31), |i| seeds[i].swarm), [0, 1]);
    let mut rot = Rotation::default();
    let hours = 7200;
    if t0.checked_sub(Duration::from_secs(hours)).is_some() {
        assert_eq!(rot.order(&of(hours), &s, 1, t0, |i| seeds[i].swarm), [0, 1]);
    }
}

#[test]
fn a_smaller_cap_leaves_the_places_to_the_rarest() {
    let t0 = Instant::now();
    let (mut rot, s) = (Rotation::default(), settings(15, 30));
    let mut seeds: Vec<Seed> = (0..6u32).map(|i| seed(&format!("{i}"), Some((6 - i, 6)))).collect();
    assert_eq!(tick(&mut rot, &mut seeds, &s, 4, t0), ["5", "4", "3", "2"]);
    assert_eq!(tick(&mut rot, &mut seeds, &s, 2, t0 + mins(1)), ["5", "4"]);
}

#[test]
fn the_swarm_is_the_one_of_the_tracker_that_knows_most_of_it() {
    let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let report = |seeders, leechers, ago: u64, announced| SwarmReport {
        seeders,
        leechers,
        at: now - Duration::from_secs(ago),
        announced,
    };
    let of = |reports: &[SwarmReport], finished| {
        swarm_of(reports.iter().copied(), finished, now).map(|s| (s.seeders, s.leechers))
    };
    // Whole answers, never the seeds of one with the peers of another.
    let two = [report(50, 1, 60, false), report(2, 7, 30, false)];
    assert_eq!(of(&two, None), Some((50, 1)));
    // One much older than the newest is left out, and one older than six hours is nothing.
    assert_eq!(of(&[report(50, 1, 3700, false), report(2, 7, 30, false)], None), Some((2, 7)));
    assert_eq!(of(&[report(50, 1, 3700, false)], None), Some((50, 1)));
    assert_eq!(of(&[report(50, 1, 6 * 3600 + 1, false)], None), None);
    assert_eq!(of(&[], None), None);
    // We are one of the seeds in an answer to our announce as a seed, and only there.
    let done = 1_800_000_000 - 100;
    assert_eq!(of(&[report(3, 4, 50, true)], Some(done)), Some((2, 4)));
    assert_eq!(of(&[report(3, 4, 150, true)], Some(done)), Some((3, 4)));
    assert_eq!(of(&[report(3, 4, 50, false)], Some(done)), Some((3, 4)));
    assert_eq!(of(&[report(0, 4, 50, true)], Some(done)), Some((0, 4)));
    // A clock that was set back.
    let ahead = SwarmReport { at: now + Duration::from_secs(500), ..report(3, 4, 0, false) };
    assert_eq!(of(&[ahead], None), Some((3, 4)));
}

#[test]
fn settings_have_their_range() {
    assert!(RotationSettings::default().validated().is_ok());
    for (i, m) in [(0, 10), (10, 0), (MAX_MINS + 1, 10), (10, MAX_MINS + 1)] {
        assert!(settings(i, m).validated().is_err(), "{i} {m}");
    }
    let old: RotationSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(old, RotationSettings::default());
}

/// A cheap repeatable source of chance.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % u64::from(n)) as u32
    }
}

/// The seeds of a run, minute by minute: how many times one started, and the shortest run.
#[derive(Default)]
struct Runs {
    since: HashMap<String, u64>,
    starts: u32,
    shortest: Option<u64>,
}

impl Runs {
    fn note(&mut self, holders: &[String], minute: u64) {
        let running: HashSet<&String> = holders.iter().collect();
        for (_, from) in self.since.extract_if(|h, _| !running.contains(h)) {
            let ran = minute - from;
            self.shortest = Some(self.shortest.map_or(ran, |s| s.min(ran)));
        }
        for h in holders {
            self.since.entry(h.clone()).or_insert_with(|| {
                self.starts += 1;
                minute
            });
        }
    }
}

const PLACES: u32 = 20;

/// Four thousand finished downloads: most have seeds and nobody waiting, as an old list does.
fn old_list(dice: &mut Dice) -> Vec<Seed> {
    (0..4000)
        .map(|i| {
            let leechers = if dice.below(4) == 0 { 1 + dice.below(12) } else { 0 };
            seed(&format!("{i:040}"), Some((dice.below(10), leechers)))
        })
        .collect()
}

/// Three days with 20 places. Peers come and go; a waiting peer that finds us is done in half an
/// hour and stays as a seed one time in three. The rotation serves many times more peers of
/// swarms with no other seed than the first twenty of the queue do, and no seed runs shorter
/// than its minimum time.
#[test]
fn thousands_of_swarms_for_three_days() {
    let simulate = |rotate: bool| {
        let t0 = Instant::now();
        let s = RotationSettings { enabled: true, ..Default::default() };
        let (mut rot, mut dice) = (Rotation::default(), Dice(0x37));
        let mut seeds = old_list(&mut dice);
        // One in fifty is known to no tracker until it has run.
        let mut hidden: HashMap<String, Swarm> = HashMap::new();
        for c in seeds.iter_mut().filter(|c| c.hash.ends_with("50") || c.hash.ends_with("00")) {
            hidden.insert(c.hash.clone(), c.swarm.take().unwrap());
        }
        let (mut served, mut runs) = (0u32, Runs::default());
        for m in (0..3 * 24 * 60u64).step_by(5) {
            let holders = if rotate {
                tick(&mut rot, &mut seeds, &s, PLACES, t0 + mins(m))
            } else {
                seeds[..PLACES as usize].iter().map(|c| c.hash.clone()).collect()
            };
            assert_eq!(holders.len(), PLACES as usize);
            runs.note(&holders, m);
            for c in &mut seeds {
                let ran = runs.since.get(&c.hash).map_or(0, |from| m - from);
                if ran > 10 && c.swarm.is_none() {
                    c.swarm = hidden.remove(&c.hash);
                }
                let Some(w) = &mut c.swarm else { continue };
                if ran % 30 == 25 && w.leechers > 0 {
                    served += u32::from(w.seeders == 0);
                    w.leechers -= 1;
                    w.seeders += u32::from(dice.below(3) == 0);
                }
                if dice.below(400) == 0 {
                    w.leechers = (w.leechers + dice.below(4)).min(30);
                }
                if dice.below(400) == 0 {
                    w.seeders = w.seeders.saturating_sub(1);
                }
            }
        }
        if rotate {
            assert!(hidden.is_empty(), "{} never got a place", hidden.len());
        }
        (served, runs)
    };
    let (served, runs) = simulate(true);
    let (by_queue, _) = simulate(false);
    println!("served {served} against {by_queue}, {} starts", runs.starts);
    assert!(served > by_queue * 5, "{served} against {by_queue}");
    assert!(runs.shortest >= Some(30), "{:?} minutes", runs.shortest);
}

/// The same list with swarms that stay as they are, while every look gives numbers a little off:
/// the places stay where they are. At each end of the minimum time there could be 2,880 starts.
#[test]
fn numbers_that_jump_a_little_change_nothing() {
    let t0 = Instant::now();
    let s = RotationSettings { enabled: true, ..Default::default() };
    let (mut rot, mut dice) = (Rotation::default(), Dice(0x37));
    let real = old_list(&mut dice);
    let mut seeds = real.clone();
    let mut runs = Runs::default();
    for m in (0..3 * 24 * 60u64).step_by(5) {
        if m % 30 == 0 {
            for (c, real) in seeds.iter_mut().zip(&real) {
                let real = real.swarm.unwrap();
                let mut off = |n: u32| (n + dice.below(3)).saturating_sub(1);
                c.swarm = Some(Swarm {
                    seeders: off(real.seeders),
                    leechers: if real.leechers == 0 { 0 } else { off(real.leechers).max(1) },
                });
            }
        }
        let holders = tick(&mut rot, &mut seeds, &s, PLACES, t0 + mins(m));
        runs.note(&holders, m);
    }
    println!("{} starts", runs.starts);
    assert!(runs.starts < 150, "{} starts", runs.starts);
}

/// What a tick costs with ten thousand finished downloads; run by hand:
/// `mbx test -p bolttorrent-core --lib ten_thousand -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn ten_thousand_measured() {
    let t0 = Instant::now();
    let s = settings(15, 30);
    let mut dice = Dice(7);
    let mut seeds: Vec<Seed> = (0..10_000)
        .map(|i| seed(&format!("{i:040}"), Some((dice.below(50), dice.below(9)))))
        .collect();
    let mut rot = Rotation::default();
    let (mut worst, mut sum) = (Duration::ZERO, Duration::ZERO);
    for sec in 0..1000 {
        let at = Instant::now();
        tick(&mut rot, &mut seeds, &s, 50, t0 + Duration::from_secs(sec));
        let took = at.elapsed();
        worst = worst.max(took);
        sum += took;
    }
    println!("a tick {:?} on average, {worst:?} at most", sum / 1000);
}
