//! qBittorrent's parts of the peer tables and the details (5.3.1): the country, flags (with
//! their legend), relevance, files and contribution of a peer; the peer's menu (copy
//! IP:port, copy the host name, ban); the pieces' availability bar; the HTTP Sources tab.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, ClipboardItem, Context, Entity, FocusHandle,
    Focusable as _, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Point,
    SharedString, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, anchored,
    deferred, div, point, prelude::FluentBuilder as _, px,
};

use std::sync::Arc;

use crate::{
    api::{Backend, Call, HttpSource, Kind, PeerDetail, Torrent},
    i18n::{L, Lang, lang},
    model::ToastTone,
    theme::{self, Palette, glyph},
    views::explain::{Explain, Term},
};

use super::{
    DetailsView, l2,
    ui::{self, Variant, button, icon_button},
};

/// Segoe Fluent Icons: Edit.
const EDIT: char = '\u{E70F}';

/// What the details keep for these parts, reset with each torrent.
#[derive(Default)]
pub struct Extra {
    /// The peer menu: where it opened and for which peer.
    menu: Option<PeerMenu>,
    /// The menu of a line of the file list (`delete_files.rs`).
    pub file_menu: Option<super::delete_files::FileMenu>,
    /// How many connected peers have each piece (Overview and General).
    pub avail: Option<Vec<u32>>,
    /// The HTTP sources of the torrent, once loaded.
    sources: Option<Vec<HttpSource>>,
    source_box: Option<Entity<InputState>>,
    /// The source being edited: Save puts the box's address in its place.
    editing: Option<HttpSource>,
    /// What the box shows on the next draw (it needs the window).
    fill_box: Option<String>,
}

struct PeerMenu {
    at: Point<Pixels>,
    addr: String,
    host: Option<String>,
    /// The menu takes the focus when it is drawn, so Esc reaches it wherever it opened (the
    /// Tablo panel, the drawer, Classic's pane, a details window).
    focus: FocusHandle,
    focused: std::cell::Cell<bool>,
}

/// A share with one decimal, not capped (a contribution can pass 100 %): "65.8%" / "65,8 %".
pub fn pct1(v: f64) -> String {
    let s = format!("{:.1}", (v * 100.).max(0.));
    match lang() {
        Lang::Ru => format!("{}\u{a0}%", s.replace('.', ",")),
        Lang::En => format!("{s}%"),
    }
}

/// What each flag of `flags` means, one per line (the Flags column's tooltip).
pub fn flags_legend(flags: &str) -> String {
    let mut lines = Vec::new();
    for f in flags.split(' ').filter(|s| !s.is_empty()) {
        let text = match f {
            "D" => L("we download from it", "качаем у него"),
            "d" => L(
                "we want its pieces, it is not sending yet",
                "хотим его куски, но он пока не отдаёт",
            ),
            "U" => L("we upload to it", "отдаём ему"),
            "u" => L(
                "it wants our pieces, we are not sending yet",
                "хочет наши куски, но мы пока не отдаём",
            ),
            "K" => L(
                "it would send, we need nothing from it",
                "готов отдавать, но нам от него ничего не нужно",
            ),
            "?" => L(
                "it needs nothing from us now",
                "ему от нас сейчас ничего не нужно",
            ),
            "I" => L("it connected to us", "подключился к нам сам"),
            "E" => L("encrypted connection", "зашифрованное соединение"),
            "H" => L("found through DHT", "найден через DHT"),
            "X" => L("found through peer exchange", "найден через обмен пирами"),
            "L" => L("found on the local network", "найден в локальной сети"),
            "P" => L("connected over uTP", "соединение по uTP"),
            _ => continue,
        };
        lines.push(format!("{f} — {text}"));
    }
    lines.join("\n")
}

/// The Country cell's tooltip.
pub fn country_tip(code: &str) -> String {
    l2(
        format!("Country: {code} (IP to Country Lite by DB-IP.com)"),
        format!("Страна: {code} (IP to Country Lite от DB-IP.com)"),
    )
}

/// The files of a peer in one line.
pub fn files_text(x: &PeerDetail) -> String {
    x.files.join(", ")
}

