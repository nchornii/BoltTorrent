//! The changelog's words as text of the window: `code` and **bold** of its Markdown, and where the
//! first sentence of a change ends. Forty changes are read down their first sentences, so that part
//! has the colour of text and the details after it a quieter one.

use std::collections::HashMap;

use gpui_kit::{Font, FontWeight, Hsla, SharedString, StyledText, TextRun};

use crate::theme;

#[derive(Clone, Debug, PartialEq)]
struct Piece {
    text: String,
    code: bool,
    bold: bool,
}

/// The text between backticks and between `**`; what does not close stays as it is written.
fn pieces(s: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut put = |text: &str, code: bool, bold: bool| {
        if !text.is_empty() {
            out.push(Piece { text: text.to_owned(), code, bold });
        }
    };
    let (mut rest, mut bold) = (s, false);
    while let Some(i) = rest.find(['`', '*']) {
        let (before, mark) = rest.split_at(i);
        if let Some(code) = mark.strip_prefix('`')
            && let Some(end) = code.find('`')
        {
            put(before, false, bold);
            put(&code[..end], true, bold);
            rest = &code[end + 1..];
        } else if let Some(after) = mark.strip_prefix("**")
            && (bold || after.contains("**"))
        {
            put(before, false, bold);
            bold = !bold;
            rest = after;
        } else {
            let one = i + 1;
            put(&rest[..one], false, bold);
            rest = &rest[one..];
        }
    }
    put(rest, false, bold);
    // Neighbours of one kind are one piece again (a lone `*`).
    let out = out.into_iter().fold(Vec::new(), |mut all: Vec<Piece>, p| {
        match all.last_mut() {
            Some(last) if (last.code, last.bold) == (p.code, p.bold) => last.text.push_str(&p.text),
            _ => all.push(p),
        }
        all
    });
    out.into_iter().flat_map(files).collect()
}

/// Endings and masks of files in the words (`.torrent`, `*.mkv`, `.!qB`) and the names of the Web API
/// (`incomplete_files_ext`) are code without backticks too: the changelogs of old versions lost theirs.
fn files(p: Piece) -> Vec<Piece> {
    if p.code {
        return vec![p];
    }
    let is_code = |w: &str| {
        let end = w.strip_prefix("*.").or_else(|| w.strip_prefix('.')).is_some_and(|e| {
            let e = e.strip_prefix('!').unwrap_or(e);
            !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric())
        });
        let name = w.contains('_') && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        end || name
    };
    let mut out = Vec::new();
    let mut said = String::new();
    let mut take = |said: &mut String, code: Option<&str>| {
        if !said.is_empty() {
            out.push(Piece { text: std::mem::take(said), code: false, bold: p.bold });
        }
        if let Some(w) = code {
            out.push(Piece { text: w.to_owned(), code: true, bold: p.bold });
        }
    };
    // A word is what stands between spaces, dashes, quotes and brackets, without the full stop or the
    // comma after it.
    for part in p.text.split_inclusive([' ', '\u{a0}', '-', '(', ')', '«', '»', '“', '”']) {
        let word = part.trim_end_matches([
            ' ', '\u{a0}', '-', '(', ')', '«', '»', '“', '”', ',', '.', ';', ':', '?',
        ]);
        if is_code(word) {
            take(&mut said, Some(word));
            said.push_str(&part[word.len()..]);
        } else {
            said.push_str(part);
        }
    }
    take(&mut said, None);
    out
}

/// Without its marks: a name for a tooltip or a line that is not styled.
pub fn plain(s: &str) -> String {
    pieces(s).into_iter().map(|p| p.text).collect()
}

/// How many bytes of `s` its first sentence takes; all of it when there is one. A full stop ends
/// it only before a space and a capital, a figure or an opening quote: «.torrent», «2.6» and
/// «т. е.» do not.
fn first_sentence(s: &str) -> usize {
    for (i, c) in s.char_indices() {
        if !matches!(c, '.' | '!' | '?' | '…') || i < 12 {
            continue;
        }
        let end = i + c.len_utf8();
        let mut after = s[end..].chars();
        if after.next().is_some_and(char::is_whitespace)
            && after.next().is_some_and(|c| c.is_uppercase() || c.is_ascii_digit() || "«\"“`*(".contains(c))
        {
            return end;
        }
    }
    s.len()
}

