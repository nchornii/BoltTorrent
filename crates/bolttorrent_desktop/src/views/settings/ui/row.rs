//! A row: one setting, its title, hint and control.

use super::*;
use crate::theme::Words as _;
use super::pass::{FLASH, PASS};

/// One setting: a row of a group's card. See the module's documentation.
pub struct Row {
    pub(super) id: SharedString,
    pub(super) title: SharedString,
    pub(super) hint: Option<SharedString>,
    error: Option<SharedString>,
    warn: Option<SharedString>,
    control: Option<AnyElement>,
    pub(super) lead: Option<AnyElement>,
    below: Option<AnyElement>,
    pub(super) sub: Option<bool>,
    wide: bool,
    mono: bool,
    link: bool,
    pub(super) on_click: Option<OnClick>,
    pub(super) reset: Option<Reset>,
    pub(super) keywords: &'static str,
    label_focus: Option<FocusHandle>,
    /// First and last in its card: its shade on hover takes the card's round corners.
    pub(super) ends: (bool, bool),
    slim: bool,
    /// The terms its «?» explains (none: no «?»).
    pub(super) help: Vec<Term>,
}

/// What «Вернуть как было» of a row runs (kept so «Изменено вами» can run it too).
pub type Reset = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

impl FluentBuilder for Row {}

