//! What a version brought: its cover, the three to six things worth a picture, and every change by
//! its heading.
//!
//! It is written once, for GitHub: the changelogs of both languages, the story of the version
//! (`docs/releases/<version>.md`) and its pictures. [`read`] takes it from there, on the computer
//! that makes the release; what comes out ([`ReleaseNews`], both languages) travels twice: inside the
//! signed file of the release, for those who do not have the version yet, and inside the program
//! (`news.json`), which can then always tell what it brought itself, offline too.
//! The window gets it in one language, as [`VersionNews`].

use std::{path::Path, sync::LazyLock};

use anyhow::{Context as _, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::manifest::Version;

/// How many versions are told of at most, the newest among them.
const VERSIONS: usize = 6;
/// How much they may take in the signed file, as JSON. The apps from 2.1 to 2.6 refuse a file of
/// more than 256 KB.
const NEWS_MAX: usize = 128 * 1024;
/// More than this is not a list of main things any more.
pub const HIGHLIGHTS: usize = 6;

// ---- for the window, in one language ---------------------------------------------------------------

/// A picture of a version, on the page of its release: `Services::update_picture` brings it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Picture {
    pub version: String,
    /// `cover.png`, `delete.webp` (that one may move).
    pub file: String,
    pub size: u64,
    /// Lower-case hex; signed together with the rest.
    pub sha256: String,
    /// In pixels: the window can leave the place for it before it is here.
    pub width: u32,
    pub height: u32,
}

/// One of the main things: a picture, a name, a sentence or two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub title: String,
    /// With `**bold**` and `` `code` ``, as in [`Section::items`].
    pub text: String,
    pub picture: Option<Picture>,
}

/// The changes under one heading of the changelog. An old changelog has none: an empty title.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    /// One change each. `**bold**` and `` `code` `` stay as they are written: the window draws them.
    pub items: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionNews {
    pub version: String,
    /// `2026-12-22`; empty when nobody said.
    pub date: String,
    /// What the version is about, in a few words: "A window on your server". May be empty.
    pub tagline: String,
    pub cover: Option<Picture>,
    /// None to six.
    pub highlights: Vec<Highlight>,
    pub sections: Vec<Section>,
}

/// The news of one or more versions, the newest first, in both languages: the window takes the
/// list of its own, and nothing is asked for again when the language changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub en: Vec<VersionNews>,
    pub ru: Vec<VersionNews>,
}

impl News {
    pub fn of(releases: &[ReleaseNews]) -> Self {
        News {
            en: releases.iter().map(|r| r.speak(false)).collect(),
            ru: releases.iter().map(|r| r.speak(true)).collect(),
        }
    }

    pub fn list(&self, russian: bool) -> &[VersionNews] {
        if russian { &self.ru } else { &self.en }
    }

    pub fn is_empty(&self) -> bool {
        self.en.is_empty()
    }

    /// Every picture of the list once, in the order they are seen.
    pub fn pictures(&self) -> Vec<Picture> {
        let mut out: Vec<Picture> = Vec::new();
        for v in &self.en {
            for p in v.cover.iter().chain(v.highlights.iter().filter_map(|h| h.picture.as_ref())) {
                if !out.contains(p) {
                    out.push(p.clone());
                }
            }
        }
        out
    }
}

// ---- as it is kept, in both languages --------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PictureFile {
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Words {
    pub title: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Main {
    pub en: Words,
    /// Empty when nobody translated it: the English words stand in.
    #[serde(default)]
    pub ru: Words,
    #[serde(default)]
    pub picture: Option<PictureFile>,
}

/// A version's news as the signed file carries it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct ReleaseNews {
    pub version: String,
    pub date: String,
    /// English and Russian.
    pub tagline: [String; 2],
    pub cover: Option<PictureFile>,
    pub highlights: Vec<Main>,
    pub en: Vec<Section>,
    pub ru: Vec<Section>,
}

impl ReleaseNews {
    pub fn number(&self) -> Option<Version> {
        Version::parse(&self.version)
    }

