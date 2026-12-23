//! The list «Что починить» and the badge that opens it.

use super::*;
use crate::theme::Words as _;

/// What the badge says: how many, and whether any of them is red.
pub fn tally(m: &AppModel) -> (usize, bool) {
    let all = of(m);
    (all.len(), all.iter().any(|x| x.red))
}

/// «5 ошибок».
pub fn count_text(n: usize) -> String {
    format!(
        "{n} {}",
        plural(
            n as u64,
            ["problem", "problems"],
            ["ошибка", "ошибки", "ошибок"]
        )
    )
}

pub fn badge_tip(n: usize) -> String {
    Lf!("{problems}: what to fix and how", "{problems}: что починить и как", problems = count_text(n))
}

/// The badge's red, or amber when nothing stands: its words, its ground and its edge.
pub fn badge_colors(red: bool, p: &Palette) -> (Hsla, Hsla, Hsla) {
    let c = if red { p.red } else { p.amber };
    (c, soft(c, p), c.opacity(0.4))
}

fn soft(c: Hsla, p: &Palette) -> Hsla {
    c.opacity(if p.dark { 0.13 } else { 0.10 })
}

/// Put in the badge (which is `relative`): remembers where it stands, for the list to hang from.
pub fn badge_probe(m: &AppModel) -> impl IntoElement + use<> {
    let at = m.fixes_at.clone();
    canvas(
        move |b, window, _| {
            if at.get() != Some(b) {
                at.set(Some(b));
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .cover()
}

/// A press on the badge: opens the list, or closes it.
pub fn press_badge(m: &mut AppModel, e: &ClickEvent, cx: &mut Context<AppModel>) {
    // The same press, going down, has just closed the list (it was beside it).
    let shut = m.fixes_shut_at.take();
    if let ClickEvent::Mouse(c) = e
        && shut == Some(c.down.position)
    {
        return;
    }
    let open = !m.fixes_open;
    m.open_fixes(open, cx);
}

/// The list's width, and the room it leaves at the window's edges.
const WIDTH: f32 = 470.;

const EDGE: f32 = 8.;

/// Between the badge and the list.
const GAP: f32 = 6.;

pub struct FixesView {
    pub(super) model: Entity<AppModel>,
    focus: FocusHandle,
    pub(super) back: Option<FocusHandle>,
    open: bool,
    presence: motion::Presence,
    /// What it showed last, to leave the way it was: what counts, and what is hidden.
    pub(super) last: (Vec<Fix>, Vec<Fix>),
    scroll: ScrollHandle,
    pub(super) free: HashMap<String, u64>,
    /// Asks for the free space while the list is open.
    poll: Option<Task<()>>,
}

impl FixesView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, model, cx| {
            // Everything mended, or a dialog over it (a button of its own opens Settings).
            let m = model.read(cx);
            let empty = || of(m).is_empty() && !(m.fixes_hidden && !hidden(m).is_empty());
            if m.fixes_open && (m.modal_open() || empty()) {
                model.update(cx, |m, cx| m.open_fixes(false, cx));
            }
            cx.notify();
        })
        .detach();
        Self {
            model,
            focus: cx.focus_handle(),
            back: None,
            open: false,
            presence: motion::Presence::default(),
            last: Default::default(),
            scroll: ScrollHandle::new(),
            free: HashMap::new(),
            poll: None,
        }
    }

    /// The focus goes into the list while it is open, and back when it closes, unless a press
    /// took it elsewhere.
    fn sync(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if open == self.open {
            return;
        }
        self.open = open;
        if open {
            self.back = window.focused(cx);
            self.scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
            let h = self.focus.clone();
            window.defer(cx, move |window, cx| window.focus(&h, cx));
            self.poll = Some(self.ask_free(cx));
            return;
        }
        self.poll = None;
        let back = self.back.take();
        if self.focus.contains_focused(window, cx)
            && let Some(back) = back
        {
            window.defer(cx, move |window, cx| window.focus(&back, cx));
        }
    }

    fn ask_free(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok((b, folders)) = this.read_with(cx, |this, cx| {
                    let m = this.model.read(cx);
                    let mut folders: Vec<String> = m
                        .snap
                        .as_deref()
                        .map(|s| s.torrents.iter().filter(|t| disk_full(t)))
                        .into_iter()
                        .flatten()
                        .map(|t| t.folder.clone())
                        .collect();
                    folders.dedup();
                    (m.backend(), folders)
                }) else {
                    return;
                };
                for folder in folders {
                    if let Ok(Some(free)) = b.free_space(&folder).await {
                        let _ = this.update(cx, |this, cx| {
                            if this.free.insert(folder, free) != Some(free) {
                                cx.notify();
                            }
                        });
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_secs(10))
                    .await;
            }
        })
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.open_fixes(false, cx));
    }

    /// The torrent of a line: its tab, its row, its details.
    fn show(&mut self, net: Kind, hash: String, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            m.open_fixes(false, cx);
            m.show_torrent_of(net, hash, cx);
        });
    }

    pub(super) fn run(&mut self, what: Act, cx: &mut Context<Self>) {
        let model = self.model.clone();
        match what {
            Act::PickAdapter => model.update(cx, |m, cx| m.pick_adapter(cx)),
            Act::NetworkSettings => model.update(cx, |m, cx| {
                m.open_settings(true, Some(SettingsSection::Network), cx)
            }),
            Act::GuardSettings => model.update(cx, |m, cx| {
                m.settings_start = Some("jump:set-num-DiskGuardMinGb".into());
                m.open_settings(true, Some(SettingsSection::Downloads), cx)
            }),
            Act::RestorePort(net) => {
                model.update(cx, |m, cx| trouble::restore_port(m, net, cx));
            }
            Act::FreePort(air) => model.update(cx, |m, cx| {
                let call = m.backend().set_ports(Some(air), None);
                m.act(
                    L("Couldn't change the port", "Не удалось сменить порт"),
                    call,
                    cx,
                )
                .detach();
            }),
            Act::AskTrackers(list) => model.update(cx, |m, cx| trouble::ask_again(m, list, cx)),
            Act::RemoveTracker(host, list) => {
                model.update(cx, |m, cx| trouble::remove_tracker(m, host, list, cx));
            }
            Act::Mend(hash) => {
                let t = model.read(cx).torrent(&hash).cloned();
                if let Some(t) = t {
                    details::mend(&model, &t, cx);
                }
            }
            Act::MoveFiles(hash) => {
                super::super::dialogs::move_storage_dialog(model, hash, |_: &mut Self, _, _| {}, cx);
            }
            Act::FreeSpace(disk) => model.update(cx, |m, cx| {
                m.open_fixes(false, cx);
                m.open_space(Some(disk), cx);
            }),
            Act::Check(hash) => model.update(cx, |m, cx| {
                let call = m.backend().recheck(&hash);
                m.act(
                    L("Couldn't start the check", "Не удалось начать проверку"),
                    call,
                    cx,
                )
                .detach();
            }),
            Act::Again(hash) => model.update(cx, |m, cx| again::ask(m, hash, cx)),
            Act::Reveal(folder) => model.update(cx, |m, cx| {
                let call = m.backend().reveal(&folder);
                m.act(
                    L("Couldn't open the folder", "Не удалось открыть папку"),
                    call,
                    cx,
                )
                .detach();
            }),
        }
    }

    // ---- drawing -----------------------------------------------------------------------------

    /// `first`: of the first trouble with a main way out. Its button is the bright one; the
    /// others' are plain, or five of them would shout at once.
    fn button(
        &self,
        i: usize,
        j: usize,
        b: &FixAct,
        first: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let clear = gpui_kit::transparent_black();
        let tone = if b.tone == Tone::Main && !first { Tone::Plain } else { b.tone };
        let (bg, fg, hover) = match tone {
            Tone::Main => (
                p.k,
                p.k_ink,
                theme::mix(
                    p.k,
                    if p.dark {
                        gpui_kit::white()
                    } else {
                        gpui_kit::black()
                    },
                    0.88,
                ),
            ),
            Tone::Plain => (p.raise_2, p.text, p.raise_3),
            Tone::Quiet => (clear, p.text, p.raise_2),
        };
        let press = press_shade(bg, hover, p);
        let what = b.act.clone();
        let id = format!("fix-{i}-{j}");
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id.clone())
            .relative()
            .flex_shrink_0()
            .max_w_full()
            .min_h(px(28.))
            .px(px(10.))
            .rounded(theme::r(8.))
            .row(6.)
            .text(12., 16.)
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .bg(bg)
            .text_color(fg)
            .when(tone == Tone::Quiet, |d| {
                d.border_1().border_color(p.line_2)
            })
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(press))
            .child(theme::svg_icon_inherit(b.icon, 16.))
            .child(div().min_w_0().truncate().child(b.label.clone()))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.run(what.clone(), cx)
            }))
            .into_any_element()
    }

    fn line(
        &self,
        i: usize,
        x: &Fix,
        (first, last): (bool, bool),
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = SharedString::from(format!("fix-row-{i}"));
        let tone = if x.red { p.red } else { p.amber };
        let words = div()
            .id(SharedString::from(format!("fix-line-{i}")))
            .debug_selector(move || format!("fix-line-{i}"))
            .relative()
            .col()
            .gap(px(3.))
            .child(
                div()
                    .text(13., 17.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(x.title.clone()),
            )
            .child(
                div()
                    .text(12., 17.)
                    .text_color(p.text_2)
                    .child(x.text.clone()),
            )
            .when_some(x.hash.clone(), |d, h| {
                // The line of one torrent leads to it; the light reaches past the words.
                let (net, hover) = (x.net, p.raise_2);
                d.mx(px(-6.))
                    .px(px(6.))
                    .my(px(-3.))
                    .py(px(3.))
                    .rounded(theme::r(6.))
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover))
                    .tooltip(tip(L("Show this torrent", "Показать эту раздачу")))
                    .on_click(cx.listener(move |this, _, _, cx| this.show(net, h.clone(), cx)))
            });
        let when = x.when.clone().map(|w| {
            div()
                .flex_shrink_0()
                .text(11.5, 17.)
                .font_features(theme::tnum())
                .text_color(p.text_3)
                .whitespace_nowrap()
                .child(w)
        });
        let acts = div().flex().flex_wrap().gap(px(6.)).mt(px(8.)).children(
            x.acts
                .iter()
                .enumerate()
                .map(|(j, b)| self.button(i, j, b, first, p, cx))
                .collect::<Vec<_>>(),
        );
        let aside = div()
            .flex_shrink_0()
            .col()
            .items_end()
            .gap(px(1.))
            .children(when)
            .child(self.hide_button(i, x, row.clone(), p, cx));
        div()
            .group(row)
            .flex()
            .items_start()
            .gap(px(11.))
            .py(px(10.))
            .when(!last, |d| d.border_b_1().border_color(p.line))
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(28.))
                    .rounded_full()
                    .middle()
                    .bg(soft(tone, p))
                    .child(theme::svg_icon(x.icon, 16., tone)),
            )
            .child(
                div()
                    .rest()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(11.))
                            .child(div().rest().child(words))
                            .child(aside),
                    )
                    // Under the time too: two long buttons fit side by side.
                    .child(acts),
            )
    }

    /// «Скрыть» under the time of a line: it shows with the pointer over the line, and with Tab.
    fn hide_button(
        &self,
        i: usize,
        x: &Fix,
        row: SharedString,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mute = x.mute.clone();
        quiet_word(format!("fix-hide-{i}"), "eye-off", L("Hide", "Скрыть"), p)
            .h(px(24.))
            .mr(px(-8.))
            .opacity(0.)
            .group_hover(row, |s| s.opacity(1.))
            .focus(|s| s.opacity(1.))
            .tooltip(tip(if for_good(&x.mute) {
                L(
                    "Stop counting this tracker as a problem",
                    "Больше не считать этот трекер ошибкой",
                )
            } else {
                L(
                    "Put it away until it is mended and happens again",
                    "Убрать, пока не починится и не случится снова",
                )
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let mute = mute.clone();
                this.model.update(cx, |m, cx| m.hide_fix(mute, cx));
            }))
            .into_any_element()
    }

    /// The foot of the list: how many are hidden, and, unfolded, each with «Вернуть».
    fn hidden_part(&self, list: &[Fix], p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        if list.is_empty() {
            return None;
        }
        let open = self.model.read(cx).fixes_hidden;
        let head = quiet_word(
            "fixes-hidden".to_owned(),
            if open { "chevron-down" } else { "chevron-right" },
            &hidden_text(list.len()),
            p,
        )
        .ml(px(-8.))
        .on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.model.update(cx, |m, cx| {
                m.fixes_hidden = !m.fixes_hidden;
                cx.notify();
            });
        }));
        let lines = list.iter().enumerate().filter(|_| open).map(|(i, x)| {
            let mute = x.mute.clone();
            div()
                .row(8.)
                .child(
                    div()
                        .rest()
                        .truncate()
                        .text(12., 17.)
                        .text_color(p.text_2)
                        .child(x.title.clone()),
                )
                .child(
                    quiet_word(format!("fix-show-{i}"), "eye", L("Bring back", "Вернуть"), p)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let mute = mute.clone();
                            this.model.update(cx, |m, cx| m.show_fix(&mute, cx));
                        })),
                )
        });
        Some(
            div()
                .col()
                .items_start()
                .py(px(6.))
                .child(head)
                .child(div().w_full().col().children(lines)),
        )
    }

    fn card(
        &self,
        list: &[Fix],
        hidden: &[Fix],
        leaving: bool,
        max_h: f32,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // One network needs no heading: the list's own says how many there are.
        let headed = self.model.read(cx).air_on();
        let names = [
            L("Air · VPN seeding", "Эфир · раздача через VPN"),
            L("Regular network", "Обычная сеть"),
        ];
        let loud = loudest(list);
        let mut body = div().col();
        for (net, name) in [Kind::Air, Kind::Intake].into_iter().zip(names) {
            let n = list.iter().filter(|x| x.net == net).count();
            if n == 0 {
                continue;
            }
            body = body.when(headed, |d| {
                d.child(
                    div()
                        .row(6.)
                        .pt(px(8.))
                        .child(theme::caps(name, p))
                        .child(
                            div()
                                .text_size(theme::fs(10.5))
                                .text_color(p.text_3)
                                .child(n.to_string()),
                        ),
                )
            });
            let of_net = list.iter().enumerate().filter(|(_, x)| x.net == net);
            for (k, (i, x)) in of_net.enumerate() {
                body = body.child(self.line(i, x, (loud == Some(i), k + 1 == n), p, cx));
            }
        }
        let foot = self.hidden_part(hidden, p, cx);
        body = body.children(foot.map(|d| {
            d.when(!list.is_empty(), |d| d.border_t_1().border_color(p.line))
        }));
        let head = div()
            .flex_shrink_0()
            .mx(px(14.))
            .pb(px(6.))
            .border_b_1()
            .border_color(p.line)
            .row(8.)
            .child(
                div()
                    .text(14., 20.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(L("What to fix", "Что починить")),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(list.len().to_string()),
            )
            .child(
                super::super::dialogs::icon_button(
                    "fixes-close",
                    theme::svg_icon_inherit("x", 12.),
                    22.,
                    32.,
                    6.,
                    p.text_3,
                    p.text,
                    p,
                )
                // The last stop: Tab goes through what mends first.
                .tab_index(1)
                .tooltip(tip(L("Close (Esc)", "Закрыть (Esc)")))
                .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            );
        div()
            .named("fixes")
            .occlude()
            .w_full()
            .max_h(px(max_h))
            .col()
            .pt(px(12.))
            .pb(px(4.))
            .bg(p.menu)
            .border_1()
            .border_color(p.line_2)
            .rounded(theme::r(14.))
            .overflow_hidden()
            .shadow(p.shadow())
            .text_color(p.text)
            .font_weight(FontWeight::NORMAL)
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_shrink(1.)
                    .min_h_0()
                    .col()
                    .child(
                        div()
                            .id("fixes-scroll")
                            .track_scroll(&self.scroll)
                            .key_scroll(&self.scroll)
                            .flex_shrink(1.)
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(14.))
                            .child(body),
                    )
                    .children(scroll_thumb(&self.scroll, p.line_2)),
            )
            .when(!leaving, |d| {
                d.track_focus(&self.focus)
                    .on_action(cx.listener(|this, _: &CloseTop, _, cx| this.close(cx)))
                    // A press in the list stays in it.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down_out(cx.listener(|this, e: &gpui_kit::MouseDownEvent, _, cx| {
                        let at = e.position;
                        this.model.update(cx, |m, cx| {
                            m.fixes_shut_at = Some(at);
                            m.open_fixes(false, cx);
                        });
                    }))
            })
            .when(leaving, |d| d.child(inert_cover("fixes")))
    }
}

