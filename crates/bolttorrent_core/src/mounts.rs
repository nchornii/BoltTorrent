//! The drives of a Linux computer: where they are mounted, where they belong while they are not,
//! and whether the Trash can take a file of one. Read from `/proc/self/mounts` and `/etc/fstab`.

use std::{
    ffi::{CString, OsStr, OsString},
    os::unix::{
        ffi::{OsStrExt as _, OsStringExt as _},
        fs::MetadataExt as _,
    },
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::Mutex;

#[derive(Default)]
struct Table {
    /// What is mounted now.
    mounted: Vec<PathBuf>,
    /// What `/etc/fstab` says should be. While a drive of it is away its folder is there, empty.
    listed: Vec<PathBuf>,
}

/// The second field of each line, a folder: a space in it is written `\040`.
fn folders(table: &[u8]) -> Vec<PathBuf> {
    table
        .split(|&b| b == b'\n')
        .filter_map(|line| {
            let mut fields = line.split(|b| b.is_ascii_whitespace()).filter(|f| !f.is_empty());
            fields.next().filter(|device| !device.starts_with(b"#"))?;
            let folder = fields.next().filter(|f| f.starts_with(b"/"))?;
            Some(PathBuf::from(OsString::from_vec(unescaped(folder))))
        })
        .collect()
}

fn unescaped(mut field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    while let [first, rest @ ..] = field {
        let code = rest.get(..3).filter(|c| c.iter().all(|d| (b'0'..=b'7').contains(d)));
        match code {
            Some(code) if *first == b'\\' => {
                out.push(code.iter().fold(0u8, |n, d| n.wrapping_mul(8).wrapping_add(d - b'0')));
                field = &rest[3..];
            }
            _ => {
                out.push(*first);
                field = rest;
            }
        }
    }
    out
}

/// Asked for every file of a torrent: read again after a second only.
fn table() -> Arc<Table> {
    static SEEN: Mutex<Option<(Instant, Arc<Table>)>> = Mutex::new(None);
    let mut seen = SEEN.lock();
    if let Some((at, table)) = &*seen
        && at.elapsed() < Duration::from_secs(1)
    {
        return table.clone();
    }
    let read = |file| std::fs::read(file).map(|b| folders(&b)).unwrap_or_default();
    let table = Arc::new(Table { mounted: read("/proc/self/mounts"), listed: read("/etc/fstab") });
    *seen = Some((Instant::now(), table.clone()));
    table
}

impl Table {
    /// The mounted drive `path` (with no links in it) is on.
    fn mount_of(&self, path: &Path) -> &Path {
        longest(&self.mounted, path).unwrap_or(Path::new("/"))
    }

    fn root_of(&self, folder: &Path, user: Option<&OsStr>) -> PathBuf {
        if let Some(root) = longest(&self.listed, folder).filter(|r| *r != Path::new("/")) {
            return root.to_owned();
        }
        // Drives a person plugs in: /run/media/<user>/<name>, on Ubuntu and Debian
        // /media/<user>/<name>, on older systems /media/<name>.
        let names: Vec<&OsStr> = folder
            .components()
            .filter_map(|c| match c {
                Component::Normal(name) => Some(name),
                _ => None,
            })
            .take(4)
            .collect();
        let parts = match &names[..] {
            [run, media, _, _] if *run == "run" && *media == "media" => 4,
            [media, whose, _, ..] if *media == "media" && Some(*whose) == user => 3,
            [media, _, ..] if *media == "media" => 2,
            _ => 0,
        };
        Path::new("/").join(names[..parts].iter().collect::<PathBuf>())
    }

    fn is_there(&self, root: &Path) -> bool {
        root.is_dir()
            && (!self.listed.iter().any(|m| m == root) || self.mounted.iter().any(|m| m == root))
    }
}

fn longest<'a>(folders: &'a [PathBuf], path: &Path) -> Option<&'a Path> {
    folders
        .iter()
        .filter(|m| path.starts_with(m))
        .max_by_key(|m| m.as_os_str().len())
        .map(PathBuf::as_path)
}

/// The root of the drive `folder` is on or belongs on: `disk::volume_root`.
pub(crate) fn root_of(folder: &Path) -> PathBuf {
    let home = std::env::home_dir();
    table().root_of(folder, home.as_deref().and_then(Path::file_name))
}

/// Whether the drive with this root (`root_of`) is mounted.
pub(crate) fn is_there(root: &Path) -> bool {
    table().is_there(root)
}

/// The folder's nearest one that exists, with the links on the way followed.
fn real(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find_map(|p| p.canonicalize().ok())
}

