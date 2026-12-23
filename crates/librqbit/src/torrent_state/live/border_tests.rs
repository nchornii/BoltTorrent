//! Issue #54: pieces that a chosen file shares with a file left out, in a session with saved piece
//! data. Every file is a temporary one.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use librqbit_core::hash_id::Id20;
use peer_binary_protocol::Piece;

use super::TorrentStateLive;
use crate::{
    AddTorrent, AddTorrentOptions, ManagedTorrent, Session, SessionOptions,
    SessionPersistenceConfig,
};

const PIECE: usize = 16384;
/// a in the pieces 0-2, b in 2-5, c in 5-9; a and c are chosen.
const FILES: [(&str, usize); 3] = [("a.bin", 40_000), ("b.bin", 50_000), ("c.bin", 60_000)];
const CHOSEN: [usize; 2] = [0, 2];

struct Case {
    root: tempfile::TempDir,
    session: Arc<Session>,
    torrent: bytes::Bytes,
    data: Vec<u8>,
    id: Id20,
}

fn noise(len: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x.to_be_bytes()[3]
        })
        .collect()
}

impl Case {
    async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("data");
        std::fs::create_dir_all(&folder).unwrap();
        let data = noise(FILES.iter().map(|(_, len)| len).sum());
        let mut rest = &data[..];
        for (name, len) in FILES {
            std::fs::write(folder.join(name), &rest[..len]).unwrap();
            rest = &rest[len..];
        }
        let created = crate::create_torrent(
            &folder,
            crate::CreateTorrentOptions {
                piece_length: u32::try_from(PIECE).ok(),
                ..Default::default()
            },
            &crate::spawn_utils::BlockingSpawner::new(1),
        )
        .await
        .unwrap();
        let session = Session::new_with_opts(
            root.path().join("default"),
            SessionOptions {
                fastresume: true,
                disable_persistence_restore: true,
                persistence: Some(SessionPersistenceConfig::Json {
                    folder: Some(root.path().join("state")),
                }),
                listen: None,
                dht: None,
                disable_trackers: true,
                disable_local_service_discovery: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        Self {
            torrent: created.as_bytes().unwrap(),
            id: created.as_info().info_hash,
            root,
            session,
            data,
        }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.path().join("data").join(name)
    }

    fn state(&self, end: &str) -> PathBuf {
        self.root.path().join("state").join(format!("{:?}.{end}", self.id))
    }

    /// What `name` holds in the torrent.
    fn whole(&self, name: &str) -> &[u8] {
        let at = FILES.iter().position(|(n, _)| *n == name).unwrap();
        let start: usize = FILES[..at].iter().map(|(_, len)| len).sum();
        &self.data[start..start + FILES[at].1]
    }

    fn piece(&self, piece: usize) -> &[u8] {
        &self.data[piece * PIECE..self.data.len().min((piece + 1) * PIECE)]
    }

    async fn run(&self, verify_on_upload: bool) -> (Arc<ManagedTorrent>, Arc<TorrentStateLive>) {
        self.run_with(AddTorrentOptions { verify_on_upload, ..Default::default() }).await
    }

    async fn run_with(&self, options: AddTorrentOptions) -> (Arc<ManagedTorrent>, Arc<TorrentStateLive>) {
        let folder: &Path = &self.root.path().join("data");
        let handle = self
            .session
            .add_torrent(
                AddTorrent::from_bytes(self.torrent.clone()),
                Some(AddTorrentOptions {
                    overwrite: true,
                    output_folder: Some(folder.to_str().unwrap().to_owned()),
                    only_files: Some(CHOSEN.to_vec()),
                    ..options
                }),
            )
            .await
            .unwrap()
            .into_handle()
            .unwrap();
        let live = handle.live_wait_initializing(Duration::from_secs(20)).await.unwrap();
        (handle, live)
    }

    /// All of it was read, and the sums of the two pieces b shares are learnt and saved.
    async fn learnt(&self) {
        let (handle, live) = self.run(false).await;
        assert_eq!(have(&live), (0..10).collect::<Vec<_>>());
        let saved = || std::fs::read_to_string(self.state("border")).unwrap_or_default();
        for _ in 0..400 {
            if saved().contains("\"2\":{") && saved().contains("\"5\":{") {
                drop((handle, live));
                return self.stop().await;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("never learnt: {}", saved());
    }

    async fn border_saved_with(&self, what: &str) {
        let saved = || std::fs::read_to_string(self.state("border")).unwrap_or_default();
        for _ in 0..400 {
            if saved().contains(what) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("{what} is not in {}", saved());
    }

    /// Every file is to be read anew, as the user's check has it.
    async fn check_all(&self) -> (Arc<ManagedTorrent>, Arc<TorrentStateLive>) {
        self.session.clear_fastresume(self.id).await.ok();
        assert!(!self.state("bitv").exists());
        self.run(false).await
    }

    /// The map 2.7 leaves when a torrent is marked complete by hand: nothing of what is shared with
    /// b is in it.
    async fn marked_by_2_7(&self) {
        let own = vec![0b1100_0011, 0b1100_0000].into_boxed_slice();
        self.session.store_fastresume(self.id, own).await.unwrap();
    }

    /// The map another client has: every piece. Nothing was read here.
    async fn brought_over(&self) {
        let every = vec![0xff, 0xc0].into_boxed_slice();
        self.session.store_fastresume(self.id, every).await.unwrap();
    }

    async fn stop(&self) {
        self.session.forget_keep_fastresume(self.id.into()).await.unwrap();
    }
}

/// The pieces it lacks and asks nobody for.
fn held(live: &TorrentStateLive) -> Vec<u32> {
    let g = live.lock_read("test_held");
    let chunks = g.get_chunks().unwrap();
    (0..10).filter(|p| chunks.is_held(live.lengths.validate_piece_index(*p).unwrap())).collect()
}

/// They are read a second apart.
async fn has_in_time(live: &TorrentStateLive, pieces: &[usize]) {
    for _ in 0..400 {
        if have(live) == pieces {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(have(live), pieces);
}

fn have(live: &TorrentStateLive) -> Vec<usize> {
    let g = live.lock_read("test_have");
    g.get_chunks().unwrap().get_have_pieces().as_slice().iter_ones().collect()
}

/// A peer sends `bytes` for the piece. Whether it is whole then.
fn come(live: &TorrentStateLive, piece: u32, bytes: &[u8]) -> bool {
    let id = live.lengths.validate_piece_index(piece).unwrap();
    let block = live.lengths.iter_chunk_infos(id).next().unwrap();
    let peer = "127.0.0.1:1".parse().unwrap();
    live.write_block(peer, &Piece::from_data(piece, 0, bytes), &block).unwrap();
    live.check_written_piece(id).unwrap()
}

/// What is missing before the torrent is finished.
fn missing(handle: &ManagedTorrent) -> u64 {
    let stats = handle.stats();
    assert_eq!(stats.finished, stats.total_bytes == stats.progress_bytes);
    stats.total_bytes - stats.progress_bytes
}

/// The issue's case: a file left out is gone. The map loses the two pieces it lies in and nothing
/// is read; the torrent is finished; and that stays so over a restart and a check of every file, which
/// finds the parts of the chosen ones to be what they were.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_left_out_that_is_gone_costs_no_check_and_no_completeness() {
    let case = Case::new().await;
    case.learnt().await;
    std::fs::remove_file(case.file("b.bin")).unwrap();
    for round in 0..3 {
        let (handle, live) = case.run(true).await;
        let stats = handle.stats();
        assert_eq!(have(&live), [0, 1, 6, 7, 8, 9], "round {round}");
        // Every piece it has was taken from the map: not one was read.
        assert_eq!(handle.unverified_pieces(), 6);
        assert_eq!(missing(&handle), 0);
        assert_eq!((stats.file_progress[0], stats.file_progress[2]), (40_000, 60_000));
        assert!(!live.is_finished_and_no_active_streams(), "somebody may have the two");
        drop((handle, live));
        case.stop().await;
    }
    let (handle, live) = case.check_all().await;
    assert_eq!(have(&live), [0, 1, 6, 7, 8, 9]);
    assert_eq!((missing(&handle), handle.unverified_pieces(), handle.unproven_pieces()), (0, 0, 0));
    drop((handle, live));

    // Taken off the list for good, nothing of it stays.
    case.session.delete(case.id.into(), false).await.unwrap();
    case.session.forget_part_sums(case.id).await.unwrap();
    assert!(!case.state("border").exists() && !case.state("bitv").exists());
    case.session.stop().await;
}

/// Issue #62, the eight torrents of the reporter that were whole and were read again at every start,
/// 600 GB of them: how much of a file left out there is on the disk, its full length and the size of
/// a piece. What is there is the part of the piece it shares with the chosen file before it.
const READ_AGAIN: [(u64, u64, u64); 8] = [
    (15_820_908, 769_525_730, 16 << 20),
    (9_347_387, 300_317_863, 16 << 20),
    (458_217, 3_936_491_712, 8 << 20),
    (5_746_966, 1_933_309_649, 8 << 20),
    (3_907_226, 737_442_723, 16 << 20),
    (2_703_448, 2_069_133_144, 4 << 20),
    (714_425, 33_415_027, 4 << 20),
    (183_432, 290_303, 1 << 20),
];

/// Their saved maps are taken as they are, in the two ways a start takes one: with each piece hashed
/// before its first upload nothing is read, and else no more than a sample. The numbers of the table,
/// 64 times smaller.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_left_out_that_is_short_does_not_have_the_torrent_read_again() {
    use sha1w::ISha1;
    let case = Case::new().await;
    for (i, row) in READ_AGAIN.into_iter().enumerate() {
        let [there, full, piece] = <[u64; 3]>::from(row).map(|n| n / 64);
        // It ends in the second of its pieces, the one it shares.
        let chosen = noise(usize::try_from(2 * piece).unwrap());
        let own = usize::try_from(2 * piece - there).unwrap();
        let mut sums = Vec::new();
        for bytes in chosen.chunks(usize::try_from(piece).unwrap()) {
            let mut h = sha1w::Sha1::new();
            h.update(bytes);
            sums.extend(h.finish());
        }
        // Nobody asks for the other pieces of the file left out.
        let pieces = (own as u64 + full).div_ceil(piece);
        sums.resize(usize::try_from(pieces * 20).unwrap(), 0);
        let mut torrent = format!(
            "d4:infod5:filesld6:lengthi{own}e4:pathl5:a.bineed6:lengthi{full}e4:pathl5:b.zipeee\
             4:name5:case{i}12:piece lengthi{piece}e6:pieces{}:",
            sums.len()
        )
        .into_bytes();
        torrent.extend(sums);
        torrent.extend(b"ee");
        let folder = case.root.path().join(format!("case{i}"));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("a.bin"), &chosen[..own]).unwrap();
        std::fs::write(folder.join("b.zip"), &chosen[own..]).unwrap();
        let id = librqbit_core::torrent_metainfo::torrent_from_bytes(&torrent).unwrap().info_hash;
        let mut map = vec![0; usize::try_from(pieces.div_ceil(8)).unwrap()];
        map[0] = 0b1100_0000;
        case.session.store_fastresume(id, map.into_boxed_slice()).await.unwrap();
        // A map made anew has another date than this one.
        let saved = case.root.path().join("state").join(format!("{id:?}.bitv"));
        let long_ago = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(&saved).unwrap().set_modified(long_ago).unwrap();
        for verify_on_upload in [true, false] {
            let options = AddTorrentOptions {
                overwrite: true,
                output_folder: Some(folder.to_str().unwrap().to_owned()),
                only_files: Some(vec![0]),
                verify_on_upload,
                ..Default::default()
            };
            let added = case.session.add_torrent(AddTorrent::from_bytes(torrent.clone()), Some(options));
            let handle = added.await.unwrap().into_handle().unwrap();
            let live = handle.live_wait_initializing(Duration::from_secs(20)).await.unwrap();
            assert_eq!((have(&live), missing(&handle)), (vec![0, 1], 0), "{row:?}");
            assert_eq!(handle.unverified_pieces(), if verify_on_upload { 2 } else { 0 }, "{row:?}");
            let made = std::fs::metadata(&saved).unwrap().modified().unwrap();
            assert_eq!(made, long_ago, "{row:?}: every piece was read");
            drop((handle, live));
            case.session.forget_keep_fastresume(id.into()).await.unwrap();
        }
    }
    case.session.stop().await;
}

/// A check the user asks for calls nothing whole that is not: the part a chosen file has in a piece
/// that cannot be put together is wrong, however whole the rest of the file is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_finds_the_damage_in_a_border_piece_without_its_neighbour() {
    let case = Case::new().await;
    case.learnt().await;
    std::fs::remove_file(case.file("b.bin")).unwrap();
    let mut a = case.whole("a.bin").to_vec();
    a[39_999] ^= 0xff;
    std::fs::write(case.file("a.bin"), &a).unwrap();
    // The very moment the file left out is missed the part is asked too, and nothing else is read.
    let (handle, live) = case.run(true).await;
    assert_eq!((missing(&handle), handle.unverified_pieces()), (PIECE as u64, 6));
    assert_eq!(handle.stats().file_progress[0], 32_768);
    drop((handle, live));
    case.stop().await;
    let (handle, live) = case.check_all().await;
    assert_eq!(have(&live), [0, 1, 6, 7, 8, 9]);
    assert_eq!(missing(&handle), PIECE as u64, "the piece a.bin ends in, not the one c.bin begins in");
    assert_eq!(handle.unproven_pieces(), 0, "it is known to be wrong");
    // Mended, it is whole, and the next check says so without the other file.
    std::fs::write(case.file("a.bin"), case.whole("a.bin")).unwrap();
    drop((handle, live));
    case.stop().await;
    let (handle, live) = case.check_all().await;
    assert_eq!(missing(&handle), 0);
    drop((handle, live));
    case.session.stop().await;
}

/// Brought over with a map of another client, the file left out gone already: the map is believed, as
/// for every other piece. A check has nothing to go by, and says neither that the files are whole nor
/// that they are not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_was_never_whole_here_is_not_proven_by_a_check() {
    let case = Case::new().await;
    case.brought_over().await;
    std::fs::remove_file(case.file("b.bin")).unwrap();
    let (handle, live) = case.run(true).await;
    assert_eq!((missing(&handle), handle.unproven_pieces()), (0, 0));
    drop((handle, live));
    case.stop().await;
    for _ in 0..2 {
        let (handle, live) = case.check_all().await;
        assert_eq!(have(&live), [0, 1, 6, 7, 8, 9]);
        assert_eq!((missing(&handle), handle.unproven_pieces()), (2 * PIECE as u64, 2));
        drop((handle, live));
        case.stop().await;
    }
    // Something else is missing too: then it is an unfinished torrent like any.
    let c = std::fs::OpenOptions::new().write(true).open(case.file("c.bin")).unwrap();
    c.set_len(59_999).unwrap();
    let (handle, live) = case.check_all().await;
    assert_eq!(handle.unproven_pieces(), 0);
    drop((handle, live));
    case.session.stop().await;
}

/// What "does not fit the files" still means: a chosen file cut short, grown or damaged.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chosen_file_that_is_not_the_one_it_was_is_read_and_missed() {
    let case = Case::new().await;
    case.learnt().await;
    std::fs::remove_file(case.file("b.bin")).unwrap();
    let c = std::fs::OpenOptions::new().write(true).open(case.file("c.bin")).unwrap();
    c.set_len(59_999).unwrap();
    let (handle, live) = case.run(true).await;
    // Read, all of it. Its last piece is bad; its first bytes and a.bin are what they were.
    assert_eq!(have(&live), [0, 1, 6, 7, 8]);
    assert_eq!(handle.unverified_pieces(), 0);
    assert_eq!(missing(&handle), case.piece(9).len() as u64);
    assert_eq!(handle.stats().file_progress[0], 40_000);
    drop((handle, live));
    case.stop().await;

