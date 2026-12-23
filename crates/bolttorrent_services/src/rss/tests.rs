use super::*;

fn item(title: &str, link: &str, guid: &str, date: Option<u64>) -> ParsedItem {
    ParsedItem {
        title: title.to_owned(),
        guid: guid.to_owned(),
        link: link.to_owned(),
        pub_unix: date,
        ..Default::default()
    }
}

fn rule(contain: &str, not: &str) -> Rule {
    Rule {
        name: "r".to_owned(),
        enabled: true,
        must_contain: contain.to_owned(),
        must_not_contain: not.to_owned(),
        syntax: RULE_SYNTAX,
        ..Default::default()
    }
}

#[test]
fn filters() {
    let m = Matcher::new(&rule("show s01", "720p|cam")).unwrap();
    assert!(m.matches("f", "The.Show.S01E02.1080p"));
    assert!(!m.matches("f", "The.Show.S01E02.720p"));
    assert!(!m.matches("f", "The.Show.S02E01.1080p"));
    let m = Matcher::new(&rule(r"/show\.s01e0[1-3]/", "/x265/")).unwrap();
    assert!(m.matches("f", "The.SHOW.S01E03.x264"));
    assert!(!m.matches("f", "The.Show.S01E03.x265"));
    assert!(!m.matches("f", "The.Show.S01E04.x264"));
    let mut scoped = rule("", "");
    scoped.feeds = vec!["a".to_owned()];
    let m = Matcher::new(&scoped).unwrap();
    assert!(m.matches("a", "anything") && !m.matches("b", "anything"));
    assert!(Matcher::new(&rule("/(/", "")).is_err());
    let m = Matcher::new(&rule("фильм", "")).unwrap();
    assert!(m.matches("f", "Новый ФИЛЬМ 2026"));
    let mut ep = rule("show", "");
    ep.episode_filter = "1x2;".into();
    let m = Matcher::new(&ep).unwrap();
    assert!(m.matches("f", "Show S01E02") && !m.matches("f", "Show S01E03"));
    ep.episode_filter = "1x2".into();
    assert!(Matcher::new(&ep).is_err(), "an episode filter ends with ;");
}

#[test]
fn old_rules_get_qbittorrent_syntax() {
    let mut old = Rule {
        must_contain: "show s01".into(),
        must_not_contain: "720p cam".into(),
        ..Default::default()
    };
    assert!(migrate_rule(&mut old));
    assert_eq!(
        old.must_contain, "show s01",
        "must contain keeps its meaning"
    );
    assert_eq!(old.must_not_contain, "720p|cam");
    assert!(!migrate_rule(&mut old), "once");
    let mut re = Rule {
        must_not_contain: "/x265|hevc/".into(),
        ..Default::default()
    };
    migrate_rule(&mut re);
    assert_eq!(re.must_not_contain, "/x265|hevc/");

    // brackets, stars, question marks and bars were plain text: they still are
    let mut subs = Rule {
        must_contain: "[SubsPlease] Show 1080p".into(),
        must_not_contain: "[HorribleSubs] *cam* a|b".into(),
        ..Default::default()
    };
    assert!(migrate_rule(&mut subs));
    let m = Matcher::new(&subs).unwrap();
    assert!(m.matches("f", "[SubsPlease] Show - 01 (1080p) [ABCD].mkv"));
    // "[SubsPlease]" was never "one of S, u, b..."
    assert!(!m.matches("f", "S Show 1080p"));
    assert!(!m.matches("f", "SubsPlease Show 1080p"));
    assert!(!m.matches("f", "[SubsPlease] Show 1080p [HorribleSubs]"));
    assert!(m.matches("f", "[SubsPlease] Show 1080p HorribleSubs"));
    assert!(!m.matches("f", "[SubsPlease] Show 1080p *cam*"));
    assert!(m.matches("f", "[SubsPlease] Show 1080p webcam"));
    assert!(!m.matches("f", "[SubsPlease] Show 1080p a|b"));
    assert!(m.matches("f", "[SubsPlease] Show 1080p a b"));
    let mut q = Rule {
        must_contain: "what? ]x[".into(),
        ..Default::default()
    };
    migrate_rule(&mut q);
    let m = Matcher::new(&q).unwrap();
    assert!(m.matches("f", "So what? ]x[ yes"));
    assert!(!m.matches("f", "So whats ]x["));

    // a file written before keeps its meaning after it is read
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("rss.json"),
        r#"{"feeds":[],"items":[],"rules":[{"id":"a","name":"A","enabled":true,"feeds":[],
            "must_contain":"show","must_not_contain":"720p cam","category":null,"folder":null,
            "paused":false}],"downloaded":[]}"#,
    )
    .unwrap();
    let rss = Rss::load(dir.path());
    assert_eq!(rss.rules()[0].must_not_contain, "720p|cam");
    assert_eq!(rss.options(), RssOptions::default());
    let saved = std::fs::read_to_string(dir.path().join("rss.json")).unwrap();
    assert!(saved.contains("\"syntax\": 1"), "{saved}");
}

#[test]
fn rules_follow_a_renamed_category() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let of = |c: &str| Rule {
        category: Some(c.to_owned()),
        ..rule("x", "")
    };
    rss.set_rules(vec![of("Films"), of("Films/Old"), of("Filmstrips")]).unwrap();
    rss.rename_category("Films", "Cinema").unwrap();
    let names = |r: &Rss| -> Vec<String> {
        r.rules().into_iter().filter_map(|r| r.category).collect()
    };
    assert_eq!(names(&rss), ["Cinema", "Cinema/Old", "Filmstrips"]);
    assert_eq!(names(&Rss::load(dir.path())), ["Cinema", "Cinema/Old", "Filmstrips"]);
}

