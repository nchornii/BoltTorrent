//! What a run will do, as a list of steps decided before anything changes: install (fresh or
//! over an older version), repair, change options, uninstall.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use bolttorrent_winint::Assoc;

use crate::{
    error::SetupError,
    i18n::L,
    payload::Payload,
    run::ours,
    state::{
        APP_EXE, CLASSIC_EXE, DOCS, Installed, LEGACY_UNINSTALL, OLD_ICON_LICENCE, Options, RECORD,
        current_options,
    },
    sys::System,
    version::{Relation, relation},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A first install, or an update over an older (or another) build.
    Install,
    /// Puts back the installed files from this setup and the setup's own pieces in Windows.
    Repair,
    /// Changes the options only.
    Modify,
    Uninstall,
}

/// `Request::close_wait` of a run the user started; an update from the app waits longer.
pub const CLOSE_WAIT: Duration = Duration::from_secs(30);
pub const CLOSE_WAIT_UPDATE: Duration = Duration::from_secs(180);
/// `Request::leave_wait` of an update: the app started it and quits by itself.
pub const LEAVE_WAIT_UPDATE: Duration = Duration::from_secs(60);
/// `Request::turn_wait` of a run without a window; the window says at once that another one works.
pub const TURN_WAIT_QUIET: Duration = Duration::from_secs(600);

#[derive(Clone, Debug)]
pub struct Request {
    pub action: Action,
    /// The options wanted (install, modify). Repair keeps what Windows has.
    pub options: Options,
    /// Uninstall: move the user's list and settings to the Recycle Bin too.
    pub delete_data: bool,
    /// Install even when the installed BoltTorrent is newer.
    pub force_downgrade: bool,
    /// Stop a BoltTorrent that does not quit when asked.
    pub force_close: bool,
    /// How long an open BoltTorrent may take to quit once asked: its trackers are told it leaves.
    pub close_wait: Duration,
    /// How long an open BoltTorrent is left to close by itself before it is asked to (an update
    /// from the app; zero: it is asked at once).
    pub leave_wait: Duration,
    /// Unpack the files while the open BoltTorrent still runs, and only then have it closed: an
    /// update from the app. It is away for a second instead of three, and when there is no room
    /// or the setup is damaged it need not close at all.
    pub unpack_first: bool,
    /// How long to wait for another setup that is at work.
    pub turn_wait: Duration,
    /// Another folder for a first install.
    pub dir: Option<PathBuf>,
    /// Set from another thread (the window's «Stop») to stop an install, repair or change: the
    /// run stops before its next step, or in the middle of unpacking, and puts back what it did
    /// (`SetupError::Cancelled`). Uninstall does not stop half way.
    pub cancel: Option<Arc<AtomicBool>>,
}

impl Request {
    pub fn new(action: Action, options: Options) -> Self {
        Request {
            action,
            options,
            delete_data: false,
            force_downgrade: false,
            force_close: false,
            close_wait: CLOSE_WAIT,
            leave_wait: Duration::ZERO,
            unpack_first: false,
            turn_wait: Duration::ZERO,
            dir: None,
            cancel: None,
        }
    }