/// The cells of the availability bar: each one the average count of its pieces against the
/// most any piece has (0 where no connected peer has the pieces).
pub fn availability_cells(counts: &[u32], cells: usize) -> Vec<f32> {
    let max = counts.iter().copied().max().unwrap_or(0);
    if counts.is_empty() || max == 0 || cells == 0 {
        return vec![0.; cells];
    }
    (0..cells)
        .map(|c| {
            let a = c * counts.len() / cells;
            let b = ((c + 1) * counts.len() / cells)
                .max(a + 1)
                .min(counts.len());
            let sum: u64 = counts[a..b].iter().map(|&n| u64::from(n)).sum();
            (sum as f32 / (b - a) as f32 / max as f32).clamp(0., 1.)
        })
        .collect()
}

/// Availability cells as the bars paint them: a cell at half strength or more is drawn solid,
/// so the counts go to 0.15..0.49 and the rarer pieces read lighter; none at all stays empty.
pub fn shade(cells: Vec<f32>) -> Vec<f32> {
    cells
        .into_iter()
        .map(|v| if v <= 0. { 0. } else { 0.15 + 0.34 * v.min(1.) })
        .collect()
}

/// A thin bar of `cells`: `color` as strong as each cell's value, over `track`.
pub fn bar(cells: Vec<f32>, color: Hsla, track: Hsla, h: f32) -> AnyElement {
    div()
        .h(px(h))
        .w_full()
        .rounded(theme::r(3.))
        .overflow_hidden()
        .child(super::pane::cell_bar(cells, color, track, 0.))
        .into_any_element()
}

/// Reads the HTTP sources of a torrent, changes them and saves them.
fn changed_sources(
    b: &Arc<dyn Backend>,
    hash: String,
    change: impl FnOnce(&mut Vec<HttpSource>) + Send + 'static,
) -> Call<()> {
    let b = b.clone();
    Box::pin(async move {
        let mut list = b.web_seeds(&hash).await?;
        change(&mut list);
        b.set_web_seeds(&hash, list).await
    })
}

impl DetailsView {
    // ---- the peer menu ------------------------------------------------------------------------

    /// Opens the menu of a peer row at the pointer.
    pub(super) fn open_peer_menu(
        &mut self,
        at: Point<Pixels>,
        x: &PeerDetail,
        cx: &mut Context<Self>,
    ) {
        self.extra.menu = Some(PeerMenu {
            at,
            addr: x.addr.clone(),
            host: x.host.clone(),
            focus: cx.focus_handle(),
            focused: std::cell::Cell::new(false),
        });
        cx.notify();
    }

    /// Esc in the peer menu: closes it and gives the focus back to the details.
    fn esc_peer_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.extra.menu = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Add (or Save, while one is edited): the box's address goes into the HTTP sources.
    fn submit_source(&mut self, cx: &mut Context<Self>) {
        let (Some(h), Some(_), Some(state)) = (
            self.hash.clone(),
            &self.extra.sources,
            self.extra.source_box.clone(),
        ) else {
            return;
        };
        let text = state.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let editing = self.extra.editing.clone();
        self.change_sources(
            h,
            move |list| match editing {
                // The others stay as they are (qBittorrent 5.3 lost them on edit).
                Some(old) => match list.iter().position(|s| *s == old) {
                    Some(i) => *list = bolttorrent_core::web_seeds::edit_source(list, i, &text),
                    None => list.push(HttpSource {
                        url: text,
                        bep17: old.bep17,
                    }),
                },
                None => list.push(HttpSource::web(text)),
            },
            |this, _| {
                this.extra.editing = None;
                this.extra.fill_box = Some(String::new());
            },
            cx,
        );
    }

    /// Takes an HTTP source off the torrent and offers it back in a toast.
    fn remove_source(&mut self, hash: String, at: usize, src: HttpSource, cx: &mut Context<Self>) {
        let gone = src.clone();
        let h = hash.clone();
        self.change_sources(
            hash,
            move |list| list.retain(|s| *s != gone),
            move |this, cx| {
                if this.extra.editing.as_ref() == Some(&src) {
                    this.extra.editing = None;
                    this.extra.fill_box = Some(String::new());
                }
                let host = bolttorrent_core::host_of(&src.url);
                this.offer_back(
                    l2(
                        format!("HTTP source {host} removed"),
                        format!("HTTP-источник {host} убран"),
                    ),
                    L(
                        "Couldn't put the HTTP source back",
                        "Не удалось вернуть HTTP-источник",
                    ),
                    h.clone(),
                    move |b| {
                        let src = src.clone();
                        changed_sources(b, h.clone(), move |list| {
                            if !list.contains(&src) {
                                list.insert(at.min(list.len()), src);
                            }
                        })
                    },
                    Self::load_sources,
                    cx,
                );
            },
            cx,
        );
    }

