//! The rows view (`Row` of List.tsx, Tablo): one line per torrent in a single panel, with its
//! state icon, name and tags, a story line, a solid strip (the pieces while it downloads, the
//! copies given away in Air), the number, and the speed or the round buttons.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Kind, StateName, Torrent},
    format::{bytes, percent, ratio, speed},
    i18n::{L, Lang, lang},
    present::{Tone, copies, line, share_unknown, tone},
    theme::{self, Palette, glyph},
    views::{
        health_mark::{SIDE, sign},
        tablo::{
            anim,
            meters::{self, BarStyle},
            torrent_icon,
        },
    },
};

use super::{
    Frame, ListView,
    menu::pause_label,
    sort::{share_of, starts},
    ui::{icon_button, mix_over, state_pill, tag_pill, text_width, tip},
};
/// The look of a row or table line from its marks, in the order app.css settles them.
pub(super) struct Marks {
    pub selected: bool,
    pub picked: bool,
    pub hl: bool,
    pub dim: bool,
    /// The details of the selected torrent stand beside the list.
    pub panel: bool,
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
        &self,
        f: &Frame,
        picked: &HashSet<&str>,
        extra: Option<AnyElement>,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut list = div()
            .id("list-scroll")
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
        let panel = self.model.read(cx).tablo_panel();
        for i in shown.range.clone() {
            let t = f.rows[i];
            let share = f.shares.as_ref().and_then(|s| s.get(&t.info_hash));
            let marks = Marks {
                selected: f.selected.as_deref() == Some(t.info_hash.as_str()),
                picked: picked.contains(t.info_hash.as_str()),
                hl: f.brush && share.is_some(),
                dim: f.brush && share.is_none(),
                panel,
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

    /// The strip's width in every row of the list now (round 13, «Полоса уступает»): see
    /// [`strip_for`], with the widest name of `rows` and its pills.
    fn strip_width(&self, rows: &[&Torrent], window: &mut Window) -> Option<f32> {
        let width = self.scroll.bounds().size.width.as_f32();
        if width <= 0. {
            // Not laid out yet: the first frame draws it whole.
            return Some(STRIP_W);
        }
        let need = rows
            .iter()
            .map(|t| name_need(window, t))
            .fold(0., f32::max);
        strip_for(width - ROW_BASE, need)
    }

    /// The piece cells of a row's strip: the real map while it downloads, full once done;
    /// without a map, `fill` (the share as it glides to the latest, see [`fill_of`]) lit from
    /// the left.
    fn strip_cells(&self, t: &Torrent, n: usize, fill: f32) -> Vec<f32> {
        // Its files wait for a check: what is there is not known yet.
        if share_unknown(t) {
            return vec![0.; n];
        }
        if t.share_is_of_files() {
            return meters::cells_from_left(fill, n);
        }
        if t.finished || t.kind == Kind::Air {
            return vec![1.; n];
        }
        match self.haves.get(&t.info_hash) {
            Some(h) if h.pieces > 0 => meters::cells_of(h, n),
            _ => meters::cells_from_left(fill, n),
        }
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
        // Issue #36: a running torrent no tracker answers says so in its line.
        let story = crate::present::with_tracker_fact(line(t, queue_no), t);
        let h = t.info_hash.clone();
        let key = |what: &str| SharedString::from(format!("row-{what}-{h}"));
        // The health mark stands before the strip and takes its room from it, so the names and
        // the right edge stay where they are in every row.
        let health = crate::mark::mark(t);
        let strip_w = match health {
            Some(_) => strip_w.map(|w| w - SIDE - ROW_GAP),
            None => strip_w,
        };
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
        let mut pills: Vec<gpui_kit::Div> = Vec::new();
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
                    .child(text),
            );
        }
        if t.forced {
            let text = L("forced", "вне очереди");
            pill_texts.push(text.to_owned());
            pills.push(state_pill(text, Tone::Blue, p));
        }
        if let Some(cat) = &t.category {
            pill_texts.push(cat.clone());
            pills.push(tag_pill(cat, true, p));
        }
        for tag in &t.tags {
            pill_texts.push(tag.clone());
            pills.push(tag_pill(tag, false, p));
        }
        let room = self.scroll.bounds().size.width.as_f32()
            - ROW_BASE
            - strip_w.map_or(0., |w| w + ROW_GAP)
            - health.map_or(0., |_| SIDE + ROW_GAP);
        let cut = if room > 0. {
            let taken: f32 = pill_texts
                .iter()
                .map(|s| {
                    7. + PILL_PAD + text_width(window, s, crate::theme::fs(10.5), FontWeight::NORMAL)
                })
                .sum();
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
        let story_shown = fit_story(window, &story, room);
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
            .gap(px(7.))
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

        // The strip: pieces while it downloads, copies given away in Air.
        let miss = p.piece_miss;
        // The strip sits in a box as high as the row's text, centred, so the tooltip has room.
        // The bars show the latest numbers as they come: data changes twice a second, and a
        // glide after each change kept the list moving all the time.
        // In a narrow list the strip gives way to the name: narrower, then gone (the number
        // after it stays).
        let meter: Option<AnyElement> = strip_w.map(|w| {
            if gives(t) {
                // «Вехи»: what it has grown into, the way from the last milestone to the next,
                // and the next one.
                div()
                    .id(SharedString::from(format!("copies-{h}")))
                    .py(px(6.))
                    .flex_shrink_0()
                    .when(
                        matches!(t.state, StateName::Paused | StateName::Queued),
                        |d| d.opacity(0.55),
                    )
                    .child(meters::copies_strip(copies(t), w, p))
                    .when(tips, |d| {
                        d.tooltip(tip(crate::miles::title(t, crate::model::unix_now())))
                    })
                    .into_any_element()
            } else {
                let fill = fill_of(t);
                let cells = self.strip_cells(t, STRIP_CELLS, fill);
                let strip =
                    meters::piece_bar(cells, BarStyle::line(STRIP_H, p.text, miss)).w_full();
                div()
                    .id(SharedString::from(format!("prog-{h}")))
                    .w(px(w))
                    .py(px(10.))
                    .flex_shrink_0()
                    .when(
                        matches!(t.state, StateName::Paused | StateName::Queued)
                            || t.check_waits(),
                        |d| d.opacity(0.55),
                    )
                    .child(strip)
                    .when(tips, |d| d.tooltip(tip(progress_title(t))))
                    .into_any_element()
            }
        });

        let pct = row_figure(t);
        let pct_el = div()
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
        let speed_text = if sp > 0 {
            format!("{} {}", if downloading { "↓" } else { "↑" }, speed(sp))
        } else if on_pause {
            L("paused", "пауза").to_owned()
        } else {
            "—".to_owned()
        };
        // The speed gives way to the round buttons on hover and on the selected row; they
        // cross-fade with the row's shade.
        let tools = anim::fade(
            window,
            cx,
            key("tools"),
            // The selected torrent has the same buttons in the panel beside it: its row keeps
            // its speed until the pointer or Tab comes to it.
            self.hovered.as_ref() == Some(&h)
                || (marks.selected && (!marks.panel || crate::theme::walking())),
            self.kbd,
        );
        let speed_el = div()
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
            } else {
                p.faint
            })
            .opacity(1. - tools)
            .child(speed_text);

