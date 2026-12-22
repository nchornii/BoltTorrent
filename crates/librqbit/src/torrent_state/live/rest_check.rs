//! BoltTorrent (issue #32): the check of the pieces a running torrent has not read yet
//! (`chunk_tracker::Unread`). The download of the missing ones goes on meanwhile. It is started
//! when its turn comes (`ManagedTorrent::check_rest`), takes one of the session's check slots,
//! reads only those pieces, and each counts from the moment it is read: one that is whole is
//! offered to the peers, one that is not is downloaded. A pause ends it; what it has read by then
//! stays read, and the next one goes on from there.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use anyhow::Context;
use librqbit_core::lengths::ValidPieceIndex;
use peer_binary_protocol::Message;
use tracing::{debug, debug_span, info, warn};

use crate::{
    peer_connection::WriterRequest,
    torrent_state::{
        check_progress::{CheckProgress, files_in},
        initializing::pieces_to_sample,
        paused::size_chosen_files,
        stats::{CheckPhase, RestOfCheck},
    },
};

use super::{FLUSH_BITV_EVERY_BYTES, TorrentStateLive};

pub(super) struct RestCheck {
    progress: CheckProgress,
    running: AtomicBool,
    /// Bytes to read, once it is known how many.
    total: AtomicU64,
}

impl RestCheck {
    pub(super) fn new(files: usize) -> Self {
        Self {
            progress: CheckProgress::new(files),
            running: AtomicBool::new(false),
            total: AtomicU64::new(0),
        }
    }
}

/// However it ends (the torrent paused, too), nothing is read any more.
struct Ends(Arc<TorrentStateLive>);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.rest.progress.set_phase(CheckPhase::Waiting);
        self.0.rest.running.store(false, Ordering::Release);
    }
}

impl TorrentStateLive {
    /// Starts the check of the pieces not read yet; false when there are none or it runs already.
    /// `chosen` says which files are chosen (None: all), when it ends.
    pub(crate) fn check_rest(
        self: &Arc<Self>,
        chosen: impl Fn() -> Option<Vec<usize>> + Send + 'static,
    ) -> bool {
        let waits = self
            .lock_read("check_rest")
            .get_chunks()
            .is_ok_and(|c| c.unread().is_some());
        if !waits || self.rest.running.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.rest.progress.restart();
        self.rest.total.store(0, Ordering::Relaxed);
        let ends = Ends(self.clone());
        self.spawn(
            debug_span!(parent: self.shared.span.clone(), "rest_check"),
            format!("[{}]rest_check", self.shared.id),
            async move {
                let live = &ends.0;
                if let Err(e) = live.read_the_rest(chosen).await {
                    // Paused meanwhile: the rest waits for its next turn.
                    if !live.cancellation_token.is_cancelled() {
                        warn!(
                            id = live.shared.id,
                            info_hash = ?live.shared.info_hash,
                            "the check of the rest stopped: {e:#}"
                        );
                        let _ = live.on_fatal_error(e);
                    }
                }
                Ok(())
            },
        );
        true
    }

    /// The pieces not read yet and how far their check is; None when there are none.
    pub(crate) fn rest_of_check(&self) -> Option<RestOfCheck> {
        let mut rest = self
            .lock_read("rest_of_check")
            .get_chunks()
            .ok()
            .and_then(|c| c.rest_of_check())?;
        rest.checking = self.rest.running.load(Ordering::Acquire);
        if rest.checking {
            rest.read_bytes = self.rest.progress.bytes();
            rest.total_bytes = self.rest.total.load(Ordering::Relaxed);
            rest.check = self.rest.progress.stats(&self.metadata.file_infos);
        }
        Some(rest)
    }

