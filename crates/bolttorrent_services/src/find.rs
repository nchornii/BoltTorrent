//! One search of the window: every source that is on is asked at the same time and answers on its
//! own, so that a slow one never holds back the others. The sources are the owner's Torznab
//! indexers, the search plugins, and one that is built in and needs nothing: the Internet Archive.
//! The search is a job of `plugins`: polled and stopped as theirs.

use std::time::Duration;

use anyhow::Context as _;

use crate::{
    feed,
    plugins::meta,
    search::{Hit, ask_one},
};

/// How long one indexer may take: Jackett asks all of its trackers first.
const INDEXER_LIMIT: Duration = Duration::from_secs(45);
const ARCHIVE_LIMIT: Duration = Duration::from_secs(30);
/// Results taken from the Archive: its best known first.
const ARCHIVE_ROWS: &str = "100";

/// The built-in source's name in results and errors.
pub const ARCHIVE: &str = "Internet Archive";
const ARCHIVE_SITE: &str = "https://archive.org";

/// Whether the Archive is asked: as chosen; left alone, while no other source is on.
pub fn archive_on(chosen: Option<bool>, others: bool) -> bool {
    chosen.unwrap_or(!others)
}

/// What the Archive calls a category of ours; None: it has nothing of the kind.
fn media(category: &str) -> Option<&'static str> {
    Some(match category {
        "all" => "(movies OR audio OR texts OR software OR image)",
        "movies" | "tv" => "movies",
        "music" => "audio",
        "books" => "texts",
        "software" | "games" => "software",
        "pictures" => "image",
        _ => return None,
    })
}

/// The words of a query alone: everything else means something to the Archive's search.
fn words(query: &str) -> String {
    query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Asks the Internet Archive at `site`. It names no seeds: it sends the files itself, as the web
/// seed of its torrents.
async fn archive(
    http: &reqwest::Client,
    site: &str,
    query: &str,
    category: &str,
) -> anyhow::Result<Vec<Hit>> {
    let (Some(media), words) = (media(category), words(query)) else {
        return Ok(Vec::new());
    };
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let q = format!(
        "(title:({words}) OR creator:({words})) AND mediatype:{media} AND format:\"Archive BitTorrent\" \
         AND NOT access-restricted-item:true"
    );
    let mut params = vec![("q", q.as_str()), ("output", "json"), ("rows", ARCHIVE_ROWS)];
    params.push(("sort[]", "downloads desc"));
    params.extend(
        ["identifier", "title", "item_size", "publicdate", "btih"].map(|f| ("fl[]", f)),
    );
    let text = feed::fetch_text(http, &format!("{site}/advancedsearch.php"), &params, ARCHIVE_LIMIT).await?;
    read_archive(&text, site)
}

/// The Archive's answer as results; an entry that cannot be a torrent is left out.
fn read_archive(text: &str, site: &str) -> anyhow::Result<Vec<Hit>> {
    let v: serde_json::Value = serde_json::from_str(text).context("could not read the answer")?;
    let docs = v
        .pointer("/response/docs")
        .and_then(|d| d.as_array())
        .context("could not read the answer")?;
    // A field is one value or a list of them.
    let one = |d: &serde_json::Value, k: &str| -> Option<String> {
        let v = d.get(k)?;
        let v = v.as_array().and_then(|a| a.first()).unwrap_or(v);
        v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string()))
    };
    let hit = |d: &serde_json::Value| -> Option<Hit> {
        let id = one(d, "identifier")?;
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        if id.is_empty() || !id.chars().all(plain) {
            return None;
        }
        let hash = one(d, "btih").map(|h| h.to_ascii_lowercase());
        Some(Hit {
            title: one(d, "title").filter(|t| !t.trim().is_empty()).unwrap_or_else(|| id.clone()),
            size: one(d, "item_size").and_then(|s| s.parse().ok()).filter(|s| *s > 0),
            seeders: None,
            leechers: None,
            link: format!("{site}/download/{id}/{id}_archive.torrent"),
            indexer: ARCHIVE.to_owned(),
            pub_unix: one(d, "publicdate").and_then(|s| feed::parse_date(&s)),
            info_url: Some(format!("{site}/details/{id}")),
            plugin: None,
            info_hash: hash.filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit())),
        })
    };
    Ok(docs.iter().filter_map(hit).collect())
}

