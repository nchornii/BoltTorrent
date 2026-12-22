//! The trophies (round 15): every award is a thing of its own, drawn as a Lottie animation by
//! `tools/trophies` and bundled as `assets/trophies/<key>.tgs`. A family of steps is one idea
//! carried further (candle, torch, bowl of fire, sun), made of its tier's metal.
//!
//! A trophy rests on its poster frame. It plays one loop when there is a reason (an unlock, a
//! pick, the pointer resting on it) and comes to rest again; with reduced motion it never moves.
//! One not earned yet is the same thing without its colours; a secret one stays under its cloth.
//!
//! All of it is drawn off the main thread: the resting pictures once for each size, the frames of a
//! playing trophy a few ahead of their time. A big one takes 3 to 9 ms a frame, and only while it
//! plays. The gallery's pictures are put away a while after it closes.

use std::{
    collections::HashMap,
    sync::Arc,
    time::Duration,
};
use web_time::Instant;

use gpui_kit::{
    App, Bounds, Corners, Div, Global, ParentElement as _, Pixels, RenderImage, Styled as _,
    Window, canvas, div, prelude::FluentBuilder as _, px,
};

use super::lottie::{self, Lottie};
use crate::{
    api::{Award, AwardState, Tier},
    motion,
};

// `TROPHIES`: every bundled trophy, `(key, .tgs)`, sorted by key (written by build.rs from
// `assets/trophies/`).
include!(concat!(env!("OUT_DIR"), "/trophy_assets.rs"));

/// The covered trophy that stands for a secret not found yet.
const COVERED: &str = "hidden";
/// How much of a trophy not earned yet shows; the cloth over a secret keeps its colour.
const UNEARNED: f32 = 0.42;
const VEILED: f32 = 0.62;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Earned,
    Locked,
    /// A secret not earned yet.
    Hidden,
}

impl Shown {
    pub fn of(s: &AwardState) -> Shown {
        if s.earned() {
            Shown::Earned
        } else if s.secret() {
            Shown::Hidden
        } else {
            Shown::Locked
        }
    }
}

/// Where a playing trophy stands: each place has its own running picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// The big one of the gallery's panel.
    Panel,
    Card(Award),
    /// A step of a family, under the big one.
    Step(Award),
    Toast(u64),
}

impl Place {
    fn of_gallery(self) -> bool {
        !matches!(self, Place::Toast(_))
    }
}

/// How long one loop takes.
pub fn length() -> Duration {
    Duration::from_secs_f32(lottie::FRAMES / lottie::FPS * motion::slow())
}

/// A trophy at rest, `w` px wide and high.
pub fn badge(award: Award, shown: Shown, w: f32) -> Div {
    frame(award, shown, w, None)
}

/// A trophy at frame `tick` of its loop; None: at rest.
pub fn playing(award: Award, shown: Shown, w: f32, place: Place, tick: Option<u32>) -> Div {
    frame(award, shown, w, Some((place, tick)))
}

/// The frame shown at `now` of a loop that began at `since`, counted from the resting one;
/// None: it is over. A loop has 60 frames a second, so on a faster screen the same picture is
/// shown more than once.
pub fn tick(since: Instant, now: Instant) -> Option<u32> {
    let k = now.saturating_duration_since(since).as_secs_f32() / length().as_secs_f32();
    (k < 1.).then_some((k * lottie::FRAMES) as u32)
}

fn frame(award: Award, shown: Shown, w: f32, play: Option<(Place, Option<u32>)>) -> Div {
    let key = key(award, shown);
    let (grey, seen) = match shown {
        Shown::Earned => (false, 1.),
        Shown::Locked => (true, UNEARNED),
        Shown::Hidden => (false, VEILED),
    };
    let picture = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, cx| {
            paint(key, grey, bounds, play, window, cx);
        },
    )
    .size_full();
    div()
        .flex_shrink_0()
        .size(px(w))
        .when(seen < 1., |d| d.opacity(seen))
        .child(picture)
}
fn key(award: Award, shown: Shown) -> &'static str {
    match shown {
        Shown::Hidden => COVERED,
        Shown::Earned | Shown::Locked => award.rule().key,
    }
}

