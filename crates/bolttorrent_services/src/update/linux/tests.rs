//! The last steps on Linux, on made-up AppImages.

use std::cell::Cell;

use sha2::{Digest as _, Sha256};

use super::*;

fn pack(text: &str) -> Pack {
    Pack {
        file: "bolttorrent-linux-x86_64.AppImage".into(),
        size: text.len() as u64,
        sha256: hex::encode(Sha256::digest(text.as_bytes())),
    }
}

/// A program. A shell writes it: a file this process has just written may still be open in a child that another
/// test is starting, and Linux starts no program that somebody can still write to.
fn program(file: &Path, text: &str) {
    let done = Command::new("sh")
        .args(["-c", "printf %s \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh", text])
        .arg(file)
        .status()
        .unwrap();
    assert!(done.success());
}

const OLD: &str = "the old one";
const NEW: &str = "a newer one";

struct Lab {
    dir: tempfile::TempDir,
    file: PathBuf,
    ready: PathBuf,
}

/// The old AppImage in its place and the new one, checked, beside it.
fn lab() -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Bolt Torrent.AppImage");
    let ready = ready_path(&file);
    assert_eq!(ready, dir.path().join(".Bolt Torrent.AppImage.update"));
    program(&file, OLD);
    std::fs::write(&ready, NEW).unwrap();
    make_ready(&ready, &file).unwrap();
    Lab { dir, file, ready }
}

impl Lab {
    fn job(&self) -> Job {
        Job {
            wait: 0,
            file: self.file.clone(),
            was: Stamp::of(&self.file).unwrap(),
            ready: self.ready.clone(),
            pack: pack(NEW),
            open: Some(vec!["--shown".into()]),
            result: self.dir.path().join("result"),
        }
    }

    fn result(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.path().join("result")).ok()
    }

    /// What stands in its place, and what waits beside it.
    fn there(&self) -> (String, String) {
        let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_else(|_| "nothing".into());
        (read(&self.file), read(&self.ready))
    }
}

/// A computer where time costs nothing and what is opened does as told.
#[derive(Default)]
struct Pretend {
    /// How long the old BoltTorrent still runs.
    leaves: Cell<Duration>,
    /// What does not say its `--help`.
    broken: Vec<&'static str>,
    /// What starts and stays; the others end at once.
    starts: Vec<&'static str>,
    opened: Vec<(String, Vec<String>)>,
    up: bool,
    result: PathBuf,
}

impl World for Pretend {
    fn alive(&self, _: i32) -> bool {
        !self.leaves.get().is_zero()
    }
    fn tries(&self, image: &Path) -> bool {
        !self.broken.contains(&std::fs::read_to_string(image).unwrap().as_str())
    }
    fn open(&mut self, image: &Path, args: &[String]) -> io::Result<()> {
        let is = std::fs::read_to_string(image)?;
        self.up = self.starts.contains(&is.as_str());
        if self.up {
            // What the new one does first (`Updates::settle`).
            let _ = std::fs::remove_file(&self.result);
        }
        self.opened.push((is, args.to_vec()));
        Ok(())
    }
    fn runs(&mut self) -> bool {
        self.up
    }
    fn rest(&self, d: Duration) {
        self.leaves.set(self.leaves.get().saturating_sub(d));
    }
}

fn both() -> (String, String) {
    (OLD.to_owned(), NEW.to_owned())
}

fn exchanged() -> (String, String) {
    (NEW.to_owned(), OLD.to_owned())
}

#[test]
fn a_new_version_changes_places_with_the_old_one_and_starts() {
    let lab = lab();
    let mut world = Pretend {
        leaves: Cell::new(Duration::from_secs(9)),
        starts: vec![OLD, NEW],
        result: lab.dir.path().join("result"),
        ..Pretend::default()
    };
    assert_eq!(finish(&lab.job(), &mut world, &|_| {}), code::OK);
    // The old one is there until the new one has started and clears up.
    assert_eq!(lab.there(), exchanged());
    assert_eq!(world.opened, [(NEW.to_owned(), vec!["--shown".to_owned()])]);
    assert_eq!(lab.file.metadata().unwrap().mode() & 0o777, 0o755, "it can be started");
    clear(&lab.file);
    assert_eq!(lab.there(), (NEW.to_owned(), "nothing".to_owned()));
}

