//! A download's root folder is kept in its record (`Seed::root`): a move, automatic management,
//! a file moved by itself and files kept apart take it along by the name it has, whatever the
//! torrent is called; the values handed to a program name it once.

use super::*;
use crate::{
    adding::{AddOptions, ContentLayout},
    store::Split,
};
use std::fs;

pub(super) fn offline(root: &Path) -> Engine {
    let config = Config {
        data_dir: Some(root.join("state")),
        ..Config::default()
    };
    let probe = Arc::new(crate::SystemProbe::new(config.interface.clone()));
    Engine::start_offline(config, probe, tokio::runtime::Handle::current()).unwrap()
}

/// A torrent named `name`: one 4-byte file, or with `multi` three of them, `a`, `b` and `c`.
pub(super) fn torrent(name: &str, multi: bool, id: u8) -> Vec<u8> {
    let mut bytes = b"d4:infod".to_vec();
    if multi {
        bytes.extend(b"5:filesl");
        for file in ["a", "b", "c"] {
            bytes.extend(format!("d6:lengthi4e4:pathl1:{file}ee").into_bytes());
        }
        bytes.push(b'e');
    } else {
        bytes.extend(b"6:lengthi4e");
    }
    bytes.extend(format!("4:name{}:{name}", name.len()).into_bytes());
    bytes.extend(b"12:piece lengthi16384e6:pieces20:");
    bytes.extend([id; 20]);
    bytes.extend(b"ee");
    bytes
}

/// Adds `torrent(name, multi, id)` to Intake into `root/in`, paused.
pub(super) async fn add(
    engine: &Engine,
    root: &Path,
    (name, multi, id): (&str, bool, u8),
    opts: AddOptions,
) -> anyhow::Result<String> {
    let file = root.join(format!("{id}.torrent"));
    fs::write(&file, torrent(name, multi, id)).unwrap();
    fs::create_dir_all(root.join("in")).unwrap();
    engine
        .add_request(AddRequest {
            source: Source::File(file),
            kind: Kind::Intake,
            folder: root.join("in"),
            only_files: None,
            start_paused: true,
            ratio_limit: None,
            opts,
        })
        .await
}

const M: (&str, bool, u8) = ("m", true, 7);

/// `m`, its root folder named "Mine" (not the torrent's name) in `root/<base>`, its files there.
async fn mine(engine: &Engine, root: &Path, base: &str) -> String {
    let hash = add(engine, root, M, AddOptions::default()).await.unwrap();
    let folder = root.join(base).join("Mine");
    fs::create_dir_all(&folder).unwrap();
    for file in ["a", "b", "c"] {
        fs::write(folder.join(file), file.repeat(4)).unwrap();
    }
    engine
        .shared
        .edit_seed(&hash, |s| {
            s.folder = folder.clone();
            Ok(())
        })
        .unwrap();
    hash
}

fn finished(engine: &Engine, hash: &str) {
    let edit = |s: &mut Seed| {
        s.finished_unix = Some(2);
        Ok(())
    };
    engine.shared.edit_seed(hash, edit).unwrap();
}

fn row(engine: &Engine, hash: &str) -> TorrentRow {
    let snap = engine.snapshot();
    snap.torrents.iter().find(|t| t.info_hash == hash).unwrap().clone()
}

/// A new download says in its record what the last part of its folder is.
#[tokio::test]
async fn a_new_download_keeps_its_root_in_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let layout = |l| AddOptions {
        layout: Some(l),
        ..AddOptions::default()
    };
    let multi = add(&engine, root, M, AddOptions::default()).await.unwrap();
    let single = add(&engine, root, ("x.bin", false, 1), AddOptions::default()).await.unwrap();
    let boxed = add(&engine, root, ("s.bin", false, 2), layout(ContentLayout::Subfolder));
    let boxed = boxed.await.unwrap();
    let loose = add(&engine, root, ("n", true, 3), layout(ContentLayout::NoSubfolder));
    let loose = loose.await.unwrap();
    let sh = &engine.shared;
    let seen = |hash: &str| {
        let seed = sh.seed(hash).unwrap();
        (seed.root, seed.folder, row(&engine, hash).root)
    };
    let own = Some(Root::Own);
    assert_eq!(seen(&multi), (own, root.join("in/m"), Some("m".into())));
    assert_eq!(seen(&single), (Some(Root::None), root.join("in"), None));
    assert_eq!(seen(&boxed), (own, root.join("in/s"), Some("s".into())));
    assert_eq!(seen(&loose), (Some(Root::None), root.join("in"), None));
    let saved = fs::read_to_string(root.join("state/seeds.json")).unwrap();
    assert!(saved.contains("\"root\": \"own\""), "{saved}");
}

