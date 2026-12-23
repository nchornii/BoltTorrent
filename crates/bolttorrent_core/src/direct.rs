//! Direct downloads (issue #46): an http(s) link to a file, not to a .torrent. Each is a row of
//! the list beside the torrents ([`TorrentRow::direct`](crate::TorrentRow)) with an id that looks
//! like an info hash, so every command that takes one finds it.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use reqwest::header::{self, HeaderMap};
use serde::{Deserialize, Serialize};

use crate::{disk::name_units, store::PauseReason};

/// What the list says of a direct download beside what every row says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectRow {
    /// Only the host: an address may carry a personal key. The whole link is
    /// `Engine::magnet_link`'s answer.
    pub host: String,
    /// The server said how large the file is. Until then `total_bytes` is 0 and there is no
    /// percent and no time left to tell.
    pub size_known: bool,
    /// The server sends the rest of a file: a pause keeps what is here. Otherwise going on
    /// starts it over.
    pub resumes: bool,
    /// It failed and is asked again by itself.
    pub retry: Option<DirectRetry>,
}

/// A direct download between two tries; its state is still "downloading".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectRetry {
    pub in_secs: u64,
    /// Failed tries in a row so far.
    pub tries: u32,
    /// Why the last one failed.
    pub why: String,
}

/// What a link gives, as the add dialog shows it before anything is downloaded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectLook {
    pub host: String,
    pub size_known: bool,
    pub resumes: bool,
}

/// One direct download as `direct.json` keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Direct {
    pub id: String,
    pub url: String,
    /// The file's name in `folder`; while it downloads it has `ending` after it.
    pub name: String,
    pub folder: PathBuf,
    pub ending: String,
    pub added_unix: u64,
    #[serde(default)]
    pub finished_unix: Option<u64>,
    /// None: the server did not say.
    #[serde(default)]
    pub total: Option<u64>,
    /// Bytes on the disk for certain (flushed): what is after them in the file is dropped when it
    /// goes on, for a power cut can leave zeros there.
    #[serde(default)]
    pub have: u64,
    /// Everything received, what was thrown away too.
    #[serde(default)]
    pub fetched: u64,
    /// What says that the rest is of the same file (`If-Range`).
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub modified: Option<String>,
    #[serde(default)]
    pub resumes: bool,
    /// `Manual` or `DiskGuard`; the session's pause is the session's own.
    #[serde(default)]
    pub paused: Option<PauseReason>,
    #[serde(default)]
    pub paused_with_all: bool,
    #[serde(default)]
    pub forced: bool,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    /// It stopped and does not go on by itself.
    #[serde(default)]
    pub error: Option<String>,
}

impl Direct {
    pub fn shown_name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }

    pub fn file(&self) -> PathBuf {
        self.folder.join(&self.name)
    }

    /// The file while it downloads.
    pub fn part(&self) -> PathBuf {
        self.folder.join(format!("{}{}", self.name, self.ending))
    }

    /// It downloads as soon as there is a place for it.
    pub fn runs(&self) -> bool {
        self.finished_unix.is_none() && self.paused.is_none() && self.error.is_none()
    }

    pub fn start_over(&mut self) {
        self.have = 0;
        self.etag = None;
        self.modified = None;
    }

    pub fn host(&self) -> String {
        host(&self.url)
    }
}

/// The downloads that may run now, in the order of the list: the forced ones, and as many others
/// as there are places.
pub(crate) fn wanted(list: &[Direct], places: u32) -> Vec<String> {
    let mut left = places;
    let mut out = Vec::new();
    for d in list.iter().filter(|d| d.runs()) {
        if !d.forced {
            if left == 0 {
                continue;
            }
            left -= 1;
        }
        out.push(d.id.clone());
    }
    out
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    downloads: Vec<Direct>,
}

/// The saved list. A file that cannot be read never stops the start: the copy of the save before
/// it is taken, and what was damaged is kept beside it.
pub(crate) fn load(path: &Path) -> Vec<Direct> {
    let read = |p: &Path| -> anyhow::Result<Option<File>> {
        match std::fs::read(p) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    };
    let e = match read(path) {
        Ok(file) => return file.unwrap_or_default().downloads,
        Err(e) => e,
    };
    let aside = path.with_extension("json.damaged");
    tracing::error!("{} is damaged ({e:#}); it is kept as {}", path.display(), aside.display());
    if let Err(e) = std::fs::copy(path, &aside) {
        tracing::error!("Could not keep {}: {e}", aside.display());
    }
    match read(&path.with_extension("json.bak")) {
        Ok(file) => file.unwrap_or_default().downloads,
        Err(_) => Vec::new(),
    }
}

