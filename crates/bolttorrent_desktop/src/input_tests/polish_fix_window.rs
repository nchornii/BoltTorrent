//! What the review of the polished window found (2026-12-22): which dialog is over which, Classic's
//! list under the hand and in the queue, thousands picked.

use gpui_kit::{Context, Modifiers, MouseButton, TestAppContext, point, px};

use super::{
    Win, click_first_row, open_with,
    polish_list::{QUEUE, drop_at, noon_and, pull, queue, speeds},
    selected,
};
use crate::{
    api::{Kind, StateName, demo::Scenario},
    layout::{ClassicLayout, Column, GroupBy},
    model::{AppModel, StartOptions},
    prefs::{Look, Prefs},
};

const MAGNET: &str = "magnet:?xt=urn:btih:5a8062c076fa85e8056451c0d9aa04349ae27909&dn=Some+Film";

fn plain(cx: &mut TestAppContext, look: Look) -> Win {
    let mut w = open_with(cx, look, Scenario::Plain, Prefs::default(), StartOptions::default());
    w.frames(2);
    w
}

type Open = fn(&mut AppModel, &mut Context<AppModel>);

fn first(m: &AppModel) -> Vec<String> {
    vec![m.snap.as_ref().unwrap().torrents[0].info_hash.clone()]
}

/// Every dialog a torrent can come in over, opened in Explorer or dropped.
const DIALOGS: [(&str, Open); 20] = [
    ("free up space", |m, cx| m.open_space(None, cx)),
    ("the month's picture", |m, cx| {
        m.open_month_picture(chrono::NaiveDate::from_ymd_opt(2026, 11, 1), cx)
    }),
    ("awards", |m, cx| m.open_achievements(true, None, cx)),
    ("palette", |m, cx| m.open_palette(true, cx)),
    ("the card of shortcuts", |m, cx| m.open_keys(true, cx)),
    ("search", |m, cx| m.open_search(true, cx)),
    ("rss", |m, cx| m.open_rss(true, cx)),
    ("settings", |m, cx| m.open_settings(true, None, cx)),
    ("log", |m, cx| m.open_logs(true, cx)),
    ("create", |m, cx| m.open_create(true, cx)),
    ("session statistics", |m, cx| m.open_session_stats(true, cx)),
    ("plugins", |m, cx| m.open_plugins(true, cx)),
    ("edit", |m, cx| m.ask_edit(Some(first(m)), cx)),
    ("speeds", |m, cx| m.edit_speeds(crate::model::SpeedList::Down, cx)),
    ("remove", |m, cx| m.ask_remove(Some(first(m)), cx)),
    ("add peers", |m, cx| m.ask_add_peers(first(m).pop(), cx)),
    ("replace trackers", |m, cx| m.ask_replace_trackers(Some(first(m)), cx)),
    ("settings file", |m, cx| m.open_settings_file(Some(crate::model::SettingsFile::Export), cx)),
    ("what to fix", |m, cx| m.open_fixes(true, cx)),
    ("remote", |m, cx| m.open_remote(true, cx)),
];

/// A torrent that comes in over any dialog is asked about in sight: nothing lies over the add
/// dialog, the keys are its own, and Esc closes it alone.
#[gpui_kit::test]
fn an_incoming_torrent_is_asked_about_in_sight(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        for (name, open) in DIALOGS {
            let what = format!("{look:?}, {name}");
            let mut w = plain(cx, look);
            click_first_row(&mut w, look);
            w.update_model(open);
            w.frames(3);
            assert!(!w.drawn("g-start"), "{what}");
            w.update_model(|m, cx| m.take_incoming(&[MAGNET.to_owned()], cx));
            w.frames(3);
            assert!(w.drawn("g-start"), "{what}");
            assert!(w.read(|m| m.gate.is_some() && !m.gate_covered() && !m.keys_open), "{what}");
            w.keys("escape");
            w.frames(3);
            assert!(w.read(|m| m.gate.is_none()), "{what}: Esc is the add dialog's");
            // Whatever is under it goes by Esc too, and the arrows are the list's again.
            for _ in 0..3 {
                if w.read(|m| m.modal_open() || m.fixes_open) {
                    w.keys("escape");
                    w.frames(2);
                }
            }
            assert!(!w.read(|m| m.modal_open()), "{what}");
            let was = selected(&mut w);
            w.keys("down");
            assert_ne!(selected(&mut w), was, "{what}: the arrows move the list");
        }
    }
}

