//! The ending of unfinished files, chosen in the settings (issue #37; `crate::disk::Endings`).
//!
//! Each download has the ending its files have in its record (`Seed::incomplete_suffix`), so they
//! are always looked for under the name they were given. Another one chosen in the settings is
//! taken download by download, by the ones open in the session that are not complete
//! (`take_ending`):
//!
//! 1. the list is saved with the new ending and, next to it, the one before
//!    (`Seed::suffixes_before`);
//! 2. the files are renamed (`DiskLayout::sync_names`, as when a file is done);
//! 3. the one before leaves the record once no file has it any more.
//!
//! From 1 to 3 a file is found by any of its names, so a crash in between, a file another program
//! holds or a drive that went away loses nothing: what is left is renamed later. A download that
//! cannot take the ending, because a file of that name is there already, keeps the one it has. One
//! whose files are being moved waits for that: the record of the move names them.

use super::*;
use crate::{
    adding::Carried,
    disk::{self, DiskLayout, Endings},
};

/// An open download that is not complete and has another ending than the chosen one, with the
/// bytes each of its files has and the bytes of each not read yet (issue #32).
pub(super) type Candidate = (String, Arc<DiskLayout>, Vec<u64>, Vec<u64>);

impl Engine {
    /// The ending of unfinished files (`disk::INCOMPLETE_EXT` by default; `set_disk_options` says
    /// whether they get one). The unfinished files there are now are renamed within a second.
    pub fn set_incomplete_suffix(
        &self,
        suffix: String,
    ) -> impl Future<Output = anyhow::Result<()>> + Send + 'static + use<> {
        let suffix = suffix.trim().to_owned();
        let checked = disk::validate_incomplete_suffix(&suffix);
        let update = checked.map(|()| {
            self.update_settings(move |s| {
                s.incomplete_suffix = suffix;
                Ok(())
            })
        });
        async move { update?.await }
    }
}

impl Shared {
    /// The torrent of a new download with the endings its files get and may have: those it was
    /// brought with, or the one chosen in the settings. With another than qBittorrent's, files
    /// left there by qBittorrent, or by this download before, may still end in `.!qB`.
    pub(super) fn with_endings_of_new(
        &self,
        meta: Arc<Metainfo>,
        kind: Kind,
        carried: Option<&Carried>,
    ) -> Arc<Metainfo> {
        if kind != Kind::Intake {
            return meta;
        }
        let endings = match carried {
            Some(c) => Seed {
                incomplete_suffix: c.incomplete_suffix.clone(),
                suffixes_before: c.suffixes_before.clone(),
                ..Seed::default()
            }
            .endings(),
            None => {
                let chosen = self.store.lock().settings.incomplete_suffix.clone();
                let now = disk::suffix_for_new(&meta, &chosen);
                if now != disk::INCOMPLETE_EXT && disk::suffix_fits(&meta, disk::INCOMPLETE_EXT) {
                    Endings::only(disk::INCOMPLETE_EXT).then(&now)
                } else {
                    Endings::only(&now)
                }
            }
        };
        with_endings(meta, endings)
    }

    /// Lets these downloads take `chosen` (the module's comment). Call with `op_lock` held,
    /// before their files are renamed. Whether the list changed.
    pub(super) fn take_ending(&self, chosen: &str, candidates: &[Candidate]) -> bool {
        let candidates: Vec<&Candidate> = candidates
            .iter()
            .filter(|(hash, ..)| !self.files_on_the_way(hash))
            .collect();
        if candidates.is_empty() {
            return false;
        }
        // The names of the other downloads' files, whether they are on the disk yet or not.
        let mut names = self.names_of_downloads();
        let air = self.air_files();
        let mut taking: Vec<(&Candidate, Arc<Metainfo>)> = Vec::new();
        for candidate in candidates {
            let (hash, layout, ..) = candidate;
            let (Ok(seed), Ok(meta)) = (self.seed(hash), self.metainfo(hash)) else {
                continue;
            };
            let next = with_endings(meta.clone(), layout.endings().then(chosen));
            let why = if disk::suffix_fits(&meta, chosen) {
                new_names(&seed, &meta, chosen)
                    .and_then(|new| {
                        let taken = new.iter().find(|p| {
                            names.get(*p).is_some_and(|other| other != hash)
                                || air.owner(p).is_some()
                        });
                        ensure!(
                            taken.is_none(),
                            "{} is a file of another torrent",
                            taken.map(|p| p.display().to_string()).unwrap_or_default()
                        );
                        if let Some(there) = layout.in_the_way_of(chosen)? {
                            bail!("{} is there already", there.display());
                        }
                        names.extend(new.into_iter().map(|p| (p, hash.clone())));
                        Ok(())
                    })
                    .err()
                    .map(|e| format!("{e:#}"))
            } else {
                Some("two of its files would have the same name, or a name would be too long".to_owned())
            };
            match why {
                None => taking.push((candidate, next)),
                Some(why) => {
                    tracing::info!(
                        "\"{}\" keeps the ending {} on its unfinished files: {why}",
                        seed.shown_name(),
                        layout.endings().now
                    );
                    layout.refuse_ending(chosen);
                }
            }
        }
        if taking.is_empty() {
            return false;
        }
        {
            let mut store = self.store.lock();
            let mut before = Vec::with_capacity(taking.len());
            for ((hash, ..), next) in &taking {
                if let Some(seed) = store.find_mut(hash) {
                    before.push((seed.incomplete_suffix.clone(), seed.suffixes_before.clone()));
                    seed.set_endings(&next.endings);
                } else {
                    before.push((None, Vec::new()));
                }
            }
            // On the disk before the first file has its new name.
            if let Err(e) = store.save() {
                for (((hash, layout, ..), _), (suffix, past)) in taking.iter().zip(before) {
                    if let Some(seed) = store.find_mut(hash) {
                        seed.incomplete_suffix = suffix;
                        seed.suffixes_before = past;
                    }
                    layout.refuse_ending(chosen);
                }
                tracing::warn!("The unfinished files keep their ending for now: {e:#}");
                return false;
            }
        }
        tracing::info!("{} downloads take the ending {chosen} for unfinished files", taking.len());
        for ((hash, layout, ..), next) in taking {
            layout.set_endings(next.endings.clone());
            self.metadata.lock().insert(hash.clone(), next);
        }
        true
    }

