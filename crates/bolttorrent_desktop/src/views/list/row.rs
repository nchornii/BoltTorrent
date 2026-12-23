//! The rows view (`Row` of List.tsx, Tablo): one line per torrent in a single panel, with its
//! state icon, name and tags, a story line, the bar (`bar.rs`), the number, and the speed or the
//! round buttons.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, StateName, Torrent},
    format::{bytes, percent, ratio, speed},
    i18n::{L, Lf},
    present::{Tone, copies, line, share_unknown, tone},
    theme::{self, Palette, glyph},
    views::{
        health_mark::sign,
        tablo::{
            anim,
            torrent_icon,
        },
    },
};

use super::{
    Frame, ListView,
    bar,
    menu::{RowAct, pause_label, playable},
    queue_drag::QueueList as _,
    sort::{rests, share_of, starts},
    ui::{
        Variant, button, icon_button, mix_over, quiet_icon, state_pill, tag_pill, text_width, tip,
    },
};
/// The look of a row or table line from its marks, in the order app.css settles them.
pub(super) struct Marks {
    pub selected: bool,
    pub picked: bool,
    pub hl: bool,
    pub dim: bool,
}

impl ListView {
    /// Hover, click, double click and the right-click menu of a row or a table line.
    pub(super) fn row_events(
        &self,
        el: Stateful<gpui_kit::Div>,
        hash: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui_kit::Div> {
        let (h0, h1, h2) = (hash.to_owned(), hash.to_owned(), hash.to_owned());
        let el = el.debug_selector(|| format!("torrent-row-{hash}"));
        el.on_hover(cx.listener(move |this, on: &bool, _, cx| {
            if *on {
                this.hovered = Some(h0.clone());
            } else if this.hovered.as_deref() == Some(h0.as_str()) {
                this.hovered = None;
            }
            cx.notify();
        }))
        .on_click(cx.listener(move |this, ev, window, cx| this.click_row(&h1, ev, window, cx)))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                this.kbd = false;
                this.select(Some(h2.clone()), cx);
                this.open_row_menu(h2.clone(), ev.position, window, cx);
                // The list around the row takes the focus on any mouse down unless told not
                // to: the menu keeps it, so ↑ ↓ Enter Esc work in the menu.
                window.prevent_default();
            }),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_rows(
        &mut self,
        f: &Frame,
        picked: &HashSet<&str>,
        extra: Option<AnyElement>,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut list = div()
            .id("list-scroll")
            .debug_selector(|| "list-scroll".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col();
        let n = f.rows.len();
        // One strip width for every row, so the strips stand in one column.
        let shown = super::viewport::Rows::new(&self.scroll, n, crate::theme::row_h(crate::theme::grow(crate::theme::fit().tablo_row)), window);
        let strip = self.strip_width(&f.rows[shown.range.clone()], window);
        list = list.children(shown.before());
        for i in shown.range.clone() {
            let t = f.rows[i];
            let share = f.shares.as_ref().and_then(|s| s.get(&t.info_hash));
            let marks = Marks {
                selected: f.selected.as_deref() == Some(t.info_hash.as_str()),
                picked: picked.contains(t.info_hash.as_str()),
                hl: f.brush && share.is_some(),
                dim: f.brush && share.is_none(),
            };
            let amount = share
                .map(|s| if t.kind == Kind::Air { s.up } else { s.down })
                .unwrap_or(0);
            let queue_no = f.queue.get(&t.info_hash).copied();
            let edge = (i == 0, i + 1 == n);
            list = list.child(self.row(
                t, t.kind, &marks, amount, queue_no, edge, strip, p, window, cx,
            ));
        }
        // Tablo: one panel for all the rows, a hairline between them.
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded(crate::theme::r(16.))
            .border_1()
            .border_color(p.line)
            .bg(p.bg_2)
            .overflow_hidden()
            .child(list.children(shown.after()).children(extra))
            .children(self.landing(p.k))
            .children(crate::views::dialogs::scroll_thumb(&self.scroll, p.line_2))
            // A row scrolled half under a corner keeps it round.
            .child(crate::views::dialogs::round_corners(
                crate::theme::r(16.),
                1.,
                Some(p.line),
                p.window_bg(),
            ))
            .into_any_element()
    }

    /// The bar's width in every row of the list now (round 13, «Полоса уступает»): see
    /// [`strip_for`], with the widest name seen so far and its pills. So far, and not in sight:
    /// the bars of a long list grew and shrank as it was scrolled.
    fn strip_width(&mut self, rows: &[&Torrent], window: &mut Window) -> Option<f32> {
        use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
        let width = self.scroll.bounds().size.width.as_f32();
        if width <= 0. {
            // Not laid out yet: the first frame draws it whole.
            return Some(STRIP_W);
        }
        let room = width - ROW_BASE;
        let list = BuildHasherDefault::<DefaultHasher>::default().hash_one((
            self.order_for.map(|x| (x.asked.0, x.set)),
            width.to_bits(),
            crate::theme::fs(1.).as_f32().to_bits(),
        ));
        if self.names_need.0 != list {
            self.names_need = (list, 0., 0.);
        }
        let need = widest(rows.iter().map(|t| name_need(window, t)), room);
        // The figures of a line change all the time: its room goes by whole steps.
        let lines = rows.iter().filter(|t| t.state != StateName::Error).map(|t| {
            let w = text_width(window, &story(t), crate::theme::fs(12.), FontWeight::NORMAL);
            (w / LINE_STEP).ceil() * LINE_STEP
        });
        let line = widest(lines, room);
        let (_, names, was) = self.names_need;
        self.names_need = (list, names.max(need), was.max(line));
        strip_for(room, self.names_need.1, self.names_need.2)
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        t: &Torrent,
        mode: Kind,
        marks: &Marks,
        amount: u64,
        queue_no: Option<u32>,
        (first, last): (bool, bool),
        strip_w: Option<f32>,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tn = tone(t);
        let downloading = t.kind == Kind::Intake && t.state == StateName::Downloading;
        let sp = if downloading { t.down_bps } else { t.up_bps };
        let story = story(t);
        let h = t.info_hash.clone();
        let key = |what: &str| SharedString::from(format!("row-{what}-{h}"));
        let health = crate::mark::mark(t);
        // A menu opens under the pointer, right on the row: a row's hint would cover it.
        let tips = self.popup.is_none();

        // The selected row is a shade lighter with a lime mark on its left edge. Hover fades in
        // briefly; a selection and a pick land at once (rows are picked all day long, by mouse
        // and by keyboard); the brush's tint follows the brush as it is dragged.
        let hov = anim::fade(
            window,
            cx,
            key("hov"),
            self.hovered.as_ref() == Some(&h),
            false,
        );
        let sel: f32 = if marks.selected { 1. } else { 0. };
        let pk: f32 = if marks.picked { 1. } else { 0. };
        let under = sel.max(pk).max(if marks.hl { 1. } else { 0. });
        let radius = crate::theme::r_in(16., 1.);
        let layer = |c: gpui_kit::Hsla| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .when(first, |s| s.rounded_t(radius))
                .when(last, |s| s.rounded_b(radius))
                .bg(c)
        };
        let shades = [
            (p.raise, hov * (1. - under)),
            (p.menu, sel),
            (mix_over(p.k, p.bg_2, 0.08), if marks.hl { 1. } else { 0. }),
            (mix_over(p.k, p.bg_2, 0.11), pk),
        ];

        let icon_c = if tn == Tone::Red {
            p.red
        } else if sp > 0 || (t.state.on_files() && !t.check_waits()) {
            p.text
        } else {
            p.text_3
        };
        let state_mark = div()
            .w(px(18.))
            .flex()
            .justify_center()
            .flex_shrink_0()
            .child(torrent_icon(t, 16., icon_c));

        // The pills beside the name, and the room they leave it: a name cut short shows in
        // full on hover.
        let mut pills: Vec<AnyElement> = Vec::new();
        let mut pill_texts: Vec<String> = Vec::new();
        if marks.hl && amount > 0 {
            let what = if mode == Kind::Air {
                L("sent", "ушло")
            } else {
                L("received", "пришло")
            };
            let text = format!("{what} {}", bytes(amount));
            pill_texts.push(text.clone());
            pills.push(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .px(px(7.))
                    .rounded(crate::theme::r(5.))
                    .text_size(crate::theme::fs(10.5))
                    .line_height(crate::theme::fs(17.))
                    .text_color(p.k_ink)
                    .bg(p.k)
                    .child(text)
                    .into_any_element(),
            );
        }
        for (i, (text, what)) in labels(t).into_iter().enumerate() {
            let cut = tips && matches!(&what, Pill::Rest(_))
                || pill_text_w(window, &text) > PILL_MOST - PILL_PAD;
            let pill = match &what {
                Pill::Forced => state_pill(&text, Tone::Blue, p),
                Pill::Category => tag_pill(&text, true, p),
                Pill::Tag | Pill::Rest(_) => tag_pill(&text, false, p),
            };
            let full = match what {
                Pill::Rest(all) => all,
                _ => text.clone(),
            };
            pill_texts.push(text);
            pills.push(match cut && tips {
                true => pill
                    .max_w(px(PILL_MOST))
                    .id(key(&format!("pill-{i}")))
                    .tooltip(tip(full))
                    .into_any_element(),
                false => pill.max_w(px(PILL_MOST)).into_any_element(),
            });
        }
        // The bar gives its place to the row's buttons while the pointer is on the row, so the
        // percent and the speed stay in sight. A list too narrow for it has them where the speed
        // is. An error needs no bar: its sentence takes that room, but for the buttons'.
        let over = self.hovered.as_ref() == Some(&h);
        let error = t.state == StateName::Error;
        // Whoever walks with Tab sees the buttons of the selected row before coming to them.
        let shows_tools = over || (marks.selected && crate::theme::walking());
        let beside = strip_w.is_some_and(|w| w >= TOOLS_W);
        let strip_w = strip_w.filter(|_| !error || (beside && shows_tools));
        let room = self.scroll.bounds().size.width.as_f32()
            - ROW_BASE
            - strip_w.map_or(0., |w| w + ROW_GAP);
        let cut = if room > 0. {
            let taken: f32 = bar::rank_w(t) + pill_texts
                .iter()
                .map(|s| 7. + (PILL_PAD + pill_text_w(window, s)).min(PILL_MOST))
                .sum::<f32>();
            let name_w = text_width(
                window,
                &t.name,
                crate::theme::fs(13.5),
                FontWeight::SEMIBOLD,
            );
            name_w > room - taken
        } else {
            false
        };
        let story_shown = match t.error.as_deref().filter(|_| error) {
            Some(e) => fit_error(window, &story, e, room),
            None => fit_story(window, &story, room),
        };
        // A tooltip says what the row could not: never the words that stand under the pointer.
        // Why one stands, the hint says in full (issue #39).
        let story_cut = story_shown != story;
        let story_tip = match (story_cut, crate::stops::hint(t)) {
            (true, Some(why)) => Some(format!("{story}\n{why}")),
            (true, None) => Some(story),
            (false, why) => why,
        };
        let name_line = div()
            .flex()
            .items_center()
            .gap(px(bar::RANK_GAP))
            .min_w_0()
            .child(
                div()
                    .id(key("name"))
                    .min_w_0()
                    .truncate()
                    .text_size(crate::theme::fs(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(t.name.clone())
                    .when(cut && tips, |d| d.tooltip(tip(t.name.clone()))),
            )
            .children(bar::rank_mark(key("rank"), t, tips, p))
            .children(pills);

        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(name_line)
            .child(
                div()
                    .id(SharedString::from(format!("row-l-{h}")))
                    .min_w_0()
                    .truncate()
                    .text_size(crate::theme::fs(12.))
                    .line_height(crate::theme::fs(16.))
                    // The second line says what the torrent does: words to read, in the second
                    // grey (the third is for captions).
                    .text_color(if tn == Tone::Red { p.red } else { p.text_2 })
                    .child(story_shown)
                    .when_some(story_tip.filter(|_| tips), |d, s| d.tooltip(tip(s))),
            );

        // The strip sits in a box as high as the row's text, centred, so the tooltip has room.
        // The bars show the latest numbers as they come: data changes twice a second, and a
        // glide after each change kept the list moving all the time.
        // In a narrow list the strip gives way to the name: narrower, then gone (the number
        // after it stays, and says the same in its hint).
        let tools = anim::fade(window, cx, key("tools"), shows_tools, self.kbd);
        let place = strip_w.map(|w| {
            div()
                .relative()
                .flex_shrink_0()
                .child(
                    bar::boxed(t, w, bar::ROW, p)
                        .py(px(10.))
                        .id(key("bar"))
                        .debug_selector(|| format!("row-bar-{h}"))
                        .opacity(if error { 0. } else if beside { 1. - tools } else { 1. })
                        .when(tips && !shows_tools, |d| d.tooltip(tip(bar_words(t)))),
                )
                .when(beside && tools > 0.001, |d| {
                    d.child(self.row_tools(t, true, tools, marks.selected, p, cx))
                })
        });

        let pct = row_figure(t);
        let pct_el = div()
            .id(key("figure"))
            .debug_selector(|| format!("row-figure-{h}"))
            .when(tips, |d| d.tooltip(tip(bar_words(t))))
            .w(px(48.))
            .flex_shrink_0()
            .flex()
            .justify_end()
            .whitespace_nowrap()
            .text_size(crate::theme::fs(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.text_2)
            .child(pct);

        // «пауза» only for a pause: a torrent that is done says so on its second line («готово
        // · раздача остановлена»), and a second state on the right contradicted it.
        let on_pause = t.state == StateName::Paused;
        // What stands has no speed, whatever its last second was.
        let sp = if matches!(t.state, StateName::Paused | StateName::Done | StateName::Error) {
            0
        } else {
            sp
        };
        let queued = (t.state == StateName::Queued)
            .then(|| crate::present::place_in_line(queue_no.unwrap_or(0)));
        let speed_text = if let Some((whole, short)) = queued {
            // The place in the queue, right under the speeds of those that run.
            let w = text_width(window, &whole, crate::theme::fs(12.5), FontWeight::MEDIUM);
            if w <= SLOT_W { whole } else { short }
        } else if sp > 0 {
            format!("{} {}", if downloading { "↓" } else { "↑" }, speed(sp))
        } else if on_pause {
            L("paused", "пауза").to_owned()
        } else {
            "—".to_owned()
        };
        // In a row without a bar the speed gives way to the buttons; they cross-fade with the
        // row's shade.
        // «Починить» stays under the pointer there: it is what one comes to an error for.
        let covers = if beside || error { 0. } else { tools };
        let speed_el = div()
            .debug_selector(|| format!("row-speed-{h}"))
            .absolute()
            .right_0()
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .whitespace_nowrap()
            .text_size(crate::theme::fs(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if sp > 0 {
                p.text
            } else if on_pause {
                p.text_3
            } else if t.state == StateName::Queued {
                p.text_2
            } else {
                p.faint
            })
            .opacity(1. - covers)
            .child(speed_text);

        // An error has no speed: the way to mend it stands there.
        let fix = error.then(|| {
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .opacity(1. - covers)
                .child(
                    button(key("fix"), Variant::Ghost, true, None, L("Fix", "Починить"), p)
                        .debug_selector(|| format!("row-fix-{h}"))
                        .tab_stop(marks.selected)
                        .when(tips, |d| {
                            d.tooltip(tip(L(
                                "What is wrong and what mends it",
                                "Что не так и чем это починить",
                            )))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.model.update(cx, |m, cx| m.open_fixes(true, cx));
                        })),
                )
        });
        // Tab goes to the buttons of the selected row alone: the others are out of sight, and the
        // arrows bring the selection to any row.
        let stop = marks.selected;
        let hk = h.clone();
        let health = health.map(|m| {
            sign(key("health"), m, tips, stop, p).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.select(Some(hk.clone()), cx);
                this.model
                    .update(cx, |x, cx| x.open_details(Some(hk.clone()), Some(m.tab()), cx));
            }))
        });
        let slot = div()
            .relative()
            .w(px(SLOT_W))
            .h(theme::ctl(30.))
            .flex_shrink_0()
            .child(match fix {
                Some(fix) => fix.into_any_element(),
                None => speed_el.into_any_element(),
            })
            .when(covers > 0.001, |d| {
                d.child(self.row_tools(t, false, covers, marks.selected, p, cx))
            });

        // The height follows the density (theme::row_h); the selection mark stays centred. It
        // comes with the row's shade: it fades in from two thirds of its height (never from
        // nothing) and goes the same way.
        let row_h = crate::theme::row_h(crate::theme::grow(crate::theme::fit().tablo_row));
        let mark_v = sel.max(pk);
        let mark_h = MARK_H * (0.66 + 0.34 * mark_v);
        let el = div()
            .id(SharedString::from(format!("row-{h}")))
            .relative()
            .flex_shrink_0()
            .h(px(row_h))
            .flex()
            .items_center()
            .gap(px(ROW_GAP))
            .pl(px(14.))
            .pr(px(12.))
            .when(!last, |s| s.border_b_1().border_color(p.line))
            .when(first, |s| s.rounded_t(radius))
            .when(last, |s| s.rounded_b(radius))
            .when(marks.dim, |s| s.opacity(0.45))
            .children(
                shades
                    .into_iter()
                    .filter(|(_, v)| *v > 0.001)
                    .map(|(c, v)| layer(c.opacity(v))),
            )
            .when(mark_v > 0.001, |s| {
                s.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px((row_h - mark_h) / 2.))
                        .w(px(3.))
                        .h(px(mark_h))
                        .rounded_r(crate::theme::r(3.))
                        .bg(p.k.opacity(mark_v)),
                )
            })
            // What troubles it stands in the state icon's place, as in the table.
            .child(match health {
                Some(sign) => div()
                    .w(px(18.))
                    .flex()
                    .justify_center()
                    .flex_shrink_0()
                    .child(sign)
                    .into_any_element(),
                None => state_mark.into_any_element(),
            })
            .child(text)
            .children(place)
            .child(pct_el)
            .child(slot);
        let el = el.children(self.grip(t, 2., p, cx));
        self.row_events(self.queue_row(el, t, cx), &h, cx).into_any_element()
    }

    /// The buttons of a row under the pointer: pause or resume, play what can be played, the
    /// folder, the menu. In the bar's place (`beside`) without grounds of their own, or where the
    /// speed is in a list too narrow for a bar; there «play» stays in the menu.
    fn row_tools(
        &self,
        t: &Torrent,
        beside: bool,
        seen: f32,
        stop: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let tips = self.popup.is_none();
        let h = &t.info_hash;
        let one = |what: &str, g: char, title: &'static str| {
            let id = SharedString::from(format!("row-{what}-{h}"));
            let name = id.to_string();
            let b = if beside { quiet_icon(id, g, p) } else { icon_button(id, g, p) };
            b.debug_selector(move || name)
                .tab_stop(stop)
                .when(tips, |d| d.tooltip(tip(title)))
        };
        let (hp, hv, hf, hm) = (h.clone(), h.clone(), h.clone(), h.clone());
        let go = if starts(t) { glyph::PLAY } else { glyph::PAUSE };
        div()
            .absolute()
            .right_0()
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .gap(px(if beside { 6. } else { 4. }))
            .opacity(seen)
            .children((!rests(t)).then(|| {
                one("pause", go, pause_label(t)).on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.select(Some(hp.clone()), cx);
                    if let Some(t) = this.model.read(cx).torrent(&hp).cloned() {
                        this.toggle_pause(&t, cx);
                    }
                }))
            }))
            .children((beside && playable(t)).then(|| {
                one("play", glyph::PLAYER, L("Play in your player", "Смотреть в плеере")).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.select(Some(hv.clone()), cx);
                        this.run_row(RowAct::Play, &hv, cx);
                    }),
                )
            }))
            .child(
                one("folder", glyph::FOLDER_OPEN, L("Open folder", "Открыть папку")).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.select(Some(hf.clone()), cx);
                        if let Some(t) = this.model.read(cx).torrent(&hf).cloned() {
                            this.reveal(&t, cx);
                        }
                    }),
                ),
            )
            .child(one("more", glyph::MORE, L("More", "Ещё")).on_click(cx.listener(
                move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                    cx.stop_propagation();
                    // A second click on «⋯» closes the menu it opened.
                    if this.just_closed(0, ev) {
                        return;
                    }
                    this.select(Some(hm.clone()), cx);
                    let at = ev.position();
                    let at = gpui_kit::point(at.x, at.y + px(8.));
                    this.open_row_menu(hm.clone(), at, window, cx);
                },
            )))
    }
}

