//! Updates against a local server: nothing leaves the computer and no installer is started.

use std::sync::atomic::AtomicUsize;

use super::{manifest::{SETUP_FILE, SetupFile}, *};
use crate::testserver::{Reply, serve};

const SETUP: &str = "MZ the installer of a newer BoltTorrent";

struct Lab {
    dir: tempfile::TempDir,
    key: Vec<u8>,
    public: String,
}

impl Lab {
    fn new() -> Self {
        let (key, public) = manifest::new_key().unwrap();
        Lab {
            dir: tempfile::tempdir().unwrap(),
            key,
            public,
        }
    }

    /// The update file of `version`, whose installer is `setup`.
    fn release(&self, version: &str, setup: &str) -> String {
        let m = Manifest::new(
            version,
            1,
            SetupFile {
                size: setup.len() as u64,
                sha256: hex::encode(Sha256::digest(setup.as_bytes())),
            },
            manifest::Notes {
                en: vec!["Faster".into()],
                ru: vec!["Быстрее".into()],
            },
        );
        String::from_utf8(m.seal(&self.key).unwrap()).unwrap()
    }

    fn updates(&self, base: &str, current: &str) -> Updates {
        Updates::with(
            Source {
                base: base.to_owned(),
                keys: vec![self.public.clone()],
                current: current.to_owned(),
                system: System::Windows,
                os: (0, 0),
                local: true,
            },
            Place::Installed { sandbox: None },
            self.dir.path(),
            &self.dir.path().join("config.toml"),
            broadcast::channel(64).0,
            Default::default(),
        )
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.path().join("updates"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

/// Serves one release at the addresses GitHub uses.
async fn github(manifest: String, version: &str, setup: &'static str) -> String {
    let setup_path = format!("/releases/download/v{version}/{SETUP_FILE}");
    serve(move |path| {
        if path == format!("/releases/latest/download/{MANIFEST_FILE}") {
            Reply::ok(&manifest)
        } else if path == setup_path {
            Reply::ok(setup)
        } else {
            Reply::status(404)
        }
    })
    .await
}

#[tokio::test]
async fn a_newer_version_is_found_downloaded_and_waits_over_a_restart() {
    let lab = Lab::new();
    let base = github(lab.release("2.2.0", SETUP), "2.2.0", SETUP).await;
    let u = lab.updates(&base, "2.1.0");
    assert!(u.due(), "never looked");
    assert!(u.check().await);
    let v = u.view();
    assert_eq!(v.phase, UpdatePhase::Found);
    let found = v.found.unwrap();
    assert_eq!((found.version.as_str(), found.size), ("2.2.0", SETUP.len() as u64));
    assert_eq!(found.news.list(true)[0].sections[0].items, ["Быстрее"]);
    assert!(!u.due(), "the next look is in half a day");
    assert!(!u.may_install_alone(UpdateMode::Auto), "nothing to install yet");

    assert!(u.download().await);
    assert_eq!(u.phase(), UpdatePhase::Ready);
    assert_eq!(
        lab.files(),
        ["bolttorrent-setup-2.2.0.exe", MANIFEST_FILE, "state.json"]
    );
    assert!(u.may_install_alone(UpdateMode::Auto));
    assert!(!u.may_install_alone(UpdateMode::Ask));
    u.held.store(true, Ordering::SeqCst);
    assert!(!u.may_install_alone(UpdateMode::Auto), "the installer asked to quit");

    // A look that finds the same version leaves the download alone.
    assert!(u.check().await);
    assert_eq!(u.phase(), UpdatePhase::Ready);

    // The next start finds it again, and does not take one that has changed since.
    let again = lab.updates(&base, "2.1.0");
    again.settle().await;
    assert_eq!(again.phase(), UpdatePhase::Ready);
    assert_eq!(again.view().found.unwrap().version, "2.2.0");
    std::fs::write(lab.dir.path().join("updates/bolttorrent-setup-2.2.0.exe"), "MZ evil").unwrap();
    assert!(again.install(None).await.is_err(), "looked at again before it runs");
    let third = lab.updates(&base, "2.1.0");
    third.settle().await;
    assert_eq!(third.phase(), UpdatePhase::Idle);
    assert_eq!(lab.files(), ["state.json"]);
}

#[tokio::test]
async fn a_start_knows_what_the_last_look_found() {
    let lab = Lab::new();
    // Nothing newer: still so after a restart, and no look is due.
    let base = github(lab.release("2.1.0", SETUP), "2.1.0", SETUP).await;
    assert!(lab.updates(&base, "2.1.0").check().await);
    let u = lab.updates(&base, "2.1.0");
    assert!(u.due(), "not before it has looked into its memory");
    u.settle().await;
    assert_eq!(u.phase(), UpdatePhase::Fresh);
    assert!(u.view().checked_unix.is_some() && !u.due());

    // A newer one was seen and left alone («Tell me»): the next start looks again at once.
    let base = github(lab.release("2.2.0", SETUP), "2.2.0", SETUP).await;
    assert!(lab.updates(&base, "2.1.0").check().await);
    let u = lab.updates(&base, "2.1.0");
    u.settle().await;
    assert_eq!(u.phase(), UpdatePhase::Idle);
    assert!(u.due());
}

#[tokio::test]
async fn the_same_or_an_older_version_is_no_news() {
    let lab = Lab::new();
    let base = github(lab.release("2.1.0", SETUP), "2.1.0", SETUP).await;
    for current in ["2.1.0", "2.1.1", "3.0.0"] {
        let u = lab.updates(&base, current);
        assert!(u.check().await);
        let v = u.view();
        assert_eq!((v.phase, v.found), (UpdatePhase::Fresh, None), "{current}");
        assert!(v.checked_unix.is_some());
    }
}

#[tokio::test]
async fn nothing_unsigned_or_changed_gets_in() {
    let lab = Lab::new();
    // Signed by somebody else.
    let theirs = Lab::new().release("9.0.0", SETUP);
    let u = lab.updates(&github(theirs, "9.0.0", SETUP).await, "2.1.0");
    assert!(!u.check().await);
    assert!(matches!(u.view().fault, Some(UpdateFault::Untrusted(_))));
    assert_eq!(u.view().found, None);
    assert!(u.due(), "it looks again");

    // The right file, another installer: the same size, other bytes; then cut short; then longer.
    for setup in [
        "MZ the installer of a newer Seedbinx",
        "MZ the installer",
        "MZ the installer of a newer BoltTorrent, and more",
    ] {
        let u = lab.updates(&github(lab.release("2.2.0", SETUP), "2.2.0", setup).await, "2.1.0");
        assert!(u.check().await);
        assert!(!u.download().await, "{setup}");
        let v = u.view();
        assert_eq!(v.phase, UpdatePhase::Found);
        assert!(matches!(v.fault, Some(UpdateFault::Untrusted(_))), "{:?}", v.fault);
        assert_eq!(lab.files(), ["state.json"], "nothing of it stays");
    }
}

#[tokio::test]
async fn no_answer_keeps_what_was_known() {
    let lab = Lab::new();
    let u = lab.updates(&serve(|_| Reply::status(404)).await, "2.1.0");
    assert!(!u.check().await);
    let v = u.view();
    assert_eq!((v.phase, v.fault), (UpdatePhase::Idle, Some(UpdateFault::NoRelease)));
    let u = lab.updates(&serve(|_| Reply::status(503)).await, "2.1.0");
    assert!(!u.check().await);
    assert!(matches!(u.view().fault, Some(UpdateFault::Offline(_))));
    // Nobody listens there.
    let u = lab.updates("http://127.0.0.1:1", "2.1.0");
    assert!(!u.check().await);
    assert!(matches!(u.view().fault, Some(UpdateFault::Offline(_))));

    // With a version waiting, a broken line takes nothing away.
    let n = Arc::new(AtomicUsize::new(0));
    let (m, calls) = (lab.release("2.2.0", SETUP), n.clone());
    let base = serve(move |path| {
        if path.ends_with(SETUP_FILE) {
            Reply::ok(SETUP)
        } else if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            Reply::ok(&m)
        } else {
            Reply::status(500)
        }
    })
    .await;
    let u = lab.updates(&base, "2.1.0");
    assert!(u.check().await && u.download().await);
    assert!(!u.check().await);
    assert_eq!(u.phase(), UpdatePhase::Ready);
}

#[tokio::test]
async fn a_stopped_download_can_be_started_again() {
    let lab = Lab::new();
    let m = lab.release("2.2.0", SETUP);
    let slow = Arc::new(AtomicBool::new(true));
    let first = slow.clone();
    let base = serve(move |path| {
        if !path.ends_with(SETUP_FILE) {
            Reply::ok(&m)
        } else if first.swap(false, Ordering::SeqCst) {
            Reply::slow(Duration::from_millis(400))
        } else {
            Reply::ok(SETUP)
        }
    })
    .await;
    let u = Arc::new(lab.updates(&base, "2.1.0"));
    assert!(u.check().await);
    let job = tokio::spawn({
        let u = u.clone();
        async move { u.download().await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(matches!(u.phase(), UpdatePhase::Downloading { done: 0, .. }));
    u.cancel();
    assert!(job.await.unwrap(), "stopping is not a failure");
    let v = u.view();
    assert_eq!((v.phase, v.fault), (UpdatePhase::Found, None));
    assert!(u.download().await);
    assert_eq!(u.phase(), UpdatePhase::Ready);
}

#[tokio::test]
async fn the_next_start_knows_what_became_of_the_update() {
    let lab = Lab::new();
    let base = github(lab.release("2.2.0", SETUP), "2.2.0", SETUP).await;
    let pend = |at_unix: u64| {
        let memo = Memo {
            tries: Some(("2.2.0".into(), 1)),
            pending: Some(Pending {
                from: "2.1.0".into(),
                to: "2.2.0".into(),
                at_unix,
            }),
            ..Memo::default()
        };
        write_json(&lab.dir.path().join("updates/state.json"), &memo).unwrap();
    };
    let result = lab.dir.path().join("updates/result");

    // It went through: said once, with what is new; the installer's file goes.
    {
        let u = lab.updates(&base, "2.1.0");
        assert!(u.check().await && u.download().await);
    }
    pend(unix_now());
    std::fs::write(&result, "0").unwrap();
    let u = lab.updates(&base, "2.2.0");
    u.settle().await;
    let v = u.view();
    assert_eq!(v.updated_from.as_deref(), Some("2.1.0"));
    assert_eq!(v.fault, None);
    assert_eq!(lab.files(), ["state.json"]);
    let u = lab.updates(&base, "2.2.0");
    u.settle().await;
    assert_eq!(u.view().updated_from, None, "only the first start says it");

    // It did not: the reason, and the download is still there to try again.
    {
        let u = lab.updates(&base, "2.1.0");
        assert!(u.check().await && u.download().await);
    }
    pend(unix_now());
    std::fs::write(&result, "8").unwrap();
    let u = lab.updates(&base, "2.1.0");
    u.settle().await;
    let v = u.view();
    assert_eq!(v.fault, Some(UpdateFault::Install(Some(8))));
    assert_eq!(v.phase, UpdatePhase::Ready);
    assert!(v.alone, "once more by itself");
    assert!(!result.exists());

    // Still at work: nothing is said yet. After a while without a word it has failed.
    pend(unix_now());
    let u = lab.updates(&base, "2.1.0");
    u.settle().await;
    assert_eq!(u.view().fault, None);
    pend(unix_now() - PATIENCE - 5);
    let u = lab.updates(&base, "2.1.0");
    u.settle().await;
    assert_eq!(u.view().fault, Some(UpdateFault::Install(None)));

    // Twice without being asked is enough.
    u.remember(|m| m.tries = Some(("2.2.0".into(), ALONE_TRIES)));
    let u = lab.updates(&base, "2.1.0");
    u.settle().await;
    assert!(!u.view().alone && !u.may_install_alone(UpdateMode::Auto));
}

#[tokio::test]
async fn a_portable_copy_only_hears_of_it() {
    let lab = Lab::new();
    let base = github(lab.release("2.2.0", SETUP), "2.2.0", SETUP).await;
    let mut u = lab.updates(&base, "2.1.0");
    u.place = Place::Loose;
    u.view.lock().place = UpdatePlace::Portable;
    assert!(u.check().await);
    assert!(u.download().await);
    assert_eq!(u.phase(), UpdatePhase::Found);
    assert!(u.install(None).await.is_err());
    assert_eq!(lab.files(), ["state.json"]);
}

/// The news carry pictures; each comes once, from the tag of its version, and only as it was signed.
#[tokio::test]
async fn a_picture_comes_once_and_only_as_it_was_signed() {
    const DRAWN: &[u8] = b"\x89PNG a cover";
    let lab = Lab::new();
    let asked = Arc::new(AtomicUsize::new(0));
    let n = asked.clone();
    let base = serve(move |path| {
        n.fetch_add(1, Ordering::SeqCst);
        match path {
            "/raw/v2.2.0/docs/media/releases/2.2.0/cover.png" => {
                Reply::Full(200, String::new(), DRAWN.to_vec())
            }
            "/raw/v2.2.0/docs/media/releases/2.2.0/other.png" => {
                Reply::Full(200, String::new(), b"\x89PNG an other".to_vec())
            }
            _ => Reply::status(404),
        }
    })
    .await;
    let picture = |file: &str| Picture {
        version: "2.2.0".into(),
        file: file.into(),
        size: DRAWN.len() as u64,
        sha256: hex::encode(Sha256::digest(DRAWN)),
        width: 4,
        height: 2,
    };
    let u = lab.updates(&base, "2.1.0");
    let path = u.picture(&picture("cover.png")).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), DRAWN);
    assert_eq!(u.picture(&picture("cover.png")).await.unwrap(), path);
    assert_eq!(asked.load(Ordering::SeqCst), 1, "kept");
    // A file that was changed here is fetched again.
    std::fs::write(&path, "x").unwrap();
    u.picture(&picture("cover.png")).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), DRAWN);

    std::fs::remove_file(&path).unwrap();
    assert!(matches!(u.picture(&picture("other.png")).await, Err(UpdateFault::Untrusted(_))));
    assert_eq!(u.picture(&picture("none.png")).await, Err(UpdateFault::NoRelease));
    assert!(!path.exists());

    // Nobody speaks of 2.2.0 any more: its picture goes at the next start.
    u.picture(&picture("cover.png")).await.unwrap();
    u.settle().await;
    assert!(!path.exists());
}

/// An installer that fails before BoltTorrent has quit: it stays open and says why.
#[cfg(windows)]
#[tokio::test]
async fn an_installer_that_fails_at_once_does_not_close_bolttorrent() {
    // A program that knows none of the installer's words and says so with its exit code.
    let exe = std::fs::read(r"C:\Windows\System32\whoami.exe").unwrap();
    let lab = Lab::new();
    let m = Manifest::new(
        "2.2.0",
        1,
        SetupFile { size: exe.len() as u64, sha256: hex::encode(Sha256::digest(&exe)) },
        manifest::Notes::default(),
    );
    let m = String::from_utf8(m.seal(&lab.key).unwrap()).unwrap();
    let base = serve(move |path| {
        if path.ends_with(SETUP_FILE) {
            Reply::Full(200, String::new(), exe.clone())
        } else {
            Reply::ok(&m)
        }
    })
    .await;
    let u = lab.updates(&base, "2.1.0");
    assert!(u.check().await && u.download().await);
    let fault = u.install(Some(&Relaunch::Shown)).await.unwrap_err();
    assert_eq!(fault, UpdateFault::Install(Some(1)));
    let v = u.view();
    assert_eq!((v.phase, v.fault), (UpdatePhase::Ready, Some(fault)));
    assert!(u.memo.lock().pending.is_none() && v.alone);
    // A second time, and it is not tried again without being asked.
    assert!(u.install(Some(&Relaunch::Hidden)).await.is_err());
    assert!(!u.view().alone && !u.may_install_alone(UpdateMode::Auto));
    assert!(u.install(Some(&Relaunch::Shown)).await.is_err(), "the button still tries");
}

/// The first start after an update tells of the versions it skipped, out of the program itself.
#[tokio::test]
async fn the_new_version_knows_what_it_brought() {
    let own = news::own();
    let (now, skipped, from) = (&own[0].version, &own[1].version, &own[2].version);
    let lab = Lab::new();
    let u = lab.updates("http://127.0.0.1:1", now);
    let list = |u: &Updates| -> Vec<String> {
        u.view().news.list(true).iter().map(|v| v.version.clone()).collect()
    };
    assert_eq!(list(&u), std::slice::from_ref(now), "a fresh install");
    u.remember(|m| {
        m.pending = Some(Pending { from: from.clone(), to: now.clone(), at_unix: unix_now() });
    });
    u.settle().await;
    assert_eq!(u.view().updated_from.as_ref(), Some(from));
    assert_eq!(list(&u), [now.clone(), skipped.clone()]);
    let u = lab.updates("http://127.0.0.1:1", now);
    u.settle().await;
    assert_eq!(u.view().updated_from, None);
    assert_eq!(list(&u), [now.clone(), skipped.clone()], "still there to be read");
    assert!(lab.updates("http://127.0.0.1:1", "0.0.1").view().news.is_empty());
}

#[cfg(windows)]
#[test]
fn the_installer_is_told_how_to_start_bolttorrent_again() {
    let usual = bolttorrent_core::Config::default_dir().join("config.toml");
    let line = |r, config: &Path| command_line(&launch_args(&r, config));
    assert_eq!(line(Relaunch::Shown, &usual), "--shown");
    assert_eq!(line(Relaunch::Hidden, &usual), "--minimized");
    assert_eq!(line(Relaunch::Plain, &usual), "");
    assert_eq!(
        line(Relaunch::Hidden, Path::new("D:\\my seeds\\config.toml")),
        "--minimized --config \"D:\\my seeds\\config.toml\""
    );
    let args = setup_args(Path::new("D:\\r"), Some("--minimized".into()), None);
    assert_eq!(
        args,
        ["--update", "--result", "D:\\r", "--launch", "--launch-args", "--minimized"]
    );
    let args = setup_args(Path::new("D:\\r"), Some(String::new()), Some(Path::new("D:\\sb")));
    assert_eq!(args, ["--update", "--result", "D:\\r", "--launch", "--root", "D:\\sb"]);
    assert_eq!(setup_args(Path::new("r"), None, None), ["--update", "--result", "r"]);
}

#[test]
fn only_a_local_server_can_stand_in_for_github() {
    let s = Source::github();
    let pack = Pack { file: SETUP_FILE.into(), size: 1, sha256: String::new() };
    assert_eq!(
        s.manifest_url(),
        "https://github.com/Piwqust/bolttorrent/releases/latest/download/bolttorrent-update.json"
    );
    assert_eq!(
        s.pack_url("2.2.0", &pack),
        "https://github.com/Piwqust/bolttorrent/releases/download/v2.2.0/bolttorrent-setup.exe"
    );
}

/// An AppImage: the new one comes beside the old one, and the old one is told to put it in.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_appimage_is_downloaded_beside_the_old_one() {
    use std::os::unix::fs::PermissionsExt as _;