    /// The endings from before leave the record of an open download once none of its files has
    /// them. Call with `op_lock` held, after its files were renamed. Whether the list changed,
    /// which is saved with the next change or second.
    pub(super) fn forget_past_endings(&self, hash: &str, layout: &DiskLayout) -> bool {
        let endings = layout.endings();
        if endings.before.is_empty() || self.files_on_the_way(hash) || !layout.past_endings_gone() {
            return false;
        }
        let only = Endings::only(&endings.now);
        if let Some(seed) = self.store.lock().find_mut(hash) {
            seed.set_endings(&only);
        }
        layout.set_endings(only.clone());
        let mut metadata = self.metadata.lock();
        if let Some(meta) = metadata.get(hash).cloned() {
            metadata.insert(hash.to_owned(), with_endings(meta, only));
        }
        true
    }

    /// Its files are being moved, or the record of a move still names them as they were.
    fn files_on_the_way(&self, hash: &str) -> bool {
        self.moving.lock().contains_key(hash)
            || self.held_moves.lock().contains_key(hash)
            || self.ensure_no_leftover(hash).is_err()
    }

    /// Every name of every file of the downloads in the list, as `path_key` spells it, with the
    /// download's hash.
    pub(super) fn names_of_downloads(&self) -> HashMap<PathBuf, String> {
        let seeds: Vec<Seed> = self
            .store
            .lock()
            .seeds
            .iter()
            .filter(|s| s.kind == Kind::Intake)
            .cloned()
            .collect();
        let mut names = HashMap::new();
        for seed in &seeds {
            let Ok(meta) = self.metainfo(&seed.info_hash) else {
                continue;
            };
            for ending in std::iter::once("").chain(meta.endings.all()) {
                match new_names(seed, &meta, ending) {
                    Ok(new) => names.extend(new.into_iter().map(|p| (p, seed.info_hash.clone()))),
                    Err(e) => tracing::debug!("\"{}\": {e:#}", seed.shown_name()),
                }
            }
        }
        names
    }
}

/// The names of the files of `seed` with `ending`, in the folders it has them in, as `path_key`
/// spells them.
fn new_names(seed: &Seed, meta: &Metainfo, ending: &str) -> anyhow::Result<Vec<PathBuf>> {
    let mut folders = vec![path_key(&seed.folder)?];
    if let Some(split) = &seed.split {
        folders.push(path_key(&split.folder)?);
    }
    Ok(folders.iter().flat_map(|root| names_in(root, meta, ending)).collect())
}

/// The names of the files of `meta` with `ending` in `root`, a folder as `path_key` spells it.
pub(super) fn names_in<'a>(
    root: &'a Path,
    meta: &'a Metainfo,
    ending: &'a str,
) -> impl Iterator<Item = PathBuf> + 'a {
    meta.files.iter().map(move |f| {
        let own = root.join(f.path.iter().collect::<PathBuf>());
        normalize_path_case(disk::with_incomplete_ext(&own, ending).as_os_str())
    })
}

/// `meta` with these endings.
fn with_endings(meta: Arc<Metainfo>, endings: Endings) -> Arc<Metainfo> {
    if meta.endings == endings {
        return meta;
    }
    let mut named = (*meta).clone();
    named.endings = endings;
    Arc::new(named)
}

