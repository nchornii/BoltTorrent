//! The trophies (round 15): every award is a thing of its own, drawn as a Lottie animation by
//! `tools/trophies` and bundled as `assets/trophies/<key>.tgs`. A family of steps is one idea
//! carried further (candle, torch, bowl of fire, sun), made of its tier's metal.
//!
//! It is drawn in two acts, three seconds each: how it comes (`<key>_in.tgs`), and a calm loop in
//! which it lives after that (`<key>.tgs`). An unlock and a pick show both, the pointer resting on
//! a card starts the calm one. A trophy at rest stands on the first frame of the calm loop, the very
//! picture its entrance ends with; with reduced motion it never moves. One not earned yet is the
//! same thing without its colours; a secret one stays under its cloth.
//!
//! All of it is drawn off the main thread: the resting pictures once for each size, the frames of a
//! playing trophy a few ahead of their time. A big one takes 3 to 9 ms a frame, and only while it
//! plays. The gallery's pictures are put away a while after it closes.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, Bounds, Corners, Div, EntityId, Global, ParentElement as _, Pixels, RenderImage, Styled as _,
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
    /// The big one of Statistics, by the page it is on (two windows may show the page), and one
    /// in the row beside it (`stats::stage`).
    Latest(EntityId),
    Shelf(Award),
}

impl Place {
    fn room(self) -> Room {
        match self {
            Place::Panel | Place::Card(_) | Place::Step(_) => Room::Gallery,
            Place::Latest(_) | Place::Shelf(_) => Room::Stats,
            Place::Toast(_) => Room::Anywhere,
        }
    }

    /// One at a time and big: its own frame is its resting picture.
    fn alone(self) -> bool {
        matches!(self, Place::Panel | Place::Latest(_))
    }

    /// It lives for as long as its page is open: its calm loop is drawn once and kept (`Tape`).
    /// A frame takes ten times less to unpack than to draw, a loop 180 px wide about 7 MB.
    fn stays(self) -> bool {
        matches!(self, Place::Latest(_))
    }
}

/// Whose pictures they are: a room that nobody is in any more puts its own away (`put_away`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Room {
    Gallery,
    Stats,
    /// The toasts': small, and kept.
    Anywhere,
}

/// How long one act takes: the entrance, or one calm loop.
fn length() -> Duration {
    Duration::from_secs_f32(lottie::FRAMES / lottie::FPS * motion::slow())
}

/// A trophy that plays: since when, and up to when. Its frames are counted from the first of the
/// entrance, so the calm loops begin at `ACT` and go on for as long as it plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    since: Instant,
    /// The frame it began at.
    from: u32,
    /// The frame it comes to rest at, where a calm loop ends; None: it goes on.
    until: Option<u32>,
}

impl Play {
    /// It comes at `since` and stays alive.
    pub fn enter(since: Instant) -> Play {
        Play {
            since,
            from: 0,
            until: None,
        }
    }

    /// It is there already and starts to live.
    pub fn calm(since: Instant) -> Play {
        Play {
            since,
            from: ACT,
            until: None,
        }
    }

    /// To rest after so many calm loops.
    pub fn loops(mut self, n: u32) -> Play {
        self.until = Some(ACT * (n + 1));
        self
    }

    /// The frame shown at `now`; None: it is over. There are 60 frames a second, so on a faster
    /// screen the same picture is shown more than once.
    pub fn tick(&self, now: Instant) -> Option<u32> {
        let k = now.saturating_duration_since(self.since).as_secs_f32() / length().as_secs_f32();
        let tick = self.from + (k * lottie::FRAMES) as u32;
        self.until.is_none_or(|end| tick < end).then_some(tick)
    }

    /// While there is a reason to play it goes on; without one it plays its loop to the end and
    /// rests. False: it rests already.
    pub fn go_on(&mut self, reason: bool, now: Instant) -> bool {
        let Some(tick) = self.tick(now) else {
            return false;
        };
        self.until = match (reason, self.until) {
            (true, _) => None,
            (false, None) => Some(rest_after(tick)),
            (false, end) => end,
        };
        true
    }
}