/// The colours a change is written in: its first sentence, and what comes after it.
#[derive(Clone, Copy)]
pub struct Ink {
    pub first: Hsla,
    pub rest: Hsla,
}

/// A text of the news, read: what of it is code and bold, and where its first sentence ends.
struct Words {
    text: SharedString,
    /// The length of each piece, whether it is code, whether it is bold.
    spans: Vec<(usize, bool, bool)>,
    first: usize,
}

impl Words {
    fn read(s: &str) -> Self {
        let pieces = pieces(s);
        let text: String = pieces.iter().map(|p| p.text.as_str()).collect();
        Words {
            first: first_sentence(&text),
            spans: pieces.iter().map(|p| (p.text.len(), p.code, p.bold)).collect(),
            text: text.into(),
        }
    }

    fn draw(&self, ink: Ink) -> StyledText {
        let mut runs = Vec::new();
        let (mut at, first) = (0, self.first);
        for &(len, code, bold) in &self.spans {
            let end = at + len;
            // The first sentence may end inside a piece.
            for (from, to) in [(at, end.min(first)), (at.max(first), end)] {
                if from >= to {
                    continue;
                }
                let family = if code { theme::font_mono() } else { theme::font_text() };
                let weight = if bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
                runs.push(TextRun {
                    len: to - from,
                    font: Font { weight, ..theme::font_of(family) },
                    color: if to <= first || code { ink.first } else { ink.rest },
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            at = end;
        }
        StyledText::new(self.text.clone()).with_runs(runs)
    }
}

pub fn styled(s: &str, ink: Ink) -> StyledText {
    Words::read(s).draw(ink)
}

/// The texts of the open news, read once: a version has a hundred of them, and scrolling draws them
/// all again with every frame. They are known by their place in the memory, so the shelf is emptied
/// when other news are shown.
#[derive(Default)]
pub struct Read(HashMap<(usize, usize), Words>);

impl Read {
    pub fn styled(&mut self, s: &str, ink: Ink) -> StyledText {
        self.0.entry((s.as_ptr() as usize, s.len())).or_insert_with(|| Words::read(s)).draw(ink)
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(s: &str) -> Vec<(String, bool, bool)> {
        pieces(s).into_iter().map(|p| (p.text, p.code, p.bold)).collect()
    }

    #[test]
    fn code_and_bold_are_read_and_the_rest_stays_as_written() {
        let own = |t: &str| t.to_owned();
        assert_eq!(
            told("Keep `.!qB` or **your own**, such as *.mkv"),
            [
                (own("Keep "), false, false),
                (own(".!qB"), true, false),
                (own(" or "), false, false),
                (own("your own"), false, true),
                (own(", such as "), false, false),
                (own("*.mkv"), true, false),
            ]
        );
        assert_eq!(
            told("Файлы .torrent, .!bt и incomplete_files_ext. Версия 2.6, т. е. эта"),
            [
                (own("Файлы "), false, false),
                (own(".torrent"), true, false),
                (own(", "), false, false),
                (own(".!bt"), true, false),
                (own(" и "), false, false),
                (own("incomplete_files_ext"), true, false),
                (own(". Версия 2.6, т. е. эта"), false, false),
            ]
        );
        assert_eq!(told("a ` b ** c"), [(own("a ` b ** c"), false, false)]);
        assert_eq!(plain("**Also:** `x`"), "Also: x");
        assert!(told("").is_empty());
    }

    #[test]
    fn the_first_sentence_ends_where_the_next_begins() {
        let first = |s: &str| s[..first_sentence(s)].to_owned();
        let s = "Окончание файлов .torrent можно выбрать, т. е. вписать своё. Файлы переименуются.";
        assert_eq!(first(s), "Окончание файлов .torrent можно выбрать, т. е. вписать своё.");
        assert_eq!(first("Version 2.6 is here and it is fine"), "Version 2.6 is here and it is fine");
        assert_eq!(first("It asks what to do? «Да» is the answer"), "It asks what to do?");
        assert_eq!(first(""), "");
    }

    /// Every byte of the text is in one run, or GPUI would not draw it.
    #[test]
    fn the_runs_cover_the_text() {
        for s in ["", "Одно", "Первое предложение тут. Второе `код. А` и **жирный. Ещё** конец."] {
            let w = Words::read(s);
            assert!(w.text.is_char_boundary(w.first));
            assert_eq!(w.spans.iter().map(|s| s.0).sum::<usize>(), w.text.len());
        }
    }
}
