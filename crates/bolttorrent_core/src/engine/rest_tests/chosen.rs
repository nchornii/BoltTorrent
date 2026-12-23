//! Issue #42: a check of chosen files, from the line of checks to what the list, the disk and the
//! saved pieces say after it.

use super::{dropped::mixed, *};
use crate::{
    engine::file_check::tests::hold,
    file_found::{FileFound, FileVerdict, FilesCheckEnd, FilesChecked},
};

const LAST: u64 = 3 * P - 5000;

/// "Pack" as in `dropped`: a.bin in the pieces 0 to 4, b/b.bin in 4 to 7, c.bin in 7 to 9.
struct Pack {
    b: Bench,
    seed: Seed,
    made: Files,
}

impl Pack {
    async fn new(root: &Path, salt: u64) -> Self {
        let b = Bench::new(root, 1).await;
        b.sh().store.lock().settings.incomplete_ext = false;
        let made = mixed(salt);
        let seed = listed_real(&b.engine, &b.root, "Pack", &made, 1).await;
        Self { b, seed, made }
    }

    fn put(&self, rel: &str, change: impl FnOnce(&mut Vec<u8>)) {
        let mut data = self.made.iter().find(|(name, _)| *name == rel).unwrap().1.clone();
        change(&mut data);
        put_file(&self.b.engine, &self.seed, rel, &data);
    }

    fn put_all(&self) {
        for (rel, _) in &self.made {
            self.put(rel, |_| {});
        }
    }

    fn index(&self, rel: &str) -> usize {
        let meta = self.b.sh().metainfo(&self.seed.info_hash).unwrap();
        meta.files.iter().find(|f| f.path.join("/") == rel).unwrap().index
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.b.sh().seed(&self.seed.info_hash).unwrap().folder.join(rel)
    }

    fn hash(&self) -> &str {
        &self.seed.info_hash
    }

    fn pause_by_hand(&self) {
        let mut store = self.b.sh().store.lock();
        store.find_mut(self.hash()).unwrap().set_pause_reason(Some(PauseReason::Manual));
    }

    fn ask(&self, rels: &[&str]) -> tokio::task::JoinHandle<anyhow::Result<FilesChecked>> {
        let files = rels.iter().map(|r| self.index(r)).collect();
        tokio::spawn(self.b.engine.check_files(self.hash(), files))
    }

    /// Asks and waits for the answer.
    async fn check(&self, rels: &[&str]) -> FilesChecked {
        let asked = self.ask(rels);
        self.b.until("the check is over", || asked.is_finished()).await;
        asked.await.unwrap().unwrap()
    }

    fn row_of(&self, rel: &str) -> FileRow {
        let index = self.index(rel);
        let rows = self.b.engine.files(self.hash()).unwrap();
        rows.into_iter().find(|f| f.index == index).unwrap()
    }

    fn verdict(&self, rel: &str) -> Option<FileVerdict> {
        self.row_of(rel).found.map(|f| f.verdict())
    }

    fn have(&self) -> Vec<usize> {
        let bits = self.b.handle(&self.seed).have_pieces().unwrap().0;
        (0..PIECES as usize).filter(|i| bits[i / 8] & (0x80 >> (i % 8)) != 0).collect()
    }

    fn saved_bytes(&self, ending: &str) -> Vec<u8> {
        let id = Id20::from_str(self.hash()).unwrap();
        let path = self.b.root.join("state/session-intake").join(format!("{id:?}.{ending}"));
        std::fs::read(path).unwrap()
    }
}

fn of<'a>(checked: &'a FilesChecked, pack: &Pack, rel: &str) -> &'a FileFound {
    let index = pack.index(rel);
    &checked.files.iter().find(|(i, _)| *i == index).unwrap().1
}

