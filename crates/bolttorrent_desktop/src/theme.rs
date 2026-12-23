//! The look of ui/src/app/app.css: its dark (`:root`) and light (`:root.light`) tokens, the tab
//! colour (`--k`: green for Air, blue for Intake), fonts and the icon helpers (line and
//! solid, `crate::icons`; Segoe Fluent only for the window caption buttons).
//!
//! The tokens go two ways: into gpui-component's `Theme` (so its buttons, inputs, menus,
//! dialogs and scrollbars match), and into `Palette`, a GPUI global the views read for their
//! own drawing: `theme::colors(cx)`.
//!
//! In `theme/`: `presets` (the themes and accents), `palette` (`colors`, mixing, contrast), `sizes` (`fs`,
//! `r`, `row_h`, …), `fonts`, `icons`, `menu` (the items of a menu), `keys` (what Tab stops at and how it
//! shows), `kit` (what the kit's own parts take from the palette).

mod presets;
mod sizes;
mod palette;
mod keys;
mod fonts;
mod icons;
mod menu;
mod kit;
mod words;
#[cfg(test)]
mod tests;

use std::{
    borrow::Cow,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{
    App, BoxShadow, FontFallbacks, FontFeatures, Global, Hsla, Pixels, Rgba, SharedString, point,
    px, rgba,
};

#[cfg(test)]
use crate::appearance::Corners;
use crate::{
    api::Kind,
    appearance::{Appearance, FontSlot},
    prefs::Look,
};

use presets::Tokens;
pub use presets::{Preset, chosen, preset, presets, DARK, PRESETS, SWATCHES};
pub use sizes::{Fit, size, ctl, density, fit, fs, grow, on_mac, pad, r, r_in, row_h};
use palette::DARK_INK;
pub use palette::{Palette, colors, ink_for, mix, over, TINT, TINT_HOVER};
pub use keys::{
    KeyStop, end_walk, field_edge, key_wash, list_wash, picked_bg, picked_over, tab_wash, walking,
    watch_tab,
};
pub(crate) use keys::scroll_to_show;
use fonts::{first_installed, live, set_live};
pub use fonts::{
    TextFont, default_display, default_mono, default_text, first_font, font_display, font_mono,
    font_name, font_of, font_text, installed_fonts, load_fonts, tnum, FONTS, INTER, INTER_DISPLAY,
    SYSTEM,
};
pub use icons::{
    glyph, glyph_key, icon, icon_as, icon_inherit, icon_inherit_as, icon_path, icon_size, svg_icon,
    svg_icon_as, svg_icon_inherit, svg_icon_inherit_as,
};
// A Linux window has caption buttons of its own (`chrome.rs`).
#[cfg(not(target_os = "linux"))]
pub use icons::caption_icon;
pub use menu::{menu_hinted, menu_icon, menu_item, menu_keyed, menu_line, menu_title, menu_title_with};
pub use kit::{apply, init_kit};
pub use words::Words;
#[cfg(test)]
pub use {keys::key_spot_take, palette::contrast, sizes::AS_MAC};

// ---- fonts and icons -------------------------------------------------------------------------

/// A small heading in capitals (a settings group, a dialog step, a palette section): the text
/// font in SemiBold. Never mono: mono is for hashes, addresses, paths and the log.
pub fn caps(text: &str, p: &Palette) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _};
    gpui_kit::div()
        .text_size(fs(10.5))
        .line_height(fs(14.))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(p.text_3)
        .child(text.to_uppercase())
}

/// The tick box's side and corner radius (`check_box`).
pub const CHECK_BOX: f32 = 16.;
pub const CHECK_RADIUS: f32 = 4.;

/// The tick box of every list, form and dialog: a 16 px square with 4 px corners in both looks
/// (round 13: a round box in Tablo read as a radio button); ticked, it fills with the accent
/// and shows a check, or a dash when only some of what it stands for is ticked.
pub fn check_box(on: bool, mixed: bool, p: &Palette) -> gpui_kit::Div {
    use gpui_kit::{ParentElement as _, Styled as _, prelude::FluentBuilder as _};
    let filled = on || mixed;
    gpui_kit::div()
        .flex_shrink_0()
        .size(px(CHECK_BOX))
        .rounded(r(CHECK_RADIUS))
        .border(px(1.5))
        .border_color(if filled { p.k } else { p.text_3 })
        .when(filled, |d| d.bg(p.k))
        .middle()
        .when(filled, |d| {
            d.child(svg_icon(if on { "check" } else { "minus" }, 12., p.k_ink))
        })
}