/// %F and %R name the folder once: before, a download in a folder of its own had it twice,
/// `…\Name\Name`.
#[tokio::test]
async fn program_values_name_the_folder_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let multi = add(&engine, root, M, AddOptions::default()).await.unwrap();
    let single = add(&engine, root, ("x.bin", false, 1), AddOptions::default()).await.unwrap();
    let opts = AddOptions {
        layout: Some(ContentLayout::Subfolder),
        ..AddOptions::default()
    };
    let boxed = add(&engine, root, ("s.bin", false, 2), opts).await.unwrap();
    let values = |hash: &str| {
        let v = engine.program_values(hash).unwrap();
        (v.content_path, v.root_path)
    };
    let (m, s) = (root.join("in/m"), root.join("in/s"));
    assert_eq!(values(&multi), (m.clone(), Some(m)));
    assert_eq!(values(&single), (root.join("in/x.bin"), None));
    assert_eq!(values(&boxed), (s.join("s.bin"), Some(s)));
    // A root of another name than the torrent's.
    let mine = root.join("elsewhere/Mine");
    let edit = |s: &mut Seed| {
        s.folder = mine.clone();
        Ok(())
    };
    engine.shared.edit_seed(&multi, edit).unwrap();
    assert_eq!(values(&multi), (mine.clone(), Some(mine)));
}

/// A move takes the root folder along by its name, not the torrent's; the old one goes once
/// empty, the folder it was put into stays.
#[tokio::test]
async fn a_move_takes_the_root_folder_along_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let hash = mine(&engine, root, "in").await;
    finished(&engine, &hash);
    engine.move_storage(&hash, root.join("out")).await.unwrap();
    let seed = engine.shared.seed(&hash).unwrap();
    assert_eq!(seed.folder, root.join("out/Mine"));
    for file in ["a", "b", "c"] {
        assert_eq!(fs::read_to_string(root.join("out/Mine").join(file)).unwrap(), file.repeat(4));
    }
    assert!(!root.join("in/Mine").exists() && root.join("in").exists());
    assert_eq!(row(&engine, &hash).root.as_deref(), Some("Mine"));
}

/// Automatic management moves it into the folder of its category by the same name.
#[tokio::test]
async fn automatic_management_keeps_the_root_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let hash = mine(&engine, root, "in").await;
    finished(&engine, &hash);
    engine.shared.store.lock().settings.adding.save_path = Some(root.join("auto"));
    engine.set_auto_tmm(&hash, true).await.unwrap();
    assert_eq!(engine.shared.seed(&hash).unwrap().folder, root.join("auto/Mine"));
    assert_eq!(fs::read_to_string(root.join("auto/Mine/b")).unwrap(), "bbbb");
}

/// Finished in the folder for incomplete downloads, it moves to the chosen one by its name.
#[tokio::test]
async fn a_download_finished_in_the_incomplete_folder_keeps_the_root_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = mine(&engine, root, "inc").await;
    {
        let mut store = sh.store.lock();
        let seed = store.find_mut(&hash).unwrap();
        seed.final_folder = Some(root.join("dl"));
        (seed.finished_unix, seed.move_due) = (Some(3), true);
    }
    sh.pending_moves.lock().push_back(PendingMove {
        hash: hash.clone(),
        from: root.join("inc/Mine"),
        finished_unix: 3,
        done_event: false,
    });
    sh.run_pending_moves().await;
    let seed = sh.seed(&hash).unwrap();
    assert_eq!((seed.folder.clone(), seed.final_folder), (root.join("dl/Mine"), None));
    assert_eq!(fs::read_to_string(root.join("dl/Mine/c")).unwrap(), "cccc");
    assert!(!root.join("inc/Mine").exists());
}

