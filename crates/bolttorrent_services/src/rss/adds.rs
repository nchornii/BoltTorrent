//! What the rules want goes to Intake, each torrent once: planned, added, remembered, and tried again
//! when it failed.

use super::*;

/// Adds of one pass under way at once, when some of them take long.
const MAX_ADDS: usize = 4;

/// An add that takes longer than this no longer holds up the next one.
const QUICK_ADD: Duration = Duration::from_secs(3);

/// What a rule match turns into.
#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub item_id: String,
    pub title: String,
    pub link: String,
    pub rule: String,
    pub rule_id: String,
    pub folder: Option<String>,
    pub category: Option<String>,
    pub paused: bool,
    pub tags: Vec<String>,
    pub layout: Option<ContentLayout>,
    /// Episodes the smart filter remembers once the item is added.
    pub episodes: Vec<String>,
    /// The article's date: the rule's last match once added.
    pub when: u64,
    pub page_link: bool,
}

impl Rss {
    /// The items the enabled rules want and that were not added yet, oldest first, each once.
    /// The first rule (in the list's order) that takes an item gets it.
    pub fn plan(&self, now: u64) -> Vec<Planned> {
        let d = self.data.lock();
        if !d.options.auto_download {
            return Vec::new();
        }
        let Ok(smart) = SmartFilter::new(&d.options.smart_filters) else {
            return Vec::new();
        };
        let repacks = d.options.download_repacks;
        let mut judges: Vec<Judge> = d
            .rules
            .iter()
            .filter(|r| r.enabled)
            .filter_map(|r| Judge::new(r).ok())
            .collect();
        if judges.is_empty() {
            return Vec::new();
        }
        let on: HashSet<&str> = d
            .feeds
            .iter()
            .filter(|f| f.enabled)
            .map(|f| f.id.as_str())
            .collect();
        let done: HashSet<&str> = d.downloaded.iter().map(String::as_str).collect();
        let taken: HashSet<&str> = d.taken.iter().map(String::as_str).collect();
        // the torrents of this pass: the same one may be in two feeds
        let mut now_taken: HashSet<String> = HashSet::new();
        let failures = self.failures.lock();
        let mut items: Vec<&Item> = d
            .items
            .iter()
            .filter(|i| on.contains(i.feed_id.as_str()) && !done.contains(i.id.as_str()))
            .filter(|i| {
                failures.get(&i.id).is_none_or(|&(tries, last)| {
                    tries != GIVEN_UP && now >= last.saturating_add(retry_wait_secs(tries))
                })
            })
            .collect();
        items.sort_by_key(|i| i.when());
        let mut out = Vec::new();
        for i in items {
            for j in &mut judges {
                let Some(episodes) = j.take(&smart, repacks, &i.feed_id, &i.title, i.when()) else {
                    continue;
                };
                if torrent_key(&i.title, &i.link)
                    .is_some_and(|k| taken.contains(k.as_str()) || !now_taken.insert(k))
                {
                    break;
                }
                let r = j.rule;
                out.push(Planned {
                    item_id: i.id.clone(),
                    title: i.title.clone(),
                    link: i.link.clone(),
                    rule: r.name.clone(),
                    rule_id: r.id.clone(),
                    folder: r.folder.clone(),
                    category: r.category.clone(),
                    paused: r.paused,
                    tags: r.tags.clone(),
                    layout: r.content_layout,
                    episodes,
                    when: i.when(),
                    page_link: i.page_link,
                });
                break;
            }
        }
        out
    }

    /// A link was added by hand: the articles that offer it count as downloaded, as when a
    /// rule takes them. `hash`: the torrent's info hash, when known.
    pub fn mark_link_downloaded(&self, link: &str, hash: Option<&str>) {
        let link = link.trim();
        let ids: Vec<String> = {
            let d = self.data.lock();
            d.items
                .iter()
                .filter(|i| i.link == link || i.links.iter().any(|l| l == link))
                .filter(|i| !d.downloaded.contains(&i.id))
                .map(|i| i.id.clone())
                .collect()
        };
        for id in ids {
            self.mark_downloaded(&id, hash);
        }
    }