#[test]
fn an_update_on_the_way_out_starts_nothing() {
    let lab = lab();
    let mut world = Pretend::default();
    let job = Job { open: None, ..lab.job() };
    assert_eq!(finish(&job, &mut world, &|_| {}), code::OK);
    assert_eq!((lab.there(), lab.result().as_deref()), (exchanged(), Some("0")));
    assert!(world.opened.is_empty());
}

#[test]
fn a_version_that_does_not_start_gives_way_to_the_old_one() {
    // It cannot even say its help (a library is missing): it never takes the place.
    for open in [None, Some(vec![])] {
        let lab = lab();
        let mut world = Pretend { broken: vec![NEW], starts: vec![OLD], ..Pretend::default() };
        let job = Job { open: open.clone(), ..lab.job() };
        assert_eq!(finish(&job, &mut world, &|_| {}), code::NO_START);
        assert_eq!((lab.there(), lab.result().as_deref()), (both(), Some("11")));
        let opened: Vec<&str> = world.opened.iter().map(|o| o.0.as_str()).collect();
        assert_eq!(opened, if open.is_some() { vec![OLD] } else { vec![] });
    }
    // It ends before it has read its list.
    let lab = lab();
    let mut world = Pretend { starts: vec![OLD], ..Pretend::default() };
    assert_eq!(finish(&lab.job(), &mut world, &|_| {}), code::NO_START);
    assert_eq!((lab.there(), lab.result().as_deref()), (both(), Some("11")));
    let opened: Vec<&str> = world.opened.iter().map(|o| o.0.as_str()).collect();
    assert_eq!(opened, [NEW, OLD]);
}

