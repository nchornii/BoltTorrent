use super::*;
#[cfg(target_os = "linux")]
use super::errors::os_error;
use super::state::ordinal;
use crate::{
    api::{Backend, demo::DemoBackend},
    i18n::{TEST_LOCK, set_lang},
};

#[test]
fn rows_tell_their_story() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let demo = DemoBackend::without_clock(Default::default());
    let snap = futures::executor::block_on(demo.snapshot()).unwrap();
    let by = |name: &str| {
        snap.torrents
            .iter()
            .find(|t| t.name.starts_with(name))
            .unwrap()
    };
    let blender = by("Blender");
    assert_eq!(tone(blender), Tone::Green);
    assert_eq!(state_word(blender), "sharing");
    let l = line(blender, None);
    assert_eq!(
        l.replace('\u{a0}', " "),
        "sent 230 GB · 89.6 GB more to 5× · 5 peers"
    );
    assert_eq!(
        line(by("Shareware"), None),
        "the files do not match the torrent: 2.0\u{a0}GB of 2.4\u{a0}GB verified. Choose \
             the folder with the complete original files and check again"
    );
    assert!(files_missing(by("Shareware").error.as_deref().unwrap()));
    assert_eq!(line(by("Live recordings"), None), "checking files · 42%");
    assert!(line(by("Fedora"), Some(2)).starts_with("queued, 2nd in line · "));
    assert_eq!(ordinal(11), "11th");
    assert_eq!(ordinal(22), "22nd");
}

#[test]
fn an_error_has_a_short_form() {
    let _g = TEST_LOCK.lock();
    let full = "error writing to \"lesson-02.mkv\": There is not enough space on the disk. (os error 112)";
    let gone = "The files do not match the torrent: verified 2147483648 of 2576980377 bytes (83.3%). \
                    Choose the folder with the complete original files and check again";
    set_lang(Lang::Ru);
    let full = if cfg!(target_os = "macos") { full.replace("112", "28") } else { full.to_owned() };
    let full = full.as_str();
    assert_eq!(error_brief(full), "на диске нет места");
    assert_eq!(error_brief(gone), "файлы не совпадают");
    set_lang(Lang::En);
    assert_eq!(error_brief(full), "the disk is full");
    assert_eq!(error_brief(gone), "the files do not match");
    assert_eq!(error_brief("something odd"), "something odd");
    assert_eq!(error_brief(""), "");
}

/// The numbers of the system the window runs on: 5 is «no access» on Windows and a broken disk
/// on Linux.
#[cfg(target_os = "linux")]
#[test]
fn the_reasons_of_linux_are_read_as_its_own() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let brief = |code: i32| {
        let e = std::io::Error::from_raw_os_error(code);
        error_brief(&format!("error writing to \"a.mkv\": {e}"))
    };
    for (code, want) in [
        (28, "the disk is full"),
        (122, "the disk is full"),
        (13, "no access"),
        (5, "the disk could not be read or written"),
        (30, "the disk is read-only"),
        (21, "is a directory (os error 21)"),
    ] {
        assert!(brief(code).contains(want), "{code}: {}", brief(code));
    }
    assert_eq!(os_error("Address already in use (os error 98)"), Some("the port is in use"));
    for portal in [
        "Couldn't open file picker due to missing xdg-desktop-portal implementation.",
        "portal request failed: org.freedesktop.DBus.Error.UnknownInterface: No such interface \u{201c}org.freedesktop.portal.FileChooser\u{201d} on object",
    ] {
        assert!(engine_text(portal).contains("Install xdg-desktop-portal"), "{portal}");
    }
    assert_eq!(os_error("Directory not empty (os error 39)"), None, "a full disk on Windows");
}

