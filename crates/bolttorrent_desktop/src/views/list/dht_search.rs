//! "Search DHT now" (issue #37): one round of DHT lookups for each public download picked, out of
//! turn. A toast says that the search runs, and another one what it found: the answer comes from
//! the torrent's journal, seconds later.

use std::{sync::Arc, time::Duration};

use gpui_kit::{AsyncApp, Context, Entity, WeakEntity};

use crate::{
    api::{Backend, DhtSearch, DhtSearchResult, JournalEvent, Kind, LogEvent, Torrent},
    i18n::{L, count},
    model::{AppModel, ToastTone},
};

use super::actions::{l2, report};

/// A private torrent never asks the DHT, and Air is not searched for by hand: neither is offered
/// it. The engine refuses them too, with the reason.
pub fn can_search_dht(t: &Torrent) -> bool {
    t.kind == Kind::Intake && !t.private
}

/// How often and how long the journal is asked for a search's end. A search takes seconds; one
/// that nobody answers ends with its nodes' time-outs.
const ASK_EVERY: Duration = Duration::from_secs(1);
const ASK_TIMES: usize = 90;

pub(super) fn run<V: 'static>(model: &Entity<AppModel>, hashes: Vec<String>, cx: &mut Context<V>) {
    if hashes.is_empty() {
        return;
    }
    let model = model.clone();
    let b = model.read(cx).backend();
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let mut said = Vec::new();
        let mut running = Vec::new();
        let mut errors = Vec::new();
        for h in &hashes {
            match b.search_dht(h).await {
                Ok(DhtSearch { result, line }) => {
                    said.push(result);
                    running.extend(line.map(|line| (h.clone(), line)));
                }
                Err(e) => errors.push(e),
            }
        }
        model.update(cx, |m, cx| {
            if let Some((text, tone)) = started_text(&said) {
                m.toast(text, tone, None, None, cx);
            }
            if !errors.is_empty() {
                let what = L("Couldn't search the DHT", "Не удалось поискать в DHT");
                report(m, what, hashes.len(), &errors, None, cx);
            }
        });
        let (mut found, mut new, mut ended) = (0, 0, 0);
        for (hash, line) in &running {
            if let Some((f, n)) = end_of(&b, hash, *line, cx).await {
                found += f;
                new += n;
                ended += 1;
            }
        }
        if ended > 0 {
            model.update(cx, |m, cx| {
                m.toast(found_text(ended, found, new), ToastTone::Ok, Some(8), None, cx);
            });
        }
    })
    .detach();
}

/// What the search that `line` of the journal began has found, and how many of them the torrent
/// did not know. None: the torrent went away, or nothing was heard for long.
async fn end_of(
    b: &Arc<dyn Backend>,
    hash: &str,
    line: u64,
    cx: &mut AsyncApp,
) -> Option<(u64, u64)> {
    for _ in 0..ASK_TIMES {
        let lines = b.torrent_log(hash, None, Some(line)).await.ok()?;
        let end = lines.iter().find_map(|l| match l.event {
            LogEvent::Session(JournalEvent::DhtSearchEnded { found, new }) => {
                Some((u64::from(found), u64::from(new)))
            }
            _ => None,
        });
        if end.is_some() {
            return end;
        }
        cx.background_executor().timer(ASK_EVERY).await;
    }
    None
}

