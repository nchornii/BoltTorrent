//! A translation brought up to date with the list of texts.

use std::collections::{HashMap, HashSet};

use bolttorrent_lang::{
    forms::Forms,
    po::{Entry, Po},
};

type Key = (Option<String>, String, Option<String>);

fn key(e: &Entry) -> Key {
    (e.ctx.clone(), e.id.clone(), e.plural.clone())
}

/// The texts of `template` with the words of `old`. A text whose English changed a little keeps its
/// words as fuzzy: the window does not say them until somebody looked at them.
pub fn merge(template: &Po, old: Po) -> Po {
    let forms = old.field("Plural-Forms").and_then(|f| Forms::parse(f).ok()).unwrap_or_default().count;
    let mut known: HashMap<Key, Entry> = HashMap::new();
    for e in &old.entries {
        // One that is in the file and at its end too: the live one.
        if !e.gone || !known.contains_key(&key(e)) {
            known.insert(key(e), e.clone());
        }
    }
    let has_words = |e: &Entry| e.text.iter().any(|t| !t.is_empty());
    let wanted: HashSet<Key> = template.entries.iter().map(key).collect();
    let mut left: Vec<&Entry> = old.entries.iter().filter(|e| has_words(e) && !wanted.contains(&key(e))).collect();
    let mut used: HashSet<Key> = HashSet::new();
    let mut entries = Vec::new();
    for t in &template.entries {
        let mut e = t.clone();
        e.text = vec![String::new(); if t.plural.is_some() { forms } else { 1 }];
        if let Some(own) = known.get(&key(t)) {
            (e.text, e.fuzzy, e.was, e.notes) = (own.text.clone(), own.fuzzy, own.was.clone(), own.notes.clone());
        } else if let Some(near) = nearest(t, &left) {
            (e.text, e.fuzzy, e.notes) = (near.text.clone(), true, near.notes.clone());
            e.was = Some(near.id.clone());
            used.insert(key(near));
        }
        if t.plural.is_some() {
            e.text.resize(forms, String::new());
        }
        entries.push(e);
    }
    left.retain(|e| !used.contains(&key(e)));
    entries.extend(left.into_iter().map(|e| Entry {
        ctx: e.ctx.clone(),
        id: e.id.clone(),
        plural: e.plural.clone(),
        text: e.text.clone(),
        gone: true,
        ..Default::default()
    }));
    Po { header: old.header, notes: old.notes, entries }
}

/// The text of `left` that `t` most likely was before.
fn nearest<'a>(t: &Entry, left: &[&'a Entry]) -> Option<&'a Entry> {
    let same_kind = left.iter().filter(|e| e.plural.is_some() == t.plural.is_some());
    let close = same_kind.map(|e| (alike(&t.id, &e.id), *e)).filter(|(near, _)| *near >= 0.75);
    close.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, e)| e)
}

/// How much of two texts is the same: 1 for one text, 0 for nothing in common (Levenshtein's
/// distance over the longer one).
fn alike(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 1.;
    }
    if a.len().abs_diff(b.len()) * 4 > longest {
        return 0.;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let here = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], here);
        }
    }
    1. - row[b.len()] as f32 / longest as f32
}

/// How much of a translation there is.
#[derive(Clone, Copy)]
pub struct Count {
    pub done: usize,
    pub fuzzy: usize,
    pub all: usize,
}

impl Count {
    pub fn of(po: &Po) -> Count {
        let live: Vec<&Entry> = po.entries.iter().filter(|e| !e.gone).collect();
        Count {
            done: live.iter().filter(|e| e.done()).count(),
            fuzzy: live.iter().filter(|e| e.fuzzy).count(),
            all: live.len(),
        }
    }

    pub fn percent(self) -> usize {
        self.done * 100 / self.all.max(1)
    }
}

impl std::fmt::Display for Count {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} %, {} of {} texts", self.percent(), self.done, self.all)?;
        match self.fuzzy {
            0 => Ok(()),
            n => write!(f, ", {n} to look at again"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, text: &str) -> Entry {
        Entry { id: id.into(), text: vec![text.into()], ..Default::default() }
    }

    #[test]
    fn a_translation_follows_the_texts() {
        let template = Po {
            entries: vec![
                entry("Settings", ""),
                entry("The torrent is paused now", ""),
                entry("Something new", ""),
                Entry { plural: Some("peers".into()), ..entry("peer", "") },
            ],
            ..Default::default()
        };
        let old = Po {
            header: vec![("Plural-Forms".into(), "nplurals=3; plural=n%3;".into())],
            entries: vec![
                Entry { notes: vec!["mine".into()], ..entry("Settings", "Beállítások") },
                entry("The torrent is paused", "A torrent szünetel"),
                entry("Gone for good and all", "Elment"),
            ],
            ..Default::default()
        };
        let po = merge(&template, old);
        assert_eq!((po.entries[0].text[0].as_str(), po.entries[0].notes.len()), ("Beállítások", 1));
        assert!(po.entries[1].fuzzy && po.entries[1].was.as_deref() == Some("The torrent is paused"));
        assert_eq!(po.entries[1].text, ["A torrent szünetel"]);
        assert_eq!(po.entries[2].text, [""]);
        assert_eq!(po.entries[3].text.len(), 3, "as many forms as the language has");
        assert!(po.entries[4].gone && po.entries.len() == 5);
        // Once more changes nothing.
        assert_eq!(merge(&template, po.clone()), po);
        let count = Count::of(&po);
        assert_eq!((count.done, count.fuzzy, count.all), (1, 1, 4));
    }

    #[test]
    fn a_small_change_is_told_from_another_text() {
        assert!(alike("The files go to the bin.", "The files go to the bin") > 0.9);
        assert!(alike("Start", "Pause") < 0.75);
        assert_eq!(alike("", ""), 1.);
    }
}
