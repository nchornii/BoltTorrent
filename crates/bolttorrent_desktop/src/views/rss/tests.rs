use crate::i18n::Lang;
use super::*;
use super::text::{WEB_MAX, base36};
use super::parts::pattern_error;

fn rule(name: &str, must: &str, not: &str) -> RssRule {
    RssRule {
        // Rules made in one millisecond share a time-based id: name them instead.
        id: format!("r-{name}"),
        name: name.into(),
        must_contain: must.into(),
        must_not_contain: not.into(),
        ..new_rule(None)
    }
}

#[test]
fn regex_patterns_are_checked_only_between_slashes() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    assert_eq!(pattern_error("fedora workstation"), None);
    assert_eq!(pattern_error("/fedora \\d+/"), None);
    assert_eq!(pattern_error("/"), None);
    let e = pattern_error("/fedora (/").unwrap();
    assert!(e.starts_with("This /regex/ has an error: "), "{e}");
    assert!(e.ends_with("Fix it or use plain words."), "{e}");
}

#[test]
fn why_a_source_did_not_answer_is_short_and_in_the_readers_words() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::Ru);
    assert_eq!(source_error("could not connect to the server (error sending request)"), "нет связи с сервером");
    for e in [
        "the indexer did not answer in time",
        "the server answered 503 Service Unavailable",
        "didn't finish in 90 s",
        "Search plugins need Python 3.9 or later, and it isn't installed",
        "Search plugins need Python 3.9 or later; found 3.6.1",
        "could not read the answer",
    ] {
        let said = source_error(e);
        assert!(said.contains(|c| ('а'..='я').contains(&c)), "{e}: {said}");
    }
    crate::i18n::set_lang(Lang::En);
    assert_eq!(source_error("the request failed (x)"), "the request failed");
}

#[test]
fn a_rule_without_feeds_says_so() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    let feeds = [feed("a", "")];
    let mut r = rule("R", "", "");
    r.feeds = vec![bolttorrent_services::NO_FEEDS.into()];
    r.enabled = false;
    assert!(feeds_note(&r, &feeds).unwrap().contains("takes nothing"));
    r.feeds = vec!["gone".into()];
    assert!(feeds_note(&r, &feeds).unwrap().contains("available"));
    r.feeds.push("a".into());
    assert_eq!(feeds_note(&r, &feeds), None);
}

#[test]
fn feed_addresses_and_sources() {
    assert!(is_feed_url("https://distrowatch.com/news/torrents.xml"));
    assert!(is_feed_url("HTTP://x/rss"));
    assert!(!is_feed_url("ftp://x"));
    assert!(!is_feed_url("https://"));
    assert!(!is_feed_url("https://a b"));
    assert_eq!(
        source_of(" magnet:?xt=urn:btih:abc "),
        Some(Source::Magnet("magnet:?xt=urn:btih:abc".into()))
    );
    assert_eq!(
        source_of("https://x/a.torrent"),
        Some(Source::Url("https://x/a.torrent".into()))
    );
    // Outside data: a letter of several bytes at the seventh place, other programs'
    // schemes, files.
    for bad in ["раздача", "magnetё", "", "file:///c:/x.exe", "ms-settings:x", "c:\\x"] {
        assert_eq!(source_of(bad), None, "{bad}");
    }
    assert!(is_web("HTTPS://x.org/a?b=c#d") && is_web("http://127.0.0.1:9117/dl/1"));
    for bad in [
        "file://server/share/x.lnk",
        "\\\\server\\share",
        "calculator:",
        "javascript:alert(1)",
        "https://",
        "https://x /y",
        "https://x\" --run",
        "httpsё",
    ] {
        assert!(!is_web(bad), "{bad}");
    }
}

/// Letters that show nothing or turn the text round would let an address read as another
/// one: "https://good.org\u{202e}gro.live" shows as good.org…; such an address is no page.
#[test]
fn hidden_letters_and_endless_addresses_are_not_pages() {
    for c in [
        '\u{200b}', '\u{200d}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202e}', '\u{2066}',
        '\u{2069}', '\u{feff}', '\u{ad}', '\u{61c}', '\u{2060}',
    ] {
        let url = format!("https://good.org/{c}x");
        assert!(!is_web(&url), "{:x}", c as u32);
        assert_eq!(source_of(&url), None);
    }
    let long = format!("https://x.org/{}", "a".repeat(WEB_MAX));
    assert!(!is_web(&long));
    let fits = format!("https://x.org/{}", "a".repeat(WEB_MAX - "https://x.org/".len()));
    assert!(is_web(&fits));
    // Letters of other languages stay: they are part of many addresses.
    assert!(is_web("https://ru.wikipedia.org/wiki/Торрент"));
}

