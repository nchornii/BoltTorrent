//! What the engine says, in the reader's words.

use super::*;

/// When a file from a link that failed is asked for again.
pub fn asked_again(r: &DirectRetry) -> String {
    if r.in_secs == 0 {
        return L("trying again now", "пробуем снова").to_owned();
    }
    let time = soon(r.in_secs);
    Lf!("trying again in {time}", "попробуем снова через {time}")
}

/// A short wait that is watched: in seconds under a minute.
pub fn soon(secs: u64) -> String {
    match secs {
        0..60 => Lf!("{n} s", "{n} с", n = secs),
        _ => duration(secs),
    }
}

/// A tracker's or a torrent's error in plain words. Network errors come from the OS in its own
/// wording, and the common ones read better said simply; the rest goes through
/// [`engine_text`]. Where a view keeps the original in a tooltip, it stays there.
pub fn human_error(text: &str) -> String {
    let host = text
        .split_once(" · ")
        .map(|(h, _)| h)
        .filter(|h| !h.is_empty() && !h.contains(char::is_whitespace) && !h.contains('·'));
    let say = |s: &str| match host {
        Some(h) => format!("{h}{colon}{s}", colon = crate::i18n::colon()),
        None => s.to_owned(),
    };
    let rest = match host {
        Some(h) => &text[h.len() + " · ".len()..],
        None => text,
    };
    // A torrent's own trouble first: its text may mention a path or a size that looks like a
    // network word.
    if let Some(s) = whole_text(rest) {
        return say(&s);
    }
    let t = rest.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["actively refused", "10061", "connection refused"]) {
        return say(L(
            "the tracker refuses connections",
            "трекер не принимает соединения",
        ));
    }
    if has(&["timed out", "timedout", "time out", "timeout", "10060"]) {
        return say(L(
            "the tracker did not answer in time",
            "трекер не ответил вовремя",
        ));
    }
    if has(&[
        "no such host",
        "failed to lookup",
        "looking up",
        "dns",
        "name resolution",
        "11001",
    ]) {
        return say(L(
            "the tracker's address was not found",
            "не найден адрес трекера",
        ));
    }
    if has(&["certificate", "tls", "ssl"]) {
        return say(L(
            "secure connection failed",
            "ошибка защищённого соединения",
        ));
    }
    if has(&["unreachable", "10051", "10065"]) {
        return say(L("the tracker can't be reached", "трекер недоступен"));
    }
    if has(&["reset by peer", "10054", "broken pipe"]) {
        return say(L(
            "the tracker dropped the connection",
            "трекер оборвал соединение",
        ));
    }
    // The library's words when the other side hung up or never spoke, address and all.
    if t.starts_with("error sending request") || has(&["connection closed before message"]) {
        return say(L(
            "no answer from the tracker",
            "трекер не ответил на запрос",
        ));
    }
    // The tracker answered, but with an error of its own: its words are kept.
    if let Some(code) = rest.strip_prefix("tracker responded with HTTP ") {
        return say(&Lf!("the tracker answered with HTTP {code}", "трекер ответил ошибкой HTTP {code}"));
    }
    let refusal = rest
        .strip_prefix("tracker returned failure. Failure reason: ")
        .or_else(|| rest.strip_prefix("remote errored: "));
    if let Some(why) = refusal {
        return say(&Lf!("the tracker refused: {why}", "трекер отказал: {why}"));
    }
    say(&engine_text(rest))
}

/// The download session's start with its list (issue #12): the title bar, the status bar, the
/// big card and the tray say its step and how far it got, so a long start does not look like a
/// hang. «Loading torrents 1250 / 3163 · 40%».
pub fn startup_text(s: &Startup) -> String {
    let (done, total) = (s.done.min(s.total), s.total);
    let part = percent(startup_part(s).into());
    match s.step {
        StartupStep::Opening => L("Opening the network…", "Открываем сеть…").to_owned(),
        StartupStep::Loading => Lf!(
            "Loading torrents {done} / {total} · {part}",
            "Открываем раздачи: {done} из {total} · {part}",
        ),
        StartupStep::Checking => Lf!(
            "Checking torrents {done} / {total} · {part}",
            "Проверяем раздачи: {done} из {total} · {part}",
        ),
    }
}

/// Its short form, for a narrow title bar: «1250 / 3163».
pub fn startup_short(s: &Startup) -> String {
    match s.step {
        StartupStep::Opening => L("Opening…", "Открываем…").to_owned(),
        _ => format!("{} / {}", s.done.min(s.total), s.total),
    }
}

