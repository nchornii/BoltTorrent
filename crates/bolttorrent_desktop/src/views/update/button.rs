//! The pill that lights up in the title bar of both looks when there is a newer version: a ring that
//! fills while it downloads, «Обновить» on the accent when it is here, amber with a word when
//! BoltTorrent needs the person. It is not there when there is nothing to say.
//!
//! It opens the news (`AppModel::open_news`) and never restarts by itself. It comes in once and
//! then stands still: the ring is live data, set and not eased. In both bars nothing stands to the
//! left of it but the empty stretch, so its coming, its going and its other word move nothing.

use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, Hsla, InteractiveElement as _, IntoElement as _,
    ParentElement as _, PathBuilder, Pixels, StatefulInteractiveElement as _, Styled as _, Window,
    canvas, div, point, prelude::FluentBuilder as _, px,
};

use crate::{
    model::AppModel,
    motion::{self, Presence},
    theme::{self, KeyStop as _, Words as _, Palette},
    views::{fixes, tablo::figures_width, tip::tip},
};

use super::say::Say;

const PAD: f32 = 10.;
const SIGN: f32 = 16.;
const GAP: f32 = 6.;
/// The sign alone: a square as high as the pill.
const SQUARE: f32 = 30.;

/// How wide the pill is with its word, and with the sign alone; 0 while there is none.
pub fn widths(say: &Say, window: &Window) -> [f32; 2] {
    if *say == Say::Nothing {
        return [0.; 2];
    }
    let word = figures_width(window, &say.word(), theme::fs(12.), FontWeight::SEMIBOLD);
    // The edge, and a pixel for the rounding of the layout.
    [2. * PAD + SIGN + GAP + word + 3., SQUARE]
}

/// The pill's coming and going, held by the bar's view.
#[derive(Default)]
pub struct Pill {
    presence: Presence,
    /// What it said last: it leaves saying that.
    last: Say,
    /// The bar was drawn before: a pill that is there from the first frame has no entrance.
    drawn: bool,
}

impl Pill {
    /// `word`: there is room for the word. None once there is nothing to show.
    pub fn draw<V: 'static>(
        &mut self,
        model: &Entity<AppModel>,
        word: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Option<AnyElement> {
        let say = model.read(cx).update_say();
        let there = say != Say::Nothing;
        if there {
            if !self.drawn {
                self.presence = Presence::shown();
            }
            self.last = say;
        }
        self.drawn = true;
        let v = self.presence.tick(there, motion::POP_IN, motion::POP_OUT, window, cx)?;
        let ready = matches!(self.last, Say::Ready(_));
        let lit = motion::fade(window, cx, "update-pill-ready", ready, motion::TOGGLE);
        let el = pill(&self.last, word, lit, p, there);
        let el = el.when(there, |d| {
            let model = model.clone();
            d.on_click(move |_, _, cx: &mut App| {
                model.update(cx, |m, cx| m.open_news(cx));
            })
        });
        Some(motion::drop(div().flex_shrink_0().child(el), v, false).into_any_element())
    }
}

/// `lit`: how far the ground has gone from quiet to the accent.
fn pill(
    say: &Say,
    word: bool,
    lit: f32,
    p: &Palette,
    live: bool,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let trouble = matches!(say, Say::Trouble(..));
    let (ink, ground, edge) = if trouble {
        fixes::badge_colors(false, p)
    } else {
        (
            theme::mix(p.k_ink, p.text, lit),
            theme::mix(p.k, p.raise_2, lit),
            theme::mix(p.k, p.line, lit),
        )
    };
    let (hover, press) = if trouble {
        (ink.opacity(0.22), ink.opacity(0.30))
    } else {
        let toward = if p.dark { gpui_kit::white() } else { gpui_kit::black() };
        (
            theme::mix(theme::mix(p.k, toward, 0.88), p.raise_3, lit),
            theme::mix(theme::mix(p.k, toward, 0.78), p.raise_3, lit),
        )
    };
    let sign: AnyElement = match say {
        Say::Coming(_, part) => ring(*part, p.line_2, p.k).into_any_element(),
        Say::Trouble(..) => theme::svg_icon_inherit_as("triangle-alert", SIGN, true).into_any_element(),
        // Down to here, then in.
        Say::Out(_) => theme::svg_icon_as("arrow-down-to-line", SIGN, p.k, false).into_any_element(),
        _ => theme::svg_icon_inherit_as("refresh-cw", SIGN, false).into_any_element(),
    };
    div()
        .named("update-pill")
        .occlude()
        .h(theme::ctl(28.))
        .rounded(theme::r(8.))
        .border_1()
        .border_color(edge)
        .bg(ground)
        .middle()
        .gap(px(GAP))
        .whitespace_nowrap()
        .text_size(theme::fs(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(theme::tnum())
        .text_color(ink)
        .map(|d| if word { d.px(px(PAD)) } else { d.w(px(SQUARE)) })
        .child(sign)
        .when(word, |d| d.child(say.word()))
        .when(live, |d| {
            d.cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(press))
                .tooltip(tip(say.hint()))
        })
}

/// How much is here, clockwise from the top.
pub fn ring(part: f32, track: Hsla, fill: Hsla) -> gpui_kit::Div {
    const THICK: f32 = 2.;
    div().flex_shrink_0().size(px(SIGN)).child(
        canvas(
            |_, _, _| {},
            move |b, (), window, _| {
                let c = b.center();
                let r = (b.size.width.as_f32() - THICK) / 2.;
                arc(c, r, 1., THICK, track, window);
                // A little shows from the start: an empty ring looks like a mark of nothing.
                arc(c, r, part.clamp(0.04, 1.), THICK, fill, window);
            },
        )
        .size_full(),
    )
}

fn arc(
    c: gpui_kit::Point<Pixels>,
    r: f32,
    part: f32,
    thick: f32,
    color: Hsla,
    window: &mut Window,
) {
    let steps = (part * 48.).ceil().max(2.) as usize;
    let at = |i: usize| {
        let a = part * std::f32::consts::TAU * i as f32 / steps as f32;
        point(c.x + px(r * a.sin()), c.y - px(r * a.cos()))
    };
    let mut path = PathBuilder::stroke(px(thick));
    path.move_to(at(0));
    for i in 1..=steps {
        path.line_to(at(i));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
