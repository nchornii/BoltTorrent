//! Every flow and failure of the engine, on the fakes: a temp folder, an in-memory registry, fake
//! shortcuts and processes. Nothing here touches the real system.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use bolttorrent_winint::{self as winint, APP_ID, Assoc, reg::Reg};

use crate::{
    Action, Event, Options, Request, SetupError,
    payload::{Payload, tests::make_setup},
    perform, plan::{self, Step},
    selfremove::{self, Start},
    state::{
        self, APP_EXE, CLASSIC_EXE, LEGACY_UNINSTALL, RECORD, SETUP_EXE, SHORTCUT, UNINSTALL_KEY,
    },
    sys::{
        Procs as _, Shell as _,
        fake::{Behaviour, Op, TestSys},
    },
    version::Relation,
};

const V1: &str = "2.0.0+aaa1111";
const V2: &str = "2.0.0+bbb2222";

struct Bench {
    t: TestSys,
    setups: tempfile::TempDir,
    v1: PathBuf,
    v2: PathBuf,
}

impl Bench {
    fn new() -> Bench {
        let setups = tempfile::tempdir().unwrap();
        let v1 = make_setup(setups.path(), V1, Some(100));
        let v2 = make_setup(setups.path(), V2, Some(200));
        let t = TestSys::new(&v1);
        Bench { t, setups, v1, v2 }
    }

    fn payload(&self, which: &Path) -> Payload {
        Payload::open(which).unwrap().unwrap()
    }

    /// Runs as the setup `which`.
    fn run(&mut self, which: &Path, req: &Request) -> Result<crate::Outcome, SetupError> {
        self.t.sys.paths.setup_exe = which.to_owned();
        let p = self.payload(which);
        perform(&self.t.sys, Some(&p), req, &mut |_| {})
    }

    fn install(&mut self, which: &Path, options: Options) -> Result<crate::Outcome, SetupError> {
        let which = which.to_owned();
        self.run(&which, &Request::new(Action::Install, options))
    }

    fn dir(&self) -> PathBuf {
        self.t.sys.paths.install.clone()
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir().join(name)).unwrap_or_default()
    }

    fn reg(&self) -> &dyn Reg {
        self.t.sys.reg()
    }

    fn entry(&self, name: &str) -> Option<String> {
        self.reg().get(&self.t.sys.root.at(UNINSTALL_KEY), name)
    }

    fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.dir())
            .map(|r| {
                r.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    fn uninstall(&mut self, delete_data: bool) -> Result<crate::Outcome, SetupError> {
        let mut req = Request::new(Action::Uninstall, Options::default());
        req.delete_data = delete_data;
        perform(&self.t.sys, None, &req, &mut |_| {})
    }

    /// Another program's handlers, as qBittorrent leaves them.
    fn qbittorrent(&self) {
        let root = &self.t.sys.root;
        let reg = self.reg();
        reg.set(&root.classes(".torrent"), "", "qBittorrent.File.Torrent")
            .unwrap();
        reg.set(&root.classes("magnet"), "", "URL:Magnet link").unwrap();
        reg.set(&root.classes("magnet"), "URL Protocol", "").unwrap();
        reg.set(
            &root.classes("magnet\\shell\\open\\command"),
            "",
            "\"C:\\qbt\\qbittorrent.exe\" \"%1\"",
        )
        .unwrap();
    }
}

/// The keys that hold values, with their values. Empty keys are left out: Windows always has
/// the parents the in-memory registry makes on the way (Run, Uninstall, RegisteredApplications).
fn values(
    dump: std::collections::BTreeMap<String, std::collections::BTreeMap<String, winint::reg::Value>>,
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<String, winint::reg::Value>> {
    dump.into_iter().filter(|(_, v)| !v.is_empty()).collect()
}

fn no_options() -> Options {
    Options {
        desktop_shortcut: false,
        autostart: false,
        torrent: false,
        magnet: false,
    }
}

// ---- install ------------------------------------------------------------------------------------

#[test]
fn a_first_install_puts_everything_in_place() {
    let b = Bench::new();
    let mut events = Vec::new();
    let p = b.payload(&b.v1.clone());
    perform(
        &b.t.sys,
        Some(&p),
        &Request::new(Action::Install, Options::default()),
        &mut |e| events.push(e),
    )
    .unwrap();
    let dir = b.dir();
    assert_eq!(b.read(APP_EXE), format!("app {V1}").repeat(1000));
    assert!(dir.join(CLASSIC_EXE).exists());
    // the installed setup is this setup, payload and all (Repair needs it)
    assert_eq!(
        std::fs::read(dir.join(SETUP_EXE)).unwrap(),
        std::fs::read(&b.v1).unwrap()
    );
    let record = state::read_record(&b.t.sys, &dir).unwrap();
    assert_eq!(record.version, V1);
    assert_eq!(record.files.len(), 3);
    assert!(dir.join("LICENSE").exists(), "the licence goes next to the exes");
    // no staging folder is left next to it
    let parent: Vec<_> = std::fs::read_dir(dir.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(parent, vec![OsString::from("BoltTorrent")]);

    let shell = &b.t.shell;
    let start = shell
        .read_shortcut(&b.t.sys.paths.start_menu.join(SHORTCUT))
        .unwrap();
    assert_eq!(start.target, dir.join(APP_EXE));
    assert_eq!(start.app_id.as_deref(), Some(APP_ID));
    // the defaults the owner picked: no desktop shortcut, start with Windows on
    assert!(!b.t.sys.paths.desktop.join(SHORTCUT).exists());

    assert_eq!(b.entry("DisplayName").as_deref(), Some("BoltTorrent"));
    assert_eq!(b.entry("DisplayVersion").as_deref(), Some(V1));
    let setup = format!("\"{}\"", dir.join(SETUP_EXE).display());
    assert_eq!(
        b.entry("UninstallString"),
        Some(format!("{setup} --uninstall"))
    );
    assert_eq!(b.entry("ModifyPath"), Some(format!("{setup} --modify")));
    assert_eq!(
        b.entry("InstallLocation"),
        Some(dir.display().to_string())
    );
    assert_eq!(b.entry("BoltTorrentBuild").as_deref(), Some("100"));
    let key = b.t.sys.root.at(UNINSTALL_KEY);
    assert!(b.reg().get_dword(&key, "EstimatedSize").unwrap() > 0);
    assert_eq!(b.reg().get_dword(&key, "NoRepair"), Some(1));

    let exe = dir.join(APP_EXE);
    assert_eq!(
        winint::registered(&b.t.sys.root, &exe),
        Assoc {
            torrent: true,
            magnet: true
        }
    );
    assert_eq!(
        winint::autostart_command(&b.t.sys.root),
        Some(format!("\"{}\" --minimized", exe.display()))
    );
    assert!(b.t.shell.notices.load(std::sync::atomic::Ordering::Relaxed) > 0);

    assert!(matches!(events[0], Event::Checking { .. }));
    assert!(events.iter().any(|e| matches!(e, Event::Bytes { .. })));
    assert!(!events.contains(&Event::Undoing));
}

#[test]
fn an_update_replaces_the_files_and_keeps_the_options() {
    let mut b = Bench::new();
    let mine = Options {
        desktop_shortcut: false,
        autostart: true,
        torrent: false,
        magnet: true,
    };
    b.install(&b.v1.clone(), mine).unwrap();
    let inst = state::detect(&b.t.sys).unwrap();
    assert_eq!(state::current_options(&b.t.sys, &inst), mine);

    // what the window and --quiet --install pass on an update: the options as they are
    let opts = crate::starting_options(&b.t.sys);
    assert_eq!(opts, mine);
    b.install(&b.v2.clone(), opts).unwrap();
    assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));
    assert_eq!(b.entry("DisplayVersion").as_deref(), Some(V2));
    assert_eq!(
        std::fs::read(b.dir().join(SETUP_EXE)).unwrap(),
        std::fs::read(&b.v2).unwrap()
    );
    let inst = state::detect(&b.t.sys).unwrap();
    assert_eq!(state::current_options(&b.t.sys, &inst), mine);
    assert_eq!(inst.version.as_deref(), Some(V2));
    // nothing moved aside is left
    assert_eq!(
        b.files(),
        vec!["LICENSE", CLASSIC_EXE, SETUP_EXE, APP_EXE, RECORD]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_same_version_is_seen_as_installed() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let inst = state::detect(&b.t.sys).unwrap();
    let p = b.payload(&b.v1.clone());
    let plan = plan::make(
        &b.t.sys,
        Some(&inst),
        Some(&p),
        &Request::new(Action::Install, crate::starting_options(&b.t.sys)),
    )
    .unwrap();
    assert_eq!(plan.relation, Some(Relation::Same));
}

#[test]
fn a_newer_installed_version_is_not_replaced_unless_forced() {
    let mut b = Bench::new();
    b.install(&b.v2.clone(), Options::default()).unwrap();
    let r = b.install(&b.v1.clone(), Options::default());
    assert!(
        matches!(&r, Err(SetupError::Newer { installed, ours }) if installed == V2 && ours == V1),
        "{r:?}"
    );
    assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));
    let mut req = Request::new(Action::Install, crate::starting_options(&b.t.sys));
    req.force_downgrade = true;
    let v1 = b.v1.clone();
    b.run(&v1, &req).unwrap();
    assert_eq!(b.read(APP_EXE), format!("app {V1}").repeat(1000));
}

