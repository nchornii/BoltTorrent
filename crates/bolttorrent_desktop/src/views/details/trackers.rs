//! The Trackers tab (`Trackers` of Details.tsx and `TrackerEditor` of TorrentOptions.tsx): each
//! tracker's state in plain words, then its addresses to remove, new ones to add and
//! "Announce now".

use gpui_kit::Focusable as _;
use gpui_kit::{
    AnyElement, AsyncApp, Context, Div, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{RemovedTracker, Torrent, Tracker, TrackerRow},
    format::duration,
    i18n::{L, plural},
    present::human_error,
    theme::{self, Palette, glyph},
};

use super::{
    DetailsView, l2,
    ui::{self, Variant, button, icon_button},
};

const W_SWARM: f32 = 90.;
const W_NEXT: f32 = 130.;

/// The second line of a tracker: its error in plain words, or when it last answered.
pub fn tracker_sub(x: &Tracker) -> String {
    if x.updating {
        return L("updating…", "обновляется…").to_owned();
    }
    if let Some(e) = &x.error {
        return human_error(e);
    }
    match x.last_ok_secs {
        Some(s) if s < 60 => L("replied just now", "ответил только что").to_owned(),
        Some(s) => {
            let d = duration(s);
            l2(format!("replied {d} ago"), format!("ответил {d} назад"))
        }
        None if x.contacted => L("waiting for a reply", "ждём ответа").to_owned(),
        None => L("not contacted yet", "ещё не спрашивали").to_owned(),
    }
}

