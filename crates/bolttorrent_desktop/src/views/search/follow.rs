//! «Качать новые серии» of a search result: from a feed that has releases of the same name, or,
//! when an indexer found it, from the search itself: its answer is a feed (`torznab` is RSS).

use std::collections::HashMap;

use bolttorrent_services::release;
use gpui_kit::{AppContext as _, Context};

use super::SearchView;
use crate::views::after::After as _;
use crate::{
    api::{Indexer, SearchResult},
    i18n::Lf,
    model::{LikeFrom, NewFeed},
};

/// How a result can be followed.
pub(super) enum Way {
    /// These feeds have it.
    Feeds(Vec<String>),
    /// The indexer that found it.
    Search(Indexer),
}

/// A name as two sources may write it.
fn plain(name: &str) -> String {
    let words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.collect::<Vec<_>>().join(" ").to_lowercase()
}

impl SearchView {
    /// Reads which names the feeds have, away from the window's thread.
    pub(super) fn read_fed(&mut self, cx: &mut Context<Self>) {
        let call = self.model.read(cx).backend().rss_items(None);
        let task = cx.background_spawn(async move {
            let mut fed: HashMap<String, Vec<String>> = HashMap::new();
            for x in call.await.unwrap_or_default() {
                let r = release::parse(&x.title);
                if r.is_series() && !r.name.is_empty() {
                    let feeds = fed.entry(plain(&r.name)).or_default();
                    if !feeds.contains(&x.feed_id) {
                        feeds.push(x.feed_id);
                    }
                }
            }
            fed
        });
        cx.after(task, move |this, fed, cx| {
            this.fed = fed;
            cx.notify();
        });
    }

    /// How new episodes of this result can be had; None: it is no series, or nothing brings them.
    pub(super) fn follows(&self, r: &SearchResult) -> Option<Way> {
        let rel = release::parse(&r.title);
        if !rel.is_series() || rel.name.is_empty() {
            return None;
        }
        if let Some(feeds) = self.fed.get(&plain(&rel.name)) {
            return Some(Way::Feeds(feeds.clone()));
        }
        if r.plugin.is_some() {
            return None;
        }
        // Jackett names its trackers behind its own name.
        let ix = self.indexers.iter().flatten().find(|i| i.enabled && r.indexer.starts_with(&i.name));
        ix.cloned().map(Way::Search)
    }

    /// Opens the page that makes the rule, over in RSS; leaving it leads back here.
    pub(super) fn follow(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(r) = self.result(key) else { return };
        let had = self.here(&r, cx).is_some();
        let (feeds, search) = match self.follows(&r) {
            None => return,
            Some(Way::Feeds(f)) => (f, None),
            Some(Way::Search(ix)) => {
                let name = release::parse(&r.title).name;
                let Some(url) = ix.search_feed(&name) else { return };
                let name = Lf!("Search: {name}", "Поиск: {name}");
                (Vec::new(), Some(NewFeed { url, name }))
            }
        };
        self.save_session(cx);
        self.model.update(cx, |m, cx| {
            m.rss_like = Some(LikeFrom { title: r.title, had, feeds, search });
            m.open_search(false, cx);
            m.open_rss(true, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_same_however_it_is_written() {
        assert_eq!(plain("Open.Movie"), plain("open movie"));
    }
}
