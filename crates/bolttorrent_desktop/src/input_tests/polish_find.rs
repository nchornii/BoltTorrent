//! Search and RSS as they are used: from the keyboard, with a result that is in the list already,
//! with a source that answers late or not at all.

use gpui_kit::TestAppContext;

use super::{Win, open};
use crate::prefs::Look;

/// Lets the demo's sources answer (they take up to two seconds of real time) until `id` is drawn.
fn until_drawn(w: &mut Win, id: &'static str) {
    use std::time::Duration;
    for _ in 0..120 {
        // The window asks a running search again on the test's clock, the demo answers on the real one.
        w.cx.executor().advance_clock(Duration::from_millis(400));
        w.frames(1);
        if w.drawn(id) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{id} never came");
}

/// «Искать … в интернете» of the list: Search opens with the words and looks for them at once,
/// the first time it is opened and when it is open already.
#[gpui_kit::test]
fn words_from_elsewhere_are_searched_at_once(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.search_for("  ubuntu ".into(), cx));
    // The demo has one result kept from last time: more than that is this search's.
    until_drawn(&mut w, "sx-r-4");
    let b = w.find(&["Name of a release, such as ubuntu 24.04"]);
    assert_eq!(b.value(&mut w.cx), "ubuntu");
    assert!(w.read(|m| m.search_open && m.search_words.is_none()));
    w.update_model(|m, cx| m.search_for("netinst".into(), cx));
    w.frames(2);
    assert_eq!(b.value(&mut w.cx), "netinst");
    until_drawn(&mut w, "sx-r-1");
    // Nothing named: it only opens.
    w.update_model(|m, cx| m.open_search(false, cx));
    w.update_model(|m, cx| m.search_for(" ".into(), cx));
    assert!(w.read(|m| m.search_open && m.search_words.is_none()));
}

/// `views::have`: an offer is known by its hash, by the link it was added from, or by its name and
/// its size together; never by the name alone, and never against a hash that says otherwise.
#[gpui_kit::test]
fn an_offer_that_is_in_the_list_is_known(cx: &mut TestAppContext) {
    use crate::{
        api::Source,
        views::have::{self, Have, Offer},
    };
    let mut w = open(cx, Look::Tablo);
    let (hash, name, size) = w.read(|m| {
        let t = m.snap.as_ref().and_then(|s| s.torrents.first()).expect("the demo has torrents");
        (t.info_hash.clone(), t.original_name.clone(), t.total_bytes)
    });
    let found = |w: &mut Win, o: Offer| {
        w.read(|m| {
            let mut h = Have::default();
            h.follow(m);
            h.find(o, m).map(|t| t.info_hash.clone())
        })
    };
    let me = Some(hash.clone());
    let upper = hash.to_uppercase();
    let magnet = format!("magnet:?dn=x&xt=urn:btih:{upper}");
    assert_eq!(found(&mut w, Offer { hash: Some(&upper), ..Default::default() }), me);
    assert_eq!(found(&mut w, Offer { link: &magnet, title: "Another name", ..Default::default() }), me);
    // Its name as a site writes it, and a size rounded by the feed.
    let dotted = format!("{}.torrent", name.replace(' ', "."));
    let near = Some(size + size / 100);
    let url = "https://example.org/dl/7.torrent";
    assert_eq!(found(&mut w, Offer { link: url, title: &dotted, size: near, ..Default::default() }), me);
    for (title, size) in [
        (dotted.as_str(), None),
        (dotted.as_str(), Some(size * 2)),
        ("Something else", Some(size)),
    ] {
        let o = Offer { link: url, title, size, ..Default::default() };
        assert_eq!(found(&mut w, o), None, "{title}, {size:?}");
    }
    let other = format!("magnet:?xt=urn:btih:{}", "ab".repeat(20));
    let o = Offer { link: &other, title: &name, size: Some(size), ..Default::default() };
    assert_eq!(found(&mut w, o), None, "the hash says it is another torrent");
    // Added from the link in this run: known by it.
    let h = hash.clone();
    w.update_model(move |m, _| have::added(m, &Source::Url(format!(" {url} ")), &h));
    assert_eq!(found(&mut w, Offer { link: url, title: "Something else", ..Default::default() }), me);
}

