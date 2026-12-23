//! Issue #32: a download with some of its files on the disk and others not, from the line of
//! checks to the end, with the program's own storage, real files and a peer on the loopback.

use librqbit::{ListenerMode, ListenerOptions};

use super::{
    check_queue::tests::{
        PIECE, listed_real, noise, put_file, put_file_as, session_with_slots, state, stop,
        tick,
    },
    *,
};
use crate::status::{FileCheck, RestRow};

mod chosen;
mod complete;
mod dropped;
mod endings;
mod names;

type Files = Vec<(&'static str, Vec<u8>)>;

const P: u64 = PIECE as u64;

/// a.bin in the pieces 0 to 3, b/b.bin in 4 to 6, c.bin in 7 to 9; `salt` tells releases apart.
fn files(salt: u64) -> Files {
    vec![
        ("a.bin", noise(salt + 1, 4 * PIECE)),
        ("b/b.bin", noise(salt + 2, 3 * PIECE)),
        ("c.bin", noise(salt + 3, 3 * PIECE)),
    ]
}

const PIECES: u64 = 10;

struct Bench {
    engine: Engine,
    sessions: Sessions,
    root: PathBuf,
    /// Keep serving until the end.
    seeders: Vec<Arc<Session>>,
}

impl Bench {
    /// Intake's session with `slots` for the files of so many torrents to be read at once, and a
    /// line of one check.
    async fn new(root: &Path, slots: usize) -> Self {
        let engine = offline(root);
        let sessions = Sessions {
            air: None,
            intake: Some(session_with_slots(root, "session-intake", slots).await),
        };
        let sh = &engine.shared;
        sh.view.lock().sessions = sessions.clone();
        {
            let mut store = sh.store.lock();
            store.settings.behaviour.max_checking = 1;
            store.settings.max_active_downloads = 10;
            store.settings.incomplete_ext = true;
        }
        Self { engine, sessions, root: root.to_owned(), seeders: Vec::new() }
    }

    fn sh(&self) -> &Arc<Shared> {
        &self.engine.shared
    }

    /// The only place in the line goes to a check that does not end until `free_place`.
    fn take_place(&self) {
        let bytes = b"d4:infod6:lengthi4e4:name1:x12:piece lengthi16384e6:pieces20:\
                      aaaaaaaaaaaaaaaaaaaaee"
            .to_vec();
        let check = librqbit::ReadOnlyCheck::new(
            bytes.into(),
            librqbit::NameRules::Utf8,
            |_, _| None,
        );
        let job = relocate::Verifying { check: check.unwrap(), files: Vec::new() };
        self.sh().verifying.lock().insert("somebody else's".into(), Arc::new(job));
    }

    fn free_place(&self) {
        self.sh().verifying.lock().clear();
    }

    /// A peer with all of the torrent.
    async fn seeder(&mut self, seed: &Seed, files: &Files) -> SocketAddr {
        let folder = self.root.join("seeders").join(&seed.name);
        for (rel, data) in files {
            let path = folder.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, data).unwrap();
        }
        let options = SessionOptions {
            dht: None,
            disable_trackers: true,
            disable_local_service_discovery: true,
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpOnly,
                listen_addr: (Ipv4Addr::LOCALHOST, 0).into(),
                ipv4_only: true,
                ..Default::default()
            }),
            ipv4_only: true,
            ..Default::default()
        };
        let session = Session::new_with_opts(folder.clone(), options).await.unwrap();
        let torrent = std::fs::read(&seed.torrent_file).unwrap();
        let handle = session
            .add_torrent(
                AddTorrent::from_bytes(torrent),
                Some(AddTorrentOptions {
                    overwrite: true,
                    output_folder: Some(folder.to_str().unwrap().to_owned()),
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
            .into_handle()
            .unwrap();
        handle.wait_until_completed().await.unwrap();
        let addr = session.listen_addr().unwrap();
        self.seeders.push(session);
        addr
    }

    async fn attach(&self, seed: &Seed, peers: Vec<SocketAddr>) {
        let sh = self.sh();
        let _guard = sh.op_lock.lock().await;
        let seed = sh.seed(&seed.info_hash).unwrap();
        sh.attach(self.sessions.get(Kind::Intake).unwrap(), &seed, peers, false).await;
    }

    /// Into its session again, as it was, with a peer (no tracker names one here).
    async fn meet(&self, seed: &Seed, peer: SocketAddr) {
        let id = TorrentIdOrHash::Hash(self.handle(seed).info_hash());
        let session = self.sessions.get(Kind::Intake).unwrap();
        session.forget_keep_fastresume(id).await.unwrap();
        self.attach(seed, vec![peer]).await;
    }

    async fn tick(&self) {
        tick(&self.engine, &self.sessions).await;
        self.sh().sync_disk_names(self.sessions.get(Kind::Intake));
    }

    async fn until(&self, what: &str, done: impl Fn() -> bool) {
        for _ in 0..1000 {
            self.tick().await;
            if done() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.sh().publish();
        let rows = self.engine.snapshot();
        let rows = rows.torrents.iter().map(|r| (&r.name, &r.state, r.progress_bytes, r.rest));
        panic!("not in time: {what}; {:?} {:?}", rows.collect::<Vec<_>>(), self.engine.events());
    }

    fn handle(&self, seed: &Seed) -> Arc<ManagedTorrent> {
        torrent_handle(self.sessions.get(Kind::Intake), &seed.info_hash).unwrap()
    }

    fn row(&self, seed: &Seed) -> TorrentRow {
        self.sh().publish();
        let snap = self.engine.snapshot();
        snap.torrents.iter().find(|r| r.info_hash == seed.info_hash).unwrap().clone()
    }

    fn missing(&self, seed: &Seed) -> Option<u64> {
        self.handle(seed).stats().rest.map(|r| r.missing_bytes)
    }

    fn checks(&self, seed: &Seed) -> Vec<Option<FileCheck>> {
        self.engine.files(&seed.info_hash).unwrap().iter().map(|f| f.check).collect()
    }

    /// The names in the download's folder.
    fn names(&self, seed: &Seed) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap() {
                let path = f.unwrap().path();
                if path.is_dir() {
                    walk(&path, root, out);
                } else {
                    let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                    out.push(rel.replace('\\', "/"));
                }
            }
        }
        let folder = self.sh().seed(&seed.info_hash).unwrap().folder;
        let mut names = Vec::new();
        walk(&folder, &folder, &mut names);
        names.sort();
        names
    }

    /// Its files get these names, by the next look at them, and keep them.
    async fn named(&self, seed: &Seed, names: &[&str]) {
        self.until(&format!("the files are {names:?}"), || self.names(seed) == names).await;
        self.tick().await;
        assert_eq!(self.names(seed), names);
    }

    fn told(&self, kind: EventKind) -> usize {
        self.engine.events().iter().filter(|e| e.kind == kind).count()
    }

    /// What it downloaded in all; the list counts it at each tick.
    async fn downloaded(&self, seed: &Seed) -> u64 {
        self.tick().await;
        self.sh().seed(&seed.info_hash).unwrap().downloaded_total
    }

    fn assert_whole(&self, seed: &Seed, files: &Files) {
        let folder = self.sh().seed(&seed.info_hash).unwrap().folder;
        for (rel, data) in files {
            assert!(read(&folder, rel) == *data, "{rel}");
        }
    }

    fn saved(&self, seed: &Seed, ending: &str) -> bool {
        let id = Id20::from_str(&seed.info_hash).unwrap();
        self.root.join("state/session-intake").join(format!("{id:?}.{ending}")).exists()
    }

    async fn stop(self) {
        stop(&self.sessions).await;
        for s in self.seeders {
            s.stop().await;
        }
    }
}

