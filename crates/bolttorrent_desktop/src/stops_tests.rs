use std::{collections::HashMap, rc::Rc};

use super::*;
use crate::{
    api::{CheckPhase, CheckRow, Hits, Kind, Origins},
    i18n::{TEST_LOCK, set_lang},
    theme::Palette,
    views::{classic, details, list::sort},
};
use sort::tests::torrent;

const LANGS: [Lang; 2] = [Lang::En, Lang::Ru];

/// The languages above are all there are: one more does not compile until it is among them.
fn known(l: Lang) {
    match l {
        Lang::En | Lang::Ru => {}
    }
}

fn finished(state: StateName, reason: PauseReason) -> Torrent {
    let mut t = torrent("a", Kind::Intake, state);
    (t.finished, t.pause_reason) = (true, Some(reason));
    t
}

/// Every state a row can be in and every cause that stops one, by name. A new state or pause
/// reason does not compile until it has a place here, and so words of its own.
fn every() -> Vec<(&'static str, Torrent)> {
    let of = |state| torrent("a", Kind::Intake, state);
    let states = [
        StateName::WaitingAdapter,
        StateName::WaitingNetwork,
        StateName::Loading,
        StateName::Checking,
        StateName::Moving,
        StateName::Seeding,
        StateName::Downloading,
        StateName::Queued,
        StateName::Paused,
        StateName::Done,
        StateName::Error,
    ];
    let reasons = [
        PauseReason::Manual,
        PauseReason::Queue,
        PauseReason::Ratio,
        PauseReason::DiskGuard,
        PauseReason::Session,
    ];
    let mut out = Vec::new();
    for state in states {
        match state {
            StateName::WaitingAdapter => out.push(("no adapter", of(state))),
            StateName::WaitingNetwork => out.push(("no network", of(state))),
            StateName::Loading => out.push(("not loaded", of(state))),
            StateName::Checking => {
                out.push(("waits for its check", of(state)));
                let mut t = of(state);
                t.check_fraction = Some(0.4);
                out.push(("checked", t));
            }
            StateName::Moving => out.push(("moved", of(state))),
            StateName::Seeding => out.push(("seeds", of(state))),
            StateName::Downloading => out.push(("downloads", of(state))),
            StateName::Error => {
                let mut t = of(state);
                t.error = Some("No such torrent".to_owned());
                out.push(("in error", t));
            }
            // By their reasons.
            StateName::Queued | StateName::Paused | StateName::Done => {}
        }
    }
    for reason in reasons {
        match reason {
            PauseReason::Manual => {
                out.push(("by hand", finished(StateName::Paused, reason)));
                let mut t = finished(StateName::Paused, reason);
                t.paused_with_all = true;
                out.push(("with all", t));
                let mut t = finished(StateName::Paused, reason);
                t.found_part = Some(Default::default());
                out.push(("found in part", t));
                let mut t = finished(StateName::Paused, reason);
                t.check = Some(CheckRow { phase: CheckPhase::Waiting, file: None });
                out.push(("check paused", t));
            }
            PauseReason::Queue => out.push(("queued", finished(StateName::Queued, reason))),
            PauseReason::Ratio => out.push(("at its limit", finished(StateName::Done, reason))),
            PauseReason::DiskGuard => out.push(("low disk", finished(StateName::Paused, reason))),
            PauseReason::Session => out.push(("session", finished(StateName::Paused, reason))),
        }
    }
    out
}

