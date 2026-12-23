//! Linux: an AppImage replaces itself. It is one file, and `$APPIMAGE` says where it lies. The new one is
//! downloaded beside it under a hidden name, so on the same disk; once BoltTorrent has quit, a helper tries
//! the new one, exchanges the two files in one step of the file system, starts it and waits until it
//! answers. One that does not start is exchanged back. At every moment there is a whole program in its place.
//!
//! The helper is the same program, started with [`HELPER`] and a file that says what to do ([`Job`]), out of the
//! AppImage that is being replaced: what is mounted stays readable whatever its file is called then.
//!
//! A copy from a package (.deb, .rpm, the archive with its install.sh) belongs to who installed it: it hears of
//! new versions, and the window says how to get them.

use std::{
    ffi::{CString, OsStr, OsString},
    io,
    os::unix::{ffi::OsStrExt as _, fs::MetadataExt as _, fs::PermissionsExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use super::{Package, UpdateFault, manifest::Pack, place::Place};

/// The argument that makes the program its own helper.
pub const HELPER: &str = "--finish-update";

/// What the helper writes into `updates\result`; the same numbers as the Windows installer's.
pub mod code {
    pub const OK: i32 = 0;
    /// BoltTorrent did not quit in time.
    pub const RUNNING: i32 = 3;
    pub const DISK: i32 = 6;
    /// The AppImage is not the one that was there, or the new one has changed.
    pub const GONE: i32 = 7;
    /// The new version did not start: the old one is back.
    pub const NO_START: i32 = 11;
    /// The system did not let it.
    pub const REFUSED: i32 = 20;
}

/// As long as the Windows installer waits.
const LEAVE: Duration = Duration::from_secs(240);
/// By then the new version has read what became of the update.
const ANSWER: Duration = Duration::from_secs(90);
/// The new version has said its `--help` by then.
const TRY: Duration = Duration::from_secs(60);

/// What the AppImage's own start tells the program inside. A new one has to find its own.
const OF_THE_IMAGE: [&str; 5] = ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "TARGET_APPIMAGE"];
/// The AppImage unpacks itself instead of being mounted (a computer without FUSE).
const UNPACK: &str = "APPIMAGE_EXTRACT_AND_RUN";

// ---- the computer ----------------------------------------------------------------------------------

/// The version of glibc: what decides whether a program made for Linux starts.
pub fn glibc() -> (u32, u32) {
    // SAFETY: a text of the C library that ends with a zero and is never freed.
    let text = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) };
    text.to_str().ok().and_then(super::manifest::system_version).unwrap_or((0, 0))
}

fn c_path(p: &Path) -> CString {
    CString::new(p.as_os_str().as_bytes()).unwrap_or_default()
}

fn writable(p: &Path) -> bool {
    // SAFETY: a path that ends with a zero.
    unsafe { libc::access(c_path(p).as_ptr(), libc::W_OK) == 0 }
}

// ---- where this copy stands --------------------------------------------------------------------------

pub fn place(exe: &Path) -> Place {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    place_with(exe, var("APPIMAGE"), var("APPDIR"))
}

/// `image` and `dir`: the AppImage and where it is mounted, as its start has told.
fn place_with(exe: &Path, image: Option<PathBuf>, dir: Option<PathBuf>) -> Place {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_owned());
    // Whatever another program's AppImage starts (a terminal, a file manager) inherits its words: they are
    // ours only when this program lies inside.
    let ours = dir.is_some_and(|d| d.parent().is_some() && real(exe).starts_with(real(&d)));
    let Some(file) = image.filter(|f| ours && f.is_file()) else {
        return Place::Package(package(exe));
    };
    // Changing places is a matter of the folder; an administrator's or a read-only one is not ours.
    if file.parent().is_some_and(writable) { Place::AppImage { file } } else { Place::NoRight }
}

/// What the package says of itself, in a file every package of ours carries.
fn package(exe: &Path) -> Package {
    let root = exe.parent().and_then(Path::parent);
    let said = root.and_then(|r| std::fs::read_to_string(r.join("lib/bolttorrent/package")).ok());
    match said.as_deref().map(str::trim) {
        Some("deb") => Package::Deb,
        Some("rpm") => Package::Rpm,
        Some("tar") => Package::Archive,
        _ => Package::Other,
    }
}

// ---- the new one, ready beside the old --------------------------------------------------------------------

/// Where the new AppImage waits, and after the exchange the old one.
pub fn ready_path(file: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(file.file_name().unwrap_or(OsStr::new("bolttorrent")));
    name.push(".update");
    file.with_file_name(name)
}

pub fn clear(file: &Path) {
    let ready = ready_path(file);
    for p in [ready.with_added_extension("part"), ready.with_added_extension("aside"), ready] {
        let _ = std::fs::remove_file(p);
    }
}

