//! The texts of the program as its sources have them: an English text with its Russian one beside
//! it, wherever the two stand (`L("…", "…")`, `Lf!("…", "…")`, a row of a table), the pairs of a
//! plural, a Mac's words for Windows' ones, and the words of the Web UI's page.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use bolttorrent_lang::{
    check::ALSO,
    OWN_NAME, meanings, names,
    po::{Entry, Po},
};
use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// Where the program's texts are.
const SOURCES: [&str; 6] = [
    "crates/bolttorrent_lang/src",
    "crates/bolttorrent_desktop/src",
    "crates/bolttorrent_services/src",
    "crates/bolttorrent_setup/src",
    "crates/bolttorrent_core/src/store/recovery.rs",
    "crates/recover_list.rs",
];

/// The texts of the Web UI's page.
const PAGE: &str = "crates/bolttorrent_services/src/webui/assets/words.json";

/// What another system says instead: pairs of one language, not of two.
const OTHER_SYSTEMS: [(&str, &str); 2] = [
    ("crates/bolttorrent_desktop/src/mac_texts.rs", "What a Mac says instead of the text above."),
    ("crates/bolttorrent_desktop/src/linux_texts.rs", "What Linux says instead of the text above."),
];

/// Files whose literals stand side by side without being a text and its translation.
const NOT_TEXTS: [&str; 2] = ["views/settings/sayings.rs", "bolttorrent_lang/src/meanings.rs"];

/// Files with lists of words to search by: only what they give to `L` and the like is a text.
const WORD_LISTS: [&str; 3] = ["views/list/query.rs", "src/rss_match.rs", "desktop/src/text_match.rs"];

/// The functions that take an English text and its Russian one.
const TAKES: [&str; 3] = ["L", "tr", "localize"];

/// The one that takes the meaning before them.
const TAKES_MEANING: &str = "Lc";

/// A comment that begins so is shown to the translators.
const FOR_THEM: &str = "translators:";

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// One text where it is used.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub en: String,
    pub plural: Option<String>,
    /// Which of its meanings, where the call names it.
    pub what: Option<String>,
    /// The Russian of it; empty where Russian says it in another way.
    pub ru: Vec<String>,
    pub hint: Option<String>,
    /// Values the English words do without.
    pub also: Vec<String>,
    pub place: String,
}

pub fn template() -> Result<Po, String> {
    let header = [
        ("Project-Id-Version", "BoltTorrent"),
        ("Report-Msgid-Bugs-To", "https://github.com/Piwqust/BoltTorrent/issues"),
        ("Language", ""),
        ("MIME-Version", "1.0"),
        ("Content-Type", "text/plain; charset=UTF-8"),
        ("Content-Transfer-Encoding", "8bit"),
        ("Plural-Forms", "nplurals=INTEGER; plural=EXPRESSION;"),
    ];
    let mut out = Po {
        notes: vec![
            "BoltTorrent's texts for translators. Written by a program (crates/bolttorrent_words): do not edit.".into(),
            "How to translate: languages/README.md".into(),
        ],
        header: header.map(|(k, v)| (k.to_owned(), v.to_owned())).into(),
        entries: Vec::new(),
    };
    out.entries.push(Entry {
        ctx: Some(OWN_NAME.0.to_owned()),
        id: OWN_NAME.1.to_owned(),
        hints: vec!["Not a translation of “English”: write “Magyar”, “Deutsch”, “Русский”. The settings show it.".into()],
        text: vec![String::new()],
        ..Default::default()
    });
    let mut at: HashMap<(Option<String>, String, Option<String>), usize> = HashMap::new();
    for f in found()? {
        let by_russian = || meanings::of(&f.en, f.ru.first().map_or("", String::as_str)).map(str::to_owned);
        let ctx = f.what.clone().or_else(by_russian);
        let i = *at.entry((ctx.clone(), f.en.clone(), f.plural.clone())).or_insert_with(|| {
            let braces = [Some(&f.en), f.plural.as_ref()].into_iter().flatten().any(|t| !names(t).is_empty());
            out.entries.push(Entry {
                ctx,
                id: f.en.clone(),
                plural: f.plural.clone(),
                flags: if braces { vec!["python-brace-format".into()] } else { Vec::new() },
                text: vec![String::new(); if f.plural.is_some() { 2 } else { 1 }],
                ..Default::default()
            });
            out.entries.len() - 1
        });
        let e = &mut out.entries[i];
        let mut add = |hint: String| {
            // Two that differ in their spaces alone are one to a reader.
            let bare = |s: &str| s.replace('\u{a0}', " ");
            if !e.hints.iter().any(|h| bare(h) == bare(&hint)) {
                e.hints.push(hint);
            }
        };
        f.hint.map(&mut add);
        if !f.also.is_empty() {
            let also: Vec<String> = f.also.iter().map(|n| format!("{{{n}}}")).collect();
            add(format!("{ALSO}{}", also.join(", ")));
        }
        if !f.ru.is_empty() {
            add(format!("Russian: {}", f.ru.join(", ").replace('\n', "\\n")));
        }
        if !e.places.contains(&f.place) {
            e.places.push(f.place);
        }
    }
    Ok(out)
}

