use std::sync::Arc;

use gpui_kit::{AppContext as _, Modifiers, MouseButton, Pixels, Point, TestAppContext, px};

use super::{Win, click_first_row, open, open_with, selected};
use crate::{
    api::{BackendEvent, Kind, StateName, demo::Scenario},
    model::{AppModel, DetailsTab, Filter, PaneTab, StartOptions, ViewMode},
    prefs::{Look, Prefs},
    views::list::{actions, menu::RowAct},
};

fn picked(w: &mut Win) -> Vec<String> {
    w.read(|m| m.picked.clone())
}

pub(super) fn populate(w: &mut Win, count: usize) {
    w.update_model(|m, cx| {
        let mut s = m.snap.as_deref().unwrap().clone();
        let template = s
            .torrents
            .iter()
            .find(|t| t.kind == m.mode)
            .unwrap()
            .clone();
        s.torrents = (0..count)
            .map(|i| {
                let mut t = template.clone();
                t.info_hash = format!("{i:040x}");
                t.name = format!("Archive {i:05} • Копия");
                t
            })
            .collect();
        m.win.snap_at = None;
        m.on_event(BackendEvent::Snapshot(Arc::new(s)), cx);
    });
    w.settle();
}

/// A scroll, the pointer over the rows and the selection sort, filter and count nothing: the list is
/// gathered once for what the engine tells, and once for each other thing asked of it.
#[gpui_kit::test]
fn a_scroll_gathers_nothing(cx: &mut TestAppContext) {
    use crate::views::list::gathered::GATHERED;
    for view in [ViewMode::Table, ViewMode::Rows] {
        let mut w = open(cx, Look::Tablo);
        w.update_model(|m, cx| m.set_view(view, cx));
        populate(&mut w, 5_000);
        w.frames(3);
        // Over the rows they keep their places: that is another thing asked, once.
        let over = |y: f32| gpui_kit::point(px(500.), px(500. + y));
        w.cx.simulate_mouse_move(over(0.), None, Modifiers::none());
        w.frames(2);
        let before = GATHERED.get();
        for y in 0..10 {
            w.cx.simulate_mouse_move(over(8. * y as f32), None, Modifiers::none());
            w.cx.simulate_event(gpui_kit::ScrollEvent {
                position: over(8. * y as f32),
                delta: gpui_kit::ScrollDelta::Lines(gpui_kit::point(0., -3.)),
                ..Default::default()
            });
            w.frames(1);
        }
        assert_eq!(GATHERED.get(), before, "{view:?}");
        w.update_model(|m, cx| {
            let hash = m.list_torrents()[42].info_hash.clone();
            m.select(Some(hash), cx);
        });
        w.frames(2);
        assert_eq!(GATHERED.get(), before, "{view:?}, one selected");
        w.update_model(|m, cx| m.set_search("00042".into(), cx));
        w.frames(2);
        assert_eq!(GATHERED.get(), before + 1, "{view:?}, searched");
        populate(&mut w, 5_000);
        w.frames(2);
        assert_eq!(GATHERED.get(), before + 2, "{view:?}, the engine told");
    }
}

