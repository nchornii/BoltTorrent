//! The sections of Settings: their names in the menu, what each says of itself, the words the search finds
//! it by, and what a page needs when it opens.

use super::*;

/// The pages built from groups and rows (`ui`): the settings search looks into their rows.
/// The others are found by their section's name, description and keywords. Add a page here once
/// all of it is groups and rows.
pub(super) fn row_search(s: SettingsSection) -> bool {
    matches!(
        s,
        SettingsSection::Downloads
            | SettingsSection::Connections
            | SettingsSection::Appearance
            | SettingsSection::General
            | SettingsSection::Layout
            | SettingsSection::Network
            | SettingsSection::Privacy
            | SettingsSection::Access
            | SettingsSection::Keys
            | SettingsSection::Notifications
            | SettingsSection::Speed
            | SettingsSection::Search
            | SettingsSection::Rss
            | SettingsSection::Advanced
    )
}

/// The name of the group of sections `s` is in («Передача» for Downloads), for the crumb of a
/// search result.
pub(super) fn group_of(s: SettingsSection) -> &'static str {
    nav_groups()
        .into_iter()
        .find(|(_, secs)| secs.contains(&s))
        .map_or(L("More", "Ещё"), |(g, _)| g)
}

/// The sections in the order of the menu, «Клавиши» last.
pub(super) fn menu_order() -> impl Iterator<Item = SettingsSection> {
    nav_groups()
        .into_iter()
        .flat_map(|(_, secs)| secs.iter().copied())
        .chain(std::iter::once(SettingsSection::Keys))
}

/// The page of a row that stood on another one until 2.6.0: a link made for the old page still
/// leads to it.
pub(super) fn moved_to(id: &str) -> Option<SettingsSection> {
    match id {
        crate::model::QB_ROW | "set-qb-go" => Some(SettingsSection::General),
        "set-motw" => Some(SettingsSection::Downloads),
        "set-num-PeersGlobal" | "set-num-PeersDefault" | "set-num-Slots" | "set-num-SlotsTorrent"
        | "set-num-PeerRequests" | "set-peer-countries" | "set-peer-hosts" => {
            Some(SettingsSection::Network)
        }
        _ => None,
    }
}