/// Every text of the program, in the order of the sources.
pub fn found() -> Result<Vec<Found>, String> {
    let root = root();
    let mut files = Vec::new();
    for s in SOURCES {
        rust_files(&root.join(s), &mut files);
    }
    let mut out = Vec::new();
    files.sort_by_cached_key(|p| (rank(&p.to_string_lossy().replace('\\', "/")), p.clone()));
    for path in &files {
        let place = path.strip_prefix(&root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        if OTHER_SYSTEMS.iter().any(|(p, _)| *p == place) || NOT_TEXTS.iter().any(|n| place.ends_with(n)) {
            continue;
        }
        let text = fs::read_to_string(path).map_err(|e| format!("{place}: {e}"))?;
        out.extend(of_source(&text, &place)?);
    }
    let mut others = Vec::new();
    for (place, hint) in OTHER_SYSTEMS {
        let text = fs::read_to_string(root.join(place)).map_err(|e| format!("{place}: {e}"))?;
        others.push((own_texts(&text).map_err(|e| format!("{place}: {e}"))?, hint));
    }
    // The words of a Mac and of Linux come right after the ones they stand for.
    let mut all = Vec::new();
    for f in out {
        let own: Vec<Found> = others
            .iter()
            .filter(|_| f.plural.is_none())
            .filter_map(|(texts, hint)| {
                Some(Found {
                    en: texts.get(&f.en)?.clone(),
                    ru: f.ru.iter().map(|r| texts.get(r).unwrap_or(r).clone()).collect(),
                    hint: Some((*hint).to_owned()),
                    ..f.clone()
                })
            })
            .collect();
        all.push(f);
        all.extend(own);
    }
    if let Ok(page) = fs::read_to_string(root.join(PAGE)) {
        all.extend(of_page(&page)?);
    }
    Ok(all)
}

/// Where a file's texts stand in the list: what everybody sees goes before what few ever do, so that
/// a translation somebody began is of use early.
fn rank(place: &str) -> usize {
    const ORDER: [&str; 9] = [
        "bolttorrent_lang/", "desktop/src/format.rs", "desktop/src/views/tablo", "desktop/src/views/classic",
        "desktop/src/views/list", "desktop/src/views/", "desktop/src/", "bolttorrent_setup/", "bolttorrent_services/",
    ];
    // What goes wrong with the engine, and the pages of names for a file of settings.
    const LAST: [&str; 5] =
        ["engine_ru.rs", "desktop/src/present.rs", "settings_file/names.rs", "recover_list.rs", "recovery.rs"];
    if LAST.iter().any(|l| place.ends_with(l)) {
        return ORDER.len();
    }
    ORDER.iter().position(|o| place.contains(o)).unwrap_or(ORDER.len())
}

/// The program's files without its tests and without the demo, whose torrents have names in both
/// languages.
fn rust_files(at: &Path, out: &mut Vec<PathBuf>) {
    if at.is_file() {
        out.push(at.to_owned());
        return;
    }
    let mut all: Vec<PathBuf> = fs::read_dir(at).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort();
    for path in all {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let left_out = name.starts_with("demo")
            || name.starts_with("input_tests")
            || name.ends_with("tests.rs")
            || name == "tests"
            || name == "testserver.rs";
        if !left_out && (path.is_dir() || name.ends_with(".rs")) {
            rust_files(&path, out);
        }
    }
}

fn russian(s: &str) -> bool {
    s.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'))
}

struct Reader<'a> {
    lines: Vec<&'a str>,
    place: &'a str,
    /// Pairs count wherever they stand, not only in `L`.
    tables: bool,
    out: Vec<Found>,
}