/// The issue's own case: a torrent at 0 %, stopped before it was ever checked, its files copied in
/// by hand, one of them longer than it should be. Only that file's pieces are read, nothing is
/// known of the others after it either, the torrent stays paused and the files stay as they are.
/// Cut on the person's word, "Mark as complete" goes through.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_longer_file_is_checked_cut_and_the_torrent_marked_complete() {
    let dir = tempfile::tempdir().unwrap();
    let p = Pack::new(dir.path(), 400).await;
    p.put("a.bin", |_| {});
    p.put("b/b.bin", |_| {});
    p.put("c.bin", |data| data.extend([9; 4321]));
    p.pause_by_hand();
    p.b.attach(&p.seed, Vec::new()).await;
    p.b.tick().await;
    let c = p.index("c.bin");
    let report = &p.b.engine.completion_report(vec![p.hash().into()]).await.unwrap()[0];
    assert!(!report.can_mark());
    assert_eq!(report.mismatched().map(|f| f.index).collect::<Vec<_>>(), [c]);

    let checked = p.check(&["c.bin"]).await;
    assert_eq!((checked.end, checked.good(), checked.again), (FilesCheckEnd::Done, 1, 0));
    let found = of(&checked, &p, "c.bin");
    assert_eq!(found.verdict(), FileVerdict::Longer { extra: 4321 });
    assert_eq!((found.good, found.length), (LAST, LAST));
    let row = p.b.row(&p.seed);
    assert_eq!((row.state, row.file_check), (SeedState::Paused, None));
    assert_eq!(p.row_of("c.bin").have_bytes, LAST, "its line says what is here");
    assert_eq!((p.row_of("a.bin").have_bytes, p.verdict("a.bin")), (0, None));
    // Of the others nothing is known: they are not saved as missing.
    assert!(!p.b.saved(&p.seed, "bitv"));
    let saved = p.saved_bytes("part");
    assert_eq!((saved[8], saved[9]), (0b0000_0001, 0b1100_0000), "the pieces 7 to 9 are here");
    assert_eq!((saved[10], saved[11] >> 6), (0, 0), "none is missing");
    assert_eq!(std::fs::metadata(p.path("c.bin")).unwrap().len(), LAST + 4321);
    assert_eq!(p.b.told(EventKind::CheckDone), 1);

    // Only on the person's word, only a file that was found good.
    let a = p.index("a.bin");
    let cut = p.b.engine.cut_extra(p.hash(), vec![a, c]).await.unwrap();
    assert_eq!(cut.cut, [(c, 4321)]);
    assert_eq!(cut.kept, [(a, "Check the file first".to_owned())]);
    assert!(std::fs::read(p.path("c.bin")).unwrap() == p.made[2].1);
    assert_eq!(p.verdict("c.bin"), Some(FileVerdict::Whole));
    let batch = p.b.engine.mark_complete(vec![p.hash().into()], true).await.unwrap();
    assert_eq!(batch.done.len(), 1, "{batch:?}");
    p.b.stop().await;
}

/// A piece shared with a neighbour that is missing, cut short or damaged itself: the chosen file is
/// not called damaged for it, and the result names the neighbour. So is a file its own damage.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shared_piece_hangs_on_the_neighbour() {
    let dir = tempfile::tempdir().unwrap();
    let p = Pack::new(dir.path(), 410).await;
    p.put("a.bin", |_| {});
    p.put("c.bin", |data| data[2 * PIECE] ^= 1);
    p.pause_by_hand();
    p.b.attach(&p.seed, Vec::new()).await;
    p.b.tick().await;

    let checked = p.check(&["a.bin", "c.bin"]).await;
    assert_eq!(checked.good(), 0);
    let a = of(&checked, &p, "a.bin");
    assert_eq!(a.verdict(), FileVerdict::Unsure);
    assert_eq!((a.good, a.unsure, a.hangs_on.join(",")), (4 * P, 5000, "b/b.bin".to_owned()));
    // c.bin has a damaged piece of its own as well: that is told, and not laid on the neighbour.
    let c = of(&checked, &p, "c.bin");
    assert_eq!((c.verdict(), c.hangs_on.len()), (FileVerdict::Part, 1));
    assert_eq!((c.good, c.unsure), (P, P - 5000));

    // Shorter, but it has its part of the piece it shares with a.bin.
    p.put("b/b.bin", |data| data.truncate(P as usize));
    let checked = p.check(&["a.bin", "c.bin"]).await;
    assert_eq!(of(&checked, &p, "a.bin").verdict(), FileVerdict::Whole);
    assert_eq!(of(&checked, &p, "c.bin").hangs_on, ["b/b.bin"]);

    // There, and damaged where they meet: whose bytes are wrong nobody can say.
    p.put("b/b.bin", |data| data[0] ^= 1);
    let checked = p.check(&["a.bin", "b/b.bin"]).await;
    let (a, b) = (of(&checked, &p, "a.bin"), of(&checked, &p, "b/b.bin"));
    assert_eq!((a.verdict(), a.hangs_on.join(",")), (FileVerdict::Unsure, "b/b.bin".to_owned()));
    assert_eq!((b.verdict(), b.hangs_on.join(",")), (FileVerdict::Unsure, "a.bin".to_owned()));
    // Missing itself.
    std::fs::remove_file(p.path("b/b.bin")).unwrap();
    let checked = p.check(&["b/b.bin"]).await;
    assert_eq!(of(&checked, &p, "b/b.bin").verdict(), FileVerdict::Missing);
    p.b.stop().await;
}

