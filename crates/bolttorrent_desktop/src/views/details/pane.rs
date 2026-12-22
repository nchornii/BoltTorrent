//! Classic's bottom pane: the details of the selected torrent docked under the table, without
//! the drawer's frame. The pane follows the selection (no focus moves), keeps its tab while the
//! selection changes, and loads what the tab shows with the drawer's own loaders. Trackers,
//! Files and Options are the drawer's tab bodies as they are; General, Peers and Speed are drawn
//! here in Classic's own table language.
//!
//! ClassicView draws the tab strip; the open tab is `AppModel::pane_tab`.

use crate::theme::KeyStop as _;
use chrono::Datelike as _;
use gpui_kit::{
    AnyElement, Bounds, ClipboardItem, Context, Div, FontWeight,
    Hsla, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    PathBuilder, Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    canvas, div, fill, point, prelude::FluentBuilder as _, px, relative, size,
};

use crate::{
    api::{ChartSpan, Kind, PeerDetail, StateName, Torrent},
    format::{ago, bytes, day, duration, local, speed},
    i18n::{L, Lang, lang},
    model::{DetailsTab, PaneTab},
    model_chart::{ChartAt, span_short},
    present::copies,
    stops::Stop,
    theme::{self, Palette, glyph},
    views::explain::{Explain, Term},
    views::list::sort,
    views::tablo::{figures_width, meters, text_width},
};

use super::{
    DetailsView, l2,
    peers::{PeerSort, sorted},
    ui,
};

/// Cells of the pieces and availability bars (`.t-pcs`).
const CELLS: usize = 180;
/// The speed tab shows this many seconds until another span is picked.
const SPAN: usize = 300;
/// The most points of a speed line: the graph is at most about this many pixels wide, and a
/// line through more of them is a blur.
const POINTS: usize = 480;

/// The speeds of `vals` over the time BoltTorrent ran, in at most [`POINTS`] points; none where
/// it did not.
fn line(vals: &[u64], secs: &[u32]) -> Vec<Option<f32>> {
    let n = vals.len();
    let points = n.min(POINTS);
    (0..points)
        .map(|i| {
            let part = i * n / points..(i + 1) * n / points;
            let ran: u64 = secs.get(part.clone())?.iter().map(|s| u64::from(*s)).sum();
            let sum: u64 = vals[part].iter().sum();
            (ran > 0).then(|| (sum as f64 / ran as f64) as f32)
        })
        .collect()
}

/// The stretches of a line without a hole, each with where it begins.
fn runs(v: &[Option<f32>]) -> Vec<(usize, Vec<f32>)> {
    let mut out: Vec<(usize, Vec<f32>)> = Vec::new();
    let mut open = false;
    for (i, x) in v.iter().enumerate() {
        match x {
            Some(x) if open => out.last_mut().expect("open").1.push(*x),
            Some(x) => out.push((i, vec![*x])),
            None => {}
        }
        open = x.is_some();
    }
    out
}

/// The user's text size against the design's: widths made for text (labels, the peers'
/// columns) grow with it, so bigger text keeps its room.
fn text_scale() -> f32 {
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
/// Columns of facts for a pane `w` px wide: each wants about 230 px with its 26 px gap.
fn fact_cols_for(w: f32, scale: f32) -> usize {
    (((w - 32. + 26.) / (230. * scale + 26.)).floor() as usize).clamp(1, 3)
}

fn two(v: f64) -> String {
    // Hundredths of a thousand say nothing, and the column has no room for them.
    let s = format!("{v:.*}", if v < 1000. { 2 } else { 0 });
    match lang() {
        Lang::Ru => s.replace('.', ","),
        Lang::En => s,
    }
}

/// One decimal and a percent sign: "9.4%" / "9,4 %".
fn pct(f: f64) -> String {
    let p = f.clamp(0., 1.) * 100.;
    let s = if p >= 99.95 {
        "100".to_owned()
    } else {
        format!("{p:.1}")
    };
    match lang() {
        Lang::Ru => format!("{} %", s.replace('.', ",")),
        Lang::En => format!("{s}%"),
    }
}

/// How many copies of the torrent the connected swarm holds, counting ours (qBittorrent's
/// "availability").
pub fn availability(t: &Torrent) -> f64 {
    let own = if t.selected_bytes > 0 {
        (t.progress_bytes as f64 / t.selected_bytes as f64).min(1.)
    } else {
        0.
    };
    own + t
        .peers
        .iter()
        .map(|p| p.progress.unwrap_or(0.) as f64)
        .sum::<f64>()
}

/// A peer that is not connected, in words.
fn peer_state(s: &str) -> String {
    match s {
        "connecting" => L("connecting", "подключается"),
        "queued" => L("queued", "ждёт"),
        "dead" => L("dropped", "отвалился"),
        "not_needed" => L("not needed", "не нужен"),
        other => other,
    }
    .to_owned()
}

/// The chance a piece we lack is on at least one connected peer.
fn reachable(t: &Torrent) -> f32 {
    1. - t
        .peers
        .iter()
        .map(|p| 1. - p.progress.unwrap_or(0.).clamp(0., 1.))
        .product::<f32>()
}

/// Paints a bar of cells: `alpha(i)` of `color` per cell. New pieces do not flash: they arrive
/// all the time while a torrent downloads, and the flashes kept the pane blinking.
pub(super) fn cell_bar(cells: Vec<f32>, color: Hsla, track: Hsla, floor: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b: Bounds<Pixels>, (), window, _| {
            window.paint_quad(fill(b, track));
            let n = cells.len().max(1);
            let w = b.size.width.as_f32() / n as f32;
            // Cells that look the same are painted as one run, on whole pixels that do not
            // overlap, so a half-lit stretch reads as one even band and not as stripes.
            let look = |i: usize| {
                let c = cells[i];
                let a = if c >= 0.5 { 1. } else { c.max(floor) };
                ((a * 64.).round() as u8, a)
            };
            let mut i = 0;
            while i < cells.len() {
                let (ka, a) = look(i);
                let mut j = i + 1;
                while j < cells.len() && look(j).0 == ka {
                    j += 1;
                }
                if a > 0.01 {
                    let col = color;
                    let x0 = (i as f32 * w).round();
                    let x1 = (j as f32 * w).round();
                    let r = Bounds::new(
                        point(b.origin.x + px(x0), b.origin.y),
                        size(px(x1 - x0), b.size.height),
                    );
                    window.paint_quad(fill(r, col.opacity(col.a * a)));
                }
                i = j;
            }
        },
    )
    .size_full()
}

