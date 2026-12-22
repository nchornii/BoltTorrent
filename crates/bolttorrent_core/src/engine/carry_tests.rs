//! Settings and torrents of a copy brought into another profile (issue #37).
use std::fs;

use super::*;
use crate::{
    engine::trust::tests::{listed, listed_as, offline, put, session, set_files},
    share::ShareAction,
    store::Category,
};

fn parse(settings: &EngineSettings) -> (Map<String, Value>, Vec<String>) {
    let (map, at_default) = settings_out(settings).unwrap();
    // As it comes from a file.
    let map = serde_json::from_str(&serde_json::to_string(&map).unwrap()).unwrap();
    (map, at_default.into_iter().map(str::to_owned).collect())
}

/// Every setting of the engine is in a copy, or is named as this computer's own. One added
/// later that is not written at its default is named in the copy without a change here.
#[test]
fn a_copy_names_every_setting() {
    let (map, at_default) = settings_out(&EngineSettings::default()).unwrap();
    for field in fields_of::<EngineSettings>() {
        let own = OWN_SETTINGS.contains(field);
        let there = map.contains_key(*field) || at_default.contains(field);
        assert!(own != there, "{field}");
    }
    assert!(at_default.contains(&"incomplete_suffix"));
    assert!(map["adding"].get("save_path").is_none());
    assert!(map["net"].get("announce_ip").is_none());
}

#[test]
fn settings_come_over_and_the_computers_own_stay() {
    let there = EngineSettings {
        air_adapter: Some("Other VPN".to_owned()),
        intake_adapter: Some("Other LAN".to_owned()),
        air_port: Some(1111),
        intake_port: Some(2222),
        speed_mode: SpeedMode::Quiet,
        max_active_downloads: 7,
        default_ratio_limit: None,
        upload_limit_kib: None,
        peer_limit_global: Some(300),
        banned: vec!["10.0.0.0/8".to_owned()],
        categories: vec![Category { name: "Films".to_owned(), ..Default::default() }],
        ..EngineSettings::default()
    };
    let mut here = EngineSettings {
        air_adapter: Some("My VPN".to_owned()),
        air_port: Some(4444),
        upload_limit_kib: Some(100),
        incomplete_suffix: ".part".to_owned(),
        move_completed_files: true,
        ..EngineSettings::default()
    };
    here.adding.save_path = Some(std::env::temp_dir());
    here.net.add_trackers = "udp://tracker.example:80/announce".to_owned();
    here.net.announce_ip = "203.0.113.5".to_owned();
    let (map, at_default) = parse(&there);
    let next = settings_in(map.clone(), &at_default, &here).unwrap();
    let mut want = EngineSettings {
        air_adapter: here.air_adapter.clone(),
        intake_adapter: None,
        air_port: Some(4444),
        intake_port: None,
        speed_mode: SpeedMode::Full,
        categories: Vec::new(),
        adding: here.adding.clone(),
        ..there.clone()
    };
    want.net.announce_ip.clone_from(&here.net.announce_ip);
    assert_eq!(next, want);

    // What the copy does not know at all stays as it is here: it was made before it existed.
    let mut older = map.clone();
    older.remove("banned");
    older["net"].as_object_mut().unwrap().remove("add_trackers");
    let next = settings_in(older, &[], &here).unwrap();
    assert_eq!(next.incomplete_suffix, ".part");
    assert!(next.move_completed_files);
    assert_eq!(next.net.add_trackers, here.net.add_trackers);
    assert_eq!(next.max_active_downloads, 7);

    // Named as its own by the copy or not, this computer's stays.
    let mut hostile = map;
    hostile.insert("air_adapter".to_owned(), "Ethernet".into());
    let next = settings_in(hostile, &["air_adapter".to_owned()], &here).unwrap();
    assert_eq!(next.air_adapter, here.air_adapter);

    for (key, bad) in [
        ("intake_proxy", Value::from("http://not-a-socks-proxy")),
        ("max_active_downloads", Value::from("many")),
        ("incomplete_suffix", Value::from(".exe")),
        ("banned", serde_json::json!(["not an address"])),
        ("move_completed_to", Value::from("relative/folder")),
    ] {
        let mut map = Map::new();
        map.insert(key.to_owned(), bad);
        assert!(settings_in(map, &[], &here).is_err(), "{key}");
    }
}

