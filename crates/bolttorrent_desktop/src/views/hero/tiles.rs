//! The small tiles: upload and queue for downloads, adapter and copies for Air, and today for both. Each
//! reads its numbers first (`of`), so that its figures can borrow the app when it is drawn.

use super::*;

/// What every tile of one drawing shares.
pub(super) struct Kit {
    pub(super) p: Palette,
    /// How wide a small tile is; without the speed tile (`stretch`) they share its room.
    pub(super) small: f32,
    pub(super) stretch: bool,
    /// The ghost of a column nothing moved in.
    pub(super) off: Hsla,
}

impl Kit {
    fn small_tile(&self) -> Div {
        let d = tile(&self.p);
        let d = if self.stretch { d.flex_1().min_w(px(TILE_W)) } else { d.w(px(self.small)) };
        d.flex_shrink_0()
    }
}

/// What Intake uploads, in all, and over the time of the big chart.
pub(super) struct Upload {
    bps: u64,
    seeding: usize,
    sum: u64,
    cols: Vec<Option<f64>>,
    span: ChartSpan,
}

impl Upload {
    pub(super) fn of(m: &AppModel, small: f32, pitch: f32, end: u64) -> Self {
        // The upload tile sums what the list shows: in the one list, both networks.
        let all = m.list_torrents();
        let span = m.chart_span();
        let history = m.history_of(span);
        let total = Axis::new(span, end, 1.).total;
        // As many columns as fit a small tile.
        let up: &[u64] = history.map_or(&[], |h| &h.up);
        let secs: &[u32] = history.map_or(&[], |h| &h.secs);
        Upload {
            bps: all.iter().map(|t| t.up_bps).sum(),
            seeding: all.iter().filter(|t| t.state == StateName::Seeding).count(),
            sum: up.iter().sum(),
            cols: columns(up, secs, total, ((small_room(small) / pitch) as usize).max(8)),
            span,
        }
    }

    pub(super) fn tile(self, kit: &Kit, window: &mut Window, cx: &mut Context<HeroView>) -> AnyElement {
        let p = kit.p;
        let Upload { bps, seeding, sum, cols, span } = self;
        let (up_num, up_unit) = parts_of(bps);
        let up_led = figure(
            "hero-up",
            &up_num,
            small_size(),
            if bps > 0 { p.text } else { p.faint },
            window,
            cx,
        );
        kit.small_tile()
            .child(tile_head(
                L("Upload", "Отдача"),
                Some((
                    Lf!(
                        "{seeding} seeding",
                        "{ru_word} {seeding}",
                        ru_word = plural(seeding as u64, ["", ""], ["раздаётся", "раздаются", "раздаются"]),
                    ),
                    false,
                )),
                false,
                &p,
            ))
            .child(readout(up_led, up_unit, small_size(), &p))
            .child({
                let sum = bytes(sum);
                let hint = Lf!(
                    "{period}: {sum} sent",
                    "{period}: отдано {sum}",
                    period = span_short(span),
                );
                let peak = cols.iter().flatten().fold(64. * 1024., |a: f64, &b| a.max(b));
                div()
                    .id("hero-up-chart")
                    .mt_auto()
                    .tooltip(tip(hint))
                    .child(glance::flow(cols, peak, p.text, kit.off).w_full().h(px(bars_h())))
            })
            .into_any_element()
    }
}

/// The queue: when it is done, how far it is, and what the computer does then.
pub(super) struct QueueNow {
    queue: Queue,
    at_once: u32,
    after: AfterDone,
}