/// Search open in the whole window with the results of `q`, the row `last` among them.
fn searched(cx: &mut TestAppContext, q: &str, last: &'static str) -> Win {
    let mut w = open(cx, Look::Tablo);
    let q = q.to_owned();
    w.update_model(|m, cx| m.search_for(q, cx));
    until_drawn(&mut w, last);
    // All of them: the last source is done.
    for _ in 0..40 {
        w.cx.executor().advance_clock(std::time::Duration::from_millis(400));
        w.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    w
}

fn in_box(w: &mut Win) -> bool {
    let b = w.find(&["Name of a release, such as ubuntu 24.04"]);
    b.focused(&mut w.cx)
}

/// From the box into the results and back, Enter downloads, Cancel gives the results back.
#[gpui_kit::test]
fn the_results_are_walked_with_the_keys(cx: &mut TestAppContext) {
    let mut w = searched(cx, "ubuntu", "sx-r-2");
    assert!(in_box(&mut w));
    w.keys("down");
    assert!(!in_box(&mut w), "the results have the keys");
    w.keys("down down up up");
    assert!(!in_box(&mut w));
    w.keys("up");
    assert!(in_box(&mut w), "up from the first row");
    w.keys("down enter");
    assert!(w.read(|m| m.gate.is_some() && m.search_open), "the add dialog opens over the results");
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.gate.is_none() && m.search_open), "Cancel gives the results back");
    assert!(w.drawn("sx-r-0"));
    // The menu of the row from the keyboard; Esc closes it alone.
    // The second one is in the demo's list, the third is not.
    w.keys("down down");
    assert!(!in_box(&mut w), "the rows have the keys back");
    w.keys("shift-f10");
    w.frames(3);
    assert!(w.drawn("popup"));
    assert!(w.drawn("sx-m-get") && w.drawn("sx-m-now"));
    w.keys("escape");
    w.frames(2);
    assert!(!w.drawn("popup") && w.read(|m| m.search_open));
    // A letter starts the next query; Ctrl+F goes back to it.
    w.keys("d");
    let b = w.find(&["Name of a release, such as ubuntu 24.04"]);
    assert_eq!(b.value(&mut w.cx), "d");
    assert!(in_box(&mut w));
}

/// Without the add dialog (Ctrl+Enter) the results stay, and the row says it is on its way.
#[gpui_kit::test]
fn a_result_taken_at_once_is_in_the_list(cx: &mut TestAppContext) {
    let mut w = searched(cx, "ubuntu", "sx-r-2");
    let before = w.read(|m| m.snap.as_ref().map_or(0, |s| s.torrents.len()));
    w.keys("down ctrl-enter");
    w.tick_until("the torrent is added", |w| {
        w.read(|m| m.snap.as_ref().map_or(0, |s| s.torrents.len()) > before)
    });
    w.frames(2);
    assert!(w.read(|m| m.search_open && m.gate.is_none()));
    assert!(w.read(|m| !m.added_links.is_empty()), "known by its link");
    // Enter on it now shows it in the list instead of adding it again.
    w.keys("enter");
    w.frames(2);
    let (open, picked) = w.read(|m| (m.search_open, m.selected.get(m.mode).clone()));
    assert!(!open, "the window gives way to the list");
    let hash = w.read(|m| m.added_links.values().next().cloned());
    assert_eq!(picked.map(|h| h.to_ascii_lowercase()), hash);
}

/// What is in the list says so, and a press shows it there.
#[gpui_kit::test]
fn a_result_in_the_list_shows_the_torrent(cx: &mut TestAppContext) {
    let mut w = searched(cx, "sintel", "sx-r-1");
    let hash = w.read(|m| {
        let all = &m.snap.as_ref().unwrap().torrents;
        all.iter().find(|t| t.original_name == "Sintel 4K").map(|t| t.info_hash.clone())
    });
    // One of the two is the list's own.
    for i in 0..2 {
        w.click_at(format!("sx-dl-{i}").leak());
        w.frames(2);
        if w.read(|m| !m.search_open) {
            assert_eq!(w.read(|m| m.selected.get(m.mode).clone()), hash);
            return;
        }
        w.keys("escape");
        w.frames(2);
    }
    panic!("no result showed the torrent of the list");
}

/// RSS open in the whole window.
fn feeds(cx: &mut TestAppContext) -> Win {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_rss(true, cx));
    until_drawn(&mut w, "rss-it-2");
    w
}

