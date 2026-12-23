//! What a changed setting of a copy is called and what its value reads as, in the words of the
//! settings pages. A setting that has no name here (a new one, or one of a newer BoltTorrent) shows
//! by its key; the test below asks for the names of all that travel today.

use serde_json::Value;

use crate::{
    api::BackupChange,
    format,
    i18n::{L, Lang, count},
};

/// How a value is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum As {
    /// On or off, a word, a number, a list.
    Plain,
    /// KB/s; none: no limit.
    Kib,
    /// A number; none: no limit.
    Limit,
    Mins,
    Secs,
    Millis,
    Kb,
    Mb,
    Gb,
    /// A password: only whether there is one.
    Secret,
    /// Lines that can hold personal keys: how many.
    Lines,
    /// A link that can hold a personal key: its site.
    Link,
    /// Many things under one name: only that it changes.
    Whole,
    Days,
}

use As::{Days, Gb, Kb, Kib, Limit, Lines, Link, Mb, Millis, Mins, Plain, Secret, Secs, Whole};

const NAMES: &[(&str, &str, &str, As)] = &[
    // ---- the engine's
    ("upload_limit_kib", "Upload limit", "Предел отдачи", Kib),
    ("download_limit_kib", "Download limit", "Предел приёма", Kib),
    ("alt.up_kib", "Upload in Quiet mode", "Отдача в тихом режиме", Kib),
    ("alt.down_kib", "Download in Quiet mode", "Приём в тихом режиме", Kib),
    ("peer_limit_global", "Peers in total", "Пиров всего", Limit),
    ("peer_limit_default", "Peers per torrent", "Пиров на\u{a0}раздачу", Limit),
    ("max_active_downloads", "Downloads at once", "Качать одновременно", Limit),
    ("max_active_seeds", "Seed at once", "Раздавать одновременно", Limit),
    ("default_ratio_limit", "Seed up to ratio", "Раздавать до рейтинга", Limit),
    ("default_seed_time_mins", "Stop seeding after", "Остановить раздачу через", Mins),
    ("share.action", "When a limit is reached", "Когда предел достигнут", Plain),
    ("share.inactive_mins", "Stop when idle for", "Остановить при простое", Mins),
    ("share.match_all", "Only when every limit is reached", "Только когда достигнуты все пределы", Plain),
    ("share.max_active_torrents", "Torrents at once, in total", "Всего раздач одновременно", Limit),
    ("share.skip_slow", "Slow torrents don't hold the queue", "Медленные не занимают очередь", Plain),
    ("share.slow_down_kib", "Download slower than", "Приём медленнее", Kib),
    ("share.slow_up_kib", "Upload slower than", "Отдача медленнее", Kib),
    ("share.slow_secs", "Slow for longer than", "Медленная дольше, чем", Secs),
    ("share.rotation.enabled", "Rarest downloads first", "Сначала самые редкие", Plain),
    ("share.rotation.interval_mins", "Rarest first: compare again every", "Сначала редкие: сравнивать заново каждые", Mins),
    ("share.rotation.min_active_mins", "Rarest first: each one seeds for at least", "Сначала редкие: каждая раздаётся не\u{a0}меньше", Mins),
    ("rules.limit_utp", "Limits count UDP connections (uTP)", "Пределы считают соединения по UDP (uTP)", Plain),
    ("rules.limit_lan", "Limits count peers on your home network", "Пределы считают пиров в\u{a0}домашней сети", Plain),
    ("rules.limit_overhead", "Limits count protocol overhead", "Пределы считают служебные данные протокола", Plain),
    ("rules.max_peer_requests", "Requests from one peer", "Запросов от одного пира", Limit),
    ("rules.remembered_peers", "Peers a torrent remembers", "Скольких пиров помнит раздача", Plain),
    ("rules.search_when_slow", "Look for more peers when a download is slow", "Искать ещё пиров, когда загрузка идёт медленно", Plain),
    ("rules.seeding_outgoing", "Finished downloads connect to peers", "Готовые загрузки сами подключаются к\u{a0}пирам", Plain),
    ("rules.upload_slots", "Upload to at once: peers in total", "Отдавать одновременно: пиров всего", Limit),
    ("rules.upload_slots_per_torrent", "Upload to at once: peers per torrent", "Отдавать одновременно: пиров на\u{a0}раздачу", Limit),
    ("move_completed_to", "Move finished downloads to", "Переносить готовые загрузки в", Plain),
    ("move_completed_files", "Move finished files to their folder one by one", "Переносить готовые файлы в\u{a0}папку загрузки по одному", Plain),
    ("incomplete_folder", "Folder for unfinished downloads", "Папка для недокачанного", Plain),
    ("parts_folder", "Folder for parts of unchosen files", "Папка для частей невыбранных файлов", Plain),
    ("incomplete_ext", "An ending on unfinished files", "Окончание у\u{a0}недокачанных файлов", Plain),
    ("incomplete_suffix", "Ending to add", "Какое окончание добавлять", Plain),
    ("preallocate", "Reserve disk space for whole files", "Сразу занимать место под файлы целиком", Plain),
    ("adding.show_dialog", "Show the add dialog", "Показывать окно добавления", Plain),
    ("adding.start_paused", "Add paused", "Добавлять на паузе", Plain),
    ("adding.add_to_top", "Put new ones at the top of the queue", "Ставить новые в\u{a0}начало очереди", Plain),
    ("adding.stop_condition", "Pause after adding", "Пауза после добавления", Plain),
    ("adding.merge_trackers", "Add the trackers of a torrent that's already listed", "Добавлять трекеры, если раздача уже есть", Plain),
    ("adding.content_layout", "Torrent content layout", "Раскладка файлов", Plain),
    ("adding.excluded_names", "Files to skip", "Какие файлы пропускать", Plain),
    ("adding.exclude_no_extension", "Skip files without an extension", "Пропускать файлы без расширения", Plain),
    ("adding.auto_tmm", "Automatic management of new downloads", "Новые загрузки в\u{a0}автоматическом режиме", Plain),
    ("adding.on_category_change", "When a download's category changes", "Когда у\u{a0}загрузки сменилась категория", Plain),
    ("adding.on_category_folder_change", "When a category's folder changes", "Когда сменилась папка категории", Plain),
    ("adding.on_save_path_change", "When the download folder changes", "Когда сменилась папка загрузок", Plain),
    ("adding.recheck_on_completion", "Check every download again when it completes", "Перепроверять загрузку после завершения", Plain),
    ("adding.copy_torrents_to", "Copy .torrent files of added torrents to", "Копировать .torrent добавленных раздач в", Plain),
    ("adding.copy_finished_to", "Copy .torrent files of finished downloads to", "Копировать .torrent готовых загрузок в", Plain),
    ("adding.remove_mode", "Where deleted files go", "Куда уходят удалённые файлы", Plain),
    ("adding.watch", "Options of the watched folders", "Параметры папок слежения", Whole),
    ("adding.watch_after", "The .torrent file afterwards", "Файл .torrent после добавления", Plain),
    ("dht", "Seeding through a VPN: DHT", "Раздача через VPN: DHT", Plain),
    ("utp", "Seeding through a VPN: UDP connections (uTP)", "Раздача через VPN: соединения по UDP (uTP)", Plain),
    ("air_encryption", "Seeding through a VPN: encryption", "Раздача через VPN: шифрование", Plain),
    ("intake_encryption", "Encryption", "Шифрование", Plain),
    ("intake_dht", "Find peers without a tracker (DHT, PEX)", "Поиск пиров без трекера (DHT, PEX)", Plain),
    ("intake_lsd", "Peers on your home network (LSD)", "Пиры в\u{a0}домашней сети (LSD)", Plain),
    ("intake_upnp", "Open the port on the router (UPnP)", "Открывать порт на роутере (UPnP)", Plain),
    ("intake_utp", "UDP connections (uTP)", "Соединения по UDP (uTP)", Plain),
    ("intake_proxy", "Proxy", "Прокси", Plain),
    ("blocklist", "IP blocklist", "Чёрный список", Link),
    ("banned", "Blocked addresses", "Заблокированные адреса", Plain),
    ("net.add_trackers_enabled", "Add these trackers to new downloads", "Добавлять эти трекеры к\u{a0}новым загрузкам", Plain),
    ("net.add_trackers", "Trackers to add", "Какие трекеры добавлять", Lines),
    ("net.add_trackers_url_enabled", "Add trackers from a list on the web", "Добавлять трекеры из\u{a0}списка по ссылке", Plain),
    ("net.add_trackers_url", "List address", "Адрес списка", Link),
    ("net.announce_all_in_tier", "Ask every tracker of a group at once", "Обращаться ко всем трекерам группы сразу", Plain),
    ("net.announce_all_tiers", "Ask every group at once", "Обращаться ко всем группам сразу", Plain),
    ("net.anonymous", "Anonymous mode", "Анонимный режим", Plain),
    ("net.max_http_announces", "Tracker requests at once", "Запросов к\u{a0}трекерам одновременно", Plain),
    ("net.reannounce_on_address_change", "Tell trackers a new IP or port", "Сообщать трекерам новый IP или порт", Plain),
    ("net.stop_tracker_timeout_secs", "Wait for trackers on stop", "Ждать трекеры при остановке", Secs),
    ("net.system_proxy", "Use the system proxy (HTTP_PROXY, HTTPS_PROXY)", "Использовать системный прокси (HTTP_PROXY, HTTPS_PROXY)", Plain),
    ("net.tracker_enabled", "A tracker on this computer", "Свой трекер на этом компьютере", Plain),
    ("net.tracker_port", "Tracker port", "Порт трекера", Plain),
    ("net.tracker_port_forwarding", "Forward the tracker's port on the router", "Пробрасывать порт трекера на роутере", Plain),
    ("net.validate_https_trackers", "Check HTTPS tracker certificates", "Проверять сертификаты HTTPS-трекеров", Plain),
    ("behaviour.start_paused", "Start with all torrents paused", "Запускаться с\u{a0}раздачами на паузе", Plain),
    ("behaviour.mark_of_the_web", "Mark downloads as from the internet", "Помечать скачанное как полученное из интернета", Plain),
    ("behaviour.max_checking", "Torrents checked at once", "Проверять раздач одновременно", Plain),
    ("behaviour.verify_on_upload", "Seed at once, check each piece on its first upload", "Раздавать сразу, проверяя кусок при первой отдаче", Plain),
    ("behaviour.read_mode", "Read cache", "Кэш чтения", Plain),
    ("behaviour.read_cache_mib", "Read cache: memory for it", "Кэш чтения: памяти под него", Mb),
    ("behaviour.longest_read_kib", "Read cache: longest read", "Кэш чтения: за раз не\u{a0}больше", Kb),
    ("behaviour.dht_bootstrap", "Where the DHT starts", "С\u{a0}каких адресов начинает DHT", Plain),
    ("behaviour.peer_connect_timeout_secs", "Wait for a peer to connect", "Ждать соединения с\u{a0}пиром", Secs),
    ("behaviour.peer_read_write_timeout_secs", "Drop a silent peer after", "Отключать молчащего пира через", Secs),
    ("i2p.enabled", "Peers on I2P (experimental)", "Пиры в\u{a0}сети I2P (экспериментально)", Plain),
    ("i2p.mixed_mode", "I2P and ordinary peers together", "I2P и обычные пиры вместе", Plain),
    ("i2p.pex", "I2P peer exchange", "Обмен пирами в\u{a0}I2P", Plain),
    ("i2p.sam_host", "I2P router address (SAM)", "Адрес маршрутизатора I2P (SAM)", Plain),
    ("i2p.sam_port", "I2P router port (SAM)", "Порт маршрутизатора I2P (SAM)", Plain),
    ("i2p.inbound_quantity", "I2P: inbound tunnels", "I2P: входящих туннелей", Plain),
    ("i2p.outbound_quantity", "I2P: outbound tunnels", "I2P: исходящих туннелей", Plain),
    ("i2p.inbound_length", "I2P: inbound tunnel length", "I2P: длина входящих туннелей", Plain),
    ("i2p.outbound_length", "I2P: outbound tunnel length", "I2P: длина исходящих туннелей", Plain),
    ("i2p.inbound_length_variance", "I2P: inbound length variance", "I2P: разброс длины входящих", Plain),
    ("i2p.outbound_length_variance", "I2P: outbound length variance", "I2P: разброс длины исходящих", Plain),
    // ---- the window's
    ("window.lang", "Language", "Язык", Plain),
    ("window.look", "Window look", "Вид окна", Plain),
    ("window.theme", "Light or dark", "Светлая или тёмная", Plain),
    ("window.appearance", "Colours, fonts and text size", "Цвета, шрифты и размер текста", Whole),
    ("window.layout", "Panels and columns", "Панели и столбцы", Whole),
    ("window.vpn_seeding", "Seed through a VPN", "Раздавать через VPN", Plain),
    ("window.remember_download_folder", "Remember folder", "Запоминать папку", Plain),
    ("window.stats_flow", "Statistics: sent, received or both", "Статистика: отданное, скачанное или всё", Plain),
    ("window.stats_period", "Statistics: period", "Статистика: период", Whole),
    ("window.chart_span", "Speed chart", "График скорости", Whole),
    ("window.speed_tab_span", "Speed tab", "Вкладка «Скорость»", Whole),
    ("window.download_dir", "Download folder", "Папка загрузок", Plain),
    ("window.disk_guard", "Low disk space guard", "Защита от нехватки места", Plain),
    ("window.disk_guard_min_gb", "Minimum free space", "Минимум свободного места", Gb),
    ("window.watch_enabled", "Watch folders", "Следить за папками", Plain),
    ("window.watch_dirs", "Watched folders", "Папки слежения", Plain),
    ("window.eta_seconds", "Seconds in time left", "Секунды в\u{a0}оставшемся времени", Plain),
    ("window.tray", "Close to the tray", "Закрывать в\u{a0}трей", Plain),
    ("window.start_minimized", "Start minimized", "Запускать свёрнутым", Plain),
    ("window.keep_awake", "Prevent sleep while downloading", "Запрещать сон, пока идут загрузки", Plain),
    ("window.behaviour.keep_awake_seeding", "Prevent sleep while seeding", "Запрещать сон, пока идёт отдача", Plain),
    ("window.behaviour.confirm_remove", "Ask before removing torrents", "Спрашивать перед удалением", Plain),
    ("window.behaviour.confirm_exit", "Ask before quitting", "Спрашивать перед выходом", Plain),
    ("window.behaviour.confirm_recheck", "Ask before checking files again", "Спрашивать перед перепроверкой", Plain),
    ("window.behaviour.speed_in_title", "Speeds in the title bar", "Скорость в\u{a0}заголовке окна", Plain),
    ("window.behaviour.speeds.down", "Download speeds in the menu", "Скорости приёма в\u{a0}меню", Kib),
    ("window.behaviour.speeds.up", "Upload speeds in the menu", "Скорости отдачи в\u{a0}меню", Kib),
    ("window.behaviour.speeds.torrent", "Speeds in a torrent's menu", "Скорости в\u{a0}меню раздачи", Kib),
    ("window.behaviour.lock_hash", "Lock password", "Пароль блокировки", Secret),
    ("window.behaviour.updates", "New versions", "Новые версии", Plain),
    ("window.behaviour.refresh_ms", "Refresh the window every", "Обновлять окно каждые", Millis),
    ("window.behaviour.shutdown_timeout_secs", "Wait for trackers when quitting", "Ждать трекеры при выходе", Secs),
    ("window.behaviour.log_file.enabled", "Write the log to a file", "Записывать журнал в\u{a0}файл", Plain),
    ("window.behaviour.log_file.folder", "Log folder", "Папка журнала", Plain),
    ("window.behaviour.log_file.backup", "Start a new file past a size", "Начинать новый файл по размеру", Plain),
    ("window.behaviour.log_file.backup_kib", "New file after", "Новый файл после", Kb),
    ("window.behaviour.log_file.delete_old", "Delete old backups", "Удалять старые копии", Plain),
    ("window.behaviour.log_file.keep", "Log backups kept for", "Срок хранения копий журнала", Plain),
    ("window.behaviour.log_file.unit", "Log backups kept in", "Срок хранения копий считать в", Plain),
    ("window.log_level", "Log detail", "Подробность журнала", Plain),
    ("window.api_enabled", "Local HTTP API", "Локальный HTTP API", Plain),
    ("window.api_port", "Port of the local HTTP API", "Порт локального HTTP API", Plain),
    ("window.notify_done", "Notify: download finished", "Уведомлять: загрузка завершена", Plain),
    ("window.notify_adapter", "Notify: seeding through the VPN stopped", "Уведомлять: раздача через VPN остановилась", Plain),
    ("window.resolve_peer_countries", "Resolve peer countries", "Показывать страны пиров", Plain),
    ("window.resolve_peer_hosts", "Resolve peer host names", "Показывать имена хостов пиров", Plain),
    ("window.rss_refresh_mins", "Check RSS feeds every", "Проверять RSS-ленты каждые", Mins),
    ("window.run_on_done", "Program when a download finishes", "Программа после завершения загрузки", Plain),
    // ---- notifications
    ("alerts.show", "Show notifications", "Показывать уведомления", Plain),
    ("alerts.sound", "Notifications with a sound", "Уведомления со звуком", Plain),
    ("alerts.added", "Notify: torrent added", "Уведомлять: раздача добавлена", Plain),
    ("alerts.io_errors", "Notify: torrent errors", "Уведомлять: ошибки раздач", Plain),
    ("alerts.tracker_errors", "Notify: tracker errors", "Уведомлять: ошибки трекеров", Plain),
    ("alerts.ranks", "Notify: a torrent has grown", "Уведомлять: раздача подросла", Plain),
    ("alerts.console", "Show console window", "Показывать окно консоли", Plain),
    ("alerts.run_on_added", "Program when a torrent is added", "Программа при добавлении раздачи", Plain),
    ("alerts.mail.enabled", "Send an e-mail when a download finishes", "Присылать письмо, когда загрузка готова", Plain),
    ("alerts.mail.from", "E-mail: from", "Письмо: от кого", Plain),
    ("alerts.mail.to", "E-mail: to", "Письмо: кому", Plain),
    ("alerts.mail.server", "E-mail: SMTP server", "Письмо: SMTP-сервер", Plain),
    ("alerts.mail.security", "E-mail: secure connection", "Письмо: защищённое соединение", Plain),
    ("alerts.mail.auth", "E-mail: sign in to the server", "Письмо: вход на сервер", Plain),
    ("alerts.mail.username", "E-mail: user name", "Письмо: имя пользователя", Plain),
    ("alerts.mail.password", "E-mail: password", "Письмо: пароль", Secret),
    ("indexers", "Jackett and Prowlarr (Torznab)", "Jackett и Prowlarr (Torznab)", Plain),
    // ---- the schedule
    ("schedule.enabled", "Other limits on a schedule", "Другие пределы по расписанию", Plain),
    ("schedule.from", "Begins at", "Начало", Plain),
    ("schedule.to", "Ends at", "Конец", Plain),
    ("schedule.days", "Days", "Дни", Days),
    ("schedule.up_kib", "Upload on the schedule", "Отдача по расписанию", Kib),
    ("schedule.down_kib", "Download on the schedule", "Приём по расписанию", Kib),
    // ---- RSS
    ("rss.fetching", "Check feeds automatically", "Проверять ленты автоматически", Plain),
    ("rss.auto_download", "Download by the RSS rules", "Скачивать по правилам RSS", Plain),
    ("rss.download_repacks", "Download REPACK/PROPER episodes", "Скачивать эпизоды REPACK/PROPER", Plain),
    ("rss.max_articles", "Articles kept per feed", "Записей хранить в\u{a0}ленте", Plain),
    ("rss.smart_filters", "Smart episode filter", "Умный фильтр эпизодов", Whole),
    // ---- the Web UI
    ("webui.enabled", "Turn on the Web UI", "Включить веб-интерфейс", Plain),
    ("webui.address", "Listen on", "Слушать адрес", Plain),
    ("webui.port", "Web UI port", "Порт веб-интерфейса", Plain),
    ("webui.upnp", "Forward the port on the router", "Пробрасывать порт на роутере", Plain),
    ("webui.https", "Use HTTPS", "Использовать HTTPS", Plain),
    ("webui.cert_path", "Certificate", "Сертификат", Plain),
    ("webui.key_path", "Key", "Ключ", Plain),
    ("webui.username", "User name", "Имя пользователя", Plain),
    ("webui.password_hash", "Password", "Пароль", Secret),
    ("webui.bypass_local_auth", "No sign-in for this computer", "Без входа с\u{a0}этого компьютера", Plain),
    ("webui.bypass_whitelist_enabled", "No sign-in for these subnets", "Без входа из этих подсетей", Plain),
    ("webui.bypass_whitelist", "Subnets", "Подсети", Plain),
    ("webui.max_auth_fail", "Ban after failed sign-ins", "Блокировать после неудачных входов", Plain),
    ("webui.ban_secs", "Ban for", "Блокировать на", Secs),
    ("webui.session_timeout_secs", "Session timeout", "Время сеанса", Secs),
    ("webui.max_sessions", "Sessions at most", "Сеансов не больше", Plain),
    ("webui.clickjacking", "Block framing by other sites", "Защита от встраивания в\u{a0}чужие сайты", Plain),
    ("webui.csrf", "Cross-site request protection (CSRF)", "Защита от межсайтовых запросов (CSRF)", Plain),
    ("webui.secure_cookie", "Secure cookie over HTTPS", "Защищённый cookie при HTTPS", Plain),
    ("webui.host_validation", "Check the Host header", "Проверять заголовок Host", Plain),
    ("webui.domains", "Server domains", "Домены сервера", Plain),
    ("webui.custom_headers_enabled", "Add HTTP headers", "Добавлять заголовки HTTP", Plain),
    ("webui.custom_headers", "Headers", "Заголовки", Lines),
    ("webui.reverse_proxy", "Behind a reverse proxy", "За обратным прокси", Plain),
    ("webui.trusted_proxies", "Trusted proxies", "Доверенные прокси", Plain),
    ("webui.alt_webui_enabled", "Alternative Web UI", "Другой веб-интерфейс", Plain),
    ("webui.alt_webui_path", "Folder of the alternative Web UI", "Папка другого веб-интерфейса", Plain),
    ("webui.dyndns_enabled", "Update a dynamic DNS name", "Обновлять динамическое DNS-имя", Plain),
    ("webui.dyndns_service", "Dynamic DNS: service", "Динамический DNS: сервис", Plain),
    ("webui.dyndns_domain", "Dynamic DNS: domain name", "Динамический DNS: доменное имя", Plain),
    ("webui.dyndns_username", "Dynamic DNS: user name", "Динамический DNS: имя у\u{a0}сервиса", Plain),
];