    // Damaged, its size right: a sample of its own pieces finds it as before.
    std::fs::write(case.file("c.bin"), vec![7; 60_000]).unwrap();
    case.brought_over().await;
    let (handle, live) = case.run(false).await;
    assert_eq!(have(&live), [0, 1]);
    assert_eq!(handle.stats().file_progress[0], 40_000);
    assert!(missing(&handle) > 60_000);
    drop((handle, live));
    case.session.stop().await;
}

/// A file left out that holds anything else takes only its pieces with it, found by the sample. Whose
/// the damage is the sums say; without them nobody can.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_left_out_with_other_bytes_is_no_reason_to_read_the_others() {
    for is_learnt in [true, false] {
        let case = Case::new().await;
        if is_learnt {
            case.learnt().await;
        } else {
            case.brought_over().await;
        }
        std::fs::write(case.file("b.bin"), vec![9; 50_000]).unwrap();
        let (handle, live) = case.run(false).await;
        assert_eq!(have(&live), [0, 1, 6, 7, 8, 9]);
        assert_eq!(missing(&handle), if is_learnt { 0 } else { 2 * PIECE as u64 });
        drop((handle, live));
        case.stop().await;

        // Longer than it can be: another file, and its pieces are not taken at all.
        std::fs::write(case.file("b.bin"), vec![9; 50_001]).unwrap();
        case.brought_over().await;
        let (handle, live) = case.run(true).await;
        assert_eq!(have(&live), [0, 1, 6, 7, 8, 9]);
        assert_eq!(handle.unverified_pieces(), 6, "nothing was read");
        assert_eq!(missing(&handle), 0);
        drop((handle, live));
        case.session.stop().await;
    }
}

