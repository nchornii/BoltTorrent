//! The title of a release taken apart: its name, season and episode, date, and the marks of its
//! quality. And the way back: an RSS rule (`Rule`) that takes the releases like it, written in the
//! rule's own wildcards, so that it can be read and changed as any other.
//!
//! The name in a rule stands in quotation marks (`rss_match`): it is the whole name of the title,
//! so "Castle" takes neither "Castle of the North" nor "The Old Castle".

use std::sync::LazyLock;

use regex::Regex;

use crate::{
    rss::{RULE_SYNTAX, Rule},
    rss_match::{Expr, SmartFilter, default_smart_filters, matches_episode_filter, quoted},
};

/// What a mark of a title is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MarkKind {
    /// 1080p, 4K.
    Size,
    /// WEB-DL, BDRip.
    Source,
    /// x265, HEVC, HDR.
    Codec,
    /// The languages, or who gave the voices: Dub, MULTi, the last word behind the quality.
    Voice,
    /// Who made the release.
    Group,
    /// Any other word after the number of a release that is no film: "amd64", "DVD".
    Word,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub kind: MarkKind,
    /// As it stands in the title.
    pub text: String,
    /// As a rule looks for it.
    pub mask: String,
}

/// How the releases of a series are told apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// S01E04 or 1x04: the episode filter of a rule reads them.
    Episodes { season: u32, first: u32, last: u32, cross: bool },
    /// A whole season: S01, S01-S03.
    Season { first: u32, last: u32 },
    /// «Сезон 1 / Серии 1-8», "Season 1 Episode 4": the rule keeps to the season by its words.
    Words { season: Option<u32>, episodes: Option<(u32, u32)> },
    /// "[Group] Name - 05": the number alone.
    Number(u32),
    /// A show named by its date.
    Date,
    /// No series: a program or a system with its version.
    Version,
    /// No series: a name, maybe with a year.
    Plain,
}

/// From where a rule takes a series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    This,
    Next,
    /// From the first episode of this season; the later seasons too.
    Season,
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub name: String,
    pub year: Option<u32>,
    pub kind: Kind,
    pub marks: Vec<Mark>,
    /// The title as it came.
    title: String,
    /// The number, the season or the day as a rule looks for it ("S[0-9][0-9]"), where the episode
    /// filter cannot. True: it stands right behind the name.
    tail: Option<(String, bool)>,
    /// The words of the season, on their own: "Сезон??1[!0-9]".
    season: Option<String>,
    /// The same of any season: "Сезон??[0-9]".
    season_any: Option<String>,
    /// The smart filter knows this title's episode or date.
    counted: bool,
    /// The episode filter reads this title's episode (it does not between underscores).
    filtered: bool,
}

fn re(s: &str) -> Regex {
    Regex::new(s).expect("a fixed pattern")
}

/// A letter or a figure cannot stand right before or after a mark.
const L: &str = r"(?:^|[^\p{L}\p{N}])";
const R: &str = r"(?:[^\p{L}\p{N}]|$)";

