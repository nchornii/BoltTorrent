//! Icons of the set and the glyphs of the old icon font they took the place of.

use super::*;

/// Segoe Fluent Icons (Windows 11); Segoe MDL2 Assets on Windows 10 has the same code points.
pub fn icon_font() -> &'static str {
    static F: OnceLock<&str> = OnceLock::new();
    F.get_or_init(|| {
        first_installed(&[
            ("Segoe Fluent Icons", "SegoeIcons.ttf"),
            ("Segoe MDL2 Assets", "segmdl2.ttf"),
        ])
    })
}

/// Segoe Fluent Icons code points: the `G` map of ui/src/app/components/ui.tsx.
pub mod glyph {
    pub const ADD: char = '\u{E710}';
    pub const CANCEL: char = '\u{E711}';
    pub const MORE: char = '\u{E712}';
    pub const SETTINGS: char = '\u{E713}';
    pub const VIDEO: char = '\u{E714}';
    pub const PEOPLE: char = '\u{E716}';
    pub const LINK: char = '\u{E71B}';
    pub const SEARCH: char = '\u{E721}';
    pub const REFRESH: char = '\u{E72C}';
    pub const CHECK: char = '\u{E73E}';
    pub const UP: char = '\u{E74A}';
    pub const DOWN: char = '\u{E74B}';
    pub const DELETE: char = '\u{E74D}';
    pub const PLAY: char = '\u{E768}';
    pub const PAUSE: char = '\u{E769}';
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const CHEVRON_UP: char = '\u{E70E}';
    pub const CHEVRON_RIGHT: char = '\u{E76C}';
    pub const GLOBE: char = '\u{E774}';
    pub const WARNING: char = '\u{E7BA}';
    pub const POWER: char = '\u{E7E8}';
    pub const FOLDER: char = '\u{E838}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DOCUMENT: char = '\u{E8A5}';
    pub const COPY: char = '\u{E8C8}';
    pub const CLOSE: char = '\u{E8BB}';
    #[cfg(any(test, not(target_os = "linux")))]
    pub const MINIMIZE: char = '\u{E921}';
    #[cfg(any(test, not(target_os = "linux")))]
    pub const MAXIMIZE: char = '\u{E922}';
    #[cfg(any(test, not(target_os = "linux")))]
    pub const RESTORE: char = '\u{E923}';
    pub const CODE: char = '\u{E943}';
    pub const INFO: char = '\u{E946}';
    pub const ERROR: char = '\u{EA39}';
    pub const PHOTO: char = '\u{EB9F}';
    pub const MUSIC: char = '\u{EC4F}';
    pub const ZIP: char = '\u{F012}';
    pub const SPEED_HIGH: char = '\u{EC4A}';
    pub const SPEED_LOW: char = '\u{EC48}';
    pub const LIST: char = '\u{EA37}';
    pub const TABLE: char = '\u{E8A9}';
    pub const FILTER: char = '\u{E71C}';
    pub const SORT: char = '\u{E8CB}';
    pub const SAVE: char = '\u{E74E}';
    pub const LOGS: char = '\u{E9F9}';
    pub const OPEN: char = '\u{E8A7}';
    pub const CREATE: char = '\u{E8F4}';
    /// Segoe Fluent's pencil ("Edit"): renames a file or folder.
    pub const RENAME: char = '\u{E70F}';

