//! The status bar, 28 px high: what stands nowhere else in the window. The peers, what this run of
//! BoltTorrent moved, the room left on the downloads' disk (a click frees some, `dialogs::space`;
//! amber when the queue needs more than there is) and the journal's button. The speeds are here only
//! while no tile tells them; the limits are the title bar's. What only an engineer reads (TCP
//! attempts, DHT nodes, the uptime) stands in the tooltips (round 25). The session numbers come from
//! `session_stats()` every 2 s; the view asks for them itself.

use crate::theme::KeyStop as _;
use std::time::Duration;

use gpui_kit::{
    AsyncApp, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _,
    Styled as _, WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{ConnStat, Link, SessionStats},
    format::{bytes, duration, speed},
    i18n::{L, Lf},
    model::AppModel,
    theme::{self, glyph, size},
    views::{
        classic::drive_of,
        dialogs::space,
        fixes::disk_of,
        hero,
        tablo::{anim::pressed, text_width},
    },
};

/// The air between the parts, and the bar's padding left and right.
const GAP: f32 = 14.;
const PAD: f32 = 16. + 10.;
/// A part's icon and the gap after it; the padding of the parts that are buttons.
const ICON: f32 = 11. + 4.;
const BUTTON: f32 = 12.;

/// The parts that step aside when the bar is short of room (a narrow window, big text). The
/// speeds and the Log button always stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Keep {
    peers: bool,
    session: bool,
    free: bool,
}

/// How wide each part is drawn, 0 for a part the bar has nothing for.
#[derive(Clone, Copy, Debug, Default)]
struct Widths {
    /// The speeds and the Log button: they always stay.
    speeds: f32,
    log: f32,
    peers: f32,
    session: f32,
    free: f32,
}

/// The bar's width with the parts of `k`, laid out as `render` lays them out: the parts there are,
/// the empty stretch before the free space, a gap between each two.
fn total(w: &Widths, k: &Keep) -> f32 {
    let parts = [
        w.speeds,
        if k.peers { w.peers } else { 0. },
        if k.session { w.session } else { 0. },
        if k.free { w.free } else { 0. },
        w.log,
    ];
    let there = parts.iter().filter(|w| **w > 0.).count() as f32;
    PAD + parts.iter().sum::<f32>() + GAP * there
}

/// What fits in `room`: the parts go in this order, the least needed first.
fn keep(w: &Widths, room: f32) -> Keep {
    let mut k = Keep { peers: true, session: true, free: true };
    let steps: [fn(&mut Keep); 3] =
        [|k| k.session = false, |k| k.peers = false, |k| k.free = false];
    for drop in steps {
        if total(w, &k) <= room {
            break;
        }
        drop(&mut k);
    }
    k
}

