//! The folder for parts of files left out (issue #55, `EngineSettings::parts_folder`).
//!
//! A piece can begin in a chosen file and end in one left out. It is downloaded whole, and what of
//! it belongs to the file left out needs a place. Without this folder that is the file itself, made
//! in the torrent's folder with its whole size and next to nothing in it. With it, only the bytes
//! that are needed are kept, in a small file under `<folder>/<info hash>/`: the ends of the file,
//! as "Delete from disk" keeps them (`KeptEnds`, issue #34). The storage reads and writes them there
//! (`disk::Place::apart`), so such a piece is checked and given to others like any.
//!
//! `Seed::parts` says which files' parts are there, and in which folder. It is the record that
//! counts: a download whose record names another folder than the settings do is brought in line
//! later, one after the other (`settle_parts`), and so is one whose files left out still lie among
//! its files when the option is turned on. For that it leaves its session for a moment. The small files
//! are written, flushed and hashed first, then the list names them, and only then do the files they
//! were made of go: one of ours that holds nothing else (`is_leftover`). What is done is noted
//! before it is begun (`record.rs`), and a start after a power cut finishes or undoes it.
//!
//! A folder that is not there takes nothing from the chosen files (issue #54): the shared pieces are
//! offered to nobody and asked of nobody, and the window says so once for all downloads
//! (`Snapshot::parts_gone`). When it is back, or another folder is named that has the small files, the
//! pieces are read again.

use std::collections::{BTreeMap, BTreeSet};

use librqbit::{KeptEnds, ReadOnlyCheck, TorrentLayout};

use super::{moves::journal::Stamp, *};
use crate::{
    disk::{Endings, INCOMPLETE_EXT, part_path},
    status::PartsGone,
    store::Parts,
    unwanted::{outside, the_one},
};
use record::{Entry, Record};

mod back;
mod record;

/// How often it is looked whether the folders are there.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// A sparse file takes its room in steps, at both ends.
const ROOM_STEPS: u64 = 256 * 1024;

/// What `Shared` holds of it.
#[derive(Default)]
pub(super) struct PartsState {
    /// Downloads to bring in line with the settings.
    due: Mutex<BTreeSet<String>>,
    /// The list was looked through for those once.
    looked: AtomicBool,
    /// A round is under way.
    busy: AtomicBool,
    last: Mutex<Option<Instant>>,
    /// Whether each folder was there when its downloads went into their session.
    here: Mutex<HashMap<PathBuf, bool>>,
    /// Downloads to put into their session anew, a folder being back or gone.
    again: Mutex<BTreeSet<String>>,
    gone: Mutex<Option<PartsGone>>,
    /// Folders the small files of a torrent that left the list are still to go from. They go in a
    /// moment, on a thread of their own, and the torrent may be back by then.
    leaving: Arc<Mutex<HashMap<String, PathBuf>>>,
}

/// A file left out whose parts go into the folder.
struct Item {
    index: usize,
    length: u64,
    ends: KeptEnds,
    /// What they are taken from. None: nothing of it is anywhere, or it is in its place already.
    from: Option<From>,
    /// Its own place in the torrent's folder, when the record has it in `.unwanted` and it is to
    /// leave that.
    own: Option<Vec<String>>,
}

struct From {
    path: PathBuf,
    stamp: Stamp,
    /// The folder it is in, and its path there: a folder left empty behind it goes.
    root: PathBuf,
    rel: PathBuf,
    /// It is a small file itself, in another folder.
    is_part: bool,
}

impl Item {
    /// What it is taken from is as it was when it was read, and where nothing was is nothing. Asks
    /// for names, sizes and times only.
    fn is_as_read(&self, seed: &Seed, meta: &Metainfo) -> bool {
        match &self.from {
            Some(from) => {
                matches!(Stamp::at(&from.path), Ok(Some(now)) if now.unchanged(&from.stamp))
            }
            None if seed.part_of(self.index).is_some() => true,
            None => meta.files.iter().filter(|f| f.index == self.index).all(|f| {
                let own = seed.file_folder(f.index).join(f.path.iter().collect::<PathBuf>());
                crate::disk::names_of(&own, &with_incomplete(seed))
                    .iter()
                    .all(|p| std::fs::symlink_metadata(p).is_err())
            }),
        }
    }
}

/// The endings a file of the download may have; the one other clients give is always among them.
fn with_incomplete(seed: &Seed) -> Endings {
    let mut endings = seed.endings();
    if !endings.all().any(|e| e == INCOMPLETE_EXT) {
        endings.before.push(INCOMPLETE_EXT.to_owned());
    }
    endings
}

/// What became of a download that was due.
enum Settled {
    Done,
    /// Not now: it is checked, moved or not in its session yet.
    Later,
}

fn has(have: &[u8], piece: u32) -> bool {
    have.get(piece as usize / 8).is_some_and(|b| b & (0x80 >> (piece % 8)) != 0)
}

