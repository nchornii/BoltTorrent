//! Issues #21 and #29. Exercise the same queued request and callback as the peer writer, without
//! a socket, and the check that takes a saved bitfield on trust. Every file is a temporary one.

use std::{path::Path, sync::Arc, time::Duration};

use librqbit_core::{constants::CHUNK_SIZE, lengths::ChunkInfo};
use peer_binary_protocol::Request;

use super::{PeerConnectionHandler, PieceTracker, WriterRequest, v2_hashes::tests::serving};
use crate::{
    AddTorrentOptions, Session, SessionOptions, SessionPersistenceConfig, TorrentFormat,
    TorrentMetadata,
    bitv::BitV,
    chunk_tracker::{ChunkTracker, compute_selected_pieces},
    storage::{TorrentStorage, readonly::ReadOnlyStorage},
    torrent_state::upload_gate::{self, Claim, UploadGate},
    type_aliases::BF,
};

/// The first upload of a piece taken on trust, as the peer writer gets it: the requested block
/// exactly as the hash read it.
fn verified_block(
    meta: &TorrentMetadata,
    files: &dyn TorrentStorage,
    chunk: &ChunkInfo,
) -> anyhow::Result<Vec<u8>> {
    upload_gate::verified_block(meta, files, chunk.piece_index, Some(chunk))
        .map(|block| block.expect("a block was asked for"))
}

// Two real files in a temporary directory. In v1 the second block spans both files and
// the final piece is 18 bytes. BEP 52 layouts instead pad the first file to a piece.
async fn fixture(dir: &Path, format: TorrentFormat) -> TorrentMetadata {
    std::fs::write(dir.join("a.bin"), vec![1; CHUNK_SIZE as usize + 7]).unwrap();
    std::fs::write(dir.join("b.bin"), vec![2; CHUNK_SIZE as usize + 11]).unwrap();
    let created = crate::create_torrent(
        dir,
        crate::CreateTorrentOptions {
            piece_length: Some(2 * CHUNK_SIZE),
            format,
            ..Default::default()
        },
        &crate::spawn_utils::BlockingSpawner::new(1),
    )
    .await
    .unwrap();
    let torrent = created.as_info();
    let mut info = torrent.info.data.clone().validate().unwrap();
    info.attach_piece_layers(torrent.piece_layers.as_ref())
        .unwrap();
    TorrentMetadata::new(info, created.as_bytes().unwrap(), Default::default()).unwrap()
}

fn open_files(meta: &TorrentMetadata, dir: &Path) -> ReadOnlyStorage {
    ReadOnlyStorage::at(
        meta.file_infos
            .iter()
            .map(|f| (!f.attrs.padding).then(|| dir.join(&f.relative_filename)))
            .collect(),
    )
}

