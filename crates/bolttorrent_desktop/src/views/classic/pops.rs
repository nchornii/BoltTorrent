//! The menus of Classic's bars.

use super::*;

/// Runs `f` once a menu whose line was just pressed has closed and given the focus back to the
/// table: what takes the focus for itself comes after that.
pub(in crate::views) fn after_menu(
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    window.defer(cx, move |window, cx| window.defer(cx, f));
}

/// Where the controls that open menus were drawn last frame, by name: the menus hang from them.
pub(in crate::views) type Probes = Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>;

/// What a menu of the layout runs on the view.
pub(in crate::views) type Run = std::rc::Rc<dyn Fn(&mut ClassicView, &mut Window, &mut Context<ClassicView>)>;

/// A line of a menu of the layout (`ClassicView::popup`).
#[derive(Clone)]
pub(in crate::views) enum Pop {
    Sep,
    Title(&'static str),
    /// A title with something to press at its end: «Приём … Другая…».
    TitleWith(&'static str, &'static str, Run),
    Sub {
        label: String,
        icon: &'static str,
        items: Vec<Pop>,
    },
    Item {
        label: String,
        icon: Option<&'static str>,
        checked: bool,
        disabled: bool,
        run: Run,
    },
}

impl Pop {
    pub(in crate::views) fn sub(label: impl Into<String>, icon: &'static str, items: Vec<Pop>) -> Pop {
        Pop::Sub {
            label: label.into(),
            icon,
            items,
        }
    }

    /// Puts the lines into a menu; they run on `view`.
    pub(in crate::views) fn fill(
        mut menu: PopupMenu,
        items: Vec<Pop>,
        view: &gpui_kit::WeakEntity<ClassicView>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        // A menu with icons gives every line a 16 px slot (its icon, the check or a blank), so
        // the labels line up.
        let slots = items.iter().any(|i| {
            matches!(
                i,
                Pop::Item { icon: Some(_), .. }
                    | Pop::Item { checked: true, .. }
                    | Pop::Sub { .. }
                    | Pop::TitleWith(..)
            )
        });
        for it in items {
            menu = match it {
                Pop::Sep => menu.separator(),
                Pop::Title(t) if slots => menu.item(theme::menu_title(t)),
                Pop::Title(t) => menu.label(t),
                Pop::TitleWith(t, does, run) => {
                    let view = view.clone();
                    menu.item(theme::menu_title_with(t, does).on_click(move |_, window, cx| {
                        let _ = view.update(cx, |this, cx| run(this, window, cx));
                    }))
                }
                Pop::Sub { label, icon, items } => {
                    let view = view.clone();
                    menu.submenu_with_icon(
                        Some(theme::menu_icon(Some(icon), false)),
                        label,
                        window,
                        cx,
                        move |m, w, cx| {
                            // A long list (tags, categories) scrolls. The speeds stand whole while
                            // the window has room for them.
                            let long = items.len() > 18;
                            let speeds = items.iter().any(|i| matches!(i, Pop::TitleWith(..)));
                            let high = crate::chrome::room(w).height - px(16.);
                            let m = m
                                .min_w(px(200.))
                                .when(long, |m| m.scrollable(true))
                                .when(speeds, |m| m.max_h(high));
                            Pop::fill(m, items.clone(), &view, w, cx)
                        },
                    )
                }
                Pop::Item {
                    label,
                    icon,
                    checked,
                    disabled,
                    run,
                } => {
                    let view = view.clone();
                    let mut item = gpui_kit::component::menu::PopupMenuItem::new(label)
                        .checked(checked)
                        .disabled(disabled)
                        .on_click(move |_, window, cx| {
                            let _ = view.update(cx, |this, cx| run(this, window, cx));
                        });
                    if slots {
                        item = item.icon(theme::menu_icon(icon, checked));
                    }
                    menu.item(item)
                }
            };
        }
        menu
    }

    pub(in crate::views) fn item(
        label: impl Into<String>,
        icon: Option<&'static str>,
        run: impl Fn(&mut ClassicView, &mut Window, &mut Context<ClassicView>) + 'static,
    ) -> Pop {
        Pop::Item {
            label: label.into(),
            icon,
            checked: false,
            disabled: false,
            run: std::rc::Rc::new(run),
        }
    }

    pub(in crate::views) fn check(
        label: impl Into<String>,
        checked: bool,
        disabled: bool,
        run: impl Fn(&mut ClassicView, &mut Window, &mut Context<ClassicView>) + 'static,
    ) -> Pop {
        Pop::Item {
            label: label.into(),
            icon: None,
            checked,
            disabled,
            run: std::rc::Rc::new(run),
        }
    }
}

impl ClassicView {
    /// The menu bar shows: by the layout, or for a while by Alt.
    pub(in crate::views) fn menus_shown(&self, cx: &App) -> bool {
        // A Mac has them at the top of the screen (`title::mac`).
        if cfg!(target_os = "macos") {
            return false;
        }
        self.menu_peek || self.model.read(cx).prefs.layout.classic.menu_bar
    }

    /// The row menu (or a menu in its place) goes: it fades out, or goes at once when the keys
    /// closed it. A menu already on its way out is left alone.
    pub(super) fn close_row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.row_menu.as_mut().filter(|m| m.is_open()) else {
            return;
        };
        if m.close() {
            self.row_menu = None;
        }
        window.focus(&self.table_focus, cx);
        cx.notify();
    }

    /// Puts `menu` in the row menu's place, opening at `at` from `corner` (`None`: downward
    /// from the pointer, or upward without room below).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::views) fn show_menu(
        &mut self,
        menu: Entity<PopupMenu>,
        at: Point<Pixels>,
        corner: Option<Anchor>,
        lines: (usize, usize),
        tag: usize,
        by_keys: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let corner = corner.unwrap_or_else(|| {
            let h = pop::height_of(lines.0, lines.1);
            pop::corner_at(at, h, window.viewport_size().height.as_f32())
        });
        let sub = cx.subscribe_in(
            &menu,
            window,
            |this, _, _: &gpui_kit::DismissEvent, window, cx| this.close_row_menu(window, cx),
        );
        let fh = menu.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        self.row_menu = Some(pop::Shown::new(menu, at, corner, tag, by_keys, sub));
        cx.notify();
    }

    /// Whether the row menu's place holds the menu `tag`, open or leaving.
    pub(in crate::views) fn menu_is(&self, tag: usize) -> bool {
        self.row_menu.as_ref().is_some_and(|m| m.tag == tag)
    }

    /// A menu of the layout (the table's header, a sidebar section) at `at`, in the place of
    /// the row menu.
    pub(in crate::views) fn popup(
        &mut self,
        at: Point<Pixels>,
        items: Vec<Pop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_at(at, None, pop::MENU, items, window, cx);
    }

    /// `popup` hanging from a corner of its own (a button's menu).
    pub(in crate::views) fn popup_at(
        &mut self,
        at: Point<Pixels>,
        corner: Option<Anchor>,
        tag: usize,
        items: Vec<Pop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let seps = items.iter().filter(|i| matches!(i, Pop::Sep)).count();
        let lines = (items.len() - seps, seps);
        let view = cx.weak_entity();
        // As high as the window lets it: gpui-component stops a long menu halfway and gives it a
        // bar to scroll, with room for all of it around.
        let high = crate::chrome::room(window).height - px(16.);
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            Pop::fill(menu.min_w(px(220.)).max_h(high), items, &view, window, cx)
        });
        self.show_menu(menu, at, corner, lines, tag, false, window, cx);
    }
}
