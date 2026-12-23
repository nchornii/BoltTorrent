//! The polish of Classic: what people who come from qBittorrent do all day in its table.

use gpui_kit::Bounds;

use super::*;
use crate::{appearance::Density, theme};

fn bounds(w: &mut Win, selector: &str) -> Bounds<Pixels> {
    let s: &'static str = selector.to_owned().leak();
    w.cx
        .debug_bounds(s)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
}

fn row(hash: &str) -> String {
    format!("torrent-row-{hash}")
}

/// The rows of the table, in its order.
fn shown(w: &mut Win) -> Vec<String> {
    w.keys("ctrl-a");
    let rows = w.read(|m| m.picked.clone());
    w.keys("escape");
    rows
}

fn with_density(density: Density, text_size: u32) -> Prefs {
    let mut prefs = Prefs::default();
    prefs.appearance.density = density;
    prefs.appearance.text_size = text_size;
    prefs
}

/// «Плотно» shows about as many rows as other torrent programs do; a row is picked where it is
/// drawn, the keys bring one into sight whole, and what it holds stays inside it.
#[gpui_kit::test]
fn compact_rows_are_as_low_as_their_text_and_still_exact(cx: &mut TestAppContext) {
    on_both(|| {
        let usual = theme::fit().row;
        // The text's own height and a little; a Mac's text is a touch larger.
        let large = if theme::on_mac() { 25. } else { 24. };
        for (density, text, high) in [
            (Density::Compact, 100, 20.),
            (Density::Compact, 125, large),
            (Density::Normal, 100, usual),
            (Density::Comfortable, 100, (usual * 1.15).round()),
        ] {
            let at = format!("{density:?}, text {text} %");
            let start = StartOptions::default();
            let mut w = open_with(cx, Look::Classic, Scenario::Normal, with_density(density, text), start);
            w.cx.simulate_resize(gpui_kit::size(px(1300.), px(700.)));
            w.frames(3);
            let rows = shown(&mut w);
            let first = bounds(&mut w, &row(&rows[0]));
            assert_eq!(first.size.height, px(high), "{at}");
            assert_eq!(bounds(&mut w, &row(&rows[1])).top() - first.top(), px(high), "{at}");
            // A click on the lower edge of a row is that row's.
            let third = bounds(&mut w, &row(&rows[2]));
            let edge = gpui_kit::point(third.left() + px(300.), third.bottom() - px(2.));
            w.cx.simulate_click(edge, Modifiers::none());
            w.frames(1);
            assert_eq!(w.read(|m| m.selected.get(m.mode).clone()).as_ref(), Some(&rows[2]), "{at}");
            // The bar, and the buttons over the row under the pointer.
            w.frames(1);
            let third = bounds(&mut w, &row(&rows[2]));
            for part in [format!("cl-progress-{}", rows[2]), "row-tool-go".to_owned()] {
                let b = bounds(&mut w, &part);
                assert!(b.top() >= third.top() && b.bottom() <= third.bottom(), "{at}: {part} {b:?} in {third:?}");
            }
            // The last row comes into sight whole, over the pane.
            w.keys("end");
            w.frames(2);
            let last = bounds(&mut w, &row(rows.last().unwrap()));
            let pane = bounds(&mut w, "cl-strip");
            assert!(last.bottom() <= pane.top() + px(1.), "{at}: {last:?} over {pane:?}");
        }
    });
}

fn plain(cx: &mut TestAppContext) -> Win {
    let start = StartOptions::default();
    open_with(cx, Look::Classic, Scenario::Plain, Prefs::default(), start)
}