/// How far its step got, 0..=1, for a bar: none while the session opens.
pub fn startup_part(s: &Startup) -> f32 {
    match s.step {
        StartupStep::Opening => 0.0,
        _ => s.done.min(s.total) as f32 / s.total.max(1) as f32,
    }
}

/// The rest of it, for a tooltip: the time left, the download it is at, and where the downloads
/// are. «About 2 min left · now: Ubuntu 24.04» and «Waiting to load 1913 · waiting for check
/// 12 · checking 2 · ready 1100 · seeding 136».
pub fn startup_details(s: &Startup) -> String {
    let mut now = Vec::new();
    if let Some(secs) = s.eta_secs {
        now.push(Lf!("About {time} left", "Осталось около {time}", time = duration(secs.max(1))));
    }
    if let Some(name) = &s.current {
        now.push(Lf!("now: {name}", "сейчас: {name}"));
    }
    let where_ = [
        (s.load_waiting, L("waiting to load", "ещё не открыты")),
        (s.check_waiting, L("waiting for check", "ждут проверки")),
        (s.checking, L("checking", "проверяются")),
        (s.ready, L("ready", "готовы")),
        (s.seeding, L("seeding", "раздаются")),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| format!("{what} {n}"))
    .collect::<Vec<_>>()
    .join(" · ");
    let mut lines: Vec<String> = Vec::new();
    if !now.is_empty() {
        lines.push(upper_first(&now.join(" · ")));
    }
    if !where_.is_empty() {
        lines.push(upper_first(&where_));
    }
    lines.join("\n")
}

/// What the engine said (an error, a notice), in the reader's words. The engine writes
/// English, as a chain of reasons "outer: inner: cause"; in another language each link it sends
/// often is said in that one, and a link it does not know keeps the engine's words (a reason in
/// English beats none). A path or a name in it stays as it is.
pub fn engine_text(text: &str) -> String {
    let text = text.trim();
    if let Some(s) = whole_text(text) {
        return s;
    }
    if lang() == Lang::En {
        return text.to_owned();
    }
    let parts: Vec<String> = text
        .split(": ")
        .enumerate()
        .map(|(i, part)| match part_text(part) {
            // Only the first link starts the sentence.
            Some(said) if i > 0 => after_colon(&said),
            Some(said) => said,
            None => part.to_owned(),
        })
        .collect();
    parts.join(crate::i18n::colon())
}

/// What went wrong and no more, for a place without room for the sentence: the last link of the
/// chain («не удалось записать "a.mkv": на диске нет места» → «на диске нет места»), or the
/// beginning of a sentence that has its numbers and its advice after it.
pub fn error_brief(text: &str) -> String {
    if files_missing(text) {
        return L("the files do not match", "файлы не совпадают").to_owned();
    }
    // The system's own words are a sentence with a number: in English the cause is said shorter.
    if lang() == Lang::En
        && let Some(cause) = os_error(text.trim())
        && DISK_CAUSES.contains(&cause)
    {
        return cause.to_owned();
    }
    let said = engine_text(text);
    let brief = match whole_text(text.trim()) {
        Some(whole) => whole.split([':', '.', '：', '。']).next().map(str::to_owned),
        None => said.rsplit(crate::i18n::colon()).next().map(str::to_owned),
    };
    let brief = brief.map(|b| b.trim().trim_end_matches(crate::i18n::STOPS).to_owned());
    after_colon(&brief.filter(|b| !b.is_empty()).unwrap_or(said))
}

/// The causes a disk has, as [`os_error`] says them in English on either system.
const DISK_CAUSES: [&str; 8] = [
    "the disk is full",
    "no access",
    "the file is in use",
    "file not found",
    "folder not found",
    "the drive is not ready",
    "the disk is read-only",
    "the disk could not be read or written",
];

