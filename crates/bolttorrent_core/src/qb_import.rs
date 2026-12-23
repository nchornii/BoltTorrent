//! Torrents taken over from qBittorrent on the same computer: what its `BT_backup` folder keeps
//! about each one, read into the request that adds it to Intake where its files are.
//!
//! qBittorrent 4.4 to 5.x keeps two files per torrent (`bencoderesumedatastorage.cpp`):
//! `<hash>.torrent` with the metadata but without trackers, and `<hash>.fastresume` with
//! libtorrent's resume data (folder, trackers, priorities, renamed files, counters, dates) and
//! qBittorrent's own keys (`qBt-…`). Nothing is ever written there, and no file is moved: the
//! download goes on from the same folder, checked again unless qBittorrent had every piece. What
//! it keeps of files left out in its folder `.unwanted` is read there (`unwanted.rs`).

use std::{
    collections::BTreeMap,
    ops::Range,
    path::{Path, PathBuf},
};

use anyhow::{Context, bail, ensure};

use crate::{
    adding::{AddOptions, Carried, ContentLayout, StopCondition},
    disk::{Endings, INCOMPLETE_EXT, Lies},
    engine::{AddRequest, Source},
    preflight::{Metainfo, validate_component},
    qb_names::QbNames,
    share::{LimitChoice, SeedLimits, ShareAction},
    store::Kind,
    unwanted,
};

/// A resume file bigger than this is not one.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// Folders looked into beside the one a torrent's files were in, at most.
const MAX_BESIDE: usize = 2_000;

/// qBittorrent's global share limits (`qBittorrent.ini`): a torrent that follows them keeps
/// following the same numbers here, not BoltTorrent's.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct GlobalLimits {
    pub ratio: Option<f32>,
    pub seed_mins: Option<u32>,
    pub inactive_mins: Option<u32>,
}

impl GlobalLimits {
    /// From the text of `qBittorrent.ini`; -1 or a missing line means no limit.
    pub fn from_ini(text: &str) -> Self {
        let value = |key: &str| {
            text.lines()
                .filter_map(|l| l.trim().split_once('='))
                .find(|(k, _)| k.trim().ends_with(key))
                .map(|(_, v)| v.trim().trim_matches('"').to_owned())
        };
        let mins = |key: &str| value(key).and_then(|v| v.parse::<i64>().ok());
        Self {
            ratio: value("GlobalMaxRatio")
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|r| r.is_finite() && *r >= 0.),
            seed_mins: mins("GlobalMaxSeedingMinutes").and_then(|m| u32::try_from(m).ok()),
            inactive_mins: mins("GlobalMaxInactiveSeedingMinutes")
                .and_then(|m| u32::try_from(m).ok()),
        }
    }
}

/// One torrent of qBittorrent's list, ready to be added.
#[derive(Debug)]
pub struct Found {
    pub info_hash: String,
    /// The name qBittorrent shows.
    pub name: String,
    /// Its .torrent with the trackers put back in.
    pub torrent: Vec<u8>,
    /// Its category there; the caller makes it when BoltTorrent has none of that name.
    pub category: Option<String>,
    /// qBittorrent managed it automatically (its `qBt-savePath` is empty: `useAutoTMM =
    /// savePath.isEmpty()` in `bencoderesumedatastorage.cpp`). `request` has it in manual mode:
    /// the caller turns automatic mode on only where that leaves its files where they are.
    pub auto_tmm: bool,
    /// `source` is empty: the caller writes `torrent` somewhere and names the file.
    pub request: AddRequest,
    /// Which of its limits (ratio, seeding time, inactive time, action) were "Default" there:
    /// its category's, else the global ones (`follow_category`).
    defaults: [bool; 4],
    /// The files qBittorrent has in full, where they must be now. Empty for an unfinished one.
    files: Vec<(PathBuf, u64)>,
    /// Every file of it with its place among the pieces, for `Carried::have`. Empty when the
    /// places are not known.
    spans: Vec<Span>,
    piece_length: u64,
    pieces: u32,
    /// The folder they are in: the torrent's own folder, else the save path.
    content: PathBuf,
}

/// A file of the torrent: where it must be now and where its bytes are in the torrent.
#[derive(Debug)]
struct Span {
    index: usize,
    path: PathBuf,
    /// The same inside the folder the torrent's files are in.
    rel: Vec<String>,
    offset: u64,
    length: u64,
    /// Chosen in qBittorrent.
    wanted: bool,
    /// qBittorrent's record has it in the folder `.unwanted`.
    apart: bool,
}

impl Found {
    /// It was finished there, but a file of it is gone or has another size (a drive that is not
    /// connected, a folder moved by hand). Started like that, it would be downloaded again.
    pub fn files_lost(&self) -> bool {
        self.files
            .iter()
            .any(|(path, len)| std::fs::metadata(path).map_or(true, |m| m.len() != *len))
    }

