//! See `undo.rs`: the list, the files put aside and what is left after a crash. The pieces and
//! the session are in `drop_files_tests/undo.rs`.
use super::*;
use std::fs;

/// A download of one 4-byte file `<name>`, whose pieces nobody has.
async fn download(engine: &Engine, root: &Path, name: &str) -> String {
    let mut bytes = format!(
        "d4:infod6:lengthi4e4:name{}:{name}12:piece lengthi16384e6:pieces20:",
        name.len(),
    )
    .into_bytes();
    bytes.extend([7; 20]);
    bytes.extend(b"ee");
    let torrent = root.join(format!("{name}.torrent"));
    fs::write(&torrent, bytes).unwrap();
    let folder = root.join("in");
    fs::create_dir_all(&folder).unwrap();
    engine
        .add_request(AddRequest {
            source: Source::File(torrent),
            kind: Kind::Intake,
            folder,
            only_files: None,
            start_paused: false,
            ratio_limit: None,
            opts: Default::default(),
        })
        .await
        .unwrap()
}

async fn several(engine: &Engine, root: &Path, n: usize) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..n {
        out.push(download(engine, root, &format!("t{i:02}")).await);
    }
    out
}

/// The whole list as it is saved.
fn list(engine: &Engine) -> serde_json::Value {
    serde_json::to_value(&engine.shared.store.lock().seeds).unwrap()
}

fn saved(root: &Path) -> Vec<String> {
    let file = fs::read(root.join("state").join("seeds.json")).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&file).unwrap();
    json["seeds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["info_hash"].as_str().unwrap().to_owned())
        .collect()
}

fn aside_now(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(root.join("state").join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// One torrent with everything a user can give it comes back field by field, in its place.
#[tokio::test]
async fn a_removed_torrent_comes_back_whole() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let all = several(&engine, root, 3).await;
    engine
        .shared
        .edit_seed(&all[1], |s| {
            s.category = Some("Films".into());
            s.tags = vec!["a".into(), "b".into()];
            s.display_name = Some("Mine".into());
            s.uploaded_total = 12_345;
            s.downloaded_total = 4;
            s.up_limit_kib = Some(100);
            s.ratio_limit = Some(3.0);
            s.seeding_secs = 77;
            s.set_pause_reason(Some(PauseReason::Manual));
            Ok(())
        })
        .unwrap();
    engine.shared.telemetry.lock().put_days(&all[1], vec![(5, 1024)]);
    let before = list(&engine);
    let torrent = fs::read(engine.torrent_file(&all[1]).unwrap()).unwrap();

    let gone = engine.remove_many(vec![all[1].clone()], false, true).await.unwrap();
    assert_eq!((gone.done.len(), gone.failed.len()), (1, 0));
    // Removed is removed: in the list, in the saved one, for the Web API and the queue.
    assert_eq!(saved(root), [all[0].clone(), all[2].clone()]);
    assert!(engine.torrent_file(&all[1]).is_err());
    assert_eq!(aside_now(root), [format!("{}.torrent", all[1])]);
    let said = |e: &Engine| {
        let (_, events) = e.shared.telemetry.lock().events_since(0);
        events.iter().any(|x| x.kind == EventKind::Removed && !x.hidden)
    };
    assert!(said(&engine));

    let back = engine.bring_back(vec![all[1].clone()]).await.unwrap();
    assert_eq!((back.done, back.failed), (vec![all[1].clone()], vec![]));
    assert_eq!(list(&engine), before);
    assert_eq!(saved(root), all);
    assert_eq!(fs::read(engine.torrent_file(&all[1]).unwrap()).unwrap(), torrent);
    assert_eq!(engine.shared.telemetry.lock().remove_seed(&all[1]), [(5, 1024)]);
    assert!(!said(&engine), "the journal does not tell of what did not happen");
    assert!(aside_now(root).is_empty());
    // Once only.
    let again = engine.bring_back(vec![all[1].clone()]).await.unwrap();
    assert_eq!(again.failed.len(), 1);
    assert_eq!(list(&engine), before);
}

/// Forty of fifty at once: every one in its place in the list and in the queue.
#[tokio::test]
async fn forty_at_once_come_back_in_their_order() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let all = several(&engine, dir.path(), 50).await;
    let before = list(&engine);
    let some: Vec<String> =
        all.iter().enumerate().filter(|(i, _)| i % 5 != 2).map(|(_, h)| h.clone()).collect();
    assert_eq!(some.len(), 40);
    let gone = engine.remove_many(some.clone(), false, true).await.unwrap();
    assert_eq!(gone.done.len(), 40);
    // Asked for in any order.
    let mut asked = some;
    asked.reverse();
    let back = engine.bring_back(asked).await.unwrap();
    assert_eq!((back.done.len(), back.failed.len()), (40, 0));
    assert_eq!(list(&engine), before);
    // Two removals, brought back the last one first.
    for hash in [&all[10], &all[3]] {
        engine.remove_many(vec![hash.clone()], false, true).await.unwrap();
    }
    for hash in [&all[3], &all[10]] {
        engine.bring_back(vec![hash.clone()]).await.unwrap();
    }
    assert_eq!(list(&engine), before);
}

