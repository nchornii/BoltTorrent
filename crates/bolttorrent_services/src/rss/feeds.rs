//! The feeds: their list with its folders, and the reading of one with what is new in it.

use super::*;

/// A change of the feed list that is not a feed's own settings.
#[derive(Clone, Debug, PartialEq)]
pub enum FeedOp {
    AddFolder(String),
    RenameFolder {
        path: String,
        name: String,
    },
    /// Its feeds and folders move one level up; nothing is deleted.
    RemoveFolder(String),
    /// Into a folder ("" = the top), before another feed (None = at the end).
    MoveFeed {
        id: String,
        folder: String,
        before: Option<String>,
    },
    MoveFolder {
        path: String,
        before: Option<String>,
    },
    /// One item, every item of a feed, of a folder, or all (everything None).
    MarkRead {
        item: Option<String>,
        feed: Option<String>,
        folder: Option<String>,
    },
}

impl Rss {
    pub fn feeds(&self) -> Vec<RssFeed> {
        let d = self.data.lock();
        let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
        for i in &d.items {
            let c = counts.entry(i.feed_id.as_str()).or_default();
            c.0 += 1;
            if !i.read {
                c.1 += 1;
            }
        }
        d.feeds
            .iter()
            .map(|f| {
                let (items, unread) = counts.get(f.id.as_str()).copied().unwrap_or_default();
                RssFeed {
                    id: f.id.clone(),
                    url: f.url.clone(),
                    name: display_name(f),
                    enabled: f.enabled,
                    last_unix: f.last_unix,
                    error: f.error.clone(),
                    items,
                    folder: f.folder.clone(),
                    unread,
                    fails: f.fails,
                }
            })
            .collect()
    }

    pub fn folders(&self) -> Vec<String> {
        self.data.lock().folders.clone()
    }

