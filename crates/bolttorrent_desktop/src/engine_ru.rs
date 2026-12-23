//! What the engine and the services say in English, in the reader's words: the reasons the user meets
//! when something cannot be done, with their Russian; another language has them in its file. `present::engine_text` cuts a message at ": " and asks here for each
//! part; a part nobody knows here keeps its English words. `{}` stands for what the message
//! carries (a name, a path, a number) and goes into the Russian in the same order.

use crate::i18n::L;

const SAYS: &[(&str, &str)] = &[
    // ---- Linux: what opens files and folders
    (
        "No program on this computer opens it. Install one, for a folder a file manager",
        "На этом компьютере это нечем открыть. Установите подходящую программу, для папок файловый менеджер",
    ),
    ("Could not change \"Start when you sign in\"", "Не удалось изменить «Запускать при входе в\u{a0}систему»"),
    ("The program that opens it did not start", "Программа, которая это открывает, не запустилась"),
    // ---- files from links (issue #46)
    ("The server has no such file any more (HTTP {})", "На сервере больше нет этого файла (HTTP {})"),
    (
        "The server refused the file (HTTP {}). The link may have expired or need a sign-in",
        "Сервер не отдаёт файл (HTTP {}). Возможно, ссылка устарела или нужен вход на сайт",
    ),
    ("The server is busy or has a problem (HTTP {})", "Сервер занят или неисправен (HTTP {})"),
    ("The server answered with HTTP status {}", "Сервер ответил кодом HTTP {}"),
    (
        "The link opens a web page now, not the file. It may have expired or need a sign-in",
        "По ссылке теперь открывается страница, а не файл. Возможно, ссылка устарела или нужен вход на сайт",
    ),
    ("Not enough space on the disk for the file", "На диске не хватает места для файла"),
    ("The server did not answer within 60 seconds", "Сервер не ответил за минуту"),
    ("The server sent nothing for 60 seconds", "Сервер минуту ничего не присылал"),
    ("The connection broke", "Связь прервалась"),
    ("The connection ended before the file did", "Связь прервалась раньше, чем файл скачался"),
    ("Could not open the link", "Не удалось открыть ссылку"),
    ("Could not give the file its name in {}", "Не удалось дать файлу его имя в папке {}"),
    ("This download is already in the list", "Эта загрузка уже есть в списке"),
    ("Choose a folder for the download", "Выберите папку для загрузки"),
    ("\"{}\" cannot be a file's name", "Файл нельзя назвать «{}»"),
    ("The file is there already", "Файл уже на месте"),
    ("Removed from the list, but {} stays", "Убрано из списка, но {} остался"),
    (
        "It came from a link and is no torrent, so this is not for it",
        "Это файл по ссылке, а не торрент: для него этого нет",
    ),
    // ---- torrents and their commands
    (
        "The torrent is not running. Start it, then announce again",
        "Раздача стоит. Запустите её и обновите трекеры снова",
    ),
    // "Search DHT now" (issue #37).
    (
        "The torrent is not running. Start it, then search again",
        "Раздача стоит. Запустите её и ищите снова",
    ),
    ("A private torrent never asks the DHT", "Приватная раздача не спрашивает DHT"),
    (
        "its trackers alone give its peers",
        "пиров ей дают только её трекеры",
    ),
    ("The DHT is off", "DHT выключен"),
    (
        "A torrent in Air is never searched for in the DHT by hand",
        "Для раздачи в Эфире поиск в DHT вручную не запускается",
    ),
    (
        "This torrent goes through I2P only",
        "Эта раздача идёт только через I2P",
    ),
    ("it never asks the DHT", "она не спрашивает DHT"),
    (
        "The torrent's metadata is not known yet",
        "Метаданные раздачи ещё не получены",
    ),
    (
        "The files of this download are being moved. Wait until the move finishes",
        "Файлы этой загрузки переносятся. Дождитесь конца переноса",
    ),
    (
        "The files were not deleted, because the torrent \"{}\" uses them too. To take this one off the list, remove it without its files",
        "Файлы не удалены: они нужны и раздаче «{}». Чтобы убрать эту из списка, удалите её без файлов",
    ),
    (
        "{} belongs to the download \"{}\". Choose a different folder",
        "{} принадлежит загрузке «{}». Выберите другую папку",
    ),
    (
        "Files seeded in Air cannot be deleted",
        "Файлы, которые раздаёт Эфир, не удаляются",
    ),
    (
        "File is not selected for download",
        "Этот файл не выбран для загрузки",
    ),
    ("Could not open file", "Не удалось открыть файл"),
    (
        "Could not clear the saved piece verification data",
        "Не удалось сбросить сохранённую проверку файлов",
    ),
    (
        "File selection is available only for downloads",
        "Файлы выбираются только у загрузок",
    ),
    (
        "At least one file must be downloaded. To stop the whole download, pause it",
        "Хотя бы один файл должен качаться. Чтобы остановить всё, поставьте загрузку на паузу",
    ),
    (
        "File priority is available only for downloads. Air seeds every file it has",
        "Важность файлов задаётся только у загрузок. Эфир раздаёт все свои файлы",
    ),
    (
        "No file at position {} in this torrent. Refresh the file list and try again",
        "Файла номер {} в раздаче нет. Обновите список файлов и попробуйте снова",
    ),
    (
        "No such file in the torrent",
        "В торренте нет такого файла",
    ),
    (
        "Only incomplete downloads can be moved in the queue",
        "В очереди двигаются только недокачанные загрузки",
    ),
    (
        "Force start is available only for downloads. Air torrents never wait in a queue",
        "Запуск вне очереди есть только у загрузок: в Эфире очереди нет",
    ),
    (
        "The ratio limit is available only for downloads",
        "Предел раздачи есть только у загрузок",
    ),
    (
        "The ratio limit must be a finite, non-negative number",
        "Предел раздачи — число не меньше нуля",
    ),
    (
        "Seeding limits are available only for downloads. Air seeds your files until you pause it",
        "Пределы раздачи есть только у загрузок. Эфир раздаёт, пока вы не поставите его на паузу",
    ),
    (
        "Air never removes your releases. Choose to stop seeding or super seeding",
        "Эфир не убирает ваши релизы. Выберите остановку раздачи или суперсид",
    ),
    (
        "The peer limit must be at least 1. Leave it empty for no limit",
        "Предел пиров — не меньше 1. Оставьте поле пустым, если предел не нужен",
    ),
    (
        "Peer limits must be at least 1. Leave the field empty for no limit",
        "Пределы пиров — не меньше 1. Оставьте поле пустым, если предел не нужен",
    ),
    (
        "Maximum active torrents must be at least 1. Leave it empty for no limit",
        "Активных раздач — не меньше 1. Оставьте поле пустым, если предел не нужен",
    ),
    (
        "Automatic management is for downloads. Air seeds your files where they are",
        "Автоматическое размещение — для загрузок. Эфир раздаёт файлы там, где они лежат",
    ),
    // ---- trackers and web seeds
    ("Invalid tracker URL", "Неверный адрес трекера"),
    (
        "There is no tracker at position {}. Refresh the tracker list and try again",
        "Трекера номер {} нет. Обновите список трекеров и попробуйте снова",
    ),
    (
        "This private torrent has only this tracker. Without it, nobody could find your seed, so it stays",
        "У этой закрытой раздачи один трекер. Без него её никто не найдёт, поэтому он остаётся",
    ),
    (
        "Saved, but the torrent could not switch to the new trackers. Pause and resume it",
        "Сохранено, но раздача не перешла на новые трекеры. Поставьте её на паузу и продолжите",
    ),
    (
        "Saved, but the torrent could not switch to the new web seeds. Pause and resume it",
        "Сохранено, но раздача не перешла на новые HTTP-источники. Поставьте её на паузу и продолжите",
    ),
    ("Air does not use web seeds", "Эфир не берёт файлы с HTTP-источников"),
    (
        "they would go around the adapter",
        "они пошли бы мимо адаптера",
    ),
    (
        "the server did not answer within 60 seconds",
        "сервер не ответил за 60 секунд",
    ),
    (
        "the server did not answer within 5 minutes",
        "сервер не ответил за 5 минут",
    ),
    (
        "the list has no tracker addresses",
        "в списке нет адресов трекеров",
    ),
    // ---- moving files
    (
        "Choose a folder to move the files to",
        "Выберите папку, куда перенести файлы",
    ),
    ("The files are already in {}", "Файлы уже лежат в {}"),
    (
        "{}. Check the source drive before moving",
        "{}. Проверьте исходный диск перед переносом",
    ),
    (
        "Could not stop the download to move it. Try again",
        "Не удалось остановить загрузку для переноса. Попробуйте снова",
    ),
    (
        "The move from {} to {} was interrupted. {} is not connected. Connect the drive and check again",
        "Перенос из {} в {} прервался. {} не подключён. Подключите диск и проверьте снова",
    ),
    (
        "The move from {} to {} was interrupted. A different disk is mounted at {}. Connect the drive and check again",
        "Перенос из {} в {} прервался. По пути {} подключён другой диск. Подключите нужный и проверьте снова",
    ),
    (
        "The move from {} to {} was interrupted. Look at both folders, then check again to go on from {}",
        "Перенос из {} в {} прервался. Посмотрите обе папки и проверьте снова: раздача продолжится из {}",
    ),
    (
        "A move of these files was interrupted. Check again to go on from {}",
        "Перенос этих файлов прервался. Проверьте снова: раздача продолжится из {}",
    ),
    (
        "The files are being put back after an interrupted move. Try again when that is done",
        "Файлы возвращаются на место после прерванного переноса. Попробуйте, когда это закончится",
    ),
    (
        "Connect the drive of the interrupted move first",
        "Сначала подключите диск, на который или с которого шёл перенос",
    ),
    ("{} is not connected", "{} не подключён"),
    (
        "The files could not be put back ({})",
        "Вернуть файлы на место не удалось ({})",
    ),
    (
        "Source size changed during the move",
        "Размер файла изменился во время переноса",
    ),
    (
        "A previous move still needs recovery",
        "Прошлый перенос ещё не закончен",
    ),
    ("File move worker stopped", "Перенос файлов прервался"),
    ("File recovery worker stopped", "Возврат файлов прервался"),
    (
        "Unknown file in move manifest",
        "В записи о переносе есть чужой файл",
    ),
    (
        "Destination already exists",
        "На новом месте уже есть такой файл",
    ),
    (
        "A different disk is mounted at {}",
        "По пути {} подключён другой диск",
    ),
    (
        "File already exists or changed",
        "Файл уже есть или изменился",
    ),
    ("File already exists", "Файл уже есть"),
    (
        "File missing from both folders",
        "Файла нет ни в старой папке, ни в новой",
    ),
    ("File changed", "Файл изменился"),
    (
        "Source changed during copy",
        "Файл изменился, пока его копировали",
    ),
    (
        "Destination changed",
        "Файл на новом месте изменился",
    ),
    (
        "The saved folder has changed",
        "Сохранённая папка уже другая",
    ),
    ("Not a regular file", "Это не обычный файл"),
    ("Drive unavailable", "Диск недоступен"),
    (
        "Choose the folder that holds the files",
        "Выберите папку, где лежат файлы",
    ),
    // "Use existing folder…" (issue #14).
    (
        "None of the files of \"{}\" are in {}. Nothing was changed",
        "Ни одного файла «{}» нет в {}. Ничего не изменилось",
    ),
    (
        "In {}, found {} of {} files with their sizes. Air seeds only complete originals, so nothing was changed",
        "В {} нашлось файлов нужного размера: {} из {}. Эфир раздаёт только полные исходные файлы, поэтому ничего не изменилось",
    ),
    (
        "Not a piece of its files in {} is what the torrent says. Nothing was changed",
        "Ни один кусок её файлов в {} не совпадает с торрентом. Ничего не изменилось",
    ),
    (
        "Some of its files in {} are not what the torrent says. Air seeds only complete originals, so nothing was changed",
        "Часть её файлов в {} не совпадает с торрентом. Эфир раздаёт только полные исходные файлы, поэтому ничего не изменилось",
    ),
    (
        "Its files are read from {} already. \"Check files\" checks them again",
        "Её файлы и так читаются из {}. «Проверить файлы» проверит их заново",
    ),
    (
        "Its files in {} are being checked. Wait until the check ends, or pause it",
        "Её файлы в {} проверяются. Дождитесь конца проверки или поставьте раздачу на паузу",
    ),
    (
        "The torrent changed meanwhile. Try again",
        "Раздача тем временем изменилась. Попробуйте снова",
    ),
    (
        "The torrent changed while its files were checked. Nothing was changed",
        "Раздача изменилась, пока проверялись файлы. Ничего не изменилось",
    ),
    ("The check was stopped", "Проверка остановлена"),
    ("Could not check the files", "Не удалось проверить файлы"),
    (
        "Could not stop the torrent to check the folder. Try again",
        "Не удалось остановить раздачу, чтобы проверить папку. Попробуйте снова",
    ),
    (
        "Could not clear the saved piece data of its folder",
        "Не удалось сбросить сохранённые данные о кусках её прежней папки",
    ),
    (
        "{} is not a valid folder path",
        "{} — это не путь к папке",
    ),
    (
        "Only a part of its files was found in the folder it was pointed at. To let BoltTorrent download the rest there, choose \"Download the rest here\"",
        "В указанной папке нашлась только часть её файлов. Чтобы BoltTorrent докачал остальное туда же, выберите «Докачать недостающее сюда»",
    ),
    (
        "Its folder was pointed at by hand, and automatic management would move it. To put it in its category's folder, move its files there with \"Move files\"",
        "Её папка указана вручную, а автоуправление перенесло бы её. Чтобы положить раздачу в папку категории, перенесите файлы туда командой «Перенести файлы»",
    ),
    (
        "Air only seeds and downloads nothing",
        "Эфир только раздаёт и ничего не качает",
    ),
    (
        "Could not rename {} to {}",
        "Не удалось переименовать {} в {}",
    ),
    // ---- files that are gone, and removing with files
    (
        "Could not open {}. Is its drive connected?",
        "Не удалось открыть {}. Подключён ли этот диск?",
    ),
    (
        "The files are not in {}, but {} found in {}. Put them back and check again, choose the folder they are in, or download them again",
        "Файлов нет в {}, зато нашлось {} в {}. Верните их и проверьте снова, укажите папку, где они лежат, или скачайте их заново",
    ),
    (
        "{} of {} files are not in {}, but {} found in {}. Put them back and check again, choose the folder they are in, or download them again",
        "Не хватает файлов ({} из {}) в {}, зато нашлось {} в {}. Верните их и проверьте снова, укажите папку, где они лежат, или скачайте их заново",
    ),
    // In a torrent's journal: its files were found under other names (issues #43 and #44).
    (
        "Its files were found under the names they have on the disk in {}, {} of {}. Nothing was renamed or moved. What lies under the names it had before was left alone, {} files, such as {}",
        "Файлы нашлись под теми именами, какие у них на диске, в {}, {} из {}. Ничего не переименовано и не перенесено. То, что лежит под прежними именами, не тронуто, файлов {}, например {}",
    ),
    (
        "Its files were found under the names they have on the disk in {}, {} of {}. Nothing was renamed or moved",
        "Файлы нашлись под теми именами, какие у них на диске, в {}, {} из {}. Ничего не переименовано и не перенесено",
    ),
    // The same for parts of files that are not downloaded (issue #54).
    (
        "Parts of {} files that are not downloaded were found in the folder .unwanted, pieces that need no download {}. Second copies made by BoltTorrent deleted {}",
        "Части файлов, которые не качаются, нашлись в папке .unwanted. Таких файлов {}, кусков качать не нужно {}. Вторых копий от BoltTorrent удалено {}",
    ),
    (
        "Parts of {} files that are not downloaded were found in the folder .unwanted, pieces that need no download {}",
        "Части файлов, которые не качаются, нашлись в папке .unwanted. Таких файлов {}, кусков качать не нужно {}",
    ),
    // A check that could not hash the pieces chosen files share with files that are gone.
    (
        "File check complete. Everything that could be checked is fine. Pieces that could not be checked {}, because they also hold bytes of files that are not downloaded and not on the disk. They will be downloaded again. If you know that your files are whole, choose \"Mark as complete\"",
        "Файлы проверены. Всё, что можно было проверить, в порядке. Не удалось проверить кусков {}, потому что в них есть и байты файлов, которые не качаются и которых нет на диске. Эти куски скачаются заново. Если вы знаете, что ваши файлы целые, выберите «Отметить завершённой»",
    ),
    (
        "The files are not in {}. Put them back and check again, choose the folder they are in, or download them again",
        "Файлов нет в {}. Верните их и проверьте снова, укажите папку, где они лежат, или скачайте их заново",
    ),
    (
        "{} of {} files are not in {}. Put them back and check again, choose the folder they are in, or download them again",
        "Не хватает файлов ({} из {}) в {}. Верните их и проверьте снова, укажите папку, где они лежат, или скачайте их заново",
    ),
    // The same up to 2.6.0: journals keep it.
    (
        "The files are not in {}. Put them back and check again. A check without them downloads them once more",
        "Файлов нет в {}. Верните их на место и проверьте снова. Проверка без них скачает их заново",
    ),
    (
        "{} of {} files are not in {}. Put them back and check again. A check without them downloads them once more",
        "Не хватает файлов ({} из {}) в {}. Верните их на место и проверьте снова. Проверка без них скачает их заново",
    ),
    (
        "{} is gone from the disk. Check the files again to download it once more",
        "Файла {} больше нет на диске. Проверьте файлы ещё раз, и он скачается заново",
    ),
    (
        "Removed from the list, but {} of {} files could not be deleted and stay in {}",
        "Убрано из списка, но файлы удалены не все: осталось {} из {} в {}",
    ),
    (
        "Could not remove at its share limit",
        "Не удалось убрать по пределу раздачи",
    ),
    ("its drive has no Recycle Bin", "на его диске нет корзины"),
    (
        "it does not fit into the Recycle Bin",
        "он не помещается в корзину",
    ),
    ("Windows kept it", "Windows его оставила"),
    (
        "The files of \"{}\" in this folder are still being deleted. Try again when that is done",
        "Файлы «{}» из этой папки ещё удаляются. Попробуйте, когда это закончится",
    ),
    (
        "Windows could not move the files to the Recycle Bin (code {})",
        "Windows не смогла перенести файлы в корзину (код {})",
    ),
    // ---- adding and creating
    (
        "Expected an http:// or https:// link to a .torrent file",
        "Нужна ссылка http:// или https:// на .torrent-файл",
    ),
    ("Invalid file:// link", "Неверная ссылка file://"),
    (
        "Unsupported link scheme {}://. Use HTTP(S), a magnet link, or a .torrent file",
        "Ссылки {}:// не подходят. Нужна http(s)://, magnet-ссылка или .torrent-файл",
    ),
    (
        "Magnet metadata does not match the link",
        "Данные торрента не совпали с magnet-ссылкой",
    ),
    (
        "The file list for this link is no longer available. Open the link again",
        "Списка файлов этой ссылки уже нет. Откройте ссылку снова",
    ),
    ("Select at least one file", "Выберите хотя бы один файл"),
    (
        "No selectable file at index {} in the .torrent file",
        "Файла номер {} в .torrent-файле нет",
    ),
    (
        "Unsafe name in .torrent file",
        "Опасное имя в .torrent-файле",
    ),
    (
        "Unsafe Windows name in .torrent file",
        "Имя в .torrent-файле не годится для Windows",
    ),
    ("Unsafe download path", "Опасный путь загрузки"),
    ("Choose a download folder", "Выберите папку загрузок"),
    (
        "Two files in the torrent would use the same path",
        "Два файла торрента попали бы в одно место",
    ),
    (
        "Two downloads use {}. Remove one from the list and keep its files",
        "Две загрузки пишут в {}. Уберите одну из списка, оставив файлы",
    ),
    (
        "Could not check the file paths for torrent \"{}\"",
        "Не удалось проверить пути файлов торрента «{}»",
    ),
    (
        "Every file of \"{}\" matches the excluded file names (Settings → Downloads), so there is nothing to download",
        "Все файлы «{}» попадают под исключённые имена (Настройки → Загрузки): скачивать нечего",
    ),
    ("error downloading the .torrent file", "файл не скачался"),
    ("invalid URL", "неверный адрес"),
    ("too many redirects", "слишком много перенаправлений"),
    (
        "the server redirected without saying where",
        "сервер перенаправил, но не сказал куда",
    ),
    (
        "the server redirected to a bad address",
        "сервер перенаправил по неверному адресу",
    ),
    (
        "the server answered with HTTP status {}",
        "сервер ответил кодом {}",
    ),
    (
        "the file is larger than {} bytes",
        "файл больше {} байт",
    ),
    (
        "Another torrent is already being created",
        "Уже создаётся другой торрент. Дождитесь его",
    ),
    (
        "To seed a file, the torrent name must match the file name",
        "Чтобы раздавать файл, торрент должен называться так же, как он",
    ),
    (
        "Piece size must be a power of two from 16 KiB to 64 MiB",
        "Размер куска — степень двойки от 16 КБ до 64 МБ",
    ),
    (
        "Choose an output .torrent file",
        "Укажите, куда сохранить .torrent-файл",
    ),
    (
        "Choose an output folder for the .torrent file",
        "Выберите папку для .torrent-файла",
    ),
    (
        "The .torrent file cannot be saved inside the source folder",
        ".torrent-файл нельзя сохранить внутри раздаваемой папки",
    ),
    (
        "The .torrent file cannot be the source file",
        ".torrent-файл нельзя сохранить поверх раздаваемого файла",
    ),
    (
        "Could not find a free name for {}.torrent in {}",
        "Не нашлось свободного имени для {}.torrent в {}",
    ),
    (
        "Path must be valid Unicode",
        "В пути есть знаки, которые не прочитать",
    ),
    // ---- settings
    (
        "Port must be between 1024 and 65535",
        "Порт — число от 1024 до 65535",
    ),
    ("Adapter unavailable", "Адаптер недоступен"),
    (
        "The download session is unavailable",
        "Сеть загрузок недоступна",
    ),
    (
        "Downloads cannot use Air's adapter",
        "Загрузки не могут идти через адаптер Эфира",
    ),
    (
        "LSD and UPnP are not available on Air",
        "LSD и UPnP в Эфире не работают",
    ),
    (
        "they would bypass the adapter",
        "они пошли бы мимо адаптера",
    ),
    (
        "There is no category \"{}\". Add it in Settings first",
        "Категории «{}» нет. Сначала добавьте её в настройках",
    ),
    ("There is no category \"{}\"", "Категории «{}» нет"),
    (
        "The RSS rules still have the category's old name",
        "В правилах RSS осталось старое имя категории",
    ),
    (
        "The port is set in config.toml ({} = {}). Change it there and restart BoltTorrent",
        "Порт задан в config.toml ({} = {}). Измените его там и перезапустите BoltTorrent",
    ),
    (
        "{} could not be read when BoltTorrent started. Start it again, so that nothing in the file is lost",
        "{} не прочитался при запуске BoltTorrent. Перезапустите его, чтобы ничего в файле не пропало",
    ),
    ("Give every category a name", "Дайте каждой категории имя"),
    (
        "There are two categories named \"{}\". Give them different names",
        "Две категории называются «{}». Дайте им разные имена",
    ),
    (
        "The folder of category \"{}\" must be a full path, such as D:\\Downloads\\{}",
        "Папка категории «{}» — это полный путь, например D:\\Downloads\\{}",
    ),
    (
        "The folder of category \"{}\" must be a full path, such as /Users/you/Downloads/{}",
        "Папка категории «{}» — это полный путь, например /Users/you/Downloads/{}",
    ),
    (
        "Choose a full folder path to move finished downloads to, such as D:\\Done",
        "Укажите полный путь к папке для готовых загрузок, например D:\\Done",
    ),
    (
        "Choose a full folder path to move finished downloads to, such as /Users/you/Done",
        "Укажите полный путь к папке для готовых загрузок, например /Users/you/Done",
    ),
    (
        "Could not load the blocklist from {}",
        "Не удалось загрузить список блокировок {}",
    ),
    (
        "The blocklist at {} did not load within 2 minutes. Check the address",
        "Список блокировок {} не загрузился за 2 минуты. Проверьте адрес",
    ),
    (
        "{}. Check the address or the file",
        "{}. Проверьте адрес или файл",
    ),
    (
        "there are no IP ranges in it",
        "в нём нет диапазонов IP",
    ),
    (
        "The tracker list address must be an http:// or https:// link",
        "Адрес списка трекеров — ссылка http:// или https://",
    ),
    (
        "The embedded tracker needs a port from 1 to 65535",
        "Встроенному трекеру нужен порт от 1 до 65535",
    ),
    (
        "Both ends of the range must be IPv4 or both IPv6",
        "Оба конца диапазона — IPv4 или оба — IPv6",
    ),
    (
        "The range must go from the lower address to the higher one",
        "Диапазон идёт от меньшего адреса к большему",
    ),
    (
        "An IPv4 prefix is from /0 to /32",
        "Префикс IPv4 — от /0 до /32",
    ),
    (
        "An IPv6 prefix is from /0 to /128",
        "Префикс IPv6 — от /0 до /128",
    ),
    ("The SAM host is empty", "Не указан адрес SAM"),
    (
        "The SAM host must be an address or a name, like 127.0.0.1",
        "Адрес SAM — это IP или имя, например 127.0.0.1",
    ),
    (
        "The SAM port must be 1 to 65535",
        "Порт SAM — число от 1 до 65535",
    ),
    (
        "The number of tunnels must be {} to {}",
        "Число туннелей — от {} до {}",
    ),
    (
        "The tunnel length must be {} to {}",
        "Длина туннеля — от {} до {}",
    ),
    (
        "The length variance must be {} to {}",
        "Разброс длины туннеля — от {} до {}",
    ),
    (
        "Use HH:MM (00:00 to 23:59) for the times of the speed schedule",
        "Время в расписании пишется так: ЧЧ:ММ, от 00:00 до 23:59",
    ),
    ("Invalid address", "Неверный адрес"),
    (
        "{}. Use an address like 1.2.3.4:51413",
        "{}. Нужен адрес вида 1.2.3.4:51413",
    ),
    (
        "Could not change the file associations",
        "Не удалось сменить программу для .torrent и magnet",
    ),
    // ---- the Web UI's listener
    (
        "Could not read the certificate {}",
        "Не удалось прочитать сертификат {}",
    ),
    (
        "{} is not a PEM certificate",
        "{} — не сертификат в формате PEM",
    ),
    ("{} has no certificate in it", "В файле {} нет сертификата"),
    ("Could not read the key {}", "Не удалось прочитать ключ {}"),
    (
        "The certificate and the key do not fit together",
        "Сертификат и ключ не подходят друг к другу",
    ),
    (
        "No network adapter has the address {} now",
        "Адреса {} сейчас нет ни у одного сетевого адаптера",
    ),
    ("Port {} is not available", "Порт {} занят или недоступен"),
    // ---- the player
    (
        "Player is still starting. Try again in a second",
        "Плеер ещё запускается. Попробуйте через секунду",
    ),
    (
        "Windows could not find an app for .m3u8 files ({}). Install a player such as VLC",
        "Windows не нашла программу для файлов .m3u8 ({}). Установите плеер, например VLC",
    ),
    (
        "macOS could not find an app for .m3u8 files ({}). Install a player such as VLC or IINA",
        "macOS не нашла программу для файлов .m3u8 ({}). Установите плеер, например VLC или IINA",
    ),
    (
        "Could not change \"Open at login\"",
        "Не удалось изменить «Открывать при входе»",
    ),
    (
        "The saved password is damaged, or was saved on another Mac",
        "Сохранённый пароль повреждён или сохранён на другом Маке",
    ),
    (
        "The saved password is damaged, or was saved on another computer",
        "Сохранённый пароль повреждён или сохранён на другом компьютере",
    ),
    (
        "The key of the saved passwords is damaged ({}). Put the file back from a copy, or delete it and enter the passwords again",
        "Ключ сохранённых паролей повреждён ({}). Верните файл из копии или удалите его и введите пароли заново",
    ),
    (
        "The key of the saved passwords is gone ({}). Enter the passwords again",
        "Ключ сохранённых паролей пропал ({}). Введите пароли заново",
    ),
    (
        "No program is set to open .m3u8 files. Install a player such as VLC or mpv",
        "Файлы .m3u8 нечем открыть. Установите плеер, например VLC или mpv",
    ),
    (
        "The name of the folder {} is not in UTF-8. Rename it or choose another one",
        "Название папки {} записано не в UTF-8. Переименуйте её или выберите другую",
    ),
    (
        "the desktop's list still names another program",
        "в списке рабочего стола по-прежнему другая программа",
    ),
    ("Could not write playlist", "Не удалось записать плейлист"),
    // ---- mail and passwords
    (
        "Write the address the mail comes from",
        "Укажите адрес, с которого приходит письмо",
    ),
    (
        "Write at least one address to send to",
        "Укажите хотя бы один адрес, куда слать",
    ),
    (
        "Write the SMTP server, for example smtp.gmail.com",
        "Укажите сервер SMTP, например smtp.gmail.com",
    ),
    (
        "The server address is not valid",
        "Адрес сервера неверный",
    ),
    (
        "The port is not a number from 1 to 65535",
        "Порт — число от 1 до 65535",
    ),
    (
        "Could not build the message",
        "Не удалось составить письмо",
    ),
    (
        "The saved password is damaged",
        "Сохранённый пароль повреждён. Введите его снова",
    ),
    // ---- RSS and search
    ("No such feed", "Такой ленты нет"),
    (
        "This feed is already in the list",
        "Эта лента уже в списке",
    ),
    (
        "Use an http:// or https:// address of the feed",
        "Нужен адрес ленты http:// или https://",
    ),
    (
        "The address gives a web page, not a feed",
        "По этому адресу веб-страница, а не лента",
    ),
    (
        "The answer is empty or not a feed",
        "Ответ пустой или это не лента",
    ),
    ("The answer is not valid XML", "Ответ не читается как XML"),
    (
        "Not an RSS or Atom feed (it starts with <{}>)",
        "Это не лента RSS или Atom (начинается с <{}>)",
    ),
    (
        "The indexer answered with error {}",
        "Место поиска ответило ошибкой {}",
    ),
    ("the address is not valid", "адрес неверный"),
    ("the server answered {}", "сервер ответил {}"),
    (
        "the answer is larger than 8 MiB",
        "ответ больше 8 МБ",
    ),
    ("could not read the answer", "ответ не прочитать"),
    (
        "The episode filter is not valid",
        "Фильтр серий написан неверно",
    ),
    (
        "write it like 1x2;8-15;5;30-;",
        "пишите так — 1x2;8-15;5;30-;",
    ),
    ("Name the folder", "Назовите папку"),
    ("No such folder", "Такой папки нет"),
    (
        "There is a folder of this name already",
        "Папка с таким именем уже есть",
    ),
    ("Rule \"{}\"", "Правило «{}»"),
    (
        "This is not a qBittorrent rules file",
        "Это не файл правил qBittorrent",
    ),
    ("it is not JSON", "это не JSON"),
    (
        "it is not a JSON object of rules",
        "в нём нет списка правил",
    ),
    ("\"{}\" is not a rule", "«{}» — не правило"),
    (
        "No search indexers are switched on. Add a Jackett or Prowlarr indexer in Settings",
        "Все места поиска выключены. Добавьте Jackett или Prowlarr в настройках",
    ),
    (
        "the indexer did not answer in time",
        "ответ не пришёл вовремя",
    ),
    ("Indexer \"{}\"", "Место поиска «{}»"),
    (
        "use the http:// address of its Torznab feed",
        "нужен адрес http:// его ленты Torznab",
    ),
    ("Python didn't start", "Python не запустился"),
    (
        "the plugin didn't finish in {} s",
        "плагин не ответил за {} с",
    ),
    // ---- a source of Search or a feed that did not answer
    ("could not connect to the server", "нет связи с сервером"),
    ("the server did not answer in time", "сервер не ответил вовремя"),
    ("the answer broke off", "ответ оборвался"),
    ("the request failed", "запрос не удался"),
    ("didn't finish in {} s", "не ответил за {} с"),
    ("the plugin stopped with an error", "плагин остановился с ошибкой"),
    ("the plugin doesn't load ({})", "плагин не запускается ({})"),
    (
        "Search plugins need Python {} or later, and it isn't installed",
        "плагинам нужен Python {} или новее, а он не установлен",
    ),
    (
        "Search plugins need Python {} or later; found {}",
        "плагинам нужен Python {} или новее, а здесь {}",
    ),
    ("\"{}\" doesn't run Python", "«{}» не запускает Python"),
    // ---- the settings in a file
    (
        "This is not a file of BoltTorrent's settings, or it is damaged",
        "Это не файл настроек BoltTorrent, или он повреждён",
    ),
    (
        "The file is damaged or was changed after it was saved",
        "Файл повреждён или его изменили после сохранения",
    ),
    (
        "The file was made by a newer BoltTorrent. Update BoltTorrent, then import it",
        "Файл сделан в более новой версии BoltTorrent. Обновите программу и повторите импорт",
    ),
    (
        "The part \"{}\" cannot be read. The file was made by BoltTorrent {}",
        "Раздел «{}» не читается. Файл сделан в BoltTorrent {}",
    ),
    (
        "The part \"{}\" of the file cannot be read",
        "Раздел «{}» в файле не читается",
    ),
    (
        "A setting in the file cannot be read",
        "Одна из настроек в файле не читается",
    ),
    (
        "The file changed after it was opened. Open it again",
        "Файл изменился после того, как его открыли. Откройте его снова",
    ),
    (
        "Settings are being imported already",
        "Импорт настроек уже идёт",
    ),
    (
        "The settings as they are now could not be kept, so nothing was changed",
        "Не удалось сохранить нынешние настройки, поэтому ничего не изменилось",
    ),
    (
        "Choose another folder. BoltTorrent keeps its own files in {}",
        "Выберите другую папку. В {} BoltTorrent держит свои файлы",
    ),
    (
        "The copy would be larger than 2 GB. Export the settings without the torrents",
        "Файл получился бы больше 2 ГБ. Сохраните настройки без списка раздач",
    ),
    ("The blocklist was not loaded", "Чёрный список не загрузился"),
    (
        "Its .torrent file is another torrent's",
        "Её файл .torrent от другой раздачи",
    ),
    (
        "A file of it was renamed to a name that cannot be used",
        "Один из её файлов переименован в недопустимое имя",
    ),
    ("\"{}\" is not a full folder path", "«{}» — это не полный путь к папке"),
    ("{} is a file Air seeds ({})", "Файл {} уже раздаёт Эфир ({})"),
    (
        "{} is a file of the download \"{}\"",
        "Файл {} принадлежит загрузке «{}»",
    ),
    // ---- "Delete from disk…" of single files (issue #34). At the end: a few
    // start with what they carry, and would take the messages above
    ("Nothing was deleted", "Ничего не удалено"),
    (
        "Air seeds your own files and never deletes one",
        "Эфир раздаёт ваши собственные файлы и никогда их не удаляет",
    ),
    ("Choose the files to delete", "Выберите файлы, которые нужно удалить"),
    ("There is no file {} in this torrent", "Файла {} в этой раздаче нет"),
    ("These files are deleted already", "Эти файлы уже удалены"),
    (
        "At least one file must stay. To delete all of them, remove the torrent with its files",
        "Хотя бы один файл должен остаться. Чтобы удалить все, уберите раздачу вместе с файлами",
    ),
    ("None of these files is on the disk", "Этих файлов нет на диске"),
    ("{} is a file of \"{}\" too", "{} нужен ещё и раздаче «{}»"),
    ("{} is a file of \"{}\" now", "{} теперь принадлежит раздаче «{}»"),
    ("{} is not a plain file", "{} — не обычный файл"),
    ("{} is larger than the torrent says", "{} больше, чем указано в торренте"),
    (
        "Both {} and {} exist. Move one of them away first",
        "На диске есть и {}, и {}. Сначала уберите один из них",
    ),
    (
        "{} cannot be deleted now. Close the program that has it open and try again",
        "{} сейчас не удалить. Закройте программу, в которой он открыт, и повторите",
    ),
    ("{} is gone", "{} пропал"),
    ("{} changed meanwhile. Try again", "{} за это время изменился. Попробуйте снова"),
    (
        "The files that stay need {} of these, and the drive has no room for a copy of that",
        "Остающимся файлам нужны {} из удаляемых, а для копии на диске нет места",
    ),
    (
        "{} is not on the disk, although the list has parts of it. Check the files first",
        "{} нет на диске, хотя в списке он отмечен как скачанный. Сначала проверьте файлы",
    ),
    (
        "A part these files share with one that stays is damaged on the disk. Check the files first",
        "Кусок, общий с остающимся файлом, повреждён на диске. Сначала проверьте файлы",
    ),
    (
        "Files of this download are being deleted. Wait until that is done",
        "Файлы этой загрузки сейчас удаляются. Дождитесь конца",
    ),
    (
        "A deletion of its files is not finished. Connect their drive and check the files",
        "Удаление её файлов не закончено. Подключите их диск и проверьте файлы",
    ),
    (
        "The deletion of its files is not finished. Is the drive of {} connected?",
        "Удаление её файлов не закончено. Подключён ли диск с {}?",
    ),
    (
        "A move of its files is not finished yet. Try again when it is done",
        "Перенос её файлов ещё не закончен. Повторите, когда закончится",
    ),
    (
        "Its files were never checked. Check them first",
        "Её файлы ещё ни разу не проверялись. Сначала проверьте их",
    ),
    (
        "Its files are being checked. Try again when that is done",
        "Её файлы проверяются. Повторите, когда проверка закончится",
    ),
    (
        "Some of its files are not checked yet. Try again when their check is over",
        "Часть её файлов ещё не проверена. Повторите, когда проверка закончится",
    ),
    (
        "The torrent stopped with an error. Check its files first",
        "Раздача остановилась с ошибкой. Сначала проверьте её файлы",
    ),
    ("Could not look at the files of the torrent", "Не удалось посмотреть файлы раздачи"),
    (
        "Could not stop the torrent to change its files. Try again",
        "Не удалось остановить раздачу, чтобы изменить её файлы. Попробуйте снова",
    ),
    (
        "Could not note what is being deleted, so nothing was",
        "Не удалось записать, что удаляется, поэтому ничего не удалено",
    ),
    (
        "Could not keep the part of {} the other files need",
        "Не удалось сохранить часть {}, нужную остальным файлам",
    ),
    ("Could not check {}", "Не удалось проверить {}"),
    ("Files deleted from the disk", "Удалено файлов с\u{a0}диска"),
    // A check of chosen files (issue #42).
    ("Chosen files checked", "Проверено выбранных файлов"),
    ("{}, whole", "{}, целы"),
    ("{}, damaged and downloaded again", "{}, повреждено и\u{a0}скачивается снова"),
    ("Extra bytes cut off the end of a file", "Отрезано лишнее от конца файла, байт"),
    ("Choose the files to check", "Выберите файлы для проверки"),
    (
        "Air seeds your own files and never changes one",
        "Эфир раздаёт ваши файлы и не меняет их",
    ),
    ("Check the file first", "Сначала проверьте файл"),
    (
        "Only a file that was found whole, with something after its end, can be cut",
        "Отрезать можно только от файла, который целиком цел и длиннее нужного",
    ),
    ("{} is a link", "{} это ссылка на другой файл"),
    (
        "{} changed since it was checked. Check it again",
        "{} изменился после проверки. Проверьте его ещё раз",
    ),
    (
        "{} is open in another program. Close it and try again",
        "{} открыт в другой программе. Закройте её и попробуйте снова",
    ),
    ("{} is not longer than it should be", "{} не длиннее, чем нужно"),
    ("Could not cut {}", "Не удалось обрезать {}"),
    (
        "Of {} only {} bytes of {} are whole",
        "В {} целы только {} байт из {}",
    ),
    ("the file was deleted from the disk", "файл удалён с\u{a0}диска"),
    ("{} was deleted from the disk", "{} удалён с\u{a0}диска"),
    ("the file got shorter meanwhile", "файл за это время стал короче"),
    ("what was kept of it is not all there", "сохранённая часть файла неполная"),
    (
        "{} is on the disk already and is not the file that was deleted. Move it away first",
        "{} уже есть на диске, и это не тот файл, что был удалён. Сначала уберите его",
    ),
    ("Could not bring {} back", "Не удалось вернуть {}"),
    (
        "A deleted file was on its way back. Is the drive of {} connected?",
        "Удалённый файл возвращался в раздачу. Подключён ли диск с {}?",
    ),
    ("The files of \"{}\" are not known", "Файлы раздачи «{}» неизвестны"),
    // ---- adapters, the port, names (bolttorrent_core)
    ("Adapter \"{}\" not found", "Адаптер {} не найден"),
    ("Adapter \"{}\" is down", "Адаптер {} отключён"),
    ("Adapter \"{}\" is another VPN than before", "За адаптером {} теперь другой VPN"),
    (
        "The adapter has changed again. Look at it once more",
        "Адаптер снова сменился: посмотрите на него ещё раз",
    ),
    ("Adapter \"{}\" has no IP address", "У адаптера {} нет IP-адреса"),
    ("Adapter \"{}\" has no IPv4 address", "У адаптера {} нет IP-адреса"),
    ("Adapter \"{}\"", "Адаптер {}"),
    (
        "The system does not let BoltTorrent keep its connections to one adapter, so it opens none. Linux 5.7 or newer lets it; a container needs the right NET_RAW",
        "Система не даёт BoltTorrent держать соединения в\u{a0}одном адаптере, поэтому он не открывает ни одного. Это умеет Linux 5.7 и новее, а контейнеру нужно право NET_RAW",
    ),
    (
        "The port is set in config.toml ({}). Change it there and restart BoltTorrent",
        "Порт задан в\u{a0}config.toml ({}). Смените его там и перезапустите BoltTorrent",
    ),
    ("error opening {} in read/write mode", "Не удалось открыть {}"),
    ("The torrent already has a file named \"{}\"", "В торренте уже есть файл «{}»"),
    ("\"{}\" would be both a file and a folder", "«{}» стал бы сразу и файлом, и папкой"),
    ("\"{}\" is reserved by Windows", "Имя «{}» занято Windows"),
    ("\"{}\" cannot be used as a name", "«{}» не годится в имя"),
    (
        "Every file the magnet link chooses has an excluded name, so there is nothing to download",
        "Все файлы, выбранные в магнет-ссылке, попадают под исключённые имена — скачивать нечего",
    ),
    (
        "{} is on a drive without a Recycle Bin, so nothing was deleted. Delete the files by hand, or choose \"Permanently, at once\" in Settings → Downloads",
        "{} на диске без корзины, поэтому ничего не удалено. Удалите файлы вручную или выберите «Сразу насовсем» в\u{a0}настройках загрузок",
    ),
    ("{} already exists. Choose a different name", "{} уже есть. Выберите другое имя"),
    (
        "{} is being seeded in Air ({}). Choose a different name",
        "{} раздаётся в Эфире («{}»). Выберите другое имя",
    ),
    (
        "{} is being seeded in Air ({}). The download would overwrite it. Choose a different folder",
        "{} раздаётся в Эфире («{}»): загрузка перезапишет его. Выберите другую папку",
    ),
    (
        "{} belongs to the download \"{}\". Remove it from the list first and keep its files",
        "{} принадлежит загрузке «{}». Сначала уберите её из списка, оставив файлы",
    ),
];

