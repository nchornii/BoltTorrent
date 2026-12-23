//! Polishing Tablo's list (2026-12-22): one bar, buttons that cover no number, an order that stands
//! still under the pointer, the queue moved by hand, one header.

use std::sync::Arc;

use gpui_kit::{Bounds, Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px};

use super::{Win, open_with, selected};
use crate::{
    api::{BackendEvent, StateName, Torrent, demo::Scenario},
    model::{Filter, SortKey, StartOptions, ViewMode},
    prefs::{Look, Prefs},
};

fn list(cx: &mut TestAppContext, scenario: Scenario, view: ViewMode) -> Win {
    let mut w = open_with(cx, Look::Tablo, scenario, Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| m.set_view(view, cx));
    w.frames(2);
    w
}

impl Win {
    pub(super) fn at(&mut self, selector: String) -> Option<Bounds<Pixels>> {
        self.settle();
        self.cx.debug_bounds(selector.leak())
    }

    /// The hash of the torrent whose name begins so.
    pub(super) fn named(&mut self, name: &str) -> String {
        self.read(|m| {
            let all = &m.snap.as_deref().unwrap().torrents;
            all.iter().find(|t| t.name.starts_with(name)).unwrap_or_else(|| panic!("no {name}")).info_hash.clone()
        })
    }

    pub(super) fn row(&mut self, name: &str) -> Bounds<Pixels> {
        let h = self.named(name);
        self.at(format!("torrent-row-{h}")).unwrap_or_else(|| panic!("{name} is not drawn"))
    }

    pub(super) fn point_at(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.frames(2);
    }

    /// The names drawn in the list from top to bottom.
    pub(super) fn names(&mut self) -> Vec<String> {
        let all = self.read(|m| {
            let s = m.snap.as_deref().unwrap();
            s.torrents.iter().map(|t| (t.info_hash.clone(), t.name.clone())).collect::<Vec<_>>()
        });
        let mut seen: Vec<(f32, String)> = Vec::new();
        for (h, name) in all {
            if let Some(b) = self.at(format!("torrent-row-{h}")) {
                seen.push((b.top().as_f32(), name));
            }
        }
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        seen.into_iter().map(|x| x.1).collect()
    }

    /// The engine sends the list again with these changes in it.
    pub(super) fn engine_says(&mut self, change: impl Fn(&mut Vec<Torrent>)) {
        self.update_model(|m, cx| {
            let mut s = m.snap.as_deref().unwrap().clone();
            change(&mut s.torrents);
            m.win.snap_at = None;
            m.on_event(BackendEvent::Snapshot(Arc::new(s)), cx);
        });
        self.frames(1);
    }
}

