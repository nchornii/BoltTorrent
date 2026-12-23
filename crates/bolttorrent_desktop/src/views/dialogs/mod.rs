//! The dialogs of the window: add (gate), create, remove, add peers and the log. Each is a view
//! that draws nothing while closed; the model's fields say which is open (`gate`, `create_open`,
//! `removing`, `add_peers_for`, `logs_open`). Settings, RSS and search have modules of their own.
//!
//! What they share is here, drawn the way Dialog.tsx, ui.tsx and app.css draw it: the frame
//! (`.smoke` + `.dlg`: header with title, sub and close button, content, footer), `.btn`,
//! `.chk`, `.select`, `.input`, `.spin`, `.g-folder`, `.g-err`, `.cs` and `.field-err`.

pub mod add_peers;
pub mod confirm;
pub mod create;
pub mod edit;
pub mod enter;
pub mod gate;
pub mod health;
pub mod links;
pub mod lock;
pub mod logs;
pub mod logs_events;
pub mod logs_peers;
pub mod logs_report;
pub mod quick;
pub mod remove;
pub mod replace_trackers;
pub mod session_stats;
pub mod settings_file;
pub mod space;
pub mod speeds;
pub mod thumb;
pub mod again;
pub mod use_folder;

use crate::theme::KeyStop as _;
use std::{cell::Cell, collections::HashSet, path::PathBuf, rc::Rc};

use gpui_kit::{
    Anchor, AnyElement, App, AsyncApp, Bounds, Context, Div, Entity, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, PathPromptOptions, Pixels, Point, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled, WeakEntity, Window, anchored, canvas, deferred, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, Torrent},
    app::CloseTop,
    chrome::Corners as _,
    i18n::{L, Lf},
    model::{AppModel, ToastTone},
    motion::{self, Presence},
    theme::{self, Palette, glyph, size as sz},
    views::smoke,
};

/// The palette with `--k` of a tab (`.gate-air`, `.gate-intake`): the add dialog takes the
/// colour of the tab it adds to, Create is always green.
pub fn tinted(p: &Palette, kind: Kind) -> Palette {
    let mut p = *p;
    (p.k, p.k_ink) = p.accent(kind);
    p
}

/// Text with some of its parts in another colour or weight (`<b>` inside a paragraph); it wraps
/// as one paragraph. Each part: the text and, for a highlighted one, its colour and weight.
pub fn rich(parts: &[(&str, Option<(Hsla, FontWeight)>)], base: Hsla) -> gpui_kit::StyledText {
    let mut text = String::new();
    let mut runs = Vec::new();
    for (s, look) in parts {
        if s.is_empty() {
            continue;
        }
        text.push_str(s);
        let (color, weight) = look.unwrap_or((base, FontWeight::NORMAL));
        runs.push(gpui_kit::TextRun {
            len: s.len(),
            font: gpui_kit::Font {
                weight,
                ..theme::font_of(theme::font_text())
            },
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    gpui_kit::StyledText::new(text).with_runs(runs)
}

/// What a dialog does when it closes: the close button, a click on the smoke and Esc.
pub type OnClose<V> = Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

/// Where a dialog is in its coming and going: `v` from 0 (gone) to 1 (in place), and whether it
/// is on its way out. A dialog on its way out is drawn from what it last showed and takes no
/// clicks or keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub v: f32,
    pub leaving: bool,
}

/// A dialog's coming and going, held by its view: a `motion::Presence` on the dialog's tokens,
/// and what the dialog was drawn from while it was open, so that it leaves looking the way it
/// was. Opening it again in the middle of the exit turns back from where it is.
pub struct Shown<T> {
    presence: Presence,
    last: Option<T>,
}

impl<T> Default for Shown<T> {
    fn default() -> Self {
        Self {
            presence: Presence::default(),
            last: None,
        }
    }
}

impl<T: Clone> Shown<T> {
    /// `now`: what the dialog shows while it is open, `None` once it is closed. Gives what to
    /// draw this frame and where the dialog is, `None` once it is gone.
    pub fn tick(&mut self, now: Option<T>, window: &mut Window, cx: &App) -> Option<(T, At)> {
        let open = now.is_some();
        if now.is_some() {
            self.last = now;
        }
        match self
            .presence
            .tick(open, motion::DIALOG_IN, motion::DIALOG_OUT, window, cx)
        {
            Some(v) => self.last.clone().map(|t| (t, At { v, leaving: !open })),
            None => {
                self.last = None;
                None
            }
        }
    }
}

impl Shown<()> {
    /// For a dialog whose view keeps all it draws: only whether it is open.
    pub fn tick_open(&mut self, open: bool, window: &mut Window, cx: &App) -> Option<At> {
        self.tick(open.then_some(()), window, cx).map(|(_, at)| at)
    }
}

/// The focus a dialog keeps while it is open (`@restart/ui` moves the focus into the modal and
/// gives it back when it closes). Call `sync` at the top of `render`.
pub struct DialogFocus {
    pub handle: FocusHandle,
    open: bool,
    restore: Option<FocusHandle>,
}

impl DialogFocus {
    pub fn new<V: 'static>(cx: &mut Context<V>) -> Self {
        Self {
            handle: cx.focus_handle(),
            open: false,
            restore: None,
        }
    }

    /// Notes whether the dialog is open; returns true on the frame it opens. Moving the focus
    /// waits for the end of the frame: the dialog's card must be drawn first.
    pub fn sync<V: 'static>(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> bool {
        if open == self.open {
            return false;
        }
        self.open = open;
        if open {
            self.restore = window
                .focused(cx)
                .filter(|f| !self.handle.contains(f, window));
            let h = self.handle.clone();
            window.defer(cx, move |window, cx| window.focus(&h, cx));
        } else if let Some(back) = self.restore.take() {
            // Unless another dialog opened in the same frame took the focus (the add dialog
            // handing several links to «Add links»): the focus stays where it went. With less
            // motion the card is gone at once and the window itself has taken the focus from it
            // (`AppView`): it goes back from there too, or the arrows would not reach the list.
            let was = window.focused(cx);
            window.defer(cx, move |window, cx| {
                let now = window.focused(cx);
                if now == was || now.is_some_and(|f| f.contains(&back, window)) {
                    window.focus(&back, cx);
                }
            });
        } else if self.handle.contains_focused(window, cx) {
            // Nothing to give the focus back to: let it go, so that a box of the dialog on its
            // way out takes no keys. Unless something else took it in the meantime.
            let was = window.focused(cx);
            window.defer(cx, move |window, cx| {
                if window.focused(cx) == was {
                    window.blur(cx);
                }
            });
        }
        open
    }
}

/// Moves the focus to `h` once the frame is drawn: the first text box of a dialog that has just
/// opened (after `DialogFocus::sync` gave the focus to the card, so this one wins), or the card
/// again when the box that had it is gone.
pub fn focus_later<V: 'static>(h: FocusHandle, window: &mut Window, cx: &mut Context<V>) {
    window.defer(cx, move |window, cx| window.focus(&h, cx));
}

