//! How an RSS download rule judges an article, as qBittorrent 5.3 does it
//! (`rss_autodownloadrule.cpp`): "must contain" / "must not contain" with wildcards or a regular
//! expression, the episode filter (`1x2;8-15;5;30-;`), the smart episode filter with its global
//! expressions and the REPACK/PROPER exception, and "ignore subsequent matches for N days".
//!
//! BoltTorrent's older rules wrote a regular expression between slashes (`/show\.s01/`); that still
//! works when "use regular expressions" is off.
//!
//! One word is BoltTorrent's own: a name in quotation marks. `"Ted"` is the whole name a title
//! begins with, so it leaves "Wanted", "After Ted" and "Ted Lasso"; qBittorrent's wildcards cannot
//! say that, and `rss_qb` writes it as a regular expression there.

use std::{collections::HashMap, sync::LazyLock};

use anyhow::{Context, bail};
use parking_lot::Mutex;
use regex::{Regex, RegexBuilder};

/// qBittorrent's default expressions of the smart episode filter (s01e01, 01x01, 2017.01.01,
/// 01.01.2017).
pub const DEFAULT_SMART_FILTERS: [&str; 4] = [
    r"s(\d+)e(\d+)",
    r"(\d+)x(\d+)",
    r"(\d{4}[.\-]\d{1,2}[.\-]\d{1,2})",
    r"(\d{1,2}[.\-]\d{1,2}[.\-]\d{4})",
];

pub fn default_smart_filters() -> Vec<String> {
    DEFAULT_SMART_FILTERS
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

fn build(pattern: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .size_limit(1 << 20)
        .build()
}

/// A wildcard (`*` any text, `?` one character, `[...]` a set) as an unanchored expression.
pub fn wildcard_to_regex(w: &str) -> String {
    let mut out = String::with_capacity(w.len() + 8);
    let chars: Vec<char> = w.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' => out.push_str(".*"),
            '?' => out.push('.'),
            '[' => {
                // a set up to its closing bracket; a lone `[` is a plain character. As in Qt's
                // wildcards, a `]` right after `[` (or `[!`) is a member, not the end.
                let mut start = i + 1;
                let negated = chars.get(start) == Some(&'!');
                if negated {
                    start += 1;
                }
                let search_from = if chars.get(start) == Some(&']') {
                    start + 1
                } else {
                    start
                };
                if search_from <= chars.len()
                    && let Some(end) = chars[search_from..]
                        .iter()
                        .position(|&c| c == ']')
                        .map(|e| e + search_from)
                    && end > start
                {
                    out.push('[');
                    if negated {
                        out.push('^');
                    }
                    for &c in &chars[start..end] {
                        // inside the set every character is itself (a range's `-` excepted)
                        if matches!(c, '\\' | '[' | ']' | '&' | '~') {
                            out.push('\\');
                        }
                        out.push(c);
                    }
                    out.push(']');
                    i = end + 1;
                    continue;
                }
                out.push_str(r"\[");
            }
            c => out.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    out
}

// ---- a name in quotation marks --------------------------------------------------------------------

// The pieces of the expression a name becomes. Exported rules hold them (`rss_qb`), and are known by
// them when they come back: a change here must still read the old ones.

/// Neither a letter nor a figure.
const SIGN: &str = r"[^\p{L}\p{N}]";
/// What may stand before the name: another name of it and a slash, what is in brackets (who made the
/// release, the site), the number of the episode or its day.
pub(crate) const NAME_FROM: &str = concat!(
    r"^(?:.*(?:\s[/|]|[/|]\s))?",
    r"(?:\[[^\]]*\]|\([^)]*\)|\{[^}]*\}|【[^】]*】|[^\p{L}\p{N}])*",
    r"(?:(?:s[0-9]{1,4}(?:[ ._-]{0,2}e[0-9]{1,4})+|[0-9]{1,2}x[0-9]{2,3}|[0-9]{1,4}[._-][0-9]{1,2}[._-][0-9]{1,4})[^\p{L}\p{N}]+)?",
);
/// What may follow it: nothing, a bracket that opens or a slash, the year, the season and episode, the quality.
pub(crate) static NAME_TO: LazyLock<String> = LazyLock::new(|| {
    let quality = crate::release::ENDS.join("|");
    format!(
        concat!(
            r"(?:{0}*(?:$|[/|(\[{{【])|{0}+(?:(?:19|20)[0-9]{{2}}",
            r"|s[0-9]{{1,4}}(?:[ ._-]{{0,2}}e[0-9]{{1,4}})*(?:v[0-9])?|ep?[ .]?[0-9]{{1,4}}|[0-9]{{1,2}}x[0-9]{{2,3}}",
            r"|[0-9]{{1,4}}(?:\s?-\s?[0-9]{{1,4}})?(?:-?(?:ый|ой|ая|й|я|st|nd|rd|th))?\s(?:season|сезон|сери[яи]|эпизод|выпуск)",
            r"|seasons?|сезоны?|episodes?|сери[яи]|эпизоды?|выпуски?|{1})(?:{0}|$))",
        ),
        SIGN, quality
    )
});
/// After a name that ends with its year any other word may follow.
pub(crate) const NAME_TO_YEAR: &str = r"(?:[^\p{L}\p{N}]|$)";
/// Between two words of a name: any signs, or none where one of them wrote an apostrophe.
pub(crate) const NAME_GAP: &str = r"[^\p{L}\p{N}]+";
pub(crate) const NAME_APOSTROPHE: &str = r"[^\p{L}\p{N}]*";
/// Between a name and the wildcard held to it (as `NAME_GAP`, written so that the two differ).
pub(crate) const NAME_TAIL: &str = r"[^\p{L}\p{N}]{1,}";

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | '‘' | '`')
}

