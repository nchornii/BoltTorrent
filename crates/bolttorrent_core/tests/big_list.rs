//! A list of hundreds of small downloads, as a big list loads at a start (issues #11, #12).

mod common;

use std::{
    alloc::{GlobalAlloc, Layout, System},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use bolttorrent_core::{
    Config, EncryptionMode, Engine, IntakeLink, Kind, SeedState, StartupStep, store::Seed,
    store::Store,
};
use common::*;
use librqbit::{CreateTorrentOptions, create_torrent, spawn_utils::BlockingSpawner};
use tokio::runtime::Handle;

/// One small multi-file download: `<downloads>/<name>/a.bin`, `sub/b.bin`, `c.txt`.
struct Made {
    hash: String,
    name: String,
    /// Its folder (`Seed::folder`): the torrent's own folder inside the downloads.
    folder: PathBuf,
    torrent: Vec<u8>,
}

/// `n` downloads made in `downloads`, of `files` files each (3: `a.bin`, `sub/b.bin`, `c.txt`;
/// more: twenty to a folder); the files of those `on_disk` says stay there, the others are
/// deleted again (downloads that have nothing yet).
async fn make_many(
    downloads: &Path,
    n: usize,
    files: usize,
    on_disk: impl Fn(usize) -> bool,
) -> Vec<Made> {
    let spawner = BlockingSpawner::new(4);
    let mut made = Vec::with_capacity(n);
    for i in 0..n {
        let name = format!("Pack.{i:04}");
        let folder = downloads.join(&name);
        let list: Vec<(String, usize)> = if files == 3 {
            vec![("a.bin".into(), 3_000), ("sub/b.bin".into(), 5_000), ("c.txt".into(), 200)]
        } else {
            (0..files)
                .map(|j| (format!("d{:02}/f{j:04}.bin", j / 20), 100 + j % 7))
                .collect()
        };
        for (j, (rel, len)) in list.into_iter().enumerate() {
            let path = folder.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, noise((i * files + j) as u64 + 7, len)).unwrap();
        }
        let created = create_torrent(
            &folder,
            CreateTorrentOptions {
                name: None,
                trackers: Vec::new(),
                piece_length: Some(16 * 1024),
                ..Default::default()
            },
            &spawner,
        )
        .await
        .unwrap();
        if !on_disk(i) {
            std::fs::remove_dir_all(&folder).unwrap();
        }
        made.push(Made {
            hash: created.as_info().info_hash.as_string(),
            name,
            folder,
            torrent: created.as_bytes().unwrap().to_vec(),
        });
    }
    made
}

/// Puts the downloads into the list of `cfg` as the program left it: the ones with their files
/// finished (seeding), the others downloads with nothing yet, in this order in the queue.
fn write_list(cfg: &Config, made: &[Made], finished: impl Fn(usize) -> bool) {
    let data = cfg.data_dir();
    std::fs::create_dir_all(data.join("torrents")).unwrap();
    let mut store = Store::load(data.join("seeds.json")).unwrap();
    for (i, m) in made.iter().enumerate() {
        let file = data.join("torrents").join(format!("{}.torrent", m.hash));
        std::fs::write(&file, &m.torrent).unwrap();
        store.seeds.push(Seed {
            info_hash: m.hash.clone(),
            name: m.name.clone(),
            total_bytes: 8_200,
            folder: m.folder.clone(),
            torrent_file: file,
            added_unix: 1_000 + i as u64,
            kind: Kind::Intake,
            queue_pos: i as u32,
            finished_unix: finished(i).then_some(2_000),
            ..Default::default()
        });
    }
    store.settings.max_active_downloads = 3;
    store.save().unwrap();
}

fn start(cfg: &Config) -> Engine {
    Engine::start(
        cfg.clone(),
        FakeProbe::new(&cfg.interface, true),
        Handle::current(),
    )
    .unwrap()
}

/// Rows of the list still waiting for their session.
fn unloaded(engine: &Engine) -> usize {
    let snap = engine.snapshot();
    snap.torrents
        .iter()
        .filter(|r| {
            r.kind == Kind::Intake
                && matches!(r.state, SeedState::WaitingNetwork | SeedState::LoadWaiting)
        })
        .count()
}

/// How many downloads a big test makes: `n`, or `BOLT_BIG_LIST` for a measurement.
fn list_size(n: usize) -> usize {
    std::env::var("BOLT_BIG_LIST")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(n)
}