/// A download has no right to be started.
pub fn make_ready(ready: &Path, file: &Path) -> Result<(), UpdateFault> {
    let mode = file.metadata().map_or(0o755, |m| m.mode());
    std::fs::set_permissions(ready, std::fs::Permissions::from_mode(mode & 0o777 | 0o500))
        .map_err(|e| super::disk_fault(&e))
}

// ---- the helper -----------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// The BoltTorrent that has to quit first.
    pub wait: i32,
    /// The AppImage, and what was there when the job was written.
    pub file: PathBuf,
    pub was: Stamp,
    /// The new one, and what was signed.
    pub ready: PathBuf,
    pub pack: Pack,
    /// How the new version is started; None leaves it closed.
    pub open: Option<Vec<String>>,
    /// `updates\result`: the new version reads it and takes it away.
    pub result: PathBuf,
}

/// Which file it is, without reading its hundred megabytes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    inode: u64,
    changed: (i64, i64),
}

impl Stamp {
    pub fn of(file: &Path) -> io::Result<Self> {
        let m = file.metadata()?;
        Ok(Stamp { size: m.len(), inode: m.ino(), changed: (m.mtime(), m.mtime_nsec()) })
    }
}

/// A start of an AppImage from inside another, as if a click had started it.
fn from_outside(image: &Path) -> Command {
    let mut cmd = Command::new(image);
    // This one was unpacked, not mounted: the next will not be mounted either.
    let unpacked = std::env::var_os("APPDIR")
        .is_some_and(|d| Path::new(&d).file_name().is_some_and(|n| n.as_bytes().starts_with(b"appimage_extracted")));
    if unpacked {
        cmd.env(UNPACK, "1");
    }
    for name in OF_THE_IMAGE {
        cmd.env_remove(name);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.current_dir("/");
    cmd
}

/// It is in a session of its own and outlives this process.
fn on_its_own(mut cmd: Command) -> io::Result<Child> {
    // SAFETY: setsid is allowed between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn()
}

/// Starts the helper with `job`.
pub fn start(file: &Path, job: &Job) -> io::Result<()> {
    super::write_json(file, job)?;
    let mut cmd = from_outside(&job.file);
    cmd.arg(HELPER).arg(file);
    on_its_own(cmd).map(|_| ())
}

/// The program as its own helper: called before anything else. None: it was started as usual.
pub fn helper(args: impl IntoIterator<Item = OsString>) -> Option<i32> {
    let mut args = args.into_iter().skip(1);
    if args.next()? != HELPER {
        return None;
    }
    let file = PathBuf::from(args.next()?);
    let log = file.with_file_name("helper.log");
    let _ = std::fs::remove_file(&log);
    let job: Job = match std::fs::read(&file).map_err(anyhow::Error::from).and_then(|b| Ok(serde_json::from_slice(&b)?)) {
        Ok(j) => j,
        Err(e) => {
            note(&log, &format!("{}: {e:#}", file.display()));
            return Some(2);
        }
    };
    let _ = std::fs::remove_file(&file);
    Some(finish(&job, &mut Live::default(), &|line| note(&log, line)))
}

fn note(log: &Path, line: &str) {
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(f, "{} {line}", chrono::Local::now().format("%F %T%.3f"));
    }
}

/// What the helper does to the running computer; the tests have one of their own.
trait World {
    fn alive(&self, pid: i32) -> bool;
    /// The new version starts here at all: everything it needs is there.
    fn tries(&self, image: &Path) -> bool;
    fn open(&mut self, image: &Path, args: &[String]) -> io::Result<()>;
    /// What `open` started is still there.
    fn runs(&mut self) -> bool;
    fn rest(&self, d: Duration);
}

#[derive(Default)]
struct Live {
    opened: Option<Child>,
}

impl World for Live {
    fn alive(&self, pid: i32) -> bool {
        // One that has ended and was not asked for its exit code yet (whoever started it does not care) still has
        // its number: its state is Z then, the word after its name in brackets.
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|s| !s.rsplit(')').next().is_some_and(|rest| rest.trim_start().starts_with(['Z', 'X'])))
    }

    fn tries(&self, image: &Path) -> bool {
        let mut cmd = from_outside(image);
        cmd.arg("--help");
        let Ok(mut child) = cmd.spawn() else {
            return false;
        };
        let began = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(end)) => return end.success(),
                Ok(None) if began.elapsed() < TRY => self.rest(Duration::from_millis(50)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    }

    fn open(&mut self, image: &Path, args: &[String]) -> io::Result<()> {
        let mut cmd = from_outside(image);
        cmd.args(args);
        self.opened = Some(on_its_own(cmd)?);
        Ok(())
    }

    fn runs(&mut self) -> bool {
        self.opened.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    fn rest(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// The two files change places in one step. An error is one of [`code`].
fn exchange(a: &Path, b: &Path) -> Result<(), (i32, String)> {
    let (from, to) = (c_path(a), c_path(b));
    // SAFETY: two paths that end with a zero. Through `syscall`: glibc has a name for it only since 2.28.
    let done = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    if done == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP)) {
        return in_steps(a, b);
    }
    Err(fault(&e))
}

