//! Layout («Раскладка»): the title bar's tabs (their order, names, Air in one of its own), which
//! panels show and where they dock, the table's columns, Tablo's tiles, the panels in windows of
//! their own, and a reset to the defaults. The values live in `crate::layout::Layout`; changes go
//! through `AppModel::edit_layout` and the Settings toast «Сохранено · Отменить» takes them back.
//! Everything the window does by drag (move a tab, a column, a section, a tile) is here too: the
//! lines of every list drag by their grip, and arrows move them a step for the keyboard and for
//! those who never drag.
//!
//! In the groups and rows of «Группы»; a list is a wide row, and every part shows the changed
//! mark against the layout out of the box (`Layout::reset`).

use gpui_kit::{
    Context, Div, DragMoveEvent, FontWeight, InteractiveElement as _, ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{Key, SettingsView, ui};
use crate::{
    api::{AppSettings, Kind},
    i18n::{L, Lang, lang},
    layout::{
        ClassicLayout, Column, InspectorDock, Layout, PaneDock, Panel, Section, StatusItem,
        TabloLayout, Tile,
    },
    model::AppModel,
    prefs::Look,
    tabs::{TabId, Tabs},
    theme::{self, Palette},
    views::{dialogs::tip, drag, popout},
};

/// A line of one of the lists below, dragged by its grip: the list, and where the line stands.
#[derive(Clone, Copy)]
pub(super) struct RowMove(&'static str, usize);

/// Moves the item at `from` before (`after == false`) or after the one at `target`.
fn reorder<T>(v: &mut Vec<T>, from: usize, target: usize, after: bool) {
    if from == target || from >= v.len() || target >= v.len() {
        return;
    }
    let x = v.remove(from);
    let mut to = target + usize::from(after);
    if from < to {
        to -= 1;
    }
    v.insert(to.min(v.len()), x);
}

/// What a tab shows, as a quiet line beside its name.
fn tab_line(t: TabId) -> &'static str {
    match t {
        TabId::Air => L("What you seed through the VPN", "Что вы раздаёте через VPN"),
        TabId::Intake => L("What you download", "Что вы скачиваете"),
        TabId::Stats => L("Days, records, badges", "Дни, рекорды, значки"),
        TabId::All => L("Downloads and seeds", "Загрузки и раздачи"),
    }
}

/// The keys that open the `n` tabs of the bar, as many as there are.
fn tab_keys(n: usize) -> String {
    crate::i18n::here(match (lang(), n) {
        (Lang::En, 1) => "Ctrl+1 opens it.".to_owned(),
        (Lang::Ru, 1) => "Ctrl+1 открывает её.".to_owned(),
        (Lang::En, 2) => "Ctrl+1 and 2 open them in this order.".to_owned(),
        (Lang::Ru, 2) => "Ctrl+1 и 2 открывают их в этом порядке.".to_owned(),
        (Lang::En, _) => "Ctrl+1, 2 and 3 open them in this order.".to_owned(),
        (Lang::Ru, _) => "Ctrl+1, 2 и 3 открывают их в этом порядке.".to_owned(),
    })
}

/// A 28 px square button with a Lucide icon and its hint; a disabled one is quiet.
fn mini(
    id: impl Into<SharedString>,
    icon: &'static str,
    hint: &'static str,
    enabled: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (hover_bg, hover_fg, press_bg) = (p.raise_2, p.text, p.raise_3);
    div()
        .id(id.into())
        .flex_shrink_0()
        .size(px(28.))
        .rounded(theme::r(6.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(if enabled {
            p.text_2
        } else {
            p.text_3.opacity(0.5)
        })
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .active(move |s| s.bg(press_bg).text_color(hover_fg))
        })
        // The eye of what is shown is solid.
        .child(theme::svg_icon_inherit_as(icon, 16., icon == "eye"))
        .tooltip(tip(hint))
}

/// Which network a tile speaks of, as a quiet line.
fn tile_net(t: Tile) -> &'static str {
    match (t.of(Kind::Intake), t.of(Kind::Air)) {
        (true, true) => L("Both networks", "Обе сети"),
        (true, false) => L("Regular network", "Обычная сеть"),
        _ => L("Air · VPN seeding", "Эфир · раздача через VPN"),
    }
}

/// The frame of an ordered list in a wide row: lines under one another with hairlines.
fn list_box(p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(theme::r(8.))
        .border_1()
        .border_color(p.line)
        .bg(ui::field_bg(p))
        .overflow_hidden()
}

/// One line of a list; `last` has no hairline under it.
fn list_line(last: bool, p: &Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(40.))
        .pt(px(4.))
        .pb(px(4.))
        .pr(px(6.))
        .pl(px(12.))
        .when(!last, |d| d.border_b_1().border_color(p.line))
}

