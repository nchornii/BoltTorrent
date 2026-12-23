//! What a check of chosen files has to read, has read, and what that says of each file.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use librqbit::{PieceRead, TorrentLayout};

use crate::{
    file_found::{FileFound, FilesCheckEnd, FilesChecked},
    preflight::Metainfo,
    status::CheckingFile,
};

/// How many files a result names.
const NAMED: usize = 3;

/// What became of one piece.
struct Told {
    read: What,
    /// It counted as here before.
    lost: bool,
}

enum What {
    Whole,
    Bad,
    NotThere(Vec<usize>),
    Unreadable(usize, String),
    /// It comes from a peer meanwhile.
    Coming,
}

pub(super) struct Work {
    layout: TorrentLayout,
    /// By file: its path in the torrent.
    names: HashMap<usize, Vec<String>>,
    /// Asked for, by index.
    pub(super) files: BTreeSet<usize>,
    /// Of each of them, the pieces not read yet.
    left: BTreeMap<usize, u32>,
    todo: BTreeSet<u32>,
    /// On their way from a peer: asked about at the end.
    later: Vec<u32>,
    /// Pieces whose bytes changed under the read, and how often.
    again: HashMap<u32, u8>,
    read: BTreeMap<u32, Told>,
    now: Option<u32>,
    /// Files were asked for since they were opened.
    new_files: bool,
    /// Bytes to read in all, and read.
    pub(super) total: u64,
    done: u64,
    unsaved: Vec<(u32, bool)>,
    lost: bool,
    gained: bool,
    /// By file: its length on the disk, as it was opened.
    on_disk: HashMap<usize, Option<u64>>,
    told: BTreeMap<usize, FileFound>,
    over: bool,
}

impl Work {
    pub(super) fn new(layout: TorrentLayout, meta: &Metainfo) -> Self {
        Self {
            layout,
            names: meta.files.iter().map(|f| (f.index, meta.own_path(f).to_vec())).collect(),
            files: BTreeSet::new(),
            left: BTreeMap::new(),
            todo: BTreeSet::new(),
            later: Vec::new(),
            again: HashMap::new(),
            read: BTreeMap::new(),
            now: None,
            new_files: false,
            total: 0,
            done: 0,
            unsaved: Vec::new(),
            lost: false,
            gained: false,
            on_disk: HashMap::new(),
            told: BTreeMap::new(),
            over: false,
        }
    }

    fn piece_len(&self, piece: u32) -> u64 {
        let start = u64::from(piece) * u64::from(self.layout.piece_length);
        u64::from(self.layout.piece_length).min(self.layout.total_length.saturating_sub(start))
    }

    /// Bytes of file `index` in `piece`.
    fn part(&self, index: usize, piece: u32) -> u64 {
        let Some(f) = self.layout.files.get(index) else { return 0 };
        let start = u64::from(piece) * u64::from(self.layout.piece_length);
        let end = start + self.piece_len(piece);
        end.min(f.offset_in_torrent + f.len).saturating_sub(start.max(f.offset_in_torrent))
    }

    /// `add`, unless the job is over: then another one reads them.
    pub(super) fn join(&mut self, files: &BTreeSet<usize>) -> bool {
        if !self.over {
            self.add(files);
        }
        !self.over
    }

    /// Whether every file asked for is read; if so nothing joins any more.
    pub(super) fn is_over(&mut self) -> bool {
        self.over |= self.files.len() == self.told.len();
        self.over
    }

    /// Files are asked for. A piece the job has read already is not read again.
    pub(super) fn add(&mut self, files: &BTreeSet<usize>) {
        for &index in files {
            if !self.files.insert(index) {
                continue;
            }
            self.new_files = true;
            let mut left = 0;
            for piece in self.layout.pieces_of_file(index) {
                if self.read.contains_key(&piece) {
                    continue;
                }
                left += 1;
                if !self.later.contains(&piece) && self.todo.insert(piece) {
                    self.total += self.piece_len(piece);
                }
            }
            self.left.insert(index, left);
        }
    }

    pub(super) fn take_new_files(&mut self) -> bool {
        std::mem::take(&mut self.new_files)
    }

    /// The files with a byte in a piece that is to be read, and the ones asked for.
    pub(super) fn files_to_open(&self) -> BTreeSet<usize> {
        let mut open = self.files.clone();
        open.extend(self.todo.iter().flat_map(|&p| self.layout.files_of_piece(p)));
        open
    }

    pub(super) fn opened(&mut self, reader: &super::Reader) {
        self.on_disk.extend(reader.lengths.iter().map(|(i, len)| (*i, *len)));
    }

    pub(super) fn todo(&self) -> Vec<u32> {
        self.todo.iter().copied().collect()
    }

    /// The next piece to read, in the torrent's order.
    pub(super) fn next(&mut self) -> Option<u32> {
        self.now = self.todo.first().copied();
        self.now
    }

    pub(super) fn files_of_piece(&self, piece: u32) -> Vec<usize> {
        self.layout.files_of_piece(piece).collect()
    }

    /// It is on its way from a peer: the check asks about it at its end.
    pub(super) fn put_off(&mut self, piece: u32) {
        if self.todo.remove(&piece) {
            self.later.push(piece);
            self.done += self.piece_len(piece);
        }
    }

    /// Its bytes changed while they were read. True: it is read once more; false: that went on
    /// for too long, and it is left to whoever writes it.
    pub(super) fn try_again(&mut self, piece: u32) {
        let tries = self.again.entry(piece).or_default();
        *tries += 1;
        if *tries > 5 {
            self.put_off(piece);
        }
    }