#[test]
fn feeds_items_rules_and_memory() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/rss", None).unwrap();
    assert!(rss.add_feed("https://example.org/rss", None).is_err());
    assert!(rss.add_feed("ftp://x", None).is_err());
    assert_eq!(rss.due(30, 1000), vec![a.clone()]);

    let fresh = rss.merge(
        &a,
        ParsedFeed {
            title: Some("Example".to_owned()),
            items: vec![
                item("Show S01E01", "magnet:?xt=urn:btih:01", "g1", Some(100)),
                item("Show S01E02", "https://e/2.torrent", "g2", Some(200)),
                item("Other", "magnet:?xt=urn:btih:03", "", None),
            ],
        },
        1000,
    );
    assert_eq!(fresh, 3);
    assert!(rss.due(30, 1000).is_empty());
    assert_eq!(rss.due(30, 1000 + 1800), vec![a.clone()]);
    let feeds = rss.feeds();
    assert_eq!((feeds[0].name.as_str(), feeds[0].items), ("Example", 3));
    assert_eq!(feeds[0].unread, 3);
    // newest first; an item without a date counts from when it was seen
    let items = rss.items(Some(&a));
    assert_eq!(items[0].title, "Other");
    assert_eq!(items[1].title, "Show S01E02");

    // the window's own ids are kept; a rule left out of the list is gone
    let mut theirs = rule("nothing matches this", "");
    theirs.id = "r-1765112345678".to_owned();
    let saved = rss.set_rules(vec![theirs, rule("x", "")]).unwrap();
    assert_eq!(saved[0].id, "r-1765112345678");
    assert!(!saved[1].id.is_empty());
    let saved = rss.set_rules(vec![rule("show", "")]).unwrap();
    assert!(!saved[0].id.is_empty());
    assert_eq!(rss.rules().len(), 1);
    assert!(rss.set_rules(vec![rule("/[/", "")]).is_err());
    assert_eq!(rss.test_rule(&rule("show", "")).unwrap().len(), 2);

    // oldest first, each item once
    let plan = rss.plan(1000);
    assert_eq!(
        plan.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(),
        ["Show S01E01", "Show S01E02"]
    );
    rss.mark_downloaded(&plan[0].item_id, None);
    rss.mark_failed(&plan[1].item_id, 1000);
    assert!(rss.plan(1010).is_empty(), "a failed add waits");
    assert_eq!(rss.plan(1000 + 61).len(), 1, "and is tried again");
    assert_eq!(rss.feeds()[0].unread, 2, "an added item is read");

    // the same items again are not new; the memory survives a restart
    let again = rss.merge(
        &a,
        ParsedFeed {
            title: None,
            items: vec![item(
                "Show S01E01",
                "magnet:?xt=urn:btih:01",
                "g1",
                Some(100),
            )],
        },
        2000,
    );
    assert_eq!(again, 0);
    drop(rss);
    let rss = Rss::load(dir.path());
    let items = rss.items(None);
    assert!(
        items
            .iter()
            .any(|i| i.title == "Show S01E01" && i.downloaded)
    );
    assert!(
        items
            .iter()
            .any(|i| i.title == "Show S01E02" && !i.downloaded)
    );

    // read marks: one, then the feed
    let other = items
        .iter()
        .find(|i| i.title == "Other")
        .unwrap()
        .id
        .clone();
    rss.feed_op(FeedOp::MarkRead {
        item: Some(other),
        feed: None,
        folder: None,
    })
    .unwrap();
    assert_eq!(rss.feeds()[0].unread, 1);
    rss.feed_op(FeedOp::MarkRead {
        item: None,
        feed: Some(a.clone()),
        folder: None,
    })
    .unwrap();
    assert_eq!(rss.feeds()[0].unread, 0);

    // Switched off with the name it shows: the name stays its own title, not a fixed one.
    let shown = rss.feeds()[0].name.clone();
    rss.set_feed(&a, Some(shown.clone()), false).unwrap();
    assert!(
        rss.data.lock().feeds[0].name.is_none(),
        "{shown} is not the user's name"
    );
    assert!(!rss.feeds()[0].enabled);
    rss.set_feed(&a, Some(shown.clone()), true).unwrap();
    assert!(rss.data.lock().feeds[0].name.is_none());

    rss.set_feed(&a, Some("Mine".to_owned()), false).unwrap();
    assert_eq!(rss.feeds()[0].name, "Mine");
    // A name of the user's stays when the feed is switched on again with it.
    rss.set_feed(&a, Some("Mine".to_owned()), true).unwrap();
    rss.set_feed(&a, Some("Mine".to_owned()), false).unwrap();
    assert_eq!(rss.data.lock().feeds[0].name.as_deref(), Some("Mine"));
    assert!(
        rss.plan(5000).is_empty(),
        "a switched-off feed is left alone"
    );
    rss.remove_feed(&a).unwrap();
    assert!(rss.items(None).is_empty());
}