/// How wide a dialog is, by what it is: a question, a form of a few boxes, a list or a card with
/// a long path, the windows with a table (the log, Health) and those with two columns (Search,
/// RSS).
pub const QUESTION_W: f32 = 460.;
pub const FORM_W: f32 = 560.;
pub const LIST_W: f32 = 640.;
pub const TABLE_W: f32 = 980.;
pub const WINDOW_W: f32 = 1100.;

/// The parts of one dialog (`Dialog` of Dialog.tsx).
pub struct Frame {
    pub id: &'static str,
    pub width: f32,
    pub title: SharedString,
    pub sub: Option<SharedString>,
    pub body: AnyElement,
    /// The items of `.dlg-f`, in order (a `.g-sum` first takes the free space).
    pub footer: Option<Vec<AnyElement>>,
    /// Where it is in its coming and going (`Shown::tick`).
    pub at: At,
    /// The body scrolls by itself: it is a column that shrinks to the card (its long list
    /// giving way first) and scrolls only when even that is not enough, so the dialog does not
    /// wrap it in a second scroll. Its padding is its own.
    pub body_scrolls: bool,
}

/// The room a dialog leaves above it: the title bar stays in sight (and its window buttons in
/// reach) with a margin under it.
pub fn dialog_top() -> f32 {
    sz::title_bar() + 8.
}
/// The room a dialog leaves at the window's bottom and sides.
pub const DIALOG_EDGE: f32 = 24.;

/// The round corners of a box whose children reach them. GPUI clips children to a rectangle,
/// not to the curve, so a row that scrolls or is shaded under a corner shows a square one. Put
/// this last in such a box (rounded by `radius`, with `overflow_hidden`): it paints the four
/// bits outside the curve in `backdrop`, the colour around the box, and draws the box's hairline
/// (`border_w` px wide, `border` its colour, `None` when it has none) again over the children.
/// Only for a box on a known solid colour (a list on the window, a box in a dialog's body).
pub fn round_corners(radius: Pixels, border_w: f32, border: Option<Hsla>, backdrop: Hsla) -> Div {
    // An absolute child is placed in the box's padding box (inside its border): step out by
    // the border to reach the box's outer edge. The ring's inner edge is that edge, curve and all
    // (GPUI draws the inner edge of a border as the outer curve less its width).
    let b = px(border_w);
    let t = radius + px(2.);
    div()
        .absolute()
        .top(-b)
        .left(-b)
        .right(-b)
        .bottom(-b)
        .child(
            div()
                .absolute()
                .top(-t)
                .left(-t)
                .right(-t)
                .bottom(-t)
                .rounded(radius + t)
                .border(t)
                .border_color(backdrop),
        )
        .when_some(border.filter(|_| border_w > 0.), |d, c| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(radius)
                    .border(b)
                    .border_color(c),
            )
        })
}

/// A thin bar at the right edge of a list that scrolls, as long and as far down as the part in
/// sight is of the whole (never shorter than 24 px); none when the list fits. The mouse takes it
/// in a strip wider than the bar: dragged, the list follows; pressed beside it, a page
/// (`thumb`, issue #31). Put it, absolute, last in a relative box the list fills.
pub fn scroll_thumb(handle: &gpui_kit::ScrollHandle, color: Hsla) -> Option<Div> {
    thumb::thumb(handle, color)
}

/// The bin at the end of a row of a journal (`id`, also its debug selector): `run` clears the
/// row, which only leaves the list (`AppModel::hide_events`, `AppModel::clear_journal_entry`),
/// with «Отменить» in the toast. It shows under the pointer over its row (the group `row`) or
/// with the keys on it: a bin on every line crowded the words and invited a stray click.
pub fn clear_row(
    id: String,
    row: SharedString,
    model: Entity<AppModel>,
    run: impl Fn(&mut AppModel, &mut Context<AppModel>) + 'static,
    p: &Palette,
) -> Stateful<Div> {
    icon_button(
        id.clone(),
        glyph_el(glyph::DELETE, 16.),
        20.,
        24.,
        5.,
        p.text_3,
        p.red,
        p,
    )
    .debug_selector(move || id)
    // No taller than a line of text: the rows of Events keep their height.
    .my(px(-4.))
    .opacity(0.)
    .group_hover(row, |s| s.opacity(1.))
    .focus(|s| s.opacity(1.))
    .tooltip(tip(L("Clear entry", "Убрать запись")))
    .on_click(move |ev: &gpui_kit::ClickEvent, _, cx| {
        // The second click of a double one lands on the row that moved up into this place.
        if ev.click_count() < 2 {
            model.update(cx, |m, cx| run(m, cx));
        }
    })
}