    /// The item is added (or was in the list). `hash`: the torrent's info hash, when known.
    pub fn mark_downloaded(&self, item_id: &str, hash: Option<&str>) {
        self.failures.lock().remove(item_id);
        let mut d = self.data.lock();
        if !d.downloaded.iter().any(|i| i == item_id) {
            d.downloaded.push(item_id.to_owned());
        }
        let mut keys: Vec<String> = hash.map(hash_key).into_iter().collect();
        if let Some(i) = d.items.iter_mut().find(|i| i.id == item_id) {
            i.read = true;
            i.got = hash.map(str::to_owned).or(i.got.take());
            keys.extend(torrent_key(&i.title, &i.link));
        }
        for k in keys {
            if !d.taken.contains(&k) {
                d.taken.push(k);
            }
        }
        self.save(&d);
        drop(d);
        self.bump();
    }

    /// A rule took an item: its last match and the episodes it remembers.
    pub fn accept(&self, rule_id: &str, when: u64, episodes: &[String]) {
        let mut d = self.data.lock();
        let Some(r) = d.rules.iter_mut().find(|r| r.id == rule_id) else {
            return;
        };
        r.last_match = Some(r.last_match.map_or(when, |l| l.max(when)));
        for e in episodes {
            if !r.previously_matched.contains(e) {
                r.previously_matched.push(e.clone());
            }
        }
        self.save(&d);
    }

    pub fn mark_failed(&self, item_id: &str, now: u64) {
        let mut f = self.failures.lock();
        let e = f.entry(item_id.to_owned()).or_insert((0, now));
        *e = (e.0.saturating_add(1), now);
    }

    pub(super) fn give_up(&self, item_id: &str) {
        self.failures
            .lock()
            .insert(item_id.to_owned(), (GIVEN_UP, now_unix()));
    }

    /// Whether a planned item is still to be added: a pass may last, and meanwhile the rule can
    /// be switched off or the item added by another pass.
    fn still_wanted(&self, p: &Planned) -> bool {
        let d = self.data.lock();
        d.options.auto_download
            && d.rules.iter().any(|r| r.id == p.rule_id && r.enabled)
            && !d.downloaded.contains(&p.item_id)
    }
}

/// Adds what the rules want to Intake. Waits while Intake is not up: the engine needs it.
pub async fn apply_rules(state: &Arc<AppState>) {
    let _turn = state.rss.apply.lock().await;
    if !state.engine.snapshot().intake_link.is_up() {
        return;
    }
    let planned = state.rss.plan(now_unix());
    add_each(planned, QUICK_ADD, |p| {
        let state = state.clone();
        async move { add_one(&state, p).await }
    })
    .await;
}

/// One after another while the adds are quick, so the queue keeps the articles' order. One that
/// takes longer than `quick` (a magnet nobody has, a slow server) lets the next ones go on, a few
/// at a time.
pub(super) async fn add_each<F, Fut>(planned: Vec<Planned>, quick: Duration, add: F)
where
    F: Fn(Planned) -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    let mut under_way = tokio::task::JoinSet::new();
    for p in planned {
        if under_way.len() >= MAX_ADDS {
            under_way.join_next().await;
        }
        under_way.spawn(add(p));
        let _ = tokio::time::timeout(quick, under_way.join_next()).await;
    }
    while under_way.join_next().await.is_some() {}
}

