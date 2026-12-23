//! qBittorrent's folder `.unwanted` (issue #54, `crate::unwanted`) for downloads that are in the
//! list already. One brought over by 2.7 or earlier has its files left out at their own places,
//! where nothing was: their parts were downloaded anew, or wait for somebody who has them, while
//! the good ones lie in `.unwanted` next door. So before such a download goes into its session that
//! folder is looked into, once: the pieces that end there are read, and when nothing the download
//! has is lost by it, its files left out are read there from then on.
//!
//! What BoltTorrent made at the files' own places is then a second copy. It is deleted only when it
//! is surely ours (its name is that of an unfinished file, and it was made after the download came
//! into the list) and surely of no worth (every piece the download has of it is whole with the
//! other copy too, read just now, and there is nothing else in it). Anything else stays where it is. Nothing in `.unwanted` is
//! moved, renamed or deleted: qBittorrent may still have the torrent.
//!
//! A file left out that is chosen takes its place out of that folder, whole pieces and all.

use std::collections::{BTreeMap, BTreeSet};

use librqbit::{KeptEnds, ReadOnlyCheck, TorrentLayout};

use super::{moves::journal::Stamp, *};
use crate::{
    disk::{Endings, INCOMPLETE_EXT},
    unwanted::{inside, outside, the_one},
};

/// A file at its own place with more pieces than this was once chosen here: it is left alone, and
/// so many are not read for it at a start.
const MAX_PIECES: usize = 64;

/// A second copy longer than this is looked into only when it takes no room for it: there is
/// little to read then.
const MAX_READ: u64 = 64 * 1024 * 1024;

/// What was found in `.unwanted`.
#[derive(Debug)]
pub(super) struct Aside {
    /// The record as it becomes.
    pub(super) seed: Seed,
    /// The pieces the download has then; None when what it has is not known, or stays.
    have: Option<Vec<u8>>,
    /// How many of them it did not have.
    gained: usize,
    /// The files read there from now on, each where it is and as it was before it was read.
    files: Vec<Seen>,
    /// The second copies of some of them, the same.
    copies: Vec<Seen>,
}

/// A file of the torrent by its index, where it was found, and how.
#[derive(Debug, Clone)]
struct Seen {
    index: usize,
    path: PathBuf,
    stamp: Stamp,
}

impl Seen {
    /// Before it is read: what changes after this is noticed.
    fn now(index: usize, path: PathBuf) -> Option<Self> {
        let stamp = Stamp::at(&path).ok()??;
        Some(Self { index, path, stamp })
    }

    fn is_unchanged(&self) -> bool {
        matches!(Stamp::at(&self.path), Ok(Some(now)) if now.unchanged(&self.stamp))
    }
}

/// One file left out that lies in `.unwanted`.
struct Candidate {
    index: usize,
    rel: Vec<String>,
    /// Its path there, without an ending it may have.
    path: PathBuf,
    there: Seen,
    /// At its own place, too.
    copy: Option<Seen>,
}

fn has(have: &[u8], piece: u32) -> bool {
    have.get(piece as usize / 8).is_some_and(|b| b & (0x80 >> (piece % 8)) != 0)
}

fn put(have: &mut [u8], piece: u32, on: bool) {
    if let Some(b) = have.get_mut(piece as usize / 8) {
        let bit = 0x80 >> (piece % 8);
        *b = if on { *b | bit } else { *b & !bit };
    }
}

fn full(folder: &Path, rel: &[String]) -> PathBuf {
    rel.iter().fold(folder.to_owned(), |p, c| p.join(c))
}

/// The endings a file may have: qBittorrent's own is always one.
fn endings_there(seed: &Seed) -> Endings {
    let mut endings = seed.endings();
    if !endings.all().any(|e| e == INCOMPLETE_EXT) {
        endings.before.push(INCOMPLETE_EXT.to_owned());
    }
    endings
}

