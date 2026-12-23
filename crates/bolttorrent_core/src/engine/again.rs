//! Nothing that was complete is downloaded again without the user's word (issues #43 and #44). A
//! download that was complete, here or in the client it came from, and whose files are not found
//! stands still with the folder it looked in, whatever starts it: the start of the program, a
//! resume, a force start, the queue, a check. A check reads what is there and downloads nothing
//! of it; `Engine::download_again` is the word. What never was complete downloads what it lacks,
//! as ever (issue #32).

use super::*;
use crate::status::FoundFiles;

/// The files are not where the list has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FilesLost {
    pub(super) folder: PathBuf,
    pub(super) missing: usize,
    pub(super) of: usize,
    /// Another folder that holds so many of them by today's names, but not all that are here.
    pub(super) other: Option<(PathBuf, usize)>,
}

impl std::error::Error for FilesLost {}

impl std::fmt::Display for FilesLost {
    /// No ": " in these messages: the window translates them link by link at ": ".
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { folder, missing, of, other } = self;
        if missing < of {
            write!(f, "{missing} of {of} files are not in ")?;
        } else {
            f.write_str("The files are not in ")?;
        }
        write!(f, "{}", folder.display())?;
        if let Some((other, found)) = other {
            write!(f, ", but {found} found in {}", other.display())?;
        }
        f.write_str(
            ". Put them back and check again, choose the folder they are in, or download them again",
        )
    }
}

/// The files the download is there for: chosen, and not empty.
pub(super) fn wanted<'a>(
    seed: &'a Seed,
    meta: &'a Metainfo,
) -> impl Iterator<Item = &'a PreviewFile> {
    let chosen = |index: &usize| seed.only_files.as_ref().is_none_or(|c| c.contains(index));
    meta.files.iter().filter(move |f| f.length > 0 && chosen(&f.index))
}

/// Refuses a finished download that lacks a file, as `there` finds them. Attached without this,
/// it would count as a new download into empty files.
pub(super) fn ensure_there(
    seed: &Seed,
    meta: &Metainfo,
    there: impl Fn(&PreviewFile) -> bool,
) -> anyhow::Result<()> {
    let of = wanted(seed, meta).count();
    let missing = wanted(seed, meta).filter(|f| !there(f)).count();
    if missing == 0 {
        return Ok(());
    }
    Err(FilesLost { folder: seed.folder.clone(), missing, of, other: None }.into())
}

/// A download the list calls unfinished that was complete once: it has seeded. Builds up to 2.6.0
/// forgot that it was finished when a check did not find its files, and then downloaded them all
/// again. Only with every file chosen, so that nothing chosen since passes for lost.
pub(super) fn was_complete(seed: &Seed) -> bool {
    seed.kind == Kind::Intake
        && seed.finished_unix.is_none()
        && seed.seeding_secs > 0
        && !seed.fetch_again
        && seed.only_files.is_none()
        && seed.found_part.is_none()
        && seed.deleted_files.is_empty()
}

/// Whether a file on the disk has nothing in it: made for a download that then wrote no piece.
pub(super) fn is_blank(path: &Path, length: u64) -> bool {
    crate::disk::room_taken(path, length) == 0
}

/// What the check of a download that was complete found, when it is not a matter of a damaged
/// piece or two, which are downloaded again as ever: a file with room for a whole piece that has
/// none right, or nothing right at all. Under their names lie other files (the ones a download
/// into the wrong names had only begun, another version), so it waits like one pointed at a
/// folder with a part of its files. `progress`: the bytes found whole, by file index.
pub(super) fn not_its_files(seed: &Seed, meta: &Metainfo, progress: &[u64]) -> Option<FoundFiles> {
    let mut found = FoundFiles {
        folder: seed.folder.clone(),
        ..FoundFiles::default()
    };
    let mut other = false;
    for file in wanted(seed, meta) {
        let good = progress.get(file.index).copied().unwrap_or(0).min(file.length);
        found.total += 1;
        found.found += 1;
        found.selected_bytes += file.length;
        found.verified_bytes += good;
        if good == file.length {
            found.verified += 1;
        } else if good > 0 {
            found.partly += 1;
        } else {
            found.mismatched += 1;
            other |= file.length >= 2 * u64::from(meta.piece_length);
        }
    }
    (found.total > 0 && (other || found.verified_bytes == 0)).then_some(found)
}

