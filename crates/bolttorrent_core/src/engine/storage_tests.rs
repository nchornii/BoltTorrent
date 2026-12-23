//! Engine commands with an isolated store, no sessions, network or real downloads.
use super::*;
#[cfg(windows)]
use crate::engine::paths::check_output_paths;
use crate::adding::AddOptions;
use crate::share::{LimitChoice, SeedLimits, ShareAction};
use std::fs;

async fn download(engine: &Engine, root: &Path, name: &str, id: u8) -> anyhow::Result<String> {
    let mut bytes = format!(
        "d4:infod6:lengthi4e4:name{}:{}12:piece lengthi16384e6:pieces20:",
        name.len(),
        name
    )
    .into_bytes();
    bytes.extend([id; 20]);
    bytes.extend(b"ee");
    let torrent = root.join(format!("{id}.torrent"));
    fs::write(&torrent, bytes)?;
    let folder = root.join("in");
    fs::create_dir_all(&folder)?;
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
}

/// A download of three 4-byte files `m/a`, `m/b`, `m/c` into `root/<folder>`.
pub(super) async fn three_files(engine: &Engine, root: &Path, folder: &str) -> String {
    let mut bytes = b"d4:infod5:filesl".to_vec();
    for name in ["a", "b", "c"] {
        bytes.extend(format!("d6:lengthi4e4:pathl1:{name}ee").into_bytes());
    }
    bytes.extend(b"e4:name1:m12:piece lengthi16384e6:pieces20:");
    bytes.extend([7; 20]);
    bytes.extend(b"ee");
    let torrent = root.join("m.torrent");
    fs::write(&torrent, bytes).unwrap();
    let folder = root.join(folder);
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

/// `three_files`, finished, with `b` kept apart in `root/inc/m` and `a`, `c` in `root/in/m`.
pub(super) async fn kept_apart(root: &Path) -> (Engine, String) {
    let engine = offline(root);
    let hash = three_files(&engine, root, "in").await;
    for (dir, name) in [("in", "a"), ("inc", "b"), ("in", "c")] {
        let dir = root.join(dir).join("m");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(name), name).unwrap();
    }
    engine
        .shared
        .edit_seed(&hash, |s| {
            s.finished_unix = Some(2);
            s.split = Some(crate::store::Split {
                folder: root.join("inc").join("m"),
                files: [1].into(),
            });
            Ok(())
        })
        .unwrap();
    (engine, hash)
}

pub(super) async fn setup() -> (tempfile::TempDir, Engine, String) {
    let dir = tempfile::tempdir().unwrap();
    let engine = offline(dir.path());
    let hash = download(&engine, dir.path(), "file", 1).await.unwrap();
    (dir, engine, hash)
}

#[tokio::test]
async fn move_refuses_an_existing_partial_even_for_a_finished_file() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let target = root.join("out");
    fs::create_dir(&target).unwrap();
    fs::write(root.join("in/file"), b"done").unwrap();
    fs::write(target.join("file.!qB"), b"other").unwrap();
    assert!(engine.move_storage(&hash, target.clone()).await.is_err());
    assert_eq!(fs::read(root.join("in/file")).unwrap(), b"done");
    assert_eq!(fs::read(target.join("file.!qB")).unwrap(), b"other");
    assert_eq!(engine.shared.seed(&hash).unwrap().folder, root.join("in"));
}

#[tokio::test]
async fn completed_download_with_missing_source_keeps_its_folder() {
    let (dir, engine, hash) = setup().await;
    engine
        .shared
        .store
        .lock()
        .find_mut(&hash)
        .unwrap()
        .finished_unix = Some(2);
    assert!(
        engine
            .move_storage(&hash, dir.path().join("out"))
            .await
            .is_err()
    );
    assert_eq!(
        engine.shared.seed(&hash).unwrap().folder,
        dir.path().join("in")
    );
    assert!(engine.shared.moving.lock().is_empty());
}

#[tokio::test]
async fn move_never_carries_a_directory_in_place_of_a_file() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    fs::create_dir(root.join("in/file")).unwrap();
    fs::write(root.join("in/file/other"), b"keep").unwrap();
    assert!(engine.move_storage(&hash, root.join("out")).await.is_err());
    assert_eq!(fs::read(root.join("in/file/other")).unwrap(), b"keep");
}

#[tokio::test]
async fn downloads_cannot_claim_another_tasks_names_before_files_are_created() {
    let (dir, engine, _) = setup().await;
    let root = dir.path();
    assert!(download(&engine, root, "file", 2).await.is_err());
    assert!(download(&engine, root, "file.!qB", 3).await.is_err());
    let other = download(&engine, root, "other", 4).await.unwrap();
    assert!(
        engine
            .rename_path(&other, vec!["other".into()], "file".into())
            .await
            .is_err()
    );
}

/// A download may go into a folder that is a junction, and a torrent's own folder may be one.
/// A link further inside is still refused: the files would end up elsewhere.
#[cfg(windows)]
#[test]
fn the_chosen_folder_may_be_a_junction_but_not_one_inside() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    fs::create_dir_all(&real).unwrap();
    let junction = |at: &Path| {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(at)
            .arg(&real)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(made.success());
    };
    let chosen = dir.path().join("chosen");
    junction(&chosen);
    let mut bytes = b"d4:infod5:filesld6:lengthi1e4:pathl3:sub1:aeee4:name1:n12:piece lengthi16384e6:pieces20:".to_vec();
    bytes.extend([0; 20]);
    bytes.extend(b"ee");
    let meta = Metainfo::parse(&bytes).unwrap();
    check_output_paths(&chosen, &meta).unwrap();
    assert_eq!(
        path_key(&chosen.join("sub/a")).unwrap(),
        path_key(&real.join("sub/a")).unwrap(),
        "whose files are there is compared by where the link leads"
    );
    let plain = dir.path().join("plain");
    fs::create_dir(&plain).unwrap();
    junction(&plain.join("sub"));
    assert!(check_output_paths(&plain, &meta).is_err());
    fs::write(dir.path().join("file"), b"x").unwrap();
    assert!(check_output_paths(&dir.path().join("file"), &meta).is_err());
}

/// One damaged .torrent of Air's must not stop every download: only its own folder is closed.
#[tokio::test]
async fn a_damaged_torrent_in_air_closes_only_its_folder() {
    let (dir, engine, hash) = setup().await;
    let sh = &engine.shared;
    let meta = sh.metainfo(&hash).unwrap();
    let air = dir.path().join("air");
    let torrent = dir.path().join("air.torrent");
    fs::write(&torrent, [0; 64]).unwrap();
    sh.store.lock().seeds.push(Seed {
        info_hash: "cd".repeat(20),
        name: "Original".into(),
        folder: air.clone(),
        torrent_file: torrent,
        kind: Kind::Air,
        ..Seed::default()
    });
    sh.check_download_paths(&dir.path().join("in"), &meta).unwrap();
    for folder in [air.clone(), air.join("inside")] {
        let error = format!("{:#}", sh.check_download_paths(&folder, &meta).unwrap_err());
        assert!(error.contains("being seeded in Air (Original)"), "{error}");
    }
    // The answer kept while a session starts is the same, and goes with the guard.
    let kept = sh.remember_air_files();
    assert!(sh.check_download_paths(&air, &meta).is_err());
    sh.store.lock().seeds.pop();
    assert!(sh.check_download_paths(&air, &meta).is_err());
    drop(kept);
    sh.check_download_paths(&air, &meta).unwrap();
}

#[tokio::test]
async fn removing_with_files_refuses_ambiguous_names() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    fs::write(root.join("in/file"), b"keep").unwrap();
    fs::write(root.join("in/file.!qB"), b"part").unwrap();
    assert!(engine.remove(&hash, true).await.is_err());
    assert_eq!(fs::read(root.join("in/file")).unwrap(), b"keep");
    assert_eq!(fs::read(root.join("in/file.!qB")).unwrap(), b"part");
    engine.remove(&hash, false).await.unwrap();
}

/// The files of another torrent stay, Air's and a download's, whoever is asked to go with them;
/// the refusal speaks of the files, not of a folder to choose. Without the files it leaves.
#[tokio::test]
async fn removing_with_files_leaves_those_another_torrent_uses() {
    for kind in [Kind::Air, Kind::Intake] {
        let (dir, engine, hash) = setup().await;
        let sh = &engine.shared;
        let file = dir.path().join("in/file");
        fs::write(&file, b"data").unwrap();
        let mut other = sh.seed(&hash).unwrap();
        other.info_hash = "cd".repeat(20);
        other.name = "The other one".into();
        other.display_name = None;
        other.kind = kind;
        let mut meta = (*sh.metainfo(&hash).unwrap()).clone();
        meta.info_hash = other.info_hash.clone();
        sh.metadata.lock().insert(other.info_hash.clone(), Arc::new(meta));
        sh.store.lock().seeds.push(other);
        let used = engine.files_in_use(vec![hash.clone(), "ef".repeat(20)]).await.unwrap();
        assert_eq!(used.len(), 1, "{kind:?}: told beforehand");
        assert_eq!((used[0].by.as_str(), used[0].air), ("The other one", kind == Kind::Air));
        let batch = engine.remove_many(vec![hash.clone()], true, true).await.unwrap();
        assert!(batch.done.is_empty(), "{kind:?}");
        assert_eq!(
            batch.failed,
            [(
                hash.clone(),
                "The files were not deleted, because the torrent \"The other one\" uses them too. \
                 To take this one off the list, remove it without its files"
                    .to_owned()
            )],
            "{kind:?}"
        );
        assert!(sh.seed(&hash).is_ok() && file.exists(), "{kind:?}: nothing changed");
        // Who looks for a folder is still told to choose another one.
        let meta = sh.metainfo(&hash).unwrap();
        let folder = format!("{:#}", sh.check_download_paths(&dir.path().join("in"), &meta).unwrap_err());
        assert!(folder.ends_with("Choose a different folder"), "{kind:?}: {folder}");
        engine.remove(&hash, false).await.unwrap();
        assert!(file.exists(), "{kind:?}");
    }
}

/// Deleting can take long, and Windows can ask a question: the engine's lock is free by then
/// (the adapter is checked under it), and the files stay reserved.
#[tokio::test]
async fn files_are_deleted_without_holding_the_engine() {
    let (dir, engine, hash) = setup().await;
    let sh = &engine.shared;
    let file = dir.path().join("in/file");
    fs::write(&file, b"data").unwrap();
    let deletion = {
        let _guard = sh.op_lock.lock().await;
        sh.remove_locked(&hash, true, true).await.unwrap()
    };
    assert!(sh.seed(&hash).is_err());
    assert!(file.exists(), "left for after the lock");
    let (folder, meta) = sh.deleting.lock().get(&hash).cloned().unwrap();
    let taken = sh.check_download_paths(&folder, &meta).unwrap_err();
    assert!(format!("{taken:#}").contains("still being deleted"), "{taken:#}");
    sh.delete_content(deletion).await.unwrap();
    assert!(!file.exists());
    assert!(sh.check_download_paths(&folder, &meta).is_ok());
}

