//! The status bar (`.t-sb`, 28 px): the open network's connection and port, DHT nodes, the
//! speeds with the session's totals and the upload limit, TorrentVPN's address and how many
//! came in through it, the free space where downloads go. The session numbers come from
//! `session_stats()` every 2 s, as Tablo's status bar gets them; the free space every 30 s and
//! when «Освободить место» closes. Too little of it for what still downloads is told in amber.

use crate::theme::{KeyStop as _, Words as _};
use std::time::Duration;

use gpui_kit::{
    AnyElement, AsyncApp, Context, Div, Entity, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Task, WeakEntity, Window, div, prelude::FluentBuilder as _, px, relative,
};

use crate::{
    api::{IntakeLink, Kind, Link, StartupStep},
    chrome::Corners as _,
    format::{bytes, speed},
    i18n::{L, Lf, plural},
    layout::StatusItem,
    model::AppModel,
    motion,
    prefs::Look,
    theme::{self, Palette},
    views::{dialogs::space, fixes},
};

use super::{
    ClassicView, Frame, Pop, status_h,
    ui::{grouped, tip},
};

/// Below these window widths the session totals, then TorrentVPN, step aside.
const NO_TOTALS: f32 = 1140.;
const NO_VPN: f32 = 1010.;
/// Then what the table holds, then the DHT; all are for the design's text size.
const NO_PICKED: f32 = 800.;
const NO_DHT: f32 = 700.;
/// Then the words of a start: its numbers stay.
const NO_WORDS: f32 = 600.;
/// What «5 ошибок» takes besides its words: its padding, icon, the rule after it and the gaps.
const BADGE_ROOM: f32 = 16. + 12. + 5. + 1. + 2. * 14. - 4.;
/// What the words of «Подключено · порт 6881» take, which the widths above were set for.
const CONN_ROOM: f32 = 140.;
/// A start's bar and the gap before it.
const START_BAR: f32 = 6. + 64.;

fn classic(model: &Entity<AppModel>, cx: &gpui_kit::App) -> bool {
    model.read(cx).look() == Look::Classic
}

