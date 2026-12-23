//! BoltTorrent's languages.
//!
//! English and Russian stand in the code, side by side: `L("English", "Русский")`, and
//! `Lf!("{n} of {total}", "{n} из {total}")` for a sentence with values in it. Every other language
//! is a file of `languages/` (`hu.po`), looked up by the English text; what a file has no words for
//! stays English. A new language is one new file: it is packed into the exe by `build.rs`, and the
//! window, the notifications, the Web UI and the installer all speak it.
//!
//! A file in the user's own folder (`add_folder`) is a language too, so a translation can be tried
//! without building anything.

use std::{
    cell::Cell,
    io::Read as _,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::{
        LazyLock, RwLock,
        atomic::{AtomicPtr, Ordering},
    },
    time::SystemTime,
};

// `Lf!` names this crate, in this crate too.
extern crate self as bolttorrent_lang;
pub use bolttorrent_lang_macros::Lf;

pub mod catalog;
pub mod check;
mod fill;
pub mod forms;
pub mod meanings;
pub mod numbers;
pub mod po;

pub use catalog::{Catalog, OWN_NAME};
pub use fill::{fill, fill_in_order, names};

mod packed {
    include!(concat!(env!("OUT_DIR"), "/packed.rs"));
}

/// How much of the program a language of the system must cover to be taken without asking, in %.
const ENOUGH: usize = 80;

#[derive(Clone, Copy, Default)]
pub enum Lang {
    #[default]
    En,
    Ru,
    /// A file of `languages/` or of the user's own folder.
    Other(&'static Tongue),
}

/// A language with a file of its own. There is one of each for the life of the program, so a
/// `Lang` is compared by its place.
pub struct Tongue {
    code: &'static str,
    /// Its name, how many texts it has, and the texts.
    packed: Option<(&'static str, usize, &'static [u8])>,
    /// The user's own file, which goes before the packed one, and when it was written.
    file: RwLock<Option<(PathBuf, Option<SystemTime>)>>,
    /// What the file says, once somebody asked; a file read again leaves the old texts where they
    /// are, since the window may still hold them.
    catalog: AtomicPtr<Catalog>,
}

static TONGUES: LazyLock<RwLock<Vec<&'static Tongue>>> = LazyLock::new(|| {
    let packed = packed::PACKED.iter().map(|(code, name, done, bytes)| Tongue::new(code, Some((*name, *done, *bytes))));
    RwLock::new(packed.collect())
});

impl Tongue {
    fn new(code: &'static str, packed: Option<(&'static str, usize, &'static [u8])>) -> &'static Tongue {
        Box::leak(Box::new(Tongue { code, packed, file: RwLock::new(None), catalog: AtomicPtr::new(null_mut()) }))
    }

    fn catalog(&self) -> &'static Catalog {
        let known = self.catalog.load(Ordering::Acquire);
        // SAFETY: only `load` stores here, a catalog that is never freed.
        if let Some(c) = unsafe { known.as_ref() } {
            return c;
        }
        let first = Box::into_raw(Box::new(self.read().unwrap_or_default()));
        // Somebody else may have read a newer file meanwhile: theirs stays.
        let other = self.catalog.compare_exchange(null_mut(), first, Ordering::AcqRel, Ordering::Acquire);
        // SAFETY: as above; `first` is stored and never freed, or given up unused.
        unsafe { &*other.err().unwrap_or(first) }
    }

    /// What the language's file says, the user's own one first.
    fn read(&self) -> Result<Catalog, String> {
        let own = self.file.read().unwrap().as_ref().map(|(path, _)| path.clone());
        let text = match (own, self.packed) {
            (Some(path), _) => std::fs::read_to_string(&path).map_err(|e| e.to_string()),
            (None, Some((.., bytes))) => {
                let mut text = String::new();
                let read = flate2::read::DeflateDecoder::new(bytes).read_to_string(&mut text);
                read.map(|_| text).map_err(|e| e.to_string())
            }
            (None, None) => Err("the file is gone".to_owned()),
        };
        text.and_then(|t| po::Po::parse(&t)).and_then(Catalog::of)
    }

    /// Reads the language's file again. A broken one leaves what was there.
    fn load(&self) -> Result<(), String> {
        let (catalog, said) = match self.read() {
            Ok(c) => (c, Ok(())),
            Err(e) if self.catalog.load(Ordering::Acquire).is_null() => (Catalog::default(), Err(e)),
            Err(e) => return Err(e),
        };
        self.catalog.store(Box::leak(Box::new(catalog)), Ordering::Release);
        said
    }

    /// The translation of a sentence with its values put in.
    pub fn fill(&self, en: &str, ru: &str, values: &[(&str, String)]) -> String {
        fill(self.catalog().text(en, ru).unwrap_or(en), values)
    }

    /// Where the user's own file is.
    pub fn file(&self) -> Option<PathBuf> {
        self.file.read().unwrap().as_ref().map(|(path, _)| path.clone())
    }
}