    async fn read_the_rest(
        &self,
        chosen: impl Fn() -> Option<Vec<usize>>,
    ) -> anyhow::Result<()> {
        let session = self.shared.session.upgrade().context("session is dead")?;
        let slots = session.concurrent_initialize_semaphore.clone();
        drop(session);
        let _slot = slots
            .acquire_owned()
            .await
            .context("bug: concurrent init semaphore was closed")?;

        let claimed = self
            .lock_read("claimed_pieces")
            .get_chunks()?
            .claimed_pieces();
        if !claimed.is_empty() {
            self.rest.progress.set_phase(CheckPhase::Sample);
            if self.sample_is_whole().await? {
                self.settle_unread(&claimed, true)?;
            } else {
                warn!(
                    id = self.shared.id,
                    info_hash = ?self.shared.info_hash,
                    "the saved progress does not fit the files: reading all it did not know better"
                );
                let mut g = self.lock_write("claims_failed");
                g.get_pieces_mut()?.claims_failed();
                // The saved progress goes at once.
                g.unflushed_bitv_bytes = g.unflushed_bitv_bytes.max(1);
                g.try_flush_bitv(&self.shared, false);
            }
        }

        self.rest.progress.restart();
        self.rest.progress.set_phase(CheckPhase::Full);
        let unread = |g: &super::TorrentStateLocked| {
            Ok::<_, anyhow::Error>(g.get_chunks()?.get_hns().unread_bytes)
        };
        self.rest
            .total
            .store(unread(&self.lock_read("unread_bytes"))?, Ordering::Relaxed);
        loop {
            let next = self
                .lock_read("next_unknown_piece")
                .get_chunks()?
                .next_unknown_piece();
            let Some(piece) = next else { break };
            self.rest.progress.read_at(self.lengths.piece_offset(piece));
            let there = self
                .shared
                .spawner
                .block_in_place_with_semaphore(|| self.read_unread(piece))
                .await?;
            self.settle_unread(&[piece], there)?;
            self.rest
                .progress
                .advance_bytes(u64::from(self.lengths.piece_length(piece)));
        }
        self.rest_is_read(chosen()).await
    }

    /// Reads a sample of the pieces the saved progress claims, as the check at a start does.
    async fn sample_is_whole(&self) -> anyhow::Result<bool> {
        let sample: Vec<ValidPieceIndex> = {
            let g = self.lock_read("sample");
            let chunks = g.get_chunks()?;
            let Some(unread) = chunks.unread() else {
                return Ok(true);
            };
            pieces_to_sample(&unread.claimed, &self.metadata.file_infos)
                .iter_ones()
                .filter_map(|id| self.lengths.validate_piece_index(id.try_into().ok()?))
                .collect()
        };
        let count = u32::try_from(sample.len()).unwrap_or(u32::MAX);
        self.rest.total.store(u64::from(count), Ordering::Relaxed);
        for (done, piece) in (0..).zip(&sample) {
            let position = self.lengths.piece_offset(*piece);
            self.rest.progress.sample_at(done, count, position);
            let whole = self
                .shared
                .spawner
                .block_in_place_with_semaphore(|| self.read_unread(*piece))
                .await?;
            if !whole {
                return Ok(false);
            }
            self.rest.progress.advance_bytes(1);
            self.rest.progress.sample_at(done + 1, count, position);
        }
        Ok(true)
    }

    /// Whether the piece is on the disk and whole. An error: nothing can be said of it, and it
    /// must not be downloaded over what may be there.
    fn read_unread(&self, piece: ValidPieceIndex) -> anyhow::Result<bool> {
        // Before it is read: a file deleted meanwhile may still be open here, and read well. An
        // error: a drive that went away is not a file without its pieces.
        if !self.files_there(piece)? {
            return Ok(false);
        }
        match self.file_ops().check_piece(piece) {
            Ok(whole) => Ok(whole),
            Err(e) => {
                self.files_there(piece)?;
                // As the full check: what cannot be read is downloaded again.
                debug!(%piece, "could not be read: {e:#}");
                Ok(false)
            }
        }
    }

