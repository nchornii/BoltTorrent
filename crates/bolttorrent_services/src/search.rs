//! Search through Torznab indexers (Jackett, Prowlarr): every enabled one at once, each with its
//! own time limit, over the regular network. Kept in `indexers.json` in the data folder.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::bail;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::{feed, files};

const SEARCH_TIMEOUT: Duration = Duration::from_secs(20);

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Indexer {
    pub name: String,
    /// The Torznab API address, e.g. http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab/api
    pub url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

/// The parameter of an address a Torznab key stands in.
fn is_key(name: &str) -> bool {
    name.eq_ignore_ascii_case("apikey")
}

/// An address without the parameters `drop` picks by their names and values; the rest of it stays
/// letter for letter.
pub(crate) fn without_params(address: &str, drop: impl Fn(&str, &str) -> bool) -> String {
    let (front, hash) = address.find('#').map_or((address, ""), |i| address.split_at(i));
    let Some((base, query)) = front.split_once('?') else {
        return address.to_owned();
    };
    let stays = |p: &&str| {
        let one = url::form_urlencoded::parse(p.as_bytes()).next();
        one.is_none_or(|(name, value)| !drop(&name, &value))
    };
    let query: Vec<&str> = query.split('&').filter(stays).collect();
    let mark = if query.is_empty() { "" } else { "?" };
    format!("{base}{mark}{}{hash}", query.join("&"))
}

/// The address of a feed without the key of an indexer in it: two with and without are one feed.
pub(crate) fn without_key(address: &str) -> String {
    without_params(address, |name, _| is_key(name))
}

impl Indexer {
    /// The address of a search for `query`, as `ask_one` asks it: its answer is a feed, so new
    /// releases can be followed by it. Without the key, which belongs to the indexer alone: it is
    /// added when the feed is read (`Indexers::keyed`).
    pub fn search_feed(&self, query: &str) -> Option<String> {
        let mut url = url::Url::parse(self.url.trim()).ok()?;
        url.query_pairs_mut().append_pair("t", "search").append_pair("q", query);
        Some(without_key(url.as_str()))
    }

    /// A key pasted with the address goes to its own place.
    pub(crate) fn take_key(&mut self) {
        let Ok(url) = url::Url::parse(&self.url) else { return };
        if let Some((_, key)) = url.query_pairs().find(|(name, _)| is_key(name)) {
            if self.api_key.is_empty() {
                self.api_key = key.trim().to_owned();
            }
            self.url = without_key(&self.url);
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Hit {
    pub title: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub seeders: Option<u32>,
    #[serde(default)]
    pub leechers: Option<u32>,
    /// A magnet or a .torrent address.
    pub link: String,
    /// The Torznab indexer's name, or the search plugin's name for its site.
    pub indexer: String,
    #[serde(default)]
    pub pub_unix: Option<u64>,
    /// The result's description page.
    #[serde(default)]
    pub info_url: Option<String>,
    /// The search plugin that found it (its file name); None for Torznab.
    #[serde(default)]
    pub plugin: Option<String>,
    /// The info hash the source names beside the link.
    #[serde(default)]
    pub info_hash: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IndexerError {
    pub indexer: String,
    pub error: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub results: Vec<Hit>,
    pub errors: Vec<IndexerError>,
}

pub struct Indexers {
    file: PathBuf,
    list: Mutex<Vec<Indexer>>,
}

impl Indexers {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("indexers.json");
        let mut list: Vec<Indexer> = files::load(&file);
        list.iter_mut().for_each(Indexer::take_key);
        Self {
            file,
            list: Mutex::new(list),
        }
    }

    pub fn list(&self) -> Vec<Indexer> {
        self.list.lock().clone()
    }

    /// The address a feed is asked at: a search of one of these indexers gets its key. Only that
    /// indexer's own address does.
    pub fn keyed(&self, address: &str) -> String {
        let Ok(url) = url::Url::parse(address) else {
            return address.to_owned();
        };
        let path = |u: &url::Url| u.path().trim_end_matches('/').to_owned();
        let has_key = url.query_pairs().any(|(name, _)| is_key(&name));
        let list = self.list.lock();
        let of = list.iter().filter(|i| !i.api_key.is_empty() && !has_key).find(|i| {
            url::Url::parse(&i.url).is_ok_and(|own| own.origin() == url.origin() && path(&own) == path(&url))
        });
        let Some(of) = of else {
            return address.to_owned();
        };
        let mut url = url;
        url.query_pairs_mut().append_pair("apikey", &of.api_key);
        url.into()
    }

    pub fn set(&self, list: Vec<Indexer>) -> anyhow::Result<()> {
        let mut clean = Vec::with_capacity(list.len());
        for mut i in list {
            i.url = i.url.trim().to_owned();
            i.api_key = i.api_key.trim().to_owned();
            let lower = i.url.to_ascii_lowercase();
            if !(lower.starts_with("http://") || lower.starts_with("https://")) {
                bail!(
                    "Indexer \"{}\": use the http:// address of its Torznab feed",
                    i.name.trim()
                );
            }
            i.take_key();
            i.name = i.name.trim().to_owned();
            if i.name.is_empty() {
                i.name = i
                    .url
                    .split("://")
                    .nth(1)
                    .unwrap_or(&i.url)
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .to_owned();
            }
            clean.push(i);
        }
        let mut cur = self.list.lock();
        files::save(&self.file, &clean)?;
        *cur = clean;
        Ok(())
    }
}

fn hit(item: feed::ParsedItem, indexer: &str) -> Hit {
    Hit {
        title: item.title,
        size: item.size,
        seeders: item.seeders,
        leechers: item.leechers,
        link: item.link,
        indexer: indexer.to_owned(),
        pub_unix: item.pub_unix,
        info_url: item.info_url,
        plugin: None,
        info_hash: item.info_hash,
    }
}

/// Asks one indexer.
pub(crate) async fn ask_one(
    http: &reqwest::Client,
    ix: &Indexer,
    query: &str,
    category: Option<&str>,
    timeout: Duration,
) -> anyhow::Result<Vec<Hit>> {
    let mut params: Vec<(&str, &str)> = vec![("t", "search")];
    if !ix.api_key.is_empty() {
        params.push(("apikey", &ix.api_key));
    }
    let query = query.trim();
    if !query.is_empty() {
        params.push(("q", query));
    }
    if let Some(c) = category {
        params.push(("cat", c));
    }
    let answer = feed::fetch(http, &ix.url, &params, timeout);
    match tokio::time::timeout(timeout + Duration::from_secs(1), answer).await {
        Ok(r) => Ok(r?.items.into_iter().map(|i| hit(i, &ix.name)).collect()),
        Err(_) => bail!("the indexer did not answer in time"),
    }
}

/// Asks every indexer given at once. Results come sorted by seeders, most first; an indexer
/// that fails or is too slow gives an entry in `errors` and the others still count.
pub async fn ask_all(
    http: &reqwest::Client,
    indexers: Vec<Indexer>,
    query: &str,
    category: Option<&str>,
    timeout: Duration,
) -> Found {
    let mut set = tokio::task::JoinSet::new();
    for ix in indexers {
        let http = http.clone();
        let query = query.trim().to_owned();
        let category = category
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(str::to_owned);
        set.spawn(async move {
            let res = ask_one(&http, &ix, &query, category.as_deref(), timeout).await;
            (ix.name, res)
        });
    }
    let mut found = Found::default();
    while let Some(joined) = set.join_next().await {
        let Ok((name, res)) = joined else {
            continue;
        };
        match res {
            Ok(hits) => found.results.extend(hits),
            Err(e) => {
                let error = format!("{e:#}");
                tracing::warn!("Search: {name}: {error}");
                found.errors.push(IndexerError {
                    indexer: name,
                    error,
                });
            }
        }
    }
    found.results.sort_by(|a, b| {
        b.seeders
            .cmp(&a.seeders)
            .then_with(|| b.pub_unix.cmp(&a.pub_unix))
    });
    found.errors.sort_by(|a, b| a.indexer.cmp(&b.indexer));
    found
}

impl crate::Services {
    pub fn indexers(&self) -> Vec<Indexer> {
        self.state.indexers.list()
    }

    pub fn set_indexers(&self, indexers: Vec<Indexer>) -> anyhow::Result<()> {
        self.state.indexers.set(indexers)
    }

    pub async fn search(&self, query: &str, category: Option<&str>) -> anyhow::Result<Found> {
        let on: Vec<Indexer> = self
            .state
            .indexers
            .list()
            .into_iter()
            .filter(|i| i.enabled)
            .collect();
        if on.is_empty() {
            anyhow::bail!(
                "No search indexers are switched on. Add a Jackett or Prowlarr indexer in Settings"
            );
        }
        let found = ask_all(&self.state.http(), on, query, category, SEARCH_TIMEOUT).await;
        tracing::info!(
            "Search: {} results, {} indexer errors",
            found.results.len(),
            found.errors.len()
        );
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{Reply, serve};

    const ANSWER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed"><channel>
<item><title>Few seeds</title><guid>https://a/1</guid><link>http://127.0.0.1/dl/1</link>
<size>100</size><pubDate>Mon, 07 Dec 2026 10:00:00 GMT</pubDate>
<torznab:attr name="seeders" value="2"/><torznab:attr name="peers" value="3"/></item>
<item><title>Many seeds</title><link>http://127.0.0.1/dl/2</link>
<torznab:attr name="magneturl" value="magnet:?xt=urn:btih:ee"/>
<torznab:attr name="seeders" value="50"/></item>
</channel></rss>"#;

    #[tokio::test]
    async fn merges_indexers_and_reports_each_failure() {
        let ok = serve(|path| {
            assert!(
                path.contains("t=search")
                    && path.contains("q=ubuntu+iso")
                    && path.contains("apikey=k1")
                    && path.contains("cat=2000"),
                "{path}"
            );
            Reply::ok(ANSWER)
        })
        .await;
        let bad_key =
            serve(|_| Reply::ok(r#"<error code="100" description="Invalid API Key"/>"#)).await;
        let down = serve(|_| Reply::status(500)).await;
        let slow = serve(|_| Reply::slow(Duration::from_secs(5))).await;
        let ix = |name: &str, base: &str| Indexer {
            name: name.to_owned(),
            url: format!("{base}/api"),
            api_key: "k1".to_owned(),
            enabled: true,
        };
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let found = ask_all(
            &http,
            vec![
                ix("ok", &ok),
                ix("bad", &bad_key),
                ix("down", &down),
                ix("slow", &slow),
            ],
            " ubuntu iso ",
            Some("2000"),
            Duration::from_secs(1),
        )
        .await;
        assert_eq!(
            found
                .results
                .iter()
                .map(|h| h.title.as_str())
                .collect::<Vec<_>>(),
            ["Many seeds", "Few seeds"]
        );
        let many = &found.results[0];
        assert_eq!(
            (many.link.as_str(), many.indexer.as_str()),
            ("magnet:?xt=urn:btih:ee", "ok")
        );
        let few = &found.results[1];
        assert_eq!(
            (few.size, few.leechers, few.pub_unix),
            (Some(100), Some(1), Some(1_796_637_600))
        );
        assert_eq!(few.info_url.as_deref(), Some("https://a/1"));
        let errors: Vec<(&str, &str)> = found
            .errors
            .iter()
            .map(|e| (e.indexer.as_str(), e.error.as_str()))
            .collect();
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert!(errors[0].0 == "bad" && errors[0].1.contains("Invalid API Key"));
        assert!(errors[1].0 == "down" && errors[1].1.contains("500"));
        assert!(errors[2].0 == "slow");
        assert!(
            found.errors.iter().all(|e| !e.error.contains("k1")),
            "no API key in errors"
        );
    }

    #[test]
    fn a_search_is_the_address_of_a_feed() {
        let ix = |url: &str, key: &str| Indexer {
            name: "Jackett".into(),
            url: url.into(),
            api_key: key.into(),
            enabled: true,
        };
        let all = ix("http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab/", "k 1");
        assert_eq!(
            all.search_feed("Open Movie").as_deref(),
            Some("http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab/?t=search&q=Open+Movie"),
            "without the key"
        );
        assert_eq!(ix("http://p/1/api?x=1", "").search_feed("Ё").as_deref(), Some("http://p/1/api?x=1&t=search&q=%D0%81"));
        assert_eq!(ix("nonsense", "").search_feed("a"), None);
    }

    /// The key is added when the feed is read, at the indexer's own address and nowhere else.
    #[test]
    fn a_feed_of_an_indexer_is_asked_with_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let list = Indexers::load(dir.path());
        let ix = |url: &str, key: &str| Indexer { name: "J".into(), url: url.into(), api_key: key.into(), enabled: true };
        list.set(vec![
            ix("http://127.0.0.1:9696/1/api", ""),
            ix("http://127.0.0.1:9117/all/api/", "K 1"),
            // Pasted with its key, as Jackett copies it.
            ix("http://127.0.0.1:9117/one/api?apikey=K2&cat=&t=x", ""),
        ])
        .unwrap();
        let own = list.list();
        assert_eq!((own[2].url.as_str(), own[2].api_key.as_str()), ("http://127.0.0.1:9117/one/api?cat=&t=x", "K2"));
        assert_eq!(Indexers::load(dir.path()).list(), own);
        for i in &own[1..] {
            let feed = i.search_feed("Ted").unwrap();
            assert!(!feed.contains("K"), "{feed}");
            assert!(list.keyed(&feed).ends_with(if i.api_key == "K2" { "&apikey=K2" } else { "&apikey=K+1" }), "{feed}");
        }
        for other in [
            "http://127.0.0.1:9696/1/api?t=search&q=Ted",
            "http://127.0.0.1:9117/other/api?q=Ted",
            "http://127.0.0.1:9118/all/api?q=Ted",
            "https://127.0.0.1:9117/all/api?q=Ted",
            "http://evil.example/all/api?q=http://127.0.0.1:9117/all/api",
            "http://127.0.0.1:9117/all/api?ApiKey=mine&q=Ted",
            "nonsense",
        ] {
            assert_eq!(list.keyed(other), other);
        }
        assert_eq!(without_key("http://a/b?apikey=1#x"), "http://a/b#x");
        assert_eq!(without_key("http://a/b?q=%d1%91&APIKEY=1&&z"), "http://a/b?q=%d1%91&&z");
        assert_eq!(without_key("http://a/b?q=apikey=1"), "http://a/b?q=apikey=1");
    }

    #[test]
    fn indexers_are_checked_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let ix = Indexers::load(dir.path());
        assert!(
            ix.set(vec![Indexer {
                name: "x".into(),
                url: "localhost:9117".into(),
                api_key: String::new(),
                enabled: true
            }])
            .is_err()
        );
        ix.set(vec![Indexer {
            name: " ".into(),
            url: " http://127.0.0.1:9696/1/api ".into(),
            api_key: " key ".into(),
            enabled: false,
        }])
        .unwrap();
        let again = Indexers::load(dir.path()).list();
        assert_eq!(again[0].name, "127.0.0.1:9696");
        assert_eq!(again[0].api_key, "key");
        assert!(!again[0].enabled);
    }
}