/// The files left out that lie in `.unwanted` and not (only) where the list has them.
fn candidates(seed: &Seed, meta: &Metainfo, endings: &Endings) -> Vec<Candidate> {
    let chosen = |index: usize| seed.only_files.as_ref().is_none_or(|c| c.contains(&index));
    let mut folders: HashMap<PathBuf, bool> = HashMap::new();
    let mut out = Vec::new();
    for f in &meta.files {
        if f.length == 0
            || chosen(f.index)
            || meta.deleted.contains_key(&f.index)
            || seed.part_of(f.index).is_some()
            || outside(&f.path).is_some()
        {
            continue;
        }
        let rel = inside(&f.path);
        let path = full(&seed.folder, &rel);
        let Some(dir) = path.parent() else { continue };
        let is_there = *folders.entry(dir.to_owned()).or_insert_with(|| {
            // Not through a link: what is in there must be the torrent's.
            std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir())
        });
        if !is_there {
            continue;
        }
        let Some((there, _)) = the_one(&path, endings, f.length) else { continue };
        let Some(there) = Seen::now(f.index, there) else { continue };
        let own = full(&seed.folder, &f.path);
        let copy = the_one(&own, endings, f.length).and_then(|(path, _)| Seen::now(f.index, path));
        if copy.is_none()
            && crate::disk::names_of(&own, endings)
                .iter()
                .any(|p| std::fs::symlink_metadata(p).is_ok())
        {
            // Something else is there, or two files: not ours to sort out.
            continue;
        }
        out.push(Candidate { index: f.index, rel, path, there, copy });
    }
    out
}

/// It was made after the download came into the list, has the name of an unfinished file and
/// nothing in it but the `ends` of the pieces it shares.
fn is_ours(copy: &Path, own: &Path, seed: &Seed, ends: &KeptEnds, length: u64) -> bool {
    let made = |path: &Path| std::fs::metadata(path).and_then(|m| m.created()).ok();
    copy != own
        && matches!((made(copy), made(&seed.torrent_file)), (Some(copy), Some(ours)) if copy >= ours)
        && (length <= MAX_READ || parts::is_hollow(copy, ends))
        && parts::has_only_ends(copy, ends, length, &|| false)
}