/// The pieces of the file with a byte of another file in them: the first and the last at most.
fn shared_pieces(layout: &TorrentLayout, index: usize) -> BTreeSet<u32> {
    let own = layout.pieces_of_file(index);
    [own.start, own.end.saturating_sub(1)]
        .into_iter()
        .filter(|p| own.contains(p) && layout.files_of_piece(*p).any(|f| f != index))
        .collect()
}

/// Between its ends the file has only zeros, or it ends inside them: a download made it and wrote
/// nothing else to it. False as well when it cannot be read, or the reading was stopped. What the
/// drive has no room for is not read; a file with all of its room takes as long as it is large.
pub(super) fn has_only_ends(
    path: &Path,
    ends: &KeptEnds,
    length: u64,
    stop: &dyn Fn() -> bool,
) -> bool {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let gone = ends.gone(length);
    let read = || -> std::io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        let to = gone.end.min(file.metadata()?.len());
        let mut buf = vec![0; 1 << 20];
        let mut at = gone.start;
        while let Some(next) = crate::disk::next_written(&file, at, to) {
            if stop() {
                return Ok(false);
            }
            file.seek(SeekFrom::Start(next))?;
            let most = usize::try_from(to - next).unwrap_or(usize::MAX).min(buf.len());
            let n = file.read(&mut buf[..most])?;
            if n == 0 {
                break;
            }
            if buf[..n].iter().any(|b| *b != 0) {
                return Ok(false);
            }
            at = next + n as u64;
        }
        Ok(true)
    };
    read().unwrap_or(false)
}

/// It takes hardly more room than its ends, as a file a download made for those does. A copy of
/// one, or one on a drive that knows no such files, takes all of its size.
pub(super) fn is_hollow(path: &Path, ends: &KeptEnds) -> bool {
    std::fs::metadata(path).is_ok_and(|m| {
        crate::disk::is_sparse(&m)
            && crate::disk::room_taken(path, m.len()) <= ends.stored() + ROOM_STEPS
    })
}

/// The file has nothing but the ends of the pieces it shares, and is no file of the user's: it has
/// the name of an unfinished file, or its own and was made hollow. Whatever has more in it stays,
/// also when the download knows of no whole piece there: what another client put into it may never
/// have been read here. So does one that is whole, however small: it was wanted once, or is
/// somebody's.
fn is_leftover(
    path: &Path,
    own: &Path,
    f: &PreviewFile,
    ends: &KeptEnds,
    layout: &TorrentLayout,
    have: &[u8],
    stop: &dyn Fn() -> bool,
) -> bool {
    let (index, length) = (f.index, f.length);
    if path == own {
        if layout.pieces_of_file(index).all(|p| has(have, p)) {
            return false;
        }
        // One cut short inside its first piece, which was hashed with it.
        let is_head = std::fs::metadata(path).is_ok_and(|m| m.len() <= ends.head && m.len() < length)
            && has(have, layout.pieces_of_file(index).start);
        if !is_head && !is_hollow(path, ends) {
            return false;
        }
    }
    has_only_ends(path, ends, length, stop)
}

/// What is to be done for a download. None: nothing but to note that it was looked at. Blocks, for as
/// long as it takes to read the files left over: never with `op_lock` held.
fn plan(
    seed: &Seed,
    meta: &Metainfo,
    layout: &TorrentLayout,
    have: &[u8],
    target: &Path,
    stop: &dyn Fn() -> bool,
) -> anyhow::Result<Option<Vec<Item>>> {
    let chosen = |index: usize| seed.only_files.as_ref().is_none_or(|c| c.contains(&index));
    let endings = with_incomplete(seed);
    let (mut items, mut is_needed) = (Vec::new(), false);
    for f in meta.files.iter().filter(|f| f.length > 0 && !chosen(f.index)) {
        if meta.deleted.contains_key(&f.index) {
            continue;
        }
        let mut item = Item {
            index: f.index,
            length: f.length,
            ends: layout.kept_ends(f.index),
            from: None,
            own: outside(&f.path),
        };
        if let Some((old, ends)) = seed.part_of(f.index) {
            let dir = seed.parts.as_ref().map(|p| p.folder.clone()).unwrap_or_default();
            if dir == target {
                continue;
            }
            ensure!(
                !crate::disk::same_folder(&dir, target)?,
                "{} and {} are one folder",
                dir.display(),
                target.display()
            );
            // Another folder is named now: what is there goes along, or is in the new one already.
            item.ends = ends;
            if let Ok(Some(stamp)) = Stamp::at(&old) {
                let rel = old.strip_prefix(&dir).map(Path::to_owned).unwrap_or_default();
                item.from = Some(From { path: old, stamp, root: dir, rel, is_part: true });
            }
            is_needed = true;
            items.push(item);
            continue;
        }
        if item.ends.stored() == 0 {
            continue;
        }
        let root = seed.file_folder(f.index).to_owned();
        let rel: PathBuf = f.path.iter().collect();
        let own = root.join(&rel);
        let is_there = crate::disk::names_of(&own, &endings)
            .iter()
            .any(|p| std::fs::symlink_metadata(p).is_ok());
        if !is_there {
            // It is made there, when a piece it shares comes.
            is_needed |= shared_pieces(layout, f.index).iter().any(|p| !has(have, *p));
            items.push(item);
            continue;
        }
        let Some((path, _)) = the_one(&own, &endings, f.length) else {
            continue;
        };
        if is_leftover(&path, &own, f, &item.ends, layout, have, stop)
            && let Some(stamp) = Stamp::at(&path)?
        {
            let rel = path.strip_prefix(&root).map(Path::to_owned).unwrap_or(rel);
            item.from = Some(From { path, stamp, root, rel, is_part: false });
            is_needed = true;
            items.push(item);
        }
    }
    Ok(is_needed.then_some(items))
}