#[test]
fn a_group_of_another_shape_is_taken_whole() {
    let mut now = serde_json::json!({"a": {"x": 1, "y": 2}, "mode": {"fixed": 5}});
    overlay(&mut now, serde_json::json!({"a": {"y": 3}, "mode": {"percent": 10}}));
    assert_eq!(now, serde_json::json!({"a": {"x": 1, "y": 3}, "mode": {"percent": 10}}));
    // One made by a newer version has settings unknown here: the ones it lacks still stay.
    overlay(&mut now, serde_json::json!({"a": {"x": 7, "new": true}}));
    assert_eq!(now["a"], serde_json::json!({"x": 7, "y": 3, "new": true}));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn settings_are_replaced_and_saved_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    engine
        .set_categories(vec![Category { name: "Films".to_owned(), ..Default::default() }])
        .await
        .unwrap();
    engine.shared.store.lock().settings.blocklist = Some("https://example.org/list".to_owned());
    let here = engine.shared.store.lock().settings.clone();
    let next = EngineSettings {
        air_adapter: Some("Ethernet".to_owned()),
        max_active_downloads: 9,
        blocklist: None,
        banned: vec!["10.1.2.3".to_owned()],
        ..EngineSettings::default()
    };
    engine.replace_settings(next.clone()).await.unwrap();
    let saved = Store::load(dir.path().join("state/seeds.json")).unwrap().settings;
    assert_eq!(saved, engine.shared.store.lock().settings);
    let want = EngineSettings {
        air_adapter: here.air_adapter.clone(),
        blocklist: here.blocklist.clone(),
        categories: here.categories.clone(),
        ..next
    };
    assert_eq!(saved, want);

    // One bad value: nothing changes.
    let bad = EngineSettings { peer_limit_global: Some(0), max_active_downloads: 1, ..want };
    assert!(engine.replace_settings(bad).await.is_err());
    assert_eq!(engine.shared.store.lock().settings, saved);
}

#[test]
fn intake_starts_again_only_for_what_its_session_is_built_with() {
    let base = EngineSettings::default();
    let changed = |edit: fn(&mut EngineSettings)| {
        let mut next = base.clone();
        edit(&mut next);
        restarts_intake(&base, &next)
    };
    assert!(changed(|s| s.intake_dht = false));
    assert!(changed(|s| s.intake_proxy = Some("socks5://127.0.0.1:1080".to_owned())));
    assert!(changed(|s| s.peer_limit_global = Some(10)));
    assert!(changed(|s| s.i2p.enabled = true));
    assert!(!changed(|s| s.i2p.sam_port = 7657));
    assert!(!changed(|s| s.max_active_downloads = 10));
    assert!(!changed(|s| s.air_encryption = EncryptionMode::Require));
    assert!(!changed(|s| s.incomplete_ext = true));
}

/// The torrents of `engine`, as a copy holds them.
fn copied(engine: &Engine) -> Vec<(Seed, Vec<u8>)> {
    let read = |s: Seed| {
        let torrent = fs::read(&s.torrent_file).unwrap();
        let text = serde_json::to_string(&s).unwrap();
        (serde_json::from_str(&text).unwrap(), torrent)
    };
    engine.seeds().into_iter().map(read).collect()
}

/// The record as the list keeps it.
fn kept(seed: &Seed) -> Value {
    serde_json::to_value(seed).unwrap()
}

fn returning(list: Vec<(Seed, Vec<u8>)>) -> Vec<Returning> {
    list.into_iter().map(|(s, t)| Returning::new(s, t).unwrap()).collect()
}