/// Looks into `.unwanted` for the files left out of a download that has not been looked at so.
/// None: there is nothing for it there, or it cannot be told yet. Reads the pieces that end there.
/// Blocks; changes nothing.
pub(super) fn look_for(
    seed: &Seed,
    bytes: &Bytes,
    meta: &Metainfo,
    data: &Path,
) -> anyhow::Result<Option<Aside>> {
    if seed.kind != Kind::Intake
        || seed.looked_aside
        || seed.only_files.is_none()
        || seed.split.is_some()
        || seed.found_part.is_some()
        || seed.marked_complete
    {
        return Ok(None);
    }
    let endings = endings_there(seed);
    let mut candidates = candidates(seed, meta, &endings);
    if candidates.is_empty() {
        return Ok(None);
    }
    let id = Id20::from_str(&seed.info_hash).map_err(|e| anyhow!("{e}"))?;
    let saved = drop_files::saved_pieces(data, id);
    if saved.is_none() && drop_files::has_unread(data, id) {
        // Some of its pieces are not read yet (issue #32): next time.
        return Ok(None);
    }
    let layout = TorrentLayout::of(bytes.clone(), seed.name_rules())?;
    let had = saved.filter(|h| h.len() == (layout.pieces as usize).div_ceil(8));
    let mut done = Aside {
        seed: Seed { looked_aside: true, ..seed.clone() },
        have: None,
        gained: 0,
        files: Vec::new(),
        copies: Vec::new(),
    };
    let Some(had) = had else {
        // Every piece is read anyway: also those that end there, where nothing else is.
        candidates.retain(|c| c.copy.is_none());
        done.take(&candidates, &endings);
        return Ok(Some(done));
    };
    // Of each: the pieces it shares and the ones the download has.
    let pieces_of = |index: usize| -> BTreeSet<u32> {
        let own = layout.pieces_of_file(index);
        let ends = [own.start, own.end.saturating_sub(1)];
        own.filter(|p| {
            has(&had, *p) || ends.contains(p) && layout.files_of_piece(*p).any(|f| f != index)
        })
        .collect()
    };
    candidates.retain(|c| pieces_of(c.index).len() <= MAX_PIECES);
    // With every one of them, and again without those the download would lose a piece by.
    let whole: BTreeMap<u32, bool> = loop {
        let pieces: BTreeSet<u32> = candidates.iter().flat_map(|c| pieces_of(c.index)).collect();
        let pieces: Vec<u32> = pieces.into_iter().collect();
        let read = read_with(seed, bytes, meta, &endings, &candidates)?.check_pieces(&pieces)?;
        let whole: BTreeMap<u32, bool> = pieces.into_iter().zip(read).collect();
        let loses = |c: &Candidate| pieces_of(c.index).iter().any(|p| has(&had, *p) && !whole[p]);
        let before = candidates.len();
        candidates.retain(|c| !loses(c));
        if candidates.len() == before {
            break whole;
        }
    };
    // A copy that has to stay, and nothing better in `.unwanted`: it is read as before.
    let gains = |c: &Candidate| pieces_of(c.index).iter().any(|p| !has(&had, *p) && whole.get(p) == Some(&true));
    let own = |c: &Candidate| {
        let f = meta.files.iter().find(|f| f.index == c.index);
        f.map(|f| full(&seed.folder, &f.path)).unwrap_or_default()
    };
    let ours: BTreeSet<usize> = candidates
        .iter()
        .filter(|c| {
            let ends = layout.kept_ends(c.index);
            let length = layout.files.get(c.index).map_or(0, |f| f.len);
            c.copy.as_ref().is_some_and(|copy| is_ours(&copy.path, &own(c), seed, &ends, length))
        })
        .map(|c| c.index)
        .collect();
    candidates.retain(|c| c.copy.is_none() || gains(c) || ours.contains(&c.index));
    let mut have = had.clone();
    for piece in candidates.iter().flat_map(|c| pieces_of(c.index)) {
        put(&mut have, piece, whole.get(&piece) == Some(&true));
    }
    done.gained = (0..layout.pieces).filter(|p| has(&have, *p) && !has(&had, *p)).count();
    done.have = (have != had).then_some(have);
    let second = candidates.iter().filter(|c| ours.contains(&c.index));
    done.copies = second.filter_map(|c| c.copy.clone()).collect();
    done.take(&candidates, &endings);
    Ok(Some(done))
}

/// The torrent's files to read, `aside` in `.unwanted` and the others where the list has them.
fn read_with(
    seed: &Seed,
    bytes: &Bytes,
    meta: &Metainfo,
    endings: &Endings,
    aside: &[Candidate],
) -> anyhow::Result<ReadOnlyCheck> {
    let place = |index: usize| -> Option<PathBuf> {
        if let Some((part, _)) = seed.part_of(index) {
            return Some(part);
        }
        let file = meta.files.iter().find(|f| f.index == index)?;
        let path = aside
            .iter()
            .find(|c| c.index == index)
            .map_or_else(|| full(&seed.folder, &file.path), |c| c.path.clone());
        crate::disk::names_of(&path, endings).into_iter().find(|p| p.is_file())
    };
    let check = ReadOnlyCheck::new(bytes.clone(), seed.name_rules(), |index, _| place(index))?;
    let deleted = meta.deleted.iter().map(|(index, d)| (*index, d.kept));
    Ok(check.kept(deleted.chain(parts::kept_apart(seed))))
}

impl Aside {
    fn take(&mut self, candidates: &[Candidate], endings: &Endings) {
        for c in candidates {
            self.seed.renames.insert(c.index, c.rel.clone());
        }
        self.files = candidates.iter().map(|c| c.there.clone()).collect();
        if !self.files.is_empty() {
            self.seed.set_endings(endings);
        }
    }

