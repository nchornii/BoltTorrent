//! The Files tab (`Files` of Details.tsx with FileTree.tsx): the tree with ticks and folder
//! totals, progress per file, the priority of each file (Intake), Play in the owner's player,
//! and Apply / Discard for a changed selection.
//!
//! The window has no player of its own: Play opens the file in the owner's player through the
//! local stream server, like "Open playlist in player" does for the whole torrent.
//!
//! In `files/`: `tree` (folders, ticks, search), `bar` (what stands over the list), `lines` (a file, a
//! folder), `cells` (progress and size).

mod tree;
mod bar;
mod lines;
mod cells;
#[cfg(test)]
mod tests;

use crate::theme::{KeyStop as _, Words as _};
use crate::views::list::actions::RenameTorrent;
use std::{
    collections::{BTreeSet, HashMap},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{FileCheck, FileRow, FileVerdict, Kind, Priority, Torrent},
    format::{bytes, count, percent},
    i18n::{L, Lf, Lang, lang, longer},
    layout::{FileKey, FileOrder},
    theme::{Palette, glyph},
};

use super::{
    DetailsView, OnPick, Popup,
    check_files::picked_line,
    file_sort::{self, Facts},
    ui::{self, Variant, button, check_box, icon, icon_button},
};

pub(in crate::views::details) use tree::FileTree;
use tree::{Line, Ticked, TreeCtx};
use lines::{file_share, scale};
use cells::{
    Progress, check_cell, check_words, checking_tag, classic_cell, deleted_words, file_progress,
    found_hint, high_mark, overhang, progress_cell, progress_of, reading_cell, size_cell,
    unknown_yet,
};

/// How long a new order by how far the files are (or what is left, their priority, their
/// sizes ticked) waits after the last: lines that jump while they are read are lost.
const RESORT: Duration = Duration::from_secs(5);
/// The height of Classic's header over the file list.
const HEAD_H: f32 = 26.;

/// From this many files on there is a box to find one.
const FILTER_FROM: usize = 20;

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
            Lang::Ru => 86.,
            _ => 70. * longer(&[("Normal", "Обычный"), ("High", "Высокий")]),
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

impl DetailsView {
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

        // A filter shows the matches as a flat list of paths, so none hides in a closed folder.
        let found = file_tree
            .found
            .as_ref()
            .map(|f| f.1.clone())
            .unwrap_or_default();
        let tools = self.files_bar(
            t,
            rows.len(),
            &found,
            &q,
            (compact, order, any_media),
            q_box.as_ref(),
            window,
            p,
            cx,
        );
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
            chosen_check: t.file_check.is_some(),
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
            .col()
            .child(tools)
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

    /// The files as their lines stand in the list now, folders closed or a filter on.
    pub(super) fn files_in_sight(&self, cx: &gpui_kit::App) -> Vec<u32> {
        let Some(tree) = &self.file_tree else { return Vec::new() };
        let q = self.inputs.as_ref().map(|i| i.files_q.read(cx).value().trim().is_empty());
        if q == Some(false) {
            return tree.found.as_ref().map(|f| f.1.to_vec()).unwrap_or_default();
        }
        let mut lines = Vec::new();
        self.unfold(&tree.top, 0, &mut lines);
        lines
            .iter()
            .filter_map(|l| match l {
                Line::File(f, _) => Some(f.index),
                _ => None,
            })
            .collect()
    }
}
