//! Two languages: English (the default) and Russian. Each text sits next to its use as a pair,
//! `L("English", "Русский")`, so a change never leaves one language behind (ui/src/app/i18n.ts).
//!
//! The choice is saved in `%APPDATA%\bolttorrent\window.json` by `prefs`; Settings changes it with
//! `set_lang` and every view draws again.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Ru,
}

impl Lang {
    pub fn parse(s: &str) -> Option<Lang> {
        match s {
            "en" => Some(Lang::En),
            "ru" => Some(Lang::Ru),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
        }
    }
}

#[cfg(not(test))]
static CURRENT: AtomicU8 = AtomicU8::new(0);

// Each test runs on a thread of its own: one that switches to Russian leaves the windows of the
// others in English.
#[cfg(test)]
thread_local! {
    static CURRENT: AtomicU8 = const { AtomicU8::new(0) };
}

#[cfg(not(test))]
fn current<R>(f: impl FnOnce(&AtomicU8) -> R) -> R {
    f(&CURRENT)
}

#[cfg(test)]
fn current<R>(f: impl FnOnce(&AtomicU8) -> R) -> R {
    CURRENT.with(f)
}

pub fn lang() -> Lang {
    match current(|c| c.load(Ordering::Relaxed)) {
        1 => Lang::Ru,
        _ => Lang::En,
    }
}

/// Changes the language of every text drawn from now on (the caller refreshes the window).
pub fn set_lang(l: Lang) {
    current(|c| c.store(l as u8, Ordering::Relaxed));
    #[cfg(target_family = "wasm")]
    crate::page::speak(l.as_str());
}

/// The text in the current language.
#[allow(non_snake_case)]
pub fn L<'a>(en: &'a str, ru: &'a str) -> &'a str {
    of_here(match lang() {
        Lang::En => en,
        Lang::Ru => ru,
    })
}

/// A text as this computer's system has it: on a Mac with its own names and keys
/// (`crate::mac_texts`).
#[cfg(target_os = "macos")]
fn of_here(text: &str) -> &str {
    crate::mac_texts::of(text)
}

#[cfg(target_family = "wasm")]
fn of_here(text: &str) -> &str {
    crate::web_texts::of(text)
}

#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
fn of_here(text: &str) -> &str {
    text
}

/// The same for a text put together with `format!`.
pub fn here(text: String) -> String {
    #[cfg(target_family = "wasm")]
    let text = crate::web_texts::made(text);
    if cfg!(target_os = "macos") {
        crate::mac_texts::made(text)
    } else {
        text
    }
}

/// Russian plural form of a whole number: 0 one ("1 пир", "21 пир"), 1 few ("2 пира"),
/// 2 many ("5 пиров", "11 пиров"), as `Intl.PluralRules("ru")` picks them.
fn ru_form(n: u64) -> usize {
    let (d10, d100) = (n % 10, n % 100);
    if d10 == 1 && d100 != 11 {
        0
    } else if (2..=4).contains(&d10) && !(12..=14).contains(&d100) {
        1
    } else {
        2
    }
}

/// A word for a count: `plural(3, ["peer", "peers"], ["пир", "пира", "пиров"])` → "peers".
/// Russian takes the forms for one, few and many.
pub fn plural<'a>(n: u64, en: [&'a str; 2], ru: [&'a str; 3]) -> &'a str {
    match lang() {
        Lang::Ru => ru[ru_form(n)],
        Lang::En if n == 1 => en[0],
        Lang::En => en[1],
    }
}

/// "3 peers" / "3 пира".
pub fn count(n: u64, en: [&str; 2], ru: [&str; 3]) -> String {
    format!("{n} {}", plural(n, en, ru))
}

/// Tests that switch the language hold this lock (with `--test-threads=1` they share a thread).
#[cfg(test)]
pub static TEST_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    const PEER_EN: [&str; 2] = ["peer", "peers"];
    const PEER_RU: [&str; 3] = ["пир", "пира", "пиров"];

    #[test]
    fn english_has_one_and_many() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        assert_eq!(count(0, PEER_EN, PEER_RU), "0 peers");
        assert_eq!(count(1, PEER_EN, PEER_RU), "1 peer");
        assert_eq!(count(2, PEER_EN, PEER_RU), "2 peers");
        assert_eq!(count(21, PEER_EN, PEER_RU), "21 peers");
        assert_eq!(L("Air", "Эфир"), "Air");
    }

    #[test]
    fn russian_has_one_few_and_many() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let cases = [
            (0, "пиров"),
            (1, "пир"),
            (2, "пира"),
            (4, "пира"),
            (5, "пиров"),
            (11, "пиров"),
            (12, "пиров"),
            (14, "пиров"),
            (21, "пир"),
            (22, "пира"),
            (25, "пиров"),
            (101, "пир"),
            (111, "пиров"),
            (1004, "пира"),
        ];
        for (n, word) in cases {
            assert_eq!(plural(n, PEER_EN, PEER_RU), word, "{n}");
        }
        assert_eq!(count(3, PEER_EN, PEER_RU), "3 пира");
        assert_eq!(L("Air", "Эфир"), "Эфир");
        set_lang(Lang::En);
    }
}