/// The trouble whose button is the bright one: the first with a main way out.
pub(super) fn loudest(list: &[Fix]) -> Option<usize> {
    list.iter().position(|x| x.acts.iter().any(|a| a.tone == Tone::Main))
}

/// A button that is only an icon and a word: it lights under the pointer.
fn quiet_word(id: String, icon: &'static str, label: &str, p: &Palette) -> Stateful<Div> {
    let (hover, hover_bg) = (p.text, p.raise_2);
    div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .relative()
        .flex_shrink_0()
        .h(px(28.))
        .px(px(8.))
        .rounded(theme::r(8.))
        .row(5.)
        .text_size(theme::fs(12.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .text_color(p.text_3)
        .cursor_pointer()
        .key_stop()
        .hover(move |s| s.text_color(hover).bg(hover_bg))
        .child(theme::svg_icon_inherit(icon, 16.))
        .child(label.to_owned())
}

/// Where the list goes: its left edge, its top or its distance from the window's bottom, and
/// how tall it may be. In Tablo it hangs under the badge, its right edge on the badge's; in
/// Classic it stands on the status bar. It never leaves the window.
pub(super) fn place(look: Look, badge: (f32, f32, f32, f32), vw: f32, vh: f32) -> (f32, f32, f32, f32) {
    let (left, top, right, bottom) = badge;
    let w = WIDTH.min(vw - 2. * EDGE);
    let max_left = (vw - EDGE - w).max(EDGE);
    match look {
        Look::Tablo => {
            let y = bottom + GAP;
            ((right - w).clamp(EDGE, max_left), y, w, vh - y - EDGE)
        }
        Look::Classic => {
            let up = vh - top + GAP;
            (left.clamp(EDGE, max_left), up, w, vh - up - EDGE)
        }
    }
}

impl Render for FixesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (open, look, at) = {
            let m = self.model.read(cx);
            (m.fixes_open, m.look(), m.fixes_at.get())
        };
        self.sync(open, window, cx);
        let Some(v) = self
            .presence
            .tick(open, motion::POP_IN, motion::POP_OUT, window, cx)
        else {
            self.last = Default::default();
            return div().into_any_element();
        };
        if open {
            let m = self.model.read(cx);
            self.last = split(m, of_with(m, &self.free));
        }
        let p = theme::colors(cx);
        let vp = crate::chrome::room(window);
        let (vw, vh) = (vp.width.as_f32(), vp.height.as_f32());
        let badge = at.map_or_else(
            // Not drawn yet (the first frame): about where it will be.
            || match look {
                Look::Tablo => (vw - 290., 8., vw - 240., sz::title_bar() - 8.),
                Look::Classic => (12., vh - status_h(), 90., vh),
            },
            |b| {
                let at = crate::chrome::inside(b.origin, window);
                let end = at + b.size.into();
                (at.x.as_f32(), at.y.as_f32(), end.x.as_f32(), end.y.as_f32())
            },
        );
        let (x, y, w, max_h) = place(look, badge, vw, vh);
        let last = std::mem::take(&mut self.last);
        let card = self.card(&last.0, &last.1, !open, max_h, &p, cx);
        self.last = last;
        let card: AnyElement = if open {
            gpui_kit::base::FocusTrapElement::focus_trap(card, "fixes", &self.focus)
                .into_any_element()
        } else {
            card.into_any_element()
        };
        let up = look == Look::Classic;
        motion::drop(
            div()
                .absolute()
                .left(px(x))
                .w(px(w))
                .map(|d| if up { d.bottom(px(y)) } else { d.top(px(y)) })
                .child(card),
            v,
            up,
        )
        .into_any_element()
    }
}