/// A download out of its session, and what is to be done for it.
struct Work {
    seed: Seed,
    bytes: Bytes,
    meta: Metainfo,
    layout: TorrentLayout,
    /// The pieces it has.
    have: Vec<u8>,
    items: Vec<Item>,
}

/// Writes the small files into `target` and hashes every shared piece the download has, read as it
/// will be read from now on. An error: nothing has changed. Blocks.
fn write_parts(work: &Work, target: &Path, data: &Path) -> anyhow::Result<Record> {
    let Work { seed, bytes, meta, layout, have, items } = work;
    ensure!(target.is_dir(), "The folder {} is not there", target.display());
    let record = Record {
        hash: seed.info_hash.clone(),
        target: target.to_owned(),
        files: items
            .iter()
            .map(|i| Entry {
                index: i.index,
                from: i.from.as_ref().map(|f| f.path.clone()),
                stamp: i.from.as_ref().map(|f| f.stamp.clone()),
                root: i.from.as_ref().map(|f| f.root.clone()).unwrap_or_default(),
                rel: i.from.as_ref().map(|f| f.rel.clone()).unwrap_or_default(),
            })
            .collect(),
    };
    let written = (|| {
        record.save(data)?;
        let mut pieces = BTreeSet::new();
        for item in items {
            let Some(from) = &item.from else { continue };
            let to = part_path(target, &seed.info_hash, item.index);
            if from.is_part {
                record::copy(&from.path, &to)?;
            } else {
                drop_files::write_side(&from.path, &to, &item.ends, item.length)?;
            }
            pieces.extend(shared_pieces(layout, item.index).into_iter().filter(|p| has(have, *p)));
        }
        #[cfg(test)]
        tests::reached(&seed.info_hash, tests::At::Written);
        let mut kept: BTreeMap<usize, (PathBuf, KeptEnds)> = meta
            .files
            .iter()
            .filter_map(|f| Some((f.index, seed.part_of(f.index)?)))
            .collect();
        kept.extend(
            items.iter().map(|i| (i.index, (part_path(target, &seed.info_hash, i.index), i.ends))),
        );
        let pieces: Vec<u32> = pieces.into_iter().collect();
        let whole = read_only(seed, bytes, meta, &kept)?.check_pieces(&pieces)?;
        ensure!(
            whole.iter().all(|w| *w),
            "A piece its files share is damaged on the disk. Check the files first"
        );
        for item in items {
            if let Some(from) = &item.from {
                ensure!(
                    Stamp::at(&from.path)?.is_some_and(|now| now.unchanged(&from.stamp)),
                    "{} changed meanwhile",
                    from.path.display()
                );
            }
        }
        anyhow::Ok(())
    })();
    if let Err(e) = written {
        record.undo(data, seed);
        return Err(e);
    }
    Ok(record)
}

/// The torrent's files to read: those in `kept` from their small files, the others where the list
/// has them.
fn read_only(
    seed: &Seed,
    bytes: &Bytes,
    meta: &Metainfo,
    kept: &BTreeMap<usize, (PathBuf, KeptEnds)>,
) -> anyhow::Result<ReadOnlyCheck> {
    let place = |index: usize| -> Option<PathBuf> {
        if let Some((path, _)) = kept.get(&index) {
            return Some(path.clone());
        }
        let file = meta.files.iter().find(|f| f.index == index)?;
        let path = seed.file_folder(index).join(file.path.iter().collect::<PathBuf>());
        crate::disk::names_of(&path, &meta.endings).into_iter().find(|p| p.is_file())
    };
    let deleted = meta.deleted.iter().map(|(i, d)| (*i, d.kept));
    let ends = deleted.chain(kept.iter().map(|(i, (_, ends))| (*i, *ends)));
    Ok(ReadOnlyCheck::new(bytes.clone(), seed.name_rules(), |index, _| place(index))?.kept(ends))
}