/// `s` by a pattern of `SAYS`: what it has in place of the `{}`s, if it is that message.
fn parts<'a>(pattern: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let mut fixed = pattern.split("{}");
    let mut rest = s.strip_prefix(fixed.next()?)?;
    let mut found = Vec::new();
    let fixed: Vec<&str> = fixed.collect();
    for (i, f) in fixed.iter().enumerate() {
        // The last piece of the pattern ends the message.
        let at = if i + 1 == fixed.len() {
            rest.strip_suffix(f)?.len()
        } else {
            rest.find(f)?
        };
        found.push(&rest[..at]);
        rest = &rest[at + f.len()..];
    }
    (rest.is_empty() && found.iter().all(|x| !x.is_empty())).then_some(found)
}

/// A part of the engine's message in the reader's words, if it is known here.
pub fn say(s: &str) -> Option<String> {
    SAYS.iter().find_map(|(en, ru)| {
        let found = parts(en, s)?;
        Some(bolttorrent_lang::fill_in_order(L(en, ru), &found))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{Lang, TEST_LOCK, set_lang},
        present::engine_text,
    };

    /// Every message of the table reaches the reader in Russian, whole: no earlier rule of
    /// `present` takes a piece of it and leaves the rest in English.
    #[test]
    fn every_known_message_reads_in_russian() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        for (en, ru) in SAYS {
            assert!(!en.contains(": "), "{en:?} would be cut in two");
            assert_eq!(
                en.matches("{}").count(),
                ru.matches("{}").count(),
                "{en:?}: what it carries must be in both"
            );
            let said = engine_text(&en.replace("{}", "D7"));
            assert_eq!(said, ru.replace("{}", "D7"), "{en:?}");
            // As it comes: with a full stop, and after another reason.
            let after = engine_text(&format!("Torrent error: {}.", en.replace("{}", "D7")));
            let after = after.strip_prefix("Ошибка раздачи: ").expect(en);
            assert!(
                after.to_lowercase() == said.to_lowercase(),
                "{en:?}: {after}"
            );
        }
        set_lang(Lang::En);
    }

    #[test]
    fn whole_messages_of_the_engine() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        for (en, ru) in [
            (
                "File not found: E:\\Films\\a.mkv. Check the source drive before moving",
                "Не найден файл: E:\\Films\\a.mkv. Проверьте исходный диск перед переносом",
            ),
            (
                "Invalid address: abc. Use an address like 1.2.3.4:51413",
                "Неверный адрес: abc. Нужен адрес вида 1.2.3.4:51413",
            ),
            (
                "The folder of category \"Films\" must be a full path, such as D:\\Downloads\\Films",
                "Папка категории «Films» — это полный путь, например D:\\Downloads\\Films",
            ),
            (
                "LSD and UPnP are not available on Air: they would bypass the adapter",
                "LSD и UPnP в Эфире не работают: они пошли бы мимо адаптера",
            ),
            ("Expected a magnet: link", "Нужна magnet-ссылка"),
            (
                "A private torrent never asks the DHT: its trackers alone give its peers",
                "Приватная раздача не спрашивает DHT: пиров ей дают только её трекеры",
            ),
            (
                "A torrent in Air is never searched for in the DHT by hand",
                "Для раздачи в Эфире поиск в DHT вручную не запускается",
            ),
            // Nobody told the table about it: the engine's own words.
            ("The moon is full", "The moon is full"),
        ] {
            assert_eq!(engine_text(en), ru);
        }
        set_lang(Lang::En);
    }
}
