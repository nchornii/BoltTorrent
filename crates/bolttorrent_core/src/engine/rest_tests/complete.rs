//! Issues #43 and #44: what was complete is not downloaded again without the user's word, whatever
//! starts it, with a peer beside it that has everything.

use super::*;
use crate::engine::again;

struct Done {
    b: Bench,
    seed: Seed,
    made: Files,
    peer: SocketAddr,
}

impl Done {
    /// In the list with a peer that has all of it. `edit` says what the record has; the files on
    /// the disk are up to the test.
    async fn new(root: &Path, salt: u64, edit: impl FnOnce(&mut Seed)) -> Self {
        let mut b = Bench::new(root, 1).await;
        let made = files(salt);
        let seed = listed_real(&b.engine, &b.root, "Done", &made, 1).await;
        let peer = b.seeder(&seed, &made).await;
        let done = Self { b, seed, made, peer };
        done.edit(edit);
        done
    }

    fn edit(&self, edit: impl FnOnce(&mut Seed)) {
        self.b.sh().edit_seed(&self.seed.info_hash, |s| {
            edit(s);
            Ok(())
        })
        .unwrap();
    }

    fn record(&self) -> Seed {
        self.b.sh().seed(&self.seed.info_hash).unwrap()
    }

    fn put(&self, rel: &str) {
        let data = &self.made.iter().find(|(name, _)| *name == rel).unwrap().1;
        put_file(&self.b.engine, &self.seed, rel, data);
    }

    async fn start(&self) {
        self.b.attach(&self.seed, vec![self.peer]).await;
        for _ in 0..20 {
            self.b.tick().await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// It stands, with the folder it looked in, in no session and with nothing made.
    fn assert_stands(&self, said: &str) {
        let row = self.b.row(&self.seed);
        assert_eq!(row.state, SeedState::Error);
        let error = row.error.unwrap();
        assert!(error.starts_with(said), "{error}");
        assert!(error.contains(&self.record().folder.display().to_string()), "{error}");
        assert!(
            torrent_handle(self.b.sessions.get(Kind::Intake), &self.seed.info_hash).is_none(),
            "in its session, it could download"
        );
        assert_eq!(self.record().downloaded_total, 0);
    }
}

/// A finished download whose files are gone: a start, a resume, a force start, "Resume all" and a
/// check all leave it standing and make no folder. With the files back the check goes on; told to
/// download again, it checks what is there and fetches the rest, also after a restart.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_check_of_a_complete_download_does_not_fetch_what_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let d = Done::new(dir.path(), 100, |s| s.finished_unix = Some(5)).await;
    let (engine, hash) = (&d.b.engine, d.seed.info_hash.clone());
    let folder = d.record().folder;
    let _ = std::fs::remove_dir_all(&folder);
    d.start().await;
    d.assert_stands("The files are not in ");
    let error = engine.recheck(&hash).await.unwrap_err();
    assert!(error.to_string().starts_with("The files are not in "), "{error:#}");
    let many = engine.recheck_many(vec![hash.clone()]).await.unwrap();
    assert_eq!((many.done.len(), many.failed.len()), (0, 1));
    engine.set_paused(&hash, false).await.unwrap();
    engine.set_forced(&hash, true).await.unwrap();
    engine.pause_all(None, false).await.unwrap();
    d.b.tick().await;
    d.assert_stands("The files are not in ");
    assert_eq!(d.record().finished_unix, Some(5));
    assert!(!folder.exists(), "no folder is made before the user has decided");

    // Found gone while it seeds, by a check: out of its session too.
    d.put("a.bin");
    d.put("b/b.bin");
    d.put("c.bin");
    engine.recheck(&hash).await.unwrap();
    d.b.until("whole again", || d.b.row(&d.seed).state == SeedState::Seeding).await;
    std::fs::remove_file(folder.join("c.bin")).unwrap();
    engine.recheck(&hash).await.unwrap_err();
    d.assert_stands("1 of 3 files are not in ");
    assert!(!folder.join("c.bin").exists());

    // The word: kept in the list, and gone once it is complete.
    let nobody = engine.download_again(&hash).await;
    nobody.unwrap();
    let record = d.record();
    assert!(record.fetch_again && record.finished_unix.is_none());
    d.b.until("checked", || d.b.missing(&d.seed).is_none() && !d.b.handle(&d.seed).is_checking())
        .await;
    d.b.meet(&d.seed, d.peer).await;
    d.b.until("complete", || d.b.row(&d.seed).finished).await;
    // It may have got its last piece after the look: the next one writes it into the list.
    d.b.tick().await;
    d.b.assert_whole(&d.seed, &d.made);
    assert!(!d.record().fetch_again && d.record().finished_unix.is_some());
    assert!(d.b.downloaded(&d.seed).await <= 4 * P, "only the file that was gone");
    d.b.stop().await;
}

/// A record 2.6.0 has already taken "finished" from: it has seeded, and nothing of its files is
/// there but empty ones. One with a piece of its data, one told to download and one that never
/// was complete go on (issue #32).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_record_that_forgot_it_was_complete_stands_too() {
    let dir = tempfile::tempdir().unwrap();
    let d = Done::new(dir.path(), 110, |s| s.seeding_secs = 7).await;
    let folder = d.record().folder;
    let _ = std::fs::remove_dir_all(&folder);
    d.start().await;
    d.assert_stands("The files are not in ");
    assert!(!folder.exists());
    // What 2.6.0 made: the whole size, nothing in it.
    for (rel, data) in &d.made {
        let path = folder.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = std::fs::File::create(&path).unwrap();
        #[cfg(windows)]
        librqbit::storage::filesystem::mark_file_sparse(&file);
        file.set_len(data.len() as u64).unwrap();
    }
    assert!(again::is_blank(&folder.join("a.bin"), 4 * P));
    d.b.engine.set_paused(&d.seed.info_hash, false).await.unwrap();
    d.assert_stands("The files are not in ");

