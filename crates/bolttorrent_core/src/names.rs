//! The names the files of a torrent have on the disk in place of its own: what renaming a file or
//! a folder changes, whether two files would meet, and the names chosen before a torrent is added
//! (issue #40). A rename of a torrent in the list (`Engine::rename_path`) and one in the add dialog
//! go by the same rules. Only names change: the torrent's data and its info hash stay as they are,
//! and a file never leaves its folder.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

use anyhow::{Context, ensure};

use crate::{
    disk::{Endings, checked_suffix, names_of, validate_file_name_with},
    preflight::Metainfo,
};

/// What renaming `from` (a file's path, or a folder: the path shared by the files under it) to
/// `new_name` changes among `files` (index, path): the new path of every file it moves. Refused
/// when the name is not valid or when two files would end up with the same path (Windows ignores
/// case), or a file where a folder is. `ending` marks the unfinished files: no name ends in it.
pub(crate) fn plan(
    files: &[(usize, &[String])],
    from: &[String],
    new_name: &str,
    ending: &str,
) -> anyhow::Result<Vec<(usize, Vec<String>)>> {
    validate_file_name_with(new_name, ending)?;
    let moved = moved(files, from, |_| new_name.to_owned())?;
    if from.last().is_some_and(|name| name == new_name) {
        return Ok(Vec::new());
    }
    no_clash(files, &moved)?;
    Ok(moved)
}

/// The files at `from`, each with the last part of `from` in its path replaced by `name` (the
/// file's index).
fn moved(
    files: &[(usize, &[String])],
    from: &[String],
    name: impl Fn(usize) -> String,
) -> anyhow::Result<Vec<(usize, Vec<String>)>> {
    ensure!(!from.is_empty(), "Choose a file or a folder to rename");
    let depth = from.len();
    let is_file = files.iter().any(|(_, path)| *path == from);
    let moved: Vec<(usize, Vec<String>)> = files
        .iter()
        .filter(|(_, path)| {
            if is_file {
                *path == from
            } else {
                path.len() > depth && path[..depth] == *from
            }
        })
        .map(|(index, path)| {
            let mut path = path.to_vec();
            path[depth - 1] = name(*index);
            (*index, path)
        })
        .collect();
    ensure!(!moved.is_empty(), "No such file or folder in the torrent");
    Ok(moved)
}

/// One name per file and no file where a folder is, once the files of `moved` have their new
/// paths. As the drive compares names: without case.
fn no_clash(files: &[(usize, &[String])], moved: &[(usize, Vec<String>)]) -> anyhow::Result<()> {
    let moved: HashMap<usize, &[String]> = moved.iter().map(|(i, p)| (*i, p.as_slice())).collect();
    let paths = files.iter().map(|(i, path)| moved.get(i).copied().unwrap_or(path));
    // No name has a "\": the parts of a path never run into one another.
    let keyed: Vec<(String, &[String])> =
        paths.map(|path| (path.join("\\").to_lowercase(), path)).collect();
    let mut names: HashSet<&str> = HashSet::with_capacity(keyed.len());
    for (key, path) in &keyed {
        ensure!(
            names.insert(key),
            "The torrent already has a file named \"{}\"",
            path.join("\\")
        );
    }
    for (key, path) in &keyed {
        for (depth, (end, _)) in key.match_indices('\\').enumerate() {
            ensure!(
                !names.contains(&key[..end]),
                "\"{}\" would be both a file and a folder",
                path[..=depth].join("\\")
            );
        }
    }
    Ok(())
}