/// The words of a name; true before one that an apostrophe parts from the one before it.
fn name_words(name: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut gap = String::new();
    for c in name.chars() {
        if !c.is_alphanumeric() {
            gap.push(c);
            continue;
        }
        match out.last_mut() {
            Some(w) if gap.is_empty() => w.1.push(c),
            _ => out.push((!out.is_empty() && gap.chars().all(is_apostrophe), c.into())),
        }
        gap.clear();
    }
    out
}

/// A name written as a word of a box; "" when there is nothing to read in it.
pub fn quoted(name: &str) -> String {
    match name.chars().any(char::is_alphanumeric) {
        true => format!("\"{}\"", name.replace('"', " ").trim()),
        false => String::new(),
    }
}

/// The name of a word in quotation marks, and the wildcard held to it.
pub fn name_of(word: &str) -> Option<(&str, &str)> {
    let (name, rest) = word.strip_prefix('"')?.split_once('"')?;
    name.chars().any(char::is_alphanumeric).then_some((name, rest))
}

/// The expression of a name with the wildcard held to it.
pub(crate) fn name_regex(name: &str, rest: &str) -> String {
    let words = name_words(name);
    let mut out = NAME_FROM.to_owned();
    for (n, (apostrophe, w)) in words.iter().enumerate() {
        if n > 0 {
            out.push_str(if *apostrophe { NAME_APOSTROPHE } else { NAME_GAP });
        }
        out.push_str(&regex::escape(w));
    }
    let year = |w: &str| w.len() == 4 && w.parse().is_ok_and(|y| (1900..=2099).contains(&y));
    match rest {
        "" if words.len() > 1 && words.last().is_some_and(|w| year(&w.1)) => out.push_str(NAME_TO_YEAR),
        "" => out.push_str(&NAME_TO),
        rest => {
            out.push_str(NAME_TAIL);
            out.push_str(&wildcard_to_regex(rest));
        }
    }
    out
}