/// Issue #62: the map lacks what a and c share with b, and all of it is on the disk but the end of b, as
/// in the `.!qB` file of a file left out. What is there is asked of nobody before it is read; what is not
/// is asked for at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_piece_that_is_on_the_disk_is_read_before_anybody_is_asked() {
    let case = Case::new().await;
    case.marked_by_2_7().await;
    std::fs::write(case.file("b.bin"), &case.whole("b.bin")[..9_152]).unwrap();
    case.session.hold_quiet_reads(true);
    let (handle, live) = case.run(true).await;
    assert_eq!((held(&live), have(&live)), (vec![2], vec![0, 1, 6, 7, 8, 9]));
    assert_eq!(missing(&handle), 2 * PIECE as u64);
    assert!(!handle.waits_for_its_own_reads(), "the other one is not here");
    // Paused and running again it still is not known.
    case.session.pause(&handle).await.unwrap();
    case.session.unpause(&handle).await.unwrap();
    let live = handle.live_wait_initializing(Duration::from_secs(20)).await.unwrap();
    assert_eq!(held(&live), [2]);
    case.session.hold_quiet_reads(false);
    has_in_time(&live, &[0, 1, 2, 6, 7, 8, 9]).await;
    assert_eq!(missing(&handle), PIECE as u64);
    assert!(held(&live).is_empty());
    // Hashed just now: it goes to peers without another look.
    assert_eq!(handle.unverified_pieces(), 6);
    drop((handle, live));
    case.stop().await;
    // And it is in the map for the next start.
    case.session.hold_quiet_reads(true);
    let (handle, live) = case.run(true).await;
    assert_eq!((held(&live), have(&live)), (vec![], vec![0, 1, 2, 6, 7, 8, 9]));
    drop((handle, live));
    case.session.stop().await;
}