/// The button goes down at `from`, the pointer travels to `to`; the caller lets go.
pub(super) fn pull(w: &mut Win, from: Point<Pixels>, to: Point<Pixels>) {
    let none = Modifiers::none();
    w.cx.simulate_mouse_move(from, None, none);
    w.frames(1);
    w.cx.simulate_mouse_down(from, MouseButton::Left, none);
    for k in 1..=4 {
        let f = k as f32 / 4.;
        let p = point(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
        w.cx.simulate_mouse_move(p, Some(MouseButton::Left), none);
        w.frames(1);
    }
}

pub(super) fn drop_at(w: &mut Win, at: Point<Pixels>) {
    w.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    w.settle();
    w.frames(2);
}

/// The names of the queue, the first one first, as the engine has it.
pub(super) fn queue(w: &mut Win) -> Vec<String> {
    let all = w.read(|m| {
        let all = m.torrents_of(crate::api::Kind::Intake);
        crate::views::list::queue::line(&all).iter().map(|t| t.name.clone()).collect::<Vec<_>>()
    });
    all.iter().map(|n| n.split(' ').next().unwrap().to_owned()).collect()
}

pub(super) const QUEUE: [&str; 8] = ["Cosmos", "Open", "Tears", "OpenStreetMap", "Sintel", "Fedora", "Freesound", "Project"];

fn apart(a: &Bounds<Pixels>, b: &Bounds<Pixels>) -> bool {
    a.right() <= b.left() || b.right() <= a.left()
}

/// Pause, play, the folder and the menu come where the bar was: the percent and the speed stay.
#[gpui_kit::test]
fn a_rows_buttons_cover_no_number(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    let h = w.named("Kdenlive");
    let row = w.row("Kdenlive");
    assert!(w.at(format!("row-pause-{h}")).is_none());
    let bar = w.at(format!("row-bar-{h}")).unwrap();
    w.point_at(row.center());
    assert_eq!(w.row("Kdenlive"), row, "the row does not jump");
    let (figure, speed) = (
        w.at(format!("row-figure-{h}")).unwrap(),
        w.at(format!("row-speed-{h}")).unwrap(),
    );
    for what in ["pause", "play", "folder", "more"] {
        let b = w.at(format!("row-{what}-{h}")).unwrap_or_else(|| panic!("{what}"));
        assert!(b.left() >= bar.left() && b.right() <= bar.right(), "{what}: {b:?}, {bar:?}");
        assert!(apart(&b, &figure) && apart(&b, &speed), "{what}");
    }
    w.click_at(format!("row-pause-{h}").leak());
    w.wait(|m| m.torrent(&h).unwrap().state == StateName::Paused);
    // A picture of a system has nothing to play.
    let h = w.named("Fedora");
    let at = w.row("Fedora").center();
    w.point_at(at);
    assert!(w.at(format!("row-play-{h}")).is_none() && w.at(format!("row-folder-{h}")).is_some());
}

/// An error has the bar's room for its sentence, and a button that opens what mends it.
#[gpui_kit::test]
fn an_error_says_all_of_it_and_leads_to_the_fix(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Troubles, ViewMode::Rows);
    let (bad, good) = (w.named("Kdenlive"), w.named("Arch"));
    assert!(w.at(format!("row-bar-{bad}")).is_none() && w.at(format!("row-bar-{good}")).is_some());
    w.click_at(format!("row-fix-{bad}").leak());
    assert!(w.read(|m| m.fixes_open));
    // In a narrow list, where the buttons stand over the speed, it is not covered by them.
    w.keys("escape");
    w.engine_says(|all| {
        for t in all {
            (t.name, t.category) = ("A name that leaves no room for a bar beside it, 1".into(), None);
        }
    });
    w.cx.simulate_resize(gpui_kit::size(px(960.), px(640.)));
    w.frames(2);
    let at = w.at(format!("torrent-row-{bad}")).unwrap().center();
    w.point_at(at);
    assert!(w.at(format!("row-pause-{bad}")).is_none());
    w.click_at(format!("row-fix-{bad}").leak());
    assert!(w.read(|m| m.fixes_open));
}

/// The clock of the window, so many seconds after noon: the order by speed is worked out every five.
pub(super) fn noon_and(secs: u32) {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
    crate::clock::stop(day.and_hms_opt(12, secs / 60, secs % 60).unwrap());
}

pub(super) fn speeds(w: &mut Win, fast: &str) {
    let fast = fast.to_owned();
    w.engine_says(move |all| {
        for t in all.iter_mut().filter(|t| t.state == StateName::Downloading) {
            t.down_bps = if t.name.starts_with(&fast) { 9_000_000 } else { 1_000_000 };
        }
    });
}

