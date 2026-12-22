//! The first-start choice of the look: «Как будет выглядеть BoltTorrent?» over the whole window,
//! two large cards with a miniature of each layout drawn from boxes and a line about it. A card
//! lifts under the mouse; ← and → move between them, Enter picks. The pick is saved, the window
//! turns into the chosen layout and the choice fades away over it.

use std::time::Duration;
use web_time::Instant;

use gpui_kit::{
    AsyncApp, Context, Div, Entity, FocusHandle, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px, relative,
};

use crate::{
    api::Kind,
    brand,
    i18n::L,
    model::AppModel,
    motion,
    prefs::Look,
    theme::{self, Palette},
};

use super::{anim, title, ui::tok};

/// The choice leaves like a page: it fades over the chosen layout, sinking a few px.
const OUT: Duration = motion::PAGE;

pub struct LookPicker {
    model: Entity<AppModel>,
    focus: FocusHandle,
    /// The card the keyboard is on: 0 Tablo, 1 Classic.
    hi: usize,
    hovered: Option<usize>,
    /// Picked: the choice fades out from this moment.
    closing: Option<Instant>,
    was_open: bool,
}

const LOOKS: [Look; 2] = [Look::Tablo, Look::Classic];

impl LookPicker {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: cx.focus_handle(),
            hi: 0,
            hovered: None,
            closing: None,
            was_open: false,
        }
    }

    fn pick(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.closing.is_some() {
            return;
        }
        self.hi = i;
        self.closing = Some(Instant::now());
        let look = LOOKS[i];
        self.model.update(cx, |m, cx| m.set_look(look, cx));
        let model = self.model.clone();
        let wait = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            motion::d(OUT)
        };
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(wait).await;
            model.update(cx, |m, cx| {
                m.picking_look = false;
                cx.notify();
            });
            let _ = this.update(cx, |this, cx| {
                this.closing = None;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

/// A rounded bar standing for a line of text.
fn line(w: f32, h: f32, c: Hsla) -> Div {
    div()
        .flex_shrink_0()
        .w(px(w))
        .h(px(h))
        .rounded(theme::r(h / 2.))
        .bg(c)
}

/// A solid bar on its track, Tablo's meters in miniature.
fn meter(w: f32, frac: f32, h: f32, on: Hsla, off: Hsla) -> Div {
    div()
        .flex_shrink_0()
        .w(px(w))
        .h(px(h))
        .rounded(theme::r(h / 2.))
        .bg(off)
        .child(
            div()
                .w(px(w * frac))
                .h_full()
                .rounded(theme::r(h / 2.))
                .bg(on),
        )
}

/// Solid columns of a speed graph, heights in tenths of `h`.
fn columns(heights: &[u8], h: f32, c: Hsla) -> Div {
    let mut row = div().h(px(h)).flex().items_end().gap(px(1.5));
    for &t in heights {
        row = row.child(
            div()
                .flex_shrink_0()
                .w(px(2.5))
                .h(px(h * f32::from(t) / 10.))
                .rounded_t(theme::r(1.))
                .bg(c),
        );
    }
    row
}

/// Tablo in miniature: the figure tiles over the list, the inspector on the right.
fn mini_tablo(dark: bool) -> Div {
    let p = Palette::new(dark, Kind::Intake, false, Look::Tablo);
    let tile = |w: f32, lit: usize| {
        div()
            .w(px(w))
            .h(px(46.))
            .rounded(theme::r(6.))
            .bg(p.bg_2)
            .border_1()
            .border_color(p.line)
            .p(px(6.))
            .flex()
            .flex_col()
            .justify_between()
            .child(line(26., 3., p.text_2))
            .child(line(12. + 3. * lit as f32, 7., p.text))
            .child(columns(
                &[3, 5, 4, 6, 8, 5, 7, 9, 6][..lit.min(9)],
                9.,
                p.text_3,
            ))
    };
    let row = |name: f32, lit: usize, first: bool| {
        div()
            .h(px(20.))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .when(first, |d| d.bg(p.raise_2).rounded(theme::r(4.)))
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(5.))
                    .rounded_full()
                    .bg(p.green),
            )
            .child(line(name, 3.5, p.text.opacity(0.85)))
            .child(div().flex_1())
            .child(meter(40., lit as f32 / 14., 3., p.text, p.piece_miss))
    };
    div()
        .size_full()
        .bg(p.bg)
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(20.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .border_b_1()
                .border_color(p.line)
                .child(
                    div()
                        .flex_shrink_0()
                        .size(px(7.))
                        .rounded(theme::r(2.))
                        .bg(p.text),
                )
                .child(line(30., 3., p.text))
                .child(
                    div()
                        .ml(px(6.))
                        .w(px(70.))
                        .h(px(11.))
                        .rounded(theme::r(4.))
                        .bg(p.bg_2)
                        .border_1()
                        .border_color(p.line)
                        .p(px(1.5))
                        .child(div().w(px(24.)).h_full().rounded(theme::r(3.)).bg(p.menu)),
                ),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .gap(px(6.))
                .p(px(6.))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .gap(px(5.))
                                .child(tile(70., 6))
                                .child(tile(56., 4))
                                .child(tile(56., 7))
                                .child(tile(56., 3)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .rounded(theme::r(6.))
                                .bg(p.bg_2)
                                .border_1()
                                .border_color(p.line)
                                .py(px(3.))
                                .flex()
                                .flex_col()
                                .child(row(64., 9, true))
                                .child(row(80., 3, false))
                                .child(row(52., 12, false))
                                .child(row(70., 1, false))
                                .child(row(58., 14, false))
                                .child(row(74., 7, false)),
                        ),
                )
                .child(
                    div()
                        .w(px(78.))
                        .rounded(theme::r(6.))
                        .bg(p.bg_2)
                        .border_1()
                        .border_color(p.line)
                        .p(px(7.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(line(50., 3.5, p.text))
                        .child(line(30., 10., p.text))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(meter(64., 1., 3., p.text, p.piece_miss))
                                .child(meter(64., 0.7, 3., p.text, p.piece_miss))
                                .child(meter(64., 0.35, 3., p.text, p.piece_miss)),
                        )
                        .child(line(40., 2.5, p.text_3))
                        .child(line(56., 2.5, p.text_3))
                        .child(div().flex_1())
                        .child(
                            div()
                                .h(px(12.))
                                .rounded(theme::r(6.))
                                .bg(p.green)
                                .mx(px(6.)),
                        ),
                ),
        )
}

