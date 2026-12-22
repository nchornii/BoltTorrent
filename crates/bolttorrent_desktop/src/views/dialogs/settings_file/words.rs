//! What the dialogs of the settings file say of its parts, notes and folders.

use crate::{
    api::{
        BackupDone, BackupLook, BackupMade, BackupNote as Note, BackupPart as Part, BackupParts,
        BackupService as Service, FolderGap, FolderOf,
    },
    format,
    i18n::{L, Lang, count, lang},
    present::engine_text,
};

pub(super) fn say(en: String, ru: String) -> String {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
    }
}

pub(super) fn torrents(n: usize) -> String {
    count(n as u64, ["torrent", "torrents"], ["раздача", "раздачи", "раздач"])
}

/// "A, B, C" and how many more.
fn few(names: &[String]) -> String {
    const SHOWN: usize = 4;
    let mut out = names.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
    let more = names.len().saturating_sub(SHOWN);
    if more > 0 {
        out.push_str(&say(format!(" and {more} more"), format!(" и\u{a0}ещё {more}")));
    }
    out
}

/// The text with a capital letter first.
pub(super) fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

pub(super) fn part_name(part: Part) -> &'static str {
    match part {
        Part::Settings => L("Settings", "Настройки"),
        Part::Categories => L("Categories", "Категории"),
        Part::Tags => L("Tags", "Метки"),
        Part::Rss => L("RSS", "RSS"),
        Part::Schedule => L("Speed schedule", "Расписание скорости"),
        Part::WebUi => L("Web UI", "Веб-интерфейс"),
        Part::Remotes => L("Remote qBittorrent", "Удалённый qBittorrent"),
        Part::Torrents => L("Torrents", "Раздачи"),
    }
}

/// What of the part goes into a file. `n`: torrents in the list.
pub(super) fn part_holds(part: Part, n: usize) -> String {
    match part {
        Part::Settings => L(
            "Limits, folders, look, language, notifications, search sites",
            "Пределы, папки, вид окна, язык, уведомления, поисковые сайты",
        ),
        Part::Categories => L(
            "With their folders, share limits and file rules",
            "С\u{a0}папками, пределами раздачи и\u{a0}правилами для файлов",
        ),
        Part::Tags => "",
        Part::Rss => L("Feeds and download rules", "Ленты и\u{a0}правила скачивания"),
        Part::Schedule => L("Days, hours and their limits", "Дни, часы и\u{a0}пределы для них"),
        Part::WebUi => L(
            "Port, sign-in and security options",
            "Порт, вход и\u{a0}параметры безопасности",
        ),
        Part::Remotes => L(
            "The saved servers, with their user names and the certificates you agreed to",
            "Сохранённые серверы, имена пользователей на\u{a0}них и\u{a0}принятые сертификаты",
        ),
        Part::Torrents => {
            return say(
                format!("A full backup: {} with their .torrent files. Downloaded files are not copied.", torrents(n)),
                format!("Полная копия: {} с\u{a0}файлами .torrent. Скачанное в\u{a0}неё не\u{a0}попадает", torrents(n)),
            );
        }
    }
    .to_owned()
}

