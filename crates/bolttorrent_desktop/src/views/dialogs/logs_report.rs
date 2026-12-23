//! «Скопировать для отчёта»: the program's log as a piece of Markdown for an issue on GitHub. The
//! version, the system and what the list is made of stand first, the newest lines follow, folded.
//!
//! What a person would not post is taken out of the lines: names of torrents and files, addresses
//! of trackers and peers, info hashes and folders. The page's other button copies the lines as
//! they are, for who wants them so.

use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;

use crate::{
    api::{Link, LogLine, Snapshot, StateName},
    format::clock,
    model::AppModel,
    prefs::Look,
};

/// How many of the newest lines go in, and how much text at the most: an issue holds 65 536
/// characters.
const LINES: usize = 200;
const CHARS: usize = 48_000;

/// What the lines may name.
#[derive(Default)]
struct Known {
    /// The longest first, so that a name inside another is not cut out of it.
    names: Vec<(String, String)>,
    hosts: Vec<(String, String)>,
}

impl Known {
    fn new<'a>(names: impl Iterator<Item = &'a str>, hosts: impl Iterator<Item = &'a str>) -> Self {
        let number = |all: &mut dyn Iterator<Item = &'a str>, word: &str| {
            let mut seen: HashMap<&str, usize> = HashMap::new();
            for name in all.map(str::trim).filter(|n| n.chars().count() > 2) {
                let n = seen.len() + 1;
                seen.entry(name).or_insert(n);
            }
            let mut out: Vec<(String, String)> =
                seen.into_iter().map(|(name, n)| (name.to_owned(), format!("<{word} {n}>"))).collect();
            out.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
            out
        };
        let (mut names, mut hosts) = (names, hosts);
        Self { names: number(&mut names, "torrent"), hosts: number(&mut hosts, "tracker") }
    }

    fn of(m: &AppModel) -> Self {
        let torrents = m.snap.as_deref().map_or(&[][..], |s| s.torrents.as_slice());
        Self::new(
            torrents
                .iter()
                .map(|t| t.name.as_str())
                .chain(m.events.iter().filter_map(|e| e.name.as_deref())),
            torrents.iter().flat_map(|t| &t.trackers).map(|t| t.host.as_str()),
        )
    }
}

macro_rules! pattern {
    ($name:ident, $re:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).expect("a pattern of ours"));
    };
}

