//! The details polished (December 2026): several picked torrents have one panel, «Почему
//! медленно?» with its button, Options that save by themselves.

use gpui_kit::TestAppContext;

use super::{Win, open_with};
use crate::{
    api::{Kind, StateName, Torrent, demo::Scenario},
    model::{DetailsTab, StartOptions},
    prefs::{Look, Prefs},
    views::details::many::panel_speaks_of_many,
};

fn plain(cx: &mut TestAppContext, look: Look) -> Win {
    open_with(cx, look, Scenario::Plain, Prefs::default(), StartOptions::default())
}

/// The first `n` downloads of the list that run.
fn running(w: &mut Win, n: usize) -> Vec<String> {
    w.read(|m| {
        let run = |t: &&crate::api::Torrent| {
            t.kind == Kind::Intake && t.state == StateName::Downloading
        };
        m.list_torrents().into_iter().filter(run).take(n).map(|t| t.info_hash.clone()).collect()
    })
}

/// Round 25, finding 15: with three picked the panel spoke of one, and its «Pause» stopped that
/// one alone.
#[gpui_kit::test]
fn the_panel_speaks_of_all_the_picked_and_acts_on_them(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let three = running(&mut w, 3);
    let one = three[0].clone();
    w.update_model(|m, cx| m.select(Some(one.clone()), cx));
    w.frames(2);
    assert!(!w.drawn("panel-many"));
    let pick = three.clone();
    w.update_model(|m, cx| m.set_picked(pick, cx));
    w.frames(2);
    assert!(w.read(panel_speaks_of_many) && w.drawn("panel-many"));
    assert!(!w.drawn("panel-tab-Peers"), "one torrent's tabs");
    assert!(!w.drawn("many-resume"), "none of them stands");
    w.click_at("many-main");
    let all = three.clone();
    w.tick_until("all three are paused", |w| {
        w.read(|m| all.iter().all(|h| m.torrent(h).unwrap().state == StateName::Paused))
    });
    // One goes on: the wide button pauses again, and there is one for those that stand.
    w.click_at("many-main");
    let all = three.clone();
    w.tick_until("all three go on", |w| {
        w.read(|m| all.iter().all(|h| m.torrent(h).unwrap().state != StateName::Paused))
    });
    // A press of a name leaves that one alone.
    w.click_at(format!("many-{}", three[1]).leak());
    assert_eq!(w.read(|m| (m.picked.len(), m.selected_torrent().map(|t| t.info_hash.clone()))),
        (0, Some(three[1].clone())));
    w.frames(1);
    assert!(!w.drawn("panel-many") && w.drawn("panel-tab-Peers"));
}

#[gpui_kit::test]
fn a_mixed_pick_offers_both_and_its_cross_lets_go(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let mut pick = running(&mut w, 2);
    pick.push(w.read(|m| {
        let paused = |t: &&crate::api::Torrent| t.state == StateName::Paused;
        m.list_torrents().into_iter().find(paused).unwrap().info_hash.clone()
    }));
    let p = pick.clone();
    w.update_model(|m, cx| m.set_picked(p, cx));
    w.frames(2);
    assert!(w.drawn("many-resume") && w.drawn("many-main"));
    w.click_at("many-resume");
    let stood = pick[2].clone();
    w.tick_until("the paused one goes on", |w| {
        w.read(|m| m.torrent(&stood).unwrap().state != StateName::Paused)
    });
    // Taking them off asks first, about all of them.
    w.click_at("many-remove");
    assert_eq!(w.read(|m| m.removing.as_ref().map(Vec::len)), Some(3));
    w.update_model(|m, cx| m.ask_remove(None, cx));
    w.frames(1);
    w.click_at("many-clear");
    assert!(w.read(|m| m.picked.is_empty()));
}

fn slow(cx: &mut TestAppContext, look: Look) -> Win {
    open_with(cx, look, Scenario::Slow, Prefs::default(), StartOptions::default())
}

/// Shows the overview of the torrent whose name begins so.
fn overview(w: &mut Win, name: &str) -> String {
    let hash = w.read(|m| {
        let s = m.snap.as_ref().unwrap();
        s.torrents.iter().find(|t| t.name.starts_with(name)).unwrap().info_hash.clone()
    });
    let h = hash.clone();
    w.update_model(|m, cx| {
        m.open_details(Some(h), Some(DetailsTab::Overview), cx);
    });
    w.frames(2);
    hash
}

