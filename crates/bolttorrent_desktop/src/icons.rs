//! The window's icon set: «with icons» (MIT, `assets/icons/LICENSE.txt`), the owner's pick of
//! round 16. Every icon is a **line** drawing; its **solid** twin marks what is selected, on or at
//! work (the open tab, a filter that is on, a toggle that is on, a torrent that moves data). One
//! set for both looks.
//!
//! The files sit in `assets/icons/`: `icons/<key>.svg` is the line, `icons/fill/<key>.svg` the
//! solid; every key has both. A key is named by its drawing, with the Lucide name where gpui-kit's
//! catalogue has one. `tools/icons/icons.json` says which drawing of the set a key takes, and
//! `tools/icons/import_icons.py` writes the files: change the picture there, not here.
//!
//! **One meaning, one drawing** (the owner, round 16: «чтобы они не повторялись»). Up to then one
//! arrow stood for Air, seeding, the upload speed and «higher in the queue». A new place takes a
//! drawing that nothing else uses; the same thing in two places keeps the same drawing.
//!
//! [`Assets`] serves these files before gpui-kit's own catalogue, so every `icons/…` path, ours
//! and the ones gpui-kit's controls draw (menus, selects, inputs, the menu check), comes from the
//! set; only a path the set does not hold falls through to Lucide.
//!
//! Sizes snap to 12 / 16 / 20 / 24 px ([`snap`]): only multiples of 4 stay whole pixels at 100,
//! 125, 150, 175 and 200 % (GPUI rounds an icon's box to device pixels edge by edge, so a 13 px
//! icon is 16 px at one place and 17 at the next).
//!
//! The window caption buttons (minimise, maximise, close) are not part of the set: they stay
//! Segoe Fluent glyphs like every Windows 11 window (`theme::caption_icon`).

use std::borrow::Cow;

use gpui_kit::{AssetSource, SharedString};

// `FILES`: every bundled icon file, `(asset path, SVG)`, sorted by path (written by build.rs
// from `assets/icons/`).
include!(concat!(env!("OUT_DIR"), "/icon_assets.rs"));

/// The icon sizes, px: small (12: status bar, chevrons, tick marks), medium (16: buttons, tabs,
/// rows, menus), large (20: empty states, dialog marks), extra large (24: big marks).
pub const SIZES: [f32; 4] = [S, M, L, XL];
/// Small: the status bar, chevrons, tick marks, the type mark on a 16 px square.
pub const S: f32 = 12.;
/// Medium: buttons, tabs, list rows, menus, the sidebar.
pub const M: f32 = 16.;
/// Large: empty states and the marks of dialogs.
pub const L: f32 = 20.;
/// Extra large: the big marks (a dialog's document, «done»).
pub const XL: f32 = 24.;

/// A requested size snapped to the allowed sizes: up to 12 → 12, below 18 → 16, below 22 → 20,
/// else 24. Old sizes map as the round-12 table says (11 → 12, 13–15 → 16, 18 → 20, 22–26 → 24).
pub fn snap(size: f32) -> f32 {
    if size <= S {
        return S;
    }
    SIZES[1..]
        .iter()
        .copied()
        .find(|s| size < s + 2.)
        .unwrap_or(XL)
}

/// The bundled file at `path` (`icons/check.svg`, `icons/fill/folder.svg`), if the set has it.
pub fn find(path: &str) -> Option<&'static [u8]> {
    FILES
        .binary_search_by(|(p, _)| (*p).cmp(path))
        .ok()
        .map(|i| FILES[i].1)
}

/// The asset path of icon `key`: its solid twin when `filled`, else its line drawing.
pub fn path(key: &str, filled: bool) -> SharedString {
    let dir = if filled { "fill/" } else { "" };
    format!("icons/{dir}{key}.svg").into()
}

