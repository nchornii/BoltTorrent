//! What a line of the journal says in the window (issue #37). English is the engine's own, but
//! for a tracker's error, a size and a spell of uploading, which read as everywhere else in the
//! window. Russian is written here for every event: a new one without its words does not compile.

use crate::{
    api::{JournalEvent, LogEvent, PeerEnd},
    format::{bytes, count},
    i18n::{Lang, lang},
    present::{engine_text, event_words, human_error},
};

pub fn text(e: &LogEvent) -> String {
    match e {
        LogEvent::Engine(kind, text) => event_words((*kind).into(), text),
        // A tracker's failure reads as in the Trackers tab and in the torrent's own state.
        LogEvent::Session(JournalEvent::TrackerFailed { host, error, .. }) => {
            human_error(&format!("{host} · {error}"))
        }
        LogEvent::Session(e) => match lang() {
            Lang::En => english(e),
            Lang::Ru => russian(e),
        },
    }
}

fn english(e: &JournalEvent) -> String {
    match e {
        JournalEvent::FilesChecked { have, total } if have >= total => {
            format!("Files checked: everything is here ({})", bytes(*total))
        }
        JournalEvent::FilesChecked { have, total } => format!(
            "Files checked: {}% is here, {} missing",
            share(*have, *total),
            bytes(total - have)
        ),
        e => e.text(),
    }
}

/// How much is here, in tenths of a percent and rounded down: not all of it never reads as 100.
fn share(have: u64, total: u64) -> String {
    let tenths = (have as f64 / total.max(1) as f64 * 1000.).floor() as u64;
    let mark = match lang() {
        Lang::En => '.',
        Lang::Ru => ',',
    };
    format!("{}{mark}{}", tenths / 10, tenths % 10)
}

fn russian(e: &JournalEvent) -> String {
    let peers = |n: u32| count(u64::from(n), ["", ""], ["пир", "пира", "пиров"]);
    match e {
        JournalEvent::TrackerAsked { host } => format!("Спрашиваем {host}"),
        JournalEvent::TrackerAnswered { host, peers: n, swarm } => {
            let said = format!("{host} ответил: {}", peers(*n));
            match swarm {
                Some((seeds, leechers)) => {
                    format!("{said}. Всего раздают {seeds}, качают {leechers}")
                }
                None => said,
            }
        }
        JournalEvent::TrackerWarned { host, text } => format!("{host} предупреждает: {text}"),
        JournalEvent::TrackerFailed { host, error, .. } => format!("{host}: {error}"),
        JournalEvent::DhtAsked { found: 0 } => "DHT: на этот раз никого".to_owned(),
        JournalEvent::DhtAsked { found } => format!("DHT: {}", found_ru(*found)),
        JournalEvent::DhtSearchStarted => "Поиск в DHT запущен вручную".to_owned(),
        JournalEvent::DhtSearchEnded { found: 0, .. } => {
            "Поиск в DHT закончен: никого не нашли".to_owned()
        }
        JournalEvent::DhtSearchEnded { found, new } => {
            format!("Поиск в DHT закончен: {}, из них новых {new}", found_ru(*found))
        }
        JournalEvent::PeerConnected { incoming, over, encrypted } => format!(
            "{}, {}{}",
            if *incoming { "Подключился к нам" } else { "Подключились к нему" },
            over.name(),
            if *encrypted { ", с шифрованием" } else { "" }
        ),
        JournalEvent::PeerClient { name } => format!("Клиент: {name}"),
        JournalEvent::PeerLeft { why } => format!("Отключились: {}", end_ru(why)),
        JournalEvent::PeerNotReached { why } => format!("Не удалось подключиться: {}", end_ru(why)),
        JournalEvent::PeerBanned { incoming: true } => {
            "Заблокированный адрес просился к нам: отказали".to_owned()
        }
        JournalEvent::PeerBanned { incoming: false } => {
            "Адрес заблокирован: не подключаемся к нему".to_owned()
        }
        JournalEvent::PeerDistrusted => {
            "Снова и снова шлёт испорченное: не общаемся с ним до перезапуска BoltTorrent".to_owned()
        }
        JournalEvent::PieceBad { piece, mixed: false } => {
            format!("Прислал испорченный кусок {piece}: качаем его заново")
        }
        JournalEvent::PieceBad { piece, mixed: true } => {
            format!("Кусок {piece}, собранный от нескольких пиров, испорчен: качаем его заново")
        }
        JournalEvent::Started => "Раздача запущена".to_owned(),
        JournalEvent::Stopped { peers: 0 } => "Раздача остановлена".to_owned(),
        JournalEvent::Stopped { peers: n } => {
            format!("Раздача остановлена: отключили {}", peers_acc(*n))
        }
        JournalEvent::FilesChecked { have, total } if have >= total => {
            format!("Файлы проверены: всё на месте ({})", bytes(*total))
        }
        JournalEvent::FilesChecked { have, total } => format!(
            "Файлы проверены: есть {}\u{a0}%, не хватает {}",
            share(*have, *total),
            bytes(total - have)
        ),
        JournalEvent::FilesMoved { files: None, to } => format!("Файлы перенесены в {to}"),
        JournalEvent::FilesMoved { files: Some(n), to } => format!(
            "{} {to}",
            match n {
                1 => "Готовый файл перенесён в".to_owned(),
                n => format!(
                    "Перенесены готовые файлы ({n}) в"
                ),
            }
        ),
        // Every one of the engine's comes as `LogEvent::Engine`; one it has no code for keeps
        // its text.
        JournalEvent::App { text, .. } => engine_text(text),
    }
}