/// An icon button `visual` px to the eye on a `hit` px target: the target grows into the free
/// space around it (negative margins keep the layout), the shades show on the visible square.
#[allow(clippy::too_many_arguments)]
pub fn icon_button(
    id: impl Into<SharedString>,
    icon: Div,
    visual: f32,
    hit: f32,
    radius: f32,
    fg: Hsla,
    hover_fg: Hsla,
    p: &Palette,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let group = SharedString::from(format!("{id}-g"));
    let face = SharedString::from(format!("{id}-face"));
    let (hover, press) = (p.raise_2, p.raise_3);
    let (g_hover, g_press) = (group.clone(), group.clone());
    div()
        .id(id)
        .group(group)
        .flex_shrink_0()
        .size(px(hit))
        .m(px(-(hit - visual) / 2.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .key_stop()
        .child(
            div()
                .id(face)
                .size(px(visual))
                .rounded(theme::r(radius))
                .flex()
                .items_center()
                .justify_center()
                .text_color(fg)
                .group_hover(g_hover, move |s| s.bg(hover).text_color(hover_fg))
                .group_active(g_press, move |s| s.bg(press).text_color(hover_fg))
                .child(icon),
        )
}

/// A small round button at the end of a chip: its cross, a plus.
pub fn chip_sign(id: String, icon: &'static str, words: &'static str, p: &Palette) -> Stateful<Div> {
    let (over, press, ink) = (p.raise_3, theme::mix(p.raise_3, p.text, 0.88), p.text);
    let name = id.clone();
    div()
        .id(SharedString::from(id))
        .debug_selector(move || name)
        .flex_shrink_0()
        .size(px(20.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .key_stop()
        .text_color(p.text_3)
        .hover(move |s| s.bg(over).text_color(ink))
        .active(move |s| s.bg(press).text_color(ink))
        .child(theme::svg_icon_inherit(icon, 12.))
        .tooltip(tip(words))
}

/// The close button of a dialog's header: 30 px to the eye, a 40 px target (the free corner
/// around it allows it), the same shades as the quiet buttons.
pub fn close_button(id: SharedString, p: &Palette) -> Stateful<Div> {
    icon_button(
        id,
        theme::icon_inherit(glyph::CLOSE, 16.),
        30.,
        40.,
        6.,
        p.text_2,
        p.text,
        p,
    )
    // The last stop: Tab goes through what the dialog asks first.
    .tab_index(1)
    .tooltip(tip(L("Close (Esc)", "Закрыть (Esc)")))
}

/// `.smoke` that only dims: no clicks, nothing behind it held back. A dialog on its way out
/// leaves it so the window answers at once.
pub fn smoke_still(p: &Palette) -> Div {
    div().absolute().top_0().left_0().size_full().bg(p.smoke).main_corners()
}

/// A cover over a card on its way out: the card's buttons take no clicks, no hover, no wheel.
pub fn inert_cover(id: &'static str) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("{id}-inert")))
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
}

/// `.smoke` + `.dlg-wrap` + `.dlg`: the dimmed window, the card in its middle. A click on the
/// smoke, the close button and Esc (which an input lets through) close it.
///
/// It comes and goes with `f.at`: the card fades in rising `RISE` px and leaves fading, sinking
/// half as far; the smoke fades on the same timing. On its way out it takes no clicks or keys,
/// and the smoke lets the window be clicked at once.
pub fn dialog<V: 'static>(
    f: Frame,
    focus: &FocusHandle,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<V>,
    close: OnClose<V>,
) -> AnyElement {
    dialog_with(f, None, None, focus, p, window, cx, close, None)
}

/// `dialog` with a button in its header, left of the close button.
pub fn dialog_acting<V: 'static>(
    f: Frame,
    act: AnyElement,
    focus: &FocusHandle,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<V>,
    close: OnClose<V>,
) -> AnyElement {
    dialog_with(f, Some(act), None, focus, p, window, cx, close, None)
}

/// Where the foot of a dialog stands. A dialog stands in the middle of the window and grows both
/// ways with what it holds; one whose content comes while the pointer is on its button keeps its
/// foot in place instead and grows upward (the files of a link, found at last).
#[derive(Clone, Default)]
pub struct Foot(Rc<Cell<Option<(Pixels, Pixels)>>>);

impl Foot {
    /// The foot, if the window is as high as it was then.
    fn at(&self, window: &Window) -> Option<Pixels> {
        let h = crate::chrome::room(window).height;
        self.0.get().filter(|x| x.0 == h).map(|x| x.1)
    }

    /// Remembers where the foot of the card it is put into was drawn.
    fn probe(&self) -> impl IntoElement + use<> {
        let at = self.0.clone();
        canvas(
            // Inside the card's hairline.
            move |b, window, _| {
                let foot = crate::chrome::inside(b.bottom_left(), window).y;
                at.set(Some((crate::chrome::room(window).height, foot + px(1.))))
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// `dialog` that keeps its foot where it stood when `stays` began to hold; `act`: a button in its
/// header, as in `dialog_acting`.
#[allow(clippy::too_many_arguments)]
pub fn dialog_on_foot<V: 'static>(
    f: Frame,
    act: Option<AnyElement>,
    (foot, stays): (&Foot, bool),
    focus: &FocusHandle,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<V>,
    close: OnClose<V>,
) -> AnyElement {
    dialog_with(f, act, Some((foot, stays)), focus, p, window, cx, close, None)
}

/// `dialog` for a question (remove, quit, check again): Enter answers it with its main button
/// `ok`, but only while the dialog itself or a tick in it has the focus (the dialog takes it when
/// it opens), not from a text box or a button Tab moved to (a focused button presses itself with
/// Enter or Space), and not a key still held since it opened the question. What deletes for good
/// is no `question`: it takes a press of the button.
pub fn question<V: 'static>(
    f: Frame,
    focus: &FocusHandle,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<V>,
    close: OnClose<V>,
    ok: OnClose<V>,
) -> AnyElement {
    dialog_with(f, None, None, focus, p, window, cx, close, Some(ok))
}

#[allow(clippy::too_many_arguments)]
fn dialog_with<V: 'static>(
    f: Frame,
    act: Option<AnyElement>,
    foot: Option<(&Foot, bool)>,
    focus: &FocusHandle,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<V>,
    close: OnClose<V>,
    ok: Option<OnClose<V>>,
) -> AnyElement {
    let (close, ok) = (of_view(close, cx), ok.map(|ok| of_view(ok, cx)));
    dialog_card(f, act, foot, focus, p, window, cx, close, ok)
}

/// What a press does, with the view it does it to inside.
type Does = Rc<dyn Fn(&mut Window, &mut App)>;

/// `does` with its view: what draws a dialog is compiled once then, not anew for every view that
/// has one (70 KB each, nineteen times).
fn of_view<V: 'static>(does: OnClose<V>, cx: &mut Context<V>) -> Does {
    let run = cx.listener(move |this, _: &(), window, cx| does(this, window, cx));
    Rc::new(move |window, cx| run(&(), window, cx))
}

#[allow(clippy::too_many_arguments)]
fn dialog_card(
    f: Frame,
    act: Option<AnyElement>,
    foot: Option<(&Foot, bool)>,
    focus: &FocusHandle,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
    close: Does,
    ok: Option<Does>,
) -> AnyElement {
    let id = f.id;
    let at = f.at;
    let At { v, leaving } = at;
    let width = f.width;
    let (c1, c2, c3, c4) = (close.clone(), close.clone(), close.clone(), close);
    let caps = crate::chrome::captions();
    let window_h = crate::chrome::room(window).height;
    let held = foot.filter(|x| x.1).and_then(|x| x.0.at(window));
    let below = held.map_or(px(DIALOG_EDGE), |y| window_h - y);
    let max_h = (window_h - px(dialog_top()) - below).max(px(200.));
    // Read while nothing holds it, and only where it stands: on its way in it is still rising.
    let probe = foot.filter(|x| !x.1 && v >= 1.).map(|x| x.0.probe());
    let close_button = close_button(SharedString::from(format!("{id}-close")), p)
        .debug_selector(move || format!("{id}-close"))
        .on_click(move |_, window, cx| c1(window, cx));
    let parts = parts(f, act, Some(close_button), p, window, cx);
    let card = div()
        .id(SharedString::from(format!("{id}-dlg")))
        .when(!leaving, |this| {
            this.track_focus(focus)
                .on_action(move |_: &CloseTop, window, cx| c2(window, cx))
        })
        .when_some(ok.filter(|_| !leaving), |this, ok| {
            let card = focus.clone();
            let from_tick = ok.clone();
            this.on_action(move |_: &enter::PressMain, window, cx| from_tick(window, cx))
                .on_key_down(move |e: &KeyDownEvent, window, cx| {
                    let k = &e.keystroke;
                    if k.key == "enter" && !k.modifiers.modified() && !e.is_held && card.is_focused(window) {
                        cx.stop_propagation();
                        ok(window, cx);
                    }
                })
        })
        .relative()
        .occlude()
        .w(px(width))
        .min_w_0()
        .max_w_full()
        .max_h(max_h)
        .flex()
        .flex_col()
        .bg(p.surface)
        .border_1()
        .border_color(p.line_2)
        .rounded(theme::r(14.))
        .overflow_hidden()
        .shadow(p.shadow())
        .text_size(theme::fs(14.))
        .line_height(theme::fs(20.))
        .text_color(p.text)
        .children(parts)
        .children(probe)
        .when(leaving, |this| this.child(inert_cover(id)));
    // Tab and Shift+Tab go round the card's boxes, never to one of the window under the smoke.
    let card = if leaving {
        card_at(card, at).into_any_element()
    } else {
        let id = SharedString::from(format!("{id}-dlg"));
        card_at(
            gpui_kit::base::FocusTrapElement::focus_trap(card, id, focus),
            at,
        )
        .into_any_element()
    };
    let smoke = if leaving {
        smoke_still(p)
    } else {
        smoke(id, p)
            // Clicks on the smoke close the dialog; the window buttons keep working.
            .child(
                div()
                    .id(SharedString::from(format!("{id}-out-bar")))
                    .absolute()
                    .top_0()
                    .left(px(crate::chrome::captions_left()))
                    .right(px(caps))
                    .h(px(sz::title_bar()))
                    .on_click(move |_, window, cx| c3(window, cx)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-out")))
                    .absolute()
                    .top(px(sz::title_bar()))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .on_click(move |_, window, cx| c4(window, cx)),
            )
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(smoke.opacity(v))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .when(held.is_some(), |d| d.items_end())
                .justify_center()
                .pt(px(dialog_top()))
                .px(px(DIALOG_EDGE))
                .pb(below)
                .child(card),
        )
        .into_any_element()
}

/// What a dialog is made of, wherever it stands: its name, what is in it, its buttons. `close`: the
/// button that closes it; none where its window has one.
fn parts(
    f: Frame,
    act: Option<AnyElement>,
    close: Option<Stateful<Div>>,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let id = f.id;
    let apart = close.is_none();
    // The scroll of a body the dialog scrolls itself: kept while the dialog is drawn, so its
    // thumb shows how much is below (a short window, bigger text); a new opening starts at
    // the top.
    let body_scroll = (!f.body_scrolls).then(|| {
        window
            .use_keyed_state(
                SharedString::from(format!("{id}-body-scroll")),
                cx,
                |_, _| ScrollHandle::new(),
            )
            .read(cx)
            .clone()
    });
    let header = div()
        .flex()
        .items_start()
        .justify_between()
        .gap(px(12.))
        // Under the bar of a window of its own less air is enough.
        .pt(px(if apart { 6. } else { 20. }))
        .pr(px(20.))
        .pb(px(4.))
        .pl(px(24.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_family(theme::font_display())
                        .text_size(theme::fs(22.))
                        .line_height(theme::fs(28.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        // A torrent's name, where that is the title, may take two lines.
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(f.title),
                )
                .when_some(f.sub, |this, sub| {
                    this.child(
                        div()
                            .mt(px(2.))
                            // `.fx-dlg .dlg-sub` (RSS and search, 1060 px wide): wrapped, however
                            // long; the others take one line, two with big text, and only a
                            // torrent's name longer than that is cut with an ellipsis.
                            .when(f.width < 1000., |this| this.line_clamp(2).text_ellipsis())
                            .text_size(theme::fs(13.))
                            .line_height(theme::fs(18.))
                            .text_color(p.text_2)
                            .child(sub),
                    )
                }),
        )
        .children(act)
        .children(close);
    let body = match body_scroll {
        None => div()
            .id(SharedString::from(format!("{id}-c")))
            // A card is as high as what is in it; in a window of its own the buttons stand at the
            // foot of that.
            .map(|d| if apart { d.flex_1() } else { d.flex_shrink(1.) })
            .min_h_0()
            .flex()
            .flex_col()
            .child(f.body)
            .into_any_element(),
        Some(scroll) => div()
            .relative()
            .flex_shrink(1.)
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id(SharedString::from(format!("{id}-c")))
                    .track_scroll(&scroll)
                    .key_scroll(&scroll)
                    .flex_shrink(1.)
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(24.))
                    .py(px(8.))
                    .child(f.body),
            )
            .children(scroll_thumb(&scroll, p.line_2))
            .into_any_element(),
    };
    let footer = f.footer.map(|footer| {
        let foot = div().flex_shrink_0().bg(p.bg_2);
        let foot = if apart { foot.window_bottom(window) } else { foot.rounded_b(theme::r_in(14., 1.)) };
        foot.border_t_1()
            .border_color(p.line)
            .flex()
            .items_center()
            .justify_end()
            .gap(px(10.))
            .pt(px(14.))
            .px(px(24.))
            .pb(px(16.))
            .children(footer)
            .into_any_element()
    });
    [header.into_any_element(), body].into_iter().chain(footer).collect()
}

/// `dialog_acting` with a window to itself (`views::add_window`): the same parts, without the card,
/// its shadow and the smoke, and without the close button, which the window has. It fills what it
/// is put into.
pub fn dialog_apart<V: 'static>(
    f: Frame,
    act: Option<AnyElement>,
    focus: &FocusHandle,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<V>,
    close: OnClose<V>,
) -> AnyElement {
    let close = of_view(close, cx);
    let id = SharedString::from(format!("{}-dlg", f.id));
    let card = div()
        .id(id.clone())
        .track_focus(focus)
        .on_action(move |_: &CloseTop, window, cx| close(window, cx))
        .size_full()
        .flex()
        .flex_col()
        .text_size(theme::fs(14.))
        .line_height(theme::fs(20.))
        .text_color(p.text)
        .children(parts(f, act, None, p, window, cx));
    gpui_kit::base::FocusTrapElement::focus_trap(card, id, focus).into_any_element()
}

/// A dialog's card where it is in its coming and going: fading in while it rises `RISE` px,
/// fading out while it sinks half as far (an exit is quieter than an entrance).
pub fn card_at<E: Styled>(card: E, at: At) -> E {
    let by = if at.leaving {
        motion::RISE / 2.
    } else {
        motion::RISE
    };
    motion::rise_by(card, at.v, by)
}

// ---- controls -----------------------------------------------------------------------------

pub use crate::views::tip::tip;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Primary,
    /// The default `.btn-ghost`.
    Ghost,
    Quiet,
    Danger,
    /// Red words on a faint red: an action that takes something away and can be put right (the
    /// Recycle Bin); `Danger` is kept for what cannot be undone.
    Caution,
    /// Filled with the text's colour: the answer of a question that neither gives nor destroys
    /// anything (removing from the list, quitting). The accent is for what gets something done.
    Solid,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Sm,
    /// A foot's buttons, the main one too.
    Md,
}

/// The pressed shade of a control: one step past its hover shade, away from its resting colour
/// (a press reads as more of what the hover started). For a control whose hover only adds a
/// tint over nothing, a step toward the text colour.
pub fn press_shade(rest: Hsla, hover: Hsla, p: &Palette) -> Hsla {
    if rest.a < 0.01 {
        return theme::mix(hover, p.text, 0.9);
    }
    let (r, h) = (rest.to_rgb(), hover.to_rgb());
    let step = |a: f32, b: f32| (b + (b - a)).clamp(0., 1.);
    gpui_kit::Rgba {
        r: step(r.r, h.r),
        g: step(r.g, h.g),
        b: step(r.b, h.b),
        a: h.a,
    }
    .into()
}

/// `.btn` with its variant and size; a disabled one is dimmed and takes no hover (attach the
/// click only when it is enabled). Hover and press change only the colours: the label keeps its
/// weight and place. An enabled one is a Tab stop in the order it is drawn: Enter or Space
/// presses it, and who walks with Tab sees it washed (`theme::key_wash`).
pub fn btn(
    id: impl Into<SharedString>,
    v: Btn,
    size: Size,
    g: Option<char>,
    label: impl Into<SharedString>,
    disabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let icon = g.map(|g| glyph_el(g, 16.));
    let id: SharedString = id.into();
    let name = id.to_string();
    btn_with(id, v, size, icon, label.into(), disabled, p).debug_selector(move || name)
}

/// `btn` with an icon of the set by its name.
pub fn svg_btn(
    id: impl Into<SharedString>,
    v: Btn,
    size: Size,
    icon: &str,
    label: impl Into<SharedString>,
    disabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let side = if size == Size::Sm { 12. } else { 16. };
    let icon = Some(theme::svg_icon_inherit(icon, side));
    let id: SharedString = id.into();
    let name = id.to_string();
    btn_with(id, v, size, icon, label.into(), disabled, p).debug_selector(move || name)
}

fn btn_with(
    id: SharedString,
    v: Btn,
    size: Size,
    icon: Option<Div>,
    label: SharedString,
    disabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let white = gpui_kit::white();
    let black = gpui_kit::black();
    let (bg, fg, hover_bg, hover_fg): (Hsla, Hsla, Hsla, Hsla) = match v {
        Btn::Primary => (
            p.k,
            p.k_ink,
            theme::mix(p.k, if p.dark { white } else { black }, 0.88),
            p.k_ink,
        ),
        Btn::Ghost => (p.raise_2, p.text, p.raise_3, p.text),
        Btn::Quiet => (gpui_kit::transparent_black(), p.text_2, p.raise_2, p.text),
        Btn::Solid => (p.text, p.bg, theme::mix(p.text, p.bg, 0.88), p.bg),
        Btn::Danger => {
            // Its words are read before it is pressed: in the ink that shows on this red.
            let ink = theme::ink_for(p.red);
            let over = if ink.l < 0.5 { white } else { black };
            (p.red, ink, theme::mix(p.red, over, 0.85), ink)
        }
        // The tint of `.btn-tint`, in red.
        Btn::Caution if p.dark => (p.red.opacity(0.15), p.red, p.red.opacity(0.24), p.red),
        Btn::Caution => (
            theme::mix(p.red, white, 0.13),
            theme::mix(p.red, black, 0.85),
            theme::mix(p.red, white, 0.22),
            theme::mix(p.red, black, 0.85),
        ),
    };
    let press_bg = press_shade(bg, hover_bg, p);
    let (h, pad, font) = match size {
        Size::Sm => (28., 10., 12.),
        Size::Md => (32., 14., 13.),
    };
    div()
        .id(id)
        .flex_shrink_0()
        .h(px(h))
        .px(px(pad))
        .rounded(theme::r(6.))
        .flex()
        .items_center()
        .gap(px(8.))
        .whitespace_nowrap()
        .text_size(theme::fs(font))
        .line_height(theme::fs(font))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(bg)
        .text_color(fg)
        .map(|this| {
            if disabled {
                match v {
                    Btn::Primary => this
                        .bg(p.raise_2)
                        .border_1()
                        .border_color(p.line)
                        .text_color(p.text_3),
                    _ => this.opacity(0.45),
                }
            } else {
                this.cursor_pointer()
                    .tab_index(0)
                    .focus_visible(theme::key_wash)
                    .key_spot()
                    .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                    .active(move |s| s.bg(press_bg).text_color(hover_fg))
            }
        })
        .children(icon)
        .child(label)
}

/// A vector glyph in the colour of the text around it.
pub fn glyph_el(g: char, size: f32) -> Div {
    theme::icon_inherit(g, size)
}

/// `.chk`: an 18 px box and its label; `mixed` draws the dash of a part-checked folder. A Tab
/// stop: Space ticks it, Enter presses the dialog's main button (`enter::from_tick`), and who
/// walks with Tab sees box and label washed.
pub fn check(
    id: impl Into<SharedString>,
    checked: bool,
    mixed: bool,
    label: impl IntoElement,
    p: &Palette,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(theme::r(4.))
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(theme::key_wash)
        .key_spot()
        .capture_key_down(enter::from_tick)
        .child(theme::check_box(checked, mixed, p))
        .child(div().min_w_0().child(label))
}

/// The line that opens and closes a dialog's rare fields: «Ещё параметры», and while they are
/// closed what they are set to, so nothing is hidden unseen. The caller adds the click.
pub fn more_line(id: &'static str, open: bool, said: &[String], p: &Palette) -> Stateful<Div> {
    let hover = p.text;
    div()
        .id(id)
        .debug_selector(move || id.into())
        // Tab reaches it, Enter or Space opens it, as the dialog's buttons.
        .tab_index(0)
        .focus_visible(theme::key_wash)
        .key_spot()
        .rounded(theme::r(4.))
        .mt(px(14.))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .text_size(theme::fs(12.))
        .text_color(p.text_2)
        .hover(move |s| s.text_color(hover))
        .child(glyph_el(
            if open {
                glyph::CHEVRON_DOWN
            } else {
                glyph::CHEVRON_RIGHT
            },
            12.,
        ))
        .child(
            div()
                .flex_shrink_0()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(L("More options", "Ещё параметры")),
        )
        .when(!open, |d| {
            d.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(p.text_3)
                    .child(said.join(" · ")),
            )
        })
}

