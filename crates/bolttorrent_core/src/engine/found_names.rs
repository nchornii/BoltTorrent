//! A download whose files lie on the disk under other names than the list reads (issues #43 and
//! #44). There are two such names: the torrent's own by today's rules, for a record from before
//! `name.utf-8` was read (`Seed::names` 0) whose old reading was wrong from the start; and the
//! ones qBittorrent writes (`qb_names`). They are looked for only when something of the download
//! is not under the names the list has, or it is not finished, and only when the torrent has other
//! names at all: with the look every download gets before it goes into its session (`attach`), off
//! the async threads. A drive that is away has no names: the record stays, and the next look asks
//! again.
//!
//! A name and a size say nothing of what is inside, so the pieces are read and checked afterwards,
//! as those of a folder pointed at by hand are (`relocate.rs`). On the disk nothing is renamed,
//! moved or deleted: what 2.6.0 had begun under the wrong names stays, and the journal names it.

use super::*;
use crate::{
    disk::{Lies, lies},
    qb_names::QbNames,
};

/// What `look_for` found.
#[derive(Debug)]
pub(super) enum Names {
    /// The record as it becomes.
    Mended(Box<Mended>),
    /// In this folder lie so many of the files, but not all that lie in the list's: which of the
    /// two is right is the user's to say.
    Partly { folder: PathBuf, found: usize },
}

#[derive(Debug)]
pub(super) struct Mended {
    pub(super) seed: Seed,
    /// Chosen files that are there now, of all.
    found: usize,
    of: usize,
    /// What lies under the names of before: begun by a download that did not find the files.
    left: Vec<PathBuf>,
}

/// How `Mended::text` begins.
const FOUND: &str = "Its files were found under the names they have on the disk";

impl Mended {
    /// For the journal of the torrent. No ": " in it: the window translates it link by link.
    fn text(&self) -> String {
        let folder = self.seed.folder.display();
        let (found, of) = (self.found, self.of);
        let mut text =
            format!("{FOUND} in {folder}, {found} of {of}. Nothing was renamed or moved");
        if let Some(first) = self.left.first() {
            text.push_str(&format!(
                ". What lies under the names it had before was left alone, {} files, such as {}",
                self.left.len(),
                first.display()
            ));
        }
        text
    }
}

/// One way to read the download: its folder, and the rules of its names.
struct Way {
    folder: PathBuf,
    rules: u32,
    /// Its files by those rules, with the names given by hand.
    meta: Metainfo,
}

/// A chosen file, its path in the folder and how it lies there.
type Find = (usize, Vec<String>, Lies);

fn by_rules(seed: &Seed, rules: u32, bytes: &[u8]) -> Option<Metainfo> {
    let rules = Seed { names: rules, ..Seed::default() }.name_rules();
    let mut meta = Metainfo::parse_with(bytes, rules).ok()?;
    crate::disk::apply_renames(&mut meta, &seed.renames);
    Some(meta)
}

