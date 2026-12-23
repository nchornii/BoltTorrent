//! A check of chosen files in the demo (issue #42): it takes a few seconds, and each file asked
//! for in turn is found another way, so that every result can be seen. `--scenario chosen` begins
//! with all of them at once, with a check under way, and with a download whose one file is longer
//! than it should be ("Mark as complete").

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    api::{
        CheckingFile, CutFiles, EventKind, FileCheck, FileFound, FileVerdict, FilesCheckEnd,
        FilesCheckRow, FilesChecked, Kind, PauseReason, StateName,
    },
    i18n::{L, Lf},
};

use super::{ContentHint, GB, MB, MockFile, MockTorrent, Seed, State};

/// What a demo torrent knows of its checks of chosen files.
#[derive(Clone, Default)]
pub(super) struct Chosen {
    /// Asked for now.
    files: BTreeSet<u32>,
    /// How far the check is; it goes on by `pace` a tick.
    read: f64,
    pace: f64,
    found: BTreeMap<u32, FileFound>,
    /// The bytes after the end of a file.
    extra: BTreeMap<u32, u64>,
}

impl MockTorrent {
    fn chosen_bytes(&self) -> u64 {
        self.chosen.files.iter().map(|i| self.files[*i as usize].length).sum()
    }

    /// The file the check reads now, and how much of it is read.
    fn chosen_now(&self) -> Option<CheckingFile> {
        let mut at = (self.chosen_bytes() as f64 * self.chosen.read) as u64;
        for i in &self.chosen.files {
            let f = &self.files[*i as usize];
            if at < f.length {
                return Some(CheckingFile {
                    index: *i as usize,
                    path: f.path.clone(),
                    checked: at,
                    length: f.length,
                });
            }
            at -= f.length;
        }
        None
    }

    pub(super) fn sync_chosen(&mut self) {
        self.t.file_check = (!self.chosen.files.is_empty()).then(|| FilesCheckRow {
            files: self.chosen.files.len() as u32,
            bytes: self.chosen_bytes(),
            fraction: Some(self.chosen.read as f32),
            file: self.chosen_now(),
        });
    }

    /// Where the check is with a file, and what was found of it.
    pub(super) fn chosen_file(&self, i: u32) -> (Option<FileCheck>, Option<FileFound>) {
        let found = self.chosen.found.get(&i).cloned();
        if !self.chosen.files.contains(&i) || found.is_some() {
            return (None, found);
        }
        let now = self.chosen_now().filter(|now| now.index == i as usize);
        let check = now.map_or(FileCheck::Waiting, |now| FileCheck::Reading {
            checked: Some(now.checked),
        });
        (Some(check), None)
    }

    /// A step of the check.
    pub(super) fn read_chosen(&mut self) {
        if !self.chosen.files.is_empty() {
            self.chosen.read = (self.chosen.read + self.chosen.pace).min(0.98);
            self.sync_chosen();
        }
    }

    /// File `i` as the demo finds it: `kind` picks one of the results.
    fn demo_found(&self, i: u32, kind: u32) -> FileFound {
        let length = self.files[i as usize].length;
        let last = (4 * MB as u64).min(length / 4);
        let mut f = FileFound { length, good: length, on_disk: Some(length), ..Default::default() };
        match kind {
            1 => f.on_disk = Some(length + self.chosen.extra.get(&i).copied().unwrap_or(4_823_449)),
            2 => {
                (f.good, f.unsure) = (length - last, last);
                let i = i as usize;
                let next = self.files.get(i + 1).or(self.files.get(i.wrapping_sub(1)));
                f.hangs_on = next.map(|f| f.path.join("/")).into_iter().collect();
            }
            3 => (f.good, f.lost) = (length - 3 * last, 3 * last),
            4 => f.good = length / 100 * 43,
            5 => (f.good, f.on_disk) = (0, None),
            6 => {
                f.good = length / 2;
                f.unreadable = Some("Access is denied. (os error 5)".to_owned());
            }
            _ => {}
        }
        f
    }

    /// The check has read everything.
    fn end_chosen(&mut self) -> FilesChecked {
        let files = std::mem::take(&mut self.chosen.files);
        let mut out = FilesChecked::default();
        for i in files {
            // One known to be longer is that; the others by their places.
            let kind = if self.chosen.extra.contains_key(&i) { 1 } else { i % 5 };
            let found = self.demo_found(i, if self.files.len() == 1 { 0 } else { kind });
            if self.t.kind == Kind::Intake {
                out.again += found.lost;
            }
            self.chosen.found.insert(i, found.clone());
            out.files.push((i as usize, found));
        }
        self.sync_chosen();
        out
    }

