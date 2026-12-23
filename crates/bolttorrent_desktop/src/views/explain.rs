//! The «?» beside a word of the window people may not know (seeds, peers, ratio, availability,
//! pieces): the same button and card as Settings' «Справка рядом», for views that are not a
//! page of rows (round 13). It keeps its own state, so a view only puts it after the word:
//!
//! ```ignore
//! div().child("Доступность").child(Explain::new("pn-avail", &[Term::Availability], p))
//! ```
//!
//! A press, or Enter / Space while it has the focus, opens the card; a second press, Esc or a
//! press beside the card closes it.

use crate::theme::{KeyStop as _, Words as _};
use std::rc::Rc;

use gpui_kit::{
    App, ClickEvent, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Pixels, Point, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, px,
};

use crate::{
    motion,
    theme::{self, Palette},
};

pub use super::settings::help::Term;
use super::settings::{help, ui};

/// Whether the card is out, and the press beside it that closed it last (when that press was
/// on the «?» itself, its click must not open the card again).
#[derive(Default)]
struct State {
    open: bool,
    closed_at: Option<Point<Pixels>>,
}

#[derive(IntoElement)]
pub struct Explain {
    id: SharedString,
    terms: Vec<Term>,
    note: Option<String>,
    p: Palette,
}

impl Explain {
    /// `id` is unique in its view.
    pub fn new(id: &'static str, terms: &[Term], p: &Palette) -> Self {
        Explain {
            id: id.into(),
            terms: terms.to_vec(),
            note: None,
            p: *p,
        }
    }

    /// What the card says last: how to read the figures of this very place.
    pub fn note(mut self, text: &str) -> Self {
        self.note = Some(text.to_owned());
        self
    }
}

impl RenderOnce for Explain {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Explain { id, terms, note, p } = self;
        let state = window.use_keyed_state(
            SharedString::from(format!("{id}-help-state")),
            cx,
            |_, _| State::default(),
        );
        let open = state.read(cx).open;
        let v = motion::presence(
            window,
            cx,
            SharedString::from(format!("{id}-help-pop")),
            open,
            motion::POP_IN,
            motion::POP_OUT,
        );
        let btn = SharedString::from(format!("{id}-help"));
        let (hover_bg, hover_fg) = (p.raise_2, p.text);
        let (toggle, esc, esc_key, outside) =
            (state.clone(), state.clone(), state.clone(), state.clone());
        div()
            .named(btn.clone())
            .relative()
            .flex_shrink_0()
            .size(px(20.))
            // Taller than a line of facts: it takes no room of its own in the line's height.
            .my(px(-3.))
            .rounded_full()
            .middle()
            .text_color(if open { p.text } else { p.text_3 })
            .when(open, |d| d.bg(p.raise_2))
            .cursor_pointer()
            .tab_index(0)
            .key_spot()
            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            .focus_visible(theme::key_wash)
            .child(theme::svg_icon_inherit("circle-question-mark", 16.))
            .on_click(move |e, _, cx| {
                cx.stop_propagation();
                let at = match e {
                    ClickEvent::Mouse(m) => Some(m.down.position),
                    _ => None,
                };
                toggle.update(cx, |s, cx| {
                    let closed_now = at.is_some() && s.closed_at == at;
                    s.closed_at = None;
                    if !closed_now {
                        s.open = !s.open;
                    }
                    cx.notify();
                });
            })
            // Esc closes the card before it closes anything behind it. A window of its own has
            // no CloseTop: there the key itself comes.
            .when(open, |d| {
                d.on_action(move |_: &crate::app::CloseTop, _, cx| close(&esc, None, cx))
                    .on_key_down(move |e: &KeyDownEvent, _, cx| {
                        if e.keystroke.key == "escape" {
                            cx.stop_propagation();
                            close(&esc_key, None, cx);
                        }
                    })
            })
            .children(v.map(|v| {
                let helps: Vec<_> = terms.iter().map(|t| help::in_window(*t)).collect();
                ui::help_card(
                    &id,
                    &helps,
                    note,
                    v,
                    !open,
                    Rc::new(move |e: &ui::HelpPress, _, cx| close(&outside, e.at, cx)),
                    &p,
                )
            }))
    }
}

fn close(state: &gpui_kit::Entity<State>, at: Option<Point<Pixels>>, cx: &mut App) {
    state.update(cx, |s, cx| {
        s.open = false;
        s.closed_at = at;
        cx.notify();
    });
}
