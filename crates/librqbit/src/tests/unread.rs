//! BoltTorrent (issue #32): a download that finds some of its files on the disk and others not
//! starts with the pieces it knows to be missing, and the others are read when their check gets
//! its turn.
#![allow(clippy::cast_possible_truncation)]

use std::{
    any::TypeId,
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::Duration,
};

use peer_binary_protocol::Message;

use crate::{
    AddTorrent, AddTorrentOptions, CheckPhase, CreateTorrentOptions, Session,
    SessionPersistenceConfig, TorrentFormat, TorrentStatsState,
    spawn_utils::BlockingSpawner,
    storage::{
        BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage,
        filesystem::FilesystemStorageFactory,
    },
    tests::test_util::create_new_file_with_random_content,
    torrent_state::{ManagedTorrentHandle, ManagedTorrentShared, TorrentMetadata},
};

use super::robust::{FakePeer, PIECE, session_with, wait_for};

mod file_check;

const SOON: Duration = Duration::from_secs(10);

/// Files on the disk that say what was read and written, and can go away with their drive.
#[derive(Default)]
struct Disk {
    /// The pieces read and written so far.
    read: parking_lot::Mutex<BTreeSet<usize>>,
    written: parking_lot::Mutex<BTreeSet<usize>>,
    gone: AtomicBool,
    /// Reads wait once so many were made (0: never).
    hold_after: AtomicU32,
    reads: AtomicU32,
}

#[derive(Clone)]
struct DiskFactory(Arc<Disk>);

struct Storage {
    disk: Arc<Disk>,
    offsets: Vec<u64>,
    inner: Box<dyn TorrentStorage>,
}

impl StorageFactory for DiskFactory {
    type Storage = Storage;

    fn create(
        &self,
        shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<Storage> {
        Ok(Storage {
            disk: self.0.clone(),
            offsets: metadata.file_infos.iter().map(|f| f.offset_in_torrent).collect(),
            inner: Box::new(FilesystemStorageFactory::default().create(shared, metadata)?),
        })
    }

    /// As the app's own storage: the session saves the progress of nothing else.
    fn is_type_id(&self, type_id: TypeId) -> bool {
        type_id == TypeId::of::<FilesystemStorageFactory>()
    }

    fn clone_box(&self) -> BoxStorageFactory {
        self.clone().boxed()
    }
}

impl Storage {
    fn piece(&self, file: usize, offset: u64) -> usize {
        (self.offsets[file] + offset) as usize / PIECE
    }

    fn there(&self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.disk.gone.load(Ordering::SeqCst), "the drive is gone");
        Ok(())
    }
}