/// The torrent is off the list when its files are deleted: what stays is said as it is, also
/// in the journal, and the other files still go.
#[cfg(windows)]
#[tokio::test]
async fn files_that_cannot_be_deleted_are_told() {
    use std::os::windows::fs::OpenOptionsExt;
    let (dir, engine, hash) = setup().await;
    let file = dir.path().join("in").join("file");
    fs::write(&file, b"data").unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&file).unwrap();
    let error = format!("{:#}", engine.remove(&hash, true).await.unwrap_err());
    assert!(
        error.starts_with("Removed from the list, but 1 of 1 files could not be deleted"),
        "{error}"
    );
    assert!(error.contains("os error 32") && error.contains(file.to_str().unwrap()), "{error}");
    assert!(engine.shared.seed(&hash).is_err());
    assert!(engine.events().iter().any(|e| e.text == error));
    drop(held);

    let files = [file.clone(), dir.path().join("in/other")];
    for f in &files {
        fs::write(f, b"data").unwrap();
    }
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&file).unwrap();
    let kept = crate::adding::delete(&files);
    assert_eq!(kept.len(), 1);
    assert!(!files[1].exists());
    drop(held);
}

/// Many at once: the files go after the list is saved and without the lock, and the report
/// tells a torrent that is gone while a file of it stayed from one that could not be removed.
#[cfg(windows)]
#[tokio::test]
async fn many_removed_with_files_say_which_files_stayed() {
    use std::os::windows::fs::OpenOptionsExt;
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let sh = &engine.shared;
    let other = download(&engine, root, "other", 2).await.unwrap();
    let moving = download(&engine, root, "moving", 3).await.unwrap();
    for name in ["file", "other", "moving"] {
        fs::write(root.join("in").join(name), b"data").unwrap();
    }
    sh.moving.lock().insert(moving.clone(), root.join("out"));
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(root.join("in/file"))
        .unwrap();

    let hashes = vec![hash.clone(), other.clone(), moving.clone()];
    let (batch, deletions) = sh.take_off(hashes, true, false).await.unwrap();
    assert!(sh.op_lock.try_lock().is_ok());
    assert_eq!(batch.done.len(), 2);
    assert_eq!(deletions.len(), 2);
    assert_eq!(batch.failed[0].0, moving);
    assert!(root.join("in/other").exists(), "left for after the lock");
    assert_eq!(sh.deleting.lock().len(), 2);
    for deletion in deletions {
        let gone = deletion.seed.info_hash.clone();
        assert_eq!(sh.delete_content(Some(deletion)).await.is_err(), gone == hash);
    }
    assert!(!root.join("in/other").exists() && root.join("in/moving").exists());
    assert!(sh.deleting.lock().is_empty());
    drop(held);

    // The same through the command.
    let again = download(&engine, root, "file", 1).await.unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(root.join("in/file"))
        .unwrap();
    let batch = engine.remove_many(vec![again.clone()], true, false).await.unwrap();
    assert_eq!(batch.done, std::slice::from_ref(&again));
    assert!(batch.failed.is_empty());
    assert!(batch.left[0].1.starts_with("Removed from the list, but 1 of 1"));
    drop(held);
}

/// Without a Recycle Bin nothing is deleted, so the torrent stays in the list with its files.
#[cfg(windows)]
#[tokio::test]
async fn a_drive_without_a_recycle_bin_keeps_the_torrent_in_the_list() {
    let (_dir, engine, hash) = setup().await;
    let drive = ('D'..='Z')
        .rev()
        .map(|l| PathBuf::from(format!("{l}:\\")))
        .find(|root| !root.exists())
        .expect("a free drive letter");
    engine.shared.store.lock().settings.adding.remove_mode = crate::adding::RemoveMode::RecycleBin;
    engine
        .shared
        .edit_seed(&hash, |s| {
            s.folder = drive.join("dl");
            Ok(())
        })
        .unwrap();
    let error = format!("{:#}", engine.remove(&hash, true).await.unwrap_err());
    assert!(error.contains("without a Recycle Bin"), "{error}");
    assert!(engine.shared.seed(&hash).is_ok());
}

#[tokio::test]
async fn changing_the_share_action_cancels_an_already_queued_deletion() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    fs::write(root.join("in/file"), b"keep").unwrap();
    engine
        .shared
        .edit_seed(&hash, |s| {
            s.finished_unix = Some(1);
            Ok(())
        })
        .unwrap();
    let limits = |action| SeedLimits {
        seed_time_mins: LimitChoice::Own(0),
        action: Some(action),
        ..SeedLimits::default()
    };
    engine
        .set_share_limits(&hash, limits(ShareAction::RemoveWithFiles))
        .await
        .unwrap();
    assert_eq!(
        engine.shared.share_watch.lock().removals,
        [(hash.clone(), true)]
    );
    engine
        .set_share_limits(&hash, limits(ShareAction::Stop))
        .await
        .unwrap();
    let (queued, files) = engine.shared.share_watch.lock().removals.pop().unwrap();
    engine.shared.remove_at_limit(&queued, files).await.unwrap();
    assert!(engine.shared.seed(&hash).is_ok());
    assert_eq!(fs::read(root.join("in/file")).unwrap(), b"keep");
    engine
        .set_share_limits(&hash, limits(ShareAction::Remove))
        .await
        .unwrap();
    engine.shared.remove_at_limit(&hash, true).await.unwrap();
    assert!(engine.shared.seed(&hash).is_ok());
    engine.shared.remove_at_limit(&hash, false).await.unwrap();
    assert!(engine.shared.seed(&hash).is_err());
    assert_eq!(fs::read(root.join("in/file")).unwrap(), b"keep");
}

/// "Delete with files" chosen in Settings used to take every download that was already stopped
/// at its limit, at once and without a word.
#[tokio::test]
async fn downloads_already_at_their_limit_are_counted_and_can_be_kept() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    fs::write(root.join("in/file"), b"keep").unwrap();
    let edit = |f: fn(&mut Seed)| {
        engine
            .shared
            .edit_seed(&hash, |s| {
                f(s);
                Ok(())
            })
            .unwrap();
    };
    edit(|s| {
        s.finished_unix = Some(1);
        s.set_pause_reason(Some(PauseReason::Ratio));
        s.seeding_secs = 3600;
        s.set_share_limits(SeedLimits::default());
    });
    let try_ = |action, mins| crate::share::ShareTry {
        share: crate::share::ShareSettings { action, ..Default::default() },
        ratio: None,
        seed_time_mins: mins,
        categories: None,
    };
    let with = ShareAction::RemoveWithFiles;
    assert_eq!(engine.would_remove(&try_(with, Some(60))), [(hash.clone(), true)]);
    assert_eq!(engine.would_remove(&try_(ShareAction::Remove, Some(60))), [(hash.clone(), false)]);
    assert_eq!(engine.would_remove(&try_(with, Some(61))), [], "not there yet");
    assert_eq!(engine.would_remove(&try_(ShareAction::Stop, Some(60))), []);
    edit(|s| s.set_pause_reason(Some(PauseReason::Manual)));
    assert_eq!(engine.would_remove(&try_(with, Some(60))), [], "paused by hand");
    edit(|s| s.set_pause_reason(Some(PauseReason::Ratio)));

    engine.keep_at_limit(vec![hash.clone()]).await.unwrap();
    assert_eq!(engine.would_remove(&try_(with, Some(60))), []);
    engine.set_share_settings(try_(with, None).share).await.unwrap();
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.share.action, Some(ShareAction::Stop));
    engine.shared.remove_at_limit(&hash, true).await.unwrap();
    assert!(engine.shared.seed(&hash).is_ok());
}

/// A folder made for a tracker, then shared with a friend by a link: it is the same torrent, so the
/// one that is there answers, and its announce address with the owner's key stays out of the link.
#[tokio::test]
async fn a_friends_link_has_no_trackers_key() {
    let (dir, engine, _) = setup().await;
    let folder = dir.path().join("Photos");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("one.jpg"), vec![7; 50_000]).unwrap();
    let make = |output: &str, trackers: Vec<String>| CreateRequest {
        path: folder.clone(),
        output: dir.path().join(output),
        trackers,
        seed: Some(Kind::Intake),
        ..Default::default()
    };
    let key = "http://tracker.example/0123456789abcdef/announce";
    let first = engine.create_torrent(make("a.torrent", vec![key.into()])).await.unwrap();
    assert!(first.seed_error.is_none(), "{first:?}");
    let again = engine.create_torrent(make("b.torrent", Vec::new())).await.unwrap();
    assert_eq!(again.info_hash, first.info_hash);
    assert!(again.seed_error.is_some_and(|e| e.contains("already in the list")));
    let link = engine.magnet_link(&first.info_hash).unwrap();
    assert!(link.contains("0123456789abcdef"), "the person's own link has it: {link}");
    let link = engine.bare_link(&first.info_hash).unwrap();
    assert_eq!(link, format!("magnet:?xt=urn:btih:{}&dn=Photos", first.info_hash));
}

/// The same for limits given to one torrent: "delete with files" is the global action, and its own
/// limit, or the global one it goes back to, is one it is past already.
#[tokio::test]
async fn a_torrents_own_limit_that_removes_it_at_once_is_known_before() {
    let (_dir, engine, hash) = setup().await;
    let edit = |f: &dyn Fn(&mut Seed)| {
        engine.shared.edit_seed(&hash, |s| { f(s); Ok(()) }).unwrap();
    };
    let own = |ratio| SeedLimits { ratio, ..SeedLimits::default() };
    edit(&|s| {
        s.finished_unix = Some(1);
        s.uploaded_total = s.total_bytes * 3 / 2;
        s.set_share_limits(own(LimitChoice::Unlimited));
    });
    engine.update_settings(|s| {
        s.share.action = ShareAction::RemoveWithFiles;
        s.default_ratio_limit = Some(1.0);
        Ok(())
    }).await.unwrap();
    let due = |ratio| {
        let one = crate::share::TorrentTry { info_hash: hash.clone(), limits: own(ratio), category: None };
        engine.would_remove_these(&[one])
    };
    assert_eq!(due(LimitChoice::Own(1.0)), [(hash.clone(), true)]);
    assert_eq!(due(LimitChoice::Global), [(hash.clone(), true)]);
    assert_eq!(due(LimitChoice::Own(0.0)), [(hash.clone(), true)], "«не раздавать»");
    assert_eq!(due(LimitChoice::Own(2.0)), []);
    assert_eq!(due(LimitChoice::Unlimited), []);
    edit(&|s| s.finished_unix = None);
    assert_eq!(due(LimitChoice::Own(1.0)), [], "it is still downloading");
}

#[tokio::test]
async fn session_pause_survives_individual_resume_and_force_start() {
    let (_dir, engine, hash) = setup().await;
    engine
        .pause_session(Some(Kind::Intake), true)
        .await
        .unwrap();
    engine.set_paused(&hash, false).await.unwrap();
    assert_eq!(
        engine.shared.seed(&hash).unwrap().pause_reason,
        Some(PauseReason::Session)
    );
    engine.set_forced(&hash, true).await.unwrap();
    assert_eq!(
        engine.shared.seed(&hash).unwrap().pause_reason,
        Some(PauseReason::Session)
    );
    engine
        .pause_session(Some(Kind::Intake), false)
        .await
        .unwrap();
    assert_eq!(engine.shared.seed(&hash).unwrap().pause_reason, None);
}