/// `.input` (and `.g-mask input`, `.field textarea`): the frame around a gpui-component input
/// drawn without its own look.
pub fn input_frame(focused: bool, bad: bool, p: &Palette) -> Div {
    div()
        .key_spot()
        .rounded(theme::r(10.))
        .bg(p.bg)
        .border_1()
        .border_color(if bad {
            p.red
        } else {
            theme::field_edge(focused, p)
        })
        .text_size(theme::fs(13.))
        .text_color(p.text)
}

/// `.cs`: the quiet hint under a control.
pub fn hint(text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .mt(px(8.))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(17.))
        .text_color(p.text_3)
        .child(text.into())
}

/// `.field-err`.
pub fn field_err(text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .mt(px(6.))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(17.))
        .text_color(p.red)
        .child(text.into())
}

/// `.field > span`: the label over a control.
pub fn field(label: impl Into<SharedString>, control: impl IntoElement, p: &Palette) -> Div {
    div()
        .mt(px(12.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .text_size(theme::fs(13.))
        .line_height(theme::fs(18.))
        .text_color(p.text_2)
        .child(div().child(label.into()))
        .child(control)
}

/// `.g-err` (`info`: `.g-err.g-info`): a tinted note with an icon.
pub fn note(info: bool, text: impl Into<SharedString>, p: &Palette) -> Div {
    let c = if info { p.blue } else { p.red };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .py(px(10.))
        .mb(px(8.))
        .rounded(theme::r(8.))
        .bg(c.opacity(0.12))
        .text_size(theme::fs(13.))
        .line_height(theme::fs(18.))
        .text_color(c)
        .child(glyph_el(if info { glyph::INFO } else { glyph::ERROR }, 16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(p.text)
                .child(text.into()),
        )
}

/// `.g-folder` (`ok`/`bad` tint its border, icon and line): a folder icon, a bold line and a
/// small one, and buttons on the right.
pub fn folder_box(
    state: Option<bool>,
    line: impl Into<SharedString>,
    small: Option<SharedString>,
    buttons: Vec<AnyElement>,
    p: &Palette,
) -> Div {
    let (border, icon_c, small_c) = match state {
        Some(true) => (p.green.opacity(0.5), p.green, p.text_3),
        Some(false) => (p.red.opacity(0.55), p.red, p.red),
        None => (p.line_2, p.text_2, p.text_3),
    };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(12.))
        .py(px(10.))
        .mb(px(8.))
        .rounded(theme::r(8.))
        .border_1()
        .border_color(border)
        .child(theme::icon(glyph::FOLDER, 20., icon_c))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(line.into()),
                )
                .when_some(small, |this, s| {
                    this.child(
                        div()
                            .text_size(theme::fs(12.))
                            .line_height(theme::fs(16.))
                            .text_color(small_c)
                            .child(s),
                    )
                }),
        )
        .children(buttons)
}

