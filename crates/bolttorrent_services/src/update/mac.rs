//! A Mac replaces its own app. The new `BoltTorrent.app` is unpacked beside the old one's place, on the
//! same volume, and looked at while BoltTorrent still runs; once it has quit, a helper exchanges the
//! two folders in one step of the file system, opens the new one and waits until it answers. One that
//! does not start is exchanged back. At every moment there is a whole app in its place.
//!
//! The helper is the same program, started with [`HELPER`] and a file that says what to do ([`Job`]). It
//! is in a session of its own: macOS ends what an app leaves behind in its own.
//!
//! Tried on macOS 27.3 with an app signed ad hoc, in /Applications too: nothing asks and nothing is
//! asked. App Management guards the apps of a team (a Developer ID); for the others syspolicyd
//! says «Unregistering bundle for protection after scan … (team: (null))». With a Developer ID later on,
//! the helper has the team of the app it replaces, which is allowed as well.

use std::{
    ffi::{CString, OsString, c_void},
    io,
    os::unix::{ffi::OsStrExt as _, fs::MetadataExt as _, process::CommandExt as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context as _, bail, ensure};
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSString, NSURL};
use serde::{Deserialize, Serialize};

use super::{UpdateFault, manifest::System, place::Place};

/// The argument that makes the program its own helper.
pub const HELPER: &str = "--finish-update";

/// What the helper writes into `updates\result`; the same numbers as the Windows installer's.
pub mod code {
    pub const OK: i32 = 0;
    /// BoltTorrent did not quit in time.
    pub const RUNNING: i32 = 3;
    pub const DISK: i32 = 6;
    /// The app is not where it was, or another one is.
    pub const GONE: i32 = 7;
    /// The new version did not start: the old one is back.
    pub const NO_START: i32 = 11;
    /// macOS did not let it.
    pub const REFUSED: i32 = 20;
}

/// As long as the Windows installer waits.
const LEAVE: Duration = Duration::from_secs(240);
/// By then the new version has read what became of the update.
const ANSWER: Duration = Duration::from_secs(90);
/// A process that has not come up by then does not come up.
const APPEAR: Duration = Duration::from_secs(12);

// ---- the computer ----------------------------------------------------------------------------------

fn sysctl(name: &str) -> Option<Vec<u8>> {
    let name = CString::new(name).ok()?;
    let mut size = 0;
    // SAFETY: the first call asks for the size, the second fills a buffer of that size.
    unsafe {
        if libc::sysctlbyname(name.as_ptr(), std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) != 0 {
            return None;
        }
        let mut out = vec![0u8; size];
        let ok = libc::sysctlbyname(name.as_ptr(), out.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0);
        out.truncate(size);
        (ok == 0).then_some(out)
    }
}

/// The processor, also for a program that runs under Rosetta.
pub fn apple_silicon() -> bool {
    sysctl("hw.optional.arm64").is_some_and(|v| v.first() == Some(&1))
}

/// The version of macOS.
pub fn system() -> (u32, u32) {
    sysctl("kern.osproductversion")
        .and_then(|v| String::from_utf8(v).ok())
        .and_then(|s| super::manifest::system_version(s.trim_end_matches('\0')))
        .unwrap_or((13, 0))
}

/// The user logged in a moment ago: macOS is opening what opens at login. (Whether it opened this app is
/// said to it only later, when it has a window server.)
pub fn at_login() -> bool {
    let mut since = None;
    // SAFETY: the calls share one buffer of the C library; nothing else here uses it.
    unsafe {
        libc::setutxent();
        loop {
            let e = libc::getutxent();
            if e.is_null() {
                break;
            }
            let console = std::ffi::CStr::from_ptr((*e).ut_line.as_ptr()) == c"console";
            if (*e).ut_type == libc::USER_PROCESS && console {
                since = u64::try_from((*e).ut_tv.tv_sec).ok();
            }
        }
        libc::endutxent();
    }
    since.is_some_and(|t| super::unix_now().saturating_sub(t) < 180) && crate::mac::autostart()
}

fn c_path(p: &Path) -> CString {
    CString::new(p.as_os_str().as_bytes()).unwrap_or_default()
}