fn block(meta: &TorrentMetadata, piece: u32, index: usize) -> ChunkInfo {
    let lengths = meta.lengths();
    lengths
        .iter_chunk_infos(lengths.validate_piece_index(piece).unwrap())
        .nth(index)
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn first_upload_returns_only_the_requested_verified_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let meta = fixture(dir.path(), TorrentFormat::V1).await;
    let files = open_files(&meta, dir.path());
    let shared = verified_block(&meta, &files, &block(&meta, 0, 1)).unwrap();
    assert_eq!(shared.len(), CHUNK_SIZE as usize);
    assert_eq!(&shared[..7], &[1; 7]);
    assert!(shared[7..].iter().all(|&b| b == 2));
    let tail = block(&meta, 1, 0);
    assert_eq!(verified_block(&meta, &files, &tail).unwrap(), [2; 18]);
    let oversized = ChunkInfo {
        size: CHUNK_SIZE,
        ..tail
    };
    assert!(verified_block(&meta, &files, &oversized).is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn damage_in_another_block_or_file_withholds_the_first_block() {
    let dir = tempfile::tempdir().unwrap();
    let meta = fixture(dir.path(), TorrentFormat::V1).await;
    let request = block(&meta, 0, 0);
    let read = || verified_block(&meta, &open_files(&meta, dir.path()), &request);
    assert_eq!(read().unwrap(), vec![1; CHUNK_SIZE as usize]);
    // The requested bytes in a.bin never change. The last part of the piece is in b.bin.
    let path = dir.path().join("b.bin");
    let mut bad = std::fs::read(&path).unwrap();
    bad[0] ^= 1;
    std::fs::write(&path, bad).unwrap();
    let mismatch = read().unwrap_err();
    assert!(mismatch.to_string().contains("piece 0 hash mismatch"));
    std::fs::write(&path, [2; 8]).unwrap();
    let error = read().unwrap_err();
    assert!(format!("{error:#}").contains("b.bin"));
}

// Issues #29 and #34 share the distinction between selection and availability. Merely
// skipping b.bin must not pretend its bytes are gone, even for its unshared last piece.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn skipping_a_file_keeps_its_have_bits_until_explicit_revocation() {
    let dir = tempfile::tempdir().unwrap();
    let meta = fixture(dir.path(), TorrentFormat::V1).await;
    let infos = &meta.file_infos;
    let lengths = *meta.lengths();
    let all = compute_selected_pieces(&lengths, |_| true, infos);
    let mut chunks = ChunkTracker::new(all.clone().into_dyn(), all, lengths, infos).unwrap();
    let shared = block(&meta, 0, 1);
    let exclusive = block(&meta, 1, 0);

    chunks.update_only_files(infos, &[0].into()).unwrap();
    let selected = chunks.get_selected_pieces().clone();
    assert_eq!(selected.as_bytes(), &[0b1000_0000]);
    chunks.mark_piece_broken_if_not_have(exclusive.piece_index);
    assert!(chunks.is_chunk_ready_to_upload(&exclusive));
    assert_eq!(chunks.get_have_pieces().as_bytes(), &[0b1100_0000]);

    // Rebuild from a hypothetical post-removal bitfield, entirely in memory. The neighbour
    // is complete only if the shared bytes of b.bin are still readable.
    let retained = ChunkTracker::new(selected.clone().into_dyn(), selected, lengths, infos).unwrap();
    assert!(retained.is_chunk_ready_to_upload(&shared));
    assert!(!retained.is_chunk_ready_to_upload(&exclusive));
    assert!(retained.is_file_finished(&infos[0]));
    assert!(!retained.is_file_finished(&infos[1]));
    assert_eq!(retained.per_file_have_bytes()[1], u64::from(CHUNK_SIZE) - 7);
    let missing = ReadOnlyStorage::at(vec![Some(dir.path().join("a.bin")), None]);
    assert!(verified_block(&meta, &missing, &shared).is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bep52_checks_real_bytes_and_supplies_virtual_padding() {
    for format in [TorrentFormat::V2, TorrentFormat::Hybrid] {
        let dir = tempfile::tempdir().unwrap();
        let meta = fixture(dir.path(), format).await;
        let request = block(&meta, 0, 1);
        let read = || verified_block(&meta, &open_files(&meta, dir.path()), &request);
        let data = read().unwrap();
        assert_eq!(data.len(), CHUNK_SIZE as usize);
        assert_eq!(&data[..7], &[1; 7]);
        assert!(data[7..].iter().all(|&b| b == 0));
        let path = dir.path().join("a.bin");
        let mut bad = std::fs::read(&path).unwrap();
        bad[0] ^= 1;
        std::fs::write(path, bad).unwrap();
        assert!(read().is_err(), "{format:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn queued_upload_loses_permission_when_its_have_bit_is_cleared() {
    let (_src, session, state, handler, mut rx) = serving(TorrentFormat::V1).await;
    let handler = &handler;
    let request = Request {
        index: 1,
        begin: 0,
        length: CHUNK_SIZE,
    };
    handler.on_download_request(request).unwrap();
    let Some(WriterRequest::ReadChunkRequest(chunk, epoch)) =
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
    else {
        panic!("expected a block queued for upload")
    };
    assert!(handler.upload_still_wanted(epoch, &chunk));
    let mut buf = vec![0; CHUNK_SIZE as usize];
    handler.read_chunk(&chunk, &mut buf).unwrap();
    assert!(buf.iter().all(|&b| b == 3));

    // Simulate revocation after scheduling. Leave the file readable and the peer unchoked.
    {
        let mut locked = state.lock_write("test_revoke_piece");
        let mut chunks = locked.pieces.take().unwrap().into_chunks();
        chunks
            .get_have_pieces_mut()
            .as_slice_mut()
            .set(chunk.piece_index.get_usize(), false);
        locked.pieces = Some(PieceTracker::new(chunks));
    }
    buf.fill(0x55);
    assert!(handler.read_chunk(&chunk, &mut buf).is_err());
    assert!(buf.iter().all(|&b| b == 0x55), "no bytes copied on refusal");
    session.stop().await;
}

fn bits(len_bytes: usize, ones: &[usize]) -> BF {
    let mut bits = BF::from_boxed_slice(vec![0u8; len_bytes].into_boxed_slice());
    for &i in ones {
        bits.set(i, true);
    }
    bits
}

/// One hash per piece however many ask for it at once; a failed piece stays refused (also past
/// the quick way for torrents with nothing left to verify); a check ends whatever was hashed for
/// the run before it.
#[test]
fn the_gate_hashes_a_piece_once_and_refuses_one_that_failed() {
    let gate = Arc::new(UploadGate::default());
    assert!(matches!(gate.claim(0), Claim::Ready), "nothing taken on trust");
    gate.arm(Some(bits(1, &[0, 1])), 0);
    assert_eq!(gate.remaining(), 2);
    let Claim::Verify(first) = gate.claim(0) else {
        panic!("the first reader hashes the piece")
    };
    let waiter = {
        let gate = gate.clone();
        std::thread::spawn(move || matches!(gate.claim(0), Claim::Ready))
    };
    std::thread::sleep(Duration::from_millis(100));
    assert!(!waiter.is_finished(), "a second reader waits for the first hash");
    assert!(gate.settle(first, true));
    assert!(waiter.join().unwrap(), "and then reads as usual");
    assert_eq!(gate.remaining(), 1);

    let Claim::Verify(second) = gate.claim(1) else {
        panic!("piece 1 is still unverified")
    };
    assert!(gate.settle(second, false));
    assert!(matches!(gate.claim(1), Claim::Refused));
    assert_eq!(gate.remaining(), 1, "a refused piece keeps the slow way");
    // Downloaded again and checked: served like any other.
    gate.forget(1);
    assert!(matches!(gate.claim(1), Claim::Ready));
    assert_eq!(gate.remaining(), 0);

    gate.arm(Some(bits(1, &[0])), 0);
    let Claim::Verify(stale) = gate.claim(0) else {
        panic!("armed again")
    };
    gate.arm(Some(bits(1, &[0])), 0);
    assert!(!gate.settle(stale, true), "a hash of the run before counts for nothing");
    assert!(gate.is_unverified(0));
    gate.arm(None, 0);
    assert_eq!(gate.remaining(), 0);
}

/// Trust is withdrawn on every event that may change the bytes (a pause, an error, a file
/// renamed, moved, resized or removed): each piece taken on trust waits for a new hash, one
/// downloaded and hashed since does not, a failed one stays refused, and a hash under way counts
/// for nothing.
#[test]
fn withdrawing_trust_makes_the_pieces_taken_on_trust_wait_for_a_new_hash() {
    let gate = UploadGate::default();
    // Nothing taken on trust: nothing to withdraw, and changes of the files do not matter.
    gate.arm(None, 0);
    gate.withdraw();
    assert!(gate.files_unchanged(5));
    assert_eq!(gate.remaining(), 0);

    gate.arm(Some(bits(1, &[0, 1, 2])), 3);
    for piece in [0, 1] {
        let Claim::Verify(ticket) = gate.claim(piece) else {
            panic!("piece {piece} is unverified")
        };
        assert!(gate.settle(ticket, true));
    }
    let Claim::Verify(ticket) = gate.claim(2) else {
        panic!("piece 2 is unverified")
    };
    assert!(gate.settle(ticket, false));
    // Piece 1 lost and downloaded again: hashed as every downloaded piece is.
    gate.forget(1);
    assert_eq!(gate.remaining(), 1, "only the refused one");

    // A pause or an error.
    gate.withdraw();
    assert!(gate.is_unverified(0), "hashed before, hashed again");
    assert!(!gate.is_unverified(1), "downloaded since: an ordinary piece");
    assert!(matches!(gate.claim(2), Claim::Refused));
    assert_eq!(gate.remaining(), 2);

    // A file changes while piece 0 is hashed: that hash counts for nothing.
    let Claim::Verify(ticket) = gate.claim(0) else {
        panic!("piece 0 waits for a new hash")
    };
    assert!(gate.files_unchanged(3));
    assert!(!gate.files_unchanged(4), "renamed, moved, resized or removed");
    assert!(!gate.settle(ticket, true));
    assert!(gate.is_unverified(0));
    assert!(gate.files_unchanged(4));
    let Claim::Verify(ticket) = gate.claim(0) else {
        panic!("piece 0 still waits for a hash")
    };
    assert!(gate.settle(ticket, true));
    assert_eq!(gate.remaining(), 1);
}

/// Sixteen first requests of one piece at once, on real files: one of them hashes it and sends
/// the block it read; the others wait and then read it as usual. Every one gets the right bytes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn parallel_first_requests_of_a_piece_hash_it_once() {
    let (_src, session, state, handler, _rx) = serving(TorrentFormat::V1).await;
    let lengths = state.lengths;
    let total = lengths.total_pieces() as usize;
    let all: Vec<usize> = (0..total).collect();
    state
        .shared
        .upload_gate
        .arm(Some(bits(lengths.piece_bitfield_bytes(), &all)), 0);
    let piece = lengths.validate_piece_index(3).unwrap();
    let chunk = lengths.iter_chunk_infos(piece).next().unwrap();
    let start = std::sync::Barrier::new(16);
    let hashed: usize = std::thread::scope(|s| {
        let readers: Vec<_> = (0..16)
            .map(|_| {
                s.spawn(|| {
                    let mut buf = vec![0; chunk.size as usize];
                    start.wait();
                    let hashed = state
                        .verify_before_upload(piece, Some((&chunk, &mut buf)))
                        .unwrap();
                    if !hashed {
                        (&handler).read_chunk(&chunk, &mut buf).unwrap();
                    }
                    assert!(buf.iter().all(|&b| b == 3));
                    usize::from(hashed)
                })
            })
            .collect();
        readers.into_iter().map(|r| r.join().unwrap()).sum()
    });
    assert_eq!(hashed, 1);
    assert_eq!(state.shared.upload_gate.remaining() as usize, total - 1);
    session.stop().await;
}

/// A pause withdraws trust: a piece hashed before it is hashed again before its next upload, so
/// bytes changed while it was paused (copied in by hand) are never sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pause_makes_a_hashed_piece_wait_for_a_new_hash() {
    let (src, session, state, _handler, _rx) = serving(TorrentFormat::V1).await;
    let lengths = state.lengths;
    state
        .shared
        .upload_gate
        .arm(Some(bits(lengths.piece_bitfield_bytes(), &[0, 1])), 0);
    let handle = session.get(state.shared.id.into()).unwrap();
    let p0 = lengths.validate_piece_index(0).unwrap();
    assert!(!state.verify_before_upload(p0, None).unwrap());
    assert_eq!(handle.unverified_pieces(), 1);
    drop(state);

    session.pause(&handle).await.unwrap();
    assert_eq!(handle.unverified_pieces(), 2, "piece 0 waits for a new hash");
    let path = src.path().join("data.bin");
    let mut data = std::fs::read(&path).unwrap();
    data[5] ^= 0xff;
    std::fs::write(&path, &data).unwrap();
    session.unpause(&handle).await.unwrap();
    let live = handle
        .live_wait_initializing(Duration::from_secs(5))
        .await
        .unwrap();
    assert!(live.verify_before_upload(p0, None).is_err(), "damaged while paused");
    assert_eq!(handle.take_upload_check_failures()[0].piece, 0);
    session.stop().await;
}

/// Taken on trust: the right length, nothing past the last piece, and every file holding a
/// claimed piece there with exactly its length. A missing file nothing is claimed of is fine.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_saved_bitfield_is_trusted_only_with_its_length_tail_and_file_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let meta = fixture(dir.path(), TorrentFormat::V1).await;
    let trust = |have: &[u8]| {
        upload_gate::trustworthy_bitfield(&meta, &open_files(&meta, dir.path()), have, None)
    };
    trust(&[0b1100_0000]).unwrap();
    trust(&[0]).unwrap();
    assert!(trust(&[0b1100_0000, 0]).is_err(), "wrong length");
    assert!(trust(&[0b1110_0000]).is_err(), "a bit past the last piece");

    // b.bin one byte short. Piece 1 lies in it alone, piece 0 in both files.
    let b = dir.path().join("b.bin");
    std::fs::write(&b, vec![2; CHUNK_SIZE as usize + 10]).unwrap();
    let short = trust(&[0b0100_0000]).unwrap_err();
    assert!(format!("{short:#}").contains("b.bin"), "{short:#}");
    assert!(trust(&[0b1000_0000]).is_err());
    std::fs::remove_file(&b).unwrap();
    let gone = trust(&[0b0100_0000]).unwrap_err();
    assert!(format!("{gone:#}").contains("missing"), "{gone:#}");
}

/// The peer writer's path with pieces taken on trust: a good piece is hashed once and its first
/// block comes from that hash; a damaged one sends nothing, loses its `have` bit and all that was
/// counted from it, and is reported with its file; an unreadable one names the read that failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_piece_taken_on_trust_is_hashed_before_upload_and_withheld_when_damaged() {
    let (src, session, state, handler, _rx) = serving(TorrentFormat::V1).await;
    let handler = &handler;
    let lengths = state.lengths;
    let total = lengths.total_pieces() as usize;
    let all: Vec<usize> = (0..total).collect();
    state
        .shared
        .upload_gate
        .arm(Some(bits(lengths.piece_bitfield_bytes(), &all)), 0);
    let piece = |i| lengths.validate_piece_index(i).unwrap();
    let first_block = |i| lengths.iter_chunk_infos(piece(i)).next().unwrap();
    let have = |i| {
        state
            .lock_read("test_have")
            .get_chunks()
            .unwrap()
            .is_piece_have(piece(i))
    };

    let mut buf = vec![0; CHUNK_SIZE as usize];
    handler.read_chunk(&first_block(1), &mut buf).unwrap();
    assert!(buf.iter().all(|&b| b == 3));
    assert_eq!(state.shared.upload_gate.remaining() as usize, total - 1);
    handler.read_chunk(&first_block(1), &mut buf).unwrap();

    // The same length, other bytes: only a hash tells.
    let path = src.path().join("data.bin");
    let mut data = std::fs::read(&path).unwrap();
    data[2 * 16384 + 100] ^= 0xff;
    std::fs::write(&path, &data).unwrap();
    let have_bytes = state.get_approx_have_bytes();
    buf.fill(0x55);
    let refused = handler.read_chunk(&first_block(2), &mut buf).unwrap_err();
    assert!(format!("{refused:#}").contains("hash mismatch"), "{refused:#}");
    assert!(buf.iter().all(|&b| b == 0x55), "no byte of a damaged piece is copied");
    assert!(!have(2));
    assert_eq!(state.get_approx_have_bytes(), have_bytes - 16384);
    let hns = state.get_hns().unwrap();
    assert_eq!((hns.needed_bytes, hns.have_bytes), (16384, have_bytes - 16384));
    assert_eq!(
        state.lock_read("test_files").get_chunks().unwrap().per_file_have_bytes()[0],
        have_bytes - 16384
    );
    assert_eq!(
        session.get(state.shared.id.into()).unwrap().take_upload_check_failures(),
        [crate::UploadCheckFailure {
            piece: 2,
            files: vec!["data.bin".to_owned()],
            unreadable: None,
        }]
    );
    // Asked for again, queued or new: refused before any read.
    assert!(handler.read_chunk(&first_block(2), &mut buf).is_err());
    assert!(
        handler
            .on_download_request(Request {
                index: 2,
                begin: 0,
                length: CHUNK_SIZE,
            })
            .is_err()
    );

    // Cut short: the read that failed names the file.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(4 * 16384)
        .unwrap();
    assert!(handler.read_chunk(&first_block(5), &mut buf).is_err());
    assert!(!have(5));
    let failures = state.shared.upload_gate.take_failures();
    let unreadable = failures[0].unreadable.as_deref().unwrap();
    assert!(unreadable.contains("data.bin"), "{unreadable}");
    // Hashed in this run before the damage: served from the disk as usual.
    assert!(have(1) && handler.read_chunk(&first_block(1), &mut buf).is_ok());
    session.stop().await;
}

/// A local stream reads a piece taken on trust only after its hash, and never a damaged one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stream_reads_no_unhashed_piece() {
    use tokio::io::AsyncReadExt;
    let (src, session, state, _handler, _rx) = serving(TorrentFormat::V1).await;
    let lengths = state.lengths;
    state
        .shared
        .upload_gate
        .arm(Some(bits(lengths.piece_bitfield_bytes(), &[0, 1])), 0);
    let path = src.path().join("data.bin");
    let mut data = std::fs::read(&path).unwrap();
    data[16384 + 1] ^= 0xff;
    std::fs::write(&path, &data).unwrap();
    let handle = session.get(state.shared.id.into()).unwrap();
    let mut stream = handle.stream(0).await.unwrap();
    let mut first = vec![0; 16384];
    stream.read_exact(&mut first).await.unwrap();
    assert!(first.iter().all(|&b| b == 3), "piece 0 hashed and read");
    let mut next = vec![0; 16];
    assert!(stream.read_exact(&mut next).await.is_err(), "piece 1 is damaged");
    assert_eq!(state.shared.upload_gate.take_failures()[0].piece, 1);
    session.stop().await;
}