/// The files of `seed` under other names, when they lie better there than under those the list
/// reads. Reads only names and sizes. Blocks.
pub(super) fn look_for(seed: &Seed, bytes: &[u8]) -> Option<Names> {
    if seed.kind != Kind::Intake
        || seed.split.is_some()
        || seed.found_part.is_some()
        || !seed.deleted_files.is_empty()
    {
        // In two folders for a while, pointed at a folder by hand, or some of it deleted on
        // purpose: what is where was settled otherwise.
        return None;
    }
    let old = by_rules(seed, seed.names, bytes)?;
    let new = match seed.names {
        0 => by_rules(seed, crate::store::NAMES_NOW, bytes)?,
        _ => old.clone(),
    };
    let qb = QbNames::of(bytes).ok()?;
    let ways = ways(seed, &old, &new, &qb);
    if ways.len() < 2 && qb.others(paths_of(&old)).is_empty() {
        return None;
    }
    let had: Vec<Find> = again::wanted(seed, &old)
        .map(|f| (f.index, f.path.clone(), lies(&path_in(&seed.folder, &f.path), f.length)))
        .collect();
    let mut best: Option<(&Way, Vec<Find>)> = None;
    let mut partly = None;
    for way in &ways {
        let finds = finds(seed, way, &had, &qb);
        let lost = |((_, _, was), (_, _, now)): (&Find, &Find)| *was == Lies::Whole && *now < *was;
        if had.iter().zip(&finds).any(lost) {
            let found = there(&finds);
            if found > 0 && partly.as_ref().is_none_or(|(_, n)| found > *n) {
                partly = Some((way.folder.clone(), found));
            }
        } else if is_better(seed, way, &had, &finds)
            && best.as_ref().is_none_or(|(_, b)| sum(&finds) > sum(b))
        {
            best = Some((way, finds));
        }
    }
    let Some((way, finds)) = best else {
        return partly.map(|(folder, found)| Names::Partly { folder, found });
    };
    let mended = mended(seed, bytes, way, &had, &finds)?;
    Some(Names::Mended(Box::new(mended)))
}

fn mended(seed: &Seed, bytes: &[u8], way: &Way, had: &[Find], finds: &[Find]) -> Option<Mended> {
    let mut to = Seed {
        folder: way.folder.clone(),
        names: way.rules,
        ..seed.clone()
    };
    let own = |rules: u32| by_rules(&Seed::default(), rules, bytes);
    let named = own(way.rules)?;
    if to.name == own(seed.names)?.name {
        to.name.clone_from(&named.name);
    }
    for (index, path, _) in finds {
        match named.files.iter().find(|f| f.index == *index) {
            Some(f) if f.path == *path => to.renames.remove(index),
            _ => to.renames.insert(*index, path.clone()),
        };
    }
    // No two files of it under one name.
    let read = by_rules(&to, to.names, bytes)?;
    let mut names = HashSet::new();
    if !read.files.iter().all(|f| names.insert(f.path.join("/").to_lowercase())) {
        return None;
    }
    let (found, of) = (there(finds), finds.len());
    if to.finished_unix.is_none()
        && to.seeding_secs > 0
        && (found == of || to.only_files.is_none())
        && !to.fetch_again
    {
        // It was complete before its files were lost: with one still missing it stands, and when
        // the check does not confirm it, nothing is downloaded before the user says so.
        to.finished_unix = Some(unix_now());
    }
    let left = had
        .iter()
        .zip(finds)
        .filter(|((_, was, _), (_, now, _))| way.folder != seed.folder || was != now)
        .filter_map(|((_, was, _), _)| {
            crate::disk::names_of(&path_in(&seed.folder, was), &seed.endings())
                .into_iter()
                .find(|p| std::fs::symlink_metadata(p).is_ok())
        })
        .collect();
    Some(Mended { seed: to, found, of, left })
}

fn path_in(folder: &Path, path: &[String]) -> PathBuf {
    path.iter().fold(folder.to_owned(), |p, c| p.join(c))
}

fn paths_of(meta: &Metainfo) -> impl Iterator<Item = (usize, &[String])> + Clone {
    meta.files.iter().map(|f| (f.index, f.path.as_slice()))
}

fn there(finds: &[Find]) -> usize {
    finds.iter().filter(|(_, _, l)| *l > Lies::Not).count()
}

fn sum(finds: &[Find]) -> usize {
    finds.iter().map(|(_, _, l)| *l as usize).sum()
}