#[test]
fn both_move_paths_preserve_a_destination_created_after_preflight() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("source");
    let dst = dir.path().join("existing");
    fs::write(&src, b"data").unwrap();
    fs::write(&dst, b"keep").unwrap();
    let mut progress = MoveProgress {
        name: "file",
        total: 4,
        done: 0,
        logged: Instant::now(),
        share: &Default::default(),
    };
    assert!(move_file(&src, &dst, &mut progress, None).is_err());
    assert!(copy_to_volume(&src, &dst, &mut progress, None).is_err());
    assert_eq!(fs::read(&dst).unwrap(), b"keep");
    assert_eq!(fs::read(&src).unwrap(), b"data");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    let new = dir.path().join("new");
    copy_to_volume(&src, &new, &mut progress, None).unwrap();
    assert_eq!(fs::read(new).unwrap(), b"data");
    assert!(!src.exists());
}

/// A copy to another drive keeps the Mark-of-the-Web and the time of the file, and the parts of
/// a sparse file that were never written take no room there either.
#[cfg(windows)]
#[test]
fn a_copy_to_another_drive_keeps_the_mark_and_the_holes() {
    const MIB: u64 = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let (src, dst) = (dir.path().join("source"), dir.path().join("copy"));
    let file = fs::File::create_new(&src).unwrap();
    librqbit::storage::filesystem::mark_file_sparse(&file);
    file.set_len(64 * MIB).unwrap();
    std::os::windows::fs::FileExt::seek_write(&file, b"data", 40 * MIB + 5).unwrap();
    drop(file);
    crate::behaviour::mark_of_the_web(&src, None).unwrap();
    let original = fs::read(&src).unwrap();
    let time = fs::metadata(&src).unwrap().modified().unwrap();
    let mut progress = MoveProgress {
        name: "file",
        total: 64 * MIB,
        done: 0,
        logged: Instant::now(),
        share: &MoveShare::default(),
    };
    copy_to_volume(&src, &dst, &mut progress, None).unwrap();
    assert!(fs::read(&dst).unwrap() == original);
    assert_eq!(fs::metadata(&dst).unwrap().modified().unwrap(), time);
    assert!(crate::behaviour::read_zone_identifier(&dst).unwrap().contains("ZoneId=3"));
    let room = crate::disk::room_taken(&dst, 64 * MIB);
    assert!(room <= 2 * MIB, "{room}");
}

#[test]
fn rollback_only_returns_the_files_actually_transferred() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("in");
    let dst = dir.path().join("out");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file.!qB"), b"data").unwrap();
    let files = vec![("file".into(), 4), ("file.!qB".into(), 4)];
    let journal = Journal::begin(dir.path(), "move", &src, &dst, &files).unwrap();
    journal.transfer("file").unwrap();
    fs::write(dst.join("file"), b"keep").unwrap();
    journal.undo("file").unwrap();
    assert_eq!(fs::read(src.join("file.!qB")).unwrap(), b"data");
    assert_eq!(fs::read(dst.join("file")).unwrap(), b"keep");
    assert!(!src.join("file").exists());
}

#[tokio::test]
async fn failed_save_returns_data_and_releases_the_move() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let src = root.join("in/file.!qB");
    fs::write(&src, b"data").unwrap();
    let list = engine.data_dir().join("seeds.json");
    fs::rename(&list, root.join("original.json")).unwrap();
    fs::create_dir(&list).unwrap();
    assert!(engine.move_storage(&hash, root.join("out")).await.is_err());
    assert_eq!(fs::read(&src).unwrap(), b"data");
    assert!(!root.join("out/file.!qB").exists());
    assert_eq!(engine.shared.seed(&hash).unwrap().folder, root.join("in"));
    assert!(engine.shared.moving.lock().is_empty());
}

#[tokio::test]
async fn a_move_while_disconnected_drops_the_old_layout_before_renaming() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let seed = engine.shared.seed(&hash).unwrap();
    engine
        .shared
        .disk_layout(&seed, &engine.shared.metainfo(&hash).unwrap());
    fs::write(root.join("in/file.!qB"), b"data").unwrap();
    engine.move_storage(&hash, root.join("out")).await.unwrap();
    fs::write(root.join("in/file.!qB"), b"keep").unwrap();
    engine
        .rename_path(&hash, vec!["file".into()], "renamed".into())
        .await
        .unwrap();
    assert_eq!(fs::read(root.join("out/renamed.!qB")).unwrap(), b"data");
    assert_eq!(fs::read(root.join("in/file.!qB")).unwrap(), b"keep");
    let reopened = offline(root);
    assert_eq!(
        reopened.shared.seed(&hash).unwrap().folder,
        root.join("out")
    );
    assert_eq!(
        reopened.shared.metainfo(&hash).unwrap().files[0].path,
        ["renamed"]
    );
}

#[test]
fn shutdown_waits_for_an_in_flight_move_to_save_its_new_folder() {
    for timed in [false, true] {
        shutdown_during_move(timed);
    }
}

fn shutdown_during_move(timed: bool) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(1)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (dir, engine, hash) = setup().await;
        let root = dir.path();
        fs::write(root.join("in/file"), b"data").unwrap();
        // Occupy the only blocking thread until the move has detached the download.
        let (release, wait) = tokio::sync::oneshot::channel();
        let blocked = tokio::task::spawn_blocking(move || wait.blocking_recv());
        let moved = engine.move_storage(&hash, root.join("out"));
        tokio::task::yield_now().await;
        assert!(engine.shared.moving.lock().contains_key(&hash));
        let state = || engine.snapshot().torrents[0].state.clone();
        assert_eq!(state(), SeedState::Moving { fraction: 0.0 });
        engine.shared.move_shares.lock()[&hash].set(1, 4);
        engine.shared.publish();
        assert_eq!(state(), SeedState::Moving { fraction: 0.25 });
        assert!(engine.moves_running());
        let shutdown = async {
            if timed {
                engine.shutdown_with_timeout(Duration::ZERO).await;
            } else {
                engine.shutdown().await;
            }
        };
        tokio::pin!(shutdown);
        assert!(futures::poll!(&mut shutdown).is_pending());
        release.send(()).unwrap();
        blocked.await.unwrap().unwrap();
        shutdown.await;
        assert!(!engine.moves_running());
        let store = Store::load(engine.data_dir().join("seeds.json")).unwrap();
        assert_eq!(store.find(&hash).unwrap().folder, root.join("out"));
        assert_eq!(fs::read(root.join("out/file")).unwrap(), b"data");
        moved.await.unwrap();
        assert!(engine.shared.move_shares.lock().is_empty());
        engine.shared.publish();
        assert!(!matches!(engine.snapshot().torrents[0].state, SeedState::Moving { .. }));
    });
}

#[tokio::test]
async fn unfinished_download_neither_moves_nor_reports_a_stale_completion() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    fs::write(root.join("in/file"), b"data").unwrap();
    let sh = &engine.shared;
    sh.store.lock().settings.move_completed_to = Some(root.join("out"));
    sh.pending_moves.lock().push_back(PendingMove {
        hash: hash.clone(),
        from: root.join("in"),
        finished_unix: 1,
        done_event: true,
    });
    sh.run_pending_moves().await;
    assert_eq!(sh.seed(&hash).unwrap().folder, root.join("in"));
    assert!(
        engine
            .events()
            .iter()
            .all(|e| e.kind != EventKind::DownloadDone)
    );
}

/// Quitting waits for the move that runs, not for all those behind it: they are made after the
/// next start.
#[tokio::test]
async fn quitting_starts_no_more_moves() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let sh = &engine.shared;
    fs::write(root.join("in/file"), b"data").unwrap();
    sh.store.lock().settings.move_completed_to = Some(root.join("out"));
    {
        let mut store = sh.store.lock();
        let seed = store.find_mut(&hash).unwrap();
        (seed.finished_unix, seed.move_due, seed.done_due) = (Some(2), true, true);
    }
    sh.pending_moves.lock().push_back(PendingMove {
        hash: hash.clone(),
        from: root.join("in"),
        finished_unix: 2,
        done_event: true,
    });
    assert!(!engine.moves_running());
    engine.hold_new_moves();
    sh.run_pending_moves().await;
    let seed = sh.seed(&hash).unwrap();
    assert_eq!(seed.folder, root.join("in"));
    assert!(seed.move_due && seed.done_due);
}

/// The Mark-of-the-Web changes a file, so it waits until the finished download has moved.
#[cfg(windows)]
#[tokio::test]
async fn the_mark_of_the_web_waits_for_the_move() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let sh = &engine.shared;
    fs::write(root.join("in/file"), b"data").unwrap();
    sh.store.lock().settings.move_completed_to = Some(root.join("out"));
    sh.store.lock().find_mut(&hash).unwrap().finished_unix = Some(2);
    sh.pending_moves.lock().push_back(PendingMove {
        hash: hash.clone(),
        from: root.join("in"),
        finished_unix: 2,
        done_event: true,
    });
    sh.motw.lock().push(hash.clone());
    sh.run_motw();
    assert_eq!(*sh.motw.lock(), std::slice::from_ref(&hash), "still due");
    sh.run_pending_moves().await;
    assert!(sh.moving_soon.lock().is_empty());
    sh.run_motw();
    assert!(sh.motw.lock().is_empty());
    let moved = root.join("out/file");
    for _ in 0..200 {
        if crate::behaviour::read_zone_identifier(&moved).is_some() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no mark on {}", moved.display());
}

/// A download in the folder for incomplete ones stays there when its category (so its own
/// folder) changes: only where it goes when it is finished is another place now.
#[tokio::test]
async fn an_unfinished_download_goes_to_its_new_folder_when_it_is_finished() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let sh = &engine.shared;
    fs::write(root.join("in/file.!qB"), b"da").unwrap();
    sh.edit_seed(&hash, |s| {
        s.final_folder = Some(root.join("old"));
        Ok(())
    })
    .unwrap();
    sh.store.lock().settings.adding.save_path = Some(root.join("new"));
    engine.set_auto_tmm(&hash, true).await.unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!(seed.folder, root.join("in"));
    assert_eq!(seed.final_folder, Some(root.join("new")));
    assert!(root.join("in/file.!qB").exists());
}

