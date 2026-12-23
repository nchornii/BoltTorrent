//! Downloads → «Пока качается» (↓ Intake; qBittorrent: Options → Downloads): the folder for
//! incomplete downloads with moving finished files out of it one by one, the ending of
//! unfinished files and preallocation. Air never downloads, so none of these touch its files.

use std::rc::Rc;

use gpui_kit::{Context, Focusable, Window};

use super::{Key, SettingsView, defaults, help::Term, ui};
use crate::{
    api::EngineSettings,
    i18n::{L, Lf},
    theme::Palette,
};

/// What the options are now, to save one changed with the others kept.
#[derive(Clone, PartialEq)]
pub(super) struct Disk {
    pub(super) preallocate: bool,
    folder: Option<String>,
    pub(super) ext: bool,
    /// Each finished file leaves the folder for unfinished downloads at once.
    pub(super) one_by_one: bool,
}

impl Disk {
    fn of(s: &EngineSettings) -> Self {
        Disk {
            preallocate: s.preallocate,
            folder: s.incomplete_folder.clone(),
            ext: s.incomplete_ext,
            one_by_one: s.move_completed_files,
        }
    }
}

impl SettingsView {
    /// The disk options as they are now, with some changed («Отменить» puts the ones that
    /// changed back).
    pub(super) fn save_disk(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Disk)) {
        let Some(s) = self.engine(cx) else { return };
        let old = Disk::of(&s);
        let mut new = old.clone();
        edit(&mut new);
        if new != old {
            self.send_disk(old, new, cx);
        }
    }

    pub(super) fn send_disk(&mut self, old: Disk, new: Disk, cx: &mut Context<Self>) {
        let (n, shown) = (new.clone(), new.clone());
        self.change_engine(
            L(
                "Couldn't change the download options",
                "Не удалось сменить настройки загрузки",
            ),
            cx,
            move |s| {
                s.preallocate = shown.preallocate;
                s.incomplete_folder = shown.folder.clone();
                s.incomplete_ext = shown.ext;
                s.move_completed_files = shown.one_by_one;
            },
            move |b| b.set_disk_options(n.preallocate, n.folder, n.ext, n.one_by_one),
            move |this, cx| {
                this.save_disk(cx, move |d| {
                    if new.preallocate != old.preallocate {
                        d.preallocate = old.preallocate;
                    }
                    if new.folder != old.folder {
                        d.folder = old.folder;
                    }
                    if new.ext != old.ext {
                        d.ext = old.ext;
                    }
                    if new.one_by_one != old.one_by_one {
                        d.one_by_one = old.one_by_one;
                    }
                })
            },
        );
    }

    /// The rows of «Пока качается».
    pub(super) fn disk_rows(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let d = defaults::engine();
        let folder = self.folder_row(
            "set-incomplete",
            L("Folder for unfinished downloads", "Папка для недокачанного"),
            s.incomplete_folder.clone(),
            L(
                "Files stay here while they download; a finished one moves to its folder.",
                "Пока файл качается, он лежит здесь; готовый переезжает в\u{a0}папку загрузок",
            ),
            Some(L(
                "Off: a download is written straight into its folder.",
                "Выключено: загрузка пишется сразу в\u{a0}свою папку",
            )),
            Rc::new(|this, f, cx| this.save_disk(cx, move |d| d.folder = f)),
            p,
            cx,
        );
        let one_default = d.move_completed_files;
        let one_by_one = ui::switch_row(
            "set-move-completed-files",
            s.move_completed_files,
            L(
                "Move finished files to their folder one by one",
                "Переносить готовые файлы в\u{a0}папку загрузки по\u{a0}одному",
            ),
            p,
            window,
            cx,
        )
        .hint(L(
            "Each file moves from the folder for unfinished downloads as soon as it's complete and checked; the rest keeps downloading there.",
            "Каждый файл переезжает из папки для недокачанного, как только он скачан и проверен, а остальное докачивается там",
        ))
        .flips(s.move_completed_files, one_default, cx, |this, cx, to| this.save_disk(cx, |d| to(&mut d.one_by_one)));
        let parts = self.folder_row(
            "set-parts-folder",
            L("Folder for parts of unchosen files", "Папка для частей невыбранных файлов"),
            s.parts_folder.clone(),
            L(
                "Where a file you chose meets one you didn't, both are downloaded a little. The part you don't need stays here, and the torrent's folder has only your files.",
                "На стыке выбранного и\u{a0}невыбранного файла качается немного от обоих. Лишнее лежит здесь, а\u{a0}в папке раздачи только ваши файлы",
            ),
            Some(L(
                "Off: such files appear in the torrent's folder, nearly empty.",
                "Выключено: такие файлы появляются в\u{a0}папке раздачи, почти пустые",
            )),
            Rc::new(|this, f, cx| this.save_parts(f, cx)),
            p,
            cx,
        );
        let ext_default = d.incomplete_ext;
        let ext = ui::switch_row(
            "set-incomplete-ext",
            s.incomplete_ext,
            L("An ending on unfinished files", "Окончание у\u{a0}недокачанных файлов"),
            p,
            window,
            cx,
        )
        .hint(Lf!(
            "Until it's complete a file is named “name{incomplete_suffix}”, so nothing opens it by mistake.",
            "Пока файл не докачан, он называется «имя{incomplete_suffix}», и его не откроют по ошибке",
            incomplete_suffix = s.incomplete_suffix,
        ))
        .help(Term::QbExt)
        .flips(s.incomplete_ext, ext_default, cx, |this, cx, to| this.save_disk(cx, |d| to(&mut d.ext)));
        let suffix = self.suffix_row(s, p, window, cx);
        let pre_default = d.preallocate;
        let prealloc = ui::switch_row(
            "set-preallocate",
            s.preallocate,
            L("Reserve disk space for whole files", "Сразу занимать место под файлы целиком"),
            p,
            window,
            cx,
        )
        .hint(L(
            "Each file you download takes its full size on the disk at once, so the disk can't run out halfway. Skipped files take nothing.",
            "Каждый файл сразу занимает на диске весь свой размер, и место не кончится на середине. Пропущенные файлы места не занимают",
        ))
        .help(Term::Prealloc)
        .flips(s.preallocate, pre_default, cx, |this, cx, to| this.save_disk(cx, |d| to(&mut d.preallocate)));
        vec![folder, one_by_one, ext, suffix, parts, prealloc]
    }

    /// The folder for parts of files that are not chosen (issue #55): turned on, off, or where it
    /// is now.
    pub(super) fn save_parts(&mut self, folder: Option<String>, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        let old = s.parts_folder.clone();
        if old == folder {
            return;
        }
        let (shown, sent) = (folder.clone(), folder);
        self.change_engine(
            L(
                "Couldn't change the folder for parts of files",
                "Не удалось сменить папку для частей файлов",
            ),
            cx,
            move |s| s.parts_folder.clone_from(&shown),
            move |b| b.set_parts_folder(sent),
            move |this, cx| this.save_parts(old, cx),
        );
    }

    /// The ending itself (issue #37), under the switch: a box saved when left or on Enter. The
    /// unfinished files there are now take it too (`bolttorrent_core`'s `engine/endings.rs`).
    fn suffix_row(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let title = L("Ending to add", "Какое окончание добавлять");
        let state = self.field(
            Key::IncompleteSuffix,
            Some(s.incomplete_suffix.clone()),
            bolttorrent_core::disk::INCOMPLETE_EXT,
            window,
            cx,
        );
        self.titles.insert(Key::IncompleteSuffix, title.into());
        let focus = state.read(cx).focus_handle(cx);
        let error = self
            .fields
            .get(&Key::IncompleteSuffix)
            .and_then(|f| f.error.clone());
        let default = defaults::engine().incomplete_suffix.clone();
        let back = default.clone();
        ui::Row::new("set-incomplete-suffix", title)
            .hint(L(
                "For example .part or .!bt. Files you are downloading now are renamed too. If a file with the new name is already there, the download keeps its old ending.",
                "Например, .part или .!bt. Файлы, которые качаются сейчас, тоже переименуются. Если файл с\u{a0}новым именем там уже есть, у\u{a0}загрузки останется прежнее окончание",
            ))
            .keywords("incomplete suffix extension part !qb !bt окончание расширение недокачанные")
            .error(error.clone())
            .focus_on_label(focus.clone())
            .sub(s.incomplete_ext)
            .control(ui::text_box_inert(
                &state,
                focus.clone(),
                focus.is_focused(window),
                error.is_some(),
                Some(120.),
                !s.incomplete_ext,
                p,
            ))
            .changed(
                s.incomplete_suffix != default,
                cx.listener(move |this, _, _, cx| this.save_suffix(back.clone(), cx)),
            )
    }

    /// The box was left or Enter pressed: the ending is checked as the engine checks it, and
    /// saved when it changed.
    pub(super) fn commit_suffix(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        let typed = self.text_of(Key::IncompleteSuffix, cx);
        let typed = typed.trim();
        if let Err(e) = bolttorrent_core::disk::validate_incomplete_suffix(typed) {
            let why = crate::present::engine_text(&format!("{e:#}"));
            self.set_error(Key::IncompleteSuffix, Some(why), cx);
            return;
        }
        self.set_error(Key::IncompleteSuffix, None, cx);
        if typed != s.incomplete_suffix {
            self.save_suffix(typed.to_owned(), cx);
        }
    }

    pub(super) fn save_suffix(&mut self, suffix: String, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        let old = s.incomplete_suffix.clone();
        let (shown, sent) = (suffix.clone(), suffix);
        self.change_engine(
            L(
                "Couldn't change the ending of unfinished files",
                "Не удалось сменить окончание недокачанных файлов",
            ),
            cx,
            move |s| s.incomplete_suffix.clone_from(&shown),
            move |b| b.set_incomplete_suffix(sent),
            move |this, cx| this.save_suffix(old, cx),
        );
    }
}
