//! BoltTorrent (issue #37): blocks read for peers, kept in a bounded amount of RAM.
//!
//! A seed on a hard disk answers each 16 KiB request with a read of its own. The cache lets one
//! read answer many requests. How much it reads is the mode ([`ReadMode`]):
//!
//! * [`ReadMode::Asked`]: the blocks this peer has already asked for that follow one another.
//!   Nothing is read on a guess.
//! * [`ReadMode::Ahead`]: that, and once a peer took two blocks of a piece in order, more of the
//!   piece than it asked for: twice as much each time it used up the last read.
//! * [`ReadMode::Whole`]: a peer that starts a piece, or takes two blocks in order, gets the rest
//!   of the piece in one read.
//!
//! One read is never longer than the window ([`ReadCacheConfig::window`]), never past the end of
//! its piece, no longer than the peer can use up in about [`HOLD`] at the speed it took the last
//! ones, and no longer than its fair share of the memory when many peers are being read for.
//!
//! The cache is shared by every torrent of every session it is given to (Air and Intake take the
//! same one), and every byte it holds or is about to hold counts against one budget: a read
//! reserves its size before its buffer exists, gives it back whatever way it ends, and a read
//! that cannot get its reservation goes to the disk by itself, as without a cache ("bypassed").
//! Two peers that want the same bytes at the same moment cost one read: the second waits for the
//! first, for a while. The lock is held to look and to copy, never while the disk is asked.
//!
//! Nothing stale is served. Each entry carries the [`Generation`] of its piece at the moment the
//! read started; a write into the piece, a piece taken back, a pause, an error, a changed
//! selection, a file renamed, moved, resized or removed moves it on, and a lookup with another
//! generation drops the entry. The owner of an entry is one live run of a torrent: a torrent
//! that is paused and started again, or removed and added again, has a new owner and never sees
//! the old entries. A file another program wrote into is noticed by its length and time, looked
//! at again once a second while its bytes are being served ([`STAMP_AGE`]), and nothing is kept
//! longer than [`TTL`]. None of this replaces the `have` check nor the check before the first
//! upload (`torrent_state::upload_gate`): the caller asks both before a lookup, and `have` again
//! before the bytes go out.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use librqbit_core::constants::CHUNK_SIZE;
use parking_lot::{Condvar, Mutex, MutexGuard};
use serde::{Deserialize, Serialize};

use crate::storage::FileStamp;

/// The longest read when none is set: 1 MiB.
pub const DEFAULT_WINDOW: u32 = 1024 * 1024;
/// The shortest longest read that can be set: four blocks.
pub const MIN_WINDOW: u32 = 4 * CHUNK_SIZE;
/// The longest that can be set: 8 MiB.
pub const MAX_WINDOW: u32 = 8 * 1024 * 1024;
/// How long a read is kept at most.
pub const TTL: Duration = Duration::from_secs(60);
/// A read is sized so that its peer uses it up in about this time.
const HOLD: Duration = Duration::from_secs(8);
/// How long what the storage said of the files stands before a hit asks again.
const STAMP_AGE: Duration = Duration::from_secs(1);
/// How long a request waits for another's read of the same bytes before it reads by itself.
const WAIT_FOR_READ: Duration = Duration::from_secs(10);
/// After a longer read failed, this many blocks of the peer are read one by one: a bad spot on
/// a disk takes seconds to answer.
const CAREFUL_FOR: u32 = 16;
/// The most blocks of one peer remembered as asked for (64 MiB of them). Those past it are
/// served all the same.
const MAX_ASKED: usize = 4096;

/// How blocks are read for peers. See the module's description.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadMode {
    /// Each block by itself, straight from the disk.
    #[default]
    Off,
    Asked,
    Ahead,
    Whole,
}

impl ReadMode {
    pub const ALL: [Self; 4] = [Self::Off, Self::Asked, Self::Ahead, Self::Whole];

    fn from_u32(v: u32) -> Self {
        Self::ALL.get(v as usize).copied().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadCacheConfig {
    pub mode: ReadMode,
    /// The budget, bytes. 0 turns the cache off, as [`ReadMode::Off`] does.
    pub capacity: u64,
    /// The longest read, bytes (taken between [`MIN_WINDOW`] and [`MAX_WINDOW`]).
    pub window: u32,
}

impl Default for ReadCacheConfig {
    fn default() -> Self {
        Self {
            mode: ReadMode::Off,
            capacity: 0,
            window: DEFAULT_WINDOW,
        }
    }
}

/// What the cache did since the program started. Requests are counted once each: a request is a
/// hit, a miss or a bypass.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadCacheStats {
    pub mode: ReadMode,
    /// The budget, bytes. 0: the cache is off.
    pub capacity_bytes: u64,
    /// The longest read, bytes. 0 with the cache off: each block is read by itself.
    pub window_bytes: u32,
    /// Requests answered from memory.
    pub hits: u64,
    /// Those of the hits that waited for another peer's read of the same bytes.
    pub coalesced: u64,
    /// Requests that read from the disk into the cache.
    pub misses: u64,
    /// Requests read by themselves because the budget was taken, or the longer read failed.
    pub bypassed: u64,
    /// Entries pushed out to make room or by a smaller budget.
    pub evictions: u64,
    /// Entries dropped because their piece or its files changed, their torrent stopped or they
    /// grew old.
    pub invalidations: u64,
    /// Bytes held now.
    pub resident_bytes: u64,
    /// Bytes reserved now for reads that are running.
    pub reserved_bytes: u64,
    /// Bytes peers asked for, through the cache (hits, misses and bypasses).
    pub requested_bytes: u64,
    /// Bytes read from the disk for those requests.
    pub read_bytes: u64,
    /// Disk reads made for those requests (one per miss or bypass; a read crossing a file
    /// boundary is still one).
    pub reads: u64,
    /// Bytes read that no request used before they left the cache.
    pub wasted_bytes: u64,
}

impl ReadCacheStats {
    fn percent_of_requests(&self, n: u64) -> f64 {
        let all = self.hits + self.misses + self.bypassed;
        if all == 0 {
            return 0.0;
        }
        n as f64 * 100.0 / all as f64
    }

    /// Hits among all requests, 0 to 100. 0 when there were none.
    pub fn hit_percent(&self) -> f64 {
        self.percent_of_requests(self.hits)
    }

    /// Requests the cache had no room for among all of them, 0 to 100.
    pub fn overload_percent(&self) -> f64 {
        self.percent_of_requests(self.bypassed)
    }
}

/// Which bytes: of one live run of a torrent, one piece, from an offset in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place {
    pub owner: u64,
    pub piece: u32,
    pub offset: u32,
}

impl Place {
    fn at(self, offset: u32) -> Self {
        Self { offset, ..self }
    }

    fn same_piece(&self, other: &Self) -> bool {
        self.owner == other.owner && self.piece == other.piece
    }
}