/// A download whose files are in two folders for a while (`Seed::split`): kept so over a
/// restart, its names taken in both, its files moved from both and gathered into its own.
#[tokio::test]
async fn files_kept_apart_are_found_and_moved_from_both_folders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash) = kept_apart(root).await;
    drop(engine);
    let engine = offline(root);
    let sh = &engine.shared;
    let seed = sh.seed(&hash).unwrap();
    let (home, apart) = (root.join("in/m"), root.join("inc/m"));
    assert_eq!(seed.folder, home);
    assert_eq!(seed.file_folder(1), apart);
    assert_eq!(seed.file_folder(2), home);
    let meta = sh.metainfo(&hash).unwrap();
    paths::ensure_files_in_place(&seed, &meta).unwrap();
    fs::rename(apart.join("b"), root.join("b")).unwrap();
    assert!(paths::ensure_files_in_place(&seed, &meta).is_err(), "looked for where it is");
    fs::rename(root.join("b"), apart.join("b")).unwrap();

    // Another download cannot take the name of the file kept apart.
    let mut bytes = b"d4:infod6:lengthi4e4:name1:b12:piece lengthi16384e6:pieces20:".to_vec();
    bytes.extend([9; 20]);
    bytes.extend(b"ee");
    let other = Metainfo::parse(&bytes).unwrap();
    let taken = format!("{:#}", sh.check_download_paths(&apart, &other).unwrap_err());
    assert!(taken.contains("belongs to the download"), "{taken}");
    sh.check_download_paths(&root.join("inc/other"), &other).unwrap();

    // Moved: from both folders, which go when empty.
    engine.move_storage(&hash, root.join("out")).await.unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!((seed.folder.clone(), seed.split.clone()), (root.join("out/m"), None));
    for name in ["a", "b", "c"] {
        assert_eq!(fs::read(root.join("out/m").join(name)).unwrap(), name.as_bytes());
    }
    assert!(!home.exists() && !apart.exists());
    assert!(root.join("inc").exists(), "the folder it was put into stays");

    // Gathered: only the file kept apart moves, into the download's folder.
    fs::create_dir_all(&apart).unwrap();
    fs::rename(root.join("out/m/b"), apart.join("b")).unwrap();
    sh.edit_seed(&hash, |s| {
        s.split = Some(crate::store::Split {
            folder: apart.clone(),
            files: [1].into(),
        });
        Ok(())
    })
    .unwrap();
    sh.move_if_current(&hash, None, None).await.unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!((seed.folder.clone(), seed.split.clone()), (root.join("out/m"), None));
    assert_eq!(fs::read(root.join("out/m/b")).unwrap(), b"b");
    assert!(!apart.exists());
    let again = sh.move_if_current(&hash, None, None).await.unwrap_err();
    assert!(format!("{again:#}").contains("already in"), "{again:#}");
}

/// Files chosen later in a download that is in its own folder download in the folder for
/// incomplete downloads, while one is set: only those on the disk nowhere yet. When the download
/// is finished they come into its folder, and only then is it done.
#[tokio::test]
async fn files_chosen_later_download_in_the_folder_for_incomplete_ones() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = three_files(&engine, root, "in").await;
    let (home, apart) = (root.join("in/m"), root.join("inc/m"));
    sh.edit_seed(&hash, |s| {
        s.only_files = Some(vec![0]);
        s.finished_unix = Some(2);
        Ok(())
    })
    .unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("a"), b"a").unwrap();
    // No folder for incomplete downloads: at home, as before.
    engine.set_only_files(&hash, vec![0, 1]).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().split, None);
    engine.set_only_files(&hash, vec![0]).await.unwrap();

    engine
        .set_disk_options(false, Some(root.join("inc")), true, false)
        .await
        .unwrap();
    let layout = sh.disk_layout(&sh.seed(&hash).unwrap(), &sh.metainfo(&hash).unwrap());
    // On the disk at home already (a piece it shares with a chosen file): it stays there.
    fs::write(home.join("c.!qB"), b"").unwrap();
    engine.set_only_files(&hash, vec![0, 1, 2]).await.unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!(
        seed.split,
        Some(crate::store::Split {
            folder: apart.clone(),
            files: [1].into()
        })
    );
    assert_eq!(seed.file_folder(2), home);
    assert_eq!(seed.finished_unix, None);
    assert_eq!(layout.folder_of(1), Some(apart.clone()), "the open layout makes it there");
    assert_eq!(layout.folder_of(2), Some(home.clone()));
    let row = &engine.files(&hash).unwrap()[1];
    assert_eq!(row.folder.as_deref(), Some(apart.as_path()));
    // Not chosen any more and chosen again: where it was put.
    engine.set_only_files(&hash, vec![0, 2]).await.unwrap();
    engine.set_only_files(&hash, vec![0, 1, 2]).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().file_folder(1), apart);

    // Finished: it comes home, then the download is done.
    fs::create_dir_all(&apart).unwrap();
    fs::write(apart.join("b"), b"b").unwrap();
    {
        let mut store = sh.store.lock();
        let seed = store.find_mut(&hash).unwrap();
        (seed.finished_unix, seed.move_due, seed.done_due) = (Some(3), true, true);
    }
    sh.pending_moves.lock().push_back(PendingMove {
        hash: hash.clone(),
        from: home.clone(),
        finished_unix: 3,
        done_event: true,
    });
    sh.run_pending_moves().await;
    let seed = sh.seed(&hash).unwrap();
    assert_eq!((seed.split.clone(), seed.move_due), (None, false));
    assert_eq!(fs::read(home.join("b")).unwrap(), b"b");
    assert!(!apart.exists());
    assert!(engine.events().iter().any(|e| e.kind == EventKind::DownloadDone));
}

/// A download in the folder for incomplete ones, `a` and `b` there, its own folder `dl/m`.
async fn still_downloading(root: &Path) -> (Engine, String, Arc<crate::disk::DiskLayout>) {
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = three_files(&engine, root, "inc").await;
    sh.edit_seed(&hash, |s| {
        s.final_folder = Some(root.join("dl"));
        Ok(())
    })
    .unwrap();
    let inc = root.join("inc/m");
    fs::create_dir_all(&inc).unwrap();
    for name in ["a", "b"] {
        fs::write(inc.join(name), name).unwrap();
    }
    let seed = sh.seed(&hash).unwrap();
    let layout = sh.disk_layout(&seed, &sh.metainfo(&hash).unwrap());
    (engine, hash, layout)
}

/// A finished file goes to the download's own folder by itself (issue #1): renamed on its
/// drive, or copied to another one, read from the copy once it is whole, the original deleted
/// only after the list is saved. The move of the rest leaves it there.
#[tokio::test]
async fn a_finished_file_moves_to_its_folder_by_itself() {
    for other_drive in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (engine, hash, layout) = still_downloading(root).await;
        let sh = &engine.shared;
        let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
        if other_drive {
            crate::disk::OTHER_DRIVE.lock().push(home.clone());
        }
        let job = files::FileMove {
            hash: hash.clone(),
            files: [0].into(),
            from: inc.clone(),
            to: home.clone(),
        };
        sh.try_move_files(&job).await.unwrap();
        let seed = sh.seed(&hash).unwrap();
        assert_eq!((seed.folder.clone(), seed.file_folder(0)), (inc.clone(), home.as_path()));
        assert_eq!(fs::read(home.join("a")).unwrap(), b"a");
        assert!(!inc.join("a").exists(), "the original went");
        assert_eq!(layout.on_disk(0), Some(home.join("a")), "read from its new place");
        assert_eq!(layout.folder_of(1), Some(inc.clone()));
        assert!(!journal::path_of(engine.data_dir(), &hash).exists());
        assert!(sh.moving.lock().is_empty());
        let moved = fs::read_dir(engine.data_dir().join("moves")).unwrap().count();
        assert_eq!(moved, 0, "no receipt is left");

        // Kept over a restart; the move of the rest takes only the rest.
        drop(engine);
        let engine = offline(root);
        let sh = &engine.shared;
        assert_eq!(sh.seed(&hash).unwrap().file_folder(0), home);
        engine.move_storage(&hash, root.join("dl")).await.unwrap();
        let seed = sh.seed(&hash).unwrap();
        assert_eq!((seed.folder.clone(), seed.split.clone()), (home.clone(), None));
        assert_eq!(fs::read(home.join("a")).unwrap(), b"a");
        assert_eq!(fs::read(home.join("b")).unwrap(), b"b");
        assert!(!inc.exists());
        crate::disk::OTHER_DRIVE.lock().retain(|d| d != &home);
    }
}

/// A move that cannot be saved puts the file back where the list has it: a copy goes, the
/// original stays.
#[tokio::test]
async fn a_file_move_that_cannot_be_saved_is_undone() {
    for other_drive in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (engine, hash, _layout) = still_downloading(root).await;
        let sh = &engine.shared;
        let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
        if other_drive {
            crate::disk::OTHER_DRIVE.lock().push(home.clone());
        }
        let list = engine.data_dir().join("seeds.json");
        fs::rename(&list, root.join("original.json")).unwrap();
        fs::create_dir(&list).unwrap();
        let job = files::FileMove {
            hash: hash.clone(),
            files: [0].into(),
            from: inc.clone(),
            to: home.clone(),
        };
        assert!(sh.try_move_files(&job).await.is_err());
        assert_eq!(fs::read(inc.join("a")).unwrap(), b"a");
        assert!(!home.join("a").exists());
        assert_eq!(sh.seed(&hash).unwrap().split, None);
        assert!(!journal::path_of(engine.data_dir(), &hash).exists());
        assert!(sh.moving.lock().is_empty() && sh.held_moves.lock().is_empty());
        crate::disk::OTHER_DRIVE.lock().retain(|d| d != &home);
    }
}

/// Files already in the download's own folder follow it when that folder changes (automatic
/// mode, a category), all together, whether files move one by one or not.
#[tokio::test]
async fn files_moved_already_follow_a_new_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let sh = &engine.shared;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    assert!(sh.next_file_move().is_none(), "nothing apart, nothing to follow");
    let job = files::FileMove {
        hash: hash.clone(),
        files: [0].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    sh.try_move_files(&job).await.unwrap();
    assert!(sh.next_file_move().is_none(), "where it belongs");
    sh.edit_seed(&hash, |s| {
        s.final_folder = Some(root.join("films"));
        Ok(())
    })
    .unwrap();
    let job = sh.next_file_move().unwrap();
    assert_eq!((job.from.clone(), job.to.clone()), (home.clone(), root.join("films/m")));
    sh.try_move_files(&job).await.unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!(seed.file_folder(0), root.join("films/m"));
    assert_eq!(fs::read(root.join("films/m/a")).unwrap(), b"a");
    assert!(!home.exists(), "its old folder goes once empty");
    assert!(inc.join("b").exists());
}

/// The files kept apart follow a new folder of a download that was not in its session: the
/// network was down when the program started and came up while they moved, so the session's
/// start passed the download by. It joins its session after the move; one with an error stays
/// out. Before, it stayed out without a word, waiting for the network, until a restart.
#[tokio::test]
async fn a_download_moved_out_of_its_session_joins_it_after_the_move() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let sh = &engine.shared;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    let job = files::FileMove {
        hash: hash.clone(),
        files: [0].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    sh.try_move_files(&job).await.unwrap();
    let options = || SessionOptions {
        dht: None,
        disable_trackers: true,
        disable_local_service_discovery: true,
        listen: None,
        ..Default::default()
    };
    let session = Session::new_with_opts(root.join("unused"), options()).await.unwrap();
    let follow = |to: &str| {
        sh.edit_seed(&hash, |s| {
            s.final_folder = Some(root.join(to));
            Ok(())
        })
        .unwrap();
        // Never in the session: no layout.
        sh.layouts.lock().remove(&hash);
        sh.view.lock().sessions.intake = Some(session.clone());
        sh.next_file_move().expect("its files follow")
    };
    // One with an error stays out.
    sh.seed_errors.lock().insert(hash.clone(), "Its files are elsewhere".into());
    sh.try_move_files(&follow("films")).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().file_folder(0), root.join("films/m"));
    assert!(torrent_handle(Some(&session), &hash).is_none(), "an error keeps it out");
    sh.seed_errors.lock().remove(&hash);
    sh.try_move_files(&follow("shows")).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().file_folder(0), root.join("shows/m"));
    assert!(torrent_handle(Some(&session), &hash).is_some(), "in its session after the move");
    assert!(sh.seed_errors.lock().is_empty(), "{:?}", sh.seed_errors.lock());
    sh.view.lock().sessions.intake = None;
    session.stop().await;
}