async fn add_one(state: &Arc<AppState>, p: Planned) {
    let rss = &state.rss;
    if !rss.still_wanted(&p) {
        return;
    }
    let before = state.engine.snapshot();
    let download_dir = state.settings.lock().download_dir.clone();
    let Some(req) = request(&p, &before.settings, &download_dir) else {
        tracing::warn!("RSS: \"{}\" has no magnet or http link; skipped", p.title);
        rss.give_up(&p.item_id);
        return;
    };
    if let Some(c) = p.category.as_ref().filter(|_| req.opts.category.is_none()) {
        tracing::warn!(
            "RSS: rule \"{}\" names the category \"{c}\", which is not there any more",
            p.rule
        );
    }
    match state.engine.add_request(req).await {
        Ok(hash) => {
            rss.mark_downloaded(&p.item_id, Some(&hash));
            rss.accept(&p.rule_id, p.when, &p.episodes);
            if before.torrents.iter().any(|t| t.info_hash == hash) {
                // "Merge trackers" answers as if it were added: its name, category and tags are
                // the user's and stay as they are.
                tracing::info!("RSS: \"{}\" is already in the list", p.title);
                return;
            }
            tracing::info!("RSS: rule \"{}\" added \"{}\"", p.rule, p.title);
            if !p.tags.is_empty() {
                let category = p.category.filter(|c| {
                    let known = &before.settings.categories;
                    known.iter().any(|x| &x.name == c)
                });
                let set = state.engine.set_torrent_meta(&hash, None, category, p.tags);
                if let Err(e) = set.await {
                    tracing::warn!("RSS: could not set the tags of \"{}\": {e:#}", p.title);
                }
            }
        }
        Err(e) => {
            let text = format!("{e:#}");
            if text.contains("already in the list") {
                tracing::info!("RSS: \"{}\" is already in the list", p.title);
                rss.mark_downloaded(&p.item_id, None);
                rss.accept(&p.rule_id, p.when, &p.episodes);
            } else if p.page_link
                && (text.contains(bolttorrent_core::engine::NOT_A_TORRENT)
                    || text.contains("Invalid .torrent file"))
            {
                // The address answered, and not with a torrent. A server that is down or busy is
                // another matter: it is asked again.
                tracing::warn!(
                    "RSS: rule \"{}\" matched \"{}\", but its link is a web page, not a torrent; \
                     open it from the RSS window: {text}",
                    p.rule,
                    p.title
                );
                rss.give_up(&p.item_id);
            } else {
                tracing::warn!(
                    "RSS: rule \"{}\" could not add \"{}\": {text}",
                    p.rule,
                    p.title
                );
                rss.mark_failed(&p.item_id, now_unix());
            }
        }
    }
}

/// What a match of a rule is added with; None when its link is not one the engine takes.
pub(super) fn request(p: &Planned, settings: &EngineSettings, download_dir: &str) -> Option<AddRequest> {
    let source = source_of(&p.link)?;
    // A category that is gone since the rule was written does not stop the download.
    let category = p
        .category
        .as_ref()
        .and_then(|c| settings.categories.iter().find(|x| &x.name == c));
    // the rule's folder, else its category's folder, else the download folder
    let folder = p
        .folder
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| category.and_then(|c| c.folder.clone()))
        .unwrap_or_else(|| PathBuf::from(download_dir));
    Some(AddRequest {
        source,
        kind: Kind::Intake,
        folder,
        only_files: None,
        start_paused: p.paused,
        ratio_limit: settings.default_ratio_limit,
        opts: bolttorrent_core::adding::AddOptions {
            layout: p.layout,
            category: category.map(|c| c.name.clone()),
            // A folder of its own wins over automatic mode, as for a watch folder.
            auto_tmm: p.folder.is_some().then_some(false),
            ..Default::default()
        },
    })
}

pub(super) fn display_name(f: &Feed) -> String {
    f.name
        .clone()
        .or_else(|| f.title.clone())
        .unwrap_or_else(|| host(&f.url))
}

/// The wait after `tries` failed adds of an item.
pub(super) fn retry_wait_secs(tries: u32) -> u64 {
    (60 * 4u64.pow(tries.saturating_sub(1).min(5))).min(RETRY_CAP_SECS)
}

/// Forgets the oldest downloads past the limits, but none whose article is still in a feed: the
/// rules would take it again.
pub(super) fn trim_memory(d: &mut Data) {
    if d.downloaded.len() > MAX_REMEMBERED {
        let here: HashSet<&str> = d.items.iter().map(|i| i.id.as_str()).collect();
        let mut extra = d.downloaded.len() - MAX_REMEMBERED;
        d.downloaded.retain(|id| {
            let drop = extra > 0 && !here.contains(id.as_str());
            extra -= usize::from(drop);
            !drop
        });
    }
    let extra = d.taken.len().saturating_sub(MAX_TAKEN);
    d.taken.drain(..extra);
}
