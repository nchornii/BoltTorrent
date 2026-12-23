//! «Обзор» of the panel: the road of copies, the facts, the pieces.

use super::*;
use crate::theme::Words as _;

impl DetailsView {
    /// The map of the pieces is worth its place only while they come or are checked.
    fn shows_pieces(&self, t: &Torrent) -> bool {
        (t.kind == Kind::Intake && !t.finished) || t.state == StateName::Checking
    }

    /// Whether the torrent has a tab of HTTP sources (Air never uses them).
    pub(in crate::views::details) fn has_sources(&self, t: &Torrent) -> bool {
        t.kind == Kind::Intake
            && (t.web_seeds > 0 || self.first_source.as_deref() == Some(&t.info_hash))
    }

    /// Whether the torrent does anything now; one that stands shows no empty chart and no empty
    /// map of its pieces.
    fn at_work(t: &Torrent) -> bool {
        !matches!(
            t.state,
            StateName::Paused | StateName::Done | StateName::Queued | StateName::Error
        )
    }

    pub(super) fn panel_overview(
        &mut self,
        t: &Torrent,
        cause: Option<&crate::why::Why>,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let air = t.kind == Kind::Air;
        let downloading = !air && !t.finished;
        let mut body = div().px(px(16.)).pt(px(14.)).pb(px(18.)).col();
        if let Some(e) = &t.error {
            // What went wrong. The way out its error names is the wide button below.
            let again = self.mend_buttons(t, false, p, cx);
            let room = self.room_wanted(t, cx);
            body = body.child(
                div()
                    .debug_selector(|| "panel-error".into())
                    .mb(px(14.))
                    .py(px(9.))
                    .px(px(12.))
                    .rounded(theme::r(10.))
                    .bg(p.red.opacity(0.1))
                    .col()
                    .gap(px(9.))
                    .text(12.5, 17.)
                    .child(
                        div()
                            .col()
                            .gap(px(2.))
                            .child(div().text_color(p.red).child(crate::present::engine_text(e)))
                            .children(room.map(|r| div().text_color(p.text_2).child(r))),
                    )
                    .child(again),
            );
        }
        if let Some(cause) = cause {
            body = body.child(div().mb(px(14.)).child(self.why_plate(t, cause, false, p, cx)));
        }
        // The wide button below downloads the rest: the plate offers another folder.
        if let Some(plate) = self.found_plate(t, false, p, cx) {
            body = body.child(div().mb(px(14.)).child(plate));
        }
        let mut first = true;
        let mut top = || {
            let v = if first { 0. } else { 22. };
            first = false;
            v
        };
        // What a person comes for first, the technical facts last. A download: how it goes and
        // where it lies. A film that is here: where it lies. A release in Air: its copies.
        let chart = self.has_chart(t, Self::at_work(t));
        if !downloading && !air {
            body = body.child(self.panel_where(t, p, top(), cx));
        }
        if air {
            body = body.child(self.panel_miles(t, p, top(), cx));
        }
        if chart {
            body = body.child(self.panel_chart(t, p, top(), window, cx));
        }
        if downloading {
            body = body.child(self.panel_where(t, p, top(), cx));
        } else if !air {
            body = body.child(self.panel_miles(t, p, top(), cx));
        }
        body = body.child(self.panel_facts(t, p, top(), cx));
        if air {
            body = body.child(self.panel_where(t, p, top(), cx));
        }
        let some_pieces = self.haves.as_ref().is_some_and(|h| h.bits.iter().any(|b| *b > 0));
        if self.shows_pieces(t) && (some_pieces || Self::at_work(t)) {
            body = body.child(self.panel_pieces(t, p, top()));
        }
        body = body.child(self.panel_about(t, p, top(), cx));
        body.children(self.comment_menu_layer(window, p, cx))
            .into_any_element()
    }

