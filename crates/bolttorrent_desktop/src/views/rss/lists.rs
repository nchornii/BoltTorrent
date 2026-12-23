//! The feeds and rules as lists: what is opened, which folder a feed is in, what is asked for next.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tab {
    Items,
    Rules,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Field {
    AddUrl,
    Name,
    Must,
    Not,
    Episodes,
    Like,
    Rename,
    NewFolder,
}

/// What is being changed in place in the feed list.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Renaming {
    Feed(String),
    Folder(String),
    /// A feed's address (a new passkey, a site that moved).
    Address(String),
}

/// What the open menu is of.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Menu {
    /// An article, by its key.
    Item(u64),
    Feed(String),
    Folder(String),
    /// The folders a feed can go to.
    MoveFeed(String),
    /// A rule, by its id.
    Rule(String),
    /// qBittorrent's rule files.
    Rules,
}

/// The articles shown, by their places in `items`, and the key of each: worked out again when the
/// articles, the choice or the filter change.
#[derive(Default)]
pub(super) struct Order {
    pub(super) of: Option<(u64, Option<String>, Option<String>, String)>,
    pub(super) rows: Rc<Vec<usize>>,
    pub(super) keys: Rc<Vec<u64>>,
    pub(super) unread: usize,
}

/// A line of the feed list: a folder or a feed, how deep.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Entry {
    Folder { path: String, depth: usize },
    Feed { index: usize, depth: usize },
}

/// The feed list as a tree: at each level its folders (in the user's order), then its feeds.
pub(super) fn tree(folders: &[String], feeds: &[RssFeed]) -> Vec<Entry> {
    fn level(at: &str, depth: usize, folders: &[String], feeds: &[RssFeed], out: &mut Vec<Entry>) {
        for f in folders {
            let parent = f
                .rsplit_once(bolttorrent_services::FOLDER_SEP)
                .map_or("", |(p, _)| p);
            if parent == at {
                out.push(Entry::Folder {
                    path: f.clone(),
                    depth,
                });
                level(f, depth + 1, folders, feeds, out);
            }
        }
        for (index, feed) in feeds.iter().enumerate() {
            // a feed in a folder that is gone shows at the top
            let here = if folders.contains(&feed.folder) {
                feed.folder.as_str()
            } else {
                ""
            };
            if here == at {
                out.push(Entry::Feed { index, depth });
            }
        }
    }
    let mut out = Vec::new();
    level("", 0, folders, feeds, &mut out);
    out
}

/// The last level of a folder path.
pub(super) fn folder_name(path: &str) -> &str {
    path.rsplit(bolttorrent_services::FOLDER_SEP)
        .next()
        .unwrap_or(path)
}

/// `path` is `folder` or inside it.
pub(super) fn in_folder(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|r| r.starts_with(bolttorrent_services::FOLDER_SEP))
}

/// The feed list as it is once `path` is removed: its folders and feeds a level up (as
/// `bolttorrent_services::rss` does it), for the moments «Вернуть» is offered.
pub(super) fn without_folder(folders: &[String], feeds: &[RssFeed], path: &str) -> (Vec<String>, Vec<RssFeed>) {
    let sep = bolttorrent_services::FOLDER_SEP;
    let parent = path.rsplit_once(sep).map_or("", |(a, _)| a).to_owned();
    let up = |p: &str| -> String {
        let rest = p[path.len()..].trim_start_matches(sep);
        match (parent.is_empty(), rest.is_empty()) {
            (true, _) => rest.to_owned(),
            (false, true) => parent.clone(),
            (false, false) => format!("{parent}{sep}{rest}"),
        }
    };
    let mut out: Vec<String> = Vec::new();
    for p in folders {
        if p == path {
            continue;
        }
        let n = if in_folder(p, path) { up(p) } else { p.clone() };
        if !n.is_empty() && !out.contains(&n) {
            out.push(n);
        }
    }
    let feeds = feeds
        .iter()
        .cloned()
        .map(|mut f| {
            if in_folder(&f.folder, path) {
                f.folder = up(&f.folder);
            }
            f
        })
        .collect();
    (out, feeds)
}

/// The feeds a rule names follow the list: one that was removed is named by its address (as
/// the engine keeps it, so the rule never widens to every feed), and one that is in the list
/// (again) by its id. Rules being edited keep their edits.
pub(super) fn follow_feeds(rules: &mut [RssRule], old: &[RssFeed], new: &[RssFeed]) {
    for f in rules.iter_mut().flat_map(|r| &mut r.feeds) {
        if let Some(n) = new.iter().find(|n| n.url == *f) {
            f.clone_from(&n.id);
        } else if !new.iter().any(|n| n.id == *f)
            && let Some(gone) = old.iter().find(|o| o.id == *f)
        {
            f.clone_from(&gone.url);
        }
    }
}