/// Two filters stand over the table with a cross each; one that the sidebar lights needs no line,
/// one that nothing shows does. What is let go lets its rows back.
#[gpui_kit::test]
fn filters_that_narrow_each_other_are_said_and_let_go(cx: &mut TestAppContext) {
    let mut w = plain(cx);
    w.frames(2);
    let all = shown(&mut w).len();
    assert!(!w.drawn("cl-filters"));
    let first = bounds(&mut w, "cl-head").top();
    // «Качаются» alone: lit in the sidebar, and the table stays where it is.
    w.click_at("cl-side-status-2");
    w.frames(2);
    let downloading = shown(&mut w).len();
    assert!(downloading < all && downloading > 1);
    assert!(!w.drawn("cl-filters"));
    assert_eq!(bounds(&mut w, "cl-head").top(), first);
    // With a category they are two.
    w.click_at("cl-side-cat-0");
    w.frames(2);
    let both = shown(&mut w).len();
    assert!(both < downloading, "they narrow each other");
    assert!(w.drawn("cl-filters") && w.drawn("cl-filter-1") && !w.drawn("cl-filter-2"));
    assert!(bounds(&mut w, "cl-filters").bottom() <= bounds(&mut w, "cl-head").top());
    // The first cross is the status's: the category stays, alone and in sight.
    w.click_at("cl-filter-0");
    w.frames(2);
    assert!(!w.drawn("cl-filters"));
    let linux = shown(&mut w);
    assert!(linux.len() > both && linux.len() < all);
    assert!(w.read(|m| linux.iter().all(|h| m.torrent(h).unwrap().category.as_deref() == Some("Linux"))));
    // Without the sidebar nothing else tells of it.
    w.keys("ctrl-b");
    w.frames(2);
    assert!(w.drawn("cl-filter-0") && !w.drawn("cl-filter-1"));
    w.keys("ctrl-b");
    w.frames(2);
    // A word in the box is the second one; one press lets everything go.
    w.keys("ctrl-f");
    w.type_text("arch");
    w.frames(2);
    assert!(w.drawn("cl-filter-1") && w.drawn("cl-find-clear"));
    assert_eq!(shown_of(&mut w), 1);
    w.click_at("cl-filters-reset");
    w.frames(2);
    assert!(!w.drawn("cl-filters") && !w.drawn("cl-find-clear"));
    assert_eq!(w.read(|m| m.search.clone()), "");
    assert_eq!(shown(&mut w).len(), all);
}

/// How many rows are drawn (the short list of the demo fits whole).
fn shown_of(w: &mut Win) -> usize {
    let all = w.read(|m| m.list_torrents().iter().map(|t| t.info_hash.clone()).collect::<Vec<_>>());
    all.iter().filter(|h| w.drawn(row(h).leak())).count()
}

/// The line counts the rows of folded groups too, and the cross in the search box empties it and
/// leaves the caret there.
#[gpui_kit::test]
fn the_filter_line_counts_what_passes(cx: &mut TestAppContext) {
    use crate::layout::GroupBy;
    let mut w = plain(cx);
    w.update_model(|m, cx| m.edit_layout(|l| l.classic.group = GroupBy::Category, cx));
    w.click_at("cl-side-status-2");
    w.click_at("cl-side-cat-0");
    w.frames(2);
    let narrow = bounds(&mut w, "cl-filters-count").size.width;
    w.click_at("cl-group-Linux");
    w.frames(2);
    assert_eq!(shown_of(&mut w), 0, "the group is folded");
    assert_eq!(bounds(&mut w, "cl-filters-count").size.width, narrow, "and still counted");
    w.click_at("cl-filters-reset");
    w.keys("ctrl-f");
    w.type_text("kden");
    w.frames(2);
    w.click_at("cl-find-clear");
    w.frames(2);
    assert_eq!(w.read(|m| m.search.clone()), "");
    assert!(w.box_in_focus().is_some(), "other words can be typed at once");
}