/// The right button on what is drawn as `at`.
fn right(w: &mut Win, at: &'static str) {
    let c = w.cx.debug_bounds(at).unwrap_or_else(|| panic!("{at} is drawn")).center();
    w.cx.simulate_mouse_move(c, None, gpui_kit::Modifiers::none());
    w.cx.simulate_mouse_down(c, gpui_kit::MouseButton::Right, gpui_kit::Modifiers::none());
    w.cx.simulate_mouse_up(c, gpui_kit::MouseButton::Right, gpui_kit::Modifiers::none());
    w.frames(3);
}

/// Ctrl+F looks for a part of a title, ↓ walks what is left, Enter opens the add dialog over the
/// feeds and Esc gives them back.
#[gpui_kit::test]
fn the_articles_are_found_and_walked_with_the_keys(cx: &mut TestAppContext) {
    let mut w = feeds(cx);
    // The articles have the keys as soon as the window is open.
    w.keys("down shift-f10");
    w.frames(3);
    assert!(w.drawn("rss-m-get"));
    w.keys("escape ctrl-f");
    w.type_text("movie s01e03");
    w.frames(2);
    assert!(w.drawn("rss-it-1") && !w.drawn("rss-it-2"), "two items have these words");
    w.keys("down enter");
    w.frames(2);
    assert!(w.read(|m| m.gate.is_some() && m.rss_open));
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.gate.is_none() && m.rss_open), "the feeds are still there");
    w.keys("shift-f10");
    w.frames(3);
    assert!(w.drawn("rss-m-get-now"));
    w.keys("escape");
    assert!(w.read(|m| m.rss_open));
}

/// What was under a feed all the time is in its menu: renaming with the keys, not checking it,
/// its address, removing it after a question.
#[gpui_kit::test]
fn a_feed_has_a_menu(cx: &mut TestAppContext) {
    let mut w = feeds(cx);
    // A folder first, then its feed: the demo's order.
    right(&mut w, "rss-f-0");
    for id in ["rss-m-now", "rss-m-ren", "rss-m-url", "rss-m-on", "rss-m-del"] {
        assert!(w.drawn(id), "{id}");
    }
    w.click_at("rss-m-url");
    w.frames(2);
    let b = w.box_in_focus().expect("the address is in a box");
    assert!(b.value(&mut w.cx).starts_with("https://distrowatch.com"));
    w.keys("escape");
    assert!(w.read(|m| m.rss_open), "Esc gives up the address, not the window");
    right(&mut w, "rss-f-0");
    w.click_at("rss-m-del");
    w.frames(2);
    assert!(w.drawn("rss-ask-remove"));
}

/// The box for a new feed takes the copied address of one, and nothing else that was copied.
#[gpui_kit::test]
fn a_copied_feed_address_is_in_the_box(cx: &mut TestAppContext) {
    let mut w = feeds(cx);
    for (copied, inside) in [
        ("https://example.org/new.rss", "https://example.org/new.rss"),
        ("https://example.org/a-page", ""),
        ("my password", ""),
    ] {
        w.clip(copied);
        w.click_at("rss-add-open");
        w.frames(2);
        let b = w.box_in_focus().expect("the box has the caret");
        assert_eq!(b.value(&mut w.cx), inside, "{copied}");
        w.keys("escape");
        w.frames(2);
        assert!(w.drawn("rss-add-open") && w.read(|m| m.rss_open));
    }
}

/// The demo's rules as its engine has them.
fn kept(w: &mut Win) -> Vec<crate::api::RssRule> {
    let b = w.read(|m| m.backend());
    futures::executor::block_on(b.rss_rules()).unwrap()
}

/// Opens «Качать новые серии» for the first item whose title holds `words`.
fn like(w: &mut Win, words: &str) {
    w.keys("ctrl-f");
    w.type_text(words);
    w.frames(2);
    right(w, "rss-it-0");
    w.click_at("rss-m-like");
    w.frames(2);
    // What fits is asked for a moment after.
    w.cx.executor().advance_clock(std::time::Duration::from_millis(400));
    w.frames(3);
}