    fn speak(&self, russian: bool) -> VersionNews {
        let picture = |p: &PictureFile| Picture {
            version: self.version.clone(),
            file: p.file.clone(),
            size: p.size,
            sha256: p.sha256.clone(),
            width: p.width,
            height: p.height,
        };
        let sections = if russian && !self.ru.is_empty() { &self.ru } else { &self.en };
        VersionNews {
            version: self.version.clone(),
            date: self.date.clone(),
            tagline: match &self.tagline {
                [_, ru] if russian && !ru.is_empty() => ru.clone(),
                [en, _] => en.clone(),
            },
            cover: self.cover.as_ref().map(picture),
            highlights: self
                .highlights
                .iter()
                .map(|m| {
                    let w = if russian && !m.ru.title.is_empty() { &m.ru } else { &m.en };
                    Highlight {
                        title: w.title.clone(),
                        text: w.text.clone(),
                        picture: m.picture.as_ref().map(picture),
                    }
                })
                .collect(),
            sections: sections.clone(),
        }
    }

    /// The news of a release that only had a list: 2.1 to 2.6.
    pub fn from_notes(version: &str, en: &[String], ru: &[String]) -> Self {
        let list = |items: &[String]| match items {
            [] => Vec::new(),
            _ => vec![Section { title: String::new(), items: items.to_vec() }],
        };
        ReleaseNews {
            version: version.to_owned(),
            en: list(en),
            ru: list(ru),
            ..ReleaseNews::default()
        }
    }

    pub fn check(&self) -> anyhow::Result<()> {
        ensure!(self.number().is_some(), "news of no version");
        ensure!(self.highlights.len() <= HIGHLIGHTS, "too many main things");
        for p in self.cover.iter().chain(self.highlights.iter().filter_map(|m| m.picture.as_ref())) {
            p.check()?;
        }
        Ok(())
    }
}

impl PictureFile {
    /// Its name becomes a part of an address and of a file's name here.
    fn check(&self) -> anyhow::Result<()> {
        let name = self.file.split_once('.').is_some_and(|(stem, end)| {
            let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
            !stem.is_empty() && stem.bytes().all(plain) && ["png", "webp", "jpg"].contains(&end)
        });
        ensure!(name, "{:?} is no name for a picture", self.file);
        ensure!((1..=16 << 20).contains(&self.size), "{}: its size makes no sense", self.file);
        ensure!(
            self.sha256.len() == 64
                && self.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "{}: its checksum makes no sense",
            self.file
        );
        ensure!(
            (1..=8192).contains(&self.width) && (1..=8192).contains(&self.height),
            "{}: its measures make no sense",
            self.file
        );
        Ok(())
    }
}

/// What this program brought and the versions before it, the newest first.
/// `tools\release.ps1` writes the file (`bolttorrent-sign news`).
pub fn own() -> &'static [ReleaseNews] {
    static OWN: LazyLock<Vec<ReleaseNews>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("news.json")).unwrap_or_default()
    });
    &OWN
}

/// The versions after `from` up to `to`.
pub fn between(all: &[ReleaseNews], from: Version, to: Version) -> Vec<ReleaseNews> {
    all.iter()
        .filter(|r| r.number().is_some_and(|v| v > from && v <= to))
        .cloned()
        .collect()
}

// ---- from the files of the repository --------------------------------------------------------------

/// The news of `version` and of those before it, as much as the signed file can carry: whoever
/// skipped some versions reads of them too. Beyond that a version keeps its main things and loses
/// the list.
pub fn read(root: &Path, version: &str) -> anyhow::Result<Vec<ReleaseNews>> {
    let newest = Version::parse(version).with_context(|| format!("{version} is no version"))?;
    let text = |name: &str| {
        std::fs::read_to_string(root.join(name)).with_context(|| root.join(name).display().to_string())
    };
    let (en, ru) = (text("CHANGELOG.md")?, text("CHANGELOG.ru.md")?);
    let mut out: Vec<ReleaseNews> = Vec::new();
    let mut size = 0;
    for v in versions_of(&en) {
        if Version::parse(&v).is_none_or(|n| n > newest) {
            continue;
        }
        if out.len() == VERSIONS {
            break;
        }
        let mut one = read_one(root, &v, &en, &ru).with_context(|| format!("the news of {v}"))?;
        if !out.is_empty() {
            let Some(short) = fitted(one, NEWS_MAX.saturating_sub(size))? else { continue };
            one = short;
        }
        size += serde_json::to_string(&one)?.len();
        out.push(one);
    }
    ensure!(
        out.first().is_some_and(|r| r.version == version),
        "CHANGELOG.md says nothing about {version}"
    );
    ensure!(size <= NEWS_MAX, "the news take {size} bytes, there is room for {NEWS_MAX}");
    Ok(out)
}

