//! The reading of a check of chosen files: the files are opened where the torrent has them, for
//! reading and nothing else, and each piece is asked for before it is read and settled after it.

use librqbit::{AskedPiece, FoundPiece, PieceRead, ReadOnlyCheck};

use super::*;
use crate::disk;

/// The files of a check, open.
pub(super) struct Reader {
    check: ReadOnlyCheck,
    /// There under two names, or in the way of itself: its data cannot be told.
    refused: HashMap<usize, String>,
    /// The very files opened, where they are.
    stamps: HashMap<usize, (PathBuf, Stamp)>,
    /// Of each file opened, its length on the disk.
    pub(super) lengths: HashMap<usize, Option<u64>>,
}

/// How a step of the reading ended.
pub(super) enum Step {
    More,
    Done,
    /// The torrent went into its own check, or out of its session.
    NotNow,
}

/// Where a file is.
enum Place {
    At(PathBuf),
    Nowhere,
    /// Which of the two is its data is not known.
    Twice(String),
}

/// Looks for `rel` in `folder` under its own name and, for a download, with the endings of
/// unfinished files. An error when that cannot be told (its drive is away): it must not pass for a
/// file that is not there.
fn locate(folder: &Path, rel: &Path, endings: Option<&disk::Endings>) -> anyhow::Result<Place> {
    let full = folder.join(rel);
    let names = match endings {
        Some(endings) => disk::names_of(&full, endings),
        None => vec![full.clone()],
    };
    let mut found: Vec<PathBuf> = Vec::new();
    for name in names {
        if name.try_exists().with_context(|| format!("Could not check {}", name.display()))? {
            found.push(name);
        }
    }
    match &found[..] {
        [] => {
            ensure!(
                disk::volume_is_there(&disk::volume_root(folder)),
                "Could not open {}. Is its drive connected?",
                folder.display()
            );
            disk::ensure_reachable(&full)?;
            Ok(Place::Nowhere)
        }
        [one] => Ok(Place::At(one.clone())),
        [one, two, ..] => Ok(Place::Twice(format!(
            "Both {} and {} exist. Move one of them away first",
            one.display(),
            two.display()
        ))),
    }
}

impl Reader {
    /// Opens `files` (by index) of the torrent. Changes nothing; blocks.
    pub(super) fn open(seed: &Seed, files: BTreeSet<usize>) -> anyhow::Result<Self> {
        let (bytes, meta) = read_seed_metainfo(seed)?;
        let mut at = HashMap::new();
        let (mut refused, mut stamps) = (HashMap::new(), HashMap::new());
        for file in meta.files.iter().filter(|f| files.contains(&f.index)) {
            if let Some((part, _)) = seed.part_of(file.index) {
                // Left out, its parts in a folder of their own (issue #55).
                if part.is_file() {
                    at.insert(file.index, part);
                }
                continue;
            }
            let rel: PathBuf = file.path.iter().collect();
            let endings = (seed.kind == Kind::Intake && !meta.deleted.contains_key(&file.index))
                .then_some(&meta.endings);
            match locate(seed.file_folder(file.index), &rel, endings)? {
                Place::At(path) => {
                    if let Ok(Some(stamp)) = Stamp::at(&path) {
                        stamps.insert(file.index, (path.clone(), stamp));
                    }
                    at.insert(file.index, path);
                }
                Place::Nowhere => {}
                Place::Twice(why) => {
                    refused.insert(file.index, why);
                }
            }
        }
        let deleted = meta.deleted.iter().map(|(index, gone)| (*index, gone.kept));
        let kept = deleted.chain(parts::kept_apart(seed));
        let check = ReadOnlyCheck::new(bytes, seed.name_rules(), |index, _| at.get(&index).cloned())?
            .kept(kept);
        let lengths = files
            .into_iter()
            .map(|i| {
                // What is kept of a deleted file is no file of the person's.
                let is_small = meta.deleted.contains_key(&i) || seed.part_of(i).is_some();
                let there = (!is_small).then(|| check.length_on_disk(i));
                (i, there.flatten())
            })
            .collect();
        Ok(Self { check, refused, stamps, lengths })
    }