/// `.g-wait`: the spinner and what is being waited for.
pub fn wait(id: &'static str, text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .py(px(18.))
        .px(px(4.))
        .text_color(p.text_2)
        .child(spinner(id, 20., p))
        .child(text.into())
}

/// `.spin`: the set's spinner (`loader-circle`) turning smoothly.
pub fn spinner(id: &'static str, size: f32, p: &Palette) -> AnyElement {
    crate::motion::spinner(id, size, p.k).into_any_element()
}

// ---- select -------------------------------------------------------------------------------

/// Which `.select` of a dialog has its list open, and the mouse-down that last closed one (so
/// the click on the box that closed it does not open it again).
#[derive(Default)]
pub struct Menus {
    pub open: Option<&'static str>,
    closed_at: Option<(&'static str, Point<Pixels>)>,
}

impl Menus {
    /// Esc closes an open list before the dialog.
    pub fn close(&mut self) -> bool {
        self.closed_at = None;
        self.open.take().is_some()
    }
}

/// What picking a choice does.
pub type OnPick<V> = Rc<dyn Fn(&mut V, usize, &mut Window, &mut Context<V>)>;

/// The height of a select's list of `n` choices (its lines, padding 4, border 1).
fn list_height(n: usize, p: &Palette) -> f32 {
    n as f32 * theme::menu_line(p).as_f32() + 10.
}

/// Whether a list `list_h` tall under a box at `b` would leave the window, while above it there
/// is room: then it opens upward.
fn opens_up(b: Bounds<Pixels>, list_h: f32, window_h: f32) -> bool {
    let (top, bottom) = (b.top().as_f32(), b.bottom().as_f32());
    bottom + 2. + list_h + 4. > window_h && top - 2. - list_h - 4. >= 0.
}

/// `.select`: the chosen label and a chevron, as wide as the longest choice (like a native
/// select); a click opens the list of choices under it, or over it when there is no room
/// below. The list pops in and out (`POP_IN`/`POP_OUT`) dropping a few px from the box.
#[allow(clippy::too_many_arguments)]
pub fn select<V: 'static>(
    id: &'static str,
    choices: &[String],
    chosen: usize,
    height: f32,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<V>,
    menus: impl Fn(&mut V) -> &mut Menus + Copy + 'static,
    pick: OnPick<V>,
    is_open: bool,
) -> AnyElement {
    let change = cx.listener(move |this, change: &Change, _, cx| {
        if change(menus(this)) {
            cx.notify();
        }
    });
    let pick = cx.listener(move |this, &(n, by_click): &(usize, bool), window, cx| {
        if by_click {
            menus(this).open = None;
        }
        pick(this, n, window, cx);
        cx.notify();
    });
    let does = SelectDoes { change: Rc::new(change), pick: Rc::new(pick) };
    select_box(id, choices, chosen, height, p, window, cx, does, is_open)
}