/// What the bytes of a piece are, as far as anything in the program can tell: another generation
/// may mean other bytes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Generation {
    /// Changes of the whole torrent (a pause, an error, a new selection).
    pub torrent: u32,
    /// Writes into the piece, and its `have` taken back.
    pub piece: u32,
    /// [`crate::storage::TorrentStorage::files_changed`].
    pub files: u64,
}

/// The files an entry was read from, as the storage saw them just before the read. Empty: the
/// storage cannot tell, or the torrent still writes into them.
pub(crate) type Stamps = Arc<[(usize, FileStamp)]>;

struct Entry {
    generation: Generation,
    data: Box<[u8]>,
    /// The entry's place in [`Inner::lru`].
    tick: u64,
    born: Instant,
    /// Which blocks of `data` a request used (one bit per `CHUNK_SIZE`), and how many none did.
    used: Box<[u64]>,
    unused: u32,
    stamps: Stamps,
    stamped: Instant,
}

impl Entry {
    fn new(generation: Generation, data: Vec<u8>, stamps: Stamps) -> Self {
        let blocks = data.len().div_ceil(CHUNK_SIZE as usize);
        let now = Instant::now();
        Self {
            generation,
            data: data.into_boxed_slice(),
            tick: 0,
            born: now,
            used: vec![0; blocks.div_ceil(64)].into(),
            unused: u32::try_from(blocks).unwrap_or(u32::MAX),
            stamps,
            stamped: now,
        }
    }

    /// `offset`: from the start of the entry.
    fn mark_used(&mut self, offset: usize, len: usize) {
        let first = offset / CHUNK_SIZE as usize;
        let last = (offset + len.max(1) - 1) / CHUNK_SIZE as usize;
        for block in first..=last {
            if let Some(word) = self.used.get_mut(block / 64) {
                let bit = 1u64 << (block % 64);
                if *word & bit == 0 {
                    *word |= bit;
                    self.unused = self.unused.saturating_sub(1);
                }
            }
        }
    }

    /// Bytes of the entry no request used.
    fn unused_bytes(&self) -> u64 {
        if self.unused == 0 {
            return 0;
        }
        let len = self.data.len();
        (0..len.div_ceil(CHUNK_SIZE as usize))
            .filter(|b| self.used.get(b / 64).is_none_or(|w| w & (1 << (b % 64)) == 0))
            .map(|b| (len - b * CHUNK_SIZE as usize).min(CHUNK_SIZE as usize) as u64)
            .sum()
    }

    /// Its place in the order of eviction: those used up first, then the least recently used.
    fn rank(&self) -> (bool, u64) {
        (self.unused > 0, self.tick)
    }
}

/// A read that is running.
struct Loading {
    id: u64,
    place: Place,
    len: u32,
    generation: Generation,
}

#[derive(Default)]
struct Inner {
    /// By where they start. Those of one piece do not overlap.
    entries: BTreeMap<Place, Entry>,
    /// What goes first when there is no room ([`Entry::rank`]).
    lru: BTreeMap<(bool, u64), Place>,
    loading: Vec<Loading>,
    tick: u64,
    resident: u64,
    reserved: u64,
    /// The connections that asked for blocks in the last [`HOLD`], and when: those the memory is
    /// shared among.
    readers: HashMap<u64, Instant>,
    /// When the ones that stopped were last looked for.
    counted: Option<Instant>,
}

impl Inner {
    fn next_tick(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    fn remove(&mut self, key: &Place) -> Option<Entry> {
        let entry = self.entries.remove(key)?;
        self.lru.remove(&entry.rank());
        self.resident -= entry.data.len() as u64;
        Some(entry)
    }

    fn put(&mut self, key: Place, mut entry: Entry) {
        entry.tick = self.next_tick();
        self.lru.insert(entry.rank(), key);
        self.resident += entry.data.len() as u64;
        self.entries.insert(key, entry);
    }

    /// How many connections are being read for now, `reader` among them.
    fn count_readers(&mut self, reader: u64) -> u64 {
        let now = Instant::now();
        self.readers.insert(reader, now);
        if self.counted.is_none_or(|at| now - at >= Duration::from_secs(1)) {
            self.readers.retain(|_, at| now - *at < HOLD);
            self.counted = Some(now);
        }
        self.readers.len() as u64
    }

    /// The entry of `place`'s piece that holds `len` bytes from it.
    fn covering(&self, place: Place, len: usize) -> Option<Place> {
        let (key, entry) = self.entries.range(place.at(0)..=place).next_back()?;
        let skip = (place.offset - key.offset) as usize;
        (skip + len <= entry.data.len()).then_some(*key)
    }

    /// The entries of `place`'s piece that share a byte with the `len` bytes from it.
    fn overlapping(&self, place: Place, len: usize) -> Vec<Place> {
        let end = place.offset as usize + len;
        let last = place.at(u32::try_from(end - 1).unwrap_or(u32::MAX));
        self.entries
            .range(place.at(0)..=last)
            .rev()
            .take_while(|(key, e)| key.offset as usize + e.data.len() > place.offset as usize)
            .map(|(key, _)| *key)
            .collect()
    }

    /// Drops entries until `extra` more bytes fit into `capacity`. False when they cannot (the
    /// rest is taken by reads that are running).
    fn fit(&mut self, capacity: u64, extra: u64, stats: &Counters) -> bool {
        while self.resident + self.reserved + extra > capacity {
            let Some((_, key)) = self.lru.first_key_value() else {
                return false;
            };
            let key = *key;
            if let Some(entry) = self.remove(&key) {
                stats.evictions.fetch_add(1, Ordering::Relaxed);
                stats.wasted.fetch_add(entry.unused_bytes(), Ordering::Relaxed);
            }
        }
        true
    }

    fn invalidate(&mut self, keys: Vec<Place>, stats: &Counters) {
        for key in keys {
            if let Some(entry) = self.remove(&key) {
                stats.invalidations.fetch_add(1, Ordering::Relaxed);
                stats.wasted.fetch_add(entry.unused_bytes(), Ordering::Relaxed);
            }
        }
    }
}

#[derive(Default)]
struct Counters {
    hits: AtomicU64,
    coalesced: AtomicU64,
    misses: AtomicU64,
    bypassed: AtomicU64,
    evictions: AtomicU64,
    invalidations: AtomicU64,
    requested: AtomicU64,
    read: AtomicU64,
    reads: AtomicU64,
    wasted: AtomicU64,
}

/// See the module's description.
pub struct ReadCache {
    mode: AtomicU32,
    /// 0 when the mode is off too.
    capacity: AtomicU64,
    max_window: AtomicU32,
    next_id: AtomicU64,
    inner: Mutex<Inner>,
    /// A running read ended.
    read_ended: Condvar,
    stats: Counters,
}

impl Default for ReadCache {
    fn default() -> Self {
        Self::new(Default::default())
    }
}

impl std::fmt::Debug for ReadCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReadCache")
            .field("stats", &self.stats())
            .finish()
    }
}