/// Sorted by speed, the rows keep their places while the pointer is over them, and settle when it
/// goes.
#[gpui_kit::test]
fn rows_do_not_swap_under_the_pointer(cx: &mut TestAppContext) {
    noon_and(0);
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    speeds(&mut w, "Arch");
    w.update_model(|m, cx| m.set_sort(SortKey::Speed, cx));
    w.frames(1);
    let before = w.names();
    assert!(before[0].starts_with("Arch"), "{before:?}");
    let at = w.row("OpenStreetMap").center();
    w.point_at(at);
    noon_and(10);
    speeds(&mut w, "Kdenlive");
    assert_eq!(w.names(), before, "somebody aims at a row");
    // A menu open on a row holds them too, wherever the pointer is.
    w.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    w.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    w.point_at(point(px(20.), px(20.)));
    noon_and(20);
    speeds(&mut w, "Kdenlive");
    assert_eq!(w.names(), before);
    w.keys("escape");
    w.frames(1);
    assert!(w.names()[0].starts_with("Kdenlive"), "{:?}", w.names());
    // Another order asked for comes at once.
    let at = w.row("OpenStreetMap").center();
    w.point_at(at);
    w.update_model(|m, cx| m.set_sort(SortKey::Name, cx));
    w.frames(1);
    assert!(w.names().is_sorted(), "{:?}", w.names());
}

/// The table's own button pauses a row: it stays under the pointer until that leaves, so a double
/// click does not pause the next one too.
#[gpui_kit::test]
fn a_row_paused_by_its_button_stays_until_the_pointer_goes(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Plain, ViewMode::Table);
    let before = w.names();
    let h = w.named("Arch");
    let at = w.row("Arch").center();
    w.point_at(at);
    w.click_at(format!("tt-pause-{h}").leak());
    w.wait(|m| m.torrent(&h).unwrap().state == StateName::Paused);
    w.frames(1);
    assert_eq!(w.names(), before);
    w.point_at(point(px(20.), px(20.)));
    assert_ne!(w.names(), before, "it went to the paused ones");
    // The same where a filter shows only what runs.
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    w.update_model(|m, cx| m.set_filter(Filter::Active, cx));
    w.frames(1);
    let before = w.names();
    let at = w.row("Arch").center();
    w.point_at(at);
    w.click_at(format!("row-pause-{h}").leak());
    w.wait(|m| m.torrent(&h).unwrap().state == StateName::Paused);
    w.frames(1);
    assert_eq!(w.names(), before);
    w.point_at(point(px(20.), px(20.)));
    assert!(!w.names().iter().any(|n| n.starts_with("Arch")));
}

/// A place in the queue is asked for: it shows at once, also under the pointer.
#[gpui_kit::test]
fn a_move_in_the_queue_shows_at_once(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    let at = w.row("Fedora").center();
    w.cx.simulate_click(at, Modifiers::none());
    w.point_at(at);
    w.keys("alt-home");
    w.frames(1);
    assert!(w.names()[0].starts_with("Fedora"), "{:?}", w.names());
}

/// Who moves by the keys keeps the row in sight when the order settles.
#[gpui_kit::test]
fn the_keyboards_row_stays_in_sight(cx: &mut TestAppContext) {
    noon_and(0);
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    let of = |i: usize, t: &Torrent, fast: u64| {
        let mut t = t.clone();
        (t.info_hash, t.name) = (format!("{i:040x}"), format!("Archive {i:03}"));
        t.down_bps = if i == 0 { fast } else { 1000 + i as u64 };
        t
    };
    let many = move |fast: u64| {
        move |all: &mut Vec<Torrent>| {
            let t = all.iter().find(|t| t.state == StateName::Downloading).unwrap().clone();
            *all = (0..200).map(|i| of(i, &t, fast)).collect();
        }
    };
    w.engine_says(many(9_000_000));
    w.update_model(|m, cx| m.set_sort(SortKey::Speed, cx));
    w.frames(1);
    let at = w.row("Archive 000").center();
    w.cx.simulate_click(at, Modifiers::none());
    w.point_at(point(px(20.), px(20.)));
    w.keys("down home");
    noon_and(10);
    w.engine_says(many(10));
    assert_eq!(selected(&mut w), Some(format!("{:040x}", 0)));
    let list = w.at("list-scroll".into()).unwrap();
    let row = w.row("Archive 000");
    assert!(row.top() >= list.top() && row.bottom() <= list.bottom() + px(1.), "{row:?} in {list:?}");
}