impl PartialEq for Lang {
    fn eq(&self, other: &Lang) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Lang {}

impl std::hash::Hash for Lang {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl std::fmt::Debug for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Lang {
    /// "en", "ru", "pt-BR" (also as "pt_br").
    pub fn parse(code: &str) -> Option<Lang> {
        Lang::all().into_iter().find(|l| check::same_code(l.as_str(), code))
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
            Lang::Other(t) => t.code,
        }
    }

    /// The language's name in itself: "Русский", "Português (Brasil)".
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ru => "Русский",
            Lang::Other(t) => match (t.packed, t.file().is_some()) {
                (Some((name, ..)), false) => name,
                _ => t.catalog().name.unwrap_or(t.code),
            },
        }
    }

    /// How much of the program speaks it, in %.
    pub fn done(self) -> usize {
        match self {
            Lang::En | Lang::Ru => 100,
            Lang::Other(t) => {
                let done = match (t.packed, t.file().is_some()) {
                    (Some((_, done, _)), false) => done,
                    _ => t.catalog().done,
                };
                (done * 100 / packed::TEXTS.max(1)).min(100)
            }
        }
    }

    /// Every language there is: the two of the code, then the others by their names.
    pub fn all() -> Vec<Lang> {
        let mut others: Vec<Lang> = TONGUES.read().unwrap().iter().map(|t| Lang::Other(t)).collect();
        others.sort_by_cached_key(|l| l.name().to_lowercase());
        [Lang::En, Lang::Ru].into_iter().chain(others).collect()
    }

    /// The languages that come with the program, without the user's own files.
    pub fn packed() -> Vec<Lang> {
        let all = Lang::all().into_iter();
        all.filter(|l| !matches!(l, Lang::Other(t) if t.packed.is_none())).collect()
    }

    /// The first of the system's languages ("hu-HU") the program speaks well enough; English when
    /// it knows none of them.
    pub fn of_system<S: AsRef<str>>(wanted: impl IntoIterator<Item = S>) -> Lang {
        let all: Vec<Lang> = Lang::all().into_iter().filter(|l| l.done() >= ENOUGH).collect();
        let language = |code: &str| code.split(['-', '_']).next().unwrap_or(code).to_ascii_lowercase();
        let find = |code: &str| {
            let exact = all.iter().find(|l| check::same_code(l.as_str(), code));
            exact.or_else(|| all.iter().find(|l| language(l.as_str()) == language(code))).copied()
        };
        wanted.into_iter().find_map(|code| find(code.as_ref())).unwrap_or_default()
    }
}

/// A made-up language for tests that says every text it is asked for in ‹marks›: a text on screen
/// without them did not come through `L` and could not be translated. It is in no list.
pub fn marked() -> Lang {
    static MARKED: LazyLock<&'static Tongue> = LazyLock::new(|| {
        let t = Tongue::new("qps", None);
        t.catalog.store(Box::leak(Box::new(Catalog::marked())), Ordering::Release);
        t
    });
    Lang::Other(*MARKED)
}

/// The languages of the user's Windows, the most wanted first. (A Mac's are asked for by
/// `sys::mac`, which has its frameworks.)
#[cfg(windows)]
pub fn windows_languages() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut len) = (0, 0);
    // SAFETY: with no buffer the call only tells how long it has to be.
    let asked = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, null_mut(), &mut len) };
    let mut names = vec![0u16; len as usize];
    // SAFETY: the buffer is as long as the call was told.
    if asked == 0 || unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names.as_mut_ptr(), &mut len) } == 0 {
        return Vec::new();
    }
    names.split(|c| *c == 0).filter(|n| !n.is_empty()).map(String::from_utf16_lossy).collect()
}

/// Makes a language of each PO file in the user's folder; one with the code of a language that
/// comes with the program takes its place. Files that were changed or are gone are read again.
/// Whether anything changed, and what is wrong with the files that could not be read.
pub fn add_folder(folder: &Path) -> (bool, Vec<(PathBuf, String)>) {
    let mut found: Vec<(String, PathBuf, Option<SystemTime>)> = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let code = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        let po = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("po"));
        let code_of_a_language = (2..=20).contains(&code.len())
            && code.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        if po && code_of_a_language && !["en", "ru"].iter().any(|own| check::same_code(own, code)) {
            let written = entry.metadata().ok().and_then(|m| m.modified().ok());
            found.push((code.replace('_', "-"), path, written));
        }
    }
    found.sort();
    let mut changed = false;
    let mut wrong = Vec::new();
    let mut all = TONGUES.write().unwrap();
    for t in all.iter() {
        let own = found.iter().find(|f| check::same_code(&f.0, t.code));
        let file = own.map(|(_, path, written)| (path.clone(), *written));
        if *t.file.read().unwrap() == file {
            continue;
        }
        let was = std::mem::replace(&mut *t.file.write().unwrap(), file);
        match t.load() {
            Ok(()) => changed = true,
            // The languages of a deleted file: nothing to tell.
            Err(_) if own.is_none() => {}
            Err(e) => wrong.push((own.unwrap().1.clone(), e)),
        }
        // A language whose only file went away keeps its words till the program ends.
        if own.is_none() && t.packed.is_none() {
            *t.file.write().unwrap() = was;
        }
    }
    for (code, path, written) in found {
        if all.iter().any(|t| check::same_code(&code, t.code)) {
            continue;
        }
        let t = Tongue::new(Box::leak(code.into_boxed_str()), None);
        *t.file.write().unwrap() = Some((path.clone(), written));
        match t.load() {
            Ok(()) => (changed = true, all.push(t)).0,
            Err(e) => wrong.push((path, e)),
        }
    }
    (changed, wrong)
}