#[test]
fn a_damaged_payload_installs_nothing() {
    let mut b = Bench::new();
    let p = b.payload(&b.v1.clone());
    let mut bytes = std::fs::read(&b.v1).unwrap();
    let mid = (p.setup_len() as usize + bytes.len() - 64) / 2;
    bytes[mid] ^= 0xff;
    let broken = b.setups.path().join("broken.exe");
    std::fs::write(&broken, &bytes).unwrap();
    b.t.sys.paths.setup_exe = broken.clone();
    let r = match Payload::open(&broken) {
        Ok(Some(p)) => perform(
            &b.t.sys,
            Some(&p),
            &Request::new(Action::Install, Options::default()),
            &mut |_| {},
        )
        .map(|_| ()),
        Ok(None) => panic!("the footer is intact"),
        Err(e) => Err(e),
    };
    assert!(matches!(r, Err(SetupError::Damaged { .. })), "{r:?}");
    assert!(!b.dir().exists());
    assert!(!b.reg().exists(&b.t.sys.root.at(UNINSTALL_KEY)));
}

#[test]
fn an_old_deploy_script_install_is_taken_over() {
    let mut b = Bench::new();
    // what tools\deploy.ps1 left: the exes, uninstall.ps1, an Apps entry without a record
    let dir = b.dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(APP_EXE), b"old app").unwrap();
    std::fs::write(dir.join(CLASSIC_EXE), b"old classic").unwrap();
    std::fs::write(dir.join(LEGACY_UNINSTALL), b"# script").unwrap();
    let key = b.t.sys.root.at(UNINSTALL_KEY);
    b.reg().set(&key, "DisplayVersion", "2.0.0+0ld0000-dirty").unwrap();
    b.reg().set(&key, "InstallLocation", &dir.display().to_string()).unwrap();
    b.reg()
        .set(
            &key,
            "UninstallString",
            &format!("powershell.exe -File \"{}\\uninstall.ps1\"", dir.display()),
        )
        .unwrap();
    b.reg().set_dword(&key, "NoModify", 1).unwrap();
    let inst = state::detect(&b.t.sys).unwrap();
    assert!(inst.by_script);
    assert_eq!(inst.version.as_deref(), Some("2.0.0+0ld0000-dirty"));

    b.install(&b.v1.clone(), crate::starting_options(&b.t.sys))
        .unwrap();
    assert!(!dir.join(LEGACY_UNINSTALL).exists());
    assert_eq!(b.read(APP_EXE), format!("app {V1}").repeat(1000));
    assert!(b.entry("UninstallString").unwrap().contains(SETUP_EXE));
    assert!(b.reg().get_dword(&key, "NoModify").is_none());
    assert!(!state::detect(&b.t.sys).unwrap().by_script);
}

#[test]
fn deploy_ps1_after_the_setup_is_believed_over_the_old_record() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    // tools\deploy.ps1 copies new exes and writes its own entry; install.json stays behind
    let key = b.t.sys.root.at(UNINSTALL_KEY);
    b.reg().set(&key, "DisplayVersion", "2.0.0+deploy1").unwrap();
    b.reg()
        .set(&key, "UninstallString", "powershell.exe -File \"x\\uninstall.ps1\"")
        .unwrap();
    let inst = state::detect(&b.t.sys).unwrap();
    assert!(inst.by_script);
    assert_eq!(inst.version.as_deref(), Some("2.0.0+deploy1"));
    assert_eq!(inst.built, None);
}