/// A line of «Вид» or of the header's menu changes the table at once and is kept.
#[gpui_kit::test]
fn the_view_menus_change_the_table(cx: &mut TestAppContext) {
    on_both(|| {
        use crate::{
            layout::{Column, GroupBy},
            views::classic::arrange::{Arrange, Change},
        };
        let mut w = plain(cx);
        w.frames(2);
        let rows = shown(&mut w);
        let high = |w: &mut Win| bounds(w, &row(&rows[0])).size.height;
        assert_eq!(high(&mut w), px(theme::fit().row));
        let say = |w: &mut Win, c: Change| {
            w.cx.dispatch_action(Arrange(c));
            w.frames(2);
        };
        say(&mut w, Change::Rows(Density::Compact));
        assert_eq!(high(&mut w), px(20.));
        assert_eq!(w.read(|m| m.prefs.appearance.density), Density::Compact);
        say(&mut w, Change::Group(GroupBy::Category));
        assert!(w.drawn("cl-group-Linux"));
        say(&mut w, Change::Group(GroupBy::None));
        assert!(!w.drawn("cl-group-Linux"));
        say(&mut w, Change::Column(Column::Size));
        assert!(w.read(|m| m.prefs.layout.classic.hidden.contains(&Column::Size)));
        say(&mut w, Change::Column(Column::Size));
        assert!(!w.read(|m| m.prefs.layout.classic.hidden.contains(&Column::Size)));
        // The reset of «Вид» takes the search with it.
        w.keys("ctrl-f");
        w.type_text("arch");
        w.click_at("cl-side-status-2");
        w.cx.dispatch_action(crate::views::classic::ResetFilters);
        w.frames(2);
        assert_eq!(shown(&mut w).len(), rows.len());
        assert_eq!(w.read(|m| m.search.clone()), "");
    });
}

fn current(w: &mut Win) -> Option<String> {
    w.read(|m| m.selected.get(m.mode).as_deref().and_then(|h| m.torrent(h)).map(|t| t.name.clone()))
}

/// Letters typed over the table go to a name, in either alphabet; a Space inside a name belongs to
/// it, and pauses again after a rest.
#[gpui_kit::test]
fn typing_goes_to_a_name(cx: &mut TestAppContext) {
    let mut w = plain(cx);
    w.frames(2);
    click_first_row(&mut w, Look::Classic);
    w.keys("g o");
    assert_eq!(current(&mut w).as_deref(), Some("Godot 4.5 — demo projects"));
    let before = w.read(|m| m.torrents_of(m.mode).iter().map(|t| t.state).collect::<Vec<_>>());
    w.keys("home b i g space b");
    assert_eq!(current(&mut w).as_deref(), Some("Big Buck Bunny 60fps"));
    let after = w.read(|m| m.torrents_of(m.mode).iter().map(|t| t.state).collect::<Vec<_>>());
    assert_eq!(before, after, "the space was a letter");
    // The search box takes its own letters.
    w.keys("ctrl-f");
    w.type_text("s");
    assert_eq!(w.read(|m| m.search.clone()), "s");
}

#[gpui_kit::test]
fn page_keys_go_through_the_table(cx: &mut TestAppContext) {
    on_both(|| {
        let start = StartOptions::default();
        let mut w = open_with(cx, Look::Classic, Scenario::Normal, Prefs::default(), start);
        // As high as shows about half of the list: a Mac's rows are lower.
        let high = 820. * theme::fit().row / theme::Fit::DESIGN.row;
        w.cx.simulate_resize(gpui_kit::size(px(1200.), px(high)));
        w.frames(2);
        let rows = shown(&mut w);
        let at = |w: &mut Win| {
            let h = w.read(|m| m.selected.get(m.mode).clone()).unwrap();
            rows.iter().position(|x| *x == h).unwrap()
        };
        w.keys("home pagedown");
        w.frames(2);
        let page = at(&mut w);
        assert!(page > 3 && page < rows.len() - 1, "{page} of {}", rows.len());
        assert!(w.drawn(row(&rows[page]).leak()));
        w.keys("pagedown pagedown");
        assert_eq!(at(&mut w), rows.len() - 1);
        w.keys("pageup");
        assert_eq!(at(&mut w), rows.len() - 1 - page);
        // With Shift the rows between are picked.
        w.keys("home shift-pagedown");
        assert_eq!(w.read(|m| m.picked.len()), page + 1);
    });
}

