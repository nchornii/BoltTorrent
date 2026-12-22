//! The window behind the Web UI's port (`WindowDoor`): its files, its calls, and what its page
//! needs of this computer's disk.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use bolttorrent_services::{WindowDoor, WindowFile, WindowKeys, update_window_json};
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use super::hub::Hub;

pub struct Door {
    hub: Arc<Hub>,
    /// Where the page's files are, each packed as `<name>.br` and `<name>.gz` or left as it is.
    files: PathBuf,
    /// Changes with the build, so that browsers take its files anew.
    mark: u64,
    window_json: PathBuf,
    /// What browsers sent: read by the engine when it is added, and gone at the next start.
    scratch: PathBuf,
}

#[derive(Deserialize)]
struct Look {
    path: String,
    files: bool,
}

#[derive(Deserialize)]
struct NewFolder {
    path: String,
    name: String,
}

#[derive(Serialize)]
struct Folder {
    path: String,
    parent: Option<String>,
    dirs: Vec<String>,
    files: Vec<String>,
}

impl Door {
    /// None when `files` holds no window: a server built without one has the small page only.
    pub fn open(hub: Arc<Hub>, files: PathBuf, data_dir: &Path) -> io::Result<Option<Self>> {
        if !files.join("index.html").is_file() {
            return Ok(None);
        }
        let mut mark = 0xcbf2_9ce4_8422_2325_u64;
        let mut names: Vec<_> = std::fs::read_dir(&files)?.collect::<Result<_, _>>()?;
        names.sort_by_key(std::fs::DirEntry::file_name);
        for file in names {
            for b in std::fs::read(file.path())? {
                mark = (mark ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        let scratch = data_dir.join("from-browsers");
        match std::fs::remove_dir_all(&scratch) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => std::fs::create_dir_all(&scratch)?,
        }
        Ok(Some(Self {
            hub,
            files,
            mark,
            window_json: data_dir.join("window.json"),
            scratch,
        }))
    }
}

impl WindowDoor for Door {
    fn call(
        &self,
        path: &str,
        body: bytes::Bytes,
    ) -> BoxFuture<'static, anyhow::Result<Vec<u8>>> {
        let (hub, scratch) = (self.hub.clone(), self.scratch.clone());
        let (what, rest) = path.split_once('/').unwrap_or((path, ""));
        let rest = rest.to_owned();
        match what {
            "news" => Box::pin(async move {
                let ear = serde_json::from_slice(&body)?;
                Ok(serde_json::to_vec(&hub.news(ear).await?)?)
            }),
            "call" => hub.call(&rest, &body),
            "torrent" | "cached" => {
                let cached = what == "cached";
                Box::pin(async move { hub.torrent_file(&rest, cached, &scratch).await })
            }
            "upload" => on_disk(move || take(&scratch, &rest, &body)),
            "folder" => on_disk(move || look(&serde_json::from_slice(&body)?)),
            "new_folder" => on_disk(move || {
                let new: NewFolder = serde_json::from_slice(&body)?;
                let name = Path::new(&new.name);
                anyhow::ensure!(
                    name.file_name() == Some(name.as_os_str()),
                    "This is not a name for a folder"
                );
                std::fs::create_dir(Path::new(&new.path).join(name))?;
                Ok(())
            }),
            "prefs" => {
                let file = self.window_json.clone();
                on_disk(move || prefs(&file, serde_json::from_slice(&body)?))
            }
            _ => {
                let e = anyhow::anyhow!("There is no {what}");
                Box::pin(async move { Err(e) })
            }
        }
    }

    fn file(&self, name: &str, takes: &dyn Fn(&str) -> bool) -> Option<WindowFile> {
        if name == "/" || name.is_empty() {
            let page = std::fs::read_to_string(self.files.join("index.html")).ok()?;
            // The same page one level deeper.
            let page = if name.is_empty() {
                page.replace("\"window/", "\"").replace("\"icon.svg", "\"../icon.svg")
            } else {
                page
            };
            return Some(WindowFile {
                name: "index.html".into(),
                bytes: page.into(),
                coding: None,
                mark: self.mark,
            });
        }
        let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-';
        if !name.bytes().all(plain) || name.starts_with('.') {
            return None;
        }
        let packed = [("br", "br"), ("gzip", "gz")]
            .into_iter()
            .filter(|(coding, _)| takes(coding))
            .find_map(|(coding, ext)| {
                let bytes = std::fs::read(self.files.join(format!("{name}.{ext}"))).ok()?;
                Some((bytes, Some(coding)))
            });
        let (bytes, coding) = match packed {
            Some(p) => p,
            None => (std::fs::read(self.files.join(name)).ok()?, None),
        };
        Some(WindowFile {
            name: name.to_owned(),
            bytes: bytes.into(),
            coding,
            mark: self.mark,
        })
    }
}

/// Work that may wait for a disk, off the server's threads.
fn on_disk<T: Serialize + Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> BoxFuture<'static, anyhow::Result<Vec<u8>>> {
    Box::pin(async move {
        let done = tokio::task::spawn_blocking(work).await??;
        Ok(serde_json::to_vec(&done)?)
    })
}

