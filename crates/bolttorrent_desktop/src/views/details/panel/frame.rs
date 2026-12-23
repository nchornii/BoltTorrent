//! The panel itself: which page it shows, its head, its tabs and its foot.

use super::*;
use crate::theme::Words as _;

/// The tabs the panel shows for a torrent: Files only with more than one file, HTTP sources only
/// when it has some (or the user is about to add the first one, from Trackers): a tab most
/// torrents have nothing in took the words from all the others.
pub fn shown_tabs(files: Option<usize>, sources: bool) -> Vec<DetailsTab> {
    DetailsTab::SHOWN
        .into_iter()
        .filter(|&k| k != DetailsTab::Files || files.is_some_and(|n| n > 1))
        .filter(|&k| k != DetailsTab::Sources || sources)
        .collect()
}

/// How wide the strip of these tabs is with `gap` between them.
pub(super) fn strip_width(tabs: &[(DetailsTab, f32)], gap: f32) -> f32 {
    tabs.iter().map(|t| t.1).sum::<f32>() + gap * tabs.len().saturating_sub(1) as f32
}

/// The tabs that stay in the strip of a column too narrow for all of them, in the strip's order:
/// the open one and, of the others, the most wanted that fit beside «Ещё».
pub(super) fn tabs_beside_more(
    tabs: &[(DetailsTab, f32)],
    open: DetailsTab,
    gap: f32,
    more: f32,
    room: f32,
) -> Vec<DetailsTab> {
    /// From the most wanted to the least.
    const WANTED: [DetailsTab; 7] = [
        DetailsTab::Overview,
        DetailsTab::Files,
        DetailsTab::Options,
        DetailsTab::Peers,
        DetailsTab::Trackers,
        DetailsTab::Journal,
        DetailsTab::Sources,
    ];
    let width = |k: DetailsTab| tabs.iter().find(|t| t.0 == k).map(|t| t.1 + gap);
    let mut left = room - more - width(open).unwrap_or(0.);
    let mut kept = vec![open];
    for k in WANTED.into_iter().filter(|k| *k != open) {
        if let Some(w) = width(k).filter(|w| *w <= left) {
            left -= w;
            kept.push(k);
        }
    }
    tabs.iter().map(|t| t.0).filter(|k| kept.contains(k)).collect()
}

impl DetailsView {
    /// The panel follows the selection and its tab: a new torrent loads afresh (the file list
    /// too, to know whether Files has a tab), a new tab restarts the loads.
    fn follow_panel(&mut self, want: Option<String>, tab: DetailsTab, cx: &mut Context<Self>) {
        if !self.panel {
            self.panel = true;
            // From the drawer or the pane: the loads start over in the panel's way.
            self.hash = None;
        }
        if want != self.hash {
            self.save_boxes(cx);
            self.hash = want;
            self.reset_for_torrent();
            self.tab = tab;
            self.scroll.set_offset(point(px(0.), px(0.)));
            if self.hash.is_some() {
                self.restart(cx);
                self.load_info(cx);
                if tab != DetailsTab::Files {
                    self.reload_files(cx);
                }
            }
        } else if self.tab != tab {
            self.set_tab(tab, cx);
        }
    }

