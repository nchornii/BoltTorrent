//! What goes wrong with a network rather than with one torrent, as the snapshot tells it, and
//! the buttons that mend it. «Что починить» (round 14, idea 1) and «Здоровье Эфира» (idea 2)
//! read the same facts here, so the two never disagree.

use std::collections::HashSet;

use gpui_kit::{AsyncApp, Context, WeakEntity};

use crate::{
    api::{Kind, Link, IntakeLink, Snapshot, Torrent},
    i18n::{L, Lang, count, lang},
    model::{AppModel, ToastTone},
};

/// A tracker address that does not answer, once for all the torrents that have it.
#[derive(Clone, Debug, PartialEq)]
pub struct BadTracker {
    pub host: String,
    /// The engine's words (`present::human_error` reads them aloud).
    pub error: String,
    /// The torrents that have it, in the list's order.
    pub hashes: Vec<String>,
    /// Since when nobody of them got an answer, seconds; None: never in this run.
    pub last_ok_secs: Option<u64>,
    /// Another tracker of every one of these torrents answers: an annoyance, not a stop.
    pub others_answer: bool,
}

/// A torrent its trackers are asked about: one that stands is silent on purpose.
fn asks(t: &Torrent) -> bool {
    use crate::api::StateName::*;
    matches!(t.state, Seeding | Downloading | Checking)
}

/// `retracker.local` answers only inside some providers' networks: its silence is normal.
pub fn counts(host: &str) -> bool {
    !host.eq_ignore_ascii_case("retracker.local")
}

fn answers(x: &crate::api::Tracker) -> bool {
    x.contacted && x.error.is_none()
}

/// The trackers of a network that fail, the ones most torrents have first.
pub fn bad_trackers(s: &Snapshot, kind: Kind) -> Vec<BadTracker> {
    let mut out: Vec<BadTracker> = Vec::new();
    for t in s.torrents.iter().filter(|t| t.kind == kind && asks(t)) {
        let mut seen = HashSet::new();
        for x in &t.trackers {
            let Some(error) = x.error.as_ref().filter(|_| counts(&x.host)) else {
                continue;
            };
            if !seen.insert(x.host.as_str()) {
                continue;
            }
            let others = t.trackers.iter().any(|y| y.host != x.host && answers(y));
            match out.iter_mut().find(|b| b.host == x.host) {
                Some(b) => {
                    b.hashes.push(t.info_hash.clone());
                    b.others_answer &= others;
                    b.last_ok_secs = match (b.last_ok_secs, x.last_ok_secs) {
                        (Some(a), Some(c)) => Some(a.min(c)),
                        (a, c) => a.or(c),
                    };
                }
                None => out.push(BadTracker {
                    host: x.host.clone(),
                    error: error.clone(),
                    hashes: vec![t.info_hash.clone()],
                    last_ok_secs: x.last_ok_secs,
                    others_answer: others,
                }),
            }
        }
    }
    // One address may answer for one torrent and refuse another: that is the torrent's
    // trouble, and it stays listed. Ties keep the list's order.
    out.sort_by_key(|b| std::cmp::Reverse(b.hashes.len()));
    out
}

/// How many of a network's tracker addresses answer, of how many asked so far.
pub fn trackers_answering(s: &Snapshot, kind: Kind) -> (usize, usize) {
    let mut ok = HashSet::new();
    let mut all = HashSet::new();
    for x in s
        .torrents
        .iter()
        .filter(|t| t.kind == kind && asks(t))
        .flat_map(|t| &t.trackers)
        .filter(|x| x.contacted && counts(&x.host))
    {
        all.insert(x.host.as_str());
        if x.error.is_none() {
            ok.insert(x.host.as_str());
        }
    }
    (ok.len(), all.len())
}

/// The port a network was told to listen on was busy, so it took another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortMove {
    pub wanted: u16,
    pub now: u16,
}

pub fn port_moved(s: &Snapshot, kind: Kind) -> Option<PortMove> {
    let (wanted, now) = match kind {
        Kind::Air => (
            s.settings.air_port_lost,
            match s.link {
                Link::Up { listen_port, .. } => listen_port,
                _ => None,
            },
        ),
        Kind::Intake => (
            s.settings.intake_port_lost,
            match s.intake_link {
                IntakeLink::Up { listen_port } => listen_port,
                _ => None,
            },
        ),
    };
    let (wanted, now) = (wanted?, now?);
    (wanted != now).then_some(PortMove { wanted, now })
}

/// «Вернуть порт 51413»: the network's session starts again on the port it had. If the port is
/// still busy it falls back once more, and the engine's journal says so.
pub fn restore_port(m: &mut AppModel, kind: Kind, cx: &mut Context<AppModel>) {
    let Some(s) = m.snap.as_deref().map(|s| s.settings.clone()) else {
        return;
    };
    let (air, intake, back) = match kind {
        Kind::Air => (s.air_port_lost, s.intake_port, s.air_port_lost),
        Kind::Intake => (s.air_port, s.intake_port_lost, s.intake_port_lost),
    };
    // `None` would ask for a random port: both are named.
    let (Some(air), Some(intake), Some(back)) = (air, intake, back) else {
        return;
    };
    let what = match lang() {
        Lang::En => format!("Couldn't go back to port {back}"),
        Lang::Ru => format!("Не удалось вернуть порт {back}"),
    };
    let call = m.backend().set_ports(Some(air), Some(intake));
    m.act(what, call, cx).detach();
}

