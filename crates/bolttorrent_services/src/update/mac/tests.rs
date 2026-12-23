//! The last steps on a Mac, on made-up apps.

use std::cell::{Cell, RefCell};

use super::*;

/// An app of one small program, signed ad hoc, as a release is.
fn app(dir: &Path, name: &str, id: &str, version: &str) -> PathBuf {
    let app = dir.join(name);
    std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
    std::fs::create_dir_all(app.join("Contents/Resources")).unwrap();
    std::fs::copy("/usr/bin/true", app.join("Contents/MacOS/bolttorrent")).unwrap();
    std::fs::write(app.join("Contents/Resources/LICENSE"), version).unwrap();
    std::fs::write(
        app.join("Contents/Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{id}</string>
<key>CFBundleName</key><string>BoltTorrent</string>
<key>CFBundleExecutable</key><string>bolttorrent</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>LSUIElement</key><true/>
</dict></plist>"#
        ),
    )
    .unwrap();
    tool("/usr/bin/codesign", &["--force".as_ref(), "--sign".as_ref(), "-".as_ref(), app.as_os_str()]).unwrap();
    app
}

const ID: &str = "dev.bolttorrent.updatetest";

/// `app` packed as a release packs it.
fn pack(app: &Path, to: &Path) {
    let dir = app.parent().unwrap();
    tool(
        "/usr/bin/tar",
        &["-cJf".as_ref(), to.as_os_str(), "-C".as_ref(), dir.as_os_str(), app.file_name().unwrap()],
    )
    .unwrap();
}

fn version(app: &Path) -> String {
    Bundle::read(app).unwrap().version
}

struct Lab {
    dir: tempfile::TempDir,
    installed: PathBuf,
    updates: PathBuf,
    ready: PathBuf,
}

/// 2.6.0 in its place.
fn lab() -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let installed = app(&dir.path().join("Applications"), "BoltTorrent.app", ID, "2.6.0");
    let updates = dir.path().join("data/updates");
    std::fs::create_dir_all(&updates).unwrap();
    let ready = ready_path(&updates, &installed);
    Lab { dir, installed, updates, ready }
}

impl Lab {
    /// The archive of another app, and what comes of making it ready.
    fn bring(&self, id: &str, is: &str, want: &str, spoil: impl Fn(&Path)) -> Result<(), UpdateFault> {
        let from = self.dir.path().join("release");
        let _ = std::fs::remove_dir_all(&from);
        let new = app(&from, "BoltTorrent.app", id, is);
        spoil(&new);
        let file = self.updates.join("bolttorrent-update.tar.xz");
        pack(&new, &file);
        make_ready(&file, &self.ready, &self.installed, want)
    }

    fn job(&self) -> Job {
        Job {
            wait: 0,
            swap: Some(Swap {
                ready: self.ready.clone(),
                app: self.installed.clone(),
                id: ID.into(),
                from: "2.6.0".into(),
                to: "2.7.0".into(),
            }),
            open: Some(Open {
                app: self.installed.clone(),
                args: vec!["--shown".into()],
                hidden: false,
                env: Vec::new(),
            }),
            eject: None,
            result: self.updates.join("result"),
        }
    }

    fn result(&self) -> Option<String> {
        std::fs::read_to_string(self.updates.join("result")).ok()
    }
}

/// A computer where time costs nothing and what is opened does as told.
#[derive(Default)]
struct Pretend {
    /// How long the old BoltTorrent still runs.
    leaves: Cell<Duration>,
    /// The versions that start; the others end at once.
    starts: Vec<&'static str>,
    opened: RefCell<Vec<(String, Vec<String>)>>,
    up: Cell<bool>,
    result: PathBuf,
    ejected: RefCell<Vec<PathBuf>>,
}

impl World for Pretend {
    fn alive(&self, _: i32) -> bool {
        !self.leaves.get().is_zero()
    }
    fn runs(&self, _: &Path) -> bool {
        self.up.get()
    }
    fn open(&self, o: &Open) -> io::Result<()> {
        let v = version(&o.app);
        self.up.set(self.starts.contains(&v.as_str()));
        if self.up.get() {
            // What the new one does first (`Updates::settle`).
            let _ = std::fs::remove_file(&self.result);
        }
        self.opened.borrow_mut().push((v, o.args.clone()));
        Ok(())
    }
    fn eject(&self, volume: &Path) {
        self.ejected.borrow_mut().push(volume.to_owned());
    }
    fn rest(&self, d: Duration) {
        self.leaves.set(self.leaves.get().saturating_sub(d));
    }
}