pub fn of_source(text: &str, place: &str) -> Result<Vec<Found>, String> {
    let tokens: TokenStream = text.parse().map_err(|e| format!("{place}: {e}"))?;
    let tables = !WORD_LISTS.iter().any(|w| place.ends_with(w));
    let mut r = Reader { lines: text.lines().collect(), place, tables, out: Vec::new() };
    r.read(&tokens.into_iter().collect::<Vec<_>>())?;
    Ok(r.out)
}

impl Reader<'_> {
    fn read(&mut self, all: &[TokenTree]) -> Result<(), String> {
        let mut i = 0;
        while i < all.len() {
            // What stands in `#[cfg(test)]` is not shown to anybody.
            if let Some(end) = past_a_test(all, i) {
                i = end;
                continue;
            }
            let args = |at: usize| match all.get(at) {
                Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis => {
                    Some(split(g.stream()))
                }
                _ => None,
            };
            if let TokenTree::Ident(name) = &all[i] {
                let macro_ = *name == "Lf" && is(all.get(i + 1), '!');
                let of = if macro_ { args(i + 2) } else { args(i + 1) };
                let text = |n: usize| of.as_ref().and_then(|a| literal(a.get(n)?));
                if macro_ && let (Some(en), Some(ru)) = (text(0), text(1)) {
                    let known = names(&en);
                    let also = names(&ru).into_iter().filter(|n| !known.contains(n) && !n.starts_with("ru_"));
                    let also = also.map(str::to_owned).collect();
                    self.add(en, None, None, vec![ru], also, name.span().start().line);
                    // The values may be texts too, the two of the sentence are done.
                    if let Some(TokenTree::Group(g)) = all.get(i + 2) {
                        let rest: Vec<TokenTree> = g.stream().into_iter().skip(4).collect();
                        self.read(&rest)?;
                    }
                    i += 3;
                    continue;
                }
                let takes = TAKES.iter().any(|t| name == t) && !is(i.checked_sub(1).and_then(|i| all.get(i)), '.');
                if takes && let (Some(en), Some(ru)) = (text(0), text(1)) {
                    self.add(en, None, None, vec![ru], Vec::new(), name.span().start().line);
                    i += 2;
                    continue;
                }
                if name == TAKES_MEANING && let (Some(en), Some(ru)) = (text(1), text(2)) {
                    let what = of.as_ref().and_then(|a| self.constant(a.first()?));
                    let what = what.ok_or_else(|| format!("{}: Lc of «{en}» does not say its meaning", self.place))?;
                    self.add(en, None, Some(what), vec![ru], Vec::new(), name.span().start().line);
                    i += 2;
                    continue;
                }
            }
            // `"one", "другой"` and `["one", "many"], ["один", "два", "много"]`
            if is(all.get(i + 1), ',') {
                let pair = (literal(&all[i..=i]), all.get(i + 2).and_then(|t| literal(std::slice::from_ref(t))));
                let line = all[i].span().start().line;
                match pair {
                    (Some(en), Some(ru)) if self.tables && russian(&ru) && !russian(&en) => {
                        self.add(en, None, None, vec![ru], Vec::new(), line);
                        i += 3;
                        continue;
                    }
                    _ => {}
                }
                if let (Some([one, many]), Some(ru)) = (list(&all[i]).as_deref(), all.get(i + 2).and_then(list))
                    && ru.len() == 3
                    && !(one.is_empty() && many.is_empty())
                {
                    let ru = if ru.iter().all(String::is_empty) { Vec::new() } else { ru };
                    self.add(one.clone(), Some(many.clone()), None, ru, Vec::new(), line);
                    i += 3;
                    continue;
                }
            }
            if let TokenTree::Group(g) = &all[i] {
                self.read(&g.stream().into_iter().collect::<Vec<_>>())?;
            }
            i += 1;
        }
        Ok(())
    }

    /// The meaning `Lc` is given: a literal, or a `const NAME: &str = "…"` of this file or of `format.rs`.
    fn constant(&self, tokens: &[TokenTree]) -> Option<String> {
        if let Some(said) = literal(tokens) {
            return Some(said);
        }
        let TokenTree::Ident(name) = tokens.last()? else { return None };
        let of = |text: &str| {
            let at = text.find(&format!("const {name}: &str = \""))?;
            let rest = text[at..].split_once('"')?.1;
            Some(rest.split_once('"')?.0.to_owned())
        };
        of(&self.lines.join("\n")).or_else(|| {
            of(&fs::read_to_string(root().join("crates/bolttorrent_desktop/src/format.rs")).ok()?)
        })
    }

    fn add(
        &mut self,
        en: String,
        plural: Option<String>,
        what: Option<String>,
        ru: Vec<String>,
        also: Vec<String>,
        line: usize,
    ) {
        if !en.chars().any(char::is_alphanumeric) {
            return;
        }
        let hint = self.comment_over(line);
        self.out.push(Found { en, plural, what, ru, hint, also, place: self.place.to_owned() });
    }

    /// `// translators: …` right over the line, as long as it is.
    fn comment_over(&self, line: usize) -> Option<String> {
        let above = self.lines[..line.saturating_sub(1).min(self.lines.len())].iter().rev();
        let mut said: Vec<&str> =
            above.map_while(|l| l.trim_start().strip_prefix("//")).map(str::trim).collect();
        said.reverse();
        let at = said.iter().position(|l| l.starts_with(FOR_THEM))?;
        said[at] = said[at][FOR_THEM.len()..].trim();
        Some(said[at..].join(" "))
    }
}

