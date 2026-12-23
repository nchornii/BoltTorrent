//! Round 25: Tablo's table («Таблица»). Its headings sort, move and resize, its menu shows and
//! hides columns, and its rows stand in groups with their sums.

use gpui_kit::{Bounds, Modifiers, MouseButton, Pixels, TestAppContext, point, px};

use super::{Win, air_on, on_both, open_with, selected};
use crate::{
    api::{StateName, demo::Scenario},
    layout::{Column, GroupBy, ListTable},
    model::{Order, SortKey, StartOptions, ViewMode},
    prefs::Look,
    views::list::menu::{Entry, Pick, TableAct, columns_menu},
};

/// Downloads and seeds in one list, in the table.
fn table(cx: &mut TestAppContext) -> Win {
    let start = StartOptions::default();
    let mut w = open_with(cx, Look::Tablo, Scenario::Normal, air_on(), start);
    w.update_model(|m, cx| {
        m.edit_layout(|l| l.tabs.merged = true, cx);
        m.set_view(ViewMode::Table, cx);
    });
    w.frames(2);
    w
}

impl Win {
    fn spot(&mut self, selector: String) -> Option<Bounds<Pixels>> {
        self.settle();
        self.cx.debug_bounds(selector.leak())
    }

    fn order(&mut self) -> Order {
        self.read(|m| m.cur_order())
    }

    fn list_table(&mut self) -> ListTable {
        self.read(|m| m.prefs.layout.tablo.table.clone())
    }

    /// The torrents of the table from top to bottom.
    fn rows(&mut self) -> Vec<String> {
        let hashes = self.read(|m| {
            let s = m.snap.as_deref().unwrap();
            s.torrents.iter().map(|t| t.info_hash.clone()).collect::<Vec<_>>()
        });
        let mut seen: Vec<(f32, String)> = hashes
            .into_iter()
            .filter_map(|h| {
                let b = self.spot(format!("torrent-row-{h}"))?;
                Some((b.top().as_f32(), h))
            })
            .collect();
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        seen.into_iter().map(|x| x.1).collect()
    }

    fn states(&mut self) -> Vec<StateName> {
        let rows = self.rows();
        self.read(|m| rows.iter().map(|h| m.torrent(h).unwrap().state).collect())
    }

    /// The line of the open columns' menu that does `act`.
    fn menu_line(&mut self, act: TableAct) {
        let i = columns_menu(&self.list_table(), |_| None)
            .iter()
            .position(|e| matches!(e, Entry::Item(i) if i.pick == Pick::Table(act)))
            .unwrap();
        self.click_at(format!("list-popup-{i}").leak());
        self.frames(1);
    }

