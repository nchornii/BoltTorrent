//! «Справка рядом»: the «?» of a row and its card.

use super::*;
use crate::theme::Words as _;
use super::pass::HELP;

/// A press on a row's «?» (`at`: where the mouse went down; None from the keyboard), or a
/// press beside its open card.
pub struct HelpPress {
    pub id: SharedString,
    pub at: Option<gpui_kit::Point<Pixels>>,
}

/// What a page's «?» do, from the frame.
pub type OnHelp = Rc<dyn Fn(&HelpPress, &mut Window, &mut App)>;

/// The focus handles of the «?» of the rows, one per row (Tab reaches them): made ahead by the
/// frame, which has the context to make them, and handed out as rows are drawn.
#[derive(Default)]
pub struct FocusPool {
    by_id: std::collections::HashMap<SharedString, FocusHandle>,
    spare: Vec<FocusHandle>,
}

impl FocusPool {
    /// At least `n` handles ready for rows not seen yet.
    pub fn top_up(&mut self, n: usize, mut make: impl FnMut() -> FocusHandle) {
        while self.spare.len() < n {
            self.spare.push(make());
        }
    }

    fn get(&mut self, id: &SharedString) -> Option<FocusHandle> {
        if let Some(h) = self.by_id.get(id) {
            return Some(h.clone());
        }
        let h = self.spare.pop()?;
        self.by_id.insert(id.clone(), h.clone());
        Some(h)
    }
}

/// What the «?» of the rows need while a frame is built: which card is out (`shown`: the row
/// and how far it is in, 0 → 1; `leaving`: on its way out, it takes no presses), what a press
/// on a «?» and a press beside the card do, and the focus handles.
pub struct HelpCtx {
    pub shown: Option<(SharedString, f32)>,
    pub leaving: bool,
    pub toggle: OnHelp,
    pub outside: OnHelp,
    pub focus: Rc<RefCell<FocusPool>>,
}

/// The frame about to be built: how the «?» of its rows work (None: they are drawn but do
/// nothing, as in a unit test).
pub fn help_begin(ctx: Option<HelpCtx>) {
    HELP.with(|h| *h.borrow_mut() = ctx);
}

/// `.g-q`: the «?» after a row's title. A press, or Enter / Space while it has the focus
/// (Tab reaches it), opens the card of its terms under it; a second press, Esc or a press
/// beside the card closes it.
pub(super) fn help_button(
    id: &SharedString,
    terms: Vec<Term>,
    rest: Option<String>,
    inert: bool,
    p: &Palette,
) -> AnyElement {
    let ctx = HELP.with(|h| {
        h.borrow().as_ref().map(|c| {
            let shown = c
                .shown
                .as_ref()
                .filter(|(row, _)| row == id)
                .map(|(_, v)| *v);
            let focus = c.focus.borrow_mut().get(id);
            (shown, c.leaving, c.toggle.clone(), c.outside.clone(), focus)
        })
    });
    let open = ctx
        .as_ref()
        .is_some_and(|(shown, leaving, ..)| shown.is_some() && !leaving);
    let (raise_2, text) = (p.raise_2, p.text);
    let btn_id = SharedString::from(format!("{id}-help"));
    let mut b = div()
        .named(btn_id.clone())
        .relative()
        .flex_shrink_0()
        .ml(px(6.))
        .size(px(20.))
        .rounded_full()
        .middle()
        .text_color(if open { p.text } else { p.text_3 })
        .when(open, |d| d.bg(p.raise_2))
        .child(theme::svg_icon_inherit("circle-question-mark", 16.));
    let Some((shown, leaving, toggle, outside, focus)) = ctx.filter(|_| !inert) else {
        return b.into_any_element();
    };
    if let Some(f) = &focus {
        b = b.track_focus(f);
    }
    let press = id.clone();
    b = b
        .cursor_pointer()
        .hover(move |s| s.bg(raise_2).text_color(text))
        .key_spot()
        .focus_visible(theme::key_wash)
        .on_click(move |e, window, cx| {
            cx.stop_propagation();
            let at = match e {
                ClickEvent::Mouse(m) => Some(m.down.position),
                _ => None,
            };
            toggle(
                &HelpPress {
                    id: press.clone(),
                    at,
                },
                window,
                cx,
            );
        });
    if let Some(v) = shown {
        let helps: Vec<_> = terms.iter().map(|t| help::help(*t)).collect();
        b = b.child(help_card(id, &helps, rest, v, leaving, outside, p));
    }
    b.into_any_element()
}