/// Waits for the download session to come up, and says whether its list was still going in
/// then (on a fast disk a small list may be in before it is seen).
async fn up_while_loading(engine: &Engine) -> bool {
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        let snap = engine.snapshot();
        if snap.intake_link.is_up() {
            return snap.startup.as_ref().is_some_and(|s| s.step == StartupStep::Loading);
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("the download session did not come up");
}

/// Waits until the whole list is in, looking all the while that the queue gives its places (3)
/// to no more downloads, and that no download has an error (one attached twice would have one).
/// Returns how many places were taken at most.
async fn loaded_with_the_queue_kept(engine: &Engine, but: &[&str]) -> usize {
    let mut most = 0;
    let end = Instant::now() + Duration::from_secs(120);
    loop {
        let snap = engine.snapshot();
        let intake = snap.torrents.iter().filter(|r| r.kind == Kind::Intake);
        let places = intake
            .clone()
            .filter(|r| !r.finished && !r.forced && r.state == SeedState::Downloading)
            .count();
        most = most.max(places);
        assert!(places <= 3, "{places} downloads have a place of 3");
        for r in intake.clone().filter(|r| !but.contains(&r.info_hash.as_str())) {
            assert_eq!(r.error, None, "{}", r.name);
        }
        let loading = snap.startup.as_ref().is_some_and(|s| s.step != StartupStep::Checking);
        if snap.intake_link.is_up() && !loading && unloaded(engine) == 0 {
            return most;
        }
        assert!(Instant::now() < end, "the list did not load");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// How long a start of a list of 400 takes to come alive: the session up, a command answered,
/// the first seed, the whole list loaded, every one of the finished seeding. Printed for the record;
/// the asserts are loose.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_long_list_comes_alive_before_it_is_loaded() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let downloads = tmp.path().join("downloads");
    let n = list_size(400);
    let made = make_many(&downloads, n, 3, |i| i % 5 != 0).await;
    let cfg = test_config(tmp.path());
    write_list(&cfg, &made, |i| i % 5 != 0);

    let began = Instant::now();
    let engine = start(&cfg);
    let probe = made[n - 1].hash.clone();
    let command = {
        let engine = engine.clone();
        tokio::spawn(async move {
            // As soon as Intake starts: a command on the last torrent of the list.
            while matches!(engine.snapshot().intake_link, IntakeLink::Starting { .. })
                && engine.snapshot().startup.is_none()
                && began.elapsed() < Duration::from_secs(60)
            {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            engine.set_super_seeding(&probe, false).await.unwrap();
            began.elapsed()
        })
    };
    let mut up = None;
    let mut first_seed = None;
    let mut loaded = None;
    let mut all_seed = None;
    let finished = (0..n).filter(|i| i % 5 != 0).count();
    let end = began + Duration::from_secs(120);
    while Instant::now() < end && (loaded.is_none() || all_seed.is_none()) {
        let snap = engine.snapshot();
        if up.is_none() && snap.intake_link.is_up() {
            up = Some(began.elapsed());
        }
        if first_seed.is_none() && snap.torrents.iter().any(|r| r.state == SeedState::Seeding) {
            first_seed = Some(began.elapsed());
        }
        if all_seed.is_none()
            && snap.torrents.iter().filter(|r| r.state == SeedState::Seeding).count() == finished
        {
            all_seed = Some(began.elapsed());
        }
        if loaded.is_none() && up.is_some() && unloaded(&engine) == 0 {
            loaded = Some(began.elapsed());
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let command = command.await.unwrap();
    eprintln!(
        "list of {n}: session up {up:?}, a command answered {command:?}, first seed {first_seed:?}, all loaded {loaded:?}, all seed {all_seed:?}"
    );
    assert!(loaded.is_some() && first_seed.is_some() && all_seed.is_some());
    engine.shutdown().await;
}

/// How long it takes to load a few downloads of many files each, all finished, while Air seeds
/// a release of its own: the looks at the disk for each file (issue #11, part D).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn downloads_of_many_files_load_with_few_looks_at_the_disk() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let downloads = tmp.path().join("downloads");
    const N: usize = 24;
    const FILES: usize = 400;
    let made = make_many(&downloads, N, FILES, |_| true).await;
    let cfg = test_config(tmp.path());
    write_list(&cfg, &made, |_| true);
    let tracker = FakeTracker::start().await;
    let release = make_release(tmp.path(), &tracker.url()).await;
    {
        let data = cfg.data_dir();
        let file = data.join("torrents").join(format!("{}.torrent", release.info_hash));
        std::fs::write(&file, &release.torrent).unwrap();
        let mut store = Store::load(data.join("seeds.json")).unwrap();
        store.seeds.push(Seed {
            info_hash: release.info_hash.clone(),
            name: "Release.2026".into(),
            folder: release.parent.join("Release.2026"),
            torrent_file: file,
            kind: Kind::Air,
            ..Default::default()
        });
        store.save().unwrap();
    }

    let began = Instant::now();
    let engine = start(&cfg);
    wait_until("the list is loaded", 120, || {
        engine.snapshot().intake_link.is_up() && unloaded(&engine) == 0
    })
    .await;
    let loaded = began.elapsed();
    eprintln!("{N} downloads of {FILES} files: all loaded in {loaded:?}");
    for m in &made {
        assert_ne!(row(&engine, &m.hash).state, SeedState::Error, "{}", m.name);
    }
    engine.shutdown().await;
}

/// Commands on downloads the start has not loaded yet (issue #11): a pause, a recheck, a
/// removal and a force start all do what they say, a command that needs the torrent itself says
/// it waits, the queue keeps its places, and nothing is attached twice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn commands_work_while_a_long_list_loads() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let downloads = tmp.path().join("downloads");
    let n = list_size(300);
    let made = make_many(&downloads, n, 3, |i| i % 5 != 0).await;
    let cfg = test_config(tmp.path());
    write_list(&cfg, &made, |i| i % 5 != 0);
    // Unfinished, at the end of the queue: these load last.
    let [paused, rechecked, removed, forced, asked] =
        [5, 10, 15, 20, 25].map(|k| &made[n - k].hash);

    let began = Instant::now();
    let engine = start(&cfg);
    let mid_load = up_while_loading(&engine).await;
    let waiting: Vec<bool> = [paused, rechecked, removed, forced, asked]
        .iter()
        .map(|h| row(&engine, h).state == SeedState::LoadWaiting)
        .collect();
    engine.set_paused(paused, true).await.unwrap();
    engine.recheck(rechecked).await.unwrap();
    engine.remove(removed, false).await.unwrap();
    engine.set_forced(forced, true).await.unwrap();
    if let Err(e) = engine.add_peers(asked, vec!["127.0.0.1:9".parse().unwrap()]).await {
        assert!(format!("{e:#}").contains("waits for its turn to load"), "{e:#}");
    }
    let answered = began.elapsed();
    let most = loaded_with_the_queue_kept(&engine, &[]).await;
    eprintln!(
        "list of {n}: up while loading {mid_load}, not loaded at the commands {waiting:?}, all answered {answered:?}, all loaded {:?}, queue places taken {most}",
        began.elapsed()
    );

    let snap = engine.snapshot();
    assert_eq!(snap.torrents.len(), n - 1);
    assert!(snap.torrents.iter().all(|r| r.info_hash != *removed));
    assert_eq!(row(&engine, paused).state, SeedState::Paused);
    assert!(row(&engine, forced).forced);
    wait_until("the recheck is over", 30, || {
        let state = row(&engine, rechecked).state;
        !matches!(state, SeedState::Checking { .. } | SeedState::CheckWaiting)
    })
    .await;
    assert_eq!(row(&engine, rechecked).error, None);
    engine.shutdown().await;
}

/// The download session restarted while its list loads (a network setting changed): the load
/// for the old session stops, the new one takes the whole list, and every download goes in once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_while_a_long_list_loads_loads_each_once() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let downloads = tmp.path().join("downloads");
    let n = list_size(300);
    let made = make_many(&downloads, n, 3, |i| i % 5 != 0).await;
    let cfg = test_config(tmp.path());
    write_list(&cfg, &made, |i| i % 5 != 0);

    let engine = start(&cfg);
    let mid_load = up_while_loading(&engine).await;
    let restarted = Instant::now();
    engine
        .set_encryption(Kind::Intake, EncryptionMode::Require)
        .await
        .unwrap();
    let most = loaded_with_the_queue_kept(&engine, &[]).await;
    eprintln!(
        "list of {n}: restarted while loading {mid_load}, loaded again in {:?}, queue places taken {most}",
        restarted.elapsed()
    );
    let snap = engine.snapshot();
    assert_eq!(snap.settings.intake_encryption, EncryptionMode::Require);
    assert_eq!(snap.torrents.len(), n);
    assert!(snap.torrents.iter().all(|r| r.error.is_none()));
    engine.shutdown().await;
}

/// Air and the downloads keep apart while a long list loads (issue #11): Air may not take the
/// files of a download that is not loaded yet, a download whose files Air seeds is kept out, and
/// a release of Air's own goes on as usual.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn air_and_a_loading_list_keep_apart() {
    init_logs();
    let tmp = tempfile::tempdir().unwrap();
    let downloads = tmp.path().join("downloads");
    let n = list_size(300);
    let made = make_many(&downloads, n, 3, |_| true).await;
    let cfg = test_config(tmp.path());
    write_list(&cfg, &made, |_| true);
    // Another torrent of the same files: Air seeds the files of one download already, and
    // tries to take those of another while the list loads.
    let spawner = BlockingSpawner::new(2);
    let other = |m: &Made| {
        let folder = m.folder.clone();
        let spawner = &spawner;
        async move {
            let created = create_torrent(
                &folder,
                CreateTorrentOptions {
                    piece_length: Some(32 * 1024),
                    ..Default::default()
                },
                spawner,
            )
            .await
            .unwrap();
            (created.as_info().info_hash.as_string(), created.as_bytes().unwrap().to_vec())
        }
    };
    let (seeded, seeded_bytes) = other(&made[n - 2]).await;
    let (taken, taken_bytes) = other(&made[n - 1]).await;
    {
        let data = cfg.data_dir();
        let file = data.join("torrents").join(format!("{seeded}.torrent"));
        std::fs::write(&file, &seeded_bytes).unwrap();
        let mut store = Store::load(data.join("seeds.json")).unwrap();
        store.seeds.push(Seed {
            info_hash: seeded.clone(),
            name: made[n - 2].name.clone(),
            folder: made[n - 2].folder.clone(),
            torrent_file: file,
            kind: Kind::Air,
            ..Default::default()
        });
        store.save().unwrap();
    }
    let taken_file = tmp.path().join("taken.torrent");
    std::fs::write(&taken_file, &taken_bytes).unwrap();
    let tracker = FakeTracker::start().await;
    let release = make_release(&tmp.path().join("air"), &tracker.url()).await;
    let release_file = write_torrent(tmp.path(), &release);

    let engine = start(&cfg);
    let mid_load = up_while_loading(&engine).await;
    let waited = row(&engine, &made[n - 1].hash).state == SeedState::LoadWaiting;
    let error = engine.add(&taken_file, &downloads).await.unwrap_err();
    assert!(format!("{error:#}").contains("belongs to the download"), "{error:#}");
    engine.add(&release_file, &release.parent).await.unwrap();
    let kept_out = made[n - 2].hash.as_str();
    loaded_with_the_queue_kept(&engine, &[kept_out]).await;
    eprintln!("list of {n}: Air tried while loading {mid_load}, its download waited then {waited}");

    let error = row(&engine, kept_out).error.unwrap_or_default();
    assert!(error.contains("being seeded in Air"), "{error}");
    assert_eq!(row(&engine, &made[n - 1].hash).error, None);
    assert!(engine.snapshot().torrents.iter().all(|r| r.info_hash != taken));
    assert_eq!(row(&engine, &seeded).error, None);
    assert_eq!(row(&engine, &release.info_hash).error, None);
    engine.shutdown().await;
}

/// Counts what is asked of the heap, for `an_idle_list_costs_little`.
struct Counting;

static ASKED: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

// SAFETY: every call goes on to the system's allocator as it is.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ASKED.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(l.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static HEAP: Counting = Counting;

/// The processor's time this program has had.
#[cfg(windows)]
fn cpu_time() -> Duration {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(p: isize, born: *mut u64, gone: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    }
    let mut t = [0u64; 4];
    let [born, gone, kernel, user] = &mut t;
    unsafe { GetProcessTimes(GetCurrentProcess(), born, gone, kernel, user) };
    Duration::from_nanos((t[2] + t[3]) * 100)
}

#[cfg(unix)]
fn cpu_time() -> Duration {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut t) };
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

