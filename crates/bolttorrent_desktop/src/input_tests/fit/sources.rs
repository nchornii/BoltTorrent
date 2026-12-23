//! The words of the window as the sources have them, in both languages, and as the files of
//! `languages/` have them in the others. A test hears what `L` and
//! `plural` give (`i18n::said`), but a sentence put together with `format!` ("23 of 29 connected")
//! is only a text to it, as a torrent's name is. So the string literals of the program are read
//! too: a Russian one, and the English one of its pair. What stands around the `{…}` of a sentence
//! is the window's own; what comes in their place is not known by it.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use crate::i18n::Lang;

/// The engine's messages in the reader's words (`present::engine_text`): an error is as long as it
/// comes, and a row of the list may shorten it. The details have it whole.
const SENTENCES_OF_THE_ENGINE: [&str; 2] = ["fn whole_text(", "fn part_text("];

/// Names in the sentences: a peer's client is one too, and a row may shorten it.
const NAMES: [&str; 1] = ["qBittorrent"];

/// The words of a language, and what was asked of them before.
#[derive(Default)]
pub struct Dictionary {
    /// The longest first, each with its place in the sources.
    pub words: Vec<(String, String)>,
    told: Mutex<HashMap<String, bool>>,
}

impl Dictionary {
    pub fn of(lang: Lang) -> &'static Dictionary {
        static ALL: OnceLock<Vec<(Lang, Dictionary)>> = OnceLock::new();
        let all = ALL.get_or_init(read);
        // A made-up language has the English ones (`spoken.rs`).
        &all.iter().find(|d| d.0 == lang).unwrap_or(&all[0]).1
    }

    pub fn has(&self, word: &str) -> bool {
        let long = |w: &(String, String)| w.0.len().cmp(&word.len()).reverse().then(w.0.as_str().cmp(word));
        self.words.binary_search_by(long).is_ok()
    }

    /// Nothing is left of `text` but figures and signs once these words are taken out.
    pub fn makes(&self, text: &str) -> bool {
        if let Some(own) = self.told.lock().unwrap().get(text) {
            return *own;
        }
        let own = nothing_left(text, self.words.iter().map(|w| w.0.as_str()));
        self.told.lock().unwrap().insert(text.to_owned(), own);
        own
    }
}

/// Whether `words`, the longest first, make up all of `text` that is not figures and signs.
pub fn nothing_left<'a>(text: &str, words: impl Iterator<Item = &'a str>) -> bool {
    let mut rest = text.to_owned();
    for w in words {
        if !rest.chars().any(char::is_alphabetic) {
            return true;
        }
        if w.len() <= rest.len() && rest.contains(w) {
            rest = whole_words_out(&rest, w);
        }
    }
    !rest.chars().any(char::is_alphabetic)
}

