//! Carries out a plan, step by step, reporting progress. Install, repair and change keep a
//! journal of what they did and undo it in reverse when a step fails: a failed first install
//! leaves no folder, a failed update keeps the old exes, the registry and shortcuts are put back
//! as they were. Uninstall goes forward: once BoltTorrent is closed, a step that fails is written
//! down and the rest still runs.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use bolttorrent_winint::{
    self as winint, APP_ID,
    reg::{KeyTree, Value, restore, snapshot},
};

use crate::{
    error::SetupError,
    i18n::{L, Lf},
    payload::{FileEntry, Payload, sha256_of},
    plan::{Action, Plan, Request, Step},
    selfremove::{RUN_ONCE, RUN_ONCE_VALUE},
    state::{
        APP_EXE, CLASSIC_EXE, DOCS, LEGACY_UNINSTALL, OLD_ICON_LICENCE, RECORD, Record, SETUP_EXE,
        SHORTCUT, UNINSTALL_KEY, data_elsewhere, open_copies, read_record, today,
    },
    sys::{Proc, Shortcut, System, is_under, with_suffix},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The setup's own files are being checked against their checksum (before any change).
    Checking { done: u64, total: u64 },
    Begin { total: usize },
    Step { index: usize, step: Step },
    /// Bytes unpacked so far, of all files.
    Bytes { done: u64, total: u64 },
    /// Something that did not stop the run but the user should know.
    Note(String),
    /// A step failed; what was done is being put back.
    Undoing,
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub notes: Vec<String>,
    /// What could not be removed yet: the relocated uninstaller retries it once the installed
    /// copy that started it has quit (`selfremove::finalize`).
    pub leftovers: Vec<PathBuf>,
    /// The installed app (to start it from «Done»).
    pub app: PathBuf,
    /// The program's files this run wrote because they were missing or differed (a repair
    /// reports how many it put back).
    pub replaced: Vec<String>,
}

enum Undo {
    RemoveFile(PathBuf),
    RemoveDirAll(PathBuf),
    Rename { from: PathBuf, to: PathBuf },
    /// Put a small file back as it was (`None`: it was not there).
    Bytes { path: PathBuf, bytes: Option<Vec<u8>> },
    Keys(Vec<(String, Option<KeyTree>)>),
    Value {
        path: String,
        name: String,
        value: Option<Value>,
    },
}

struct Run<'a> {
    sys: &'a System,
    plan: &'a Plan,
    payload: Option<&'a Payload>,
    req: &'a Request,
    on: &'a mut dyn FnMut(Event),
    undo: Vec<Undo>,
    out: Outcome,
    /// The files to unpack (decided once: CheckSpace and StageFiles both need it).
    to_stage: Option<(Vec<FileEntry>, bool)>,
    /// Unpacked files and where they wait: (name, staged path).
    staged: Vec<(String, PathBuf)>,
    stage_dir: Option<PathBuf>,
    /// Old files moved aside by PlaceFiles, deleted by Cleanup.
    olds: Vec<PathBuf>,
    stamp: String,
    shell_changed: bool,
}

/// Runs `plan`. `on` hears every step and the unpacking progress.
pub fn execute(
    sys: &System,
    plan: &Plan,
    payload: Option<&Payload>,
    req: &Request,
    on: &mut dyn FnMut(Event),
) -> Result<Outcome, SetupError> {
    let stamp = format!(
        "{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    let mut r = Run {
        sys,
        plan,
        payload,
        req,
        on,
        undo: Vec::new(),
        out: Outcome {
            app: plan.dir.join(APP_EXE),
            ..Outcome::default()
        },
        to_stage: None,
        staged: Vec::new(),
        stage_dir: None,
        olds: Vec::new(),
        stamp,
        shell_changed: false,
    };
    (r.on)(Event::Begin {
        total: plan.steps.len(),
    });
    for (index, step) in plan.steps.iter().enumerate() {
        if req.cancelled() {
            (r.on)(Event::Undoing);
            r.undo_all();
            return Err(SetupError::Cancelled);
        }
        (r.on)(Event::Step {
            index,
            step: *step,
        });
        match r.step(*step) {
            Ok(()) => {}
            Err(e) if plan.action == Action::Uninstall && *step != Step::CloseApp => {
                let note = format!("{}: {e}", step.label());
                (r.on)(Event::Note(note.clone()));
                r.out.notes.push(note);
            }
            Err(e) => {
                (r.on)(Event::Undoing);
                r.undo_all();
                return Err(e);
            }
        }
    }
    Ok(r.out)
}

