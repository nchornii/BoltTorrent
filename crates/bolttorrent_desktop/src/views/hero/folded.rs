//! The tiles folded to one line: in a low window by themselves, with Ctrl+H by hand. The user's
//! tiles in his order, each with its one answer; the chart takes the room that is left.

use super::*;
use crate::theme::Words as _;

/// The figures of the line, their units, and the air between its parts.
const FIGURE: f32 = 18.;
const UNIT: f32 = 12.;
const GAP: f32 = 22.;
const PAD: f32 = 14.;
/// The chart at its narrowest and its widest.
const CHART: (f32, f32) = (56., 280.);
const BUTTON: f32 = 28.;
/// The switch between downloads and Air.
const SWITCH: f32 = 24. * 2. + 2. + 4. + 2.;

/// A part of the line and how wide it is.
struct Part {
    tile: Tile,
    w: f32,
    el: AnyElement,
}

/// How many of `widths` fit in `room`, the last ones giving way first; the first stays.
fn that_fit(widths: &[f32], room: f32) -> usize {
    let need = |n: usize| widths[..n].iter().sum::<f32>() + GAP * n.saturating_sub(1) as f32;
    (1..=widths.len()).rev().find(|&n| need(n) <= room).unwrap_or(1)
}

fn figure_w(window: &Window, num: &str, unit: &str) -> f32 {
    let gap = if unit.is_empty() { 0. } else { (FIGURE * 0.13).round().max(3.) };
    figures_width(window, num, theme::fs(FIGURE), FontWeight::SEMIBOLD)
        + gap
        + text_width(window, unit, theme::fs(UNIT), FontWeight::MEDIUM)
        + 2.
}

fn words(text: impl Into<SharedString>, color: Hsla) -> Div {
    div().flex_shrink_0().whitespace_nowrap().text_size(theme::fs(UNIT)).text_color(color).child(text.into())
}

impl HeroView {
    pub(super) fn folded(
        &mut self,
        menu_v: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let mode = m.mode;
        let snap = m.snap.clone();
        let snap = snap.as_deref();
        let order = m.prefs.layout.tablo.tiles_of(mode);
        let switch = m.merged() && m.air_on();
        let unset = m.needs_adapter();
        let main = snap.map_or(0, |s| speed_now(s, mode));
        let up: u64 = m.list_torrents().iter().map(|t| t.up_bps).sum();
        let list = m.torrents_of(mode);
        let queue = Queue::of(list.iter().copied());
        let copies = list.iter().fold((0u64, 0u64), |(a, b), t| (a + t.uploaded_bytes, b + t.total_bytes));
        let day = m.daily.iter().find(|d| d.date == today_key());
        let today = day.map_or(0, |d| if mode == Kind::Air { d.air_up() } else { d.down });
        let after = m.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done);
        let mut with_chart = order.contains(&Tile::Speed);