/// Issue #32: a download that started before its check says both: what is here for sure and
/// how much waits for the check, then how far the check is; standing, that it is not checked.
/// No percent of the check stands where the percent of the download did.
#[test]
fn a_download_says_what_waits_for_its_check() {
    use crate::{
        api::{CheckRow, CheckingFile, RestRow},
        views::list::sort::{share_of, tests::torrent},
    };
    let _g = TEST_LOCK.lock();
    let mb = 1024 * 1024;
    let mut t = torrent("a", Kind::Intake, StateName::Downloading);
    (t.selected_bytes, t.progress_bytes) = (800 * mb, 200 * mb);
    t.rest = Some(RestRow { bytes: 500 * mb, fraction: None });
    assert!(!share_unknown(&t) && t.in_check_line());
    for (l, story, aside) in [
        (
            Lang::En,
            "200\u{a0}MB of 800\u{a0}MB · 500\u{a0}MB waiting for check · no peers yet",
            (
                "Waiting for check",
                "500\u{a0}MB on the disk; what is missing downloads meanwhile",
            ),
        ),
        (
            Lang::Ru,
            "200\u{a0}МБ из 800\u{a0}МБ · 500\u{a0}МБ ждут проверки · пиров пока нет",
            ("Ждёт проверки", "500\u{a0}МБ на диске; недостающее пока качается"),
        ),
    ] {
        set_lang(l);
        assert_eq!(line(&t, None), story);
        assert_eq!(rest_aside(&t), Some((aside.0, aside.1.to_owned())));
    }
    set_lang(Lang::En);
    t.rest = Some(RestRow { bytes: 330 * mb, fraction: Some(0.34) });
    t.check = Some(CheckRow {
        phase: CheckPhase::Full,
        file: Some(CheckingFile {
            index: 0,
            path: vec!["a.mkv".to_owned()],
            checked: 170 * mb,
            length: 500 * mb,
        }),
    });
    assert!(!t.in_check_line());
    assert!(line(&t, None).contains(" · checking files, 34% · "), "{}", line(&t, None));
    assert_eq!(
        check_now(&t),
        Some(("Checking", "a.mkv, 170\u{a0}MB of 500\u{a0}MB".to_owned()))
    );
    assert_eq!(rest_aside(&t), None);
    // All that was missing is here: only the check is left, and the share stays what it was.
    (t.state, t.check_fraction) = (StateName::Checking, Some(0.34));
    assert_eq!(line(&t, None), "checking files · 34%");
    assert_eq!(rest_words(&t), None);
    assert!((share_of(&t).0 - 0.25).abs() < 1e-6);
    t.check_fraction = None;
    assert!(!share_unknown(&t));
    assert!((share_of(&t).0 - 0.25).abs() < 1e-6);
    // Paused, nothing is read, and nothing waits in the line.
    (t.state, t.check) = (StateName::Paused, None);
    t.rest = Some(RestRow { bytes: 330 * mb, fraction: None });
    assert_eq!(
        line(&t, None),
        "200\u{a0}MB of 800\u{a0}MB · 330\u{a0}MB not checked yet"
    );
    assert!(!t.in_check_line());
    t.rest = None;
    assert_eq!((rest_words(&t), rest_aside(&t)), (None, None));
}

/// Issue #9: the details name the file the check reads and how far into it it is.
/// Issue #37: why an ending of unfinished files is refused is said in Russian too.
#[test]
fn every_refused_ending_is_explained_in_russian() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::Ru);
    for bad in ["part", ".", ".a/b", ".a b", ".part.", ".exe", ".mkv", &format!(".{}", "x".repeat(40))] {
        let e = bolttorrent_core::disk::validate_incomplete_suffix(bad).unwrap_err();
        let shown = engine_text(&format!("{e:#}"));
        assert!(shown.chars().any(|c| ('а'..='я').contains(&c)), "{bad}: {shown}");
    }
    set_lang(Lang::En);
}

#[test]
fn the_check_names_the_file_it_reads() {
    use crate::api::{CheckRow, CheckingFile};
    let _g = TEST_LOCK.lock();
    let mut t = crate::views::list::sort::tests::torrent("a", Kind::Air, StateName::Checking);
    assert_eq!(check_now(&t), None, "the engine said nothing");
    let file = CheckingFile {
        index: 3,
        path: vec!["Live".to_owned(), "03 — Encore.flac".to_owned()],
        checked: 512 * 1024 * 1024,
        length: 2048 * 1024 * 1024,
    };
    t.check = Some(CheckRow {
        phase: CheckPhase::Full,
        file: Some(file.clone()),
    });
    set_lang(Lang::En);
    assert_eq!(
        check_now(&t),
        Some((
            "Checking",
            "03 — Encore.flac, 512\u{a0}MB of 2.0\u{a0}GB".to_owned()
        ))
    );
    set_lang(Lang::Ru);
    t.check = Some(CheckRow {
        phase: CheckPhase::Quick { done: 12, total: 70 },
        file: Some(file),
    });
    assert_eq!(
        check_now(&t),
        Some((
            "Быстрая проверка",
            "03 — Encore.flac, кусок 12 из 70".to_owned()
        ))
    );
    set_lang(Lang::En);
    // Paused, the torrent is not being checked: the details say so instead.
    t.state = StateName::Paused;
    assert_eq!(check_now(&t), None);
}