/// The first resting frame after `tick`.
fn rest_after(tick: u32) -> u32 {
    (tick / ACT + 1).max(1) * ACT
}

/// A trophy at rest, `w` px wide and high.
pub fn badge(award: Award, shown: Shown, w: f32) -> Div {
    let (key, look) = (key(award, shown), Look::of(shown));
    layer(key, look, w, None, true)
}

/// A trophy at frame `tick` of its `Play`; None: at rest.
pub fn playing(award: Award, shown: Shown, w: f32, place: Place, tick: Option<u32>) -> Div {
    let (key, look) = (key(award, shown), Look::of(shown));
    layer(key, look, w, Some((place, tick)), true)
}

/// `playing`, for one who asks for the frames himself (`stats::stage`).
pub fn still_or(award: Award, shown: Shown, w: f32, place: Place, tick: Option<u32>) -> Div {
    let (key, look) = (key(award, shown), Look::of(shown));
    layer(key, look, w, Some((place, tick)), false)
}

/// A trophy on its way: in its colours as high as it has come (`level`, 0 to 1), the rest of it
/// in the shade. The very top stays there until it is earned. As with `still_or`, the frames are
/// asked for by the caller.
pub fn rising(award: Award, level: f32, w: f32, place: Place, tick: Option<u32>) -> Div {
    let key = key(award, Shown::Earned);
    // A trophy fills its square but for a narrow edge.
    let lit = (w * (EDGE + (1. - 2. * EDGE) * level.clamp(0., NEARLY))).round();
    let lit = if level > 0. { lit } else { 0. };
    let part = |look: Look| layer(key, look, w, Some((place, tick)), false).absolute().left_0();
    div()
        .relative()
        .flex_shrink_0()
        .size(px(w))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(w - lit))
                .overflow_hidden()
                .child(part(Look::SHADE).top_0()),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(lit))
                .overflow_hidden()
                .child(part(Look::of(Shown::Earned)).bottom_0()),
        )
}

/// The empty edge round a trophy, as a share of its square, and how high one not earned yet may
/// come at most.
const EDGE: f32 = 0.08;
const NEARLY: f32 = 0.8;

/// How a picture is laid on the page.
#[derive(Clone, Copy)]
struct Look {
    grey: bool,
    seen: f32,
}

impl Look {
    /// The part of a trophy on its way that is not reached yet: its own colours, far from the
    /// light.
    const SHADE: Look = Look {
        grey: false,
        seen: 0.3,
    };

    fn of(shown: Shown) -> Look {
        let (grey, seen) = match shown {
            Shown::Earned => (false, 1.),
            Shown::Locked => (true, UNEARNED),
            Shown::Hidden => (false, VEILED),
        };
        Look { grey, seen }
    }
}

/// `asks`: a frame of a play asks for the next one.
fn layer(
    key: &'static str,
    look: Look,
    w: f32,
    play: Option<(Place, Option<u32>)>,
    asks: bool,
) -> Div {
    let picture = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, cx| {
            if asks && !cx.reduce_motion() && play.is_some_and(|(_, tick)| tick.is_some()) && near(bounds, window) {
                window.request_animation_frame();
            }
            paint(key, look.grey, bounds, play, window, cx);
        },
    )
    .size_full();
    div()
        .flex_shrink_0()
        .size(px(w))
        .when(look.seen < 1., |d| d.opacity(look.seen))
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
/// The frames of one act.
pub const ACT: u32 = lottie::FRAMES as u32;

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
    /// Whoever it was made for.
    room: Room,
}

/// A trophy that plays in one place.
struct Running {
    key: &'static str,
    side: u32,
    /// The frame asked for last.
    at: u32,
    /// The frame shown now; it stays until a later one is there, so the place is never empty.
    shown: Option<Drawn>,
    /// Frames drawn ahead of their time, and those being drawn.
    ready: Vec<Drawn>,
    asked: Vec<u32>,
    /// Nothing else would draw the window again when a frame comes.
    waits: bool,
    /// The frames of the calm loop drawn so far (`Place::stays`).
    tape: Tape,
}