fn reg_err(what: &str) -> impl Fn(std::io::Error) -> SetupError + '_ {
    move |source| SetupError::Registry {
        what: what.to_owned(),
        source,
    }
}

/// An antivirus or the search indexer opens a new exe for a moment, and a file or a folder with an
/// open file in it cannot be renamed meanwhile.
const RENAME_PAUSES: [u64; 6] = [100, 200, 400, 800, 1500, 2000];

/// `Fs::rename` that waits such a moment out, about five seconds at most.
fn rename_patiently(sys: &System, from: &Path, to: &Path) -> std::io::Result<()> {
    let mut r = sys.fs.rename(from, to);
    for ms in RENAME_PAUSES {
        // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
        if !matches!(&r, Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33))) {
            break;
        }
        sys.procs.sleep(Duration::from_millis(ms));
        r = sys.fs.rename(from, to);
    }
    r
}

/// An old or half written file beside the installed ones.
fn is_remnant(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    name.ends_with(".new") || name.ends_with(".tmp") || name.contains(".old")
}

/// Whether a file in the install folder is one the setup put there (or a leftover of one).
pub fn ours(name: &str, record: Option<&Record>) -> bool {
    let n = name.to_lowercase();
    let known =
        [APP_EXE, CLASSIC_EXE, SETUP_EXE, RECORD, LEGACY_UNINSTALL, OLD_ICON_LICENCE];
    let listed = record
        .map(|r| r.files.iter().map(|f| f.name.to_lowercase()).collect::<Vec<_>>())
        .unwrap_or_default();
    known
        .iter()
        .chain(DOCS.iter())
        .map(|k| k.to_lowercase())
        .chain(listed)
        .any(|k| {
            n == k
                || n.strip_prefix(&k).is_some_and(|rest| {
                    rest == ".new" || rest == ".tmp" || rest.starts_with(".old")
                })
        })
}

