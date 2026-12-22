//! Achievements («Награды») in the window: the gallery (Ctrl+P → «Награды», the «Награды» tile
//! of Statistics, `--open achievements`), the toasts of new unlocks and the trophies themselves
//! (`art`: where they are kept and shown, `lottie`: their player).
//!
//! The rules and the record of what was earned are in bolttorrent_services; the model keeps the list
//! (`AppModel::achievements`) and greets unlocks it has not shown yet: one toast each, or one
//! summary for a batch or for the history counted on the first run.

pub mod art;
pub mod copy;
mod lottie;

use crate::theme::KeyStop as _;
use std::{
    collections::HashMap,
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

use gpui_kit::{
    AnyElement, App, AsyncApp, Context, Div, Entity, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Award, AwardGroup, AwardState, Tier},
    i18n::{L, Lang, lang},
    model::{AppModel, Toast, ToastAction, ToastTone},
    motion,
    prefs::Look,
    theme::{self, Palette},
    views::{
        dialogs::{self, DialogFocus, Frame, dialog},
        tablo::meters,
    },
};

use art::{Place, Shown, badge, playing};

// ---- the model's part -------------------------------------------------------------------------

/// How a batch of unlocks is greeted.
#[derive(Debug, PartialEq, Eq)]
pub enum Greeting {
    /// One toast per award.
    Each(Vec<Award>),
    /// One toast for all of them; `past`: the history counted on the first run.
    Summary { awards: Vec<Award>, past: bool },
}

/// Unlocks of the history, or three and more at once, make one toast; one or two come one by one.
pub fn greeting(fresh: &[&AwardState]) -> Option<Greeting> {
    if fresh.is_empty() {
        return None;
    }
    let mut awards: Vec<&AwardState> = fresh.to_vec();
    // The newest first, the rarest first among the same moment.
    awards.sort_by(|a, b| {
        b.earned_unix
            .cmp(&a.earned_unix)
            .then_with(|| b.tier.cmp(&a.tier))
    });
    let past = awards.iter().any(|s| s.past);
    let awards: Vec<Award> = awards.into_iter().map(|s| s.award).collect();
    Some(if past || awards.len() >= 3 {
        Greeting::Summary { awards, past }
    } else {
        Greeting::Each(awards)
    })
}

/// An award that only seeding through a VPN can bring.
fn of_air(a: Award) -> bool {
    use Award::*;
    matches!(a, FirstIncoming | AirDay | AirWeek | AirMonth | Phoenix)
}

impl AppModel {
    /// The awards to show: without Air, not those of Air.
    pub fn awards(&self) -> Vec<AwardState> {
        let air = self.air_on();
        (self.achievements.iter())
            .filter(|s| air || !of_air(s.award))
            .cloned()
            .collect()
    }

