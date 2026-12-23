//! Classic's bottom pane: the details of the selected torrent docked under the table, without
//! the drawer's frame. The pane follows the selection (no focus moves), keeps its tab while the
//! selection changes, and loads what the tab shows with the drawer's own loaders. Trackers,
//! Files and Options are the drawer's tab bodies as they are; General, Peers and Speed are drawn
//! here in Classic's own table language.
//!
//! ClassicView draws the tab strip; the open tab is `AppModel::pane_tab`.
//!
//! In `pane/`: `general`, `peer_table`, `speed`: the pages that are drawn otherwise than in the panel.

mod general;
mod peer_table;
mod speed;

use crate::theme::{KeyStop as _, Words as _};
use gpui_kit::{
    AnyElement, Bounds, ClipboardItem, Context, Div, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, fill, point,
    prelude::FluentBuilder as _, px, relative, size,
};

use crate::{
    api::{ChartSpan, Kind, PeerDetail, StateName, Torrent},
    format::{ago, bytes, decimal, duration, local, percent_sign, speed},
    i18n::{L, Lf},
    model::{DetailsTab, PaneTab},
    model_chart::{ChartAt, span_short},
    present::copies,
    stops::Stop,
    theme::{self, Palette, glyph},
    views::explain::{Explain, Term},
    views::speed_halves::{self, Dress, Halves},
    views::list::sort,
    views::tablo::{figures_width, meters},
};

use super::{
    DetailsView,
    facts::{self, Fact},
    peers::{PeerSort, sorted},
    ui,
};

use general::peer_state;
pub(in crate::views::details) use general::cell_bar;

/// Cells of the pieces and availability bars (`.t-pcs`).
const CELLS: usize = 180;
/// The speed tab shows this many seconds until another span is picked.
const SPAN: usize = 300;
/// The most points of a speed line: the graph is at most about this many pixels wide, and a
/// line through more of them is a blur.
const POINTS: usize = 480;

/// The user's text size against the design's: widths made for text (labels, the peers'
/// columns) grow with it, so bigger text keeps its room.
pub(super) fn text_scale() -> f32 {
    theme::fs(16.).as_f32() / 16.
}

/// The drawer tab whose loads a pane tab needs (Speed and General both want the piece map).
fn poll_tab(t: PaneTab) -> DetailsTab {
    match t {
        PaneTab::General | PaneTab::Speed => DetailsTab::Overview,
        PaneTab::Trackers => DetailsTab::Trackers,
        PaneTab::Peers => DetailsTab::Peers,
        PaneTab::Files => DetailsTab::Files,
        PaneTab::Options => DetailsTab::Options,
        PaneTab::Journal => DetailsTab::Journal,
        PaneTab::Sources => DetailsTab::Sources,
    }
}

/// Two decimals with the reader's mark.
fn two(v: f64) -> String {
    // Hundredths of a thousand say nothing, and the column has no room for them.
    let s = format!("{v:.*}", if v < 1000. { 2 } else { 0 });
    decimal(s)
}

impl DetailsView {
    /// The torrent's file count, once the Files tab has loaded it.
    pub fn pane_files_count(&self, hash: &str) -> Option<usize> {
        if self.hash.as_deref() != Some(hash) {
            return None;
        }
        self.files.as_ref().map(|f| f.len())
    }

    /// The pane follows the selection: a new torrent loads afresh, a new tab restarts the
    /// loads; the focus stays where it is.
    fn follow_docked(&mut self, want: Option<String>, tab: PaneTab, cx: &mut Context<Self>) {
        let poll = poll_tab(tab);
        if want != self.hash {
            self.save_boxes(cx);
            self.hash = want;
            self.reset_for_torrent();
            self.tab = poll;
            self.scroll.set_offset(point(px(0.), px(0.)));
            if self.hash.is_some() {
                self.restart(cx);
                self.load_info(cx);
            }
        } else if self.tab != poll {
            self.set_tab(poll, cx);
        } else if self.wants_traffic(cx) && !self.asked_traffic {
            // From General to Speed the loads go on; what the chart draws they had not asked for.
            self.restart(cx);
        }
        self.asked_traffic = self.wants_traffic(cx);
    }