    /// Whether the HTTP sources' box has the focus.
    pub(super) fn source_box_focused(&self, window: &Window, cx: &App) -> bool {
        self.extra
            .source_box
            .as_ref()
            .is_some_and(|s| s.focus_handle(cx).is_focused(window))
    }

    /// Closes the peer menu (Esc); false when none was open.
    pub(super) fn close_peer_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.extra.menu.take().is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    fn copy_and_say(&mut self, text: String, said: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.extra.menu = None;
        self.model
            .update(cx, |m, cx| m.toast(said, ToastTone::Info, None, None, cx));
        cx.notify();
    }

    /// The open peer menu over everything, with a clear layer that closes it on a click.
    pub(super) fn peer_menu_layer(
        &self,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.extra.menu.as_ref()?;
        let vp = window.viewport_size();
        let addr = menu.addr.clone();
        // An I2P peer: its b32 address (the short form is shown as its "host"), no IP to ban.
        let i2p = addr.ends_with(".b32.i2p");
        let mut card = ui::popup_card("peer-menu", 200., true, p).child(
            ui::popup_item(
                "peer-menu-copy",
                if i2p {
                    L("Copy I2P address", "Копировать адрес I2P")
                } else {
                    L("Copy IP:port", "Копировать IP:порт")
                },
                false,
                true,
                p,
            )
            .on_click(cx.listener({
                let addr = addr.clone();
                move |this, _, _, cx| {
                    let said = l2(format!("Copied {addr}"), format!("Скопировано: {addr}"));
                    this.copy_and_say(addr.clone(), said, cx);
                }
            })),
        );
        if let Some(host) = menu.host.clone().filter(|_| !i2p) {
            card = card.child(
                ui::popup_item(
                    "peer-menu-host",
                    L("Copy host name", "Копировать имя хоста"),
                    false,
                    true,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let said = l2(format!("Copied {host}"), format!("Скопировано: {host}"));
                    this.copy_and_say(host.clone(), said, cx);
                })),
            );
        }
        card = card.child({
            let addr = addr.clone();
            ui::popup_item(
                "peer-menu-log",
                L("Log of this peer", "Журнал этого пира"),
                false,
                true,
                p,
            )
            .debug_selector(|| "peer-menu-log".into())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.extra.menu = None;
                this.open_peer_log(addr.clone(), cx);
            }))
        });
        card = card.when(!i2p, |card| {
            card.child(
                ui::popup_item(
                    "peer-menu-ban",
                    L("Ban the peer", "Заблокировать пира"),
                    false,
                    true,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.extra.menu = None;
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
        });
        // Esc: the window's CloseTop where the window binds it, else the key itself (a details
        // window has no CloseTop of its own).
        if !menu.focused.replace(true) {
            let f = menu.focus.clone();
            cx.defer_in(window, move |_, window, cx| window.focus(&f, cx));
        }
        let card = card
            .track_focus(&menu.focus)
            .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                this.esc_peer_menu(window, cx)
            }))
            .on_key_down(cx.listener(|this, e: &gpui_kit::KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.esc_peer_menu(window, cx);
                }
            }));
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.extra.menu = None;
            cx.notify();
        };
        Some(
            div()
                .child(
                    deferred(
                        anchored().position(point(px(0.), px(0.))).child(
                            div()
                                .id("peer-menu-smoke")
                                .occlude()
                                .w(vp.width)
                                .h(vp.height)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| close(this, cx)),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, _, _, cx| close(this, cx)),
                                ),
                        ),
                    )
                    .with_priority(2),
                )
                .child(
                    deferred(
                        anchored()
                            .position(menu.at)
                            .snap_to_window_with_margin(px(4.))
                            .child(card),
                    )
                    .with_priority(3),
                )
                .into_any_element(),
        )
    }

    // ---- availability ---------------------------------------------------------------------------

    /// The availability bar under the piece map, with its caption; None until the counts came.
    pub(super) fn availability_block(&self, t: &Torrent, p: &Palette) -> Option<AnyElement> {
        let counts = self.extra.avail.as_ref().filter(|c| !c.is_empty())?;
        let copies = t
            .availability
            .or_else(|| bolttorrent_core::peer_facts::distributed_copies(counts))
            .unwrap_or(0.);
        Some(
            div()
                .mt(px(8.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .text_size(theme::fs(11.5))
                        .text_color(p.text_3)
                        .child(L("Availability among peers", "Доступность у пиров"))
                        .child(
                            div()
                                .ml(px(4.))
                                .child(Explain::new("dt-avail", &[Term::Availability], p)),
                        )
                        .child(div().flex_1())
                        .child(copies_text(copies)),
                )
                .child(bar(
                    shade(availability_cells(counts, 180)),
                    p.blue,
                    p.piece_miss,
                    6.,
                ))
                .into_any_element(),
        )
    }

    // ---- HTTP sources -------------------------------------------------------------------------

    /// The web seeds of the torrent, again.
    pub(super) fn load_sources(&mut self, cx: &mut Context<Self>) {
        let Some(hash) = self.hash.clone() else {
            return;
        };
        let call = self.model.read(cx).backend().web_seeds(&hash);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let rows = call.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if this.hash.as_deref() == Some(hash.as_str()) {
                    this.extra.sources = Some(rows);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Changes the HTTP sources of a torrent as the engine has them now, not as they were
    /// drawn (two changes in a row both stay); `done` runs once they are saved, while the
    /// same torrent is shown.
    fn change_sources(
        &mut self,
        hash: String,
        change: impl FnOnce(&mut Vec<HttpSource>) + Send + 'static,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let h = hash.clone();
        let task = self.call(
            L(
                "Couldn't save the HTTP sources",
                "Не удалось сохранить HTTP-источники",
            ),
            move |b| changed_sources(b, h, change),
            cx,
        );
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let saved = task.await.is_some();
            let _ = this.update(cx, |this, cx| {
                if this.hash.as_deref() == Some(hash.as_str()) {
                    if saved {
                        done(this, cx);
                    }
                    this.load_sources(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn render_sources(
        &mut self,
        t: &Torrent,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = div().pt(px(14.)).px(px(16.)).pb(px(20.)).flex().flex_col();
        if t.kind == Kind::Air {
            return body
                .child(ui::note(
                    L(
                        "Seeding through the VPN (Air) has no HTTP sources: they would download around the adapter, and Air only seeds.",
                        "У раздачи через VPN (Эфира) нет HTTP-источников: они качали бы в обход адаптера, а Эфир только раздаёт.",
                    ),
                    p,
                ))
                .into_any_element();
        }
        if self.extra.source_box.is_none() {
            let s = cx.new(|cx| {
                InputState::new(window, cx).placeholder("https://mirror.example.org/files/")
            });
            self.subs
                .push(cx.subscribe(&s, |this, _, ev: &InputEvent, cx| match ev {
                    InputEvent::Change => cx.notify(),
                    // Enter does what Add (or Save) does.
                    InputEvent::PressEnter { .. } => this.submit_source(cx),
                    _ => {}
                }));
            self.extra.source_box = Some(s);
        }
        let state = self.extra.source_box.clone().expect("made above");
        if let Some(v) = self.extra.fill_box.take() {
            state.update(cx, |s, cx| s.set_value(v, window, cx));
        }
        let h = t.info_hash.clone();
        let Some(list) = self.extra.sources.clone() else {
            return body
                .child(ui::note(L("Loading…", "Загружаем…"), p))
                .into_any_element();
        };
        let mut ul = div().flex().flex_col().gap(px(2.)).mb(px(10.));
        if list.is_empty() {
            ul = ul.child(ui::note(
                L(
                    "No HTTP sources. Add a web seed: a server that holds the same files.",
                    "HTTP-источников нет. Добавьте веб-сид — сервер с теми же файлами.",
                ),
                p,
            ));
        }
        for (i, src) in list.iter().enumerate() {
            let url = &src.url;
            let editing = self.extra.editing.as_ref() == Some(src);
            let url_r = url.clone();
            let (h_r, src_e, src_r) = (h.clone(), src.clone(), src.clone());
            ul = ul.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_w_0()
                    .py(px(2.))
                    .child(
                        div()
                            .id(SharedString::from(format!("dt-src-{i}")))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(theme::font_mono())
                            .text_size(theme::fs(12.))
                            .text_color(if editing { p.k } else { p.text })
                            .child(url.clone())
                            .tooltip(ui::tip(if src.bep17 {
                                l2(
                                    format!(
                                        "{url}\nBEP 17 HTTP seed: asked for whole pieces by number"
                                    ),
                                    format!(
                                        "{url}\nHTTP-сид BEP 17: отдаёт куски целиком по номеру"
                                    ),
                                )
                            } else {
                                url.clone()
                            })),
                    )
                    .when(src.bep17, |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .text_size(theme::fs(11.))
                                .text_color(p.text_3)
                                .child("BEP 17"),
                        )
                    })
                    .child(
                        icon_button(
                            SharedString::from(format!("dt-src-edit-{i}")),
                            EDIT,
                            false,
                            &l2(format!("Edit {url}"), format!("Изменить {url}")),
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.extra.fill_box = Some(src_e.url.clone());
                            this.extra.editing = Some(src_e.clone());
                            cx.notify();
                        })),
                    )
                    .child(
                        icon_button(
                            SharedString::from(format!("dt-src-rm-{i}")),
                            glyph::DELETE,
                            false,
                            &l2(format!("Remove {url_r}"), format!("Убрать {url_r}")),
                            p,
                        )
                        .debug_selector(move || format!("dt-src-rm-{i}"))
                        .on_click(cx.listener(move |this, ev: &gpui_kit::ClickEvent, _, cx| {
                            // The second click of a double one lands on the next source.
                            if ev.click_count() < 2 {
                                this.remove_source(h_r.clone(), i, src_r.clone(), cx);
                            }
                        })),
                    ),
            );
        }
        let text = state.read(cx).value().trim().to_owned();
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        let empty = text.is_empty();
        let editing = self.extra.editing.as_ref().filter(|s| list.contains(s));
        let label = if editing.is_some() {
            L("Save", "Сохранить")
        } else {
            L("Add", "Добавить")
        };
        let mut go = button(
            "dt-src-go",
            Variant::Ghost,
            true,
            Some(if editing.is_some() {
                glyph::CHECK
            } else {
                glyph::ADD
            }),
            label,
            empty,
            p,
        );
        if !empty {
            go = go.on_click(cx.listener(|this, _, _, cx| this.submit_source(cx)));
        }
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(ui::input(&state, focused, p)),
            )
            .child(go);
        if editing.is_some() {
            row = row.child(
                button(
                    "dt-src-cancel",
                    Variant::Quiet,
                    true,
                    None,
                    L("Cancel", "Отмена"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.extra.editing = None;
                    this.extra.fill_box = Some(String::new());
                    cx.notify();
                })),
            );
        }
        body.child(ui::h4(L("HTTP sources", "HTTP-источники"), 0., p))
            .child(ul)
            .child(row)
            .child(ui::note(
                L(
                    "Web seeds (and BEP 17 HTTP seeds from the .torrent): missing pieces are also fetched from these servers over HTTP, on the regular network. A new address is added as a web seed.",
                    "Веб-сиды (и HTTP-сиды BEP 17 из .torrent): недостающие куски качаются и с этих серверов по HTTP, по обычной сети. Новый адрес добавляется как веб-сид.",
                ),
                p,
            ))
            .into_any_element()
    }
}

