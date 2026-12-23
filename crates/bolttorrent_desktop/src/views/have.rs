//! Whether what is offered (a search result, an article of a feed, a link in the add dialog) is in
//! the list already, how that is said, and the way to it.
//!
//! By its info hash when it is known: the one the source names, the one in a magnet, the one a
//! link gave when it was added in this run. Else by its name and its size together, both close to
//! exact: a name alone is never enough, two releases of one film often share it.

use std::{
    collections::HashMap,
    hash::{Hash as _, Hasher as _},
    sync::Arc,
};

use gpui_kit::Context;

use crate::{
    api::{Snapshot, Source, StateName, Torrent},
    format::percent,
    i18n::{L, Lf},
    model::{AppModel, ToastAction},
};

/// What is known of an offer before it is fetched.
#[derive(Clone, Copy, Default, Debug)]
pub struct Offer<'a> {
    pub link: &'a str,
    /// Its info hash as the source names it (v1 or v2, hex).
    pub hash: Option<&'a str>,
    pub title: &'a str,
    pub size: Option<u64>,
}

/// The torrents of the list by what an offer can be known by. A window that shows offers keeps one
/// while it is open and calls `follow` before it draws.
#[derive(Default)]
pub struct Have {
    seen: Option<Arc<Snapshot>>,
    mark: u64,
    /// v1 and v2 info hashes → the torrent's own.
    hashes: HashMap<String, String>,
    /// Bare names → sizes and hashes.
    names: HashMap<String, Vec<(u64, String)>>,
}

/// Sizes this close are of the same thing: feeds and sites round them.
const NEAR: f64 = 0.015;

impl Have {
    /// Follows the list. The names are read again only when one of them, a size or a hash changed,
    /// not with every second's figures.
    pub fn follow(&mut self, m: &AppModel) {
        let Some(snap) = &m.snap else { return };
        if self.seen.as_ref().is_some_and(|s| Arc::ptr_eq(s, snap)) {
            return;
        }
        self.seen = Some(snap.clone());
        let mark = mark(&snap.torrents);
        if mark == self.mark {
            return;
        }
        self.mark = mark;
        self.hashes.clear();
        self.names.clear();
        for t in &snap.torrents {
            self.hashes.insert(t.info_hash.to_ascii_lowercase(), t.info_hash.clone());
            if let Some(v2) = &t.info_hash_v2 {
                self.hashes.insert(v2.to_ascii_lowercase(), t.info_hash.clone());
            }
            if t.total_bytes == 0 {
                continue;
            }
            let (own, given) = (bare(&t.original_name), bare(&t.name));
            if given != own {
                self.names.entry(given).or_default().push((t.total_bytes, t.info_hash.clone()));
            }
            self.names.entry(own).or_default().push((t.total_bytes, t.info_hash.clone()));
        }
    }

    /// The torrent of the list that is what is offered.
    pub fn find<'m>(&self, o: Offer, m: &'m AppModel) -> Option<&'m Torrent> {
        // The link itself gave it in this run: nothing is surer.
        let by_link = m.added_links.get(o.link.trim()).filter(|h| self.hashes.contains_key(*h));
        let hash = by_link
            .cloned()
            .or_else(|| o.hash.map(str::to_ascii_lowercase))
            .or_else(|| bolttorrent_services::link_hash(o.link));
        // Known by a hash that is not here: another torrent, whatever its name.
        let own = match &hash {
            Some(h) => self.hashes.get(h)?,
            None => {
                let size = o.size.filter(|s| *s > 0)? as f64;
                let near = |s: u64| (s as f64 - size).abs() <= size * NEAR;
                let named = self.names.get(&bare(o.title))?;
                &named.iter().find(|(s, _)| near(*s))?.1
            }
        };
        m.torrent(own)
    }
}

/// The torrent with this info hash, v1 or v2.
pub fn by_hash<'m>(m: &'m AppModel, hash: &str) -> Option<&'m Torrent> {
    let is = |x: &str| x.eq_ignore_ascii_case(hash);
    m.snap
        .as_deref()?
        .torrents
        .iter()
        .find(|t| is(&t.info_hash) || t.info_hash_v2.as_deref().is_some_and(is))
}