/// The names of `AddOptions::renames` for the torrent `meta`, checked like a rename of one in the
/// list; those that are its own are left out.
pub(crate) fn for_add(
    meta: &Metainfo,
    asked: BTreeMap<usize, Vec<String>>,
    ending: &str,
) -> anyhow::Result<BTreeMap<usize, Vec<String>>> {
    let mut chosen = BTreeMap::new();
    for (index, path) in asked {
        let own = meta
            .files
            .binary_search_by_key(&index, |f| f.index)
            .map(|at| &meta.files[at].path)
            .ok()
            // Only names change: a file stays in its folder.
            .filter(|own| own.len() == path.len())
            .context("No such file or folder in the torrent")?;
        for (name, own) in path.iter().zip(own) {
            if name != own {
                validate_file_name_with(name, ending)?;
            }
        }
        if path != *own {
            chosen.insert(index, path);
        }
    }
    if !chosen.is_empty() {
        let files: Vec<(usize, &[String])> =
            meta.files.iter().map(|f| (f.index, f.path.as_slice())).collect();
        let moved: Vec<(usize, Vec<String>)> =
            chosen.iter().map(|(i, path)| (*i, path.clone())).collect();
        no_clash(&files, &moved)?;
    }
    Ok(chosen)
}

/// The files of a torrent that is not added yet and the names they get: the torrent's own to
/// begin with. A path names a file, or a folder by the part its files share.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileNames {
    own: BTreeMap<usize, Vec<String>>,
    /// Only those that differ from the torrent's own (`AddOptions::renames`).
    chosen: BTreeMap<usize, Vec<String>>,
    /// What marks the unfinished files, when it is not the usual one.
    ending: Option<String>,
}

impl FileNames {
    pub fn new(files: impl IntoIterator<Item = (usize, Vec<String>)>) -> Self {
        Self {
            own: files.into_iter().collect(),
            chosen: BTreeMap::new(),
            ending: None,
        }
    }

    /// The ending unfinished files get (`Settings::incomplete_suffix`): no name can end in it.
    pub fn with_ending(mut self, ending: &str) -> Self {
        self.ending = Some(ending.to_owned());
        self
    }

    /// The files that have another path than the torrent's own, with it.
    pub fn chosen(&self) -> &BTreeMap<usize, Vec<String>> {
        &self.chosen
    }

    /// The path of a file as it is named now.
    pub fn path(&self, index: usize) -> Option<&[String]> {
        self.chosen
            .get(&index)
            .or_else(|| self.own.get(&index))
            .map(Vec::as_slice)
    }

    fn files(&self) -> Vec<(usize, &[String])> {
        self.own
            .iter()
            .map(|(i, own)| (*i, self.chosen.get(i).unwrap_or(own).as_slice()))
            .collect()
    }

    /// Gives the file or the folder at `at` another name. Its own name typed again puts it back.
    /// Nothing changes when the name is refused.
    pub fn rename(&mut self, at: &[String], new_name: &str) -> anyhow::Result<()> {
        let files = self.files();
        let back = moved(&files, at, |index| self.own[&index][at.len() - 1].clone())?;
        let moved = if back.iter().all(|(_, path)| path[at.len() - 1] == new_name) {
            // The torrent may have a name nobody could choose.
            no_clash(&files, &back)?;
            back
        } else {
            plan(&files, at, new_name, checked_suffix(self.ending.as_deref()))?
        };
        self.take(moved);
        Ok(())
    }

    /// The file or the folder at `at` gets the torrent's own name again; what lies in the folder
    /// keeps the names it has. Refused when another file has taken that name.
    pub fn put_back(&mut self, at: &[String]) -> anyhow::Result<()> {
        let files = self.files();
        let moved = moved(&files, at, |index| self.own[&index][at.len() - 1].clone())?;
        no_clash(&files, &moved)?;
        self.take(moved);
        Ok(())
    }

    fn take(&mut self, moved: Vec<(usize, Vec<String>)>) {
        for (index, path) in moved {
            if self.own.get(&index) == Some(&path) {
                self.chosen.remove(&index);
            } else {
                self.chosen.insert(index, path);
            }
        }
    }

    /// The torrent's own name of the file or the folder at `at`, when it has another one now.
    pub fn own_name(&self, at: &[String]) -> Option<&str> {
        let last = at.len().checked_sub(1)?;
        self.chosen.iter().find_map(|(index, path)| {
            let own = &self.own[index][last..];
            (path.starts_with(at) && own.first() != at.last()).then(|| own[0].as_str())
        })
    }

    /// The torrent's own name of file `index`, when it has another one now (its folders aside).
    pub fn own_file_name(&self, index: usize) -> Option<&str> {
        let own = self.own.get(&index)?.last()?;
        (self.chosen.get(&index)?.last()? != own).then_some(own)
    }

