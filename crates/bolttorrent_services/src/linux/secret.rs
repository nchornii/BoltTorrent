//! The key that encrypts saved passwords: 32 random bytes in a file only the user can read, in the
//! data folder beside what it encrypts.
//!
//! Not in the desktop's keyring (`org.freedesktop.secrets`): that is there in one session and not
//! in the next one (over ssh, on a server, in a desktop without one, or locked after a sign-in
//! without a password), and then every saved password would be lost. A copy of the key in both
//! would add nothing. Like the keyring once it is unlocked, the file is safe from other users and
//! not from the user's own programs.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write as _},
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, bail};
use parking_lot::Mutex;

type Key = [u8; 32];

const FILE: &str = ".secret-key";

/// The data folder in use, and the key once it was read there.
static PLACE: Mutex<Option<(PathBuf, Option<Key>)>> = Mutex::new(None);

/// The program keeps its data in this folder from now on: the key too.
pub fn keep_in(data_dir: &Path) {
    let mut place = PLACE.lock();
    if place.as_ref().is_none_or(|(dir, _)| dir != data_dir) {
        *place = Some((data_dir.to_owned(), None));
    }
}

/// The key; `make` one when there is none yet: only for a password about to be saved. Without it
/// nothing saved before can be read, and that is said.
pub fn key(make: bool) -> anyhow::Result<Key> {
    if cfg!(test) {
        return Ok([7; 32]); // no test leaves a key behind
    }
    let mut place = PLACE.lock();
    let (dir, known) =
        place.get_or_insert_with(|| (bolttorrent_core::Config::default_dir(), None));
    let key = match *known {
        Some(key) => key,
        None => key_in(dir, make)?,
    };
    *known = Some(key);
    Ok(key)
}

fn key_in(dir: &Path, make: bool) -> anyhow::Result<Key> {
    let path = dir.join(FILE);
    if let Some(key) = read(&path)? {
        return Ok(key);
    }
    if !make {
        bail!("The key of the saved passwords is gone ({}). Enter the passwords again", path.display());
    }
    make_in(dir, &path).with_context(|| format!("Could not write {}", path.display()))?;
    // Another start may have been faster: what is there is the key.
    read(&path)?.with_context(|| format!("Could not read {}", path.display()))
}

/// None: there is no key yet. A damaged one is never replaced: with the right file back in its
/// place the passwords can be read again.
fn read(path: &Path) -> anyhow::Result<Option<Key>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("Could not read {}", path.display())),
    };
    let Ok(key) = Key::try_from(bytes) else {
        bail!(
            "The key of the saved passwords is damaged ({}). Put the file back from a copy, or \
             delete it and enter the passwords again",
            path.display()
        );
    };
    if fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o077 != 0) {
        // Copied by hand, for one. A drive without rights (exFAT) does not mind.
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(Some(key))
}

/// Writes a whole key to the drive under another name and gives it its own only if nobody has it.
fn make_in(dir: &Path, path: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let fresh = dir.join(format!("{FILE}.{:016x}", rand::random::<u64>()));
    let made = (|| {
        let mut file =
            OpenOptions::new().write(true).create_new(true).mode(0o600).open(&fresh)?;
        file.write_all(&rand::random::<Key>())?;
        file.sync_all()?;
        match bolttorrent_core::disk::rename_noreplace(&fresh, path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            done => done,
        }?;
        File::open(dir)?.sync_all()
    })();
    let _ = fs::remove_file(&fresh);
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_made_once_and_only_to_save_a_password() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("not/yet");
        let error = key_in(&data, false).unwrap_err().to_string();
        assert!(error.contains("Enter the passwords again"), "{error}");
        assert!(!data.exists(), "asking makes nothing");
        // Many at once end with one key.
        let keys: Vec<Key> = std::thread::scope(|s| {
            let ask = || s.spawn(|| key_in(&data, true).unwrap());
            let all: Vec<_> = (0..16).map(|_| ask()).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert!(keys.iter().all(|k| *k == keys[0]));
        assert_eq!(key_in(&data, false).unwrap(), keys[0]);
        let path = data.join(FILE);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read_dir(&data).unwrap().count(), 1, "nothing half made is left");
        // Copied by hand, readable for all.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(key_in(&data, true).unwrap(), keys[0]);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_damaged_key_is_said_and_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        for bad in [&b""[..], &[1; 31], &[0; 64]] {
            fs::write(&path, bad).unwrap();
            for make in [false, true] {
                let error = key_in(dir.path(), make).unwrap_err().to_string();
                assert!(error.contains("damaged") && error.contains(FILE), "{error}");
            }
            assert_eq!(fs::read(&path).unwrap(), bad, "it is not replaced");
        }
        fs::remove_file(&path).unwrap();
        key_in(dir.path(), true).unwrap();
    }
}
