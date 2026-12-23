//! What people type when they look for a setting: other words for it, plain wishes and what
//! qBittorrent calls it, in both languages at once (a Russian window is searched in English too).
//! A row is found by its title, keywords and hint without being here; it needs a line only when
//! people call it something else. Small letters, «е» for «ё» is not needed; wishes apart by `|`,
//! the shorter ones win when they are all that was typed (`ask`). Each id must be a row some page
//! draws: a test looks.

use crate::i18n::L;
use parking_lot::Mutex;

/// (the row's id, what it is asked for as).
const SAYINGS: &[(&str, &str)] = &[
    // ---- General
    ("set-lang-row", "язык|русский|английский|перевод|language|russian|english|translation"),
    (
        "set-tray",
        "свернуть в трей|крестик|закрыть окно|работать в фоне|не закрывать программу|прятать|\
         close to tray|background|keep running|hide",
    ),
    (
        "set-autostart",
        "автозапуск|автозагрузка|запускать при включении компьютера|запуск с windows|\
         start with windows|startup|boot|autostart|launch at login",
    ),
    ("set-minimized", "запускать свёрнутым|start minimized"),
    (
        "set-keep-awake",
        "не спать|не засыпать|сон|спящий режим|гибернация|компьютер засыпает|\
         sleep|don't sleep|keep awake|hibernate|computer sleeps",
    ),
    ("set-awake-seeding", "не спать при раздаче|sleep while seeding"),
    ("set-confirm-remove", "подтверждение удаления|не спрашивать при удалении|confirm delete|ask before removing"),
    ("set-confirm-exit", "подтверждение выхода|ask before quitting"),
    ("set-speed-title", "скорость в заголовке|speed in title bar"),
    (
        "set-lock-row",
        "пароль|заблокировать|спрятать от других|от детей|password|lock|hide from others",
    ),
    ("set-motw", "smartscreen|windows предупреждает|warning when opening"),
    (
        "set-assoc-torrent",
        "открывать торренты|программа по умолчанию|ассоциации|файлы torrent|\
         default program|open torrent files|associations",
    ),
    ("set-assoc-magnet", "magnet|магнит|магнет ссылки|ссылки из браузера|links from the browser"),
    (
        "set-update-mode",
        "обновление|обновить|автообновление|новая версия|update|upgrade|new version|auto update",
    ),
    (
        "set-export-row",
        "экспорт|резервная копия|бэкап|сохранить настройки|новый компьютер|перенести на другой компьютер|\
         export|backup|save settings|new computer",
    ),
    ("set-import-row", "импорт настроек|восстановить настройки|загрузить настройки|import settings|restore settings"),
    (
        crate::model::QB_ROW,
        "qbittorrent|кубит|перейти с qbittorrent|импорт торрентов|другой клиент|перенести раздачи|\
         move from qbittorrent|migrate|import torrents|another client",
    ),
    (
        "set-reset-row",
        "сбросить|сбросить все|сброс|сбросить настройки|вернуть как было|по умолчанию|начать заново|\
         reset|reset everything|reset all|defaults|start over",
    ),
    ("set-data-row", "папка программы|где хранятся настройки|appdata|where settings are kept|data folder"),
    ("set-start-paused", "не запускать раздачи|запускать на паузе|start paused|nothing at start"),
    // ---- Appearance
    (
        "set-text-row",
        "крупнее|увеличить|мелко|мелкий текст|плохо видно|масштаб|размер шрифта|мельче|\
         bigger text|bigger|larger|smaller|zoom|scale|font size",
    ),
    (
        "set-look-mode-row",
        "темная тема|светлая тема|ночная тема|темный режим|темный|dark theme|dark mode|light theme|light mode|night mode",
    ),
    ("set-presets-row", "тема|темы|цвета|раскраска|скин|theme|themes|colors|colours|skin"),
    ("set-look-row", "вид как в qbittorrent|классический вид|интерфейс|look|classic view|interface"),
    ("set-accent-row", "цвет|цвет кнопок|акцент|color|colour|accent"),
    ("set-density-row", "компактно|высота строк|плотнее|compact|row height|denser"),
    ("set-font-row-text", "шрифт|font"),
    ("set-motion-row", "анимация|анимации|движение|мельтешит|animation|animations|motion|reduce motion"),
    #[cfg(not(target_os = "macos"))] // no such backdrop there
    ("set-mica", "прозрачность|фон окна|transparency|blur"),
    // ---- Layout
    ("lay-columns-row", "колонки|столбцы|columns"),
    ("lay-tiles-row", "плитки|tiles|widgets"),
    ("lay-insp-row", "панель справа|подробности справа|right panel|details panel"),
    ("lay-win-details", "отдельное окно|separate window"),
    // ---- Notifications
    (
        "set-al-show",
        "уведомления|не показывать уведомления|всплывающие окна|не отвлекать|\
         notifications|no notifications|pop-ups|do not disturb",
    ),
    #[cfg(not(target_os = "macos"))] // a Mac asks about sounds in System Settings
    ("set-al-sound", "звук|звуки|без звука|тихие уведомления|громко|sound|sounds|mute|silent"),
    (
        "set-al-on-done",
        "запустить программу|скрипт|распаковать|после загрузки|run a program|script|unpack|unrar|when done",
    ),
    ("set-al-mail", "почта|письмо|e-mail|email|mail"),
    // ---- Downloads
    (
        "set-dl-dir",
        "папка|сменить папку|изменить папку|куда сохранять|куда качать|куда скачивается|папка сохранения|другой диск|путь|\
         folder|download folder|where to save|save path|download location|another drive",
    ),
    ("set-dl-remember-folder", "последняя папка|помнить папку|last folder|remember folder"),
    (
        "set-move",
        "перенести готовые|переместить скачанное|готовые в другую папку|move finished|move completed|when completed",
    ),
    (
        "set-dl-after-row",
        "закрыть после загрузки|выйти после загрузки|выключить после загрузки|выключить компьютер|закрыть программу|\
         exit when done|quit when done|exit app|close when finished|shut down when done|auto-shutdown",
    ),
    ("set-disk-guard", "место на диске|мало места|диск заполнен|disk space|disk full|free space"),
    (
        "set-dl-dialog",
        "добавлять сразу|окно добавления|без вопросов|add dialog|add without asking",
    ),
    ("set-dl-paused", "добавлять остановленными|не начинать сразу|add paused|don't start automatically"),
    ("set-cat-new", "категория|категории|папка для фильмов|сериалы отдельно|category|categories|folder for films"),
    ("set-watch-on", "следить за папкой|автоматически добавлять|watch folder|monitored folder|add automatically"),
    (
        "set-dl-masks",
        "txt|исключить файлы|не качать txt|лишние файлы|расширения|реклама|\
         skip files|exclude files|excluded file names|extensions|samples",
    ),
    ("set-dl-layout-row", "подпапка|без папки|не создавать папку|subfolder|no subfolder|content layout"),
    ("set-incomplete", "временная папка|незавершенные|недокачанное|temporary folder|incomplete"),
    ("set-parts-folder", "части|куски|невыбранные файлы|невыбранных|unwanted|unselected|partfile|skipped files|parts"),
    ("set-incomplete-ext", "!qb|part|недокачанные файлы|incomplete extension"),
    ("set-preallocate", "выделять место|фрагментация|preallocate|pre-allocate|allocate"),
    ("set-dl-recheck", "проверка хеша|перепроверить|recheck|verify"),
    ("set-dl-remove-row", "корзина|удалять насовсем|удаление файлов|recycle bin|trash|delete files"),
    ("set-dl-tmm-row", "автоматический режим|менеджер торрентов|переезжать с категорией|torrent management|tmm"),
    // ---- Speed
    (
        "set-num-Down",
        "скорость|лимит|ограничить скорость|ограничить загрузку|забивает интернет|тормозит интернет|скорость загрузки|\
         speed|limit|download limit|limit speed|bandwidth|internet is slow",
    ),
    (
        "set-num-Up",
        "скорость|лимит|ограничить отдачу|скорость отдачи|speed|limit|upload limit|limit upload|upload speed",
    ),
    (
        "set-num-AltUp",
        "тихий режим|не мешать играть|игры|звонки|черепаха|альтернативные ограничения|\
         quiet mode|turtle|alternative rate limits|games|calls",
    ),
    (
        "set-sch-on",
        "ночью|ночь|по ночам|днем медленнее|расписание|по часам|планировщик|\
         at night|night|schedule|scheduler|by hours",
    ),
    // ---- Queue and seeding
    (
        "set-num-Downloads",
        "очередь|сколько качать сразу|по одному|одновременные загрузки|queue|one at a time|maximum active downloads",
    ),
    (
        "set-ratio-row",
        "не раздавать|не отдавать|не сидировать|прекратить раздачу|остановить раздачу|рейтинг|ратио|сколько раздавать|\
         не отдавать никому|don't seed|no seeding|stop seeding|ratio|share ratio|seeding limits",
    ),
    ("set-num-SeedTime", "время раздачи|сколько часов раздавать|seeding time|stop seeding after"),
    ("set-num-Seeds", "сколько раздач сразу|одновременные раздачи|maximum active uploads|seeds at once"),
    (
        "set-share-action-row",
        "удалять после раздачи|убирать готовые|удалять торрент|auto remove|remove finished|delete after seeding",
    ),
    ("set-slow", "медленные торренты|slow torrents"),
    // ---- Network
    ("set-in-port-row", "порт|сменить порт|проброс порта|port|change port|port forwarding|listening port"),
    (
        "set-in-reach",
        "порт закрыт|закрытый порт|проверить порт|порт открыт|никто не подключается|мало пиров|\
         port closed|port is closed|check port|port check|is my port open|nobody connects",
    ),
    ("set-in-upnp", "открыть порт|роутер|проброс порта|open port|router"),
    (
        "set-in-adapter",
        "vpn|впн|только через vpn|привязать к vpn|сетевая карта|интерфейс|\
         only through vpn|bind to vpn|kill switch|network interface",
    ),
    (
        "set-enc-intake-row",
        "шифрование|провайдер|провайдер режет|скрыть от провайдера|encryption|isp|hide from isp",
    ),
    ("set-num-PeersGlobal", "пиры|сколько пиров|максимум соединений|peers|maximum connections|too many connections"),
    ("set-net-addtr", "добавить трекеры|свои трекеры|список трекеров|add trackers|trackers|tracker list"),
    // ---- Privacy
    ("set-proxy", "прокси|socks|тор|proxy|tor"),
    ("set-net-anon", "анонимно|анонимность|anonymous|anonymity"),
    ("set-blocklist", "черный список|блокировка ip|ipfilter|ip filter|block ip"),
    // ---- Remote access
    (
        "set-web-on",
        "телефон|с телефона|из браузера|удаленно|управлять издалека|планшет|веб интерфейс|\
         phone|from my phone|tablet|browser|remote|remotely|web ui",
    ),
    ("set-api", "api|vlc|скрипты|scripts"),
    ("set-remote", "другой компьютер|сервер|сидбокс|nas|server|seedbox|another computer"),
    // ---- Search and RSS
    ("set-plug-row", "плагины|поисковые плагины|поиск торрентов|где искать|plugins|search plugins|search sites"),
    ("set-rss-open-row", "rss|ленты|подписка|новые серии|feeds|subscribe|new episodes"),
    // ---- Advanced
    ("set-open-log-row", "журнал|лог|посмотреть ошибки|log|see the errors"),
    ("set-log-file", "файл журнала|файл лога|log file"),
    ("set-read-mode-row", "кэш|жесткий диск|нагрузка на диск|cache|hard disk|disk load"),
    ("set-num-RefreshMs", "процессор|нагрузка на процессор|cpu|processor"),
];

