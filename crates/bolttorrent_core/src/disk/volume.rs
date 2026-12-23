//! What is asked of the system about a drive and a file on it: whether it is there, the room, data sent
//! to the drive, a rename that never replaces.

use super::*;

/// The root of the drive `folder` is on, as far as its path tells: `D:\`, `\\server\share\`, a
/// Mac's `/Volumes/<name>`, else `/`; on Linux also a drive of `/etc/fstab`. While it is not there
/// (`volume_is_there`), nothing under it can be said to be missing.
pub fn volume_root(folder: &Path) -> PathBuf {
    use std::path::Component;
    #[cfg(test)]
    if let Some(drive) = MORE_DRIVES.lock().iter().find(|d| folder.starts_with(d)) {
        return drive.clone();
    }
    #[cfg(target_os = "linux")]
    if folder.is_absolute() {
        return crate::mounts::root_of(folder);
    }
    let mut parts = folder.components();
    match parts.next() {
        Some(Component::Prefix(prefix)) => {
            let mut root = PathBuf::from(prefix.as_os_str());
            root.push(std::path::MAIN_SEPARATOR_STR);
            root
        }
        Some(Component::RootDir) => match (parts.next(), parts.next()) {
            (Some(Component::Normal(top)), Some(Component::Normal(name))) if top == "Volumes" => {
                Path::new("/Volumes").join(name)
            }
            _ => PathBuf::from("/"),
        },
        _ => PathBuf::from("."),
    }
}

/// Folders that are drives of their own for a test.
#[cfg(test)]
pub(crate) static MORE_DRIVES: parking_lot::Mutex<Vec<PathBuf>> = parking_lot::Mutex::new(Vec::new());

/// Whether the drive with this root (`volume_root`) is there. On Linux the folder a drive is
/// mounted on stays without it, empty.
pub fn volume_is_there(root: &Path) -> bool {
    #[cfg(target_os = "linux")]
    return crate::mounts::is_there(root);
    #[cfg(not(target_os = "linux"))]
    root.is_dir()
}

/// Issue #32: a file under neither of its names is missing only if the folders above it answer.
/// The nearest one that is there must be a folder, or a link (a junction, a folder a drive is
/// mounted on) that leads to one. A link to a drive that is gone, or a folder that cannot be
/// asked ("access denied"), is an error: the file may well be behind it.
pub(crate) fn ensure_reachable(path: &Path) -> anyhow::Result<()> {
    for dir in path.ancestors().skip(1) {
        match std::fs::symlink_metadata(dir) {
            Ok(m) if m.file_type().is_symlink() => {
                ensure!(
                    std::fs::metadata(dir).is_ok_and(|m| m.is_dir()),
                    "Could not open {}. Is its drive connected?",
                    dir.display()
                );
                return Ok(());
            }
            Ok(m) => {
                ensure!(m.is_dir(), "{} is not a folder", dir.display());
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(e).with_context(|| format!("Could not check {}", dir.display()));
            }
        }
    }
    bail!("Could not open {}. Is its drive connected?", path.display())
}

/// Writes the file's data from Windows' cache to its drive, without the much slower order to
/// the drive to empty its own cache.
#[cfg(windows)]
pub(super) fn send_to_drive(file: &File) -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::{
        Wdk::Storage::FileSystem::NtFlushBuffersFileEx, Win32::System::IO::IO_STATUS_BLOCK,
    };
    /// ntifs.h: write the data and the metadata, do not send the drive a SYNC.
    const FLUSH_FLAGS_NO_SYNC: u32 = 2;
    let mut status = IO_STATUS_BLOCK::default();
    // SAFETY: the File owns the live handle, `status` is writable throughout the call, and no
    // parameters are passed.
    let code = unsafe {
        NtFlushBuffersFileEx(
            file.as_raw_handle(),
            FLUSH_FLAGS_NO_SYNC,
            std::ptr::null(),
            0,
            &mut status,
        )
    };
    if code >= 0 {
        return Ok(());
    }
    // A file system that does not know the flag.
    file.sync_data()
}

