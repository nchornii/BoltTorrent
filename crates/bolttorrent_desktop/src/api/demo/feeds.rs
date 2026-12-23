//! RSS and search of the demo.

use super::*;

/// The feed list's folders, order and read marks, as the services keep them.
pub(super) fn demo_feed_op(s: &mut State, op: FeedOp) -> anyhow::Result<()> {
    const SEP: char = bolttorrent_services::FOLDER_SEP;
    let within = |p: &str, f: &str| p == f || p.strip_prefix(f).is_some_and(|r| r.starts_with(SEP));
    let parent = |p: &str| {
        p.rsplit_once(SEP)
            .map_or(String::new(), |(a, _)| a.to_owned())
    };
    match op {
        FeedOp::AddFolder(path) => {
            let path = bolttorrent_services::clean_folder(&path);
            if path.is_empty() || s.rss_folders.contains(&path) {
                bail!("There is a folder of this name already");
            }
            let mut at = String::new();
            for part in path.split(SEP) {
                if !at.is_empty() {
                    at.push(SEP);
                }
                at.push_str(part);
                if !s.rss_folders.contains(&at) {
                    s.rss_folders.push(at.clone());
                }
            }
        }
        FeedOp::RenameFolder { path, name } => {
            let up = parent(&path);
            let new = if up.is_empty() {
                name.trim().to_owned()
            } else {
                format!("{up}{SEP}{}", name.trim())
            };
            let swap = |p: &str| {
                if within(p, &path) {
                    format!("{new}{}", &p[path.len()..])
                } else {
                    p.to_owned()
                }
            };
            s.rss_folders = s.rss_folders.iter().map(|p| swap(p)).collect();
            for f in &mut s.feeds {
                f.folder = swap(&f.folder);
            }
        }
        FeedOp::RemoveFolder(path) => {
            let up = parent(&path);
            let lift = |p: &str| {
                let rest = p[path.len()..].trim_start_matches(SEP);
                [up.as_str(), rest]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(&SEP.to_string())
            };
            let mut folders = Vec::new();
            for p in &s.rss_folders {
                if *p != path {
                    let n = if within(p, &path) { lift(p) } else { p.clone() };
                    if !n.is_empty() && !folders.contains(&n) {
                        folders.push(n);
                    }
                }
            }
            s.rss_folders = folders;
            for f in &mut s.feeds {
                if within(&f.folder, &path) {
                    f.folder = lift(&f.folder);
                }
            }
        }
        FeedOp::MoveFeed { id, folder, before } => {
            let at = s
                .feeds
                .iter()
                .position(|f| f.id == id)
                .ok_or_else(|| anyhow!("No such feed"))?;
            let mut f = s.feeds.remove(at);
            f.folder = bolttorrent_services::clean_folder(&folder);
            let to = before
                .and_then(|b| s.feeds.iter().position(|x| x.id == b))
                .unwrap_or(s.feeds.len());
            s.feeds.insert(to, f);
        }
        FeedOp::MoveFolder { path, before } => {
            if let Some(at) = s.rss_folders.iter().position(|p| *p == path) {
                let p = s.rss_folders.remove(at);
                let to = before
                    .and_then(|b| s.rss_folders.iter().position(|x| *x == b))
                    .unwrap_or(s.rss_folders.len());
                s.rss_folders.insert(to, p);
            }
        }
        FeedOp::MarkRead { item, feed, folder } => {
            let in_folder: Option<Vec<String>> = folder.map(|folder| {
                s.feeds
                    .iter()
                    .filter(|f| within(&f.folder, &folder))
                    .map(|f| f.id.clone())
                    .collect()
            });
            for i in &mut s.rss_list {
                let hit = match (&item, &feed, &in_folder) {
                    (Some(id), _, _) => i.id == *id,
                    (None, Some(f), _) => i.feed_id == *f,
                    (None, None, Some(set)) => set.contains(&i.feed_id),
                    (None, None, None) => true,
                };
                if hit {
                    i.read = true;
                }
            }
        }
    }
    Ok(())
}

