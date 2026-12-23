use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use anyhow::Context;
use librqbit_core::speed_estimator::SpeedEstimator;
use parking_lot::Mutex;
use snapshot::SessionStatsSnapshot;
use tracing::debug_span;

use crate::{
    Session,
    torrent_state::{live::speed::{self, Measured}, peers::stats::AggregatePeerStatsAtomic},
};

pub mod snapshot;

gen_stats!(SessionCountersAtomic SessionCountersSnapshot, [
    fetched_bytes u64,
    uploaded_bytes u64,
    incoming u64,
    blocked_incoming u64,
    blocked_outgoing u64,
    wasted_bytes u64,
    request_latency_ms u64,
    requests_answered u64
], []);

pub struct SessionStats {
    pub counters: SessionCountersAtomic,
    pub peers: Arc<AggregatePeerStatsAtomic>,
    pub down_speed_estimator: SpeedEstimator,
    pub up_speed_estimator: SpeedEstimator,
    pub startup_time: Instant,
    /// BoltTorrent: the live torrents, whose speed is measured (`start_measuring_torrents`).
    pub(crate) measured: Mutex<Vec<Measured>>,
}

impl SessionStats {
    pub fn new() -> Self {
        SessionStats {
            counters: Default::default(),
            peers: Default::default(),
            down_speed_estimator: SpeedEstimator::new(5),
            up_speed_estimator: SpeedEstimator::new(5),
            startup_time: Instant::now(),
            measured: Default::default(),
        }
    }
}

impl Default for SessionStats {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub(crate) fn start_speed_estimator_updater(self: &Arc<Self>) {
        self.spawn(
            debug_span!(parent: self.rs(), "speed_estimator"),
            "speed_estimator",
            {
                let s = Arc::downgrade(self);

                async move {
                    let mut i = tokio::time::interval(Duration::from_secs(1));
                    loop {
                        i.tick().await;
                        let s = s.upgrade().context("session is dead")?;
                        let now = Instant::now();
                        let fetched = s.stats.counters.fetched_bytes.load(Ordering::Relaxed);
                        let uploaded = s.stats.counters.uploaded_bytes.load(Ordering::Relaxed);
                        s.stats
                            .down_speed_estimator
                            .add_snapshot(fetched, None, now);
                        s.stats.up_speed_estimator.add_snapshot(uploaded, None, now);
                    }
                }
            },
        )
    }

    /// BoltTorrent: the speeds of all live torrents, in one task. A task of each, asleep for a
    /// tenth of a second at a time, woke the computer thirty thousand times a second for a list of
    /// three thousand torrents at rest.
    pub(crate) fn start_measuring_torrents(self: &Arc<Self>) {
        let stats = Arc::downgrade(&self.stats);
        self.spawn(debug_span!(parent: self.rs(), "torrent_speeds"), "torrent_speeds", async move {
            loop {
                {
                    let stats = stats.upgrade().context("session is dead")?;
                    let now = Instant::now();
                    stats.measured.lock().retain_mut(|torrent| torrent.measure(now));
                }
                tokio::time::sleep(speed::STEP).await;
            }
        })
    }

    pub fn stats_snapshot(&self) -> SessionStatsSnapshot {
        SessionStatsSnapshot::from((&*self.stats, self.connector.stats().snapshot()))
    }
}