#[test]
fn a_new_version_is_made_ready_and_changes_places_with_the_old_one() {
    let lab = lab();
    lab.bring(ID, "2.7.0", "2.7.0", |_| {}).unwrap();
    assert!(is_ready(&lab.ready, &lab.installed, "2.7.0"));
    assert!(!is_ready(&lab.ready, &lab.installed, "2.8.0"));
    assert_eq!(version(&lab.installed), "2.6.0", "nothing is changed yet");
    assert!(!lab.ready.with_extension("part").exists());

    let world = Pretend {
        leaves: Cell::new(Duration::from_secs(9)),
        starts: vec!["2.6.0", "2.7.0"],
        result: lab.updates.join("result"),
        ..Pretend::default()
    };
    assert_eq!(finish(&lab.job(), &world, &|_| {}), code::OK);
    assert_eq!(version(&lab.installed), "2.7.0");
    verify(&lab.installed).unwrap();
    assert_eq!(*world.opened.borrow(), [("2.7.0".to_owned(), vec!["--shown".to_owned()])]);
    // The old one is there until the new one has started and clears up.
    assert_eq!(version(&lab.ready), "2.6.0");
    clear(&lab.ready);
    assert!(!lab.ready.exists() && lab.installed.exists());
}

#[test]
fn an_update_on_the_way_out_starts_nothing() {
    let lab = lab();
    lab.bring(ID, "2.7.0", "2.7.0", |_| {}).unwrap();
    let world = Pretend::default();
    let job = Job { open: None, ..lab.job() };
    assert_eq!(finish(&job, &world, &|_| {}), code::OK);
    assert_eq!((version(&lab.installed).as_str(), lab.result().as_deref()), ("2.7.0", Some("0")));
    assert!(world.opened.borrow().is_empty());
}

#[test]
fn a_version_that_does_not_start_gives_way_to_the_old_one() {
    let lab = lab();
    lab.bring(ID, "2.7.0", "2.7.0", |_| {}).unwrap();
    let world = Pretend {
        starts: vec!["2.6.0"],
        result: PathBuf::from("/nobody/reads"),
        ..Pretend::default()
    };
    assert_eq!(finish(&lab.job(), &world, &|_| {}), code::NO_START);
    assert_eq!(version(&lab.installed), "2.6.0");
    assert_eq!(lab.result().as_deref(), Some("11"));
    let opened: Vec<String> = world.opened.borrow().iter().map(|o| o.0.clone()).collect();
    assert_eq!(opened, ["2.7.0", "2.6.0"]);
}

#[test]
fn nothing_is_changed_while_it_runs_or_where_it_is_no_more() {
    let lab = lab();
    lab.bring(ID, "2.7.0", "2.7.0", |_| {}).unwrap();
    // It does not quit.
    let world = Pretend { leaves: Cell::new(Duration::from_secs(3600)), ..Pretend::default() };
    assert_eq!(finish(&lab.job(), &world, &|_| {}), code::RUNNING);
    assert_eq!((version(&lab.installed).as_str(), lab.result().as_deref()), ("2.6.0", Some("3")));
    assert!(world.opened.borrow().is_empty(), "it is open");

    // Somebody has updated it by hand meanwhile.
    let world = || Pretend { starts: vec!["2.6.0", "2.6.1"], ..Pretend::default() };
    std::fs::remove_dir_all(&lab.installed).unwrap();
    app(&lab.dir.path().join("Applications"), "BoltTorrent.app", ID, "2.6.1");
    let w = world();
    assert_eq!(finish(&lab.job(), &w, &|_| {}), code::GONE);
    assert_eq!(version(&lab.installed), "2.6.1");
    assert_eq!(w.opened.borrow().len(), 1, "it is started again all the same");

    // Or moved the app away.
    std::fs::rename(&lab.installed, lab.dir.path().join("elsewhere.app")).unwrap();
    assert_eq!(finish(&Job { open: None, ..lab.job() }, &world(), &|_| {}), code::GONE);
    assert!(!lab.installed.exists() && version(&lab.ready) == "2.7.0");

    // Its folder cannot be written any more.
    let lab = self::lab();
    lab.bring(ID, "2.7.0", "2.7.0", |_| {}).unwrap();
    let dir = lab.installed.parent().unwrap();
    let mode = |m: u32| std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(m)).unwrap();
    mode(0o555);
    let done = finish(&Job { open: None, ..lab.job() }, &world(), &|_| {});
    let place = place_with(&lab.installed.join("Contents/MacOS/bolttorrent"), Path::new("/nobody"), |_| None);
    mode(0o755);
    assert_eq!((done, version(&lab.installed).as_str()), (code::DISK, "2.6.0"));
    assert_eq!(place, Place::NoRight);
}