/// «Почему медленно?» stands over the overview in both looks, and its button does what it says.
#[gpui_kit::test]
fn the_reason_of_a_slow_download_has_the_button_that_helps(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = slow(cx, look);
        overview(&mut w, "Arch");
        assert!(!w.drawn("why-plate"), "{look:?}: it is well");
        // It waits in the queue: «Start now» takes it past the others.
        let hash = overview(&mut w, "Fedora");
        assert!(w.drawn("why-plate"), "{look:?}");
        w.click_at("why-act");
        w.tick_until("it starts", |w| {
            w.read(|m| m.torrent(&hash).is_some_and(|t| t.forced && t.state != StateName::Queued))
        });
        // Its own limit: Options open with the caret in the box of that limit.
        overview(&mut w, "OpenStreetMap");
        w.click_at("why-act");
        w.frames(2);
        let b = w.box_in_focus().expect("the caret is in a box");
        assert_eq!(b.value(&mut w.cx), "500", "{look:?}");
        // Nobody has all of it: Search opens with its name.
        overview(&mut w, "Internet films");
        w.click_at("why-act");
        assert!(w.read(|m| m.search_open), "{look:?}");
        w.update_model(|m, cx| m.open_search(false, cx));
        // A cause without a cure has no button.
        overview(&mut w, "LibreOffice");
        assert!(w.drawn("why-plate") && !w.drawn("why-act"), "{look:?}");
    }
}

/// The chart of a download has the time before the click: the engine counts it, not the window.
#[gpui_kit::test]
fn a_downloads_chart_is_there_at_the_first_look(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    overview(&mut w, "OpenStreetMap");
    w.tick_until("the chart is drawn", |w| w.drawn("panel-bar-0"));
    // Its other spans are there as well.
    for (id, last) in [("panel-span-week", "panel-bar-27"), ("panel-span-day", "panel-bar-23")] {
        w.click_at(id);
        w.frames(1);
        assert!(w.drawn(last), "{id}");
    }
    // One that waits in the queue has received nothing: no box with nothing in it.
    overview(&mut w, "Fedora");
    w.frames(2);
    assert!(!w.drawn("panel-chart-says") && !w.drawn("panel-bar-0"));
}

/// The overview answers first what it is opened for: how long still, how it goes, where it lies;
/// the pieces and the hash come last. A film that is here begins with its folder.
#[gpui_kit::test]
fn the_overview_begins_with_what_it_is_opened_for(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let top = |w: &mut Win, id: &'static str| {
        w.cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is not drawn")).top()
    };
    w.cx.simulate_resize(gpui_kit::size(gpui_kit::px(1300.), gpui_kit::px(1600.)));
    overview(&mut w, "Kdenlive");
    w.tick_until("the chart and the files are there", |w| {
        w.drawn("panel-bar-0") && w.drawn("panel-to-files")
    });
    let order = ["panel-bar-0", "panel-to-files", "panel-seed-to", "pn-pieces-help"];
    let tops: Vec<_> = order.map(|id| top(&mut w, id)).to_vec();
    assert!(tops.is_sorted(), "{order:?}: {tops:?}");
    // The files are a press away.
    w.click_at("panel-to-files");
    assert_eq!(w.read(|m| m.panel_tab), DetailsTab::Files);
    overview(&mut w, "Sintel");
    w.tick_until("the files are known", |w| w.drawn("panel-to-files") && w.drawn("panel-bar-0"));
    assert!(top(&mut w, "panel-to-files") < top(&mut w, "panel-bar-0"));
    // How far it is seeded is changed right there.
    let hash = overview(&mut w, "Kdenlive");
    w.click_at("panel-ratio-0");
    w.tick_until("the limit is another", |w| {
        w.read(|m| m.torrent(&hash).unwrap().ratio_limit == Some(1.))
    });
}

/// A full disk: what went wrong stands once on the overview, with the figures, and the button
/// that carries the files over once too (the wide one).
#[gpui_kit::test]
fn an_error_is_said_once(cx: &mut TestAppContext) {
    let start = StartOptions::default();
    let mut w = open_with(cx, Look::Tablo, Scenario::Troubles, Prefs::default(), start);
    overview(&mut w, "Kdenlive");
    assert!(w.drawn("panel-error") && w.drawn("panel-mend") && w.drawn("mend-check"));
    assert!(!w.drawn("mend-folder") && !w.drawn("panel-status-rest"));
    // On another tab the plate is not there: the line under the name has the words.
    w.click_at("panel-tab-Peers");
    w.frames(1);
    assert!(w.drawn("panel-status-rest"));
}

