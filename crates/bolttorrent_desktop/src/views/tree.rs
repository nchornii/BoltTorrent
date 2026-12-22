//! The grouping of components/FileTree.tsx (rqbit's FileListInput): files by their folders,
//! folders first, names in natural order, a single top folder unwrapped.

use std::{cmp::Ordering, collections::HashMap};

/// A file of the tree: its index in the torrent and where it sits.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeFile {
    pub index: u32,
    pub path: Vec<String>,
    pub length: u64,
    /// None when progress does not apply.
    pub have: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// "root", "root.0", "root.0.2": stable while the file list is the same.
    pub id: String,
    pub name: String,
    pub dirs: Vec<Node>,
    pub files: Vec<TreeFile>,
}

impl Node {
    /// Every file under this folder, deepest folders first, as FileTree.tsx's `all`.
    pub fn all(&self) -> Vec<&TreeFile> {
        let mut out: Vec<&TreeFile> = self.dirs.iter().flat_map(|d| d.all()).collect();
        out.extend(self.files.iter());
        out
    }

    /// The first of [`Self::all`].
    pub fn first(&self) -> Option<&TreeFile> {
        self.dirs
            .iter()
            .find_map(Node::first)
            .or_else(|| self.files.first())
    }

    /// The folder's path in the torrent: its id counts the folders down to it.
    pub fn path(&self) -> Option<Vec<String>> {
        let depth = self.id.matches('.').count();
        self.first()
            .and_then(|f| f.path.get(..depth))
            .filter(|p| p.last() == Some(&self.name))
            .map(<[String]>::to_vec)
    }

    /// The folder with this path below this one (`build_whole`'s top).
    pub fn at(&self, path: &[String]) -> Option<&Node> {
        let (first, rest) = path.split_first()?;
        let dir = self.dirs.iter().find(|d| d.name == *first)?;
        if rest.is_empty() { Some(dir) } else { dir.at(rest) }
    }

    /// This folder or the one under it with this id.
    pub fn find(&self, id: &str) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        self.dirs
            .iter()
            .find(|d| {
                id.strip_prefix(d.id.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })?
            .find(id)
    }
}

/// Names compared the way `localeCompare(.., { numeric: true })` does: digit runs by value,
/// the rest without case.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(&c) = it.peek() {
                        if !c.is_ascii_digit() {
                            break;
                        }
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (m, n) = (take(&mut x), take(&mut y));
                let (mt, nt) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let o = mt.len().cmp(&nt.len()).then_with(|| mt.cmp(nt));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c
                    .to_lowercase()
                    .cmp(d.to_lowercase())
                    .then_with(|| c.is_uppercase().cmp(&d.is_uppercase()));
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

fn inner(name: String, id: String, list: Vec<TreeFile>, depth: usize) -> Node {
    let mut direct: Vec<TreeFile> = Vec::new();
    let mut groups: Vec<(String, Vec<TreeFile>)> = Vec::new();
    // Where each folder's group stands: looked up once a file, however many folders there are.
    let mut known: HashMap<String, usize> = HashMap::new();
    for f in list {
        if depth + 1 >= f.path.len() {
            direct.push(f);
        } else {
            match known.get(&f.path[depth]) {
                Some(i) => groups[*i].1.push(f),
                None => {
                    let k = f.path[depth].clone();
                    known.insert(k.clone(), groups.len());
                    groups.push((k, vec![f]));
                }
            }
        }
    }
    let leaf = |f: &TreeFile| f.path.get(depth).cloned().unwrap_or_default();
    direct.sort_by(|a, b| natural(&leaf(a), &leaf(b)));
    groups.sort_by(|a, b| natural(&a.0, &b.0));
    Node {
        name,
        dirs: groups
            .into_iter()
            .enumerate()
            .map(|(i, (k, v))| inner(k, format!("{id}.{i}"), v, depth + 1))
            .collect(),
        id,
        files: direct,
    }
}

/// The tree of the files with every folder in it, a single top one too: the add dialog renames it.
pub fn build_whole(files: Vec<TreeFile>) -> Node {
    inner(String::new(), "root".into(), files, 0)
}

/// The tree of the files; a single top folder is unwrapped, so a torrent with one folder does
/// not start with a lone row.
pub fn build(files: Vec<TreeFile>) -> Node {
    let mut root = build_whole(files);
    if root.files.is_empty() && root.dirs.len() == 1 {
        root.dirs.remove(0)
    } else {
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(index: u32, path: &[&str]) -> TreeFile {
        TreeFile {
            index,
            path: path.iter().map(|s| s.to_string()).collect(),
            length: 1,
            have: None,
        }
    }

    #[test]
    fn names_sort_by_number() {
        assert_eq!(natural("part 2", "part 10"), Ordering::Less);
        assert_eq!(natural("B", "a"), Ordering::Greater);
        assert_eq!(natural("a", "a"), Ordering::Equal);
    }

    #[test]
    fn one_top_folder_is_unwrapped() {
        let t = build(vec![
            f(0, &["Show", "e10.mkv"]),
            f(1, &["Show", "e2.mkv"]),
            f(2, &["Show", "Extras", "a.txt"]),
        ]);
        assert_eq!(t.name, "Show");
        assert_eq!(t.dirs.len(), 1);
        assert_eq!(t.dirs[0].name, "Extras");
        let names: Vec<_> = t.files.iter().map(|x| x.index).collect();
        assert_eq!(names, vec![1, 0]);
        assert_eq!(t.all().len(), 3);
        assert_eq!(t.first().map(|f| f.index), Some(2));
        assert_eq!(t.find("root.0.0").map(|d| d.name.as_str()), Some("Extras"));
        assert!(t.find("root.0.1").is_none() && t.find("root.00").is_none());
        let single = build(vec![f(0, &["one.iso"])]);
        assert_eq!(single.files.len(), 1);
        assert_eq!(t.dirs[0].path(), Some(vec!["Show".into(), "Extras".into()]));
        assert_eq!(single.path(), None);

        // Whole, the lone folder is a line like any other, and each is found by its path.
        let whole = build_whole(vec![f(0, &["Show", "a"]), f(1, &["Show", "Extras", "b"])]);
        assert_eq!((whole.dirs.len(), whole.dirs[0].name.as_str()), (1, "Show"));
        let path = ["Show".to_owned(), "Extras".to_owned()];
        let extras = whole.at(&path).expect("the folder is there");
        assert_eq!((extras.id.as_str(), extras.path().as_deref()), ("root.0.0", Some(&path[..])));
        assert!(whole.at(&["Extras".to_owned()]).is_none() && whole.at(&[]).is_none());
    }
}
