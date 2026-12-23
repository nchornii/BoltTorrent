//! The window's words on a system that is not Windows. Every text stands next to its use as
//! `L("English", "Русский")`, written for Windows; the few that name a part of it have others on a
//! Mac (`mac_texts`) and on Linux (`linux_texts`). `i18n::L` looks every text up here, then writes
//! the shortcuts in it the Mac's way (`crate::keys`); on Linux they are Windows' own. A text put
//! together with `format!` goes through `i18n::here`.
//!
//! The tests keep both lists whole: each text on the left is still in the sources, and no text of
//! the sources that names a part of Windows is missing from either.

use std::{cell::RefCell, collections::HashMap, sync::LazyLock};

use crate::{linux_texts, mac_texts};

type Table = HashMap<&'static str, &'static str>;

/// Whose words the window speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Windows,
    Mac,
    Linux,
}

/// This computer's; a test may lay its window out as a Mac's anywhere (`theme::AS_MAC`).
pub fn system() -> System {
    if crate::theme::on_mac() {
        System::Mac
    } else if cfg!(target_os = "linux") {
        System::Linux
    } else {
        System::Windows
    }
}

impl System {
    fn table(self) -> Option<&'static Table> {
        static MAC: LazyLock<Table> = LazyLock::new(|| mac_texts::TEXTS.iter().copied().collect());
        static LINUX: LazyLock<Table> =
            LazyLock::new(|| linux_texts::TEXTS.iter().copied().collect());
        match self {
            Self::Windows => None,
            Self::Mac => Some(&MAC),
            Self::Linux => Some(&LINUX),
        }
    }

    /// The text as this system says it, with its keys still written as on Windows: what another
    /// language than the two of the code is looked up by.
    pub fn words(self, text: &str) -> &str {
        self.table().and_then(|t| t.get(text)).copied().unwrap_or(text)
    }

    /// The text as this system says it, for a text that stays for the life of the program or is
    /// kept by the caller: what changes comes from this module and stays.
    pub fn of(self, text: &str) -> &str {
        if let Some(own) = self.table().and_then(|t| t.get(text)) {
            return own;
        }
        if self != Self::Mac || !names_keys(text) {
            return text;
        }
        thread_local! {
            static SEEN: RefCell<HashMap<String, &'static str>> = RefCell::default();
        }
        SEEN.with_borrow_mut(|seen| {
            if let Some(mac) = seen.get(text) {
                return *mac;
            }
            let mac: &'static str = Box::leak(crate::keys::shown(text).into_boxed_str());
            seen.insert(text.to_owned(), mac);
            mac
        })
    }

    /// The same for a text put together with numbers and names, which differs every time: the keys
    /// and the system's name. A sentence with the Trash is written twice (`i18n::has_trash`).
    pub fn made(self, text: String) -> String {
        let name = match self {
            Self::Windows => return text,
            Self::Mac => "macOS",
            Self::Linux => "Linux",
        };
        let text = if names_keys(&text) { crate::keys::shown(&text) } else { text };
        if text.contains("Windows") { text.replace("Windows", name) } else { text }
    }
}