impl Engine {
    /// "Download again": a download whose files are not found downloads the missing ones into its
    /// folder. What is there is checked first.
    pub fn download_again(&self, hash: &str) -> Answer<()> {
        let hash = hash.to_owned();
        self.run(|sh| async move { sh.download_again(&hash).await })
    }
}

impl Shared {
    async fn download_again(self: &Arc<Self>, hash: &str) -> anyhow::Result<()> {
        if self.directs.has(hash) {
            return self.direct_again(hash).await;
        }
        let _guard = self.op_lock.lock().await;
        let seed = self.seed(hash)?;
        ensure!(seed.kind == Kind::Intake, "Air only seeds and downloads nothing");
        self.require_session(Kind::Intake)?;
        self.ensure_not_moving(hash)?;
        self.edit_seed(hash, |s| {
            // Kept, so that a restart before its first piece does not ask again.
            s.fetch_again = true;
            s.finished_unix = None;
            s.found_part = None;
            s.set_pause_reason(None);
            Ok(())
        })?;
        tracing::info!(
            "\"{}\": its missing files download again in {}",
            seed.shown_name(),
            seed.folder.display()
        );
        self.check_again(hash).await?;
        self.finish_action(Kind::Intake).await
    }

    /// Before a check: a download that was complete and whose files are gone is refused, as at a
    /// start, and leaves its session. A check of it would download them. One whose files lie under
    /// other names gets those. Returns the record to check. Call with `op_lock` held.
    pub(super) async fn ensure_there_to_check(
        &self,
        session: &Arc<Session>,
        seed: Seed,
    ) -> anyhow::Result<Seed> {
        if seed.kind != Kind::Intake {
            return Ok(seed);
        }
        let (mended, lost) = match self.prepare_off_thread(&without_aside(&seed)).await {
            Ok(p) if p.mended.is_none() => return Ok(seed),
            Ok(p) => (p.mended.map(|m| (m, p.meta)), p.lost),
            Err(e) => match e.downcast::<FilesLost>() {
                Ok(lost) => (None, Some(lost)),
                // The check says it, by its own rules.
                Err(_) => return Ok(seed),
            },
        };
        let hash = seed.info_hash.as_str();
        if let Some(handle) = torrent_handle(Some(session), hash) {
            session
                .forget_keep_fastresume(TorrentIdOrHash::Hash(handle.info_hash()))
                .await?;
            self.telemetry.lock().observed.remove(hash);
            self.layouts.lock().remove(hash);
        }
        let seed = match &mended {
            Some((mended, meta)) => self.take_names(mended, meta).await?,
            None => seed,
        };
        let Some(lost) = lost else {
            return Ok(seed);
        };
        self.record_fault(&seed, anyhow!(lost.clone()));
        self.publish();
        Err(lost.into())
    }

    /// Whether a download that was complete lacks its files now, its session apart: what is
    /// chosen in it then does not make it an unfinished one.
    pub(super) async fn is_lost(&self, seed: &Seed) -> bool {
        seed.finished_unix.is_some()
            && match self.prepare_off_thread(&without_aside(seed)).await {
                Ok(p) => p.lost.is_some(),
                Err(e) => e.is::<FilesLost>(),
            }
    }
}

/// The record for a look that asks only for names: nothing is read in `.unwanted` for it (issue #54).
fn without_aside(seed: &Seed) -> Seed {
    Seed { looked_aside: true, ..seed.clone() }
}
