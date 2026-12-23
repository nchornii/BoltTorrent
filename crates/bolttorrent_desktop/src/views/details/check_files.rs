//! Chosen files of the Files tab and their check (issue #42). Ctrl and Shift with a click pick
//! several lines, as in the list of torrents; the menu of a line then speaks of all of them, and so
//! does the palette. What is found stands at the end of each file's line.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Stateful, StatefulInteractiveElement as _, Styled as _, div, px,
};

use crate::{
    api::{FileRow, FileVerdict, Kind, Torrent},
    i18n::L,
    theme::{self, Palette},
    views::check_files::{self, Longer, Named},
};

use super::{DetailsView, ui};

/// How often the file list is read while chosen files are checked.
const LOOK_EVERY: Duration = Duration::from_millis(900);

/// What a line of the menu does.
type MenuRun = Box<dyn Fn(&mut DetailsView, &mut Context<DetailsView>)>;

/// The lines picked for a command on several files.
#[derive(Default)]
pub(super) struct Picked {
    /// In the order they were picked.
    files: Vec<u32>,
    /// The fixed end of a Shift range.
    from: Option<u32>,
    looked: Option<Instant>,
}

impl Picked {
    pub(super) fn has(&self, file: u32) -> bool {
        self.files.contains(&file)
    }

    /// Ctrl adds a line or takes it away, Shift takes everything from the last one on; `lines`
    /// are the files as they stand in the list now. False: a plain click, not for this.
    fn click(&mut self, file: u32, ctrl: bool, shift: bool, lines: &[u32]) -> bool {
        if shift {
            let at = |f: u32| lines.iter().position(|x| *x == f);
            let from = self.from.and_then(at).or_else(|| at(file));
            if let (Some(a), Some(b)) = (from, at(file)) {
                self.files = lines[a.min(b)..=a.max(b)].to_vec();
                self.from.get_or_insert(file);
            }
        } else if ctrl {
            match self.files.iter().position(|f| *f == file) {
                Some(at) => {
                    self.files.remove(at);
                }
                None => self.files.push(file),
            }
            self.from = Some(file);
        } else {
            return false;
        }
        true
    }
}

/// The ground and the mark of a picked line.
pub(super) fn picked_line(row: Stateful<Div>, on: bool, p: &Palette) -> Stateful<Div> {
    if !on {
        return row;
    }
    row.relative()
        .bg(theme::picked_bg(p))
        .child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(p.k))
}

impl DetailsView {
    /// A click on a file's line: true when it picked the line (Ctrl or Shift was held). A plain one
    /// lets go of the picked.
    pub(super) fn file_clicked(
        &mut self,
        file: u32,
        ctrl: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let lines = if shift { self.files_in_sight(cx) } else { Vec::new() };
        let picked = self.extra.picked.click(file, ctrl, shift, &lines);
        if picked || self.drop_picked_files(cx) {
            self.tell_picked(cx);
            cx.notify();
        }
        picked
    }

    /// Lets go of the picked lines (Esc, a plain click); false when there were none.
    pub(super) fn drop_picked_files(&mut self, cx: &mut Context<Self>) -> bool {
        let had = !self.extra.picked.files.is_empty();
        if had {
            self.extra.picked.files.clear();
            self.extra.picked.from = None;
            self.tell_picked(cx);
            cx.notify();
        }
        had
    }

    /// The palette offers the check of the picked files too.
    fn tell_picked(&self, cx: &mut Context<Self>) {
        let of = self.hash.clone().zip(self.names_of(&self.extra.picked.files));
        self.model.update(cx, |m, _| m.files_picked = of);
    }

    /// The files with their names; None when there are none.
    fn names_of(&self, files: &[u32]) -> Option<Vec<Named>> {
        // A folder may hold ten thousand.
        let of: HashSet<u32> = files.iter().copied().collect();
        let named: Vec<Named> = (self.files.iter().flatten())
            .filter(|r| of.contains(&r.index) && !r.deleted)
            .map(|r| (r.index, r.path.last().cloned().unwrap_or_default()))
            .collect();
        (!named.is_empty()).then_some(named)
    }

    /// What a menu opened on `file` is for: all the picked when it is one of several.
    pub(super) fn menu_files(&self, file: u32) -> Vec<u32> {
        let picked = &self.extra.picked;
        if picked.files.len() > 1 && picked.has(file) { picked.files.clone() } else { vec![file] }
    }