#[test]
fn smart_filter_ignore_days_and_rule_memory() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/tv", None).unwrap();
    let b = rss.add_feed("https://example.org/tv2", None).unwrap();
    let day = 86_400;
    rss.merge(
        &a,
        ParsedFeed {
            title: None,
            items: vec![
                item("Show.S01E01.720p", "magnet:?xt=1", "1", Some(10 * day)),
                item(
                    "Show.S01E01.1080p",
                    "magnet:?xt=2",
                    "2",
                    Some(10 * day + 60),
                ),
                item("Show.S01E02.720p", "magnet:?xt=3", "3", Some(11 * day)),
                item(
                    "Show.S01E01.REPACK.720p",
                    "magnet:?xt=4",
                    "4",
                    Some(12 * day),
                ),
            ],
        },
        20 * day,
    );
    rss.merge(
        &b,
        ParsedFeed {
            title: None,
            items: vec![item(
                "Show.S01E02.1080p",
                "magnet:?xt=5",
                "5",
                Some(11 * day + 5),
            )],
        },
        20 * day,
    );
    let mut smart = rule("show", "");
    smart.smart_filter = true;
    let saved = rss.set_rules(vec![smart.clone()]).unwrap();
    let rid = saved[0].id.clone();
    let plan = rss.plan(20 * day);
    let titles: Vec<&str> = plan.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Show.S01E01.720p",
            "Show.S01E02.720p",
            "Show.S01E01.REPACK.720p"
        ],
        "one copy of each episode across feeds, and the repack"
    );
    assert_eq!(plan[0].episodes, ["1x1"]);
    for p in &plan {
        rss.mark_downloaded(&p.item_id, None);
        rss.accept(&p.rule_id, p.when, &p.episodes);
    }
    let r = rss.rules().into_iter().find(|r| r.id == rid).unwrap();
    assert_eq!(r.previously_matched, ["1x1", "1x2", "1x1-REPACK"]);
    assert_eq!(r.last_match, Some(12 * day));

    // saving the window's older copy keeps the engine's memory; take_state replaces it
    let mut stale = saved[0].clone();
    stale.previously_matched.clear();
    rss.set_rules(vec![stale.clone()]).unwrap();
    assert_eq!(rss.rules()[0].previously_matched.len(), 3);
    stale.take_state = true;
    rss.set_rules(vec![stale]).unwrap();
    assert!(rss.rules()[0].previously_matched.is_empty(), "cleared");
    assert!(!rss.rules()[0].take_state);

    // "ignore subsequent matches for 2 days": the second item within two days is skipped
    let mut ignore = rule("show", "");
    ignore.ignore_days = 2;
    let preview = rss.test_rule(&ignore).unwrap();
    let items = rss.items(None);
    let title = |id: &String| items.iter().find(|i| &i.id == id).unwrap().title.clone();
    let got: Vec<String> = preview.iter().map(title).collect();
    assert_eq!(got, ["Show.S01E01.REPACK.720p", "Show.S01E01.720p"]);

    // switched off: no plan at all
    let mut o = rss.options();
    o.auto_download = false;
    rss.set_options(o).unwrap();
    rss.set_rules(vec![rule("show", "")]).unwrap();
    assert!(rss.plan(20 * day).is_empty());
    let mut bad = rss.options();
    bad.smart_filters = vec!["(".into()];
    assert!(rss.set_options(bad).is_err());
}

#[test]
fn only_the_newest_items_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/big", None).unwrap();
    let n = DEFAULT_MAX_ARTICLES as u64 + 10;
    let items = (0..n)
        .map(|n| item(&format!("n{n}"), &format!("magnet:?xt={n}"), "", Some(n)))
        .collect();
    rss.merge(&a, ParsedFeed { title: None, items }, 1);
    let kept = rss.items(Some(&a));
    assert_eq!(kept.len(), DEFAULT_MAX_ARTICLES as usize);
    assert_eq!(kept.last().unwrap().title, "n10");
    // fewer by the settings
    let mut o = rss.options();
    o.max_articles = 5;
    rss.set_options(o).unwrap();
    rss.merge(&a, ParsedFeed::default(), 2);
    assert_eq!(rss.items(Some(&a)).len(), 5);
}

#[test]
fn folders_order_and_moves_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss
        .add_feed("https://example.org/a", Some("A".into()))
        .unwrap();
    let b = rss
        .add_feed("https://example.org/b", Some("B".into()))
        .unwrap();
    let c = rss
        .add_feed("https://example.org/c", Some("C".into()))
        .unwrap();
    rss.feed_op(FeedOp::AddFolder("TV/Shows".into())).unwrap();
    assert_eq!(rss.folders(), ["TV", "TV\\Shows"]);
    assert!(rss.feed_op(FeedOp::AddFolder("TV".into())).is_err());
    rss.feed_op(FeedOp::AddFolder("Films".into())).unwrap();
    rss.feed_op(FeedOp::MoveFeed {
        id: c.clone(),
        folder: "TV\\Shows".into(),
        before: None,
    })
    .unwrap();
    rss.feed_op(FeedOp::MoveFeed {
        id: b.clone(),
        folder: String::new(),
        before: Some(a.clone()),
    })
    .unwrap();
    rss.feed_op(FeedOp::MoveFolder {
        path: "Films".into(),
        before: Some("TV".into()),
    })
    .unwrap();
    assert!(
        rss.feed_op(FeedOp::MoveFeed {
            id: a.clone(),
            folder: "Nope".into(),
            before: None
        })
        .is_err()
    );
    rss.feed_op(FeedOp::RenameFolder {
        path: "TV".into(),
        name: "Series".into(),
    })
    .unwrap();
    drop(rss);

    // all of it survives a restart
    let rss = Rss::load(dir.path());
    assert_eq!(rss.folders(), ["Films", "Series", "Series\\Shows"]);
    let order: Vec<(String, String)> = rss
        .feeds()
        .into_iter()
        .map(|f| (f.name, f.folder))
        .collect();
    assert_eq!(
        order,
        [
            ("B".to_owned(), String::new()),
            ("A".to_owned(), String::new()),
            ("C".to_owned(), "Series\\Shows".to_owned())
        ]
    );
    // a removed folder gives its feeds and folders to its parent
    rss.feed_op(FeedOp::RemoveFolder("Series".into())).unwrap();
    assert_eq!(rss.folders(), ["Films", "Shows"]);
    assert_eq!(rss.feeds()[2].folder, "Shows");
    rss.feed_op(FeedOp::RemoveFolder("Shows".into())).unwrap();
    assert_eq!(rss.feeds()[2].folder, "");
    // the read marks of a folder
    rss.feed_op(FeedOp::MarkRead {
        item: None,
        feed: None,
        folder: Some("Films".into()),
    })
    .unwrap();
}