/// How far along the torrent is, in the fewest words: it stands beside a name that is known.
pub fn words(t: &Torrent) -> String {
    match t.state {
        StateName::Downloading if t.selected_bytes > 0 => {
            let done = t.progress_bytes as f64 / t.selected_bytes as f64;
            Lf!("Downloading \u{b7} {share}", "Качается \u{b7} {share}", share = percent(done))
        }
        StateName::Downloading => L("Downloading", "Качается").to_owned(),
        _ => L("In the list", "В списке").to_owned(),
    }
}

/// The dialogs go and the torrent's row is brought into sight, chosen.
pub fn show(m: &mut AppModel, hash: String, cx: &mut Context<AppModel>) {
    let Some((kind, hash)) = by_hash(m, &hash).map(|t| (t.kind, t.info_hash.clone())) else {
        return;
    };
    m.open_search(false, cx);
    m.open_rss(false, cx);
    if m.mode != kind || m.stats_open {
        m.set_mode(kind, cx);
    }
    m.show_in_list(hash, cx);
}

/// A torrent was added from `source`: whatever offers the same link is in the list from now on
/// (a link to a .torrent says nothing of the hash behind it). Kept until the app closes.
pub fn added(m: &mut AppModel, source: &Source, hash: &str) {
    let name = source.key().trim().to_owned();
    let hash = hash.to_ascii_lowercase();
    if let Some(offered) = m.fetched_links.remove(&name) {
        m.added_links.insert(offered, hash.clone());
    }
    m.added_links.insert(name, hash);
}

/// A search plugin fetched `source` for what was offered under `link`: once it is added, the offer
/// is known by its own link.
pub fn fetched(m: &mut AppModel, source: &Source, link: &str) {
    m.fetched_links.insert(source.key().trim().to_owned(), link.trim().to_owned());
}

/// «Показать» for the note that a torrent was added, when it is added from Search or RSS: they
/// stay open over the list.
pub fn show_action(m: &AppModel, hash: &str) -> Option<ToastAction> {
    let hash = hash.to_owned();
    (m.search_open || m.rss_open).then(|| ToastAction::new(L("Show", "Показать"), move |m, cx| show(m, hash.clone(), cx)))
}

/// Changes with what `follow` reads of the list.
fn mark(torrents: &[Torrent]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    for t in torrents {
        t.info_hash.hash(&mut h);
        t.original_name.hash(&mut h);
        t.name.hash(&mut h);
        t.total_bytes.hash(&mut h);
    }
    // Never the mark of nothing read yet.
    h.finish() | 1
}

/// Endings a site leaves out or adds to a name.
const ENDINGS: [&str; 14] = [
    ".torrent", ".mkv", ".mp4", ".avi", ".iso", ".zip", ".rar", ".7z", ".img", ".epub", ".pdf", ".fb2",
    ".mp3", ".flac",
];

/// A name by its words alone: small letters, one space for whatever stood between them, no ending
/// of a file. "Ubuntu-24.04_Desktop.iso" and "ubuntu 24 04 desktop" are the same.
fn bare(name: &str) -> String {
    let low = name.trim().to_lowercase();
    let mut n = low.as_str();
    while let Some(cut) = ENDINGS.iter().find_map(|e| n.strip_suffix(e)) {
        n = cut;
    }
    let mut out = String::with_capacity(n.len());
    for w in n.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_compared_by_their_words() {
        assert_eq!(bare("Ubuntu-24.04_Desktop.iso"), "ubuntu 24 04 desktop");
        assert_eq!(bare("  ubuntu 24.04 (Desktop).iso.torrent "), "ubuntu 24 04 desktop");
        assert_eq!(bare("Ёлки 2010.mkv"), "ёлки 2010");
        assert_ne!(bare("Open Movie S01E01"), bare("Open Movie S01E02"));
        assert_eq!(bare("..."), "");
    }
}
