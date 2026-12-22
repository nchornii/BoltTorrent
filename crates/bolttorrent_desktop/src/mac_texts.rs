//! The window's words on a Mac. Every text stands next to its use as `L("English", "Русский")`,
//! written for Windows; here are the few that name a part of Windows and what a Mac says
//! instead. `i18n::L` looks every text up here, then writes the shortcuts in it the Mac's way
//! (`crate::keys`). A text put together with `format!` goes through `i18n::here`.
//!
//! The tests keep this list whole: each text on the left is still in the sources, and no text
//! of the sources that names a part of Windows is missing from it.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::{cell::RefCell, collections::HashMap, sync::LazyLock};

/// What the window says on Windows, and on a Mac.
#[rustfmt::skip]
const TEXTS: &[(&str, &str)] = &[
    // ---- the theme, the motion (Settings → Appearance, the title bar, the palette)
    ("Theme: Match Windows", "Theme: Match macOS"),
    ("Тема: как в Windows", "Тема: как в macOS"),
    ("Theme: Match Windows — click to switch (Ctrl+Shift+T)", "Theme: Match macOS — click to switch (⇧⌘T)"),
    ("Тема: как в Windows — переключить (Ctrl+Shift+T)", "Тема: как в macOS — переключить (⇧⌘T)"),
    ("Match Windows", "Match macOS"),
    ("Как в Windows", "Как в macOS"),
    ("As Windows", "As macOS"),
    ("«As Windows» follows «Show animations». «Less» keeps the fades and drops the movement.",
     "«As macOS» follows «Reduce motion» in Accessibility. «Less» keeps the fades and drops the movement."),
    ("«Как в\u{a0}Windows»\u{a0}— по настройке «Показывать анимацию». «Меньше»\u{a0}— без движения, только плавная смена",
     "«Как в\u{a0}macOS»\u{a0}— по настройке «Уменьшение движения». «Меньше»\u{a0}— без движения, только плавная смена"),
    ("Not now: with less motion (above, or Windows' «Show animations» off) the wheel moves a step at once.",
     "Not now: with less motion (above, or macOS' «Reduce motion») the wheel moves a step at once."),
    ("Сейчас не действует: при сокращённой анимации (выше или «Показывать анимацию» в\u{a0}Windows) колесо прокручивает сразу на шаг",
     "Сейчас не действует: при сокращённой анимации (выше или «Уменьшение движения» в\u{a0}macOS) колесо прокручивает сразу на шаг"),

    // ---- Settings → General
    ("Language, startup, tray, sleep, confirmations, .torrent files", "Language, login, menu bar, sleep, confirmations, .torrent files"),
    ("Язык, запуск, трей, сон компьютера, подтверждения, .torrent", "Язык, вход в систему, строка меню, сон, подтверждения, .torrent"),
    ("Startup and tray", "Login and menu bar"),
    ("Запуск и трей", "Вход в систему и строка меню"),
    ("What happens when you sign in to Windows and when you close the window",
     "What happens when you log in, and the icon next to the clock"),
    ("Что происходит при входе в Windows и когда вы закрываете окно",
     "Что происходит при входе в систему и значок рядом с часами"),
    ("Close to the tray", "Icon in the menu bar"),
    ("Закрывать в\u{a0}трей", "Значок в\u{a0}строке меню"),
    ("Закрывать в трей", "Значок в строке меню"),
    ("The close button hides the window and BoltTorrent keeps seeding and downloading. Quit from the tray icon's menu.",
     "Quick commands and the last downloads next to the clock. With or without it the red button only hides the window: BoltTorrent goes on working, and a click in the Dock brings it back. ⌘Q quits."),
    ("Кнопка закрытия прячет окно, а BoltTorrent продолжает раздавать и качать. Выйти\u{a0}— через меню значка в\u{a0}трее",
     "Быстрые команды и последние загрузки рядом с\u{a0}часами. С\u{a0}ним и\u{a0}без него красная кнопка только прячет окно: BoltTorrent продолжает работать, щелчок в\u{a0}Dock возвращает окно. Выйти\u{a0}— ⌘Q"),
    ("Start with Windows", "Open at login"),
    ("Запускать вместе с\u{a0}Windows", "Открывать при входе"),
    ("Запуск с Windows", "Открывать при входе"),
    ("Start minimized", "Open without the window"),
    ("Запускать свёрнутым", "Открывать без окна"),
    ("Only the tray icon shows; click it to open the window.",
     "At login and by hand: only the icons in the Dock and the menu bar show. A click in the Dock opens the window."),
    ("Виден только значок в\u{a0}трее; щелчок по нему открывает окно",
     "И\u{a0}при входе, и\u{a0}вручную: видны только значки в\u{a0}Dock и\u{a0}в\u{a0}строке меню. Щелчок в\u{a0}Dock открывает окно"),
    ("The window starts minimized to the taskbar.", "At login and by hand: only the icon in the Dock shows; a click on it opens the window."),
    ("Окно открывается свёрнутым на панель задач", "И\u{a0}при входе, и\u{a0}вручную: виден только значок в\u{a0}Dock, щелчок по нему открывает окно"),
    ("Keeps the computer awake in the middle of a transfer. The screen can still turn off",
     "Keeps the Mac awake in the middle of a transfer. The screen can still turn off, and a closed lid still puts a laptop to sleep"),
    ("Не даёт компьютеру уснуть посреди загрузки или отдачи. Экран при этом может гаснуть",
     "Не даёт Маку уснуть посреди загрузки или отдачи. Экран при этом может гаснуть, а закрытая крышка ноутбука всё равно его усыпит"),
    ("What the title bar shows and how to lock the window with a password", "What the menu bar shows and how to lock the window with a password"),
    ("Что видно в заголовке и как запереть окно паролем", "Что видно в строке меню и как запереть окно паролем"),
    ("Speeds in the title bar", "Speeds in the menu bar"),
    ("Скорость в\u{a0}заголовке окна", "Скорость в\u{a0}строке меню"),
    ("On the taskbar button too.", "Next to BoltTorrent's icon by the clock."),
    ("И\u{a0}на кнопке в\u{a0}панели задач", "Рядом со\u{a0}значком BoltTorrent у\u{a0}часов"),
    ("How torrents start and what Windows knows about downloaded files", "How torrents start and what macOS knows about downloaded files"),
    ("Как раздачи ведут себя при запуске и что Windows знает о скачанных файлах", "Как раздачи ведут себя при запуске и что macOS знает о скачанных файлах"),
    ("Windows and Office then warn before opening such files (SmartScreen, Protected View).",
     "macOS then checks such files and asks before it opens one for the first time (Gatekeeper)."),
    ("Тогда Windows и Office предупредят перед открытием таких файлов (SmartScreen, защищённый просмотр)",
     "Тогда macOS проверит такой файл и\u{a0}спросит, прежде чем открыть его в\u{a0}первый раз (Gatekeeper)"),
    ("Couldn't ask Windows which files open in BoltTorrent.", "Couldn't ask macOS which files open in BoltTorrent."),
    ("Не удалось узнать у Windows, какие файлы открывает BoltTorrent.", "Не удалось узнать у macOS, какие файлы открывает BoltTorrent."),
    ("Asking Windows…", "Asking macOS…"),
    ("Спрашиваем Windows…", "Спрашиваем macOS…"),
    ("Windows remembers that a file came from the internet. Before opening it, Windows and Office warn you or open it read-only.",
     "macOS remembers that a file came from the internet. Before it opens such a file for the first time, it checks it and asks you."),
    ("Windows запоминает, что файл пришёл из интернета. Перед открытием Windows и Office предупредят или откроют его только для чтения.",
     "macOS запоминает, что файл пришёл из интернета. Прежде чем открыть его в первый раз, она проверит файл и спросит вас."),

    // ---- updates
    ("Downloaded in the background and installed when you quit BoltTorrent, or while it sits in the tray and nothing downloads.",
     "BoltTorrent tells about a new version; it is downloaded from the project's page."),
    ("Скачиваются в\u{a0}фоне и ставятся, когда вы выходите из BoltTorrent или он спрятан в\u{a0}трей и ничего не качает",
     "BoltTorrent сообщает о\u{a0}новой версии, скачать её можно на странице проекта"),

    // ---- files and the Trash
    ("Files in the Recycle Bin can be restored. If one doesn't fit there, Windows asks before deleting it; at a share limit or from the Web UI it stays.",
     "Files in the Trash can be restored. A disk without a Trash keeps its files."),
    ("Из корзины файлы можно вернуть. Если файл туда не\u{a0}помещается, Windows спросит, удалять ли его, а\u{a0}по пределу раздачи и\u{a0}из Web\u{a0}UI он останется",
     "Из Корзины файлы можно вернуть. На диске, где Корзины нет, файлы остаются"),
    ("To the Recycle Bin", "To the Trash"),
    ("В\u{a0}корзину", "В\u{a0}Корзину"),
    (" Its files go to the Recycle Bin; what doesn't fit there stays on disk.", " Its files go to the Trash; what can't go there stays on disk."),
    (" Their files go to the Recycle Bin; what doesn't fit there stays on disk.", " Their files go to the Trash; what can't go there stays on disk."),
    (" Её файлы окажутся в\u{a0}корзине, а\u{a0}что туда не\u{a0}поместится, останется на\u{a0}диске.",
     " Её файлы окажутся в\u{a0}Корзине, а\u{a0}что туда не\u{a0}попадёт, останется на\u{a0}диске."),
    (" Их файлы окажутся в\u{a0}корзине, а\u{a0}что туда не\u{a0}поместится, останется на\u{a0}диске.",
     " Их файлы окажутся в\u{a0}Корзине, а\u{a0}что туда не\u{a0}попадёт, останется на\u{a0}диске."),
    ("Windows does not let the files be read. Check the folder's permissions",
     "macOS does not let the files be read. Check the folder's permissions, and BoltTorrent in System Settings → Privacy & Security → Files & Folders"),
    ("Windows не даёт открыть файлы. Проверьте права на папку",
     "macOS не даёт открыть файлы. Проверьте права на папку и доступ BoltTorrent: Системные настройки → Конфиденциальность и безопасность → Файлы и папки"),

    // ---- notifications and programs
    ("Windows notifications", "Notifications"),
    ("Уведомления Windows", "Уведомления"),
    ("A program and its parameters, such as C:\\Tools\\notify.exe \"%N\". Empty: off.",
     "An app or a script and its parameters, such as /usr/local/bin/notify \"%N\". Empty: off."),
    ("Программа и её параметры, например C:\\Tools\\notify.exe \"%N\". Пусто\u{a0}— выключено",
     "Программа или скрипт и\u{a0}параметры, например /usr/local/bin/notify \"%N\". Пусто\u{a0}— выключено"),
    ("Such as C:\\Tools\\unpack.cmd \"%F\": %F is the file or the torrent's folder, %D the save folder. Empty: off.",
     "Such as ~/bin/unpack.sh \"%F\": %F is the file or the torrent's folder, %D the save folder. Empty: off."),
    ("Например, C:\\Tools\\unpack.cmd \"%F\": %F\u{a0}— файл или папка раздачи, %D\u{a0}— папка сохранения. Пусто\u{a0}— выключено",
     "Например, ~/bin/unpack.sh \"%F\": %F\u{a0}— файл или папка раздачи, %D\u{a0}— папка сохранения. Пусто\u{a0}— выключено"),
    ("\"C:\\Tools\\added.exe\" \"%N\" \"%L\"", "\"/usr/local/bin/added\" \"%N\" \"%L\""),
    ("\"C:\\Tools\\done.exe\" \"%N\" \"%F\"", "\"/usr/local/bin/done\" \"%N\" \"%F\""),
    ("The values also come as BOLTTORRENT_NAME, BOLTTORRENT_FOLDER, BOLTTORRENT_HASH, BOLTTORRENT_CONTENT, BOLTTORRENT_CATEGORY and BOLTTORRENT_TAGS. cmd.exe, PowerShell and other shells are refused as the program: point it at your own .exe, .cmd or .bat. Script hosts (python, wscript, bash, node…) get names and paths only in these variables, never in their arguments, because they can run an argument as code.",
     "The values also come as BOLTTORRENT_NAME, BOLTTORRENT_FOLDER, BOLTTORRENT_HASH, BOLTTORRENT_CONTENT, BOLTTORRENT_CATEGORY and BOLTTORRENT_TAGS. Point it at an app or at a script file you made executable (chmod +x). Script hosts (python, bash, node…) get names and paths only in these variables, never in their arguments, because they can run an argument as code."),
    ("Значения приходят и в\u{a0}переменных BOLTTORRENT_NAME, BOLTTORRENT_FOLDER, BOLTTORRENT_HASH, BOLTTORRENT_CONTENT, BOLTTORRENT_CATEGORY и BOLTTORRENT_TAGS. cmd.exe, PowerShell и другие оболочки программой не принимаются: укажите свой .exe, .cmd или .bat. Интерпретаторы скриптов (python, wscript, bash, node…) получают названия и пути только в\u{a0}этих переменных, не в\u{a0}аргументах: аргумент они могут выполнить как код",
     "Значения приходят и в\u{a0}переменных BOLTTORRENT_NAME, BOLTTORRENT_FOLDER, BOLTTORRENT_HASH, BOLTTORRENT_CONTENT, BOLTTORRENT_CATEGORY и BOLTTORRENT_TAGS. Укажите приложение или файл скрипта, который можно запускать (chmod +x). Интерпретаторы скриптов (python, bash, node…) получают названия и пути только в\u{a0}этих переменных, не в\u{a0}аргументах: аргумент они могут выполнить как код"),
    ("With the name and password below. The password is kept encrypted for your Windows user (DPAPI), never as plain text.",
     "With the name and password below. The password is kept encrypted with a key from your login keychain, never as plain text."),
    ("С\u{a0}именем и паролем ниже. Пароль хранится зашифрованным для вашей учётной записи Windows (DPAPI), а не открытым текстом",
     "С\u{a0}именем и паролем ниже. Пароль хранится зашифрованным, ключ\u{a0}— в\u{a0}вашей связке ключей «Вход»"),
    ("Set. Kept encrypted for your Windows user; type a new one to change it.",
     "Set. Kept encrypted with a key from your login keychain; type a new one to change it."),
    ("Задан. Хранится зашифрованным для вашей учётной записи Windows; введите новый, чтобы сменить",
     "Задан. Хранится зашифрованным, ключ\u{a0}— в\u{a0}вашей связке ключей «Вход»; введите новый, чтобы сменить"),
    ("The service needs it as it is, so it is kept, encrypted for your Windows user.",
     "The service needs it as it is, so it is kept, encrypted with a key from your login keychain."),
    ("Сервису он нужен как есть, поэтому он хранится\u{a0}— зашифрованным для вашей учётной записи Windows",
     "Сервису он нужен как есть, поэтому он хранится\u{a0}— зашифрованным, с\u{a0}ключом в\u{a0}вашей связке ключей «Вход»"),

    // ---- the network
    ("Windows decides where the traffic goes.", "macOS decides where the traffic goes."),
    ("Куда идёт трафик, решает Windows.", "Куда идёт трафик, решает macOS."),
    ("Follow Windows", "Follow macOS"),
    ("Как решит Windows", "Как решит macOS"),

    // ---- moving over from qBittorrent
    ("Close qBittorrent first (its tray icon → Exit): it saves its list when it quits.",
     "Quit qBittorrent first (⌘Q): it saves its list when it quits."),
    ("Сначала закройте qBittorrent (значок в\u{a0}трее → «Выход»): он сохраняет список при выходе",
     "Сначала завершите qBittorrent (⌘Q): он сохраняет список при выходе"),

    // ---- Python for the search plugins
    ("The chosen python.exe doesn't run", "The chosen Python doesn't run"),
    ("Выбранный python.exe не запускается", "Выбранный Python не запускается"),
    ("BoltTorrent never installs it. Install it from python.org (tick \u{201c}Add python.exe to PATH\u{201d}), then press \u{201c}Look again\u{201d}.",
     "BoltTorrent never installs it. Install it from python.org or with Homebrew (brew install python), then press \u{201c}Look again\u{201d}."),
    ("BoltTorrent его не ставит. Установите с python.org (отметьте «Add python.exe to PATH») и нажмите «Найти снова».",
     "BoltTorrent его не ставит. Установите с python.org или через Homebrew (brew install python) и нажмите «Найти снова»."),
    ("Choose python.exe\u{2026}", "Choose Python\u{2026}"),
    ("Выбрать python.exe\u{2026}", "Выбрать Python\u{2026}"),

    // ---- paths
    ("Enter an http(s):// address or the full path to a file, such as C:\\Lists\\blocklist.p2p.",
     "Enter an http(s):// address or the full path to a file, such as /Users/you/Lists/blocklist.p2p."),
    ("Нужен адрес http(s):// или полный путь к файлу, например C:\\Lists\\blocklist.p2p.",
     "Нужен адрес http(s):// или полный путь к файлу, например /Users/you/Lists/blocklist.p2p."),
    ("https://… or C:\\Lists\\blocklist.p2p", "https://… or /Users/you/list.p2p"),
    ("https://… или C:\\Lists\\blocklist.p2p", "https://… или /Users/you/list.p2p"),
    ("C:\\certs\\fullchain.pem", "/Users/you/certs/fullchain.pem"),
    ("C:\\certs\\privkey.pem", "/Users/you/certs/privkey.pem"),
    ("D:\\Downloads · 25e6438e…3a09", "~/Downloads · 25e6438e…3a09"),
];

