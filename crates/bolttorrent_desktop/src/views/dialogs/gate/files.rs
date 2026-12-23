//! The files of a torrent in the add dialog: the tree with its ticks, the torrent's own folder
//! first, and the box that finds among them.

use std::collections::{BTreeSet, HashMap, HashSet};

use gpui_kit::{
    AnyElement, App, Context, Div, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement as _, ParentElement as _, Pixels, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, component::input::Input, div,
    prelude::FluentBuilder as _, px,
};

use super::{GateView, mask_matcher, names};
use crate::{
    api::{Kind, Preview},
    format::bytes,
    i18n::{L, Lf, count},
    theme::{self, KeyStop as _, Palette, glyph},
    views::{
        details::ui,
        dialogs::{self, Btn, Size, btn, check, glyph_el, input_frame, scroll_thumb, tip},
        list::viewport::line_key,
        tree::{Node, TreeFile, build as build_tree, build_whole},
    },
};

/// Up to this many rows the file list grows with the body, which alone scrolls; a longer one
/// keeps a box of its own and draws only the rows in sight.
const ROWS_GROW: usize = 200;
/// The folders start open while the whole tree has no more lines than this: the seasons of a
/// series are ticked one by one, and not looked for among its episodes.
const LINES_OPEN: usize = 14;
/// With fewer files than this there is nothing to look for among them.
const FIND_FROM: usize = 9;

/// Before adding to Air: is the file on disk with the right size.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Ok,
    Missing,
    Size,
}

/// The files of a preview as the dialog shows them.
#[derive(Default)]
pub(super) struct Listed {
    pub(super) files: Vec<TreeFile>,
    /// The files by folders; a lone top folder has a line of its own where it can be renamed.
    pub(super) top: Option<Node>,
    /// For Air: what the check of the folder said of each.
    pub(super) statuses: HashMap<u32, Status>,
    /// Folders less deep than this start open (the torrent's own folder is the 0th).
    open_to: usize,
}

impl Listed {
    /// `names`: what the files are called now; None for Air, which never renames them.
    pub(super) fn of(preview: &Preview, names: Option<&names::Names>) -> Self {
        let files: Vec<TreeFile> = preview
            .files
            .iter()
            .map(|f| TreeFile {
                index: f.index,
                path: names
                    .and_then(|n| n.path(f.index))
                    .map_or_else(|| f.path.clone(), <[String]>::to_vec),
                length: f.length,
                have: None,
            })
            .collect();
        let mut statuses = HashMap::new();
        if let Some(c) = &preview.air {
            let missing: HashSet<&str> = c.missing.iter().map(String::as_str).collect();
            let wrong_size: HashSet<&str> = c.wrong_size.iter().map(String::as_str).collect();
            for f in &files {
                let rel = f.path.join(std::path::MAIN_SEPARATOR_STR);
                let status = if missing.contains(rel.as_str()) {
                    Status::Missing
                } else if wrong_size.contains(rel.as_str()) {
                    Status::Size
                } else {
                    Status::Ok
                };
                statuses.insert(f.index, status);
            }
        }
        let build = if names.is_some() { build_whole } else { build_tree };
        let top = build(files.clone());
        Self {
            open_to: opens_to(&top),
            top: Some(top),
            files,
            statuses,
        }
    }

    /// The folders that start open stay the same when a name changes.
    pub(super) fn opened_as(&mut self, before: &Listed) {
        self.open_to = before.open_to;
    }
}

/// How many lines the tree has with the folders less deep than `open_to` open.
fn lines_with(node: &Node, depth: usize, open_to: usize) -> usize {
    let folders = node.dirs.iter().map(|d| {
        1 + if depth < open_to { lines_with(d, depth + 1, open_to) } else { 0 }
    });
    folders.sum::<usize>() + node.files.len()
}

/// As deep as it stays readable; a folder alone on its level says nothing closed.
fn opens_to(top: &Node) -> usize {
    let mut open_to = 1;
    let mut lines = lines_with(top, 1, 1);
    loop {
        let more = lines_with(top, 1, open_to + 1);
        if more == lines || more > LINES_OPEN && lines > 1 {
            return open_to;
        }
        (open_to, lines) = (open_to + 1, more);
    }
}