#[test]
fn a_failing_feed_backs_off() {
    assert_eq!(wait_secs(1800, 0), 1800);
    assert_eq!(wait_secs(1800, 1), 1800);
    assert_eq!(wait_secs(1800, 2), 3600);
    assert_eq!(wait_secs(1800, 3), 7200);
    assert_eq!(wait_secs(1800, 30), MAX_BACKOFF_SECS);
    assert_eq!(
        wait_secs(7 * 86_400, 5),
        7 * 86_400,
        "never shorter than the interval"
    );

    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/x", None).unwrap();
    rss.set_error(&a, "down".into(), 1000);
    rss.set_error(&a, "down".into(), 1000);
    rss.set_error(&a, "down".into(), 1000);
    assert_eq!(rss.feeds()[0].fails, 3);
    assert!(rss.due(30, 1000 + 1800).is_empty(), "waits 4 × 30 min");
    assert!(rss.due(30, 1000 + 4 * 1800).contains(&a));
    rss.merge(&a, ParsedFeed::default(), 9000);
    assert_eq!(rss.feeds()[0].fails, 0, "a fetch that works resets it");
}

#[test]
fn removing_a_rules_only_feed_never_selects_every_feed() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let url = "https://example.org/tv";
    let a = rss.add_feed(url, None).unwrap();
    let b = rss.add_feed("https://example.org/other", None).unwrap();
    let mut r = rule("Show", "");
    r.feeds = vec![a.clone()];
    rss.set_rules(vec![r]).unwrap();
    rss.remove_feed(&a).unwrap();
    let rss = Rss::load(dir.path());
    assert_eq!(rss.rules()[0].feeds, [url]);
    assert!(!Matcher::new(&rss.rules()[0]).unwrap().matches(&b, "Show"));
    let back = rss.add_feed(url, None).unwrap();
    assert_eq!(rss.rules()[0].feeds, [back]);
}

/// The window saves rules it read before the feed list changed: an id of a feed removed
/// since becomes its address (as the engine's own copy), an address of one that is back
/// becomes its id.
#[test]
fn rules_saved_from_an_old_window_keep_their_feeds() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let url = "https://example.org/tv";
    let a = rss.add_feed(url, None).unwrap();
    let b = rss.add_feed("https://example.org/other", None).unwrap();
    let mut old = rule("Show", "");
    old.feeds = vec![a.clone(), b.clone()];
    rss.set_rules(vec![old.clone()]).unwrap();
    rss.remove_feed(&a).unwrap();
    // The window's copy still has the id.
    rss.set_rules(vec![old.clone()]).unwrap();
    assert_eq!(rss.rules()[0].feeds, [url.to_owned(), b.clone()]);
    let back = rss.add_feed(url, None).unwrap();
    // And now the window has the address, or still the old id.
    let mut with_url = old.clone();
    with_url.feeds = vec![url.into()];
    rss.set_rules(vec![with_url, old]).unwrap();
    let rules = rss.rules();
    assert_eq!(rules[1].feeds, [back, b]);
    assert_eq!(rules[0].feeds, rules[1].feeds[..1]);
}

/// An article taken by hand counts as downloaded, by whichever of its links it went.
#[test]
fn a_link_added_by_hand_marks_its_articles() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/rss", None).unwrap();
    let mut two = item("Two", "https://example.org/2.torrent", "2", Some(20));
    two.content_links = vec!["https://example.org/2b.torrent".into()];
    rss.merge(
        &a,
        ParsedFeed {
            title: None,
            items: vec![item("One", "https://example.org/1.torrent", "1", Some(10)), two],
        },
        1000,
    );
    let done = |rss: &Rss| -> Vec<String> {
        let all = rss.items(None);
        all.into_iter().filter(|i| i.downloaded).map(|i| i.title).collect()
    };
    rss.mark_link_downloaded("https://example.org/other.torrent", None);
    assert!(done(&rss).is_empty());
    rss.mark_link_downloaded(" https://example.org/2b.torrent ", None);
    assert_eq!(done(&rss), ["Two"]);
    rss.set_rules(vec![rule("", "")]).unwrap();
    let plan: Vec<String> = rss.plan(1000).into_iter().map(|p| p.title).collect();
    assert_eq!(plan, ["One"], "a rule does not take it again");
}

/// An article remembers which torrent it became, whoever added it, after a restart and a new
/// fetch of its feed too: a link to a .torrent says nothing of the hash behind it.
#[test]
fn an_article_knows_the_torrent_it_became() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/rss", None).unwrap();
    let fetched = || ParsedFeed {
        title: None,
        items: ["1", "2", "3"]
            .map(|n| item(n, &format!("https://example.org/{n}.torrent"), n, Some(10)))
            .into(),
    };
    rss.merge(&a, fetched(), 1000);
    let hashes = |rss: &Rss| {
        let mut all: Vec<_> = rss.items(None).into_iter().map(|i| (i.title, i.info_hash)).collect();
        all.sort();
        all.into_iter().map(|(_, h)| h).collect::<Vec<_>>()
    };
    assert_eq!(hashes(&rss), [None, None, None]);
    rss.mark_link_downloaded("https://example.org/1.torrent", Some("aa"));
    let second = rss.items(None).into_iter().find(|i| i.title == "2").unwrap().id;
    rss.mark_downloaded(&second, Some("bb"));
    // «Уже в списке» knows no hash and takes none away.
    rss.mark_downloaded(&second, None);
    let known = [Some("aa".to_owned()), Some("bb".to_owned()), None];
    assert_eq!(hashes(&rss), known);
    let rss = Rss::load(dir.path());
    rss.merge(&a, fetched(), 2000);
    assert_eq!(hashes(&rss), known);
}