/// Whoever took its number in the queue meanwhile stands behind it.
#[tokio::test]
async fn its_place_in_the_queue_is_its_own_again() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let all = several(&engine, dir.path(), 2).await;
    engine.remove_many(vec![all[1].clone()], false, true).await.unwrap();
    let new = download(&engine, dir.path(), "new").await;
    let pos = |h: &str| engine.shared.seed(h).unwrap().queue_pos;
    assert_eq!(pos(&new), 1);
    engine.bring_back(vec![all[1].clone()]).await.unwrap();
    assert_eq!((pos(&all[0]), pos(&all[1]), pos(&new)), (0, 1, 2));
}

/// The program ends (or the power goes) before anybody brought it back: it stays removed, as
/// asked, and nothing of it lies about.
#[tokio::test]
async fn a_restart_in_between_leaves_it_removed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let all = {
        let engine = offline(root);
        let all = several(&engine, root, 2).await;
        engine.remove_many(vec![all[0].clone()], false, true).await.unwrap();
        assert_eq!(aside_now(root).len(), 1);
        all
    };
    let engine = offline(root);
    assert_eq!(saved(root), [all[1].clone()]);
    assert!(engine.shared.seed(&all[0]).is_err());
    assert!(!root.join("state").join(FOLDER).exists());
    assert!(engine.torrent_file(&all[1]).is_ok());
    let back = engine.bring_back(vec![all[0].clone()]).await.unwrap();
    assert_eq!(back.failed.len(), 1);
}

/// The list cannot be written: it stays without the torrent, and the torrent can still come back.
#[tokio::test]
async fn a_list_that_cannot_be_saved_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let all = several(&engine, root, 2).await;
    let before = list(&engine);
    engine.remove_many(vec![all[0].clone()], false, true).await.unwrap();
    let without = list(&engine);
    // A folder in the place of the list.
    let file = root.join("state").join("seeds.json");
    fs::rename(&file, root.join("held")).unwrap();
    fs::create_dir(&file).unwrap();
    fs::write(file.join("x"), b"x").unwrap();
    assert!(engine.bring_back(vec![all[0].clone()]).await.is_err());
    assert_eq!(list(&engine), without);
    assert_eq!(aside_now(root), [format!("{}.torrent", all[0])]);
    fs::remove_dir_all(&file).unwrap();
    fs::rename(root.join("held"), &file).unwrap();
    engine.bring_back(vec![all[0].clone()]).await.unwrap();
    assert_eq!(list(&engine), before);
}

