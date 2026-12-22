//! «Файл настроек» (issue #37): what goes into a copy of the settings, and, for a file brought in,
//! what it would change, what is missing here and what to take of it. The service does the work
//! (`bolttorrent_services::backup`): nothing changes before «Импортировать», and the settings as
//! they were are kept in a file first.

mod names;
mod words;

use std::{path::PathBuf, rc::Rc};

use gpui_kit::{
    AnyElement, AsyncApp, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use self::words::{part_name, say};
use crate::{
    api::{BackupDone, BackupLook, BackupPart, BackupParts, BackupTake},
    i18n::L,
    model::{AppModel, SettingsFile, ToastAction, ToastTone},
    present::engine_text,
    theme::{self, Palette, glyph},
    views::dialogs::{
        Btn, DialogFocus, Frame, Shown, Size, btn, check, dialog, folder_box, hint, icon_button,
        glyph_el, leaf, note, tip, wait,
    },
};

/// Changed settings listed before «Показать все».
const CHANGES_SHOWN: usize = 8;

fn export_label() -> &'static str {
    L("Export settings", "Экспорт настроек")
}

fn import_label() -> &'static str {
    L("Import settings", "Импорт настроек")
}

/// Opens the export.
pub fn open_export(model: &Entity<AppModel>, cx: &mut gpui_kit::App) {
    model.update(cx, |m, cx| m.open_settings_file(Some(SettingsFile::Export), cx));
}

/// Asks for a file, then shows what it would change.
pub fn pick_import<V: 'static>(model: Entity<AppModel>, cx: &mut Context<V>) {
    let files = PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    };
    let rx = crate::pick::paths(files, cx);
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| match rx.await {
        Ok(Ok(Some(paths))) => {
            if let Some(file) = paths.into_iter().next() {
                model.update(cx, |m, cx| {
                    m.open_settings_file(Some(SettingsFile::Import(file)), cx)
                });
            }
        }
        Ok(Err(e)) => {
            model.update(cx, |m, cx| {
                m.failed(L("Couldn't open the file picker", "Не удалось открыть выбор файла"), &e, cx)
            });
        }
        _ => {}
    })
    .detach();
}

/// Where the import is.
#[derive(Default)]
enum Stage {
    #[default]
    Reading,
    Failed(String),
    Ready(Box<BackupLook>),
    Done(BackupDone),
}

pub struct SettingsFileView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<SettingsFile>,
    /// What the choices below were made for, and in which opening (`settings_file_turn`): another
    /// one starts them anew.
    open_for: Option<(u64, SettingsFile)>,
    /// Bumped with every opening and every look at the file: an answer to an older one is dropped.
    turn: u64,
    parts: BackupParts,
    secrets: bool,
    /// The export is being written, or the import is under way.
    busy: bool,
    stage: Stage,
    /// The file is read again for other folders: what stands is still shown.
    again: bool,
    /// Folders of the file and the ones chosen here in their place.
    folders: Vec<(String, PathBuf)>,
    all_changes: bool,
}