/// Review of #1: every file went one by one (the worker moved the last one before `collect` saw
/// the download finished), then the queued move of the finished download runs. The list names
/// the folder the files are in, and nothing is left to move.
#[tokio::test]
async fn the_last_file_moved_by_itself_leaves_the_list_right() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let sh = &engine.shared;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    fs::write(inc.join("c"), b"c").unwrap();
    for i in 0..3usize {
        let job = files::FileMove {
            hash: hash.clone(),
            files: [i].into(),
            from: inc.clone(),
            to: home.clone(),
        };
        sh.try_move_files(&job).await.unwrap();
    }
    {
        let mut store = sh.store.lock();
        let seed = store.find_mut(&hash).unwrap();
        (seed.finished_unix, seed.move_due, seed.done_due) = (Some(3), true, true);
    }
    sh.pending_moves.lock().push_back(PendingMove {
        hash: hash.clone(),
        from: inc.clone(),
        finished_unix: 3,
        done_event: true,
    });
    sh.run_pending_moves().await;
    let seed = sh.seed(&hash).unwrap();
    assert_eq!(seed.final_folder, None, "final_folder must be cleared once every file is home");
    assert_eq!(seed.folder, home, "the record must name the folder the files are in");
    assert_eq!((seed.split, seed.move_due), (None, false));
    assert!(!inc.exists(), "the folder it downloaded in goes");
    drop(engine);
    // Nothing to do at the next start either.
    let engine = offline(root);
    assert!(engine.shared.next_file_move().is_none());
    let error = engine.move_storage(&hash, root.join("dl")).await.unwrap_err();
    assert!(format!("{error:#}").contains("already in"), "{error:#}");
}

/// Review of #1: a file kept apart that is not on disk by its own name (`.!qB` after a check
/// found it damaged) and the folder changes. Out of its session it goes by the name it has, and
/// the list says where it is.
#[tokio::test]
async fn a_file_written_again_follows_a_new_folder_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let sh = &engine.shared;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    let job = files::FileMove {
        hash: hash.clone(),
        files: [0].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    sh.try_move_files(&job).await.unwrap();
    // Downloading there again after a check: the unfinished name. Out of its session now: no
    // layout has it open.
    fs::rename(home.join("a"), home.join("a.!qB")).unwrap();
    sh.layouts.lock().remove(&hash);
    sh.edit_seed(&hash, |s| {
        s.final_folder = Some(root.join("films"));
        Ok(())
    })
    .unwrap();
    if let Some(job) = sh.next_file_move() {
        sh.try_move_files(&job).await.unwrap();
    }
    let seed = sh.seed(&hash).unwrap();
    assert!(
        seed.file_folder(0).join("a.!qB").exists() || seed.file_folder(0).join("a").exists(),
        "the record points at a folder without the file"
    );
}

/// Review of #1: "check again when finished" while the files of the download move: it waits
/// for the move instead of being dropped.
#[tokio::test]
async fn a_check_on_completion_waits_for_a_move() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let sh = &engine.shared;
    sh.moving.lock().insert(hash.clone(), root.join("dl/m"));
    sh.placing.rechecks.lock().push(hash.clone());
    let _guard = sh.op_lock.lock().await;
    assert!(!sh.run_placing().await, "not checked while it moves");
    assert_eq!(*sh.placing.rechecks.lock(), vec![hash.clone()]);
    sh.moving.lock().remove(&hash);
    assert!(sh.run_placing().await, "checked once the move is over");
    assert!(sh.placing.rechecks.lock().is_empty());
}

/// Review of #2: the choice of new files is taken back after the session made one of them in
/// the folder for incomplete downloads. That one stays there on the list too; the others come
/// home, in the list and in the layout alike.
#[tokio::test]
async fn a_choice_taken_back_keeps_list_and_layout_together() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = three_files(&engine, root, "in").await;
    let (home, apart) = (root.join("in/m"), root.join("inc/m"));
    sh.edit_seed(&hash, |s| {
        s.only_files = Some(vec![0]);
        s.finished_unix = Some(2);
        Ok(())
    })
    .unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("a"), b"a").unwrap();
    engine
        .set_disk_options(false, Some(root.join("inc")), true, false)
        .await
        .unwrap();
    let layout = sh.disk_layout(&sh.seed(&hash).unwrap(), &sh.metainfo(&hash).unwrap());
    let new = {
        let _guard = sh.op_lock.lock().await;
        let seed = sh.seed(&hash).unwrap();
        sh.keep_new_files_apart(&seed, &[0, 1, 2]).unwrap().unwrap()
    };
    assert_eq!(new, [1, 2].into());
    // The session made `b` meanwhile.
    fs::create_dir_all(&apart).unwrap();
    fs::write(apart.join("b.!qB"), b"").unwrap();
    sh.forget_new_files_apart(&hash, &new);
    let seed = sh.seed(&hash).unwrap();
    assert_eq!(seed.file_folder(1), apart);
    assert_eq!(seed.file_folder(2), home);
    assert_eq!(layout.folder_of(1), Some(apart.clone()));
    assert_eq!(layout.folder_of(2), Some(home.clone()));
}

/// Review of #2: the choice of new files is taken back while seeds.json cannot be saved, the save
/// failing right after one that worked: once when the layout refused the new files (it has opened
/// `b` at home once), once when the session opened `c` in the folder for incomplete downloads in
/// the moment before they came home. The list and the layout agree all the same, and the next save
/// that works writes the list as they have it. Before, the list said one folder and the layout
/// wrote in the other.
#[tokio::test]
async fn a_choice_taken_back_while_saves_fail_keeps_list_and_layout_together() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = three_files(&engine, root, "in").await;
    let (home, apart) = (root.join("in/m"), root.join("inc/m"));
    sh.edit_seed(&hash, |s| {
        s.only_files = Some(vec![0]);
        s.finished_unix = Some(2);
        Ok(())
    })
    .unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("a"), b"a").unwrap();
    engine
        .set_disk_options(false, Some(root.join("inc")), true, false)
        .await
        .unwrap();
    let list = engine.data_dir().join("seeds.json");
    let agree = |layout: &crate::disk::DiskLayout| {
        let seed = sh.seed(&hash).unwrap();
        for i in [1, 2] {
            assert_eq!(layout.folder_of(i).as_deref(), Some(seed.file_folder(i)), "file {i}");
        }
    };

    // The layout refuses them; the save that takes the choice back fails.
    let layout = sh.disk_layout(&sh.seed(&hash).unwrap(), &sh.metainfo(&hash).unwrap());
    layout.moved_to(1, &home.join("b"), &home);
    crate::store::saves_fail_after(&list, 1);
    assert!(engine.set_only_files(&hash, vec![0, 1, 2]).await.is_err());
    agree(&layout);
    assert_eq!(layout.folder_of(2), Some(home.clone()));
    crate::store::saves_work_again(&list);
    engine.save_now();
    let seed = saved(&dir, "seeds.json").find(&hash).cloned().unwrap();
    assert_eq!((seed.file_folder(1), seed.file_folder(2)), (home.as_path(), home.as_path()));

    // Apart, and `c` opened there just before they come home; the save after that fails.
    let layout = sh.disk_layout(&sh.seed(&hash).unwrap(), &sh.metainfo(&hash).unwrap());
    let new = {
        let _guard = sh.op_lock.lock().await;
        let seed = sh.seed(&hash).unwrap();
        sh.keep_new_files_apart(&seed, &[0, 1, 2]).unwrap().unwrap()
    };
    assert_eq!(new, [1, 2].into());
    layout.moved_to(2, &apart.join("c"), &apart);
    crate::store::saves_fail_after(&list, 1);
    sh.forget_new_files_apart(&hash, &new);
    agree(&layout);
    assert_eq!(layout.folder_of(1), Some(home.clone()), "the other one comes home");
    crate::store::saves_work_again(&list);
    engine.save_now();
    let seed = saved(&dir, "seeds.json").find(&hash).cloned().unwrap();
    assert_eq!((seed.file_folder(1), seed.file_folder(2)), (home.as_path(), apart.as_path()));
}

/// A choice of new files that the layout refuses (it has opened `b` at home once, deleted by
/// hand since; or a file appeared there meanwhile) is refused and taken back, and the engine
/// goes on: nothing waits for a lock it holds itself.
#[tokio::test]
async fn a_choice_the_layout_refuses_is_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = three_files(&engine, root, "in").await;
    let home = root.join("in/m");
    sh.edit_seed(&hash, |s| {
        s.only_files = Some(vec![0]);
        s.finished_unix = Some(2);
        Ok(())
    })
    .unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("a"), b"a").unwrap();
    engine
        .set_disk_options(false, Some(root.join("inc")), true, false)
        .await
        .unwrap();
    let layout = sh.disk_layout(&sh.seed(&hash).unwrap(), &sh.metainfo(&hash).unwrap());
    // Opened by the session once (a piece it shares with `a`), deleted by hand since.
    layout.moved_to(1, &home.join("b"), &home);
    {
        let _guard = sh.op_lock.lock().await;
        let (shared, seed) = (sh.clone(), sh.seed(&hash).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        // On a thread of its own: a lock taken twice would stop this one for good.
        std::thread::spawn(move || {
            let _ = tx.send(shared.keep_new_files_apart(&seed, &[0, 1, 2]).is_err());
        });
        let refused = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the engine stopped: a lock it holds was taken again");
        assert!(refused);
    }
    // The layout never took them apart: the list keeps them at home too.
    let seed = sh.seed(&hash).unwrap();
    for i in [1, 2] {
        assert_eq!(layout.folder_of(i).as_deref(), Some(seed.file_folder(i)), "file {i}");
    }
}

/// Review of #1: a file another program holds (no sharing of deletion) is not moved, nothing
/// changes for it, and the other files still move.
#[cfg(windows)]
#[tokio::test]
async fn a_file_another_program_holds_stays_and_the_others_move() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, layout) = still_downloading(root).await;
    let sh = &engine.shared;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ only
        .open(inc.join("a"))
        .unwrap();
    let job = |i: usize| files::FileMove {
        hash: hash.clone(),
        files: [i].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    assert!(sh.try_move_files(&job(0)).await.is_err());
    assert_eq!(fs::read(inc.join("a")).unwrap(), b"a");
    assert!(!home.join("a").exists());
    assert_eq!(sh.seed(&hash).unwrap().file_folder(0), inc);
    assert_eq!(layout.folder_of(0), Some(inc.clone()));
    assert!(!journal::path_of(engine.data_dir(), &hash).exists());
    assert!(sh.moving.lock().is_empty() && sh.held_moves.lock().is_empty());
    sh.try_move_files(&job(1)).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().file_folder(1), home);
    drop(held);
    sh.try_move_files(&job(0)).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().file_folder(0), home);
}