impl TorrentStorage for Storage {
    fn init(
        &mut self,
        shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<()> {
        self.inner.init(shared, metadata)
    }

    fn pread_exact(&self, file_id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        let reads = self.disk.reads.fetch_add(1, Ordering::SeqCst);
        loop {
            match self.disk.hold_after.load(Ordering::SeqCst) {
                0 => break,
                held if reads < held => break,
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        self.there()?;
        self.disk.read.lock().insert(self.piece(file_id, offset));
        self.inner.pread_exact(file_id, offset, buf)
    }

    fn pwrite_all(&self, file_id: usize, offset: u64, buf: &[u8]) -> anyhow::Result<()> {
        self.there()?;
        self.disk.written.lock().insert(self.piece(file_id, offset));
        self.inner.pwrite_all(file_id, offset, buf)
    }

    fn remove_file(&self, file_id: usize, filename: &Path) -> anyhow::Result<()> {
        self.inner.remove_file(file_id, filename)
    }

    fn remove_directory_if_empty(&self, path: &Path) -> anyhow::Result<()> {
        self.inner.remove_directory_if_empty(path)
    }

    fn ensure_file_length(&self, file_id: usize, length: u64) -> anyhow::Result<()> {
        self.inner.ensure_file_length(file_id, length)
    }

    fn length_on_disk(&self, file_id: usize) -> anyhow::Result<Option<u64>> {
        self.there()?;
        self.inner.length_on_disk(file_id)
    }

    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        Ok(Box::new(Storage {
            disk: self.disk.clone(),
            offsets: self.offsets.clone(),
            inner: self.inner.take()?,
        }))
    }
}

/// Three files of 65636, 49152 and 81920 bytes: 13 pieces, the pieces 4 and 7 lie in two files.
struct Release {
    _dir: tempfile::TempDir,
    root: PathBuf,
    torrent: bytes::Bytes,
    data: Vec<u8>,
}

const NAMES: [&str; 3] = ["a.bin", "b.bin", "c.bin"];
const PIECES: usize = 13;

async fn release() -> Release {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Release");
    std::fs::create_dir(&root).unwrap();
    for (name, len) in NAMES.into_iter().zip([65636, 49152, 81920]) {
        create_new_file_with_random_content(&root.join(name), len);
    }
    let torrent = crate::create_torrent(
        &root,
        CreateTorrentOptions {
            piece_length: Some(PIECE as u32),
            ..Default::default()
        },
        &BlockingSpawner::new(1),
    )
    .await
    .unwrap();
    let data = NAMES.iter().flat_map(|n| std::fs::read(root.join(n)).unwrap()).collect();
    Release {
        torrent: torrent.as_bytes().unwrap(),
        _dir: dir,
        root,
        data,
    }
}

/// A download's folder and its saved progress.
struct Place {
    dir: tempfile::TempDir,
}

impl Place {
    fn new() -> Self {
        let place = Self { dir: tempfile::tempdir().unwrap() };
        std::fs::create_dir(place.files()).unwrap();
        std::fs::create_dir(place.saved()).unwrap();
        place
    }

    fn files(&self) -> PathBuf {
        self.dir.path().join("files")
    }

    fn saved(&self) -> PathBuf {
        self.dir.path().join("saved")
    }

    /// The first `len` bytes of a file of the release (None: all of it).
    fn put(&self, r: &Release, name: &str, len: Option<usize>) {
        let data = std::fs::read(r.root.join(name)).unwrap();
        std::fs::write(self.files().join(name), &data[..len.unwrap_or(data.len())]).unwrap();
    }

    fn damage(&self, name: &str, at: usize) {
        let path = self.files().join(name);
        let mut data = std::fs::read(&path).unwrap();
        data[at] ^= 0xff;
        std::fs::write(path, data).unwrap();
    }

    /// As the disk is when the power goes now.
    fn after_a_crash(&self) -> Self {
        let copy = Self::new();
        for (from, to) in [(self.files(), copy.files()), (self.saved(), copy.saved())] {
            for f in std::fs::read_dir(from).unwrap() {
                let f = f.unwrap();
                std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
            }
        }
        copy
    }

    fn has_saved(&self, ending: &str) -> bool {
        std::fs::read_dir(self.saved())
            .unwrap()
            .any(|f| f.unwrap().path().extension().is_some_and(|e| e == ending))
    }

    /// A session with one check slot and the torrent in it.
    async fn open(&self, r: &Release) -> (Arc<Session>, ManagedTorrentHandle, Arc<Disk>, Slot) {
        let session = session_with(&self.files(), |o| {
            o.concurrent_init_limit = Some(1);
            o.fastresume = true;
            o.disable_persistence_restore = true;
            o.persistence = Some(SessionPersistenceConfig::Json { folder: Some(self.saved()) });
        })
        .await;
        // Somebody else's check has the only slot.
        let slot = session.concurrent_initialize_semaphore.clone().acquire_owned().await.unwrap();
        let (handle, disk) = self.add(&session, r).await;
        start(&session, &handle).await;
        (session, handle, disk, slot)
    }

    /// The torrent in the session, to wait for its check.
    async fn add(
        &self,
        session: &Arc<Session>,
        r: &Release,
    ) -> (ManagedTorrentHandle, Arc<Disk>) {
        let disk = Arc::new(Disk::default());
        let handle = session
            .add_torrent(
                AddTorrent::from_bytes(r.torrent.clone()),
                Some(AddTorrentOptions {
                    output_folder: Some(self.files().to_str().unwrap().to_owned()),
                    overwrite: true,
                    paused: true,
                    defer_initial_check: true,
                    storage_factory: Some(DiskFactory(disk.clone()).boxed()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .into_handle()
            .unwrap();
        (handle, disk)
    }

    fn assert_whole(&self, r: &Release) {
        for name in NAMES {
            assert!(
                std::fs::read(self.files().join(name)).unwrap()
                    == std::fs::read(r.root.join(name)).unwrap(),
                "{name}"
            );
        }
    }
}

type Slot = tokio::sync::OwnedSemaphorePermit;

/// Starts it with what is known to be missing.
async fn start(session: &Arc<Session>, handle: &ManagedTorrentHandle) {
    assert!(handle.may_know_missing() && handle.download_before_check(false));
    session.unpause(handle).await.unwrap();
}

async fn is_live(handle: &ManagedTorrentHandle) {
    wait_for("the download has started", SOON, || handle.live().is_some()).await;
}

async fn peer(session: &Arc<Session>, handle: &ManagedTorrentHandle) -> FakePeer {
    FakePeer::connect(session.listen_addr().unwrap(), handle.info_hash()).await
}

/// A peer with every piece: gives what it is asked for until `enough` pieces came.
async fn feed(peer: &mut FakePeer, r: &Release, enough: usize) -> BTreeSet<usize> {
    let mut asked = BTreeSet::new();
    while asked.len() < enough {
        let Message::Request(req) = peer.next(SOON).await.unwrap() else {
            continue;
        };
        asked.insert(req.index as usize);
        peer.answer(&req, &r.data).await;
    }
    asked
}

/// Nothing more is asked for.
async fn is_quiet(peer: &mut FakePeer) {
    let end = tokio::time::Instant::now() + Duration::from_millis(400);
    while let Ok(Ok(m)) = tokio::time::timeout_at(end, peer.next(SOON)).await {
        assert!(!matches!(m, Message::Request(_)), "asked for more: {m:?}");
    }
}

fn set(pieces: impl IntoIterator<Item = usize>) -> BTreeSet<usize> {
    pieces.into_iter().collect()
}

fn unread(handle: &ManagedTorrentHandle) -> u64 {
    handle.stats().rest.map_or(0, |r| r.unread_bytes)
}

const P: u64 = PIECE as u64;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn known_missing_pieces_do_not_wait_for_the_check() {
    let r = release().await;
    let place = Place::new();
    // The first file is there (its piece 2 damaged), the second is not, the third is cut short:
    // it has all of piece 8 and a part of piece 9.
    place.put(&r, "a.bin", None);
    place.damage("a.bin", 2 * PIECE + 5);
    place.put(&r, "c.bin", Some(40_000));
    let missing = set([4, 5, 6, 7, 9, 10, 11, 12]);

    let (session, handle, disk, slot) = place.open(&r).await;
    is_live(&handle).await;
    assert!(place.has_saved("part") && !place.has_saved("bitv"));
    let rest = handle.stats().rest.unwrap();
    assert_eq!((rest.unread_bytes, rest.checking), (5 * P, false));
    assert_eq!(rest.missing_bytes, r.data.len() as u64 - 5 * P);
    assert!(disk.read.lock().is_empty());

    let mut watcher = peer(&session, &handle).await;
    let mut seed = peer(&session, &handle).await;
    seed.offer_all(PIECES).await;
    assert_eq!(feed(&mut seed, &r, missing.len()).await, missing);
    is_quiet(&mut seed).await;
    wait_for("the missing pieces are here", SOON, || {
        handle.stats().rest.is_some_and(|r| r.missing_bytes == 0)
    })
    .await;
    let stats = handle.stats();
    assert!(!stats.finished, "it may lack more than it knows");
    assert_eq!(stats.progress_bytes, r.data.len() as u64 - 5 * P);
    assert_eq!(handle.unread_files(), [4 * P, 0, P]);
    // Nothing that was there was touched, but for the pieces that lie in a missing file too.
    assert_eq!(*disk.written.lock(), missing);
    assert_eq!(*disk.read.lock(), missing, "read back for their hash");

    // Its turn has come, and it still has to have one of the slots.
    disk.read.lock().clear();
    assert!(handle.check_rest());
    assert!(!handle.check_rest(), "one at a time");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(handle.stats().rest.unwrap().checking);
    assert!(disk.read.lock().is_empty());
    drop(slot);

    // The damaged piece is asked for, the peers hear of the others.
    assert_eq!(feed(&mut seed, &r, 1).await, set([2]));
    let mut told = BTreeSet::new();
    while told.len() < PIECES {
        if let Message::Have(piece) = watcher.next(SOON).await.unwrap() {
            told.insert(piece as usize);
        }
    }
    wait_for("it is finished", SOON, || handle.stats().finished).await;
    assert_eq!(*disk.read.lock(), set([0, 1, 2, 3, 8]), "only what was not read before");
    assert!(handle.stats().rest.is_none() && handle.unread_files().is_empty());
    assert_eq!(handle.traffic_totals().2, r.data.len() as u64 - 4 * P, "not counted as downloaded");
    place.assert_whole(&r);
    session.stop().await;
    assert!(place.has_saved("bitv") && !place.has_saved("part"));
}

/// The power goes at the worst moments: what was not read is still not read after it, and what
/// was missing is still known to be, though the files have their full length by now.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crash_in_the_middle_loses_nothing() {
    let r = release().await;
    let place = Place::new();
    place.put(&r, "a.bin", None);
    place.put(&r, "c.bin", Some(40_000));
    let (session, handle, disk, slot) = place.open(&r).await;
    is_live(&handle).await;
    let at_the_start = place.after_a_crash();

    let mut seed = peer(&session, &handle).await;
    seed.offer_all(PIECES).await;
    feed(&mut seed, &r, 3).await;
    // The check has read two pieces of its five when the torrent is paused.
    wait_for("three pieces are here", SOON, || handle.stats().progress_bytes >= 3 * P).await;
    disk.reads.store(0, Ordering::SeqCst);
    disk.hold_after.store(2, Ordering::SeqCst);
    assert!(handle.check_rest());
    drop(slot);
    wait_for("two are read", SOON, || unread(&handle) == 3 * P).await;
    let pausing = tokio::spawn({
        let (session, handle) = (session.clone(), handle.clone());
        async move { session.pause(&handle).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    disk.hold_after.store(0, Ordering::SeqCst);
    pausing.await.unwrap().unwrap();
    assert_eq!(unread(&handle), 3 * P, "what was read after the pause does not count");
    let hns = handle.have_needed_selected().unwrap();
    wait_for("it is saved", SOON, || {
        let saved = std::fs::read(place.saved().join(format!("{:?}.part", handle.info_hash())));
        saved.is_ok_and(|s| s[8..10].iter().map(|b| b.count_ones()).sum::<u32>() == 5)
    })
    .await;
    let after_a_pause = place.after_a_crash();

    // Resumed, it goes on without a check slot and reads only what is left.
    session.unpause(&handle).await.unwrap();
    is_live(&handle).await;
    assert_eq!(handle.have_needed_selected().unwrap(), hns);
    disk.read.lock().clear();
    assert!(handle.check_rest());
    wait_for("all is read", SOON, || unread(&handle) == 0).await;
    assert_eq!(disk.read.lock().len(), 3);
    session.stop().await;

    for (crashed, known) in [(at_the_start, 0), (after_a_pause, 5)] {
        let (session, handle, disk, slot) = crashed.open(&r).await;
        is_live(&handle).await;
        // Two of the five the check had read, and the three downloaded: claimed, not trusted.
        let rest = handle.stats().rest.unwrap();
        let had = if known == 0 { 0 } else { 3 };
        assert_eq!(rest.unread_bytes, (5 + had) * P, "{known}");
        assert_eq!(rest.missing_bytes, r.data.len() as u64 - (5 + had) * P);
        assert!(disk.read.lock().is_empty());
        let mut seed = peer(&session, &handle).await;
        seed.offer_all(PIECES).await;
        let asked = feed(&mut seed, &r, 8 - had as usize).await;
        assert!(asked.is_disjoint(&set([0, 1, 2, 3, 8])), "{asked:?}");
        is_quiet(&mut seed).await;
        assert!(!handle.stats().finished);
        assert!(handle.check_rest());
        drop(slot);
        wait_for("it is finished", SOON, || handle.stats().finished).await;
        crashed.assert_whole(&r);
        session.stop().await;
        assert!(crashed.has_saved("bitv") && !crashed.has_saved("part"));
    }
}

/// An unfinished download after a restart: its saved progress says what is missing, and that is
/// enough to go on. The pieces it has are offered once a sample of them was read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn saved_progress_says_what_is_missing() {
    let r = release().await;
    for damaged in [false, true] {
        let place = Place::new();
        let (session, handle, _, slot) = place.open(&r).await;
        is_live(&handle).await;
        assert!(handle.stats().rest.is_none(), "nothing is there, nothing to read");
        let mut seed = peer(&session, &handle).await;
        seed.offer_all(PIECES).await;
        let had = feed(&mut seed, &r, 5).await;
        wait_for("five are here", SOON, || handle.stats().progress_bytes >= 5 * P).await;
        session.stop().await;
        drop((session, handle, slot));

        // Other files under the same names since: the first is right, the others are not.
        if damaged {
            assert!(had.contains(&4), "a piece in two files: {had:?}");
            for name in NAMES {
                let len = std::fs::metadata(r.root.join(name)).unwrap().len();
                std::fs::write(place.files().join(name), vec![1; len as usize]).unwrap();
            }
            place.put(&r, "a.bin", None);
        }
        let (session, handle, disk, slot) = place.open(&r).await;
        is_live(&handle).await;
        assert!(place.has_saved("bitv") && !place.has_saved("part"));
        let rest = handle.stats().rest.unwrap();
        assert!(rest.sample && rest.unread_bytes == 5 * P);
        assert!(disk.read.lock().is_empty());
        assert!(handle.check_rest());
        drop(slot);
        if damaged {
            // Everything the saved progress said is forgotten, so what it called missing was
            // read before it is downloaded over.
            wait_for("all is read", SOON, || unread(&handle) == 0).await;
            assert_eq!(handle.have_needed_selected().unwrap().have_bytes, 4 * P);
            let mut seed = peer(&session, &handle).await;
            seed.offer_all(PIECES).await;
            assert_eq!(feed(&mut seed, &r, 9).await, set(4..PIECES));
        } else {
            wait_for("the sample is read", SOON, || unread(&handle) == 0).await;
            assert!(disk.read.lock().is_subset(&had));
            let mut seed = peer(&session, &handle).await;
            seed.offer_all(PIECES).await;
            assert_eq!(feed(&mut seed, &r, 8).await, &set(0..PIECES) - &had);
        }
        wait_for("it is finished", SOON, || handle.stats().finished).await;
        place.assert_whole(&r);
        session.stop().await;
    }
}

/// With a check slot to have, the usual check begins: a sample when there is saved progress. Only
/// when all of it would be read do the pieces known to be missing go first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_a_slot_only_a_full_check_is_put_off() {
    let r = release().await;
    let place = Place::new();
    place.put(&r, "a.bin", None);
    let (session, handle, _, slot) = place.open(&r).await;
    is_live(&handle).await;
    assert!(handle.check_rest());
    drop(slot);
    wait_for("the rest is read", SOON, || unread(&handle) == 0).await;
    session.delete(handle.info_hash().into(), false).await.unwrap();
    // As the session saves it, and one with a wrong file since.
    let saved = place.saved().join(format!("{:?}.bitv", handle.info_hash()));
    std::fs::write(&saved, [0b1111_0000, 0]).unwrap();
    let damaged = place.after_a_crash();
    std::fs::write(damaged.files().join("a.bin"), vec![1; 65636]).unwrap();
    std::fs::remove_file(damaged.files().join("c.bin")).unwrap();

    let (handle, disk) = place.add(&session, &r).await;
    assert!(handle.download_before_check(true));
    session.unpause(&handle).await.unwrap();
    is_live(&handle).await;
    assert!(handle.stats().rest.is_none(), "the sample was read");
    assert_eq!(handle.stats().progress_bytes, 4 * P);
    assert!(disk.read.lock().is_subset(&set(0..4)));
    session.stop().await;

    let (session, handle, _, slot) = damaged.open(&r).await;
    is_live(&handle).await;
    session.pause(&handle).await.unwrap();
    session.delete(handle.info_hash().into(), false).await.unwrap();
    drop(slot);
    let saved = damaged.saved().join(format!("{:?}.bitv", handle.info_hash()));
    std::fs::write(&saved, [0b1111_0000, 0]).unwrap();
    std::fs::remove_file(damaged.files().join("c.bin")).unwrap();
    let (handle, _) = damaged.add(&session, &r).await;
    assert!(handle.download_before_check(true));
    session.unpause(&handle).await.unwrap();
    is_live(&handle).await;
    let rest = handle.stats().rest.unwrap();
    assert!(!rest.sample, "the saved progress is wrong");
    // The files that are there are to be read, the third is known not to be.
    assert_eq!((rest.unread_bytes, rest.missing_bytes), (7 * P, r.data.len() as u64 - 7 * P));
    assert!(damaged.has_saved("part") && !damaged.has_saved("bitv"));
    session.stop().await;

    // Every piece is to be read when somebody wants that.
    let (session, handle, _, _slot) = damaged.open(&r).await;
    is_live(&handle).await;
    session.delete(handle.info_hash().into(), false).await.unwrap();
    let (handle, _) = damaged.add(&session, &r).await;
    handle.check_all_first();
    assert!(!handle.may_know_missing() && !handle.download_before_check(true));
    session.stop().await;
}

/// A file of the right length proves nothing: preallocated and sparse ones are full of zeros.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_of_full_length_is_read_whatever_is_in_it() {
    let r = release().await;
    let place = Place::new();
    std::fs::File::create(place.files().join("b.bin")).unwrap().set_len(49152).unwrap();
    let (session, handle, _, slot) = place.open(&r).await;
    is_live(&handle).await;
    assert_eq!(unread(&handle), 2 * P, "the pieces 5 and 6 lie in it alone");
    let mut seed = peer(&session, &handle).await;
    seed.offer_all(PIECES).await;
    feed(&mut seed, &r, PIECES - 2).await;
    is_quiet(&mut seed).await;
    assert!(handle.check_rest());
    drop(slot);
    assert_eq!(feed(&mut seed, &r, 2).await, set([5, 6]));
    wait_for("it is finished", SOON, || handle.stats().finished).await;
    place.assert_whole(&r);
    session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn other_files_are_chosen_while_the_rest_waits() {
    let r = release().await;
    let place = Place::new();
    place.put(&r, "a.bin", None);
    let (session, handle, _, slot) = place.open(&r).await;
    is_live(&handle).await;
    // Only the file that is there: nothing to download, and nothing known of it.
    session.update_only_files(&handle, &[0].into()).await.unwrap();
    let mut seed = peer(&session, &handle).await;
    seed.offer_all(PIECES).await;
    // The last piece of the file lies in the second one as well.
    feed(&mut seed, &r, 1).await;
    is_quiet(&mut seed).await;
    assert!(!handle.stats().finished);
    assert_eq!(unread(&handle), 4 * P);
    // Only a file that is not: the unread one is left out, and still not known.
    session.update_only_files(&handle, &[1].into()).await.unwrap();
    assert_eq!(feed(&mut seed, &r, 3).await, set([5, 6, 7]));
    wait_for("the chosen file is here", SOON, || {
        handle.stats().rest.is_some_and(|r| r.missing_bytes == 0)
    })
    .await;
    assert!(!handle.stats().finished);
    assert!(handle.check_rest());
    drop(slot);
    wait_for("it is finished", SOON, || handle.stats().finished).await;
    assert_eq!(handle.have_needed_selected().unwrap().have_bytes, 8 * P);
    session.stop().await;
}

/// A drive that went away is not a disk without the files.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_drive_that_is_gone_makes_nothing_missing() {
    let r = release().await;
    let place = Place::new();
    place.put(&r, "a.bin", None);
    let (session, handle, disk, slot) = place.open(&r).await;
    is_live(&handle).await;
    disk.gone.store(true, Ordering::SeqCst);
    assert!(handle.check_rest());
    drop(slot);
    wait_for("it stops with an error", SOON, || {
        matches!(handle.stats().state, TorrentStatsState::Error)
    })
    .await;
    assert!(handle.stats().error.unwrap().contains("the drive is gone"));
    session.stop().await;
    assert!(place.has_saved("part"), "not read is still not read");

    // Gone at the start: nothing can be said to be missing, so it waits for the usual check. So
    // does one whose files are all there, until other files are chosen.
    let place = Place::new();
    place.put(&r, "a.bin", None);
    let session = session_with(&place.files(), |o| o.concurrent_init_limit = Some(1)).await;
    let _slot = session.concurrent_initialize_semaphore.clone().acquire_owned().await.unwrap();
    let disk = Arc::new(Disk::default());
    disk.gone.store(true, Ordering::SeqCst);
    let options = AddTorrentOptions {
        output_folder: Some(place.files().to_str().unwrap().to_owned()),
        overwrite: true,
        paused: true,
        defer_initial_check: true,
        only_files: Some(vec![0]),
        storage_factory: Some(DiskFactory(disk.clone()).boxed()),
        ..Default::default()
    };
    let added = session.add_torrent(AddTorrent::from_bytes(r.torrent.clone()), Some(options)).await;
    let handle = added.unwrap().into_handle().unwrap();
    place.put(&r, "b.bin", None);
    let nothing_known = || {
        let checking = handle.is_checking() || handle.looks_for_missing();
        !checking && handle.is_paused() && !handle.may_know_missing()
    };
    start(&session, &handle).await;
    wait_for("it waits for its check again", SOON, nothing_known).await;
    assert_eq!(handle.stats().check.map(|c| c.phase), Some(CheckPhase::Waiting));
    assert!(!handle.download_before_check(false) && !handle.trusts_saved_pieces());
    disk.gone.store(false, Ordering::SeqCst);
    session.update_only_files(&handle, &[0, 1].into()).await.unwrap();
    // The last piece of the second file lies in the third one, which is not there.
    start(&session, &handle).await;
    is_live(&handle).await;
    assert!(disk.read.lock().is_empty());
    assert_eq!(unread(&handle), 7 * P);
    session.stop().await;
}

/// v2 and hybrid torrents with padding, from another session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_format_downloads_before_its_check() {
    for format in [TorrentFormat::V1, TorrentFormat::V2, TorrentFormat::Hybrid] {
        let seed_dir = tempfile::tempdir().unwrap();
        let (seeding, _handle, torrent, root) = super::v2::seed(seed_dir.path(), format).await;
        let place = Place::new();
        std::fs::create_dir(place.files().join("sub")).unwrap();
        std::fs::copy(root.join("a.bin"), place.files().join("a.bin")).unwrap();
        let c = std::fs::read(root.join("sub/c.bin")).unwrap();
        std::fs::write(place.files().join("sub/c.bin"), &c[..35_000]).unwrap();
        let session = session_with(&place.files(), |o| o.concurrent_init_limit = Some(1)).await;
        let slot = session.concurrent_initialize_semaphore.clone().acquire_owned().await.unwrap();
        let options = AddTorrentOptions {
            output_folder: Some(place.files().to_str().unwrap().to_owned()),
            initial_peers: Some(vec![seeding.listen_addr().unwrap()]),
            overwrite: true,
            paused: true,
            defer_initial_check: true,
            ..Default::default()
        };
        let added = session
            .add_torrent(AddTorrent::from_bytes(torrent.as_bytes().unwrap()), Some(options))
            .await;
        let handle = added.unwrap().into_handle().unwrap();
        start(&session, &handle).await;
        wait_for(&format!("{format:?}: the missing pieces are here"), SOON, || {
            handle.stats().rest.is_some_and(|r| r.missing_bytes == 0 && r.unread_bytes > 0)
        })
        .await;
        let b = std::fs::read(place.files().join("sub/b.bin")).unwrap();
        assert!(b == std::fs::read(root.join("sub/b.bin")).unwrap(), "{format:?}");
        assert!(!handle.stats().finished);
        assert!(handle.check_rest());
        drop(slot);
        wait_for(&format!("{format:?}: it is finished"), SOON, || handle.stats().finished).await;
        super::v2::assert_same_files(&root, &place.files());
        // Two pieces of a.bin were there, and where the files start with a piece one of c.bin.
        assert!(handle.traffic_totals().2 <= handle.stats().total_bytes - 2 * 32768, "{format:?}");
        session.stop().await;
        seeding.stop().await;
    }
}
