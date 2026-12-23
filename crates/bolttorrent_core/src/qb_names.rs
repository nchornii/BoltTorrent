//! The names qBittorrent gives a torrent's files on the disk (issue #44). libtorrent takes the
//! bytes of a name for UTF-8 and writes "_" where they are not; here an encoding is guessed for
//! them (`Metainfo`). `end\x92s.zip` is `end’s.zip` for us and `end_s.zip` on a disk of
//! qBittorrent's. The names are only ever looked for: nothing is renamed to them.
//!
//! What libtorrent does is `sanitize_append_path_element` and `parse_utf8_codepoint`. 1.2 and 2.0
//! give a name the same way (2.0 writes "_" for one of which nothing is left, 1.2 leaves it out
//! of the path). 1.1, of qBittorrent up to 4.1, walks a broken character byte by byte and may
//! write more "_": its names are not looked for. `verify_encoding` is for the comment only.

use std::collections::{HashMap, HashSet};

use anyhow::anyhow;
use librqbit::{NameRules, torrent_from_bytes};

/// The character at the start of `bytes`, which are not empty, and how many of them it takes. None
/// when they are no UTF-8: then all the bytes its first one promises are passed over, also when
/// they are letters of their own.
fn next_char(bytes: &[u8]) -> (Option<char>, usize) {
    let length = match bytes[0] {
        ascii @ 0..=0x7f => return (Some(char::from(ascii)), 1),
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        0xf8..=0xfb => 5,
        _ => return (None, 1),
    };
    let Some(whole) = bytes.get(..length) else {
        return (None, bytes.len());
    };
    // Overlong forms, surrogates and what is past U+10FFFF are errors there and here.
    let c = std::str::from_utf8(whole).ok().and_then(|s| s.chars().next());
    (c, length)
}

/// One part of a path as libtorrent writes it.
fn element(bytes: &[u8]) -> String {
    element_on(bytes, cfg!(windows))
}

fn element_on(bytes: &[u8], windows: bool) -> String {
    // Left out: they change the direction of the writing, or lead elsewhere.
    let left_out = |c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{200e}' | '\u{200f}' | '/' | '\\');
    let refused = |c| c < ' ' || windows && "?<>\"|*:".contains(c);
    let mut out = String::new();
    // Long names are cut at 240 characters on Windows, elsewhere at 240 bytes.
    let (mut long, mut cut) = (0, false);
    let mut at = 0;
    while at < bytes.len() {
        let (c, length) = next_char(&bytes[at..]);
        let here = at;
        at += length;
        match c {
            Some(c) if left_out(c) => continue,
            Some(c) if !refused(c) => out.push(c),
            _ => {
                out.push('_');
                long += 1;
                continue;
            }
        }
        long += if windows { 1 } else { length };
        if long >= 240 && !cut {
            // The rest goes, but for an extension within the last nine bytes.
            let from = here.max(bytes.len().saturating_sub(10)) + 1;
            match (from..bytes.len()).rev().find(|&i| bytes[i] == b'.') {
                Some(dot) => (at, cut) = (dot, true),
                None => break,
            }
        }
    }
    if out.len() <= 2 && out.chars().all(|c| c == '.') {
        out.clear();
    }
    if windows {
        out.truncate(out.trim_end_matches([' ', '.']).len());
    }
    if out.is_empty() { "_".to_owned() } else { out }
}

/// A torrent's names as qBittorrent has them on the disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct QbNames {
    /// The folder of a multi-file torrent.
    pub root: String,
    /// By file index, padding files left out: the path inside that folder.
    pub files: HashMap<usize, Vec<String>>,
}

impl QbNames {
    pub fn of(torrent: &[u8]) -> anyhow::Result<Self> {
        let meta = torrent_from_bytes(torrent).map_err(|e| anyhow!("Invalid .torrent file ({e})"))?;
        // Which field a name comes from is decided as in libtorrent: `*.utf-8` where it is there.
        let info = meta.info.data.validate_with(NameRules::Utf8)?;
        let mut files: HashMap<usize, Vec<String>> = info
            .iter_file_details()
            .enumerate()
            .filter(|(_, f)| !f.attrs().padding)
            .map(|(index, f)| (index, f.filename.iter_components_bytes().map(element).collect()))
            .collect();
        // Of two files with one name libtorrent numbers one; which one is not guessed.
        let mut seen = HashMap::new();
        for path in files.values() {
            *seen.entry(key(path)).or_insert(0) += 1;
        }
        files.retain(|_, path| seen[&key(path)] == 1);
        let plain = info.info();
        let name = plain.name_utf8.as_ref().or(plain.name.as_ref());
        Ok(Self {
            root: name.map(|n| element(n.as_ref())).unwrap_or_default(),
            files,
        })
    }

    /// The names of `files` (index and own path) that qBittorrent has otherwise. One that is the
    /// own name of another file is not among them: whose file it would be is not known.
    pub fn others<'a>(
        &'a self,
        files: impl Iterator<Item = (usize, &'a [String])> + Clone,
    ) -> HashMap<usize, &'a [String]> {
        let own: HashSet<String> = files.clone().map(|(_, path)| key(path)).collect();
        files
            .filter_map(|(index, path)| {
                let other = self.files.get(&index)?;
                let usable = other.iter().all(|c| crate::preflight::validate_component(c).is_ok());
                (other != path && usable && !own.contains(&key(other)))
                    .then_some((index, other.as_slice()))
            })
            .collect()
    }
}