/// In a torrent that seeds: a damaged piece of the chosen file goes, the torrent says that it
/// downloads again, and it does; damage in a file nobody asked about stays unseen. "Mark as
/// complete" does not claim a file a check found damaged.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_damaged_file_of_a_seeding_torrent_downloads_what_it_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Pack::new(dir.path(), 420).await;
    p.put_all();
    let peer = p.b.seeder(&p.seed, &p.made).await;
    p.b.attach(&p.seed, vec![peer]).await;
    p.b.until("it seeds", || p.b.row(&p.seed).state == SeedState::Seeding).await;
    p.b.engine.set_paused(p.hash(), true).await.unwrap();
    let checked = p.check(&["b/b.bin"]).await;
    assert_eq!((checked.good(), checked.again), (1, 0));
    assert_eq!(p.verdict("b/b.bin"), Some(FileVerdict::Whole));

    p.put("a.bin", |data| data[PIECE + 3] ^= 1);
    p.put("c.bin", |data| data[2 * PIECE] ^= 1);
    let checked = p.check(&["a.bin"]).await;
    let a = of(&checked, &p, "a.bin");
    assert_eq!((a.verdict(), a.lost, a.unsure), (FileVerdict::Damaged, P, 0));
    assert_eq!(checked.again, P);
    p.b.tick().await;
    let row = p.b.row(&p.seed);
    assert_eq!((row.state, row.finished), (SeedState::Paused, false), "paused, and not whole");
    assert_eq!(p.have(), [0, 2, 3, 4, 5, 6, 7, 8, 9], "c.bin is as it was thought to be");
    assert!(p.b.engine.events().iter().any(|e| {
        e.text == "Chosen files checked: 1, whole: 0, damaged and downloaded again: 16.0 KB"
    }), "{:?}", p.b.engine.events());
    let report = &p.b.engine.completion_report(vec![p.hash().into()]).await.unwrap()[0];
    assert!(report.refused[0].starts_with("Of a.bin only"), "{:?}", report.refused);

    p.b.engine.set_paused(p.hash(), false).await.unwrap();
    p.b.meet(&p.seed, peer).await;
    p.b.until("it is whole again", || p.b.row(&p.seed).finished).await;
    assert!(std::fs::read(p.path("a.bin")).unwrap() == p.made[0].1);
    assert_eq!(p.verdict("a.bin"), None, "what was found is not so any more");
    p.b.stop().await;
}