impl State {
    pub(super) fn fill_rss(&mut self) {
        if !self.rss_list.is_empty() {
            return;
        }
        let now = self.now;
        let at = |h: u64| now - h * 3600;
        let distros = [
            ("Fedora Workstation 43 Live x86_64", 2.4, 3),
            ("Debian 12.9 DVD amd64", 3.9, 11),
            ("Linux Mint 22.1 Cinnamon", 2.9, 20),
            ("Fedora Server 43 beta", 2.1, 30),
            ("openSUSE Tumbleweed 20261205", 4.3, 40),
        ];
        let films = [
            ("Night of the Living Dead (1968)", 1.3, 5),
            ("Nosferatu (1922), restored", 0.9, 26),
            ("Big Buck Bunny 4K", 0.8, 50),
        ];
        let series = [
            ("Open Movie S01E01 1080p WEB", 1.1, 100, true),
            ("Open Movie S01E02 1080p WEB", 1.2, 76, true),
            ("Open Movie S01E02 720p WEB", 0.7, 75, false),
            ("Open Movie S01E03 1080p WEB", 1.2, 8, false),
            ("Open Movie S01E03 1080p x265", 0.6, 7, false),
            ("Open Movie S01E04 1080p WEB", 1.3, 1, false),
            // A series no rule takes yet, in two qualities, with whose voices it has.
            ("Paper Boats S02E04 1080p WEB-DL NordVoice", 1.6, 170, true),
            ("Paper Boats S02E05 720p WEB-DL NordVoice", 0.8, 31, false),
            ("Paper Boats S02E05 1080p WEB-DL NordVoice", 1.7, 29, false),
            ("Paper Boats S02E06 1080p WEB-DL NordVoice", 1.6, 2, false),
        ];
        let mut list = Vec::new();
        for (i, (title, size, h)) in distros.into_iter().enumerate() {
            list.push(RssItem {
                id: format!("d{i}"),
                feed_id: "f1".into(),
                title: title.into(),
                link: format!("https://distrowatch.com/torrents/{i}.torrent"),
                size: Some((size * GB) as u64),
                pub_unix: Some(at(h)),
                downloaded: i == 0,
                info_url: Some(format!(
                    "https://distrowatch.com/table.php?distribution={i}"
                )),
                content_links: Vec::new(),
                page_link: false,
                read: i == 0 || h > 25,
                info_hash: None,
            });
        }
        for (i, (title, size, h)) in films.into_iter().enumerate() {
            let hash = make_hash(&mut self.r, &mut self.hash_n);
            // the first film's feed names only its page; the torrent is in the article's text
            let magnet = format!(
                "magnet:?xt=urn:btih:{hash}&dn={}",
                encode_uri_component(title)
            );
            let page = format!("https://archive.org/details/film-{i}");
            list.push(RssItem {
                id: format!("a{i}"),
                feed_id: "f2".into(),
                title: title.into(),
                link: if i == 2 { page.clone() } else { magnet.clone() },
                size: Some((size * GB) as u64),
                pub_unix: Some(at(h)),
                downloaded: false,
                info_url: Some(page),
                content_links: if i == 0 {
                    vec![
                        magnet,
                        format!("https://archive.org/download/film-{i}/film-{i}_archive.torrent"),
                    ]
                } else {
                    Vec::new()
                },
                page_link: i == 2,
                read: i == 1,
                info_hash: None,
            });
        }
        for (i, (title, size, h, done)) in series.into_iter().enumerate() {
            let hash = make_hash(&mut self.r, &mut self.hash_n);
            list.push(RssItem {
                id: format!("s{i}"),
                feed_id: "f3".into(),
                title: title.into(),
                link: format!(
                    "magnet:?xt=urn:btih:{hash}&dn={}",
                    encode_uri_component(title)
                ),
                size: Some((size * GB) as u64),
                pub_unix: Some(at(h)),
                downloaded: done,
                info_url: Some(format!("https://showrss.example/episode/{i}")),
                content_links: Vec::new(),
                page_link: false,
                read: done,
                info_hash: None,
            });
        }
        self.rss_list = list;
        self.count_rss();
        for feed in &mut self.feeds {
            if feed.error.is_none() {
                feed.last_unix = Some(now - 600);
            } else {
                feed.last_unix = Some(now - 1500);
            }
        }
    }

    /// The search of an indexer as a feed: every release that has the words, more of them than the
    /// search for one episode shows.
    pub(super) fn search_as_feed(&mut self, url: &str) -> Vec<RssItem> {
        let q = url.split("q=").nth(1).unwrap_or_default().split('&').next().unwrap_or_default();
        let q: Vec<String> = q.to_lowercase().split('+').map(str::to_owned).collect();
        let now = self.now;
        [
            ("The Lighthouse S01E01 1080p WEB", 1.8, 520),
            ("The Lighthouse S01E02 1080p WEB", 1.9, 350),
            ("The Lighthouse S01E03 1080p WEB", 1.9, 180),
            ("The Lighthouse S01E04 1080p WEB", 1.9, 14),
            ("The Lighthouse S01E04 720p WEB", 0.9, 13),
            ("Beyond The Lighthouse S01E05 1080p WEB", 1.4, 6),
        ]
        .into_iter()
        .filter(|(t, ..)| q.iter().all(|w| t.to_lowercase().contains(w.as_str())))
        .enumerate()
        .map(|(i, (title, size, h))| RssItem {
            id: format!("l{i}"),
            feed_id: String::new(),
            title: title.into(),
            link: format!("magnet:?xt=urn:btih:{}&dn={}", make_hash(&mut self.r, &mut self.hash_n), encode_uri_component(title)),
            size: Some((size * GB) as u64),
            pub_unix: Some(now - h * 3600),
            downloaded: false,
            info_url: None,
            content_links: Vec::new(),
            page_link: false,
            read: false,
            info_hash: None,
        })
        .collect()
    }

