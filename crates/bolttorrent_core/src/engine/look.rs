//! What a download's folders hold, read with one look at each folder instead of several looks
//! at each file (issue #11, part D). A list of thousands of downloads on hard disks spent its
//! start on questions about single names: whether each folder on the way is a real folder,
//! whether each file is there with or without the ending of unfinished ones, where each name
//! really leads (`path_key`) and, as the session opened the download, once more whether each
//! file is there. The names of a
//! folder come in one answer of the drive, read from the folder itself, without touching the
//! files.
//!
//! The answers are those of the single questions (`check_output_paths`,
//! `ensure_files_in_place`, `path_key`). A name the folder's list cannot answer for sure (the
//! drive may take another spelling of it for the same name) is asked about on its own, as before.

use super::*;
use std::ffi::{OsStr, OsString};

/// What a name in a folder is, links not followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Dir,
    File,
    /// A symbolic link or a junction: it leads elsewhere.
    Link,
    Other,
}

impl Entry {
    fn of(kind: std::fs::FileType) -> Self {
        if kind.is_symlink() {
            Entry::Link
        } else if kind.is_dir() {
            Entry::Dir
        } else if kind.is_file() {
            Entry::File
        } else {
            Entry::Other
        }
    }
}

/// The names of one folder.
struct Listing {
    /// By the name as the drive compares it (`fold`): the name as it is on disk and what it is.
    /// None: two names on disk compare alike (a folder that keeps case apart).
    names: HashMap<String, Option<(OsString, Entry)>>,
    /// A name on disk the drive may take for an ASCII name spelt otherwise (`ſ` is `S` to NTFS,
    /// the Kelvin sign is `k` to a Mac), or one that is no text: an ASCII name not found may
    /// still be there.
    risky: bool,
}

/// What the folder's list says of one name.
enum Seen {
    Absent,
    /// There, by this very name.
    Here(Entry),
    /// The list cannot say for sure: the drive is asked about this name.
    Unsure,
}