/// «Обновить»: the torrents ask their trackers again now.
pub fn ask_again(m: &mut AppModel, hashes: Vec<String>, cx: &mut Context<AppModel>) {
    crate::views::list::actions::bulk_in(
        m,
        L("Couldn't announce", "Не удалось обратиться к трекерам"),
        hashes,
        |b, h| b.reannounce(h),
        Some(L("Asking the trackers now", "Спрашиваем трекеры сейчас").to_owned()),
        cx,
    );
}

/// «Убрать у всех 4»: takes the tracker at `host` off every torrent of `hashes`.
pub fn remove_tracker(
    m: &mut AppModel,
    host: String,
    hashes: Vec<String>,
    cx: &mut Context<AppModel>,
) {
    let b = m.backend();
    cx.spawn(async move |this: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        let (total, mut errors) = (hashes.len(), Vec::new());
        for h in &hashes {
            let one = async {
                let rows = b.trackers(h).await?;
                let mut ids: Vec<u64> = rows
                    .iter()
                    .filter(|r| bolttorrent_core::host_of(&r.url) == host)
                    .map(|r| r.id)
                    .collect();
                // A file may list one address twice.
                ids.sort_unstable();
                ids.dedup();
                for id in ids {
                    b.remove_tracker(h, id).await?;
                }
                anyhow::Ok(())
            };
            if let Err(e) = one.await {
                errors.push(e);
            }
        }
        let _ = this.update(cx, |m, cx| {
            let done = total - errors.len();
            if done > 0 {
                let n = count(
                    done as u64,
                    ["torrent", "torrents"],
                    ["раздачи", "раздач", "раздач"],
                );
                let text = match lang() {
                    Lang::En => format!("{host} removed from {n}"),
                    Lang::Ru => format!("{host} убран у {n}"),
                };
                m.toast(text, ToastTone::Ok, None, None, cx);
            }
            if !errors.is_empty() {
                let what = L("Couldn't remove the tracker", "Не удалось убрать трекер");
                crate::views::list::actions::report(m, what, total, &errors, None, cx);
            }
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{
            Backend as _, StateName, Tracker,
            demo::{DemoBackend, DemoOptions},
        },
        views::list::sort::tests::torrent,
    };

    fn tracker(host: &str, error: Option<&str>, ok: Option<u64>) -> Tracker {
        Tracker {
            host: host.into(),
            seeders: None,
            leechers: None,
            last_ok_secs: ok,
            next_announce_secs: None,
            error: error.map(str::to_owned),
            contacted: true,
            updating: false,
            warning: None,
        }
    }

    fn snap(torrents: Vec<Torrent>) -> Snapshot {
        let demo = DemoBackend::without_clock(DemoOptions::default());
        let mut s = futures::FutureExt::now_or_never(demo.snapshot())
            .expect("the demo answers at once")
            .unwrap();
        s.torrents = torrents;
        s
    }

    #[test]
    fn a_dead_address_is_one_line_for_all_its_torrents() {
        let mut a = torrent("a", Kind::Air, StateName::Seeding);
        a.trackers = vec![
            tracker("dead.example", Some("timed out"), Some(900)),
            tracker("ok.example", None, Some(10)),
            tracker("retracker.local", Some("no such host"), None),
        ];
        let mut b = torrent("b", Kind::Air, StateName::Seeding);
        b.trackers = vec![tracker("dead.example", Some("timed out"), Some(300))];
        let mut stood = torrent("c", Kind::Air, StateName::Paused);
        stood.trackers = vec![tracker("other.example", Some("timed out"), None)];
        let mut other_net = torrent("d", Kind::Intake, StateName::Downloading);
        other_net.trackers = vec![tracker("dead.example", Some("timed out"), None)];
        let s = snap(vec![a, b, stood, other_net]);
        let bad = bad_trackers(&s, Kind::Air);
        assert_eq!(bad.len(), 1, "{bad:?}");
        assert_eq!(bad[0].hashes, ["a", "b"]);
        assert_eq!(bad[0].last_ok_secs, Some(300), "the freshest answer");
        assert!(!bad[0].others_answer, "«b» has no other tracker");
        assert_eq!(trackers_answering(&s, Kind::Air), (1, 2));
    }

    #[test]
    fn a_moved_port_is_the_one_told_against_the_one_taken() {
        let mut s = snap(Vec::new());
        assert_eq!(port_moved(&s, Kind::Air), None, "where it was told to be");
        s.link = Link::Up {
            adapter: "VPN".into(),
            address: "10.8.0.6".into(),
            listen_port: Some(50122),
        };
        s.settings.air_port = Some(50122);
        s.settings.air_port_lost = Some(51413);
        assert_eq!(
            port_moved(&s, Kind::Air),
            Some(PortMove { wanted: 51413, now: 50122 })
        );
        s.link = Link::Waiting { reason: String::new(), adapter: "VPN".into() };
        assert_eq!(port_moved(&s, Kind::Air), None, "no session, no port");
    }
}
