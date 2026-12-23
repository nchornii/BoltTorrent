//! Issue #31: the thumb of a list is taken with the mouse in both looks, in the torrent list of
//! thousands and in the other lists that scroll. Pressed on it (in the strip wider than the
//! line), the list follows the pointer out of the strip and out of the window and stops at its
//! ends; let go anywhere, it stays; a press beside it goes a page; the wheel and the rows' clicks
//! work as before.

use std::sync::Arc;

use gpui_kit::{Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px};

use super::{Win, open_on, selected};
use crate::{
    api::{
        Kind, Source,
        demo::{DemoBackend, DemoOptions},
    },
    model::{DetailsTab, Gate, PaneTab, StartOptions},
    prefs::{Look, Prefs},
    views::dialogs::thumb::{self, MIN_LEN, Painted},
};

/// The issue's list.
const MANY: usize = 3164;

fn demo() -> Arc<DemoBackend> {
    Arc::new(DemoBackend::without_clock(DemoOptions::default()))
}

/// The thumb of the innermost list that holds `inside`, as last drawn.
fn thumb_at(w: &mut Win, inside: Point<Pixels>, what: &str) -> Painted {
    w.frames(1);
    let area = |t: &Painted| t.list.size.width.as_f32() * t.list.size.height.as_f32();
    thumb::painted()
        .into_iter()
        .filter(|t| t.list.contains(&inside))
        .min_by(|a, b| area(a).total_cmp(&area(b)))
        .unwrap_or_else(|| panic!("{what}: no thumb over {inside:?}, drawn {:?}", thumb::painted()))
}

fn wheel(w: &mut Win, at: Point<Pixels>, dy: f32) {
    w.cx.simulate_event(gpui_kit::ScrollEvent {
        position: at,
        delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(dy))),
        modifiers: Modifiers::none(),
        touch_phase: gpui_kit::TouchPhase::Moved,
        source: gpui_kit::ScrollSource::Pointer,
    });
    w.frames(2);
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5
}