    /// Each feed's item and unread counts from the list.
    pub(super) fn count_rss(&mut self) {
        for feed in &mut self.feeds {
            let mine = self.rss_list.iter().filter(|x| x.feed_id == feed.id);
            let (mut n, mut unread) = (0u32, 0u32);
            for x in mine {
                n += 1;
                unread += u32::from(!x.read);
            }
            feed.items = n;
            feed.unread = unread;
        }
    }

    pub(super) fn rss_changed(&self) {
        let _ = self.tx.try_send(BackendEvent::RssChanged);
    }

    /// The services' own rule preview over the demo's items.
    pub(super) fn rss_test_rule(&mut self, rule: &RssRule) -> anyhow::Result<Vec<String>> {
        self.fill_rss();
        let items: Vec<bolttorrent_services::PreviewItem> = self
            .rss_list
            .iter()
            .map(|x| bolttorrent_services::PreviewItem {
                id: &x.id,
                feed_id: &x.feed_id,
                title: &x.title,
                when: x.pub_unix.unwrap_or(self.now),
            })
            .collect();
        bolttorrent_services::rule_preview(rule, &self.rss_options, &items)
    }

    /// What the indexers that are on answer: the first has results, any other is too slow.
    pub(super) fn search(&mut self, query: &str) -> Vec<search_plugins::Source> {
        let q: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .filter(|w| !["slow", "fail"].contains(w))
            .map(str::to_owned)
            .collect();
        let all = [
            ("Ubuntu 24.04.1 Desktop amd64", 6.1, 1890, 41),
            ("Ubuntu 24.10 Server amd64", 2.7, 640, 12),
            ("Fedora Workstation 43 Live x86_64", 2.4, 1204, 33),
            ("Debian 12.9 netinst amd64", 0.65, 402, 5),
            ("Arch Linux 2026.12.01 x86_64", 1.3, 958, 22),
            ("Big Buck Bunny 60fps 4K", 0.87, 311, 9),
            ("Sintel 4K", 4.4, 208, 6),
            ("Blender Open Movies collection", 64.0, 57, 14),
            // One the demo's feeds have, and one they have not.
            ("Paper Boats S02E06 1080p WEB-DL NordVoice", 1.6, 84, 3),
            ("The Lighthouse S01E03 1080p WEB", 1.9, 61, 4),
            ("The Lighthouse S01E04 1080p WEB", 1.9, 240, 12),
        ];
        let mut results: Vec<SearchResult> = Vec::new();
        let matching = all
            .into_iter()
            .filter(|(t, ..)| q.iter().all(|w| t.to_lowercase().contains(w.as_str())));
        for (i, (title, size, seeders, leechers)) in matching.enumerate() {
            // A torrent of the list is found under its own hash.
            let named = |t: &&MockTorrent| t.t.original_name.len() > 5 && title.starts_with(&t.t.original_name);
            let own = self.torrents.iter().find(named);
            let hash = match own.map(|t| t.t.info_hash.clone()) {
                Some(h) => h,
                None => make_hash(&mut self.r, &mut self.hash_n),
            };
            results.push(SearchResult {
                title: title.into(),
                size: Some((size * GB) as u64),
                seeders: Some(seeders),
                leechers: Some(leechers),
                link: format!(
                    "magnet:?xt=urn:btih:{hash}&dn={}",
                    encode_uri_component(title)
                ),
                indexer: if i % 2 == 1 {
                    "Jackett · LinuxTracker"
                } else {
                    "Jackett · Internet Archive"
                }
                .into(),
                pub_unix: Some(self.now - (i as u64 + 1) * 86400 * 7),
                info_url: None,
                plugin: None,
                info_hash: None,
            });
        }
        results.sort_by_key(|r| std::cmp::Reverse(r.seeders));
        let on = self.idx.iter().filter(|i| i.enabled).enumerate();
        on.map(|(n, i)| {
            let at = Duration::from_millis(if n == 0 { 900 } else { 1500 });
            search_plugins::Source {
                name: i.name.clone(),
                hits: match n {
                    0 => std::mem::take(&mut results).into_iter().map(|r| (at, r)).collect(),
                    _ => Vec::new(),
                },
                done_at: at,
                error: (n > 0).then(|| "the indexer did not answer in time".into()),
            }
        })
        .collect()
    }
}