/// Values that are words of the program: the setting or the end of its key, the value, English,
/// Russian.
const WORDS: &[(&str, &str, &str, &str)] = &[
    ("share.action", "stop", "Stop", "Остановить"),
    ("share.action", "remove", "Remove from list", "Убрать из списка"),
    ("share.action", "remove_with_files", "Delete with files", "Удалить с\u{a0}файлами"),
    ("share.action", "super_seed", "Super seed", "Суперсид"),
    ("adding.stop_condition", "none", "Never", "Нет"),
    ("adding.stop_condition", "metadata_received", "Metadata received", "Метаданные получены"),
    ("adding.stop_condition", "files_checked", "Files checked", "Файлы проверены"),
    ("adding.content_layout", "original", "Original", "Как в\u{a0}торренте"),
    ("adding.content_layout", "subfolder", "Create subfolder", "Создать подпапку"),
    ("adding.content_layout", "no_subfolder", "Don't create", "Без подпапки"),
    ("_change", "relocate", "Move the files", "Переносить файлы"),
    ("_change", "manual", "Switch to manual", "Переводить в ручной"),
    ("adding.remove_mode", "delete", "Permanently, at once", "Сразу насовсем"),
    ("adding.remove_mode", "recycle_bin", "To the Recycle Bin", "В\u{a0}корзину"),
    ("adding.watch_after", "never", "Rename to .added", "Переименовать в .added"),
    ("adding.watch_after", "if_added", "Delete if it was added", "Удалить, если раздача добавлена"),
    ("adding.watch_after", "always", "Delete in any case", "Удалить в\u{a0}любом случае"),
    ("_encryption", "prefer", "Prefer encryption", "Предпочитать шифрование"),
    ("_encryption", "require", "Encrypted only", "Только с\u{a0}шифрованием"),
    ("_encryption", "allow", "Plain unless the peer asks", "Без шифрования, если пир не просит"),
    ("_encryption", "off", "Never encrypt", "Не шифровать"),
    ("read_mode", "off", "Off", "Выключен"),
    ("read_mode", "asked", "Asked blocks", "Запрошенное"),
    ("read_mode", "ahead", "Read ahead", "Наперёд"),
    ("read_mode", "whole", "Whole pieces", "Кусок целиком"),
    ("window.look", "tablo", "Tablo", "Табло"),
    ("window.look", "classic", "Classic", "Классика"),
    ("window.theme", "system", "Match Windows", "Как в Windows"),
    ("window.theme", "dark", "Dark", "Тёмная"),
    ("window.theme", "light", "Light", "Светлая"),
    ("window.stats_flow", "all", "Both", "Всё"),
    ("window.stats_flow", "sent", "Sent", "Отданное"),
    ("window.stats_flow", "received", "Received", "Скачанное"),
    ("window.behaviour.updates", "auto", "Install", "Устанавливать"),
    ("window.behaviour.updates", "ask", "Tell me", "Сообщать"),
    ("window.behaviour.updates", "off", "Don't check", "Не проверять"),
    ("window.behaviour.log_file.unit", "days", "Days", "Днях"),
    ("window.behaviour.log_file.unit", "months", "Months", "Месяцах"),
    ("window.behaviour.log_file.unit", "years", "Years", "Годах"),
    ("window.log_level", "error", "Errors only", "Только ошибки"),
    ("window.log_level", "warn", "Errors and warnings", "Ошибки и предупреждения"),
    ("window.log_level", "info", "Normal", "Обычный"),
    ("window.log_level", "debug", "Detailed", "Подробный"),
    ("window.log_level", "trace", "Everything", "Всё подряд"),
    ("alerts.mail.security", "none", "None", "Нет"),
    ("alerts.mail.security", "start_tls", "STARTTLS", "STARTTLS"),
    ("alerts.mail.security", "tls", "SSL/TLS", "SSL/TLS"),
    ("webui.dyndns_service", "dyndns", "DynDNS", "DynDNS"),
    ("webui.dyndns_service", "noip", "No-IP", "No-IP"),
];