/// A question keeps the keys when a torrent comes in under it, and hands them over once answered.
#[gpui_kit::test]
fn a_question_is_answered_before_an_incoming_torrent(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    let n = w.read(|m| m.snap.as_ref().unwrap().torrents.len());
    w.update_model(|m, cx| {
        let run: crate::model::ToastRun =
            std::rc::Rc::new(|m: &mut AppModel, cx: &mut Context<AppModel>| m.set_search("answered".into(), cx));
        crate::views::session_ctl::ask(m, crate::views::session_ctl::exit_question(3, run), cx)
    });
    w.frames(3);
    w.update_model(|m, cx| m.take_incoming(&[MAGNET.to_owned()], cx));
    w.frames(3);
    w.keys("enter");
    w.frames(3);
    assert!(w.read(|m| m.win.confirm.is_none() && m.search == "answered" && m.gate.is_some()));
    assert_eq!(w.read(|m| m.snap.as_ref().unwrap().torrents.len()), n);
    w.keys("escape");
    assert!(w.read(|m| m.gate.is_none()), "then the keys are the add dialog's");
}

// ---- Classic's table under the hand --------------------------------------------------------------

fn classic(cx: &mut TestAppContext, scenario: Scenario, edit: impl FnOnce(&mut ClassicLayout)) -> Win {
    let mut prefs = Prefs::default();
    edit(&mut prefs.layout.classic);
    let mut w = open_with(cx, Look::Classic, scenario, prefs, StartOptions::default());
    w.frames(2);
    w
}

fn pick(w: &mut Win, name: &str) {
    let at = w.row(name).center();
    w.cx.simulate_click(at, Modifiers::none());
    w.frames(1);
}

fn aside(w: &mut Win) {
    w.point_at(point(px(20.), px(20.)));
}

/// Del and Enter go on down the table, without and with headings; the last one hands over to the one
/// above it.
#[gpui_kit::test]
fn del_goes_on_down_classics_table(cx: &mut TestAppContext) {
    for group in [GroupBy::None, GroupBy::Status] {
        let mut w = classic(cx, Scenario::Plain, |l| l.group = group);
        let names = w.names();
        pick(&mut w, &names[1]);
        aside(&mut w);
        for name in &names[1..=2] {
            let on = w.named(name);
            w.keys("delete");
            assert_eq!(w.read(|m| m.removing.clone()), Some(vec![on.clone()]), "{group:?}");
            w.keys("enter");
            w.wait(|m| m.torrent(&on).is_none());
            w.frames(2);
        }
        let next = w.named(&names[3]);
        assert_eq!(selected(&mut w), Some(next), "{group:?}");
        w.keys("end");
        let gone = selected(&mut w).unwrap();
        w.engine_says(move |all| all.retain(|t| t.info_hash != gone));
        let last = w.names().pop().unwrap();
        let last = w.named(&last);
        assert_eq!(selected(&mut w), Some(last), "{group:?}");
    }
}