/// The file under the name it has now: a finished one keeps the ending of an unfinished one until
/// the next look at the names. That look may rename it between the two steps here, so they are
/// taken again for a while.
fn read(folder: &Path, rel: &str) -> Vec<u8> {
    let endings = crate::disk::Endings::default().then(".part");
    let names = crate::disk::names_of(&folder.join(rel), &endings);
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(data) = names.iter().find_map(|p| std::fs::read(p).ok()) {
            return data;
        }
        assert!(Instant::now() < until, "no {rel}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The issue's own case: with every place in the line taken, a download that lacks a file and a
/// part of another gets those at once. What was there is neither told to anybody nor written
/// over, keeps its names, and the download is not done, until its own check comes: then only
/// that is read, and a piece that turns out damaged is downloaded.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_missing_comes_while_the_rest_waits_for_its_check() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path(), 1).await;
    let made = files(0);
    let seed = listed_real(&b.engine, &b.root, "Set", &made, 1).await;
    let peer = b.seeder(&seed, &made).await;
    let mut damaged = made[0].1.clone();
    damaged[2 * PIECE + 7] ^= 0xFF;
    put_file(&b.engine, &seed, "a.bin", &damaged);
    put_file(&b.engine, &seed, "c.bin", &made[2].1[..PIECE + 100]);
    b.take_place();
    b.attach(&seed, vec![peer]).await;
    // It counts as asked for until its check is over, not only until it runs.
    b.sh().check_soon(&seed.info_hash);

    b.until("what is missing is here", || b.missing(&seed) == Some(0)).await;
    let row = b.row(&seed);
    assert_eq!(row.state, SeedState::CheckWaiting, "nothing to download: only its check is left");
    assert_eq!(row.rest, Some(RestRow { bytes: 5 * P, fraction: None }));
    assert_eq!((row.progress_bytes, row.finished), ((PIECES - 5) * P, false));
    assert!(row.check.is_none());
    use FileCheck::Waiting;
    assert_eq!(b.checks(&seed), [Some(Waiting), None, Some(Waiting)]);
    b.named(&seed, &["a.bin", "b/b.bin", "c.bin"]).await; // as they were, and a whole one
    let folder = b.sh().seed(&seed.info_hash).unwrap().folder;
    assert!(std::fs::read(folder.join("a.bin")).unwrap() == damaged);
    let record = b.sh().seed(&seed.info_hash).unwrap();
    assert!(record.finished_unix.is_none() && !record.move_due);
    assert!(!b.sh().verified.lock().contains_key(&seed.info_hash));
    assert!(b.sh().check_first.lock().contains(&seed.info_hash));
    assert_eq!((b.told(EventKind::CheckDone), b.told(EventKind::DownloadDone)), (0, 0));

    b.free_place();
    b.until("it is finished", || b.row(&seed).finished).await;
    let row = b.row(&seed);
    assert_eq!((row.state, row.rest), (SeedState::Seeding, None));
    assert_eq!(b.checks(&seed), [None; 3]);
    b.assert_whole(&seed, &made);
    b.named(&seed, &["a.bin", "b/b.bin", "c.bin"]).await;
    assert_eq!((b.told(EventKind::CheckDone), b.told(EventKind::DownloadDone)), (1, 1));
    // The damaged piece, and those on no disk: nothing that was there came again.
    assert_eq!(b.downloaded(&seed).await, (PIECES - 4) * P);
    assert!(b.sh().verified.lock().contains_key(&seed.info_hash));
    assert!(!b.sh().check_first.lock().contains(&seed.info_hash));
    b.stop().await;
}

/// The checks of the rest go through the line like any other: no more at once than the owner
/// lets, the shorter first, the one asked for before them, and a paused one leaves its place.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_rest_is_checked_in_its_turn() {
    let dir = tempfile::tempdir().unwrap();
    // No slot in the session: a check once started stays under way.
    let b = Bench::new(dir.path(), 0).await;
    let with = |salt, pieces| -> Files {
        vec![("a.bin", noise(salt, pieces * PIECE)), ("b.bin", noise(salt + 1, PIECE))]
    };
    let made = [with(1, 9), with(3, 2), with(5, 4), with(7, 1)];
    let mut seeds = Vec::new();
    for (i, (name, files)) in ["big", "small", "middle", "whole"].iter().zip(&made).enumerate() {
        let seed = listed_real(&b.engine, &b.root, name, files, i as u32 + 1).await;
        put_file(&b.engine, &seed, "a.bin", &files[0].1);
        if *name == "whole" {
            put_file(&b.engine, &seed, "b.bin", &files[1].1);
        }
        seeds.push(seed);
    }
    let [big, small, middle, whole] = &seeds[..] else { unreachable!() };
    b.take_place();
    for seed in &seeds {
        b.attach(seed, Vec::new()).await;
    }
    b.tick().await;
    let checking = |seed: &Seed| {
        b.handle(seed).stats().rest.is_some_and(|r| r.checking) || b.handle(seed).is_checking()
    };
    let all = || seeds.iter().filter(|s| checking(s)).map(|s| s.name.as_str()).collect::<Vec<_>>();
    for seed in [big, small, middle] {
        assert_eq!(state(&b.engine, seed), SeedState::Downloading, "{}", seed.name);
    }
    assert_eq!(state(&b.engine, whole), SeedState::CheckWaiting, "nothing of it is missing");
    assert!(all().is_empty());
    b.tick().await;
    assert!(all().is_empty(), "the only place is taken");
    // Checked whole before in this run, and not looked at since it runs again.
    b.sh().verified.lock().insert(big.info_hash.clone(), big.folder.clone());
    b.sh().reconcile(Kind::Intake, b.sessions.get(Kind::Intake)).await;
    assert!(all().is_empty(), "what is to be read takes a place, whatever was known before");

    b.free_place();
    b.tick().await;
    assert_eq!(all(), ["small"], "as short as the whole one, and before it in the queue");
    b.tick().await;
    assert_eq!(all(), ["small"], "it takes a place in the line");
    assert_eq!(state(&b.engine, small), SeedState::Downloading);
    let rest = b.row(small).rest.unwrap();
    assert_eq!((rest.bytes, rest.fraction), (2 * P, Some(0.0)));

    // Paused, it leaves its place; the owner asks for the longest one.
    b.engine.check_first(vec![big.info_hash.clone()]).await.unwrap();
    b.engine.set_paused(&small.info_hash, true).await.unwrap();
    b.tick().await;
    assert_eq!(all(), ["big"]);
    let row = b.row(small);
    assert_eq!((row.state, row.rest.unwrap().fraction), (SeedState::Paused, None));
    // Resumed, it goes on at once, and its rest waits again.
    b.engine.set_paused(&small.info_hash, false).await.unwrap();
    b.tick().await;
    assert_eq!(state(&b.engine, small), SeedState::Downloading);
    assert_eq!(all(), ["big"]);

    b.sh().store.lock().settings.behaviour.max_checking = 3;
    b.tick().await;
    let mut now = all();
    now.sort_unstable();
    assert_eq!(now, ["big", "small", "whole"], "the shorter ones first");
    // Removed in the middle of its check, it leaves its place and its saved pieces go.
    assert!(b.saved(big, "part"));
    b.engine.remove(&big.info_hash, false).await.unwrap();
    assert!(!b.saved(big, "part") && !b.saved(big, "bitv"));
    let folder = b.root.join("in").join("big");
    assert!(std::fs::read(folder.join("a.bin")).unwrap() == made[0][0].1, "its files stay");
    seeds.retain(|s| s.name != "big");
    b.tick().await;
    let mut now: Vec<_> = seeds.iter().filter(|s| {
        b.handle(s).stats().rest.is_some_and(|r| r.checking) || b.handle(s).is_checking()
    }).map(|s| s.name.as_str()).collect();
    now.sort_unstable();
    assert_eq!(now, ["middle", "small", "whole"]);
    b.stop().await;
}

