//! BoltTorrent (issue #42): a check of chosen files of a torrent that runs, is paused or was not
//! checked yet: only the pieces it read change, and the torrent goes on meanwhile.

use librqbit_core::torrent_metainfo::NameRules;

use super::*;
use crate::{AskedPiece, FoundPiece, PieceRead, ReadOnlyCheck};

fn reader(r: &Release, place: &Place) -> ReadOnlyCheck {
    let files = place.files();
    ReadOnlyCheck::new(r.torrent.clone(), NameRules::Utf8, |_, rel| {
        Some(files.join(rel)).filter(|p| p.exists())
    })
    .unwrap()
}

/// Reads these pieces and tells the torrent, as the program does.
fn check(
    r: &Release,
    place: &Place,
    handle: &ManagedTorrentHandle,
    pieces: impl IntoIterator<Item = u32>,
) -> Vec<FoundPiece> {
    let read = reader(r, place);
    let found: Vec<FoundPiece> = pieces
        .into_iter()
        .map(|piece| match handle.ask_piece(piece).unwrap().unwrap() {
            AskedPiece::Read(asked) => {
                let whole = read.read_piece(piece).unwrap() == PieceRead::Whole;
                handle.settle_piece(asked, Some(whole))
            }
            AskedPiece::OnItsWay => panic!("piece {piece} is on its way"),
        })
        .collect();
    let any = |what| found.contains(&what);
    handle.files_checked(any(FoundPiece::Lost), any(FoundPiece::Gained));
    found
}

fn have(handle: &ManagedTorrentHandle) -> BTreeSet<usize> {
    let (bits, count) = handle.have_pieces().unwrap();
    (0..count as usize).filter(|i| bits[i / 8] & (0x80 >> (i % 8)) != 0).collect()
}

/// The saved bitfield once it is this.
async fn saved_as(place: &Place, handle: &ManagedTorrentHandle, pieces: BTreeSet<usize>) {
    let path = place.saved().join(format!("{:?}.bitv", handle.info_hash()));
    wait_for("the pieces are saved", SOON, || {
        std::fs::read(&path).is_ok_and(|bits| {
            (0..PIECES).filter(|i| bits[i / 8] & (0x80 >> (i % 8)) != 0).collect::<BTreeSet<_>>()
                == pieces
        })
    })
    .await;
}

/// A download that has all of its files, checked and live.
async fn seeding(r: &Release, place: &Place) -> (Arc<Session>, ManagedTorrentHandle) {
    for name in NAMES {
        place.put(r, name, None);
    }
    let session = session_with(&place.files(), |o| {
        o.fastresume = true;
        o.disable_persistence_restore = true;
        o.persistence = Some(SessionPersistenceConfig::Json { folder: Some(place.saved()) });
    })
    .await;
    let (handle, _) = place.add(&session, r).await;
    session.unpause(&handle).await.unwrap();
    wait_for("it seeds", SOON, || handle.stats().finished && handle.live().is_some()).await;
    (session, handle)
}

/// Issue #42 in a torrent that seeds: the damaged piece of the chosen file is not here any more,
/// for the peers, the counts and the saved bitfield, and it is downloaded again. A damaged piece of
/// a file nobody asked about stays as it was. The others are offered all along.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_damaged_piece_of_the_chosen_file_is_taken_back_and_comes_again() {
    let r = release().await;
    let place = Place::new();
    let (session, handle) = seeding(&r, &place).await;
    place.damage("a.bin", 2 * PIECE + 5);
    place.damage("c.bin", 3 * PIECE + 5);

    use FoundPiece::{Confirmed, Gained, Lost};
    assert_eq!(check(&r, &place, &handle, 0..5), [Confirmed, Confirmed, Lost, Confirmed, Confirmed]);
    let but_2 = set((0..PIECES).filter(|p| *p != 2));
    assert_eq!(have(&handle), but_2);
    let stats = handle.stats();
    assert!(!stats.finished);
    assert_eq!(stats.progress_bytes, r.data.len() as u64 - P);
    assert_eq!(stats.file_progress, [65636 - P, 49152, 81920]);
    saved_as(&place, &handle, but_2.clone()).await;

    // A peer that connects now hears the truth, and is asked for that piece only.
    let mut seed = peer(&session, &handle).await;
    loop {
        if let Message::Bitfield(bits) = seed.next(SOON).await.unwrap() {
            assert_eq!(bits.as_ref()[0], 0b1101_1111);
            break;
        }
    }
    seed.offer_all(PIECES).await;
    assert_eq!(feed(&mut seed, &r, 1).await, set([2]));
    wait_for("it is whole again", SOON, || handle.stats().finished).await;
    saved_as(&place, &handle, set(0..PIECES)).await;
    // Asked again: all is well, and nothing changes.
    assert_eq!(check(&r, &place, &handle, 0..5), [Confirmed; 5]);
    assert_eq!(have(&handle), set(0..PIECES));
    assert!(!check(&r, &place, &handle, [2]).contains(&Gained));
    session.stop().await;
}

