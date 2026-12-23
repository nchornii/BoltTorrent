//! The auto-download rules: what one says, how it judges an article (`rss_match`), and what it
//! took so far.

use super::*;

/// The syntax of a rule's boxes: qBittorrent's (`|` OR, spaces AND, in both boxes).
pub const RULE_SYNTAX: u32 = 1;

/// In `Rule::feeds`: no feed is chosen, so the rule takes nothing (qBittorrent's empty
/// `affectedFeeds`). An empty list means every feed, as it always did here. The word is neither
/// an id nor an address, so 2.1.0 reads such a rule as one that takes nothing too.
pub const NO_FEEDS: &str = "none";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Feed ids; empty = every feed, `NO_FEEDS` = none. An address here is a feed of an imported
    /// rule that is not in the list yet: it becomes its id when that feed is added.
    pub feeds: Vec<String>,
    /// Wildcards (`*`, `?`), all required, `|` between alternatives, the whole name in quotation
    /// marks (`rss_match`); or one regular expression with `use_regex` (or BoltTorrent's older
    /// `/regex/`).
    pub must_contain: String,
    /// The same; any alternative that matches excludes the item.
    pub must_not_contain: String,
    pub category: Option<String>,
    /// None = the category's folder, else the download folder.
    pub folder: Option<String>,
    pub paused: bool,
    /// qBittorrent's "Use Regular Expressions".
    pub use_regex: bool,
    /// `1x2;8-15;5;30-;`: season 1, episodes 2, 5, 8 to 15 and from 30 on.
    pub episode_filter: String,
    pub smart_filter: bool,
    /// Episodes the smart filter has taken ("1x2", "2026.12.11", "1x2-REPACK").
    pub previously_matched: Vec<String>,
    /// "Ignore subsequent matches for N days" (0 = off).
    pub ignore_days: u32,
    /// The date of the article the rule took last.
    pub last_match: Option<u64>,
    pub tags: Vec<String>,
    /// None = the default layout of Settings → Downloads.
    pub content_layout: Option<ContentLayout>,
    /// 0: written before qBittorrent's syntax, when each word of "must not contain" excluded on
    /// its own; turned into `a|b|c` when the list is read.
    pub syntax: u32,
    /// Set by the window when it changed the episodes or the last match on purpose (import,
    /// clone, "clear downloaded episodes"); otherwise saving keeps the engine's own, which may
    /// be newer than the window's copy. Never kept on disk.
    #[serde(skip)]
    pub take_state: bool,
}

impl Rule {
    /// No feed is chosen: the rule takes nothing.
    pub fn has_no_feeds(&self) -> bool {
        !self.feeds.is_empty() && self.feeds.iter().all(|f| f == NO_FEEDS)
    }
}

/// Checks a "must contain" / "must not contain" box (plain words or `/regex/`).
pub fn validate_pattern(text: &str, what: &str) -> anyhow::Result<()> {
    Expr::new(text, false, what).map(|_| ())
}

/// Checks a box as the rule reads it.
pub fn validate_expr(text: &str, use_regex: bool, what: &str) -> anyhow::Result<()> {
    Expr::new(text, use_regex, what).map(|_| ())
}

/// Checks everything a rule says: its boxes and its episode filter.
pub fn validate_rule(rule: &Rule) -> anyhow::Result<()> {
    Matcher::new(rule).map(|_| ())
}

pub(super) struct Matcher {
    pub(super) feeds: Vec<String>,
    pub(super) contain: Expr,
    not_contain: Expr,
    pub(super) episodes: String,
}

impl Matcher {
    pub(super) fn new(rule: &Rule) -> anyhow::Result<Self> {
        if !rss_match::valid_episode_filter(&rule.episode_filter) {
            bail!("The episode filter is not valid: write it like 1x2;8-15;5;30-;");
        }
        Ok(Self {
            feeds: rule.feeds.clone(),
            contain: Expr::new(&rule.must_contain, rule.use_regex, "Must contain")?,
            not_contain: Expr::new(&rule.must_not_contain, rule.use_regex, "Must not contain")?,
            episodes: rule.episode_filter.trim().to_owned(),
        })
    }

