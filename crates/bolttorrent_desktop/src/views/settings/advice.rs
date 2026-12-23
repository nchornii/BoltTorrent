//! What a state of a page means for the person and what to do about it: a line or two under the
//! row's title with the button that does it. A page puts them in `Row::below` (`advices`). A state
//! that only says what is wrong («порт занят») is not finished until it is one of these.

use gpui_kit::{
    Div, ParentElement as _, SharedString, Stateful, Styled as _, div, prelude::FluentBuilder as _,
    px,
};

use super::ui;
use crate::theme::Words as _;
use crate::theme::{self, Palette};

/// How loud it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Good to know: nothing is wrong.
    Calm,
    /// Something does not work as it should, or is not safe.
    Warn,
}

pub struct Advice {
    tone: Tone,
    text: SharedString,
    acts: Vec<Stateful<Div>>,
}

impl Advice {
    pub fn calm(text: impl Into<SharedString>) -> Self {
        Advice { tone: Tone::Calm, text: text.into(), acts: Vec::new() }
    }

    pub fn warn(text: impl Into<SharedString>) -> Self {
        Advice { tone: Tone::Warn, text: text.into(), acts: Vec::new() }
    }

    /// The button that does what the words advise (`ui::button`, its click attached).
    pub fn act(mut self, button: Stateful<Div>) -> Self {
        self.acts.push(button);
        self
    }

    fn draw(self, p: &Palette) -> Div {
        let (icon, tint) = match self.tone {
            Tone::Calm => ("info", p.text_3),
            Tone::Warn => ("triangle-alert", ui::warn_color(p)),
        };
        let ink = if self.tone == Tone::Warn { tint } else { p.text_2 };
        div()
            .flex()
            .items_start()
            .gap(px(8.))
            // As high as a line of the text, so the two stand on one line.
            .child(
                div()
                    .flex_shrink_0()
                    .h(theme::fs(18.))
                    .flex()
                    .items_center()
                    .child(theme::svg_icon(icon, 16., tint)),
            )
            .child(
                div()
                    .rest()
                    .max_w(ui::hint_width())
                    .col()
                    .child(
                        div()
                            .text(12.5, 18.)
                            .text_color(ink)
                            .child(ui::said(&self.text)),
                    )
                    .when(!self.acts.is_empty(), |d| {
                        d.child(div().mt(px(8.)).flex().flex_wrap().gap(px(8.)).children(self.acts))
                    }),
            )
    }
}

/// The advices of a row, one under another; none when there are none.
pub fn advices(list: Vec<Advice>, p: &Palette) -> Option<Div> {
    (!list.is_empty()).then(|| {
        div().col().gap(px(10.)).children(list.into_iter().map(|a| a.draw(p)))
    })
}
