//! "Delete from disk…" of single files of a download (issue #34): the menu a right click opens on
//! a file or a folder of the Files tab, the line over Apply for files just unticked, the question
//! before the files go and what is said once they are gone.

use std::{cell::Cell, collections::HashSet, path::PathBuf, rc::Rc};

use gpui_kit::{
    AnyElement, AsyncApp, ClipboardItem, Context, Div, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, anchored, deferred, div,
    point, px,
};

use crate::{
    api::{DeletedFiles, FileDeletion, FileRow, Kind, StateName, Torrent},
    format::{bytes, count},
    i18n::{L, here, plural},
    model::{AppModel, ToastRun, ToastTone},
    present::{after_colon, engine_text},
    theme::Palette,
    views::session_ctl::{self, Confirm},
};

use super::{
    DetailsView, l2,
    ui::{self, Variant, button},
};

/// The menu of a line of the file list: where it opened and for what.
pub struct FileMenu {
    at: Point<Pixels>,
    /// The file's or the folder's path in the torrent (Rename).
    path: Option<Vec<String>>,
    /// Where it is on the disk (Copy path).
    disk: Option<PathBuf>,
    /// The file, or every file in the folder.
    files: Vec<u32>,
    /// It takes the focus when it is drawn, so Esc reaches it (`PeerMenu`).
    focus: FocusHandle,
    focused: Cell<bool>,
}

fn failed() -> &'static str {
    L("Couldn't delete the files", "Не удалось удалить файлы")
}

fn delete_label() -> &'static str {
    L("Delete from disk…", "Удалить с\u{a0}диска…")
}

fn files_n(n: usize) -> String {
    count(n as u64, ["file", "files"], ["файл", "файла", "файлов"])
}

/// Something of the file may be on the disk: it is downloaded, or was before it was unticked.
fn may_be_there(f: &FileRow) -> bool {
    !f.deleted && (f.included || f.have_bytes > 0)
}

/// The question before the files go: how many, what room comes back, whether they can be
/// restored, and what becomes of the others. `name`: of the only file; `seeding`: the torrent is
/// giving its files away now.
fn question(d: &FileDeletion, name: Option<&str>, seeding: bool, run: ToastRun) -> Confirm {
    let n = d.files.len();
    let title = match name.filter(|_| n == 1) {
        Some(name) => l2(
            format!("Delete “{name}” from the disk?"),
            format!("Удалить «{name}» с\u{a0}диска?"),
        ),
        None => l2(
            format!("Delete {} from the disk?", files_n(n)),
            format!("Удалить {} с\u{a0}диска?", files_n(n)),
        ),
    };
    let room = bytes(d.freed_bytes);
    let mut text = match (d.to_bin, d.on_disk) {
        (true, 1) => here(l2(
            format!("The file goes to the Recycle Bin. Emptying it frees {room}."),
            format!("Файл уйдёт в\u{a0}корзину. Когда вы её очистите, освободится {room}."),
        )),
        (true, _) => here(l2(
            format!("The files go to the Recycle Bin. Emptying it frees {room}."),
            format!("Файлы уйдут в\u{a0}корзину. Когда вы её очистите, освободится {room}."),
        )),
        (false, 1) => l2(
            format!("This frees {room}. The file can't be restored."),
            format!("Освободится {room}. Вернуть файл будет нельзя."),
        ),
        (false, _) => l2(
            format!("This frees {room}. The files can't be restored."),
            format!("Освободится {room}. Вернуть файлы будет нельзя."),
        ),
    };
    let mut say = |en: String, ru: String| {
        text.push(' ');
        text.push_str(&l2(en, ru));
    };
    let there = d.on_disk as usize;
    if there < n {
        say(
            format!("Of these, {} on the disk.", if there == 1 { "1 is".into() } else { format!("{there} are") }),
            format!("Из них на\u{a0}диске только {there}."),
        );
    }
    if d.kept_bytes > 0 {
        let kept = bytes(d.kept_bytes);
        say(
            format!("{kept} stays in a hidden folder: pieces shared with the files you keep."),
            format!("{kept} останется в\u{a0}скрытой папке: это куски, общие с\u{a0}остальными файлами."),
        );
    }
    if seeding {
        say(
            "The other files stay and keep seeding.".into(),
            "Остальные файлы останутся и\u{a0}продолжат раздаваться.".into(),
        );
    } else {
        say("The other files stay.".into(), "Остальные файлы останутся.".into());
    }
    say(
        "To download a deleted file again, tick it.".into(),
        "Чтобы снова скачать удалённый файл, отметьте его.".into(),
    );
    Confirm {
        title,
        text,
        ok: L("Delete", "Удалить").to_owned(),
        danger: !d.to_bin,
        run,
        other: None,
    }
}

