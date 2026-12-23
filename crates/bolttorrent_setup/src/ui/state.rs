//! What the window shows: the screen, the facts it reads from the computer and the progress of a
//! run. The screens read it; `SetupView` changes it. Nothing here touches the system.
//!
//! The screens and their codes (in brackets): install
//! (I1–I5u), maintenance (M1–M4), uninstall (U1–U3), errors (E1–E7).

use std::{path::PathBuf, time::Instant};

use bolttorrent_setup::{
    Action, Options, SetupError,
    i18n::{L, Lf},
    plan::Step,
    run::Event,
    state::{DataSummary, Status},
    version::{Relation, relation},
};

use super::words;
use crate::cli::Cli;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// [I1] A first install: one button, «Options» beside it.
    Welcome,
    /// [I2] Folder and the three choices.
    Options,
    /// [I3] BoltTorrent is open: close it and go on.
    Ask,
    /// [I3·, I4, M3, U2] A run: closing BoltTorrent, then the progress.
    Progress,
    /// [I4b] «Stop the installation?» while the files are copied.
    Stop,
    /// [I5, I5u, M4] Installed, updated, repaired.
    Done,
    /// [M1, M1u, M2] Installed: what is in place, the switches, repair, uninstall; an update on top.
    Maintenance,
    /// [U1] «Uninstall BoltTorrent?»: what goes, what stays.
    Uninstall,
    /// [U3]
    Removed,
    /// [E1–E7]
    Problem,
}

/// The switches: desktop shortcut, start with Windows, `.torrent` and magnet (one switch for the
/// two, as on the concept).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    Desktop,
    Autostart,
    Assoc,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// [E1] BoltTorrent did not quit.
    Running,
    /// [E2] Not enough room (`writing`: the disk filled up during the copy).
    Space {
        need: u64,
        free: u64,
        drive: Option<String>,
        writing: bool,
    },
    /// [E8] Another setup is at work.
    Busy,
    /// [E3c] A first install into a folder with files of something else.
    Foreign { path: PathBuf },
    /// [E3] Another program holds a file.
    Locked { file: String },
    /// [E3b] Windows refused to write there.
    Access { path: PathBuf },
    /// [E4]
    Newer { installed: String, ours: String },
    /// [E5] (`bare`: a build of the setup without its files)
    Damaged { bare: bool },
    /// [E6] A step failed; everything was put back.
    Failed { text: String },
    /// [E7]
    NotInstalled,
}

impl Problem {
    /// None for «Stop» (no problem: the window goes back).
    pub fn of(e: &SetupError) -> Option<Problem> {
        Some(match e {
            SetupError::AppRunning { .. } => Problem::Running,
            SetupError::Busy => Problem::Busy,
            SetupError::Foreign { dir } => Problem::Foreign { path: dir.clone() },
            SetupError::NoSpace { need, free, dir } => Problem::Space {
                need: *need,
                free: *free,
                drive: words::drive(dir),
                writing: *need == 0,
            },
            SetupError::Locked { path } => Problem::Locked {
                file: path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string()),
            },
            SetupError::Access { path } => Problem::Access { path: path.clone() },
            SetupError::Newer { installed, ours } => Problem::Newer {
                installed: installed.clone(),
                ours: ours.clone(),
            },
            SetupError::Damaged { .. } => Problem::Damaged { bare: false },
            SetupError::NoPayload => Problem::Damaged { bare: true },
            SetupError::NotInstalled => Problem::NotInstalled,
            SetupError::Cancelled => return None,
            SetupError::Disk { path, source } => Problem::Failed {
                text: Lf!(
                    "Couldn't write {file}: {why}",
                    "Не получилось записать {file}: {why}",
                    file = path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string()),
                    why = words::reason(source),
                ),
            },
            SetupError::Registry { what, source } => Problem::Failed {
                text: Lf!(
                    "Couldn't change “{what}”: {why}",
                    "Не получилось изменить «{what}»: {why}",
                    why = words::reason(source),
                ),
            },
            SetupError::Shortcut { path, source } => {
                let start = path
                    .parent()
                    .and_then(|d| d.file_name())
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("Programs"));
                Problem::Failed {
                    text: format!(
                        "{}: {}",
                        if start {
                            L(
                                "Couldn't write the Start menu shortcut",
                                "Не получилось записать ярлык в меню «Пуск»",
                            )
                        } else {
                            L(
                                "Couldn't write the desktop shortcut",
                                "Не получилось записать ярлык на рабочем столе",
                            )
                        },
                        words::reason(source)
                    ),
                }
            }
            SetupError::Other(text) => Problem::Failed { text: text.clone() },
        })
    }
}

