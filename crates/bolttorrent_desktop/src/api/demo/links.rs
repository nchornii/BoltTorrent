//! `--scenario links`: files from http(s) links (issue #46) in every state they have, beside a few
//! torrents, and what the demo says of a link to a file in the add dialog.

use super::{ContentHint, DirectLook, DirectRetry, DirectRow, GB, Kind, MB, MockFile, MockTorrent, Preview, PreviewFile, Seed, State, StateName};

struct File {
    name: &'static str,
    host: &'static str,
    bytes: f64,
    /// Of it, here.
    share: f64,
    state: StateName,
    content: ContentHint,
    down: f64,
}

const FOLDER: &str = "D:\\Downloads";

fn files() -> Vec<File> {
    use ContentHint::*;
    let of = |name, host, bytes, share, state, content, down| File { name, host, bytes, share, state, content, down };
    vec![
        of("ubuntu-26.04-desktop-amd64.iso", "releases.example.org", 6.2 * GB, 0.41, StateName::Downloading, Disk, 14.2 * MB),
        of("blender-5.1-windows-x64.msi", "download.example.com", 412. * MB, 0.63, StateName::Downloading, App, 0.),
        of("backup-2026-12-20.tar.zst", "files.example.net", 0., 0., StateName::Downloading, Archive, 3.1 * MB),
        of("lecture-07-signals.mp4", "media.example.edu", 1.4 * GB, 0., StateName::Queued, Video, 0.),
        of("field-guide-to-birds.pdf", "library.example.org", 88. * MB, 1., StateName::Done, Book, 0.),
        of("old-drivers.zip", "archive.example.com", 210. * MB, 0.12, StateName::Error, Archive, 0.),
        of("maps-europe.7z", "tiles.example.org", 9.8 * GB, 0.27, StateName::Paused, Archive, 0.),
    ]
}

/// The rows of `files`, before the torrents.
pub(super) fn set(st: &mut State) {
    let mut rows = Vec::new();
    for f in files() {
        let seed = Seed {
            state: Some(f.state),
            down: (f.down > 0.).then_some(f.down),
            folder: FOLDER.to_owned(),
            ..Seed::new(f.name, Kind::Intake, f.bytes.max(1.), f.content, f.share)
        };
        let now = crate::model::unix_now();
        let mut m = super::make_torrent(&mut st.r, &mut st.hash_n, &seed, now);
        become_file(&mut m, f.name, f.host, f.bytes as u64);
        let t = &mut m.t;
        t.progress_bytes = (f.bytes * f.share) as u64;
        if f.bytes == 0. {
            t.progress_bytes = (734. * MB) as u64;
        }
        t.downloaded_bytes = t.progress_bytes;
        t.finished = f.state == StateName::Done;
        t.finished_unix = t.finished.then(|| now - 1500);
        t.error = (f.state == StateName::Error)
            .then(|| "The server has no such file any more (HTTP 404)".to_owned());
        if let Some(d) = &mut t.direct {
            d.resumes = f.name != "maps-europe.7z";
            if f.name.starts_with("blender") {
                d.retry = Some(DirectRetry { in_secs: 18, tries: 3, why: "The connection ended before the file did".to_owned() });
            }
        }
        rows.push(m);
    }
    st.torrents.splice(0..0, rows);
}