/// A piece that is not whole is asked for after that one read, and no start reads it again. Nor does a
/// check of every file leave anything to read.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_piece_that_is_not_whole_is_read_once() {
    let case = Case::new().await;
    case.marked_by_2_7().await;
    let mut b = case.whole("b.bin").to_vec();
    b[100] ^= 0xff;
    std::fs::write(case.file("b.bin"), &b).unwrap();
    let (handle, live) = case.run(true).await;
    has_in_time(&live, &[0, 1, 5, 6, 7, 8, 9]).await;
    assert!(held(&live).is_empty());
    assert_eq!(missing(&handle), PIECE as u64);
    case.border_saved_with("\"read\":[2]").await;
    drop((handle, live));
    case.stop().await;
    case.session.hold_quiet_reads(true);
    let (handle, live) = case.run(true).await;
    assert_eq!((held(&live), missing(&handle)), (vec![], PIECE as u64));
    drop((handle, live));
    case.stop().await;
    let (handle, live) = case.check_all().await;
    assert_eq!((held(&live), missing(&handle)), (vec![], PIECE as u64));
    drop((handle, live));
    case.session.stop().await;
}

/// Marked complete by hand: the chosen files are whole, so the torrent is, whatever there is of b. What
/// of the shared pieces is on the disk is found all the same, and what is not takes nothing back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn marked_by_hand_it_is_complete_from_the_start() {
    let whole = [0, 1, 6, 7, 8, 9];
    for (b, found) in [(9_152, vec![2]), (0, vec![]), (50_000, vec![2, 5])] {
        let case = Case::new().await;
        case.marked_by_2_7().await;
        std::fs::write(case.file("b.bin"), &case.whole("b.bin")[..b]).unwrap();
        if b == 0 {
            std::fs::remove_file(case.file("b.bin")).unwrap();
        }
        case.session.hold_quiet_reads(true);
        let (handle, live) = case.run(true).await;
        let on_disk = |i: usize| std::fs::metadata(case.file(FILES[i].0)).ok().map(|m| m.len());
        let said = handle.made_by_hand(Some(&CHOSEN), on_disk, None).unwrap();
        drop((handle, live));
        case.stop().await;
        case.session.store_hand_made(case.id, said).await.unwrap();
        for _ in 0..2 {
            let (handle, live) = case
                .run_with(AddTorrentOptions {
                    verify_on_upload: true,
                    saved_bitfield_unchecked: true,
                    ..Default::default()
                })
                .await;
            assert_eq!((missing(&handle), held(&live)), (0, found.clone()), "{b}");
            assert_eq!(have(&live), whole);
            drop((handle, live));
            case.stop().await;
        }
        let (handle, live) = case.run(true).await;
        case.session.hold_quiet_reads(false);
        let mut all: Vec<usize> = found.iter().map(|p| *p as usize).chain(whole).collect();
        all.sort_unstable();
        has_in_time(&live, &all).await;
        assert_eq!(missing(&handle), 0);
        drop((handle, live));
        case.session.stop().await;
    }
}