    fn drag(&mut self, from: gpui_kit::Point<Pixels>, to: gpui_kit::Point<Pixels>) {
        let none = Modifiers::none();
        self.cx.simulate_mouse_move(from, None, none);
        self.cx.simulate_mouse_down(from, MouseButton::Left, none);
        for k in 1..=4 {
            let f = k as f32 / 4.;
            let p = point(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
            self.cx.simulate_mouse_move(p, Some(MouseButton::Left), none);
            self.frames(1);
        }
        self.cx.simulate_mouse_up(to, MouseButton::Left, none);
        self.frames(1);
    }
}

#[gpui_kit::test]
fn a_heading_sorts_and_turns_the_order_round(cx: &mut TestAppContext) {
    let mut w = table(cx);
    assert_eq!(w.order(), Order::default());
    w.click_at("th-Size");
    assert_eq!(w.order(), Order { by: SortKey::Size, turned: false });
    w.frames(1);
    let down = w.rows();
    let sizes = |w: &mut Win, rows: &[String]| {
        w.read(|m| rows.iter().map(|h| m.torrent(h).unwrap().selected_bytes).collect::<Vec<_>>())
    };
    let s = sizes(&mut w, &down);
    assert!(s.len() > 4 && s.is_sorted_by(|a, b| a >= b), "{s:?}");
    w.click_at("th-Size");
    assert!(w.order().turned);
    w.frames(1);
    let up = w.rows();
    let s = sizes(&mut w, &up);
    assert!(s.is_sorted(), "{s:?}");
    // A column the sort menu has no line for: the menu gets one for as long as it is in use.
    w.click_at("th-Peers");
    assert_eq!(w.order(), Order { by: SortKey::Col(Column::Peers), turned: false });
    // Kept with the window's layout, each list its own.
    let kept = w.read(|m| m.prefs.layout.tablo.orders);
    assert_eq!(kept.all.by, SortKey::Col(Column::Peers));
    assert_eq!(kept.air, Order::default());
}

#[gpui_kit::test]
fn states_stand_in_groups_that_fold(cx: &mut TestAppContext) {
    let mut w = table(cx);
    let states = w.states();
    let first = |s| states.iter().position(|x| *x == s).unwrap();
    assert!(first(StateName::Error) < first(StateName::Downloading), "{states:?}");
    let head = ["tt-group-Downloading", "tt-group-Качаются"]
        .into_iter()
        .find(|s| w.drawn(s))
        .expect("the heading of the downloads");
    w.click_at(head);
    w.frames(1);
    let folded = w.states();
    assert!(folded.len() >= 2 && !folded.contains(&StateName::Downloading), "{folded:?}");
    // The keys go from the last row above the folded group to the first one under it.
    let rows = w.rows();
    let hash = rows[0].clone();
    w.update_model(|m, cx| m.select(Some(hash), cx));
    w.click_at(format!("torrent-row-{}", rows[0]).leak());
    w.keys("down");
    assert_eq!(selected(&mut w).as_ref(), Some(&rows[1]));
    // What is shown from elsewhere opens its group.
    let hidden = w.read(|m| {
        let s = m.snap.as_deref().unwrap();
        let t = s.torrents.iter().find(|t| t.state == StateName::Downloading);
        t.unwrap().info_hash.clone()
    });
    let h = hidden.clone();
    w.update_model(|m, cx| m.show_in_list(h, cx));
    w.frames(2);
    assert!(w.spot(format!("torrent-row-{hidden}")).is_some());
    // In any other order there are no headings of states.
    w.click_at("th-Name");
    w.frames(1);
    assert!(!w.drawn(head));
}

#[gpui_kit::test]
fn the_columns_menu_stays_open_while_columns_are_picked(cx: &mut TestAppContext) {
    let mut w = table(cx);
    assert!(w.drawn("th-Peers") && !w.drawn("th-Ratio"));
    w.click_at("th-columns");
    w.frames(1);
    w.menu_line(TableAct::Column(Column::Ratio));
    w.menu_line(TableAct::Column(Column::Peers));
    w.frames(1);
    assert!(!w.drawn("th-Peers"), "hidden");
    assert!(!w.list_table().hidden.contains(&Column::Ratio));
    assert!(w.drawn("list-popup-1"), "still open");
    assert!(w.drawn("tt-foot"));
    w.menu_line(TableAct::Totals);
    assert!(!w.drawn("tt-foot"));
    // Groups of a category come with any order, and take the place of the states'.
    w.menu_line(TableAct::Group(GroupBy::Category));
    assert!(w.drawn("tt-group-Linux"));
    w.menu_line(TableAct::Reset);
    w.frames(1);
    let t = w.list_table();
    assert_eq!(t.hidden, ListTable::EXTRA);
    assert_eq!((t.group, t.totals), (GroupBy::Category, false), "only the columns go back");
    assert!(w.drawn("th-Peers"));
}

#[gpui_kit::test]
fn a_heading_moves_and_its_edge_resizes(cx: &mut TestAppContext) {
    on_both(|| {
        let mut w = table(cx);
        // Wide enough for the name to have 30 px to give.
        w.cx.simulate_resize(gpui_kit::size(px(1300.), px(800.)));
        w.frames(2);
        let size = w.spot("th-Size".into()).unwrap();
        let down = w.spot("th-Down".into()).unwrap();
        // Dropped on the left half of «Приём» it stands before it.
        w.drag(size.center(), point(down.left() + px(6.), down.center().y));
        let cols = w.list_table().columns;
        let at = |c| cols.iter().position(|x| *x == c).unwrap();
        assert_eq!(at(Column::Size) + 1, at(Column::Down), "{cols:?}");
        assert_eq!(w.order(), Order::default(), "a drag does not sort");
        let now = w.spot("th-Size".into()).unwrap();
        assert!(now.left() < w.spot("th-Down".into()).unwrap().left());

        // Its left edge gives it 30 px of the name; the others keep their widths.
        let name = w.spot("th-Name".into()).unwrap();
        let up = w.spot("th-Up".into()).unwrap();
        let edge = w.spot("th-edge-Size".into()).unwrap().center();
        w.drag(edge, point(edge.x - px(30.), edge.y));
        let wide = w.spot("th-Size".into()).unwrap();
        assert!((wide.size.width - now.size.width - px(30.)).abs() < px(1.5), "{wide:?} {now:?}");
        let less = w.spot("th-Name".into()).unwrap();
        assert!((name.size.width - less.size.width - px(30.)).abs() < px(2.), "{less:?}");
        assert_eq!(w.spot("th-Up".into()).unwrap().size.width, up.size.width);
        assert!(w.list_table().widths.contains_key(&Column::Size));
    });
}

/// The buttons of a row come with the pointer and take their room from the name: no figure moves.
#[gpui_kit::test]
fn a_rows_buttons_do_not_move_its_figures(cx: &mut TestAppContext) {
    let mut w = table(cx);
    let hash = w.rows()[2].clone();
    let row = w.spot(format!("torrent-row-{hash}")).unwrap();
    assert!(w.spot(format!("tt-pause-{hash}")).is_none());
    w.cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    w.frames(2);
    let pause = w.spot(format!("tt-pause-{hash}")).expect("the buttons");
    let name = w.spot("th-Name".into()).unwrap();
    assert!(pause.left() > name.left() && pause.right() < name.right());
    assert_eq!(w.spot(format!("torrent-row-{hash}")).unwrap(), row);
    let before = w.read(|m| m.torrent(&hash).unwrap().state);
    w.click_at(format!("tt-pause-{hash}").leak());
    w.wait(|m| m.torrent(&hash).unwrap().state != before);
    assert_eq!(selected(&mut w), Some(hash));
}
