//! The Files tab (`Files` of Details.tsx with FileTree.tsx): the tree with ticks and folder
//! totals, progress per file, the priority of each file (Intake), Play in the owner's player,
//! and Apply / Discard for a changed selection.
//!
//! The window has no player of its own: Play opens the file in the owner's player through the
//! local stream server, like "Open playlist in player" does for the whole torrent.

use crate::theme::KeyStop as _;
use crate::views::list::actions::RenameTorrent;
use std::{
    collections::{BTreeSet, HashMap},
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

use gpui_kit::{
    AnyElement, Context, Div, Focusable as _, FontWeight, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{FileCheck, FileRow, Kind, Priority, Torrent},
    format::{bytes, count, percent},
    i18n::{L, Lang, lang},
    layout::{FileKey, FileOrder},
    theme::{Palette, glyph},
};

use super::{
    DetailsView, OnPick, Popup,
    file_sort::{self, Facts},
    l2,
    ui::{self, Variant, button, check_box, icon, icon_button},
};

/// How long a new order by how far the files are (or what is left, their priority, their
/// sizes ticked) waits after the last: lines that jump while they are read are lost.
const RESORT: Duration = Duration::from_secs(5);
/// The height of Classic's header over the file list.
const HEAD_H: f32 = 26.;

/// The panel's room (at 100 % text) below which Tablo's file lines take two lines.
const TWO_LINES_BELOW: f32 = 420.;

/// How far a control in a line of two reaches into the air above and below it: the 26 px
/// buttons and the 24 px select come on hover without making the line taller.
const LINE_OVERHANG: f32 = 4.;

/// Whether the file list is put in `order` now. It was in `sorted` since then (None: never);
/// `stale`, what the order reads changed since; `hold`, the lines are pointed at, chosen from or
/// renamed. Another order is taken at once, new values at most every [`RESORT`] and not while
/// held, so lines do not jump under the pointer or under the eye.
fn resort_due(
    sorted: Option<(FileOrder, Instant)>,
    order: FileOrder,
    stale: bool,
    hold: bool,
    now: Instant,
) -> bool {
    match sorted {
        None => true,
        Some((was, _)) if was != order => true,
        Some((_, at)) => stale && !hold && now.saturating_duration_since(at) >= RESORT,
    }
}

/// The width of a file's priority select.
fn prio_width() -> f32 {
    scale()
        * match lang() {
            Lang::En => 70.,
            Lang::Ru => 86.,
        }
}

/// Classic's columns of how far a file is, and of its size and what is left of it.
fn done_w() -> f32 {
    70. * scale()
}
fn size_w() -> f32 {
    64. * scale()
}

/// The width of what [`DetailsView::file_actions`] puts at the end of Tablo's line: the
/// priority, then Play or its empty place (`play_slot`), or Play alone.
fn actions_width(prio: bool, media: bool, play_slot: bool) -> f32 {
    match (prio, media || play_slot) {
        (true, true) => prio_width() + 6. + 26.,
        (true, false) => prio_width(),
        (false, _) if media => 26.,
        (false, _) => 0.,
    }
}

/// The width of the actions' place at the end of a Classic line ([`TreeCtx::act_w`]).
fn act_width(editable: bool, media: bool) -> f32 {
    match (editable, media) {
        (true, _) => 42. + 86. * scale(),
        (false, true) => 26.,
        (false, false) => 0.,
    }
}
use crate::views::{
    list::viewport::line_key,
    tree::{Node, TreeFile, build},
};

fn file_svg(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "mkv" | "mp4" | "webm" | "avi" | "mov" | "m4v" | "ts" | "wmv" => "film",
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac" => "music",
        _ => "file",
    }
}

/// The file list by folders, kept from draw to draw: it is put together again only when the
/// files' names change, its sums when the ticks or the progress do.
pub(super) struct FileTree {
    top: Node,
    /// Where each file (by its index) stands in the list.
    at: HashMap<u32, usize>,
    /// Something in it plays.
    media: bool,
    /// What each folder has ticked, by the folder's id. None: to be added up.
    sums: Option<HashMap<String, Ticked>>,
    /// What the filter finds (in the order), and the words it was asked for.
    found: Option<(String, Rc<Vec<u32>>)>,
    /// The order the tree is in, and when it was put in it; None: as `build` made it.
    sorted: Option<(FileOrder, Instant)>,
    /// What the order reads changed since (the sums were added up anew).
    stale: bool,
}

/// The files of a folder, and the ticked ones among them: their sizes, how much of them is here,
/// how many have high priority and what is left of them; while the files are checked, how many
/// of them the check has not come to and how many it reads now (issue #9).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ticked {
    files: usize,
    on: usize,
    size: u64,
    have: u64,
    high: usize,
    left: u64,
    waiting: usize,
    reading: usize,
}