#[gpui_kit::test]
fn long_lists_scroll_to_both_ends_then_filter_without_stale_spacers(cx: &mut TestAppContext) {
    for (look, view) in [
        (Look::Tablo, ViewMode::Rows),
        (Look::Tablo, ViewMode::Table),
        (Look::Classic, ViewMode::Table),
    ] {
        let mut w = open(cx, look);
        w.update_model(|m, cx| m.set_view(view, cx));
        populate(&mut w, 1200);
        click_first_row(&mut w, look);
        w.keys("home");
        let first = selected(&mut w).unwrap();
        let at = row_center(&mut w, &first);
        w.cx.simulate_event(gpui_kit::ScrollEvent {
            position: at,
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                px(0.),
                px(-2400.),
            )),
            modifiers: Modifiers::none(),
            touch_phase: gpui_kit::TouchPhase::Moved,
            source: gpui_kit::ScrollSource::Pointer,
        });
        w.settle();
        assert!(
            w.cx.debug_bounds(format!("torrent-row-{first}").leak())
                .is_none(),
            "offscreen row was retained {look:?} {view:?}"
        );
        w.keys("end");
        let last = selected(&mut w).unwrap();
        assert_ne!(first, last);
        let y = row_center(&mut w, &last).y.as_f32();
        assert!(
            y > 0. && y < crate::theme::Fit::DESIGN.window.1,
            "last row y={y} {look:?} {view:?}"
        );
        w.clip(&first);
        w.keys("ctrl-f ctrl-v enter");
        assert_eq!(selected(&mut w), Some(first.clone()));
        assert!(row_center(&mut w, &first).y.as_f32() > 0.);
    }
}

#[gpui_kit::test]
#[ignore = "manual headless GPUI benchmark for 5k and 20k rows"]
fn measure_large_windows(cx: &mut TestAppContext) {
    use std::time::Instant;
    for (look, view) in [
        (Look::Tablo, ViewMode::Rows),
        (Look::Tablo, ViewMode::Table),
        (Look::Classic, ViewMode::Table),
    ] {
        let mut w = open(cx, look);
        w.update_model(|m, cx| m.set_view(view, cx));
        for count in [5000, 20000] {
            populate(&mut w, count);
            click_first_row(&mut w, look);
            let mut samples = Vec::new();
            for key in ["end", "home", "end", "home", "end"] {
                let t = Instant::now();
                w.keys(key);
                samples.push(t.elapsed().as_micros());
            }
            samples.sort();
            w.keys("ctrl-f");
            w.clip("Archive 00042");
            let t = Instant::now();
            w.keys("ctrl-v enter");
            let search = t.elapsed().as_micros();
            assert_eq!(selected(&mut w), Some(format!("{:040x}", 42)));
            println!(
                "{look:?} {view:?} {count} rows: median jump {} us, paste+find {search} us",
                samples[2]
            );
            w.keys("ctrl-f ctrl-a backspace escape");
        }
    }
}

fn row_center(w: &mut Win, hash: &str) -> Point<Pixels> {
    let selector = format!("torrent-row-{hash}").leak();
    w.cx.debug_bounds(selector).unwrap().center()
}

fn select_all(w: &mut Win, look: Look) -> Vec<String> {
    click_first_row(w, look);
    w.keys("home ctrl-a");
    let rows = picked(w);
    assert!(rows.len() > 4);
    rows
}

fn shrink_to(w: &mut Win, keep: &[String]) {
    w.update_model(|m, cx| {
        let mut s = m.snap.as_deref().unwrap().clone();
        s.torrents.retain(|t| keep.contains(&t.info_hash));
        m.win.snap_at = None;
        m.on_event(BackendEvent::Snapshot(Arc::new(s)), cx);
    });
}

#[gpui_kit::test]
fn filtering_keeps_commands_on_visible_rows_only(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let rows = select_all(&mut w, look);
        let keep = rows.last().unwrap().clone();
        // Paste in one go. A hand-typed hash with fewer than six digits is a name search.
        w.clip(&keep);
        w.keys("ctrl-f ctrl-v");
        assert_eq!(picked(&mut w), rows[rows.len() - 1..], "{look:?}");
        w.keys("alt-enter");
        // The one in sight: its own Options, no dialog for the hidden ones.
        assert!(w.read(|m| m.editing.is_none()), "{look:?}");
        assert_eq!(selected(&mut w), Some(keep.clone()));
        w.keys("ctrl-f");
        w.keys("enter");
        assert_eq!(selected(&mut w), Some(keep.clone()));
        w.keys("delete");
        assert_eq!(w.read(|m| m.removing.clone()), Some(vec![keep]));
        w.keys("escape");
        w.keys("ctrl-f");
        w.type_text("no such torrent here");
        assert_eq!(w.read(|m| m.search.clone()), "no such torrent here");
        assert!(picked(&mut w).is_empty());
        assert!(selected(&mut w).is_none());
        w.keys("alt-enter");
        assert!(!w.read(|m| m.modal_open()), "no hidden edit target");
    }
}