    let sh = d.b.sh();
    let looked = |s: &Seed| attach::prepare(s, &sh.data_dir, &mut look::Look::default());
    let record = d.record();
    assert!(looked(&record).is_err());
    assert!(looked(&Seed { fetch_again: true, ..record.clone() }).is_ok());
    assert!(looked(&Seed { seeding_secs: 0, ..record.clone() }).is_ok());
    let chosen = Seed { only_files: Some(vec![1]), ..record.clone() };
    assert!(looked(&chosen).is_ok(), "chosen since, a file is not lost");
    d.put("b/b.bin");
    assert!(looked(&record).is_ok(), "it was on its way");
    d.b.stop().await;
}

/// The files have their names and sizes and other bytes in them: the check of a complete download
/// ends with a pause and says what it found, and the rest comes when the user says so. A damaged
/// piece is repaired as ever.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn other_files_under_its_names_are_not_downloaded_over() {
    let dir = tempfile::tempdir().unwrap();
    let d = Done::new(dir.path(), 120, |s| s.finished_unix = Some(5)).await;
    d.put("a.bin");
    d.put("c.bin");
    let other = noise(999, 3 * PIECE);
    put_file(&d.b.engine, &d.seed, "b/b.bin", &other);
    // No peer yet: what a piece or two could do in between is not what is tested.
    d.b.attach(&d.seed, Vec::new()).await;
    d.b.until("the check is over", || d.record().found_part.is_some()).await;
    let record = d.record();
    let found = record.found_part.clone().unwrap();
    assert_eq!((found.total, found.verified, found.mismatched), (3, 2, 1));
    assert_eq!((found.verified_bytes, found.selected_bytes), (7 * P, 10 * P));
    assert_eq!(record.pause_reason, Some(PauseReason::Manual));
    assert_eq!(record.finished_unix, None);
    let error = d.b.engine.pause_one(&d.seed.info_hash, false).await.unwrap_err();
    assert!(error.to_string().contains("Download the rest here"), "{error:#}");
    d.b.tick().await;
    let folder = record.folder.clone();
    assert!(std::fs::read(folder.join("b/b.bin")).unwrap() == other, "neither written over nor renamed");
    d.b.engine.download_rest(&d.seed.info_hash).await.unwrap();
    d.b.meet(&d.seed, d.peer).await;
    d.b.until("complete", || d.b.row(&d.seed).finished).await;
    d.b.assert_whole(&d.seed, &d.made);
    assert!(d.record().found_part.is_none());

    // One bad piece: no question.
    let mut damaged = d.made[0].1.clone();
    damaged[PIECE + 7] ^= 0xFF;
    let id = TorrentIdOrHash::Hash(d.b.handle(&d.seed).info_hash());
    d.b.sessions.get(Kind::Intake).unwrap().delete(id, false).await.unwrap();
    put_file(&d.b.engine, &d.seed, "a.bin", &damaged);
    d.b.sh().verified.lock().clear();
    d.b.attach(&d.seed, vec![d.peer]).await;
    d.b.until("repaired", || {
        d.b.row(&d.seed).finished && d.b.row(&d.seed).state == SeedState::Seeding
    })
    .await;
    d.b.assert_whole(&d.seed, &d.made);
    assert!(d.record().found_part.is_none());
    d.b.stop().await;
}

/// Unticking the files that are gone leaves a complete download complete: what is left of it is
/// there. Ticking another one while they are gone does not turn it into a new download.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn choosing_files_of_a_lost_download_does_not_start_it() {
    let dir = tempfile::tempdir().unwrap();
    let d = Done::new(dir.path(), 130, |s| {
        s.finished_unix = Some(5);
        s.only_files = Some(vec![0, 1]);
    })
    .await;
    let hash = d.seed.info_hash.as_str();
    d.put("a.bin");
    d.start().await;
    d.assert_stands("1 of 2 files are not in ");
    d.b.engine.set_only_files(hash, vec![0, 1, 2]).await.unwrap();
    assert_eq!(d.record().finished_unix, Some(5));
    d.b.engine.set_paused(hash, false).await.unwrap();
    d.b.tick().await;
    d.assert_stands("2 of 3 files are not in ");
    d.b.engine.set_only_files(hash, vec![0]).await.unwrap();
    assert_eq!(d.record().finished_unix, Some(5));
    d.b.engine.recheck(hash).await.unwrap();
    d.b.until("it seeds what is there", || d.b.row(&d.seed).state == SeedState::Seeding).await;
    assert_eq!(d.b.downloaded(&d.seed).await, 0);
    d.b.stop().await;
}