/// A download not loaded yet at a start says so in its row, as one waiting for its check does,
/// and what comes once it is open. A finished one keeps what it had; of an unfinished one the
/// list kept no share (the engine sends 0): a dash, not «0 B of 922 MB» (issue #24). In
/// Russian it is «ещё не открыта», not «ждёт загрузки», which reads as waiting to download.
#[test]
fn a_download_waiting_to_load_says_so_and_what_comes_next() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let mut t = crate::views::list::sort::tests::torrent("a", Kind::Intake, StateName::Loading);
    (t.selected_bytes, t.progress_bytes, t.finished) = (922 << 20, 0, false);
    assert!(share_unknown(&t) && no_time_left(&t));
    assert_eq!(line(&t, None), "waiting to load · not finished · 922\u{a0}MB");
    set_lang(Lang::Ru);
    assert_eq!(line(&t, None), "ещё не открыта · не докачана · 922\u{a0}МБ");
    (t.progress_bytes, t.finished, t.uploaded_bytes) = (922 << 20, true, 0);
    assert!(!share_unknown(&t));
    assert_eq!(line(&t, None), "ещё не открыта · скачано · пока ничего не отдано");
    set_lang(Lang::En);
    assert_eq!(line(&t, None), "waiting to load · downloaded · nothing sent yet");
}

/// Issue #24: the start says it opens its own list, in words no Russian reader takes for
/// downloading («Загружаем торренты» did).
#[test]
fn the_start_opens_torrents_and_never_says_it_downloads_them() {
    let _g = TEST_LOCK.lock();
    let s = Startup {
        step: StartupStep::Loading,
        done: 65,
        total: 3164,
        load_waiting: 3099,
        ..Startup::default()
    };
    set_lang(Lang::Ru);
    let (text, details) = (startup_text(&s), startup_details(&s));
    set_lang(Lang::En);
    assert!(text.starts_with("Открываем раздачи: 65 из 3164 · "), "{text}");
    assert_eq!(details, "Ещё не открыты 3099");
    for words in [text, details] {
        assert!(!words.to_lowercase().contains("загруз"), "{words}");
    }
    assert!(startup_text(&s).starts_with("Loading torrents 65 / 3164 · "));
}

/// A check that waits for its turn, or was paused midway, shows no share of the files: not
/// the one the torrent had, nor 0 %. The words say why.
#[test]
fn a_check_that_reads_nothing_promises_no_share() {
    use crate::api::CheckRow;
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let mut t = crate::views::list::sort::tests::torrent("a", Kind::Intake, StateName::Checking);
    (t.selected_bytes, t.progress_bytes) = (100, 0);
    let waiting = CheckRow {
        phase: CheckPhase::Waiting,
        file: None,
    };
    // In the line of checks: no fraction yet.
    t.check = Some(waiting.clone());
    assert!(t.check_waits() && share_unknown(&t) && !check_paused(&t));
    assert_eq!(check_now(&t), None);
    assert_eq!(check_aside(&t), Some(("Waiting for check", "in the line of checks")));
    assert_eq!(line(&t, None), "waiting for check · in the line of checks");
    // Air's torrents wait in the same line and say the same (issue #17).
    let mut air = t.clone();
    air.kind = Kind::Air;
    assert!(air.check_waits() && share_unknown(&air));
    assert_eq!(line(&air, None), "waiting for check · in the line of checks");
    // Issue #50: what was asked of it is said at once, before what it does.
    for (asked, says) in [
        (Asked::Pause, "pausing… · once BoltTorrent is free"),
        (Asked::Start, "starting… · once BoltTorrent is free"),
        (Asked::Check, "will be checked · once BoltTorrent is free"),
    ] {
        t.asked = Some(asked);
        assert_eq!(line(&t, None), says);
        assert_eq!(check_aside(&t).map(|(word, _)| word), Some(asked_word(asked)));
    }
    t.asked = None;
    // Its check runs: the fraction is how far it read.
    t.check_fraction = Some(0.3);
    assert!(!share_unknown(&t) && check_aside(&t).is_none());
    assert_eq!(line(&t, None), "checking files · 30%");
    t.check = Some(CheckRow {
        phase: CheckPhase::Quick { done: 3, total: 9 },
        file: None,
    });
    assert_eq!(line(&t, None), "quick check · 30%");
    t.check = Some(waiting);
    // Paused midway: the engine keeps the check's row.
    (t.state, t.check_fraction) = (StateName::Paused, None);
    assert!(check_paused(&t) && share_unknown(&t));
    assert_eq!(line(&t, None), "check paused · starts over when resumed");
    set_lang(Lang::Ru);
    assert_eq!(check_aside(&t), Some(("Проверка на паузе", "начнётся заново")));
    assert_eq!(line(&t, None), "проверка на паузе · начнётся заново");
    set_lang(Lang::En);
    // Paused before the check read anything (every paused one after a start): no row, the
    // line it always had.
    t.check = None;
    assert!(!share_unknown(&t));
    assert_eq!(line(&t, None), "0\u{a0}B of 100\u{a0}B");
}