/// macOS: `fsync` sends the data to the drive; only `F_FULLFSYNC` (what `sync_data` is there)
/// also orders the drive to empty its cache.
#[cfg(target_os = "macos")]
pub(super) fn send_to_drive(file: &File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd as _;
    // SAFETY: the File owns the live descriptor.
    if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
        return Ok(());
    }
    file.sync_data()
}

/// Linux has no such call. `sync_file_range` writes the data alone: where on the drive it lies
/// stays in memory, and after a power cut a new file is empty. `fdatasync` writes that too, and
/// orders the drive to empty its cache.
#[cfg(target_os = "linux")]
pub(super) fn send_to_drive(file: &File) -> std::io::Result<()> {
    file.sync_data()
}

/// Gives the file its size and the room for it on the drive. Windows does both with the size;
/// elsewhere a size alone makes a sparse file.
pub(crate) fn set_len_with_room(file: &File, length: u64) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::{fd::AsRawFd as _, unix::fs::MetadataExt as _};
        let has = file.metadata()?.blocks() * 512;
        if length > has {
            let mut want = libc::fstore_t {
                fst_flags: libc::F_ALLOCATECONTIG | libc::F_ALLOCATEALL,
                fst_posmode: libc::F_PEOFPOSMODE,
                fst_offset: 0,
                fst_length: i64::try_from(length - has).unwrap_or(i64::MAX),
                fst_bytesalloc: 0,
            };
            // SAFETY: the File owns the live descriptor and `want` outlives both calls.
            let given = unsafe {
                libc::fcntl(file.as_raw_fd(), libc::F_PREALLOCATE, &raw mut want) == 0 || {
                    want.fst_flags = libc::F_ALLOCATEALL; // not in one piece
                    libc::fcntl(file.as_raw_fd(), libc::F_PREALLOCATE, &raw mut want) == 0
                }
            };
            if !given {
                let e = std::io::Error::last_os_error();
                // exFAT and network drives do not know it: the size alone, as before.
                if e.kind() == std::io::ErrorKind::StorageFull {
                    return Err(e);
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::{fd::AsRawFd as _, unix::fs::MetadataExt as _};
        let meta = file.metadata()?;
        let has = meta.blocks() * 512;
        if length > has {
            let want = libc::off_t::try_from(length)
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::FileTooLarge))?;
            // Asked first: `fallocate` would take all there is before it says that it is too little.
            // SAFETY: all zeros is a valid statvfs, and the File owns the live descriptor.
            let mut drive: libc::statvfs = unsafe { std::mem::zeroed() };
            if unsafe { libc::fstatvfs(file.as_raw_fd(), &raw mut drive) } == 0
                && drive.f_blocks > 0
                && length - has > drive.f_bavail.saturating_mul(drive.f_frsize)
            {
                return Err(std::io::Error::from_raw_os_error(libc::ENOSPC));
            }
            // What is written stays, the rest of the room is given and reads as zeros.
            // SAFETY: the File owns the live descriptor.
            while unsafe { libc::fallocate(file.as_raw_fd(), 0, 0, want) } != 0 {
                let e = std::io::Error::last_os_error();
                match e.raw_os_error() {
                    Some(libc::EINTR) => continue,
                    // The room it got before the drive was full goes back.
                    Some(libc::ENOSPC | libc::EDQUOT) => {
                        let _ = file.set_len(meta.len());
                        return Err(e);
                    }
                    // FAT, exFAT, NFS before 4.2 and others do not know it: the size alone.
                    _ => break,
                }
            }
        }
    }
    file.set_len(length)
}

/// Whether the file can have parts that were never written and take no room.
pub(crate) fn is_sparse(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_SPARSE_FILE;
        meta.file_attributes() & FILE_ATTRIBUTE_SPARSE_FILE != 0
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt as _;
        meta.blocks() * 512 < meta.len()
    }
}