    /// The menu's lines for the check: of the file, of the picked, of the folder; to stop one that
    /// is on; to cut what is after the end of a file that was found whole.
    pub(super) fn check_items(
        &self,
        t: &Torrent,
        files: &[u32],
        folder: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let of: HashSet<u32> = files.iter().copied().collect();
        let rows: Vec<&FileRow> =
            self.files.iter().flatten().filter(|r| of.contains(&r.index)).collect();
        let mut items = Vec::new();
        let mut item = |id: &'static str, label: &str, run: MenuRun| {
            items.push(
                ui::popup_item(id, label, false, true, p)
                    .debug_selector(move || id.into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_file_menu(cx);
                        run(this, cx);
                    }))
                    .into_any_element(),
            );
        };
        let named = self.names_of(files).unwrap_or_default();
        let waits = t.file_check.is_some() && rows.iter().any(|r| r.check.is_some());
        if waits {
            let h = t.info_hash.clone();
            item(
                "file-menu-stop",
                check_files::stop_label(),
                Box::new(move |this, cx| {
                    let h = h.clone();
                    let what = L("Couldn't stop the check", "Не удалось остановить проверку");
                    this.fire(what, move |b| b.stop_file_check(&h), cx);
                }),
            );
        } else if check_files::can_check(t) && !named.is_empty() {
            let (h, n) = (t.info_hash.clone(), named.len());
            item(
                "file-menu-check",
                &check_files::label(n, folder),
                Box::new(move |this, cx| {
                    let (h, named) = (h.clone(), named.clone());
                    this.model.update(cx, |m, cx| check_files::start(m, h, named, cx));
                    this.reload_files(cx);
                }),
            );
        }
        let longer: Vec<Longer> = rows
            .iter()
            .filter_map(|r| match r.found.as_ref()?.verdict() {
                FileVerdict::Longer { extra } => {
                    Some((r.index, r.path.last().cloned().unwrap_or_default(), extra))
                }
                _ => None,
            })
            .collect();
        if t.kind == Kind::Intake && !longer.is_empty() && !waits {
            let h = t.info_hash.clone();
            let own_window = self.always_docked;
            item(
                "file-menu-cut",
                &check_files::cut_label(longer.iter().map(|(_, _, extra)| extra).sum()),
                Box::new(move |this, cx| {
                    // The question is the main window's: it comes up from under this one.
                    if own_window {
                        cx.defer(crate::views::mini::show_main);
                    }
                    let (h, longer) = (h.clone(), longer.clone());
                    this.model.update(cx, |m, cx| check_files::ask_cut(m, h, longer, cx));
                }),
            );
        }
        items
    }

    /// While chosen files are checked, their lines follow it each second, and once more when it is
    /// over.
    pub(super) fn follow_file_check(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.forget_picked) {
            self.tell_picked(cx);
        }
        let on = self.tab == super::DetailsTab::Files
            && self.on_screen(cx)
            && self
                .hash
                .as_deref()
                .and_then(|h| self.model.read(cx).torrent(h))
                .is_some_and(|t| t.file_check.is_some());
        let picked = &mut self.extra.picked;
        let due = match picked.looked {
            Some(at) => at.elapsed() >= LOOK_EVERY || !on,
            None => on,
        };
        if due {
            picked.looked = on.then(Instant::now);
            self.reload_files(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_and_shift_pick_lines_as_in_the_list() {
        let lines = [4, 0, 2, 7, 1];
        let mut p = Picked::default();
        assert!(!p.click(0, false, false, &lines), "a plain click ticks");
        assert!(p.click(0, true, false, &lines) && p.click(7, true, false, &lines));
        assert_eq!(p.files, [0, 7]);
        p.click(0, true, false, &lines);
        assert_eq!(p.files, [7]);
        // From the last one touched, in the order the lines stand in, either way.
        p.click(1, false, true, &lines);
        assert_eq!(p.files, [0, 2, 7, 1]);
        p.click(4, false, true, &lines);
        assert_eq!(p.files, [4, 0]);
        // One that a filter has hidden since: the range is the line itself.
        p.click(2, false, true, &[2, 7]);
        assert_eq!(p.files, [2]);
    }
}