/// The line: chosen files wait while its places are taken, go before what waits in the background,
/// and take a place while they are read. Another request joins; a full check takes over; a pause
/// by hand, and "stop", end it; a rename ends it and is made.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chosen_files_have_their_place_in_the_line() {
    let dir = tempfile::tempdir().unwrap();
    let p = Pack::new(dir.path(), 430).await;
    p.put_all();
    p.b.attach(&p.seed, Vec::new()).await;
    p.b.until("it seeds", || p.b.row(&p.seed).state == SeedState::Seeding).await;
    let other_files = files(440);
    let other = listed_real(&p.b.engine, &p.b.root, "Other", &other_files, 2).await;
    for (rel, data) in &other_files {
        put_file(&p.b.engine, &other, rel, data);
    }
    p.b.take_place();
    p.b.attach(&other, Vec::new()).await;
    let first = p.ask(&["c.bin"]);
    p.b.until("it is asked for", || p.b.row(&p.seed).file_check.is_some()).await;
    let gate = hold(p.hash());
    let row = p.b.row(&p.seed);
    assert_eq!(row.state, SeedState::Seeding, "it goes on");
    let check = row.file_check.unwrap();
    assert_eq!((check.files, check.bytes, check.fraction), (1, 3 * P, None));
    assert_eq!(p.row_of("c.bin").check, Some(FileCheck::Waiting));
    assert_eq!(p.row_of("a.bin").check, None);

    p.b.free_place();
    p.b.until("its turn came", || {
        p.b.row(&p.seed).file_check.is_some_and(|c| c.fraction.is_some())
    })
    .await;
    p.b.tick().await;
    assert_eq!(p.b.row(&other).state, SeedState::CheckWaiting, "its place is taken");
    // More files join the same check, each piece once.
    let second = p.ask(&["b/b.bin", "c.bin"]);
    p.b.until("they joined", || p.b.row(&p.seed).file_check.is_some_and(|c| c.files == 2)).await;
    assert_eq!(p.b.row(&p.seed).file_check.unwrap().bytes, 6 * P);
    drop(gate);
    p.b.until("both are over", || first.is_finished() && second.is_finished()).await;
    let (first, second) = (first.await.unwrap().unwrap(), second.await.unwrap().unwrap());
    assert_eq!(first, second);
    assert_eq!((first.files.len(), first.good()), (2, 2));
    p.b.until("the other one has its turn", || p.b.row(&other).state == SeedState::Seeding).await;

    // A full check takes over.
    let gate = hold(p.hash());
    let asked = p.ask(&["a.bin"]);
    p.b.until("it reads", || p.b.sh().file_checks.is_reading(p.hash())).await;
    p.b.engine.recheck(p.hash()).await.unwrap();
    let told = asked.await.unwrap().unwrap();
    assert_eq!((told.end, told.files.len()), (FilesCheckEnd::AllChecked, 0));
    assert!(!p.b.sh().file_checks.is_on(p.hash()));
    p.b.until("it seeds again", || p.b.row(&p.seed).state == SeedState::Seeding).await;

    // Stopped by a word, and by a pause.
    for by_pause in [false, true] {
        let asked = p.ask(&["a.bin"]);
        p.b.until("it reads", || p.b.sh().file_checks.is_reading(p.hash())).await;
        if by_pause {
            p.b.engine.set_paused(p.hash(), true).await.unwrap();
        } else {
            assert!(p.b.engine.stop_file_check(p.hash()));
        }
        p.b.until("it stopped", || asked.is_finished()).await;
        assert_eq!(asked.await.unwrap().unwrap().end, FilesCheckEnd::Stopped);
        assert_eq!(p.row_of("a.bin").check, None);
    }
    assert!(!p.b.engine.stop_file_check(p.hash()), "there is none");

    // A rename closes its files first.
    let asked = p.ask(&["b/b.bin"]);
    p.b.until("it reads", || p.b.sh().file_checks.is_reading(p.hash())).await;
    p.b.engine.rename_path(p.hash(), vec!["b".into()], "d".into()).await.unwrap();
    assert_eq!(asked.await.unwrap().unwrap().end, FilesCheckEnd::Interrupted);
    assert!(p.path("d/b.bin").exists());
    drop(gate);
    assert_eq!(p.have().len(), PIECES as usize);
    p.b.stop().await;
}

/// The end of a file is not cut without a full confirmation of it, nor through a link, nor under
/// a program that has it open, nor when it changed since, nor when another download has it too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_cut_that_may_be_somebody_elses() {
    let dir = tempfile::tempdir().unwrap();
    let p = Pack::new(dir.path(), 450).await;
    p.put("a.bin", |data| data.extend([1; 10]));
    p.put("c.bin", |data| data.extend([1; 10]));
    p.pause_by_hand();
    p.b.attach(&p.seed, Vec::new()).await;
    p.b.tick().await;
    let c = p.index("c.bin");
    let long = LAST + 10;
    let refused = async || {
        let cut = p.b.engine.cut_extra(p.hash(), vec![c]).await.unwrap();
        assert!(cut.cut.is_empty(), "{cut:?}");
        assert_eq!(std::fs::metadata(p.path("c.bin")).unwrap().len(), long);
        cut.kept[0].1.clone()
    };
    assert_eq!(refused().await, "Check the file first");
    // Its first piece hangs on b.bin, which is not there.
    p.check(&["c.bin"]).await;
    assert!(refused().await.starts_with("Only a file that was found whole"));
    p.put("b/b.bin", |_| {});
    p.check(&["c.bin"]).await;
    #[cfg(windows)]
    {
        let open = std::fs::File::open(p.path("c.bin")).unwrap();
        let why = refused().await;
        assert!(why.contains("is open in another program"), "{why}");
        drop(open);
    }
    let name = dir.path().join("another name");
    std::fs::hard_link(p.path("c.bin"), &name).unwrap();
    let why = refused().await;
    assert!(why.ends_with("is a link"), "{why}");
    std::fs::remove_file(&name).unwrap();
    // Another download of the list has the same file.
    let twin = listed_real(&p.b.engine, &p.b.root, "Twin", &p.made[2..], 2).await;
    p.b.sh().store.lock().find_mut(&twin.info_hash).unwrap().folder =
        p.b.sh().seed(p.hash()).map(|s| s.folder).unwrap();
    let why = refused().await;
    assert!(why.ends_with("is a file of \"Twin\" too"), "{why}");
    p.b.sh().store.lock().seeds.retain(|s| s.name != "Twin");
    // Written to since.
    p.put("c.bin", |data| data.extend([2; 10]));
    let why = refused().await;
    assert!(why.ends_with("changed since it was checked. Check it again"), "{why}");
    p.check(&["c.bin"]).await;
    let cut = p.b.engine.cut_extra(p.hash(), vec![c]).await.unwrap();
    assert_eq!(cut.cut, [(c, 10)]);

    // Asked for with the check itself (the Web API): only the good one is cut.
    p.put("c.bin", |data| data.extend([2; 7]));
    p.put("a.bin", |data| {
        data[5] ^= 1;
        data.push(3);
    });
    let both = vec![p.index("a.bin"), c];
    p.b.engine.start_file_check(p.hash(), both, true).await.unwrap();
    p.b.until("it is over", || !p.b.sh().file_checks.is_on(p.hash())).await;
    p.b.until("c.bin is cut", || p.verdict("c.bin") == Some(FileVerdict::Whole)).await;
    assert_eq!(std::fs::metadata(p.path("c.bin")).unwrap().len(), LAST);
    assert_eq!(std::fs::metadata(p.path("a.bin")).unwrap().len(), 4 * P + 5001);
    p.b.stop().await;
}