    /// «Вехи», the road of copies: the step being walked with its neighbours, the way to the
    /// next milestone in words, what lies past it (the answer to «а что дальше?») and what is
    /// behind, the older tenfolds folded into one line.
    fn panel_miles(
        &self,
        t: &Torrent,
        p: &Palette,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = unix_now();
        let at = Place::of(copies(t));
        let scale = text_scale();
        // What it has grown into: the block's one spot of colour.
        let rank = at.rank().map(|r| {
            div()
                .row(5.)
                .text_size(theme::fs(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(meters::rank_mark(
                    r,
                    true,
                    crate::views::achievements::accent(p),
                ))
                .child(r.name())
                .into_any_element()
        });

        // The milestones under the ends of their steps; the next one stands out.
        let (behind, ahead) = at.beside();
        let wide = behind.iter().chain(&ahead).any(|&m| m >= 10_000);
        let pip = if wide { 52. } else { 38. } * scale;
        let tick = |m: u32, on: bool| {
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(4.))
                .pr(px(1.))
                .whitespace_nowrap()
                .text_color(p.text_3)
                // What the next milestone makes of it stands right at its number.
                .when_some(Rank::opened_by(m).filter(|_| on), |d, r| {
                    d.child(theme::svg_icon(r.icon(), 12., p.text_3)).child(r.name())
                })
                .child(
                    div()
                        .when(on, |d| {
                            d.text_color(p.text).font_weight(FontWeight::SEMIBOLD)
                        })
                        .child(mile(m)),
                )
        };
        let ticks = div()
            .flex()
            .gap(px(meters::STEP_GAP))
            .text(10.5, 12.)
            .font_features(theme::tnum())
            .children(behind.iter().map(|&m| tick(m, false).w(px(pip)).flex_shrink_0()))
            .children(at.next.map(|m| tick(m, true).flex_1()))
            .children(ahead.iter().map(|&m| tick(m, false).w(px(pip)).flex_shrink_0()));

        let caption = |s: &str| {
            div()
                .pb(px(2.))
                .text_size(theme::fs(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_3)
                .child(s.to_owned())
        };
        // The numbers' column, wider on the far stretch of the road.
        let later = at.later();
        let far = (later.iter().copied().chain(t.copy_marks.iter().map(|m| m.copies)))
            .max()
            .unwrap_or(0);
        let num_w = match far {
            100_000.. => 64.,
            10_000.. => 56.,
            _ => 44.,
        } * scale;
        // A milestone's line: the number, what it makes of the torrent, and its fact.
        let line = |m: u32, reached: bool, what: AnyElement, fact: String| {
            div()
                .debug_selector(move || format!("panel-mile-{m}"))
                .row(8.)
                .min_h(theme::fs(23.))
                .text_size(theme::fs(12.))
                .font_features(theme::tnum())
                .child(
                    div()
                        .w(px(num_w))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if reached { p.text } else { p.text_2 })
                        .child(mile(m)),
                )
                .child(div().rest().child(what))
                .child(
                    div()
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_color(p.text_3)
                        .child(fact),
                )
        };
        let grows = |r: Rank, reached: bool| {
            let (mark, name) = if reached {
                (p.text_2, p.text)
            } else {
                (p.text_3, p.text_2)
            };
            div()
                .row(5.)
                .text_color(name)
                .child(meters::rank_mark(r, reached, mark))
                .child(r.name())
                .into_any_element()
        };

        // What its share limit lets it reach; past that the way ends by the user's own choice.
        let limit = miles::stops_at(t);
        let cut = |m: u32| limit.is_some_and(|l| l < f64::from(m));
        let stop = limit.filter(|_| !at.next.is_some_and(cut) && later.iter().any(|&m| cut(m)));
        let mut next = div().col();
        let reachable: Vec<u32> = later.into_iter().filter(|&m| !cut(m)).collect();
        let ahead_of_it = !reachable.is_empty() || stop.is_some();
        for m in reachable {
            let left = bytes(left_to(m, t.selected_bytes, t.uploaded_bytes));
            next = next.child(line(
                m,
                false,
                Rank::opened_by(m).map_or_else(|| div().into_any_element(), |r| grows(r, false)),
                Lf!("{left} more", "ещё {left}"),
            ));
        }
        next = next.when_some(stop, |d, l| {
            d.child(
                div()
                    .text(12., 17.)
                    .text_color(p.text_3)
                    .child(Lf!(
                        "At {ratio} seeding stops: the limit is in Options",
                        "На\u{a0}{ratio} раздача остановится: предел задан в\u{a0}«Параметрах»",
                        ratio = ratio(l),
                    )),
            )
        });

        // The milestones behind, the newest first; those before this tenfold wait in one line.
        let marks: Vec<CopyMark> = t.copy_marks.iter().rev().copied().collect();
        let this = 10u32.pow(at.last.max(1).ilog10());
        let fresh = marks.iter().filter(|m| m.copies >= this).count();
        let older = &marks[fresh..];
        let open = self.miles_open || older.len() < 2;
        let tight = self.tight();
        let shown = if open { marks.len() } else { fresh };
        let mut reached = div().col();
        for (i, m) in marks.iter().enumerate().take(shown) {
            // The narrowest column has the day without its hour, and one unit of the time it took.
            let when = m.at_unix.map_or_else(
                || L("earlier", "раньше").to_owned(),
                |at| if tight { crate::format::when(at, now) } else { ago(at, now) },
            );
            // How long the way from the milestone before it took, when both days are known.
            let before = marks.get(i + 1).map_or(Some(t.added_unix), |b| b.at_unix);
            let took = m
                .at_unix
                .zip(before)
                .map(|(a, b)| a.saturating_sub(b))
                .filter(|&s| s >= 60)
                // After ten days the hours say nothing.
                .map(|s| match s {
                    0..3_600 => s,
                    3_600..86_400 if tight => s / 3_600 * 3_600,
                    86_400.. if tight || s >= 10 * 86_400 => s / 86_400 * 86_400,
                    _ => s,
                })
                .map(duration)
                .map(|s| Lf!("in {s}", "за {s}"));
            let what = match Rank::opened_by(m.copies) {
                Some(r) => grows(r, true),
                None => div()
                    .truncate()
                    .text_color(p.text_3)
                    .children(took)
                    .into_any_element(),
            };
            reached = reached.child(line(m.copies, true, what, when));
        }
        if older.len() >= 2 {
            let (from, to) = (older[older.len() - 1].copies, older[0].copies);
            let hover = p.text;
            let label = if open {
                L("Show less", "Свернуть").to_owned()
            } else {
                let n = older.len() as u64;
                Lf!(
                    "Earlier: {milestones}, {from} to {to}",
                    "Раньше: {milestones}, от {from} до {to}",
                    milestones = count(n, ["milestone", "milestones"], ["веха", "вехи", "вех"]),
                    from = mile(from),
                    to = mile(to),
                )
            };
            reached = reached.child(
                div()
                    .named("panel-miles-older")
                    .row(4.)
                    .min_h(theme::fs(23.))
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.text_color(hover))
                    .child(div().min_w_0().child(label))
                    .child(theme::svg_icon_inherit(
                        if open { "chevron-up" } else { "chevron-down" },
                        12.,
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.miles_open = !this.miles_open;
                        cx.notify();
                    })),
            );
        }