// ---- closing BoltTorrent ---------------------------------------------------------------------------

#[test]
fn a_running_bolttorrent_is_asked_to_quit() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let exe = b.dir().join(APP_EXE);
    b.t.procs.add(501, &exe, Behaviour::QuitsWhenAsked);
    b.t.procs
        .add(502, &b.dir().join(CLASSIC_EXE), Behaviour::ClosesOnWmClose);
    b.install(&b.v2.clone(), crate::starting_options(&b.t.sys))
        .unwrap();
    let log = b.t.procs.log();
    assert!(log.contains(&format!("ask-quit {}", exe.display())), "{log:?}");
    assert!(log.contains(&"close 502".to_owned()), "{log:?}");
    assert!(!log.iter().any(|l| l.starts_with("kill")), "{log:?}");
}

/// What `--update` asks for.
fn update(b: &Bench) -> Request {
    let mut req = Request::new(Action::Install, crate::starting_options(&b.t.sys));
    req.close_wait = plan::CLOSE_WAIT_UPDATE;
    req.leave_wait = plan::LEAVE_WAIT_UPDATE;
    req.unpack_first = true;
    req
}

/// The files are unpacked and checked while the old version still runs; it is closed right before they
/// take their places. A setup somebody starts by hand closes it first, as before.
#[test]
fn an_update_unpacks_before_the_app_closes() {
    let order = |b: &mut Bench, req: &Request| {
        let v2 = b.v2.clone();
        b.t.sys.paths.setup_exe = v2.clone();
        let p = b.payload(&v2);
        let mut steps = Vec::new();
        crate::perform_update(&b.t.sys, Some(&p), req, &mut |e| {
            if let Event::Step { step, .. } = e {
                steps.push(step);
            }
        })
        .unwrap();
        let at = |s: Step| steps.iter().position(|x| *x == s).unwrap();
        (at(Step::StageFiles), at(Step::CloseApp), at(Step::PlaceFiles))
    };
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let mut req = update(&b);
    let (stage, close, place) = order(&mut b, &req);
    assert!(stage < close && close < place);
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    req.unpack_first = false;
    let (stage, close, _) = order(&mut b, &req);
    assert!(close < stage);
}

/// With no room for the files the open BoltTorrent need not close at all.
#[test]
fn an_update_without_room_leaves_the_app_open() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    b.t.procs.add(508, &b.dir().join(APP_EXE), Behaviour::Listens);
    b.t.fs.set_free(Some(1000));
    let req = update(&b);
    let v2 = b.v2.clone();
    let r = b.run(&v2, &req);
    assert!(matches!(r, Err(SetupError::NoSpace { .. })), "{r:?}");
    assert_eq!(b.t.procs.log(), Vec::<String>::new(), "nobody was asked to close");
    assert_eq!(b.read(APP_EXE), format!("app {V1}").repeat(1000));
    let left = std::fs::read_dir(b.dir()).unwrap().flatten().map(|f| f.file_name());
    assert!(!left.into_iter().any(|n| n.to_string_lossy().ends_with(".new")));
}

/// The app starts its update and quits. It takes a second or more to close, and talks to nobody
/// meanwhile: the setup waits for it and asks nothing.
#[test]
fn an_update_lets_the_app_that_started_it_close_by_itself() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    b.t.procs
        .add(503, &b.dir().join(APP_EXE), Behaviour::Leaves { waits: 1 });
    let req = update(&b);
    let v2 = b.v2.clone();
    b.run(&v2, &req).unwrap();
    assert_eq!(b.t.procs.log(), Vec::<String>::new(), "nobody was asked or closed");
    assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));
}

/// A file move between two disks outlasts every wait: the update goes in when it is over.
#[test]
fn an_update_waits_out_a_long_file_move() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    // left alone, asked, after WM_CLOSE: three waits; it ends during the one after them
    b.t.procs
        .add(504, &b.dir().join(APP_EXE), Behaviour::Leaves { waits: 4 });
    let req = update(&b);
    let v2 = b.v2.clone();
    b.t.sys.paths.setup_exe = v2.clone();
    let p = b.payload(&v2);
    crate::perform_update(&b.t.sys, Some(&p), &req, &mut |_| {}).unwrap();
    assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));
    assert!(!b.t.procs.log().iter().any(|l| l.starts_with("kill")));

    // one that never ends: the update gives up and changes nothing
    b.t.procs.add(505, &b.dir().join(APP_EXE), Behaviour::Stubborn);
    let v1 = b.v1.clone();
    let p = b.payload(&v1);
    let mut req = update(&b);
    req.force_downgrade = true;
    let r = crate::perform_update(&b.t.sys, Some(&p), &req, &mut |_| {});
    assert!(matches!(r, Err(SetupError::AppRunning { .. })), "{r:?}");
    assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));
}

/// A BoltTorrent with a config of its own does not hear `--do quit`; its process id reaches it.
#[test]
fn every_open_copy_is_asked_by_its_process() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let exe = b.dir().join(APP_EXE);
    b.t.procs.add(506, &exe, Behaviour::Listens);
    b.t.procs.add(507, &exe, Behaviour::Listens);
    b.install(&b.v2.clone(), crate::starting_options(&b.t.sys))
        .unwrap();
    assert_eq!(b.t.procs.log(), ["signal-quit 506", "signal-quit 507"]);
}

#[test]
fn a_bolttorrent_that_refuses_to_quit_stops_the_update() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let before = values(b.t.reg.dump());
    b.t.procs.add(601, &b.dir().join(APP_EXE), Behaviour::Stubborn);
    let r = b.install(&b.v2.clone(), crate::starting_options(&b.t.sys));
    assert!(matches!(&r, Err(SetupError::AppRunning { names }) if names[0].contains("601")), "{r:?}");
    assert_eq!(r.as_ref().unwrap_err().exit_code(), crate::error::code::APP_RUNNING);
    assert_eq!(b.read(APP_EXE), format!("app {V1}").repeat(1000));
    assert_eq!(values(b.t.reg.dump()), before);

    // «Close by force» (--force-close)
    let mut req = Request::new(Action::Install, crate::starting_options(&b.t.sys));
    req.force_close = true;
    let v2 = b.v2.clone();
    b.run(&v2, &req).unwrap();
    assert!(b.t.procs.log().contains(&"kill 601".to_owned()));
    assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));
}