/// The torrent as the engine has it, whatever the window shows yet.
fn at_the_engine(w: &mut Win, hash: &str) -> Torrent {
    w.settle();
    let b = w.read(|m| m.backend());
    let snap = futures::executor::block_on(b.snapshot()).unwrap();
    snap.torrents.iter().find(|t| t.info_hash == hash).unwrap().clone()
}

/// Shows the Options of the torrent whose name begins so.
fn options(w: &mut Win, name: &str) -> String {
    let hash = overview(w, name);
    let h = hash.clone();
    w.update_model(|m, cx| m.open_options(h, cx));
    w.frames(2);
    hash
}

/// A choice in Options was lost without a word when another torrent was clicked before «Save».
/// There is no «Save» now: a choice is there at once, a box when it is left, by whatever way.
#[gpui_kit::test]
fn options_keep_what_was_changed_by_themselves(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = plain(cx, look);
        w.cx.update(|window, _| window.activate_window());
        let arch = options(&mut w, "Arch");
        w.click_at("to-cat");
        w.click_at("to-cat-pop-2");
        w.frames(1);
        assert!(!w.drawn("to-move-ask"), "{look:?}: its files stay where they are");
        assert!(w.drawn("to-saved"), "{look:?}: and it says so");
        let video = at_the_engine(&mut w, &arch).category.clone();
        assert!(video.as_deref().is_some_and(|c| c != "Linux"), "{look:?}: {video:?}");
        // The name right after it, before the window has heard of the category.
        let name = w.find(&["Arch Linux 2026.12.01"]);
        w.click(&name);
        w.type_text("Mine");
        // Another torrent is clicked in the middle of it.
        overview(&mut w, "Kdenlive");
        let t = at_the_engine(&mut w, &arch);
        assert_eq!((t.display_name.as_deref(), t.category.clone()), (Some("Mine"), video), "{look:?}");
    }
}

#[gpui_kit::test]
fn a_limit_is_saved_on_enter_and_put_back_by_esc(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    w.cx.update(|window, _| window.activate_window());
    let hash = options(&mut w, "OpenStreetMap");
    let limits = |w: &mut Win| {
        let t = at_the_engine(w, &hash);
        (t.down_limit_kib, t.up_limit_kib)
    };
    // The three boxes say the same: they are told apart by their place, download first.
    let boxes = |w: &mut Win| {
        let mut all: Vec<_> = w
            .boxes_on_screen()
            .into_iter()
            .filter(|(_, p)| p == "none" || p == "нет")
            .map(|(b, _)| (b.center(&mut w.cx).y, b))
            .collect();
        all.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        all.into_iter().map(|x| x.1).collect::<Vec<_>>()
    };
    let all = boxes(&mut w);
    assert_eq!(all.len(), 3);
    w.click(&all[0]);
    w.type_text("500");
    w.keys("enter");
    assert_eq!(limits(&mut w), (Some(500), None));
    w.click(&all[1]);
    w.type_text("70");
    w.keys("escape");
    w.frames(1);
    assert_eq!(all[1].value(&mut w.cx), "");
    assert_eq!(limits(&mut w), (Some(500), None), "Esc saves nothing");
    // A word is no limit: said under the box, and the one that was stays.
    w.click(&all[0]);
    w.keys("ctrl-a");
    w.type_text("fast");
    w.click(&all[1]);
    w.frames(1);
    assert!(w.drawn("to-bad"));
    assert_eq!(limits(&mut w), (Some(500), None));
}

