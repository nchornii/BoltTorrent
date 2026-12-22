//! Access (the local HTTP API and its port), Log (how much the log keeps, the way to it) and
//! Shortcuts (the keys of the window).

use std::rc::Rc;

use gpui_kit::{
    Context, Div, Focusable as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{Key, SettingsView, defaults, help::Term, tr, ui};
use crate::{
    api::AppSettings,
    i18n::L,
    theme::Palette,
    views::dialogs::{OnPick, select},
};

const LEVELS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];

impl SettingsView {
    /// «Доступ» (Access): the local HTTP API for programs on this computer, then the
    /// qBittorrent-compatible Web UI (`webui`).
    pub(super) fn access(
        &mut self,
        app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let on = app.api_enabled;
        let api = ui::switch_row(
            "set-api",
            on,
            L("Local HTTP API", "Локальный HTTP API"),
            p,
            window,
            cx,
        )
        .hint(L(
            "Only on 127.0.0.1: other computers can't reach it. The list and stats, adding, pausing, a playlist for VLC, metrics for Prometheus.",
            "Только на 127.0.0.1: с\u{a0}других компьютеров недоступен. Список и\u{a0}статистика, добавление, пауза, плейлист для VLC, метрики для Prometheus",
        ))
        .keywords("api http localhost loopback rest vlc prometheus metrics метрики")
        .help(Term::HttpApi)
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_app(cx, |a| a.api_enabled = !a.api_enabled)
        }))
        .changed(
            on != defaults::API_ENABLED,
            cx.listener(|this, _, _, cx| {
                this.edit_app(cx, |a| a.api_enabled = defaults::API_ENABLED)
            }),
        );

        let port_title = L("API port", "Порт API");
        let state = self.field(Key::ApiPort, Some(app.api_port.to_string()), "", window, cx);
        self.titles.insert(Key::ApiPort, port_title.into());
        let focus = state.read(cx).focus_handle(cx);
        let error = self.fields.get(&Key::ApiPort).and_then(|f| f.error.clone());
        let port = ui::Row::new("set-api-port", port_title)
            .hint(if on {
                tr(
                    format!("Address: http://127.0.0.1:{}/", app.api_port),
                    format!("Адрес: http://127.0.0.1:{}/", app.api_port),
                )
            } else {
                L(
                    "From 1024 to 65535. The address opens once the API is on.",
                    "От 1024 до 65535. Адрес откроется, когда API включён",
                )
                .to_owned()
            })
            .error(error.clone())
            .keywords("port address порт адрес")
            .focus_on_label(focus.clone())
            .sub(on)
            .control(ui::num_box(
                &state,
                focus.clone(),
                focus.is_focused(window),
                error.is_some(),
                "",
                !on,
                p,
            ))
            .changed(
                app.api_port != defaults::API_PORT,
                cx.listener(|this, _, _, cx| {
                    this.edit_app(cx, |a| a.api_port = defaults::API_PORT)
                }),
            );
        let local = ui::Group::new(L("Programs on this computer", "Программы на этом компьютере"))
            .icon("cpu")
            .about(L(
                "Control BoltTorrent from your own scripts on this computer",
                "Управление BoltTorrent из своих скриптов на этом компьютере",
            ))
            .row(api)
            .row(port);

        // The web UI first (what people come here for), with its sign-in and security; then the
        // local API, then dynamic DNS.
        let mut web = self.webui_groups(p, window, cx).into_iter();
        let mut page = div().flex().flex_col();
        for g in web.by_ref().take(3) {
            page = page.child(g.build(p));
        }
        page = page.child(local.build(p));
        for g in web {
            page = page.child(g.build(p));
        }
        // A browser's window shows its own server alone (`bolttorrent_api::other::NoRemote`).
        if cfg!(target_family = "wasm") {
            return page;
        }
        // The other way round: this window looks at somebody else's web UI.
        let remote = ui::Group::new(L(
            "qBittorrent on another computer",
            "qBittorrent на другом компьютере",
        ))
        .icon("satellite-dish")
        .row(
            ui::Row::new("set-remote", L("Its torrents in this window", "Его торренты в этом окне"))
                .hint(L(
                    "A page of its own for a server, a NAS or a seedbox: see its torrents, add new ones, pause and remove them. This computer's torrents stay apart.",
                    "Отдельная страница для сервера, NAS или сидбокса: торренты на нём видно, можно добавлять новые, ставить на паузу и убирать. Раздачи этого компьютера остаются отдельно",
                ))
                .keywords("remote server nas seedbox qbittorrent удалённый сервер сидбокс подключиться")
                .control(
                    ui::button("set-remote-open", Some("satellite-dish"), L("Open", "Открыть"), p)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| {
                                m.open_settings(false, None, cx);
                                m.open_remote(true, cx);
                            })
                        })),
                ),
        );
        page.child(remote.build(p))
    }

    /// The rows of «Журнал» on Advanced: how much the log keeps, and the way to it.
    pub(super) fn logs(
        &mut self,
        app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        // Capitalised like the values of the other lists in Settings.
        let labels = [
            L("Errors only", "Только ошибки"),
            L("Errors and warnings", "Ошибки и предупреждения"),
            L("Normal", "Обычный"),
            L("Detailed", "Подробный"),
            L("Everything", "Всё подряд"),
        ];
        let choices: Vec<String> = labels.iter().map(|s| (*s).to_owned()).collect();
        let chosen = LEVELS.iter().position(|l| *l == app.log_level).unwrap_or(2);
        let pick: OnPick<Self> = Rc::new(|this: &mut Self, i, _, cx| {
            let Some(level) = LEVELS.get(i) else { return };
            this.edit_app(cx, |a| a.log_level = (*level).to_owned());
        });
        let open = self.menus.open == Some("set-log-level");
        let level = select(
            "set-log-level",
            &choices,
            chosen,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick,
            open,
        );
        let default = super::defaults::window().log_level.as_str();
        let detail = ui::Row::new("set-log-level-row", L("Log detail", "Подробность журнала"))
            .hint(L(
                "A detailed log helps sort out a problem with a tracker or a peer, but grows fast.",
                "Подробный журнал помогает разобраться с\u{a0}трекером или пиром, но быстро растёт",
            ))
            .keywords("level debug trace уровень отладка")
            .control(level)
            .changed(
                app.log_level != default,
                cx.listener(|this, _, _, cx| {
                    let d = super::defaults::window().log_level.clone();
                    this.edit_app(cx, move |a| a.log_level = d)
                }),
            );
        let open = ui::Row::new("set-open-log-row", L("App log", "Журнал программы"))
            .hint(L(
                "Engine messages as they come: what it is doing right now with trackers, peers and files.",
                "Сообщения движка по ходу работы: что он прямо сейчас делает с\u{a0}трекерами, пирами и файлами",
            ))
            .control(
                ui::button(
                    "set-open-log",
                    Some("scroll-text"),
                    L("Open log", "Открыть журнал"),
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| {
                        m.open_settings(false, None, cx);
                        m.open_logs(true, cx);
                    })
                })),
            );
        vec![detail, open]
    }
}