/// How much of the pieces is here. The files on their way to another folder are all still the
/// torrent's: how far the move is stands in the list.
fn pieces_share(t: &Torrent) -> f64 {
    if t.state == StateName::Moving {
        sort::have_of(t)
    } else {
        sort::share_of(t).0
    }
}

/// Issue #9, under General's bars: the file the check reads now and how far into it, or why the
/// check reads nothing (it waits its turn, or was paused midway), as Tablo's status line says it.
fn check_line(t: &Torrent, p: &Palette) -> Option<gpui_kit::Stateful<Div>> {
    let (icon, ink, line) = match crate::present::check_now(t) {
        Some((word, what)) => ("scan-search", p.amber, format!("{word}: {what}")),
        None => {
            let (word, what) = match crate::present::check_aside(t) {
                Some((word, what)) => (word, what.to_owned()),
                // Why it stands (issue #39), or what of a download waits for its check.
                None => stop_aside(t).or_else(|| crate::present::rest_aside(t))?,
            };
            let icon = if t.check_waits() || t.rest.is_some() {
                crate::views::tablo::CHECK_WAITS_SVG
            } else {
                crate::views::tablo::state_svg(t.state)
            };
            (icon, p.text_3, format!("{word} · {what}"))
        }
    };
    Some(
        div()
            .id("pane-check-file")
            .debug_selector(|| "pane-check-file".to_owned())
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .text_color(p.text_2)
            .child(theme::svg_icon(icon, 16., ink).flex_shrink_0())
            .child(div().min_w_0().truncate().child(line.clone()))
            .tooltip(ui::tip(line)),
    )
}