/// The colour of a tier on a dark or a light panel, for its words and dots
/// (`achievements::tier_color`); `None`: single and secret awards.
pub fn tier_hex(t: Option<Tier>, dark: bool) -> u32 {
    match (t, dark) {
        (None, true) => 0x8b8b93,
        (None, false) => 0x75736c,
        (Some(Tier::Bronze), true) => 0xd99a66,
        (Some(Tier::Bronze), false) => 0xa0602f,
        (Some(Tier::Silver), true) => 0xc9ced6,
        (Some(Tier::Silver), false) => 0x7c838d,
        (Some(Tier::Gold), true) => 0xf2c44f,
        (Some(Tier::Gold), false) => 0xa87708,
        (Some(Tier::Platinum), true) => 0xb9d3f2,
        (Some(Tier::Platinum), false) => 0x5c7ea8,
    }
}

// ---- the shelf ------------------------------------------------------------------------------------

/// Something made off the main thread.
enum Made<T> {
    Asked,
    Ready(Arc<T>),
    /// The file could not be read: nothing is drawn (the tests read every bundled one).
    Failed,
}

impl<T> Made<T> {
    fn from(x: Option<T>) -> Self {
        x.map_or(Made::Failed, |x| Made::Ready(Arc::new(x)))
    }

    fn get(&self) -> Option<Arc<T>> {
        match self {
            Made::Ready(x) => Some(x.clone()),
            Made::Asked | Made::Failed => None,
        }
    }
}

/// How many frames ahead of the one shown are drawn: a big one takes up to 10 ms, and they are
/// drawn side by side.
const AHEAD: u32 = 4;
const LOOP: u32 = lottie::FRAMES as u32;

/// The resting pictures by size, the running trophies, and the files read for those.
#[derive(Default)]
struct Shelf {
    stills: HashMap<Still, Made<RenderImage>>,
    running: HashMap<Place, Running>,
    read: HashMap<&'static str, Made<Lottie>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Still {
    key: &'static str,
    side: u32,
    /// Made for the gallery: put away after it closes.
    gallery: bool,
}

/// A trophy that plays in one place.
struct Running {
    key: &'static str,
    side: u32,
    /// The frame shown now; it stays until a later one is there, so the place is never empty.
    shown: Option<Drawn>,
    /// Frames drawn ahead of their time, and those being drawn.
    ready: Vec<Drawn>,
    asked: Vec<u32>,
    /// Nothing else would draw the window again when a frame comes.
    waits: bool,
}

#[derive(Clone)]
struct Drawn {
    tick: u32,
    picture: Arc<RenderImage>,
}

impl Global for Shelf {}

fn find(key: &str) -> Option<&'static [u8]> {
    TROPHIES
        .binary_search_by(|(k, _)| (*k).cmp(key))
        .ok()
        .map(|i| TROPHIES[i].1)
}

fn image(trophy: &Lottie, t: f32, side: u32) -> Option<RenderImage> {
    let buffer = image::RgbaImage::from_raw(side, side, trophy.frame(t, side)?)?;
    Some(RenderImage::new(vec![image::Frame::new(buffer)]))
}

/// The resting picture, or None while it is being drawn. The file is read for it and let go:
/// all of them at once would take more memory than their pictures.
fn still(still: Still, cx: &mut App) -> Option<Arc<RenderImage>> {
    if let Some(made) = cx.default_global::<Shelf>().stills.get(&still) {
        return made.get();
    }
    let shelf = cx.default_global::<Shelf>();
    shelf.stills.insert(still, Made::Asked);
    cx.spawn(async move |cx| {
        let drawn = cx
            .background_executor()
            .spawn(async move {
                let trophy = find(still.key).and_then(Lottie::read)?;
                image(&trophy, trophy.poster, still.side)
            })
            .await;
        cx.update(|cx| {
            let shelf = cx.default_global::<Shelf>();
            shelf.stills.insert(still, Made::from(drawn));
            cx.refresh_windows();
        });
    })
    .detach();
    None
}