#[gpui_kit::test]
fn reversing_shift_shrinks_the_range_and_plain_navigation_ends_it(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let rows = select_all(&mut w, look);
        w.keys("escape home down shift-down shift-down shift-up");
        assert_eq!(picked(&mut w), rows[1..=2], "{look:?}");
        w.keys("shift-up shift-up");
        assert_eq!(picked(&mut w), rows[..=1]);
        w.keys("shift-end");
        assert_eq!(picked(&mut w), rows[1..]);
        w.keys("shift-home");
        assert_eq!(picked(&mut w), rows[..=1]);
        for key in ["down", "end", "home"] {
            w.keys("ctrl-a");
            w.keys(key);
            assert!(picked(&mut w).is_empty(), "{look:?} {key}");
        }
        w.keys("delete");
        assert_eq!(w.read(|m| m.removing.clone()), Some(vec![rows[0].clone()]));
    }
}

/// The torrent picked at the start is in sight already: the list opens at its first row.
#[gpui_kit::test]
fn the_list_opens_at_its_top(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let start = StartOptions {
            pick: Some("kdenlive".into()),
            ..StartOptions::default()
        };
        let mut w = open_with(cx, look, Scenario::Normal, crate::prefs::Prefs::default(), start);
        w.frames(3);
        let sel = selected(&mut w).expect("picked");
        let picked_y = row_center(&mut w, &sel).y;
        let hashes = w.read(|m| {
            m.list_torrents().iter().map(|t| t.info_hash.clone()).collect::<Vec<_>>()
        });
        let top = hashes
            .iter()
            .filter_map(|h| w.cx.debug_bounds(format!("torrent-row-{h}").leak()))
            .map(|b| b.top())
            .fold(picked_y, gpui_kit::Pixels::min);
        let at = row_center(&mut w, &sel);
        w.cx.simulate_click(at, Modifiers::none());
        w.settle();
        w.keys("home");
        let first = selected(&mut w).unwrap();
        let b = w.cx.debug_bounds(format!("torrent-row-{first}").leak()).unwrap();
        assert_eq!(b.top(), top, "{look:?}: the list was scrolled at the start");
        assert!(picked_y > b.bottom());
    }
}

#[gpui_kit::test]
fn inverting_everything_leaves_nothing_for_delete(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        select_all(&mut w, look);
        w.keys("ctrl-shift-a delete");
        assert!(w.read(|m| m.removing.is_none()), "{look:?}");
        assert!(picked(&mut w).is_empty());
        assert!(selected(&mut w).is_none());
        w.keys("ctrl-shift-a");
        assert_eq!(picked(&mut w).len(), w.read(|m| m.list_torrents().len()));
    }
}

#[gpui_kit::test]
fn ctrl_click_drops_a_row_and_shift_click_uses_the_same_anchor_as_keys(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let rows = select_all(&mut w, look);
        w.keys("escape home");
        let click = |w: &mut Win, i: usize, control| {
            let at = row_center(w, &rows[i]);
            let mods = Modifiers {
                control: control && !cfg!(target_os = "macos"),
                platform: control && cfg!(target_os = "macos"),
                shift: !control,
                ..Modifiers::none()
            };
            w.cx.simulate_click(at, mods);
            w.settle();
        };
        click(&mut w, 2, false);
        assert_eq!(selected(&mut w).as_ref(), Some(&rows[2]));
        w.keys("shift-up");
        assert_eq!(picked(&mut w), rows[..=1]);
        click(&mut w, 1, true);
        assert_eq!(selected(&mut w).as_ref(), Some(&rows[0]));
        click(&mut w, 0, true);
        w.keys("delete");
        assert!(w.read(|m| m.removing.is_none()), "{look:?}");
    }
}