/// The news as they fit into `room` bytes: whole, or the main things alone, or not at all.
fn fitted(mut one: ReleaseNews, room: usize) -> anyhow::Result<Option<ReleaseNews>> {
    if serde_json::to_string(&one)?.len() <= room {
        return Ok(Some(one));
    }
    (one.en, one.ru) = (Vec::new(), Vec::new());
    let fits = !one.highlights.is_empty() && serde_json::to_string(&one)?.len() <= room;
    Ok(fits.then_some(one))
}

fn read_one(root: &Path, version: &str, en: &str, ru: &str) -> anyhow::Result<ReleaseNews> {
    let (date, en) = sections_of(en, version);
    let (_, ru) = sections_of(ru, version);
    ensure!(!en.is_empty(), "CHANGELOG.md has no items");
    ensure!(!ru.is_empty(), "CHANGELOG.ru.md has no items");
    let mut news = ReleaseNews {
        version: version.to_owned(),
        date,
        en,
        ru,
        ..ReleaseNews::default()
    };
    // Versions before 2.4 have no story.
    let stories = root.join("docs/releases");
    let Ok(story) = std::fs::read_to_string(stories.join(format!("{version}.md"))) else {
        return Ok(news);
    };
    let story = Story::parse(&story, version);
    let pictures = root.join("docs/media/releases").join(version);
    let picture = |file: &str| PictureFile::measure(&pictures.join(file));
    news.cover = story.cover.as_deref().map(picture).transpose()?;
    let russian = std::fs::read_to_string(stories.join(format!("{version}.ru.md")))
        .map(|t| Russian::parse(&t))
        .unwrap_or_default();
    news.tagline = [story.tagline, russian.tagline];
    // The Russian page chooses the main things and their order; without it the first ones are.
    let main: Vec<(Feature, Words)> = if russian.features.is_empty() {
        story.features.into_iter().map(|f| (f, Words::default())).collect()
    } else {
        russian
            .features
            .into_iter()
            .map(|r| {
                let f = story.features.iter().find(|f| f.file == r.file).cloned();
                Ok((f.with_context(|| format!("{version}.md has no {}", r.file))?, r.words))
            })
            .collect::<anyhow::Result<_>>()?
    };
    for (f, ru) in main.into_iter().take(HIGHLIGHTS) {
        news.highlights.push(Main { picture: Some(picture(&f.file)?), en: f.words, ru });
    }
    news.check()?;
    Ok(news)
}

/// The versions a changelog tells of, as it orders them. "Next" is none.
fn versions_of(changelog: &str) -> Vec<String> {
    changelog
        .lines()
        .filter_map(|l| heading(l).map(|(v, _)| v))
        .filter(|v| Version::parse(v).is_some())
        .collect()
}

/// `## 2.6.0 — 2026-12-22`: the version and its day.
fn heading(line: &str) -> Option<(String, String)> {
    let mut words = line.strip_prefix("## ")?.split_whitespace();
    let version = words.next()?.trim_matches(['[', ']']).to_owned();
    let date = words
        .find(|w| w.len() == 10 && w.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
        .unwrap_or_default();
    Some((version, date.to_owned()))
}

/// The day of `version` and its changes by their headings. What stands over the first item (the
/// cover, the link to the story) is not a change.
pub fn sections_of(changelog: &str, version: &str) -> (String, Vec<Section>) {
    let mut out: Vec<Section> = Vec::new();
    let mut date = None;
    let mut title = String::new();
    for line in changelog.lines() {
        if line.starts_with("## ") {
            if date.is_some() {
                break;
            }
            date = heading(line).filter(|(v, _)| v == version).map(|(_, d)| d);
            continue;
        }
        if date.is_none() {
            continue;
        }
        if let Some(t) = line.strip_prefix("### ") {
            title = t.trim().to_owned();
            continue;
        }
        let text = line.trim();
        if let Some(item) = text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
            if out.last().is_none_or(|s| s.title != title) {
                out.push(Section { title: title.clone(), items: Vec::new() });
            }
            if let Some(s) = out.last_mut() {
                s.items.push(item.to_owned());
            }
        } else if line.starts_with(' ')
            && !text.is_empty()
            && let Some(item) = out.last_mut().and_then(|s| s.items.last_mut())
        {
            item.push(' ');
            item.push_str(text);
        }
    }
    for item in out.iter_mut().flat_map(|s| &mut s.items) {
        *item = marked(item);
    }
    (date.unwrap_or_default(), out)
}