/// Issue #39: no two states or causes read alike, in any language, in any place that names them,
/// and none takes the word the filters have for what is downloaded.
#[test]
fn every_state_and_every_cause_has_words_of_its_own() {
    let _g = TEST_LOCK.lock();
    let p = Palette::new(true, Kind::Intake, false, crate::prefs::Look::Classic);
    let words = |t: &Torrent| {
        [
            ("Classic: table, card, details", classic::look_of(t, &p).word.to_owned()),
            ("Tablo: rows, tiles, table, palette", crate::present::state_word(t).to_owned()),
            ("Tablo: details", details::status_words(t, &p).0),
        ]
    };
    for l in LANGS {
        known(l);
        set_lang(l);
        let filters = [
            classic::Status::Completed.label().to_lowercase(),
            sort::filter_label(Kind::Intake, crate::model::Filter::Done).to_lowercase(),
        ];
        assert_eq!(filters[0], filters[1], "one word for what is downloaded, {l:?}");
        let mut seen: HashMap<(&str, String), &str> = HashMap::new();
        for (what, t) in every() {
            for (place, said) in words(&t) {
                let said = said.to_lowercase();
                assert!(!said.is_empty(), "{place}, {l:?}: {what} has no word");
                assert!(
                    !["complete", "заверш", "готов"].iter().any(|w| said.contains(w)),
                    "{place}, {l:?}: {what} reads as downloaded: {said}"
                );
                if let Some(other) = seen.insert((place, said.clone()), what) {
                    panic!("{place}, {l:?}: {what} and {other} both read «{said}»");
                }
            }
        }
        for stop in Stop::EVERY {
            assert_eq!(stop.word().to_lowercase(), stop.low(), "one word in both looks");
        }
    }
    set_lang(Lang::En);
}

/// A heading of either look holds one kind of thing: "Limit reached" is not among the paused, nor
/// under the filters' word.
#[test]
fn the_headings_name_the_limit_too() {
    let _g = TEST_LOCK.lock();
    for l in LANGS {
        set_lang(l);
        let head = |t: &Torrent| classic::groups::group_of(crate::layout::GroupBy::Status, t, 0).1;
        let limit = head(&finished(StateName::Done, PauseReason::Ratio));
        assert_eq!(limit, Stop::Limit.word());
        assert_ne!(limit, head(&finished(StateName::Paused, PauseReason::Manual)));
        assert_ne!(limit, classic::Status::Completed.label());
    }
    set_lang(Lang::En);
}

fn at_limits() -> Torrent {
    let mut t = finished(StateName::Done, PauseReason::Ratio);
    (t.selected_bytes, t.uploaded_bytes) = (1000, 3004);
    t.ratio_limit = Some(3.0);
    t.limits_hit = Hits { ratio: true, ..Hits::default() };
    t
}

#[test]
fn a_limit_is_told_with_its_numbers_and_its_category() {
    let _g = TEST_LOCK.lock();
    set_lang(Lang::En);
    let mut t = at_limits();
    assert_eq!(limit_facts(&t).as_deref(), Some("ratio 3.00 of 3.00"));
    assert_eq!(hint(&t).as_deref(), Some("Seeding stopped at its limit: ratio 3.00 of 3.00."));
    assert_eq!(crate::present::line(&t, None), "limit reached · ratio 3.00 of 3.00");
    let day = 86_400;
    (t.seed_time_limit_mins, t.seeding_secs) = (Some(7 * 24 * 60), 7 * day + 30);
    (t.inactive_limit_mins, t.idle_secs) = (Some(120), 7200);
    t.limits_hit = Hits { ratio: false, seed_time: true, inactive: true };
    t.category = Some("Series".to_owned());
    t.share_from = Origins { seed_time: Origin::Category, ..Origins::default() };
    assert_eq!(
        limit_facts(&t).unwrap().replace('\u{a0}', " "),
        "seeded 7 d of 7 d (category “Series”), nothing sent for 2 h of 2 h"
    );
    set_lang(Lang::Ru);
    assert_eq!(
        limit_facts(&t).unwrap().replace('\u{a0}', " "),
        "раздача шла 7 дн из 7 дн (категория «Series»), без отдачи 2 ч из 2 ч"
    );
    t.limits_hit = Hits { ratio: true, ..Hits::default() };
    assert_eq!(limit_facts(&t).as_deref(), Some("рейтинг 3,00 из 3,00"));
    set_lang(Lang::En);
    // Raised since: the row still says that a limit stopped it, the hint that it changed.
    t.limits_hit = Hits::default();
    assert_eq!((limit_facts(&t), asks(&t)), (None, false));
    assert!(hint(&t).unwrap().contains("changed since"));
    assert_eq!(crate::present::line(&t, None), "limit reached · shared 3.0×");
    // Air that its own limit stopped says so too, not only what it sent.
    t.kind = Kind::Air;
    t.limits_hit = Hits { ratio: true, ..Hits::default() };
    let line = crate::present::line(&t, None);
    assert!(line.starts_with("limit reached · ratio 3.00 of 3.00 · "), "{line}");
}