/// One press makes the rule: the series, from this episode on, in this size, from this feed; what
/// it takes now is shown, and the rule downloads each episode once.
#[gpui_kit::test]
fn more_like_this_makes_a_rule_by_one_press(cx: &mut TestAppContext) {
    let mut w = feeds(cx);
    let before = kept(&mut w).len();
    like(&mut w, "paper s02e06");
    assert!(w.drawn("rl-chip-0") && w.drawn("rr-fit-0"), "the parts, and what fits");
    assert!(!w.drawn("rl-known"), "no rule takes it yet");
    assert_eq!(kept(&mut w).len(), before, "nothing is kept before the press");
    w.click_at("rr-save");
    w.frames(3);
    let rules = kept(&mut w);
    let r = rules.last().unwrap();
    assert_eq!(rules.len(), before + 1);
    assert_eq!((r.name.as_str(), r.episode_filter.as_str()), ("Paper Boats", "2x6-;"));
    assert_eq!(r.must_contain, "\"Paper Boats\" 1080p");
    assert!(r.enabled && r.smart_filter && r.feeds == ["f3"]);
    assert!(w.drawn("rss-it-0"), "the items are back");
    // The same item now says which rule takes it.
    like(&mut w, "paper s02e06");
    assert!(w.drawn("rl-known"));
}

/// A chip switched off lets the other quality in; «Отмена» keeps nothing and can be undone.
#[gpui_kit::test]
fn the_parts_of_a_title_are_switched(cx: &mut TestAppContext) {
    let mut w = feeds(cx);
    let before = kept(&mut w).len();
    like(&mut w, "paper s02e05 720p");
    assert!(w.drawn("rr-fit-0") && !w.drawn("rr-fit-1"), "720p alone");
    w.click_at("rl-chip-0");
    w.cx.executor().advance_clock(std::time::Duration::from_millis(400));
    w.frames(3);
    assert!(w.drawn("rr-fit-1"), "any size: the next episode fits too");
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.rss_open), "Esc leaves the page, not the window");
    assert!(w.drawn("rss-it-0") && !w.drawn("rl-chip-0"));
    assert_eq!(kept(&mut w).len(), before);
    assert!(w.read(|m| m.toasts.iter().any(|t| t.action.is_some())), "«Вернуть»");
}

/// The rules' list: the switch acts at once, a rule opens as a page, one without words from every
/// feed is not kept, a removed one comes back in its place.
#[gpui_kit::test]
fn rules_are_switched_written_and_removed(cx: &mut TestAppContext) {
    let mut w = feeds(cx);
    w.click_at("rss-tab-rules");
    w.frames(2);
    w.click_at("rr-on-0");
    w.frames(2);
    assert!(!kept(&mut w)[0].enabled && !w.drawn("rr-save"), "only switched, not opened");
    w.click_at("rr-item-1");
    w.frames(3);
    assert!(w.drawn("rr-from"), "«Начиная с» is read from 1x1-;");
    w.keys("escape");
    w.frames(2);
    // A new one: a name alone is not enough while it reads every feed.
    w.click_at("rr-add");
    w.frames(2);
    w.type_text("Everything");
    w.click_at("rr-save");
    w.frames(2);
    assert_eq!(kept(&mut w).len(), 2, "it would download everything from every feed");
    assert!(w.drawn("rr-save"), "the page stays with the reason");
    w.keys("escape");
    w.frames(2);
    let first = kept(&mut w)[0].clone();
    right(&mut w, "rr-item-0");
    w.click_at("rr-m-del");
    w.frames(3);
    assert_eq!(kept(&mut w).len(), 1);
    let back = w.read(|m| m.toasts.iter().rev().find_map(|t| t.action.clone())).expect("«Вернуть»");
    w.update_model(|m, cx| (back.run)(m, cx));
    w.frames(3);
    let rules = kept(&mut w);
    assert_eq!((rules.len(), rules[0].id.as_str()), (2, first.id.as_str()));
}

/// From a search result: by the feed that has the series, or by the search itself, whose feed is
/// made only when the rule is kept.
#[gpui_kit::test]
fn a_search_result_is_followed(cx: &mut TestAppContext) {
    let mut w = searched(cx, "s01e04 lighthouse", "sx-r-0");
    let b = w.read(|m| m.backend());
    let feeds = |b: &std::sync::Arc<dyn crate::api::Backend>| futures::executor::block_on(b.rss_feeds()).unwrap();
    let before = feeds(&b).len();
    right(&mut w, "sx-r-0");
    w.click_at("sx-m-follow");
    w.frames(4);
    assert!(w.read(|m| m.rss_open && !m.search_open));
    until_drawn(&mut w, "rr-fit-0");
    // Left: nothing was made, and the results are back.
    w.keys("escape");
    w.frames(3);
    assert!(w.read(|m| m.search_open && !m.rss_open));
    assert_eq!(feeds(&b).len(), before);
    right(&mut w, "sx-r-0");
    w.click_at("sx-m-follow");
    w.frames(4);
    until_drawn(&mut w, "rr-fit-0");
    w.click_at("rr-save");
    w.tick_until("the rule is kept", |w| kept(w).len() == 3);
    let all = feeds(&b);
    let made = all.iter().find(|f| f.url.contains("q=The+Lighthouse")).expect("the search is a feed");
    assert_eq!(kept(&mut w)[2].feeds, std::slice::from_ref(&made.id));
    w.frames(3);
    assert!(w.read(|m| m.search_open), "one stays in the results");
}