    /// Asks the engine for the list once (at start); later lists come as events.
    pub fn load_achievements(&mut self, cx: &mut Context<Self>) {
        let call = self.backend().achievements();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(list) = call.await {
                let _ = this.update(cx, |m, cx| m.set_achievements(list, cx));
            }
        })
        .detach();
    }

    /// Opens or closes the gallery, at `focus` or where it chooses.
    pub fn open_achievements(&mut self, open: bool, focus: Option<Award>, cx: &mut Context<Self>) {
        self.achievements_open = open;
        self.achievements_focus = focus;
        if open {
            let call = self.backend().achievements_opened();
            let failed = L("Couldn't save the awards", "Не удалось сохранить награды");
            self.act(failed, call, cx).detach();
        }
        cx.notify();
    }

    /// Keeps a fresh list and greets what it unlocked that this window has not shown. While the
    /// window is in the tray nobody would see the greeting: it waits, and the awards stay new,
    /// until the window is back (`set_shown`).
    pub fn set_achievements(&mut self, list: Vec<AwardState>, cx: &mut Context<Self>) {
        if !self.shown {
            self.achievements = list;
            cx.notify();
            return;
        }
        let air = self.air_on();
        let fresh: Vec<&AwardState> = list
            .iter()
            .filter(|s| air || !of_air(s.award))
            .filter(|s| s.earned() && !s.seen && !self.achievements_shown.contains(&s.award))
            .collect();
        let greeting = greeting(&fresh);
        let ids: Vec<Award> = fresh.iter().map(|s| s.award).collect();
        self.achievements = list;
        if let Some(g) = greeting {
            self.achievements_shown.extend(ids.iter().copied());
            self.greet(g, cx);
            let call = self.backend().achievements_seen(ids);
            self.act(
                L("Couldn't save the awards", "Не удалось сохранить награды"),
                call,
                cx,
            )
            .detach();
        }
        cx.notify();
    }

    fn greet(&mut self, g: Greeting, cx: &mut Context<Self>) {
        match g {
            Greeting::Each(awards) => {
                for a in awards {
                    let open = ToastAction {
                        label: L("Open", "Открыть").to_owned(),
                        run: Rc::new(move |m: &mut AppModel, cx: &mut Context<AppModel>| {
                            m.open_achievements(true, Some(a), cx)
                        }),
                    };
                    let text = L("New award", "Новая награда");
                    let id = self.toast(text, ToastTone::Ok, Some(9), Some(open), cx);
                    self.badge_toast(id, vec![a]);
                }
            }
            Greeting::Summary { awards, past } => {
                let all = ToastAction {
                    label: L("See all", "Смотреть все").to_owned(),
                    run: Rc::new(|m: &mut AppModel, cx: &mut Context<AppModel>| {
                        m.open_achievements(true, None, cx)
                    }),
                };
                let text = copy::summary(awards.len(), past);
                let id = self.toast(text, ToastTone::Ok, Some(12), Some(all), cx);
                self.badge_toast(id, awards);
            }
        }
    }

    fn badge_toast(&mut self, id: u64, awards: Vec<Award>) {
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.awards = awards;
        }
    }

    /// `--toast achievement`: a fresh unlock and the summary of the first run, for pictures. The
    /// list is asked for first: at start it may not be here yet.
    pub fn demo_achievement_toasts(&mut self, cx: &mut Context<Self>) {
        let call = self.backend().achievements();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(list) = call.await {
                let _ = this.update(cx, |m, cx| m.demo_greet(&list, cx));
            }
        })
        .detach();
    }

    fn demo_greet(&mut self, list: &[AwardState], cx: &mut Context<Self>) {
        let mut earned: Vec<&AwardState> = list.iter().filter(|s| s.earned()).collect();
        earned.sort_by_key(|s| std::cmp::Reverse(s.earned_unix));
        let summary = earned.iter().map(|s| s.award).collect::<Vec<_>>();
        let single = earned
            .iter()
            .find(|s| s.award == Award::Up1T)
            .or(earned.first())
            .map(|s| s.award);
        if !summary.is_empty() {
            self.greet(
                Greeting::Summary {
                    awards: summary,
                    past: true,
                },
                cx,
            );
        }
        if let Some(a) = single {
            self.greet(Greeting::Each(vec![a]), cx);
        }
    }
}

// ---- shared looks ---------------------------------------------------------------------------------

/// Progress and the picked card: Tablo's lime (ink on paper), Classic's blue.
pub fn accent(p: &Palette) -> Hsla {
    match p.look {
        Look::Tablo => p.k,
        Look::Classic => p.blue,
    }
}

/// The mark of an earned award: Tablo's lime, Classic's green.
pub fn done_color(p: &Palette) -> Hsla {
    match p.look {
        Look::Tablo => p.k,
        Look::Classic => p.green,
    }
}

/// A see-through colour laid over an opaque one, as one opaque colour.
pub fn flat(top: Hsla, under: Hsla) -> Hsla {
    theme::mix(Hsla { a: 1., ..top }, under, top.a)
}

/// The colour of a tier, as its badges' outline has it, for dots and words.
pub fn tier_color(t: Tier, p: &Palette) -> Hsla {
    gpui_kit::rgb(art::tier_hex(Some(t), p.dark)).into()
}

/// What a badge says under its name: the date, or a bar and the numbers.
pub fn status_line(s: &AwardState, w: f32, p: &Palette) -> Div {
    let mut d = div().flex().flex_col().items_center().gap(px(4.)).w_full();
    if let Some(at) = s.earned_unix {
        d = d.child(
            div()
                .text_size(theme::fs(11.))
                .line_height(theme::fs(14.))
                .text_color(p.text_2)
                .whitespace_nowrap()
                .child(copy::earned_on(at)),
        );
    } else if let Some(text) = copy::progress(s) {
        d = d
            .child(meters::meter(s.fraction(), 4., accent(p), p.piece_miss).w(px(w)).max_w_full())
            .child(
                div()
                    .max_w_full()
                    .text_size(theme::fs(11.))
                    .line_height(theme::fs(14.))
                    .text_color(p.text_2)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(text),
            );
    } else {
        // A secret teases; what is simply done or not says that it is not.
        let hint = copy::hint(s);
        d = d.child(
            div()
                .max_w_full()
                .text_size(theme::fs(11.))
                .line_height(theme::fs(14.))
                .text_color(if hint.is_some() { p.text_2 } else { p.text_3 })
                .line_clamp(2)
                .text_ellipsis()
                .child(hint.unwrap_or(L("Not yet", "Пока нет"))),
        );
    }
    d
}

