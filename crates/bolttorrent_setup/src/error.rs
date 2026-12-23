//! What can go wrong, in words for the window and as exit codes for `--quiet`.

use std::{io, path::PathBuf};

use crate::i18n::{L, Lf, size};

#[derive(Debug)]
pub enum SetupError {
    /// BoltTorrent is still running from the install folder and did not quit when asked.
    AppRunning { names: Vec<String> },
    /// Another setup is at work on the same install.
    Busy,
    /// The folder picked for a first install holds files of something else.
    Foreign { dir: PathBuf },
    /// Another program holds a file the setup has to replace or delete.
    Locked { path: PathBuf },
    /// Not enough free space for the files.
    NoSpace { need: u64, free: u64, dir: PathBuf },
    /// Windows refused access (a folder that needs administrator rights, a read-only file).
    Access { path: PathBuf },
    /// Any other file error: a full disk while writing, a broken drive.
    Disk { path: PathBuf, source: io::Error },
    /// A newer BoltTorrent is installed; installing this one would go back.
    Newer { installed: String, ours: String },
    /// The files inside this setup are damaged (a broken download).
    Damaged { reason: String },
    /// This setup carries no files (a bare build of the setup without its payload).
    NoPayload,
    /// Repair, change or uninstall with nothing installed.
    NotInstalled,
    Registry { what: String, source: io::Error },
    Shortcut { path: PathBuf, source: io::Error },
    Cancelled,
    Other(String),
}

/// `--quiet` exit codes.
pub mod code {
    pub const OK: i32 = 0;
    pub const FAILED: i32 = 1;
    pub const USAGE: i32 = 2;
    pub const APP_RUNNING: i32 = 3;
    pub const NEWER_INSTALLED: i32 = 4;
    pub const DAMAGED: i32 = 5;
    pub const DISK: i32 = 6;
    pub const NOT_INSTALLED: i32 = 7;
    pub const LOCKED: i32 = 8;
    pub const BUSY: i32 = 9;
    pub const CANCELLED: i32 = 10;
}

impl SetupError {
    /// A file error, sorted by what Windows said.
    pub fn io(path: impl Into<PathBuf>, e: io::Error) -> Self {
        let path = path.into();
        match e.raw_os_error() {
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION, ERROR_USER_MAPPED_FILE
            Some(32 | 33 | 1224) => SetupError::Locked { path },
            // ERROR_ACCESS_DENIED: also what a running exe gives to a delete
            Some(5) => SetupError::Access { path },
            // ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL
            Some(112 | 39) => SetupError::NoSpace {
                need: 0,
                free: 0,
                dir: path,
            },
            _ => SetupError::Disk { path, source: e },
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            SetupError::AppRunning { .. } => code::APP_RUNNING,
            SetupError::Busy => code::BUSY,
            SetupError::Locked { .. } => code::LOCKED,
            SetupError::NoSpace { .. }
            | SetupError::Access { .. }
            | SetupError::Foreign { .. }
            | SetupError::Disk { .. } => code::DISK,
            SetupError::Newer { .. } => code::NEWER_INSTALLED,
            SetupError::Damaged { .. } | SetupError::NoPayload => code::DAMAGED,
            SetupError::NotInstalled => code::NOT_INSTALLED,
            SetupError::Cancelled => code::CANCELLED,
            SetupError::Registry { .. } | SetupError::Shortcut { .. } | SetupError::Other(_) => {
                code::FAILED
            }
        }
    }