    pub fn add_feed(&self, url: &str, name: Option<String>) -> anyhow::Result<String> {
        let url = feed_address(url)?;
        let mut d = self.data.lock();
        if d.feeds.iter().any(|f| f.url == url) {
            bail!("This feed is already in the list");
        }
        let old_rules = d.rules.clone();
        let id = files::new_id(url);
        d.feeds.push(Feed {
            id: id.clone(),
            url: url.to_owned(),
            name: name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()),
            title: None,
            enabled: true,
            last_unix: None,
            error: None,
            folder: String::new(),
            fails: 0,
        });
        // an imported rule that named this feed by its address now names it by its id
        for r in &mut d.rules {
            for f in &mut r.feeds {
                if f == url {
                    *f = id.clone();
                }
            }
        }
        if let Err(e) = files::save(&self.file, &*d) {
            d.rules = old_rules;
            d.feeds.pop();
            return Err(e);
        }
        drop(d);
        // A rule made from the look takes what was shown, not what another fetch would bring.
        if let Some(l) = self.looked.lock().take_if(|l| l.url == url) {
            self.merge(&id, l.feed, l.at);
        }
        self.bump();
        self.wake.notify_one();
        Ok(id)
    }

    /// Fetches a feed that is not in the list: its items as the list would have them, in the order
    /// it would take them in. Nothing is kept but for `add_feed` of the same address.
    pub async fn look(
        &self,
        http: &reqwest::Client,
        indexers: &Indexers,
        url: &str,
    ) -> anyhow::Result<Vec<RssItem>> {
        let url = feed_address(url)?;
        let mut feed = feed::fetch(http, &indexers.keyed(url), &[], FEED_TIMEOUT).await?;
        let at = now_unix();
        let items = {
            let d = self.data.lock();
            newest(&mut feed, d.options.max_articles as usize, at);
            let taken: HashSet<&str> = d.taken.iter().map(String::as_str).collect();
            let mut seen = HashSet::new();
            let new = feed.items.iter().map(|p| Item::new("", p.clone(), at, false));
            new.filter(|i| seen.insert(i.id.clone()))
                .map(|i| {
                    let had = torrent_key(&i.title, &i.link).is_some_and(|k| taken.contains(k.as_str()));
                    RssItem { pub_unix: Some(i.when()), ..i.shown(had) }
                })
                .collect()
        };
        *self.looked.lock() = Some(Looked { url: url.to_owned(), feed, at });
        Ok(items)
    }

    pub fn remove_feed(&self, id: &str) -> anyhow::Result<()> {
        let mut d = self.data.lock();
        let index = d
            .feeds
            .iter()
            .position(|f| f.id == id)
            .context("No such feed")?;
        let old_rules = d.rules.clone();
        let removed = d.feeds.remove(index);
        // Move article ownership instead of duplicating every title, URL and link list.
        let mut removed_items = Vec::new();
        let items = std::mem::take(&mut d.items);
        d.items = Vec::with_capacity(items.len());
        for (i, article) in items.into_iter().enumerate() {
            if article.feed_id == id { removed_items.push((i, article)); }
            else { d.items.push(article); }
        }
        // An empty filter matches ALL feeds. Use the same pending URL as imported
        // rules so removing a feed can never widen a rule to unrelated downloads.
        for r in &mut d.rules {
            for f in &mut r.feeds {
                if f == id {
                    f.clone_from(&removed.url);
                }
            }
        }
        if let Err(e) = files::save(&self.file, &*d) {
            d.rules = old_rules;
            d.feeds.insert(index, removed);
            let mut retained = std::mem::take(&mut d.items).into_iter();
            let mut restored = Vec::with_capacity(retained.len() + removed_items.len());
            for (at, item) in removed_items {
                restored.extend(retained.by_ref().take(at - restored.len()));
                restored.push(item);
            }
            restored.extend(retained);
            d.items = restored;
            return Err(e);
        }
        self.removed.lock().insert(removed.id, removed.url);
        self.versions.lock().remove(id);
        drop(d);
        self.bump();
        Ok(())
    }

    /// Another address for a feed (a new passkey, a site that moved). The feed keeps its id, its
    /// articles and what was downloaded from it.
    pub fn set_feed_url(&self, id: &str, url: &str) -> anyhow::Result<()> {
        let url = feed_address(url)?;
        let mut d = self.data.lock();
        if d.feeds.iter().any(|f| f.url == url && f.id != id) {
            bail!("This feed is already in the list");
        }
        let index = d
            .feeds
            .iter()
            .position(|f| f.id == id)
            .context("No such feed")?;
        let before = d.feeds[index].clone();
        let f = &mut d.feeds[index];
        f.url = url.to_owned();
        f.last_unix = None;
        f.error = None;
        f.fails = 0;
        if let Err(e) = files::save(&self.file, &*d) {
            d.feeds[index] = before;
            return Err(e);
        }
        self.versions.lock().remove(id);
        drop(d);
        self.bump();
        self.wake.notify_one();
        Ok(())
    }

    pub fn set_feed(&self, id: &str, name: Option<String>, enabled: bool) -> anyhow::Result<()> {
        let mut d = self.data.lock();
        let index = d
            .feeds
            .iter()
            .position(|f| f.id == id)
            .context("No such feed")?;
        let f = &mut d.feeds[index];
        let before = f.clone();
        let name = name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
        // The name it shows already (its own title, or the host before the first fetch) is not
        // a name of the user's: switching a feed on or off passes it back, and keeping it would
        // freeze the title the feed has today.
        f.name = match name {
            Some(n) if f.name.is_none() && n == display_name(f) => None,
            other => other,
        };
        let woke = enabled && !f.enabled;
        f.enabled = enabled;
        if let Err(e) = files::save(&self.file, &*d) {
            d.feeds[index] = before;
            return Err(e);
        }
        drop(d);
        self.bump();
        if woke {
            self.wake.notify_one();
        }
        Ok(())
    }

    /// Folders, the order of feeds and folders, and read marks.
    pub fn feed_op(&self, op: FeedOp) -> anyhow::Result<()> {
        let mut d = self.data.lock();
        let before = (d.feeds.clone(), d.folders.clone());
        let mut marked = Vec::new();
        match op {
            FeedOp::AddFolder(path) => {
                let path = clean_folder(&path);
                if path.is_empty() {
                    bail!("Name the folder");
                }
                if d.folders.contains(&path) {
                    bail!("There is a folder of this name already");
                }
                // its parents too, so the tree has no gaps
                let mut at = String::new();
                for part in path.split(FOLDER_SEP) {
                    if !at.is_empty() {
                        at.push(FOLDER_SEP);
                    }
                    at.push_str(part);
                    if !d.folders.contains(&at) {
                        d.folders.push(at.clone());
                    }
                }
            }
            FeedOp::RenameFolder { path, name } => {
                let name = name.trim().replace(['\\', '/'], " ");
                if name.trim().is_empty() {
                    bail!("Name the folder");
                }
                if !d.folders.contains(&path) {
                    bail!("No such folder");
                }
                let parent = parent_of(&path);
                let new = if parent.is_empty() {
                    name.trim().to_owned()
                } else {
                    format!("{parent}{FOLDER_SEP}{}", name.trim())
                };
                if new != path && d.folders.contains(&new) {
                    bail!("There is a folder of this name already");
                }
                let swap = |p: &str| -> String {
                    if within(p, &path) {
                        format!("{new}{}", &p[path.len()..])
                    } else {
                        p.to_owned()
                    }
                };
                d.folders = d.folders.iter().map(|p| swap(p)).collect();
                for f in &mut d.feeds {
                    f.folder = swap(&f.folder);
                }
            }
            FeedOp::RemoveFolder(path) => {
                if !d.folders.contains(&path) {
                    bail!("No such folder");
                }
                let parent = parent_of(&path);
                let up = |p: &str| -> String {
                    let rest = p[path.len()..].trim_start_matches(FOLDER_SEP);
                    match (parent.is_empty(), rest.is_empty()) {
                        (true, _) => rest.to_owned(),
                        (false, true) => parent.clone(),
                        (false, false) => format!("{parent}{FOLDER_SEP}{rest}"),
                    }
                };
                let mut folders: Vec<String> = Vec::new();
                for p in &d.folders {
                    if *p == path {
                        continue;
                    }
                    let n = if within(p, &path) { up(p) } else { p.clone() };
                    if !n.is_empty() && !folders.contains(&n) {
                        folders.push(n);
                    }
                }
                d.folders = folders;
                for f in &mut d.feeds {
                    if within(&f.folder, &path) {
                        f.folder = up(&f.folder);
                    }
                }
            }
            FeedOp::MoveFeed { id, folder, before } => {
                let folder = clean_folder(&folder);
                if !folder.is_empty() && !d.folders.contains(&folder) {
                    bail!("No such folder");
                }
                let Some(at) = d.feeds.iter().position(|f| f.id == id) else {
                    bail!("No such feed");
                };
                let mut f = d.feeds.remove(at);
                f.folder = folder;
                let to = before
                    .and_then(|b| d.feeds.iter().position(|x| x.id == b))
                    .unwrap_or(d.feeds.len());
                d.feeds.insert(to, f);
            }
            FeedOp::MoveFolder { path, before } => {
                let Some(at) = d.folders.iter().position(|p| *p == path) else {
                    bail!("No such folder");
                };
                let p = d.folders.remove(at);
                let to = before
                    .and_then(|b| d.folders.iter().position(|x| *x == b))
                    .unwrap_or(d.folders.len());
                d.folders.insert(to, p);
            }
            FeedOp::MarkRead { item, feed, folder } => {
                let in_folder: Option<HashSet<String>> = folder.map(|folder| {
                    d.feeds
                        .iter()
                        .filter(|f| within(&f.folder, &folder))
                        .map(|f| f.id.clone())
                        .collect()
                });
                for (index, i) in d.items.iter_mut().enumerate() {
                    let hit = match (&item, &feed, &in_folder) {
                        (Some(id), _, _) => i.id == *id,
                        (None, Some(f), _) => i.feed_id == *f,
                        (None, None, Some(set)) => set.contains(&i.feed_id),
                        (None, None, None) => true,
                    };
                    if hit && !i.read {
                        marked.push(index);
                        i.read = true;
                    }
                }
            }
        }
        if let Err(e) = files::save(&self.file, &*d) {
            (d.feeds, d.folders) = before;
            for index in marked { d.items[index].read = false; }
            return Err(e);
        }
        drop(d);
        self.bump();
        Ok(())
    }

    /// Items of one feed or of all, newest first.
    pub fn items(&self, feed_id: Option<&str>) -> Vec<RssItem> {
        let d = self.data.lock();
        let done: HashSet<&str> = d.downloaded.iter().map(String::as_str).collect();
        let mut list: Vec<&Item> = d
            .items
            .iter()
            .filter(|i| feed_id.is_none_or(|f| i.feed_id == f))
            .collect();
        list.sort_by_key(|i| std::cmp::Reverse(i.when()));
        list.into_iter()
            .map(|i| i.shown(done.contains(i.id.as_str())))
            .collect()
    }

    /// Enabled feeds whose turn has come; a failing feed waits longer each time.
    pub fn due(&self, mins: u32, now: u64) -> Vec<String> {
        let every = u64::from(mins.max(1)) * 60;
        let d = self.data.lock();
        d.feeds
            .iter()
            .filter(|f| {
                f.enabled
                    && f.last_unix
                        .is_none_or(|t| now >= t.saturating_add(wait_secs(every, f.fails)))
            })
            .map(|f| f.id.clone())
            .collect()
    }

    /// Takes in a fetched feed; returns how many items are new.
    pub fn merge(&self, id: &str, mut parsed: ParsedFeed, now: u64) -> usize {
        let mut data = self.data.lock();
        let d = &mut *data;
        let max = d.options.max_articles as usize;
        newest(&mut parsed, max, now);
        let Some(feed) = d.feeds.iter_mut().find(|f| f.id == id) else {
            return 0;
        };
        feed.last_unix = Some(now);
        feed.error = None;
        feed.fails = 0;
        if parsed.title.is_some() {
            feed.title = parsed.title;
        }
        let mut known: HashMap<String, usize> = d
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.feed_id == id)
            .map(|(n, i)| (i.id.clone(), n))
            .collect();
        let taken: HashSet<&str> = d.taken.iter().map(String::as_str).collect();
        let done: HashSet<&str> = d.downloaded.iter().map(String::as_str).collect();
        let mut again: Vec<String> = Vec::new();
        let mut fresh: HashSet<String> = HashSet::new();
        for p in parsed.items {
            let key = if p.guid.is_empty() { &p.link } else { &p.guid };
            let iid = item_id(id, key);
            if let Some(&n) = known.get(&iid) {
                let i = &mut d.items[n];
                i.title = p.title;
                i.link = p.link;
                i.size = p.size.or(i.size);
                i.pub_unix = p.pub_unix.or(i.pub_unix);
                i.info_url = p.info_url.or(i.info_url.take());
                i.links = p.content_links;
                i.page_link = p.page_link;
                i.info_hash = p.info_hash.or(i.info_hash.take());
                continue;
            }
            known.insert(iid.clone(), d.items.len());
            fresh.insert(iid.clone());
            // downloaded already, from a feed that was removed or under another id
            let have = torrent_key(&p.title, &p.link).is_some_and(|k| taken.contains(k.as_str()));
            if have && !done.contains(iid.as_str()) {
                again.push(iid.clone());
            }
            d.items.push(Item::new(id, p, now, have));
        }
        d.downloaded.append(&mut again);
        // keep the newest items of this feed
        let mut mine: Vec<(u64, String)> = d
            .items
            .iter()
            .filter(|i| i.feed_id == id)
            .map(|i| (i.when(), i.id.clone()))
            .collect();
        if mine.len() > max {
            mine.sort_by_key(|(w, _)| std::cmp::Reverse(*w));
            let old: HashSet<String> = mine.split_off(max).into_iter().map(|(_, i)| i).collect();
            d.items.retain(|i| !old.contains(&i.id));
            fresh.retain(|i| !old.contains(i));
        }
        trim_memory(d);
        self.save(d);
        drop(data);
        self.bump();
        fresh.len()
    }

    /// The server said that the feed is as it was: fetched, with nothing to take in.
    fn unchanged(&self, id: &str, now: u64) {
        let mut d = self.data.lock();
        if let Some(f) = d.feeds.iter_mut().find(|f| f.id == id) {
            f.last_unix = Some(now);
            f.error = None;
            f.fails = 0;
            self.save(&d);
        }
        drop(d);
        self.bump();
    }

    pub(super) fn set_error(&self, id: &str, error: String, now: u64) {
        let mut d = self.data.lock();
        if let Some(f) = d.feeds.iter_mut().find(|f| f.id == id) {
            f.last_unix = Some(now);
            f.error = Some(error);
            f.fails = f.fails.saturating_add(1);
            self.save(&d);
        }
        drop(d);
        self.bump();
    }

    /// Fetches one feed and takes in its items; the error is also kept on the feed. `whole`: read
    /// it again even if the server would say that nothing has changed (a refresh by hand).
    pub async fn refresh_feed(
        &self,
        http: &reqwest::Client,
        indexers: &Indexers,
        id: &str,
        whole: bool,
    ) -> anyhow::Result<usize> {
        let (url, name) = {
            let d = self.data.lock();
            let f = d
                .feeds
                .iter()
                .find(|f| f.id == id)
                .context("No such feed")?;
            (f.url.clone(), display_name(f))
        };
        let now = now_unix();
        let known = self
            .versions
            .lock()
            .get(id)
            .filter(|(_, at)| !whole && now < at.saturating_add(FULL_READ_SECS))
            .map(|(v, _)| v.clone());
        match feed::fetch_changed(http, &indexers.keyed(&url), known.as_ref(), FEED_TIMEOUT).await {
            Ok(None) => {
                self.unchanged(id, now_unix());
                tracing::debug!("RSS: {name}: not changed");
                Ok(0)
            }
            Ok(Some((parsed, version))) => {
                let fresh = self.merge(id, parsed, now_unix());
                self.versions.lock().insert(id.to_owned(), (version, now));
                if fresh > 0 {
                    tracing::info!("RSS: {name}: {fresh} new");
                } else {
                    tracing::debug!("RSS: {name}: nothing new");
                }
                Ok(fresh)
            }
            Err(e) => {
                let text = format!("{e:#}");
                tracing::warn!("RSS: {name}: {text}");
                self.set_error(id, text.clone(), now_unix());
                bail!(text)
            }
        }
    }

    /// The feeds' ids and addresses, for rules in qBittorrent's format.
    pub fn feed_urls(&self) -> Vec<(String, String)> {
        self.data
            .lock()
            .feeds
            .iter()
            .map(|f| (f.id.clone(), f.url.clone()))
            .collect()
    }
}