    /// For the journal of the torrent. No ": " in it: the window translates it link by link.
    fn text(&self, deleted: usize) -> String {
        let mut text = format!(
            "Parts of {} files that are not downloaded were found in the folder .unwanted, pieces that need no download {}",
            self.files.len(), self.gained
        );
        if deleted > 0 {
            text.push_str(&format!(". Second copies made by BoltTorrent deleted {deleted}"));
        }
        text
    }
}

impl Shared {
    /// The list reads the files left out where they were found, the pieces that end there are
    /// known, and the second copies go. Returns the new record. An error: the list has them where it
    /// had them, and nothing is gone. Call with `op_lock` held and the download out of its session.
    pub(super) async fn take_aside(
        &self,
        aside: Aside,
        meta: &Metainfo,
    ) -> anyhow::Result<Seed> {
        let hash = aside.seed.info_hash.clone();
        if !aside.files.is_empty() {
            self.check_seed_paths(&aside.seed, meta)?;
            let read = aside.files.clone();
            let is_as_read = move || read.iter().all(Seen::is_unchanged);
            ensure!(
                tokio::task::spawn_blocking(is_as_read).await?,
                "Its files in .unwanted changed while they were read"
            );
        }
        // Before the list: cut off between the two, the look is taken again and finds the same.
        if let Some(have) = &aside.have {
            let id = Id20::from_str(&hash).map_err(|e| anyhow!("{e}"))?;
            let session = self.session(Kind::Intake);
            self.save_pieces(session.as_ref(), id, have.clone().into_boxed_slice()).await?;
            self.verified.lock().remove(&hash);
        }
        let to = &aside.seed;
        let before = self.seed(&hash)?;
        let listed = self.edit_seed(&hash, |s| {
            s.looked_aside = true;
            s.renames.clone_from(&to.renames);
            s.incomplete_suffix.clone_from(&to.incomplete_suffix);
            s.suffixes_before.clone_from(&to.suffixes_before);
            Ok(())
        });
        let seed = match listed {
            Ok(seed) => seed,
            Err(e) => {
                // The pieces are of files the list does not name: all of them are read then.
                if aside.have.is_some() {
                    self.forget_pieces(Kind::Intake, &hash).await?;
                }
                return Err(e);
            }
        };
        if aside.files.is_empty() {
            return Ok(seed);
        }
        let deleted = self.drop_copies(&before, &aside);
        let text = aside.text(deleted);
        tracing::info!("\"{}\": {text}", seed.shown_name());
        self.event(EventKind::CheckDone, Some(&seed), &text);
        Ok(seed)
    }

    /// Deletes the second copies of files of `seed`, as the list had it, each while the first is the
    /// one that was read. How many went.
    fn drop_copies(&self, seed: &Seed, aside: &Aside) -> usize {
        let copies = &aside.copies;
        if copies.is_empty() {
            return 0;
        }
        let Ok((_, meta)) = read_seed_metainfo(seed) else { return 0 };
        let mut deleted = 0;
        let own = meta.files.iter().filter(|f| copies.iter().any(|c| c.index == f.index));
        let free = self.free_among(seed, &meta, own.map(|f| (f.index, f.path.clone())));
        for copy in copies {
            let first = aside.files.iter().find(|f| f.index == copy.index);
            let is_as_read = copy.is_unchanged() && first.is_some_and(Seen::is_unchanged);
            if !free.contains(&copy.index) || !is_as_read {
                tracing::info!("{} stays: it is in use, or changed", copy.path.display());
                continue;
            }
            match std::fs::remove_file(&copy.path) {
                Ok(()) => deleted += 1,
                Err(e) => tracing::info!("{} stays: {e}", copy.path.display()),
            }
        }
        deleted
    }