    // Our own numbers: places that Segoe Fluent has no sign of its own for. Each names what is done
    // there, so that two commands never share a drawing.
    pub const AIR: char = '\u{F801}';
    pub const INTAKE: char = '\u{F802}';
    pub const HASH: char = '\u{F803}';
    pub const MAGNET: char = '\u{F804}';
    pub const COMMENT: char = '\u{F805}';
    pub const PATH: char = '\u{F806}';
    pub const FORCE: char = '\u{F807}';
    pub const RECHECK: char = '\u{F808}';
    pub const ANNOUNCE: char = '\u{F809}';
    pub const EDIT: char = '\u{F80A}';
    pub const FOLDER_OPEN: char = '\u{F80B}';
    pub const NEW_FOLDER: char = '\u{F80C}';
    pub const PLAYER: char = '\u{F80D}';
    pub const MOVE: char = '\u{F80E}';
    pub const PLACE: char = '\u{F80F}';
    pub const ADD_PEER: char = '\u{F810}';
    pub const BAN_PEER: char = '\u{F811}';
    pub const ENCRYPTED: char = '\u{F812}';
    pub const SUPER_SEED: char = '\u{F813}';
    pub const ORDER: char = '\u{F814}';
    pub const QUEUE_UP: char = '\u{F815}';
    pub const QUEUE_DOWN: char = '\u{F816}';
    pub const QUEUE_TOP: char = '\u{F817}';
    pub const FIND: char = '\u{F818}';
    pub const PUZZLE: char = '\u{F819}';
    pub const RSS: char = '\u{F81A}';
    pub const HISTORY: char = '\u{F81B}';
    pub const UNPLUG: char = '\u{F81C}';
    pub const SHIELD: char = '\u{F81D}';
    pub const BED: char = '\u{F81E}';
    pub const DHT: char = '\u{F81F}';
    pub const UPTIME: char = '\u{F820}';
    pub const READ_ALL: char = '\u{F821}';
    pub const IMPORT: char = '\u{F822}';
    pub const EXPORT: char = '\u{F823}';
    pub const DISC: char = '\u{F824}';
    pub const BOOK: char = '\u{F825}';
    pub const SIDE: char = '\u{F826}';
    pub const QUEUE: char = '\u{F827}';
    pub const QUEUE_BOTTOM: char = '\u{F828}';
    /// Back from a list that stands in a menu's place.
    pub const BACK: char = '\u{F829}';
    /// One start of tracker addresses put in place of another (issue #28).
    pub const REPLACE: char = '\u{F82A}';
}

/// The icon key (`crate::icons`) a glyph constant draws. `None` only for the window caption
/// glyphs (`MINIMIZE`, `MAXIMIZE`, `RESTORE`), which stay Segoe Fluent ([`caption_icon`]).
pub fn glyph_key(g: char) -> Option<&'static str> {
    Some(match g {
        glyph::ADD => "plus",
        glyph::CANCEL | glyph::CLOSE => "x",
        glyph::MORE => "ellipsis",
        glyph::SETTINGS => "settings",
        glyph::VIDEO => "film",
        glyph::PEOPLE => "users",
        glyph::LINK => "link",
        glyph::SEARCH => "search",
        glyph::REFRESH => "refresh-cw",
        glyph::CHECK => "check",
        glyph::UP => "arrow-up",
        glyph::DOWN => "arrow-down",
        glyph::DELETE => "trash",
        glyph::PLAY => "play",
        glyph::PAUSE => "pause",
        glyph::CHEVRON_DOWN => "chevron-down",
        glyph::CHEVRON_UP => "chevron-up",
        glyph::CHEVRON_RIGHT => "chevron-right",
        glyph::GLOBE => "globe",
        glyph::WARNING => "triangle-alert",
        glyph::POWER => "power",
        glyph::FOLDER => "folder",
        glyph::DOWNLOAD => "download",
        glyph::DOCUMENT => "file",
        glyph::COPY => "copy",
        glyph::CODE => "code",
        glyph::INFO => "info",
        glyph::ERROR => "circle-x",
        glyph::PHOTO => "image",
        glyph::MUSIC => "music",
        glyph::ZIP => "archive",
        glyph::SPEED_HIGH => "rocket",
        glyph::SPEED_LOW => "feather",
        glyph::LIST => "rows",
        glyph::TABLE => "table-2",
        glyph::FILTER => "funnel",
        glyph::SORT => "list-filter",
        glyph::SAVE => "save",
        glyph::LOGS => "scroll-text",
        glyph::OPEN => "external-link",
        glyph::CREATE => "file-plus",
        glyph::RENAME => "pencil",
        glyph::AIR => "radio-tower",
        glyph::INTAKE => "inbox",
        glyph::HASH => "hash",
        glyph::MAGNET => "magnet",
        glyph::COMMENT => "message-square",
        glyph::PATH => "signpost",
        glyph::FORCE => "fast-forward",
        glyph::RECHECK => "file-check",
        glyph::ANNOUNCE => "megaphone",
        glyph::EDIT => "square-pen",
        glyph::FOLDER_OPEN => "folder-open",
        glyph::NEW_FOLDER => "folder-plus",
        glyph::PLAYER => "clapperboard",
        glyph::MOVE => "folder-input",
        glyph::PLACE => "map-pin",
        glyph::ADD_PEER => "user-plus",
        glyph::BAN_PEER => "user-x",
        glyph::ENCRYPTED => "lock-keyhole",
        glyph::SUPER_SEED => "sprout",
        glyph::ORDER => "list-ordered",
        glyph::QUEUE_UP => "circle-chevron-up",
        glyph::QUEUE_DOWN => "circle-chevron-down",
        glyph::QUEUE_TOP => "arrow-up-to-line",
        glyph::FIND => "telescope",
        glyph::PUZZLE => "puzzle",
        glyph::RSS => "rss",
        glyph::HISTORY => "history",
        glyph::UNPLUG => "unplug",
        glyph::SHIELD => "shield-check",
        glyph::BED => "bed",
        glyph::DHT => "atom",
        glyph::UPTIME => "clock-check",
        glyph::READ_ALL => "check-check",
        glyph::IMPORT => "file-down",
        glyph::EXPORT => "file-up",
        glyph::DISC => "disc",
        glyph::BOOK => "book-open",
        glyph::SIDE => "panel-right",
        glyph::QUEUE => "chevrons-up-down",
        glyph::QUEUE_BOTTOM => "arrow-down-to-line",
        glyph::BACK => "chevron-left",
        glyph::REPLACE => "replace",
        _ => return None,
    })
}