/// `.g-help`: the card of a row's terms under its «?»: for each term what it is, an example
/// and when to change it; then what the row's hint said beyond its first sentence. It fades in
/// dropping a few px (`POP_IN`), takes no presses on its way out, and a press beside it closes
/// it.
pub(in crate::views) fn help_card(
    id: &SharedString,
    helps: &[help::Help],
    rest: Option<String>,
    v: f32,
    leaving: bool,
    outside: OnHelp,
    p: &Palette,
) -> AnyElement {
    let fs = |x: f32| theme::fs(x);
    let para = |label: Option<&str>, text: &str, color: Hsla| -> AnyElement {
        let text = help::nb(text);
        let el = div()
            .mt(px(5.))
            .text_size(fs(12.))
            .line_height(fs(17.))
            .text_color(color);
        match label {
            Some(l) => {
                let l = help::nb(l);
                let full = format!("{l} {text}");
                el.child(StyledText::new(full).with_highlights([(
                    0..l.len(),
                    HighlightStyle {
                        color: Some(p.text),
                        font_weight: Some(FontWeight::MEDIUM),
                        ..Default::default()
                    },
                )]))
                .into_any_element()
            }
            None => el.child(text).into_any_element(),
        }
    };
    let mut card = div()
        .id(SharedString::from(format!("{id}-help-card")))
        .debug_selector(|| "set-help-card".to_owned())
        // Not what the line it hangs from says of its own text (a fact's label never wraps).
        .whitespace_normal()
        .font_weight(FontWeight::NORMAL)
        .w(px(300. * text_scale()))
        .col()
        .px(px(14.))
        .pt(px(10.))
        .pb(px(12.))
        .bg(p.menu)
        .border_1()
        .border_color(p.line_2)
        .rounded(theme::r(10.))
        .shadow(p.shadow_sm())
        .cursor_default()
        .block_mouse_except_scroll()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            // A press inside keeps the card (and the focus on its «?»).
            window.prevent_default();
            cx.stop_propagation();
        });
    if !leaving {
        let row = id.clone();
        card = card.on_mouse_down_out(move |e, window, cx| {
            outside(
                &HelpPress {
                    id: row.clone(),
                    at: Some(e.position),
                },
                window,
                cx,
            );
        });
    }
    for (i, h) in helps.iter().enumerate() {
        card = card
            .child(
                div()
                    .when(i > 0, |d| d.mt(px(10.)))
                    .text_size(fs(12.5))
                    .line_height(fs(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(help::nb(h.title)),
            )
            .child(para(None, h.what, p.text_2))
            .when_some(h.example, |d, x| {
                d.child(para(Some(L("For example:", "Например:")), x, p.text_2))
            })
            .when_some(h.when, |d, x| {
                d.child(para(Some(L("When to change:", "Когда менять:")), x, p.text_2))
            });
    }
    if let Some(r) = rest {
        card = card.child(
            div()
                .mt(px(10.))
                .pt(px(8.))
                .border_t_1()
                .border_color(p.line)
                .child(para(None, &r, p.text_3)),
        );
    }
    // Under the «?», or above it when the window has no room below (never over it: a second
    // press on the «?» must reach it).
    let q = Bounds::new(gpui_kit::point(px(0.), px(0.)), gpui_kit::size(px(20.), px(20.)));
    let list = anchored()
        .position_mode(gpui_kit::AnchoredPositionMode::Local)
        .attach(q, Anchor::BottomLeft)
        .anchor(Anchor::TopLeft)
        .offset(gpui_kit::point(px(-8.), px(4.)))
        .snap_to_window_with_margin(px(8.))
        .child(div().child(motion::drop(card, v, false)));
    div()
        .absolute()
        .top_0()
        .left_0()
        .size(px(20.))
        .child(deferred(list).with_priority(3))
        .into_any_element()
}