/// `air`: Air is on, and its rows are there to link to; `look`: the window's, whose panels Layout
/// links to.
pub(super) fn section_often(
    s: SettingsSection,
    air: bool,
    look: Look,
) -> Vec<(&'static str, &'static str)> {
    use SettingsSection::*;
    match s {
        General => vec![
            ("set-lang-row", L("Language", "Язык")),
            ("set-tray", L("Close to the tray", "Закрывать в трей")),
            ("set-autostart", L("Start with Windows", "Запуск с Windows")),
            ("set-assoc-torrent", L(".torrent files", "Файлы .torrent")),
        ],
        // Not the look and the themes: they open the page.
        Appearance => vec![
            ("set-text-row", L("Text size", "Размер текста")),
            ("set-density-row", L("Density", "Плотность")),
            ("set-font-row-text", L("Font", "Шрифт")),
            ("set-motion-row", L("Motion", "Анимация")),
        ],
        Layout if look == Look::Classic => vec![
            ("lay-tabs-row", L("Tabs", "Вкладки")),
            ("lay-pane-row", L("Details pane", "Панель подробностей")),
            ("lay-columns-row", L("Table columns", "Колонки таблицы")),
        ],
        Layout => vec![
            ("lay-tabs-row", L("Tabs", "Вкладки")),
            ("lay-tiles-row", L("Tiles", "Плитки")),
            ("lay-insp-row", L("Details column", "Колонка подробностей")),
        ],
        Notifications => vec![
            ("set-al-show", L("Notifications", "Уведомления")),
            ("set-al-on-done", L("Program when done", "Программа после загрузки")),
            ("set-al-mail", L("E-mail", "Письмо")),
        ],
        Downloads => vec![
            ("set-dl-dir", L("Download folder", "Папка загрузок")),
            ("set-dl-after-row", L("When downloads finish", "Когда всё скачается")),
            ("set-dl-dialog", L("Add dialog", "Окно добавления")),
            ("set-cat-new", L("Categories", "Категории")),
            ("set-watch-on", L("Watched folders", "Папки слежения")),
        ],
        Speed => vec![
            ("set-num-Up", L("Upload limit", "Предел отдачи")),
            ("set-num-Down", L("Download limit", "Предел приёма")),
            ("set-sch-on", L("Schedule", "Расписание")),
        ],
        Connections => vec![
            ("set-num-Downloads", L("Downloads at once", "Качать одновременно")),
            ("set-ratio-row", L("Seed up to a ratio", "Раздавать до рейтинга")),
            ("set-num-Seeds", L("Seeds at once", "Раздавать одновременно")),
        ],
        Network => {
            let mut v = vec![
                ("set-in-port-row", L("Port", "Порт")),
                ("set-in-adapter", L("Network adapter", "Сетевой адаптер")),
                ("set-in-upnp", "UPnP"),
            ];
            if air {
                v.push((crate::model::ADAPTER_ROW, L("VPN adapter", "Адаптер VPN")));
            }
            v
        }
        Privacy => vec![
            ("set-proxy", L("Proxy", "Прокси")),
            ("set-blocklist", L("IP blocklist", "Чёрный список")),
            ("set-net-anon", L("Anonymous mode", "Анонимный режим")),
        ],
        Search => vec![
            ("set-plug-row", L("Where to search", "Где искать")),
            ("set-plug-py-row", L("Python", "Python")),
            ("set-idx-how", L("Jackett and Prowlarr", "Jackett и Prowlarr")),
        ],
        Rss => vec![
            ("set-rss-open-row", L("Feeds and rules", "Ленты и правила")),
            ("set-rss-fetch", L("Checking feeds", "Проверка лент")),
            ("set-rss-auto", L("Auto-download", "Автозагрузка")),
        ],
        Access => vec![
            ("set-web-on", L("Web UI", "Веб-интерфейс")),
            ("set-web-addr-row", L("Address and port", "Адрес и порт")),
            ("set-api", L("Local HTTP API", "HTTP API")),
        ],
        Advanced => vec![
            ("set-log-level-row", L("Log detail", "Подробность журнала")),
            ("set-open-log-row", L("Technical log", "Технический журнал")),
            ("set-num-RefreshMs", L("Window refresh", "Обновление окна")),
        ],
        Keys => Vec::new(),
    }
}

pub(crate) fn section_svg(s: SettingsSection) -> &'static str {
    match s {
        SettingsSection::General => "toggle-right",
        SettingsSection::Appearance => "palette",
        SettingsSection::Layout => "layout-dashboard",
        SettingsSection::Notifications => "bell",
        SettingsSection::Downloads => "download",
        SettingsSection::Speed => "gauge",
        SettingsSection::Connections => "arrow-up-down",
        SettingsSection::Network => "network",
        SettingsSection::Privacy => "spy",
        SettingsSection::Search => "telescope",
        SettingsSection::Rss => "rss",
        SettingsSection::Access => "monitor-smartphone",
        SettingsSection::Advanced => "wrench",
        SettingsSection::Keys => "keyboard",
    }
}