/// The file of a trophy that plays, or None while it is being read. Kept while it plays.
fn trophy(key: &'static str, cx: &mut App) -> Option<Arc<Lottie>> {
    let shelf = cx.default_global::<Shelf>();
    if let Some(made) = shelf.read.get(key) {
        return made.get();
    }
    let playing: Vec<&str> = shelf.running.values().map(|r| r.key).collect();
    shelf.read.retain(|k, _| playing.contains(k));
    shelf.read.insert(key, Made::Asked);
    cx.spawn(async move |cx| {
        let read = cx
            .background_executor()
            .spawn(async move { find(key).and_then(Lottie::read) })
            .await;
        cx.update(|cx| {
            cx.default_global::<Shelf>()
                .read
                .insert(key, Made::from(read));
            cx.refresh_windows();
        });
    })
    .detach();
    None
}

/// Takes what a place was playing away, from the sprite atlas too.
fn forget(place: Place, mut window: Option<&mut Window>, cx: &mut App) {
    if let Some(last) = cx.default_global::<Shelf>().running.remove(&place) {
        for drawn in last.shown.into_iter().chain(last.ready) {
            cx.drop_image(drawn.picture, window.as_deref_mut());
        }
    }
}

/// The picture a place shows at frame `tick` of its loop (0 is the resting one): that frame, or
/// the last one before it that is drawn already. None: not one is yet. The frames are drawn off
/// the main thread, a few ahead of their time.
fn run(
    place: Place,
    key: &'static str,
    side: u32,
    tick: u32,
    plays: bool,
    mut window: Option<&mut Window>,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let running = &cx.default_global::<Shelf>().running;
    if running.get(&place).is_none_or(|r| (r.key, r.side) != (key, side)) {
        forget(place, window.as_deref_mut(), cx);
        let fresh = Running {
            key,
            side,
            shown: None,
            ready: Vec::new(),
            asked: Vec::new(),
            waits: false,
        };
        cx.default_global::<Shelf>().running.insert(place, fresh);
    }
    let file = trophy(key, cx);
    let r = cx.default_global::<Shelf>().running.get_mut(&place)?;
    r.waits = !plays || r.shown.is_none();

    // What is wanted and neither here nor on its way.
    let mut wanted = Vec::new();
    if file.is_some() {
        for ahead in 0..=(if plays { AHEAD } else { 0 }) {
            let t = (tick + ahead) % LOOP;
            let here = |d: &Drawn| d.tick == t;
            if !r.shown.iter().chain(&r.ready).any(here) && !r.asked.contains(&t) {
                r.asked.push(t);
                wanted.push(t);
            }
        }
    }

    // The newest frame that is due: the fewest frames behind `tick`, round the loop.
    let late = |d: &Drawn| (tick + LOOP - d.tick) % LOOP;
    let due = (r.ready.iter())
        .filter(|d| late(d) < LOOP / 2)
        .min_by_key(|d| late(d))
        .cloned();
    let mut gone = Vec::new();
    if let Some(due) = due
        && r.shown.as_ref().is_none_or(|now| late(&due) < late(now))
    {
        gone.extend(r.shown.take());
        let passed = |d: &mut Drawn| late(d) >= late(&due) && late(d) < LOOP / 2;
        gone.extend(r.ready.extract_if(.., passed).filter(|d| d.tick != due.tick));
        r.shown = Some(due);
    }
    let picture = r.shown.as_ref().map(|d| d.picture.clone());
    for drawn in gone {
        cx.drop_image(drawn.picture, window.as_deref_mut());
    }
    if let Some(trophy) = file {
        for t in wanted {
            draw_ahead(place, trophy.clone(), key, side, t, cx);
        }
    }
    picture
}