/// Shift+Del opens the question with the files ticked, also where removing asks nothing; the next
/// Del starts unticked again.
#[gpui_kit::test]
fn shift_delete_asks_with_the_files_ticked(cx: &mut TestAppContext) {
    let mut w = plain(cx);
    w.frames(2);
    click_first_row(&mut w, Look::Classic);
    let hash = w.read(|m| m.selected.get(m.mode).clone()).unwrap();
    w.keys("shift-delete");
    w.frames(2);
    assert_eq!(w.read(|m| (m.removing.clone(), m.remove_ticked)), (Some(vec![hash.clone()]), true));
    w.keys("escape");
    w.frames(2);
    assert!(w.read(|m| m.removing.is_none() && m.torrent(&hash).is_some()), "nothing is deleted by itself");
    w.keys("delete");
    assert_eq!(w.read(|m| (m.removing.is_some(), m.remove_ticked)), (true, false));
    w.keys("escape");
    w.frames(2);
    w.update_model(|m, _| {
        if let Some(a) = m.app.as_mut() {
            a.behaviour.confirm_remove = false;
        }
    });
    w.keys("shift-delete");
    assert!(w.read(|m| m.removing.is_some() && m.torrent(&hash).is_some()), "files are never taken unasked");
    w.keys("escape");
    w.frames(2);
    // In the search box it is a key of the text.
    w.keys("ctrl-f shift-delete");
    assert!(w.read(|m| m.removing.is_none()));
}

#[gpui_kit::test]
fn a_press_under_the_rows_lets_the_picked_go(cx: &mut TestAppContext) {
    let mut w = plain(cx);
    w.frames(2);
    w.keys("ctrl-a");
    assert_eq!(w.read(|m| m.picked.len()), 8);
    w.click_at("cl-void");
    assert!(w.read(|m| m.picked.is_empty() && m.selected.get(m.mode).is_some()));
}

/// Alt lights the menu bar, the arrows walk it, Esc and Alt leave; with Shift it is the keyboard's
/// other language and nothing happens.
#[gpui_kit::test]
#[cfg(not(target_os = "macos"))]
fn alt_walks_the_menu_bar(cx: &mut TestAppContext) {
    let alt = Modifiers { alt: true, ..Modifiers::none() };
    let both = Modifiers { shift: true, ..alt };
    let press = |w: &mut Win, keys: &[Modifiers]| {
        for m in keys {
            w.cx.simulate_modifiers_change(*m);
        }
        w.cx.simulate_modifiers_change(Modifiers::none());
        w.frames(2);
    };
    let mut w = plain(cx);
    w.frames(2);
    click_first_row(&mut w, Look::Classic);
    let first = current(&mut w);
    // Down opens the menu, not the next row: the keys are in the bar.
    press(&mut w, &[alt]);
    w.keys("right down");
    w.frames(2);
    assert!(w.drawn("bar-menu"));
    assert_eq!(current(&mut w), first);
    w.keys("escape");
    w.frames(2);
    assert!(!w.drawn("bar-menu"));
    w.keys("down");
    assert_ne!(current(&mut w), first, "the table has the keys back");
    w.keys("up");
    // Esc leaves the lit bar, and so does Alt.
    for out in [true, false] {
        press(&mut w, &[alt]);
        if out { w.keys("escape") } else { press(&mut w, &[alt]) }
        w.frames(1);
        w.keys("down");
        assert!(!w.drawn("bar-menu"));
        assert_ne!(current(&mut w), first);
        w.keys("up");
    }
    press(&mut w, &[alt, both, alt]);
    w.keys("down");
    assert_ne!(current(&mut w), first, "Alt+Shift is not Alt");
    w.keys("up");
    // A hidden bar comes for as long as it is walked, and a letter opens its menu.
    w.update_model(|m, cx| m.edit_layout(|l| l.classic.menu_bar = false, cx));
    w.frames(2);
    assert!(!w.drawn("cl-menu-file"));
    press(&mut w, &[alt, both, alt]);
    assert!(!w.drawn("cl-menu-file"));
    press(&mut w, &[alt]);
    assert!(w.drawn("cl-menu-file"));
    w.keys("v");
    w.frames(2);
    assert!(w.drawn("bar-menu"));
    w.keys("escape");
    w.keys("f10");
    w.frames(2);
    w.keys("escape");
    w.frames(2);
    assert!(!w.drawn("cl-menu-file"));
}