/// The row's buttons in the bar's place: four of 28 px and three gaps.
const TOOLS_W: f32 = 4. * 28. + 3. * 6.;
/// The strip of a row: its width, at most and at least.
const STRIP_W: f32 = 190.;
const STRIP_MIN: f32 = 64.;
/// The mark on the selected row's left edge, at full height.
const MARK_H: f32 = 28.;
/// The gap between a row's parts.
const ROW_GAP: f32 = 13.;
/// What a row without its strip gives everything but its text: the padding (14 + 12), the
/// state icon (18), the number (48), the speed slot (104) and the three gaps between them; the
/// strip takes its width and one more gap.
const ROW_BASE: f32 = 14. + 18. + 48. + SLOT_W + 12. + 3. * ROW_GAP;
/// The room of the speed, and of what stands there instead.
const SLOT_W: f32 = 104.;
/// A pill's padding and hairline, beyond its text.
const PILL_PAD: f32 = 14.;

/// No pill is wider: a long category would leave its torrent no name.
const PILL_MOST: f32 = 132.;
/// So many tags are written out; the rest are counted.
const TAGS: usize = 2;

/// What stands in small frames after a name.
enum Pill {
    Forced,
    Category,
    Tag,
    /// How many tags more, and which.
    Rest(String),
}