/// One row of the file tree as it is unfolded now.
#[derive(Clone, Copy)]
pub(super) enum Line<'a> {
    Dir(&'a Node, usize),
    File(&'a TreeFile, usize),
}

impl Line<'_> {
    fn key(&self) -> u64 {
        match self {
            Line::Dir(d, _) => line_key(&d.id),
            Line::File(f, _) => line_key(f.index),
        }
    }
}

/// What the box over the files finds.
#[derive(Default)]
pub(super) struct Finder {
    /// The box is open.
    pub(super) open: bool,
    /// What it says now; None: nothing is typed, all the files show.
    found: Option<Found>,
}

enum Found {
    Files { set: BTreeSet<u32>, tree: Node },
    /// The regular expression has a bracket too many.
    Unreadable,
}

impl GateView {
    // ---- finding ------------------------------------------------------------------------------

    pub(super) fn find_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.one.preview.is_none() || self.one.listed.files.len() < FIND_FROM {
            return;
        }
        if !std::mem::replace(&mut self.one.finder.open, true)
            && let Some(i) = &self.inputs
        {
            // What another torrent of the list was searched for.
            i.mask.update(cx, |s, cx| s.set_value("", window, cx));
        }
        if let Some(i) = &self.inputs {
            dialogs::focus_later(i.mask.focus_handle(cx), window, cx);
        }
        cx.notify();
    }

    /// Esc: the box goes and all the files show again. True when it was open.
    pub(super) fn close_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.one.finder.open {
            return false;
        }
        self.one.finder = Finder::default();
        if let Some(i) = &self.inputs {
            i.mask.update(cx, |s, cx| s.set_value("", window, cx));
        }
        window.focus(&self.focus.handle, cx);
        cx.notify();
        true
    }

    /// The box says something else, or the files have other names.
    pub(super) fn find_again(&mut self, cx: &App) {
        let Some(i) = self.inputs.as_ref().filter(|_| self.one.finder.open) else {
            return;
        };
        let typed = i.mask.read(cx).value().trim().to_owned();
        self.one.finder.found = match mask_matcher(&typed) {
            _ if typed.is_empty() => None,
            Err(_) => Some(Found::Unreadable),
            Ok(re) => {
                // By the names in the tree, those given here too.
                let hit = self.one.listed.files.iter().filter(|f| re.is_match(&f.path.join("/")));
                let hit: Vec<TreeFile> = hit.cloned().collect();
                Some(Found::Files {
                    set: hit.iter().map(|f| f.index).collect(),
                    tree: build_whole(hit),
                })
            }
        };
        self.files_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
    }

    fn found(&self) -> Option<&BTreeSet<u32>> {
        match &self.one.finder.found {
            Some(Found::Files { set, .. }) => Some(set),
            _ => None,
        }
    }

    /// Only what the box found is downloaded.
    pub(super) fn tick_found(&mut self, cx: &mut Context<Self>) {
        if let Some(set) = self.found().filter(|s| !s.is_empty()) {
            self.one.sel = set.clone();
            cx.notify();
        }
    }

    /// «Все» and «Ничего»: of the files in sight.
    fn tick_all(&mut self, on: bool, cx: &mut Context<Self>) {
        let of: Vec<u32> = match self.found() {
            Some(set) => set.iter().copied().collect(),
            None => self.one.listed.files.iter().map(|f| f.index).collect(),
        };
        if on {
            self.one.sel.extend(of);
        } else {
            of.iter().for_each(|i| {
                self.one.sel.remove(i);
            });
        }
        cx.notify();
    }

    // ---- the tree -----------------------------------------------------------------------------

    pub(super) fn is_open(&self, id: &str, depth: usize) -> bool {
        // What is found shows wherever it lies.
        self.found().is_some() || (depth < self.one.listed.open_to) != self.one.toggled.contains(id)
    }

    /// The rows of the file tree (FileTree.tsx), flattened.
    fn unfold<'a>(&self, node: &'a Node, depth: usize, out: &mut Vec<Line<'a>>) {
        for d in &node.dirs {
            out.push(Line::Dir(d, depth));
            if self.is_open(&d.id, depth) {
                self.unfold(d, depth + 1, out);
            }
        }
        out.extend(node.files.iter().map(|f| Line::File(f, depth)));
    }

    /// The lines on screen: the torrent's own folder, where it gets one, and what is in it.
    fn lines<'a>(&self, listed: &'a Listed, found: Option<&'a Found>) -> Vec<Line<'a>> {
        let mut lines = Vec::new();
        let tree = match found {
            Some(Found::Files { tree, .. }) => Some(tree),
            Some(Found::Unreadable) => None,
            None => listed.top.as_ref(),
        };
        let Some(top) = tree else { return lines };
        if self.own_default().is_none() || found.is_some() {
            self.unfold(top, 1, &mut lines);
            return lines;
        }
        lines.push(Line::Dir(top, 0));
        if self.is_open(&top.id, 0) {
            self.unfold(top, 1, &mut lines);
        }
        lines
    }

    /// One file and no folder of its own: the head of the dialog has said its name and size.
    pub(super) fn file_alone(&self) -> Option<u32> {
        match self.one.listed.files.as_slice() {
            [one] if self.own_default().is_none() && self.kind == Kind::Intake => Some(one.index),
            _ => None,
        }
    }

    fn tree_row(
        &self,
        line: Line,
        editable: bool,
        statuses: &HashMap<u32, Status>,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Without the torrent's own folder the top level starts at the edge.
        let base = usize::from(self.own_default().is_none() || self.found().is_some());
        let step = |depth: usize| depth.saturating_sub(base) as f32 * 18.;
        match line {
            Line::Dir(d, depth) => {
                let all = d.all();
                let files: Vec<u32> = all.iter().map(|f| f.index).collect();
                let on = |f: &&&TreeFile| !editable || self.one.sel.contains(&f.index);
                let ticked = all.iter().filter(on).count();
                let size: u64 = all.iter().filter(on).map(|f| f.length).sum();
                let open = self.is_open(&d.id, depth);
                let id = d.id.clone();
                let path = names::folder_path(d);
                let name = if depth == 0 { self.own_folder() } else { d.name.clone() };
                let key = if depth == 0 { "root".to_owned() } else { path.join("/") };
                let group = SharedString::from(format!("g-row-{key}"));
                let under = path.clone();
                let naming = self.name_field(&path, window, p, cx);
                let label = name_and_buttons(
                    Some(theme::svg_icon(if open { "folder-open" } else { "folder" }, 16., p.text_3)),
                    &name,
                    self.name_buttons(&path, None, &group, p, cx),
                );
                let all_on = ticked == files.len();
                let twisty_hover = p.raise_2;
                let finds = self.found().is_some();
                let twisty = div()
                    .id(SharedString::from(format!("ft-tw-{}", d.id)))
                    .flex_shrink_0()
                    .size(px(24.))
                    .ml(px(-4.))
                    .rounded(theme::r(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.text_3)
                    // Everything found is in sight: there is nothing to fold.
                    .when(!finds, |d| {
                        d.cursor_pointer()
                            .key_stop()
                            .hover(move |s| s.bg(twisty_hover))
                            .child(glyph_el(
                                if open { glyph::CHEVRON_DOWN } else { glyph::CHEVRON_RIGHT },
                                12.,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.leave_names(&under);
                                if !this.one.toggled.remove(&id) {
                                    this.one.toggled.insert(id.clone());
                                }
                                cx.notify();
                            }))
                    });
                let row = tree_line(format!("ft-{}", d.id), &group, step(depth), p)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(twisty)
                    .map(|this| {
                        if let Some(field) = naming {
                            this.child(named(theme::check_box(all_on, ticked > 0, p), field))
                        } else if editable {
                            let tick = check(
                                SharedString::from(format!("ft-ck-{}", d.id)),
                                all_on,
                                ticked > 0,
                                label,
                                p,
                            );
                            this.child(self.name_focus(tick, &path).flex_1().on_click(cx.listener(
                                move |this, _, _, cx| {
                                    for f in &files {
                                        if all_on {
                                            this.one.sel.remove(f);
                                        } else {
                                            this.one.sel.insert(*f);
                                        }
                                    }
                                    cx.notify();
                                },
                            )))
                        } else {
                            this.child(label.flex_1())
                        }
                    })
                    .child(size_cell(bytes(size), p));
                let selector = format!("g-dir-{key}");
                self.name_line(row, path, cx)
                    .debug_selector(move || selector)
                    .into_any_element()
            }
            Line::File(f, depth) => {
                let name = f.path.last().cloned().unwrap_or_default();
                let on = !editable || self.one.sel.contains(&f.index);
                let index = f.index;
                let group = SharedString::from(format!("g-row-{index}"));
                let naming = self.name_field(&f.path, window, p, cx);
                let long = name.chars().count() > 56;
                let row = tree_line(format!("ft-f-{index}"), &group, step(depth) + 28., p)
                    .map(|this| {
                        if let Some(field) = naming {
                            return this.child(named(theme::check_box(on, false, p), field));
                        }
                        let buttons = self.name_buttons(&f.path, Some(index), &group, p, cx);
                        let label = name_and_buttons(None, &name, buttons)
                            .text_color(if on { p.text } else { p.text_3 });
                        if !editable {
                            return this.child(label.flex_1());
                        }
                        let tick = check(
                            SharedString::from(format!("ft-fc-{index}")),
                            on,
                            false,
                            label,
                            p,
                        );
                        this.child(self.name_focus(tick, &f.path).flex_1().on_click(cx.listener(
                            move |this, _, _, cx| {
                                if !this.one.sel.remove(&index) {
                                    this.one.sel.insert(index);
                                }
                                cx.notify();
                            },
                        )))
                    })
                    .when(long, |d| d.tooltip(tip(name.clone())))
                    .when_some(
                        statuses.get(&f.index).copied().filter(|s| *s != Status::Ok),
                        |this, s| {
                            let text = if s == Status::Missing {
                                L("missing on disk", "нет на диске")
                            } else {
                                L("size differs", "другой размер")
                            };
                            this.child(tag(text).text_color(p.red))
                        },
                    )
                    // Left out by the excluded names of Settings → Downloads.
                    .when(editable && !on && self.one.excluded.contains(&f.index), |this| {
                        let text = L("excluded by name", "исключён по имени");
                        this.child(tag(text).text_color(p.text_3))
                    })
                    .children(self.there_tag(index, f.length, p))
                    .child(size_cell(bytes(f.length), p));
                self.name_line(row, f.path.clone(), cx)
                    .debug_selector(move || format!("g-file-{index}"))
                    .into_any_element()
            }
        }
    }

    // ---- the part of the dialog ---------------------------------------------------------------

    /// The files with their heading; `editable`: they can be ticked (not Air's).
    pub(super) fn render_files(
        &mut self,
        editable: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        // Of one file only a new name can be asked for (`name_act`): then its line is here.
        if self.file_alone().is_some() && !self.one.names.shows_alone() {
            return None;
        }
        let alone = self.file_alone().is_some();
        let list = self.render_list(editable, p, window, cx);
        Some(
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .when(!alone, |d| d.child(self.files_head(editable, p, cx)))
                .when(alone, |d| d.pt(px(12.)))
                .when(self.one.finder.open, |d| d.children(self.find_box(p, window, cx)))
                .child(list),
        )
    }

    /// «Файлы», and what is done to all of them.
    fn files_head(&self, editable: bool, p: &Palette, cx: &mut Context<Self>) -> Div {
        let n = self.one.listed.files.len();
        let quiet = |id: &'static str, label: &'static str| {
            btn(id, Btn::Quiet, Size::Sm, None, label, false, p)
        };
        heading(L("Files", "Файлы"), p).when(editable && n > 1, |d| {
            d.child(div().flex_1())
                .child(
                    quiet("g-all", L("All", "Все"))
                        .on_click(cx.listener(|this, _, _, cx| this.tick_all(true, cx))),
                )
                .child(
                    quiet("g-none", L("None", "Ничего"))
                        .on_click(cx.listener(|this, _, _, cx| this.tick_all(false, cx))),
                )
                .when(n >= FIND_FROM, |d| {
                    let words = L("Find files (Ctrl+F)", "Найти файлы (Ctrl+F)");
                    d.child(
                        ui::icon_button("g-find", glyph::SEARCH, false, &crate::keys::shown(words), p)
                            .debug_selector(|| "g-find".into())
                            .on_click(cx.listener(|this, _, window, cx| {
                                if !this.close_finder(window, cx) {
                                    this.find_files(window, cx);
                                }
                            })),
                    )
                })
        })
    }

    /// The box that finds: the lines follow what is typed, and one press ticks them alone.
    fn find_box(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let mask = self.inputs.as_ref()?.mask.clone();
        let focused = mask.focus_handle(cx).contains_focused(window, cx);
        let bad = matches!(self.one.finder.found, Some(Found::Unreadable));
        let n = self.found().map_or(0, BTreeSet::len);
        let only = if n > 0 {
            Lf!("Only these {n}", "Только эти {n}")
        } else {
            L("Only these", "Только эти").to_owned()
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .mb(px(8.))
                .child(
                    input_frame(focused, bad, p).flex_1().min_w_0().h(px(32.)).px(px(10.)).child(
                        Input::new(&mask)
                            .appearance(false)
                            .bordered(false)
                            .h(px(30.))
                            .px_0()
                            .text_size(theme::fs(13.)),
                    ),
                )
                .child(
                    btn("g-mask", Btn::Ghost, Size::Md, None, only, n == 0, p)
                        .tooltip(tip(L(
                            "Tick what is found and nothing else",
                            "Отметить найденные, остальные снять",
                        )))
                        .when(n > 0, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| this.tick_found(cx)))
                        }),
                ),
        )
    }

    fn render_list(
        &mut self,
        editable: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let listed = self.one.listed.clone();
        let this = &*self;
        let lines = this.lines(&listed, this.one.finder.found.as_ref());
        let nothing = match &this.one.finder.found {
            Some(Found::Unreadable) => Some(L(
                "Check the brackets of the expression",
                "Проверьте скобки в выражении",
            )),
            Some(Found::Files { set, .. }) if set.is_empty() => {
                Some(L("No such files", "Таких файлов нет"))
            }
            _ => None,
        };
        // One scroll: the list is as tall as its rows and the body scrolls (the wheel used to move
        // the list one moment and the dialog the next). A very long list keeps a box of its own.
        let grows = lines.len() <= ROWS_GROW;
        let scroll = this.files_scroll.clone();
        let rows = if grows {
            let rows: Vec<AnyElement> = lines
                .iter()
                .map(|l| this.tree_row(*l, editable, &listed.statuses, p, window, cx))
                .collect();
            div().children(rows)
        } else {
            // The name being changed is drawn wherever its line is.
            let held = this.one.names.held(window).and_then(|path| {
                lines.iter().position(|l| match l {
                    Line::Dir(d, depth) => {
                        (*depth == 0 || path.last() == Some(&d.name)) && names::folder_path(d) == path
                    }
                    Line::File(f, _) => f.path == path,
                })
            });
            let part = this.file_lines.part(
                &scroll,
                lines.len(),
                30.,
                |i| lines[i].key(),
                held,
                window,
            );
            let drawn = lines[part.range.clone()]
                .iter()
                .map(|l| {
                    let row = this.tree_row(*l, editable, &listed.statuses, p, window, cx);
                    (l.key(), row)
                })
                .collect();
            this.file_lines.list(part, drawn, &scroll, cx.entity_id())
        };
        self.one.names.in_a_box = !grows;
        // The wheel over a list in its box moves the list, and the body only when the list stands
        // at its edge. It used to move both at once.
        let place = |s: &ScrollHandle| {
            // Past the edge the offset is put right only when the list is laid out again.
            let most = s.max_offset().y.max(px(0.));
            s.offset().y.clamp(-most, px(0.))
        };
        let (stood, wheel) = (place(&scroll), scroll.clone());
        // In a window the user made bigger it takes what the body has.
        let room = self.body_scroll.bounds().size.height.as_f32() - 60.;
        let box_h = if self.roomy { room.max(360.) } else { 360. };
        div()
            .relative()
            .flex_shrink_0()
            .when(!grows, move |d| {
                d.h(px(box_h)).on_scroll(move |_, _, cx| {
                    if place(&wheel) != stood {
                        cx.stop_propagation();
                    }
                })
            })
            .when(self.one.held_h > 0., |d| d.min_h(px(self.one.held_h)))
            .rounded(theme::r(8.))
            .border_1()
            .border_color(p.line)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(if let Some(words) = nothing {
                div().id("g-files").debug_selector(|| "g-found-none".into()).p(px(14.)).child(
                    div().text_size(theme::fs(13.)).text_color(p.text_3).child(words),
                )
            } else if grows {
                div().id("g-files").py(px(4.)).child(rows)
            } else {
                div()
                    .id("g-files")
                    .track_scroll(&scroll)
                    .key_scroll(&scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py(px(4.))
                    .child(rows)
            })
            .when(!grows, |d| d.children(scroll_thumb(&scroll, p.line_2)))
            .child(dialogs::round_corners(theme::r(8.), 1., Some(p.line), p.surface))
    }
}