/// A column's edge follows the pointer from where it is drawn, also in a window that made the
/// column narrower than its own width.
#[gpui_kit::test]
fn a_narrowed_column_is_resized_from_where_it_is(cx: &mut TestAppContext) {
    on_both(|| {
        use crate::layout::Column;
        let mut w = plain(cx);
        w.cx.simulate_resize(gpui_kit::size(px(960.), px(700.)));
        w.frames(3);
        let hash = shown(&mut w)[0].clone();
        let cell = |w: &mut Win| bounds(w, &format!("cl-progress-{hash}"));
        let was = cell(&mut w);
        assert!(was.size.width < px(128.), "it gave way: {was:?}");
        // Its left edge, eight pixels to the right (the name has nothing more to give).
        let head = bounds(&mut w, "cl-head");
        let from = gpui_kit::point(was.left() - px(4.), head.center().y);
        let to = gpui_kit::point(from.x + px(8.), from.y);
        let button = gpui_kit::MouseButton::Left;
        w.cx.simulate_mouse_down(from, button, Modifiers::none());
        w.cx.simulate_mouse_move(gpui_kit::point(from.x + px(4.), from.y), button, Modifiers::none());
        w.cx.simulate_mouse_move(to, button, Modifiers::none());
        w.cx.simulate_mouse_up(to, button, Modifiers::none());
        w.frames(2);
        let set = w.read(|m| m.prefs.layout.classic.widths.get(&Column::Progress).copied());
        let (now, left) = (cell(&mut w).size.width, was.size.width - px(8.));
        assert!(set.is_some() && (now - left).abs() < px(1.5), "{set:?}, {now:?} after {was:?}");
    });
}

/// The figures of a column end in one line: «1,3 ГБ» over «922 МБ».
#[gpui_kit::test]
fn figures_of_a_column_end_in_one_line(cx: &mut TestAppContext) {
    let mut w = plain(cx);
    w.frames(2);
    let rows = shown(&mut w);
    let ends: Vec<f32> = rows
        .iter()
        .map(|h| bounds(&mut w, &format!("cl-unit-Size-{h}")).left().as_f32())
        .collect();
    assert!(ends.windows(2).all(|x| (x[0] - x[1]).abs() < 0.01), "{ends:?}");
}