/// A file that went to the download's folder by itself follows a new one by the root's name.
#[tokio::test]
async fn a_file_moved_by_itself_keeps_the_root_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = mine(&engine, root, "inc").await;
    let (inc, dl) = (root.join("inc/Mine"), root.join("dl/Mine"));
    fs::create_dir_all(&dl).unwrap();
    fs::rename(inc.join("a"), dl.join("a")).unwrap();
    sh.edit_seed(&hash, |s| {
        s.final_folder = Some(root.join("dl"));
        s.split = Some(Split {
            folder: dl.clone(),
            files: [0].into(),
        });
        Ok(())
    })
    .unwrap();
    let seed = sh.seed(&hash).unwrap();
    let _layout = sh.disk_layout(&seed, &sh.metainfo(&hash).unwrap());
    assert!(sh.next_file_move().is_none(), "where it belongs");
    sh.edit_seed(&hash, |s| {
        s.final_folder = Some(root.join("films"));
        Ok(())
    })
    .unwrap();
    let job = sh.next_file_move().unwrap();
    assert_eq!((job.from.clone(), job.to.clone()), (dl.clone(), root.join("films/Mine")));
    sh.try_move_files(&job).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().file_folder(0), root.join("films/Mine"));
    assert_eq!(fs::read_to_string(root.join("films/Mine/a")).unwrap(), "aaaa");
    assert!(!dl.exists(), "its old folder goes once empty");
}

/// Files chosen later wait in the folder for incomplete downloads under the root's name.
#[tokio::test]
async fn files_kept_apart_keep_the_root_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = mine(&engine, root, "in").await;
    for file in ["b", "c"] {
        fs::remove_file(root.join("in/Mine").join(file)).unwrap();
    }
    sh.edit_seed(&hash, |s| {
        s.only_files = Some(vec![0]);
        s.finished_unix = Some(2);
        Ok(())
    })
    .unwrap();
    engine
        .set_disk_options(false, Some(root.join("inc")), true, false)
        .await
        .unwrap();
    engine.set_only_files(&hash, vec![0, 1]).await.unwrap();
    let split = sh.seed(&hash).unwrap().split;
    assert_eq!(
        split,
        Some(Split {
            folder: root.join("inc/Mine"),
            files: [1].into()
        })
    );
}

/// Removed with its files, a download takes along only a folder that is its own: the one it
/// was found in stays, like a chosen one.
#[tokio::test]
async fn only_its_own_root_goes_with_the_files() {
    for (root_kind, stays) in [(Root::Own, false), (Root::Found, true)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let hash = mine(&engine, root, "in").await;
        let edit = |s: &mut Seed| {
            s.root = Some(root_kind);
            Ok(())
        };
        engine.shared.edit_seed(&hash, edit).unwrap();
        engine.remove(&hash, true).await.unwrap();
        assert!(!root.join("in/Mine/a").exists());
        assert_eq!(root.join("in/Mine").exists(), stays, "{root_kind:?}");
    }
}