pub(super) fn section_desc(s: SettingsSection) -> &'static str {
    match s {
        SettingsSection::General => L(
            "Language, startup, tray, sleep, confirmations, moving and backup",
            "Язык, запуск, трей, сон, подтверждения, перенос и копия",
        ),
        // One line in the header at 960 px and 125 % text (about 60 letters); a Mac's smaller
        // window gives them two.
        SettingsSection::Appearance => L(
            "Window look, themes, accent, fonts, text size and density",
            "Вид окна, темы, акцент, шрифты, размер текста и плотность",
        ),
        SettingsSection::Layout => L(
            "Tabs, panels and where they dock, table columns and tiles",
            "Вкладки, панели и где они стоят, колонки таблицы и плитки",
        ),
        SettingsSection::Notifications => L(
            "Notifications, a program to run and an e-mail when done",
            "Уведомления, запуск программы и письмо о\u{a0}готовой загрузке",
        ),
        SettingsSection::Downloads => L(
            "Save folders, disk space, adding, categories, watch folders",
            "Куда сохранять, место на диске, добавление, категории",
        ),
        SettingsSection::Speed => L(
            "Speed limits, Quiet mode and schedule",
            "Пределы скорости, тихий режим и расписание",
        ),
        SettingsSection::Connections => L(
            "How many download and seed at once, when to stop seeding",
            "Сколько качать и раздавать сразу, когда прекращать раздачу",
        ),
        SettingsSection::Network => L(
            "Port, adapter, peers, trackers and I2P",
            "Порт, адаптер, пиры, трекеры и I2P",
        ),
        SettingsSection::Privacy => L(
            "Who not to connect to, proxy and anonymous mode",
            "С\u{a0}кем не соединяться, прокси и анонимный режим",
        ),
        SettingsSection::Search => L(
            "Where to search, Python, Jackett and Prowlarr, search tabs",
            "Где искать, Python, Jackett и Prowlarr, вкладки поиска",
        ),
        SettingsSection::Rss => L(
            "Feed checks, items kept, auto-download and the episode filter",
            "Проверка лент, число записей, автозагрузка и фильтр эпизодов",
        ),
        SettingsSection::Access => L(
            "Control BoltTorrent from a phone, a browser or other programs",
            "Управление с телефона, из браузера и из других программ",
        ),
        SettingsSection::Advanced => L(
            "The log and fine tuning that is usually left alone",
            "Журнал и тонкая настройка, которую обычно не трогают",
        ),
        SettingsSection::Keys => L(
            "Keyboard shortcuts across navigation, queue, and speed chart",
            "Горячие клавиши для навигации, очереди и графика скорости",
        ),
    }
}

fn section_keywords(s: SettingsSection) -> &'static str {
    match s {
        SettingsSection::General => {
            "update version release export import backup qbittorrent migrate reset обновление версия экспорт импорт копия language eta seconds time left tray startup launch notifications magnet associations window confirm exit remove lock password recheck speed title paused motw wake sleep защита экран сон язык папка секунды осталось трей автозапуск уведомления ссылки подтверждение выход удаление блокировка пароль заголовок"
        }
        SettingsSection::Appearance => {
            "theme dark light look tablo classic colors accent font size density corners motion mica тема тёмная светлая вид окна табло классика цвет акцент шрифт размер плотность углы анимация оформление"
        }
        SettingsSection::Layout => {
            "tabs rename merge panels columns dock tiles move вкладки переименовать объединить панели колонки плитки раскладка"
        }
        SettingsSection::Notifications => alerts::ALERTS_KEYWORDS,
        SettingsSection::Downloads => downloads::DOWNLOADS_KEYWORDS,
        SettingsSection::Speed => {
            "limit upload download quiet bandwidth alternative utp lan overhead schedule hours days calendar weekdays weekends скорость лимит тихо запасная локальная служебные расписание часы дни будни выходные"
        }
        SettingsSection::Connections => {
            "queue ratio time slow inactive idle share action remove super seeding outgoing connections очередь предел медленные простой суперсид соединения"
        }
        SettingsSection::Network => {
            "peers slots requests country countries geoip flag host dns resolve пиры слоты запросы страна страны хост имена vpn adapter dht utp upnp lsd encryption port адаптер сеть шифрование порт nat-pmp natpmp tracker trackers embedded announce tier webtorrent трекер трекеры встроенный анонс уровень роутер проброс i2p sam b32 mixed tunnels pex router смешанный туннели маршрутизатор"
        }
        SettingsSection::Privacy => {
            "blocklist proxy socks anonymous ban range cidr прокси приватность анонимный блокировка диапазон"
        }
        SettingsSection::Search => {
            "torznab jackett prowlarr indexers индексаторы поиск plugins python history tabs middle плагины питон история вкладки"
        }
        SettingsSection::Rss => alerts::RSS_KEYWORDS,
        SettingsSection::Access => "http api localhost loopback port webui web ui qbittorrent vuetorrent sonarr radarr remote https password dyndns доступ порт веб-интерфейс пароль удалённый",
        SettingsSection::Advanced => advanced::ADVANCED_KEYWORDS,
        SettingsSection::Keys => "shortcuts hotkeys keyboard клавиши команды",
    }
}