/// The whole of the thumb of the list round `inside`: held, dragged, let go, paged, wheeled.
/// Leaves the list at its top.
fn the_thumb_works(w: &mut Win, inside: Point<Pixels>, what: &str) {
    let none = Modifiers::none();
    let t = thumb_at(w, inside, what);
    let (max, view) = (t.max, t.list.size.height.as_f32());
    assert!(t.thumb.size.height.as_f32() >= MIN_LEN.min(view) - 0.5, "{what}: {t:?}");
    assert!(t.strip.size.width.as_f32() >= 10., "{what}: a strip of {:?}", t.strip.size);
    // The wheel takes it to the top first.
    wheel(w, inside, 1_000_000.);
    let t = thumb_at(w, inside, what);
    assert_eq!(t.scrolled, 0., "{what}");

    // Taken at the strip's left edge, 8 px and more left of the line drawn.
    let grab = point(t.strip.left() + px(1.), t.thumb.center().y);
    assert!(t.thumb.left() - grab.x >= px(5.), "{what}: {t:?}");
    w.cx.simulate_mouse_down(grab, MouseButton::Left, none);
    w.frames(1);
    assert!(thumb::held(), "{what}: the press takes the thumb, at {grab:?} of {t:?}");
    // Down, far to the left over the rows and below the window: the end of the list.
    let left = t.list.left() + px(30.);
    w.cx.simulate_mouse_move(point(left, t.strip.bottom() + px(500.)), MouseButton::Left, none);
    let end = thumb_at(w, inside, what);
    assert!(near(end.scrolled, max), "{what}: {} of {max}", end.scrolled);
    assert!(near(end.thumb.bottom().as_f32(), (t.strip.top() + px(view)).as_f32()), "{what}");
    // Back up over the rows, still held: the thumb under the pointer where it was taken, in the
    // middle of the part of the track in sight (a list in a box that scrolls may be cut off).
    let mid_y = t.seen.top() + t.seen.size.height / 2.;
    w.cx.simulate_mouse_move(point(left, mid_y), MouseButton::Left, none);
    let mid = thumb_at(w, inside, what);
    let len = t.thumb.size.height.as_f32();
    let room = view - len;
    let want = ((mid_y - grab.y + t.thumb.top() - t.strip.top()).as_f32() / room).clamp(0., 1.) * max;
    assert!(
        mid.scrolled > 0. && mid.scrolled < max && (mid.scrolled - want).abs() <= max / room + 1.,
        "{what}: {} of {max}, {want} meant",
        mid.scrolled
    );
    assert!(near(mid.thumb.center().y.as_f32(), mid_y.as_f32()), "{what}: {mid:?} at {mid_y:?}");
    // Above the window: the top.
    w.cx.simulate_mouse_move(point(left, px(-300.)), MouseButton::Left, none);
    assert_eq!(thumb_at(w, inside, what).scrolled, 0., "{what}");
    w.cx.simulate_mouse_move(point(left, mid_y), MouseButton::Left, none);
    let mid = thumb_at(w, inside, what);
    // Let go out of the strip: nothing is held, and the pointer moves the list no more.
    w.cx.simulate_mouse_up(point(left, mid_y), MouseButton::Left, none);
    w.frames(1);
    assert!(!thumb::held(), "{what}: let go");
    w.cx.simulate_mouse_move(point(left, t.strip.top() + px(5.)), None, none);
    w.cx.simulate_mouse_move(point(t.strip.center().x, t.strip.top() + px(5.)), None, none);
    assert_eq!(thumb_at(w, inside, what).scrolled, mid.scrolled, "{what}: moved after letting go");

    // Pressed below the thumb: a page down; above it: a page back. Both in the part in sight.
    let x = t.strip.center().x;
    let below = point(x, mid.thumb.bottom() + px(3.));
    assert!(t.seen.contains(&below), "{what}: {below:?} out of {:?}", t.seen);
    w.cx.simulate_click(below, none);
    let down = thumb_at(w, inside, what);
    assert!(near(down.scrolled, (mid.scrolled + view).min(max)), "{what}: {down:?} after {mid:?}");
    assert!(!thumb::held(), "{what}: a page is not a hold");
    let above = point(x, down.thumb.top() - px(3.));
    assert!(t.seen.contains(&above), "{what}: {above:?} out of {:?}", t.seen);
    w.cx.simulate_click(above, none);
    let up = thumb_at(w, inside, what);
    assert!(near(up.scrolled, mid.scrolled), "{what}: {up:?} after {down:?}");

    // The wheel turns the list over the strip too.
    wheel(w, t.seen.center(), -120.);
    let wheeled = thumb_at(w, inside, what);
    assert!(near(wheeled.scrolled, (up.scrolled + 120.).min(max)), "{what}: {wheeled:?}");

    // Every row is reached from the part of the track in sight, however little of it shows:
    // presses above the thumb page back until it stands at the top of the track, and the
    // thumb taken there goes to either end.
    for _ in 0..((max / view).ceil() as usize + 2) {
        let now = thumb_at(w, inside, what);
        if now.thumb.top() - now.seen.top() < px(2.) {
            break;
        }
        w.cx.simulate_click(point(x, now.seen.top() + px(1.)), none);
    }
    let top = thumb_at(w, inside, what);
    assert!(top.thumb.top() - top.seen.top() < px(2.), "{what}: paged up to {top:?}");
    let take = point(x, top.thumb.center().y);
    assert!(top.seen.contains(&take), "{what}: {take:?} out of {:?}", top.seen);
    w.cx.simulate_mouse_down(take, MouseButton::Left, none);
    w.cx.simulate_mouse_move(point(x, px(-10_000.)), MouseButton::Left, none);
    assert_eq!(thumb_at(w, inside, what).scrolled, 0., "{what}: the first row");
    w.cx.simulate_mouse_move(point(x, px(10_000.)), MouseButton::Left, none);
    let end = thumb_at(w, inside, what);
    w.cx.simulate_mouse_up(point(x, px(10_000.)), MouseButton::Left, none);
    assert!(near(end.scrolled, max), "{what}: the last row, {end:?}");
    wheel(w, inside, 1_000_000.);
    assert_eq!(thumb_at(w, inside, what).scrolled, 0., "{what}");
}

/// The torrent list of `MANY` downloads in `look`: the thumb works, and a click on a row still
/// picks it.
fn torrent_list(cx: &mut TestAppContext, look: Look) {
    thumb::forget();
    let b = demo();
    let made = b.many_torrents(Kind::Intake, MANY);
    let mut w = open_on(cx, look, b, Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| m.set_mode(Kind::Intake, cx));
    w.frames(3);
    let what = format!("{look:?}");
    assert_eq!(super::hashes(&mut w, Kind::Intake).len(), MANY, "{what}");
    assert!(made.len() > MANY - 100);
    // The list of all of them is the longest that scrolls.
    let t = thumb::painted()
        .into_iter()
        .max_by(|a, b| a.max.total_cmp(&b.max))
        .unwrap_or_else(|| panic!("{what}: no thumb drawn"));
    let inside = point(t.list.left() + px(60.), t.list.center().y);
    assert!(
        t.max > (MANY as f32 - 100.) * 20.,
        "{what}: the list of {MANY} scrolls {} px",
        t.max
    );
    assert!(near(t.thumb.size.height.as_f32(), MIN_LEN), "{what}: {t:?}");
    the_thumb_works(&mut w, inside, &what);

    // The first row in sight is picked by a click, as before.
    let all = super::hashes(&mut w, Kind::Intake);
    let (h, b) = all
        .iter()
        .find_map(|h| {
            let b = w.cx.debug_bounds(format!("torrent-row-{h}").leak())?;
            (b.top() >= t.list.top() && b.bottom() <= t.list.bottom()).then(|| (h.clone(), b))
        })
        .unwrap_or_else(|| panic!("{what}: no row in sight"));
    w.cx.simulate_click(point(b.left() + px(200.), b.center().y), Modifiers::none());
    w.settle();
    assert_eq!(selected(&mut w).as_deref(), Some(h.as_str()), "{what}: the row is picked");
}

