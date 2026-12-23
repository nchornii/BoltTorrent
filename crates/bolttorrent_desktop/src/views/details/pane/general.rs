//! «Общие» of the pane: the facts of a torrent in columns.

use super::*;
use crate::theme::Words as _;

/// One decimal and a percent sign: "9.4%" / "9,4 %".
fn pct(f: f64) -> String {
    let p = f.clamp(0., 1.) * 100.;
    let s = if p >= 99.95 {
        "100".to_owned()
    } else {
        format!("{p:.1}")
    };
    format!("{}{}", decimal(s), percent_sign())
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
pub(super) fn peer_state(s: &str) -> String {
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
pub(super) fn reachable(t: &Torrent) -> f32 {
    1. - t
        .peers
        .iter()
        .map(|p| 1. - p.progress.unwrap_or(0.).clamp(0., 1.))
        .product::<f32>()
}

/// Paints a bar of cells: `alpha(i)` of `color` per cell. New pieces do not flash: they arrive
/// all the time while a torrent downloads, and the flashes kept the pane blinking.
pub(in crate::views::details) fn cell_bar(cells: Vec<f32>, color: Hsla, track: Hsla, floor: f32) -> impl IntoElement {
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
pub(super) fn pieces_share(t: &Torrent) -> f64 {
    if t.state == StateName::Moving {
        sort::have_of(t)
    } else {
        sort::share_of(t).0
    }
}

/// Issue #9, under General's bars: the file the check reads now and how far into it, or why the
/// check reads nothing (it waits its turn, or was paused midway), as Tablo's status line says it.
fn check_line(t: &Torrent, p: &Palette) -> Option<gpui_kit::Stateful<Div>> {
    let (icon, ink, line) = match crate::present::check_now(t).filter(|_| t.asked.is_none()) {
        Some((word, what)) => ("scan-search", p.amber, format!("{word}{colon}{what}", colon = crate::i18n::colon())),
        None => {
            let (word, what) = match crate::present::check_aside(t) {
                Some((word, what)) => (word, what.to_owned()),
                // Why it stands (issue #39), or what of a download waits for its check.
                None => stop_aside(t).or_else(|| crate::present::rest_aside(t))?,
            };
            let icon = if t.asked.is_some() {
                crate::views::tablo::ASKED_SVG
            } else if t.check_waits() || t.rest.is_some() {
                crate::views::tablo::CHECK_WAITS_SVG
            } else {
                crate::views::tablo::state_svg(t.state)
            };
            (icon, p.text_3, format!("{word} · {what}"))
        }
    };
    Some(
        div()
            .named("pane-check-file")
            .row(6.)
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

/// The fact whose words are as many as its place has room for.
const RATIO: &str = "pane-ratio-now";

impl DetailsView {
    /// How many columns of facts fit: three in the bottom dock, fewer in a narrow right dock
    /// or a small window of their own.
    fn fact_cols(&self, window: &Window, cx: &Context<Self>) -> usize {
        facts::columns(self.pane_width(window, cx), text_scale())
    }

    /// How wide the pane is: the window of its own, the right dock's width, or the window less
    /// the sidebar under the table.
    pub(in crate::views::details) fn pane_width(&self, window: &Window, cx: &Context<Self>) -> f32 {
        let vw = crate::chrome::room(window).width.as_f32();
        if self.always_docked {
            return vw;
        }
        // As Classic draws it: a right pane gives way to the table in a narrow window, and
        // the sidebar grows with the text.
        crate::views::classic::pane_width(&self.model.read(cx).prefs.layout.classic, vw)
    }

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

    pub(super) fn render_general(
        &mut self,
        t: &Torrent,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = super::super::unix_now();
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
            super::super::peer_extra::shade(super::super::peer_extra::availability_cells(&counts, CELLS))
        };
        let reach = if counts.is_empty() { reachable(t) } else { 0. };
        let green = p.green.opacity(0.75);

        let pieces_bar = cell_bar(cells, fill_c, track, 0.).into_any_element();
        let avail_bar = cell_bar(have, green, track, reach * 0.9).into_any_element();

        // The facts, in groups (`facts`).
        let of = |a: String, b: String| Lf!("{a} of {b}", "{a} из {b}");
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
        let conns = Lf!(
            "{peers_connected} (of {limit})",
            "{peers_connected} (из {limit})",
            peers_connected = t.peers_connected,
        );
        let ncols = self.fact_cols(window, cx);
        let pane_w = self.pane_width(window, cx);
        // As much as fits beside the labels, which are as wide as the language makes them.
        let ratio = |label_w: f32, window: &Window| match t.ratio_limit {
            // A limit of 0: it stops as soon as it is here.
            Some(r) if r <= 0. => Lf!(
                "{ratio} · don't seed",
                "{ratio} · не раздавать",
                ratio = two(copies(t)),
            ),
            Some(r) => Lf!(
                "{ratio} → goal {ratio2}",
                "{ratio} → цель {ratio2}",
                ratio = two(copies(t)),
                ratio2 = two(r as f64),
            ),
            // Without a limit the road goes on: the rank, and what is left to the next milestone.
            None if t.finished || t.kind == Kind::Air => {
                let at = crate::miles::Place::of(copies(t));
                let rank = at.rank().map(|r| format!(" · {}", r.name())).unwrap_or_default();
                let said = |rank: &str, left: &str| format!("{}{rank}{left}", two(copies(t)));
                let left = at.next.map(|m| {
                    let left = bytes(crate::miles::left_to(m, t.selected_bytes, t.uploaded_bytes));
                    let m = crate::miles::mile(m);
                    Lf!(" · {left} to {m}", " · до {m} ещё {left}")
                });
                let left = left.unwrap_or_default();
                // The rank gives way first (the tooltip has it), then the way to the milestone.
                let room = facts::value_w(pane_w, ncols, label_w) - 4.;
                let fits = |s: &String| {
                    figures_width(window, s, theme::fs(12.5), FontWeight::NORMAL) <= room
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
                    .map(super::super::pieces::present);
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
                Lf!("in {d}", "через {d}")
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
        let done_of = if crate::present::share_unknown(t) {
            "—".to_owned()
        } else {
            of(bytes(t.progress_bytes), bytes(t.selected_bytes))
        };
        // The road's own words on the ratio of what is all here.
        let road = (t.finished || t.kind == Kind::Air).then(|| crate::miles::title(t, now));
        // The words people may not know have a mark: what they mean, and how to read the figures.
        let download = vec![
            Fact::new("pane-left", L("Time left", "Осталось"), left),
            Fact::new("pane-done", L("Downloaded", "Скачано"), done_of),
            Fact::new("pane-speed", L("Speed", "Скорость"), speeds),
            Fact::new("pane-sent", L("Uploaded", "Отдано"), bytes(t.uploaded_bytes)),
            Fact::new(RATIO, L("Ratio", "Рейтинг"), String::new())
                .help(Explain::new("pane-ratio", &[Term::Ratio, Term::Miles], p))
                .tip(road),
        ];
        let peers = vec![
            Fact::new("pane-swarm-seeds", L("Seeds", "Сиды"), swarm(cs, ss)).help(
                Explain::new("pane-seeds", &[Term::Seed], p).note(L(
                    "“3 of 12”: you are connected to 3, the tracker counts 12 in all.",
                    "«3 из 12» — вы соединены с тремя, всего трекер насчитал двенадцать.",
                )),
            ),
            Fact::new("pane-swarm-peers", L("Peers", "Пиры"), swarm(cl.to_string(), sl)).help(
                Explain::new("pane-peers", &[Term::Peer], p).note(L(
                    "Only those still downloading are counted here; the seeds have a line of their own.",
                    "Здесь только те, кто ещё качает: сиды посчитаны отдельно, в строке «Сиды».",
                )),
            ),
            Fact::new("pane-conns", L("Connections", "Соединения"), conns),
            Fact::new("pane-tracker", L("Tracker", "Трекер"), tracker_text),
            Fact::new("pane-next", L("Next announce", "Повтор анонса"), next),
        ];
        let (folder, hash) = (t.folder.clone(), t.info_hash.clone());
        let place = vec![
            Fact::new("pane-folder", L("Folder", "Папка"), folder.clone())
                .tip(Some(Lf!("{folder} — click to open", "{folder} — нажмите, чтобы открыть")))
                .press(move |this, cx| {
                    let folder = folder.clone();
                    this.fire(
                        L("Couldn't open the folder", "Не удалось открыть папку"),
                        move |b| b.reveal(&folder),
                        cx,
                    );
                }),
            Fact::new("pane-added", L("Added", "Добавлена"), ago(t.added_unix, now)),
            Fact::new("pane-seeding", L("Seeding time", "Время раздачи"), seeding),
            Fact::new("pane-pieces-all", L("Pieces", "Куски"), pieces).help(
                Explain::new("pane-pieces", &[Term::Piece], p).note(L(
                    "“333 × 4 MB (219)”: how many pieces, the size of one, and how many you have.",
                    "«333 × 4 МБ (219)» — сколько всего кусков, размер одного и сколько уже есть у вас.",
                )),
            ),
            Fact::new("pane-hash", L("Hash", "Хеш"), hash_short)
                .tip(Some(Lf!("{hash} — click to copy", "{hash} — нажмите, чтобы скопировать")))
                .press(move |this, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()));
                    this.flash(|this, v| this.hash_copied = v, cx);
                }),
        ];
        let mut groups = vec![download, peers, place];
        groups.extend(self.about(t));
        let label_w = facts::label_w(&groups, window);
        if let Some(f) = groups[0].iter_mut().find(|f| f.id == RATIO) {
            f.value = ratio(label_w, window);
        }
        let grid = facts::grid(groups, ncols, label_w, pane_w, p, window, cx);

        let bar_row = |label: &str, help: Option<Explain>, bar: AnyElement, value: String| {
            div()
                .flex()
                .items_center()
                .gap(px(facts::GAP))
                .child(
                    div()
                        .w(px(label_w))
                        .flex_shrink_0()
                        .row(2.)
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
                        .w(px(60. * text_scale()))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .font_weight(FontWeight::MEDIUM)
                        .font_features(theme::tnum())
                        .text_color(p.text)
                        .child(value),
                )
        };
        let mut body = div()
            .px(px(16.))
            .pt(px(12.))
            .pb(px(14.))
            .col()
            .gap(px(10.));
        if let Some(e) = &t.error {
            // The engine's words in the user's language; the original stays in the tooltip.
            // The ways out are on the plate's right: the folder, a new check. Under the words where
            // both have no room side by side.
            let (said, raw) = (crate::present::engine_text(e), e.clone());
            let mend = self.mend_buttons(t, true, p, cx);
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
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
                            .min_w(theme::fs(300.))
                            .row(8.)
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
                .col()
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

    /// Under the numbers: the torrent's own labels, and what the .torrent file says.
    fn about(&self, t: &Torrent) -> [Vec<Fact>; 3] {
        let dash = |s: Option<String>| s.unwrap_or_else(|| "—".to_owned());
        let tags = (!t.tags.is_empty()).then(|| t.tags.join(", "));
        let labels = vec![
            Fact::new("pane-category", L("Category", "Категория"), dash(t.category.clone())),
            Fact::new("pane-tags", L("Tags", "Метки"), dash(tags)),
        ];
        let (mut made, mut rest) = (Vec::new(), Vec::new());
        if let Some(i) = &self.info {
            if let Some(at) = i.creation_unix {
                let d = local(at);
                let at = crate::format::day_year(d.date_naive());
                made.push(Fact::new("pane-created", L("Created", "Создана"), at));
            }
            if let Some(by) = i.created_by.clone().filter(|b| !b.is_empty()) {
                made.push(Fact::new("pane-created-by", L("Created with", "Чем создана"), by));
            }
            let private = if i.private {
                L("yes: no DHT, no PEX", "да: без DHT и PEX")
            } else {
                L("no", "нет")
            };
            rest.push(Fact::new("pane-private", L("Private", "Закрытая"), private.to_owned()));
        }
        if t.web_seeds > 0 {
            let n = t.web_seeds.to_string();
            rest.push(Fact::new("pane-web-seeds", L("HTTP sources", "HTTP-источники"), n));
        }
        if let Some(i) = &self.info {
            let v2 = super::super::v2::v2_facts(&t.info_hash, i);
            let ids = ["pane-format", "pane-hash-v2"];
            rest.extend(ids.into_iter().zip(v2).map(|(id, (k, v))| Fact::new(id, k, v)));
        }
        [labels, made, rest]
    }

    /// Below the facts: the comment, and the controls Tablo has on its Overview (the ratio limit,
    /// the magnet link, the edit dialog).
    fn render_about(
        &self,
        t: &Torrent,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let comment = self
            .info
            .is_some()
            .then(|| self.comment_text("pane-comment", p, cx))
            .flatten();
        let mut out = div().col().gap(px(8.));
        // The comment, the pane's whole width under the facts: a fact's line would cut it.
        if let Some(c) = comment {
            out = out.child(
                div()
                    .col()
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
}