/// A sum knows better than a person.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_mark_by_hand_does_not_make_a_damaged_part_whole() {
    let case = Case::new().await;
    case.learnt().await;
    std::fs::remove_file(case.file("b.bin")).unwrap();
    let mut a = case.whole("a.bin").to_vec();
    a[39_000] ^= 0xff;
    std::fs::write(case.file("a.bin"), &a).unwrap();
    let (handle, live) = case.run(true).await;
    let on_disk = |i: usize| std::fs::metadata(case.file(FILES[i].0)).ok().map(|m| m.len());
    let said = handle.made_by_hand(Some(&CHOSEN), on_disk, None).unwrap();
    drop((handle, live));
    case.stop().await;
    case.session.store_hand_made(case.id, said).await.unwrap();
    let (handle, live) = case.run(true).await;
    assert_eq!(missing(&handle), PIECE as u64);
    drop((handle, live));
    case.session.stop().await;
}

/// A part nobody can vouch for is somebody's all the same: a peer that sends damaged bytes for the
/// piece writes nothing over it, also after a restart, and one that sends the right ones completes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_part_that_is_not_proven_is_not_written_over_either() {
    let case = Case::new().await;
    case.brought_over().await;
    std::fs::remove_file(case.file("b.bin")).unwrap();
    drop(case.check_all().await);
    case.stop().await;
    for round in 0..2 {
        let (handle, live) = case.run(true).await;
        assert_eq!(missing(&handle), 2 * PIECE as u64, "round {round}");
        assert!(!come(&live, 2, &vec![3; PIECE]));
        assert!(std::fs::read(case.file("a.bin")).unwrap() == case.whole("a.bin"));
        drop((handle, live));
        case.stop().await;
    }
    let (handle, live) = case.run(true).await;
    assert!(come(&live, 2, case.piece(2)));
    assert!(std::fs::read(case.file("a.bin")).unwrap() == case.whole("a.bin"));
    drop((handle, live));
    case.session.stop().await;
}