/// The first byte of the file from `from` on that its drive has room for. What is before it was never
/// written and reads as zeros, so nobody needs to read it: there may be gigabytes. None: there is
/// nothing more up to `to`. A drive that knows no holes says `from`.
pub(crate) fn next_written(file: &File, from: u64, to: u64) -> Option<u64> {
    if from >= to {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle as _;
        use windows_sys::Win32::{
            Foundation::{ERROR_MORE_DATA, GetLastError},
            System::{
                IO::DeviceIoControl,
                Ioctl::{FILE_ALLOCATED_RANGE_BUFFER, FSCTL_QUERY_ALLOCATED_RANGES},
            },
        };
        let (Ok(offset), Ok(length)) = (i64::try_from(from), i64::try_from(to - from)) else {
            return Some(from);
        };
        let size = std::mem::size_of::<FILE_ALLOCATED_RANGE_BUFFER>() as u32;
        let asked = FILE_ALLOCATED_RANGE_BUFFER { FileOffset: offset, Length: length };
        let mut first = FILE_ALLOCATED_RANGE_BUFFER::default();
        let mut got = 0;
        // SAFETY: the handle is live; both buffers have the size given and live through the call.
        let done = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_QUERY_ALLOCATED_RANGES,
                (&raw const asked).cast(),
                size,
                (&raw mut first).cast(),
                size,
                &mut got,
                std::ptr::null_mut(),
            )
        } != 0;
        // There are more of them than the one asked for.
        // SAFETY: only reads the thread's last error.
        let done = done || unsafe { GetLastError() } == ERROR_MORE_DATA;
        match (done, got) {
            (true, 0) => None,
            (true, _) => Some(from.max(u64::try_from(first.FileOffset).unwrap_or(from))),
            _ => Some(from),
        }
    }
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd as _;
        let Ok(offset) = libc::off_t::try_from(from) else { return Some(from) };
        // SAFETY: the descriptor is live. It moves the place reads go on from, which the caller sets.
        let at = unsafe { libc::lseek(file.as_raw_fd(), offset, libc::SEEK_DATA) };
        if at >= 0 {
            return u64::try_from(at).ok().filter(|at| *at < to);
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::ENXIO) => None,
            _ => Some(from),
        }
    }
}

/// How a file of `length` lies under a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Lies {
    /// Not there, or of another size.
    Not,
    /// It has the size and parts nobody wrote: as a file only begun, though a copy on a drive that
    /// saves room looks like that too.
    WithHoles,
    Whole,
}

pub(crate) fn lies(path: &Path, length: u64) -> Lies {
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() && m.len() == length => {
            if is_sparse(&m) && room_taken(path, length) < length {
                Lies::WithHoles
            } else {
                Lies::Whole
            }
        }
        _ => Lies::Not,
    }
}

#[cfg(windows)]
pub(super) fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// The room a file of `length` takes: less than its length when it is sparse.
pub(crate) fn room_taken(path: &Path, length: u64) -> u64 {
    #[cfg(windows)]
    if std::fs::metadata(path).is_ok_and(|m| is_sparse(&m)) {
        use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};
        let mut high = 0;
        // SAFETY: the path ends with a 0 and `high` is writable.
        let low = unsafe { GetCompressedFileSizeW(wide(path).as_ptr(), &mut high) };
        if low != INVALID_FILE_SIZE {
            return length.min((u64::from(high) << 32) | u64::from(low));
        }
    }
    #[cfg(not(windows))]
    if let Ok(meta) = std::fs::metadata(path) {
        use std::os::unix::fs::MetadataExt as _;
        return length.min(meta.blocks() * 512);
    }
    length
}

/// A drive as a file manager shows it, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskRoom {
    /// What is left for us.
    pub free: u64,
    pub total: u64,
}

/// The room left for us on the drive of an existing folder.
pub fn free_room(folder: &Path) -> Option<u64> {
    disk_room(folder).map(|r| r.free)
}

/// The drive of an existing folder: how big it is and how much is left. Waits for the drive.
pub fn disk_room(folder: &Path) -> Option<DiskRoom> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let (mut free, mut total) = (0, 0);
        // SAFETY: the path ends with a 0, both numbers are writable, the third is not asked for.
        let known = unsafe {
            GetDiskFreeSpaceExW(wide(folder).as_ptr(), &mut free, &mut total, std::ptr::null_mut())
        } != 0;
        known.then_some(DiskRoom { free, total })
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        // `statfs`, not `statvfs`: the latter counts blocks in 32 bits here.
        // SAFETY: all zeros is a valid statfs, the path ends with a 0.
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        let known = unsafe { libc::statfs(path.as_ptr(), &raw mut s) } == 0;
        let bytes = |blocks: u64| blocks.saturating_mul(u64::from(s.f_bsize));
        known.then(|| DiskRoom { free: bytes(s.f_bavail), total: bytes(s.f_blocks) })
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        // SAFETY: all zeros is a valid `statvfs`, and `path` is NUL-terminated.
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        let known = unsafe { libc::statvfs(path.as_ptr(), &raw mut s) } == 0;
        known.then(|| {
            let block = if s.f_frsize > 0 { s.f_frsize } else { s.f_bsize };
            let bytes = |blocks: u64| blocks.saturating_mul(block);
            DiskRoom { free: bytes(s.f_bavail), total: bytes(s.f_blocks) }
        })
    }
}

