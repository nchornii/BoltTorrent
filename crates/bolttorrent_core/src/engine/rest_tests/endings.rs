//! Issue #32 beside issue #37: a download that starts with what it lacks, its files under an
//! ending the user chose, and under one that changes while they wait for their check.

use super::*;

impl Bench {
    /// The download was added with this ending, its files get and have it.
    fn added_with(&self, seed: &Seed, ending: &str) {
        let sh = self.sh();
        let mut store = sh.store.lock();
        store.settings.incomplete_suffix = ending.to_owned();
        let seed = store.find_mut(&seed.info_hash).unwrap();
        seed.incomplete_suffix = Some(ending.to_owned());
        let (_, meta) = read_seed_metainfo(seed).unwrap();
        sh.metadata.lock().insert(seed.info_hash.clone(), Arc::new(meta));
    }

    fn endings(&self, seed: &Seed) -> (Option<String>, Vec<String>) {
        let seed = self.sh().seed(&seed.info_hash).unwrap();
        (seed.incomplete_suffix, seed.suffixes_before)
    }
}

/// One file cut short, one missing, one that waits for its check: found under the chosen ending,
/// so only what is on no disk is downloaded at once, and nothing gets `.!qB`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_missing_is_known_under_a_chosen_ending() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path(), 1).await;
    let made = files(200);
    let seed = listed_real(&b.engine, &b.root, "Set", &made, 1).await;
    b.added_with(&seed, ".part");
    let peer = b.seeder(&seed, &made).await;
    let mut damaged = made[0].1.clone();
    damaged[2 * PIECE + 7] ^= 0xFF;
    put_file_as(&b.engine, &seed, "a.bin", ".part", &damaged);
    put_file_as(&b.engine, &seed, "c.bin", ".part", &made[2].1[..PIECE + 100]);
    b.take_place();
    b.attach(&seed, vec![peer]).await;
    b.until("what is missing is here", || b.missing(&seed) == Some(0)).await;
    assert_eq!(b.row(&seed).rest, Some(RestRow { bytes: 5 * P, fraction: None }));
    b.named(&seed, &["a.bin.part", "b/b.bin", "c.bin.part"]).await;
    let folder = b.sh().seed(&seed.info_hash).unwrap().folder;
    assert!(std::fs::read(folder.join("a.bin.part")).unwrap() == damaged, "not written over");
    b.free_place();
    b.until("it is finished", || b.row(&seed).finished).await;
    b.assert_whole(&seed, &made);
    b.named(&seed, &["a.bin", "b/b.bin", "c.bin"]).await;
    assert_eq!(b.downloaded(&seed).await, (PIECES - 4) * P);
    b.stop().await;
}

/// Another ending is chosen while files wait for their check. They keep the name they have, by
/// which they are found again after a restart; when the check has said which are whole, the
/// others get the new one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_ending_changes_while_the_rest_waits() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path(), 1).await;
    let made = files(210);
    let seed = listed_real(&b.engine, &b.root, "Set", &made, 1).await;
    let mut damaged = made[0].1.clone();
    damaged[2 * PIECE + 7] ^= 0xFF;
    put_file_as(&b.engine, &seed, "a.bin", ".!qB", &damaged);
    put_file_as(&b.engine, &seed, "b/b.bin", ".!qB", &made[1].1);
    b.take_place();
    b.attach(&seed, Vec::new()).await;
    b.until("it runs", || b.missing(&seed) == Some(3 * P)).await;

    b.sh().store.lock().settings.incomplete_suffix = ".part".to_owned();
    let old = [".!qB".to_owned()];
    b.named(&seed, &["a.bin.!qB", "b/b.bin.!qB", "c.bin.part"]).await;
    assert_eq!(b.endings(&seed), (Some(".part".to_owned()), old.to_vec()));

    // Opened again, it finds them, and what comes now has the new ending.
    let peer = b.seeder(&seed, &made).await;
    b.meet(&seed, peer).await;
    b.until("c is here", || b.missing(&seed) == Some(0)).await;
    assert_eq!(b.row(&seed).rest.unwrap().bytes, 7 * P, "nothing that was there came again");
    b.named(&seed, &["a.bin.!qB", "b/b.bin.!qB", "c.bin"]).await;
    let folder = b.sh().seed(&seed.info_hash).unwrap().folder;
    assert!(std::fs::read(folder.join("a.bin.!qB")).unwrap() == damaged);

    // Nobody to download the damaged piece from: a stays unfinished.
    let session = b.seeders.pop().unwrap();
    session.stop().await;
    b.free_place();
    b.until("it is checked", || b.row(&seed).rest.is_none()).await;
    b.named(&seed, &["a.bin.part", "b/b.bin", "c.bin"]).await;
    assert_eq!(b.endings(&seed), (Some(".part".to_owned()), Vec::new()));
    b.stop().await;
}