#[test]
fn nothing_is_changed_while_it_runs_or_where_it_is_no_more() {
    let world = || Pretend { starts: vec![OLD], ..Pretend::default() };
    // It does not quit.
    let lab = lab();
    let mut w = Pretend { leaves: Cell::new(Duration::from_secs(3600)), ..world() };
    assert_eq!(finish(&lab.job(), &mut w, &|_| {}), code::RUNNING);
    assert_eq!((lab.there(), lab.result().as_deref()), (both(), Some("3")));
    assert!(w.opened.is_empty(), "it is open");

    // The new one has changed since it was checked.
    let job = lab.job();
    std::fs::write(&lab.ready, "a newer 0ne").unwrap();
    let mut w = world();
    assert_eq!(finish(&job, &mut w, &|_| {}), code::GONE);
    assert_eq!(lab.there().0, OLD);
    assert_eq!(w.opened.len(), 1, "it is started again all the same");

    // Somebody has put another one there meanwhile.
    let lab = self::lab();
    let job = Job { open: None, ..lab.job() };
    std::fs::remove_file(&lab.file).unwrap();
    program(&lab.file, "by hand");
    assert_eq!(finish(&job, &mut world(), &|_| {}), code::GONE);
    assert_eq!(lab.there(), ("by hand".to_owned(), NEW.to_owned()));

    // Its folder cannot be written any more.
    let lab = self::lab();
    let job = Job { open: None, result: std::env::temp_dir().join("bolttorrent-no-result"), ..lab.job() };
    let mode = |m: u32| std::fs::set_permissions(lab.dir.path(), std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    // An administrator may write everywhere.
    let done = (!writable(lab.dir.path())).then(|| finish(&job, &mut world(), &|_| {}));
    mode(0o755);
    let _ = std::fs::remove_file(&job.result);
    assert!(matches!(done, None | Some(code::REFUSED)), "{done:?}");
    assert!(done.is_none() || lab.there() == both());
}

/// The result cannot be written, as on a full disk: then nothing would tell that the new version did not start.
#[test]
fn nothing_is_changed_where_the_result_cannot_be_written() {
    for open in [Some(vec![]), None] {
        let lab = lab();
        std::fs::write(lab.dir.path().join("full"), "").unwrap();
        let job = Job { open: open.clone(), result: lab.dir.path().join("full/result"), ..lab.job() };
        let mut world = Pretend { starts: vec![OLD], ..Pretend::default() };
        assert_eq!(finish(&job, &mut world, &|_| {}), code::DISK);
        assert_eq!(lab.there(), both());
        let opened: Vec<&str> = world.opened.iter().map(|o| o.0.as_str()).collect();
        assert_eq!(opened, if open.is_some() { vec![OLD] } else { vec![] });
    }
}

#[test]
fn two_files_change_places_in_one_step_or_in_three() {
    for (way, name) in [(exchange as fn(&Path, &Path) -> _, "one"), (in_steps, "three")] {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        way(&a, &b).unwrap();
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        assert_eq!((read(&a), read(&b)), ("b".into(), "a".into()), "{name}");
        // With nothing to exchange, what is there stays.
        assert_eq!(way(&dir.path().join("none"), &b).unwrap_err().0, code::DISK, "{name}");
        assert_eq!(read(&b), "a", "{name}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "{name}");
    }
}

#[test]
fn a_copy_knows_where_it_stands() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().canonicalize().unwrap();
    let file = |p: &str, text: &str| {
        let p = dir.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    };
    let inside = file(".mount_BoltTorX/usr/bin/bolttorrent", "");
    let mount = Some(dir.join(".mount_BoltTorX"));
    let image = file("Apps/BoltTorrent.AppImage", "");
    let at = |exe: &Path, image: &Path, mount: &Option<PathBuf>| place_with(exe, Some(image.to_owned()), mount.clone());
    assert_eq!(at(&inside, &image, &mount), Place::AppImage { file: image.clone() });
    // Started from a terminal that is an AppImage itself: its words are not ours.
    let deb = file("usr/bin/bolttorrent", "");
    file("usr/lib/bolttorrent/package", "deb\n");
    assert_eq!(at(&deb, &image, &mount), Place::Package(Package::Deb));
    assert_eq!(at(&deb, &image, &Some("/".into())), Place::Package(Package::Deb));
    assert_eq!(place_with(&deb, None, None).shown(), super::super::UpdatePlace::Package(Package::Deb));
    // Moved or deleted since it was started.
    assert_eq!(at(&inside, &dir.join("gone.AppImage"), &mount), Place::Package(Package::Other));
    for (said, is) in [("rpm", Package::Rpm), ("tar\n", Package::Archive), ("flatpak", Package::Other)] {
        file("usr/lib/bolttorrent/package", said);
        assert_eq!(package(&deb), is);
    }
    assert_eq!(package(&dir.join("target/debug/bolttorrent")), Package::Other, "a build");

    let mode = |m: u32| std::fs::set_permissions(dir.join("Apps"), std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    let (place, may) = (at(&inside, &image, &mount), writable(&dir.join("Apps")));
    mode(0o755);
    assert!(may || place == Place::NoRight, "an administrator's folder");
    assert!(glibc() >= (2, 28), "{:?}", glibc());
}

/// Real programs: the new one is tried, started in a session of its own and without the words of the old one.
#[test]
fn the_new_one_starts_as_if_by_a_click() {
    let lab = lab();
    let said = lab.dir.path().join("said");
    let new = format!(
        "#!/bin/sh\n[ \"$1\" = --help ] && exit 0\nrm '{}'\necho \"$1|$APPIMAGE|$APPDIR|$PWD\" > '{}.part'\nmv '{1}.part' '{1}'\n",
        lab.dir.path().join("result").display(),
        said.display(),
    );
    program(&lab.ready, &new);
    let job = Job { pack: pack(&new), ..lab.job() };
    assert_eq!(finish(&job, &mut Live::default(), &|_| {}), code::OK);
    let until = Instant::now() + Duration::from_secs(20);
    while !said.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read_to_string(&said).unwrap(), "--shown|||/\n");

    // One that ends at its first word is not taken.
    let lab = self::lab();
    let bad = "#!/bin/sh\nexit 1\n";
    program(&lab.ready, bad);
    let job = Job { pack: pack(bad), open: None, ..lab.job() };
    assert_eq!(finish(&job, &mut Live::default(), &|_| {}), code::NO_START);
    assert_eq!(lab.there(), (OLD.to_owned(), bad.to_owned()));
}

/// Whoever started BoltTorrent may never ask how it ended: it is gone all the same.
#[test]
fn a_program_that_ended_is_gone() {
    let mut child = Command::new("sleep").arg("60").spawn().unwrap();
    let pid = child.id() as i32;
    let world = Live::default();
    assert!(world.alive(pid) && world.alive(std::process::id() as i32));
    child.kill().unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while world.alive(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!world.alive(pid), "nobody has waited for it");
    child.wait().unwrap();
    assert!(!world.alive(pid) && !world.alive(0) && !world.alive(-1));
}

#[test]
fn the_helper_leaves_a_usual_start_alone() {
    let args = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
    assert_eq!(helper(args(&["bolttorrent"])), None);
    assert_eq!(helper(args(&["bolttorrent", "--minimized"])), None);
    assert_eq!(helper(args(&["bolttorrent", HELPER, "/nowhere/job.json"])), Some(2));
}
