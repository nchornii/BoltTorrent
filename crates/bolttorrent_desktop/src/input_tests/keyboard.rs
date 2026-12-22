//! Round 13, idea 10: the whole window by keyboard. Tab goes through every control of both looks
//! and comes round, what it reaches comes into sight, lists of choices take the arrows, and F2
//! renames the torrent or the file in focus.

use gpui_kit::{Bounds, Focusable as _, Modifiers, Pixels, TestAppContext, point, px};

use super::{TextBox, Win, click_first_row, open};
use crate::{
    api::Kind,
    model::{AppModel, DetailsTab, PaneTab, SettingsSection},
    prefs::Look,
    theme::key_spot_take,
};

impl Win {
    /// One Tab; where the control it reached stands (None for a list, which shows its row).
    fn tab(&mut self) -> Option<Bounds<Pixels>> {
        key_spot_take();
        self.press("tab");
        key_spot_take()
    }

    /// Tabs on until the control drawn as `selector` (or one inside it) has the focus.
    pub(super) fn tab_to(&mut self, selector: &'static str) {
        for _ in 0..200 {
            let want = self.cx.debug_bounds(selector);
            if let (Some(at), Some(want)) = (self.tab(), want)
                && want.contains(&at.center())
            {
                return;
            }
        }
        panic!("Tab never reached {selector}");
    }

    pub(super) fn download(&mut self, part: &str) -> String {
        self.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
        self.read(|m| {
            m.snap
                .as_ref()
                .and_then(|s| s.torrents.iter().find(|t| t.name.contains(part)))
                .map(|t| t.info_hash.clone())
                .expect("the demo has that download")
        })
    }

    /// The text box that has the focus.
    pub(super) fn box_in_focus(&mut self) -> Option<TextBox> {
        let lines: Vec<_> = self.boxes.lines.borrow().clone();
        lines.into_iter().map(TextBox::Line).find(|b| {
            let TextBox::Line(s) = b else { return false };
            self.cx
                .update(|window, cx| s.focus_handle(cx).is_focused(window))
        })
    }
}

fn name_of(m: &AppModel, hash: &str) -> Option<String> {
    m.torrent(hash).and_then(|t| t.display_name.clone())
}

#[gpui_kit::test]
fn tab_goes_through_the_whole_window_and_comes_round(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        click_first_row(&mut w, look);
        let vp = w.cx.update(|window, _| window.viewport_size());
        let start = w.cx.update(|window, cx| window.focused(cx));
        let mut spots: Vec<Bounds<Pixels>> = Vec::new();
        let mut round = false;
        let mut in_rows = 0;
        for _ in 0..300 {
            if let Some(b) = w.tab() {
                assert!(
                    b.size.width > px(0.) && b.size.height > px(0.),
                    "{look:?}: a stop with no size at {b:?}"
                );
                assert!(
                    b.left() < vp.width && b.right() > px(0.),
                    "{look:?}: a stop outside the window at {b:?}"
                );
                // A stop is in sight: in Tablo's list only the selected row's buttons are.
                if look == Look::Tablo && b.left() > px(560.) && b.right() < vp.width * 0.68 {
                    in_rows += usize::from(b.top() > px(390.) && b.bottom() < px(760.));
                }
                if !spots.contains(&b) {
                    spots.push(b);
                }
            }
            let now = w.cx.update(|window, cx| window.focused(cx));
            assert!(now.is_some(), "{look:?}: Tab dropped the focus");
            if now == start {
                round = true;
                break;
            }
        }
        assert!(round, "{look:?}: Tab comes back to the list");
        assert!(in_rows <= 3, "{look:?}: {in_rows} stops among the rows");
        // The title bar, the tabs, the tools over the list and the details at least.
        assert!(spots.len() >= 20, "{look:?}: only {} stops", spots.len());
        let top = spots.iter().filter(|b| b.top() < px(60.)).count();
        let right = spots.iter().filter(|b| b.left() > vp.width * 0.6).count();
        assert!(top >= 4, "{look:?}: {top} stops in the title bar");
        assert!(right >= 3, "{look:?}: {right} stops on the right");
    }
}