/// `meta` of a new download going to `folder` without the past endings (`Endings::before`) none
/// of its files there has.
pub(super) fn without_absent(meta: Arc<Metainfo>, folder: &Path) -> Arc<Metainfo> {
    let mut endings = meta.endings.clone();
    endings.before.retain(|e| {
        meta.paths().any(|(rel, _)| {
            std::fs::symlink_metadata(disk::with_incomplete_ext(&folder.join(rel), e)).is_ok()
        })
    });
    with_endings(meta, endings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::trust::tests::{PIECE, listed, offline, put, session, set_files};
    use std::fs;

    /// Seconds of the engine until `done` says so of the download, open and checked.
    async fn until(engine: &Engine, hash: &str, what: &str, done: impl Fn() -> bool) {
        let sh = &engine.shared;
        for _ in 0..500 {
            sh.tick().await;
            let open = torrent_handle(sh.session(Kind::Intake).as_ref(), hash)
                .is_some_and(|h| matches!(h.stats().state, TorrentStatsState::Live));
            if open && done() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{what}");
    }

    fn have(engine: &Engine, hash: &str) -> u64 {
        torrent_handle(engine.shared.session(Kind::Intake).as_ref(), hash)
            .map_or(0, |h| h.stats().progress_bytes)
    }

    /// The session gives an unfinished file its whole length: only what it holds is looked at.
    fn begins(path: &Path, data: &[u8]) -> bool {
        fs::read(path).is_ok_and(|all| all.starts_with(data))
    }

    fn saved(root: &Path, hash: &str) -> Seed {
        let store = Store::load(root.join("state/seeds.json")).unwrap();
        store.find(hash).unwrap().clone()
    }

    /// Issue #37: another ending renames the unfinished files there are, keeps what they hold, and
    /// leaves the finished one and everybody else's alone; the list remembers it. A download with
    /// somebody's file in the way keeps the ending it has.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn another_ending_renames_the_unfinished_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        let hash = listed(&engine, root).await;
        engine.shared.store.lock().settings.incomplete_ext = true;
        let content = engine.shared.seed(&hash).unwrap().folder;
        let files = set_files();
        // a.bin whole, b/b.bin with its first piece, c.bin not there; a stranger's file.
        let piece = files[1].1[..PIECE].to_vec();
        put(
            &content,
            &[
                ("a.bin.!qB", files[0].1.clone()),
                ("b/b.bin.!qB", piece.clone()),
                ("other.!qB", b"theirs".to_vec()),
            ],
        );
        let s = session(&engine, root).await;
        engine.shared.attach(&s, &engine.shared.seed(&hash).unwrap(), Vec::new(), true).await;
        until(&engine, &hash, "checked", || {
            have(&engine, &hash) == 3 * PIECE as u64 && content.join("a.bin").exists()
        })
        .await;
        assert!(content.join("b/b.bin.!qB").exists());

        for bad in [".exe", "part", ".a/b", ".torrent", ".mkv", ""] {
            assert!(engine.set_incomplete_suffix(bad.into()).await.is_err(), "{bad}");
        }
        engine.set_incomplete_suffix(" .part ".into()).await.unwrap();
        until(&engine, &hash, "renamed", || {
            content.join("b/b.bin.part").exists()
                && engine.shared.seed(&hash).unwrap().suffixes_before.is_empty()
        })
        .await;
        assert!(begins(&content.join("b/b.bin.part"), &piece));
        assert!(!content.join("b/b.bin.!qB").exists());
        assert!(content.join("a.bin").exists() && !content.join("a.bin.part").exists());
        assert_eq!(fs::read(content.join("other.!qB")).unwrap(), b"theirs");
        assert_eq!(have(&engine, &hash), 3 * PIECE as u64);
        engine.shared.save().await.unwrap();
        let seed = saved(root, &hash);
        assert_eq!(seed.incomplete_suffix.as_deref(), Some(".part"));
        assert!(seed.suffixes_before.is_empty());
        assert_eq!(engine.shared.metainfo(&hash).unwrap().endings, seed.endings());

        // In the way: nothing is renamed, nobody's file is touched.
        put(&content, &[("c.bin.!bt", b"theirs too".to_vec())]);
        engine.set_incomplete_suffix(".!bt".into()).await.unwrap();
        for _ in 0..5 {
            engine.shared.tick().await;
        }
        assert!(begins(&content.join("b/b.bin.part"), &piece));
        assert_eq!(fs::read(content.join("c.bin.!bt")).unwrap(), b"theirs too");
        assert_eq!(engine.shared.seed(&hash).unwrap().incomplete_suffix.as_deref(), Some(".part"));

        // Back to qBittorrent's: the record is as one from before the ending could be chosen.
        engine.set_incomplete_suffix(".!qB".into()).await.unwrap();
        until(&engine, &hash, "back", || content.join("b/b.bin.!qB").exists()).await;
        assert_eq!(engine.shared.seed(&hash).unwrap().incomplete_suffix, None);
        // Switched off: its own name.
        engine.set_disk_options(false, None, false, false).await.unwrap();
        until(&engine, &hash, "own name", || content.join("b/b.bin").exists()).await;
        s.stop().await;
    }

    /// The program ended while the files were being renamed: one has the new ending, one the old
    /// one. Both are found at the next start, nothing is downloaded again, and the rest is renamed.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_change_cut_short_is_finished_at_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let files = set_files();
        let hash;
        let content;
        {
            let engine = offline(root);
            hash = listed(&engine, root).await;
            content = engine.shared.seed(&hash).unwrap().folder;
            let mut store = engine.shared.store.lock();
            store.settings.incomplete_ext = true;
            store.settings.incomplete_suffix = ".part".into();
            let seed = store.find_mut(&hash).unwrap();
            // As `take_ending` saves it before the first file is renamed.
            seed.set_endings(&Endings::only(".!qB").then(".part"));
            store.save().unwrap();
        }
        put(
            &content,
            &[
                ("a.bin.part", files[0].1[..PIECE].to_vec()),
                ("b/b.bin.!qB", files[1].1[..PIECE].to_vec()),
            ],
        );
        let engine = offline(root);
        assert_eq!(saved(root, &hash).suffixes_before, [".!qB"]);
        // Its names are taken in the list, by either ending.
        assert!(engine.shared.owner_of_file(&content.join("b/b.bin.!qB")).unwrap().is_some());
        assert!(engine.shared.owner_of_file(&content.join("b/b.bin.part")).unwrap().is_some());
        let s = session(&engine, root).await;
        engine.shared.attach(&s, &engine.shared.seed(&hash).unwrap(), Vec::new(), false).await;
        until(&engine, &hash, "renamed", || {
            content.join("b/b.bin.part").exists()
                && engine.shared.seed(&hash).unwrap().suffixes_before.is_empty()
        })
        .await;
        assert_eq!(have(&engine, &hash), 2 * PIECE as u64, "nothing is lost");
        assert!(begins(&content.join("a.bin.part"), &files[0].1[..PIECE]));
        assert!(begins(&content.join("b/b.bin.part"), &files[1].1[..PIECE]));
        assert!(!content.join("b/b.bin.!qB").exists() && !content.join("a.bin.!qB").exists());
        s.stop().await;
    }

    /// A download added while another ending than qBittorrent's is chosen still takes up what
    /// qBittorrent left there; a rename, a move and a removal with the files go by its ending.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_new_download_takes_up_files_left_by_qbittorrent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let engine = offline(root);
        engine.shared.store.lock().settings.incomplete_ext = true;
        engine.set_incomplete_suffix(".part".into()).await.unwrap();
        let files = set_files();
        let content = root.join("in").join("Set");
        put(&content, &[("b/b.bin.!qB", files[1].1[..PIECE].to_vec())]);
        let hash = listed(&engine, root).await;
        let sh = &engine.shared;
        assert_eq!(sh.seed(&hash).unwrap().folder, content);
        assert_eq!(sh.seed(&hash).unwrap().suffixes_before, [".!qB"]);
        let s = session(&engine, root).await;
        sh.attach(&s, &sh.seed(&hash).unwrap(), Vec::new(), false).await;
        until(&engine, &hash, "taken up", || {
            content.join("b/b.bin.part").exists() && have(&engine, &hash) == PIECE as u64
        })
        .await;
        engine
            .rename_path(&hash, vec!["b".into(), "b.bin".into()], "c.dat".into())
            .await
            .unwrap();
        assert!(content.join("b/c.dat.part").exists() && !content.join("b/b.bin.part").exists());
        assert!(
            engine
                .rename_path(&hash, vec!["b".into(), "c.dat".into()], "c.part".into())
                .await
                .is_err()
        );
        engine.move_storage(&hash, root.join("out")).await.unwrap();
        let moved = sh.seed(&hash).unwrap().folder;
        assert!(moved.starts_with(root.join("out")));
        assert!(moved.join("b/c.dat.part").exists() && !content.join("b/c.dat.part").exists());
        // Somebody's file with qBittorrent's ending stays when the download goes with its files.
        put(&moved, &[("b/c.dat.!qB", b"theirs".to_vec())]);
        sh.store.lock().settings.adding.remove_mode = crate::adding::RemoveMode::Delete;
        engine.remove(&hash, true).await.unwrap();
        assert!(!moved.join("b/c.dat.part").exists());
        assert_eq!(fs::read(moved.join("b/c.dat.!qB")).unwrap(), b"theirs");
        s.stop().await;
    }
}