/// Pieces that go bad while the torrent runs: the read that learns the sums sees it, and the piece is
/// not offered any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_damaged_border_piece_is_found_when_its_sums_are_learnt() {
    let case = Case::new().await;
    case.brought_over().await;
    let mut a = case.whole("a.bin").to_vec();
    a[39_000] ^= 0xff;
    std::fs::write(case.file("a.bin"), &a).unwrap();
    let (handle, live) = case.run(true).await;
    for _ in 0..400 {
        if !have(&live).contains(&2) {
            assert_eq!(missing(&handle), PIECE as u64);
            drop((handle, live));
            return case.session.stop().await;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the piece is still offered");
}

/// The piece comes from a peer: only the part of the file left out is written, whatever is sent,
/// unless the hash says that the chosen file is the one that is wrong.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_border_piece_that_comes_never_harms_a_chosen_file() {
    let case = Case::new().await;
    case.brought_over().await;
    std::fs::remove_file(case.file("b.bin")).unwrap();
    let (handle, live) = case.run(false).await;
    let come = |bytes: &[u8]| come(&live, 2, bytes);
    let read = |name: &str| std::fs::read(case.file(name)).unwrap();

    // Junk: a.bin stays as it is.
    assert!(!come(&vec![3; PIECE]));
    assert!(read("a.bin") == case.whole("a.bin"));
    // The right bytes for b.bin and junk for a.bin: whole all the same.
    let mut half = case.piece(2).to_vec();
    half[..100].fill(3);
    assert!(come(&half));
    assert!(read("a.bin") == case.whole("a.bin"));
    // a.bin turns out to be damaged there: what came mends it.
    let mut damaged = case.whole("a.bin").to_vec();
    damaged[39_000] ^= 0xff;
    std::fs::write(case.file("a.bin"), &damaged).unwrap();
    assert!(!come(&vec![3; PIECE]));
    assert!(read("a.bin") == damaged, "not with junk");
    assert!(come(case.piece(2)));
    assert!(read("a.bin") == case.whole("a.bin"));
    assert!(read("b.bin")[..9_152] == case.whole("b.bin")[..9_152]);
    drop((handle, live));
    case.session.stop().await;
}

/// The bytes of the file left out are back on the disk: they are read, and nothing is downloaded.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_part_that_is_back_is_read_again() {
    let case = Case::new().await;
    case.brought_over().await;
    std::fs::remove_file(case.file("b.bin")).unwrap();
    drop(case.run(true).await);
    case.stop().await;
    std::fs::write(case.file("b.bin"), &case.whole("b.bin")[..20_000]).unwrap();
    let (handle, live) = case.run(true).await;
    assert!(handle.stats().finished);
    has_in_time(&live, &[0, 1, 2, 6, 7, 8, 9]).await;
    assert!(handle.stats().finished);
    drop((handle, live));
    case.stop().await;
    std::fs::write(case.file("b.bin"), case.whole("b.bin")).unwrap();
    let (handle, live) = case.run(true).await;
    has_in_time(&live, &[0, 1, 2, 5, 6, 7, 8, 9]).await;
    assert!(live.is_finished_and_no_active_streams());
    // Nothing is claimed of them any more.
    case.border_saved_with("\"lacking\":{}").await;
    drop((handle, live));
    case.session.stop().await;
}
