//! «Скорость» of the pane: the chart of a torrent or of everything.

use super::*;
use crate::theme::Words as _;

/// A direction's colour, its name and how fast it goes now.
fn legend(c: Hsla, label: &str, v: u64, p: &Palette) -> Div {
    div()
        .row(6.)
        .child(div().size(px(8.)).rounded(theme::r(2.)).bg(c))
        .child(div().text_color(p.text_3).child(label.to_owned()))
        .child(div().font_weight(FontWeight::MEDIUM).text_color(p.text).child(speed(v)))
}

/// The share of pieces a `Haves` holds, for tests of the bars.
#[cfg(test)]
pub(super) fn have_share(h: &crate::api::Haves) -> f32 {
    super::super::pieces::present(h) as f32 / h.pieces.max(1) as f32
}

impl DetailsView {
    /// Both networks' speeds over the last five minutes, or as long as was picked, as
    /// qBittorrent's Speed tab, each direction in a half of its own (`speed_halves`).
    pub(super) fn render_speed(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let span = m.prefs.charts.pane;
        let steps = if span.is_none() { SPAN } else { usize::MAX };
        let now = m.snap.as_deref().map_or((0, 0), |s| (s.down_bps, s.up_bps));
        let limits = m.snap.as_deref().map_or((None, None), |s| s.settings.limits_now());
        let halves = m
            .history_of(span.unwrap_or_default())
            .map(|h| Halves::new(h, steps, POINTS, limits))
            .unwrap_or_default();
        let dress = Dress {
            id: "pane-speed-all",
            names: true,
            text: (12.5, 11.5),
            stroke: 1.5,
            room: f32::INFINITY,
            span: span.unwrap_or_default(),
        };
        let graph = speed_halves::draw(
            halves,
            now,
            self.speed_at,
            dress,
            None,
            p.window_bg(),
            p,
            window,
            |this: &mut Self, at, cx| {
                if this.speed_at != at {
                    this.speed_at = at;
                    cx.notify();
                }
            },
            cx,
        );
        div()
            .px(px(16.))
            .pt(px(10.))
            .col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_x(px(18.))
                    .gap_y(px(6.))
                    .child(self.speed_of(true, p, cx))
                    .child(self.speed_spans(span, p, cx)),
            )
            // As high as the pane out of the box has room for.
            .child(graph.h(px(128.) + theme::fs(32.)))
            .into_any_element()
    }

    /// The speed tab about the torrent picked: what came, or went out after the download.
    pub(super) fn torrent_speed(&self, t: &Torrent, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let comes = t.kind == Kind::Intake && !t.finished;
        let (color, label, now) = if comes {
            (p.blue, L("Download", "Приём"), t.down_bps)
        } else {
            (p.green, L("Upload", "Отдача"), t.up_bps)
        };
        // As wide as the pages beside it: over the whole window its bars were slabs.
        div()
            .max_w(px(760. + 32.))
            .px(px(16.))
            .pt(px(10.))
            .pb(px(12.))
            .col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(18.))
                    .gap_y(px(6.))
                    .child(self.speed_of(false, p, cx))
                    .child(legend(color, label, now, p))
                    .child(div().flex_1())
                    .child(self.traffic_spans(t, p, cx)),
            )
            .child(self.traffic(t, color, 128., p))
            .into_any_element()
    }

    /// Whose speed the tab shows.
    fn speed_of(&self, all: bool, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut seg = ui::seg(p);
        for (id, label, to) in [
            ("speed-one", L("This torrent", "Эта раздача"), false),
            ("speed-all", L("All torrents", "Все раздачи"), true),
        ] {
            seg = seg.child(
                ui::seg_button(id, label, all == to, p).debug_selector(move || id.to_owned()).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.set_pane_all(to, cx));
                        cx.notify();
                    }),
                ),
            );
        }
        seg
    }

    /// The spans of the speed tab: its five minutes, then those of Tablo's chart.
    fn speed_spans(&self, now: Option<ChartSpan>, p: &Palette, cx: &mut Context<Self>) -> Div {
        let all = std::iter::once(None).chain(ChartSpan::ALL.map(Some));
        ui::seg(p).children(all.map(|span| {
            let label = span.map_or(L("5 min", "5 мин"), span_short);
            let key = span.map_or("5m", ChartSpan::key);
            let id = SharedString::from(format!("speed-span-{key}"));
            let name = id.to_string();
            ui::seg_button(id, label, span == now, p)
                .debug_selector(move || name.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model
                        .update(cx, |m, cx| m.set_chart(ChartAt::Pane, span, cx))
                }))
        }))
    }
}
