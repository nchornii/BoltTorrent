//! English words that say two things. The Russian text beside them in the code tells which one is
//! meant, so a call stays `L("Open", "Открыть")`, and a translator sees each meaning as a text of
//! its own, with these words about it.

use std::{collections::HashMap, sync::LazyLock};

/// The English text, its Russian one and what it means there.
#[rustfmt::skip]
pub const MEANINGS: &[(&str, &str, &str)] = &[
    ("Space", "Пробел", "the key on the keyboard"),
    ("Left", "Слева", "the left side"),
    ("Open", "Развёрнут", "a panel that is unfolded, not folded"),
    ("Download", "Загрузка", "one download, a thing in the list"),
    ("Download", "Приём", "incoming traffic, the opposite of upload"),
    ("Link", "Связь", "a connection, not an address"),
    ("Night", "Ночные", "a group of awards: those of the night"),
    ("Dark", "Тёмные", "themes, several of them"),
    ("Light", "Светлые", "themes, several of them"),
    ("All", "Всё", "everything there is, not only torrents"),
    ("All", "Вся", "the whole of it"),
    ("Active", "Работает", "one that works now"),
    ("Stopped", "Раздача остановлена", "an event: the torrent was stopped"),
    ("Downloading", "Качаются", "a filter: the torrents that download"),
    ("Downloading", "Скачивание", "a heading: how things are downloaded"),
    ("Seeding", "Раздаются", "a filter: the torrents that seed"),
    ("Seeding", "Раздача", "a heading: how things are seeded"),
    ("Checking", "Проверка", "a heading: the check of files"),
    ("Completed", "Скачана", "one torrent, or the time it was completed at"),
    ("Ratio", "Рейт.", "the head of a narrow column: make it short"),
    ("Search", "Найти", "a button: start the search"),
    ("Install", "Установка", "a heading: the installation"),
    ("Uninstall", "Удаление", "a heading: the removal of the program"),
    ("Sleep", "Сон компьютера", "a heading: the sleep of the computer"),
    ("Removed", "Уберём", "a heading over what will be taken away"),
    ("Days", "Днях", "a unit of time beside a number: 30 days"),
    ("seed", "раздача", "a torrent of yours that is seeded, not a peer: you have 37 seeds"),
    ("Both", "Всё", "both kinds of traffic together"),
    ("None", "Без категории", "torrents with no category"),
    ("Waiting", "Ждут сеть", "torrents that wait for the network"),
    ("Connected", "На связи", "peers that are connected"),
    ("From", "От кого", "the sender of an e-mail"),
    ("seeding", "раздаются", "of several torrents"),
    ("checking", "проверяются", "of several torrents"),
    ("waiting for check", "ждут проверки", "of several torrents"),
    ("waiting to load", "ещё не открыты", "of several torrents"),
    ("Waiting to load", "Ещё не открыты", "of several torrents"),
    (" as {than}", ", сколько {than}", "follows “as much”: as much as in March"),
    ("torrent", "раздачи", "after a word that takes another case: of 3 torrents, for 3 torrents"),
    ("torrent", "раздачу", "the object of an action: remove 3 torrents"),
    ("download", "загрузку", "the object of an action: remove 3 downloads"),
    ("peer", "пира", "after a word that takes another case: up to 3 peers"),
    ("file", "файла", "after a word that takes another case: 2 of 5 files"),
    ("piece", "куска", "after a word that takes another case: 2 of 5 pieces"),
    ("day", "дня", "after a word that takes another case: for 3 days"),
    ("line", "строку", "the object of an action: copy 3 lines"),
];

type ByRussian = Vec<(&'static str, &'static str)>;

static ALL: LazyLock<HashMap<&str, ByRussian>> = LazyLock::new(|| {
    let mut out: HashMap<&str, ByRussian> = HashMap::new();
    MEANINGS.iter().for_each(|(en, ru, what)| out.entry(en).or_default().push((ru, what)));
    out
});

pub fn of(en: &str, ru: &str) -> Option<&'static str> {
    ALL.get(en)?.iter().find(|(r, _)| *r == ru).map(|(_, what)| *what)
}
