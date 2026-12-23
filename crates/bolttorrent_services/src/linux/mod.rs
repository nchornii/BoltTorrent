//! What a Linux desktop does for BoltTorrent where Windows has its registry, toasts and DPAPI:
//! notifications, start at sign-in, the `.torrent` and `magnet:` handlers, no sleep while
//! downloading, the end of the session. All of it over D-Bus or in files the desktops agree on
//! (freedesktop.org); without a desktop each says so and the rest goes on.

pub mod alert;
pub mod bus;
pub mod desktop;
pub mod open;
pub mod power;
pub mod secret;
pub mod session;
pub mod toast;

use std::{
    ffi::{OsStr, OsString},
    io,
    os::unix::{
        ffi::{OsStrExt as _, OsStringExt as _},
        process::CommandExt as _,
    },
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    time::Duration,
};

/// The name of the program's `.desktop` file and of its icon, and the window's app id.
pub const APP: &str = "bolttorrent";

/// Where the AppImage this process runs from is unpacked, and the file itself. A process started
/// by a program from another AppImage has that one's variables: they are not ours.
fn appimage() -> Option<(PathBuf, PathBuf)> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let (dir, file) = (var("APPDIR")?, var("APPIMAGE")?);
    std::env::current_exe().ok()?.starts_with(&dir).then_some((dir, file))
}

/// The file that starts this BoltTorrent: the AppImage when it runs from one, whose inside is
/// mounted under another name each time.
pub fn program() -> io::Result<PathBuf> {
    if let Some((_, file)) = appimage() {
        return Ok(file);
    }
    let exe = std::env::current_exe()?;
    // Replaced by an update while it runs: the new one has the name.
    let name = exe.as_os_str().as_bytes();
    Ok(match name.strip_suffix(b" (deleted)") {
        Some(name) if !exe.exists() => OsString::from_vec(name.to_vec()).into(),
        _ => exe,
    })
}

/// Variables BoltTorrent has set for itself (`only_for_us`).
static OURS: parking_lot::Mutex<Vec<&str>> = parking_lot::Mutex::new(Vec::new());

/// This variable is set for our own window; programs BoltTorrent starts do not get it.
pub fn only_for_us(name: &'static str) {
    OURS.lock().push(name);
}

/// The variables for a program that is not ours: without what the AppImage set for BoltTorrent
/// (its own libraries and folders on the lists), without what it has set for itself, and without
/// the token our window was opened with.
pub fn outside_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let ours = OURS.lock().clone();
    let vars = vars.into_iter().filter(|(name, _)| !ours.iter().any(|n| name == *n));
    without_appimage(vars, appimage().map(|(dir, _)| dir).as_deref())
}

fn without_appimage(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
    dir: Option<&Path>,
) -> Vec<(OsString, OsString)> {
    const TOKENS: [&str; 2] = ["DESKTOP_STARTUP_ID", "XDG_ACTIVATION_TOKEN"];
    const OF_APPIMAGE: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];
    let is = |name: &OsStr, list: &[&str]| list.iter().any(|n| name == *n);
    vars.into_iter()
        .filter(|(name, _)| !is(name, &TOKENS))
        .filter_map(|(name, value)| {
            let Some(dir) = dir else {
                return Some((name, value));
            };
            if is(&name, &OF_APPIMAGE) {
                return None;
            }
            let inside = |part: &[u8]| Path::new(OsStr::from_bytes(part)).starts_with(dir);
            let parts = || value.as_bytes().split(|&b| b == b':');
            if !parts().any(inside) {
                return Some((name, value));
            }
            let left: Vec<&[u8]> = parts().filter(|part| !inside(part)).collect();
            let left = left.join(&b':');
            (!left.is_empty()).then(|| (name, OsString::from_vec(left)))
        })
        .collect()
}

/// Starts a program that is not ours, in a group of its own (Ctrl+C in the terminal BoltTorrent
/// was started from is for BoltTorrent), and buries it when it ends.
pub fn start(cmd: Command) -> io::Result<()> {
    let mut child = spawn(cmd)?;
    bus::runtime().spawn(async move { child.wait().await });
    Ok(())
}

/// `start`, then a short wait for how it ends: None when it is still at work after `limit`.
/// Not on the thread of `bus`.
fn start_and_see(cmd: Command, limit: Duration) -> io::Result<Option<ExitStatus>> {
    let mut child = spawn(cmd)?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    bus::runtime().spawn(async move {
        let _ = tx.send(child.wait().await);
    });
    match rx.recv_timeout(limit) {
        Ok(ended) => ended.map(Some),
        Err(_) => Ok(None),
    }
}