/// Room taken in the budget for a read that is about to run, and what it is to read. Given back
/// when dropped, or turned into the entry by [`Self::keep`].
#[must_use]
pub(crate) struct Reservation<'a> {
    cache: &'a ReadCache,
    id: u64,
    place: Place,
    len: u32,
    generation: Generation,
}

impl Reservation<'_> {
    /// How many bytes to read from the place asked for.
    pub(crate) fn len(&self) -> u32 {
        self.len
    }

    /// Where in the piece it starts.
    pub(crate) fn offset(&self) -> u32 {
        self.place.offset
    }

    /// What the bytes must still be for the read to be kept.
    pub(crate) fn generation(&self) -> Generation {
        self.generation
    }

    fn release(&self, g: &mut Inner) {
        g.reserved -= u64::from(self.len);
        g.loading.retain(|l| l.id != self.id);
    }

    /// Keeps `data`, read whole for a request of `asked` bytes at `at` (an offset in the piece).
    /// `read`: what was taken from the disk for it, when that is more than what is kept (a whole
    /// piece hashed before its first upload).
    pub(crate) fn keep(self, data: Vec<u8>, stamps: Stamps, at: u32, asked: u32, read: Option<u32>) {
        let (cache, place) = (self.cache, self.place);
        let len = data.len();
        debug_assert_eq!(len, self.len as usize);
        let add = |a: &AtomicU64, n: u64| a.fetch_add(n, Ordering::Relaxed);
        add(&cache.stats.misses, 1);
        add(&cache.stats.reads, 1);
        add(&cache.stats.requested, u64::from(asked));
        add(&cache.stats.read, u64::from(read.unwrap_or(self.len)));
        let mut entry = Entry::new(self.generation, data, stamps);
        entry.mark_used(at.saturating_sub(place.offset) as usize, asked as usize);
        {
            let mut g = cache.inner.lock();
            // The reservation becomes the entry.
            self.release(&mut g);
            let old = g.overlapping(place, len);
            for key in old {
                if let Some(old) = g.remove(&key) {
                    add(&cache.stats.wasted, old.unused_bytes());
                }
            }
            // The budget may have shrunk while the read ran.
            if g.fit(cache.capacity.load(Ordering::Relaxed), len as u64, &cache.stats) {
                g.put(place, entry);
            } else {
                add(&cache.stats.wasted, entry.unused_bytes());
            }
        }
        std::mem::forget(self);
        cache.read_ended.notify_all();
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        self.release(&mut self.cache.inner.lock());
        self.cache.read_ended.notify_all();
    }
}

/// What a request finds.
pub(crate) enum Found<'a> {
    /// The bytes are in its buffer. The files they came from were looked at more than
    /// [`STAMP_AGE`] ago when some are named: they stand only if the storage still says the
    /// same of them ([`ReadCache::confirm`]).
    Bytes(Option<Stamps>),
    /// This request reads, and keeps what it read.
    Read(Reservation<'a>),
    /// There is no room: this request reads its block and keeps nothing.
    Alone,
}

impl ReadCache {
    pub fn new(config: ReadCacheConfig) -> Self {
        let this = Self {
            mode: Default::default(),
            capacity: Default::default(),
            max_window: Default::default(),
            next_id: AtomicU64::new(1),
            inner: Default::default(),
            read_ended: Default::default(),
            stats: Default::default(),
        };
        this.configure(config);
        this
    }

    /// Changes the mode, the budget and the window at run time. A smaller budget pushes out what
    /// no longer fits at once; reads that are running keep their room until they end, and no new
    /// one gets any while the total is above the budget.
    pub fn configure(&self, config: ReadCacheConfig) {
        let capacity = if config.mode == ReadMode::Off {
            0
        } else {
            config.capacity
        };
        self.mode.store(config.mode as u32, Ordering::Relaxed);
        self.capacity.store(capacity, Ordering::Relaxed);
        self.max_window.store(
            config.window.clamp(MIN_WINDOW, MAX_WINDOW),
            Ordering::Relaxed,
        );
        self.inner.lock().fit(capacity, 0, &self.stats);
    }

    pub fn enabled(&self) -> bool {
        self.capacity.load(Ordering::Relaxed) > 0
    }

    pub fn mode(&self) -> ReadMode {
        ReadMode::from_u32(self.mode.load(Ordering::Relaxed))
    }

    pub fn max_window(&self) -> u32 {
        self.max_window.load(Ordering::Relaxed)
    }

    /// An id for one live run of a torrent, or for one connection.
    pub(crate) fn new_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Copies the entry's bytes out if one of this generation holds them all, counting the hit.
    /// An entry whose files are due to be looked at again is none for a caller that may not
    /// (`ask_files`).
    fn take(
        &self,
        g: &mut MutexGuard<'_, Inner>,
        place: Place,
        generation: Generation,
        ask_files: bool,
        out: &mut [u8],
    ) -> Option<Option<Stamps>> {
        let key = g.covering(place, out.len())?;
        let tick = g.next_tick();
        let entry = g.entries.get_mut(&key)?;
        if entry.generation != generation || entry.born.elapsed() >= TTL {
            g.invalidate(vec![key], &self.stats);
            return None;
        }
        let old = !entry.stamps.is_empty() && entry.stamped.elapsed() >= STAMP_AGE;
        if old && !ask_files {
            return None;
        }
        let begin = (place.offset - key.offset) as usize;
        out.copy_from_slice(&entry.data[begin..begin + out.len()]);
        let before = entry.rank();
        entry.mark_used(begin, out.len());
        entry.tick = tick;
        let after = entry.rank();
        let stamps = old.then(|| entry.stamps.clone());
        g.lru.remove(&before);
        g.lru.insert(after, key);
        self.stats.hits.fetch_add(1, Ordering::Relaxed);
        self.stats
            .requested
            .fetch_add(out.len() as u64, Ordering::Relaxed);
        Some(stamps)
    }

    /// The bytes from memory, if they are there now and nothing has to be asked for them. A miss
    /// counts nothing: the read that follows does.
    pub(crate) fn lookup(&self, place: Place, generation: Generation, out: &mut [u8]) -> bool {
        self.take(&mut self.inner.lock(), place, generation, false, out)
            .is_some()
    }