/// Del goes on down the list: the row that took the removed one's place is selected.
#[gpui_kit::test]
fn the_next_row_is_selected_after_a_removal(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    let names = w.names();
    let at = w.row(&names[1]).center();
    w.cx.simulate_click(at, Modifiers::none());
    let gone = selected(&mut w).unwrap();
    w.engine_says(move |all| all.retain(|t| t.info_hash != gone));
    let next = w.named(&names[2]);
    assert_eq!(selected(&mut w), Some(next));
    // The last one: the one above it.
    w.keys("end");
    let gone = selected(&mut w).unwrap();
    w.engine_says(move |all| all.retain(|t| t.info_hash != gone));
    let last = w.names().pop().unwrap();
    let last = w.named(&last);
    assert_eq!(selected(&mut w), Some(last));
}

/// A waiting download is dragged over the running ones: a line shows where it lands, and there it is.
#[gpui_kit::test]
fn a_download_is_dragged_to_another_place_in_the_queue(cx: &mut TestAppContext) {
    for view in [ViewMode::Rows, ViewMode::Table] {
        let mut w = list(cx, Scenario::Queue, view);
        assert_eq!(queue(&mut w), QUEUE);
        let (from, to) = (w.row("Fedora").center(), w.row("Cosmos"));
        w.point_at(from);
        let h = w.named("Fedora");
        assert!(w.at(format!("grip-{h}")).is_some(), "it promises the drag");
        let over = point(to.center().x, to.top() + px(4.));
        pull(&mut w, from, over);
        let line = w.at("queue-landing".into()).expect("the line");
        assert!((line.top() - to.top()).abs() < px(3.), "{line:?} {to:?}");
        drop_at(&mut w, over);
        assert_eq!(queue(&mut w)[..3], ["Fedora", "Cosmos", "Open"], "{view:?}");
        assert_eq!(selected(&mut w), Some(h));
        assert!(w.names()[0].starts_with("Fedora"), "it shows at once: {:?}", w.names());
        assert!(w.at("queue-landing".into()).is_none());

        // Several picked ones go together, in their order, wherever they were taken.
        let (a, b) = (w.named("Sintel"), w.named("Freesound"));
        w.update_model(|m, cx| m.set_picked(vec![b, a], cx));
        let (from, to) = (w.row("Freesound").center(), w.row("Open course"));
        let over = point(to.center().x, to.bottom() - px(4.));
        pull(&mut w, from, over);
        drop_at(&mut w, over);
        assert_eq!(queue(&mut w)[..5], ["Fedora", "Cosmos", "Open", "Sintel", "Freesound"], "{view:?}");
        assert_eq!(w.read(|m| m.picked.len()), 2, "they stay picked");

        // Let go where it was, and outside the list: nothing moves. The first is a click.
        w.update_model(|m, cx| m.set_picked(Vec::new(), cx));
        let was = queue(&mut w);
        let at = w.row("Cosmos").center();
        pull(&mut w, at, point(at.x + px(3.), at.y + px(1.)));
        drop_at(&mut w, at);
        let h = w.named("Cosmos");
        assert_eq!((queue(&mut w), selected(&mut w)), (was.clone(), Some(h)));
        pull(&mut w, at, point(px(30.), px(20.)));
        drop_at(&mut w, point(px(30.), px(20.)));
        assert_eq!(queue(&mut w), was);
        // Esc lets go of the drag.
        let to = w.row("Tears").center();
        pull(&mut w, at, point(to.x, to.y + px(9.)));
        assert!(w.drawn("queue-landing"));
        w.keys("escape");
        w.frames(1);
        assert!(!w.drawn("queue-landing"));
        drop_at(&mut w, to);
        assert_eq!(queue(&mut w), was);
    }
}