fn labels(t: &Torrent) -> Vec<(String, Pill)> {
    let mut v = Vec::new();
    if t.forced {
        v.push((L("forced", "вне очереди").to_owned(), Pill::Forced));
    }
    v.extend(t.category.iter().map(|c| (c.clone(), Pill::Category)));
    // One more than fits is written out rather than counted.
    let n = if t.tags.len() == TAGS + 1 { TAGS + 1 } else { TAGS.min(t.tags.len()) };
    v.extend(t.tags[..n].iter().map(|x| (x.clone(), Pill::Tag)));
    let rest = &t.tags[n..];
    if !rest.is_empty() {
        v.push((format!("+{}", rest.len()), Pill::Rest(rest.join(", "))));
    }
    v
}

fn pill_text_w(window: &Window, s: &str) -> f32 {
    text_width(window, s, crate::theme::fs(10.5), FontWeight::NORMAL)
}

/// The bar's width when a row's text may have `room` px without it, the widest name (with its
/// pills) needs `name` and the longest second line `line`: the whole 190 px while both fit beside
/// it, else what they leave down to 64 px. For a name it goes altogether (None), and only then is
/// the name cut; a line has the bar at its shortest, which says the same as its percent.
fn strip_for(room: f32, name: f32, line: f32) -> Option<f32> {
    let left = room - ROW_GAP - name;
    (left >= STRIP_MIN).then(|| {
        let beside = (room - ROW_GAP - line).max(STRIP_MIN);
        STRIP_W.min(left).min(beside).floor()
    })
}