/// «Клавиши» (Shortcuts): the window's real key bindings (`app.rs`, `views/list`,
/// `views/classic`), one group per area, each row what the keys do and their keycaps.
pub(super) fn keys(p: &Palette) -> Div {
    type Line = (&'static str, &'static str);
    let groups: [(&str, &[Line]); 6] = [
        (
            L("Windows and search", "Окна и поиск"),
            &[
                ("Ctrl+P", L("Command palette", "Палитра команд")),
                ("Ctrl+1 / 2 / 3", L("Tabs of the window, in their order", "Вкладки окна по порядку")),
                ("Ctrl+F", L("Filter the list", "Фильтр по списку")),
                ("Ctrl+K", L("Search for torrents", "Поиск торрентов")),
                ("Ctrl+R", L("RSS feeds and rules", "RSS-ленты и правила")),
                ("Ctrl+L", L("App log", "Журнал программы")),
                ("Ctrl+Shift+E", L("Event journal", "Журнал событий")),
                ("Ctrl+,", L("Settings", "Настройки")),
                ("Ctrl+Shift+M", L("Mini window", "Мини-окно")),
                ("Ctrl+Alt+L", L("Lock the window", "Заблокировать окно")),
                ("Esc", L("Close a panel or a dialog", "Закрыть панель или окно")),
            ],
        ),
        (
            L("Adding", "Добавление"),
            &[
                ("Ctrl+O / Ctrl+N", L("Add a .torrent file", "Добавить файл .torrent")),
                ("Ctrl+V", L("Paste a magnet or http link", "Вставить magnet- или http-ссылку")),
                ("Ctrl+Shift+O", L("Add several links", "Добавить несколько ссылок")),
                ("Ctrl+Shift+N", L("Create a .torrent", "Создать .torrent")),
            ],
        ),
        (
            L("The list", "Список"),
            &[
                ("↑ / ↓", L("Previous, next torrent", "Предыдущая, следующая раздача")),
                ("Home / End", L("First, last torrent", "Первая, последняя раздача")),
                ("Enter", L("Open the details", "Открыть подробности")),
                ("Shift+↑ / Shift+↓", L("Select several", "Выбрать несколько")),
                ("Ctrl+A", L("Select all", "Выбрать все")),
                ("Ctrl+Shift+A", L("Invert the selection", "Обратить выделение")),
                ("Shift+F10", L("The torrent's menu", "Меню раздачи")),
            ],
        ),
        (
            L("Torrents", "Раздачи"),
            &[
                (L("Space", "Пробел"), L("Pause or resume", "Пауза или продолжить")),
                ("Del", L("Remove", "Убрать")),
                ("Alt+Enter", L("Category, tags, limits", "Категория, метки, пределы")),
                ("F2", L("Rename the torrent, or the file in focus", "Переименовать раздачу или файл в фокусе")),
                ("Ctrl+Shift+F", L("Force start, out of the queue", "Запустить вне очереди")),
                ("Ctrl+Shift+R", L("Check the files", "Проверить файлы")),
                ("Ctrl+Shift+U", L("Announce to the trackers now", "Обновить трекеры сейчас")),
                ("Ctrl+Alt+P", L("Pause every torrent of the tab", "Остановить все раздачи вкладки")),
                ("Ctrl+Alt+R", L("Resume every torrent of the tab", "Продолжить все раздачи вкладки")),
                ("Ctrl+E", L("Open the folder", "Открыть папку")),
                ("Ctrl+C", L("Copy the name", "Скопировать название")),
                ("Ctrl+Shift+C", L("Copy the magnet link", "Скопировать magnet-ссылку")),
                ("Ctrl+S", L("Save the .torrent file", "Сохранить файл .torrent")),
            ],
        ),
        (
            L("Download queue", "Очередь загрузок"),
            &[
                ("Alt+↑ / Alt+↓", L("Up, down the queue", "Выше, ниже в очереди")),
                ("Alt+Home / Alt+End", L("To the top, to the bottom", "В начало, в конец очереди")),
            ],
        ),
        (
            L("View and speed chart", "Вид и график скорости"),
            &[
                ("Ctrl+H", L("Fold or unfold the speed chart", "Свернуть или развернуть график")),
                ("Ctrl+Shift+Q", L("Quiet upload mode", "Тихий режим отдачи")),
                ("Ctrl+Shift+T", L("Next theme: system, dark, light", "Следующая тема: системная, тёмная, светлая")),
                ("Ctrl+J", L("Classic: show or hide the details pane", "Классика: показать или скрыть подробности")),
                ("Ctrl+Shift+J", L("Classic: details below or on the right", "Классика: подробности снизу или справа")),
                ("Tab, ← / →", L("Chart: focus it, move along the time", "График: перейти к нему, двигаться по времени")),
                ("Shift+← / Shift+→", L("Chart: select a stretch of time", "График: выделить отрезок времени")),
            ],
        ),
    ];
    // The keys' groups need no «что здесь» line: each row says what its keys do.
    let icons = ["app-window", "square-plus", "list", "play", "list-ordered", "chart-line"];
    let mut out = div().flex().flex_col();
    for (gi, (title, lines)) in groups.into_iter().enumerate() {
        let mut g = ui::Group::new(title).icon(icons[gi]);
        for (i, &(k, what)) in lines.iter().enumerate() {
            g = g.row(
                ui::Row::new(SharedString::from(format!("set-key-{gi}-{i}")), what)
                    .keywords(k)
                    .slim()
                    .control(ui::kbd_chord(k, p)),
            );
        }
        out = out.child(g.build(p));
    }
    out
}