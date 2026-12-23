//! The menus of the layout as they come and go: the row menu and the menus of the header, the
//! sidebar, the status bar and the speed limits (one at a time, in `ClassicView::row_menu`),
//! and the menu bar's (`ClassicView::bar`). gpui-component draws the menu itself; this keeps
//! it on screen while it leaves, drops it in from the side it opens on (`motion::drop` over
//! POP_IN, back over POP_OUT), and lets the keys skip the motion: a menu opened or closed with
//! the keys comes and goes at once.

use gpui_kit::component::menu::PopupMenu;
use gpui_kit::{
    Anchor, AnyElement, Context, DispatchPhase, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, Styled as _, Subscription,
    Window, anchored, canvas, deferred, div, prelude::FluentBuilder as _, px,
};

use crate::{motion, theme};

use super::ClassicView;

/// Tags of the menus in the row menu's place: any menu, and those whose button opens and closes
/// them (the speed limits, the search box's conditions, the toolbar's rest).
pub(super) const MENU: usize = 0;
pub(super) const LIMITS: usize = 1;
pub(super) const FIND: usize = 3;
pub(super) const MORE: usize = 4;

/// A menu on screen, or on its way out.
pub(super) struct Shown {
    pub menu: Entity<PopupMenu>,
    /// Where it opens, and the corner of the menu that sits there: a top corner opens
    /// downward, a bottom one upward.
    at: Point<Pixels>,
    corner: Anchor,
    /// What it belongs to (in the menu bar: which menu).
    pub tag: usize,
    /// The torrent whose row it is the menu of.
    pub row: Option<String>,
    presence: motion::Presence,
    open: bool,
    /// The keys moved last in it: it goes at once.
    kbd: bool,
    _sub: Subscription,
}

impl Shown {
    pub fn new(
        menu: Entity<PopupMenu>,
        at: Point<Pixels>,
        corner: Anchor,
        tag: usize,
        by_keys: bool,
        sub: Subscription,
    ) -> Self {
        Shown {
            menu,
            at,
            corner,
            tag,
            row: None,
            // Opened with the keys it is simply there.
            presence: if by_keys {
                motion::Presence::shown()
            } else {
                motion::Presence::default()
            },
            open: true,
            kbd: by_keys,
            _sub: sub,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Another menu in its place, without a new entrance: the menu bar's neighbours.
    pub fn swap(
        &mut self,
        menu: Entity<PopupMenu>,
        at: Point<Pixels>,
        tag: usize,
        sub: Subscription,
    ) {
        self.menu = menu;
        self.at = at;
        self.tag = tag;
        self._sub = sub;
    }

    /// The keys close it (Esc): it goes at once.
    pub fn keys_close(&mut self) {
        self.kbd = true;
    }

    /// Starts its exit; `true` when it should go at once instead (the keys closed it).
    pub fn close(&mut self) -> bool {
        self.open = false;
        self.kbd
    }

    fn up(&self) -> bool {
        matches!(
            self.corner,
            Anchor::BottomLeft | Anchor::BottomRight | Anchor::BottomCenter
        )
    }
}

/// About how tall a menu of `items` lines and `seps` separators is, in the user's text size:
/// enough to tell whether it fits under the pointer.
pub(super) fn height_of(items: usize, seps: usize) -> f32 {
    let s = theme::fs(16.).as_f32() / 16.;
    (items as f32 * 30. + seps as f32 * 9. + 10.) * s
}

/// The corner of a menu about `h` px high that opens at `at` in a window `vh` high: it hangs
/// down from the pointer, or stands on it when there is no room below, as Windows' own menus.
pub(super) fn corner_at(at: Point<Pixels>, h: f32, vh: f32) -> Anchor {
    let y = at.y.as_f32();
    if y + h > vh - 8. && y - h >= 8. {
        Anchor::BottomLeft
    } else {
        Anchor::TopLeft
    }
}

/// The menu in `slot` this frame, drawn above the layout; `None` once it has gone (the slot is
/// emptied then). `bar`: a menu of the menu bar, where ← and → move to its neighbours.
pub(super) fn draw(
    this: &mut ClassicView,
    slot: fn(&mut ClassicView) -> &mut Option<Shown>,
    id: &'static str,
    bar: bool,
    window: &mut Window,
    cx: &mut Context<ClassicView>,
) -> Option<AnyElement> {
    let s = slot(this).as_mut()?;
    let Some(v) = s
        .presence
        .tick(s.open, motion::POP_IN, motion::POP_OUT, window, cx)
    else {
        *slot(this) = None;
        return None;
    };
    let up = s.up();
    let leaving = !s.open;
    // Any move of the pointer hands the menu back to the mouse.
    let view = cx.weak_entity();
    let watch = canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    let _ = view.update(cx, |this, _| {
                        if let Some(s) = slot(this).as_mut() {
                            s.kbd = false;
                        }
                    });
                }
            });
        },
    )
    .absolute()
    .size_0();
    let body = div()
        .id(id)
        .relative()
        .capture_key_down(cx.listener(move |this, _: &KeyDownEvent, _, _| {
            if let Some(s) = slot(this).as_mut() {
                s.kbd = true;
            }
        }))
        .when(bar, |d| {
            d.on_action(cx.listener(
                |this, _: &gpui_kit::base::actions::SelectLeft, window, cx| {
                    this.step_bar(false, window, cx)
                },
            ))
            .on_action(cx.listener(
                |this, _: &gpui_kit::base::actions::SelectRight, window, cx| {
                    this.step_bar(true, window, cx)
                },
            ))
        })
        .when(!leaving, |d| d.debug_selector(move || if bar { "bar-menu" } else { "row-menu" }.into()))
        .child(watch)
        .child(s.menu.clone())
        // On its way out it takes no clicks.
        .when(leaving, |d| d.child(div().absolute().inset_0().occlude()));
    Some(
        deferred(
            anchored()
                .anchor(s.corner)
                .position(s.at)
                .snap_to_window_with_margin(px(8.))
                .child(motion::drop(body, v, up)),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::point;

    #[test]
    fn a_menu_stands_on_the_pointer_only_without_room_below() {
        let at = |y: f32| point(px(100.), px(y));
        assert_eq!(corner_at(at(100.), 300., 820.), Anchor::TopLeft);
        assert_eq!(corner_at(at(700.), 300., 820.), Anchor::BottomLeft);
        // No room either way: down, and the window's edge moves it.
        assert_eq!(corner_at(at(200.), 600., 640.), Anchor::TopLeft);
    }
}