impl Row {
    /// `id`: unique in the window (`set-…`); `title`: what the setting is.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Row {
            id: id.into(),
            title: title.into(),
            hint: None,
            error: None,
            warn: None,
            control: None,
            lead: None,
            below: None,
            sub: None,
            wide: false,
            mono: false,
            link: false,
            on_click: None,
            reset: None,
            keywords: "",
            label_focus: None,
            ends: (false, false),
            slim: false,
            help: Vec::new(),
        }
    }

    /// The row's id (`set-…`).
    pub fn id(&self) -> &SharedString {
        &self.id
    }

    /// What the setting is called.
    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// What «Вернуть как было» runs, while the value is not the default.
    pub fn reset(&self) -> Option<Reset> {
        self.reset.clone()
    }

    /// A «?» after the title that explains `term` in plain words (call again for a second
    /// term). The row then shows the first sentence of its hint; the rest closes the card.
    pub fn help(mut self, term: Term) -> Self {
        self.help.push(term);
        self
    }

    /// A row of a list that is only read (a shortcut and its keys): as low as a line of a table.
    pub fn slim(mut self) -> Self {
        self.slim = true;
        self
    }

    /// The row is the first (`top`) or the last (`bottom`) of its card. [`Group`] says it; a
    /// row drawn alone into a card of its own says `ends(true, true)`.
    pub fn ends(mut self, top: bool, bottom: bool) -> Self {
        self.ends = (top, bottom);
        self
    }

    /// The quiet line under the title: what it does, what empty means. Only what the title does
    /// not already say; an empty one is none.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        let hint = hint.into();
        self.hint = (!hint.is_empty()).then(|| said(&hint));
        self
    }

    /// What is wrong with the typed value: in red, instead of the hint (None: the hint).
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(|e| said(&e.into()));
        self
    }

    /// Something to watch out for in the current state (a VPN that Intake goes through, a port
    /// no one reaches): in amber, instead of the hint (None: the hint). An error wins over it.
    /// Search still looks in the hint.
    pub fn warn(mut self, warn: Option<impl Into<SharedString>>) -> Self {
        self.warn = warn.map(|w| said(&w.into()));
        self
    }

    /// The control on the right (under the text in a wide row).
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// Something before the title: the square tick box of a list item, an icon.
    pub fn lead(mut self, lead: impl IntoElement) -> Self {
        self.lead = Some(lead.into_any_element());
        self
    }

    /// Something under the title and hint, in the text's column: a line of options.
    pub fn below(mut self, below: impl IntoElement) -> Self {
        self.below = Some(below.into_any_element());
        self
    }

    /// [`Row::below`] with nothing when there is nothing to say (`advice::advices`).
    pub fn below_all(mut self, below: Option<impl IntoElement>) -> Self {
        self.below = below.map(IntoElement::into_any_element).or(self.below);
        self
    }

    /// A dependent row: indented 40 px with a ⌐ connector; dimmed and inert while `parent_on`
    /// is false. Put it right after its parent in the group.
    pub fn sub(mut self, parent_on: bool) -> Self {
        self.sub = Some(parent_on);
        self
    }

    /// The control under the text, the whole width (lists, text areas, grids, long choices).
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// The title in the mono font (a path, an address).
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// A row that leads somewhere (a search result of a page without rows): a hover shade.
    pub fn link(mut self) -> Self {
        self.link = true;
        self
    }

    /// The whole row is a button (a switch row, a list item, a link).
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    /// `changed`: the value differs from its REAL default. The row then shows a dot after its
    /// title and «Вернуть как было», which runs `reset` (it saves the default).
    pub fn changed(
        mut self,
        changed: bool,
        reset: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.reset = changed.then(|| Rc::new(reset) as Reset);
        self
    }

    /// The row of a switch or a tick: a press turns it round, and while it `is` not as installed
    /// (`default`), «Вернуть как было» puts it back. `save` finds the setting, gives it to what it is
    /// handed and saves it: `|this, cx, to| this.save_adding(cx, |a| to(&mut a.start_paused))`.
    pub fn flips<V: 'static>(
        self,
        is: bool,
        default: bool,
        cx: &Context<V>,
        save: impl Fn(&mut V, &mut Context<V>, &dyn Fn(&mut bool)) + Clone + 'static,
    ) -> Self {
        let back = save.clone();
        self.on_click(cx.listener(move |this, _, _, cx| save(this, cx, &|on| *on = !*on)))
            .changed(is != default, cx.listener(move |this, _, _, cx| back(this, cx, &|on| *on = default)))
    }

    /// More words the settings search finds this row by (it always looks in the title and
    /// the hint).
    pub fn keywords(mut self, words: &'static str) -> Self {
        self.keywords = words;
        self
    }

    /// A press on the title or the hint puts the caret in this box (`<label for>`).
    pub fn focus_on_label(mut self, focus: FocusHandle) -> Self {
        self.label_focus = Some(focus);
        self
    }

    /// The row as the card shows it (`.g-row`).
    pub fn draw(self, p: &Palette) -> AnyElement {
        let (ask, mode) = pass_ask();
        // The row a link or the search asked for says where it is.
        let jumped = PASS.with(|f| {
            f.borrow()
                .as_ref()
                .filter(|f| f.mode == Mode::Page)
                .and_then(|f| f.jump.as_ref())
                .filter(|(id, _)| *id == self.id)
                .map(|(_, at)| at.clone())
        });
        let lit = FLASH.with(|f| {
            f.borrow()
                .as_ref()
                .filter(|(id, _)| *id == self.id)
                .map(|(_, v)| *v)
        });
        let Row {
            id,
            title,
            hint,
            error,
            warn,
            control,
            lead,
            below,
            sub,
            wide,
            mono,
            link,
            on_click,
            reset,
            keywords: _,
            label_focus,
            ends,
            slim,
            help,
        } = self;
        let indent = sub.is_some();
        let inert = sub == Some(false);
        let changed = reset.is_some();
        // A row with a «?» shows the first sentence of its hint; the card says the rest.
        let (hint, rest) = match hint {
            Some(h) if !help.is_empty() => {
                let (first, rest) = help::split_first(&h);
                (Some(SharedString::from(first)), rest)
            }
            h => (h, None),
        };
        let help_btn = (!help.is_empty()).then(|| help_button(&id, help, rest, inert, p));
        let group = SharedString::from(format!("{id}-g"));
        let mark = p.k.opacity(if p.dark { 0.30 } else { 0.24 });
        let marked = |t: SharedString| -> AnyElement {
            let style = HighlightStyle { background_color: Some(mark), ..Default::default() };
            let at: Vec<_> = ask.marks(&t).into_iter().map(|r| (r, style)).collect();
            if at.is_empty() { t.into_any_element() } else { StyledText::new(t).with_highlights(at).into_any_element() }
        };

        // «Вернуть как было», quiet and only under the pointer, follows the title and the dot it
        // answers: at the control it would keep an empty place beside every changed one. In
        // «Изменено вами» it is a button before the control, in view on every row.
        let listed = mode == Mode::Changed;
        let reset_btn = reset.filter(|_| !inert).map(|f| {
            let reset_id = SharedString::from(format!("{id}-reset"));
            let btn = if listed {
                button(reset_id, Some("undo-2"), L("Reset", "Вернуть"), p)
            } else {
                x_btn(reset_id, "undo-2", L("Reset to default", "Вернуть как было"), p)
                    // No higher than the title's line.
                    .my(px(-5.))
                    .ml(px(4.))
                    .opacity(0.)
                    .group_hover(group.clone(), |s| s.opacity(1.))
                    .focus(|s| s.opacity(1.))
            };
            btn.on_click(move |e, window, cx| {
                cx.stop_propagation();
                f(e, window, cx)
            })
            .into_any_element()
        });
        let (in_title, reset_btn) = if listed { (None, reset_btn) } else { (reset_btn, None) };

        let size = if indent { 13.5 } else { 14. };
        let title_line = div()
            .flex()
            .items_center()
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .text(size, size + 6.)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if inert { p.text_3 } else { p.text })
                    .when(mono, |d| {
                        d.font_family(theme::font_mono())
                            .text_size(theme::fs(12.5))
                    })
                    .child(marked(title.clone())),
            )
            .when(changed, |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .ml(px(7.))
                        .size(px(6.))
                        .rounded_full()
                        .bg(p.k),
                )
            })
            .children(help_btn)
            .children(in_title);
        let line = match (error, warn, hint) {
            (Some(e), _, _) => Some(
                div()
                    .debug_selector(|| format!("{id}-error"))
                    .text_color(p.red)
                    .child(e),
            ),
            (None, Some(w), _) => Some(
                div()
                    .debug_selector(|| format!("{id}-warn"))
                    .text_color(warn_color(p))
                    .child(w),
            ),
            (None, None, Some(h)) => {
                let quiet = if inert { p.text_3 } else { p.text_2 };
                Some(div().text_color(quiet).child(marked(h)))
            }
            _ => None,
        }
        .map(|d| {
            d.mt(px(3.))
                .max_w(hint_width())
                .text(12.5, 18.)
        });

        // The text takes the room the control leaves, and never less than about 220 px: a
        // control that would leave less (a long choice, a folder in a narrow window) goes
        // under the text instead.
        let basis = px(220. * text_scale());
        let column = |d: Div| -> Div {
            if wide {
                d.rest()
            } else {
                d.flex_grow_1().flex_shrink_1().flex_basis(basis).min_w_0()
            }
        };
        let mut text = div()
            .col()
            .child(title_line)
            .children(line)
            .when_some(below, |d, b| {
                d.child(div().mt(px(8.)).when(inert, |d| d.opacity(0.5)).child(b))
            });
        if let Some(f) = label_focus.filter(|_| !inert) {
            text = text.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // A press on the «?» after the title keeps the focus on the «?».
                if window.default_prevented() {
                    return;
                }
                cx.stop_propagation();
                window.focus(&f, cx);
            });
        }
        let text = match lead {
            Some(l) => column(
                div()
                    .row(12.)
                    .child(div().flex_shrink_0().when(inert, |d| d.opacity(0.5)).child(l))
                    .child(text.rest()),
            ),
            None => column(text),
        };

        let cover = |d: Div| -> Div { if inert { d.opacity(0.5) } else { d } };

        let raise_2 = p.raise_2;
        let mut row = div()
            .named(id.clone())
            .group(group)
            .relative()
            .w_full()
            .flex()
            .min_h(px(if slim {
                40.
            } else if indent {
                54.
            } else {
                60.
            }))
            .py(px(if slim { 7. } else { 14. }))
            .pr(px(ROW_X))
            .pl(px(if indent { ROW_X + 24. } else { ROW_X }))
            .when(ends.0, |d| d.rounded_t(theme::r_in(12., 1.)))
            .when(ends.1, |d| d.rounded_b(theme::r_in(12., 1.)))
            // Brought into view by «Часто нужно»: a soft wash of the tab colour that fades.
            .when_some(lit.filter(|v| *v > 0.001), |d, v| {
                d.child(
                    div()
                        .cover()
                        .when(ends.0, |d| d.rounded_t(theme::r_in(12., 1.)))
                        .when(ends.1, |d| d.rounded_b(theme::r_in(12., 1.)))
                        .bg(theme::mix(p.k, p.raise, if p.dark { 0.16 } else { 0.14 }).opacity(v)),
                )
            })
            .when(indent, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(ROW_X + 6.))
                        .top_0()
                        .h(gpui_kit::relative(0.5))
                        .w(px(10.))
                        .border_l(px(1.5))
                        .border_b(px(1.5))
                        .border_color(p.line_2)
                        .rounded_bl(theme::r(6.)),
                )
            });
        if !inert {
            let t = title.clone();
            let by_key = title.clone();
            row = row
                .on_mouse_down(MouseButton::Left, move |_, _, _| touch(t.clone()))
                .capture_key_down(move |e, _, _| {
                    if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                        touch(by_key.clone())
                    }
                });
            if let Some(f) = on_click {
                row = row.cursor_pointer().key_stop().on_click(f);
            }
            if link {
                row = row.hover(move |s| s.bg(raise_2));
            }
        }
        if wide {
            row = row
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_start()
                        .gap(px(18.))
                        .child(text)
                        .children(reset_btn),
                )
                .children(control.map(|c| cover(div().relative().w_full().child(c))));
        } else {
            // «Вернуть» comes before the control, so the controls of a card stay in one line at
            // its right edge.
            let controls = (control.is_some() || reset_btn.is_some()).then(|| {
                div()
                    .flex_shrink_0()
                    .row(8.)
                    .children(reset_btn)
                    .children(control.map(|c| cover(div().relative().child(c))))
            });
            row = row
                .flex_wrap()
                .items_center()
                .gap_x(px(24.))
                .gap_y(px(12.))
                .child(text)
                .children(controls);
        }
        // A dependent row whose switch is off takes no press at all (the wheel still scrolls
        // the page over it).
        if inert {
            row = row.child(
                div()
                    .id(SharedString::from(format!("{id}-inert")))
                    .cover()
                    .block_mouse_except_scroll(),
            );
        }
        if let Some(at) = jumped {
            row = row.child(
                canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {})
                    .cover(),
            );
        }
        row.into_any_element()
    }
}

