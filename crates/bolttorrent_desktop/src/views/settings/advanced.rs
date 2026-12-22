//! qBittorrent's Options → Advanced & Logs: log detail, the log file and its rotation, peer
//! timeouts, DHT bootstrap nodes, window refresh interval and shutdown wait. Groups of rows
//! (`ui`); the log rows are in `access.rs` (`logs`) and `behaviour.rs` (`log_file`).

use gpui_kit::{
    Context, Div, Focusable as _, ParentElement as _, Styled as _, Window, div,
};

use super::{Key, Num, SettingsView, behaviour, defaults, help::Term, ui};
use crate::{
    api::{AppSettings, EngineSettings},
    i18n::L,
    theme::Palette,
};

/// The keywords of Advanced & Logs, for the settings search.
pub const ADVANCED_KEYWORDS: &str = "advanced log debug trace level file backup rotate delete old timeout connect read write dht bootstrap nodes router refresh interval update shutdown quit exit wait same ip outgoing check checking hash verify at once trust saved upload first seed start read cache ahead memory ram hdd дополнительно журнал отладка файл копия тайм-аут таймаут соединение чтение запись dht узлы обновление интервал выход ожидание проверка проверять хеш одновременно доверять сохранённые раздавать сразу отдача кэш чтение наперёд память жёсткий диск";

