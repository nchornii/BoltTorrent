//! The folders a copy of the settings names, on this computer: which are here, where the user says
//! the others are, and what waits for each that is still missing.
//!
//! A copy can come from another system: `D:\Films` is no folder on a Mac, nor `/Users/me/Films` on
//! Windows, so its paths are taken apart here by their own rules, not by this system's.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// Whose folder is missing.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FolderOf {
    Downloads,
    Completed,
    Incomplete,
    CopyAdded,
    CopyFinished,
    Watch,
    LogFile,
    Blocklist,
    Category(String),
    Rule(String),
}

/// A folder of a copy that something needs and that is not on this computer.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderGap {
    pub folder: String,
    /// The folder is here, but the files of these torrents are not in it.
    pub there: bool,
    /// Torrents that expect their files in it.
    pub torrents: usize,
    /// The settings, categories and rules that name it.
    pub of: Vec<FolderOf>,
}

/// More missing folders than this are shown by what they have in common.
const MANY: usize = 8;

/// An absolute path in its parts, the drive, the share or `/` first; None when it is not one on any
/// system.
fn parts(path: &str) -> Option<Vec<String>> {
    let split = |rest: &str, seps: &[char]| -> Vec<String> {
        rest.split(seps).filter(|p| !p.is_empty()).map(str::to_owned).collect()
    };
    // The long form Windows also writes.
    let path = path
        .strip_prefix(r"\\?\UNC\")
        .map(|p| format!(r"\\{p}"))
        .unwrap_or_else(|| path.strip_prefix(r"\\?\").unwrap_or(path).to_owned());
    if path.starts_with(r"\\") || path.starts_with("//") {
        let mut all = split(&path, &['\\', '/']);
        if all.len() < 2 {
            return None;
        }
        let rest = all.split_off(2);
        return Some(std::iter::once(format!(r"\\{}\{}", all[0], all[1])).chain(rest).collect());
    }
    let bytes = path.as_bytes();
    if bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && bytes.get(2).is_none_or(|b| matches!(b, b'\\' | b'/'))
    {
        let drive = path[..1].to_uppercase() + ":";
        return Some(std::iter::once(drive).chain(split(&path[2..], &['\\', '/'])).collect());
    }
    path.starts_with('/')
        .then(|| std::iter::once("/".to_owned()).chain(split(&path, &['/'])).collect())
}

/// The path these parts are of, as its own system writes it.
fn joined(parts: &[String]) -> String {
    let Some((root, rest)) = parts.split_first() else {
        return String::new();
    };
    match root.as_str() {
        "/" => format!("/{}", rest.join("/")),
        _ if rest.is_empty() && root.ends_with(':') => format!("{root}\\"),
        _ => parts.join("\\"),
    }
}

/// How many parts both begin with. Windows and a Mac's drive take no notice of the case.
fn common(a: &[String], b: &[String]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x.to_lowercase() == y.to_lowercase()).count()
}

/// The last part of a path of any system.
pub(super) fn last_part(path: &Path) -> Option<String> {
    let mut all = parts(&path.to_string_lossy())?;
    (all.len() > 1).then(|| all.pop()).flatten()
}

/// The folder a path of any system is in.
pub(super) fn above(path: &Path) -> PathBuf {
    let mut all = parts(&path.to_string_lossy()).unwrap_or_default();
    if all.len() > 1 {
        all.pop();
    }
    if all.is_empty() { path.to_owned() } else { joined(&all).into() }
}

/// A folder on another computer (`\\server\share`), which is not asked for a look: the file of
/// somebody else must not make this computer reach out before it is imported.
pub(super) fn is_network(path: &Path) -> bool {
    let text = path.to_string_lossy();
    (text.starts_with(r"\\") && !text.starts_with(r"\\?\")) || text.starts_with("//")
        || text.starts_with(r"\\?\UNC\")
}

#[derive(Default)]
pub(super) struct Places {
    /// A folder of the copy and the one here in its place, both as the user chose them.
    maps: Vec<(Vec<String>, PathBuf)>,
    /// Folders asked about already.
    known: RefCell<HashMap<PathBuf, bool>>,
    gaps: Vec<FolderGap>,
}

impl Places {
    pub(super) fn new(maps: &[(String, PathBuf)]) -> Self {
        Self {
            maps: maps
                .iter()
                .filter(|(_, to)| to.is_absolute())
                .filter_map(|(from, to)| Some((parts(from)?, to.clone())))
                .collect(),
            ..Self::default()
        }
    }

    /// Whether the folder is on this computer. One on the network counts as here.
    pub(super) fn is_here(&self, folder: &Path) -> bool {
        if !folder.is_absolute() {
            return false;
        }
        if is_network(folder) {
            return true;
        }
        if let Some(known) = self.known.borrow().get(folder) {
            return *known;
        }
        let here = folder.is_dir();
        self.known.borrow_mut().insert(folder.to_owned(), here);
        here
    }

    /// Where `path` is by the folders the user chose, tried in their order until `found` says yes.
    /// None: none of them has it; then the last place they lead to is returned too, to be shown
    /// and mapped on.
    pub(super) fn find(&self, path: &Path, found: impl Fn(&Path) -> bool) -> Result<PathBuf, PathBuf> {
        let mut at = path.to_owned();
        if found(&at) {
            return Ok(at);
        }
        for (from, to) in &self.maps {
            let Some(all) = parts(&at.to_string_lossy()) else {
                break;
            };
            let same = common(&all, from);
            if same == from.len() {
                at = all[same..].iter().fold(to.clone(), |p, c| p.join(c));
                if found(&at) {
                    return Ok(at);
                }
                continue;
            }
            // `D:\Media\Films` became `E:\Media\Films`: `D:\Media\Music` is probably in
            // `E:\Media\Music`, and is taken there if it is.
            let Some(target) = parts(&to.to_string_lossy()) else {
                continue;
            };
            let tail = from
                .iter()
                .rev()
                .zip(target.iter().rev())
                .take_while(|(a, b)| a.to_lowercase() == b.to_lowercase())
                .count()
                .min(from.len() - 1);
            for keep in from.len() - tail..from.len() {
                if same < keep {
                    continue;
                }
                let up = from.len() - keep;
                let Some(base) = to.ancestors().nth(up) else {
                    continue;
                };
                let guess = all[keep..].iter().fold(base.to_owned(), |p, c| p.join(c));
                if found(&guess) {
                    return Ok(guess);
                }
            }
        }
        Err(at)
    }

    /// The folder `path` of the copy here, or None: then it is told as missing, for `of`.
    pub(super) fn folder(&mut self, path: &str, of: FolderOf) -> Option<PathBuf> {
        match self.find(Path::new(path.trim()), |p| self.is_here(p)) {
            Ok(here) => Some(here),
            Err(at) => {
                self.missing(&at, false).of.push(of);
                None
            }
        }
    }

    /// The files of a torrent are not in `folder`.
    pub(super) fn torrent(&mut self, folder: &Path) {
        let there = self.is_here(folder);
        self.missing(folder, there).torrents += 1;
    }

    fn missing(&mut self, folder: &Path, there: bool) -> &mut FolderGap {
        let text = folder.to_string_lossy();
        let all = parts(&text).unwrap_or_else(|| vec![text.into_owned()]);
        let folder = joined(&all);
        let at = self
            .gaps
            .iter()
            .position(|g| g.there == there && g.folder.to_lowercase() == folder.to_lowercase());
        let at = at.unwrap_or_else(|| {
            self.gaps.push(FolderGap { folder, there, ..FolderGap::default() });
            self.gaps.len() - 1
        });
        &mut self.gaps[at]
    }

    /// The missing folders, those of the most torrents first. Of very many, those that share what
    /// is missing of their path are told as one.
    pub(super) fn gaps(self) -> Vec<FolderGap> {
        let Self { known, gaps, .. } = self;
        let mut out = gaps;
        if out.len() > MANY {
            let here = |path: &str| {
                let path = Path::new(path);
                let known = known.borrow().get(path).copied();
                known.unwrap_or_else(|| path.is_absolute() && !is_network(path) && path.is_dir())
            };
            // The part of its path that is missing begins here.
            let top = |g: &FolderGap| {
                let all = parts(&g.folder).unwrap_or_default();
                let depth = (1..all.len()).find(|&n| !here(&joined(&all[..n]))).unwrap_or(all.len());
                joined(&all[..depth])
            };
            let mut groups: Vec<(String, FolderGap)> = Vec::new();
            for gap in out {
                let key = if gap.there { gap.folder.clone() } else { top(&gap) };
                match groups.iter_mut().find(|(k, g)| *k == key && g.there == gap.there) {
                    Some((_, group)) => {
                        let (a, b) = (parts(&group.folder), parts(&gap.folder));
                        if let (Some(a), Some(b)) = (a, b) {
                            group.folder = joined(&a[..common(&a, &b).max(1)]);
                        }
                        group.torrents += gap.torrents;
                        group.of.extend(gap.of);
                    }
                    None => groups.push((key, gap)),
                }
            }
            out = groups.into_iter().map(|(_, g)| g).collect();
        }
        out.sort_by(|a, b| b.torrents.cmp(&a.torrents).then_with(|| a.folder.cmp(&b.folder)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(path: &str) -> Vec<String> {
        parts(path).unwrap_or_default()
    }

    #[test]
    fn paths_of_both_systems_are_taken_apart() {
        assert_eq!(of(r"d:\Films\New"), ["D:", "Films", "New"]);
        assert_eq!(of(r"D:/Films//New/"), ["D:", "Films", "New"]);
        assert_eq!(of(r"\\?\D:\Films"), ["D:", "Films"]);
        assert_eq!(of(r"\\nas\share\Films"), [r"\\nas\share", "Films"]);
        assert_eq!(of(r"\\?\UNC\nas\share\Films"), [r"\\nas\share", "Films"]);
        assert_eq!(of("/Users/me/a\\b"), ["/", "Users", "me", "a\\b"]);
        assert_eq!(of("/"), ["/"]);
        for not in ["", "Films", "D:Films", r"\\nas", "é:\\x", "."] {
            assert_eq!(parts(not), None, "{not}");
        }
        for path in [r"D:\Films\New", r"D:\", r"\\nas\share\Films", "/Users/me", "/"] {
            assert_eq!(joined(&of(path)), path);
        }
        assert_eq!(last_part(Path::new(r"D:\Films\Set")).as_deref(), Some("Set"));
        assert_eq!(last_part(Path::new("/Films/Set")).as_deref(), Some("Set"));
        assert_eq!(last_part(Path::new(r"D:\")), None);
        assert_eq!(above(Path::new(r"D:\Films\Set")), Path::new(r"D:\Films"));
        assert_eq!(above(Path::new("/Films")), Path::new("/"));
    }

    #[test]
    fn a_chosen_folder_takes_what_was_under_the_missing_one() {
        let dir = tempfile::tempdir().unwrap();
        let films = dir.path().join("Media").join("Films");
        std::fs::create_dir_all(films.join("Set")).unwrap();
        let music = dir.path().join("Media").join("Music");
        std::fs::create_dir_all(&music).unwrap();
        for from in [r"Q:\Media\Films", "/Volumes/Q/Media/Films"] {
            let sep = if from.starts_with('/') { "/" } else { "\\" };
            let map = [(from.to_uppercase(), films.clone())];
            let mut places = Places::new(&map);
            let set = format!("{from}{sep}Set");
            let here = |p: &Path| p.is_absolute() && p.is_dir();
            assert_eq!(places.find(Path::new(&set), here), Ok(films.join("Set")));
            // One beside it follows, as it is there.
            let beside = from.replace("Films", "Music");
            assert_eq!(places.folder(&beside, FolderOf::Downloads), Some(music.clone()));
            // One that is not there is told with where it was looked for.
            let gone = format!("{from}{sep}Gone");
            assert_eq!(places.folder(&gone, FolderOf::Watch), None);
            places.torrent(&films.join("Gone"));
            places.torrent(&films);
            let gaps = places.gaps();
            assert_eq!(gaps.len(), 2, "{gaps:?}");
            let gone = gaps.iter().find(|g| !g.there).unwrap();
            assert_eq!(gone.folder, films.join("Gone").display().to_string());
            assert_eq!((gone.torrents, gone.of.clone()), (1, vec![FolderOf::Watch]));
            assert_eq!(gaps.iter().find(|g| g.there).unwrap().torrents, 1);
        }
    }

    /// A folder that is here stays, whatever the user chose for another.
    #[test]
    fn a_folder_that_is_here_is_not_moved() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut places = Places::new(&[(a.display().to_string(), b)]);
        assert_eq!(places.folder(&a.display().to_string(), FolderOf::Downloads), Some(a));
        assert!(places.gaps().is_empty());
    }

    #[test]
    fn a_network_folder_is_taken_without_a_look() {
        let mut places = Places::new(&[]);
        assert!(is_network(Path::new(r"\\no-such-server\share\Films")));
        assert!(!is_network(Path::new(r"\\?\D:\Films")));
        #[cfg(windows)]
        assert!(places.folder(r"\\no-such-server\share\Films", FolderOf::Downloads).is_some());
        assert_eq!(places.folder("", FolderOf::Downloads), None);
    }

    #[test]
    fn very_many_missing_folders_are_told_by_what_they_share() {
        let mut places = Places::new(&[]);
        for n in 0..20 {
            assert_eq!(places.folder(&format!(r"Q:\Media\{n}"), FolderOf::Category(n.to_string())), None);
        }
        assert_eq!(places.folder("/other/place", FolderOf::Downloads), None);
        let gaps = places.gaps();
        let names: Vec<&str> = gaps.iter().map(|g| g.folder.as_str()).collect();
        assert_eq!(names, ["/other/place", r"Q:\Media"]);
        assert_eq!(gaps[1].of.len(), 20);
    }
}