fn names_keys(text: &str) -> bool {
    ["Ctrl+", "Alt+", "Shift+", "Del"].iter().any(|k| text.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [(System, &[(&str, &str)]); 2] =
        [(System::Mac, mac_texts::TEXTS), (System::Linux, linux_texts::TEXTS)];

    /// Every Rust source of the window but the lists and the tests, as (its name, its text).
    fn sources() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                    continue;
                }
                let name = p.to_string_lossy().replace('\\', "/");
                let name = name.rsplit_once("/src/").unwrap().1.to_owned();
                let test = name.contains("test");
                if name.ends_with(".rs") && !name.ends_with("_texts.rs") && !test {
                    let text = std::fs::read_to_string(&p).unwrap();
                    // what stands in a file's own tests is not shown to anybody
                    let text = text.split("\n#[cfg(test)]\nmod tests").next().unwrap();
                    out.push((name, text.to_owned()));
                }
            }
        }
        let mut out = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        assert!(out.len() > 50);
        out
    }

    /// A text as the source writes it.
    fn written(text: &str) -> String {
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\u{a0}', "\\u{a0}")
            .replace('\u{201c}', "\\u{201c}")
            .replace('\u{201d}', "\\u{201d}")
            .replace('\u{2026}', "\\u{2026}")
    }

    #[test]
    fn every_text_here_is_still_in_the_window() {
        let all: Vec<String> = sources()
            .into_iter()
            .map(|(_, t)| t.replace('…', "\\u{2026}").replace('“', "\\u{201c}").replace('”', "\\u{201d}"))
            .collect();
        for (system, texts) in BOTH {
            for (win, own) in texts {
                let w = format!("\"{}\"", written(win));
                let there = all.iter().any(|t| t.contains(&w));
                assert!(there, "{system:?}: no longer in the window: {win}");
                assert_ne!(win, own);
            }
        }
    }

    /// The texts that name a part of Windows: here with a Mac's words and with those of Linux, or
    /// known to be seen on Windows alone.
    #[test]
    fn no_text_of_windows_is_left() {
        /// Seen on Windows alone, or not words for the user.
        const WINDOWS_ONLY: &[&str] = &[
            // rows and buttons the others do not have
            "Windows default apps",
            "Приложения по умолчанию в\\u{a0}Windows",
            "If the switches above don't stick, make BoltTorrent the default in Windows Settings.",
            "Если переключатели выше не сработали: назначить BoltTorrent вручную в\\u{a0}параметрах Windows",
            "Windows 11's backdrop shows a hint of the wallpaper's colour through the window.",
            "Фон Windows 11: сквозь окно чуть проступает цвет обоев",
            "This version of Windows has no Mica; the window stays opaque.",
            "В этой версии Windows нет Mica, окно остаётся непрозрачным",
            "The Windows 11 material: the window's background takes a faint tint of the desktop picture behind it.",
            "Материал Windows 11: фон окна слегка окрашивается цветом картинки рабочего стола за ним.",
            // a rule of Windows, said everywhere: names are checked by it everywhere
            "Windows keeps this name for a device",
            "Это имя Windows оставляет для устройства",
            // windows, not Windows
            "Windows and search",
            "Windows",
        ];
        /// Seen on a Mac as well, not on Linux: what is said of the mark of a downloaded file.
        const NOT_ON_LINUX: &[&str] = &[
            "Windows and Office then warn before opening such files (SmartScreen, Protected View).",
            "Тогда Windows и Office предупредят перед открытием таких файлов (SmartScreen, защищённый просмотр)",
            "Windows remembers that a file came from the internet. Before opening it, Windows and Office warn you or open it read-only.",
            "Windows запоминает, что файл пришёл из интернета. Перед открытием Windows и Office предупредят или откроют его только для чтения.",
        ];
        /// Seen on Linux as well, not on a Mac, whose Classic has no menu bar in the window.
        const NOT_ON_A_MAC: &[&str] = &[
            "Off: Alt shows it for a while, as in other Windows programs.",
            "Выкл.: Alt ненадолго показывает её, как в\\u{a0}других программах Windows",
            "Nothing on this desktop shows tray icons, so the close button minimizes the window. If windows can't be minimized here, BoltTorrent quits. On GNOME the extension \\u{201c}AppIndicator and KStatusNotifierItem Support\\u{201d} shows the icons.",
            "На этом рабочем столе значки в\\u{a0}трее никто не\\u{a0}показывает, поэтому кнопка закрытия сворачивает окно. Если окна здесь не\\u{a0}сворачиваются, BoltTorrent закрывается. В\\u{a0}GNOME значки показывает расширение «AppIndicator and KStatusNotifierItem Support»",
        ];
        /// Files whose words are for Windows, or go through `i18n::here` or the engine's list.
        const OTHER: &[&str] = &[
            "sys.rs", "shell.rs", "tray.rs", "cli.rs", "engine_ru.rs", "present/errors.rs", "api/demo",
            "keys.rs", "mac.rs",
            // the system's name in a report for GitHub, a Mac's stands beside it
            "logs_report.rs",
        ];
        // Said on Linux too: it has a tray.
        const TRAY: &str = r"\b[Тт]ре[йяе]\b|\btray\b";
        let literal = regex::Regex::new(r#""((?:[^"\\\n]|\\.)*)""#).unwrap();
        let word = regex::Regex::new(
            r"Windows|Explorer|Проводник|Recycle Bin|taskbar|панел[ьи] задач|DPAPI|\.exe\b|[A-Z]:\\\\",
        )
        .unwrap();
        let tray = regex::Regex::new(TRAY).unwrap();
        let known = BOTH.map(|(system, texts)| {
            let mut known: std::collections::HashSet<String> =
                texts.iter().map(|(w, _)| written(w)).collect();
            let alone = if system == System::Mac { NOT_ON_A_MAC } else { NOT_ON_LINUX };
            known.extend(alone.iter().map(|w| (*w).to_owned()));
            (system, known)
        });
        let mut left = Vec::new();
        for (name, text) in sources() {
            if OTHER.iter().any(|o| name.contains(o)) {
                continue;
            }
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") || code.contains("tracing::") {
                    continue;
                }
                // a list of words to search by, a text that is put together
                let near = lines[i.saturating_sub(7)..=i].concat();
                if near.contains("KEYWORDS")
                    || near.contains(".keywords(")
                    || near.contains("fn section_keywords(")
                    || near.contains("here(")
                {
                    continue;
                }
                for c in literal.captures_iter(line) {
                    let t = &c[1];
                    let key = t
                        .replace('…', "\\u{2026}")
                        .replace('“', "\\u{201c}")
                        .replace('”', "\\u{201d}");
                    let has_tray = tray.is_match(t);
                    if !(word.is_match(t) || has_tray) || !t.contains(' ') || t.len() >= 600 || WINDOWS_ONLY.contains(&t)
                    {
                        continue;
                    }
                    for (system, known) in &known {
                        let fine = *system == System::Linux && !word.is_match(t);
                        if !fine && !known.contains(&key) && !known.contains(t) {
                            left.push(format!("{system:?} {name}:{}: {t}", i + 1));
                        }
                    }
                }
            }
        }
        assert!(left.is_empty(), "these would say:\n{}", left.join("\n"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn shortcuts_are_the_macs() {
        assert_eq!(System::Mac.of("Settings (Ctrl+,)"), "Settings (⌘,)");
        assert_eq!(System::Mac.of("Settings (Ctrl+,)"), "Settings (⌘,)");
    }

    #[test]
    fn each_system_has_its_own_words() {
        let bin = "To the Recycle Bin";
        assert_eq!(System::Windows.of(bin), bin);
        assert_eq!(System::Mac.of(bin), "To the Trash");
        assert_eq!(System::Linux.of(bin), "To the Trash");
        assert_eq!(System::Linux.of("Settings (Ctrl+,)"), "Settings (Ctrl+,)");
        assert_eq!(System::Linux.of("Air"), "Air");
        let sends = || "Windows sends traffic through wg0.".to_owned();
        assert_eq!(System::Linux.made(sends()), "Linux sends traffic through wg0.");
        assert_eq!(System::Windows.made(sends()), sends());
        for (win, own) in linux_texts::TEXTS {
            for word in ["Windows", "macOS", "taskbar", "Recycle", ".exe", "C:\\", "панель задач"] {
                assert!(!own.contains(word), "{word} on Linux, for {win:?}: {own}");
            }
        }
    }
}