/// `s` to follow a colon: its first letter in lower case, unless it starts a name or an
/// abbreviation ("HTTP", "TorrentVPN", "E:\").
pub fn after_colon(s: &str) -> String {
    let word = s.split_whitespace().next().unwrap_or("");
    let mut chars = word.chars();
    let plain = matches!(
        (chars.next(), chars.next()),
        (Some(a), Some(b)) if a.is_uppercase() && b.is_lowercase()
    ) && !chars.any(char::is_uppercase);
    if !plain {
        return s.to_owned();
    }
    let mut chars = s.chars();
    chars
        .next()
        .map(|a| a.to_lowercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The engine's messages that are one sentence with colons inside, which [`engine_text`] must
/// not cut at them: they are said whole, in English too where the engine's numbers would read
/// badly (raw byte counts).
fn whole_text(text: &str) -> Option<String> {
    if let Some(said) = no_file_window(text) {
        return Some(said);
    }
    // librqbit, a torrent set to seed only whose files are gone or changed.
    if let Some(rest) = text.strip_prefix("The files do not match the torrent: verified ") {
        let (done, rest) = rest.split_once(" of ")?;
        let (total, _) = rest.split_once(" bytes")?;
        let (done, total) = (bytes(done.parse().ok()?), bytes(total.parse().ok()?));
        return Some(Lf!(
            "The files do not match the torrent: {done} of {total} verified. Choose the folder with the complete original files and check again",
            "Файлы не совпадают с торрентом: сверено {done} из {total}. Укажите папку с полными исходными файлами и проверьте снова",
        ));
    }
    // bolttorrent_core's engine/trust.rs: a piece taken on trust that failed before its upload
    // (issue #21). The names of the files stay as they are.
    if lang() == Lang::En {
        return None;
    }
    // "a.mkv, b.mkv and 3 more"
    let more = |files: &str| match files.rsplit_once(" and ").map(|(head, n)| (head, n.strip_suffix(" more"))) {
        Some((head, Some(n))) => Lf!("{head} and {n} more", "{head} и ещё {n}"),
        _ => files.to_owned(),
    };
    if let Some(rest) = text.strip_prefix("Piece ")
        && let Some((piece, rest)) = rest.split_once(" in ")
    {
        let rest = rest.strip_suffix(". Nothing of it was sent. All files are checked again")?;
        if let Some(files) = rest.strip_suffix(" did not match its hash before upload") {
            return Some(Lf!(
                "Piece {piece} in {files} did not match its hash before upload. Nothing of it was sent. All files are checked again",
                "Кусок {piece} в {files} не совпал с хешем перед отдачей. Из него ничего не отправлено. Все файлы проверяются заново",
                files = more(files),
            ));
        }
        let (files, why) = rest.split_once(" could not be read before upload (")?;
        return Some(Lf!(
            "Piece {piece} in {files} could not be read before upload ({why}). Nothing of it was sent. All files are checked again",
            "Кусок {piece} в {files} не прочитался перед отдачей ({why}). Из него ничего не отправлено. Все файлы проверяются заново",
            files = more(files),
            why = why.strip_suffix(')').unwrap_or(why),
        ));
    }
    if text.trim_end_matches('.') == "Expected a magnet: link" {
        return Some(L("Expected a magnet: link", "Нужна magnet-ссылка").to_owned());
    }
    // bolttorrent_core's check of a folder for Air (`Analysis::problem`).
    if let Some(rest) = text.strip_prefix("In ")
        && let Some((folder, rest)) = rest.split_once(", found ")
        && let Some((found, rest)) = rest.split_once(" of ")
        && let Some((total, rest)) = rest.split_once(" files. ")
    {
        let parts: Vec<String> = rest
            .split("; ")
            .map(|part| {
                if let Some(names) = part.strip_prefix("missing files: ") {
                    Lf!("missing files: {names}", "нет файлов: {names}", names = more(names))
                } else if let Some(names) = part.strip_prefix("size mismatch: ") {
                    Lf!("size mismatch: {names}", "другой размер: {names}", names = more(names))
                } else {
                    part.to_owned()
                }
            })
            .collect();
        return Some(Lf!(
            "In {folder}, found {found} of {files}. {parts}",
            "В {folder} найдено {found} из {files}. {parts}",
            files = count(total.parse().ok()?, ["file", "files"], ["файла", "файлов", "файлов"]),
            parts = upper_first(&parts.join("; ")),
        ));
    }
    // A port fallback ("Air port 51413 is reserved or in use. Using port 50122."; without
    // "Air" for the regular network, and with "Intake" in journals up to 2.2.0).
    if let Some((of, rest)) = text.split_once(" is reserved or in use. Using port ")
        && let Some((whose, old)) = of.rsplit_once(' ')
    {
        let new = rest.trim_end_matches('.');
        let tab = match whose {
            "Air port" => L("Air", "Эфир"),
            "Port" | "Intake port" => "BoltTorrent",
            _ => return None,
        };
        return Some(if !cfg!(windows) {
            Lf!("Port {old} is in use: {tab} listens on port {new}", "Порт {old} занят: {tab} слушает порт {new}")
        } else {
            Lf!(
                "Port {old} is in use or reserved by Windows: {tab} listens on port {new}",
                "Порт {old} занят или зарезервирован Windows: {tab} слушает порт {new}",
            )
        });
    }
    None
}

/// `s` with its first letter in upper case.
fn upper_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(a) => a.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// One link of the engine's chain of reasons in the reader's words; None for one not known here.
fn part_text(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('.');
    // What a move of single files left (bolttorrent_core's engine/moves/files.rs): the reason
    // first, then the way out.
    const LEFT: &[(&str, &str)] = &[
        (
            ". Close the program that holds it, or delete it yourself; Check again tries at once",
            ". Закройте программу, которая его держит, или удалите его сами; «Проверить снова» \
             попробует сразу",
        ),
        // Of a download taken off the list: nothing to check again.
        (
            ". Close the program that holds it, or delete it yourself",
            ". Закройте программу, которая его держит, или удалите его сами",
        ),
        (". Delete it if you do not need it", ". Удалите его, если он не нужен"),
        (
            ". Its other files move once that is done; Check again tries at once",
            ". Остальные файлы перенесутся после этого; «Проверить снова» попробует сразу",
        ),
    ];
    for (en, ru) in LEFT {
        if let Some(why) = s.strip_suffix(en) {
            let why = part_text(why).unwrap_or_else(|| why.to_owned());
            return Some(format!("{why}{}", L(en, ru)));
        }
    }
    const FIXED: &[(&str, &str)] = &[
        ("Engine stopped", "Движок остановлен"),
        // What a move of single files left (bolttorrent_core's engine/moves).
        ("A move of its files cannot be ended", "Перенос файлов не удаётся закончить"),
        (
            "The original of a moved file is still open in another program. Try again in a few \
             minutes",
            "Оригинал перенесённого файла ещё открыт в другой программе. Попробуйте через \
             несколько минут",
        ),
        (
            "its copy was renamed or moved since, so it is not deleted",
            "его копию с тех пор переименовали или перенесли, поэтому он не удалён",
        ),
        (
            "the file has another name in the torrent now, so it is not deleted",
            "у файла теперь другое имя в торренте, поэтому он не удалён",
        ),
        (
            "the download has its file there again, so it is not deleted",
            "загрузка снова держит там свой файл, поэтому он не удалён",
        ),
        // The import from qBittorrent (bolttorrent_services::qb_import).
        (
            "qBittorrent is open. Close it first",
            "qBittorrent открыт. Сначала закройте его",
        ),
        (
            "it saves its list when it quits",
            "он сохраняет список при выходе",
        ),
        ("The import is already running", "Перенос уже идёт"),
        (
            "There is no qBittorrent on this computer",
            "На этом компьютере нет qBittorrent",
        ),
        ("qBittorrent's list is empty", "Список qBittorrent пуст"),
        // BEP 52 (v2 and hybrid torrents) and the torrent creator.
        ("Torrent creation cancelled", "Создание торрента отменено"),
        ("Invalid web seed URL", "Неверный адрес HTTP-источника"),
        ("Magnet link has no info hash", "В magnet-ссылке нет хеша"),
        (
            "no peer sent the v2 piece layers of this torrent",
            "ни один пир не прислал хеши v2 этого торрента",
        ),
        (
            "the peers did not send all piece layers",
            "пиры прислали не все хеши v2",
        ),
        (
            "a v2 torrent needs a piece size that is a power of two of at least 16 KiB",
            "торренту v2 нужен размер куска — степень двойки, не меньше 16 КБ",
        ),
        // Renaming files of a download (bolttorrent_core::disk) and the piece order.
        ("Type a name", "Введите имя"),
        (
            "A name cannot contain any of \\/:*?\"<>|",
            "В имени не может быть знаков \\/:*?\"<>|",
        ),
        (
            "A name cannot contain control characters",
            "В имени не может быть управляющих символов",
        ),
        (
            "A name cannot end with a dot or a space",
            "Имя не может кончаться точкой или пробелом",
        ),
        (
            "A name cannot end with .!qB, which marks unfinished files",
            "Имя не может кончаться на .!qB: так помечаются недокачанные файлы",
        ),
        ("The name is too long", "Слишком длинное имя"),
        // The ending of unfinished files (bolttorrent_core::disk::validate_incomplete_suffix).
        (
            "The ending of unfinished files must start with a dot",
            "Окончание недокачанных файлов начинается с точки",
        ),
        ("Type the ending after the dot", "Допишите окончание после точки"),
        (
            "The ending of unfinished files can be 24 characters at most",
            "Окончание недокачанных файлов может быть не длиннее 24 знаков",
        ),
        (
            "The ending cannot contain any of \\/:*?\"<>|",
            "В окончании не может быть знаков \\/:*?\"<>|",
        ),
        (
            "The ending cannot contain spaces or control characters",
            "В окончании не может быть пробелов и управляющих символов",
        ),
        ("The ending cannot end with a dot", "Окончание не может кончаться точкой"),
        (
            "This ending would let an unfinished file run or open on a double click",
            "С таким окончанием недокачанный файл запустится или откроется двойным щелчком",
        ),
        (
            "Finished files have this ending. Choose one that no file has, such as .part",
            "Такое окончание бывает у готовых файлов. Выберите другое, например .part",
        ),
        (
            "Choose a file or a folder to rename",
            "Выберите файл или папку",
        ),
        (
            "No such file or folder in the torrent",
            "В торренте нет такого файла или папки",
        ),
        (
            "Air only seeds, it has no pieces to download",
            "Эфир только раздаёт, качать ему нечего",
        ),
        (
            "Files seeded in Air are never renamed. Air seeds your originals as they are",
            "Файлы Эфира не переименовываются: Эфир раздаёт ваши оригиналы как есть",
        ),
        ("Internal error", "Внутренняя ошибка"),
        ("Torrent error", "Ошибка раздачи"),
        ("Torrent not found in the list", "Раздачи нет в списке"),
        (
            "It is not kept any more. Add it again",
            "Прошло больше десяти минут. Добавьте её заново",
        ),
        (
            "Torrent is not open in the session",
            "Раздача не открыта в сессии",
        ),
        (
            "The torrent is not open in the session yet. Try again in a moment",
            "Раздача ещё не открыта в сессии. Попробуйте чуть позже",
        ),
        (
            "The download waits for its turn to load. Try again in a moment",
            "Торрент ещё не открыт после запуска. Попробуйте чуть позже",
        ),
        ("Torrent is not running", "Раздача не запущена"),
        ("Torrent is still being checked", "Раздача ещё проверяется"),
        ("Torrent is in an error state", "У раздачи ошибка"),
        ("Torrent metadata unavailable", "Нет данных торрента"),
        (
            "Could not add torrent to the session",
            "Не удалось добавить торрент в сессию",
        ),
        ("Could not pause torrent", "Не удалось поставить на паузу"),
        ("Could not start torrent", "Не удалось запустить"),
        (
            "Saved .torrent file does not match the record",
            "Сохранённый .torrent-файл не совпадает с записью",
        ),
        (
            "The .torrent file contains no files",
            "В .torrent-файле нет файлов",
        ),
        ("File not found", "Не найден файл"),
        ("File not found in torrent", "Такого файла нет в торренте"),
        ("Path not found", "Путь не найден"),
        ("Invalid path", "Неверный путь"),
        ("Invalid magnet link", "Неверная magnet-ссылка"),
        ("Expected a magnet", "Нужна magnet-ссылка"),
        (
            "Magnet link has no BitTorrent v1 info hash",
            "В magnet-ссылке нет хеша BitTorrent v1",
        ),
        (
            "Could not fetch magnet metadata within 60 seconds",
            "За минуту никто не прислал список файлов",
        ),
        (
            "Could not fetch magnet metadata",
            "Не удалось получить данные по magnet-ссылке",
        ),
        (
            "The session did not return magnet metadata",
            "Сессия не вернула данные по magnet-ссылке",
        ),
        (
            "Could not download .torrent file",
            "Не удалось скачать .torrent-файл",
        ),
        (
            "The server did not send the .torrent file within 60 seconds",
            "Сервер не прислал .torrent-файл за 60 секунд",
        ),
        (
            "The link gives something other than a .torrent file, most often a web page or a sign-in page",
            "По ссылке не .torrent-файл, а что-то другое, чаще всего веб-страница или страница входа",
        ),
        ("Corrupt .torrent file", "Повреждённый .torrent-файл"),
        ("Could not start the download session", "Сеть не запустилась"),
        // As journals up to 2.2.0 have it.
        ("Could not start Intake session", "Сеть не запустилась"),
        ("Could not start session", "Сессия не запустилась"),
        (
            "Could not find a free TCP and UDP port",
            "Не нашлось свободного порта TCP и UDP",
        ),
        ("Adapter address changed", "Сменился адрес адаптера"),
        ("No adapter is chosen for Air", "Для Эфира не выбран адаптер"),
        (
            "Choose an adapter or use system routing",
            "Выберите адаптер или обычную маршрутизацию",
        ),
        (
            "Binding to a network adapter is available only on Windows",
            "Привязка к адаптеру есть только в Windows",
        ),
        ("Could not create torrent", "Не удалось создать торрент"),
        (
            "Torrent created but could not be added to Air",
            "Торрент создан, но в Эфир не добавился",
        ),
        (
            "Torrent created but could not be added to the list",
            "Торрент создан, но в список не добавился",
        ),
        // "Mark as complete" and the check of pieces before upload (bolttorrent_core's
        // engine/trust.rs, issues #21 and #29).
        (
            "Marked complete by hand. Each piece is checked before it is uploaded",
            "Отмечено завершённой без проверки. Каждый кусок проверяется перед первой отдачей",
        ),
        (
            "Not changed, another of the torrents cannot be marked complete",
            "Не изменено: другую раздачу нельзя отметить завершённой",
        ),
        (
            "Only downloads can be marked complete",
            "Завершёнными можно отмечать только загрузки",
        ),
        ("Its files are being moved", "Её файлы сейчас переносятся"),
        (
            "None of the chosen files has data to seed",
            "Ни у одного выбранного файла нет данных для раздачи",
        ),
        (
            "None of its pieces lies wholly in files of their full size",
            "Ни один кусок не лежит целиком в файлах полного размера",
        ),
        (
            "The torrent is not in its session yet. Try again in a moment",
            "Раздача ещё не открыта. Попробуйте чуть позже",
        ),
        (
            "Could not check the files again",
            "Не удалось заново проверить файлы",
        ),
    ];
    if let Some((en, ru)) = FIXED.iter().find(|(en, _)| *en == s) {
        return Some(L(en, ru).to_owned());
    }
    if let Some(said) = crate::engine_ru::say(s) {
        return Some(said);
    }
    // bolttorrent_core's sizes: "Not enough room in D:\\ (12.4 GB needed, 3.1 GB free)".
    if let Some((folder, sizes)) = s
        .strip_prefix("Not enough room in ")
        .and_then(|r| r.strip_suffix(" free)")?.rsplit_once(" ("))
        && let Some((needed, free)) = sizes.split_once(" needed, ")
    {
        let here = |size: &str| {
            let Some((n, unit)) = size.split_once(' ') else { return size.to_owned() };
            let at = ["B", "KB", "MB", "GB", "TB"].iter().position(|u| *u == unit);
            let unit = at.map_or(unit, |i| crate::format::units()[i]);
            format!("{}\u{a0}{unit}", crate::format::decimal(n.to_owned()))
        };
        return Some(Lf!(
            "Not enough room in {folder}: {needed} needed, {free} free",
            "В {folder} не хватает места: нужно {needed}, свободно {free}",
            needed = here(needed),
            free = here(free),
        ));
    }
    // What follows these is a path or a name, kept as it is.
    const LEAD: &[(&str, &str)] = &[
        ("Could not read ", "Не удалось прочитать "),
        ("Could not save ", "Не удалось сохранить "),
        ("Could not create ", "Не удалось создать "),
        ("Could not move ", "Не удалось переместить "),
        ("Could not copy ", "Не удалось скопировать "),
        ("Could not delete ", "Не удалось удалить "),
        ("Could not write ", "Не удалось записать "),
        ("error writing to ", "Не удалось записать "),
        ("Could not check ", "Не удалось проверить "),
        ("Air already seeds it from ", "Она уже раздаётся через VPN из "),
        ("Invalid .torrent file", "Неверный .torrent-файл"),
        (
            "Could not open a free TCP and UDP port",
            "Не нашлось свободного порта TCP и UDP",
        ),
        ("Could not open ", "Не удалось открыть "),
        (
            "The original of a moved file stays at ",
            "Не удалён оригинал перенесённого файла ",
        ),
    ];
    for (en, ru) in LEAD {
        if let Some(rest) = s.strip_prefix(en) {
            return Some(match *en {
                // The parser's detail and the session's name add nothing.
                "Invalid .torrent file" | "Could not open a free TCP and UDP port" => {
                    L(en, ru).to_owned()
                }
                _ => format!("{}{rest}", L(en, ru)),
            });
        }
    }
    os_error(s).map(str::to_owned)
}

/// Windows' own reason ("Access is denied. (os error 5)") in the reader's words, for the codes the
/// engine meets on files and sockets.
pub(super) fn os_error(s: &str) -> Option<&'static str> {
    let code = s
        .rsplit_once("(os error ")?
        .1
        .strip_suffix(')')?
        .parse::<u32>()
        .ok()?;
    // A Mac's own numbers end before 110, those of Linux before 134. The demo speaks as Windows
    // everywhere: a full disk is its 112 (a host that is down on Linux, which nobody meets).
    if cfg!(target_os = "macos") && code < 110 {
        return mac_error(code);
    }
    if cfg!(target_os = "linux") && code < 134 && code != 112 {
        return linux_error(code);
    }
    Some(match code {
        2 => L("file not found", "файл не найден"),
        3 => L("folder not found", "папка не найдена"),
        5 => L("no access", "нет доступа"),
        21 => L("the drive is not ready", "диск не готов"),
        32 | 33 => L("the file is in use", "файл занят другой программой"),
        39 | 112 => L("the disk is full", "на диске нет места"),
        10013 => L("Windows does not let this port be opened", "Windows не даёт открыть этот порт"),
        10048 => L("the port is in use", "порт уже занят"),
        10051 | 10065 => L("the network is unreachable", "сеть недоступна"),
        10054 => L("the connection was lost", "соединение оборвано"),
        10060 => L("no answer in time", "нет ответа вовремя"),
        10061 => L("the connection was refused", "соединение отклонено"),
        11001 => L("the address was not found", "адрес не найден"),
        _ => return None,
    })
}

/// The same for a Mac's numbers (`errno`).
fn mac_error(code: u32) -> Option<&'static str> {
    Some(match code {
        1 | 13 => L("no access", "нет доступа"),
        2 => L("file not found", "файл не найден"),
        5 => L("the disk could not be read or written", "ошибка чтения или записи диска"),
        16 | 26 => L("the file is in use", "файл занят другой программой"),
        17 => L("there is such a file already", "такой файл уже есть"),
        20 => L("it is not a folder", "это не папка"),
        27 => L("the file is too big for this disk", "файл слишком большой для этого диска"),
        28 | 69 => L("the disk is full", "на диске нет места"),
        30 => L("the disk is read-only", "диск только для чтения"),
        48 => L("the port is in use", "порт уже занят"),
        49 => L("the Mac has no such address", "у Мака нет такого адреса"),
        50 | 51 | 64 | 65 => L("the network is unreachable", "сеть недоступна"),
        54 => L("the connection was lost", "соединение оборвано"),
        60 => L("no answer in time", "нет ответа вовремя"),
        61 => L("the connection was refused", "соединение отклонено"),
        63 => L("the name is too long", "слишком длинное имя"),
        _ => return None,
    })
}