/// While it downloads: a piece that may be on the disk is asked of nobody while it is read, one on
/// its way is left to the download, and one found whole is told to the peers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pieces_being_read_are_not_downloaded_and_the_others_are() {
    let r = release().await;
    let place = Place::new();
    let session = session_with(&place.files(), |o| {
        o.fastresume = true;
        o.disable_persistence_restore = true;
        o.persistence = Some(SessionPersistenceConfig::Json { folder: Some(place.saved()) });
    })
    .await;
    let (handle, disk) = place.add(&session, &r).await;
    session.unpause(&handle).await.unwrap();
    wait_for("it downloads", SOON, || handle.live().is_some()).await;

    // Its first file is copied in by hand while it runs. The pieces 0 to 3 are its own.
    place.put(&r, "a.bin", None);
    handle.hold_for_check(0..4);
    let mut watcher = peer(&session, &handle).await;
    let mut seed = peer(&session, &handle).await;
    seed.offer_all(PIECES).await;
    // One request is taken and not answered: that piece is on its way.
    let late = loop {
        if let Message::Request(req) = seed.next(SOON).await.unwrap() {
            break req;
        }
    };
    assert!(late.index >= 4, "asked for piece {}, which is about to be read", late.index);
    assert!(matches!(handle.ask_piece(late.index).unwrap(), Some(AskedPiece::OnItsWay)));
    assert_eq!(check(&r, &place, &handle, 0..4), [FoundPiece::Gained; 4]);
    let mut told = BTreeSet::new();
    while told.len() < 4 {
        if let Message::Have(piece) = watcher.next(SOON).await.unwrap() {
            told.insert(piece as usize);
        }
    }
    assert_eq!(told, set(0..4));

    seed.answer(&late, &r.data).await;
    let mut came = feed(&mut seed, &r, PIECES - 5).await;
    came.insert(late.index as usize);
    assert_eq!(came, set(4..PIECES));
    wait_for("it is finished", SOON, || handle.stats().finished).await;
    assert_eq!(*disk.written.lock(), set(4..PIECES), "nothing was written over the file");
    place.assert_whole(&r);

    // Not read after all: they are wanted as before.
    place.damage("b.bin", PIECE);
    let lost = check(&r, &place, &handle, [5]);
    assert_eq!(lost, [FoundPiece::Lost]);
    handle.hold_for_check([5]);
    handle.files_checked(false, false);
    let mut seed = peer(&session, &handle).await;
    seed.offer_all(PIECES).await;
    assert_eq!(feed(&mut seed, &r, 1).await, set([5]));
    session.stop().await;
}

