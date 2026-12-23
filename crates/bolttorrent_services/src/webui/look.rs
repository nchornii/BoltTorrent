//! What the built-in page shares with the program's window: its themes and the last half hour of
//! its speed chart. Both are read only.

use std::path::Path;

use bolttorrent_core::trend::ChartSpan;
use serde_json::{Map, Value, json};

use crate::state::AppState;

/// The themes and the accents chosen in the window, as `window.json` has them.
const KEPT: [&str; 6] = [
    "tablo_dark",
    "tablo_light",
    "classic_dark",
    "classic_light",
    "tablo_accent",
    "classic_accent",
];

/// `app/windowLook`: which theme each of the window's looks has, dark and light, and its accent.
/// Empty when there is no window (a server) or its file does not read: the page then takes the
/// themes the program begins with.
pub(crate) fn window_look(data_dir: &Path) -> Map<String, Value> {
    let saved = std::fs::read(data_dir.join("window.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let Some(a) = saved.as_ref().and_then(|v| v.get("appearance")) else {
        return Map::new();
    };
    KEPT.into_iter()
        .filter_map(|k| Some((k.to_owned(), Value::from(a.get(k)?.as_str().filter(|s| plain(s))?))))
        .collect()
}

/// The name of a theme or a colour, and nothing a style sheet could take for more.
fn plain(s: &str) -> bool {
    (1..=24).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'#'))
}

/// Seconds in one step of `speed_history`.
const STEP: usize = 15;

/// `transfer/speedHistory`: the average speed of each quarter of a minute of the last half hour,
/// oldest first, in bytes a second. Shorter while the program has not run for so long.
pub(crate) fn speed_history(state: &AppState) -> Value {
    let h = state.engine.history(ChartSpan::HalfHour);
    json!({ "step": STEP, "down": averages(&h.down), "up": averages(&h.up) })
}

/// Counted from the end, so that the last step is the last seconds; the first may be short.
fn averages(seconds: &[u64]) -> Vec<u64> {
    let mut out: Vec<u64> = seconds
        .rchunks(STEP)
        .map(|c| c.iter().sum::<u64>() / c.len() as u64)
        .collect();
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_s_themes_are_told_and_nothing_else_of_it() {
        let dir = tempfile::tempdir().unwrap();
        assert!(window_look(dir.path()).is_empty(), "no window");
        let file = dir.path().join("window.json");
        std::fs::write(&file, "{ damaged").unwrap();
        assert!(window_look(dir.path()).is_empty());
        std::fs::write(
            &file,
            r##"{"theme": "dark", "appearance": {"tablo_dark": "graphite", "tablo_light": "x; } body {", "tablo_accent": "#e4f21a",
                "classic_accent": null, "font_text": "Segoe UI", "text_size": 100}}"##,
        )
        .unwrap();
        assert_eq!(
            Value::Object(window_look(dir.path())),
            json!({ "tablo_dark": "graphite", "tablo_accent": "#e4f21a" })
        );
    }

    #[test]
    fn the_last_step_of_the_chart_is_the_last_seconds() {
        assert!(averages(&[]).is_empty());
        let mut seconds = vec![100; 2];
        seconds.extend(vec![30; STEP]);
        seconds.extend(vec![60; STEP]);
        assert_eq!(averages(&seconds), [100, 30, 60]);
    }
}
