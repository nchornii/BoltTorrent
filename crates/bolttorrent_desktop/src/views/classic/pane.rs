//! Classic's pane of details: where it is docked, how big it is, dragged and folded.

use super::*;
use crate::theme::Words as _;

/// How wide the docked details pane is drawn in a window `vw` wide: beside the table, the
/// user's width as far as the table keeps its least; under it, the window less the sidebar.
/// The pane's content lays itself out by it (`DetailsView::pane_width`).
pub(crate) fn pane_width(l: &ClassicLayout, vw: f32) -> f32 {
    let main_w = vw - ClassicView::side_room(l);
    match l.pane {
        PaneDock::Right => l.pane_w.min(ClassicLayout::pane_w_max(main_w, TABLE_MIN)),
        _ => main_w,
    }
}

impl ClassicView {
    /// The highest the pane may be in a main column of `main_h`: the table keeps a header and
    /// three rows.
    pub(super) fn pane_max(main_h: f32) -> f32 {
        ClassicLayout::pane_max(main_h, size::head(), size::row())
    }

    /// The pane's edge follows the pointer; `ev.bounds` is the main area (table and pane).
    pub(super) fn drag_pane(&mut self, ev: &DragMoveEvent<PaneDrag>, cx: &mut Context<Self>) {
        let l = self.layout(cx);
        let b = ev.bounds;
        let at = ev.event.position;
        match l.pane {
            PaneDock::Bottom => {
                let want = (b.bottom() - at.y).as_f32();
                let h = want.clamp(layout::PANE_MIN, Self::pane_max(b.size.height.as_f32()));
                if (l.pane_h - h).abs() > 0.5 {
                    self.edit_layout(cx, |l| l.pane_h = h);
                }
            }
            PaneDock::Right => {
                let want = (b.right() - at.x).as_f32();
                let max = ClassicLayout::pane_w_max(b.size.width.as_f32(), TABLE_MIN);
                let w = want.clamp(layout::PANE_W_MIN, max);
                if (l.pane_w - w).abs() > 0.5 {
                    self.edit_layout(cx, |l| l.pane_w = w);
                }
            }
            PaneDock::Hidden => {}
        }
        if self.model.read(cx).pane_folded {
            self.model.update(cx, |m, cx| m.fold_pane(false, cx));
        }
    }

    /// Ctrl+J: folds or unfolds the pane; a hidden pane comes back under the table, and the
    /// details in a window of their own come back into the pane.
    pub(super) fn toggle_pane(&mut self, cx: &mut Context<Self>) {
        if popout::is_open(cx, Panel::Details) {
            cx.defer(|cx| popout::close(cx, Panel::Details));
            self.model.update(cx, |m, cx| m.fold_pane(false, cx));
            return;
        }
        if self.layout(cx).pane == PaneDock::Hidden {
            self.edit_layout(cx, |l| l.pane = PaneDock::Bottom);
            self.model.update(cx, |m, cx| m.fold_pane(false, cx));
            return;
        }
        self.model.update(cx, |m, cx| {
            let folded = !m.pane_folded;
            m.fold_pane(folded, cx)
        });
    }

    /// A double click or Enter on a row: its details, in the pane (a hidden one comes back
    /// under the table) or in their own window when they are there.
    pub(in crate::views) fn open_row(&mut self, hash: String, cx: &mut Context<Self>) {
        self.show_hidden_pane(cx);
        self.model
            .update(cx, |m, cx| m.open_details(Some(hash), None, cx));
    }

    /// A pane the layout hid comes back under the table (the details in their own window
    /// stay there).
    pub(in crate::views) fn show_hidden_pane(&mut self, cx: &mut Context<Self>) {
        if self.layout(cx).pane == PaneDock::Hidden && !popout::is_open(cx, Panel::Details) {
            self.edit_layout(cx, |l| l.pane = PaneDock::Bottom);
        }
    }

    /// The pane under the table or beside it.
    pub(in crate::views) fn dock_pane(&mut self, dock: PaneDock, cx: &mut Context<Self>) {
        self.edit_layout(cx, |l| l.pane = dock);
        if dock != PaneDock::Hidden {
            self.model.update(cx, |m, cx| m.fold_pane(false, cx));
        }
    }

    /// The details pane with its strip and the grip of its edge, in a main area `main` (width,
    /// height) big.
    pub(super) fn render_pane(
        &mut self,
        f: &Frame,
        l: &ClassicLayout,
        (main_w, main_h): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = theme::colors(cx);
        let folded = self.model.read(cx).pane_folded;
        let right = l.pane == PaneDock::Right;
        let strip = self.render_strip(f, right, window, cx);
        // The pane takes its new size at once (easing it would lay the table out again every
        // frame); its content fades in after a fold, an unfold or a move (`pane_turn`).
        let content = div().size_full().child(self.details.clone());
        let content = if self.pane_turn == 0 {
            content.into_any_element()
        } else {
            anim::fade_in(content, ("cl-pane-in", self.pane_turn), motion::MOVE).into_any_element()
        };
        // Folded, only the strip is there: the details are not drawn, so a new selection loads
        // nothing until the pane unfolds.
        let body = div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .when(!folded, |d| d.child(content));
        if right {
            let max = ClassicLayout::pane_w_max(main_w, TABLE_MIN);
            let w = if folded { 0. } else { l.pane_w.min(max) };
            let grip = drag::grip("cl-pane-grip-v", true, p.blue.opacity(0.6))
                .left(px(-4.))
                .on_drag(PaneDrag, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
                .on_click(cx.listener(|this, ev: &gpui_kit::ClickEvent, _, cx| {
                    if ev.click_count() == 2 {
                        this.edit_layout(cx, |l| l.pane_w = layout::PANE_W);
                    }
                }));
            return div()
                .relative()
                .flex_shrink_0()
                .w(px(w))
                .h_full()
                .col()
                .when(w > 0.5, |d| d.border_l_1())
                .border_color(p.line_2)
                .bg(p.window_bg())
                .overflow_hidden()
                .child(strip)
                .child(body)
                .when(!folded, |d| d.child(grip))
                .into_any_element();
        }
        let h = if folded {
            STRIP_H
        } else {
            l.pane_h.min(Self::pane_max(main_h))
        };
        let grip = drag::grip("cl-pane-grip", false, p.blue.opacity(0.6))
            .top(px(-4.))
            .on_drag(PaneDrag, |_, _, _, cx| cx.new(|_| gpui_kit::EmptyView))
            .on_click(cx.listener(|this, ev: &gpui_kit::ClickEvent, _, cx| {
                if ev.click_count() == 2 {
                    this.edit_layout(cx, |l| l.pane_h = layout::PANE_H);
                }
            }));
        div()
            .relative()
            .flex_shrink_0()
            .h(px(h))
            .col()
            .border_t_1()
            .border_color(p.line_2)
            .bg(p.window_bg())
            .child(strip)
            .child(body)
            .child(grip)
            .into_any_element()
    }
}