    /// Whether every file of the piece is on the disk now.
    fn files_there(&self, piece: ValidPieceIndex) -> anyhow::Result<bool> {
        let start = self.lengths.piece_offset(piece);
        let end = start + u64::from(self.lengths.piece_length(piece));
        let files = files_in(&self.metadata.file_infos, start, end).filter(|(_, f)| !f.attrs.padding);
        let mut there = true;
        for (index, file) in files {
            if self.files.length_on_disk(index)?.is_none() {
                there = false;
                let have = self
                    .lock_read("file_gone")
                    .get_chunks()?
                    .per_file_have_bytes()[index];
                anyhow::ensure!(
                    have == 0,
                    "{} is gone from the disk. Check the files again to download it once more",
                    file.relative_filename.display()
                );
            }
        }
        Ok(there)
    }

    /// The pieces were read. Refused once the torrent is paused.
    fn settle_unread(&self, pieces: &[ValidPieceIndex], there: bool) -> anyhow::Result<()> {
        let mut settled = Vec::with_capacity(pieces.len());
        let mut bytes = 0;
        {
            let mut g = self.lock_write("settle_unread");
            let locked = &mut **g;
            let tracker = locked.get_pieces_mut()?;
            for piece in pieces {
                if tracker.settle_unread(*piece, there, &self.metadata.file_infos) {
                    settled.push(*piece);
                    bytes += u64::from(self.lengths.piece_length(*piece));
                }
            }
            locked.unflushed_bitv_bytes += bytes;
            if locked.unflushed_bitv_bytes >= FLUSH_BITV_EVERY_BYTES {
                locked.try_flush_bitv(&self.shared, true);
            }
            if there {
                for piece in &settled {
                    self.streams
                        .wake_streams_on_piece_completed(*piece, self.metadata.lengths());
                }
            }
        }
        if there {
            self.stats.have_bytes.fetch_add(bytes, Ordering::Relaxed);
            self.tell_peers(&settled);
        } else {
            self.new_pieces_notify.notify_waiters();
        }
        Ok(())
    }

    /// Tells the connected peers of pieces that were on the disk all along. One by one and not
    /// through the channel of the downloaded ones: it holds a few, and a slow peer would miss
    /// the others. One that connects now gets them in our bitfield.
    fn tell_peers(&self, pieces: &[ValidPieceIndex]) {
        if self.shared.options.disable_upload() {
            return;
        }
        for peer in self.peers.states.iter() {
            let Some(live) = peer.value().get_live() else {
                continue;
            };
            if live.seeder || live.superseed_hidden {
                continue;
            }
            for piece in pieces {
                let have = WriterRequest::Message(Message::Have(piece.get()));
                if live.tx.send(have).is_err() {
                    break;
                }
            }
        }
    }

    /// Every piece is known now: here, or to be downloaded.
    async fn rest_is_read(&self, chosen: Option<Vec<usize>>) -> anyhow::Result<()> {
        {
            // Saved as a plain bitfield from now on.
            let mut g = self.lock_write("rest_is_read");
            g.unflushed_bitv_bytes = g.unflushed_bitv_bytes.max(1);
            g.try_flush_bitv(&self.shared, false);
            let hns = *g.get_chunks()?.get_hns();
            info!(
                id = self.shared.id,
                info_hash = ?self.shared.info_hash,
                have_bytes = hns.have_bytes,
                needed_bytes = hns.needed_bytes,
                "the rest of the files is checked"
            );
        }
        // The files left as they were at the start, as after any check.
        self.shared
            .spawner
            .block_in_place_with_semaphore(|| {
                let chosen = (0..self.metadata.file_infos.len())
                    .filter(|idx| chosen.as_ref().is_none_or(|c| c.contains(idx)));
                size_chosen_files(&self.shared, &self.metadata, &*self.files, chosen);
            })
            .await;
        if self.is_finished() {
            info!(id = self.shared.id, info_hash = ?self.shared.info_hash, "torrent finished");
            self.shared.reannounce.notify_waiters();
            self.finished_notify.notify_waiters();
            if self.is_finished_and_no_active_streams() {
                self.disconnect_all_peers_that_have_full_torrent();
            }
        }
        Ok(())
    }
}