/// A paused torrent stays paused, and its saved pieces are the ones found. What was read before it
/// ran again counts for nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paused_torrent_is_checked_and_stays_paused() {
    let r = release().await;
    let place = Place::new();
    let (session, handle) = seeding(&r, &place).await;
    session.pause(&handle).await.unwrap();
    place.damage("b.bin", PIECE);
    assert_eq!(check(&r, &place, &handle, [5, 6]), [FoundPiece::Lost, FoundPiece::Confirmed]);
    assert!(handle.live().is_none() && handle.is_paused());
    saved_as(&place, &handle, set((0..PIECES).filter(|p| *p != 5))).await;
    // Mended by hand.
    place.put(&r, "b.bin", None);
    let Some(AskedPiece::Read(stale)) = handle.ask_piece(5).unwrap() else { panic!() };
    assert_eq!(check(&r, &place, &handle, [5]), [FoundPiece::Gained]);
    assert!(handle.stats().finished && handle.live().is_none());
    saved_as(&place, &handle, set(0..PIECES)).await;
    session.unpause(&handle).await.unwrap();
    is_live(&handle).await;
    assert_eq!(handle.settle_piece(stale, Some(false)), FoundPiece::AskAgain);
    assert_eq!(have(&handle), set(0..PIECES));
    // One that could not be read stays what it was.
    let Some(AskedPiece::Read(asked)) = handle.ask_piece(5).unwrap() else { panic!() };
    handle.settle_piece(asked, None);
    assert_eq!(have(&handle), set(0..PIECES));
    session.stop().await;
}

/// A torrent whose own check has not begun: what is saved of its pieces changes for those read
/// and for no other, in each of the forms it can have, and one nobody has read is never saved as
/// missing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_saved_pieces_change_only_where_they_were_read() {
    let r = release().await;
    let place = Place::new();
    let session = session_with(&place.files(), |o| {
        o.fastresume = true;
        o.disable_persistence_restore = true;
        o.persistence = Some(SessionPersistenceConfig::Json { folder: Some(place.saved()) });
    })
    .await;
    let (handle, _) = place.add(&session, &r).await;
    let id = handle.info_hash();
    let count = PIECES as u32;
    assert!(handle.ask_piece(0).unwrap().is_none(), "its own check says what it has");
    // Nothing is known, and nothing is made where that was not asked for.
    session.note_checked_pieces(id, count, &[(1, true)], false).await.unwrap();
    assert!(!place.has_saved("part") && !place.has_saved("bitv"));
    let part = || {
        let mut saved = std::fs::read(place.saved().join(format!("{id:?}.part"))).unwrap();
        // The bits past the last piece say nothing.
        *saved.last_mut().unwrap() &= 0b1111_1000;
        saved.split_off(8)
    };
    session.note_checked_pieces(id, count, &[(1, true), (2, false)], true).await.unwrap();
    assert_eq!(part(), [0b0100_0000, 0, 0b0010_0000, 0], "here, then missing");
    session.note_checked_pieces(id, count, &[(1, false), (9, true)], true).await.unwrap();
    assert_eq!(part(), [0, 0b0100_0000, 0b0110_0000, 0]);
    assert!(session.load_fastresume(id).await.unwrap().is_none());
    // All of them read: a plain bitfield.
    let all: Vec<(u32, bool)> = (0..count).map(|p| (p, p != 3)).collect();
    session.note_checked_pieces(id, count, &all, true).await.unwrap();
    assert!(!place.has_saved("part"));
    let saved = || async { session.load_fastresume(id).await.unwrap().unwrap().to_vec() };
    assert_eq!(saved().await, [0b1110_1111, 0b1111_1000]);
    // A plain one stays plain, and the others stay as it says.
    session.note_checked_pieces(id, count, &[(3, true), (4, false)], false).await.unwrap();
    assert_eq!(saved().await, [0b1111_0111, 0b1111_1000]);
    session.stop().await;
}