/// The files left out whose parts are kept apart, for a check that only reads.
pub(super) fn kept_apart(seed: &Seed) -> impl Iterator<Item = (usize, KeptEnds)> + '_ {
    seed.parts.iter().flat_map(|p| p.files.iter()).map(|(index, ends)| (*index, *ends))
}

/// Removes the small files of a torrent but those to `keep`, and its folder when nothing is left in
/// it. Only what is named as such a file is touched.
pub(super) fn sweep(folder: &Path, hash: &str, keep: impl Fn(usize) -> bool) {
    let dir = folder.join(hash);
    // Never through a link: the folder is made by this program, or it is not ours.
    if hash.len() != 40 || !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        return;
    }
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let (of, finished) = match name.strip_suffix(drop_files::UNFINISHED) {
            Some(of) => (of, false),
            None => (name, true),
        };
        let index = of.strip_suffix(crate::disk::PART_EXT).and_then(|n| n.parse::<usize>().ok());
        if index.is_some_and(|index| !finished || !keep(index))
            && let Err(e) = std::fs::remove_file(entry.path())
        {
            tracing::debug!("Could not remove {}: {e}", entry.path().display());
        }
    }
    let _ = std::fs::remove_dir(&dir);
}

impl Engine {
    /// The folder for parts of files left out (issue #55), or None: they are made among the
    /// torrent's files again. It is made when it is not there. Downloads whose parts are elsewhere
    /// are brought in line one after the other; turned off, they stay where they are.
    pub fn set_parts_folder(
        &self,
        folder: Option<PathBuf>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send + 'static + use<> {
        let folder = folder.filter(|p| !p.as_os_str().is_empty());
        let checked = match &folder {
            Some(folder) => std::path::absolute(folder)
                .with_context(|| format!("{} is not a valid folder path", folder.display()))
                .map(Some),
            None => Ok(None),
        };
        let sh = self.shared.clone();
        let update = checked.map(|folder| {
            let made = folder.clone();
            let update = self.update_settings(move |s| {
                s.parts_folder = folder;
                Ok(())
            });
            (made, update)
        });
        async move {
            let (made, update) = update?;
            if let Some(folder) = made {
                tokio::task::spawn_blocking(move || {
                    std::fs::create_dir_all(&folder)
                        .with_context(|| format!("Could not create {}", folder.display()))
                })
                .await??;
            }
            update.await?;
            sh.parts.looked.store(false, Ordering::Release);
            *sh.parts.last.lock() = None;
            Ok(())
        }
    }
}

impl Shared {
    /// A new download with files left out: their parts go into the folder, when one is named and
    /// there. A file that is on the disk already stays what it is; the look that follows sorts it
    /// out once its pieces are known. `add_request` calls it before the download is in the list.
    pub(super) fn give_parts_a_place(&self, seed: &mut Seed, meta: &Metainfo, bytes: &Bytes) {
        let Some(folder) = self.store.lock().settings.parts_folder.clone() else {
            return;
        };
        let Some(chosen) = seed.only_files.clone() else { return };
        if seed.kind != Kind::Intake || !folder.is_dir() {
            return;
        }
        let Ok(layout) = TorrentLayout::of(bytes.clone(), seed.name_rules()) else { return };
        self.parts_come(&seed.info_hash, &folder);
        let mut files = BTreeMap::new();
        for f in meta.files.iter().filter(|f| f.length > 0 && !chosen.contains(&f.index)) {
            let ends = layout.kept_ends(f.index);
            let own = seed.folder.join(f.path.iter().collect::<PathBuf>());
            let is_there = crate::disk::names_of(&own, &meta.endings)
                .iter()
                .any(|p| std::fs::symlink_metadata(p).is_ok());
            if is_there {
                self.parts_due(&seed.info_hash);
            } else if ends.stored() > 0 {
                files.insert(f.index, ends);
            }
        }
        seed.parts = Some(Parts { folder, files });
    }

    /// The download is looked at when its turn comes (`look_after_parts`).
    pub(super) fn parts_due(&self, hash: &str) {
        self.parts.due.lock().insert(hash.to_owned());
    }

    /// The files of `seed` that cannot be written now, the folder of their parts being away.
    /// Remembers what was seen, so that a change of it is seen too.
    pub(super) fn no_place_for(&self, seed: &Seed) -> Vec<usize> {
        let Some(parts) = seed.parts.as_ref().filter(|p| !p.files.is_empty()) else {
            return Vec::new();
        };
        let is_here = parts.folder.is_dir();
        self.parts.here.lock().entry(parts.folder.clone()).or_insert(is_here);
        if is_here { Vec::new() } else { parts.files.keys().copied().collect() }
    }

    pub(super) fn parts_gone(&self) -> Option<PartsGone> {
        self.parts.gone.lock().clone()
    }

