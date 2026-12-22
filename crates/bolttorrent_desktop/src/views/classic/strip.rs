//! The tab strip of the details pane (`.t-tabs`, 38 px): General, Trackers, Peers, Files,
//! Speed and Options, with their counts; the selected torrent's name on the right, the button
//! that docks the pane under the table or beside it, and the one that folds it. Beside the
//! table the strip is narrow: the tabs other than the open one keep only their icons. The
//! pane's body is the docked details view.

use crate::theme::KeyStop as _;
use gpui_kit::{
    AnyElement, Bounds, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
    px,
};

use crate::{i18n::L, layout::PaneDock, model::PaneTab, theme};

use super::{
    ClassicView, Frame, STRIP_H,
    ui::{self, tip},
};

/// Where the selected torrent's name is drawn (`ClassicView::probes`).
const NAME_PROBE: &str = "strip-name";
/// The whole strip, for how much of the tabs fits (`render_strip`).
const STRIP_PROBE: &str = "strip-all";
/// The fewest letters of the name worth showing, before its ellipsis.
const NAME_MIN_CHARS: usize = 4;

/// A pane tab's icon and name (also the tabs of the details' own window).
pub fn tab_look(t: PaneTab) -> (&'static str, &'static str) {
    match t {
        PaneTab::General => ("info", L("General", "Общее")),
        PaneTab::Trackers => ("server", L("Trackers", "Трекеры")),
        PaneTab::Peers => ("users", L("Peers", "Пиры")),
        PaneTab::Files => ("files", L("Files", "Файлы")),
        PaneTab::Speed => ("gauge", L("Speed", "Скорость")),
        PaneTab::Options => ("settings-2", L("Options", "Параметры")),
        PaneTab::Journal => ("notebook", L("Log", "Журнал")),
        PaneTab::Sources => ("cloud", L("HTTP sources", "HTTP-источники")),
    }
}