impl crate::Services {
    /// Asks every source that is on and knows `category`; returns the search to poll.
    pub async fn find_start(&self, query: &str, category: &str) -> anyhow::Result<u64> {
        self.find_start_at(query, category, ARCHIVE_SITE).await
    }

    async fn find_start_at(&self, query: &str, category: &str, site: &str) -> anyhow::Result<u64> {
        let cat = meta::category(category).unwrap_or("all");
        let st = &self.state;
        // Torznab has no pictures: asked without a category, an indexer gives everything.
        let torznab = meta::torznab_category(cat);
        let mut indexers = st.indexers.list();
        indexers.retain(|i| i.enabled);
        let any_indexer = !indexers.is_empty();
        indexers.retain(|_| cat == "all" || torznab.is_some());
        let plugins = st.plugins.chosen(cat).await;
        let others = any_indexer || plugins.usable();
        let archive_too = archive_on(st.plugins.settings().archive, others) && media(cat).is_some();

        let mut waiting: Vec<String> = indexers.iter().map(|i| i.name.clone()).collect();
        waiting.extend(plugins.names());
        waiting.extend(archive_too.then(|| ARCHIVE.to_owned()));
        let (id, job) = st.plugins.open_job(waiting, plugins.errors());

        for ix in indexers {
            let (http, query, job2) = (st.http(), query.to_owned(), job.clone());
            let cat = torznab.map(str::to_owned);
            let name = ix.name.clone();
            let task = tokio::spawn(async move {
                let res = ask_one(&http, &ix, &query, cat.as_deref(), INDEXER_LIMIT).await;
                job2.lock().answered(&name, res);
            });
            job.lock().keep(task.abort_handle());
        }
        plugins.ask(&job, cat, query);
        if archive_too {
            let (http, query, site, job2) = (st.http(), query.to_owned(), site.to_owned(), job.clone());
            let task = tokio::spawn(async move {
                let res = archive(&http, &site, &query, cat).await;
                job2.lock().answered(ARCHIVE, res);
            });
            job.lock().keep(task.abort_handle());
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;
    use crate::{
        Services,
        plugins::{PluginSearchPage, PluginSettings},
        search::Indexer,
        testserver::{Reply, offline_state, serve},
    };

    /// An answer of the Archive's search, cut down (22 Dec 2026).
    const ANSWER: &str = r#"{"responseHeader":{"status":0},"response":{"numFound":4,"start":0,"docs":[
{"btih":"C71032c2ab19a50536b1c34cdd5cad08ff4ff452","identifier":"Night.Of.The.Living.Dead_1080p","item_size":62255372249,"publicdate":"2009-04-15T05:49:36Z","title":"Night of the Living Dead"},
{"identifier":"two-names","item_size":"1000","title":["Ночь живых мертвецов","Second"]},
{"btih":"x","identifier":"untitled_1","item_size":0},
{"identifier":"../../evil","title":"No such thing"},
{"title":"No identifier"}]}}"#;

    const FEED: &str = r#"<rss><channel><item><title>Fast one</title>