    /// From each `tick`: a round of what is to be done, when it is time and none is under way.
    pub(super) fn look_after_parts(self: &Arc<Self>) {
        let is_time = self.parts.last.lock().is_none_or(|at| at.elapsed() >= LOOK_EVERY);
        if !is_time || self.shutdown.is_cancelled() || self.parts.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        *self.parts.last.lock() = Some(Instant::now());
        let sh = self.clone();
        tokio::spawn(async move {
            sh.parts_round().await;
            sh.parts.busy.store(false, Ordering::Release);
        });
    }

    async fn parts_round(self: &Arc<Self>) {
        let (target, used) = {
            let store = self.store.lock();
            let target = store.settings.parts_folder.clone();
            if let Some(target) = &target
                && !self.parts.looked.swap(true, Ordering::AcqRel)
            {
                let is_due = |s: &&Seed| {
                    s.kind == Kind::Intake
                        && s.only_files.is_some()
                        && s.parts.as_ref().is_none_or(|p| p.folder != *target)
                };
                let due = store.seeds.iter().filter(is_due).map(|s| s.info_hash.clone());
                self.parts.due.lock().extend(due);
            }
            let mut used: HashMap<PathBuf, Vec<String>> = HashMap::new();
            for s in &store.seeds {
                if let Some(parts) = s.parts.as_ref().filter(|p| !p.files.is_empty()) {
                    used.entry(parts.folder.clone()).or_default().push(s.info_hash.clone());
                }
            }
            (target, used)
        };
        if let Some(target) = target.clone().filter(|t| !used.contains_key(t)) {
            // Nobody misses anything in it: named in a copy of the settings, or never used.
            let made = tokio::task::spawn_blocking(move || std::fs::create_dir_all(target)).await;
            if let Ok(Err(e)) = made {
                tracing::debug!("The folder for parts of files left out: {e}");
            }
        }
        self.watch_folders(&used).await;
        let again: Vec<String> = self.parts.again.lock().iter().cloned().collect();
        for hash in again {
            if self.shutdown.is_cancelled() {
                return;
            }
            if self.attach_anew(&hash).await {
                self.parts.again.lock().remove(&hash);
            }
        }
        let Some(target) = target else {
            // Turned off: what is there stays there.
            self.parts.due.lock().clear();
            return;
        };
        let due: Vec<String> = self.parts.due.lock().iter().cloned().collect();
        if !due.is_empty() {
            self.name_folder_as(&target).await;
        }
        for hash in due {
            if self.shutdown.is_cancelled() {
                return;
            }
            match self.settle_parts(&hash, &target).await {
                Ok(Settled::Later) => continue,
                Ok(Settled::Done) => {}
                Err(e) => {
                    let name = self.seed(&hash).map(|s| s.shown_name().to_owned());
                    tracing::warn!(
                        "\"{}\": the parts of its files left out stay where they are: {e:#}",
                        name.unwrap_or(hash.clone())
                    );
                }
            }
            self.parts.due.lock().remove(&hash);
        }
    }

    /// The folder of the settings may be the one downloads have their parts in already, named in
    /// another way (`disk::same_folder`): nothing is to be moved then, and from now on the list names
    /// it as the settings do.
    async fn name_folder_as(&self, target: &Path) {
        let others: BTreeSet<PathBuf> = {
            let store = self.store.lock();
            let folders = store.seeds.iter().filter_map(|s| Some(&s.parts.as_ref()?.folder));
            folders.filter(|f| *f != target).cloned().collect()
        };
        if others.is_empty() {
            return;
        }
        let to = target.to_owned();
        let look = move || {
            let is_same = |f: &PathBuf| {
                crate::disk::same_folder(f, &to).unwrap_or_else(|e| {
                    tracing::debug!("{} and {}: {e}", f.display(), to.display());
                    false
                })
            };
            others.into_iter().filter(is_same).collect::<BTreeSet<_>>()
        };
        let same = tokio::task::spawn_blocking(look).await.unwrap_or_default();
        if same.is_empty() {
            return;
        }
        let _guard = self.op_lock.lock().await;
        for seed in &mut self.store.lock().seeds {
            if let Some(parts) = seed.parts.as_mut().filter(|p| same.contains(&p.folder)) {
                parts.folder = target.to_owned();
            }
        }
        // Both names are true: not saved now, it is with the next change.
        self.save_logged().await;
    }

