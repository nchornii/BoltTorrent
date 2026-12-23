//! How many jobs that block (the disk, long hashes) a session runs at once.
//!
//! BoltTorrent (issue #66). They wait in line for a place, and not all in one line:
//!
//! * **Writes** of blocks that came from peers and web seeds have places of their own, so nothing that
//!   is read, for uploads or for a check, stands before them. The peer that sent a block is not read
//!   from until it is written: a slow disk holds the peers back, and what waits is a block of each.
//! * **Everything else** shares as many again: blocks read for peers, checks, open streams, the
//!   program's own small files.
//! * Among those, **whole pieces read and hashed before an upload** (`torrent_state::upload_gate`) take
//!   three quarters of the places at most. One of them reads for as long as hundreds of blocks do.
//!
//! All of them are counted together ([`IoStats`]).

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Instant;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// A tool to limit the number of blocking threads used concurrently to prevent
/// runtime starvation.
///
/// Also shortcuts for single-threaded tokio runtime to simply call the function, unlike
/// "tokio::task::block_in_place" which would panic.
#[derive(Clone, Debug)]
pub struct BlockingSpawner {
    allow_block_in_place: bool,
    concurrent_block_in_place_semaphore: Arc<Semaphore>,
    writes: Arc<Semaphore>,
    /// Taken before a place among the shared ones.
    hashes: Arc<Semaphore>,
    io: Arc<IoCounters>,
}

/// The disk jobs behind the semaphores, for the statistics.
#[derive(Debug, Default)]
struct IoCounters {
    /// Jobs waiting for a place or running now.
    queued: AtomicU64,
    /// Bytes of the jobs that said their size (chunk reads and writes) waiting or running.
    queued_bytes: AtomicU64,
    /// Jobs that got a place, and how long they waited for it in all.
    started: AtomicU64,
    wait_us: AtomicU64,
    /// Writes that are done, and how long they took in all since they came.
    written: AtomicU64,
    write_us: AtomicU64,
}

/// Disk jobs now and their average wait.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IoStats {
    pub queued_jobs: u64,
    pub queued_bytes: u64,
    pub started_jobs: u64,
    /// Waited for a place, in all, microseconds.
    pub wait_us_total: u64,
    /// Blocks from peers and pieces from web seeds that were written, and how long that took in all from
    /// the moment they were here, the wait for a place included: what a slow disk costs a download.
    pub written_jobs: u64,
    pub write_us_total: u64,
}

/// A job of the disk. It counts as one that waits or runs until it is dropped.
pub struct DiskJob {
    spawner: BlockingSpawner,
    bytes: u64,
    since: Instant,
}