/// A run's progress. The bar is honest (flows I4): checking the setup's own files and unpacking
/// fill 0–85 %, the rest is an equal share for each entry in Windows.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// 0..1 of the whole run.
    pub fraction: f32,
    /// The step running now.
    pub step: Option<Step>,
    /// The steps done (uninstall ticks its rows off with them).
    pub done: Vec<Step>,
    pub checking: bool,
    /// Unpacked bytes, of all.
    pub bytes: (u64, u64),
    pub undoing: bool,
    total: usize,
    stage_at: Option<usize>,
}

/// Where the parts of the bar end.
const CHECKED: f32 = 0.35;
const COPIED: f32 = 0.85;

impl Progress {
    /// The files are copied: «Stop» can no longer win over finishing.
    pub fn copied(&self) -> bool {
        self.fraction >= COPIED - 1e-4
    }
}

#[derive(Clone, Debug)]
pub struct State {
    pub screen: Screen,
    /// The options being edited (Options, the maintenance switches).
    pub options: Options,
    /// The options as Windows has them now.
    pub current: Options,
    /// Where it installs (or is installed).
    pub dir: PathBuf,
    /// `%LOCALAPPDATA%\Programs\BoltTorrent`, for «Use the default folder».
    pub default_dir: PathBuf,
    pub delete_data: bool,
    pub installed: Option<String>,
    /// This setup's version (none: it carries no files).
    pub ours: Option<String>,
    /// yyyymmdd of the first install.
    pub installed_on: Option<String>,
    /// The unpacked size of this setup's files.
    pub size: u64,
    /// The size of the installed program.
    pub installed_size: u64,
    /// Free bytes where it would install.
    pub free: Option<u64>,
    pub data: Option<DataSummary>,
    /// The folder of the list when `config.toml` names one of its own: it always stays.
    pub data_elsewhere: Option<PathBuf>,
    pub status: Option<Status>,
    /// The program that opens .torrent now (not BoltTorrent).
    pub opener: Option<String>,
    /// The program uninstall gives .torrent and magnet back to.
    pub previous: Option<String>,
    /// A BoltTorrent runs from the install folder now.
    pub open: bool,
    /// It ran when the run began, or when the first try of it did: it is started again after the
    /// update, and after a failed one.
    pub was_open: bool,
    /// The run installs over an installed BoltTorrent (an update).
    pub upgrade: bool,
    /// What the Ask screen goes on with.
    pub pending: Action,
    /// The list and settings left for the Recycle Bin (U3 says where they are).
    pub data_gone: bool,
    /// Where Cancel, Back and Close go.
    pub back: Screen,
    /// Where the run began («Stop» goes back there).
    pub origin: Screen,
    pub action: Action,
    pub progress: Progress,
    pub problem: Option<Problem>,
    /// Things worth knowing after a run (a file left for the next sign-in).
    pub notes: Vec<String>,
    pub data_dir: PathBuf,
    /// The installed app, to start it.
    pub app: Option<PathBuf>,
    /// «Saved» on the maintenance page after a change.
    pub flash: bool,
    /// Windows kept .torrent with another program after the install (I5's note).
    pub assoc_kept: Option<String>,
    /// What a repair put back.
    pub replaced: usize,
    /// What a repair found missing before it ran: the Start menu shortcut, the Apps entry.
    pub fixed: (bool, bool),
    /// BoltTorrent was started again after the update or repair.
    pub relaunched: bool,
    /// When the screen last changed (the step fades in).
    pub changed_at: Option<Instant>,
    /// Lines for the log («Open log»).
    pub log: Vec<String>,
}

impl State {
    pub fn blank(dir: PathBuf, data_dir: PathBuf) -> State {
        State {
            screen: Screen::Welcome,
            options: Options::default(),
            current: Options::default(),
            default_dir: dir.clone(),
            dir,
            delete_data: false,
            installed: None,
            ours: None,
            installed_on: None,
            size: 0,
            installed_size: 0,
            free: None,
            data: None,
            data_elsewhere: None,
            status: None,
            opener: None,
            previous: None,
            open: false,
            was_open: false,
            upgrade: false,
            pending: Action::Install,
            data_gone: false,
            back: Screen::Welcome,
            origin: Screen::Welcome,
            action: Action::Install,
            progress: Progress::default(),
            problem: None,
            notes: Vec::new(),
            data_dir,
            app: None,
            flash: false,
            assoc_kept: None,
            replaced: 0,
            fixed: (false, false),
            relaunched: false,
            changed_at: None,
            log: Vec::new(),
        }
    }