/// A tracker past the eighth is reached: «Ещё 12» opens the rest, and one chosen there stays in sight
/// when the list closes again.
#[gpui_kit::test]
fn every_tracker_of_a_long_list_is_reached(cx: &mut TestAppContext) {
    let mut w = plain(cx);
    // Twenty sites on one torrent.
    w.update_model(|m, cx| {
        let mut s = m.snap.as_deref().unwrap().clone();
        let like = s.torrents[0].trackers[0].clone();
        s.torrents[0].trackers.extend((0..20).map(|i| crate::api::Tracker {
            host: format!("tracker.site{i:02}.example"),
            ..like.clone()
        }));
        m.win.snap_at = None;
        m.on_event(crate::api::BackendEvent::Snapshot(Arc::new(s)), cx);
    });
    w.cx.simulate_resize(gpui_kit::size(px(1200.), px(1500.)));
    w.frames(2);
    let count = |w: &mut Win| (0..40).filter(|i| w.drawn(format!("cl-side-trk-{i}").leak())).count();
    let short = count(&mut w);
    assert_eq!(short, 9, "eight and the line that opens the rest");
    w.click_at("cl-side-trk-8");
    w.frames(2);
    let long = count(&mut w);
    assert!(long > 20, "{long}");
    // The last site, then «Свернуть»: the chosen one stays.
    let last: &'static str = format!("cl-side-trk-{}", long - 2).leak();
    w.click_at(last);
    w.frames(2);
    assert_eq!(shown_of(&mut w), 1);
    let fold: &'static str = format!("cl-side-trk-{}", long - 1).leak();
    w.click_at(fold);
    w.frames(2);
    assert_eq!(count(&mut w), short + 1, "the chosen one is still there to be let go");
    assert_eq!(shown_of(&mut w), 1);
}

/// Issue #57: download and upload have a half each, the speed and the top of the scale of each at
/// its edge; the pointer reads the graph and leaves nothing behind.
#[gpui_kit::test]
fn the_sidebars_graph_has_a_half_for_each_direction(cx: &mut TestAppContext) {
    on_both(|| {
        let mut w = plain(cx);
        w.frames(2);
        let card = bounds(&mut w, "cl-speed-card");
        let [down, plot, up] = ["cl-speed-down", "cl-speed-plot", "cl-speed-up"].map(|s| bounds(&mut w, s));
        assert!(card.top() < down.top() && up.bottom() <= card.bottom(), "{down:?} {up:?} in {card:?}");
        assert!(down.bottom() <= plot.top() && plot.bottom() <= up.top(), "{down:?} {plot:?} {up:?}");
        assert!(plot.size.height > px(40.), "{plot:?}");
        for edge in ["cl-speed-down-top", "cl-speed-up-top"] {
            assert_eq!(bounds(&mut w, edge).right(), plot.right(), "{edge}");
        }
        w.cx.simulate_mouse_move(plot.center(), None, Modifiers::none());
        w.frames(1);
        assert!(w.drawn("cl-speed-when"), "the time under the pointer");
        assert_eq!(bounds(&mut w, "cl-speed-plot"), plot, "nothing moves");
        w.cx.simulate_mouse_move(gpui_kit::point(plot.right() + px(300.), plot.top()), None, Modifiers::none());
        w.frames(1);
        assert!(!w.drawn("cl-speed-when") && w.drawn("cl-speed-down-top"));
    });
}