#[gpui_kit::test]
fn search_in_a_short_list_selects_the_first_match_on_enter(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let hashes = w.read(|m| {
            m.list_torrents()
                .iter()
                .take(2)
                .map(|t| t.info_hash.clone())
                .collect::<Vec<_>>()
        });
        shrink_to(&mut w, &hashes);
        w.keys("ctrl-f");
        w.type_text("no such torrent");
        w.keys("enter");
        assert_eq!(w.read(|m| m.search.clone()), "no such torrent", "{look:?}");
        w.keys("ctrl-a");
        w.type_text(&hashes[1]);
        w.keys("enter ctrl-c");
        assert_eq!(selected(&mut w).as_ref(), Some(&hashes[1]));
        let name = w.read(|m| m.torrent(&hashes[1]).unwrap().name.clone());
        assert_eq!(w.clipboard(), Some(name));
        w.keys("ctrl-f");
        w.type_text(&hashes[0]);
        assert_eq!(w.read(|m| m.search.clone()), hashes[0]);
    }
}

#[gpui_kit::test]
fn a_dialog_losing_its_last_torrent_releases_the_window(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let rows = select_all(&mut w, Look::Tablo);
    w.keys("escape home shift-down delete");
    assert!(w.read(|m| m.removing.is_some()));
    shrink_to(&mut w, &rows[1..]);
    assert_eq!(w.read(|m| m.removing.clone()), Some(vec![rows[1].clone()]));
    shrink_to(&mut w, &rows[2..]);
    assert!(!w.read(|m| m.modal_open()));
    assert!(picked(&mut w).is_empty());
    w.update_model(|m, cx| m.ask_edit(Some(rows[2..=3].to_vec()), cx));
    let tags = w.find(&["add a tag", "добавить метку"]);
    w.click(&tags);
    w.type_text("archive");
    shrink_to(&mut w, &rows[3..]);
    assert_eq!(
        tags.value(&mut w.cx),
        "archive",
        "keep the draft for the remaining row"
    );
    shrink_to(&mut w, &rows[4..]);
    assert!(!w.read(|m| m.modal_open()));
    w.update_model(|m, cx| m.ask_add_peers(Some(rows[4].clone()), cx));
    shrink_to(&mut w, &rows[5..]);
    assert!(!w.read(|m| m.modal_open()));
    w.keys("ctrl-f");
    w.type_text("back");
    assert_eq!(w.read(|m| m.search.clone()), "back");
}

#[gpui_kit::test]
fn row_menu_outside_the_range_retargets_delete(cx: &mut TestAppContext) {
    for (look, view) in [
        (Look::Tablo, ViewMode::Rows),
        (Look::Tablo, ViewMode::Table),
        (Look::Classic, ViewMode::Table),
    ] {
        let mut w = open(cx, look);
        let rows = select_all(&mut w, look);
        w.keys("escape home shift-down");
        w.update_model(|m, cx| m.set_view(view, cx));
        assert_eq!(picked(&mut w), rows[..=1], "before menu {look:?} {view:?}");
        for i in [1, 2] {
            let at = row_center(&mut w, &rows[i]);
            w.cx.simulate_mouse_move(at, None, Modifiers::none());
            w.settle();
            w.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
            w.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
            w.settle();
            assert_eq!(
                selected(&mut w).as_ref(),
                Some(&rows[i]),
                "menu {look:?} {view:?} {i}"
            );
            if i == 1 {
                assert_eq!(
                    picked(&mut w),
                    rows[..=1],
                    "inside the range {look:?} {view:?}"
                );
            }
            w.keys("escape");
            if i == 1 {
                assert_eq!(picked(&mut w), rows[..=1], "after Esc {look:?} {view:?}");
            }
        }
        assert!(picked(&mut w).is_empty());
        w.keys("delete");
        assert_eq!(
            w.read(|m| m.removing.clone()),
            Some(vec![rows[2].clone()]),
            "{look:?} {view:?}"
        );
    }
}