fn fault(e: &io::Error) -> (i32, String) {
    let refused = matches!(e.raw_os_error(), Some(libc::EPERM | libc::EACCES | libc::EROFS));
    (if refused { code::REFUSED } else { code::DISK }, e.to_string())
}

/// For a disk that cannot do it at once: `b` gets a second name, `a` takes its place in one step. Where a file
/// has only one name (FAT) `b` steps aside for a moment, and comes back if `a` does not get there.
fn in_steps(a: &Path, b: &Path) -> Result<(), (i32, String)> {
    let aside = a.with_added_extension("aside");
    let _ = std::fs::remove_file(&aside);
    let step = |from: &Path, to: &Path| std::fs::rename(from, to).map_err(|e| fault(&e));
    if std::fs::hard_link(b, &aside).is_ok() {
        if let Err(e) = step(a, b) {
            let _ = std::fs::remove_file(&aside);
            return Err(e);
        }
    } else {
        step(b, &aside)?;
        if let Err(e) = step(a, b) {
            step(&aside, b)?;
            return Err(e);
        }
    }
    step(&aside, a)
}

fn finish(job: &Job, world: &mut dyn World, log: &dyn Fn(&str)) -> i32 {
    let write = |code: i32| super::write_whole(&job.result, code.to_string().as_bytes());
    let tell = |code: i32| {
        if let Err(e) = write(code) {
            log(&format!("could not write the result: {e}"));
            // An older word must not stand for this one.
            let _ = std::fs::remove_file(&job.result);
        }
        code
    };
    let began = Instant::now();
    let mut waited = Duration::ZERO;
    while world.alive(job.wait) {
        if waited >= LEAVE {
            log("BoltTorrent did not quit; nothing was changed");
            return tell(code::RUNNING);
        }
        world.rest(Duration::from_millis(50));
        waited += Duration::from_millis(50);
    }
    log(&format!("BoltTorrent has quit after {} ms", began.elapsed().as_millis()));

    let same = Stamp::of(&job.file).is_ok_and(|now| now == job.was);
    let mut done = if !same || !super::is_whole(&job.ready, &job.pack) {
        log("the AppImage is not the one that was there, or the new one has changed");
        code::GONE
    } else if !world.tries(&job.ready) {
        // Before anything is changed: it is quicker than going back, and when BoltTorrent stays closed
        // nobody would notice until the next start.
        log("the new version does not start on this computer; nothing was changed");
        code::NO_START
    } else if let Err(e) = write(code::OK) {
        // Also before anything is changed: by taking this file the new version shows that it has started. Where it cannot
        // be written (a full disk) one that does not start would look the same, and nothing would lead back.
        log(&format!("could not write the result: {e}; nothing was changed"));
        code::DISK
    } else {
        match exchange(&job.ready, &job.file) {
            Ok(()) => {
                log("the new version stands in its place");
                code::OK
            }
            Err((code, why)) => {
                log(&format!("not exchanged: {why}"));
                code
            }
        }
    };
    if done != code::OK {
        tell(done);
    }
    let Some(args) = &job.open else {
        log(&format!("done, {done}"));
        return done;
    };
    let start = |world: &mut dyn World| {
        let opened = world.open(&job.file, args);
        if let Err(e) = &opened {
            log(&format!("not opened: {e}"));
        }
        opened.is_ok()
    };
    let opened = start(world);
    if done == code::OK && !(opened && answered(job, world)) {
        log("the new version does not start: the old one comes back");
        match exchange(&job.ready, &job.file) {
            Ok(()) => done = tell(code::NO_START),
            Err((_, why)) => log(&format!("not exchanged back: {why}")),
        }
        start(world);
    }
    log(&format!("done, {done}"));
    done
}

/// The new version took the result: it runs and has read its list. One that is slow, but runs, is
/// left alone.
fn answered(job: &Job, world: &mut dyn World) -> bool {
    let step = Duration::from_millis(250);
    let mut waited = Duration::ZERO;
    loop {
        // It may take the result and end at once, as a check does: the file is looked at after the program.
        let runs = world.runs();
        if !job.result.exists() {
            return true;
        }
        if !runs || waited >= ANSWER {
            return runs;
        }
        world.rest(step);
        waited += step;
    }
}

#[cfg(test)]
mod tests;