/// A category that takes the files with it asks first, under itself; so does the switch.
#[gpui_kit::test]
fn what_moves_the_files_waits_for_a_word(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    w.cx.update(|window, _| window.activate_window());
    let b = w.read(|m| m.backend());
    let mut cats = w.read(|m| m.snap.as_ref().unwrap().settings.categories.clone());
    cats[1].folder = Some("E:\\Films".into());
    futures::executor::block_on(b.set_categories(cats.clone())).unwrap();
    let hash = options(&mut w, "Arch");
    futures::executor::block_on(b.set_auto_tmm(&hash, true)).unwrap();
    let h = hash.clone();
    w.tick_until("the window knows of both", |w| {
        w.read(|m| {
            m.torrent(&h).unwrap().auto_tmm
                && m.snap.as_ref().unwrap().settings.categories[1].folder.is_some()
        })
    });
    let was = at_the_engine(&mut w, &hash);
    let pick = |w: &mut Win| {
        w.click_at("to-cat");
        w.click_at("to-cat-pop-2");
        w.frames(1);
    };
    pick(&mut w);
    assert!(w.drawn("to-move-ask"));
    w.click_at("to-move-no");
    let now = at_the_engine(&mut w, &hash);
    assert_eq!((&now.category, &now.folder), (&was.category, &was.folder));
    pick(&mut w);
    w.click_at("to-move-yes");
    let now = at_the_engine(&mut w, &hash);
    assert_eq!(now.category.as_ref(), Some(&cats[1].name));
    assert!(now.folder.starts_with("E:\\Films"), "{}", now.folder);
    // The switch stands at the end of the page: its question comes into sight by itself.
    let other = options(&mut w, "Kdenlive");
    w.scroll_to("to-tmm");
    w.click_at("to-tmm");
    w.frames(2);
    let ask = w.cx.debug_bounds("to-move-yes").expect("it asks");
    let foot = w.cx.debug_bounds("panel-pause").unwrap();
    assert!(ask.bottom() <= foot.top(), "{ask:?} lies under the foot {foot:?}");
    assert!(!at_the_engine(&mut w, &other).auto_tmm, "not before the word");
}

/// Nine files are read at a glance: one line over them, the first of them right under it, and no
/// box to look through them with. Its tick takes them all and lets them all go.
#[gpui_kit::test]
fn the_files_begin_at_the_top(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let h = overview(&mut w, "Kdenlive");
    w.update_model(|m, cx| m.open_details(Some(h), Some(DetailsTab::Files), cx));
    w.tick_until("the files are drawn", |w| w.drawn("ft-all") && w.drawn("dt-playlist"));
    let tabs = w.cx.debug_bounds("panel-tab-Files").unwrap();
    let bar = w.cx.debug_bounds("ft-all").unwrap();
    assert!(bar.bottom() - tabs.bottom() < gpui_kit::px(50.), "{tabs:?} {bar:?}");
    let filter = |w: &mut Win| {
        let of = |(_, p): &(super::TextBox, String)| p == "Find a file" || p == "Найти файл";
        w.boxes_on_screen().iter().any(of)
    };
    assert!(!filter(&mut w));
    // Out of the nine, none; the change waits for its button at the foot.
    w.click_at("ft-all");
    w.frames(1);
    assert!(w.drawn("dt-apply"), "the change is offered");
    w.click_at("ft-all");
    w.frames(1);
}

/// The peers of the panel: a switch between those connected and all that are known, and an
/// address that is read whole.
#[gpui_kit::test]
fn the_peers_are_told_by_their_address(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let h = overview(&mut w, "Arch");
    w.update_model(|m, cx| m.open_details(Some(h), Some(DetailsTab::Peers), cx));
    w.tick_until("the peers are drawn", |w| w.drawn("panel-peer-0"));
    assert!(w.drawn("panel-peers-live") && w.drawn("panel-peers-all"));
    assert!(!w.drawn("panel-ban-0"), "a right click bans");
    let live = w.cx.debug_bounds("panel-peers-live").unwrap();
    w.click_at("panel-peers-all");
    w.frames(1);
    assert_eq!(w.cx.debug_bounds("panel-peers-live").unwrap(), live, "the switch stays put");
}

/// The trackers begin with whether they answer; the box for new ones comes when it is asked for.
#[gpui_kit::test]
fn the_trackers_begin_with_a_verdict(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = plain(cx, look);
        let h = overview(&mut w, "Arch");
        w.update_model(|m, cx| m.open_details(Some(h), Some(DetailsTab::Trackers), cx));
        w.tick_until("the addresses are known", |w| w.drawn("dt-url-rm-0"));
        assert!(w.drawn("dt-verdict") && w.drawn("dt-announce"), "{look:?}");
        let boxes = |w: &mut Win| {
            w.boxes_on_screen().iter().filter(|(_, p)| p.starts_with("udp://")).count()
        };
        assert_eq!(boxes(&mut w), 0, "{look:?}");
        w.click_at("dt-new-trackers");
        w.frames(1);
        assert_eq!(boxes(&mut w), 1, "{look:?}");
    }
}

