//! How the log is drawn: the lines, the bar over them, the entries of the journal and the refused peers.

use super::*;

impl LogsView {
    /// The journal by the day, newest first; `empty` stands in for none. `tags`: each says whose
    /// it is (with Air on).
    pub(super) fn render_events(
        &mut self,
        days: &[Day],
        tags: bool,
        empty: Option<AnyElement>,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows = div()
            .id("events-box")
            .track_scroll(&self.events_scroll)
            .key_scroll(&self.events_scroll)
            .overflow_y_scroll()
            .py(px(6.))
            .text(12.5, 18.);
        if days.is_empty() {
            rows = rows.children(empty);
        }
        let today = crate::clock::local().date_naive();
        let (mut i, mut places, mut lit) = (0, 0, None);
        'all: for (d, day) in days.iter().enumerate() {
            rows = rows.child(
                div()
                    .px(px(12.))
                    .pt(px(if d == 0 { 4. } else { 14. }))
                    .pb(px(4.))
                    .text_size(theme::fs(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_2)
                    .child(logs_events::day_name(day.date, today)),
            );
            places += 1;
            for entry in &day.lines {
                if i == self.events_limit {
                    let more = btn(
                        "events-earlier",
                        Btn::Ghost,
                        Size::Sm,
                        None,
                        L("Show earlier", "Показать более ранние"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.events_limit += LOG_PAGE;
                        cx.notify();
                    }));
                    rows = rows.child(div().flex().justify_center().py(px(8.)).child(more));
                    break 'all;
                }
                let marked = self
                    .events_mark
                    .as_ref()
                    .is_some_and(|mark| entry.events.iter().any(|e| e == mark));
                if marked {
                    lit = Some(places);
                }
                rows = rows.child(self.entry(i, entry, marked, tags, p, cx));
                (i, places) = (i + 1, places + 1);
            }
        }
        if let Some(at) = lit
            && std::mem::take(&mut self.events_to)
        {
            self.events_scroll.scroll_to_item(at);
        }
        list_frame(rows, &self.events_scroll, window, p)
    }

    /// A line of the journal: when, what kind, whose and what. A press on its words shows the
    /// torrent; one that stands for several events unfolds them by the number of times.
    fn entry(
        &self,
        i: usize,
        entry: &Entry,
        lit: bool,
        tags: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let e = entry.newest();
        let (c, svg) = event_sign(e, p);
        let tab = match e.scope {
            Some(Kind::Air) => L("Air", "Эфир"),
            Some(Kind::Intake) => L("Downloads", "Загрузки"),
            None => "",
        };
        // Its tools show under the pointer over the row.
        let row = SharedString::from(format!("ev-row-{i}"));
        let (hover, name) = (p.raise, entry.name());
        let there = |hash: &str| self.model.read(cx).torrent(hash).is_some();
        let leads = entry.hash().filter(|h| there(h)).map(str::to_owned);
        let words = div()
            .id(("ev", i))
            .debug_selector(move || format!("ev-{i}"))
            .rest()
            .flex()
            .gap(px(6.))
            .rounded(theme::r(4.))
            .when_some(name.clone(), |d, n| {
                // A long name is cut: the whole of it on hover.
                d.child(
                    div()
                        .id(("ev-name", i))
                        .flex_shrink_0()
                        .max_w(px(280.))
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .when(n.chars().count() > 40, |d| d.tooltip(tip(n.clone())))
                        .child(n),
                )
            })
            .child(
                div()
                    .rest()
                    .text_color(if event_tone(e) == EventTone::Red { p.red } else { p.text_2 })
                    .child(event_text(e)),
            )
            .when_some(leads, |d, hash| {
                d.cursor_pointer()
                    .key_stop()
                    .on_click(cx.listener(move |this, _, _, cx| this.lead_to(&hash, cx)))
            });
        let key = entry.key();
        let open = self.unfolded.contains(&key);
        let times = entry.times().map(|text| {
            let (fg, bg) = (p.text, p.raise_3);
            div()
                .id(("ev-times", i))
                .debug_selector(move || format!("ev-times-{i}"))
                .flex_shrink_0()
                .h(theme::fs(18.))
                .px(px(6.))
                .rounded(theme::r(6.))
                .bg(p.raise_2)
                .row(3.)
                .text_size(theme::fs(11.5))
                .text_color(p.text_2)
                .whitespace_nowrap()
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(bg).text_color(fg))
                .child(text)
                .child(theme::svg_icon_inherit(
                    if open { "chevron-up" } else { "chevron-down" },
                    12.,
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.unfolded.remove(&key) {
                        this.unfolded.insert(key);
                    }
                    cx.notify();
                }))
        });
        let ids = entry.ids();
        let bin = super::super::clear_row(
            format!("events-clear-{i}"),
            row.clone(),
            self.model.clone(),
            move |m, cx| m.hide_events(ids.clone(), cx),
            p,
        );
        // Only what one torrent did: its name in the search box.
        let only = entry.hash().and(name).filter(|n| *n != self.q).map(|n| {
            super::super::icon_button(
                SharedString::from(format!("ev-only-{i}")),
                div().child(theme::svg_icon_inherit("funnel", 16.)),
                20.,
                24.,
                5.,
                p.text_3,
                p.text,
                p,
            )
            .debug_selector(move || format!("ev-only-{i}"))
            .my(px(-4.))
            .opacity(0.)
            .group_hover(row.clone(), |s| s.opacity(1.))
            .focus(|s| s.opacity(1.))
            .tooltip(tip(L("Only this torrent", "Только этот торрент")))
            .on_click(cx.listener(move |this, _, window, cx| this.search(&n, window, cx)))
        });
        // The words of all the rows begin at one place: past the time, the icon and whose it is.
        let time_w = em(12., 3.2);
        let line = div()
            .group(row)
            .flex()
            .items_start()
            .gap(px(10.))
            .px(px(12.))
            .py(px(3.))
            .when(lit, |d| d.debug_selector(|| "events-lit".to_owned()).bg(p.raise_2))
            .hover(move |s| s.bg(hover))
            .child(
                div()
                    .w(time_w)
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_features(theme::tnum())
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(clock(e.at_unix, false)),
            )
            // In the middle of the first line, whatever the text's size.
            .child(
                div()
                    .h(theme::fs(18.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(theme::svg_icon(svg, 16., c)),
            )
            .when(tags, |d| {
                d.child(div().w(em(12.5, 5.6)).flex_shrink_0().text_color(p.text_3).child(tab))
            })
            .child(words)
            .children(times)
            .children(only)
            .child(bin);
        let inset = px(12. + 10. + 16. + 10.) + time_w
            + if tags { em(12.5, 5.6) + px(10.) } else { px(0.) };
        div().col().child(line).when(open, |d| {
            d.child(self.unfold(i, entry, p, cx).pl(inset).pr(px(12.)).pb(px(4.)))
        })
    }

    /// Each event of a line that stands for several: the times alone, or, of several torrents,
    /// whose each was.
    fn unfold(&self, i: usize, entry: &Entry, p: &Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        const MOST: usize = 60;
        let several = entry.hash().is_none() && entry.newest().name.is_some();
        let more = entry.events.len().saturating_sub(MOST);
        let list = div()
            .flex()
            .text(12., 18.)
            .text_color(p.text_2)
            .font_features(theme::tnum());
        let rest = (more > 0).then(|| {
            div().text_color(p.text_3).child(Lf!("and {more} more", "и ещё {more}"))
        });
        if !several {
            let times = entry.events.iter().take(MOST).map(|e| div().child(clock(e.at_unix, false)));
            return list.flex_wrap().gap_x(px(12.)).children(times).children(rest);
        }
        let hover = p.text;
        let m = self.model.read(cx);
        let rows: Vec<_> = entry
            .events
            .iter()
            .take(MOST)
            .enumerate()
            .map(|(j, e)| {
                let hash = e.info_hash.clone().filter(|h| m.torrent(h).is_some());
                div()
                    .id(SharedString::from(format!("ev-{i}-{j}")))
                    .debug_selector(move || format!("ev-{i}-{j}"))
                    .flex()
                    .gap(px(10.))
                    .child(div().text_color(p.text_3).child(clock(e.at_unix, false)))
                    .child(div().min_w_0().truncate().child(e.name.clone().unwrap_or_default()))
                    .when_some(hash, |d, hash| {
                        d.cursor_pointer()
                            .key_stop()
                            .hover(move |s| s.text_color(hover))
                            .on_click(cx.listener(move |this, _, _, cx| this.lead_to(&hash, cx)))
                    })
            })
            .collect();
        list.flex_col().children(rows).children(rest)
    }

    /// Closes the journal on a torrent of it.
    fn lead_to(&mut self, hash: &str, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.open_logs(false, cx);
            m.show_torrent(hash, cx);
        });
    }
}