    /// Whether the folders in use are there, what changed for their downloads, and what the window
    /// says of one that is not.
    async fn watch_folders(&self, used: &HashMap<PathBuf, Vec<String>>) {
        let folders: Vec<PathBuf> = used.keys().cloned().collect();
        let look = move || folders.into_iter().map(|f| (f.is_dir(), f)).collect::<Vec<_>>();
        let Ok(now) = tokio::task::spawn_blocking(look).await else { return };
        let mut gone: Option<(PathBuf, usize)> = None;
        {
            let mut here = self.parts.here.lock();
            here.retain(|folder, _| used.contains_key(folder));
            for (is_here, folder) in now {
                if here.insert(folder.clone(), is_here).is_some_and(|was| was != is_here) {
                    self.parts.again.lock().extend(used[&folder].iter().cloned());
                }
                // One message for all of it: of two folders the one more downloads need.
                let count = used[&folder].len();
                if !is_here && gone.as_ref().is_none_or(|(_, most)| count > *most) {
                    gone = Some((folder, count));
                }
            }
        }
        let known = self.parts_gone();
        let Some((folder, count)) = gone else {
            *self.parts.gone.lock() = None;
            return;
        };
        if known.is_some_and(|k| k.folder == folder && k.torrents as usize == count) {
            return;
        }
        let seeds: Vec<Seed> = used[&folder].iter().filter_map(|h| self.seed(h).ok()).collect();
        let pieces = tokio::task::spawn_blocking(move || seeds.iter().map(pieces_apart).sum::<u32>());
        let pieces = pieces.await.unwrap_or(0);
        let torrents = u32::try_from(count).unwrap_or(u32::MAX);
        tracing::warn!(
            "The folder for parts of files left out is not there: {}. {torrents} downloads, {pieces} pieces",
            folder.display()
        );
        *self.parts.gone.lock() = Some(PartsGone { folder, torrents, pieces });
    }

    /// The download leaves its session and comes back, so that its storage finds the parts, or does
    /// without them. False: not now.
    async fn attach_anew(&self, hash: &str) -> bool {
        let _guard = self.op_lock.lock().await;
        let Ok(session) = self.require_session(Kind::Intake) else { return false };
        let Some(handle) = torrent_handle(Some(&session), hash) else {
            // Off the list, or on its way in: it looks for itself.
            return true;
        };
        if self.ensure_not_moving(hash).is_err() || handle.is_checking() {
            return false;
        }
        if let Err(e) = self.take_out(&session, &handle).await {
            tracing::warn!("{e:#}");
            return false;
        }
        self.back_to_session(hash).await;
        true
    }

    /// Whether the download can be brought in line now, and with what of it. Call with `op_lock` held.
    fn may_settle(&self, hash: &str) -> Result<(Seed, Arc<Session>, Arc<ManagedTorrent>), Settled> {
        let Ok(seed) = self.seed(hash) else { return Err(Settled::Done) };
        if seed.kind != Kind::Intake || seed.only_files.is_none() {
            return Err(Settled::Done);
        }
        if self.ensure_not_moving(hash).is_err()
            || self.ensure_drop_over(hash).is_err()
            || self.ensure_no_leftover(hash).is_err()
            || self.held_moves.lock().contains_key(hash)
            || seed.split.is_some()
            || seed.found_part.is_some()
        {
            return Err(Settled::Later);
        }
        let Some(session) = self.session(Kind::Intake) else { return Err(Settled::Later) };
        let Some(handle) = torrent_handle(Some(&session), hash) else { return Err(Settled::Later) };
        let is_known = matches!(
            handle.stats().state,
            TorrentStatsState::Live | TorrentStatsState::Paused
        ) && handle.unread_files().is_empty();
        if is_known { Ok((seed, session, handle)) } else { Err(Settled::Later) }
    }