    /// For a request whose turn at the disk came: its bytes from memory, after waiting for a read
    /// that is fetching them when one is, or room for the read it makes itself: `want` bytes
    /// from its place, less when a peer's share of the memory is smaller or when what follows is
    /// here already. `reader`: the connection ([`Self::new_id`]).
    pub(crate) fn find(
        &self,
        reader: u64,
        place: Place,
        generation: Generation,
        want: u32,
        out: &mut [u8],
    ) -> Found<'_> {
        let len = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let give_up = Instant::now() + WAIT_FOR_READ;
        let mut waited = false;
        let mut g = self.inner.lock();
        loop {
            if let Some(stamps) = self.take(&mut g, place, generation, true, out) {
                self.stats
                    .coalesced
                    .fetch_add(u64::from(waited), Ordering::Relaxed);
                return Found::Bytes(stamps);
            }
            let running = g.loading.iter().any(|l| {
                l.place.same_piece(&place)
                    && l.generation == generation
                    && l.place.offset <= place.offset
                    && place.offset - l.place.offset + len <= l.len
            });
            if !running {
                break;
            }
            waited = true;
            if self
                .read_ended
                .wait_until(&mut g, give_up)
                .timed_out()
            {
                return Found::Alone;
            }
        }
        let capacity = self.capacity.load(Ordering::Relaxed);
        if len == 0 || u64::from(len) > capacity {
            return Found::Alone;
        }
        let share = capacity / g.count_readers(reader).max(1);
        let mut read = want.max(len);
        if u64::from(read) > share {
            let whole_blocks = share / u64::from(CHUNK_SIZE) * u64::from(CHUNK_SIZE);
            read = u32::try_from(whole_blocks).unwrap_or(u32::MAX).max(len);
        }
        // Up to what is here, or being read, already.
        if read > len {
            let last = place.at(place.offset + read - 1);
            let next = g
                .entries
                .range(place.at(place.offset + len)..=last)
                .find(|(_, e)| e.generation == generation)
                .map(|(key, _)| key.offset);
            let running = g
                .loading
                .iter()
                .filter(|l| {
                    l.place.same_piece(&place)
                        && l.generation == generation
                        && l.place.offset >= place.offset + len
                })
                .map(|l| l.place.offset);
            if let Some(next) = running.chain(next).min() {
                read = read.min(next - place.offset);
            }
        }
        if !g.fit(capacity, u64::from(read), &self.stats) {
            // Running reads hold the rest: at least the block itself.
            read = len;
            if !g.fit(capacity, u64::from(read), &self.stats) {
                return Found::Alone;
            }
        }
        Found::Read(self.reserve(&mut g, place, generation, read))
    }

    /// Room for `want` bytes of a piece that is being read anyway, to be hashed: nothing when
    /// they are more than an eighth of the budget or it is taken.
    pub(crate) fn room_for(
        &self,
        place: Place,
        generation: Generation,
        want: u32,
    ) -> Option<Reservation<'_>> {
        let capacity = self.capacity.load(Ordering::Relaxed);
        if want == 0 || u64::from(want) > capacity / 8 {
            return None;
        }
        let mut g = self.inner.lock();
        g.fit(capacity, u64::from(want), &self.stats)
            .then(|| self.reserve(&mut g, place, generation, want))
    }

    fn reserve(
        &self,
        g: &mut MutexGuard<'_, Inner>,
        place: Place,
        generation: Generation,
        len: u32,
    ) -> Reservation<'_> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        g.reserved += u64::from(len);
        g.loading.push(Loading {
            id,
            place,
            len,
            generation,
        });
        Reservation {
            cache: self,
            id,
            place,
            len,
            generation,
        }
    }

    /// The storage was asked about the files behind a hit of `len` bytes at `place`, and says
    /// `same` or not. When not, the entry goes and the hit was none.
    pub(crate) fn confirm(&self, place: Place, len: u32, same: bool) {
        if !same {
            self.stats.hits.fetch_sub(1, Ordering::Relaxed);
            self.stats
                .requested
                .fetch_sub(u64::from(len), Ordering::Relaxed);
        }
        let mut g = self.inner.lock();
        let Some(key) = g.covering(place, 1) else {
            return;
        };
        if !same {
            g.invalidate(vec![key], &self.stats);
        } else if let Some(entry) = g.entries.get_mut(&key) {
            entry.stamped = Instant::now();
        }
    }

    /// A request read straight from the disk, outside the cache. `read`: what was taken from the
    /// disk for it.
    pub(crate) fn note_alone(&self, len: u32, read: u32) {
        self.stats.bypassed.fetch_add(1, Ordering::Relaxed);
        self.stats.reads.fetch_add(1, Ordering::Relaxed);
        self.stats
            .requested
            .fetch_add(u64::from(len), Ordering::Relaxed);
        self.stats.read.fetch_add(u64::from(read), Ordering::Relaxed);
    }

    /// A connection asked for blocks: it counts among those the memory is shared among from now
    /// on, so that when many start at once the first of them do not take it all. Told at most
    /// once a second ([`ReadAhead::asked`]).
    pub(crate) fn reader_asks(&self, reader: u64) {
        self.inner.lock().count_readers(reader);
    }

    /// Drops what is kept of one piece.
    pub(crate) fn forget_piece(&self, owner: u64, piece: u32) {
        let from = Place {
            owner,
            piece,
            offset: 0,
        };
        self.forget_range(from, from.at(u32::MAX));
    }

    /// Drops everything one live run of a torrent kept.
    pub(crate) fn forget_owner(&self, owner: u64) {
        let from = Place {
            owner,
            piece: 0,
            offset: 0,
        };
        let to = Place {
            owner,
            piece: u32::MAX,
            offset: u32::MAX,
        };
        self.forget_range(from, to);
    }

    fn forget_range(&self, from: Place, to: Place) {
        let mut g = self.inner.lock();
        let keys = g.entries.range(from..=to).map(|(key, _)| *key).collect();
        g.invalidate(keys, &self.stats);
    }

    /// Drops what is older than [`TTL`]: called from time to time, so that the memory of peers
    /// that left does not stay taken.
    pub(crate) fn drop_old(&self) {
        let mut g = self.inner.lock();
        let keys = g
            .entries
            .iter()
            .filter(|(_, e)| e.born.elapsed() >= TTL)
            .map(|(key, _)| *key)
            .collect();
        g.invalidate(keys, &self.stats);
    }

    /// The connections of the run before are gone, without waiting [`HOLD`] for it.
    #[cfg(test)]
    pub(crate) fn forget_readers(&self) {
        self.inner.lock().readers.clear();
    }

    pub fn stats(&self) -> ReadCacheStats {
        let (resident_bytes, reserved_bytes) = {
            let g = self.inner.lock();
            (g.resident, g.reserved)
        };
        let s = &self.stats;
        let load = |a: &AtomicU64| a.load(Ordering::Relaxed);
        ReadCacheStats {
            mode: self.mode(),
            capacity_bytes: load(&self.capacity),
            window_bytes: if self.enabled() { self.max_window() } else { 0 },
            hits: load(&s.hits),
            coalesced: load(&s.coalesced),
            misses: load(&s.misses),
            bypassed: load(&s.bypassed),
            evictions: load(&s.evictions),
            invalidations: load(&s.invalidations),
            resident_bytes,
            reserved_bytes,
            requested_bytes: load(&s.requested),
            read_bytes: load(&s.read),
            reads: load(&s.reads),
            wasted_bytes: load(&s.wasted),
        }
    }
}