    pub(super) fn render_docked(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.docked = true;
        let m = self.model.read(cx);
        let tab = m.pane_tab;
        let t = m
            .selected
            .get(m.mode)
            .as_deref()
            .and_then(|h| m.torrent(h))
            .filter(|t| m.merged() || t.kind == m.mode)
            .cloned();
        let mut p = theme::colors(cx);
        let want = t.as_ref().map(|t| t.info_hash.clone());
        // With nothing in the list there is nothing to choose: the pane says what it is for.
        let empty = m.list_torrents().is_empty();
        let tab_changed = poll_tab(tab) != self.tab || want != self.hash;
        self.follow_docked(want, tab, cx);
        if tab_changed {
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        let Some(t) = t else {
            // Nothing in the list: the ways to add a torrent (round 13).
            if empty {
                // The merged list is both networks': adding to it starts with a download.
                let kind = self.model.read(cx).scope().unwrap_or(Kind::Intake);
                let w = self.pane_width(window, cx);
                return crate::views::classic::empty_pane::render(&self.model, kind, w, &p);
            }
            return div()
                .size_full()
                .middle()
                .text_size(theme::fs(12.5))
                .text_color(p.text_3)
                .child(L(
                    "Select a torrent to see its details",
                    "Выберите раздачу, чтобы увидеть подробности",
                ))
                .into_any_element();
        };
        (p.k, p.k_ink) = p.accent(t.kind);
        // Several picked: what they come to together, in place of one torrent's facts.
        if tab == PaneTab::General {
            let m = self.model.clone();
            let picked: Vec<Torrent> = {
                let m = m.read(cx);
                let of: std::collections::HashSet<&String> = m.picked.iter().collect();
                if of.len() > 1 {
                    let all = m.list_torrents().into_iter();
                    all.filter(|t| of.contains(&t.info_hash)).cloned().collect()
                } else {
                    Vec::new()
                }
            };
            if picked.len() > 1 {
                let w = self.pane_width(window, cx);
                let list: Vec<&Torrent> = picked.iter().collect();
                return crate::views::classic::many::render(&m, &list, w, &p, window, cx);
            }
        }
        if tab == PaneTab::Options {
            self.fill_inputs(&t, window, cx);
            self.take_rename(&t, window, cx);
        } else if tab == PaneTab::Trackers {
            self.ensure_inputs(window, cx);
        }
        if std::mem::take(&mut self.clear_trackers_box)
            && let Some(i) = &self.inputs
        {
            i.trackers
                .update(cx, |s, cx| s.set_value(String::new(), window, cx));
        }

        let body = match tab {
            _ if t.direct.is_some() && !super::direct::has_tab(tab) => Self::no_tab_of_a_file(&p),
            PaneTab::General if t.direct.is_some() => {
                let d = t.direct.clone().unwrap_or_default();
                self.file_general(&t, &d, &p, window, cx)
            }
            PaneTab::General => {
                let cause = self.cause(&t, cx);
                let plate = cause.map(|w| {
                    let wide = self.pane_width(window, cx) >= 560. * text_scale();
                    let plate = self.why_plate(&t, &w, wide, &p, cx);
                    div().px(px(16.)).pt(px(12.)).child(plate)
                });
                let general = self.render_general(&t, &p, window, cx);
                div().children(plate).child(general).into_any_element()
            }
            PaneTab::Trackers => self.render_trackers(&t, window, &p, cx),
            PaneTab::Peers => self.render_peer_table(&t, &p, window, cx),
            PaneTab::Files => self.render_files(&t, window, &p, cx),
            PaneTab::Speed if self.model.read(cx).prefs.charts.pane_all => {
                self.render_speed(&p, window, cx)
            }
            PaneTab::Speed => self.torrent_speed(&t, &p, cx),
            PaneTab::Options => div()
                .max_w(px(760.))
                .child(self.render_options(&t, window, &p, cx))
                .into_any_element(),
            PaneTab::Journal => self.render_log(&t, &p, window, cx),
            PaneTab::Sources => div()
                .max_w(px(760.))
                .child(self.render_sources(&t, window, &p, cx))
                .into_any_element(),
        };
        let footer = (tab == PaneTab::Files)
            .then(|| self.render_files_apply(&t, &p, cx))
            .flatten();
        let head = self.log_head(&p, window, cx);
        // The files' header stays at the top while their lines scroll under it.
        let pinned = (tab == PaneTab::Files)
            .then(|| self.files_pinned_head(&t, &p, cx))
            .flatten();
        // Tabs are switched often: the new one is simply there (the owner's rule: no motion
        // on tab switches).
        let body = div().child(body).into_any_element();
        div()
            .id("pane")
            .size_full()
            .col()
            .text_size(theme::fs(12.5))
            .children(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .col()
                    .child(
                        div()
                            .id("pane-c")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .key_scroll(&self.scroll)
                            .pb(px(16.))
                            .child(body),
                    )
                    .children(pinned)
                    .children(crate::views::dialogs::scroll_thumb(&self.scroll, p.line_2))
                    .children(self.log_newest(&p, cx)),
            )
            .children(footer)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::general::{availability, pieces_share, reachable};
    use super::speed::have_share;
    use crate::{
        api::{Haves, Peer},
        views::list::sort::tests::torrent,
    };

    #[test]
    fn the_pieces_stay_while_the_files_are_moved() {
        let mut t = torrent("t", Kind::Intake, StateName::Moving);
        (t.selected_bytes, t.progress_bytes) = (100, 100);
        t.check_fraction = Some(0.43);
        assert_eq!(pieces_share(&t), 1.0);
        t.state = StateName::Checking;
        assert!((pieces_share(&t) - 0.43).abs() < 0.001);
    }

    #[test]
    fn availability_counts_our_copy_and_the_peers() {
        let mut t = torrent("t", Kind::Intake, StateName::Downloading);
        t.progress_bytes = 50;
        t.peers = vec![
            Peer {
                progress: Some(1.0),
                up_bps: 0,
            },
            Peer {
                progress: Some(0.36),
                up_bps: 0,
            },
        ];
        assert!((availability(&t) - 1.86).abs() < 1e-6);
        assert!((reachable(&t) - 1.0).abs() < 1e-6);
        t.peers.clear();
        assert_eq!(reachable(&t), 0.);
    }

    #[test]
    fn pane_tabs_load_what_they_show() {
        assert_eq!(poll_tab(PaneTab::Speed), DetailsTab::Overview);
        assert_eq!(poll_tab(PaneTab::Peers), DetailsTab::Peers);
        let h = Haves {
            bits: vec![0b1100_0000],
            pieces: 4,
        };
        assert!((have_share(&h) - 0.5).abs() < 1e-6);
    }
}