impl Ticked {
    /// What the folder's line ends with. Till the check has told of every ticked file in it, a
    /// share would be a guess: it says where the check is with them instead (it reads one now, or
    /// none yet).
    fn progress(&self, on: bool) -> Progress {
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
    fn unknown_yet(&self) -> bool {
        self.waiting + self.reading > 0
    }

    /// What the folder's line shows, for its order among its neighbours.
    fn facts(&self) -> Facts {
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
    fn new(rows: &[FileRow]) -> Self {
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
    pub(super) fn waits(&self) -> bool {
        self.stale
    }

    fn add_up(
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
enum Line<'a> {
    Dir(&'a Node, usize),
    File(&'a TreeFile, usize),
    Found(&'a FileRow),
}

impl Line<'_> {
    fn key(&self) -> u64 {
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
struct TreeCtx<'a> {
    rows: &'a [FileRow],
    tree: &'a FileTree,
    sel: &'a BTreeSet<u32>,
    editable: bool,
    hash: String,
    /// The torrent's folder on disk (Copy path).
    folder: String,
    p: &'a Palette,
    /// Tablo (its panel, the drawer, the details' own window): one 32 px line per file, its
    /// name, size and how far it is (a short bar and the percent only while something is
    /// left); the priority, Play, rename and copy come on hover (round 13). Classic keeps the
    /// table-like line with every control in view.
    compact: bool,
    /// A column too narrow for a name beside all the controls of its line.
    narrow: bool,
    /// Tablo's narrow panel: a line's name (with its pencil and copy) has the whole width, its
    /// size and how far it is (or its priority and Play) a line under it.
    two_lines: bool,
    /// With `two_lines`: the room of a line inside its paddings, at the top of the tree (the
    /// list has the panel's whole width, its lines the panel's paddings).
    line_w: f32,
    /// The width of the actions' place at the end of a row, the same in every row so the
    /// progress bars stand in one column: the priority and Play (Intake), Play alone (a
    /// torrent with media), or none.
    act_w: f32,
    /// The torrent has media: a row without Play keeps its place empty, so every priority
    /// stands in one column.
    play_slot: bool,
}

impl<'a> TreeCtx<'a> {
    /// The engine's row of a file, without a walk through the list.
    fn row(&self, index: u32) -> Option<&'a FileRow> {
        self.tree.at.get(&index).and_then(|i| self.rows.get(*i))
    }

    /// Where file `index` is on disk (Copy path): in its own folder while it is kept apart.
    fn disk_path(&self, index: u32, path: &[String]) -> std::path::PathBuf {
        let folder = self.row(index).and_then(|r| r.folder.as_deref());
        super::copy_path::disk_path(folder.unwrap_or(&self.folder), path)
    }
}

impl DetailsView {
    /// Puts together what the Files tab reads: the tree in `order`, its sums and what the
    /// filter finds. Nothing to do while the files, the ticks, the order and the filter are the
    /// same. Another order is taken at once; new progress, ticks or priorities move the lines
    /// at most every [`RESORT`], and not while `hold` (the pointer is over the list, a
    /// priority's choices are open, a name is being edited).
    fn group_files(&mut self, q: &str, order: FileOrder, hold: bool) {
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
    pub(super) fn files_changed(&mut self, same_files: bool) {
        match &mut self.file_tree {
            Some(t) if same_files => t.sums = None,
            t => *t = None,
        }
    }

    fn dir_open(&self, node: &Node, depth: usize) -> bool {
        self.open_dirs.get(&node.id).copied().unwrap_or(depth < 2)
    }

    /// The lines under `node` as its folders are open now.
    fn unfold<'a>(&self, node: &'a Node, depth: usize, out: &mut Vec<Line<'a>>) {
        for d in &node.dirs {
            out.push(Line::Dir(d, depth));
            if self.dir_open(d, depth) {
                self.unfold(d, depth + 1, out);
            }
        }
        out.extend(node.files.iter().map(|f| Line::File(f, depth)));
    }

    pub(super) fn render_files(
        &mut self,
        t: &Torrent,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.ensure_inputs(window, cx);
        let q_box = self.inputs.as_ref().map(|i| i.files_q.clone());
        if std::mem::take(&mut self.clear_files_q)
            && let Some(q) = &q_box
        {
            q.update(cx, |s, cx| s.set_value(String::new(), window, cx));
        }
        let q = q_box
            .as_ref()
            .map(|q| q.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let order = self.file_order(t, cx);
        // The lines keep their places while they are pointed at, chosen from or renamed.
        let hold = self.files_pointed
            || matches!(self.popup, Some(Popup::Priority(_)))
            || self.extra.file_menu.is_some()
            || self.renaming.is_some();
        self.group_files(&q, order, hold);
        let (Some(rows), Some(sel), Some(file_tree)) = (&self.files, &self.sel, &self.file_tree)
        else {
            return div()
                .pt(px(14.))
                .px(px(16.))
                .pb(px(20.))
                .child(ui::note(
                    L("Loading the file list…", "Загружаем список файлов…"),
                    p,
                ))
                .into_any_element();
        };
        let editable = t.kind == Kind::Intake;
        let any_media = file_tree.media;
        // Below ~540 px (at 100 %) the name would get no room beside the bar, the priority,
        // Play and the size.
        let narrow = self
            .room
            .is_some_and(|r| r < 540. * super::panel::text_scale());
        let compact = p.look == crate::prefs::Look::Tablo;
        // Tablo's panel below ~420 px (at 100 %): beside its size and how far it is, a name got
        // 40 to 150 px ("01. С…"). The name takes its line's whole width, the rest a line under it.
        let two_lines = compact
            && self
                .room
                .is_some_and(|r| r < TWO_LINES_BELOW * super::panel::text_scale());

        let mut head = div()
            .flex()
            .when(narrow, |d| d.flex_col().items_start())
            .when(!narrow, |d| d.items_center())
            .gap(px(if narrow { 8. } else { 10. }))
            .px(px(16.))
            .mb(px(4.))
            .text_size(crate::theme::fs(12.))
            .child(
                div()
                    .when(!narrow, |d| d.flex_1())
                    .min_w_0()
                    .text_size(crate::theme::fs(12.))
                    .line_height(crate::theme::fs(17.))
                    .text_color(p.text_3)
                    .child(if editable && compact {
                        // The controls of a line come on hover: the hint says where they are.
                        L(
                            "Untick what you don't need. Point at a file for its priority, ▶ and renaming, right-click to delete it from the disk.",
                            "Снимите галочки с ненужного. Приоритет, ▶ и переименование — при наведении на файл, удаление с диска — по правой кнопке.",
                        )
                    } else if editable {
                        L(
                            "Untick what you don't need — those files won't download. High priority files come first. ▶ plays a file while it downloads. The pencil renames a file or a folder on disk. Right-click a file to delete it from the disk.",
                            "Снимите галочки с ненужного — эти файлы не будут скачиваться. Файлы с высоким приоритетом качаются первыми. ▶ — смотреть, пока качается. Карандаш переименовывает файл или папку на диске. Удалить файл с диска — по правой кнопке.",
                        )
                    } else {
                        L(
                            "The files are seeded through the VPN as they are: nothing changes on disk.",
                            "Файлы раздаются через VPN как есть: на диске ничего не меняется.",
                        )
                    }),
            );
        if any_media {
            let h = t.info_hash.clone();
            head = head.child(
                button(
                    "dt-playlist",
                    Variant::Ghost,
                    true,
                    Some(glyph::PLAYER),
                    L("Open playlist in player", "Плейлист в плеере"),
                    false,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L("Couldn't open the player", "Не удалось открыть плеер"),
                        move |b| b.open_in_player(&h, None),
                        cx,
                    );
                })),
            );
        }

        // Many files: a filter, and ticks for what it shows. A filter shows the matches as a
        // flat list of paths, so none hides in a closed folder.
        let found = file_tree
            .found
            .as_ref()
            .map(|f| f.1.clone())
            .unwrap_or_default();
        let tools = (rows.len() > 1).then(|| {
            self.files_tools(
                rows,
                &found,
                &q,
                editable,
                narrow,
                (compact, order),
                q_box.as_ref(),
                window,
                p,
                cx,
            )
        });
        let act_w = act_width(editable, any_media);
        // Classic: the columns' names over the lines; Tablo orders from its tools above.
        let columns =
            (!compact).then(|| self.files_head("ft-th", order, editable, any_media, p, cx));

        let tc = TreeCtx {
            rows,
            tree: file_tree,
            sel,
            editable,
            hash: t.info_hash.clone(),
            folder: t.folder.clone(),
            p,
            compact,
            narrow,
            two_lines,
            line_w: self.room.unwrap_or(0.),
            act_w,
            play_slot: any_media,
        };
        let mut lines: Vec<Line> = Vec::new();
        if q.is_empty() {
            self.unfold(&file_tree.top, 0, &mut lines);
        } else {
            lines.extend(found.iter().filter_map(|i| tc.row(*i)).map(Line::Found));
        }
        let tree = if lines.is_empty() && !q.is_empty() {
            div()
                .px(px(16.))
                .pt(px(6.))
                .child(ui::note(L("No file matches.", "Таких файлов нет."), p))
        } else {
            // Only the lines in sight, and the one being renamed wherever it is: its box keeps
            // the focus and what was typed.
            let renamed = self.renaming.as_ref().and_then(|r| {
                lines.iter().position(|l| match l {
                    Line::Dir(d, _) => r.is_of(&d.path().unwrap_or_default()),
                    Line::File(f, _) => r.is_of(&f.path),
                    Line::Found(f) => r.is_of(&f.path),
                })
            });
            let part = self.file_lines.part(
                &self.scroll,
                lines.len(),
                if compact { 32. } else { 30. },
                |i| lines[i].key(),
                renamed,
                window,
            );
            let drawn = lines[part.range.clone()]
                .iter()
                .map(|l| {
                    let row = match l {
                        Line::Dir(d, depth) => self.folder_row(d, *depth, &tc, window, cx),
                        Line::File(f, depth) => self.file_row(f, *depth, &tc, window, cx),
                        Line::Found(f) => {
                            let flat = TreeFile {
                                index: f.index,
                                path: vec![f.path.join("/")],
                                length: f.length,
                                have: None,
                            };
                            self.file_row(&flat, 0, &tc, window, cx)
                        }
                    };
                    (l.key(), row)
                })
                .collect();
            self.file_lines
                .list(part, drawn, &self.scroll, cx.entity_id())
        }
        .text_size(crate::theme::fs(13.));
        let tree = div()
            .id("ft-list")
            .on_hover(cx.listener(|this, on: &bool, _, cx| {
                if this.files_pointed != *on {
                    this.files_pointed = *on;
                    cx.notify();
                }
            }))
            .child(tree);
        div()
            .pt(px(4.))
            .flex()
            .flex_col()
            .child(head)
            .children(tools)
            .children(columns)
            .child(tree)
            .children(self.file_menu_layer(t, window, p, cx))
            .into_any_element()
    }

    /// The order the files of `t` are in: the one kept in the layout, by name for a torrent
    /// seeded as it is where the key means nothing for it.
    fn file_order(&self, t: &Torrent, cx: &gpui_kit::App) -> FileOrder {
        self.model.read(cx).prefs.layout.files.of(t.kind == Kind::Air)
    }

    /// Classic's header over the file list, its columns over the lines' cells: a name orders
    /// the files by it, a second click turns the order round, an arrow shows which way.
    fn files_head(
        &self,
        id: &str,
        order: FileOrder,
        editable: bool,
        media: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let act_w = act_width(editable, media);
        // (key, width (None: what is left), right-aligned), as `file_row` lays its cells out.
        let mut cols: Vec<(Option<FileKey>, Option<f32>, bool)> = vec![
            (Some(FileKey::Name), None, false),
            (Some(FileKey::Progress), Some(done_w()), false),
        ];
        if act_w > 0. {
            // Air's place for ▶ has no name: its files have no priority.
            cols.push((editable.then_some(FileKey::Priority), Some(act_w), false));
        }
        // «Priority» over the select, which stands at the end of its place, before ▶'s.
        let prio_at = act_w - prio_width() - if media { 32. } else { 0. };
        cols.push((Some(FileKey::Size), Some(size_w()), true));
        if editable {
            cols.push((Some(FileKey::Left), Some(size_w()), true));
        }
        let mut head = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(HEAD_H))
            .pl(px(24.))
            .pr(px(12.))
            .border_b_1()
            .border_color(p.line)
            .whitespace_nowrap()
            .text_size(crate::theme::fs(11.5))
            .text_color(p.text_3)
            .font_weight(FontWeight::NORMAL);
        for (key, w, right) in cols {
            let cell = div()
                .h_full()
                .flex()
                .items_center()
                .gap(px(3.))
                .overflow_hidden()
                .when(right, |d| d.justify_end())
                .map(|d| match w {
                    None => d.flex_1().min_w_0(),
                    Some(w) => d.w(px(w)).flex_shrink_0(),
                });
            let Some(key) = key else {
                head = head.child(cell);
                continue;
            };
            // The column it is ordered by says so in colour, not weight: its neighbours stay.
            let on = order.by == key;
            let arrow = on.then(|| {
                let way = if order.descending() {
                    "chevron-down"
                } else {
                    "chevron-up"
                };
                crate::theme::svg_icon(way, 12., p.text).flex_shrink_0()
            });
            let (hover, press) = (p.text_2, p.text);
            let next = order.pick(key);
            let sel = format!("ft-th-{key:?}");
            let cell = cell.when(key == FileKey::Priority, |d| d.pl(px(prio_at.max(0.))));
            head = head.child(
                cell.id(SharedString::from(format!("{id}-{key:?}")))
                    .debug_selector(move || sel.clone())
                    .cursor_pointer()
                    .when(on, |d| d.text_color(p.text))
                    .when(!on, |d| d.hover(move |s| s.text_color(hover)))
                    .active(move |s| s.text_color(press))
                    .child(key.label())
                    .children(arrow)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.set_file_order(next, cx));
                    })),
            );
        }
        head.into_any_element()
    }

    /// Classic's header pinned over the top of the pane while the one over the lines is
    /// scrolled out of sight; None while it is in sight (or in Tablo, which has none).
    pub(super) fn files_pinned_head(
        &self,
        t: &Torrent,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if p.look == crate::prefs::Look::Tablo {
            return None;
        }
        let tree = self.file_tree.as_ref()?;
        // Where the header over the lines begins in the pane's content (it stands right above
        // them), and how far the content is scrolled.
        let at = self.file_lines.top() - HEAD_H;
        let scrolled = -self.scroll.offset().y.as_f32();
        if at <= 0. || scrolled <= at {
            return None;
        }
        let editable = t.kind == Kind::Intake;
        let order = self.file_order(t, cx);
        let head = self.files_head("ft-thp", order, editable, tree.media, p, cx);
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bg(p.window_bg())
                .child(head)
                .into_any_element(),
        )
    }

    /// The filter box, the count it finds, Tablo's order of the files (`(compact, order)`), and
    /// (Intake) ticks for every file it shows.
    #[allow(clippy::too_many_arguments)]
    fn files_tools(
        &self,
        rows: &[FileRow],
        found: &Rc<Vec<u32>>,
        q: &str,
        editable: bool,
        narrow: bool,
        (compact, order): (bool, FileOrder),
        q_box: Option<&gpui_kit::Entity<gpui_kit::component::input::InputState>>,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Narrow: the filter box takes the whole width, the count and the ticks go under it.
        let mut boxed = None;
        let mut bar = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.))
            .px(px(16.))
            .pt(px(4.))
            .pb(px(8.));
        if let Some(b) = q_box {
            let focused = b.focus_handle(cx).is_focused(window);
            let field = div()
                .when(narrow, |d| d.w_full())
                .when(!narrow, |d| d.w(px(240.)).flex_shrink_0())
                .child(ui::input(b, focused, p));
            if narrow {
                boxed = Some(div().px(px(16.)).pt(px(4.)).child(field));
                bar = bar.pt(px(8.));
            } else {
                bar = bar.child(field);
            }
        }
        let shown = if q.is_empty() {
            count(
                rows.len() as u64,
                ["file", "files"],
                ["файл", "файла", "файлов"],
            )
        } else {
            l2(
                format!("{} of {}", found.len(), rows.len()),
                format!("{} из {}", found.len(), rows.len()),
            )
        };
        bar = bar.child(
            // Never narrower than its words: short of room the ticks wrap under it rather
            // than the count running into them.
            div()
                .flex_grow(1.)
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(crate::theme::fs(12.))
                .font_features(crate::theme::tnum())
                .text_color(p.text_3)
                .child(shown),
        );
        if compact {
            bar = bar.child(self.files_order_tools(editable, order, window, p, cx));
        }
        if editable && !found.is_empty() {
            let (on, off) = (found.clone(), found.clone());
            let (tick, untick) = if q.is_empty() {
                (L("Tick all", "Отметить все"), L("Untick all", "Снять все"))
            } else {
                (
                    L("Tick these", "Отметить найденные"),
                    L("Untick these", "Снять с найденных"),
                )
            };
            // The two ticks stay together, wrapping as one.
            bar = bar.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap(px(8.))
                    .child(
                        button("ft-all", Variant::Ghost, true, None, tick, false, p).on_click(
                            cx.listener(move |this, _, _, cx| this.set_ticks(&on, true, cx)),
                        ),
                    )
                    .child(
                        button("ft-none", Variant::Ghost, true, None, untick, false, p).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.set_ticks(&off, false, cx)
                            }),
                        ),
                    ),
            );
        }
        match boxed {
            Some(b) => div()
                .flex()
                .flex_col()
                .child(b)
                .child(bar)
                .into_any_element(),
            None => bar.into_any_element(),
        }
    }

    /// Tablo's order of the files, narrow enough for the panel: what by (a select) and which
    /// way round (↑ ↓, a press turns it).
    fn files_order_tools(
        &self,
        editable: bool,
        order: FileOrder,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let keys: Vec<FileKey> = FileKey::ALL
            .into_iter()
            .filter(|k| editable || k.for_air())
            .collect();
        let choices = keys
            .iter()
            .map(|k| (k.label().to_owned(), *k == order.by))
            .collect();
        let pick: OnPick = Rc::new(move |this: &mut Self, i: usize, cx: &mut Context<Self>| {
            let Some(by) = keys.get(i).copied() else {
                return;
            };
            // Another key starts its own way round; the same one stays as it is.
            let next = if by == order.by {
                order
            } else {
                FileOrder { by, turned: false }
            };
            this.model.update(cx, |m, cx| m.set_file_order(next, cx));
        });
        let width = match lang() {
            Lang::En => 92.,
            Lang::Ru => 110.,
        };
        let select = self.select_with_popup(
            "ft-order",
            order.by.label(),
            true,
            false,
            width,
            Popup::FileOrder,
            choices,
            pick,
            window,
            p,
            cx,
        );
        let now = match (order.by, order.descending()) {
            (FileKey::Name, false) => L("From A to Z", "От А до Я"),
            (FileKey::Name, true) => L("From Z to A", "От Я до А"),
            (_, true) => L("The most first", "Сначала больше"),
            (_, false) => L("The least first", "Сначала меньше"),
        };
        let tip = l2(
            format!("{now}. A click turns the order round."),
            format!("{now}. Щелчок переворачивает порядок."),
        );
        let turned = FileOrder {
            turned: !order.turned,
            ..order
        };
        let way = icon_button(
            "ft-order-way",
            if order.descending() {
                glyph::DOWN
            } else {
                glyph::UP
            },
            true,
            &tip,
            p,
        )
        .debug_selector(|| "ft-order-way".into())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.model.update(cx, |m, cx| m.set_file_order(turned, cx));
        }));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .child(select)
            .child(way)
            .into_any_element()
    }

    /// `.dt-apply`: the bar under the tree while the ticks differ from the engine's.
    pub(super) fn render_files_apply(
        &self,
        t: &Torrent,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if t.kind != Kind::Intake || !self.dirty {
            return None;
        }
        let sel = self.sel.as_ref()?;
        let tree = self.file_tree.as_ref()?;
        let size = tree.sums.as_ref()?.get(&tree.top.id)?.size;
        let n = count(
            sel.len() as u64,
            ["file", "files"],
            ["файл", "файла", "файлов"],
        );
        let s = bytes(size);
        let empty = sel.is_empty();
        let h = t.info_hash.clone();
        let mut apply = button(
            "dt-apply",
            Variant::Primary,
            false,
            None,
            L("Apply", "Применить"),
            empty,
            p,
        )
        .debug_selector(|| "dt-apply".into());
        if !empty {
            apply = apply.on_click(cx.listener(move |this, _, _, cx| {
                let (hash, h) = (h.clone(), h.clone());
                let pick: Vec<u32> = this.sel.iter().flatten().copied().collect();
                let task = this.call(
                    L(
                        "Couldn't change the file selection",
                        "Не удалось сменить выбор файлов",
                    ),
                    move |b| b.set_files(&h, pick),
                    cx,
                );
                cx.spawn(
                    async move |this: gpui_kit::WeakEntity<Self>, cx: &mut gpui_kit::AsyncApp| {
                        if task.await.is_some() {
                            let _ = this.update(cx, |this, cx| {
                                // Another torrent's ticks by now are not applied yet.
                                if this.hash.as_deref() == Some(hash.as_str()) {
                                    this.dirty = false;
                                    this.reload_files(cx);
                                }
                            });
                        }
                    },
                )
                .detach();
            }));
        }
        let discard = button(
            "dt-discard",
            Variant::Ghost,
            false,
            None,
            L("Discard", "Отменить"),
            false,
            p,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.dirty = false;
            this.sel = this
                .files
                .as_ref()
                .map(|r| r.iter().filter(|f| f.included).map(|f| f.index).collect());
            this.files_changed(true);
            this.reload_files(cx);
            cx.notify();
        }));
        let selected = l2(format!("{n} selected, {s}"), format!("Выбрано {n}, {s}"));
        let buttons = div().flex().gap(px(8.)).child(discard).child(apply);
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(24.))
                .gap_y(px(10.))
                .py(px(12.))
                .px(px(16.))
                .bg(p.surface)
                .border_t_1()
                .border_color(p.line)
                .text_size(crate::theme::fs(13.))
                .children(self.unticked_part(p, cx))
                .child(self.apply_part(selected, buttons, p))
                .into_any_element(),
        )
    }

    /// Words and their buttons in the bar with Apply. Two such parts stand side by side, or one
    /// under the other where there is no room; in a narrow panel the buttons go under the words.
    pub(super) fn apply_part(&self, words: String, buttons: Div, p: &Palette) -> Div {
        let w = self.room.map_or(300., |r| (r - 32.).min(300.));
        div()
            .flex_1()
            .min_w(px(w))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w(px(110. * scale())).text_color(p.text_2).child(words))
            .child(buttons.flex_shrink_0())
    }

    /// Every file in a folder of the tree, by the folder's id.
    pub(super) fn files_in(&self, id: &str) -> Vec<u32> {
        let dir = self.file_tree.as_ref().and_then(|t| t.top.find(id));
        dir.map(|d| d.all().iter().map(|f| f.index).collect()).unwrap_or_default()
    }

    fn set_ticks(&mut self, files: &[u32], on: bool, cx: &mut Context<Self>) {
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

    fn folder_row(
        &self,
        node: &Node,
        depth: usize,
        tc: &TreeCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = tc.p;
        let open = self.dir_open(node, depth);
        let sums = tc
            .tree
            .sums
            .as_ref()
            .and_then(|s| s.get(&node.id))
            .copied()
            .unwrap_or_default();
        let Ticked {
            files,
            on,
            size,
            have,
            left,
            ..
        } = sums;
        let all_on = on == files;
        let some_on = on > 0;
        let (id, id_tick) = (node.id.clone(), node.id.clone());
        let hover = p.raise;
        let tw_hover = p.raise_2;

        let folder_path = node.path();
        let menu =
            self.folder_menu_listener(node.id.clone(), folder_path.clone(), &tc.folder, cx);
        let renaming = folder_path
            .as_ref()
            .filter(|_| tc.editable)
            .and_then(|path| self.rename_field(path, window, p, cx));
        // Tablo: the folder's pencil and copy come on hover.
        let key = format!("d{}", node.id);
        let hot = !tc.compact || self.line_hot(&key, window, cx);
        let own_path = folder_path.clone();
        let folder_path = folder_path.filter(|_| hot);
        let in_two = |b: AnyElement| if tc.two_lines { overhang(b) } else { b };
        let copy = folder_path.as_ref().filter(|_| renaming.is_none()).map(|path| {
            in_two(self.copy_path_button(
                format!("ft-cp-{}", node.id),
                super::copy_path::disk_path(&tc.folder, path),
                p,
                cx,
            ))
        });
        let pencil = folder_path
            .filter(|_| tc.editable && renaming.is_none())
            .map(|path| in_two(self.rename_button(format!("ft-ren-{}", node.id), path, true, p, cx)));
        let twisty = div()
            .id(SharedString::from(format!("ft-tw-{}", node.id)))
            .size(px(if tc.compact { 20. } else { 24. }))
            .when(!tc.compact, |d| d.ml(px(-4.)))
            .flex_shrink_0()
            .rounded(crate::theme::r(4.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(p.text_3)
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(tw_hover))
            .child(icon(
                if open {
                    glyph::CHEVRON_DOWN
                } else {
                    glyph::CHEVRON_RIGHT
                },
                12.,
            ))
            .tooltip(ui::tip(if open {
                L("Collapse", "Свернуть")
            } else {
                L("Expand", "Развернуть")
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                // Not the folder's tick (Tablo puts the twisty inside the ticking label).
                cx.stop_propagation();
                this.open_dirs.insert(id.clone(), !open);
                cx.notify();
            }));
        // Tablo: tick, twisty, folder, name, so the ticks of a level stand in one column and
        // a folder's files step in under it; Classic: twisty, tick, folder, name.
        let mut name = div().flex().items_center().gap(px(4.)).min_w_0();
        let mut twisty = Some(twisty);
        if tc.compact {
            name = name.children(twisty.take());
        }
        let name = name
            .child(
                crate::theme::svg_icon(if open { "folder-open" } else { "folder" }, 16., p.text_3)
                    .mr(px(2.)),
            )
            .child(
                div()
                    .debug_selector({
                        let id = node.id.clone();
                        move || format!("ft-dname-{id}")
                    })
                    .min_w_0()
                    .truncate()
                    .child(node.name.clone()),
            )
            .children(pencil)
            .children(copy);
        let tick_gap = if tc.compact { 8. } else { 10. };
        let label: AnyElement = if let Some(field) = renaming {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(tick_gap))
                .child(check_box(all_on, some_on, p))
                .child(field)
                .into_any_element()
        } else if tc.editable {
            div()
                .id(SharedString::from(format!("ft-chk-{}", node.id)))
                .when_some(own_path, |d, path| d.on_action(Self::rename_listener(path, cx)))
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(tick_gap))
                .cursor_pointer()
                .key_stop()
                .child(check_box(all_on, some_on, p))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_ticks(&this.files_in(&id_tick), !all_on, cx)
                }))
                .into_any_element()
        } else {
            name.flex_1().into_any_element()
        };
        let share = (size > 0).then(|| have as f64 / size as f64);
        // Issue #9: while the check has not told of all its files, where it is with them.
        let progress = sums.progress(some_on || !tc.editable);
        let in_check = matches!(progress, Progress::Waiting | Progress::Checking(_));
        let check_tip = match progress {
            Progress::Waiting => Some(L(
                "Waiting: the check of the files has not come to all of them yet",
                "Ждёт: проверка файлов ещё не дошла до всех его файлов",
            )),
            Progress::Checking(_) => Some(L(
                "The check of the files reads them now",
                "Проверка файлов читает их сейчас",
            )),
            _ => None,
        };
        if tc.compact && tc.two_lines {
            // As a file's line of two: the name's line, then under the name its size and how
            // far it is. The twisty is in the name's line, before the folder's icon.
            let id = node.id.clone();
            return div()
                .id(SharedString::from(format!("ft-d-{}", node.id)))
                .debug_selector(move || format!("ft-dline-{id}"))
                .flex()
                .flex_col()
                .gap(px(2.))
                .py(px(6.))
                .pr(px(16.))
                .pl(px(16. + depth as f32 * 18.))
                .border_b_1()
                .border_color(p.line)
                .font_weight(FontWeight::SEMIBOLD)
                .hover(move |s| s.bg(hover))
                .on_mouse_down(MouseButton::Right, menu)
                .on_hover(self.hover_listener(key.clone(), cx))
                .on_key_up(self.tab_listener(key.clone(), cx))
                .child(div().flex().items_center().min_h(px(20.)).child(label))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_h(px(18.))
                        // Under the name: past the tick, the twisty and the folder's icon.
                        .pl(px(
                            if tc.editable { crate::theme::CHECK_BOX + 8. } else { 0. }
                                + 20. + 4. + 16. + 2. + 4.,
                        ))
                        .child(size_cell(bytes(size), p).ml(px(0.)))
                        .child(div().flex_1())
                        .child(progress_cell(
                            format!("ft-dp-{}", node.id),
                            progress,
                            check_tip.map(str::to_owned),
                            p,
                        )),
                )
                .into_any_element();
        }
        let row = div()
            .id(SharedString::from(format!("ft-d-{}", node.id)))
            .flex()
            .items_center()
            .gap(px(8.))
            .pr(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(move |s| s.bg(hover))
            .on_mouse_down(MouseButton::Right, menu)
            .map(|d| {
                if tc.compact {
                    d.min_h(px(32.))
                        .py(px(2.))
                        .pr(px(16.))
                        .pl(px(16. + depth as f32 * 18.))
                        .border_b_1()
                        .border_color(p.line)
                        .on_hover(self.hover_listener(key.clone(), cx))
                        .on_key_up(self.tab_listener(key.clone(), cx))
                } else {
                    d.min_h(px(30.)).py(px(3.)).pl(px(depth as f32 * 18.))
                }
            })
            .children(twisty)
            .child(label);
        if tc.compact {
            row.child(size_cell(bytes(size), p).min_w(px(56. * scale())))
                .child(progress_cell(
                    format!("ft-dp-{}", node.id),
                    progress,
                    check_tip.map(str::to_owned),
                    p,
                ))
                .into_any_element()
        } else {
            // The cells of a file's line, so the header's columns stand over the folder's sums
            // too: how far, the actions' place (empty), the size and what is left.
            let id = format!("ft-dp-{}", node.id);
            let bar = if in_check {
                Some(classic_cell(id, progress, p).tooltip(ui::tip(check_tip.unwrap_or_default())))
            } else {
                share.filter(|_| some_on || !tc.editable).map(|s| {
                    div()
                        .id(SharedString::from(id))
                        .flex_shrink_0()
                        .w(px(done_w()))
                        .py(px(4.))
                        .child(
                            crate::views::tablo::meters::meter(
                                s as f32,
                                4.,
                                if s >= 1. { p.k } else { p.text },
                                p.piece_miss,
                            )
                            .w_full(),
                        )
                        .tooltip(ui::tip(percent(s)))
                })
            };
            row.children(bar)
                .when(tc.act_w > 0., |d| d.child(div().flex_shrink_0().w(px(tc.act_w))))
                .child(size_cell(bytes(size), p).w(px(size_w())))
                .when(tc.editable, |d| {
                    let left = if some_on && !sums.unknown_yet() {
                        bytes(left)
                    } else {
                        "—".to_owned()
                    };
                    d.child(size_cell(left, p).w(px(size_w())))
                })
                .into_any_element()
        }
    }

    fn file_row(
        &self,
        f: &TreeFile,
        depth: usize,
        tc: &TreeCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if tc.compact {
            return self.file_row_compact(f, depth, tc, window, cx);
        }
        let p = tc.p;
        let name = f.path.last().cloned().unwrap_or_default();
        let on = tc.sel.contains(&f.index);
        let share = file_share(tc.row(f.index));
        let hover = p.raise;
        let idx = f.index;
        // Issue #9: where the check of the files is with this one.
        let check = tc.row(idx).and_then(|r| r.check.map(|c| (r, c)));
        let reading = matches!(check, Some((_, FileCheck::Reading { .. })));
        // The file's own path (a filtered list shows it flattened).
        let real = tc
            .row(idx)
            .map_or_else(|| f.path.clone(), |r| r.path.clone());
        let renaming = tc
            .editable
            .then(|| self.rename_field(&real, window, p, cx))
            .flatten();
        let label: AnyElement = if let Some(field) = renaming {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(check_box(on, false, p))
                .child(field)
                .into_any_element()
        } else if tc.editable {
            let pencil =
                self.rename_button(format!("ft-ren-f{idx}"), real.clone(), false, p, cx);
            let copy = self.copy_path_button(
                format!("ft-cp-f{idx}"),
                tc.disk_path(idx, &real),
                p,
                cx,
            );
            div()
                .id(SharedString::from(format!("ft-chk-f{idx}")))
                .on_action(Self::rename_listener(real.clone(), cx))
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .key_stop()
                .child(check_box(on, false, p))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(crate::theme::svg_icon(file_svg(&name), 12., p.text_3))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(if on { p.text } else { p.text_3 })
                                .child(name.clone()),
                        )
                        .children(reading.then(|| checking_tag(idx, p)))
                        .child(pencil)
                        .child(copy),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_ticks(&[idx], !on, cx)))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(crate::theme::svg_icon(file_svg(&name), 12., p.text_3))
                .child(div().min_w_0().truncate().child(name.clone()))
                .children(reading.then(|| checking_tag(idx, p)))
                .child(self.copy_path_button(
                    format!("ft-cp-f{idx}"),
                    tc.disk_path(idx, &real),
                    p,
                    cx,
                ))
                .into_any_element()
        };
        let bar = match check.filter(|_| on || !tc.editable) {
            Some((r, c)) => Some(check_cell(idx, c, r, p)),
            None if !on && tc.row(idx).is_some_and(|r| r.deleted) => Some(
                classic_cell(format!("ft-p-{idx}"), Progress::Deleted, p)
                    .debug_selector(move || format!("ft-gone-{idx}"))
                    .tooltip(ui::tip(deleted_words())),
            ),
            None => share.filter(|_| on).map(|s| {
                div()
                    .id(SharedString::from(format!("ft-p-{idx}")))
                    .flex_shrink_0()
                    .w(px(done_w()))
                    .py(px(4.))
                    .child(
                        crate::views::tablo::meters::meter(
                            s as f32,
                            4.,
                            if s >= 1. { p.k } else { p.text },
                            p.piece_miss,
                        )
                        .w_full(),
                    )
                    .tooltip(ui::tip(percent(s)))
            }),
        };
        let act = self.file_actions(f, &name, on, tc, window, cx);
        // What is left to download of it (the header's «Left»); nothing for what is unticked,
        // nor for what the check has not read yet.
        let left = match tc.row(idx) {
            Some(r) if on && !unknown_yet(r.check) => bytes(r.length.saturating_sub(r.have_bytes)),
            _ => "—".to_owned(),
        };
        let row = div()
            .id(SharedString::from(format!("ft-f-{idx}")))
            .py(px(3.))
            .pr(px(12.))
            .pl(px(depth as f32 * 18. + 24.))
            .min_h(px(30.))
            .debug_selector(move || format!("ft-line-{idx}"))
            .hover(move |s| s.bg(hover))
            .on_mouse_down(
                MouseButton::Right,
                self.file_menu_listener(idx, real.clone(), tc.disk_path(idx, &real), cx),
            );
        row.flex()
            .items_center()
            .gap(px(8.))
            .child(label)
            .children(bar)
            .when(tc.act_w > 0., |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .w(px(tc.act_w))
                        .flex()
                        .justify_end()
                        .children(act),
                )
            })
            .child(size_cell(bytes(f.length), p).w(px(size_w())))
            .when(tc.editable, |d| d.child(size_cell(left, p).w(px(size_w()))))
            .into_any_element()
    }

    /// Tablo's line of a file (round 13): tick, name, size and how far it is. Under the
    /// pointer (or while its priority's choices are open) the end of the line turns into the
    /// priority and Play, and the pencil and copy follow the name.
    fn file_row_compact(
        &self,
        f: &TreeFile,
        depth: usize,
        tc: &TreeCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = tc.p;
        let name = f.path.last().cloned().unwrap_or_default();
        let on = tc.sel.contains(&f.index);
        let idx = f.index;
        let key = format!("f{idx}");
        let hot = file_line_hot(
            self.line_hot(&key, window, cx),
            self.popup,
            self.popup_gone.get(),
            idx,
        );
        let hover = p.raise;
        // The file's own path (a filtered list shows it flattened).
        let real = tc
            .row(idx)
            .map_or_else(|| f.path.clone(), |r| r.path.clone());
        let renaming = tc
            .editable
            .then(|| self.rename_field(&real, window, p, cx))
            .flatten();
        // The pencil and copy follow the name; in a narrow download's line of one, where the
        // priority stands too, they take the size's place, so the name is not cut under the
        // pointer (the size is in its tooltip).
        let at_end = tc.narrow && tc.editable && !tc.two_lines;
        let mut tools: Vec<AnyElement> = Vec::new();
        let label: AnyElement = if let Some(field) = renaming {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .when(tc.editable, |d| d.child(check_box(on, false, p)))
                .child(field)
                .into_any_element()
        } else {
            tools = if hot {
                let mut v = Vec::new();
                if tc.editable {
                    v.push(self.rename_button(format!("ft-ren-f{idx}"), real.clone(), false, p, cx));
                }
                v.push(self.copy_path_button(
                    format!("ft-cp-f{idx}"),
                    tc.disk_path(idx, &real),
                    p,
                    cx,
                ));
                if tc.two_lines {
                    v = v.into_iter().map(overhang).collect();
                }
                v
            } else {
                Vec::new()
            };
            let words = div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(
                    div()
                        .id(SharedString::from(format!("ft-n-{idx}")))
                        .debug_selector(move || format!("ft-name-{idx}"))
                        .min_w_0()
                        .truncate()
                        .text_color(if on || !tc.editable { p.text } else { p.text_3 })
                        .child(name.clone())
                        .tooltip(ui::tip(format!("{name} · {}", bytes(f.length)))),
                )
                .when(!at_end, |d| d.children(std::mem::take(&mut tools)));
            if tc.editable {
                div()
                    .id(SharedString::from(format!("ft-chk-f{idx}")))
                    .on_action(Self::rename_listener(real.clone(), cx))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .key_stop()
                    .child(check_box(on, false, p))
                    .child(words)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.set_ticks(&[idx], !on, cx)),
                    )
                    .into_any_element()
            } else {
                words.flex_1().into_any_element()
            }
        };
        let high = tc
            .row(idx)
            .is_some_and(|r| r.priority == Priority::High)
            && tc.editable
            && on;
        let size = size_cell(bytes(f.length), p).min_w(px(56. * scale()));
        let row = div()
            .id(SharedString::from(format!("ft-f-{idx}")))
            .pr(px(16.))
            .pl(px(16. + depth as f32 * 18.))
            .border_b_1()
            .border_color(p.line)
            .debug_selector(move || format!("ft-line-{idx}"))
            .hover(move |s| s.bg(hover))
            .on_mouse_down(
                MouseButton::Right,
                self.file_menu_listener(idx, real.clone(), tc.disk_path(idx, &real), cx),
            )
            .on_hover(self.hover_listener(key.clone(), cx))
            .on_key_up(self.tab_listener(key, cx));
        let progress = file_progress(tc.row(idx), on || !tc.editable);
        let tip = tc.row(idx).and_then(|r| r.check.map(|c| check_words(c, r)));
        if tc.two_lines {
            // The name's line, then its size under the name and at the end how far it is (the
            // file the check reads: its mark and percent), or under the pointer its priority
            // and Play.
            let text_w = |s: &str, size: f32, weight| {
                crate::views::tablo::text_width(window, s, crate::theme::fs(size), weight)
            };
            let reading = match progress {
                Progress::Checking(read) if !hot => Some(read),
                _ => None,
            };
            // How wide the end is where it may not leave the size its room.
            let end_w = if hot {
                let has_prio = tc.editable && on && tc.row(idx).is_some();
                let media = on && bolttorrent_services::is_media(&name);
                Some(actions_width(has_prio, media, tc.play_slot))
            } else {
                reading.map(|read| {
                    let tag = text_w(L("checking", "проверяется"), 11., FontWeight::MEDIUM) + 10.;
                    let pct = read.map_or(0., |_| 8. + 38. * scale());
                    let mark = if high { 12. + 8. } else { 0. };
                    mark + tag + pct
                })
            };
            let free = tc.line_w
                - depth as f32 * 18.
                - if tc.editable { crate::theme::CHECK_BOX + 8. } else { 0. };
            // A large text in the narrowest panel: the size gives way (it is in the name's
            // tooltip, as in the reading file's line of one).
            let sized = end_w.is_none_or(|end| {
                text_w(&bytes(f.length), 12., FontWeight::NORMAL) + 4. + 8. + end <= free
            });
            let end: Vec<AnyElement> = if hot {
                let act = self.file_actions(f, &name, on, tc, window, cx);
                act.map(|a| {
                    overhang(
                        div()
                            .debug_selector(move || format!("ft-act-{idx}"))
                            .flex_shrink_0()
                            .child(a)
                            .into_any_element(),
                    )
                })
                .into_iter()
                .collect()
            } else {
                let mark = high.then(|| high_mark(idx, p).into_any_element());
                let cell = if let Some(read) = reading {
                    reading_cell(idx, read, tip, p).min_w(px(0.)).into_any_element()
                } else {
                    progress_cell(format!("ft-p-{idx}"), progress, tip, p).into_any_element()
                };
                mark.into_iter().chain([cell]).collect()
            };
            return row
                .flex()
                .flex_col()
                .gap(px(2.))
                .py(px(6.))
                .child(div().flex().items_center().min_h(px(20.)).child(label))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_h(px(18.))
                        .when(tc.editable, |d| d.pl(px(crate::theme::CHECK_BOX + 8.)))
                        .when(sized, |d| {
                            d.child(
                                size.ml(px(0.))
                                    .min_w(px(0.))
                                    .debug_selector(move || format!("ft-size-{idx}")),
                            )
                        })
                        .child(
                            div()
                                .ml_auto()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .children(end),
                        ),
                )
                .into_any_element();
        }
        let row = row
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(32.))
            .py(px(2.))
            .child(label);
        let row = if hot {
            let act = self.file_actions(f, &name, on, tc, window, cx);
            row.children(act.map(|a| {
                div()
                    .debug_selector(move || format!("ft-act-{idx}"))
                    .flex_shrink_0()
                    .child(a)
            }))
            .map(|d| {
                if tools.is_empty() {
                    d.child(size)
                } else {
                    d.children(tools)
                }
            })
        } else {
            row.when(high, |d| d.child(high_mark(idx, p)))
            .map(|d| {
                if let Progress::Checking(read) = progress {
                    // Issue #9: the file the check reads now. Its mark and how much of it was
                    // read take the place of its size (in the name's tooltip) and bar, so its
                    // name keeps as much room as its neighbours' even in a narrow column.
                    d.child(reading_cell(idx, read, tip, p))
                } else {
                    d.child(size)
                        .child(progress_cell(format!("ft-p-{idx}"), progress, tip, p))
                }
            })
        };
        row.into_any_element()
    }

    /// Keeps which line of the file list the pointer is over (Tablo shows that line's
    /// controls).
    fn hover_listener(
        &self,
        key: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, on: &bool, _, cx| {
            if *on {
                if this.file_hover.as_deref() != Some(key.as_str()) {
                    this.file_hover = Some(key.clone());
                    cx.notify();
                }
            } else if this.file_hover.as_deref() == Some(key.as_str()) {
                this.file_hover = None;
                cx.notify();
            }
        })
    }

    /// Whether a compact line shows its controls: the pointer is over it, or the keyboard's
    /// focus is in it.
    fn line_hot(&self, key: &str, window: &Window, cx: &gpui_kit::App) -> bool {
        self.file_hover.as_deref() == Some(key)
            || (self.file_key.as_deref() == Some(key)
                && window.last_input_was_keyboard()
                && self.focus.contains_focused(window, cx))
    }

    /// Tab brought the focus into a line: its controls come, and the next Tab goes on to them.
    fn tab_listener(
        &self,
        key: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui_kit::KeyUpEvent, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, e: &gpui_kit::KeyUpEvent, _, cx| {
            if e.keystroke.key == "tab" && this.file_key.as_deref() != Some(key.as_str()) {
                this.file_key = Some(key.clone());
                cx.notify();
            }
        })
    }

    /// F2 with the focus on a file's or a folder's line renames it, not the torrent.
    fn rename_listener(
        path: Vec<String>,
        cx: &mut Context<Self>,
    ) -> impl Fn(&RenameTorrent, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &RenameTorrent, window, cx| {
            this.start_rename(path.clone(), window, cx)
        })
    }

    /// `.ft-act`: the priority (Intake, ticked files) and Play for media files.
    fn file_actions(
        &self,
        f: &TreeFile,
        name: &str,
        on: bool,
        tc: &TreeCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let p = tc.p;
        let media = on && bolttorrent_services::is_media(name);
        let row = tc.row(f.index);
        let prio = (tc.editable && on).then_some(()).and(row).map(|r| {
            let hi = r.priority == Priority::High;
            let idx = f.index;
            let pick: OnPick = Rc::new(move |this: &mut Self, i: usize, cx: &mut Context<Self>| {
                let Some(h) = this.hash.clone() else { return };
                let to = if i == 1 {
                    Priority::High
                } else {
                    Priority::Normal
                };
                let task = this.call(
                    L(
                        "Couldn't change the priority",
                        "Не удалось сменить приоритет",
                    ),
                    move |b| b.set_file_priority(&h, vec![idx], to),
                    cx,
                );
                cx.spawn(
                    async move |this: gpui_kit::WeakEntity<Self>, cx: &mut gpui_kit::AsyncApp| {
                        task.await;
                        let _ = this.update(cx, |this, cx| this.reload_files(cx));
                    },
                )
                .detach();
            });
            let width = prio_width();
            self.select_with_popup(
                &format!("ft-prio-{idx}"),
                if hi {
                    L("High", "Высокий")
                } else {
                    L("Normal", "Обычный")
                },
                true,
                hi,
                width,
                Popup::Priority(idx),
                vec![
                    (L("Normal", "Обычный").to_owned(), !hi),
                    (L("High", "Высокий").to_owned(), hi),
                ],
                pick,
                window,
                p,
                cx,
            )
        });
        if !media && prio.is_none() {
            return None;
        }
        let has_prio = prio.is_some();
        let mut act: Div = div().flex().items_center().flex_shrink_0();
        if has_prio {
            act = act.gap(px(6.));
        }
        if let Some(prio) = prio {
            act = act.child(prio);
        }
        if has_prio && !media && tc.play_slot {
            // Play's place, empty (the 26 px button).
            act = act.child(div().w(px(26.)).flex_shrink_0());
        }
        if media {
            let h = tc.hash.clone();
            let idx = f.index;
            let tip = l2(format!("Play “{name}”"), format!("Смотреть «{name}»"));
            act = act.child(
                icon_button(
                    SharedString::from(format!("ft-play-{idx}")),
                    glyph::PLAY,
                    true,
                    &tip,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L("Couldn't open the player", "Не удалось открыть плеер"),
                        move |b| b.open_in_player(&h, Some(idx)),
                        cx,
                    );
                })),
            );
        }
        Some(act.into_any_element())
    }
}

