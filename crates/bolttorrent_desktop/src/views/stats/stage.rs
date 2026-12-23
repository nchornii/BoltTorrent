//! Where the trophies of the card play. The card (`stats::badge`) only leaves room for them and
//! says who stands there; they are painted here, by a small view that lies over the page and
//! takes no pointer. So a frame of a trophy draws eight pictures, and the page with its
//! calendar, hours and charts is taken as it was.
//!
//! The rules are the gallery's: a trophy plays while there is a reason and rests at the end of
//! its loop; frames are drawn off the window's thread; the pictures leave the memory a while
//! after nobody looks. The large one comes with its scene when it is first seen after it was
//! earned, then lives while it is in sight, in the window in front, with nothing over it and
//! somebody there. One in the row lives while the pointer rests on it, and the large one waits.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, AsyncApp, AvailableSpace, Bounds, ContentMask, Context, Entity, IntoElement,
    ParentElement as _, Pixels, Point, Render, Styled as _, WeakEntity, Window, canvas, div, px,
    size,
};

use crate::views::after::After as _;
use crate::theme::Words as _;
use crate::{
    api::Award,
    model::AppModel,
    motion,
    views::achievements::art::{self, Place, Play, Shown},
};

/// How much of the large one has to be in sight before it plays.
const ENOUGH: f32 = 0.6;
/// The pointer rests on a trophy this long before it wakes: one passed over stays still.
const REST: Duration = Duration::from_millis(120);
/// The pointer has not moved for this long: nobody is there to look, and the large one rests.
const ALONE: Duration = Duration::from_secs(60);
/// The page is drawn once a second at least: not drawn for longer, it was closed.
const AWAY: Duration = Duration::from_secs(5);
/// The pictures are kept this long after the page was last drawn.
const KEEP: Duration = Duration::from_secs(60);
/// The arrival counts as seen from here on, in frames: it has stood up by then. Scrolled away
/// before that, it comes again.
const MET: u32 = 100;

/// How a trophy stands in its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dress {
    Earned,
    /// Not earned yet, and how far it has come.
    Rising(f32),
    /// Under its cloth, for the secrets.
    Covered,
}

/// A place for a trophy as the page laid it out: where it is, and what of the page shows there.
#[derive(Clone, Copy, Debug)]
struct Slot {
    place: Place,
    award: Award,
    dress: Dress,
    at: Bounds<Pixels>,
    sight: Bounds<Pixels>,
}

impl Slot {
    /// The share of it that is in sight.
    fn seen(&self) -> f32 {
        let area = |b: Bounds<Pixels>| f32::from(b.size.width) * f32::from(b.size.height);
        let whole = area(self.at);
        if whole <= 0. || !self.sight.intersects(&self.at) {
            return 0.;
        }
        area(self.sight.intersect(&self.at)) / whole
    }
}

/// The places of the last layout, written by the page and read here.
#[derive(Clone, Default)]
pub struct Slots(Rc<RefCell<Vec<Slot>>>);

impl Slots {
    /// The page is laid out anew.
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    /// Room for a trophy, `w` px wide and high.
    pub fn slot(&self, place: Place, award: Award, dress: Dress, w: f32) -> gpui_kit::Div {
        let slots = self.0.clone();
        div().flex_shrink_0().size(px(w)).child(
            canvas(
                move |at, window, _| {
                    let sight = window.content_mask().bounds;
                    slots.borrow_mut().push(Slot {
                        place,
                        award,
                        dress,
                        at,
                        sight,
                    });
                },
                |_, _, _, _| {},
            )
            .size_full(),
        )
    }
}

pub struct Stage {
    model: Entity<AppModel>,
    pub slots: Slots,
    /// The place of the large one: its own in each window.
    pub large: Place,
    plays: HashMap<Place, (Award, Play)>,
    /// The trophy under the pointer, and the one it has rested on for `REST`.
    hovered: Option<Place>,
    awake: Option<Place>,
    /// Where the pointer was last, and since when.
    pointer: (Point<Pixels>, Instant),
    /// When the page was drawn last: after a while without it somebody has just opened it.
    last: Option<Instant>,
    /// The frames painted last; a new one is asked for when a play has another.
    painted: HashMap<Place, u32>,
    asked: bool,
    /// Drawn since the clock last looked, and whether the clock runs (`keep`).
    drawn: bool,
    kept: bool,
    /// A window of the automatic checks is never in front: it plays all the same.
    pub offscreen: bool,
}

