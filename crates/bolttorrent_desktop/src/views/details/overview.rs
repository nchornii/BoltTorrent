//! What the panel's overview and Classic's General share: the map of the pieces, how far to seed
//! after the download, the magnet link.

use gpui_kit::{
    AnyElement, ClipboardItem, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::views::after::After as _;
use crate::{api::Torrent, i18n::L, theme::Palette};

use super::{DetailsView, pieces::piece_map, ui};

/// The width of the share limit's buttons (1× 2× 3× ∞) beside their words, and the gap between.
const RATIO_SEG_W: f32 = 180.;
const RATIO_GAP: f32 = 12.;

impl DetailsView {
    /// The map of the pieces here; while the files wait for a check, the note that it comes
    /// after one (a count of the pieces found so far would read as all there is).
    /// `peers`: what the connected peers have of them, said after the count.
    pub(super) fn piece_map_of(
        &self,
        t: &Torrent,
        peers: Option<String>,
        p: &Palette,
    ) -> AnyElement {
        if crate::present::share_unknown(t) {
            return piece_map(None, true, None, p);
        }
        piece_map(self.haves.as_ref(), self.haves_failed, peers, p)
    }

    /// `.dt-ratio`: "After download, seed up to" and 1× 2× 3× ∞.
    pub(super) fn render_ratio(
        &self,
        t: &Torrent,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices: [(Option<f32>, &str); 4] = [
            (Some(1.), "1×"),
            (Some(2.), "2×"),
            (Some(3.), "3×"),
            (None, "∞"),
        ];
        let same = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 1e-3,
            _ => false,
        };
        let label = L("After download, seed up to", "Раздавать после загрузки до");
        // Beside the buttons while the words fit there on one line; else on a line of their own
        // above them, rather than a word to a line or a word broken in two in a narrow panel.
        // Classic's pane has its padding on both sides of it.
        let room = self.room.unwrap_or_else(|| self.pane_width(window, cx) - 32.);
        let above = {
            let words = crate::views::tablo::text_width(
                window,
                label,
                crate::theme::fs(13.),
                FontWeight::NORMAL,
            );
            words + RATIO_GAP + RATIO_SEG_W > room
        };
        let mut seg = ui::seg(p)
            .map(|d| if above { d.w_full() } else { d.w(px(RATIO_SEG_W)) })
            .flex_shrink_0();
        for (i, (v, label)) in choices.into_iter().enumerate() {
            let of = t.clone();
            let mut b = ui::seg_button(
                SharedString::from(format!("dt-ratio-{i}")),
                label,
                same(t.ratio_limit, v),
                p,
            )
            .debug_selector(move || format!("dt-ratio-{i}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_ratio(&of, v, cx);
            }));
            if v.is_none() {
                b = b.tooltip(ui::tip(L("no limit", "без предела")));
            }
            seg = seg.child(b);
        }
        let words = div()
            .debug_selector(|| "dt-ratio-label".to_owned())
            .min_w_0()
            .child(label);
        div()
            .mt(px(14.))
            .flex()
            .map(|d| {
                if above {
                    d.flex_col().gap(px(8.)).child(words)
                } else {
                    // The words wrap rather than push the buttons past the column's edge.
                    d.items_center()
                        .justify_between()
                        .gap(px(RATIO_GAP))
                        .child(words.flex_1())
                }
            })
            .text_size(crate::theme::fs(13.))
            .text_color(p.text_2)
            .child(seg.debug_selector(|| "dt-ratio-seg".to_owned()))
            .into_any_element()
    }

    /// Copies the torrent's magnet link; the button says "Copied" for a moment.
    pub(super) fn copy_magnet(&mut self, h: String, cx: &mut Context<Self>) {
        let task = self.call(
            L(
                "Couldn't make the magnet link",
                "Не удалось получить magnet-ссылку",
            ),
            move |b| b.magnet_link(&h),
            cx,
        );
        cx.after_ok(task, move |this, link, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(link));
            this.flash(|this, v| this.magnet_copied = v, cx);
        });
    }
}