        let (hp, hf, hm) = (h.clone(), h.clone(), h.clone());
        // Tab goes to the buttons of the selected row alone: the others are out of sight, and the
        // arrows bring the selection to any row.
        let stop = marks.selected;
        let actions = div()
            .absolute()
            .right_0()
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .gap(px(4.))
            .opacity(tools)
            .child(
                icon_button(
                    SharedString::from(format!("row-pause-{h}")),
                    if starts(t) { glyph::PLAY } else { glyph::PAUSE },
                    p,
                )
                .tab_stop(stop)
                .when(tips, |d| d.tooltip(tip(pause_label(t))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.select(Some(hp.clone()), cx);
                    if let Some(t) = this.model.read(cx).torrent(&hp).cloned() {
                        this.toggle_pause(&t, cx);
                    }
                })),
            )
            .child(
                icon_button(
                    SharedString::from(format!("row-folder-{h}")),
                    glyph::FOLDER_OPEN,
                    p,
                )
                .tab_stop(stop)
                .when(tips, |d| d.tooltip(tip(L("Open folder", "Открыть папку"))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.select(Some(hf.clone()), cx);
                    if let Some(t) = this.model.read(cx).torrent(&hf).cloned() {
                        this.reveal(&t, cx);
                    }
                })),
            )
            .child(
                icon_button(SharedString::from(format!("row-more-{h}")), glyph::MORE, p)
                    .tab_stop(stop)
                    .when(tips, |d| d.tooltip(tip(L("More", "Ещё"))))
                    .on_click(
                        cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                            cx.stop_propagation();
                            // A second click on «⋯» closes the menu it opened.
                            if this.just_closed(0, ev) {
                                return;
                            }
                            this.select(Some(hm.clone()), cx);
                            let at = ev.position();
                            this.open_row_menu(
                                hm.clone(),
                                gpui_kit::point(at.x, at.y + px(8.)),
                                window,
                                cx,
                            );
                        }),
                    ),
            );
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
            .w(px(104.))
            .h(theme::ctl(30.))
            .flex_shrink_0()
            .child(speed_el)
            .child(actions);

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
            .child(state_mark)
            .child(text)
            .children(health)
            .children(meter)
            .child(pct_el)
            .child(slot);
        self.row_events(el, &h, cx).into_any_element()
    }
}

/// The strip of a row: its width (at most and at least), height and how many piece cells it
/// shows.
const STRIP_W: f32 = 190.;
const STRIP_MIN: f32 = 64.;
const STRIP_H: f32 = 6.;
const STRIP_CELLS: usize = 96;
/// The mark on the selected row's left edge, at full height.
const MARK_H: f32 = 28.;
/// The gap between a row's parts.
const ROW_GAP: f32 = 13.;
/// What a row without its strip gives everything but its text: the padding (14 + 12), the
/// state icon (18), the number (48), the speed slot (104) and the three gaps between them; the
/// strip takes its width and one more gap.
const ROW_BASE: f32 = 14. + 18. + 48. + 104. + 12. + 3. * ROW_GAP;
/// A pill's padding and hairline, beyond its text.
const PILL_PAD: f32 = 14.;