    /// Brings one download in line with the settings: the parts of its files left out go into
    /// `target`. What there is to do is found out while it runs and every command with it; then it is
    /// compared with what is there once nobody else writes to it.
    async fn settle_parts(self: &Arc<Self>, hash: &str, target: &Path) -> anyhow::Result<Settled> {
        let (seed, have) = {
            let _guard = self.op_lock.lock().await;
            match self.may_settle(hash) {
                Ok((seed, _, handle)) => (seed, handle.have_pieces()?.0),
                Err(settled) => return Ok(settled),
            }
        };
        let (sh, look, to) = (self.clone(), seed.clone(), target.to_owned());
        let looked = tokio::task::spawn_blocking(move || {
            if !to.is_dir() {
                return Ok(None);
            }
            let (bytes, meta) = read_seed_metainfo(&look)?;
            let layout = TorrentLayout::of(bytes.clone(), look.name_rules())?;
            let print = sh.whose_files();
            let items = plan(&look, &meta, &layout, &have, &to, &|| sh.shutdown.is_cancelled())?;
            let items = items.map(|items| sh.apart_from_others(&look, &meta, items));
            #[cfg(test)]
            tests::reached(&look.info_hash, tests::At::Looked);
            anyhow::Ok(Some((bytes, meta, layout, print, items.filter(|items| !items.is_empty()))))
        });
        let looked = looked.await.context("Could not look at the files of the torrent")??;
        let Some((bytes, meta, layout, print, items)) = looked else {
            return Ok(Settled::Later);
        };

        // Closing the program waits for it from here on, as for a move.
        let _in_flight = self.moves_in_flight.read().await;
        let work = {
            let _guard = self.op_lock.lock().await;
            if self.shutdown.is_cancelled() {
                return Ok(Settled::Later);
            }
            let (now, session, handle) = match self.may_settle(hash) {
                Ok(now) => now,
                Err(settled) => return Ok(settled),
            };
            if !is_same_record(&seed, &now) {
                return Ok(Settled::Later);
            }
            let Some(items) = items else {
                self.parts_looked_at(hash, target);
                return Ok(Settled::Done);
            };
            // Another torrent may have come for one of its files.
            if print != self.whose_files() {
                return Ok(Settled::Later);
            }
            self.end_file_check(hash, FilesCheckEnd::Interrupted).await;
            // None: it stopped with an error meanwhile.
            let have = self.take_out(&session, &handle).await?;
            // Every file is closed and has its last time now: whatever came in since the look is seen.
            let compared = tokio::task::spawn_blocking(move || {
                let is_as_read = items.iter().all(|i| i.is_as_read(&now, &meta));
                (is_as_read, now, meta, items)
            });
            let work = match (compared.await, have) {
                (Ok((true, seed, meta, items)), Some(have)) => {
                    Work { seed, bytes, meta, layout, have, items }
                }
                (compared, _) => {
                    self.back_to_session(hash).await;
                    compared.context("Could not look at the files of the torrent")?;
                    return Ok(Settled::Later);
                }
            };
            self.parts_come(hash, target);
            // Nothing else may touch its files, and their names stay taken.
            self.moving.lock().insert(hash.to_owned(), work.seed.folder.clone());
            self.publish();
            work
        };
        let (data, to) = (self.data_dir.clone(), target.to_owned());
        let done = tokio::task::spawn_blocking(move || {
            (write_parts(&work, &to, &data), work.items)
        })
        .await
        .map_err(|e| anyhow!("Internal error: {e}"));
        let _guard = self.op_lock.lock().await;
        self.moving.lock().remove(hash);
        let result = match done {
            Ok((Ok(record), items)) => self.commit_parts(&record, target, &items).await,
            // It is as it was, and is looked at again after the next start: the disk may be full now.
            Ok((Err(e), _)) | Err(e) => Err(e),
        };
        self.back_to_session(hash).await;
        result.map(|()| Settled::Done)
    }

    /// A print of whose files are where, and of what moves.
    fn whose_files(&self) -> (u64, u64, Vec<(String, PathBuf)>) {
        let mut moving: Vec<_> = self.moving.lock().clone().into_iter().collect();
        moving.sort_unstable();
        (self.list_print(Kind::Air), self.list_print(Kind::Intake), moving)
    }

    /// `items` without the files of `seed` that another torrent of the list has too: nothing is taken
    /// from it. And one that is in `.unwanted` while its own place is another torrent's keeps the
    /// name it has there: two downloads with one file would both be kept out at the next start.
    fn apart_from_others(&self, seed: &Seed, meta: &Metainfo, items: Vec<Item>) -> Vec<Item> {
        let is_left_over = |item: &Item| item.from.as_ref().is_some_and(|f| !f.is_part);
        let path = |index: usize| {
            let file = meta.files.iter().find(|f| f.index == index);
            file.map(|f| f.path.clone()).unwrap_or_default()
        };
        let left = items.iter().filter(|i| is_left_over(i)).map(|i| (i.index, path(i.index)));
        let left = self.free_among(seed, meta, left);
        let own = items.iter().filter_map(|i| Some((i.index, i.own.clone()?)));
        let own = self.free_among(seed, meta, own);
        let mut items = items;
        items.retain(|i| !is_left_over(i) || left.contains(&i.index));
        for item in items.iter_mut().filter(|i| !own.contains(&i.index)) {
            item.own = None;
        }
        items
    }

    /// There is nothing to do for the download as it is. The list says so with its next save: there
    /// may be thousands of them, and the worst that can come is another look.
    fn parts_looked_at(&self, hash: &str, target: &Path) {
        let mut store = self.store.lock();
        let Some(seed) = store.find_mut(hash) else { return };
        // Parts that are in another folder stay there.
        if seed.parts.as_ref().is_none_or(|p| p.files.is_empty()) {
            seed.parts = Some(Parts { folder: target.to_owned(), files: BTreeMap::new() });
        }
    }