/// So the room of a line that grows by a figure does not move the bars.
const LINE_STEP: f32 = 24.;

/// A row's second line. The place in the queue stands at the right, with the speeds; a running
/// torrent no tracker answers says so (issue #36).
fn story(t: &Torrent) -> String {
    let story = match t.state {
        StateName::Queued => crate::present::what_is_here(t),
        _ => line(t, None),
    };
    crate::present::with_tracker_fact(story, t)
}

/// The most any name needs, of those that `room` can hold: one that is cut without the bar too gets
/// nothing from its going, and one such name took the bars of the whole list.
fn widest(needs: impl Iterator<Item = f32>, room: f32) -> f32 {
    needs.filter(|n| *n <= room).fold(0., f32::max)
}

/// How wide a row's name line is in full: the name and its pills (the state, the category,
/// the tags; not the brush's passing «sent …»).
fn name_need(window: &mut Window, t: &Torrent) -> f32 {
    let name = text_width(
        window,
        &t.name,
        crate::theme::fs(13.5),
        FontWeight::SEMIBOLD,
    );
    let pills: f32 = labels(t)
        .iter()
        .map(|(s, _)| 7. + (PILL_PAD + pill_text_w(window, s)).min(PILL_MOST))
        .sum();
    name + bar::rank_w(t) + pills
}