/// Added again from its file meanwhile: that one stays as it is, new, and its own copy of the
/// .torrent is not taken for the one put aside, nor the other way round.
#[tokio::test]
async fn the_same_torrent_added_meanwhile_stays_the_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let hash = download(&engine, root, "one").await;
    engine
        .shared
        .edit_seed(&hash, |s| {
            s.uploaded_total = 99;
            Ok(())
        })
        .unwrap();
    engine.remove_many(vec![hash.clone()], false, true).await.unwrap();
    assert_eq!(download(&engine, root, "one").await, hash);
    assert!(aside_now(root).is_empty(), "let go of at once");
    let back = engine.bring_back(vec![hash.clone()]).await.unwrap();
    assert_eq!(back.failed.len(), 1);
    assert_eq!(engine.shared.seed(&hash).unwrap().uploaded_total, 0);
    assert!(engine.torrent_file(&hash).is_ok());
    // And removed once more, the second one is what comes back.
    engine.remove_many(vec![hash.clone()], false, true).await.unwrap();
    engine.bring_back(vec![hash.clone()]).await.unwrap();
    assert!(engine.torrent_file(&hash).is_ok());
}

/// A list of an older program, two records that read one copy of a .torrent: it is never taken
/// from the one that stays, not by a removal, not by a failed return.
#[tokio::test]
async fn a_torrent_file_another_record_needs_stays_where_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let all = several(&engine, root, 2).await;
    // The copy has the name of the one that goes, as any copy of its own.
    let copy = engine.torrent_file(&all[0]).unwrap();
    engine
        .shared
        .edit_seed(&all[1], |s| {
            s.torrent_file = copy.clone();
            Ok(())
        })
        .unwrap();
    let before = list(&engine);
    engine.remove_many(vec![all[0].clone()], false, true).await.unwrap();
    assert!(copy.is_file(), "the other one reads it");
    engine.bring_back(vec![all[0].clone()]).await.unwrap();
    assert!(copy.is_file());
    assert_eq!(list(&engine), before);
    // Gone for good, by its time or by a new one: still there.
    engine.remove_many(vec![all[0].clone()], false, true).await.unwrap();
    engine.shared.let_go_of(&all[0]);
    assert!(copy.is_file() && aside_now(root).is_empty());
}

/// Another download has its files by now: two would write into one.
#[tokio::test]
async fn files_taken_by_another_download_keep_it_out() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let hash = download(&engine, root, "same").await;
    engine.remove_many(vec![hash.clone()], false, true).await.unwrap();
    // The same file name, another torrent.
    let mut bytes = b"d4:infod6:lengthi5e4:name4:same12:piece lengthi16384e6:pieces20:".to_vec();
    bytes.extend([9; 20]);
    bytes.extend(b"ee");
    fs::write(root.join("other.torrent"), bytes).unwrap();
    let other = engine
        .add_request(AddRequest {
            source: Source::File(root.join("other.torrent")),
            kind: Kind::Intake,
            folder: root.join("in"),
            only_files: None,
            start_paused: false,
            ratio_limit: None,
            opts: Default::default(),
        })
        .await
        .unwrap();
    let back = engine.bring_back(vec![hash.clone()]).await.unwrap();
    assert_eq!(back.failed.len(), 1, "{back:?}");
    assert_eq!(saved(root), std::slice::from_ref(&other));
    assert_eq!(aside_now(root), [format!("{hash}.torrent")], "it can still come back");
    engine.remove_many(vec![other], false, true).await.unwrap();
    assert_eq!(engine.bring_back(vec![hash.clone()]).await.unwrap().done, [hash]);
}

/// The Web API, a script, a share limit, the older window, and whatever takes files along:
/// removed as before, nothing is put aside.
#[tokio::test]
async fn only_the_windows_removal_can_be_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let all = several(&engine, root, 4).await;
    let copies: Vec<PathBuf> = all.iter().map(|h| engine.torrent_file(h).unwrap()).collect();
    // `torrents/delete` of the Web API, `DELETE` of the HTTP API, one alone, with the files.
    engine.remove_many(vec![all[0].clone()], false, false).await.unwrap();
    engine.remove_unattended(&all[1], false).await.unwrap();
    engine.remove(&all[2], false).await.unwrap();
    fs::write(root.join("in").join("t03"), b"data").unwrap();
    engine.remove_many(vec![all[3].clone()], true, true).await.unwrap();
    assert!(copies.iter().all(|c| !c.exists()));
    assert!(!root.join("in").join("t03").exists());
    assert!(engine.shared.kept.lock().is_empty() && aside_now(root).is_empty());
    let back = engine.bring_back(all).await.unwrap();
    assert_eq!((back.done.len(), back.failed.len()), (0, 4));
    assert!(saved(root).is_empty());
}