#[test]
fn failed_user_edits_are_reported_and_do_not_reach_automation() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/rss", None).unwrap();
    std::fs::rename(&rss.file, dir.path().join("old.json")).unwrap();
    std::fs::create_dir(&rss.file).unwrap();
    assert!(rss.remove_feed(&a).is_err());
    assert!(rss.set_feed(&a, None, false).is_err());
    assert!(rss.feeds()[0].enabled);
    assert!(rss.add_feed("https://example.org/another", None).is_err());
    assert_eq!(rss.feeds().len(), 1);
    assert!(rss.set_rules(vec![rule("Show", "")]).is_err());
    assert!(rss.rules().is_empty());
    assert!(rss.feed_op(FeedOp::AddFolder("Folder".into())).is_err());
    assert!(rss.folders().is_empty());
    let mut options = rss.options();
    options.auto_download = !options.auto_download;
    assert!(rss.set_options(options.clone()).is_err());
    assert_ne!(rss.options(), options);
}

#[test]
fn an_imported_feed_address_becomes_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let mut r = rule("x", "");
    r.feeds = vec!["https://later.example/rss".into()];
    rss.set_rules(vec![r]).unwrap();
    let id = rss.add_feed("https://later.example/rss", None).unwrap();
    assert_eq!(rss.rules()[0].feeds, [id]);
}