/// The text without any marks.
pub fn plain(s: &str) -> String {
    marked(s).replace("**", "").replace('`', "")
}

/// Markdown and the little HTML of a story as text that still has `**bold**` and `` `code` ``.
fn marked(s: &str) -> String {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]*\)").expect("a pattern"));
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?[a-z]+[^>]*>").expect("a pattern"));
    let s = LINK.replace_all(s, "$1");
    let s = s.replace("<b>", "**").replace("</b>", "**");
    let s = TAG.replace_all(&s, "");
    let s = s.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// "Clear the journal," and what follows it: a name without its point, a sentence with a capital.
fn words(title: &str, text: &str) -> Words {
    Words {
        title: plain(title).trim_end_matches(['.', ',', ':']).to_owned(),
        text: upper_first(&marked(text)),
    }
}

#[derive(Clone)]
struct Feature {
    file: String,
    words: Words,
}

/// `docs/releases/<version>.md`: its title, the cover and the cells of its table. A drawn film (`slow.svg`) is shown in the
/// window by `slow.webp`, a drawn cover by `cover.png`.
struct Story {
    tagline: String,
    cover: Option<String>,
    features: Vec<Feature>,
}

impl Story {
    fn parse(text: &str, version: &str) -> Self {
        static CELL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?s)<td[^>]*>(.*?)</td>").expect("a pattern"));
        static NAME: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?s)<b>(.*?)</b>(.*)").expect("a pattern"));
        let ours = format!("../media/releases/{version}/");
        // GitHub plays a film as an SVG, the window cannot: it takes the picture of the same name beside it.
        let file = |s: &str, instead: &str| {
            let rest = &s[s.find(&ours)? + ours.len()..];
            let name = &rest[..rest.find(['"', ')'])?];
            Some(name.strip_suffix(".svg").map_or_else(|| name.to_owned(), |n| format!("{n}.{instead}")))
        };
        let features = CELL
            .captures_iter(text)
            .filter_map(|c| {
                let name = NAME.captures(c.get(1)?.as_str())?;
                Some(Feature {
                    file: file(&c[1], "webp")?,
                    words: words(&name[1], &name[2]),
                })
            })
            .collect();
        Story {
            tagline: tagline(text),
            cover: text.lines().find(|l| l.starts_with("![")).and_then(|l| file(l, "png")),
            features,
        }
    }
}

/// `# BoltTorrent 2.6: a window on your server`.
fn tagline(text: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix("# "))
        .and_then(|l| l.split_once(": "))
        .map_or_else(String::new, |(_, t)| upper_first(&plain(t)))
}

/// `docs/releases/<version>.ru.md`: the Russian words of the main things, and which they are:
///
/// ```text
/// # BoltTorrent 2.6: окно к вашему серверу
/// - `remote.png` **qBittorrent на сервере.** Впишите его адрес, и …
/// ```
#[derive(Default)]
struct Russian {
    tagline: String,
    features: Vec<Feature>,
}