/// The program stops without a word in the middle, and starts over the disk as it is then: what
/// was missing goes on, though its files have their full length by now, what was not read is
/// still not read, and what was read or downloaded needs a sample only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_goes_on_after_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let made = files(10);
    let first = dir.path().join("first");
    std::fs::create_dir(&first).unwrap();
    let b = Bench::new(&first, 1).await;
    let seed = listed_real(&b.engine, &b.root, "Set", &made, 1).await;
    put_file(&b.engine, &seed, "a.bin", &made[0].1);
    put_file(&b.engine, &seed, "c.bin", &made[2].1[..PIECE + 100]);
    b.take_place();
    b.attach(&seed, Vec::new()).await;
    b.until("it runs", || b.missing(&seed) == Some(5 * P)).await;
    assert!(b.saved(&seed, "part") && !b.saved(&seed, "bitv"));
    let c = b.sh().seed(&seed.info_hash).unwrap().folder.join("c.bin");
    assert_eq!(std::fs::metadata(&c).unwrap().len(), 3 * P, "it has its length already");

    // Nobody says goodbye: a copy of the disk is all that is left.
    let second = dir.path().join("second");
    let copied = |from: &str| {
        let (from, to) = (first.join(from), second.join(from));
        std::fs::create_dir_all(&to).unwrap();
        for f in std::fs::read_dir(from).unwrap() {
            let f = f.unwrap();
            if f.path().is_file() {
                std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
            }
        }
    };
    copied("state/session-intake");
    copied("in/Set");
    b.stop().await;

    let mut b = Bench::new(&second, 1).await;
    let seed = listed_real(&b.engine, &b.root, "Set", &made, 1).await;
    let peer = b.seeder(&seed, &made).await;
    b.take_place();
    b.attach(&seed, vec![peer]).await;
    b.until("what is missing is here", || b.missing(&seed) == Some(0)).await;
    b.tick().await;
    assert_eq!(b.row(&seed).rest.unwrap().bytes, 5 * P);
    assert_eq!(b.downloaded(&seed).await, 5 * P);
    b.free_place();
    b.until("it is finished", || b.row(&seed).finished).await;
    b.assert_whole(&seed, &made);
    b.until("a plain bitfield is saved", || b.saved(&seed, "bitv") && !b.saved(&seed, "part"))
        .await;
    b.stop().await;
}