    /// Whether «Stop» was pressed (never for uninstall).
    pub fn cancelled(&self) -> bool {
        self.action != Action::Uninstall
            && self
                .cancel
                .as_ref()
                .is_some_and(|c| c.load(Ordering::SeqCst))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    CloseApp,
    CheckSpace,
    StageFiles,
    PlaceFiles,
    WriteRecord,
    StartMenu,
    Desktop(bool),
    AppsEntry,
    Autostart(bool),
    Associations(Assoc),
    Cleanup,
    HandBack,
    RemoveAutostart,
    RemoveNotifications,
    RemoveShortcuts,
    RemoveAppsEntry,
    DeleteData,
    RemoveFiles,
}

impl Step {
    /// What the progress page says while the step runs.
    pub fn label(&self) -> &'static str {
        match self {
            Step::CloseApp => L("Closing BoltTorrent", "Закрываем BoltTorrent"),
            Step::CheckSpace => L("Checking disk space", "Проверяем место на диске"),
            Step::StageFiles => L("Unpacking files", "Распаковываем файлы"),
            Step::PlaceFiles => L("Putting files in place", "Раскладываем файлы"),
            Step::WriteRecord => L("Noting what was installed", "Записываем состав установки"),
            Step::StartMenu => L("Start menu shortcut", "Ярлык в меню «Пуск»"),
            Step::Desktop(true) => L("Desktop shortcut", "Ярлык на рабочем столе"),
            Step::Desktop(false) => L(
                "Removing the desktop shortcut",
                "Убираем ярлык с рабочего стола",
            ),
            Step::AppsEntry => L(
                "Entry in Settings › Apps",
                "Запись в «Параметры › Приложения»",
            ),
            Step::Autostart(true) => L("Start with Windows", "Запуск вместе с Windows"),
            Step::Autostart(false) | Step::RemoveAutostart => {
                L("Removing start with Windows", "Убираем запуск вместе с Windows")
            }
            Step::Associations(_) => L(
                ".torrent files and magnet links",
                "Файлы .torrent и magnet-ссылки",
            ),
            Step::Cleanup => L("Tidying up", "Убираем временные файлы"),
            Step::HandBack => L(
                "Giving .torrent and magnet back",
                "Возвращаем .torrent и magnet прежней программе",
            ),
            Step::RemoveNotifications => L(
                "Removing the notification sender",
                "Убираем отправителя уведомлений",
            ),
            Step::RemoveShortcuts => L("Removing shortcuts", "Убираем ярлыки"),
            Step::RemoveAppsEntry => L(
                "Removing the entry in Settings › Apps",
                "Убираем запись из «Параметров»",
            ),
            Step::DeleteData => L(
                "Moving your list and settings to the Recycle Bin",
                "Переносим список и настройки в Корзину",
            ),
            Step::RemoveFiles => L("Removing files", "Удаляем файлы"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub action: Action,
    pub dir: PathBuf,
    /// No install folder with files yet: the files are unpacked next to it and the folder is
    /// renamed into place at the end, so a failed install leaves no half folder.
    pub fresh: bool,
    pub steps: Vec<Step>,
    /// How the installed version stands to this setup's (install, repair).
    pub relation: Option<Relation>,
    /// The version this run installs.
    pub version: Option<String>,
    /// The options after the run.
    pub options: Options,
}

/// Whether `dir` has no BoltTorrent but files of somebody else, one of them under a name this setup
/// writes or cleans up (`LICENSE`, `uninstall.ps1` in a folder of sources). Files with other names
/// are no reason to refuse: uninstall leaves them behind too.
fn has_files_of_others(sys: &System, dir: &Path, p: &Payload) -> bool {
    let names: Vec<String> = sys
        .fs
        .list(dir)
        .unwrap_or_default()
        .iter()
        .filter_map(|f| f.file_name())
        .map(|n| n.to_string_lossy().to_lowercase())
        .collect();
    let has = |name: &str| names.contains(&name.to_lowercase());
    if has(APP_EXE) || has(CLASSIC_EXE) || has(RECORD) {
        return false;
    }
    let written = p.manifest.files.iter().map(|f| f.name.as_str());
    let removed = DOCS.iter().copied().chain([LEGACY_UNINSTALL, OLD_ICON_LICENCE]);
    names.iter().any(|n| !ours(n, None)) && written.chain(removed).any(has)
}

/// The plan for `req`, or why there can be none.
pub fn make(
    sys: &System,
    installed: Option<&Installed>,
    payload: Option<&Payload>,
    req: &Request,
) -> Result<Plan, SetupError> {
    let current = installed.map(|i| current_options(sys, i));
    match req.action {
        Action::Install | Action::Repair => {
            let p = payload.ok_or(SetupError::NoPayload)?;
            if req.action == Action::Repair && installed.is_none() {
                return Err(SetupError::NotInstalled);
            }
            let ours = (p.manifest.version.as_str(), p.manifest.built);
            let rel = installed.map(|i| {
                relation(i.version.as_deref().map(|v| (v, i.built)), ours)
            });
            if rel == Some(Relation::Newer) && !req.force_downgrade {
                return Err(SetupError::Newer {
                    installed: installed
                        .and_then(|i| i.version.clone())
                        .unwrap_or_default(),
                    ours: p.manifest.version.clone(),
                });
            }
            let dir = installed
                .map(|i| i.dir.clone())
                .or_else(|| req.dir.clone())
                .unwrap_or_else(|| sys.paths.install.clone());
            let fresh = sys.fs.list(&dir).map(|l| l.is_empty()).unwrap_or(true);
            if installed.is_none() && !fresh && has_files_of_others(sys, &dir, p) {
                return Err(SetupError::Foreign { dir });
            }
            let repair = req.action == Action::Repair;
            // Repair keeps the options as Windows has them; an update gets what was asked,
            // which the window and the command line fill in from the current state.
            let options = match (repair, current) {
                (true, Some(c)) => c,
                _ => req.options,
            };
            let before = current.unwrap_or(Options {
                desktop_shortcut: false,
                autostart: false,
                torrent: false,
                magnet: false,
            });
            let mut steps = Vec::new();
            let close = installed.is_some() || !fresh;
            if close && !req.unpack_first {
                steps.push(Step::CloseApp);
            }
            steps.extend([Step::CheckSpace, Step::StageFiles]);
            if close && req.unpack_first {
                steps.push(Step::CloseApp);
            }
            steps.extend([Step::PlaceFiles, Step::WriteRecord, Step::StartMenu]);
            if options.desktop_shortcut {
                steps.push(Step::Desktop(true));
            } else if before.desktop_shortcut {
                steps.push(Step::Desktop(false));
            }
            steps.push(Step::AppsEntry);
            // the Run entry and the handlers change only when asked to, or are written again
            // by a repair (which puts the paths right)
            if options.autostart != before.autostart || (repair && options.autostart) {
                steps.push(Step::Autostart(options.autostart));
            }
            if options.assoc() != before.assoc()
                || (repair && (options.torrent || options.magnet))
            {
                steps.push(Step::Associations(options.assoc()));
            }
            steps.push(Step::Cleanup);
            Ok(Plan {
                action: req.action,
                dir,
                fresh,
                steps,
                relation: rel,
                version: Some(p.manifest.version.clone()),
                options,
            })
        }
        Action::Modify => {
            let inst = installed.ok_or(SetupError::NotInstalled)?;
            let before = current.unwrap_or_default();
            let o = req.options;
            let mut steps = Vec::new();
            if o.desktop_shortcut != before.desktop_shortcut {
                steps.push(Step::Desktop(o.desktop_shortcut));
            }
            if o.autostart != before.autostart {
                steps.push(Step::Autostart(o.autostart));
            }
            if o.assoc() != before.assoc() {
                steps.push(Step::Associations(o.assoc()));
            }
            if !steps.is_empty() {
                if inst.record.is_some() {
                    steps.push(Step::WriteRecord);
                }
                steps.push(Step::Cleanup);
            }
            Ok(Plan {
                action: Action::Modify,
                dir: inst.dir.clone(),
                fresh: false,
                steps,
                relation: None,
                version: inst.version.clone(),
                options: o,
            })
        }
        Action::Uninstall => {
            let inst = installed.ok_or(SetupError::NotInstalled)?;
            let mut steps = vec![
                Step::CloseApp,
                Step::HandBack,
                Step::RemoveAutostart,
                Step::RemoveNotifications,
                Step::RemoveShortcuts,
                Step::RemoveAppsEntry,
            ];
            if req.delete_data {
                steps.push(Step::DeleteData);
            }
            steps.push(Step::RemoveFiles);
            Ok(Plan {
                action: Action::Uninstall,
                dir: inst.dir.clone(),
                fresh: false,
                steps,
                relation: None,
                version: inst.version.clone(),
                options: current.unwrap_or_default(),
            })
        }
    }
}