/// What the part would bring here; None: nothing that is not here already.
pub(super) fn part_brings(part: Part, look: &BackupLook) -> Option<String> {
    let changes = look.changes.iter().filter(|c| c.part == part).count();
    let settings = |n: usize| {
        count(n as u64, ["change", "changes"], ["изменение", "изменения", "изменений"])
    };
    let mut out: Vec<String> = Vec::new();
    match part {
        Part::Settings | Part::Schedule | Part::WebUi => {
            if changes > 0 {
                out.push(settings(changes));
            }
        }
        Part::Categories => {
            if !look.categories_new.is_empty() {
                let names = few(&look.categories_new);
                out.push(say(format!("New: {names}"), format!("Новые: {names}")));
            }
            if !look.categories_changed.is_empty() {
                let names = few(&look.categories_changed);
                out.push(say(
                    format!("New limits and rules: {names}"),
                    format!("Новые пределы и\u{a0}правила: {names}"),
                ));
            }
        }
        Part::Tags => {
            if !look.tags_new.is_empty() {
                let names = few(&look.tags_new);
                out.push(say(format!("New: {names}"), format!("Новые: {names}")));
            }
        }
        Part::Rss => {
            let r = &look.rss;
            for (n, en, ru) in [
                (r.feeds_new, "new feeds", "новых лент"),
                (r.rules_new, "new rules", "новых правил"),
                (r.rules_replaced, "rules replaced", "заменённых правил"),
                (changes, "options changed", "изменённых параметров"),
            ] {
                if n > 0 {
                    let text = L(en, ru);
                    out.push(format!("{}: {n}", if out.is_empty() { capital(text) } else { text.to_owned() }));
                }
            }
        }
        Part::Remotes => {
            if !look.remotes.new.is_empty() {
                let names = few(&look.remotes.new);
                out.push(say(format!("New: {names}"), format!("Новые: {names}")));
            }
        }
        Part::Torrents => {
            if look.torrents_new > 0 {
                out.push(say(
                    format!("New: {}", look.torrents_new),
                    format!("Новых: {}", look.torrents_new),
                ));
                if look.torrents_here > 0 {
                    out.push(say(
                        format!("here already: {}", look.torrents_here),
                        format!("уже здесь: {}", look.torrents_here),
                    ));
                }
            }
        }
    }
    let joint = if matches!(part, Part::Categories) { ". " } else { ", " };
    (!out.is_empty()).then(|| out.join(joint))
}

fn service(of: Service) -> &'static str {
    match of {
        Service::WebUi => L("Web UI", "веб-интерфейс"),
        Service::LocalApi => L("local HTTP API", "локальный HTTP API"),
        Service::EmbeddedTracker => L("tracker on this computer", "свой трекер"),
        Service::I2p => "I2P",
        Service::DynDns => L("dynamic DNS", "динамический DNS"),
        Service::Proxy => L("proxy", "прокси"),
        Service::Mail => L("e-mail", "почта"),
        Service::SearchSites => L("search sites", "поисковые сайты"),
        Service::RemoteServers => L("remote servers", "удалённые серверы"),
    }
}