#[test]
fn what_is_not_the_new_version_is_refused() {
    let lab = lab();
    let untrusted = |r: Result<(), UpdateFault>| match r {
        Err(UpdateFault::Untrusted(why)) => why,
        other => panic!("{other:?}"),
    };
    let why = untrusted(lab.bring("org.somebody.else", "2.7.0", "2.7.0", |_| {}));
    assert!(why.contains("another app"), "{why}");
    let why = untrusted(lab.bring(ID, "2.6.5", "2.7.0", |_| {}));
    assert!(why.contains("2.6.5"), "{why}");
    // A file changed after the signature.
    let why = untrusted(lab.bring(ID, "2.7.0", "2.7.0", |a| {
        std::fs::write(a.join("Contents/Resources/LICENSE"), "changed").unwrap();
    }));
    assert!(why.contains("codesign"), "{why}");
    // For another processor.
    let why = untrusted(lab.bring(ID, "2.7.0", "2.7.0", |a| {
        let exe = a.join("Contents/MacOS/bolttorrent");
        std::fs::write(&exe, [0xcfu8, 0xfa, 0xed, 0xfe, 9, 0, 0, 1, 0, 0, 0, 0]).unwrap();
    }));
    assert!(why.contains("processor"), "{why}");
    // No app at all, and no archive at all.
    let file = lab.updates.join("other.tar.xz");
    pack(&lab.dir.path().join("release"), &file);
    untrusted(make_ready(&file, &lab.ready, &lab.installed, "2.7.0"));
    std::fs::write(&file, "MZ").unwrap();
    assert!(matches!(make_ready(&file, &lab.ready, &lab.installed, "2.7.0"), Err(UpdateFault::Disk(_))));
    assert!(!lab.ready.exists() && !lab.ready.with_extension("part").exists(), "nothing of it stays");
    assert_eq!(version(&lab.installed), "2.6.0");

    // One that lay ready and has changed since.
    lab.bring(ID, "2.7.0", "2.7.0", |_| {}).unwrap();
    std::fs::write(lab.ready.join("Contents/Resources/LICENSE"), "changed").unwrap();
    assert!(!is_ready(&lab.ready, &lab.installed, "2.7.0"));
}

#[test]
fn two_folders_change_places_in_one_step_or_in_three() {
    for (way, name) in [(exchange as fn(&Path, &Path) -> _, "one"), (in_steps, "three")] {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        std::fs::write(a.join("new"), "").unwrap();
        way(&a, &b).unwrap();
        assert!(b.join("new").exists() && a.exists() && !a.join("new").exists(), "{name}");
        // With nothing to exchange, what is there stays.
        assert_eq!(way(&dir.path().join("none"), &b).unwrap_err().0, code::DISK, "{name}");
        assert!(b.join("new").exists(), "{name}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "{name}");
    }
}

#[test]
fn a_copy_knows_where_it_stands() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let none = |_: &Path| None;
    let at = |dir: &str| {
        std::fs::create_dir_all(home.join(dir).join("BoltTorrent.app/Contents/MacOS")).unwrap();
        home.join(dir).join("BoltTorrent.app/Contents/MacOS/bolttorrent")
    };
    let app = |dir: &str| home.join(dir).join("BoltTorrent.app");
    assert_eq!(place_with(&at("Applications"), home, none), Place::Bundle { app: app("Applications") });
    assert_eq!(place_with(&at("Tools/Net"), home, none), Place::Bundle { app: app("Tools/Net") });
    // A build started by its path.
    assert_eq!(place_with(&home.join("target/debug/bolttorrent"), home, none), Place::Loose);
    for dir in ["Downloads", "Desktop/new"] {
        let p = place_with(&at(dir), home, none);
        assert_eq!(p, Place::Passing { app: app(dir), from: app(dir), can_move: true }, "{dir}");
    }
    // The hidden copy macOS makes of an app from Downloads.
    let hidden = at("AppTranslocation/7F2C/d");
    let p = place_with(&hidden, home, |_| Some(app("Downloads")));
    assert_eq!(
        p,
        Place::Passing { app: app("AppTranslocation/7F2C/d"), from: app("Downloads"), can_move: true }
    );
    // The real function is there; an app macOS has not moved is its own original.
    assert_eq!(original(&app("Applications")), Some(app("Applications")));
    assert_eq!(p.shown(), super::super::UpdatePlace::Image { can_move: true });
}