/// Sorted by speed, Classic's rows keep their places while the pointer aims at one or a menu is
/// open, and settle at once when the hand goes, without waiting for the engine.
#[gpui_kit::test]
fn classics_rows_do_not_swap_under_the_pointer(cx: &mut TestAppContext) {
    for group in [GroupBy::None, GroupBy::Status] {
        noon_and(0);
        let mut w = classic(cx, Scenario::Plain, |l| (l.sort, l.group) = ((Column::Down, true), group));
        aside(&mut w);
        speeds(&mut w, "Arch");
        noon_and(6);
        speeds(&mut w, "Arch");
        let before = w.names();
        let at = w.row("Arch").center();
        w.point_at(at);
        noon_and(12);
        speeds(&mut w, "Kdenlive");
        assert_eq!(w.names(), before, "{group:?}: somebody aims at a row");
        w.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        w.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        aside(&mut w);
        noon_and(20);
        speeds(&mut w, "Kdenlive");
        assert_eq!(w.names(), before, "{group:?}: a menu is open");
        w.keys("escape");
        w.frames(1);
        let after = w.names();
        assert!(before[0].starts_with("Arch") && after[0].starts_with("Kdenlive"), "{group:?}: {after:?}");
        // Another order asked for comes at once.
        let at = w.row("Arch").center();
        w.point_at(at);
        w.update_model(|m, cx| m.edit_layout(|l| l.classic.sort = (Column::Added, true), cx));
        w.frames(1);
        assert_ne!(w.names(), after, "{group:?}");
    }
}

/// Under «Качаются» the button that pauses a row leaves it where it is until the pointer goes: a
/// second click does not pause the next one.
#[gpui_kit::test]
fn a_row_paused_under_a_filter_stays_until_the_pointer_goes(cx: &mut TestAppContext) {
    let mut w = classic(cx, Scenario::Plain, |_| ());
    w.click_at("cl-side-status-2");
    w.frames(1);
    let before = w.names();
    let h = w.named("Arch");
    let at = w.row("Arch").center();
    w.point_at(at);
    w.click_at("row-tool-go");
    w.wait(|m| m.torrent(&h).unwrap().state == StateName::Paused);
    w.frames(1);
    assert_eq!(w.names(), before);
    aside(&mut w);
    assert!(!w.names().iter().any(|n| n.starts_with("Arch")));
}

/// A waiting download is dragged to another place in the queue: a line shows where it lands. Several
/// go together; beside the table, back on its place and after Esc nothing moves.
#[gpui_kit::test]
fn classics_downloads_are_dragged_in_the_queue(cx: &mut TestAppContext) {
    let mut w = classic(cx, Scenario::Queue, |_| ());
    assert_eq!(queue(&mut w), QUEUE);
    let (from, to) = (w.row("Sintel").center(), w.row("Cosmos"));
    w.point_at(from);
    let h = w.named("Sintel");
    assert!(w.at(format!("grip-{h}")).is_some(), "it promises the drag");
    let over = point(to.center().x, to.top() + px(4.));
    pull(&mut w, from, over);
    let line = w.at("queue-landing".into()).expect("the line");
    assert!((line.top() - to.top()).abs() < px(3.), "{line:?} {to:?}");
    drop_at(&mut w, over);
    assert_eq!(queue(&mut w)[..3], ["Sintel", "Cosmos", "Open"]);
    assert_eq!(selected(&mut w), Some(h));
    assert!(w.names()[0].starts_with("Sintel"), "it shows at once: {:?}", w.names());
    assert!(!w.drawn("queue-landing"));

    let (a, b) = (w.named("Tears"), w.named("OpenStreetMap"));
    w.update_model(|m, cx| m.set_picked(vec![b, a], cx));
    let (from, to) = (w.row("OpenStreetMap").center(), w.row("Sintel"));
    let over = point(to.center().x, to.bottom() - px(4.));
    pull(&mut w, from, over);
    drop_at(&mut w, over);
    assert_eq!(queue(&mut w)[..5], ["Sintel", "Tears", "OpenStreetMap", "Cosmos", "Open"]);
    assert_eq!(w.read(|m| m.picked.len()), 2, "they stay picked");

    w.update_model(|m, cx| m.set_picked(Vec::new(), cx));
    let was = queue(&mut w);
    // A press that slipped is a click.
    let at = w.row("Cosmos").center();
    pull(&mut w, at, point(at.x + px(3.), at.y + px(1.)));
    drop_at(&mut w, at);
    let h = w.named("Cosmos");
    assert_eq!((queue(&mut w), selected(&mut w)), (was.clone(), Some(h)));
    // Over the sidebar it is on its way to a category: no line, and nothing of the queue moves.
    let side = point(px(60.), w.row("Tears").center().y);
    pull(&mut w, at, side);
    assert!(!w.drawn("queue-landing"));
    drop_at(&mut w, side);
    assert_eq!(queue(&mut w), was);
    let to = w.row("Tears").center();
    pull(&mut w, at, point(to.x, to.y - px(9.)));
    assert!(w.drawn("queue-landing"));
    w.keys("escape");
    w.frames(1);
    assert!(!w.drawn("queue-landing"));
    drop_at(&mut w, to);
    assert_eq!(queue(&mut w), was);
    // A seed has no place in the queue.
    let (seed, to) = (w.row("Big Buck").center(), w.row("Tears").center());
    w.point_at(seed);
    let h = w.named("Big Buck");
    assert!(w.at(format!("grip-{h}")).is_none());
    pull(&mut w, seed, to);
    assert!(!w.drawn("queue-landing"));
    drop_at(&mut w, to);
    assert_eq!(queue(&mut w), was);
    assert!(w.read(|m| m.toasts.is_empty()));
}