/// Where the thing after `#[cfg(test)]` ends, if it stands at `i`.
fn past_a_test(all: &[TokenTree], i: usize) -> Option<usize> {
    let TokenTree::Group(attr) = all.get(i + 1).filter(|_| is(all.get(i), '#'))? else { return None };
    if attr.stream().to_string().replace(' ', "") != "cfg(test)" {
        return None;
    }
    let ends = |t: &TokenTree| match t {
        TokenTree::Punct(p) => matches!(p.as_char(), ';' | ','),
        TokenTree::Group(g) => g.delimiter() == Delimiter::Brace,
        _ => false,
    };
    Some(all[i + 2..].iter().position(ends).map_or(all.len(), |n| i + n + 3))
}

fn is(t: Option<&TokenTree>, sign: char) -> bool {
    matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == sign)
}

fn split(s: TokenStream) -> Vec<Vec<TokenTree>> {
    let mut out = vec![Vec::new()];
    for t in s {
        if is(Some(&t), ',') {
            out.push(Vec::new());
        } else {
            out.last_mut().expect("there is one").push(t);
        }
    }
    out
}

/// The text of one string literal and nothing else.
fn literal(tokens: &[TokenTree]) -> Option<String> {
    let [TokenTree::Literal(l)] = tokens else { return None };
    match syn::Lit::new(l.clone()) {
        syn::Lit::Str(s) => Some(s.value()),
        _ => None,
    }
}

