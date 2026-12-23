//! How the setup in the install folder removes that folder, itself included.
//!
//! A running exe cannot delete its own file, and Settings > Apps starts the copy in the install
//! folder. So that copy never works on the folder itself:
//!
//! 1. Started from inside the install folder, it copies itself to `%TEMP%\BoltTorrent-setup-<pid>-<n>\`,
//!    starts the copy with the same arguments plus `--relocated --wait-pid <its pid> --result
//!    <file>`, and waits, showing nothing.
//! 2. The copy does the work (any action: repair can then replace the setup in the folder too).
//!    When it is done it writes its exit code into the result file; the installed copy reads it,
//!    ends with that code (so `--quiet` callers get the real result) and so lets go of its file.
//! 3. The copy waits for it to end, removes what was left (its exe, the folder), and if anything
//!    still resists (an Explorer window on the folder, an antivirus scan) and the folder holds
//!    nothing but BoltTorrent's files, registers a per-user RunOnce entry that deletes the folder at
//!    the next sign-in (`advpack.dll,DelNodeRunDLL32`: no window, no administrator rights, which
//!    MoveFileEx's delete-on-reboot would need). Only an uninstall does that, and an install over
//!    what it left takes the entry back (`run::keep_folder`).
//! 4. At its own exit it starts a hidden `cmd.exe` that retries deleting its temp folder until the
//!    exe is free. Folders such a cleanup missed are swept by the next setup that starts.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    i18n::Lf,
    error::SetupError,
    plan::Action,
    run::ours,
    state::{SETUP_EXE, read_record},
    sys::{System, is_under},
};

pub const RELOCATED: &str = "--relocated";
pub const WAIT_PID: &str = "--wait-pid";
pub const RESULT: &str = "--result";
/// The prefix of the temp folders relocated copies run from.
pub const TEMP_PREFIX: &str = "BoltTorrent-setup-";
pub const RUN_ONCE: &str = "Microsoft\\Windows\\CurrentVersion\\RunOnce";
pub const RUN_ONCE_VALUE: &str = "BoltTorrentCleanup";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// Work from where this exe is.
    Here,
    /// Copy to `exe` (in its own temp folder `dir`) and let the copy work.
    Relocate { dir: PathBuf, exe: PathBuf },
}

/// Whether this run must move out of the install folder first.
pub fn decide(current_exe: &Path, install_dir: &Path, relocated: bool, temp: &Path, pid: u32, nonce: u64) -> Start {
    if relocated || !is_under(current_exe, install_dir) {
        return Start::Here;
    }
    let dir = temp.join(format!("{TEMP_PREFIX}{pid}-{nonce:x}"));
    Start::Relocate {
        exe: dir.join(SETUP_EXE),
        dir,
    }
}

/// The copy's arguments: the original ones (without earlier internal flags) and where to report.
pub fn child_args(args: &[OsString], parent_pid: u32, result: &Path) -> Vec<OsString> {
    let mut out = Vec::new();
    let mut skip = 0;
    for a in args {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        match a.to_str() {
            Some(RELOCATED) => {}
            Some(WAIT_PID) | Some(RESULT) => skip = 1,
            _ => out.push(a.clone()),
        }
    }
    out.push(RELOCATED.into());
    out.push(WAIT_PID.into());
    out.push(parent_pid.to_string().into());
    out.push(RESULT.into());
    out.push(result.as_os_str().to_owned());
    out
}

/// Step 1, in the installed copy: copies itself, starts the copy, waits for its result.
/// Returns the exit code to end with.
pub fn relocate(sys: &System, dir: &Path, exe: &Path, args: &[OsString]) -> Result<i32, SetupError> {
    let fs = &*sys.fs;
    fs.create_dir_all(dir).map_err(|e| SetupError::io(dir, e))?;
    fs.copy(&sys.paths.setup_exe, exe)
        .map_err(|e| SetupError::io(exe, e))?;
    let result = dir.join("result");
    let pid = sys
        .procs
        .spawn(exe, &child_args(args, sys.procs.own_pid(), &result))
        .map_err(|e| SetupError::io(exe, e))?;
    loop {
        if let Some(code) = read_result(sys, &result) {
            return Ok(code);
        }
        if let Some(code) = sys.procs.exit_code(pid) {
            // it ended without a word: its own exit code is the answer
            return Ok(read_result(sys, &result).unwrap_or(code as i32));
        }
        sys.procs.sleep(Duration::from_millis(100));
    }
}