#[test]
fn the_line_names_the_limit_that_holds() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let mut t = crate::views::list::sort::tests::torrent("a", Kind::Intake, StateName::Seeding);
    t.finished = true;
    (t.ratio_limit, t.seed_time_limit_mins, t.inactive_limit_mins) = (None, None, None);
    assert_eq!(line(&t, None), "downloaded · nothing sent yet");
    t.inactive_limit_mins = Some(60);
    assert!(line(&t, None).contains("until idle for 1\u{a0}h"), "{}", line(&t, None));
    t.seed_time_limit_mins = Some(120);
    assert!(line(&t, None).contains("for 2\u{a0}h at most"), "{}", line(&t, None));
}

/// A seed's line is the twin of a download's «856 MB of 1.3 GB»: no ratio to know about.
#[test]
fn a_seed_says_what_it_gave_and_of_how_much() {
    let _g = TEST_LOCK.lock();
    let gb = 1024 * 1024 * 1024;
    let mut t = crate::views::list::sort::tests::torrent("a", Kind::Intake, StateName::Seeding);
    (t.finished, t.selected_bytes, t.uploaded_bytes) = (true, 2 * gb, gb / 2);
    t.ratio_limit = Some(2.);
    let say = |t: &Torrent, l: Lang| {
        set_lang(l);
        let s = line(t, None).replace('\u{a0}', " ");
        set_lang(Lang::En);
        s
    };
    assert_eq!(say(&t, Lang::En), "downloaded · sent 512 MB of 4.0 GB");
    assert_eq!(say(&t, Lang::Ru), "скачано · отдано 512 МБ из 4,0 ГБ");
    t.ratio_limit = None;
    assert_eq!(say(&t, Lang::Ru), "скачано · отдано 512 МБ · до целой копии ещё 1,5 ГБ");
    (t.kind, t.finished, t.uploaded_bytes) = (Kind::Air, false, 82 * gb);
    assert_eq!(say(&t, Lang::Ru), "отдано 82,0 ГБ · до 50× ещё 18,0 ГБ · пиров пока нет");
    assert_eq!(say(&t, Lang::En), "sent 82.0 GB · 18.0 GB more to 50× · no peers yet");
    t.state = StateName::Paused;
    assert_eq!(say(&t, Lang::En), "paused · sent 82.0 GB");
    // A limit of nothing is no «0 of 0».
    (t.kind, t.finished, t.state) = (Kind::Intake, true, StateName::Seeding);
    t.ratio_limit = Some(0.);
    assert_eq!(say(&t, Lang::Ru), "скачано · не раздавать");
}