/// In the table the paused ones stand under a heading of their own: a waiting one dropped there
/// goes behind the last of its own group, where the line is.
#[gpui_kit::test]
fn a_drop_past_its_group_lands_at_the_groups_end(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Queue, ViewMode::Table);
    let (from, to) = (w.row("Tears").center(), w.row("Project").center());
    let last = w.row("Freesound");
    pull(&mut w, from, to);
    let line = w.at("queue-landing".into()).unwrap();
    assert!((line.top() - last.bottom()).abs() < px(3.), "{line:?} {last:?}");
    drop_at(&mut w, to);
    assert_eq!(queue(&mut w), ["Cosmos", "Open", "OpenStreetMap", "Sintel", "Fedora", "Freesound", "Tears", "Project"]);
    // A seed has no place in the queue and is not dragged.
    let seed = w.row("Big Buck").center();
    w.point_at(seed);
    let h = w.named("Big Buck");
    assert!(w.at(format!("grip-{h}")).is_none());
}

/// Sorted by something else the list cannot show the queue: it says so, with the way to it.
#[gpui_kit::test]
fn in_another_order_the_list_says_where_the_queue_is(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Queue, ViewMode::Rows);
    w.update_model(|m, cx| m.set_sort(SortKey::Size, cx));
    w.frames(1);
    let (from, to) = (w.row("Fedora").center(), w.row("OpenStreetMap").center());
    // In one go, as a quick hand does it.
    w.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    for _ in 0..2 {
        w.cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
        w.frames(1);
    }
    assert!(w.at("queue-landing".into()).is_none());
    drop_at(&mut w, to);
    assert_eq!(queue(&mut w), QUEUE);
    let show = w.read(|m| m.toasts.iter().find_map(|t| t.action.clone())).expect("the way to the queue");
    assert_eq!(show.label, "Show the queue");
    w.update_model(|m, cx| (show.run)(m, cx));
    assert_eq!(w.read(|m| m.cur_order().by), SortKey::State);
}

/// Alt+↑ and Alt+↓ move by a row one sees: all the picked, past a paused one of another group.
#[gpui_kit::test]
fn the_keys_move_the_picked_in_the_queue(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Queue, ViewMode::Table);
    // The paused one stands in the middle of the queue, and under another heading.
    let h = w.named("Project");
    let call = w.read(|m| m.backend().move_in_queue(&h, 3));
    w.update_model(|m, cx| m.act("", call, cx).detach());
    w.frames(2);
    assert_eq!(queue(&mut w)[2..5], ["Tears", "Project", "OpenStreetMap"]);
    let at = w.row("OpenStreetMap").center();
    w.cx.simulate_click(at, Modifiers::none());
    w.point_at(point(px(20.), px(20.)));
    w.keys("alt-up");
    w.frames(2);
    assert_eq!(queue(&mut w)[..5], ["Cosmos", "Open", "OpenStreetMap", "Tears", "Project"]);
    let two = vec![w.named("OpenStreetMap"), w.named("Tears")];
    w.update_model(|m, cx| m.set_picked(two, cx));
    w.keys("alt-down");
    w.frames(2);
    assert_eq!(queue(&mut w)[..6], ["Cosmos", "Open", "Project", "Sintel", "OpenStreetMap", "Tears"]);
}

