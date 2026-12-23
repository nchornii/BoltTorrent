//! BoltTorrent (issues #54, #62): turns for reads nobody waits for, one at a time in the whole session
//! (`torrent_state/live/border_reads.rs`). A list of thousands has thousands of them after a start, so
//! a piece that a torrent lacks and that may be on the disk goes before all those that only have
//! something to learn, and none is read while the program says that the disk has more to do.

use std::time::Duration;

use tokio::sync::{AcquireError, Semaphore, SemaphorePermit, watch};

/// Between two reads at the least.
const BETWEEN: Duration = Duration::from_secs(1);
/// And so many times as long as the last read took: on a disk that is busy with uploads or a check a
/// read takes longer, and the next one keeps away for longer.
const REST: u32 = 9;
const LONGEST: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadFor {
    /// The torrent lacks this piece, and asks nobody for it until it is known what is on the disk.
    Lacked,
    /// It has the piece: what the parts of it hash to is learnt.
    Sums,
}

#[derive(Debug, Clone, Copy, Default)]
struct State {
    /// The program has said "not now".
    is_held: bool,
    /// So many torrents have a piece of the first kind to read.
    lacking: usize,
}

pub(crate) struct QuietReads {
    /// Of each kind one waits for the turn, and the others wait for that one: what changes wakes two,
    /// not a list of thousands.
    lacked: Semaphore,
    sums: Semaphore,
    turn: Semaphore,
    state: watch::Sender<State>,
}

/// Nobody else reads until this is dropped.
pub(crate) struct Turn<'a> {
    _line: SemaphorePermit<'a>,
    _turn: SemaphorePermit<'a>,
}

/// A torrent that has pieces to read which it lacks.
pub(crate) struct Lacking<'a>(&'a QuietReads);

impl Drop for Lacking<'_> {
    fn drop(&mut self) {
        self.0.state.send_modify(|s| s.lacking = s.lacking.saturating_sub(1));
    }
}

impl QuietReads {
    pub(crate) fn new(is_held: bool) -> Self {
        Self {
            lacked: Semaphore::new(1),
            sums: Semaphore::new(1),
            turn: Semaphore::new(1),
            state: watch::Sender::new(State { is_held, lacking: 0 }),
        }
    }

    pub(crate) fn hold(&self, is_held: bool) {
        self.state.send_if_modified(|s| std::mem::replace(&mut s.is_held, is_held) != is_held);
    }

    pub(crate) fn lacking(&self) -> Lacking<'_> {
        self.state.send_modify(|s| s.lacking += 1);
        Lacking(self)
    }

    pub(crate) async fn turn(&self, what: ReadFor) -> Result<Turn<'_>, AcquireError> {
        let line = match what {
            ReadFor::Lacked => &self.lacked,
            ReadFor::Sums => &self.sums,
        };
        let line = line.acquire().await?;
        let may = |s: &State| !s.is_held && (what == ReadFor::Lacked || s.lacking == 0);
        let mut state = self.state.subscribe();
        loop {
            // The sender is ours: this never fails.
            let _ = state.wait_for(may).await;
            let turn = self.turn.acquire().await?;
            if may(&state.borrow()) {
                return Ok(Turn { _line: line, _turn: turn });
            }
        }
    }

    /// How long the disk is left alone after a read that took so long.
    pub(crate) fn rest_after(read: Duration) -> Duration {
        (read * REST).clamp(BETWEEN, LONGEST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn is_ready<T>(turn: impl Future<Output = T>) -> Option<T> {
        tokio::time::timeout(Duration::from_millis(50), turn).await.ok()
    }

    #[tokio::test]
    async fn a_piece_that_is_lacked_goes_first() {
        let reads = QuietReads::new(false);
        let first = reads.turn(ReadFor::Sums).await.unwrap();
        // One of each kind waits. The one that lacks a piece is served, whoever came first.
        let mut sums = std::pin::pin!(reads.turn(ReadFor::Sums));
        assert!(is_ready(&mut sums).await.is_none());
        let lacking = reads.lacking();
        let mut lacked = std::pin::pin!(reads.turn(ReadFor::Lacked));
        assert!(is_ready(&mut lacked).await.is_none(), "one at a time");
        drop(first);
        assert!(is_ready(&mut sums).await.is_none());
        let turn = is_ready(&mut lacked).await.unwrap().unwrap();
        drop(turn);
        assert!(is_ready(&mut sums).await.is_none(), "it has more of them");
        drop(lacking);
        assert!(is_ready(&mut sums).await.is_some());
    }

    #[tokio::test]
    async fn nothing_is_read_while_the_program_says_so() {
        let reads = QuietReads::new(true);
        let mut lacked = std::pin::pin!(reads.turn(ReadFor::Lacked));
        assert!(is_ready(&mut lacked).await.is_none());
        reads.hold(false);
        let turn = is_ready(&mut lacked).await.unwrap().unwrap();
        reads.hold(true);
        drop(turn);
        assert!(is_ready(reads.turn(ReadFor::Lacked)).await.is_none());
    }

    #[test]
    fn a_busy_disk_is_left_alone_for_longer() {
        let rest = |ms| QuietReads::rest_after(Duration::from_millis(ms)).as_millis();
        assert_eq!([rest(5), rest(500), rest(20_000)], [1_000, 4_500, 60_000]);
    }
}
