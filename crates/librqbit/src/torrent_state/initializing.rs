use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::Context;

use bitvec::{order::Msb0, slice::BitSlice, vec::BitVec};
use parking_lot::{Mutex, RwLock};
use rand::{RngExt, seq::IteratorRandom};
use size_format::SizeFormatterBinary as SF;
use tracing::{info, warn};

use crate::{
    api::TorrentIdOrHash,
    bitv::BitV,
    bitv_factory::BitVFactory,
    chunk_tracker::{ChunkTracker, compute_selected_pieces},
    file_info::FileInfo,
    file_ops::FileOps,
    type_aliases::{BF, FileStorage},
};

const MAX_FASTRESUME_CHECKS: usize = 64;

use super::{
    ManagedTorrentShared, TorrentMetadata,
    check_progress::CheckProgress,
    known_first::{Look, NothingKnown},
    on_disk,
    paused::{TorrentStatePaused, size_chosen_files},
    stats::{CheckFiles, CheckPhase, CheckStats},
};

/// Says that nothing is read any more when a check ends, however it ends.
struct CheckEnds<'a>(&'a CheckProgress);

impl Drop for CheckEnds<'_> {
    fn drop(&mut self) {
        self.0.set_phase(CheckPhase::Waiting);
    }
}

pub struct TorrentStateInitializing {
    pub(crate) files: FileStorage,
    pub(crate) shared: Arc<ManagedTorrentShared>,
    pub(crate) metadata: Arc<TorrentMetadata>,
    /// As chosen when its check began, or as chosen now while it waits for it.
    only_files: RwLock<Option<Vec<usize>>>,
    /// BoltTorrent (issue #9): how far the check is, in all and file by file.
    pub(crate) progress: CheckProgress,
    pause_requested: AtomicBool,
    check_running: AtomicBool,
    previously_errored: bool,
    /// `AddTorrentOptions::trust_fastresume`, until the first check takes it.
    trusted: AtomicBool,
    /// `AddTorrentOptions::absent_files` named every file: the first check expects to read
    /// nothing (it looks again before it relies on it).
    nothing_expected: AtomicBool,
    /// `AddTorrentOptions::verify_on_upload` (issue #21), until the first check takes it.
    verify_on_upload: AtomicBool,
    /// `AddTorrentOptions::saved_bitfield_unchecked` (issue #29).
    unchecked: AtomicBool,
    /// `ManagedTorrent::download_before_check` (issue #32).
    pub(super) look: Mutex<Look>,
}

/// The pieces of `have` a sample reads: at least one in each file, and some more.
pub(super) fn pieces_to_sample(have: &BitSlice<u8, Msb0>, files: &[FileInfo]) -> BF {
    let mut to_validate: BF = BitVec::repeat(false, have.len()).into_boxed_bitslice();
    let mut queue = have.to_owned();

    // Validate at least one piece from each file, if we claim we have it.
    for fi in files {
        let prange = fi.piece_range_usize();
        let offset = prange.start;
        for piece_id in have
            .get(prange)
            .into_iter()
            .flat_map(|s| s.iter_ones())
            .map(|pid| pid + offset)
            .take(1)
        {
            to_validate.set(piece_id, true);
            queue.set(piece_id, false);
        }
    }

    // For all the remaining pieces we claim we have, validate them with decreasing probability.
    let queue = queue
        .iter_ones()
        .sample(&mut rand::rng(), MAX_FASTRESUME_CHECKS);

    for (tmp_id, piece_id) in queue.into_iter().enumerate() {
        let denom: u32 = (tmp_id + 1).min(50).try_into().unwrap();
        if rand::rng().random_ratio(1, denom) {
            to_validate.set(piece_id, true);
        }
    }
    to_validate
}

impl TorrentStateInitializing {
    pub fn new(
        shared: Arc<ManagedTorrentShared>,
        metadata: Arc<TorrentMetadata>,
        only_files: Option<Vec<usize>>,
        files: FileStorage,
        previously_errored: bool,
    ) -> Self {
        Self {
            progress: CheckProgress::new(metadata.file_infos.len()),
            shared,
            metadata,
            only_files: RwLock::new(only_files),
            files,
            pause_requested: AtomicBool::new(false),
            check_running: AtomicBool::new(false),
            previously_errored,
            trusted: AtomicBool::new(false),
            nothing_expected: AtomicBool::new(false),
            verify_on_upload: AtomicBool::new(false),
            unchecked: AtomicBool::new(false),
            look: Mutex::default(),
        }
    }

    pub(crate) fn trust_fastresume(&self) {
        self.trusted.store(true, Ordering::Release);
    }