/// The heading of a part of the dialog.
pub(super) fn heading(text: &'static str, p: &Palette) -> Div {
    div()
        .mt(px(14.))
        .mb(px(6.))
        .min_h(px(28.))
        .flex()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .text_size(theme::fs(13.))
                .line_height(theme::fs(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(text),
        )
}

/// A row of the tree, its text `left` px in.
fn tree_line(id: String, group: &SharedString, left: f32, p: &Palette) -> Stateful<Div> {
    let hover = p.raise;
    div()
        .id(SharedString::from(id))
        .group(group.clone())
        .flex()
        .items_center()
        .gap(px(8.))
        .pl(px(left))
        .pr(px(12.))
        .py(px(3.))
        .min_h(px(30.))
        .text_size(theme::fs(13.))
        .hover(move |s| s.bg(hover))
}

/// A name on one line, its middle giving way: a release tells itself by its start, an episode by
/// its end. After it what is done to the name.
fn name_and_buttons(icon: Option<Div>, name: &str, buttons: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .min_w_0()
        .children(icon.map(|i| i.mr(px(2.))))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .child(name.to_owned()),
        )
        .children(buttons)
}

/// A line whose name is being changed: its tick, still to be seen, and the box.
fn named(tick: Div, field: Div) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(tick)
        .child(field)
}