/// Review of #1: copied to another drive while another program holds the original: the list
/// has the copy, the original stays on record and goes once it is free; no other move of the
/// download starts before.
#[cfg(windows)]
#[tokio::test]
async fn an_original_another_program_holds_goes_later() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, layout) = still_downloading(root).await;
    let sh = &engine.shared;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    crate::disk::OTHER_DRIVE.lock().push(home.clone());
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ only
        .open(inc.join("a"))
        .unwrap();
    let job = files::FileMove {
        hash: hash.clone(),
        files: [0].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    sh.try_move_files(&job).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().file_folder(0), home);
    assert_eq!(layout.on_disk(0), Some(home.join("a")));
    assert!(inc.join("a").exists(), "held open");
    assert!(journal::path_of(engine.data_dir(), &hash).exists(), "kept on record");
    assert!(sh.moving.lock().is_empty() && sh.held_moves.lock().is_empty());
    let error = engine.move_storage(&hash, root.join("films")).await.unwrap_err();
    assert!(format!("{error:#}").contains("another program"), "{error:#}");
    let job = files::FileMove {
        hash: hash.clone(),
        files: [1].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    assert!(sh.try_move_files(&job).await.is_err(), "not before the original is gone");
    drop(held);
    sh.try_move_files(&job).await.unwrap();
    assert!(!inc.join("a").exists());
    assert_eq!(fs::read(home.join("a")).unwrap(), b"a");
    assert_eq!(sh.seed(&hash).unwrap().file_folder(1), home);
    assert!(!journal::path_of(engine.data_dir(), &hash).exists());
    crate::disk::OTHER_DRIVE.lock().retain(|d| d != &home);
}

/// The worker and the move of the finished download end a left move at the same moment (both
/// run in the same tick): one does it, the other waits for it, and neither fails. Before, the
/// second found the manifest half gone in about one try out of ten.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_left_original_is_settled_by_one_at_a_time() {
    use std::os::windows::fs::OpenOptionsExt;
    for _ in 0..60 {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (engine, hash, _layout) = still_downloading(root).await;
        let sh = &engine.shared;
        let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
        crate::disk::OTHER_DRIVE.lock().push(home.clone());
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ only
            .open(inc.join("a"))
            .unwrap();
        let job = files::FileMove {
            hash: hash.clone(),
            files: [0].into(),
            from: inc.clone(),
            to: home.clone(),
        };
        sh.try_move_files(&job).await.unwrap();
        drop(held);
        let (a, b) = tokio::join!(sh.settle_leftover(&hash, true), sh.settle_leftover(&hash, true));
        for result in [a, b] {
            if let Err(e) = result {
                assert!(e.downcast_ref::<MoveBusy>().is_some(), "{e:#}");
            }
        }
        assert!(!inc.join("a").exists());
        assert!(!journal::path_of(engine.data_dir(), &hash).exists());
        crate::disk::OTHER_DRIVE.lock().retain(|d| d != &home);
    }
}

/// An original another program keeps open after its file was copied to another drive is tried
/// a few times. Then the row and the events name it, the download's other files move again, it
/// is tried later and after a restart, and checking the download again deletes it at once when
/// it is free. The list and the copy agree all along. Before, every later move of the download
/// waited without a word for as long as the program held the file.
#[cfg(windows)]
#[tokio::test]
async fn an_original_that_stays_is_told_and_holds_up_no_other_move() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    crate::disk::OTHER_DRIVE.lock().push(home.clone());
    let original = inc.join("a");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ only
        .open(&original)
        .unwrap();
    let job = |i: usize| files::FileMove {
        hash: hash.clone(),
        files: [i].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    let named = original.display().to_string();
    let told = |engine: &Engine| {
        let events = engine.events();
        let of = |e: &&Event| e.kind == EventKind::TorrentError && e.text.contains(&named);
        events.iter().filter(of).count()
    };
    let note = |engine: &Engine| {
        engine.shared.publish();
        engine.snapshot().torrents[0].note.clone()
    };
    let moves = engine.data_dir().join("moves");
    let manifests = || -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&moves)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".json") || n.ends_with(".left"))
            .collect();
        names.sort();
        names
    };
    let sh = &engine.shared;
    sh.try_move_files(&job(0)).await.unwrap();
    for _ in 1..files::LEFTOVER_TRIES {
        assert!(sh.settle_leftover(&hash, true).await.is_err(), "the others wait a while");
    }
    assert_eq!((note(&engine), told(&engine)), (None, 0));
    sh.settle_leftover(&hash, true).await.unwrap();
    let text = note(&engine).expect("on the row");
    assert!(text.contains(&named) && text.contains("Check again"), "{text}");
    assert_eq!(told(&engine), 1);
    assert!(!journal::path_of(engine.data_dir(), &hash).exists());
    assert_eq!(manifests().len(), 1, "set aside: {:?}", manifests());
    assert!(manifests()[0].ends_with(".left"));
    // The other files move, and the list has the copy.
    sh.try_move_files(&job(1)).await.unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!((seed.file_folder(0), seed.file_folder(1)), (home.as_path(), home.as_path()));
    assert_eq!(fs::read(home.join("a")).unwrap(), b"a");
    assert!(original.exists());
    // Tried again while it is held: told once.
    sh.settle_left_now(&hash).await;
    assert!(original.exists() && note(&engine).is_some());
    assert_eq!(told(&engine), 1);

    // After a restart it is tried again and told again.
    drop(engine);
    let engine = offline(root);
    engine.shared.settle_left_now(&hash).await;
    assert!(original.exists() && note(&engine).is_some());
    assert_eq!(manifests().len(), 1);
    // Free now: checking the download again deletes it (the check itself needs a session).
    drop(held);
    let _ = engine.recheck(&hash).await;
    assert!(!original.exists());
    assert_eq!(note(&engine), None);
    assert!(manifests().is_empty(), "{:?}", manifests());
    assert_eq!(fs::read_dir(&moves).unwrap().count(), 0, "no receipt is left");
    assert_eq!(fs::read(home.join("a")).unwrap(), b"a");
    assert_eq!(engine.shared.seed(&hash).unwrap().file_folder(0), home);
    crate::disk::OTHER_DRIVE.lock().retain(|d| d != &home);
}

/// A file whose original another program still holds after its move is not renamed while that
/// move waits to be ended: its manifest names the file, and after a restart it would be an
/// "Unknown file in move manifest" and the download an interrupted move. Once the manifest is set
/// aside the rename goes, the original is named in the events and stays, and a restart finds
/// nothing wrong.
#[cfg(windows)]
#[tokio::test]
async fn a_file_is_not_renamed_while_its_original_waits_to_go() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    crate::disk::OTHER_DRIVE.lock().push(home.clone());
    let original = inc.join("a");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ only
        .open(&original)
        .unwrap();
    let sh = &engine.shared;
    let job = files::FileMove {
        hash: hash.clone(),
        files: [0].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    sh.try_move_files(&job).await.unwrap();
    let error = engine
        .rename_path(&hash, vec!["a".into()], "z".into())
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("another program"), "{error:#}");
    assert!(home.join("a").exists() && !home.join("z").exists());
    for _ in 0..files::LEFTOVER_TRIES {
        let _ = sh.settle_leftover(&hash, true).await;
    }
    engine
        .rename_path(&hash, vec!["a".into()], "z".into())
        .await
        .unwrap();
    assert_eq!(fs::read(home.join("z")).unwrap(), b"a");
    sh.settle_left_now(&hash).await;
    assert!(original.exists(), "not known for the moved file any more: it stays");
    let named = original.display().to_string();
    let told = engine.events().iter().any(|e| {
        e.kind == EventKind::TorrentError && e.text.contains(&named) && e.text.contains("another name")
    });
    assert!(told, "named in the events");
    sh.publish();
    assert_eq!(engine.snapshot().torrents[0].note, None);
    drop(held);
    drop(engine);
    let engine = offline(root);
    let sh = &engine.shared;
    assert!(sh.held_moves.lock().is_empty() && sh.seed_errors.lock().is_empty());
    let left: Vec<_> = fs::read_dir(engine.data_dir().join("moves"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(left.is_empty(), "nothing left to settle: {left:?}");
    assert!(original.exists());
    crate::disk::OTHER_DRIVE.lock().retain(|d| d != &home);
}

/// The manifest of a saved move that cannot be deleted, nor put aside (another program has it
/// open): after a few tries the row and the events say so, and checking the download again ends
/// it at once once it is free. Before, the download's moves waited without a word.
#[cfg(windows)]
#[tokio::test]
async fn a_manifest_that_cannot_go_is_told() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let sh = &engine.shared;
    let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
    crate::disk::OTHER_DRIVE.lock().push(home.clone());
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ only
        .open(inc.join("a"))
        .unwrap();
    let job = |i: usize| files::FileMove {
        hash: hash.clone(),
        files: [i].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    sh.try_move_files(&job(0)).await.unwrap();
    let manifest = journal::path_of(engine.data_dir(), &hash);
    let open = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ only
        .open(&manifest)
        .unwrap();
    drop(held);
    let note = || {
        sh.publish();
        engine.snapshot().torrents[0].note.clone()
    };
    for _ in 0..files::LEFTOVER_TRIES {
        assert!(sh.settle_leftover(&hash, true).await.is_err());
    }
    assert!(!inc.join("a").exists(), "the original went");
    let text = note().expect("on the row");
    assert!(text.starts_with("A move of its files cannot be ended") && text.contains("Check again"), "{text}");
    let told = engine.events().iter().filter(|e| e.text == text).count();
    assert_eq!(told, 1);
    assert!(sh.try_move_files(&job(1)).await.is_err(), "its slot is taken");
    drop(open);
    sh.settle_left_now(&hash).await;
    assert_eq!(note(), None);
    assert!(!manifest.exists());
    sh.try_move_files(&job(1)).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().file_folder(1), home);
    crate::disk::OTHER_DRIVE.lock().retain(|d| d != &home);
}

/// A download taken off the list, with its files or without, while another program holds the
/// original of a file it moved to another drive: the events name the original with its path and
/// what to do (there is no download to check again), it is tried again later and after a
/// restart, and it goes once it is free. Before, it was forgotten: it stayed for good, unnamed.
#[cfg(windows)]
#[tokio::test]
async fn an_original_held_when_its_download_is_taken_off_goes_once_free() {
    use std::os::windows::fs::OpenOptionsExt;
    for files in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (engine, hash, _layout) = still_downloading(root).await;
        let (inc, home) = (root.join("inc/m"), root.join("dl/m"));
        crate::disk::OTHER_DRIVE.lock().push(home.clone());
        let original = inc.join("a");
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ only
            .open(&original)
            .unwrap();
        let job = files::FileMove {
            hash: hash.clone(),
            files: [0].into(),
            from: inc.clone(),
            to: home.clone(),
        };
        engine.shared.try_move_files(&job).await.unwrap();
        engine.remove(&hash, files).await.unwrap();
        let named = original.display().to_string();
        let told = |engine: &Engine| -> Vec<Event> {
            let of = |e: &Event| e.kind == EventKind::TorrentError && e.text.contains(&named);
            engine.events().into_iter().filter(of).collect()
        };
        let moves = engine.data_dir().join("moves");
        let records = || -> Vec<String> {
            fs::read_dir(&moves)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".json") || n.ends_with(".left"))
                .collect()
        };
        engine.shared.settle_left_now(&hash).await;
        assert!(original.exists(), "held");
        let events = told(&engine);
        assert_eq!(events.len(), 1, "with files {files}: {events:?}");
        assert_eq!(events[0].name.as_deref(), Some("m"));
        let text = &events[0].text;
        assert!(text.ends_with(". Close the program that holds it, or delete it yourself"), "{text}");
        assert_eq!(records().len(), 1, "{:?}", records());
        assert!(records()[0].ends_with(".left"), "{:?}", records());
        // Tried again while it is held: told once.
        engine.shared.settle_left_now(&hash).await;
        assert!(original.exists());
        assert_eq!(told(&engine).len(), 1);

        drop(engine);
        let engine = offline(root);
        engine.shared.settle_left_now(&hash).await;
        assert!(original.exists(), "held");
        assert_eq!(records().len(), 1, "{:?}", records());
        drop(held);
        engine.shared.settle_left_now(&hash).await;
        assert!(!original.exists(), "with files {files}");
        assert_eq!(home.join("a").exists(), !files);
        let left: Vec<_> = fs::read_dir(&moves).unwrap().flatten().map(|e| e.file_name()).collect();
        assert!(left.is_empty(), "no record nor receipt is left: {left:?}");
        crate::disk::OTHER_DRIVE.lock().retain(|d| d != &home);
    }
}

