//! Alt and the menu bar, as in every program of Windows: Alt pressed and let go lights the first
//! menu, ← and → walk along the bar, ↓ or Enter opens a menu, its first letter does it at once, Esc
//! or Alt leaves. A bar the layout hides comes for that long. F10 is the same key.
//!
//! Only Alt alone counts. Alt+Shift turns the keyboard to the other language all day long, Alt+Tab
//! leaves the window, Alt+↑ moves a download: none of them may touch the bar, in whatever order the
//! keys come up.

use gpui_kit::{
    Context, FocusHandle, InteractiveElement, KeyDownEvent, Modifiers, StatefulInteractiveElement,
    Window,
};

use super::{ClassicView, title::Menu};

/// Whether Alt is being pressed alone.
#[derive(Debug, Default)]
pub(super) struct AltTap {
    down: bool,
    /// Something else came with it: this press of Alt says nothing, up to the last key.
    spoiled: bool,
}

impl AltTap {
    /// The keys held changed to `m`; true once Alt went down and came up with nothing else.
    pub fn change(&mut self, m: Modifiers) -> bool {
        if !m.modified() {
            let was = std::mem::take(self);
            return was.down && !was.spoiled;
        }
        let alone = m == Modifiers { alt: true, ..Modifiers::default() };
        self.down |= alone;
        self.spoiled |= !alone;
        false
    }

    /// A key, a press of the mouse, or another window while Alt was down.
    pub fn spoil(&mut self) {
        self.spoiled |= self.down;
    }

    /// The window lost the keyboard: Alt comes up somewhere else.
    pub fn forget(&mut self) {
        *self = AltTap::default();
    }
}

/// The bar while the keys walk along it.
pub(super) struct Walk {
    pub at: Menu,
    /// What had the keyboard before.
    back: Option<FocusHandle>,
}

impl ClassicView {
    /// The menu lit by the keys.
    pub(super) fn walks_at(&self) -> Option<Menu> {
        self.walk.as_ref().map(|w| w.at)
    }

    /// Alt alone, or F10: into the bar, or out of it again.
    pub(super) fn toggle_walk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A Mac has its menus at the top of the screen, and Alt types there.
        if cfg!(target_os = "macos") || self.model.read(cx).modal_open() {
            return;
        }
        if self.close_bar(window, cx) || self.leave_walk(window, cx) {
            return;
        }
        // Over an open menu of a row or a button Alt puts that away, and nothing more.
        if self.row_menu.as_ref().is_some_and(|m| m.is_open()) {
            self.close_row_menu(window, cx);
            return;
        }
        if !self.menus_shown(cx) {
            self.menu_peek = true;
        }
        self.walk = Some(Walk {
            at: Menu::File,
            back: window.focused(cx),
        });
        window.focus(&self.bar_focus, cx);
        cx.notify();
    }

    /// Out of the bar, the keyboard back where it was; false when the keys were not in it.
    pub(super) fn leave_walk(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(walk) = self.walk.take() else {
            return false;
        };
        self.menu_peek = false;
        let back = walk.back.unwrap_or_else(|| self.table_focus.clone());
        window.focus(&back, cx);
        cx.notify();
        true
    }

    /// A key in the lit bar.
    fn walk_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.walks_at() else { return };
        let k = &ev.keystroke;
        if k.modifiers.modified() {
            return;
        }
        match k.key.as_str() {
            "left" | "right" => {
                if let Some(w) = &mut self.walk {
                    w.at = at.beside(k.key == "right");
                }
            }
            "down" | "up" | "enter" | "space" => self.open_walked(at, window, cx),
            _ => {
                let Some(typed) = crate::views::jump::letter(k) else {
                    return;
                };
                match at.by_letter(&typed) {
                    Some((menu, true)) => self.open_walked(menu, window, cx),
                    // Two begin with it: the light goes to the next one, Enter opens.
                    Some((menu, false)) => {
                        if let Some(w) = &mut self.walk {
                            w.at = menu;
                        }
                    }
                    None => return,
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn open_walked(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        self.walk = None;
        self.open_bar(menu, true, window, cx);
    }

    /// The names of the menus take the keys while they are lit.
    pub(super) fn walkable<E: InteractiveElement + StatefulInteractiveElement>(
        &self,
        bar: E,
        cx: &mut Context<Self>,
    ) -> E {
        bar.track_focus(&self.bar_focus)
            .on_key_down(cx.listener(Self::walk_key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers {
        control: false,
        alt: false,
        shift: false,
        platform: false,
        function: false,
    };
    const ALT: Modifiers = Modifiers { alt: true, ..NONE };
    const SHIFT: Modifiers = Modifiers { shift: true, ..NONE };
    const BOTH: Modifiers = Modifiers { alt: true, shift: true, ..NONE };

    /// Whether any of the changes is a press of Alt alone.
    fn tap(changes: &[Modifiers]) -> bool {
        let mut a = AltTap::default();
        let said: Vec<bool> = changes.iter().map(|m| a.change(*m)).collect();
        said.contains(&true)
    }

    #[test]
    fn only_alt_alone_is_a_press_of_alt() {
        assert!(tap(&[ALT, NONE]));
        assert!(!tap(&[NONE]) && !tap(&[SHIFT, NONE]));
        // The keyboard's other language, in the four orders the keys can come and go.
        for keys in [[ALT, BOTH, ALT, NONE], [ALT, BOTH, SHIFT, NONE], [SHIFT, BOTH, ALT, NONE], [SHIFT, BOTH, SHIFT, NONE]] {
            assert!(!tap(&keys), "{keys:?}");
        }
        // AltGr is Ctrl+Alt.
        let gr = Modifiers { control: true, ..ALT };
        assert!(!tap(&[gr, NONE]) && !tap(&[gr, ALT, NONE]));
    }

    #[test]
    fn a_key_or_another_window_takes_alt_away() {
        let mut a = AltTap::default();
        a.change(ALT);
        a.spoil();
        assert!(!a.change(NONE), "Alt+↑");
        // The next one counts again.
        a.change(ALT);
        assert!(a.change(NONE));
        // Alt+Tab: it comes up in another window, and a later Ctrl here is only a Ctrl.
        a.change(ALT);
        a.forget();
        assert!(!a.change(Modifiers { control: true, ..NONE }) && !a.change(NONE));
        // A key without Alt spoils nothing.
        a.spoil();
        a.change(ALT);
        assert!(a.change(NONE));
    }

    #[test]
    fn a_letter_finds_its_menu() {
        use crate::i18n::{Lang, TEST_LOCK, set_lang};
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        assert_eq!(Menu::File.by_letter("в"), Some((Menu::View, true)));
        assert_eq!(Menu::View.by_letter("Ф"), Some((Menu::File, true)));
        // On the Latin letters of the same keyboard: the English name.
        assert_eq!(Menu::File.by_letter("h"), Some((Menu::Help, true)));
        assert_eq!(Menu::File.by_letter("ы"), None);
        set_lang(Lang::En);
        assert_eq!(Menu::File.by_letter("e"), Some((Menu::Edit, true)));
        // Torrent and Tools: one after the other.
        assert_eq!(Menu::File.by_letter("t"), Some((Menu::Torrent, false)));
        assert_eq!(Menu::Torrent.by_letter("t"), Some((Menu::Tools, false)));
        assert_eq!(Menu::Tools.by_letter("t"), Some((Menu::Torrent, false)));
        assert_eq!(Menu::Help.beside(true), Menu::File);
        assert_eq!(Menu::File.beside(false), Menu::Help);
    }
}