/// What is said once it is over: how many files went and where (`bin`: to the Recycle Bin), and
/// those still on the disk with the reason.
fn said(done: &DeletedFiles, bin: bool) -> (String, ToastTone) {
    let gone = files_n(done.deleted as usize);
    let went = if bin {
        here(l2(
            format!("Moved to the Recycle Bin: {gone}"),
            format!("Убрано в\u{a0}корзину: {gone}"),
        ))
    } else {
        l2(
            format!("Deleted from the disk: {gone}"),
            format!("Удалено с\u{a0}диска: {gone}"),
        )
    };
    let Some(first) = done.kept.first() else {
        return (went, ToastTone::Ok);
    };
    let why = engine_text(first);
    let why = why.trim_end_matches('.');
    let what = failed();
    let mut text = match done.kept.len() {
        1 => format!("{}: {}.", L("Couldn't delete", "Не удалось удалить"), after_colon(why)),
        n => l2(
            format!("{what}: {n} stay on the disk. The first: {why}."),
            format!("{what}: на\u{a0}диске остались {n}. Первый: {why}."),
        ),
    };
    if done.deleted > 0 {
        text = format!("{went}. {text}");
    }
    (text, ToastTone::Error)
}

impl DetailsView {
    /// Opens the menu of a file's line at the pointer.
    pub(super) fn file_menu_listener(
        &self,
        file: u32,
        path: Vec<String>,
        disk: PathBuf,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            this.open_file_menu(e.position, Some(path.clone()), Some(disk.clone()), vec![file], cx)
        })
    }

    /// Opens the menu of a folder's line at the pointer; `id`: the folder's in the tree.
    pub(super) fn folder_menu_listener(
        &self,
        id: String,
        path: Option<Vec<String>>,
        folder: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui_kit::App) + 'static {
        let disk = path.as_ref().map(|p| super::copy_path::disk_path(folder, p));
        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            let files = this.files_in(&id);
            this.open_file_menu(e.position, path.clone(), disk.clone(), files, cx)
        })
    }

    fn open_file_menu(
        &mut self,
        at: Point<Pixels>,
        path: Option<Vec<String>>,
        disk: Option<PathBuf>,
        files: Vec<u32>,
        cx: &mut Context<Self>,
    ) {
        self.extra.file_menu = Some(FileMenu {
            at,
            path,
            disk,
            files,
            focus: cx.focus_handle(),
            focused: Cell::new(false),
        });
        cx.notify();
    }

    /// Closes the menu (Esc); false when none was open.
    pub(super) fn close_file_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.extra.file_menu.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    fn esc_file_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_file_menu(cx);
        window.focus(&self.focus, cx);
    }

    /// Those of `files` (None: of all that are not ticked) a deletion can be asked for.
    fn deletable(&self, files: Option<&[u32]>) -> Vec<u32> {
        let asked: Option<HashSet<u32>> = files.map(|f| f.iter().copied().collect());
        let ticked = |i: u32| self.sel.as_ref().is_some_and(|s| s.contains(&i));
        (self.files.iter().flatten())
            .filter(|f| match &asked {
                Some(asked) => asked.contains(&f.index) && may_be_there(f),
                None => !ticked(f.index) && !f.deleted && f.have_bytes > 0,
            })
            .map(|f| f.index)
            .collect()
    }

    /// The open menu over everything, with a clear layer that closes it on a click.
    pub(super) fn file_menu_layer(
        &self,
        t: &Torrent,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.extra.file_menu.as_ref()?;
        let vp = window.viewport_size();
        let item = |id: &'static str, label: &str| {
            ui::popup_item(id, label, false, true, p).debug_selector(move || id.into())
        };
        let mut card = ui::popup_card("file-menu", 200., true, p);
        if t.kind == Kind::Intake
            && let Some(path) = menu.path.clone()
        {
            card = card.child(item("file-menu-rename", L("Rename", "Переименовать")).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.close_file_menu(cx);
                    this.start_rename(path.clone(), window, cx);
                }),
            ));
        }
        if let Some(disk) = menu.disk.clone() {
            card = card.child(item("file-menu-copy", L("Copy path", "Скопировать путь")).on_click(
                cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(disk.display().to_string()));
                    this.close_file_menu(cx);
                    this.model.update(cx, |m, cx| {
                        m.toast(L("Path copied", "Путь скопирован"), ToastTone::Ok, None, None, cx)
                    });
                }),
            ));
        }
        if t.kind == Kind::Intake {
            let these = self.deletable(Some(&menu.files));
            let unticked = self.deletable(None);
            let all = (unticked.len() > 1 && unticked != these).then(|| {
                let n = unticked.len();
                let label = l2(
                    format!("Delete all unticked from disk ({n})…"),
                    format!("Удалить с\u{a0}диска все неотмеченные ({n})…"),
                );
                (label, unticked)
            });
            if !these.is_empty() || all.is_some() {
                card = card.child(div().my(px(4.)).mx(px(8.)).h(px(1.)).bg(p.line));
            }
            if !these.is_empty() {
                card = card.child(item("file-menu-delete", delete_label()).text_color(p.red).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.close_file_menu(cx);
                        this.ask_delete_files(these.clone(), cx);
                    }),
                ));
            }
            if let Some((label, files)) = all {
                card = card.child(item("file-menu-unticked", &label).text_color(p.red).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.close_file_menu(cx);
                        this.ask_delete_files(files.clone(), cx);
                    }),
                ));
            }
        }
        if !menu.focused.replace(true) {
            let f = menu.focus.clone();
            cx.defer_in(window, move |_, window, cx| window.focus(&f, cx));
        }
        let card = card
            .track_focus(&menu.focus)
            .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                this.esc_file_menu(window, cx)
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.esc_file_menu(window, cx);
                }
            }));
        let close = |button| {
            (button, cx.listener(|this: &mut Self, _: &MouseDownEvent, _, cx| {
                this.close_file_menu(cx);
            }))
        };
        let (left, right) = (close(MouseButton::Left), close(MouseButton::Right));
        let smoke = div()
            .id("file-menu-smoke")
            .occlude()
            .w(vp.width)
            .h(vp.height)
            .on_mouse_down(left.0, left.1)
            .on_mouse_down(right.0, right.1);
        Some(
            div()
                .child(
                    deferred(anchored().position(point(px(0.), px(0.))).child(smoke))
                        .with_priority(2),
                )
                .child(
                    deferred(
                        anchored()
                            .position(menu.at)
                            .snap_to_window_with_margin(px(4.))
                            .child(card),
                    )
                    .with_priority(3),
                )
                .into_any_element(),
        )
    }

    /// Beside Apply: files unticked now, with data on the disk, stay there unless they are deleted
    /// too. None when nothing of them is there, or nothing would be left in the torrent.
    pub(super) fn unticked_part(&self, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let sel = self.sel.as_ref().filter(|s| !s.is_empty())?;
        let gone: Vec<&FileRow> = (self.files.iter().flatten())
            .filter(|f| f.included && f.have_bytes > 0 && !sel.contains(&f.index))
            .collect();
        if gone.is_empty() {
            return None;
        }
        let size = bytes(gone.iter().map(|f| f.have_bytes).sum());
        let files: Vec<u32> = gone.iter().map(|f| f.index).collect();
        let n = files.len() as u64;
        let what = count(
            n,
            ["unticked file", "unticked files"],
            ["неотмеченный файл", "неотмеченных файла", "неотмеченных файлов"],
        );
        let stay = plural(n, ["stays", "stay"], ["останется", "останутся", "останутся"]);
        let words = l2(
            format!("{what} ({size}) {stay} on the disk"),
            format!("{what} ({size}) {stay} на\u{a0}диске"),
        );
        let delete =
            button("dt-delete-files", Variant::Ghost, true, None, delete_label(), false, p)
                .debug_selector(|| "dt-delete-files".into())
                .on_click(
                    cx.listener(move |this, _, _, cx| this.ask_delete_files(files.clone(), cx)),
                );
        Some(self.apply_part(words, div().child(delete), p))
    }

    /// Looks at the files on the disk, then asks; yes deletes them.
    fn ask_delete_files(&mut self, files: Vec<u32>, cx: &mut Context<Self>) {
        let Some(hash) = self.hash.clone() else {
            return;
        };
        let name = match files[..] {
            [one] => (self.files.iter().flatten())
                .find(|f| f.index == one)
                .and_then(|f| f.path.last().cloned()),
            _ => None,
        };
        let h = hash.clone();
        let look = self.call(failed(), move |b| b.file_deletion(&h, files), cx);
        let own_window = self.always_docked;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Some(d) = look.await else { return };
            let _ = this.update(cx, |this, cx| {
                let view = cx.entity().downgrade();
                // The question is the main window's: it comes up from under this one.
                if own_window {
                    cx.defer(crate::views::mini::show_main);
                }
                this.model.update(cx, |m, cx| {
                    let seeding =
                        m.torrent(&hash).is_some_and(|t| t.state == StateName::Seeding);
                    let (files, bin) = (d.files.clone(), d.to_bin);
                    let run: ToastRun = Rc::new(move |m, cx| {
                        delete(m, hash.clone(), &files, bin, view.clone(), cx)
                    });
                    session_ctl::ask(m, question(&d, name.as_deref(), seeding, run), cx);
                });
            });
        })
        .detach();
    }

    /// The files as the engine has them after a deletion of `asked`. What went is not ticked;
    /// other ticks that are not applied yet wait on.
    fn files_deleted(&mut self, asked: &[usize], rows: Vec<FileRow>, cx: &mut Context<Self>) {
        if let Some(sel) = self.sel.as_mut().filter(|_| self.dirty) {
            for r in &rows {
                if !r.included && asked.contains(&(r.index as usize)) {
                    sel.remove(&r.index);
                }
            }
            self.dirty = sel.len() != rows.iter().filter(|r| r.included).count()
                || rows.iter().any(|r| r.included && !sel.contains(&r.index));
            self.files_changed(true);
        }
        self.got_files(rows, cx);
        cx.notify();
    }
}