    /// Where its files should be: the torrent's own folder, else the save path.
    pub fn content(&self) -> &Path {
        &self.content
    }

    /// For one whose files are lost: the one folder beside theirs that holds every one of them
    /// under the same name with the same size (a folder renamed by hand). It is only offered:
    /// a name and a size say nothing of what is inside, so it is read and checked before it is
    /// taken. None when there is no such folder or more than one.
    pub fn beside(&self) -> Option<PathBuf> {
        beside(&self.content, &self.files)
    }

    /// The files left out that lie in `.unwanted`: that is where BoltTorrent reads them. One at its
    /// own place is read there, unless qBittorrent says it is in `.unwanted` and it is: the other
    /// one is not qBittorrent's then. Nothing is written.
    fn look_into_unwanted(&mut self) {
        let Some(carried) = self.request.opts.carried.as_deref_mut() else {
            return;
        };
        let there = |path: &Path, length: u64| unwanted::the_one(path, &Endings::default(), length);
        for span in self.spans.iter_mut().filter(|s| !s.wanted && s.length > 0) {
            let rel = unwanted::inside(&span.rel);
            let path = rel.iter().fold(self.content.clone(), |p, c| p.join(c));
            if there(&path, span.length).is_some()
                && (span.apart || there(&span.path, span.length).is_none())
            {
                carried.renames.insert(span.index, rel.clone());
                (span.path, span.rel) = (path, rel);
            }
        }
    }

    /// qBittorrent's map of the pieces it has, kept only as far as the disk agrees: every file it
    /// downloads that a piece of the map lies in must be there (by its name or with `.!qB`) and
    /// long enough for it. One that is not leaves the whole map behind: a drive not connected, a
    /// folder moved by hand. Then the first check reads everything, as before. What is not there
    /// of a file left out says nothing of the others (issue #54): the check takes the pieces it
    /// lies in out of the map, and knows that they were whole in the chosen files. Nothing is
    /// written.
    fn look_at_pieces(&mut self) {
        let Some(carried) = self.request.opts.carried.as_deref_mut() else {
            return;
        };
        let Some(map) = carried.have.as_deref() else {
            return;
        };
        if self.spans.is_empty() || !agrees(map, &self.spans, self.piece_length, self.pieces) {
            carried.have = None;
        }
    }

    /// Its limits that were "Default" in qBittorrent follow its category here where the
    /// category has a value of its own (qBittorrent: torrent → category → global); the others
    /// keep qBittorrent's global values as their own, as read.
    pub fn follow_category(&mut self, share: &crate::share::CategoryShare) {
        let [ratio, time, inactive, action] = self.defaults;
        let Some(carried) = self.request.opts.carried.as_deref_mut() else {
            return;
        };
        let limits = &mut carried.limits;
        if ratio && !share.ratio.is_global() {
            limits.ratio = LimitChoice::Global;
        }
        if time && !share.seed_time_mins.is_global() {
            limits.seed_time_mins = LimitChoice::Global;
        }
        if inactive && !share.inactive_mins.is_global() {
            limits.inactive_mins = LimitChoice::Global;
        }
        if action && share.action.is_some() {
            limits.action = None;
        }
    }
}

/// `Found::look_at_pieces` for one map. False: the map is not to be taken.
fn agrees(map: &[u8], spans: &[Span], piece_length: u64, pieces: u32) -> bool {
    if piece_length == 0 || map.len() != (pieces as usize).div_ceil(8) {
        return false;
    }
    for span in spans.iter().filter(|s| s.length > 0) {
        let end = span.offset.saturating_add(span.length);
        let (first, last) = (span.offset / piece_length, (end - 1) / piece_length);
        if last >= u64::from(pieces) {
            return false;
        }
        if !span.wanted {
            continue;
        }
        let Some(furthest) = (first..=last).rev().find(|&p| has_piece(map, p)) else {
            continue;
        };
        // How far into the file the pieces of the map go.
        let needed = ((furthest + 1) * piece_length).min(end) - span.offset;
        let len = crate::disk::names_of(&span.path, &Default::default()).iter().find_map(|p| {
            let m = std::fs::symlink_metadata(p).ok()?;
            m.is_file().then_some(m.len())
        });
        if !len.is_some_and(|len| len >= needed && len <= span.length) {
            return false;
        }
    }
    map.iter().any(|&b| b != 0)
}

/// Where each file of a .torrent begins among its bytes, by index, padding files counted.
fn file_offsets(torrent: &[u8]) -> Option<Vec<u64>> {
    let root = parse(torrent)?;
    let info = root.get("info")?;
    let Some(Node::List(files)) = info.get("files") else {
        return Some(vec![0]);
    };
    let mut at = 0u64;
    files
        .iter()
        .map(|f| {
            let here = at;
            at = at.checked_add(u64::try_from(f.number("length")?).ok()?)?;
            Some(here)
        })
        .collect()
}