impl LogsView {
    /// The Peers page: time, address and why, oldest first.
    pub(super) fn render_peers(
        &self,
        shown: &[super::super::logs_peers::Banned],
        none_at_all: bool,
        window: &Window,
        p: &Palette,
    ) -> AnyElement {
        let mut rows = div()
            .id("peers-box")
            .track_scroll(&self.events_scroll)
            .key_scroll(&self.events_scroll)
            .overflow_y_scroll()
            .py(px(6.))
            .font_family(theme::font_mono())
            .text(12., 18.);
        if shown.is_empty() {
            rows = rows.child(if none_at_all {
                empty_note(
                    L("No blocked peers yet", "Заблокированных пока нет"),
                    L(
                        "Addresses banned in Settings → Privacy show up here when the engine turns them away.",
                        "Здесь появятся адреса, запрещённые в настройках, раздел «Приватность», когда движок им откажет.",
                    ),
                    None,
                    p,
                )
            } else {
                empty_note(
                    L("No peers match", "Ничего не подходит"),
                    L("Try another word.", "Попробуйте другое слово."),
                    None,
                    p,
                )
            });
        }
        let hover = p.raise;
        for (i, b) in shown.iter().enumerate() {
            rows = rows.child(
                div()
                    .id(("pr", i))
                    .flex()
                    .gap(px(10.))
                    .px(px(12.))
                    .py(px(1.))
                    .hover(move |s| s.bg(hover))
                    .child(
                        div()
                            .w(em(12., 5.4))
                            .flex_shrink_0()
                            .text_color(p.text_3)
                            .child(time(b.at_ms)),
                    )
                    .child(
                        div()
                            .w(em(12., 21.7))
                            .flex_shrink_0()
                            .truncate()
                            .text_color(p.red)
                            .child(b.ip.clone()),
                    )
                    .child(
                        div()
                            .rest()
                            .text_color(p.text_2)
                            .child(b.why.clone()),
                    ),
            );
        }
        list_frame(rows, &self.events_scroll, window, p)
    }

