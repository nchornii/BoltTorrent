//! BoltTorrent (issue #14): a full check of a torrent's files where the caller says they are, that
//! only reads them.
//!
//! The check a torrent gets in its session may change the folder it checks: after the pieces it
//! gives every chosen file its length (creating, growing or cutting files), and it starts from the
//! saved piece data when there is some, reading only a sample. Here nothing of that happens. Each
//! file is opened for reading and nothing else (`ReadOnlyStorage::at`): no file or folder is made,
//! written, sized, renamed or deleted. No saved piece data is read or saved: every piece is read.
//! What it found goes back to the caller, who decides what to do with it.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use anyhow::Context;
use bytes::Bytes;
use librqbit_core::torrent_metainfo::NameRules;
use parking_lot::Mutex;
use tracing::debug;

use crate::{
    file_ops::FileOps,
    storage::{TorrentStorage, kept::KeptEnds, readonly::ReadOnlyStorage},
    torrent_state::{
        CheckFiles, CheckPhase, CheckStats, ManagedTorrentShared, TorrentMetadata,
        check_progress::{CheckProgress, files_in},
        on_disk,
    },
    type_aliases::BF,
};

/// What a [`ReadOnlyCheck`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedPieces {
    /// The pieces found whole, one bit a piece, the first piece in the highest bit of the first
    /// byte: as a session keeps them (`Session::store_fastresume`).
    pub have: Box<[u8]>,
    /// By file index: the bytes of the file in pieces found whole.
    pub good: Vec<u64>,
    /// By file index: a read of the file failed (it is not there, or cannot be read).
    pub unreadable: Vec<bool>,
}

impl CheckedPieces {
    /// How many pieces were found whole.
    pub fn pieces(&self) -> usize {
        self.have.iter().map(|b| b.count_ones() as usize).sum()
    }
}

/// What the read of one piece told (issue #42, [`ReadOnlyCheck::read_piece`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PieceRead {
    /// It is what the torrent says.
    Whole,
    /// All of it was read, and it is not. Of a piece that lies in several files this does not say
    /// which of them is damaged.
    Bad,
    /// Bytes of it are on no disk: these files are not there, too short, or were deleted.
    NotThere(Vec<usize>),
    /// This file is there and could not be read, for this reason.
    Unreadable(usize, String),
}

/// A full check of one torrent's files that only reads (see the module).
pub struct ReadOnlyCheck {
    metadata: TorrentMetadata,
    storage: ReadOnlyStorage,
    /// Some of the files were deleted (`kept`).
    has_kept: bool,
    progress: CheckProgress,
    stop: AtomicBool,
}

impl ReadOnlyCheck {
    /// The torrent of `torrent_bytes`, its names read by `rules`; `path` says where each of its
    /// files is (its index and its name in the torrent), None for one that is not there. Padding
    /// files are never asked for. Opens the files that are there, for reading.
    pub fn new(
        torrent_bytes: Bytes,
        rules: NameRules,
        mut path: impl FnMut(usize, &Path) -> Option<PathBuf>,
    ) -> anyhow::Result<Self> {
        let parsed = crate::session::torrent_from_bytes(torrent_bytes)?;
        let mut info = parsed.meta.info.data.validate_with(rules)?;
        info.attach_piece_layers(parsed.meta.piece_layers.as_ref())?;
        let metadata =
            TorrentMetadata::new(info, parsed.torrent_bytes, parsed.meta.info.raw_bytes.0)?;
        let paths = metadata
            .file_infos
            .iter()
            .enumerate()
            .map(|(index, fi)| {
                if fi.attrs.padding {
                    None
                } else {
                    path(index, &fi.relative_filename)
                }
            })
            .collect();
        Ok(Self {
            progress: CheckProgress::new(metadata.file_infos.len()),
            storage: ReadOnlyStorage::at(paths),
            metadata,
            has_kept: false,
            stop: AtomicBool::new(false),
        })
    }