/// "1.5 GB" for a message.
pub(crate) fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000. && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The destination can appear after preflight. Ask the system to check at the rename itself.
#[cfg(windows)]
pub fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
        let mut units: Vec<_> = path.as_os_str().encode_wide().collect();
        if units.contains(&0) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        if units.len() >= 248
            && let (Some(dir), Some(name)) = (path.parent(), path.file_name())
        {
            // Canonical Windows paths use the extended-length prefix. The destination
            // itself must not exist, so only resolve its parent.
            units = dir
                .canonicalize()?
                .join(name)
                .as_os_str()
                .encode_wide()
                .collect();
        }
        units.push(0);
        Ok(units)
    }
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both UTF-16 buffers are NUL-terminated and live through the call.
    // No MOVEFILE_REPLACE_EXISTING and no implicit copy across volumes.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
pub fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::{ffi::OsStrExt as _, fs::MetadataExt as _};
    let c = |p: &Path| {
        std::ffi::CString::new(p.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))
    };
    let (c_from, c_to) = (c(from)?, c(to)?);
    // SAFETY: both paths end with a 0 and live through the call.
    #[cfg(target_os = "macos")]
    let done = unsafe { libc::renamex_np(c_from.as_ptr(), c_to.as_ptr(), libc::RENAME_EXCL) };
    // SAFETY: as above.
    #[cfg(target_os = "linux")]
    let done = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            c_from.as_ptr(),
            libc::AT_FDCWD,
            c_to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if done == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    let same_file = || {
        let id = |p: &Path| std::fs::symlink_metadata(p).map(|m| (m.dev(), m.ino()));
        // Two names of one file (a hard link) are two files; a Mac also reads two ways to write
        // one letter as one name.
        let lower = |p: &Path| p.to_string_lossy().to_lowercase();
        (cfg!(target_os = "macos") || lower(from) == lower(to))
            && id(from).is_ok_and(|a| id(to).is_ok_and(|b| a == b))
    };
    match e.raw_os_error() {
        // Only the case changes: the "other" file is this one.
        Some(libc::EEXIST) if same_file() => std::fs::rename(from, to),
        // A drive that cannot promise it (exFAT, a network share).
        Some(libc::ENOTSUP | libc::EINVAL | libc::ENOSYS) => {
            if std::fs::symlink_metadata(to).is_ok() && !same_file() {
                return Err(std::io::ErrorKind::AlreadyExists.into());
            }
            std::fs::rename(from, to)
        }
        _ => Err(e),
    }
}

/// Renames a file, making its folder first. Never over another file; a change of case only
/// is allowed (the same file on Windows and macOS).
pub(crate) fn rename_file(from: &Path, to: &Path) -> anyhow::Result<()> {
    let same_file = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if !same_file && std::fs::symlink_metadata(to).is_ok() {
        bail!("{} already exists", to.display());
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    }
    rename_noreplace(from, to)
        .with_context(|| format!("Could not rename {} to {}", from.display(), to.display()))
}

/// Removes the folders under `root` that held `rels` and are empty now (deepest first).
pub(crate) fn remove_empty_parents(root: &Path, rels: impl IntoIterator<Item = impl AsRef<Path>>) {
    let mut dirs: Vec<PathBuf> = rels
        .into_iter()
        .flat_map(|rel| {
            rel.as_ref()
                .ancestors()
                .skip(1)
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| root.join(p))
                .collect::<Vec<_>>()
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    dirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for dir in dirs {
        // Fails on a folder that still holds something: it stays.
        let _ = std::fs::remove_dir(dir);
    }
}