/// A right click on the graph gives it another time, which is kept; its upper edge makes it higher,
/// a double click there gives it back its height, and neither opens Statistics.
#[gpui_kit::test]
fn the_sidebars_graph_takes_another_time_and_height(cx: &mut TestAppContext) {
    use crate::{api::ChartSpan, layout::SPEED_H};
    let mut w = plain(cx);
    w.cx.simulate_resize(gpui_kit::size(px(1200.), px(900.)));
    w.frames(3);
    let card = bounds(&mut w, "cl-speed-card");
    let menu = |w: &mut Win, keys: &str| {
        w.cx.simulate_mouse_move(card.center(), None, Modifiers::none());
        w.cx.simulate_mouse_down(card.center(), gpui_kit::MouseButton::Right, Modifiers::none());
        w.cx.simulate_mouse_up(card.center(), gpui_kit::MouseButton::Right, Modifiers::none());
        w.frames(3);
        assert!(w.drawn("row-menu"));
        w.keys(keys);
        w.frames(4);
        assert!(!w.drawn("row-menu") && w.drawn("cl-speed-card"), "{keys}");
        w.read(|m| m.prefs.charts.side)
    };
    assert_eq!(menu(&mut w, "down down down enter"), Some(ChartSpan::Day));
    assert!(w.read(|m| m.history_of(ChartSpan::Day).is_some()));
    assert_eq!(menu(&mut w, "down down enter"), Some(ChartSpan::HalfHour));
    assert_eq!(menu(&mut w, "down enter"), None);
    assert!(w.read(|m| m.trends.is_empty()), "nothing is kept for a graph nobody sees");

    let edge = gpui_kit::point(card.center().x, card.top());
    let none = Modifiers::none();
    w.cx.simulate_mouse_move(edge, None, none);
    w.cx.simulate_mouse_down(edge, gpui_kit::MouseButton::Left, none);
    for up in [10., 30., 40.] {
        let at = gpui_kit::point(edge.x, edge.y - px(up));
        w.cx.simulate_mouse_move(at, Some(gpui_kit::MouseButton::Left), none);
        w.frames(1);
    }
    w.cx.simulate_mouse_up(gpui_kit::point(edge.x, edge.y - px(40.)), gpui_kit::MouseButton::Left, none);
    w.frames(2);
    let high = bounds(&mut w, "cl-speed-card");
    assert!((high.size.height - card.size.height - px(40.)).abs() < px(2.), "{card:?} {high:?}");
    let edge = gpui_kit::point(card.center().x, high.top());
    for n in [1, 2] {
        w.cx.simulate_event(gpui_kit::MouseDownEvent {
            button: gpui_kit::MouseButton::Left,
            position: edge,
            modifiers: none,
            click_count: n,
            first_mouse: false,
        });
        w.cx.simulate_event(gpui_kit::MouseUpEvent {
            button: gpui_kit::MouseButton::Left,
            position: edge,
            modifiers: none,
            click_count: n,
        });
        w.frames(1);
    }
    assert_eq!(w.read(|m| m.prefs.layout.classic.speed_h), SPEED_H);
    assert!(!w.read(|m| m.session_stats_open), "the edge is not the graph");
    // In a low window it gives way to the filters.
    w.update_model(|m, cx| m.edit_layout(|l| l.classic.speed_h = 320., cx));
    w.cx.simulate_resize(gpui_kit::size(px(1200.), px(720.)));
    w.frames(3);
    assert!(bounds(&mut w, "cl-speed-card").size.height < px(SPEED_H + 12.) * theme::fit().text.max(1.));
}

/// «Общее»: a value begins right after its label, in one line with the bars; a press on the hash
/// copies it whole.
#[gpui_kit::test]
fn the_facts_stand_beside_their_labels(cx: &mut TestAppContext) {
    on_both(|| {
        let mut w = plain(cx);
        w.frames(3);
        let hash = w.download("Arch");
        w.click_at(row(&hash).leak());
        w.frames(3);
        let facts = ["pane-left", "pane-done", "pane-speed", "pane-sent", "pane-ratio-now"];
        let lefts: Vec<_> = facts.iter().map(|f| bounds(&mut w, f).left()).collect();
        assert!(lefts.windows(2).all(|x| x[0] == x[1]), "{lefts:?}");
        let pane = bounds(&mut w, "cl-strip");
        let label = px(130. * theme::fit().text);
        assert!(lefts[0] - pane.left() < label, "beside the label: {:?} in {pane:?}", lefts[0]);
        // The swarm is the next column, the place the third.
        let (swarm, place) = (bounds(&mut w, "pane-swarm-seeds"), bounds(&mut w, "pane-folder"));
        assert_eq!(swarm.top(), bounds(&mut w, "pane-left").top());
        assert!(swarm.left() > lefts[0] && place.left() > swarm.left());
        w.click_at("pane-hash");
        assert_eq!(w.clipboard(), Some(hash));
    });
}