/// The ways to read the download, the first being taken of two that find the same: in its folder,
/// by today's names where they are others and by the list's, and when that folder is named after
/// the torrent as it was read, in the one beside it named after it as it is read now.
fn ways(seed: &Seed, old: &Metainfo, new: &Metainfo, qb: &QbNames) -> Vec<Way> {
    let folder_of = |name: &str| {
        crate::adding::own_folder_name(seed.layout.unwrap_or_default(), old.multi_file, name)
    };
    let beside = |name: &str| -> Option<PathBuf> {
        let named = seed.folder.file_name()?.to_str()?;
        let (was, now) = (folder_of(&old.name)?, folder_of(name)?);
        (named == was && now != was && crate::preflight::validate_component(&now).is_ok())
            .then(|| seed.folder.with_file_name(now))
    };
    let now = |folder| Way { folder, rules: crate::store::NAMES_NOW, meta: new.clone() };
    let mut ways = Vec::new();
    if !paths_of(old).eq(paths_of(new)) {
        ways.push(now(seed.folder.clone()));
    }
    ways.push(Way { folder: seed.folder.clone(), rules: seed.names, meta: old.clone() });
    for name in [&new.name, &qb.root] {
        if let Some(folder) = beside(name).filter(|f| ways.iter().all(|w| w.folder != *f)) {
            ways.push(now(folder));
        }
    }
    ways
}

/// Where each chosen file lies read this way: under its name there, under qBittorrent's, or where
/// it was, whichever lies best. When two lie alike a finished download keeps its own; in one that
/// is not finished, a whole one under its own name may be what the download itself has made.
fn finds(seed: &Seed, way: &Way, had: &[Find], qb: &QbNames) -> Vec<Find> {
    let others = qb.others(paths_of(&way.meta));
    let at = |f: &PreviewFile, path: &[String]| lies(&path_in(&way.folder, path), f.length);
    again::wanted(seed, &way.meta)
        .zip(had)
        .map(|(f, (_, was, lay))| {
            let mut best = (f.index, f.path.clone(), at(f, &f.path));
            if let Some(path) = others.get(&f.index) {
                let l = at(f, path);
                if l > best.2 || l == best.2 && l == Lies::Whole && seed.finished_unix.is_none() {
                    best = (f.index, path.to_vec(), l);
                }
            }
            if way.folder == seed.folder && *lay > best.2 {
                best = (f.index, was.clone(), *lay);
            }
            best
        })
        .collect()
}

/// Whether the list should read the download this way: its files lie better than they do now. In
/// one that is not finished it is enough that all of them lie whole, under other names: with their
/// room set aside at once, files it has only begun look whole too. Two copies both on their way
/// are left as they are, whichever has more.
fn is_better(seed: &Seed, way: &Way, had: &[Find], finds: &[Find]) -> bool {
    let elsewhere = way.folder != seed.folder
        || had.iter().zip(finds).any(|((_, was, _), (_, now, _))| was != now);
    let whole = finds.iter().all(|(_, _, l)| *l == Lies::Whole);
    sum(finds) > sum(had) || elsewhere && whole && seed.finished_unix.is_none()
}

impl Shared {
    /// The list reads the download as it was found. Its files must not be another torrent's, and
    /// what was known of its pieces goes: a full check reads them. Returns the new record. Call
    /// with `op_lock` held and the download out of its session.
    pub(super) async fn take_names(
        &self,
        mended: &Mended,
        meta: &Metainfo,
    ) -> anyhow::Result<Seed> {
        let to = &mended.seed;
        let hash = to.info_hash.as_str();
        self.check_seed_paths(to, meta)?;
        // Before the list names other files, so that a crash in between leaves a full check.
        self.forget_pieces(to.kind, hash).await?;
        self.verified.lock().remove(hash);
        let seed = self.edit_seed(hash, |s| {
            s.folder.clone_from(&to.folder);
            s.names = to.names;
            s.renames.clone_from(&to.renames);
            s.name.clone_from(&to.name);
            s.finished_unix = to.finished_unix;
            Ok(())
        })?;
        let text = mended.text();
        tracing::info!("\"{}\": {text}", seed.shown_name());
        self.event(EventKind::CheckDone, Some(&seed), &text);
        Ok(seed)
    }
}