fn read_result(sys: &System, file: &Path) -> Option<i32> {
    let text = sys.fs.read(file).ok()?;
    String::from_utf8_lossy(&text).trim().parse().ok()
}

/// Steps 2 and 3, in the relocated copy (or a run from anywhere else, with nothing to wait
/// for): reports `code`, waits for the installed copy to end, removes `leftovers`. Returns notes
/// for the user about what is left for the next sign-in: only an uninstall leaves that.
pub fn finalize(
    sys: &System,
    result: Option<&Path>,
    wait_pid: Option<u32>,
    code: i32,
    leftovers: &[PathBuf],
    install_dir: &Path,
    action: Action,
) -> Vec<String> {
    let fs = &*sys.fs;
    if let Some(r) = result {
        let _ = fs.write_atomic(r, code.to_string().as_bytes());
    }
    if let Some(pid) = wait_pid {
        sys.procs.wait_exit(pid, Duration::from_secs(20));
    }
    let mut left: Vec<PathBuf> = leftovers.to_vec();
    for _ in 0..10 {
        // files first, then the folders they were in
        left.retain(|p| {
            if !fs.exists(p) {
                return false;
            }
            let gone = if fs.is_dir(p) {
                fs.remove_dir(p).is_ok()
            } else {
                fs.remove_file(p).is_ok()
            };
            !gone
        });
        if left.is_empty() {
            break;
        }
        sys.procs.sleep(Duration::from_millis(300));
    }
    // After an install, update or repair the folder holds the program that was just put there. An
    // old file that still runs (`.old-…`) stays beside it; the next run's cleanup takes it.
    if left.is_empty() || action != Action::Uninstall {
        return Vec::new();
    }
    let mut notes = Vec::new();
    if only_ours(sys, install_dir) {
        let key = sys.root.at(RUN_ONCE);
        if sys
            .reg()
            .set(&key, RUN_ONCE_VALUE, &delnode_command(install_dir))
            .is_ok()
        {
            notes.push(Lf!(
                "A few files are still in use; Windows removes them at the next sign-in: {folder}",
                "Несколько файлов ещё заняты; Windows удалит их при следующем входе: {folder}",
                folder = install_dir.display(),
            ));
            return notes;
        }
    }
    for p in left {
        notes.push(Lf!("Not removed: {file}", "Не удалено: {file}", file = p.display()));
    }
    notes
}

/// The folder holds nothing but BoltTorrent's own files (so deleting it whole loses nothing else).
fn only_ours(sys: &System, dir: &Path) -> bool {
    let record = read_record(sys, dir);
    sys.fs.list(dir).is_ok_and(|entries| {
        entries.iter().all(|p| {
            !sys.fs.is_dir(p)
                && ours(
                    &p.file_name().unwrap_or_default().to_string_lossy(),
                    record.as_ref(),
                )
        })
    })
}

/// The RunOnce command that deletes a folder at sign-in, with no window.
pub fn delnode_command(dir: &Path) -> String {
    format!("rundll32.exe advpack.dll,DelNodeRunDLL32 \"{}\"", dir.display())
}

/// Step 4: cmd.exe's command line that retries deleting `dir` for about half a minute, until
/// this process has ended and its exe is free.
pub fn cleanup_cmdline(dir: &Path) -> String {
    let d = dir.display();
    // /s: cmd strips the first and the last quote and runs what is between as it is
    format!(
        "/d /s /c \"for /l %i in (1,1,30) do (rd /s /q \"{d}\" 2>nul & if not exist \"{d}\" exit /b 0 & ping -n 2 127.0.0.1 >nul)\""
    )
}

/// Step 4: starts the hidden cleanup of this relocated copy's folder.
pub fn schedule_own_cleanup(sys: &System) {
    let Some(dir) = sys.paths.setup_exe.parent() else {
        return;
    };
    // only a folder of ours in the temp folder, never anything else
    let named = dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(TEMP_PREFIX));
    if named && is_under(dir, &sys.paths.temp) {
        let _ = sys.procs.spawn_raw(&sys.paths.cmd, &cleanup_cmdline(dir));
    }
}

/// Removes temp folders of earlier relocated copies that their cleanup missed (a folder still in
/// use stays).
pub fn sweep_stale(sys: &System) {
    let own = sys.paths.setup_exe.parent().map(Path::to_owned);
    for p in sys.fs.list(&sys.paths.temp).unwrap_or_default() {
        let named = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(TEMP_PREFIX));
        if named && Some(&p) != own.as_ref() && sys.fs.is_dir(&p) {
            let _ = sys.fs.remove_dir_all(&p);
        }
    }
}