#[gpui_kit::test]
fn statistics_cannot_act_on_hidden_rows_and_find_returns_to_the_list(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let rows = select_all(&mut w, look);
        w.update_model(|m, cx| m.open_stats(cx));
        w.keys("delete alt-enter");
        assert!(!w.read(|m| m.modal_open()), "{look:?}");
        w.keys("ctrl-f");
        assert!(!w.read(|m| m.stats_open));
        w.clip(&rows[2]);
        w.keys("ctrl-v enter");
        assert_eq!(selected(&mut w).as_ref(), Some(&rows[2]));
    }
}

fn states(w: &mut Win, rows: &[String]) -> Vec<StateName> {
    w.read(|m| rows.iter().map(|h| m.torrent(h).unwrap().state).collect())
}

/// Runs a command as a menu line or a button does.
fn command(w: &mut Win, act: RowAct, hash: Option<&str>) {
    let model = w.model.clone();
    w.cx.update(|_, cx| {
        let view = cx.new(|_| ());
        view.update(cx, |_, cx| actions::run(&model, act, hash, cx));
    });
    w.settle();
}

/// A list of the demo's torrents in the states named, for the tab that is open.
fn downloads_in(w: &mut Win, want: &[StateName]) -> Vec<String> {
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    w.read(|m| {
        want.iter()
            .map(|s| {
                let found = m.torrents_of(Kind::Intake).into_iter().find(|t| t.state == *s);
                found.unwrap_or_else(|| panic!("no {s:?} in the demo")).info_hash.clone()
            })
            .collect()
    })
}

#[gpui_kit::test]
fn space_acts_on_every_picked_row(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let rows = select_all(&mut w, look);
        command(&mut w, RowAct::Resume, None);
        // The one at its limit is asked about and left as it is; the keys are the list's again.
        assert!(asked(&mut w).is_some(), "{look:?}");
        w.keys("escape");
        w.keys("escape home shift-down shift-down");
        let three = picked(&mut w);
        assert_eq!(three.len(), 3, "{look:?}");
        let rest: Vec<String> = rows.iter().filter(|r| !three.contains(r)).cloned().collect();
        w.keys("space");
        assert_eq!(states(&mut w, &three), [StateName::Paused; 3], "{look:?}");
        let others = states(&mut w, &rest);
        assert!(!others.contains(&StateName::Paused), "only the picked ones, {look:?}");
        w.keys("space");
        assert!(!states(&mut w, &three).contains(&StateName::Paused), "{look:?}");
        // The current row is not among the picked: it alone.
        w.update_model(|m, cx| {
            m.set_picked(three[1..].to_vec(), cx);
            m.select(Some(three[0].clone()), cx);
        });
        if picked(&mut w).is_empty() {
            continue;
        }
        w.keys("space");
        assert_eq!(states(&mut w, &three)[0], StateName::Paused);
        assert!(!states(&mut w, &three[1..]).contains(&StateName::Paused), "{look:?}");
    }
}

/// The title and the text of the open question, if any.
fn asked(w: &mut Win) -> Option<(String, String)> {
    w.read(|m| m.win.confirm.as_ref().map(|c| (c.title.clone(), c.text.clone())))
}