/// A live number keeps the width of its digits, not of their shapes: the parts that fit do not
/// change as a speed ticks.
fn steady(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

pub struct StatusBarView {
    model: Entity<AppModel>,
    stats: Option<SessionStats>,
    /// The downloads' folder and the room left on its disk, asked every 30 s and when «Освободить
    /// место» closes.
    free: Option<(String, u64)>,
    freeing: bool,
}

impl StatusBarView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |this: &mut Self, model, cx| {
            let open = model.read(cx).space_open;
            if std::mem::replace(&mut this.freeing, open) && !open {
                this.ask_free(cx);
            }
            cx.notify();
        })
        .detach();
        let backend = model.read(cx).backend();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                // A failed call just leaves the last numbers (React: `() => {}`).
                if let Ok(s) = backend.session_stats().await {
                    let alive = this.update(cx, |v, cx| {
                        if v.stats.as_ref() != Some(&s) {
                            v.stats = Some(s);
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
        })
        .detach();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok(known) = this.update(cx, |v, cx| v.ask_free(cx)) else {
                    break;
                };
                // The folder is not known yet: again soon.
                let wait = Duration::from_secs(if known { 30 } else { 2 });
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
        Self { model, stats: None, free: None, freeing: false }
    }

    /// Asks for the room on the disk new downloads go to; false while their folder is not known.
    fn ask_free(&self, cx: &mut Context<Self>) -> bool {
        let m = self.model.read(cx);
        let Some(dir) = m.app.as_ref().map(|a| a.download_dir.clone()) else {
            return false;
        };
        let call = m.backend().free_space(&dir);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(Some(free)) = call.await {
                let now = Some((dir, free));
                let _ = this.update(cx, |v, cx| {
                    if v.free != now {
                        v.free = now;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        true
    }
}

use crate::views::tip::tip;

/// One part of the bar with its tooltip.
fn part(id: &'static str, hint: String) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_1()
        .tooltip(tip(hint))
}

fn conn(c: &ConnStat) -> String {
    if c.attempts == 0 {
        return "—".to_owned();
    }
    Lf!(
        "{successes} of {attempts}",
        "{successes} из {attempts}",
        successes = c.successes,
        attempts = c.attempts,
    )
}

impl Render for StatusBarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("status_bar");
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let snap = m.snap.as_deref();
        let (down, up) = snap.map_or((0, 0), |s| (s.down_bps, s.up_bps));
        let up_link =
            snap.is_some_and(|s| matches!(s.link, Link::Up { .. }) || s.intake_link.is_up());
        // With a change that is still on its way: the limits answer their menu at once.
        let settings = m.engine_now();

        // The texts of the parts first, then which of them fit (`keep`).
        let st = self.stats.as_ref();
        let peers = st.map(|st| Lf!("peers {n}", "пиры {n}", n = st.peers_live));
        let tcp = st.map(|st| {
            let mut tcp = format!("TCP {}", conn(&st.tcp));
            if settings.as_ref().is_some_and(|s| s.utp) {
                tcp.push_str(&format!(" · uTP {}", conn(&st.utp)));
            }
            tcp
        });
        let dht = st.map(|st| match &st.dht {
            Some(d) => format!(
                "DHT {} {}",
                d.nodes,
                crate::i18n::plural(
                    d.nodes as u64,
                    ["node", "nodes"],
                    ["узел", "узла", "узлов"],
                )
            ),
            None => L("DHT off", "DHT выкл").to_owned(),
        });
        let session = st.map(|st| {
            Lf!(
                "session ↓ {down} ↑ {up}",
                "за сессию ↓ {down} ↑ {up}",
                down = bytes(st.downloaded_bytes),
                up = bytes(st.uploaded_bytes),
            )
        });
        let uptime = st
            .filter(|_| up_link)
            .map(|st| Lf!("Running for {time}", "Работает {time}", time = duration(st.uptime_secs)));
        // More is still to come than there is room for: said while something can be done about it.
        let short = self.free.as_ref().map_or(0, |(dir, n)| space::lacking(m, &disk_of(dir), *n));
        let free = self.free.as_ref().map(|(dir, n)| {
            let disk = drive_of(dir);
            let n = bytes(if short > 0 { short } else { *n });
            match (short > 0, disk.is_empty()) {
                (false, true) => Lf!("{n} free", "свободно {n}"),
                (false, false) => Lf!("{n} free on {disk}", "свободно на {disk} {n}"),
                (true, true) => Lf!("{n} short", "не хватит места: {n}"),
                (true, false) => Lf!("{n} short on {disk}", "на {disk} не хватит {n}"),
            }
        });
        let room = crate::chrome::room(window).width.as_f32();
        let told = hero::speeds_in_sight(m, m.list_width(room));

        let keep = {
            let tw = |s: Option<&str>| {
                s.map_or(0., |s| {
                    text_width(window, &steady(s), theme::fs(11.5), FontWeight::NORMAL)
                })
            };
            // A speed is measured at its widest, so the bar does not change as it ticks.
            let widest = tw(Some(&speed(999 * 1024 * 1024)));
            let w = Widths {
                speeds: if told { 0. } else { 2. * (ICON + widest) + GAP },
                log: 16. + 11. + 6. + tw(Some(L("Log", "Журнал"))),
                peers: peers.as_deref().map_or(0., |s| ICON + tw(Some(s))),
                session: session.as_deref().map_or(0., |s| BUTTON + tw(Some(s))),
                free: free
                    .as_deref()
                    .map_or(0., |s| BUTTON + if short > 0 { ICON } else { 0. } + tw(Some(s))),
            };
            // A few pixels of slack for the rounding of the layout.
            keep(&w, room - 4.)
        };

        // Cached by the window, laid out on its own: the whole width of the box it was given.
        let mut bar = div()
            .w_full()
            .h(px(size::status_bar()))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(GAP))
            .pl(px(16.))
            .pr(px(10.))
            .border_t_1()
            .border_color(p.line)
            .text_size(theme::fs(11.5))
            .font_features(theme::tnum())
            .text_color(p.text_3)
            .whitespace_nowrap()
            .overflow_hidden()
            .when(!told, |bar| {
                bar.child(
                    part("sb-down", L("Download now", "Приём сейчас").to_owned())
                        .debug_selector(|| "sb-down".into())
                        .when(down > 0, |this| this.text_color(p.text_2))
                        .child(theme::icon_inherit(glyph::DOWN, 12.))
                        .child(speed(down)),
                )
                .child(
                    part("sb-up", L("Upload now", "Отдача сейчас").to_owned())
                        .when(up > 0, |this| this.text_color(p.text_2))
                        .child(theme::icon_inherit(glyph::UP, 12.))
                        .child(speed(up)),
                )
            });

        if let Some(st) = st {
            // The bar keeps qBittorrent's short words; its tooltips say them plainly.
            let peers_tip = Lf!(
                "Peers are other computers with the same torrents.\nConnected {peers_live}, connecting {peers_connecting} (no answer yet), waiting their turn {peers_queued}, dropped {peers_dead}, known {peers_seen}",
                "Пиры — другие компьютеры с теми же раздачами.\nПодключены {peers_live}, подключаются {peers_connecting} (ещё не ответили), ждут очереди {peers_queued}, отвалились {peers_dead}, известны {peers_seen}",
                peers_live = st.peers_live,
                peers_connecting = st.peers_connecting,
                peers_queued = st.peers_queued,
                peers_dead = st.peers_dead,
                peers_seen = st.peers_seen,
            );
            // How they are reached and found: numbers to look at when something is wrong.
            let peers_tip = [Some(peers_tip), tcp, dht]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("\n");
            if let Some(peers) = peers.filter(|_| keep.peers) {
                bar = bar.child(
                    part("sb-peers", peers_tip)
                        .child(theme::icon_inherit(glyph::PEOPLE, 12.))
                        .child(peers),
                );
            }
            let hover_bg = p.raise_2;
            let hover_fg = p.text;
            let press = pressed(hover_bg, hover_fg);
            if let Some(session) = session.filter(|_| keep.session) {
                bar = bar.child(
                    part(
                        "sb-session",
                        {
                            let text = L(
                                "Since BoltTorrent started. Click for the statistics",
                                "С запуска BoltTorrent. Щёлкните, чтобы открыть статистику",
                            );
                            match uptime {
                                Some(up) => format!("{text}\n{up}"),
                                None => text.to_owned(),
                            }
                        },
                    )
                    .px(px(6.))
                    .h(px(22.))
                    .rounded(theme::r(4.))
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                    .active(move |s| s.bg(press).text_color(hover_fg))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model
                            .update(cx, |m, cx| m.open_session_stats(true, cx));
                    }))
                    .child(session),
                );
            }
        }

        bar = bar.child(div().flex_1());

        let (hover_bg, hover_fg) = (p.raise_2, p.text);
        let press = pressed(hover_bg, hover_fg);
        if let Some(free) = free.filter(|_| keep.free) {
            bar = bar.child(
                part("sb-free", space::room_hint(short > 0).to_owned())
                .when(short > 0, |d| {
                    d.text_color(p.amber).child(theme::svg_icon_inherit_as("triangle-alert", 12., true))
                })
                .px(px(6.))
                .h(px(22.))
                .rounded(theme::r(4.))
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .active(move |s| s.bg(press).text_color(hover_fg))
                .debug_selector(|| "sb-free".into())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| m.open_space(None, cx));
                }))
                .child(free),
            );
        }
        let bar = bar.child(
            div()
                .id("sb-log")
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(6.))
                .h(theme::ctl(24.))
                .px_2()
                .rounded(theme::r(5.))
                .text_color(p.text_2)
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .active(move |s| s.bg(press).text_color(hover_fg))
                .child(theme::icon_inherit(glyph::LOGS, 12.))
                .child(L("Log", "Журнал"))
                .debug_selector(|| "sb-log".into())
                .tooltip(tip(L(
                    "What happened: downloads, uploads, errors (Ctrl+Shift+E)",
                    "Что происходило: скачано, отдано, ошибки (Ctrl+Shift+E)",
                )))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| m.open_events(cx));
                })),
        );
        div().id("status-bar").w_full().flex_shrink_0().child(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths() -> Widths {
        Widths { speeds: 150., log: 70., peers: 60., session: 160., free: 120. }
    }

    #[test]
    fn the_parts_step_aside_in_their_order() {
        let w = widths();
        let all = keep(&w, 2000.);
        assert!(all.session && all.free && all.peers);
        // Everything: the padding, the five parts and the empty stretch with a gap between each.
        let full = total(&w, &all);
        assert_eq!(full, PAD + 150. + 60. + 160. + 120. + 70. + 5. * GAP);
        assert_eq!(keep(&w, full), all);
        let k = keep(&w, full - 1.);
        assert!(!k.session && k.peers && k.free);
        // The free space has something to press: it goes last.
        let k = keep(&w, full - 180.);
        assert!(!k.session && !k.peers && k.free);
        // At the least the speeds and the Log button stay.
        let k = keep(&w, 100.);
        assert_eq!(k, Keep::default());
        assert_eq!(total(&w, &k), PAD + 150. + 70. + 2. * GAP);
        // Told by the tiles they take no room.
        assert_eq!(total(&Widths { speeds: 0., ..w }, &k), PAD + 70. + GAP);
    }

    #[test]
    fn live_numbers_measure_steady() {
        assert_eq!(steady("8,3 МБ/с"), "0,0 МБ/с");
        assert_eq!(steady("пиры 57"), "пиры 00");
    }
}
