//! The order of a torrent's file list (issue #8): by name, how far a file is, its priority, its
//! size or what is left of it, as qBittorrent's Content tab sorts. In the tree the folders come
//! before the files and each folder's own are ordered among themselves; a folder goes by what
//! its line shows, the sums over its ticked files. A tie goes by the natural name, then by the
//! file's index (a folder's id), so the order never wobbles. Plain functions over values, tested
//! without a window.

use std::cmp::Ordering;

use crate::{
    api::{FileRow, Priority},
    layout::{FileKey, FileOrder},
    views::tree::{Node, TreeFile, natural},
};

/// What a line of the list shows for each key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts {
    pub size: u64,
    /// How far it is, 0 to 1. None where nothing of it is ticked, or the engine did not say:
    /// such a line shows no bar, and goes after the others.
    pub done: Option<f64>,
    /// 0 skipped (unticked), 1 normal, 2 high.
    pub priority: u8,
    /// What is left to download of what is ticked.
    pub left: u64,
}

impl Facts {
    /// A file's: `on` it is ticked.
    pub fn of_file(row: Option<&FileRow>, on: bool) -> Self {
        let Some(r) = row else {
            return Self::default();
        };
        Self {
            size: r.length,
            done: (on && r.length > 0).then(|| r.have_bytes as f64 / r.length as f64),
            priority: match (on, r.priority) {
                (false, _) => 0,
                (true, Priority::High) => 2,
                (true, _) => 1,
            },
            left: if on {
                r.length.saturating_sub(r.have_bytes)
            } else {
                0
            },
        }
    }
}

/// `a` against `b` by the order's key alone, the order's way round.
fn by_key(order: FileOrder, a: (&str, &Facts), b: (&str, &Facts)) -> Ordering {
    let o = match order.by {
        FileKey::Name => natural(a.0, b.0),
        FileKey::Size => a.1.size.cmp(&b.1.size),
        FileKey::Progress => {
            let done = |f: &Facts| f.done.unwrap_or(-1.);
            done(a.1).total_cmp(&done(b.1))
        }
        FileKey::Priority => a.1.priority.cmp(&b.1.priority),
        FileKey::Left => a.1.left.cmp(&b.1.left),
    };
    if order.descending() { o.reverse() } else { o }
}

/// The whole comparison: the key, then the natural name from A, then `tie`.
pub fn compare<T: Ord>(order: FileOrder, a: (&str, &Facts, T), b: (&str, &Facts, T)) -> Ordering {
    by_key(order, (a.0, a.1), (b.0, b.1))
        .then_with(|| natural(a.0, b.0))
        .then_with(|| a.2.cmp(&b.2))
}

/// Puts the folders and the files of `node`, and of every folder under it, in `order`.
pub fn sort_tree(
    node: &mut Node,
    order: FileOrder,
    file: &dyn Fn(&TreeFile) -> Facts,
    dir: &dyn Fn(&Node) -> Facts,
) {
    // Each line's facts once, not at every comparison.
    let mut dirs: Vec<(Facts, Node)> = std::mem::take(&mut node.dirs)
        .into_iter()
        .map(|d| (dir(&d), d))
        .collect();
    dirs.sort_by(|(fa, a), (fb, b)| {
        compare(order, (&a.name, fa, &a.id), (&b.name, fb, &b.id))
    });
    node.dirs = dirs.into_iter().map(|(_, d)| d).collect();
    let leaf = |f: &TreeFile| f.path.last().cloned().unwrap_or_default();
    let mut files: Vec<(Facts, String, TreeFile)> = std::mem::take(&mut node.files)
        .into_iter()
        .map(|f| (file(&f), leaf(&f), f))
        .collect();
    files.sort_by(|(fa, na, a), (fb, nb, b)| {
        compare(order, (na, fa, a.index), (nb, fb, b.index))
    });
    node.files = files.into_iter().map(|(_, _, f)| f).collect();
    for d in &mut node.dirs {
        sort_tree(d, order, file, dir);
    }
}