// ---- the toast ----------------------------------------------------------------------------------

/// The inside of an achievement toast: its trophies, what happened and what it was, and the
/// toast's button under the words. In a narrow toast the trophies stand over the words. The
/// trophy of a single unlock plays once as the toast comes.
pub fn toast_line(t: &Toast, narrow: bool, p: &Palette, action: Option<AnyElement>) -> Div {
    let single = t.awards.len() == 1;
    let mut stack = div().relative().flex_shrink_0();
    if single {
        let tick = art::tick(t.born + motion::d(motion::TOAST_IN), Instant::now());
        let (a, place) = (t.awards[0], Place::Toast(t.id));
        stack = stack
            .my(px(-2.))
            .child(playing(a, Shown::Earned, TOAST_ONE, place, tick));
    } else {
        let n = t.awards.len().min(3);
        stack = stack
            .w(px(TOAST_MANY + TOAST_STEP * (n as f32 - 1.)))
            .h(px(TOAST_MANY));
        // The first award on top: drawn last.
        for (i, a) in t.awards.iter().take(n).enumerate().rev() {
            stack = stack.child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(TOAST_STEP * i as f32))
                    .child(badge(*a, Shown::Earned, TOAST_MANY)),
            );
        }
    }
    // A rare moment: the badges rise once the toast is half in, all done within 300 ms.
    let stack = motion::enter_staggered(
        stack,
        SharedString::from(format!("toast-badge-{}", t.id)),
        6.,
        motion::POP_IN,
        motion::TOAST_IN / 2,
    );
    let text = if single {
        let (name, rule) = copy::text(t.awards[0]);
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(
                div()
                    .text_size(theme::fs(11.))
                    .text_color(done_color(p))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t.text.clone()),
            )
            .child(
                div()
                    .text_size(theme::fs(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(name),
            )
            .child(
                div()
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(16.))
                    .text_color(p.text_2)
                    .child(rule),
            )
            .children(action.map(|a| div().mt(px(7.)).flex().child(a)))
    } else {
        let names: Vec<&str> = t.awards.iter().take(3).map(|a| copy::text(*a).0).collect();
        let more = t.awards.len().saturating_sub(3);
        let mut list = names.join(", ");
        if more > 0 {
            list = match lang() {
                Lang::En => format!("{list} and {more} more"),
                Lang::Ru => format!("{list} и ещё {more}"),
            };
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .text_size(theme::fs(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(t.text.clone()),
            )
            .child(
                div()
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(16.))
                    .text_color(p.text_2)
                    .child(list),
            )
            .children(action.map(|a| div().mt(px(6.)).flex().child(a)))
    };
    let line = div().flex_1().min_w_0().flex();
    if narrow {
        let text = text.flex_none().w_full();
        line.flex_col().gap(px(6.)).child(stack).child(text)
    } else {
        line.items_start().gap(px(12.)).child(stack).child(text)
    }
}

// ---- the gallery --------------------------------------------------------------------------------

/// The trophies' sizes, px: a card's, a step's in the panel; in a toast the only one, one of
/// several and how far apart those stand. The picked one's follows the window (`Room`).
const CARD_TROPHY: f32 = 136.;
const STEP_TROPHY: f32 = 48.;
const STEP_PAD: f32 = 3.;
const TOAST_ONE: f32 = 96.;
const TOAST_MANY: f32 = 58.;
const TOAST_STEP: f32 = 46.;
/// Between the cards, and between the grid and the panel.
const GAP: f32 = 12.;
/// A card is at least this wide: its trophy with air round it and a name in two lines.
const CARD_MIN: f32 = 176.;
/// The panel's padding.
const PANEL_PAD: f32 = 18.;
/// The gallery's pictures are kept this long after it closes: opened again soon, it is at once
/// as it was.
const KEEP: Duration = Duration::from_secs(60);
/// A trophy plays once the pointer has rested on it this long: one passed over stays still.
const REST: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    All,
    Earned,
    Ahead,
}

/// How the gallery fills a window: nearly all of it, the panel with the picked award about a
/// quarter, the rest for as many cards in a row as stand in it without being cramped.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Room {
    width: f32,
    panel: f32,
    /// The picked trophy.
    trophy: f32,
    cols: f32,
    card: f32,
}