    /// `AddTorrentOptions::absent_files`: what the caller found on no disk a moment ago.
    pub(crate) fn expect_absent(&self, absent: &[usize]) {
        let none = super::on_disk::nothing_expected(&self.metadata.file_infos, absent);
        self.nothing_expected.store(none, Ordering::Release);
    }

    pub(crate) fn verify_on_upload(&self) {
        self.verify_on_upload.store(true, Ordering::Release);
    }

    pub(crate) fn saved_bitfield_unchecked(&self) {
        self.unchecked.store(true, Ordering::Release);
    }

    /// The files chosen: with these the check runs.
    pub(crate) fn only_files(&self) -> Option<Vec<usize>> {
        self.only_files.read().clone()
    }

    /// Other files are chosen. A check under way goes on with those it began with, and the
    /// change is made when it ends.
    pub(crate) fn choose_files(&self, only_files: Vec<usize>) {
        if self.check_started() {
            return;
        }
        *self.only_files.write() = Some(only_files);
        let mut look = self.look.lock();
        if *look == Look::NothingKnown {
            // Something may be known of these.
            *look = Look::NotTaken;
        }
    }

    /// `ManagedTorrent::download_before_check` (issue #32).
    pub(crate) fn download_before_check(&self, has_slot: bool) -> bool {
        let can = if has_slot {
            !self.check_started() && *self.look.lock() != Look::NotWanted
        } else {
            self.may_know_missing()
        };
        if can {
            *self.look.lock() = if has_slot { Look::BeforeFull } else { Look::Only };
        }
        can
    }

    /// `ManagedTorrent::check_all_first`.
    pub(crate) fn check_all_first(&self) {
        *self.look.lock() = Look::NotWanted;
    }

    /// `ManagedTorrent::may_know_missing`.
    pub(crate) fn may_know_missing(&self) -> bool {
        !self.check_started()
            && !matches!(*self.look.lock(), Look::NothingKnown | Look::NotWanted)
    }

    /// `ManagedTorrent::looks_for_missing`.
    pub(crate) fn looks_for_missing(&self) -> bool {
        self.check_started() && *self.look.lock() == Look::Only
    }

    /// Whether the next check expects to read nothing: it takes the saved bitfield as it is
    /// (plainly, or with its pieces hashed before upload, issue #21), or none of the files are
    /// on the disk, or it starts with the pieces known to be missing (issue #32). It then starts
    /// without a check slot, and takes one itself if it has to read after all.
    pub(crate) fn trusts_fastresume(&self) -> bool {
        self.trusted.load(Ordering::Acquire)
            || self.nothing_expected.load(Ordering::Acquire)
            || self.verify_on_upload.load(Ordering::Acquire)
            || *self.look.lock() == Look::Only
    }

    /// BoltTorrent (issue #32): the pieces with a byte on no disk now, looked at file by file
    /// (`TorrentStorage::length_on_disk`), and the length of each file there. The last answer is
    /// false when the disk did not say about each. Nothing is read.
    fn missing_on_disk(&self) -> (BF, Vec<Option<u64>>, bool) {
        let files = &self.metadata.file_infos;
        let (on_disk, all_asked) = self
            .shared
            .spawner
            .block_in_place(|| on_disk::lengths_now(&*self.files, files));
        let mut missing = on_disk::missing_pieces(self.metadata.lengths(), files, &on_disk);
        on_disk::mark_gone(&mut missing, self.metadata.lengths(), files, &*self.files);
        (missing, on_disk, all_asked)
    }

    /// Issue #21: whether `have` can be taken for this run with its pieces hashed before upload
    /// (`upload_gate::trustworthy_bitfield`). Asks the disk for file lengths only.
    async fn trustworthy(&self, have: &dyn BitV) -> anyhow::Result<()> {
        let bytes = have.as_bytes().to_vec();
        self.shared
            .spawner
            .block_in_place_with_semaphore(|| {
                super::upload_gate::trustworthy_bitfield(&self.metadata, &*self.files, &bytes)
            })
            .await
    }

    /// The usual way for a saved bitfield that is not taken as it is: a sample of its pieces, or
    /// none of it when it was made by hand (issue #29) or does not fit the files on disk
    /// (`misfit`: a sample could miss the pieces of a file cut short), then the full check.
    async fn not_trusted(
        &self,
        bitv_factory: &dyn BitVFactory,
        have_pieces: Option<Box<dyn BitV>>,
        misfit: bool,
    ) -> Option<Box<dyn BitV>> {
        if have_pieces.is_some() && (misfit || self.unchecked.load(Ordering::Acquire)) {
            warn!(
                id = ?self.shared.id,
                info_hash = ?self.shared.info_hash,
                "the saved bitfield was marked complete by hand or does not fit the files: checking every piece"
            );
            if let Err(e) = bitv_factory.clear(self.shared.id.into()).await {
                warn!(id=?self.shared.id, info_hash = ?self.shared.info_hash, "error clearing bitfield: {e:#}");
            }
            return None;
        }
        self.validate_fastresume(bitv_factory, have_pieces).await
    }