    /// A short heading.
    pub fn title(&self) -> &'static str {
        match self {
            SetupError::AppRunning { .. } => L("BoltTorrent is still open", "BoltTorrent ещё открыт"),
            SetupError::Busy => L(
                "Another BoltTorrent setup is running",
                "Уже работает другая установка BoltTorrent",
            ),
            SetupError::Foreign { .. } => {
                L("This folder has other files", "В\u{a0}этой папке чужие файлы")
            }
            SetupError::Locked { .. } => L("A file is in use", "Файл занят"),
            SetupError::NoSpace { .. } => L("Not enough disk space", "Мало места на диске"),
            SetupError::Access { .. } => L("No access to the folder", "Нет доступа к папке"),
            SetupError::Disk { .. } => L("Could not write the files", "Не удалось записать файлы"),
            SetupError::Newer { .. } => L(
                "A newer BoltTorrent is installed",
                "Уже установлена более новая версия",
            ),
            SetupError::Damaged { .. } | SetupError::NoPayload => {
                L("This setup file is damaged", "Файл установки повреждён")
            }
            SetupError::NotInstalled => L("BoltTorrent is not installed", "BoltTorrent не установлен"),
            SetupError::Registry { .. } => L(
                "Could not change Windows settings",
                "Не удалось изменить настройки Windows",
            ),
            SetupError::Shortcut { .. } => {
                L("Could not make the shortcut", "Не удалось создать ярлык")
            }
            SetupError::Cancelled => L("Cancelled", "Отменено"),
            SetupError::Other(_) => L("Something went wrong", "Что-то пошло не так"),
        }
    }

    /// What happened and what to do, in a sentence or two.
    pub fn message(&self) -> String {
        match self {
            SetupError::AppRunning { names } => Lf!(
                "BoltTorrent did not close when asked. It may be finishing a file move: wait a little and try again. Closing it by force cuts the move short. Still open: {names}.",
                "BoltTorrent не закрылся по просьбе. Возможно, он заканчивает перенос файлов: подождите и\u{a0}повторите. Если закрыть принудительно, перенос прервётся. Открыт: {names}.",
                names = names.join(", "),
            ),
            SetupError::Busy => L(
                "Wait until it has finished and try again.",
                "Подождите, пока она закончит, и\u{a0}повторите.",
            )
            .to_owned(),
            SetupError::Foreign { dir } => Lf!(
                "BoltTorrent would replace some of the files there. Pick another folder instead of {folder}",
                "BoltTorrent заменил\u{a0}бы часть файлов в\u{a0}ней. Выберите другую папку вместо {folder}",
                folder = dir.display(),
            ),
            SetupError::Locked { path } => Lf!(
                "Another program holds this file; close it and try again: {file}",
                "Этот файл держит другая программа; закройте её и повторите: {file}",
                file = path.display(),
            ),
            SetupError::NoSpace { need, free, dir } if *need > 0 => Lf!(
                "Free up space on the disk of {folder} (needed {need}, free {free}).",
                "Освободите место на диске с папкой {folder} (нужно {need}, свободно {free}).",
                folder = dir.display(),
                need = size(*need),
                free = size(*free),
            ),
            SetupError::NoSpace { dir, .. } => Lf!(
                "The disk filled up while writing. Free up space and try again: {folder}",
                "Диск заполнился во время записи. Освободите место и повторите: {folder}",
                folder = dir.display(),
            ),
            SetupError::Access { path } => Lf!(
                "Windows did not let the setup write here. Pick a folder of your own, not one that needs administrator rights: {folder}",
                "Windows не дала записать сюда. Выберите свою папку, а не ту, что требует прав администратора: {folder}",
                folder = path.display(),
            ),
            SetupError::Disk { path, source } => {
                format!("{}: {source}", path.display())
            }
            SetupError::Newer { installed, ours } => Lf!(
                "Installed: {installed}. This setup carries {ours}. Installing it would replace the newer one with an older one.",
                "Установлена: {installed}. В этом файле {ours}. Установка заменит новую версию старой.",
            ),
            SetupError::Damaged { reason } => Lf!(
                "Download the setup again: the files inside it do not match their checksum, so nothing was installed. ({reason})",
                "Скачайте установщик заново: файлы внутри не сходятся с контрольной суммой, поэтому ничего не установлено. ({reason})",
            ),
            SetupError::NoPayload => L(
                "This copy of the setup carries no BoltTorrent files. Use bolttorrent-setup.exe from the release.",
                "В этой копии установщика нет файлов BoltTorrent. Возьмите bolttorrent-setup.exe из выпуска.",
            )
            .to_owned(),
            SetupError::NotInstalled => L(
                "There is nothing to repair, change or remove.",
                "Нечего исправлять, менять или удалять.",
            )
            .to_owned(),
            SetupError::Registry { what, source } => format!("{what}: {source}"),
            SetupError::Shortcut { path, source } => format!("{}: {source}", path.display()),
            SetupError::Cancelled => String::new(),
            SetupError::Other(text) => text.clone(),
        }
    }
}

impl std::fmt::Display for SetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let m = self.message();
        if m.is_empty() {
            write!(f, "{}", self.title())
        } else {
            write!(f, "{}: {m}", self.title())
        }
    }
}

impl std::error::Error for SetupError {}