<enclosure url="https://e.org/1.torrent" length="7"/></item></channel></rss>"#;

    fn indexer(name: &str, url: String) -> Indexer {
        Indexer { name: name.into(), url, api_key: String::new(), enabled: true }
    }

    /// Polls until `done` holds for all that came so far.
    async fn until(s: &Services, id: u64, done: impl Fn(&PluginSearchPage) -> bool) -> PluginSearchPage {
        for _ in 0..500 {
            let page = s.plugin_search_poll(id, 0).unwrap();
            if done(&page) {
                return page;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the search never got there: {:?}", s.plugin_search_poll(id, 0));
    }

    #[test]
    fn the_archives_answer_is_read() {
        let hits = read_archive(ANSWER, ARCHIVE_SITE).unwrap();
        let titles: Vec<&str> = hits.iter().map(|h| h.title.as_str()).collect();
        assert_eq!(titles, ["Night of the Living Dead", "Ночь живых мертвецов", "untitled_1"]);
        let h = &hits[0];
        assert_eq!(h.info_hash.as_deref(), Some("c71032c2ab19a50536b1c34cdd5cad08ff4ff452"));
        assert_eq!((h.size, h.seeders), (Some(62_255_372_249), None));
        assert_eq!(h.pub_unix, Some(1_239_774_576));
        assert_eq!(
            h.link,
            "https://archive.org/download/Night.Of.The.Living.Dead_1080p/Night.Of.The.Living.Dead_1080p_archive.torrent"
        );
        assert_eq!((hits[1].size, hits[2].size), (Some(1000), None));
        assert_eq!(hits[2].info_hash, None);
        assert!(read_archive("<html>", ARCHIVE_SITE).is_err() && read_archive("{}", ARCHIVE_SITE).is_err());
    }

    #[test]
    fn a_query_is_only_its_words() {
        assert_eq!(words(" Ночь: \"живых\" (OR) title:x* "), "ночь живых or title x");
        assert_eq!(words("--"), "");
    }

    #[test]
    fn the_archive_steps_back_for_other_sources() {
        assert!(archive_on(None, false) && !archive_on(None, true));
        assert!(archive_on(Some(true), true) && !archive_on(Some(false), false));
    }

    #[tokio::test]
    async fn a_slow_source_holds_nobody_back() {
        let base = serve(|path| match path {
            p if p.starts_with("/fast") => Reply::ok(FEED),
            p if p.starts_with("/slow") => Reply::slow(Duration::from_secs(60)),
            _ => Reply::status(500),
        })
        .await;
        let dir = tempfile::tempdir().unwrap();
        let s = Services { state: offline_state(dir.path()) };
        let of = |n: &str| indexer(n, format!("{base}/{}", n.to_lowercase()));
        s.set_indexers(vec![of("Slow"), of("Broken"), of("Fast")]).unwrap();
        let id = s.find_start_at("one", "all", &base).await.unwrap();
        let page = until(&s, id, |p| p.running == 1).await;
        assert_eq!(page.waiting, ["Slow"]);
        assert_eq!(page.hits.iter().map(|h| h.title.as_str()).collect::<Vec<_>>(), ["Fast one"]);
        assert_eq!(page.errors.len(), 1);
        assert_eq!(page.errors[0].indexer, "Broken");
        assert_eq!(page.asked, 3, "not the Archive: others are on");
        s.plugin_search_stop(id);
        let page = s.plugin_search_poll(id, 0).unwrap();
        assert!(page.running == 0 && page.waiting.is_empty() && page.hits.len() == 1);
    }

    #[tokio::test]
    async fn with_nothing_set_up_the_archive_answers() {
        let asked = Arc::new(AtomicUsize::new(0));
        let n = asked.clone();
        let base = serve(move |path| {
            if !path.starts_with("/advancedsearch.php") {
                return Reply::ok(FEED);
            }
            n.fetch_add(1, Ordering::SeqCst);
            assert!(path.contains("living+dead") && path.contains("mediatype"), "{path}");
            Reply::ok(ANSWER)
        })
        .await;
        let dir = tempfile::tempdir().unwrap();
        let s = Services { state: offline_state(dir.path()) };
        let id = s.find_start_at("Living dead", "movies", &base).await.unwrap();
        let page = until(&s, id, |p| p.running == 0).await;
        assert_eq!((page.hits.len(), page.asked), (3, 1));
        assert_eq!(page.hits[0].indexer, ARCHIVE);
        // Nothing of the kind there: nobody is asked.
        let id = s.find_start_at("Living dead", "anime", &base).await.unwrap();
        assert_eq!(s.plugin_search_poll(id, 0).unwrap().asked, 0);
        // An indexer of the user's own: the Archive is left alone, unless it was switched on.
        s.set_indexers(vec![indexer("Mine", format!("{base}/fast"))]).unwrap();
        let id = s.find_start_at("Living dead", "all", &base).await.unwrap();
        assert_eq!(until(&s, id, |p| p.running == 0).await.hits.len(), 1);
        s.set_plugin_settings(PluginSettings { archive: Some(true), ..Default::default() }).unwrap();
        let id = s.find_start_at("Living dead", "all", &base).await.unwrap();
        assert_eq!(until(&s, id, |p| p.running == 0).await.hits.len(), 4);
        assert_eq!(asked.load(Ordering::SeqCst), 2);
    }
}