/// A change of which list is open; whether it changed anything.
type Change = dyn Fn(&mut Menus) -> bool;

/// A listener of a view (`Context::listener`), whatever the view is.
type Hears<E> = Rc<dyn Fn(&E, &mut Window, &mut App)>;

/// What a select does with its view, the view inside: the box and its list are compiled once, not
/// anew for each of the thirty places that have one.
#[derive(Clone)]
struct SelectDoes {
    /// Which list is open; the view is drawn again if the change says so.
    change: Hears<Change>,
    /// Takes a choice, and puts the list away when it was clicked there.
    pick: Hears<(usize, bool)>,
}

#[allow(clippy::too_many_arguments)]
fn select_box(
    id: &'static str,
    choices: &[String],
    chosen: usize,
    height: f32,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
    does: SelectDoes,
    is_open: bool,
) -> AnyElement {
    // Wide enough for the longest choice at the text size in use (about 0.57 em a letter), so
    // picking a longer one does not push its neighbours aside.
    let longest = choices.iter().map(|c| c.chars().count()).max().unwrap_or(4) as f32;
    let width = (longest * theme::fs(13.).as_f32() * 0.57 + 32.).round();
    let label = choices.get(chosen).cloned().unwrap_or_default();
    // Where the box was last drawn: whether the list fits under it.
    let seen = window
        .use_keyed_state(SharedString::from(format!("{id}-box-at")), cx, |_, _| {
            Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>))
        })
        .read(cx)
        .clone();
    let up = seen.get().is_some_and(|b| {
        opens_up(
            b,
            list_height(choices.len(), p),
            window.viewport_size().height.as_f32(),
        )
    });
    let shown = motion::presence(
        window,
        cx,
        SharedString::from(format!("{id}-pop")),
        is_open,
        motion::POP_IN,
        motion::POP_OUT,
    );
    let (hover_bg, press_bg) = (p.raise_3, press_shade(p.raise_2, p.raise_3, p));
    // As a native select: ↑ and ↓ pick the neighbour, Enter or Space opens the list and puts
    // it away.
    let (n, by_key) = (choices.len(), does.clone());
    let keys = move |e: &KeyDownEvent, window: &mut Window, cx: &mut App| {
        if e.keystroke.modifiers.modified() {
            return;
        }
        let to = match e.keystroke.key.as_str() {
            "down" => chosen + 1,
            "up" => chosen.wrapping_sub(1),
            "enter" | "space" => {
                cx.stop_propagation();
                let turn = move |m: &mut Menus| {
                    m.open = if m.open == Some(id) { None } else { Some(id) };
                    true
                };
                (by_key.change)(&turn, window, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        if to < n {
            (by_key.pick)(&(to, false), window, cx);
        }
    };
    let by_press = does.clone();
    let boxed = div()
        .id(SharedString::from(format!("{id}-sel")))
        .debug_selector(move || format!("{id}-sel"))
        .flex_shrink_0()
        .min_w(px(width))
        .h(px(height))
        .pl(px(8.))
        .pr(px(6.))
        .rounded(theme::r(6.))
        .border_1()
        .border_color(if is_open { p.text_3 } else { p.line })
        .bg(p.raise_2)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.))
        .text_size(theme::fs(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .cursor_pointer()
        .key_stop()
        .on_key_down(keys)
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(press_bg))
        .child(
            canvas(move |b, _, _| seen.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
        .child(div().min_w_0().whitespace_nowrap().child(label))
        .child(glyph_el(glyph::CHEVRON_DOWN, 12.).text_color(p.text_2))
        .on_mouse_down(
            MouseButton::Left,
            move |e: &MouseDownEvent, window, cx| {
                let at = e.position;
                let turn = move |m: &mut Menus| {
                    if m.closed_at == Some((id, at)) {
                        m.closed_at = None;
                    } else if m.open == Some(id) {
                        m.open = None;
                    } else {
                        m.open = Some(id);
                    }
                    true
                };
                (by_press.change)(&turn, window, cx);
            },
        );
    let mut out = div().relative().flex_shrink_0().child(boxed);
    if let Some(v) = shown {
        let leaving = !is_open;
        let hover = p.raise_2;
        let by_press = does.clone();
        let mut card = div()
            .id(SharedString::from(format!("{id}-list")))
            .when(!leaving, |this| {
                this.occlude().on_mouse_down_out(move |e: &MouseDownEvent, window, cx| {
                    let at = e.position;
                    let close = move |m: &mut Menus| {
                        let open = m.open == Some(id);
                        if open {
                            m.open = None;
                            m.closed_at = Some((id, at));
                        }
                        open
                    };
                    (by_press.change)(&close, window, cx);
                })
            })
            .min_w(px(width))
            .flex()
            .flex_col()
            .p(px(4.))
            .bg(p.menu)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(8.))
            .shadow(p.shadow_sm())
            .text_size(theme::fs(13.))
            .font_weight(FontWeight::NORMAL);
        for (i, c) in choices.iter().enumerate() {
            let on = i == chosen;
            let pick = does.pick.clone();
            card = card.child(
                div()
                    .id(SharedString::from(format!("{id}-opt-{i}")))
                    .debug_selector(move || format!("{id}-opt-{i}"))
                    .h(theme::menu_line(p))
                    .px(px(8.))
                    .rounded(theme::r(5.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .whitespace_nowrap()
                    .text_color(if on { p.k_text() } else { p.text })
                    .child(
                        div()
                            .w(px(12.))
                            .when(on, |this| this.child(glyph_el(glyph::CHECK, 12.))),
                    )
                    .child(c.clone())
                    .when(!leaving, |this| {
                        this.cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_click(move |_, window, cx| pick(&(i, true), window, cx))
                    }),
            );
        }
        // The list's own margins would upset `anchored`'s measuring: the drop moves a child.
        let list = anchored()
            .anchor(if up {
                Anchor::BottomLeft
            } else {
                Anchor::TopLeft
            })
            .snap_to_window_with_margin(px(4.))
            .child(div().child(motion::drop(card, v, up)));
        let spot = div().absolute().left_0();
        let spot = if up {
            spot.top(px(-2.))
        } else {
            spot.top(px(height + 2.))
        };
        out = out.child(spot.child(deferred(list).with_priority(3)));
    }
    out.into_any_element()
}

/// The name of a path's last part.
pub fn leaf(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
}

/// A name that Windows accepts for a file.
pub fn file_safe(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let s = s.trim().trim_end_matches('.').to_owned();
    if s.is_empty() {
        "torrent".to_owned()
    } else {
        s
    }
}

/// Where "Save .torrent…" starts: Downloads, else the torrent's folder.
pub fn save_dir(folder: &str) -> PathBuf {
    if let Some(home) = std::env::home_dir() {
        let d = home.join("Downloads");
        if d.is_dir() {
            return d;
        }
    }
    let f = PathBuf::from(folder);
    if !folder.is_empty() && f.is_dir() {
        f
    } else {
        PathBuf::from(".")
    }
}

/// Where a save dialog opens: the user's Downloads, else the home folder.
pub fn downloads_dir() -> PathBuf {
    let home = std::env::home_dir()
        .unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" }));
    let d = home.join("Downloads");
    if d.is_dir() { d } else { home }
}

/// Asks where to save a `.torrent` file and exports either an existing torrent (`cached == false`)
/// or a previewed torrent from the gate cache (`cached == true`).
pub fn save_torrent_dialog<V: 'static>(
    model: Entity<AppModel>,
    hash: String,
    name: &str,
    dir: PathBuf,
    cached: bool,
    cx: &mut Context<V>,
) {
    let file = format!("{}.torrent", file_safe(name));
    let rx = cx.prompt_for_new_path(&dir, Some(&file));
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let what = L(
            "Couldn't save the .torrent",
            "Не удалось сохранить .torrent",
        );
        let to = match rx.await {
            Ok(Ok(Some(path))) => path.to_string_lossy().into_owned(),
            Ok(Err(e)) => {
                model.update(cx, |m, cx| m.failed(what, &e, cx));
                return;
            }
            _ => return,
        };
        let task = model.update(cx, |m, cx| {
            let call = if cached {
                m.backend().save_cached_torrent(&hash, to.clone())
            } else {
                m.backend().save_torrent(&hash, to.clone())
            };
            m.act(what, call, cx)
        });
        if task.await.is_some() {
            let text = Lf!("Saved: {to}", "Сохранено: {to}");
            model.update(cx, |m, cx| {
                m.toast(text, ToastTone::Ok, None, None, cx);
            });
        }
    })
    .detach();
}

/// Asks for a folder and moves a torrent's files there, reporting progress via `on_moving`.
pub fn move_storage_dialog<V: 'static>(
    model: Entity<AppModel>,
    hash: String,
    on_moving: impl Fn(&mut V, bool, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: None,
    });
    cx.spawn(async move |this: WeakEntity<V>, cx: &mut AsyncApp| {
        let picked = match rx.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Err(e)) => {
                model.update(cx, |m, cx| {
                    m.failed(
                        L(
                            "Couldn't open the folder picker",
                            "Не удалось открыть выбор папки",
                        ),
                        &e,
                        cx,
                    )
                });
                None
            }
            _ => None,
        };
        let Some(dir) = picked else { return };
        let to = dir.to_string_lossy().into_owned();
        let _ = this.update(cx, |this, cx| on_moving(this, true, cx));
        let task = model.update(cx, |m, cx| {
            let call = m.backend().move_storage(&hash, to.clone());
            m.act(
                L("Couldn't move the files", "Не удалось перенести файлы"),
                call,
                cx,
            )
        });
        let ok = task.await.is_some();
        let _ = this.update(cx, |this, cx| on_moving(this, false, cx));
        if ok {
            let text = Lf!("Moved to {to}", "Перенесено в {to}");
            model.update(cx, |m, cx| {
                m.note_folder(&to, cx);
                m.toast(text, ToastTone::Ok, None, None, cx);
            });
        }
    })
    .detach();
}