/// What a category of qBittorrent's `categories.json` becomes here, and what of it could not
/// come over.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct QbCategory {
    /// Its folder; None when it has none, or one relative to qBittorrent's default save path.
    pub folder: Option<PathBuf>,
    pub rules: crate::category::CategoryRules,
    /// Its action removed torrents (with or without their files): it stops them here. Nothing
    /// is removed on the word of another program's settings.
    pub removal_stopped: bool,
    /// Its folder for incomplete downloads could not be said here (one relative to
    /// qBittorrent's own, while BoltTorrent has none to put it in): it follows the global one.
    pub download_path_lost: bool,
}

/// A category of qBittorrent 5.x (`CategoryOptions::fromJSON`): `save_path`, `download_path`
/// (null: the global one, false: none, true or a path: on), and the share limits (-2 or absent:
/// the global value, -1: none), `share_limit_action` and `share_limits_mode`. `incomplete`:
/// BoltTorrent's global folder for incomplete downloads, for a path relative to qBittorrent's.
pub fn category(name: &str, one: &serde_json::Value, incomplete: Option<&Path>) -> QbCategory {
    use crate::category::DownloadPath;
    let mut out = QbCategory {
        folder: one["save_path"]
            .as_str()
            .map(own_path)
            .filter(|p| p.is_absolute()),
        ..QbCategory::default()
    };
    let path = |p: &str| {
        let p = own_path(p);
        if p.as_os_str().is_empty() {
            incomplete.map(|i| i.join(name))
        } else if p.is_absolute() {
            Some(p)
        } else {
            incomplete.map(|i| i.join(p))
        }
    };
    let download = match &one["download_path"] {
        serde_json::Value::Bool(false) => Some(Some(DownloadPath::Off)),
        serde_json::Value::Bool(true) => Some(path("").map(DownloadPath::Folder)),
        serde_json::Value::String(p) => Some(path(p).map(DownloadPath::Folder)),
        _ => None,
    };
    match download {
        Some(Some(d)) => out.rules.download_path = d,
        Some(None) => out.download_path_lost = true,
        None => {}
    }
    let share = &mut out.rules.share;
    if let Some(r) = one["ratio_limit"].as_f64() {
        share.ratio = match r {
            r if r <= -2. => LimitChoice::Global,
            r if r < 0. => LimitChoice::Unlimited,
            r if r.is_finite() && r <= 9998. => LimitChoice::Own(r as f32),
            _ => LimitChoice::Global,
        };
    }
    let mins = |key: &str| match one[key].as_i64() {
        Some(-1) => LimitChoice::Unlimited,
        Some(n) if n >= 0 => u32::try_from(n).map_or(LimitChoice::Global, LimitChoice::Own),
        _ => LimitChoice::Global,
    };
    share.seed_time_mins = mins("seeding_time_limit");
    share.inactive_mins = mins("inactive_seeding_time_limit");
    share.action = match one["share_limit_action"].as_str() {
        Some("Stop") => Some(ShareAction::Stop),
        Some("EnableSuperSeeding") => Some(ShareAction::SuperSeed),
        Some("Remove" | "RemoveWithContent") => {
            out.removal_stopped = true;
            Some(ShareAction::Stop)
        }
        _ => None,
    };
    share.match_all = match one["share_limits_mode"].as_str() {
        Some("MatchAll") => Some(true),
        Some("MatchAny") => Some(false),
        _ => None,
    };
    out
}

/// `Found::beside`: the folders next to `content` (links are not followed), each looked at for
/// the files at their places inside `content`.
fn beside(content: &Path, files: &[(PathBuf, u64)]) -> Option<PathBuf> {
    let inside: Vec<(&Path, u64)> = files
        .iter()
        .map(|(path, len)| Some((path.strip_prefix(content).ok()?, *len)))
        .collect::<Option<_>>()?;
    if inside.is_empty() {
        return None;
    }
    let holds = |dir: &Path| {
        inside.iter().all(|(rel, len)| {
            std::fs::symlink_metadata(dir.join(rel)).is_ok_and(|m| m.is_file() && m.len() == *len)
        })
    };
    let mut found = None;
    for entry in std::fs::read_dir(content.parent()?).ok()?.flatten().take(MAX_BESIDE) {
        let dir = entry.path();
        if dir == content || !entry.file_type().is_ok_and(|t| t.is_dir()) || !holds(&dir) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(dir);
    }
    found
}

/// The hash of a .torrent.
pub fn info_hash(torrent: &[u8]) -> anyhow::Result<String> {
    Ok(Metainfo::parse(torrent)?.info_hash)
}