pub(crate) fn save(path: &Path, list: &[Direct]) -> anyhow::Result<()> {
    crate::store::save_json_with_backup(path, &File { downloads: list.to_vec() })
}

/// An id in the form of an info hash, the same for the same link.
pub fn id_of(url: &str) -> String {
    let fnv = |seed: u64| {
        let step = |h: u64, b: &u8| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        url.as_bytes().iter().fold(0xcbf2_9ce4_8422_2325 ^ seed, step)
    };
    let all = format!("{:016x}{:016x}{:016x}", fnv(0), fnv(0x9e37_79b9), fnv(0x7f4a_7c15));
    all[..40].to_owned()
}

/// Only the host of a link: the rest can hold a personal key.
pub(crate) fn host(url: &str) -> String {
    let parsed = url::Url::parse(url).ok();
    parsed.and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

/// What the headers of an answer say of its file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Said {
    pub name: String,
    pub total: Option<u64>,
    pub resumes: bool,
    /// Not a file but a page to look at: a download that needs a sign-in answers so, too.
    pub page: bool,
    pub etag: Option<String>,
    pub modified: Option<String>,
}

impl Said {
    /// `status` 200 or 206; `url`: where the redirects led.
    pub fn of(status: u16, headers: &HeaderMap, url: &url::Url) -> Self {
        let text = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
        let kind = text(header::CONTENT_TYPE)
            .and_then(|t| t.split(';').next())
            .map(|t| t.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let disposition = headers.get(header::CONTENT_DISPOSITION).map(|v| latin_or_utf8(v.as_bytes()));
        let attached = disposition.as_deref().is_some_and(|d| {
            d.trim_start().to_ascii_lowercase().starts_with("attachment") || filename_in(d).is_some()
        });
        let length = text(header::CONTENT_LENGTH).and_then(|l| l.trim().parse().ok());
        let (total, resumes) = if status == 206 {
            (range_of(headers).and_then(|(_, total)| total), true)
        } else {
            let takes = text(header::ACCEPT_RANGES).is_some_and(|r| r.trim().eq_ignore_ascii_case("bytes"));
            (length, takes)
        };
        Self {
            name: file_name(disposition.as_deref(), url, &kind),
            total,
            resumes,
            page: matches!(kind.as_str(), "text/html" | "application/xhtml+xml") && !attached,
            // A weak one says only that the two look alike, not that the bytes are the same.
            etag: text(header::ETAG).filter(|e| !e.starts_with("W/")).map(str::to_owned),
            modified: text(header::LAST_MODIFIED).map(str::to_owned),
        }
    }
}

/// `Content-Range: bytes 100-199/200`: where the answer starts and how large the whole file is.
pub(crate) fn range_of(headers: &HeaderMap) -> Option<(u64, Option<u64>)> {
    let text = headers.get(header::CONTENT_RANGE)?.to_str().ok()?;
    let (range, total) = text.trim().strip_prefix("bytes")?.trim().split_once('/')?;
    let start = range.split_once('-')?.0.trim().parse().ok()?;
    Some((start, total.trim().parse().ok()))
}

/// The bytes a .torrent starts with: a dictionary whose first key is a string.
pub(crate) fn looks_like_torrent(start: &[u8]) -> bool {
    start.first() == Some(&b'd') && start.get(1).is_some_and(u8::is_ascii_digit)
}

pub(crate) fn looks_like_page(start: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&start[..start.len().min(256)]).trim_start().to_ascii_lowercase();
    let start = start.trim_start_matches('\u{feff}');
    start.starts_with("<!doctype html") || start.starts_with("<html")
}