/// `name_regex` ready to use. It takes a while to build (letters of every script, many times over),
/// and a rule is read at each drawing of its page: the last ones are kept.
fn build_name(name: &str, rest: &str) -> Result<Regex, regex::Error> {
    static KEPT: LazyLock<Mutex<HashMap<String, Regex>>> = LazyLock::new(Mutex::default);
    let pattern = name_regex(name, rest);
    if let Some(re) = KEPT.lock().get(&pattern) {
        return Ok(re.clone());
    }
    let re = RegexBuilder::new(&pattern).case_insensitive(true).size_limit(64 << 20).build()?;
    let mut kept = KEPT.lock();
    if kept.len() >= 500 {
        kept.clear();
    }
    kept.insert(pattern, re.clone());
    Ok(re)
}

/// Where the name in quotation marks that begins at `chars[i]` ends (behind its last mark).
fn name_end(chars: &[(usize, char)], i: usize) -> Option<usize> {
    let first = i == 0 || chars[i - 1].1 == '|' || chars[i - 1].1.is_whitespace();
    if !first || chars.get(i)?.1 != '"' {
        return None;
    }
    let len = chars[i + 1..].iter().position(|x| x.1 == '"')?;
    let name = &chars[i + 1..i + 1 + len];
    name.iter().any(|x| x.1.is_alphanumeric()).then_some(i + len + 2)
}

/// Whether a box has a name in quotation marks.
pub fn has_name(text: &str) -> bool {
    !is_slashed(text.trim()) && split_alternatives(text).into_iter().flat_map(words_of).any(|w| name_of(w).is_some())
}

/// The words of one alternative: parted by spaces, but for those of a name in quotation marks.
pub fn words_of(alt: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = alt.char_indices().collect();
    let mut out = Vec::new();
    let (mut from, mut i) = (0, 0);
    while i < chars.len() {
        if let Some(end) = name_end(&chars, i) {
            i = end;
            continue;
        }
        let (at, c) = chars[i];
        if c.is_whitespace() {
            out.push(&alt[from..at]);
            from = at + c.len_utf8();
        }
        i += 1;
    }
    out.push(&alt[from..]);
    out.retain(|w| !w.is_empty());
    out
}

/// A piece of plain text as a wildcard that matches exactly it: `*`, `?`, `[`, `]`, `|` and `"`
/// each go into a set of their own (`[*]`, `[[]`, `[]]`...).
pub fn escape_wildcard(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '*' | '?' | '[' | ']' | '|' | '"' => {
                out.push('[');
                out.push(c);
                out.push(']');
            }
            c => out.push(c),
        }
    }
    out
}

/// `text` split at each `|` that is neither inside a `[...]` set nor in a name in quotation marks.
pub fn split_alternatives(text: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let (mut from, mut i) = (0usize, 0usize);
    while i < chars.len() {
        if let Some(end) = name_end(&chars, i) {
            i = end;
            continue;
        }
        let (pos, c) = chars[i];
        if c == '[' {
            // skip a whole set, read as `wildcard_to_regex` reads it
            let mut j = i + 1;
            if chars.get(j).map(|x| x.1) == Some('!') {
                j += 1;
            }
            if chars.get(j).map(|x| x.1) == Some(']') {
                j += 1;
            }
            if let Some(end) = chars[j.min(chars.len())..].iter().position(|x| x.1 == ']') {
                i = j + end + 1;
                continue;
            }
        } else if c == '|' {
            out.push(&text[from..pos]);
            from = pos + 1;
        }
        i += 1;
    }
    out.push(&text[from..]);
    out
}

enum Alt {
    /// An empty alternative ("a|") matches every title, as in qBittorrent.
    Any,
    Regex(Regex),
    /// Every wildcard must be found, in any order.
    All(Vec<Regex>),
}

impl Alt {
    fn is_match(&self, title: &str) -> bool {
        match self {
            Alt::Any => true,
            Alt::Regex(r) => r.is_match(title),
            Alt::All(ws) => ws.iter().all(|w| w.is_match(title)),
        }
    }
}