/// Classic in miniature: menus, toolbar, filters, the table with its bars, the pane below.
fn mini_classic(dark: bool) -> Div {
    let p = Palette::new(dark, Kind::Intake, false, Look::Classic);
    let tk = tok(&p);
    let item = |c: Hsla, w: f32, on: bool| {
        div()
            .h(px(11.))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(theme::r(3.))
            .when(on, |d| d.bg(tk.card2).border_1().border_color(p.line_2))
            .child(div().size(px(4.)).rounded_full().bg(c))
            .child(line(w, 2.5, p.text_2.opacity(0.8)))
    };
    let row = |frac: f32, c: Hsla, name: f32, sel: bool| {
        div()
            .relative()
            .h(px(14.))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(5.))
            .border_b_1()
            .border_color(p.line)
            .when(sel, |d| d.bg(tk.sel))
            .when(sel, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(1.5))
                        .bg(p.blue),
                )
            })
            .child(div().size(px(6.)).rounded(theme::r(1.5)).bg(c.opacity(0.8)))
            .child(line(name, 2.5, p.text.opacity(0.8)))
            .child(div().flex_1())
            .child(line(14., 2.5, p.text_3))
            .child(
                div()
                    .w(px(40.))
                    .h(px(6.))
                    .rounded(theme::r(2.))
                    .bg(tk.track)
                    .child(div().h_full().w(relative(frac)).rounded(theme::r(2.)).bg(c)),
            )
            .child(line(18., 2.5, p.text_3))
            .child(line(14., 2.5, p.text_3))
    };
    div()
        .size_full()
        .bg(p.bg)
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(13.))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(5.))
                .bg(p.bg_2)
                .child(div().size(px(7.)).rounded(theme::r(2.)).bg(p.text))
                .child(line(12., 2.5, p.text_2))
                .child(line(14., 2.5, p.text_2))
                .child(line(9., 2.5, p.text_2))
                .child(line(20., 2.5, p.text_2)),
        )
        .child(
            div()
                .h(px(18.))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(4.))
                .bg(p.bg_2)
                .border_b_1()
                .border_color(p.line)
                .child(div().w(px(34.)).h(px(10.)).rounded(theme::r(3.)).bg(tk.btn))
                .child(
                    div()
                        .w(px(22.))
                        .h(px(10.))
                        .rounded(theme::r(3.))
                        .bg(tk.card)
                        .border_1()
                        .border_color(p.line_2),
                )
                .child(div().w(px(1.)).h(px(8.)).bg(p.line_2))
                .child(line(14., 2.5, p.text_2))
                .child(line(14., 2.5, p.text_2))
                .child(line(14., 2.5, p.text_2))
                .child(div().flex_1())
                .child(
                    div()
                        .w(px(60.))
                        .h(px(10.))
                        .rounded(theme::r(3.))
                        .bg(tk.card)
                        .border_1()
                        .border_color(p.line),
                ),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .child(
                    div()
                        .w(px(62.))
                        .bg(p.bg_2)
                        .border_r_1()
                        .border_color(p.line)
                        .p(px(4.))
                        .flex()
                        .flex_col()
                        .gap(px(1.5))
                        .child(line(18., 2., p.text_3).my(px(2.)))
                        .child(item(p.text, 18., true))
                        .child(item(p.blue, 26., false))
                        .child(item(p.green, 24., false))
                        .child(item(p.gray, 22., false))
                        .child(item(p.red, 20., false))
                        .child(line(16., 2., p.text_3).my(px(2.)))
                        .child(item(p.blue, 24., false))
                        .child(item(p.green, 30., false)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .h(px(11.))
                                .px(px(6.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .border_b_1()
                                .border_color(p.line)
                                .child(line(30., 2., p.text_3))
                                .child(div().flex_1())
                                .child(line(26., 2., p.text_3)),
                        )
                        .child(row(0.1, p.blue, 70., true))
                        .child(row(0.64, p.blue, 54., false))
                        .child(row(0.22, p.blue, 62., false))
                        .child(row(0.0, p.gray, 58., false))
                        .child(row(1.0, p.green, 66., false))
                        .child(row(1.0, p.green, 48., false))
                        .child(row(0.42, p.amber, 56., false))
                        .child(div().flex_1())
                        .child(
                            div()
                                .h(px(52.))
                                .border_t_1()
                                .border_color(p.line_2)
                                .p(px(5.))
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(3.))
                                        .child(
                                            div()
                                                .w(px(20.))
                                                .h(px(7.))
                                                .rounded(theme::r(2.))
                                                .bg(tk.card2)
                                                .border_1()
                                                .border_color(p.line_2),
                                        )
                                        .child(line(16., 2.5, p.text_3).mt(px(2.)))
                                        .child(line(12., 2.5, p.text_3).mt(px(2.)))
                                        .child(line(16., 2.5, p.text_3).mt(px(2.))),
                                )
                                .child(
                                    div().h(px(5.)).rounded(theme::r(1.5)).bg(tk.track).child(
                                        div()
                                            .h_full()
                                            .w(relative(0.35))
                                            .rounded(theme::r(1.5))
                                            .bg(p.blue),
                                    ),
                                )
                                .child(
                                    div()
                                        .h(px(5.))
                                        .rounded(theme::r(1.5))
                                        .bg(p.green.opacity(0.6)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.))
                                        .child(line(40., 2., p.text_3))
                                        .child(line(40., 2., p.text_3))
                                        .child(line(40., 2., p.text_3)),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .h(px(9.))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(5.))
                .bg(p.bg_2)
                .border_t_1()
                .border_color(p.line)
                .child(div().size(px(3.)).rounded_full().bg(p.green))
                .child(line(30., 2., p.text_3))
                .child(line(24., 2., p.text_3)),
        )
}

