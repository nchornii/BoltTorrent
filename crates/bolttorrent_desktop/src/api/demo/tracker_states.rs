//! `--scenario trackers` (issue #36): the torrents of Normal with every state of the tracker
//! column in sight. One download none of whose trackers answers (the reporter's ISP closes plain
//! http), one whose trackers are being asked again after failing, one that has asked none yet,
//! and one without trackers at all.

use crate::api::types::{Kind, StateName, Torrent};

use super::State;

/// What hyper says when the connection is cut before the answer (issue #36's own words).
const CLOSED: &str = "error sending request for url (http://plab.example/ann?…): connection closed before message completed";

/// Downloads, which show without Air too.
fn running(t: &Torrent) -> bool {
    t.kind == Kind::Intake
        && matches!(t.state, StateName::Seeding | StateName::Downloading)
        && t.trackers.len() > 1
}

pub(super) fn set(st: &mut State) {
    let mut picked = st
        .torrents
        .iter_mut()
        .map(|t| &mut t.t)
        .filter(|t| running(t));
    if let Some(t) = picked.next() {
        for x in &mut t.trackers {
            x.error = Some(CLOSED.into());
            (x.seeders, x.leechers, x.warning) = (None, None, None);
            x.last_ok_secs = Some(2 * 3600);
        }
        t.trackers[0].host = "plab.example".into();
    }
    if let Some(t) = picked.next() {
        for (i, x) in t.trackers.iter_mut().enumerate() {
            x.error = Some("tracker timed out after 20 s".into());
            (x.seeders, x.leechers, x.warning) = (None, None, None);
            x.updating = i == 0;
        }
    }
    if let Some(t) = picked.next() {
        for x in &mut t.trackers {
            *x = crate::api::Tracker {
                host: std::mem::take(&mut x.host),
                ..Default::default()
            };
        }
    }
    drop(picked);
    // The waiting download has none (a magnet that never had one, DHT and peers only).
    let waiting = st.torrents.iter_mut().map(|t| &mut t.t).find(|t| {
        t.kind == Kind::Intake && t.state == StateName::Queued && !t.trackers.is_empty()
    });
    if let Some(t) = waiting {
        t.trackers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DemoBackend, DemoOptions, Scenario};
    use crate::present::{TrackerState as S, tracker_summary};

    /// Every state of the column is in the list, on downloads (they show without Air).
    #[test]
    fn the_scenario_has_every_state_of_the_column() {
        let d = DemoBackend::without_clock(DemoOptions {
            scenario: Scenario::Trackers,
            ..Default::default()
        });
        let snap = d.state.lock().snap();
        for state in [S::Working, S::Updating, S::NotWorking, S::NotContacted, S::Disabled] {
            assert!(
                snap.torrents.iter().any(|t| {
                    t.kind == super::Kind::Intake && tracker_summary(&t.trackers).state == state
                }),
                "{state:?}"
            );
        }
    }
}
