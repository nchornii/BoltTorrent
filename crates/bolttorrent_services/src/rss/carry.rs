//! The feeds, folders, rules and options of `rss.json` in a copy of the settings (`backup`,
//! issue #37), and brought from one. The articles are not: each feed is read again. What the rules took is, so a
//! rule does not take the same torrents again on another computer.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{
    FOLDER_SEP, Feed, Matcher, NO_FEEDS, RssOptions, Rule, clean_folder, feed_address,
    trim_memory,
};
#[cfg(not(target_family = "wasm"))]
use super::Rss;
use crate::{files, rss_match};

/// A feed as a copy keeps it: what the user chose, not what was read from it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct CarriedFeed {
    pub id: String,
    pub url: String,
    pub name: Option<String>,
    pub enabled: bool,
    pub folder: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct RssCarry {
    pub feeds: Vec<CarriedFeed>,
    pub folders: Vec<String>,
    pub rules: Vec<Rule>,
    pub options: RssOptions,
    /// The torrents the rules took (`Data::taken`).
    pub taken: Vec<String>,
}

/// What bringing a copy's RSS in does or did.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct RssCarried {
    pub feeds_new: usize,
    /// Feeds whose address is not an http(s) one: left out.
    pub feeds_bad: usize,
    pub rules_new: usize,
    pub rules_replaced: usize,
    /// Rules whose words this version cannot read: brought switched off.
    pub rules_off: usize,
}

/// `path` and every folder above it, so the tree has no gaps.
fn with_parents(folders: &mut Vec<String>, path: &str) {
    let mut at = String::new();
    for part in path.split(FOLDER_SEP).filter(|p| !p.is_empty()) {
        if !at.is_empty() {
            at.push(FOLDER_SEP);
        }
        at.push_str(part);
        if !folders.contains(&at) {
            folders.push(at.clone());
        }
    }
}

/// The rule of the list that `r` is another copy of: by its id, else by its name.
fn same_rule(rules: &[Rule], r: &Rule) -> Option<usize> {
    let by_id = rules.iter().position(|o| !r.id.is_empty() && o.id == r.id);
    by_id.or_else(|| rules.iter().position(|o| o.name.trim() == r.name.trim()))
}

/// A rule of the copy as it would stand among `rules`: its feeds by their ids here (`ids`), switched
/// off when its words cannot be read (true then). And where the one it replaces is.
fn as_here(
    mut r: Rule,
    ids: &HashMap<String, String>,
    rules: &[Rule],
) -> (Rule, Option<usize>, bool) {
    for f in &mut r.feeds {
        if f != NO_FEEDS
            && let Some(id) = ids.get(f.as_str())
        {
            f.clone_from(id);
        }
    }
    let off = r.enabled && Matcher::new(&r).is_err();
    r.enabled &= !off;
    let at = same_rule(rules, &r);
    if let Some(at) = at {
        r.id.clone_from(&rules[at].id);
    }
    (r, at, off)
}

#[cfg(not(target_family = "wasm"))]
impl Rss {
    pub fn carry_out(&self) -> RssCarry {
        let d = self.data.lock();
        RssCarry {
            feeds: d
                .feeds
                .iter()
                .map(|f| CarriedFeed {
                    id: f.id.clone(),
                    url: f.url.clone(),
                    name: f.name.clone(),
                    enabled: f.enabled,
                    folder: f.folder.clone(),
                })
                .collect(),
            folders: d.folders.clone(),
            rules: d.rules.clone(),
            options: d.options.clone(),
            taken: d.taken.clone(),
        }
    }