/// How much of a file is here (None: the engine did not say, or the file is empty).
fn file_share(f: Option<&FileRow>) -> Option<f64> {
    f.filter(|f| f.length > 0)
        .map(|f| f.have_bytes as f64 / f.length as f64)
}

/// The user's text size against the design's.
fn scale() -> f32 {
    super::panel::text_scale()
}

/// Whether a compact line shows its controls: under the pointer, or while its priority's
/// choices are open or on their way out (they hang under its select).
fn file_line_hot(hovered: bool, popup: Option<Popup>, gone: Option<Popup>, idx: u32) -> bool {
    hovered || popup == Some(Popup::Priority(idx)) || gone == Some(Popup::Priority(idx))
}

/// What a compact line says at its end ([`progress_cell`]).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Progress {
    /// Unticked: it is not downloaded.
    Skipped,
    /// "Delete from disk…" took it (issue #34), and it is not ticked again.
    Deleted,
    /// The engine said nothing (or the file is empty).
    Unknown,
    /// All here: a faint tick, no bar.
    Done,
    /// Something is left: a short bar and the percent.
    Part(f64),
    /// The check of the files has not come to it yet (issue #9).
    Waiting,
    /// The check reads it: how much of it so far (a quick check reads a few pieces: None).
    Checking(Option<f64>),
    /// The check could not read it.
    Unreadable,
}