    /// Turns the panel to a tab, for this torrent and the next ones.
    fn panel_to(&mut self, tab: DetailsTab, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.panel_tab = tab;
            cx.notify();
        });
        self.set_tab(tab, cx);
    }

    /// Turns to a tab wherever the details are drawn.
    pub(in crate::views::details) fn turn_to(&mut self, tab: DetailsTab, cx: &mut Context<Self>) {
        if self.panel {
            self.panel_to(tab, cx);
        } else if self.docked {
            // Classic's pane and the details' own window show the model's tab.
            let tab = crate::model::PaneTab::of(tab);
            self.model.update(cx, |m, cx| m.set_pane_tab(tab, cx));
        } else {
            self.set_tab(tab, cx);
        }
    }

    pub(in crate::views::details) fn render_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.docked = true;
        if super::super::many::panel_speaks_of_many(self.model.read(cx)) {
            return self.render_many(window, cx);
        }
        let (t, tab) = {
            let m = self.model.read(cx);
            (m.selected_torrent().cloned(), m.panel_tab)
        };
        let want = t.as_ref().map(|t| t.info_hash.clone());
        let files_n = self.files.as_ref().map(Vec::len);
        let tabs = t.as_ref().map_or_else(
            || shown_tabs(files_n, false),
            |t| tabs_of(t, files_n, self.has_sources(t)),
        );
        // A tab the torrent has not got (Files of a single file) shows the Overview.
        let tab = if tabs.contains(&tab) || (files_n.is_none() && tab == DetailsTab::Files) {
            tab
        } else {
            DetailsTab::Overview
        };
        self.follow_panel(want, tab, cx);
        let Some(t) = t else {
            return div().size_full().into_any_element();
        };
        let mut p = theme::colors(cx);
        (p.k, p.k_ink) = p.accent(t.kind);
        self.measure_room(window, cx);

        // Asked for while it shows already: it lights up once and fades.
        let called = self.model.read(cx).details_called;
        let called = (called > 0 && !cx.reduce_motion()).then(|| {
            div()
                .absolute()
                .inset_0()
                .rounded(theme::r(18.))
                .bg(p.text.opacity(0.10))
                .with_animation(
                    ("panel-called", called),
                    gpui_kit::Animation::new(std::time::Duration::from_millis(600)),
                    |d, v| d.opacity((1. - v).powi(2)),
                )
        });

        let frame = self.panel_frame(&p, cx);
        self.panel_page(frame, &t, &tabs, &p, window, cx)
            .children(called)
            .into_any_element()
    }

    /// All of one torrent in `frame`: the column's card, or the drawer where there is no column.
    pub(in crate::views::details) fn panel_page(
        &mut self,
        frame: Stateful<Div>,
        t: &Torrent,
        tabs: &[DetailsTab],
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if self.tab == DetailsTab::Options {
            self.fill_inputs(t, window, cx);
            self.take_rename(t, window, cx);
        } else if self.tab == DetailsTab::Trackers || self.tab == DetailsTab::Files {
            self.ensure_inputs(window, cx);
        }
        if std::mem::take(&mut self.clear_trackers_box)
            && let Some(i) = &self.inputs
        {
            i.trackers
                .update(cx, |s, cx| s.set_value(String::new(), window, cx));
        }

        let cause = if self.tab == DetailsTab::Overview { self.cause(t, cx) } else { None };
        let body = match self.tab {
            DetailsTab::Overview if t.direct.is_some() => {
                let d = t.direct.clone().unwrap_or_default();
                self.file_overview(t, &d, p, window, cx)
            }
            DetailsTab::Overview => self.panel_overview(t, cause.as_ref(), p, window, cx),
            DetailsTab::Journal => self.render_log(t, p, window, cx),
            DetailsTab::Files => self.render_files(t, window, p, cx),
            DetailsTab::Peers => self.panel_peers(t, window, p, cx),
            DetailsTab::Trackers => self.render_trackers(t, window, p, cx),
            DetailsTab::Options => self.render_options(t, window, p, cx),
            DetailsTab::Sources => self.render_sources(t, window, p, cx),
        };
        let files_apply = (self.tab == DetailsTab::Files)
            .then(|| self.render_files_apply(t, p, cx))
            .flatten();
        let head = self.log_head(p, window, cx);
        frame
            .child(self.panel_top(t, cause.is_some(), p, window, cx))
            .child(self.panel_tabs(t, tabs, window, p, cx))
            .children(head)
            .child(self.panel_scroll(body, p, cx))
            .children(files_apply)
            .child(self.panel_foot(t, p, window, cx))
    }

    /// Esc closes an open select or a menu first, then leaves a text box (Options puts back what
    /// was there); after that it is the window's: the selection goes, or the drawer.
    pub(in crate::views::details) fn esc_in_panel(
        &mut self,
        _: &crate::app::CloseTop,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.popup.is_some() {
            self.close_select();
            cx.notify();
        } else if !self.close_peer_menu(cx)
            && !self.close_comment_menu(cx)
            && !self.close_file_menu(cx)
            && !self.drop_picked_files(cx)
            && !self.esc_in_field(window, cx)
        {
            cx.propagate();
        }
    }

    /// How much room the column has: its width less the panel's hairlines and padding.
    pub(in crate::views::details) fn measure_room(&mut self, window: &Window, cx: &Context<Self>) {
        let column = self.model.read(cx).prefs.layout.tablo.inspector_width(
            crate::chrome::room(window).width.as_f32(),
            crate::layout::LIST_MIN,
        );
        self.room = Some(column - 2. - 32.);
    }

    /// The card everything of the panel stands in.
    pub(in crate::views::details) fn panel_frame(&self, p: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("panel")
            .relative()
            // A click in the panel gives it the focus (not the window's root), so Esc reaches
            // its open select or peer menu first, and ↑ ↓ still move through the list.
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let down = match e.keystroke.key.as_str() {
                    "down" => true,
                    "up" => false,
                    _ => return,
                };
                let m = &e.keystroke.modifiers;
                let plain = !(m.shift || m.control || m.alt || m.platform);
                let ours = this.focus.is_focused(window) || this.tabs_focus.is_focused(window);
                if plain && ours && this.popup.is_none() {
                    cx.stop_propagation();
                    this.model.update(cx, |_, cx| {
                        cx.emit(crate::views::list::StepList(down))
                    });
                }
            }))
            .size_full()
            .col()
            .overflow_hidden()
            .rounded(theme::r(18.))
            .bg(p.bg_2)
            .border_1()
            .border_color(p.line)
            .text_size(theme::fs(13.))
            .on_action(cx.listener(Self::esc_in_panel))
    }

    /// What scrolls between the panel's head and its foot.
    pub(in crate::views::details) fn panel_scroll(
        &self,
        body: impl IntoElement,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .col()
            .child(
                div()
                    .id("panel-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .key_scroll(&self.scroll)
                    .pb(px(22.))
                    .child(body),
            )
            .children(crate::views::dialogs::scroll_thumb(&self.scroll, p.line_2))
            .children(self.log_newest(p, cx))
    }

    /// `told`: the plate under the tabs says why it stands, so the status line does not.
    fn panel_top(
        &mut self,
        t: &Torrent,
        told: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let air = t.kind == Kind::Air;
        let what = t
            .category
            .clone()
            .unwrap_or_else(|| content_word(t.content).to_owned());
        // The panel is called as the command that opens it («Подробнее»). Only seeding through a
        // VPN is worth naming: the rest is as in any client.
        let eyebrow = format!(
            "{}{} · {}",
            L("DETAILS", "ПОДРОБНЕЕ"),
            if air { L(" · AIR", " · ЭФИР") } else { "" },
            what.to_uppercase()
        );
        let place = {
            let m = self.model.read(cx);
            crate::views::list::sort::queue_numbers(&m.list_torrents())
                .into_iter()
                .find(|(h, _)| *h == t.info_hash)
                .map(|(_, n)| n)
        };
        let (dot, glow, word, mut rest) = status(t, place, p);
        let red = t.error.is_some();
        let stands = matches!(t.state, StateName::Paused | StateName::Queued | StateName::WaitingNetwork)
            || t.check_waits()
            || t.state == StateName::Downloading && t.down_bps == 0;
        // An error has its plate there, with all of its words.
        if self.tab == DetailsTab::Overview && red || told && stands {
            rest.clear();
        }
        // What follows the state's word goes to a line of its own where the whole status would be
        // cut on one ("· в очереди пров…"); once it did for this torrent in this room, it stays.
        let split = self.room.is_some_and(|room| {
            let key = (t.info_hash.clone(), room.to_bits());
            if self.status_split.as_ref() == Some(&key) {
                return true;
            }
            let size = theme::fs(12.5);
            let one_line = STATUS_DOT + 2. * STATUS_GAP
                + text_width(window, &word, size, FontWeight::SEMIBOLD)
                + figures_width(window, &format!("· {rest}"), size, FontWeight::NORMAL);
            // Each of the two is laid out in whole pixels.
            let split = !rest.is_empty() && one_line + 2. > room;
            if split {
                self.status_split = Some(key);
            }
            split
        });

        // The big figure: the copies given away, or the share while it downloads, or while its
        // files are checked or moved. A dash for a share that waits for a check: the one it had
        // would read as found, 0 % as lost.
        let unknown = crate::present::share_unknown(t);
        let checking = t.share_is_of_files() && !unknown;
        let share_view = checking || (!air && !t.finished);
        let file = t.direct.is_some();
        let (digits, unit) = if file && t.finished {
            split_sign(&percent(1.))
        } else if share_view && unknown {
            ("—".to_owned(), String::new())
        } else if share_view {
            let f = if checking {
                f64::from(t.check_fraction.unwrap_or(0.))
            } else {
                t.progress_bytes as f64 / t.selected_bytes.max(1) as f64
            };
            // Rounded as the row does it: 41 % there is 41 % here.
            split_sign(&percent(f))
        } else {
            split_sign(&ratio(copies(t)))
        };
        let peers_word = crate::i18n::plural(
            u64::from(t.peers_connected),
            ["peer", "peers"],
            ["пир", "пира", "пиров"],
        );
        let size = bytes(t.selected_bytes);
        let fetches = share_view && !checking && !unknown;
        let mut facts: Vec<(String, String)> = Vec::new();
        if fetches {
            // What a person opens the panel for stands first: how long still.
            if let Some(eta) = t.eta_secs.filter(|_| t.down_bps > 0) {
                facts.push((crate::format::eta(eta), L("left", "осталось").to_owned()));
            }
            let of = Lf!("of {size}", "из {size}");
            facts.push((bytes(t.progress_bytes), of));
        } else {
            // While the files of a download are checked nothing of its upload is asked about.
            if file && !t.finished {
                facts.push((bytes(t.progress_bytes), L("so far", "скачано").to_owned()));
            } else if air || t.finished && !file {
                facts.push((bytes(t.uploaded_bytes), L("sent", "отдано").to_owned()));
            }
            if !file || t.finished {
                facts.push((size, L("size", "размер").to_owned()));
            }
        }
        if !file {
            facts.push((t.peers_connected.to_string(), peers_word.to_owned()));
        }
        // The dash is dim: there is no figure to read, and in white it looked like an empty bar.
        let ink = if share_view && unknown { p.text_3 } else { p.text };
        let figures = head_figures(digits, unit, ink, facts, self.room, p, window, cx);

        div()
            .flex_shrink_0()
            .pt(px(15.))
            .px(px(16.))
            .col()
            .gap(px(8.))
            .child(
                div()
                    .row(2.)
                    .child(
                        div()
                            .rest()
                            .truncate()
                            .text_size(theme::fs(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_3)
                            .child(eyebrow),
                    )
                    // The drawer lies over the list for a moment: a window of its own is the
                    // column's.
                    .when(self.panel, |d| d.child(
                        ib(
                            "panel-detach".into(),
                            "external-link",
                            L("Open in a window of its own", "Открыть в отдельном окне"),
                            p,
                        )
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.defer(|cx| {
                                crate::views::popout::toggle(cx, crate::layout::Panel::Details)
                            });
                        })),
                    ))
                    .child(
                        ib(
                            "panel-close".into(),
                            "x",
                            if self.panel {
                                L("Back to the tab's overview (Esc)", "Снять выбор (Esc)")
                            } else {
                                L("Close (Esc)", "Закрыть (Esc)")
                            },
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let column = this.panel;
                            this.model.update(cx, |m, cx| {
                                if column {
                                    m.select(None, cx);
                                } else {
                                    m.open_details(None, None, cx);
                                }
                            });
                        })),
                    ),
            )
            .child(
                div()
                    .id("panel-name")
                    .text(17., 21.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(t.name.clone())
                    .tooltip(ui::tip(t.name.clone())),
            )
            .child({
                let first = div()
                    .flex()
                    .items_center()
                    .gap(px(STATUS_GAP))
                    .min_w_0()
                    .child(crate::motion::status_dot(STATUS_DOT, dot, glow))
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if red { p.red } else { p.text })
                            .whitespace_nowrap()
                            .child(word),
                    );
                // On a line of its own it may take two: words, not only figures, stand here.
                let rest_el = (!rest.is_empty()).then(|| {
                    div()
                        .debug_selector(|| "panel-status-rest".to_owned())
                        .min_w_0()
                        .map(|d| if split { d.line_clamp(2).text_ellipsis() } else { d.truncate() })
                        .font_features(theme::tnum())
                        .child(rest.clone())
                });
                let tip = crate::stops::hint(t).unwrap_or_else(|| rest.clone());
                div()
                    .id("panel-status")
                    .col()
                    .gap(px(2.))
                    .min_w_0()
                    .text(12.5, 16.)
                    .text_color(p.text_2)
                    .map(|d| {
                        if split {
                            // Under the word, past the dot.
                            d.child(first).children(
                                rest_el.map(|r| r.pl(px(STATUS_DOT + STATUS_GAP))),
                            )
                        } else {
                            d.child(first.when_some(rest_el, |f, r| {
                                f.child(
                                    div()
                                        .flex()
                                        .min_w_0()
                                        .child(div().flex_shrink_0().child("·\u{a0}"))
                                        .child(r),
                                )
                            }))
                        }
                    })
                    .when(!tip.is_empty(), |d| d.tooltip(ui::tip(tip)))
            })
            .child(figures.mt(px(4.)))
            .into_any_element()
    }

    fn panel_tabs(
        &self,
        t: &Torrent,
        tabs: &[DetailsTab],
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.tabs_focus.is_focused(window);
        let shown = tabs.to_vec();
        let files_n = self.files.as_ref().map(Vec::len);
        let bad = t.trackers.iter().any(|x| x.error.is_some());
        // The peers are counted at the top already; a tracker in trouble gets a mark.
        let mark = |k: DetailsTab, counts: bool| -> Option<(String, bool)> {
            match k {
                DetailsTab::Trackers if bad => Some(("!".into(), true)),
                DetailsTab::Files if counts => files_n.map(|n| (n.to_string(), false)),
                _ => None,
            }
        };
        let (name_size, mark_size) = (theme::fs(12.5), theme::fs(11.));
        let more = L("More", "Ещё");
        let word = |s: &str, w: &Window| text_width(w, s, name_size, FontWeight::MEDIUM);
        let widths = |counts: bool| -> Vec<(DetailsTab, f32)> {
            let of = |k: DetailsTab, w: &Window| {
                let mark = mark(k, counts)
                    .map(|(s, _)| 5. + figures_width(w, &s, mark_size, FontWeight::NORMAL));
                word(super::super::tab_name(k), w) + mark.unwrap_or(0.)
            };
            tabs.iter().map(|k| (*k, of(*k, window))).collect()
        };
        // «Ещё», its arrow, and the mark of a tracker that may be under it.
        let bang = if bad { 5. + text_width(window, "!", mark_size, FontWeight::NORMAL) } else { 0. };
        let more_w = word(more, window) + 3. + theme::icon_size(12.) + bang;
        let room = self.room.unwrap_or(f32::MAX);
        // With less room the files' count goes and the gaps close up; then the tabs asked for
        // least often go under «Ещё». The words stay words, and the open one is always there.
        let (full, plain) = (widths(true), widths(false));
        let (counts, gap, kept) = if strip_width(&full, 13.) <= room {
            (true, 13., tabs.to_vec())
        } else if strip_width(&plain, 10.) <= room {
            (false, 10., tabs.to_vec())
        } else {
            (false, 12., tabs_beside_more(&plain, self.tab, 12., more_w, room))
        };
        let mut strip = div()
            .id("panel-tabs")
            .track_focus(&self.tabs_focus)
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let right = match e.keystroke.key.as_str() {
                    "right" => true,
                    "left" => false,
                    _ => return,
                };
                cx.stop_propagation();
                let next = super::super::step_tab(&shown, this.tab, right);
                this.turn_to(next, cx);
            }))
            .flex_shrink_0()
            // 12 px over the words, 4 of them inside: the keyboard's ring stands there.
            .mt(px(8.))
            .pt(px(4.))
            .px(px(16.))
            .border_b_1()
            .border_color(p.line)
            .flex()
            .gap(px(gap))
            .overflow_x_scroll();
        let item = |id: SharedString, on: bool| {
            let (hover, line) = (p.text, p.line_2);
            div()
                .id(id)
                .flex_shrink_0()
                .pb(px(8.))
                .mb(px(-1.))
                .flex()
                .items_baseline()
                .gap(px(5.))
                .whitespace_nowrap()
                .text_size(name_size)
                .line_height(theme::fs(15.))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .border_b_2()
                .hover(move |s| s.text_color(hover))
                .map(|this| {
                    if on {
                        this.text_color(p.text).border_color(p.k)
                    } else {
                        this.text_color(p.text_3)
                            .border_color(gpui_kit::transparent_black())
                            .active(move |s| s.text_color(hover).border_color(line))
                    }
                })
        };
        let note = |(text, err): (String, bool)| {
            div()
                .text_size(mark_size)
                .font_features(theme::tnum())
                .text_color(if err { p.red } else { p.text_3 })
                .child(text)
        };
        for k in kept.iter().copied() {
            let on = self.tab == k;
            strip = strip.child(
                item(SharedString::from(format!("panel-tab-{k:?}")), on)
                    .debug_selector(move || format!("panel-tab-{k:?}"))
                    .children(theme::tab_wash(on && focused))
                    .child(super::super::tab_name(k))
                    .children(mark(k, counts).map(note))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&this.tabs_focus, cx);
                        this.turn_to(k, cx);
                    })),
            );
        }
        let under: Vec<DetailsTab> = tabs.iter().copied().filter(|k| !kept.contains(k)).collect();
        if !under.is_empty() {
            let open = self.popup == Some(Popup::MoreTabs);
            let trigger = item("panel-tab-more".into(), false)
                .debug_selector(|| "panel-tab-more".into())
                .when(open, |d| d.text_color(p.text))
                .child(
                    div()
                        .row(3.)
                        .child(more)
                        .child(theme::icon_inherit(glyph::CHEVRON_DOWN, 12.)),
                )
                .children((bad && under.contains(&DetailsTab::Trackers)).then(|| note(("!".into(), true))));
            let choices = under
                .iter()
                .map(|k| {
                    let name = super::super::tab_name(*k);
                    let label = match mark(*k, true) {
                        Some((s, true)) => format!("{name} {s}"),
                        Some((s, false)) => format!("{name} · {s}"),
                        None => name.to_owned(),
                    };
                    (label, false)
                })
                .collect();
            let pick: OnPick = Rc::new(move |this: &mut Self, i: usize, cx: &mut Context<Self>| {
                if let Some(k) = under.get(i) {
                    this.turn_to(*k, cx);
                }
            });
            let top = theme::fs(15.).as_f32() + 12.;
            strip = strip.child(self.with_choices(
                "panel-tab-more",
                trigger,
                (120., top, false),
                Popup::MoreTabs,
                choices,
                pick,
                window,
                p,
                cx,
            ));
        }
        strip.into_any_element()
    }

    /// The foot: round buttons, the wide one ([`MainAct`]) and «⋯». A finished download that
    /// stands opens its folder with the wide button, so its round ones are ▷, which seeds on, the
    /// player (when there is something to play) and ↻; elsewhere they are the folder and the
    /// player (a download that plays) or ↻. ▷ is «go on» everywhere, the player has a clapperboard.
    /// In a column too narrow for the wide button's words the round ones go from the right:
    /// «⋯» has them all.
    fn panel_foot(
        &self,
        t: &Torrent,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let act = MainAct::of(t);
        let h = t.info_hash.clone();
        let playable = crate::views::list::menu::playable(t);
        let folder_btn = |id: String, folder: String, cx: &mut Context<Self>| {
            round(id, glyph::FOLDER_OPEN, p)
                .tooltip(ui::tip(L("Open folder", "Открыть папку")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let f = folder.clone();
                    this.fire(
                        L("Couldn't open the folder", "Не удалось открыть папку"),
                        move |b| b.reveal(&f),
                        cx,
                    );
                }))
        };
        let play_btn = |h: String, tip: &str, cx: &mut Context<Self>| {
            round(format!("panel-play-{h}"), glyph::PLAYER, p)
                .debug_selector(|| "panel-play".into())
                .tooltip(ui::tip(tip.to_owned()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L("Couldn't start the player", "Не удалось открыть плеер"),
                        move |b| b.open_in_player(&h, None),
                        cx,
                    );
                }))
        };
        let check_btn = |h: String, cx: &mut Context<Self>| {
            round(format!("panel-check-{h}"), glyph::RECHECK, p)
                .tooltip(ui::tip(L("Check the files", "Проверить файлы")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L("Couldn't start the check", "Не удалось начать проверку"),
                        move |b| b.recheck(&h),
                        cx,
                    );
                }))
        };
        let mut rounds = Vec::new();
        if t.direct.is_some() {
            // Nothing to check and nothing to seed.
            if act != MainAct::OpenFolder {
                rounds.push(folder_btn(format!("panel-folder-{h}"), t.folder.clone(), cx));
            }
            if playable {
                rounds.push(play_btn(h.clone(), L("Play in your player", "Смотреть в плеере"), cx));
            }
        } else if act == MainAct::OpenFolder {
            let hs = h.clone();
            rounds.push(
                round(format!("panel-seed-{h}"), glyph::PLAY, p)
                    .debug_selector(|| "panel-seed".into())
                    .tooltip(ui::tip(crate::views::list::menu::pause_label(t)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        crate::views::list::actions::set_paused(&this.model, vec![hs.clone()], false, cx);
                    })),
            );
            if playable {
                rounds.push(play_btn(
                    h.clone(),
                    L("Play in your player", "Смотреть в плеере"),
                    cx,
                ));
            }
            rounds.push(check_btn(h.clone(), cx));
        } else {
            rounds.push(folder_btn(
                format!("panel-folder-{h}"),
                t.folder.clone(),
                cx,
            ));
            rounds.push(if t.kind == Kind::Intake && playable {
                play_btn(
                    h.clone(),
                    L("Play while it downloads", "Смотреть, пока качается"),
                    cx,
                )
            } else {
                check_btn(h.clone(), cx)
            });
        }

        let whole = match act {
            MainAct::Pause => L("Pause", "Пауза"),
            MainAct::Resume => L("Resume", "Продолжить"),
            MainAct::OpenFolder => L("Open folder", "Открыть папку"),
            MainAct::Mend | MainAct::Again => Self::mend_label(t),
            MainAct::Rest => crate::views::dialogs::use_folder::rest_label(),
        };
        // The same in fewer words, for a column too narrow for all of them.
        let short = match act {
            MainAct::Mend | MainAct::Again => super::super::mend_short(t),
            MainAct::Rest => crate::views::dialogs::use_folder::short_rest_label(),
            _ => whole,
        };
        // Its sign, gap and padding beside the words; 46 px a round button.
        let face = if matches!(act, MainAct::Pause | MainAct::Resume) {
            PLAYER_FACE
        } else {
            16. + 7. + 24.
        };
        let room = self.room.unwrap_or(f32::MAX);
        let wide = |s: &str| text_width(window, s, theme::fs(13.), FontWeight::BOLD) + face;
        let label = if wide(whole) + 4. > room - 46. { short } else { whole };
        let words = wide(label);
        while !rounds.is_empty() && words > room - 46. * (rounds.len() + 1) as f32 {
            rounds.pop();
        }
        // What a pause would stop, where there is room for it: the speed now.
        let now = if t.kind == Kind::Intake && !t.finished {
            (t.down_bps, "↓")
        } else {
            (t.up_bps, "↑")
        };
        let tail = (act == MainAct::Pause && now.0 > 0)
            .then(|| format!("{} {}", now.1, speed(now.0)))
            .filter(|s| {
                let w = figures_width(window, s, theme::fs(12.), FontWeight::MEDIUM) + 12.;
                words + w <= room - 46. * (rounds.len() + 1) as f32
            });
        let wide = main_button(format!("panel-pause-{h}"), act, label, tail, p)
            .when(label != whole, |d| d.tooltip(ui::tip(whole)));
        let wide = match act {
            MainAct::Mend | MainAct::Again => {
                let t2 = t.clone();
                wide.debug_selector(|| "panel-mend".into())
                    .on_click(cx.listener(move |this, _, _, cx| this.mend(&t2, cx)))
            }
            MainAct::OpenFolder => {
                let f = t.folder.clone();
                wide.debug_selector(|| "panel-open".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let f = f.clone();
                        this.fire(
                            L("Couldn't open the folder", "Не удалось открыть папку"),
                            move |b| b.reveal(&f),
                            cx,
                        );
                    }))
            }
            MainAct::Rest => {
                let hr = h.clone();
                wide.debug_selector(|| "panel-rest".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let h = hr.clone();
                        this.model.update(cx, |m, cx| {
                            crate::views::dialogs::use_folder::download_rest(m, h, cx)
                        });
                    }))
            }
            MainAct::Pause | MainAct::Resume => {
                let (hp, paused) = (h.clone(), act == MainAct::Resume);
                wide.debug_selector(|| "panel-pause".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                    crate::views::list::actions::set_paused(&this.model, vec![hp.clone()], !paused, cx);
                }))
            }
        };

        let (hm, hk) = (h.clone(), h.clone());
        div()
            .flex_shrink_0()
            .pt(px(10.))
            .pb(px(14.))
            .px(px(16.))
            .row(6.)
            .border_t_1()
            .border_color(p.line)
            .children(rounds)
            .child(wide)
            .child(
                round(format!("panel-more-{h}"), glyph::MORE, p)
                    .tooltip(ui::tip(L("More", "Ещё")))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let h = hm.clone();
                            let at = ev.position;
                            this.model
                                .update(cx, |_, cx| cx.emit(UiEvent::RowMenu(h, at)));
                        }),
                    )
                    // The pointer opened it as it went down; Enter and Space come as a click.
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        if matches!(ev, ClickEvent::Keyboard(_)) {
                            let (h, at) = (hk.clone(), ev.position());
                            this.model
                                .update(cx, |_, cx| cx.emit(UiEvent::RowMenu(h, at)));
                        }
                    })),
            )
            .into_any_element()
    }

    /// The column at its narrowest (a window near its smallest size).
    pub(in crate::views::details) fn tight(&self) -> bool {
        self.room.is_some_and(|r| r < 270. * text_scale())
    }
}