/// The hashes of qBittorrent's list: the queue's order first, then the rest by name.
pub fn list(backup: &Path) -> std::io::Result<Vec<String>> {
    let mut hashes: Vec<String> = std::fs::read_dir(backup)?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| Some(n.strip_suffix(".fastresume")?.to_ascii_lowercase()))
        .filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .collect();
    hashes.sort();
    let queue: Vec<String> = std::fs::read_to_string(backup.join("queue"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .collect();
    let place: BTreeMap<&str, usize> = queue
        .iter()
        .enumerate()
        .map(|(i, h)| (h.as_str(), i))
        .collect();
    hashes.sort_by_key(|h| place.get(h.as_str()).copied().unwrap_or(usize::MAX));
    Ok(hashes)
}

/// Reads one torrent of qBittorrent's. The error says in plain words why it can't be taken over.
pub fn read(backup: &Path, hash: &str, global: GlobalLimits) -> anyhow::Result<Found> {
    let file = |ext: &str| -> anyhow::Result<Vec<u8>> {
        let path = backup.join(format!("{hash}.{ext}"));
        let len = std::fs::metadata(&path)
            .with_context(|| format!("Could not read {}", path.display()))?
            .len();
        ensure!(len <= MAX_FILE, "{} is too large", path.display());
        std::fs::read(&path).with_context(|| format!("Could not read {}", path.display()))
    };
    let resume = file("fastresume")?;
    ensure!(
        backup.join(format!("{hash}.torrent")).is_file(),
        "qBittorrent has only its magnet link yet, not its list of files"
    );
    let torrent = file("torrent")?;
    let mut found = take_with(&resume, &torrent, global, &crate::disk::lies)?;
    found.look_into_unwanted();
    found.look_at_pieces();
    Ok(found)
}

/// The same from the bytes of the two files, no file of it being there.
#[cfg(test)]
fn take(resume: &[u8], torrent: &[u8], global: GlobalLimits) -> anyhow::Result<Found> {
    take_with(resume, torrent, global, &|_, _| Lies::Not)
}

/// The same from the bytes of the two files. `lies` looks at a file of a length on the disk.
fn take_with(
    resume: &[u8],
    torrent: &[u8],
    global: GlobalLimits,
    lies: &dyn Fn(&Path, u64) -> Lies,
) -> anyhow::Result<Found> {
    let r = parse(resume).context("qBittorrent's record of it is damaged")?;
    let torrent = with_sources(torrent, &r)?;
    let meta = Metainfo::parse(&torrent)?;

    let save_path = r.text("save_path").unwrap_or_default();
    let base = own_path(&save_path);
    ensure!(
        base.is_absolute(),
        "qBittorrent keeps it in a folder relative to itself (a portable copy): \"{save_path}\""
    );

    // The names its files have now, whole paths inside `save_path`; none where not renamed.
    let mut mapped: Vec<Option<Vec<String>>> = r
        .list("mapped_files")
        .iter()
        .map(|n| n.as_text().filter(|t| !t.is_empty()).map(|t| now_named(&t)))
        .collect();
    let apart: Vec<bool> = r
        .list("mapped_files")
        .iter()
        .map(|n| n.as_text().is_some_and(|t| is_unwanted(&t)))
        .collect();
    if mapped.iter().all(Option::is_none) {
        mapped = as_saved(&meta, &torrent, &base, lies);
    }
    let (layout, root, renames) = place(&meta, &mapped)?;
    // Its own folder by the torrent's name too, when qBittorrent kept that name.
    let content = match crate::adding::root_folder_name(layout, &meta, root.as_deref()) {
        Some(root) => base.join(root),
        None => base.clone(),
    };

    let priorities: Vec<i64> = r.list("file_priority").iter().filter_map(Node::int).collect();
    let priority = |index: usize| priorities.get(index).copied().unwrap_or(4);
    let wanted: Vec<usize> = meta
        .files
        .iter()
        .map(|f| f.index)
        .filter(|&i| priority(i) > 0)
        .collect();
    ensure!(!wanted.is_empty(), "No file of it is chosen in qBittorrent");
    let high_files = wanted.iter().copied().filter(|&i| priority(i) >= 6).collect();
    let all = wanted.len() == meta.files.len();

    let (map, complete) = pieces_had(&r, meta.pieces);
    // Where the bytes of each file are, for the map; a v2-only torrent has pieces of every file
    // apart: not this map.
    let offsets = file_offsets(&torrent);
    let map = map.filter(|_| !meta.v2_only);
    // Complete for what was chosen there: qBittorrent had nothing left to download either.
    let done = complete
        || offsets.as_deref().zip(map.as_deref()).is_some_and(|(offsets, map)| {
            let mut chosen = meta.files.iter().filter(|f| priority(f.index) > 0);
            chosen.all(|f| {
                offsets.get(f.index).is_some_and(|&at| {
                    has_file(map, at, f.length, u64::from(meta.piece_length), meta.pieces)
                })
            })
        });

    let flag = |key: &str| r.number(key) == Some(1);
    let (paused, managed) = (flag("paused"), flag("auto_managed"));
    let stopped = paused && !managed;
    let count = |key: &str| r.number(key).and_then(|n| u64::try_from(n).ok());
    let date = |key: &str| count(key).filter(|&t| t > 0);
    let kib = |key: &str| {
        count(key)
            .filter(|&b| b > 0 && b < i32::MAX as u64)
            .map(|b| u32::try_from(b.div_ceil(1024)).unwrap_or(u32::MAX))
    };
    // -2: the global limit, -1: none.
    let mins = |key: &str, global: Option<u32>| match r.number(key).unwrap_or(-2) {
        -2 => own_or_none(global),
        n => own_or_none(u32::try_from(n).ok()),
    };
    let ratio = match r.text("qBt-ratioLimit").and_then(|t| t.trim().parse::<f64>().ok()) {
        Some(text) => text,
        None => r.number("qBt-ratioLimit").unwrap_or(-2000) as f64 / 1000.,
    };
    let default_action = !matches!(
        r.text("qBt-shareLimitAction").as_deref(),
        Some("Stop" | "Remove" | "RemoveWithContent" | "EnableSuperSeeding")
    );
    let defaults = [
        ratio <= -2.,
        r.number("qBt-seedingTimeLimit").unwrap_or(-2) == -2,
        r.number("qBt-inactiveSeedingTimeLimit").unwrap_or(-2) == -2,
        default_action,
    ];
    let limits = SeedLimits {
        ratio: if ratio <= -2. {
            own_or_none(global.ratio)
        } else {
            own_or_none((ratio >= 0. && ratio.is_finite()).then_some(ratio as f32))
        },
        seed_time_mins: mins("qBt-seedingTimeLimit", global.seed_mins),
        inactive_mins: mins("qBt-inactiveSeedingTimeLimit", global.inactive_mins),
        // Its removing actions are left behind: nothing is deleted on the word of another
        // program's settings.
        action: match r.text("qBt-shareLimitAction").as_deref() {
            Some("EnableSuperSeeding") => Some(ShareAction::SuperSeed),
            _ => Some(ShareAction::Stop),
        },
    };
    // Unfinished in its folder for incomplete downloads: it moves on when finished.
    let final_folder = r
        .text("qBt-savePath")
        .map(|p| own_path(&p))
        .filter(|p| !complete && p.is_absolute() && !crate::adding::same_folder(p, &base));
    let auto_tmm = r.text("qBt-savePath").is_none_or(|p| p.trim().is_empty());

    let own_name = r.text("qBt-name").filter(|n| !n.trim().is_empty());
    let category = r.text("qBt-category").filter(|c| !c.trim().is_empty());
    let added_unix = date("added_time");
    let carried = Carried {
        added_unix,
        // Without a date it was finished all the same, and its files are not downloaded again.
        finished_unix: done.then(|| date("completed_time").or(added_unix).unwrap_or_else(now)),
        uploaded_total: count("total_uploaded").unwrap_or(0),
        downloaded_total: count("total_downloaded").unwrap_or(0),
        seeding_secs: count("seeding_time").unwrap_or(0),
        display_name: own_name.clone(),
        tags: r.list("qBt-tags").iter().filter_map(Node::as_text).collect(),
        renames,
        high_files,
        limits,
        up_limit_kib: kib("upload_rate_limit"),
        down_limit_kib: kib("download_rate_limit"),
        sequential: flag("sequential_download"),
        first_last_pieces: flag("qBt-firstLastPiecePriority"),
        super_seeding: flag("super_seeding"),
        forced: !paused && !managed,
        final_folder,
        have: map,
        // qBittorrent names unfinished files `.!qB`: they are found by that name here, and take
        // the chosen ending once the download is in its session (`engine/endings.rs`).
        incomplete_suffix: None,
        suffixes_before: Vec::new(),
    };
    let rel = |f: &crate::engine::PreviewFile| {
        carried.renames.get(&f.index).unwrap_or(&f.path).clone()
    };
    let on_disk = |f: &crate::engine::PreviewFile| {
        rel(f).iter().fold(content.clone(), |p, c| p.join(c))
    };
    let files = meta
        .files
        .iter()
        .filter(|f| done && priority(f.index) > 0)
        .map(|f| (on_disk(f), f.length))
        .collect();
    let spans = meta
        .files
        .iter()
        .map(|f| {
            Some(Span {
                index: f.index,
                path: on_disk(f),
                rel: rel(f),
                offset: *offsets.as_ref()?.get(f.index)?,
                length: f.length,
                wanted: priority(f.index) > 0,
                apart: apart.get(f.index).copied().unwrap_or(false),
            })
        })
        .collect::<Option<_>>()
        .unwrap_or_default();
    Ok(Found {
        info_hash: meta.info_hash.clone(),
        files,
        spans,
        piece_length: u64::from(meta.piece_length),
        pieces: meta.pieces,
        content,
        name: own_name.unwrap_or_else(|| meta.name.clone()),
        torrent,
        category: category.clone(),
        auto_tmm,
        defaults,
        request: AddRequest {
            source: Source::File(PathBuf::new()),
            kind: Kind::Intake,
            folder: base,
            only_files: (!all).then_some(wanted),
            start_paused: stopped,
            ratio_limit: None,
            opts: AddOptions {
                layout: Some(layout),
                auto_tmm: Some(false),
                // As it was there, none included: the masks of issue #19 do not file it.
                category: Some(category.unwrap_or_default()),
                stop_condition: Some(StopCondition::None),
                add_to_top: Some(false),
                skip_check: complete,
                files_chosen: true,
                carried: Some(Box::new(carried)),
                folder_name: root,
                ..AddOptions::default()
            },
        },
    })
}

/// The pieces qBittorrent has, as a map packed the way a `.bitv` keeps it, and whether it has
/// all of them. Libtorrent resume data v1 has a byte of flags per piece (bit 0 = have), v2 a
/// packed MSB-first map (libtorrent 2.x). Without a version the lengths distinguish them,
/// except for one piece. A map of another length or kind is none: the files are checked.
fn pieces_had(resume: &Node<'_>, count: u32) -> (Option<Box<[u8]>>, bool) {
    let count = count as usize;
    if count == 0 {
        return (None, false);
    }
    let pieces = match resume.get("pieces") {
        // Only fall back to the old flag if there is no map at all. A damaged or partial
        // map must trigger a check even if qBittorrent once called the torrent finished.
        None => return (None, resume.number("qBt-seedStatus") == Some(1)),
        Some(Node::Bytes(bytes)) => *bytes,
        _ => return (None, false),
    };
    let (flags, packed) = (pieces.len() == count, pieces.len() == count.div_ceil(8));
    let mut map = vec![0u8; count.div_ceil(8)];
    match resume.get("file-version") {
        // One piece, no version: bit 0 in the one layout, bit 7 in the other.
        None if flags && packed => {
            if pieces[0] & 0x81 != 0 {
                map[0] = 0x80;
            }
        }
        Some(Node::Int(1)) | None if flags => {
            for (piece, _) in pieces.iter().enumerate().filter(|(_, p)| *p & 1 != 0) {
                map[piece / 8] |= 0x80 >> (piece % 8);
            }
        }
        Some(Node::Int(2)) | None if packed => {
            map.copy_from_slice(pieces);
            // The bits past the last piece mean nothing.
            if !count.is_multiple_of(8) {
                map[count / 8] &= 0xff << (8 - count % 8);
            }
        }
        _ => return (None, false),
    }
    let complete = (0..count as u64).all(|p| has_piece(&map, p));
    (Some(map.into_boxed_slice()), complete)
}

/// Whether a packed map has `piece`.
fn has_piece(map: &[u8], piece: u64) -> bool {
    map[(piece / 8) as usize] & (0x80 >> (piece % 8)) != 0
}

/// Whether a packed map has every piece of a file that begins at byte `at` of the torrent.
fn has_file(map: &[u8], at: u64, length: u64, piece_length: u64, pieces: u32) -> bool {
    if length == 0 {
        return true;
    }
    let last = |end: u64| (end - 1) / piece_length;
    match at.checked_add(length) {
        Some(end) if piece_length > 0 && last(end) < u64::from(pieces) => {
            (at / piece_length..=last(end)).all(|p| has_piece(map, p))
        }
        _ => false,
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_secs())
}

fn own_or_none<T>(v: Option<T>) -> LimitChoice<T> {
    v.map_or(LimitChoice::Unlimited, LimitChoice::Own)
}

/// A path as qBittorrent writes it: with `/` on every system.
fn own_path(path: &str) -> PathBuf {
    PathBuf::from(if cfg!(windows) {
        path.trim().replace('/', "\\")
    } else {
        path.trim().to_owned()
    })
}

/// A path of `mapped_files` in parts, without what qBittorrent adds for its own use: `.!qB` on
/// an unfinished file and the `.unwanted` folder of files that are not downloaded.
fn now_named(path: &str) -> Vec<String> {
    let path = path.strip_suffix(INCOMPLETE_EXT).unwrap_or(path);
    path.split(['\\', '/'])
        .filter(|c| !c.is_empty() && *c != unwanted::FOLDER)
        .map(str::to_owned)
        .collect()
}

/// A path of `mapped_files` in the `.unwanted` folder beside the file's own place.
fn is_unwanted(path: &str) -> bool {
    path.split(['\\', '/']).rev().nth(1) == Some(unwanted::FOLDER)
}

/// The names its files have when qBittorrent's record names none (issue #44): it saved them under
/// the torrent's names as it reads them (`qb_names`). Where those are not the ones read here, the
/// disk says which: a file is taken under qBittorrent's name when it is there (what lies under the
/// one read here, no program but ours has made), and the folder of the torrent is the one with
/// more of them. Empty when nothing of it is told apart.
fn as_saved(
    meta: &Metainfo,
    torrent: &[u8],
    base: &Path,
    lies: &dyn Fn(&Path, u64) -> Lies,
) -> Vec<Option<Vec<String>>> {
    let Ok(qb) = QbNames::of(torrent) else {
        return Vec::new();
    };
    let others = qb.others(meta.files.iter().map(|f| (f.index, f.path.as_slice())));
    let mut roots = vec![meta.multi_file.then_some(meta.name.as_str())];
    if meta.multi_file && qb.root != meta.name && validate_component(&qb.root).is_ok() {
        roots.insert(0, Some(&qb.root));
    }
    if others.is_empty() && roots.len() == 1 {
        return Vec::new();
    }
    let mut best: (usize, Vec<Option<Vec<String>>>) = (0, Vec::new());
    for root in roots {
        let full = |path: &[String]| -> Vec<String> {
            root.map(str::to_owned).into_iter().chain(path.iter().cloned()).collect()
        };
        let at = |path: &[String], length: u64| {
            let lies = lies(&full(path).iter().fold(base.to_owned(), |p, c| p.join(c)), length);
            (lies, full(path))
        };
        let mut sum = 0;
        let mut names = vec![None; meta.files.last().map_or(0, |f| f.index + 1)];
        for f in meta.files.iter().filter(|f| f.length > 0) {
            let own = at(&f.path, f.length);
            let (lies, path) = match others.get(&f.index).map(|p| at(p, f.length)) {
                Some(other) if other.0 > Lies::Not => other,
                _ => own,
            };
            sum += lies as usize;
            names[f.index] = Some(path);
        }
        // An empty file goes with the others.
        for f in meta.files.iter().filter(|f| f.length == 0) {
            names[f.index] = Some(full(&f.path));
        }
        if sum > best.0 {
            best = (sum, names);
        }
    }
    best.1
}

type Placed = (ContentLayout, Option<String>, BTreeMap<usize, Vec<String>>);

/// Where the files are in the save path, said BoltTorrent's way: the layout, the name of the
/// torrent's own folder when it has one under another name (qBittorrent renamed it), and the
/// files whose path there is not the torrent's own.
fn place(meta: &Metainfo, mapped: &[Option<Vec<String>>]) -> anyhow::Result<Placed> {
    let root = meta.multi_file.then_some(meta.name.as_str());
    let now: Vec<(usize, &[String], Vec<String>)> = meta
        .files
        .iter()
        .map(|f| {
            let path = mapped.get(f.index).cloned().flatten().unwrap_or_else(|| {
                root.map(str::to_owned)
                    .into_iter()
                    .chain(f.path.iter().cloned())
                    .collect()
            });
            (f.index, f.path.as_slice(), path)
        })
        .collect();
    for (_, _, path) in &now {
        ensure!(!path.is_empty(), "One of its files has no name");
        for part in path {
            if validate_component(part).is_err() {
                bail!("One of its files is called \"{part}\", which Windows does not allow");
            }
        }
    }
    let differing = |strip: usize| -> BTreeMap<usize, Vec<String>> {
        now.iter()
            .filter(|(_, own, path)| path[strip..] != **own)
            .map(|(i, _, path)| (*i, path[strip..].to_vec()))
            .collect()
    };
    // Every file under one folder: which?
    let shared = now
        .first()
        .map(|(_, _, p)| p[0].clone())
        .filter(|top| now.iter().all(|(_, _, p)| p.len() > 1 && p[0] == *top));
    Ok(match (root, shared) {
        (Some(root), Some(top)) if top == root => (ContentLayout::Original, None, differing(1)),
        (None, None) if now.iter().all(|(_, _, p)| p.len() == 1) => {
            (ContentLayout::Original, None, differing(0))
        }
        // Its own folder under another name: it keeps that name, and goes with it once empty.
        (Some(_), Some(top)) => (ContentLayout::Original, Some(top), differing(1)),
        (None, Some(top)) => (ContentLayout::Subfolder, Some(top), differing(1)),
        (_, None) => (ContentLayout::NoSubfolder, None, differing(0)),
    })
}

/// The .torrent of `BT_backup` with the trackers and web seeds of the resume data: qBittorrent
/// keeps them apart. The `info` part stays byte for byte, and with it the hash.
fn with_sources(torrent: &[u8], resume: &Node) -> anyhow::Result<Vec<u8>> {
    let root = parse(torrent).context("qBittorrent's copy of the .torrent is damaged")?;
    let Node::Dict(entries) = &root else {
        bail!("qBittorrent's copy of the .torrent is damaged");
    };
    let mut parts: BTreeMap<Vec<u8>, Vec<u8>> = entries
        .iter()
        .map(|(k, _, raw)| (k.to_vec(), torrent[raw.clone()].to_vec()))
        .collect();
    let tiers: Vec<Vec<&[u8]>> = resume
        .list("trackers")
        .iter()
        .map(|t| match t {
            Node::List(urls) => urls.iter().filter_map(Node::raw).collect(),
            Node::Bytes(url) => vec![*url],
            _ => Vec::new(),
        })
        .filter(|t: &Vec<&[u8]>| !t.is_empty())
        .collect();
    if let Some(first) = tiers.first().and_then(|t| t.first()) {
        parts.insert(b"announce".to_vec(), string(first));
        parts.insert(
            b"announce-list".to_vec(),
            listed(tiers.iter().map(|t| listed(t.iter().map(|u| string(u))))),
        );
    }
    for key in ["url-list", "httpseeds"] {
        let urls: Vec<&[u8]> = resume.list(key).iter().filter_map(Node::raw).collect();
        if !urls.is_empty() {
            parts.insert(
                key.as_bytes().to_vec(),
                listed(urls.iter().map(|u| string(u))),
            );
        }
    }
    let mut out = vec![b'd'];
    for (key, raw) in parts {
        out.extend(string(&key));
        out.extend(raw);
    }
    out.push(b'e');
    Ok(out)
}

fn string(bytes: &[u8]) -> Vec<u8> {
    let mut out = format!("{}:", bytes.len()).into_bytes();
    out.extend_from_slice(bytes);
    out
}

fn listed(items: impl Iterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut out = vec![b'l'];
    items.for_each(|i| out.extend(i));
    out.push(b'e');
    out
}

// ---- bencode, with the place of each value -------------------------------------------------

enum Node<'a> {
    Int(i64),
    Bytes(&'a [u8]),
    List(Vec<Node<'a>>),
    Dict(Vec<(&'a [u8], Node<'a>, Range<usize>)>),
}

impl<'a> Node<'a> {
    fn get(&self, key: &str) -> Option<&Node<'a>> {
        match self {
            Node::Dict(d) => d
                .iter()
                .find(|(k, _, _)| *k == key.as_bytes())
                .map(|(_, v, _)| v),
            _ => None,
        }
    }

    fn raw(&self) -> Option<&'a [u8]> {
        match self {
            Node::Bytes(b) => Some(*b),
            _ => None,
        }
    }

    fn as_text(&self) -> Option<String> {
        self.raw().map(|b| String::from_utf8_lossy(b).into_owned())
    }

    fn int(&self) -> Option<i64> {
        match self {
            Node::Int(n) => Some(*n),
            _ => None,
        }
    }

    // Of a key.
    fn text(&self, key: &str) -> Option<String> {
        self.get(key)?.as_text()
    }
    fn number(&self, key: &str) -> Option<i64> {
        self.get(key)?.int()
    }
    fn list(&self, key: &str) -> &[Node<'a>] {
        match self.get(key) {
            Some(Node::List(l)) => l,
            _ => &[],
        }
    }
}

