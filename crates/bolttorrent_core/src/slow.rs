//! What makes a download slow, in numbers: what "Why is it slow?" in the details and the search
//! for more peers (issue #53, `more_peers`) both go by, so the one never looks for peers where the
//! other names another reason.

use std::collections::VecDeque;

/// Slower than this with a while to go, and a cause is looked for that a fast download hides.
pub const SLOW_BPS: u64 = 256 * 1024;
/// A download younger than this in its session: trackers and peers are still answering, after a
/// restart too, and the DHT is asked every minute as it is.
pub const YOUNG_SECS: u64 = 5 * 60;
/// It takes this long on average until a block is written, and the disk is what holds the download.
pub const DISK_WAIT_MS: u32 = 250;
/// Fewer writes than this say nothing.
const ENOUGH_JOBS: u64 = 20;
/// So many looks back they are counted. A slow download writes a few blocks a second, and the details
/// look every other second.
const LOOKS: usize = 10;

/// `bps` is as good as `limit`: nine tenths of it or more.
pub fn reaches(bps: u64, limit: u64) -> bool {
    bps > 0 && bps.saturating_mul(10) >= limit.saturating_mul(9)
}

/// The same with a limit in KiB/s, as the settings have them.
pub fn at_limit(bps: u64, kib: u32) -> bool {
    reaches(bps, u64::from(kib) * 1024)
}

/// How long downloaded blocks wait until they are written, from the session's running totals
/// (`SessionStats::io_written_jobs`).
#[derive(Debug, Default)]
pub struct DiskWait {
    /// Blocks written and how long that took in all (microseconds), at the last looks.
    past: VecDeque<(u64, u64)>,
}

impl DiskWait {
    /// How long a block took on average, milliseconds, of those written since the latest look that had
    /// enough of them after it; None: too few to tell.
    pub fn look(&mut self, written: u64, us_total: u64) -> Option<u32> {
        if self.past.back().is_some_and(|(before, _)| written < *before) {
            // Another session began to count.
            self.past.clear();
        }
        let enough = self.past.iter().rev().find(|(before, _)| written - before >= ENOUGH_JOBS);
        let enough = enough.copied();
        if self.past.len() == LOOKS {
            self.past.pop_front();
        }
        self.past.push_back((written, us_total));
        let (before, took) = enough?;
        u32::try_from(us_total.saturating_sub(took) / (written - before) / 1000).ok()
    }

    /// Nobody looked for a while: the next look begins anew.
    pub fn forget(&mut self) {
        self.past.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nine_tenths_of_a_limit_reach_it() {
        assert!(at_limit(900 * 1024, 1000) && !at_limit(899 * 1024, 1000));
        assert!(!at_limit(0, 0), "nothing reaches no limit");
        assert!(reaches(u64::MAX, u64::MAX));
    }

    #[test]
    fn the_disk_is_judged_by_enough_jobs() {
        let mut d = DiskWait::default();
        assert_eq!(d.look(100, 0), None, "one look tells nothing of now");
        assert_eq!(d.look(140, 40 * 400_000), Some(400));
        assert_eq!(d.look(160, 40 * 400_000), Some(0), "those of late alone, when they are enough");
        assert_eq!(d.look(10, 0), None, "another session began to count");
        d.forget();
        assert_eq!(d.look(500, 0), None);
    }

    /// Issue #66: a disk that lets a download write six blocks in two seconds, each after a second, is
    /// named; a download that stands is not the disk's fault for long.
    #[test]
    fn a_few_slow_writes_a_second_are_enough_after_a_while() {
        let mut d = DiskWait::default();
        let said: Vec<_> = (0..5).map(|n| d.look(n * 6, n * 6 * 1_000_000)).collect();
        assert_eq!(said, [None, None, None, None, Some(1000)]);
        let said: Vec<_> = (0..12).map(|_| d.look(24, 24_000_000)).collect();
        assert_eq!(said.first(), Some(&Some(1000)));
        assert_eq!(said.last(), Some(&None));
    }
}