impl Russian {
    fn parse(text: &str) -> Self {
        static LINE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^`([^`]+)`\s+\*\*(.+?)\*\*\s*(.*)$").expect("a pattern"));
        let mut items: Vec<String> = Vec::new();
        for l in text.lines() {
            if let Some(i) = l.strip_prefix("- ") {
                items.push(i.trim().to_owned());
            } else if l.starts_with(' ')
                && !l.trim().is_empty()
                && let Some(last) = items.last_mut()
            {
                last.push(' ');
                last.push_str(l.trim());
            }
        }
        Russian {
            tagline: tagline(text),
            features: items
                .iter()
                .filter_map(|i| {
                    let c = LINE.captures(i)?;
                    Some(Feature {
                        file: c[1].to_owned(),
                        words: words(&c[2], &c[3]),
                    })
                })
                .collect(),
        }
    }
}

impl PictureFile {
    pub fn measure(path: &Path) -> anyhow::Result<Self> {
        let name = path.display().to_string();
        let data = std::fs::read(path).with_context(|| name.clone())?;
        let (width, height) =
            measures(&data).with_context(|| format!("{name} is no PNG, WebP or JPEG"))?;
        Ok(PictureFile {
            file: path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
            size: data.len() as u64,
            sha256: hex::encode(Sha256::digest(&data)),
            width,
            height,
        })
    }
}

/// Width and height out of the head of a picture.
fn measures(d: &[u8]) -> Option<(u32, u32)> {
    let be = |at: usize| Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?));
    let le24 = |at: usize| Some(u32::from_le_bytes([*d.get(at)?, *d.get(at + 1)?, *d.get(at + 2)?, 0]));
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be(16)?, be(20)?));
    }
    if d.starts_with(b"RIFF") && d.get(8..12)? == b"WEBP" {
        return match d.get(12..16)? {
            b"VP8X" => Some((le24(24)? + 1, le24(27)? + 1)),
            b"VP8L" => {
                let b = u32::from_le_bytes(d.get(21..25)?.try_into().ok()?);
                Some(((b & 0x3fff) + 1, ((b >> 14) & 0x3fff) + 1))
            }
            b"VP8 " => {
                let side = |at: usize| Some(u32::from(u16::from_le_bytes([*d.get(at)?, *d.get(at + 1)?]) & 0x3fff));
                Some((side(26)?, side(28)?))
            }
            _ => None,
        };
    }
    if d.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        while *d.get(at)? == 0xff {
            let kind = *d.get(at + 1)?;
            let len = usize::from(u16::from_be_bytes([*d.get(at + 2)?, *d.get(at + 3)?]));
            // The frame headers; C4, C8 and CC are other things.
            if matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
                let side = |at: usize| Some(u32::from(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?])));
                return Some((side(at + 7)?, side(at + 5)?));
            }
            at += 2 + len;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    const LOG: &str = "# Changelog\n\n## Next\n\n- Not yet\n\n## 2.2.0 — 2027-01-10\n\n![Cover](x.png)\n\n**Hello.** [More](y.md)\n\n### New\n\n- **Updates**: BoltTorrent\n  updates `itself`\n- Second, see [the page](https://example.org)\n\n### Fixed\n\n- Third\n\n## 2.1.0 — 2026-12-16\n\n- Old\n";

    #[test]
    fn a_changelog_is_read_by_its_headings() {
        let (date, s) = sections_of(LOG, "2.2.0");
        assert_eq!(date, "2027-01-10");
        assert_eq!(s.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["New", "Fixed"]);
        assert_eq!(s[0].items, ["**Updates**: BoltTorrent updates `itself`", "Second, see the page"]);
        assert_eq!(plain(&s[0].items[0]), "Updates: BoltTorrent updates itself");
        let (date, s) = sections_of(LOG, "2.1.0");
        assert_eq!((date.as_str(), s.len(), s[0].title.as_str()), ("2026-12-16", 1, ""));
        assert!(sections_of(LOG, "2.1").1.is_empty() && sections_of(LOG, "Next").0.is_empty());
        assert_eq!(versions_of(LOG), ["2.2.0", "2.1.0"]);
    }

    #[test]
    fn a_story_gives_its_cells() {
        let s = Story::parse(
            "# BoltTorrent 2.2: it updates\n\n![A cover](../media/releases/2.2.0/cover.png)\n\n<table><tr>\n<td width=\"50%\"><img src=\"../media/releases/2.2.0/one.webp\" alt=\"x\"><br><b>Clear the list,</b> all of it. See <b>Settings</b> → A &amp; B.</td>\n<td>nothing here</td></tr></table>",
            "2.2.0",
        );
        assert_eq!((s.tagline.as_str(), s.cover.as_deref()), ("It updates", Some("cover.png")));
        assert_eq!(s.features.len(), 1);
        let f = &s.features[0];
        assert_eq!((f.file.as_str(), f.words.title.as_str()), ("one.webp", "Clear the list"));
        assert_eq!(f.words.text, "All of it. See **Settings** → A & B.");
        let r = Russian::parse("<!-- x -->\n# BoltTorrent 2.2: сам\n\n- `one.webp` **Список.** Весь\n  сразу\n- no\n");
        assert_eq!((r.tagline.as_str(), r.features.len()), ("Сам", 1));
        assert_eq!(r.features[0].words.text, "Весь сразу");
    }

    #[test]
    fn a_drawn_film_is_shown_by_the_picture_beside_it() {
        let s = Story::parse(
            "# BoltTorrent 2.2: hi\n\n![A cover](../media/releases/2.2.0/cover.svg)\n\n<td><img src=\"../media/releases/2.2.0/one.svg\" alt=\"x\"><br><b>One.</b> It moves.</td>\n<details><summary><picture><img src=\"../media/releases/2.2.0/two.svg\"></picture></summary><b>Two.</b> More.</details>",
            "2.2.0",
        );
        assert_eq!(s.cover.as_deref(), Some("cover.png"));
        // what opens under a line of the page is not among the main things
        assert_eq!(s.features.iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["one.webp"]);
    }

    /// The files of the repository themselves: a release cannot be made of a story nobody can read.
    #[test]
    fn the_news_of_2_6_are_read_from_the_repository() {
        let all = read(&root(), "2.6.0").unwrap();
        let v = &all[0];
        assert_eq!((v.version.as_str(), v.date.as_str()), ("2.6.0", "2026-12-22"));
        assert!((3..=HIGHLIGHTS).contains(&v.highlights.len()));
        for m in &v.highlights {
            assert!(!m.en.title.is_empty() && !m.en.text.is_empty());
            assert!(!m.ru.title.is_empty() && !m.ru.text.is_empty(), "{:?}", m.en.title);
        }
        assert_eq!(v.en.len(), v.ru.len(), "the changelogs have other headings");
        assert_eq!(all[1].version, "2.5.0");
        let news = News::of(&all);
        assert_eq!(news.list(true).len(), all.len());
        let cover = news.en[0].cover.clone().unwrap();
        assert!(cover.width > cover.height && cover.size > 10_000);
        assert_eq!(news.pictures()[0], cover);
        assert_ne!(news.list(true)[0].sections, news.list(false)[0].sections);
    }

    /// `news.json` is what `bolttorrent-sign news` makes of the repository now.
    #[test]
    fn the_program_carries_the_news_of_a_version() {
        let own = own();
        assert!(!own.is_empty(), "news.json is not readable");
        for r in own {
            r.check().unwrap();
        }
        assert_eq!(own, read(&root(), &own[0].version).unwrap(), "run bolttorrent-sign news");
        let last = Version::parse(&own[0].version).unwrap();
        assert_eq!(between(own, last, last), []);
        let before = Version::parse(&own[1].version).unwrap();
        assert_eq!(between(own, before, last), own[..1]);
    }

    /// A long version must not push the file over its size with the main things of an older one.
    #[test]
    fn an_older_version_gives_way() {
        let one = own().iter().find(|r| !r.highlights.is_empty() && !r.en.is_empty()).unwrap();
        let len = |r: &ReleaseNews| serde_json::to_string(r).unwrap().len();
        let main = ReleaseNews { en: Vec::new(), ru: Vec::new(), ..one.clone() };
        assert_eq!(fitted(one.clone(), len(one)).unwrap().as_ref(), Some(one));
        assert_eq!(fitted(one.clone(), len(one) - 1).unwrap().as_ref(), Some(&main));
        assert_eq!(fitted(one.clone(), len(&main) - 1).unwrap(), None);
        let bare = ReleaseNews { highlights: Vec::new(), ..one.clone() };
        assert_eq!(fitted(bare.clone(), len(&bare) - 1).unwrap(), None);
    }

    #[test]
    fn a_picture_is_measured_and_its_name_is_plain() {
        assert_eq!(measures(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x03\x20\0\0\x01\x90"), Some((800, 400)));
        assert_eq!(measures(b"<html>"), None);
        let good = PictureFile {
            file: "delete.webp".into(),
            size: 10,
            sha256: "ab".repeat(32),
            width: 4,
            height: 3,
        };
        good.check().unwrap();
        for bad in ["../x.png", "x.exe", ".png", "a/b.png", "a.b.png", "x"] {
            assert!(PictureFile { file: bad.into(), ..good.clone() }.check().is_err(), "{bad}");
        }
        assert!(PictureFile { size: 0, ..good.clone() }.check().is_err());
        assert!(PictureFile { sha256: "x".into(), ..good }.check().is_err());
    }
}