impl Render for LookPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).picking_look;
        if !open {
            self.was_open = false;
            return div().into_any_element();
        }
        if !self.was_open {
            self.was_open = true;
            self.hi = match self.model.read(cx).prefs.look {
                Some(Look::Classic) => 1,
                _ => 0,
            };
            window.focus(&self.focus, cx);
        }
        let p = theme::colors(cx);
        let tk = tok(&p);
        let gone = match self.closing {
            Some(at) if !cx.reduce_motion() => {
                window.request_animation_frame();
                motion::ease_out(at.elapsed().as_secs_f32() / motion::d(OUT).as_secs_f32())
            }
            Some(_) => 1.,
            None => 0.,
        };

        let mut cards = div().flex().gap(px(24.)).items_start();
        for (i, look) in LOOKS.into_iter().enumerate() {
            let lift = anim::fade(
                window,
                cx,
                SharedString::from(format!("pick-lift-{i}")),
                self.hovered == Some(i) && self.closing.is_none(),
                anim::SLIDE,
            );
            // The arrows move the choice: its ground moves at once, as keyboard moves do.
            let ring = if self.hi == i { 1. } else { 0. };
            let ground = if self.hi == i { theme::picked_bg(&p) } else { tk.card };
            let (name, text) = match look {
                Look::Tablo => (
                    L("Tablo", "Табло"),
                    L(
                        "A dashboard of big figures: speeds and the queue at a glance, details on the right.",
                        "Табло с крупными цифрами: скорость и очередь видны сразу, подробности справа.",
                    ),
                ),
                Look::Classic => (
                    L("Classic", "Классика"),
                    L(
                        "Like a familiar torrent client: filters, a table of torrents, details below.",
                        "Как привычный торрент-клиент: фильтры, таблица раздач, подробности снизу.",
                    ),
                ),
            };
            let mini = match look {
                Look::Tablo => mini_tablo(p.dark),
                Look::Classic => mini_classic(p.dark),
            };
            let shadow = gpui_kit::BoxShadow {
                color: gpui_kit::black().opacity(if p.dark { 0.5 } else { 0.14 } * lift),
                offset: gpui_kit::point(px(0.), px(10. * lift)),
                blur_radius: px(30.),
                spread_radius: px(0.),
                inset: false,
            };
            cards = cards.child(
                div()
                    .id(SharedString::from(format!("pick-card-{i}")))
                    .w(px(420.))
                    .mt(px(-6. * lift))
                    .mb(px(6. * lift))
                    .p(px(12.))
                    .rounded(theme::r(16.))
                    .bg(ground)
                    .border_2()
                    .border_color(theme::mix(ground, p.line_2, ring))
                    .shadow(vec![shadow])
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        if *on {
                            this.hovered = Some(i);
                            this.hi = i;
                        } else if this.hovered == Some(i) {
                            this.hovered = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.pick(i, cx)))
                    .child(
                        div()
                            .h(px(236.))
                            .relative()
                            .rounded(theme::r(10.))
                            .overflow_hidden()
                            .border_1()
                            .border_color(p.line)
                            .child(mini)
                            .child(crate::views::dialogs::round_corners(
                                theme::r(10.),
                                1.,
                                Some(p.line),
                                ground,
                            )),
                    )
                    .child(
                        div()
                            .px(px(4.))
                            .pb(px(4.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .font_family(theme::font_display())
                                            .text_size(theme::fs(18.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text)
                                            .child(name),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .size(px(18.))
                                            .rounded_full()
                                            .border_2()
                                            .border_color(theme::mix(p.k, p.line_2, ring))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                div()
                                                    .size(px(8.))
                                                    .rounded_full()
                                                    .bg(p.k.opacity(ring)),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(theme::fs(13.))
                                    .line_height(theme::fs(19.))
                                    .text_color(p.text_2)
                                    .child(text),
                            ),
                    ),
            );
        }

        div()
            .id("look-picker")
            .track_focus(&self.focus)
            // Once picked it fades over the chosen layout, which answers the pointer at once.
            .when(self.closing.is_none(), |d| d.occlude())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .opacity(1. - gone)
            .bg(p.bg)
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                match e.keystroke.key.as_str() {
                    "left" => this.hi = 0,
                    "right" => this.hi = 1,
                    "tab" => this.hi = 1 - this.hi,
                    "enter" | "space" => {
                        let i = this.hi;
                        this.pick(i, cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                div()
                    .h(px(crate::theme::Fit::DESIGN.classic_title))
                    .flex_shrink_0()
                    .flex()
                    .child(
                        div()
                            .id("pick-drag")
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .pl(px(crate::chrome::lead(14., window)))
                            .map(|d| crate::chrome::drag(d, window, cx))
                            .child(brand::tile(20.))
                            .child(
                                div()
                                    .text_size(theme::fs(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child("BoltTorrent"),
                            ),
                    )
                    .child(title::caption_buttons(&p, window.is_maximized())),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(28.))
                    .pb(px(40.))
                    .mt(px(motion::RISE * gone))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_family(theme::font_display())
                                    .text_size(theme::fs(28.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(L(
                                        "How should BoltTorrent look?",
                                        "Как будет выглядеть BoltTorrent?",
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(theme::fs(13.5))
                                    .text_color(p.text_2)
                                    .child(L(
                                        "Pick the look you like. You can change it in Settings → Appearance.",
                                        "Выберите вид окна по душе. Сменить можно в Настройках → Оформление.",
                                    )),
                            ),
                    )
                    .child(cards)
                    .child(
                        div()
                            .text_size(theme::fs(12.))
                            .text_color(p.text_3)
                            // A click on a card picks it at once; the keys go in two steps.
                            .child(L(
                                "Click a look or choose with ← → and Enter",
                                "Щёлкните вид или выберите ← → и Enter",
                            )),
                    ),
            )
            .into_any_element()
    }
}