/// A compiled "must contain" or "must not contain"; no alternatives = no condition.
pub struct Expr(Vec<Alt>);

impl Expr {
    /// `use_regex`: the whole text is one expression. Otherwise `|` separates alternatives and
    /// spaces separate wildcards that must all be found, `"..."` is the whole name of the title;
    /// BoltTorrent's old `/regex/` is one expression too.
    pub fn new(text: &str, use_regex: bool, what: &str) -> anyhow::Result<Self> {
        let t = text.trim();
        if t.is_empty() {
            return Ok(Self(Vec::new()));
        }
        if use_regex || is_slashed(t) {
            let p = if use_regex { t } else { &t[1..t.len() - 1] };
            let re = build(p)
                .with_context(|| format!("\"{what}\" is not a valid regular expression"))?;
            return Ok(Self(vec![Alt::Regex(re)]));
        }
        let mut alts = Vec::new();
        for alt in split_alternatives(t) {
            let words = words_of(alt);
            if words.is_empty() {
                alts.push(Alt::Any);
                continue;
            }
            let mut res = Vec::with_capacity(words.len());
            for w in words {
                let re = match name_of(w) {
                    Some((name, rest)) => build_name(name, rest),
                    None => build(&wildcard_to_regex(w)),
                };
                res.push(re.with_context(|| format!("\"{what}\": the wildcard {w} is not valid"))?);
            }
            alts.push(Alt::All(res));
        }
        Ok(Self(alts))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Any alternative matches.
    pub fn any(&self, title: &str) -> bool {
        self.0.iter().any(|a| a.is_match(title))
    }
}

/// BoltTorrent's own older way to write an expression: between slashes.
pub fn is_slashed(t: &str) -> bool {
    t.len() >= 2 && t.starts_with('/') && t.ends_with('/')
}

// ---- the episode filter ------------------------------------------------------------------------

/// Whether the text is an episode filter qBittorrent accepts: a season, `x`, then episodes, each
/// ending with `;` (`1x2;8-15;5;30-;`). Empty is no filter and is fine.
pub fn valid_episode_filter(f: &str) -> bool {
    let f = f.trim();
    if f.is_empty() {
        return true;
    }
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\d{1,4}[xX](\d{1,4}(-(\d{1,4})?)?;)+$").expect("a fixed pattern")
    })
    .is_match(f)
}

/// The number at the start of `s` as qBittorrent's `toInt` reads it (0 when there is none).
fn int(s: &str) -> i64 {
    s.parse().unwrap_or(0)
}

/// Whether a title passes the episode filter (qBittorrent's `matchesEpisodeFilterExpression`).
pub fn matches_episode_filter(filter: &str, title: &str) -> bool {
    let filter = filter.trim();
    if filter.is_empty() {
        return true;
    }
    let Some((season, rest)) = filter.split_once(['x', 'X']) else {
        return false;
    };
    if season.is_empty()
        || season.len() > 4
        || !season.chars().all(|c| c.is_ascii_digit())
        || !rest.ends_with(';')
    {
        return false;
    }
    let season_ours = int(season);
    for ep in rest.split(';') {
        if ep.is_empty() {
            continue;
        }
        // leading zeros go, but all zeros is episode zero
        let mut ep = ep;
        while ep.len() > 1 && ep.starts_with('0') {
            ep = &ep[1..];
        }
        if ep.contains('-') {
            let p1 = build(r"\bs0?(\d{1,4})[ -_\.]?e(0?\d{1,4})(?:\D|\b)").expect("fixed");
            let p2 = build(r"\b(\d{1,4})x(0?\d{1,4})(?:\D|\b)").expect("fixed");
            let Some(c) = p1.captures(title).or_else(|| p2.captures(title)) else {
                continue;
            };
            let season_theirs = int(&c[1]);
            let ep_theirs = int(&c[2]);
            if let Some(from) = ep.strip_suffix('-') {
                let from = int(from);
                if (season_theirs == season_ours && ep_theirs >= from)
                    || season_theirs > season_ours
                {
                    return true;
                }
            } else {
                let (a, b) = ep.split_once('-').unwrap_or((ep, ep));
                let (a, b) = (int(a), int(b));
                if a > b {
                    continue;
                }
                if season_theirs == season_ours && a <= ep_theirs && ep_theirs <= b {
                    return true;
                }
            }
        } else {
            let p = format!(
                r"\b(?:s0?{season}[ -_\.]?e0?{ep}|{season}x0?{ep})(?:\D|\b)",
                season = regex::escape(season),
                ep = regex::escape(ep)
            );
            if build(&p).is_ok_and(|r| r.is_match(title)) {
                return true;
            }
        }
    }
    false
}

