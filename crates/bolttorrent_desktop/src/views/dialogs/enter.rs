//! Enter in a dialog: the button it is all about. Ticks are Space's.

use gpui_kit::{App, FocusHandle, KeyDownEvent, Window, actions};

use crate::theme;

actions!(
    bolttorrent_dialog,
    [
        /// Enter while a tick of the dialog has the focus (`from_tick`). The dialog presses its
        /// main button; one that would delete for good does not listen.
        PressMain
    ]
);

/// A key on a tick (`dialogs::check`): Space ticks it, as GPUI turns it into a click. Enter means
/// the dialog, whether Tab led here or the tick was just pressed with the mouse.
pub fn from_tick(e: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    let k = &e.keystroke;
    if k.key != "enter" || k.modifiers.modified() {
        return;
    }
    window.prevent_default();
    cx.stop_propagation();
    if !e.is_held {
        window.dispatch_action(Box::new(PressMain), cx);
    }
}

/// Whether this key is the Enter that presses the main button of the dialog `card`: opened and
/// Enter, whatever was ticked with the mouse meanwhile. Who walks with Tab presses the control the
/// walk has reached, a box keeps its own Enter (`typing`), and a key still held since it opened the
/// dialog presses nothing.
pub fn presses(e: &KeyDownEvent, card: &FocusHandle, typing: bool, window: &Window) -> bool {
    let k = &e.keystroke;
    k.key == "enter"
        && !k.modifiers.modified()
        && !e.is_held
        && !typing
        && (!theme::walking() || card.is_focused(window))
}