fn writable(p: &Path) -> bool {
    // SAFETY: a path that ends with a zero.
    unsafe { libc::access(c_path(p).as_ptr(), libc::W_OK) == 0 }
}

/// The volume `p` is on: where it is mounted, and whether it can only be read.
fn volume(p: &Path) -> Option<(PathBuf, bool)> {
    // SAFETY: statfs fills the struct when it answers 0; the name in it ends with a zero.
    unsafe {
        let mut s: libc::statfs = std::mem::zeroed();
        if libc::statfs(c_path(p).as_ptr(), &mut s) != 0 {
            return None;
        }
        let on = std::ffi::CStr::from_ptr(s.f_mntonname.as_ptr()).to_bytes().to_vec();
        Some((
            PathBuf::from(OsString::from(String::from_utf8_lossy(&on).into_owned())),
            s.f_flags & libc::MNT_RDONLY as u32 != 0,
        ))
    }
}

/// The disk image `p` is on, when it is one.
fn image_of(p: &Path) -> Option<PathBuf> {
    volume(p).filter(|(on, read_only)| *read_only && on.starts_with("/Volumes")).map(|(on, _)| on)
}

// ---- where this copy stands --------------------------------------------------------------------------

/// `…/BoltTorrent.app` of `…/BoltTorrent.app/Contents/MacOS/bolttorrent`.
fn app_of(exe: &Path) -> Option<&Path> {
    let app = exe.parent()?.parent()?.parent()?;
    (exe.parent()?.ends_with("Contents/MacOS") && app.extension()? == "app").then_some(app)
}

pub fn place(exe: &Path) -> Place {
    let home = std::env::home_dir().unwrap_or_default();
    place_with(exe, &home, original)
}

fn place_with(exe: &Path, home: &Path, original: impl Fn(&Path) -> Option<PathBuf>) -> Place {
    let Some(app) = app_of(exe) else {
        return Place::Loose;
    };
    // macOS runs a downloaded app that nobody has moved from a hidden read-only copy
    // («App Translocation»): the app itself lies elsewhere.
    let hidden = app.components().any(|c| c.as_os_str() == "AppTranslocation");
    let from = if hidden { original(app).unwrap_or_else(|| app.to_owned()) } else { app.to_owned() };
    let passing = ["Downloads", "Desktop"].iter().any(|d| from.starts_with(home.join(d)));
    if hidden || passing || volume(app).is_some_and(|(_, read_only)| read_only) {
        return Place::Passing {
            can_move: target_dir(home).is_some(),
            app: app.to_owned(),
            from,
        };
    }
    if app.parent().is_some_and(writable) && writable(app) {
        Place::Bundle { app: app.to_owned() }
    } else {
        Place::NoRight
    }
}

/// Where an app belongs: /Applications, or the user's own folder of that name where that is an
/// administrator's.
fn target_dir(home: &Path) -> Option<PathBuf> {
    let all = Path::new("/Applications");
    if writable(all) {
        return Some(all.to_owned());
    }
    let own = home.join("Applications");
    (writable(&own) || (!own.exists() && writable(home))).then_some(own)
}

/// Where the app lies that macOS runs a hidden copy of.
fn original(app: &Path) -> Option<PathBuf> {
    type Original = unsafe extern "C" fn(*const c_void, *mut *const c_void) -> *mut NSURL;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(app.to_str()?));
        // SAFETY: a function of Security.framework that Apple's own headers leave out, so it is looked
        // for by name; it takes a CFURL (an NSURL is one) and gives one that is ours to release.
        unsafe {
            let lib = libc::dlopen(
                c"/System/Library/Frameworks/Security.framework/Security".as_ptr(),
                libc::RTLD_LAZY,
            );
            if lib.is_null() {
                return None;
            }
            let f = libc::dlsym(lib, c"SecTranslocateCreateOriginalPathForURL".as_ptr());
            if f.is_null() {
                return None;
            }
            let f: Original = std::mem::transmute(f);
            let found = Retained::from_raw(f(Retained::as_ptr(&url).cast(), std::ptr::null_mut()))?;
            Some(PathBuf::from(found.path()?.to_string()))
        }
    })
}