/// Makes a mock torrent a file from a link: one file, no swarm.
fn become_file(m: &mut MockTorrent, name: &str, host: &str, bytes: u64) {
    m.files = vec![MockFile { path: vec![name.to_owned()], length: bytes }];
    let t = &mut m.t;
    t.name = name.to_owned();
    t.original_name = name.to_owned();
    (t.total_bytes, t.selected_bytes) = (bytes, bytes);
    (t.uploaded_bytes, t.up_bps, t.peers_connected) = (0, 0, 0);
    (t.seeders, t.leechers, t.availability, t.lone_pieces) = (None, None, None, None);
    (t.ratio_limit, t.queue_pos, t.root, t.info_hash_v2) = (None, None, None, None);
    t.peers.clear();
    t.trackers.clear();
    t.copy_marks.clear();
    t.up_hours.clear();
    t.pause_reason = (t.state == StateName::Paused).then_some(super::PauseReason::Manual);
    m.up_base = 0.;
    if t.folder.starts_with(FOLDER) {
        t.folder = FOLDER.to_owned();
    }
    t.direct = Some(DirectRow { host: host.to_owned(), size_known: bytes > 0, resumes: true, retry: None });
}

/// A second of one that waits to be asked for again.
pub(super) fn tick(m: &mut MockTorrent) {
    let Some(d) = &mut m.t.direct else { return };
    if m.t.state == StateName::Downloading
        && let Some(r) = &mut d.retry
    {
        r.in_secs = r.in_secs.saturating_sub(1);
        if r.in_secs == 0 {
            d.retry = None;
            m.down_base = 6. * MB;
        }
    }
}

/// Whether the demo has a file behind this link: its path ends like a file's.
pub(super) fn gives_a_file(url: &str) -> bool {
    file_in(url).is_some()
}

fn file_in(url: &str) -> Option<(String, String)> {
    let rest = url.split_once("://").filter(|(s, _)| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"))?.1;
    let rest = rest.split(['?', '#']).next()?;
    let (host, path) = rest.split_once('/')?;
    let name = path.rsplit('/').next()?;
    let ending = name.rsplit_once('.')?.1.to_ascii_lowercase();
    let known = ["zip", "7z", "rar", "iso", "exe", "msi", "dmg", "pdf", "mp4", "mkv", "mp3", "gz", "zst"];
    known.contains(&ending.as_str()).then(|| (host.to_owned(), name.to_owned()))
}

/// Such a link in the add dialog; "unknown" in it: a server that does not say the size.
pub(super) fn preview(st: &State, url: &str) -> Option<Preview> {
    let (host, name) = file_in(url)?;
    let here = st.torrents.iter().find(|m| m.t.direct.as_ref().is_some_and(|d| d.host == host) && m.t.original_name == name);
    let length = if url.contains("unknown") { 0 } else { (412. * MB) as u64 };
    Some(Preview {
        info_hash: here.map_or_else(|| format!("{:0>40}", bolttorrent_core::direct::id_of(url)), |m| m.t.info_hash.clone()),
        total_bytes: length,
        private: false,
        tracker_hosts: Vec::new(),
        files: vec![PreviewFile { index: 0, path: vec![name.clone()], length }],
        name,
        multi_file: false,
        already: here.map(|_| Kind::Intake),
        air: None,
        select_only: None,
        info_hash_v2: None,
        direct: Some(DirectLook { host, size_known: length > 0, resumes: true }),
    })
}

/// Adds it: the row starts to download.
pub(super) fn add(st: &mut State, url: &str, folder: &str, name: Option<String>, paused: bool, category: Option<String>) -> Option<String> {
    let p = preview(st, url)?;
    let name = name.unwrap_or(p.name);
    let seed = Seed {
        state: Some(if paused { StateName::Paused } else { StateName::Downloading }),
        down: (!paused).then_some(9.4 * MB),
        folder: folder.to_owned(),
        ..Seed::new("file", Kind::Intake, (p.total_bytes as f64).max(1.), ContentHint::Archive, 0.)
    };
    let now = crate::model::unix_now();
    let mut m = super::make_torrent(&mut st.r, &mut st.hash_n, &seed, now);
    become_file(&mut m, &name, &p.direct?.host, p.total_bytes);
    m.t.info_hash.clone_from(&p.info_hash);
    (m.t.progress_bytes, m.t.added_unix, m.t.category) = (0, now, category);
    st.torrents.push(m);
    Some(p.info_hash)
}
