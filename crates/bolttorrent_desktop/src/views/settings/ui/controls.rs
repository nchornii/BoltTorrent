//! Switches, choices, buttons, and the boxes of numbers, texts and folders.

use super::*;
use crate::theme::Words as _;

/// Animated 38×22 pill toggle switch keyed by `id`: slides smoothly over `motion::TOGGLE`
/// (160ms ease-out) and jumps under reduced motion.
pub fn switch_at(
    id: impl Into<SharedString>,
    on: bool,
    p: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let key = SharedString::from(format!("sw-{}", id.into()));
    let t = motion::tween(window, cx, key, if on { 1. } else { 0. }, motion::TOGGLE);
    switch_with_t(t, p)
}

/// `.c-sw`: a 38×22 track with a 16 px knob; off, a hairline ring inside the track (a shadow,
/// so it takes no room), on, the tab colour.
fn switch_with_t(t: f32, p: &Palette) -> Div {
    let t = t.clamp(0., 1.);
    let off_knob = if p.dark { p.text_2 } else { gpui_kit::white() };
    let off_track = if p.dark { p.raise_3 } else { p.line_2 };
    let knob = theme::mix(p.k_ink, off_knob, t);
    let track = theme::mix(p.k, off_track, t);
    div()
        .flex_shrink_0()
        .w(px(38.))
        .h(px(22.))
        .p(px(3.))
        .rounded_full()
        .bg(track)
        .shadow(vec![gpui_kit::BoxShadow {
            color: p.line_2.opacity(1. - t),
            offset: gpui_kit::point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(1.),
            inset: true,
        }])
        .flex()
        .items_center()
        .child(
            div()
                .ml(px(t * 16.))
                .size(px(16.))
                .rounded_full()
                .bg(knob)
                .shadow(vec![gpui_kit::BoxShadow {
                    color: gpui_kit::black().opacity(0.28),
                    offset: gpui_kit::point(px(0.), px(1.)),
                    blur_radius: px(2.),
                    spread_radius: px(0.),
                    inset: false,
                }]),
        )
}

/// How much the user's text size enlarges body text: 1 at 100 %, 1.25 at 125 %.
pub fn text_scale() -> f32 {
    f32::from(theme::fs(13.)) / 13.
}

/// `.chip` (`.sch-days .chip`: at least 42 px, centred); attach the click.
pub fn chip(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    on: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (hover_bg, hover_fg) = (p.raise_2, p.text);
    div()
        .id(id.into())
        .flex_shrink_0()
        .h(px(26.))
        .min_w(px(42.))
        .px(px(10.))
        .rounded(theme::r(13.))
        .middle()
        .border_1()
        .text(12., 12.)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .key_stop()
        .map(|this| {
            if on {
                this.bg(p.raise_3)
                    .text_color(p.text)
                    .border_color(gpui_kit::transparent_black())
            } else {
                this.text_color(p.text_2)
                    .border_color(p.line_2)
                    .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            }
        })
        .child(text.into())
}

/// `.cs`: a quiet paragraph (`lead`: `.set-lead`, 4 px above and under).
pub fn cs(text: impl Into<SharedString>, lead: bool, p: &Palette) -> Div {
    div()
        .mt(px(if lead { 4. } else { 8. }))
        .when(lead, |this| this.mb(px(4.)))
        .text(12., 17.)
        .text_color(p.text_3)
        .child(text.into())
}

/// `.set-none`: the line of an empty list.
pub fn none(text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .px(px(12.))
        .py(px(10.))
        .text(12., 16.)
        .text_color(p.text_3)
        .child(text.into())
}

/// `.set-empty`: a dashed box with a glyph in the tab colour and a line.
pub fn empty(g: char, text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .mt(px(12.))
        .p(px(14.))
        .row(10.)
        .border_1()
        .border_dashed()
        .border_color(p.line_2)
        .rounded(theme::r(10.))
        .text(13., 18.)
        .text_color(p.text_2)
        .child(theme::icon(g, 16., p.k))
        .child(div().rest().child(text.into()))
}