/// What a folder picker answered: the folder, or None when it was cancelled or failed (the
/// failure is said in a toast).
async fn picked_folder(
    rx: futures::channel::oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>>,
    model: &Entity<AppModel>,
    cx: &mut AsyncApp,
) -> Option<String> {
    match rx.await {
        Ok(Ok(Some(paths))) => paths
            .into_iter()
            .next()
            .map(|p| p.to_string_lossy().into_owned()),
        Ok(Err(e)) => {
            model.update(cx, |m, cx| {
                m.failed(
                    L(
                        "Couldn't open the folder picker",
                        "Не удалось открыть выбор папки",
                    ),
                    &e,
                    cx,
                )
            });
            None
        }
        _ => None,
    }
}

fn folder_prompt(button: Option<&str>) -> PathPromptOptions {
    PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: button.map(|b| SharedString::from(b.to_owned())),
    }
}

/// Asks where the folder for parts of files that are not chosen is now (issue #55), or for an
/// empty one, and takes it.
pub fn parts_folder_dialog(cx: &mut Context<AppModel>) {
    let rx = cx.prompt_for_paths(folder_prompt(Some(L("Use this folder", "Взять эту папку"))));
    let model = cx.entity();
    cx.spawn(async move |_: WeakEntity<AppModel>, cx: &mut AsyncApp| {
        let Some(dir) = picked_folder(rx, &model, cx).await else {
            return;
        };
        model.update(cx, |m, cx| {
            let call = m.backend().set_parts_folder(Some(dir));
            let what = L(
                "Couldn't change the folder for parts of files",
                "Не удалось сменить папку для частей файлов",
            );
            m.act(what, call, cx).detach();
        });
    })
    .detach();
}

