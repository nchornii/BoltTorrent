//! What frames the list of a remote server: the bar in the page's colour that says whose
//! torrents these are, the buttons and the search, the word that nobody answers, and the
//! server's speeds and totals at the foot.

use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, Focusable as _, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    chrome,
    format::{bytes, speed},
    i18n::{L, Lang, lang},
    motion,
    prefs::Look,
    theme::{self, KeyStop as _, Palette, mix},
    views::{
        classic::{self, ui as cl},
        dialogs::{Btn, Size, btn, svg_btn, tip},
        list::ui as tl,
    },
};

use super::{
    Place, RemoteScreen, gutter,
    list::State,
    page_tone, panel,
    words::{self, said},
};

/// Under this width the details go below the list, not beside it.
pub(super) const BESIDE: f32 = 1180.;
/// Under this width the toolbar's buttons lose their words.
const WORDS: f32 = 1020.;

impl RemoteScreen {
    // ---- the bar on top ----------------------------------------------------------------------

    /// «← This computer», the server's name, its address and version, the window's buttons.
    pub(super) fn render_strip(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let h = match self.look {
            Look::Classic => classic::bar_h(),
            Look::Tablo => theme::size::title_bar(),
        };
        let ground = mix(p.k, p.bg, if p.dark { 0.2 } else { 0.14 });
        let hover = mix(p.k, p.bg, if p.dark { 0.34 } else { 0.26 });
        let press = mix(p.k, p.bg, if p.dark { 0.42 } else { 0.34 });
        let face = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .occlude()
                .flex_shrink_0()
                .h(theme::ctl(30.))
                .px(px(10.))
                .rounded(theme::r(8.))
                .flex()
                .items_center()
                .gap(px(7.))
                .whitespace_nowrap()
                .text_size(theme::fs(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text)
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(press))
        };
        let back = face("rq-back")
            .child(theme::svg_icon("monitor", 16., p.text))
            .child(L("Back to this computer", "Назад к этому компьютеру"))
            .tooltip(tip(L(
                "Your own torrents. The server stays connected.",
                "К своим раздачам. Сервер останется подключённым.",
            )))
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)));
        let connected = self.place == Place::Torrents && self.view.is_some();
        let name = match (&self.view, self.api.connected()) {
            (Some(v), Some(_)) => Some(v.server.name.clone()),
            (None, Some(s)) => Some(s.name),
            _ => None,
        };
        let about = self.view.as_ref().filter(|_| connected).map(|v| {
            format!("{} · qBittorrent {}", words::host(&v.server.url), v.version.trim_start_matches('v'))
        });
        let server = name.map(|name| {
            let dot = if self.offline.is_some() { p.amber } else { p.green };
            face("rq-server")
                .min_w_0()
                .flex_shrink(1.)
                .max_w(px(280.))
                .child(motion::status_dot(8., dot, true))
                .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(name))
                .child(theme::icon(theme::glyph::CHEVRON_DOWN, 12., p.text_2))
                .child(self.spot("rq-server"))
                .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                    this.server_menu(this.under("rq-server", false, ev.position()), window, cx);
                }))
        });
        let title = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(7.))
            .text_size(theme::fs(13.))
            .text_color(p.text_2)
            .child(theme::svg_icon("satellite-dish", 16., p.k))
            .when(server.is_none(), |d| {
                d.child(L("Remote qBittorrent", "Удалённый qBittorrent"))
            });
        let bar = div()
            .id("remote-strip")
            .flex_shrink_0()
            .w_full()
            .h(px(h))
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(chrome::lead(6., window)))
            .pr(px(chrome::tail()))
            .bg(ground)
            .border_b_1()
            .border_color(p.k.opacity(if p.dark { 0.45 } else { 0.4 }))
            .child(back)
            .child(div().flex_shrink_0().w(px(1.)).h(px(18.)).bg(p.k.opacity(0.4)))
            .child(title)
            .children(server)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_2)
                    .children(about),
            );
        let maximized = window.is_maximized();
        chrome::drag(bar, window, cx)
            .child(classic::title::caption_buttons(p, maximized))
            .into_any_element()
    }

    /// Where .torrent files held over the page would go.
    pub fn drop_card(&self, p: &Palette) -> Option<Div> {
        let v = self.view.as_ref().filter(|_| self.place == Place::Torrents)?;
        let k = page_tone(p.dark);
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(p.smoke)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .px(px(24.))
                        .py(px(18.))
                        .rounded(theme::r(14.))
                        .bg(p.surface)
                        .border_2()
                        .border_color(k)
                        .text_size(theme::fs(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(theme::svg_icon("satellite-dish", 20., k))
                        .child(match lang() {
                            Lang::En => format!("Add to {}", cl::quoted(&v.server.name)),
                            Lang::Ru => format!("Добавить на {}", cl::quoted(&v.server.name)),
                        }),
                ),
        )
    }

    // ---- the page of the list ------------------------------------------------------------------

    pub(super) fn render_torrents(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let look = self.look;
        let gap = gutter(look);
        let vw = window.viewport_size().width.as_f32();
        let vh = window.viewport_size().height.as_f32();
        if self.view.is_none() {
            return div().flex_1().min_h_0().flex().items_center().justify_center().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(theme::fs(14.))
                    .text_color(p.text_2)
                    .child(motion::spinner_in("rq-list-spin", 20., p.k, cx.reduce_motion()))
                    .child(L("Asking the server for its list…", "Запрашиваем список у сервера…")),
            );
        }
        let details = self.details.open && self.cursor.is_some();
        let beside = look == Look::Tablo && vw / cl::text_scale() >= BESIDE;
        let side_w = if look == Look::Classic { 196. * cl::text_scale() } else { 0. };
        let details_w = 400.;
        self.table_w = vw
            - 2. * gap
            - side_w
            - if look == Look::Tablo { 2. } else { 0. }
            - if details && beside { details_w + gap } else { 0. };
        let tools = self.render_tools(vw / cl::text_scale() >= WORDS, p, window, cx);
        let table = self.render_table(p, window, cx);
        let pane_h = (vh * 0.36).clamp(190., 320.);
        // The details stand beside the list, or under it.
        let pane = details.then(|| {
            let pane = self.render_details(p, window, cx);
            let card = panel(look, p).flex_shrink_0().child(pane);
            if beside {
                card.w(px(details_w))
            } else {
                card.h(px(pane_h))
                    .when(look == Look::Classic, |d| d.border_t_1().border_color(p.line_2))
            }
        });
        let (aside, under) = if beside { (pane, None) } else { (None, pane) };
        let column = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(gap))
            .child(table)
            .children(under);
        let main = div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(gap))
            .when(look == Look::Classic, |d| d.child(self.render_side(side_w, p, cx)))
            .child(column)
            .children(aside);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(gap))
                    .when(look == Look::Tablo, |d| d.p(px(gap)).pt(px(10.)))
                    .child(tools)
                    .children(self.render_offline(p, cx))
                    .child(main),
            )
            .child(self.render_status(p, vw, cx))
    }

    /// The buttons, the search; in Tablo the filters stand in a row under them.
    fn render_tools(&self, words: bool, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (can_start, can_stop) = self.can();
        let some = !self.picked.is_empty();
        let tablo = self.look == Look::Tablo;
        let tool = |id: &'static str, icon: &'static str, label: &'static str, on: bool, first: bool| -> Stateful<Div> {
            let word = words || first;
            let b = if tablo {
                let kind = if first { Btn::Primary } else { Btn::Quiet };
                if word {
                    svg_btn(id, kind, Size::Md, icon, label, !on, p)
                } else {
                    svg_btn(id, kind, Size::Md, icon, "", !on, p).gap(px(0.)).px(px(8.))
                }
            } else {
                let kind = if first { cl::Btn::Primary } else { cl::Btn::Plain };
                cl::tool_button(id, kind, icon, word.then_some(label), on, p).debug_selector(move || id.into())
            };
            b.when(!word, |d| d.tooltip(tip(label)))
        };
        let mut row = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                tool("rq-add", "plus", L("Add torrent", "Добавить торрент"), true, true)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_add(Vec::new(), Vec::new(), window, cx)
                    })),
            )
            .child(cl::vsep(p))
            .child(
                tool("rq-start", "play", L("Resume", "Продолжить"), can_start, false)
                    .when(can_start, |d| d.on_click(cx.listener(|this, _, _, cx| this.start(cx)))),
            )
            .child(
                tool("rq-stop", "pause", L("Pause", "Пауза"), can_stop, false)
                    .when(can_stop, |d| d.on_click(cx.listener(|this, _, _, cx| this.stop(cx)))),
            )
            .child(
                tool("rq-remove", "trash", L("Remove", "Убрать"), some, false)
                    .when(some, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| this.ask_remove(cx)))
                    }),
            )
            .child(
                tool("rq-more", "ellipsis", L("More", "Ещё"), some, false).when(some, |d| {
                    d.child(self.spot("rq-more")).on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                        this.row_menu(this.under("rq-more", false, ev.position()), window, cx)
                    }))
                }),
            )
            .child(div().flex_1())
            .child(self.render_search(p, window, cx));
        if !tablo {
            row = row
                .h(px(classic::tool_h()))
                .px(px(12.))
                .border_b_1()
                .border_color(p.line);
            return row;
        }
        div().flex_shrink_0().flex().flex_col().gap(px(10.)).child(row).child(self.render_chips(p, cx))
    }

    fn render_search(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(b) = &self.boxes else { return div() };
        let q = b.query.clone();
        let focused = q.read(cx).focus_handle(cx).is_focused(window);
        let filled = !q.read(cx).value().is_empty();
        div()
            .debug_selector(|| "rq-search".into())
            .key_spot()
            .w(px(230.))
            .flex_shrink_1()
            .min_w(px(140.))
            .h(theme::ctl(32.))
            .px(px(10.))
            .rounded(theme::r(8.))
            .bg(if self.look == Look::Classic { p.card } else { p.raise })
            .border_1()
            .border_color(theme::field_edge(focused, p))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(theme::svg_icon("search", 16., p.text_3))
            .child(
                Input::new(&q)
                    .appearance(false)
                    .bordered(false)
                    .h(px(30.))
                    .px_0()
                    .text_size(theme::fs(13.)),
            )
            .when(filled, |d| {
                d.child(
                    tl::quiet_icon("rq-search-clear", theme::glyph::CLOSE, p).on_click(cx.listener(
                        |this, _, window, cx| this.clear_search(window, cx),
                    )),
                )
            })
            .when(!filled && !focused, |d| d.child(cl::kbd(&crate::keys::shown("Ctrl+F"), p)))
    }

    /// Tablo's filters: the states, then a menu each for categories and tags once there are any.
    fn render_chips(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().flex_wrap().items_center().gap(px(6.));
        for (i, s) in State::ALL.into_iter().enumerate() {
            let n = self.derived.counts.states[i];
            let on = self.filter.state == s;
            // «With errors 0» is noise, unless it is the filter that is on.
            if s == State::Failed && n == 0 && !on {
                continue;
            }
            row = row.child(
                tl::chip(SharedString::from(format!("rq-state-{i}")), s.label(), n, on, s == State::Failed && n > 0, p)
                    .debug_selector(move || format!("rq-state-{i}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_filter(|f| f.state = s, cx))),
            );
        }
        let Some(v) = &self.view else { return row };
        let choice = |id: &'static str, all: &'static str, none: &'static str, now: &Option<String>| {
            let label = match now.as_deref() {
                None => all.to_owned(),
                Some("") => none.to_owned(),
                Some(x) => x.to_owned(),
            };
            tl::more_chip(id, &label, None, now.is_some(), false, p)
                .debug_selector(move || id.into())
                .child(self.spot(id))
        };
        row.when(!v.categories.is_empty(), |d| {
            d.child(
                choice(
                    "rq-category",
                    L("Category", "Категория"),
                    L("No category", "Без категории"),
                    &self.filter.category,
                )
                .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                    this.filter_menu(true, this.under("rq-category", false, ev.position()), window, cx)
                })),
            )
        })
        .when(!v.tags.is_empty(), |d| {
            d.child(
                choice("rq-tag", L("Tag", "Метка"), L("No tags", "Без меток"), &self.filter.tag).on_click(
                    cx.listener(|this, ev: &ClickEvent, window, cx| {
                        this.filter_menu(false, this.under("rq-tag", false, ev.position()), window, cx)
                    }),
                ),
            )
        })
    }

    /// Nobody answers: what is on screen is old, and when it is tried again.
    fn render_offline(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (f, n) = self.offline.as_ref()?;
        let s = said(f, Default::default());
        let text = if *n == 1 {
            L("Trying again…", "Пробуем ещё раз…").to_owned()
        } else {
            L(
                "The list below may be out of date. BoltTorrent keeps trying.",
                "Список ниже мог устареть. BoltTorrent продолжает попытки.",
            )
            .to_owned()
        };
        Some(
            div()
                .debug_selector(|| "rq-offline".into())
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(8.))
                .bg(p.amber.opacity(0.12))
                .map(|d| match self.look {
                    Look::Tablo => d.rounded(theme::r(10.)).border_1().border_color(p.amber.opacity(0.35)),
                    Look::Classic => d.border_b_1().border_color(p.amber.opacity(0.35)),
                })
                .text_size(theme::fs(13.))
                .line_height(theme::fs(18.))
                .child(theme::svg_icon("wifi-off", 16., p.amber))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .gap_x(px(6.))
                        .child(div().text_color(p.text).font_weight(FontWeight::MEDIUM).child(s.head))
                        .child(div().text_color(p.text_2).child(text)),
                )
                .child(
                    btn("rq-try-now", Btn::Ghost, Size::Sm, None, L("Try now", "Попробовать сейчас"), false, p)
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_now(cx))),
                )
                .into_any_element(),
        )
    }

    // ---- the foot ------------------------------------------------------------------------------

    /// The server's speeds with their limits (a menu), what it has sent, its free space and
    /// whether it can be reached.
    fn render_status(&self, p: &Palette, vw: f32, cx: &mut Context<Self>) -> Div {
        let h = match self.look {
            Look::Classic => classic::status_h(),
            Look::Tablo => theme::size::status_bar(),
        };
        let bar = div()
            .flex_shrink_0()
            .h(px(h))
            .w_full()
            .px(px(14.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_t_1()
            .border_color(p.line)
            .overflow_hidden()
            .whitespace_nowrap()
            .font_features(theme::tnum())
            .text_size(theme::fs(11.5))
            .text_color(p.text_2);
        let Some(v) = &self.view else { return bar };
        let t = &v.transfer;
        let room = vw / cl::text_scale();
        let rate = |icon: &'static str, now: u64, limit: u64, color: Hsla| {
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(theme::svg_icon(icon, 12., if now > 0 { color } else { p.text_3 }))
                .child(
                    div()
                        .text_color(if now > 0 { p.text } else { p.text_2 })
                        .font_weight(FontWeight::MEDIUM)
                        .child(speed(now)),
                )
                .when(limit > 0, |d| {
                    d.child(div().text_color(p.text_3).child(match lang() {
                        Lang::En => format!("of {}", speed(limit)),
                        Lang::Ru => format!("из {}", speed(limit)),
                    }))
                })
        };
        let hover = p.raise_2;
        let limits = div()
            .id("rq-limits")
            .debug_selector(|| "rq-limits".into())
            .flex_shrink_0()
            .h_full()
            .px(px(8.))
            .mx(px(-8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(hover))
            // Not over its own menu.
            .when(self.menu.is_none(), |d| {
                d.tooltip(tip(L("The server's speed limits", "Пределы скорости сервера")))
            })
            .child(self.spot("rq-limits"))
            .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                this.limits_menu(this.under("rq-limits", true, ev.position()), window, cx)
            }))
            .child(rate("arrow-down", t.down_speed, t.down_limit, p.blue_text))
            .child(rate("arrow-up", t.up_speed, t.up_limit, p.green))
            .when(t.alt_limits, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_color(p.amber)
                        .child(theme::svg_icon("gauge", 12., p.amber))
                        .child(L("Alternative limits", "Альтернативные пределы")),
                )
            });
        // Nobody answers: these are old figures.
        let bar = bar.when(self.offline.is_some(), |d| d.opacity(0.55));
        let sep = || div().flex_shrink_0().w(px(1.)).h(px(12.)).bg(p.line_2);
        let words = |id: &'static str, text: String, hint: String| {
            div().id(id).flex_shrink_0().child(text).tooltip(tip(hint))
        };
        let sent = words(
            "rq-sent",
            match lang() {
                Lang::En => format!("Sent {} · received {}", bytes(t.uploaded), bytes(t.downloaded)),
                Lang::Ru => format!("Отдано {} · принято {}", bytes(t.uploaded), bytes(t.downloaded)),
            },
            match (t.all_time_up, t.all_time_down) {
                (Some(up), Some(down)) => match lang() {
                    Lang::En => format!("Since qBittorrent was started there. All time: sent {}, received {}", bytes(up), bytes(down)),
                    Lang::Ru => format!("С запуска qBittorrent на сервере. За всё время: отдано {}, принято {}", bytes(up), bytes(down)),
                },
                _ => L("Since qBittorrent was started there", "С запуска qBittorrent на сервере").to_owned(),
            },
        );
        bar.child(limits)
            .when(room >= 860., |d| d.child(sep()).child(sent))
            .child(div().flex_1())
            .when(room >= 1080. && t.dht_nodes > 0, |d| {
                d.child(words(
                    "rq-dht",
                    format!("DHT: {}", cl::grouped(t.dht_nodes)),
                    L("DHT nodes the server knows", "Узлы DHT, которые знает сервер").to_owned(),
                ))
                .child(sep())
            })
            .when_some(t.free_space.filter(|_| room >= 700.), |d, free| {
                d.child(words(
                    "rq-free",
                    match lang() {
                        Lang::En => format!("{} free there", bytes(free)),
                        Lang::Ru => format!("Там свободно {}", bytes(free)),
                    },
                    L(
                        "On the disk of the server's download folder",
                        "На диске папки загрузок сервера",
                    )
                    .to_owned(),
                ))
            })
            .when_some(words::connection(&t.connection), |d, text| {
                let c = match t.connection.as_str() {
                    "connected" => p.green,
                    "firewalled" => p.amber,
                    _ => p.red,
                };
                d.child(sep()).child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(motion::status_dot(7., c, true))
                        .child(text),
                )
            })
    }
}