/// `["peer", "peers"]`, and `["the same"; 2]`.
fn list(t: &TokenTree) -> Option<Vec<String>> {
    let TokenTree::Group(g) = t else { return None };
    if g.delimiter() != Delimiter::Bracket {
        return None;
    }
    let all: Vec<TokenTree> = g.stream().into_iter().collect();
    if let [text, sign, TokenTree::Literal(n)] = all.as_slice()
        && is(Some(sign), ';')
    {
        let one = literal(std::slice::from_ref(text))?;
        return Some(vec![one; n.to_string().parse().ok()?]);
    }
    let parts = split(g.stream());
    let parts = parts.iter().filter(|p| !p.is_empty());
    parts.map(|p| literal(p)).collect()
}

/// `TEXTS` of `mac_texts.rs` or `linux_texts.rs`: what Windows' text is there.
fn own_texts(text: &str) -> Result<HashMap<String, String>, String> {
    let tokens: TokenStream = text.parse().map_err(|e| format!("{e}"))?;
    let all: Vec<TokenTree> = tokens.into_iter().collect();
    let at = all.iter().position(|t| matches!(t, TokenTree::Ident(i) if i == "TEXTS")).ok_or("no TEXTS")?;
    let table = all[at..].iter().rev().find_map(|t| match t {
        TokenTree::Group(g) if g.delimiter() == Delimiter::Bracket && g.stream().into_iter().count() > 20 => Some(g),
        _ => None,
    });
    let mut out = HashMap::new();
    for row in table.ok_or("TEXTS is not a table")?.stream() {
        if let TokenTree::Group(g) = row
            && let [win, own] = split(g.stream()).iter().filter_map(|p| literal(p)).collect::<Vec<_>>().as_slice()
        {
            out.insert(win.clone(), own.clone());
        }
    }
    Ok(out)
}