/// What one connection asks for and how it takes it, for the length of the next read.
#[derive(Debug)]
pub(crate) struct ReadAhead {
    /// The connection, for its share of the memory.
    pub reader: u64,
    /// Blocks it asked for and has not got yet: (piece, offset).
    asked: BTreeSet<(u32, u32)>,
    piece: u32,
    /// Where the run's next request would start.
    next: u32,
    /// Requests in a row, each starting where the one before ended.
    run: u32,
    /// The length of the last read and where it ended.
    window: u32,
    window_end: Option<u32>,
    /// Bytes served since the last read, and when it was made: the peer's speed.
    served: u64,
    read_at: Option<Instant>,
    /// Blocks still to be read one by one after a longer read failed.
    careful: u32,
    /// When the cache was last told that this connection asks for blocks.
    counted: Option<Instant>,
}

impl ReadAhead {
    pub(crate) fn new(reader: u64) -> Self {
        Self {
            reader,
            asked: Default::default(),
            piece: 0,
            next: 0,
            run: 0,
            window: 0,
            window_end: None,
            served: 0,
            read_at: None,
            careful: 0,
            counted: None,
        }
    }

    /// The peer asked for a block; it waits for its turn. True when the cache is to be told
    /// that this connection is asking ([`ReadCache::reader_asks`]).
    pub(crate) fn asked(&mut self, piece: u32, offset: u32, now: Instant) -> bool {
        if self.asked.len() < MAX_ASKED {
            self.asked.insert((piece, offset));
        }
        let due = self
            .counted
            .is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_secs(1));
        if due {
            self.counted = Some(now);
        }
        due
    }

    /// The peer does not want it any more, or its request was dropped.
    pub(crate) fn gone(&mut self, piece: u32, offset: u32) {
        self.asked.remove(&(piece, offset));
    }

    /// The cache is off: nobody asks.
    pub(crate) fn forget_asked(&mut self) {
        self.asked.clear();
    }

    /// A request is being answered (from memory or the disk).
    pub(crate) fn observe(&mut self, piece: u32, offset: u32, len: u32, piece_len: u32) {
        self.gone(piece, offset);
        self.served += u64::from(len);
        if self.run > 0 && piece == self.piece && offset == self.next {
            self.run = self.run.saturating_add(1);
        } else {
            self.piece = piece;
            self.run = 1;
            self.window = 0;
            self.window_end = None;
        }
        self.careful = self.careful.saturating_sub(1);
        self.next = offset.saturating_add(len);
        if self.next >= piece_len {
            // The next piece goes on from here, at the pace this one reached.
            self.piece = piece.saturating_add(1);
            self.next = 0;
            self.window_end = (self.window_end >= Some(piece_len)).then_some(0);
        }
    }

    /// How much of the piece to read for a request that missed. Asked before [`Self::observe`]
    /// is told of it.
    pub(crate) fn plan(
        &self,
        mode: ReadMode,
        (piece, offset, len): (u32, u32, u32),
        piece_len: u32,
        max_window: u32,
        now: Instant,
    ) -> u32 {
        if self.careful > 0 {
            return len;
        }
        let follows = self.run > 0 && piece == self.piece && offset == self.next;
        let run = if follows { self.run + 1 } else { 1 };
        // What it has asked for already, one block after another.
        let mut asked = len;
        while asked < max_window && self.asked.contains(&(piece, offset.saturating_add(asked))) {
            asked = asked.saturating_add(CHUNK_SIZE);
        }
        let more = match mode {
            ReadMode::Off | ReadMode::Asked => len,
            // The first two alone; then twice the last read when the peer used it up, else one
            // block again (it jumped, or the read was pushed out before it was used).
            ReadMode::Ahead if run >= 3 && self.window_end == Some(offset) => {
                self.window.max(len).saturating_mul(2)
            }
            ReadMode::Ahead => len,
            ReadMode::Whole if offset == 0 || run >= 2 => max_window,
            ReadMode::Whole => len,
        };
        asked
            .max(more)
            .min(self.pace_limit(now))
            .min(max_window)
            .min(piece_len.saturating_sub(offset))
            .max(len)
    }

    /// What the peer takes in about [`HOLD`], by what it took since the last read. A slow peer
    /// would keep a long read in memory for minutes.
    fn pace_limit(&self, now: Instant) -> u32 {
        let Some(at) = self.read_at else {
            return u32::MAX;
        };
        let ms = now.saturating_duration_since(at).as_millis().max(1);
        let ms = u64::try_from(ms).unwrap_or(u64::MAX);
        let bytes = self.served.saturating_mul(HOLD.as_secs() * 1000) / ms;
        let whole_blocks = bytes / u64::from(CHUNK_SIZE) * u64::from(CHUNK_SIZE);
        u32::try_from(whole_blocks)
            .unwrap_or(u32::MAX)
            .max(MIN_WINDOW)
    }

    /// A read longer than its request failed.
    pub(crate) fn read_failed(&mut self) {
        self.careful = CAREFUL_FOR;
    }

    /// `read` bytes were read for the request observed last.
    pub(crate) fn read_done(
        &mut self,
        (piece, offset, len): (u32, u32, u32),
        read: u32,
        piece_len: u32,
        now: Instant,
    ) {
        let end = offset.saturating_add(read);
        // It was the piece's last block: the run is at the start of the next one.
        let over = end >= piece_len && self.piece != piece;
        self.window = read;
        self.window_end = Some(if over { 0 } else { end });
        self.served = u64::from(len);
        self.read_at = Some(now);
    }
}

#[cfg(test)]
#[allow(clippy::cast_possible_truncation)]
mod tests {
    use super::*;

    const B: u32 = CHUNK_SIZE;
    const OLD: Generation = Generation { torrent: 0, piece: 0, files: 0 };
    const NEW: Generation = Generation { torrent: 0, piece: 1, files: 0 };

    fn cache(blocks: u32) -> ReadCache {
        ReadCache::new(ReadCacheConfig {
            mode: ReadMode::Ahead,
            capacity: u64::from(blocks * B),
            window: DEFAULT_WINDOW,
        })
    }

    fn at(owner: u64, piece: u32, offset: u32) -> Place {
        Place { owner, piece, offset }
    }

    fn bytes(offset: u32, len: u32) -> Vec<u8> {
        (offset..offset + len).map(|i| (i / 7) as u8).collect()
    }

    /// A request for one block that reads `want` when it has to. True when it did.
    fn request(cache: &ReadCache, place: Place, want: u32) -> bool {
        request_by(cache, 0, place, want)
    }

    fn request_by(cache: &ReadCache, reader: u64, place: Place, want: u32) -> bool {
        let mut out = vec![0; B as usize];
        match cache.find(reader, place, OLD, want, &mut out) {
            Found::Bytes(_) => {
                assert_eq!(out, bytes(place.offset, B));
                false
            }
            Found::Read(room) => {
                let len = room.len();
                room.keep(bytes(place.offset, len), [].into(), place.offset, B, None);
                true
            }
            Found::Alone => panic!("no room for {place:?}"),
        }
    }

    fn hit(cache: &ReadCache, place: Place) -> bool {
        cache.lookup(place, OLD, &mut vec![0; B as usize])
    }

