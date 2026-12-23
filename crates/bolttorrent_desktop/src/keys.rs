//! The shortcuts as the computer writes them. The code names them one way, as Windows does:
//! `ctrl-shift-o` for a binding, "Ctrl+Shift+O" in words. On a Mac the same shortcut is ⌘ instead
//! of Ctrl and is written ⇧⌘O; a few that macOS keeps for itself (⌘H hides the app, ⇧⌘Q logs
//! out) or that its keyboards have no key for (Home, End, Shift+F10) move to others.

use gpui_kit::{Action, KeyBinding};

/// A key binding: `stroke` in the code's words, pressed as this computer's.
pub fn bind<A: Action>(stroke: &'static str, action: A, context: Option<&'static str>) -> KeyBinding {
    let stroke = if cfg!(target_os = "macos") {
        // Bound once, for the life of the program.
        &*of(stroke).leak()
    } else {
        stroke
    };
    KeyBinding::new(stroke, action, context)
}

/// The keystroke pressed here for one in the code's words.
pub fn of(stroke: &str) -> String {
    if cfg!(target_os = "macos") {
        mac::stroke(stroke)
    } else {
        stroke.to_owned()
    }
}

/// Words that name shortcuts ("Settings (Ctrl+,)"), as this computer writes them.
pub fn shown(text: &str) -> String {
    if cfg!(target_os = "macos") {
        mac::shown(text)
    } else {
        text.to_owned()
    }
}

/// A list of keys and nothing else ("Home / End", "Ctrl+A"), as this computer writes them.
pub fn chord(keys: &str) -> String {
    if cfg!(target_os = "macos") {
        mac::chord(keys)
    } else {
        keys.to_owned()
    }
}

/// The keys of a binding as this program writes them everywhere: "Del", "Alt+↑", "Ctrl+P".
pub fn written(b: &KeyBinding) -> Option<String> {
    let k = b.keystrokes().first()?.inner();
    if cfg!(target_os = "macos") {
        return Some(gpui_kit::component::kbd::Kbd::format(k));
    }
    let m = &k.modifiers;
    let mut out = String::new();
    for (on, word) in [(m.control, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            out.push_str(word);
        }
    }
    out.push_str(match k.key.as_str() {
        "delete" => "Del",
        "escape" => "Esc",
        "up" => "↑",
        "down" => "↓",
        "left" => "←",
        "right" => "→",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "space" => crate::i18n::L("Space", "Пробел"),
        key => {
            // "p" is P, "f2" is F2, "enter" is Enter.
            let mut c = key.chars();
            out.extend(c.next().into_iter().flat_map(char::to_uppercase));
            out.push_str(c.as_str());
            return Some(out);
        }
    });
    Some(out)
}

/// Keys one after another, for the tests: in the code's words, pressed as this computer's. The
/// keys of a text box are the kit's own: there End and Home stay themselves.
#[cfg(test)]
pub fn pressed(keys: &str) -> String {
    let one = |k: &str| match k {
        "home" | "end" | "shift-home" | "shift-end" => k.to_owned(),
        k => of(k),
    };
    keys.split(' ').map(one).collect::<Vec<_>>().join(" ")
}

#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
mod mac {
    use std::{borrow::Cow, sync::LazyLock};

    use regex::{Captures, Regex};

    /// Shortcuts that are another one on a Mac: the code's stroke and words, the Mac's stroke
    /// and words.
    const OTHER: [(&str, &str, &str, &str); 7] = [
        // ⌘H hides the app and ⇧⌘Q logs out.
        ("ctrl-h", "Ctrl+H", "cmd-shift-h", "⇧⌘H"),
        ("ctrl-shift-q", "Ctrl+Shift+Q", "cmd-shift-d", "⇧⌘D"),
        // No Home, End or menu key on most of its keyboards.
        ("alt-home", "Alt+Home", "cmd-alt-up", "⌥⌘↑"),
        ("alt-end", "Alt+End", "cmd-alt-down", "⌥⌘↓"),
        ("home", "Home", "cmd-up", "⌘↑"),
        ("end", "End", "cmd-down", "⌘↓"),
        ("shift-f10", "Shift+F10", "ctrl-enter", "⌃↩"),
    ];

    pub fn stroke(stroke: &str) -> String {
        if let Some(o) = OTHER.iter().find(|o| o.0 == stroke) {
            return o.2.to_owned();
        }
        match stroke {
            // The key that removes is the one over Return, ⌫.
            "delete" => "backspace".to_owned(),
            "shift-delete" => "shift-backspace".to_owned(),
            s => s.replacen("ctrl-", "cmd-", 1),
        }
    }

