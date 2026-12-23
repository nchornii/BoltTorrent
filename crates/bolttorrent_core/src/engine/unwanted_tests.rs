//! What is taken from `.unwanted`, and which second copy goes. On files of a temporary folder,
//! without a session.

use std::fs;

use librqbit::{CreateTorrentOptions, create_torrent};

use super::*;

const PIECE: usize = 16384;
/// a in the pieces 0-2, b in 2-5, c in 5-9; b is left out.
const LENS: [(&str, usize); 3] = [("a.bin", 40_000), ("b.bin", 50_000), ("c.bin", 60_000)];
const HEAD: usize = 3 * PIECE - 40_000;
const TAIL: usize = 90_000 - 5 * PIECE;
/// Every piece but those b lies in.
const WITHOUT_B: [u8; 2] = [0b1100_0011, 0b1100_0000];
const WITH_ENDS: [u8; 2] = [0b1110_0111, 0b1100_0000];

struct Case {
    root: tempfile::TempDir,
    seed: Seed,
    bytes: Bytes,
    b: Vec<u8>,
}

impl Case {
    async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Pack");
        fs::create_dir(&folder).unwrap();
        for (i, (name, len)) in LENS.iter().enumerate() {
            let bytes: Vec<u8> = (0..*len).map(|n| (n * 7 / 5 + n / 251 + i * 31) as u8).collect();
            fs::write(folder.join(name), bytes).unwrap();
        }
        let options = CreateTorrentOptions {
            piece_length: Some(PIECE as u32),
            ..Default::default()
        };
        let made = create_torrent(&folder, options, &BlockingSpawner::new(1)).await.unwrap();
        let bytes = made.as_bytes().unwrap();
        let torrent_file = root.path().join("own.torrent");
        fs::write(&torrent_file, &bytes).unwrap();
        let b = fs::read(folder.join("b.bin")).unwrap();
        fs::remove_file(folder.join("b.bin")).unwrap();
        let seed = Seed {
            info_hash: made.as_info().info_hash.as_string(),
            folder,
            torrent_file,
            kind: Kind::Intake,
            only_files: Some(vec![0, 2]),
            names: crate::store::NAMES_NOW,
            ..Seed::default()
        };
        Self { root, seed, bytes, b }
    }

    fn has(&self, map: Option<[u8; 2]>) -> PathBuf {
        let id = Id20::from_str(&self.seed.info_hash).unwrap();
        let file = self.root.path().join("session-intake").join(format!("{id:?}.bitv"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        match map {
            Some(map) => fs::write(&file, map).unwrap(),
            None => drop(fs::remove_file(&file)),
        }
        file
    }

    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.seed.folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    /// b with only its two ends.
    fn ends(&self) -> Vec<u8> {
        let mut ends = self.b.clone();
        ends[HEAD..50_000 - TAIL].fill(0);
        ends
    }

    fn look(&self) -> Option<Aside> {
        let (_, meta) = with_names(&self.seed, self.bytes.clone()).unwrap();
        look_for(&self.seed, &self.bytes, &meta, self.root.path()).unwrap()
    }
}

fn names(aside: &Aside) -> Vec<String> {
    aside.seed.renames.values().map(|p| p.join("/")).collect()
}

#[tokio::test]
async fn the_ends_kept_apart_are_read_and_nothing_else_changes() {
    let case = Case::new().await;
    case.has(Some(WITHOUT_B));
    assert!(case.look().is_none(), "there is no such folder: asked again at every start");
    let apart = case.put(".unwanted/b.bin.!qB", &case.ends());
    let found = case.look().unwrap();
    assert_eq!(names(&found), [".unwanted/b.bin"]);
    assert_eq!(found.have.as_deref(), Some(&WITH_ENDS[..]));
    assert_eq!((found.gained, found.files.len(), found.copies.len()), (2, 1, 0));
    assert!(found.seed.looked_aside && apart.exists());
    assert_eq!(
        found.text(0),
        "Parts of 1 files that are not downloaded were found in the folder .unwanted, pieces that need no download 2"
    );
    // Looked at once; and never when all of it is chosen, or it is of another kind.
    let once = |change: fn(&mut Seed)| {
        let mut seed = case.seed.clone();
        change(&mut seed);
        let (_, meta) = with_names(&seed, case.bytes.clone()).unwrap();
        look_for(&seed, &case.bytes, &meta, case.root.path()).unwrap().is_none()
    };
    assert!(once(|s| s.looked_aside = true));
    assert!(once(|s| s.only_files = None));
    assert!(once(|s| s.only_files = Some(vec![0, 1, 2])));
    assert!(once(|s| s.kind = Kind::Air));
    assert!(once(|s| s.marked_complete = true));
    // Its unfinished files have another ending here, and qBittorrent's is still known.
    let mut seed = case.seed.clone();
    seed.set_endings(&Endings::only(".part"));
    let (_, meta) = with_names(&seed, case.bytes.clone()).unwrap();
    let found = look_for(&seed, &case.bytes, &meta, case.root.path()).unwrap().unwrap();
    assert_eq!(found.seed.endings().before, [".!qB"]);
    // Nothing is known of its pieces: every one is read later, these too.
    case.has(None);
    let found = case.look().unwrap();
    assert!(names(&found) == [".unwanted/b.bin"] && found.have.is_none());
}

#[tokio::test]
async fn a_second_copy_goes_only_when_it_is_ours_and_of_no_worth() {
    let case = Case::new().await;
    case.has(Some(WITHOUT_B));
    let good = case.ends();
    case.put(".unwanted/b.bin.!qB", &good);
    // Ours: made after the download came into the list, with the ending of an unfinished file.
    let copy = case.put("b.bin.!qB", &vec![0; 50_000]);
    let found = case.look().unwrap();
    assert_eq!(found.have.as_deref(), Some(&WITH_ENDS[..]));
    assert!(found.copies.len() == 1 && found.copies[0].path == copy);

    // The download has both pieces with it: the other copy has them too, so it goes all the same.
    case.has(Some(WITH_ENDS));
    fs::write(&copy, &good).unwrap();
    let found = case.look().unwrap();
    assert_eq!((found.have.is_none(), found.gained, found.copies.len()), (true, 0, 1));

    // One of the two pieces is whole only with it: it stays, and is read as before.
    let mut half = good.clone();
    half[0] ^= 0xff;
    case.put(".unwanted/b.bin.!qB", &half);
    let found = case.look().unwrap();
    assert!(found.seed.looked_aside && names(&found).is_empty() && found.copies.is_empty());

    // The same, but the download lacks that piece: the other end is a gain, and nothing is lost.
    case.has(Some([0b1100_0011, 0b1100_0000]));
    let found = case.look().unwrap();
    assert_eq!(found.have.as_deref(), Some(&[0b1100_0111, 0b1100_0000][..]));
    assert_eq!(found.copies.len(), 1);

    // Something else is in it: whatever that is, it stays.
    let mut more = good.clone();
    more[25_000] = 1;
    fs::write(&copy, more).unwrap();
    let found = case.look().unwrap();
    assert!(found.gained == 1 && found.copies.is_empty());

    // Under its own name it may be anybody's: it stays, whichever is read.
    fs::remove_file(&copy).unwrap();
    let whole = case.put("b.bin", &vec![0; 50_000]);
    let found = case.look().unwrap();
    assert!(names(&found) == [".unwanted/b.bin"] && found.copies.is_empty());
    fs::remove_file(whole).unwrap();

    // Two files at its own place: which is which is not for us to say.
    case.put("b.bin", b"x");
    case.put("b.bin.!qB", b"y");
    assert!(case.look().is_none());
}

/// It was there before the download came into the list: whose it is nobody knows.
#[tokio::test]
async fn an_older_file_is_not_ours() {
    let case = Case::new().await;
    case.has(Some(WITHOUT_B));
    case.put(".unwanted/b.bin.!qB", &case.ends());
    case.put("b.bin.!qB", &vec![0; 50_000]);
    // A moment is enough for the clock of the file system.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let later = case.root.path().join("later.torrent");
    fs::write(&later, &case.bytes).unwrap();
    let case = Case { seed: Seed { torrent_file: later, ..case.seed.clone() }, ..case };
    let found = case.look().unwrap();
    assert!(names(&found) == [".unwanted/b.bin"] && found.gained == 2);
    assert!(found.copies.is_empty());
}

/// qBittorrent clears its folder up, or writes to it, between the look and the change of the list: the
/// second copy is the only one then, and stays. Nothing is noted, so the next start looks again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_changed_since_it_was_read_costs_no_second_copy() {
    use super::super::drop_files::tests::{PACK, World};
    let mut w = World::new(PACK).await;
    let home = w.home();
    let (apart, copy) = (home.join(".unwanted").join("b.bin.!qB"), home.join("b.bin.!qB"));
    // b lies in the pieces 0 to 2, and shares the first and the last.
    let mut ends = w.data("b.bin").to_vec();
    ends[16384 - 5000..2 * 16384 - 5000].fill(0);
    fs::remove_file(home.join("b.bin")).unwrap();
    fs::write(&copy, &ends).unwrap();
    w.sh().edit_seed(&w.hash, |s| {
        s.only_files = Some(vec![0, 2]);
        Ok(())
    })
    .unwrap();
    w.engine().recheck(&w.hash).await.unwrap();
    w.reopen().await;
    w.close().await;
    fs::create_dir(home.join(".unwanted")).unwrap();
    fs::write(&apart, &ends).unwrap();

    w.engine_again();
    let (bytes, meta) = read_seed_metainfo(&w.seed()).unwrap();
    for is_gone in [true, false] {
        let found = look_for(&w.seed(), &bytes, &meta, w.engine().data_dir()).unwrap().unwrap();
        assert_eq!(found.copies.len(), 1);
        if is_gone {
            fs::remove_file(&apart).unwrap();
        } else {
            fs::write(&apart, vec![7; 900]).unwrap();
        }
        let named = with_names(&found.seed, bytes.clone()).unwrap().1;
        assert!(w.sh().take_aside(found, &named).await.is_err());
        assert!(fs::read(&copy).unwrap() == ends);
        assert!(!w.seed().looked_aside && w.seed().renames.is_empty());
        fs::write(&apart, &ends).unwrap();
    }
    w.open().await;
    w.settle().await;
    assert!(!copy.exists() && fs::read(&apart).unwrap() == ends);
    assert!(w.seed().looked_aside);
    assert_eq!(w.have().await, [true, false, true, true]);
    w.close().await;
}