/// After ten minutes it is gone for good.
#[tokio::test]
async fn the_time_to_take_it_back_ends() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let all = several(&engine, root, 2).await;
    engine.remove_many(all.clone(), false, true).await.unwrap();
    engine.shared.let_go_of_old();
    assert_eq!(engine.shared.kept.lock().len(), 2, "not yet");
    engine.shared.kept.lock()[0].gone = Instant::now().checked_sub(KEPT_FOR).unwrap();
    engine.shared.let_go_of_old();
    for _ in 0..200 {
        if aside_now(root).len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(aside_now(root), [format!("{}.torrent", all[1])]);
    let back = engine.bring_back(all.clone()).await.unwrap();
    assert_eq!(back.done, [all[1].clone()]);
}

/// Its session was paused, or went on, while it was away: it does what the others do.
#[tokio::test]
async fn it_follows_the_sessions_pause_of_now() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let all = several(&engine, root, 2).await;
    let why = |h: &str| engine.shared.seed(h).unwrap().pause_reason;
    engine.remove_many(vec![all[0].clone()], false, true).await.unwrap();
    engine.pause_session(Some(Kind::Intake), true).await.unwrap();
    engine.bring_back(vec![all[0].clone()]).await.unwrap();
    assert_eq!(why(&all[0]), why(&all[1]));
    assert_eq!(why(&all[0]), Some(PauseReason::Session));
    engine.remove_many(vec![all[0].clone()], false, true).await.unwrap();
    engine.pause_session(Some(Kind::Intake), false).await.unwrap();
    engine.bring_back(vec![all[0].clone()]).await.unwrap();
    assert_ne!(why(&all[0]), Some(PauseReason::Session));
}

/// A was removed, B with a file of the same name was added and removed after it: one "bring back" of
/// both brings the last one, whose file that is now, and says it of the other.
#[tokio::test]
async fn two_with_one_file_do_not_come_back_together() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let a = download(&engine, root, "same").await;
    engine.remove_many(vec![a.clone()], false, true).await.unwrap();
    fs::write(root.join("b.torrent"), torrent_of("same", 5, 9)).unwrap();
    let b = AddRequest {
        source: Source::File(root.join("b.torrent")),
        kind: Kind::Intake,
        folder: root.join("in"),
        only_files: None,
        start_paused: false,
        ratio_limit: None,
        opts: Default::default(),
    };
    let b = engine.add_request(b).await.unwrap();
    engine.remove_many(vec![b.clone()], false, true).await.unwrap();
    let back = engine.bring_back(vec![a.clone(), b.clone()]).await.unwrap();
    assert_eq!(back.done, std::slice::from_ref(&b));
    assert!(back.failed.len() == 1 && back.failed[0].0 == a && back.failed[0].1.contains("is a file of the download \"same\""), "{back:?}");
    assert_eq!(saved(root), std::slice::from_ref(&b));
    assert!(engine.shared.saved_download_conflicts(&engine.seeds()).is_empty());
    // With B gone again it can still come back.
    engine.remove_many(vec![b], false, true).await.unwrap();
    assert_eq!(engine.bring_back(vec![a.clone()]).await.unwrap().done, [a]);
}