fn progress_of(share: Option<f64>, on: bool) -> Progress {
    match share {
        _ if !on => Progress::Skipped,
        None => Progress::Unknown,
        Some(s) if s >= 1. => Progress::Done,
        Some(s) => Progress::Part(s),
    }
}

/// What a file's line ends with: while the files are checked, where the check is with it (once
/// past it, what it found, as any time); else how far it is.
fn file_progress(f: Option<&FileRow>, on: bool) -> Progress {
    let check = f.and_then(|f| f.check);
    match check {
        _ if !on && f.is_some_and(|f| f.deleted) => Progress::Deleted,
        Some(_) if !on => Progress::Skipped,
        Some(FileCheck::Waiting) => Progress::Waiting,
        Some(FileCheck::Reading { checked }) => Progress::Checking(
            checked.and_then(|n| f.filter(|f| f.length > 0).map(|f| n as f64 / f.length as f64)),
        ),
        Some(FileCheck::Checked { unreadable: true }) => Progress::Unreadable,
        Some(FileCheck::Checked { .. }) | None => progress_of(file_share(f), on),
    }
}

/// What «deleted» at the end of a file's line means.
fn deleted_words() -> &'static str {
    L(
        "Deleted from the disk. Tick it to download it again",
        "Удалён с\u{a0}диска. Отметьте файл, чтобы скачать его снова",
    )
}