    pub fn get_checked_bytes(&self) -> u64 {
        self.progress.bytes()
    }

    /// BoltTorrent (issue #9): where the check is and the file it reads.
    pub fn check_stats(&self) -> CheckStats {
        self.progress.stats(&self.metadata.file_infos)
    }

    /// BoltTorrent (issue #9): what the check found of each file so far.
    pub fn check_files(&self) -> CheckFiles {
        self.progress.files(&self.metadata.file_infos)
    }

    pub(crate) fn request_pause(&self) {
        self.pause_requested.store(true, Ordering::Relaxed);
    }

    pub(crate) fn clear_pause_request(&self) {
        self.pause_requested.store(false, Ordering::Relaxed);
    }

    pub(crate) fn is_pause_requested(&self) -> bool {
        self.pause_requested.load(Ordering::Relaxed)
    }

    pub(crate) fn try_start_check(&self) -> bool {
        self.check_running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    pub(crate) fn finish_check(&self) {
        self.check_running.store(false, Ordering::Release);
    }

    /// BoltTorrent (issue #17): a check was started and has not ended (it may still wait for a
    /// check slot of the session).
    pub(crate) fn check_started(&self) -> bool {
        self.check_running.load(Ordering::Acquire)
    }

    async fn validate_fastresume(
        &self,
        bitv_factory: &dyn BitVFactory,
        have_pieces: Option<Box<dyn BitV>>,
    ) -> Option<Box<dyn BitV>> {
        let hp = have_pieces?;
        let actual = hp.as_bytes().len();
        let expected = self.metadata.lengths().piece_bitfield_bytes();
        if actual != expected {
            warn!(
                actual,
                expected,
                "the bitfield loaded isn't of correct length, ignoring it, will do full check"
            );
            return None;
        }

        let lengths = self.metadata.lengths();
        let file_infos = &self.metadata.file_infos;
        self.progress.claim(lengths, file_infos, hp.as_slice());
        self.progress.set_phase(CheckPhase::Sample);
        let is_broken = self
            .shared
            .spawner
            .block_in_place_with_semaphore(|| {
                let fo = crate::file_ops::FileOps::new(
                    &self.metadata.info,
                    &self.files,
                    &self.metadata.file_infos,
                );

                let to_validate = pieces_to_sample(hp.as_slice(), &self.metadata.file_infos);
                let to_validate_count = to_validate.count_ones();
                let count = u32::try_from(to_validate_count).unwrap_or(u32::MAX);
                for (id, piece_id) in to_validate
                    .iter_ones()
                    .filter_map(|id| {
                        self.metadata
                            .lengths()
                            .validate_piece_index(id.try_into().ok()?)
                    })
                    .enumerate()
                {
                    // The pieces go in their order: the place of this one names its file.
                    let done = u32::try_from(id).unwrap_or(u32::MAX);
                    self.progress
                        .sample_at(done, count, lengths.piece_offset(piece_id));
                    // A piece that reads but does not match its hash is broken too, not only
                    // one that cannot be read (`check_piece` gives Ok(false) for it).
                    if !matches!(fo.check_piece(piece_id), Ok(true)) {
                        return true;
                    }

                    // The sample's own share of its pieces, as bytes: it reads only these.
                    #[allow(clippy::cast_possible_truncation)]
                    let progress = (self.metadata.lengths().total_length() as f64
                        / to_validate_count as f64
                        * (id + 1) as f64) as u64;
                    let progress = progress.min(self.metadata.lengths().total_length());
                    self.progress.set_bytes(progress);
                    self.progress.sample_at(done + 1, count, lengths.piece_offset(piece_id));
                }

                false
            })
            .await;

        if is_broken {
            warn!(
                id = ?self.shared.id,
                info_hash = ?self.shared.info_hash,
                "data corrupted, ignoring fastresume data"
            );
            if let Err(e) = bitv_factory.clear(self.shared.id.into()).await {
                warn!(id=?self.shared.id, info_hash = ?self.shared.info_hash, "error clearing bitfield: {e:#}");
            }
            // The full check that follows reads every piece from the first.
            self.progress.restart();
            return None;
        }

        Some(hp)
    }

    pub async fn check(&self) -> anyhow::Result<TorrentStatePaused> {
        // A check paused and started again is this same state: it reads every piece again, so
        // it counts from nothing, not on from where it stopped (it went past 100 %).
        self.progress.restart();
        let _ends = CheckEnds(&self.progress);
        let id: TorrentIdOrHash = self.shared.info_hash.into();
        let session = self.shared.session.upgrade().context("session is dead")?;
        let bitv_factory = session.bitv_factory.clone();
        let have_pieces = if self.previously_errored {
            if let Err(e) = bitv_factory.clear(id).await {
                warn!(id=?self.shared.id, info_hash = ?self.shared.info_hash, error=?e, "error clearing bitfield");
            }
            None
        } else {
            bitv_factory
                .load(id)
                .await
                .context("error loading have_pieces")?
        };

        // Started without a check slot (`trusts_fastresume`): a check that has to read after all
        // waits for a slot here.
        let without_slot = self.trusts_fastresume();
        // Trusted once, expected empty once: a later check of this torrent (a recheck) reads
        // the files again.
        let trusted = self.trusted.swap(false, Ordering::AcqRel) && !self.previously_errored;
        let verify_on_upload =
            self.verify_on_upload.swap(false, Ordering::AcqRel) && !self.previously_errored;
        self.nothing_expected.store(false, Ordering::Release);
        let look = if session.seed_only || self.shared.options.seed_only {
            Look::NotWanted
        } else {
            *self.look.lock()
        };
        let only_files = self.only_files();
        let lengths = self.metadata.lengths();
        let expected = lengths.piece_bitfield_bytes();

        // Issue #32: what is on no disk now is missing without a read, whatever a saved
        // bitfield or the caller's look said of it. Asked again here, just before the pieces
        // are counted and the files made: a file that turned up since is read.
        let (missing, on_disk, all_asked) = self.missing_on_disk();
        // As a read of them would have found (again after a sample that failed starts over).
        let mark_short = || {
            for file in on_disk::short_files(&self.metadata.file_infos, &on_disk) {
                self.progress.mark_unreadable(file);
            }
        };
        mark_short();
        let have_pieces = match have_pieces {
            Some(hp) if on_disk::claims_missing(hp.as_slice(), &missing) => {
                // Saved for files that are not there now: it says nothing true of the others.
                info!(
                    id = ?self.shared.id,
                    "the saved bitfield has pieces of files that are not on the disk, ignoring it"
                );
                if let Err(e) = bitv_factory.clear(id).await {
                    warn!(id=?self.shared.id, info_hash = ?self.shared.info_hash, "error clearing bitfield: {e:#}");
                }
                None
            }
            have_pieces => have_pieces,
        };

        let selected_pieces = compute_selected_pieces(
            self.metadata.lengths(),
            |idx| {
                only_files
                    .as_ref()
                    .map(|o| o.contains(&idx))
                    .unwrap_or(true)
            },
            &self.metadata.file_infos,
        );

        // Issue #32: the pieces that wait for their check while the others are downloaded.
        let mut unread = None;
        // Issue #21: the pieces this run takes on trust, hashed before their first upload.
        let mut unverified = None;
        let mut _slot = None;
        let mut have_pieces = if on_disk::all_missing(lengths, &missing) {
            info!(
                id = ?self.shared.id,
                "none of the files are on the disk: every piece is missing, nothing to read"
            );
            self.progress.set_bytes(lengths.total_length());
            let none = BF::from_boxed_slice(vec![0u8; expected].into_boxed_slice());
            bitv_factory
                .store_initial_check(id, none)
                .await
                .context("error storing initial check bitfield")?
        } else {
            let have_pieces = match have_pieces {
                // A bitfield made by hand is never taken plainly, only with its pieces hashed.
                Some(hp)
                    if trusted
                        && !self.unchecked.load(Ordering::Acquire)
                        && hp.as_bytes().len() == expected =>
                {
                    self.progress.set_bytes(lengths.total_length());
                    Ok(hp)
                }
                // Only one whose files fit: a bitfield with pieces of absent files is gone
                // already (issue #32).
                Some(hp) if verify_on_upload => match self.trustworthy(&*hp).await {
                    Ok(()) => {
                        info!(
                            id = ?self.shared.id,
                            info_hash = ?self.shared.info_hash,
                            "saved bitfield taken on trust; each piece is hashed before its first upload"
                        );
                        unverified = Some(hp.as_slice().to_bitvec().into_boxed_bitslice());
                        self.progress.set_bytes(lengths.total_length());
                        Ok(hp)
                    }
                    Err(why) => {
                        info!(
                            id = ?self.shared.id,
                            info_hash = ?self.shared.info_hash,
                            "saved bitfield not taken on trust ({why:#}), checking every piece"
                        );
                        Err((Some(hp), true))
                    }
                },
                have_pieces => Err((have_pieces, false)),
            };
            let have_pieces = match have_pieces {
                Ok(hp) => Some(hp),
                Err((mut have_pieces, misfit)) => 'read: {
                    // A disk that did not say what is on it: nothing is known to be missing.
                    let missing_now = all_asked.then_some(&missing);
                    if look == Look::Only {
                        let doubtful = misfit || self.unchecked.load(Ordering::Acquire);
                        let known = self
                            .known_first(
                                &*bitv_factory,
                                &mut have_pieces,
                                doubtful,
                                missing_now,
                                &selected_pieces,
                            )
                            .await?;
                        if let Some(known) = known {
                            unread = Some(known.unread);
                            break 'read Some(known.have);
                        }
                        // One that does not fit the files is not to be taken for a sound one at
                        // the next check: this one goes on.
                        if !misfit {
                            return Err(NothingKnown.into());
                        }
                    }
                    if without_slot {
                        _slot = Some(
                            session
                                .concurrent_initialize_semaphore
                                .clone()
                                .acquire_owned()
                                .await
                                .context("bug: concurrent init semaphore was closed")?,
                        );
                    }
                    let have_pieces = self.not_trusted(&*bitv_factory, have_pieces, misfit).await;
                    if have_pieces.is_none() && look == Look::BeforeFull {
                        // Every piece would be read now, for hours maybe.
                        let known = self
                            .known_first(
                                &*bitv_factory,
                                &mut None,
                                true,
                                missing_now,
                                &selected_pieces,
                            )
                            .await?;
                        if let Some(known) = known {
                            unread = Some(known.unread);
                            break 'read Some(known.have);
                        }
                    }
                    have_pieces
                }
            };
            match have_pieces {
                Some(h) => h,
                None => {
                    info!("Doing initial checksum validation, this might take a while...");
                    self.progress.set_phase(CheckPhase::Full);
                    mark_short();
                    let have_pieces = self
                        .shared
                        .spawner
                        .block_in_place_with_semaphore(|| {
                            FileOps::new(
                                &self.metadata.info,
                                &self.files,
                                &self.metadata.file_infos,
                            )
                            .initial_check(
                                &self.progress,
                                &self.pause_requested,
                                Some(&missing),
                            )
                        })
                        .await?;
                    bitv_factory
                        .store_initial_check(id, have_pieces)
                        .await
                        .context("error storing initial check bitfield")?
                }
            }
        };

        if let Some(flusher) = self.files.data_flusher() {
            have_pieces.flush_data_first(flusher);
        }

        if let Some(unread) = &unread {
            have_pieces.set_unread(Some(unread));
        }
        let mut chunk_tracker = ChunkTracker::new(
            have_pieces.into_dyn(),
            selected_pieces,
            *self.metadata.lengths(),
            &self.metadata.file_infos,
        )
        .context("error creating chunk tracker")?;
        if let Some(unread) = unread {
            chunk_tracker.hold_unread(unread);
        }
        let waits = chunk_tracker.unread().is_some();

        let hns = chunk_tracker.get_hns();

        info!(
            torrent=?self.shared.id,
            "Initial check results: have {}, needed {}, total selected {}",
            SF::new(hns.have_bytes),
            SF::new(hns.needed_bytes),
            SF::new(hns.selected_bytes)
        );

        // Ensure file lengths are correct. While pieces wait for their check only the files with
        // bytes known to be missing get their length: the others stay as they are until then.
        let short: Vec<usize> = on_disk::short_files(&self.metadata.file_infos, &on_disk).collect();
        self.shared
            .spawner
            .block_in_place_with_semaphore(|| {
                let chosen = (0..self.metadata.file_infos.len())
                    .filter(|idx| only_files.as_ref().is_none_or(|v| v.contains(idx)))
                    .filter(|idx| !waits || short.contains(idx));
                size_chosen_files(&self.shared, &self.metadata, &*self.files, chosen);
            })
            .await;

        // Whatever an earlier run of this torrent took on trust is over now.
        self.shared
            .upload_gate
            .arm(unverified, self.files.files_changed());
        let paused = TorrentStatePaused {
            shared: self.shared.clone(),
            metadata: self.metadata.clone(),
            files: self.files.take()?,
            chunk_tracker,
            streams: Arc::new(Default::default()),
        };
        Ok(paused)
    }
}