    let lab = Lab::new();
    let pack = Pack {
        file: manifest::LINUX_FILES[0].1.into(),
        size: SETUP.len() as u64,
        sha256: hex::encode(Sha256::digest(SETUP.as_bytes())),
    };
    let release = |glibc: &str| {
        let mut m = Manifest::new(
            "2.9.0",
            1,
            SetupFile { size: 1, sha256: "ab".repeat(32) },
            manifest::Notes::default(),
        );
        m.linux = Some(manifest::LinuxPart { glibc: glibc.into(), x86_64: pack.clone(), arm64: None });
        String::from_utf8(m.seal(&lab.key).unwrap()).unwrap()
    };
    let github = |manifest: String| {
        serve(move |path| {
            if path.ends_with(MANIFEST_FILE) {
                Reply::ok(&manifest)
            } else if path == "/releases/download/v2.9.0/bolttorrent-linux-x86_64.AppImage" {
                Reply::ok(SETUP)
            } else {
                Reply::status(404)
            }
        })
    };
    // The old one says what it was told. A shell writes it (`linux::tests::program`).
    let apps = lab.dir.path().join("Apps");
    std::fs::create_dir(&apps).unwrap();
    let file = apps.join("BoltTorrent.AppImage");
    let told = apps.join("told");
    let made = std::process::Command::new("sh")
        .args(["-c", "printf '#!/bin/sh\\necho \"$1\" > \"%s\"\\ncp \"$2\" \"%s.json\"\\n' \"$1\" \"$1\" > \"$2\" && chmod 700 \"$2\"", "sh"])
        .args([&told, &file])
        .status()
        .unwrap();
    assert!(made.success());
    let here = |base: &str| {
        let mut u = lab.updates(base, "2.8.0");
        (u.src.system, u.src.os) = (System::Linux, (2, 35));
        u.place = Place::AppImage { file: file.clone() };
        u.view.lock().place = u.place.shown();
        u
    };