/// The window's asset source: the bundled set and the logo (crate::brand) first, then gpui-kit's
/// full catalogue.
#[derive(Clone, Copy, Debug, Default)]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = find(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some((_, bytes)) = crate::brand::FILES.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        // In a browser the kit would fetch the rest from its makers' server: never do that.
        #[cfg(target_family = "wasm")]
        return Ok(None);
        #[cfg(not(target_family = "wasm"))]
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        #[cfg(target_family = "wasm")]
        let mut all: Vec<SharedString> = Vec::new();
        #[cfg(not(target_family = "wasm"))]
        let mut all = gpui_kit::assets::AllAssets.list(path)?;
        for (p, _) in FILES {
            if p.starts_with(path) && !all.iter().any(|a| a.as_ref() == *p) {
                all.push((*p).into());
            }
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key the window draws by name (the Lucide names it always used, the glyph map's
    /// targets and the keys the views pass to `theme::svg_icon`): each must be in the set.
    pub(crate) const KEYS: &[&str] = &[
        "app-window", "archive", "arrow-down", "arrow-down-to-line", "arrow-left-right",
        "arrow-right", "arrow-up", "arrow-up-down", "arrow-up-to-line", "at-sign", "atom",
        "badge-check", "badge-info", "ban", "bed", "bell", "bell-ring", "book-open", "bot",
        "cable", "calculator", "calendar-clock", "calendar-days", "chart-column", "chart-line",
        "check", "check-check", "chevron-down", "chevron-right", "chevron-up", "chevrons-down",
        "chevrons-up", "chevrons-up-down", "circle-alert", "circle-arrow-down", "circle-arrow-up",
        "circle-check", "circle-chevron-down", "circle-chevron-up", "circle-dashed",
        "circle-pause", "circle-play", "circle-plus", "circle-question-mark", "circle-stop",
        "circle-x", "clapperboard", "clock", "clock-check", "close", "cloud", "code", "columns-3",
        "command", "contact", "copy", "copy-check", "cpu", "delete", "disc", "download", "droplet",
        "ellipsis", "eraser", "external-link", "eye", "eye-off", "fast-forward", "feather", "file",
        "file-check", "file-down", "file-input", "file-lock", "file-plus", "file-text", "file-up",
        "files", "film", "flag", "folder", "folder-input", "folder-open", "folder-plus",
        "folder-search", "folder-sync", "folder-tree", "forest", "funnel", "funnel-x", "gauge", "ghost",
        "git-branch", "glasses", "globe", "grip-vertical", "grove", "hand", "handshake", "hard-drive",
        "hash", "heart-pulse", "history", "hourglass", "house", "image", "inbox", "info",
        "key-round", "keyboard", "languages", "layers", "layout-dashboard", "layout-grid",
        "layout-list", "layout-template", "link", "list", "list-checks", "list-filter",
        "list-ordered", "list-plus", "loader-circle", "lock", "lock-keyhole", "log-in", "log-out",
        "magnet", "mail", "map-pin", "medal", "megaphone", "message-circle-question",
        "message-square", "minus", "monitor", "monitor-smartphone", "moon", "music", "network",
        "newspaper", "notebook", "octagon-alert", "package", "package-check", "palette", "panel-bottom",
        "panel-left", "panel-right", "panel-right-close", "pause", "pencil",
        "picture-in-picture-2", "pin", "play", "plug", "plus", "power", "puzzle", "radar", "radio",
        "radio-tower", "refresh-cw", "replace", "rocket", "rotate-ccw", "router", "rows", "rss", "ruler",
        "satellite-dish", "save", "scan-search", "scroll-text", "search", "send", "server",
        "server-off", "settings", "settings-2", "shield-check", "shield-half", "shield-x", "shoot",
        "signpost", "sparkles", "sprout", "spy", "square-pen", "square-plus", "square-terminal",
        "sun", "sun-moon", "sunrise", "table-2", "tag", "taiga", "telescope", "text-search", "timer",
        "timer-reset", "toggle-right", "trash", "tree", "triangle", "triangle-alert", "trophy", "type",
        "undo-2", "unplug", "upload", "user-pen", "user-plus", "user-search", "user-x", "users",
        "wifi-off", "wrench", "x",
    ];

    /// The paths gpui-kit's own controls draw (`IconName`s used inside gpui-component: menus,
    /// selects, inputs, dialogs, notifications, tables, the sidebar): none may leak Lucide.
    pub(crate) const KIT_PATHS: &[&str] = &[
        "icons/arrow-down.svg", "icons/arrow-up.svg", "icons/asterisk.svg", "icons/ban.svg",
        "icons/book-open.svg", "icons/calendar.svg", "icons/case-sensitive.svg", "icons/check.svg",
        "icons/chevron-down.svg", "icons/chevron-left.svg", "icons/chevron-right.svg",
        "icons/chevron-up.svg", "icons/chevrons-up-down.svg", "icons/circle-check.svg",
        "icons/circle-x.svg", "icons/close.svg", "icons/copy.svg", "icons/delete.svg",
        "icons/ellipsis.svg", "icons/external-link.svg", "icons/eye.svg", "icons/eye-off.svg",
        "icons/inbox.svg", "icons/info.svg", "icons/loader.svg", "icons/loader-circle.svg",
        "icons/maximize.svg", "icons/minimize.svg", "icons/minus.svg", "icons/panel-bottom.svg",
        "icons/panel-bottom-open.svg", "icons/panel-left.svg", "icons/panel-left-close.svg",
        "icons/panel-left-open.svg", "icons/panel-right.svg", "icons/panel-right-close.svg",
        "icons/panel-right-open.svg", "icons/plus.svg", "icons/refresh-cw.svg",
        "icons/replace.svg", "icons/search.svg", "icons/sort-ascending.svg",
        "icons/sort-descending.svg", "icons/square.svg", "icons/star.svg", "icons/star-fill.svg",
        "icons/triangle-alert.svg", "icons/undo-2.svg", "icons/user.svg",
    ];

    /// A file is an SVG of the set: its 24 grid, painted with the text colour, and it has a shape
    /// to paint.
    fn assert_svg(path: &str, bytes: &[u8]) {
        let text = std::str::from_utf8(bytes).unwrap_or_else(|_| panic!("{path} is not UTF-8"));
        assert!(text.starts_with("<svg"), "{path} is not an SVG");
        assert!(text.contains(r#"viewBox="0 0 24 24""#), "{path} is not on the set's grid");
        assert!(text.contains("currentColor"), "{path} does not take the text colour");
        assert!(text.contains(" d=\""), "{path} has no path to draw");
    }

    #[test]
    fn every_key_has_a_line_and_a_solid() {
        for key in KEYS {
            for filled in [false, true] {
                let p = path(key, filled);
                let bytes = find(&p).unwrap_or_else(|| panic!("the set has no {p}"));
                assert_svg(&p, bytes);
            }
        }
    }

    /// The owner's rule of round 16: no drawing stands for two things. Two names for one sign
    /// are allowed only where gpui-kit asks for its own name.
    #[test]
    fn no_two_keys_share_a_drawing() {
        let same = [("close", "x"), ("star-fill", "star")];
        for dir in ["icons/", "icons/fill/"] {
            let mut seen = std::collections::BTreeMap::new();
            for (p, bytes) in FILES {
                let Some(name) = p.strip_prefix(dir).and_then(|n| n.strip_suffix(".svg")) else {
                    continue;
                };
                if name.contains('/') {
                    continue;
                }
                if let Some(first) = seen.insert(*bytes, name) {
                    assert!(same.contains(&(first, name)), "{first} and {name} are one drawing");
                }
            }
        }
    }

    /// What is selected, on or at work must not look like what is not: every solid differs from
    /// its line (but the tick, which only ever says «on»).
    #[test]
    fn a_solid_differs_from_its_line() {
        for key in KEYS.iter().filter(|k| **k != "check") {
            assert_ne!(find(&path(key, false)), find(&path(key, true)), "{key}");
        }
    }

    #[test]
    fn gpui_kit_controls_draw_the_set() {
        for p in KIT_PATHS {
            let bytes = find(p).unwrap_or_else(|| panic!("gpui-kit draws {p}: the set must have it"));
            assert_svg(p, bytes);
            let served = Assets.load(p).unwrap().expect("served");
            assert_eq!(served.as_ref(), bytes, "{p} must come from the set, not Lucide");
        }
    }

    #[test]
    fn every_bundled_file_is_an_svg_of_the_set_and_sorted() {
        assert!(FILES.len() > 200, "{} files", FILES.len());
        for w in FILES.windows(2) {
            assert!(w[0].0 < w[1].0, "FILES must be sorted for find(): {} {}", w[0].0, w[1].0);
        }
        for (p, bytes) in FILES {
            assert_svg(p, bytes);
            if let Some(key) = p.strip_prefix("icons/fill/") {
                assert!(find(&format!("icons/{key}")).is_some(), "{p} has no line drawing beside it");
            }
        }
    }

    #[test]
    fn other_paths_fall_through_to_gpui_kit() {
        // a Lucide icon the set does not replace still loads; an unknown path still errors
        assert!(find("icons/github.svg").is_none());
        assert!(Assets.load("icons/github.svg").unwrap().is_some());
        assert!(Assets.load("icons/no-such-icon.svg").is_err());
        let listed = Assets.list("icons/fill/").unwrap();
        assert!(listed.iter().any(|p| p.as_ref() == "icons/fill/folder.svg"));
    }

    /// The arguments of the call whose `(` is at `open`, split at its top-level commas.
    fn args_of(text: &str, open: usize) -> Option<Vec<&str>> {
        let (mut depth, mut start, mut args, mut in_str) = (0i32, open + 1, Vec::new(), false);
        let bytes = text.as_bytes();
        let mut i = open;
        while i < bytes.len() {
            let c = bytes[i];
            if in_str {
                if c == b'\\' {
                    i += 1;
                } else if c == b'"' {
                    in_str = false;
                }
            } else {
                match c {
                    b'"' => in_str = true,
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            args.push(&text[start..i]);
                            return Some(args);
                        }
                    }
                    b',' if depth == 1 => {
                        args.push(&text[start..i]);
                        start = i + 1;
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        None
    }

    fn rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// Every icon size written as a number at a call site is 12, 16, 20 or 24: the helpers snap
    /// anyway, but the code says what is drawn. (`views/settings/` is the Settings work of round
    /// 12, which moves its own sizes; its preview is a scaled copy of the window.)
    #[test]
    fn literal_icon_sizes_at_call_sites_are_allowed() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let call = regex::Regex::new(
            r"(?:^|[^A-Za-z0-9_])(svg_icon|svg_icon_as|svg_icon_inherit|svg_icon_inherit_as|icon|icon_as|icon_inherit|icon_inherit_as|glyph_el|spinner|spinner_in|state_icon)\(",
        )
        .unwrap();
        let plain = regex::Regex::new(r"^\s*(\d+(?:\.\d*)?)\s*$").unwrap();
        let either =
            regex::Regex::new(r"^\s*if\s+[\w.]+\s*\{\s*(\d+(?:\.\d*)?)\s*\}\s*else\s*\{\s*(\d+(?:\.\d*)?)\s*\}\s*$")
                .unwrap();
        let mut files = Vec::new();
        rs_files(&src, &mut files);
        let (mut bad, mut seen) = (Vec::new(), 0);
        for f in files {
            let rel = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
            // The window preview of Appearance draws the window at 0.75: its sizes follow the window's.
            if rel == "views/settings/preview.rs" || rel == "icons.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&f).unwrap();
            for m in call.captures_iter(&text) {
                let whole = m.get(0).unwrap();
                let line_start = text[..whole.start()].rfind('\n').map_or(0, |i| i + 1);
                if text[line_start..whole.start() + 1].trim_end().ends_with("fn") {
                    continue;
                }
                let Some(args) = args_of(&text, whole.end() - 1) else { continue };
                let Some(size) = args.get(1) else { continue };
                let nums: Vec<&str> = if let Some(c) = plain.captures(size) {
                    vec![c.get(1).unwrap().as_str()]
                } else if let Some(c) = either.captures(size) {
                    vec![c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()]
                } else {
                    continue;
                };
                for n in nums {
                    seen += 1;
                    let v: f32 = n.trim_end_matches('.').parse().unwrap();
                    if !SIZES.contains(&v) {
                        let line = text[..whole.start()].matches('\n').count() + 1;
                        bad.push(format!("{rel}:{line}: {} {n}", &m[1]));
                    }
                }
            }
        }
        assert!(seen > 100, "the scan found only {seen} sizes");
        assert!(bad.is_empty(), "icon sizes outside 12/16/20/24:\n{}", bad.join("\n"));
    }

    #[test]
    fn sizes_snap_to_multiples_of_four() {
        for s in SIZES {
            assert_eq!(s % 4., 0., "{s}");
            assert_eq!(snap(s), s);
        }
        for (asked, drawn) in [
            (8., 12.),
            (9., 12.),
            (10., 12.),
            (11., 12.),
            (12., 12.),
            (13., 16.),
            (14., 16.),
            (15., 16.),
            (17., 16.),
            (18., 20.),
            (20., 20.),
            (22., 24.),
            (26., 24.),
        ] {
            assert_eq!(snap(asked), drawn, "{asked}");
        }
        // whole device pixels at the usual display scales
        for s in SIZES {
            for scale in [1., 1.25, 1.5, 1.75, 2.] {
                let device = s * scale;
                assert_eq!(device, device.round(), "{s} px at {scale}");
            }
        }
    }
}