/// What a list that only waits for peers costs each second: the processor and the heap.
/// `BOLT_BIG_LIST=1000 cargo test --release --test big_list idle -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measurement, not a check"]
async fn an_idle_list_costs_little() {
    for n in [0, list_size(1_000)] {
        let tmp = tempfile::tempdir().unwrap();
        let made = make_many(&tmp.path().join("downloads"), n, 3, |_| true).await;
        // The adapters are looked at as often as in the program, not ten times a second as in the tests.
        let cfg = Config { check_interval_ms: Config::default().check_interval_ms, ..test_config(tmp.path()) };
        write_list(&cfg, &made, |_| true);
        let engine = start(&cfg);
        loaded_with_the_queue_kept(&engine, &[]).await;
        // The checks after a load, the first announces.
        let busy = |s: &SeedState| matches!(s, SeedState::CheckWaiting | SeedState::Checking { .. });
        while engine.snapshot().torrents.iter().any(|r| busy(&r.state)) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let seeding = engine.snapshot().torrents.iter().filter(|r| r.state == SeedState::Seeding).count();
        tokio::time::sleep(Duration::from_secs(5)).await;
        let secs = 20;
        let (cpu, asked, bytes) =
            (cpu_time(), ASKED.load(Ordering::Relaxed), BYTES.load(Ordering::Relaxed));
        tokio::time::sleep(Duration::from_secs(secs)).await;
        eprintln!(
            "a list of {n}, {seeding} seeding, idle: {:.1} ms of processor, {} allocations, {} KB a second",
            (cpu_time() - cpu).as_secs_f64() * 1000. / secs as f64,
            (ASKED.load(Ordering::Relaxed) - asked) / secs,
            (BYTES.load(Ordering::Relaxed) - bytes) / 1024 / secs,
        );
        engine.shutdown().await;
    }
}