/// The notes of the parts taken, those of one kind in one line. True: a warning. `secrets`: the
/// passwords of the file are taken too.
pub(super) fn notes(look: &BackupLook, parts: &BackupParts, secrets: bool) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let (mut off, mut passwords, mut kept) = (Vec::new(), Vec::new(), Vec::new());
    let (mut in_file, mut ordinary) = (false, false);
    for (_, note) in look.notes.iter().filter(|(part, _)| parts.contains(part)) {
        let line = match note {
            Note::StaysOff(of) => {
                off.push(service(*of));
                continue;
            }
            Note::PasswordNeeded { in_file: true, .. } if secrets => continue,
            Note::PasswordNeeded { of, in_file: there } => {
                passwords.push(service(*of));
                in_file |= *there;
                continue;
            }
            // Of the torrents and of the RSS rules: said once.
            Note::OrdinaryNetwork if ordinary => continue,
            Note::OrdinaryNetwork => {
                ordinary = true;
                (true, L(
                    "On the other computer downloads went through one chosen adapter, a VPN for example. Here they use the ordinary network. Choose the adapter in Settings → Network first.",
                    "На том компьютере загрузки шли только через выбранный адаптер, например через VPN. Здесь они пойдут через обычную сеть. Сначала выберите адаптер: «Настройки → Сеть»",
                ).to_owned())
            }
            Note::CategoryFolderKept(name) => {
                kept.push(name.clone());
                continue;
            }
            Note::ProgramLeft(program) => (false, say(
                format!("A program to run is not taken from a file. The file has {program}"),
                format!("Запуск программ из файла не\u{a0}переносится. В\u{a0}файле указано {program}"),
            )),
            Note::ProxyOff(proxy) => (true, say(
                format!("The file has no proxy: downloads stop going through {proxy}."),
                format!("В\u{a0}файле прокси нет: загрузки перестанут идти через {proxy}"),
            )),
            Note::WebUiAddressKept(address) => (false, say(
                format!("The Web UI keeps the address it has: {address} is not an address of this computer."),
                format!("Веб-интерфейс останется на прежнем адресе: {address} не\u{a0}принадлежит этому компьютеру"),
            )),
            Note::WebUiFilesKept => (false, L(
                "The Web UI keeps its certificate and folder: those in the file are not on this computer.",
                "Сертификат и\u{a0}папка веб-интерфейса останутся прежними: указанных в\u{a0}файле на этом компьютере нет",
            ).to_owned()),
            Note::BlocklistKept(list) => (false, say(
                format!("The IP blocklist stays as it is: {list} is not on this computer."),
                format!("Чёрный список останется прежним: {list} на этом компьютере нет"),
            )),
            Note::LimitsPassed(n) => (true, say(
                format!("{} here are past the new limits already. They will stop and stay in the list.", torrents(*n)),
                format!("{} здесь уже за новыми пределами. Они остановятся и\u{a0}останутся в\u{a0}списке", torrents(*n)),
            )),
            Note::LimitsRemove(true) => (true, L(
                "From now on a download that reaches its limit is deleted with its files.",
                "Теперь загрузка, которая дошла до предела, будет удаляться вместе с\u{a0}файлами",
            ).to_owned()),
            Note::LimitsRemove(false) => (true, L(
                "From now on a download that reaches its limit leaves the list. Its files stay.",
                "Теперь загрузка, которая дошла до предела, будет уходить из списка. Файлы останутся",
            ).to_owned()),
            Note::FilesMove(n) => (true, say(
                format!("The download folder changes, and the files of {} in automatic mode move there.", torrents(*n)),
                format!("Папка загрузок сменится, и\u{a0}файлы раздач в\u{a0}автоматическом режиме ({n}) переедут туда"),
            )),
            Note::RulesOff(n) => (false, say(
                format!("RSS rules this version can't read: {n}. They come in switched off."),
                format!("RSS-правил, которые эта версия не\u{a0}понимает: {n}. Они появятся выключенными"),
            )),
            Note::TorrentsBad(names) => {
                let named: Vec<String> = names.iter().filter(|n| !n.is_empty()).cloned().collect();
                let list = if named.is_empty() { String::new() } else { format!(" ({})", few(&named)) };
                (true, say(
                    format!("Torrents left out because their part of the file can't be read: {}{list}.", names.len()),
                    format!("Раздач, которые не\u{a0}читаются и\u{a0}не\u{a0}будут добавлены: {}{list}", names.len()),
                ))
            }
            Note::AirTorrents { torrents: n, adapter } => (false, say(
                format!("{} seed through a VPN. They come in stopped and use only the adapter chosen here, {adapter}.", torrents(*n)),
                format!("Через VPN раздаются: {n}. Они появятся остановленными и\u{a0}пойдут только через адаптер, выбранный здесь: {adapter}"),
            )),
        };
        out.push(line);
    }
    if !kept.is_empty() {
        let names = few(&kept);
        out.push((false, say(
            format!("These categories keep the folder they have here: {names}."),
            format!("Папка останется прежней у\u{a0}категорий: {names}"),
        )));
    }
    if !off.is_empty() {
        let names = off.join(", ");
        out.push((false, say(
            format!("On in the file, but not switched on here: {names}. Turn it on in Settings if you need it."),
            format!("В\u{a0}файле включено, а\u{a0}здесь само не\u{a0}включится: {names}. Если нужно, включите в\u{a0}настройках"),
        )));
    }
    if !passwords.is_empty() {
        let names = passwords.join(", ");
        out.push((false, match in_file {
            true => say(
                format!("Without the passwords from the file you type them again: {names}."),
                format!("Без паролей из файла их придётся ввести заново: {names}"),
            ),
            false => say(
                format!("Type the password again after the import: {names}."),
                format!("После импорта введите пароль заново: {names}"),
            ),
        }));
    }
    if parts.contains(&Part::Torrents)
        && !parts.contains(&Part::Categories)
        && look.torrents_new > 0
        && !look.categories_new.is_empty()
    {
        out.push((false, L(
            "Without Categories, new torrents whose category is not here come in without one.",
            "Если не\u{a0}брать категории, новые раздачи, чьей категории здесь нет, появятся без неё",
        ).to_owned()));
    }
    // What can cost something is read first.
    out.sort_by_key(|(warn, _)| !warn);
    out
}