    /// The parts of a rule that do not depend on what it took before.
    pub(super) fn matches(&self, feed_id: &str, title: &str) -> bool {
        if !self.feeds.is_empty() && !self.feeds.iter().any(|f| f == feed_id) {
            return false;
        }
        (self.contain.is_empty() || self.contain.any(title))
            && (self.not_contain.is_empty() || !self.not_contain.any(title))
            && rss_match::matches_episode_filter(&self.episodes, title)
    }
}

/// A rule with what it took so far, for one pass over the items.
pub(super) struct Judge<'a> {
    pub(super) rule: &'a Rule,
    pub(super) m: Matcher,
    pub(super) last: Option<u64>,
    prev: Vec<String>,
}

impl<'a> Judge<'a> {
    pub(super) fn new(rule: &'a Rule) -> anyhow::Result<Self> {
        Ok(Self {
            rule,
            m: Matcher::new(rule)?,
            last: rule.last_match,
            prev: rule.previously_matched.clone(),
        })
    }

    /// Takes the item when the rule wants it (and remembers that for the rest of the pass);
    /// returns the episodes to remember.
    pub(super) fn take(
        &mut self,
        smart: &SmartFilter,
        repacks: bool,
        feed_id: &str,
        title: &str,
        when: u64,
    ) -> Option<Vec<String>> {
        if !rss_match::outside_ignore_window(self.rule.ignore_days, self.last, when)
            || !self.m.matches(feed_id, title)
        {
            return None;
        }
        let eps = if self.rule.smart_filter {
            smart.check(&self.prev, title, repacks)?
        } else {
            Vec::new()
        };
        self.last = Some(when);
        self.prev.extend(eps.iter().cloned());
        Some(eps)
    }
}

/// An article as the rule preview needs it.
pub struct PreviewItem<'a> {
    pub id: &'a str,
    pub feed_id: &'a str,
    pub title: &'a str,
    /// Its date, or when it was first seen.
    pub when: u64,
}

impl Rss {
    pub fn rules(&self) -> Vec<Rule> {
        self.data.lock().rules.clone()
    }