/// The same for the numbers of Linux (`errno`).
fn linux_error(code: u32) -> Option<&'static str> {
    Some(match code {
        1 | 13 => L("no access", "нет доступа"),
        2 => L("file not found", "файл не найден"),
        5 => L("the disk could not be read or written", "ошибка чтения или записи диска"),
        6 | 19 => L("the drive is not ready", "диск не готов"),
        16 | 26 => L("the file is in use", "файл занят другой программой"),
        17 => L("there is such a file already", "такой файл уже есть"),
        20 => L("it is not a folder", "это не папка"),
        27 => L("the file is too big for this disk", "файл слишком большой для этого диска"),
        28 | 122 => L("the disk is full", "на диске нет места"),
        30 => L("the disk is read-only", "диск только для чтения"),
        36 => L("the name is too long", "слишком длинное имя"),
        98 => L("the port is in use", "порт уже занят"),
        99 => L("the computer has no such address", "у компьютера нет такого адреса"),
        100 | 101 | 113 => L("the network is unreachable", "сеть недоступна"),
        103 | 104 => L("the connection was lost", "соединение оборвано"),
        110 => L("no answer in time", "нет ответа вовремя"),
        111 => L("the connection was refused", "соединение отклонено"),
        _ => return None,
    })
}

/// Whether a torrent's error is about its files: gone, moved or changed.
pub fn files_missing(error: &str) -> bool {
    let e = error.to_lowercase();
    [
        "files do not match the torrent",
        "missing files",
        "missing or unreadable",
        "files are missing",
        "files are not in ",
    ]
    .iter()
    .any(|w| e.contains(w))
}