    /// The first screen for what was found and what the command line asked (flows, «Как
    /// открывается окно»).
    pub fn first_screen(&mut self, cli: &Cli, is_installed: bool, payload_error: Option<&SetupError>, built: (Option<u64>, Option<u64>)) {
        let ours = self.ours.clone();
        self.screen = match cli.action {
            Some(Action::Uninstall) if is_installed => {
                self.back = Screen::Uninstall;
                Screen::Uninstall
            }
            Some(Action::Uninstall | Action::Modify | Action::Repair) if !is_installed => {
                self.problem = Some(Problem::NotInstalled);
                Screen::Problem
            }
            _ if ours.is_none() && !is_installed => {
                self.problem = Some(
                    payload_error
                        .and_then(Problem::of)
                        .unwrap_or(Problem::Damaged { bare: true }),
                );
                Screen::Problem
            }
            _ if !is_installed => Screen::Welcome,
            _ => {
                let rel = ours.as_deref().map(|o| {
                    relation(self.installed.as_deref().map(|v| (v, built.0)), (o, built.1))
                });
                match rel {
                    Some(Relation::Newer) => {
                        self.problem = Some(Problem::Newer {
                            installed: self.installed.clone().unwrap_or_default(),
                            ours: ours.unwrap_or_default(),
                        });
                        Screen::Problem
                    }
                    _ => Screen::Maintenance,
                }
            }
        };
        if self.screen != Screen::Uninstall {
            self.back = self.screen;
        }
    }

    /// An update is on offer: this setup carries another build than the installed one.
    pub fn update(&self) -> bool {
        match (&self.installed, &self.ours) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(i), Some(o)) => i != o,
        }
    }

    pub fn go(&mut self, screen: Screen) {
        if self.screen != screen {
            self.screen = screen;
            self.changed_at = Some(Instant::now());
        }
    }

    pub fn is_on(&self, o: Opt) -> bool {
        let x = &self.options;
        match o {
            Opt::Desktop => x.desktop_shortcut,
            Opt::Autostart => x.autostart,
            Opt::Assoc => x.torrent || x.magnet,
        }
    }

    pub fn toggle(&mut self, o: Opt) {
        let on = !self.is_on(o);
        let x = &mut self.options;
        match o {
            Opt::Desktop => x.desktop_shortcut = on,
            Opt::Autostart => x.autostart = on,
            Opt::Assoc => {
                x.torrent = on;
                x.magnet = on;
            }
        }
        self.flash = false;
    }

    /// The maintenance switches differ from what Windows has.
    pub fn dirty(&self) -> bool {
        self.options != self.current
    }

    /// A run starts.
    pub fn begin(&mut self, action: Action) {
        self.action = action;
        self.upgrade = self.installed.is_some();
        self.origin = self.screen;
        self.problem = None;
        self.notes.clear();
        self.flash = false;
        self.assoc_kept = None;
        self.relaunched = false;
        self.progress = Progress::default();
        self.log.push(format!("== {action:?}"));
        // a change of options is applied in a fraction of a second, on the page itself (M2)
        if action != Action::Modify {
            self.go(Screen::Progress);
        }
    }

    /// A progress event of the engine.
    pub fn event(&mut self, e: Event) {
        let p = &mut self.progress;
        let files = matches!(self.action, Action::Install | Action::Repair);
        match e {
            Event::Checking { done, total } => {
                p.checking = true;
                if files {
                    p.fraction = p.fraction.max(CHECKED * ratio(done, total));
                }
            }
            Event::Begin { total } => {
                p.total = total.max(1);
                p.checking = false;
                if files {
                    p.fraction = p.fraction.max(CHECKED);
                }
            }
            Event::Step { index, step } => {
                if let Some(prev) = p.step.replace(step) {
                    p.done.push(prev);
                }
                self.log.push(format!("[{index}] {}", step.label()));
                if step == Step::StageFiles {
                    p.stage_at = Some(index);
                }
                p.fraction = p.fraction.max(match (files, p.stage_at) {
                    (true, Some(at)) if index > at => {
                        let rest = (p.total - at - 1).max(1) as f32;
                        COPIED + (1. - COPIED) * (index - at - 1) as f32 / rest
                    }
                    (true, _) => CHECKED,
                    (false, _) => index as f32 / p.total.max(1) as f32,
                });
            }
            Event::Bytes { done, total } => {
                p.bytes = (done, total);
                p.fraction = p
                    .fraction
                    .max(CHECKED + (COPIED - CHECKED) * ratio(done, total));
            }
            Event::Note(n) => {
                self.log.push(format!("  ! {n}"));
                self.notes.push(n);
            }
            Event::Undoing => {
                p.undoing = true;
                self.log.push("  putting everything back".into());
            }
        }
    }

    /// A run ended well.
    pub fn finished(&mut self, notes: Vec<String>) {
        if let Some(last) = self.progress.step.take() {
            self.progress.done.push(last);
        }
        self.progress.fraction = 1.;
        for n in notes {
            if !self.notes.contains(&n) {
                self.notes.push(n);
            }
        }
        self.log.push("== done".into());
        match self.action {
            Action::Uninstall => self.go(Screen::Removed),
            Action::Modify => {
                self.flash = true;
                self.go(Screen::Maintenance);
            }
            Action::Install | Action::Repair => self.go(Screen::Done),
        }
    }

    pub fn failed(&mut self, e: &SetupError) {
        self.log.push(format!("== {e}"));
        match Problem::of(e) {
            Some(p) => {
                self.problem = Some(p);
                self.go(Screen::Problem);
            }
            // «Stop»: everything was put back; the window goes back where the run began, the
            // choices as they were
            None => {
                let to = self.origin;
                self.go(to);
            }
        }
    }

    /// The window's title names the step (screen readers read it): «BoltTorrent Setup — Options».
    pub fn step_name(&self) -> &'static str {
        match self.screen {
            Screen::Welcome => L("Install", "Установка"),
            Screen::Options => L("Options", "Параметры"),
            Screen::Ask => L("BoltTorrent is open", "BoltTorrent открыт"),
            Screen::Progress | Screen::Stop => match self.action {
                Action::Install if self.upgrade => L("Updating", "Обновление"),
                Action::Install => L("Installing", "Установка идёт"),
                Action::Repair => L("Repairing", "Восстановление"),
                Action::Modify => L("Options", "Параметры"),
                Action::Uninstall => L("Uninstalling", "Удаление"),
            },
            Screen::Done => L("Done", "Готово"),
            Screen::Maintenance => L("Maintenance", "Обслуживание"),
            Screen::Uninstall => L("Uninstall", "Удаление"),
            Screen::Removed => L("Uninstalled", "Удалено"),
            Screen::Problem => L("Problem", "Ошибка"),
        }
    }
}