/// The sidebar's groups of sections, in order (`Keys` is pinned to the sidebar footer).
pub(super) fn nav_groups() -> [(&'static str, &'static [SettingsSection]); 4] {
    [
        (
            L("App", "Приложение"),
            &[
                SettingsSection::General,
                SettingsSection::Appearance,
                SettingsSection::Layout,
                SettingsSection::Notifications,
            ],
        ),
        (
            L("Transfers", "Передача"),
            &[
                SettingsSection::Downloads,
                SettingsSection::Speed,
                SettingsSection::Connections,
            ],
        ),
        (
            L("Internet", "Интернет"),
            &[SettingsSection::Network, SettingsSection::Privacy, SettingsSection::Access],
        ),
        (
            L("More", "Ещё"),
            &[SettingsSection::Search, SettingsSection::Rss, SettingsSection::Advanced],
        ),
    ]
}

/// How well the page of `s` itself answers `ask`: by its name, its words, the line under it.
pub(super) fn section_score(s: SettingsSection, ask: &Ask) -> Option<u16> {
    ask.score(&ask::Said {
        title: s.label(),
        keywords: section_keywords(s),
        hint: section_desc(s),
        ..Default::default()
    })
}

impl SettingsView {
    /// What a section needs when it opens (React mounts the section's component again).
    pub(super) fn enter(&mut self, s: SettingsSection, window: &mut Window, cx: &mut Context<Self>) {
        self.load_gen += 1;
        match s {
            SettingsSection::General => {
                self.load_associations(cx);
                self.qb_enter(cx);
            }
            SettingsSection::Network => {
                self.load_adapters(cx);
                self.load_net_extras(cx);
                self.load_i2p(cx);
                self.poll_status(s, cx);
            }
            SettingsSection::Privacy => self.load_net_extras(cx),
            SettingsSection::Access => {
                // The address a phone opens is that of the home network's adapter.
                self.load_adapters(cx);
                self.load_webui(cx);
                self.poll_status(s, cx);
            }
            SettingsSection::Notifications | SettingsSection::Rss => self.load_alerts(cx),
            SettingsSection::Search => {
                self.load_plugin_settings(cx);
                self.load_indexers(window, cx)
            }
            SettingsSection::Downloads => {
                self.cat_folder = None;
                self.cat_error = None;
                if let Some(f) = self.fields.get(&Key::CatName) {
                    f.state.update(cx, |s, cx| s.set_value("", window, cx));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// While Network or Access stays open, what it shows of the engine's state (the router's
    /// answer, the embedded tracker, I2P's session, the Web UI) is read again every few
    /// seconds: a router or an I2P tunnel takes its time, and the page would wait for a reopen.
    fn poll_status(&mut self, s: SettingsSection, cx: &mut Context<Self>) {
        let gen_ = self.load_gen;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(3))
                    .await;
                let go_on = this
                    .update(cx, |this, cx| {
                        let open = this.load_gen == gen_
                            && this.shown == Some(s)
                            && this.model.read(cx).settings_open;
                        if open {
                            match s {
                                SettingsSection::Network => {
                                    if !this.net.form.turns.busy() {
                                        this.load_net_extras(cx);
                                    }
                                    if !this.i2p.turns.busy() {
                                        this.load_i2p(cx);
                                    }
                                }
                                SettingsSection::Access if !this.web.form.turns.busy() => {
                                    this.load_webui(cx);
                                }
                                _ => {}
                            }
                        }
                        open
                    })
                    .unwrap_or(false);
                if !go_on {
                    break;
                }
            }
        })
        .detach();
    }

    /// The data the pages of `row_search` load when they open, loaded for a search that
    /// starts (their rows must be there to be found). Downloads and Connections need nothing
    /// beyond the engine's snapshot and the app's settings; a page that does adds its loads
    /// here.
    pub(super) fn load_for_search(&mut self, cx: &mut Context<Self>) {
        // General: what Windows says about .torrent files and magnet links.
        if self.assoc.is_none() {
            self.load_associations(cx);
        }
        // Network, Privacy and Access: the adapters, the extras, I2P and the Web UI.
        self.load_net_for_search(cx);
        // Notifications and RSS (`alerts.json`, the RSS options); Search's plugins and
        // Python (its indexers need the window for their boxes: they are found once the page
        // has read them).
        self.load_alerts(cx);
        self.load_plugin_settings(cx);
        // General: whether there is a qBittorrent to bring torrents over from.
        self.qb_ask(cx);
    }