/// The check of a torrent added with `verify_on_upload` (issue #21), and with a bitfield marked
/// complete by hand (issue #29), in a session with saved piece data.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verify_on_upload_takes_a_fitting_bitfield_and_a_hand_made_one_gets_a_full_check() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let piece = 16384usize;
    std::fs::write(data.join("a.bin"), vec![1u8; 4 * piece]).unwrap();
    std::fs::write(data.join("b.bin"), vec![2u8; 4 * piece]).unwrap();
    let created = crate::create_torrent(
        &data,
        crate::CreateTorrentOptions {
            piece_length: Some(16384),
            ..Default::default()
        },
        &crate::spawn_utils::BlockingSpawner::new(1),
    )
    .await
    .unwrap();
    let bytes = created.as_bytes().unwrap();
    let session = Session::new_with_opts(
        root.join("default"),
        SessionOptions {
            fastresume: true,
            disable_persistence_restore: true,
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(root.join("state")),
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
    let add = |opts: AddTorrentOptions| {
        let session = session.clone();
        let bytes = bytes.clone();
        // A given output folder is the torrent's own folder.
        let folder = data.to_str().unwrap().to_owned();
        async move {
            let handle = session
                .add_torrent(
                    crate::AddTorrent::from_bytes(bytes),
                    Some(AddTorrentOptions {
                        overwrite: true,
                        output_folder: Some(folder),
                        ..opts
                    }),
                )
                .await
                .unwrap()
                .into_handle()
                .unwrap();
            let live = handle
                .live_wait_initializing(Duration::from_secs(20))
                .await
                .expect("checked and running");
            (handle, live)
        }
    };
    let have = |live: &super::TorrentStateLive| -> Vec<usize> {
        live.lock_read("test_have")
            .get_chunks()
            .unwrap()
            .get_have_pieces()
            .as_slice()
            .iter_ones()
            .collect()
    };

    // Checked in full and saved.
    let (handle, live) = add(AddTorrentOptions::default()).await;
    assert_eq!(have(&live), (0..8).collect::<Vec<_>>());
    assert_eq!(handle.unverified_pieces(), 0);
    let id = handle.info_hash();
    drop(live);
    session.forget_keep_fastresume(id.into()).await.unwrap();

    // Damaged since, sizes the same: taken without reading, every piece unverified, and the
    // damage found by the first upload.
    let a = data.join("a.bin");
    let mut bytes_a = std::fs::read(&a).unwrap();
    bytes_a[2 * piece + 5] ^= 0xff;
    std::fs::write(&a, &bytes_a).unwrap();
    let (handle, live) = add(AddTorrentOptions {
        verify_on_upload: true,
        ..Default::default()
    })
    .await;
    assert_eq!(have(&live), (0..8).collect::<Vec<_>>());
    assert_eq!(handle.unverified_pieces(), 8);
    let p = |i| live.lengths.validate_piece_index(i).unwrap();
    assert!(!live.verify_before_upload(p(0), None).unwrap());
    assert_eq!(handle.unverified_pieces(), 7);
    assert!(live.verify_before_upload(p(2), None).is_err());
    assert!(!have(&live).contains(&2));
    assert_eq!(handle.take_upload_check_failures()[0].piece, 2);
    drop(live);
    session.forget_keep_fastresume(id.into()).await.unwrap();

    // Marked complete by hand, and b.bin one byte longer: not taken on trust, and then no sample
    // either, which could miss piece 2: every piece is read.
    session
        .store_fastresume(id, vec![0xff; 1].into_boxed_slice())
        .await
        .unwrap();
    std::fs::write(data.join("b.bin"), vec![2u8; 4 * piece + 1]).unwrap();
    let (handle, live) = add(AddTorrentOptions {
        verify_on_upload: true,
        saved_bitfield_unchecked: true,
        ..Default::default()
    })
    .await;
    assert_eq!(have(&live), [0, 1, 3, 4, 5, 6, 7]);
    assert_eq!(handle.unverified_pieces(), 0, "a full check leaves nothing to verify");
    drop(live);
    session.forget_keep_fastresume(id.into()).await.unwrap();

    // With issue #32: b.bin gone from the disk, and a saved bitfield that still claims it. It
    // says nothing true of the other file either, so it is dropped, never taken on trust: a.bin
    // is read, b.bin's pieces are missing without a read.
    session
        .store_fastresume(id, vec![0xff; 1].into_boxed_slice())
        .await
        .unwrap();
    std::fs::remove_file(data.join("b.bin")).unwrap();
    let (handle, live) = add(AddTorrentOptions {
        verify_on_upload: true,
        ..Default::default()
    })
    .await;
    assert_eq!(have(&live), [0, 1, 3]);
    assert_eq!(handle.unverified_pieces(), 0, "nothing taken on trust");
    drop(live);
    session.stop().await;
}