fn draw_ahead(place: Place, trophy: Arc<Lottie>, key: &'static str, side: u32, tick: u32, cx: &mut App) {
    cx.spawn(async move |cx| {
        let drawn = cx
            .background_executor()
            .spawn(async move { image(&trophy, trophy.poster + tick as f32, side) })
            .await;
        cx.update(|cx| {
            let running = &mut cx.default_global::<Shelf>().running;
            let Some(r) = running
                .get_mut(&place)
                .filter(|r| (r.key, r.side) == (key, side))
            else {
                return;
            };
            r.asked.retain(|t| *t != tick);
            r.ready.extend(drawn.map(|p| Drawn {
                tick,
                picture: Arc::new(p),
            }));
            if r.waits {
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// What to show now. `play`: the place and the frame of its loop, None at rest.
///
/// A loop ends on the resting picture without a gap: until that one is made (the toast and the
/// panel start playing before they have ever rested) the place goes on with its own frames.
fn picture(
    key: &'static str,
    side: u32,
    play: Option<(Place, Option<u32>)>,
    mut window: Option<&mut Window>,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let rest = Still {
        key,
        side,
        gallery: play.is_some_and(|(place, _)| place.of_gallery()),
    };
    match play {
        // The panel's is big and there is one at a time: its own frame is its resting picture.
        // Before the first one is drawn, the card's stands in for it.
        Some((Place::Panel, tick)) => {
            let plays = tick.is_some();
            run(Place::Panel, key, side, tick.unwrap_or(0), plays, window, cx).or_else(|| {
                let stills = &cx.default_global::<Shelf>().stills;
                (stills.iter())
                    .filter(|(s, _)| s.key == key)
                    .max_by_key(|(s, _)| s.side)
                    .and_then(|(_, made)| made.get())
            })
        }
        Some((place, Some(tick))) => {
            run(place, key, side, tick, true, window, cx).or_else(|| still(rest, cx))
        }
        Some((place, None)) => {
            let picture = still(rest, cx);
            if picture.is_some() {
                forget(place, window.take(), cx);
                return picture;
            }
            let played = (cx.default_global::<Shelf>().running.get(&place))
                .is_some_and(|r| (r.key, r.side) == (key, side));
            played.then(|| run(place, key, side, 0, false, window, cx))?
        }
        None => still(rest, cx),
    }
}

/// The gallery is closed: its pictures leave the memory and the sprite atlas. Small ones made
/// for a toast or the Statistics stay.
pub fn put_away(cx: &mut App) {
    let shelf = cx.default_global::<Shelf>();
    let places: Vec<Place> = (shelf.running.keys().copied())
        .filter(|p| p.of_gallery())
        .collect();
    let stills: Vec<Made<RenderImage>> = (shelf.stills)
        .extract_if(|s, _| s.gallery)
        .map(|(_, made)| made)
        .collect();
    for place in places {
        forget(place, None, cx);
    }
    for picture in stills.iter().filter_map(Made::get) {
        cx.drop_image(picture, None);
    }
    let shelf = cx.default_global::<Shelf>();
    let playing: Vec<&str> = shelf.running.values().map(|r| r.key).collect();
    shelf.read.retain(|k, _| playing.contains(k));
}

/// How many pictures and running trophies the gallery holds.
#[cfg(test)]
pub fn held(cx: &mut App) -> usize {
    let shelf = cx.default_global::<Shelf>();
    shelf.stills.keys().filter(|s| s.gallery).count()
        + shelf.running.keys().filter(|p| p.of_gallery()).count()
}

/// The place of a picture `side` device pixels wide, moved by less than one so that each of its
/// pixels falls on one of the screen: between them it would be blurred (125 %, 150 %).
fn whole_pixels(bounds: Bounds<Pixels>, side: u32, scale: f32) -> Bounds<Pixels> {
    let whole = |x: Pixels| px((f32::from(x) * scale).round() / scale);
    let w = px(side as f32 / scale);
    Bounds::new(
        gpui_kit::point(whole(bounds.origin.x), whole(bounds.origin.y)),
        gpui_kit::size(w, w),
    )
}

fn paint(
    key: &'static str,
    grey: bool,
    bounds: Bounds<Pixels>,
    play: Option<(Place, Option<u32>)>,
    window: &mut Window,
    cx: &mut App,
) {
    let scale = window.scale_factor();
    let side = (f32::from(bounds.size.width) * scale).round() as u32;
    if side == 0 {
        return;
    }
    // A card far down the gallery waits for its picture until the list comes near it.
    let sight = window.content_mask().bounds;
    if !sight.dilate(sight.size.height).intersects(&bounds) {
        return;
    }
    let play = play.map(|(place, tick)| (place, tick.filter(|_| !cx.reduce_motion())));
    if let Some((_, Some(_))) = play {
        window.request_animation_frame();
    }
    if let Some(picture) = picture(key, side, play, Some(window), cx) {
        let bounds = whole_pixels(bounds, side, scale);
        let _ = window.paint_image(bounds, bounds, Corners::default(), picture, 0, grey);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIERS: [Option<Tier>; 5] = [
        None,
        Some(Tier::Bronze),
        Some(Tier::Silver),
        Some(Tier::Gold),
        Some(Tier::Platinum),
    ];

    #[test]
    fn every_tier_has_its_own_colour() {
        for dark in [true, false] {
            let all: std::collections::HashSet<_> =
                TIERS.iter().map(|t| tier_hex(*t, dark)).collect();
            assert_eq!(all.len(), 5);
        }
    }

    /// Every award has a trophy of its own and there is one for the secrets; nothing else is
    /// bundled. Each is read, and each fills a good part of its square at rest and in the loop.
    #[test]
    fn every_award_has_a_trophy_that_draws() {
        let mut keys: Vec<&str> = Award::all().map(|a| a.rule().key).collect();
        keys.push(COVERED);
        keys.sort_unstable();
        let bundled: Vec<&str> = TROPHIES.iter().map(|(k, _)| *k).collect();
        assert_eq!(bundled, keys);
        for key in keys {
            let t = Lottie::read(find(key).unwrap()).unwrap_or_else(|| panic!("{key}: not read"));
            for at in [t.poster, t.poster + 45., t.poster + 90., t.poster + 135.] {
                let px = t.frame(at, SIDE).unwrap();
                let solid = px.as_chunks::<4>().0.iter().filter(|p| p[3] > 200).count();
                let share = solid as f32 / (SIDE * SIDE) as f32;
                assert!(
                    (0.1..0.9).contains(&share),
                    "{key} at {at}: {share} of the square"
                );
            }
        }
    }

    /// A trophy comes to rest without a jump: the loop as the window plays it, from the resting
    /// frame round to it, ends on the very same picture, and neither its last step nor the seam
    /// of the file is bigger than a step elsewhere (a flash of lightning is a big step anywhere).
    #[test]
    fn every_loop_ends_where_it_rests() {
        let step = |a: &[u8], b: &[u8]| {
            let off: u64 = a
                .iter()
                .zip(b)
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            off as f32 / a.len() as f32
        };
        let check = |key: &str, tgs: &[u8]| {
            let t = Lottie::read(tgs).unwrap();
            let count = lottie::FRAMES as usize;
            let at = |i: usize| t.frame(t.poster + i as f32, SIDE).unwrap();
            let rest = at(0);
            assert!(at(count) == rest, "{key}: the loop ends on another picture");
            let mut last = rest.clone();
            let steps: Vec<f32> = (1..=count)
                .map(|i| {
                    let now = at(i);
                    step(&std::mem::replace(&mut last, now), &last)
                })
                .collect();
            let seams = [count - 1, count - 1 - t.poster as usize];
            let usual = (0..count)
                .filter(|i| !seams.contains(i))
                .fold(0_f32, |m, i| m.max(steps[i]));
            for seam in seams {
                let seam = steps[seam];
                assert!(
                    seam <= usual * 1.3 + 0.5,
                    "{key}: the seam {seam}, elsewhere {usual}"
                );
            }
        };
        // 180 frames of each: every trophy on a thread of its own.
        std::thread::scope(|s| {
            for (key, tgs) in TROPHIES {
                s.spawn(move || check(key, tgs));
            }
        });
    }

    /// What a place shows, as bytes; every frame asked for is drawn before the next call.
    fn shown(
        play: (Place, Option<u32>),
        key: &'static str,
        cx: &mut gpui_kit::TestAppContext,
    ) -> Option<Vec<u8>> {
        let now = cx.update(|cx| picture(key, SIDE, Some(play), None, cx));
        cx.run_until_parked();
        now.map(|p| p.as_bytes(0).unwrap().to_vec())
    }

    const SIDE: u32 = 40;

    /// The blink of 2.3.0: the toast and the panel begin to play before they have ever rested,
    /// so when the loop was over nobody had drawn the resting picture yet and the place stood
    /// empty for a frame or two. Now a place that has shown something is never empty.
    #[gpui_kit::test]
    fn a_loop_ends_without_a_gap(cx: &mut gpui_kit::TestAppContext) {
        for (place, key) in [
            (Place::Panel, "phoenix"),
            (Place::Toast(7), "up_1t"),
            (Place::Card(Award::Hush), "hush"),
        ] {
            let trophy = Lottie::read(find(key).unwrap()).unwrap();
            let frame = |tick: u32| trophy.frame(trophy.poster + tick as f32, SIDE);
            // The file is read, then the first frames are drawn; from then on it is never empty.
            let first = (0..4).find_map(|_| shown((place, Some(0)), key, cx));
            assert_eq!(first, frame(0), "{place:?}");
            for tick in 1..180 {
                // Drawn ahead, every frame is there in its time.
                assert!(shown((place, Some(tick)), key, cx) == frame(tick), "{place:?} at {tick}");
            }
            // The loop is over: the resting picture at once, and the same one ever after.
            for _ in 0..3 {
                assert!(shown((place, None), key, cx) == frame(0), "{place:?}: not the resting one");
            }
        }
        // Only the panel keeps a picture of its own at rest.
        let left: Vec<Place> = cx.update(|cx| {
            let running = &cx.default_global::<Shelf>().running;
            running.keys().copied().collect()
        });
        assert_eq!(left, [Place::Panel]);
    }

    #[test]
    fn a_picture_lies_on_whole_pixels() {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            for w in [38., 48., 58., 96., 136., 277.] {
                let at = Bounds::new(gpui_kit::point(px(10.3), px(77.77)), gpui_kit::size(px(w), px(w)));
                let side = (w * scale).round();
                let b = whole_pixels(at, side as u32, scale);
                let on = |x: Pixels| (f32::from(x) * scale - (f32::from(x) * scale).round()).abs() < 1e-3;
                assert!(on(b.origin.x) && on(b.origin.y), "{scale} {w}");
                assert!((f32::from(b.size.width) * scale - side).abs() < 1e-3);
                assert!((f32::from(b.origin.x) - 10.3).abs() <= 0.5 / scale + 1e-3);
            }
        }
    }

    /// A slow computer: frames come late. The last one drawn stays until then, also at the end.
    #[gpui_kit::test]
    fn late_frames_leave_no_hole(cx: &mut gpui_kit::TestAppContext) {
        let (place, key) = (Place::Panel, "hush");
        let trophy = Lottie::read(find(key).unwrap()).unwrap();
        let frame = |tick: u32| trophy.frame(trophy.poster + tick as f32, SIDE);
        let now = |tick: Option<u32>, cx: &mut gpui_kit::TestAppContext| {
            let picture = cx.update(|cx| picture(key, SIDE, Some((place, tick)), None, cx));
            picture.map(|p| p.as_bytes(0).unwrap().to_vec())
        };
        while now(Some(0), cx).is_none() {
            cx.run_until_parked();
        }
        // Nothing is drawn between these: each shows the newest frame there is.
        assert!(now(Some(3), cx) == frame(3), "drawn ahead");
        assert!(now(Some(40), cx) == frame(4), "the newest before it");
        assert!(now(Some(90), cx) == frame(4));
        assert!(now(None, cx) == frame(4), "over, and the resting one is not drawn yet");
        cx.run_until_parked();
        assert!(now(None, cx) == frame(0));
        // Another award in the same place never shows the one before it.
        let other = cx.update(|cx| picture("phoenix", SIDE, Some((place, Some(0))), None, cx));
        assert!(other.is_none());
    }

    /// A closed gallery leaves nothing behind; what a toast shows stays.
    #[gpui_kit::test]
    fn the_gallery_is_put_away(cx: &mut gpui_kit::TestAppContext) {
        let places = [
            (Place::Panel, Some(5)),
            (Place::Card(Award::Hush), None),
            (Place::Step(Award::Hush), None),
            (Place::Toast(1), Some(5)),
        ];
        for _ in 0..3 {
            for play in places {
                shown(play, "hush", cx);
            }
        }
        cx.update(put_away);
        cx.update(|cx| {
            let shelf = cx.default_global::<Shelf>();
            assert!(shelf.stills.keys().all(|s| !s.gallery));
            assert!(shelf.running.keys().eq([&Place::Toast(1)]));
            assert!(shelf.read.keys().eq([&"hush"]));
        });
        // Opened again it is drawn again.
        shown(places[1], "hush", cx);
        assert!(shown(places[1], "hush", cx).is_some());
    }

    /// A loop is cut into its own 60 frames a second and is over after the last one.
    #[test]
    fn a_tick_is_a_frame_of_the_loop() {
        let since = Instant::now();
        let at = |k: f32| tick(since, since + length().mul_f32(k));
        assert_eq!(at(0.), Some(0));
        assert_eq!(at(0.5), Some(90));
        assert_eq!(at(0.999), Some(179));
        assert_eq!(at(1.), None);
        // Not begun yet: it stands on its first frame.
        assert_eq!(tick(since + Duration::from_secs(1), since), Some(0));
    }
    /// Pictures for `tools/trophies/compare.py`, which holds them against rlottie's:
    /// `BOLTTORRENT_TROPHY_DUMP=<dir> cargo test -p bolttorrent-desktop dump_trophies -- --ignored`.
    #[test]
    #[ignore = "writes pictures for a comparison by hand"]
    fn dump_trophies() {
        let dir = std::path::PathBuf::from(std::env::var("BOLTTORRENT_TROPHY_DUMP").unwrap());
        let mut slowest = (0., "");
        for (key, tgs) in TROPHIES {
            let t = Lottie::read(tgs).unwrap();
            for at in [0, 37, 74, 111, 148] {
                std::fs::write(
                    dir.join(format!("{key}-{at}.bgra")),
                    t.frame(at as f32, 256).unwrap(),
                )
                .unwrap();
            }
            let began = Instant::now();
            for i in 0..36 {
                let _ = t.frame(i as f32 * 5., 168);
            }
            let ms = began.elapsed().as_secs_f32() * 1000. / 36.;
            println!("{key}: {ms:.2} ms a frame at 168 px");
            if ms > slowest.0 {
                slowest = (ms, key);
            }
        }
        println!("slowest: {} {:.2} ms", slowest.1, slowest.0);
    }
}