#[tokio::test]
async fn refresh_reads_a_feed_over_http_and_keeps_its_error() {
    use crate::testserver::{Reply, serve};
    let srv = serve(|path| match path {
        "/feed" => Reply::ok(
            "<rss><channel><title>Local</title>\
                 <item><title>A</title><link>magnet:?xt=urn:btih:01</link></item>\
                 <item><title>B</title><enclosure url=\"http://127.0.0.1/b.torrent\" length=\"5\"/></item>\
                 </channel></rss>",
        ),
        "/login" => Reply::ok("<html><body>sign in</body></html>"),
        _ => Reply::status(404),
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let changed = rss.changed.subscribe();
    let ok = rss.add_feed(&format!("{srv}/feed"), None).unwrap();
    let gone = rss
        .add_feed(&format!("{srv}/gone"), Some("Gone".into()))
        .unwrap();
    let login = rss.add_feed(&format!("{srv}/login"), None).unwrap();
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    assert_eq!(rss.refresh_feed(&http, &Indexers::load(dir.path()), &ok, false).await.unwrap(), 2);
    assert_eq!(rss.refresh_feed(&http, &Indexers::load(dir.path()), &ok, false).await.unwrap(), 0);
    assert!(rss.refresh_feed(&http, &Indexers::load(dir.path()), &gone, false).await.is_err());
    assert!(rss.refresh_feed(&http, &Indexers::load(dir.path()), &login, false).await.is_err());
    assert!(changed.has_changed().unwrap());
    let feeds = rss.feeds();
    let by = |id: &str| feeds.iter().find(|f| f.id == id).unwrap().clone();
    assert_eq!(
        (by(&ok).name.as_str(), by(&ok).items, by(&ok).error),
        ("Local", 2, None)
    );
    assert!(by(&ok).last_unix.is_some());
    assert!(by(&gone).error.unwrap().contains("404"));
    assert_eq!(by(&gone).name, "Gone");
    assert_eq!(by(&gone).fails, 1);
    assert!(by(&login).error.unwrap().contains("web page"));
    let items = rss.items(Some(&ok));
    assert!(
        items
            .iter()
            .any(|i| i.link == "http://127.0.0.1/b.torrent" && i.size == Some(5))
    );
}

/// A rule made from a look downloads what the look showed, whatever the server says a moment
/// later, and nothing of a look is kept without the feed.
#[tokio::test]
async fn a_feed_that_was_looked_at_begins_with_what_was_shown() {
    use crate::testserver::{Reply, serve};
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let n = asked.clone();
    let srv = serve(move |_| {
        let last = 24 + n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // Half of them without a date; one twice.
        let one = |e: usize| {
            let date = if e.is_multiple_of(2) { "<pubDate>Mon, 07 Dec 2026 10:00:00 GMT</pubDate>" } else { "" };
            format!("<item><title>[Grp] Open Show - {e:02} [1080p]</title><link>magnet:?xt=urn:btih:{e:040x}</link>{date}</item>")
        };
        let items: String = (1..=last).chain([1]).map(one).collect();
        Reply::ok(&format!("<rss><channel><title>Jackett</title>{items}<item><title>Other - 01</title><link>magnet:?xt=urn:btih:{:040x}</link></item></channel></rss>", 999))
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = format!("{srv}/api?t=search&q=Open+Show");
    // One of them was downloaded before, from another feed.
    rss.mark_downloaded("elsewhere", Some(&format!("{:040x}", 3)));
    let shown = rss.look(&http, &Indexers::load(dir.path()), &url).await.unwrap();
    assert_eq!(shown.len(), 25);
    assert_eq!(shown.iter().filter(|i| i.downloaded).map(|i| i.title.as_str()).collect::<Vec<_>>(), ["[Grp] Open Show - 03 [1080p]"]);
    assert!(rss.feeds().is_empty() && rss.items(None).is_empty());

    // The page's own count, over what the look gave.
    let r = crate::release::parse("[Grp] Open Show - 05 [1080p]");
    let made = r.rule(&r.name, &r.usual_marks(&[]), r.starts()[0]);
    let list: Vec<PreviewItem> = shown
        .iter()
        .map(|i| PreviewItem { id: &i.id, feed_id: &i.feed_id, title: &i.title, when: i.pub_unix.unwrap() })
        .collect();
    let fits = rule_preview(&made, &rss.options(), &list).unwrap();
    let promised: Vec<&str> =
        fits.iter().rev().filter_map(|id| shown.iter().find(|i| i.id == *id && !i.downloaded)).map(|i| i.title.as_str()).collect();
    assert_eq!(promised.len(), 23);

    let id = rss.add_feed(&url, None).unwrap();
    rss.set_rules(vec![Rule { feeds: vec![id.clone()], ..made }]).unwrap();
    let planned: Vec<String> = rss.plan(now_unix()).into_iter().map(|p| p.title).collect();
    assert_eq!(planned, promised);
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
    // The next check brings what is new since.
    assert_eq!(rss.refresh_feed(&http, &Indexers::load(dir.path()), &id, false).await.unwrap(), 1);
    // A look at another address is not this one's.
    rss.look(&http, &Indexers::load(dir.path()), &format!("{srv}/other")).await.unwrap();
    let id = rss.add_feed(&format!("{srv}/third"), None).unwrap();
    assert!(rss.items(Some(&id)).is_empty());
}

#[tokio::test]
async fn an_unchanged_feed_is_not_read_again_and_a_packed_one_is_unpacked() {
    use crate::testserver::{Reply, serve_heads};
    use std::io::Write as _;
    let xml = "<rss><channel><title>T</title>\
                   <item><title>A</title><link>magnet:?xt=urn:btih:01</link></item></channel></rss>";
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(xml.as_bytes()).unwrap();
    let packed = z.finish().unwrap();
    let heads = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = heads.clone();
    let srv = serve_heads(move |head| {
        let head = head.to_ascii_lowercase();
        let same = head.contains("if-none-match: \"v1\"");
        seen.lock().push(head);
        let headers = "ETag: \"v1\"\r\nLast-Modified: Mon, 07 Dec 2026 10:00:00 GMT\r\n\
                           Content-Encoding: gzip\r\n";
        match same {
            true => Reply::Full(304, String::new(), Vec::new()),
            false => Reply::Full(200, headers.into(), packed.clone()),
        }
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let id = rss.add_feed(&format!("{srv}/feed"), None).unwrap();
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    assert_eq!(rss.refresh_feed(&http, &Indexers::load(dir.path()), &id, false).await.unwrap(), 1);
    rss.set_error(&id, "down".into(), 5);
    assert_eq!(rss.refresh_feed(&http, &Indexers::load(dir.path()), &id, false).await.unwrap(), 0);
    let f = rss.feeds().remove(0);
    assert_eq!((f.items, f.error, f.fails), (1, None, 0), "a good answer");
    assert!(f.last_unix.unwrap() > 5);
    rss.refresh_feed(&http, &Indexers::load(dir.path()), &id, true).await.unwrap();
    {
        let heads = heads.lock();
        let asks: Vec<bool> = heads.iter().map(|h| h.contains("if-none-match")).collect();
        assert_eq!(asks, [false, true, false], "a refresh by hand reads it whole");
        assert!(heads[0].contains("accept-encoding: gzip"));
        assert!(heads[1].contains("if-modified-since: mon, 07 dec 2026"));
    }
    // room for more articles: they come only with the whole feed
    let mut o = rss.options();
    o.max_articles += 1;
    rss.set_options(o).unwrap();
    rss.refresh_feed(&http, &Indexers::load(dir.path()), &id, false).await.unwrap();
    assert!(!heads.lock()[3].contains("if-none-match"));
}

fn feed_of(items: Vec<ParsedItem>) -> ParsedFeed {
    ParsedFeed { title: None, items }
}

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn a_rule_without_feeds_takes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/a", None).unwrap();
    let one = vec![item("A", "magnet:?xt=urn:btih:01", "1", Some(1))];
    rss.merge(&a, feed_of(one), 10);
    let mut r = rule("", "");
    r.feeds = vec![NO_FEEDS.into()];
    let saved = rss.set_rules(vec![r.clone()]).unwrap();
    assert!(saved[0].has_no_feeds());
    assert!(rss.plan(10).is_empty() && rss.test_rule(&r).unwrap().is_empty());
    // a feed chosen for it: the mark goes
    r.feeds.push(a.clone());
    assert_eq!(rss.set_rules(vec![r.clone()]).unwrap()[0].feeds, [a]);
    assert_eq!(rss.plan(10).len(), 1);
    // an empty list is still "every feed"
    r.feeds.clear();
    rss.set_rules(vec![r]).unwrap();
    assert_eq!(rss.plan(10).len(), 1);
}

#[test]
fn a_rule_that_is_off_may_hold_an_expression_unknown_here() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let mut r = rule("show(?!.*cam)", "");
    r.use_regex = true;
    assert!(rss.set_rules(vec![r.clone()]).is_err());
    r.enabled = false;
    assert!(rss.set_rules(vec![r, rule("x", "")]).is_ok());
}

#[test]
fn failed_adds_are_tried_for_as_long_as_the_item_is_there() {
    assert_eq!(
        (1..9).map(|n| retry_wait_secs(n) / 60).collect::<Vec<_>>(),
        [1, 4, 16, 64, 256, 360, 360, 360]
    );
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/a", None).unwrap();
    let one = vec![item("A", "https://e/a?id=1", "1", Some(1))];
    rss.merge(&a, feed_of(one), 10);
    rss.set_rules(vec![rule("", "")]).unwrap();
    let id = rss.plan(10)[0].item_id.clone();
    for _ in 0..20 {
        rss.mark_failed(&id, 1000);
    }
    assert!(rss.plan(1000 + RETRY_CAP_SECS - 1).is_empty());
    assert_eq!(rss.plan(1000 + RETRY_CAP_SECS).len(), 1);
    rss.give_up(&id);
    assert!(rss.plan(u64::MAX).is_empty(), "no torrent behind its link");
}

#[test]
fn a_magnet_names_its_hash() {
    let v1 = "0123456789abcdef0123456789abcdef01234567";
    let hex = format!(" magnet:?dn=A&xt=urn:btih:{} ", v1.to_uppercase());
    assert_eq!(link_hash(&hex).as_deref(), Some(v1));
    let old = "magnet:?xt=urn:btih:AERUKZ4JVPG66AJDIVTYTK6N54ASGRLH";
    assert_eq!(link_hash(old).as_deref(), Some(v1));
    let v2 = "ab".repeat(32);
    let hybrid = format!("magnet:?xt=urn:btmh:1220{v2}&xt.1=urn:btih:{v1}");
    assert_eq!(link_hash(&hybrid).as_deref(), Some(v1), "v1 first");
    assert_eq!(link_hash(&format!("magnet:?xt=urn:btmh:1220{v2}")), Some(v2));
    for none in ["https://e.org/a.torrent", "magnet:?dn=A", "magnet:?xt=urn:btih:abc", "", "ёж"] {
        assert_eq!(link_hash(none), None, "{none}");
    }
}

#[test]
fn a_torrent_is_known_whatever_feed_names_it() {
    let magnet = format!("magnet:?xt=urn:btih:{}&dn=x", HASH.to_uppercase());
    let key = torrent_key("x", &magnet).unwrap();
    assert_eq!(key, format!("btih:{HASH}"));
    // the same hash in base32
    let old = "magnet:?dn=y&xt=urn:btih:AERUKZ4JVPG66AJDIVTYTK6N54ASGRLH";
    assert_eq!(torrent_key("y", old).as_ref(), Some(&key));
    let with = |pass: &str| format!("https://e.org/dl.php?id=7&passkey={pass}");
    assert_eq!(torrent_key("A", &with("1")), torrent_key("A", &with("2")));
    assert_ne!(
        torrent_key("Build 1", "https://e.org/latest.torrent"),
        torrent_key("Build 2", "https://e.org/latest.torrent"),
        "a new release at the old address"
    );
    assert_eq!(torrent_key("A", "magnet:?dn=A"), None);

    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let url = "https://example.org/a";
    let a = rss.add_feed(url, None).unwrap();
    let b = rss.add_feed("https://example.org/b", None).unwrap();
    let items = || {
        vec![
            item("A", &magnet, "1", Some(1)),
            item("B", &with("1"), "2", Some(2)),
        ]
    };
    rss.merge(&a, feed_of(items()), 10);
    rss.merge(&b, feed_of(vec![item("A again", old, "9", Some(3))]), 10);
    rss.set_rules(vec![rule("", "")]).unwrap();
    let plan = rss.plan(10);
    let titles: Vec<&str> = plan.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["A", "B"], "in two feeds: once");
    for p in &plan {
        rss.mark_downloaded(&p.item_id, None);
    }
    assert!(rss.plan(10).is_empty());
    // the feed is removed and comes back, as another one with other ids
    rss.remove_feed(&a).unwrap();
    let a = rss.add_feed(url, None).unwrap();
    rss.merge(&a, feed_of(items()), 20);
    assert!(rss.plan(20).is_empty());
    assert!(rss.items(Some(&a)).iter().all(|i| i.downloaded && i.read));
    // another address of the same feed: the articles and the memory stay
    rss.set_feed_url(&a, "https://example.org/a?passkey=2").unwrap();
    assert!(rss.set_feed_url(&a, "https://example.org/b").is_err());
    assert!(rss.set_feed_url(&a, "example").is_err());
    let f = rss.feeds().remove(1);
    assert_eq!((f.id.as_str(), f.items, f.last_unix), (a.as_str(), 2, None));
}

#[test]
fn an_old_file_keeps_its_memory_and_learns_the_torrents() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("rss.json");
    let text = format!(
        r#"{{"feeds": [{{"id": "f", "url": "https://example.org/a", "enabled": true}}],
            "items": [{{"id": "i1", "feed_id": "f", "title": "A", "seen_unix": 1,
                        "link": "magnet:?xt=urn:btih:{HASH}"}}],
            "rules": [], "downloaded": ["i1", "gone"]}}"#
    );
    std::fs::write(&file, text).unwrap();
    let rss = Rss::load(dir.path());
    {
        let d = rss.data.lock();
        assert_eq!(d.downloaded, ["i1", "gone"]);
        assert_eq!(d.taken, [format!("btih:{HASH}")]);
    }
    assert!(rss.items(None)[0].downloaded);
}