    /// The piece was read. The files that are read to their end with it.
    pub(super) fn settle(&mut self, piece: u32, read: PieceRead, lost: bool, gained: bool) -> Vec<usize> {
        let read = match read {
            PieceRead::Whole => What::Whole,
            PieceRead::Bad => What::Bad,
            PieceRead::NotThere(files) => What::NotThere(files),
            PieceRead::Unreadable(file, why) => What::Unreadable(file, why),
        };
        self.lost |= lost;
        self.gained |= gained;
        self.done += self.piece_len(piece);
        self.todo.remove(&piece);
        self.note(piece, Told { read, lost })
    }

    fn note(&mut self, piece: u32, told: Told) -> Vec<usize> {
        self.read.insert(piece, told);
        let mut over = Vec::new();
        for index in self.layout.files_of_piece(piece) {
            if let Some(left) = self.left.get_mut(&index) {
                *left = left.saturating_sub(1);
                if *left == 0 {
                    over.push(index);
                }
            }
        }
        over
    }

    /// Everything is read but what was on its way: `here` says of each piece whether it is here
    /// now, hashed as it came. The files that are over with that.
    pub(super) fn settle_later(&mut self, here: impl Fn(u32) -> bool) -> Vec<usize> {
        let mut over = Vec::new();
        for piece in std::mem::take(&mut self.later) {
            let read = if here(piece) { What::Whole } else { What::Coming };
            over.extend(self.note(piece, Told { read, lost: false }));
        }
        // Files without a byte are over at once.
        over.extend(self.left.iter().filter(|(_, left)| **left == 0).map(|(i, _)| *i));
        over.retain(|i| !self.told.contains_key(i));
        over
    }

    /// A piece of a torrent that has no list of its pieces yet (`Shared::save_read`).
    pub(super) fn note_unsaved(&mut self, piece: u32, whole: bool) {
        self.unsaved.push((piece, whole));
    }

    pub(super) fn has_unsaved(&self) -> bool {
        !self.unsaved.is_empty()
    }

    pub(super) fn take_unsaved(&mut self) -> (u32, Vec<(u32, bool)>) {
        (self.layout.pieces, std::mem::take(&mut self.unsaved))
    }

    /// Whether pieces that were here are gone, and whether some were found.
    pub(super) fn changed(&self) -> (bool, bool) {
        (self.lost, self.gained)
    }

    pub(super) fn fraction(&self) -> f32 {
        match self.total {
            0 => 0.0,
            total => (self.done as f64 / total as f64).min(1.0) as f32,
        }
    }

    /// Asked for and not read to its end.
    pub(super) fn waits(&self, file: usize) -> bool {
        self.files.contains(&file) && !self.told.contains_key(&file)
    }

    /// The file being read, and how much of it was.
    pub(super) fn reading_now(&self) -> Option<CheckingFile> {
        let piece = self.now?;
        let index = self.layout.files_of_piece(piece).find(|i| self.waits(*i))?;
        let f = self.layout.files.get(index)?;
        let at = u64::from(piece) * u64::from(self.layout.piece_length);
        Some(CheckingFile {
            index,
            path: self.names.get(&index).cloned().unwrap_or_default(),
            checked: at.saturating_sub(f.offset_in_torrent).min(f.len),
            length: f.len,
        })
    }

    /// What was read of file `index` says this.
    pub(super) fn found(&self, index: usize) -> FileFound {
        let length = self.layout.files.get(index).map_or(0, |f| f.len);
        let mut found = FileFound {
            length,
            on_disk: self.on_disk.get(&index).copied().flatten(),
            ..Default::default()
        };
        let mut hangs_on = BTreeSet::new();
        for piece in self.layout.pieces_of_file(index) {
            let part = self.part(index, piece);
            let Some(told) = self.read.get(&piece) else { continue };
            let others = || self.layout.files_of_piece(piece).filter(|i| *i != index);
            match &told.read {
                What::Whole => found.good += part,
                What::Coming => {}
                // Its hash covers the bytes of all of them: nobody can say whose are wrong.
                What::Bad if others().next().is_some() => {
                    found.unsure += part;
                    hangs_on.extend(others());
                }
                What::NotThere(files) if !files.contains(&index) => {
                    found.unsure += part;
                    hangs_on.extend(files.iter().copied());
                }
                What::Unreadable(file, _) if *file != index => {
                    found.unsure += part;
                    hangs_on.insert(*file);
                }
                What::Unreadable(_, why) => {
                    found.unreadable.get_or_insert_with(|| why.clone());
                }
                What::Bad | What::NotThere(_) => {
                    if told.lost {
                        found.lost += part;
                    }
                }
            }
        }
        found.hangs_on_more =
            u32::try_from(hangs_on.len().saturating_sub(NAMED)).unwrap_or(u32::MAX);
        let name = |i: usize| self.names.get(&i).map(|p| p.join("/")).unwrap_or_default();
        found.hangs_on = hangs_on.into_iter().take(NAMED).map(name).collect();
        found
    }

    /// The file is over, with this.
    pub(super) fn tell(&mut self, index: usize, found: FileFound) {
        self.told.insert(index, found);
    }

    /// The end. `chosen`: the files the torrent downloads (None: all).
    pub(super) fn told(&self, end: FilesCheckEnd, chosen: Option<&[usize]>) -> FilesChecked {
        let wanted = |i: usize| chosen.is_none_or(|c| c.contains(&i));
        let again = (self.read.iter())
            .filter(|(piece, told)| told.lost && self.layout.files_of_piece(**piece).any(wanted))
            .map(|(piece, _)| self.piece_len(*piece))
            .sum();
        FilesChecked {
            end,
            files: self.told.iter().map(|(i, f)| (*i, f.clone())).collect(),
            again,
            cut: 0,
        }
    }
}