/// More than this many characters of a value are cut in the middle.
const LONG: usize = 48;

fn known(key: &str) -> Option<&'static (&'static str, &'static str, &'static str, As)> {
    NAMES.iter().find(|(k, ..)| *k == key)
}

/// The name of a setting; a key nobody named here is made readable.
pub(super) fn name(key: &str) -> String {
    if let Some((_, en, ru, _)) = known(key) {
        return L(en, ru).to_owned();
    }
    super::words::capital(&key.rsplit('.').next().unwrap_or(key).replace('_', " "))
}

fn off() -> String {
    L("not set", "не\u{a0}задано").to_owned()
}

fn cut(text: &str) -> String {
    let n = text.chars().count();
    if n <= LONG {
        return text.to_owned();
    }
    // The end of a path says more than its middle.
    let head: String = text.chars().take(LONG / 3).collect();
    let tail: String = text.chars().skip(n - (LONG - LONG / 3 - 1)).collect();
    format!("{head}…{tail}")
}

fn site(link: &str) -> String {
    let rest = ["http://", "https://"].iter().find_map(|s| link.strip_prefix(s));
    match rest {
        Some(rest) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
            cut(host.rsplit('@').next().unwrap_or(host))
        }
        None => cut(link),
    }
}

fn unit(n: &serde_json::Number, en: &'static str, ru: &'static str) -> String {
    format!("{n}\u{a0}{}", L(en, ru))
}

