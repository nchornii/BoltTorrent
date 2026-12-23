//! Round 25: the gallery of awards. A click on a card or on a step of the ladder picks an award,
//! a secret stays one, and the pictures leave the memory after the gallery closes.

use std::time::Duration;

use gpui_kit::TestAppContext;

use super::open;
use crate::{api::Award, prefs::Look, views::achievements::art};

#[gpui_kit::test]
fn a_card_and_a_step_pick_an_award(cx: &mut TestAppContext) {
    pick_an_award(cx, Look::Tablo);
}

#[gpui_kit::test]
fn a_card_and_a_step_pick_an_award_in_classic(cx: &mut TestAppContext) {
    pick_an_award(cx, Look::Classic);
}

fn pick_an_award(cx: &mut TestAppContext, look: Look) {
    let mut w = open(cx, look);
    w.update_model(|m, cx| m.open_achievements(true, Some(Award::Ratio2), cx));
    assert!(w.drawn("ach-picked-ratio_2"), "opened at the one asked for");
    w.click_at("ach-copies_10");
    assert!(w.drawn("ach-picked-copies_10"));
    assert!(!w.drawn("ach-picked-ratio_2"));
    // Its ladder is in the panel, up to the step nobody has yet, and is a way to it.
    assert!(!w.drawn("ach-step-ratio_5"), "another ladder");
    w.click_at("ach-step-copies_10000");
    assert!(w.drawn("ach-picked-copies_10000"));
    // A secret not found yet is a ladder of its own.
    w.update_model(|m, cx| m.open_achievements(false, None, cx));
    w.tick_until("closed", |w| !w.drawn("ach-picked-copies_10000"));
    w.update_model(|m, cx| m.open_achievements(true, Some(Award::Whale), cx));
    assert!(w.drawn("ach-picked-whale"));
    assert!(!w.drawn("ach-step-whale"));
}

#[gpui_kit::test]
fn a_closed_gallery_frees_its_pictures(cx: &mut TestAppContext) {
    let mut w = open(cx, Look::Tablo);
    w.update_model(|m, cx| m.open_achievements(true, None, cx));
    w.frames(4);
    let full = w.cx.update(|_, cx| art::held(art::Room::Gallery, cx));
    assert!(full > 0);
    let close = |w: &mut super::Win| {
        w.update_model(|m, cx| m.open_achievements(false, None, cx));
        w.tick_until("closed", |w| !w.drawn("ach-copies_10"));
    };
    // Opened again within the minute: still there, and the first clock does not take them away.
    close(&mut w);
    w.update_model(|m, cx| m.open_achievements(true, None, cx));
    w.frames(1);
    w.cx.executor().advance_clock(Duration::from_secs(90));
    w.frames(1);
    assert!(w.cx.update(|_, cx| art::held(art::Room::Gallery, cx)) >= full);
    // Closed for longer: gone.
    close(&mut w);
    w.cx.executor().advance_clock(Duration::from_secs(90));
    w.frames(1);
    assert_eq!(w.cx.update(|_, cx| art::held(art::Room::Gallery, cx)), 0);
}