/// "Resume all" is for what was paused by hand. A finished download at its limit keeps both its
/// state and its limit, unless the question about it is answered, and that is said (issue #39).
#[gpui_kit::test]
fn resume_all_keeps_the_limits_of_finished_downloads(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let rows = downloads_in(&mut w, &[StateName::Done, StateName::Downloading]);
        let limit = |w: &mut Win| w.read(|m| m.torrent(&rows[0]).unwrap().ratio_limit);
        let before = limit(&mut w);
        assert!(before.is_some());
        w.keys("ctrl-alt-p");
        assert_eq!(states(&mut w, &rows), [StateName::Done, StateName::Paused], "{look:?}");
        w.keys("ctrl-alt-r");
        let now = states(&mut w, &rows);
        assert_eq!(now[0], StateName::Done, "{look:?}");
        assert_ne!(now[1], StateName::Paused, "{look:?}");
        assert_eq!(limit(&mut w), before);
        let toasts = |w: &mut Win| w.read(|m| m.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>());
        assert!(toasts(&mut w).iter().all(|t| !t.contains("no limit")));

        assert_eq!(asked(&mut w), None, "nothing was asked for the ones at their limits");

        // Picked together with a paused one: that one goes on, and one question is left.
        command(&mut w, RowAct::Pause, Some(&rows[1]));
        w.update_model(|m, cx| m.set_picked(rows.clone(), cx));
        command(&mut w, RowAct::Resume, None);
        let now = states(&mut w, &rows);
        assert_eq!(now[0], StateName::Done, "{look:?}");
        assert_ne!(now[1], StateName::Paused, "{look:?}");
        assert!(asked(&mut w).is_some_and(|q| q.1.contains("ratio 2.00 of 2.00")), "{look:?}");
        // Left as it is: neither its state nor its limit changes.
        w.click_at("confirm-cancel");
        assert_eq!(asked(&mut w), None);
        assert_eq!(states(&mut w, &rows)[0], StateName::Done);
        assert_eq!(limit(&mut w), before);

        w.update_model(|m, cx| m.set_picked(Vec::new(), cx));
        command(&mut w, RowAct::Resume, Some(&rows[0]));
        assert_eq!(states(&mut w, &rows)[0], StateName::Done, "not before the answer");
        w.click_at("confirm-ok");
        assert_eq!(states(&mut w, &rows)[0], StateName::Seeding);
        assert_eq!(limit(&mut w), None);
        assert!(toasts(&mut w).iter().any(|t| t.contains("no limit")), "{:?}", toasts(&mut w));
    }
}

/// Issue #39: resuming what is past its limit asks once, whichever way it was asked for: the key,
/// the menu's line, the palette, force start, "Resume all" with one paused by hand past its limit,
/// and many rows at once.
#[gpui_kit::test]
fn a_resume_past_the_limit_asks_once_from_everywhere(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w =
            open_with(cx, look, Scenario::Stops, Prefs::default(), StartOptions::default());
        w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
        let hash = |w: &mut Win, name: &str| {
            let of = |m: &AppModel| {
                let all = m.torrents_of(Kind::Intake);
                all.into_iter().find(|t| t.name.starts_with(name)).unwrap().info_hash.clone()
            };
            w.read(of)
        };
        let (at_limit, by_hand) = (hash(&mut w, "Big Buck"), hash(&mut w, "Tears"));
        let raised = hash(&mut w, "Elephants");
        let one = |w: &mut Win, how: &str| {
            let (title, text) = asked(w).unwrap_or_else(|| panic!("{how}, {look:?}: not asked"));
            assert_eq!(title, "Seed without a limit?", "{how}, {look:?}");
            assert!(text.contains("category “Video”"), "{how}: whose limit it is: {text}");
            w.keys("escape");
            assert_eq!(asked(w), None, "{how}, {look:?}");
        };
        click_first_row(&mut w, look);
        w.update_model(|m, cx| m.select(Some(at_limit.clone()), cx));
        w.settle();
        w.keys("space");
        one(&mut w, "Space");
        command(&mut w, RowAct::Resume, Some(&at_limit));
        one(&mut w, "the menu");
        command(&mut w, RowAct::Force, Some(&at_limit));
        one(&mut w, "force start");
        // "Resume all" starts what "Pause all" stopped; pressed again, it means the others too.
        w.keys("ctrl-alt-r");
        w.settle();
        assert_eq!(asked(&mut w), None, "{look:?}");
        w.keys("ctrl-alt-r");
        one(&mut w, "Resume all");
        let now = states(&mut w, &[at_limit.clone(), by_hand.clone()]);
        assert_eq!(now, [StateName::Done, StateName::Paused], "{look:?}: left as they were");

        // The limit raised since: it just goes on, up to the new one.
        command(&mut w, RowAct::Resume, Some(&raised));
        assert_eq!(asked(&mut w), None);
        assert_eq!(states(&mut w, std::slice::from_ref(&raised)), [StateName::Seeding]);

        // Many at once: one question about all of them, one answer.
        w.update_model(|m, cx| m.set_picked(vec![at_limit.clone(), by_hand.clone()], cx));
        command(&mut w, RowAct::Resume, None);
        let (title, text) = asked(&mut w).unwrap();
        assert_eq!(title, "Seed without limits?");
        assert!(text.starts_with("Torrents past their limits: 2. "), "{text}");
        w.click_at("confirm-ok");
        assert_eq!(states(&mut w, &[at_limit.clone(), by_hand]), [StateName::Seeding; 2]);
        assert_eq!(asked(&mut w), None, "{look:?}");
        assert_eq!(w.read(|m| m.torrent(&at_limit).unwrap().ratio_limit), None);
    }
}