/// One row over the list. The bar of the picked takes its place, not one pixel moves under it, and
/// the search box stays beside it.
#[gpui_kit::test]
fn the_bar_of_the_picked_takes_the_headers_place(cx: &mut TestAppContext) {
    // The table has no panel beside it: the bar is the only place for the commands.
    let mut w = list(cx, Scenario::Plain, ViewMode::Table);
    assert!(w.drawn("list-add") && w.drawn("list-tsearch") && w.drawn("list-search"));
    let (head, rows) = (w.at("list-header".into()).unwrap(), w.at("list-scroll".into()).unwrap());
    let two = vec![w.named("Arch"), w.named("Kdenlive")];
    w.update_model(|m, cx| m.set_picked(two.clone(), cx));
    w.frames(2);
    assert_eq!(w.at("list-header".into()).unwrap(), head);
    assert_eq!(w.at("list-scroll".into()).unwrap(), rows);
    assert!(!w.drawn("list-add") && w.drawn("list-search"));
    // Both run: there is nothing to resume.
    assert!(w.drawn("bulk-pause") && !w.drawn("bulk-resume"));
    w.click_at("bulk-pause");
    w.wait(|m| two.iter().all(|h| m.torrent(h).unwrap().state == StateName::Paused));
    w.frames(2);
    assert!(!w.drawn("bulk-pause") && w.drawn("bulk-resume"));
    // The rest is the row's menu, for all of them.
    w.click_at("bulk-more");
    w.frames(1);
    assert!(w.drawn("menu-Check"));
    w.keys("escape");
    assert_eq!(w.read(|m| m.picked.len()), 2, "Esc closed the menu, not the picked");
    w.click_at("bulk-remove");
    assert_eq!(w.read(|m| m.removing.clone().map(|v| v.len())), Some(2));
    w.keys("escape escape");
    w.frames(2);
    assert!(w.drawn("list-add"));
}

/// Rows and the table are a click apart over the list, also when it has too few states for filters
/// (all four seeds waiting for the adapter: the left of the row stood empty).
#[gpui_kit::test]
fn the_view_is_switched_over_the_list(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    for mode in [crate::api::Kind::Intake, crate::api::Kind::Air] {
        w.update_model(|m, cx| m.set_mode(mode, cx));
        w.frames(2);
        let (head, switch) = (w.at("list-header".into()).unwrap(), w.at("list-view".into()).unwrap());
        assert_eq!(switch.left(), head.left(), "the first thing in the row");
        for (id, view) in [("list-table", ViewMode::Table), ("list-rows", ViewMode::Rows)] {
            w.click_at(id);
            w.frames(2);
            assert_eq!(w.read(|m| m.view), view);
            assert!(w.drawn("list-rows") && w.drawn("list-table"));
        }
    }
}

/// The order and the other way round are one menu; the order that is on stays as it runs when it is
/// picked again. Beside the table it has the summary.
#[gpui_kit::test]
fn the_order_is_one_menu(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    let pick = |w: &mut Win, label: &str| {
        w.click_at("list-sort");
        w.frames(1);
        let i = w.read(|m| {
            crate::views::list::menu::order_menu(m.scope(), m.cur_order(), m.view, m.side_open)
                .iter()
                .position(|e| e.item().is_some_and(|i| i.label == label))
                .unwrap_or_else(|| panic!("no {label}"))
        });
        w.click_at(format!("list-popup-{i}").leak());
        w.frames(2);
    };
    pick(&mut w, "By size");
    let order = |w: &mut Win| w.read(|m| (m.cur_order().by, m.cur_order().turned));
    assert_eq!(order(&mut w), (SortKey::Size, false));
    pick(&mut w, "By size");
    assert_eq!(order(&mut w), (SortKey::Size, false));
    let down = w.names();
    pick(&mut w, "The other way round");
    assert_eq!(order(&mut w), (SortKey::Size, true));
    let mut up = w.names();
    up.reverse();
    assert_eq!(up, down);
    w.click_at("list-table");
    w.frames(2);
    assert!(!w.read(|m| m.side_open));
    pick(&mut w, "Summary and queue beside it");
    assert!(w.read(|m| m.side_open));
}

