//! The kit's own theme: what its boxes, menus and scroll bars take from the window's colours.

use super::*;
use super::keys::{KEY_INK, TICK};

/// `gpui_kit::init` that leaves the Kit no mono font to look for. To learn whether Consolas is
/// installed, the Kit (1.0) also asks for a font nobody has, and on Windows GPUI reads all the
/// system's fonts again for every font it does not find: 12 s at each start on a PC with 2800
/// families. Nothing here is drawn in the Kit's mono font (`font_mono` is ours), so it gets one
/// that is always there.
pub fn init_kit(cx: &mut App) {
    let mut theme = Theme::default();
    theme.mono_font_family = SYSTEM.into();
    cx.set_global(theme);
    gpui_kit::init(cx);
    let kit = ThemeRegistry::global(cx);
    let light = kit.default_light_theme().clone();
    let dark = kit.default_dark_theme().clone();
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
}

/// Puts the tokens of `dark`/`kind` into gpui-component's theme and the `Palette` global, and
/// refreshes the windows. Called at start, when the tab changes, when light/dark changes and
/// when the appearance changes: its preset of the look, accent, fonts, sizes and corners
/// (`crate::appearance`). `mica`: the window is on the Mica backdrop now.
pub fn apply(
    cx: &mut App,
    dark: bool,
    kind: Kind,
    mica: bool,
    look: Look,
    appearance: &Appearance,
) {
    set_live(cx, appearance);
    let p = Palette::themed(dark, kind, mica, look, appearance);
    KEY_INK.with(|k| k.set(p.text_3));
    TICK.with(|k| k.set(p.k_text()));
    cx.set_global(p);
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    let white = gpui_kit::white();
    let clear = gpui_kit::transparent_black();
    Theme::update(cx, |t| {
        t.font_family = font_text().into();
        t.font_size = fs(14.);
        t.radius = r(8.);
        t.radius_lg = r(16.);
        t.shadow = true;
        #[cfg(target_os = "linux")]
        {
            t.window_radius = px(crate::chrome::RADIUS);
        }

        let c = &mut t.colors;
        c.background = p.window_bg();
        c.foreground = p.text;
        c.border = p.line;
        c.input = p.line_2;
        c.ring = p.k;
        c.caret = p.text;
        c.selection = p.k.opacity(0.35);
        c.overlay = p.smoke;
        // Linux draws the frame of a window that lies free (`chrome::linux`).
        c.window_border = if cfg!(target_os = "linux") { p.line_2 } else { clear };

        c.accent = p.raise_2;
        c.accent_foreground = p.text;
        c.muted = p.raise_2;
        c.muted_foreground = p.text_3;
        c.popover = p.menu;
        c.popover_foreground = p.text;
        c.skeleton = p.raise_2;

        c.primary = p.k;
        c.primary_hover = mix(p.k, white, 0.88);
        c.primary_active = mix(p.k, gpui_kit::black(), 0.9);
        c.primary_foreground = p.k_ink;
        c.button_primary = c.primary;
        c.button_primary_hover = c.primary_hover;
        c.button_primary_active = c.primary_active;
        c.button_primary_foreground = c.primary_foreground;

        c.secondary = p.raise_2;
        c.secondary_hover = p.raise_3;
        c.secondary_active = p.raise_2;
        c.secondary_foreground = p.text;
        c.button = p.raise_2;
        c.button_hover = p.raise_3;
        c.button_active = p.raise_2;
        c.button_foreground = p.text;
        c.button_secondary = c.secondary;
        c.button_secondary_hover = c.secondary_hover;
        c.button_secondary_active = c.secondary_active;
        c.button_secondary_foreground = c.secondary_foreground;

        c.danger = p.red;
        c.danger_hover = mix(p.red, gpui_kit::black(), 0.85);
        c.danger_active = mix(p.red, gpui_kit::black(), 0.8);
        c.danger_foreground = white;
        c.button_danger = c.danger;
        c.button_danger_hover = c.danger_hover;
        c.button_danger_active = c.danger_active;
        c.button_danger_foreground = c.danger_foreground;

        c.success = p.green;
        c.success_hover = mix(p.green, white, 0.88);
        c.success_active = mix(p.green, gpui_kit::black(), 0.9);
        c.success_foreground = p.green_ink;
        c.button_success = c.success;
        c.button_success_hover = c.success_hover;
        c.button_success_active = c.success_active;
        c.button_success_foreground = c.success_foreground;

        c.info = p.blue;
        c.info_hover = mix(p.blue, white, 0.88);
        c.info_active = mix(p.blue, gpui_kit::black(), 0.9);
        c.info_foreground = p.blue_ink;
        c.button_info = c.info;
        c.button_info_hover = c.info_hover;
        c.button_info_active = c.info_active;
        c.button_info_foreground = c.info_foreground;

        c.warning = p.amber;
        c.warning_hover = mix(p.amber, white, 0.88);
        c.warning_active = mix(p.amber, gpui_kit::black(), 0.9);
        c.warning_foreground = if dark { DARK_INK } else { white };
        c.button_warning = c.warning;
        c.button_warning_hover = c.warning_hover;
        c.button_warning_active = c.warning_active;
        c.button_warning_foreground = c.warning_foreground;

        c.link = p.k;
        c.link_hover = p.k.opacity(0.8);
        c.link_active = p.k.opacity(0.64);

        c.list = clear;
        c.list_hover = p.raise_2;
        c.list_active = p.k.opacity(0.12);
        c.list_active_border = p.k;
        c.list_even = clear;
        c.list_head = clear;
        c.list_highlight_foreground = p.k;
        c.table = clear;
        c.table_hover = p.raise_2;
        c.table_active = p.k.opacity(0.12);
        c.table_active_border = p.k;
        c.table_even = clear;
        c.table_head = clear;
        c.table_head_foreground = p.text_3;
        c.table_foot = clear;
        c.table_foot_foreground = p.text_2;
        c.table_row_border = p.line;

        c.tab = clear;
        c.tab_active = p.raise_3;
        c.tab_active_foreground = p.text;
        c.tab_bar = clear;
        c.tab_bar_segmented = p.raise_2;
        c.tab_foreground = p.text_2;

        c.title_bar = p.window_bg();
        c.title_bar_border = clear;
        c.status_bar = p.bg_2;
        c.status_bar_border = p.line;
        c.sidebar = clear;
        c.sidebar_foreground = p.text;
        c.sidebar_border = p.line;
        c.sidebar_accent = p.raise_2;
        c.sidebar_accent_foreground = p.text;
        c.sidebar_primary = p.k;
        c.sidebar_primary_foreground = p.k_ink;

        c.scrollbar = clear;
        c.scrollbar_thumb = p.raise_3;
        c.scrollbar_thumb_hover = p.line_2;

        c.progress_bar = p.k;
        c.slider_bar = p.k;
        c.slider_thumb = white;
        c.switch = p.raise_3;
        c.switch_thumb = white;
        c.drag_border = p.k;
        c.drop_target = p.k.opacity(0.1);
        c.accordion = p.raise;
        c.group_box = p.raise;
        c.group_box_foreground = p.text;
        c.description_list_label = p.raise;
        c.description_list_label_foreground = p.text_2;

        c.red = p.red;
        c.red_light = p.red.opacity(0.15);
        c.green = p.green;
        c.green_light = p.green.opacity(0.15);
        c.blue = p.blue;
        c.blue_light = p.blue.opacity(0.15);
        c.yellow = p.amber;
        c.yellow_light = p.amber.opacity(0.15);
        c.chart_1 = p.k;
        c.chart_2 = p.blue;
        c.chart_3 = p.amber;
        c.chart_4 = p.red;
        c.chart_5 = p.gray;
        c.chart_grid = p.line;
        c.chart_bullish = p.green;
        c.chart_bearish = p.red;
    });
}