fn parse(d: &[u8]) -> Option<Node<'_>> {
    let mut pos = 0;
    node(d, &mut pos, 0)
}

fn node<'a>(d: &'a [u8], pos: &mut usize, depth: usize) -> Option<Node<'a>> {
    if depth > 64 {
        return None;
    }
    match *d.get(*pos)? {
        b'i' => {
            let end = *pos + d[*pos..].iter().take(24).position(|&c| c == b'e')?;
            let n = std::str::from_utf8(&d[*pos + 1..end]).ok()?.parse().ok()?;
            *pos = end + 1;
            Some(Node::Int(n))
        }
        b'l' => {
            *pos += 1;
            let mut list = Vec::new();
            while *d.get(*pos)? != b'e' {
                list.push(node(d, pos, depth + 1)?);
            }
            *pos += 1;
            Some(Node::List(list))
        }
        b'd' => {
            *pos += 1;
            let mut dict = Vec::new();
            while *d.get(*pos)? != b'e' {
                let key = node(d, pos, depth + 1)?.raw()?;
                let from = *pos;
                let value = node(d, pos, depth + 1)?;
                dict.push((key, value, from..*pos));
            }
            *pos += 1;
            Some(Node::Dict(dict))
        }
        b'0'..=b'9' => {
            let colon = *pos + d[*pos..].iter().take(20).position(|&c| c == b':')?;
            let len: usize = std::str::from_utf8(&d[*pos..colon]).ok()?.parse().ok()?;
            let end = (colon + 1).checked_add(len)?;
            let bytes = d.get(colon + 1..end)?;
            *pos = end;
            Some(Node::Bytes(bytes))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