/// "найден 1 пир", "найдено 23 пира".
fn found_ru(n: u32) -> String {
    let n = u64::from(n);
    let verb = count(n, ["", ""], ["найден", "найдено", "найдено"]);
    let verb = verb.split_once(' ').map_or("", |(_, verb)| verb);
    format!("{verb} {}", count(n, ["", ""], ["пир", "пира", "пиров"]))
}

/// "отключили 1 пира", "отключили 5 пиров".
fn peers_acc(n: u32) -> String {
    count(u64::from(n), ["", ""], ["пира", "пиров", "пиров"])
}

fn end_ru(why: &PeerEnd) -> String {
    match why {
        PeerEnd::Closed => "пир закрыл соединение",
        PeerEnd::Reset => "соединение оборвалось",
        PeerEnd::TimedOut => "нет ответа",
        PeerEnd::Refused => "в соединении отказано",
        PeerEnd::Unreachable => "до адреса не добраться",
        PeerEnd::NothingToShare => "друг от друга больше ничего не нужно",
        PeerEnd::Banned => "адрес заблокирован",
        PeerEnd::OtherTorrent => "у пира нет этой раздачи",
        PeerEnd::Ourselves => "это сам BoltTorrent",
        PeerEnd::Stopped => "раздача остановлена",
        PeerEnd::BadData => "прислал испорченные данные",
        PeerEnd::Protocol => "пир прислал то, чего клиенты не шлют",
        PeerEnd::Other(text) => return engine_text(text),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::JournalWire,
        i18n::{TEST_LOCK, set_lang},
    };

    /// One of every kind, with both of its shapes where it has two.
    fn every() -> Vec<JournalEvent> {
        let host = || "t.example.org".into();
        vec![
            JournalEvent::TrackerAsked { host: host() },
            JournalEvent::TrackerAnswered { host: host(), peers: 12, swarm: Some((5, 40)) },
            JournalEvent::TrackerAnswered { host: host(), peers: 1, swarm: None },
            JournalEvent::TrackerWarned { host: host(), text: "please update".into() },
            JournalEvent::TrackerFailed { host: host(), error: "timed out".into(), again: false },
            JournalEvent::DhtAsked { found: 0 },
            JournalEvent::DhtAsked { found: 21 },
            JournalEvent::DhtSearchStarted,
            JournalEvent::DhtSearchEnded { found: 0, new: 0 },
            JournalEvent::DhtSearchEnded { found: 23, new: 6 },
            JournalEvent::PeerConnected { incoming: true, over: JournalWire::Utp, encrypted: true },
            JournalEvent::PeerConnected { incoming: false, over: JournalWire::Tcp, encrypted: false },
            JournalEvent::PeerClient { name: "qBittorrent 5.0.3".into() },
            JournalEvent::PeerLeft { why: PeerEnd::Closed },
            JournalEvent::PeerNotReached { why: PeerEnd::TimedOut },
            JournalEvent::PeerBanned { incoming: true },
            JournalEvent::PeerBanned { incoming: false },
            JournalEvent::PeerDistrusted,
            JournalEvent::PieceBad { piece: 412, mixed: false },
            JournalEvent::PieceBad { piece: 412, mixed: true },
            JournalEvent::Started,
            JournalEvent::Stopped { peers: 0 },
            JournalEvent::Stopped { peers: 21 },
            JournalEvent::FilesChecked { have: 1, total: 3 },
            JournalEvent::FilesChecked { have: 3, total: 3 },
            JournalEvent::FilesMoved { files: None, to: "D:\\Films".into() },
            JournalEvent::FilesMoved { files: Some(1), to: "D:\\Films".into() },
            JournalEvent::FilesMoved { files: Some(3), to: "D:\\Films".into() },
        ]
    }

    #[test]
    fn every_event_has_words_in_both_languages() {
        let _g = TEST_LOCK.lock();
        let say = |lang| {
            set_lang(lang);
            every()
                .into_iter()
                .map(|e| text(&LogEvent::Session(e)))
                .collect::<Vec<_>>()
        };
        let (en, ru) = (say(Lang::En), say(Lang::Ru));
        set_lang(Lang::En);
        let cyrillic = |s: &str| s.chars().any(|c| ('а'..='я').contains(&c.to_ascii_lowercase()));
        for (en, ru) in en.iter().zip(&ru) {
            assert!(!en.is_empty() && !cyrillic(en), "{en}");
            assert!(cyrillic(ru), "{ru}");
            assert_ne!(en, ru);
        }
        assert_eq!(en[4], "t.example.org: the tracker did not answer in time");
        assert_eq!(ru[1], "t.example.org ответил: 12 пиров. Всего раздают 5, качают 40");
        assert_eq!(ru[4], "t.example.org: трекер не ответил вовремя");
        assert_eq!(ru[6], "DHT: найден 21 пир");
        assert_eq!(ru[9], "Поиск в DHT закончен: найдено 23 пира, из них новых 6");
        assert_eq!(ru[22], "Раздача остановлена: отключили 21 пира");
        assert_eq!(en[23], "Files checked: 33.3% is here, 2\u{a0}B missing");
        assert_eq!(ru[23], "Файлы проверены: есть 33,3\u{a0}%, не хватает 2\u{a0}Б");
        assert_eq!(ru[27], "Перенесены готовые файлы (3) в D:\\Films");
    }

    #[test]
    fn the_engines_events_read_as_in_the_other_journal() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let kind = bolttorrent_core::EventKind::Upload;
        let spell = "bytes=1048576;secs=600;peers=2".to_owned();
        assert_eq!(
            text(&LogEvent::Engine(kind, spell.clone())),
            event_words(kind.into(), &spell)
        );
        assert_eq!(
            text(&LogEvent::Engine(bolttorrent_core::EventKind::CheckDone, "File check complete".into())),
            "Файлы проверены"
        );
        set_lang(Lang::En);
    }
}