/// A calm loop, each frame of it folded small and laid after the last one.
#[derive(Default)]
struct Tape {
    bytes: Vec<u8>,
    /// Where a frame is, by its number in the loop.
    at: HashMap<u32, std::ops::Range<usize>>,
}

impl Tape {
    /// It grows by this much: a loop is 5 to 13 MB, and doubling would waste as much again.
    const STEP: usize = 1 << 20;

    fn add(&mut self, frame: u32, packed: &[u8]) {
        if self.at.contains_key(&frame) {
            return;
        }
        if self.bytes.capacity() - self.bytes.len() < packed.len() {
            self.bytes.reserve_exact(packed.len().max(Self::STEP));
        }
        let from = self.bytes.len();
        self.bytes.extend_from_slice(packed);
        self.at.insert(frame, from..self.bytes.len());
    }

    fn frame(&self, frame: u32) -> Option<Vec<u8>> {
        self.at.get(&frame).map(|at| self.bytes[at.clone()].to_vec())
    }

    fn full(&self) -> bool {
        self.at.len() == ACT as usize
    }
}

fn fold(picture: &RenderImage) -> Option<Vec<u8>> {
    use std::io::Write as _;
    let mut out = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    out.write_all(picture.as_bytes(0)?).ok()?;
    out.finish().ok()
}

fn unfold(packed: &[u8], side: u32) -> Option<RenderImage> {
    use std::io::Read as _;
    let mut bytes = Vec::with_capacity(side as usize * side as usize * 4);
    flate2::read::DeflateDecoder::new(packed).read_to_end(&mut bytes).ok()?;
    render(bytes, side)
}

#[derive(Clone)]
struct Drawn {
    tick: u32,
    picture: Arc<RenderImage>,
}

impl Global for Shelf {}

impl Shelf {
    /// Lets go of the files nothing plays from.
    fn tidy(&mut self) {
        let playing: Vec<&str> = (self.running.values())
            .filter(|r| !r.tape.full())
            .flat_map(|r| [r.key, entrance(r.key)])
            .collect();
        self.read.retain(|k, _| playing.contains(k));
    }
}

fn find(name: &str) -> Option<&'static (&'static str, &'static [u8])> {
    let i = TROPHIES.binary_search_by(|(k, _)| (*k).cmp(name)).ok()?;
    Some(&TROPHIES[i])
}

/// The file with the entrance of a trophy.
fn entrance(key: &str) -> &'static str {
    find(&format!("{key}_in")).map_or("", |(name, _)| *name)
}

