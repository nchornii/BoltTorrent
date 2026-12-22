//! Torrents taken over from qBittorrent on the same computer: what its `BT_backup` folder keeps
//! about each one, read into the request that adds it to Intake where its files are.
//!
//! qBittorrent 4.4 to 5.x keeps two files per torrent (`bencoderesumedatastorage.cpp`):
//! `<hash>.torrent` with the metadata but without trackers, and `<hash>.fastresume` with
//! libtorrent's resume data (folder, trackers, priorities, renamed files, counters, dates) and
//! qBittorrent's own keys (`qBt-…`). Nothing is ever written there, and no file is moved: the
//! download goes on from the same folder, checked again unless qBittorrent had every piece.

use std::{
    collections::BTreeMap,
    ops::Range,
    path::{Path, PathBuf},
};

use anyhow::{Context, bail, ensure};

use crate::{
    adding::{AddOptions, Carried, ContentLayout, StopCondition},
    disk::INCOMPLETE_EXT,
    engine::{AddRequest, Source},
    preflight::{Metainfo, validate_component},
    share::{LimitChoice, SeedLimits, ShareAction},
    store::Kind,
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
    path: PathBuf,
    offset: u64,
    length: u64,
    /// Chosen in qBittorrent.
    wanted: bool,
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

    /// qBittorrent's map of the pieces it has, kept only as far as the disk agrees: every file
    /// a piece of the map lies in must be there (by its name or with `.!qB`) and long enough
    /// for it. A file it does not download that is not there takes its pieces out of the map;
    /// one it downloads, the whole map: a drive not connected, a folder moved by hand. Then the
    /// first check reads everything, as before. Nothing is written.
    fn look_at_pieces(&mut self) {
        let Some(carried) = self.request.opts.carried.as_deref_mut() else {
            return;
        };
        let Some(map) = carried.have.as_deref_mut() else {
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
fn agrees(map: &mut [u8], spans: &[Span], piece_length: u64, pieces: u32) -> bool {
    if piece_length == 0 || map.len() != (pieces as usize).div_ceil(8) {
        return false;
    }
    for span in spans.iter().filter(|s| s.length > 0) {
        let end = span.offset.saturating_add(span.length);
        let (first, last) = (span.offset / piece_length, (end - 1) / piece_length);
        if last >= u64::from(pieces) {
            return false;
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
        if len.is_some_and(|len| len >= needed && len <= span.length) {
            continue;
        }
        if span.wanted {
            return false;
        }
        for p in first..=last {
            map[(p / 8) as usize] &= !(0x80 >> (p % 8));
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
    let mut found = take(&resume, &torrent, global)?;
    found.look_at_pieces();
    Ok(found)
}

/// The same from the bytes of the two files.
fn take(resume: &[u8], torrent: &[u8], global: GlobalLimits) -> anyhow::Result<Found> {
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
    let mapped: Vec<Option<Vec<String>>> = r
        .list("mapped_files")
        .iter()
        .map(|n| n.as_text().filter(|t| !t.is_empty()).map(|t| now_named(&t)))
        .collect();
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
        finished_unix: complete
            .then(|| date("completed_time").or(added_unix))
            .flatten(),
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
        // A v2-only torrent has pieces of every file apart: not this map.
        have: map.filter(|_| !meta.v2_only),
        // qBittorrent names unfinished files `.!qB`: they are found by that name here, and take
        // the chosen ending once the download is in its session (`engine/endings.rs`).
        incomplete_suffix: None,
        suffixes_before: Vec::new(),
    };
    let on_disk = |f: &crate::engine::PreviewFile| {
        let path = carried.renames.get(&f.index).unwrap_or(&f.path);
        path.iter().fold(content.clone(), |p, c| p.join(c))
    };
    let files = meta
        .files
        .iter()
        .filter(|f| complete && priority(f.index) > 0)
        .map(|f| (on_disk(f), f.length))
        .collect();
    let offsets = file_offsets(&torrent);
    let spans = meta
        .files
        .iter()
        .map(|f| {
            Some(Span {
                path: on_disk(f),
                offset: *offsets.as_ref()?.get(f.index)?,
                length: f.length,
                wanted: priority(f.index) > 0,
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
        .filter(|c| !c.is_empty() && *c != ".unwanted")
        .map(str::to_owned)
        .collect()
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
mod tests {
    use super::*;

    const HASH_LEN: usize = 20;
    const FOLDER: &str = if cfg!(windows) { "D:/Torrents" } else { "/Volumes/Data/Torrents" };

    fn text(s: &str) -> Vec<u8> {
        string(s.as_bytes())
    }

    fn dict(items: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let sorted: BTreeMap<&str, &Vec<u8>> = items.iter().map(|(k, v)| (*k, v)).collect();
        let mut out = vec![b'd'];
        for (k, v) in sorted {
            out.extend(text(k));
            out.extend(v);
        }
        out.push(b'e');
        out
    }

    fn num(n: i64) -> Vec<u8> {
        format!("i{n}e").into_bytes()
    }

    /// A folder "Show" with `a.mkv`, `subs\a.srt` and `readme.txt`, two pieces.
    fn folder_torrent() -> Vec<u8> {
        let file = |path: &[&str], len: i64| {
            dict(&[
                ("length", num(len)),
                ("path", listed(path.iter().map(|p| text(p)))),
            ])
        };
        let info = dict(&[
            (
                "files",
                listed(
                    [
                        file(&["a.mkv"], 30_000),
                        file(&["subs", "a.srt"], 1_000),
                        file(&["readme.txt"], 500),
                    ]
                    .into_iter(),
                ),
            ),
            ("name", text("Show")),
            ("piece length", num(16_384)),
            ("pieces", string(&[7; 2 * HASH_LEN])),
        ]);
        dict(&[("comment", text("hi")), ("info", info)])
    }

    fn resume(extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut all = vec![
            ("save_path", text(FOLDER)),
            ("qBt-savePath", text(FOLDER)),
            ("paused", num(0)),
            ("auto_managed", num(1)),
            ("pieces", string(&[1, 1])),
            ("added_time", num(1_700_000_000)),
            ("completed_time", num(1_700_100_000)),
            ("total_uploaded", num(5_000)),
        ];
        for (k, v) in extra {
            all.retain(|(have, _)| have != k);
            all.push((k, v.clone()));
        }
        dict(&all)
    }

    fn found(extra: &[(&str, Vec<u8>)]) -> Found {
        take(&resume(extra), &folder_torrent(), GlobalLimits::default()).unwrap()
    }

    fn carried(f: &Found) -> &Carried {
        f.request.opts.carried.as_deref().unwrap()
    }

    fn one_file(count: usize) -> Vec<u8> {
        let info = dict(&[
            ("length", num((count * 16_384 - 7) as i64)),
            ("name", text("film.mkv")),
            ("piece length", num(16_384)),
            ("pieces", string(&vec![7; count * HASH_LEN])),
        ]);
        dict(&[("info", info)])
    }

    #[test]
    fn both_piece_maps_use_the_piece_count_of_the_torrent() {
        let check = |count, pieces: &[u8], complete| {
            let r = resume(&[("pieces", string(pieces)), ("qBt-seedStatus", num(1))]);
            let f = take(&r, &one_file(count), GlobalLimits::default()).unwrap();
            assert_eq!(f.request.opts.skip_check, complete, "{count} pieces: {pieces:x?}");
            assert_eq!(carried(&f).finished_unix.is_some(), complete);
            assert_eq!(f.files.len(), usize::from(complete));
        };
        check(1, &[1], true);
        check(1, &[0x80], true);
        check(1, &[2], false); // verified flag alone is not "have"
        check(1, &[0], false);
        check(3, &[1, 3, 1], true);
        check(3, &[1, 2, 1], false);
        check(8, &[0xff], true);
        check(8, &[0x7f], false);
        check(13, &[0xff, 0xf8], true);
        check(13, &[0xff, 0xfb], true); // ignore unused low bits
        check(13, &[0xfd, 0xff], false);
        check(13, &[0xff, 0xf7], false);
        check(13, &[0xff], false);
        check(13, &[0xff; 3], false);
        check(13, &[1; 14], false);
    }

    #[test]
    fn both_layouts_give_the_map_of_a_bitv() {
        let map = |version: Option<i64>, count, pieces: &[u8]| {
            let mut keys = vec![("pieces", string(pieces))];
            keys.extend(version.map(|v| ("file-version", num(v))));
            let r = resume(&keys);
            pieces_had(&parse(&r).unwrap(), count).0.map(Vec::from)
        };
        // One byte a piece: bit 0 is "have", bit 1 "verified" alone is not.
        assert_eq!(map(Some(1), 3, &[1, 2, 3]), Some(vec![0xa0]));
        assert_eq!(map(None, 10, &[1; 10]), Some(vec![0xff, 0xc0]));
        // Packed: as it is, without the bits past the last piece.
        assert_eq!(map(Some(2), 13, &[0xf7, 0xb7]), Some(vec![0xf7, 0xb0]));
        assert_eq!(map(None, 16, &[0x0f, 0x01]), Some(vec![0x0f, 0x01]));
        assert_eq!(map(None, 1, &[0x80]), Some(vec![0x80]));
        assert_eq!(map(None, 1, &[0x40]), Some(vec![0]));
        // Of another length or version: none, and the files are checked.
        assert_eq!(map(Some(2), 13, &[0xff; 13]), None);
        assert_eq!(map(Some(1), 13, &[0xff; 2]), None);
        assert_eq!(map(Some(3), 13, &[0xff; 2]), None);
        assert_eq!(map(None, 13, &[0xff; 3]), None);
        assert_eq!(map(None, 0, &[]), None);
    }

    const SHOW: &[u8] = include_bytes!("../tests/data/qb_import/show.torrent");
    const COMPLETE: &[u8] = include_bytes!("../tests/data/qb_import/complete.fastresume");
    const PARTIAL: &[u8] = include_bytes!("../tests/data/qb_import/partial.fastresume");

    /// Resume data libtorrent wrote, with `keys` put in place of its own.
    fn changed(raw: &[u8], keys: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let Some(Node::Dict(entries)) = parse(raw) else {
            panic!("not a dictionary");
        };
        let mut all: BTreeMap<Vec<u8>, Vec<u8>> = entries
            .iter()
            .map(|(k, _, r)| (k.to_vec(), raw[r.clone()].to_vec()))
            .collect();
        for (k, v) in keys {
            all.insert(k.as_bytes().to_vec(), v.clone());
        }
        let mut out = vec![b'd'];
        for (k, v) in all {
            out.extend(string(&k));
            out.extend(v);
        }
        out.push(b'e');
        out
    }

    /// Real resume data of libtorrent 2 (`tests/data/qb_import`): 13 pieces, the map packed.
    #[test]
    fn resume_data_of_libtorrent_2_brings_its_map() {
        let take_real = |raw: &[u8]| {
            let r = changed(raw, &[("save_path", text(FOLDER))]);
            take(&r, SHOW, GlobalLimits::default()).unwrap()
        };
        let complete = take_real(COMPLETE);
        assert!(complete.request.opts.skip_check);
        assert_eq!(carried(&complete).have.as_deref(), Some(&[0xff, 0xf8][..]));
        assert!(carried(&complete).finished_unix.is_some());
        assert_eq!(complete.files.len(), 2);
        let partial = take_real(PARTIAL);
        assert!(!partial.request.opts.skip_check);
        assert_eq!(carried(&partial).have.as_deref(), Some(&[0xf7, 0xb0][..]));
        assert_eq!(carried(&partial).finished_unix, None);
        assert!(partial.files.is_empty());
        assert!(partial.request.start_paused, "stopped there, stopped here");
        // The places of the files among the pieces.
        let spans: Vec<(u64, u64)> = partial.spans.iter().map(|s| (s.offset, s.length)).collect();
        assert_eq!(spans, [(0, 200_000), (200_000, 10_000)]);
    }

    /// The map comes over only as far as the files on the disk can hold it: a file it downloads
    /// that is not there, or too short or too long for the pieces the map has of it, leaves the
    /// whole map behind; one it does not download takes only its own pieces out.
    #[test]
    fn the_map_comes_over_only_where_the_files_are() {
        let case = |raw: &[u8], keys: &[(&str, Vec<u8>)], files: &[(&str, u64)]| {
            let tmp = tempfile::tempdir().unwrap();
            let backup = tmp.path().join("BT_backup");
            let show = tmp.path().join("Show");
            std::fs::create_dir_all(&backup).unwrap();
            std::fs::create_dir_all(&show).unwrap();
            for (name, len) in files {
                let file = std::fs::File::create(show.join(name)).unwrap();
                file.set_len(*len).unwrap();
            }
            let folder = tmp.path().to_string_lossy().replace('\\', "/");
            let mut keys = keys.to_vec();
            keys.push(("save_path", text(&folder)));
            let hash = info_hash(SHOW).unwrap();
            std::fs::write(backup.join(format!("{hash}.torrent")), SHOW).unwrap();
            std::fs::write(backup.join(format!("{hash}.fastresume")), changed(raw, &keys)).unwrap();
            let found = read(&backup, &hash, GlobalLimits::default()).unwrap();
            let have = carried(&found).have.as_deref().map(<[u8]>::to_vec);
            // Looked at while the files are there.
            let lost = found.files_lost();
            (have, Seen { found, lost })
        };
        struct Seen {
            found: Found,
            lost: bool,
        }
        let partial = Some(vec![0xf7, 0xb0]);
        // Partial: b.txt holds none of its pieces, so it need not be there.
        assert_eq!(case(PARTIAL, &[], &[("a.bin", 200_000)]).0, partial);
        assert_eq!(case(PARTIAL, &[], &[("a.bin.!qB", 200_000)]).0, partial, "unfinished");
        assert_eq!(case(PARTIAL, &[], &[]).0, None, "a.bin is not there");
        assert_eq!(case(PARTIAL, &[], &[("a.bin", 11 * 16_384)]).0, None, "too short");
        assert_eq!(case(PARTIAL, &[], &[("a.bin", 200_001)]).0, None, "too long");
        // Complete.
        let both = [("a.bin", 200_000), ("b.txt", 10_000)];
        let (have, seen) = case(COMPLETE, &[], &both);
        assert_eq!(have, Some(vec![0xff, 0xf8]));
        assert!(seen.found.request.opts.skip_check && !seen.lost);
        let (have, seen) = case(COMPLETE, &[], &both[..1]);
        assert_eq!(have, None, "b.txt is chosen and not there");
        assert!(seen.lost);
        // b.txt not chosen there and not here: its piece, shared with a.bin, is fetched again.
        let priorities = ("file_priority", listed([num(4), num(0)].into_iter()));
        let (have, seen) = case(COMPLETE, &[priorities], &both[..1]);
        assert_eq!(have, Some(vec![0xff, 0xf0]));
        assert_eq!(seen.found.request.only_files.as_deref(), Some(&[0][..]));
        assert!(!seen.lost);
        // A damaged map is no map.
        let short = ("pieces", string(&[0xff]));
        let (have, seen) = case(COMPLETE, &[short], &both);
        assert_eq!(have, None);
        assert!(!seen.found.request.opts.skip_check);
        // One without a piece saves no reading.
        let none = ("pieces", string(&[0, 0]));
        assert_eq!(case(PARTIAL, &[none], &both).0, None);
    }

    #[test]
    fn a_bad_map_cannot_fall_back_to_seed_status() {
        for pieces in [string(&[]), num(1), listed([num(1)].into_iter())] {
            let f = found(&[("pieces", pieces), ("qBt-seedStatus", num(1))]);
            assert!(!f.request.opts.skip_check);
        }
        for status in [0, 1] {
            let r = dict(&[("save_path", text(FOLDER)), ("qBt-seedStatus", num(status))]);
            let f = take(&r, &folder_torrent(), GlobalLimits::default()).unwrap();
            assert_eq!(f.request.opts.skip_check, status == 1);
        }
    }

    #[test]
    fn an_explicit_resume_version_disambiguates_a_single_piece() {
        for (version, byte, complete) in [
            (1, 1, true),
            (2, 0x80, true),
            (1, 0x80, false),
            (2, 1, false),
            (3, 0xff, false),
        ] {
            let r = resume(&[("file-version", num(version)), ("pieces", string(&[byte]))]);
            let f = take(&r, &one_file(1), GlobalLimits::default()).unwrap();
            assert_eq!(f.request.opts.skip_check, complete);
        }
        let short = found(&[("file-version", num(1)), ("pieces", string(&[0xff]))]);
        assert!(!short.request.opts.skip_check, "a truncated v1 map is not a packed map");
        let long = found(&[("file-version", num(2)), ("pieces", string(&[1, 1]))]);
        assert!(!long.request.opts.skip_check, "an oversized v2 map is not a v1 map");
    }

    #[test]
    fn a_packed_resume_checks_the_files_before_skipping_the_full_check() {
        let tmp = tempfile::tempdir().unwrap();
        let backup = tmp.path().join("BT_backup");
        std::fs::create_dir(&backup).unwrap();
        let folder = tmp.path().to_string_lossy().replace('\\', "/");
        let torrent = one_file(13);
        let hash = info_hash(&torrent).unwrap();
        let resume = resume(&[
            ("file-format", text("libtorrent resume file")),
            ("file-version", num(2)),
            ("pieces", string(&[0xff, 0xf8])),
            ("save_path", text(&folder)),
            ("qBt-savePath", text(&folder)),
        ]);
        std::fs::write(backup.join(format!("{hash}.torrent")), torrent).unwrap();
        std::fs::write(backup.join(format!("{hash}.fastresume")), resume).unwrap();
        let f = read(&backup, &hash, GlobalLimits::default()).unwrap();
        assert!(f.request.opts.skip_check && f.files_lost());
        let file = std::fs::File::create(tmp.path().join("film.mkv")).unwrap();
        file.set_len(13 * 16_384).unwrap();
        assert!(f.files_lost());
        file.set_len(13 * 16_384 - 7).unwrap();
        assert!(!f.files_lost());
        assert_eq!(carried(&f).finished_unix, Some(1_700_100_000));
        assert!(carried(&f).final_folder.is_none());
    }

    #[cfg(not(windows))]
    #[test]
    fn a_folder_of_a_mac_is_taken_as_it_is() {
        let f = found(&[
            ("save_path", text("/Volumes/Data/Torrents")),
            ("qBt-savePath", text("/Volumes/Data/Torrents")),
            ("mapped_files", listed([text("Show/a.mkv"), text("Show/subs/b.srt")].into_iter())),
        ]);
        assert_eq!(f.request.folder, PathBuf::from("/Volumes/Data/Torrents"));
        assert_eq!(carried(&f).renames.len(), 1);
        let portable = take(
            &resume(&[("save_path", text("Torrents"))]),
            &folder_torrent(),
            GlobalLimits::default(),
        );
        assert!(portable.is_err(), "a folder relative to qBittorrent");
    }

    #[test]
    fn trackers_go_back_into_the_torrent_and_the_hash_stays() {
        let before = Metainfo::parse(&folder_torrent()).unwrap();
        let f = found(&[
            (
                "trackers",
                listed(
                    [
                        listed([text("https://one/ann"), text("https://two/ann")].into_iter()),
                        listed([text("udp://three:80")].into_iter()),
                    ]
                    .into_iter(),
                ),
            ),
            ("url-list", listed([text("https://seed/files/")].into_iter())),
        ]);
        let after = Metainfo::parse(&f.torrent).unwrap();
        assert_eq!(after.info_hash, before.info_hash);
        assert_eq!(
            after.trackers,
            [
                ("https://one/ann".to_owned(), 0),
                ("https://two/ann".to_owned(), 0),
                ("udp://three:80".to_owned(), 1)
            ]
        );
        assert_eq!(after.web_seed_urls, ["https://seed/files/"]);
        assert_eq!(after.comment.as_deref(), Some("hi"));
    }

    #[cfg(windows)]
    #[test]
    fn a_finished_torrent_goes_on_where_it_is() {
        let f = found(&[
            ("qBt-name", text("Мой сериал")),
            ("qBt-category", text("Films")),
            ("qBt-tags", listed([text("hd"), text("дом")].into_iter())),
            ("seeding_time", num(3_600)),
            ("upload_rate_limit", num(10_240)),
            ("download_rate_limit", num(-1)),
        ]);
        assert_eq!(f.name, "Мой сериал");
        assert_eq!(f.category.as_deref(), Some("Films"));
        let r = &f.request;
        assert_eq!(r.folder, Path::new("D:\\Torrents"));
        assert_eq!(f.content(), Path::new("D:\\Torrents\\Show"));
        assert_eq!(
            f.files[0],
            (PathBuf::from("D:\\Torrents\\Show\\a.mkv"), 30_000),
            "its files are looked for in its own folder"
        );
        assert_eq!(r.opts.layout, Some(ContentLayout::Original));
        assert!(r.opts.skip_check && !r.start_paused && r.only_files.is_none());
        let c = carried(&f);
        assert!(c.renames.is_empty());
        assert_eq!(c.tags, ["hd", "дом"]);
        assert_eq!((c.uploaded_total, c.seeding_secs), (5_000, 3_600));
        assert_eq!(c.added_unix, Some(1_700_000_000));
        assert_eq!(c.finished_unix, Some(1_700_100_000));
        assert_eq!((c.up_limit_kib, c.down_limit_kib), (Some(10), None));
        assert!(!c.forced);
    }

    #[cfg(windows)]
    #[test]
    fn an_unfinished_one_is_checked_and_moves_on_when_done() {
        let f = found(&[
            ("pieces", string(&[1, 0])),
            ("save_path", text("E:\\Incomplete")),
            ("file_priority", listed([num(7), num(0), num(1)].into_iter())),
            ("paused", num(1)),
            ("auto_managed", num(0)),
            (
                "mapped_files",
                listed(
                    [
                        text("Show\\a.mkv.!qB"),
                        text("Show\\.unwanted\\subs\\a.srt"),
                        text(""),
                    ]
                    .into_iter(),
                ),
            ),
        ]);
        let r = &f.request;
        assert!(!r.opts.skip_check && r.start_paused);
        assert_eq!(r.folder, Path::new("E:\\Incomplete"));
        assert_eq!(r.only_files.as_deref(), Some(&[0, 2][..]));
        let c = carried(&f);
        assert!(c.renames.is_empty(), "qBittorrent's own marks are no renames: {:?}", c.renames);
        assert_eq!(c.high_files, [0]);
        assert_eq!(c.final_folder.as_deref(), Some(Path::new("D:\\Torrents")));
        assert_eq!(c.finished_unix, None);
    }

    #[cfg(windows)]
    #[test]
    fn layouts_and_renamed_files_are_found_again() {
        let mapped = |names: &[&str]| ("mapped_files", listed(names.iter().map(|n| text(n))));
        // "Don't create subfolder".
        let f = found(&[mapped(&["a.mkv", "subs\\a.srt", "readme.txt"])]);
        assert_eq!(f.request.folder, Path::new("D:\\Torrents"));
        assert_eq!(f.request.opts.layout, Some(ContentLayout::NoSubfolder));
        assert!(carried(&f).renames.is_empty());
        // The folder renamed, and one file in it.
        let f = found(&[mapped(&["Serial/S01E01.mkv", "Serial/subs/a.srt", "Serial/readme.txt"])]);
        assert_eq!(f.request.folder, Path::new("D:\\Torrents"));
        assert_eq!(f.request.opts.layout, Some(ContentLayout::Original));
        assert_eq!(f.request.opts.folder_name.as_deref(), Some("Serial"));
        assert_eq!(f.files[0].0, Path::new("D:\\Torrents\\Serial\\S01E01.mkv"));
        assert_eq!(
            carried(&f).renames,
            BTreeMap::from([(0, vec!["S01E01.mkv".to_owned()])])
        );
        // A path that climbs out, and a name Windows refuses.
        for bad in ["..\\a.mkv", "Show\\a?.mkv"] {
            let r = resume(&[mapped(&[bad])]);
            assert!(take(&r, &folder_torrent(), GlobalLimits::default()).is_err(), "{bad}");
        }
    }

    #[test]
    fn limits_keep_their_meaning() {
        let ini = "[BitTorrent]\r\nSession\\GlobalMaxRatio=1.5\r\nSession\\GlobalMaxSeedingMinutes=-1\r\n";
        let global = GlobalLimits::from_ini(ini);
        assert_eq!((global.ratio, global.seed_mins), (Some(1.5), None));
        let of = |extra: &[(&str, Vec<u8>)]| {
            let f = take(&resume(extra), &folder_torrent(), global).unwrap();
            carried(&f).limits
        };
        // Follows qBittorrent's global ones, not ours.
        let l = of(&[("qBt-ratioLimit", num(-2000)), ("qBt-seedingTimeLimit", num(-2))]);
        assert_eq!((l.ratio, l.seed_time_mins), (LimitChoice::Own(1.5), LimitChoice::Unlimited));
        let l = of(&[("qBt-ratioLimit", num(-1000)), ("qBt-seedingTimeLimit", num(90))]);
        assert_eq!((l.ratio, l.seed_time_mins), (LimitChoice::Unlimited, LimitChoice::Own(90)));
        let l = of(&[
            ("qBt-ratioLimit", num(750)),
            ("qBt-shareLimitAction", text("RemoveWithContent")),
        ]);
        assert_eq!((l.ratio, l.action), (LimitChoice::Own(0.75), Some(ShareAction::Stop)));
    }

    /// Issue #27: "Default" limits follow the category where it has values of its own; the
    /// rest keep qBittorrent's global values, and the torrent's own stay its own.
    #[test]
    fn default_limits_follow_the_category_that_has_them() {
        use crate::share::CategoryShare;
        let ini = "[BitTorrent]\r\nSession\\GlobalMaxRatio=1.5\r\nSession\\GlobalMaxSeedingMinutes=600\r\n";
        let global = GlobalLimits::from_ini(ini);
        let serials = CategoryShare {
            ratio: LimitChoice::Own(3.0),
            action: Some(ShareAction::SuperSeed),
            ..CategoryShare::default()
        };
        let mut f = take(&resume(&[]), &folder_torrent(), global).unwrap();
        f.follow_category(&serials);
        let l = carried(&f).limits;
        assert_eq!(
            (l.ratio, l.seed_time_mins, l.action),
            (LimitChoice::Global, LimitChoice::Own(600), None)
        );
        let own = [
            ("qBt-ratioLimit", num(500)),
            ("qBt-shareLimitAction", text("Stop")),
        ];
        let mut f = take(&resume(&own), &folder_torrent(), global).unwrap();
        f.follow_category(&serials);
        let l = carried(&f).limits;
        assert_eq!((l.ratio, l.action), (LimitChoice::Own(0.5), Some(ShareAction::Stop)));
        // A category that follows the global settings changes nothing.
        let mut f = take(&resume(&[]), &folder_torrent(), global).unwrap();
        f.follow_category(&CategoryShare::default());
        let l = carried(&f).limits;
        assert_eq!((l.ratio, l.action), (LimitChoice::Own(1.5), Some(ShareAction::Stop)));
    }

    #[test]
    fn automatic_management_is_an_empty_save_path() {
        assert!(!found(&[]).auto_tmm);
        assert!(found(&[("qBt-savePath", text(""))]).auto_tmm);
        assert_eq!(found(&[("qBt-savePath", text(""))]).request.opts.auto_tmm, Some(false));
        assert_eq!(found(&[]).request.opts.category.as_deref(), Some(""));
    }

    /// The owner's `categories.json` of issue #27, and what qBittorrent 5.x can write besides.
    #[test]
    fn categories_of_qbittorrent_come_over_with_their_options() {
        use crate::category::DownloadPath;
        use serde_json::json;
        let tmp = Path::new(if cfg!(windows) { "C:\\tmp" } else { "/tmp" });
        let c = category(
            "serials",
            &json!({"save_path": "F:/serials", "ratio_limit": 3, "share_limit_action": "EnableSuperSeeding",
                    "seeding_time_limit": -2, "download_path": null}),
            None,
        );
        assert_eq!(c.rules.share.ratio, LimitChoice::Own(3.0));
        assert_eq!(c.rules.share.seed_time_mins, LimitChoice::Global);
        assert_eq!(c.rules.share.action, Some(ShareAction::SuperSeed));
        assert_eq!(c.rules.download_path, DownloadPath::Global);
        assert!(!c.removal_stopped && !c.download_path_lost);
        if cfg!(windows) {
            assert_eq!(c.folder.as_deref(), Some(Path::new("F:\\serials")));
        }
        let c = category(
            "films",
            &json!({"ratio_limit": -2, "share_limit_action": "RemoveWithContent",
                    "share_limits_mode": "MatchAll", "inactive_seeding_time_limit": 30,
                    "seeding_time_limit": -1, "download_path": false}),
            None,
        );
        assert_eq!(c.rules.share.ratio, LimitChoice::Global);
        assert_eq!(c.rules.share.action, Some(ShareAction::Stop), "never removes");
        assert!(c.removal_stopped);
        assert_eq!(c.rules.share.match_all, Some(true));
        assert_eq!(c.rules.share.inactive_mins, LimitChoice::Own(30));
        assert_eq!(c.rules.share.seed_time_mins, LimitChoice::Unlimited);
        assert_eq!(c.rules.download_path, DownloadPath::Off);
        // A download path relative to qBittorrent's: in ours, or lost without one.
        let c = category("x", &json!({"download_path": "temp"}), Some(tmp));
        assert_eq!(c.rules.download_path, DownloadPath::Folder(tmp.join("temp")));
        let c = category("x", &json!({"download_path": true}), Some(tmp));
        assert_eq!(c.rules.download_path, DownloadPath::Folder(tmp.join("x")));
        let c = category("x", &json!({"download_path": "temp"}), None);
        assert!(c.download_path_lost);
        assert_eq!(c.rules.download_path, DownloadPath::Global);
        let old = category("Old", &json!({"save_path": "Films"}), None);
        assert_eq!(old, QbCategory::default(), "relative folder: none");
    }

    #[test]
    fn damage_is_said_and_never_panics() {
        let (r, t) = (resume(&[]), folder_torrent());
        for cut in 0..r.len() {
            let _ = take(&r[..cut], &t, GlobalLimits::default());
        }
        for cut in 0..t.len() {
            assert!(take(&r, &t[..cut], GlobalLimits::default()).is_err());
        }
        let r = resume(&[("save_path", text("Downloads"))]);
        let why = format!("{:#}", take(&r, &t, GlobalLimits::default()).unwrap_err());
        assert!(why.contains("portable"), "{why}");
    }

    #[test]
    fn the_list_follows_the_queue() {
        let dir = tempfile::tempdir().unwrap();
        let hash = |c: char| c.to_string().repeat(40);
        for c in ['a', 'b', 'c'] {
            std::fs::write(dir.path().join(format!("{}.fastresume", hash(c))), b"").unwrap();
        }
        std::fs::write(dir.path().join("x.fastresume"), b"").unwrap();
        std::fs::write(dir.path().join("queue"), format!("{}\n{}\n", hash('c'), hash('b'))).unwrap();
        assert_eq!(list(dir.path()).unwrap(), [hash('c'), hash('b'), hash('a')]);
        let why = read(dir.path(), &hash('a'), GlobalLimits::default()).unwrap_err();
        assert!(format!("{why:#}").contains("magnet"), "{why:#}");
    }

    /// A torrent's folder renamed by hand (issue #14): the one folder beside it that holds all
    /// its files with their sizes is offered; none when a size differs, a file is not there or
    /// two folders would do.
    #[test]
    fn the_one_folder_beside_with_all_its_files_is_offered() {
        let tmp = tempfile::tempdir().unwrap();
        let content = tmp.path().join("Show");
        let files = vec![(content.join("a.mkv"), 3), (content.join("subs").join("a.srt"), 2)];
        let put = |dir: &str, a: &[u8], srt: Option<&[u8]>| {
            let d = tmp.path().join(dir);
            std::fs::create_dir_all(d.join("subs")).unwrap();
            std::fs::write(d.join("a.mkv"), a).unwrap();
            if let Some(srt) = srt {
                std::fs::write(d.join("subs").join("a.srt"), srt).unwrap();
            }
        };
        assert_eq!(beside(&content, &files), None, "nothing there");
        put("Show (other size)", b"abcd", Some(b"xy"));
        put("Show (a file short)", b"abc", None);
        std::fs::write(tmp.path().join("a.mkv"), b"abc").unwrap();
        assert_eq!(beside(&content, &files), None);
        put("Show - renamed", b"abc", Some(b"xy"));
        assert_eq!(beside(&content, &files), Some(tmp.path().join("Show - renamed")));
        put("Show copy", b"abc", Some(b"xy"));
        assert_eq!(beside(&content, &files), None, "two would do: no guess");
        assert_eq!(beside(&content, &[]), None, "nothing to look for");
    }
}