fn value(key: &str, how: As, v: &Value) -> String {
    let lines = |n: usize| count(n as u64, ["line", "lines"], ["строка", "строки", "строк"]);
    match (how, v) {
        (Secret, v) => match v.as_bool() == Some(true) {
            true => L("set", "задан").to_owned(),
            false => L("not set", "не\u{a0}задан").to_owned(),
        },
        (Kib, v) if v.is_null() => L("no limit", "без предела").to_owned(),
        (Limit, v) if v.is_null() => L("no limit", "без предела").to_owned(),
        (_, Value::Null) => off(),
        (_, Value::Bool(on)) => match on {
            true => L("on", "вкл.").to_owned(),
            false => L("off", "выкл.").to_owned(),
        },
        // As it is typed on the page: rounded to MB/s, two limits could read the same.
        (Kib, Value::Number(n)) => unit(n, "KB/s", "КБ/с"),
        (Kb, Value::Number(n)) => unit(n, "KB", "КБ"),
        (Mb, Value::Number(n)) => unit(n, "MB", "МБ"),
        (Gb, Value::Number(n)) => unit(n, "GB", "ГБ"),
        (Mins, Value::Number(n)) => format::duration(n.as_u64().unwrap_or(0).saturating_mul(60)),
        (Secs, Value::Number(n)) => format::duration(n.as_u64().unwrap_or(0)),
        (Millis, Value::Number(n)) => unit(n, "ms", "мс"),
        (_, Value::Number(n)) => match n.as_f64().filter(|_| n.is_f64()) {
            Some(f) => format::ratio(f),
            None => n.to_string(),
        },
        (_, Value::String(s)) if s.trim().is_empty() => off(),
        (Lines, Value::String(s)) => lines(s.lines().filter(|l| !l.trim().is_empty()).count()),
        (Link, Value::String(s)) => site(s.trim()),
        (_, Value::String(s)) if key == "window.lang" => {
            Lang::parse(s).map_or_else(|| s.clone(), |l| l.name().to_owned())
        }
        (_, Value::String(s)) => {
            match WORDS.iter().find(|(k, w, ..)| key.ends_with(k) && w == s) {
                Some((_, _, en, ru)) => L(en, ru).to_owned(),
                None => cut(s.trim()),
            }
        }
        (_, Value::Array(list)) if list.is_empty() => L("none", "нет").to_owned(),
        (Days, Value::Array(list)) => {
            if list.len() == 7 {
                return L("every day", "каждый день").to_owned();
            }
            let days = list.iter().filter_map(|d| usize::try_from(d.as_u64()?).ok());
            days.map(format::weekday_short).collect::<Vec<_>>().join(crate::i18n::comma())
        }
        (_, Value::Array(list)) => {
            let speed = |v: &Value| Some(crate::views::speed_menu::kib(u32::try_from(v.as_u64()?).ok()?));
            let texts: Option<Vec<String>> = match how {
                Kib => list.iter().map(speed).collect(),
                _ => list.iter().map(|v| v.as_str().map(str::to_owned)).collect(),
            };
            let whole = texts.map(|t| t.join(crate::i18n::comma())).filter(|t| t.chars().count() <= LONG);
            whole.unwrap_or_else(|| {
                count(list.len() as u64, ["entry", "entries"], ["запись", "записи", "записей"])
            })
        }
        (_, Value::Object(_)) => L("changed", "изменится").to_owned(),
    }
}