/// A bad request changes nothing; a file whose drive is away is no missing file.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_cannot_be_asked_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let p = Pack::new(dir.path(), 460).await;
    p.put_all();
    let ask = |files| p.b.engine.check_files(p.hash(), files);
    p.b.attach(&p.seed, Vec::new()).await;
    p.b.until("it seeds", || p.b.row(&p.seed).state == SeedState::Seeding).await;
    let why = |r: anyhow::Result<FilesChecked>| format!("{:#}", r.unwrap_err());
    assert_eq!(why(ask(vec![]).await), "Choose the files to check");
    assert_eq!(why(ask(vec![0, 77]).await), "There is no file 77 in this torrent");
    assert!(p.b.engine.check_files(&"0".repeat(40), vec![0]).await.is_err());
    p.b.sh().store.lock().find_mut(p.hash()).unwrap().folder = "Q:\\away\\Pack".into();
    if cfg!(windows) && !Path::new("Q:\\").exists() {
        let asked = p.ask(&["a.bin"]);
        p.b.until("it is over", || asked.is_finished()).await;
        let why = why(asked.await.unwrap());
        assert!(why.contains("Is its drive connected?"), "{why}");
    }
    assert_eq!(p.have().len(), PIECES as usize, "nothing is lost for that");
    p.b.stop().await;
}

/// Air is only read: a good file changes nothing, a damaged one stops the torrent with the error
/// its own check gives, and its files stay as they are.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn airs_files_are_only_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Pack::new(dir.path(), 470).await;
    p.b.sessions.air = Some(session_with_slots(dir.path(), "session", 1).await);
    p.b.sh().view.lock().sessions = p.b.sessions.clone();
    p.b.sh().store.lock().find_mut(p.hash()).unwrap().kind = Kind::Air;
    p.put_all();
    {
        let _guard = p.b.sh().op_lock.lock().await;
        let seed = p.b.sh().seed(p.hash()).unwrap();
        let air = p.b.sessions.air.clone().unwrap();
        p.b.sh().attach(&air, &seed, Vec::new(), false).await;
    }
    p.b.until("it seeds", || p.b.row(&p.seed).state == SeedState::Seeding).await;
    let checked = p.check(&["a.bin", "c.bin"]).await;
    assert_eq!((checked.good(), checked.again), (2, 0));
    p.put("c.bin", |data| {
        data[2 * PIECE] ^= 1;
        data.push(7);
    });
    let before = std::fs::read(p.path("c.bin")).unwrap();
    let checked = p.check(&["a.bin", "c.bin"]).await;
    assert_eq!((checked.good(), checked.again), (1, 0), "nothing is downloaded");
    assert_eq!(of(&checked, &p, "c.bin").verdict(), FileVerdict::Damaged);
    p.b.tick().await;
    let row = p.b.row(&p.seed);
    assert_eq!(row.state, SeedState::Error);
    assert!(row.error.unwrap().starts_with("The files do not match the torrent"));
    let c = p.index("c.bin");
    assert!(p.b.engine.cut_extra(p.hash(), vec![c]).await.is_err());
    assert!(p.b.engine.start_file_check(p.hash(), vec![c], true).await.is_err());
    assert!(std::fs::read(p.path("c.bin")).unwrap() == before);
    p.b.stop().await;
}