    /// Whether what page `s` reads from the engine is there (or could not be read): its rows
    /// stand where they will stay.
    pub(super) fn settled(&self, s: SettingsSection) -> bool {
        match s {
            SettingsSection::Network => self.net.form.settled() && self.i2p.settled(),
            SettingsSection::Privacy => self.net.form.settled(),
            SettingsSection::Access => self.web.form.settled(),
            SettingsSection::General => {
                !matches!(self.assoc, None | Some(Load::Loading)) && self.qb.settled()
            }
            SettingsSection::Notifications | SettingsSection::Rss => self.alerts.settled(),
            SettingsSection::Search => {
                self.plug.settled() && !matches!(self.idx, None | Some(Load::Loading))
            }
            _ => true,
        }
    }

    /// The page of section `s`, as its module builds it.
    pub(super) fn page(
        &mut self,
        s: SettingsSection,
        app: &AppSettings,
        snap: &Snapshot,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let es = &self.engine(cx).unwrap_or_else(|| snap.settings.clone());
        match s {
            SettingsSection::General => self.general(app, es, p, window, cx),
            SettingsSection::Appearance => self.appearance(app, p, window, cx),
            SettingsSection::Layout => self.layout(app, p, window, cx),
            SettingsSection::Notifications => self.notifications(app, p, window, cx),
            SettingsSection::Downloads => self.downloads(app, es, p, window, cx),
            SettingsSection::Speed => self.speed(app, es, p, window, cx),
            SettingsSection::Connections => self.connections(es, p, window, cx),
            SettingsSection::Network => self.network(app, snap, es, p, window, cx),
            SettingsSection::Privacy => self.privacy(es, p, window, cx),
            SettingsSection::Search => self.search_page(p, window, cx),
            SettingsSection::Rss => self.rss_settings(app, p, window, cx),
            SettingsSection::Access => self.access(app, p, window, cx),
            SettingsSection::Advanced => self.advanced(app, es, p, window, cx),
            SettingsSection::Keys => access::keys(self.model.read(cx).tabs_by_keys(), p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of the sections, for the links `search_all` gives when no row of a page says
    /// the word. The rows themselves are searched live in
    /// `input_tests::settings_search_finds_limits_ratio_and_peer_countries`.
    #[test]
    fn the_sections_answer_their_words() {
        let about = |s, q: &str| section_score(s, &Ask::new(q)).is_some();
        for q in ["geoip", "country", "страна", "dns", "host"] {
            assert!(about(SettingsSection::Network, q), "{q}");
        }
        for q in ["eta", "seconds", "секунд"] {
            assert!(about(SettingsSection::General, q), "{q}");
        }
        for q in ["schedule", "расписание"] {
            assert!(about(SettingsSection::Speed, q), "{q}");
        }
        for q in ["watch", "категории", "log", "журнал"] {
            assert!(
                about(SettingsSection::Downloads, q)
                    || about(SettingsSection::Advanced, q),
                "{q}"
            );
        }
    }

    #[test]
    fn legacy_section_aliases_and_nav_height() {
        for (alias, want) in [
            ("windows", SettingsSection::General),
            ("behaviour", SettingsSection::General),
            ("behavior", SettingsSection::General),
            ("folders", SettingsSection::Downloads),
            ("schedule", SettingsSection::Speed),
            ("connections", SettingsSection::Connections),
            ("seeding", SettingsSection::Connections),
            ("access", SettingsSection::Access),
            ("webui", SettingsSection::Access),
            ("peers", SettingsSection::Network),
            ("logs", SettingsSection::Advanced),
            ("log", SettingsSection::Advanced),
        ] {
            assert_eq!(SettingsSection::parse(alias), Some(want), "{alias}");
        }
        assert_eq!(menu_order().collect::<Vec<_>>(), SettingsSection::ALL, "↑ and ↓ walk the menu");
        assert!(
            frame::nav_height() <= 716.,
            "frame::nav_height()={} exceeded the 716 px card",
            frame::nav_height()
        );
    }
}