    #[test]
    fn a_read_answers_the_requests_after_it_and_each_request_counts_once() {
        let cache = cache(64);
        assert!(request(&cache, at(1, 0, 0), 4 * B));
        assert!(!request(&cache, at(1, 0, B), 4 * B));
        // Past the read, another piece, another torrent: not there.
        assert!(!hit(&cache, at(1, 0, 4 * B)));
        assert!(!hit(&cache, at(1, 1, 0)));
        assert!(!hit(&cache, at(2, 0, 0)));
        let s = cache.stats();
        assert_eq!((s.hits, s.misses, s.reads), (1, 1, 1));
        assert_eq!(s.requested_bytes, 2 * u64::from(B));
        assert_eq!((s.read_bytes, s.resident_bytes), (4 * u64::from(B), 4 * u64::from(B)));
        assert_eq!((s.reserved_bytes, s.hit_percent()), (0, 50.0));
    }

    #[test]
    fn another_generation_is_never_served_and_the_entry_goes() {
        let cache = cache(64);
        assert!(request(&cache, at(1, 3, 0), 2 * B));
        let mut out = vec![0xAA; B as usize];
        assert!(!cache.lookup(at(1, 3, B), NEW, &mut out));
        assert!(out.iter().all(|&b| b == 0xAA), "nothing copied");
        // The stale entry is gone even for its own generation now.
        assert!(!hit(&cache, at(1, 3, B)));
        let s = cache.stats();
        assert_eq!((s.hits, s.invalidations, s.resident_bytes), (0, 1, 0));
        assert_eq!(s.wasted_bytes, u64::from(B), "the second block was never used");
    }

    #[test]
    fn the_budget_holds_running_reads_and_entries_together() {
        let cache = cache(4);
        let mut out = vec![0; B as usize];
        let Found::Read(running) = cache.find(0, at(1, 0, 0), OLD, 3 * B, &mut out) else {
            panic!("an empty cache has room")
        };
        assert_eq!((running.len(), cache.stats().reserved_bytes), (3 * B, 3 * u64::from(B)));
        // The room a running read has cannot be taken: another one gets a block, a third none.
        let Found::Read(second) = cache.find(1, at(1, 1, 0), OLD, 3 * B, &mut out) else {
            panic!("one block is left")
        };
        assert_eq!(second.len(), B);
        assert!(matches!(cache.find(2, at(1, 2, 0), OLD, B, &mut out), Found::Alone));
        // A read that fails or is given up gives its room back.
        drop((running, second));
        assert_eq!(cache.stats().reserved_bytes, 0);
        for piece in 0..9 {
            assert!(request(&cache, at(1, piece, 0), 2 * B));
            let s = cache.stats();
            assert!(s.resident_bytes + s.reserved_bytes <= 4 * u64::from(B), "{s:?}");
        }
    }

    #[test]
    fn what_was_used_up_goes_first_then_the_least_recently_used() {
        let cache = cache(8);
        for piece in 0..4 {
            assert!(request(&cache, at(1, piece, 0), 2 * B));
        }
        // Piece 3 is used up; piece 0 was used last of the others.
        assert!(!request(&cache, at(1, 3, B), B));
        assert!(!request(&cache, at(1, 0, 0), B));
        assert!(request(&cache, at(1, 4, 0), 2 * B));
        assert!(!hit(&cache, at(1, 3, 0)));
        assert!(request(&cache, at(1, 5, 0), 2 * B));
        assert!(!hit(&cache, at(1, 1, 0)));
        for piece in [0, 2, 4, 5] {
            assert!(hit(&cache, at(1, piece, 0)), "{piece}");
        }
        assert_eq!(cache.stats().evictions, 2);
    }

    #[test]
    fn many_readers_share_the_memory() {
        // 64 blocks, and 16 peers that all want 32 at once, each through its own piece.
        let cache = cache(64);
        let mut next = [0u32; 16];
        let mut read = 0;
        for _ in 0..40 {
            for piece in 0..16u32 {
                let n = &mut next[piece as usize];
                read += u32::from(request_by(&cache, piece.into(), at(1, piece, *n * B), 32 * B));
                *n += 1;
            }
        }
        let s = cache.stats();
        // Four blocks each: 640 requests take about 160 reads. Only what the first ones took
        // while they were alone was pushed out before it was used.
        assert!(read <= 180, "{read} {s:?}");
        assert!(s.wasted_bytes <= 160 * u64::from(B), "{s:?}");
        assert!(s.resident_bytes <= 64 * u64::from(B));
        // They are gone: the next one has the memory for itself again.
        for at in cache.inner.lock().readers.values_mut() {
            *at -= HOLD;
        }
        cache.inner.lock().counted = None;
        let mut out = vec![0; B as usize];
        let Found::Read(room) = cache.find(99, at(1, 99, 0), OLD, 32 * B, &mut out) else {
            panic!("there is room")
        };
        assert_eq!(room.len(), 32 * B);
    }

    #[test]
    fn a_smaller_budget_pushes_out_at_once_and_off_drops_everything() {
        let cache = cache(8);
        for piece in 0..3 {
            assert!(request(&cache, at(1, piece, 0), 2 * B));
        }
        let mut out = vec![0; B as usize];
        let Found::Read(running) = cache.find(9, at(1, 9, 0), OLD, 2 * B, &mut out) else {
            panic!("there is room")
        };
        let config = |mode, blocks: u32| ReadCacheConfig {
            mode,
            capacity: u64::from(blocks * B),
            window: DEFAULT_WINDOW,
        };
        cache.configure(config(ReadMode::Ahead, 4));
        assert_eq!(cache.stats().resident_bytes, 2 * u64::from(B));
        // The budget shrinks under the running read: what it brings is not kept.
        cache.configure(config(ReadMode::Ahead, 1));
        running.keep(bytes(0, 2 * B), [].into(), 0, B, None);
        let s = cache.stats();
        assert_eq!((s.resident_bytes, s.reserved_bytes), (0, 0), "{s:?}");
        cache.configure(config(ReadMode::Off, 8));
        assert!(!cache.enabled());
        assert!(matches!(cache.find(0, at(1, 0, 0), OLD, B, &mut out), Found::Alone));
        let s = cache.stats();
        assert_eq!((s.capacity_bytes, s.window_bytes), (0, 0));
        cache.configure(config(ReadMode::Asked, 0));
        assert!(!cache.enabled());
    }

    #[test]
    fn forgetting_a_torrent_or_a_piece_leaves_the_others() {
        let cache = cache(64);
        let (a, b) = (cache.new_id(), cache.new_id());
        assert_ne!(a, b);
        for place in [at(a, 0, 0), at(a, 1, 0), at(a, 1, B), at(b, 0, 0), at(b, 1, 0)] {
            assert!(request(&cache, place, B));
        }
        cache.forget_piece(a, 1);
        assert!(hit(&cache, at(a, 0, 0)));
        assert!(!hit(&cache, at(a, 1, 0)) && !hit(&cache, at(a, 1, B)));
        cache.forget_owner(a);
        assert!(!hit(&cache, at(a, 0, 0)));
        assert!(hit(&cache, at(b, 0, 0)) && hit(&cache, at(b, 1, 0)));
        cache.forget_owner(b);
        let s = cache.stats();
        assert_eq!((s.resident_bytes, s.invalidations), (0, 5));
    }

