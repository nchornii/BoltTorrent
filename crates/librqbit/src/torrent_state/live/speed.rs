//! BoltTorrent: how fast a live torrent sends and receives, measured ten times a second while
//! something moves. One task of the session goes over all of them
//! (`Session::start_measuring_torrents`).

use std::{
    sync::{Arc, Weak, atomic::Ordering},
    time::{Duration, Instant},
};

use super::TorrentStateLive;

pub(crate) const STEP: Duration = Duration::from_millis(100);
/// More steps than the window of the speeds has: nothing moved in any of them, and both are 0.
const REST: u32 = 6;

pub(crate) struct Measured {
    torrent: Weak<TorrentStateLive>,
    /// Received and sent, at the last step.
    moved: [u64; 2],
    /// Steps since then in which nothing moved.
    still: u32,
}

impl Measured {
    pub(super) fn new(torrent: &Arc<TorrentStateLive>) -> Self {
        Self { torrent: Arc::downgrade(torrent), moved: [0; 2], still: 0 }
    }

    /// Takes the next step; false when the torrent is live no more.
    pub(crate) fn measure(&mut self, now: Instant) -> bool {
        let Some(t) = self.torrent.upgrade() else {
            return false;
        };
        let moved = [&t.stats.fetched_bytes, &t.stats.uploaded_bytes]
            .map(|bytes| bytes.load(Ordering::Relaxed));
        if moved != self.moved {
            if self.still >= REST {
                t.down_speed_estimator.rested(self.moved[0], now, STEP);
                t.up_speed_estimator.rested(self.moved[1], now, STEP);
            }
            (self.moved, self.still) = (moved, 0);
        } else if self.still >= REST {
            return true;
        } else {
            self.still += 1;
        }
        let remaining = {
            let g = t.lock_read("get_remaining_bytes");
            g.get_chunks().ok().map(|chunks| chunks.get_remaining_bytes())
        };
        if remaining.is_some() {
            t.down_speed_estimator.add_snapshot(moved[0], remaining, now);
            t.up_speed_estimator.add_snapshot(moved[1], None, now);
        }
        true
    }
}