        let (way, why) = miles::way(t, now);
        let help = Explain::new("pn-miles", &[Term::Miles], p);
        sec_with(L("Copies", "Копии"), Some(help), rank, top, p)
            .child(
                div()
                    .col()
                    .gap(px(6.))
                    .child(meters::road(&at, pip, 6., p).w_full())
                    .child(ticks),
            )
            .child(
                div()
                    .text(12., 17.)
                    .text_color(p.text_2)
                    .font_features(theme::tnum())
                    .child(way)
                    .children(why.map(|w| div().text_color(p.text_3).child(w))),
            )
            .when(ahead_of_it, |d| {
                d.child(
                    div()
                        .pt(px(4.))
                        .child(caption(L("What comes next", "Дальше")))
                        .child(next),
                )
            })
            .when(!marks.is_empty(), |d| {
                d.child(
                    div()
                        .pt(px(4.))
                        .child(caption(L("Reached", "Пройдено")))
                        .child(reached),
                )
            })
            .into_any_element()
    }

    /// The facts the top does not already say.
    fn panel_facts(
        &self,
        t: &Torrent,
        p: &Palette,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = unix_now();
        // What it has of how much, its share and the time left stand at the top of the panel.
        let mut items: Vec<AnyElement> = Vec::new();
        // qBittorrent's Availability: the copies the connected peers hold between them.
        // A download has them under its pieces.
        if let Some(a) = t.availability.filter(|_| !self.shows_pieces(t)) {
            items.push(
                row_with(
                    L("Availability", "Доступность"),
                    Some(Explain::new("pn-avail-fact", &[Term::Availability], p)),
                    super::super::peer_extra::copies_text(a),
                    p,
                )
                .into_any_element(),
            );
        }
        let swarm: AnyElement = match t.seeders {
            Some(s) => {
                let l = t.leechers.unwrap_or(0);
                let say = |n: u32, en: [&str; 2], ru: [&str; 3]| {
                    format!("{n} {}", crate::i18n::plural(u64::from(n), en, ru))
                };
                div()
                    .child(format!(
                        "{} · {}",
                        say(s, ["seeding", "seeding"], ["раздаёт", "раздают", "раздают"]),
                        say(
                            l,
                            ["downloading", "downloading"],
                            ["качает", "качают", "качают"]
                        ),
                    ))
                    .into_any_element()
            }
            None => div()
                .text_color(p.text_3)
                .child(L("the tracker doesn't say", "трекер не сообщает"))
                .into_any_element(),
        };
        let help = Explain::new("pn-swarm", &[Term::Seed, Term::Peer], p).note(L(
            "Here is everyone the tracker counts, not only those you are connected to.",
            "Здесь все, кого насчитал трекер, а не только те, с кем вы соединены.",
        ));
        items.push(row_with(L("Swarm", "В рое"), Some(help), swarm, p).into_any_element());
        if let Some(tr) = t
            .trackers
            .iter()
            .find(|x| x.error.is_none() && x.contacted)
            .or_else(|| t.trackers.first())
        {
            items.push(
                row(
                    L("Tracker", "Трекер"),
                    // What it said has a line of its own: beside the host it was cut.
                    div()
                        .col()
                        .child(tr.host.clone())
                        .child(div().text_color(p.text_3).child(tracker_sub(tr))),
                    p,
                )
                .into_any_element(),
            );
        }
        let bad = t.trackers.iter().filter(|x| x.error.is_some()).count();
        if bad > 0 && t.trackers.len() > 1 {
            let amber = p.amber;
            items.push(
                row(
                    "",
                    div()
                        .id("panel-bad-trackers")
                        .text_color(amber)
                        .cursor_pointer()
                        .key_stop()
                        .underline()
                        .child(Lf!("{bad} not answering. Show", "Не отвечают: {bad}. Показать"))
                        .on_click(
                            cx.listener(|this, _, _, cx| this.turn_to(DetailsTab::Trackers, cx)),
                        ),
                    p,
                )
                .into_any_element(),
            );
        }
        items.push(row(L("Added", "Добавлена"), added_words(t.added_unix, now), p).into_any_element());
        if let Some(at) = t.finished_unix.filter(|_| t.kind == Kind::Intake) {
            items.push(row(L("Downloaded", "Скачана"), ago(at, now), p).into_any_element());
        }
        if t.seeding_secs > 0 && (t.kind == Kind::Air || t.finished) {
            items.push(
                row(L("Seeding for", "Раздаётся"), duration(t.seeding_secs), p).into_any_element(),
            );
        }
        if t.kind == Kind::Intake {
            items.push(self.seed_to_row(t, p, cx));
        }
        sec(L("Torrent", "Раздача"), None, top, p).child(rows(items, p)).into_any_element()
    }

    /// The pieces it has, and what the connected peers have of them, in words; where some piece is
    /// rare, the bar that shows which.
    fn panel_pieces(&self, t: &Torrent, p: &Palette, top: f32) -> AnyElement {
        let help = Explain::new("pn-pieces", &[Term::Piece, Term::Availability], p);
        let copies = t.availability.filter(|_| t.peers_connected > 0);
        let said = copies.map(|c| {
            if c < 1. {
                Lf!(
                    "the peers together have {percent}",
                    "у пиров вместе {percent}",
                    percent = percent(f64::from(c)),
                )
            } else {
                let n = c.floor() as u64;
                let of = count(n, ["copy", "copies"], ["копия", "копии", "копий"]);
                Lf!("the peers have {of} of each", "у пиров {of} каждого")
            }
        });
        let rare = copies.is_some_and(|c| c < 2.);
        sec_with(L("Pieces", "Куски"), Some(help), None, top, p)
            .child(self.piece_map_of(t, said, p))
            .children(rare.then(|| self.availability_bar(p)).flatten())
            .into_any_element()
    }

    /// What a download on a full disk still needs against what is free there.
    fn room_wanted(&self, t: &Torrent, cx: &mut Context<Self>) -> Option<String> {
        if !crate::views::fixes::disk_full(t) {
            return None;
        }
        let free = self.model.update(cx, |m, cx| m.free_space_of(&t.folder, cx))?;
        let disk = crate::views::fixes::disk_of(&t.folder);
        let (free, need) = (bytes(free), bytes(t.selected_bytes.saturating_sub(t.progress_bytes)));
        Some(Lf!(
            "{free} is free on disk {disk}, and {need} is still to come.",
            "На диске {disk} свободно {free}, а скачать осталось {need}.",
        ))
    }
}