fn delete(
    m: &mut AppModel,
    hash: String,
    files: &[usize],
    bin: bool,
    view: WeakEntity<DetailsView>,
    cx: &mut Context<AppModel>,
) {
    let b = m.backend();
    let asked = files.to_vec();
    let call = b.delete_files(&hash, asked.iter().map(|&i| i as u32).collect());
    let task = m.act(failed(), call, cx);
    cx.spawn(async move |model: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        if let Some(done) = task.await {
            let _ = model.update(cx, |m, cx| {
                let (text, tone) = said(&done, bin);
                m.toast(text, tone, None, None, cx)
            });
        }
        let Ok(rows) = b.files(&hash).await else { return };
        let _ = view.update(cx, |this, cx| {
            if this.hash.as_deref() == Some(hash.as_str()) {
                this.files_deleted(&asked, rows, cx);
            }
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn asked(d: FileDeletion, name: Option<&str>, seeding: bool) -> (String, String, bool) {
        let c = question(&d, name, seeding, Rc::new(|_, _| {}));
        (c.title, c.text.replace('\u{a0}', " "), c.danger)
    }

    #[test]
    fn the_question_says_what_goes_and_what_stays() {
        let _lock = TEST_LOCK.lock();
        let one = FileDeletion {
            files: vec![2],
            bytes: 3 << 30,
            on_disk: 1,
            freed_bytes: 3 << 30,
            ..Default::default()
        };
        let many = FileDeletion {
            files: vec![0, 1, 2, 5, 6],
            bytes: 9 << 30,
            on_disk: 2,
            freed_bytes: 1 << 30,
            kept_bytes: 2 << 20,
            to_bin: true,
        };
        set_lang(Lang::En);
        let (title, text, danger) = asked(one.clone(), Some("extras.mkv"), true);
        assert_eq!(title, "Delete “extras.mkv” from the disk?");
        assert_eq!(
            text,
            "This frees 3.0 GB. The file can't be restored. The other files stay and keep seeding. \
             To download a deleted file again, tick it."
        );
        assert!(danger, "for good");
        let (title, text, danger) = asked(many.clone(), None, false);
        assert_eq!(title, "Delete 5 files from the disk?");
        assert_eq!(
            text,
            here(
                "The files go to the Recycle Bin. Emptying it frees 1.0 GB. Of these, 2 are on the \
                 disk. 2.0 MB stays in a hidden folder: pieces shared with the files you keep. \
                 The other files stay. To download a deleted file again, tick it."
                    .into()
            )
        );
        assert!(!danger, "it can be taken back");
        set_lang(Lang::Ru);
        let (title, text, _) = asked(many, None, true);
        assert_eq!(title.replace('\u{a0}', " "), "Удалить 5 файлов с диска?");
        assert_eq!(
            text,
            "Файлы уйдут в корзину. Когда вы её очистите, освободится 1,0 ГБ. Из них на диске \
             только 2. 2,0 МБ останется в скрытой папке: это куски, общие с остальными файлами. \
             Остальные файлы останутся и продолжат раздаваться. Чтобы снова скачать удалённый \
             файл, отметьте его."
        );
        let (_, text, _) = asked(one, Some("extras.mkv"), false);
        assert!(text.starts_with("Освободится 3,0 ГБ. Вернуть файл будет нельзя."), "{text}");
        set_lang(Lang::En);
    }

    #[test]
    fn what_stayed_is_told_with_its_reason() {
        let _lock = TEST_LOCK.lock();
        set_lang(Lang::En);
        let done = |deleted, kept: &[&str]| DeletedFiles {
            deleted,
            kept: kept.iter().map(|s| s.to_string()).collect(),
        };
        let (text, tone) = said(&done(3, &[]), false);
        assert_eq!(text, "Deleted from the disk: 3 files");
        assert!(tone == ToastTone::Ok);
        assert_eq!(said(&done(1, &[]), true).0, here("Moved to the Recycle Bin: 1 file".into()));
        let (text, tone) = said(&done(1, &["D:\\a.mkv: it is in use"]), false);
        assert_eq!(
            text,
            "Deleted from the disk: 1 file. Couldn't delete: D:\\a.mkv: it is in use."
        );
        assert!(tone == ToastTone::Error);
        let (text, _) = said(&done(0, &["D:\\a.mkv", "D:\\b.mkv"]), false);
        assert_eq!(text, "Couldn't delete the files: 2 stay on the disk. The first: D:\\a.mkv.");
        set_lang(Lang::Ru);
        let (text, _) = said(&done(2, &[]), true);
        assert_eq!(text.replace('\u{a0}', " "), "Убрано в корзину: 2 файла");
        set_lang(Lang::En);
    }
}