/// What the DHT did for the torrents asked, in one toast; None when every one of them failed.
fn started_text(said: &[DhtSearchResult]) -> Option<(String, ToastTone)> {
    let started = |r: &&DhtSearchResult| matches!(r, DhtSearchResult::Started { .. });
    let n = said.iter().filter(started).count();
    let wait = said.iter().filter(|r| **r == DhtSearchResult::TooMany).count();
    if n > 0 {
        let mut text = match n {
            1 => L("Searching the DHT for peers…", "Ищем пиров в DHT…").to_owned(),
            n => l2(
                format!("Searching the DHT for the peers of {n} torrents…"),
                format!(
                    "Ищем в DHT пиров для {}…",
                    count(n as u64, ["", ""], ["раздачи", "раздач", "раздач"])
                ),
            ),
        };
        if wait > 0 {
            text += &l2(
                format!(" {wait} more must wait: try again in a minute."),
                format!(" Для остальных ({wait}) попробуйте через минуту."),
            );
        }
        return Some((text, ToastTone::Ok));
    }
    let text = match said.first()? {
        DhtSearchResult::Started { .. } => return None,
        DhtSearchResult::Running => L(
            "The DHT is being searched for these peers already.",
            "Этих пиров в DHT уже ищут.",
        )
        .to_owned(),
        DhtSearchResult::TooSoon { wait_secs } => l2(
            format!("The DHT was searched a moment ago. Try again in {wait_secs} s."),
            format!("В DHT только что искали. Попробуйте через {wait_secs} с."),
        ),
        DhtSearchResult::TooMany => L(
            "Many torrents are being searched for at once. Try again in a minute.",
            "В DHT ищут сразу много раздач. Попробуйте через минуту.",
        )
        .to_owned(),
        DhtSearchResult::NoNodes => L(
            "The DHT has found no nodes yet. Try again in a minute.",
            "DHT ещё не нашёл узлов. Попробуйте через минуту.",
        )
        .to_owned(),
        DhtSearchResult::NotSearching => L(
            "The torrent has not started its DHT search yet. Try again in a moment.",
            "Раздача ещё не начала искать в DHT. Попробуйте чуть позже.",
        )
        .to_owned(),
    };
    Some((text, ToastTone::Info))
}

/// What the searches of `torrents` torrents found.
fn found_text(torrents: usize, found: u64, new: u64) -> String {
    let peers = count(found, ["peer", "peers"], ["пир", "пира", "пиров"]);
    match (torrents, found) {
        (1, 0) => L(
            "DHT search finished: no peers this time",
            "Поиск в DHT закончен: на этот раз никого",
        )
        .to_owned(),
        (1, _) => l2(
            format!("DHT search finished: {peers}, {new} of them new"),
            format!("Поиск в DHT закончен: {peers}, из них новых {new}"),
        ),
        (n, _) => l2(
            format!("DHT search for {n} torrents finished: {peers}, {new} of them new"),
            format!(
                "Поиск в DHT для {} закончен: {peers}, из них новых {new}",
                count(n as u64, ["", ""], ["раздачи", "раздач", "раздач"])
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::StateName,
        i18n::{Lang, TEST_LOCK, set_lang},
        views::list::sort::tests::torrent,
    };

    #[test]
    fn only_a_public_download_is_searched_for() {
        let public = torrent("a", Kind::Intake, StateName::Downloading);
        let mut private = public.clone();
        private.private = true;
        assert!(can_search_dht(&public));
        assert!(!can_search_dht(&private));
        assert!(!can_search_dht(&torrent("b", Kind::Air, StateName::Seeding)));
    }

    #[test]
    fn the_toasts_say_what_the_dht_did() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let started = DhtSearchResult::Started { lookups: 2 };
        let text = |said: &[DhtSearchResult]| started_text(said).unwrap().0;
        assert_eq!(text(&[started]), "Searching the DHT for peers…");
        assert_eq!(
            text(&[started, DhtSearchResult::Running, started, DhtSearchResult::TooMany]),
            "Searching the DHT for the peers of 2 torrents… \
             1 more must wait: try again in a minute."
        );
        assert_eq!(
            text(&[DhtSearchResult::TooSoon { wait_secs: 12 }]),
            "The DHT was searched a moment ago. Try again in 12 s."
        );
        assert!(started_text(&[]).is_none());
        assert_eq!(found_text(1, 23, 6), "DHT search finished: 23 peers, 6 of them new");
        assert_eq!(found_text(1, 0, 0), "DHT search finished: no peers this time");
        set_lang(Lang::Ru);
        assert_eq!(text(&[started, started]), "Ищем в DHT пиров для 2 раздач…");
        assert_eq!(
            found_text(21, 5, 1),
            "Поиск в DHT для 21 раздачи закончен: 5 пиров, из них новых 1"
        );
        set_lang(Lang::En);
    }
}