static TABLE: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| TEXTS.iter().copied().collect());

/// The text as a Mac says it, for a text that stays for the life of the program or is kept by
/// the caller: what changes comes from this module and stays.
pub fn of(text: &str) -> &str {
    if let Some(mac) = TABLE.get(text) {
        return mac;
    }
    if !names_keys(text) {
        return text;
    }
    thread_local! {
        static SEEN: RefCell<HashMap<String, &'static str>> = RefCell::default();
    }
    SEEN.with_borrow_mut(|seen| {
        if let Some(mac) = seen.get(text) {
            return *mac;
        }
        let mac: &'static str = Box::leak(crate::keys::shown(text).into_boxed_str());
        seen.insert(text.to_owned(), mac);
        mac
    })
}

/// The same for a text put together with numbers and names, which differs every time.
pub fn made(text: String) -> String {
    let mut text = if names_keys(&text) { crate::keys::shown(&text) } else { text };
    for (win, mac) in [("Recycle Bin", "Trash"), ("Windows", "macOS")] {
        if text.contains(win) {
            text = text.replace(win, mac);
        }
    }
    text
}

fn names_keys(text: &str) -> bool {
    ["Ctrl+", "Alt+", "Shift+", "Del"].iter().any(|k| text.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Rust source of the window but this file and the tests, as (its name, its text).
    fn sources() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                    continue;
                }
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                let test = name.contains("test") || p.to_string_lossy().contains("input_tests");
                if name.ends_with(".rs") && name != "mac_texts.rs" && !test {
                    let text = std::fs::read_to_string(&p).unwrap();
                    // what stands in a file's own tests is not shown to anybody
                    let text = text.split("\n#[cfg(test)]\nmod tests").next().unwrap();
                    out.push((name, text.to_owned()));
                }
            }
        }
        let mut out = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        assert!(out.len() > 50);
        out
    }

    /// A text as the source writes it.
    fn written(text: &str) -> String {
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\u{a0}', "\\u{a0}")
            .replace('\u{201c}', "\\u{201c}")
            .replace('\u{201d}', "\\u{201d}")
            .replace('\u{2026}', "\\u{2026}")
    }

    #[test]
    fn every_text_here_is_still_in_the_window() {
        let all: Vec<String> = sources()
            .into_iter()
            .map(|(_, t)| t.replace('…', "\\u{2026}").replace('“', "\\u{201c}").replace('”', "\\u{201d}"))
            .collect();
        for (win, mac) in TEXTS {
            let w = format!("\"{}\"", written(win));
            assert!(all.iter().any(|t| t.contains(&w)), "no longer in the window: {win}");
            assert_ne!(win, mac);
        }
    }

    /// The texts that name a part of Windows: here with a Mac's words, or known to be seen on
    /// Windows alone.
    #[test]
    fn no_text_of_windows_is_left() {
        /// Seen on Windows alone, or not words for the user.
        const WINDOWS_ONLY: &[&str] = &[
            // rows and buttons a Mac does not have
            "Windows default apps",
            "Приложения по умолчанию в\\u{a0}Windows",
            "If the switches above don't stick, make BoltTorrent the default in Windows Settings.",
            "Если переключатели выше не сработали: назначить BoltTorrent вручную в\\u{a0}параметрах Windows",
            "Windows 11's backdrop shows a hint of the wallpaper's colour through the window.",
            "Фон Windows 11: сквозь окно чуть проступает цвет обоев",
            "This version of Windows has no Mica; the window stays opaque.",
            "В\\u{a0}этой версии Windows нет Mica\\u{a0}— окно остаётся непрозрачным",
            "The Windows 11 material: the window's background takes a faint tint of the desktop picture behind it.",
            "Материал Windows 11: фон окна слегка окрашивается цветом картинки рабочего стола за ним.",
            "Off: Alt shows it for a while, as in other Windows programs.",
            "Выкл.: Alt ненадолго показывает её, как в\\u{a0}других программах Windows",
            // a rule of Windows, said on a Mac as well: names are checked by it everywhere
            "Windows keeps this name for a device",
            "Это имя Windows оставляет для устройства",
            // windows, not Windows
            "Windows and search",
            "Windows",
        ];
        /// Files whose words are for Windows, or go through `i18n::here` or the engine's list.
        const OTHER: &[&str] = &[
            "sys.rs", "shell.rs", "tray.rs", "cli.rs", "engine_ru.rs", "present.rs", "demo.rs",
            "demo_search.rs", "demo_settings_file.rs", "keys.rs", "theme.rs", "mac.rs",
            "web_texts.rs",
        ];
        let literal = regex::Regex::new(r#""((?:[^"\\\n]|\\.)*)""#).unwrap();
        let word = regex::Regex::new(
            r"Windows|Explorer|Проводник|Recycle Bin|\b[Тт]ре[йяе]\b|\btray\b|taskbar|панел[ьи] задач|DPAPI|\.exe\b|[A-Z]:\\\\",
        )
        .unwrap();
        let known: std::collections::HashSet<String> =
            TEXTS.iter().map(|(w, _)| written(w)).collect();
        let mut left = Vec::new();
        for (name, text) in sources() {
            if OTHER.contains(&name.as_str()) {
                continue;
            }
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") || code.contains("tracing::") {
                    continue;
                }
                // a list of words to search by, a text that is put together
                let near = lines[i.saturating_sub(7)..=i].concat();
                if near.contains("KEYWORDS")
                    || near.contains(".keywords(")
                    || near.contains("fn section_keywords(")
                    || near.contains("here(")
                {
                    continue;
                }
                for c in literal.captures_iter(line) {
                    let t = &c[1];
                    let key = t
                        .replace('…', "\\u{2026}")
                        .replace('“', "\\u{201c}")
                        .replace('”', "\\u{201d}");
                    if word.is_match(t)
                        && t.contains(' ')
                        && t.len() < 600
                        && !known.contains(&key)
                        && !WINDOWS_ONLY.contains(&t)
                    {
                        left.push(format!("{name}:{}: {t}", i + 1));
                    }
                }
            }
        }
        assert!(left.is_empty(), "a Mac would say:\n{}", left.join("\n"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn shortcuts_and_made_texts_are_the_macs() {
        assert_eq!(of("Settings (Ctrl+,)"), "Settings (⌘,)");
        assert_eq!(of("Settings (Ctrl+,)"), "Settings (⌘,)");
        assert_eq!(of("Air"), "Air");
        assert_eq!(of("To the Recycle Bin"), "To the Trash");
        assert_eq!(
            made("Removed, files in the Recycle Bin: 3".into()),
            "Removed, files in the Trash: 3"
        );
    }
}
