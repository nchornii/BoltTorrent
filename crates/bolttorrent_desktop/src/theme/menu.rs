//! The items of the kit's menus as the window draws them.

use super::*;
use super::keys::TICK;

/// The height of a line in every menu and list of choices of a look: roomy in Tablo; in Classic
/// that of gpui-kit's own menus (1.625 of its text), which its menu bar and rows open.
pub fn menu_line(p: &Palette) -> Pixels {
    match p.look {
        Look::Tablo => px(12.) + fs(20.),
        Look::Classic => fs(14.) * 1.625,
    }
}

/// A line of a gpui-kit menu, [`menu_line`] high. Give it a `menu_icon`, a blank one too, where
/// another line of the menu has one.
pub fn menu_item(label: impl Into<SharedString>) -> gpui_kit::component::menu::PopupMenuItem {
    use gpui_kit::{ParentElement as _, Styled as _, div};
    let label = label.into();
    let name = label.clone();
    gpui_kit::component::menu::PopupMenuItem::element(move |_, cx| {
        div()
            .rest()
            .min_h(menu_line(&colors(cx)))
            .flex()
            .items_center()
            .child(div().min_w_0().truncate().child(label.clone()))
    })
    .accessibility_label(name)
}

/// A gpui-kit menu line's icon at 16 px: `name` as a line, else the check when `checked` (in the
/// accent, as in every list of choices), else a blank 16 px slot. Give one to every line of a menu that has icons: gpui-kit's own check and
/// blank are 12 px, and the labels would not line up. The menu puts only 4 px between an icon
/// and its text, too tight beside a label: 4 more here, so the two read as one item but do not
/// touch.
pub fn menu_icon(name: Option<&str>, checked: bool) -> gpui_kit::component::Icon {
    use gpui_kit::{Styled as _, component::Sizable as _};
    let icon = gpui_kit::component::Icon::empty();
    match (name, checked) {
        (Some(n), _) => icon.path(icon_path(n, false)),
        (None, true) => icon.path(icon_path("check", false)).text_color(TICK.with(std::cell::Cell::get)),
        (None, false) => icon,
    }
    .with_size(px(16.))
    .mr(px(4.))
}

/// A gpui-kit menu's section title in a menu with icons: its words after a blank 16 px slot,
/// where the items' labels start (gpui-kit's own title keeps a 12 px slot).
pub fn menu_title(text: &'static str) -> gpui_kit::component::menu::PopupMenuItem {
    use gpui_kit::ParentElement as _;
    gpui_kit::component::menu::PopupMenuItem::element(move |_, _| gpui_kit::div().child(text))
        .icon(menu_icon(None, false))
        .disabled(true)
}

/// [`menu_title`] that is a line to press as well: what the press does stands at its right end,
/// so that a list with one more way costs no line of its own.
pub fn menu_title_with(
    text: &'static str,
    does: &'static str,
) -> gpui_kit::component::menu::PopupMenuItem {
    use gpui_kit::{ParentElement as _, Styled as _, div};
    gpui_kit::component::menu::PopupMenuItem::element(move |_, cx| {
        let p = colors(cx);
        // As high as a title, not as a line: in Tablo's roomy menu that is less.
        let high = menu_line(&p).min(fs(28.));
        div()
            .rest()
            .min_h(high)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(div().min_w_0().truncate().text_color(p.text_3).child(text))
            .child(div().flex_shrink_0().child(does))
    })
    .accessibility_label(format!("{text}: {does}"))
    .icon(menu_icon(None, false))
}

/// A gpui-kit menu's line with its shortcut faint on the right, as Tablo's own menu shows it.
pub fn menu_hinted(
    label: impl Into<SharedString>,
    keys: &'static str,
    disabled: bool,
) -> gpui_kit::component::menu::PopupMenuItem {
    menu_keyed(label, crate::keys::shown(keys), disabled)
}

/// [`menu_hinted`] with the keys as they are written here already.
pub fn menu_keyed(
    label: impl Into<SharedString>,
    keys: String,
    disabled: bool,
) -> gpui_kit::component::menu::PopupMenuItem {
    use gpui_kit::{ParentElement as _, Styled as _, div};
    let label = label.into();
    let keys = SharedString::from(keys);
    let name = label.clone();
    gpui_kit::component::menu::PopupMenuItem::element(move |_, cx| {
        let p = colors(cx);
        div()
            .rest()
            .min_h(menu_line(&p))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(div().min_w_0().truncate().child(label.clone()))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(fs(11.5))
                    .text_color(if disabled { p.faint } else { p.text_3 })
                    .child(keys.clone()),
            )
    })
    .accessibility_label(name)
    .disabled(disabled)
}