/// The check has not told yet how much of the file is here: nothing is said of what is left.
fn unknown_yet(check: Option<FileCheck>) -> bool {
    matches!(check, Some(FileCheck::Waiting | FileCheck::Reading { .. }))
}

/// A file's place in the check in words, for its tooltip.
fn check_words(c: FileCheck, f: &FileRow) -> String {
    match c {
        FileCheck::Waiting => L(
            "Waiting: the check of the files has not come to it yet",
            "Ждёт: проверка файлов до него ещё не дошла",
        )
        .to_owned(),
        FileCheck::Reading { checked: Some(n) } => {
            let (a, b) = (bytes(n), bytes(f.length));
            l2(
                format!("Being checked: {a} of {b} read"),
                format!("Проверяется: прочитано {a} из {b}"),
            )
        }
        FileCheck::Reading { checked: None } => L(
            "Quick check: a few of its pieces are read against the progress saved last time",
            "Быстрая проверка: несколько его кусков сверяются с сохранённым прогрессом",
        )
        .to_owned(),
        FileCheck::Checked { unreadable: true } => L(
            "Checked: it could not be read",
            "Проверен: прочитать не удалось",
        )
        .to_owned(),
        FileCheck::Checked { .. } => match file_share(Some(f)) {
            Some(s) if s >= 1. => {
                L("Checked: all of it is here", "Проверен: есть целиком").to_owned()
            }
            Some(s) if s > 0. => {
                let s = percent(s);
                l2(format!("Checked: {s} of it is whole"), format!("Проверен: цел на {s}"))
            }
            _ => L("Checked: none of it is here", "Проверен: его нет").to_owned(),
        },
    }
}

