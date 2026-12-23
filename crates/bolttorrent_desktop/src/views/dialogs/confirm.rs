//! A question before something is done (`AppModel::win.confirm`): quitting with torrents
//! active, checking files again. Esc, the smoke and Cancel leave it unanswered.

use std::rc::Rc;

use gpui_kit::{
    Context, Entity, IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use crate::{
    i18n::L,
    model::AppModel,
    theme,
    views::{
        dialogs::{Btn, DialogFocus, Frame, OnClose, Shown, Size, btn, dialog, question},
        session_ctl::Confirm,
    },
};

pub struct ConfirmView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<Asked>,
}

/// What is drawn of a question: its title, whom it is about, the text, the answer, whether that
/// destroys something, and the second answer.
type Asked = (String, Option<String>, String, String, bool, Option<String>);

impl ConfirmView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.win.confirm = None;
            cx.notify();
        });
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        self.go(false, cx);
    }

    /// Runs the answer: `ok`, or the second one.
    fn go(&mut self, second: bool, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            let Some(Confirm { run, other, .. }) = m.win.confirm.take() else {
                return;
            };
            cx.notify();
            match other.filter(|_| second) {
                Some((_, other)) => other(m, cx),
                None => run(m, cx),
            }
        });
    }
}

impl Render for ConfirmView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let now = self
            .model
            .read(cx)
            .win
            .confirm
            .as_ref()
            .map(|c| {
                let other = c.other.as_ref().map(|(label, _)| label.clone());
                (c.title.clone(), c.about.clone(), c.text.clone(), c.ok.clone(), c.danger, other)
            });
        self.focus.sync(now.is_some(), window, cx);
        let Some(((title, about, text, ok, danger, other), at)) = self.shown.tick(now, window, cx) else {
            return div().into_any_element();
        };
        let mut footer = vec![
            btn(
                "confirm-cancel",
                Btn::Ghost,
                Size::Md,
                None,
                L("Cancel", "Отмена"),
                false,
                &p,
            )
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element(),
            btn(
                "confirm-ok",
                if danger { Btn::Danger } else { Btn::Solid },
                Size::Md,
                None,
                ok,
                false,
                &p,
            )
            .on_click(cx.listener(|this, _, _, cx| this.answer(cx)))
            .into_any_element(),
        ];
        if let Some(label) = other {
            let second = btn("confirm-other", Btn::Ghost, Size::Md, None, label, false, &p)
                .on_click(cx.listener(|this, _, _, cx| this.go(true, cx)))
                .into_any_element();
            footer.insert(1, second);
        }
        let frame = Frame {
            id: "confirm",
            width: super::QUESTION_W,
            title: title.into(),
            sub: about.map(Into::into),
            body: div()
                .pb(gpui_kit::px(8.))
                .text_color(p.text_2)
                .child(text)
                .into_any_element(),
            footer: Some(footer),
            at,
            body_scrolls: false,
        };
        let close: OnClose<Self> = Rc::new(|this, window, cx| this.close(window, cx));
        if danger {
            // As in `remove`: what cannot be taken back takes a press of its button, with the
            // pointer or after Tab went to it, never an Enter that was meant for something else.
            return dialog(frame, &self.focus.handle, &p, window, cx, close);
        }
        let ok: OnClose<Self> = Rc::new(|this, _, cx| this.answer(cx));
        question(frame, &self.focus.handle, &p, window, cx, close, ok)
    }
}