/// A single file kept apart that cannot follow a new folder of its download (a file of that
/// name is there) waits like any failed move: the worker does not try it again at once, over
/// and over.
#[tokio::test]
async fn a_single_file_that_cannot_follow_waits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash, _layout) = still_downloading(root).await;
    let sh = &engine.shared;
    let (inc, home, films) = (root.join("inc/m"), root.join("dl/m"), root.join("films/m"));
    let job = files::FileMove {
        hash: hash.clone(),
        files: [0].into(),
        from: inc.clone(),
        to: home.clone(),
    };
    sh.try_move_files(&job).await.unwrap();
    sh.edit_seed(&hash, |s| {
        s.final_folder = Some(root.join("films"));
        Ok(())
    })
    .unwrap();
    fs::create_dir_all(&films).unwrap();
    fs::write(films.join("a"), b"theirs").unwrap();
    assert!(sh.next_file_move().is_some(), "it is to follow");
    sh.start_file_moves();
    let deadline = Instant::now() + Duration::from_secs(10);
    while sh.next_file_move().is_some() {
        assert!(Instant::now() < deadline, "the failed move is tried again at once");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(fs::read(films.join("a")).unwrap(), b"theirs");
    assert_eq!(fs::read(home.join("a")).unwrap(), b"a");
    assert_eq!(sh.seed(&hash).unwrap().file_folder(0), home);
}

/// Removing with its files takes each from where it is, and nothing of that name elsewhere.
#[tokio::test]
async fn removing_takes_files_kept_apart_from_their_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (engine, hash) = kept_apart(root).await;
    fs::write(root.join("in/m/b"), b"not ours").unwrap();
    engine.remove(&hash, true).await.unwrap();
    assert!(!root.join("in/m/a").exists() && !root.join("in/m/c").exists());
    assert!(!root.join("inc/m").exists());
    assert_eq!(fs::read(root.join("in/m/b")).unwrap(), b"not ours");
    assert!(root.join("inc").exists());
}

#[tokio::test]
async fn failed_session_resume_keeps_the_session_and_each_pause_intact() {
    let (dir, engine, hash) = setup().await;
    engine.pause_session(None, true).await.unwrap();
    let list = engine.data_dir().join("seeds.json");
    fs::rename(&list, dir.path().join("original.json")).unwrap();
    fs::create_dir(&list).unwrap();
    assert!(engine.pause_session(None, false).await.is_err());
    assert!(engine.session_paused(Some(Kind::Intake)));
    assert!(engine.session_paused(Some(Kind::Air)));
    assert_eq!(
        engine.shared.seed(&hash).unwrap().pause_reason,
        Some(PauseReason::Session)
    );
}

#[tokio::test]
async fn completion_respects_a_manual_move_and_reports_only_after_the_move() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let sh = &engine.shared;
    let other = download(&engine, root, "other", 2).await.unwrap();
    fs::write(root.join("in/file"), b"data").unwrap();
    fs::write(root.join("in/other"), b"also").unwrap();
    sh.store.lock().settings.move_completed_to = Some(root.join("out"));
    for h in [&hash, &other] {
        sh.store.lock().find_mut(h).unwrap().finished_unix = Some(2);
        sh.waits_to_move(h);
        sh.pending_moves.lock().push_back(PendingMove {
            hash: h.clone(),
            from: root.join("in"),
            finished_unix: 2,
            done_event: true,
        });
    }
    sh.publish();
    assert!(engine.snapshot().torrents.iter().all(|t| t.move_waits));
    engine
        .move_storage(&hash, root.join("manual"))
        .await
        .unwrap();
    sh.run_pending_moves().await;
    sh.publish();
    assert!(!engine.snapshot().torrents.iter().any(|t| t.move_waits));
    assert_eq!(fs::read(root.join("manual/file")).unwrap(), b"data");
    assert_eq!(fs::read(root.join("out/other")).unwrap(), b"also");
    assert_eq!(
        engine
            .events()
            .iter()
            .filter(|e| e.kind == EventKind::DownloadDone)
            .count(),
        2
    );
}

#[tokio::test]
async fn older_overlapping_records_block_both_owners_and_keep_shared_data() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    let other = download(&engine, root, "other", 2).await.unwrap();
    engine
        .shared
        .edit_seed(&other, |s| {
            s.renames.insert(0, vec!["file".into()]);
            Ok(())
        })
        .unwrap();
    fs::write(root.join("in/file"), b"keep").unwrap();
    let reopened = offline(root);
    let sh = &reopened.shared;
    let conflicts = sh.saved_download_conflicts(&sh.store.lock().seeds);
    assert!(conflicts.contains_key(&hash) && conflicts.contains_key(&other));
    assert!(reopened.remove(&hash, true).await.is_err());
    assert_eq!(fs::read(root.join("in/file")).unwrap(), b"keep");
    reopened.remove(&other, false).await.unwrap();
    reopened.remove(&hash, true).await.unwrap();
    assert!(!root.join("in/file").exists());
}

fn saved(dir: &tempfile::TempDir, name: &str) -> crate::store::Store {
    // A copy: `Store::load` of the backup must not look for a backup of its own.
    let copy = tempfile::tempdir().unwrap();
    let path = copy.path().join("seeds.json");
    fs::copy(dir.path().join("state").join(name), &path).unwrap();
    crate::store::Store::load(path).unwrap()
}

/// A command on the whole list is one change of it: the copy kept beside the list is the list
/// as it was before the command, not one of many steps on the way.
#[tokio::test]
async fn a_command_on_many_torrents_saves_the_list_once() {
    let (dir, engine, first) = setup().await;
    let mut hashes = vec![first];
    for id in 2..=12 {
        let name = format!("file{id}");
        hashes.push(download(&engine, dir.path(), &name, id).await.unwrap());
    }
    let paused = |name: &str| {
        let seeds = saved(&dir, name).seeds;
        seeds.iter().filter(|s| s.pause_reason == Some(PauseReason::Manual)).count()
    };
    let in_list = |name: &str| saved(&dir, name).seeds.len();
    engine.save_now();

    let mut wanted = hashes.clone();
    wanted.push("ffff".into());
    let batch = engine.set_paused_many(wanted, true).await.unwrap();
    assert_eq!(batch.done.len(), hashes.len());
    assert_eq!(batch.failed.len(), 1, "{batch:?}");
    assert_eq!(batch.failed[0].0, "ffff");
    assert!(batch.failed[0].1.contains("not found"), "{batch:?}");
    assert_eq!((paused("seeds.json"), paused("seeds.json.bak")), (hashes.len(), 0));
    let again = engine.pause_all(None, true).await.unwrap();
    assert_eq!(again, Batch::default(), "nothing is left to pause");

    let edits = hashes.iter().map(|hash| TorrentMeta {
        hash: hash.clone(),
        name: None,
        category: None,
        tags: vec![" new ".into(), "new".into()],
    });
    let batch = engine.set_torrents_meta(edits.collect()).await.unwrap();
    assert_eq!((batch.done.len(), batch.failed.len()), (hashes.len(), 0));
    assert!(saved(&dir, "seeds.json").seeds.iter().all(|s| s.tags == ["new"]));
    assert!(saved(&dir, "seeds.json.bak").seeds.iter().all(|s| s.tags.is_empty()));

    let gone = hashes.split_off(2);
    let batch = engine.remove_many(gone.clone(), false, true).await.unwrap();
    assert_eq!((batch.done.len(), batch.failed.len()), (gone.len(), 0));
    assert_eq!((in_list("seeds.json"), in_list("seeds.json.bak")), (2, 12));
    assert_eq!(engine.snapshot().torrents.len(), 2);
}

/// "Pause all" and "Resume all" are about what runs and what was paused by hand. A download
/// done at its limit keeps its state and its limits; resumed on purpose it seeds without them.
#[tokio::test]
async fn resume_all_leaves_the_finished_ones_and_their_limits_alone() {
    let (dir, engine, done) = setup().await;
    let other = download(&engine, dir.path(), "other", 2).await.unwrap();
    {
        let mut store = engine.shared.store.lock();
        store.settings.default_ratio_limit = Some(2.0);
        let seed = store.find_mut(&done).unwrap();
        seed.finished_unix = Some(5);
        seed.uploaded_total = 1_000;
        seed.share.ratio_global = true;
        seed.set_pause_reason(Some(PauseReason::Ratio));
    }
    let reason = |hash: &str| engine.shared.seed(hash).unwrap().pause_reason;
    let follows = |hash: &str| engine.shared.seed(hash).unwrap().share.ratio_global;
    let only = std::slice::from_ref::<String>;

    assert_eq!(engine.pause_all(None, true).await.unwrap().done, only(&other));
    assert_eq!(reason(&done), Some(PauseReason::Ratio));
    assert_eq!(engine.pause_all(None, false).await.unwrap().done, only(&other));
    assert_eq!(reason(&done), Some(PauseReason::Ratio));
    assert!(follows(&done));

    // Both picked: the paused one is what "resume" was for.
    engine.set_paused(&other, true).await.unwrap();
    let both = vec![done.clone(), other.clone()];
    let batch = engine.set_paused_many(both.clone(), false).await.unwrap();
    assert_eq!(batch.done, only(&other));
    assert!(batch.unlimited.is_empty() && follows(&done));
    // Nothing else to resume among them: the finished one it is, and its limit goes.
    let batch = engine.set_paused_many(both, false).await.unwrap();
    assert_eq!(batch.unlimited, only(&done));
    assert_eq!(reason(&done), None);
    assert!(!follows(&done));
}