#[gpui_kit::test]
fn what_tab_reaches_in_settings_comes_into_sight(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_settings(true, Some(SettingsSection::Downloads), cx));
    let vp = w.cx.update(|window, _| window.viewport_size());
    let row = "set-disk-guard";
    w.tab_to(row);
    w.frames(2);
    let b = w.cx.debug_bounds(row).expect("drawn");
    assert!(
        b.top() > px(80.) && b.bottom() < vp.height - px(40.),
        "the row is in sight: {b:?}"
    );
    // And the keys work it.
    let guard = |m: &AppModel| m.app.as_ref().is_some_and(|a| a.disk_guard);
    let was = w.read(guard);
    w.press("space");
    w.wait(|m| guard(m) != was);
}

#[gpui_kit::test]
fn arrows_choose_in_classics_strip_and_sidebar(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Classic);
    w.update_model(|m, cx| m.edit_tabs(|t| t.merged = false, cx));
    click_first_row(&mut w, Look::Classic);
    w.update_model(|m, cx| m.set_pane_tab(PaneTab::ALL[0], cx));
    w.tab_to("cl-strip");
    w.keys("right");
    assert_eq!(w.read(|m| m.pane_tab), PaneTab::ALL[1], "→ turns the tab");
    w.keys("left left");
    assert_eq!(
        w.read(|m| m.pane_tab),
        PaneTab::ALL[PaneTab::ALL.len() - 1],
        "← goes round"
    );
    w.update_model(|m, cx| m.set_mode(Kind::Air, cx));
    w.tab_to("cl-sec-net");
    w.keys("down");
    assert_eq!(w.read(|m| m.mode), Kind::Intake, "↓ takes the next network");
    w.keys("up");
    assert_eq!(w.read(|m| m.mode), Kind::Air, "↑ goes back");
}

#[gpui_kit::test]
fn f2_renames_the_torrent_in_both_looks(cx: &mut TestAppContext) {
    for look in [Look::Tablo, Look::Classic] {
        let mut w = open(cx, look);
        let hash = w.download("Kdenlive");
        let h = hash.clone();
        w.update_model(|m, cx| m.select(Some(h), cx));
        w.keys("f2");
        w.frames(2);
        let b = w
            .box_in_focus()
            .unwrap_or_else(|| panic!("{look:?}: F2 puts the cursor in the name's box"));
        assert!(
            b.value(&mut w.cx).contains("Kdenlive"),
            "{look:?}: the box holds the name"
        );
        // All of it is selected: typing replaces it, Enter saves.
        w.type_text("My lessons");
        w.keys("enter");
        w.wait(|m| name_of(m, &hash).as_deref() == Some("My lessons"));
        // The wish is spent: the next look at the options leaves the focus alone.
        assert!(w.read(|m| m.rename_wanted.is_none()));
    }
}

#[gpui_kit::test]
fn f2_on_a_file_renames_the_file_and_tab_brings_its_controls(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    let hash = w.download("Kdenlive");
    w.update_model(|m, cx| m.open_details(Some(hash.clone()), Some(DetailsTab::Files), cx));
    w.tab_to("ft-line-0");
    assert!(w.drawn("ft-act-0"), "Tab on the line shows its priority");
    w.keys("f2");
    w.frames(2);
    assert_eq!(
        w.read(|m| m.rename_wanted.clone()),
        None,
        "the file's F2, not the torrent's"
    );
    let b = w.box_in_focus().expect("the name turned into a field");
    // The ending is not selected: typing leaves it.
    let old = b.value(&mut w.cx);
    let (_, ending) = old.rsplit_once('.').expect("the demo's file has an ending");
    w.type_text("lesson");
    assert_eq!(b.value(&mut w.cx), format!("lesson.{ending}"));
    // Esc leaves the name as it was.
    w.keys("escape");
    w.frames(1);
    assert!(w.box_in_focus().is_none(), "the field is gone");
    // The pointer, once it moves, takes over from the keyboard.
    w.cx
        .simulate_mouse_move(point(px(5.), px(5.)), None, Modifiers::none());
    w.frames(1);
    assert!(!w.drawn("ft-act-0"));
}
