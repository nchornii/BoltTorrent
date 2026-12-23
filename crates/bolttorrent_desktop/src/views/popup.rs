//! A menu at a point, for the windows that lie over the main one: Search's results, RSS's articles,
//! feeds and rules. It looks and is walked as the list's own menu (its keys are bound in
//! `list::bind_keys` for `list::MENU`): ↑ ↓, Enter or Space, Esc.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    Anchor, AnyElement, App, Context, FocusHandle, InteractiveElement as _, IntoElement as _,
    MouseDownEvent, ParentElement as _, Pixels, Point, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
    prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    theme::{self, Palette},
    views::{
        dialogs::press_shade,
        list::{MENU, MenuClose, MenuNext, MenuPick, MenuPrev},
    },
};

/// Where an open menu is, and its line in light.
pub struct Popup {
    at: Point<Pixels>,
    hi: Option<usize>,
    focus: FocusHandle,
    focused: Cell<bool>,
    /// What had the focus, and gets it back.
    back: Option<FocusHandle>,
}

type Run<V> = Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

/// A line of a menu; None in a list of them is a rule between groups.
pub struct Item<V> {
    id: SharedString,
    glyph: Option<char>,
    label: SharedString,
    /// The keys that do the same.
    keys: Option<&'static str>,
    danger: bool,
    off: bool,
    run: Run<V>,
}

/// A line «`label`» with the icon `glyph`, drawn as `id`.
pub fn item<V: 'static>(
    id: impl Into<SharedString>,
    glyph: char,
    label: impl Into<SharedString>,
    run: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Item<V> {
    Item {
        id: id.into(),
        glyph: Some(glyph),
        label: label.into(),
        keys: None,
        danger: false,
        off: false,
        run: Rc::new(run),
    }
}

impl<V> Item<V> {
    pub fn keys(self, k: &'static str) -> Self {
        Self { keys: Some(k), ..self }
    }

    pub fn danger(self) -> Self {
        Self { danger: true, ..self }
    }

    pub fn off(self, off: bool) -> Self {
        Self { off, ..self }
    }
}

impl Popup {
    /// A menu at `at`. From the keyboard its first line is in light at once.
    pub fn new(at: Point<Pixels>, by_key: bool, window: &Window, cx: &App) -> Self {
        Self {
            at,
            hi: by_key.then_some(0),
            focus: cx.focus_handle(),
            focused: Cell::new(false),
            back: window.focused(cx),
        }
    }
}

/// Closes the menu `of` a view and gives the focus back; false when none was open.
pub fn close<V: 'static>(
    of: impl Fn(&mut V) -> &mut Option<Popup>,
    this: &mut V,
    window: &mut Window,
    cx: &mut Context<V>,
) -> bool {
    let Some(p) = of(this).take() else {
        return false;
    };
    if p.focus.contains_focused(window, cx)
        && let Some(back) = p.back
    {
        window.focus(&back, cx);
    }
    cx.notify();
    true
}

/// The open menu of a view over everything, with its lines as they are now. `of`: where the view
/// keeps it.
pub fn layer<V: 'static>(
    popup: Option<&Popup>,
    lines: Vec<Option<Item<V>>>,
    of: impl Fn(&mut V) -> &mut Option<Popup> + Copy + 'static,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    let popup = popup?;
    if !popup.focused.replace(true) {
        let f = popup.focus.clone();
        cx.defer_in(window, move |_, window, cx| window.focus(&f, cx));
    }
    // The lines that can be stood on, and what each does.
    let runs: Rc<Vec<Option<Run<V>>>> = Rc::new(
        lines
            .iter()
            .map(|l| l.as_ref().filter(|i| !i.off).map(|i| i.run.clone()))
            .collect(),
    );
    let step = |down: bool| {
        let runs = runs.clone();
        move |this: &mut V, cx: &mut Context<V>| {
            let Some(m) = of(this).as_mut() else { return };
            let on: Vec<usize> = (0..runs.len()).filter(|i| runs[*i].is_some()).collect();
            let now = m.hi.and_then(|h| on.iter().position(|i| *i == h));
            let n = on.len().max(1);
            let to = match (now, down) {
                (None, true) => 0,
                (None, false) => n - 1,
                (Some(i), true) => (i + 1) % n,
                (Some(i), false) => (i + n - 1) % n,
            };
            m.hi = on.get(to).copied();
            cx.notify();
        }
    };
    let (up, down) = (step(false), step(true));
    let picked = runs.clone();
    let mut card = div()
        .named("popup")
        .track_focus(&popup.focus)
        .key_context(MENU)
        .on_action(cx.listener(move |this, _: &MenuPrev, _, cx| up(this, cx)))
        .on_action(cx.listener(move |this, _: &MenuNext, _, cx| down(this, cx)))
        .on_action(cx.listener(move |this, _: &MenuPick, window, cx| {
            let hi = of(this).as_ref().and_then(|m| m.hi);
            if let Some(run) = hi.and_then(|i| picked.get(i).cloned().flatten()) {
                close(of, this, window, cx);
                run(this, window, cx);
            }
        }))
        .on_action(cx.listener(move |this, _: &MenuClose, window, cx| {
            close(of, this, window, cx);
        }))
        .on_mouse_down_out(cx.listener(move |this, _: &MouseDownEvent, window, cx| {
            close(of, this, window, cx);
        }))
        .occlude()
        .min_w(px(200.))
        .col()
        .p(px(4.))
        .bg(p.menu)
        .border_1()
        .border_color(p.line_2)
        .rounded(theme::r(8.))
        .shadow(p.shadow_sm())
        .text(13., 18.);
    for (i, line) in lines.into_iter().enumerate() {
        let Some(it) = line else {
            card = card.child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(p.line));
            continue;
        };
        let (fg, ic) = if it.danger { (p.red, p.red) } else { (p.text, p.text_2) };
        let (hover, press) = (p.raise_2, press_shade(p.menu, p.raise_2, p));
        let (id, run) = (it.id.clone(), it.run);
        card = card.child(
            div()
                .named(id.clone())
                .w_full()
                .row(10.)
                .px(px(10.))
                .min_h(theme::menu_line(p))
                .rounded(theme::r(5.))
                .text_color(fg)
                .when(popup.hi == Some(i), |d| d.bg(hover))
                .map(|d| match it.off {
                    true => d.opacity(0.4),
                    false => d
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .active(move |s| s.bg(press))
                        .on_mouse_move(cx.listener(move |this, _, _, cx| {
                            if let Some(m) = of(this).as_mut().filter(|m| m.hi != Some(i)) {
                                m.hi = Some(i);
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            close(of, this, window, cx);
                            run(this, window, cx);
                        })),
                })
                .child(
                    div()
                        .w(px(16.))
                        .flex_shrink_0()
                        .text_color(ic)
                        .when_some(it.glyph, |d, g| d.child(theme::icon_inherit_as(g, 16., false))),
                )
                .child(div().flex_1().whitespace_nowrap().child(it.label))
                .when_some(it.keys, |d, k| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_size(theme::fs(11.))
                            .text_color(p.text_3)
                            .child(crate::keys::shown(k)),
                    )
                }),
        );
    }
    let menu = anchored()
        .anchor(Anchor::TopLeft)
        .position(popup.at)
        .snap_to_window_with_margin(px(8.))
        .child(card);
    Some(deferred(menu).with_priority(4).into_any_element())
}