    /// The list has the parts of `items` in `target` from now on.
    fn note_parts(&self, hash: &str, target: &Path, items: &[Item]) -> anyhow::Result<Seed> {
        let own = self.seed(hash).ok().and_then(|seed| {
            let bytes = std::fs::read(&seed.torrent_file).ok()?;
            Metainfo::parse_with(&bytes, seed.name_rules()).ok()
        });
        self.edit_seed(hash, |s| {
            let mut parts = s.parts.take().filter(|p| p.folder == target).unwrap_or_default();
            parts.folder = target.to_owned();
            for item in items {
                parts.files.insert(item.index, item.ends);
                // Nothing of it is in `.unwanted` any more.
                let Some(path) = &item.own else { continue };
                let own = own.as_ref().and_then(|m| m.files.iter().find(|f| f.index == item.index));
                if own.is_some_and(|f| f.path == *path) {
                    s.renames.remove(&item.index);
                } else {
                    s.renames.insert(item.index, path.clone());
                }
            }
            s.parts = Some(parts);
            Ok(())
        })
    }

    /// The small files are there: the list names them, and what they were made of goes.
    async fn commit_parts(
        &self,
        record: &Record,
        target: &Path,
        items: &[Item],
    ) -> anyhow::Result<()> {
        let seed = match self.note_parts(&record.hash, target, items) {
            Ok(seed) => seed,
            Err(e) => {
                if let Ok(seed) = self.seed(&record.hash) {
                    record.undo(&self.data_dir, &seed);
                }
                return Err(e);
            }
        };
        #[cfg(test)]
        if tests::reached(&record.hash, tests::At::Listed) {
            return Ok(());
        }
        self.refresh_metainfo(&seed);
        let (record, data) = (record.clone(), self.data_dir.clone());
        let gone = tokio::task::spawn_blocking(move || record.finish(&data)).await.unwrap_or(0);
        tracing::info!(
            "\"{}\": the parts of {} files left out are in {}, {gone} files made for them are gone",
            seed.shown_name(),
            items.len(),
            target.display()
        );
        Ok(())
    }

    /// What a crash or a power cut stopped is finished or undone, before any session opens a file.
    pub(super) fn recover_parts(&self) {
        for record in record::all(&self.data_dir) {
            match self.seed(&record.hash) {
                Ok(seed) if record.is_listed(&seed) => drop(record.finish(&self.data_dir)),
                Ok(seed) => record.undo(&self.data_dir, &seed),
                Err(_) => {
                    sweep(&record.target, &record.hash, |_| false);
                    record.forget(&self.data_dir);
                }
            }
        }
    }

    /// The torrent is off the list for good: the parts of its files go.
    pub(super) fn forget_parts(&self, seed: &Seed) {
        if let Some(parts) = seed.parts.clone().filter(|p| !p.files.is_empty()) {
            let (hash, leaving) = (seed.info_hash.clone(), self.parts.leaving.clone());
            leaving.lock().insert(hash.clone(), parts.folder);
            self.on_blocking(move || sweep_leaving(&leaving, &hash));
        }
        self.parts.due.lock().remove(&seed.info_hash);
        self.parts.again.lock().remove(&seed.info_hash);
    }

    /// The torrent has its small files in `folder` from now on: what was to go from there when it left
    /// the list the last time stays, for they are the same files. Before the list says so.
    pub(super) fn parts_come(&self, hash: &str, folder: &Path) {
        let mut leaving = self.parts.leaving.lock();
        let is_it = |from: &PathBuf| crate::disk::same_folder(from, folder).unwrap_or(true);
        if leaving.get(hash).is_some_and(is_it) {
            leaving.remove(hash);
        }
    }
}

/// The small files of a torrent that left the list go, unless it is back (`Shared::parts_come`, which
/// waits for this).
fn sweep_leaving(leaving: &Mutex<HashMap<String, PathBuf>>, hash: &str) {
    let mut leaving = leaving.lock();
    if let Some(folder) = leaving.remove(hash) {
        sweep(&folder, hash, |_| false);
    }
}

/// Nothing was changed in the record that says where its files are and which of them are chosen.
fn is_same_record(a: &Seed, b: &Seed) -> bool {
    a.only_files == b.only_files
        && a.folder == b.folder
        && a.parts == b.parts
        && a.renames == b.renames
        && a.names == b.names
        && a.torrent_file == b.torrent_file
        && a.deleted_files.keys().eq(b.deleted_files.keys())
        && a.endings().all().eq(b.endings().all())
}

/// How many pieces of a download chosen files share with files whose parts are kept apart. The
/// sizes and the list of chosen files say it: nothing on the disk is asked but the .torrent.
fn pieces_apart(seed: &Seed) -> u32 {
    let (Some(parts), Ok((bytes, _))) = (&seed.parts, read_seed_metainfo(seed)) else {
        return 0;
    };
    let Ok(layout) = TorrentLayout::of(bytes, seed.name_rules()) else { return 0 };
    let chosen = |index: usize| seed.only_files.as_ref().is_none_or(|c| c.contains(&index));
    let pieces: BTreeSet<u32> = parts
        .files
        .keys()
        .flat_map(|index| shared_pieces(&layout, *index))
        .filter(|p| layout.files_of_piece(*p).any(chosen))
        .collect();
    u32::try_from(pieces.len()).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;