/// Del, Enter, Del: the dialog gives the keys back to the rows, and the next one is on.
#[gpui_kit::test]
fn del_goes_on_down_the_list(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    let names = w.names();
    let at = w.row(&names[1]).center();
    w.cx.simulate_click(at, Modifiers::none());
    w.point_at(point(px(20.), px(20.)));
    for name in &names[1..=2] {
        let on = w.named(name);
        w.keys("delete");
        assert_eq!(w.read(|m| m.removing.clone()), Some(vec![on.clone()]));
        w.keys("enter");
        w.wait(|m| m.torrent(&on).is_none());
        w.frames(2);
    }
    assert_eq!(w.names().len(), names.len() - 2);
    w.keys("down");
    let next = w.named(&names[4]);
    assert_eq!(selected(&mut w), Some(next));
}

/// Letters go to a name, a Space among them pauses nothing; PageDown goes by a screen.
#[gpui_kit::test]
fn typing_goes_to_a_name_and_pages_by_the_screen(cx: &mut TestAppContext) {
    for view in [ViewMode::Rows, ViewMode::Table] {
        let mut w = list(cx, Scenario::Plain, view);
        let at = w.row("Arch").center();
        w.cx.simulate_click(at, Modifiers::none());
        let states = |w: &mut Win| w.read(|m| m.list_torrents().iter().map(|t| t.state).collect::<Vec<_>>());
        let was = states(&mut w);
        let on = |w: &mut Win| {
            let h = selected(w).unwrap();
            w.read(|m| m.torrent(&h).unwrap().name.clone())
        };
        w.keys("s i");
        assert_eq!(on(&mut w), "Sintel 4K", "{view:?}");
        w.keys("n t e l space 4");
        assert_eq!(on(&mut w), "Sintel 4K");
        assert_eq!(states(&mut w), was, "the Space belongs to the name");

        let t = w.read(|m| m.list_torrents()[0].clone());
        w.engine_says(move |all| {
            *all = (0..300)
                .map(|i| {
                    let mut t = t.clone();
                    (t.info_hash, t.name) = (format!("{i:040x}"), format!("Archive {i:03}"));
                    t.queue_pos = Some(i);
                    t
                })
                .collect();
        });
        let at = w.row("Archive 000").center();
        w.cx.simulate_click(at, Modifiers::none());
        w.keys("pagedown");
        let far: usize = on(&mut w)[8..].parse().unwrap();
        assert!(far > 4 && far < 40, "{view:?}: {far}");
        let (row, list) = (w.row(&format!("Archive {far:03}")), w.at("list-scroll".into()).unwrap());
        assert!(row.bottom() <= list.bottom() + px(1.));
        w.keys("shift-pagedown");
        assert_eq!(w.read(|m| m.picked.len()), far + 1);
        w.keys("pageup pageup pageup");
        assert_eq!(on(&mut w), "Archive 000");
    }
}

/// Nothing in the list under that name: Search takes the words, or everything is shown again.
#[gpui_kit::test]
fn a_name_that_is_not_in_the_list_goes_to_search(cx: &mut TestAppContext) {
    let mut w = list(cx, Scenario::Plain, ViewMode::Rows);
    w.keys("ctrl-f");
    w.type_text("dune part");
    w.frames(1);
    assert!(w.names().is_empty());
    w.click_at("list-seek");
    assert!(w.read(|m| m.search_open));
    w.update_model(|m, cx| m.open_search(false, cx));
    w.frames(1);
    w.click_at("list-show-all");
    assert!(w.read(|m| m.search.is_empty()));
    w.frames(1);
    assert!(!w.names().is_empty());
    // It is in the list, only not under this filter: no word of the internet, and the way to it.
    w.update_model(|m, cx| {
        m.set_filter(Filter::Done, cx);
        m.set_search("arch".into(), cx);
    });
    w.frames(1);
    assert!(w.names().is_empty() && !w.drawn("list-seek"));
    w.click_at("list-show-all");
    w.frames(1);
    assert_eq!(w.names(), ["Arch Linux 2026.12.01"]);
}