impl Drop for DiskJob {
    fn drop(&mut self) {
        let io = &self.spawner.io;
        io.queued.fetch_sub(1, Ordering::Relaxed);
        io.queued_bytes.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

/// The places of a piece that is read and hashed before an upload, held until this is dropped.
pub(crate) struct HashPlace {
    _job: DiskJob,
    _shared: OwnedSemaphorePermit,
    _hash: OwnedSemaphorePermit,
}

impl DiskJob {
    fn started(&self) {
        let io = &self.spawner.io;
        io.started.fetch_add(1, Ordering::Relaxed);
        io.wait_us.fetch_add(self.micros(), Ordering::Relaxed);
    }

    fn micros(&self) -> u64 {
        u64::try_from(self.since.elapsed().as_micros()).unwrap_or(u64::MAX)
    }

    async fn run<F: FnOnce() -> R, R>(&self, places: &Semaphore, f: F) -> R {
        if self.spawner.allow_block_in_place {
            let _permit = places.acquire().await.unwrap();
            self.started();
            return tokio::task::block_in_place(f);
        }

        self.started();
        f()
    }

    /// Runs `f` in a place among the shared ones.
    pub(crate) async fn read<F: FnOnce() -> R, R>(self, f: F) -> R {
        self.run(&self.spawner.concurrent_block_in_place_semaphore, f).await
    }

    /// Runs `f`, which writes what was downloaded, in a place of the writes.
    pub(crate) async fn write<F: FnOnce() -> R, R>(self, f: F) -> R {
        let done = self.run(&self.spawner.writes, f).await;
        let io = &self.spawner.io;
        io.written.fetch_add(1, Ordering::Relaxed);
        io.write_us.fetch_add(self.micros(), Ordering::Relaxed);
        done
    }

    /// Waits for a place to read and hash a whole piece in, on a thread of its own.
    pub(crate) async fn hash_place(self) -> HashPlace {
        let hash = self.spawner.hashes.clone().acquire_owned().await.unwrap();
        let shared = self.spawner.semaphore().acquire_owned().await.unwrap();
        self.started();
        HashPlace { _job: self, _shared: shared, _hash: hash }
    }
}

impl BlockingSpawner {
    pub fn new(max_blocking_threads: usize) -> Self {
        let handle = tokio::runtime::Handle::current();
        let allow_block_in_place = match handle.runtime_flavor() {
            tokio::runtime::RuntimeFlavor::CurrentThread => false,
            tokio::runtime::RuntimeFlavor::MultiThread => true,
            _ => true,
        };
        let places = max_blocking_threads.max(1);
        let kept_from_hashes = (places / 4).max(1);
        Self {
            allow_block_in_place,
            concurrent_block_in_place_semaphore: Arc::new(Semaphore::new(places)),
            writes: Arc::new(Semaphore::new(places)),
            hashes: Arc::new(Semaphore::new((places - kept_from_hashes).max(1))),
            io: Default::default(),
        }
    }

    /// Only call this if you can't call the async function block_in_place_with_semaphore
    /// E.g. if you you have non-send objects on the stack.
    pub fn block_in_place<F: FnOnce() -> R, R>(&self, f: F) -> R {
        if self.allow_block_in_place {
            return tokio::task::block_in_place(f);
        }

        f()
    }

    /// like "block_in_place" but limit concurrency.
    pub async fn block_in_place_with_semaphore<F: FnOnce() -> R, R>(&self, f: F) -> R {
        self.job(0).read(f).await
    }

    /// A disk job that moves `bytes` (counted in the statistics' queued size) and waits from now on.
    pub(crate) fn job(&self, bytes: u64) -> DiskJob {
        self.io.queued.fetch_add(1, Ordering::Relaxed);
        self.io.queued_bytes.fetch_add(bytes, Ordering::Relaxed);
        DiskJob { spawner: self.clone(), bytes, since: Instant::now() }
    }

    /// The shared places. Who holds one for long takes it from the uploads.
    pub fn semaphore(&self) -> Arc<Semaphore> {
        self.concurrent_block_in_place_semaphore.clone()
    }

    pub fn io_stats(&self) -> IoStats {
        IoStats {
            queued_jobs: self.io.queued.load(Ordering::Relaxed),
            queued_bytes: self.io.queued_bytes.load(Ordering::Relaxed),
            started_jobs: self.io.started.load(Ordering::Relaxed),
            wait_us_total: self.io.wait_us.load(Ordering::Relaxed),
            written_jobs: self.io.written.load(Ordering::Relaxed),
            write_us_total: self.io.write_us.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn io_jobs_are_counted_while_they_run() {
        let s = BlockingSpawner::new(1);
        let seen = s.job(100).read(|| s.io_stats()).await;
        assert_eq!((seen.queued_jobs, seen.queued_bytes), (1, 100));
        let after = s.io_stats();
        assert_eq!((after.queued_jobs, after.queued_bytes), (0, 0));
        assert_eq!((after.started_jobs, after.written_jobs), (1, 0));
        // A write counts for as long as it took, the wait for its place included.
        let place = s.writes.clone().acquire_owned().await.unwrap();
        let write = s.job(5).write(|| std::thread::sleep(Duration::from_millis(30)));
        let (_, ()) = tokio::join!(write, async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            drop(place);
        });
        let after = s.io_stats();
        assert_eq!((after.queued_jobs, after.started_jobs, after.written_jobs), (0, 2, 1));
        assert!(after.write_us_total >= 60_000 && after.wait_us_total >= 30_000, "{after:?}");
    }

    /// The places of each kind, however few there are.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn hashes_leave_places_to_the_others() {
        for (places, hashes) in [(0, 1), (1, 1), (2, 1), (4, 3), (8, 6), (16, 12)] {
            let s = BlockingSpawner::new(places);
            let free = |s: &Semaphore| s.available_permits();
            let all = places.max(1);
            assert_eq!((free(&s.semaphore()), free(&s.writes), free(&s.hashes)), (all, all, hashes));
        }
        let s = BlockingSpawner::new(8);
        let mut held = Vec::new();
        for _ in 0..6 {
            held.push(s.job(0).hash_place().await);
        }
        let soon = |f| tokio::time::timeout(Duration::from_millis(50), f);
        assert!(soon(Box::pin(s.job(0).hash_place())).await.is_err());
        assert_eq!(s.job(0).read(|| 7).await, 7);
        assert_eq!(s.job(0).write(|| 7).await, 7);
        assert_eq!(s.io_stats().queued_jobs, 6, "the one that gave up is not counted");
        held.pop();
        drop(s.job(0).hash_place().await);
    }
}
