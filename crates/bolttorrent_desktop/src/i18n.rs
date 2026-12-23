//! The window's languages. English (the default) and Russian stand in the code: each text sits next
//! to its use as a pair, `L("English", "Русский")`, a sentence with values in it as
//! `Lf!("{n} of {total}", "{n} из {total}")`, so a change never leaves one of them behind. Every
//! other language is a file of `languages/` (`bolttorrent_lang`), looked up by the English text.
//!
//! The choice is saved in `%APPDATA%\bolttorrent\window.json` by `prefs`; Settings changes it with
//! `set_lang` and every view draws again.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use crate::own_texts::{System, system};

pub use bolttorrent_lang::{
    Lang, Lf, lang,
    numbers::{colon, comma, stop},
};

/// What a sentence ends with, ours and the Chinese one: taken off where another text goes on.
pub const STOPS: [char; 2] = ['.', '。'];

/// Changes the language of every text drawn from now on (the caller refreshes the window).
pub fn set_lang(l: Lang) {
    // Each test runs on a thread of its own: one that switches to Russian leaves the windows of the
    // others in English.
    if cfg!(test) {
        bolttorrent_lang::set_lang_here(Some(l));
    } else {
        bolttorrent_lang::set_lang(l);
    }
}

/// The folder of the user's own translations, `languages` beside the settings.
static OWN: OnceLock<PathBuf> = OnceLock::new();

pub fn own_folder() -> Option<&'static Path> {
    OWN.get().map(PathBuf::as_path)
}

/// At the start: the user's own translations are languages too.
pub fn find_own(data_dir: &Path) {
    let folder = OWN.get_or_init(|| data_dir.join("languages"));
    for (path, why) in bolttorrent_lang::add_folder(folder).1 {
        tracing::warn!("Translation {}: {why}", path.display());
    }
}

/// Whether the user's own translations changed since they were read, and what is wrong with those
/// that could not be read now.
pub fn read_own_again() -> (bool, Vec<(PathBuf, String)>) {
    own_folder().map_or_else(Default::default, bolttorrent_lang::add_folder)
}

/// Runs `f` as if the window spoke its other language: for texts that are only looked through,
/// never shown (the palette finds a command by its name in both). Whatever the window speaks,
/// English is the other one; with English it is Russian.
pub fn in_other<R>(f: impl FnOnce() -> R) -> R {
    bolttorrent_lang::speaking(if lang() == Lang::En { Lang::Ru } else { Lang::En }, f)
}

/// The text in the current language.
#[allow(non_snake_case)]
#[cfg_attr(test, track_caller)]
pub fn L<'a>(en: &'a str, ru: &'a str) -> &'a str {
    let text = match lang() {
        Lang::En => of_here(en),
        Lang::Ru => of_here(ru),
        other => {
            let (en, ru) = (words_here(en), words_here(ru));
            of_here(bolttorrent_lang::translated(other, en, ru).unwrap_or(en))
        }
    };
    #[cfg(test)]
    said::note(of_here(en), text);
    text
}

/// `L` with the meaning named, for words the Russian text does not tell apart
/// (`bolttorrent_lang::Lc`).
#[allow(non_snake_case)]
#[cfg_attr(test, track_caller)]
pub fn Lc<'a>(what: &str, en: &'a str, ru: &'a str) -> &'a str {
    let text = bolttorrent_lang::Lc(what, en, ru);
    #[cfg(test)]
    said::note(en, text);
    text
}

/// Whether deleted files go to a Trash, as on a Mac and on Linux, or to Windows' Recycle Bin. The
/// two have a gender and cases in other languages, so a sentence with either is written twice.
pub fn has_trash() -> bool {
    system() != System::Windows
}

/// A text as this computer's system has it: with its own names and keys.
fn of_here(text: &str) -> &str {
    system().of(text)
}

/// The same without the keys, which a translation writes as Windows does.
fn words_here(text: &str) -> &str {
    system().words(text)
}

/// The same for a text put together with `format!`: the keys and the word Windows.
pub fn here(text: String) -> String {
    system().made(text)
}

/// A word for a count: `plural(3, ["peer", "peers"], ["пир", "пира", "пиров"])` → "peers".
/// Russian takes the forms for one, few and many, another language those of its file.
#[cfg_attr(test, track_caller)]
pub fn plural<'a>(n: u64, en: [&'a str; 2], ru: [&'a str; 3]) -> &'a str {
    let text = bolttorrent_lang::plural(n, en, ru);
    #[cfg(test)]
    said::note(if n == 1 { en[0] } else { en[1] }, text);
    text
}

/// "3 peers" / "3 пира".
#[cfg_attr(test, track_caller)]
pub fn count(n: u64, en: [&str; 2], ru: [&str; 3]) -> String {
    format!("{n} {}", plural(n, en, ru))
}

/// How much wider than the English one a place has to be for these texts in the language of a
/// translation, where the width was measured for the two languages of the code. Never narrower.
pub fn longer(texts: &[(&str, &str)]) -> f32 {
    if !matches!(lang(), Lang::Other(_)) {
        return 1.;
    }
    let longest = |all: &dyn Fn(&(&str, &str)) -> usize| texts.iter().map(all).max().unwrap_or(1).max(1) as f32;
    let own = longest(&|(en, ru)| L(en, ru).chars().count());
    (own / longest(&|(en, _)| en.chars().count())).max(1.)
}

/// The languages the tests lay the window out in: the two of the code, and those of `languages/`
/// that `BT_FIT_LANG` names (`hu`, `pt-BR,hu`, `all`). Each takes most of a minute, so the others
/// have a job of their own in CI (`.github/workflows/ci.yml`).
#[cfg(test)]
pub fn checked() -> Vec<Lang> {
    let asked = std::env::var("BT_FIT_LANG").unwrap_or_default();
    let wanted = |l: &Lang| asked == "all" || asked.split(',').any(|a| a.trim() == l.as_str());
    let others = Lang::packed().into_iter().filter(|l| matches!(l, Lang::Other(_)) && wanted(l));
    [Lang::En, Lang::Ru].into_iter().chain(others).collect()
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
        /// Other English texts this language says the same way.
        pub also: Vec<String>,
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
            let Some(all) = s else { return };
            match all.get_mut(text) {
                None => {
                    all.insert(text.to_owned(), Said { en: en.to_owned(), also: Vec::new(), at });
                }
                Some(s) if s.en != en && !s.also.iter().any(|a| a == en) => s.also.push(en.to_owned()),
                Some(_) => {}
            }
        });
    }

    /// How many texts there are by now.
    pub fn count() -> usize {
        SAID.with_borrow(|s| s.as_ref().map_or(0, count_of))
    }

    pub fn count_of(all: &HashMap<String, Said>) -> usize {
        all.values().map(|s| 1 + s.also.len()).sum()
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
