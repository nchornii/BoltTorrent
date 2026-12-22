//! The window's words in a browser. They are written for Windows (`mac_texts` has a Mac's); here
//! the computer meant is the server, and only the look follows the one the browser runs on.

use std::{cell::RefCell, collections::HashMap};

/// The texts about the user's own system rather than the server's.
const OWN: [(&str, &str); 6] = [
    ("Match Windows", "Match the system"),
    ("As Windows", "As the system"),
    ("Windows' «Show animations»", "the system's animations"),
    ("как в Windows", "как в системе"),
    ("Как в Windows", "Как в системе"),
    ("как в\u{a0}Windows", "как в\u{a0}системе"),
];

/// Windows of the program, and a rule of Windows that names are checked by everywhere.
const KEPT_AS_IS: [&str; 4] = [
    "Windows",
    "Windows and search",
    "Windows keeps this name for a device",
    "Это имя Windows оставляет для устройства",
];

pub fn made(text: String) -> String {
    if !text.contains("Windows") || KEPT_AS_IS.contains(&text.as_str()) {
        return text;
    }
    OWN.iter()
        .fold(text, |t, (from, to)| t.replace(from, to))
        .replace("Windows", "Linux")
}

/// `made`, for the texts of the program: each is put together once and kept.
pub fn of(text: &str) -> &str {
    thread_local! {
        static KEPT: RefCell<HashMap<String, &'static str>> = RefCell::default();
    }
    if !text.contains("Windows") {
        return text;
    }
    KEPT.with_borrow_mut(|kept| {
        *kept
            .entry(text.to_owned())
            .or_insert_with(|| made(text.to_owned()).leak())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_linux_and_the_theme_follows_the_browser() {
        assert_eq!(of("Theme: Match Windows"), "Theme: Match the system");
        assert_eq!(of("Тема: как в Windows"), "Тема: как в системе");
        assert_eq!(of("Windows decides where the traffic goes."), "Linux decides where the traffic goes.");
        assert_eq!(of("Peers"), "Peers");
        assert_eq!(of("Windows and search"), "Windows and search");
    }
}