fn th(text: &str, w: Option<f32>, right: bool, p: &Palette) -> Div {
    div()
        .when_some(w, |s, w| s.w(px(w)).flex_shrink_0())
        .when(w.is_none(), |s| s.flex_1().min_w_0())
        .px(px(8.))
        .py(px(6.))
        .flex()
        .when(right, |s| s.justify_end())
        .text_size(theme::fs(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text_3)
        .child(text.to_owned())
}

fn td(w: Option<f32>, right: bool) -> Div {
    div()
        .when_some(w, |s, w| s.w(px(w)).flex_shrink_0())
        .when(w.is_none(), |s| s.flex_1().min_w_0())
        .px(px(8.))
        .py(px(7.))
        .flex()
        .flex_col()
        .when(right, |s| s.items_end())
}

impl DetailsView {
    /// Takes a tracker off the torrent, by its address, and offers it back in a toast.
    fn remove_tracker(&mut self, hash: String, row: &TrackerRow, cx: &mut Context<Self>) {
        let (h, id, url) = (hash.clone(), row.id, row.url.clone());
        let task = self.call(
            L("Couldn't remove the tracker", "Не удалось убрать трекер"),
            move |b| b.remove_tracker(&h, id),
            cx,
        );
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let gone = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.hash.as_deref() == Some(hash.as_str()) {
                    this.load_trackers(cx);
                }
                if let Some(gone) = gone {
                    this.offer_tracker(hash, &url, gone, cx);
                }
            });
        })
        .detach();
    }

    /// "Tracker … removed" with «Undo»: back to the place it had.
    fn offer_tracker(
        &mut self,
        hash: String,
        url: &str,
        gone: RemovedTracker,
        cx: &mut Context<Self>,
    ) {
        let host = bolttorrent_core::host_of(url);
        self.offer_back(
            l2(
                format!("Tracker {host} removed"),
                format!("Трекер {host} убран"),
            ),
            L(
                "Couldn't put the tracker back",
                "Не удалось вернуть трекер",
            ),
            hash.clone(),
            move |b| b.restore_tracker(&hash, gone.clone()),
            Self::load_trackers,
            cx,
        );
    }

    pub(super) fn render_trackers(
        &mut self,
        t: &Torrent,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // In the panel's narrow column a tracker is two lines, its address and swarm over what
        // it last said and when it is asked next: three columns left the address no room.
        if self
            .room
            .is_some_and(|r| r < 520. * super::panel::text_scale())
        {
            return self.render_trackers_narrow(t, window, p, cx);
        }
        let mut table = div()
            .flex()
            .flex_col()
            .text_size(theme::fs(13.))
            .line_height(theme::fs(18.6))
            .child(
                div()
                    .flex()
                    .border_b_1()
                    .border_color(p.line)
                    .child(th(L("Tracker", "Трекер"), None, false, p))
                    .child(th(L("Swarm", "Рой"), Some(W_SWARM), false, p))
                    .child(th(
                        L("Next announce", "Следующий раз"),
                        Some(W_NEXT),
                        true,
                        p,
                    )),
            );
        for (i, x) in t.trackers.iter().enumerate() {
            let host_c = if x.error.is_some() {
                p.red
            } else if x.contacted {
                p.text
            } else {
                p.text_3
            };
            let mut subline = div()
                .id(SharedString::from(format!("dt-tr-sub-{i}")))
                .mt(px(1.))
                .text_size(theme::fs(12.))
                .line_height(theme::fs(17.))
                .text_color(p.text_3)
                .child(tracker_sub(x));
            if let Some(e) = &x.error {
                subline = subline.tooltip(ui::tip(e.clone()));
            }
            table =
                table.child(
                    div()
                        .flex()
                        .border_b_1()
                        .border_color(p.line)
                        .child(
                            td(None, false)
                                .child(div().truncate().text_color(host_c).child(x.host.clone()))
                                .child(subline),
                        )
                        .child(
                            td(Some(W_SWARM), false)
                                .whitespace_nowrap()
                                .font_features(theme::tnum())
                                .child(match x.seeders {
                                    Some(s) => format!("{s} / {}", x.leechers.unwrap_or(0)),
                                    None => "—".to_owned(),
                                }),
                        )
                        .child(
                            td(Some(W_NEXT), true)
                                .whitespace_nowrap()
                                .font_features(theme::tnum())
                                .child(match x.next_announce_secs {
                                    Some(s) => {
                                        let d = duration(s);
                                        l2(format!("in {d}"), format!("через {d}"))
                                    }
                                    None => "—".to_owned(),
                                }),
                        ),
                );
        }
        div()
            .pt(px(14.))
            .px(px(16.))
            .pb(px(20.))
            .flex()
            .flex_col()
            .child(table)
            .child(self.render_tracker_editor(t, &[], window, p, cx))
            .child(ui::note(
                L(
                    "Swarm: seeding / downloading. The key in the tracker address is hidden.",
                    "Рой: раздают / качают. Ключ из адреса трекера не показываем.",
                ),
                p,
            ))
            .into_any_element()
    }

    fn render_trackers_narrow(
        &mut self,
        t: &Torrent,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Each tracker stands here once, its address behind its name: the list of addresses
        // under it repeated them all. Only an address with no line of its own is listed there.
        let own: Vec<Option<(usize, TrackerRow)>> = own_rows(t, self.tracker_rows.as_deref());
        let shown: Vec<u64> = own.iter().flatten().map(|(_, r)| r.id).collect();
        // In the narrowest column the swarm has a line of its own: beside it nothing was left of
        // the tracker's name.
        let tight = self.tight();
        let mut list = div()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(p.line)
            .text_size(theme::fs(13.))
            .line_height(theme::fs(18.6));
        for (i, x) in t.trackers.iter().enumerate() {
            let host_c = if x.error.is_some() {
                p.red
            } else if x.contacted {
                p.text
            } else {
                p.text_3
            };
            let swarm = match x.seeders {
                Some(s) => {
                    let l = x.leechers.unwrap_or(0);
                    l2(
                        format!("{s} seeding · {l} downloading"),
                        format!(
                            "{s} {} · {l} {}",
                            plural(u64::from(s), ["", ""], ["раздаёт", "раздают", "раздают"]),
                            plural(u64::from(l), ["", ""], ["качает", "качают", "качают"]),
                        ),
                    )
                }
                None => String::new(),
            };
            let (h, own) = (t.info_hash.clone(), own[i].clone());
            let address = own.as_ref().map_or(&x.host, |(_, r)| &r.url).clone();
            let next = match x.next_announce_secs {
                Some(s) => {
                    let d = duration(s);
                    l2(format!("in {d}"), format!("через {d}"))
                }
                None => "—".to_owned(),
            };
            let mut sub = div()
                .id(SharedString::from(format!("dt-tr-sub-{i}")))
                .flex_auto()
                .min_w_0()
                .line_clamp(2)
                .text_ellipsis()
                .child(tracker_sub(x));
            sub = match &x.error {
                Some(e) => sub.tooltip(ui::tip(e.clone())),
                None => sub.tooltip(ui::tip(tracker_sub(x))),
            };
            let swarm = div()
                .id(SharedString::from(format!("dt-tr-swarm-{i}")))
                .flex_shrink_0()
                .whitespace_nowrap()
                .font_features(theme::tnum())
                .text_color(p.text_2)
                .child(swarm);
            let (beside, under) = if tight { (None, Some(swarm)) } else { (Some(swarm), None) };
            list = list.child(
                div()
                    .py(px(7.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .border_b_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .id(SharedString::from(format!("dt-tr-host-{i}")))
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(host_c)
                                    .child(x.host.clone())
                                    .tooltip(ui::tip(address)),
                            )
                            .children(beside)
                            .children(own.map(|(index, row)| {
                                self.remove_tracker_button(h, index, row, p, cx).my(px(-4.))
                            })),
                    )
                    .children(under)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_x(px(10.))
                            .text_size(theme::fs(12.))
                            .line_height(theme::fs(17.))
                            .text_color(p.text_3)
                            .child(sub)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .whitespace_nowrap()
                                    .font_features(theme::tnum())
                                    .child(next),
                            ),
                    ),
            );
        }
        div()
            .pt(px(10.))
            .px(px(16.))
            .pb(px(20.))
            .flex()
            .flex_col()
            .child(list)
            .child(self.render_tracker_editor(t, &shown, window, p, cx))
            .into_any_element()
    }

    /// The bin of a tracker's address: `index` is its place among the addresses.
    fn remove_tracker_button(
        &self,
        h: String,
        index: usize,
        row: TrackerRow,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let url = row.url.clone();
        icon_button(
            SharedString::from(format!("dt-url-rm-{index}")),
            glyph::DELETE,
            false,
            &l2(format!("Remove {url}"), format!("Убрать {url}")),
            p,
        )
        .debug_selector(move || format!("dt-url-rm-{index}"))
        .on_click(cx.listener(move |this, ev: &gpui_kit::ClickEvent, _, cx| {
            // The second click of a double one lands on the tracker that moved up into this
            // place.
            if ev.click_count() < 2 {
                this.remove_tracker(h.clone(), &row, cx);
            }
        }))
    }

    /// The addresses (but those of `shown`, which have a line of their own above), the box for
    /// new ones, and asking them all now.
    fn render_tracker_editor(
        &mut self,
        t: &Torrent,
        shown: &[u64],
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let h = t.info_hash.clone();
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .mb(px(10.))
            .child(ui::h4(
                if shown.is_empty() {
                    L("Tracker addresses", "Адреса трекеров")
                } else {
                    L("More trackers", "Ещё трекеры")
                },
                14.,
                p,
            ))
            .child(div().flex_1())
            .child(
                button(
                    "dt-announce",
                    Variant::Ghost,
                    true,
                    Some(glyph::ANNOUNCE),
                    L("Announce now", "Обновить сейчас"),
                    false,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire_then_toast(
                        L("Couldn't announce", "Не удалось обратиться к трекерам"),
                        move |b| b.reannounce(&h),
                        L("Asking the trackers now", "Спрашиваем трекеры сейчас").to_owned(),
                        cx,
                    );
                })),
            );
        let list: AnyElement = match &self.tracker_rows {
            None => ui::note(L("Loading…", "Загружаем…"), p).into_any_element(),
            Some(rows) => {
                let mut ul = div().mt(px(6.)).mb(px(8.)).flex().flex_col().gap(px(2.));
                for (index, r) in rows.iter().enumerate() {
                    if shown.contains(&r.id) {
                        continue;
                    }
                    ul = ul.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .min_w_0()
                            .child(
                                div()
                                    .id(SharedString::from(format!("dt-url-{index}")))
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(theme::font_mono())
                                    .text_size(theme::fs(12.))
                                    .child(r.url.clone())
                                    .tooltip(ui::tip(r.url.clone())),
                            )
                            .child(self.remove_tracker_button(
                                t.info_hash.clone(),
                                index,
                                r.clone(),
                                p,
                                cx,
                            )),
                    );
                }
                ul.into_any_element()
            }
        };
        let mut col = div().mt(px(16.)).flex().flex_col().child(head).child(list);
        if let Some(i) = &self.inputs {
            let state = i.trackers.clone();
            let text = state.read(cx).value().to_string();
            let urls: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
            let focused = state.read(cx).focus_handle(cx).is_focused(window);
            let empty = urls.is_empty();
            let h = t.info_hash.clone();
            let mut add = button(
                "dt-add-trackers",
                Variant::Ghost,
                true,
                Some(glyph::ADD),
                L("Add trackers", "Добавить трекеры"),
                empty,
                p,
            );
            if !empty {
                add = add.on_click(cx.listener(move |this, _, _, cx| {
                    let (hash, h, urls) = (h.clone(), h.clone(), urls.clone());
                    let task = this.call(
                        L("Couldn't add the trackers", "Не удалось добавить трекеры"),
                        move |b| b.add_trackers(&h, urls),
                        cx,
                    );
                    cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                        if task.await.is_some() {
                            let _ = this.update(cx, |this, cx| {
                                // Another torrent's box by now keeps what is typed in it.
                                if this.hash.as_deref() == Some(hash.as_str()) {
                                    this.clear_trackers_box = true;
                                    this.load_trackers(cx);
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                }));
            }
            col = col
                .child(ui::textarea(&state, focused, p))
                .child(div().mt(px(2.)).mb(px(8.)).flex().justify_end().child(add));
        }
        // Its tab shows once there is a source; the way to the first one is here.
        if t.kind == crate::api::Kind::Intake && !self.has_sources(t) {
            let h = t.info_hash.clone();
            col = col.child(
                div().flex().child(
                    button(
                        "dt-first-source",
                        Variant::Quiet,
                        true,
                        Some(glyph::ADD),
                        L("Add an HTTP source…", "Добавить HTTP-источник…"),
                        false,
                        p,
                    )
                    .ml(px(-12.))
                    .debug_selector(|| "dt-first-source".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.first_source = Some(h.clone());
                        this.turn_to(super::DetailsTab::Sources, cx);
                    })),
                ),
            );
        }
        col.into_any_element()
    }
}