    /// The lines of the log, the newest at the foot.
    pub(super) fn log_rows(&self, shown: &[&LogLine], total: usize, p: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let n = shown.len();
        let mut rows = div()
            .id("logs-box")
            .track_scroll(&self.scroll)
            .key_scroll(&self.scroll)
            .overflow_y_scroll()
            .py(px(6.))
            .font_family(theme::font_mono())
            .text(12., 18.);
        if shown.is_empty() {
            let note = if total == 0 {
                empty_note(
                    L("Nothing logged yet", "Пока ничего нет"),
                    L(
                        "Engine messages show up here as they come. How much is written is set in Settings → Advanced.",
                        "Сообщения движка появляются здесь по ходу работы. Сколько писать, задаётся в настройках, раздел «Дополнительно».",
                    ),
                    Some(
                        btn(
                            "logs-settings",
                            Btn::Ghost,
                            Size::Sm,
                            None,
                            L("Log settings", "Настройки журнала"),
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| {
                                m.open_logs(false, cx);
                                m.open_settings(true, Some(SettingsSection::Advanced), cx);
                            });
                        }))
                        .into_any_element(),
                    ),
                    p,
                )
            } else {
                empty_note(
                    L("No messages match", "Ничего не подходит"),
                    L(
                        "Try a wider level or another word.",
                        "Попробуйте уровень пошире или другое слово.",
                    ),
                    Some(
                        btn(
                            "logs-all",
                            Btn::Ghost,
                            Size::Sm,
                            None,
                            L("Show everything", "Показать всё"),
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.show_all(window, cx)))
                        .into_any_element(),
                    ),
                    p,
                )
            };
            rows = rows.child(note);
        }
        let hover = p.raise;
        // The newest `limit` lines; the earlier ones wait behind a button at the top.
        let skip = if self.events {
            n
        } else {
            n.saturating_sub(self.limit)
        };
        if skip > 0 && !self.events {
            let more = skip.min(LOG_PAGE);
            let label = Lf!("Show {more} earlier · {skip} hidden", "Показать ещё {more} · скрыто {skip}");
            rows = rows.child(div().flex().justify_center().py(px(4.)).child(
                btn("logs-earlier", Btn::Ghost, Size::Sm, None, label, false, p).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.limit += LOG_PAGE;
                        this.at_bottom = false;
                        cx.notify();
                    }),
                ),
            ));
        }
        for (i, l) in shown.iter().enumerate().skip(skip) {
            let lc = level_color(l.level, p);
            let xc = if l.level == LogLevel::Error {
                p.red
            } else {
                p.text
            };
            rows = rows.child(
                div()
                    .id(("lg", i))
                    .flex()
                    .gap(px(10.))
                    .px(px(12.))
                    .py(px(1.))
                    .hover(move |s| s.bg(hover))
                    .child(
                        div()
                            .w(em(12., 5.4))
                            .flex_shrink_0()
                            .text_color(p.text_3)
                            .child(time(l.at_ms)),
                    )
                    .child(
                        div()
                            .w(em(12., 6.))
                            .flex_shrink_0()
                            .text_color(lc)
                            .child(level_name(l.level)),
                    )
                    .child(
                        div()
                            .id(("lg-target", i))
                            .w(em(12., 17.5))
                            .flex_shrink_0()
                            .truncate()
                            .text_color(p.text_3)
                            // 210 px holds about 28 characters of the mono face.
                            .when(l.target.chars().count() > 28, |d| {
                                d.tooltip(tip(l.target.clone()))
                            })
                            .child(l.target.clone()),
                    )
                    .child(
                        div()
                            .rest()
                            .text_color(xc)
                            .child(l.text.clone()),
                    ),
            );
        }
        rows
    }

    /// What stands over the list: the levels or the sorts, the pages, the search and the pause.
    /// `refused`: there is a page of peers that were turned away.
    pub(super) fn bar(
        &self,
        query: &Entity<InputState>,
        refused: bool,
        p: &Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let (events, peers) = (self.events, self.peers);
        // The level buttons and the pause belong to the log itself.
        let log_page = !events && !peers;
        let focused = query.focus_handle(cx).contains_focused(window, cx);
        let paused = self.frozen.is_some();
        let segs: [(&'static str, &'static str); 4] = [
            ("lv-0", L("Errors", "Ошибки")),
            ("lv-1", L("+ warnings", "+ внимание")),
            ("lv-2", L("+ info", "+ инфо")),
            ("lv-3", L("All", "Всё")),
        ];
        let seg_frame = || {
            div()
                .flex()
                .flex_shrink_0()
                .gap(px(2.))
                .p(px(3.))
                .rounded(theme::r(8.))
                .bg(p.raise_2)
        };
        let mut seg_box = seg_frame();
        for ((id, label), min) in segs.into_iter().zip(SEG_MIN) {
            seg_box = seg_box.child(seg(id, label, self.min == min, p).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.min = min;
                    cx.notify();
                },
            )));
        }
        let mut sorts = seg_frame();
        for (id, sort) in ["es-all", "es-in", "es-out", "es-bad"].into_iter().zip(Sort::ALL) {
            let one = seg(id, sort.label(), self.sort == sort, p).debug_selector(move || id.into());
            sorts = sorts.child(one.on_click(cx.listener(move |this, _, _, cx| {
                this.sort = sort;
                this.events_limit = LOG_PAGE;
                this.events_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
                cx.notify();
            })));
        }
        let mut pages = seg_frame();
        for (id, label, on) in [
            ("pg-events", L("Events", "События"), events),
            ("pg-log", L("Technical", "Технический"), log_page),
            ("pg-peers", L("Blocked", "Заблокированные"), peers),
        ] {
            // Who bans nobody never sees the page of the refused.
            if id == "pg-peers" && !refused {
                continue;
            }
            let page = seg(id, label, on, p).debug_selector(move || id.into());
            pages = pages.child(page.on_click(cx.listener(
                move |this, _, _, cx| {
                    let (events, peers) = (id == "pg-events", id == "pg-peers");
                    if (events, peers) != (this.events, this.peers) {
                        // Events and Peers share a scroll: each page starts at its top.
                        this.events_scroll
                            .set_offset(gpui_kit::point(px(0.), px(0.)));
                    }
                    this.events = events;
                    this.peers = peers;
                    cx.notify();
                },
            )));
        }
        // Too narrow for one line (a small window, Russian, bigger text): the search and the
        // pause move to a second line instead of running out of the card.
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .gap_y(px(8.))
            .mb(px(10.))
            .child(pages)
            .when(events, |d| d.child(sorts))
            .when(log_page, |d| d.child(seg_box))
            .child(
                // `.search`
                div()
                    .id("logs-search")
                    .flex_shrink_0()
                    .w(px(170.))
                    .h(px(30.))
                    .rounded(theme::r(6.))
                    .bg(p.raise_2)
                    .border_1()
                    .border_color(if focused {
                        p.text_3
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .pl(px(10.))
                    .pr(px(4.))
                    .row(6.)
                    .text_color(p.text_3)
                    .child(glyph_el(glyph::SEARCH, 12.))
                    .child(
                        div()
                            .rest()
                            .text_size(theme::fs(13.))
                            .text_color(p.text)
                            .child(
                                Input::new(query)
                                    .appearance(false)
                                    .bordered(false)
                                    .h(px(26.))
                                    .px_0()
                                    .text_size(theme::fs(13.)),
                            ),
                    ),
            )
            .child(div().flex_1())
            .when(log_page, |d| {
                d.child(
                    btn(
                        "logs-pause",
                        Btn::Ghost,
                        Size::Sm,
                        Some(if paused { glyph::PLAY } else { glyph::PAUSE }),
                        if paused {
                            L("Resume", "Продолжить")
                        } else {
                            L("Pause stream", "Остановить поток")
                        },
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.frozen = match this.frozen.take() {
                            Some(_) => None,
                            None => Some(this.model.read(cx).log_lines.clone()),
                        };
                        cx.notify();
                    })),
                )
            })
    }
}