#[test]
fn what_is_still_in_a_feed_is_never_forgotten() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/a", None).unwrap();
    let mut o = rss.options();
    o.max_articles = 10;
    rss.set_options(o).unwrap();
    let items = || {
        (0..10)
            .map(|n| item(&format!("n{n}"), &format!("https://e/{n}"), "", Some(n)))
            .collect()
    };
    rss.merge(&a, feed_of(items()), 10);
    rss.set_rules(vec![rule("", "")]).unwrap();
    let ids: Vec<String> = rss.plan(10).into_iter().map(|p| p.item_id).collect();
    {
        let mut d = rss.data.lock();
        d.downloaded = ids;
        let old = (0..MAX_REMEMBERED + 3).map(|n| format!("old{n}"));
        d.downloaded.extend(old);
    }
    rss.merge(&a, feed_of(items()), 20);
    let d = rss.data.lock();
    assert_eq!(d.downloaded.len(), MAX_REMEMBERED);
    assert!(!d.downloaded.contains(&"old12".to_owned()), "the oldest go");
    drop(d);
    assert!(rss.plan(20).is_empty());
}

#[test]
fn a_feed_longer_than_the_limit_settles() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let a = rss.add_feed("https://example.org/a", None).unwrap();
    let mut o = rss.options();
    o.max_articles = 3;
    rss.set_options(o).unwrap();
    for dated in [true, false] {
        // newest first, as feeds are written
        let list = |from: u64| {
            let date = |n: u64| dated.then_some(n);
            (0..5u64)
                .map(|i| from - i)
                .map(|n| item(&format!("{dated} {n}"), &format!("https://e/{n}"), "", date(n)))
                .collect::<Vec<_>>()
        };
        let b = rss
            .add_feed(&format!("https://example.org/{dated}"), None)
            .unwrap();
        assert_eq!(rss.merge(&b, feed_of(list(10)), 100), 3);
        assert_eq!(rss.merge(&b, feed_of(list(10)), 200), 0, "dated: {dated}");
        assert_eq!(rss.merge(&b, feed_of(list(11)), 300), 1);
        let titles: Vec<String> = rss.items(Some(&b)).into_iter().map(|i| i.title).collect();
        let want = [11, 10, 9].map(|n| format!("{dated} {n}"));
        assert_eq!(titles, want);
    }
    assert!(rss.items(Some(&a)).is_empty());
}