// ---- the smart episode filter -------------------------------------------------------------------

/// The global expressions of the smart filter as one (qBittorrent's `computeSmartFilterRegex`).
pub struct SmartFilter(Option<Regex>);

impl SmartFilter {
    pub fn new(filters: &[String]) -> anyhow::Result<Self> {
        let parts: Vec<&str> = filters
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            return Ok(Self(None));
        }
        let pattern = format!(r"(?:_|\b)(?:{})(?:_|\b)", parts.join(")|(?:"));
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(true)
            .ignore_whitespace(true)
            .size_limit(1 << 20)
            .build()
            .context("The smart episode filter has an invalid expression")?;
        Ok(Self(Some(re)))
    }

    /// The episode a title is about ("1x2" for S01E02, "2026.12.11" for a date), or None.
    pub fn episode(&self, title: &str) -> Option<String> {
        let re = self.0.as_ref()?;
        let c = re.captures(title)?;
        let parts: Vec<String> = c
            .iter()
            .skip(1)
            .flatten()
            .map(|m| m.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.parse::<i32>()
                    .map_or_else(|_| s.to_owned(), |n| n.to_string())
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join("x"))
    }

    /// qBittorrent's `matchesSmartEpisodeFilter`: None = refused (this episode was taken
    /// already); Some(episodes to remember when the article is taken).
    pub fn check(&self, previous: &[String], title: &str, repacks: bool) -> Option<Vec<String>> {
        let Some(ep) = self.episode(title) else {
            return Some(Vec::new());
        };
        if !previous.contains(&ep) {
            return Some(vec![ep]);
        }
        if !repacks {
            return None;
        }
        let upper = title.to_uppercase();
        let (repack, proper) = (upper.contains("REPACK"), upper.contains("PROPER"));
        if !repack && !proper {
            return None;
        }
        let full = format!(
            "{ep}{}{}",
            if repack { "-REPACK" } else { "" },
            if proper { "-PROPER" } else { "" }
        );
        if previous.contains(&full) {
            return None;
        }
        let mut out = vec![full];
        if repack && proper {
            out.push(format!("{ep}-REPACK"));
            out.push(format!("{ep}-PROPER"));
        }
        Some(out)
    }
}

/// Checks the expressions of the smart filter before they are kept.
pub fn validate_smart_filters(filters: &[String]) -> anyhow::Result<()> {
    for f in filters.iter().map(|f| f.trim()).filter(|f| !f.is_empty()) {
        if let Err(e) = build(f) {
            bail!("\"{f}\" is not a valid regular expression: {e}");
        }
    }
    SmartFilter::new(filters).map(drop)
}

