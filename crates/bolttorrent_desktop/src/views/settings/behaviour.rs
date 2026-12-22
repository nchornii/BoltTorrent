//! qBittorrent's Options → Behaviour, as far as it is not elsewhere already: the questions
//! before removing and quitting, the lock and its password, the speeds in the title, sleep
//! while seeding, the session started paused, Mark-of-the-Web, Windows' default apps; and the
//! log file of Log. The tray, starting minimized and the status bar keep their places
//! (Windows, Layout): this page links to them. The number and text boxes of this page and of
//! Advanced are owned here (`owns`, `value`, `spec`, `save`). The engine's Behaviour options
//! are saved by `edit_engine_behaviour` (the toast's «Отменить» puts them back).

use std::rc::Rc;

use gpui_kit::{
    Context, Focusable as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};
use bolttorrent_services::log_file::{AgeUnit, LogFileSettings};

use super::{Key, Num, SettingsView, carry, defaults, fmt_num, tr, ui};
use crate::{
    api::{AppSettings, EngineBehaviour, EngineSettings},
    i18n::{L, Lang, lang, plural},
    model::ToastTone,
    theme::Palette,
    views::dialogs::{OnPick, select},
};

/// The number boxes of this page and of Advanced.
pub(super) fn owns(key: Key) -> bool {
    matches!(
        key,
        Key::ConnTimeout
            | Key::RwTimeout
            | Key::RefreshMs
            | Key::ShutdownSecs
            | Key::LogBackupKib
            | Key::LogKeep
            | Key::MaxChecking
            | Key::ReadCacheMib
            | Key::LongestReadKib
    )
}

/// The saved value behind one of them.
pub(super) fn value(key: Key, s: &EngineSettings, app: &AppSettings) -> Option<u32> {
    let secs = |v: Option<u64>| v.map(|v| v.min(u64::from(u32::MAX)) as u32);
    match key {
        Key::ConnTimeout => secs(s.behaviour.peer_connect_timeout_secs),
        Key::RwTimeout => secs(s.behaviour.peer_read_write_timeout_secs),
        Key::RefreshMs => Some(app.behaviour.refresh_ms),
        Key::ShutdownSecs => app.behaviour.shutdown_timeout_secs,
        Key::LogBackupKib => Some(app.behaviour.log_file.backup_kib),
        Key::LogKeep => Some(app.behaviour.log_file.keep),
        Key::MaxChecking => Some(s.behaviour.max_checking),
        Key::ReadCacheMib => Some(s.behaviour.read_cache_mib),
        Key::LongestReadKib => Some(s.behaviour.longest_read_kib),
        _ => None,
    }
}

/// (min, max, what to say outside the range).
pub(super) fn spec(key: Key) -> (u32, u32, String) {
    let range = |min: u32, max: u32, empty: (&str, &str)| {
        (
            min,
            max,
            tr(
                format!(
                    "Enter a whole number from {} to {}, or leave it empty {}.",
                    fmt_num(min.into()),
                    fmt_num(max.into()),
                    empty.0
                ),
                format!(
                    "Целое число от {} до {}, или пусто\u{a0}— {}",
                    fmt_num(min.into()),
                    fmt_num(max.into()),
                    empty.1
                ),
            ),
        )
    };
    let default = ("for the default", "по умолчанию");
    match key {
        Key::ConnTimeout | Key::RwTimeout => range(1, 3600, default),
        Key::RefreshMs => range(500, 60_000, default),
        Key::ShutdownSecs => range(
            1,
            3600,
            ("to wait as long as it takes", "ждать сколько нужно"),
        ),
        Key::LogBackupKib => range(1, 1024 * 1024, default),
        Key::LogKeep => range(1, 365, default),
        Key::MaxChecking => range(1, bolttorrent_core::behaviour::MAX_CHECKING, default),
        Key::ReadCacheMib => range(1, bolttorrent_core::behaviour::MAX_READ_CACHE_MIB, default),
        Key::LongestReadKib => {
            let kib = bolttorrent_core::behaviour::LONGEST_READ_KIB;
            range(*kib.start(), *kib.end(), default)
        }
        _ => (0, 0, String::new()),
    }
}