/// Session numbers every 2 s while Classic is on screen.
pub(super) fn poll_session(model: &Entity<AppModel>, cx: &mut Context<ClassicView>) -> Task<()> {
    let backend = model.read(cx).backend();
    let model = model.clone();
    cx.spawn(
        async move |this: WeakEntity<ClassicView>, cx: &mut AsyncApp| {
            loop {
                if cx.update(|cx| classic(&model, cx))
                    && let Ok(s) = backend.session_stats().await
                {
                    let alive = this.update(cx, |v, cx| {
                        if v.session.as_ref() != Some(&s) {
                            v.session = Some(s);
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
        },
    )
}

/// The free space of the download folder's drive every 30 s.
pub(super) fn poll_free(model: &Entity<AppModel>, cx: &mut Context<ClassicView>) -> Task<()> {
    let backend = model.read(cx).backend();
    let model = model.clone();
    cx.spawn(
        async move |this: WeakEntity<ClassicView>, cx: &mut AsyncApp| {
            loop {
                let dir = cx.update(|cx| {
                    let m = model.read(cx);
                    (m.look() == Look::Classic)
                        .then(|| m.app.as_ref().map(|a| a.download_dir.clone()))
                        .flatten()
                });
                let mut wait = Duration::from_secs(30);
                match dir {
                    Some(dir) => {
                        if let Ok(Some(free)) = backend.free_space(&dir).await {
                            let now = Some((dir, free));
                            let alive = this.update(cx, |v, cx| {
                                if v.free != now {
                                    v.free = now;
                                    cx.notify();
                                }
                            });
                            if alive.is_err() {
                                break;
                            }
                        }
                    }
                    // Not on screen, or the settings are not here yet: look again soon.
                    None => wait = Duration::from_secs(2),
                }
                cx.background_executor().timer(wait).await;
            }
        },
    )
}

/// "E:" of "E:\_films"; empty for other paths.
pub fn drive_of(path: &str) -> String {
    // A Mac's other disks by their names; its own has none worth telling.
    if let Some(rest) = path.strip_prefix("/Volumes/") {
        return rest.split('/').next().unwrap_or_default().to_owned();
    }
    // On Linux where another disk is mounted; the first one is everywhere else.
    #[cfg(target_os = "linux")]
    if path.starts_with('/') {
        let root = bolttorrent_core::disk::volume_root(path.as_ref());
        return if root == std::path::Path::new("/") { String::new() } else { root.display().to_string() };
    }
    let b = path.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        path[..2].to_uppercase()
    } else {
        String::new()
    }
}

fn sep(p: &Palette) -> Div {
    div().flex_shrink_0().w(px(1.)).h(px(14.)).bg(p.line_2)
}

fn strong(text: impl Into<gpui_kit::SharedString>, c: Hsla) -> Div {
    div()
        .text_color(c)
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

fn part(id: &'static str) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(4.))
}

impl ClassicView {
    /// The status bar's menu: which parts show.
    fn status_menu(
        &mut self,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let l = self.layout(cx);
        let mut items = vec![Pop::Title(L("Status bar", "Строка состояния"))];
        let air = self.model.read(cx).air_on();
        for i in StatusItem::ALL {
            if i == StatusItem::Vpn && !air {
                continue;
            }
            items.push(Pop::check(
                i.name(),
                l.shows(i),
                false,
                move |this, _, cx| {
                    this.edit_layout(cx, |l| l.toggle_status(i));
                },
            ));
        }
        self.popup(at, items, window, cx);
    }

    pub(super) fn render_status(
        &self,
        f: &Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::colors(cx);
        let w = crate::chrome::room(window).width.as_f32();
        let m = self.model.read(cx);
        // «5 ошибок» stands first and always; the parts after it step aside that much sooner.
        let (fixes_n, fixes_red) = self.mend(cx);
        let fixes_probe = fixes::badge_probe(m);
        let fixes_text = fixes::count_text(fixes_n);
        let w = if fixes_n > 0 {
            let words = theme::fs(11.5).as_f32();
            w - BADGE_ROOM - super::ui::text_w_in(window, &fixes_text, words, FontWeight::SEMIBOLD)
        } else {
            w
        };
        // Bigger text needs a wider window for the same parts.
        let w = w / super::ui::text_scale();
        let snap = m.snap.as_deref();
        // A first start without an adapter says so, not that one is missing.
        let unset = m.needs_adapter();
        let air = m.air_on();
        // In one list the regular connection is the one that counts: downloads need it, and the
        // VPN's has its own part.
        let mode = if m.merged() { Kind::Intake } else { f.mode };

        // A start of the download session with its list: its step and how far it got, also once
        // the session is up and the list still goes in (issue #12).
        let startup = snap.filter(|_| mode == Kind::Intake).and_then(|s| s.startup.as_ref());
        // Its words and bar are longer than «Подключено · порт 6881»: the parts after them step
        // aside that much sooner, and where even that leaves too little room only its numbers
        // stay («1250 / 3163», the words go to the tooltip). The free space keeps its place at
        // the right edge.
        let (w, tight) = match startup {
            Some(st) => {
                let words = theme::fs(11.5).as_f32();
                let words = super::ui::figures_w(window, &crate::present::startup_text(st), words);
                let bar = if st.step == StartupStep::Opening { 0. } else { START_BAR };
                let w = w - (words + bar - CONN_ROOM).max(0.) / super::ui::text_scale();
                (w, w < NO_WORDS)
            }
            None => (w, false),
        };

        // The open network's connection.
        let (ok, wait, text, port) = match (mode, snap, startup) {
            (_, None, _) => (false, true, L("Starting…", "Запуск…").to_owned(), None),
            (Kind::Intake, Some(_), Some(st)) => {
                let text = if tight {
                    crate::present::startup_short(st)
                } else {
                    crate::present::startup_text(st)
                };
                (false, true, text, None)
            }
            (Kind::Intake, Some(s), None) => match &s.intake_link {
                IntakeLink::Up { listen_port } => (
                    true,
                    false,
                    L("Connected", "Подключено").to_owned(),
                    *listen_port,
                ),
                IntakeLink::Starting { .. } => {
                    (false, true, L("Starting…", "Запуск…").to_owned(), None)
                }
                IntakeLink::Error { .. } => (
                    false,
                    false,
                    L("Downloads stopped", "Загрузки остановлены").to_owned(),
                    None,
                ),
            },
            (Kind::Air, Some(s), _) => match &s.link {
                Link::Up { listen_port, .. } => (
                    true,
                    false,
                    L("Connected", "Подключено").to_owned(),
                    *listen_port,
                ),
                Link::Starting { adapter, .. } => (
                    false,
                    true,
                    match adapter.is_empty() {
                        false => Lf!("Looking for {adapter}…", "Ищем {adapter}…"),
                        true => L("Looking for the adapter…", "Ищем адаптер…").to_owned(),
                    },
                    None,
                ),
                Link::Waiting { .. } if unset => (
                    false,
                    false,
                    L(
                        "No adapter chosen · Air won't seed",
                        "Адаптер не выбран · Эфир не раздаёт",
                    )
                    .to_owned(),
                    None,
                ),
                Link::Waiting { .. } => (
                    false,
                    false,
                    L("No adapter · Air stopped", "Нет адаптера · Эфир стоит").to_owned(),
                    None,
                ),
            },
        };
        let dot: AnyElement = if wait {
            motion::spinner_in("cl-sb-spin", 12., p.text_3, cx.reduce_motion())
        } else {
            div()
                .flex_shrink_0()
                .size(px(7.))
                .rounded_full()
                .bg(if ok { p.green } else { p.red })
                .into_any_element()
        };
        let (hover_bg, press_bg) = (p.raise_2, p.raise_3);
        // What a click opens has a plate under the pointer; what only tells has none.
        let pressed = |d: gpui_kit::Stateful<Div>| {
            d.px(px(6.))
                .h(px(22.))
                .mx(px(-6.))
                .rounded(theme::r(5.))
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(press_bg))
        };
        let conn = pressed(part("cl-sb-conn"))
            .debug_selector(|| "cl-sb-conn".into())
            .gap(px(6.))
            .when(!ok && !wait, |d| d.text_color(p.red))
            // A start's words are the last to give way, cut short.
            .when(startup.is_some(), |d| d.flex_shrink_1().min_w_0())
            .child(dot)
            // The words and the number one gap apart, as in the other parts ("DHT: 312 узлов"):
            // the "·" sits evenly between them.
            .child(if startup.is_some() {
                div().min_w_0().truncate().child(text)
            } else {
                div()
                    .flex()
                    .gap(px(4.))
                    .child(text)
                    .when_some(port, |d, port| {
                        d.child("·")
                            .child(L("port", "порт"))
                            .child(strong(port.to_string(), p.text))
                    })
            })
            .when_some(startup.filter(|st| st.step != StartupStep::Opening), |d, st| {
                let part = crate::present::startup_part(st);
                d.child(
                    div()
                        .flex_shrink_0()
                        .w(px(64.))
                        .h(px(4.))
                        .rounded(theme::r(2.))
                        .bg(p.line)
                        .child(div().h_full().w(relative(part)).rounded(theme::r(2.)).bg(p.blue)),
                )
            })
            .tooltip(tip({
                let mut lines = Vec::new();
                if let Some(st) = startup {
                    // Its numbers alone in the bar: its words here.
                    if tight {
                        lines.push(crate::present::startup_text(st));
                    }
                    lines.push(crate::present::startup_details(st));
                }
                lines.push(L("Network settings (click)", "Настройки сети (нажмите)").to_owned());
                lines.retain(|l| !l.is_empty());
                lines.join("\n")
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| m.open_connection(cx));
            }));

        // The parts the layout keeps, in groups with a rule between them.
        let l = self.layout(cx);
        let shows = |i: StatusItem| l.shows(i);
        let mut groups: Vec<Vec<AnyElement>> = Vec::new();
        if shows(StatusItem::Picked) && w >= NO_PICKED && f.whole > 0 && !f.stats_open {
            let picked = f.picked.len();
            let (n, size) = if picked > 1 {
                let of: std::collections::HashSet<&String> = f.picked.iter().collect();
                let list = f.rows.iter().filter(|t| of.contains(&t.info_hash));
                (picked, list.map(|t| t.selected_bytes).sum::<u64>())
            } else {
                // Folded groups count as well.
                (f.shown(), f.bytes)
            };
            let what = match picked > 1 {
                true => L("Selected:", "Выбрано:"),
                false => L("Torrents:", "Раздач:"),
            };
            // With a filter on: of how many.
            let of = (picked <= 1 && n < f.whole).then(|| Lf!(
                "of {n}",
                "из {n}",
                n = grouped(f.whole as u64),
            ));
            groups.push(vec![
                part("cl-sb-picked")
                    .debug_selector(|| "cl-sb-picked".into())
                    .child(what)
                    .child(strong(grouped(n as u64), p.text))
                    .children(of)
                    .child("·")
                    .child(bytes(size))
                    .tooltip(tip(if picked > 1 {
                        L(
                            "The selected torrents and their size together",
                            "Сколько раздач выбрано и их общий размер",
                        )
                    } else {
                        L(
                            "The torrents in the table and their size together",
                            "Сколько раздач в таблице и их общий размер",
                        )
                    }))
                    .into_any_element(),
            ]);
        }
        if shows(StatusItem::Connection) {
            groups.push(vec![conn.into_any_element()]);
        }

        let st = self.session.as_ref();
        if let Some(st) = st.filter(|_| w >= NO_DHT && shows(StatusItem::Dht)) {
            let dht: AnyElement = match &st.dht {
                Some(d) => div()
                    .flex()
                    .gap(px(4.))
                    .child("DHT:")
                    .child(strong(grouped(d.nodes as u64), p.text))
                    .child(plural(
                        d.nodes as u64,
                        ["node", "nodes"],
                        ["узел", "узла", "узлов"],
                    ))
                    .into_any_element(),
                None => div().child(L("DHT off", "DHT выкл.")).into_any_element(),
            };
            groups.push(vec![
                part("cl-sb-dht")
                    .child(dht)
                    .tooltip(tip(L("Nodes in the DHT table", "Узлы в таблице DHT")))
                    .into_any_element(),
            ]);
        }

        let (down, up) = snap.map_or((0, 0), |s| (s.down_bps, s.up_bps));
        let totals = w >= NO_TOTALS && shows(StatusItem::Totals);
        let settings = snap.map(|s| &s.settings);
        let (up_limit, down_limit) = settings.map_or((None, None), |s| s.limits_now());
        let show = |k: Option<u32>| k.map(|k| speed(u64::from(k) * 1024));
        let (up_limit, down_limit) = (show(up_limit), show(down_limit));
        let sp = |v: u64| {
            if v > 0 {
                speed(v)
            } else {
                L("0 B/s", "0 Б/с").to_owned()
            }
        };
        let mut speeds = Vec::new();
        if shows(StatusItem::Down) {
            speeds.push(
                pressed(part("cl-sb-down"))
                    // The colours of the graph right over them.
                    .child(theme::svg_icon("arrow-down", 12., p.blue))
                    .child(strong(sp(down), p.text))
                    .when_some(down_limit, |d, l| d.child(format!("/ {l}")))
                    .when_some(st.filter(|_| totals), |d, st| {
                        d.child(format!("({})", bytes(st.downloaded_bytes)))
                    })
                    .tooltip(tip(L(
                        "Download now / its limit (this session). Click for the statistics",
                        "Приём сейчас / предел (за сессию). Нажмите, чтобы открыть статистику",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model
                            .update(cx, |m, cx| m.open_session_stats(true, cx));
                    }))
                    .into_any_element(),
            );
        }
        if shows(StatusItem::Up) {
            speeds.push(
                pressed(part("cl-sb-up"))
                    .child(theme::svg_icon("arrow-up", 12., p.green))
                    .child(strong(sp(up), p.text))
                    .when_some(up_limit, |d, l| d.child(format!("/ {l}")))
                    .when_some(st.filter(|_| totals), |d, st| {
                        d.child(format!("({})", bytes(st.uploaded_bytes)))
                    })
                    .tooltip(tip(L(
                        "Upload now / its limit (this session). Click for the statistics",
                        "Отдача сейчас / предел (за сессию). Нажмите, чтобы открыть статистику",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model
                            .update(cx, |m, cx| m.open_session_stats(true, cx));
                    }))
                    .into_any_element(),
            );
        }
        if !speeds.is_empty() {
            groups.push(speeds);
        }

        // TorrentVPN: the adapter's address and who came in through it.
        if w >= NO_VPN
            && air
            && shows(StatusItem::Vpn)
            && let Some(s) = snap
        {
            let vpn = match &s.link {
                Link::Up {
                    adapter, address, ..
                } => {
                    let n = s.air_reach.incoming;
                    let came = Lf!(
                        ", {n} incoming",
                        ", {n} {ru_word}",
                        n = grouped(n),
                        ru_word = plural(n, ["", ""], ["входящее", "входящих", "входящих"]),
                    );
                    div()
                        .flex()
                        .child(format!("{adapter}: "))
                        .child(strong(address.clone(), p.text))
                        .child(came)
                        .into_any_element()
                }
                other => div()
                    .text_color(p.red)
                    .child(match other.adapter() {
                        _ if unset => L("No adapter chosen", "Адаптер не выбран").to_owned(),
                        "" => L("No adapter", "Нет адаптера").to_owned(),
                        name => Lf!("{name}: no adapter", "{name}: нет адаптера"),
                    })
                    .into_any_element(),
            };
            groups.push(vec![
                pressed(part("cl-sb-vpn"))
                    .debug_selector(|| "cl-sb-vpn".into())
                    .child(vpn)
                    .tooltip(tip(L(
                        "Air's adapter and the connections that came in through it. Click for Air's health",
                        "Адаптер Эфира и соединения, пришедшие через него. Нажмите, чтобы открыть «Здоровье Эфира»",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_health(true, cx));
                    }))
                    .into_any_element(),
            ]);
        }

        let mut bar = div()
            .id("cl-sb")
            .window_bottom(window)
            .debug_selector(|| "cl-sb".into())
            .h(px(status_h()))
            .flex_shrink_0()
            .row(14.)
            .px(px(12.))
            .bg(p.bg_2)
            .border_t_1()
            .border_color(p.line)
            .text_size(theme::fs(11.5))
            .font_features(theme::tnum())
            .text_color(p.text_2)
            .whitespace_nowrap()
            .overflow_hidden()
            // A right click chooses the parts, as in other programs' status bars.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.status_menu(ev.position, window, cx)
                }),
            );
        let badge = (fixes_n > 0).then(|| {
            let (c, ground, _) = fixes::badge_colors(fixes_red, &p);
            let (hover, press) = (c.opacity(0.22), c.opacity(0.30));
            part("cl-sb-fixes")
                .debug_selector(|| "fix-badge".into())
                .relative()
                .h(px(20.))
                .ml(px(-4.))
                .px(px(8.))
                .rounded(theme::r(6.))
                .gap(px(5.))
                .bg(ground)
                .text_color(c)
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(press))
                .child(fixes_probe)
                .child(theme::svg_icon_inherit_as("triangle-alert", 12., true))
                .child(fixes_text)
                .tooltip(tip(fixes::badge_tip(fixes_n)))
                .on_click(cx.listener(|this, e: &gpui_kit::ClickEvent, _, cx| {
                    this.model.update(cx, |m, cx| fixes::press_badge(m, e, cx));
                }))
        });
        bar = bar.children(badge);
        for (i, g) in groups.into_iter().enumerate() {
            if i > 0 || fixes_n > 0 {
                bar = bar.child(sep(&p));
            }
            bar = bar.children(g);
        }

        bar = bar.child(div().flex_1());
        if let Some((dir, free)) = self.free.as_ref().filter(|_| shows(StatusItem::Free)) {
            // More is still to come than there is room for: said while something can be done.
            let short = space::lacking(m, &fixes::disk_of(dir), *free);
            let drive = drive_of(dir);
            let label = match (short > 0, drive.is_empty()) {
                (false, true) => L("Free:", "Свободно:").to_owned(),
                (false, false) => Lf!("Free on {drive}", "Свободно на {drive}"),
                (true, true) => L("Short of room:", "Не хватит места:").to_owned(),
                (true, false) => Lf!("Short on {drive}", "На {drive} не хватит"),
            };
            let ink = if short > 0 { p.amber } else { p.text };
            bar = bar.child(
                part("cl-sb-free")
                    .debug_selector(|| "cl-sb-free".into())
                    .when(short > 0, |d| {
                        let sign = theme::svg_icon_inherit_as("triangle-alert", 12., true);
                        let sign = div().debug_selector(|| "cl-sb-short".into()).child(sign);
                        d.text_color(p.amber).child(sign)
                    })
                    .child(label)
                    .child(strong(bytes(if short > 0 { short } else { *free }), ink))
                    .px(px(6.))
                    .mr(px(-6.))
                    .h(px(22.))
                    .rounded(theme::r(5.))
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(press_bg))
                    .tooltip(tip(space::room_hint(short > 0)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_space(None, cx));
                    })),
            );
        }
        bar.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drives_come_from_windows_paths() {
        assert_eq!(drive_of("e:\\_films\\Dexter"), "E:");
        assert_eq!(drive_of("\\\\nas\\share"), "");
        assert_eq!(drive_of(""), "");
        assert_eq!(drive_of("/Volumes/Films/Dexter"), "Films");
        assert_eq!(drive_of("/Users/you/Downloads"), "");
    }
}
