//! «Пиры» of the panel.

use super::*;
use crate::theme::Words as _;

/// The address of a peer without its port, which tells nobody anything (the hint has it): whole
/// where the host's name was cut. An I2P peer goes by the short form of its name.
pub(super) fn shown_address(x: &crate::api::PeerDetail) -> String {
    if x.addr.ends_with(".b32.i2p") {
        return x.host.clone().unwrap_or_else(|| x.addr.clone());
    }
    match x.addr.parse::<std::net::SocketAddr>() {
        Ok(at) => at.ip().to_string(),
        Err(_) => x.addr.clone(),
    }
}

/// A peer's row tooltip in the narrow panel: its address and what the wide tables show in
/// their own columns (relevance, contribution, files, flags).
fn peer_tip(x: &crate::api::PeerDetail) -> String {
    use super::super::peer_extra::{files_text, pct1};
    // The transport too: the line leaves it out.
    let mut lines = vec![match x.conn_kind.as_deref() {
        Some(k) if k.eq_ignore_ascii_case("utp") => format!("{} · uTP", x.addr),
        Some(k) => format!("{} · {}", x.addr, k.to_uppercase()),
        None => x.addr.clone(),
    }];
    if let Some(h) = &x.host {
        lines.push(h.clone());
    }
    lines.extend(super::super::peers::call_words(x, false));
    if let Some(r) = x.relevance {
        lines.push(Lf!("Relevance {percent}", "Нужность {percent}", percent = pct1(f64::from(r))));
    }
    if x.uploaded_bytes > 0 {
        let c = pct1(f64::from(x.contribution));
        lines.push(Lf!("Our contribution {c}", "Наш вклад {c}"));
    }
    let files = files_text(x);
    if !files.is_empty() {
        lines.push(Lf!("Files: {files}", "Файлы: {files}"));
    }
    if !x.flags.is_empty() {
        lines.push(super::super::peer_extra::flags_legend(&x.flags));
    }
    lines.join("\n")
}