    /// What `carry_in` would do, changing nothing.
    pub fn carry_look(&self, c: &RssCarry) -> RssCarried {
        let d = self.data.lock();
        let mut out = RssCarried::default();
        let mut urls: HashSet<&str> = d.feeds.iter().map(|f| f.url.as_str()).collect();
        let mut ids: HashMap<String, String> = HashMap::new();
        for f in &c.feeds {
            match feed_address(&f.url) {
                Ok(url) if urls.insert(url) => out.feeds_new += 1,
                Ok(url) => {
                    let here = d.feeds.iter().find(|x| x.url == url);
                    ids.extend(here.map(|x| (f.id.clone(), x.id.clone())));
                }
                Err(_) => out.feeds_bad += 1,
            }
        }
        for r in &c.rules {
            let (next, at, off) = as_here(r.clone(), &ids, &d.rules);
            match at {
                Some(at) => out.rules_replaced += usize::from(d.rules[at] != next),
                None => out.rules_new += 1,
            }
            out.rules_off += usize::from(off);
        }
        out
    }

    /// Adds the copy's feeds that are not here (by their address) with its folders, puts its
    /// rules in place of the same ones here and adds the others, takes its options and what
    /// its rules took. Nothing here is removed.
    pub fn carry_in(&self, c: RssCarry) -> anyhow::Result<RssCarried> {
        let mut out = RssCarried::default();
        let mut options = c.options;
        options.smart_filters = options
            .smart_filters
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if rss_match::validate_smart_filters(&options.smart_filters).is_err() {
            options.smart_filters = self.data.lock().options.smart_filters.clone();
        }
        options.max_articles = options.max_articles.min(super::MAX_MAX_ARTICLES);
        // The copy's feed ids as they are here.
        let mut ids: HashMap<String, String> = HashMap::new();
        let rules = {
            let mut d = self.data.lock();
            let before = (
                d.feeds.clone(),
                d.folders.clone(),
                d.options.clone(),
                d.taken.clone(),
            );
            for folder in &c.folders {
                let folder = clean_folder(folder);
                with_parents(&mut d.folders, &folder);
            }
            for f in &c.feeds {
                let Ok(url) = feed_address(&f.url) else {
                    out.feeds_bad += 1;
                    continue;
                };
                if let Some(here) = d.feeds.iter().find(|x| x.url == url) {
                    ids.insert(f.id.clone(), here.id.clone());
                    continue;
                }
                let id = if f.id.trim().is_empty() || d.feeds.iter().any(|x| x.id == f.id) {
                    files::new_id(url)
                } else {
                    f.id.clone()
                };
                let folder = clean_folder(&f.folder);
                with_parents(&mut d.folders, &folder);
                d.feeds.push(Feed {
                    id: id.clone(),
                    url: url.to_owned(),
                    name: f
                        .name
                        .as_ref()
                        .map(|n| n.trim().to_owned())
                        .filter(|n| !n.is_empty()),
                    title: None,
                    enabled: f.enabled,
                    last_unix: None,
                    error: None,
                    folder,
                    fails: 0,
                });
                ids.insert(f.id.clone(), id);
                out.feeds_new += 1;
            }
            d.options = options;
            let mut known: HashSet<String> = d.taken.iter().cloned().collect();
            for t in c.taken {
                if known.insert(t.clone()) {
                    d.taken.push(t);
                }
            }
            trim_memory(&mut d);
            if let Err(e) = files::save(&self.file, &*d) {
                (d.feeds, d.folders, d.options, d.taken) = before;
                return Err(e);
            }
            let mut rules = d.rules.clone();
            for r in c.rules {
                let (mut r, at, off) = as_here(r, &ids, &rules);
                out.rules_off += usize::from(off);
                match at {
                    Some(at) if rules[at] == r => {}
                    Some(at) => {
                        // its episodes and last match come with it
                        r.take_state = true;
                        rules[at] = r;
                        out.rules_replaced += 1;
                    }
                    None => {
                        r.take_state = true;
                        rules.push(r);
                        out.rules_new += 1;
                    }
                }
            }
            rules
        };
        self.set_rules(rules)?;
        self.versions.lock().clear();
        self.bump();
        self.wake.notify_one();
        Ok(out)
    }
}
