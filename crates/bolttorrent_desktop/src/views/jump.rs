//! Typing goes to a name, as in Explorer and qBittorrent: the letters typed one after another are
//! the beginning of a name in the list, and the same letter again goes to the next name that
//! begins with it. Plain functions for both looks; a view keeps a [`Typed`], gives it the letters
//! ([`letter`]) and moves its selection to where [`find`] says.

use std::time::{Duration, Instant};

use gpui_kit::Keystroke;

/// After this long without a letter the next one begins a new name.
pub const REST: Duration = Duration::from_millis(1000);

/// What has been typed so far.
#[derive(Debug, Default)]
pub struct Typed {
    text: String,
    at: Option<Instant>,
}

impl Typed {
    /// A name is being typed right now: a Space belongs to it, and does not pause a torrent.
    pub fn typing(&self, now: Instant) -> bool {
        self.at.is_some_and(|t| now.duration_since(t) < REST)
    }

    /// Adds a letter, or begins anew after a rest; what is typed now.
    pub fn push(&mut self, letter: &str, now: Instant) -> &str {
        if !self.typing(now) {
            self.text.clear();
        }
        self.text.push_str(letter);
        self.at = Some(now);
        &self.text
    }

    /// Nothing is being typed (the arrows or the mouse moved the selection).
    pub fn clear(&mut self) {
        self.text.clear();
        self.at = None;
    }
}

/// The letter a key types into a name, none for a shortcut and for a key without one. A Space is
/// one only inside a name ([`Typed::typing`]); "?" asks for the shortcuts (`views::keys_card`).
pub fn letter(k: &Keystroke) -> Option<String> {
    let m = k.modifiers;
    if m.control || m.alt || m.platform || m.function {
        return None;
    }
    // A key's own name ("up", "f5") is longer than a letter.
    let typed = k.key_char.clone().or_else(|| {
        (k.key.chars().count() == 1).then(|| k.key.clone())
    })?;
    let mut chars = typed.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_whitespace() && !c.is_control() && c != '?' => Some(typed),
        _ => None,
    }
}