impl QueueNow {
    pub(super) fn of(m: &AppModel) -> Self {
        QueueNow {
            queue: Queue::of(m.torrents_of(Kind::Intake)),
            at_once: m.snap.as_deref().map_or(3, |s| s.settings.max_active_downloads),
            after: m.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done),
        }
    }

    /// `hints`: no menu is open that a hint would cover.
    pub(super) fn tile(
        self,
        kit: &Kit,
        hints: bool,
        window: &mut Window,
        cx: &mut Context<HeroView>,
    ) -> AnyElement {
        let (p, small) = (kit.p, kit.small);
        let QueueNow { queue, at_once, after } = self;
        // Big text or a narrow font: the unit keeps its first word rather than running
        // into the tile's edge. Without a time there is a word in the figure's place.
        let left = match queue.left() {
            Some((num, [unit, short])) => {
                let fits = readout_width(window, &num, unit) <= small_room(small);
                let led = figure("hero-eta", &num, small_size(), p.text, window, cx);
                readout(led, if fits { unit } else { short }, small_size(), &p)
            }
            None => div()
                .h(theme::fs(small_size()))
                .flex()
                .items_center()
                .whitespace_nowrap()
                .text(15., 18.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_2)
                .child(queue.word()),
        };
        let [caption, short] = queue.captions(at_once);
        let words = [caption.as_str(), short.as_str()];
        let caption = first_that_fits(window, &words, 11.5, FontWeight::NORMAL, small_room(small));
        let armed = after != AfterDone::Nothing;
        kit.small_tile()
            .child(tile_head(
                L("Queue", "Очередь"),
                Some((caption.to_owned(), false)),
                false,
                &p,
            ))
            .child(left)
            .child(div().mt_auto())
            .children(queue.progress().map(|(share, hint)| {
                div()
                    .id("hero-queue-bar")
                    .py(px(1.))
                    .tooltip(tip(hint))
                    .child(meters::meter(share, 6., p.text, p.piece_miss).w_full())
            }))
            .child(
                // Quiet while nothing is to happen, in full ink once something is.
                div()
                    .row(3.)
                    .text_size(theme::fs(11.5))
                    .whitespace_nowrap()
                    .text_color(if armed { p.text } else { p.text_2 })
                    .when(armed, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(after_label(after))
                    .child(theme::svg_icon_inherit("chevron-down", 12.))
                    .named("hero-after")
                    .cursor_pointer()
                    .key_stop()
                    .hover(|s| s.text_color(p.text))
                    .active(|s| s.text_color(p.text).opacity(0.7))
                    // The hint would cover the menu it opens.
                    .when(hints, |d| {
                        d.tooltip(tip(L(
                            "What happens when the queue is done",
                            "Что сделать, когда очередь скачается",
                        )))
                    })
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        this.after_menu(ev.position(), after, window, cx);
                    })),
            )
            .into_any_element()
    }
}

/// What the adapter tile says.
pub(super) struct AdapterInfo {
    sub: String,
    /// `Some(true)` up, `Some(false)` gone, `None` still checking.
    up: Option<bool>,
    status: String,
    note: Option<String>,
    /// The note in a few words, for a tile with one line for it.
    brief: Option<String>,
    warn: bool,
    incoming: u64,
    /// The adapter is gone: the foot is the way to choose another (Settings → Network).
    pick: bool,
}