fn latin_or_utf8(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

/// `%D0%BC` as the letters it stands for; None when they are no UTF-8.
fn unescape(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|&b| char::from(b).to_digit(16));
        if bytes[i] == b'%' && let (Some(a), Some(b)) = (hex(i + 1), hex(i + 2)) {
            out.push((a * 16 + b) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The name in a Content-Disposition: `filename*` (RFC 5987) before `filename`.
fn filename_in(disposition: &str) -> Option<String> {
    let mut plain = None;
    for (key, value) in parameters(disposition) {
        match key.as_str() {
            "filename*" => {
                let mut parts = value.splitn(3, '\'');
                let (charset, _, name) = (parts.next()?, parts.next(), parts.next());
                let name = name.and_then(|n| {
                    if charset.eq_ignore_ascii_case("utf-8") { unescape(n) } else { None }
                });
                if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
                    return Some(name);
                }
            }
            // Servers escape it like an address, and browsers take that back.
            "filename" => plain = Some(unescape(&value).unwrap_or(value)),
            _ => {}
        }
    }
    plain.filter(|n| !n.trim().is_empty())
}

/// The `key=value` parts of a header; a value in quotes may hold `;` and `\"`.
fn parameters(header: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut parts = vec![String::new()];
    let (mut quoted, mut escaped) = (false, false);
    for c in header.chars() {
        let part = parts.last_mut().expect("never empty");
        match c {
            _ if escaped => {
                part.push(c);
                escaped = false;
            }
            // A bare path from an old server ("C:\file.zip") is no escape.
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => parts.push(String::new()),
            c => part.push(c),
        }
    }
    for part in parts {
        if let Some((key, value)) = part.split_once('=') {
            out.push((key.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    out
}

/// The name the file gets: what the server calls it, or the last part of the address.
fn file_name(disposition: Option<&str>, url: &url::Url, kind: &str) -> String {
    let given = disposition.and_then(filename_in);
    let named = given.or_else(|| {
        let last = url.path_segments()?.rfind(|s| !s.is_empty())?;
        Some(unescape(last).unwrap_or_else(|| last.to_owned()))
    });
    let mut name = named.map(|n| clean_name(&n)).filter(|n| !n.is_empty()).unwrap_or_else(|| "download".to_owned());
    if !name.contains('.') && let Some(ending) = ending_of(kind) {
        name.push_str(ending);
    }
    name
}

/// The endings of the kinds people download, for an address like `/get?id=5`.
fn ending_of(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "application/zip" => ".zip",
        "application/x-7z-compressed" => ".7z",
        "application/vnd.rar" | "application/x-rar-compressed" => ".rar",
        "application/gzip" => ".gz",
        "application/pdf" => ".pdf",
        "application/epub+zip" => ".epub",
        "application/x-iso9660-image" => ".iso",
        "application/x-apple-diskimage" => ".dmg",
        "video/mp4" => ".mp4",
        "video/x-matroska" => ".mkv",
        "video/webm" => ".webm",
        "audio/mpeg" => ".mp3",
        "audio/flac" => ".flac",
        "image/jpeg" => ".jpg",
        "image/png" => ".png",
        "text/plain" => ".txt",
        _ => return None,
    })
}

/// A name that is fine on every system, made of one from the network: never a path, no
/// characters Windows refuses, none that turn the text around to hide what kind of file it is.
pub(crate) fn clean_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let turns = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let mut out: String = last
        .chars()
        .filter(|&c| !turns(c))
        .map(|c| if c.is_control() || ":*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    out = out.trim().trim_end_matches(['.', ' ']).to_owned();
    if name_units(&out) > LONGEST_NAME {
        let (stem, ending) = split_ending(&out);
        let ending = if name_units(ending) < 16 { ending.to_owned() } else { String::new() };
        let mut room = LONGEST_NAME - name_units(&ending);
        let mut short: String = stem
            .chars()
            .take_while(|c| match room.checked_sub(name_units(c.encode_utf8(&mut [0; 4]))) {
                Some(left) => {
                    room = left;
                    true
                }
                None => false,
            })
            .collect();
        short.truncate(short.trim_end_matches(['.', ' ']).len());
        out = short + &ending;
    }
    match crate::adding::folder_name_problem(&out) {
        None => out,
        // A device's name (CON, NUL.txt) or the ending of unfinished files.
        Some(crate::adding::FolderNameProblem::Device) => format!("_{out}"),
        Some(crate::adding::FolderNameProblem::Unfinished) => format!("{out}_"),
        Some(_) => String::new(),
    }
}

/// Room is left for the ending of an unfinished file and for " (2)".
const LONGEST_NAME: usize = 200;

/// "film.mkv" → ("film", ".mkv").
fn split_ending(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// `name`, or "name (2).ext" and on while it is taken.
pub(crate) fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let (stem, ending) = split_ending(name);
    (2..)
        .map(|n| format!("{stem} ({n}){ending}"))
        .find(|n| !taken(n))
        .expect("numbers do not end")
}

/// Failed tries in a row, none of which brought a byte, before it stops and says why.
pub(crate) const MOST_TRIES: u32 = 10;

/// How long it waits after so many failed tries in a row; `asked`: what the server asked for.
pub(crate) fn wait_after(tries: u32, asked: Option<Duration>) -> Duration {
    const LONGEST: Duration = Duration::from_secs(300);
    let own = Duration::from_secs(5).saturating_mul(1 << tries.saturating_sub(1).min(10));
    own.max(asked.unwrap_or_default()).min(LONGEST)
}

/// Why a server that answered with an error does not give the file, and whether asking again may
/// help.
pub(crate) fn refusal(status: u16) -> (String, bool) {
    match status {
        404 | 410 => (format!("The server has no such file any more (HTTP {status})"), false),
        401 | 402 | 403 | 407 | 451 => (
            format!("The server refused the file (HTTP {status}). The link may have expired or need a sign-in"),
            false,
        ),
        408 | 425 | 429 | 500..=599 => (format!("The server is busy or has a problem (HTTP {status})"), true),
        _ => (format!("The server answered with HTTP status {status}"), false),
    }
}

pub(crate) const PAGE_NOW: &str =
    "The link opens a web page now, not the file. It may have expired or need a sign-in";

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(list: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in list {
            let name = header::HeaderName::from_bytes(k.as_bytes()).unwrap();
            h.insert(name, header::HeaderValue::from_bytes(v.as_bytes()).unwrap());
        }
        h
    }

    fn named(url: &str, list: &[(&str, &str)]) -> String {
        Said::of(200, &headers(list), &url::Url::parse(url).unwrap()).name
    }

    #[test]
    fn the_name_comes_from_the_server_or_the_address() {
        let cd = "content-disposition";
        assert_eq!(named("https://h/a/file.zip?x=1", &[]), "file.zip");
        assert_eq!(named("https://h/%D0%BC%D0%B8%D1%80.pdf", &[]), "мир.pdf");
        assert_eq!(named("https://h/get", &[(cd, "attachment; filename=\"a; b.zip\"")]), "a; b.zip");
        assert_eq!(
            named("https://h/get", &[(cd, "attachment; filename=\"x.zip\"; filename*=UTF-8''%D0%BC.zip")]),
            "м.zip"
        );
        assert_eq!(named("https://h/get", &[(cd, "attachment; filename=мир.zip")]), "мир.zip");
        assert_eq!(named("https://h/get", &[(cd, "attachment; filename=My%20file.zip")]), "My file.zip");
        assert_eq!(named("https://h/", &[]), "download");
        assert_eq!(named("https://h/get?id=5", &[("content-type", "application/pdf; q=1")]), "get.pdf");
    }

    /// A name from the network never leaves the folder, and never looks like another kind of file.
    #[test]
    fn a_name_from_the_network_is_only_a_name() {
        let cd = |v: &str| named("https://h/get", &[("content-disposition", v)]);
        assert_eq!(cd("attachment; filename=\"../../evil.exe\""), "evil.exe");
        assert_eq!(cd("attachment; filename*=UTF-8''..%5C..%5Cevil.exe"), "evil.exe");
        assert_eq!(clean_name("C:\\Windows\\a.dll"), "a.dll");
        assert_eq!(clean_name("photo\u{202e}gpj.exe"), "photogpj.exe");
        assert_eq!(clean_name("a:b*c?.txt"), "a_b_c_.txt");
        assert_eq!(clean_name("name. . "), "name");
        assert_eq!(clean_name("NUL.txt"), "_NUL.txt");
        assert_eq!(clean_name("a.!qB"), "a.!qB_");
        assert_eq!(clean_name(".."), "");
        let long = clean_name(&format!("{}.mkv", "ж".repeat(400)));
        assert!(long.ends_with(".mkv") && name_units(&long) <= LONGEST_NAME, "{long}");
        for name in ["a:b", "NUL", "x.!qB", "tail. ", "ok.zip"] {
            assert_eq!(crate::adding::folder_name_problem(&clean_name(name)), None, "{name}");
        }
    }

    #[test]
    fn a_page_is_no_file_unless_it_is_sent_as_one() {
        let url = url::Url::parse("https://h/x").unwrap();
        let page = |list: &[(&str, &str)]| Said::of(200, &headers(list), &url).page;
        assert!(page(&[("content-type", "text/html; charset=utf-8")]));
        assert!(!page(&[("content-type", "text/html"), ("content-disposition", "attachment")]));
        assert!(!page(&[("content-type", "application/zip")]));
        assert!(!page(&[]));
        assert!(looks_like_page(b"\n <!DOCTYPE html><p>"));
        assert!(!looks_like_page(b"PK\x03\x04"));
        assert!(looks_like_torrent(b"d8:announce"));
        assert!(!looks_like_torrent(b"data,more"));
    }

    #[test]
    fn sizes_and_ranges() {
        let url = url::Url::parse("https://h/x").unwrap();
        let whole = Said::of(200, &headers(&[("content-length", "10"), ("accept-ranges", "bytes")]), &url);
        assert_eq!((whole.total, whole.resumes), (Some(10), true));
        let part = Said::of(206, &headers(&[("content-length", "6"), ("content-range", "bytes 4-9/10")]), &url);
        assert_eq!((part.total, part.resumes), (Some(10), true));
        assert_eq!(range_of(&headers(&[("content-range", "bytes 4-9/*")])), Some((4, None)));
        let weak = Said::of(200, &headers(&[("etag", "W/\"a\"")]), &url);
        assert_eq!((weak.etag, weak.total, weak.resumes), (None, None, false));
    }

    #[test]
    fn the_places_go_in_the_order_of_the_list() {
        let one = |id: &str| Direct {
            id: id.into(),
            url: "https://h/x".into(),
            name: "x".into(),
            folder: PathBuf::new(),
            ending: ".!qB".into(),
            added_unix: 0,
            finished_unix: None,
            total: None,
            have: 0,
            fetched: 0,
            etag: None,
            modified: None,
            resumes: false,
            paused: None,
            paused_with_all: false,
            forced: false,
            category: None,
            tags: Vec::new(),
            display_name: None,
            error: None,
        };
        let mut list: Vec<Direct> = ["a", "b", "c", "d", "e"].into_iter().map(one).collect();
        list[0].paused = Some(PauseReason::Manual);
        list[1].error = Some("no".into());
        list[4].forced = true;
        assert_eq!(wanted(&list, 1), ["c", "e"]);
        assert_eq!(wanted(&list, 2), ["c", "d", "e"]);
        assert_eq!(wanted(&list, 0), ["e"]);
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let there = ["a.zip", "a (2).zip"];
        assert_eq!(free_name("a.zip", |n| there.contains(&n)), "a (3).zip");
        assert_eq!(free_name("b.zip", |n| there.contains(&n)), "b.zip");
        assert_eq!(free_name(".env", |n| n == ".env"), ".env (2)");
    }

    #[test]
    fn it_waits_longer_each_time_and_as_long_as_it_is_asked() {
        let secs = |tries, asked| wait_after(tries, asked).as_secs();
        assert_eq!([1, 2, 3, 4, 20].map(|t| secs(t, None)), [5, 10, 20, 40, 300]);
        assert_eq!(secs(1, Some(Duration::from_secs(60))), 60);
        assert_eq!(secs(1, Some(Duration::from_secs(90_000))), 300);
        assert!(refusal(503).1 && !refusal(404).1 && !refusal(403).1);
    }

    /// A damaged list starts from the save before it, and the damaged one is kept.
    #[test]
    fn a_damaged_list_is_kept_and_the_one_before_it_taken() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("direct.json");
        assert!(load(&path).is_empty(), "none yet");
        let a = r#"{"downloads":[{"id":"a","url":"https://h/x","name":"x","folder":"f","ending":".!qB","added_unix":1}]}"#;
        std::fs::write(&path, a).unwrap();
        let list = load(&path);
        assert_eq!(list.len(), 1, "what a later version leaves out has a default");
        save(&path, &list).unwrap();
        save(&path, &[]).unwrap();
        std::fs::write(&path, [0u8; 64]).unwrap();
        assert_eq!(load(&path), list);
        assert!(dir.path().join("direct.json.damaged").is_file());
    }

    #[test]
    fn an_id_looks_like_an_info_hash() {
        let id = id_of("https://h/a.zip");
        assert!(id.len() == 40 && id.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(id, id_of("https://h/a.zip"));
        assert_ne!(id, id_of("https://h/b.zip"));
    }
}