impl SettingsView {
    /// Saves one of this module's number boxes (empty: the default).
    pub(super) fn save_behaviour_number(
        &mut self,
        key: Key,
        v: Option<u32>,
        cx: &mut Context<Self>,
    ) {
        match key {
            Key::ConnTimeout => {
                self.edit_engine_behaviour(cx, |b| b.peer_connect_timeout_secs = v.map(u64::from))
            }
            Key::RwTimeout => self
                .edit_engine_behaviour(cx, |b| b.peer_read_write_timeout_secs = v.map(u64::from)),
            Key::RefreshMs => self.edit_app(cx, |a| {
                a.behaviour.refresh_ms =
                    v.unwrap_or(bolttorrent_services::behaviour::DEFAULT_REFRESH_MS)
            }),
            Key::ShutdownSecs => self.edit_app(cx, |a| a.behaviour.shutdown_timeout_secs = v),
            Key::LogBackupKib => self.edit_app(cx, |a| {
                a.behaviour.log_file.backup_kib = v.unwrap_or(65);
            }),
            Key::LogKeep => self.edit_app(cx, |a| a.behaviour.log_file.keep = v.unwrap_or(1)),
            Key::MaxChecking => self.edit_engine_behaviour(cx, |b| {
                b.max_checking = v.unwrap_or(EngineBehaviour::default().max_checking)
            }),
            Key::ReadCacheMib => self.edit_engine_behaviour(cx, |b| {
                b.read_cache_mib = v.unwrap_or(EngineBehaviour::default().read_cache_mib)
            }),
            Key::LongestReadKib => self.edit_engine_behaviour(cx, |b| {
                b.longest_read_kib = v.unwrap_or(EngineBehaviour::default().longest_read_kib)
            }),
            _ => {}
        }
    }