/// Under headings: by status a waiting one goes over the running ones, though they stand under
/// another heading, and stops at the paused ones; by category it stays among its own.
#[gpui_kit::test]
fn a_drag_under_headings_lands_where_it_will_be_seen(cx: &mut TestAppContext) {
    let mut w = classic(cx, Scenario::Queue, |l| l.group = GroupBy::Status);
    let (from, to) = (w.row("Tears").center(), w.row("Open course"));
    let over = point(to.center().x, to.top() + px(4.));
    pull(&mut w, from, over);
    let line = w.at("queue-landing".into()).expect("the line");
    assert!((line.top() - to.top()).abs() < px(3.), "{line:?} {to:?}");
    drop_at(&mut w, over);
    assert_eq!(queue(&mut w)[..3], ["Cosmos", "Tears", "Open"]);
    // Dropped far under everything it goes behind the last waiting one, not among the paused.
    let mut w = classic(cx, Scenario::Queue, |l| l.group = GroupBy::Status);
    w.cx.simulate_resize(gpui_kit::size(px(1300.), px(1100.)));
    w.frames(2);
    let (from, to) = (w.row("Tears").center(), w.row("Project").center());
    let last = w.row("Freesound");
    pull(&mut w, from, to);
    let line = w.at("queue-landing".into()).expect("the line");
    assert!((line.top() - last.bottom()).abs() < px(3.), "{line:?} {last:?}");
    drop_at(&mut w, to);
    assert_eq!(queue(&mut w)[5..], ["Freesound", "Tears", "Project"]);

    let mut w = classic(cx, Scenario::Queue, |l| l.group = GroupBy::Category);
    w.engine_says(|all| {
        for t in all {
            let films = t.name.starts_with("Tears") || t.name.starts_with("Sintel");
            t.category = films.then(|| "Films".to_owned());
        }
    });
    let (from, to) = (w.row("Sintel").center(), w.row("Cosmos").center());
    let first = w.row("Tears");
    // «Films» stand over «Без категории»: under them the line stops at the last of its own.
    assert!(first.top() < to.y);
    pull(&mut w, from, to);
    assert!(!w.drawn("queue-landing"), "it is the last of its own already");
    drop_at(&mut w, to);
    assert_eq!(queue(&mut w), QUEUE);
    let over = point(first.center().x, first.top() + px(4.));
    pull(&mut w, from, over);
    drop_at(&mut w, over);
    assert_eq!(queue(&mut w)[2..5], ["Sintel", "Tears", "OpenStreetMap"]);
}