static EPISODE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"(?i){L}(s(\d{{1,4}})[ ._-]?e(\d{{1,4}})(?:(?:[ ._-]{{0,2}}e|-)(\d{{1,4}}))*(?:v\d)?){R}"))
});
static CROSS: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"(?i){L}((\d{{1,2}})x(\d{{2,3}})(?:-(\d{{2,3}}))?){R}")));
static SEASON: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"(?i){L}(s(\d{{2,3}})(?:\s?-\s?s?(\d{{2,3}}))?){R}")));
static SEASON_WORD: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i){L}((?:season|сезон)[^\p{{L}}\p{{N}}]{{0,3}}(\d{{1,3}})|(\d{{1,3}})(?:-?(?:ый|ой|й|st|nd|rd|th))?\s(?:season|сезон)){R}"
    ))
});
static EPISODE_WORD: LazyLock<Regex> = LazyLock::new(|| {
    let what = r"(?:episodes?|сери[яиюй]|эпизоды?|выпуски?)";
    re(&format!(
        r"(?i){L}({what}[^\p{{L}}\p{{N}}]{{0,3}}(\d{{1,4}})(?:\s?-\s?(\d{{1,4}}))?|(\d{{1,4}})(?:\s?-\s?(\d{{1,4}}))?(?:-?[яй])?\s{what}){R}"
    ))
});
/// "Name - 05 [1080p]", "Name - 05v2.mkv".
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| re(r"\s[-–]\s(\d{2,4})(?:v\d)?\s*(?:[\[(]|$)"));
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"{L}((?:19|20)\d\d[. _-](?:0?[1-9]|1[0-2])[. _-](?:0?[1-9]|[12]\d|3[01])|(?:0?[1-9]|[12]\d|3[01])[._-](?:0?[1-9]|1[0-2])[._-](?:19|20)\d\d){R}"
    ))
});
/// A year follows a space, a dot or a bracket; one at the very start is a name ("1917", "2012").
static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"[^\p{L}\p{N}]((?:19|20)\d\d)(?:[^\p{L}\p{N}]|$)"));

/// The marks of the quality that end a name by themselves: sizes, sources, codecs.
pub(crate) const ENDS: [&str; 4] = [
    r"(?:4320|2160|1440|1080|720|576|540|480|360)[pi]",
    "[48]k|uhd",
    r"web-?dl-?rip|web[ ._-]?dl|web-?rip|blu-?ray|bd-?remux|bd-?rip|br-?rip|hdtv-?rip|hdtv|hd-?rip|dvd-?rip|dvd-?[59]|sat-?rip|tv-?rip|cam-?rip|telesync",
    r"[xh][ .]?26[45]|hevc|xvid|divx|av1|vp9",
];

/// Marks of the quality: what they are and how they are written, the longest first. The last word
/// says whether the mark ends a name by itself: "web" and "cam" are words of names too.
static MARKS: LazyLock<Vec<(MarkKind, Regex, bool)>> = LazyLock::new(|| {
    let m = |k, s: &str, ends| (k, re(&format!("(?i){L}({s}){R}")), ends);
    vec![
        m(MarkKind::Size, ENDS[0], true),
        m(MarkKind::Size, ENDS[1], true),
        m(MarkKind::Source, ENDS[2], true),
        m(MarkKind::Source, "web|remux|dvd|cam|ts", false),
        m(MarkKind::Codec, ENDS[3], true),
        m(MarkKind::Codec, r"avc|hdr10\+?|hdr|dv|10-?bit", false),
        m(
            MarkKind::Voice,
            r"дубляж|dub|mvo|dvo|avo|multi|rus|ukr|eng|ita|subs?",
            false,
        ),
    ]
});

/// Endings of files, never a part of a release's words.
static ENDING: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)(?:\.(?:torrent|mkv|mp4|avi|m4v|iso|img|zip|rar|7z|exe|dmg|epub|fb2|pdf|mp3|flac))+$")
});

/// A piece of a title as a rule's wildcard: letters and figures as they are, `?` for one other
/// character, `*` for several.
fn mask(text: &str) -> String {
    let mut out = String::new();
    let mut gap = 0;
    for c in text.chars() {
        if c.is_alphanumeric() {
            match gap {
                0 => {}
                _ if out.is_empty() => {}
                1 => out.push('?'),
                _ => out.push('*'),
            }
            gap = 0;
            out.push(c);
        } else {
            // "Harriet's" is "Harriets" elsewhere.
            gap += if matches!(c, '\'' | '’' | '`') { 2 } else { 1 };
        }
    }
    out
}

/// The same with `?` for each other character; `figures`: and `[0-9]` for each figure
/// ("S01.E" → "S[0-9][0-9]?E").
fn mask_exact(text: &str, figures: bool) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            c if figures && c.is_ascii_digit() => out.push_str(FIGURE),
            c => out.push(if c.is_alphanumeric() { c } else { '?' }),
        }
    }
    out
}