#[test]
fn uninstall_stops_when_bolttorrent_will_not_close() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    b.t.procs.add(700, &b.dir().join(APP_EXE), Behaviour::Stubborn);
    assert!(matches!(
        b.uninstall(false),
        Err(SetupError::AppRunning { .. })
    ));
    assert!(b.dir().join(APP_EXE).exists());
    assert!(b.reg().exists(&b.t.sys.root.at(UNINSTALL_KEY)));
}

// ---- failures and rollback ----------------------------------------------------------------------

#[test]
fn a_locked_file_rolls_the_update_back() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let before_files = b.files();
    let before_reg = values(b.t.reg.dump());
    // bolttorrent.exe is swapped first, then the classic window's exe is held by another program
    b.t.fs.fail(Op::Rename, CLASSIC_EXE, 32);
    let r = b.install(&b.v2.clone(), crate::starting_options(&b.t.sys));
    assert!(matches!(&r, Err(SetupError::Locked { path }) if path.ends_with(CLASSIC_EXE)), "{r:?}");
    assert_eq!(r.unwrap_err().exit_code(), crate::error::code::LOCKED);
    assert_eq!(b.read(APP_EXE), format!("app {V1}").repeat(1000));
    assert_eq!(b.files(), before_files, "no .new or .old file is left");
    assert_eq!(values(b.t.reg.dump()), before_reg);
    assert_eq!(
        state::read_record(&b.t.sys, &b.dir()).unwrap().version,
        V1
    );
}

#[test]
fn a_disk_that_fills_up_leaves_no_half_folder() {
    let mut b = Bench::new();
    b.t.fs.fail_write_after(CLASSIC_EXE, 100, 112);
    let r = b.install(&b.v1.clone(), Options::default());
    assert!(matches!(r, Err(SetupError::NoSpace { .. })), "{r:?}");
    assert!(!b.dir().exists());
    let programs = b.dir().parent().unwrap().to_owned();
    assert!(
        std::fs::read_dir(&programs)
            .map(|mut d| d.next().is_none())
            .unwrap_or(true),
        "the staging folder went too"
    );
    assert!(!b.t.sys.paths.start_menu.join(SHORTCUT).exists());
    assert!(values(b.t.reg.dump()).is_empty(), "{:?}", values(b.t.reg.dump()));
}

#[test]
fn too_little_space_is_found_before_anything_is_written() {
    let mut b = Bench::new();
    b.t.fs.set_free(Some(1000));
    let r = b.install(&b.v1.clone(), Options::default());
    assert!(matches!(r, Err(SetupError::NoSpace { need, free: 1000, .. }) if need > 1000), "{r:?}");
    assert!(!b.dir().exists());
}

#[test]
fn a_registry_failure_puts_everything_back() {
    let mut b = Bench::new();
    b.qbittorrent();
    let before = values(b.t.reg.dump());
    // the Run key is written after the files, the shortcuts and the Apps entry
    b.t.reg
        .fail_writes_under(Some(&b.t.sys.root.run_key()));
    let o = Options {
        autostart: true,
        ..Options::default()
    };
    let r = b.install(&b.v1.clone(), o);
    assert!(matches!(r, Err(SetupError::Registry { .. })), "{r:?}");
    b.t.reg.fail_writes_under(None);
    assert_eq!(values(b.t.reg.dump()), before);
    assert!(!b.dir().exists());
    assert!(!b.t.sys.paths.start_menu.join(SHORTCUT).exists());
    assert!(!b.t.sys.paths.desktop.join(SHORTCUT).exists());

    // and a failure in the handlers, the last step that changes anything
    b.t.reg
        .fail_writes_under(Some(&b.t.sys.root.at("RegisteredApplications")));
    let r = b.install(&b.v1.clone(), Options::default());
    assert!(matches!(r, Err(SetupError::Registry { .. })), "{r:?}");
    b.t.reg.fail_writes_under(None);
    assert_eq!(values(b.t.reg.dump()), before, "qBittorrent's handlers are as they were");
}

#[test]
fn a_shortcut_that_cannot_be_written_rolls_back() {
    let mut b = Bench::new();
    b.t.shell
        .fail_shortcuts
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let r = b.install(&b.v1.clone(), Options::default());
    assert!(matches!(r, Err(SetupError::Shortcut { .. })), "{r:?}");
    assert!(!b.dir().exists());
}

// ---- repair and change --------------------------------------------------------------------------

#[test]
fn repair_puts_back_only_what_changed() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    std::fs::write(b.dir().join(CLASSIC_EXE), b"scribbled").unwrap();
    std::fs::remove_file(b.t.sys.paths.start_menu.join(SHORTCUT)).unwrap();
    b.reg().delete_tree(&b.t.sys.root.at(UNINSTALL_KEY)).unwrap();
    // bolttorrent.exe is intact: unpacking it again would hit this fault
    b.t.fs.fail(Op::Create, &format!("{APP_EXE}.new"), 5);
    let v1 = b.v1.clone();
    let out = b
        .run(&v1, &Request::new(Action::Repair, no_options()))
        .unwrap();
    assert_eq!(out.replaced, vec![CLASSIC_EXE.to_owned()], "the window says what it put back");
    assert_eq!(b.read(CLASSIC_EXE), format!("classic {V1}").repeat(700));
    assert!(b.t.sys.paths.start_menu.join(SHORTCUT).exists());
    assert_eq!(b.entry("DisplayVersion").as_deref(), Some(V1));
    // the options stay as Windows has them, whatever was passed
    let inst = state::detect(&b.t.sys).unwrap();
    assert_eq!(state::current_options(&b.t.sys, &inst), Options::default());
}

#[test]
fn repair_without_an_install_says_so() {
    let mut b = Bench::new();
    let v1 = b.v1.clone();
    let r = b.run(&v1, &Request::new(Action::Repair, Options::default()));
    assert!(matches!(r, Err(SetupError::NotInstalled)), "{r:?}");
}