impl Run<'_> {
    fn note(&mut self, text: String) {
        (self.on)(Event::Note(text.clone()));
        self.out.notes.push(text);
    }

    fn undo_all(&mut self) {
        let fs = &*self.sys.fs;
        let reg = self.sys.reg();
        while let Some(u) = self.undo.pop() {
            let r = match &u {
                Undo::RemoveFile(p) => match fs.exists(p) {
                    true => fs.remove_file(p),
                    false => Ok(()),
                },
                Undo::RemoveDirAll(p) => match fs.exists(p) {
                    true => fs.remove_dir_all(p),
                    false => Ok(()),
                },
                Undo::Rename { from, to } => rename_patiently(self.sys, from, to),
                Undo::Bytes { path, bytes } => match bytes {
                    Some(b) => fs.write_atomic(path, b),
                    None if fs.exists(path) => fs.remove_file(path),
                    None => Ok(()),
                },
                // every key, even after one fails: the others still go back
                Undo::Keys(keys) => {
                    let mut first = Ok(());
                    for (k, t) in keys {
                        if let Err(e) = restore(reg, k, t.as_ref())
                            && first.is_ok()
                        {
                            first = Err(e);
                        }
                    }
                    first
                }
                Undo::Value { path, name, value } => match value {
                    Some(v) => reg.set_value(path, name, v),
                    None => reg.delete_value(path, name),
                },
            };
            if let Err(e) = r {
                let what = match &u {
                    Undo::RemoveFile(p) | Undo::RemoveDirAll(p) | Undo::Bytes { path: p, .. } => {
                        p.display().to_string()
                    }
                    Undo::Rename { from, .. } => from.display().to_string(),
                    Undo::Keys(_) | Undo::Value { .. } => "registry".to_owned(),
                };
                let text = Lf!("Could not put back {what}: {e}", "Не удалось вернуть {what}: {e}");
                (self.on)(Event::Note(text.clone()));
                self.out.notes.push(text);
            }
        }
        if self.shell_changed {
            self.sys.shell.associations_changed();
        }
    }

    fn step(&mut self, step: Step) -> Result<(), SetupError> {
        match step {
            Step::CloseApp => self.close_app(),
            Step::CheckSpace => self.check_space(),
            Step::StageFiles => self.stage_files(),
            Step::PlaceFiles => self.place_files(),
            Step::WriteRecord => self.write_record(),
            Step::StartMenu => self.start_menu(),
            Step::Desktop(on) => self.desktop(on),
            Step::AppsEntry => self.apps_entry(),
            Step::Autostart(on) => self.autostart(on),
            Step::Associations(a) => self.associations(a),
            Step::Cleanup => {
                self.cleanup();
                Ok(())
            }
            Step::HandBack => self.hand_back(),
            Step::RemoveAutostart => self.remove_autostart(),
            Step::RemoveNotifications => {
                let root = &self.sys.root;
                if winint::notifications(root, APP_ID) {
                    winint::set_notifications(root, false, APP_ID, None)
                        .map_err(reg_err("notifications"))?;
                }
                Ok(())
            }
            Step::RemoveShortcuts => self.remove_shortcuts(),
            Step::RemoveAppsEntry => self
                .sys
                .reg()
                .delete_tree(&self.sys.root.at(UNINSTALL_KEY))
                .map_err(reg_err("Settings > Apps")),
            Step::DeleteData => self.delete_data(),
            Step::RemoveFiles => self.remove_files(),
        }
    }

    // ---- closing BoltTorrent -------------------------------------------------------------------

    fn close_app(&mut self) -> Result<(), SetupError> {
        let (sys, plan) = (self.sys, self.plan);
        let procs = &*sys.procs;
        let dir = &plan.dir;
        let wait_all = |left: &mut Vec<Proc>, time: Duration| {
            let until = Instant::now() + time;
            left.retain(|p| {
                !procs.wait_exit(p.pid, until.saturating_duration_since(Instant::now()))
            });
        };
        let mut left = open_copies(sys, dir);
        if left.is_empty() {
            return Ok(());
        }
        // The BoltTorrent that started this update is closing already. It no longer listens to
        // anybody: asking it would only leave a helper waiting for an answer.
        if !self.req.leave_wait.is_zero() {
            wait_all(&mut left, self.req.leave_wait);
        }
        // The open BoltTorrent saves its list and stops announcing, like the tray's Quit. One that
        // does not know its signal (2.1.0) is asked with `--do quit`.
        let app = dir.join(APP_EXE);
        let mut deaf = false;
        for p in &left {
            deaf |= !procs.signal_quit(p.pid)
                && p.exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(APP_EXE));
        }
        if deaf
            && sys.fs.exists(&app)
            && let Err(e) = procs.ask_quit(&app)
        {
            self.note(format!("bolttorrent.exe --do quit: {e}"));
        }
        wait_all(&mut left, self.req.close_wait);
        // the classic window and old builds close on WM_CLOSE
        for p in &left {
            procs.close_windows(p.pid);
        }
        wait_all(&mut left, Duration::from_secs(10));
        if left.is_empty() {
            return Ok(());
        }
        if !self.req.force_close {
            return Err(SetupError::AppRunning {
                names: left
                    .iter()
                    .map(|p| {
                        format!(
                            "{} (PID {})",
                            p.exe.file_name().unwrap_or_default().to_string_lossy(),
                            p.pid
                        )
                    })
                    .collect(),
            });
        }
        for p in &left {
            let _ = procs.kill(p.pid);
            procs.wait_exit(p.pid, Duration::from_secs(10));
        }
        let still = open_copies(sys, dir);
        if still.is_empty() {
            Ok(())
        } else {
            Err(SetupError::AppRunning {
                names: still
                    .iter()
                    .map(|p| p.exe.display().to_string())
                    .collect(),
            })
        }
    }

    // ---- files --------------------------------------------------------------------------------

    /// The payload's files that differ from what the folder has, and whether the setup's own
    /// copy there must be written.
    fn files_to_stage(&mut self) -> Result<(Vec<FileEntry>, bool), SetupError> {
        if let Some(t) = &self.to_stage {
            return Ok(t.clone());
        }
        let p = self.payload.ok_or(SetupError::NoPayload)?;
        let fs = &*self.sys.fs;
        let dir = &self.plan.dir;
        let same = |path: &Path, sha: &str| -> bool {
            fs.exists(path)
                && fs
                    .open(path)
                    .ok()
                    .and_then(|r| sha256_of(r).ok())
                    .is_some_and(|(h, _)| h == sha)
        };
        let files: Vec<FileEntry> = p
            .manifest
            .files
            .iter()
            .filter(|e| self.plan.fresh || !same(&dir.join(&e.name), &e.sha256))
            .cloned()
            .collect();
        let setup = &self.sys.paths.setup_exe;
        let target = dir.join(SETUP_EXE);
        let setup_copy = self.plan.fresh
            || (setup != &target && {
                let own = fs.open(setup).ok().and_then(|r| sha256_of(r).ok());
                own.is_none_or(|(h, _)| !same(&target, &h))
            });
        self.to_stage = Some((files.clone(), setup_copy));
        Ok((files, setup_copy))
    }

    fn check_space(&mut self) -> Result<(), SetupError> {
        let (files, setup_copy) = self.files_to_stage()?;
        let fs = &*self.sys.fs;
        let setup = if setup_copy {
            fs.len(&self.sys.paths.setup_exe).unwrap_or(0)
        } else {
            0
        };
        let need = files.iter().map(|f| f.size).sum::<u64>() + setup + 16 * 1024 * 1024;
        let dir = &self.plan.dir;
        let free = fs.free_space(dir).map_err(|e| SetupError::io(dir, e))?;
        if free < need {
            return Err(SetupError::NoSpace {
                need,
                free,
                dir: dir.clone(),
            });
        }
        Ok(())
    }

    fn stage_files(&mut self) -> Result<(), SetupError> {
        let (files, setup_copy) = self.files_to_stage()?;
        let p = self.payload.ok_or(SetupError::NoPayload)?;
        let sys = self.sys;
        let fs = &*sys.fs;
        let dir = self.plan.dir.clone();
        let dest: Box<dyn Fn(&str) -> PathBuf> = if self.plan.fresh {
            let parent = dir.parent().map(Path::to_owned).unwrap_or_else(|| dir.clone());
            let stage = parent.join(format!(".BoltTorrent-setup-{}", sys.procs.own_pid()));
            if fs.exists(&stage) {
                fs.remove_dir_all(&stage)
                    .map_err(|e| SetupError::io(&stage, e))?;
            }
            fs.create_dir_all(&stage)
                .map_err(|e| SetupError::io(&stage, e))?;
            self.undo.push(Undo::RemoveDirAll(stage.clone()));
            self.stage_dir = Some(stage.clone());
            Box::new(move |name| stage.join(name))
        } else {
            let d = dir.clone();
            Box::new(move |name| with_suffix(&d.join(name), ".new"))
        };
        let wanted: Vec<String> = files.iter().map(|f| f.name.to_lowercase()).collect();
        if !self.plan.fresh {
            for f in &files {
                self.undo.push(Undo::RemoveFile(dest(&f.name)));
            }
        }
        let total = p.manifest.total();
        let on = &mut *self.on;
        let req = self.req;
        if !files.is_empty() {
            p.extract(
                fs,
                &|e| {
                    wanted
                        .contains(&e.name.to_lowercase())
                        .then(|| dest(&e.name))
                },
                &mut |done| {
                    on(Event::Bytes { done, total });
                    !req.cancelled()
                },
            )?;
        }
        for f in &files {
            self.staged.push((f.name.clone(), dest(&f.name)));
            self.out.replaced.push(f.name.clone());
        }
        if setup_copy {
            let to = dest(SETUP_EXE);
            if !self.plan.fresh {
                self.undo.push(Undo::RemoveFile(to.clone()));
            }
            fs.copy(&sys.paths.setup_exe, &to)
                .map_err(|e| SetupError::io(&to, e))?;
            self.staged.push((SETUP_EXE.to_owned(), to));
        }
        Ok(())
    }

    /// An uninstall before this run may have left the folder for the next sign-in to delete
    /// (`selfremove::finalize`): not with a new BoltTorrent in it.
    fn keep_folder(&mut self) -> Result<(), SetupError> {
        let reg = self.sys.reg();
        let path = self.sys.root.at(RUN_ONCE);
        if let Some(v) = reg.get_value(&path, RUN_ONCE_VALUE) {
            self.undo.push(Undo::Value {
                path: path.clone(),
                name: RUN_ONCE_VALUE.to_owned(),
                value: Some(v),
            });
            reg.delete_value(&path, RUN_ONCE_VALUE)
                .map_err(reg_err("RunOnce"))?;
        }
        Ok(())
    }

    fn place_files(&mut self) -> Result<(), SetupError> {
        self.keep_folder()?;
        let fs = &*self.sys.fs;
        let dir = self.plan.dir.clone();
        if let Some(stage) = self.stage_dir.clone() {
            if fs.exists(&dir) {
                // an empty folder (fresh means it holds nothing)
                fs.remove_dir(&dir).map_err(|e| SetupError::io(&dir, e))?;
            }
            if let Some(parent) = dir.parent() {
                fs.create_dir_all(parent)
                    .map_err(|e| SetupError::io(parent, e))?;
            }
            rename_patiently(self.sys, &stage, &dir).map_err(|e| match e.raw_os_error() {
                // writing here was allowed a moment ago: something holds a file
                Some(5) => SetupError::Locked { path: dir.clone() },
                _ => SetupError::io(&dir, e),
            })?;
            self.undo.push(Undo::Rename {
                from: dir,
                to: stage,
            });
            return Ok(());
        }
        for (name, staged) in self.staged.clone() {
            let target = dir.join(&name);
            if fs.exists(&target) {
                let old = dir.join(format!("{name}.old-{}", self.stamp));
                // a running exe can be renamed but not overwritten; another program's lock stops it
                rename_patiently(self.sys, &target, &old)
                    .map_err(|e| SetupError::io(&target, e))?;
                self.undo.push(Undo::Rename {
                    from: old.clone(),
                    to: target.clone(),
                });
                self.olds.push(old);
            }
            rename_patiently(self.sys, &staged, &target)
                .map_err(|e| SetupError::io(&target, e))?;
            self.undo.push(Undo::Rename {
                from: target,
                to: staged,
            });
        }
        Ok(())
    }

    fn write_record(&mut self) -> Result<(), SetupError> {
        let fs = &*self.sys.fs;
        let path = self.plan.dir.join(RECORD);
        let prev_bytes = fs.read(&path).ok();
        let prev = read_record(self.sys, &self.plan.dir);
        let record = match (self.plan.action, self.payload) {
            (Action::Modify, _) => match prev.clone() {
                Some(mut r) => {
                    r.options = self.plan.options;
                    r
                }
                None => return Ok(()),
            },
            (_, Some(p)) => Record {
                version: p.manifest.version.clone(),
                built: p.manifest.built,
                files: p.manifest.files.clone(),
                options: self.plan.options,
                installed: prev
                    .map(|r| r.installed)
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(today),
                sandbox: self.sys.sandbox.clone(),
            },
            (_, None) => return Err(SetupError::NoPayload),
        };
        let json = serde_json::to_vec_pretty(&record).map_err(|e| SetupError::Other(e.to_string()))?;
        self.undo.push(Undo::Bytes {
            path: path.clone(),
            bytes: prev_bytes,
        });
        fs.write_atomic(&path, &json)
            .map_err(|e| SetupError::io(&path, e))
    }

    // ---- shortcuts ----------------------------------------------------------------------------

    fn shortcut(&self) -> Shortcut {
        let exe = self.plan.dir.join(APP_EXE);
        Shortcut {
            target: exe.clone(),
            args: String::new(),
            workdir: self.plan.dir.clone(),
            icon: exe,
            description: L(
                "Torrent client: seeds through your VPN, downloads on the regular network",
                "Торрент-клиент: раздаёт через VPN, качает по обычной сети",
            )
            .to_owned(),
            app_id: Some(APP_ID.to_owned()),
        }
    }

    fn put_shortcut(&mut self, at: PathBuf) -> Result<(), SetupError> {
        let fs = &*self.sys.fs;
        self.undo.push(Undo::Bytes {
            path: at.clone(),
            bytes: fs.read(&at).ok(),
        });
        self.sys
            .shell
            .write_shortcut(&at, &self.shortcut())
            .map_err(|source| SetupError::Shortcut { path: at, source })
    }

    /// A shortcut is ours when it names a file in the install folder (or cannot be read).
    fn our_shortcut(&self, at: &Path) -> bool {
        self.sys.fs.exists(at)
            && self
                .sys
                .shell
                .read_shortcut(at)
                .is_none_or(|s| is_under(&s.target, &self.plan.dir))
    }

    fn start_menu(&mut self) -> Result<(), SetupError> {
        let at = self.sys.paths.start_menu.join(SHORTCUT);
        self.put_shortcut(at)
    }

    fn desktop(&mut self, on: bool) -> Result<(), SetupError> {
        let at = self.sys.paths.desktop.join(SHORTCUT);
        if on {
            return self.put_shortcut(at);
        }
        if self.our_shortcut(&at) {
            let fs = &*self.sys.fs;
            self.undo.push(Undo::Bytes {
                path: at.clone(),
                bytes: fs.read(&at).ok(),
            });
            fs.remove_file(&at).map_err(|e| SetupError::io(&at, e))?;
        }
        Ok(())
    }

    fn remove_shortcuts(&mut self) -> Result<(), SetupError> {
        let mut first_err = None;
        for at in [
            self.sys.paths.start_menu.join(SHORTCUT),
            self.sys.paths.desktop.join(SHORTCUT),
        ] {
            if self.our_shortcut(&at)
                && let Err(e) = self.sys.fs.remove_file(&at)
            {
                first_err.get_or_insert(SetupError::io(&at, e));
            }
        }
        first_err.map_or(Ok(()), Err)
    }

    // ---- registry -----------------------------------------------------------------------------

    fn apps_entry(&mut self) -> Result<(), SetupError> {
        let sys = self.sys;
        let reg = sys.reg();
        let key = sys.root.at(UNINSTALL_KEY);
        let dir = &self.plan.dir;
        self.undo.push(Undo::Keys(vec![(key.clone(), snapshot(reg, &key))]));
        let setup = dir.join(SETUP_EXE);
        let exe = dir.join(APP_EXE);
        let size_kb = sys
            .fs
            .list(dir)
            .unwrap_or_default()
            .iter()
            // the old files are still there: Cleanup comes last
            .filter(|f| !is_remnant(f))
            .filter_map(|f| sys.fs.len(f).ok())
            .sum::<u64>()
            / 1024;
        let installed = read_record(sys, dir)
            .map(|r| r.installed)
            .filter(|d| !d.is_empty())
            .unwrap_or_else(today);
        let err = reg_err("Settings > Apps");
        reg.delete_tree(&key).map_err(&err)?;
        let quoted = format!("\"{}\"", setup.display());
        let mut strings = vec![
            ("DisplayName", "BoltTorrent".to_owned()),
            (
                "DisplayVersion",
                self.plan.version.clone().unwrap_or_default(),
            ),
            ("Publisher", "BoltTorrent".to_owned()),
            ("DisplayIcon", format!("\"{}\",0", exe.display())),
            ("InstallLocation", dir.display().to_string()),
            ("UninstallString", format!("{quoted} --uninstall")),
            ("QuietUninstallString", format!("{quoted} --uninstall --quiet")),
            ("ModifyPath", format!("{quoted} --modify")),
            ("InstallDate", installed),
        ];
        if let Some(b) = self.payload.and_then(|p| p.manifest.built) {
            strings.push(("BoltTorrentBuild", b.to_string()));
        }
        for (name, value) in strings {
            reg.set(&key, name, &value).map_err(&err)?;
        }
        reg.set_dword(&key, "EstimatedSize", size_kb.min(u32::MAX as u64) as u32)
            .map_err(&err)?;
        // Repair lives in our own window («Modify» opens it), not in a second button
        reg.set_dword(&key, "NoRepair", 1).map_err(&err)?;
        Ok(())
    }

    fn autostart(&mut self, on: bool) -> Result<(), SetupError> {
        let root = &self.sys.root;
        for key in [root.run_key(), root.startup_approved_key()] {
            self.undo.push(Undo::Value {
                path: key.clone(),
                name: winint::RUN_VALUE.to_owned(),
                value: root.reg().get_value(&key, winint::RUN_VALUE),
            });
        }
        winint::set_autostart(root, on, &self.plan.dir.join(APP_EXE))
            .map_err(reg_err("Start with Windows"))
    }

    fn associations(&mut self, want: winint::Assoc) -> Result<(), SetupError> {
        let root = &self.sys.root;
        let keys = root
            .association_keys()
            .into_iter()
            .map(|k| {
                let t = snapshot(root.reg(), &k);
                (k, t)
            })
            .collect();
        self.undo.push(Undo::Keys(keys));
        self.shell_changed = true;
        winint::set_associations(root, &self.plan.dir.join(APP_EXE), want)
            .map_err(reg_err(".torrent / magnet"))
    }

    /// The app's own «off» in its Settings: the handlers BoltTorrent replaced are put back.
    fn hand_back(&mut self) -> Result<(), SetupError> {
        let root = &self.sys.root;
        winint::set_associations(root, &self.plan.dir.join(APP_EXE), winint::Assoc::default())
            .map_err(reg_err(".torrent / magnet"))?;
        self.sys.shell.associations_changed();
        Ok(())
    }

    fn remove_autostart(&mut self) -> Result<(), SetupError> {
        let root = &self.sys.root;
        let exe = self.plan.dir.display().to_string().to_lowercase();
        // only an entry for this install: another copy's (a test build) is not ours to remove
        if winint::autostart_command(root).is_some_and(|c| c.to_lowercase().contains(&exe)) {
            winint::set_autostart(root, false, Path::new(""))
                .map_err(reg_err("Start with Windows"))?;
        }
        Ok(())
    }

    // ---- uninstall ----------------------------------------------------------------------------

    fn delete_data(&mut self) -> Result<(), SetupError> {
        let elsewhere = data_elsewhere(self.sys);
        let data = &self.sys.paths.data;
        if self.sys.fs.exists(data) {
            self.sys.fs.trash(data).map_err(|e| {
                SetupError::Other(Lf!(
                    "Your list and settings stay in {folder}: {e}",
                    "Список и настройки остались в {folder}: {e}",
                    folder = data.display(),
                ))
            })?;
        }
        if let Some(dir) = elsewhere {
            self.note(Lf!(
                "config.toml kept your list in another folder, which stays: {folder}",
                "По config.toml список хранился в\u{a0}другой папке, она осталась: {folder}",
                folder = dir.display(),
            ));
        }
        Ok(())
    }

    fn remove_files(&mut self) -> Result<(), SetupError> {
        let fs = &*self.sys.fs;
        let dir = self.plan.dir.clone();
        let record = read_record(self.sys, &dir);
        let entries = fs.list(&dir).unwrap_or_default();
        let mut foreign = false;
        for p in entries {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            if fs.is_dir(&p) || !ours(&name, record.as_ref()) {
                foreign = true;
                continue;
            }
            if fs.remove_file(&p).is_err() {
                // the installed setup that started this copy still runs from here
                self.out.leftovers.push(p);
            }
        }
        if fs.exists(&dir) && fs.remove_dir(&dir).is_err() {
            if foreign {
                self.note(Lf!(
                    "The folder keeps files that are not BoltTorrent's: {folder}",
                    "В папке остались файлы, которые не относятся к BoltTorrent: {folder}",
                    folder = dir.display(),
                ));
            } else {
                self.out.leftovers.push(dir);
            }
        }
        Ok(())
    }

    // ---- after the point of no return -------------------------------------------------------

    fn cleanup(&mut self) {
        let fs = &*self.sys.fs;
        let dir = self.plan.dir.clone();
        let record = read_record(self.sys, &dir);
        for old in std::mem::take(&mut self.olds) {
            if fs.remove_file(&old).is_err() {
                // a running copy (the installed setup waiting for this one): removed later
                self.out.leftovers.push(old);
            }
        }
        for p in fs.list(&dir).unwrap_or_default() {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            let stale =
                name == LEGACY_UNINSTALL || (ours(&name, record.as_ref()) && is_remnant(&p));
            if stale && !self.out.leftovers.contains(&p) {
                let _ = fs.remove_file(&p);
            }
        }
        if let Some(parent) = dir.parent() {
            for p in fs.list(parent).unwrap_or_default() {
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                if name.starts_with(".BoltTorrent-setup-") {
                    let _ = fs.remove_dir_all(&p);
                }
            }
        }
        if self.shell_changed {
            self.sys.shell.associations_changed();
        }
    }
}
