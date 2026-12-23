//! BoltTorrent (issue #32): a download that knows some of its pieces to be missing does not wait
//! for the check of the others. The length of its files on the disk, or the progress saved for
//! it, says which pieces are missing; the rest is held as not read yet
//! (`chunk_tracker::Unread`), and the torrent goes live. The rest is read later, when its check
//! gets its turn (`live/rest_check.rs`).

use anyhow::Context;
use tracing::info;

use crate::{
    bitv::BitV,
    bitv_factory::BitVFactory,
    chunk_tracker::{Unread, no_pieces},
    type_aliases::BF,
};

use super::{initializing::TorrentStateInitializing, on_disk};

/// Whether a check begins with a look for pieces known to be missing
/// (`ManagedTorrent::download_before_check`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Look {
    #[default]
    NotTaken,
    /// The next check, or the one under way, is this look only and takes no check slot.
    Only,
    /// It is taken when the next check, or the one under way, would read every piece: that
    /// check has a slot.
    BeforeFull,
    /// It was taken, and nothing is known to be missing: only the usual check can say.
    NothingKnown,
    /// Every piece is to be read first, whatever is known (`ManagedTorrent::check_all_first`).
    NotWanted,
}

/// How a check that was only a look for missing pieces ends when nothing is known to be missing:
/// the torrent waits for its check again, paused.
#[derive(Debug, thiserror::Error)]
#[error("no piece is known to be missing before the files are read")]
pub(super) struct NothingKnown;

/// How a check ends that was thought to be short and would have to read every piece
/// (`AddTorrentOptions::full_check_waits`): the torrent waits for its check again, paused.
#[derive(Debug, thiserror::Error)]
#[error("every piece is to be read: the check waits for its turn")]
pub(super) struct FullCheckWaits;

/// Which pieces are known, with nothing read.
struct Known {
    /// The saved progress says that they are here.
    claimed: BF,
    missing: BF,
    /// The torrent was started this way before, and its check did not end.
    begun: bool,
}

/// The bitfield to go on with (it has no piece that was not read) and the pieces to read.
pub(super) struct KnownFirst {
    pub(super) have: Box<dyn BitV>,
    pub(super) unread: Unread,
}

impl TorrentStateInitializing {
    /// None: no wanted piece is known to be missing, the usual check has to say. `saved` is the
    /// saved bitfield, taken when it is not; it says nothing when it is `doubtful`. `absent` are
    /// the pieces with a byte on no disk, None when the disk did not say. `wanted`: the pieces of
    /// the chosen files, without those the files are whole without (issue #54).
    pub(super) async fn known_first(
        &self,
        factory: &dyn BitVFactory,
        saved: &mut Option<Box<dyn BitV>>,
        doubtful: bool,
        absent: Option<&BF>,
        wanted: &BF,
    ) -> anyhow::Result<Option<KnownFirst>> {
        let known = match absent {
            Some(absent) => {
                Some((self.known_pieces(factory, saved.as_deref(), doubtful, absent).await?, absent))
            }
            None => None,
        };
        let missing = |known: &Known| wanted.iter_ones().filter(|p| known.missing[*p]).count();
        let Some((known, absent)) = known.filter(|(k, _)| k.begun || missing(k) > 0) else {
            *self.look.lock() = Look::NothingKnown;
            return Ok(None);
        };
        let mut unknown = no_pieces(self.metadata.lengths());
        for piece in 0..self.metadata.lengths().total_pieces() as usize {
            unknown.set(piece, !known.claimed[piece] && !known.missing[piece]);
        }
        let unread = Unread {
            claimed: known.claimed.clone(),
            unknown,
            absent: absent.clone(),
        };
        let have = match saved.take() {
            // The saved bitfield says all there is to say: it stays as it is.
            Some(have) if !unread.unknown.any() => have,
            // Before a file is made or written: pieces that were not read must never pass for
            // missing ones, nor new empty files for old ones.
            _ => factory
                .store_unread(self.shared.info_hash.into(), &unread)
                .await
                .context("error saving what is known of the files")?,
        };
        info!(
            id = ?self.shared.id,
            missing = missing(&known),
            to_sample = unread.claimed.count_ones(),
            to_read = unread.unknown.count_ones(),
            "the missing pieces are known: downloading them, the others wait for their check"
        );
        Ok(Some(KnownFirst { have, unread }))
    }

    async fn known_pieces(
        &self,
        factory: &dyn BitVFactory,
        saved: Option<&dyn BitV>,
        doubtful: bool,
        absent: &BF,
    ) -> anyhow::Result<Known> {
        let lengths = self.metadata.lengths();
        let len = lengths.piece_bitfield_bytes();
        let total = lengths.total_pieces() as usize;
        if let Some(saved) = saved {
            if !doubtful && saved.as_bytes().len() == len {
                let claimed = BF::from_bitslice(saved.as_slice());
                let missing = !claimed.clone();
                return Ok(Known { claimed, missing, begun: false });
            }
        } else if let Some((claimed, mut missing)) =
            factory.load_unread(self.shared.info_hash.into(), len).await?
            // Saved for files that are not there now: it says nothing true of the others.
            && !on_disk::claims_missing(&claimed, absent)
            && claimed[total..].not_any()
        {
            missing |= absent.as_bitslice();
            return Ok(Known { claimed, missing, begun: true });
        }
        Ok(Known {
            claimed: no_pieces(lengths),
            missing: absent.clone(),
            begun: false,
        })
    }
}