/// An unfinished download at a start of the program, the reporter's case: its saved progress
/// says what it lacks, and it goes on with that while the only place reads another torrent.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unfinished_download_goes_on_at_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path(), 1).await;
    let made = files(20);
    let seed = listed_real(&b.engine, &b.root, "Set", &made, 1).await;
    let peer = b.seeder(&seed, &made).await;
    // Pieces 0, 1 and 5 came the last time; the files have their full length.
    let mut a = vec![0; 4 * PIECE];
    a[..2 * PIECE].copy_from_slice(&made[0].1[..2 * PIECE]);
    let mut second = vec![0; 3 * PIECE];
    second[PIECE..2 * PIECE].copy_from_slice(&made[1].1[PIECE..2 * PIECE]);
    let ending = crate::disk::INCOMPLETE_EXT;
    put_file_as(&b.engine, &seed, "a.bin", ending, &a);
    put_file_as(&b.engine, &seed, "b/b.bin", ending, &second);
    put_file_as(&b.engine, &seed, "c.bin", ending, &[0; 3 * PIECE]);
    let id = Id20::from_str(&seed.info_hash).unwrap();
    let saved = b.root.join("state/session-intake").join(format!("{id:?}.bitv"));
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(&saved, [0b1100_0100, 0]).unwrap();

    b.take_place();
    b.attach(&seed, vec![peer]).await;
    b.until("what is missing is here", || b.missing(&seed) == Some(0)).await;
    let row = b.row(&seed);
    assert_eq!((row.state, row.finished), (SeedState::CheckWaiting, false));
    assert_eq!(row.rest.unwrap().bytes, 3 * P);
    // Two are not known whole.
    b.named(&seed, &["a.bin.!qB", "b/b.bin.!qB", "c.bin"]).await;
    b.free_place();
    b.until("it is finished", || b.row(&seed).finished).await;
    b.assert_whole(&seed, &made);
    b.named(&seed, &["a.bin", "b/b.bin", "c.bin"]).await;
    assert_eq!(b.downloaded(&seed).await, (PIECES - 3) * P);
    b.stop().await;
}