/// A file name in `dir` not taken yet: "name.torrent", else "name (2).torrent", …
fn free_name(dir: &std::path::Path, name: &str, taken: &mut HashSet<String>) -> PathBuf {
    let mut n = 1;
    loop {
        let file = if n == 1 {
            format!("{name}.torrent")
        } else {
            format!("{name} ({n}).torrent")
        };
        let path = dir.join(&file);
        let key = file.to_lowercase();
        if taken.insert(key) && !path.exists() {
            return path;
        }
        n += 1;
    }
}

/// Asks for a folder and saves the .torrent of each torrent there, under its name; a name that
/// is taken gets a number.
pub fn save_torrents_dialog<V: 'static>(
    model: Entity<AppModel>,
    torrents: Vec<Torrent>,
    cx: &mut Context<V>,
) {
    if torrents.is_empty() {
        return;
    }
    let rx = cx.prompt_for_paths(folder_prompt(None));
    let b = model.read(cx).backend();
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let Some(dir) = picked_folder(rx, &model, cx).await else {
            return;
        };
        let mut taken = HashSet::new();
        let mut errors = Vec::new();
        for t in &torrents {
            let to = free_name(std::path::Path::new(&dir), &file_safe(&t.name), &mut taken);
            if let Err(e) = b
                .save_torrent(&t.info_hash, to.to_string_lossy().into_owned())
                .await
            {
                errors.push(e);
            }
        }
        let n = torrents.len() - errors.len();
        let ok = Lf!("Saved {n} .torrent files to {dir}", "Сохранено .torrent-файлов: {n}, в {dir}");
        model.update(cx, |m, cx| {
            crate::views::list::actions::report(
                m,
                L(
                    "Couldn't save the .torrent",
                    "Не удалось сохранить .torrent",
                ),
                torrents.len(),
                &errors,
                Some(ok),
                cx,
            )
        });
    })
    .detach();
}

/// Asks for a folder, then moves the downloads' files there, one after another. (Pointing a
/// torrent at a folder that holds its files already is `use_folder`.)
pub fn to_folder_dialog<V: 'static>(
    model: Entity<AppModel>,
    hashes: Vec<String>,
    cx: &mut Context<V>,
) {
    if hashes.is_empty() {
        return;
    }
    let rx = cx.prompt_for_paths(folder_prompt(None));
    let b = model.read(cx).backend();
    cx.spawn(async move |_: WeakEntity<V>, cx: &mut AsyncApp| {
        let Some(dir) = picked_folder(rx, &model, cx).await else {
            return;
        };
        let mut errors = Vec::new();
        for h in &hashes {
            if let Err(e) = b.move_storage(h, dir.clone()).await {
                errors.push(e);
            }
        }
        let n = hashes.len() - errors.len();
        let what = L("Couldn't move the files", "Не удалось перенести файлы");
        let ok = Lf!("Moved {n} to {dir}", "Перенесено в {dir}: {n}");
        model.update(cx, |m, cx| {
            if n > 0 {
                m.note_folder(&dir, cx);
            }
            crate::views::list::actions::report(m, what, hashes.len(), &errors, Some(ok), cx)
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_opens_up_only_when_it_has_no_room_below_and_room_above() {
        let at = |top: f32| Bounds {
            origin: gpui_kit::point(px(100.), px(top)),
            size: gpui_kit::size(px(120.), px(30.)),
        };
        // Tablo's lines at the text's own size: 32 px each.
        let h = 6. * 32. + 10.;
        assert!(!opens_up(at(200.), h, 820.));
        assert!(opens_up(at(700.), h, 820.));
        // No room either way: it stays under the box (and the window keeps it inside).
        assert!(!opens_up(at(100.), h, 300.));
    }

    #[test]
    fn a_press_goes_one_step_past_the_hover() {
        let p = Palette::new(true, Kind::Intake, false, crate::prefs::Look::Tablo);
        let rest = gpui_kit::rgb(0x202020).into();
        let hover = gpui_kit::rgb(0x303030).into();
        let press = press_shade(rest, hover, &p).to_rgb();
        assert!((press.r - 0x40 as f32 / 255.).abs() < 0.01, "{press:?}");
        // Over nothing: toward the text colour, still a tint of the hover.
        let quiet = press_shade(gpui_kit::transparent_black(), hover, &p);
        assert!(quiet != hover);
    }

    #[test]
    fn leaf_and_safe_names() {
        assert_eq!(leaf("C:\\Movies\\Sintel\\"), "Sintel");
        assert_eq!(leaf("D:/a/b.mkv"), "b.mkv");
        assert_eq!(file_safe("a:b?c"), "a_b_c");
        assert_eq!(file_safe("  "), "torrent");
    }

    #[test]
    fn a_taken_torrent_name_gets_a_number() {
        let dir = std::env::temp_dir().join(format!("sb-free-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Sintel.torrent"), b"x").unwrap();
        let mut taken = HashSet::new();
        // On disk already, then taken by this batch (any case).
        assert_eq!(
            free_name(&dir, "Sintel", &mut taken),
            dir.join("Sintel (2).torrent")
        );
        assert_eq!(
            free_name(&dir, "sintel", &mut taken),
            dir.join("sintel (3).torrent")
        );
        assert_eq!(
            free_name(&dir, "Arch", &mut taken),
            dir.join("Arch.torrent")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
