//! «Загрузки» (Downloads): where downloads go and how they are kept (folders, the disk guard,
//! Intake's unfinished files), qBittorrent's options for adding torrents and placing their files
//! (the add dialog, "add stopped", the stop condition, the queue place, merging trackers, the
//! content layout, excluded names, automatic torrent management), categories and watched
//! folders, the check and the .torrent copies on completion, and how "remove with files" removes
//! them. The engine keeps the adding options (`AddingSettings`); each change sends the whole set.

use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::{
    AppContext as _, Context, Div, Entity, Focusable as _, ParentElement as _, Styled as _,
    Subscription, Window, div, px,
};

use super::{Key, Num, SettingsView, carry, defaults, help::Term, ui};
use crate::theme::Words as _;
use crate::{
    api::{
        AddingSettings, AfterDone, AppSettings, ContentLayout, EngineSettings, RemoveMode, StopCondition,
        TmmChange,
    },
    i18n::L,
    theme::{self, Palette},
};

/// What the settings search finds this section by (pages without rows; kept for the older
/// section match).
pub(super) const DOWNLOADS_KEYWORDS: &str = "when downloads finish quit exit shutdown sleep add dialog paused stopped stop condition queue top duplicate merge trackers content layout subfolder excluded names extension automatic torrent management tmm category relocate recheck completion copy torrent recycle bin trash delete remove folder folders watch categories move incomplete unfinished .!qb one by one preallocate disk space добавление окно пауза остановить очередь первой повторное трекеры объединить раскладка подпапка исключённые имена расширение автоуправление категория перенос проверка завершение копия корзина удаление папка автопапки категории недокачанные незавершённые по одному место диск когда всё скачается выйти закрыть выключить сон";

/// The box of excluded names, made the first time the section is drawn.
#[derive(Default)]
pub struct Page {
    masks: Option<Entity<TextareaState>>,
    /// The saved list the box last showed.
    synced: Option<String>,
    _sub: Option<Subscription>,
}

impl Page {
    /// The section opens again: the box shows the saved list again.
    pub(super) fn forget(&mut self) {
        self.synced = None;
    }
}

type Flag = fn(&mut AddingSettings) -> &mut bool;

impl SettingsView {
    fn remember_download_folder(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let prefs = &self.model.read(cx).prefs;
        let before = prefs.remembers_download_folder();
        if before == enabled {
            return;
        }
        let (last, recent) = (prefs.last_download.clone(), prefs.recent_folders.clone());
        if self.model.update(cx, |m, cx| {
            m.set_remember_download_folder(enabled, None, cx)
        }) {
            self.saved(
                move |this, cx| {
                    this.model.update(cx, |m, cx| {
                        m.set_remember_download_folder(before, last, cx);
                        m.set_recent_folders(recent, cx);
                    });
                },
                cx,
            );
        }
    }