/// A row's second line in `room`: whole facts from the start (they are split by «·», their
/// halves by a comma) and «…» for the rest, rather than a fact cut in the middle. A line whose
/// first fact does not fit is left to be cut with "…" as it is; the tooltip has it all.
fn fit_story(window: &mut Window, story: &str, room: f32) -> String {
    let w = |window: &mut Window, s: &str| {
        text_width(window, s, crate::theme::fs(12.), FontWeight::NORMAL)
    };
    if room <= 0. || w(window, story) <= room {
        return story.to_owned();
    }
    story_cuts(story)
        .into_iter()
        .find(|short| w(window, short) <= room)
        .unwrap_or_else(|| story.to_owned())
}

/// An error in `room`: the whole of it, its first sentence, or what went wrong and no more. Never
/// the beginning of a sentence whose end says what to do.
fn fit_error(window: &mut Window, story: &str, error: &str, room: f32) -> String {
    let fits = |window: &mut Window, s: &str| {
        room <= 0. || text_width(window, s, crate::theme::fs(12.), FontWeight::NORMAL) <= room
    };
    let first = story.split_once(". ").map(|(first, _)| first);
    [Some(story), first]
        .into_iter()
        .flatten()
        .find(|s| fits(window, s))
        .map_or_else(|| crate::present::error_brief(error), str::to_owned)
}