/// Issue #39: "Change the limit…" of the question leads to the torrent's own limits.
#[gpui_kit::test]
fn the_question_leads_to_the_limit_itself(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let done = downloads_in(&mut w, &[StateName::Done]).remove(0);
        command(&mut w, RowAct::Resume, Some(&done));
        w.click_at("confirm-other");
        assert_eq!(asked(&mut w), None);
        let options = |m: &AppModel| match look {
            Look::Tablo => m.details_shown(&done) && m.panel_tab == DetailsTab::Options,
            Look::Classic => m.pane_tab == PaneTab::Options,
        };
        assert!(w.read(options), "{look:?}");
        assert_eq!(states(&mut w, &[done]), [StateName::Done]);
    }
}

/// Issue #29: "Mark as complete…" looks at the files and asks first, in both looks; nothing
/// changes until «Mark complete», which takes the download as complete.
#[gpui_kit::test]
fn mark_as_complete_asks_first_and_then_seeds(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let dl = downloads_in(&mut w, &[StateName::Downloading]).remove(0);
        command(&mut w, RowAct::MarkComplete, Some(&dl));
        let asked = w.read(|m| m.win.confirm.as_ref().map(|c| c.title.clone()));
        assert_eq!(
            asked.as_deref(),
            Some("Mark as complete without a check?"),
            "{look:?}"
        );
        assert_eq!(states(&mut w, std::slice::from_ref(&dl)), [StateName::Downloading]);
        w.update_model(|m, cx| {
            let asked = m.win.confirm.take().unwrap();
            (asked.run)(m, cx);
        });
        w.settle();
        assert_eq!(states(&mut w, &[dl]), [StateName::Seeding], "{look:?}");
    }
}

/// The menu's line does what it says, also when the torrent changed while the menu was open.
#[gpui_kit::test]
fn a_menu_line_goes_the_way_it_was_drawn(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    let done = downloads_in(&mut w, &[StateName::Done]).remove(0);
    let failed = w.read(|m| {
        let all = &m.snap.as_ref().unwrap().torrents;
        let t = all.iter().find(|t| t.state == StateName::Error).expect("one in error");
        (t.kind, t.info_hash.clone())
    });
    // "Pause" was drawn while it was seeding; it has reached its limit since.
    command(&mut w, RowAct::Pause, Some(&done));
    assert_eq!(states(&mut w, &[done]), [StateName::Done]);
    // One in error offers to try again, and does.
    let (kind, failed) = failed;
    w.update_model(|m, cx| m.set_mode(kind, cx));
    let label = w.read(|m| crate::views::list::menu::pause_label(m.torrent(&failed).unwrap()));
    assert_eq!(label, "Try again");
    command(&mut w, RowAct::Resume, Some(&failed));
    assert_ne!(states(&mut w, &[failed]), [StateName::Error]);
}