/// An original of a moved file that stays is said on the row, and in full in Russian too.
#[test]
fn an_original_left_behind_is_on_the_row_and_reads_in_russian() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let mut t =
        crate::views::list::sort::tests::torrent("a", Kind::Intake, StateName::Downloading);
    assert!(!line(&t, None).contains("original"));
    let busy = if cfg!(windows) { 32 } else { 16 };
    t.note = Some(format!(
        "The original of a moved file stays at D:\\inc\\a.mkv: The process cannot access the \
             file because it is being used by another process. (os error {busy}). Close the \
             program that holds it, or delete it yourself; Check again tries at once"
    ));
    assert!(line(&t, None).ends_with(" · a moved file's original stays"), "{}", line(&t, None));
    set_lang(Lang::Ru);
    assert_eq!(
        engine_text(t.note.as_deref().unwrap()),
        "Не удалён оригинал перенесённого файла D:\\inc\\a.mkv: файл занят другой программой. \
             Закройте программу, которая его держит, или удалите его сами; «Проверить снова» \
             попробует сразу"
    );
    // Of a download taken off the list, in the events.
    let gone = t.note.as_deref().unwrap().replace("; Check again tries at once", "");
    assert_eq!(
        engine_text(&gone),
        "Не удалён оригинал перенесённого файла D:\\inc\\a.mkv: файл занят другой программой. \
             Закройте программу, которая его держит, или удалите его сами"
    );
    assert_eq!(
        engine_text(
            "The original of a moved file stays at D:\\inc\\a.mkv: its copy was renamed or moved \
                 since, so it is not deleted. Delete it if you do not need it"
        ),
        "Не удалён оригинал перенесённого файла D:\\inc\\a.mkv: его копию с тех пор \
             переименовали или перенесли, поэтому он не удалён. Удалите его, если он не нужен"
    );
    assert_eq!(
        engine_text(
            "The original of a moved file is still open in another program. Try again in a \
                 few minutes"
        ),
        "Оригинал перенесённого файла ещё открыт в другой программе. Попробуйте через \
             несколько минут"
    );
    set_lang(Lang::En);
}

/// A path that holds a network word is a path, not a tracker's trouble.
#[test]
fn a_torrents_error_is_not_read_as_a_trackers() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let text = r#"error writing to "D:\Kessler\tls.mkv": Access is denied. (os error 5)"#;
    let e = EngineEvent {
        id: 0,
        at_unix: 0,
        kind: EventKind::TorrentError,
        info_hash: None,
        name: None,
        text: text.to_owned(),
        scope: None,
        hidden: false,
    };
    assert_eq!(event_text(&e), text);
}

#[test]
fn errors_read_in_plain_words() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    assert_eq!(
        human_error("bt.example.org · tracker timed out after 20 s"),
        "bt.example.org: the tracker did not answer in time"
    );
    assert_eq!(human_error("something else"), "something else");
    assert_eq!(
        human_error("tracker.example · tracker responded with HTTP 404"),
        "tracker.example: the tracker answered with HTTP 404"
    );
}

