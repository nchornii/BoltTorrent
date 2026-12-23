//! What a line of the journal says in the window (issue #37), for every event: a new one without its
//! words does not compile. The engine has English of its own for the log file and the API.

use crate::{
    api::{JournalEvent, LogEvent, PeerEnd},
    format::{bytes, count, decimal, percent_sign, speed},
    i18n::{L, Lf, plural},
    present::{engine_text, event_words, human_error},
};

pub fn text(e: &LogEvent) -> String {
    match e {
        LogEvent::Engine(kind, text) => event_words((*kind).into(), text),
        LogEvent::Session(e) => said(e),
    }
}

/// How much is here, in tenths of a percent and rounded down: not all of it never reads as 100.
fn share(have: u64, total: u64) -> String {
    let tenths = (have as f64 / total.max(1) as f64 * 1000.).floor() as u64;
    format!("{}{}", decimal(format!("{}.{}", tenths / 10, tenths % 10)), percent_sign())
}

fn said(e: &JournalEvent) -> String {
    let peers = |n: u32| count(u64::from(n), ["peer", "peers"], ["пир", "пира", "пиров"]);
    let ru_found = |n: u32| plural(u64::from(n), ["", ""], ["найден", "найдено", "найдено"]);
    match e {
        JournalEvent::TrackerAsked { host } => Lf!("Asking {host}", "Спрашиваем {host}"),
        JournalEvent::TrackerAnswered { host, peers: n, swarm: None } => {
            Lf!("{host} answered: {peers}", "{host} ответил: {peers}", peers = peers(*n))
        }
        JournalEvent::TrackerAnswered { host, peers: n, swarm: Some((seeds, leechers)) } => Lf!(
            "{host} answered: {peers}. In the swarm: {seeds} seeding, {leechers} downloading",
            "{host} ответил: {peers}. Всего раздают {seeds}, качают {leechers}",
            peers = peers(*n),
        ),
        JournalEvent::TrackerWarned { host, text } => {
            Lf!("{host} warns: {text}", "{host} предупреждает: {text}")
        }
        // A tracker's failure reads as in the Trackers tab and in the torrent's own state.
        JournalEvent::TrackerFailed { host, error, .. } => human_error(&format!("{host} · {error}")),
        JournalEvent::DhtAsked { found: 0 } => {
            L("DHT: no peers this time", "DHT: на этот раз никого").to_owned()
        }
        JournalEvent::DhtAsked { found } => {
            Lf!("DHT: {peers} found", "DHT: {ru_found} {peers}", peers = peers(*found), ru_found = ru_found(*found))
        }
        JournalEvent::LooksForPeers { bps: 0, share } => Lf!(
            "Receiving nothing, and its share is {share}: looking for more peers",
            "Ничего не приходит, а её доля {share}: ищем ещё пиров",
            share = speed(*share),
        ),
        JournalEvent::LooksForPeers { bps, share } => Lf!(
            "Slower than its share ({now} of {share}): looking for more peers",
            "Медленнее своей доли ({now} из {share}): ищем ещё пиров",
            now = speed(*bps),
            share = speed(*share),
        ),
        JournalEvent::DhtSearchStarted => {
            L("DHT search started by hand", "Поиск в DHT запущен вручную").to_owned()
        }
        JournalEvent::DhtSearchEnded { found: 0, .. } => {
            L("DHT search finished: no peers found", "Поиск в DHT закончен: никого не нашли").to_owned()
        }
        JournalEvent::DhtSearchEnded { found, new } => Lf!(
            "DHT search finished: {peers} found, {new} new",
            "Поиск в DHT закончен: {ru_found} {peers}, из них новых {new}",
            peers = peers(*found),
            ru_found = ru_found(*found),
        ),
        JournalEvent::PeerConnected { incoming, over, encrypted } => format!(
            "{}, {}{}",
            if *incoming {
                L("Connected: incoming", "Подключился к нам")
            } else {
                L("Connected: outgoing", "Подключились к нему")
            },
            over.name(),
            if *encrypted { L(", encrypted", ", с шифрованием") } else { "" }
        ),
        JournalEvent::PeerClient { name } => Lf!("Client: {name}", "Клиент: {name}"),
        JournalEvent::PeerLeft { why } => {
            Lf!("Disconnected: {why}", "Отключились: {why}", why = end(why))
        }
        JournalEvent::PeerNotReached { why } => {
            Lf!("Could not connect: {why}", "Не удалось подключиться: {why}", why = end(why))
        }
        JournalEvent::PeerBanned { incoming: true } => L(
            "A banned address tried to connect: refused",
            "Заблокированный адрес просился к нам: отказали",
        )
        .to_owned(),
        JournalEvent::PeerBanned { incoming: false } => L(
            "The address is banned: not connecting to it",
            "Адрес заблокирован: не подключаемся к нему",
        )
        .to_owned(),
        JournalEvent::PeerDistrusted => L(
            "Keeps sending bad data: refused until BoltTorrent restarts",
            "Снова и снова шлёт испорченное: не общаемся с ним до перезапуска BoltTorrent",
        )
        .to_owned(),
        JournalEvent::PieceBad { piece, mixed: false } => Lf!(
            "Piece {piece} from this peer is damaged: downloading it again",
            "Прислал испорченный кусок {piece}: качаем его заново",
        ),
        JournalEvent::PieceBad { piece, mixed: true } => Lf!(
            "Piece {piece}, put together from several peers, is damaged: downloading it again",
            "Кусок {piece}, собранный от нескольких пиров, испорчен: качаем его заново",
        ),
        JournalEvent::Started => L("Started", "Раздача запущена").to_owned(),
        JournalEvent::Stopped { peers: 0 } => L("Stopped", "Раздача остановлена").to_owned(),
        JournalEvent::Stopped { peers: n } => Lf!(
            "Stopped: {peers} disconnected",
            "Раздача остановлена: отключили {peers}",
            peers = count(u64::from(*n), ["peer", "peers"], ["пира", "пиров", "пиров"]),
        ),
        JournalEvent::FilesChecked { have, total } if have >= total => Lf!(
            "Files checked: everything is here ({size})",
            "Файлы проверены: всё на месте ({size})",
            size = bytes(*total),
        ),
        JournalEvent::FilesChecked { have, total } => Lf!(
            "Files checked: {share} is here, {size} missing",
            "Файлы проверены: есть {share}, не хватает {size}",
            share = share(*have, *total),
            size = bytes(total - have),
        ),
        JournalEvent::FilesMoved { files: None, to } => Lf!("Files moved to {to}", "Файлы перенесены в {to}"),
        JournalEvent::FilesMoved { files: Some(1), to } => {
            Lf!("1 finished file moved to {to}", "Готовый файл перенесён в {to}")
        }
        JournalEvent::FilesMoved { files: Some(n), to } => {
            Lf!("{n} finished files moved to {to}", "Перенесены готовые файлы ({n}) в {to}")
        }
        // Every one of the engine's comes as `LogEvent::Engine`; one it has no code for keeps
        // its text.
        JournalEvent::App { text, .. } => engine_text(text),
    }
}