    /// Changes the adding options and sends them all («Отменить» puts the fields that changed
    /// back).
    pub(super) fn save_adding(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut AddingSettings),
    ) {
        let Some(s) = self.engine(cx) else { return };
        let mut next = s.adding.clone();
        edit(&mut next);
        if next == s.adding {
            return;
        }
        self.send_adding(s.adding, next, cx);
    }

    fn send_adding(&mut self, old: AddingSettings, new: AddingSettings, cx: &mut Context<Self>) {
        let (next, shown) = (new.clone(), new.clone());
        self.change_engine(
            L(
                "Couldn't save the download settings",
                "Не удалось сохранить настройки загрузок",
            ),
            cx,
            move |s| s.adding = shown.clone(),
            move |b| b.set_adding(next),
            move |this, cx| this.save_adding(cx, move |a| *a = carry(a, &new, &old)),
        );
    }

    /// An on/off adding option as a row, with its changed mark against the real default.
    #[allow(clippy::too_many_arguments)]
    fn adding_switch(
        &mut self,
        id: &'static str,
        title: &str,
        hint: &str,
        flag: Flag,
        a: &AddingSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let mut a = a.clone();
        let on = *flag(&mut a);
        let default = *flag(&mut defaults::engine().adding.clone());
        ui::switch_row(id, on, title.to_owned(), p, window, cx)
            .hint(hint.to_owned())
            .flips(on, default, cx, move |this, cx, to| this.save_adding(cx, |a| to(flag(a))))
    }

    /// A choice among adding options as a row, with its changed mark against the real default
    /// (`wide`: the choice under the text, for long ones).
    #[allow(clippy::too_many_arguments)]
    fn adding_choice<T: Copy + PartialEq + 'static>(
        &mut self,
        id: &'static str,
        title: &str,
        hint: &str,
        items: &[(T, &'static str)],
        now: T,
        default: T,
        set: fn(&mut AddingSettings, T),
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let control = ui::choice(id, items, now, p, |v| {
            Box::new(cx.listener(move |this, _, _, cx| this.save_adding(cx, move |a| set(a, v))))
        });
        ui::Row::new(format!("{id}-row"), title.to_owned())
            .hint(hint.to_owned())
            .control(control)
            .changed(
                now != default,
                cx.listener(move |this, _, _, cx| this.save_adding(cx, move |a| set(a, default))),
            )
    }

    fn masks_box(
        &mut self,
        now: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        let t = match &self.dl_page.masks {
            Some(t) => t.clone(),
            None => {
                let t = cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .rows(4)
                        .soft_wrap(false)
                        .placeholder("*.txt\n*.nfo\nsample*")
                });
                self.dl_page._sub = Some(cx.subscribe(&t, |this, t, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Blur) {
                        let text = t.read(cx).value().to_string();
                        let masks = bolttorrent_core::adding::parse_masks(&text);
                        ui::touch(L("Files to skip", "Какие файлы пропускать").into());
                        this.save_adding(cx, move |a| a.excluded_names = masks);
                        ui::untouch();
                    }
                }));
                self.dl_page.masks = Some(t.clone());
                t
            }
        };
        // Not while it is being typed in: the saved list would undo the typing.
        let focused = t.focus_handle(cx).contains_focused(window, cx);
        if !focused && self.dl_page.synced.as_deref() != Some(now) {
            let v = now.to_owned();
            t.update(cx, |s, cx| s.set_value(v, window, cx));
            self.dl_page.synced = Some(now.to_owned());
        }
        t
    }

    /// A folder of the adding options as a row: empty is off and the default.
    #[allow(clippy::too_many_arguments)]
    fn adding_folder(
        &mut self,
        id: &'static str,
        title: &str,
        on: &str,
        off: &str,
        now: Option<&std::path::Path>,
        set: fn(&mut AddingSettings, Option<std::path::PathBuf>),
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        self.folder_row(
            id,
            title,
            now.map(|f| f.display().to_string()),
            on,
            Some(off),
            Rc::new(move |this, f, cx| this.save_adding(cx, move |a| set(a, f.map(Into::into)))),
            p,
            cx,
        )
    }

    pub(super) fn downloads(
        &mut self,
        app: &AppSettings,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let a = s.adding.clone();
        let da = defaults::engine().adding.clone();

        // ---- folders and storage -------------------------------------------------------------
        let dl_dir = self.folder_row(
            "set-dl-dir",
            L("Download folder", "Папка загрузок"),
            (!app.download_dir.is_empty()).then(|| app.download_dir.clone()),
            L(
                "New downloads are saved here unless their category has a folder of its own.",
                "Сюда сохраняются новые загрузки, если у\u{a0}категории нет своей папки",
            ),
            None,
            Rc::new(|this, f, cx| {
                if let Some(f) = f {
                    this.edit_app(cx, |a| a.download_dir = f)
                }
            }),
            p,
            cx,
        );
        let remember = self.model.read(cx).prefs.remembers_download_folder();
        let remember_folder = ui::switch_row(
            "set-dl-remember-folder",
            remember,
            L("Remember folder", "Запоминать папку"),
            p,
            window,
            cx,
        )
        .hint(L(
            "A new torrent is offered the folder you chose last time. Off: the download folder.",
            "Новому торренту предлагается папка, которую вы выбрали в\u{a0}прошлый раз. Выключено: папка загрузок",
        ))
        .keywords("save path destination путь сохранения")
        .on_click(cx.listener(move |this, _, _, cx| this.remember_download_folder(!remember, cx)))
        .changed(
            !remember,
            cx.listener(|this, _, _, cx| this.remember_download_folder(true, cx)),
        );
        let move_what = L(
            "Couldn't change where finished downloads go",
            "Не удалось сменить папку готовых загрузок",
        );
        let move_to = self.folder_row(
            "set-move",
            L("Move finished downloads to", "Переносить готовые загрузки в"),
            s.move_completed_to.clone(),
            L(
                "A finished download moves here.",
                "Готовая загрузка переезжает сюда",
            ),
            Some(L(
                "Off: files stay where they were downloaded.",
                "Выключено: файлы остаются там, куда скачались",
            )),
            Rc::new(move |this, f, cx| {
                this.save_engine(move_what, cx, move |o| o.move_completed_to = f)
            }),
            p,
            cx,
        );
        let guard = ui::switch_row(
            "set-disk-guard",
            app.disk_guard,
            L("Low disk space guard", "Защита от нехватки места"),
            p,
            window,
            cx,
        )
        .hint(L(
            "Pauses downloads when their drive has less free space than the minimum.",
            "Ставит загрузки на паузу, когда на их диске остаётся меньше минимума",
        ))
        .flips(app.disk_guard, defaults::DISK_GUARD, cx, |this, cx, to| this.edit_app(cx, |a| to(&mut a.disk_guard)));
        let min_free = self.num_row(
            Num::new(
                Key::DiskGuardMinGb,
                L("Minimum free space", "Минимум свободного места"),
                Some(app.disk_guard_min_gb),
            )
            .hint(L(
                "Downloads resume by themselves once 1 GB more than the minimum is free.",
                "Загрузки продолжатся сами, когда освободится на 1 ГБ больше минимума",
            ))
            .unit(L("GB", "ГБ"))
            .empty("2")
            .sub(app.disk_guard)
            .default(Some(defaults::DISK_GUARD_MIN_GB)),
            p,
            window,
            cx,
        );
        let storage = ui::Group::new(L("Folders and disk space", "Папки и место на диске"))
            .icon("hard-drive")
            .about(L(
                "Where downloads are kept and what happens when the disk fills up",
                "Где лежат загрузки и что делать, когда кончается место",
            ))
            .row(dl_dir)
            .row(remember_folder)
            .row(move_to)
            .row(guard)
            .row(min_free);

        // ---- when everything is downloaded ---------------------------------------------------
        // Issue #41: the same choice as in the queue tile and Classic's Tools menu, where the
        // person who asked for it did not find it.
        let after = ui::choice(
            "set-dl-after",
            &[
                (AfterDone::Nothing, L("Do nothing", "Ничего")),
                (AfterDone::Sleep, L("Sleep", "Сон")),
                (AfterDone::Shutdown, L("Shut down", "Выключить компьютер")),
                (AfterDone::Quit, L("Quit BoltTorrent", "Выйти из BoltTorrent")),
            ],
            app.after_done,
            p,
            |v| Box::new(cx.listener(move |this, _, _, cx| this.edit_app(cx, |a| a.after_done = v))),
        );
        let after = ui::Row::new("set-dl-after-row", L("When downloads finish", "Когда всё скачается"))
            .hint(L(
                "Works once, then goes back to “Do nothing”. You get a minute to cancel. Downloads you paused yourself are not waited for.",
                "Сработает один раз и вернётся на «Ничего». За минуту до этого можно отменить. Загрузки, которые вы сами поставили на паузу, не в\u{a0}счёт",
            ))
            .keywords("exit close quit app shutdown power off auto-shutdown sleep queue done all finished выход закрыть программу завершить выключение сон очередь всё готово")
            .control(after)
            .changed(
                app.after_done != AfterDone::Nothing,
                cx.listener(|this, _, _, cx| this.edit_app(cx, |a| a.after_done = AfterDone::Nothing)),
            );
        let finish = ui::Group::new(L("After downloading", "После загрузки"))
            .intake(self.air_on(cx))
            .icon("power")
            .about(L(
                "What the computer and BoltTorrent do once the whole queue is downloaded",
                "Что делать компьютеру и BoltTorrent, когда скачается вся очередь",
            ))
            .row(after);

        // ---- while downloading --------------------------------------------------------------
        let air = self.air_on(cx);
        let unfinished = ui::Group::new(L("While downloading", "Пока качается"))
            .intake(air)
            .icon("timer")
            .about(L(
                "What happens to files while they download",
                "Что происходит с файлами, пока они качаются",
            ))
            .rows(self.disk_rows(s, p, window, cx));

        // ---- when adding ---------------------------------------------------------------
        let dialog = self.adding_switch(
            "set-dl-dialog",
            L("Show the add dialog", "Показывать окно добавления"),
            &ui::and_air(
                air,
                L(
                    "Off: a .torrent you open or drop is added at once with the settings on this page.",
                    "Выключено: открытый или перетащенный .torrent добавляется сразу, с\u{a0}настройками этой страницы",
                ),
                L(
                    "Seeding through the VPN always asks where your files are.",
                    "Раздача через VPN всегда спрашивает, где лежат файлы",
                ),
            ),
            |a| &mut a.show_dialog,
            &a,
            p,
            window,
            cx,
        );
        let paused = self.adding_switch(
            "set-dl-paused",
            L("Add paused", "Добавлять на паузе"),
            L(
                "A new download waits until you start it, from a watch folder or a link too.",
                "Новая загрузка ждёт, пока вы её запустите, даже из папки слежения или по ссылке",
            ),
            |a| &mut a.start_paused,
            &a,
            p,
            window,
            cx,
        );
        let top = self.adding_switch(
            "set-dl-top",
            L("Put new ones at the top of the queue", "Ставить новые в\u{a0}начало очереди"),
            "",
            |a| &mut a.add_to_top,
            &a,
            p,
            window,
            cx,
        );
        let stop = self.adding_choice(
            "set-dl-stop",
            L("Pause after adding", "Пауза после добавления"),
            L(
                "The download pauses by itself once a magnet link's file list arrives, or once files already on disk are checked. So you can pick files before it downloads.",
                "Загрузка сама встанет на паузу: когда придёт список файлов magnet-ссылки или когда проверены файлы, что уже лежат на диске. Так можно выбрать файлы до скачивания",
            ),
            &[
                (StopCondition::None, L("Never", "Нет")),
                (
                    StopCondition::MetadataReceived,
                    L("File list received", "Пришёл список файлов"),
                ),
                (StopCondition::FilesChecked, L("Files checked", "Файлы проверены")),
            ],
            a.stop_condition,
            da.stop_condition,
            |a, v| a.stop_condition = v,
            p,
            cx,
        )
        .help(Term::Metadata);
        let merge = self.adding_switch(
            "set-dl-merge",
            L(
                "Add the trackers of a torrent that's already listed",
                "Добавлять трекеры, если раздача уже есть",
            ),
            L(
                "Its new trackers join the ones it has. Off: it's refused as already listed. Never for private torrents.",
                "Новые трекеры допишутся к\u{a0}старым. Выключено: появится «Уже в\u{a0}списке». Закрытых раздач не касается",
            ),
            |a| &mut a.merge_trackers,
            &a,
            p,
            window,
            cx,
        );
        let adding = ui::Group::new(L("When adding", "При добавлении"))
            .icon("square-plus")
            .about(L(
                "What happens when you open a .torrent file or a magnet link",
                "Что происходит, когда вы открываете .torrent или magnet-ссылку",
            ))
            .row(dialog)
            .row(paused)
            .row(top)
            .rows([stop, merge]);

        // ---- where the files go -----------------------------------------------------------
        let layout = self.adding_choice(
            "set-dl-layout",
            L("Torrent content layout", "Раскладка файлов"),
            L(
                "Original: a folder named after the torrent when it has several files. Create subfolder: for a single file too. Don't create: the files go straight into the download folder.",
                "Как в\u{a0}торренте: папка с\u{a0}именем раздачи, если в\u{a0}ней несколько файлов. Создать подпапку: и\u{a0}для одного файла. Без подпапки: файлы ложатся прямо в\u{a0}папку загрузок",
            ),
            &[
                (ContentLayout::Original, L("Original", "Как в\u{a0}торренте")),
                (ContentLayout::Subfolder, L("Create subfolder", "Создать подпапку")),
                (ContentLayout::NoSubfolder, L("Don't create", "Без подпапки")),
            ],
            a.content_layout,
            da.content_layout,
            |a, v| a.content_layout = v,
            p,
            cx,
        )
        .help(Term::Layout);
        let masks = self.masks_box(&a.excluded_names.join("\n"), window, cx);
        let focused = masks.focus_handle(cx).contains_focused(window, cx);
        let masks_row = ui::Row::new(
            "set-dl-masks",
            L("Files to skip", "Какие файлы пропускать"),
        )
        .hint(L(
            "One mask a line, such as *.txt: * stands for any text, ? for one character, [a-z] for a range. Such a file is not downloaded; the add dialog shows it unticked. Saved when you leave the box.",
            "По маске в строке, например *.txt: звёздочка заменяет любой текст, ? один символ, [a-z] диапазон. Такие файлы не скачиваются, в окне добавления они без галочки. Сохраняется, когда уходите из поля.",
        ))
        .keywords("mask masks маска маски")
        .help(Term::Masks)
        .wide()
        .control(
            ui::text_area(focused, false, p).child(
                Textarea::new(&masks)
                    .appearance(false)
                    .bordered(false)
                    .font_family(theme::font_mono())
                    .text(12., 18.)
                    .h(px(4. * f32::from(theme::fs(18.)) + 8.)),
            ),
        )
        .changed(
            a.excluded_names != da.excluded_names,
            cx.listener(|this, _, _, cx| this.save_adding(cx, |a| a.excluded_names.clear())),
        );
        let no_ext = self.adding_switch(
            "set-dl-noext",
            L("Skip files without an extension", "Пропускать файлы без расширения"),
            L("Such as README or LICENSE.", "Например, README или LICENSE"),
            |a| &mut a.exclude_no_extension,
            &a,
            p,
            window,
            cx,
        );
        let files = ui::Group::new(L("Layout and skipped files", "Раскладка и пропуск файлов"))
            .icon("folder-tree")
            .about(L(
                "Which folders to make and which files to skip",
                "Какие папки создавать и какие файлы пропускать",
            ))
            .row(layout)
            .rows([masks_row, no_ext]);

        // ---- automatic torrent management --------------------------------------------------
        let relocate = [
            (TmmChange::Relocate, L("Move the files", "Переносить файлы")),
            (TmmChange::Manual, L("Switch to manual", "Переводить в ручной")),
        ];
        let tmm = self.adding_choice(
            "set-dl-tmm",
            L("Default management mode", "Режим по умолчанию"),
            L(
                "Automatic: in its category's folder (else the download folder), and it moves with it. Manual: the files stay where you put them.",
                "Автоматический: в\u{a0}папке своей категории (или в\u{a0}папке загрузок), и\u{a0}переезжает вместе с\u{a0}ней. Ручной: файлы остаются, где вы их положили",
            ),
            &[
                (false, L("Manual", "Ручной")),
                (true, L("Automatic", "Автоматический")),
            ],
            a.auto_tmm,
            da.auto_tmm,
            |a, v| a.auto_tmm = v,
            p,
            cx,
        )
        .help(Term::Tmm);
        let cat_change = self.adding_choice(
            "set-dl-catchg",
            L("When a download's category changes", "Когда у\u{a0}загрузки сменилась категория"),
            L("For downloads in automatic mode. “Switch to manual” leaves the files where they are.", "Для загрузок в\u{a0}автоматическом режиме. «Переводить в\u{a0}ручной» оставляет файлы на месте"),
            &relocate,
            a.on_category_change,
            da.on_category_change,
            |a, v| a.on_category_change = v,
            p,
            cx,
        );
        let cat_dir = self.adding_choice(
            "set-dl-catdir",
            L("When a category's folder changes", "Когда сменилась папка категории"),
            L(
                "For its downloads in automatic mode.",
                "Для её загрузок в\u{a0}автоматическом режиме",
            ),
            &relocate,
            a.on_category_folder_change,
            da.on_category_folder_change,
            |a, v| a.on_category_folder_change = v,
            p,
            cx,
        );
        let save_dir = self.adding_choice(
            "set-dl-savedir",
            L("When the download folder changes", "Когда сменилась папка загрузок"),
            L(
                "For downloads in automatic mode whose category has no folder.",
                "Для загрузок в\u{a0}автоматическом режиме, если у\u{a0}категории нет своей папки",
            ),
            &relocate,
            a.on_save_path_change,
            da.on_save_path_change,
            |a, v| a.on_save_path_change = v,
            p,
            cx,
        );
        let management = ui::Group::new(L("Torrent management", "Управление раздачами"))
            .icon("folder-sync")
            .about(L(
                "Whether BoltTorrent moves a download into its category's folder by itself",
                "Может ли BoltTorrent сам переносить загрузку в папку её категории",
            ))
            .rows([tmm, cat_change, cat_dir, save_dir]);

        // ---- categories and watched folders -------------------------------------------------
        let categories = self.categories(&s.categories, p, window, cx).icon("tag").about(L(
            "Categories sort downloads into folders",
            "Категории раскладывают загрузки по папкам",
        ));
        let watched = self.watch_folders(app, s, p, window, cx).icon("folder-search").about(L(
            "BoltTorrent adds the .torrent files that turn up in these folders",
            "BoltTorrent сам добавляет .torrent, которые появляются в этих папках",
        ));

        // ---- copies and checks --------------------------------------------------------------
        let recheck = self.adding_switch(
            "set-dl-recheck",
            L(
                "Check every download again when it completes",
                "Перепроверять загрузку после завершения",
            ),
            L(
                "Reads the finished files again and compares every piece. Slow for big torrents.",
                "Ещё раз читает готовые файлы и сверяет каждый кусок. У\u{a0}больших раздач это долго",
            ),
            |a| &mut a.recheck_on_completion,
            &a,
            p,
            window,
            cx,
        )
        .help(Term::Recheck);
        let copy_added = self.adding_folder(
            "set-dl-copy",
            L(
                "Copy .torrent files of added torrents to",
                "Копировать .torrent добавленных раздач в",
            ),
            L(
                "Copies are named after the torrent and never replace a file.",
                "Копии называются по раздаче и не заменяют файлы",
            ),
            L(
                "Off. Copies are named after the torrent and never replace a file.",
                "Выключено. Копии называются по раздаче и не заменяют файлы",
            ),
            a.copy_torrents_to.as_deref(),
            |a, v| a.copy_torrents_to = v,
            p,
            cx,
        );
        let copy_done = self.adding_folder(
            "set-dl-copydone",
            L(
                "Copy .torrent files of finished downloads to",
                "Копировать .torrent готовых загрузок в",
            ),
            L(
                "A copy is made once a download is finished.",
                "Копия ложится, когда загрузка готова",
            ),
            L("Off.", "Выключено"),
            a.copy_finished_to.as_deref(),
            |a, v| a.copy_finished_to = v,
            p,
            cx,
        );
        let motw = self.motw_row(s, p, window, cx);
        let copies = ui::Group::new(L("Copies and checks", "Копии и проверки"))
            .icon("copy-check")
            .about(L(
                "A check after downloading, copies of .torrent files and the mark for Windows",
                "Проверка после загрузки, копии файлов .torrent и пометка для Windows",
            ))
            .rows([recheck, copy_added, copy_done])
            // Nothing on Linux reads such a mark.
            .rows((!cfg!(target_os = "linux")).then_some(motw));

        // ---- removing ------------------------------------------------------------------------
        let remove = self.adding_choice(
            "set-dl-remove",
            L("Where deleted files go", "Куда уходят удалённые файлы"),
            L(
                "Files in the Recycle Bin can be restored. If one doesn't fit there, Windows asks before deleting it; at a share limit or from the Web UI it stays.",
                "Из корзины файлы можно вернуть. Если файл туда не\u{a0}помещается, Windows спросит, удалять ли его, а\u{a0}по пределу раздачи и\u{a0}из Web\u{a0}UI он останется",
            ),
            &[
                (RemoveMode::RecycleBin, L("To the Recycle Bin", "В\u{a0}корзину")),
                (RemoveMode::Delete, L("Permanently, at once", "Сразу насовсем")),
            ],
            a.remove_mode,
            da.remove_mode,
            |a, v| a.remove_mode = v,
            p,
            cx,
        );
        let removing = ui::Group::new(L("Removing", "Удаление"))
            .icon("eraser")
            .about(L(
                "What “Delete the files too” does. Only a download's own files go",
                "Что делает галочка «Удалить и файлы». Посторонние файлы в папке она не трогает",
            ))
            .row(remove);

        // By how often people need them: folders, adding and categories first; the
        // automatic management last.
        div()
            .col()
            .child(storage.build(p))
            .child(finish.build(p))
            .child(adding.build(p))
            .child(categories.build(p))
            .child(watched.build(p))
            .child(files.build(p))
            .child(unfinished.build(p))
            .child(copies.build(p))
            .child(removing.build(p))
            .child(management.build(p))
    }
}