impl SettingsView {
    pub(super) fn advanced(
        &mut self,
        app: &AppSettings,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let de = &defaults::engine().behaviour;
        let dw = &defaults::window().behaviour;
        let secs = L("s", "с");
        let timeout = |v: Option<u64>| v.map(|v| v.min(u64::from(u32::MAX)) as u32);

        let log = ui::Group::new(L("Log", "Журнал"))
            .icon("scroll-text")
            .about(L(
                "What goes into the log and where to read it",
                "Что записывать в журнал и где его открыть",
            ))
            .rows(self.logs(app, p, window, cx));
        let file = ui::Group::new(L("Log file", "Файл журнала"))
            .icon("file-text")
            .about(L(
                "The log as a file on disk, to keep it or to send it with a bug report",
                "Журнал в файле на диске: чтобы сохранить его или приложить к сообщению об ошибке",
            ))
            .rows(self.log_file(app, p, window, cx));

        let air = self.air_on(cx);
        let air_default = L(
            "Seeding through the VPN takes config.toml's value when empty.",
            "Для раздачи через VPN пустое поле значит «как в\u{a0}config.toml».",
        );
        let connect = self.num_row(
            Num::new(
                Key::ConnTimeout,
                L("Wait for a peer to connect", "Ждать соединения с\u{a0}пиром"),
                behaviour::value(Key::ConnTimeout, s, app),
            )
            .hint(ui::and_air(
                air,
                L(
                    "Empty: 10 s.",
                    "Пусто: 10\u{a0}с",
                ),
                air_default,
            ))
            .unit(secs)
            .empty(L("default", "по умолчанию"))
            .default(timeout(de.peer_connect_timeout_secs)),
            p,
            window,
            cx,
        );
        let exchange = self.num_row(
            Num::new(
                Key::RwTimeout,
                L("Drop a silent peer after", "Отключать молчащего пира через"),
                behaviour::value(Key::RwTimeout, s, app),
            )
            .hint(ui::and_air(
                air,
                L(
                    "Empty: a minute if it owes us data, otherwise two and a half.",
                    "Пусто: минута, если он должен нам данные, иначе две с\u{a0}половиной",
                ),
                air_default,
            ))
            .unit(secs)
            .empty(L("default", "по умолчанию"))
            .default(timeout(de.peer_read_write_timeout_secs)),
            p,
            window,
            cx,
        );
        let peers = ui::Group::new(L("Peer timeouts", "Тайм-ауты пиров"))
            .icon("timer-reset")
            .about(L(
                "How long to wait for slow peers. Usually left alone; applies after BoltTorrent restarts",
                "Сколько ждать медленных пиров. Обычно не трогают; действует после перезапуска BoltTorrent",
            ))
            .rows([connect, exchange]);

        let dht = ui::Group::new("DHT")
            .icon("atom")
            .about(L(
                "Where the search for peers without a tracker starts",
                "Откуда начинать поиск пиров без трекера",
            ))
            .row(self.dht_row(s, p, window, cx).help(Term::DhtNodes));

        let refresh = self.num_row(
            Num::new(
                Key::RefreshMs,
                L("Refresh the window every", "Обновлять окно каждые"),
                Some(app.behaviour.refresh_ms),
            )
            .hint(L(
                "Less often takes less of the processor. The speed graph moves every half second anyway.",
                "Реже\u{a0}— меньше нагрузка на процессор. График скорости идёт каждые полсекунды в\u{a0}любом случае",
            ))
            .unit(L("ms", "мс"))
            .empty("500")
            .default(Some(dw.refresh_ms)),
            p,
            window,
            cx,
        );
        let shutdown = self.num_row(
            Num::new(
                Key::ShutdownSecs,
                L("Wait for trackers when quitting", "Ждать трекеры при выходе"),
                app.behaviour.shutdown_timeout_secs,
            )
            .hint(L(
                "Leave blank to wait for all trackers. File moves always finish before exit.",
                "Оставьте поле пустым, чтобы дождаться всех трекеров. Перенос файлов всегда завершается до выхода.",
            ))
            .unit(secs)
            .empty(L("as long as it takes", "сколько нужно"))
            .default(dw.shutdown_timeout_secs),
            p,
            window,
            cx,
        );
        let quitting = ui::Group::new(L("Window and quitting", "Окно и выход"))
            .icon("log-out")
            .about(L(
                "How often the window is redrawn and how long quitting may wait",
                "Как часто обновляется окно и сколько ждать при выходе",
            ))
            .row(refresh)
            .row(shutdown);

        let checking = behaviour::value(Key::MaxChecking, s, app);
        let at_once = self.num_row(
            Num::new(
                Key::MaxChecking,
                L("Check the files of", "Проверять файлы"),
                checking,
            )
            .hint(ui::and_air(
                air,
                L(AT_ONCE_HINT[0], AT_ONCE_HINT[1]),
                L(
                    "Seeding through the VPN counts in the same number: its torrents are checked right after the ones you asked for.",
                    "Раздача через VPN входит в то же число: её торренты проверяются сразу после тех, о которых вы попросили.",
                ),
            ))
            // As many as the box says: «2 торрента сразу», not «2 торрентов».
            .unit(at_once_unit(checking.unwrap_or(de.max_checking)))
            .empty("3")
            .default(Some(de.max_checking)),
            p,
            window,
            cx,
        );
        let on_upload = self.verify_on_upload_row(s, de.verify_on_upload, p, window, cx);
        let checks = ui::Group::new(L("Checking files", "Проверка файлов"))
            .icon("scan-search")
            .about(L(
                "How many torrents read their files at once to check them",
                "Сколько торрентов одновременно читают свои файлы при проверке",
            ))
            .row(at_once)
            .row(on_upload);

        let cache = self.read_cache_group(app, s, p, window, cx);

        // By how often people need them: the log first, the timeouts and DHT last.
        div()
            .flex()
            .flex_col()
            .child(log.build(p))
            .child(file.build(p))
            .child(quitting.build(p))
            .child(checks.build(p))
            .child(cache.build(p))
            .child(peers.build(p))
            .child(dht.build(p))
    }

