//! A file left out is chosen and its parts are kept apart (issue #55): it becomes an ordinary file
//! in the torrent's folder, with those bytes in their places, so the files beside it stay whole and
//! nothing is downloaded twice. Until the list says so the small file stays; a crash in between
//! leaves a file more in the torrent's folder, which is the same one the next time.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use anyhow::anyhow;
use librqbit::KeptEnds;

use super::{
    super::{Shared, drop_files, paths, torrent_handle},
    has_only_ends, is_hollow, sweep,
};
use crate::{disk, file_found::FilesCheckEnd, store::Kind};

/// A file longer than this is read only when it takes next to no room.
const MAX_READ: u64 = 64 * 1024 * 1024;

/// A file to make: its small file, its own place, its length.
struct Wanted {
    part: PathBuf,
    ends: KeptEnds,
    own: PathBuf,
    length: u64,
    /// Where it is put together.
    side: PathBuf,
}

/// Makes the files. The ones made, and whether another file lies in the place of one of them: then
/// every piece is read again. An error: nothing was made. Blocks.
fn build(
    files: &[Wanted],
    endings: &disk::Endings,
    ext: bool,
) -> anyhow::Result<(Vec<PathBuf>, bool)> {
    let (mut made, mut check) = (Vec::new(), false);
    let built = files.iter().try_for_each(|f| {
        let there = disk::names_of(&f.own, endings).into_iter().find(|p| p.exists());
        let is_whole = drop_files::is_kept_whole(&f.part, &f.ends);
        if let Some(there) = there {
            // Made here before a crash, or a file somebody put there: that one may have more.
            // One that is too large to be read while a command waits is taken for such.
            check |= !(is_whole
                && drop_files::is_same_file(&there, &f.part, &f.ends, f.length)
                && (f.length <= MAX_READ || is_hollow(&there, &f.ends))
                && has_only_ends(&there, &f.ends, f.length, &|| false));
        } else if is_whole {
            let to = if ext && f.ends.stored() < f.length {
                disk::with_incomplete_ext(&f.own, &endings.now)
            } else {
                f.own.clone()
            };
            drop_files::rebuild(&f.part, &f.side, &to, &f.ends, f.length)?;
            made.push(to);
        }
        anyhow::Ok(())
    });
    if let Err(e) = built {
        made.iter().for_each(|p| drop(std::fs::remove_file(p)));
        return Err(e);
    }
    Ok((made, check))
}

impl Shared {
    /// The files `files` chooses whose parts are kept apart.
    pub(in crate::engine) fn parts_among(&self, hash: &str, files: &[usize]) -> BTreeSet<usize> {
        let store = self.store.lock();
        let parts = store.find(hash).and_then(|seed| seed.parts.as_ref());
        files.iter().copied().filter(|i| parts.is_some_and(|p| p.files.contains_key(i))).collect()
    }

    /// Makes them ordinary files of the download, not chosen yet. The download is out of its session
    /// after it: the caller changes what it chooses and puts it back (`back_to_session`). When it
    /// fails nothing has changed and the download is back already. Call with `op_lock` held.
    pub(in crate::engine) async fn out_of_parts(
        &self,
        hash: &str,
        back: &BTreeSet<usize>,
    ) -> anyhow::Result<()> {
        let done = self.make_whole_files(hash, back).await;
        if done.is_err() {
            self.back_to_session(hash).await;
        }
        done
    }

    async fn make_whole_files(&self, hash: &str, back: &BTreeSet<usize>) -> anyhow::Result<()> {
        self.ensure_drop_over(hash)?;
        let seed = self.seed(hash)?;
        let meta = self.metainfo(hash)?;
        let own = paths::only_files(&meta, back);
        // As for any file a download makes: not through a link, and nobody else's.
        paths::check_output_paths(&seed.folder, &own)?;
        if let Some((path, name)) = self.used_elsewhere(&seed.folder, &own)? {
            anyhow::bail!("{} is a file of \"{name}\" now", path.display());
        }
        self.end_file_check(hash, FilesCheckEnd::Interrupted).await;
        let session = self.session(Kind::Intake);
        if let Some(session) = &session
            && let Some(handle) = torrent_handle(Some(session), hash)
        {
            self.take_out(session, &handle).await?;
        }
        let files: Vec<Wanted> = own
            .files
            .iter()
            .filter_map(|f| {
                let (part, ends) = seed.part_of(f.index)?;
                Some(Wanted {
                    part,
                    ends,
                    own: seed.folder.join(f.path.iter().collect::<PathBuf>()),
                    length: f.length,
                    side: drop_files::kept_file(&seed.folder, hash, f.index),
                })
            })
            .collect();
        let (endings, ext) = (seed.endings(), self.store.lock().settings.incomplete_ext);
        let (made, check) = tokio::task::spawn_blocking(move || build(&files, &endings, ext))
            .await
            .map_err(|e| anyhow!("Internal error: {e}"))??;
        let undo = || made.iter().for_each(|p| drop(std::fs::remove_file(p)));
        if check {
            // Other bytes than the ones that were hashed.
            self.verified.lock().remove(hash);
            if let Err(e) = self.forget_pieces(Kind::Intake, hash).await {
                undo();
                return Err(e);
            }
        }
        let now = self.edit_seed(hash, |s| {
            if let Some(parts) = &mut s.parts {
                parts.files.retain(|i, _| !back.contains(i));
            }
            Ok(())
        });
        let now = now.inspect_err(|_| undo())?;
        let still: BTreeMap<usize, KeptEnds> = now.parts.map(|p| p.files).unwrap_or_default();
        if let Some(parts) = seed.parts {
            sweep(&parts.folder, hash, |index| still.contains_key(&index));
        }
        // The folder they were put together in.
        drop_files::sweep_ends_but(&seed.folder, hash, &now.deleted_files.keys().copied().collect());
        Ok(())
    }
}