        let speed_part = |icon: &'static str, bps: u64, window: &mut Window, cx: &mut Context<Self>| {
            let (num, unit) = parts_of(bps);
            let w = 16. + 5. + figure_w(window, &num, &unit);
            let ink = if bps > 0 { p.text } else { p.faint };
            let led = figure(icon, &num, FIGURE, ink, window, cx);
            let el = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(5.))
                .child(theme::svg_icon(icon, 16., p.text_3))
                .child(with_unit(led, FIGURE, unit, UNIT, p.text_2));
            (w, el)
        };
        let named = |name: &'static str, num: String, unit: String, window: &mut Window, cx: &mut Context<Self>| {
            let w = text_width(window, name, theme::fs(UNIT), FontWeight::NORMAL) + 7. + figure_w(window, &num, &unit);
            let led = figure(name, &num, FIGURE, p.text, window, cx);
            let el = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(7.))
                .child(words(name, p.text_3))
                .child(with_unit(led, FIGURE, unit, UNIT, p.text_2));
            (w, el)
        };

        let mut parts: Vec<Part> = Vec::new();
        for &tile in &order {
            let (w, el) = match tile {
                Tile::Speed => {
                    let icon = if mode == Kind::Air { "arrow-up" } else { "arrow-down" };
                    let hint = if mode == Kind::Air {
                        L("Air's upload now", "Отдача Эфира сейчас")
                    } else {
                        L("Download now", "Приём сейчас")
                    };
                    let (w, el) = speed_part(icon, main, window, cx);
                    (w, el.id("hero-line-speed").tooltip(tip(hint)).into_any_element())
                }
                Tile::Upload => {
                    let (w, el) = speed_part("arrow-up", up, window, cx);
                    let hint = L("Upload now", "Отдача сейчас");
                    (w, el.id("hero-line-up").tooltip(tip(hint)).into_any_element())
                }
                Tile::Queue => self.queue_part(&queue, after, &p, window, cx),
                Tile::Today => {
                    let (num, unit) = split_unit(bytes(today));
                    let (w, el) = named(L("Today", "Сегодня"), num, unit, window, cx);
                    let hint = L(
                        "Since midnight. Click for the statistics",
                        "С полуночи. Щёлкните, чтобы открыть статистику",
                    );
                    let el = el
                        .id("hero-line-today")
                        .cursor_pointer()
                        .key_stop()
                        .tooltip(tip(hint))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.update(cx, |m, cx| m.open_stats(cx));
                        }));
                    (w, el.into_any_element())
                }
                Tile::Adapter => {
                    let (text, dot, ink) = match snap.map(|s| &s.link) {
                        Some(Link::Up { .. }) => (L("Adapter up", "Адаптер работает"), p.k, p.text),
                        Some(Link::Waiting { .. }) => (L("No adapter", "Адаптера нет"), p.red, p.red),
                        _ => (L("Checking…", "Проверка…"), p.text_3, p.text_2),
                    };
                    let w = 6. + 7. + text_width(window, text, theme::fs(UNIT), FontWeight::NORMAL) + 1.;
                    let el = div()
                        .id("hero-line-adapter")
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(7.))
                        .child(motion::status_dot(6., dot, true))
                        .child(words(text, ink))
                        .when(!unset, |d| {
                            d.cursor_pointer().key_stop().on_click(cx.listener(|this, _, _, cx| {
                                this.model.update(cx, |m, cx| m.open_health(true, cx));
                            }))
                        });
                    (w, el.into_any_element())
                }
                Tile::Copies => {
                    let given = (copies.1 > 0).then(|| copies.0 as f64 / copies.1 as f64);
                    let (num, unit) = given.map_or(("—".to_owned(), String::new()), |c| {
                        split_sign(&crate::format::ratio(c))
                    });
                    let (w, el) = named(L("Copies", "Копии"), num, unit, window, cx);
                    (w, el.into_any_element())
                }
            };
            parts.push(Part { tile, w, el });
        }

        // The speed stays whatever the order is: the others give way from the end.
        parts.sort_by_key(|part| part.tile != Tile::Speed);
        let mut room =
            self.row_w.get() - (2. * PAD + 2. + BUTTON + GAP) - if switch { SWITCH + GAP } else { 0. };
        if room > 0. {
            let widths: Vec<f32> = parts.iter().map(|part| part.w).collect();
            let mut n = that_fit(&widths, room - if with_chart { CHART.0 + 12. } else { 0. });
            // The upload and the queue are worth more than the chart: nothing else on screen says
            // what they do.
            let lost = |n: usize| parts[n..].iter().any(|x| matches!(x.tile, Tile::Upload | Tile::Queue));
            if with_chart && lost(n) {
                (n, with_chart) = (that_fit(&widths, room), false);
            }
            parts.truncate(n);
        }
        if with_chart {
            room -= 12.;
        }
        // The chart, as the speed tile draws it, in the room that is left and as many columns as
        // stand in it.
        let taken = parts.iter().map(|part| part.w + GAP).sum::<f32>() - GAP;
        let chart_w = (room - taken).clamp(CHART.0, CHART.1).floor();
        let chart = with_chart.then(|| {
            let m = self.model.read(cx);
            let span = m.chart_span();
            let none = History::default();
            let h = m.history_of(span).unwrap_or(&none);
            let series = if mode == Kind::Air { &h.air_up } else { &h.down };
            let total = (span.secs() / span.step()) as usize;
            let cols = columns(series, &h.secs, total, (chart_w / PITCH) as usize);
            let peak = cols.iter().flatten().fold(64. * 1024., |a: f64, &b| a.max(b));
            (cols, peak)
        });
        let at = |t: Tile| order.iter().position(|x| *x == t).unwrap_or(usize::MAX);
        parts.sort_by_key(|part| at(part.tile));

        let off = p.text.opacity(if p.dark { 0.055 } else { 0.07 });
        let mut line = Vec::new();
        for part in parts {
            let tile = part.tile;
            let with_chart = chart.clone().filter(|_| tile == Tile::Speed);
            line.push(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(12.))
                    .child(part.el)
                    .children(with_chart.map(|(cols, peak)| {
                        glance::flow(cols, peak, p.text, off)
                            .flex_shrink_0()
                            .w(px(chart_w))
                            .h(px((22. * k()).round()))
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.tile_menu(tile, ev.position, window, cx);
                            window.prevent_default();
                        }),
                    ),
            );
        }
        let (hover, press, ink) = (p.raise_2, p.raise_3, p.text);
        let unfold = div()
            .named("hero-expand")
            .flex_shrink_0()
            .size(px(BUTTON))
            .mr(px(-6.))
            .rounded(theme::r(6.))
            .middle()
            .text_color(p.text_2)
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(hover).text_color(ink))
            .active(move |s| s.bg(press).text_color(ink))
            .child(theme::svg_icon_inherit("chevrons-down", 16.))
            .tooltip(tip(L("Unfold the tiles (Ctrl+H)", "Развернуть плитки (Ctrl+H)")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| m.toggle_hero_compact(cx));
            }));
        let row_cell = self.row_w.clone();
        let weak = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, window, _| {
                let w = bounds.size.width.as_f32();
                if (row_cell.get() - w).abs() > 0.5 {
                    row_cell.set(w);
                    window.on_next_frame(move |_, cx| {
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0();
        tile(&p)
            .named("hero-folded")
            .w_full()
            .h(px(folded_h()))
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(px(GAP))
            .px(px(PAD))
            .py_0()
            .font_features(theme::tnum())
            .on_action(cx.listener(|this, _: &CloseTop, window, cx| {
                if !this.close_menu(window, cx) {
                    cx.propagate();
                }
            }))
            .child(measure)
            .children(line)
            .child(div().flex_1())
            .when(switch, |d| d.child(kind_switch(mode, &p, cx)))
            .child(unfold)
            .children(self.menu_layer(menu_v))
            .into_any_element()
    }

    /// The queue: when it is done and, once it is chosen, what comes then. A press opens that
    /// choice, as in the tile.
    fn queue_part(
        &self,
        queue: &Queue,
        after: AfterDone,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (f32, AnyElement) {
        let armed = after != AfterDone::Nothing;
        let then = armed.then(|| after_label(after));
        let then_w = then.map_or(0., |t| {
            7. + text_width(window, t, theme::fs(UNIT), FontWeight::SEMIBOLD) + 1.
        });
        let (w, left) = match queue.left() {
            Some((num, [unit, _])) => {
                let led = figure("hero-line-eta", &num, FIGURE, p.text, window, cx);
                (figure_w(window, &num, unit), with_unit(led, FIGURE, unit, UNIT, p.text_2))
            }
            None => {
                let word = queue.word();
                let w = text_width(window, &word, theme::fs(UNIT), FontWeight::NORMAL) + 1.;
                (w, words(word, p.text_2))
            }
        };
        let hover = p.text;
        let el = div()
            .named("hero-after")
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(7.))
            .text_color(p.text_3)
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.text_color(hover))
            .child(left)
            .children(then.map(|t| words(t, p.text).font_weight(FontWeight::SEMIBOLD)))
            .child(theme::svg_icon_inherit("chevron-down", 12.))
            .when(self.menu.is_none(), |d| {
                d.tooltip(tip(L(
                    "What happens when the queue is done",
                    "Что сделать, когда очередь скачается",
                )))
            })
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                this.after_menu(ev.position(), after, window, cx);
            }));
        (w + then_w + 7. + 12., el.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_parts_give_way_first() {
        let all = [100., 90., 120., 110.];
        assert_eq!(that_fit(&all, 420. + 3. * GAP), 4);
        assert_eq!(that_fit(&all, 419. + 3. * GAP), 3);
        assert_eq!(that_fit(&all, 212.), 2);
        assert_eq!(that_fit(&all, 20.), 1, "the speed is always there");
    }

    #[test]
    fn a_wide_window_is_shared_out() {
        assert_eq!(small_w(0.), TILE_W, "not measured yet");
        assert_eq!(small_w(862.), TILE_W);
        assert!(small_w(1300.) > TILE_W && small_w(1300.) < TILE_MAX);
        assert_eq!(small_w(2400.), TILE_MAX);
    }
}
