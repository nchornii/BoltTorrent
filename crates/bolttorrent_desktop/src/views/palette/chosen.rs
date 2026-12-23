//! The commands for the torrents that are selected now.

use super::*;

/// The torrent commands the palette offers for the selection; `t` is its first torrent, `many`:
/// there are more.
pub(crate) fn selection_commands(t: &Torrent, many: bool) -> Vec<Command<RowAct>> {
    let intake = t.kind == Kind::Intake;
    let start = starts(t);
    let mut out: Vec<Command<RowAct>> = vec![
        if start {
            (
                "play",
                L("Resume", "Продолжить").to_owned(),
                "resume start continue продолжить возобновить запустить старт",
                Some("Space"),
                RowAct::Resume,
            )
        } else {
            (
                "pause",
                L("Pause", "Пауза").to_owned(),
                "pause stop пауза остановить приостановить стоп",
                Some("Space"),
                RowAct::Pause,
            )
        },
        (
            "trash",
            L("Remove…", "Убрать…").to_owned(),
            "remove delete убрать удалить стереть",
            Some("Del"),
            RowAct::Remove,
        ),
        (
            "square-pen",
            L("Category, tags, limits…", "Категория, метки, пределы…").to_owned(),
            "category tags limits edit speed options категория метки пределы лимит лимиты скорость параметры опции",
            Some("Alt+Enter"),
            RowAct::Edit,
        ),
        (
            "pencil",
            L("Rename the torrent…", "Переименовать раздачу…").to_owned(),
            "rename name title переименовать название имя",
            Some("F2"),
            RowAct::Rename,
        ),
        (
            "file-check",
            L("Check files", "Проверить файлы").to_owned(),
            "check recheck verify hash проверить",
            Some("Ctrl+Shift+R"),
            RowAct::Check,
        ),
        (
            "megaphone",
            L("Announce now", "Обновить трекеры").to_owned(),
            "announce reannounce trackers peers трекеры анонс",
            Some("Ctrl+Shift+U"),
            RowAct::Announce,
        ),
        (
            "folder-open",
            L("Open folder", "Открыть папку").to_owned(),
            "open folder explorer reveal папка",
            Some("Ctrl+E"),
            RowAct::OpenFolder,
        ),
        (
            "copy",
            L("Copy name", "Скопировать название").to_owned(),
            "copy name скопировать название",
            Some("Ctrl+C"),
            RowAct::CopyName,
        ),
        (
            "magnet",
            L("Copy magnet link", "Скопировать magnet-ссылку").to_owned(),
            "copy magnet link скопировать ссылку",
            Some("Ctrl+Shift+C"),
            RowAct::CopyMagnet,
        ),
        (
            "hash",
            L("Copy info hash", "Скопировать хеш").to_owned(),
            "copy info hash скопировать хеш",
            None,
            RowAct::CopyHash,
        ),
        (
            "message-square",
            L("Copy comment", "Скопировать комментарий").to_owned(),
            "copy comment скопировать комментарий",
            None,
            RowAct::CopyComment,
        ),
        (
            "signpost",
            L("Copy content path", "Скопировать путь к содержимому").to_owned(),
            "copy content path folder скопировать путь папка",
            None,
            RowAct::CopyPath,
        ),
        (
            "save",
            L("Save .torrent…", "Сохранить .torrent…").to_owned(),
            "save export torrent file сохранить экспорт",
            Some("Ctrl+S"),
            RowAct::SaveTorrent,
        ),
        (
            "folder-search",
            crate::views::dialogs::use_folder::label().to_owned(),
            "use existing folder files found location relocate point указать папку с файлами место найти",
            None,
            RowAct::UseFolder,
        ),
        (
            "user-plus",
            L("Add peers…", "Добавить пиров…").to_owned(),
            "add peers ip connect пиры добавить",
            None,
            RowAct::AddPeers,
        ),
        (
            "replace",
            crate::views::dialogs::replace_trackers::label().to_owned(),
            "replace tracker address http https passkey announce заменить адрес трекера",
            None,
            RowAct::ReplaceTrackers,
        ),
    ];
    if can_search_dht(t) {
        out.push((
            "atom",
            L("Search DHT now", "Искать в DHT").to_owned(),
            "search dht find peers nodes поиск пиры искать узлы",
            None,
            RowAct::SearchDht,
        ));
    }
    if intake {
        out.push((
            "folder-input",
            L("Move files…", "Перенести файлы…").to_owned(),
            "move location folder relocate перенести место папка",
            // No key of its own (Ctrl+Alt+R resumes every torrent of the tab).
            None,
            RowAct::MoveFiles,
        ));
    }
    if intake && t.found_part.is_some() {
        out.push((
            "download",
            crate::views::dialogs::use_folder::rest_label().to_owned(),
            "download rest missing found part докачать недостающее часть",
            None,
            RowAct::DownloadRest,
        ));
    }
    // As under "More" in the row menu (issue #29).
    if crate::views::list::menu::can_mark_complete(t) {
        out.push((
            "file-check",
            crate::views::mark_complete::label().to_owned(),
            "mark complete skip check hash done finished seed отметить завершённой без проверки готово раздавать",
            None,
            RowAct::MarkComplete,
        ));
    }
    // Only while it waits for its check, as in the row menu (issue #10).
    if t.in_check_line() {
        out.push((
            "scan-search",
            L("Check first", "Проверить первым").to_owned(),
            "check first queue waiting priority проверить первым очередь ждёт",
            None,
            RowAct::CheckFirst,
        ));
    }
    // For one the first command opens them.
    if many {
        out.push((
            "settings-2",
            L("Torrent options", "Параметры раздачи").to_owned(),
            "options settings torrent параметры раздачи",
            None,
            RowAct::Options,
        ));
    }
    if t.info_hash_v2.is_some() {
        out.push((
            "hash",
            L("Copy info hash v2", "Скопировать хеш v2").to_owned(),
            "copy info hash v2 bep52 скопировать хеш",
            None,
            RowAct::CopyHashV2,
        ));
    }
    if can_force(t) {
        out.push((
            "fast-forward",
            force_label(t).to_owned(),
            "force start queue вне очереди принудительно",
            Some("Ctrl+Shift+F"),
            RowAct::Force,
        ));
    }
    if can_super_seed(t) {
        out.push((
            "sprout",
            super_seed_label(t).to_owned(),
            "super seeding superseed суперсид",
            None,
            RowAct::SuperSeed,
        ));
    }
    if playable(t) {
        out.push((
            "clapperboard",
            L("Play in your player", "Смотреть в плеере").to_owned(),
            "play watch player video смотреть плеер",
            // No key of its own (Ctrl+Alt+P pauses every torrent of the tab).
            None,
            RowAct::Play,
        ));
    }
    if intake && t.queue_pos.is_some() && !t.finished {
        out.push((
            "arrow-up-to-line",
            L("Top of the queue", "Первой в очереди").to_owned(),
            "queue top first очередь первой",
            Some("Alt+Home"),
            RowAct::QueueTop,
        ));
        out.push((
            "arrow-down-to-line",
            L("Bottom of the queue", "Последней в очереди").to_owned(),
            "queue bottom last очередь последней",
            Some("Alt+End"),
            RowAct::QueueBottom,
        ));
    }
    if t.direct.is_some() {
        // A file from a link (issue #46): only what means something for it.
        out.retain(|c| super::super::list::menu::for_a_file(c.4));
        if super::super::list::sort::rests(t) {
            out.retain(|c| !matches!(c.4, RowAct::Pause | RowAct::Resume));
        }
    }
    out
}