/// Keeps a file of the user's, in a folder of its own so that it keeps its name.
fn take(scratch: &Path, name: &str, bytes: &[u8]) -> anyhow::Result<String> {
    static N: AtomicU64 = AtomicU64::new(0);
    // The name comes as hex: it may hold anything.
    let name: Option<Vec<u8>> = name
        .as_bytes()
        .chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect();
    let name = String::from_utf8(name.unwrap_or_default())?;
    let leaf = Path::new(&name);
    anyhow::ensure!(
        !name.is_empty() && leaf.file_name() == Some(leaf.as_os_str()),
        "This is not a name for a file"
    );
    let dir = scratch.join(N.fetch_add(1, Ordering::Relaxed).to_string());
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(leaf);
    std::fs::write(&file, bytes)?;
    Ok(file.display().to_string())
}

fn look(ask: &Look) -> anyhow::Result<Folder> {
    let path = if ask.path.is_empty() {
        PathBuf::from(std::env::var_os("DOWNLOAD_DIR").unwrap_or_else(|| "/".into()))
    } else {
        PathBuf::from(&ask.path)
    };
    anyhow::ensure!(path.is_absolute(), "A path on the server starts with /");
    let (mut dirs, mut files) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(&path)? {
        let entry = entry?;
        // A name that is not text could not come back as it is.
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // Through links: a linked folder is a folder too.
        match std::fs::metadata(entry.path()) {
            Ok(m) if m.is_dir() => dirs.push(name),
            Ok(_) if ask.files => files.push(name),
            _ => {}
        }
    }
    dirs.sort_by_key(|n| n.to_lowercase());
    files.sort_by_key(|n| n.to_lowercase());
    Ok(Folder {
        path: path.display().to_string(),
        parent: path.parent().map(|p| p.display().to_string()),
        dirs,
        files,
    })
}

fn prefs(
    file: &Path,
    changed: Option<WindowKeys>,
) -> anyhow::Result<serde_json::Map<String, serde_json::Value>> {
    if let Some(changed) = changed {
        update_window_json(file, |m| {
            for (key, value) in changed {
                match value {
                    Some(v) => m.insert(key, v),
                    None => m.remove(&key),
                };
            }
        })?;
    }
    match std::fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(serde_json::Map::new()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bolt-door-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn hex(s: &str) -> String {
        s.bytes().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn a_sent_file_keeps_its_name_and_stays_in_its_folder() {
        let dir = folder("take");
        let at = take(&dir, &hex("Фільм.torrent"), b"x").unwrap();
        assert!(Path::new(&at).starts_with(&dir) && at.ends_with("Фільм.torrent"));
        assert_eq!(std::fs::read(&at).unwrap(), b"x");
        for bad in ["", "../a", "/etc/x", "a/b", "..", "a/.."] {
            assert!(take(&dir, &hex(bad), b"x").is_err(), "{bad}");
        }
        assert!(take(&dir, "zz", b"x").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_is_listed_with_or_without_files() {
        let dir = folder("look");
        std::fs::create_dir(dir.join("b")).unwrap();
        std::fs::create_dir(dir.join("A")).unwrap();
        std::fs::write(dir.join("f"), "").unwrap();
        let ask = |files| Look { path: dir.display().to_string(), files };
        let got = look(&ask(false)).unwrap();
        assert_eq!((got.dirs, got.files.len()), (vec!["A".to_owned(), "b".to_owned()], 0));
        assert_eq!(look(&ask(true)).unwrap().files, ["f"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_windows_settings_change_by_their_keys() {
        let dir = folder("prefs");
        let file = dir.join("window.json");
        std::fs::write(&file, r#"{"lang":"en","locked":true,"tray":true}"#).unwrap();
        let changed = serde_json::from_str(r#"{"lang":"ru","locked":null}"#).unwrap();
        let now = prefs(&file, Some(changed)).unwrap();
        assert_eq!(serde_json::to_string(&now).unwrap(), r#"{"lang":"ru","tray":true}"#);
        assert_eq!(prefs(&file, None).unwrap(), now);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