/// The address behind each tracker's line with its place among the addresses, where it is plain
/// which one that is: one line and one address with that host.
fn own_rows(t: &Torrent, rows: Option<&[TrackerRow]>) -> Vec<Option<(usize, TrackerRow)>> {
    let rows = rows.unwrap_or_default();
    t.trackers
        .iter()
        .map(|x| {
            let mut of_host = rows
                .iter()
                .enumerate()
                .filter(|(_, r)| bolttorrent_core::host_of(&r.url) == x.host);
            let one = of_host.next().filter(|_| of_host.next().is_none())?;
            let alone = t.trackers.iter().filter(|y| y.host == x.host).count() == 1;
            alone.then(|| (one.0, one.1.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn tr() -> Tracker {
        Tracker {
            host: "bt.example.org".into(),
            seeders: None,
            leechers: None,
            last_ok_secs: None,
            next_announce_secs: None,
            error: None,
            contacted: false,
            updating: false,
            warning: None,
        }
    }

    #[test]
    fn a_trackers_line_knows_its_address_only_when_it_is_plain() {
        use crate::{
            api::{Kind, StateName},
            views::list::sort::tests::torrent,
        };
        let row = |id, url: &str| TrackerRow {
            id,
            url: url.into(),
            tier: 0,
        };
        let mut t = torrent("x", Kind::Intake, StateName::Seeding);
        let at = |host: &str| Tracker {
            host: host.into(),
            ..tr()
        };
        t.trackers = vec![at("a.org"), at("b.org")];
        let rows = [
            row(1, "udp://b.org:1337/announce"),
            row(2, "http://a.org/ann?uk=…"),
            row(3, "udp://b.org:80/announce"),
        ];
        let own = own_rows(&t, Some(&rows));
        assert_eq!(own[0].as_ref().map(|(i, r)| (*i, r.id)), Some((1, 2)));
        assert_eq!(own[1], None, "two addresses of one host stay in the list");
        assert_eq!(own_rows(&t, None), [None, None]);
    }

    #[test]
    fn trackers_say_what_they_did() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        assert_eq!(tracker_sub(&tr()), "not contacted yet");
        let mut x = tr();
        x.contacted = true;
        assert_eq!(tracker_sub(&x), "waiting for a reply");
        x.last_ok_secs = Some(30);
        assert_eq!(tracker_sub(&x), "replied just now");
        x.last_ok_secs = Some(600);
        assert_eq!(tracker_sub(&x), "replied 10\u{a0}min ago");
        x.error = Some("retracker.local · failed to lookup address".into());
        assert_eq!(
            tracker_sub(&x),
            "retracker.local: the tracker's address was not found"
        );
    }
}