    /// The folders that have another name than the torrent's own, by their paths now: what they
    /// are called in the torrent. All of them at once, for a list with thousands of files.
    pub fn folders(&self) -> HashMap<Vec<String>, String> {
        let mut folders = HashMap::new();
        for (index, path) in &self.chosen {
            let own = &self.own[index];
            for depth in 0..path.len().saturating_sub(1) {
                if path[depth] != own[depth] && !folders.contains_key(&path[..=depth]) {
                    folders.insert(path[..=depth].to_vec(), own[depth].clone());
                }
            }
        }
        folders
    }
}

/// Where the ending of a file's name begins: what stands before it is what a rename is mostly
/// about, so the box begins with that part selected. "x.tar.gz" ends with ".tar.gz"; a name
/// without an ending, or that is all ending (".hidden"), is one whole.
pub fn stem_len(name: &str) -> usize {
    match name.rfind('.') {
        None | Some(0) => name.len(),
        Some(dot) => {
            let before = &name[..dot];
            let tar = before.len().saturating_sub(4);
            match before.get(tar..) {
                Some(end) if tar > 0 && end.eq_ignore_ascii_case(".tar") => tar,
                _ => dot,
            }
        }
    }
}

/// This many of the names looked for in one folder are asked about one by one; for more the
/// folder is read once.
const ASK_UP_TO: usize = 4;