/// `text` without `word` wherever it stands on its own (not inside another word).
fn whole_words_out(text: &str, word: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(word) {
        let end = at + word.len();
        let before = rest[..at].chars().next_back().or(out.chars().next_back());
        let after = rest[end..].chars().next();
        let inside = before.is_some_and(char::is_alphabetic) || after.is_some_and(char::is_alphabetic);
        out.push_str(&rest[..at]);
        out.push_str(if inside { word } else { " " });
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn read() -> Vec<(Lang, Dictionary)> {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    let mut all = [Lang::En, Lang::Ru].map(|l| (l, HashMap::<String, String>::new()));
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap().replace("\r\n", "\n");
        let text = text.split("#[cfg(test)]\nmod ").next().unwrap();
        let engine: Vec<_> = SENTENCES_OF_THE_ENGINE
            .iter()
            .filter_map(|f| text.find(f))
            .map(|at| at..at + text[at..].find("\n}\n").unwrap_or(0))
            .collect();
        let name = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        for (lang, at, literal) in spoken(text) {
            if engine.iter().any(|e| e.contains(&at)) {
                continue;
            }
            let line = text[..at].matches('\n').count() + 1;
            let words = &mut all.iter_mut().find(|a| a.0 == lang).unwrap().1;
            for part in around_the_braces(&literal) {
                words.entry(part).or_insert_with(|| format!("{name}:{line}"));
            }
        }
    }
    let others = crate::i18n::checked().into_iter().filter(|l| matches!(l, Lang::Other(_)));
    let others = others.map(|l| {
        let texts = bolttorrent_lang::texts(l).into_iter().flat_map(around_the_braces);
        (l, texts.map(|part| (part, format!("languages/{}.po", l.as_str()))).collect())
    });
    let sorted = all.into_iter().chain(others).map(|(lang, words): (Lang, HashMap<String, String>)| {
        let mut words: Vec<_> = words.into_iter().collect();
        words.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
        // The scan would find next to nothing if the sources wrote their pairs another way.
        assert!(words.len() > 1500 || matches!(lang, Lang::Other(_)), "only {} words of {lang:?} in the sources", words.len());
        (lang, Dictionary { words, told: Mutex::default() })
    });
    sorted.collect()
}

/// The program's files without its tests and the demo's torrents, whose names are names.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("demo") || name.starts_with("input_tests") || name.ends_with("tests.rs") {
            continue;
        }
        if path.is_dir() {
            sources(&path, out);
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

/// The literals of a pair, with their languages and places: a Russian one has Russian letters, and
/// the English one stands before it, or after `Lang::En =>`.
fn spoken(text: &str) -> Vec<(Lang, usize, String)> {
    let all = literals(text);
    let russian = |s: &str| s.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'));
    let mut out = Vec::new();
    for (i, (from, to, s)) in all.iter().enumerate() {
        if russian(s) {
            out.push((Lang::Ru, *from, s.clone()));
            continue;
        }
        let before = &text[if i > 0 { all[i - 1].1 } else { 0 }..*from];
        let named = before.rsplit_once("Lang::En").is_some_and(|b| b.1.contains("=>") && !b.1.contains(';'));
        let paired = all.get(i + 1).is_some_and(|next| {
            let between = &text[*to..next.0];
            russian(&next.2) && between.contains(',') && !between.contains([';', '{', '}']) && !between.contains("=>")
        });
        if named || paired {
            out.push((Lang::En, *from, s.clone()));
        }
    }
    out
}

/// Every string literal of a source: where it starts and ends, and what it says.
fn literals(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("'\"'") || rest.starts_with("'\\") {
            // A sign in single quotes, not the start of a text.
            at += rest[2..].find('\'').map_or(2, |n| n + 3);
        } else if c == '"' {
            let (end, said) = literal(&rest[1..]);
            out.push((at, at + 1 + end, said));
            at += 1 + end;
        } else {
            at += c.len_utf8();
        }
    }
    out
}

/// The text of a literal up to its closing quote, and how long it is with that quote.
fn literal(text: &str) -> (usize, String) {
    let mut said = String::new();
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return (i + 1, said),
            '\\' => match chars.next().map(|c| c.1) {
                Some('n') => said.push('\n'),
                Some('u') => {
                    let code: String = chars.by_ref().map(|c| c.1).skip(1).take_while(|c| *c != '}').collect();
                    said.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                }
                // The line goes on: the next one's indent is not in the text.
                Some('\n') => while chars.next_if(|c| c.1.is_whitespace()).is_some() {},
                Some(c) => said.push(c),
                None => {}
            },
            c => said.push(c),
        }
    }
    (text.len(), said)
}

/// "{live} of {known} connected" as "of" and "connected".
fn around_the_braces(literal: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut depth = 0;
    for c in literal.chars() {
        match c {
            '{' => {
                depth += 1;
                out.push(String::new());
            }
            '}' => depth -= 1,
            c if depth <= 0 => out.last_mut().unwrap().push(c),
            _ => {}
        }
    }
    let words = out.into_iter().map(|s| s.trim().to_owned());
    words.filter(|s| s.chars().any(char::is_alphabetic) && !NAMES.contains(&s.as_str())).collect()
}

#[test]
fn the_words_of_the_sources_are_found() {
    let ru = Dictionary::of(Lang::Ru);
    let en = Dictionary::of(Lang::En);
    assert!(ru.makes("выбрано 23 из 29") && en.makes("23 of 29 chosen"));
    assert!(!ru.makes("Arch Linux 2026.12.01") && !en.makes("Arch Linux 2026.12.01"));
    let text = r#"l2(format!("in {d} \"at\u{a0}once\"", d), format!("через {d}")); // "нет"
        let quote = '"'; match lang() { Lang::En => "two", Lang::Ru => "два" }; icon("plus")"#;
    let said: Vec<_> = spoken(text).into_iter().map(|s| (s.0, s.2)).collect();
    let want = [
        (Lang::En, "in {d} \"at\u{a0}once\""),
        (Lang::Ru, "через {d}"),
        (Lang::En, "two"),
        (Lang::Ru, "два"),
    ];
    assert_eq!(said, want.map(|w| (w.0, w.1.to_owned())));
    assert_eq!(around_the_braces("{live} of {known} connected"), ["of", "connected"]);
}
