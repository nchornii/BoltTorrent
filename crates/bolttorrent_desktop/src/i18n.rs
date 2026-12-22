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
    /// Every language of the window: the layout check (`input_tests/fit.rs`) lays the whole window
    /// out in each of them.
    #[cfg(test)]
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Ru];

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
#[cfg_attr(test, track_caller)]
pub fn L<'a>(en: &'a str, ru: &'a str) -> &'a str {
    let text = of_here(match lang() {
        Lang::En => en,
        Lang::Ru => ru,
    });
    #[cfg(test)]
    said::note(of_here(en), text);
    text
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
    #[cfg(test)]
    if crate::theme::AS_MAC.get() {
        return crate::mac_texts::of(text);
    }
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
#[cfg_attr(test, track_caller)]
pub fn plural<'a>(n: u64, en: [&'a str; 2], ru: [&'a str; 3]) -> &'a str {
    let one = if n == 1 { en[0] } else { en[1] };
    let text = match lang() {
        Lang::Ru => ru[ru_form(n)],
        Lang::En => one,
    };
    #[cfg(test)]
    said::note(one, text);
    text
}

/// "3 peers" / "3 пира".
#[cfg_attr(test, track_caller)]
pub fn count(n: u64, en: [&str; 2], ru: [&str; 3]) -> String {
    format!("{n} {}", plural(n, en, ru))
}

/// Every text the window took from its languages while a test listened, with the English one it
/// stands for and the place in the sources. This is how the layout check (`input_tests/fit.rs`)
/// tells the window's own words, which must be seen whole, from names and paths, which may be
/// shortened.
#[cfg(test)]
pub mod said {
    use std::{cell::RefCell, collections::HashMap, panic::Location};

    #[derive(Clone, Debug)]
    pub struct Said {
        pub en: String,
        pub at: &'static Location<'static>,
    }

    thread_local! {
        static SAID: RefCell<Option<HashMap<String, Said>>> = const { RefCell::new(None) };
    }

    pub fn listen() {
        SAID.set(Some(HashMap::new()));
    }

    #[track_caller]
    pub(super) fn note(en: &str, text: &str) {
        let at = Location::caller();
        // The demo engine's torrents and files have names in both languages; they are names.
        if at.file().replace('\\', "/").contains("/api/demo") {
            return;
        }
        SAID.with_borrow_mut(|s| {
            if let Some(s) = s
                && !s.contains_key(text)
            {
                let en = en.to_owned();
                s.insert(text.to_owned(), Said { en, at });
            }
        });
    }

    /// How many texts there are by now.
    pub fn count() -> usize {
        SAID.with_borrow(|s| s.as_ref().map_or(0, HashMap::len))
    }

    pub fn so_far() -> HashMap<String, Said> {
        SAID.with_borrow(|s| s.clone().unwrap_or_default())
    }
}

/// Tests that switch the language hold this lock (with `--test-threads=1` they share a thread).
#[cfg(test)]
pub static TEST_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    const PEER_EN: [&str; 2] = ["peer", "peers"];
    const PEER_RU: [&str; 3] = ["пир", "пира", "пиров"];

    /// A language that is not in `ALL` would never be laid out.
    #[test]
    fn all_has_every_language() {
        let list = include_str!("i18n.rs").split_once("pub enum Lang {").unwrap().1;
        let list = list.split_once('}').unwrap().0;
        assert_eq!(Lang::ALL.len(), list.lines().filter(|l| l.trim().ends_with(',')).count());
    }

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