/// A name the way the drive compares names: Windows and a Mac ignore case.
fn fold(name: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

/// A letter that is not ASCII but that a drive ignoring case may match with an ASCII one.
fn passes_for_ascii(c: char) -> bool {
    !c.is_ascii()
        && (c.to_uppercase().any(|u| u.is_ascii()) || c.to_lowercase().any(|l| l.is_ascii()))
}

/// A name whose absence from the folder's list proves it is not there: ASCII, and none of the
/// forms Windows reads as another name (`~` of short 8.3 names, a dot or a space at the end).
fn plain(name: &str) -> bool {
    name.is_ascii() && !name.contains('~') && !name.ends_with(['.', ' '])
}

/// One file of a download in one folder, as `Look::files` found it.
pub(super) struct Placed {
    pub(super) index: usize,
    /// Its own name, then those with the endings of unfinished files (`disk::names_of`).
    pub(super) paths: Vec<PathBuf>,
    /// Whether each of them is there.
    pub(super) there: Vec<bool>,
    /// `path_key` of each, or why it could not be had.
    pub(super) keys: Vec<Result<PathBuf, String>>,
}

impl Placed {
    /// Where the file is on disk, as `DiskLayout::find` would say: its unfinished name first.
    pub(super) fn on_disk(&self) -> Option<PathBuf> {
        let marked = self.there.iter().skip(1).position(|t| *t).map(|i| i + 1);
        let at = marked.or_else(|| self.there.first().is_some_and(|t| *t).then_some(0))?;
        self.paths.get(at).cloned()
    }

    /// Two of its names are there: which of them is its file is not known.
    pub(super) fn twice(&self) -> bool {
        self.there.iter().filter(|t| **t).count() > 1
    }
}

/// A folder is read whole when this many of the names looked for are in it; fewer are asked
/// about one by one. A folder of thousands of single-file downloads is not read for one of them.
const READ_FROM: usize = 4;

/// The looks at the disk of one batch of downloads: a folder several of them share (a folder of
/// single-file downloads) is read once.
#[derive(Default)]
pub(super) struct Look {
    /// How many names `plan` will look for in each folder.
    want: HashMap<PathBuf, usize>,
    /// None: not read (it could not be); its names are asked about one by one.
    listings: HashMap<PathBuf, Option<Arc<Listing>>>,
    /// `path_key` of the download folders.
    roots: HashMap<PathBuf, Result<PathBuf, String>>,
    /// Single questions (`symlink_metadata`): None when nothing is there.
    asked: HashMap<PathBuf, Result<Option<Entry>, String>>,
    /// Folders read and names asked about, for the record.
    pub(super) reads: usize,
}

impl Look {
    /// The names `files(folder, meta)` will look for: the folders that hold enough of them are
    /// read whole. Call for every download of the batch first.
    pub(super) fn plan(&mut self, folder: &Path, meta: &Metainfo) {
        for file in &meta.files {
            let parents = &file.path[..file.path.len().saturating_sub(1)];
            let mut dir = folder.to_owned();
            for part in parents {
                // Each folder on the way is a name in the one above it.
                *self.want.entry(dir.clone()).or_default() += 1;
                dir.push(part);
            }
            // Its own name and the one with the ending of unfinished files.
            *self.want.entry(dir).or_default() += 2;
        }
    }

    fn listing(&mut self, dir: &Path) -> Option<Arc<Listing>> {
        if let Some(known) = self.listings.get(dir) {
            return known.clone();
        }
        if self.want.get(dir).copied().unwrap_or(0) < READ_FROM {
            return None;
        }
        self.reads += 1;
        let read = std::fs::read_dir(dir).ok().map(|entries| {
            let mut names: HashMap<String, Option<(OsString, Entry)>> = HashMap::new();
            let mut risky = false;
            for entry in entries {
                let Ok(entry) = entry else {
                    // A name that could not be read could be any name.
                    risky = true;
                    continue;
                };
                let name = entry.file_name();
                let (Some(text), Ok(kind)) = (name.to_str(), entry.file_type()) else {
                    risky = true;
                    continue;
                };
                risky |= text.chars().any(passes_for_ascii);
                let kind = Entry::of(kind);
                names
                    .entry(fold(text))
                    .and_modify(|seen| *seen = None)
                    .or_insert(Some((name.clone(), kind)));
            }
            Arc::new(Listing { names, risky })
        });
        self.listings.insert(dir.to_owned(), read.clone());
        read
    }

    fn seen(&mut self, dir: &Path, name: &OsStr) -> Seen {
        let Some(text) = name.to_str() else {
            return Seen::Unsure;
        };
        let Some(listing) = self.listing(dir) else {
            return Seen::Unsure;
        };
        match listing.names.get(&fold(text)) {
            // The very name: whatever else the drive compares alike, this is the one it opens.
            Some(Some((disk, entry))) if disk == name => Seen::Here(*entry),
            // There by another spelling, or two alike: the drive decides.
            Some(_) => Seen::Unsure,
            None if plain(text) && !listing.risky => Seen::Absent,
            None => Seen::Unsure,
        }
    }

    /// `symlink_metadata` of one path, as `check_output_paths` asks it.
    fn ask(&mut self, path: &Path) -> anyhow::Result<Option<Entry>> {
        if let Some(known) = self.asked.get(path) {
            return known.clone().map_err(|e| anyhow!(e));
        }
        self.reads += 1;
        let answer = match std::fs::symlink_metadata(path) {
            Ok(meta) => Ok(Some(Entry::of(meta.file_type()))),
            Err(e) if paths::is_absent(&e) => Ok(None),
            Err(e) => Err(format!(
                "{:#}",
                anyhow::Error::from(e).context(format!("Could not check {}", path.display()))
            )),
        };
        self.asked.insert(path.to_owned(), answer.clone());
        answer.map_err(|e| anyhow!(e))
    }

    fn root(&mut self, folder: &Path) -> Result<PathBuf, String> {
        if let Some(known) = self.roots.get(folder) {
            return known.clone();
        }
        self.reads += 1;
        let key = path_key(folder).map_err(|e| format!("{e:#}"));
        self.roots.insert(folder.to_owned(), key.clone());
        key
    }

    /// `check_output_paths(folder, meta)`, with what it saw of every file: whether each of its
    /// names is there, and the names `path_key` gives them. Every folder is read once, every name
    /// the folder's list cannot answer for is asked about on its own.
    pub(super) fn files(&mut self, folder: &Path, meta: &Metainfo) -> anyhow::Result<Vec<Placed>> {
        ensure!(!folder.as_os_str().is_empty(), "Choose a download folder");
        // The folder itself may be a link: the user chose it, or made it so.
        self.reads += 1;
        let folder_there = match std::fs::metadata(folder) {
            Ok(m) => {
                ensure!(m.is_dir(), "Unsafe download path: {}", folder.display());
                true
            }
            Err(e) if paths::is_absent(&e) => false,
            Err(e) => {
                return Err(e).with_context(|| format!("Could not check {}", folder.display()));
            }
        };
        let root = self.root(folder);
        let unsafe_path = |path: &Path| anyhow!("Unsafe download path: {}", path.display());
        let mut names = HashSet::new();
        let mut placed = Vec::with_capacity(meta.files.len());
        for file in &meta.files {
            let rel: PathBuf = file.path.iter().collect();
            for name in crate::disk::names_of(&rel, &meta.endings) {
                ensure!(
                    names.insert(normalize_path_case(name.as_os_str())),
                    "Two files in the torrent would use the same path: {}",
                    name.display()
                );
            }
            // Down to the file's folder: each part a real folder, or not there (and nothing
            // below it then). `real` follows what `path_key` would give.
            let mut dir = folder.to_owned();
            let mut real = root.clone();
            let mut absent = !folder_there;
            // Every part answered by a folder's list: `real` is `path_key`'s answer.
            let mut exact = true;
            let (parents, name) = file.path.split_at(file.path.len().saturating_sub(1));
            for part in parents {
                let part = OsStr::new(part);
                if !absent {
                    match self.seen(&dir, part) {
                        Seen::Absent => absent = true,
                        Seen::Here(Entry::Dir) => {}
                        Seen::Here(_) => return Err(unsafe_path(&dir.join(part))),
                        Seen::Unsure => match self.ask(&dir.join(part))? {
                            None => absent = true,
                            Some(Entry::Dir) => exact = false,
                            Some(_) => return Err(unsafe_path(&dir.join(part))),
                        },
                    }
                }
                dir.push(part);
                if let Ok(real) = &mut real {
                    real.push(part);
                }
            }
            let own = OsStr::new(name.first().map(String::as_str).unwrap_or_default());
            let own_names: Vec<OsString> = crate::disk::names_of(Path::new(own), &meta.endings)
                .into_iter()
                .map(PathBuf::into_os_string)
                .collect();
            let paths: Vec<PathBuf> = own_names.iter().map(|n| dir.join(n)).collect();
            let mut there = vec![false; own_names.len()];
            let mut keys: Vec<Result<PathBuf, String>> = Vec::with_capacity(own_names.len());
            for (k, name) in own_names.iter().enumerate() {
                let mut name_exact = exact;
                if !absent {
                    there[k] = match self.seen(&dir, name) {
                        Seen::Absent => false,
                        Seen::Here(Entry::File) => true,
                        Seen::Here(_) => return Err(unsafe_path(&paths[k])),
                        Seen::Unsure => match self.ask(&paths[k])? {
                            None => false,
                            Some(Entry::File) => {
                                name_exact = false;
                                true
                            }
                            Some(_) => return Err(unsafe_path(&paths[k])),
                        },
                    };
                }
                keys.push(match &real {
                    Ok(real) if name_exact => Ok(normalize_path_case(real.join(name).as_os_str())),
                    _ => {
                        self.reads += 1;
                        path_key(&paths[k]).map_err(|e| format!("{e:#}"))
                    }
                });
            }
            let found = Placed {
                index: file.index,
                paths,
                there,
                keys,
            };
            if found.twice() {
                let mut two = found.paths.iter().zip(&found.there).filter(|(_, t)| **t);
                if let (Some((a, _)), Some((b, _))) = (two.next(), two.next()) {
                    bail!(
                        "Both {} and {} exist. Move one of them away first",
                        a.display(),
                        b.display()
                    );
                }
            }
            placed.push(found);
        }
        Ok(placed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A torrent of one-byte files at these paths ("sub/b.bin"), named "n".
    fn meta_of(files: &[&str]) -> Metainfo {
        let text = |s: &str| format!("{}:{s}", s.len());
        let mut list = String::new();
        for file in files {
            let parts: String = file.split('/').map(text).collect();
            list.push_str(&format!("d6:lengthi1e4:pathl{parts}ee"));
        }
        let mut bytes =
            format!("d4:infod5:filesl{list}e4:name1:n12:piece lengthi16384e6:pieces20:")
                .into_bytes();
        bytes.extend([0; 20]);
        bytes.extend(b"ee");
        Metainfo::parse(&bytes).unwrap()
    }

    /// `Look::files` says what the single questions say: the same error, or for every name of
    /// every file whether it is there and the name `path_key` gives it.
    fn same_as_single_questions(folder: &Path, meta: &Metainfo) -> anyhow::Result<()> {
        // Every folder read whole, then none.
        let mut look = Look::default();
        for _ in 0..READ_FROM {
            look.plan(folder, meta);
        }
        let read = look.files(folder, meta);
        let asked = Look::default().files(folder, meta);
        assert_eq!(
            read.as_ref().map(|_| ()).map_err(|e| format!("{e:#}")),
            asked.as_ref().map(|_| ()).map_err(|e| format!("{e:#}"))
        );
        if let (Ok(read), Ok(asked)) = (&read, &asked) {
            for (a, b) in read.iter().zip(asked) {
                assert_eq!((&a.paths, &a.there, &a.keys), (&b.paths, &b.there, &b.keys));
            }
        }
        let seen = read;
        let asked = paths::check_output_paths(folder, meta);
        match (&seen, &asked) {
            (Err(a), Err(b)) => {
                assert_eq!(format!("{a:#}"), format!("{b:#}"));
                return Err(anyhow!("{a:#}"));
            }
            (Ok(_), Ok(())) => {}
            _ => panic!("the look says {seen:?}, the questions {asked:?}", seen = seen.as_ref().err()),
        }
        for placed in seen.unwrap() {
            let file = meta.files.iter().find(|f| f.index == placed.index).unwrap();
            let rel: PathBuf = file.path.iter().collect();
            for (k, path) in crate::disk::names_of(&folder.join(&rel), &meta.endings).iter().enumerate() {
                assert_eq!(placed.paths[k], *path);
                assert_eq!(placed.there[k], path.try_exists().unwrap(), "{}", path.display());
                assert_eq!(
                    placed.keys[k].as_ref().unwrap(),
                    &path_key(path).unwrap(),
                    "{}",
                    path.display()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn one_look_at_each_folder_says_what_the_single_questions_say() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Pack");
        let meta = meta_of(&["a.bin", "sub/b.bin", "sub/deep/c.txt", "d.txt"]);
        // Not there at all, then partly there.
        same_as_single_questions(&folder, &meta).unwrap();
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(folder.join("a.bin"), b"x").unwrap();
        fs::write(folder.join("sub/b.bin.!qB"), b"x").unwrap();
        same_as_single_questions(&folder, &meta).unwrap();
        // Far fewer looks than the single questions: two for each name and one for each folder
        // on the way (20 here).
        let mut look = Look::default();
        look.plan(&folder, &meta);
        look.files(&folder, &meta).unwrap();
        assert!(look.reads <= 7, "{} looks", look.reads);
        // Another spelling on disk, other letters, and names a folder's list cannot vouch for.
        if cfg!(any(windows, target_os = "macos")) {
            fs::write(folder.join("D.TXT"), b"x").unwrap();
        }
        let other = meta_of(&["Папка/файл.txt", "Папка/b~1.bin", "a.bin", "d.txt"]);
        fs::create_dir_all(folder.join("Папка")).unwrap();
        fs::write(folder.join("Папка/файл.txt"), b"x").unwrap();
        fs::write(folder.join("Папка/b~1.bin"), b"x").unwrap();
        same_as_single_questions(&folder, &other).unwrap();
        same_as_single_questions(&folder, &meta).unwrap();
        // A name the drive may take for an ASCII one: the folder's list is not trusted with it.
        fs::write(folder.join("ſub.bin"), b"x").unwrap();
        same_as_single_questions(&folder, &meta_of(&["sub.bin", "a.bin"])).unwrap();
    }

    #[test]
    fn what_the_single_questions_refuse_is_refused_in_the_same_words() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Pack");
        let meta = meta_of(&["a.bin", "sub/b.bin"]);
        fs::create_dir_all(&folder).unwrap();
        // Both names of one file.
        fs::write(folder.join("a.bin"), b"x").unwrap();
        fs::write(folder.join("a.bin.!qB"), b"x").unwrap();
        assert!(same_as_single_questions(&folder, &meta).is_err());
        fs::remove_file(folder.join("a.bin.!qB")).unwrap();
        // A file where a folder belongs, a folder where a file belongs.
        fs::write(folder.join("sub"), b"x").unwrap();
        assert!(same_as_single_questions(&folder, &meta).is_err());
        fs::remove_file(folder.join("sub")).unwrap();
        fs::create_dir_all(folder.join("sub/b.bin")).unwrap();
        assert!(same_as_single_questions(&folder, &meta).is_err());
        fs::remove_dir(folder.join("sub/b.bin")).unwrap();
        same_as_single_questions(&folder, &meta).unwrap();
        // The folder is a file; two files of the torrent with one name.
        assert!(same_as_single_questions(&folder.join("a.bin"), &meta).is_err());
        let twice = meta_of(&["x.bin", "X.BIN"]);
        if cfg!(any(windows, target_os = "macos")) {
            assert!(same_as_single_questions(&folder, &twice).is_err());
        }
    }

    /// A link inside a download's folder is refused as before; the folder itself may be one.
    #[cfg(windows)]
    #[test]
    fn a_junction_inside_is_refused_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        fs::create_dir_all(real.join("sub")).unwrap();
        fs::write(real.join("sub/b.bin"), b"x").unwrap();
        let junction = |at: &Path| {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(at)
                .arg(&real)
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(made.success());
        };
        let meta = meta_of(&["a.bin", "sub/b.bin"]);
        let chosen = dir.path().join("chosen");
        junction(&chosen);
        same_as_single_questions(&chosen, &meta).unwrap();
        let plain = dir.path().join("plain");
        fs::create_dir(&plain).unwrap();
        junction(&plain.join("sub"));
        let error = same_as_single_questions(&plain, &meta).unwrap_err();
        assert!(format!("{error:#}").contains("Unsafe download path"), "{error:#}");
    }
}