/// The file a frame of a play is in.
fn file(key: &'static str, tick: u32) -> &'static str {
    if tick < ACT { entrance(key) } else { key }
}

fn read(name: &str) -> Option<Lottie> {
    find(name).and_then(|(_, tgs)| Lottie::read(tgs))
}

fn image(trophy: &Lottie, t: f32, side: u32) -> Option<RenderImage> {
    render(trophy.frame(t, side)?, side)
}

fn render(bytes: Vec<u8>, side: u32) -> Option<RenderImage> {
    let buffer = image::RgbaImage::from_raw(side, side, bytes)?;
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
                let trophy = read(still.key)?;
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

/// A file of a trophy that plays, or None while it is being read. Kept while it plays.
fn trophy(name: &'static str, cx: &mut App) -> Option<Arc<Lottie>> {
    let shelf = cx.default_global::<Shelf>();
    if let Some(made) = shelf.read.get(name) {
        return made.get();
    }
    shelf.tidy();
    shelf.read.insert(name, Made::Asked);
    cx.spawn(async move |cx| {
        let made = cx
            .background_executor()
            .spawn(async move { read(name) })
            .await;
        cx.update(|cx| {
            cx.default_global::<Shelf>()
                .read
                .insert(name, Made::from(made));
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

/// The picture a place shows at frame `tick` of its play (None: at rest): that frame, or the last
/// one before it that is drawn already. None: not one is yet. The frames are drawn off the main
/// thread, a few ahead of their time.
fn run(
    place: Place,
    key: &'static str,
    side: u32,
    tick: Option<u32>,
    mut window: Option<&mut Window>,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    // It plays again from the start: what is there or on its way is of a later time.
    let again = |r: &Running| tick.filter(|t| t + ACT / 2 < r.at);
    let running = &mut cx.default_global::<Shelf>().running;
    let mut late = Vec::new();
    if let Some(r) = running.get_mut(&place)
        && again(r).is_some_and(|t| t >= ACT)
    {
        late.append(&mut r.ready);
        r.asked.clear();
        r.at = ACT;
        // The picture it rests on is the first of the calm loop.
        r.shown.iter_mut().for_each(|d| d.tick = ACT);
    }
    let other = |r: &Running| (r.key, r.side) != (key, side) || again(r).is_some();
    let other = running.get(&place).is_none_or(other);
    for drawn in late {
        cx.drop_image(drawn.picture, window.as_deref_mut());
    }
    if other {
        forget(place, window.as_deref_mut(), cx);
        let fresh = Running {
            key,
            side,
            at: 0,
            shown: None,
            ready: Vec::new(),
            asked: Vec::new(),
            waits: false,
            tape: Tape::default(),
        };
        cx.default_global::<Shelf>().running.insert(place, fresh);
    }
    // Both files are read as it comes: the calm loop follows without a wait. One that is on its
    // tape whole needs none.
    let whole = cx.default_global::<Shelf>().running.get(&place)?.tape.full();
    let files = [
        (tick.is_some_and(|t| t < ACT)).then(|| trophy(file(key, 0), cx)).flatten(),
        (!whole).then(|| trophy(key, cx)).flatten(),
    ];
    let r = cx.default_global::<Shelf>().running.get_mut(&place)?;
    r.waits = tick.is_none() || r.shown.is_none();
    // At rest it goes on to the end of the loop it is in, and stays there.
    let ahead = if tick.is_some() { AHEAD } else { 0 };
    let tick = tick.unwrap_or_else(|| match &r.shown {
        Some(d) if d.tick >= ACT && d.tick % ACT == 0 => d.tick,
        Some(d) => rest_after(d.tick),
        None => ACT,
    });
    r.at = tick;

    // What is wanted and neither here nor on its way.
    let mut wanted = Vec::new();
    for t in tick..=tick + ahead {
        let file = &files[usize::from(t >= ACT)];
        let kept = r.tape.at.contains_key(&(t % ACT)) && t >= ACT;
        if file.is_none() && !kept {
            continue;
        }
        let here = |d: &Drawn| d.tick == t;
        if !r.shown.iter().chain(&r.ready).any(here) && !r.asked.contains(&t) {
            r.asked.push(t);
            let kept = if kept { r.tape.frame(t % ACT) } else { None };
            wanted.push((t, file.clone(), kept));
        }
    }

    // The newest frame that is due.
    let due = (r.ready.iter())
        .filter(|d| d.tick <= tick)
        .max_by_key(|d| d.tick)
        .cloned();
    let mut gone = Vec::new();
    if let Some(due) = due {
        gone.extend(r.ready.extract_if(.., |d| d.tick <= due.tick).filter(|d| d.tick != due.tick));
        if r.shown.as_ref().is_none_or(|now| now.tick < due.tick) {
            gone.extend(r.shown.replace(due));
        }
    }
    let picture = r.shown.as_ref().map(|d| d.picture.clone());
    for drawn in gone {
        cx.drop_image(drawn.picture, window.as_deref_mut());
    }
    for (t, file, kept) in wanted {
        draw_ahead(place, (file, kept), key, side, t, cx);
    }
    picture
}

/// `from`: the file the frame is in, and the frame itself where it was drawn before.
fn draw_ahead(
    place: Place,
    from: (Option<Arc<Lottie>>, Option<Vec<u8>>),
    key: &'static str,
    side: u32,
    tick: u32,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let (file, kept) = from;
        let keep = place.stays() && tick >= ACT && kept.is_none();
        let drawn = cx
            .background_executor()
            .spawn(async move {
                let again = kept.and_then(|kept| unfold(&kept, side));
                let draw = || file.and_then(|f| image(&f, f.poster + (tick % ACT) as f32, side));
                again.or_else(draw).map(Arc::new)
            })
            .await;
        let first = drawn.clone().filter(|_| keep);
        cx.update(|cx| {
            let running = &mut cx.default_global::<Shelf>().running;
            // Nobody waits for it any more: another trophy is there, or this one began again.
            let Some(r) = running
                .get_mut(&place)
                .filter(|r| (r.key, r.side) == (key, side) && r.asked.contains(&tick))
            else {
                return;
            };
            r.asked.retain(|t| *t != tick);
            r.ready.extend(drawn.map(|picture| Drawn { tick, picture }));
            if r.waits {
                cx.refresh_windows();
            }
        });
        // Shown first, folded after.
        let Some(first) = first else {
            return;
        };
        let packed = cx
            .background_executor()
            .spawn(async move { fold(&first) })
            .await;
        cx.update(|cx| {
            let shelf = cx.default_global::<Shelf>();
            let r = shelf.running.get_mut(&place).filter(|r| (r.key, r.side) == (key, side));
            if let Some((r, packed)) = r.zip(packed) {
                r.tape.add(tick % ACT, &packed);
                if r.tape.full() {
                    shelf.tidy();
                }
            }
        });
    })
    .detach();
}

/// What to show now. `play`: the place and the frame of its play, None at rest.
///
/// It comes to rest without a gap: until the resting picture is made (the toast and the panel
/// start playing before they have ever rested) the place goes on with its own frames. And it
/// comes out of nothing: before the first frame of an entrance is drawn there is no picture.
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
        room: play.map_or(Room::Anywhere, |(place, _)| place.room()),
    };
    match play {
        Some((place, Some(tick))) if tick < ACT => run(place, key, side, Some(tick), window, cx),
        // The panel's is big and there is one at a time: its own frame is its resting picture.
        // Before the first one is drawn, the card's stands in for it. So is that of Statistics.
        Some((place, tick)) if place.alone() => {
            run(place, key, side, tick, window, cx).or_else(|| {
                let stills = &cx.default_global::<Shelf>().stills;
                (stills.iter())
                    .filter(|(s, _)| s.key == key)
                    .max_by_key(|(s, _)| s.side)
                    .and_then(|(_, made)| made.get())
            })
        }
        Some((place, Some(tick))) => {
            run(place, key, side, Some(tick), window, cx).or_else(|| still(rest, cx))
        }
        Some((place, None)) => {
            let picture = still(rest, cx);
            if picture.is_some() {
                forget(place, window.take(), cx);
                return picture;
            }
            let played = (cx.default_global::<Shelf>().running.get(&place))
                .is_some_and(|r| (r.key, r.side) == (key, side));
            played.then(|| run(place, key, side, None, window, cx))?
        }
        None => still(rest, cx),
    }
}

/// Nobody is in the room any more: its pictures leave the memory and the sprite atlas. Small
/// ones made for a toast stay.
pub fn put_away(room: Room, cx: &mut App) {
    let shelf = cx.default_global::<Shelf>();
    let places: Vec<Place> = (shelf.running.keys().copied())
        .filter(|p| p.room() == room)
        .collect();
    let stills: Vec<Made<RenderImage>> = (shelf.stills)
        .extract_if(|s, _| s.room == room)
        .map(|(_, made)| made)
        .collect();
    for place in places {
        forget(place, None, cx);
    }
    for picture in stills.iter().filter_map(Made::get) {
        cx.drop_image(picture, None);
    }
    cx.default_global::<Shelf>().tidy();
}

/// How many pictures and running trophies a room holds.
#[cfg(test)]
pub fn held(room: Room, cx: &mut App) -> usize {
    let shelf = cx.default_global::<Shelf>();
    shelf.stills.keys().filter(|s| s.room == room).count()
        + shelf.running.keys().filter(|p| p.room() == room).count()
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

/// In sight, or one screen away from it.
fn near(bounds: Bounds<Pixels>, window: &Window) -> bool {
    let sight = window.content_mask().bounds;
    sight.dilate(sight.size.height).intersects(&bounds)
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
    if !near(bounds, window) {
        return;
    }
    let play = play.map(|(place, tick)| (place, tick.filter(|_| !cx.reduce_motion())));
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

    /// Every award has a trophy of its own and there is one for the secrets, each in two acts;
    /// nothing else is bundled. Each is read, and each fills a good part of its square at rest and
    /// in the loop.
    #[test]
    fn every_award_has_a_trophy_that_draws() {
        let mut keys: Vec<&str> = Award::all().map(|a| a.rule().key).collect();
        keys.push(COVERED);
        keys.sort_unstable();
        let (comes, bundled): (Vec<&str>, Vec<&str>) =
            (TROPHIES.iter().map(|(k, _)| *k)).partition(|k| k.ends_with("_in"));
        assert_eq!(bundled, keys);
        assert_eq!(comes.len(), keys.len());
        for key in &keys {
            assert!(comes.contains(&entrance(key)), "{key}: how does it come?");
        }
        for key in keys {
            let t = read(key).unwrap_or_else(|| panic!("{key}: not read"));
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

    /// How far two pictures are apart, 0 to 255 for each byte; the colour of what nobody sees
    /// does not count.
    fn step(a: &[u8], b: &[u8]) -> f32 {
        let seen = |p: &[u8; 4], i: usize| {
            if i == 3 { u32::from(p[3]) } else { u32::from(p[i]) * u32::from(p[3]) / 255 }
        };
        let off: u64 = (a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0))
            .flat_map(|(a, b)| (0..4).map(move |i| u64::from(seen(a, i).abs_diff(seen(b, i)))))
            .sum();
        off as f32 / a.len() as f32
    }

    /// A trophy comes to rest without a jump: the calm loop, from the resting frame round to it,
    /// ends on the very same picture, and neither its last step nor the seam of the file is bigger
    /// than a step elsewhere. An entrance comes out of nothing and runs into the calm loop.
    #[test]
    fn every_loop_ends_where_it_rests() {
        let round = |key: &str, t: &Lottie| {
            let count = ACT as usize;
            let at = |i: usize| t.frame(t.poster + i as f32, SIDE).unwrap();
            let rest = at(0);
            assert!(at(count) == rest, "{key}: the loop ends on another picture");
            let mut last = rest;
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
        let comes = |key: &str, t: &Lottie| {
            let calm = read(key).unwrap();
            let nothing = t.frame(0., SIDE).unwrap();
            let seen = nothing.as_chunks::<4>().0.iter().filter(|p| p[3] > 60).count();
            assert!(seen < 60, "{key}: {seen} pixels are there before it comes");
            // At the same pace too: its last frame is the one the loop has before its first.
            let end = |t: &Lottie| t.frame(t.poster + lottie::FRAMES - 1., SIDE).unwrap();
            let off = step(&end(t), &end(&calm));
            assert!(off < 1., "{key}: the entrance ends {off} beside the calm loop");
        };
        // 180 frames of each: every trophy on a thread of its own.
        std::thread::scope(|s| {
            for (name, tgs) in TROPHIES {
                s.spawn(move || {
                    let t = Lottie::read(tgs).unwrap();
                    match name.strip_suffix("_in") {
                        Some(key) => comes(key, &t),
                        None => round(name, &t),
                    }
                });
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

    /// The big one of a page of Statistics.
    fn latest() -> Place {
        Place::Latest(EntityId::from(7))
    }

    /// A frame of a play as it is in the files.
    fn frame(key: &'static str, tick: u32) -> Option<Vec<u8>> {
        let t = read(file(key, tick)).unwrap();
        t.frame(t.poster + (tick % ACT) as f32, SIDE)
    }

    /// The blink of 2.3.0: the toast and the panel begin to play before they have ever rested,
    /// so when it was over nobody had drawn the resting picture yet and the place stood empty for
    /// a frame or two. Now a place that has shown something is never empty: not where the
    /// entrance hands over to the calm loop, not at the end, not when it starts again.
    #[gpui_kit::test]
    fn a_play_goes_on_without_a_gap(cx: &mut gpui_kit::TestAppContext) {
        for (place, key) in [
            (Place::Panel, "ratio_5"),
            (latest(), "ratio_5"),
            (Place::Toast(7), "ratio_5"),
            (Place::Card(Award::Hush), "hush"),
        ] {
            // The file is read, then the first frames are drawn; from then on it is never empty.
            let first = (0..4).find_map(|_| shown((place, Some(0)), key, cx));
            assert_eq!(first, frame(key, 0), "{place:?}");
            for near in [5, ACT, ACT * 2] {
                shown((place, Some(near - 5)), key, cx);
                for tick in near - 4..near + 8 {
                    // Drawn ahead, every frame is there in its time.
                    let now = shown((place, Some(tick)), key, cx);
                    assert!(now == frame(key, tick), "{place:?} at {tick}");
                }
            }
            // The loop is over: the resting picture, and the same one ever after.
            shown((place, None), key, cx);
            for _ in 0..3 {
                let now = shown((place, None), key, cx);
                assert!(now == frame(key, ACT), "{place:?}: not the resting one");
            }
            // It lives again.
            for tick in ACT..ACT + 8 {
                let now = shown((place, Some(tick)), key, cx);
                assert!(now.is_some(), "{place:?}: gone at {tick}");
                assert!(tick < ACT + 2 || now == frame(key, tick), "{place:?} again at {tick}");
            }
            shown((place, None), key, cx);
        }
        // Only the big ones keep a picture of their own at rest.
        let left: std::collections::HashSet<Place> = cx.update(|cx| {
            let running = &cx.default_global::<Shelf>().running;
            running.keys().copied().collect()
        });
        assert_eq!(left, [Place::Panel, latest()].into());
    }

    /// The large one of Statistics lives on: from its second loop on its frames are unpacked,
    /// not drawn, and are the same to the last byte. Nobody else keeps them, and they go with
    /// the room.
    #[gpui_kit::test]
    fn a_long_life_is_drawn_once(cx: &mut gpui_kit::TestAppContext) {
        let key = "hush";
        let kept = |place: Place, cx: &mut gpui_kit::TestAppContext| {
            cx.update(|cx| {
                let r = &cx.default_global::<Shelf>().running[&place];
                (r.tape.at.len(), r.tape.bytes.len())
            })
        };
        for place in [latest(), Place::Panel] {
            for tick in ACT..ACT * 2 + 1 {
                shown((place, Some(tick)), key, cx);
            }
        }
        let (count, bytes) = kept(latest(), cx);
        assert_eq!(count, ACT as usize);
        assert!(bytes < count * (SIDE * SIDE * 4) as usize * 2 / 3, "{bytes}");
        assert_eq!(kept(Place::Panel, cx).0, 0);
        // On its tape whole it needs no file any more.
        cx.update(|cx| {
            forget(Place::Panel, None, cx);
            cx.default_global::<Shelf>().tidy();
            assert!(cx.default_global::<Shelf>().read.is_empty());
        });
        for tick in ACT * 2 + 1..ACT * 2 + 12 {
            let now = shown((latest(), Some(tick)), key, cx);
            assert!(now == frame(key, tick), "at {tick}");
        }
        cx.update(|cx| {
            put_away(Room::Stats, cx);
            assert_eq!(held(Room::Stats, cx), 0);
        });
    }

    /// It comes out of nothing: no resting picture shows for a moment before the entrance.
    #[gpui_kit::test]
    fn an_entrance_shows_nothing_first(cx: &mut gpui_kit::TestAppContext) {
        let key = "ratio_5";
        let rest = (0..3).find_map(|_| shown((Place::Card(Award::Ratio5), None), key, cx));
        assert!(rest == frame(key, ACT));
        for place in [Place::Panel, Place::Toast(3)] {
            let now = cx.update(|cx| picture(key, SIDE, Some((place, Some(0))), None, cx));
            assert!(now.is_none(), "{place:?}");
        }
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
        let now = |tick: Option<u32>, cx: &mut gpui_kit::TestAppContext| {
            let picture = cx.update(|cx| picture(key, SIDE, Some((place, tick)), None, cx));
            picture.map(|p| p.as_bytes(0).unwrap().to_vec())
        };
        while now(Some(ACT), cx).is_none() {
            cx.run_until_parked();
        }
        // Nothing is drawn between these: each shows the newest frame there is.
        assert!(now(Some(ACT + 3), cx) == frame(key, ACT + 3), "drawn ahead");
        assert!(now(Some(ACT + 40), cx) == frame(key, ACT + 4), "the newest before it");
        assert!(now(Some(ACT + 90), cx) == frame(key, ACT + 4));
        assert!(now(None, cx) == frame(key, ACT + 4), "over, and the resting one is not drawn yet");
        cx.run_until_parked();
        assert!(now(None, cx) == frame(key, ACT));
        // Another award in the same place never shows the one before it.
        let other = cx.update(|cx| picture("phoenix", SIDE, Some((place, Some(ACT))), None, cx));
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
        cx.update(|cx| put_away(Room::Gallery, cx));
        cx.update(|cx| {
            let shelf = cx.default_global::<Shelf>();
            assert!(shelf.stills.keys().all(|s| s.room != Room::Gallery));
            assert!(shelf.running.keys().eq([&Place::Toast(1)]));
            // Both its acts are kept as long as it plays.
            let read: std::collections::HashSet<_> = shelf.read.keys().copied().collect();
            assert_eq!(read, ["hush", "hush_in"].into());
        });
        // Opened again it is drawn again.
        shown(places[1], "hush", cx);
        assert!(shown(places[1], "hush", cx).is_some());
    }

    /// An act is cut into its own 60 frames a second. The entrance is followed by the calm loop,
    /// which goes on while there is a reason and then ends where it began.
    #[test]
    fn a_play_enters_lives_and_rests() {
        let since = Instant::now();
        let at = |k: f32| since + length().mul_f32(k);
        let mut play = Play::enter(since);
        assert_eq!(play.tick(at(0.)), Some(0));
        assert_eq!(play.tick(at(0.5)), Some(ACT / 2));
        assert_eq!(play.tick(at(1.5)), Some(ACT + ACT / 2));
        assert_eq!(play.tick(at(9.25)), Some(ACT * 9 + ACT / 4));
        // Not begun yet: it stands on its first frame.
        let early = Play::enter(since + Duration::from_secs(1));
        assert_eq!(early.tick(since), Some(0));
        // No reason any more: to the end of this loop.
        assert!(play.go_on(false, at(2.25)));
        assert!(play.go_on(false, at(2.5)));
        assert_eq!(play.tick(at(2.99)), Some(ACT * 3 - 2));
        // The reason is back in time, and gone again.
        assert!(play.go_on(true, at(2.75)));
        assert_eq!(play.tick(at(3.5)), Some(ACT * 3 + ACT / 2));
        assert!(play.go_on(false, at(3.5)));
        assert_eq!(play.tick(at(4.)), None);
        assert!(!play.go_on(false, at(4.)));
        // Left while it comes: it comes to the end and rests.
        let mut play = Play::enter(since);
        assert!(play.go_on(false, at(0.3)));
        assert_eq!(play.tick(at(1.)), None);
        assert_eq!(Play::enter(since).loops(1).tick(at(1.99)), Some(ACT * 2 - 2));
        assert_eq!(Play::enter(since).loops(1).tick(at(2.)), None);
        assert_eq!(Play::calm(since).tick(since), Some(ACT));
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
            for at in [0, 37, 74, 111, 148, 179] {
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