impl DetailsView {
    /// The peers in the column's width: who (the client, the address under it), how much it has
    /// and what comes from it, with all of it so far under that.
    pub(super) fn panel_peers(
        &mut self,
        t: &Torrent,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = div().px(px(16.)).pt(px(12.)).pb(px(16.)).col();
        let Some(rows) = &self.peers else {
            return body
                .child(ui::note(L("Loading peers…", "Загружаем пиров…"), p).mt_0())
                .into_any_element();
        };
        let live = rows.iter().filter(|x| x.state == "live").count();
        let known = rows.len();
        let all = self.peers_all;
        let h = t.info_hash.clone();
        // A narrow column: the share is a number without its bar, so the peer keeps its room.
        let narrow = self.room.is_some_and(|r| r < 330. * text_scale());
        let connected = Lf!("Connected {live}", "На связи {live}");
        // The rest are those the trackers told of: a switch, where there are any.
        let whom: AnyElement = if known > live {
            let mut seg = ui::seg(p);
            for (id, label, to) in [
                ("panel-peers-live", connected, false),
                ("panel-peers-all", Lf!("All {known}", "Все {known}"), true),
            ] {
                seg = seg.child(
                    ui::seg_button(id, &label, all == to, p)
                        .debug_selector(move || id.to_owned())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.peers_all = to;
                            cx.notify();
                        })),
                );
            }
            seg.into_any_element()
        } else {
            div().text_color(p.text_2).child(connected).into_any_element()
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .mb(px(10.))
            .min_h(px(28.))
            .text_size(theme::fs(12.5))
            .font_features(theme::tnum())
            .child(whom)
            .child(
                ib(
                    "panel-add-peers".into(),
                    "user-plus",
                    L("Add peers…", "Добавить пиров…"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.model.update(cx, |m, cx| m.ask_add_peers(Some(h), cx));
                })),
            );
        let intake = t.kind == Kind::Intake && !t.finished;
        let key = if intake {
            super::super::peers::PeerSort::Down
        } else {
            super::super::peers::PeerSort::Up
        };
        let shown = super::super::peers::sorted(rows, key, false, all);
        if shown.is_empty() {
            let text = if t.state == StateName::Downloading {
                L("Nobody is connected yet.", "Пока ни с кем нет связи.")
            } else if t.state == StateName::Seeding {
                L(
                    "No one has connected yet. The trackers share our address: peers come when someone starts downloading.",
                    "Пока никто не подключился. Трекеры раздают наш адрес: пиры приходят, когда кто-то начинает качать.",
                )
            } else {
                L("The torrent isn't running.", "Раздача не запущена.")
            };
            return body
                .child(head)
                .child(ui::note(text, p).mt_0())
                .into_any_element();
        }
        let has_w = if narrow { 40. } else { 34. * text_scale() + 5. + 24. };
        let th = |s: &str, w: Option<f32>| {
            div()
                .when_some(w, |d, w| d.w(px(w)).flex_shrink_0().flex().justify_end())
                .when(w.is_none(), |d| d.rest())
                .child(s.to_owned())
        };
        let table = div().col().child(
            div()
                .flex()
                .gap(px(8.))
                .pb(px(6.))
                .border_b_1()
                .border_color(p.line)
                .text_size(theme::fs(11.5))
                .text_color(p.text_3)
                .child(th(L("Peer", "Пир"), None))
                .child(th(L("Has", "Есть"), Some(has_w)))
                .child(th(
                    if intake {
                        L("Gives ↓", "Даёт ↓")
                    } else {
                        L("We send ↑", "Отдаём ↑")
                    },
                    Some(76.),
                )),
        );
        // Two lines: who, how much it has and how fast it is; under it where it is and how much
        // came or went in all. The rest (the port, the host's name, the transport, the flags) is
        // in the address's hint, and what can be done with it under a right click.
        let rows = self.peer_list(&shown, 46., window, cx, |i, x, cx| {
            let live = x.state == "live";
            let who = match &x.client {
                Some(c) => div().truncate().text_color(p.text).child(c.clone()),
                None => div()
                    .truncate()
                    .text_color(p.text_3)
                    .child(L("no name", "без имени")),
            };
            let has = x.progress.unwrap_or(0.).clamp(0., 1.);
            let (now, total) = if intake {
                (x.down_bps, x.downloaded_bytes)
            } else {
                (x.up_bps, x.uploaded_bytes)
            };
            let first = div()
                .row(8.)
                .font_features(theme::tnum())
                .child(who.rest())
                .child(
                    div()
                        .w(px(has_w))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(5.))
                        .text_size(theme::fs(11.5))
                        .text_color(p.text_2)
                        .when(!narrow, |d| {
                            d.child(
                                meters::meter(has, 4., p.text, p.piece_miss)
                                    .w(px(24.))
                                    .flex_shrink_0(),
                            )
                        })
                        // One width for all, so the bars stand under each other.
                        .child(
                            div()
                                .w(px(34. * text_scale()))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .whitespace_nowrap()
                                .child(percent(f64::from(has))),
                        ),
                )
                .child(
                    div()
                        .w(px(76.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .whitespace_nowrap()
                        // Nothing in place of nothing: a column of dashes reads as data.
                        .children((now > 0).then(|| speed(now))),
                );
            // The lock's place is kept on every line, so the addresses start in one column.
            let lock = if x.encrypted {
                theme::svg_icon("lock-keyhole", 12., p.green).into_any_element()
            } else {
                div().w(px(10.)).flex_shrink_0().into_any_element()
            };
            let country = x.country.as_ref().map(|c| {
                div()
                    .id(SharedString::from(format!("panel-cc-{i}")))
                    .flex_shrink_0()
                    .font_family(theme::font_mono())
                    .text_color(p.text_2)
                    .child(c.clone())
                    .tooltip(ui::tip(super::super::peer_extra::country_tip(c)))
            });
            let second = div()
                .row(4.)
                .text_size(theme::fs(11.))
                .text_color(p.text_3)
                .font_features(theme::tnum())
                .child(lock)
                .children(country)
                .child(
                    div()
                        .id(SharedString::from(format!("panel-addr-{i}")))
                        .debug_selector(move || format!("panel-addr-{i}"))
                        .rest()
                        .truncate()
                        .font_family(theme::font_mono())
                        .child(shown_address(&x))
                        .tooltip(ui::tip(peer_tip(&x))),
                )
                // When it is called back (issue #51) says more than what it once moved.
                .children(match super::super::peers::call_words(&x, narrow) {
                    Some(call) => Some(
                        div()
                            .debug_selector(move || format!("panel-call-{i}"))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .child(call),
                    ),
                    None => (total > 0)
                        .then(|| div().flex_shrink_0().whitespace_nowrap().child(bytes(total))),
                });
            let menu_peer = x.clone();
            div()
                .id(SharedString::from(format!("panel-peer-{i}")))
                .debug_selector(move || format!("panel-peer-{i}"))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        this.open_peer_menu(ev.position, &menu_peer, cx)
                    }),
                )
                .py(px(6.))
                .border_b_1()
                .border_color(p.line)
                .text(12.5, 16.)
                .when(!live, |d| d.opacity(0.6))
                .col()
                .gap(px(1.))
                .child(first)
                .child(second)
                .into_any_element()
        });
        body.child(head)
            .child(table.child(rows))
            .children(self.peer_menu_layer(window, p, cx))
            .into_any_element()
    }
}