fn ratio(done: u64, total: u64) -> f32 {
    if total == 0 {
        0.
    } else {
        (done as f64 / total as f64).clamp(0., 1.) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install_state() -> State {
        let mut s = State::blank(PathBuf::from("C:\\P\\BoltTorrent"), PathBuf::from("C:\\D"));
        s.begin(Action::Install);
        s
    }

    #[test]
    fn the_bar_is_honest() {
        let mut s = install_state();
        s.event(Event::Checking { done: 50, total: 100 });
        assert!((s.progress.fraction - CHECKED / 2.).abs() < 1e-4);
        s.event(Event::Begin { total: 9 });
        s.event(Event::Step { index: 0, step: Step::CheckSpace });
        s.event(Event::Step { index: 1, step: Step::StageFiles });
        s.event(Event::Bytes { done: 50, total: 100 });
        assert!((s.progress.fraction - 0.6).abs() < 1e-4);
        assert!(!s.progress.copied());
        s.event(Event::Bytes { done: 100, total: 100 });
        assert!(s.progress.copied());
        // 7 steps after the files share 85..100
        s.event(Event::Step { index: 2, step: Step::PlaceFiles });
        assert!((s.progress.fraction - COPIED).abs() < 1e-4);
        s.event(Event::Step { index: 8, step: Step::Cleanup });
        assert!(s.progress.fraction > 0.97 && s.progress.fraction <= 1.);
        assert_eq!(s.progress.done.len(), 3);
        s.finished(vec![]);
        assert_eq!(s.screen, Screen::Done);
        assert_eq!(s.progress.fraction, 1.);
    }

    #[test]
    fn stop_goes_back_where_it_began_and_problems_have_their_screen() {
        let mut s = State::blank(PathBuf::from("C:\\P\\BoltTorrent"), PathBuf::from("C:\\D"));
        s.go(Screen::Options);
        s.begin(Action::Install);
        assert_eq!(s.screen, Screen::Progress);
        s.failed(&SetupError::Cancelled);
        assert_eq!(s.screen, Screen::Options);
        assert!(s.problem.is_none());
        s.begin(Action::Install);
        s.failed(&SetupError::NoSpace {
            need: 10,
            free: 1,
            dir: PathBuf::from("D:\\x"),
        });
        assert_eq!(s.screen, Screen::Problem);
        assert_eq!(
            s.problem,
            Some(Problem::Space {
                need: 10,
                free: 1,
                drive: Some("D:".into()),
                writing: false
            })
        );
    }

    #[test]
    fn one_switch_for_torrent_and_magnet() {
        let mut s = State::blank(PathBuf::from("C:\\P"), PathBuf::from("C:\\D"));
        s.options.torrent = true;
        s.options.magnet = false;
        assert!(s.is_on(Opt::Assoc));
        s.toggle(Opt::Assoc);
        assert!(!s.options.torrent && !s.options.magnet);
        s.toggle(Opt::Assoc);
        assert!(s.options.torrent && s.options.magnet);
    }
}