/// The page's words: `{ "table": { "name": ["English", "Русский"] } }`; a plural has a list for each.
fn of_page(text: &str) -> Result<Vec<Found>, String> {
    let page: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("{PAGE}: {e}"))?;
    let mut out = Vec::new();
    let text = |v: &serde_json::Value| v.as_str().map(str::to_owned);
    let texts = |v: &serde_json::Value| v.as_array()?.iter().map(text).collect::<Option<Vec<_>>>();
    for (table, words) in page.as_object().into_iter().flatten() {
        for (name, pair) in words.as_object().into_iter().flatten() {
            let bad = || format!("{PAGE}: {table}.{name} is not a pair");
            let [en, ru] = pair.as_array().map(Vec::as_slice).unwrap_or_default() else { return Err(bad()) };
            let (en, plural, ru) = match (text(en), text(ru), texts(en), texts(ru)) {
                (Some(en), Some(ru), ..) => (en, None, vec![ru]),
                (_, _, Some(en), Some(ru)) if en.len() == 2 && ru.len() == 3 => {
                    (en[0].clone(), Some(en[1].clone()), ru)
                }
                _ => return Err(bad()),
            };
            if en.chars().any(char::is_alphabetic) {
                out.push(Found { en, plural, what: None, ru, hint: None, also: Vec::new(), place: PAGE.to_owned() });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<Found> {
        of_source(text, "a.rs").unwrap()
    }

    #[test]
    fn every_way_to_write_a_text_is_seen() {
        let all = read(
            r#"
            fn a() {
                // An ordinary comment.
                // translators: The button
                // of the dialog.
                let ok = L("OK", "OK");
                let s = Lf!("{n} of {total}, {kind}", "{n} из {total} {ru_word} {more}", kind = L("new", "новых"));
                count(n, ["peer", "peers"], ["пир", "пира", "пиров"]);
                plural(n, ["is", "are"], ["", "", ""]);
                plural(n, ["lost"; 2], ["пропал", "пропали", "пропали"]);
                plural(n, [""; 2], [""; 3]);
                plural(n, ["", ""], ["раз", "раза", "раз"]);
                self.L("no", "нет-нет");
            }
            const T: &[(&str, &str)] = &[("Dark \"one\"", "Тёмная\u{a0}тема")];
            #[cfg(test)]
            mod tests { fn b() { L("Not this", "Не это"); } }
            #[cfg(test)]
            use x;
            fn c() { icon("plus", "minus"); L("After", "После"); }
            "#,
        );
        let said: Vec<_> = all.iter().map(|f| (f.en.as_str(), f.plural.as_deref())).collect();
        let want = [
            ("OK", None),
            ("{n} of {total}, {kind}", None),
            ("new", None),
            ("peer", Some("peers")),
            ("is", Some("are")),
            ("lost", Some("lost")),
            ("no", None),
            ("Dark \"one\"", None),
            ("After", None),
        ];
        assert_eq!(said, want);
        assert_eq!(all[0].hint.as_deref(), Some("The button of the dialog."));
        assert_eq!(all[1].also, ["more"]);
        assert!(all[4].ru.is_empty() && all[7].ru == ["Тёмная\u{a0}тема"]);
    }

    /// `L(en, ru)` with texts that come from elsewhere: a table of literal pairs is read, a pair put
    /// together on the way is not, and its words would never reach a translator.
    #[test]
    fn a_text_is_written_where_it_can_be_found() {
        /// Files that give `L` the pairs of a table, all of which are seen (`found`).
        const TABLES: &[&str] = &[
            "i18n.rs", "engine_ru.rs", "present/errors.rs", "theme/presets.rs", "check_files.rs", "classic/side.rs",
            "classic/title.rs", "settings_file/names.rs", "settings_file/words.rs", "drop_halves.rs",
            "remote/details.rs", "list/actions.rs", "settings/advanced.rs", "appearance/looks.rs",
            "settings/preview.rs", "settings/behaviour.rs", "settings/limits.rs", "lang/src/lib.rs",
            "alerts.rs", "notify.rs", "classic/filter_acts.rs",
        ];
        let mut files = Vec::new();
        SOURCES.iter().for_each(|s| rust_files(&root().join(s), &mut files));
        let mut wrong = Vec::new();
        for path in files {
            let place = path.to_string_lossy().replace('\\', "/");
            if TABLES.iter().any(|t| place.ends_with(t)) {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            let text = text.split("\n#[cfg(test)]\nmod tests").next().unwrap();
            for (i, line) in text.lines().enumerate() {
                let mut rest = line;
                while let Some(at) = rest.find("L(") {
                    let before = rest[..at].chars().next_back();
                    rest = &rest[at + 2..];
                    let own = !before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '`' | '"'));
                    let comment = line.trim_start().starts_with("//");
                    if own && !comment && !rest.is_empty() && !rest.starts_with('"') {
                        wrong.push(format!("{place}:{}: {}", i + 1, line.trim()));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "write the two texts as literals side by side:\n{}", wrong.join("\n"));
    }

    #[test]
    fn the_program_has_its_texts() {
        let all = found().unwrap();
        assert!(all.len() > 4000, "{}", all.len());
        let has = |en: &str| all.iter().any(|f| f.en == en);
        for en in ["Settings", "Open the Trash", "Match Windows", "Could not open file", "Install", "Jan", "1.5", "Low disk space"] {
            assert!(has(en), "{en}");
        }
        // Each meaning is still said somewhere: its Russian text is what tells it.
        for (en, ru, what) in meanings::MEANINGS {
            assert!(all.iter().any(|f| f.en == *en && f.ru.first().is_some_and(|r| r == ru)), "{en} / {ru} ({what}) is gone");
        }
    }
}