    // One for newer systems only is no new version here.
    let u = here(&github(release("2.39")).await);
    assert!(u.check().await);
    assert_eq!(u.phase(), UpdatePhase::Fresh);

    let u = here(&github(release("2.28")).await);
    assert!(u.check().await && u.download().await);
    assert_eq!(u.phase(), UpdatePhase::Ready);
    let ready = apps.join(".BoltTorrent.AppImage.update");
    assert_eq!(std::fs::read_to_string(&ready).unwrap(), SETUP);
    assert_eq!(ready.metadata().unwrap().permissions().mode() & 0o777, 0o700, "as the old one");
    assert_eq!(lab.files(), [MANIFEST_FILE, "state.json"]);
    // The next start finds it, and it is put in as BoltTorrent quits.
    let u = here("http://127.0.0.1:1");
    u.settle().await;
    assert!(u.may_install_alone(UpdateMode::Auto));
    u.install(Some(&Relaunch::Hidden)).await.unwrap();
    let job = told.with_extension("json");
    for _ in 0..500 {
        if std::fs::read(&job).is_ok_and(|b| b.ends_with(b"}")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(std::fs::read_to_string(&told).unwrap().trim(), linux::HELPER);
    let job: linux::Job = serde_json::from_slice(&std::fs::read(&job).unwrap()).unwrap();
    assert_eq!((job.wait, &job.file, &job.ready, &job.pack), (std::process::id() as i32, &file, &ready, &pack));
    assert_eq!(job.open.unwrap()[0], "--minimized");
    assert!(u.memo.lock().pending.is_some());

    // The new version takes away what is left of the old one.
    let mut u = here("http://127.0.0.1:1");
    u.src.current = "2.9.0".into();
    u.settle().await;
    assert_eq!(u.view().updated_from.as_deref(), Some("2.8.0"));
    assert!(!ready.exists() && file.exists());
}

/// A copy from a package hears of a new version and changes nothing.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_package_only_hears_of_it() {
    let lab = Lab::new();
    let base = github(lab.release("2.2.0", SETUP), "2.2.0", SETUP).await;
    let mut u = lab.updates(&base, "2.1.0");
    u.place = Place::Package(Package::Deb);
    u.view.lock().place = u.place.shown();
    assert!(u.check().await && u.download().await);
    assert_eq!(u.phase(), UpdatePhase::Found);
    assert!(!u.view().installed() && !u.may_install_alone(UpdateMode::Auto));
    assert!(u.install(None).await.is_err());
    assert_eq!(lab.files(), ["state.json"]);
}
