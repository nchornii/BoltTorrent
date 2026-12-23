//! General («Общие»): a link to «Оформление» (the window's look and theme live there only),
//! language, times left, the data folder; startup and the tray; updates (`updates.rs`); power; confirmations; the window
//! (speeds in its title, the lock); how the session starts; file associations. In the groups and
//! rows of «Группы», with the changed marks against what a new install has. «Подтверждения» and
//! «Окно» are two groups since round 13 (they were one, «Подтверждения и окно»).

use std::{rc::Rc, sync::LazyLock};

use gpui_kit::{
    Context, Div, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{Load, SettingsView, defaults, help::Term, ui};
use crate::views::after::After as _;
use crate::theme::Words as _;
use crate::{
    api::{AppSettings, Associations, EngineBehaviour, EngineSettings},
    i18n::{L, Lf, Lang, lang},
    model::SettingsSection,
    theme::Palette,
    views::dialogs::{OnPick, select, settings_file},
};

/// The window's settings of a new install, as the services fill them in (they have no
/// `Default`; `defaults.rs` reads them the same way).
fn fresh() -> &'static bolttorrent_services::AppSettings {
    static F: LazyLock<bolttorrent_services::AppSettings> = LazyLock::new(|| {
        serde_json::from_value(serde_json::json!({
            "theme": "",
            "after_done": "nothing",
            "download_dir": "",
            "interface": "",
            "config_path": "",
            "data_dir": "",
        }))
        .expect("the services fill in the rest")
    });
    &F
}

type AppFlag = fn(&mut AppSettings) -> &mut bool;
type EngineFlag = fn(&mut EngineBehaviour) -> &mut bool;

