//! «Пиры» of the pane: the table and its lines.

use super::*;
use crate::theme::Words as _;

impl DetailsView {
    pub(super) fn render_peer_table(
        &mut self,
        t: &Torrent,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = div().col();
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
        let k = p.k_text();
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
            .child(Lf!(
                "{live} connected, {rows} known",
                "на связи {live}, известно {rows}",
                rows = rows.len(),
            ))
            .child(div().flex_1())
            .child(
                div()
                    .named("pane-peers-all")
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
                        d.rest()
                    } else {
                        d.w(px(w)).flex_shrink_0()
                    }
                })
        };
        let line = |d: Div| {
            d.h(px(30.))
                .row(10.)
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
        let table = div().col().child(header).child(rows);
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
        // When it is called back (issue #51), in the place of the bar and the speeds, which say
        // nothing of a peer that is gone.
        let call = super::super::peers::call_words(&x, false);
        let of_call = |key: &Option<PeerSort>| {
            matches!(key, Some(PeerSort::Progress | PeerSort::Down | PeerSort::Up))
        };
        for (key, _, w, right) in cols {
            if let Some(call) = call.as_ref().filter(|_| of_call(key)) {
                if *key == Some(PeerSort::Progress) {
                    let widths = cols.iter().filter(|c| of_call(&c.0)).map(|c| c.2 + 10.);
                    let room = widths.sum::<f32>() - 10.;
                    let short = super::super::peers::call_words(&x, true).filter(|_| room < 220. * text_scale());
                    let id = SharedString::from(format!("pane-call-{i}"));
                    row = row.child(
                        cell(room, false).child(
                            div()
                                .named(id.clone())
                                .truncate()
                                .child(short.unwrap_or_else(|| call.clone()))
                                .tooltip(ui::tip(call.clone())),
                        ),
                    );
                }
                continue;
            }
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
                        .tooltip(ui::tip(super::super::peer_extra::country_tip(c)))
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
                        d.tooltip(ui::tip(super::super::peer_extra::flags_legend(&x.flags)))
                    })
                    .into_any_element(),
                Some(PeerSort::Relevance) => match x.relevance {
                    Some(v) => div()
                        .child(super::super::peer_extra::pct1(f64::from(v)))
                        .into_any_element(),
                    None => div().text_color(p.text_3).child("—").into_any_element(),
                },
                Some(PeerSort::Contribution) => {
                    if x.uploaded_bytes > 0 {
                        div()
                            .child(super::super::peer_extra::pct1(f64::from(x.contribution)))
                            .into_any_element()
                    } else {
                        div().text_color(p.text_3).child("—").into_any_element()
                    }
                }
                Some(PeerSort::Files) => {
                    let f = super::super::peer_extra::files_text(&x);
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
                        .row(8.)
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
                    .middle()
                    .text_color(p.text_3)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover).text_color(ink))
                    .active(move |s| s.bg(press).text_color(ink))
                    .child(theme::svg_icon_inherit("user-x", 12.))
                    .tooltip(ui::tip(Lf!("Ban {addr}", "Заблокировать {addr}")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let a = addr.clone();
                        let ok = Lf!(
                            "Banned {a}. Unban it in Settings → Privacy.",
                            "{a} заблокирован. Снять блокировку — в настройках, «Приватность».",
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
}