/// Small letters, and «ё» as «е»: most names are written without it.
fn plain(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

/// Whether `name` begins with `typed`: as it is written, or past what releases put before it, a
/// quotation mark or a site in brackets («[tracker.org] Dune»).
fn begins(name: &str, typed: &str) -> bool {
    let name = plain(name);
    let mut rest = name.as_str();
    loop {
        if rest.starts_with(typed) {
            return true;
        }
        let Some(first) = rest.chars().next() else {
            return false;
        };
        let close = match first {
            '[' => ']',
            '(' => ')',
            '{' => '}',
            c if c.is_alphanumeric() => return false,
            // A mark or a space before the name.
            _ => {
                rest = &rest[first.len_utf8()..];
                continue;
            }
        };
        rest = match rest.find(close) {
            Some(i) => &rest[i + close.len_utf8()..],
            None => &rest[first.len_utf8()..],
        };
    }
}

/// The row the typed letters go to among `names`, looking on from the row `at` and round the end.
/// The first letter, and the same one again, goes on to the next name; more letters stay on a row
/// that fits them already.
pub fn find<'a>(
    names: impl ExactSizeIterator<Item = &'a str> + Clone,
    at: Option<usize>,
    typed: &str,
) -> Option<usize> {
    let typed = plain(typed);
    let first = typed.chars().next()?;
    let n = names.len();
    if n == 0 {
        return None;
    }
    let again = typed.chars().all(|c| c == first);
    let look = |typed: &str, from: usize| {
        let on = names.clone().enumerate().skip(from);
        on.chain(names.clone().enumerate().take(from))
            .find(|(_, name)| begins(name, typed))
            .map(|(i, _)| i)
    };
    let next = at.map_or(0, |i| (i + 1) % n);
    if again {
        // A name that has the letter twice ("Aardvark") is meant by it only when none is left.
        return look(first.encode_utf8(&mut [0; 4]), next).or_else(|| look(&typed, next));
    }
    look(&typed, at.unwrap_or(0).min(n - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 8] = [
        "Arch Linux 2026.12.01",
        "Blender Open Movies",
        "[tracker.org] Dune",
        "«Ёлки» 2010",
        "Debian 12.8",
        "Docker images",
        "Документальный сериал",
        "2001",
    ];

    fn go(at: Option<usize>, typed: &str) -> Option<&'static str> {
        find(NAMES.iter().copied(), at, typed).map(|i| NAMES[i])
    }

    #[test]
    fn letters_go_to_the_name_they_begin() {
        assert_eq!(go(None, "b"), Some("Blender Open Movies"));
        assert_eq!(go(Some(0), "de"), Some("Debian 12.8"));
        assert_eq!(go(Some(0), "DOC"), Some("Docker images"), "whatever its case");
        assert_eq!(go(Some(0), "док"), Some("Документальный сериал"));
        assert_eq!(go(Some(0), "2"), Some("2001"));
        assert_eq!(go(Some(0), "blender o"), Some("Blender Open Movies"), "a space inside");
        assert_eq!(go(Some(0), "zzz"), None);
        assert_eq!(find([].iter().copied(), None, "a"), None, "an empty list");
        assert_eq!(go(Some(0), ""), None);
    }

    #[test]
    fn what_stands_before_a_name_is_passed_over() {
        assert_eq!(go(Some(0), "dune"), Some("[tracker.org] Dune"));
        assert_eq!(go(Some(0), "[tr"), Some("[tracker.org] Dune"), "or typed as it is");
        // Most people type «е», and most names have it.
        assert_eq!(go(Some(0), "ел"), Some("«Ёлки» 2010"));
        assert_eq!(go(Some(0), "ёл"), Some("«Ёлки» 2010"));
        assert!(!begins("[no end", "end"), "a word inside is not the beginning");
        assert!(!begins("[", "x") && !begins("", "x"));
    }

    #[test]
    fn a_letter_again_goes_on_and_round() {
        assert_eq!(go(Some(0), "d"), Some("[tracker.org] Dune"));
        assert_eq!(go(Some(2), "dd"), Some("Debian 12.8"));
        assert_eq!(go(Some(4), "ddd"), Some("Docker images"));
        assert_eq!(go(Some(5), "dddd"), Some("[tracker.org] Dune"), "round the end");
        // The only one: it stays.
        assert_eq!(go(Some(1), "b"), Some("Blender Open Movies"));
        // More letters stay where they fit already.
        assert_eq!(go(Some(5), "do"), Some("Docker images"));
        // The row is past the end after a filter.
        assert_eq!(go(Some(99), "ar"), Some("Arch Linux 2026.12.01"));
        assert_eq!(go(Some(99), "a"), Some("Arch Linux 2026.12.01"));
    }

    #[test]
    fn a_rest_begins_a_new_name() {
        let t = Instant::now();
        let mut typed = Typed::default();
        assert!(!typed.typing(t));
        assert_eq!(typed.push("d", t), "d");
        assert_eq!(typed.push("o", t + REST / 2), "do");
        assert!(typed.typing(t + REST));
        assert_eq!(typed.push("b", t + REST * 3), "b");
        typed.clear();
        assert!(!typed.typing(t + REST * 3));
        assert_eq!(typed.push("a", t + REST * 3), "a");
    }

    #[test]
    fn only_a_letter_is_typed() {
        let k = |s: &'static str| Keystroke::parse(s).unwrap();
        assert_eq!(letter(&k("a")).as_deref(), Some("a"));
        assert_eq!(letter(&k("a->ф")).as_deref(), Some("ф"), "the letter of the user's keyboard");
        assert_eq!(letter(&k("shift-a->A")).as_deref(), Some("A"));
        for no in ["ctrl-a", "alt-a", "up", "f5", "space", "enter"] {
            assert_eq!(letter(&k(no)), None, "{no}");
        }
    }
}