    /// The engine's Behaviour options as they are now, with some changed («Отменить» in the
    /// toast puts the fields that changed back).
    pub(super) fn edit_engine_behaviour(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut EngineBehaviour),
    ) {
        let Some(s) = self.engine(cx) else { return };
        let mut b = s.behaviour.clone();
        edit(&mut b);
        if b == s.behaviour {
            return;
        }
        self.send_engine_behaviour(s.behaviour, b, cx);
    }

    /// Sends `new` over `old`, and offers to take it back. (Apart from `edit_engine_behaviour`:
    /// a closure made in a generic fn would make the next call generic again.)
    fn send_engine_behaviour(
        &mut self,
        old: EngineBehaviour,
        new: EngineBehaviour,
        cx: &mut Context<Self>,
    ) {
        let (next, shown) = (new.clone(), new.clone());
        self.change_engine(
            L(
                "Couldn't save the settings",
                "Не удалось сохранить настройки",
            ),
            cx,
            move |s| s.behaviour = shown.clone(),
            move |bk| bk.set_engine_behaviour(next),
            move |this, cx| this.edit_engine_behaviour(cx, move |b| *b = carry(b, &new, &old)),
        );
    }

    /// The DHT nodes box (Advanced): one `host:port` a line or comma; empty: the built-in ones.
    pub(super) fn commit_dht_nodes(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        let nodes = match super::dht_nodes(&self.text_of(Key::DhtNodes, cx)) {
            Ok(nodes) => nodes,
            Err(e) => {
                self.set_error(Key::DhtNodes, Some(e), cx);
                return;
            }
        };
        self.set_error(Key::DhtNodes, None, cx);
        if nodes != s.behaviour.dht_bootstrap {
            self.edit_engine_behaviour(cx, move |b| b.dht_bootstrap = nodes);
        }
    }

    /// Enter in the password box: the lock's new password (its hash is kept, not the text).
    pub(super) fn commit_lock_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.text_of(Key::LockPw, cx);
        if typed.chars().count() < 4 {
            self.set_error(
                Key::LockPw,
                Some(L("Use at least 4 characters.", "Нужно хотя бы 4 символа.").to_owned()),
                cx,
            );
            return;
        }
        let hash = bolttorrent_services::behaviour::hash_password(&typed);
        self.reset(Key::LockPw, String::new(), window, cx);
        self.edit_app(cx, move |a| a.behaviour.lock_hash = Some(hash));
        self.model.update(cx, |m, cx| {
            m.toast(
                L(
                    "Password set. Ctrl+Alt+L locks the window.",
                    "Пароль задан. Ctrl+Alt+L блокирует окно.",
                )
                .to_owned(),
                ToastTone::Ok,
                None,
                None,
                cx,
            )
        });
    }

    /// Lock password row (General → Window): a password box (Enter saves its
    /// hash) and, while one is set, «Убрать».
    pub(super) fn lock_row(
        &mut self,
        app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let b = &app.behaviour;
        let has = b.lock_hash.is_some();
        let placeholder = if has {
            L("New password", "Новый пароль")
        } else {
            L("Password", "Пароль")
        };
        if !self.fields.contains_key(&Key::LockPw) {
            // Made once, as a password box.
            let state = self.field(Key::LockPw, None, placeholder, window, cx);
            state.update(cx, |s, cx| s.set_masked(true, window, cx));
        }
        let state = self.field(Key::LockPw, None, placeholder, window, cx);
        let focus = gpui_kit::Focusable::focus_handle(state.read(cx), cx);
        let focused = focus.is_focused(window);
        let error = self.fields.get(&Key::LockPw).and_then(|f| f.error.clone());
        let title = L("Lock password", "Пароль блокировки");
        self.titles.insert(Key::LockPw, title.into());
        let hint = if has {
            L(
                "Set. Ctrl+Alt+L or Tools → Lock BoltTorrent covers the window until the password is typed. Enter saves a new one.",
                "Задан. Ctrl+Alt+L или «Инструменты → Заблокировать BoltTorrent» закрывает окно, пока не введён пароль. Enter сохраняет новый.",
            )
        } else {
            L(
                "Ctrl+Alt+L covers the window until the password is typed. Type one and press Enter. Only its hash is kept.",
                "Ctrl+Alt+L закрывает окно, пока не введён пароль. Задайте пароль и нажмите Enter. Хранится только его хеш.",
            )
        };
        let mut control = div().flex().items_center().gap(px(6.)).child(ui::text_box(
            &state,
            focus.clone(),
            focused,
            error.is_some(),
            Some(180.),
            p,
        ));
        if has {
            control = control.child(
                ui::button("set-lock-clear", None, L("Remove", "Убрать"), p).on_click(cx.listener(
                    |this, _, _, cx| this.edit_app(cx, |a| a.behaviour.lock_hash = None),
                )),
            );
        }
        ui::Row::new("set-lock-row", title)
            .hint(hint)
            .error(error)
            .keywords("lock password блокировка пароль")
            .focus_on_label(focus)
            .control(control)
    }

    /// Log → "Log file": qBittorrent's file with its backups and their age, as the rows of
    /// «Файл журнала» on Advanced (dimmed while the file is off).
    pub(super) fn log_file(
        &mut self,
        app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let lf = app.behaviour.log_file.clone();
        let d = defaults::window().behaviour.log_file.clone();
        let on = lf.enabled;
        let dir = lf.dir(std::path::Path::new(&app.data_dir));
        let file = dir.join(bolttorrent_services::log_file::FILE_NAME);

        let enabled = ui::switch_row(
            "set-log-file",
            on,
            L("Write the log to a file", "Записывать журнал в\u{a0}файл"),
            p,
            window,
            cx,
        )
        .hint(file.display().to_string())
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_app(cx, |a| {
                a.behaviour.log_file.enabled = !a.behaviour.log_file.enabled
            })
        }))
        .changed(
            on != d.enabled,
            cx.listener(move |this, _, _, cx| {
                this.edit_app(cx, move |a| a.behaviour.log_file.enabled = d.enabled)
            }),
        );

        // ---- where it goes: its own folder or the data folder's «logs» ---------------------
        let dir_s = dir.display().to_string();
        let custom = lf.folder.is_some();
        let browse: ui::OnClick = Box::new(cx.listener(|this, _, _, cx| {
            this.pick_path(true, cx, |this, f, cx| {
                this.edit_app(cx, move |a| a.behaviour.log_file.folder = Some(f))
            })
        }));
        let reveal: ui::OnClick = Box::new(cx.listener({
            let dir = dir_s.clone();
            move |this, _, _, cx| {
                let dir = dir.clone();
                this.call(
                    L("Couldn't open the folder", "Не удалось открыть папку"),
                    cx,
                    move |b| b.reveal(&dir),
                );
            }
        }));
        let folder = ui::Row::new("set-log-dir", L("Log folder", "Папка журнала"))
            .hint(if custom {
                L(
                    "A folder of your own. «Reset to default» puts the log back into the data folder.",
                    "Своя папка. «Вернуть как было» вернёт журнал в\u{a0}папку данных",
                )
            } else {
                L(
                    "The «logs» folder in the data folder.",
                    "Папка «logs» в\u{a0}папке данных",
                )
            })
            .control(ui::folder_control_open("set-log-dir", &dir_s, browse, reveal, p))
            .sub(on)
            .changed(
                custom,
                cx.listener(|this, _, _, cx| {
                    this.edit_app(cx, |a| a.behaviour.log_file.folder = None)
                }),
            );

        // ---- a new file past a size ---------------------------------------------------------
        let backup = ui::switch_row(
            "set-log-backup",
            lf.backup,
            L(
                "Start a new file past a size",
                "Начинать новый файл по размеру",
            ),
            p,
            window,
            cx,
        )
        .hint(L(
            "The full file is kept next to it as a backup.",
            "Полный файл остаётся рядом как резервная копия",
        ))
        .sub(on)
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_app(cx, |a| {
                a.behaviour.log_file.backup = !a.behaviour.log_file.backup
            })
        }))
        .changed(
            lf.backup != d.backup,
            cx.listener(move |this, _, _, cx| {
                this.edit_app(cx, move |a| a.behaviour.log_file.backup = d.backup)
            }),
        );
        let size = self.num_row(
            Num::new(
                Key::LogBackupKib,
                L("New file after", "Новый файл после"),
                Some(lf.backup_kib),
            )
            .unit(L("KB", "КБ"))
            .empty("65")
            .sub(on && lf.backup)
            .default(Some(d.backup_kib)),
            p,
            window,
            cx,
        );

        // ---- old backups --------------------------------------------------------------------
        let delete = ui::switch_row(
            "set-log-delete",
            lf.delete_old,
            L("Delete old backups", "Удалять старые копии"),
            p,
            window,
            cx,
        )
        .hint(L(
            "Backups older than the age below go when a new one starts.",
            "Копии старше указанного срока удаляются, когда начинается новая",
        ))
        .sub(on)
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_app(cx, |a| {
                a.behaviour.log_file.delete_old = !a.behaviour.log_file.delete_old
            })
        }))
        .changed(
            lf.delete_old != d.delete_old,
            cx.listener(move |this, _, _, cx| {
                this.edit_app(cx, move |a| a.behaviour.log_file.delete_old = d.delete_old)
            }),
        );
        let age = self.age_row(&lf, &d, on && lf.delete_old, p, window, cx);
        vec![enabled, folder, backup, size, delete, age]
    }

    /// «Старше»: the age of the backups to delete, a number and its unit (1 month, 2 months).
    fn age_row(
        &mut self,
        lf: &LogFileSettings,
        d: &LogFileSettings,
        parent_on: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let title = L("Older than", "Старше");
        let state = self.field(Key::LogKeep, Some(lf.keep.to_string()), "1", window, cx);
        self.titles.insert(Key::LogKeep, title.into());
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.fields.get(&Key::LogKeep).and_then(|f| f.error.clone());
        let boxed = ui::num_box(
            &state,
            focus.clone(),
            focused,
            error.is_some(),
            "",
            !parent_on,
            p,
        );
        let units = [AgeUnit::Days, AgeUnit::Months, AgeUnit::Years];
        // In agreement with the number beside it: 1 month, 2 months.
        let n = u64::from(lf.keep);
        let labels: Vec<String> = units
            .iter()
            .map(|u| {
                match u {
                    AgeUnit::Days => plural(n, ["day", "days"], ["день", "дня", "дней"]),
                    AgeUnit::Months => plural(
                        n,
                        ["month", "months"],
                        ["месяц", "месяца", "месяцев"],
                    ),
                    AgeUnit::Years => plural(n, ["year", "years"], ["год", "года", "лет"]),
                }
                .to_owned()
            })
            .collect();
        let chosen = units.iter().position(|u| *u == lf.unit).unwrap_or(1);
        let pick: OnPick<Self> = Rc::new(move |this: &mut Self, i, _, cx| {
            let Some(u) = units.get(i).copied() else {
                return;
            };
            ui::touch(L("Older than", "Старше").into());
            this.edit_app(cx, move |a| a.behaviour.log_file.unit = u);
        });
        let open = self.menus.open == Some("set-log-unit");
        let unit = select(
            "set-log-unit",
            &labels,
            chosen,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick,
            open,
        );
        let (keep, age_unit) = (d.keep, d.unit);
        ui::Row::new("set-log-keep", title)
            .hint(match lang() {
                Lang::En => "Counted from the backup's last change.",
                Lang::Ru => "Считается от последнего изменения копии.",
            })
            .error(error)
            .focus_on_label(focus)
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(boxed)
                    .child(unit),
            )
            .sub(parent_on)
            .changed(
                lf.keep != d.keep || lf.unit != d.unit,
                cx.listener(move |this, _, _, cx| {
                    this.edit_app(cx, move |a| {
                        a.behaviour.log_file.keep = keep;
                        a.behaviour.log_file.unit = age_unit;
                    })
                }),
            )
    }
}