#[test]
fn change_touches_only_the_options() {
    let mut b = Bench::new();
    b.qbittorrent();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let app_before = std::fs::read(b.dir().join(APP_EXE)).unwrap();
    let want = Options {
        desktop_shortcut: false,
        autostart: true,
        torrent: false,
        magnet: true,
    };
    perform(
        &b.t.sys,
        None,
        &Request::new(Action::Modify, want),
        &mut |_| {},
    )
    .unwrap();
    let inst = state::detect(&b.t.sys).unwrap();
    assert_eq!(state::current_options(&b.t.sys, &inst), want);
    assert!(!b.t.sys.paths.desktop.join(SHORTCUT).exists());
    assert_eq!(
        b.reg()
            .get(&b.t.sys.root.classes(".torrent"), "")
            .as_deref(),
        Some("qBittorrent.File.Torrent"),
        ".torrent went back to qBittorrent"
    );
    assert_eq!(
        winint::autostart_command(&b.t.sys.root),
        Some(format!("\"{}\" --minimized", b.dir().join(APP_EXE).display()))
    );
    assert_eq!(std::fs::read(b.dir().join(APP_EXE)).unwrap(), app_before);
    assert_eq!(inst.record.unwrap().options, want);

    // nothing to change: nothing runs
    let p = plan::make(
        &b.t.sys,
        Some(&state::detect(&b.t.sys).unwrap()),
        None,
        &Request::new(Action::Modify, want),
    )
    .unwrap();
    assert!(p.steps.is_empty());
}

// ---- uninstall ----------------------------------------------------------------------------------

fn seeds(b: &Bench) -> PathBuf {
    let data = b.t.sys.paths.data.clone();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("seeds.json"), b"[{\"name\":\"precious\"}]").unwrap();
    data
}

#[test]
fn uninstall_removes_bolttorrent_and_keeps_the_list() {
    let mut b = Bench::new();
    b.qbittorrent();
    let before = values(b.t.reg.dump());
    b.install(
        &b.v1.clone(),
        Options {
            autostart: true,
            ..Options::default()
        },
    )
    .unwrap();
    // the app registered its notification sender meanwhile
    winint::set_notifications(&b.t.sys.root, true, APP_ID, None).unwrap();
    let data = seeds(&b);

    let out = b.uninstall(false).unwrap();
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    assert!(out.leftovers.is_empty(), "{:?}", out.leftovers);
    assert!(!b.dir().exists());
    assert!(!b.t.sys.paths.start_menu.join(SHORTCUT).exists());
    assert!(!b.t.sys.paths.desktop.join(SHORTCUT).exists());
    // the handlers are given back as the app's own «off» does: it keeps the generic MIME type
    // it wrote under .torrent (qBittorrent writes the same)
    let mut after = values(b.t.reg.dump());
    if let Some(t) = after.get_mut("software\\classes\\.torrent") {
        t.remove("content type");
    }
    assert_eq!(after, before, "handlers given back, entries gone");
    assert_eq!(
        std::fs::read(data.join("seeds.json")).unwrap(),
        b"[{\"name\":\"precious\"}]"
    );
    assert_eq!(b.t.fs.trashed(), 0);
    assert!(state::detect(&b.t.sys).is_none());
}

#[test]
fn uninstall_can_take_the_list_too_when_asked() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let data = seeds(&b);
    b.uninstall(true).unwrap();
    assert!(!data.exists());
    assert_eq!(b.t.fs.trashed(), 1, "to the Recycle Bin, not deleted for good");
}

#[test]
fn a_list_that_cannot_go_to_the_recycle_bin_stays() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let data = seeds(&b);
    b.t.fs.fail(Op::Trash, "bolttorrent", 5);
    let out = b.uninstall(true).unwrap();
    assert!(data.join("seeds.json").exists());
    assert_eq!(out.notes.len(), 1, "{:?}", out.notes);
    assert!(!b.dir().exists(), "the rest still went");
}

#[test]
fn uninstall_leaves_files_that_are_not_bolttorrents() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    std::fs::write(b.dir().join("my notes.txt"), b"mine").unwrap();
    let out = b.uninstall(false).unwrap();
    assert_eq!(b.files(), vec!["my notes.txt".to_owned()]);
    assert_eq!(out.notes.len(), 1);
    assert!(out.leftovers.is_empty());
}

#[test]
fn a_handler_another_program_took_later_is_left_alone() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    // the user made another program the magnet handler after installing BoltTorrent
    let root = b.t.sys.root.clone();
    b.reg()
        .set(
            &root.classes("magnet\\shell\\open\\command"),
            "",
            "\"C:\\Other\\other.exe\" \"%1\"",
        )
        .unwrap();
    b.uninstall(false).unwrap();
    assert_eq!(
        b.reg()
            .get(&root.classes("magnet\\shell\\open\\command"), "")
            .as_deref(),
        Some("\"C:\\Other\\other.exe\" \"%1\"")
    );
    assert!(!b.reg().exists(&root.classes("BoltTorrent.torrent")));
}

#[test]
fn an_autostart_of_another_copy_is_not_removed() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    winint::set_autostart(
        &b.t.sys.root,
        true,
        Path::new("D:\\dev\\dist\\bolttorrent.exe"),
    )
    .unwrap();
    b.uninstall(false).unwrap();
    assert!(winint::autostart(&b.t.sys.root));
}

// ---- «Stop» in the window -----------------------------------------------------------------------

fn cancel_on(b: &mut Bench, when: impl Fn(&Event) -> bool) -> Result<crate::Outcome, SetupError> {
    use std::sync::{Arc, atomic::AtomicBool};
    let flag = Arc::new(AtomicBool::new(false));
    let mut req = Request::new(Action::Install, Options::default());
    req.cancel = Some(flag.clone());
    let v1 = b.v1.clone();
    b.t.sys.paths.setup_exe = v1.clone();
    let p = b.payload(&v1);
    perform(&b.t.sys, Some(&p), &req, &mut |e| {
        if when(&e) {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    })
}

#[test]
fn stop_while_unpacking_leaves_the_pc_as_it_was() {
    let mut b = Bench::new();
    b.qbittorrent();
    let before = values(b.t.reg.dump());
    let r = cancel_on(&mut b, |e| matches!(e, Event::Bytes { .. }));
    assert!(matches!(r, Err(SetupError::Cancelled)), "{r:?}");
    assert_eq!(r.unwrap_err().exit_code(), crate::error::code::CANCELLED);
    assert!(!b.dir().exists());
    let programs = b.dir().parent().unwrap().to_owned();
    assert!(
        std::fs::read_dir(&programs)
            .map(|mut d| d.next().is_none())
            .unwrap_or(true),
        "no staging folder is left"
    );
    assert_eq!(values(b.t.reg.dump()), before);
}

#[test]
fn stop_after_the_files_puts_back_the_shortcut_and_the_folder() {
    let mut b = Bench::new();
    let r = cancel_on(&mut b, |e| {
        matches!(
            e,
            Event::Step {
                step: plan::Step::StartMenu,
                ..
            }
        )
    });
    assert!(matches!(r, Err(SetupError::Cancelled)), "{r:?}");
    assert!(!b.dir().exists());
    assert!(!b.t.sys.paths.start_menu.join(SHORTCUT).exists());
    assert!(values(b.t.reg.dump()).is_empty());
}

#[test]
fn uninstall_does_not_stop_half_way() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let mut req = Request::new(Action::Uninstall, Options::default());
    req.cancel = Some(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)));
    assert!(!req.cancelled());
    perform(&b.t.sys, None, &req, &mut |_| {}).unwrap();
    assert!(state::detect(&b.t.sys).is_none());
}