    /// Peers at different places of one piece keep their reads: none replaces another's, and no
    /// byte is read or held twice.
    #[test]
    fn the_reads_of_one_piece_stand_side_by_side() {
        let cache = cache(64);
        assert!(request(&cache, at(1, 0, 8 * B), 4 * B));
        // A read that would run into it stops where it starts.
        assert!(request(&cache, at(1, 0, 6 * B), 8 * B));
        assert!(request(&cache, at(1, 0, 0), 4 * B));
        assert!((6..12).all(|b| hit(&cache, at(1, 0, b * B))));
        assert!((4..6).all(|b| !hit(&cache, at(1, 0, b * B))));
        let s = cache.stats();
        assert_eq!((s.read_bytes, s.resident_bytes), (10 * u64::from(B), 10 * u64::from(B)));
        // So it does in front of a read that is running.
        let mut out = vec![0; B as usize];
        let Found::Read(running) = cache.find(7, at(1, 7, 4 * B), OLD, B, &mut out) else {
            panic!("there is room")
        };
        let Found::Read(before) = cache.find(7, at(1, 7, 0), OLD, 16 * B, &mut out) else {
            panic!("there is room")
        };
        assert_eq!(before.len(), 4 * B);
        drop((running, before));
    }

    #[test]
    fn a_request_waits_for_the_read_that_brings_its_bytes() {
        let cache = Arc::new(cache(64));
        let mut out = vec![0; B as usize];
        let Found::Read(running) = cache.find(0, at(1, 0, 0), OLD, 8 * B, &mut out) else {
            panic!("there is room")
        };
        let started = Arc::new(std::sync::Barrier::new(17));
        let others: Vec<_> = (0..16)
            .map(|i| {
                let (cache, started) = (cache.clone(), started.clone());
                std::thread::spawn(move || {
                    started.wait();
                    request(&cache, at(1, 0, i % 8 * B), 8 * B)
                })
            })
            .collect();
        started.wait();
        std::thread::sleep(Duration::from_millis(100));
        assert!(others.iter().all(|t| !t.is_finished()), "all wait for the one read");
        running.keep(bytes(0, 8 * B), [].into(), 0, B, None);
        for t in others {
            assert!(!t.join().unwrap(), "no second read");
        }
        let s = cache.stats();
        assert_eq!((s.reads, s.hits), (1, 16));
        assert!(s.coalesced > 0, "{s:?}");

        // One that waits for a read that fails reads by itself.
        let Found::Read(running) = cache.find(1, at(1, 1, 0), OLD, B, &mut out) else {
            panic!("there is room")
        };
        let waiting = {
            let cache = cache.clone();
            std::thread::spawn(move || request(&cache, at(1, 1, 0), B))
        };
        std::thread::sleep(Duration::from_millis(20));
        drop(running);
        assert!(waiting.join().unwrap());
        assert_eq!(cache.stats().reserved_bytes, 0);
    }

    #[test]
    fn a_file_that_changed_takes_the_entry_and_the_hit_back() {
        let cache = cache(64);
        let stamp = FileStamp { len: 5, modified: None };
        let mut out = vec![0; B as usize];
        let Found::Read(room) = cache.find(0, at(1, 0, 0), OLD, 2 * B, &mut out) else {
            panic!("there is room")
        };
        room.keep(bytes(0, 2 * B), [(3, stamp)].into(), 0, B, None);
        assert!(hit(&cache, at(1, 0, B)), "just read");
        let age = |cache: &ReadCache| {
            for e in cache.inner.lock().entries.values_mut() {
                e.stamped -= STAMP_AGE;
            }
        };
        age(&cache);
        // The quick look asks nobody; the one with a place at the disk is told whom to ask.
        assert!(!hit(&cache, at(1, 0, B)));
        let mut again = || match cache.find(0, at(1, 0, B), OLD, B, &mut out) {
            Found::Bytes(stamps) => stamps,
            _ => panic!("the bytes are there"),
        };
        assert_eq!(&again().unwrap()[..], &[(3, stamp)]);
        cache.confirm(at(1, 0, B), B, true);
        assert!(hit(&cache, at(1, 0, B)), "good for a second");
        age(&cache);
        assert!(again().is_some());
        cache.confirm(at(1, 0, B), B, false);
        assert!(!hit(&cache, at(1, 0, B)));
        let s = cache.stats();
        assert_eq!((s.hits, s.requested_bytes), (3, 4 * u64::from(B)));
    }

    #[test]
    fn nothing_is_kept_longer_than_a_minute() {
        let cache = cache(64);
        assert!(request(&cache, at(1, 0, 0), 2 * B));
        assert!(request(&cache, at(1, 1, 0), 2 * B));
        cache.drop_old();
        assert_eq!(cache.stats().resident_bytes, 4 * u64::from(B));
        cache.inner.lock().entries.get_mut(&at(1, 0, 0)).unwrap().born -= TTL;
        assert!(!hit(&cache, at(1, 0, B)), "not served when old, swept or not");
        cache.inner.lock().entries.get_mut(&at(1, 1, 0)).unwrap().born -= TTL;
        cache.drop_old();
        assert_eq!(cache.stats().resident_bytes, 0);
    }

    #[test]
    fn a_short_last_block_counts_its_real_size() {
        let cache = cache(64);
        let mut out = vec![0; B as usize];
        let Found::Read(room) = cache.find(0, at(1, 0, 0), OLD, B + 18, &mut out) else {
            panic!("there is room")
        };
        room.keep(bytes(0, B + 18), [].into(), 0, B, None);
        cache.forget_owner(1);
        assert_eq!(cache.stats().wasted_bytes, 18);
    }

    #[test]
    fn the_window_is_kept_in_its_range() {
        let window = |window| {
            ReadCache::new(ReadCacheConfig { mode: ReadMode::Ahead, capacity: 1, window }).max_window()
        };
        assert_eq!((window(0), window(u32::MAX)), (MIN_WINDOW, MAX_WINDOW));
    }

    // ---- how much to read

