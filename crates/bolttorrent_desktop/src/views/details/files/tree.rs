//! The files of a torrent as a tree: its folders, what is ticked, and which lines a search leaves.

use super::*;

/// The file list by folders, kept from draw to draw: it is put together again only when the
/// files' names change, its sums when the ticks or the progress do.
pub(in crate::views::details) struct FileTree {
    pub(super) top: Node,
    /// Where each file (by its index) stands in the list.
    pub(super) at: HashMap<u32, usize>,
    /// Something in it plays.
    pub(super) media: bool,
    /// What each folder has ticked, by the folder's id. None: to be added up.
    pub(super) sums: Option<HashMap<String, Ticked>>,
    /// What the filter finds (in the order), and the words it was asked for.
    pub(super) found: Option<(String, Rc<Vec<u32>>)>,
    /// The order the tree is in, and when it was put in it; None: as `build` made it.
    pub(super) sorted: Option<(FileOrder, Instant)>,
    /// What the order reads changed since (the sums were added up anew).
    pub(super) stale: bool,
}

/// The files of a folder, and the ticked ones among them: their sizes, how much of them is here,
/// how many have high priority and what is left of them; while the files are checked, how many
/// of them the check has not come to and how many it reads now (issue #9).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Ticked {
    pub(super) files: usize,
    pub(super) on: usize,
    pub(super) size: u64,
    pub(super) have: u64,
    pub(super) high: usize,
    pub(super) left: u64,
    pub(super) waiting: usize,
    pub(super) reading: usize,
}

impl Ticked {
    /// What the folder's line ends with. Till the check has told of every ticked file in it, a
    /// share would be a guess: it says where the check is with them instead (it reads one now, or
    /// none yet).
    pub(super) fn progress(&self, on: bool) -> Progress {
        if !on {
            Progress::Skipped
        } else if self.reading > 0 {
            Progress::Checking(None)
        } else if self.waiting > 0 {
            Progress::Waiting
        } else {
            progress_of((self.size > 0).then(|| self.have as f64 / self.size as f64), true)
        }
    }

    /// The check has not told yet of every ticked file in it: nothing is said of what is left.
    pub(super) fn unknown_yet(&self) -> bool {
        self.waiting + self.reading > 0
    }

    /// What the folder's line shows, for its order among its neighbours.
    pub(super) fn facts(&self) -> Facts {
        Facts {
            size: self.size,
            done: (self.size > 0).then(|| self.have as f64 / self.size as f64),
            priority: match (self.on, self.high) {
                (0, _) => 0,
                (_, 0) => 1,
                _ => 2,
            },
            left: self.left,
        }
    }
}

impl FileTree {
    pub(super) fn new(rows: &[FileRow]) -> Self {
        let files = rows
            .iter()
            .map(|f| TreeFile {
                index: f.index,
                path: f.path.clone(),
                length: f.length,
                have: None,
            })
            .collect();
        Self {
            top: build(files),
            at: rows.iter().enumerate().map(|(i, f)| (f.index, i)).collect(),
            media: rows.iter().any(|f| {
                f.path
                    .last()
                    .is_some_and(|n| bolttorrent_services::is_media(n))
            }),
            sums: None,
            found: None,
            sorted: None,
            stale: false,
        }
    }

    /// The lines wait for a new order: what it reads changed since they were put in it.
    pub(in crate::views::details) fn waits(&self) -> bool {
        self.stale
    }

    pub(super) fn add_up(
        node: &Node,
        row: &dyn Fn(u32) -> Option<FileRowSize>,
        sel: &BTreeSet<u32>,
        out: &mut HashMap<String, Ticked>,
    ) -> Ticked {
        let mut sum = Ticked {
            files: node.files.len(),
            ..Ticked::default()
        };
        for f in node.files.iter().filter(|f| sel.contains(&f.index)) {
            sum.on += 1;
            if let Some((length, have, high, check)) = row(f.index) {
                sum.size += length;
                sum.have += have;
                sum.high += usize::from(high);
                sum.left += length.saturating_sub(have);
                match check {
                    Some(FileCheck::Waiting) => sum.waiting += 1,
                    Some(FileCheck::Reading { .. }) => sum.reading += 1,
                    _ => {}
                }
            }
        }
        for d in &node.dirs {
            let x = Self::add_up(d, row, sel, out);
            sum.files += x.files;
            sum.on += x.on;
            sum.size += x.size;
            sum.have += x.have;
            sum.high += x.high;
            sum.left += x.left;
            sum.waiting += x.waiting;
            sum.reading += x.reading;
        }
        out.insert(node.id.clone(), sum);
        sum
    }
}

/// A file's size, how much of it is here, whether it has high priority, and where the check of
/// the files is with it.
type FileRowSize = (u64, u64, bool, Option<FileCheck>);

/// One line of the tree as it is unfolded now, or a file the filter found.
pub(super) enum Line<'a> {
    Dir(&'a Node, usize),
    File(&'a TreeFile, usize),
    Found(&'a FileRow),
}

impl Line<'_> {
    pub(super) fn key(&self) -> u64 {
        match self {
            Line::Dir(d, _) => line_key(&d.id),
            Line::File(f, _) => line_key(f.index),
            Line::Found(f) => line_key(f.index),
        }
    }
}

/// The files whose path holds every word of the filter (any case, in any order).
pub fn matching(rows: &[FileRow], q: &str) -> Vec<u32> {
    let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return rows.iter().map(|f| f.index).collect();
    }
    rows.iter()
        .filter(|f| {
            let path = f.path.join("/").to_lowercase();
            words.iter().all(|w| path.contains(w.as_str()))
        })
        .map(|f| f.index)
        .collect()
}