/// A path as the drive compares it.
fn key(path: &[String]) -> String {
    path.join("/").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_windows(bytes: &[u8]) -> String {
        element_on(bytes, true)
    }

    /// The bytes of issue #44: Windows-1252 in a name without a `path.utf-8`.
    #[test]
    fn a_byte_that_is_no_utf8_is_one_underscore() {
        assert_eq!(on_windows(b"The end\x92s near.zip"), "The end_s near.zip");
        assert_eq!(on_windows(b"\x91quoted\x92.txt"), "_quoted_.txt");
        assert_eq!(on_windows("Конец’.zip".as_bytes()), "Конец’.zip");
        assert_eq!(on_windows(b"plain (1) [x].mkv"), "plain (1) [x].mkv");
    }

    /// A first byte takes as many with it as it promises, whatever they are: letters of CP1251 by
    /// two, by three or by four, and the letters after them.
    #[test]
    fn a_broken_character_takes_the_bytes_it_promised() {
        // "Скриншоты" in CP1251: d1 ea|f0 e8 ed f8|ee f2 fb.
        assert_eq!(on_windows(b"\xd1\xea\xf0\xe8\xed\xf8\xee\xf2\xfb"), "___");
        assert_eq!(on_windows(b"\xe3.zip"), "_ip");
        assert_eq!(on_windows(b"a\xc3"), "a_", "cut at the end of the name");
        assert_eq!(on_windows(b"a\xe2\x80"), "a_");
        assert_eq!(on_windows(b"\xf0\x9f\x98x.txt"), "_.txt", "broken in the middle");
        assert_eq!(on_windows(b"\xf8\x88\x80\x80\x80b"), "_b", "five bytes, no character");
        assert_eq!(on_windows(b"\x80\xff\xfeb"), "___b");
        assert_eq!(on_windows(b"\xc0\xafb"), "_b", "an overlong slash is no slash");
        assert_eq!(on_windows(b"\xe0\x80\xafb"), "_b");
        assert_eq!(on_windows(b"\xed\xa0\x80b"), "_b", "a lone surrogate");
        assert_eq!(on_windows(b"\xf4\x90\x80\x80b"), "_b", "past the last character");
    }

    #[test]
    fn a_name_is_cleaned_as_libtorrent_does() {
        assert_eq!(on_windows(b"What? \"a\"<b>|c*:d\x07.mkv"), "What_ _a__b__c__d_.mkv");
        assert_eq!(on_windows("a\u{202e}b\u{200f}c".as_bytes()), "abc");
        assert_eq!(on_windows(b"a/b\\c"), "abc");
        assert_eq!(on_windows(b"dots. . "), "dots");
        for nothing in [&b""[..], b".", b"..", b" ", b"/", b". ."] {
            assert_eq!(on_windows(nothing), "_", "{nothing:?}");
        }
        assert_eq!(on_windows(b"nul.txt"), "nul.txt", "a device's name is left as it is");
        // Elsewhere only control characters are refused, and nothing is taken off the end.
        assert_eq!(element_on(b"What? a:b. ", false), "What? a:b. ");
        assert_eq!(element_on(b"end\x92s\x01", false), "end_s_");
        assert_eq!(element_on(b"...", false), "...");

        let long = format!("{}.mkv", "я".repeat(250));
        assert_eq!(on_windows(long.as_bytes()), format!("{}.mkv", "я".repeat(240)));
        assert_eq!(on_windows("я".repeat(250).as_bytes()), "я".repeat(240));
        assert_eq!(element_on(long.as_bytes(), false), format!("{}.mkv", "я".repeat(120)));
        let late = format!("{}.a-long-ending", "x".repeat(250));
        assert_eq!(on_windows(late.as_bytes()), "x".repeat(240), "no extension to keep");
    }

    fn torrent(name: &[u8], files: &[&[u8]]) -> Vec<u8> {
        let text = |b: &[u8]| [format!("{}:", b.len()).as_bytes(), b].concat();
        let mut out = b"d4:infod5:filesl".to_vec();
        for file in files {
            out.extend(b"d6:lengthi3e4:pathl");
            file.split(|b| *b == b'/').for_each(|part| out.extend(text(part)));
            out.extend(b"ee");
        }
        out.extend([b"e4:name", &text(name)[..], b"12:piece lengthi16384e6:pieces20:"].concat());
        out.extend([7; 20]);
        out.extend(b"ee");
        out
    }

    #[test]
    fn two_files_of_one_name_are_not_guessed() {
        let bytes = torrent(
            b"Pack\x92s",
            &[b"it\x92s.zip", b"a\x91.txt", b"A\x92.txt", b"b_.txt", b"b\x92.txt", b"in\x92/c.txt"],
        );
        let names = QbNames::of(&bytes).unwrap();
        assert_eq!(names.root, "Pack_s");
        let own = crate::preflight::Metainfo::parse(&bytes).unwrap();
        let own = own.files.iter().map(|f| (f.index, f.path.as_slice()));
        let others: std::collections::BTreeMap<usize, String> =
            names.others(own).into_iter().map(|(i, p)| (i, p.join("/"))).collect();
        assert_eq!(others.into_iter().collect::<Vec<_>>(), [
            (0, "it_s.zip".to_owned()),
            (5, "in_/c.txt".to_owned())
        ]);
    }
}