    /// The reads, in blocks, of a peer that takes `blocks` of pieces `piece_len` long. `ahead`:
    /// how many of its requests wait with us at once.
    fn reads(
        mode: ReadMode,
        blocks: &[(u32, u32)],
        piece_len: u32,
        window: u32,
        pipeline: usize,
        each: Duration,
    ) -> Vec<u32> {
        let mut ra = ReadAhead::new(1);
        let mut now = Instant::now();
        let mut here: BTreeSet<(u32, u32)> = BTreeSet::new();
        let mut out = Vec::new();
        for (i, &(piece, block)) in blocks.iter().enumerate() {
            for &(p, b) in blocks.iter().skip(i).take(pipeline) {
                ra.asked(p, b * B, Instant::now());
            }
            let (offset, len) = (block * B, B.min(piece_len - block * B));
            let read = (!here.contains(&(piece, block)))
                .then(|| ra.plan(mode, (piece, offset, len), piece_len, window, now));
            ra.observe(piece, offset, len, piece_len);
            if let Some(read) = read {
                ra.read_done((piece, offset, len), read, piece_len, now);
                here.extend((0..read.div_ceil(B)).map(|k| (piece, block + k)));
                out.push(read.div_ceil(B));
            }
            now += each;
        }
        out
    }

    fn in_order(pieces: u32, blocks: u32) -> Vec<(u32, u32)> {
        (0..pieces).flat_map(|p| (0..blocks).map(move |b| (p, b))).collect()
    }

    const FAST: Duration = Duration::from_millis(1);

    #[test]
    fn ahead_doubles_and_the_next_piece_goes_on_from_there() {
        let r = reads(ReadMode::Ahead, &in_order(1, 16), 16 * B, DEFAULT_WINDOW, 1, FAST);
        assert_eq!(r, [1, 1, 2, 4, 8]);
        let r = reads(ReadMode::Ahead, &in_order(3, 64), 64 * B, 16 * B, 1, FAST);
        assert_eq!(r[..8], [1, 1, 2, 4, 8, 16, 16, 16]);
        assert_eq!(r[8..], [16; 8]);
    }

    #[test]
    fn what_a_peer_asked_for_is_read_at_once_and_no_more() {
        // Sixteen requests waiting: known, not guessed, in every mode.
        let r = reads(ReadMode::Asked, &in_order(1, 64), 64 * B, DEFAULT_WINDOW, 16, FAST);
        assert_eq!(r, [16, 16, 16, 16]);
        let r = reads(ReadMode::Asked, &in_order(1, 8), 8 * B, DEFAULT_WINDOW, 1, FAST);
        assert_eq!(r, [1; 8]);
        // Every other block of a piece: nothing in between is read.
        let holes: Vec<_> = (0..8).map(|b| (0, b * 2)).collect();
        assert_eq!(reads(ReadMode::Asked, &holes, 16 * B, DEFAULT_WINDOW, 8, FAST), [1; 8]);
        assert_eq!(reads(ReadMode::Ahead, &holes, 16 * B, DEFAULT_WINDOW, 8, FAST), [1; 8]);
        // It takes all of them, then goes on: ahead reads on from there.
        let r = reads(ReadMode::Ahead, &in_order(1, 64), 64 * B, DEFAULT_WINDOW, 16, FAST);
        assert_eq!(r, [16, 32, 16]);
    }

    #[test]
    fn whole_reads_the_piece_from_its_start_and_leaves_random_blocks_alone() {
        let r = reads(ReadMode::Whole, &in_order(2, 64), 64 * B, DEFAULT_WINDOW, 1, FAST);
        assert_eq!(r, [64, 64]);
        let r = reads(ReadMode::Whole, &in_order(1, 64), 64 * B, 16 * B, 1, FAST);
        assert_eq!(r, [16; 4]);
        let random: Vec<_> = [(0, 9), (3, 40), (1, 7), (1, 9)].into();
        assert_eq!(reads(ReadMode::Whole, &random, 64 * B, DEFAULT_WINDOW, 1, FAST), [1; 4]);
        // From the middle: its second block says it goes on.
        let r = reads(ReadMode::Whole, &[(0, 60), (0, 61), (0, 62)], 64 * B, DEFAULT_WINDOW, 1, FAST);
        assert_eq!(r, [1, 3]);
    }

    #[test]
    fn a_jump_starts_over_and_the_end_of_a_piece_is_the_end() {
        let r = reads(
            ReadMode::Ahead,
            &[(0, 0), (0, 1), (0, 2), (0, 3), (0, 20), (0, 21), (0, 22), (0, 23), (5, 0)],
            64 * B,
            DEFAULT_WINDOW,
            1,
            FAST,
        );
        assert_eq!(r, [1, 1, 2, 1, 1, 2, 1]);
        // Five blocks and 18 bytes.
        let r = reads(ReadMode::Ahead, &in_order(1, 6), 5 * B + 18, DEFAULT_WINDOW, 1, FAST);
        assert_eq!(r, [1, 1, 2, 2]);
        let r = reads(ReadMode::Whole, &[(0, 0)], 18, DEFAULT_WINDOW, 1, FAST);
        assert_eq!(r, [1]);
    }

    /// 16 KiB a second: eight seconds of it are eight blocks, however long the window may be.
    #[test]
    fn a_slow_peer_gets_short_reads() {
        let slow = Duration::from_secs(1);
        let r = reads(ReadMode::Ahead, &in_order(1, 64), 64 * B, DEFAULT_WINDOW, 1, slow);
        assert!(r.iter().all(|&n| n <= 8), "{r:?}");
        assert!(r.contains(&8), "{r:?}");
        let r = reads(ReadMode::Whole, &in_order(4, 64), 64 * B, DEFAULT_WINDOW, 1, slow);
        assert!(r[1..].iter().all(|&n| n <= 8), "{r:?}");
        // Slower still: never less than four blocks where the mode wants more.
        let r = reads(ReadMode::Whole, &in_order(1, 64), 64 * B, 16 * B, 1, slow * 60);
        assert!(r[1..].iter().all(|&n| n == 4), "{r:?}");
    }

    #[test]
    fn after_a_failed_read_the_next_blocks_go_one_by_one() {
        let mut ra = ReadAhead::new(1);
        let plan = |ra: &ReadAhead, b: u32| {
            ra.plan(ReadMode::Whole, (0, b * B, B), 64 * B, DEFAULT_WINDOW, Instant::now()) / B
        };
        assert_eq!(plan(&ra, 0), 64);
        ra.read_failed();
        for b in 0..CAREFUL_FOR {
            assert_eq!(plan(&ra, b), 1);
            ra.observe(0, b * B, B, 64 * B);
        }
        assert_eq!(plan(&ra, CAREFUL_FOR), 64 - CAREFUL_FOR);
    }

    #[test]
    fn requests_dropped_or_cancelled_are_forgotten_and_the_list_is_bounded() {
        let mut ra = ReadAhead::new(1);
        for b in 0..8 {
            ra.asked(0, b * B, Instant::now());
        }
        ra.gone(0, 3 * B);
        let plan = |ra: &ReadAhead| {
            ra.plan(ReadMode::Asked, (0, 0, B), 64 * B, DEFAULT_WINDOW, Instant::now()) / B
        };
        assert_eq!(plan(&ra), 3);
        for b in 0..2 * MAX_ASKED as u32 {
            ra.asked(1, b * B, Instant::now());
        }
        assert_eq!(ra.asked.len(), MAX_ASKED);
    }
}