pub(super) async fn refresh_all(
    state: &Arc<AppState>,
    ids: Vec<String>,
    whole: bool,
) -> Vec<anyhow::Result<usize>> {
    refresh_each(&state.rss, ids, |id| {
        let st = state.clone();
        async move { st.rss.refresh_feed(&st.http(), &st.indexers, &id, whole).await }
    })
    .await
}

/// Runs `refresh` for every feed at once, results in the order of `ids`. A refresh that panics
/// still leaves an error and the time on its feed, so the feed waits its turn instead of being
/// fetched (and panicking) again on every pass.
pub(super) async fn refresh_each<F, Fut>(rss: &Rss, ids: Vec<String>, refresh: F) -> Vec<anyhow::Result<usize>>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<usize>> + Send + 'static,
{
    let mut set = tokio::task::JoinSet::new();
    let mut tasks = HashMap::new();
    for (n, id) in ids.into_iter().enumerate() {
        let task = refresh(id.clone());
        let handle = set.spawn(async move { (n, task.await) });
        tasks.insert(handle.id(), (n, id));
    }
    let mut out: Vec<(usize, anyhow::Result<usize>)> = Vec::new();
    while let Some(r) = set.join_next_with_id().await {
        match r {
            Ok((_, r)) => out.push(r),
            Err(e) => {
                let Some((n, id)) = tasks.get(&e.id()) else {
                    continue;
                };
                let text = if e.is_panic() {
                    "Internal error while reading the feed"
                } else {
                    "The refresh was cancelled"
                };
                tracing::error!("RSS: feed {id}: {text} ({e})");
                rss.set_error(id, text.to_owned(), now_unix());
                out.push((*n, Err(anyhow::anyhow!(text))));
            }
        }
    }
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, r)| r).collect()
}