/// In the smallest window the panel's tabs are words, and the ones without room are under «Ещё»:
/// a click there opens one, the arrows of the keyboard still go through them all.
#[gpui_kit::test]
fn a_narrow_panel_keeps_the_words_of_its_tabs(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    w.cx.simulate_resize(gpui_kit::size(gpui_kit::px(960.), gpui_kit::px(640.)));
    overview(&mut w, "Kdenlive");
    w.frames(3);
    let tab = |w: &mut Win| w.read(|m| m.panel_tab);
    let name = |k: DetailsTab| -> &'static str { format!("panel-tab-{k:?}").leak() };
    assert!(w.drawn("panel-tab-more") && w.drawn("panel-tab-Overview") && w.drawn("panel-tab-Files"));
    let under: Vec<DetailsTab> = [DetailsTab::Peers, DetailsTab::Trackers, DetailsTab::Journal]
        .into_iter()
        .filter(|k| !w.drawn(name(*k)))
        .collect();
    let last = *under.last().expect("some have no room");
    assert_eq!(last, DetailsTab::Journal);
    // The menu has them in the strip's order, where the log comes before the peers.
    w.click_at("panel-tab-more");
    w.frames(2);
    w.click_at("panel-tab-more-pop-0");
    w.frames(3);
    assert_eq!(tab(&mut w), DetailsTab::Journal);
    assert!(w.drawn("panel-tab-Journal"), "the open one stands in the strip");
    let strip = w.cx.debug_bounds("panel-tab-more").unwrap();
    let foot = w.cx.debug_bounds("panel-close").unwrap();
    assert!(strip.right() <= foot.right(), "{strip:?} runs past the column {foot:?}");
}

/// Without the column on the right the details slide in over the list, and they are the same
/// panel: its tabs, its order, its foot. What it does it does to its own torrent.
#[gpui_kit::test]
fn the_drawer_is_the_panel(cx: &mut TestAppContext) {
    let mut prefs = Prefs::default();
    prefs.layout.tablo.inspector = crate::layout::InspectorDock::Hidden;
    let mut w = open_with(cx, Look::Tablo, Scenario::Plain, prefs, StartOptions::default());
    let h = w.read(|m| {
        let run = |t: &&Torrent| t.name.starts_with("Kdenlive");
        m.list_torrents().into_iter().find(run).unwrap().info_hash.clone()
    });
    assert!(!w.drawn("drawer") && !w.drawn("panel-close"));
    let open = |w: &mut Win, tab| {
        let h = h.clone();
        w.update_model(|m, cx| m.open_details(Some(h), tab, cx));
        w.frames(4);
    };
    open(&mut w, None);
    assert!(w.drawn("drawer") && w.drawn("panel-tab-Overview"));
    w.tick_until("the chart, the folder and the files are drawn", |w| {
        w.drawn("panel-to-files") && w.drawn("panel-tab-Files")
    });
    assert!(!w.drawn("panel-detach"), "a window of its own is the column's");
    w.click_at("panel-tab-Peers");
    w.tick_until("its peers are drawn", |w| w.drawn("panel-peer-0"));
    w.click_at("panel-pause");
    w.frames(3);
    assert_eq!(at_the_engine(&mut w, &h).state, StateName::Paused);
    w.click_at("panel-close");
    w.tick_until("the drawer has gone", |w| !w.drawn("drawer"));
    assert!(w.read(|m| m.details.is_none()));
    // Options of the row's menu open on their tab, and what was typed there is kept.
    open(&mut w, Some(DetailsTab::Options));
    assert!(w.drawn("drawer") && !w.drawn("panel-peer-0"));
}

/// Classic's speed tab is about the torrent picked, as the tabs beside it are; all of them together
/// are a click away, and the choice is kept.
#[gpui_kit::test]
fn the_speed_tab_of_classic_is_about_the_torrent(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Classic);
    overview(&mut w, "Kdenlive");
    w.update_model(|m, cx| m.set_pane_tab(crate::model::PaneTab::General, cx));
    w.frames(2);
    // The same loads go on from the tab before, without this torrent's minutes.
    w.update_model(|m, cx| m.set_pane_tab(crate::model::PaneTab::Speed, cx));
    w.tick_until("what came is drawn", |w| w.drawn("panel-bar-29") && w.drawn("panel-chart-says"));
    assert!(w.drawn("speed-one") && !w.drawn("speed-span-5m"));
    w.click_at("speed-all");
    w.frames(2);
    assert!(w.drawn("speed-span-5m") && !w.drawn("panel-bar-0"));
    assert!(w.read(|m| m.prefs.charts.pane_all));
    // A seed: what it gave away.
    w.click_at("speed-one");
    overview(&mut w, "Sintel");
    w.update_model(|m, cx| m.set_pane_tab(crate::model::PaneTab::Speed, cx));
    w.tick_until("what went out is drawn", |w| w.drawn("panel-bar-29"));
}