    /// Checks every rule (a bad expression or episode filter is refused, unless the rule is
    /// switched off), gives new ones an id and keeps them. A rule that exists keeps the episodes
    /// and the last match the engine has, unless the window set them on purpose (`take_state`).
    pub fn set_rules(&self, rules: Vec<Rule>) -> anyhow::Result<Vec<Rule>> {
        let mut clean = Vec::with_capacity(rules.len());
        let mut d = self.data.lock();
        for (n, mut r) in rules.into_iter().enumerate() {
            // The window's copy may be older than the feed list.
            for f in &mut r.feeds {
                self.follow_feed(&d.feeds, f);
            }
            r.name = r.name.trim().to_owned();
            if r.name.is_empty() {
                r.name = format!("Rule {}", n + 1);
            }
            if r.enabled {
                Matcher::new(&r).with_context(|| format!("Rule \"{}\"", r.name))?;
            }
            if !r.has_no_feeds() {
                r.feeds.retain(|f| f != NO_FEEDS);
            }
            if r.id.trim().is_empty() {
                r.id = files::new_id(&r.name);
            }
            if !r.take_state
                && let Some(old) = d.rules.iter().find(|o| o.id == r.id)
            {
                r.previously_matched = old.previously_matched.clone();
                r.last_match = old.last_match;
            }
            r.take_state = false;
            r.syntax = RULE_SYNTAX;
            r.episode_filter = r.episode_filter.trim().to_owned();
            r.category = r
                .category
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty());
            r.folder = r
                .folder
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty());
            r.tags = r
                .tags
                .iter()
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect();
            clean.push(r);
        }
        let before = std::mem::replace(&mut d.rules, clean.clone());
        if let Err(e) = files::save(&self.file, &*d) {
            d.rules = before;
            return Err(e);
        }
        Ok(clean)
    }

    /// The rules that file into the category `from` file into `to` (it was renamed).
    pub fn rename_category(&self, from: &str, to: &str) -> anyhow::Result<()> {
        let mut d = self.data.lock();
        let before = d.rules.clone();
        let mut changed = false;
        for c in d.rules.iter_mut().filter_map(|r| r.category.as_mut()) {
            changed |= bolttorrent_core::adding::rename_in(c, from, to);
        }
        if changed && let Err(e) = files::save(&self.file, &*d) {
            d.rules = before;
            return Err(e.context("The RSS rules still have the category's old name"));
        }
        Ok(())
    }

    /// A feed as a rule names it, against the list as it is: by its id while it is there, and
    /// by its address once it was removed, so the rule takes it up again if it comes back.
    fn follow_feed(&self, feeds: &[Feed], f: &mut String) {
        if feeds.iter().any(|x| x.id == *f) {
            return;
        }
        let gone = self.removed.lock();
        let url = gone.get(f.as_str()).unwrap_or(f);
        let now = feeds.iter().find(|x| x.url == *url).map_or(url, |x| &x.id);
        *f = now.clone();
    }

    /// The items a rule takes now, newest first, whether added already or not: what it
    /// matches, with its episode memory and its "ignore for N days" played over the items in
    /// date order.
    pub fn test_rule(&self, rule: &Rule) -> anyhow::Result<Vec<String>> {
        let d = self.data.lock();
        let items: Vec<PreviewItem> = d
            .items
            .iter()
            .map(|i| PreviewItem {
                id: &i.id,
                feed_id: &i.feed_id,
                title: &i.title,
                when: i.when(),
            })
            .collect();
        rule_preview(rule, &d.options, &items)
    }

    pub(super) fn enabled_ids(&self) -> Vec<String> {
        let d = self.data.lock();
        d.feeds
            .iter()
            .filter(|f| f.enabled)
            .map(|f| f.id.clone())
            .collect()
    }
}

/// The ids of the articles a rule takes, newest first: what it matches, with its episode
/// memory and "ignore for N days" played over the articles in date order (the window's demo
/// uses it too).
pub fn rule_preview(
    rule: &Rule,
    options: &RssOptions,
    items: &[PreviewItem],
) -> anyhow::Result<Vec<String>> {
    let smart = SmartFilter::new(&options.smart_filters)?;
    let mut judge = Judge::new(rule)?;
    let mut sorted: Vec<&PreviewItem> = items.iter().collect();
    sorted.sort_by_key(|i| i.when);
    let mut hits: Vec<String> = sorted
        .into_iter()
        .filter(|i| {
            judge
                .take(&smart, options.download_repacks, i.feed_id, i.title, i.when)
                .is_some()
        })
        .map(|i| i.id.to_owned())
        .collect();
    hits.reverse();
    Ok(hits)
}

/// BoltTorrent's rules before qBittorrent's syntax: each word was a plain piece of text (`*`, `?`,
/// `[`, `]` and `|` meant themselves), all words of "must contain" had to be found and any word
/// of "must not contain" excluded. Now the boxes are wildcards, spaces mean "all of them" and
/// `|` "one of them": the words keep their meaning when their special characters are escaped
/// and the words of "must not contain" become alternatives.
pub(super) fn migrate_rule(r: &mut Rule) -> bool {
    if r.syntax >= RULE_SYNTAX {
        return false;
    }
    let plain = |t: &str| !r.use_regex && !t.is_empty() && !rss_match::is_slashed(t);
    let words = |t: &str| -> Vec<String> {
        t.split_whitespace()
            .map(rss_match::escape_wildcard)
            .collect()
    };
    let contain = r.must_contain.trim().to_owned();
    if plain(&contain) {
        r.must_contain = words(&contain).join(" ");
    }
    let not = r.must_not_contain.trim().to_owned();
    if plain(&not) {
        r.must_not_contain = words(&not).join("|");
    }
    r.syntax = RULE_SYNTAX;
    true
}
