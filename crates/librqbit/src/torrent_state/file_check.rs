//! BoltTorrent (issue #42): a check of chosen files of a torrent, and of no others. The program
//! reads the pieces with handles of its own (`ReadOnlyCheck::read_piece`), so it can read those of
//! a torrent that runs, is paused, or is in no session. What a piece is from then on is decided
//! here, one piece at a time, while the torrent goes on:
//!
//! * before a read, [`ManagedTorrent::ask_piece`]: a piece we lack is asked of no peer meanwhile
//!   (`chunk_tracker::asked`), one on its way from a peer is left to the download;
//! * after it, [`ManagedTorrent::settle_piece`]: here or not, for the peers, the counts, the saved
//!   bitfield and the pieces taken on trust (issue #21).
//!
//! Every other piece keeps the state it has. A torrent whose own check has not begun has no such
//! state here: its saved one changes (`Session::note_checked_pieces`).

use std::sync::{Arc, atomic::Ordering};

use anyhow::Context;
use librqbit_core::lengths::ValidPieceIndex;

use super::{ManagedTorrent, ManagedTorrentState, TorrentStateLive};
use crate::{chunk_tracker::Found, read_cache::Generation};

/// What a check of chosen files may do with a piece.
pub enum AskedPiece {
    /// Read it, then [`ManagedTorrent::settle_piece`].
    Read(PieceToRead),
    /// It comes from a peer now, or its hash is checked: the download says what it is.
    OnItsWay,
}

/// A piece about to be read, and by what it is told that its bytes are still the ones read.
pub struct PieceToRead {
    piece: ValidPieceIndex,
    run: u64,
    live: Option<(Arc<TorrentStateLive>, Generation)>,
}

/// What was found of a piece, next to what was known of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoundPiece {
    /// It was here, and is.
    Confirmed,
    /// It counted as missing, or was not read yet, and is here.
    Gained,
    /// It was here and is damaged: it is not offered any more, and downloaded again when it is
    /// wanted.
    Lost,
    /// It is not here, and did not count as here.
    Missing,
    /// Its bytes may have changed while they were read, or the torrent was paused or resumed:
    /// nothing was changed, ask again.
    AskAgain,
}

impl From<Found> for FoundPiece {
    fn from(found: Found) -> Self {
        match found {
            Found::Confirmed => Self::Confirmed,
            Found::Gained => Self::Gained,
            Found::Lost => Self::Lost,
            Found::Missing => Self::Missing,
        }
    }
}

impl ManagedTorrent {
    /// Before piece `piece` is read. None: the torrent does not know its pieces (it is before or in
    /// its own check, or stopped with an error).
    pub fn ask_piece(&self, piece: u32) -> anyhow::Result<Option<AskedPiece>> {
        let g = self.locked.read();
        let lengths = *self
            .metadata
            .load_full()
            .context("the torrent has no metadata yet")?
            .lengths();
        let piece = lengths
            .validate_piece_index(piece)
            .with_context(|| format!("no piece {piece} in the torrent"))?;
        let run = self.shared.runs.load(Ordering::Acquire);
        Ok(match &g.state {
            ManagedTorrentState::Paused(_) => {
                Some(AskedPiece::Read(PieceToRead { piece, run, live: None }))
            }
            ManagedTorrentState::Live(live) => Some(match live.may_check(piece)? {
                Some(generation) => AskedPiece::Read(PieceToRead {
                    piece,
                    run,
                    live: Some((live.clone(), generation)),
                }),
                None => AskedPiece::OnItsWay,
            }),
            _ => None,
        })
    }

    /// The pieces a check of chosen files is going to read: those a running torrent lacks are
    /// asked of nobody until it has, or until [`Self::files_checked`].
    pub fn hold_for_check(&self, pieces: impl IntoIterator<Item = u32>) {
        if let Some(live) = self.live() {
            live.hold_for_check(pieces);
        }
    }

    /// The piece was read: whole, not whole, or (None) it could not be read, and nothing is known
    /// of it. In a torrent that only seeds (Air), a damaged piece stops it with the error its own
    /// check gives: it never downloads.
    pub fn settle_piece(&self, asked: PieceToRead, whole: Option<bool>) -> FoundPiece {
        let piece = asked.piece;
        let lost_in_a_seed = {
            let mut g = self.locked.write();
            if self.shared.runs.load(Ordering::Acquire) != asked.run {
                return FoundPiece::AskAgain;
            }
            match (&mut g.state, asked.live) {
                (ManagedTorrentState::Live(now), Some((live, generation)))
                    if Arc::ptr_eq(now, &live) =>
                {
                    let Some(whole) = whole else {
                        now.let_go_of(piece);
                        return FoundPiece::Missing;
                    };
                    if now.read_generation(piece) != generation {
                        now.let_go_of(piece);
                        return FoundPiece::AskAgain;
                    }
                    if !whole && self.only_seeds() {
                        let hns = now.get_hns().unwrap_or_default();
                        Some((hns.have_bytes, u64::from(now.piece_length(piece)), hns.total()))
                    } else {
                        let found = now.settle_checked(piece, whole);
                        return found.map_or(FoundPiece::AskAgain, Into::into);
                    }
                }
                (ManagedTorrentState::Paused(p), None) => {
                    let Some(whole) = whole else {
                        return FoundPiece::Missing;
                    };
                    let found =
                        p.chunk_tracker.settle_checked(piece, whole, &p.metadata.file_infos);
                    if found != Found::Missing {
                        self.shared.upload_gate.forget(piece.get());
                    }
                    if matches!(found, Found::Gained | Found::Lost) {
                        // A piece taken back is saved so at once.
                        let have = p.chunk_tracker.get_have_pieces_mut();
                        if let Err(e) = have.flush(found == Found::Gained) {
                            tracing::warn!("error flushing bitfield: {e:#}");
                        }
                    }
                    return found.into();
                }
                _ => return FoundPiece::AskAgain,
            }
        };
        if let Some((have, len, total)) = lost_in_a_seed {
            // Taken back in no list: this state goes with all it knew.
            self.stop_with_error(super::files_do_not_match(have.saturating_sub(len), total));
        }
        FoundPiece::Lost
    }

    /// The check of chosen files is over, or stopped. `lost`: it took back pieces that were here.
    /// `gained`: it found some that did not count as here.
    pub fn files_checked(&self, lost: bool, gained: bool) {
        if let Some(live) = self.live() {
            live.files_checked(lost, gained);
        }
    }

    /// The check of the rest (issue #32) stands aside for a check of chosen files, and goes on
    /// from where it was with the next `check_rest`.
    pub fn rest_stands_aside(&self) {
        if let Some(live) = self.live() {
            live.rest_stands_aside();
        }
    }

    fn only_seeds(&self) -> bool {
        self.shared.options.seed_only || self.shared.session.upgrade().is_some_and(|s| s.seed_only)
    }
}