/// Puts the files a filter found (by index) in `order`, by their whole paths: they show as a
/// flat list.
pub fn sort_found(found: &mut [u32], order: FileOrder, file: &dyn Fn(u32) -> (String, Facts)) {
    let mut keyed: Vec<(String, Facts, u32)> = found
        .iter()
        .map(|i| {
            let (path, facts) = file(*i);
            (path, facts, *i)
        })
        .collect();
    keyed.sort_by(|(pa, fa, a), (pb, fb, b)| compare(order, (pa, fa, *a), (pb, fb, *b)));
    for (slot, (_, _, i)) in found.iter_mut().zip(keyed) {
        *slot = i;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::views::tree::build;

    fn row(index: u32, path: &[&str], length: u64, have: u64, high: bool) -> FileRow {
        FileRow {
            index,
            path: path.iter().map(|s| s.to_string()).collect(),
            length,
            have_bytes: have,
            included: true,
            priority: if high { Priority::High } else { Priority::Normal },
            folder: None,
            check: None,
            deleted: false,
            found: None,
        }
    }

    /// A season: two episodes and a folder of extras, and a sample beside them.
    fn rows() -> Vec<FileRow> {
        vec![
            row(0, &["Show", "e10.mkv"], 900, 900, false),
            row(1, &["Show", "e2.mkv"], 700, 100, true),
            row(2, &["Show", "Extras", "b.txt"], 5, 0, false),
            row(3, &["Show", "Extras", "a.txt"], 50, 50, false),
            row(4, &["Show", "Subs", "en.srt"], 1, 1, false),
            row(5, &["Show", "sample.mkv"], 700, 700, false),
        ]
    }

    /// The tree of `rows` in `order`, `off` unticked: each folder's names, folders first.
    fn sorted(order: FileOrder, off: &[u32]) -> Vec<String> {
        let rows = rows();
        let at: HashMap<u32, &FileRow> = rows.iter().map(|r| (r.index, r)).collect();
        let on = |i: u32| !off.contains(&i);
        let mut top = build(
            rows.iter()
                .map(|r| TreeFile {
                    index: r.index,
                    path: r.path.clone(),
                    length: r.length,
                    have: None,
                })
                .collect(),
        );
        // A folder's facts: the sums of its ticked files, as `Ticked` adds them up.
        let dir = |d: &Node| {
            let mut f = Facts::default();
            let (mut have, mut ticked) = (0, false);
            for t in d.all() {
                let x = Facts::of_file(at.get(&t.index).copied(), on(t.index));
                if on(t.index) {
                    ticked = true;
                    f.size += x.size;
                    have += at[&t.index].have_bytes;
                    f.left += x.left;
                    f.priority = f.priority.max(x.priority);
                }
            }
            f.done = (ticked && f.size > 0).then(|| have as f64 / f.size as f64);
            f
        };
        let file = |t: &TreeFile| Facts::of_file(at.get(&t.index).copied(), on(t.index));
        sort_tree(&mut top, order, &file, &dir);
        let mut out = Vec::new();
        fn walk(n: &Node, out: &mut Vec<String>) {
            for d in &n.dirs {
                out.push(format!("{}/", d.name));
            }
            out.extend(n.files.iter().map(|f| f.path.last().unwrap().clone()));
            for d in &n.dirs {
                walk(d, out);
            }
        }
        walk(&top, &mut out);
        out
    }

    fn by(by: FileKey, turned: bool) -> FileOrder {
        FileOrder { by, turned }
    }

    #[test]
    fn the_default_order_is_the_one_the_tree_always_had() {
        let shown = sorted(FileOrder::default(), &[]);
        assert_eq!(
            shown,
            ["Extras/", "Subs/", "e2.mkv", "e10.mkv", "sample.mkv", "a.txt", "b.txt", "en.srt"]
        );
        // Turned round, from Z: Subs and its file come before Extras now.
        let back = sorted(by(FileKey::Name, true), &[]);
        assert_eq!(
            back,
            ["Subs/", "Extras/", "sample.mkv", "e10.mkv", "e2.mkv", "en.srt", "b.txt", "a.txt"]
        );
    }

    #[test]
    fn sizes_start_from_the_biggest_and_folders_go_by_their_sums() {
        // Extras 55 > Subs 1; 900 > 700 = 700, the tie by name; inside Extras 50 > 5.
        assert_eq!(
            sorted(by(FileKey::Size, false), &[]),
            ["Extras/", "Subs/", "e10.mkv", "e2.mkv", "sample.mkv", "a.txt", "b.txt", "en.srt"]
        );
        // Turned round the smallest come first; a tie still by name from A.
        assert_eq!(
            sorted(by(FileKey::Size, true), &[]),
            ["Subs/", "Extras/", "e2.mkv", "sample.mkv", "e10.mkv", "en.srt", "b.txt", "a.txt"]
        );
        // A folder with nothing ticked weighs nothing.
        assert_eq!(sorted(by(FileKey::Size, false), &[2, 3])[..2], ["Subs/", "Extras/"]);
    }

    #[test]
    fn done_priority_and_left_order_what_their_lines_show() {
        // How far: whole ones first (a tie by name), what is unticked last.
        assert_eq!(
            sorted(by(FileKey::Progress, false), &[5]),
            ["Subs/", "Extras/", "e10.mkv", "e2.mkv", "sample.mkv", "en.srt", "a.txt", "b.txt"]
        );
        // High, then normal, then skipped.
        assert_eq!(
            sorted(by(FileKey::Priority, false), &[0])[2..5],
            ["e2.mkv", "sample.mkv", "e10.mkv"]
        );
        // The most left first: e2 600, then the whole ones (0) by name.
        assert_eq!(
            sorted(by(FileKey::Left, false), &[])[2..5],
            ["e2.mkv", "e10.mkv", "sample.mkv"]
        );
        // Extras has 5 left, Subs nothing.
        assert_eq!(sorted(by(FileKey::Left, false), &[])[..2], ["Extras/", "Subs/"]);
    }

    #[test]
    fn a_filters_flat_list_goes_by_the_same_order() {
        let rows = rows();
        let facts = |i: u32| {
            let r = rows.iter().find(|r| r.index == i).unwrap();
            (r.path.join("/"), Facts::of_file(Some(r), true))
        };
        let mut found = vec![0, 1, 5, 3];
        // By the natural path: Show/e2, Show/e10, Show/Extras/a.txt, Show/sample.
        sort_found(&mut found, FileOrder::default(), &facts);
        assert_eq!(found, [1, 0, 3, 5]);
        sort_found(&mut found, by(FileKey::Size, false), &facts);
        assert_eq!(found, [0, 1, 5, 3]);
        sort_found(&mut found, by(FileKey::Left, true), &facts);
        assert_eq!(found, [0, 3, 5, 1], "nothing left first, by path; then e2");
    }

    #[test]
    fn a_files_facts_follow_its_tick() {
        let r = row(7, &["x"], 100, 40, true);
        let on = Facts::of_file(Some(&r), true);
        assert_eq!((on.size, on.done, on.priority, on.left), (100, Some(0.4), 2, 60));
        let off = Facts::of_file(Some(&r), false);
        assert_eq!((off.size, off.done, off.priority, off.left), (100, None, 0, 0));
        let empty = row(8, &["y"], 0, 0, false);
        assert_eq!(Facts::of_file(Some(&empty), true).done, None);
        assert_eq!(Facts::of_file(None, true), Facts::default());
    }
}