/// Keys as rounded `<kbd>` keycaps: "Ctrl+Shift+O" is one chord, ", " separates keys that do
/// things in turn ("Tab, ← / →"), " / " alternatives ("Ctrl+O / Ctrl+N"). A bare "," or "/" is
/// a key ("Ctrl+,").
pub fn kbd_chord(keys: &str, p: &Palette) -> Div {
    let keys = &crate::keys::chord(keys);
    let mut row = div().flex().flex_wrap().items_center().gap(px(6.));
    for (gi, group) in keys.split(", ").enumerate() {
        if gi > 0 {
            row = row.child(
                div()
                    .text_size(theme::fs(11.))
                    .text_color(p.text_3)
                    .child(","),
            );
        }
        let mut g_div = div().row(4.);
        for (ai, alt) in group.split(" / ").enumerate() {
            if ai > 0 {
                g_div = g_div.child(
                    div()
                        .text_size(theme::fs(11.))
                        .text_color(p.text_3)
                        .child("/"),
                );
            }
            let mut chord = div().row(3.);
            for (ki, key) in alt.trim().split('+').enumerate() {
                if ki > 0 {
                    chord = chord.child(
                        div()
                            .text_size(theme::fs(10.))
                            .text_color(p.text_3)
                            .child("+"),
                    );
                }
                chord = chord.child(
                    div()
                        .px(px(7.))
                        .py(px(3.))
                        .rounded(theme::r(6.))
                        .bg(p.raise_2)
                        .border_1()
                        .border_color(p.line_2)
                        .shadow(vec![gpui_kit::BoxShadow {
                            color: gpui_kit::black().opacity(if p.dark { 0.35 } else { 0.10 }),
                            offset: gpui_kit::point(px(0.), px(1.)),
                            blur_radius: px(0.),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                        .font_family(theme::font_mono())
                        .text(11., 13.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(key.trim().to_owned()),
                );
            }
            g_div = g_div.child(chord);
        }
        row = row.child(g_div);
    }
    row
}

/// `.c-chk`: the square 18 px tick box of Settings (both looks); ticked, the tab colour and a
/// check.
pub fn check_square(on: bool, p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .size(px(18.))
        .rounded(theme::r(5.))
        .middle()
        .map(|d| {
            if on {
                d.bg(p.k).child(theme::svg_icon("check", 12., p.k_ink))
            } else {
                d.bg(field_bg(p)).border(px(1.5)).border_color(p.text_3)
            }
        })
}

/// `.c-seg`: a segmented choice, each item as wide as its words; a press on another item runs
/// `on_pick(value)` (a page's `cx.listener`).
pub fn choice<T: Copy + PartialEq + 'static>(
    id: &str,
    items: &[(T, &str)],
    now: T,
    p: &Palette,
    on_pick: impl Fn(T) -> OnClick,
) -> Div {
    let mut d = segmented(p);
    for (i, (v, label)) in items.iter().enumerate() {
        let on = *v == now;
        let item = segment(SharedString::from(format!("{id}-{i}")), *label, on, p);
        d = d.child(if on { item } else { item.on_click(on_pick(*v)) });
    }
    d
}

/// The frame of `.c-seg` (for a choice built by hand: put [`segment`]s in it).
pub fn segmented(p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .gap(px(2.))
        .p(px(3.))
        .rounded(theme::r(9.))
        .bg(p.raise_2)
}

/// `.c-seg button`: one item of a segmented choice; attach the click to the others.
pub fn segment(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    on: bool,
    p: &Palette,
) -> Stateful<Div> {
    let on_bg = if p.dark { p.raise_3 } else { gpui_kit::white() };
    let hover = p.text;
    let id: SharedString = id.into();
    div()
        .named(id.clone())
        .flex_shrink_0()
        .min_h(px(26.))
        .py(px(4.))
        .px(px(11.))
        .middle()
        .rounded(theme::r(6.))
        .whitespace_nowrap()
        .text(12.5, 17.)
        .font_weight(FontWeight::MEDIUM)
        .map(|d| {
            if on {
                d.bg(on_bg).text_color(p.text).shadow(vec![
                    gpui_kit::BoxShadow {
                        color: gpui_kit::black().opacity(0.14),
                        offset: gpui_kit::point(px(0.), px(1.)),
                        blur_radius: px(2.),
                        spread_radius: px(0.),
                        inset: false,
                    },
                    gpui_kit::BoxShadow {
                        color: p.line,
                        offset: gpui_kit::point(px(0.), px(0.)),
                        blur_radius: px(0.),
                        spread_radius: px(1.),
                        inset: false,
                    },
                ])
            } else {
                d.text_color(p.text_2)
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.text_color(hover))
            }
        })
        .child(text.into())
}

/// `.c-btn`: a quiet 30 px button with an optional Lucide icon; attach the click.
pub fn button(
    id: impl Into<SharedString>,
    icon: Option<&'static str>,
    text: impl Into<SharedString>,
    p: &Palette,
) -> Stateful<Div> {
    button_if(id, icon, text, true, p)
}

/// [`button`], half seen and without pointer or hover when there is nothing to do (no port
/// typed, nothing listening yet); attach the click only when `enabled`.
pub fn button_if(
    id: impl Into<SharedString>,
    icon: Option<&'static str>,
    text: impl Into<SharedString>,
    enabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (bg, hover) = (p.raise_2, p.raise_3);
    let press = crate::views::dialogs::press_shade(bg, hover, p);
    let id: SharedString = id.into();
    div()
        .named(id.clone())
        .flex_shrink_0()
        .h(px(30.))
        .px(px(12.))
        .row(7.)
        .rounded(theme::r(7.))
        .bg(bg)
        .border_1()
        .border_color(p.line_2)
        .whitespace_nowrap()
        .text(12.5, 15.)
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .map(|d| {
            if enabled {
                d.cursor_pointer().key_stop()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
            } else {
                d.opacity(0.5)
            }
        })
        .when_some(icon, |d, i| d.child(theme::svg_icon_inherit(i, 16.)))
        .child(text.into())
}

/// `.c-x`: a quiet 28 px icon button (×, a bin, «Вернуть как было») with its label as a
/// tooltip; attach the click.
pub fn x_btn(
    id: impl Into<SharedString>,
    icon: &'static str,
    label: impl Into<SharedString>,
    p: &Palette,
) -> Stateful<Div> {
    let (hover_bg, hover_fg) = (p.raise_2, p.text);
    let id: SharedString = id.into();
    div()
        .named(id.clone())
        .flex_shrink_0()
        .size(px(28.))
        .rounded(theme::r(6.))
        .middle()
        .text_color(p.text_3)
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .child(theme::svg_icon_inherit(icon, 16.))
        .tooltip(tip(label.into()))
}

/// The quiet icon buttons ([`x_btn`]) at the end of a row: the last icon, not the empty part of
/// its button, ends on the line of the other rows' controls.
pub fn acts() -> Div {
    div().row(2.).mr(px(-6.))
}

/// A quiet icon button inside a field, at its right end: × that empties it, or open.
pub fn field_btn(
    id: impl Into<SharedString>,
    glyph: &'static str,
    label: &str,
    p: &Palette,
) -> gpui_kit::Stateful<Div> {
    let id: SharedString = id.into();
    crate::views::dialogs::icon_button(
        id.clone(),
        theme::svg_icon_inherit(glyph, if glyph == "x" { 12. } else { 16. }),
        22.,
        28.,
        6.,
        p.text_3,
        p.text,
        p,
    )
    .debug_selector(move || id.to_string())
    .tooltip(tip(label.to_owned()))
}

/// A text box with a button of its own ([`field_btn`]) at its right end, over the box.
pub fn with_btn(boxed: Div, btn: Option<impl IntoElement>) -> Div {
    div().relative().flex_shrink_0().child(boxed).when_some(btn, |d, b| {
        d.child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(px(4.))
                .flex()
                .items_center()
                .child(b),
        )
    })
}

/// `.c-path`: the one folder control: the folder in a field with a folder icon («Не выбрана»
/// when there is none) and «Обзор…» (`browse`); where the folder may be empty, × inside the
/// field while there is one (`clear`). Use it through `SettingsView::folder_row`.
pub fn folder_control(
    id: &str,
    path: Option<&str>,
    browse: OnClick,
    clear: Option<OnClick>,
    p: &Palette,
) -> Div {
    path_control(
        id,
        "folder",
        path,
        L("Not chosen", "Не выбрана"),
        browse,
        clear
            .filter(|_| path.is_some())
            .map(|f| (f, "x", L("Turn off", "Выключить"))),
        p,
    )
}

/// [`folder_control`] for a folder that is always there (the log's): the button inside the field
/// opens it in Explorer (`open`) instead of clearing it.
pub fn folder_control_open(
    id: &str,
    path: &str,
    browse: OnClick,
    open: OnClick,
    p: &Palette,
) -> Div {
    path_control(
        id,
        "folder",
        Some(path),
        "",
        browse,
        Some((open, "folder-open", L("Open the folder", "Открыть папку"))),
        p,
    )
}

/// The file sibling of [`folder_control`] (a program, a python.exe): the file in a field with a
/// file icon (`empty` says what no file means: «Находится сам») and «Обзор…» (`browse`); where no
/// file is allowed, × inside the field while there is one (`clear`, with its tooltip).
pub fn file_control(
    id: &str,
    path: Option<&str>,
    empty: &str,
    browse: OnClick,
    clear: Option<(OnClick, &str)>,
    p: &Palette,
) -> Div {
    let clear = clear
        .filter(|_| path.is_some())
        .map(|(f, label)| (f, "x", label));
    path_control(id, "file", path, empty, browse, clear, p)
}

/// The width of a field that holds a path, with the button after it.
const PATH_W: f32 = 360.;

/// `.c-path` with its icon, what an empty one says and its tail: a quiet icon button (×, or
/// open) inside the field, only when there is one. So the button always ends the row, and the
/// paths of a card line up.
fn path_control(
    id: &str,
    icon: &'static str,
    path: Option<&str>,
    empty: &str,
    browse: OnClick,
    tail: Option<(OnClick, &'static str, &str)>,
    p: &Palette,
) -> Div {
    let tail = tail.map(|(f, glyph, label)| {
        let which = if glyph == "x" { "clear" } else { glyph };
        field_btn(format!("{id}-{which}"), glyph, label, p).on_click(f)
    });
    let pick = if icon == "file" {
        L("Choose file…", "Выбрать файл…")
    } else {
        L("Choose folder…", "Выбрать папку…")
    };
    // What an empty field says may be a path too (the Python that was found).
    let whole = path.or(Some(empty).filter(|e| e.contains(['\\', '/'])));
    let value = div()
        .id(SharedString::from(format!("{id}-path")))
        .rest()
        .h(px(30.))
        .row(8.)
        .pl(px(10.))
        .pr(px(if tail.is_some() { 4. } else { 10. }))
        .rounded(theme::r(7.))
        .border_1()
        .border_color(p.line_2)
        .text_size(theme::fs(12.5))
        .map(|d| match path {
            Some(_) => d.bg(field_bg(p)).text_color(p.text),
            None => d.border_dashed().text_color(p.text_3),
        })
        .child(theme::svg_icon(icon, 16., p.text_3))
        .child(
            div()
                .id(SharedString::from(format!("{id}-path-text")))
                .rest()
                .truncate()
                .child(path.map_or_else(|| empty.to_owned(), str::to_owned))
                .when_some(whole, |d, f| d.tooltip(tip(f.to_owned()))),
        )
        .children(tail);
    div()
        .flex_shrink_0()
        .w(px(PATH_W))
        .row(6.)
        .child(value)
        .child(
            button(SharedString::from(format!("{id}-pick")), None, pick, p)
                .on_click(browse),
        )
}

/// The room a [`num_box`] keeps for the number, whatever its unit: seven digits.
pub const NUM_ROOM: f32 = 64.;

/// `.c-num`: a number box at least 140 px wide (more at a larger text size) with its unit inside
/// on the right; what empty means («без предела») is the box's placeholder. A long unit makes the
/// box wider, never the number narrower (issue #23: «торрентов сразу» left room for less than
/// one digit). A press anywhere in it puts the caret in it. Use it through
/// `SettingsView::num_row`.
pub fn num_box(
    state: &Entity<InputState>,
    focus: FocusHandle,
    focused: bool,
    bad: bool,
    unit: &str,
    disabled: bool,
    p: &Palette,
) -> Div {
    num_box_saying(state, focus, focused, bad, unit, "", disabled, p)
}

/// [`num_box`] that also makes room for `empty`, its placeholder («без предела», "as long as it
/// takes"), so it reads whole beside the unit.
#[allow(clippy::too_many_arguments)]
pub fn num_box_saying(
    state: &Entity<InputState>,
    focus: FocusHandle,
    focused: bool,
    bad: bool,
    unit: &str,
    empty: &str,
    disabled: bool,
    p: &Palette,
) -> Div {
    let h = (f32::from(theme::fs(13.)) + 17.).max(30.);
    let scale = text_scale();
    let id = state.entity_id();
    let input = Input::new(state)
        .appearance(false)
        .bordered(false)
        .disabled(disabled)
        .h(px(h - 2.))
        .px_0()
        .text_size(theme::fs(13.));
    div()
        .debug_selector(move || format!("set-num-box-{id}"))
        .flex_shrink_0()
        .min_w(px(140. * scale))
        .h(px(h))
        .px(px(10.))
        .row(6.)
        .rounded(theme::r(7.))
        .bg(field_bg(p))
        .border_1()
        .border_color(if bad {
            p.red
        } else if focused {
            p.text_3
        } else {
            p.line_2
        })
        .text_size(theme::fs(13.))
        .text_color(p.text)
        .cursor_text()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            if !disabled {
                window.focus(&focus, cx);
            }
        })
        .child(
            div()
                .flex_1()
                .min_w(px(NUM_ROOM * scale))
                .col()
                .child(input)
                // The placeholder again, unseen and no higher than nothing: the box takes its
                // width.
                .when(!empty.is_empty(), |d| {
                    d.child(
                        div()
                            .h_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(theme::fs(13.))
                            .child(empty.to_owned()),
                    )
                }),
        )
        .when(!unit.is_empty(), |d| {
            d.child(
                div()
                    .debug_selector(move || format!("set-num-unit-{id}"))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(unit.to_owned()),
            )
        })
}