/// Whether a complete download stands because its files are not found: it downloads them again
/// only when it is told to.
pub fn files_gone(error: &str) -> bool {
    error.contains("iles are not in ")
}

/// The adapter went away: what it was and that Air stopped, like the torrent's journal says.
pub(super) fn adapter_lost(reason: &str) -> String {
    let between = |pre: &str, post: &str| {
        reason
            .strip_prefix(pre)
            .and_then(|r| r.strip_suffix(post))
            .map(str::to_owned)
    };
    if let Some(n) = between("Adapter \"", "\" not found") {
        return Lf!("Adapter {n} went away: Air stopped", "Адаптер {n} пропал: Эфир встал");
    }
    if let Some(n) = between("Adapter \"", "\" is down") {
        return Lf!("Adapter {n} is down: Air stopped", "Адаптер {n} отключился: Эфир встал");
    }
    if let Some(n) = between("Adapter \"", "\" has no IP address")
        .or_else(|| between("Adapter \"", "\" has no IPv4 address"))
    {
        return Lf!("Adapter {n} lost its address: Air stopped", "Адаптер {n} потерял адрес: Эфир встал");
    }
    if let Some(n) = between("Adapter \"", "\" is another VPN than before") {
        return Lf!(
            "{n} is another VPN now: Air stopped and asks",
            "{n} теперь другой VPN: Эфир встал и спрашивает",
        );
    }
    if reason == "Adapter address changed" {
        return L(
            "The adapter's address changed: Air restarted",
            "Адрес адаптера сменился: Эфир перезапустился",
        )
        .to_owned();
    }
    // Any other reason is Windows' own wording: in English it says more than nothing.
    Lf!("The adapter went away: Air stopped ({reason})", "Адаптер пропал: Эфир встал")
}