    /// Issue #34: these files were deleted from the disk, and `path` said where the ends kept of
    /// each are. Their other pieces are not read: they are missing.
    pub fn kept(mut self, kept: impl IntoIterator<Item = (usize, KeptEnds)>) -> Self {
        for (index, ends) in kept {
            if let Some(length) = self.metadata.file_infos.get(index).map(|f| f.len) {
                self.storage = self.storage.kept(index, ends, length);
                self.has_kept = true;
            }
        }
        self
    }

    /// The pieces known to be missing without a read; None when no file was deleted.
    fn known_missing(&self) -> Option<BF> {
        let (lengths, files) = (self.metadata.lengths(), &self.metadata.file_infos);
        self.has_kept.then(|| {
            let (there, _) = on_disk::lengths_now(&self.storage, files);
            let mut missing = on_disk::missing_pieces(lengths, files, &there);
            on_disk::mark_gone(&mut missing, lengths, files, &self.storage);
            missing
        })
    }

    /// Reads every piece and checks it against its hash. Blocks until done; `stop` ends it early
    /// with an error.
    pub fn run(&self) -> anyhow::Result<CheckedPieces> {
        self.progress.restart();
        self.progress.set_phase(CheckPhase::Full);
        let result = FileOps::new(
            &self.metadata.info,
            &self.storage,
            &self.metadata.file_infos,
        )
        .initial_check(&self.progress, &self.stop, self.known_missing().as_ref());
        self.progress.set_phase(CheckPhase::Waiting);
        if self.stop.load(Ordering::Relaxed) {
            anyhow::bail!("The check was stopped");
        }
        let have = result.context("Could not check the files")?;
        let files = self.progress.files(&self.metadata.file_infos);
        Ok(CheckedPieces {
            have: have.into_boxed_slice(),
            good: files.good,
            unreadable: files.unreadable,
        })
    }

    /// Ends a `run` under way (it fails then); one that has not begun ends at once.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Where the check is and the file it reads, as a session's check says it.
    pub fn stats(&self) -> CheckStats {
        self.progress.stats(&self.metadata.file_infos)
    }

    /// What the check found of each file so far.
    pub fn files(&self) -> CheckFiles {
        self.progress.files(&self.metadata.file_infos)
    }

    /// The bytes read so far, of `total_length`.
    pub fn checked_bytes(&self) -> u64 {
        self.progress.bytes()
    }

    pub fn total_length(&self) -> u64 {
        self.metadata.lengths().total_length()
    }

    /// The torrent's files, padding files included, by index.
    pub fn file_infos(&self) -> &crate::FileInfos {
        &self.metadata.file_infos
    }

    /// BoltTorrent (issue #34): reads only these pieces and checks each against its hash (v1,
    /// v2 or both, as a session checks a piece it downloaded). By piece, in the order given:
    /// whole or not. A piece that cannot be read (a file missing or short) is not whole; a
    /// number past the last piece is refused.
    pub fn check_pieces(&self, pieces: &[u32]) -> anyhow::Result<Vec<bool>> {
        let ops = FileOps::new(
            &self.metadata.info,
            &self.storage,
            &self.metadata.file_infos,
        );
        let lengths = self.metadata.lengths();
        pieces
            .iter()
            .map(|&piece| {
                if self.stop.load(Ordering::Relaxed) {
                    anyhow::bail!("The check was stopped");
                }
                let index = lengths
                    .validate_piece_index(piece)
                    .with_context(|| format!("no piece {piece} in the torrent"))?;
                Ok(ops.check_piece(index).unwrap_or(false))
            })
            .collect()
    }