impl AdapterInfo {
    pub(super) fn of(m: &AppModel) -> Self {
        let snap = m.snap.as_deref();
        let list = m.torrents_of(Kind::Air);
        let now = now_unix();
        let adapter_name = m
            .adapter_name()
            .unwrap_or_else(|| L("Adapter", "Адаптер").to_owned());
        match snap.map(|s| (&s.link, &s.air_reach)) {
            Some((
                Link::Up {
                    adapter, address, ..
                },
                reach,
            )) => {
                let back = m
                    .events
                    .iter()
                    .filter(|e| e.kind == EventKind::AdapterBack)
                    .max_by_key(|e| e.at_unix);
                let loss = back.and_then(|b| {
                    m.events
                        .iter()
                        .filter(|e| {
                            e.kind == EventKind::AdapterLost && e.at_unix <= b.at_unix
                        })
                        .max_by_key(|e| e.at_unix)
                        .map(|l| (l.at_unix, b.at_unix))
                });
                let unreachable = reach.incoming == 0
                    && reach
                        .up_since_unix
                        .is_some_and(|t| now.saturating_sub(t) > 600)
                    && list.iter().any(|t| t.state == StateName::Seeding);
                let mut brief = None;
                let note = if unreachable {
                    brief = Some(L("Nobody came in ›", "Входящих нет ›").to_owned());
                    Some(
                        L(
                            "No peer has connected in yet. Why?",
                            "Ни один пир ещё не подключился. Почему?",
                        )
                        .to_owned(),
                    )
                } else if let Some((lost_at, back_at)) = loss {
                    let lasted = duration(back_at.saturating_sub(lost_at).max(1));
                    brief = Some(Lf!("Lost for {lasted}", "Пропадал на {lasted}"));
                    // The clock for today, the date for an older day.
                    let at = since(lost_at, now);
                    let today = at == clock(lost_at, false);
                    Some(match today {
                        true => Lf!(
                            "Lost for {lasted} at {at}, back by itself",
                            "Пропадал на {lasted} в\u{a0}{at}, вернулся сам",
                        ),
                        false => Lf!(
                            "Lost for {lasted} on {at}, back by itself",
                            "Пропадал на {lasted} {at}, вернулся сам",
                        ),
                    })
                } else {
                    reach.up_since_unix.map(|t| {
                        Lf!("Steady since {when}", "Без сбоев с {when}", when = since(t, now))
                    })
                };
                AdapterInfo {
                    sub: format!("{} · {address}", adapter.to_uppercase()),
                    up: Some(true),
                    status: L("Up · kill switch on", "Работает · с защитой")
                        .to_owned(),
                    note,
                    brief,
                    warn: unreachable,
                    incoming: reach.incoming,
                    pick: false,
                }
            }
            // A first start without an adapter: nothing went, so nothing comes back.
            Some((Link::Waiting { .. }, reach)) if m.needs_adapter() => AdapterInfo {
                sub: "VPN".to_owned(),
                up: Some(false),
                status: L("No adapter chosen", "Адаптер не выбран").to_owned(),
                // The bar over the list says what it is for.
                note: None,
                brief: None,
                warn: false,
                incoming: reach.incoming,
                pick: true,
            },
            Some((Link::Waiting { .. }, reach)) => {
                // A loss it has not come back from (`health::losses`), not just the
                // last one in the journal.
                let gone = snap
                    .and_then(|s| crate::health::losses(&m.events, s).pop())
                    .filter(|l| l.gone)
                    .map(|l| duration(now.saturating_sub(l.at)));
                AdapterInfo {
                    sub: Lf!("{name} · NOT FOUND", "{name} · НЕ НАЙДЕН", name = adapter_name.to_uppercase()),
                    up: Some(false),
                    status: L("No adapter · Air stopped", "Адаптера нет · Эфир стоит")
                        .to_owned(),
                    brief: gone.as_ref().map(|a| Lf!("Gone for {a}", "Нет уже {a}")),
                    // Two lines at the most: the tile's footer stays on the row's line.
                    note: Some(match gone {
                        Some(a) => Lf!(
                            "Gone for {a}; resumes when it is back",
                            "Нет уже {a}. Вернётся\u{a0}— продолжим",
                        ),
                        None => Lf!(
                            "Resumes when it is back",
                            "Вернётся\u{a0}— продолжим",
                        ),
                    }),
                    warn: false,
                    incoming: reach.incoming,
                    // If it does not come back by itself: where to choose another.
                    pick: true,
                }
            }
            _ => AdapterInfo {
                sub: adapter_name.to_uppercase(),
                up: None,
                status: L("Checking…", "Проверка…").to_owned(),
                note: None,
                brief: None,
                warn: false,
                incoming: 0,
                pick: false,
            },
        }
    }