/// The pieces taken on trust (issue #21) that the check confirmed need no hash before their first
/// upload.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confirmed_pieces_are_not_hashed_again_before_they_go_out() {
    let r = release().await;
    let place = Place::new();
    for name in NAMES {
        place.put(&r, name, None);
    }
    let session = session_with(&place.files(), |o| {
        o.fastresume = true;
        o.disable_persistence_restore = true;
        o.persistence = Some(SessionPersistenceConfig::Json { folder: Some(place.saved()) });
    })
    .await;
    let id = {
        let (handle, _) = place.add(&session, &r).await;
        let id = handle.info_hash();
        session.forget_keep_fastresume(id.into()).await.unwrap();
        id
    };
    session.store_fastresume(id, Box::new([0xff, 0xf8])).await.unwrap();
    let handle = session
        .add_torrent(
            AddTorrent::from_bytes(r.torrent.clone()),
            Some(AddTorrentOptions {
                output_folder: Some(place.files().to_str().unwrap().to_owned()),
                overwrite: true,
                verify_on_upload: true,
                ..Default::default()
            }),
        )
        .await
        .unwrap()
        .into_handle()
        .unwrap();
    is_live(&handle).await;
    assert_eq!(handle.unverified_pieces(), PIECES as u32);
    place.damage("a.bin", 5);
    let found = check(&r, &place, &handle, 0..5);
    assert_eq!(found[0], FoundPiece::Lost);
    assert_eq!(found[1..], [FoundPiece::Confirmed; 4]);
    assert_eq!(handle.unverified_pieces(), PIECES as u32 - 5);
    assert!(handle.take_upload_check_failures().is_empty(), "no reason for a full check");
    session.stop().await;
}

/// A torrent that only seeds (Air) never downloads: a damaged piece stops it, with the error its
/// own check would give, and its files stay as they are.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_damaged_piece_stops_a_torrent_that_only_seeds() {
    let r = release().await;
    let place = Place::new();
    for name in NAMES {
        place.put(&r, name, None);
    }
    let session = session_with(&place.files(), |_| {}).await;
    let handle = session
        .add_torrent(
            AddTorrent::from_bytes(r.torrent.clone()),
            Some(AddTorrentOptions {
                output_folder: Some(place.files().to_str().unwrap().to_owned()),
                overwrite: true,
                seed_only: true,
                ..Default::default()
            }),
        )
        .await
        .unwrap()
        .into_handle()
        .unwrap();
    is_live(&handle).await;
    assert_eq!(check(&r, &place, &handle, [0]), [FoundPiece::Confirmed]);
    place.damage("a.bin", 5);
    let damaged = std::fs::read(place.files().join("a.bin")).unwrap();
    assert_eq!(check(&r, &place, &handle, [0]), [FoundPiece::Lost]);
    let stats = handle.stats();
    assert!(matches!(stats.state, TorrentStatsState::Error));
    assert!(stats.error.unwrap().starts_with("The files do not match the torrent: verified"));
    assert!(handle.ask_piece(1).unwrap().is_none());
    assert_eq!(std::fs::read(place.files().join("a.bin")).unwrap(), damaged);
    session.stop().await;
}

/// The check of the rest (issue #32) stands aside for the chosen files, and goes on after them
/// without reading again what it had read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_check_of_the_rest_stands_aside() {
    let r = release().await;
    let place = Place::new();
    place.put(&r, "a.bin", None);
    place.put(&r, "c.bin", None);
    let (session, handle, disk, slot) = place.open(&r).await;
    is_live(&handle).await;
    disk.hold_after.store(2, Ordering::SeqCst);
    assert!(handle.check_rest());
    drop(slot);
    wait_for("two are read", SOON, || unread(&handle) < r.data.len() as u64 && disk.reads.load(Ordering::SeqCst) >= 2).await;
    handle.rest_stands_aside();
    disk.hold_after.store(0, Ordering::SeqCst);
    wait_for("it stopped", SOON, || handle.stats().rest.is_some_and(|r| !r.checking)).await;
    let left = unread(&handle);
    assert!(left > 0);
    // Pieces nobody has read yet are read for the chosen file.
    use FoundPiece::Gained;
    assert_eq!(check(&r, &place, &handle, [11, 12]), [Gained; 2]);
    assert!(unread(&handle) < left);
    disk.read.lock().clear();
    assert!(handle.check_rest());
    wait_for("all is read", SOON, || unread(&handle) == 0).await;
    assert!(disk.read.lock().is_disjoint(&set([0, 1, 11, 12])), "{:?}", disk.read.lock());
    assert_eq!(have(&handle), set([0, 1, 2, 3, 8, 9, 10, 11, 12]));
    session.stop().await;
}