pattern!(URL, r#"(?i)\b(?:https?|udp|wss?|ftp|magnet|socks5h?):[^\s"'<>]+"#);
pattern!(HASH, r"\b(?:[0-9a-fA-F]{64}|[0-9a-fA-F]{40})\b");
// A folder goes up to what cannot be in one: a colon, a quote, the end of the line.
pattern!(FOLDER, r#"(?:[A-Za-z]:\\|\\\\)[^"<>|:*?\r\n]*|/(?:Users|home|Volumes|media|mnt)/[^"<>|:*?\r\n]*"#);
// In quotes, as the engine writes it, or up to its ending: everything before it on the line, since
// the name may have spaces.
pattern!(FILE, r#""[^"\r\n]+\.[A-Za-z0-9]{1,8}"|[^"<>|:*?\r\n]+\.(?i:mkv|mp4|avi|mov|wmv|webm|m2ts|mp3|flac|m4a|ogg|opus|wav|iso|img|zip|rar|7z|gz|exe|msi|dmg|apk|pdf|epub|fb2|djvu|cbr|cbz|srt|ass|nfo|torrent)\b"#);
pattern!(V4, r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b");
pattern!(V6, r"(?i)\b(?:[0-9a-f]{1,4}:){5,7}[0-9a-f]{1,4}\b|\b(?:[0-9a-f]{1,4}:){1,7}:(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4}){0,6})?");

/// A line without what is somebody's own.
fn clean(text: &str, known: &Known) -> String {
    let mut out = text.to_owned();
    // Before the names: a folder is often called as its torrent.
    out = FOLDER.replace_all(&out, "<folder>").into_owned();
    out = FILE.replace_all(&out, "<file>").into_owned();
    for (name, word) in &known.names {
        if out.contains(name.as_str()) {
            out = out.replace(name.as_str(), word);
        }
    }
    out = URL.replace_all(&out, "<address>").into_owned();
    for (host, word) in &known.hosts {
        if out.contains(host.as_str()) {
            out = out.replace(host.as_str(), word);
        }
    }
    out = HASH.replace_all(&out, "<hash>").into_owned();
    out = V6.replace_all(&out, "<ip>").into_owned();
    V4.replace_all(&out, |c: &regex::Captures| match &c[0] {
        // They say what a program listens on, and are nobody's.
        own @ ("127.0.0.1" | "0.0.0.0" | "255.255.255.255") => own.to_owned(),
        _ => "<ip>".to_owned(),
    })
    .into_owned()
}

/// "Windows 11 (build 26300), x86_64".
fn system() -> String {
    #[cfg(windows)]
    let name = {
        let build = crate::sys::windows_build();
        let name = if build >= 22_000 { "Windows 11" } else { "Windows 10" };
        format!("{name} (build {build})")
    };
    #[cfg(target_os = "macos")]
    let name = {
        let version = std::process::Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok());
        format!("macOS {}", version.unwrap_or_default().trim())
    };
    // "Ubuntu 24.04.3 LTS (GNOME, wayland)": much of a window depends on all three.
    #[cfg(target_os = "linux")]
    let name = {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let pretty = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="));
        let of = |name| std::env::var(name).unwrap_or_else(|_| "?".into());
        format!(
            "{} ({}, {})",
            pretty.unwrap_or("Linux").trim_matches('"'),
            of("XDG_CURRENT_DESKTOP"),
            of("XDG_SESSION_TYPE"),
        )
    };
    format!("{name}, {}", std::env::consts::ARCH)
}

/// "16 torrents: 3 downloading, 8 seeding, 1 with an error".
fn list(s: &Snapshot) -> String {
    let of = |state| s.torrents.iter().filter(|t| t.state == state).count();
    let parts = [
        (of(StateName::Downloading), "downloading"),
        (of(StateName::Seeding), "seeding"),
        (of(StateName::Checking), "checking"),
        (of(StateName::Paused), "paused"),
        (of(StateName::Error), "with an error"),
    ];
    let parts: Vec<String> =
        parts.into_iter().filter(|(n, _)| *n > 0).map(|(n, word)| format!("{n} {word}")).collect();
    let n = s.torrents.len();
    let all = format!("{n} torrent{}", if n == 1 { "" } else { "s" });
    if parts.is_empty() { all } else { format!("{all}{colon}{}", parts.join(crate::i18n::comma()), colon = crate::i18n::colon()) }
}

/// The report, in English whatever the window speaks: it is read on GitHub.
pub fn report(m: &AppModel, lines: &[LogLine]) -> String {
    let known = Known::of(m);
    let mut kept: Vec<String> = Vec::new();
    let mut size = 0;
    for l in lines.iter().rev().take(LINES) {
        let line = format!(
            "{} {} {}: {}",
            clock(l.at_ms / 1000, true),
            l.level.as_str(),
            l.target,
            clean(&l.text, &known)
        );
        size += line.len() + 1;
        if size > CHARS {
            break;
        }
        kept.push(line);
    }
    kept.reverse();
    let look = match m.look() {
        Look::Tablo => "Tablo",
        Look::Classic => "Classic",
    };
    let mut head = format!(
        "**BoltTorrent {}** on {}, {look} look\n",
        env!("CARGO_PKG_VERSION"),
        system()
    );
    if let Some(s) = m.snap.as_deref() {
        head += &list(s);
        if m.air_on() {
            head += match s.link {
                Link::Waiting { .. } => ", seeding through a VPN is on and waits for its adapter",
                _ => ", seeding through a VPN is on",
            };
        }
        head.push('\n');
    }
    format!(
        "{head}\n<details>\n<summary>The last {} lines of the log</summary>\n\n```text\n{}\n```\n\n</details>\n",
        kept.len(),
        // A line of three backticks would end the block early.
        kept.join("\n").replace("```", "'''")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known::new(
            ["Kino", "Kino 2, the return", "Shareware games", "Kino"].into_iter(),
            ["tracker.example.org"].into_iter(),
        )
    }

    #[test]
    fn a_line_loses_what_is_somebodys_own() {
        let k = known();
        for (line, want) in [
            ("Kino 2, the return: checked", "<torrent 2>: checked"),
            ("Shareware games: The files do not match", "<torrent 3>: The files do not match"),
            ("tracker.example.org: timed out after 20 s", "<tracker 1>: timed out after 20 s"),
            ("announce to https://t.example/abc?passkey=1 failed", "announce to <address> failed"),
            (
                r"BoltTorrent 2.6.0, data in C:\Users\Anna Petrova\AppData\Roaming\bolttorrent",
                "BoltTorrent 2.6.0, data in <folder>",
            ),
            (
                r"could not write D:\Films\Kino\a.mkv: no space (os error 112)",
                "could not write <folder>: no space (os error 112)",
            ),
            (r#"could not write "lesson 02.mkv": denied"#, "could not write <file>: denied"),
            ("queue: My home film 2024.mkv is ready", "queue:<file> is ready"),
            ("read /Users/anna/Movies/a b.mkv: gone", "read <folder>: gone"),
            ("Banned peer 198.51.100.17: refused", "Banned peer <ip>: refused"),
            ("Banned peer 2001:db8::1: refused", "Banned peer <ip>: refused"),
            ("listening on 10.8.0.6:51413 (TCP)", "listening on <ip>:51413 (TCP)"),
            ("listening on 127.0.0.1:8080", "listening on 127.0.0.1:8080"),
            ("added 25e6438e00112233445566778899aabbccdd3a09", "added <hash>"),
        ] {
            assert_eq!(clean(line, &k), want);
        }
    }

    /// Times, versions, ports and the names of our own modules are what the report is for.
    #[test]
    fn a_line_keeps_what_tells_of_the_program() {
        let k = known();
        for line in [
            "started at 12:30:45, port 51413",
            "librqbit::torrent_state::live: 0 pieces to recheck",
            "Only one usage of each socket address is normally permitted. (os error 10048)",
            "libtorrent 2.0.11, 53 seeders, next announce in 30 min",
        ] {
            assert_eq!(clean(line, &k), line);
        }
    }
}
