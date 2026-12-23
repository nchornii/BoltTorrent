//! Whether two paths lead to one file or one folder. The paths alone do not say it: a letter in
//! another case, a link, a junction, a drive letter for a folder or for a share are all other names
//! of the same place. What is copied from one to the other and then deleted would be gone.

use super::*;

/// How a drive tells its files and folders apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileId {
    pub(crate) volume: u64,
    pub(crate) id: u64,
    /// False on FAT, exFAT and network drives, where the number can change when the file is renamed
    /// or the drive is connected again.
    pub(crate) lasting: bool,
}

impl FileId {
    pub(crate) fn of(file: &File) -> std::io::Result<Self> {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::{
                BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
                GetVolumeInformationByHandleW,
            };
            /// winnt.h: the numbers of files are lasting enough to open files by them.
            const FILE_SUPPORTS_OPEN_BY_FILE_ID: u32 = 0x0100_0000;
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            // SAFETY: the File owns the live handle and info is writable throughout the call.
            if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut flags = 0;
            // SAFETY: the handle is live, `flags` is writable, the rest is not asked for.
            let known = unsafe {
                GetVolumeInformationByHandleW(
                    file.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut flags,
                    std::ptr::null_mut(),
                    0,
                )
            } != 0;
            Ok(Self {
                volume: u64::from(info.dwVolumeSerialNumber),
                id: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
                lasting: known && flags & FILE_SUPPORTS_OPEN_BY_FILE_ID != 0,
            })
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let meta = file.metadata()?;
            Ok(Self { volume: meta.dev(), id: meta.ino(), lasting: true })
        }
    }

    /// Of what the path leads to, a file or a folder.
    fn at(path: &Path) -> std::io::Result<Self> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
            // Without this flag a folder cannot be opened. Nothing of it is read.
            options.access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
        }
        Self::of(&options.open(path)?)
    }

    fn is(&self, other: &Self) -> bool {
        self.id != 0 && self.volume == other.volume && self.id == other.id
    }
}

/// Both paths lead to one file, two hard links to it included. False as well when one of them leads to
/// none.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    matches!((FileId::at(a), FileId::at(b)), (Ok(a), Ok(b)) if a.is(&b))
}

/// Both paths lead to one folder. A drive that gives no lasting numbers is asked another way: what is
/// made in the one is seen in the other. An error: it cannot be told.
pub(crate) fn same_folder(a: &Path, b: &Path) -> std::io::Result<bool> {
    if a == b {
        return Ok(true);
    }
    let of = |path: &Path| match FileId::at(path) {
        Ok(id) => Ok(Some(id)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let (Some(first), Some(second)) = (of(a)?, of(b)?) else {
        return Ok(false);
    };
    if first.is(&second) {
        return Ok(true);
    }
    if first.lasting && second.lasting && first.volume == second.volume {
        return Ok(false);
    }
    let probe = tempfile::Builder::new().prefix(".bolttorrent-").tempfile_in(b)?;
    let name = probe.path().file_name().unwrap_or_default();
    Ok(std::fs::symlink_metadata(a.join(name)).is_ok())
}

/// The new file `made` takes the name `to`, in the place of what is there. Never over `from`, which it
/// was made of, whatever the two paths say.
pub(crate) fn put_in_place(made: &Path, to: &Path, from: &Path) -> anyhow::Result<()> {
    let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    // `made` lies beside `to`. Seen beside `from` too, the folders are one.
    let is_beside = std::fs::symlink_metadata(from.with_file_name(made.file_name().unwrap_or_default())).is_ok();
    ensure!(
        !same_file(from, to) && !(is_beside && name(from) == name(to)),
        "{} and {} are one file",
        from.display(),
        to.display()
    );
    std::fs::rename(made, to)?;
    Ok(())
}

/// For tests: another name for the folder `to`, a junction (Windows asks no rights for one) or a link.
#[cfg(test)]
pub(crate) fn link_folder(at: &Path, to: &Path) {
    #[cfg(windows)]
    {
        let mut make = std::process::Command::new("cmd");
        let done = make.args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap();
        assert!(done.status.success(), "{done:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_place_by_two_names() {
        let dir = tempfile::tempdir().unwrap();
        let (one, other) = (dir.path().join("Parts"), dir.path().join("Other"));
        for folder in [&one, &other] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("1.part"), b"ends").unwrap();
        }
        let linked = dir.path().join("Linked");
        link_folder(&linked, &one);
        let mut names = vec![linked, one.join("..").join("Parts")];
        if cfg!(any(windows, target_os = "macos")) {
            names.push(dir.path().join("PARTS"));
        }
        for name in names {
            assert!(same_folder(&one, &name).unwrap(), "{}", name.display());
            assert!(!same_folder(&other, &name).unwrap(), "{}", name.display());
            let (from, to) = (one.join("1.part"), name.join("1.part"));
            assert!(same_file(&from, &to));
            let made = name.join("1.part.new");
            std::fs::write(&made, b"new").unwrap();
            assert!(put_in_place(&made, &to, &from).is_err());
            assert_eq!(std::fs::read(&from).unwrap(), b"ends");
            put_in_place(&made, &to, &other.join("1.part")).unwrap();
            assert_eq!(std::fs::read(&from).unwrap(), b"new");
            std::fs::write(&from, b"ends").unwrap();
        }
        assert!(!same_folder(&one, &dir.path().join("none")).unwrap());
        assert!(!same_file(&one.join("1.part"), &one.join("none")));
        // The answer of a drive without numbers leaves nothing behind.
        assert_eq!(std::fs::read_dir(&one).unwrap().count(), 1);
    }
}