#[test]
fn a_rule_adds_into_its_own_folder_and_category() {
    use bolttorrent_core::Category;
    let mut s = EngineSettings::default();
    s.adding.auto_tmm = true;
    s.categories = vec![Category::new("TV", Some("D:\\TV".into()))];
    let p = Planned {
        item_id: String::new(),
        title: String::new(),
        link: "magnet:?xt=urn:btih:01".into(),
        rule: String::new(),
        rule_id: String::new(),
        folder: Some("E:\\Own".into()),
        category: Some("TV".into()),
        paused: false,
        tags: Vec::new(),
        layout: None,
        episodes: Vec::new(),
        when: 0,
        page_link: false,
    };
    let r = request(&p, &s, "C:\\dl").unwrap();
    assert_eq!(r.folder, PathBuf::from("E:\\Own"));
    assert_eq!(r.opts.auto_tmm, Some(false), "it wins over automatic mode");
    assert_eq!(r.opts.category.as_deref(), Some("TV"));
    let p = Planned { folder: None, ..p };
    let r = request(&p, &s, "C:\\dl").unwrap();
    assert_eq!((r.folder, r.opts.auto_tmm), ("D:\\TV".into(), None));
    let p = Planned {
        category: Some("Gone".into()),
        ..p
    };
    let r = request(&p, &s, "C:\\dl").unwrap();
    assert_eq!((r.folder, r.opts.category), ("C:\\dl".into(), None));
    assert!(request(&Planned { link: "x".into(), ..p }, &s, "C:\\dl").is_none());
}

#[tokio::test]
async fn a_slow_add_does_not_hold_up_the_others() {
    let plan = |n: usize| Planned {
        item_id: n.to_string(),
        title: String::new(),
        link: String::new(),
        rule: String::new(),
        rule_id: String::new(),
        folder: None,
        category: None,
        paused: false,
        tags: Vec::new(),
        layout: None,
        episodes: Vec::new(),
        when: 0,
        page_link: false,
    };
    let (started, ended) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(0)));
    let (s, e) = (started.clone(), ended.clone());
    // the first two are magnets nobody has: they end after everything else
    let (release, wait) = watch::channel(false);
    let quick = Duration::from_millis(50);
    add_each((0..10).map(plan).collect(), quick, move |p| {
        let (s, e) = (s.clone(), e.clone());
        let (release, mut wait) = (release.clone(), wait.clone());
        async move {
            s.lock().push(p.item_id.clone());
            if p.item_id == "0" || p.item_id == "1" {
                let _ = wait.wait_for(|go| *go).await;
            } else if p.item_id == "9" {
                release.send_replace(true);
            }
            *e.lock() += 1;
        }
    })
    .await;
    let order = started.lock().clone();
    assert_eq!(order, (0..10).map(|n| n.to_string()).collect::<Vec<_>>());
    assert_eq!(*ended.lock(), 10);
}

#[tokio::test]
async fn a_refresh_that_panics_still_marks_its_feed() {
    let dir = tempfile::tempdir().unwrap();
    let rss = Rss::load(dir.path());
    let bad = rss.add_feed("https://example.org/bad", None).unwrap();
    let good = rss.add_feed("https://example.org/good", None).unwrap();
    let bad2 = bad.clone();
    let results = refresh_each(&rss, vec![bad.clone(), good.clone()], move |id| {
        let panics = id == bad2;
        async move {
            if panics {
                panic!("broken feed");
            }
            Ok(3)
        }
    })
    .await;
    assert!(results[0].is_err());
    assert_eq!(*results[1].as_ref().unwrap(), 3);
    let feeds = rss.feeds();
    let marked = feeds.iter().find(|f| f.id == bad).unwrap();
    assert!(marked.error.as_deref().unwrap().contains("Internal error"));
    assert!(marked.last_unix.is_some());
    assert!(
        !rss.due(30, now_unix()).contains(&bad),
        "it waits its turn instead of being fetched again at once"
    );
}

#[test]
fn links_become_sources() {
    assert!(matches!(
        source_of(" magnet:?xt=1"),
        Some(Source::Magnet(_))
    ));
    assert!(matches!(
        source_of("HTTPS://e/x.torrent"),
        Some(Source::Url(_))
    ));
    assert!(source_of("C:\\x.torrent").is_none());
    assert_eq!(
        host("https://user:pw@tracker.org:8080/rss?passkey=1"),
        "tracker.org:8080"
    );
}