/// An icon size snapped to 12 / 16 / 20 / 24 px (`crate::icons::snap`): whole pixels at every
/// display scale. Every helper below snaps; use this for a box sized around an icon.
pub fn icon_size(size: f32) -> f32 {
    crate::icons::snap(size)
}

/// The asset path of icon `name`: its solid twin when `filled`, else its line drawing.
/// For gpui-kit's `Icon::path` (menu items, buttons) and raw `svg()` elements.
pub fn icon_path(name: &str, filled: bool) -> SharedString {
    crate::icons::path(name, filled)
}

/// An icon of the set (`crate::icons`) by its key (e.g. `"folder"`), as a line, in a fixed colour,
/// at `size` snapped to 12 / 16 / 20 / 24.
pub fn svg_icon(name: &str, size: f32, color: Hsla) -> gpui_kit::Div {
    svg_icon_as(name, size, color, false)
}

/// [`svg_icon`], solid when `filled` (what is selected, on or at work: the open tab, a filter or
/// a toggle that is on, a torrent that moves data), else a line.
pub fn svg_icon_as(name: &str, size: f32, color: Hsla, filled: bool) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};
    let s = px(icon_size(size));
    gpui_kit::div()
        .flex_shrink_0()
        .size(s)
        .middle()
        .child(
            gpui_kit::svg()
                .path(icon_path(name, filled))
                .size(s)
                .flex_shrink_0()
                .text_color(color),
        )
}

/// An icon of the set by its key as a line, in the parent's `text_color` (hover and active
/// colours included).
pub fn svg_icon_inherit(name: &str, size: f32) -> gpui_kit::Div {
    svg_icon_inherit_as(name, size, false)
}

/// [`svg_icon_inherit`], solid when `filled` (selected, on or at work), else a line.
pub fn svg_icon_inherit_as(name: &str, size: f32, filled: bool) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};
    let s = px(icon_size(size));
    gpui_kit::div()
        .flex_shrink_0()
        .size(s)
        .middle()
        .child(
            gpui_kit::component::Icon::empty()
                .path(icon_path(name, filled))
                .size(s),
        )
}

/// The icon of a glyph constant (`glyph::*`, [`glyph_key`]) as a line in a fixed colour; the
/// caption glyphs draw as Segoe Fluent.
pub fn icon(g: char, size: f32, color: Hsla) -> gpui_kit::Div {
    icon_as(g, size, color, false)
}

/// [`icon`], solid when `filled`, else a line.
pub fn icon_as(g: char, size: f32, color: Hsla, filled: bool) -> gpui_kit::Div {
    use gpui_kit::Styled as _;
    match glyph_key(g) {
        Some(key) => svg_icon_as(key, size, color, filled),
        None => caption_icon(g, size).text_color(color),
    }
}

/// The icon of a glyph constant in the parent's `text_color` (hover and active included).
pub fn icon_inherit(g: char, size: f32) -> gpui_kit::Div {
    icon_inherit_as(g, size, false)
}

/// [`icon_inherit`], solid when `filled`, else a line.
pub fn icon_inherit_as(g: char, size: f32, filled: bool) -> gpui_kit::Div {
    match glyph_key(g) {
        Some(key) => svg_icon_inherit_as(key, size, filled),
        None => caption_icon(g, size),
    }
}

/// Native Windows 11 Segoe Fluent caption glyph (`MINIMIZE`, `MAXIMIZE`, `RESTORE`, `CLOSE`).
pub fn caption_icon(g: char, size: f32) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};
    gpui_kit::div()
        .flex_shrink_0()
        .font_family(icon_font())
        .text_size(px(size))
        .line_height(px(size))
        .child(g.to_string())
}