impl ClassicView {
    pub(super) fn render_strip(
        &self,
        f: &Frame,
        right: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let (open, folded) = (m.pane_tab, m.pane_folded);
        let t = f
            .selected
            .as_deref()
            .and_then(|h| f.all.iter().copied().find(|t| t.info_hash == h));
        let files = t.and_then(|t| self.details.read(cx).pane_files_count(&t.info_hash));
        let count_of = |tab: PaneTab| {
            t.and_then(|t| match tab {
                PaneTab::Trackers => Some(t.trackers.len()),
                PaneTab::Peers => Some(t.peers_connected as usize),
                PaneTab::Files => files,
                PaneTab::Sources if t.web_seeds > 0 => Some(t.web_seeds as usize),
                _ => None,
            })
            .filter(|n| *n > 0)
        };
        // How much the tabs need, with the dock, window and fold buttons after them: in full,
        // with the closed tabs' icons gone, and with the closed tabs as icons alone. The
        // strip's own width (measured as it is drawn) picks the first that fits, so a longer
        // language, bigger text or a narrower pane never pushes the buttons out of the window.
        // The icons are 16 px at any text size.
        let (label, small_text, icon) = (theme::fs(12.5).as_f32(), theme::fs(11.).as_f32(), 16.);
        // Last, the open tab too keeps only its icon (a right pane in a small window, or with
        // big text, has room for nothing more).
        let mut need = [20. + 6. + 3. * 28. + 12.; 4];
        for tab in PaneTab::ALL {
            let on = !folded && open == tab;
            let (_, name) = tab_look(tab);
            let mut text = 24. + ui::text_w(window, name, label);
            if let Some(n) = count_of(tab) {
                text += 6. + ui::text_w(window, &n.to_string(), small_text);
            }
            let with_icon = text + icon + 6.;
            let bare = 16. + icon;
            need[0] += with_icon + 2.;
            need[1] += if on { with_icon } else { text } + 2.;
            need[2] += if on { with_icon } else { bare } + 2.;
            need[3] += bare + 2.;
        }
        // What of the strip is inside the window: a pane pushed wider than the window by its
        // content must not count its hidden part.
        let room_of = |b: &Bounds<Pixels>, window: &Window| {
            let inside = window.viewport_size().width.as_f32() - b.origin.x.as_f32();
            b.size.width.as_f32().min(inside)
        };
        let strip_room = self
            .probes
            .borrow()
            .get(STRIP_PROBE)
            .map(|b| room_of(b, window));
        // In a right pane the closed tabs are icons already (level 2 at least).
        let fit = move |w: f32| {
            let first = if right { 2 } else { 0 };
            (first..3).find(|&i| w >= need[i]).unwrap_or(3)
        };
        let level = match strip_room {
            Some(w) => fit(w),
            // Before the first measure: by the window, as before.
            None => usize::from(window.viewport_size().width.as_f32() < 1100.),
        };
        let narrow = level >= 1;
        let strip_probes = self.probes.clone();
        let strip_view = cx.entity_id();
        let strip_measure = canvas(
            move |bounds, window, _| {
                strip_probes.borrow_mut().insert(STRIP_PROBE, bounds);
                let now = fit(room_of(&bounds, window));
                if strip_room.is_none() || now != level {
                    window.on_next_frame(move |_, cx| cx.notify(strip_view));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let mut strip = div()
            .id("cl-strip")
            .debug_selector(|| "cl-strip".to_owned())
            // One Tab stop for the tabs: ← and → turn them.
            .key_stop()
            .on_key_down(cx.listener(move |this, e: &gpui_kit::KeyDownEvent, _, cx| {
                let by = match e.keystroke.key.as_str() {
                    "left" => PaneTab::ALL.len() - 1,
                    "right" => 1,
                    _ => return,
                };
                if e.keystroke.modifiers.modified() {
                    return;
                }
                cx.stop_propagation();
                let i = PaneTab::ALL.iter().position(|t| *t == open).unwrap_or(0);
                let next = PaneTab::ALL[(i + by) % PaneTab::ALL.len()];
                this.model.update(cx, |m, cx| m.set_pane_tab(next, cx));
            }))
            .relative()
            .child(strip_measure)
            .flex_shrink_0()
            .h(px(STRIP_H))
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(10.))
            .border_b_1()
            .border_color(if folded {
                gpui_kit::transparent_black()
            } else {
                p.line
            });
        for tab in PaneTab::ALL {
            let on = !folded && open == tab;
            let (icon, name) = tab_look(tab);
            let count = count_of(tab);
            let (hover_bg, press_bg) = (p.raise_2, p.raise_3);
            let hover_fg = p.text;
            // Beside the table (or where the names don't fit) only the open tab says its name;
            // with no room even for that, it is told by its ground and says it in a tooltip.
            let icon_only = ((right || level >= 2) && !on) || level >= 3;
            // The open tab is told by its ground and colour; every tab keeps one weight, so
            // switching moves no names.
            strip = strip.child(
                div()
                    .id(SharedString::from(format!("cl-tab-{tab:?}")))
                    .flex_shrink_0()
                    .h(theme::ctl(28.))
                    .px(px(if icon_only { 7. } else { 11. }))
                    .rounded(theme::r(7.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .text_color(if on { p.text } else { p.text_2 })
                    .when(on, |d| d.bg(p.raise_3))
                    .when(!on, |d| {
                        d.hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                            .active(move |s| s.bg(press_bg).text_color(hover_fg))
                    })
                    // The open tab's icon is filled.
                    .when(!narrow || on || icon_only, |d| {
                        d.child(theme::svg_icon_inherit_as(icon, 16., on))
                    })
                    .when(!icon_only, |d| d.child(name))
                    .when(icon_only, |d| d.tooltip(tip(name)))
                    .when_some(count.filter(|_| !icon_only), |d, n| {
                        d.child(
                            div()
                                .text_size(theme::fs(11.))
                                .text_color(p.text_3)
                                .child(n.to_string()),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |m, cx| {
                            if m.pane_tab == tab && !m.pane_folded {
                                return;
                            }
                            m.set_pane_tab(tab, cx)
                        });
                    })),
            );
        }
        let small = |id: &'static str, icon: &'static str, hint: &'static str| {
            let (hover, press, ink) = (p.raise_2, p.raise_3, p.text);
            div()
                .id(id)
                .flex_shrink_0()
                .size(px(26.))
                .rounded(theme::r(6.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.text_3)
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover).text_color(ink))
                .active(move |s| s.bg(press).text_color(ink))
                .child(theme::svg_icon_inherit(icon, 16.))
                .tooltip(tip(hint))
        };
        let (dock_icon, dock_hint, dock_to) = if right {
            (
                "panel-bottom",
                L(
                    "Dock under the table (Ctrl+Shift+J)",
                    "Поставить под таблицу (Ctrl+Shift+J)",
                ),
                PaneDock::Bottom,
            )
        } else {
            (
                "panel-right",
                L(
                    "Dock beside the table (Ctrl+Shift+J)",
                    "Поставить справа от таблицы (Ctrl+Shift+J)",
                ),
                PaneDock::Right,
            )
        };
        let fold_icon = match (right, folded) {
            (true, _) => "panel-right-close",
            (false, true) => "chevron-up",
            (false, false) => "chevron-down",
        };
        // The name takes the room the tabs leave. Too little for a few letters and an ellipsis,
        // it goes rather than shrink to a stray «…»; the room is measured as it is drawn, and a
        // change of verdict draws the strip once more.
        let name = t.filter(|_| !right).map(|t| t.name.clone());
        let need = name.as_deref().map(|n| {
            let head: String = n.chars().take(NAME_MIN_CHARS).collect();
            let head = if n.chars().count() > NAME_MIN_CHARS {
                format!("{head}…")
            } else {
                head
            };
            ui::text_w(window, &head, theme::fs(11.5).as_f32())
        });
        let fits = move |room: f32| need.is_some_and(|w| room >= w);
        let room = self
            .probes
            .borrow()
            .get(NAME_PROBE)
            .map(|b| b.size.width.as_f32());
        let show = room.is_some_and(fits);
        let probes = self.probes.clone();
        let view = cx.entity_id();
        let measure = canvas(
            move |bounds, window, _| {
                probes.borrow_mut().insert(NAME_PROBE, bounds);
                if fits(bounds.size.width.as_f32()) != show {
                    window.on_next_frame(move |_, cx| cx.notify(view));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        strip
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .ml(px(12.))
                    .flex()
                    .justify_end()
                    .text_size(theme::fs(11.5))
                    .text_color(p.text_3)
                    .child(measure)
                    .when_some(name.filter(|_| show), |d, name| {
                        d.child(
                            div()
                                .id("cl-strip-name")
                                .min_w_0()
                                .truncate()
                                .child(name.clone())
                                .tooltip(tip(name)),
                        )
                    }),
            )
            .child(
                small("cl-dock", dock_icon, dock_hint)
                    .ml(px(6.))
                    .on_click(cx.listener(move |this, _, _, cx| this.dock_pane(dock_to, cx))),
            )
            .child(crate::views::popout::button(
                "cl-pane-out",
                crate::layout::Panel::Details,
                &p,
            ))
            .child(
                small(
                    "cl-fold",
                    fold_icon,
                    if folded {
                        L("Show the details (Ctrl+J)", "Показать подробности (Ctrl+J)")
                    } else {
                        L("Hide the details (Ctrl+J)", "Скрыть подробности (Ctrl+J)")
                    },
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |m, cx| m.fold_pane(!folded, cx));
                })),
            )
            .into_any_element()
    }
}