/// Del, Del, Del, and one "bring back" of the three: each stands where it stood.
#[tokio::test]
async fn several_removals_undone_at_once_leave_the_order_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let all = several(&engine, dir.path(), 5).await;
    let before = list(&engine);
    // The first of the list each time: every one of them left from place 0.
    let gone = vec![all[0].clone(), all[1].clone(), all[2].clone()];
    for hash in &gone {
        engine.remove_many(vec![hash.clone()], false, true).await.unwrap();
    }
    assert_eq!(engine.bring_back(gone).await.unwrap().done.len(), 3);
    assert_eq!(list(&engine), before);
}

// ---- many at once, and what else goes on meanwhile ----------------------------------------------

/// A .torrent of one file `name`, told apart from another of that name by its length and `fill`.
fn torrent_of(name: &str, len: usize, fill: u8) -> Vec<u8> {
    let head = format!("d4:infod6:lengthi{len}e4:name{}:{name}12:piece lengthi16384e6:pieces20:", name.len());
    let mut bytes = head.into_bytes();
    bytes.extend([fill; 20]);
    bytes.extend(b"ee");
    bytes
}

/// `n` downloads, each in a folder of its own, put into the list by hand: adding is not what is
/// looked at.
fn long_list(engine: &Engine, root: &Path, n: usize) -> Vec<String> {
    let mut store = engine.shared.store.lock();
    for i in 0..n {
        let name = format!("t{i:05}");
        let bytes = torrent_of(&name, 4, 7);
        let hash = Metainfo::parse(&bytes).unwrap().info_hash;
        let file = root.join("state").join("torrents").join(format!("{hash}.torrent"));
        fs::write(&file, &bytes).unwrap();
        let folder = root.join("in").join(&name);
        fs::create_dir_all(&folder).unwrap();
        store.seeds.push(Seed {
            info_hash: hash,
            name,
            total_bytes: 4,
            folder,
            torrent_file: file,
            kind: Kind::Intake,
            queue_pos: i as u32,
            ..Seed::default()
        });
    }
    store.save().unwrap();
    store.seeds.iter().map(|s| s.info_hash.clone()).collect()
}

/// Many come back in parts: whoever waits for the engine meanwhile has not to wait for all of them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn others_go_in_between_while_many_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let all = long_list(&engine, dir.path(), 120);
    engine.remove_many(all.clone(), false, true).await.unwrap();
    let over = Arc::new(AtomicBool::new(false));
    let other = tokio::spawn({
        let (sh, over) = (engine.shared.clone(), over.clone());
        async move {
            let mut seen = Vec::new();
            while !over.load(Ordering::SeqCst) {
                let guard = sh.op_lock.lock().await;
                seen.push(sh.store.lock().seeds.len());
                drop(guard);
                tokio::task::yield_now().await;
            }
            seen
        }
    });
    let back = engine.bring_back(all.clone()).await.unwrap();
    over.store(true, Ordering::SeqCst);
    assert_eq!((back.done.len(), back.failed.len()), (120, 0));
    let mut parts: Vec<usize> = other.await.unwrap().into_iter().filter(|n| (1..120).contains(n)).collect();
    parts.dedup();
    assert!(parts.len() >= 2, "{parts:?}");
    let places = |s: &Seed| (s.info_hash.clone(), s.queue_pos);
    let now: Vec<(String, u32)> = engine.seeds().iter().map(places).collect();
    assert_eq!(now, all.into_iter().zip(0..).collect::<Vec<_>>(), "and all in their places");
}