    /// BoltTorrent (issue #42): reads one piece and says what of it is there, and which file it is
    /// for when it is not. An error: the torrent has no such piece, or no hash of it.
    pub fn read_piece(&self, piece: u32) -> anyhow::Result<PieceRead> {
        let (lengths, files) = (self.metadata.lengths(), &self.metadata.file_infos);
        let index = lengths
            .validate_piece_index(piece)
            .with_context(|| format!("no piece {piece} in the torrent"))?;
        let start = lengths.piece_offset(index);
        let end = start + u64::from(lengths.piece_length(index));
        let mut not_there = Vec::new();
        for (id, f) in files_in(files, start, end).filter(|(_, f)| !f.attrs.padding) {
            if let Some(why) = self.storage.refused(id) {
                return Ok(PieceRead::Unreadable(id, why.to_owned()));
            }
            // The part of the file that is in this piece.
            let from = start.max(f.offset_in_torrent) - f.offset_in_torrent;
            let to = end.min(f.offset_in_torrent + f.len) - f.offset_in_torrent;
            let there = self.storage.length_on_disk(id)?.unwrap_or(0);
            let gone = self.storage.gone_from_disk(id);
            if there < to || gone.is_some_and(|g| g.start < to && from < g.end) {
                not_there.push(id);
            }
        }
        if !not_there.is_empty() {
            return Ok(PieceRead::NotThere(not_there));
        }
        let reader = Blames { files: &self.storage, failed: Mutex::new(None) };
        let read = FileOps::new(&self.metadata.info, &reader, files).check_piece(index);
        let failed = *reader.failed.lock();
        match (read, failed) {
            (Ok(true), _) => Ok(PieceRead::Whole),
            (Ok(false), _) => Ok(PieceRead::Bad),
            // Cut short between the look and the read.
            (Err(e), Some(id)) if ended_early(&e) => {
                debug!("piece {piece}: {e:#}");
                Ok(PieceRead::NotThere(vec![id]))
            }
            (Err(e), Some(id)) => Ok(PieceRead::Unreadable(id, format!("{}", e.root_cause()))),
            (Err(e), None) => Err(e),
        }
    }

    /// Issue #42: the length of file `index` on the disk now, None when it is not there. Of a
    /// deleted one (issue #34) the length it has in the torrent, while its ends are there.
    pub fn length_on_disk(&self, index: usize) -> Option<u64> {
        self.storage.length_on_disk(index).ok()?
    }
}

fn ended_early(e: &anyhow::Error) -> bool {
    e.chain().any(|c| {
        c.downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::UnexpectedEof)
    })
}

/// The storage as `read_piece` reads it: it remembers the file whose read failed.
struct Blames<'a> {
    files: &'a ReadOnlyStorage,
    failed: Mutex<Option<usize>>,
}

impl TorrentStorage for Blames<'_> {
    fn pread_exact(&self, id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        self.files.pread_exact(id, offset, buf).inspect_err(|_| {
            *self.failed.lock() = Some(id);
        })
    }

    fn init(&mut self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<()> {
        anyhow::bail!("not a storage of its own")
    }
    fn pwrite_all(&self, _: usize, _: u64, _: &[u8]) -> anyhow::Result<()> {
        anyhow::bail!("a check never writes")
    }
    fn remove_file(&self, _: usize, _: &Path) -> anyhow::Result<()> {
        anyhow::bail!("a check never removes")
    }
    fn remove_directory_if_empty(&self, _: &Path) -> anyhow::Result<()> {
        anyhow::bail!("a check never removes")
    }
    fn ensure_file_length(&self, _: usize, _: u64) -> anyhow::Result<()> {
        anyhow::bail!("a check never resizes")
    }
    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        anyhow::bail!("not a storage of its own")
    }
}

/// BoltTorrent (issue #34): where a torrent's files lie in its bytes, as a session lays them
/// out: padding files included, a v2 file starting at a piece boundary.
#[derive(Debug, Clone)]
pub struct TorrentLayout {
    /// By file index, padding files included.
    pub files: crate::FileInfos,
    pub piece_length: u32,
    pub total_length: u64,
    pub pieces: u32,
}