impl Room {
    fn of(vw: f32, vh: f32) -> Room {
        let width = (vw - 2. * dialogs::DIALOG_EDGE).min(1640.);
        let panel = (width * 0.28).clamp(260., 400.).floor();
        // As wide as the panel lets it be, and the words under it stay in sight.
        let trophy = (panel - 2. * PANEL_PAD).min((vh - 300.) * 0.6).clamp(180., 300.);
        let grid = width - CARD_EDGES - panel - GRID_SIDE;
        let cols = ((grid + GAP) / (CARD_MIN + GAP)).floor().max(2.);
        Room {
            width,
            panel,
            trophy: trophy.floor(),
            cols,
            card: ((grid - GAP * (cols - 1.)) / cols).floor(),
        }
    }
}

/// The dialog's own padding and hairlines, left and right.
const CARD_EDGES: f32 = 2. * (24. + 1.);
/// Beside the grid: the gap to the panel and the room for the grid's scroll bar.
const GRID_SIDE: f32 = 16. + 10.;

pub struct AchievementsView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    presence: dialogs::Shown<()>,
    picked: Option<Award>,
    /// When the reader last picked another award: its words fade in from then.
    picked_at: Option<Instant>,
    /// The trophies that play and since when; each comes to rest after one loop.
    plays: HashMap<Place, Instant>,
    /// The one under the pointer: it goes on playing.
    hovered: Option<Place>,
    filter: Filter,
    scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    /// It is in the window, coming or going too.
    drawn: bool,
}

