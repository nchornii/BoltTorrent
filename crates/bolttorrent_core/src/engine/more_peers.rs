//! Issue #53: the engine's part of the search for more peers (`crate::more_peers` decides): what
//! runs and how fast, and the search itself. Intake only: Air uploads, and is left alone.

use super::*;
use crate::{
    more_peers::{AVERAGED_SECS, Channel, Download, Searches, slow},
    slow::DiskWait,
};

/// Between two looks: speeds are averages over longer than this.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// Between two looks into the chart's week for the best speed.
const BEST_EVERY: Duration = Duration::from_secs(600);

/// Between two ticks. Locked after `telemetry`, or alone.
#[derive(Default)]
pub(super) struct MorePeers {
    looked: Option<Instant>,
    searches: Searches,
    disk: DiskWait,
    /// The fastest ten seconds of the last week, bytes a second, and when that was looked up.
    best: Option<(Instant, u64)>,
}

impl Shared {
    /// The downloads that are slow for want of peers look for more, a few at a time. In `tick`.
    pub(super) fn look_for_more_peers(&self, session: Option<&Arc<Session>>) {
        let now = Instant::now();
        // While the list is being opened, who runs says nothing.
        let Some(session) = session.filter(|_| self.unloaded().is_empty()) else {
            *self.more_peers.lock() = MorePeers::default();
            return;
        };
        let chosen = {
            let store = self.store.lock();
            if !store.settings.rules.search_when_slow {
                return;
            }
            let telemetry = self.telemetry.lock();
            let mut state = self.more_peers.lock();
            if state.looked.is_some_and(|at| now.saturating_duration_since(at) < LOOK_EVERY) {
                return;
            }
            state.looked = Some(now);
            let io = session.io_stats();
            let disk_wait_ms = state.disk.look(io.written_jobs, io.write_us_total);
            let Some((total, came)) = telemetry.down_of_late(AVERAGED_SECS) else { return };

            let mut active = 0;
            let mut runs = Vec::new();
            for seed in &store.seeds {
                let observed = telemetry.observed.get(&seed.info_hash);
                let running = observed.map_or(0, |o| o.running_secs(now));
                if seed.kind != Kind::Intake
                    || seed.finished_unix.is_some()
                    || running == 0
                    || observed.is_some_and(|o| o.errored || o.finished == Some(true))
                {
                    continue;
                }
                active += 1;
                let Some(handle) = torrent_handle(Some(session), &seed.info_hash) else {
                    continue;
                };
                let stats = handle.stats();
                // Issue #32: some of its files are still to be checked.
                if stats.rest.is_some() {
                    continue;
                }
                let down = came.get(seed.info_hash.as_str()).copied().unwrap_or(0);
                runs.push(Download {
                    hash: &seed.info_hash,
                    bps: down / AVERAGED_SECS,
                    limit_kib: crate::category::speed_limits(seed, &store.settings).1,
                    running_secs: running,
                    left: stats.total_bytes.saturating_sub(stats.progress_bytes),
                });
            }
            // Files from links (issue #46) share the channel too: who is no torrent of the list.
            let listed = |id: &str| store.seeds.iter().any(|s| s.info_hash == id);
            let files = came.iter().filter(|(id, bytes)| **bytes > 0 && !listed(id)).count();
            if state.best.is_none_or(|(at, _)| now.saturating_duration_since(at) >= BEST_EVERY) {
                let week = telemetry.history(crate::trend::ChartSpan::Week).peak_down;
                state.best = Some((now, week.into_iter().max().unwrap_or(0)));
            }
            let channel = Channel {
                limit_kib: crate::speed_rules::download_kib(&store.settings),
                best_bps: state.best.map_or(0, |(_, bps)| bps),
                total_bps: total / AVERAGED_SECS,
                active: active + files as u64,
                disk_wait_ms,
            };
            state.searches.keep(&runs.iter().map(|d| d.hash).collect());
            let slow: Vec<_> = runs.iter().filter_map(|d| slow(&channel, d)).collect();
            let known = |hash: &str| torrent_handle(Some(session), hash)?.peers_heard_of();
            let chosen = state.searches.choose(&slow, now, known);
            chosen.iter().map(|s| (s.hash.to_owned(), s.bps, s.share)).collect::<Vec<_>>()
        };
        for (hash, bps, share) in chosen {
            let Some(handle) = torrent_handle(Some(session), &hash) else { continue };
            self.journal_torrent(&hash, librqbit::JournalEvent::LooksForPeers { bps, share });
            session.look_for_more_peers(&handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{journal_api::tests::{add, listed, session}, offline};

    const NOBODY: [usize; 0] = [];

    /// Downloads that receive nothing look for more peers, each once a minute, and say so in
    /// their logs; not those of Air, not one just started, and none when it is turned off.
    #[tokio::test]
    async fn slow_downloads_search_and_say_so() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let sh = engine.shared.clone();
        let session = session(root, sh.journal.clone(), true).await;
        let mut hashes = Vec::new();
        for (name, private) in [("public", false), ("private!", true), ("of air", false), ("new", false)] {
            let (seed, bytes) = listed(&engine, root, name, private);
            // Not the four bytes of the torrent: it has everything to download.
            add(&session, &seed, bytes, false).await;
            let handle = torrent_handle(Some(&session), &seed.info_hash).unwrap();
            tokio::time::timeout(Duration::from_secs(10), handle.wait_until_initialized())
                .await
                .unwrap()
                .unwrap();
            hashes.push(seed.info_hash);
        }
        sh.store.lock().find_mut(&hashes[2]).unwrap().kind = Kind::Air;
        let long_ago = Instant::now() - Duration::from_secs(3600);
        {
            let mut telemetry = sh.telemetry.lock();
            for hash in &hashes {
                let since = if *hash == hashes[3] { Instant::now() } else { long_ago };
                telemetry.observed.entry(hash.clone()).or_default().note_running(true, since);
            }
        }
        let searched = || -> Vec<usize> {
            sh.more_peers.lock().looked = None;
            let before = sh.journal.query(&Default::default()).last().map(|e| e.id);
            sh.look_for_more_peers(Some(&session));
            let said = |hash: &String| {
                let query = librqbit::JournalQuery {
                    after: before,
                    torrent: Some(hash.parse().unwrap()),
                    ..Default::default()
                };
                let event = |e: &librqbit::JournalEntry| {
                    matches!(e.event, librqbit::JournalEvent::LooksForPeers { bps: 0, share }
                        if share == crate::slow::SLOW_BPS)
                };
                sh.journal.query(&query).iter().any(event)
            };
            (0..hashes.len()).filter(|i| said(&hashes[*i])).collect()
        };
        assert_eq!(searched(), NOBODY, "half a minute has not passed");
        let second = |n: u64| {
            sh.telemetry.lock().tick(1_800_000_000 + n);
        };
        (0..=AVERAGED_SECS).for_each(second);

        let rule = |on| sh.store.lock().settings.rules.search_when_slow = on;
        rule(false);
        assert_eq!(searched(), NOBODY, "turned off");
        rule(true);
        assert_eq!(searched(), [0, 1]);
        assert_eq!(searched(), NOBODY, "a minute has not passed");
        // The session went away and came back: the count begins anew.
        sh.look_for_more_peers(None);
        assert_eq!(searched(), [0, 1]);
        session.stop().await;
    }
}