/// Asked to check it again, the program reads all of it before it downloads anything, first in
/// the line; one that is to stop after its check does not download either; one whose files are
/// all there waits for its check like any other.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn some_wait_for_their_whole_check() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path(), 1).await;
    let made = [files(30), files(40), files(50)];
    let mut seeds = Vec::new();
    for (i, (name, files)) in ["again", "stops", "whole"].iter().zip(&made).enumerate() {
        let seed = listed_real(&b.engine, &b.root, name, files, i as u32 + 1).await;
        put_file(&b.engine, &seed, "a.bin", &files[0].1);
        put_file(&b.engine, &seed, "c.bin", &files[2].1);
        seeds.push(seed);
    }
    let [again, stops, whole] = &seeds[..] else { unreachable!() };
    put_file(&b.engine, whole, "b/b.bin", &made[2][1].1);
    b.sh().store.lock().find_mut(&stops.info_hash).unwrap().stop_when_checked = true;
    b.take_place();
    let peer = b.seeder(again, &made[0]).await;
    for seed in &seeds {
        b.attach(seed, vec![peer]).await;
    }
    b.tick().await;
    assert_eq!(state(&b.engine, again), SeedState::Downloading);
    assert_eq!(state(&b.engine, stops), SeedState::CheckWaiting);
    assert_eq!(state(&b.engine, whole), SeedState::CheckWaiting);

    b.engine.recheck(&again.info_hash).await.unwrap();
    assert!(!b.saved(again, "part") && !b.saved(again, "bitv"));
    for _ in 0..3 {
        b.tick().await;
        assert_eq!(state(&b.engine, again), SeedState::CheckWaiting);
        assert!(!b.handle(again).is_checking());
    }
    b.free_place();
    b.until("the check of the first is over", || {
        b.handle(again).live().is_some() && b.row(again).rest.is_none()
    })
    .await;
    // What it lacks may have come by now.
    assert!(b.row(again).progress_bytes >= 7 * P);
    b.until("all are checked", || {
        let done = |s: &Seed| b.handle(s).stats().progress_bytes;
        done(stops) == 7 * P && done(whole) == PIECES * P
    })
    .await;
    b.tick().await;
    assert_eq!(state(&b.engine, stops), SeedState::Paused);
    assert_eq!(b.names(stops).len(), 3, "sized as after any check");
    b.stop().await;
}