/// Sorted by something else the table cannot show the queue: it says so, with the way to it. «№»
/// after another column is the queue's order, not that column's.
#[gpui_kit::test]
fn in_another_order_classic_says_where_the_queue_is(cx: &mut TestAppContext) {
    let mut w = classic(cx, Scenario::Queue, |l| l.sort = (Column::Size, true));
    let (from, to) = (w.row("Tears").center(), w.row("Cosmos").center());
    pull(&mut w, from, to);
    assert!(!w.drawn("queue-landing"));
    drop_at(&mut w, to);
    assert_eq!(queue(&mut w), QUEUE);
    let show = w.read(|m| m.toasts.iter().find_map(|t| t.action.clone())).expect("the way to the queue");
    assert_eq!(show.label, "Show the queue");
    w.update_model(|m, cx| (show.run)(m, cx));
    w.frames(1);
    assert!(w.names()[0].starts_with("Cosmos"), "{:?}", w.names());

    let mut w = classic(cx, Scenario::Queue, |l| {
        (l.sort, l.then) = ((Column::Num, false), Some((Column::Size, true)));
    });
    assert!(w.names()[0].starts_with("Cosmos") && w.names()[1].starts_with("Open course"), "{:?}", w.names());
}

/// The keys move all the picked, by the rows one sees; a drag near the edge scrolls the table.
#[gpui_kit::test]
fn classics_queue_by_the_keys_and_past_the_edge(cx: &mut TestAppContext) {
    let mut w = classic(cx, Scenario::Queue, |l| l.group = GroupBy::Status);
    pick(&mut w, "OpenStreetMap");
    let two = vec![w.named("OpenStreetMap"), w.named("Tears")];
    w.update_model(|m, cx| m.set_picked(two, cx));
    aside(&mut w);
    w.keys("alt-down");
    w.frames(2);
    assert_eq!(queue(&mut w)[..5], ["Cosmos", "Open", "Sintel", "Tears", "OpenStreetMap"]);
    for _ in 0..2 {
        w.keys("alt-up");
        w.frames(2);
    }
    assert_eq!(queue(&mut w)[..4], ["Cosmos", "Tears", "OpenStreetMap", "Open"]);

    let mut w = classic(cx, Scenario::Queue, |_| ());
    w.engine_says(|all| {
        let t = all.iter().find(|t| t.state == StateName::Queued).unwrap().clone();
        *all = (0..200)
            .map(|i| {
                let mut t = t.clone();
                (t.info_hash, t.name) = (format!("{i:040x}"), format!("Archive {i:03}"));
                t.queue_pos = Some(i);
                t
            })
            .collect();
    });
    let rows = w.at("cl-table".into()).unwrap();
    let from = w.row("Archive 002").center();
    let edge = point(from.x, rows.bottom() - px(6.));
    pull(&mut w, from, edge);
    for _ in 0..200 {
        w.cx.executor().advance_clock(std::time::Duration::from_millis(16));
        w.settle();
    }
    assert!(w.at(format!("torrent-row-{:040x}", 0)).is_none(), "the head of the queue is out of sight");
    assert!(w.drawn("queue-landing"));
    w.keys("escape");
}

/// A torrent gone while its menu is open takes the menu along, and the table has the keys.
#[gpui_kit::test]
fn a_menu_goes_with_its_torrent(cx: &mut TestAppContext) {
    let mut w = classic(cx, Scenario::Plain, |_| ());
    let names = w.names();
    pick(&mut w, &names[1]);
    w.keys("shift-f10");
    w.frames(2);
    assert!(w.drawn("row-menu"));
    // Another one goes: the menu stays.
    let other = w.named(&names[3]);
    w.engine_says(move |all| all.retain(|t| t.info_hash != other));
    assert!(w.drawn("row-menu"));
    let gone = w.named(&names[1]);
    w.engine_says(move |all| all.retain(|t| t.info_hash != gone));
    w.frames(2);
    assert!(!w.drawn("row-menu"));
    let was = selected(&mut w);
    w.keys("down");
    assert!(was.is_some() && selected(&mut w) != was, "the arrows are the table's");
}

// ---- the rest -----------------------------------------------------------------------------------