/// A torrent of a copy comes back as its record says, stopped, after the ones there are; one
/// that is here stays as it is here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn torrents_come_back_as_they_were_and_stopped() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = offline(old.path());
    let hash = listed(&first, old.path()).await;
    let other = listed_as(&first, old.path(), "Other", 9).await;
    {
        let mut store = first.shared.store.lock();
        let seed = store.find_mut(&hash).unwrap();
        seed.uploaded_total = 12345;
        seed.downloaded_total = 678;
        seed.seeding_secs = 90;
        seed.display_name = Some("My set".to_owned());
        seed.tags = vec!["old".to_owned()];
        seed.category = Some("Films".to_owned());
        seed.auto_tmm = true;
        seed.up_limit_kib = Some(50);
        seed.ratio_limit = Some(1.5);
        seed.sequential = true;
        seed.forced = true;
        seed.move_due = true;
        seed.trackers = Some(vec![TrackerEntry {
            url: "https://tracker.example/passkey/announce".to_owned(),
            tier: 0,
        }]);
        seed.renames.insert(0, vec!["renamed.bin".to_owned()]);
        seed.incomplete_suffix = Some(".part".to_owned());
    }
    let copy = copied(&first);

    let engine = offline(new.path());
    let mine = listed_as(&engine, new.path(), "Mine", 3).await;
    let there = listed_as(&engine, new.path(), "Other", 9).await;
    assert_eq!(there, other);
    let before = engine.shared.seed(&there).unwrap();
    engine
        .set_categories(vec![Category { name: "Films".to_owned(), ..Default::default() }])
        .await
        .unwrap();
    let done = engine.restore(returning(copy.clone())).await.unwrap();
    assert_eq!(done, Restored { added: vec![hash.clone()], here: 1, failed: Vec::new() });
    assert_eq!(kept(&engine.shared.seed(&there).unwrap()), kept(&before));

    let saved = Store::load(new.path().join("state/seeds.json")).unwrap();
    let seed = saved.find(&hash).unwrap();
    let was = copy.iter().map(|(s, _)| s).find(|s| s.info_hash == hash).unwrap();
    let want = Seed {
        torrent_file: seed.torrent_file.clone(),
        queue_pos: 2,
        paused: true,
        pause_reason: Some(PauseReason::Manual),
        forced: false,
        move_due: false,
        copy_marks_since: seed.copy_marks_since,
        copy_marks: seed.copy_marks.clone(),
        ..was.clone()
    };
    assert_eq!(kept(seed), kept(&want));
    assert!(seed.torrent_file.starts_with(new.path()));
    assert_eq!(fs::read(&seed.torrent_file).unwrap(), copy[0].1);
    let meta = engine.shared.metainfo(&hash).unwrap();
    assert_eq!(meta.files[0].path, ["renamed.bin"]);
    assert_eq!(meta.endings.now, ".part");
    assert_eq!(engine.shared.seed(&mine).unwrap().queue_pos, 0);

    // The same copy once more changes nothing.
    let again = engine.restore(returning(copy)).await.unwrap();
    assert_eq!((again.added.len(), again.here), (0, 2));
}

/// A copy made by hand: what is not the torrent of its record, or names files outside its
/// folder, is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_that_does_not_fit_its_record_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let hash = listed(&engine, dir.path()).await;
    listed_as(&engine, dir.path(), "Other", 9).await;
    let copy = copied(&engine);
    let (seed, torrent) = copy.iter().find(|(s, _)| s.info_hash == hash).unwrap();
    let another = &copy.iter().find(|(s, _)| s.info_hash != hash).unwrap().1;
    let refused = |edit: &dyn Fn(&mut Seed), torrent: &[u8]| {
        let mut seed = seed.clone();
        edit(&mut seed);
        Returning::new(seed, torrent.to_vec()).is_err()
    };
    assert!(!refused(&|_| (), torrent));
    assert!(refused(&|_| (), another));
    assert!(refused(&|_| (), b"not a torrent"));
    assert!(refused(&|s| s.folder = PathBuf::from("relative"), torrent));
    assert!(refused(&|s| s.only_files = Some(vec![77]), torrent));
    assert!(refused(&|s| s.ratio_limit = Some(f32::NAN), torrent));
    for path in [vec!["..".to_owned(), "x".to_owned()], vec!["C:\\x".to_owned()], Vec::new()] {
        assert!(refused(&|s| drop(s.renames.insert(0, path.clone())), torrent));
    }
}