/// GPUI's words where the desktop has no part that shows a window for files: which one is missing.
fn no_file_window(text: &str) -> Option<String> {
    let said = text.contains("missing xdg-desktop-portal implementation")
        || text.contains("org.freedesktop.portal.FileChooser")
        || text.contains("org.freedesktop.portal.Desktop");
    said.then(|| {
        L(
            "This desktop has nothing that shows a window for files. Install xdg-desktop-portal and its part for your desktop, such as xdg-desktop-portal-gtk, then sign in again",
            "На этом рабочем столе нечем показать окно выбора файла. Установите xdg-desktop-portal и его часть для вашего рабочего стола, например xdg-desktop-portal-gtk, и войдите в систему заново",
        )
        .to_owned()
    })
}

/// "5 full copies given away" / "Отдано 5 полных копий"; one copy is the first. A milestone that
/// opens a rank names it: "10 full copies given away: a Tree now".
pub fn copies_given(n: u32) -> String {
    let given = if n <= 1 {
        L("First full copy given away", "Ушла первая полная копия").to_owned()
    } else {
        let w = crate::i18n::plural(
            u64::from(n),
            ["full copy", "full copies"],
            ["полная копия", "полные копии", "полных копий"],
        );
        let n = crate::views::classic::grouped(u64::from(n));
        Lf!("{n} {w} given away", "Отдано {n} {w}")
    };
    match crate::miles::Rank::opened_by(n.max(1)) {
        Some(r) => Lf!("{given}: a {name} now", "{given}: теперь {name}", name = r.name()),
        None => given,
    }
}

/// A spell of uploading: "Sent 41 GB in 6 h 22 min, up to 9 peers".
pub fn spell_text(s: &crate::api::UploadSpell) -> String {
    let (b, d) = (bytes(s.bytes), duration(s.secs.max(1)));
    let peers = if s.peers > 0 {
        let n = count(
            u64::from(s.peers),
            ["peer", "peers"],
            ["пира", "пиров", "пиров"],
        );
        Lf!(", up to {n}", ", до {n}")
    } else {
        String::new()
    };
    Lf!("Sent {b} in {d}{peers}", "Отдано {b} за {d}{peers}")
}

/// What an engine event says. The engine writes English; in Russian the plain events get their
/// own words, and the ones that carry a detail (a tracker's error, a port, the adapter's
/// reason) say it in Russian too where it is known.
pub fn event_text(e: &EngineEvent) -> String {
    event_words(e.kind, &e.text)
}