    /// How much longer than it should be a file is.
    pub(super) fn extra_of(&self, i: u32) -> u64 {
        self.chosen.extra.get(&i).copied().unwrap_or(0)
    }
}

impl State {
    pub(super) fn ask_check_files(&mut self, h: &str, files: Vec<u32>) -> anyhow::Result<()> {
        let t = self.find(h)?;
        anyhow::ensure!(!files.is_empty(), "Choose the files to check");
        if t.chosen.files.is_empty() {
            (t.chosen.read, t.chosen.pace) = (0., 0.3);
        }
        for i in files {
            t.chosen.found.remove(&i);
            t.chosen.files.insert(i);
        }
        t.sync_chosen();
        self.emit();
        Ok(())
    }

    pub(super) fn files_checked(&mut self, h: &str) -> anyhow::Result<FilesChecked> {
        let t = self.find(h)?;
        if t.chosen.files.is_empty() {
            return Ok(FilesChecked { end: FilesCheckEnd::Stopped, ..Default::default() });
        }
        let done = t.end_chosen();
        if done.again > 0 && t.t.finished {
            // As after a full check: it lacks something, and downloads it.
            t.t.finished = false;
            t.t.progress_bytes = t.t.selected_bytes - done.again;
            if t.t.state == StateName::Seeding {
                t.t.state = StateName::Downloading;
            }
        }
        let text = format!("Chosen files checked: {}, whole: {}", done.files.len(), done.good());
        self.event(EventKind::CheckDone, &text, h);
        self.emit();
        Ok(done)
    }

    pub(super) fn stop_check_files(&mut self, h: &str) -> anyhow::Result<()> {
        let t = self.find(h)?;
        t.chosen.files.clear();
        t.sync_chosen();
        self.emit();
        Ok(())
    }

    pub(super) fn cut_extra(&mut self, h: &str, files: Vec<u32>) -> anyhow::Result<CutFiles> {
        let t = self.find(h)?;
        let mut out = CutFiles::default();
        for i in files {
            match t.chosen.found.get_mut(&i) {
                Some(f) if matches!(f.verdict(), FileVerdict::Longer { .. }) => {
                    let there = f.on_disk.replace(f.length).unwrap_or(f.length);
                    t.chosen.extra.remove(&i);
                    out.cut.push((i as usize, there - f.length));
                }
                _ => out.kept.push((i as usize, "Check the file first".to_owned())),
            }
        }
        self.emit();
        Ok(out)
    }
}

/// `--scenario chosen`: the torrents [`set`] puts in their places, and an ordinary one beside them.
pub(super) fn seeds() -> Vec<Seed> {
    use ContentHint::*;
    let paused = |name, size, content, amount| Seed {
        state: Some(StateName::Paused),
        pause: Some(PauseReason::Manual),
        ago_days: 2,
        ..Seed::new(name, Kind::Intake, size, content, amount)
    };
    vec![
        paused(
            L("Coastal lighthouses, a film in parts, 1080p", "Маяки побережья, фильм по частям, 1080p"),
            31.0 * GB,
            Video,
            0.7,
        ),
        Seed {
            up: Some(1.2 * MB),
            peers: Some(5),
            finished_ago: Some(86400 * 3),
            state: Some(StateName::Seeding),
            ..Seed::new(
                L("Chamber concerts 2024, recordings", "Камерные концерты 2024, записи"),
                Kind::Intake,
                9.4 * GB,
                Audio,
                1.0,
            )
        },
        paused(
            "MIT 18.06 Linear Algebra",
            24.0 * GB,
            Video,
            0.0,
        ),
        Seed {
            up: Some(0.6 * MB),
            peers: Some(3),
            ago_days: 210,
            ..Seed::new("Blender Open Movies 4K", Kind::Air, 64.0 * GB, Video, 3.6)
        },
    ]
}

pub(super) fn set(st: &mut State) {
    let part = |n: usize| Lf!("Part {n}. The northern shore.mkv", "Часть {n}. Северный берег.mkv");
    if let Some(t) = st.torrents.first_mut() {
        let each = t.t.total_bytes / 8;
        t.files = (0..8).map(|n| MockFile { path: vec![part(n + 1)], length: each }).collect();
        // Every result there is, one after another; the last file was not asked about.
        for i in 0..7 {
            let found = t.demo_found(i, i);
            t.chosen.found.insert(i, found);
        }
    }
    if let Some(t) = st.torrents.get_mut(1) {
        let asked = (t.files.len() as u32).min(4);
        t.chosen.files = (1..asked).collect();
        t.chosen.read = 0.43;
        t.sync_chosen();
    }
    if let Some(t) = st.torrents.get_mut(2) {
        t.chosen.extra.insert(1, 4_823_449);
    }
}