impl Stage {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        Self {
            model,
            slots: Slots::default(),
            large: Place::Latest(cx.entity_id()),
            plays: HashMap::new(),
            hovered: None,
            awake: None,
            pointer: (Point::default(), Instant::now()),
            last: None,
            painted: HashMap::new(),
            asked: false,
            drawn: false,
            kept: false,
            offscreen: false,
        }
    }

    /// The pointer came over a trophy or left it.
    pub fn hover(&mut self, place: Place, over: bool, cx: &mut Context<Self>) {
        if !over {
            if self.hovered == Some(place) {
                self.hovered = None;
                self.awake = None;
                cx.notify();
            }
            return;
        }
        self.hovered = Some(place);
        cx.after_time(REST, move |this, cx| {
            if this.hovered == Some(place) {
                this.awake = Some(place);
                cx.notify();
            }
        }).detach();
    }

    /// Tells everyone what to do now: who begins, who goes on, who comes to rest.
    /// True: the large one is about to come, so its place is empty until then.
    fn direct(&mut self, slots: &[Slot], now: Instant, window: &Window, cx: &mut Context<Self>) -> bool {
        let at = window.mouse_position();
        let opened = self.last.replace(now).is_none_or(|last| now - last > AWAY);
        if at != self.pointer.0 || opened {
            self.pointer = (at, now);
        }
        let mut coming = false;
        let still = cx.reduce_motion();
        let (front, met) = {
            let m = self.model.read(cx);
            let front = (window.is_window_active() || self.offscreen) && !m.modal_open() && !m.win.locked;
            (front, m.prefs.stats.award.clone())
        };
        let there = now.saturating_duration_since(self.pointer.1) < ALONE;
        let row = self.awake.is_some_and(|p| p != self.large);
        self.plays.retain(|place, (award, _)| {
            (slots.iter()).any(|s| (s.place, s.award) == (*place, *award) && s.seen() > 0.)
        });
        for s in slots.iter().filter(|s| s.seen() > 0.) {
            let large = s.place == self.large;
            let news = large && s.dress == Dress::Earned && met.as_deref() != Some(s.award.rule().key);
            let reason = front
                && !still
                && if large {
                    s.seen() >= ENOUGH && (news || there && !row)
                } else {
                    self.awake == Some(s.place)
                };
            let on = (self.plays.get_mut(&s.place)).is_some_and(|(_, play)| play.go_on(reason, now));
            if !on {
                self.plays.remove(&s.place);
                if reason {
                    // The scene waits until the chart over it has grown.
                    let play = if news {
                        Play::enter(now + motion::d(motion::GLIDE))
                    } else {
                        Play::calm(now)
                    };
                    self.plays.insert(s.place, (s.award, play));
                }
            }
            let tick = self.tick(s.place, now);
            if news && front {
                coming = !still && tick.is_none();
                if s.seen() >= ENOUGH && (still || tick.is_some_and(|t| t >= MET)) {
                    self.meet(s.award, cx);
                }
            }
        }
        coming
    }

    /// The frame `place` shows. Once a trophy has come, thirty a second are enough for its calm,
    /// and the page behind is drawn again half as often.
    fn tick(&self, place: Place, now: Instant) -> Option<u32> {
        let tick = self.plays.get(&place).and_then(|(_, play)| play.tick(now))?;
        Some(if tick < art::ACT { tick } else { tick & !1 })
    }

    #[cfg(test)]
    pub fn playing(&self) -> Vec<(Place, u32)> {
        let now = Instant::now();
        self.plays.keys().filter_map(|p| Some((*p, self.tick(*p, now)?))).collect()
    }

    /// Its arrival was seen: from now on it is simply there, also after a restart.
    fn meet(&self, award: Award, cx: &mut Context<Self>) {
        let model = self.model.clone();
        cx.defer(move |cx| {
            let key = award.rule().key.to_owned();
            model.update(cx, |m, cx| m.edit_stats(|s| s.award = Some(key), cx));
        });
    }

    /// The trophies in sight, laid out where the page has left room for them.
    fn cast(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<(ContentMask<Pixels>, AnyElement)> {
        let slots = self.slots.0.borrow().clone();
        // One moment for the whole frame: no loop ends between here and the painting.
        let now = Instant::now();
        let coming = self.direct(&slots, now, window, cx);
        self.painted.clear();
        let mut out = Vec::new();
        for s in slots.iter().filter(|s| s.seen() > 0. && !(coming && s.place == self.large)) {
            let tick = self.tick(s.place, now);
            self.painted.extend(tick.map(|t| (s.place, t)));
            let w = f32::from(s.at.size.width);
            let trophy = match s.dress {
                Dress::Earned => art::still_or(s.award, Shown::Earned, w, s.place, tick),
                Dress::Rising(level) => art::rising(s.award, level, w, s.place, tick),
                Dress::Covered => art::still_or(s.award, Shown::Hidden, w, s.place, tick),
            };
            let mask = ContentMask { bounds: s.sight };
            let mut trophy = trophy.into_any_element();
            window.with_content_mask(Some(mask), |window| {
                let room = size(
                    AvailableSpace::Definite(s.at.size.width),
                    AvailableSpace::Definite(s.at.size.height),
                );
                trophy.prepaint_as_root(s.at.origin, room, window, cx);
            });
            out.push((mask, trophy));
        }
        if !self.painted.is_empty() && !std::mem::replace(&mut self.asked, true) {
            again(cx.weak_entity(), window);
        }
        self.drawn = true;
        self.keep(cx);
        out
    }

    /// Puts the pictures away once the page has not been drawn for a while: another tab, the
    /// tray, a window closed.
    fn keep(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.kept, true) {
            return;
        }
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor().timer(KEEP).await;
                let left = this.update(cx, |this, _| {
                    let left = !std::mem::take(&mut this.drawn);
                    if left {
                        this.kept = false;
                        this.plays.clear();
                    }
                    left
                });
                if left.unwrap_or(true) {
                    cx.update(|cx| art::put_away(art::Room::Stats, cx));
                    break;
                }
            }
        })
        .detach();
    }
}

/// Draws the stage again as soon as somebody on it has another frame (`Stage::tick`), not as
/// often as the screen could.
fn again(stage: WeakEntity<Stage>, window: &mut Window) {
    window.on_next_frame(move |window, cx| {
        let due = stage.update(cx, |this, cx| {
            let now = Instant::now();
            let due = (this.painted.iter()).any(|(place, t)| this.tick(*place, now) != Some(*t));
            if due {
                this.asked = false;
                cx.notify();
            }
            due
        });
        if let Ok(false) = due {
            again(stage, window);
        }
    });
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("stage");
        let this = cx.entity();
        canvas(
            move |_, window, cx| this.update(cx, |this, cx| this.cast(window, cx)),
            |_, cast, window, cx| {
                for (mask, mut trophy) in cast {
                    window.with_content_mask(Some(mask), |window| trophy.paint(window, cx));
                }
            },
        )
        .cover()
    }
}