/// The owner changes his mind while the rest waits: other files are chosen, and the download
/// goes to another folder. What waits still waits there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_is_moved_and_other_files_are_chosen_meanwhile() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path(), 1).await;
    let made = files(60);
    let seed = listed_real(&b.engine, &b.root, "Set", &made, 1).await;
    let peer = b.seeder(&seed, &made).await;
    put_file(&b.engine, &seed, "a.bin", &made[0].1);
    b.take_place();
    b.attach(&seed, Vec::new()).await;
    b.until("it runs", || b.missing(&seed) == Some(6 * P)).await;

    // Only the file that is there: nothing to download, and nobody knows if it is whole.
    let index = |rel: &str| {
        let meta = b.sh().metadata.lock().get(&seed.info_hash).cloned().unwrap();
        meta.files.iter().find(|f| f.path.join("/") == rel).unwrap().index
    };
    b.engine.set_only_files(&seed.info_hash, vec![index("a.bin")]).await.unwrap();
    b.tick().await;
    let row = b.row(&seed);
    assert_eq!((row.state, row.finished, row.progress_bytes), (SeedState::CheckWaiting, false, 0));
    assert!(b.sh().seed(&seed.info_hash).unwrap().finished_unix.is_none());
    b.engine
        .set_only_files(&seed.info_hash, vec![index("a.bin"), index("b/b.bin")])
        .await
        .unwrap();
    b.tick().await;
    assert_eq!(b.missing(&seed), Some(3 * P));

    let there = b.root.join("elsewhere");
    b.engine.move_storage(&seed.info_hash, there.clone()).await.unwrap();
    b.until("it is there", || {
        !b.sh().moving.lock().contains_key(&seed.info_hash)
            && b.sh().seed(&seed.info_hash).unwrap().folder.starts_with(&there)
            && torrent_handle(b.sessions.get(Kind::Intake), &seed.info_hash).is_some()
    })
    .await;
    b.until("it runs there", || b.missing(&seed) == Some(3 * P)).await;
    assert_eq!(b.row(&seed).rest.unwrap().bytes, 4 * P);
    b.meet(&seed, peer).await;
    b.free_place();
    b.until("it is finished", || b.row(&seed).finished).await;
    let folder = b.sh().seed(&seed.info_hash).unwrap().folder;
    for (rel, data) in &made[..2] {
        assert!(read(&folder, rel) == *data, "{rel}");
    }
    b.stop().await;
}