fn writable(dir: &Path) -> bool {
    let Ok(path) = CString::new(dir.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: the path ends with a 0.
    unsafe { libc::access(path.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

/// Whether a file of `folder` can go to the Trash as it is, by a new name: to the one in the
/// user's home when that is on the same drive, else to one at the root of its own drive, where
/// the user may have it. Elsewhere the file would be copied to the home drive, which may have no
/// room for a film; file managers refuse that too.
pub(crate) fn has_trash(folder: &Path) -> bool {
    let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    let data = data.or_else(|| Some(std::env::home_dir()?.join(".local/share")));
    let (Some(folder), Some(home)) = (real(folder), data.and_then(|d| real(&d.join("Trash"))))
    else {
        return false;
    };
    let table = table();
    let top = table.mount_of(&folder);
    // SAFETY: always succeeds.
    top == table.mount_of(&home) || trash_at(top, unsafe { libc::getuid() })
}

fn trash_at(top: &Path, uid: u32) -> bool {
    /// The administrator's folder for everybody's Trash counts only with this bit.
    const STICKY: u32 = 0o1000;
    let shared = top.join(".Trash");
    let own_in_shared = shared.join(uid.to_string());
    if std::fs::symlink_metadata(&shared).is_ok_and(|m| m.is_dir() && m.mode() & STICKY != 0)
        && own_in_shared.is_dir()
    {
        return writable(&own_in_shared);
    }
    let own = top.join(format!(".Trash-{uid}"));
    if own.is_dir() { writable(&own) } else { writable(top) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FSTAB: &str = "# <file system> <mount point> <type>\n\
        UUID=1 / ext4 errors=remount-ro 0 1\n\
        UUID=2 none swap sw 0 0\n\
        LABEL=Films\t/mnt/films\tntfs defaults,nofail 0 0\n\
        //nas/share /srv/My\\040share cifs credentials=/etc/c 0 0\n";

    fn table() -> Table {
        let mounted = "/dev/sda1 / ext4 rw 0 0\nproc /proc proc rw 0 0\n\
            /dev/sdb1 /run/media/ann/My\\040Stick exfat rw 0 0\n";
        Table { mounted: folders(mounted.as_bytes()), listed: folders(FSTAB.as_bytes()) }
    }

    #[test]
    fn a_mount_table_is_read_with_its_spaces() {
        let paths: Vec<_> = folders(FSTAB.as_bytes());
        assert_eq!(paths, ["/", "/mnt/films", "/srv/My share"].map(PathBuf::from));
        assert_eq!(unescaped(br"a\134040\011b\9"), b"a\\040\tb\\9");
        assert!(!super::table().mounted.is_empty(), "this computer has a root");
    }

    #[test]
    fn a_drive_that_is_away_is_told_from_an_empty_folder() {
        let t = table();
        let root = |p: &str| t.root_of(Path::new(p), Some(OsStr::new("ann")));
        assert_eq!(root("/home/ann/Downloads"), Path::new("/"));
        assert_eq!(root("/mnt/films/New/a"), Path::new("/mnt/films"));
        assert_eq!(root("/mnt/filmsier"), Path::new("/"));
        assert_eq!(root("/srv/My share/x"), Path::new("/srv/My share"));
        assert_eq!(root("/run/media/ann/My Stick/x"), Path::new("/run/media/ann/My Stick"));
        assert_eq!(root("/run/media/ann"), Path::new("/"));
        assert_eq!(root("/media/ann/Stick/x"), Path::new("/media/ann/Stick"));
        assert_eq!(root("/media/disk/films"), Path::new("/media/disk"));
        assert_eq!(root("/media"), Path::new("/"));
        // The folder of a drive in /etc/fstab stays when the drive is away.
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().to_owned();
        let mut t = Table { listed: vec![here.clone()], ..table() };
        assert!(!t.is_there(&here));
        t.mounted.push(here.clone());
        assert!(t.is_there(&here));
        assert!(t.is_there(Path::new("/")) && !t.is_there(&here.join("gone")));
    }

    #[test]
    fn the_trash_of_a_drive_is_where_the_user_may_write() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        // SAFETY: always succeeds.
        let uid = unsafe { libc::getuid() };
        assert!(trash_at(top, uid), "it can be made");
        assert!(!top.join(format!(".Trash-{uid}")).exists(), "and is not, by asking");
        // Shared by all without the bit that keeps others out: not used.
        std::fs::create_dir_all(top.join(".Trash").join(uid.to_string())).unwrap();
        assert!(trash_at(top, uid));
        assert!(has_trash(&top.join("not/there")) || !has_trash(top), "a folder not made yet");
        if uid != 0 {
            assert!(!trash_at(Path::new("/proc"), uid));
        }
    }
}
