use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use parking_lot::Mutex;

#[derive(Clone, Copy)]
struct ProgressSnapshot {
    progress_bytes: u64,
    instant: Instant,
}

/// Estimates download/upload speed in a sliding time window.
pub struct SpeedEstimator {
    latest_per_second_snapshots: Mutex<VecDeque<ProgressSnapshot>>,
    bytes_per_second: AtomicU64,
    time_remaining_millis: AtomicU64,
}

impl Default for SpeedEstimator {
    fn default() -> Self {
        Self::new(5)
    }
}

impl SpeedEstimator {
    pub fn new(window_seconds: usize) -> Self {
        assert!(window_seconds > 1);
        Self {
            latest_per_second_snapshots: Mutex::new(VecDeque::with_capacity(window_seconds)),
            bytes_per_second: Default::default(),
            time_remaining_millis: Default::default(),
        }
    }

    /// BoltTorrent (issue #46): what is measured starts anew, maybe from a smaller number.
    pub fn reset(&self) {
        self.latest_per_second_snapshots.lock().clear();
        self.bytes_per_second.store(0, Ordering::Relaxed);
        self.time_remaining_millis.store(0, Ordering::Relaxed);
    }

    /// BoltTorrent: something moves at `now` after a rest longer than the window, whose steps were
    /// not told (`add_snapshot`): as if each had been, with nothing moved in it.
    pub fn rested(&self, progress_bytes: u64, now: Instant, step: Duration) {
        let mut g = self.latest_per_second_snapshots.lock();
        let steps = u32::try_from(g.capacity()).unwrap_or(u32::MAX);
        g.clear();
        let told = |i| Some(ProgressSnapshot { progress_bytes, instant: now.checked_sub(step * i)? });
        g.extend((1..=steps).rev().filter_map(told));
    }

    pub fn time_remaining(&self) -> Option<Duration> {
        let tr = self.time_remaining_millis.load(Ordering::Relaxed);
        if tr == 0 {
            return None;
        }
        Some(Duration::from_millis(tr))
    }

    pub fn bps(&self) -> u64 {
        self.bytes_per_second.load(Ordering::Relaxed)
    }

    pub fn mbps(&self) -> f64 {
        self.bps() as f64 / 1024f64 / 1024f64
    }

    pub fn add_snapshot(
        &self,
        progress_bytes: u64,
        remaining_bytes: Option<u64>,
        instant: Instant,
    ) {
        let first = {
            let mut g = self.latest_per_second_snapshots.lock();

            let current = ProgressSnapshot {
                progress_bytes,
                instant,
            };

            if g.is_empty() {
                g.push_back(current);
                return;
            } else if g.len() < g.capacity() {
                g.push_back(current);
                g.front().copied().unwrap()
            } else {
                let first = g.pop_front().unwrap();
                g.push_back(current);
                first
            }
        };

        let downloaded_bytes_diff = progress_bytes - first.progress_bytes;
        let elapsed = instant - first.instant;
        let bps = downloaded_bytes_diff as f64 / elapsed.as_secs_f64();

        let time_remaining_millis_rounded: u64 = if downloaded_bytes_diff > 0 {
            let time_remaining_secs = remaining_bytes.unwrap_or_default() as f64 / bps;
            (time_remaining_secs * 1000f64) as u64
        } else {
            0
        };
        self.time_remaining_millis
            .store(time_remaining_millis_rounded, Ordering::Relaxed);
        self.bytes_per_second.store(bps as u64, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first speed after a rest is the one an estimator told of every step has.
    #[test]
    fn a_rest_needs_no_steps() {
        const STEP: Duration = Duration::from_millis(100);
        let (told, rested) = (SpeedEstimator::default(), SpeedEstimator::default());
        let start = Instant::now();
        let at = |i: u32| start + STEP * i;
        for i in 0..40 {
            told.add_snapshot(700, Some(9_000), at(i));
        }
        rested.rested(700, at(40), STEP);
        for (i, bytes) in [(40, 1_000), (41, 1_900), (42, 1_900), (43, 5_000)] {
            told.add_snapshot(bytes, Some(9_000), at(i));
            rested.add_snapshot(bytes, Some(9_000), at(i));
            assert!(told.bps() > 0);
            assert_eq!(told.bps(), rested.bps(), "at {i}");
            assert_eq!(told.time_remaining(), rested.time_remaining(), "at {i}");
        }
    }
}
