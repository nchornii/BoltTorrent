//! The keyboard on the screen: what Tab stops at, how the stop is shown, and how a list follows its cursor.

use super::*;

thread_local! {
    /// The palette's third grey, for `key_wash` (`KeyStop`'s builders have no palette at hand);
    /// set with the palette.
    pub(super) static KEY_INK: std::cell::Cell<Hsla> =
        const { std::cell::Cell::new(gpui_kit::hsla(0., 0., 0.6, 1.)) };
    /// The accent of a menu's check, for `menu_icon`, which has no palette at hand either.
    pub(super) static TICK: std::cell::Cell<Hsla> =
        const { std::cell::Cell::new(gpui_kit::hsla(0., 0., 0.6, 1.)) };
    /// Somebody walks the window with Tab: its last press has not been followed by one of the
    /// pointer's buttons.
    static WALKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Watches for Tab (before the key does its work, so that the stop it reaches is drawn at once).
pub fn watch_tab(cx: &mut gpui_kit::App) {
    cx.intercept_keystrokes(|e, _, _| {
        let m = &e.keystroke.modifiers;
        if e.keystroke.key == "tab" && !m.alt && !m.control && !m.platform {
            WALKING.with(|w| w.set(true));
        }
    })
    .detach();
}

/// Whether the keyboard's place is shown: only to somebody who walks the window with Tab. A
/// control pressed with the pointer, or a shortcut pressed after that, shows nothing: no box
/// stands around what is picked (the owner's word, round 25).
pub fn walking() -> bool {
    WALKING.with(std::cell::Cell::get)
}

/// The pointer pressed: the walk with Tab is over.
pub fn end_walk(window: &mut gpui_kit::Window) {
    if WALKING.with(|w| w.replace(false)) {
        window.refresh();
    }
}

/// The keyboard's place for who walks with Tab: a wash of grey over the control's own face, no
/// ring. The middle grey shows on every ground and on the accent alike.
pub fn key_wash(s: gpui_kit::StyleRefinement) -> gpui_kit::StyleRefinement {
    use gpui_kit::Styled as _;
    if !walking() {
        return s;
    }
    // An inner shadow whose hole lies far away covers all of the face, its corners too.
    s.shadow(vec![BoxShadow {
        color: KEY_INK.with(std::cell::Cell::get).opacity(0.38),
        offset: point(px(20_000.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(0.),
        inset: true,
    }])
}

/// The ground of a picked card, as of a picked row: a stronger grey. The check on it has the
/// accent (round 25: no frames round what is chosen, and no coloured fields).
pub fn picked_bg(p: &Palette) -> Hsla {
    p.raise_3
}

/// `picked_bg` as it looks over `under`, opaque: for a picked card that lies over something else
/// (files dragged over the list), which must not show through it.
pub fn picked_over(p: &Palette, under: Hsla) -> Hsla {
    over(picked_bg(p), under)
}

/// The edge of a text box or a list of choices: a shade stronger while it is open or typed
/// into. The cursor tells the rest.
pub fn field_edge(on: bool, p: &Palette) -> Hsla {
    if on { p.text_3 } else { p.line_2 }
}

thread_local! {
    /// Where the control Tab has just reached stands, told by `KeyStop::key_spot` as its key
    /// comes up, for the scroll area around it (`key_scroll`).
    static KEY_SPOT: std::cell::Cell<Option<gpui_kit::Bounds<Pixels>>> =
        const { std::cell::Cell::new(None) };
}

/// Where Tab has just arrived, once (tests ask which control that is).
#[cfg(test)]
pub fn key_spot_take() -> Option<gpui_kit::Bounds<Pixels>> {
    LAST_SPOT.with(std::cell::Cell::take)
}

#[cfg(test)]
thread_local! {
    static LAST_SPOT: std::cell::Cell<Option<gpui_kit::Bounds<Pixels>>> =
        const { std::cell::Cell::new(None) };
}

/// Round 13, idea 10, «the whole window by keyboard».
pub trait KeyStop:
    gpui_kit::InteractiveElement + gpui_kit::ParentElement + Sized + 'static
{
    /// What takes a click is a Tab stop: Enter and Space press it (GPUI turns them into a
    /// click), and who walks with Tab sees where they are by a wash over its face (`key_wash`).
    fn key_stop(self) -> Self {
        self.tab_index(0).focus_visible(key_wash).key_spot()
    }

    /// Says where it stands when Tab brings the focus to it or into it, so the scroll area
    /// around it can bring it into sight. The innermost one speaks. Its tooltip, if it has one,
    /// comes as soon as `views::tip` says.
    fn key_spot(mut self) -> Self {
        self.interactivity().tooltip_show_delay(crate::views::tip::delay());
        let at = std::rc::Rc::new(std::cell::Cell::new(None));
        let seen = at.clone();
        self.child(
            gpui_kit::canvas(move |b, _, _| seen.set(Some(b)), |_, _, _, _| {})
                .cover(),
        )
        .on_key_up(move |e, _, _| {
            if e.keystroke.key == "tab" && KEY_SPOT.with(|k| k.get().is_none()) {
                KEY_SPOT.with(|k| k.set(at.get()));
                #[cfg(test)]
                LAST_SPOT.with(|k| k.set(at.get()));
            }
        })
    }

    /// A scroll area (`handle` is its own): what Tab reaches in it comes into sight.
    fn key_scroll(self, handle: &gpui_kit::ScrollHandle) -> Self {
        let handle = handle.clone();
        self.on_key_up(move |e, window, _| {
            if e.keystroke.key != "tab" {
                return;
            }
            let Some(at) = KEY_SPOT.with(std::cell::Cell::get) else {
                return;
            };
            let view = handle.bounds();
            let y = scroll_to_show(
                (view.top().as_f32(), view.bottom().as_f32()),
                (at.top().as_f32(), at.bottom().as_f32()),
                handle.offset().y.as_f32(),
                handle.max_offset().y.as_f32(),
            );
            if let Some(y) = y {
                handle.set_offset(point(handle.offset().x, px(y)));
                window.refresh();
            }
        })
    }

    /// The window's root: the next Tab starts afresh, and a press of the pointer ends the walk.
    fn key_root(self) -> Self {
        self.on_key_up(|_, _, _| KEY_SPOT.with(|k| k.set(None)))
            .capture_any_mouse_down(|_, window, _| end_walk(window))
    }
}

/// Tab stands on a whole list (or a chart) that has no row to show it on: a light wash over it.
pub fn list_wash(on: bool) -> Option<gpui_kit::Div> {
    use gpui_kit::Styled as _;
    (on && walking()).then(|| {
        gpui_kit::div()
            .absolute()
            .inset_0()
            .bg(KEY_INK.with(std::cell::Cell::get).opacity(0.1))
    })
}

/// Tab stands on a strip of text tabs: a wash behind the open one, a little outside its words.
pub fn tab_wash(on: bool) -> Option<gpui_kit::Div> {
    use gpui_kit::Styled as _;
    (on && walking()).then(|| {
        gpui_kit::div()
            .absolute()
            .left(px(-4.))
            .right(px(-4.))
            .top(px(-4.))
            .bottom(px(2.))
            .rounded(r(5.))
            .bg(KEY_INK.with(std::cell::Cell::get).opacity(0.38))
    })
}

impl KeyStop for gpui_kit::Stateful<gpui_kit::Div> {}

impl KeyStop for gpui_kit::Div {}

/// The offset that shows `at` in `view` (top and bottom, in the window) with a little air, from
/// the offset `now` (0 at the top, down to `-max`); None when it is in sight already.
pub(crate) fn scroll_to_show(view: (f32, f32), at: (f32, f32), now: f32, max: f32) -> Option<f32> {
    const AIR: f32 = 12.;
    if view.1 <= view.0 {
        return None;
    }
    let by = if at.0 < view.0 + AIR {
        view.0 + AIR - at.0
    } else if at.1 > view.1 - AIR {
        // Of one taller than the view, its top.
        (view.1 - AIR - at.1).max(view.0 + AIR - at.0)
    } else {
        return None;
    };
    let y = (now + by).clamp(-max.max(0.), 0.);
    ((y - now).abs() > 0.5).then_some(y)
}