// ---- an app and what must be true of it ----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bundle {
    pub app: PathBuf,
    pub id: String,
    /// `BoltTorrent`: what the app is called in its folder.
    pub name: String,
    pub version: String,
    pub exe: PathBuf,
}

/// Runs one of the system's tools; its own words when it fails.
fn tool(program: &str, args: &[&std::ffi::OsStr]) -> anyhow::Result<Vec<u8>> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .env("LC_ALL", "C")
        .output()
        .with_context(|| program.to_owned())?;
    if !out.status.success() {
        bail!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

impl Bundle {
    pub fn read(app: &Path) -> anyhow::Result<Self> {
        #[derive(Deserialize)]
        struct Info {
            #[serde(rename = "CFBundleIdentifier")]
            id: String,
            #[serde(rename = "CFBundleName")]
            name: String,
            #[serde(rename = "CFBundleShortVersionString")]
            version: String,
            #[serde(rename = "CFBundleExecutable")]
            exe: String,
        }
        let plist = app.join("Contents/Info.plist");
        let json = tool(
            "/usr/bin/plutil",
            &["-convert".as_ref(), "json".as_ref(), "-o".as_ref(), "-".as_ref(), plist.as_os_str()],
        )?;
        let info: Info = serde_json::from_slice(&json).context("Info.plist")?;
        Ok(Bundle {
            exe: app.join("Contents/MacOS").join(info.exe),
            app: app.to_owned(),
            id: info.id,
            name: info.name,
            version: info.version,
        })
    }

    /// The app that was asked for, whole and for this Mac.
    fn check(&self, id: &str, version: &str) -> anyhow::Result<()> {
        ensure!(self.id == id, "it is another app, {}", self.id);
        ensure!(self.version == version, "it is version {}, not {version}", self.version);
        ensure!(!self.name.is_empty() && !self.name.contains(['/', ':']), "it has no name");
        ensure!(runs_on(&self.exe, System::here())?, "it is for another processor");
        verify(&self.app)
    }
}

/// The signature covers every file of the app.
fn verify(app: &Path) -> anyhow::Result<()> {
    tool(
        "/usr/bin/codesign",
        &["--verify".as_ref(), "--deep".as_ref(), "--strict".as_ref(), app.as_os_str()],
    )
    .map(|_| ())
}

/// Whether a program has code for the processor (`Intel` runs on both, which no update counts on).
fn runs_on(exe: &Path, system: System) -> anyhow::Result<bool> {
    use std::io::Read as _;
    const ARM: u32 = 0x0100_000c;
    const INTEL: u32 = 0x0100_0007;
    let want = if system == System::MacArm { ARM } else { INTEL };
    let mut head = [0u8; 512];
    let n = std::fs::File::open(exe)?.take(512).read(&mut head)?;
    let word = |at: usize, big: bool| {
        let b: [u8; 4] = head[..n].get(at..at + 4)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
    };
    Ok(match word(0, true).context("an empty program")? {
        // One processor, 64 bit.
        0xcffa_edfe => word(4, false) == Some(want),
        // Several: a list of them, 20 bytes each.
        0xcafe_babe => {
            let count = word(4, true).unwrap_or(0).min(8) as usize;
            (0..count).any(|i| word(8 + i * 20, true) == Some(want))
        }
        _ => false,
    })
}

// ---- the new one, ready beside the old --------------------------------------------------------------------

/// Where the new app waits: in `updates`, unless the installed one is on another volume; then in a hidden
/// folder beside it. Without `.app` at its end macOS takes it for a folder and opens no link with it.
pub fn ready_path(updates: &Path, app: &Path) -> PathBuf {
    let dev = |p: &Path| p.metadata().ok().map(|m| m.dev());
    let near = updates.parent().and_then(dev);
    match app.parent() {
        Some(dir) if near.is_none() || dev(dir) != near => dir.join(".BoltTorrent-update").join("ready"),
        _ => updates.join("ready"),
    }
}

pub fn clear(ready: &Path) {
    for p in [ready.to_owned(), ready.with_extension("part")] {
        let _ = std::fs::remove_dir_all(p);
    }
    // Ours only when it is the hidden folder; one with something in it stays.
    if let Some(dir) = ready.parent().filter(|d| d.ends_with(".BoltTorrent-update")) {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Unpacks `pack` to `ready` and looks at what came out. It has fitted its signed checksum already.
pub fn make_ready(pack: &Path, ready: &Path, app: &Path, version: &str) -> Result<(), UpdateFault> {
    clear(ready);
    let part = ready.with_extension("part");
    let disk = |e: io::Error| super::disk_fault(&e);
    std::fs::create_dir_all(&part).map_err(disk)?;
    let made = (|| {
        tool("/usr/bin/tar", &["-xf".as_ref(), pack.as_os_str(), "-C".as_ref(), part.as_os_str()]).map_err(
            |e| match e.to_string() {
                s if s.contains("No space left") => UpdateFault::NoSpace,
                s => UpdateFault::Disk(s),
            },
        )?;
        let new = std::fs::read_dir(&part)
            .map_err(disk)?
            .flatten()
            .map(|f| f.path())
            .find(|p| p.extension().is_some_and(|e| e == "app"));
        let wrong = |e: anyhow::Error| UpdateFault::Untrusted(format!("the new app: {e:#}"));
        let new = new.ok_or_else(|| UpdateFault::Untrusted("there is no app in the archive".into()))?;
        let own = Bundle::read(app).map_err(|e| UpdateFault::Disk(format!("{e:#}")))?;
        let bundle = Bundle::read(&new).map_err(wrong)?;
        bundle.check(&own.id, version).map_err(wrong)?;
        // On the disk before it has its name: a power cut must not leave half of it under it.
        flush(&bundle.exe).map_err(disk)?;
        std::fs::rename(&new, ready).map_err(disk)
    })();
    let _ = std::fs::remove_dir_all(&part);
    made
}

/// What waits at `ready` is still the app it was.
pub fn is_ready(ready: &Path, app: &Path, version: &str) -> bool {
    ready.is_dir()
        && Bundle::read(app)
            .and_then(|own| Bundle::read(ready)?.check(&own.id, version))
            .inspect_err(|e| tracing::warn!("The new version that waits here is not usable: {e:#}"))
            .is_ok()
}

/// Everything written so far is on the disk itself, not in its cache.
fn flush(file: &Path) -> io::Result<()> {
    use std::os::fd::AsRawFd as _;
    let f = std::fs::File::open(file)?;
    // SAFETY: plain calls on a descriptor that is open.
    unsafe {
        libc::sync();
        if libc::fcntl(f.as_raw_fd(), libc::F_FULLFSYNC) == -1 && libc::fsync(f.as_raw_fd()) == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

// ---- the helper -----------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// The BoltTorrent that has to quit first.
    pub wait: i32,
    pub swap: Option<Swap>,
    pub open: Option<Open>,
    /// A disk image to put away at the end.
    pub eject: Option<PathBuf>,
    /// `updates\result`: the new version reads it and takes it away.
    pub result: PathBuf,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Swap {
    pub ready: PathBuf,
    pub app: PathBuf,
    pub id: String,
    pub from: String,
    pub to: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub app: PathBuf,
    pub args: Vec<String>,
    /// It was out of sight: the new one does not come to the front.
    pub hidden: bool,
    /// For checks: macOS starts an app with the variables of the user's session, not with ours.
    #[serde(default)]
    pub env: Vec<String>,
}

/// Starts the helper `exe` with `job`; it outlives this process.
pub fn start(exe: &Path, file: &Path, job: &Job) -> io::Result<()> {
    super::write_json(file, job)?;
    let mut cmd = Command::new(exe);
    cmd.arg(HELPER).arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.current_dir("/");
    // SAFETY: setsid is allowed between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn().map(|_| ())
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
    Some(finish(&job, &Live, &|line| note(&log, line)))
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
    /// A program of that path runs, whoever started it.
    fn runs(&self, exe: &Path) -> bool;
    fn open(&self, o: &Open) -> io::Result<()>;
    fn eject(&self, volume: &Path);
    fn rest(&self, d: Duration);
}

struct Live;

impl World for Live {
    fn alive(&self, pid: i32) -> bool {
        // SAFETY: signal 0 only asks.
        pid > 0 && unsafe { libc::kill(pid, 0) } == 0
    }

    fn runs(&self, exe: &Path) -> bool {
        let mut pids = vec![0i32; 16384];
        let mut path = vec![0u8; 4096];
        // SAFETY: both calls get the size of the buffer they fill, in bytes.
        unsafe {
            let n = libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * 4) as i32);
            pids.truncate(n.max(0) as usize);
            pids.iter().any(|pid| {
                let n = libc::proc_pidpath(*pid, path.as_mut_ptr().cast(), path.len() as u32);
                n > 0 && Path::new(std::ffi::OsStr::from_bytes(&path[..n as usize])) == exe
            })
        }
    }

    fn open(&self, o: &Open) -> io::Result<()> {
        #[link(name = "CoreServices", kind = "framework")]
        unsafe extern "C" {
            fn LSRegisterURL(url: *const c_void, update: u8) -> i32;
        }
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&o.app.to_string_lossy()));
            // SAFETY: an NSURL is the CFURL the call takes. macOS reads the new version's Info.plist
            // again (its version, what it opens).
            unsafe { LSRegisterURL(Retained::as_ptr(&url).cast(), 1) };
        });
        let mut cmd = Command::new("/usr/bin/open");
        if o.hidden {
            cmd.arg("-g");
        }
        for v in &o.env {
            cmd.arg("--env").arg(v);
        }
        cmd.arg(&o.app).arg("--args").args(&o.args);
        let out = cmd.stdin(Stdio::null()).output()?;
        if out.status.success() {
            return Ok(());
        }
        Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
    }

    fn eject(&self, volume: &Path) {
        // `hdiutil` says on macOS 27 that it is on its way out.
        for _ in 0..5 {
            if tool("/usr/sbin/diskutil", &["eject".as_ref(), volume.as_os_str()]).is_ok() {
                return;
            }
            self.rest(Duration::from_secs(1));
        }
    }

    fn rest(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// The two folders change places in one step. An error is one of [`code`].
fn exchange(a: &Path, b: &Path) -> Result<(), (i32, String)> {
    // SAFETY: two paths that end with a zero.
    let done = unsafe { libc::renamex_np(c_path(a).as_ptr(), c_path(b).as_ptr(), libc::RENAME_SWAP) };
    if done == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if !matches!(e.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) {
        let code = if e.raw_os_error() == Some(libc::EPERM) { code::REFUSED } else { code::DISK };
        return Err((code, e.to_string()));
    }
    in_steps(a, b)
}

/// For a volume that cannot do it at once: three renames, and back if one fails.
fn in_steps(a: &Path, b: &Path) -> Result<(), (i32, String)> {
    let aside = a.with_extension("aside");
    let step = |from: &Path, to: &Path| std::fs::rename(from, to).map_err(|e| (code::DISK, e.to_string()));
    step(b, &aside)?;
    if let Err(e) = step(a, b) {
        step(&aside, b)?;
        return Err(e);
    }
    step(&aside, a)
}

fn finish(job: &Job, world: &dyn World, log: &dyn Fn(&str)) -> i32 {
    let tell = |code: i32| {
        if let Err(e) = super::write_whole(&job.result, code.to_string().as_bytes()) {
            log(&format!("could not write the result: {e}"));
        }
        code
    };
    let began = Instant::now();
    let mut waited = Duration::ZERO;
    while world.alive(job.wait) {
        if waited >= LEAVE {
            log("BoltTorrent did not quit; nothing was changed");
            return if job.swap.is_some() { tell(code::RUNNING) } else { code::RUNNING };
        }
        world.rest(Duration::from_millis(50));
        waited += Duration::from_millis(50);
    }
    log(&format!("BoltTorrent has quit after {} ms", began.elapsed().as_millis()));
    let mut done = code::OK;
    if let Some(s) = &job.swap {
        let same = |p: &Path, version: &str| Bundle::read(p).is_ok_and(|b| b.id == s.id && b.version == version);
        done = if !same(&s.app, &s.from) || !same(&s.ready, &s.to) {
            log("the app is not where it was, or the new one is gone");
            code::GONE
        } else {
            match exchange(&s.ready, &s.app) {
                Ok(()) => {
                    log(&format!("{} stands in place of {}", s.to, s.from));
                    code::OK
                }
                Err((code, why)) => {
                    log(&format!("not exchanged: {why}"));
                    code
                }
            }
        };
        tell(done);
    }
    if let Some(open) = &job.open {
        let opened = world.open(open);
        if let Err(e) = &opened {
            log(&format!("not opened: {e}"));
        }
        if let Some(s) = job.swap.as_ref().filter(|_| done == code::OK)
            && !answered(job, open, opened.is_ok(), world)
        {
            log("the new version does not start: the old one comes back");
            match exchange(&s.ready, &s.app) {
                Ok(()) => done = tell(code::NO_START),
                Err((_, why)) => log(&format!("not exchanged back: {why}")),
            }
            if let Err(e) = world.open(open) {
                log(&format!("not opened: {e}"));
            }
        }
    }
    if let Some(volume) = &job.eject {
        world.eject(volume);
    }
    log(&format!("done, {done}"));
    done
}

/// The new version took the result: it runs and has read its list. One that is slow, but runs, is
/// left alone.
fn answered(job: &Job, open: &Open, opened: bool, world: &dyn World) -> bool {
    let exe = Bundle::read(&open.app).map(|b| b.exe);
    let mut waited = Duration::ZERO;
    let step = Duration::from_millis(250);
    loop {
        if !job.result.exists() {
            return true;
        }
        let runs = exe.as_deref().is_ok_and(|e| world.runs(e));
        if waited >= ANSWER {
            return runs;
        }
        if !runs && (waited >= APPEAR || (!opened && waited >= Duration::from_secs(2))) {
            return false;
        }
        world.rest(step);
        waited += step;
    }
}

// ---- into Applications ------------------------------------------------------------------------------------------

/// Copies this app into Applications (over an older one there) and has it started from there once
/// this process has quit. `updates`: the folder for what is on its way; `args`: how it is started.
pub fn move_to_applications(
    app: &Path,
    from: &Path,
    updates: &Path,
    args: Vec<String>,
    env: Vec<String>,
) -> anyhow::Result<()> {
    let home = std::env::home_dir().context("no home folder")?;
    let dir = target_dir(&home).context("no folder for apps this user may write to")?;
    std::fs::create_dir_all(&dir)?;
    let own = Bundle::read(app)?;
    let target = dir.join(format!("{}.app", own.name));
    let there = target.exists().then(|| Bundle::read(&target)).transpose().ok().flatten();
    if let Some(other) = there.as_ref().filter(|t| t.id != own.id) {
        bail!("{} is another app, {}", target.display(), other.id);
    }
    let newer = |a: &str, b: &str| super::Version::parse(a) > super::Version::parse(b);
    if !there.is_some_and(|t| newer(&t.version, &own.version)) {
        put(&own, &target, &ready_path(updates, &target))?;
    }
    // A newer one that stands there already is simply opened.
    let new = Bundle::read(&target)?;
    let job = Job {
        wait: std::process::id() as i32,
        swap: None,
        open: Some(Open { app: target, args, hidden: false, env }),
        eject: image_of(from),
        result: updates.join("result"),
    };
    // The one in Applications is the helper: this one would keep its disk image from being ejected.
    start(&new.exe, &updates.join("job.json"), &job)?;
    Ok(())
}

/// A whole copy of `own` at `target`, in one step; what stood there goes.
fn put(own: &Bundle, target: &Path, ready: &Path) -> anyhow::Result<()> {
    clear(ready);
    if let Some(dir) = ready.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let made = (|| {
        // The mark of a download stays behind: the person has allowed this app, and with it macOS would
        // go on running a hidden copy.
        tool("/usr/bin/ditto", &["--noqtn".as_ref(), own.app.as_os_str(), ready.as_os_str()])?;
        let _ = tool(
            "/usr/bin/xattr",
            &["-dr".as_ref(), "com.apple.quarantine".as_ref(), ready.as_os_str()],
        );
        let copy = Bundle::read(ready)?;
        copy.check(&own.id, &own.version)?;
        flush(&copy.exe)?;
        if target.exists() {
            exchange(ready, target).map_err(|(_, why)| anyhow::anyhow!(why))
        } else {
            Ok(std::fs::rename(ready, target)?)
        }
    })();
    clear(ready);
    made
}

#[cfg(test)]
mod tests;