/// What stopped it but its person comes first in the row; one paused by hand keeps its line.
#[test]
fn a_row_begins_with_the_cause() {
    let _g = TEST_LOCK.lock();
    for l in LANGS {
        set_lang(l);
        for (what, t) in every() {
            let line = crate::present::line(&t, None);
            match Stop::of(&t) {
                Some(Stop::ByHand) if !crate::present::check_paused(&t) => {
                    assert!(!line.starts_with(Stop::ByHand.low()), "{what}: {line}")
                }
                Some(stop) if !crate::present::check_paused(&t) => {
                    assert!(line.starts_with(stop.low()), "{what}: {line}");
                    assert!(hint(&t).is_some(), "{what} has a hint");
                }
                _ => {}
            }
        }
    }
    set_lang(Lang::En);
}

#[test]
fn only_one_past_its_limit_is_asked_about() {
    let mut t = at_limits();
    assert!(asks(&t));
    // Paused by hand while past it: it would stop just the same.
    (t.state, t.pause_reason) = (StateName::Paused, Some(PauseReason::Manual));
    assert!(asks(&t));
    // Its action is super seeding: it would seed on.
    t.share_action = ShareAction::SuperSeed;
    assert!(!asks(&t));
    t.share_action = ShareAction::Stop;
    t.state = StateName::Seeding;
    assert!(!asks(&t), "it runs");
}

#[test]
fn the_question_says_what_would_happen() {
    let _g = TEST_LOCK.lock();
    let nothing: ToastRun = Rc::new(|_, _| {});
    let say = |list: &[&Torrent], started| {
        let c = question(list, started, nothing.clone(), nothing.clone());
        (c.title, c.text, c.ok, c.other.unwrap().0)
    };
    set_lang(Lang::En);
    let mut t = at_limits();
    let (title, text, ok, other) = say(&[&t], 0);
    assert_eq!(title, "Seed without a limit?");
    assert_eq!(
        text,
        "“a” has reached its limit: ratio 3.00 of 3.00. Resumed with that limit, it stops again at once. Without a limit it seeds until you stop it."
    );
    assert_eq!((ok.as_str(), other.as_str()), ("Seed", "Change the limit…"));
    // With an action that removes, a plain start would take it off the list: said.
    t.share_action = ShareAction::RemoveWithFiles;
    assert!(say(&[&t], 0).1.contains("leaves the list at once, together with its files"));
    t.share_action = ShareAction::Remove;
    assert!(say(&[&t], 0).1.contains("its files stay"));
    let plain = at_limits();
    let (title, text, ..) = say(&[&plain, &plain, &plain], 7);
    assert!(text.starts_with("Torrents past their limits: 3. "), "{text}");
    assert!(text.ends_with(" The other 7 have been resumed."), "{text}");
    assert_eq!(title, "Seed without limits?");
    assert!(say(&[&plain, &t], 0).1.contains("leave the list"));
    set_lang(Lang::Ru);
    let (title, text, ..) = say(&[&plain], 0);
    assert_eq!(title, "Раздавать без лимита?");
    assert_eq!(
        text,
        "«a»: лимит достигнут, рейтинг 3,00 из 3,00. С этим лимитом раздача сразу снова остановится. Без лимита она идёт, пока вы её не остановите."
    );
    set_lang(Lang::En);
}