/// What one frame of the tree reads.
pub(super) struct TreeCtx<'a> {
    pub(super) rows: &'a [FileRow],
    pub(super) tree: &'a FileTree,
    pub(super) sel: &'a BTreeSet<u32>,
    pub(super) editable: bool,
    pub(super) hash: String,
    /// The torrent's folder on disk (Copy path).
    pub(super) folder: String,
    pub(super) p: &'a Palette,
    /// Tablo (its panel, the drawer, the details' own window): one 32 px line per file, its
    /// name, size and how far it is (a short bar and the percent only while something is
    /// left); the priority, Play, rename and copy come on hover (round 13). Classic keeps the
    /// table-like line with every control in view.
    pub(super) compact: bool,
    /// A column too narrow for a name beside all the controls of its line.
    pub(super) narrow: bool,
    /// Tablo's narrow panel: a line's name (with its pencil and copy) has the whole width, its
    /// size and how far it is (or its priority and Play) a line under it.
    pub(super) two_lines: bool,
    /// With `two_lines`: the room of a line inside its paddings, at the top of the tree (the
    /// list has the panel's whole width, its lines the panel's paddings).
    pub(super) line_w: f32,
    /// The width of the actions' place at the end of a row, the same in every row so the
    /// progress bars stand in one column: the priority and Play (Intake), Play alone (a
    /// torrent with media), or none.
    pub(super) act_w: f32,
    /// Chosen files are checked (issue #42), so a line shows its place in that whether it is ticked
    /// or not.
    pub(super) chosen_check: bool,
    /// The torrent has media: a row without Play keeps its place empty, so every priority
    /// stands in one column.
    pub(super) play_slot: bool,
}

impl<'a> TreeCtx<'a> {
    /// The engine's row of a file, without a walk through the list.
    pub(super) fn row(&self, index: u32) -> Option<&'a FileRow> {
        self.tree.at.get(&index).and_then(|i| self.rows.get(*i))
    }

    /// Where file `index` is on disk (Copy path): in its own folder while it is kept apart.
    pub(super) fn disk_path(&self, index: u32, path: &[String]) -> std::path::PathBuf {
        let folder = self.row(index).and_then(|r| r.folder.as_deref());
        super::super::copy_path::disk_path(folder.unwrap_or(&self.folder), path)
    }
}

impl DetailsView {
    /// Puts together what the Files tab reads: the tree in `order`, its sums and what the
    /// filter finds. Nothing to do while the files, the ticks, the order and the filter are the
    /// same. Another order is taken at once; new progress, ticks or priorities move the lines
    /// at most every [`RESORT`], and not while `hold` (the pointer is over the list, a
    /// priority's choices are open, a name is being edited).
    pub(super) fn group_files(&mut self, q: &str, order: FileOrder, hold: bool) {
        let (Some(rows), Some(sel)) = (&self.files, &self.sel) else {
            return;
        };
        let tree = self.file_tree.get_or_insert_with(|| FileTree::new(rows));
        if tree.sums.is_none() {
            let row = |i: u32| {
                let f = tree.at.get(&i).and_then(|i| rows.get(*i))?;
                Some((f.length, f.have_bytes, f.priority == Priority::High, f.check))
            };
            let mut sums = HashMap::new();
            FileTree::add_up(&tree.top, &row, sel, &mut sums);
            tree.sums = Some(sums);
            // Names do not change with the sums: that order holds.
            tree.stale = order.by != FileKey::Name;
        }
        let due = resort_due(tree.sorted, order, tree.stale, hold, Instant::now());
        let file = |i: u32| {
            let row = tree.at.get(&i).and_then(|k| rows.get(*k));
            Facts::of_file(row, sel.contains(&i))
        };
        if due {
            let sums = &tree.sums;
            let dir = |d: &Node| {
                sums.as_ref()
                    .and_then(|s| s.get(&d.id))
                    .map(Ticked::facts)
                    .unwrap_or_default()
            };
            file_sort::sort_tree(&mut tree.top, order, &|f| file(f.index), &dir);
            tree.sorted = Some((order, Instant::now()));
            tree.stale = false;
            tree.found = None;
        }
        if tree.found.as_ref().is_none_or(|(of, _)| of != q) {
            let mut found = matching(rows, q);
            file_sort::sort_found(&mut found, order, &|i| {
                let path = tree
                    .at
                    .get(&i)
                    .and_then(|k| rows.get(*k))
                    .map(|r| r.path.join("/"))
                    .unwrap_or_default();
                (path, file(i))
            });
            tree.found = Some((q.to_owned(), Rc::new(found)));
        }
    }

    /// The ticks or the progress changed: the folders' sums are added up anew. Other files:
    /// the whole tree goes.
    pub(in crate::views::details) fn files_changed(&mut self, same_files: bool) {
        match &mut self.file_tree {
            Some(t) if same_files => t.sums = None,
            t => *t = None,
        }
    }

    pub(super) fn dir_open(&self, node: &Node, depth: usize) -> bool {
        self.open_dirs.get(&node.id).copied().unwrap_or(depth < 2)
    }

    /// Every file in a folder of the tree, by the folder's id.
    pub(in crate::views::details) fn files_in(&self, id: &str) -> Vec<u32> {
        let dir = self.file_tree.as_ref().and_then(|t| t.top.find(id));
        dir.map(|d| d.all().iter().map(|f| f.index).collect()).unwrap_or_default()
    }

    pub(super) fn set_ticks(&mut self, files: &[u32], on: bool, cx: &mut Context<Self>) {
        let Some(sel) = &mut self.sel else { return };
        for i in files {
            if on {
                sel.insert(*i);
            } else {
                sel.remove(i);
            }
        }
        self.dirty = true;
        self.files_changed(true);
        cx.notify();
    }
}