/// What a setting is now and what it would be; None when both would read the same (a long value cut,
/// a key that is not shown) or are many things at once.
pub(super) fn values(c: &BackupChange) -> Option<(String, String)> {
    let how = known(&c.key).map_or(Plain, |k| k.3);
    if how == Whole {
        return None;
    }
    // A key without a name can hold anything: a link in it is shown by its site.
    let how = match (&c.old, &c.new) {
        (Value::String(a), Value::String(b))
            if known(&c.key).is_none() && (a.contains("://") || b.contains("://")) =>
        {
            Link
        }
        _ => how,
    };
    let (old, new) = (value(&c.key, how, &c.old), value(&c.key, how, &c.new));
    (old != new).then_some((old, new))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{api::BackupPart, i18n::{Lang, set_lang}};

    fn change(key: &str, old: Value, new: Value) -> BackupChange {
        BackupChange { part: BackupPart::Settings, key: key.into(), old, new }
    }

    fn walk(key: String, v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                for (k, v) in m {
                    let key = if key.is_empty() { k.clone() } else { format!("{key}.{k}") };
                    walk(key, v, out);
                }
            }
            _ => out.push(key),
        }
    }

    /// Fails when a setting was added and has no name in `NAMES`: the preview of an import would
    /// show its key.
    #[test]
    fn every_setting_that_travels_has_a_name() {
        let mut keys = Vec::new();
        let engine = bolttorrent_core::engine::settings_out(&Default::default()).unwrap().0;
        let app: bolttorrent_services::AppSettings = serde_json::from_value(json!({
            "theme": "", "after_done": "nothing", "download_dir": "", "interface": "",
            "config_path": "", "data_dir": "",
        }))
        .unwrap();
        let mut window = serde_json::to_value(app).unwrap();
        for own in bolttorrent_services::OWN_WINDOW {
            window.as_object_mut().unwrap().remove(own);
        }
        walk(String::new(), &Value::Object(engine), &mut keys);
        for (part, v) in [
            ("window", window),
            ("alerts", serde_json::to_value(bolttorrent_services::Alerts::default()).unwrap()),
            ("rss", serde_json::to_value(crate::api::RssOptions::default()).unwrap()),
            ("schedule", serde_json::to_value(bolttorrent_services::Schedule::default()).unwrap()),
            ("webui", serde_json::to_value(crate::api::WebUiSettings::default()).unwrap()),
        ] {
            walk(part.into(), &v, &mut keys);
        }
        // Taken out of every copy before it is compared.
        let hidden = ["webui.dyndns_password", "webui.dyndns_password_dpapi"];
        let missing: Vec<&String> =
            keys.iter().filter(|k| known(k).is_none() && !hidden.contains(&k.as_str())).collect();
        assert!(missing.is_empty(), "name these settings in NAMES: {missing:?}");
        let mut seen = std::collections::HashSet::new();
        for (key, ..) in NAMES {
            assert!(seen.insert(key), "{key} is named twice");
        }
    }

    #[test]
    fn values_read_as_on_the_pages() {
        let _g = crate::i18n::TEST_LOCK.lock();
        set_lang(Lang::En);
        let of = |key: &str, a: Value, b: Value| values(&change(key, a, b));
        let is = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(of("net.anonymous", json!(false), json!(true)), is("off", "on"));
        assert_eq!(of("upload_limit_kib", json!(null), json!(500)), is("no limit", "500\u{a0}KB/s"));
        assert_eq!(of("share.action", json!("stop"), json!("remove")), is("Stop", "Remove from list"));
        assert_eq!(of("intake_encryption", json!("prefer"), json!("off")), is("Prefer encryption", "Never encrypt"));
        assert_eq!(of("default_ratio_limit", json!(2.0), json!(null)).unwrap().1, "no limit");
        assert_eq!(of("schedule.days", json!([0, 1, 2, 3, 4, 5, 6]), json!([0, 6])), is("every day", "Sun, Sat"));
        assert_eq!(of("window.watch_dirs", json!([]), json!(["D:\\In"])), is("none", "D:\\In"));
        assert_eq!(of("behaviour.read_mode", json!("off"), json!("ahead")), is("Off", "Read ahead"));
        let speeds = of("window.behaviour.speeds.up", json!([]), json!([750, 20480]));
        assert_eq!(speeds, is("none", "750\u{a0}KB/s, 20\u{a0}MB/s"));
        assert_eq!(
            of("behaviour.read_cache_mib", json!(64), json!(256)),
            is("64\u{a0}MB", "256\u{a0}MB")
        );
        set_lang(Lang::Ru);
        assert_eq!(of("window.theme", json!("light"), json!("dark")), is("Светлая", "Тёмная"));
        assert_eq!(of("behaviour.max_checking", json!(3), json!(1)), is("3", "1"));
        set_lang(Lang::En);
    }

    /// Addresses with somebody's key in them, tokens in headers and passwords never show.
    #[test]
    fn keys_and_passwords_do_not_show() {
        let _g = crate::i18n::TEST_LOCK.lock();
        set_lang(Lang::En);
        let secret = "s3cretkey";
        for (key, v) in [
            ("net.add_trackers", format!("https://t.example/{secret}/announce\n")),
            ("net.add_trackers_url", format!("https://t.example/list?key={secret}")),
            ("blocklist", format!("https://me:{secret}@lists.example/p2p?key={secret}")),
            ("webui.custom_headers", format!("Authorization: {secret}")),
            ("some.new_link", format!("https://t.example/{secret}")),
        ] {
            let (old, new) = values(&change(key, json!(""), json!(v))).unwrap();
            assert!(!new.contains(secret), "{key}: {new}");
            assert_eq!(old, "not set", "{key}");
        }
        let (old, new) = values(&change("webui.password_hash", json!(false), json!(true))).unwrap();
        assert_eq!((old.as_str(), new.as_str()), ("not set", "set"));
        // Two lists of the same length read the same: only that it changes is said.
        assert_eq!(values(&change("net.add_trackers", json!("a"), json!("b"))), None);
        assert_eq!(values(&change("window.layout", json!({}), json!({"a": 1}))), None);
        assert_eq!(name("rules.some_new_thing"), "Some new thing");
    }
}