// ---- what the window reads ------------------------------------------------------------------------

#[test]
fn the_window_learns_how_much_data_stays_and_how_many_seeds() {
    let b = Bench::new();
    assert_eq!(state::data_summary(&b.t.sys), None, "no folder yet");
    let data = b.t.sys.paths.data.clone();
    std::fs::create_dir_all(data.join("logs")).unwrap();
    std::fs::write(
        data.join("seeds.json"),
        br#"{"seeds":[{"name":"a"},{"name":"b"},{"name":"c"}],"settings":{}}"#,
    )
    .unwrap();
    std::fs::write(data.join("logs").join("today.log"), vec![b'x'; 1000]).unwrap();
    let s = state::data_summary(&b.t.sys).unwrap();
    assert_eq!(s.seeds, Some(3));
    let json = std::fs::metadata(data.join("seeds.json")).unwrap().len();
    assert_eq!(s.bytes, json + 1000);
    // with a byte order mark in front (an editor saved it)
    std::fs::write(data.join("seeds.json"), b"\xef\xbb\xbf{\"seeds\":[{}]}").unwrap();
    assert_eq!(state::data_summary(&b.t.sys).unwrap().seeds, Some(1));
    // a damaged list (zeros, as on 2026-12-10) still has a size, but no count
    std::fs::write(data.join("seeds.json"), vec![0u8; 64]).unwrap();
    let s = state::data_summary(&b.t.sys).unwrap();
    assert_eq!(s.seeds, None);
    assert_eq!(s.bytes, 64 + 1000);
}

#[test]
fn the_maintenance_page_sees_what_is_in_place() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let inst = state::detect(&b.t.sys).unwrap();
    let s = state::status(&b.t.sys, &inst);
    assert_eq!(
        s,
        state::Status {
            files: Some(true),
            start_menu: true,
            apps_entry: true
        }
    );
    assert_eq!(state::installed_on(&b.t.sys, &inst), Some(state::today()));
    std::fs::write(b.dir().join(CLASSIC_EXE), b"scribbled").unwrap();
    std::fs::remove_file(b.t.sys.paths.start_menu.join(SHORTCUT)).unwrap();
    let s = state::status(&b.t.sys, &state::detect(&b.t.sys).unwrap());
    assert_eq!(s.files, Some(false));
    assert!(!s.start_menu && s.apps_entry);
}

#[test]
fn the_window_names_the_program_that_has_torrents() {
    let mut b = Bench::new();
    let dir = b.dir();
    assert_eq!(state::torrent_opener(&b.t.sys, &dir), None);
    b.qbittorrent();
    assert_eq!(
        state::torrent_opener(&b.t.sys, &dir).as_deref(),
        Some("qBittorrent")
    );
    b.install(&b.v1.clone(), Options::default()).unwrap();
    assert_eq!(state::torrent_opener(&b.t.sys, &dir), None, "BoltTorrent has them now");
    // what uninstall gives them back to
    assert_eq!(state::previous_opener(&b.t.sys).as_deref(), Some("qBittorrent"));
    // the user's own choice in Windows wins, and a bare exe gives its name
    b.reg()
        .set(
            &b.t.sys.root.at(
                "Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.torrent\\UserChoice",
            ),
            "ProgId",
            "Applications\\uTorrent.exe",
        )
        .unwrap();
    assert_eq!(state::torrent_opener(&b.t.sys, &dir).as_deref(), Some("uTorrent"));
}

#[test]
fn an_open_bolttorrent_is_seen_but_a_waiting_setup_is_not() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let dir = b.dir();
    assert!(state::open_copies(&b.t.sys, &dir).is_empty());
    b.t.procs.add(51, &dir.join(SETUP_EXE), Behaviour::Stubborn);
    assert!(state::open_copies(&b.t.sys, &dir).is_empty());
    b.t.procs.add(50, &dir.join(APP_EXE), Behaviour::QuitsWhenAsked);
    assert_eq!(state::open_copies(&b.t.sys, &dir).len(), 1);
    b.t.sys.ignore_pids = vec![50];
    assert!(state::open_copies(&b.t.sys, &dir).is_empty());
}

// ---- self-removal -------------------------------------------------------------------------------

#[test]
fn only_the_copy_in_the_install_folder_moves_out() {
    let dir = Path::new("C:\\Users\\u\\AppData\\Local\\Programs\\BoltTorrent");
    let temp = Path::new("C:\\Users\\u\\AppData\\Local\\Temp");
    let inside = dir.join(SETUP_EXE);
    assert_eq!(
        selfremove::decide(&inside, dir, false, temp, 77, 0xab),
        Start::Relocate {
            dir: temp.join("BoltTorrent-setup-77-ab"),
            exe: temp.join("BoltTorrent-setup-77-ab").join(SETUP_EXE),
        }
    );
    // case does not matter to Windows
    let upper = PathBuf::from(inside.display().to_string().to_uppercase());
    assert!(matches!(
        selfremove::decide(&upper, dir, false, temp, 1, 1),
        Start::Relocate { .. }
    ));
    assert_eq!(
        selfremove::decide(&inside, dir, true, temp, 77, 1),
        Start::Here,
        "the relocated copy works where it is"
    );
    assert_eq!(
        selfremove::decide(Path::new("D:\\Downloads\\bolttorrent-setup.exe"), dir, false, temp, 1, 1),
        Start::Here
    );
    // a folder that merely starts with the same letters is not inside
    assert_eq!(
        selfremove::decide(
            Path::new("C:\\Users\\u\\AppData\\Local\\Programs\\BoltTorrent2\\bolttorrent-setup.exe"),
            dir,
            false,
            temp,
            1,
            1
        ),
        Start::Here
    );
}