/// A few small words at the end of a line.
fn tag(text: &'static str) -> Div {
    div().flex_shrink_0().text_size(theme::fs(11.)).whitespace_nowrap().child(text)
}

/// `.ft-sz`.
fn size_cell(text: String, p: &Palette) -> Div {
    let least: Pixels = px(64.);
    div()
        .ml_auto()
        .min_w(least)
        .flex_shrink_0()
        .flex()
        .justify_end()
        .whitespace_nowrap()
        .text_size(theme::fs(12.))
        .font_weight(FontWeight::NORMAL)
        .font_features(theme::tnum())
        .text_color(p.text_3)
        .child(text)
}

/// «38 файлов, 21,4 ГБ», under the name of the torrent.
pub(super) fn size_words(preview: &Preview) -> String {
    if let Some(d) = &preview.direct {
        // A file from a link (issue #46): where it comes from says as much as its size.
        let size = match d.size_known {
            true => bytes(preview.total_bytes),
            false => L("size unknown", "размер неизвестен").to_owned(),
        };
        return format!("{size} · {}", d.host);
    }
    let n = preview.files.len() as u64;
    let files = count(n, ["file", "files"], ["файл", "файла", "файлов"]);
    let size = bytes(preview.total_bytes);
    let mut text = if n == 1 { size } else { format!("{files}{comma}{size}", comma = crate::i18n::comma()) };
    if preview.private {
        text.push_str(L(" · private tracker", " · закрытый трекер"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(paths: &[&str]) -> Node {
        build_whole(
            paths
                .iter()
                .enumerate()
                .map(|(i, p)| TreeFile {
                    index: i as u32,
                    path: p.split('/').map(str::to_owned).collect(),
                    length: 1,
                    have: None,
                })
                .collect(),
        )
    }

    /// A short tree is open whole; of a long one the first level that says something is.
    #[test]
    fn folders_start_open_while_the_tree_is_short() {
        assert_eq!(opens_to(&tree(&["Sample/a.mkv", "film.mkv"])), 2);
        let episode = |s, e| format!("Season {s}/e{e}.mkv");
        let series: Vec<String> = (1..4).flat_map(|s| (1..13).map(move |e| episode(s, e))).collect();
        let series: Vec<&str> = series.iter().map(String::as_str).collect();
        assert_eq!(opens_to(&tree(&series)), 1, "three seasons, closed");
        // Everything in one folder more: that one is open, the seasons in it are not.
        let deeper: Vec<String> = series.iter().map(|p| format!("Show/{p}")).collect();
        let deeper: Vec<&str> = deeper.iter().map(String::as_str).collect();
        assert_eq!(opens_to(&tree(&deeper)), 2);
        let flat: Vec<String> = (0..50).map(|i| format!("{i}.mp3")).collect();
        let flat: Vec<&str> = flat.iter().map(String::as_str).collect();
        assert_eq!(opens_to(&tree(&flat)), 1);
    }
}