#[gpui_kit::test]
fn scroll_thumb_of_thousands_of_torrents_is_dragged_in_tablo(cx: &mut TestAppContext) {
    torrent_list(cx, Look::Tablo);
}

#[gpui_kit::test]
fn scroll_thumb_of_thousands_of_torrents_is_dragged_in_classic(cx: &mut TestAppContext) {
    torrent_list(cx, Look::Classic);
}

/// The other lists that share the thumb: files, peers, articles, results, the add dialog.
#[gpui_kit::test]
fn scroll_thumb_of_the_other_long_lists_is_dragged(cx: &mut TestAppContext) {
    let first = |w: &mut Win, sel: &'static str| {
        let b = w.cx.debug_bounds(sel).unwrap_or_else(|| panic!("nothing drawn as {sel}"));
        point(b.left() + px(40.), b.center().y)
    };

    thumb::forget();
    let b = demo();
    let hash = b.big_torrent(3_000, 2_000);
    let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
    let h = hash.clone();
    w.update_model(|m, cx| {
        m.set_mode(Kind::Intake, cx);
        m.open_details(Some(h), Some(DetailsTab::Files), cx);
    });
    w.frames(3);
    let at = first(&mut w, "ft-line-0");
    the_thumb_works(&mut w, at, "Tablo files");
    let h = hash.clone();
    w.update_model(|m, cx| m.open_details(Some(h), Some(DetailsTab::Peers), cx));
    w.frames(3);
    let at = first(&mut w, "panel-peer-0");
    the_thumb_works(&mut w, at, "Tablo peers");

    thumb::forget();
    let b = demo();
    b.big_feed(2_000);
    let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| m.open_rss(true, cx));
    w.frames(4);
    // Between the lists of the window under it, its own and the panel's: those are smaller.
    let at = point(px(798.), first(&mut w, "rss-it-0").y);
    the_thumb_works(&mut w, at, "RSS articles");

    thumb::forget();
    let b = demo();
    let source: Source = b.big_preview(3_000);
    let mut w = open_on(cx, Look::Tablo, b, Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| {
        let gate = Gate {
            kind: Kind::Intake,
            source: Some(source),
        };
        m.open_gate(Some(gate), cx);
    });
    w.tick_until("the files are listed", |w| {
        w.frames(1);
        w.drawn("g-dir-Archive")
    });
    // All of them at once: the folders of so many start closed.
    w.keys("ctrl-f");
    w.type_text("Chapter");
    w.frames(2);
    // The dialog stood elsewhere before them.
    thumb::forget();
    w.frames(1);
    let at = first(&mut w, "g-dir-Archive");
    the_thumb_works(&mut w, at, "the add dialog's files");

    thumb::forget();
    let b = demo();
    let hash = b.big_torrent(3, 300);
    let mut w = open_on(cx, Look::Classic, b.clone(), Prefs::default(), StartOptions::default());
    w.update_model(|m, cx| {
        m.set_mode(Kind::Intake, cx);
        m.select(Some(hash), cx);
        m.pane_tab = PaneTab::Peers;
        cx.notify();
    });
    w.frames(3);
    let peer = w.read(|m| {
        let t = m.selected_torrent().expect("picked");
        t.info_hash.clone()
    });
    // A peer in sight: in a list that has a thumb.
    let lists = thumb::painted();
    let at = futures::executor::block_on(crate::api::Backend::peers(b.as_ref(), &peer))
        .unwrap()
        .into_iter()
        .find_map(|p| {
            let at = w.cx.debug_bounds(format!("pane-peer-{}", p.addr).leak())?;
            let at = point(at.left() + px(40.), at.center().y);
            lists.iter().any(|t| t.list.contains(&at)).then_some(at)
        })
        .expect("a peer in sight in Classic's pane");
    the_thumb_works(&mut w, at, "Classic peers");
}