/// How long it takes, as in `polish-2026-12-22/review-engine.md`: MEASURE=1000 cargo test … --ignored.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measurement, not a check"]
async fn measure_bringing_half_of_the_list_back() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let n: usize = std::env::var("MEASURE").ok().and_then(|s| s.parse().ok()).unwrap_or(400);
    let half: Vec<String> = long_list(&engine, dir.path(), n).into_iter().step_by(2).collect();
    // The longest wait for the engine meanwhile.
    let longest = Arc::new(Mutex::new(Duration::ZERO));
    let waits = tokio::spawn({
        let (sh, longest) = (engine.shared.clone(), longest.clone());
        async move {
            loop {
                let t = Instant::now();
                drop(sh.op_lock.lock().await);
                {
                    let mut l = longest.lock();
                    *l = (*l).max(t.elapsed());
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    });
    let t = Instant::now();
    let gone = engine.remove_many(half.clone(), false, true).await.unwrap();
    println!("{n}: {} removed in {:?}, longest wait {:?}", gone.done.len(), t.elapsed(), longest.lock());
    *longest.lock() = Duration::ZERO;
    let t = Instant::now();
    let back = engine.bring_back(half).await.unwrap();
    println!("{n}: {} back in {:?}, longest wait {:?}", back.done.len(), t.elapsed(), longest.lock());
    waits.abort();
}

// ---- the VPN's adapter while a command is under way ----------------------------------------------

struct Vpn {
    up: AtomicBool,
    real: crate::SystemProbe,
}

impl AdapterProbe for Vpn {
    fn probe(&self) -> Result<AdapterInfo, String> {
        match self.up.load(Ordering::SeqCst) {
            true => self.real.probe(),
            false => Err("The adapter is gone".into()),
        }
    }

    fn look_at(&self, name: &str) {
        self.real.look_at(name);
    }
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never: {what}");
}

/// The VPN goes away while a command holds the engine: Air stops at once, not when the command is
/// done; and it starts anew even if the adapter is back by then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn air_stops_without_waiting_for_a_command() {
    let dir = tempfile::tempdir().unwrap();
    let loopback = librqbit::dualstack::list_adapters().unwrap().into_iter().find(|a| a.up && a.ipv4.iter().any(|ip| ip.is_loopback())).unwrap();
    let config = Config {
        interface: loopback.name,
        check_interval_ms: 100,
        data_dir: Some(dir.path().join("state")),
        ..Config::default()
    };
    let vpn = Arc::new(Vpn { up: true.into(), real: crate::SystemProbe::new(config.interface.clone()) });
    let engine = Engine::start(config, vpn.clone(), tokio::runtime::Handle::current()).unwrap();
    let air = || engine.shared.view.lock().sessions.air.clone();
    let alive = || air().is_some_and(|s| !s.cancellation_token().is_cancelled());
    until("Air is up", || engine.snapshot().link.is_up() && alive()).await;

    let command = engine.shared.op_lock.lock().await;
    let first = air().unwrap();
    vpn.up.store(false, Ordering::SeqCst);
    until("Air is stopped", || first.cancellation_token().is_cancelled()).await;
    vpn.up.store(true, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!alive(), "nothing starts beside the command");
    drop(command);
    until("Air is up again", || engine.snapshot().link.is_up() && alive()).await;

    // Gone for longer: the ordinary way.
    vpn.up.store(false, Ordering::SeqCst);
    until("Air waits", || air().is_none() && !engine.snapshot().link.is_up()).await;
    engine.shutdown().await;
}

/// The data folder may be one the person chose, with a folder `removed` of their own in it: only what
/// was put aside there goes at the start.
#[tokio::test]
async fn a_folder_called_removed_keeps_the_persons_own_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("state").join(FOLDER);
    fs::create_dir_all(folder.join("deep")).unwrap();
    let hash = "0123456789abcdef0123456789abcdef01234567";
    let own = ["deep/holiday.jpg", "list.json", "film.torrent", "film.part", &format!("{hash}.txt"), "0123.bitv"];
    let aside = ["torrent", "bitv", "part", "json"].map(|x| folder.join(format!("{hash}.{x}")));
    for path in own.iter().map(|name| folder.join(name)).chain(aside.iter().cloned()) {
        fs::write(path, b"mine").unwrap();
    }
    // A folder with such a name is not one of ours either.
    let odd = folder.join(format!("{}.part", hash.replace('0', "9")));
    fs::create_dir(&odd).unwrap();
    drop(offline(root));
    for name in own {
        assert!(folder.join(name).is_file(), "{name}");
    }
    assert!(odd.is_dir());
    assert!(aside.iter().all(|p| !p.exists()));
}