/// The name of a line (cut with an ellipsis) and optional quiet words, in a column after it.
fn line_text(name: &'static str, line: Option<SharedString>, p: &Palette) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                // In a Mac's smallest window the name gives room to the line.
                .when(line.is_some(), |d| d.w(px(200. * ui::text_scale())).flex_shrink(1.))
                .min_w_0()
                .truncate()
                .text_size(theme::fs(13.))
                .line_height(theme::fs(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text)
                .child(name),
        )
        .when_some(line, |d, s| {
            d.child(
                div()
                    .flex_1()
                    .min_w(px(100. * ui::text_scale()))
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(18.))
                    .text_color(p.text_2)
                    .child(s),
            )
        })
}

/// Puts a whole layout back, the tabs through `edit_tabs` (a merged tab split again gives
/// each list its selection back).
fn put_layout(m: &mut AppModel, l: Layout, cx: &mut Context<AppModel>) {
    let tabs = l.tabs.clone();
    m.edit_tabs(|t| *t = tabs, cx);
    m.set_layout(l, cx);
}

impl SettingsView {
    /// Changes the arrangement; it is saved a moment later, and «Отменить» puts it back.
    fn edit_arrangement(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Layout)) {
        let before = self.model.read(cx).prefs.layout.clone();
        self.model.update(cx, |m, cx| m.edit_layout(edit, cx));
        self.layout_saved(before, cx);
    }

    /// Changes the title bar's tabs, as `edit_arrangement`.
    fn edit_tab_bar(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Tabs)) {
        let before = self.model.read(cx).prefs.layout.clone();
        self.model.update(cx, |m, cx| m.edit_tabs(edit, cx));
        self.layout_saved(before, cx);
    }

    /// The layout was `before`: if it changed, the toast offers to put it back.
    fn layout_saved(&mut self, before: Layout, cx: &mut Context<Self>) {
        if self.model.read(cx).prefs.layout != before {
            self.saved(
                move |this, cx| this.model.update(cx, |m, cx| put_layout(m, before, cx)),
                cx,
            );
        }
    }

    /// A drag over line `i` of `list`: the marker goes to the half the pointer is in.
    fn row_drag_over(
        &mut self,
        list: &'static str,
        i: usize,
        ev: &DragMoveEvent<RowMove>,
        cx: &mut Context<Self>,
    ) {
        if ev.drag(cx).0 != list {
            return;
        }
        let (b, at) = (ev.bounds, ev.event.position);
        if !b.contains(&at) {
            // Off this line: its marker goes (else it stays on the last line passed when the
            // pointer leaves the list, and letting go there would move nothing).
            if matches!(self.row_drop, Some((l, k, _)) if l == list && k == i) {
                self.row_drop = None;
                cx.notify();
            }
            return;
        }
        let after = at.y > b.center().y;
        if self.row_drop != Some((list, i, after)) {
            self.row_drop = Some((list, i, after));
            cx.notify();
        }
    }

    /// The grip a line of `list` is dragged by; the ghost under the pointer carries `name`.
    fn grip(
        &self,
        list: &'static str,
        i: usize,
        name: SharedString,
        icon: Option<&'static str>,
        p: &Palette,
    ) -> Stateful<Div> {
        let hover = p.text;
        div()
            .id(SharedString::from(format!("{list}-grip-{i}")))
            .flex_shrink_0()
            .w(px(18.))
            .h(px(28.))
            .ml(px(-6.))
            .rounded(theme::r(5.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(p.text_3)
            .cursor_grab()
            .hover(move |s| s.text_color(hover))
            .child(theme::svg_icon_inherit("grip-vertical", 16.))
            .tooltip(tip(L("Drag to move", "Перетащите, чтобы переставить")))
            .on_drag(RowMove(list, i), move |_, at, _, cx| {
                drag::Ghost::new(name.clone(), Some(icon.unwrap_or("grip-vertical")), at, cx)
            })
    }

    /// Line `i` of `list` as a place to drop another line of it: the marker where that one
    /// would land, and `drop(layout, from, target, after)` when it is let go.
    fn droppable(
        &self,
        line: Div,
        list: &'static str,
        i: usize,
        p: &Palette,
        cx: &mut Context<Self>,
        drop: impl Fn(&mut Layout, usize, usize, bool) + 'static,
    ) -> Div {
        let marker = match self.row_drop {
            Some((l, at, after)) if l == list && at == i => {
                Some(drag::marker(false, p.k).map(|d| {
                    if after {
                        d.bottom(px(-1.))
                    } else {
                        d.top(px(-1.))
                    }
                }))
            }
            _ => None,
        };
        line.relative()
            .children(marker)
            .on_drag_move(
                cx.listener(move |this, ev: &DragMoveEvent<RowMove>, _, cx| {
                    this.row_drag_over(list, i, ev, cx)
                }),
            )
            .on_drop(cx.listener(move |this, m: &RowMove, _, cx| {
                if m.0 != list {
                    return;
                }
                if let Some((l, target, after)) = this.row_drop.take()
                    && l == list
                {
                    let from = m.1;
                    this.edit_arrangement(cx, |l| drop(l, from, target, after));
                }
                cx.notify();
            }))
    }

    /// One line of an ordered list: its grip, its name, a show/hide eye, and up and down.
    /// `drop(layout, from, target, after)` moves a line; the arrows use it too.
    #[allow(clippy::too_many_arguments)]
    fn order_item(
        &self,
        id: String,
        list: &'static str,
        i: usize,
        n: usize,
        name: &'static str,
        line: Option<SharedString>,
        shown: Option<bool>,
        p: &Palette,
        cx: &mut Context<Self>,
        toggle: impl Fn(&mut Layout) + 'static,
        drop: impl Fn(&mut Layout, usize, usize, bool) + Clone + 'static,
    ) -> Div {
        let (first, last) = (i == 0, i + 1 == n);
        let (step_up, step) = (drop.clone(), drop.clone());
        let item = list_line(last, p)
            .when(shown == Some(false), |d| d.opacity(0.6))
            .child(self.grip(list, i, name.into(), None, p))
            .child(line_text(name, line, p))
            .when_some(shown, |d, on| {
                d.child(
                    mini(
                        format!("{id}-eye"),
                        if on { "eye" } else { "eye-off" },
                        if on {
                            L("Shown: click to hide", "Видно: нажмите, чтобы скрыть")
                        } else {
                            L("Hidden: click to show", "Скрыто: нажмите, чтобы показать")
                        },
                        true,
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_arrangement(cx, |l| toggle(l));
                    })),
                )
            })
            .child(
                mini(
                    format!("{id}-up"),
                    "circle-chevron-up",
                    L("Move up", "Выше"),
                    !first,
                    p,
                )
                .when(!first, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_arrangement(cx, |l| step_up(l, i, i - 1, false));
                    }))
                }),
            )
            .child(
                mini(
                    format!("{id}-down"),
                    "circle-chevron-down",
                    L("Move down", "Ниже"),
                    !last,
                    p,
                )
                .when(!last, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_arrangement(cx, |l| step(l, i, i + 1, true));
                    }))
                }),
            );
        self.droppable(item, list, i, p, cx, drop)
    }

    // ---- tabs ----------------------------------------------------------------------------------

    /// «Вкладки»: the bar's tabs (a line each with its grip, a box for its name — empty: its own
    /// name —, up and down; Statistics has an eye), then, while Air is on, whether it has a
    /// tab of its own. `tabs`: as they show.
    fn tabs_group(
        &mut self,
        tabs: &Tabs,
        air: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        const LIST: &str = "lay-tabs";
        let d = Tabs::default();
        let shown = tabs.shown();
        let mut rows = shown.clone();
        if tabs.stats_hidden {
            rows.push(TabId::Stats);
        }
        let n_shown = shown.len();
        let drop = {
            let (shown, merged) = (shown.clone(), tabs.merged);
            move |l: &mut Layout, from: usize, target: usize, after: bool| {
                if let (Some(&a), Some(&b)) = (shown.get(from), shown.get(target)) {
                    // Moved as they show; the choice to split them stays as it was.
                    let chosen = std::mem::replace(&mut l.tabs.merged, merged);
                    l.tabs.move_to(a, b, after);
                    l.tabs.merged = chosen;
                }
            }
        };
        // What a tab shows is said beside its name where two lines of it have the room: not in a
        // Mac's smallest window.
        let room = window.viewport_size().width.as_f32() - 746. > 90. * ui::text_scale();
        let mut list = list_box(p);
        for (i, &t) in rows.iter().enumerate() {
            let hidden = i >= n_shown;
            let (first, last_shown) = (i == 0, i + 1 >= n_shown);
            let id = format!("lay-tab-{t:?}");
            let state = self.field(
                Key::TabName(t),
                Some(tabs.names.get(&t).cloned().unwrap_or_default()),
                t.default_name(),
                window,
                cx,
            );
            let focus = gpui_kit::Focusable::focus_handle(state.read(cx), cx);
            let focused = focus.is_focused(window);
            let name_box = ui::text_box(&state, focus, focused, false, Some(190.), p);
            let lead = if hidden {
                div().flex_shrink_0().w(px(18.)).ml(px(-6.))
            } else {
                div().child(self.grip(LIST, i, tabs.name(t).into(), Some(t.icon()), p))
            };
            let (up, down) = (drop.clone(), drop.clone());
            let mut row = list_line(i + 1 == rows.len(), p)
                .child(lead)
                .child(
                    div()
                        .flex_shrink_0()
                        .when(hidden, |d| d.opacity(0.6))
                        .child(theme::svg_icon(t.icon(), 16., p.text_3)),
                )
                .child(name_box)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .line_clamp(2)
                        .text_ellipsis()
                        .text_size(theme::fs(12.5))
                        .text_color(p.text_2)
                        .when(room, |d| d.child(if hidden {
                            // The key after the shown tabs' opens a hidden Statistics.
                            let n = n_shown + 1;
                            crate::i18n::here(match lang() {
                                Lang::En => format!("Hidden: Ctrl+{n} still opens it"),
                                Lang::Ru => format!("Скрыта: Ctrl+{n} по-прежнему открывает"),
                            })
                        } else {
                            tab_line(t).to_owned()
                        })),
                );
            if t == TabId::Stats {
                row = row.child(
                    mini(
                        format!("{id}-eye"),
                        if hidden { "eye-off" } else { "eye" },
                        if hidden {
                            L("Hidden: click to show", "Скрыта: нажмите, чтобы показать")
                        } else {
                            L("Shown: click to hide", "Видна: нажмите, чтобы скрыть")
                        },
                        true,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.edit_tab_bar(cx, |t| t.stats_hidden = !t.stats_hidden);
                    })),
                );
            }
            row = row
                .child(
                    mini(
                        format!("{id}-up"),
                        "circle-chevron-up",
                        L("Move left", "Левее"),
                        !hidden && !first,
                        p,
                    )
                    .when(!hidden && !first, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_arrangement(cx, |l| up(l, i, i - 1, false));
                        }))
                    }),
                )
                .child(
                    mini(
                        format!("{id}-down"),
                        "circle-chevron-down",
                        L("Move right", "Правее"),
                        !hidden && !last_shown,
                        p,
                    )
                    .when(!hidden && !last_shown, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_arrangement(cx, |l| down(l, i, i + 1, true));
                        }))
                    }),
                );
            list = list.child(if hidden {
                row
            } else {
                self.droppable(row, LIST, i, p, cx, drop.clone())
            });
        }

        // The bar apart from splitting (that has a row of its own).
        let bar_changed =
            tabs.order != d.order || tabs.names != d.names || tabs.stats_hidden != d.stats_hidden;
        let bar = ui::Row::new(
            "lay-tabs-row",
            L("Tabs of the title bar", "Вкладки в\u{a0}заголовке окна"),
        )
        .hint(format!(
            "{} {}",
            L(
                "Their order and names; an empty box keeps the tab's own name. In the window: drag a tab, double click it to rename it, right click it for the rest.",
                "Порядок и названия; пустое поле оставляет вкладке её имя. В\u{a0}окне: перетащите вкладку, двойной щелчок переименовывает, правый щелчок\u{a0}— остальное.",
            ),
            tab_keys(n_shown)
        ))
        .keywords("tabs rename order statistics вкладки переименовать порядок статистика")
        .wide()
        .control(list)
        .changed(
            bar_changed,
            cx.listener(|this, _, _, cx| {
                this.edit_tab_bar(cx, |t| {
                    *t = Tabs {
                        merged: t.merged,
                        ..Tabs::default()
                    }
                })
            }),
        );
        let group = ui::Group::new(L("Tabs", "Вкладки")).row(bar);
        if !air {
            return group;
        }
        let split = ui::switch_row(
            "lay-tabs-split",
            !tabs.merged,
            L(
                "Separate tabs: downloads and seeding through a VPN",
                "Отдельные вкладки: загрузки и\u{a0}раздача через VPN",
            ),
            p,
            window,
            cx,
        )
        .hint(L(
            "Off: one list, with trouble first, then downloads, then what you seed. In Tablo the speed tile's switch picks which of the two networks the tiles show.",
            "Выключено: один список, сначала ошибки, потом загрузки, потом раздачи. В\u{a0}Табло переключатель в\u{a0}плитке скорости выбирает, о\u{a0}какой из двух сетей говорят плитки",
        ))
        .keywords("merge split all together объединить разделить все вместе")
        .on_click(cx.listener(|this, _, _, cx| this.edit_tab_bar(cx, |t| t.merged = !t.merged)))
        .changed(
            tabs.merged != d.merged,
            cx.listener(move |this, _, _, cx| this.edit_tab_bar(cx, |t| t.merged = d.merged)),
        );
        group.row(split)
    }

    // ---- Tablo ---------------------------------------------------------------------------------

    fn tablo_group(
        &mut self,
        t: &TabloLayout,
        d: &TabloLayout,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let docks = [
            (InspectorDock::Left, L("Left", "Слева")),
            (InspectorDock::Right, L("Right", "Справа")),
            (InspectorDock::Hidden, L("Hidden", "Скрыта")),
        ];
        let dock = ui::choice("lay-insp", &docks, t.inspector, p, |v| {
            Box::new(cx.listener(move |this, _, _, cx| {
                this.edit_arrangement(cx, |l| l.tablo.inspector = v);
            }))
        });
        let width_line = match t.inspector_w {
            Some(w) => match lang() {
                Lang::En => format!("{w:.0} px, set by dragging its edge."),
                Lang::Ru => format!("{w:.0} пкс\u{a0}— задана перетаскиванием края"),
            },
            // The widths of `layout::Tablo::inspector_width`.
            None => {
                let (wide, narrow) = (crate::layout::INSPECTOR_W, crate::layout::INSPECTOR_NARROW);
                match lang() {
                    Lang::En => format!(
                        "Follows the window: {wide:.0} px, {narrow:.0} in a narrow one. Drag its inner edge to change it."
                    ),
                    Lang::Ru => format!(
                        "Следует за окном: {wide:.0} пкс, в\u{a0}узком\u{a0}— {narrow:.0}. Перетащите внутренний край, чтобы изменить"
                    ),
                }
            }
        };

        // Without Air its tiles are not listed; they keep their places (`at`) for when it is on.
        let air = self.air_on(cx);
        let at: Vec<usize> = (0..t.tiles.len())
            .filter(|&i| air || t.tiles[i].of(Kind::Intake))
            .collect();
        let n = at.len();
        let mut tiles = list_box(p);
        for (i, tile) in at.iter().map(|&i| t.tiles[i]).enumerate() {
            let shown = !t.hidden_tiles.contains(&tile);
            let at = at.clone();
            tiles = tiles.child(self.order_item(
                format!("lay-tile-{tile:?}"),
                "lay-tiles",
                i,
                n,
                tile.name(),
                air.then(|| tile_net(tile).into()),
                Some(shown),
                p,
                cx,
                move |l| l.tablo.toggle_tile(tile),
                move |l, from, to, after| {
                    if let (Some(&from), Some(&to)) = (at.get(from), at.get(to)) {
                        reorder(&mut l.tablo.tiles, from, to, after);
                    }
                },
            ));
        }
        let (d_tiles, d_hidden) = (d.tiles.clone(), d.hidden_tiles.clone());
        let (d_hero, d_dock) = (d.hero, d.inspector);

        let hero = ui::switch_row("lay-hero", t.hero, L("Row of tiles", "Ряд плиток"), p, window, cx)
            .hint(L(
                "The speed, the chart and the small tiles over the list. Ctrl+H makes it compact for a while.",
                "Скорость, график и малые плитки над списком. Ctrl+H ненадолго делает его компактным",
            ))
            .keywords("hero")
            .on_click(cx.listener(|this, _, _, cx| {
                this.edit_arrangement(cx, |l| l.tablo.hero = !l.tablo.hero);
            }))
            .changed(
                t.hero != d_hero,
                cx.listener(move |this, _, _, cx| {
                    this.edit_arrangement(cx, |l| l.tablo.hero = d_hero)
                }),
            );
        let tiles_row = ui::Row::new("lay-tiles-row", L("Tiles", "Плитки"))
            .hint(L(
                "Their order in the row. In the window: drag a tile by its title, right click it to hide it.",
                "Порядок в\u{a0}ряду. В\u{a0}окне: перетащите плитку за заголовок, правый щелчок скрывает её",
            ))
            .wide()
            .control(tiles)
            .changed(
                t.tiles != d.tiles || t.hidden_tiles != d.hidden_tiles,
                cx.listener(move |this, _, _, cx| {
                    let (tiles, hidden) = (d_tiles.clone(), d_hidden.clone());
                    this.edit_arrangement(cx, |l| {
                        l.tablo.tiles = tiles;
                        l.tablo.hidden_tiles = hidden;
                    })
                }),
            );
        let inspector = ui::Row::new("lay-insp-row", L("Details column", "Колонка подробностей"))
            .hint(width_line)
            .keywords("details panel column подробности панель колонка")
            .control(dock)
            .when(t.inspector_w.is_some(), |r| {
                r.below(
                    ui::button(
                        "lay-insp-auto",
                        Some("columns-3"),
                        L("Width by the window", "Ширина по окну"),
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.edit_arrangement(cx, |l| l.tablo.inspector_w = None);
                    })),
                )
            })
            .changed(
                t.inspector != d_dock,
                cx.listener(move |this, _, _, cx| {
                    this.edit_arrangement(cx, |l| l.tablo.inspector = d_dock)
                }),
            );
        ui::Group::new(L("Tablo", "Табло")).rows([hero, tiles_row, inspector])
    }

    // ---- Classic -------------------------------------------------------------------------------

    fn classic_group(
        &mut self,
        c: &ClassicLayout,
        d: &ClassicLayout,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let docks = [
            (PaneDock::Bottom, L("Below", "Снизу")),
            (PaneDock::Right, L("Right", "Справа")),
            (PaneDock::Hidden, L("Hidden", "Скрыта")),
        ];
        let dock = ui::choice("lay-pane", &docks, c.pane, p, |v| {
            Box::new(cx.listener(move |this, _, _, cx| {
                this.edit_arrangement(cx, |l| l.classic.pane = v);
                this.model.update(cx, |m, cx| m.fold_pane(false, cx));
            }))
        });
        let d_pane = d.pane;
        let pane = ui::Row::new("lay-pane-row", L("Details pane", "Панель подробностей"))
            .hint(L(
                "Under the table or beside it; its edge resizes it, Ctrl+J folds it.",
                "Под таблицей или справа от неё; край меняет размер, Ctrl+J сворачивает",
            ))
            .control(dock)
            .changed(
                c.pane != d_pane,
                cx.listener(move |this, _, _, cx| {
                    this.edit_arrangement(cx, |l| l.classic.pane = d_pane)
                }),
            );

        let side_line = match lang() {
            Lang::En => format!(
                "{:.0} px. Drag its right edge to change it; a double click there makes it 214 again.",
                c.side_w
            ),
            Lang::Ru => format!(
                "{:.0} пкс. Перетащите правый край, чтобы изменить; двойной щелчок по нему вернёт\u{a0}214",
                c.side_w
            ),
        };
        let d_side = d.side;
        let side = ui::switch_row(
            "lay-side",
            c.side,
            L("Sidebar", "Боковая панель"),
            p,
            window,
            cx,
        )
        .hint(side_line)
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_arrangement(cx, |l| l.classic.side = !l.classic.side);
        }))
        .changed(
            c.side != d_side,
            cx.listener(move |this, _, _, cx| {
                this.edit_arrangement(cx, |l| l.classic.side = d_side)
            }),
        );

        // The sidebar's sections; its networks are a choice only with Air (`at`: as the tiles).
        let air = self.air_on(cx);
        let at: Vec<usize> = (0..c.sections.len())
            .filter(|&i| air || c.sections[i] != Section::Network)
            .collect();
        let n = at.len();
        let mut sections = list_box(p);
        for (i, s) in at.iter().map(|&i| c.sections[i]).enumerate() {
            let at = at.clone();
            let folded = c.folded(s);
            let line: SharedString = if folded {
                L("Folded", "Свёрнут").into()
            } else {
                L("Open", "Развёрнут").into()
            };
            sections = sections.child(
                self.order_item(
                    format!("lay-sec-{s:?}"),
                    "lay-sections",
                    i,
                    n,
                    s.name(),
                    Some(line),
                    Some(!c.hidden_sections.contains(&s)),
                    p,
                    cx,
                    move |l| l.classic.toggle_section(s),
                    move |l, from, to, after| {
                        if let (Some(&from), Some(&to)) = (at.get(from), at.get(to)) {
                            reorder(&mut l.classic.sections, from, to, after);
                        }
                    },
                )
                .child(
                    mini(
                        format!("lay-sec-{s:?}-fold"),
                        if folded {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        if folded {
                            L("Unfold", "Развернуть")
                        } else {
                            L("Fold", "Свернуть")
                        },
                        true,
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_arrangement(cx, |l| l.classic.toggle_fold(s));
                    })),
                ),
            );
        }
        let d_sections = (
            d.sections.clone(),
            d.hidden_sections.clone(),
            d.folded_sections.clone(),
        );
        let sections_row = ui::Row::new(
            "lay-sections-row",
            L("Sidebar sections", "Разделы боковой панели"),
        )
        .hint(L(
            "In the window: click a section's name to fold it, drag it to move it.",
            "В\u{a0}окне: щелчок по названию раздела сворачивает его, перетаскивание переставляет",
        ))
        .wide()
        .control(sections)
        .changed(
            (
                c.sections.clone(),
                c.hidden_sections.clone(),
                c.folded_sections.clone(),
            ) != d_sections,
            cx.listener(move |this, _, _, cx| {
                let (s, h, f) = d_sections.clone();
                this.edit_arrangement(cx, |l| {
                    l.classic.sections = s;
                    l.classic.hidden_sections = h;
                    l.classic.folded_sections = f;
                })
            }),
        );

        // The table's columns.
        let n = c.columns.len();
        let mut columns = list_box(p);
        for (i, col) in c.columns.iter().copied().enumerate() {
            let line: SharedString = if col == Column::Name {
                L("Takes the rest", "Занимает остальное").into()
            } else {
                let w = c.width_of(col);
                let set = c.widths.contains_key(&col);
                match (lang(), set) {
                    (Lang::En, true) => format!("{w:.0} px, set by hand"),
                    (Lang::En, false) => format!("{w:.0} px"),
                    (Lang::Ru, true) => format!("{w:.0} пкс, задана вручную"),
                    (Lang::Ru, false) => format!("{w:.0} пкс"),
                }
                .into()
            };
            columns = columns.child(self.order_item(
                format!("lay-col-{col:?}"),
                "lay-columns",
                i,
                n,
                col.name(),
                Some(line),
                (col != Column::Name).then(|| !c.hidden.contains(&col)),
                p,
                cx,
                move |l| l.classic.toggle_column(col),
                |l, from, to, after| reorder(&mut l.classic.columns, from, to, after),
            ));
        }
        let mut out_of_box = c.clone();
        out_of_box.reset_columns();
        let columns_row = ui::Row::new("lay-columns-row", L("Table columns", "Колонки таблицы"))
            .hint(L(
                "In the window: drag a header to move its column, drag its edge to resize it (a double click fits it), right click the header for this list. A narrow window still lets the minor ones go.",
                "В\u{a0}окне: перетащите заголовок, чтобы переставить колонку, его край\u{a0}— чтобы изменить ширину (двойной щелчок\u{a0}— по содержимому); правый щелчок по заголовкам\u{a0}— этот же список. Узкое окно по-прежнему убирает второстепенные",
            ))
            .keywords("width ширина")
            .wide()
            .control(columns)
            .changed(
                out_of_box != *c,
                cx.listener(|this, _, _, cx| {
                    this.edit_arrangement(cx, |l| l.classic.reset_columns());
                }),
            );

        let (d_labels, d_menu) = (d.labels, d.menu_bar);
        let labels = ui::switch_row(
            "lay-labels",
            c.labels,
            L(
                "Labels on the toolbar",
                "Подписи на кнопках панели инструментов",
            ),
            p,
            window,
            cx,
        )
        .hint(L(
            "Off: the buttons keep only their icons; the hints still say what they do.",
            "Выкл.: у\u{a0}кнопок остаются только значки, подсказки по-прежнему объясняют",
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_arrangement(cx, |l| l.classic.labels = !l.classic.labels);
        }))
        .changed(
            c.labels != d_labels,
            cx.listener(move |this, _, _, cx| {
                this.edit_arrangement(cx, |l| l.classic.labels = d_labels)
            }),
        );
        let menu = ui::switch_row(
            "lay-menu",
            c.menu_bar,
            L("Menu bar", "Строка меню"),
            p,
            window,
            cx,
        )
        .hint(L(
            "Off: Alt shows it for a while, as in other Windows programs.",
            "Выкл.: Alt ненадолго показывает её, как в\u{a0}других программах Windows",
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_arrangement(cx, |l| l.classic.menu_bar = !l.classic.menu_bar);
        }))
        .changed(
            c.menu_bar != d_menu,
            cx.listener(move |this, _, _, cx| {
                this.edit_arrangement(cx, |l| l.classic.menu_bar = d_menu)
            }),
        );

        // The status bar's parts, as chips; the adapter's only with Air.
        let mut chips = div().flex().flex_wrap().gap(px(6.));
        let parts = StatusItem::ALL.into_iter();
        for item in parts.filter(|&i| air || i != StatusItem::Vpn) {
            chips = chips.child(
                ui::chip(format!("lay-sb-{item:?}"), item.name(), c.shows(item), p).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.edit_arrangement(cx, |l| l.classic.toggle_status(item));
                    }),
                ),
            );
        }
        let d_status = d.status_hidden.clone();
        let status = ui::Row::new("lay-status-row", L("Status bar", "Строка состояния"))
            .hint(L(
                "The parts it shows; a right click on the bar offers the same.",
                "Что в\u{a0}ней видно; правый щелчок по строке предлагает то же",
            ))
            .wide()
            .control(chips)
            .changed(
                c.status_hidden != d_status,
                cx.listener(move |this, _, _, cx| {
                    let hidden = d_status.clone();
                    this.edit_arrangement(cx, |l| l.classic.status_hidden = hidden)
                }),
            );

        ui::Group::new(L("Classic", "Классика"))
            .rows([pane, side, sections_row, columns_row, labels])
            // A Mac has its menus at the top of the screen.
            .rows((!cfg!(target_os = "macos")).then_some(menu))
            .rows([status])
    }

    pub(super) fn layout(
        &mut self,
        _app: &AppSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // A drag let go outside the lists leaves no marker behind.
        if !cx.has_active_drag() {
            self.row_drop = None;
        }
        let l = self.model.read(cx).prefs.layout.clone();
        // Out of the box, the windows' places kept.
        let d = l.reset();
        // Anything but the windows' places differs from out of the box (those stay).
        let changed = l != d;

        let mut windows = ui::Group::new(L("Windows", "Окна"));
        for (panel, id, name, line) in [
            (
                Panel::Stats,
                "lay-win-stats",
                L(
                    "Statistics in a window of their own",
                    "Статистика в\u{a0}отдельном окне",
                ),
                L(
                    "Its place and size are remembered; it opens again with BoltTorrent.",
                    "Место и размер запоминаются; окно откроется снова вместе с\u{a0}BoltTorrent",
                ),
            ),
            (
                Panel::Details,
                "lay-win-details",
                L(
                    "Details in a window of their own",
                    "Подробности в\u{a0}отдельном окне",
                ),
                L(
                    "The selected torrent's tabs, in either look. Its place and size are remembered.",
                    "Вкладки выбранной раздачи, в\u{a0}любом виде окна. Место и размер запоминаются",
                ),
            ),
        ] {
            windows = windows.row(
                ui::switch_row(id, popout::is_open(cx, panel), name, p, window, cx)
                    .hint(line)
                    .on_click(move |_, _, cx| cx.defer(move |cx| popout::toggle(cx, panel))),
            );
        }

        let reset = ui::Row::new("lay-reset-row", L("Reset the layout", "Сбросить раскладку"))
            .hint(L(
                "Tabs, panels, docks, columns, sections and tiles as they were out of the box.",
                "Вкладки, панели, их места, колонки, разделы и плитки\u{a0}— как было сразу после установки",
            ))
            .control(
                ui::button("lay-reset", Some("rotate-ccw"), L("Reset", "Сбросить"), p).map(|b| {
                    if changed {
                        b.on_click(cx.listener(|this, _, _, cx| this.reset_layout(cx)))
                    } else {
                        // Already as out of the box: nothing to press.
                        b.opacity(0.5).cursor_default()
                    }
                }),
            );

        let windows = windows.icon("external-link").about(L(
            "What opens in a window of its own",
            "Что открывается в отдельном окне",
        ));
        let (shown, air) = {
            let m = self.model.read(cx);
            (m.tabs(), m.air_on())
        };
        let tabs = self.tabs_group(&shown, air, p, window, cx).icon("layout-template").about(L(
            "Which tabs the title bar shows and what they are called",
            "Какие вкладки видны в заголовке окна и как они называются",
        ));
        let tablo = self
            .tablo_group(&l.tablo, &d.tablo, p, window, cx)
            .icon("layout-grid")
            .about(L(
                "The tiles and the details column of the Tablo look",
                "Плитки и колонка подробностей в виде «Табло»",
            ));
        let classic = self
            .classic_group(&l.classic, &d.classic, p, window, cx)
            .icon("panel-left")
            .about(L(
                "The panels, columns and bars of the Classic look",
                "Панели, колонки и строки окна в виде «Классика»",
            ));
        let everything = ui::Group::new(L("Reset", "Сброс"))
            .icon("rotate-ccw")
            .about(L(
                "Tabs, panels and columns back as they were installed",
                "Вернуть вкладки, панели и колонки как после установки",
            ))
            .row(reset);
        // The look in use first: its group is the one people come for.
        let (first, second) = if self.model.read(cx).look() == Look::Classic {
            (classic, tablo)
        } else {
            (tablo, classic)
        };
        div()
            .flex()
            .flex_col()
            .child(tabs.build(p))
            .child(first.build(p))
            .child(second.build(p))
            .child(windows.build(p))
            .child(everything.build(p))
    }

    /// The whole layout as it was out of the box, the tabs included (the windows' places stay);
    /// the toast can take it back.
    fn reset_layout(&mut self, cx: &mut Context<Self>) {
        let before = self.model.read(cx).prefs.layout.clone();
        self.model.update(cx, |m, cx| {
            // Through the tabs first: splitting the merged tab puts each list's selection back.
            m.edit_tabs(|t| *t = Tabs::default(), cx);
            m.edit_layout(|l| *l = l.reset(), cx);
            m.fold_pane(false, cx);
        });
        self.layout_saved(before, cx);
    }
}