fn end(why: &PeerEnd) -> String {
    match why {
        PeerEnd::Closed => L("the peer closed the connection", "пир закрыл соединение"),
        PeerEnd::Reset => L("the connection was lost", "соединение оборвалось"),
        PeerEnd::TimedOut => L("no answer in time", "нет ответа"),
        PeerEnd::Refused => L("the connection was refused", "в соединении отказано"),
        PeerEnd::Unreachable => L("the address cannot be reached", "до адреса не добраться"),
        PeerEnd::NothingToShare => {
            L("neither side needs anything from the other", "друг от друга больше ничего не нужно")
        }
        PeerEnd::Banned => L("the address is banned or blocked", "адрес заблокирован"),
        PeerEnd::OtherTorrent => L("the peer does not have this torrent", "у пира нет этой раздачи"),
        PeerEnd::Ourselves => L("it is this BoltTorrent itself", "это сам BoltTorrent"),
        PeerEnd::Stopped => L("the torrent was stopped", "раздача остановлена"),
        PeerEnd::BadData => L("it sent bad data", "прислал испорченные данные"),
        PeerEnd::Protocol => {
            L("the peer sent something no client should", "пир прислал то, чего клиенты не шлют")
        }
        PeerEnd::Other(text) => return engine_text(text),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::JournalWire,
        i18n::{Lang, TEST_LOCK, set_lang},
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
            JournalEvent::LooksForPeers { bps: 800 * 1024, share: 3 << 20 },
            JournalEvent::LooksForPeers { bps: 0, share: 3 << 20 },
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