/// The copy on a disk image, and one that is moved into a folder for apps.
#[test]
fn a_copy_on_a_disk_image_is_put_into_its_place() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    let on_image = app(&dir.join("image"), "BoltTorrent.app", ID, "2.7.0");
    let _ = tool(
        "/usr/bin/xattr",
        &["-w".as_ref(), "com.apple.quarantine".as_ref(), "0083;0;Safari;".as_ref(), on_image.as_os_str()],
    );
    let image = dir.join("x.dmg");
    tool(
        "/usr/bin/hdiutil",
        &[
            "create".as_ref(), "-quiet".as_ref(), "-srcfolder".as_ref(), dir.join("image").as_os_str(),
            "-volname".as_ref(), "BT test".as_ref(), image.as_os_str(),
        ],
    )
    .unwrap();
    let mount = dir.join("mount");
    std::fs::create_dir(&mount).unwrap();
    tool(
        "/usr/bin/hdiutil",
        &[
            "attach".as_ref(), "-quiet".as_ref(), "-nobrowse".as_ref(), "-readonly".as_ref(),
            "-mountpoint".as_ref(), mount.as_os_str(), image.as_os_str(),
        ],
    )
    .unwrap();
    struct Away(PathBuf);
    impl Drop for Away {
        fn drop(&mut self) {
            let _ = tool("/usr/bin/hdiutil", &["detach".as_ref(), "-force".as_ref(), self.0.as_os_str()]);
        }
    }
    let _away = Away(mount.clone());
    let there = mount.join("BoltTorrent.app");
    let p = place_with(&there.join("Contents/MacOS/bolttorrent"), dir, |_| None);
    assert_eq!(p, Place::Passing { app: there.clone(), from: there.clone(), can_move: true });
    assert_eq!(image_of(&there), None, "only what is under /Volumes is ejected");

    // Into an empty place, then over an older version.
    let own = Bundle::read(&there).unwrap();
    let ready = dir.join("data/ready");
    let apps = dir.join("Applications");
    std::fs::create_dir_all(&apps).unwrap();
    let target = apps.join("BoltTorrent.app");
    put(&own, &target, &ready).unwrap();
    assert_eq!(version(&target), "2.7.0");
    std::fs::remove_dir_all(&target).unwrap();
    app(&apps, "BoltTorrent.app", ID, "2.5.0");
    put(&own, &target, &ready).unwrap();
    assert_eq!(version(&target), "2.7.0");
    verify(&target).unwrap();
    let marks = tool("/usr/bin/xattr", &["-r".as_ref(), target.as_os_str()]).unwrap();
    assert!(!String::from_utf8_lossy(&marks).contains("quarantine"));
    assert!(!ready.exists());
}

#[test]
fn a_program_says_for_which_processors_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("x");
    let of = |bytes: &[u8]| {
        std::fs::write(&file, bytes).unwrap();
        (runs_on(&file, System::MacArm).unwrap(), runs_on(&file, System::MacIntel).unwrap())
    };
    assert_eq!(of(&[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1, 0, 0, 0, 0]), (true, false));
    assert_eq!(of(&[0xcf, 0xfa, 0xed, 0xfe, 0x07, 0, 0, 1, 0, 0, 0, 0]), (false, true));
    let mut both = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2];
    both.extend([1, 0, 0, 7]);
    both.extend([0; 16]);
    both.extend([1, 0, 0, 0x0c]);
    both.extend([0; 16]);
    assert_eq!(of(&both), (true, true));
    assert_eq!(of(b"#!/bin/sh\n"), (false, false));
    // What the system itself says about its own tool.
    assert!(runs_on(Path::new("/usr/bin/true"), System::here()).unwrap());
}

#[test]
fn the_helper_leaves_a_usual_start_alone() {
    let args = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
    assert_eq!(helper(args(&["bolttorrent"])), None);
    assert_eq!(helper(args(&["bolttorrent", "--minimized"])), None);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("job.json");
    assert_eq!(helper(args(&["bolttorrent", HELPER, &file.to_string_lossy()])), Some(2));
}