/// The cause of a torrent that stands, with the numbers of its limit or how it goes on, then what
/// of it is not checked yet. None for a pause of its person's own: the word says it all.
fn stop_aside(t: &Torrent) -> Option<(&'static str, String)> {
    let stop = Stop::of(t).filter(|s| *s != Stop::ByHand)?;
    let mut parts = vec![stop.aside(t)];
    parts.extend(crate::present::rest_words(t));
    Some((stop.word(), parts.join(" · ")))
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
        }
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
                .flex()
                .items_center()
                .justify_center()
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
                return crate::views::classic::many::render(&m, &list, w, &p, cx);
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
            PaneTab::General => self.render_general(&t, &p, window, cx),
            PaneTab::Trackers => self.render_trackers(&t, window, &p, cx),
            PaneTab::Peers => self.render_peer_table(&t, &p, window, cx),
            PaneTab::Files => self.render_files(&t, window, &p, cx),
            PaneTab::Speed => self.render_speed(&p, cx),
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
            .flex()
            .flex_col()
            .text_size(theme::fs(12.5))
            .children(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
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

    /// How many columns of facts fit: three in the bottom dock, fewer in a narrow right dock
    /// or a small window of their own.
    fn fact_cols(&self, window: &Window, cx: &Context<Self>) -> usize {
        fact_cols_for(self.pane_width(window, cx), text_scale())
    }

    /// How wide the pane is: the window of its own, the right dock's width, or the window less
    /// the sidebar under the table.
    pub(super) fn pane_width(&self, window: &Window, cx: &Context<Self>) -> f32 {
        let vw = window.viewport_size().width.as_f32();
        if self.always_docked {
            return vw;
        }
        // As Classic draws it: a right pane gives way to the table in a narrow window, and
        // the sidebar grows with the text.
        crate::views::classic::pane_width(&self.model.read(cx).prefs.layout.classic, vw)
    }

    // ---- General ------------------------------------------------------------------------------

    /// The cells of the pieces bar.
    fn piece_cells(&self, t: &Torrent) -> Vec<f32> {
        // Its files wait for a check: what is there is not known yet.
        if crate::present::share_unknown(t) {
            return vec![0.; CELLS];
        }
        match (&self.haves, t.kind) {
            (Some(h), _) => meters::cells_of(h, CELLS),
            (None, Kind::Air) if t.state != StateName::Error => vec![1.; CELLS],
            (None, _) => meters::cells_from_left(pieces_share(t) as f32, CELLS),
        }
    }

    fn render_general(
        &mut self,
        t: &Torrent,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = super::unix_now();
        let track = p.piece_miss;
        let fill_c = match t.state {
            StateName::Seeding | StateName::Done => p.green,
            StateName::Checking | StateName::Moving => p.amber,
            StateName::Error => p.red,
            StateName::Paused | StateName::Queued if !t.finished => p.gray,
            _ => p.blue,
        };
        let share = pieces_share(t);
        let cells = self.piece_cells(t);
        let counts = self.extra.avail.clone().unwrap_or_default();
        let avail = t
            .availability
            .map(f64::from)
            .or_else(|| bolttorrent_core::peer_facts::distributed_copies(&counts).map(f64::from))
            .unwrap_or_else(|| availability(t));
        let have: Vec<f32> = if counts.is_empty() {
            cells.clone()
        } else {
            super::peer_extra::shade(super::peer_extra::availability_cells(&counts, CELLS))
        };
        let reach = if counts.is_empty() { reachable(t) } else { 0. };
        let green = p.green.opacity(0.75);

        let s = text_scale();
        let bar_row = |label: &str, help: Option<Explain>, bar: AnyElement, value: String| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .w(px(96. * s))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .whitespace_nowrap()
                        .text_color(p.text_3)
                        .child(label.to_owned())
                        .children(help),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(14.))
                        .rounded(theme::r(4.))
                        .overflow_hidden()
                        .child(bar),
                )
                .child(
                    div()
                        .w(px(60. * s))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .font_weight(FontWeight::MEDIUM)
                        .font_features(theme::tnum())
                        .text_color(p.text)
                        .child(value),
                )
        };
        let pieces_bar = cell_bar(cells, fill_c, track, 0.).into_any_element();
        let avail_bar = cell_bar(have, green, track, reach * 0.9).into_any_element();

        // The facts, three columns of five (`.t-info`).
        let of = |a: String, b: String| l2(format!("{a} of {b}"), format!("{a} из {b}"));
        let left = match t.eta_secs.filter(|_| t.down_bps > 0) {
            Some(s) => crate::format::eta(s),
            // Nothing is downloaded while the files are checked or wait for it, nor while it
            // waits for its turn to be loaded.
            None if crate::present::no_time_left(t) => "—".to_owned(),
            None => "∞".to_owned(),
        };
        let limit = t
            .peer_limit
            .or_else(|| {
                self.model.read(cx).snap.as_deref().and_then(|s| {
                    s.settings
                        .peer_limit_default
                        .or(s.settings.peer_limit_global)
                })
            })
            .map(|n| n.to_string())
            .unwrap_or_else(|| "∞".to_owned());
        let conns = l2(
            format!("{} (of {limit})", t.peers_connected),
            format!("{} (из {limit})", t.peers_connected),
        );
        let ncols = self.fact_cols(window, cx);
        let ratio = match t.ratio_limit {
            Some(r) => l2(
                format!("{} → goal {}", two(copies(t)), two(r as f64)),
                format!("{} → цель {}", two(copies(t)), two(r as f64)),
            ),
            // Without a limit the road goes on: the rank, and what is left to the next milestone.
            None if t.finished || t.kind == Kind::Air => {
                let at = crate::miles::Place::of(copies(t));
                let rank = at.rank().map(|r| format!(" · {}", r.name())).unwrap_or_default();
                let said = |rank: &str, left: &str| format!("{}{rank}{left}", two(copies(t)));
                let left = at.next.map(|m| {
                    let left = bytes(crate::miles::left_to(m, t.selected_bytes, t.uploaded_bytes));
                    let m = crate::miles::mile(m);
                    l2(format!(" · {left} to {m}"), format!(" · до {m} ещё {left}"))
                });
                let left = left.unwrap_or_default();
                // The rank gives way first (the tooltip has it), then the way to the milestone.
                let label = text_width(window, L("Ratio", "Рейтинг"), theme::fs(12.5), FontWeight::NORMAL);
                let room = (self.pane_width(window, cx) - 32. - 26. * (ncols - 1) as f32) / ncols as f32
                    - label - 2. - 16. - 20.;
                let fits = |s: &String| {
                    figures_width(window, s, theme::fs(12.5), FontWeight::MEDIUM) <= room
                };
                [said(&rank, &left), said("", &left)]
                    .into_iter()
                    .find(fits)
                    .unwrap_or_else(|| two(copies(t)))
            }
            None => two(copies(t)),
        };
        let (cs, ss) = crate::views::classic::seeds(t);
        let cs = cs.map_or_else(|| "—".to_owned(), |n| n.to_string());
        let (cl, sl) = crate::views::classic::leeches(t);
        let swarm = |n: String, s: Option<u32>| match s {
            Some(s) => of(n, s.to_string()),
            None => n,
        };
        let pieces = match &self.info {
            Some(i) => {
                // How many are here is not known while the files wait for a check.
                let have = self
                    .haves
                    .as_ref()
                    .filter(|_| !crate::present::share_unknown(t))
                    .map(super::pieces::present);
                let mut s = format!(
                    "{} × {}",
                    crate::views::classic::grouped(i.pieces as u64),
                    bytes(i.piece_length)
                );
                if let Some(h) = have {
                    s.push_str(&format!(" ({})", crate::views::classic::grouped(h as u64)));
                }
                s
            }
            None => "—".to_owned(),
        };
        let tracker = t
            .trackers
            .iter()
            .find(|x| x.error.is_none() && x.contacted)
            .or_else(|| t.trackers.first());
        let tracker_text = tracker
            .map(|x| {
                let state = if x.error.is_some() {
                    L("error", "ошибка")
                } else if x.contacted {
                    L("OK", "работает")
                } else {
                    L("waiting", "ждём")
                };
                format!("{} · {state}", x.host)
            })
            .unwrap_or_else(|| "—".to_owned());
        let next = tracker
            .and_then(|x| x.next_announce_secs)
            .map(|s| {
                let d = duration(s);
                l2(format!("in {d}"), format!("через {d}"))
            })
            .unwrap_or_else(|| "—".to_owned());
        let hash_short = if t.info_hash.len() > 12 {
            format!(
                "{}…{}",
                &t.info_hash[..8],
                &t.info_hash[t.info_hash.len() - 4..]
            )
        } else {
            t.info_hash.clone()
        };
        // Only the directions that move: "↓ — · ↑ 2.2 MB/s" read as stray punctuation.
        let speeds = match (t.down_bps > 0, t.up_bps > 0) {
            (true, true) => format!("↓ {} · ↑ {}", speed(t.down_bps), speed(t.up_bps)),
            (true, false) => format!("↓ {}", speed(t.down_bps)),
            (false, true) => format!("↑ {}", speed(t.up_bps)),
            (false, false) => "—".to_owned(),
        };
        let seeding = if t.seeding_secs > 0 {
            duration(t.seeding_secs)
        } else {
            "—".to_owned()
        };
        let facts: [(&str, String); 15] = [
            (L("Time left", "Осталось"), left),
            (L("Connections", "Соединения"), conns),
            (L("Seeding time", "Время раздачи"), seeding),
            (
                L("Downloaded", "Скачано"),
                if crate::present::share_unknown(t) {
                    "—".to_owned()
                } else {
                    of(bytes(t.progress_bytes), bytes(t.selected_bytes))
                },
            ),
            (L("Uploaded", "Отдано"), bytes(t.uploaded_bytes)),
            (L("Ratio", "Рейтинг"), ratio),
            (L("Seeds", "Сиды"), swarm(cs, ss)),
            (L("Peers", "Пиры"), swarm(cl.to_string(), sl)),
            (L("Speed", "Скорость"), speeds),
            (L("Pieces", "Куски"), pieces),
            (L("Folder", "Папка"), t.folder.clone()),
            (L("Added", "Добавлен"), ago(t.added_unix, now)),
            (L("Hash", "Хеш"), hash_short),
            (L("Tracker", "Трекер"), tracker_text),
            (L("Next announce", "Повтор анонса"), next),
        ];
        let mut grid = div().flex().gap(px(26.));
        for col in 0..ncols {
            let mut c = div().flex_1().min_w_0().flex().flex_col();
            for (i, (k, v)) in facts.iter().enumerate().skip(col).step_by(ncols) {
                let (row, col) = (i / 3, i % 3);
                // The words people may not know: what they mean, and how to read the figures.
                let help = match i {
                    5 => Some(Explain::new("pane-ratio", &[Term::Ratio, Term::Miles], p)),
                    6 => Some(Explain::new("pane-seeds", &[Term::Seed], p).note(L(
                        "“3 of 12”: you are connected to 3, the tracker counts 12 in all.",
                        "«3 из 12» — вы соединены с тремя, всего трекер насчитал двенадцать.",
                    ))),
                    7 => Some(Explain::new("pane-peers", &[Term::Peer], p).note(L(
                        "Only those still downloading are counted here; the seeds have a line of their own.",
                        "Здесь только те, кто ещё качает: сиды посчитаны отдельно, в строке «Сиды».",
                    ))),
                    9 => Some(Explain::new("pane-pieces", &[Term::Piece], p).note(L(
                        "“333 × 4 MB (219)”: how many pieces, the size of one, and how many you have.",
                        "«333 × 4 МБ (219)» — сколько всего кусков, размер одного и сколько уже есть у вас.",
                    ))),
                    _ => None,
                };
                let is_hash = row == 4 && col == 0;                let is_folder = row == 3 && col == 1;
                let full = if is_hash {
                    t.info_hash.clone()
                } else {
                    v.clone()
                };
                let mut cell = div()
                    .id(SharedString::from(format!("pane-fact-{row}-{col}")))
                    .flex()
                    .justify_between()
                    .gap(px(10.))
                    .py(px(4.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .whitespace_nowrap()
                            .text_color(p.text_3)
                            .child(k.to_string())
                            .children(help),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .font_features(theme::tnum())
                            .text_color(p.text)
                            .child(v.clone()),
                    );
                let (hover, press) = (p.raise_2, p.raise_3);
                if is_hash {
                    let h = t.info_hash.clone();
                    cell = cell
                        .cursor_pointer()
                        .key_stop()
                        .rounded(theme::r(4.))
                        .hover(move |s| s.bg(hover))
                        .active(move |s| s.bg(press))
                        .tooltip(ui::tip(l2(
                            format!("{full} — click to copy"),
                            format!("{full} — нажмите, чтобы скопировать"),
                        )))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(h.clone()));
                            this.flash(|this, v| this.hash_copied = v, cx);
                        }));
                } else if is_folder {
                    let f = t.folder.clone();
                    cell = cell
                        .cursor_pointer()
                        .key_stop()
                        .rounded(theme::r(4.))
                        .hover(move |s| s.bg(hover))
                        .active(move |s| s.bg(press))
                        .tooltip(ui::tip(l2(
                            format!("{full} — click to open"),
                            format!("{full} — нажмите, чтобы открыть"),
                        )))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let f = f.clone();
                            this.fire(
                                L("Couldn't open the folder", "Не удалось открыть папку"),
                                move |b| b.reveal(&f),
                                cx,
                            );
                        }));
                } else if i == 5 && (t.finished || t.kind == Kind::Air) {
                    cell = cell.tooltip(ui::tip(crate::miles::title(t, now)));
                } else if v.chars().count() > 18 {
                    cell = cell.tooltip(ui::tip(full));
                }
                c = c.child(cell);
            }
            grid = grid.child(c);
        }

        let mut body = div()
            .px(px(16.))
            .pt(px(12.))
            .pb(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.));
        if let Some(e) = &t.error {
            // The engine's words in the user's language; the original stays in the tooltip.
            // The two ways out are on the plate's right: the folder, a new check.
            let (said, raw) = (crate::present::engine_text(e), e.clone());
            let mend = self.mend_buttons(t, p, cx);
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(theme::r(7.))
                    .bg(p.red.opacity(0.1))
                    .border_1()
                    .border_color(p.red.opacity(0.3))
                    .child(
                        div()
                            .id("pane-error")
                            .tooltip(ui::tip(raw))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_color(p.red)
                            .child(theme::svg_icon("triangle-alert", 16., p.red))
                            .child(div().min_w_0().child(said)),
                    )
                    .child(div().flex_shrink_0().child(mend)),
            );
        }
        if let Some(plate) = self.found_plate(t, true, p, cx) {
            body = body.child(plate);
        }
        if self.hash_copied {
            body = body.child(
                div()
                    .text_size(theme::fs(11.5))
                    .text_color(p.green)
                    .child(L("The hash is copied.", "Хеш скопирован.")),
            );
        }
        // A share that waits for a check is not known: a dash, not the one it had or 0 %.
        let done = if crate::present::share_unknown(t) {
            "—".to_owned()
        } else {
            pct(share)
        };
        body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(bar_row(L("Done", "Готово"), None, pieces_bar, done))
                .child(bar_row(
                    L("Availability", "Доступность"),
                    Some(Explain::new("pane-avail", &[Term::Availability], p)),
                    avail_bar,
                    two(avail),
                ))
                .children(check_line(t, p)),
        )
        .child(grid)
        .child(self.render_about(t, p, window, cx))
        .children(self.comment_menu_layer(window, p, cx))
        .into_any_element()
    }

    /// Below the numbers: what the .torrent file says, the torrent's own labels, and the
    /// controls Tablo has on its Overview (the ratio limit, the magnet link, the edit dialog).
    fn render_about(
        &self,
        t: &Torrent,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut about: Vec<(&str, String)> = Vec::new();
        let mut comment = None;
        if let Some(i) = &self.info {
            if let Some(at) = i.creation_unix {
                let d = local(at);
                about.push((
                    L("Created", "Создан"),
                    format!("{} {}", day(d.date_naive()), d.year()),
                ));
            }
            if let Some(by) = i.created_by.clone().filter(|b| !b.is_empty()) {
                about.push((L("Created with", "Чем создан"), by));
            }
            about.push((
                L("Private", "Закрытый"),
                if i.private {
                    L("yes: no DHT, no PEX", "да: без DHT и PEX")
                } else {
                    L("no", "нет")
                }
                .to_owned(),
            ));
            comment = self.comment_text("pane-comment", p, cx);
            about.extend(super::v2::v2_facts(&t.info_hash, i));
        }
        if t.web_seeds > 0 {
            about.push((L("Web seeds", "Веб-сиды"), t.web_seeds.to_string()));
        }
        about.push((
            L("Category", "Категория"),
            t.category.clone().unwrap_or_else(|| "—".to_owned()),
        ));
        about.push((
            L("Tags", "Метки"),
            if t.tags.is_empty() {
                "—".to_owned()
            } else {
                t.tags.join(", ")
            },
        ));
        let fact = |i: usize, k: &str, v: String| {
            let tip = v.clone();
            div()
                .id(SharedString::from(format!("pane-about-{i}")))
                .flex()
                .justify_between()
                .gap(px(10.))
                .py(px(4.))
                .border_b_1()
                .border_color(p.line)
                .child(
                    div()
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_color(p.text_3)
                        .child(k.to_owned()),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .child(v),
                )
                .when(tip.chars().count() > 18, |d| d.tooltip(ui::tip(tip)))
        };
        let ncols = self.fact_cols(window, cx);
        let mut grid = div().flex().gap(px(26.));
        for col in 0..ncols {
            let mut c = div().flex_1().min_w_0().flex().flex_col();
            for (i, (k, v)) in about.iter().enumerate().skip(col).step_by(ncols) {
                c = c.child(fact(i, k, v.clone()));
            }
            grid = grid.child(c);
        }
        let mut out = div().flex().flex_col().gap(px(8.)).child(grid);
        // The comment, the pane's whole width under the facts: a fact's line would cut it.
        if let Some(c) = comment {
            out = out.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .pb(px(4.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(div().text_color(p.text_3).child(L("Comment", "Комментарий")))
                    .child(div().text_color(p.text).child(c)),
            );
        }

        let h = t.info_hash.clone();
        let copied = self.magnet_copied;
        let edit_hash = t.info_hash.clone();
        let buttons = div()
            .max_w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(
                ui::button(
                    "pane-magnet",
                    ui::Variant::Ghost,
                    true,
                    Some(if copied { glyph::CHECK } else { glyph::MAGNET }),
                    if copied {
                        L("Copied", "Скопировано")
                    } else {
                        L("Copy magnet link", "Скопировать magnet-ссылку")
                    },
                    false,
                    p,
                )
                .when(copied, |b| b.text_color(p.green))
                .on_click(cx.listener(move |this, _, _, cx| this.copy_magnet(h.clone(), cx))),
            )
            .child(
                ui::button(
                    "pane-edit",
                    ui::Variant::Ghost,
                    true,
                    Some(glyph::EDIT),
                    L("Category, tags, limits…", "Категория, метки, пределы…"),
                    false,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = edit_hash.clone();
                    this.model.update(cx, |m, cx| m.ask_edit(Some(vec![h]), cx));
                })),
            );
        let mut bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(buttons);
        if t.kind == Kind::Intake {
            let ratio = div().max_w_full().child(self.render_ratio(t, p, window, cx));
            bar = bar.child(ratio.mt(px(-14.)));
        }
        out.child(bar).into_any_element()
    }

    // ---- Peers --------------------------------------------------------------------------------

    fn render_peer_table(
        &mut self,
        t: &Torrent,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = div().flex().flex_col();
        let Some(rows) = &self.peers else {
            return body
                .p(px(16.))
                .text_color(p.text_3)
                .child(L("Loading peers…", "Загружаем пиров…"))
                .into_any_element();
        };
        let room = self.pane_width(window, cx) - 32.;
        let live = rows.iter().filter(|x| x.state == "live").count();
        let all = self.peers_all;
        let h = t.info_hash.clone();
        let k = p.k;
        let head = div()
            .min_h(px(34.))
            .px(px(16.))
            .flex()
            // The two links go under the count in a narrow right pane.
            .flex_wrap()
            .items_center()
            .gap_x(px(14.))
            .text_size(theme::fs(11.5))
            .text_color(p.text_3)
            .child(l2(
                format!("{live} connected, {} known", rows.len()),
                format!("на связи {live}, известно {}", rows.len()),
            ))
            .child(div().flex_1())
            .child(
                div()
                    .id("pane-peers-all")
                    .text_color(k)
                    .cursor_pointer()
                    .key_stop()
                    .hover(|s| s.underline())
                    .child(if all {
                        L("Connected only", "Только на связи")
                    } else {
                        L("Show all", "Показать всех")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.peers_all = !this.peers_all;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("pane-add-peers")
                    .text_color(k)
                    .cursor_pointer()
                    .key_stop()
                    .hover(|s| s.underline())
                    .child(L("Add peers…", "Добавить пиров…"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let h = h.clone();
                        this.model.update(cx, |m, cx| m.ask_add_peers(Some(h), cx));
                    })),
            );
        let shown = sorted(rows, self.peer_sort, self.peer_back, all);
        if shown.is_empty() {
            let text = if matches!(t.state, StateName::Seeding | StateName::Downloading) {
                L(
                    "No one has connected yet. The tracker shares our address; peers come by themselves.",
                    "Пока никто не подключился. Трекер раздаёт наш адрес — пиры придут сами.",
                )
            } else {
                L("The torrent isn't running.", "Раздача не запущена.")
            };
            return body
                .child(head)
                .child(
                    div()
                        .px(px(16.))
                        .py(px(8.))
                        .text_color(p.text_3)
                        .child(text),
                )
                .into_any_element();
        }

        // `.t-peers`: lock | address | client | progress | down | up | got | sent | link | ban.
        // The widths grow with the user's text size. The columns that do not fit the pane go,
        // the least needed first (a right dock is narrower than the table they were made for):
        // the totals, the link, the other direction's speed; then the progress bar narrows.
        let s = text_scale();
        let ours = if t.kind == Kind::Intake && !t.finished {
            PeerSort::Down
        } else {
            PeerSort::Up
        };
        let theirs = if ours == PeerSort::Down {
            PeerSort::Up
        } else {
            PeerSort::Down
        };
        let countries = rows.iter().any(|x| x.country.is_some());
        let mut cols: Vec<(Option<PeerSort>, &str, f32, bool)> = Vec::new();
        if countries {
            cols.push((
                Some(PeerSort::Country),
                L("Country", "Страна"),
                52. * s,
                false,
            ));
        }
        cols.extend([
            (Some(PeerSort::Addr), L("Address", "Адрес"), 168. * s, false),
            (Some(PeerSort::Client), L("Client", "Клиент"), 0., false),
            (Some(PeerSort::Flags), L("Flags", "Флаги"), 104. * s, false),
            (
                Some(PeerSort::Progress),
                L("Progress", "Прогресс"),
                120. * s,
                false,
            ),
            (Some(PeerSort::Down), L("Down", "Приём"), 78. * s, true),
            (Some(PeerSort::Up), L("Up", "Отдача"), 78. * s, true),
            (Some(PeerSort::Got), L("Got", "Скачано"), 78. * s, true),
            (Some(PeerSort::Sent), L("Sent", "Отдано"), 78. * s, true),
            (
                Some(PeerSort::Relevance),
                L("Relevance", "Нужность"),
                74. * s,
                true,
            ),
            (
                Some(PeerSort::Contribution),
                L("Contribution", "Наш вклад"),
                84. * s,
                true,
            ),
            (Some(PeerSort::Files), L("Files", "Файлы"), 150. * s, false),
            (None, L("Link", "Связь"), 64. * s, false),
        ]);
        // The lock, the ban button, the client's least room and a 10 px gap between cells.
        let need = |cols: &[(Option<PeerSort>, &str, f32, bool)]| {
            16. + 24.
                + 100. * s
                + 10. * (cols.len() + 1) as f32
                + cols.iter().map(|c| c.2).sum::<f32>()
        };
        let drops: [Option<PeerSort>; 9] = [
            Some(PeerSort::Files),
            Some(PeerSort::Contribution),
            Some(PeerSort::Relevance),
            Some(PeerSort::Sent),
            Some(PeerSort::Got),
            Some(PeerSort::Flags),
            None,
            Some(theirs),
            Some(PeerSort::Country),
        ];
        for d in drops {
            if need(&cols) <= room {
                break;
            }
            cols.retain(|c| c.0 != d);
        }
        if need(&cols) > room {
            for c in cols.iter_mut() {
                match c.0 {
                    Some(PeerSort::Progress) => c.2 = 76. * s,
                    Some(PeerSort::Addr) => c.2 = 136. * s,
                    _ => {}
                }
            }
        }
        // Still too narrow (a right pane in a small window): the client goes as a whole
        // rather than shrink to nothing under its name, and the address takes what is left.
        if need(&cols) > room {
            cols.retain(|c| c.0 != Some(PeerSort::Client));
            for c in cols.iter_mut() {
                if c.0 == Some(PeerSort::Addr) {
                    c.2 = 0.;
                }
            }
        }
        let cell = |w: f32, right: bool| {
            div()
                .h_full()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .overflow_hidden()
                .when(right, |d| d.justify_end())
                .map(|d| {
                    if w == 0. {
                        d.flex_1().min_w_0()
                    } else {
                        d.w(px(w)).flex_shrink_0()
                    }
                })
        };
        let line = |d: Div| {
            d.h(px(30.))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(16.))
                .border_b_1()
                .border_color(p.line)
        };
        let sort = self.peer_sort;
        let mut header = line(div())
            .text_size(theme::fs(11.5))
            .text_color(p.text_3)
            .child(cell(16., false));
        for (key, label, w, right) in &cols {
            let mut c = cell(*w, *right).child(label.to_string());
            if let Some(key) = *key {
                // The sorted column says so in colour, not weight: its name keeps its width.
                let on = sort == key;
                let (hover, press) = (p.text_2, p.text);
                c = c
                    .when(on, |d| d.text_color(p.text))
                    .when(!on, |d| d.hover(move |s| s.text_color(hover)))
                    .cursor_pointer();
                header = header.child(
                    c.id(SharedString::from(format!("pane-th-{key:?}")))
                        .active(move |s| s.text_color(press))
                        .debug_selector(move || format!("pane-th-{key:?}"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.sort_peers(key, on, cx)),
                        ),
                );
            } else {
                header = header.child(c);
            }
        }
        header = header.child(cell(24., false));

        let rows = self.peer_list(&shown, 30., window, cx, |i, x, cx| {
            self.peer_line(i, x, &cols, p, cx, &cell, &line)
        });
        let table = div().flex().flex_col().child(header).child(rows);
        let menu = self.peer_menu_layer(window, p, cx);
        body.child(head)
            .child(table)
            .children(menu)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn peer_line(
        &self,
        i: usize,
        x: PeerDetail,
        cols: &[(Option<PeerSort>, &str, f32, bool)],
        p: &Palette,
        cx: &mut Context<Self>,
        cell: &dyn Fn(f32, bool) -> Div,
        line: &dyn Fn(Div) -> Div,
    ) -> AnyElement {
        let live = x.state == "live";
        let fg = if live { p.text } else { p.text_3 };
        let dash = |v: u64, f: fn(u64) -> String| {
            if v > 0 {
                div().child(f(v))
            } else {
                div().text_color(p.text_3).child("—")
            }
        };
        let menu_peer = x.clone();
        let mut row = line(div())
            .id(SharedString::from(format!("pane-peer-{i}")))
            .debug_selector(|| format!("pane-peer-{}", x.addr))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.open_peer_menu(ev.position, &menu_peer, cx)
                }),
            )
            .text_color(fg)
            .child(cell(16., false).child(if x.encrypted {
                theme::svg_icon("lock-keyhole", 12., p.green).into_any_element()
            } else {
                div().into_any_element()
            }));
        for (key, _, w, right) in cols {
            let c = cell(*w, *right);
            let content: AnyElement = match key {
                Some(PeerSort::Addr) => match &x.host {
                    // A resolved name in the address's place, as qBittorrent shows it.
                    Some(h) => div()
                        .id(SharedString::from(format!("pane-host-{i}")))
                        .truncate()
                        .child(h.clone())
                        .tooltip(ui::tip(x.addr.clone()))
                        .into_any_element(),
                    None => div().truncate().child(x.addr.clone()).into_any_element(),
                },
                Some(PeerSort::Country) => match &x.country {
                    Some(c) => div()
                        .id(SharedString::from(format!("pane-cc-{i}")))
                        .font_family(theme::font_mono())
                        .child(c.clone())
                        .tooltip(ui::tip(super::peer_extra::country_tip(c)))
                        .into_any_element(),
                    None => div().text_color(p.text_3).child("—").into_any_element(),
                },
                Some(PeerSort::Flags) => div()
                    .id(SharedString::from(format!("pane-flags-{i}")))
                    .truncate()
                    .font_family(theme::font_mono())
                    .text_color(p.text_2)
                    .child(x.flags.clone())
                    .when(!x.flags.is_empty(), |d| {
                        d.tooltip(ui::tip(super::peer_extra::flags_legend(&x.flags)))
                    })
                    .into_any_element(),
                Some(PeerSort::Relevance) => match x.relevance {
                    Some(v) => div()
                        .child(super::peer_extra::pct1(f64::from(v)))
                        .into_any_element(),
                    None => div().text_color(p.text_3).child("—").into_any_element(),
                },
                Some(PeerSort::Contribution) => {
                    if x.uploaded_bytes > 0 {
                        div()
                            .child(super::peer_extra::pct1(f64::from(x.contribution)))
                            .into_any_element()
                    } else {
                        div().text_color(p.text_3).child("—").into_any_element()
                    }
                }
                Some(PeerSort::Files) => {
                    let f = super::peer_extra::files_text(&x);
                    if f.is_empty() {
                        div().text_color(p.text_3).child("—").into_any_element()
                    } else {
                        div()
                            .id(SharedString::from(format!("pane-files-{i}")))
                            .truncate()
                            .child(f.clone())
                            .tooltip(ui::tip(f))
                            .into_any_element()
                    }
                }
                Some(PeerSort::Client) => div()
                    .truncate()
                    .when(x.client.is_none(), |d| d.text_color(p.text_3))
                    .child(x.client.clone().unwrap_or_else(|| "—".to_owned()))
                    .into_any_element(),
                Some(PeerSort::Progress) => {
                    let v = x.progress.unwrap_or(0.).clamp(0., 1.);
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .h(px(5.))
                                .rounded_full()
                                .bg(p.piece_miss)
                                .overflow_hidden()
                                .child(div().h_full().rounded_full().w(relative(v)).bg(p.green)),
                        )
                        .child(
                            div()
                                .w(px(38.))
                                .flex()
                                .justify_end()
                                .text_size(theme::fs(11.5))
                                .text_color(p.text_2)
                                .whitespace_nowrap()
                                .child(match x.progress {
                                    Some(v) => crate::format::percent(f64::from(v)),
                                    None => "—".to_owned(),
                                }),
                        )
                        .into_any_element()
                }
                Some(PeerSort::Down) => dash(x.down_bps, speed).into_any_element(),
                Some(PeerSort::Up) => dash(x.up_bps, speed).into_any_element(),
                Some(PeerSort::Got) => dash(x.downloaded_bytes, bytes).into_any_element(),
                Some(PeerSort::Sent) => dash(x.uploaded_bytes, bytes).into_any_element(),
                None => {
                    let kind = x
                        .conn_kind
                        .as_deref()
                        .map(str::to_uppercase)
                        .unwrap_or_default();
                    div()
                        .text_color(p.text_3)
                        .child(if live { kind } else { peer_state(&x.state) })
                        .into_any_element()
                }
            };
            row = row.child(c.child(content));
        }
        let addr = x.addr.clone();
        // An I2P peer has no IP address to ban.
        let bannable = !addr.ends_with(".b32.i2p");
        let (hover, press, ink) = (p.raise_2, p.raise_3, p.text);
        row.child(cell(24., false).when(bannable, |c| {
            c.child(
                div()
                    .id(SharedString::from(format!("pane-ban-{i}")))
                    .size(px(22.))
                    .rounded(theme::r(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.text_3)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover).text_color(ink))
                    .active(move |s| s.bg(press).text_color(ink))
                    .child(theme::svg_icon_inherit("user-x", 12.))
                    .tooltip(ui::tip(l2(
                        format!("Ban {addr}"),
                        format!("Заблокировать {addr}"),
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let a = addr.clone();
                        let ok = l2(
                            format!("Banned {a}. Unban it in Settings → Privacy."),
                            format!(
                                "{a} заблокирован. Снять блокировку — в настройках, «Приватность»."
                            ),
                        );
                        this.fire_then_toast(
                            L("Couldn't ban the peer", "Не удалось заблокировать пира"),
                            move |b| b.ban_peer(&a),
                            ok,
                            cx,
                        );
                    })),
            )
        }))
        .into_any_element()
    }

    // ---- Speed --------------------------------------------------------------------------------

    /// Both networks' speeds over the last five minutes, or as long as was picked, as
    /// qBittorrent's Speed tab.
    fn render_speed(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let span = m.prefs.charts.pane;
        let (down, up) = match m.history_of(span.unwrap_or_default()) {
            Some(h) => {
                let from = match span {
                    None => h.down.len().saturating_sub(SPAN),
                    Some(_) => 0,
                };
                let of = |v: &[u64]| line(&v[from..], &h.secs[from..]);
                (of(&h.down), of(&h.up))
            }
            None => (Vec::new(), Vec::new()),
        };
        let (now_d, now_u) = m.snap.as_deref().map_or((0, 0), |s| (s.down_bps, s.up_bps));
        let top = down
            .iter()
            .chain(up.iter())
            .flatten()
            .fold(64. * 1024., |a: f32, b| a.max(*b))
            * 1.15;
        let (blue, green, grid_c) = (p.blue, p.green, p.line);
        let legend = |c: Hsla, label: &str, v: u64| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().size(px(8.)).rounded(theme::r(2.)).bg(c))
                .child(div().text_color(p.text_3).child(label.to_owned()))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .child(speed(v)),
                )
        };
        let graph = canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, (), window, _| {
                let (x0, y0) = (b.origin.x.as_f32(), b.origin.y.as_f32());
                let (w, h) = (b.size.width.as_f32(), b.size.height.as_f32());
                for k in 0..4 {
                    let y = y0 + (h * k as f32 / 4.).floor();
                    window.paint_quad(fill(
                        Bounds::new(point(px(x0), px(y)), size(px(w), px(1.))),
                        grid_c,
                    ));
                }
                let at = |i: usize, n: usize, v: f32| {
                    let x = x0
                        + if n > 1 {
                            i as f32 / (n - 1) as f32 * w
                        } else {
                            w
                        };
                    let y = y0 + h - (v / top).min(1.) * (h - 2.);
                    point(px(x), px(y))
                };
                // The time BoltTorrent was not running leaves a hole in both lines.
                for (line, color, filled) in [(&down, blue, true), (&up, green, false)] {
                    let n = line.len();
                    for (first, run) in runs(line).into_iter().filter(|(_, r)| r.len() > 1) {
                        let last = first + run.len() - 1;
                        if filled {
                            let mut area = PathBuilder::fill();
                            area.move_to(point(at(first, n, 0.).x, px(y0 + h)));
                            for (i, &v) in run.iter().enumerate() {
                                area.line_to(at(first + i, n, v));
                            }
                            area.line_to(point(at(last, n, 0.).x, px(y0 + h)));
                            area.close();
                            if let Ok(path) = area.build() {
                                window.paint_path(path, color.opacity(0.16));
                            }
                        }
                        let mut stroke = PathBuilder::stroke(px(1.5));
                        stroke.move_to(at(first, n, run[0]));
                        for (i, &v) in run.iter().enumerate().skip(1) {
                            stroke.line_to(at(first + i, n, v));
                        }
                        if let Ok(path) = stroke.build() {
                            window.paint_path(path, color);
                        }
                    }
                }
            },
        )
        .size_full();
        div()
            .px(px(16.))
            .pt(px(10.))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(18.))
                    .gap_y(px(6.))
                    .child(legend(blue, L("Download", "Приём"), now_d))
                    .child(legend(green, L("Upload", "Отдача"), now_u))
                    .child(div().flex_1())
                    // The scale's top, not the peak: it stands a little above the fastest
                    // second (and at no less than 64 KiB/s).
                    .child(div().text_color(p.text_3).whitespace_nowrap().child(l2(
                        format!("all torrents · scale to {}", speed(top as u64)),
                        format!("все торренты · шкала до {}", speed(top as u64)),
                    )))
                    .child(self.speed_spans(span, p, cx)),
            )
            .child(div().h(px(150.)).child(graph))
            .into_any_element()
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