fn needs(of: &FolderOf) -> String {
    match of {
        FolderOf::Downloads => L("download folder", "папка загрузок"),
        FolderOf::Completed => L("finished downloads", "готовые загрузки"),
        FolderOf::Incomplete => L("unfinished downloads", "недокачанное"),
        FolderOf::CopyAdded => {
            L("copies of added .torrent files", "копии .torrent добавленных раздач")
        }
        FolderOf::CopyFinished => {
            L("copies of finished .torrent files", "копии .torrent готовых загрузок")
        }
        FolderOf::Watch => L("watched folder", "папка слежения"),
        FolderOf::LogFile => L("log folder", "папка журнала"),
        FolderOf::Blocklist => L("IP blocklist", "чёрный список"),
        FolderOf::Category(name) => {
            return say(format!("category “{name}”"), format!("категория «{name}»"));
        }
        FolderOf::Rule(name) => {
            return say(format!("RSS rule “{name}”"), format!("RSS-правило «{name}»"));
        }
    }
    .to_owned()
}

fn part_of(of: &FolderOf) -> Part {
    match of {
        FolderOf::Category(_) => Part::Categories,
        FolderOf::Rule(_) => Part::Rss,
        _ => Part::Settings,
    }
}

/// What waits for a missing folder, of the parts taken; None: nothing does.
pub(super) fn gap_line(gap: &FolderGap, parts: &BackupParts) -> Option<String> {
    let mut all = Vec::new();
    if gap.torrents > 0 && parts.contains(&Part::Torrents) {
        all.push(torrents(gap.torrents));
    }
    all.extend(gap.of.iter().filter(|of| parts.contains(&part_of(of))).map(needs));
    if all.is_empty() {
        return None;
    }
    let who = few(&all);
    Some(if gap.there {
        say(
            format!("The folder is here, their files are not: {who}"),
            format!("Папка на месте, а\u{a0}файлов в\u{a0}ней нет: {who}"),
        )
    } else {
        capital(&who)
    })
}

/// "Saved 18 Dec 2026, 14:02 by BoltTorrent 2.4.1 on Windows".
pub(super) fn made(look: &BackupLook) -> String {
    let system = match look.system.as_str() {
        "windows" => "Windows",
        "macos" => L("a Mac", "Mac"),
        other => other,
    };
    let mut out = L("Saved", "Сохранено").to_owned();
    if look.made_unix > 0 {
        let d = format::local(look.made_unix);
        let (date, time) = (d.date_naive(), format::clock(look.made_unix, false));
        out = format!(
            "{out} {} {} {}, {time}",
            chrono::Datelike::day(&date),
            format::month_short(date),
            chrono::Datelike::year(&date),
        );
    }
    if !look.app_version.is_empty() {
        let v = &look.app_version;
        out.push_str(&say(format!(" by BoltTorrent {v}"), format!(", BoltTorrent {v}")));
    }
    if !system.is_empty() {
        out.push_str(&say(format!(" on {system}"), format!(", {system}")));
    }
    out
}

/// The toast after an export.
pub(super) fn saved(m: &BackupMade) -> String {
    let file = m.file.display();
    let mut out = say(
        format!("Settings saved to {file} ({}).", format::bytes(m.bytes)),
        format!("Настройки сохранены в {file} ({}).", format::bytes(m.bytes)),
    );
    if m.torrents_left > 0 {
        out.push_str(&say(
            format!(" Torrents left out, their .torrent files can't be read: {}.", m.torrents_left),
            format!(" Раздач не\u{a0}попало: {}, их файлы .torrent не\u{a0}читаются.", m.torrents_left),
        ));
    }
    out
}