fn spawn(mut cmd: Command) -> io::Result<tokio::process::Child> {
    // What the caller sets for the program stays.
    let own: Vec<_> =
        cmd.get_envs().map(|(k, v)| (k.to_owned(), v.map(OsStr::to_owned))).collect();
    cmd.env_clear().envs(outside_env(std::env::vars_os()));
    for (name, value) in own {
        match value {
            Some(value) => cmd.env(name, value),
            None => cmd.env_remove(name),
        };
    }
    cmd.process_group(0);
    let _in = bus::runtime().enter();
    tokio::process::Command::from(cmd).spawn()
}

#[cfg(test)]
mod tests {
    use std::process::Stdio;

    use super::*;

    #[test]
    fn what_an_appimage_sets_stays_inside_it() {
        let vars = [
            ("APPIMAGE", "/home/ann/Apps/BoltTorrent.AppImage"),
            ("APPDIR", "/tmp/.mount_Bolt1"),
            ("OWD", "/home/ann"),
            ("PATH", "/tmp/.mount_Bolt1/usr/bin:/usr/local/bin:/usr/bin"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_Bolt1/usr/lib"),
            ("XDG_DATA_DIRS", "/usr/share:/tmp/.mount_Bolt1/usr/share"),
            ("HOME", "/home/ann"),
            ("OTHER", "/tmp/.mount_Bolt12/x"),
            ("XDG_ACTIVATION_TOKEN", "t"),
        ]
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
        let left = |dir: Option<&Path>| -> Vec<String> {
            without_appimage(vars.clone(), dir)
                .into_iter()
                .map(|(k, v)| format!("{}={}", k.display(), v.display()))
                .collect()
        };
        assert_eq!(
            left(Some(Path::new("/tmp/.mount_Bolt1"))),
            [
                "PATH=/usr/local/bin:/usr/bin",
                "XDG_DATA_DIRS=/usr/share",
                "HOME=/home/ann",
                "OTHER=/tmp/.mount_Bolt12/x"
            ]
        );
        // Not in one: only the token of the window goes.
        assert_eq!(left(None).len(), vars.len() - 1);
        assert_eq!(program().unwrap(), std::env::current_exe().unwrap());

        only_for_us("BOLTTORRENT_TEST_OURS");
        let two = [("BOLTTORRENT_TEST_OURS", "1"), ("BOLTTORRENT_TEST", "2")];
        let vars = outside_env(two.map(|(k, v)| (k.into(), v.into())));
        assert_eq!(vars, [(OsString::from("BOLTTORRENT_TEST"), OsString::from("2"))]);
    }

    /// By hand, in a desktop with a home of its own: what dunst, logind, `xdg-mime` and
    /// `desktop-file-validate` make of all this. It writes into $HOME and shows a notification.
    #[ignore = "changes the desktop it runs in"]
    #[test]
    fn on_this_desktop() {
        let data = bolttorrent_core::Config::default_dir();
        std::fs::create_dir_all(&data).unwrap();
        toast::Toast::new("").title("Done <b>").text1("A <b> & c.mkv").sound(false).show().unwrap();
        let awake = power::NoSleep::new().expect("somebody keeps it awake");
        desktop::set_autostart(true).unwrap();
        desktop::set_associations(&data, crate::Assoc { torrent: true, magnet: true }).unwrap();
        assert!(desktop::autostart() && desktop::associations().magnet);
        println!("ready");
        std::thread::sleep(Duration::from_secs(8));
        drop(awake);
        desktop::set_associations(&data, crate::Assoc::default()).unwrap();
        desktop::set_autostart(false).unwrap();
        println!("sleep: {:?}", open::open("/no/such/file".as_ref()).map_err(|e| e.to_string()));
    }

    /// A program that has ended is a zombie until somebody asks how.
    #[test]
    fn a_started_program_leaves_nothing_behind() {
        let sh = |script: &str| {
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", script]).stdin(Stdio::null()).env("ONE", "1");
            cmd
        };
        let end = start_and_see(sh("[ \"$ONE\" = 1 ] && exit 3"), Duration::from_secs(10));
        assert_eq!(end.unwrap().unwrap().code(), Some(3));
        assert!(start_and_see(sh("sleep 5"), Duration::from_millis(50)).unwrap().is_none());
        assert!(start(Command::new("/no/such/program")).is_err());

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        start(sh(&format!("echo $$ > '{}'", file.display()))).unwrap();
        let gone = || {
            let pid = std::fs::read_to_string(&file).unwrap_or_default();
            !pid.trim().is_empty() && !Path::new("/proc").join(pid.trim()).exists()
        };
        for _ in 0..200 {
            if gone() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("the ended program is still there");
    }
}