/// A feed removed, or added back, while its rule has unsaved edits: the rule follows the
/// feed (by its address while it is away) and the edits stay the only difference.
#[test]
fn rules_follow_their_feeds() {
    let old = [feed("a", ""), feed("b", "")];
    let mut rules = vec![RssRule {
        id: "r".into(),
        feeds: vec!["a".into(), "b".into(), "https://x/new".into()],
        ..Default::default()
    }];
    let mut new = vec![feed("b", ""), feed("c", "")];
    new[1].url = "https://x/new".into();
    follow_feeds(&mut rules, &old, &new);
    assert_eq!(rules[0].feeds, ["https://x/a", "b", "c"]);
    // Added back it has another id.
    let mut again = feed("a2", "");
    again.url = "https://x/a".into();
    let list = [new[0].clone(), new[1].clone(), again];
    follow_feeds(&mut rules, &new, &list);
    assert_eq!(rules[0].feeds, ["a2", "b", "c"]);
}

fn feed(id: &str, folder: &str) -> RssFeed {
    RssFeed {
        id: id.into(),
        url: format!("https://x/{id}"),
        name: id.into(),
        enabled: true,
        last_unix: None,
        error: None,
        items: 0,
        folder: folder.into(),
        unread: 0,
        fails: 0,
    }
}

/// Audit 15: while «Вернуть» is offered the list is drawn as the engine will make it.
#[test]
fn a_folder_being_removed_gives_its_feeds_to_its_parent() {
    let folders = vec!["TV".to_owned(), "TV\\Shows".to_owned(), "TV\\Shows\\Old".to_owned()];
    let feeds = vec![feed("a", "TV\\Shows"), feed("b", "TV\\Shows\\Old"), feed("c", "TV")];
    let (f, d) = without_folder(&folders, &feeds, "TV\\Shows");
    assert_eq!(f, ["TV", "TV\\Old"]);
    let at: Vec<&str> = d.iter().map(|x| x.folder.as_str()).collect();
    assert_eq!(at, ["TV", "TV\\Old", "TV"]);
    let (f, d) = without_folder(&folders, &feeds, "TV");
    assert_eq!(f, ["Shows", "Shows\\Old"]);
    let at: Vec<&str> = d.iter().map(|x| x.folder.as_str()).collect();
    assert_eq!(at, ["Shows", "Shows\\Old", ""]);
}

#[test]
fn the_feed_list_is_a_tree() {
    let folders = vec!["TV".to_owned(), "TV\\Shows".to_owned(), "Films".to_owned()];
    let feeds = vec![
        feed("a", ""),
        feed("b", "TV\\Shows"),
        feed("c", "Films"),
        feed("d", "TV"),
        feed("e", "Gone"),
    ];
    let t = tree(&folders, &feeds);
    let shown: Vec<String> = t
        .iter()
        .map(|e| match e {
            Entry::Folder { path, depth } => format!("{depth}:[{path}]"),
            Entry::Feed { index, depth } => format!("{depth}:{}", feeds[*index].id),
        })
        .collect();
    assert_eq!(
        shown,
        [
            "0:[TV]",
            "1:[TV\\Shows]",
            "2:b",
            "1:d",
            "0:[Films]",
            "1:c",
            "0:a",
            "0:e"
        ]
    );
    assert_eq!(folder_name("TV\\Shows"), "Shows");
    assert!(in_folder("TV\\Shows", "TV") && !in_folder("TVx", "TV"));
}

#[test]
fn clone_and_episode_checks() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(Lang::En);
    let mut a = rule("Show", "show", "");
    a.previously_matched = vec!["1x1".into()];
    let copy = clone_rule(&a, std::slice::from_ref(&a));
    assert_eq!(copy.name, "Show (copy)");
    assert_ne!(copy.id, a.id);
    assert_eq!(copy.previously_matched, a.previously_matched);
    assert!(copy.take_state);
    let again = clone_rule(&a, &[a.clone(), copy.clone()]);
    assert_eq!(again.name, "Show (copy) 2");

    assert!(episode_error("1x2;8-15;").is_none());
    assert!(episode_error("").is_none());
    assert!(episode_error("1x2").is_some());
    assert!(expr_error("(", true).is_some());
    assert!(expr_error("(", false).is_none(), "a plain word");
}

#[test]
fn the_current_interval_is_always_offered() {
    assert_eq!(intervals(30), vec![5, 15, 30, 60, 120, 360, 1440]);
    assert_eq!(intervals(45), vec![5, 15, 30, 45, 60, 120, 360, 1440]);
}

#[test]
fn rule_ids_are_base36_of_the_time() {
    assert_eq!(base36(0), "0");
    assert_eq!(base36(35), "z");
    assert_eq!(base36(36), "10");
    assert!(new_rule(Some("f1")).id.starts_with("r-"));
    assert_eq!(new_rule(Some("f1")).feeds, vec!["f1".to_owned()]);
}