/// Files that go away while the rest waits: one nothing was downloaded into is downloaded; one
/// with downloaded pieces stops the download with a word about it, as a folder that cannot be
/// opened does. Nothing of either is taken for missing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_that_go_away_meanwhile() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path(), 1).await;
    let made = [files(70), files(80), files(90)];
    let mut seeds = Vec::new();
    for (i, (name, files)) in ["untouched", "touched", "unplugged"].iter().zip(&made).enumerate() {
        let seed = listed_real(&b.engine, &b.root, name, files, i as u32 + 1).await;
        put_file(&b.engine, &seed, "a.bin", &files[0].1);
        put_file(&b.engine, &seed, "c.bin", &files[2].1[..PIECE + 100]);
        let peer = b.seeder(&seed, files).await;
        seeds.push((seed, peer));
    }
    let [(untouched, _), (touched, _), (unplugged, _)] = &seeds[..] else { unreachable!() };
    // One is on a drive mounted on its folder.
    let drive = b.root.join("drive");
    std::fs::rename(&unplugged.folder, &drive).unwrap();
    link(&unplugged.folder, &drive);
    b.take_place();
    for (seed, peer) in &seeds {
        b.attach(seed, vec![*peer]).await;
    }
    b.until("what is missing is here", || {
        seeds.iter().all(|(seed, _)| b.missing(seed) == Some(0))
    })
    .await;
    std::fs::remove_file(untouched.folder.join("a.bin")).unwrap();
    std::fs::remove_file(touched.folder.join("c.bin")).unwrap();
    // Unplugged: the folder leads nowhere.
    unlink(&unplugged.folder);
    let nowhere = b.root.join("nowhere");
    std::fs::create_dir(&nowhere).unwrap();
    link(&unplugged.folder, &nowhere);
    std::fs::remove_dir(&nowhere).unwrap();
    b.free_place();
    b.until("the first is finished, the others have stopped", || {
        b.row(untouched).finished
            && [touched, unplugged].iter().all(|s| b.row(s).state == SeedState::Error)
    })
    .await;
    b.assert_whole(untouched, &made[0]);
    let error = b.row(touched).error.unwrap();
    assert!(error.contains("c.bin is gone from the disk. Check the files again"), "{error}");
    let error = b.row(unplugged).error.unwrap();
    assert!(error.contains("Is its drive connected?"), "{error}");
    assert!(std::fs::read(drive.join("a.bin")).unwrap() == made[2][0].1);

    // Plugged in again and resumed: it goes on where it was.
    unlink(&unplugged.folder);
    link(&unplugged.folder, &drive);
    b.engine.set_paused(&unplugged.info_hash, false).await.unwrap();
    b.until("it runs", || b.handle(unplugged).live().is_some()).await;
    b.meet(unplugged, seeds[2].1).await;
    b.until("it is finished", || b.row(unplugged).finished).await;
    b.assert_whole(unplugged, &made[2]);
    // Checked again, as the message says, the other one gets its file anew: from the peer it had,
    // which nobody has to name again (issue #51).
    b.engine.recheck(&touched.info_hash).await.unwrap();
    b.until("it is whole again", || b.row(touched).finished).await;
    b.assert_whole(touched, &made[1]);
    b.stop().await;
}

fn link(link: &Path, target: &Path) {
    #[cfg(windows)]
    {
        // A junction needs no rights of an administrator, unlike a symbolic link.
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

fn unlink(link: &Path) {
    #[cfg(windows)]
    std::fs::remove_dir(link).unwrap();
    #[cfg(unix)]
    std::fs::remove_file(link).unwrap();
}
