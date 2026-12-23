use super::*;

fn r(title: &str, size: Option<u64>, seeders: Option<u32>, date: Option<u64>) -> SearchResult {
    SearchResult {
        title: title.into(),
        size,
        seeders,
        leechers: None,
        link: format!("magnet:?dn={title}"),
        indexer: "Jackett".into(),
        pub_unix: date,
        info_url: None,
        plugin: None,
        info_hash: None,
    }
}

#[test]
fn sorts_biggest_first_and_unknown_last() {
    let list = vec![
        r("a", Some(5), None, Some(30)),
        r("b", None, Some(9), Some(10)),
        r("c", Some(7), Some(2), None),
    ];
    let titles = |k, desc| {
        let mut v = vec![0, 1, 2];
        sort(&list, &mut v, k, desc);
        v.into_iter().map(|i| list[i].title.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(titles(SortKey::Seeders, true), ["b", "c", "a"]);
    assert_eq!(titles(SortKey::Size, true), ["c", "a", "b"]);
    assert_eq!(titles(SortKey::Date, true), ["a", "b", "c"]);
    // Turned round: smallest first, and what has no value stays last.
    assert_eq!(titles(SortKey::Seeders, false), ["c", "b", "a"]);
    assert_eq!(titles(SortKey::Size, false), ["a", "c", "b"]);
    assert_eq!(titles(SortKey::Date, false), ["b", "a", "c"]);
}

#[test]
fn zero_seeders_sort_above_unknown() {
    let list = vec![r("x", None, None, None), r("y", None, Some(0), None)];
    for desc in [true, false] {
        let mut v = vec![0, 1];
        sort(&list, &mut v, SortKey::Seeders, desc);
        assert_eq!(v, [1, 0]);
    }
}

/// The search window in a headless window on the demo engine (`rss::ui_tests`).
mod ui {
    use gpui_kit::{ClipboardItem, TestAppContext};

    use super::*;
    use crate::views::rss::ui_tests::{Ui, open};

    fn open_search(cx: &mut TestAppContext) -> (Ui, Entity<SearchView>) {
        let ui = open(cx);
        let view = ui.h.read_with(cx, |h, _| h.search.clone());
        let model = ui.model(cx);
        ui.act(cx, |_, cx| {
            model.update(cx, |m, cx| m.open_search(true, cx))
        });
        assert!(
            view.read_with(cx, |v, _| v.indexers.is_some()),
            "the indexers were read"
        );
        (ui, view)
    }

    #[gpui_kit::test]
    fn a_pasted_query_searches_in_a_new_tab(cx: &mut TestAppContext) {
        let (ui, view) = open_search(cx);
        let before = view.read_with(cx, |v, _| v.tabs.len());
        let q = view
            .read_with(cx, |v, _| v.query.clone())
            .expect("the query box");
        ui.focus(cx, &q);
        cx.write_to_clipboard(ClipboardItem::new_string("debian netinst".into()));
        ui.press(cx, "ctrl-v");
        assert_eq!(
            q.read_with(cx, |s, _| s.value().to_string()),
            "debian netinst"
        );
        assert_eq!(
            ui.pasted_links(cx),
            0,
            "the box took Ctrl+V, not the window"
        );
        ui.press(cx, "enter");
        let (tabs, current, history) = view.read_with(cx, |v, _| {
            (
                v.tabs.iter().map(|t| t.query.clone()).collect::<Vec<_>>(),
                v.current,
                v.history.clone(),
            )
        });
        assert_eq!(tabs.len(), before + 1);
        assert_eq!(
            tabs[current], "debian netinst",
            "the new tab is the open one"
        );
        assert_eq!(history.first().map(String::as_str), Some("debian netinst"));
        // The demo's indexers answer after 900 ms.
        ui.wait_engine(cx, 1100);
        let found = view.read_with(cx, |v, _| v.tabs[v.current].results.len());
        assert!(found > 0, "the indexers' results came into the tab");
    }

    /// Audit 7: searches from last time are on screen, but nothing would answer a new one:
    /// the window says why and offers plugins or an indexer.
    #[gpui_kit::test]
    fn with_nothing_to_search_with_the_window_says_why(cx: &mut TestAppContext) {
        let (ui, view) = open_search(cx);
        let mut vcx = gpui_kit::VisualTestContext::from_window(ui.window, cx);
        assert!(
            vcx.debug_bounds("sx-none").is_none(),
            "the demo has indexers and plugins"
        );
        ui.act(cx, |_, cx| {
            view.update(cx, |v, cx| {
                v.indexers = Some(Vec::new());
                if let Some(pl) = v.plugins.as_mut() {
                    pl.plugins.clear();
                    pl.settings.archive = Some(false);
                }
                v.tabs.push(Tab::new(9, "q".into(), "all".into()));
                v.current = v.tabs.len() - 1;
                cx.notify();
            })
        });
        let mut vcx = gpui_kit::VisualTestContext::from_window(ui.window, cx);
        assert!(vcx.debug_bounds("sx-none").is_some(), "the note says why");
    }

    /// Nothing set up, nothing chosen: the built-in source is named before the first search,
    /// and a name and Enter find something. Typing alone asks nobody.
    #[gpui_kit::test]
    fn a_new_person_can_search_at_once(cx: &mut TestAppContext) {
        let ui = open(cx);
        let model = ui.model(cx);
        let view = ui.h.read_with(cx, |h, _| h.search.clone());
        ui.act(cx, |_, cx| {
            model.update(cx, |m, cx| {
                let o = crate::model::StartOptions { indexers_none: true, ..Default::default() };
                m.apply_start(o, cx);
                m.open_search(true, cx);
            })
        });
        let mut vcx = gpui_kit::VisualTestContext::from_window(ui.window, cx);
        assert!(vcx.debug_bounds("sx-start-archive").is_some());
        let q = view.read_with(cx, |v, _| v.query.clone()).expect("the query box");
        ui.focus(cx, &q);
        ui.typing(cx, "living dead");
        assert!(view.read_with(cx, |v, _| v.tabs.is_empty()), "typing asks nobody");
        ui.press(cx, "enter");
        ui.wait_engine(cx, 1200);
        let (names, busy) = view.read_with(cx, |v, _| {
            let t = &v.tabs[v.current];
            (t.results.iter().map(|r| r.indexer.clone()).collect::<Vec<_>>(), t.busy())
        });
        assert!(!names.is_empty() && names.iter().all(|n| n == ARCHIVE), "{names:?}");
        assert!(!busy);
    }

    /// One source hangs: the others' results are there, and the window says whom it waits for.
    #[gpui_kit::test]
    fn a_slow_source_is_named_while_the_others_show(cx: &mut TestAppContext) {
        let (ui, view) = open_search(cx);
        ui.act(cx, |_, cx| view.update(cx, |v, cx| v.run(Some("ubuntu slow fail".into()), cx)));
        ui.wait_engine(cx, 2000);
        let (n, waiting, asked, errors) = view.read_with(cx, |v, _| {
            let t = &v.tabs[v.current];
            (t.results.len(), t.waiting.clone(), t.asked, t.errors.len())
        });
        assert!(n > 0);
        assert_eq!((waiting.len(), asked, errors), (1, 3, 1), "{waiting:?}");
        ui.act(cx, |_, cx| view.update(cx, |v, cx| v.stop(cx)));
        ui.wait_engine(cx, 100);
        let (left, busy) = view.read_with(cx, |v, _| (v.tabs[v.current].results.len(), v.tabs[v.current].busy()));
        assert_eq!((left, busy), (n, false), "what came stays");
    }

    /// No engine that is on knows the category: the tab says so instead of "Nothing found",
    /// and the Torznab indexers are not asked for everything under that name.
    #[gpui_kit::test]
    fn a_category_nobody_knows_is_said_so(cx: &mut TestAppContext) {
        let (ui, view) = open_search(cx);
        ui.act(cx, |_, cx| {
            view.update(cx, |v, cx| {
                for p in v.plugins.iter_mut().flat_map(|v| &mut v.plugins) {
                    p.categories = vec!["all".into(), "movies".into()];
                }
                v.category = meta::CATEGORIES.iter().position(|c| *c == "pictures").unwrap();
                v.run(Some("debian".into()), cx);
            })
        });
        let tab = |cx: &mut TestAppContext| {
            view.read_with(cx, |v, _| {
                let t = &v.tabs[v.current];
                (t.unasked, t.busy(), t.results.len())
            })
        };
        assert_eq!(tab(cx), (true, false, 0), "nobody was asked");
        let mut vcx = gpui_kit::VisualTestContext::from_window(ui.window, cx);
        assert!(vcx.debug_bounds("sx-unasked").is_some());
        // «Search in everything» asks them all.
        ui.act(cx, |_, cx| {
            view.update(cx, |v, cx| {
                let id = v.tabs[v.current].id;
                v.tabs[v.current].category = "all".into();
                v.again(id, cx);
            })
        });
        assert!(tab(cx).1);
        ui.wait_engine(cx, 1100);
        assert!(tab(cx).2 > 0);
    }

    #[gpui_kit::test]
    fn a_pasted_number_filters_the_open_tab(cx: &mut TestAppContext) {
        let (ui, view) = open_search(cx);
        let q = view
            .read_with(cx, |v, _| v.query.clone())
            .expect("the query box");
        ui.focus(cx, &q);
        ui.typing(cx, "ubuntu");
        ui.press(cx, "enter");
        // The engines answer after a while; the filter row shows once there are results.
        ui.act(cx, |_, cx| {
            view.update(cx, |v, cx| {
                let t = &mut v.tabs[v.current];
                t.filters_open = true;
                t.results
                    .push(r("Ubuntu 24.04", Some(6 << 30), Some(120), None));
                t.results
                    .push(r("Ubuntu 22.04", Some(4 << 30), Some(12), None));
                cx.notify();
            })
        });
        let seeds = view.read_with(cx, |v, _| v.boxes[&FBox::SeedsMin].clone());
        ui.focus(cx, &seeds);
        cx.write_to_clipboard(ClipboardItem::new_string("50".into()));
        ui.press(cx, "ctrl-v");
        let min = view.read_with(cx, |v, _| v.tabs[v.current].filter.min_seeds);
        assert_eq!(min, Some(50));
        ui.typing(cx, "x");
        assert!(
            view.read_with(cx, |v, _| v.bad.contains(&FBox::SeedsMin)),
            "a box that isn't a number is marked"
        );
        ui.wait_engine(cx, 1100);
    }
}

#[test]
fn a_running_search_says_whom_it_waits_for() {
    let _g = crate::i18n::TEST_LOCK.lock();
    crate::i18n::set_lang(crate::i18n::Lang::En);
    let w = |names: &[&str], asked| {
        waiting_text(&names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>(), asked)
    };
    assert_eq!(w(&[], 0), "Searching…");
    assert_eq!(w(&["A", "B"], 2), "Asking A, B");
    assert_eq!(w(&["A"], 3), "2 of 3 answered, waiting for A");
    assert_eq!(w(&["A", "B", "C"], 5), "2 of 5 answered, waiting for A and 2 more");
}

#[test]
fn tabs_say_when_they_are_busy() {
    let mut t = Tab::new(1, "q".into(), "all".into());
    assert!(!t.busy());
    t.job = Some(3);
    assert!(t.busy());
    t.job = None;
    assert!(is_magnet(" MAGNET:?xt=1") && !is_magnet("https://x/t.torrent"));
}