/// Five thousand picked: the question draws the names in sight, the last one too when it is
/// scrolled to, and a torrent that goes meanwhile leaves it.
#[gpui_kit::test]
fn the_question_about_thousands_draws_a_handful(cx: &mut TestAppContext) {
    let mut w = plain(cx, Look::Tablo);
    w.engine_says(|all| {
        let t = all.iter().find(|t| t.kind == Kind::Intake).unwrap().clone();
        *all = (0..5000)
            .map(|i| {
                let mut t = t.clone();
                (t.info_hash, t.name) = (format!("{i:040x}"), format!("Archive {i:04}"));
                t
            })
            .collect();
    });
    let drawn = |w: &mut Win, of: std::ops::Range<usize>| {
        of.filter(|i| w.cx.debug_bounds(format!("rm-name-{i}").leak()).is_some()).count()
    };
    w.update_model(|m, cx| {
        let all: Vec<String> = m.list_torrents().iter().map(|t| t.info_hash.clone()).collect();
        m.set_picked(all.clone(), cx);
        m.ask_remove(Some(all), cx);
    });
    w.frames(2);
    let n = drawn(&mut w, 0..5000);
    assert!((5..30).contains(&n), "{n} names are drawn");
    let over = w.at("rm-name-1".into()).unwrap().center();
    w.cx.simulate_event(gpui_kit::ScrollEvent {
        position: over,
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-200_000.))),
        modifiers: Modifiers::none(),
        touch_phase: gpui_kit::TouchPhase::Moved,
        source: gpui_kit::ScrollSource::Pointer,
    });
    w.frames(2);
    assert_eq!(drawn(&mut w, 4998..5000), 2);
    w.engine_says(|all| all.truncate(3));
    w.frames(2);
    assert_eq!(drawn(&mut w, 0..5000), 3);
    w.keys("enter");
    w.wait(|m| m.removing.is_none());
}

/// Each picture of the month drawn anew lets the last one go, and the closed dialog its own.
#[gpui_kit::test]
fn a_months_picture_leaves_the_graphics_memory(cx: &mut TestAppContext) {
    use crate::views::stats::month_dialog::DROPPED;
    let mut w = open_with(cx, Look::Tablo, Scenario::Normal, Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| m.open_stats(cx));
    w.scroll_to("stats-month-picture");
    w.click_at("stats-month-picture");
    w.tick_until("the picture is there", |w| {
        w.frames(1);
        w.drawn("month-named")
    });
    for _ in 0..3 {
        w.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(100));
        w.cx.executor().advance_clock(std::time::Duration::from_millis(100));
        w.settle();
    }
    let was = DROPPED.get();
    w.click_at("month-named");
    w.tick_until("the other picture is drawn", |w| {
        w.frames(1);
        DROPPED.get() == was + 1
    });
    w.keys("escape");
    w.tick_until("it is closed", |w| {
        w.frames(1);
        DROPPED.get() == was + 2
    });
}

/// A letter in the palette chooses among the commands made when it opened; a change in the window
/// makes them anew.
#[gpui_kit::test]
fn a_letter_makes_no_commands(cx: &mut TestAppContext) {
    use crate::views::palette::PaletteView;
    let found: std::rc::Rc<std::cell::RefCell<Option<gpui_kit::Entity<PaletteView>>>> = Default::default();
    let keep = found.clone();
    cx.update(|cx| {
        cx.observe_new(move |_: &mut PaletteView, _, cx| *keep.borrow_mut() = Some(cx.entity())).detach()
    });
    let mut w = plain(cx, Look::Tablo);
    let palette = found.borrow().clone().unwrap();
    let made = |w: &mut Win| w.cx.update(|_, cx| palette.read(cx).made);
    let was = made(&mut w);
    w.keys("ctrl-p");
    w.type_text("theme");
    assert_eq!(made(&mut w), was + 1);
    let quiet = |w: &mut Win| w.cx.update(|_, cx| palette.read(cx).shown_titles().join("|"));
    assert!(quiet(&mut w).contains("theme"));
    w.engine_says(|_| ());
    assert_eq!(made(&mut w), was + 2);
}