/// While its files are moved the row says so, with how far it is, and stays among its filter's.
#[gpui_kit::test]
fn a_download_says_that_its_files_are_moved(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let done = downloads_in(&mut w, &[StateName::Done]).remove(0);
    w.update_model(|m, cx| {
        let call = m.backend().move_storage(&done, "E:\\New".into());
        m.act("", call, cx).detach();
    });
    let row = w.read(|m| m.torrent(&done).unwrap().clone());
    assert_eq!(row.state, StateName::Moving);
    assert_eq!(crate::present::line(&row, None), "moving files · 43%");
    assert!(crate::views::list::sort::passes(Kind::Intake, Filter::Done, &row));
    let share = crate::views::list::sort::share_of(&row).0;
    assert!((share - 0.43).abs() < 0.001, "the bar is the move's: {share}");
    w.wait(|m| m.torrent(&done).unwrap().state == StateName::Done);
}

/// The Menu key in a list scrolled far down: the menu opens at the row, not where the row would
/// be in a list that never scrolled.
#[gpui_kit::test]
fn the_menu_key_opens_the_menu_at_the_row(cx: &mut TestAppContext) {
    for (look, view) in [
        (Look::Tablo, ViewMode::Rows),
        (Look::Tablo, ViewMode::Table),
        (Look::Classic, ViewMode::Table),
    ] {
        let mut w = open(cx, look);
        w.update_model(|m, cx| m.set_view(view, cx));
        populate(&mut w, 1200);
        click_first_row(&mut w, look);
        w.keys("end up up up");
        let hash = selected(&mut w).unwrap();
        let row = w.cx.debug_bounds(format!("torrent-row-{hash}").leak()).unwrap();
        w.keys("shift-f10");
        w.frames(2);
        let menu = w.cx.debug_bounds("row-menu").unwrap();
        // It hangs from the row's start, or stands on it; a tall one is moved up by the edge of
        // the window.
        let near = |y: Pixels| (y - row.bottom()).as_f32().abs() < 24.;
        let edge = w.cx.update(|window, _| window.viewport_size().height);
        let moved = (edge - menu.bottom()).as_f32() < 12. && menu.top() < row.bottom();
        assert!(
            near(menu.top()) || near(menu.bottom()) || moved,
            "{look:?} {view:?}: the menu {menu:?}, the row {row:?}"
        );
        assert!(
            (menu.left() - row.left()).as_f32() < 60.,
            "{look:?} {view:?}: the menu {menu:?}, the row {row:?}"
        );
    }
}

/// «Что починить», the palette and the journal show a torrent: its row is there whatever the
/// list was narrowed to.
#[gpui_kit::test]
fn a_torrent_shown_from_elsewhere_gets_through_the_filters(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let hash = w.read(|m| {
            let t = m.list_torrents().into_iter().find(|t| t.error.is_none()).unwrap();
            t.info_hash.clone()
        });
        w.update_model(|m, cx| m.set_search("no such torrent".into(), cx));
        w.update_model(|m, cx| m.set_filter(Filter::Attention, cx));
        assert!(w.cx.debug_bounds(format!("torrent-row-{hash}").leak()).is_none());
        let h = hash.clone();
        w.update_model(|m, cx| m.open_details(Some(h), None, cx));
        assert_eq!(selected(&mut w).as_ref(), Some(&hash), "{look:?}");
        assert!(w.read(|m| m.search.is_empty() && m.reveal_row.is_none()));
        row_center(&mut w, &hash);
        // A filter that does not hide it stays.
        let name = w.read(|m| m.torrent(&hash).unwrap().name.clone());
        let n = name.clone();
        w.update_model(|m, cx| m.set_search(n, cx));
        let h = hash.clone();
        w.update_model(|m, cx| m.show_in_list(h, cx));
        assert_eq!(w.read(|m| m.search.clone()), name, "{look:?}");
    }
}