impl SettingsView {
    pub(super) fn general(
        &mut self,
        app: &AppSettings,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let d = fresh();
        let wb = &app.behaviour;
        let wd = &d.behaviour;

        // ---- Interface
        let look = ui::Row::new("set-go-appearance", L("Appearance", "Оформление"))
            .hint(L(
                "Window look, theme, accent, fonts and text size",
                "Вид окна, тема, акцент, шрифты и размер текста",
            ))
            .keywords("theme look tablo classic dark light тема вид табло классика тёмная светлая")
            .control(ui::chevron(p))
            .link()
            .on_click(
                cx.listener(|this, _, window, cx| this.go(SettingsSection::Appearance, window, cx)),
            );
        // Each language is named in itself, so whoever got lost in another one finds theirs.
        let langs = Lang::all();
        let named = |l: &Lang| match l.done() {
            100.. => l.name().to_owned(),
            done => format!("{} · {done}{}", l.name(), crate::format::percent_sign()),
        };
        let names: Vec<String> = langs.iter().map(named).collect();
        let chosen = langs.iter().position(|l| *l == lang()).unwrap_or(0);
        let pick: OnPick<Self> = Rc::new(move |this: &mut Self, i, _, cx| {
            if let Some(l) = langs.get(i) {
                this.pick_lang(*l, cx);
            }
        });
        let open_menu = self.menus.open == Some("set-lang");
        let list = select("set-lang", &names, chosen, 30., p, window, cx, |this: &mut Self| &mut this.menus, pick, open_menu);
        let language = ui::Row::new("set-lang-row", L("Language", "Язык"))
            .keywords("language english russian translation язык английский русский перевод")
            .control(list);
        let translate = ui::Row::new("set-translate-row", L("Your own translation", "Свой перевод"))
            .hint(L(
                "A file in this folder appears in the list above. Saved again, it is read as soon as you come back to this window.",
                "Файл из\u{a0}этой папки появится в\u{a0}списке выше. Сохраните его снова, и\u{a0}он перечитается, как только вы вернётесь в\u{a0}это окно",
            ))
            .keywords("translate translation language po poedit contribute перевод перевести переводчик язык добавить свой")
            .control(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        ui::button("set-translate-how", Some("book-open"), L("How to translate", "Как перевести"), p)
                            .on_click(|_, _, cx| {
                                cx.open_url(&format!("{}/tree/main/languages", bolttorrent_services::update::REPOSITORY));
                            }),
                    )
                    .child(
                        ui::button("set-translate-folder", Some("folder-open"), L("Open the folder", "Открыть папку"), p)
                            .on_click(cx.listener(|this, _, _, cx| this.open_own_languages(cx))),
                    ),
            );
        let eta = self.app_switch(
            "set-eta-seconds",
            app.eta_seconds,
            d.eta_seconds,
            L(
                "Seconds in time left",
                "Секунды в\u{a0}оставшемся времени",
            ),
            L(
                "“1 min 20 s” instead of “1 min” in the lists and details.",
                "«1 мин 20 с» вместо «1 мин» в\u{a0}списках и подробностях",
            ),
            |a| &mut a.eta_seconds,
            p,
            window,
            cx,
        );
        let data_dir = app.data_dir.clone();
        let data = ui::Row::new("set-data-row", L("BoltTorrent's data folder", "Папка данных BoltTorrent"))
            .hint(Lf!(
                "The torrent list, event log, daily history and .torrent copies\n{data_dir}",
                "Список раздач, журнал событий, история по дням и\u{a0}копии .torrent\n{data_dir}",
                data_dir = app.data_dir,
            ))
            .keywords("folder data папка")
            .control(
                ui::button("set-data-dir", Some("folder-open"), L("Open", "Открыть"), p).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let dir = data_dir.clone();
                        this.call(
                            L("Couldn't open the folder", "Не удалось открыть папку"),
                            cx,
                            move |b| b.reveal(&dir),
                        );
                    }),
                ),
            );
        let interface = ui::Group::new(L("Interface", "Интерфейс"))
            .icon("languages")
            .about(L(
                "The language and the window's look",
                "Язык и вид окна",
            ))
            .rows([language, look, eta, translate]);

        // ---- Startup and the tray
        // A Linux desktop may have nothing that shows the icon: GNOME by itself does not.
        let no_icon = app.tray && crate::tray::nobody_shows_it(cx);
        let tray_text = if app.tray && !no_icon {
            L(
                "Only the tray icon shows; click it to open the window.",
                "Виден только значок в\u{a0}трее; щелчок по нему открывает окно",
            )
        } else {
            L(
                "The window starts minimized to the taskbar.",
                "Окно открывается свёрнутым на панель задач",
            )
        };
        let startup = ui::Group::new(L("Startup and tray", "Запуск и трей"))
            .icon("sunrise")
            .about(L(
                "What happens when you sign in to Windows and when you close the window",
                "Что происходит при входе в Windows и когда вы закрываете окно",
            ))
            .row(self.app_switch(
                "set-tray",
                app.tray,
                d.tray,
                L("Close to the tray", "Закрывать в\u{a0}трей"),
                if no_icon {
                    L(
                        "Nothing on this desktop shows tray icons, so the close button minimizes the window. If windows can't be minimized here, BoltTorrent quits. On GNOME the extension “AppIndicator and KStatusNotifierItem Support” shows the icons.",
                        "На этом рабочем столе значки в\u{a0}трее никто не\u{a0}показывает, поэтому кнопка закрытия сворачивает окно. Если окна здесь не\u{a0}сворачиваются, BoltTorrent закрывается. В\u{a0}GNOME значки показывает расширение «AppIndicator and KStatusNotifierItem Support»",
                    )
                } else {
                    L(
                        "The close button hides the window and BoltTorrent keeps seeding and downloading. Quit from the tray icon's menu.",
                        "Кнопка закрытия прячет окно, а BoltTorrent продолжает раздавать и качать. Выйти можно в меню значка в трее",
                    )
                },
                |a| &mut a.tray,
                p,
                window,
                cx,
            ))
            .row(self.app_switch(
                "set-autostart",
                app.start_with_windows,
                d.start_with_windows,
                L("Start with Windows", "Запускать вместе с\u{a0}Windows"),
                if self.air_on(cx) {
                    L(
                        "Seeding through the VPN starts once its adapter is up.",
                        "Раздача через VPN начнётся, как только появится его адаптер",
                    )
                } else {
                    ""
                },
                |a| &mut a.start_with_windows,
                p,
                window,
                cx,
            ))
            .row(self.app_switch(
                "set-minimized",
                app.start_minimized,
                d.start_minimized,
                L("Start minimized", "Запускать свёрнутым"),
                tray_text,
                |a| &mut a.start_minimized,
                p,
                window,
                cx,
            ))
            .row(self.engine_switch(
                "set-start-paused",
                s.behaviour.start_paused,
                defaults::engine().behaviour.start_paused,
                L("Start with all torrents paused", "Запускаться с\u{a0}раздачами на паузе"),
                L(
                    "Nothing runs until you choose “Resume the session” in the command palette (Ctrl+P) or untick Edit → Pause the session in Classic.",
                    "Ничего не\u{a0}пойдёт, пока вы не\u{a0}выберете «Продолжить сессию» в\u{a0}палитре команд (Ctrl+P) или в\u{a0}Классике не\u{a0}снимете отметку «Правка → Приостановить сессию»",
                ),
                |b| &mut b.start_paused,
                p,
                window,
                cx,
            ));

        // ---- Power
        let power = ui::Group::new(L("Sleep", "Сон компьютера"))
            .icon("bed")
            .about(L(
                "Keeps the computer awake in the middle of a transfer. The screen can still turn off",
                "Не даёт компьютеру уснуть посреди загрузки или отдачи. Экран при этом может гаснуть",
            ))
            .row(self.app_switch(
                "set-keep-awake",
                app.keep_awake,
                d.keep_awake,
                L(
                    "Prevent sleep while downloading",
                    "Запрещать сон, пока идут загрузки",
                ),
                "",
                |a| &mut a.keep_awake,
                p,
                window,
                cx,
            ))
            .row(self.app_switch(
                "set-awake-seeding",
                wb.keep_awake_seeding,
                wd.keep_awake_seeding,
                L(
                    "Prevent sleep while seeding",
                    "Запрещать сон, пока идёт отдача",
                ),
                "",
                |a| &mut a.behaviour.keep_awake_seeding,
                p,
                window,
                cx,
            ));

        // ---- Confirmations
        let confirm = ui::Group::new(L("Confirmations", "Подтверждения"))
            .icon("message-circle-question")
            .about(L(
                "When BoltTorrent asks before it acts",
                "Когда BoltTorrent переспрашивает перед действием",
            ))
            .row(self.app_switch(
                "set-confirm-remove",
                wb.confirm_remove,
                wd.confirm_remove,
                L("Ask before removing torrents", "Спрашивать перед удалением"),
                L(
                    "Off: Del takes torrents off the list at once and keeps their files.",
                    "Выключено: Del сразу убирает раздачи из списка, файлы остаются",
                ),
                |a| &mut a.behaviour.confirm_remove,
                p,
                window,
                cx,
            ))
            .row(self.app_switch(
                "set-confirm-exit",
                wb.confirm_exit,
                wd.confirm_exit,
                L(
                    "Ask before quitting",
                    "Спрашивать перед выходом",
                ),
                L(
                    "Only while something downloads or seeds.",
                    "Только когда что-то качается или раздаётся",
                ),
                |a| &mut a.behaviour.confirm_exit,
                p,
                window,
                cx,
            ))
            .row(self.app_switch(
                "set-confirm-recheck",
                wb.confirm_recheck,
                wd.confirm_recheck,
                L(
                    "Ask before checking files again",
                    "Спрашивать перед перепроверкой",
                ),
                L(
                    "A recheck reads every file again, and the download waits meanwhile.",
                    "Она заново читает все файлы раздачи, а\u{a0}загрузка на это время встаёт",
                ),
                |a| &mut a.behaviour.confirm_recheck,
                p,
                window,
                cx,
            ));

        // ---- The window
        let window_group = ui::Group::new(L("Window", "Окно"))
            .icon("app-window")
            .about(L(
                "What the title bar shows and how to lock the window with a password",
                "Что видно в заголовке и как запереть окно паролем",
            ))
            .row(self.app_switch(
                "set-speed-title",
                wb.speed_in_title,
                wd.speed_in_title,
                L("Speeds in the title bar", "Скорость в\u{a0}заголовке окна"),
                L(
                    "On the taskbar button too.",
                    "И\u{a0}на кнопке в\u{a0}панели задач",
                ),
                |a| &mut a.behaviour.speed_in_title,
                p,
                window,
                cx,
            ))
            .row(self.lock_row(app, p, window, cx));

        // ---- File associations
        let default_apps = ui::Row::new(
            "set-default-apps-row",
            L("Windows default apps", "Приложения по умолчанию в\u{a0}Windows"),
        )
        .hint(L(
            "If the switches above don't stick, make BoltTorrent the default in Windows Settings.",
            "Если переключатели выше не сработали: назначить BoltTorrent вручную в\u{a0}параметрах Windows",
        ))
        .control(
            ui::button(
                "set-default-apps",
                Some("external-link"),
                L("Open", "Открыть"),
                p,
            )
            .on_click(cx.listener(|_, _, _, cx| cx.open_url("ms-settings:defaultapps"))),
        );
        let files = ui::Group::new(L("File associations", "Связь с\u{a0}файлами"))
            .icon("file-input")
            .about(L(
                "Whether .torrent files and magnet links open in BoltTorrent",
                "Открываются ли .torrent и magnet-ссылки в BoltTorrent",
            ))
            .rows(self.associations(p, window, cx))
            // Only Windows has such a page: elsewhere the switches above are all there is.
            .rows(cfg!(windows).then_some(default_apps));

        // ---- Moving in, a copy to keep, starting over
        let words = "backup restore copy transfer move computer резервная копия перенос сохранить восстановить другой компьютер";
        let moving = ui::Group::new(L("Moving and backup", "Перенос и копия"))
            .icon("save")
            .about(L(
                "Torrents from qBittorrent, a copy of your settings, and the folder it is all kept in",
                "Раздачи из qBittorrent, копия настроек и папка, где всё это хранится",
            ))
            .rows(self.qb_row(p, cx))
            .row(
                ui::Row::new("set-export-row", L("Export settings", "Экспорт настроек"))
                    .hint(L(
                        "Settings, categories, tags, RSS and the schedule in one file. The torrent list can go in too.",
                        "Настройки, категории, метки, RSS и\u{a0}расписание в\u{a0}одном файле. Можно добавить и\u{a0}список раздач",
                    ))
                    .keywords(words)
                    .control(
                        ui::button("set-export", None, L("Export settings…", "Экспорт настроек…"), p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                settings_file::open_export(&this.model, cx);
                            })),
                    ),
            )
            .row(
                ui::Row::new("set-import-row", L("Import settings", "Импорт настроек"))
                    .hint(L(
                        "You see what will change and choose what to take before anything happens.",
                        "Сначала покажет, что изменится, и\u{a0}даст выбрать, что взять",
                    ))
                    .keywords(words)
                    .control(
                        ui::button("set-import", None, L("Import settings…", "Импорт настроек…"), p)
                            .on_click(cx.listener(|this, _, _, cx| {
                                settings_file::pick_import(this.model.clone(), cx);
                            })),
                    ),
            )
            .row(
                ui::Row::new("set-reset-row", L("Reset settings", "Сбросить настройки"))
                    .hint(L(
                        "A list of what you changed: put back one setting or all of them.",
                        "Список того, что вы поменяли: вернуть можно одну настройку или все сразу",
                    ))
                    .control(
                        ui::button("set-reset-open", None, L("Show changes", "Показать изменения"), p)
                            .on_click(cx.listener(|this, _, window, cx| this.open_changed_view(window, cx))),
                    ),
            )
            .row(data);

        div()
            .col()
            .child(interface.build(p))
            .child(startup.build(p))
            .child(self.updates(app, p, cx).build(p))
            .child(files.build(p))
            .child(confirm.build(p))
            .child(window_group.build(p))
            .child(power.build(p))
            .child(moving.build(p))
    }

    /// An on/off setting of the window's settings: the whole row switches it; changed against
    /// `default` (what a new install has).
    #[allow(clippy::too_many_arguments)]
    fn app_switch(
        &mut self,
        id: &'static str,
        on: bool,
        default: bool,
        title: &'static str,
        hint: &'static str,
        flag: AppFlag,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        ui::switch_row(id, on, title, p, window, cx)
            .hint(hint)
            .flips(on, default, cx, move |this, cx, to| this.edit_app(cx, |a| to(flag(a))))
    }

    /// Whether Windows is told that a download came from the internet; it stands with what is
    /// done to finished files (Downloads).
    pub(super) fn motw_row(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        self.engine_switch(
            "set-motw",
            s.behaviour.mark_of_the_web,
            defaults::engine().behaviour.mark_of_the_web,
            L(
                "Mark downloads as from the internet",
                "Помечать скачанное как полученное из интернета",
            ),
            L(
                "Windows and Office then warn before opening such files (SmartScreen, Protected View).",
                "Тогда Windows и Office предупредят перед открытием таких файлов (SmartScreen, защищённый просмотр)",
            ),
            |b| &mut b.mark_of_the_web,
            p,
            window,
            cx,
        )
        .help(Term::Motw)
    }

    /// An on/off setting of the engine's behaviour, as `app_switch`.
    #[allow(clippy::too_many_arguments)]
    fn engine_switch(
        &mut self,
        id: &'static str,
        on: bool,
        default: bool,
        title: &'static str,
        hint: &'static str,
        flag: EngineFlag,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        ui::switch_row(id, on, title, p, window, cx)
            .hint(hint)
            .flips(on, default, cx, move |this, cx, to| this.edit_engine_behaviour(cx, |b| to(flag(b))))
    }

    /// The folder of the user's own translations; made now, if nobody needed it before.
    fn open_own_languages(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = crate::i18n::own_folder() else { return };
        let _ = std::fs::create_dir_all(folder);
        let folder = folder.to_string_lossy().into_owned();
        self.call(L("Couldn't open the folder", "Не удалось открыть папку"), cx, move |b| b.reveal(&folder));
    }

    /// The window's language; «Отменить» brings the old one back.
    fn pick_lang(&mut self, l: Lang, cx: &mut Context<Self>) {
        let old = lang();
        if l == old {
            return;
        }
        self.model.update(cx, |m, cx| m.set_lang(l, cx));
        self.saved(
            move |this, cx| this.model.update(cx, |m, cx| m.set_lang(old, cx)),
            cx,
        );
    }

    pub(super) fn load_associations(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.assoc, Some(Load::Ready(_))) {
            self.assoc = Some(Load::Loading);
        }
        let gen_ = self.load_gen;
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().associations();
            m.act(
                L(
                    "Couldn't read the file associations",
                    "Не удалось прочитать связи с файлами",
                ),
                call,
                cx,
            )
        });
        cx.after(task, move |this, got, cx| {
            if this.load_gen != gen_ {
                return;
            }
            this.assoc = Some(match got {
                Some(a) => Load::Ready(a),
                None => Load::Failed,
            });
            cx.notify();
        });
    }

    /// `FileAssociations`: two switches, shown at once and put back if Windows refuses; while
    /// Windows is asked, or when it would not say, one row that tells so.
    fn associations(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let title = L(
            "Open .torrent files and magnet links in BoltTorrent",
            "Открывать .torrent и magnet-ссылки в\u{a0}BoltTorrent",
        );
        let a = match &self.assoc {
            Some(Load::Ready(a)) => *a,
            Some(Load::Failed) => {
                return vec![
                    ui::Row::new("set-assoc-failed", title)
                        .error(Some(L(
                            "Couldn't ask Windows which files open in BoltTorrent.",
                            "Не удалось узнать у Windows, какие файлы открывает BoltTorrent.",
                        )))
                        .control(
                            ui::button(
                                "set-assoc-retry",
                                Some("rotate-ccw"),
                                L("Try again", "Повторить"),
                                p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.load_gen += 1;
                                this.load_associations(cx);
                            })),
                        ),
                ];
            }
            _ => {
                return vec![
                    ui::Row::new("set-assoc-wait", title)
                        .hint(L("Asking Windows…", "Спрашиваем Windows…")),
                ];
            }
        };
        let rows: [(&str, bool, &str, &str, bool); 2] = [
            (
                "set-assoc-torrent",
                a.torrent,
                L(
                    "Open .torrent files in BoltTorrent",
                    "Открывать .torrent в\u{a0}BoltTorrent",
                ),
                "",
                true,
            ),
            (
                "set-assoc-magnet",
                a.magnet,
                L(
                    "Open magnet links in BoltTorrent",
                    "Открывать magnet-ссылки в\u{a0}BoltTorrent",
                ),
                "",
                false,
            ),
        ];
        rows.into_iter()
            .map(|(id, on, title, text, torrent)| {
                ui::switch_row(id, on, title, p, window, cx)
                    .hint(text)
                    .keywords("association default app ассоциация по умолчанию")
                    .when(!torrent, |r| r.help(Term::Magnet))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let next = if torrent {
                            Associations {
                                torrent: !a.torrent,
                                ..a
                            }
                        } else {
                            Associations {
                                magnet: !a.magnet,
                                ..a
                            }
                        };
                        this.put_associations(a, next, cx);
                    }))
            })
            .collect()
    }

    /// Asks Windows for `next`; «Отменить» asks it for `prev` again.
    fn put_associations(&mut self, prev: Associations, next: Associations, cx: &mut Context<Self>) {
        self.assoc = Some(Load::Ready(next));
        cx.notify();
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().set_associations(next);
            m.act(
                L(
                    "Couldn't change the file associations",
                    "Не удалось изменить связи с файлами",
                ),
                call,
                cx,
            )
        });
        let this = cx.weak_entity();
        let mut app = cx.to_async();
        self.saved_when(
            async move {
                let ok = task.await.is_some();
                if !ok {
                    let _ = this.update(&mut app, |this, cx| {
                        this.assoc = Some(Load::Ready(prev));
                        cx.notify();
                    });
                }
                ok
            },
            move |this, cx| this.put_associations(next, prev, cx),
            cx,
        );
    }
}