/// What the real engine sends (bolttorrent_core, librqbit) reads in Russian in the Russian UI.
#[test]
fn engine_words_read_in_russian() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::Ru);
    let ev = |kind, text: &str| EngineEvent {
        id: 0,
        at_unix: 0,
        kind,
        info_hash: None,
        name: None,
        text: text.to_owned(),
        scope: Some(Kind::Air),
        hidden: false,
    };
    assert_eq!(
        event_text(&ev(
            EventKind::AdapterLost,
            "Adapter \"TorrentVPN\" not found"
        )),
        "Адаптер TorrentVPN пропал: Эфир встал"
    );
    assert_eq!(
        event_text(&ev(EventKind::AdapterLost, "Adapter address changed")),
        "Адрес адаптера сменился: Эфир перезапустился"
    );
    assert_eq!(
        event_text(&ev(
            EventKind::PortFallback,
            "Air port 51413 is reserved or in use. Using port 50122."
        )),
        if !cfg!(windows) {
            "Порт 51413 занят: Эфир слушает порт 50122"
        } else {
            "Порт 51413 занят или зарезервирован Windows: Эфир слушает порт 50122"
        }
    );
    assert_eq!(
        event_text(&ev(
            EventKind::SessionError,
            "Could not start the download session: Could not open a free TCP and UDP port"
        )),
        "Сеть не запустилась: не нашлось свободного порта TCP и UDP"
    );
    assert_eq!(
        human_error(
            "The files do not match the torrent: verified 0 of 1073741824 bytes (0.0%). \
                 This torrent is set to seed only. Choose the folder with the complete original \
                 files and check again"
        ),
        "Файлы не совпадают с торрентом: сверено 0\u{a0}Б из 1,0\u{a0}ГБ. Укажите папку с \
             полными исходными файлами и проверьте снова"
    );
    let denied = if cfg!(windows) { 5 } else { 13 };
    assert_eq!(
        engine_text(&format!(
            "Could not add torrent to the session: error opening \"E:\\x.iso\" in \
                 read/write mode: Access is denied. (os error {denied})"
        )),
        "Не удалось добавить торрент в сессию: не удалось открыть \"E:\\x.iso\": нет доступа"
    );
    // A download that ran out of room, as librqbit says it.
    assert_eq!(
        human_error(
            "error writing to \"lesson-02.mkv\": There is not enough space on the disk. \
                 (os error 112)"
        ),
        "Не удалось записать \"lesson-02.mkv\": на диске нет места"
    );
    assert_eq!(
        engine_text(
            "In E:\\Games, found 5 of 8 files. missing files: A.EXE, B.DAT, C.CFG and 1 more"
        ),
        "В E:\\Games найдено 5 из 8 файлов. Нет файлов: A.EXE, B.DAT, C.CFG и ещё 1"
    );
    // Files of a finished download deleted or moved by hand (bolttorrent_core::engine::paths).
    let gone = "2 of 3 files are not in D:\\dl. Put them back and check again, choose the folder \
                    they are in, or download them again";
    assert!(files_missing(gone) && files_gone(gone));
    assert_eq!(
        engine_text(gone),
        "Не хватает файлов (2 из 3) в D:\\dl. Верните их и проверьте снова, укажите папку, где \
             они лежат, или скачайте их заново"
    );
    let gone = "2 of 3 files are not in D:\\dl, but 1 found in D:\\new. Put them back and check \
                    again, choose the folder they are in, or download them again";
    assert!(files_gone(gone));
    assert!(engine_text(gone).starts_with("Не хватает файлов (2 из 3) в D:\\dl, зато нашлось 1 в D:\\new."));
    let found = "Its files were found under the names they have on the disk in D:\\dl, 8 of 9. \
                     Nothing was renamed or moved";
    let ru = "Файлы нашлись под теми именами, какие у них на диске, в D:\\dl, 8 из 9. Ничего не \
                  переименовано и не перенесено";
    assert_eq!(event_words(EventKind::CheckDone, found), ru);
    set_lang(Lang::En);
    assert_eq!(event_words(EventKind::CheckDone, found), found);
    set_lang(Lang::Ru);
    let left = format!(
        "{found}. What lies under the names it had before was left alone, 8 files, such as \
             D:\\dl\\a.zip"
    );
    assert_eq!(
        event_words(EventKind::CheckDone, &left),
        format!(
            "{ru}. То, что лежит под прежними именами, не тронуто, файлов 8, например \
                 D:\\dl\\a.zip"
        )
    );
    // Issue #54: more than "Files checked".
        for (text, begins) in [
            (
                "File check complete. Everything that could be checked is fine. Pieces that could not \
                 be checked 2, because they also hold bytes of files that are not downloaded and not on \
                 the disk. They will be downloaded again. If you know that your files are whole, choose \
                 \"Mark as complete\"",
                "Файлы проверены. Всё, что можно было проверить, в порядке. Не удалось проверить кусков 2, ",
            ),
            (
                "Parts of 3 files that are not downloaded were found in the folder .unwanted, pieces \
                 that need no download 5",
                "Части файлов, которые не качаются, нашлись в папке .unwanted. Таких файлов 3, ",
            ),
            ("File check complete", "Файлы проверены"),
        ] {
            let said = event_words(EventKind::CheckDone, text);
            assert!(said.starts_with(begins), "{said}");
        }
        let gone = "The files are not in D:\\dl. Put them back and check again. A check without \
                    them downloads them once more";
    assert!(files_missing(gone));
    assert_eq!(
        engine_text(gone),
        "Файлов нет в D:\\dl. Верните их на место и проверьте снова. Проверка без них \
             скачает их заново"
    );
    assert_eq!(
        engine_text(&gone.replace("The files", "2 of 14 files")),
        "Не хватает файлов (2 из 14) в D:\\dl. Верните их на место и проверьте снова. \
             Проверка без них скачает их заново"
    );
    assert_eq!(
        engine_text("Not enough room in D:\\ (12.4 GB needed, 310 MB free)"),
        "В D:\\ не хватает места: нужно 12,4\u{a0}ГБ, свободно 310\u{a0}МБ"
    );
    assert_eq!(
        engine_text(
            "Removed from the list, but 1 of 3 files could not be deleted and stay in D:\\dl: \
                 D:\\dl\\a.mkv: it does not fit into the Recycle Bin"
        ),
        "Убрано из списка, но файлы удалены не все: осталось 1 из 3 в D:\\dl: \
             D:\\dl\\a.mkv: он не помещается в корзину"
    );
    assert_eq!(
        after_colon(&engine_text("Torrent not found in the list")),
        "раздачи нет в списке"
    );
    // Names keep their case after a colon; an unknown reason keeps the engine's words.
    assert_eq!(after_colon("TorrentVPN пропал"), "TorrentVPN пропал");
    assert_eq!(after_colon("HTTP 404"), "HTTP 404");
    assert_eq!(engine_text("Something new"), "Something new");
    set_lang(Lang::En);
}