/// «Где искать»: everything that is asked in one list, a press turns it; the Archive steps back for
/// the others and comes when they are off, unless it was switched by hand.
#[gpui_kit::test]
fn every_source_has_a_switch_in_one_window(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_search(true, cx));
    until_drawn(&mut w, "sx-where");
    w.click_at("sx-where");
    w.frames(3);
    for id in ["src-archive", "src-p-0", "src-i-0", "src-add", "src-indexers"] {
        assert!(w.drawn(id), "{id}");
    }
    let b = w.read(|m| m.backend());
    let archive = || futures::executor::block_on(b.search_plugins(false)).unwrap().settings.archive;
    let indexer = || futures::executor::block_on(b.indexers()).unwrap()[0].enabled;
    assert_eq!(archive(), None);
    w.click_at("src-i-0");
    assert!(!indexer());
    w.click_at("src-archive");
    w.frames(2);
    assert_eq!(archive(), Some(true), "the plugins are on: it was off, and is switched on");
    w.click_at("src-i-0");
    assert!(indexer());
    // Adding a site: its ways are in a menu, the box for a link takes the caret.
    w.click_at("src-add");
    w.frames(3);
    assert!(w.drawn("src-m-file") && w.drawn("src-m-list"));
    w.click_at("src-m-link");
    w.frames(3);
    assert!(w.box_in_focus().is_some());
    w.keys("escape escape");
    w.frames(2);
    assert!(w.read(|m| !m.plugins_open && m.search_open), "back in Search");
}

/// From the keyboard alone: an item, its menu, the page, Enter. And a rule that would take
/// everything is not switched on by its switch: it opens and says why.
#[gpui_kit::test]
fn a_rule_from_the_keyboard_and_one_too_wide(cx: &mut TestAppContext) {
    let mut w = feeds(cx);
    w.keys("ctrl-f");
    w.type_text("paper s02e06");
    w.keys("down shift-f10");
    w.frames(3);
    // «Качать новые серии…» is the third line.
    w.keys("down down enter");
    w.frames(3);
    assert!(w.drawn("rl-chip-0"));
    w.keys("enter");
    w.frames(3);
    assert_eq!(kept(&mut w).last().unwrap().name, "Paper Boats");

    let b = w.read(|m| m.backend());
    let mut rules = kept(&mut w);
    rules[0].enabled = false;
    rules[0].must_contain.clear();
    rules[0].feeds.clear();
    futures::executor::block_on(b.rss_set_rules(rules)).unwrap();
    w.update_model(|m, cx| m.open_rss(false, cx));
    w.update_model(|m, cx| m.open_rss(true, cx));
    w.frames(2);
    w.click_at("rss-tab-rules");
    w.frames(2);
    w.click_at("rr-on-0");
    w.frames(3);
    assert!(w.drawn("rr-save") && !kept(&mut w)[0].enabled, "it opens with the reason");
}

/// Every source switched off by hand: the window says so and leads to the switches.
#[gpui_kit::test]
fn with_every_source_off_search_leads_to_them(cx: &mut TestAppContext) {
    let start = crate::model::StartOptions { indexers_none: true, ..Default::default() };
    let mut w = super::open_with(cx, Look::Tablo, crate::api::demo::Scenario::Normal, Default::default(), start);
    let b = w.read(|m| m.backend());
    let s = crate::api::PluginSettings { archive: Some(false), ..Default::default() };
    futures::executor::block_on(b.set_plugin_settings(s)).unwrap();
    w.update_model(|m, cx| m.open_search(true, cx));
    until_drawn(&mut w, "sx-start-none");
    w.click_at("sx-start-on");
    w.frames(3);
    w.click_at("src-archive");
    w.keys("escape");
    w.frames(3);
    assert!(w.drawn("sx-start-archive"), "switched on, it can be searched at once");
}