/// "2.37 copies" / "2,37 копии".
pub fn copies_text(v: f32) -> String {
    let s = format!("{v:.2}");
    match lang() {
        Lang::Ru => s.replace('.', ","),
        Lang::En => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_cells_follow_the_counts() {
        assert_eq!(availability_cells(&[], 4), vec![0.; 4]);
        assert_eq!(availability_cells(&[0, 0], 2), vec![0., 0.]);
        let c = availability_cells(&[4, 2, 0, 4], 4);
        assert_eq!(c, vec![1., 0.5, 0., 1.]);
        // More cells than pieces: each cell takes its piece.
        let c = availability_cells(&[2, 1], 4);
        assert_eq!(c, vec![1., 1., 0.5, 0.5]);
        // Fewer cells: the average of their pieces.
        let c = availability_cells(&[4, 2, 2, 0], 2);
        assert_eq!(c, vec![0.75, 0.25]);
    }

    #[test]
    fn the_flags_legend_names_each_flag() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::En);
        let l = flags_legend("D U I E H P");
        assert_eq!(l.lines().count(), 6);
        assert!(l.starts_with("D — we download from it"));
        assert_eq!(flags_legend(""), "");
        assert_eq!(pct1(0.658), "65.8%");
        assert_eq!(pct1(1.5), "150.0%");
    }
}