impl AchievementsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            presence: dialogs::Shown::default(),
            picked: None,
            picked_at: None,
            plays: HashMap::new(),
            hovered: None,
            filter: Filter::All,
            scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            drawn: false,
        }
    }

    /// Out of the window: its pictures go a while later, unless it is opened again.
    fn leave(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.drawn) {
            return;
        }
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(KEEP).await;
            let _ = this.update(cx, |this, cx| {
                if !this.drawn {
                    art::put_away(cx);
                }
            });
        })
        .detach();
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model
            .update(cx, |m, cx| m.open_achievements(false, None, cx));
    }

    /// The reader picks an award (a card or a step of its family).
    fn pick(&mut self, a: Award, cx: &mut Context<Self>) {
        if self.picked != Some(a) {
            self.picked = Some(a);
            self.picked_at = Some(Instant::now());
            self.plays.insert(Place::Panel, Instant::now());
            self.detail_scroll
                .set_offset(gpui_kit::point(px(0.), px(0.)));
            cx.notify();
        }
    }

    /// The pointer came over a trophy or left it. Left, it plays its loop to the end.
    fn hover(&mut self, place: Place, over: bool, cx: &mut Context<Self>) {
        if !over {
            if self.hovered == Some(place) {
                self.hovered = None;
            }
            return;
        }
        self.hovered = Some(place);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(REST).await;
            let _ = this.update(cx, |this, cx| {
                if this.hovered == Some(place) {
                    this.plays.entry(place).or_insert_with(Instant::now);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Takes the finished loops away; the one under the pointer starts again.
    fn tick_plays(&mut self, now: Instant) {
        let (length, hovered) = (art::length(), self.hovered);
        self.plays.retain(|place, since| {
            let played = now.saturating_duration_since(*since);
            if played < length {
                return true;
            }
            // In step with the loop before it, unless nothing was drawn for long.
            *since = if played < length * 2 { *since + length } else { now };
            hovered == Some(*place)
        });
    }

    /// How far the panel of the picked award has faded in: a short fade after a pick, none
    /// when the gallery opens (the dialog comes in as a whole).
    fn detail_fade(&mut self, window: &mut Window, cx: &App) -> f32 {
        let Some(at) = self.picked_at else {
            return 1.;
        };
        let k = at.elapsed().as_secs_f32() / motion::d(motion::HOVER).as_secs_f32();
        if k >= 1. || cx.reduce_motion() {
            self.picked_at = None;
            return 1.;
        }
        window.request_animation_frame();
        motion::ease_out(k)
    }
}

/// Where the gallery opens: the badge asked for, else the newest earned, else the closest.
fn first_pick(list: &[AwardState]) -> Option<Award> {
    list.iter()
        .filter(|s| s.earned())
        .max_by_key(|s| s.earned_unix)
        .or_else(|| {
            list.iter()
                .filter(|s| !copy::hidden(s))
                .max_by(|a, b| a.fraction().total_cmp(&b.fraction()))
        })
        .map(|s| s.award)
}

fn seg(id: &'static str, label: String, on: bool, p: &Palette) -> gpui_kit::Stateful<Div> {
    let hover = p.text;
    let press = p.raise_3.opacity(0.6);
    div()
        .id(id)
        .flex()
        .items_center()
        .px(px(10.))
        .py(px(3.))
        .rounded(theme::r(if p.look == Look::Classic { 4. } else { 6. }))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(18.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .key_stop()
        .map(|this| {
            if on {
                let this = this.text_color(p.text);
                if p.dark {
                    this.bg(p.raise_3)
                } else {
                    this.bg(gpui_kit::white()).shadow(p.shadow_sm())
                }
            } else {
                this.text_color(p.text_2)
                    .hover(move |s| s.text_color(hover))
                    .active(move |s| s.text_color(hover).bg(press))
            }
        })
        .child(label)
}

impl Render for AchievementsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let (open, asked) = {
            let m = self.model.read(cx);
            (m.achievements_open, m.achievements_focus)
        };
        let opened = self.focus.sync(open, window, cx);
        let Some(at) = self.presence.tick_open(open, window, cx) else {
            self.leave(cx);
            return div().into_any_element();
        };
        self.drawn = true;
        let list = self.model.read(cx).awards();
        if opened {
            self.picked = asked;
            self.picked_at = None;
            self.hovered = None;
            // The trophy it opens at plays once, when the dialog has come in.
            self.plays.clear();
            self.plays
                .insert(Place::Panel, Instant::now() + motion::d(motion::DIALOG_IN));
            self.filter = Filter::All;
            self.detail_scroll
                .set_offset(gpui_kit::point(px(0.), px(0.)));
            // Opened at a badge (a toast, the Statistics tile): its section comes into view.
            let section = asked
                .and_then(|a| AwardGroup::ALL.iter().position(|g| *g == a.rule().group))
                .unwrap_or(0);
            self.scroll.scroll_to_top_of_item(section);
        }
        // The list may come after the gallery opened (--open achievements at start).
        if self
            .picked
            .is_none_or(|a| !list.iter().any(|s| s.award == a))
        {
            self.picked = first_pick(&list);
            self.detail_scroll
                .set_offset(gpui_kit::point(px(0.), px(0.)));
        }
        // One moment for the whole frame: no loop ends between here and the painting.
        let now = Instant::now();
        self.tick_plays(now);
        let classic = p.look == Look::Classic;
        let radius = if classic { 6. } else { 12. };
        let card_bg = flat(p.raise, p.surface);
        let earned = list.iter().filter(|s| s.earned()).count();
        let total = list.len();

        // The bar over the grid: the filter, and the medals by tier.
        let counts = [
            (Filter::All, "ach-f-all", L("All", "Все"), total),
            (
                Filter::Earned,
                "ach-f-earned",
                L("Earned", "Получено"),
                earned,
            ),
            (
                Filter::Ahead,
                "ach-f-ahead",
                L("Ahead", "Впереди"),
                total - earned,
            ),
        ];
        let mut segs = div()
            .flex()
            .flex_shrink_0()
            .gap(px(2.))
            .p(px(3.))
            .rounded(theme::r(if classic { 6. } else { 8. }))
            .bg(p.raise_2);
        for (f, id, label, n) in counts {
            segs = segs.child(
                seg(id, format!("{label} {n}"), self.filter == f, &p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if this.filter != f {
                            this.filter = f;
                            // Another list: it starts at its top, not where the last one was.
                            this.scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
                        }
                        cx.notify();
                    },
                )),
            );
        }
        // Every award once: the four tiers and the ones without a tier (firsts, skills,
        // secrets), so the counts add up to the header's. Short of room, they wrap.
        let mut medals = div()
            .min_w_0()
            .flex()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap_x(px(12.))
            .gap_y(px(4.));
        let kinds = [
            Some(Tier::Bronze),
            Some(Tier::Silver),
            Some(Tier::Gold),
            Some(Tier::Platinum),
            None,
        ];
        for t in kinds {
            let all = list.iter().filter(|s| s.tier == t).count();
            let got = list.iter().filter(|s| s.tier == t && s.earned()).count();
            let (name, dot) = match t {
                Some(t) => (copy::tier_name(t), tier_color(t, &p)),
                None => (L("Special", "Особые"), p.text_3),
            };
            medals = medals.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .whitespace_nowrap()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_2)
                    .child(div().size(px(9.)).rounded_full().bg(dot))
                    .child(format!("{name} {got}/{all}")),
            );
        }
        let bar = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .pb(px(10.))
            .font_features(theme::tnum())
            .child(segs)
            .child(div().flex_1())
            .child(medals);

        // The sections and their cards; the cards share the width of the grid evenly.
        let vh = f32::from(window.viewport_size().height);
        let vw = f32::from(window.viewport_size().width);
        let room = Room::of(vw, vh);
        let card_w = room.card;
        let mut grid = div()
            .id("ach-grid")
            .track_scroll(&self.scroll)
            .key_scroll(&self.scroll)
            .size_full()
            .overflow_y_scroll()
            .pr(px(10.))
            .font_features(theme::tnum())
            .flex()
            .flex_col()
            .gap(px(22.));
        // Picked: a filled ground, a step brighter than under the pointer.
        let on = flat(p.raise_3, p.surface);
        let hover = flat(p.raise_2, p.surface);
        let press = dialogs::press_shade(card_bg, hover, &p);
        for g in AwardGroup::ALL {
            let in_group: Vec<&AwardState> = list.iter().filter(|s| s.group == g).collect();
            let shown: Vec<&AwardState> = in_group
                .iter()
                .copied()
                .filter(|s| match self.filter {
                    Filter::All => true,
                    Filter::Earned => s.earned(),
                    Filter::Ahead => !s.earned(),
                })
                .collect();
            if shown.is_empty() {
                continue;
            }
            let got = in_group.iter().filter(|s| s.earned()).count();
            let mut cards = div().flex().flex_wrap().gap(px(GAP));
            for s in shown {
                let a = s.award;
                let picked = self.picked == Some(a);
                let dim = !s.earned();
                let place = Place::Card(a);
                let tick = self.plays.get(&place).and_then(|since| art::tick(*since, now));
                cards = cards.child(
                    div()
                        .id(SharedString::from(format!("ach-{}", a.rule().key)))
                        .debug_selector(|| format!("ach-{}", a.rule().key))
                        .w(px(card_w))
                        .flex()
                        .flex_col()
                        .items_center()
                        .px(px(10.))
                        .pt(px(12.))
                        .pb(px(12.))
                        .rounded(theme::r(radius))
                        .border_1()
                        .cursor_pointer()
                        .key_stop()
                        .map(|d| {
                            if picked {
                                d.bg(on).border_color(on)
                            } else {
                                d.bg(card_bg)
                                    .border_color(p.line)
                                    .hover(move |st| st.bg(hover))
                                    .active(move |st| st.bg(press))
                            }
                        })
                        .child(playing(a, Shown::of(s), CARD_TROPHY, place, tick))
                        .child(
                            div()
                                .mt(px(6.))
                                .mb(px(4.))
                                .h(theme::fs(34.))
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_center()
                                .text_size(theme::fs(13.))
                                .line_height(theme::fs(17.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if dim { p.text_2 } else { p.text })
                                .child(div().w_full().child(copy::name(s))),
                        )
                        // As high with a bar as without one: the cards of a row are even.
                        .child(
                            div()
                                .w_full()
                                // A hint in Russian and big text takes two lines.
                                .h(theme::fs(28.))
                                .child(status_line(s, card_w - 56., &p)),
                        )
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            this.hover(place, *over, cx)
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| this.pick(a, cx))),
                );
            }
            grid = grid.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(theme::fs(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(copy::group_name(g)),
                            )
                            .child(div().text_size(theme::fs(12.)).text_color(p.text_3).child(
                                match lang() {
                                    Lang::En => format!("{got} of {}", in_group.len()),
                                    Lang::Ru => format!("{got} из {}", in_group.len()),
                                },
                            )),
                    )
                    .child(cards),
            );
        }

        let fade = self.detail_fade(window, cx);
        let tick = self.plays.get(&Place::Panel).and_then(|since| art::tick(*since, now));
        let detail = self
            .picked
            .and_then(|a| list.iter().find(|s| s.award == a))
            .map(|s| detail(s, &list, room, fade, tick, &self.detail_scroll, &p, cx));

        // As tall as the window leaves, whatever the header takes at the text size in use: the
        // body asks for all of it and gives way to the card's height (`body_scrolls`), so the
        // grid scrolls and the dialog never scrolls around it.
        let body_h = (vh - dialogs::dialog_top() - dialogs::DIALOG_EDGE).max(240.);
        let body = div()
            .h(px(body_h))
            .flex_shrink(1.)
            .min_h_0()
            .px(px(24.))
            .pt(px(8.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(16.))
                    .pb(px(12.))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(grid)
                            .children(dialogs::scroll_thumb(&self.scroll, p.line_2)),
                    )
                    .children(detail),
            );
        dialog(
            Frame {
                id: "achievements",
                width: room.width,
                title: L("Awards", "Награды").into(),
                sub: Some(copy::counter(earned, total).into()),
                body: body.into_any_element(),
                footer: None,
                at,
                body_scrolls: true,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}

/// The panel on the right: the picked award in full, and the ladder it is a step of. `tick`: the
/// frame of its trophy's loop, None at rest.
#[allow(clippy::too_many_arguments)]
fn detail(
    s: &AwardState,
    list: &[AwardState],
    room: Room,
    fade: f32,
    tick: Option<u32>,
    detail_scroll: &ScrollHandle,
    p: &Palette,
    cx: &mut Context<AchievementsView>,
) -> AnyElement {
    let classic = p.look == Look::Classic;
    let panel = p.bg_2;
    let hidden = copy::hidden(s);
    let mut kicker = vec![copy::group_name(s.group).to_owned()];
    if let Some(t) = s.tier
        && !hidden
    {
        kicker.insert(0, copy::tier_name(t).to_owned());
    }
    let state_line = if let Some(at) = s.earned_unix {
        let when = copy::earned_on(at);
        let text = if s.past {
            match lang() {
                Lang::En => format!("Earned from history, {when}"),
                Lang::Ru => format!("Получено по истории, {when}"),
            }
        } else {
            match lang() {
                Lang::En => format!("Earned {when}"),
                Lang::Ru => format!("Получено {when}"),
            }
        };
        // The words wrap under a bigger text instead of running out of the panel.
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .text_size(theme::fs(12.5))
            .text_color(p.text)
            .child(theme::svg_icon("circle-check", 16., done_color(p)).flex_shrink_0())
            .child(div().min_w_0().child(text))
    } else if let Some(progress) = copy::progress(s) {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .w_full()
            .child(meters::meter(s.fraction(), 6., accent(p), p.piece_miss).w_full())
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_2)
                    .child(progress)
                    .child(crate::format::percent(f64::from(s.fraction()))),
            )
    } else {
        div().text_center()
            .text_size(theme::fs(12.5))
            .text_color(p.text_2)
            .child(if hidden {
                L("Not found yet", "Ещё не найдена")
            } else {
                L("Not earned yet", "Ещё не получена")
            })
    };

    // The ladder: the awards of its section for the same thing, the picked one marked.
    let family: Vec<&AwardState> = (list.iter())
        .filter(|o| o.group == s.group && o.award.rule().metric == s.award.rule().metric)
        .collect();
    let got = family.iter().filter(|o| o.earned()).count();
    let (step_hover, step_press) = (p.raise_2, p.raise_3);
    // All in one row: a long ladder's steps are a little smaller.
    let n = family.len() as f32;
    let step = ((room.panel - 2. * PANEL_PAD - 2. - 2. * (n - 1.)) / n - 2. * STEP_PAD)
        .min(STEP_TROPHY)
        .floor();
    let steps = (family.len() > 1).then(|| {
        let mut row = div().flex().justify_center().gap(px(2.));
        for f in &family {
            let a = f.award;
            let on = a == s.award;
            row = row.child(
                div()
                    .id(SharedString::from(format!("ach-step-{}", a.rule().key)))
                    .debug_selector(|| format!("ach-step-{}", a.rule().key))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.))
                    .p(px(STEP_PAD))
                    .rounded(theme::r(if classic { 4. } else { 8. }))
                    .map(|d| {
                        if on {
                            d.bg(p.raise_3)
                        } else {
                            d.hover(move |d| d.bg(step_hover))
                                .active(move |d| d.bg(step_press))
                        }
                    })
                    .cursor_pointer()
                    .key_stop()
                    .child(playing(a, Shown::of(f), step, Place::Step(a), None))
                    .on_click(cx.listener(move |this, _, _, cx| this.pick(a, cx))),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_center()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(match lang() {
                        Lang::En => format!("Step {got} of {}", family.len()),
                        Lang::Ru => format!("Ступень {got} из {}", family.len()),
                    }),
            )
            .child(row)
    });

    div()
        .relative()
        .w(px(room.panel))
        .flex_shrink_0()
        .min_h_0()
        .flex()
        .flex_col()
        .rounded(theme::r(if classic { 6. } else { 14. }))
        .bg(panel)
        .border_1()
        .border_color(p.line)
        .overflow_hidden()
        .child(
            div()
                .id("ach-detail")
                .track_scroll(detail_scroll)
                .key_scroll(detail_scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .p(px(PANEL_PAD))
                // Picking another award is quick and frequent: the panel's words only fade in. The
                // trophies change at once: a big picture that dims and comes back is a blink.
                .child(
                    div()
                        .id("ach-trophy")
                        .debug_selector(|| format!("ach-picked-{}", s.award.rule().key))
                        .my(px(-6.))
                        .child(playing(
                            s.award,
                            Shown::of(s),
                            room.trophy,
                            Place::Panel,
                            tick,
                        ))
                        .on_hover(cx.listener(|this, over: &bool, _, cx| {
                            this.hover(Place::Panel, *over, cx)
                        })),
                )
                .child(
                    div()
                        .opacity(fade)
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4.))
                        .text_center()
                        .child(
                            div()
                                .text_size(theme::fs(12.))
                                .text_color(match s.tier {
                                    Some(t) if !hidden => tier_color(t, p),
                                    _ => p.text_3,
                                })
                                .font_weight(FontWeight::MEDIUM)
                                .child(kicker.join(" · ")),
                        )
                        .child(
                            div()
                                .font_family(theme::font_display())
                                .text_size(theme::fs(22.))
                                .line_height(theme::fs(28.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .child(copy::name(s)),
                        )
                        .child(
                            div()
                                .text_size(theme::fs(13.5))
                                .line_height(theme::fs(19.))
                                .text_color(p.text_2)
                                .child(copy::rule_text(s)),
                        ),
                )
                .child(div().w_full().pt(px(4.)).opacity(fade).child(state_line))
                .children(steps.map(|s| div().w_full().pt(px(4.)).child(s))),
        )
        .children(dialogs::scroll_thumb(detail_scroll, p.line_2))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(award: Award, earned: Option<u64>, past: bool) -> AwardState {
        let r = award.rule();
        AwardState {
            award,
            group: r.group,
            tier: r.tier,
            unit: r.metric.unit(),
            value: 0,
            target: r.target,
            earned_unix: earned,
            past,
            seen: false,
        }
    }

    #[test]
    fn a_batch_or_the_history_makes_one_toast() {
        assert_eq!(greeting(&[]), None);
        let a = state(Award::Streak7, Some(5), false);
        let b = state(Award::Up1T, Some(9), false);
        let c = state(Award::Crowd25, Some(7), false);
        assert_eq!(
            greeting(&[&a, &b]),
            Some(Greeting::Each(vec![Award::Up1T, Award::Streak7]))
        );
        assert_eq!(
            greeting(&[&a, &b, &c]),
            Some(Greeting::Summary {
                awards: vec![Award::Up1T, Award::Crowd25, Award::Streak7],
                past: false
            })
        );
        let old = state(Award::FirstCopy, Some(1), true);
        assert_eq!(
            greeting(&[&old]),
            Some(Greeting::Summary {
                awards: vec![Award::FirstCopy],
                past: true
            })
        );
    }

    #[test]
    fn the_gallery_opens_at_the_newest_or_the_closest() {
        let mut near = state(Award::Streak30, None, false);
        near.value = 23;
        let far = state(Award::Up10T, None, false);
        let mut secret = state(Award::Lightspeed, None, false);
        secret.value = secret.target - 1;
        assert_eq!(
            first_pick(&[far.clone(), near.clone(), secret.clone()]),
            Some(Award::Streak30)
        );
        let got = state(Award::Feeds, Some(3), false);
        assert_eq!(first_pick(&[far, near, got]), Some(Award::Feeds));
    }

    /// The trophies are the point: half as big again as before round 25 on the cards and in the
    /// panel, never cramped, and the parts add up to the window.
    #[test]
    fn the_gallery_fills_the_window() {
        for (vw, vh, cols) in [
            (960., 640., 3.),
            (1300., 820., 4.),
            (1600., 900., 5.),
            (1920., 1080., 6.),
            (3840., 2000., 6.),
        ] {
            let r = Room::of(vw, vh);
            assert_eq!(r.cols, cols, "{vw}×{vh}: {r:?}");
            assert!(r.card >= CARD_MIN, "{r:?}");
            assert!(r.trophy <= r.panel - 2. * PANEL_PAD, "{r:?}");
            let used = r.cols * r.card + (r.cols - 1.) * GAP + GRID_SIDE + r.panel + CARD_EDGES;
            assert!(used <= r.width && r.width - used < r.cols, "{used} of {r:?}");
            assert!(r.width <= vw - 2. * dialogs::DIALOG_EDGE);
        }
        assert!(Room::of(1300., 820.).trophy >= 1.5 * 176.);
        const { assert!(CARD_TROPHY >= 1.5 * 84. && CARD_MIN >= CARD_TROPHY + 2. * 11.) };
    }

    #[test]
    fn the_icons_are_in_the_assets() {
        for name in ["trophy", "circle-check"] {
            let path = format!("icons/{name}.svg");
            assert!(crate::icons::find(&path).is_some(), "the icon set has no {path}");
        }
    }
}