/// Milliseconds a frame takes while the pointer goes over the rows: what a long list costs the hand.
#[gpui_kit::test]
#[ignore = "a measurement, not a check"]
fn numbers_of_a_long_table(cx: &mut TestAppContext) {
    for n in [100, 5_000, 20_000] {
        let mut w = plain(cx);
        super::list::populate(&mut w, n);
        w.frames(3);
        let t = std::time::Instant::now();
        for i in 0..60 {
            let at = gpui_kit::point(px(500. + i as f32), px(130. + 5. * i as f32));
            w.cx.simulate_mouse_move(at, None, Modifiers::none());
            w.frames(1);
        }
        println!("{n} torrents: {:.1} ms a frame", t.elapsed().as_secs_f64() * 1000. / 60.);
        w.keys("ctrl-f");
        w.type_text("copy size:>1mb");
        w.frames(2);
        let t = std::time::Instant::now();
        w.frames(20);
        println!("{n} torrents, searched: {:.1} ms a frame", t.elapsed().as_secs_f64() * 1000. / 20.);
    }
}

/// The pointer over the rows, the hints and the menus count nothing anew: that is done once for a
/// snapshot, and again when something else is asked of it.
#[gpui_kit::test]
fn a_move_of_the_pointer_counts_nothing(cx: &mut TestAppContext) {
    use crate::views::classic::tally::COUNTED;
    let mut w = plain(cx);
    super::list::populate(&mut w, 5_000);
    w.frames(3);
    let before = COUNTED.get();
    for y in 0..20 {
        let at = gpui_kit::point(px(500.), px(140. + 12. * y as f32));
        w.cx.simulate_mouse_move(at, None, Modifiers::none());
        w.frames(1);
    }
    w.keys("down down end");
    w.frames(2);
    assert_eq!(COUNTED.get(), before);
    w.keys("ctrl-f");
    w.type_text("00042");
    w.frames(3);
    assert_eq!(COUNTED.get(), before + 5, "the rows once a letter");
    assert!(w.drawn("cl-sb-picked"));
}

/// The toolbar ends inside the window at every width and text size, in both languages: words go
/// first, then buttons go under «⋯», and the gear stays whole.
#[gpui_kit::test]
fn the_toolbar_ends_inside_the_window(cx: &mut TestAppContext) {
    use crate::i18n::Lang;
    let _lang = crate::i18n::TEST_LOCK.lock();
    for (lang, text) in [(Lang::Ru, 100), (Lang::Ru, 125), (Lang::En, 100), (Lang::En, 125)] {
        crate::i18n::set_lang(lang);
        let prefs = Prefs { lang, ..with_density(Density::Normal, text) };
        let start = StartOptions::default();
        let mut w = open_with(cx, Look::Classic, Scenario::Plain, prefs, start);
        for width in (960..1500).step_by(20) {
            w.cx.simulate_resize(gpui_kit::size(px(width as f32), px(700.)));
            w.frames(1);
            let gear = bounds(&mut w, "cl-settings");
            assert!(gear.right() <= px(width as f32 - 8.), "{lang:?}, {text} %, {width}: {gear:?}");
        }
    }
    crate::i18n::set_lang(Lang::En);
}

/// The first start in the smallest window: the button that adds a torrent is whole, over the pane.
#[gpui_kit::test]
fn the_first_button_is_whole_in_the_smallest_window(cx: &mut TestAppContext) {
    for text in [100, 125] {
        let start = StartOptions::default();
        let prefs = with_density(Density::Normal, text);
        let mut w = open_with(cx, Look::Classic, Scenario::Empty, prefs, start);
        for (width, height) in [(960., 640.), (1200., 820.)] {
            w.cx.simulate_resize(gpui_kit::size(px(width), px(height)));
            w.frames(3);
            let (add, pane) = (bounds(&mut w, "cl-empty-add"), bounds(&mut w, "cl-strip"));
            assert!(add.bottom() <= pane.top(), "{text} %, {width}×{height}: {add:?} over {pane:?}");
            assert!(!w.drawn("cl-head"), "no header over nothing");
        }
    }
}