const FIGURE: &str = "[0-9]";

/// The words of a season or an episode with any number: "Сезон: 1" → "Сезон??[0-9]", "2-й сезон" →
/// "[0-9]?й?сезон".
fn mask_counted(text: &str) -> String {
    let figure = |c: char| c.is_ascii_digit();
    let text = match text.starts_with(figure) {
        true => &text[text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len()) - 1..],
        false => &text[..text.find(figure).map_or(text.len(), |i| i + 1)],
    };
    mask_exact(text, true)
}

/// The words of a name as two sources write it alike.
fn words(name: &str) -> Vec<String> {
    let words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.map(str::to_lowercase).collect()
}

/// The episode after `e`; the filter reads four figures.
fn next(e: u32) -> u32 {
    (e + 1).min(9999)
}

fn number(c: &regex::Captures, i: usize) -> Option<u32> {
    c.get(i)?.as_str().parse().ok()
}

/// A name for people: dots and underscores that stand for spaces become spaces, what was left of
/// brackets and dashes at its ends goes.
fn tidy(name: &str) -> String {
    let spaced = name.trim().contains(' ');
    let s: String = name
        .chars()
        .map(|c| if c == '_' || (c == '.' && !spaced) { ' ' } else { c })
        .collect();
    let ends = |c: char| c.is_whitespace() || "-–—/|:,;[({.".contains(c);
    // A closing bracket belongs to the name when its opening one does.
    let s = s.trim_matches(ends);
    let s = if s.contains('(') { s } else { s.trim_end_matches([')', ']']) };
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse(title: &str) -> Release {
    let whole = title.trim();
    let t = ENDING.replace(whole, "");
    let t: &str = &t;
    let mut marks: Vec<(usize, Mark)> = Vec::new();

    // "[Group] Name": who made it stands first.
    let mut from = 0;
    if t.starts_with('[')
        && let Some(end) = t.find(']')
    {
        let g = &t[1..end];
        let plain = !g.is_empty() && !EPISODE.is_match(g) && !SEASON.is_match(g) && !DATE.is_match(g);
        let said = MARKS.iter().any(|(_, r, _)| r.is_match(g));
        if plain && !said && !g.contains(',') && t[end + 1..].chars().any(char::is_alphanumeric) {
            from = end + 1;
            marks.push((0, Mark { kind: MarkKind::Group, text: g.trim().to_owned(), mask: mask(g) }));
        }
    }
    let body = &t[from..];

    // What tells the releases of a series apart, and where it stands.
    let mut at = body.len();
    let mut end = at;
    let mut kind = Kind::Plain;
    let (mut season, mut season_any) = (None, None);
    let mut tail_of: Option<String> = None;
    if let Some(c) = EPISODE.captures(body) {
        let (m, s, first) = (c.get(1).unwrap(), number(&c, 2).unwrap_or(1), number(&c, 3).unwrap_or(1));
        let last = number(&c, 4).filter(|l| *l > first && *l < first + 200).unwrap_or(first);
        (at, end) = (m.start(), m.end());
        kind = Kind::Episodes { season: s, first, last, cross: false };
        // Up to its «E»: the figures of the episode are the filter's business.
        let e = c.get(3).unwrap().start();
        tail_of = Some(mask_exact(&body[at..e], true));
    } else if let Some(c) = CROSS.captures(body) {
        let (m, s, first) = (c.get(1).unwrap(), number(&c, 2).unwrap_or(1), number(&c, 3).unwrap_or(1));
        let last = number(&c, 4).filter(|l| *l > first).unwrap_or(first);
        (at, end) = (m.start(), m.end());
        kind = Kind::Episodes { season: s, first, last, cross: true };
        tail_of = Some(mask_exact(&body[at..c.get(3).unwrap().start()], true));
    } else if let Some(c) = SEASON_WORD.captures(body) {
        let m = c.get(1).unwrap();
        (at, end) = (m.start(), m.end());
        // The season's own words, never the start of a longer number.
        let mut words = String::new();
        if m.as_str().starts_with(|c: char| c.is_ascii_digit()) && at > 0 {
            words.push_str("[!0-9]");
        }
        words.push_str(&mask_exact(m.as_str(), false));
        if m.as_str().ends_with(|c: char| c.is_ascii_digit()) && end < body.len() {
            words.push_str("[!0-9]");
        }
        season = Some(words);
        season_any = Some(mask_counted(m.as_str()));
        // Behind the season as a rule ("Season 2 Episode 7"), else before it.
        let eps = [(end, body.len()), (0, at)].into_iter().find_map(|(a, b)| {
            let e = EPISODE_WORD.captures(&body[a..b])?;
            let m = e.get(1)?;
            (at, end) = (at.min(a + m.start()), end.max(a + m.end()));
            Some(e)
        });
        let eps = eps.and_then(|e| {
            let first = number(&e, 2).or_else(|| number(&e, 4))?;
            Some((first, number(&e, 3).or_else(|| number(&e, 5)).unwrap_or(first)))
        });
        kind = Kind::Words { season: number(&c, 2).or_else(|| number(&c, 3)), episodes: eps };
    } else if let Some(c) = SEASON.captures(body) {
        let (m, first) = (c.get(1).unwrap(), number(&c, 2).unwrap_or(1));
        (at, end) = (m.start(), m.end());
        kind = Kind::Season { first, last: number(&c, 3).unwrap_or(first).max(first) };
        tail_of = Some(mask_exact(&body[at..c.get(2).unwrap().end()], true));
        // «[S02] серия 3»: the season in one way, the episode in another.
        if let Some(e) = EPISODE_WORD.captures(body)
            && let Some(first) = number(&e, 2).or_else(|| number(&e, 4))
        {
            let last = number(&e, 3).or_else(|| number(&e, 5)).unwrap_or(first);
            season = Some(mask_exact(&body[at..c.get(2).unwrap().end()], false));
            season_any = Some(mask_exact(&body[at..c.get(2).unwrap().end()], true));
            kind = Kind::Words { season: number(&c, 2), episodes: Some((first, last)) };
            tail_of = None;
            let e = e.get(1).unwrap();
            at = at.min(e.start());
            end = end.max(e.end());
        }
    } else if let Some(m) = DATE.captures(body).and_then(|c| c.get(1)) {
        (at, end) = (m.start(), m.end());
        kind = Kind::Date;
        tail_of = Some(mask_exact(m.as_str(), true));
    } else if let Some(c) = EPISODE_WORD.captures(body) {
        let m = c.get(1).unwrap();
        (at, end) = (m.start(), m.end());
        let first = number(&c, 2).or_else(|| number(&c, 4)).unwrap_or(1);
        let last = number(&c, 3).or_else(|| number(&c, 5)).unwrap_or(first);
        season_any = Some(mask_counted(m.as_str()));
        kind = Kind::Words { season: None, episodes: Some((first, last)) };
    } else if let Some(c) = NUMBER.captures(body) {
        let m = c.get(1).unwrap();
        // "Name - 2024 (…)" is a year.
        if !matches!(m.as_str().parse(), Ok(1900..=2099)) {
            (at, end) = (m.start(), m.end());
            kind = Kind::Number(m.as_str().parse().unwrap_or(0));
            // With its dash: "Name 2012" has none.
            let dash = body[..at].trim_end().chars().last().unwrap_or('-');
            tail_of = Some(format!("{dash}?{}", FIGURE.repeat(m.as_str().len())));
        }
    }

    // The quality's marks. One that can also be a word of a name counts only behind the name.
    let mut found: Vec<(usize, usize, MarkKind)> = Vec::new();
    for (k, r, ends) in MARKS.iter() {
        let mut look = 0;
        while let Some(m) = r.captures_at(body, look).and_then(|c| c.get(1)) {
            look = m.end();
            let (a, b) = (m.start(), m.end());
            let clear = !found.iter().any(|(x, y, _)| a < *y && b > *x);
            let named = a > 0 && body[..a].chars().any(char::is_alphanumeric);
            if clear && (*ends && (named || at < a) || a >= end) {
                found.push((a, b, *k));
            }
        }
    }
    let first_mark = found.iter().map(|f| f.0).min();
    let mut name_end = at.min(first_mark.unwrap_or(at));
    // The words that are marks only behind another one.
    for (k, r, _) in MARKS.iter().filter(|m| !m.2) {
        let mut look = name_end;
        while look < body.len()
            && let Some(m) = r.captures_at(body, look).and_then(|c| c.get(1))
        {
            look = m.end();
            let (a, b) = (m.start(), m.end());
            if a >= name_end && !found.iter().any(|(x, y, _)| a < *y && b > *x) {
                found.push((a, b, *k));
            }
        }
    }

    // The year: the last one before the marks, unless nothing is left of the name then.
    let mut year = None;
    let mut look = 0;
    while let Some(m) = YEAR.captures_at(body, look).and_then(|c| c.get(1)) {
        look = m.end() - 1;
        if m.start() >= name_end {
            break;
        }
        let y: u32 = m.as_str().parse().unwrap_or(0);
        if (1900..=2035).contains(&y) && body[..m.start()].chars().any(char::is_alphanumeric) {
            year = Some((m.start(), m.end(), y));
        }
    }
    if let (Kind::Plain, Some((_, e, _))) = (kind, year) {
        // Behind a year, and the bracket it stands in, there is no name any more.
        name_end = name_end.min(if body[e..].starts_with([')', ']']) { e + 1 } else { e });
    }

    // A program or a system: its version ends the name, the other words stay as marks.
    let mut version_words = Vec::new();
    if kind == Kind::Plain && year.is_none() && found.is_empty() {
        let mut seen = false;
        for (i, c) in body.char_indices() {
            // "x86_64" is one word.
            let starts = !body[..i].ends_with(|p: char| p.is_alphanumeric() || p == '.')
                && !body[..i].ends_with("x86_");
            if c.is_ascii_digit() && starts && seen {
                name_end = i;
                kind = Kind::Version;
                tail_of = Some(FIGURE.into());
                let rest = body[i..].split(|c: char| c.is_whitespace() || "-()[],".contains(c)).skip(1);
                version_words = rest
                    .filter(|w| w.chars().any(char::is_alphabetic))
                    .take(4)
                    .map(|w| Mark { kind: MarkKind::Word, text: w.into(), mask: mask_exact(w, false) })
                    .collect();
                break;
            }
            seen |= c.is_alphabetic();
        }
    }

    // "Имя / Name / Сезон 1": one of the names is enough, the first.
    let named = &body[..name_end.min(body.len())];
    let one = named.split(" / ").find(|n| n.chars().any(char::is_alphanumeric)).unwrap_or("");
    let mut name = tidy(one);
    let mut close = false;
    if name.is_empty() {
        // The number comes first: the name is what follows, up to the marks.
        let to = found.iter().map(|f| f.0).filter(|a| *a > end).min().unwrap_or(body.len());
        let after = &body[end.min(to)..to];
        name = tidy(after.split(" / ").find(|n| n.chars().any(char::is_alphanumeric)).unwrap_or(""));
    } else {
        // Between them may be a second name.
        let start = named.find(one).unwrap_or(0) + one.len();
        let stop = if kind == Kind::Version { name_end } else { at };
        close = body.get(start..stop).is_none_or(|b| !b.chars().any(char::is_alphanumeric));
    }

    // "-GROUP" at the very end, behind at least one mark; "MVO (Studio)": one word there is whose
    // voices it has.
    found.sort_unstable_by_key(|f| f.0);
    let after = found.iter().map(|f| f.1).max().unwrap_or(0);
    let last = body[after..].trim_matches(|c: char| c.is_whitespace() || "()[].,".contains(c));
    if after > 0
        && (2..=24).contains(&last.chars().count())
        && last.chars().all(|c| c.is_alphanumeric() || c == '_')
        && last.chars().any(char::is_alphabetic)
    {
        let i = after + body[after..].find(last).unwrap_or(0);
        marks.push((i, Mark { kind: MarkKind::Voice, text: last.into(), mask: mask_exact(last, false) }));
    } else if after > 0
        && !marks.iter().any(|m| m.1.kind == MarkKind::Group)
        && let Some(i) = body.rfind('-').filter(|i| *i >= after)
    {
        let g = &body[i + 1..];
        let ok = (2..=24).contains(&g.chars().count())
            && g.chars().all(|c| c.is_alphanumeric() || c == '_')
            && g.chars().any(char::is_alphabetic);
        if ok {
            marks.push((i, Mark { kind: MarkKind::Group, text: g.into(), mask: mask_exact(g, false) }));
        }
    }
    for (a, b, k) in found {
        let text = &body[a..b];
        let mark = Mark { kind: k, text: text.to_owned(), mask: mask(text) };
        if !marks.iter().any(|m| m.1.mask.eq_ignore_ascii_case(&mark.mask)) {
            marks.push((a, mark));
        }
    }
    let order = |k: MarkKind| match k {
        MarkKind::Size => 0,
        MarkKind::Source => 1,
        MarkKind::Codec => 2,
        MarkKind::Voice => 3,
        MarkKind::Word => 4,
        MarkKind::Group => 5,
    };
    marks.sort_by_key(|m| (order(m.1.kind), m.0));
    let marks = marks.into_iter().map(|m| m.1).chain(version_words).collect();
    let counted = memory(whole).is_some()
        && matches!(kind, Kind::Episodes { .. } | Kind::Date);
    let filtered = match kind {
        Kind::Episodes { season, first, .. } => matches_episode_filter(&format!("{season}x{first};"), whole),
        _ => false,
    };
    Release {
        name,
        year: year.map(|y| y.2),
        kind,
        marks,
        title: whole.to_owned(),
        tail: tail_of.map(|t| (t, close)),
        season,
        season_any,
        counted,
        filtered,
    }
}

/// The episode or the day of a title as a rule's memory keeps it ("1x2", "2026.12.11").
pub fn memory(title: &str) -> Option<String> {
    SmartFilter::new(&default_smart_filters()).ok()?.episode(title)
}

impl Release {
    /// New releases of it are episodes or seasons.
    pub fn is_series(&self) -> bool {
        !matches!(self.kind, Kind::Version | Kind::Plain)
    }

    /// The places a rule can start from, the usual one first when the release is not had yet.
    pub fn starts(&self) -> Vec<Start> {
        match self.kind {
            Kind::Episodes { .. } if !self.filtered => vec![Start::All],
            Kind::Episodes { season, .. } if season > 1 => {
                vec![Start::This, Start::Next, Start::Season, Start::All]
            }
            Kind::Episodes { .. } => vec![Start::This, Start::Next, Start::Season],
            Kind::Words { season: Some(_), .. } => vec![Start::Season, Start::All],
            _ => vec![Start::All],
        }
    }

    /// "S01E05" (or "1x05") of the episode a rule would start from.
    pub fn episode(&self, from: Start) -> Option<String> {
        let Kind::Episodes { season, first, last, cross } = self.kind else {
            return None;
        };
        let e = match from {
            Start::This => first,
            Start::Next => next(last),
            _ => return None,
        };
        Some(if cross { format!("{season}x{e:02}") } else { format!("S{season:02}E{e:02}") })
    }

    pub fn season_number(&self) -> Option<u32> {
        match self.kind {
            Kind::Episodes { season, .. } => Some(season),
            Kind::Season { first, .. } => Some(first),
            Kind::Words { season, .. } => season,
            _ => None,
        }
    }

    /// The marks a rule keeps to at first: the picture's size, the words of a version, and any
    /// other mark by which this feed gives the same episode twice.
    pub fn usual_marks(&self, others: &[Release]) -> Vec<bool> {
        let same = |o: &&Release| {
            self.kind != Kind::Plain && o.kind == self.kind && words(&o.name) == words(&self.name)
        };
        let twins: Vec<&Release> = others.iter().filter(same).collect();
        let has = |o: &Release, m: &Mark| o.marks.iter().any(|x| x.mask.eq_ignore_ascii_case(&m.mask));
        // Those of the same size only: another size is told by the size.
        let size = |r: &Release| -> Vec<String> {
            let of = r.marks.iter().filter(|m| m.kind == MarkKind::Size);
            of.map(|m| m.mask.to_lowercase()).collect()
        };
        let mine = size(self);
        self.marks
            .iter()
            .map(|m| match m.kind {
                MarkKind::Size | MarkKind::Word => true,
                MarkKind::Group => false,
                _ => twins.iter().any(|o| size(o) == mine && !has(o, m)),
            })
            .collect()
    }

    /// The words of a rule that hold it to the name `typed`.
    fn held(&self, typed: &str) -> Vec<String> {
        // The end of the title's own name: a site wrote something before it, which stays.
        let own = words(&self.name).ends_with(&words(typed));
        let name = quoted(if own { &self.name } else { typed });
        // The episode filter reads the numbers of most series.
        let held = match self.tail.as_ref().filter(|_| !self.filtered) {
            Some((t, true)) => vec![format!("{name}{t}")],
            Some((t, false)) => vec![name, t.clone()],
            None => vec![name],
        };
        // A title whose name could not be told from the rest is still what the rule is made of.
        let reads = |w: &String| Expr::new(w, false, "").is_ok_and(|e| e.any(&self.title));
        match own && !held.iter().all(reads) {
            true => vec![mask(typed)],
            false => held,
        }
    }

    /// The rule that takes the releases like this one. `name`: as the user left it (this one's
    /// name: the title's own words); `picked`: the marks it keeps to, by their places in `marks`.
    /// Without a name it is no rule: it has neither a name nor words, and is off.
    pub fn rule(&self, name: &str, picked: &[bool], from: Start) -> Rule {
        let name = name.trim();
        if quoted(name).is_empty() {
            return Rule { syntax: RULE_SYNTAX, ..Default::default() };
        }
        let mut words = self.held(name);
        let season = if from == Start::All { &self.season_any } else { &self.season };
        words.extend(season.clone().or_else(|| self.season_any.clone()));
        let on = self.marks.iter().zip(picked.iter().chain(std::iter::repeat(&false)));
        words.extend(on.filter(|(_, on)| **on).map(|(m, _)| m.mask.clone()));
        let episode_filter = match (self.kind, from) {
            _ if !self.filtered => String::new(),
            (Kind::Episodes { season, first, .. }, Start::This) => format!("{season}x{first}-;"),
            (Kind::Episodes { season, last, .. }, Start::Next) => format!("{season}x{}-;", next(last)),
            (Kind::Episodes { season, .. }, Start::Season) => format!("{season}x0-;"),
            (Kind::Episodes { .. }, Start::All) => "1x0-;".into(),
            _ => String::new(),
        };
        Rule {
            name: name.to_owned(),
            enabled: true,
            must_contain: words.join(" "),
            // A pack of a season, never its episodes one by one.
            must_not_contain: match self.kind {
                Kind::Season { .. } => "s??e".into(),
                _ => String::new(),
            },
            episode_filter,
            smart_filter: self.counted,
            syntax: RULE_SYNTAX,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests;