/// The colour of a row's warning ([`Row::warn`]): amber, a shade darker on light themes so 12 px
/// text stays readable.
pub fn warn_color(p: &Palette) -> Hsla {
    if p.dark {
        p.amber
    } else {
        theme::mix(p.amber, gpui_kit::black(), 0.72)
    }
}

/// A one-line text box in the look of [`num_box`] (a name, an address): `width` px, or the room
/// left (None). A press anywhere in it puts the caret in it.
pub fn text_box(
    state: &Entity<InputState>,
    focus: FocusHandle,
    focused: bool,
    bad: bool,
    width: Option<f32>,
    p: &Palette,
) -> Div {
    text_box_inert(state, focus, focused, bad, width, false, p)
}

/// [`text_box`] that takes no text while `inert` (the box of a dependent row whose switch is
/// off: [`Row::sub`] dims it, this keeps the caret out).
pub fn text_box_inert(
    state: &Entity<InputState>,
    focus: FocusHandle,
    focused: bool,
    bad: bool,
    width: Option<f32>,
    inert: bool,
    p: &Palette,
) -> Div {
    let h = (f32::from(theme::fs(13.)) + 17.).max(30.);
    div()
        .map(|d| match width {
            Some(w) => d.flex_shrink_0().w(px(w * text_scale())),
            None => d.flex_1().min_w(px(120.)),
        })
        .h(px(h))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(theme::r(7.))
        .bg(field_bg(p))
        .border_1()
        .border_color(if bad {
            p.red
        } else if focused {
            p.text_3
        } else {
            p.line_2
        })
        .text_size(theme::fs(13.))
        .text_color(p.text)
        .cursor_text()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            if !inert {
                window.focus(&focus, cx);
            }
        })
        .child(
            div().rest().child(
                Input::new(state)
                    .appearance(false)
                    .bordered(false)
                    .disabled(inert)
                    .h(px(h - 2.))
                    .px_0()
                    .text_size(theme::fs(13.)),
            ),
        )
}

/// `.c-ta`: the frame of a `Textarea` in a wide row (the field's colour, mono 12 px).
pub fn text_area(focused: bool, bad: bool, p: &Palette) -> Div {
    div()
        .w_full()
        .rounded(theme::r(7.))
        .bg(field_bg(p))
        .border_1()
        .border_color(if bad {
            p.red
        } else if focused {
            p.text_3
        } else {
            p.line_2
        })
        // The text editor has 10 px of its own.
        .px(px(1.))
        .py(px(4.))
        .text_size(theme::fs(12.))
        .text_color(p.text)
        .font_family(theme::font_mono())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// The chevron of a row that leads to a page.
pub fn chevron(p: &Palette) -> Div {
    theme::svg_icon("chevron-right", 16., p.text_3)
}