/// How an import went; true: something of it could not be brought in.
pub(super) fn outcome(d: &BackupDone) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    if d.torrents_added > 0 {
        out.push((false, say(
            format!("Added {}, all stopped. Start them once you have checked their folders.", torrents(d.torrents_added)),
            format!("Добавлено: {}, все остановлены. Проверьте их папки и\u{a0}запускайте", torrents(d.torrents_added)),
        )));
    }
    for (part, why) in &d.problems {
        out.push((true, format!("{}: {}", part_name(*part), engine_text(why))));
    }
    if !d.torrents_failed.is_empty() {
        const SHOWN: usize = 5;
        for (name, why) in d.torrents_failed.iter().take(SHOWN) {
            let why = engine_text(why);
            out.push((true, say(
                format!("Not added: {name}. {why}"),
                format!("Не\u{a0}добавлена: {name}. {why}"),
            )));
        }
        let more = d.torrents_failed.len().saturating_sub(SHOWN);
        if more > 0 {
            out.push((true, say(
                format!("Torrents left out besides: {more}. The log names them."),
                format!("И\u{a0}ещё раздач не\u{a0}добавлено: {more}. Они названы в\u{a0}журнале"),
            )));
        }
    }
    if out.is_empty() {
        out.push((false, L(
            "What you chose is in place.",
            "Всё выбранное на месте",
        ).to_owned()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::set_lang;

    fn look() -> BackupLook {
        let password = |in_file| Note::PasswordNeeded { of: Service::Mail, in_file };
        BackupLook {
            has: BackupParts::from(Part::ALL),
            categories_new: vec!["Films".into()],
            torrents_new: 3,
            notes: vec![
                (Part::Settings, Note::StaysOff(Service::I2p)),
                (Part::Settings, password(true)),
                (Part::Settings, Note::LimitsRemove(true)),
                (Part::Categories, Note::CategoryFolderKept("Linux".into())),
                (Part::WebUi, Note::StaysOff(Service::WebUi)),
                (Part::Rss, Note::OrdinaryNetwork),
                (Part::Torrents, Note::OrdinaryNetwork),
            ],
            gaps: vec![FolderGap {
                folder: "F:\\Films".into(),
                there: false,
                torrents: 31,
                of: vec![FolderOf::Category("Films".into()), FolderOf::Watch],
            }],
            ..BackupLook::default()
        }
    }

    /// The notes are those of the parts taken, a kind in a line, what may cost files first.
    #[test]
    fn notes_follow_what_is_ticked() {
        let _g = crate::i18n::TEST_LOCK.lock();
        set_lang(Lang::En);
        let look = look();
        let all = notes(&look, &look.has, false);
        assert!(all[0].0 && all[0].1.contains("deleted with its files"), "{all:?}");
        assert_eq!(all.iter().filter(|(warn, _)| *warn).count(), 2, "the network is told once");
        let off: Vec<_> = all.iter().filter(|(_, l)| l.contains("not switched on")).collect();
        assert_eq!(off.len(), 1);
        assert!(off[0].1.contains("I2P, Web UI"));
        let password = |l: &[(bool, String)]| l.iter().any(|(_, l)| l.contains("e-mail"));
        assert!(password(&all) && !password(&notes(&look, &look.has, true)), "it is in the file");
        let torrents = BackupParts::from([Part::Torrents]);
        let some = notes(&look, &torrents, false);
        assert_eq!(some.len(), 2, "{some:?}");
        assert!(some[1].1.starts_with("Without Categories"));
    }

    #[test]
    fn a_missing_folder_names_what_waits_for_it() {
        let _g = crate::i18n::TEST_LOCK.lock();
        let gap = &look().gaps[0];
        set_lang(Lang::En);
        let of = |parts: &[Part]| gap_line(gap, &parts.iter().copied().collect());
        assert_eq!(of(&Part::ALL).unwrap(), "31 torrents, category “Films”, watched folder");
        assert_eq!(of(&[Part::Settings]).unwrap(), "Watched folder");
        assert_eq!(of(&[Part::Rss]), None);
        set_lang(Lang::Ru);
        assert_eq!(of(&[Part::Torrents]).unwrap(), "31 раздача");
        set_lang(Lang::En);
    }

    #[test]
    fn the_outcome_names_what_was_left_out() {
        let _g = crate::i18n::TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut d = BackupDone::default();
        assert_eq!(outcome(&d).len(), 1);
        d.torrents_added = 2;
        d.torrents_failed = (0..8).map(|i| (format!("T{i}"), "why".to_owned())).collect();
        d.problems = vec![(Part::Rss, "disk full".into())];
        let lines = outcome(&d);
        assert_eq!(lines.iter().filter(|(bad, _)| *bad).count(), 1 + 5 + 1);
        assert!(lines[0].1.contains("2 torrents, all stopped"), "{}", lines[0].1);
        assert!(lines[1].1.starts_with("RSS: disk full"));
        assert!(lines.last().unwrap().1.contains('3'));
    }
}