    /// Issue #21: downloads with saved check data seed at once, each piece checked before it is
    /// first sent (the engine's `Behaviour::verify_on_upload`).
    fn verify_on_upload_row(
        &mut self,
        s: &EngineSettings,
        default: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let on = s.behaviour.verify_on_upload;
        ui::switch_row(
            "set-verify-upload",
            on,
            L(
                "Seed at once, check each piece on its first upload",
                "Раздавать сразу, проверяя кусок при первой отдаче",
            ),
            p,
            window,
            cx,
        )
        .hint(L(
            "Downloads with saved check data start seeding without reading their files. Each piece is checked before it is first sent; a damaged one is never sent, and its torrent is checked again in full. Applies from the next start.",
            "Загрузки с\u{a0}сохранёнными данными проверки начинают раздачу, не\u{a0}читая файлы. Каждый кусок проверяется перед первой отдачей; повреждённый не\u{a0}отправляется, а\u{a0}раздача проверяется заново целиком. Действует со\u{a0}следующего запуска.",
        ))
        .keywords("trust saved fastresume verify upload first seed start доверять сохранённые раздавать сразу отдача")
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_engine_behaviour(cx, |b| b.verify_on_upload = !b.verify_on_upload)
        }))
        .changed(
            on != default,
            cx.listener(move |this, _, _, cx| {
                this.edit_engine_behaviour(cx, move |b| b.verify_on_upload = default)
            }),
        )
    }

    /// «Первые узлы DHT»: `host:port`, separated by commas, the whole width; saved when the box
    /// is left (`commit_dht_nodes`).
    fn dht_row(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let title = L("DHT start nodes", "Начальные узлы DHT");
        let state = self.field(
            Key::DhtNodes,
            Some(s.behaviour.dht_bootstrap.join(", ")),
            "router.bittorrent.com:6881, dht.transmissionbt.com:6881",
            window,
            cx,
        );
        self.titles.insert(Key::DhtNodes, title.into());
        let focus = state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let error = self.fields.get(&Key::DhtNodes).and_then(|f| f.error.clone());
        let boxed = ui::text_box(&state, focus.clone(), focused, error.is_some(), None, p);
        ui::Row::new("set-dht-nodes", title)
            .hint(L(
                "host:port addresses, separated by commas: where the DHT starts when it knows no one yet. Empty: the built-in list. Applies after BoltTorrent restarts.",
                "Адреса «хост:порт» через запятую: с\u{a0}них DHT начинает, когда ещё никого не знает. Пусто\u{a0}— встроенный список. Действует после перезапуска BoltTorrent.",
            ))
            .error(error)
            .keywords("bootstrap router")
            .wide()
            .focus_on_label(focus)
            .control(boxed)
            .changed(
                !s.behaviour.dht_bootstrap.is_empty(),
                cx.listener(|this, _, _, cx| {
                    this.edit_engine_behaviour(cx, |b| b.dht_bootstrap.clear())
                }),
            )
    }
}

/// The hint of «Проверять файлы», in English and Russian. Three sentences: the Russian one keeps
/// its full stop too (only a hint of one or two drops it).
const AT_ONCE_HINT: [&str; 2] = [
    "The others wait their turn; the ones you add, recheck or start go first. With 1 they are checked one by one, the kindest to hard disks. More at once read the disks harder, and above 4 seeding would stop while they run.",
    "Остальные ждут своей очереди; те, что вы добавили, перепроверяете или запустили, идут первыми. При 1 торренты проверяются по одному, так бережнее для жёстких дисков. Больше сразу\u{a0}— сильнее нагрузка на диски, а больше 4 остановили бы раздачу на время проверки.",
];

/// The unit of «Проверять файлы» for `n` torrents: «1 торрент сразу», «2 торрента сразу»,
/// «5 торрентов сразу».
fn at_once_unit(n: u32) -> String {
    format!(
        "{} {}",
        crate::i18n::plural(
            n.into(),
            ["torrent", "torrents"],
            ["торрент", "торрента", "торрентов"]
        ),
        L("at once", "сразу")
    )
}

#[cfg(test)]
mod tests {
    use super::{AT_ONCE_HINT, at_once_unit};
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    /// Issue #23: the unit agrees with the number in the box.
    #[test]
    fn the_unit_of_checks_at_once_agrees_with_the_number() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let ru: Vec<String> = [1, 2, 4, 5, 11, 21].into_iter().map(at_once_unit).collect();
        set_lang(Lang::En);
        assert_eq!(
            ru,
            [
                "торрент сразу",
                "торрента сразу",
                "торрента сразу",
                "торрентов сразу",
                "торрентов сразу",
                "торрент сразу",
            ]
        );
        assert_eq!(at_once_unit(1), "torrent at once");
        assert_eq!(at_once_unit(3), "torrents at once");
    }

    /// Issue #23: the hint of three sentences ends with a full stop in both languages, and so
    /// does the hint with Air's sentence after it.
    #[test]
    fn the_hint_of_checks_at_once_ends_with_a_full_stop() {
        for hint in AT_ONCE_HINT {
            assert!(hint.ends_with('.'), "{hint}");
            let with_air = super::ui::and_air(true, hint, "Эфир тоже.");
            assert!(with_air.ends_with(". Эфир тоже."), "{with_air}");
        }
    }
}