    fn read(&self, piece: u32, files: &[usize]) -> anyhow::Result<PieceRead> {
        if let Some((file, why)) = files.iter().find_map(|i| Some((*i, self.refused.get(i)?))) {
            return Ok(PieceRead::Unreadable(file, why.clone()));
        }
        self.check.read_piece(piece)
    }

    /// The file as it was opened, if it is still that one, unchanged.
    fn unchanged(&self, file: usize) -> Option<Stamp> {
        let (path, then) = self.stamps.get(&file)?;
        let now = Stamp::at(path).ok()??;
        now.unchanged(then).then_some(now)
    }
}

impl Shared {
    /// Reads for a moment. Blocks.
    pub(super) fn read_some(
        &self,
        job: &Job,
        reader: &Reader,
        handle: &Arc<ManagedTorrent>,
    ) -> anyhow::Result<Step> {
        let until = Instant::now() + Duration::from_millis(100);
        while !job.stop.is_cancelled() && Instant::now() < until {
            let (piece, files) = {
                let mut work = job.work.lock();
                let Some(piece) = work.next() else { break };
                (piece, work.files_of_piece(piece))
            };
            let over = match handle.ask_piece(piece)? {
                Some(AskedPiece::OnItsWay) => {
                    job.work.lock().put_off(piece);
                    continue;
                }
                Some(AskedPiece::Read(asked)) => {
                    let read = reader.read(piece, &files)?;
                    let whole = match read {
                        PieceRead::Whole => Some(true),
                        PieceRead::Bad | PieceRead::NotThere(_) => Some(false),
                        // Nothing was learned of it.
                        PieceRead::Unreadable(..) => None,
                    };
                    let mut work = job.work.lock();
                    match handle.settle_piece(asked, whole) {
                        FoundPiece::AskAgain => {
                            work.try_again(piece);
                            continue;
                        }
                        found => work.settle(
                            piece,
                            read,
                            found == FoundPiece::Lost,
                            found == FoundPiece::Gained,
                        ),
                    }
                }
                // Before its own check, which says what it has, or stopped with an error, which only
                // a full check ends: that one is read and told of, and nothing else.
                None => {
                    if handle.is_checking() {
                        return Ok(Step::NotNow);
                    }
                    let waits =
                        handle.with_state(|s| matches!(s, ManagedTorrentState::Initializing(_)));
                    let read = reader.read(piece, &files)?;
                    let mut work = job.work.lock();
                    if waits && !matches!(read, PieceRead::Unreadable(..)) {
                        work.note_unsaved(piece, read == PieceRead::Whole);
                    }
                    work.settle(piece, read, false, false)
                }
            };
            self.tell_files(job, reader, handle, over);
        }
        if !job.stop.is_cancelled() && job.work.lock().next().is_none() {
            let have = handle.have_pieces().map(|(bits, _)| bits).unwrap_or_default();
            let here = |p: u32| {
                let p = p as usize;
                have.get(p / 8).is_some_and(|b| b & (0x80 >> (p % 8)) != 0)
            };
            let over = job.work.lock().settle_later(here);
            self.tell_files(job, reader, handle, over);
            return Ok(Step::Done);
        }
        Ok(Step::More)
    }

    /// These files are read: what was found of each stands in the list from now on.
    fn tell_files(&self, job: &Job, reader: &Reader, handle: &ManagedTorrent, over: Vec<usize>) {
        if over.is_empty() {
            return;
        }
        let has = handle.stats().file_progress;
        for index in over {
            let mut work = job.work.lock();
            let found = work.found(index);
            work.tell(index, found.clone());
            drop(work);
            let kept = Kept {
                found,
                known: has.get(index).copied(),
                stamp: reader.unchanged(index),
            };
            let mut all = self.file_checks.found.lock();
            all.entry(job.hash.clone()).or_default().insert(index, kept);
        }
    }
}