/// Issue #39: for somebody at the window a finished download past its limits is not started to
/// stop again at once: it stays as it is, whatever had stopped it, and is told, so that one
/// question asks about all of them. The answer seeds them on without limits. "Resume all" leaves
/// such ones paused too, and tells them.
#[tokio::test]
async fn the_window_hears_of_the_ones_past_their_limits() {
    let (dir, engine, at_limit) = setup().await;
    let by_hand = download(&engine, dir.path(), "by-hand", 2).await.unwrap();
    let other = download(&engine, dir.path(), "other", 3).await.unwrap();
    let limit = |v: Option<f32>| engine.shared.store.lock().settings.default_ratio_limit = v;
    let edit = |hash: &str, f: &dyn Fn(&mut crate::store::Seed)| {
        f(engine.shared.store.lock().find_mut(hash).unwrap())
    };
    limit(Some(2.0));
    for (hash, reason) in [(&at_limit, PauseReason::Ratio), (&by_hand, PauseReason::Manual)] {
        edit(hash, &|seed| {
            seed.finished_unix = Some(5);
            seed.uploaded_total = 1_000;
            seed.share.ratio_global = true;
            if reason == PauseReason::Manual {
                // Started as it is, it would leave the list together with its files.
                seed.share.action = Some(crate::ShareAction::RemoveWithFiles);
            }
            seed.set_pause_reason(Some(reason));
        });
    }
    let reason = |hash: &str| engine.shared.seed(hash).unwrap().pause_reason;
    let follows = |hash: &str| engine.shared.seed(hash).unwrap().share.ratio_global;
    let hits = |hash: &str| {
        engine.shared.publish();
        let snap = engine.snapshot();
        snap.torrents.iter().find(|t| t.info_hash == hash).unwrap().limits_hit
    };
    assert!(hits(&at_limit).ratio && hits(&by_hand).ratio && !hits(&other).any());

    engine.set_paused(&other, true).await.unwrap();
    let all = vec![at_limit.clone(), by_hand.clone(), other.clone()];
    let batch = engine.resume(all).await.unwrap();
    assert_eq!(batch.done, std::slice::from_ref(&other));
    assert_eq!(batch.past_limit, [at_limit.clone(), by_hand.clone()]);
    assert_eq!(reason(&at_limit), Some(PauseReason::Ratio));
    assert_eq!(reason(&by_hand), Some(PauseReason::Manual));
    assert_ne!(reason(&other), Some(PauseReason::Manual), "the others go on");

    let batch = engine.pause_all(None, false).await.unwrap();
    assert_eq!((batch.done.len(), batch.past_limit), (0, vec![by_hand.clone()]));
    assert_eq!(reason(&by_hand), Some(PauseReason::Manual));

    // The limit raised since: there is seeding to do, so nothing to ask.
    limit(Some(1_000.0));
    let batch = engine.resume(vec![by_hand.clone()]).await.unwrap();
    assert_eq!((batch.done, batch.past_limit.len()), (vec![by_hand.clone()], 0));
    assert!(follows(&by_hand) && batch.unlimited.is_empty());

    // The answer to the question: both seed on, without any limit.
    limit(Some(2.0));
    edit(&by_hand, &|seed| seed.set_pause_reason(Some(PauseReason::Manual)));
    let both = vec![at_limit.clone(), by_hand.clone()];
    let batch = engine.seed_past_limits(both.clone()).await.unwrap();
    assert_eq!((batch.done, batch.unlimited), (both.clone(), both));
    for hash in [&at_limit, &by_hand] {
        assert_eq!(reason(hash), None);
        assert!(!follows(hash) && !hits(hash).any());
    }
}

/// Issue #39: the list says that a torrent was paused together with all the others; paused by
/// itself, or once resumed, it is not said.
#[tokio::test]
async fn pause_all_is_told_from_one_paused_alone() {
    let (dir, engine, one) = setup().await;
    let two = download(&engine, dir.path(), "two", 2).await.unwrap();
    let with_all = |hash: &str| {
        let snap = engine.snapshot();
        let row = snap.torrents.iter().find(|t| t.info_hash == hash).unwrap();
        (row.pause_reason, row.paused_with_all)
    };
    let manual = Some(PauseReason::Manual);
    engine.set_paused(&one, true).await.unwrap();
    engine.pause_all(None, true).await.unwrap();
    assert_eq!((with_all(&one), with_all(&two)), ((manual, false), (manual, true)));
    // Kept in the file, and read back.
    let path = dir.path().join("state").join("seeds.json");
    let back = crate::store::Store::load(path).unwrap();
    let saved: Vec<bool> = back.seeds.iter().map(|s| s.paused_with_all).collect();
    assert_eq!(saved, [false, true]);
    engine.set_paused(&two, false).await.unwrap();
    assert!(!with_all(&two).1);
    engine.set_paused(&two, true).await.unwrap();
    assert_eq!(with_all(&two), (manual, false));
}

/// "Resume all" undoes "Pause all": one paused by itself before it stays paused and is told.
/// With nothing paused by "Pause all" it resumes all that is paused, and one started by name in
/// between changes nothing for the others.
#[tokio::test]
async fn resume_all_starts_what_pause_all_stopped() {
    let (dir, engine, one) = setup().await;
    let two = download(&engine, dir.path(), "two", 2).await.unwrap();
    let three = download(&engine, dir.path(), "three", 3).await.unwrap();
    let paused = |hash: &str| engine.shared.seed(hash).unwrap().pause_reason == Some(PauseReason::Manual);
    engine.set_paused(&one, true).await.unwrap();
    engine.pause_all(None, true).await.unwrap();
    engine.set_paused(&three, false).await.unwrap();
    let batch = engine.pause_all(None, false).await.unwrap();
    assert_eq!((&batch.done, &batch.own_pause), (&vec![two.clone()], &vec![one.clone()]));
    assert!(paused(&one) && !paused(&two) && !paused(&three));

    // None of them was stopped by "Pause all": they are all meant.
    let batch = engine.pause_all(None, false).await.unwrap();
    assert_eq!((batch.done, batch.own_pause.len()), (vec![one.clone()], 0));
    assert!(!paused(&one));

    // By name, as the Web API's "all" does it, it makes no difference who paused them.
    engine.set_paused(&one, true).await.unwrap();
    engine.pause_all(None, true).await.unwrap();
    let batch = engine.set_paused_many(vec![one.clone(), two, three], false).await.unwrap();
    assert_eq!((batch.done.len(), batch.own_pause.len()), (3, 0));
}

/// A one-file download named `name`, added with `opts`.
async fn add_with(engine: &Engine, root: &Path, name: &str, id: u8, opts: AddOptions) -> String {
    let mut bytes = format!(
        "d4:infod6:lengthi4e4:name{}:{}12:piece lengthi16384e6:pieces20:",
        name.len(),
        name
    )
    .into_bytes();
    bytes.extend([id; 20]);
    bytes.extend(b"ee");
    let torrent = root.join(format!("{id}.torrent"));
    fs::write(&torrent, bytes).unwrap();
    let folder = root.join("in");
    fs::create_dir_all(&folder).unwrap();
    engine
        .add_request(AddRequest {
            source: Source::File(torrent),
            kind: Kind::Intake,
            folder,
            only_files: None,
            start_paused: true,
            ratio_limit: None,
            opts,
        })
        .await
        .unwrap()
}

/// Issues #19 and #33: a new torrent is filed under the first category whose masks match it,
/// unless a category (or none) was chosen for it; its category gives it its tags and its folder
/// for incomplete downloads.
#[tokio::test]
async fn a_new_download_takes_the_category_its_masks_match() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let mut pods = Category::new("Podcasts", None);
    pods.rules.auto.names = vec!["podcast".into()];
    let mut videos = Category::new("Videos", None);
    videos.rules.auto.files = vec!["*.mkv".into(), "*.mp4".into()];
    videos.rules.tags = vec!["film".into()];
    videos.rules.download_path = crate::category::DownloadPath::Folder(root.join("tmp"));
    engine.set_categories(vec![pods, videos]).await.unwrap();

    let film = add_with(&engine, root, "film.mkv", 1, AddOptions::default()).await;
    let seed = engine.shared.seed(&film).unwrap();
    assert_eq!(seed.category.as_deref(), Some("Videos"));
    assert_eq!(seed.tags, ["film"]);
    assert_eq!(seed.folder, root.join("tmp"), "downloads in its category's folder for that");
    assert_eq!(seed.final_folder.as_deref(), Some(root.join("in").as_path()));

    let pod = add_with(&engine, root, "My Podcast 7.mp3", 2, AddOptions::default()).await;
    let seed = engine.shared.seed(&pod).unwrap();
    assert_eq!(seed.category.as_deref(), Some("Podcasts"));
    assert!(seed.tags.is_empty());
    assert_eq!((seed.folder.clone(), seed.final_folder), (root.join("in"), None));

    // Chosen by hand: none, or another one.
    let none = AddOptions {
        category: Some(String::new()),
        ..AddOptions::default()
    };
    let clip = add_with(&engine, root, "clip.mp4", 3, none).await;
    assert_eq!(engine.shared.seed(&clip).unwrap().category, None);
    let other = AddOptions {
        category: Some("Podcasts".into()),
        ..AddOptions::default()
    };
    let show = add_with(&engine, root, "show.mkv", 4, other).await;
    assert_eq!(engine.shared.seed(&show).unwrap().category.as_deref(), Some("Podcasts"));
    let plain = add_with(&engine, root, "linux.iso", 5, AddOptions::default()).await;
    assert_eq!(engine.shared.seed(&plain).unwrap().category, None);
}

/// Moving a download that is past its limits into a category whose action removes it keeps it
/// and its files; the window asks first when a category's own action would do so
/// (`would_remove` with the categories as they would be).
#[tokio::test]
async fn a_category_never_removes_a_download_at_once_by_surprise() {
    let (dir, engine, hash) = setup().await;
    let root = dir.path();
    fs::write(root.join("in/file"), b"keep").unwrap();
    engine
        .shared
        .edit_seed(&hash, |s| {
            s.finished_unix = Some(1);
            s.seeding_secs = 3600;
            s.set_share_limits(SeedLimits::default());
            Ok(())
        })
        .unwrap();
    let mut purge = Category::new("Purge", None);
    purge.rules.share.seed_time_mins = LimitChoice::Own(60);
    purge.rules.share.action = Some(ShareAction::RemoveWithFiles);
    engine
        .set_categories(vec![Category::new("Keep", None), purge.clone()])
        .await
        .unwrap();
    engine
        .set_torrent_meta(&hash, None, Some("Keep".into()), Vec::new())
        .await
        .unwrap();
    let mut keep = Category::new("Keep", None);
    keep.rules.share = purge.rules.share;
    let settings = engine.snapshot().settings.clone();
    let try_ = crate::share::ShareTry {
        share: settings.share.clone(),
        ratio: settings.default_ratio_limit,
        seed_time_mins: settings.default_seed_time_mins,
        categories: Some(vec![keep, purge]),
    };
    assert_eq!(engine.would_remove(&try_), [(hash.clone(), true)]);
    let row = |engine: &Engine| {
        let snap = engine.snapshot();
        snap.torrents.iter().find(|t| t.info_hash == hash).unwrap().clone()
    };
    assert_eq!(row(&engine).share_from.action, crate::share::Origin::Global);

    engine
        .set_torrent_meta(&hash, None, Some("Purge".into()), Vec::new())
        .await
        .unwrap();
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.category.as_deref(), Some("Purge"));
    assert_eq!(seed.share.action, Some(ShareAction::Stop), "kept, stopping");
    let r = row(&engine);
    assert_eq!(r.share_action, ShareAction::Stop);
    assert_eq!(r.share_from.seed_time, crate::share::Origin::Category);
    assert_eq!(r.seed_time_limit_mins, Some(60));
    assert_eq!(fs::read(root.join("in/file")).unwrap(), b"keep");
}

/// A torrent made from the owner's own files is never filed by a category's name rules: its
/// tags, speed limits and folders are for new downloads.
#[test]
fn own_files_take_no_category_by_their_names() {
    let file = std::env::temp_dir().join("film.mkv");
    let req = crate::engine::create::own_files(Source::File("x.torrent".into()), Kind::Intake, file, false);
    assert_eq!(req.opts.category.as_deref(), Some(""));
}