/// A record from before roots were kept has them by its layout, as then: a move of one put
/// straight into a folder named like the torrent takes no folder along.
#[tokio::test]
async fn a_record_from_before_has_its_root_by_its_layout() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    let hash = add(&engine, root, M, AddOptions::default()).await.unwrap();
    let opts = AddOptions {
        layout: Some(ContentLayout::NoSubfolder),
        ..AddOptions::default()
    };
    let loose = add(&engine, root, ("n", true, 3), opts).await.unwrap();
    for (hash, folder) in [(&hash, "in/m"), (&loose, "n/n")] {
        let folder = root.join(folder);
        fs::create_dir_all(&folder).unwrap();
        for file in ["a", "b", "c"] {
            fs::write(folder.join(file), file.repeat(4)).unwrap();
        }
        sh.edit_seed(hash, |s| {
            s.root = None;
            s.folder = folder.clone();
            s.finished_unix = Some(2);
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(row(&engine, &hash).root.as_deref(), Some("m"));
    assert_eq!(row(&engine, &loose).root, None);
    engine.move_storage(&hash, root.join("out")).await.unwrap();
    engine.move_storage(&loose, root.join("out2")).await.unwrap();
    assert_eq!(sh.seed(&hash).unwrap().folder, root.join("out/m"));
    assert_eq!(sh.seed(&loose).unwrap().folder, root.join("out2"));
    assert!(root.join("out2/a").exists() && root.join("n/n").exists());
    let saved = fs::read_to_string(root.join("state/seeds.json")).unwrap();
    assert!(!saved.contains("\"root\""), "a record from before stays as it was: {saved}");
}

fn named(name: &str) -> AddOptions {
    AddOptions {
        folder_name: Some(name.into()),
        ..AddOptions::default()
    }
}

/// The name given for its folder at the add takes the place of the torrent's, only where the
/// layout gives it a folder; a name Windows would refuse is refused on every system.
#[tokio::test]
async fn a_folder_name_given_at_the_add_names_its_own_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    for bad in ["CON", "a/b", "Show.!qB", "Name."] {
        let refused = add(&engine, root, M, named(bad)).await.unwrap_err();
        assert!(format!("{refused:#}").contains(bad), "{refused:#}");
    }
    assert!(sh.store.lock().seeds.is_empty(), "nothing is added");
    let multi = add(&engine, root, M, named(" Сериал - ТВ3 ")).await.unwrap();
    let single = add(&engine, root, ("x.bin", false, 1), named("Box")).await.unwrap();
    let opts = AddOptions {
        layout: Some(ContentLayout::Subfolder),
        ..named("Box")
    };
    let boxed = add(&engine, root, ("s.bin", false, 2), opts).await.unwrap();
    let opts = AddOptions {
        layout: Some(ContentLayout::NoSubfolder),
        ..named("Box")
    };
    let loose = add(&engine, root, ("n", true, 3), opts).await.unwrap();
    let seen = |hash: &str| {
        let seed = sh.seed(hash).unwrap();
        (seed.folder, row(&engine, hash).root)
    };
    let series = root.join("in").join("Сериал - ТВ3");
    assert_eq!(seen(&multi), (series.clone(), Some("Сериал - ТВ3".into())));
    assert_eq!(seen(&single), (root.join("in"), None));
    assert_eq!(seen(&boxed), (root.join("in/Box"), Some("Box".into())));
    assert_eq!(seen(&loose), (root.join("in"), None));
    assert_eq!(sh.seed(&multi).unwrap().name, "m", "the torrent keeps its own name");

    // The folder made under that name is its own: removed with the files, it goes if empty.
    fs::create_dir_all(&series).unwrap();
    for file in ["a", "b", "c"] {
        fs::write(series.join(file), file.repeat(4)).unwrap();
    }
    engine.remove(&multi, true).await.unwrap();
    assert!(!series.exists() && root.join("in").exists());
}

/// With a folder for incomplete downloads, it downloads there under the name given and moves
/// by that name when finished. Its files already under that name are seeded where they are.
#[tokio::test]
async fn a_folder_name_holds_in_the_folder_for_incomplete_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = offline(root);
    let sh = &engine.shared;
    engine
        .set_disk_options(false, Some(root.join("inc")), true, false)
        .await
        .unwrap();
    let hash = add(&engine, root, M, named("Mine")).await.unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!((seed.folder, seed.final_folder), (root.join("inc/Mine"), Some(root.join("in"))));
    let inc = root.join("inc/Mine");
    fs::create_dir_all(&inc).unwrap();
    for file in ["a", "b", "c"] {
        fs::write(inc.join(file), file.repeat(4)).unwrap();
    }
    {
        let mut store = sh.store.lock();
        let seed = store.find_mut(&hash).unwrap();
        (seed.finished_unix, seed.move_due) = (Some(3), true);
    }
    sh.pending_moves.lock().push_back(PendingMove {
        hash: hash.clone(),
        from: inc.clone(),
        finished_unix: 3,
        done_event: false,
    });
    sh.run_pending_moves().await;
    assert_eq!(sh.seed(&hash).unwrap().folder, root.join("in/Mine"));
    assert_eq!(fs::read_to_string(root.join("in/Mine/a")).unwrap(), "aaaa");
    assert!(!inc.exists());

    // Added again where its files are under that name: they are not downloaded again.
    engine.remove(&hash, false).await.unwrap();
    let hash = add(&engine, root, M, named("Mine")).await.unwrap();
    let seed = sh.seed(&hash).unwrap();
    assert_eq!((seed.folder, seed.final_folder), (root.join("in/Mine"), None));
}