    /// `unset`: no adapter was ever chosen, and there is nothing to tell of its health.
    pub(super) fn tile(
        self,
        kit: &Kit,
        unset: bool,
        window: &mut Window,
        cx: &mut Context<HeroView>,
    ) -> AnyElement {
        let (p, small, adapter) = (kit.p, kit.small, self);
        let dot_c = match adapter.up {
            Some(true) => p.k,
            Some(false) => p.red,
            None => p.text_3,
        };
        let warn = adapter.warn;
        // The status on one line when it fits; else it breaks where its «·» is, each part
        // on a line of its own, never a word left alone on the second.
        let status_room = small_room(small) - 6. - 7.;
        let status_lines: Vec<String> = if text_width(
            window,
            &adapter.status,
            theme::fs(12.),
            FontWeight::SEMIBOLD,
        ) <= status_room
        {
            vec![adapter.status.clone()]
        } else {
            adapter.status.split(" · ").map(str::to_owned).collect()
        };
        // Tighter than the other tiles: a lost adapter needs two lines of status and two
        // of note. Bigger text leaves the note fewer lines (the tile does not grow): what
        // it may take is the tile's height less its padding and hairline, the head, the
        // status, the foot and the gaps (GPUI's line height is 1.618 where none is set).
        let s = theme::fs(16.).as_f32() / 16.;
        let used = 2. * 12. + 2. + 3. * 4. + 2. + 1.
            + s * ((12.5 + 10.5) * 1.618 + status_lines.len() as f32 * 15. + 11. * 1.618);
        let fit = ((h() - used) / (13.5 * s)).floor().clamp(0., 2.) as usize;
        // A warning keeps a line (it says why to press the tile); the foot gives way.
        let squeezed = warn && fit == 0 && adapter.note.is_some();
        let note_lines = if squeezed { 1 } else { fit };
        // One line rarely has the room for a sentence: it says the same in a few words, and
        // the tooltip has it whole.
        let fits = adapter.note.as_ref().is_none_or(|n| {
            figures_width(window, n, theme::fs(11.), FontWeight::NORMAL) <= small_room(small)
        });
        let brief = adapter.brief.clone().filter(|_| note_lines == 1 && !fits);
        // A note with no room at all is the status's tooltip.
        let note_tip = adapter.note.clone().filter(|_| note_lines == 0);
        kit.small_tile()
            .named("hero-adapter")
            .gap(px(4.))
            // The whole tile asks «why»: it opens «Здоровье Эфира».
            .when(!unset, |d| {
                d.cursor_pointer()
                    .key_stop()
                    .hover(|s| s.border_color(p.line_2))
                    .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                        // Its title drags the tile: where it is let go is no click.
                        if !dragged(e) {
                            this.model.update(cx, |m, cx| m.open_health(true, cx));
                        }
                    }))
            })
            .child(tile_head(
                L("Adapter", "Адаптер"),
                Some((adapter.sub, true)),
                false,
                &p,
            ))
            .child(
                div()
                    .id("hero-adapter-status")
                    .when_some(note_tip, |d, n| d.tooltip(tip(n)))
                    .mt(px(2.))
                    .flex()
                    .items_start()
                    .gap(px(7.))
                    .child(
                        div().h(px(15.)).flex().items_center().child(
                            motion::status_dot(6., dot_c, adapter.up == Some(true)),
                        ),
                    )
                    .child(
                        div()
                            .rest()
                            .text(12., 15.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if adapter.up == Some(false) {
                                p.red
                            } else {
                                p.text
                            })
                            .children(status_lines.into_iter().map(|l| div().child(l))),
                    ),
            )
            .children(adapter.note.filter(|_| note_lines > 0).map(|n| {
                // Cut with "…" to its lines; the tooltip has it whole.
                div()
                    .id("hero-adapter-note")
                    .text(11., 13.5)
                    .line_clamp(note_lines)
                    .text_ellipsis()
                    .tooltip(tip(n.clone()))
                    .text_color(if warn { p.amber } else { p.text_2 })
                    // «Почему?»: the tile's own click answers it.
                    .when(warn, |d| d.underline())
                    .child(brief.unwrap_or(n))
            }))
            .when(!squeezed && !adapter.pick, |d| {
                d.child(tile_foot(
                    L("reached by", "входящих"),
                    adapter.incoming.to_string(),
                    false,
                    &p,
                ))
            })
            // No one comes in without an adapter: the foot leads to where another
            // one is chosen, the first row of Settings → Network.
            .when(adapter.pick, |d| {
                d.child(
                    div()
                        .id("hero-adapter-pick")
                        .mt_auto()
                        .text_size(theme::fs(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .key_stop()
                        .hover(|s| s.underline())
                        .tooltip(tip(L(
                            "Settings → Network → Adapter",
                            "Настройки → Сеть → Адаптер",
                        )))
                        .child(L("Choose the adapter ›", "Выбрать адаптер ›"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.model.update(cx, |m, cx| m.pick_adapter(cx));
                        })),
                )
            })
            .into_any_element()
    }
}