impl SettingsFileView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            open_for: None,
            turn: 0,
            parts: BackupParts::new(),
            secrets: false,
            busy: false,
            stage: Stage::Reading,
            again: false,
            folders: Vec::new(),
            all_changes: false,
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_settings_file(None, cx));
    }

    /// The dialog opened, or for another file.
    fn start(&mut self, what: &SettingsFile, cx: &mut Context<Self>) {
        self.turn += 1;
        self.busy = false;
        self.again = false;
        self.secrets = false;
        self.all_changes = false;
        self.folders.clear();
        self.stage = Stage::Reading;
        self.parts = BackupPart::ALL.into_iter().filter(|p| *p != BackupPart::Torrents).collect();
        if let SettingsFile::Import(file) = what {
            self.look(file.clone(), true, cx);
        }
    }

    /// Reads the file (`first`: for the first time, everything in it is ticked then).
    fn look(&mut self, file: PathBuf, first: bool, cx: &mut Context<Self>) {
        self.turn += 1;
        self.again = !first;
        let turn = self.turn;
        let call = self.model.read(cx).backend().backup_look(file, self.folders.clone());
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                if this.turn != turn {
                    return;
                }
                this.again = false;
                this.stage = match got {
                    Ok(look) => {
                        if first {
                            this.parts.clone_from(&look.has);
                            this.secrets = look.secrets && !look.own;
                        }
                        Stage::Ready(Box::new(look))
                    }
                    Err(e) => Stage::Failed(engine_text(&format!("{e:#}"))),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The file being brought in.
    fn file(&self) -> Option<PathBuf> {
        match &self.open_for {
            Some((_, SettingsFile::Import(file))) => Some(file.clone()),
            _ => None,
        }
    }

    fn toggle(&mut self, part: BackupPart, cx: &mut Context<Self>) {
        if !self.parts.remove(&part) {
            self.parts.insert(part);
        }
        cx.notify();
    }

    // ---- export -------------------------------------------------------------------------------

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.parts.is_empty() {
            return;
        }
        let today = crate::clock::local().format("%Y-%m-%d");
        let name = say(
            format!("BoltTorrent settings {today}.json"),
            format!("Настройки BoltTorrent {today}.json"),
        );
        let rx = crate::pick::place(&super::downloads_dir(), &name, cx);
        let (parts, secrets, turn) = (self.parts.clone(), self.secrets, self.turn);
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let what = L("Couldn't save the settings", "Не удалось сохранить настройки");
            let to = match rx.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
                _ => return,
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = this.turn == turn;
                cx.notify();
            });
            let task = model.update(cx, |m, cx| {
                m.save_layout_now(cx);
                let call = m.backend().backup_export(to, parts, secrets);
                m.act(what, call, cx)
            });
            let made = task.await;
            let ours = this.update(cx, |this, cx| {
                let ours = this.turn == turn;
                if ours {
                    this.busy = false;
                    cx.notify();
                }
                ours
            });
            let Some(made) = made else { return };
            model.update(cx, |m, cx| {
                if ours.unwrap_or(false) && m.settings_file == Some(SettingsFile::Export) {
                    m.open_settings_file(None, cx);
                }
                let tone = if made.torrents_left > 0 { ToastTone::Info } else { ToastTone::Ok };
                let file = made.file.to_string_lossy().into_owned();
                m.toast(words::saved(&made), tone, Some(10), Some(show_file(file)), cx);
            });
        })
        .detach();
    }

    fn export_body(&mut self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let n = self.model.read(cx).snap.as_deref().map_or(0, |s| s.torrents.len());
        let mut list = div().flex().flex_col();
        for part in BackupPart::ALL {
            let on = self.parts.contains(&part);
            let text = words::part_holds(part, n);
            list = list.child(self.part_row(part, tick(part_id(part), on, part_name(part), text, p), cx));
        }
        let passwords = tick(
            "sf-secrets",
            self.secrets,
            L("Passwords", "Пароли"),
            L(
                "Proxy, e-mail, Web UI, dynamic DNS, search sites, remote servers and the window lock",
                "Прокси, почта, веб-интерфейс, динамический DNS, поисковые сайты, удалённые серверы и\u{a0}блокировка окна",
            ),
            p,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.secrets = !this.secrets;
            cx.notify();
        }));
        div()
            .flex()
            .flex_col()
            .child(list)
            .child(rule(p))
            .child(passwords)
            .when(self.secrets, |d| {
                d.child(note(
                    false,
                    L(
                        "The passwords are written as plain text. Whoever opens the file can read them, so keep it where only you can reach it.",
                        "Пароли записываются открытым текстом. Их прочтёт любой, кто откроет файл, поэтому храните его там, куда есть доступ только у\u{a0}вас",
                    ),
                    p,
                ).mt(px(6.)))
            })
            .child(hint(
                L(
                    "Network adapters, the ports for peers and window positions belong to this computer and stay out of the file. RSS links, tracker addresses and .torrent files can hold your personal keys: don't publish it.",
                    "Адаптеры, порты для пиров и\u{a0}положение окон относятся к\u{a0}этому компьютеру и\u{a0}в\u{a0}файл не\u{a0}попадают. В\u{a0}ссылках RSS, адресах трекеров и\u{a0}файлах .torrent бывают личные ключи: не\u{a0}выкладывайте файл в\u{a0}открытый доступ",
                ),
                p,
            ))
    }

    // ---- import -------------------------------------------------------------------------------

    fn import(&mut self, cx: &mut Context<Self>) {
        let (Stage::Ready(look), Some(file)) = (&self.stage, self.file()) else {
            return;
        };
        if self.busy || self.again || self.parts.is_empty() {
            return;
        }
        let take = BackupTake {
            parts: self.parts.clone(),
            secrets: self.secrets,
            folders: self.folders.clone(),
        };
        let model = self.model.clone();
        // A change of the layout that waits for its save belongs to the settings kept before.
        model.update(cx, |m, cx| m.save_layout_now(cx));
        let call = model.read(cx).backend().backup_import(file, look.fingerprint.clone(), take);
        self.busy = true;
        self.turn += 1;
        let turn = self.turn;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await;
            // Closed meanwhile, or open on another file: a toast tells how it went.
            let here = this.update(cx, |this, cx| {
                this.turn == turn && this.model.read(cx).settings_file.is_some()
            });
            if here.unwrap_or(false) {
                let _ = this.update(cx, |this, cx| {
                    this.busy = false;
                    this.stage = match got {
                        Ok(done) => Stage::Done(done),
                        Err(e) => Stage::Failed(engine_text(&format!("{e:#}"))),
                    };
                    cx.notify();
                });
                return;
            }
            model.update(cx, |m, cx| match got {
                Ok(done) => {
                    let lines = words::outcome(&done);
                    let bad = lines.iter().any(|(bad, _)| *bad);
                    let tone = if bad { ToastTone::Error } else { ToastTone::Ok };
                    let said = std::iter::once(L("Settings imported", "Настройки импортированы"))
                        .chain(lines.iter().map(|(_, l)| l.trim_end_matches('.')));
                    m.toast(
                        said.collect::<Vec<_>>().join(". "),
                        tone,
                        (!bad).then_some(10),
                        None,
                        cx,
                    );
                }
                Err(e) => {
                    m.failed(L("Couldn't import the settings", "Не удалось импортировать настройки"), &e, cx)
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Asks where a missing folder is here, then reads the file with it.
    fn choose_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        let rx = crate::pick::paths(super::folder_prompt(None), cx);
        let (model, turn) = (self.model.clone(), self.turn);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Some(to) = super::picked_folder(rx, &model, cx).await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.turn == turn {
                    this.map_folder(folder, to.into(), cx);
                }
            });
        })
        .detach();
    }

    fn map_folder(&mut self, folder: String, to: PathBuf, cx: &mut Context<Self>) {
        let Some(file) = self.file() else { return };
        self.folders.retain(|(from, _)| *from != folder);
        self.folders.push((folder, to));
        self.look(file, false, cx);
    }

    fn unmap(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(file) = self.file() else { return };
        if self.busy || i >= self.folders.len() {
            return;
        }
        // Those chosen later may lead on from it.
        self.folders.truncate(i);
        self.look(file, false, cx);
    }

    fn import_body(&self, look: &BackupLook, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().child(
            div()
                .mb(px(6.))
                .text_size(theme::fs(12.))
                .line_height(theme::fs(17.))
                .text_color(p.text_3)
                .child(words::made(look)),
        );
        if look.own {
            body = body.child(hint(
                L(
                    "BoltTorrent made this copy before an import. It puts the settings back as they were then. Categories, feeds and torrents added since stay.",
                    "Эту копию BoltTorrent сделал перед импортом. Она вернёт настройки, какими они были тогда. Категории, ленты и\u{a0}раздачи, добавленные позже, останутся",
                ),
                p,
            ).mb(px(6.)));
        }
        for part in BackupPart::ALL.into_iter().filter(|part| look.has.contains(part)) {
            let on = self.parts.contains(&part);
            let brings = words::part_brings(part, look);
            let quiet = brings.is_none();
            let text = brings.unwrap_or_else(|| L("The same as here", "Всё как здесь").to_owned());
            let row = tick_line(part_id(part), on, part_name(part), text, quiet, p);
            body = body.child(self.part_row(part, row, cx));
        }
        if look.secrets && !look.own {
            body = body.child(rule(p)).child(
                tick_line(
                    "sf-secrets",
                    self.secrets,
                    L("Passwords", "Пароли"),
                    L("From the file, in the place of the ones set here", "Из файла, вместо заданных здесь"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.secrets = !this.secrets;
                    cx.notify();
                })),
            );
        }
        let notes = words::notes(look, &self.parts, self.secrets);
        if !notes.is_empty() {
            body = body.child(caption(L("Worth knowing", "На что обратить внимание"), p));
            for (warn, text) in notes {
                body = body.child(line(warn, text, p));
            }
        }
        body = body.children(self.folders_block(look, p, cx));
        body.children(self.changes_block(look, p, cx)).child(
            hint(
                if look.torrents_new > 0 && self.parts.contains(&BackupPart::Torrents) {
                    L(
                        "The settings you have now are saved to a file first. New torrents come in stopped, and those already here stay as they are.",
                        "Нынешние настройки сначала сохранятся в\u{a0}отдельный файл. Новые раздачи появятся остановленными, а\u{a0}те, что уже есть, не\u{a0}изменятся",
                    )
                } else {
                    L(
                        "The settings you have now are saved to a file first, so you can go back to them.",
                        "Нынешние настройки сначала сохранятся в\u{a0}отдельный файл, и\u{a0}к\u{a0}ним можно будет вернуться",
                    )
                },
                p,
            )
            .mt(px(14.)),
        )
    }

    /// The folders of the file that are not here, and the ones chosen in their place.
    fn folders_block(&self, look: &BackupLook, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let gaps: Vec<(&str, String)> = look
            .gaps
            .iter()
            .filter_map(|g| Some((g.folder.as_str(), words::gap_line(g, &self.parts)?)))
            .collect();
        if gaps.is_empty() && self.folders.is_empty() {
            return None;
        }
        let mut out = div()
            .flex()
            .flex_col()
            .child(caption(L("Folders not on this computer", "Папки, которых здесь нет"), p));
        for (i, (from, to)) in self.folders.iter().enumerate() {
            out = out.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .mb(px(8.))
                    .text_size(theme::fs(13.))
                    .child(theme::icon(glyph::CHECK, 16., p.green))
                    .child(div().flex_1().min_w_0().child(format!("{from} → {}", to.display())))
                    .child(
                        icon_button(
                            SharedString::from(format!("sf-unmap-{i}")),
                            glyph_el(glyph::CLOSE, 12.),
                            20.,
                            24.,
                            5.,
                            p.text_3,
                            p.text,
                            p,
                        )
                        .debug_selector(move || format!("sf-unmap-{i}"))
                        .tooltip(tip(L("Take the choice back", "Отменить выбор")))
                        .on_click(cx.listener(move |this, _, _, cx| this.unmap(i, cx))),
                    ),
            );
        }
        if gaps.is_empty() {
            return Some(out);
        }
        let ready = !self.busy && !self.again;
        for (i, (folder, line)) in gaps.into_iter().enumerate() {
            let from = folder.to_owned();
            let choose = btn(
                SharedString::from(format!("sf-folder-{i}")),
                Btn::Ghost,
                Size::Sm,
                None,
                L("Choose folder…", "Выбрать папку…"),
                !ready,
                p,
            )
            .when(ready, |b| {
                b.on_click(cx.listener(move |this, _, _, cx| this.choose_folder(from.clone(), cx)))
            });
            out = out.child(folder_box(
                None,
                folder.to_owned(),
                Some(line.into()),
                vec![choose.into_any_element()],
                p,
            ));
        }
        Some(out.child(
            hint(
                L(
                    "Choose where they are now. Without that the settings keep the folders they have here, and torrents stay stopped until you point them at their files.",
                    "Укажите, где они теперь. Иначе в\u{a0}настройках останутся здешние папки, а\u{a0}раздачи будут стоять, пока вы не\u{a0}покажете им файлы",
                ),
                p,
            )
            .mt(px(0.)),
        ))
    }

    /// The settings that would be others, of the parts taken: what each is now and what it becomes.
    fn changes_block(&self, look: &BackupLook, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let mut rows: Vec<_> =
            look.changes.iter().filter(|c| self.parts.contains(&c.part)).collect();
        if rows.is_empty() {
            return None;
        }
        rows.sort_by_key(|c| c.part);
        let all = rows.len();
        let some_only = !self.all_changes && all > CHANGES_SHOWN + 1;
        if some_only {
            rows.truncate(CHANGES_SHOWN);
        }
        let mut list = div()
            .flex()
            .flex_col()
            .rounded(theme::r(8.))
            .border_1()
            .border_color(p.line)
            .overflow_hidden();
        for (i, c) in rows.iter().enumerate() {
            let values = match names::values(c) {
                Some((old, new)) => div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_x(px(6.))
                    .text_right()
                    .child(div().min_w_0().text_color(p.text_3).child(old))
                    .child(div().text_color(p.text_3).child("→"))
                    .child(div().min_w_0().text_color(p.text).child(new)),
                None => div().text_right().text_color(p.text_3).child(L("changes", "изменится")),
            };
            list = list.child(
                div()
                    .flex()
                    .gap(px(16.))
                    .px(px(12.))
                    .py(px(6.))
                    .when(i > 0, |d| d.border_t_1().border_color(p.line))
                    .text_size(theme::fs(13.))
                    .line_height(theme::fs(18.))
                    .child(div().flex_1().min_w_0().text_color(p.text_2).child(names::name(&c.key)))
                    .child(div().w(px(250.)).flex_shrink_0().child(values)),
            );
        }
        let mut out = div()
            .flex()
            .flex_col()
            .child(caption(L("Settings that will change", "Какие настройки изменятся"), p))
            .child(list);
        if some_only || self.all_changes {
            let label = if some_only {
                say(format!("Show all {all}"), format!("Показать все: {all}"))
            } else {
                L("Show fewer", "Свернуть").to_owned()
            };
            out = out.child(
                div().flex().mt(px(6.)).child(
                    btn("sf-all", Btn::Quiet, Size::Sm, None, label, false, p).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.all_changes = !this.all_changes;
                            cx.notify();
                        }),
                    ),
                ),
            );
        }
        Some(out)
    }

    fn done_body(&self, done: &BackupDone, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col();
        for (bad, text) in words::outcome(done) {
            body = body.child(line(bad, text, p));
        }
        let file = done.before.to_string_lossy().into_owned();
        let show = btn(
            "sf-show",
            Btn::Ghost,
            Size::Sm,
            None,
            L("Show in folder", "Показать в папке"),
            false,
            p,
        )
        .on_click(cx.listener({
            let file = file.clone();
            move |this, _, _, cx| {
                let action = show_file(file.clone());
                this.model.update(cx, |m, cx| (action.run)(m, cx));
            }
        }));
        body.child(caption(L("Settings from before", "Прежние настройки"), p))
            .child(folder_box(
                None,
                leaf(&file).to_owned(),
                Some(L("Import this file to go back to them", "Импортируйте этот файл, чтобы к\u{a0}ним вернуться").into()),
                vec![show.into_any_element()],
                p,
            ))
    }

    fn part_row(
        &self,
        part: BackupPart,
        row: gpui_kit::Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        row.on_click(cx.listener(move |this, _, _, cx| {
            if !this.busy {
                this.toggle(part, cx);
            }
        }))
    }
}