/// Files of Air and of another download are never shared with a torrent of a copy, whichever of
/// them is here and whichever comes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_whose_files_are_anothers_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let hash = listed(&engine, dir.path()).await;
    let copy = copied(&engine);
    let folder = copy[0].0.folder.clone();
    let as_kind = |kind| {
        let (seed, torrent) = copy[0].clone();
        returning(vec![(Seed { kind, folder: folder.clone(), root: None, ..seed }, torrent)])
    };
    // Another torrent with a file of the same name in the same folder.
    let made = listed_as(&engine, dir.path(), "Other", 9).await;
    let (mut other, bytes) = copied(&engine).into_iter().find(|(s, _)| s.info_hash == made).unwrap();
    engine.remove(&made, false).await.unwrap();
    other.folder = folder.clone();
    for kind in [Kind::Intake, Kind::Air] {
        let one = returning(vec![(Seed { kind, ..other.clone() }, bytes.clone())]);
        let done = engine.restore(one).await.unwrap();
        assert_eq!((done.added.len(), done.failed.len()), (0, 1), "{kind:?}");
        assert!(done.failed[0].1.contains("Set"), "{}", done.failed[0].1);
    }
    // Both in one copy: Air's comes, the download does not.
    engine.remove(&hash, false).await.unwrap();
    let mut both = as_kind(Kind::Intake);
    both.extend(returning(vec![(Seed { kind: Kind::Air, ..other }, bytes)]));
    let done = engine.restore(both).await.unwrap();
    assert_eq!(done.added, std::slice::from_ref(&made));
    assert_eq!(done.failed.len(), 1);
    let air = engine.shared.seed(&made).unwrap();
    assert_eq!((air.kind, air.paused, air.pause_reason), (Kind::Air, true, Some(PauseReason::Manual)));
}

/// The limits here would remove a finished torrent with its files the moment it starts: it
/// comes back with "stop" as its own action.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_the_limits_here_would_remove_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let hash = listed(&engine, dir.path()).await;
    let (mut seed, torrent) = copied(&engine).remove(0);
    engine.remove(&hash, false).await.unwrap();
    seed.finished_unix = Some(1);
    seed.uploaded_total = seed.total_bytes * 50;
    seed.category = Some("Not here".to_owned());
    seed.auto_tmm = true;
    seed.ratio_limit = Some(2.0);
    engine.shared.store.lock().settings.share.action = ShareAction::RemoveWithFiles;
    engine.restore(returning(vec![(seed, torrent)])).await.unwrap();
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.share.action, Some(ShareAction::Stop));
    assert_eq!((seed.category, seed.auto_tmm), (None, false));
}

/// Two categories cannot differ in the case alone: a torrent in "films" goes into the "Films" here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_category_is_found_whatever_its_case() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let hash = listed(&engine, dir.path()).await;
    let (mut seed, torrent) = copied(&engine).remove(0);
    engine.remove(&hash, false).await.unwrap();
    let films = Category { name: "Films".to_owned(), ..Category::default() };
    engine.set_categories(vec![films]).await.unwrap();
    (seed.category, seed.auto_tmm) = (Some("films".to_owned()), true);
    engine.restore(returning(vec![(seed, torrent)])).await.unwrap();
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!((seed.category.as_deref(), seed.auto_tmm), (Some("Films"), true));
}

/// Into a running session: it comes in stopped, nothing is read or written until it is started,
/// and then every piece is checked where the files are.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_of_a_copy_is_checked_when_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let hash = listed(&engine, dir.path()).await;
    let (mut seed, torrent) = copied(&engine).remove(0);
    engine.remove(&hash, false).await.unwrap();
    seed.finished_unix = Some(1);
    seed.marked_complete = true;
    let there = |seed: &Seed| Returning::new(seed.clone(), torrent.clone()).unwrap().files_there();
    assert!(!there(&seed));
    let new = Seed { finished_unix: None, ..seed.clone() };
    assert!(there(&new), "nothing of it has to be there yet");
    put(&seed.folder, &set_files());
    assert!(there(&seed));
    let s = session(&engine, dir.path()).await;
    // A bitfield left from before says nothing of the files there are now.
    let id = Id20::from_str(&hash).unwrap();
    let bitfield = dir.path().join("state/session-intake").join(format!("{id:?}.bitv"));
    fs::create_dir_all(bitfield.parent().unwrap()).unwrap();
    fs::write(&bitfield, [0xff]).unwrap();
    engine.restore(returning(vec![(seed.clone(), torrent.clone())])).await.unwrap();
    assert!(!bitfield.exists());
    let handle = async || {
        for _ in 0..500 {
            engine.shared.tick().await;
            if let Some(handle) = torrent_handle(Some(&s), &hash) {
                return handle;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("not in the session");
    };
    let torrent = handle().await;
    for _ in 0..5 {
        engine.shared.tick().await;
    }
    assert!(engine.shared.seed(&hash).unwrap().paused);
    assert_eq!(torrent.stats().progress_bytes, 0);

    engine.set_paused(&hash, false).await.unwrap();
    let total = seed.total_bytes;
    for _ in 0..500 {
        engine.shared.tick().await;
        let stats = handle().await.stats();
        if stats.finished && stats.progress_bytes == total {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("its files were not found whole");
}