/// The ways to shorten a line for [`fit_story`], the longest first.
fn story_cuts(story: &str) -> Vec<String> {
    let mut ends: Vec<usize> = [" · ", ", "]
        .iter()
        .flat_map(|sep| story.match_indices(sep).map(|(i, sep)| i + sep.len()))
        .collect();
    ends.sort_unstable_by(|a, b| b.cmp(a));
    ends.into_iter().map(|i| format!("{}…", &story[..i])).collect()
}

/// The number of a row: the copies given away of what is whole, else how much is here (or how far
/// its check is). A dash while its files wait for a check: the percent would be the one it had
/// before, or 0 %.
fn row_figure(t: &Torrent) -> String {
    let (share, seed) = share_of(t);
    let shares_now = bar::whole(t) || !t.state.on_files() && seed.is_some();
    if shares_now {
        ratio(copies(t))
    } else if share_unknown(t) {
        "—".to_owned()
    } else {
        percent(share)
    }
}

/// What the bar and the number beside it say in words.
pub(super) fn bar_words(t: &Torrent) -> String {
    if bar::whole(t) && t.state != StateName::Error {
        crate::miles::title(t, crate::model::unix_now())
    } else {
        progress_title(t)
    }
}

/// How much of a download is here, or what its check or its error says.
fn progress_title(t: &Torrent) -> String {
    // A check is no share of the pieces here: its line says how far it is, or why it waits.
    if t.state.on_files() || share_unknown(t) {
        return line(t, None);
    }
    let share = percent(share_of(t).0);
    Lf!("{share} of it is here", "Скачано {share}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_shortened_by_whole_facts_and_at_commas() {
        assert_eq!(
            story_cuts("скачано · проверка файлов, 34 % · 2 пира"),
            [
                "скачано · проверка файлов, 34 % · …",
                "скачано · проверка файлов, …",
                "скачано · …",
            ]
        );
        assert!(story_cuts("на паузе").is_empty());
    }

    #[test]
    fn a_dozen_tags_are_counted() {
        let of = |tags: &[&str]| {
            let mut t = crate::views::list::sort::tests::torrent("t", Kind::Intake, StateName::Paused);
            t.category = Some("Films".into());
            t.tags = tags.iter().map(|s| s.to_string()).collect();
            labels(&t).into_iter().map(|(s, _)| s).collect::<Vec<_>>()
        };
        assert_eq!(of(&["a", "b", "c"]), ["Films", "a", "b", "c"], "no «+1» in the room of a tag");
        assert_eq!(of(&["a", "b", "c", "d", "e"]), ["Films", "a", "b", "+3"]);
        assert_eq!(of(&[]), ["Films"]);
    }

    /// Round 13, «Полоса уступает»: the strip shrinks to 64 px as the names need, then goes;
    /// only then is a name cut.
    #[test]
    fn the_strip_gives_way_before_a_name_is_cut() {
        assert_eq!(strip_for(800., 300., 0.), Some(STRIP_W), "room for both");
        assert_eq!(strip_for(400., 250., 0.), Some(137.), "what the name leaves");
        assert_eq!(strip_for(327., 250., 0.), Some(STRIP_MIN));
        assert_eq!(strip_for(326., 250., 0.), None, "narrower than 64 px: gone");
        // Tablo at 960×640 with the details open leaves the list about 560 px: names up to
        // ~240 px keep a short strip.
        assert!(strip_for(560. - ROW_BASE, 240., 0.).is_some());
        assert_eq!(strip_for(0., 0., 0.), None);
        // The second line shortens it, and never takes it away.
        assert_eq!(strip_for(420., 200., 264.), Some(143.));
        assert_eq!(strip_for(420., 200., 600.), Some(STRIP_MIN));
        // A name that is cut with the bar and without it does not take the others' bars.
        assert_eq!(widest([240., 900.].into_iter(), 560. - ROW_BASE + 100.), 240.);
    }
}