#[test]
fn the_relocated_copy_gets_the_same_arguments_and_where_to_report() {
    let args: Vec<OsString> = ["--uninstall", "--quiet", "--wait-pid", "5", "--relocated"]
        .iter()
        .map(OsString::from)
        .collect();
    let out = selfremove::child_args(&args, 77, Path::new("C:\\T\\result"));
    let out: Vec<String> = out.iter().map(|a| a.to_string_lossy().into()).collect();
    assert_eq!(
        out,
        [
            "--uninstall",
            "--quiet",
            "--relocated",
            "--wait-pid",
            "77",
            "--result",
            "C:\\T\\result"
        ]
    );
}

#[test]
fn the_installed_copy_ends_with_the_relocated_copys_result() {
    let b = Bench::new();
    let sys = &b.t.sys;
    let dir = sys.paths.temp.join("BoltTorrent-setup-4242-1");
    let exe = dir.join(SETUP_EXE);
    // the copy has already reported «BoltTorrent is still open»
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("result"), b"3").unwrap();
    let code = selfremove::relocate(sys, &dir, &exe, &[OsString::from("--uninstall")]).unwrap();
    assert_eq!(code, 3);
    assert_eq!(std::fs::read(&exe).unwrap(), std::fs::read(&b.v1).unwrap());
    let spawned = b.t.procs.spawned.lock().unwrap().clone();
    assert_eq!(spawned[0].0, exe);
    let args: Vec<String> = spawned[0].1.iter().map(|a| a.to_string_lossy().into()).collect();
    assert_eq!(args[..4], ["--uninstall", "--relocated", "--wait-pid", "4242"]);
}

#[test]
fn the_cleanup_command_retries_until_the_folder_is_free() {
    let cmd = selfremove::cleanup_cmdline(Path::new("C:\\T\\BoltTorrent-setup-1-a"));
    assert_eq!(
        cmd,
        "/d /s /c \"for /l %i in (1,1,30) do (rd /s /q \"C:\\T\\BoltTorrent-setup-1-a\" 2>nul & if not exist \"C:\\T\\BoltTorrent-setup-1-a\" exit /b 0 & ping -n 2 127.0.0.1 >nul)\""
    );
    assert_eq!(
        selfremove::delnode_command(Path::new("C:\\P\\BoltTorrent")),
        "rundll32.exe advpack.dll,DelNodeRunDLL32 \"C:\\P\\BoltTorrent\""
    );
}

#[test]
fn uninstall_from_the_installed_copy_removes_the_folder_once_it_quits() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let dir = b.dir();
    let setup = dir.join(SETUP_EXE);
    // the relocated copy runs; the installed setup that started it waits (and is not closed)
    b.t.procs.add(77, &setup, Behaviour::Stubborn);
    b.t.sys.ignore_pids = vec![77];
    // while it runs its file cannot be deleted
    b.t.fs.fail(Op::Remove, SETUP_EXE, 5);
    let out = b.uninstall(false).unwrap();
    assert!(out.leftovers.contains(&setup), "{:?}", out.leftovers);
    assert!(!b.t.procs.log().iter().any(|l| l.contains("77")));

    // it read the result and ended
    b.t.procs.kill(77).unwrap();
    b.t.fs.clear_faults();
    let result = b.t.sys.paths.temp.join("result");
    let notes = selfremove::finalize(&b.t.sys, Some(&result), Some(77), 0, &out.leftovers, &dir, Action::Uninstall);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(std::fs::read_to_string(&result).unwrap(), "0");
    assert!(!dir.exists());
}

#[test]
fn files_that_stay_in_use_go_at_the_next_sign_in() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let dir = b.dir();
    b.t.fs.fail(Op::Remove, SETUP_EXE, 5);
    let out = b.uninstall(false).unwrap();
    let notes = selfremove::finalize(&b.t.sys, None, None, 0, &out.leftovers, &dir, Action::Uninstall);
    assert_eq!(notes.len(), 1);
    let run_once = b
        .reg()
        .get(
            &b.t.sys.root.at("Microsoft\\Windows\\CurrentVersion\\RunOnce"),
            selfremove::RUN_ONCE_VALUE,
        )
        .unwrap();
    assert_eq!(run_once, selfremove::delnode_command(&dir));

    // with a file of the user's in the folder, nothing deletes it whole
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let dir = b.dir();
    b.t.fs.fail(Op::Remove, SETUP_EXE, 5);
    std::fs::write(dir.join("mine.txt"), b"x").unwrap();
    let out = b.uninstall(false).unwrap();
    selfremove::finalize(&b.t.sys, None, None, 0, &out.leftovers, &dir, Action::Uninstall);
    assert!(
        b.reg()
            .get(
                &b.t.sys.root.at("Microsoft\\Windows\\CurrentVersion\\RunOnce"),
                selfremove::RUN_ONCE_VALUE
            )
            .is_none()
    );
}

fn run_once(b: &Bench) -> Option<String> {
    b.reg().get(
        &b.t.sys.root.at("Microsoft\\Windows\\CurrentVersion\\RunOnce"),
        selfremove::RUN_ONCE_VALUE,
    )
}

/// An exe that still runs can be moved aside but not deleted. The folder holds the new version
/// by then: nothing may schedule it for deletion.
#[test]
fn an_update_with_an_old_file_in_use_never_schedules_the_folder_for_deletion() {
    for action in [Action::Install, Action::Repair] {
        let mut b = Bench::new();
        b.install(&b.v1.clone(), Options::default()).unwrap();
        let dir = b.dir();
        b.t.fs.fail(Op::Remove, ".old-", 5);
        let v2 = b.v2.clone();
        let out = b
            .run(&v2, &Request::new(action, crate::starting_options(&b.t.sys)))
            .unwrap();
        assert!(!out.leftovers.is_empty(), "the old exe stays for now");
        let notes = selfremove::finalize(&b.t.sys, None, None, 0, &out.leftovers, &dir, action);
        assert_eq!(run_once(&b), None, "{action:?}");
        assert!(notes.is_empty(), "nothing the user has to know: {notes:?}");
        assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));
        // the next run takes what was left
        b.t.fs.clear_faults();
        b.run(&v2, &Request::new(Action::Repair, Options::default()))
            .unwrap();
        assert!(!b.files().iter().any(|f| f.contains(".old")), "{:?}", b.files());
    }
}