/// The strip's width when a row's text may have `room` px without it and the widest name (with
/// its pills) needs `need`: the whole 190 px while the name fits beside it, else what the name
/// leaves down to 64 px, else none (None). The name is cut only after the strip has gone.
fn strip_for(room: f32, need: f32) -> Option<f32> {
    let left = room - ROW_GAP - need;
    if left >= STRIP_W {
        Some(STRIP_W)
    } else if left >= STRIP_MIN {
        Some(left.floor())
    } else {
        None
    }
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
    let forced = t.forced.then(|| L("forced", "вне очереди").to_owned());
    let pills: f32 = forced
        .iter()
        .chain(t.category.iter())
        .chain(t.tags.iter())
        .map(|s| 7. + PILL_PAD + text_width(window, s, crate::theme::fs(10.5), FontWeight::NORMAL))
        .sum();
    name + pills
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

/// The ways to shorten a line for [`fit_story`], the longest first.
fn story_cuts(story: &str) -> Vec<String> {
    let mut ends: Vec<usize> = [" · ", ", "]
        .iter()
        .flat_map(|sep| story.match_indices(sep).map(|(i, sep)| i + sep.len()))
        .collect();
    ends.sort_unstable_by(|a, b| b.cmp(a));
    ends.into_iter().map(|i| format!("{}…", &story[..i])).collect()
}

/// How full a row's strip is without a piece map: how far the check or the move of the files is,
/// else the share of the wanted bytes here.
fn fill_of(t: &Torrent) -> f32 {
    if t.share_is_of_files() {
        return t.check_fraction.unwrap_or(0.);
    }
    if t.selected_bytes > 0 {
        t.progress_bytes as f32 / t.selected_bytes as f32
    } else {
        0.
    }
}

/// The number of a row: the copies given away of what is whole, else how much is here (or how far
/// its check is). A dash while its files wait for a check: the percent would be the one it had
/// before, or 0 %.
fn row_figure(t: &Torrent) -> String {
    let (share, seed) = share_of(t);
    let shares_now = !t.state.on_files() && (t.kind == Kind::Air || t.finished || seed.is_some());
    if shares_now {
        ratio(copies(t))
    } else if share_unknown(t) {
        "—".to_owned()
    } else {
        percent(share)
    }
}

/// Its strip is the road of copies: everything in Air, and a download that is here in full and
/// gives itself away. One that its limit has stopped keeps the full bar of what is done.
fn gives(t: &Torrent) -> bool {
    let files = t.state.on_files();
    if t.kind == Kind::Air {
        t.state != StateName::Checking
    } else {
        t.finished && !files && !matches!(t.state, StateName::Done | StateName::Error)
    }
}

pub(super) fn progress_title(t: &Torrent) -> String {
    // A check is no share of the pieces here: its line says how far it is, or why it waits.
    if t.state.on_files() || share_unknown(t) {
        return crate::present::line(t, None);
    }
    let (share, seed) = share_of(t);
    let limit = t.ratio_limit.unwrap_or(0.0) as f64;
    match seed {
        Some(_) => match lang() {
            Lang::En => format!("Shared {} of {}", ratio(copies(t)), ratio(limit)),
            Lang::Ru => format!("Роздано {} из {}", ratio(copies(t)), ratio(limit)),
        },
        None => match lang() {
            Lang::En => format!("{} of the pieces are here", percent(share)),
            Lang::Ru => format!("Есть {} кусков", percent(share)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_shortened_by_whole_facts_and_at_commas() {
        assert_eq!(
            story_cuts("скачано · раздаём до 2,0×, сейчас 0,08× · 2 пира"),
            [
                "скачано · раздаём до 2,0×, сейчас 0,08× · …",
                "скачано · раздаём до 2,0×, …",
                "скачано · …",
            ]
        );
        assert!(story_cuts("на паузе").is_empty());
    }

    /// Round 13, «Полоса уступает»: the strip shrinks to 64 px as the names need, then goes;
    /// only then is a name cut.
    #[test]
    fn the_strip_gives_way_before_a_name_is_cut() {
        assert_eq!(strip_for(800., 300.), Some(STRIP_W), "room for both");
        assert_eq!(strip_for(400., 250.), Some(137.), "what the name leaves");
        assert_eq!(strip_for(327., 250.), Some(STRIP_MIN));
        assert_eq!(strip_for(326., 250.), None, "narrower than 64 px: gone");
        // Tablo at 960×640 with the details open leaves the list about 560 px: names up to
        // ~240 px keep a short strip.
        assert!(strip_for(560. - ROW_BASE, 240.).is_some());
        assert_eq!(strip_for(0., 0.), None);
    }
}