/// The language of the whole program: null for English, `RUSSIAN` for Russian.
static CURRENT: AtomicPtr<Tongue> = AtomicPtr::new(null_mut());
static RUSSIAN: LazyLock<&'static Tongue> = LazyLock::new(|| Tongue::new("ru", None));

thread_local! {
    /// The language of this thread alone, while something is said aside.
    static ASIDE: Cell<Option<Lang>> = const { Cell::new(None) };
}

pub fn lang() -> Lang {
    if let Some(l) = ASIDE.get() {
        return l;
    }
    let now = CURRENT.load(Ordering::Acquire);
    // SAFETY: only `set_lang` stores here, a `Tongue` that is never freed.
    match unsafe { now.as_ref() } {
        None => Lang::En,
        Some(t) if t.code == "ru" => Lang::Ru,
        Some(t) => Lang::Other(t),
    }
}

/// Changes the language of every text asked for from now on.
pub fn set_lang(l: Lang) {
    let t = match l {
        Lang::En => null_mut(),
        Lang::Ru => std::ptr::from_ref(*RUSSIAN).cast_mut(),
        Lang::Other(t) => std::ptr::from_ref(t).cast_mut(),
    };
    CURRENT.store(t, Ordering::Release);
}

/// The language of this thread alone, until `None`: tests run side by side, each in its own.
pub fn set_lang_here(l: Option<Lang>) {
    ASIDE.set(l);
}

/// Runs `f` as if the program spoke `l`, on this thread alone.
pub fn speaking<R>(l: Lang, f: impl FnOnce() -> R) -> R {
    struct Back(Option<Lang>);
    impl Drop for Back {
        fn drop(&mut self) {
            ASIDE.set(self.0);
        }
    }
    let _back = Back(ASIDE.replace(Some(l)));
    f()
}

/// The text in the language of the program.
#[allow(non_snake_case)]
pub fn L<'a>(en: &'a str, ru: &'a str) -> &'a str {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
        Lang::Other(t) => t.catalog().text(en, ru).unwrap_or(en),
    }
}

/// `L` for words that the Russian text does not tell apart from the same ones elsewhere: `what` says
/// which they are, and a translator sees them as a text of its own.
#[allow(non_snake_case)]
pub fn Lc<'a>(what: &str, en: &'a str, ru: &'a str) -> &'a str {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
        Lang::Other(t) => t.catalog().meant(what, en).unwrap_or(en),
    }
}

/// The translation of an English text into a language that has a file; the Russian text tells its
/// meaning (`meanings`).
pub fn translated(l: Lang, en: &str, ru: &str) -> Option<&'static str> {
    match l {
        Lang::Other(t) => t.catalog().text(en, ru),
        Lang::En | Lang::Ru => None,
    }
}

/// The forms of a plural in a language with a file, for one who counts by itself (`form`).
pub fn plural_forms(l: Lang, en: [&str; 2], ru: [&str; 3]) -> Option<&'static [&'static str]> {
    match l {
        Lang::Other(t) => t.catalog().forms(en, ru),
        Lang::En | Lang::Ru => None,
    }
}

/// Which of the forms a number takes in a language with a file.
pub fn form(l: Lang, n: u64) -> usize {
    match l {
        Lang::En => usize::from(n != 1),
        Lang::Ru => ru_form(n),
        Lang::Other(t) => t.catalog().form(n),
    }
}

/// Every text a language with a file has words for, in that language.
pub fn texts(l: Lang) -> Vec<&'static str> {
    match l {
        Lang::Other(t) => t.catalog().all(),
        Lang::En | Lang::Ru => Vec::new(),
    }
}

/// The Russian form for a number: 0 one ("1 пир", "21 пир"), 1 few ("2 пира"), 2 many ("5 пиров").
pub fn ru_form(n: u64) -> usize {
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
/// Russian takes the forms for one, few and many; another language has as many as its file says.
pub fn plural<'a>(n: u64, en: [&'a str; 2], ru: [&'a str; 3]) -> &'a str {
    let english = if n == 1 { en[0] } else { en[1] };
    match lang() {
        Lang::En => english,
        Lang::Ru => ru[ru_form(n)],
        Lang::Other(t) => t.catalog().plural(n, en, ru).unwrap_or(english),
    }
}

#[cfg(test)]
mod tests;