/// An uninstall left the folder for the next sign-in; installed again before that, BoltTorrent
/// must not be deleted by it.
#[test]
fn installing_again_cancels_the_deletion_an_uninstall_left() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let dir = b.dir();
    b.t.fs.fail(Op::Remove, SETUP_EXE, 5);
    let out = b.uninstall(false).unwrap();
    selfremove::finalize(&b.t.sys, None, None, 0, &out.leftovers, &dir, Action::Uninstall);
    assert!(run_once(&b).is_some());
    b.t.fs.clear_faults();

    // an install that fails puts the entry back with the rest
    b.t.shell
        .fail_shortcuts
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(b.install(&b.v2.clone(), Options::default()).is_err());
    assert!(run_once(&b).is_some());
    b.t.shell
        .fail_shortcuts
        .store(false, std::sync::atomic::Ordering::Relaxed);

    b.install(&b.v2.clone(), Options::default()).unwrap();
    assert_eq!(run_once(&b), None);
    assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));
}

/// A setup started by hand while BoltTorrent installs its update: one of them at a time.
#[test]
fn a_second_setup_waits_its_turn() {
    let mut b = Bench::new();
    let turn = crate::sys::take_turn(&b.dir(), std::time::Duration::ZERO).unwrap();
    let r = b.install(&b.v1.clone(), Options::default());
    assert!(matches!(r, Err(SetupError::Busy)), "{r:?}");
    assert!(!b.dir().exists());
    let held = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(turn);
    });
    let mut req = Request::new(Action::Install, Options::default());
    req.turn_wait = plan::TURN_WAIT_QUIET;
    let v1 = b.v1.clone();
    b.run(&v1, &req).unwrap();
    held.join().unwrap();
}

/// An antivirus opens a new exe for a moment, and its folder cannot be renamed meanwhile.
#[test]
fn a_scanner_with_a_new_file_open_does_not_stop_an_install() {
    let mut b = Bench::new();
    b.t.fs.fail_times(Op::Rename, ".bolttorrent-setup-", 5, 3);
    b.install(&b.v1.clone(), Options::default()).unwrap();
    assert_eq!(b.read(APP_EXE), format!("app {V1}").repeat(1000));

    // an update: the same with single files
    b.t.fs.fail_times(Op::Rename, "bolttorrent.exe", 32, 3);
    b.install(&b.v2.clone(), Options::default()).unwrap();
    assert_eq!(b.read(APP_EXE), format!("app {V2}").repeat(1000));

    // one that never lets go: not «no access, pick another folder»
    let mut b = Bench::new();
    b.t.fs.fail(Op::Rename, ".bolttorrent-setup-", 5);
    let r = b.install(&b.v1.clone(), Options::default());
    assert!(matches!(r, Err(SetupError::Locked { .. })), "{r:?}");
    assert!(!b.dir().exists());
}

#[test]
fn a_folder_with_files_of_others_is_refused() {
    let mut b = Bench::new();
    let dir = b.t.dir.path().join("BoltTorrent");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("LICENSE"), b"theirs").unwrap();
    std::fs::write(dir.join("Cargo.toml"), b"theirs").unwrap();
    let mut req = Request::new(Action::Install, Options::default());
    req.dir = Some(dir.clone());
    let v1 = b.v1.clone();
    let r = b.run(&v1, &req);
    assert!(matches!(r, Err(SetupError::Foreign { .. })), "{r:?}");
    assert_eq!(std::fs::read(dir.join("LICENSE")).unwrap(), b"theirs");

    // files the setup has no use for are no reason: an uninstall leaves them behind as well
    std::fs::remove_file(dir.join("LICENSE")).unwrap();
    b.run(&v1, &req).unwrap();
    assert_eq!(std::fs::read(dir.join("Cargo.toml")).unwrap(), b"theirs");
}

#[test]
fn the_size_in_settings_leaves_the_replaced_files_out() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let key = b.t.sys.root.at(UNINSTALL_KEY);
    let first = b.reg().get_dword(&key, "EstimatedSize").unwrap();
    b.install(&b.v2.clone(), Options::default()).unwrap();
    assert_eq!(b.reg().get_dword(&key, "EstimatedSize").unwrap(), first);
}

/// `data_dir` in config.toml: the list is elsewhere, and that folder is never thrown away.
#[test]
fn a_data_folder_from_config_toml_is_named_and_left_alone() {
    let mut b = Bench::new();
    b.install(&b.v1.clone(), Options::default()).unwrap();
    let data = b.t.sys.paths.data.clone();
    let list = b.t.dir.path().join("My list");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&list).unwrap();
    std::fs::write(list.join("seeds.json"), b"{}").unwrap();
    assert_eq!(state::data_elsewhere(&b.t.sys), None);
    std::fs::write(data.join("config.toml"), format!("data_dir = '{}'\n", list.display())).unwrap();
    assert_eq!(state::data_elsewhere(&b.t.sys), Some(list.clone()));
    let out = b.uninstall(true).unwrap();
    assert!(!data.exists());
    assert!(list.join("seeds.json").exists());
    assert!(out.notes.iter().any(|n| n.contains("My list")), "{:?}", out.notes);
}

#[test]
fn stale_temp_folders_are_swept() {
    let b = Bench::new();
    let old = b.t.sys.paths.temp.join("BoltTorrent-setup-1-dead");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join(SETUP_EXE), b"x").unwrap();
    let other = b.t.sys.paths.temp.join("someone-else");
    std::fs::create_dir_all(&other).unwrap();
    selfremove::sweep_stale(&b.t.sys);
    assert!(!old.exists());
    assert!(other.exists());
}

// ---- the sandbox ----------------------------------------------------------------------------------

#[test]
fn the_sandbox_remembers_between_runs() {
    let setups = tempfile::tempdir().unwrap();
    let v1 = make_setup(setups.path(), V1, Some(1));
    let root = tempfile::tempdir().unwrap();
    {
        let mut sys = crate::sys::System::sandbox(root.path()).unwrap();
        sys.paths.setup_exe = v1.clone();
        let p = Payload::open(&v1).unwrap().unwrap();
        perform(
            &sys,
            Some(&p),
            &Request::new(Action::Install, Options::default()),
            &mut |_| {},
        )
        .unwrap();
    }
    let sys = crate::sys::System::sandbox(root.path()).unwrap();
    let inst = state::detect(&sys).expect("installed in the sandbox");
    assert!(inst.dir.starts_with(std::path::absolute(root.path()).unwrap()));
    assert!(root.path().join("registry.json").exists());
    let req = Request::new(Action::Uninstall, Options::default());
    perform(&sys, None, &req, &mut |_| {}).unwrap();
    assert!(state::detect(&sys).is_none());
}