fn part_id(part: BackupPart) -> &'static str {
    match part {
        BackupPart::Settings => "sf-settings",
        BackupPart::Categories => "sf-categories",
        BackupPart::Tags => "sf-tags",
        BackupPart::Rss => "sf-rss",
        BackupPart::Schedule => "sf-schedule",
        BackupPart::WebUi => "sf-webui",
        BackupPart::Remotes => "sf-remotes",
        BackupPart::Torrents => "sf-torrents",
    }
}

/// A tick box with a title and a quiet line under it.
fn tick(
    id: &'static str,
    on: bool,
    title: &'static str,
    text: impl Into<SharedString>,
    p: &Palette,
) -> gpui_kit::Stateful<Div> {
    let text: SharedString = text.into();
    let label = div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(theme::fs(14.))
                .line_height(theme::fs(19.))
                .text_color(p.text)
                .child(title),
        )
        .when(!text.is_empty(), |d| {
            d.child(
                div()
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(16.))
                    .text_color(p.text_2)
                    .child(text),
            )
        });
    check(id, on, false, label, p).debug_selector(move || id.into()).py(px(5.))
}

/// A tick box with a title and what it brings beside it; `quiet`: it brings nothing.
fn tick_line(
    id: &'static str,
    on: bool,
    title: &'static str,
    text: impl Into<SharedString>,
    quiet: bool,
    p: &Palette,
) -> gpui_kit::Stateful<Div> {
    let label = div()
        .flex()
        .gap(px(12.))
        .line_height(theme::fs(19.))
        .child(
            div()
                .w(theme::fs(165.))
                .flex_shrink_0()
                .text_size(theme::fs(14.))
                .text_color(p.text)
                .child(title),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(theme::fs(13.))
                .text_color(if quiet { p.text_3 } else { p.text_2 })
                .child(text.into()),
        );
    check(id, on, false, label, p).debug_selector(move || id.into()).py(px(5.))
}