    /// "Ctrl+Shift+O", "Alt+↑", "Ctrl+Alt+P", and the keys that have a sign of their own.
    static CHORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?P<mods>(?:(?:Ctrl|Alt|Shift)\+)+)",
            r"(?P<key>Enter|Home|End|Space|Tab|Del|F\d{1,2}|[A-Z]\b|\d|[↑↓←→,])",
            r"|\bDel\b",
        ))
        .expect("the shortcuts' pattern")
    });

    pub fn shown(text: &str) -> String {
        CHORD
            .replace_all(text, |c: &Captures| -> Cow<str> {
                let all = &c[0];
                if let Some(o) = OTHER.iter().find(|o| o.1 == all) {
                    return Cow::Borrowed(o.3);
                }
                let Some(mods) = c.name("mods").map(|m| m.as_str()) else {
                    return Cow::Borrowed("⌫");
                };
                let mut out = String::new();
                // In the order macOS writes them.
                for (word, sign) in [("Alt+", '⌥'), ("Shift+", '⇧'), ("Ctrl+", '⌘')] {
                    if mods.contains(word) {
                        out.push(sign);
                    }
                }
                out.push_str(match &c["key"] {
                    "Enter" => "↩",
                    "Del" => "⌫",
                    k => k,
                });
                Cow::Owned(out)
            })
            .into_owned()
    }

    pub fn chord(keys: &str) -> String {
        shown(keys).replace("Home", "⌘↑").replace("End", "⌘↓")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_gets_its_own_keys() {
        for (stroke, want) in [
            ("ctrl-o", "cmd-o"),
            ("ctrl-shift-o", "cmd-shift-o"),
            ("ctrl-alt-p", "cmd-alt-p"),
            ("ctrl-h", "cmd-shift-h"),
            ("ctrl-shift-q", "cmd-shift-d"),
            ("alt-enter", "alt-enter"),
            ("delete", "backspace"),
            ("shift-delete", "shift-backspace"),
            ("home", "cmd-up"),
            ("shift-home", "shift-home"),
            ("f2", "f2"),
        ] {
            assert_eq!(mac::stroke(stroke), want);
        }
    }

    #[test]
    fn a_mac_writes_them_its_own_way() {
        for (text, want) in [
            ("Settings (Ctrl+,)", "Settings (⌘,)"),
            ("Ctrl+Shift+O", "⇧⌘O"),
            ("Ctrl+Alt+P", "⌥⌘P"),
            ("Ctrl+O / Ctrl+N", "⌘O / ⌘N"),
            ("Ctrl+1 / 2 / 3", "⌘1 / 2 / 3"),
            ("Alt+Enter", "⌥↩"),
            ("Alt+Home / Alt+End", "⌥⌘↑ / ⌥⌘↓"),
            ("Shift+↑ / Shift+↓", "⇧↑ / ⇧↓"),
            ("Тихо (Ctrl+Shift+Q)", "Тихо (⇧⌘D)"),
            ("Ctrl+H складывает их в одну строку", "⇧⌘H складывает их в одну строку"),
            ("Off: Del takes torrents off the list", "Off: ⌫ takes torrents off the list"),
            ("Shift+Del", "⇧⌫"),
            ("The End of it", "The End of it"),
        ] {
            assert_eq!(mac::shown(text), want);
        }
        assert_eq!(mac::chord("Home / End"), "⌘↑ / ⌘↓");
        assert_eq!(mac::chord("Alt+Home / Alt+End"), "⌥⌘↑ / ⌥⌘↓");
    }

    /// Classic's menus write the keys as the card of shortcuts and the tooltips do.
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_binding_is_written_as_in_the_card() {
        for (stroke, want) in [
            ("delete", "Del"),
            ("alt-up", "Alt+↑"),
            ("alt-down", "Alt+↓"),
            ("ctrl-p", "Ctrl+P"),
            ("ctrl-alt-p", "Ctrl+Alt+P"),
            ("ctrl-shift-u", "Ctrl+Shift+U"),
            ("alt-enter", "Alt+Enter"),
            ("ctrl-,", "Ctrl+,"),
            ("f2", "F2"),
            ("alt-home", "Alt+Home"),
        ] {
            let b = bind(stroke, gpui_kit::NoAction, None);
            assert_eq!(written(&b).as_deref(), Some(want), "{stroke}");
        }
    }

    /// Every binding is one GPUI understands here.
    #[test]
    fn the_strokes_are_real() {
        for s in ["ctrl-h", "ctrl-shift-q", "alt-home", "alt-end", "home", "end", "shift-f10", "delete"] {
            for s in [s.to_owned(), mac::stroke(s)] {
                let s: &'static str = s.leak();
                assert!(gpui_kit::Keystroke::parse(s).is_ok(), "{s}");
            }
        }
    }
}