/// What Air's torrents gave away in all: the bytes given and the bytes of all of them; None without any.
pub(super) struct Copies(Option<(u64, u64)>);

impl Copies {
    pub(super) fn of(m: &AppModel) -> Self {
        let list = m.torrents_of(Kind::Air);
        let size: u64 = list.iter().map(|t| t.total_bytes).sum();
        let sent: u64 = list.iter().map(|t| t.uploaded_bytes).sum();
        Copies((size > 0).then_some((sent, size)))
    }

    pub(super) fn tile(self, kit: &Kit, window: &mut Window, cx: &mut Context<HeroView>) -> AnyElement {
        let (p, copies) = (kit.p, self.0);
        let given = copies.map(|(sent, size)| sent as f64 / size as f64);
        let (copies_num, copies_unit) = match given {
            Some(c) => split_sign(&crate::format::ratio(c)),
            None => ("—".to_owned(), String::new()),
        };
        let copies_led = figure(
            "hero-copies",
            &copies_num,
            small_size(),
            if copies.is_some() { p.text } else { p.faint },
            window,
            cx,
        );
        // The road of copies, for all the torrents together: to the next milestone.
        let road = copies.zip(given).and_then(|((sent, size), c)| {
            let at = Place::of(c);
            let m = at.next?;
            let left = crate::format::bytes(left_to(m, size, sent));
            let to = Lf!("to {ratio}", "до {ratio}", ratio = mile(m));
            let left = Lf!("{left} more", "ещё {left}");
            Some(
                div()
                    .mt_auto()
                    .col()
                    .gap(px(8.))
                    .child(meters::road(&at, 8., 6., &p).w_full())
                    .child(tile_foot(&to, left, false, &p)),
            )
        });
        kit.small_tile()
            .child(tile_head(
                L("Copies", "Копии"),
                Some((L("given away in all", "отдано всего").to_owned(), false)),
                false,
                &p,
            ))
            .child(readout(copies_led, copies_unit, small_size(), &p))
            .children(road)
            .into_any_element()
    }
}

/// What came in (or what Air sent) since midnight, over the last seven days.
pub(super) struct Today {
    today: u64,
    week: Vec<(chrono::NaiveDate, u64)>,
    air: bool,
}

impl Today {
    pub(super) fn of(m: &AppModel) -> Self {
        let air = m.mode == Kind::Air;
        let day = m.daily.iter().find(|d| d.date == today_key());
        Today {
            today: day.map_or(0, |d| if air { d.air_up() } else { d.down }),
            week: glance::week(&m.daily, crate::clock::local().date_naive(), air),
            air,
        }
    }

    pub(super) fn tile(self, kit: &Kit, window: &mut Window, cx: &mut Context<HeroView>) -> AnyElement {
        let (p, small) = (kit.p, kit.small);
        let Today { today, week, air } = self;
        let (today_num, today_unit) = split_unit(bytes(today));
        let ink = if today > 0 { p.text } else { p.faint };
        let today_led = figure("hero-today", &today_num, small_size(), ink, window, cx);
        let sent = if air {
            L("sent since midnight", "отдано с полуночи")
        } else {
            L("received since midnight", "скачано с полуночи")
        };
        let short = L("since midnight", "с полуночи");
        let sent = first_that_fits(window, &[sent, short], 11.5, FontWeight::NORMAL, small_room(small));
        kit.small_tile()
            .child(tile_head(
                L("Today", "Сегодня"),
                Some((sent.to_owned(), false)),
                false,
                &p,
            ))
            .child(readout(today_led, today_unit, small_size(), &p))
            .child(
                // As high as the columns of the tiles beside it.
                div()
                    .named("hero-days")
                    .mt_auto()
                    .h(px(bars_h()))
                    .rounded(theme::r(4.))
                    .cursor_pointer()
                    .key_stop()
                    .child(glance::week_columns(&week, kit.off, &p))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.open_stats(cx));
                    })),
            )
            .into_any_element()
    }
}
