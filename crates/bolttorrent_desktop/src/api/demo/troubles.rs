//! `--scenario troubles`: the moment of round 14's pictures. Air's port was busy, so it listens on
//! another and nobody connects; one tracker of four torrents is gone and another of two keeps
//! silent; a torrent's files do not match (as in Normal); a download stands on a full disk.

use crate::api::types::{EngineEvent, EventKind, Link, StateName};

use super::State;

/// The tracker that is gone, and since when.
const DEAD: &str = "bt3.example.org";
const DEAD_SECS: u64 = 4 * 3600 + 18 * 60;
const SILENT: &str = "bt2.example.org";
const SILENT_SECS: u64 = 35 * 60;
/// librqbit, a write that found no room.
pub(super) const DISK_FULL: &str =
    "error writing to \"lesson-02.mkv\": There is not enough space on the disk. (os error 112)";

pub(super) fn set(st: &mut State) {
    if let Link::Up { listen_port, .. } = &mut st.link {
        *listen_port = Some(50122);
    }
    st.settings.air_port = Some(50122);
    st.settings.air_port_lost = Some(51413);
    let mut silent = 0;
    // The engine tells of a tracker once for each torrent that asked it.
    let mut failed: Vec<(u64, String, String, crate::api::Kind)> = Vec::new();
    for t in &mut st.torrents {
        let (hash, kind) = (t.t.info_hash.clone(), t.t.kind);
        let mut tell = |ago: u64, text: String| failed.push((ago, hash.clone(), text, kind));
        for x in &mut t.t.trackers {
            if x.host == "retracker.local" {
                x.host = DEAD.into();
                x.error = Some(format!(
                    "error looking up hostname {DEAD}: No such host is known. (os error 11001)"
                ));
                x.last_ok_secs = Some(DEAD_SECS);
                tell(DEAD_SECS - 60, format!("{DEAD} · {}", x.error.clone().unwrap_or_default()));
            } else if x.host == SILENT && silent < 2 {
                silent += 1;
                x.error = Some("tracker timed out after 20 s".into());
                x.last_ok_secs = Some(SILENT_SECS);
                tell(SILENT_SECS - 60, format!("{SILENT} · {}", x.error.clone().unwrap_or_default()));
                x.warning = None;
                x.seeders = None;
                x.leechers = None;
            }
        }
        if t.t.name.starts_with("Kdenlive") {
            t.t.state = StateName::Error;
            t.t.error = Some(DISK_FULL.into());
            t.t.down_bps = 0;
            t.t.peers_connected = 0;
            t.t.peers.clear();
            st.events_rev += 1;
            st.log.push(EngineEvent {
                id: st.events_rev,
                at_unix: st.now - 660,
                kind: EventKind::TorrentError,
                info_hash: Some(t.t.info_hash.clone()),
                name: Some(t.t.name.clone()),
                text: DISK_FULL.into(),
                scope: Some(t.t.kind),
                hidden: false,
            });
        }
    }
    for (i, (ago, hash, text, kind)) in failed.into_iter().enumerate() {
        let name = st.torrents.iter().find(|t| t.t.info_hash == hash).map(|t| t.t.name.clone());
        st.events_rev += 1;
        st.log.push(EngineEvent {
            id: st.events_rev,
            at_unix: st.now - ago + i as u64,
            kind: EventKind::TrackerError,
            info_hash: Some(hash),
            name,
            text,
            scope: Some(kind),
            hidden: false,
        });
    }
}