/// For a block a page draws without a [`Row`] (Appearance's look tiles) under the id its row
/// has in a search pass: when a «Часто нужно» link asked for `id`, a layer that says where the
/// block is (so the page scrolls to it), and the flash around it. Put it before the block.
pub fn jump_anchor(id: &str, p: &Palette) -> Option<AnyElement> {
    let at = PASS.with(|f| {
        f.borrow()
            .as_ref()
            .filter(|f| f.mode == Mode::Page)
            .and_then(|f| f.jump.as_ref())
            .filter(|(j, _)| j.as_ref() == id)
            .map(|(_, at)| at.clone())
    });
    let lit = FLASH.with(|f| {
        f.borrow()
            .as_ref()
            .filter(|(j, _)| j.as_ref() == id)
            .map(|(_, v)| *v)
    });
    if at.is_none() && lit.is_none() {
        return None;
    }
    let tint = theme::mix(p.k, p.raise, if p.dark { 0.16 } else { 0.14 });
    // Put first, under the block: the wash shows as a halo 6 px around it and between its parts.
    Some(
        div()
            .absolute()
            .top(px(-6.))
            .left(px(-6.))
            .right(px(-6.))
            .bottom(px(-6.))
            .when_some(lit.filter(|v| *v > 0.001), |d, v| {
                d.rounded(theme::r(14.)).bg(tint.opacity(v))
            })
            .when_some(at, |d, at| {
                d.child(
                    canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {})
                        .cover(),
                )
            })
            .into_any_element(),
    )
}

/// A hint, and after it what it says of Air (`more`) while that is on: a window without Air
/// does not mention it.
pub fn and_air(air: bool, hint: &str, more: &str) -> String {
    if !air {
        return hint.to_owned();
    }
    if hint.is_empty() {
        return more.to_owned();
    }
    let ended = hint.ends_with(['.', '!', '?', '。', '！', '？']);
    let stop = crate::i18n::stop();
    let between = if ended { stop.trim_start_matches(crate::i18n::STOPS) } else { stop };
    format!("{hint}{between}{more}")
}

/// An on/off setting: the switch on the right, the whole row is the button (attach
/// `.on_click`).
pub fn switch_row(
    id: impl Into<SharedString>,
    on: bool,
    title: impl Into<SharedString>,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Row {
    let id: SharedString = id.into();
    Row::new(id.clone(), title).control(switch_at(id, on, p, window, cx))
}

/// An item of a list (which notifications, which columns): a square tick box before the title,
/// the whole row is the button (attach `.on_click`).
pub fn check_row(
    id: impl Into<SharedString>,
    on: bool,
    title: impl Into<SharedString>,
    p: &Palette,
) -> Row {
    Row::new(id, title).lead(check_square(on, p))
}