/// Which of `files` (index, path) lie in `folder` already under the names they are to get, or
/// under the ones of their unfinished parts (`ending`), with the size they have there. A download put there
/// checks them, keeps what is its own and writes over the rest. Waits for the disk; what it cannot
/// see counts as not there.
pub fn already_there(
    folder: &Path,
    files: &[(usize, Vec<String>)],
    ending: &str,
) -> Vec<(usize, u64)> {
    let endings = Endings::only(checked_suffix(Some(ending)));
    if !std::fs::metadata(folder).is_ok_and(|m| m.is_dir()) {
        return Vec::new();
    }
    let mut folders: BTreeMap<&[String], Vec<(usize, &String)>> = BTreeMap::new();
    for (index, path) in files {
        if let Some((name, parents)) = path.split_last() {
            folders.entry(parents).or_default().push((*index, name));
        }
    }
    let mut there = Vec::new();
    for (parents, names) in folders {
        let dir = folder.join(parents.iter().collect::<PathBuf>());
        let is_there = |path: PathBuf| {
            std::fs::metadata(path).ok().filter(|m| m.is_file()).map(|m| m.len())
        };
        if names.len() <= ASK_UP_TO {
            there.extend(names.into_iter().filter_map(|(index, name)| {
                let both = names_of(&dir.join(name), &endings);
                Some((index, both.into_iter().find_map(is_there)?))
            }));
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let on_disk: HashSet<String> = entries
            .flatten()
            .filter_map(|e| Some(as_compared(e.file_name().to_str()?)))
            .collect();
        for (index, name) in names {
            let both = names_of(Path::new(name), &endings);
            let found = both
                .iter()
                .filter(|n| on_disk.contains(&as_compared(&n.to_string_lossy())))
                .find_map(|n| is_there(dir.join(n)));
            there.extend(found.map(|size| (index, size)));
        }
    }
    there.sort_unstable();
    there
}

/// A name the way the drive compares names: Windows and a Mac ignore case.
fn as_compared(name: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(s: &str) -> Vec<String> {
        s.split('/').map(str::to_owned).collect()
    }

    fn names(files: &[&str]) -> FileNames {
        FileNames::new(files.iter().enumerate().map(|(i, f)| (i * 2, path(f))))
    }

    fn now(n: &FileNames) -> Vec<String> {
        n.files().iter().map(|(_, p)| p.join("/")).collect()
    }

    fn sample() -> FileNames {
        names(&["Sample/a-sample.mkv", "a.mkv", "a.nfo", "Sample/deep/b.txt"])
    }

    #[test]
    fn a_file_and_the_folders_over_it_are_renamed_and_put_back_apart() {
        let mut n = sample();
        assert!(n.chosen().is_empty() && n.folders().is_empty());
        n.rename(&path("a.mkv"), "Film.mkv").unwrap();
        n.rename(&path("Sample"), "Пример").unwrap();
        n.rename(&path("Пример/deep"), "low").unwrap();
        n.rename(&path("Пример/low/b.txt"), "c.txt").unwrap();
        assert_eq!(
            now(&n),
            ["Пример/a-sample.mkv", "Film.mkv", "a.nfo", "Пример/low/c.txt"]
        );
        assert_eq!(n.path(2), Some(path("Film.mkv").as_slice()));
        assert_eq!(n.path(3), None, "only the torrent's indexes");
        assert_eq!(n.own_name(&path("Film.mkv")), Some("a.mkv"));
        assert_eq!(n.own_name(&path("Пример")), Some("Sample"));
        assert_eq!(n.own_name(&path("Пример/a-sample.mkv")), None, "only its folder has another");
        assert_eq!(n.own_name(&path("a.nfo")), None);
        assert_eq!(n.own_file_name(2), Some("a.mkv"));
        assert_eq!((n.own_file_name(0), n.own_file_name(4)), (None, None));
        let folders = n.folders();
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[&path("Пример/low")], "deep");

        // The folder goes back; the file in it keeps the name it was given.
        n.put_back(&path("Пример")).unwrap();
        assert_eq!(n.path(6), Some(path("Sample/low/c.txt").as_slice()));
        n.put_back(&path("Sample/low/c.txt")).unwrap();
        // The own name typed again is the same as putting it back.
        n.rename(&path("Sample/low"), "deep").unwrap();
        n.rename(&path("Film.mkv"), "a.mkv").unwrap();
        assert_eq!(n, sample());
    }

    #[test]
    fn a_name_that_cannot_be_leaves_everything_as_it_was() {
        let mut n = sample();
        for bad in ["", " ", ".", "..", "x/y", "x\\y", "a:b", "end.", "end ", "x.!qB"] {
            assert!(n.rename(&path("a.mkv"), bad).is_err(), "{bad:?}");
        }
        // Reserved by Windows; a name like any other on a Mac.
        #[cfg(windows)]
        assert!(n.rename(&path("a.mkv"), "NUL.txt").is_err());
        let taken = n.rename(&path("a.mkv"), "A.NFO").unwrap_err().to_string();
        assert_eq!(taken, "The torrent already has a file named \"a.nfo\"");
        let folder = n.rename(&path("a.mkv"), "sample").unwrap_err().to_string();
        assert!(folder.contains("would be both a file and a folder"), "{folder}");
        assert!(n.rename(&path("nothing"), "x").is_err());
        assert_eq!(n, sample());
        // The same name again, or only its case.
        n.rename(&path("a.mkv"), "a.mkv").unwrap();
        assert!(n.chosen().is_empty());
        n.rename(&path("a.mkv"), "A.mkv").unwrap();
        assert_eq!(n.own_name(&path("A.mkv")), Some("a.mkv"));
    }

    #[test]
    fn a_name_taken_meanwhile_is_not_put_back() {
        let mut n = sample();
        n.rename(&path("a.mkv"), "b.mkv").unwrap();
        n.rename(&path("a.nfo"), "a.mkv").unwrap();
        let before = n.clone();
        assert!(n.put_back(&path("b.mkv")).is_err());
        assert_eq!(n, before);
        n.put_back(&path("a.mkv")).unwrap();
        n.put_back(&path("b.mkv")).unwrap();
        assert_eq!(n, sample());
    }

    /// Two folders given one name are one folder; put back, each file goes to its own again.
    #[test]
    fn folders_put_together_come_apart_again() {
        let own = names(&["A/1", "B/2", "C/1"]);
        let mut n = own.clone();
        n.rename(&path("A"), "B").unwrap();
        assert_eq!(now(&n), ["B/1", "B/2", "C/1"]);
        assert!(n.rename(&path("C"), "B").is_err(), "both have a file 1");
        assert_eq!(n.own_name(&path("B")), Some("A"));
        let mut together = n.clone();
        n.put_back(&path("B")).unwrap();
        assert_eq!(n, own);
        // Named by hand, the whole folder goes, also by the name one part of it had.
        together.rename(&path("B"), "A").unwrap();
        assert_eq!(now(&together), ["A/1", "A/2", "C/1"]);
    }

    /// The torrent's own name is taken again even if nobody could choose it.
    #[test]
    fn an_own_name_that_could_not_be_typed_can_be_put_back() {
        let odd = "x".repeat(254);
        let mut n = names(&[&odd]);
        n.rename(&path(&odd), "short").unwrap();
        assert!(names(&["y"]).rename(&path("y"), &odd).is_err());
        n.rename(&path("short"), &odd).unwrap();
        assert!(n.chosen().is_empty());
    }

    #[test]
    fn thousands_of_files_are_renamed_at_once() {
        let files: Vec<String> = (0..20_000).map(|i| format!("all/{}/f{i}.bin", i % 50)).collect();
        let mut n = names(&files.iter().map(String::as_str).collect::<Vec<_>>());
        n.rename(&path("all"), "everything").unwrap();
        n.rename(&path("everything/7"), "seven").unwrap();
        n.rename(&path("everything/seven/f7.bin"), "x.bin").unwrap();
        assert!(n.rename(&path("everything/seven/x.bin"), "f57.bin").is_err());
        assert_eq!(n.folders().len(), 2);
        assert_eq!(n.chosen().len(), 20_000);
        n.put_back(&path("everything")).unwrap();
        assert_eq!(n.chosen().len(), 400);
    }

    #[test]
    fn the_ending_of_a_name_is_told_from_the_rest() {
        let stem = |n: &'static str| &n[..stem_len(n)];
        assert_eq!(stem("Film.2026.mkv"), "Film.2026");
        assert_eq!(stem("src.tar.gz"), "src");
        assert_eq!(stem("src.TAR.xz"), "src");
        assert_eq!(stem("Серия.mkv"), "Серия");
        assert_eq!(stem("Ё.tar.gz"), "Ё");
        for whole in ["README", ".hidden", "", "."] {
            assert_eq!(stem(whole), whole);
        }
        assert_eq!(stem(".tar.gz"), ".tar");
    }

    #[test]
    fn the_chosen_ending_of_unfinished_files_is_kept_free_and_looked_for() {
        let mut names = FileNames::new([(0, path("one.bin"))]).with_ending(".part");
        assert!(names.rename(&path("one.bin"), "two.part").is_err());
        names.rename(&path("one.bin"), "two.bin").unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("two.bin.part"), b"abc").unwrap();
        let files = [(0, path("two.bin"))];
        assert_eq!(already_there(dir.path(), &files, ".part"), [(0, 3)]);
        assert!(already_there(dir.path(), &files, ".!qB").is_empty());
    }

    #[test]
    fn files_already_in_the_folder_are_found_by_their_new_names() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(root.join("a folder.bin")).unwrap();
        for (name, size) in [("one.bin", 3), ("sub/two.bin.!qB", 5), ("other", 1), ("4", 4)] {
            std::fs::write(root.join(name), vec![0u8; size]).unwrap();
        }
        let look = |files: &[&str]| {
            let files: Vec<_> = files.iter().enumerate().map(|(i, f)| (i, path(f))).collect();
            already_there(root, &files, ".!qB")
        };
        assert_eq!(look(&["one.bin", "sub/two.bin", "gone/x"]), [(0, 3), (1, 5)]);
        // Enough of them in one folder: it is read once, and says the same.
        let many = ["x1", "one.bin", "x2", "x3", "4", "a folder.bin", "x4"];
        assert_eq!(look(&many), [(1, 3), (4, 4)]);
        if cfg!(any(windows, target_os = "macos")) {
            assert_eq!(look(&["ONE.bin"]), [(0, 3)]);
            assert_eq!(look(&["x1", "ONE.bin", "x2", "x3", "x5"]), [(1, 3)]);
        }
        assert!(already_there(&root.join("nowhere"), &[(0, path("one.bin"))], ".!qB").is_empty());
    }
}