fn rule(p: &Palette) -> Div {
    div().my(px(6.)).h(px(1.)).bg(p.line)
}

fn caption(text: &'static str, p: &Palette) -> Div {
    div()
        .mt(px(16.))
        .mb(px(8.))
        .text_size(theme::fs(13.))
        .line_height(theme::fs(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .child(text)
}

/// One line of what to know; `warn`: something here changes that the user may not want.
fn line(warn: bool, text: String, p: &Palette) -> Div {
    div()
        .flex()
        .gap(px(10.))
        .mb(px(6.))
        .text_size(theme::fs(13.))
        .line_height(theme::fs(18.))
        .child(div().flex_shrink_0().mt(px(1.)).child(if warn {
            theme::icon(glyph::WARNING, 16., p.amber)
        } else {
            theme::icon(glyph::INFO, 16., p.text_3)
        }))
        .child(div().flex_1().min_w_0().text_color(if warn { p.text } else { p.text_2 }).child(text))
}

fn show_file(file: String) -> ToastAction {
    ToastAction {
        label: L("Show in folder", "Показать в папке").to_owned(),
        run: Rc::new(move |m, cx| {
            let call = m.backend().reveal(&file);
            m.act(L("Couldn't open the folder", "Не удалось открыть папку"), call, cx).detach();
        }),
    }
}

impl Render for SettingsFileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let (what, turn) = {
            let m = self.model.read(cx);
            (m.settings_file.clone(), m.settings_file_turn)
        };
        let open = what.is_some();
        self.focus.sync(open, window, cx);
        let now = what.clone().map(|what| (turn, what));
        if self.open_for != now {
            // Closed: the choices stay until the dialog is gone.
            self.open_for = now;
            if let Some(what) = &what {
                self.start(what, cx);
            }
        }
        let Some((what, at)) = self.shown.tick(what, window, cx) else {
            self.stage = Stage::Reading;
            return div().into_any_element();
        };
        let cancel = |label: &'static str, cx: &mut Context<Self>| -> AnyElement {
            btn("sf-cancel", Btn::Ghost, Size::Md, None, label, false, &p)
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .into_any_element()
        };
        let (title, sub, body, footer) = match &what {
            SettingsFile::Export => {
                let off = self.busy || self.parts.is_empty();
                let label = if self.busy {
                    L("Saving…", "Сохраняю…")
                } else {
                    L("Save to a file…", "Сохранить в\u{a0}файл…")
                };
                let go = btn("sf-save", Btn::Primary, Size::Md, Some(glyph::SAVE), label, off, &p)
                    .when(!off, |b| b.on_click(cx.listener(|this, _, _, cx| this.save(cx))));
                (
                    export_label(),
                    Some(L("Choose what goes into the file", "Выберите, что попадёт в\u{a0}файл").to_owned()),
                    self.export_body(&p, cx).into_any_element(),
                    vec![cancel(L("Cancel", "Отмена"), cx), go.into_any_element()],
                )
            }
            SettingsFile::Import(file) => {
                let name = leaf(&file.to_string_lossy()).to_owned();
                let stage = std::mem::take(&mut self.stage);
                let (title, body, footer) = match &stage {
                    Stage::Reading => (
                        import_label(),
                        wait("sf-wait", L("Reading the file…", "Читаю файл…"), &p).into_any_element(),
                        vec![cancel(L("Cancel", "Отмена"), cx)],
                    ),
                    Stage::Failed(why) => {
                        let other = btn(
                            "sf-other",
                            Btn::Primary,
                            Size::Md,
                            Some(glyph::FOLDER_OPEN),
                            L("Choose another file…", "Выбрать другой файл…"),
                            false,
                            &p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            pick_import(this.model.clone(), cx);
                        }));
                        (
                            import_label(),
                            div()
                                .child(note(false, why.clone(), &p))
                                .child(hint(L("Nothing was changed.", "Ничего не\u{a0}изменилось"), &p))
                                .into_any_element(),
                            vec![cancel(L("Close", "Закрыть"), cx), other.into_any_element()],
                        )
                    }
                    Stage::Ready(look) => {
                        let off = self.busy || self.again || self.parts.is_empty();
                        let label = if self.busy {
                            L("Importing…", "Импортирую…")
                        } else {
                            L("Import", "Импортировать")
                        };
                        let go = btn("sf-import", Btn::Primary, Size::Md, Some(glyph::DOWNLOAD), label, off, &p)
                            .when(!off, |b| b.on_click(cx.listener(|this, _, _, cx| this.import(cx))));
                        let close = if self.busy { L("Close", "Закрыть") } else { L("Cancel", "Отмена") };
                        (
                            import_label(),
                            self.import_body(look, &p, cx).into_any_element(),
                            vec![cancel(close, cx), go.into_any_element()],
                        )
                    }
                    Stage::Done(done) => (
                        L("Settings imported", "Настройки импортированы"),
                        self.done_body(done, &p, cx).into_any_element(),
                        vec![
                            btn("sf-done", Btn::Primary, Size::Md, None, L("Done", "Готово"), false, &p)
                                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
                                .into_any_element(),
                        ],
                    ),
                };
                self.stage = stage;
                (title, Some(name), body, footer)
            }
        };
        dialog(
            Frame {
                id: "settings-file",
                width: 620.,
                title: title.into(),
                sub: sub.map(Into::into),
                body,
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}