/// The share of pieces a `Haves` holds, for tests of the bars.
#[cfg(test)]
fn have_share(h: &crate::api::Haves) -> f32 {
    super::pieces::present(h) as f32 / h.pieces.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{Haves, Peer},
        views::list::sort::tests::torrent,
    };

    #[test]
    fn facts_take_as_many_columns_as_fit() {
        assert_eq!(fact_cols_for(1200. - 214., 1.), 3);
        assert_eq!(fact_cols_for(480., 1.), 1);
        assert_eq!(fact_cols_for(560., 1.), 2);
        assert_eq!(fact_cols_for(760., 1.), 2);
        assert_eq!(fact_cols_for(200., 1.), 1);
        // Bigger text needs a wider column.
        assert_eq!(fact_cols_for(1200. - 214., 1.25), 3);
        assert_eq!(fact_cols_for(1120. - 214., 1.25), 2);
        assert_eq!(fact_cols_for(560., 1.25), 1);
    }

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
    fn a_speed_line_breaks_where_bolttorrent_was_closed() {
        // Two hours of ten-second steps: a point for a few of them.
        let (mut vals, mut secs) = (vec![10u64 * 4096; 720], vec![10u32; 720]);
        secs[300..360].fill(0);
        vals[300..360].fill(0);
        let l = line(&vals, &secs);
        assert_eq!(l.len(), POINTS);
        assert_eq!((l[0], l[220]), (Some(4096.), None));
        let parts = runs(&l);
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].0, parts[0].1.len()), (0, 200));
        assert_eq!(parts[1].0, 240);
        assert!(parts.iter().flat_map(|r| &r.1).all(|v| *v == 4096.));
        assert!(runs(&line(&[], &[])).is_empty());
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