    /// Files that are chosen now leave `.unwanted` for their own places, before the session writes
    /// them. One whose place is taken, by a file or by another download that will make one there, or
    /// that cannot be moved, downloads where it is. Returns the record as it is then. Call with `op_lock` held.
    pub(super) async fn out_of_unwanted(&self, seed: Seed, files: &[usize]) -> anyhow::Result<Seed> {
        let hash = seed.info_hash.clone();
        let meta = self.metainfo(&hash)?;
        let moves: Vec<(usize, Vec<String>, Vec<String>)> = meta
            .files
            .iter()
            .filter(|f| files.contains(&f.index) && !meta.deleted.contains_key(&f.index))
            .filter_map(|f| Some((f.index, f.path.clone(), outside(&f.path)?)))
            .collect();
        if moves.is_empty() || self.ensure_no_leftover(&hash).is_err() {
            return Ok(seed);
        }
        self.end_file_check(&hash, FilesCheckEnd::Interrupted).await;
        let layout = self.layouts.lock().get(&hash).cloned();
        let endings = seed.endings();
        // Its own place may have become that of another download while it was not there.
        let free = self.free_among(&seed, &meta, moves.iter().map(|(i, _, to)| (*i, to.clone())));
        let rename = |index: usize, from: &[String], to: &[String]| -> anyhow::Result<()> {
            let folder = seed.file_folder(index);
            let taken = crate::disk::names_of(&full(folder, to), &endings)
                .into_iter()
                .find(|p| std::fs::symlink_metadata(p).is_ok());
            if let Some(taken) = taken {
                bail!("{} already exists", taken.display());
            }
            if let Some(layout) = &layout {
                return layout.rename(index, &to.iter().collect::<PathBuf>()).map(drop);
            }
            let names = crate::disk::names_of(&full(folder, from), &endings).into_iter();
            for (from, to) in names.zip(crate::disk::names_of(&full(folder, to), &endings)) {
                if std::fs::symlink_metadata(&from).is_ok() {
                    crate::disk::rename_file(&from, &to)?;
                }
            }
            Ok(())
        };
        let mut moved = Vec::new();
        for (index, from, to) in moves {
            if !free.contains(&index) {
                tracing::info!(
                    "\"{}\": {} is another torrent's. It downloads in .unwanted",
                    seed.shown_name(),
                    full(seed.file_folder(index), &to).display()
                );
                continue;
            }
            match rename(index, &from, &to) {
                Ok(()) => moved.push((index, from, to)),
                Err(e) => tracing::info!("\"{}\": {e:#}. It downloads in .unwanted", seed.shown_name()),
            }
        }
        let own = std::fs::read(&seed.torrent_file)
            .ok()
            .and_then(|bytes| Metainfo::parse_with(&bytes, seed.name_rules()).ok());
        let saved = self.edit_seed(&hash, |s| {
            for (index, _, to) in &moved {
                let own = own.as_ref().and_then(|m| m.files.iter().find(|f| f.index == *index));
                if own.is_some_and(|f| f.path == *to) {
                    s.renames.remove(index);
                } else {
                    s.renames.insert(*index, to.clone());
                }
            }
            Ok(())
        });
        let now = match saved {
            Ok(now) => now,
            Err(e) => {
                for (index, from, to) in &moved {
                    if let Err(back) = rename(*index, to, from) {
                        tracing::warn!("\"{}\": {back:#}", seed.shown_name());
                    }
                }
                return Err(e);
            }
        };
        let mut renamed = (*meta).clone();
        for (index, from, to) in moved {
            if let Some(file) = renamed.files.iter_mut().find(|f| f.index == index) {
                file.path = to;
            }
            let from: PathBuf = from.iter().collect();
            crate::disk::remove_empty_parents(seed.file_folder(index), &[from]);
        }
        self.metadata.lock().insert(hash, Arc::new(renamed));
        Ok(now)
    }
}

#[cfg(test)]
#[path = "unwanted_tests.rs"]
mod tests;