/// Issues #21 and #29: the journal's lines of a piece withheld before upload and of a
/// download marked complete read in Russian; the latter never as «Файлы проверены».
#[test]
fn the_check_before_upload_reads_in_russian() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::Ru);
    let ev = |kind, text: &str| EngineEvent {
        id: 0,
        at_unix: 0,
        kind,
        info_hash: None,
        name: None,
        text: text.to_owned(),
        scope: Some(Kind::Intake),
        hidden: false,
    };
    let mismatch = event_text(&ev(
        EventKind::TorrentError,
        "Piece 3 in a.bin, b.bin, c.bin and 2 more did not match its hash before upload. \
             Nothing of it was sent. All files are checked again",
    ));
    let unread = event_text(&ev(
        EventKind::TorrentError,
        "Piece 5 in data.bin could not be read before upload (reading 16384 bytes of \
             \"data.bin\" at 0 - failed to fill whole buffer). Nothing of it was sent. All files \
             are checked again",
    ));
    let marked = event_text(&ev(
        EventKind::CheckDone,
        "Marked complete by hand. Each piece is checked before it is uploaded",
    ));
    let failed = engine_text("Could not check the files again: Engine stopped");
    let deleted = event_text(&ev(EventKind::Removed, "Files deleted from the disk: 2"));
    let removed = event_text(&ev(EventKind::Removed, "Removed"));
    set_lang(Lang::En);
    assert_eq!(deleted, "Удалено файлов с\u{a0}диска: 2");
    assert_eq!(removed, "Убрано");
    assert_eq!(
        mismatch,
        "Кусок 3 в a.bin, b.bin, c.bin и ещё 2 не совпал с хешем перед отдачей. Из него \
             ничего не отправлено. Все файлы проверяются заново"
    );
    assert!(unread.starts_with("Кусок 5 в data.bin не прочитался перед отдачей (reading"));
    assert!(unread.ends_with("Все файлы проверяются заново"), "{unread}");
    assert_eq!(
        marked,
        "Отмечено завершённой без проверки. Каждый кусок проверяется перед первой отдачей"
    );
    assert_eq!(failed, "Не удалось заново проверить файлы: движок остановлен");
}

/// Issue #46: a file from a link says how much of it is here and where it comes from, never a
/// word of peers, seeds or a ratio.
#[test]
fn a_file_from_a_link_tells_its_own_story() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    let mut t = crate::views::list::sort::tests::torrent("a.zip", Kind::Intake, StateName::Downloading);
    (t.total_bytes, t.selected_bytes, t.progress_bytes) = (4 << 20, 4 << 20, 1 << 20);
    t.direct = Some(DirectRow { host: "h.example".into(), size_known: true, resumes: true, retry: None });
    (t.down_bps, t.eta_secs) = (1 << 20, Some(3));
    let said = line(&t, None);
    assert!(said.contains(" of ") && said.contains("left") && said.ends_with("h.example"), "{said}");
    (t.down_bps, t.eta_secs) = (0, None);
    t.direct.as_mut().unwrap().retry =
        Some(DirectRetry { in_secs: 20, tries: 1, why: "The connection broke".into() });
    assert!(line(&t, None).contains("trying again in 20 s"));
    let d = t.direct.as_mut().unwrap();
    (d.retry, d.size_known) = (None, false);
    assert!(share_unknown(&t) && line(&t, None).contains("size unknown"));
    (t.state, t.finished) = (StateName::Done, true);
    let said = line(&t, None);
    assert!(said.starts_with("downloaded") && !said.contains("limit"), "{said}");
    assert!(!share_unknown(&t));
    assert_eq!(state_word(&t), "downloaded");
}
