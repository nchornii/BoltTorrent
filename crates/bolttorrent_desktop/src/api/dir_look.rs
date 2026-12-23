//! A folder looked at before anything is put into it (`Backend::look_at_dir`): is it there, does
//! its drive answer, how much is free, can a file be made in it. Waits for the drive, so never on
//! the window's thread.

use std::{
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirLook {
    /// The drive of the folder answers; false for a stick that was pulled out, a network share
    /// that is away.
    pub drive: bool,
    /// The folder itself is there. One that is not is made by the first download.
    pub there: bool,
    /// Bytes free on its drive.
    pub free: Option<u64>,
    /// Files can be made in it. None: it was not asked, or the folder is not there yet.
    pub writable: Option<bool>,
}

/// What the disk says of `path`. `probe`: also whether files can be made in it, by making one.
pub fn look(path: &Path, probe: bool) -> DirLook {
    let there = path.is_dir();
    let drive = there || drive_of(path).is_none_or(|d| d.exists());
    DirLook {
        drive,
        there,
        free: drive.then(|| bolttorrent_services::sys::free_space(path)).flatten(),
        writable: (there && probe).then(|| can_write(path)),
    }
}

/// The files in `path`, or the file it is: how many, and how many bytes. What cannot be read is
/// left out; links to elsewhere are not followed. None: there was no end to them within `most` (a
/// whole disk was chosen).
pub fn weigh(path: &Path, most: Duration) -> Option<(u64, u64)> {
    let begun = Instant::now();
    let mut sum = (0, 0);
    let mut left = vec![path.to_owned()];
    while let Some(at) = left.pop() {
        if begun.elapsed() > most {
            return None;
        }
        // The one that was chosen may be a link; those in it lead out of it.
        let meta = if at == path { std::fs::metadata(&at) } else { std::fs::symlink_metadata(&at) };
        match meta {
            Ok(m) if m.is_file() => sum = (sum.0 + 1, sum.1 + m.len()),
            Ok(m) if m.is_dir() => {
                let inside = std::fs::read_dir(&at).into_iter().flatten().flatten();
                left.extend(inside.map(|e| e.path()));
            }
            _ => {}
        }
    }
    Some(sum)
}

/// Where the drive of a folder starts: "E:\", "\\nas\films\", a Mac's "/Volumes/Stick", on Linux
/// where it is mounted. None on the computer's own disk, which is always there.
pub fn drive_of(path: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    match parts.next()? {
        prefix @ Component::Prefix(_) => Some([prefix, Component::RootDir].iter().collect()),
        Component::RootDir if cfg!(target_os = "macos") => {
            let volumes = parts.next().filter(|c| c.as_os_str() == "Volumes")?;
            Some([Component::RootDir, volumes, parts.next()?].iter().collect())
        }
        Component::RootDir if cfg!(target_os = "linux") => {
            Some(bolttorrent_core::disk::volume_root(path)).filter(|root| root != Path::new("/"))
        }
        _ => None,
    }
}

/// Makes a file in `dir` that is gone as it is closed: hidden while it is there, and taken away by
/// Windows itself even if the program falls in between.
fn can_write(dir: &Path) -> bool {
    use std::io::ErrorKind::{AlreadyExists, PermissionDenied, ReadOnlyFilesystem};
    let mut new = std::fs::OpenOptions::new();
    new.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        const HIDDEN: u32 = 0x2;
        const TEMPORARY: u32 = 0x100;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        new.attributes(HIDDEN | TEMPORARY).custom_flags(DELETE_ON_CLOSE);
    }
    let file = dir.join(format!(".bolttorrent-{}.tmp", std::process::id()));
    match new.open(&file) {
        Ok(open) => {
            drop(open);
            #[cfg(not(windows))]
            let _ = std::fs::remove_file(&file);
            true
        }
        Err(e) if e.kind() == AlreadyExists => true,
        // Anything else (a name too long, a drive gone meanwhile) is no word about rights.
        Err(e) => !matches!(e.kind(), PermissionDenied | ReadOnlyFilesystem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_looked_at_and_left_as_it_was() {
        let dir = std::env::temp_dir().join(format!("bolt-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let seen = look(&dir, true);
        assert_eq!((seen.drive, seen.there, seen.writable), (true, true, Some(true)));
        assert!(seen.free.is_some_and(|b| b > 0));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing is left in it");
        assert_eq!(look(&dir, false).writable, None);
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("a/b/one"), "12345").unwrap();
        std::fs::write(dir.join("two"), "123").unwrap();
        let weigh = |at: &Path| weigh(at, Duration::from_secs(20)).unwrap();
        assert_eq!((weigh(&dir), weigh(&dir.join("two"))), ((2, 8), (1, 3)));
        assert_eq!(weigh(&dir.join("nothing")), (0, 0));
        // Not made yet: its drive is there, and nothing was tried in it.
        let new = look(&dir.join("new").join("er"), true);
        assert_eq!((new.drive, new.there, new.writable), (true, false, None));
        assert!(new.free.is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_drive_that_is_not_there() {
        assert_eq!(drive_of(Path::new("E:\\Video\\New")), Some(PathBuf::from("E:\\")));
        assert_eq!(
            drive_of(Path::new("\\\\nas\\films\\New")),
            Some(PathBuf::from("\\\\nas\\films\\"))
        );
        let letters = ('D'..='Z').map(|c| format!("{c}:\\"));
        let Some(free) = letters.rev().find(|d| !Path::new(d).exists()) else {
            return;
        };
        let gone = look(&Path::new(&free).join("Video"), true);
        assert_eq!(gone, DirLook::default());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_volume_that_is_not_there() {
        assert_eq!(
            drive_of(Path::new("/Volumes/Stick/Video")),
            Some(PathBuf::from("/Volumes/Stick"))
        );
        assert_eq!(drive_of(Path::new("/Users/you/Downloads")), None);
        assert_eq!(look(Path::new("/Volumes/No such stick/Video"), true), DirLook::default());
    }
}
