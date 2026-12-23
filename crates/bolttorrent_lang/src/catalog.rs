//! The texts of one language, ready to be looked up many times in every frame.

use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
    sync::RwLock,
};

use crate::{forms::Forms, meanings, po::Po};

/// The context of the language's own name in a translation file.
pub const OWN_NAME: (&str, &str) = ("the name of your language, in your language", "English");

#[derive(Default)]
pub struct Catalog {
    texts: Map<Vec<Said>>,
    plurals: Map<Vec<Counted>>,
    forms: Forms,
    pub name: Option<&'static str>,
    /// How many texts it has words for.
    pub done: usize,
    /// Every text it was asked for, in its marks (`marked`).
    marks: Option<RwLock<HashMap<String, &'static str>>>,
}

/// A translation, and which of the meanings of the English words it is for.
struct Said {
    meaning: Option<&'static str>,
    text: &'static str,
}

struct Counted {
    meaning: Option<&'static str>,
    many: &'static str,
    texts: Vec<&'static str>,
}

type Map<T> = HashMap<&'static str, T, BuildHasherDefault<Quick>>;

impl Catalog {
    /// A made-up language that says every English text in ‹marks›.
    pub fn marked() -> Catalog {
        Catalog { marks: Some(RwLock::default()), ..Default::default() }
    }

    fn mark(&self, en: &str) -> Option<&'static str> {
        let known = self.marks.as_ref()?;
        if let Some(said) = known.read().unwrap().get(en) {
            return Some(said);
        }
        let said = keep(format!("‹{en}›"));
        known.write().unwrap().insert(en.to_owned(), said);
        Some(said)
    }

    /// The texts stay for the life of the program: `L` hands them out as it does its own literals.
    pub fn of(po: Po) -> Result<Catalog, String> {
        let forms = po.field("Plural-Forms").map_or(Ok(Forms::default()), Forms::parse)?;
        let mut out = Catalog { forms, ..Default::default() };
        for e in po.entries {
            if !e.done() {
                continue;
            }
            out.done += 1;
            let meaning = e.ctx.map(keep);
            let id = keep(e.id);
            if (meaning, id) == (Some(OWN_NAME.0), OWN_NAME.1) {
                out.name = e.text.into_iter().next().map(keep);
                continue;
            }
            let mut texts = e.text.into_iter().map(keep);
            if let Some(many) = e.plural.map(keep) {
                let all = out.plurals.entry(id).or_default();
                all.push(Counted { meaning, many, texts: texts.collect() });
            } else if let Some(text) = texts.next() {
                out.texts.entry(id).or_default().push(Said { meaning, text });
            }
        }
        Ok(out)
    }

    /// The translation of the English text. The Russian one beside it in the code tells which of
    /// its meanings is asked for, when it has several; words translated for another meaning are
    /// still better than English ones.
    pub fn text(&self, en: &str, ru: &str) -> Option<&'static str> {
        if self.marks.is_some() {
            return self.mark(en);
        }
        let all = self.texts.get(en)?;
        if let [only] = all.as_slice() {
            return Some(only.text);
        }
        let meaning = meanings::of(en, ru);
        all.iter().find(|s| s.meaning == meaning).or(all.first()).map(|s| s.text)
    }

    /// The same for a meaning named outright.
    pub fn meant(&self, what: &str, en: &str) -> Option<&'static str> {
        if self.marks.is_some() {
            return self.mark(en);
        }
        let all = self.texts.get(en)?;
        all.iter().find(|s| s.meaning == Some(what)).or(all.first()).map(|s| s.text)
    }

    pub fn all(&self) -> Vec<&'static str> {
        let texts = self.texts.values().flatten().map(|s| s.text);
        texts.chain(self.plurals.values().flatten().flat_map(|c| c.texts.iter().copied())).collect()
    }

    /// All forms of a plural, as the file has them.
    pub fn forms(&self, en: [&str; 2], ru: [&str; 3]) -> Option<&[&'static str]> {
        let same = || self.plurals.get(en[0]).into_iter().flatten().filter(|c| c.many == en[1]);
        let meaning = meanings::of(en[0], ru[0]);
        let own = same().find(|c| c.meaning == meaning).or(same().next())?;
        Some(&own.texts)
    }

    pub fn form(&self, n: u64) -> usize {
        self.forms.of(n)
    }

    pub fn plural(&self, n: u64, en: [&str; 2], ru: [&str; 3]) -> Option<&'static str> {
        if self.marks.is_some() {
            return self.mark(en[usize::from(n != 1)]);
        }
        let all = self.forms(en, ru)?;
        all.get(self.form(n)).or(all.last()).copied()
    }
}

fn keep(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// A quick hash for short texts that nobody chooses to harm us (the multiplication of FxHash).
#[derive(Default)]
struct Quick(u64);

impl Quick {
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        words.iter().for_each(|w| self.add(u64::from_le_bytes(*w)));
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        self.add(u64::from_le_bytes(last));
    }

    fn write_u8(&mut self, n: u8) {
        self.add(n.into());
    }

    /// The map takes the place from the low bits, the tag from the high ones.
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
}