/// What row `id` is asked for as (empty: only what the row says itself).
pub fn of(id: &str) -> &'static str {
    let said = SAYINGS.iter().find(|(i, _)| *i == id).map_or("", |(_, w)| w);
    match EXAMPLES.iter().position(|e| *e == id) {
        Some(n) => with_example(n, said),
        None => said,
    }
}

/// What the search says when nothing answers.
pub fn another_way() -> &'static str {
    // translators: three examples of what to type, in this order: a slower speed at night, no seeding, larger text. Any words
    // your readers would use, in quotation marks: the search finds exactly these.
    L(
        "Say it another way: “at night”, “don't seed”, “bigger text”. Or try one of these",
        "Попробуйте сказать иначе: «ночью», «не раздавать», «крупнее». Или одно из этих слов",
    )
}

/// The rows the examples of `another_way` lead to, in their order.
const EXAMPLES: [&str; 3] = ["set-sch-on", "set-ratio-row", "set-text-row"];

/// `said` and the example the window's language has for that row: the lines above are English and Russian,
/// and a window that says «éjszaka» has to understand it.
fn with_example(n: usize, said: &'static str) -> &'static str {
    static KEPT: Mutex<Vec<(&'static str, usize, &'static str)>> = Mutex::new(Vec::new());
    let words = another_way();
    let mut kept = KEPT.lock();
    if let Some((_, _, whole)) = kept.iter().find(|(w, i, _)| *w == words && *i == n) {
        return whole;
    }
    let whole = match quoted(words).nth(n).map(str::to_lowercase) {
        Some(own) if !said.split('|').any(|w| w == own) => &*format!("{said}|{own}").leak(),
        _ => said,
    };
    kept.push((words, n, whole));
    whole
}

/// What stands in quotation marks of any language.
fn quoted(text: &str) -> impl Iterator<Item = &str> {
    const OPENS: [char; 5] = ['“', '„', '«', '「', '『'];
    const CLOSES: [char; 5] = ['”', '“', '»', '」', '』'];
    let mut rest = text;
    std::iter::from_fn(move || {
        let from = rest.find(OPENS)?;
        let inside = &rest[from + rest[from..].chars().next()?.len_utf8()..];
        let to = inside.find(CLOSES)?;
        rest = &inside[to + inside[to..].chars().next()?.len_utf8()..];
        Some(inside[..to].trim())
    })
}

/// The ids of the table.
#[cfg(test)]
pub fn ids() -> impl Iterator<Item = &'static str> {
    SAYINGS.iter().map(|(id, _)| *id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_three_examples_and_understands_them() {
        let _lang = crate::i18n::TEST_LOCK.lock();
        for lang in crate::i18n::Lang::packed() {
            crate::i18n::set_lang(lang);
            let words: Vec<_> = quoted(another_way()).map(str::to_lowercase).collect();
            assert_eq!(words.len(), EXAMPLES.len(), "{lang:?}: {}", another_way());
            for (id, w) in EXAMPLES.iter().zip(&words) {
                assert!(of(id).split('|').any(|x| x == w), "{lang:?}: «{w}» leads to {id}");
            }
        }
        crate::i18n::set_lang(crate::i18n::Lang::En);
        assert_eq!(quoted("Mondd: „éjszaka”, „ne”. 「夜」").collect::<Vec<_>>(), ["éjszaka", "ne", "夜"]);
        assert_eq!(quoted("no marks").count(), 0);
    }

    #[test]
    fn a_row_stands_once_and_each_wish_says_something() {
        let mut seen = std::collections::HashSet::new();
        for (id, wishes) in SAYINGS {
            assert!(seen.insert(id), "{id} stands twice");
            for w in wishes.split('|') {
                assert_eq!(w, w.trim(), "{id}");
                assert!(!w.is_empty() && !w.contains("  "), "{id}: «{w}»");
                assert_eq!(w, w.to_lowercase(), "{id}: small letters");
            }
        }
    }
}