impl TorrentLayout {
    /// The torrent of `torrent_bytes`, its names read by `rules`. Nothing on the disk is asked.
    pub fn of(torrent_bytes: Bytes, rules: NameRules) -> anyhow::Result<Self> {
        let parsed = crate::session::torrent_from_bytes(torrent_bytes)?;
        let info = parsed.meta.info.data.validate_with(rules)?;
        let metadata =
            TorrentMetadata::new(info, parsed.torrent_bytes, parsed.meta.info.raw_bytes.0)?;
        let lengths = metadata.lengths();
        Ok(Self {
            piece_length: lengths.default_piece_length(),
            total_length: lengths.total_length(),
            pieces: lengths.total_pieces(),
            files: metadata.file_infos,
        })
    }

    /// The files, padding and empty ones left out, with a byte in piece `piece`.
    pub fn files_of_piece(&self, piece: u32) -> impl Iterator<Item = usize> + '_ {
        let start = u64::from(piece) * u64::from(self.piece_length);
        let end = start + u64::from(self.piece_length);
        let first = self.files.partition_point(|f| f.offset_in_torrent + f.len <= start);
        self.files
            .iter()
            .enumerate()
            .skip(first)
            .take_while(move |(_, f)| f.offset_in_torrent < end)
            .filter(|(_, f)| !f.attrs.padding && f.len > 0)
            .map(|(index, _)| index)
    }

    /// The pieces with a byte of file `index`.
    pub fn pieces_of_file(&self, index: usize) -> std::ops::Range<u32> {
        let Some(f) = self.files.get(index).filter(|f| f.len > 0) else {
            return 0..0;
        };
        let piece = |at: u64| u32::try_from(at / u64::from(self.piece_length)).unwrap_or(u32::MAX);
        piece(f.offset_in_torrent)..piece(f.offset_in_torrent + f.len - 1) + 1
    }

    /// What must stay of file `index` once it is deleted from the disk: its bytes in its first
    /// and in its last piece, each only when another file has bytes in that piece too.
    pub fn kept_ends(&self, index: usize) -> KeptEnds {
        let pieces = self.pieces_of_file(index);
        let Some(f) = self.files.get(index).filter(|f| !pieces.is_empty() && !f.attrs.padding)
        else {
            return KeptEnds::default();
        };
        let shared = |piece: u32| self.files_of_piece(piece).any(|other| other != index);
        let (start, end) = (f.offset_in_torrent, f.offset_in_torrent + f.len);
        let (first, last) = (pieces.start, pieces.end - 1);
        let piece_length = u64::from(self.piece_length);
        KeptEnds {
            head: if shared(first) {
                ((u64::from(first) + 1) * piece_length).min(end) - start
            } else {
                0
            },
            tail: if last > first && shared(last) {
                end - u64::from(last) * piece_length
            } else {
                0
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, time::SystemTime};

    use super::*;
    use crate::{CreateTorrentOptions, tests::test_util::create_new_file_with_random_content};

    const PIECE: usize = 16384;

    /// Every file and folder under `dir`, with its length and time of change.
    fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (u64, SystemTime, bool)> {
        let mut out = BTreeMap::new();
        for entry in walkdir(dir) {
            let meta = std::fs::symlink_metadata(&entry).unwrap();
            out.insert(
                entry.strip_prefix(dir).unwrap().to_owned(),
                (meta.len(), meta.modified().unwrap(), meta.is_dir()),
            );
        }
        out
    }

    fn walkdir(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.extend(walkdir(&path));
            }
            out.push(path);
        }
        out
    }

    /// A torrent of three files in a folder "Show" of `dir`, in this order: a.bin of two pieces, b/b.bin
    /// of three, c.bin of two (the last one short).
    async fn show(dir: &Path) -> Bytes {
        let show = dir.join("Show");
        std::fs::create_dir_all(show.join("b")).unwrap();
        create_new_file_with_random_content(&show.join("a.bin"), PIECE * 2);
        create_new_file_with_random_content(&show.join("b").join("b.bin"), PIECE * 3);
        create_new_file_with_random_content(&show.join("c.bin"), PIECE + 100);
        crate::create_torrent(
            &show,
            CreateTorrentOptions {
                piece_length: Some(u32::try_from(PIECE).unwrap()),
                ..Default::default()
            },
            &crate::spawn_utils::BlockingSpawner::new(1),
        )
        .await
        .unwrap()
        .as_bytes()
        .unwrap()
    }

    fn at(folder: &Path) -> impl FnMut(usize, &Path) -> Option<PathBuf> + '_ {
        move |_, rel| {
            let path = folder.join(rel);
            path.exists().then_some(path)
        }
    }

    /// Nothing in the folder changes, whatever the check finds: not a length, not a time of
    /// change, no file or folder appears. The files missing stay missing.
    #[tokio::test]
    async fn the_folder_checked_stays_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let torrent = show(dir.path()).await;
        // Elsewhere, under another name: two of the three files, the second one cut short.
        let other = dir.path().join("Other name");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::copy(dir.path().join("Show/a.bin"), other.join("a.bin")).unwrap();
        let b = std::fs::read(dir.path().join("Show/b/b.bin")).unwrap();
        std::fs::create_dir_all(other.join("b")).unwrap();
        std::fs::write(other.join("b/b.bin"), &b[..PIECE + 10]).unwrap();
        let before = snapshot(&other);

        let check = ReadOnlyCheck::new(torrent, NameRules::Utf8, at(&other)).unwrap();
        let found = check.run().unwrap();

        assert_eq!(snapshot(&other), before);
        assert!(!other.join("c.bin").exists());
        // a.bin whole, b.bin its first piece, c.bin nothing.
        assert_eq!(found.good[0], (PIECE * 2) as u64);
        assert_eq!(found.good[1], PIECE as u64);
        assert_eq!(found.good[2], 0);
        assert_eq!(found.unreadable, [false, true, true]);
        assert_eq!(found.pieces(), 3);
        assert_eq!(check.checked_bytes(), check.total_length());
    }

    /// A piece that reads but is not what the torrent says is found, and nothing is taken from
    /// saved piece data: every piece is read.
    #[tokio::test]
    async fn a_broken_piece_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let torrent = show(dir.path()).await;
        let folder = dir.path().join("Show");
        let b = folder.join("b/b.bin");
        let mut bytes = std::fs::read(&b).unwrap();
        bytes[PIECE * 2 + 5] ^= 0xff;
        std::fs::write(&b, &bytes).unwrap();
        let before = snapshot(&folder);

        let found = ReadOnlyCheck::new(torrent, NameRules::Utf8, at(&folder))
            .unwrap()
            .run()
            .unwrap();
        assert_eq!(snapshot(&folder), before);
        assert_eq!(found.good[0], (PIECE * 2) as u64);
        assert_eq!(found.good[1], (PIECE * 2) as u64, "its last piece is broken");
        assert_eq!(found.unreadable, [false, false, false]);
        // 2 + 3 + 2 pieces, one of them broken.
        assert_eq!(found.pieces(), 6);
    }

    /// Issue #42: one piece read says whole, damaged, or whose bytes are not there. A piece two
    /// files share is not blamed on either when it does not match.
    #[tokio::test]
    async fn a_piece_says_which_file_it_is_missing_for() {
        let dir = tempfile::tempdir().unwrap();
        let show = dir.path().join("Show");
        std::fs::create_dir_all(&show).unwrap();
        create_new_file_with_random_content(&show.join("a.bin"), PIECE + 100);
        create_new_file_with_random_content(&show.join("b.bin"), PIECE * 2);
        let torrent = crate::create_torrent(
            &show,
            CreateTorrentOptions {
                piece_length: Some(u32::try_from(PIECE).unwrap()),
                ..Default::default()
            },
            &crate::spawn_utils::BlockingSpawner::new(1),
        )
        .await
        .unwrap()
        .as_bytes()
        .unwrap();
        // Pieces: 0 (a), 1 (a and b), 2 (b), 3 (b, short).
        let read = |piece| {
            ReadOnlyCheck::new(torrent.clone(), NameRules::Utf8, at(&show))
                .unwrap()
                .read_piece(piece)
                .unwrap()
        };
        assert!((0..4).all(|p| read(p) == PieceRead::Whole));
        // Longer than the torrent says: what it should have is read, and is whole.
        let a = show.join("a.bin");
        let whole = std::fs::read(&a).unwrap();
        std::fs::write(&a, [&whole[..], &[7; 5000]].concat()).unwrap();
        assert!((0..2).all(|p| read(p) == PieceRead::Whole));
        std::fs::write(&a, &whole[..PIECE + 10]).unwrap();
        assert_eq!(read(0), PieceRead::Whole);
        assert_eq!(read(1), PieceRead::NotThere(vec![0]));
        std::fs::write(&a, &whole).unwrap();
        let b = show.join("b.bin");
        let mut bytes = std::fs::read(&b).unwrap();
        bytes[0] ^= 1;
        bytes[PIECE] ^= 1;
        std::fs::write(&b, bytes).unwrap();
        assert_eq!([read(1), read(2)], [PieceRead::Bad, PieceRead::Bad]);
        std::fs::remove_file(&b).unwrap();
        assert_eq!(read(1), PieceRead::NotThere(vec![1]));
        let check = ReadOnlyCheck::new(torrent.clone(), NameRules::Utf8, at(&show)).unwrap();
        assert_eq!((check.length_on_disk(0), check.length_on_disk(1)), (Some(PIECE as u64 + 100), None));
        assert!(check.read_piece(4).is_err());
    }

    #[tokio::test]
    async fn a_check_stopped_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let torrent = show(dir.path()).await;
        let folder = dir.path().join("Show");
        let check = ReadOnlyCheck::new(torrent, NameRules::Utf8, at(&folder)).unwrap();
        check.stop();
        assert!(check.run().is_err());
    }

    /// Issue #34: files of lengths in units of a tenth of a piece.
    fn layout(lens: &[u64], padding: &[usize]) -> TorrentLayout {
        let total = lens.iter().sum::<u64>() * 100;
        let mut offset = 0;
        let files = lens
            .iter()
            .enumerate()
            .map(|(i, &len)| {
                let mut f = crate::file_info::FileInfo {
                    relative_filename: PathBuf::from(format!("{i}")),
                    offset_in_torrent: offset,
                    piece_range: 0..0,
                    attrs: Default::default(),
                    len: len * 100,
                };
                f.attrs.padding = padding.contains(&i);
                offset += f.len;
                f
            })
            .collect();
        TorrentLayout {
            files,
            piece_length: 1000,
            total_length: total,
            pieces: u32::try_from(total.div_ceil(1000)).unwrap(),
        }
    }

    #[test]
    fn only_the_ends_other_files_need_are_kept() {
        let ends = |head: u64, tail: u64| KeptEnds { head: head * 100, tail: tail * 100 };
        // a 0..25, b 25..47, c 47..60: a and b meet in piece 2, b and c in piece 4.
        let l = layout(&[25, 22, 13], &[]);
        assert_eq!(l.kept_ends(0), ends(0, 5));
        assert_eq!(l.kept_ends(1), ends(5, 7));
        assert_eq!(l.kept_ends(2), ends(3, 0));
        assert_eq!(l.files_of_piece(2).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(l.files_of_piece(3).collect::<Vec<_>>(), [1]);
        assert_eq!(l.pieces_of_file(1), 2..5);
        // Files that end where a piece ends need nothing of each other.
        let l = layout(&[20, 10, 5], &[]);
        for index in 0..3 {
            assert_eq!(l.kept_ends(index), KeptEnds::default(), "file {index}");
        }
        // Three small files in one piece, and one that lies in two pieces, both shared.
        let l = layout(&[3, 4, 9, 4], &[]);
        assert_eq!(l.kept_ends(0), ends(3, 0));
        assert_eq!(l.kept_ends(1), ends(4, 0));
        assert_eq!(l.kept_ends(2), ends(3, 6));
        assert_eq!(l.kept_ends(3), ends(4, 0));
        // Pad files and empty files have no bytes anyone seeds.
        let l = layout(&[15, 5, 0, 12], &[1]);
        for index in 0..4 {
            assert_eq!(l.kept_ends(index), KeptEnds::default(), "file {index}");
        }
        // The empty one between two that share a piece hides neither.
        let l = layout(&[15, 0, 12], &[]);
        assert_eq!(l.kept_ends(0), ends(0, 5));
        assert_eq!(l.kept_ends(1), KeptEnds::default());
        assert_eq!(l.kept_ends(2), ends(5, 0));
        assert_eq!(l.kept_ends(9), KeptEnds::default(), "no such file");
    }

    /// b/b.bin deleted, its ends in a small file of their own: the pieces it shares are whole,
    /// the ones of its own are missing, and none of its missing bytes is ever read as another.
    #[tokio::test]
    async fn a_deleted_file_keeps_the_pieces_of_its_neighbours() {
        let dir = tempfile::tempdir().unwrap();
        let show = dir.path().join("Show");
        std::fs::create_dir_all(&show).unwrap();
        create_new_file_with_random_content(&show.join("a.bin"), PIECE + 100);
        create_new_file_with_random_content(&show.join("b.bin"), PIECE * 3);
        create_new_file_with_random_content(&show.join("c.bin"), PIECE + 100);
        let torrent = crate::create_torrent(
            &show,
            CreateTorrentOptions {
                piece_length: Some(u32::try_from(PIECE).unwrap()),
                ..Default::default()
            },
            &crate::spawn_utils::BlockingSpawner::new(1),
        )
        .await
        .unwrap()
        .as_bytes()
        .unwrap();
        let ends = TorrentLayout::of(torrent.clone(), NameRules::Utf8).unwrap().kept_ends(1);
        assert_eq!(ends, KeptEnds { head: PIECE as u64 - 100, tail: 100 });
        let whole = std::fs::read(show.join("b.bin")).unwrap();
        let small: Vec<u8> = [&whole[..PIECE - 100], &whole[PIECE * 3 - 100..]].concat();
        std::fs::write(show.join("b.kept"), &small).unwrap();
        std::fs::remove_file(show.join("b.bin")).unwrap();
        let check = || {
            ReadOnlyCheck::new(torrent.clone(), NameRules::Utf8, |index, rel| {
                Some(show.join(if index == 1 { Path::new("b.kept") } else { rel }))
            })
            .unwrap()
            .kept([(1, ends)])
        };
        let found = check().run().unwrap();
        // Pieces: 0 (a), 1 (a and b), 2 and 3 (b), 4 (b and c), 5 (c).
        assert_eq!(found.have[0], 0b1100_1100);
        assert_eq!(found.unreadable, [false, false, false]);
        assert_eq!(
            check().check_pieces(&[0, 1, 2, 3, 4, 5]).unwrap(),
            [true, true, false, false, true, true]
        );
        // The small file cut short: its tail is missing, the head it still has is not.
        std::fs::write(show.join("b.kept"), &small[..small.len() - 1]).unwrap();
        assert_eq!(check().run().unwrap().have[0], 0b1100_0100);
        std::fs::remove_file(show.join("b.kept")).unwrap();
        assert_eq!(check().run().unwrap().have[0], 0b1000_0100);
    }
}