/// Issue #9: the mark of the file the check of the files reads now, beside its name in Classic and
/// at the end of its line in Tablo (`reading_cell`).
fn checking_tag(idx: u32, p: &Palette) -> gpui_kit::Stateful<Div> {
    div()
        .id(SharedString::from(format!("ft-now-{idx}")))
        .debug_selector(move || format!("ft-checking-{idx}"))
        .flex_shrink_0()
        .px(px(5.))
        .rounded(crate::theme::r(3.))
        .bg(p.amber.opacity(0.14))
        .text_color(p.amber)
        .text_size(crate::theme::fs(11.))
        .line_height(crate::theme::fs(16.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(L("checking", "проверяется"))
        .tooltip(ui::tip(L(
            "The check of the files reads it now",
            "Проверка файлов читает его сейчас",
        )))
}

/// Classic's cell of how far a file is, while the files are checked: «waiting», an amber bar of
/// what the check read of it, or once past it what it found (a red word if it could not read it).
fn check_cell(idx: u32, c: FileCheck, f: &FileRow, p: &Palette) -> gpui_kit::Stateful<Div> {
    classic_cell(format!("ft-p-{idx}"), file_progress(Some(f), true), p)
        .tooltip(ui::tip(check_words(c, f)))
}

/// Classic's cell of how far a file or a folder is, in a check of the files ([`check_cell`]).
fn classic_cell(id: String, progress: Progress, p: &Palette) -> gpui_kit::Stateful<Div> {
    let cell = div()
        .id(SharedString::from(id))
        .flex_shrink_0()
        .w(px(done_w()))
        .py(px(4.))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_size(crate::theme::fs(11.5))
        .font_weight(FontWeight::NORMAL);
    let bar = |s: f64, fill| {
        crate::views::tablo::meters::meter(s as f32, 4., fill, p.piece_miss).w_full()
    };
    match progress {
        Progress::Waiting => cell.text_color(p.text_3).child(L("waiting", "ждёт")),
        Progress::Checking(Some(s)) => cell.child(bar(s, p.amber)),
        Progress::Checking(None) => cell.text_color(p.amber).child(L("checking", "проверка")),
        Progress::Unreadable => cell.text_color(p.red).child(L("unreadable", "не читается")),
        Progress::Done => cell.child(bar(1., p.k)),
        Progress::Part(s) => cell.child(bar(s, p.text)),
        Progress::Deleted => cell.text_color(p.text_3).child(L("deleted", "удалён")),
        Progress::Skipped | Progress::Unknown => cell,
    }
}

/// The end of a compact line, one width in every line so the sizes stand in one column: a
/// 34 px bar and the percent only where something is left to download, a faint tick once all
/// is here, «не качаем» for what is unticked. While the files are checked: «ждёт», an amber bar
/// and percent of what the check read, «не читается». `tip` says it in words.
fn progress_cell(
    id: String,
    progress: Progress,
    tip: Option<String>,
    p: &Palette,
) -> gpui_kit::Stateful<Div> {
    let pct_w = 38. * scale();
    let cell = div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .flex_shrink_0()
        .w(px(34. + 8. + pct_w))
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .whitespace_nowrap()
        .text_size(crate::theme::fs(12.))
        .font_weight(FontWeight::NORMAL)
        .font_features(crate::theme::tnum())
        .text_color(p.text_2);
    let bar_and_pct = |cell: gpui_kit::Stateful<Div>, s: f64, fill| {
        cell.child(
            div().w(px(34.)).flex_shrink_0().child(
                crate::views::tablo::meters::meter(s as f32, 3., fill, p.piece_miss).w_full(),
            ),
        )
        .child(
            div()
                .w(px(pct_w))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child(percent(s)),
        )
    };
    let (cell, said) = match progress {
        Progress::Skipped => (cell.text_color(p.text_3).child(L("skipped", "не качаем")), None),
        Progress::Deleted => (
            cell.text_color(p.text_3).child(L("deleted", "удалён")),
            Some(deleted_words().to_owned()),
        ),
        Progress::Unknown => (cell, None),
        Progress::Done => (
            cell.text_color(p.text_3).child(icon(glyph::CHECK, 12.)),
            Some(L("All here", "Есть целиком").to_owned()),
        ),
        Progress::Part(s) => (bar_and_pct(cell, s, p.text), Some(percent(s))),
        Progress::Waiting => (cell.text_color(p.text_3).child(L("waiting", "ждёт")), None),
        Progress::Checking(Some(s)) => (
            bar_and_pct(cell.text_color(p.amber), s, p.amber),
            Some(percent(s)),
        ),
        Progress::Checking(None) => (
            cell.text_color(p.amber).child(L("checking", "проверка")),
            None,
        ),
        Progress::Unreadable => (
            cell.text_color(p.red).child(L("unreadable", "не читается")),
            None,
        ),
    };
    match tip.or(said) {
        Some(t) => cell.tooltip(ui::tip(t)),
        None => cell,
    }
}

/// Issue #9, the end of Tablo's line of the file the check reads now: the «checking» mark and the
/// share of it read (a quick check says none), right-aligned in the room of the size and the bar,
/// so the percents and the sizes of the other lines stay in their columns.
fn reading_cell(
    idx: u32,
    read: Option<f64>,
    tip: Option<String>,
    p: &Palette,
) -> gpui_kit::Stateful<Div> {
    let pct_w = 38. * scale();
    let cell = div()
        .id(SharedString::from(format!("ft-p-{idx}")))
        .debug_selector(move || format!("ft-reading-{idx}"))
        .flex_shrink_0()
        .min_w(px(56. * scale() + 8. + 34. + 8. + pct_w))
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .whitespace_nowrap()
        .text_size(crate::theme::fs(12.))
        .font_weight(FontWeight::NORMAL)
        .font_features(crate::theme::tnum())
        .text_color(p.amber)
        .child(checking_tag(idx, p))
        .children(read.map(|s| {
            div()
                .w(px(pct_w))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child(percent(s))
        }));
    match tip {
        Some(t) => cell.tooltip(ui::tip(t)),
        None => cell,
    }
}

/// The mark of a file of high priority, before how far it is.
fn high_mark(idx: u32, p: &Palette) -> gpui_kit::Stateful<Div> {
    div()
        .id(SharedString::from(format!("ft-hi-{idx}")))
        .flex_shrink_0()
        .text_color(p.text_2)
        .child(icon(glyph::UP, 12.))
        .tooltip(ui::tip(L("High priority", "Высокий приоритет")))
}

/// A control in a line of two ([`LINE_OVERHANG`]).
fn overhang(control: AnyElement) -> AnyElement {
    div()
        .flex_shrink_0()
        .my(px(-LINE_OVERHANG))
        .child(control)
        .into_any_element()
}

/// `.ft-sz`: a size at the end of a row.
fn size_cell(text: String, p: &Palette) -> Div {
    div()
        .ml_auto()
        .flex_shrink_0()
        .flex()
        .justify_end()
        .whitespace_nowrap()
        .text_size(crate::theme::fs(12.))
        .font_weight(FontWeight::NORMAL)
        .font_features(crate::theme::tnum())
        .text_color(p.text_3)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_wants_every_word_somewhere_in_the_path() {
        let row = |i: u32, path: &[&str]| FileRow {
            index: i,
            path: path.iter().map(|s| s.to_string()).collect(),
            length: 1,
            have_bytes: 0,
            included: true,
            priority: Priority::Normal,
            folder: None,
            check: None,
            deleted: false,
        };
        let rows = [
            row(0, &["Season 1", "E01.mkv"]),
            row(1, &["Season 1", "E01.srt"]),
            row(2, &["Season 2", "E01.MKV"]),
        ];
        assert_eq!(matching(&rows, ""), vec![0, 1, 2]);
        assert_eq!(matching(&rows, "mkv"), vec![0, 2]);
        assert_eq!(matching(&rows, "mkv season 2"), vec![2]);
        assert_eq!(matching(&rows, "SRT"), vec![1]);
        assert!(matching(&rows, "flac").is_empty());
    }

    #[test]
    fn folders_add_up_what_is_ticked_in_them() {
        let row = |i: u32, path: &[&str]| FileRow {
            index: i,
            path: path.iter().map(|s| s.to_string()).collect(),
            length: 10,
            have_bytes: u64::from(i),
            included: true,
            priority: Priority::Normal,
            folder: None,
            check: None,
            deleted: false,
        };
        let rows = [
            row(1, &["Show", "a.mkv"]),
            row(2, &["Show", "Extras", "b.txt"]),
            row(3, &["Show", "Extras", "Deep", "c.txt"]),
        ];
        let t = FileTree::new(&rows);
        assert!(t.media);
        // The third file has high priority.
        let one = |i: u32| {
            let f = rows.iter().find(|f| f.index == i)?;
            Some((f.length, f.have_bytes, i == 3, None))
        };
        let mut sums = HashMap::new();
        FileTree::add_up(&t.top, &one, &BTreeSet::from([1, 3]), &mut sums);
        let sum = |files, on, size, have, high, left| Ticked {
            files,
            on,
            size,
            have,
            high,
            left,
            ..Ticked::default()
        };
        assert_eq!(sums[&t.top.id], sum(3, 2, 20, 4, 1, 16));
        let extras = &t.top.dirs[0];
        assert_eq!(sums[&extras.id], sum(2, 1, 10, 3, 1, 7));
        // What orders a folder among its neighbours: what its line shows.
        let f = sums[&extras.id].facts();
        assert_eq!((f.size, f.done, f.priority, f.left), (10, Some(0.3), 2, 7));
        let none = Ticked {
            files: 2,
            ..Ticked::default()
        };
        assert_eq!((none.facts().priority, none.facts().done), (0, None));
        assert_eq!(extras.path(), Some(vec!["Show".into(), "Extras".into()]));
        assert_eq!(extras.dirs[0].path().unwrap().last().unwrap(), "Deep");
    }

    /// Issue #9: till the check has told of every ticked file of a folder, its line says where
    /// the check is with them, not a share that would be a guess, and nothing of what is left.
    #[test]
    fn a_folder_in_a_check_says_where_the_check_is() {
        let row = |i: u32, path: &[&str]| FileRow {
            index: i,
            path: path.iter().map(|s| s.to_string()).collect(),
            length: 10,
            have_bytes: 10,
            included: true,
            priority: Priority::Normal,
            folder: None,
            check: None,
            deleted: false,
        };
        let rows = [
            row(1, &["Show", "a.mkv"]),
            row(2, &["Show", "Extras", "b.txt"]),
            row(3, &["Show", "Extras", "c.txt"]),
        ];
        let t = FileTree::new(&rows);
        let extras = t.top.dirs[0].id.clone();
        let sums_with = |checks: [Option<FileCheck>; 3], sel: &[u32]| {
            let of = |i: u32| Some((10, 10, false, checks[i as usize - 1]));
            let mut sums = HashMap::new();
            FileTree::add_up(&t.top, &of, &sel.iter().copied().collect(), &mut sums);
            sums
        };
        let read = Some(FileCheck::Checked { unreadable: false });
        let reading = Some(FileCheck::Reading { checked: Some(4) });
        let waiting = Some(FileCheck::Waiting);
        // The check reads a file of Extras: the top says so too; Extras' other file waits.
        let s = sums_with([read, reading, waiting], &[1, 2, 3]);
        assert_eq!(s[&t.top.id].progress(true), Progress::Checking(None));
        assert_eq!(s[&extras].progress(true), Progress::Checking(None));
        assert!(s[&extras].unknown_yet());
        // Past Show's own file, not yet in Extras: it waits.
        let s = sums_with([read, waiting, waiting], &[1, 2, 3]);
        assert_eq!(s[&extras].progress(true), Progress::Waiting);
        // Done with Extras: what it found, as any time; an unticked file is not waited for.
        let s = sums_with([read, read, waiting], &[1, 2]);
        assert_eq!(s[&extras].progress(true), Progress::Done);
        assert!(!s[&extras].unknown_yet());
        assert_eq!(s[&extras].progress(false), Progress::Skipped);
        // No check: the share.
        let s = sums_with([None, None, None], &[1, 2, 3]);
        assert_eq!(s[&t.top.id].progress(true), Progress::Done);
    }

    /// Round 13, «Файлы» in one line: a bar only where something is left to download.
    #[test]
    fn a_line_ends_with_a_bar_only_while_something_is_left() {
        assert_eq!(progress_of(Some(0.07), true), Progress::Part(0.07));
        assert_eq!(progress_of(Some(0.), true), Progress::Part(0.));
        assert_eq!(progress_of(Some(1.), true), Progress::Done);
        assert_eq!(progress_of(Some(0.5), false), Progress::Skipped);
        assert_eq!(progress_of(None, true), Progress::Unknown);
        // The line's controls stay while its priority's choices are open or leaving.
        assert!(file_line_hot(true, None, None, 3));
        assert!(!file_line_hot(false, None, None, 3));
        assert!(file_line_hot(false, Some(Popup::Priority(3)), None, 3));
        assert!(file_line_hot(false, None, Some(Popup::Priority(3)), 3));
        assert!(!file_line_hot(false, Some(Popup::Priority(4)), None, 3));
    }

    /// Issue #9: while the files are checked, a line says where the check is with its file.
    #[test]
    fn a_line_in_a_check_says_where_the_check_is_with_its_file() {
        let row = |have, check| FileRow {
            index: 0,
            path: vec!["a.flac".to_owned()],
            length: 200,
            have_bytes: have,
            included: true,
            priority: Priority::Normal,
            folder: None,
            check,
            deleted: false,
        };
        let of = |have, check, on| file_progress(Some(&row(have, check)), on);
        assert_eq!(of(50, None, true), Progress::Part(0.25), "no check: as always");
        assert_eq!(of(0, Some(FileCheck::Waiting), true), Progress::Waiting);
        let gone = FileRow { included: false, deleted: true, ..row(0, None) };
        assert_eq!(file_progress(Some(&gone), false), Progress::Deleted);
        assert_eq!(file_progress(Some(&gone), true), Progress::Part(0.), "ticked again");
        let reading = FileCheck::Reading { checked: Some(150) };
        assert_eq!(of(100, Some(reading), true), Progress::Checking(Some(0.75)));
        let quick = FileCheck::Reading { checked: None };
        assert_eq!(of(200, Some(quick), true), Progress::Checking(None));
        let read = FileCheck::Checked { unreadable: false };
        assert_eq!(of(200, Some(read), true), Progress::Done);
        assert_eq!(of(186, Some(read), true), Progress::Part(0.93));
        let bad = FileCheck::Checked { unreadable: true };
        assert_eq!(of(0, Some(bad), true), Progress::Unreadable);
        assert_eq!(of(0, Some(FileCheck::Waiting), false), Progress::Skipped);
        // What is left is not said before the check has read the file.
        assert!(unknown_yet(Some(FileCheck::Waiting)) && unknown_yet(Some(reading)));
        assert!(!unknown_yet(Some(read)) && !unknown_yet(None));
    }

    /// Issue #8: another order is taken at once; new progress moves the lines at most every five
    /// seconds, and not while they are pointed at, chosen from or renamed.
    #[test]
    fn the_lines_move_only_when_nobody_is_reading_them() {
        let t0 = Instant::now();
        let size = FileOrder::default().pick(FileKey::Size);
        let left = FileOrder::default().pick(FileKey::Left);
        assert!(resort_due(None, FileOrder::default(), false, true, t0), "a new tree");
        let was = Some((size, t0));
        assert!(resort_due(was, left, false, true, t0), "another order: at once, held or not");
        assert!(!resort_due(was, size, false, false, t0 + RESORT * 3), "nothing changed");
        assert!(!resort_due(was, size, true, false, t0 + RESORT / 2), "too soon");
        assert!(resort_due(was, size, true, false, t0 + RESORT), "five seconds on");
        assert!(!resort_due(was, size, true, true, t0 + RESORT * 3), "pointed at");
    }

    #[test]
    fn media_is_known_by_its_extension() {
        assert!(bolttorrent_services::is_media("01 — part 1.MKV"));
        assert!(bolttorrent_services::is_media("song.flac"));
        assert!(!bolttorrent_services::is_media("readme.txt"));
        assert!(!bolttorrent_services::is_media("mkv"));
    }
}