/// "Ignore subsequent matches for N days": false while the last match is less than `days` old
/// at the article's date.
pub fn outside_ignore_window(days: u32, last_match: Option<u64>, article_unix: u64) -> bool {
    match last_match {
        Some(last) if days > 0 => article_unix >= last.saturating_add(u64::from(days) * 86_400),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(text: &str, re: bool) -> Expr {
        Expr::new(text, re, "x").unwrap()
    }

    #[test]
    fn wildcards_spaces_and_alternatives() {
        let m = e("show s01", false);
        assert!(m.any("The.Show.S01E02.1080p"));
        assert!(!m.any("The.Show.S02E01"));
        // order of the words does not matter; `*` and `?` are wildcards
        assert!(e("1080p show", false).any("The.Show.S01E02.1080p"));
        assert!(e("show*1080p", false).any("The.Show.S01E02.1080p"));
        assert!(!e("1080p*show", false).any("The.Show.S01E02.1080p"));
        assert!(e("s0?e02", false).any("The.Show.S01E02"));
        assert!(e("[0-9]080p", false).any("x 1080p"));
        assert!(e("x[!y]z", false).any("xaz") && !e("x[!y]z", false).any("xyz"));
        // `|` is OR, an empty alternative matches all
        let alt = e("720p|cam", false);
        assert!(alt.any("A 720p") && alt.any("A CAM") && !alt.any("A 1080p"));
        assert!(e("nothing|", false).any("whatever"));
        // dots and brackets are plain characters
        assert!(e("a.b", false).any("a.b") && !e("a.b", false).any("axb"));
        assert!(e("фильм", false).any("Новый ФИЛЬМ 2026"));
        assert!(e("", false).is_empty());
    }

    #[test]
    fn a_name_in_quotation_marks_is_the_whole_name() {
        let m = e(r#""Mr. Lamp" 1080p"#, false);
        for yes in ["Mr. Lamp S01E04 1080p", "mr.lamp.1080p", "[x] Mr_Lamp (2012) 1080p", "A / Mr Lamp / 1080p"] {
            assert!(m.any(yes), "{yes}");
        }
        for no in ["Old Mr. Lamp 1080p", "Mr. Lampion 1080p", "Mr. Lamp Two 1080p", "Mr. Lamp 720p", "MrLamp 1080p"] {
            assert!(!m.any(no), "{no}");
        }
        // an apostrophe may be left out, other signs may not
        let m = e(r#""Harriet's Web""#, false);
        assert!(m.any("Harriets.Web") && m.any("Harriet’s Web [x]") && !m.any("Harriet of the Web"));
        // what is held to it, `|` and brackets inside it, other words and alternatives beside it
        let m = e(r#"iso "Mint"[0-9]"#, false);
        assert!(m.any("mint-22.iso") && !m.any("Mint Old 22.iso") && !m.any("Peppermint 22.iso"));
        let m = e(r#"cam|"A|B [c" web"#, false);
        assert!(m.any("x cam") && m.any("A|B [c / web") && !m.any("B [c / web"));
        assert_eq!(words_of(r#" "a b"?c  d "e" "#), [r#""a b"?c"#, "d", r#""e""#]);
        // a mark that opens no name is itself, as before
        for (text, title) in [(r#"12" vinyl"#, r#"A 12" vinyl"#), (r#""half"#, r#"a "half b"#), (r#"x"y"z"#, r#"ax"y"z"#)] {
            assert!(e(text, false).any(title), "{text}");
        }
        assert!(!e(r#""""#, false).any("anything"));
        assert_eq!(quoted(r#" The "One" "#), r#""The  One""#);
        assert_eq!(quoted(" . "), "");
        // titles of any length and any number of brackets are read at once
        let m = e(&quoted(&"слово ".repeat(60)), false);
        assert!(!m.any(&"[]".repeat(5000)));
    }

    #[test]
    fn regex_mode_and_the_old_slashes() {
        let m = e(r"show\.s01e0[1-3]", true);
        assert!(m.any("The.SHOW.S01E03") && !m.any("The.Show.S01E04"));
        // with regex mode on, `|` is the expression's own OR
        assert!(e("a|b", true).any("xbx"));
        let old = e(r"/show\.s01e0[1-3]/", false);
        assert!(old.any("The.Show.S01E02"));
        assert!(Expr::new("(", true, "x").is_err());
        assert!(Expr::new("/(/", false, "x").is_err());
    }

    #[test]
    fn episode_filter_syntax() {
        for ok in ["1x2;8-15;5;30-;", "1x2;", "12x01-;", "0001x1;"] {
            assert!(valid_episode_filter(ok), "{ok}");
        }
        for bad in ["1x2", "x2;", "1x;", "1x2;a;", "12345x1;", "1x2-3-4;"] {
            assert!(!valid_episode_filter(bad), "{bad}");
        }
        assert!(valid_episode_filter(""));
    }

    #[test]
    fn episode_filter_matches_like_qbittorrent() {
        let f = "1x2;8-15;5;30-;";
        for yes in [
            "Show S01E02 720p",
            "Show.s1e5",
            "Show 1x08",
            "Show S01E15",
            "Show s01e30",
            "Show S01E99",
            "Show S02E01",
        ] {
            assert!(matches_episode_filter(f, yes), "{yes}");
        }
        for no in [
            "Show S01E03",
            "Show S01E16",
            "Show S01E29",
            "Show s00e40",
            "Show",
        ] {
            assert!(!matches_episode_filter(f, no), "{no}");
        }
        // a later season is not taken by a normal range
        assert!(!matches_episode_filter("1x2-4;", "Show S02E03"));
        // a backwards range is ignored
        assert!(!matches_episode_filter("1x9-3;", "Show S01E05"));
        // leading zeros in the filter
        assert!(matches_episode_filter("1x02;", "Show S01E02"));
        assert!(!matches_episode_filter("not a filter", "Show S01E02"));
        assert!(matches_episode_filter("", "anything"));
    }

    #[test]
    fn smart_filter_episodes() {
        let s = SmartFilter::new(&default_smart_filters()).unwrap();
        assert_eq!(s.episode("Show.S01E02.1080p").as_deref(), Some("1x2"));
        assert_eq!(s.episode("Show 1x02 HDTV").as_deref(), Some("1x2"));
        assert_eq!(
            s.episode("News 2026.12.11 720p").as_deref(),
            Some("2026.12.11")
        );
        assert_eq!(s.episode("News 11-12-2026").as_deref(), Some("11-12-2026"));
        assert_eq!(s.episode("A film (2026)"), None);

        // the second copy of an episode is refused, a REPACK of it is not, once
        let prev = vec!["1x2".to_owned()];
        assert_eq!(
            s.check(&[], "Show.S01E02.720p", true),
            Some(vec!["1x2".into()])
        );
        assert_eq!(s.check(&prev, "Show.S01E02.1080p", true), None);
        let rp = s.check(&prev, "Show.S01E02.REPACK.720p", true).unwrap();
        assert_eq!(rp, ["1x2-REPACK"]);
        let prev2 = vec!["1x2".to_owned(), "1x2-REPACK".to_owned()];
        assert_eq!(s.check(&prev2, "Show.S01E02.REPACK.1080p", true), None);
        assert_eq!(s.check(&prev, "Show.S01E02.REPACK", false), None);
        let both = s.check(&prev, "Show.S01E02.PROPER.REPACK", true).unwrap();
        assert!(both.contains(&"1x2-REPACK-PROPER".to_owned()));
        assert!(both.contains(&"1x2-PROPER".to_owned()));
        // a title without an episode always passes and leaves nothing to remember
        assert_eq!(s.check(&prev, "A film", true), Some(Vec::new()));

        assert!(validate_smart_filters(&["(".to_owned()]).is_err());
        let none = SmartFilter::new(&[]).unwrap();
        assert_eq!(none.episode("Show S01E02"), None);
    }

    #[test]
    fn ignore_days() {
        let day = 86_400;
        assert!(outside_ignore_window(0, Some(1000), 1000));
        assert!(outside_ignore_window(3, None, 1000));
        assert!(!outside_ignore_window(3, Some(1000), 1000 + 2 * day));
        assert!(outside_ignore_window(3, Some(1000), 1000 + 3 * day));
    }
}