/// A feed longer than what is kept: only its newest are looked at (those without a date in the
/// feed's own order), or the rest would come back as new on every refresh.
fn newest(feed: &mut ParsedFeed, max: usize, now: u64) {
    if feed.items.len() > max {
        feed.items.sort_by_key(|p| std::cmp::Reverse(p.pub_unix.unwrap_or(now)));
        feed.items.truncate(max);
    }
}

/// A folder path without empty levels and spaces around them.
pub fn clean_folder(path: &str) -> String {
    path.split(['\\', '/'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(&FOLDER_SEP.to_string())
}

fn parent_of(path: &str) -> String {
    path.rsplit_once(FOLDER_SEP)
        .map_or(String::new(), |(p, _)| p.to_owned())
}

/// `path` is `folder` or inside it.
fn within(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|r| r.starts_with(FOLDER_SEP))
}

/// The wait after the last fetch: the interval, doubled with each failure in a row.
pub(super) fn wait_secs(every: u64, fails: u32) -> u64 {
    if fails <= 1 {
        return every;
    }
    let factor = 1u64 << (fails - 1).min(10);
    every
        .saturating_mul(factor)
        .min(MAX_BACKOFF_SECS.max(every))
}

/// An address of a feed as typed, tidied and checked.
pub(super) fn feed_address(url: &str) -> anyhow::Result<&str> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) || url.len() < 10 {
        bail!("Use an http:// or https:// address of the feed");
    }
    Ok(url)
}
